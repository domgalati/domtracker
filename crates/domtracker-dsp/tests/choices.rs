//! Renders every control that has choices. This runs on its own, as Braids has one sample rate for
//! the whole process and other tests change it.

use domtracker_core::model::{Instrument, InstrumentKind, Project};
use domtracker_dsp::choices::{runs, step, Control};
use domtracker_dsp::voice::Voice;

/// A note with the same random numbers every time, as each thread has its own.
fn render(inst: &Instrument) -> Vec<f32> {
    std::thread::scope(|s| {
        let job = s.spawn(|| {
            let mut p = Project::default();
            p.instruments[0] = inst.clone();
            let mut voice = Voice::new(44100);
            voice.note_on(&p, 0, 48.0, 1.0, None, None, None);
            let n = if inst.shape == 0x36 { 9000 } else { 3000 };
            (0..n).map(|_| voice.next_frame(&p, 120.0, 6.0, 1.0)[0]).collect()
        });
        job.join().unwrap()
    })
}

fn with(inst: &Instrument, control: Control, v: u8) -> Instrument {
    let mut i = inst.clone();
    *match control {
        Control::Timbre => &mut i.timbre,
        Control::Color => &mut i.color,
        Control::Harmonic => &mut i.harmonic,
    } = v;
    i
}

/// Every control in the app that has choices.
fn all() -> Vec<(Instrument, Control, usize)> {
    let mut all = vec![];
    for (kind, shapes) in [(InstrumentKind::Macrosynth, 61), (InstrumentKind::Wavsynth, 8), (InstrumentKind::Chiptune, 8)] {
        for shape in 0..shapes {
            for control in [Control::Timbre, Control::Color, Control::Harmonic] {
                for harmonic in if shape == 0x36 { vec![0x20, 127, 153, 178, 204, 255] } else { vec![0x80] } {
                    let mut inst = Instrument::default();
                    inst.set_kind(kind);
                    (inst.shape, inst.timbre, inst.color, inst.harmonic) = (shape, 0x90, 0x60, harmonic);
                    (inst.env_attack, inst.env_decay, inst.env_sustain) = (0, 0xFF, 0xFF);
                    if let Some(r) = runs(&inst, control) {
                        all.push((inst, control, r.len()));
                    }
                }
            }
        }
    }
    all
}

#[test]
fn each_step_sounds_different_and_skips_only_repeats() {
    let all = all();
    assert!(all.len() > 30, "{}", all.len());
    std::thread::scope(|s| {
        for part in all.chunks(all.len().div_ceil(8)) {
            s.spawn(move || {
                for (inst, control, n) in part {
                    let name = format!("{} {:02X} {control:?} {:02X}", inst.kind.name(), inst.shape, inst.harmonic);
                    // Both ways through the list reach all of it, and land on the same values
                    let walk = |from: u8, up: bool| {
                        let mut seen = vec![from];
                        loop {
                            let v = *seen.last().unwrap();
                            let next = step(inst, *control, v, up, false);
                            if next == v {
                                return seen;
                            }
                            seen.push(next);
                        }
                    };
                    let up = walk(0, true);
                    let mut down = walk(255, false);
                    down.reverse();
                    assert_eq!((up.len(), &up), (*n, &down), "{name}");

                    // VRC6 rates are close enough for some to come out the same in a short note
                    let close = inst.kind == InstrumentKind::Chiptune && inst.shape == 7;
                    let heard: Vec<_> = up.iter().map(|&v| render(&with(inst, *control, v))).collect();
                    for (i, pair) in heard.windows(2).enumerate() {
                        assert!(close || pair[0] != pair[1], "{name}: {:02X} and {:02X} match", up[i], up[i + 1]);
                    }
                    // The chords and intervals with a slide between them pass over it
                    let slides = inst.kind == InstrumentKind::Macrosynth && matches!(inst.shape, 0x09..=0x0C | 0x28);
                    for (&(from, to), heard) in runs(inst, *control).unwrap().iter().zip(&heard) {
                        for v in [from, to] {
                            assert!(slides || &render(&with(inst, *control, v)) == heard, "{name}: {v:02X} differs");
                        }
                    }
                }
            });
        }
    });
}
