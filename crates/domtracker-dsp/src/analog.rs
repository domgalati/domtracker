//! ANALOG oscillators: three with a choice of wave, plus a square sub an octave below the first.
//!
//! They run on from note to note instead of starting over, as the originals do, so no two notes
//! begin quite the same. Oscillator 3 can bend 2, and 2 can bend 1, which is FM. There are no wavetables: the whole synth is a few dozen bytes per voice.

use domtracker_core::model::{Osc, OscWave};

use crate::math::{exp2, sin_turns, wrap};

#[derive(Debug, Clone)]
pub struct AnalogOscs {
    phase: [f32; 3],
    sub: f32,
    rng: u32,
    /// The last note and its phase step, which is slow to work out and often stays the same.
    note: (f32, f32),
    /// The same for each oscillator's tuning and its frequency ratio.
    ratios: [(i8, i8, f32); 3],
    /// Each oscillator's latest output and phase step, for bending the one before it.
    last: [(f32, f32); 3],
    /// How far, in cycles, oscillators 1 and 2 are bent from where they'd be on their own.
    bend: [f32; 2],
}

impl Default for AnalogOscs {
    fn default() -> Self {
        Self {
            phase: [0.0, 0.37, 0.71],
            sub: 0.0,
            rng: 0x2545_F491,
            note: (f32::NAN, 0.0),
            ratios: [(0, 0, 1.0); 3],
            last: [(0.0, 0.0); 3],
            bend: [0.0; 2],
        }
    }
}

/// Where the pulse falls, from a width of 0..1. Never so narrow that it disappears.
fn duty(width: f32) -> f32 {
    0.06 + width.clamp(0.0, 1.0) * 0.88
}

/// One cycle of a wave as it's drawn on screen, with hard edges.
pub fn shape(wave: OscWave, phase: f32, width: f32) -> f32 {
    match wave {
        OscWave::Saw => 2.0 * phase - 1.0,
        OscWave::Pulse if phase < duty(width) => 1.0,
        OscWave::Pulse => -1.0,
        OscWave::Triangle => 1.0 - 4.0 * (phase - 0.5).abs(),
        OscWave::Sine => sin_turns(phase as f64) as f32,
        // Any jagged line will do
        OscWave::Noise => ((phase * 997.0).sin() * 4375.8).fract(),
    }
}

/// How far an amount of FM, 0..1, moves the bent oscillator's phase step, for a modulator with a step
/// of `dt`. Going by the modulator's pitch keeps the tone the same up and down the keyboard. The
/// limit stops the highest notes turning to noise.
#[inline]
fn fm_depth(amount: f32, dt: f32) -> f32 {
    (amount * amount * 8.0 * dt).min(0.4)
}

/// Fills `out` with a picture of all three oscillators and the sub, FM included.
pub fn draw_together(oscs: &[Osc; 3], fm: [f32; 2], width: f32, sub: f32, out: &mut [f32]) {
    const FINER: usize = 8;
    let dt = 4.0 / (out.len() * FINER) as f32;
    let steps = [0, 1, 2].map(|i| dt * 2.0f32.powf(oscs[i].tune as f32 / 12.0));
    let mut phase = [0.0f32; 3];
    let mut base = 0.0;
    for v in out.iter_mut() {
        let mut waves = [0.0; 3];
        for _ in 0..FINER {
            waves = [0, 1, 2].map(|i| shape(oscs[i].wave, phase[i], width));
            for i in 0..3 {
                let bend = if i < 2 { waves[i + 1] * fm_depth(fm[i], steps[i + 1]) } else { 0.0 };
                phase[i] = (phase[i] + steps[i] + bend).rem_euclid(1.0);
            }
            base = (base + dt * 0.5) % 1.0;
        }
        *v = sub * shape(OscWave::Pulse, base, 0.5)
            + waves.iter().zip(oscs).map(|(w, o)| w * o.level as f32 / 255.0).sum::<f32>();
    }
}

impl AnalogOscs {
    /// `fm` is how far, 0..1, oscillator 2 bends 1 and 3 bends 2. A modulator's level doesn't matter.
    #[inline]
    pub fn next(&mut self, oscs: &[Osc; 3], fm: [f32; 2], midi: f32, width: f32, sub: f32, sample_rate: f32) -> f32 {
        let levels = oscs.map(|o| o.level as f32);
        self.next_at(oscs, levels, fm, midi, width, sub, sample_rate)
    }

