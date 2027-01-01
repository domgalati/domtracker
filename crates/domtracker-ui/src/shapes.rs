//! The shape menu: hold Edit on SHAPE, WAVE, MODEL or CHANNEL to compare them by how they work.
//!
//! The specs come from the code that plays each one. Ranges run from a control at 00 to FF.

use domtracker_core::model::{FilterMode, Instrument, InstrumentKind, ModKind, Project};
use domtracker_dsp::chip::{chip_params, CHIP_SHAPES};
use domtracker_dsp::rings::RINGS_MODELS;
use domtracker_dsp::voice::Voice;
use domtracker_dsp::wavsynth::WAVSYNTH_SHAPES;
use domtracker_dsp::choices::Control;
use mutable_sys::plaits::{speech_bank, speech_method, speech_word, speech_words};
use mutable_sys::{plaits_model, MACRO_NAMES};

use crate::framebuffer::{Framebuffer, Theme, FB_W};
use crate::state::{Button, InstPage, Screen, UiAction, UiState};

/// MACROSYN's models by how they make their sound.
const GROUPS: [(&str, &[u8]); 10] = [
    ("ANALOG", &[0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C]),
    ("DIGITAL", &[0x0D, 0x0E, 0x0F, 0x10, 0x11, 0x12, 0x13, 0x14, 0x2E, 0x2F]),
    ("FM", &[0x19, 0x1A, 0x1B, 0x30, 0x31, 0x32]),
    ("FORMANT", &[0x15, 0x16, 0x17, 0x36, 0x38]),
    ("ADDITIVE", &[0x18, 0x37]),
    ("TABLE", &[0x25, 0x26, 0x27, 0x39]),
    ("CHORD", &[0x28, 0x33, 0x34, 0x35]),
    ("PHYSICAL", &[0x1C, 0x1D, 0x1E, 0x1F, 0x20]),
    ("DRUM", &[0x21, 0x22, 0x24, 0x23, 0x3A, 0x3B, 0x3C]),
    ("NOISE", &[0x29, 0x2A, 0x2B, 0x2C, 0x2D]),
];

