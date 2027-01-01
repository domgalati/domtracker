//! One voice of Mutable Instruments Plaits, with the models that add to Braids and Rings.

use std::ptr::NonNull;

pub const BLOCK_SIZE: usize = 24;

/// In the order the C++ side numbers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Model {
    SixOp1,
    SixOp2,
    SixOp3,
    Chord,
    StringMachine,
    Chiptune,
    Speech,
    Additive,
    Grain,
    WaveTerrain,
    BassDrum,
    SnareDrum,
    HiHat,
}

impl Model {
    pub const ALL: [Model; 13] = [
        Model::SixOp1,
        Model::SixOp2,
        Model::SixOp3,
        Model::Chord,
        Model::StringMachine,
        Model::Chiptune,
        Model::Speech,
        Model::Additive,
        Model::Grain,
        Model::WaveTerrain,
        Model::BassDrum,
        Model::SnareDrum,
        Model::HiHat,
    ];
}

/// In the order of `Model::ALL`.
pub const NAMES: [&str; 13] = [
    "FM BASS", "FM KEYS", "FM PADS", "CHORD", "STRINGS", "CHIP", "SPEECH",
    "ADDITIV", "GRAINS", "TERRAIN", "KICK 2", "SNARE 2", "HIHAT",
];

/// The patches in each FM model, as Plaits names them.
const PATCHES: [[&str; 32]; 3] = [
    [
        "SOLID BASS", "MOOGER LOW", "LEADERTAPE", "MORHOL TB1", "BASS 3", "BILL BASS", "BASS 1",
        "ELEC BASS", "S.BAS 27.7", "RESONANCES", "SYN-BASS 2", "PRC SYNTH1", "CROMA 2", "ANALOG 4",
        "ANALOG A", "ANALOG 6", "CS 80", "INSERT 1", "SPIRAL", "DX-TROTT", "GASHAUS", "RING DING",
        "PAPAGAYO", "WINEGLASS", "AMYTAL", "FAIRLIGHT", "PPG VOL.1", "PPG VOL.2", "FAIRL. 3",
        "VOCODER 2", "SEQUENCE", "BOUNCE 4",
    ],
    [
        "E.PIANO 1", "FENDER 1", "WINTRHODES", "RS-EP C", "MARK III", "CLAV-E.PNO", "SYN-CLAV",
        "CLAVINET", "PIANO 5", "GRD PIANO1", "STEINWAY", "GUIT ACOUS", "SITAR", "KOTO",
        "HARPSICH 1", "CLAV 3", "XYLOPHONE", "MARIMBA", "VIBE 1", "GLOKENSPL", "BELL C", "BELLS",
        "TUB BELLS", "GONG 2", "KETTLE 6", "MID DRM 3", "ORI DRUM 1", "WOOD 6", "LATN DRM 4",
        "CIMBAL", "SYNDM 25.8", "B.DRM-SNAR",
    ],
    [
        "CLICK 124", "HAMMOND 1", "E.ORGAN 3", "60-S ORGAN", "OPTIC 28", "PIPES 1", "PIPES 3",
        "PIPES 2", "JX-33-P", "SOUNDTRACK", "ICE PAD 2", "M1 PADS", "CARLOS 2", "SOFT TOUCH",
        "PLANETS", "CIRRUS", "ENTRIX", "MAL POLY", "TEXTURES 6", "ETHERIAL5A", "AIRY", "BORON A",
        "VANGELIS 1", "STRINGS C", "STRINGS 3", "STRINGS 2", "STRINGS 7", "FULL STRIN", "SYN-ORCH",
        "BRASS 1", "BRASS 6 BC", "BR TRUMPET",
    ],
];

const CHORDS: [&str; 11] = ["OCTAVE", "FIFTH", "SUS4", "MINOR", "MIN 7", "MIN 9", "MIN 11", "6/9", "MAJ 9", "MAJ 7", "MAJOR"];

