//! Top-level real-time audio engine driving Sequencer -> 8 Voices -> 8 Roller FX Racks -> Stereo FX Bus.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use domtracker_core::io::write_wav_stereo_i16;
use domtracker_core::model::{Jump, Project, SampleBuffer, EMPTY_U8, TRACK_COUNT};
use domtracker_core::sequencer::{PlayMode, SeqEvent, Sequencer, TrackPlayhead};

use crate::fx_bus::{Frame, FxBus, Sends, BLOCK};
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
    work: Box<Work>,
}

/// One track's part of a block.
#[derive(Clone, Copy)]
struct TrackBlock {
    audio: [Frame; BLOCK],
    /// What its effects send to the delay and reverb, left and right of each, if it's `throwing`.
    throws: [[f32; 4]; BLOCK],
    throwing: bool,
    /// Nothing in it but zeros.
    silent: bool,
    /// No effect was on or fading out.
    plain: bool,
}

/// The block being worked on. Kept from one to the next so it needn't be cleared first.
struct Work {
    tracks: [TrackBlock; TRACK_COUNT],
    sends: Sends,
    /// Where the song is at each frame, in beats.
    beats: [f64; BLOCK],
    levels: [[f32; BLOCK]; TRACK_COUNT],
}

impl Work {
    fn new() -> Box<Self> {
        let silent = TrackBlock {
            audio: [[0.0; 2]; BLOCK],
            throws: [[0.0; 4]; BLOCK],
            throwing: false,
            silent: true,
            plain: true,
        };
        Box::new(Self {
            tracks: [silent; TRACK_COUNT],
            sends: Sends::default(),
            beats: [0.0; BLOCK],
            levels: [[0.0; BLOCK]; TRACK_COUNT],
        })
    }
}

