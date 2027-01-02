//! Songs for timing the engine: the graded STRESS songs, and one-track songs for the probe.

use domtracker_core::fx::{FxCmd, FxCmd::*, FxSlot};
use domtracker_core::model::*;

fn fx(cmd: FxCmd, val: u8) -> FxSlot {
    FxSlot { cmd, val }
}

/// The costliest instrument settings: LP 24 dB with resonance, two LFOs, all three sends.
fn heavy(name: &str, kind: InstrumentKind, shape: u8) -> Instrument {
    Instrument {
        name: name.into(),
        kind,
        shape,
        volume: 0x68,
        env_decay: 0xC0,
        env_sustain: 0x90,
        env_release: 0x30,
        filter_mode: FilterMode::LowPass24,
        cutoff: 0x90,
        resonance: 0x70,
        chorus_send: 0x50,
        delay_send: 0x60,
        reverb_send: 0x70,
        mods: [
            Modulator { kind: ModKind::LfoSine, dest: ModDest::Cutoff, amount: 90, rate: 0x90, ..Default::default() },
            Modulator { kind: ModKind::LfoTri, dest: ModDest::Pan, amount: 60, rate: 0x60, ..Default::default() },
        ],
        ..Default::default()
    }
}

fn stress_instruments() -> [Instrument; TRACK_COUNT] {
    let mut bass = heavy("AN-BASS", InstrumentKind::Analog, 0);
    let waves = [(OscWave::Saw, 0, 0), (OscWave::Saw, 0, 9), (OscWave::Pulse, 12, -6)];
    for (o, (wave, tune, fine)) in bass.oscs.iter_mut().zip(waves) {
        *o = Osc { wave, level: 0xB0, tune, fine };
    }
    bass.color = 0xC0;
    let mut pad = bass.clone();
    pad.name = "AN-PAD".into();
    for (o, w) in pad.oscs.iter_mut().zip([OscWave::Pulse, OscWave::Saw, OscWave::Sine]) {
        o.wave = w;
    }
    pad.env_attack = 0x40;
    pad.filter_mode = FilterMode::LpHp;
    let mut fm = bass.clone();
    fm.name = "AN-FM".into();
    fm.oscs = [OscWave::Triangle, OscWave::Sine, OscWave::Sine].map(|wave| Osc { wave, level: 0xB0, tune: 12, fine: 0 });
    fm.fm = [0x60, 0x40];
    let mut brk = heavy("BREAK", InstrumentKind::Sampler, 0);
    brk.sample_slot = Some(0);
    // The built-in break's name, so the song file asks for it to be made again on loading
    brk.sample_name = "BRK140".into();
    brk.beat_sync = BeatSyncMode::Repitch;
    brk.sync_lines = 16;
    brk.slices = 16;
    brk.filter_mode = FilterMode::BandPass;
    [
        bass,
        pad,
        heavy("BR-ZBPF", InstrumentKind::Macrosynth, 19),
        heavy("BR-ZPKF", InstrumentKind::Macrosynth, 18),
        fm,
        heavy("CH-1", InstrumentKind::Chiptune, 1),
        brk,
        heavy("BR-MORPH", InstrumentKind::Macrosynth, 1),
    ]
}

/// All 8 tracks busy on every step. Level 1 has no Roller effects; 2 adds one colour effect per
/// track; 3 adds three; 4 stacks fifteen and a time effect. The drum track plays the built-in break.
pub fn stress_song(level: usize) -> Project {
    let mut p = Project { name: format!("STRESS{level}"), bpm: 174.0, ..Default::default() };
    for (slot, inst) in p.instruments.iter_mut().zip(stress_instruments()) {
        *slot = inst;
    }
    let stack: [[FxSlot; 3]; 5] = [
        [fx(Pre, 0x40), fx(Drv, 0x46), fx(Det, 0x44)],
        [fx(Rng, 0x23), fx(Cmb, 0x34), fx(Jet, 0x45)],
        [fx(Wob, 0x46), fx(Hps, 0x22), fx(Shf, 0x73)],
        [fx(Cru, 0xA4), fx(Gat, 0x44), fx(Pch, 0x44)],
        [fx(Lps, 0x84), fx(Eht, 0x40), fx(Rvt, 0x40)],
    ];
    let time_fx = [fx(Frz, 0x88), fx(Slk, 0x88), fx(Tps, 0x60), fx(Aka, 0x88)];
    let roots = [36u8, 48, 60, 60, 72, 72, 60, 67];
    let scale = [0u8, 3, 5, 7, 10, 12, 15, 17];
    for t in 0..TRACK_COUNT {
        let id = t * 3;
        for (s, r) in p.phrases[id].rows.iter_mut().enumerate() {
            r.note = roots[t] + scale[(s * 3 + t) % scale.len()];
            r.instrument = t as u8;
            r.velocity = 0x60 + ((s * 13) % 0x1F) as u8;
            r.fx = [FxSlot::EMPTY; FX_COLS];
            // Something moving on every step
            r.fx[0] = match s % 4 {
                0 => fx(Arp, 0x37),
                1 => fx(Vib, 0x64),
                2 => fx(Ret, 0x03),
                _ => fx(Flt, 0x90),
            };
            if t == 6 {
                r.fx[0] = fx(Slc, (s * 5 % 16) as u8);
            }
            match level {
                2 if s == 0 => r.fx[1] = stack[t % 5][t % 3],
                3 if s == 0 => r.fx = stack[t % 5],
                4 if s < stack.len() => r.fx = stack[s],
                _ => {}
            }
            let tfx = time_fx[t % time_fx.len()];
            if level == 4 && s == 8 {
                r.fx[2] = tfx;
            }
            if level == 4 && s == 12 {
                r.fx[2] = fx(tfx.cmd, 0x00);
            }
        }
        p.chains[id].rows[0] = ChainRow { phrase: id as u8, transpose: 0 };
        p.song[0][t] = id as u8;
    }
    p
}