    /// The same, but with levels of 0..255 that can be between two settings.
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub fn next_at(
        &mut self,
        oscs: &[Osc; 3],
        levels: [f32; 3],
        fm: [f32; 2],
        midi: f32,
        width: f32,
        sub: f32,
        sample_rate: f32,
    ) -> f32 {
        if self.note.0 != midi {
            let hz = (440.0 * exp2(((midi - 69.0) / 12.0) as f64)) as f32;
            self.note = (midi, hz / sample_rate);
        }
        let mut sum = 0.0;
        for (i, osc) in oscs.iter().enumerate() {
            let (tune, fine, ratio) = self.ratios[i];
            let ratio = if (tune, fine) == (osc.tune, osc.fine) {
                ratio
            } else {
                let r = 2.0f32.powf((osc.tune as f32 + osc.fine as f32 / 100.0) / 12.0);
                self.ratios[i] = (osc.tune, osc.fine, r);
                r
            };
            let dt = (self.note.1 * ratio).clamp(0.00001, 0.45);
            if i == 0 {
                self.sub = wrap(self.sub + dt * 0.5);
                if sub > 0.0 {
                    sum += sub * square(self.sub, dt * 0.5, 0.5);
                }
            }
            self.last[i].1 = dt;
            let mut step = dt;
            if i < 2 && (fm[i] > 0.0 || self.bend[i] != 0.0) {
                let (v, mod_dt) = self.last[i + 1];
                // The bend leaks away, slowly enough not to be heard. So a modulator that's off-centre
                // can't pull the note out of tune, only shift its phase
                let moved = v * fm_depth(fm[i], mod_dt) - self.bend[i] * mod_dt * 0.3;
                self.bend[i] += moved;
                if self.bend[i].abs() < 1e-5 && fm[i] == 0.0 {
                    self.bend[i] = 0.0;
                }
                step += moved;
            }
            let phase = if step == dt { wrap(self.phase[i] + dt) } else { (self.phase[i] + step).rem_euclid(1.0) };
            self.phase[i] = phase;
            if levels[i] == 0.0 && !(i > 0 && fm[i - 1] > 0.0) {
                continue;
            }
            // Edges are smoothed by how fast they pass, in either direction
            let dt = step.abs().min(0.45);
            let v = match osc.wave {
                OscWave::Saw => 2.0 * phase - 1.0 - poly_blep(phase, dt),
                OscWave::Pulse => square(phase, dt, duty(width)),
                OscWave::Triangle => triangle(phase, dt),
                OscWave::Sine => shape(OscWave::Sine, phase, 0.0),
                OscWave::Noise => {
                    self.rng ^= self.rng << 13;
                    self.rng ^= self.rng >> 17;
                    self.rng ^= self.rng << 5;
                    self.rng as i32 as f32 / 2_147_483_648.0
                }
            };
            self.last[i].0 = v;
            sum += v * levels[i] * (1.0 / 255.0);
        }
        sum * 0.42
    }
}

/// Smooths the step at the start of a cycle, to tame aliasing.
#[inline]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if dt <= 0.0 {
        return 0.0;
    }
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

/// A triangle with its two corners rounded off, as `poly_blep` does for steps.
#[inline]
fn triangle(phase: f32, dt: f32) -> f32 {
    // 1 at the start of a cycle, falling to 0 a sample either side of it
    let round = |t: f32| {
        let near = (1.0 - t.min(1.0 - t) / dt).max(0.0);
        near * near * near
    };
    let half_on = if phase < 0.5 { phase + 0.5 } else { phase - 0.5 };
    shape(OscWave::Triangle, phase, 0.0) + (round(phase) - round(half_on)) * dt * (8.0 / 6.0)
}

