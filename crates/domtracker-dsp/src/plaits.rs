//! The models of MACROSYN that come from Mutable Instruments Plaits.

use mutable_sys::plaits::{Model, Plaits, Settings, BLOCK_SIZE};

use crate::components::DcBlocker;

/// Sits each model level with the ones from Braids.
const GAINS: [f32; Model::ALL.len()] = [
    0.7, 0.7, 0.7, 0.85, 1.8, 1.0, 1.0, // FM, chords, strings, chip and speech
    0.8, 1.2, 0.8, 0.8, 0.8, 1.0, // additive, grains, terrain and drums
];

/// Too quiet to hear, for long enough that it isn't coming back: a quarter of a second.
const SILENT: f32 = 2e-5;
const SILENT_BLOCKS: u32 = 460;

pub struct PlaitsOsc {
    plaits: Plaits,
    /// `None` starts from silence.
    model: Option<Model>,
    /// It was the last of MACROSYN's two sets of models to play.
    playing: bool,
    struck: bool,
    /// Blocks since it could last be heard.
    silent_for: u32,
    left: [f32; BLOCK_SIZE],
    right: [f32; BLOCK_SIZE],
    pos: usize,
    last: (f32, f32),
    dc: [DcBlocker; 2],
    /// Plaits runs at 44100, so at any other rate it's asked for a different note.
    retune: f32,
}

/// Starts something on each note, which would otherwise carry on from wherever it was cut off.
fn is_struck(model: Model) -> bool {
    use Model::*;
    matches!(model, SixOp1 | SixOp2 | SixOp3 | Speech) || is_drum(model)
}

/// Fades by itself, never to return until it's struck again.
fn is_drum(model: Model) -> bool {
    matches!(model, Model::BassDrum | Model::SnareDrum | Model::HiHat)
}

impl PlaitsOsc {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            plaits: Plaits::new(Model::Chord),
            model: None,
            playing: false,
            struck: false,
            silent_for: 0,
            left: [0.0; BLOCK_SIZE],
            right: [0.0; BLOCK_SIZE],
            pos: BLOCK_SIZE,
            last: (0.0, 0.0),
            dc: [DcBlocker::new(sample_rate, 15.0), DcBlocker::new(sample_rate, 15.0)],
            retune: 12.0 * (44100.0 / sample_rate as f32).log2(),
        }
    }

    /// Starts a note. What's `sounding` carries on into it, or else it starts from silence.
    pub fn note(&mut self, sounding: bool) {
        if !(sounding && self.playing) {
            self.start_afresh();
        }
        self.strike();
    }

    fn start_afresh(&mut self) {
        self.model = self.model.filter(|&m| !is_struck(m));
        (self.pos, self.last) = (BLOCK_SIZE, (0.0, 0.0));
        self.dc.iter_mut().for_each(DcBlocker::reset);
    }

    /// Takes effect with the next block.
    pub fn strike(&mut self) {
        self.struck = true;
    }

    /// Lets an FM patch fade the way it was made to.
    pub fn release(&mut self) {
        self.plaits.release();
    }

    /// A Braids model is playing instead.
    pub fn leave(&mut self) {
        self.playing = false;
    }

    fn render(&mut self, model: Model, midi: f32, [harmonics, timbre, morph]: [f32; 3]) {
        let changed = self.model != Some(model);
        if changed {
            self.plaits.init(model);
            self.model = Some(model);
        }
        if self.struck || changed {
            self.plaits.strike();
            (self.struck, self.silent_for) = (false, 0);
        }
        (self.left, self.right) = ([0.0; BLOCK_SIZE], [0.0; BLOCK_SIZE]);
        // Finished drums cost nothing
        if self.silent_for < SILENT_BLOCKS {
            let settings = Settings { harmonics, timbre, morph };
            self.plaits.render_block(midi + self.retune, settings, &mut self.left, &mut self.right);
            let heard = !is_drum(model) || self.left.iter().any(|s| s.abs() > SILENT);
            self.silent_for = if heard { 0 } else { self.silent_for + 1 };
        }
        if model != Model::StringMachine {
            self.right = self.left; // Its other output is a different sound, not another side
        }
        let gain = GAINS[model as usize];
        for (i, (l, r)) in self.left.iter_mut().zip(&mut self.right).enumerate() {
            (*l, *r) = (self.dc[0].process(*l) * gain, self.dc[1].process(*r) * gain);
            if changed {
                // Fade the model it had rather than cut it off with a click
                let fade = 1.0 - (i + 1) as f32 / BLOCK_SIZE as f32;
                (*l, *r) = (*l + self.last.0 * fade, *r + self.last.1 * fade);
            }
        }
    }

    /// `settings` are HARMONIC, TIMBRE and COLOR, from 0 to 1.
    #[inline]
    pub fn next(&mut self, model: Model, midi: f32, settings: [f32; 3]) -> (f32, f32) {
        if !self.playing {
            self.start_afresh();
            self.playing = true;
        }
        if self.pos >= BLOCK_SIZE {
            self.render(model, midi, settings);
            self.pos = 0;
        }
        self.last = (self.left[self.pos], self.right[self.pos]);
        self.pos += 1;
        self.last
    }
}

