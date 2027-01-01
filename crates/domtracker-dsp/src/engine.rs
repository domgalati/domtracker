//! Top-level real-time audio engine driving Sequencer -> 8 Voices -> 8 Roller FX Racks -> Stereo FX Bus.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use domtracker_core::io::write_wav_stereo_i16;
use domtracker_core::model::{Jump, Project, SampleBuffer, EMPTY_U8, TRACK_COUNT};
use domtracker_core::sequencer::{PlayMode, SeqEvent, Sequencer, TrackPlayhead};

use crate::fx_bus::FxBus;
use crate::roller_fx::RollerRack;
use crate::voice::Voice;

pub const SCOPE_LEN: usize = 256;

pub struct AudioEngine {
    pub sample_rate: u32,
    pub sequencer: Sequencer,
    voices: [Voice; TRACK_COUNT],
    roller: [RollerRack; TRACK_COUNT],
    fx_bus: FxBus,
    events: Vec<SeqEvent>,
    beat_pos: f64,
    preview_buf: Option<SampleBuffer>,
    preview_pos: f64,
    /// Track of an auditioned note that lasts until it's let go.
    auditioned: Option<usize>,
    /// Smoothed 0..1 mute/solo gain per track, applied after the Roller racks.
    mute_gain: [f32; TRACK_COUNT],
    /// How much of each track goes to the chorus, delay and reverb, taken after its Roller rack.
    send_gain: [[f32; 3]; TRACK_COUNT],
    ducker: Ducker,
    pub track_peaks: [f32; TRACK_COUNT],
    pub scope: [f32; SCOPE_LEN],
    scope_pos: usize,
    profile: Profile,
}

/// Times one frame in `EVERY`, so that measuring costs next to nothing.
#[derive(Default)]
struct Profile {
    on: bool,
    /// Moves on each block, so the timed frames aren't always the same ones of a synth's own blocks.
    offset: usize,
    timed: u64,
    /// What reading the clock takes, which is part of every time below.
    clock_ns: u64,
    /// Each track's synth, then its effects.
    ns: [[u64; 2]; TRACK_COUNT],
}

impl Profile {
    const EVERY: usize = 16;
}

/// Long enough to avoid a click, short enough to feel instant.
const MUTE_FADE_SECS: f32 = 0.003;

/// How fast the sends follow a new note while an effect is still playing the last one's sound.
const SEND_SMOOTH_SECS: f32 = 0.003;

/// Loud enough to duck others by the full amount, so a kick needn't be turned up to pump a pad.
const DUCK_FULL_LEVEL: f32 = 0.1;
/// Quick enough to get out of a kick's way, slow enough not to click.
const DUCK_ATTACK_SECS: f32 = 0.002;
/// Bridges the gaps between the waves of a low note, which would otherwise make the dip buzz.
const DUCK_HOLD_SECS: f32 = 0.012;
/// Three of these, about 150 ms, bring a ducked track back.
const DUCK_RECOVERY_SECS: f32 = 0.05;

/// Turns tracks down while the one they're ducked by plays.
struct Ducker {
    /// How loud each track is, from 0 to 1 at `DUCK_FULL_LEVEL`, falling away when it stops.
    level: [f32; TRACK_COUNT],
    hold: [u32; TRACK_COUNT],
    gain: [f32; TRACK_COUNT],
    hold_frames: u32,
    recovery: f32,
    attack: f32,
}

impl Ducker {
    fn new(sample_rate: u32) -> Self {
        let sr = sample_rate as f32;
        Self {
            level: [0.0; TRACK_COUNT],
            hold: [0; TRACK_COUNT],
            gain: [1.0; TRACK_COUNT],
            hold_frames: (DUCK_HOLD_SECS * sr) as u32,
            recovery: (-1.0 / (DUCK_RECOVERY_SECS * sr)).exp(),
            attack: 1.0 - (-1.0 / (DUCK_ATTACK_SECS * sr)).exp(),
        }
    }

    fn reset(&mut self) {
        (self.level, self.hold, self.gain) = ([0.0; TRACK_COUNT], [0; TRACK_COUNT], [1.0; TRACK_COUNT]);
    }