/// The words in each bank of SPEECH, as Plaits names them, and what to call the bank.
const WORDS: [(&str, &[&str]); 5] = [
    ("COLORS", &[
        "RED", "ORANGE", "YELLOW", "GREEN", "BLUE", "INDIGO", "VIOLET",
    ]),
    ("NUMBERS", &[
        "ZERO", "ONE", "TWO", "THREE", "FOUR", "FIVE", "SIX", "SEVEN", "EIGHT", "NINE", "TEN",
    ]),
    ("LETTERS", &[
        "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S",
        "T", "U", "V", "W", "X", "Y", "Z",
    ]),
    ("NATO", &[
        "ALPHA", "BRAVO", "CHARLIE", "DELTA", "ECHO", "FOXTROT", "GOLF", "HOTEL", "INDIA", "JULIET",
        "KILO", "LIMA", "MIKE", "NOVEMBER", "OSCAR", "PAPA", "QUEBEC", "ROMEO", "SIERRA", "TANGO",
        "UNIFORM", "VICTOR", "WHISKEY", "XRAY", "YANKEE", "ZULU",
    ]),
    ("SYNTH", &[
        "ANALOG", "CIRCUIT", "CLOCK", "CONTROL", "DIGITAL", "ELECTRONIC", "FILTER", "FREQUENCY",
        "GENERATOR", "INSTRUMENT", "KNOB", "MACHINE", "MODULAR", "MODULATOR", "OPERATOR", "OSCILLATOR",
        "PATCH", "SEQUENCER", "SYNTHESIZER", "VCA", "VOLTAGE", "WAVEFORM",
    ]),
];

/// Where each bank of words starts. Below the first are phonemes.
const WORDS_FROM: [u8; 5] = [114, 140, 165, 191, 217];

/// The bank of words that `harmonics` chooses for SPEECH, from 0 to 255, and its name.
pub fn speech_bank(harmonics: u8) -> Option<(usize, &'static str)> {
    let bank = WORDS_FROM.iter().rposition(|&from| harmonics >= from)?;
    Some((bank, WORDS[bank].0))
}

/// The synthesis method that `harmonics` chooses for SPEECH below the words, or the two it blends.
pub fn speech_method(harmonics: u8) -> &'static str {
    match harmonics {
        0 => "FORMANT",
        1..=0x29 => "FORMANT>SAM",
        0x2A => "SAM",
        0x2B..=0x54 => "SAM>LPC",
        _ => "LPC",
    }
}

/// The words that `harmonics` gives SPEECH to choose from with `morph`.
pub fn speech_words(harmonics: u8) -> Option<&'static [&'static str]> {
    speech_bank(harmonics).map(|(bank, _)| WORDS[bank].1)
}

/// The number of the word that `morph` chooses out of `count`, from 0 to 255.
pub fn speech_word(morph: u8, count: usize) -> usize {
    (morph as usize * count / 255).min(count - 1)
}

impl Model {
    /// What `harmonics` chooses between, for the models where it picks one of a list.
    fn choices(self) -> Option<&'static [&'static str]> {
        match self {
            Model::SixOp1 | Model::SixOp2 | Model::SixOp3 => Some(&PATCHES[self as usize]),
            Model::Chord | Model::StringMachine | Model::Chiptune => Some(&CHORDS),
            _ => None,
        }
    }

    /// How many patches or chords there are, for the models that choose one.
    pub fn choice_count(self) -> Option<usize> {
        self.choices().map(<[_]>::len)
    }

    /// The patch or chord that `harmonics` chooses, from 0 to 255.
    pub fn choice(self, harmonics: u8) -> Option<&'static str> {
        self.choices().map(|list| list[harmonics as usize * list.len() / 256])
    }
}

/// All from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub harmonics: f32,
    pub timbre: f32,
    pub morph: f32,
}

#[repr(C)]
struct PlaitsVoice {
    _private: [u8; 0],
}

extern "C" {
    fn plaits_new() -> *mut PlaitsVoice;
    fn plaits_free(h: *mut PlaitsVoice);
    fn plaits_init(h: *mut PlaitsVoice, model: i32);
    fn plaits_strike(h: *mut PlaitsVoice);
    fn plaits_release(h: *mut PlaitsVoice);
    fn plaits_render(h: *mut PlaitsVoice, note: f32, settings: *const f32, out: *mut f32, aux: *mut f32);
}

pub struct Plaits {
    ptr: NonNull<PlaitsVoice>,
    model: Model,
}

// Each voice owns its state and only reads shared tables. Each thread has its own noise generator.
unsafe impl Send for Plaits {}

impl Plaits {
    pub fn new(model: Model) -> Self {
        let ptr = NonNull::new(unsafe { plaits_new() }).expect("plaits_new returned null");
        let mut plaits = Self { ptr, model };
        plaits.init(model);
        plaits
    }

    /// Changes model, and silences whatever was sounding.
    pub fn init(&mut self, model: Model) {
        self.model = model;
        unsafe { plaits_init(self.ptr.as_ptr(), model as i32) };
    }