/// How one works in up to two lines, then what each of its controls does. Empty is no effect.
struct Spec {
    method: &'static str,
    controls: [&'static str; 4],
}

/// Letters that fit beside the list.
#[cfg(test)]
const WIDE: usize = 35;

fn spec(kind: InstrumentKind, shape: u8) -> Spec {
    let (method, controls): (_, &[&str]) = match kind {
        InstrumentKind::Macrosynth => match shape {
            0x00 => ("SAW, NOTCH AFTER EACH RESET (CS-80)", &["NOTCH WIDTH 0-37% OF CYCLE", "NOTCH DEPTH"]),
            0x01 => ("2 OSC CROSSFADE > LP > OVERDRIVE", &["00 TRI, 55 SAW, AA SQR, FF PULSE", "OVERDRIVE MIX 0-100%, LOWERS LP"]),
            0x02 => ("VARIABLE SAW + SQUARE", &["SAW PHASE, PULSE WIDTH 50-1%", "SAW > SQUARE MIX 0-100%"]),
            0x03 => ("SINE + TRIANGLE, EACH WAVEFOLDED", &["FOLD GAIN, LESS FOR HIGH NOTES", "SINE > TRIANGLE MIX 0-100%"]),
            0x04 => ("2 BAND-LIMITED PULSE TRAINS", &["HARMONIC COUNT", "OSC 2 DETUNE 0-100 CENTS"]),
            0x05 => ("SQUARE + SQUARE SUB", &["PULSE WIDTH 50-1%", "SUB: 00 -2 OCT, 80 OFF, FF -1 OCT"]),
            0x06 => ("VARIABLE SAW + SQUARE SUB", &["SAW PHASE", "SUB: 00 -2 OCT, 80 OFF, FF -1 OCT"]),
            0x07 => ("2 SQUARES, OSC 2 HARD-SYNCED TO 1", &["OSC 2 PITCH 0 TO +64 ST", "OSC 1 > OSC 2 MIX 0-100%"]),
            0x08 => ("2 SAWS, OSC 2 HARD-SYNCED TO 1", &["OSC 2 PITCH 0 TO +64 ST", "OSC 1 > OSC 2 MIX 0-100%"]),
            0x09 => ("3 SAWS", TRIPLE),
            0x0A => ("3 SQUARES", TRIPLE),
            0x0B => ("3 TRIANGLES", TRIPLE),
            0x0C => ("3 SINES", TRIPLE),
            0x0D => ("3 SINES MULTIPLIED > OVERDRIVE", &["SINE 2 PITCH -32 TO +32 ST", "SINE 3 PITCH -32 TO +32 ST"]),
            0x0E => ("7 SAWS > HIGHPASS", &["DETUNE 0 TO +-79 CENTS", "HIGHPASS -64 TO +64 ST FROM NOTE"]),
            0x0F => ("SAW > FEEDBACK COMB, 8192 SAMPLES", &["COMB PITCH -64 TO +64 ST", "FEEDBACK -100 TO +100%"]),
            0x10 => ("8-BIT SAW, DECIMATED, 4X SAMPLED", &["SAMPLE RATE, FROM 750 HZ", "BIT MASK 00-7F (XOR, AND)"]),
            0x11 => ("PHASE-RESET SINE, LOWPASS RESPONSE", &["CUTOFF -8 TO +120 ST FROM NOTE", "00 SAW, 80 SQUARE, FF TRIANGLE"]),
            0x12 => ("PHASE-RESET SINE, PEAKING RESPONSE", &["CUTOFF -8 TO +120 ST FROM NOTE", "00 SAW, 80 SQUARE, FF TRIANGLE"]),
            0x13 => ("PHASE-RESET SINE, BANDPASS RESPONSE", &["CUTOFF -8 TO +120 ST FROM NOTE", "00 SAW, 80 SQUARE, FF TRIANGLE"]),
            0x14 => ("PHASE-RESET SINE, HIGHPASS RESPONSE", &["CUTOFF -8 TO +120 ST FROM NOTE", "00 SAW, 80 SQUARE, FF TRIANGLE"]),
            0x15 => ("2 SINE FORMANTS, RESET EACH CYCLE", &["FORMANT 1: 8 HZ-12.9 KHZ", "FORMANT 2: 8 HZ-12.9 KHZ, -6 DB"]),
            0x16 => ("3 FORMANTS, 4-BIT AMPLITUDE\n40 MS RANDOM CONSONANT ON EACH NOTE", &["1 OF 9 VOWELS, BLENDED", "FORMANT SHIFT X1-3.5"]),
            0x17 => ("SAW > 5 BANDPASS FORMANTS", &["VOWEL: A E I O U", "BASS TENOR C-TENOR ALTO SOPRANO"]),
            0x18 => ("12 HARMONICS, 2 PEAKS", &["PEAK 1 AT HARMONIC 1-12", "PEAK 2 LEVEL. WIDEST AT 80"]),
            0x19 => ("2-OP FM, SINES", FM),
            0x1A => ("2-OP FM, CARRIER FEEDS BACK TO\nMODULATOR PHASE", FM),
            0x1B => ("2-OP FM, CARRIER FEEDS BACK TO\nMODULATOR FREQUENCY", FM),
            0x1C => ("KARPLUS-STRONG, 3 VOICES", &["DECAY TIME", "NOISE BURST 12-87% OF STRING"]),
            0x1D => ("BOWED STRING WAVEGUIDE, 2 DELAYS", &["BOW FRICTION 100-26%", "BOW POSITION 2-27% OF STRING"]),
            0x1E => ("REED + BORE WAVEGUIDE", &["BREATH NOISE 85-35%", "LOWPASS -64 TO +64 ST FROM NOTE"]),
            0x1F => ("JET + BORE WAVEGUIDE", &["BREATH NOISE 51-1%", "JET DELAY 19-31% OF BORE"]),
            0x20 => ("11 INHARMONIC SINE PARTIALS", &["DECAY TIME. FF HOLDS", "PARTIALS SPREAD 0 TO +-2 ST"]),
            0x21 => ("6 SINE PARTIALS + RING-MOD NOISE", &["DECAY TIME. FF HOLDS", "NOISE LOWPASS -12 TO +52 ST"]),
            0x22 => ("3 PULSES > RESONANT BP (TR-808)\n+17 ST PITCH ENVELOPE", &["DECAY TIME", "LOWPASS"]),
            0x23 => ("6 SQUARES > BP + CLOCKED NOISE > HP", &["BP AND HP CUTOFF 8 HZ-12.9 KHZ", "SQUARES > NOISE MIX 0-100%"]),
            0x24 => ("2 RESONATORS (+12, +24 ST) + NOISE", &["RESONATOR 1 > 2 BALANCE", "NOISE LEVEL TO 70, 80+ DECAY TIME"]),
            0x25 => ("20 WAVETABLES, 4-16 STEPS, 8-BIT", &["POSITION IN TABLE, BLENDED", "1 OF 20 TABLES"]),
            0x26 => ("16 X 16 GRID OF WAVES, 8-BIT", &["GRID ROW, BLENDED", "GRID COLUMN, BLENDED"]),
            0x27 => ("LINE OF 64 WAVES, 8-BIT", &["POSITION IN LINE", "STEPPED, 40 BLENDED, FF 5-BIT PHASE"]),
            0x28 => ("4-VOICE CHORD, 8-BIT WAVES", &["1 OF 33 WAVES, BLENDED", "1 OF 16 CHORDS"]),
            0x29 => ("WHITE NOISE > STATE-VARIABLE FILTER", &["RESONANCE", "00 LP, 80 BP, FF HP"]),
            0x2A => ("WHITE NOISE > 2 RESONATORS", &["RESONANCE", "RESONATOR 2 PITCH -64 TO +64 ST"]),
            0x2B => ("SAMPLE-AND-HOLD NOISE, 8X NOTE RATE", &["REPEAT RATE OF THE SEQUENCE", "2-32 LEVELS"]),
            0x2C => ("4 SINE GRAINS, RANDOM STARTS", &["GRAIN LENGTH 10.7-0.7 MS", "RANDOM PITCH, UP TO -5 OR +7 ST"]),
            0x2D => ("RANDOM IMPULSES > 3 RESONATORS", &["6-190 IMPULSES PER SECOND", "RANDOM PITCH, UP TO +-16 ST"]),
            0x2E => ("QPSK MODEM: 2 BITS PER SYMBOL", &["SYMBOL RATE -44 TO -12 ST", "DATA BYTE 00-FF"]),
            0x2F => ("SINE KEYED IN MORSE CODE + NOISE", &["DOT LENGTH 123-37 MS", "NOISE FLOOR, DISTORTION"]),
            0x30..=0x32 => ("6-OP FM, 32 ALGORITHMS, 2 VOICES\nDX7 PATCHES, OWN ENVELOPES + LFO", &["MODULATOR LEVEL", "ENVELOPE TIME X1/16-X16", "1 OF 32 PATCHES"]),
            0x33 => ("4-NOTE CHORD, 5 VOICES", &["INVERSION", "ORGAN/STRING MIX, 80+ WAVETABLE", "1 OF 11 CHORDS"]),
            0x34 => ("4-NOTE CHORD, DIVIDE-DOWN SAWS\n> LP > STEREO ENSEMBLE", &["LP +14 TO +134 ST. 80 NO ENSEMBLE", "OCTAVE MIX", "1 OF 11 CHORDS"]),
            0x35 => ("4-NOTE CHORD, 5 SYNCED SQUARES", &["INVERSION", "SYNC RATIO X0.5-X5", "1 OF 11 CHORDS"]),
            0x36 => ("00 FORMANTS, 2A SAM, 55 LPC-10\n70+ 5 BANKS OF LPC-10 WORDS", &["FORMANT SHIFT", "PHONEME OR WORD", "SYNTHESIS METHOD, WORD BANK"]),
            0x37 => ("24 HARMONICS", &["CENTER OF THE PEAK", "SLOPE AROUND IT", "0-16 RIPPLES IN THE SPECTRUM"]),
            0x38 => ("2 FORMANT GRAINS, RESET EACH CYCLE", &["FORMANT 1: 33 HZ-4.2 KHZ", "GRAIN WAVEFORM", "FORMANT 2: -24 TO +24 ST FROM 1"]),
            0x39 => ("ELLIPTICAL PATH OVER A 2D FUNCTION\n2X OVERSAMPLED", &["PATH RADIUS 10-100%", "PATH OFFSET -100 TO +90%", "1 OF 8 FUNCTIONS, BLENDED"]),
            0x3A => ("BRIDGED-T (TR-808) > OVERDRIVE", &["TONE", "DECAY TIME", "ATTACK FM, 40 SELF-FM, 80 OVERDRIVE"]),
            0x3B => ("5 RESONANT MODES + NOISE (TR-808)", &["MODE BALANCE", "DECAY TIME", "MODES > NOISE MIX"]),
            _ => ("6 SQUARES + CLOCKED NOISE > BP > HP\n(TR-808)", &["CUTOFF", "DECAY TIME", "SQUARES > NOISE MIX"]),
        },
        InstrumentKind::Rings => match shape % 3 {
            0 => ("32 BANDPASS MODES, STEREO", &["MODE SPACING, IN TUNE NEAR 40", "HIGH MODE LEVEL AND DECAY", "DECAY TIME", "STRIKE POSITION. 80 CANCELS EVENS"]),
            1 => ("1 DELAY-LINE STRING + DISPERSION", &["DISPERSION, LOWEST NEAR 40", "LOOP LOWPASS CUTOFF", "DECAY TIME", "PLUCK POSITION. 80 CANCELS EVENS"]),
            _ => ("4 DELAY-LINE STRINGS, 1 PLUCKED", &["TUNING OF THE OTHER STRINGS", "LOOP LOWPASS CUTOFF", "DECAY TIME", "PLUCK POSITION. 80 CANCELS EVENS"]),
        },
        InstrumentKind::Wavsynth => match shape % 8 {
            0 => ("PULSE, BAND-LIMITED", &["PULSE WIDTH 6-94%", ""]),
            1 => ("SAW + SQUARE SUB, BAND-LIMITED", &["", "SUB LEVEL, -1 OCT"]),
            2 => ("TRIANGLE > SINE FOLDER", &["FOLD GAIN X1-X4.5", ""]),
            3 => ("2-OP FM, SINES", &["FM INDEX 0-4.5 RAD", "MODULATOR RATIO 1-8, WHOLE"]),
            4 => ("SAMPLE-AND-HOLD NOISE, UNPITCHED", &["", "CLOCK 100-8% OF SAMPLE RATE"]),
            5 => ("3 SAWS, BAND-LIMITED", &["DETUNE +-3 TO +-46 CENTS", ""]),
            6 => ("2 SINES, RING-MODULATED", &["SINE 2 RATIO X0.5-X6", "CARRIER > RING-MOD MIX"]),
            _ => ("SINE > SINE FOLDER + TANH", &["FOLD GAIN X1-X7", "TANH LEVEL 0-100%"]),
        },
        InstrumentKind::Chiptune => match shape % 8 {
            0 => ("GAME BOY CH 1: PULSE, 8 STEPS\n11-BIT TIMER", &["DUTY 12.5, 25, 50, 75%", "SWEEP SHIFT -7 TO +7, 64 HZ"]),
            1 => ("GAME BOY CH 3: 32 STEPS, 4-BIT\n11-BIT TIMER", &["1 OF 8 WAVES", "LEVEL 100, 50, 25%"]),
            2 => ("GAME BOY CH 4: LFSR NOISE", &["15-BIT, 81+ 7-BIT", ""]),
            3 => ("NES PULSE, 8 STEPS, 11-BIT TIMER", &["DUTY 12.5, 25, 50, 25% INVERTED", "SWEEP SHIFT -7 TO +7"]),
            4 => ("NES TRIANGLE, 32 STEPS, 4-BIT", &["", ""]),
            5 => ("NES NOISE, 15-BIT LFSR\n16 RATES", &["LONG, 81+ 93-STEP", ""]),
            6 => ("NES DMC, 1-BIT DELTA, 33.1 KHZ MAX", &["1 OF 4 DRUMS", ""]),
            _ => ("VRC6 SAW, 7 STEPS, 5-BIT OUTPUT", &["STEP 8-63. 43+ OVERFLOWS", ""]),
        },
        _ => ("", &[]),
    };
    let mut all = [""; 4];
    all[..controls.len()].copy_from_slice(controls);
    Spec { method, controls: all }
}

/// What each control does, in few enough letters for the box on INST. Empty is no effect.
fn short(inst: &Instrument) -> &'static [&'static str] {
    let shape = inst.shape;
    match inst.kind {
        InstrumentKind::Macrosynth => match shape {
            0x00 => &["NOTCH WIDTH", "NOTCH DEPTH"],
            0x01 => &["WAVEFORM", "OVERDRIVE"],
            0x02 => &["PULSE WIDTH", "SAW > SQUARE"],
            0x03 => &["FOLD GAIN", "SINE > TRIANGLE"],
            0x04 => &["HARMONIC COUNT", "OSC 2 DETUNE"],
            0x05 => &["PULSE WIDTH", "SUB -2 > -1 OCT"],
            0x06 => &["SAW PHASE", "SUB -2 > -1 OCT"],
            0x07 | 0x08 => &["OSC 2 PITCH", "OSC 1 > OSC 2"],
            0x09..=0x0C => &["OSC 2 PITCH", "OSC 3 PITCH"],
            0x0D => &["SINE 2 PITCH", "SINE 3 PITCH"],
            0x0E => &["DETUNE", "HIGHPASS CUTOFF"],
            0x0F => &["COMB PITCH", "COMB FEEDBACK"],
            0x10 => &["SAMPLE RATE", "BIT MASK"],
            0x11..=0x14 => &["CUTOFF", "WAVEFORM"],
            0x15 => &["FORMANT 1 PITCH", "FORMANT 2 PITCH"],
            0x16 => &["VOWEL", "FORMANT SHIFT"],
            0x17 => &["VOWEL", "VOICE TYPE"],
            0x18 => &["PEAK 1 HARMONIC", "PEAK 2 LEVEL"],
            0x19..=0x1B => &["FM INDEX", "FM RATIO"],
            0x1C => &["DECAY TIME", "BURST LENGTH"],
            0x1D => &["BOW FRICTION", "BOW POSITION"],
            0x1E => &["BREATH NOISE", "LOWPASS CUTOFF"],
            0x1F => &["BREATH NOISE", "JET DELAY"],
            0x20 => &["DECAY TIME", "PARTIAL SPREAD"],
            0x21 => &["DECAY TIME", "NOISE LOWPASS"],
            0x22 => &["DECAY TIME", "LOWPASS CUTOFF"],
            0x23 => &["FILTER CUTOFF", "SQUARES > NOISE"],
            0x24 => &["RESONATOR 1 > 2", "NOISE, 80+ DECAY"],
            0x25 => &["TABLE POSITION", "TABLE"],
            0x26 => &["GRID ROW", "GRID COLUMN"],
            0x27 => &["LINE POSITION", "INTERPOLATION"],
            0x28 => &["WAVE", "CHORD"],
            0x29 => &["RESONANCE", "LP > BP > HP"],
            0x2A => &["RESONANCE", "RESONATOR 2 PITCH"],
            0x2B => &["REPEAT RATE", "LEVEL COUNT"],
            0x2C => &["GRAIN LENGTH", "RANDOM PITCH"],
            0x2D => &["IMPULSE RATE", "RANDOM PITCH"],
            0x2E => &["SYMBOL RATE", "DATA BYTE"],
            0x2F => &["DOT LENGTH", "NOISE, DISTORTION"],
            0x30..=0x32 => &["MODULATOR LEVEL", "ENVELOPE TIME", "PATCH"],
            0x33 => &["INVERSION", "ORGAN > WAVETABLE", "CHORD"],
            0x34 => &["LOWPASS, ENSEMBLE", "OCTAVE MIX", "CHORD"],
            0x35 => &["INVERSION", "SYNC RATIO", "CHORD"],
            0x36 if speech_bank(inst.harmonic).is_some() => &["FORMANT SHIFT", "WORD", "WORD BANK"],
            0x36 => &["FORMANT SHIFT", "PHONEME", "METHOD, WORD BANK"],
            0x37 => &["PEAK CENTER", "PEAK SLOPE", "RIPPLES"],
            0x38 => &["FORMANT 1 PITCH", "GRAIN WAVEFORM", "FORMANT 2 PITCH"],
            0x39 => &["PATH RADIUS", "PATH OFFSET", "FUNCTION"],
            0x3A => &["TONE", "DECAY TIME", "FM, 80+ OVERDRIVE"],
            0x3B => &["MODE BALANCE", "DECAY TIME", "MODES > NOISE"],
            _ => &["CUTOFF", "DECAY TIME", "SQUARES > NOISE"],
        },
        InstrumentKind::Rings => match shape % 3 {
            0 => &["MODE SPACING", "HIGH MODES", "DECAY TIME", "STRIKE POSITION"],
            1 => &["DISPERSION", "LOOP LOWPASS", "DECAY TIME", "PLUCK POSITION"],
            _ => &["STRING TUNING", "LOOP LOWPASS", "DECAY TIME", "PLUCK POSITION"],
        },
        InstrumentKind::Wavsynth => match shape % 8 {
            0 => &["PULSE WIDTH", ""],
            1 => &["", "SUB LEVEL, -1 OCT"],
            2 => &["FOLD GAIN", ""],
            3 => &["FM INDEX", "FM RATIO"],
            4 => &["", "NOISE CLOCK"],
            5 => &["DETUNE", ""],
            6 => &["SINE 2 RATIO", "RING-MOD MIX"],
            _ => &["FOLD GAIN", "TANH LEVEL"],
        },
        InstrumentKind::Analog => &["PULSE WIDTH", "SUB LEVEL, -1 OCT", "OSC 1 FM DEPTH", "OSC 2 FM DEPTH"],
        InstrumentKind::Chiptune => match shape % 8 {
            0 | 3 => &["PULSE WIDTH", "PITCH SWEEP"],
            1 => &["WAVE, 32 STEPS", "VOLUME SHIFT"],
            2 | 5 => &["NOISE LFSR LENGTH"],
            4 => &[],
            6 => &["1-BIT SAMPLE"],
            _ => &["SAW STEP SIZE"],
        },
        _ => &[],
    }
}