/// What each track costs.
#[derive(Default)]
struct Profile {
    on: bool,
    /// Frames timed.
    frames: u64,
    /// What reading the clock takes, which is part of every time below.
    clock_ns: u64,
    /// Each track's synth, then its effects.
    ns: [[u64; 2]; TRACK_COUNT],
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
    fn process(&mut self, ducks: &[Option<(usize, f32)>; TRACK_COUNT], heard: &[u8], work: &mut Work, frames: usize) {
        for &t in heard {
            let t = t as usize;
            for (&[l, r], out) in work.tracks[t].audio[..frames].iter().zip(&mut work.levels[t]) {
                let now = (l.abs().max(r.abs()) * (1.0 / DUCK_FULL_LEVEL)).min(1.0);
                if now >= self.level[t] {
                    (self.level[t], self.hold[t]) = (now, self.hold_frames);
                } else if self.hold[t] > 0 {
                    self.hold[t] -= 1;
                } else {
                    // The floor keeps silence from slowing the maths down
                    self.level[t] = if self.level[t] > 1e-5 { self.level[t] * self.recovery } else { 0.0 };
                }
                *out = self.level[t];
            }
        }
        for (t, track) in work.tracks.iter_mut().enumerate() {
            if ducks[t].is_none() && self.gain[t] == 1.0 {
                continue;
            }
            for i in 0..frames {
                let want = ducks[t].map_or(1.0, |(by, amount)| 1.0 - amount * work.levels[by][i]);
                let gain = &mut self.gain[t];
                *gain += (want - *gain) * self.attack;
                if (want - *gain).abs() < 1e-5 {
                    *gain = want;
                }
                track.audio[i].iter_mut().for_each(|s| *s *= *gain);
                track.throws[i].iter_mut().for_each(|s| *s *= *gain);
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
            // Room for every track to change everything at once, so it never has to grow while playing
            events: Vec::with_capacity(1024),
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
            work: Work::new(),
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
        let on = self.profile.on;
        let p = std::mem::replace(&mut self.profile, Profile { on, ..Profile::default() });
        let real_ns = p.frames.max(1) as f32 * 1e9 / self.sample_rate as f32;
        p.ns.map(|track| track.map(|ns| ns.saturating_sub(p.clock_ns) as f32 / real_ns))
    }

    /// Plays a block of every track, into `work`.
    fn render_tracks(&mut self, project: &Project, bpm: f32, avg_ticks: f32, gains: &[f32; TRACK_COUNT], frames: usize) {
        let Self { voices, roller, work, profile, .. } = self;
        let mut last = profile.on.then(Instant::now);
        let mut lap = || {
            last.as_mut().map_or(0, |last| {
                let now = Instant::now();
                (now - std::mem::replace(last, now)).as_nanos() as u64
            })
        };
        profile.clock_ns += lap();
        // One track at a time, start to finish. A handheld's cache holds one synth and its effects, but
        // not all eight, so taking turns on every frame would have it fetch them again each time
        for (t, track) in work.tracks.iter_mut().enumerate() {
            let audio = &mut track.audio[..frames];
            let sounding = voices[t].render(project, bpm, avg_ticks, gains[t], audio);
            profile.ns[t][0] += lap();
            track.plain = roller[t].is_idle();
            track.silent = track.plain && !sounding;
            track.throwing = roller[t].render(audio, &mut track.throws[..frames], bpm, &work.beats[..frames]);
            profile.ns[t][1] += lap();
        }
        if profile.on {
            profile.frames += frames as u64;
        }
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

    /// Loops a chain on its own. See [`Sequencer::start_chain`].
    pub fn start_chain(&mut self, project: &Project, track: usize, song_row: usize, chain: u8, chain_row: usize) {
        self.prepare_start(project);
        self.sequencer
            .start_chain(project, track, song_row, chain, chain_row, &mut self.events);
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

    /// Returns what was previewed before, for the caller to drop once it has let go of the engine:
    /// freeing a long sample takes a while, and the sound can't wait.
    pub fn preview_sample(&mut self, buf: SampleBuffer) -> Option<SampleBuffer> {
        self.preview_pos = 0.0;
        self.preview_buf.replace(buf)
    }

    /// Returns what was previewed, as `preview_sample` does.
    pub fn stop_preview(&mut self) -> Option<SampleBuffer> {
        self.preview_pos = 0.0;
        self.preview_buf.take()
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
    /// Steps in blocks of up to `BLOCK` frames for tight tick accuracy and low overhead.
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
            let chunk = (total_frames - frame).min(BLOCK);
            self.events.clear();
            self.sequencer.advance_frames(project, chunk, &mut self.events);
            self.dispatch_events(project);
            // Only events change these, so once a block is enough
            let sends: [[f32; 3]; TRACK_COUNT] = std::array::from_fn(|t| self.voices[t].sends(project));

            for beat in &mut self.work.beats[..chunk] {
                *beat = self.beat_pos;
                self.beat_pos += beats_per_sample;
            }
            self.render_tracks(project, bpm, avg_ticks, &gains, chunk);
            // Before the mutes, so a muted track still ducks others. Stems are made by soloing
            // each track, and would lose their ducking otherwise.
            if ducking {
                self.ducker.process(&ducks, heard, &mut self.work, chunk);
            }

            let mix = out[frame * 2..(frame + chunk) * 2].as_chunks_mut::<2>().0;
            mix.fill([0.0; 2]);
            self.work.sends.clear();
            for t in 0..TRACK_COUNT {
                self.mix_track(t, mute_targets[t], mute_step, sends[t], send_step, mix);
            }
            self.mix_preview(mix);
            self.fx_bus.render(mix, &self.work.sends, bpm, &project.mixer);

            for &[l, r] in mix.iter().skip(frame % 2).step_by(2) {
                self.scope[self.scope_pos] = (l + r) * 0.5;
                self.scope_pos = (self.scope_pos + 1) % SCOPE_LEN;
            }
            frame += chunk;
        }
    }

    /// Adds a track's block to the mix and the sends.
    fn mix_track(&mut self, t: usize, mute_to: f32, mute_step: f32, sends: [f32; 3], send_step: f32, mix: &mut [Frame]) {
        let Work { tracks, sends: bus, .. } = &mut *self.work;
        let track = &mut tracks[t];
        let audio = &mut track.audio[..mix.len()];
        let throws = &mut track.throws[..mix.len()];

        // Mute after the Roller: Stutter, Freeze and friends replay captured audio,
        // so silencing only their input would leave them sounding.
        let mute = &mut self.mute_gain[t];
        if *mute != 1.0 || mute_to != 1.0 {
            for (frame, throw) in audio.iter_mut().zip(throws.iter_mut()) {
                *mute += (mute_to - *mute).clamp(-mute_step, mute_step);
                frame.iter_mut().chain(throw).for_each(|s| *s *= *mute);
            }
        }
        if track.silent {
            self.send_gain[t] = sends;
            return;
        }

        let peak = audio.iter().fold(0.0f32, |m, [l, r]| m.max(l.abs()).max(r.abs()));
        self.track_peaks[t] = self.track_peaks[t].max(peak);
        for (out, frame) in mix.iter_mut().zip(audio.iter()) {
            (out[0], out[1]) = (out[0] + frame[0], out[1] + frame[1]);
        }

        for (k, block) in [&mut bus.chorus, &mut bus.delay, &mut bus.reverb].into_iter().enumerate() {
            let gain = &mut self.send_gain[t][k];
            if track.plain {
                // Straight to the new note's sends, as no effect can be holding an older sound
                *gain = sends[k];
                if *gain != 0.0 {
                    bus.used[k] = true;
                    for (out, frame) in block.iter_mut().zip(audio.iter()) {
                        (out[0], out[1]) = (out[0] + frame[0] * *gain, out[1] + frame[1] * *gain);
                    }
                }
            } else if *gain != 0.0 || sends[k] != 0.0 {
                bus.used[k] = true;
                for (out, frame) in block.iter_mut().zip(audio.iter()) {
                    *gain += (sends[k] - *gain) * send_step;
                    (out[0], out[1]) = (out[0] + frame[0] * *gain, out[1] + frame[1] * *gain);
                }
                // It would never quite get there, and would keep the send effects from resting
                if (sends[k] - *gain).abs() < 1e-6 {
                    *gain = sends[k];
                }
            }
        }
        if track.throwing {
            (bus.used[1], bus.used[2]) = (true, true);
            for (i, &[dl, dr, rl, rr]) in throws.iter().enumerate() {
                (bus.delay[i][0], bus.delay[i][1]) = (bus.delay[i][0] + dl, bus.delay[i][1] + dr);
                (bus.reverb[i][0], bus.reverb[i][1]) = (bus.reverb[i][0] + rl, bus.reverb[i][1] + rr);
            }
        }
    }

    /// Mixes in the sample being previewed, in the sample browser.
    fn mix_preview(&mut self, mix: &mut [Frame]) {
        let Some(buf) = &self.preview_buf else { return };
        let step = buf.sample_rate as f64 / self.sample_rate as f64;
        for out in mix {
            let i = self.preview_pos as usize;
            // Once it's over it stays here in silence, as freeing it is not a job for this thread
            if i + 1 >= buf.frames() {
                return;
            }
            let frac = (self.preview_pos - i as f64) as f32;
            for ch in 0..2 {
                out[ch] += (buf.data[i * 2 + ch] * (1.0 - frac) + buf.data[(i + 1) * 2 + ch] * frac) * 0.75;
            }
            self.preview_pos += step;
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
