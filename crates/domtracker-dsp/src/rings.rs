//! Mutable Instruments Rings as an instrument: something struck or plucked, left to ring.

use mutable_sys::rings::{Model, Rings, Settings, BLOCK_SIZE};

pub const RINGS_MODELS: [&str; 3] = ["MODAL", "STRING", "SYMPATH"];

/// The richest of each that a TrimUI Brick can play on every track, with room for a song.
const MODELS: [Model; 3] = [Model::Modal(32), Model::String, Model::Sympathetic(4)];

/// Rings has two outputs, such as the odd and even harmonics. Hard left and right would leave the
/// fundamental on one side, so each side has some of the other.
const BLEND: f32 = 0.7;
/// Sits each model level with the other synths.
const GAINS: [f32; 3] = [1.0, 1.3, 1.3];

/// Too quiet to hear, for long enough that it isn't coming back: a quarter of a second.
const SILENT: f32 = 2e-5;
const SILENT_BLOCKS: u32 = 460;

pub struct RingsOsc {
    rings: Rings,
    /// `None` starts from silence.
    model: Option<usize>,
    struck: bool,
    /// Blocks since it could last be heard.
    silent_for: u32,
    left: [f32; BLOCK_SIZE],
    right: [f32; BLOCK_SIZE],
    pos: usize,
    last: (f32, f32),
    /// Rings runs at 44100, so at any other rate it's asked for a different note.
    retune: f32,
}

impl RingsOsc {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            rings: Rings::new(MODELS[0]),
            model: None,
            struck: false,
            silent_for: 0,
            left: [0.0; BLOCK_SIZE],
            right: [0.0; BLOCK_SIZE],
            pos: BLOCK_SIZE,
            last: (0.0, 0.0),
            retune: 12.0 * (44100.0 / sample_rate as f32).log2(),
        }
    }

    /// Hits it. What's `ringing` carries on at the new pitch, or else it starts from silence.
    pub fn note(&mut self, ringing: bool) {
        if !ringing {
            (self.model, self.pos, self.last) = (None, BLOCK_SIZE, (0.0, 0.0));
        }
        self.strike();
    }

    /// Takes effect with the next block, half a millisecond away at most.
    pub fn strike(&mut self) {
        self.struck = true;
    }

    fn render(&mut self, shape: u8, midi: f32, settings: Settings) {
        let model = shape as usize % MODELS.len();
        let changed = self.model != Some(model);
        if changed {
            self.rings.init(MODELS[model]);
            self.model = Some(model);
        }
        if self.struck || changed {
            self.rings.strike();
            (self.struck, self.silent_for) = (false, 0);
        }
        (self.left, self.right) = ([0.0; BLOCK_SIZE], [0.0; BLOCK_SIZE]);
        // Finished notes cost nothing
        if self.silent_for < SILENT_BLOCKS {
            self.rings.render_block(midi + self.retune, settings, &mut self.left, &mut self.right);
            let heard = self.left.iter().chain(&self.right).any(|s| s.abs() > SILENT);
            self.silent_for = if heard { 0 } else { self.silent_for + 1 };
        }
        let gain = GAINS[model];
        for (i, (l, r)) in self.left.iter_mut().zip(&mut self.right).enumerate() {
            (*l, *r) = ((*l + *r * BLEND) * gain, (*r + *l * BLEND) * gain);
            if changed {
                // Fade the model it had rather than cut it off with a click
                let fade = 1.0 - (i + 1) as f32 / BLOCK_SIZE as f32;
                (*l, *r) = (*l + self.last.0 * fade, *r + self.last.1 * fade);
            }
        }
    }

    /// `structure`, `brightness`, `damping` and `position` go from 0 to 1.
    #[inline]
    pub fn next(&mut self, shape: u8, midi: f32, [structure, brightness, damping, position]: [f32; 4]) -> (f32, f32) {
        if self.pos >= BLOCK_SIZE {
            self.render(shape, midi, Settings { structure, brightness, damping, position });
            self.pos = 0;
        }
        self.last = (self.left[self.pos], self.right[self.pos]);
        self.pos += 1;
        self.last
    }
}