const TRIPLE: &[&str] = &["OSC 2 PITCH -24 TO +24 ST", "OSC 3 PITCH -24 TO +24 ST"];
const FM: &[&str] = &["FM INDEX", "MODULATOR RATIO 1/8-X8, STEPPED"];

pub(crate) fn names(kind: InstrumentKind) -> &'static [&'static str] {
    match kind {
        InstrumentKind::Macrosynth => &MACRO_NAMES,
        InstrumentKind::Rings => &RINGS_MODELS,
        InstrumentKind::Wavsynth => &WAVSYNTH_SHAPES,
        InstrumentKind::Chiptune => &CHIP_SHAPES,
        _ => &[],
    }
}

/// The name of what a control's value chooses: an FM patch, a chord, a word, or its bank or voice.
pub(crate) fn choice_name(inst: &Instrument, control: Control, v: u8) -> Option<&'static str> {
    if inst.kind != InstrumentKind::Macrosynth {
        return None;
    }
    match (inst.shape, control) {
        (0x36, Control::Harmonic) => Some(speech_bank(v).map_or(speech_method(v), |(_, name)| name)),
        (0x36, Control::Color) => speech_words(inst.harmonic).map(|words| words[speech_word(v, words.len())]),
        (shape, Control::Harmonic) => plaits_model(shape)?.choice(v),
        _ => None,
    }
}