    /// Hears every track before any of them is ducked, so their order makes no difference and
    /// two can duck each other.
    fn process(&mut self, ducks: &[Option<(usize, f32)>; TRACK_COUNT], heard: &[u8], tracks: &mut [[f32; 6]; TRACK_COUNT]) {
        for &t in heard {
            let t = t as usize;
            let now = (tracks[t][0].abs().max(tracks[t][1].abs()) / DUCK_FULL_LEVEL).min(1.0);
            if now >= self.level[t] {
                (self.level[t], self.hold[t]) = (now, self.hold_frames);
            } else if self.hold[t] > 0 {
                self.hold[t] -= 1;
            } else {
                // The floor keeps silence from slowing the maths down
                self.level[t] = if self.level[t] > 1e-5 { self.level[t] * self.recovery } else { 0.0 };
            }
        }
        for t in 0..TRACK_COUNT {
            let want = ducks[t].map_or(1.0, |(by, amount)| 1.0 - amount * self.level[by]);
            let gain = &mut self.gain[t];
            if *gain == want {
                if want == 1.0 {
                    continue;
                }
            } else {
                *gain += (want - *gain) * self.attack;
                if (want - *gain).abs() < 1e-5 {
                    *gain = want;
                }
            }
            for s in &mut tracks[t] {
                *s *= *gain;
            }
        }
    }
}

/// 1.0 if the track should be heard given every mute and solo, otherwise 0.0.
fn mute_target(project: &Project, track: usize) -> f32 {
    let mx = &project.mixer;
    let soloed_out = mx.track_solo.contains(&true) && !mx.track_solo[track];
    if mx.track_muted[track] || soloed_out { 0.0 } else { 1.0 }
}

impl AudioEngine {
    pub fn new(sample_rate: u32) -> Self {
        mutable_sys::set_host_sample_rate(sample_rate);
        Self {
            sample_rate,
            sequencer: Sequencer::new(sample_rate),
            voices: std::array::from_fn(|_| Voice::new(sample_rate)),
            roller: std::array::from_fn(|_| RollerRack::new(sample_rate)),
            fx_bus: FxBus::new(sample_rate),
            events: Vec::with_capacity(64),
            beat_pos: 0.0,
            preview_buf: None,
            preview_pos: 0.0,
            auditioned: None,
            mute_gain: [1.0; TRACK_COUNT],
            send_gain: [[0.0; 3]; TRACK_COUNT],
            ducker: Ducker::new(sample_rate),
            track_peaks: [0.0; TRACK_COUNT],
            scope: [0.0; SCOPE_LEN],
            scope_pos: 0,
            profile: Profile::default(),
        }
    }

    /// Total heap bytes used across all 8 per-track Roller FX racks.
    pub fn roller_mem_bytes(&self) -> usize {
        self.roller.iter().map(|r| r.mem_bytes()).sum()
    }

    /// Starts or stops measuring what each track costs.
    pub fn profile(&mut self, on: bool) {
        if on != self.profile.on {
            self.profile = Profile { on, ..Profile::default() };
        }
    }

    /// The share of real time each track has taken since the last call: its synth, then its effects.
    pub fn take_track_loads(&mut self) -> [[f32; 2]; TRACK_COUNT] {
        let Profile { on, offset, .. } = self.profile;
        let p = std::mem::replace(&mut self.profile, Profile { on, offset, ..Profile::default() });
        let frame_ns = 1e9 / self.sample_rate as f32;
        p.ns.map(|track| track.map(|ns| ns.saturating_sub(p.clock_ns) as f32 / p.timed.max(1) as f32 / frame_ns))
    }