/// `RSN`: a whole track run through the MODAL model, so its hits and notes set it ringing.
pub struct Resonator {
    rings: Rings,
    /// Sound on its way in, and the last block to come out.
    input: [f32; BLOCK_SIZE],
    left: [f32; BLOCK_SIZE],
    right: [f32; BLOCK_SIZE],
    pos: usize,
    /// The note, structure and damping it has slid to so far.
    at: [f32; 3],
    retune: f32,
}

impl Resonator {
    /// How far it slides towards a new note in one block, for a time constant of 15 ms.
    const GLIDE: f32 = 0.0356;

    pub fn new(sample_rate: u32) -> Self {
        Self {
            rings: Rings::new(MODELS[0]),
            input: [0.0; BLOCK_SIZE],
            left: [0.0; BLOCK_SIZE],
            right: [0.0; BLOCK_SIZE],
            pos: 0,
            at: [0.0; 3],
            retune: 12.0 * (44100.0 / sample_rate as f32).log2(),
        }
    }

    /// Starts from silence, straight at these settings.
    pub fn start(&mut self, settings: [f32; 3]) {
        self.rings.init(MODELS[0]);
        (self.input, self.left, self.right) = ([0.0; BLOCK_SIZE], [0.0; BLOCK_SIZE], [0.0; BLOCK_SIZE]);
        (self.pos, self.at) = (0, settings);
    }

    /// What `x` set ringing, half a millisecond ago. `settings` are the note it rings at, then its
    /// structure and damping from 0 to 1.
    #[inline]
    pub fn next(&mut self, x: f32, settings: [f32; 3]) -> (f32, f32) {
        if self.pos >= BLOCK_SIZE {
            for (at, to) in self.at.iter_mut().zip(settings) {
                *at = if (to - *at).abs() < 1e-3 { to } else { *at + (to - *at) * Self::GLIDE };
            }
            let [note, structure, damping] = self.at;
            let settings = Settings { structure, brightness: 0.5, damping, position: 0.3 };
            (self.left, self.right) = (self.input, [0.0; BLOCK_SIZE]);
            self.rings.render_block(note + self.retune, settings, &mut self.left, &mut self.right);
            self.pos = 0;
        }
        let (l, r) = (self.left[self.pos], self.right[self.pos]);
        self.input[self.pos] = x;
        self.pos += 1;
        (l + r * BLEND, r + l * BLEND)
    }
}

#[cfg(test)]
mod tests {
    use domtracker_core::fx::{FxCmd, FxSlot};
    use domtracker_core::model::{InstrumentKind, Project, NOTE_OFF};

    use super::*;
    use crate::engine::AudioEngine;

    /// A phrase of notes for one RINGS instrument, at 120 BPM so a step is an eighth of a second.
    fn play(model: u8, notes: &[(usize, u8)], secs: f32, edit: impl Fn(&mut Project)) -> Vec<f32> {
        let mut p = Project { bpm: 120.0, ..Default::default() };
        p.instruments[0].set_kind(InstrumentKind::Rings);
        (p.instruments[0].shape, p.instruments[0].timbre) = (model, 0x40);
        for &(row, note) in notes {
            (p.phrases[0].rows[row].note, p.phrases[0].rows[row].instrument) = (note, 0);
        }
        edit(&mut p);
        let mut engine = AudioEngine::new(44100);
        engine.start_phrase(&p, 0, 0);
        let mut buf = vec![0.0f32; (secs * 44100.0) as usize * 2];
        engine.render(&p, &mut buf);
        buf
    }

    fn rms(stereo: &[f32], from: f32, to: f32, side: usize) -> f32 {
        let at = |s: f32| (s * 44100.0) as usize;
        let part = stereo.chunks(2).skip(at(from)).take(at(to - from)).map(|f| f[side]);
        (part.map(|x| x * x).sum::<f32>() / (at(to - from) as f32)).sqrt()
    }