/// The name of each control, and its value.
fn controls(inst: &Instrument) -> Vec<(&'static str, u8)> {
    match inst.kind {
        InstrumentKind::Rings => {
            vec![("STRUCT", inst.timbre), ("BRIGHT", inst.color), ("DAMP", inst.damp), ("POSITN", inst.position)]
        }
        InstrumentKind::Analog => {
            vec![("WIDTH", inst.timbre), ("SUB", inst.color), ("FM 2>1", inst.fm[0]), ("FM 3>2", inst.fm[1])]
        }
        InstrumentKind::Chiptune => {
            let params = chip_params(inst.shape, inst.timbre, inst.color);
            params.iter().flatten().map(|p| p.0).zip([inst.timbre, inst.color]).collect()
        }
        _ => {
            let mut all = vec![("TIMBRE", inst.timbre), ("COLOR", inst.color)];
            if inst.kind == InstrumentKind::Macrosynth && plaits_model(inst.shape).is_some() {
                all.push(("HARMONIC", inst.harmonic));
            }
            all
        }
    }
}

const NOTE: f32 = 48.0;
const FFT: usize = 4096;
const SCOPE_W: usize = 100;
const BANDS: usize = 52;

/// What the shape sounds like with the instrument's own settings: a C-3 before the envelope,
/// filter and effects.
#[derive(Debug, Clone)]
pub struct Preview {
    /// Lowest and highest in each column, -1..1 of the peak
    scope: Vec<(f32, f32)>,
    /// Whether that's the whole capture, for what has no steady cycle, or just three cycles
    whole: bool,
    /// dB below the strongest, from 40 Hz to 16 kHz
    bands: Vec<f32>,
    peak: f32,
    rms: f32,
}