    /// Starts a note at the next block, and holds it until `release`.
    pub fn strike(&mut self) {
        unsafe { plaits_strike(self.ptr.as_ptr()) };
    }

    pub fn release(&mut self) {
        unsafe { plaits_release(self.ptr.as_ptr()) };
    }

    /// The next block at a MIDI note. `aux` gets the model's other version of the sound, which is the
    /// right side of `StringMachine`.
    pub fn render_block(&mut self, note: f32, s: Settings, out: &mut [f32; BLOCK_SIZE], aux: &mut [f32; BLOCK_SIZE]) {
        let mut settings = [s.harmonics, s.timbre, s.morph].map(|v| v.clamp(0.0, 1.0));
        if let Some(list) = self.model.choices() {
            // The module's steps blur at their edges. Aiming for the middle of one always gets it
            let at = (settings[0] * 255.0).round() as usize * list.len() / 256;
            settings[0] = (at as f32 + 0.5) / (list.len() as f32 * 1.02);
        }
        let note = note.clamp(0.0, 127.0);
        unsafe { plaits_render(self.ptr.as_ptr(), note, settings.as_ptr(), out.as_mut_ptr(), aux.as_mut_ptr()) };
    }
}

impl Drop for Plaits {
    fn drop(&mut self) {
        unsafe { plaits_free(self.ptr.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIDDLE: Settings = Settings { harmonics: 0.5, timbre: 0.5, morph: 0.5 };

    fn play(model: Model, note: f32, s: Settings, secs: f32, strikes: usize) -> Vec<f32> {
        let mut plaits = Plaits::new(model);
        let blocks = (secs * 44100.0) as usize / BLOCK_SIZE;
        let mut all = vec![];
        for b in 0..blocks {
            if b % (blocks / strikes) == 0 {
                plaits.strike();
            }
            let (mut out, mut aux) = ([0.0; BLOCK_SIZE], [0.0; BLOCK_SIZE]);
            plaits.render_block(note, s, &mut out, &mut aux);
            all.extend(out);
        }
        all
    }

    /// How far the sound repeats itself after `lag` samples, from -1 to 1.
    fn repeats(sound: &[f32], lag: f32) -> f32 {
        let (whole, part) = (lag as usize, lag.fract());
        let (mut xy, mut xx, mut yy) = (0.0, 0.0, 0.0);
        for i in 0..sound.len() - whole - 1 {
            let (x, y) = (sound[i], sound[i + whole] * (1.0 - part) + sound[i + whole + 1] * part);
            (xy, xx, yy) = (xy + x * y, xx + x * x, yy + y * y);
        }
        xy / (xx * yy).sqrt().max(1e-9)
    }

    #[test]
    fn every_model_makes_a_sound() {
        for model in Model::ALL {
            let out = play(model, 48.0, MIDDLE, 0.5, 1);
            let peak = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(peak > 0.05, "{model:?} only reaches {peak}");
        }
    }

    #[test]
    fn plays_in_tune_at_44100() {
        // The ones with a single steady pitch. Out to 200 cents, so the module's 48000 would show
        for model in [Model::Grain, Model::WaveTerrain, Model::Additive] {
            for note in [45.0f32, 57.0] {
                let out = play(model, note, Settings { timbre: 0.3, ..MIDDLE }, 1.0, 1);
                let period = 44100.0 / (440.0 * 2f32.powf((note - 69.0) / 12.0));
                let cents = (-100..=100)
                    .map(|c| c as f32 * 2.0)
                    .max_by(|a, b| {
                        // Over several periods, for a sharper answer
                        let at = |c: f32| repeats(&out[22050..33075], 8.0 * period * 2f32.powf(-c / 1200.0));
                        at(*a).total_cmp(&at(*b))
                    })
                    .unwrap();
                assert!(cents.abs() <= 6.0, "{model:?} plays note {note} {cents} cents out");
            }
        }
    }

    #[test]
    fn stays_finite_with_every_setting_at_its_ends() {
        for model in Model::ALL {
            for ends in 0..8 {
                let end = |bit| (ends >> bit & 1) as f32;
                let s = Settings { harmonics: end(0), timbre: end(1), morph: end(2) };
                for note in [0.0, 60.0, 127.0] {
                    let out = play(model, note, s, 0.25, 5);
                    assert!(out.iter().all(|x| x.is_finite()), "{model:?} {s:?} at {note}");
                }
            }
        }
    }
}
