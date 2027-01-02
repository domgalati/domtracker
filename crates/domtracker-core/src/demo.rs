//! The song that opens when there's nothing else to: slow, in D minor, and played mostly on RINGS.
//!
//! `io::create_demo_project` is the one before it. The tests, benchmarks and most of the manual's
//! pictures still use that, so this one can change without disturbing them.

use crate::fx::{FxCmd, FxSlot};
use crate::io::{make_demo_breakbeat, DEMO_BREAK_NAME, DEMO_BREAK_RATE};
use crate::model::*;

const BELLS: u8 = 0;
const PAD: u8 = 1;
const BASS: u8 = 2;
const BREAK: u8 = 3; // where --sample puts its sample
const KICK: u8 = 4;
const SNARE: u8 = 5;
const HAT: u8 = 6;
const PLUCK: u8 = 7;
const SITAR: u8 = 8;
const CHIP: u8 = 9;

/// The chords' roots against D: D, B flat, F and C, a bar each. Parts made of roots, fifths, octaves
/// and ninths are written once in D, and chains move them.
const ROOTS: [i8; 4] = [0, -4, 3, -2];

/// A track with nothing in a song row would loop on its own, so quiet parts are chains of these.
const REST: u8 = 0x3F;

fn fx(cmd: FxCmd, val: u8) -> FxSlot {
    FxSlot::new(cmd, val)
}

fn instruments() -> [Instrument; 10] {
    use InstrumentKind::*;
    let named = |name: &str, kind| {
        let mut i = Instrument { name: name.to_string(), ..Default::default() };
        i.set_kind(kind);
        i
    };
    let sweep = |amount, decay| Modulator {
        kind: ModKind::Envelope,
        dest: ModDest::Cutoff,
        amount,
        rate: 0,
        decay,
        ..Default::default()
    };
    let drift = |dest, amount, rate| Modulator { kind: ModKind::LfoTri, dest, amount, rate, ..Default::default() };
    [
        Instrument {
            timbre: 0x44,
            color: 0x68,
            damp: 0xA8,
            position: 0x48,
            volume: 0x80,
            pan: 0x88,
            delay_send: 0x48,
            reverb_send: 0x70,
            mods: [drift(ModDest::Color, 0x18, 0x30), Modulator::default()],
            ..named("BELLS", Rings)
        },
        // A root, a fifth and a ninth, so it fits every chord
        Instrument {
            timbre: 0x80,
            color: 0x30,
            oscs: [
                Osc { wave: OscWave::Saw, level: 0xA0, tune: 0, fine: -4 },
                Osc { wave: OscWave::Pulse, level: 0x80, tune: 7, fine: 5 },
                Osc { wave: OscWave::Saw, level: 0x60, tune: 14, fine: 3 },
            ],
            env_attack: 0x58,
            env_hold: 0x40,
            env_decay: 0xC0,
            env_sustain: 0xB0,
            env_release: 0x80,
            filter_mode: FilterMode::LowPass24,
            cutoff: 0x68,
            resonance: 0x20,
            volume: 0x78,
            chorus_send: 0x80,
            reverb_send: 0x60,
            mods: [drift(ModDest::Cutoff, 0x18, 0x18), drift(ModDest::Timbre, 0x38, 0x28)],
            ..named("PAD", Analog)
        },
        Instrument {
            color: 0xA0,
            oscs: [
                Osc { wave: OscWave::Saw, level: 0xA0, tune: 0, fine: 0 },
                Osc { wave: OscWave::Sine, level: 0xA0, tune: 0, fine: 0 },
                Osc { wave: OscWave::Saw, level: 0, tune: 0, fine: 0 },
            ],
            env_attack: 0x04,
            env_hold: 0x30,
            env_decay: 0x90,
            env_sustain: 0x60,
            env_release: 0x28,
            filter_mode: FilterMode::LowPass24,
            cutoff: 0x38,
            resonance: 0x50,
            volume: 0xB0,
            mods: [sweep(0x28, 0x50), Modulator::default()],
            ..named("BASS", Analog)
        },
        Instrument {
            sample_slot: Some(0),
            sample_name: DEMO_BREAK_NAME.to_string(),
            beat_sync: BeatSyncMode::Repitch,
            sync_lines: 16,
            slices: 16,
            transpose_enabled: false,
            volume: 0x98,
            reverb_send: 0x30,
            ..named("BREAK", Sampler)
        },
        Instrument {
            shape: 34, // KICK
            timbre: 0x60,
            color: 0x40,
            env_attack: 0,
            env_hold: 0x40,
            env_decay: 0x70,
            volume: 0xFF,
            ..named("KICK", Macrosynth)
        },
        Instrument {
            shape: 36, // SNARE
            timbre: 0x70,
            color: 0x98,
            env_attack: 0,
            env_hold: 0x20,
            env_decay: 0x60,
            volume: 0xD0,
            reverb_send: 0x38,
            ..named("SNARE", Macrosynth)
        },
        Instrument {
            oscs: [
                Osc { wave: OscWave::Noise, level: 0xFF, tune: 0, fine: 0 },
                Osc { wave: OscWave::Saw, level: 0, tune: 0, fine: 0 },
                Osc { wave: OscWave::Saw, level: 0, tune: 0, fine: 0 },
            ],
            color: 0, // no sub
            env_attack: 0,
            env_hold: 0,
            env_decay: 0x28,
            filter_mode: FilterMode::HighPass,
            cutoff: 0xC0,
            volume: 0x6C,
            pan: 0x98,
            ..named("HAT", Analog)
        },
        Instrument {
            shape: 1, // STRING
            timbre: 0x40,
            color: 0x78,
            damp: 0x90,
            position: 0x30,
            volume: 0x80,
            pan: 0x58,
            delay_send: 0x58,
            reverb_send: 0x40,
            mods: [drift(ModDest::Color, 0x28, 0x38), Modulator::default()],
            ..named("PLUCK", Rings)
        },
        Instrument {
            shape: 2, // SYMPATH
            timbre: 0x70,
            color: 0x70,
            damp: 0xB0,
            position: 0x38,
            volume: 0x50,
            pan: 0x78,
            delay_send: 0x40,
            reverb_send: 0x80,
            ..named("SITAR", Rings)
        },
        Instrument {
            shape: 0, // GBPULSE
            timbre: 0x60,
            env_attack: 0,
            env_hold: 0x10,
            env_decay: 0x50,
            volume: 0x40,
            pan: 0xB0,
            delay_send: 0x70,
            reverb_send: 0x30,
            ..named("CHIP", Chiptune)
        },
    ]
}