impl Preview {
    fn of(inst: &Instrument) -> Self {
        // Braids has one rate for the whole app, so this has to use what's playing
        let rate = mutable_sys::host_sample_rate();
        let mut p = Project::default();
        let i = &mut p.instruments[0];
        *i = inst.clone();
        (i.transpose, i.fine_tune, i.filter_mode, i.volume, i.pan) = (0, 0, FilterMode::Off, 0xFF, 0x80);
        (i.env_attack, i.env_hold, i.env_decay, i.env_sustain) = (0, 0, 0xFF, 0xFF);
        i.mods.iter_mut().for_each(|m| m.kind = ModKind::Off);
        let mut voice = Voice::new(rate);
        voice.note_on(&p, 0, NOTE, 1.0, None, None, None);

        let whole = match inst.kind {
            InstrumentKind::Macrosynth => {
                let group = GROUPS[group_of(inst.kind, inst.shape)].0;
                matches!(group, "DRUM" | "NOISE") || inst.shape == 0x2F
            }
            InstrumentKind::Wavsynth => inst.shape == 4,
            InstrumentKind::Chiptune => matches!(inst.shape, 2 | 5 | 6),
            _ => false,
        };
        // What sustains gets 50 ms to settle
        for _ in 0..if whole { 0 } else { rate / 20 } {
            voice.next_frame(&p, 120.0, 6.0, 1.0);
        }
        let x: Vec<f32> = (0..FFT).map(|_| voice.next_frame(&p, 120.0, 6.0, 1.0)).map(|[l, r]| (l + r) / 2.0).collect();
        let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let rms = (x.iter().map(|v| v * v).sum::<f32>() / FFT as f32).sqrt();

        let cycles = (3.0 * rate as f32 / 130.81) as usize;
        let shown = &x[..if whole { FFT } else { cycles.min(FFT) }];
        let scope = (0..SCOPE_W)
            .map(|c| {
                // One more than its share, so that columns join up
                let part = &shown[c * (shown.len() - 1) / SCOPE_W..=(c + 1) * (shown.len() - 1) / SCOPE_W];
                let (lo, hi) = part.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
                (lo / peak.max(1e-5), hi / peak.max(1e-5))
            })
            .collect();

        let power = spectrum(&x);
        let edge = |b: usize| 40.0 * 400f32.powf(b as f32 / BANDS as f32) * FFT as f32 / rate as f32;
        let mut bands: Vec<f32> = (0..BANDS)
            .map(|b| {
                let (from, to) = (edge(b) as usize, (edge(b + 1).ceil() as usize).min(FFT / 2));
                10.0 * power[from.min(to - 1)..to].iter().fold(1e-12f32, |m, &v| m.max(v)).log10()
            })
            .collect();
        let most = bands.iter().copied().fold(f32::MIN, f32::max);
        bands.iter_mut().for_each(|b| *b -= most);
        Self { scope, whole, bands, peak, rms }
    }
}