/// A pulse with smoothed edges. Moving its width doesn't shift the middle, so it can't thump.
#[inline]
fn square(phase: f32, dt: f32, duty: f32) -> f32 {
    let v = if phase < duty { 1.0 } else { -1.0 };
    v + poly_blep(phase, dt) - poly_blep(wrap(phase + 1.0 - duty), dt) - (2.0 * duty - 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48000.0;

    fn osc(wave: OscWave, level: u8, tune: i8) -> Osc {
        Osc { wave, level, tune, fine: 0 }
    }

    fn play(oscs: [Osc; 3], midi: f32, width: f32, sub: f32, frames: usize) -> Vec<f32> {
        play_fm(oscs, [0.0; 2], midi, width, sub, frames)
    }

    fn play_fm(oscs: [Osc; 3], fm: [f32; 2], midi: f32, width: f32, sub: f32, frames: usize) -> Vec<f32> {
        let mut a = AnalogOscs::default();
        (0..frames).map(|_| a.next(&oscs, fm, midi, width, sub, SR)).collect()
    }

    /// Strength of one frequency.
    fn tone(x: &[f32], hz: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, &v) in x.iter().enumerate() {
            let a = (hz * i as f64 / SR as f64).fract() * std::f64::consts::TAU;
            // Hann window, so strong tones elsewhere don't leak in
            let w = 1.0 - (i as f64 / x.len() as f64 * std::f64::consts::TAU).cos();
            re += v as f64 * w * a.cos();
            im += v as f64 * w * a.sin();
        }
        re.hypot(im) / x.len() as f64
    }

    #[test]
    fn each_oscillator_plays_its_own_note_and_the_sub_an_octave_down() {
        let off = osc(OscWave::Saw, 0, 0);
        assert!(play([off; 3], 69.0, 0.5, 0.0, 1000).iter().all(|&v| v == 0.0));
        let chord = [0, 3, 7].map(|t| osc(OscWave::Sine, 255, t));
        let x = play(chord, 69.0, 0.5, 0.0, 48000);
        for semis in [0.0, 3.0, 7.0] {
            assert!(tone(&x, 440.0 * 2f64.powf(semis / 12.0)) > 0.1, "{semis}");
        }
        assert!(tone(&x, 440.0 * 2f64.powf(5.0 / 12.0)) < 0.001);
        assert!(tone(&play([off; 3], 69.0, 0.5, 1.0, 48000), 220.0) > 0.1);
    }

    #[test]
    fn silent_oscillators_bend_the_one_before_without_detuning_it() {
        // An octave up, so it adds the odd harmonics of 440 Hz
        let oscs = [osc(OscWave::Sine, 255, 0), osc(OscWave::Sine, 0, 12), osc(OscWave::Sine, 0, 24)];
        let plain = play(oscs, 69.0, 0.5, 0.0, 48000);
        let bent = play_fm(oscs, [0.5, 0.0], 69.0, 0.5, 0.0, 48000);
        assert!(tone(&plain, 1320.0) < 0.001);
        assert!(tone(&bent, 1320.0) > 0.05, "{}", tone(&bent, 1320.0));
        // Oscillator 3 changes that, but only by way of 2
        let stacked = play_fm(oscs, [0.5, 0.5], 69.0, 0.5, 0.0, 48000);
        assert!(bent.iter().zip(&stacked).any(|(a, b)| (a - b).abs() > 0.1));
        assert_eq!(plain, play_fm(oscs, [0.0, 1.0], 69.0, 0.5, 0.0, 48000));

        // With every wave at every depth, what's there is in tune: energy sits on 110 Hz's harmonics
        for wave in [OscWave::Saw, OscWave::Pulse, OscWave::Triangle, OscWave::Sine] {
            for (a, b) in [(0.3, 0.0), (1.0, 0.0), (0.5, 0.5), (1.0, 1.0)] {
                let oscs = [osc(OscWave::Sine, 255, 0), osc(wave, 0, 0), osc(wave, 0, 12)];
                let x = play_fm(oscs, [a, b], 45.0, 0.3, 0.0, 96000);
                let x = &x[48000..];
                let on: f64 = (1..40).map(|h| tone(x, 110.0 * h as f64).powi(2)).sum();
                let off: f64 = (1..40).map(|h| tone(x, 110.0 * h as f64 + 7.0).powi(2)).sum();
                assert!(on > off * 1000.0, "{wave:?} {a} {b}: {on} in tune, {off} out");
            }
        }
    }

    #[test]
    fn fm_stays_bounded_and_lets_go() {
        for wave in OscWave::ALL {
            for midi in [0.0, 60.0, 127.0] {
                for tune in [-36, 0, 36] {
                    let x = play_fm([osc(wave, 255, tune); 3], [1.0; 2], midi, 0.0, 1.0, 20000);
                    assert!(x.iter().all(|v| v.abs() < 3.5), "{wave:?} {midi} {tune}");
                }
            }
        }
        // Once turned down, the bend fades to nothing
        let oscs = [osc(OscWave::Sine, 255, 0); 3];
        let mut a = AnalogOscs::default();
        for i in 0..96000 {
            a.next(&oscs, if i < 1000 { [1.0; 2] } else { [0.0; 2] }, 60.0, 0.5, 0.0, SR);
        }
        assert_eq!(a.bend, [0.0; 2]);
    }

    #[test]
    fn waves_are_centred_bounded_and_mostly_free_of_aliasing() {
        for wave in OscWave::ALL {
            for width in [0.0, 0.5, 1.0] {
                for midi in [24.0, 60.0, 96.0, 127.0] {
                    let x = play([osc(wave, 255, 0); 3], midi, width, 1.0, 48000);
                    let mean = x.iter().sum::<f32>() / x.len() as f32;
                    assert!(mean.abs() < 0.03, "{wave:?} {width} {midi}: off-centre by {mean}");
                    assert!(x.iter().all(|v| v.abs() < 3.5), "{wave:?} {width} {midi}");
                }
            }
        }
        // A 3520 Hz saw's 8th harmonic would fold down to 19840 Hz, its 13th to 2240 Hz
        let mut alone = [osc(OscWave::Saw, 0, 0); 3];
        alone[0].level = 255;
        let x = play(alone, 105.0, 0.5, 0.0, 48000);
        assert!(tone(&x, 2240.0) < tone(&x, 3520.0) / 100.0);
    }

    #[test]
    fn a_triangle_has_soft_odd_harmonics_and_hardly_aliases() {
        let mut alone = [osc(OscWave::Triangle, 0, 0); 3];
        alone[0].level = 255;
        let x = play(alone, 57.0, 0.5, 0.0, 48000);
        let first = tone(&x, 220.0);
        for h in [3.0, 5.0, 7.0] {
            let want = first / (h * h);
            assert!((tone(&x, 220.0 * h) / want - 1.0).abs() < 0.02, "harmonic {h}");
            assert!(tone(&x, 220.0 * (h - 1.0)) < first / 5000.0, "harmonic {}", h - 1.0);
        }
        // A 3520 Hz triangle's 13th harmonic would fold down to 2240 Hz. Hard corners leave four times this
        let x = play(alone, 105.0, 0.5, 0.0, 48000);
        assert!(tone(&x, 2240.0) < tone(&x, 3520.0) / 400.0, "{}", tone(&x, 2240.0) / tone(&x, 3520.0));
    }

    use crate::engine::AudioEngine;
    use domtracker_core::fx::{FxCmd, FxSlot};
    use domtracker_core::model::{Instrument, InstrumentKind, Project};

    /// Two sine oscillators, the second silent, on notes held at 120 BPM: a step is 6000 frames.
    fn song(notes: &[usize], fx: &[(usize, FxCmd, u8)]) -> Project {
        let mut p = Project { bpm: 120.0, ..Default::default() };
        let inst = &mut p.instruments[0];
        inst.set_kind(InstrumentKind::Analog);
        (inst.env_sustain, inst.env_attack, inst.color) = (0xFF, 0, 0);
        inst.oscs = [osc(OscWave::Sine, 0xC0, 0), osc(OscWave::Sine, 0, 12), osc(OscWave::Sine, 0, 0)];
        for &row in notes {
            (p.phrases[0].rows[row].note, p.phrases[0].rows[row].instrument) = (57, 0);
        }
        for &(row, cmd, val) in fx {
            p.phrases[0].rows[row].fx[0] = FxSlot::new(cmd, val);
        }
        p
    }

    /// The left side of the first `steps` steps.
    fn hear(p: &Project, steps: usize) -> Vec<f32> {
        let mut engine = AudioEngine::new(SR as u32);
        engine.start_phrase(p, 0, 0);
        let mut buf = vec![0.0f32; steps * 6000 * 2];
        engine.render(p, &mut buf);
        buf.chunks(2).map(|f| f[0]).collect()
    }

    fn furthest(a: &[f32], b: &[f32]) -> f32 {
        a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
    }

    #[test]
    fn a_command_sounds_like_its_setting() {
        type Edit = fn(&mut Instrument);
        let cases: [(FxCmd, u8, Edit); 13] = [
            (FxCmd::Lv1, 0x40, |i| i.oscs[0].level = 0x40),
            (FxCmd::Lv2, 0x80, |i| i.oscs[1].level = 0x80),
            (FxCmd::Lv3, 0xFF, |i| i.oscs[2].level = 0xFF),
            (FxCmd::Tn1, 0x87, |i| i.oscs[0].tune = 7),
            (FxCmd::Tn2, 0x00, |i| i.oscs[1].tune = -36),
            (FxCmd::Tn3, 0xFF, |i| i.oscs[2].tune = 36),
            (FxCmd::Fn1, 0x8A, |i| i.oscs[0].fine = 10),
            (FxCmd::Fn2, 0x76, |i| i.oscs[1].fine = -10),
            (FxCmd::Fn3, 0xFF, |i| i.oscs[2].fine = 50),
            (FxCmd::Wv2, 0x01, |i| i.oscs[1].wave = OscWave::Pulse),
            (FxCmd::Wv3, 0x00, |i| i.oscs[2].wave = OscWave::Saw),
            (FxCmd::Fm1, 0x60, |i| i.fm[0] = 0x60),
            (FxCmd::Fm2, 0x60, |i| i.fm[1] = 0x60),
        ];
        for (cmd, val, edit) in cases {
            // Everything audible and bent, so that every setting matters
            let loud = |p: &mut Project| {
                let i = &mut p.instruments[0];
                (i.oscs[1].level, i.oscs[2].level, i.fm) = (0x60, 0x60, [0x30, 0x30]);
            };
            let (mut set, mut by_cmd, mut plain) = (song(&[0], &[]), song(&[0], &[(0, cmd, val)]), song(&[0], &[]));
            loud(&mut set);
            loud(&mut by_cmd);
            loud(&mut plain);
            edit(&mut set.instruments[0]);
            let (want, got) = (hear(&set, 2), hear(&by_cmd, 2));
            assert!(furthest(&want, &got) < 1e-6, "{}: {}", cmd.code(), furthest(&want, &got));
            assert!(furthest(&want, &hear(&plain, 2)) > 0.01, "{} changes nothing", cmd.code());

            // From a table too
            let mut table = song(&[0], &[(0, FxCmd::Tbl, 0)]);
            loud(&mut table);
            table.tables[0].rows[0].fx[0] = FxSlot::new(cmd, val);
            assert!(furthest(&hear(&plain, 2), &hear(&table, 2)) > 0.01, "{} in a table", cmd.code());
        }
    }

    #[test]
    fn commands_last_until_the_next_note() {
        let p = song(&[0, 4], &[(0, FxCmd::Lv1, 0)]);
        let x = hear(&p, 8);
        let most = |x: &[f32]| x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(most(&x[..23_000]) < 1e-4, "{}", most(&x[..23_000]));
        assert!(most(&x[26_000..]) > 0.05);

        // Without commands, and with ones for another kind of instrument, nothing changes
        let mut sampler = song(&[0], &[(0, FxCmd::Lv1, 0)]);
        sampler.instruments[0].kind = InstrumentKind::Chiptune;
        let mut plain = song(&[0], &[]);
        plain.instruments[0].kind = InstrumentKind::Chiptune;
        assert_eq!(hear(&sampler, 2), hear(&plain, 2));
    }

    #[test]
    fn changing_the_level_or_fm_during_a_note_does_not_click() {
        // A click is a bend sharper than any in the sounds on either side of it
        let sharpest = |x: &[f32]| x.windows(3).map(|w| (w[0] - 2.0 * w[1] + w[2]).abs()).fold(0.0, f32::max);
        for (cmd, from, to) in [
            (FxCmd::Lv1, 0xFF, 0x00),
            (FxCmd::Lv1, 0x00, 0xFF),
            (FxCmd::Lv2, 0x00, 0xFF),
            (FxCmd::Fm1, 0x00, 0x60),
            (FxCmd::Fm1, 0x60, 0x00),
        ] {
            // At several places in the wave
            for late in 1..6 {
                let mut p = song(&[0], &[(0, cmd, from)]);
                p.bpm = 120.0 + late as f32 * 1.7;
                let step = (48000.0 * 60.0 / p.bpm / 4.0) as usize;
                p.phrases[0].rows[2].fx[0] = FxSlot::new(cmd, to);
                let x = hear(&p, 4);
                let (at, near) = (2 * step, 600);
                let around = sharpest(&x[at - near..at + near]);
                let usual = sharpest(&x[at - 5000..at - near]).max(sharpest(&x[at + near..at + 5000]));
                // Ramps have small corners; a jump would be around a hundred times sharper
                assert!(around < 1.3 * usual + 2e-3, "{} {from:02X} to {to:02X}: {around}, usually {usual}", cmd.code());
            }
        }
    }
}
