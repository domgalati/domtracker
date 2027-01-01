//! Pure-Rust Wavsynth oscillator (classic M8 / chiptune + analog waveforms).

use crate::math::{sin, sin_turns, tanh, wrap};

pub const WAVSYNTH_SHAPES: [&str; 8] = [
    "PULSE", "SAW", "TRI", "SINE", "NOISE", "SUPRSAW", "RING", "FOLD",
];

#[derive(Debug, Clone)]
pub struct WavsynthOsc {
    phase: f32,
    phase2: f32,
    phase3: f32,
    rng: u32,
}

impl Default for WavsynthOsc {
    fn default() -> Self {
        Self {
            phase: 0.0,
            phase2: 0.33,
            phase3: 0.67,
            rng: 0xACE1_BEEF,
        }
    }
}

/// Smooths the step at the start of a cycle, to tame aliasing.
#[inline]
pub(crate) fn poly_blep(t: f32, dt: f32) -> f32 {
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

impl WavsynthOsc {
    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.phase2 = 0.33;
        self.phase3 = 0.67;
    }

    #[inline]
    pub fn next(&mut self, shape: u8, freq_hz: f32, timbre: f32, color: f32, sample_rate: f32) -> f32 {
        let dt = (freq_hz / sample_rate).clamp(0.00001, 0.45);
        self.phase = wrap(self.phase + dt);

        match shape % 8 {
            0 => {
                // Band-limited pulse with PWM via timbre
                let pw = 0.06 + timbre.clamp(0.0, 1.0) * 0.88;
                let mut v = if self.phase < pw { 1.0 } else { -1.0 };
                v += poly_blep(self.phase, dt);
                v -= poly_blep(wrap(self.phase + 1.0 - pw), dt);
                v * 0.65
            }
            1 => {
                // Band-limited saw + sub via color
                let mut v = 2.0 * self.phase - 1.0 - poly_blep(self.phase, dt);
                self.phase2 = wrap(self.phase2 + dt * 0.5);
                let sub = if self.phase2 < 0.5 { 1.0 } else { -1.0 };
                v = v * 0.65 + sub * color * 0.35;
                v * 0.7
            }
            2 => {
                // Triangle with wavefold/skew
                let tri = 1.0 - 4.0 * (self.phase - 0.5).abs();
                let drive = 1.0 + timbre * 3.5;
                sin(tri * drive) * 0.75
            }
            3 => {
                // Sine with 2-op FM via timbre/color
                let ratio = 1.0 + (color * 7.0).floor();
                self.phase2 = wrap(self.phase2 + dt * ratio);
                let mod_sig = sin_turns(self.phase2 as f64) as f32 * timbre * 4.5;
                sin(self.phase * std::f32::consts::TAU + mod_sig) * 0.75
            }
            4 => {
                // Clocked LFSR noise (color controls bitcrush/clock rate)
                let step_rate = 0.04 + (1.0 - color.clamp(0.0, 0.96)) * 0.96;
                self.phase2 += step_rate;
                if self.phase2 >= 1.0 {
                    self.phase2 -= 1.0;
                    self.rng = self.rng.wrapping_mul(1664525).wrapping_add(1013904223);
                }
                (((self.rng >> 16) as i16) as f32 / 32768.0) * 0.65
            }
            5 => {
                // 3-osc detuned supersaw
                let detune = 0.002 + timbre * 0.025;
                let dt2 = (dt * (1.0 + detune)).min(0.45);
                let dt3 = (dt * (1.0 - detune)).min(0.45);
                self.phase2 = wrap(self.phase2 + dt2);
                self.phase3 = wrap(self.phase3 + dt3);
                let s1 = 2.0 * self.phase - 1.0 - poly_blep(self.phase, dt);
                let s2 = 2.0 * self.phase2 - 1.0 - poly_blep(self.phase2, dt2);
                let s3 = 2.0 * self.phase3 - 1.0 - poly_blep(self.phase3, dt3);
                (s1 + s2 * 0.8 + s3 * 0.8) * 0.32
            }
            6 => {
                // Ring modulator
                let ratio = 0.5 + timbre * 5.5;
                self.phase2 = wrap(self.phase2 + dt * ratio);
                let c = sin_turns(self.phase as f64) as f32;
                let m = sin_turns(self.phase2 as f64) as f32;
                (c * m * (0.5 + color * 0.5) + c * (1.0 - color) * 0.4) * 0.75
            }
            _ => {
                // West-coast wavefolder
                let s = sin_turns(self.phase as f64) as f32 * (1.0 + timbre * 6.0);
                let folded = sin(s * 1.5) + tanh(s * 0.5) * color;
                folded * 0.45
            }
        }
    }
}