/// Power at each multiple of rate / FFT, by a radix-2 FFT with a Hann window.
fn spectrum(x: &[f32]) -> Vec<f32> {
    use std::f32::consts::TAU;
    let n = x.len();
    let bits = n.trailing_zeros();
    let mut a = vec![(0.0f32, 0.0f32); n];
    for (i, &v) in x.iter().enumerate() {
        let window = 0.5 - 0.5 * (TAU * i as f32 / n as f32).cos();
        a[i.reverse_bits() >> (usize::BITS - bits)] = (v * window, 0.0);
    }
    let mut len = 2;
    while len <= n {
        let turns: Vec<_> = (0..len / 2).map(|k| (-TAU * k as f32 / len as f32).sin_cos()).collect();
        for part in a.chunks_mut(len) {
            let (even, odd) = part.split_at_mut(len / 2);
            for ((e, o), &(sin, cos)) in even.iter_mut().zip(odd).zip(&turns) {
                let t = (o.0 * cos - o.1 * sin, o.0 * sin + o.1 * cos);
                *o = (e.0 - t.0, e.1 - t.1);
                *e = (e.0 + t.0, e.1 + t.1);
            }
        }
        len *= 2;
    }
    a[..n / 2].iter().map(|(re, im)| re * re + im * im).collect()
}

fn db(v: f32) -> String {
    if v < 1e-4 { "-- DB".into() } else { format!("{:.1} DB", 20.0 * v.log10()) }
}

#[derive(Debug, Clone)]
pub struct ShapePicker {
    /// What it goes back to if it's cancelled
    was: u8,
    preview: Preview,
}

fn group_of(kind: InstrumentKind, shape: u8) -> usize {
    match kind {
        InstrumentKind::Macrosynth => GROUPS.iter().position(|g| g.1.contains(&shape)).unwrap_or(0),
        _ => 0,
    }
}

fn group_shapes(kind: InstrumentKind, group: usize) -> Vec<u8> {
    match kind {
        InstrumentKind::Macrosynth => GROUPS[group].1.to_vec(),
        _ => (0..names(kind).len() as u8).collect(),
    }
}

impl UiState {
    pub(crate) fn on_shape_row(&self, project: &Project) -> bool {
        let inst = &project.instruments[self.inst_id as usize];
        self.screen == Screen::Instrument
            && self.inst_row == 1
            && self.page(inst) == InstPage::Main
            && !names(inst.kind).is_empty()
    }

    pub(crate) fn open_shape_picker(&mut self, project: &mut Project) {
        let inst = &mut project.instruments[self.inst_id as usize];
        let was = inst.shape;
        // Some shapes go round past the last. This is the same sound by its usual number
        inst.shape %= names(inst.kind).len() as u8;
        self.shape_picker = Some(Box::new(ShapePicker { was, preview: Preview::of(inst) }));
    }

    /// The instrument changes as you browse, so a playing song, or the note, lets you hear it.
    pub(crate) fn shape_picker_press(&mut self, project: &mut Project, btn: Button) -> UiAction {
        let Some(picker) = &mut self.shape_picker else { return UiAction::None };
        let inst = &mut project.instruments[self.inst_id as usize];
        let group = group_of(inst.kind, inst.shape);
        let list = group_shapes(inst.kind, group);
        let at = list.iter().position(|&s| s == inst.shape).unwrap_or(0);
        let one_group = inst.kind != InstrumentKind::Macrosynth;
        let beside = |n: usize, len: usize, on: bool| (n + if on { 1 } else { len - 1 }) % len;
        match btn {
            Button::Up | Button::Down => inst.shape = list[beside(at, list.len(), btn == Button::Down)],
            Button::Left | Button::Right if one_group => {
                inst.shape = list[beside(at, list.len(), btn == Button::Right)]
            }
            Button::Left | Button::Right => {
                let group = beside(group, GROUPS.len(), btn == Button::Right);
                // Back to where it was, if that's in there
                let shapes = GROUPS[group].1;
                inst.shape = if shapes.contains(&picker.was) { picker.was } else { shapes[0] };
            }
            Button::Alt => {}
            Button::Opt => {
                inst.shape = picker.was;
                self.shape_picker = None;
                return UiAction::None;
            }
            Button::Play => return UiAction::TogglePlaySong { start_row: self.song_row },
            _ => return UiAction::None,
        }
        if btn != Button::Alt {
            picker.preview = Preview::of(inst);
        }
        UiAction::Audition { track: self.song_track, instrument: self.inst_id, note: self.last_note, jump: None }
    }

    /// The sound's own controls in the box on INST: each one's row and level, and below that what it
    /// does to this shape. Ends by y = 180, and returns where it starts.
    pub(crate) fn draw_own_controls(&self, fb: &mut Framebuffer, inst: &Instrument, x: usize, t: &Theme) -> usize {
        let controls = controls(inst);
        // Two start where three would, so that the envelope stays put from model to model
        let (top, apart) = if controls.len() > 3 { (109, 18) } else { (122, 20) };
        let cols = [t.accent, t.cyan, t.green, t.pink];
        if controls.is_empty() {
            fb.draw_str_px(x, top, "NO CONTROLS", t.faint, None);
        }
        for (i, ((row, val), does)) in controls.iter().zip(short(inst)).enumerate() {
            let y = top + i * apart;
            fb.draw_str_px(x, y, row, t.dim, None);
            if does.is_empty() {
                fb.draw_str_px(x, y + 9, "NO EFFECT", t.faint, None);
            } else {
                fb.draw_blocks(x + 54, y + 1, 8, *val as f32 / 255.0, 5, 5, cols[i], t.border);
                fb.draw_str_px(x, y + 9, does, t.fg, None);
            }
        }
        top
    }