    /// Plays one frame of every track, as `render` does, and times each.
    #[inline(never)]
    fn timed_tracks(&mut self, project: &Project, bpm: f32, avg_ticks: f32, gains: &[f32; TRACK_COUNT]) -> [[f32; 6]; TRACK_COUNT] {
        let p = &mut self.profile;
        p.timed += 1;
        let mut last = Instant::now();
        let mut lap = || {
            let now = Instant::now();
            (now - std::mem::replace(&mut last, now)).as_nanos() as u64
        };
        p.clock_ns += lap();
        std::array::from_fn(|t| {
            let [l, r] = self.voices[t].next_frame(project, bpm, avg_ticks, gains[t]);
            p.ns[t][0] += lap();
            let out = self.roller[t].process_sample(l, r, bpm, self.beat_pos);
            p.ns[t][1] += lap();
            out
        })
    }

    pub fn playheads(&self) -> [TrackPlayhead; TRACK_COUNT] {
        self.sequencer.playheads()
    }

    fn prepare_start(&mut self, project: &Project) {
        self.beat_pos = 0.0;
        // Start already muted rather than fading out, so soloed stems have no bleed at the top.
        self.mute_gain = std::array::from_fn(|t| mute_target(project, t));
        for r in &mut self.roller {
            r.clear_all();
        }
        self.ducker.reset();
        self.events.clear();
    }

    /// How far each track is being ducked right now, from 0 to 1 for silence.
    pub fn ducked(&self) -> [f32; TRACK_COUNT] {
        self.ducker.gain.map(|g| 1.0 - g)
    }

    pub fn start_song(&mut self, project: &Project, start_row: usize) {
        self.prepare_start(project);
        self.sequencer.start_song(project, start_row, &mut self.events);
        self.dispatch_events(project);
    }

    /// Launches one song row's cells on the tracks in `mask`: on the next bar if
    /// anything is playing, otherwise straight away.
    pub fn launch(&mut self, project: &Project, row: usize, mask: u8) {
        if self.sequencer.mode != PlayMode::Stopped {
            self.sequencer.set_live(true);
            self.sequencer.launch(project, row, mask);
            return;
        }
        self.stop(project);
        self.prepare_start(project);
        self.sequencer.start_live(project, row, mask, &mut self.events);
        self.dispatch_events(project);
    }

    pub fn start_phrase(&mut self, project: &Project, track: usize, phrase: u8) {
        self.prepare_start(project);
        self.sequencer
            .start_phrase(project, track, phrase, &mut self.events);
        self.dispatch_events(project);
    }

    pub fn stop(&mut self, project: &Project) {
        for r in &mut self.roller {
            r.clear_all();
        }
        self.events.clear();
        self.sequencer.stop(&mut self.events);
        self.dispatch_events(project);
    }

    /// Plays a note on its own, from `jump` if given.
    pub fn audition_note(
        &mut self,
        project: &Project,
        track: usize,
        instrument: u8,
        note: u8,
        jump: Option<Jump>,
    ) {
        let t = track.min(TRACK_COUNT - 1);
        self.voices[t].note_on(project, instrument, note as f32, 0.85, jump, None, None);
        let sustains = project.instruments.get(instrument as usize).is_some_and(|i| i.env_sustain > 0);
        self.auditioned = sustains.then_some(t);
    }

    /// Lets go of an auditioned note, which would otherwise sustain for ever. Without a sustain
    /// level it plays out on its own, as does a note the song has since played over it.
    pub fn release_audition(&mut self, project: &Project) {
        if let Some(t) = self.auditioned.take() {
            self.voices[t].note_off(project);
        }
    }

    pub fn preview_sample(&mut self, buf: SampleBuffer) {
        self.preview_buf = Some(buf);
        self.preview_pos = 0.0;
    }

    pub fn stop_preview(&mut self) {
        self.preview_buf = None;
        self.preview_pos = 0.0;
    }