/// The song DomTracker opens with.
pub fn demo_song() -> Project {
    use FxCmd::*;
    let mut p = Project { name: "LOWTIDE".to_string(), bpm: 92.0, ..Default::default() };
    p.samples.push(make_demo_breakbeat(DEMO_BREAK_RATE));
    p.instruments[..10].clone_from_slice(&instruments());
    // A light swing
    p.grooves[0].steps[..2].copy_from_slice(&[7, 5]);
    p.mixer.master_volume = 0xF0;
    p.mixer.track_volume[0] = 0xFF;
    p.mixer.reverb_size = 0xA8;
    p.mixer.delay_feedback = 0x70;
    // The kick makes room for itself
    (p.mixer.duck_by[3], p.mixer.duck_by[4], p.mixer.duck_by[5]) = (1, 1, 1);
    (p.mixer.duck_amount[3], p.mixer.duck_amount[4], p.mixer.duck_amount[5]) = (0x60, 0x80, 0xB0);

    // Notes as (step, note, velocity)
    let mut phrase = |id: usize, inst: u8, notes: &[(usize, u8, u8)]| {
        for &(step, note, velocity) in notes {
            let row = &mut p.phrases[id].rows[step];
            (row.note, row.velocity, row.instrument) = (note, velocity, inst);
        }
    };
    // 00-03, bells: the tune, then 04-07, its answer an octave up in places
    phrase(0x00, BELLS, &[(0, 74, 0x70), (3, 69, 0x58), (6, 65, 0x60), (10, 69, 0x54), (13, 72, 0x5C)]);
    phrase(0x01, BELLS, &[(0, 74, 0x70), (6, 77, 0x60), (10, 70, 0x58)]);
    phrase(0x02, BELLS, &[(0, 72, 0x70), (3, 69, 0x58), (6, 65, 0x60), (10, 67, 0x54), (13, 69, 0x5C)]);
    phrase(0x03, BELLS, &[(0, 67, 0x70), (4, 64, 0x58), (6, 67, 0x60), (10, 72, 0x60), (14, 72, 0x50)]);
    phrase(0x04, BELLS, &[(0, 81, 0x70), (3, 77, 0x5C), (6, 74, 0x60), (8, 76, 0x58), (10, 77, 0x60), (14, 74, 0x54)]);
    phrase(0x05, BELLS, &[(0, 82, 0x68), (4, 77, 0x5C), (6, 74, 0x60), (12, 72, 0x54), (14, 74, 0x58)]);
    phrase(0x06, BELLS, &[(0, 81, 0x70), (3, 77, 0x5C), (6, 72, 0x60), (10, 77, 0x58), (13, 79, 0x5C)]);
    phrase(0x07, BELLS, &[(0, 79, 0x70), (4, 76, 0x5C), (8, 72, 0x60), (11, 67, 0x54), (14, 72, 0x58)]);
    // 10, pad. 18-1A, bass, all in D
    phrase(0x10, PAD, &[(0, 50, 0x70)]);
    phrase(0x18, BASS, &[(0, 38, 0x78), (3, 38, 0x50), (7, 50, 0x5C), (10, 45, 0x68), (14, 38, 0x54)]);
    phrase(0x19, BASS, &[(0, 38, 0x78), (6, 38, 0x60), (8, 50, 0x58), (10, 45, 0x68), (13, 50, 0x54), (15, 45, 0x50)]);
    phrase(0x1A, BASS, &[(0, 38, 0x70)]);
    // 20-21, kick. 24-26, snare. 28-29, hats
    phrase(0x20, KICK, &[(0, 36, 0x7F), (7, 36, 0x60), (10, 36, 0x78)]);
    phrase(0x21, KICK, &[(0, 36, 0x7F), (3, 36, 0x58), (10, 36, 0x78), (15, 36, 0x58)]);
    phrase(0x24, SNARE, &[(4, 60, 0x78), (12, 60, 0x78)]);
    phrase(0x25, SNARE, &[(4, 60, 0x78), (9, 60, 0x28), (12, 60, 0x78), (15, 60, 0x34)]);
    phrase(0x26, SNARE, &[(0, 60, 0x20), (4, 60, 0x30), (8, 60, 0x40), (10, 60, 0x48), (12, 60, 0x58), (14, 60, 0x68)]);
    for step in 0..16 {
        let loud = [0x60, 0x20, 0x48, 0x2C][step % 4];
        if step % 2 == 0 {
            phrase(0x28, HAT, &[(step, 60, loud)]);
        }
        phrase(0x29, HAT, &[(step, 60, loud)]);
    }
    // 30-33, the break ringing at each root. 34-35, on its own
    for id in 0x30..=0x35 {
        phrase(id, BREAK, &[(0, 60, 0x70)]);
    }
    // 38-39, plucks in D. 3A, the sitar in D. 3C, chip arpeggio in D
    phrase(0x38, PLUCK, &[(0, 62, 0x60), (2, 69, 0x48), (4, 74, 0x54), (6, 76, 0x58), (9, 74, 0x44), (11, 69, 0x48), (14, 62, 0x44)]);
    phrase(0x39, PLUCK, &[(1, 74, 0x48), (3, 69, 0x44), (6, 62, 0x58), (8, 69, 0x48), (10, 76, 0x58), (12, 74, 0x4C), (15, 69, 0x40)]);
    phrase(0x3A, SITAR, &[(0, 62, 0x70), (6, 69, 0x54), (10, 64, 0x58)]);
    phrase(0x3C, CHIP, &[(2, 74, 0x60), (5, 74, 0x40), (10, 74, 0x58), (13, 74, 0x3C)]);

    // A bar's rest, which also ends whatever was held
    p.phrases[REST as usize].rows[0].note = NOTE_OFF;

    // Effects as (phrase, step, column, effect)
    let effects = [
        (0x05, 0, 0, fx(Vib, 0x42)),
        (0x07, 14, 0, fx(Eht, 0xA0)),
        (0x00, 0, 0, fx(Eht, 0x00)),
        // The bass slides up to its octave
        (0x19, 13, 0, fx(Prt, 0x40)),
        // Rolls into the next part
        (0x26, 12, 0, fx(Ret, 0x03)),
        (0x26, 14, 0, fx(Ret, 0x02)),
        (0x29, 14, 0, fx(Dec, 0x58)),
        (0x25, 15, 0, fx(Prb, 0xA0)),
        // The break through RINGS, longer and brighter as it goes
        (0x30, 0, 0, fx(Rsn, 50)),
        (0x31, 0, 0, fx(Rsn, 46)),
        (0x32, 0, 0, fx(Rsn, 53)),
        (0x33, 0, 0, fx(Rsn, 48)),
        (0x30, 0, 1, fx(Rsd, 0x4A)),
        (0x32, 0, 1, fx(Rsd, 0x5B)),
        (0x33, 0, 1, fx(Rsd, 0x4A)),
        (0x33, 12, 0, fx(Tps, 0x04)),
        // Plain again, then chopped
        (0x34, 0, 0, fx(Fxo, 0x00)),
        (0x35, 0, 0, fx(Fxo, 0x00)),
        (0x35, 8, 0, fx(Slc, 0x02)),
        (0x35, 11, 0, fx(Slc, 0x07)),
        (0x35, 12, 0, fx(Slc, 0x04)),
        (0x35, 14, 0, fx(Stu, 0x4A)),
        (0x3C, 2, 0, fx(Arp, 0x7C)),
        (0x3C, 5, 0, fx(Arp, 0x7C)),
        (0x3C, 10, 0, fx(Arp, 0x7C)),
        (0x3C, 13, 0, fx(Arp, 0x7C)),
    ];
    for (id, step, col, slot) in effects {
        p.phrases[id].rows[step].fx[col] = slot;
    }

    // Chains of four bars. The ones that move with the chords take their roots
    let mut chain = |id: usize, phrases: [u8; 4], follows: bool| {
        for (i, phrase) in phrases.into_iter().enumerate() {
            let transpose = if follows { ROOTS[i] } else { 0 };
            p.chains[id].rows[i] = ChainRow { phrase, transpose };
        }
    };
    chain(0x00, [0x00, 0x01, 0x02, 0x03], false);
    chain(0x01, [0x04, 0x05, 0x06, 0x07], false);
    chain(0x02, [0x10; 4], true);
    chain(0x03, [0x18, 0x18, 0x18, 0x19], true);
    chain(0x04, [0x1A; 4], true);
    chain(0x05, [0x20, 0x21, 0x20, 0x21], false);
    chain(0x06, [0x24, 0x25, 0x24, 0x25], false);
    chain(0x07, [REST, REST, REST, 0x26], false);
    chain(0x08, [0x28; 4], false);
    chain(0x09, [0x29; 4], false);
    chain(0x0A, [0x30, 0x31, 0x32, 0x33], false);
    chain(0x0B, [0x34, 0x34, 0x34, 0x35], false);
    chain(0x0C, [0x38, 0x39, 0x38, 0x39], true);
    chain(0x0D, [0x3A; 4], true);
    chain(0x0E, [0x3C; 4], true);
    chain(0x0F, [REST; 4], false);

    const N: u8 = 0x0F;
    //                 kick  snare hats  break bass  pad   bells others
    let song: [[u8; TRACK_COUNT]; 8] = [
        [N, N, N, N, N, 0x02, 0x00, N],
        [N, N, 0x08, N, 0x04, 0x02, 0x00, 0x0C],
        [0x05, 0x06, 0x08, N, 0x03, 0x02, 0x00, N],
        [0x05, 0x06, 0x09, N, 0x03, 0x02, 0x01, 0x0C],
        [N, 0x07, N, 0x0A, 0x04, 0x02, N, 0x0D],
        [0x05, 0x06, 0x09, 0x0B, 0x03, 0x02, 0x00, 0x0E],
        [0x05, 0x06, 0x09, 0x0B, 0x03, 0x02, 0x01, 0x0C],
        [N, N, 0x08, 0x0A, 0x04, 0x02, 0x00, 0x0D],
    ];
    p.song[..song.len()].copy_from_slice(&song);
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_song_comes_back_from_a_file_the_same() {
        let p = demo_song();
        let path = std::env::temp_dir().join("domtracker_demo_song_test.dtr");
        crate::io::save_project(&p, &path).unwrap();
        let mut back = crate::io::load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(back.samples[0].data, p.samples[0].data);
        back.samples = p.samples.clone(); // compared by where they are, not what's in them
        assert!(back.same_content(&p));
    }

    #[test]
    fn every_effect_in_the_demo_song_does_something() {
        let p = demo_song();
        for (id, phrase) in p.phrases.iter().enumerate() {
            let inst = phrase.rows.iter().find(|r| r.instrument != EMPTY_U8).map(|r| r.instrument);
            for f in phrase.rows.iter().flat_map(|r| r.fx).filter(|f| !f.is_empty()) {
                let kind = inst.map(|i| p.instruments[i as usize].kind);
                assert_eq!(f.cmd.check_available(kind, false), Ok(()), "{id:02X} {:?}", f.cmd);
            }
        }
    }
}