#[cfg(test)]
mod tests {
    use domtracker_core::fx::{FxCmd, FxSlot};
    use domtracker_core::model::{InstrumentKind, Project, NOTE_OFF};
    use mutable_sys::{MACRO_NAMES, SHAPE_COUNT};

    use super::*;
    use crate::engine::AudioEngine;

    /// A phrase of notes for one MACROSYN instrument that holds them, at 120 BPM so a step is an
    /// eighth of a second. The filter is open and nothing else colours the sound.
    fn play(shape: u8, notes: &[(usize, u8)], secs: f32, edit: impl Fn(&mut Project)) -> Vec<f32> {
        let mut p = Project { bpm: 120.0, ..Default::default() };
        let inst = &mut p.instruments[0];
        inst.set_kind(InstrumentKind::Macrosynth);
        (inst.shape, inst.env_sustain, inst.env_attack) = (shape, 0xFF, 0);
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

    fn peak(stereo: &[f32]) -> f32 {
        stereo.iter().fold(0.0f32, |m, x| m.max(x.abs()))
    }

    const FM_KEYS: u8 = 0x31;
    const CHORD: u8 = 0x33;
    const ADDITIV: u8 = 0x37;
    const KICK_2: u8 = 0x3A;
    const HIHAT: u8 = 0x3C;

    #[test]
    fn every_model_sits_with_the_ones_from_braids() {
        for shape in SHAPE_COUNT as u8..MACRO_NAMES.len() as u8 {
            let (mut sum, mut count) = (0.0, 0.0);
            for (harmonic, v) in [(0x10, 0x30), (0x48, 0xD0), (0x80, 0x80), (0xB8, 0x30), (0xF0, 0xD0)] {
                let out = play(shape, &[(0, 48)], 0.5, |p| {
                    let i = &mut p.instruments[0];
                    (i.harmonic, i.timbre, i.color) = (harmonic, v, v);
                });
                assert!(peak(&out) < 0.6, "{} reaches {}", MACRO_NAMES[shape as usize], peak(&out));
                // Its loudest eighth of a second
                let most = (0..4).map(|n| rms(&out, n as f32 / 8.0, (n + 1) as f32 / 8.0, 0)).fold(1e-4, f32::max);
                (sum, count) = (sum + 20.0 * most.log10(), count + 1.0);
            }
            let db = sum / count;
            println!("{shape:02X} {:<8} {db:.1} dB", MACRO_NAMES[shape as usize]);
            // Braids' synths are mostly from -16 to -24, and its drums from -25 to -31
            assert!(db > -33.0 && db < -15.0, "{} is at {db} dB", MACRO_NAMES[shape as usize]);
        }
    }

    /// How strongly a note sounds, on the left.
    fn strength(stereo: &[f32], note: f32) -> f32 {
        let step = std::f32::consts::TAU * 440.0 * 2f32.powf((note - 69.0) / 12.0) / 44100.0;
        let n = stereo.len() as f32 / 2.0;
        let (mut re, mut im) = (0.0, 0.0);
        for (i, f) in stereo.chunks(2).enumerate() {
            let (sin, cos) = (i as f32 * step % std::f32::consts::TAU).sin_cos();
            let x = f[0] * (1.0 - (i as f32 / n * 2.0 - 1.0).abs());
            (re, im) = (re + x * cos, im + x * sin);
        }
        re.hypot(im) / n
    }

    #[test]
    fn hrm_plays_the_chord_it_names() {
        let (minor, major) = (0x50, 0xF0);
        assert_eq!([minor, major].map(|h| Model::Chord.choice(h)), [Some("MINOR"), Some("MAJOR")]);
        // Set by the instrument, then by a command that the next note goes back from
        let out = play(CHORD, &[(0, 60), (4, 60), (8, 60)], 1.5, |p| {
            (p.instruments[0].harmonic, p.instruments[0].timbre) = (major, 0);
            p.phrases[0].rows[4].fx[0] = FxSlot::new(FxCmd::Hrm, minor);
        });
        for (beat, third, other) in [(0, 4.0, 3.0), (1, 3.0, 4.0), (2, 4.0, 3.0)] {
            let part = &out[beat * 44100 + 4410..(beat + 1) * 44100];
            // Its notes may be in any octave, depending on the inversion
            let heard = |semis: f32| [36.0, 48.0, 60.0].map(|n| strength(part, n + semis)).into_iter().fold(0.0, f32::max);
            assert!(heard(third) > 4.0 * heard(other), "beat {beat}: {} against {}", heard(third), heard(other));
        }
    }

    #[test]
    fn a_finished_drum_goes_quiet_until_it_is_struck_again() {
        for shape in KICK_2..=HIHAT {
            let out = play(shape, &[(0, 60)], 3.6, |p| {
                (p.bpm, p.instruments[0].color) = (60.0, 0x20);
                p.phrases[0].rows[12].fx[0] = FxSlot::new(FxCmd::Trg, 1);
            });
            assert!(rms(&out, 2.8, 2.99, 0) < 1e-5, "{shape:02X} is still working");
            let (first, again) = (rms(&out, 0.0, 0.1, 0), rms(&out, 3.0, 3.1, 0));
            assert!(again > 0.3 * first && first > 0.0, "{shape:02X}: {again} after {first}");
        }
    }

    #[test]
    fn a_note_off_lets_a_patch_fade() {
        let left = |off: bool| {
            let out = play(FM_KEYS + 1, &[(0, 60)], 2.0, |p| {
                p.instruments[0].env_release = 0xFF;
                p.instruments[0].harmonic = 0xC0; // STRINGS 3
                if off {
                    p.phrases[0].rows[4].note = NOTE_OFF;
                }
            });
            rms(&out, 1.5, 2.0, 0)
        };
        assert!(left(true) < 0.5 * left(false), "{} against {}", left(true), left(false));
    }

    #[test]
    fn a_note_after_a_gap_has_nothing_left_of_the_last() {
        // Cut off while still loud, then the same note as if it were the first
        for shape in [FM_KEYS, KICK_2] {
            let note = |row: usize, before: bool| {
                let mut notes = vec![(row, 48)];
                if before {
                    notes.push((0, 55));
                }
                let out = play(shape, &notes, 1.5, |p| {
                    p.instruments[0].color = 0xC0;
                    p.phrases[0].rows[1].fx[0] = FxSlot::new(FxCmd::Kil, 0);
                });
                out[row * 11025..].to_vec()
            };
            let (alone, after) = (note(8, false), note(8, true));
            let most = alone.iter().zip(&after).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(peak(&alone) > 0.05 && most < 0.02 * peak(&alone), "{shape:02X}: {most}");
        }
    }

    #[test]
    fn changing_between_braids_and_plaits_works_either_way() {
        let strike = |shape: u8, shp: Option<u8>| {
            let out = play(shape, &[(0, 48)], 0.5, |p| {
                if let Some(to) = shp {
                    p.phrases[0].rows[0].fx[0] = FxSlot::new(FxCmd::Shp, to);
                }
            });
            rms(&out, 0.05, 0.5, 0)
        };
        for (from, to) in [(0x00, ADDITIV), (ADDITIV, 0x19), (CHORD, ADDITIV)] {
            let (got, want) = (strike(from, Some(to)), strike(to, None));
            assert!((got / want - 1.0).abs() < 0.1, "{from:02X} to {to:02X}: {got}, not {want}");
        }
    }

    #[test]
    fn strings_are_stereo_and_the_rest_are_centred() {
        for shape in SHAPE_COUNT as u8..MACRO_NAMES.len() as u8 {
            let out = play(shape, &[(0, 48)], 0.3, |_| {});
            // 80 is a hair right of the centre
            let tilt = rms(&out, 0.0, 0.3, 1) / rms(&out, 0.0, 0.3, 0);
            let apart = out.chunks(2).any(|f| (f[0] * tilt - f[1]).abs() > 0.01 * peak(&out));
            assert_eq!(apart, shape == 0x34, "{}", MACRO_NAMES[shape as usize]);
        }
    }
}
