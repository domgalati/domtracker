//! Controls that choose from a list, or move in steps, where several values in a row sound the same.
//!
//! Stepping through one goes from sound to sound rather than value to value.

use domtracker_core::model::{Instrument, InstrumentKind};
use mutable_sys::plaits_model;

use crate::chip::chip_params;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Timbre,
    Color,
    Harmonic,
}

/// Where Braids' FM ratio rests on a useful one. In between it slides from each to the next.
const FM_RATIOS: [(u8, u8); 25] = [
    (0, 4), (36, 39), (70, 73), (76, 79), (88, 91), (96, 99), (108, 111), (114, 117), (126, 129),
    (134, 137), (142, 145), (150, 153), (156, 159), (164, 167), (176, 179), (182, 185), (188, 191),
    (194, 197), (202, 205), (210, 213), (216, 219), (224, 227), (230, 233), (238, 241), (250, 255),
];

/// Where SPEECH goes from its voices to whole words, and how many are in each bank.
const WORDS_FROM: u8 = 114;
const WORDS: [usize; 5] = [7, 11, 26, 26, 22];

/// The bank of words at this HARMONIC.
fn bank(harmonic: u8) -> Option<usize> {
    [217, 191, 165, 140, WORDS_FROM].iter().position(|&from| harmonic >= from).map(|i| 4 - i)
}

/// A number for what `v` sounds like, the same for every value that sounds the same and rising with
/// them. `None` if each value has its own sound.
fn choice(inst: &Instrument, control: Control, v: u8) -> Option<usize> {
    let wide = v as usize;
    let of = |n: usize| Some(wide * n / 256);
    match (inst.kind, control) {
        (InstrumentKind::Macrosynth, _) => match (inst.shape, control) {
            (0x04 | 0x10, Control::Color) | (0x1D, Control::Timbre) => Some(wide / 2),
            // The decay, which moves less and less, then holds for good
            (0x20 | 0x21, Control::Timbre) if v >= 250 => Some(128),
            (0x20 | 0x21, Control::Timbre) => Some(127 - ((127 - wide / 2).pow(2) >> 7)),
            // The tuning of the other two oscillators, which both ends of the table repeat
            (0x09..=0x0C, Control::Timbre | Control::Color) => Some(((wide + 1) / 4).clamp(1, 63)),
            (0x19..=0x1B, Control::Color) => {
                Some(FM_RATIOS.iter().find(|r| (r.0..=r.1).contains(&v)).map_or(wide, |r| r.0 as usize))
            }
            (0x1D, Control::Color) => Some(wide / 4),
            (0x1F, Control::Color) => Some(wide / 8),
            (0x25, Control::Color) => Some((wide * 32767 / 255 * 20) >> 15),
            (0x28, Control::Color) => Some(((wide + 8) / 16).min(15)),
            (0x2B, Control::Color) => Some((wide / 8).max(1)),
            (0x36, Control::Color) => {
                let n = WORDS[bank(inst.harmonic)?];
                Some((wide * n / 255).min(n - 1))
            }
            (0x36, Control::Harmonic) => match bank(v) {
                Some(bank) => Some(256 + bank),
                None => Some(wide.min(85)),
            },
            (shape, Control::Harmonic) => of(plaits_model(shape)?.choice_count()?),
            _ => None,
        },
        (InstrumentKind::Wavsynth, Control::Color) if inst.shape % 8 == 3 => Some(wide * 7 / 255),
        (InstrumentKind::Chiptune, Control::Timbre | Control::Color) => {
            let at = |v: u8| chip_params(inst.shape, v, v)[control as usize].as_ref().map(|p| p.1.clone());
            let here = at(v)?;
            // The first value with this name
            (0..=v).rev().take_while(|&v| at(v).as_ref() == Some(&here)).last().map(usize::from)
        }
        _ => None,
    }
}

/// Each run of values that sound the same, as its first and last. `None` if they all differ.
pub fn runs(inst: &Instrument, control: Control) -> Option<Vec<(u8, u8)>> {
    choice(inst, control, 0)?;
    let mut runs: Vec<(u8, u8)> = vec![(0, 0)];
    for v in 1..=255 {
        if choice(inst, control, v) == choice(inst, control, v - 1) {
            runs.last_mut()?.1 = v;
        } else {
            runs.push((v, v));
        }
    }
    Some(runs)
}

/// How many there are to choose from, if it's few enough to be a list.
pub fn list_len(inst: &Instrument, control: Control) -> Option<usize> {
    runs(inst, control).map(|r| r.len()).filter(|&n| n <= 32)
}

/// The fewest choices that a coarse step moves by.
pub const COARSE: usize = 4;

/// `v` turned up or down to the next sound, or by 10 or `COARSE` of them, whichever is further.
pub fn step(inst: &Instrument, control: Control, v: u8, up: bool, coarse: bool) -> u8 {
    let by = |n: u8| if up { v.saturating_add(n) } else { v.saturating_sub(n) };
    let Some(runs) = runs(inst, control) else { return by(if coarse { 16 } else { 1 }) };
    let run_of = |v: u8| runs.iter().position(|r| v <= r.1).unwrap_or(0);
    let (at, last) = (run_of(v), runs.len() - 1);
    let n = if coarse { COARSE.max(run_of(by(16)).abs_diff(at)) } else { 1 };
    let to = if up { (at + n).min(last) } else { at.saturating_sub(n) };
    if to == at {
        return v;
    }
    // The middle, as Plaits holds on to a choice until just past its edge
    match runs[to] {
        (0, _) => 0,
        (_, 255) => 255,
        (from, to) if (from..=to).contains(&0x80) => 0x80,
        (from, to) => from + (to - from) / 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_through_patches_and_chords() {
        let mut inst = Instrument { kind: InstrumentKind::Macrosynth, shape: 0x31, ..Default::default() };
        assert_eq!(list_len(&inst, Control::Harmonic), Some(32));
        let patch = |v: u8| plaits_model(0x31).unwrap().choice(v).unwrap();
        let next = step(&inst, Control::Harmonic, 0, true, false);
        assert_eq!((patch(0), patch(next)), ("E.PIANO 1", "FENDER 1"));
        assert_eq!(patch(step(&inst, Control::Harmonic, 0, true, true)), "MARK III");
        // From anywhere in a patch
        assert_eq!(patch(step(&inst, Control::Harmonic, 7, true, false)), "FENDER 1");
        inst.shape = 0x33;
        assert_eq!(list_len(&inst, Control::Harmonic), Some(11));
        // What has no choices moves as ever
        assert_eq!(list_len(&inst, Control::Timbre), None);
        assert_eq!(step(&inst, Control::Timbre, 0x40, true, false), 0x41);
        assert_eq!(step(&inst, Control::Timbre, 0xF8, true, true), 0xFF);
    }
}