    pub(crate) fn render_shape_picker(&self, fb: &mut Framebuffer, project: &Project, t: &Theme) {
        const X: usize = 6;
        const W: usize = FB_W - 12;
        const LEFT: usize = 90;
        let Some(picker) = &self.shape_picker else { return };
        let inst = &project.instruments[self.inst_id as usize];
        let names = names(inst.kind);
        fb.fill_rect(0, 21, FB_W, 206, t.bg);
        fb.fill_rect(X, 24, W, 200, t.panel);
        fb.draw_rect_outline(X, 24, W, 200, t.accent);

        // The open group between the two that Left and Right lead to
        let group = group_of(inst.kind, inst.shape);
        let mid = X + W / 2;
        if inst.kind == InstrumentKind::Macrosynth {
            let n = GROUPS.len();
            let (title, prev, next) = (GROUPS[group].0, GROUPS[(group + n - 1) % n].0, GROUPS[(group + 1) % n].0);
            fb.draw_str_px(mid - title.len() * 3, 29, title, t.accent, None);
            fb.draw_str_px(X + 6, 29, "←", t.fg, None);
            fb.draw_str_px(X + 14, 29, prev, t.dim, None);
            fb.draw_str_px(X + W - 14 - next.len() * 6, 29, next, t.dim, None);
            fb.draw_str_px(X + W - 12, 29, "→", t.fg, None);
            for i in 0..n {
                let col = if i == group { t.accent } else { t.border_hi };
                fb.fill_rect(mid - (n * 9 - 3) / 2 + i * 9, 39, 6, 2, col);
            }
        } else {
            let title = inst.kind.name();
            fb.draw_str_px(mid - title.len() * 3, 31, title, t.accent, None);
        }
        fb.fill_rect(X + 1, 44, W - 2, 1, t.border);

        for (i, shape) in group_shapes(inst.kind, group).into_iter().enumerate() {
            let y = 50 + i * 13;
            let (id, name) = if shape == inst.shape {
                fb.fill_rect(X + 2, y - 2, LEFT - X - 6, 11, t.accent);
                (t.on_accent, t.on_accent)
            } else if shape == picker.was {
                (t.green, t.green)
            } else {
                (t.cyan, t.fg)
            };
            fb.draw_str_px(X + 5, y, &format!("{shape:02X}"), id, None);
            fb.draw_str_px(X + 21, y, names[shape as usize], name, None);
        }
        fb.fill_rect(LEFT, 45, 1, 178, t.border);

        let x = LEFT + 6;
        let spec = spec(inst.kind, inst.shape);
        for (i, line) in spec.method.lines().enumerate() {
            fb.draw_str_px(x, 49 + i * 9, line, t.fg, None);
        }
        let controls = controls(inst);
        let apart = if controls.len() > 3 { 18 } else { 22 };
        for (i, (name, val)) in controls.iter().enumerate() {
            let y = 69 + i * apart;
            fb.draw_str_px(x, y, name, t.cyan, None);
            fb.draw_str_px(x + 54, y, &format!("{val:02X}"), t.accent, None);
            let control = [Control::Timbre, Control::Color, Control::Harmonic].get(i);
            if let Some(choice) = control.and_then(|&c| choice_name(inst, c, *val)) {
                fb.draw_str_px(x + 72, y, choice, t.accent, None);
            }
            let (about, col) = match spec.controls[i] {
                "" => ("NO EFFECT", t.faint),
                about => (about, t.dim),
            };
            fb.draw_str_px(x, y + 9, about, col, None);
        }

        // Measured from the sound itself
        let (top, h) = (152, 46);
        let p = &picker.preview;
        let span = if p.whole { "4096 SAMPLES" } else { "3 CYCLES" };
        fb.draw_str_px(x, top - 11, span, t.dim, None);
        fb.draw_rect_outline(x, top - 1, SCOPE_W + 2, h + 2, t.border);
        let y_of = |v: f32| top + ((1.0 - v) * 0.5 * (h - 1) as f32).round() as usize;
        for (i, &(lo, hi)) in p.scope.iter().enumerate() {
            fb.draw_line_v(x + 1 + i, y_of(hi), y_of(lo), t.accent);
        }
        let bx = x + SCOPE_W + 7;
        fb.draw_str_px(bx, top - 11, "40 HZ", t.dim, None);
        fb.draw_str_px(bx + 2 * BANDS + 2 - 36, top - 11, "16 KHZ", t.dim, None);
        fb.draw_rect_outline(bx, top - 1, 2 * BANDS + 2, h + 2, t.border);
        for (i, &band) in p.bands.iter().enumerate() {
            let tall = ((1.0 + band / 72.0).clamp(0.0, 1.0) * h as f32) as usize;
            fb.fill_rect(bx + 1 + i * 2, top + h - tall, 1, tall, t.cyan);
        }
        fb.draw_str_px(x, top + h + 5, &format!("C-3  PEAK {}  RMS {}", db(p.peak), db(p.rms)), t.fg, None);
        fb.draw_str_px(x, top + h + 15, "SPECTRUM: 72 DB RANGE", t.dim, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domtracker_core::io::create_demo_project;

    const KINDS: [InstrumentKind; 4] =
        [InstrumentKind::Macrosynth, InstrumentKind::Rings, InstrumentKind::Wavsynth, InstrumentKind::Chiptune];

    #[test]
    fn every_model_is_in_one_group_that_fits() {
        let mut all: Vec<u8> = GROUPS.iter().flat_map(|g| g.1.iter().copied()).collect();
        all.sort();
        assert_eq!(all, (0..MACRO_NAMES.len() as u8).collect::<Vec<_>>());
        assert!(GROUPS.iter().all(|g| g.1.len() <= 13));
    }

    #[test]
    fn specs_fit_and_cover_every_control() {
        for kind in KINDS {
            for shape in 0..names(kind).len() as u8 {
                let spec = spec(kind, shape);
                let name = names(kind)[shape as usize];
                assert!((1..=2).contains(&spec.method.lines().count()), "{name}");
                for line in spec.method.lines().chain(spec.controls) {
                    assert!(line.len() <= WIDE, "{name}: {line}");
                }
                let inst = Instrument { kind, shape, ..Default::default() };
                let n = controls(&inst).len();
                assert!(spec.controls[n..].iter().all(|c| c.is_empty()), "{name} has too many");
                if matches!(kind, InstrumentKind::Macrosynth | InstrumentKind::Rings) {
                    assert!(spec.controls[..n].iter().all(|c| !c.is_empty()), "{name} has too few");
                }
            }
        }
    }

    #[test]
    fn the_box_on_inst_names_every_control() {
        for kind in KINDS.into_iter().chain([InstrumentKind::Analog]) {
            for shape in 0..names(kind).len().max(1) as u8 {
                let inst = Instrument { kind, shape, ..Default::default() };
                let short = short(&inst);
                let name = format!("{} {shape:02X}", kind.name());
                assert_eq!(short.len(), controls(&inst).len(), "{name}");
                assert!(short.iter().all(|s| s.len() <= 17), "{name}: {short:?}");
                if kind != InstrumentKind::Analog {
                    // The menu agrees about what has no effect
                    for (a, b) in short.iter().zip(spec(kind, shape).controls) {
                        assert_eq!(a.is_empty(), b.is_empty(), "{name}");
                    }
                }
            }
        }
    }

    #[test]
    fn controls_marked_as_no_effect_have_none() {
        let render = |inst: &Instrument| {
            let p = Preview::of(inst);
            (p.scope, p.rms)
        };
        for kind in [InstrumentKind::Wavsynth, InstrumentKind::Chiptune] {
            for shape in 0..8 {
                for which in 0..2 {
                    let at = |v: u8| {
                        let mut i = Instrument { kind, shape, timbre: 0x40, color: 0x80, ..Default::default() };
                        *if which == 0 { &mut i.timbre } else { &mut i.color } = v;
                        render(&i)
                    };
                    let same = [0x00, 0x60, 0xFF].map(at).windows(2).all(|w| w[0] == w[1]);
                    let none = spec(kind, shape).controls[which].is_empty();
                    assert_eq!(same, none, "{} control {which}", names(kind)[shape as usize]);
                }
            }
        }
    }

    #[test]
    fn previews_show_the_sound() {
        // A sine: one strong band at 131 Hz
        let sine = Instrument { kind: InstrumentKind::Wavsynth, shape: 3, timbre: 0, ..Default::default() };
        let p = Preview::of(&sine);
        let strongest = p.bands.iter().position(|&b| b == 0.0).unwrap();
        assert_eq!(strongest, ((130.81f32 / 40.0).ln() / 400f32.ln() * BANDS as f32) as usize);
        assert!(p.bands[BANDS / 2..].iter().all(|&b| b < -50.0), "{:?}", p.bands);
        assert!((p.peak / p.rms - 2f32.sqrt()).abs() < 0.03, "{} {}", p.peak, p.rms);
        for kind in KINDS {
            for shape in 0..names(kind).len() as u8 {
                let mut inst = Instrument::default();
                inst.set_kind(kind);
                inst.shape = shape;
                let p = Preview::of(&inst);
                assert!(p.bands.iter().chain([&p.peak, &p.rms]).all(|v| v.is_finite()));
                // PARTICL waits for a random moment
                assert!(p.rms > 1e-4 || shape == 0x2D, "{} is silent", names(kind)[shape as usize]);
            }
        }
    }

    #[test]
    fn browsing_is_heard_and_opt_puts_it_back() {
        let mut p = create_demo_project(44100);
        p.instruments[9].set_kind(InstrumentKind::Macrosynth);
        p.instruments[9].shape = 0x31;
        let mut ui = UiState { screen: Screen::Instrument, inst_id: 9, inst_row: 1, ..Default::default() };
        let start = p.clone();
        let tap = |ui: &mut UiState, p: &mut Project, b| {
            let a = ui.set_button(b, true, p);
            ui.set_button(b, false, p);
            matches!(a, UiAction::Audition { instrument: 9, .. })
        };

        // Opening it is silent. Then each shape is heard, and so is the Audition button
        assert!(matches!(ui.set_button(Button::Edit, true, &mut p), UiAction::None));
        for (b, shape) in [(Button::Down, 0x32), (Button::Down, 0x19), (Button::Up, 0x32), (Button::Alt, 0x32),
            (Button::Right, 0x15), (Button::Left, 0x31), (Button::Left, 0x0D)] {
            assert!(tap(&mut ui, &mut p, b), "{b:?}");
            assert_eq!(p.instruments[9].shape, shape, "{b:?}");
        }
        // Opt puts it back, leaves nothing to undo, and the D-pad does nothing until Edit is let go
        assert!(!tap(&mut ui, &mut p, Button::Opt));
        assert!(!tap(&mut ui, &mut p, Button::Right));
        ui.set_button(Button::Edit, false, &mut p);
        assert!(p.same_content(&start) && ui.shape_picker.is_none());
        ui.set_button(Button::Alt, true, &mut p);
        ui.set_button(Button::Edit, true, &mut p);
        ui.set_button(Button::Edit, false, &mut p);
        ui.set_button(Button::Alt, false, &mut p);
        assert!(p.same_content(&start), "undid something");

        // Letting go keeps it, as one undo
        ui.set_button(Button::Edit, true, &mut p);
        tap(&mut ui, &mut p, Button::Right);
        tap(&mut ui, &mut p, Button::Down);
        ui.set_button(Button::Edit, false, &mut p);
        assert_eq!((p.instruments[9].shape, ui.shape_picker.is_none()), (0x16, true));
        ui.set_button(Button::Alt, true, &mut p);
        ui.set_button(Button::Edit, true, &mut p);
        assert!(p.same_content(&start));
    }
}
