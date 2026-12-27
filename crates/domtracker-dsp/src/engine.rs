//! Top-level real-time audio engine driving Sequencer -> 8 Voices -> Stereo FX Bus.

use domtracker_core::model::{Project, TRACK_COUNT};
use domtracker_core::sequencer::{SeqEvent, Sequencer, TrackPlayhead};

use crate::fx_bus::FxBus;
use crate::voice::Voice;

pub const SCOPE_LEN: usize = 256;

pub struct AudioEngine {
    pub sample_rate: u32,
    pub sequencer: Sequencer,
    voices: [Voice; TRACK_COUNT],
    fx_bus: FxBus,
    events: Vec<SeqEvent>,
    pub track_peaks: [f32; TRACK_COUNT],
    pub scope: [f32; SCOPE_LEN],
    scope_pos: usize,
}

impl AudioEngine {
    pub fn new(sample_rate: u32) -> Self {
        braids_sys::set_host_sample_rate(sample_rate);
        Self {
            sample_rate,
            sequencer: Sequencer::new(sample_rate),
            voices: std::array::from_fn(|_| Voice::new(sample_rate)),
            fx_bus: FxBus::new(sample_rate),
            events: Vec::with_capacity(64),
            track_peaks: [0.0; TRACK_COUNT],
            scope: [0.0; SCOPE_LEN],
            scope_pos: 0,
        }
    }

    pub fn playheads(&self) -> [TrackPlayhead; TRACK_COUNT] {
        self.sequencer.playheads()
    }

    pub fn start_song(&mut self, project: &Project, start_row: usize) {
        self.events.clear();
        self.sequencer.start_song(project, start_row, &mut self.events);
        self.dispatch_events(project);
    }

    pub fn start_phrase(&mut self, project: &Project, track: usize, phrase: u8) {
        self.events.clear();
        self.sequencer
            .start_phrase(project, track, phrase, &mut self.events);
        self.dispatch_events(project);
    }

    pub fn stop(&mut self, project: &Project) {
        self.events.clear();
        self.sequencer.stop(&mut self.events);
        self.dispatch_events(project);
    }

    pub fn audition_note(&mut self, project: &Project, track: usize, instrument: u8, note: u8) {
        let t = track.min(TRACK_COUNT - 1);
        self.voices[t].note_on(project, instrument, note as f32, 0.85, None, None, None);
    }

    fn dispatch_events(&mut self, project: &Project) {
        for ev in self.events.drain(..) {
            match ev {
                SeqEvent::NoteOn {
                    track,
                    instrument,
                    note,
                    velocity,
                    sample_offset,
                    reverse,
                    beat_sync_lines,
                } => {
                    self.voices[track].note_on(
                        project,
                        instrument,
                        note,
                        velocity,
                        sample_offset,
                        reverse,
                        beat_sync_lines,
                    );
                }
                SeqEvent::NoteOff { track } => self.voices[track].note_off(),
                SeqEvent::SetPitch { track, note } => self.voices[track].set_pitch(note),
                SeqEvent::SetVolume { track, volume } => self.voices[track].set_volume(volume),
                SeqEvent::SetPan { track, pan } => self.voices[track].set_pan(pan),
                SeqEvent::SetCutoff { track, cutoff } => self.voices[track].set_cutoff(cutoff),
                SeqEvent::SetResonance { track, res } => self.voices[track].set_resonance(res),
                SeqEvent::SetShape { track, shape } => self.voices[track].set_shape(shape),
                SeqEvent::SetTimbre { track, timbre } => self.voices[track].set_timbre(timbre),
                SeqEvent::SetColor { track, color } => self.voices[track].set_color(color),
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
            }
        }
    }

    /// Renders interleaved stereo `f32` audio into `out` (length must be even).
    /// Steps in 64-frame sub-blocks for tight tick accuracy and low overhead.
    pub fn render(&mut self, project: &Project, out: &mut [f32]) {
        let total_frames = out.len() / 2;
        let any_solo = project.mixer.track_solo.iter().any(|&s| s);
        let avg_ticks = project.grooves[0].avg_ticks_per_line();
        let bpm = self.sequencer.bpm.max(40.0);

        for p in &mut self.track_peaks {
            *p *= 0.85;
        }

        let mut frame = 0;
        while frame < total_frames {
            let chunk = (total_frames - frame).min(64);
            self.events.clear();
            self.sequencer.advance_frames(project, chunk, &mut self.events);
            self.dispatch_events(project);

            for i in 0..chunk {
                let mut dry_l = 0.0f32;
                let mut dry_r = 0.0f32;
                let mut cho_l = 0.0f32;
                let mut cho_r = 0.0f32;
                let mut dly_l = 0.0f32;
                let mut dly_r = 0.0f32;
                let mut rvb_l = 0.0f32;
                let mut rvb_r = 0.0f32;

                for t in 0..TRACK_COUNT {
                    let muted = project.mixer.track_muted[t]
                        || (any_solo && !project.mixer.track_solo[t]);
                    let gain = if muted {
                        0.0
                    } else {
                        project.mixer.track_volume[t] as f32 / 255.0
                    };
                    let v = self.voices[t].next_frame(project, bpm, avg_ticks, gain);
                    let pk = v[0].abs().max(v[1].abs());
                    if pk > self.track_peaks[t] {
                        self.track_peaks[t] = pk;
                    }
                    dry_l += v[0];
                    dry_r += v[1];
                    cho_l += v[2];
                    cho_r += v[3];
                    dly_l += v[4];
                    dly_r += v[5];
                    rvb_l += v[6];
                    rvb_r += v[7];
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

                // Decimate into oscilloscope buffer (~every 2nd sample)
                if (frame + i) % 2 == 0 {
                    self.scope[self.scope_pos] = (ol + or) * 0.5;
                    self.scope_pos = (self.scope_pos + 1) % SCOPE_LEN;
                }
            }
            frame += chunk;
        }
    }
}