    fn dispatch_events(&mut self, project: &Project) {
        let bpm = self.sequencer.bpm.max(40.0);
        for ev in self.events.drain(..) {
            if let SeqEvent::NoteOn { track, .. } | SeqEvent::SampleResume { track, .. } = ev {
                self.auditioned = self.auditioned.filter(|&t| t != track);
            }
            match ev {
                SeqEvent::NoteOn {
                    track,
                    instrument,
                    note,
                    velocity,
                    jump,
                    reverse,
                    beat_sync_lines,
                } => {
                    self.voices[track].note_on(
                        project,
                        instrument,
                        note,
                        velocity,
                        jump,
                        reverse,
                        beat_sync_lines,
                    );
                }
                SeqEvent::SampleResume {
                    track,
                    instrument,
                    note,
                    velocity,
                    jump,
                    reverse,
                    beat_sync_lines,
                    ticks_in,
                    since_jump,
                } => {
                    self.voices[track].resume_sample(
                        project,
                        instrument,
                        note,
                        velocity,
                        (jump, reverse, beat_sync_lines),
                        (ticks_in, since_jump, bpm),
                    );
                }
                SeqEvent::SampleJump { track, jump } => {
                    self.voices[track].sample_jump(project, jump)
                }
                SeqEvent::NoteOff { track } => self.voices[track].note_off(project),
                SeqEvent::NoteCut { track } => self.voices[track].note_cut(),
                SeqEvent::SetPitch { track, note } => self.voices[track].set_pitch(note),
                SeqEvent::SetVolume { track, volume } => self.voices[track].set_volume(volume),
                SeqEvent::SetPan { track, pan } => self.voices[track].set_pan(pan),
                SeqEvent::SetCutoff { track, cutoff } => self.voices[track].set_cutoff(cutoff),
                SeqEvent::SetResonance { track, res } => self.voices[track].set_resonance(res),
                SeqEvent::SetShape { track, shape } => self.voices[track].set_shape(shape),
                SeqEvent::SetTimbre { track, timbre } => self.voices[track].set_timbre(timbre),
                SeqEvent::SetColor { track, color } => self.voices[track].set_color(color),
                SeqEvent::SetHarmonic { track, harmonic } => self.voices[track].set_harmonic(harmonic),
                SeqEvent::SetOsc { track, param, which, val } => {
                    self.voices[track].set_osc(project, param, which, val)
                }
                SeqEvent::SetSends {
                    track,
                    chorus,
                    delay,
                    reverb,
                } => self.voices[track].set_sends(chorus, delay, reverb),
                SeqEvent::SetAttack { track, attack } => {
                    self.voices[track].set_attack(project, attack)
                }
                SeqEvent::SetDecay { track, decay } => self.voices[track].set_decay(project, decay),
                SeqEvent::Strike { track } => self.voices[track].strike(),
                SeqEvent::SampleReverse { track, mode } => self.voices[track].sample_reverse(mode),
                SeqEvent::RollerFx { track, cmd, val } => {
                    self.roller[track].apply_command(cmd, val, bpm);
                }
                SeqEvent::RollerCatch { track, frames_ago } => self.roller[track].catch(frames_ago),
            }
        }
    }