    // Plucks are bursts of noise, different every time, so the limits below leave room for luck

    /// The average of `count` goes, for comparing plucks when one alone could be three times another.
    fn average(count: usize, measure: impl Fn() -> f32) -> f32 {
        (0..count).map(|_| measure()).sum::<f32>() / count as f32
    }

    #[test]
    fn every_model_is_balanced_and_no_louder_than_the_others() {
        for model in 0..3 {
            for note in [36, 60, 84] {
                let out = play(model, &[(0, note)], 1.0, |_| {});
                let (l, r) = (rms(&out, 0.0, 0.5, 0), rms(&out, 0.0, 0.5, 1));
                let peak = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
                println!("{} {note}: left {l:.3} right {r:.3} peak {peak:.2}", RINGS_MODELS[model as usize]);
                assert!((20.0 * (l / r).log10()).abs() < 4.0, "{model} at {note}: left {l} right {r}");
                assert!(peak > 0.03 && peak < 0.6, "{model} at {note}: {l}, peak {peak}");
            }
        }
    }

    #[test]
    fn damp_sets_the_length_and_a_note_off_lets_it_fade() {
        for model in 0..3 {
            let left = |damp: u8, off: bool| {
                let out = play(model, &[(0, 60)], 1.5, |p| {
                    p.instruments[0].damp = damp;
                    if off {
                        p.phrases[0].rows[4].note = NOTE_OFF;
                        p.instruments[0].env_release = 0x20;
                    }
                });
                rms(&out, 1.0, 1.5, 0)
            };
            assert!(left(0xE0, false) > 4.0 * left(0x20, false), "model {model}");
            assert!(left(0xE0, true) < 0.1 * left(0xE0, false), "model {model}");
        }
    }

    #[test]
    fn a_new_note_rings_over_the_last_without_a_click() {
        // Dark, so the strike itself is soft and a jump in the sound would stand out
        for model in 0..3 {
            let jump = |out: &[f32], from: f32, to: f32| {
                let at = |s: f32| (s * 44100.0) as usize * 2;
                let part = &out[at(from)..at(to)];
                part.iter().zip(&part[2..]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
            };
            let dark = |p: &mut Project| (p.instruments[0].color, p.instruments[0].damp) = (0x30, 0xD0);
            // Struck twice at one pitch, against moving everything that's ringing to another
            let [same, moved] = [60, 55].map(|n| average(8, || jump(&play(model, &[(0, 60), (4, n)], 0.9, dark), 0.45, 0.9)));
            println!("click test, model {model}: {same} then {moved}");
            assert!(moved < same * 2.5, "model {model}: {moved} against {same}");
        }
    }

    #[test]
    fn a_faded_note_goes_quiet_until_it_is_struck_again() {
        // Not SYMPATH, whose other strings shimmer on for many seconds whatever its damping
        for model in 0..2 {
            let out = play(model, &[(0, 72)], 3.6, |p| {
                (p.bpm, p.instruments[0].damp) = (60.0, 0);
                p.phrases[0].rows[12].fx[0] = FxSlot::new(FxCmd::Trg, 1);
            });
            assert_eq!(rms(&out, 2.8, 2.99, 0), 0.0, "model {model} is still working");
            let (first, again) = (rms(&out, 0.0, 0.1, 0), rms(&out, 3.0, 3.1, 0));
            assert!(again > 0.05 * first && first > 0.0, "model {model}: {again} after {first}");
        }
    }

    #[test]
    fn changing_model_starts_it_afresh() {
        let loudness = |model: u8, edit: fn(&mut Project)| {
            average(16, || rms(&play(model, &[(0, 60)], 0.5, edit), 0.0, 0.5, 0))
        };
        let a = loudness(1, |_| {});
        let b = loudness(0, |p| p.phrases[0].rows[0].fx[0] = FxSlot::new(FxCmd::Shp, 1));
        assert!(a / b > 0.4 && a / b < 2.5, "SHP 01 plays the string: {a} and {b}");
    }
}
