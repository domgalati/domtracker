//! Pure-Rust Wavsynth oscillator (classic M8 / chiptune + analog waveforms).

use std::f32::consts::PI;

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

impl WavsynthOsc {
    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.phase2 = 0.33;
        self.phase3 = 0.67;
    }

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

    #[inline]
    pub fn next(&mut self, shape: u8, freq_hz: f32, timbre: f32, color: f32, sample_rate: f32) -> f32 {
        let dt = (freq_hz / sample_rate).clamp(0.00001, 0.45);
        self.phase = (self.phase + dt) % 1.0;

        match shape % 8 {
            0 => {
                // Band-limited pulse with PWM via timbre
                let pw = 0.06 + timbre.clamp(0.0, 1.0) * 0.88;
                let mut v = if self.phase < pw { 1.0 } else { -1.0 };
                v += Self::poly_blep(self.phase, dt);
                v -= Self::poly_blep((self.phase + 1.0 - pw) % 1.0, dt);
                v * 0.65
            }
            1 => {
                // Band-limited saw + sub via color
                let mut v = 2.0 * self.phase - 1.0 - Self::poly_blep(self.phase, dt);
                self.phase2 = (self.phase2 + dt * 0.5) % 1.0;
                let sub = if self.phase2 < 0.5 { 1.0 } else { -1.0 };
                v = v * 0.65 + sub * color * 0.35;
                v * 0.7
            }
            2 => {
                // Triangle with wavefold/skew
                let tri = 1.0 - 4.0 * (self.phase - 0.5).abs();
                let drive = 1.0 + timbre * 3.5;
                (tri * drive).sin() * 0.75
            }
            3 => {
                // Sine with 2-op FM via timbre/color
                let ratio = 1.0 + (color * 7.0).floor();
                self.phase2 = (self.phase2 + dt * ratio) % 1.0;
                let mod_sig = (self.phase2 * 2.0 * PI).sin() * timbre * 4.5;
                (self.phase * 2.0 * PI + mod_sig).sin() * 0.75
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
                self.phase2 = (self.phase2 + dt2) % 1.0;
                self.phase3 = (self.phase3 + dt3) % 1.0;
                let s1 = 2.0 * self.phase - 1.0 - Self::poly_blep(self.phase, dt);
                let s2 = 2.0 * self.phase2 - 1.0 - Self::poly_blep(self.phase2, dt2);
                let s3 = 2.0 * self.phase3 - 1.0 - Self::poly_blep(self.phase3, dt3);
                (s1 + s2 * 0.8 + s3 * 0.8) * 0.32
            }
            6 => {
                // Ring modulator
                let ratio = 0.5 + timbre * 5.5;
                self.phase2 = (self.phase2 + dt * ratio) % 1.0;
                let c = (self.phase * 2.0 * PI).sin();
                let m = (self.phase2 * 2.0 * PI).sin();
                (c * m * (0.5 + color * 0.5) + c * (1.0 - color) * 0.4) * 0.75
            }
            _ => {
                // West-coast wavefolder
                let s = (self.phase * 2.0 * PI).sin() * (1.0 + timbre * 6.0);
                let folded = (s * 1.5).sin() + (s * 0.5).tanh() * color;
                folded * 0.45
            }
        }
    }
}