    /// Renders interleaved stereo `f32` audio into `out` (length must be even).
    /// Steps in 64-frame sub-blocks for tight tick accuracy and low overhead.
    pub fn render(&mut self, project: &Project, out: &mut [f32]) {
        let total_frames = out.len() / 2;
        let mute_targets: [f32; TRACK_COUNT] = std::array::from_fn(|t| mute_target(project, t));
        let gains: [f32; TRACK_COUNT] =
            std::array::from_fn(|t| project.mixer.track_volume[t] as f32 / 255.0);
        for (v, &pan) in self.voices.iter_mut().zip(&project.mixer.track_pan) {
            v.track_pan = (pan as f32 - 128.0) / 255.0;
        }
        let mute_step = 1.0 / (MUTE_FADE_SECS * self.sample_rate as f32);
        let send_step = 1.0 - (-1.0 / (SEND_SMOOTH_SECS * self.sample_rate as f32)).exp();
        let ducks: [Option<(usize, f32)>; TRACK_COUNT] = std::array::from_fn(|t| project.mixer.duck(t));
        // Only the tracks that duck another need listening to
        let mut heard = [0u8; TRACK_COUNT];
        let mut heard_count = 0;
        for t in 0..TRACK_COUNT {
            if ducks.iter().flatten().any(|d| d.0 == t) {
                heard[heard_count] = t as u8;
                heard_count += 1;
            } else {
                (self.ducker.level[t], self.ducker.hold[t]) = (0.0, 0);
            }
        }
        let heard = &heard[..heard_count];
        // Still needed for a moment after ducking is switched off, to come back without a click
        let ducking = heard_count > 0 || self.ducker.gain != [1.0; TRACK_COUNT];
        let avg_ticks = project.grooves[0].avg_ticks_per_line();
        let bpm = self.sequencer.bpm.max(40.0);
        let beats_per_sample = (bpm as f64) / (self.sample_rate as f64 * 60.0);

        for p in &mut self.track_peaks {
            *p *= 0.85;
        }

        let mut frame = 0;
        while frame < total_frames {
            let chunk = (total_frames - frame).min(64);
            self.events.clear();
            self.sequencer.advance_frames(project, chunk, &mut self.events);
            self.dispatch_events(project);
            // Only events change these, so once a block is enough
            let sends: [[f32; 3]; TRACK_COUNT] = std::array::from_fn(|t| self.voices[t].sends(project));

            self.profile.offset = (self.profile.offset + 5) % Profile::EVERY;
            for i in 0..chunk {
                let mut dry_l = 0.0f32;
                let mut dry_r = 0.0f32;
                let mut cho_l = 0.0f32;
                let mut cho_r = 0.0f32;
                let mut dly_l = 0.0f32;
                let mut dly_r = 0.0f32;
                let mut rvb_l = 0.0f32;
                let mut rvb_r = 0.0f32;

                let mut tracks: [[f32; 6]; TRACK_COUNT] = if self.profile.on && i % Profile::EVERY == self.profile.offset {
                    self.timed_tracks(project, bpm, avg_ticks, &gains)
                } else {
                    std::array::from_fn(|t| {
                        let [l, r] = self.voices[t].next_frame(project, bpm, avg_ticks, gains[t]);
                        self.roller[t].process_sample(l, r, bpm, self.beat_pos)
                    })
                };
                // Before the mutes, so a muted track still ducks others. Stems are made by soloing
                // each track, and would lose their ducking otherwise.
                if ducking {
                    self.ducker.process(&ducks, heard, &mut tracks);
                }

                for (t, rfx) in tracks.iter_mut().enumerate() {
                    // Mute after the Roller: Stutter, Freeze and friends replay captured audio,
                    // so silencing only their input would leave them sounding.
                    let delta = mute_targets[t] - self.mute_gain[t];
                    self.mute_gain[t] += delta.clamp(-mute_step, mute_step);
                    let mute = self.mute_gain[t];
                    for s in rfx.iter_mut() {
                        *s *= mute;
                    }

                    // Straight to the new note's sends, unless an effect may be holding an older sound
                    if self.roller[t].is_idle() {
                        self.send_gain[t] = sends[t];
                    } else {
                        for (g, want) in self.send_gain[t].iter_mut().zip(sends[t]) {
                            *g += (want - *g) * send_step;
                        }
                    }
                    let [cho, dly, rvb] = self.send_gain[t];

                    let pk = rfx[0].abs().max(rfx[1].abs());
                    if pk > self.track_peaks[t] {
                        self.track_peaks[t] = pk;
                    }
                    dry_l += rfx[0];
                    dry_r += rfx[1];
                    cho_l += rfx[0] * cho;
                    cho_r += rfx[1] * cho;
                    dly_l += rfx[0] * dly + rfx[2];
                    dly_r += rfx[1] * dly + rfx[3];
                    rvb_l += rfx[0] * rvb + rfx[4];
                    rvb_r += rfx[1] * rvb + rfx[5];
                }

                self.beat_pos += beats_per_sample;

                // Mix in-app Sample Browser live preview cleanly onto dry bus
                if let Some(ref pbuf) = self.preview_buf {
                    let frames = pbuf.frames();
                    let idx = self.preview_pos as usize;
                    if idx + 1 < frames {
                        let frac = (self.preview_pos - idx as f64) as f32;
                        let pl = pbuf.data[idx * 2] * (1.0 - frac) + pbuf.data[(idx + 1) * 2] * frac;
                        let pr = pbuf.data[idx * 2 + 1] * (1.0 - frac)
                            + pbuf.data[(idx + 1) * 2 + 1] * frac;
                        dry_l += pl * 0.75;
                        dry_r += pr * 0.75;
                        self.preview_pos += (pbuf.sample_rate as f64) / (self.sample_rate as f64);
                    } else {
                        self.preview_buf = None;
                    }
                }

                let (ol, or) = self.fx_bus.process_sample(
                    dry_l,
                    dry_r,
                    cho_l,
                    cho_r,
                    dly_l,
                    dly_r,
                    rvb_l,
                    rvb_r,
                    bpm,
                    &project.mixer,
                );
                let out_idx = (frame + i) * 2;
                out[out_idx] = ol;
                out[out_idx + 1] = or;

                if (frame + i) % 2 == 0 {
                    self.scope[self.scope_pos] = (ol + or) * 0.5;
                    self.scope_pos = (self.scope_pos + 1) % SCOPE_LEN;
                }
            }
            frame += chunk;
        }
    }
}

