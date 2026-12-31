//! ANALOG oscillators: three with a choice of wave, plus a square sub an octave below the first.
//!
//! They run on from note to note instead of starting over, as the originals do, so no two notes
//! begin quite the same. Oscillator 3 can bend 2, and 2 can bend 1, which is FM. There are no wavetables: the whole synth is a few dozen bytes per voice.

use domtracker_core::model::{Osc, OscWave};

use crate::wavsynth::poly_blep;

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
        OscWave::Sine => (phase * std::f32::consts::TAU).sin(),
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
        if self.note.0 != midi {
            let hz = 440.0 * 2.0f32.powf((midi - 69.0) / 12.0);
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
                self.sub = (self.sub + dt * 0.5) % 1.0;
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
            let phase = if step == dt { (self.phase[i] + dt) % 1.0 } else { (self.phase[i] + step).rem_euclid(1.0) };
            self.phase[i] = phase;
            if osc.level == 0 && !(i > 0 && fm[i - 1] > 0.0) {
                continue;
            }
            // Edges are smoothed by how fast they pass, in either direction
            let dt = step.abs().min(0.45);
            let v = match osc.wave {
                OscWave::Saw => 2.0 * phase - 1.0 - poly_blep(phase, dt),
                OscWave::Pulse => square(phase, dt, duty(width)),
                OscWave::Sine => shape(OscWave::Sine, phase, 0.0),
                OscWave::Noise => {
                    self.rng ^= self.rng << 13;
                    self.rng ^= self.rng >> 17;
                    self.rng ^= self.rng << 5;
                    self.rng as i32 as f32 / 2_147_483_648.0
                }
            };
            self.last[i].0 = v;
            sum += v * osc.level as f32 / 255.0;
        }
        sum * 0.42
    }
}

/// A pulse with smoothed edges. Moving its width doesn't shift the middle, so it can't thump.
#[inline]
fn square(phase: f32, dt: f32, duty: f32) -> f32 {
    let v = if phase < duty { 1.0 } else { -1.0 };
    v + poly_blep(phase, dt) - poly_blep((phase + 1.0 - duty) % 1.0, dt) - (2.0 * duty - 1.0)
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
        for wave in [OscWave::Saw, OscWave::Pulse, OscWave::Sine] {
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
        for wave in [OscWave::Saw, OscWave::Pulse, OscWave::Sine, OscWave::Noise] {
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
        for wave in [OscWave::Saw, OscWave::Pulse, OscWave::Sine, OscWave::Noise] {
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
}