/// One track playing a note on every step, with `fx` on the first step. No instrument means
/// an empty song, for the idle engine.
pub fn probe_song(inst: Option<Instrument>, fx: &[FxSlot]) -> Project {
    let mut p = Project::default();
    p.samples.push(domtracker_core::io::make_demo_breakbeat(44100));
    let Some(mut inst) = inst else { return p };
    if inst.kind == InstrumentKind::Sampler {
        inst.sample_slot = Some(0);
    }
    p.instruments[0] = inst;
    for (i, r) in p.phrases[0].rows.iter_mut().enumerate() {
        r.note = 48 + (i as u8 * 7) % 24;
        r.instrument = 0;
        if i == 0 {
            for (s, f) in r.fx.iter_mut().zip(fx) {
                *s = *f;
            }
        }
    }
    p.chains[0].rows[0].phrase = 0;
    p.song[0][0] = 0;
    p
}

fn sustained(kind: InstrumentKind, shape: u8) -> Instrument {
    Instrument { kind, shape, env_decay: 0xFF, env_sustain: 0xFF, ..Default::default() }
}

/// Three detuned saws and the sub: the base the Roller effects are timed on.
pub fn probe_analog() -> Instrument {
    let mut an = sustained(InstrumentKind::Analog, 0);
    for o in an.oscs.iter_mut() {
        *o = Osc { wave: OscWave::Saw, level: 0xC0, tune: 0, fine: 7 };
    }
    an.color = 0xFF;
    an
}

pub fn probe_instruments() -> Vec<(String, Instrument)> {
    let mut v = Vec::new();
    for s in 0..48u8 {
        v.push((format!("braids {s:02}"), sustained(InstrumentKind::Macrosynth, s)));
    }
    for s in 0..8u8 {
        v.push((format!("chiptune {s}"), sustained(InstrumentKind::Chiptune, s)));
    }
    for s in 0..3u8 {
        v.push((format!("rings {s}"), sustained(InstrumentKind::Rings, s)));
    }
    v.push(("analog 3 saws + sub".into(), probe_analog()));
    v.push(("analog 3 saws + sub + FM".into(), Instrument { fm: [0xFF; 2], ..probe_analog() }));
    for fm in [FilterMode::LowPass, FilterMode::LowPass24, FilterMode::HighPass, FilterMode::BandPass, FilterMode::LpHp] {
        let mut i = probe_analog();
        i.filter_mode = fm;
        i.cutoff = 0x60;
        i.resonance = 0xC0;
        v.push((format!("analog filter {fm:?}"), i));
    }
    let mut h = heavy("", InstrumentKind::Analog, 0);
    h.oscs = probe_analog().oscs;
    v.push(("analog LP24 + 2 LFOs + 3 sends".into(), h));
    v.push(("sampler".into(), sustained(InstrumentKind::Sampler, 0)));
    v
}

/// The same instrument with its modulators on everything they can move, two at a time, and a filter.
pub fn moving(inst: &Instrument) -> [Instrument; 4] {
    use ModDest::*;
    let pairs = [
        (ModKind::LfoSine, Pitch, ModKind::LfoTri, Pan, FilterMode::Off),
        (ModKind::LfoTri, Cutoff, ModKind::Envelope, Res, FilterMode::LowPass24),
        (ModKind::LfoRampDown, Timbre, ModKind::LfoSine, Color, FilterMode::BandPass),
        (ModKind::LfoSquare, Volume, ModKind::LfoSine, Cutoff, FilterMode::LpHp),
    ];
    pairs.map(|(a, to_a, b, to_b, filter_mode)| Instrument {
        filter_mode,
        cutoff: 0x90,
        resonance: 0x80,
        reverb_send: 0x60,
        mods: [
            Modulator { kind: a, dest: to_a, amount: 70, rate: 0x70, ..Default::default() },
            Modulator { kind: b, dest: to_b, amount: -50, rate: 0xA0, ..Default::default() },
        ],
        ..inst.clone()
    })
}

pub fn roller_cmds() -> [FxCmd; 29] {
    [
        Stu, Rpt, Rls, Frz, Rnd, Tps, Tpu, Spn, Hlf, Dbl, Aka, Slk, Pre, Cru, Drv, Jet, Cmb, Rng, Det, Shf,
        Wob, Gat, Pch, Skp, Lps, Hps, Eht, Rvt, Rsn,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stress_songs_round_trip() {
        let dir = std::env::temp_dir().join(format!("dtbench-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        use domtracker_core::io::{load_project, save_project};
        for level in 1..=4 {
            let (a, b) = (dir.join(format!("A{level}.dtr")), dir.join(format!("B{level}.dtr")));
            save_project(&stress_song(level), &a).unwrap();
            let back = load_project(&a).unwrap();
            assert!(back.instruments[6].sample_slot.is_some(), "the drum track lost its break");
            save_project(&back, &b).unwrap();
            let text = |p: &std::path::Path| std::fs::read_to_string(p).unwrap();
            assert_eq!(text(&a), text(&b), "level {level} changed on the way through a file");
        }
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn levels_add_roller_effects() {
        let roller = |p: &Project| {
            p.phrases.iter().flat_map(|ph| ph.rows.iter()).flat_map(|r| r.fx.iter())
                .filter(|f| roller_cmds().contains(&f.cmd)).count()
        };
        let counts: Vec<usize> = (1..=4).map(|l| roller(&stress_song(l))).collect();
        assert_eq!(counts[0], 0);
        assert!(counts.windows(2).all(|w| w[0] < w[1]), "{counts:?}");
    }
}