/// Called with 0.0..=1.0 as an export advances. Return `false` to cancel it.
pub type ExportProgress<'a> = &'a mut dyn FnMut(f32) -> bool;

fn export_frames(project: &Project, bars: u16, sample_rate: u32) -> usize {
    let bars = bars.clamp(1, 128) as f64;
    let secs = bars * 4.0 * 60.0 / (project.bpm.max(40.0) as f64);
    (secs * sample_rate as f64).round() as usize
}

/// Renders from song row 0, reporting progress several times per second of audio.
fn render_offline(
    project: &Project,
    frames: usize,
    sample_rate: u32,
    progress: ExportProgress,
) -> io::Result<Vec<f32>> {
    const CHUNK_FRAMES: usize = 8192; // multiple of the engine's 64-frame sub-block
    let mut engine = AudioEngine::new(sample_rate);
    engine.start_song(project, 0);
    let mut buf = vec![0.0f32; frames * 2];
    let mut done = 0usize;
    for chunk in buf.chunks_mut(CHUNK_FRAMES * 2) {
        if !progress(done as f32 / frames.max(1) as f32) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "CANCELLED"));
        }
        engine.render(project, chunk);
        done += chunk.len() / 2;
    }
    Ok(buf)
}

/// Offline export of the full song stereo mix for an exact number of 4-beat bars.
pub fn export_stereo_mix(
    project: &Project,
    bars: u16,
    sample_rate: u32,
    out_wav: &Path,
    progress: ExportProgress,
) -> io::Result<usize> {
    let total_frames = export_frames(project, bars, sample_rate);
    let buf = render_offline(project, total_frames, sample_rate, progress)?;
    write_wav_stereo_i16(out_wav, sample_rate, &buf)?;
    Ok(total_frames)
}

/// Offline export of individual stereo stems (`trk1.wav`..`trk8.wav`) for all active tracks.
pub fn export_stems(
    project: &Project,
    bars: u16,
    sample_rate: u32,
    out_dir: &Path,
    progress: ExportProgress,
) -> io::Result<Vec<PathBuf>> {
    std::fs::create_dir_all(out_dir)?;
    let total_frames = export_frames(project, bars, sample_rate);
    let active: Vec<usize> = (0..TRACK_COUNT)
        .filter(|&tr| project.song.iter().any(|row| row[tr] != EMPTY_U8))
        .collect();

    let mut written = Vec::new();
    for (n, &tr) in active.iter().enumerate() {
        let mut isolated = project.clone();
        isolated.mixer.track_muted = [false; TRACK_COUNT];
        isolated.mixer.track_solo = [false; TRACK_COUNT];
        isolated.mixer.track_solo[tr] = true;

        let buf = render_offline(&isolated, total_frames, sample_rate, &mut |f| {
            progress((n as f32 + f) / active.len() as f32)
        })?;
        let path = out_dir.join(format!("trk{}.wav", tr + 1));
        write_wav_stereo_i16(&path, sample_rate, &buf)?;
        written.push(path);
    }
    Ok(written)
}
