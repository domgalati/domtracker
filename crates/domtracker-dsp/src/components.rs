//! Per-voice DC blocker, ZDF state-variable filter, AHD envelope, and modulators.

use std::f32::consts::PI;

use domtracker_core::model::{FilterMode, ModKind, Modulator};

#[derive(Debug, Clone)]
pub struct DcBlocker {
    r: f32,
    x1: f32,
    y1: f32,
}

impl DcBlocker {
    pub fn new(sample_rate: u32, cutoff_hz: f32) -> Self {
        let r = (-2.0 * PI * cutoff_hz / sample_rate as f32).exp();
        Self { r, x1: 0.0, y1: 0.0 }
    }

    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = x - self.x1 + self.r * self.y1;
        self.x1 = x;
        self.y1 = if y.abs() < 1e-20 { 0.0 } else { y };
        self.y1
    }
}

/// Cytomic / ZDF State-Variable Filter (stereo pair).
#[derive(Debug, Clone, Default)]
pub struct StereoSvf {
    ic1eq_l: f32,
    ic2eq_l: f32,
    ic1eq_r: f32,
    ic2eq_r: f32,
}

impl StereoSvf {
    pub fn reset(&mut self) {
        self.ic1eq_l = 0.0;
        self.ic2eq_l = 0.0;
        self.ic1eq_r = 0.0;
        self.ic2eq_r = 0.0;
    }

    #[inline]
    pub fn process(
        &mut self,
        mode: FilterMode,
        cutoff_norm: f32,
        res_norm: f32,
        sample_rate: f32,
        in_l: f32,
        in_r: f32,
    ) -> (f32, f32) {
        if mode == FilterMode::Off {
            return (in_l, in_r);
        }
        // Exponential mapping: 28 Hz .. 18500 Hz
        let c = cutoff_norm.clamp(0.0, 1.0);
        let freq = (28.0 * (18500.0f32 / 28.0).powf(c)).min(sample_rate * 0.45);
        let g = (PI * freq / sample_rate).tan();
        let k = 2.0 - 1.92 * res_norm.clamp(0.0, 0.98);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;

        let proc_ch = |v0: f32, ic1: &mut f32, ic2: &mut f32| -> f32 {
            let v3 = v0 - *ic2;
            let v1 = a1 * *ic1 + a2 * v3;
            let v2 = *ic2 + a2 * *ic1 + a3 * v3;
            let n1 = 2.0 * v1 - *ic1;
            let n2 = 2.0 * v2 - *ic2;
            *ic1 = if n1.abs() < 1e-20 { 0.0 } else { n1 };
            *ic2 = if n2.abs() < 1e-20 { 0.0 } else { n2 };
            match mode {
                FilterMode::Off => v0,
                FilterMode::LowPass => v2,
                FilterMode::BandPass => v1,
                FilterMode::HighPass => v0 - k * v1 - v2,
                FilterMode::LpHp => {
                    // Morph LP -> HP above 0.5
                    let hp = v0 - k * v1 - v2;
                    v2 * (1.0 - c) + hp * c
                }
            }
        };

        let out_l = proc_ch(in_l, &mut self.ic1eq_l, &mut self.ic2eq_l);
        let out_r = proc_ch(in_r, &mut self.ic1eq_r, &mut self.ic2eq_r);
        (out_l, out_r)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EnvStage {
    Idle,
    Attack,
    Hold,
    Decay,
    Release,
}

#[derive(Debug, Clone)]
pub struct AhdEnv {
    stage: EnvStage,
    level: f32,
    hold_remaining: u32,
    attack_inc: f32,
    decay_mul: f32,
    sustain: bool,
    release_dec: f32,
}

impl AhdEnv {
    /// A decay this quiet counts as finished.
    const SILENT: f32 = 0.0005;

    pub fn new(sample_rate: u32) -> Self {
        Self {
            stage: EnvStage::Idle,
            level: 0.0,
            hold_remaining: 0,
            attack_inc: 0.01,
            decay_mul: 0.9995,
            sustain: false,
            release_dec: 1.0 / (sample_rate as f32 * 0.004).max(1.0), // 4ms anti-click release
        }
    }

    pub fn trigger(&mut self, attack: u8, hold: u8, decay: u8, sample_rate: u32) {
        let sr = sample_rate as f32;
        // Minimum 1.5ms attack when attack == 0 to avoid clicks on synth voices
        let attack_secs = if attack == 0 {
            0.0005
        } else {
            0.0015 + ((attack as f32) / 255.0).powi(2) * 1.5
        };
        self.attack_inc = 1.0 / (attack_secs * sr).max(1.0);
        self.hold_remaining = (((hold as f32) / 255.0).powi(2) * 1.2 * sr) as u32;
        self.sustain = decay == 0xFF;
        let decay_secs = 0.015 + ((decay as f32) / 255.0).powi(2) * 3.5;
        self.decay_mul = (-6.9 / (decay_secs * sr).max(1.0)).exp();
        self.stage = EnvStage::Attack;
    }

    /// Jumps ahead as if `frames` had passed since the trigger.
    pub fn skip(&mut self, frames: f64) {
        let after_attack = frames - (1.0 / self.attack_inc) as f64;
        if after_attack < 0.0 {
            self.level = frames as f32 * self.attack_inc;
            return;
        }
        let into_decay = after_attack - self.hold_remaining as f64;
        self.level = 1.0;
        if into_decay < 0.0 {
            self.stage = EnvStage::Hold;
            self.hold_remaining = -into_decay as u32;
        } else {
            self.stage = EnvStage::Decay;
            self.hold_remaining = 0;
            if !self.sustain {
                self.level = (self.decay_mul as f64).powf(into_decay) as f32;
                if self.level < Self::SILENT {
                    self.level = 0.0;
                    self.stage = EnvStage::Idle;
                }
            }
        }
    }

    pub fn release(&mut self) {
        if self.stage != EnvStage::Idle {
            self.stage = EnvStage::Release;
        }
    }

    pub fn is_active(&self) -> bool {
        self.stage != EnvStage::Idle
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        match self.stage {
            EnvStage::Idle => 0.0,
            EnvStage::Attack => {
                self.level += self.attack_inc;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = if self.hold_remaining > 0 {
                        EnvStage::Hold
                    } else {
                        EnvStage::Decay
                    };
                }
                self.level
            }
            EnvStage::Hold => {
                if self.hold_remaining > 0 {
                    self.hold_remaining -= 1;
                } else {
                    self.stage = EnvStage::Decay;
                }
                self.level
            }
            EnvStage::Decay => {
                if !self.sustain {
                    self.level *= self.decay_mul;
                    if self.level < Self::SILENT {
                        self.level = 0.0;
                        self.stage = EnvStage::Idle;
                    }
                }
                self.level
            }
            EnvStage::Release => {
                self.level -= self.release_dec;
                if self.level <= 0.0 {
                    self.level = 0.0;
                    self.stage = EnvStage::Idle;
                }
                self.level
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct ModRuntime {
    phase: f32,
    env: AhdEnv,
}

impl ModRuntime {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            phase: 0.0,
            env: AhdEnv::new(sample_rate),
        }
    }

    pub fn trigger(&mut self, cfg: Modulator, sample_rate: u32) {
        if cfg.kind == ModKind::AhdEnv {
            self.env.trigger(cfg.rate, 0, cfg.decay, sample_rate);
        } else {
            self.phase = 0.0;
        }
    }

    #[inline]
    pub fn next(&mut self, cfg: Modulator, sample_rate: f32) -> f32 {
        if cfg.kind == ModKind::Off || cfg.amount == 0 {
            return 0.0;
        }
        let amt = (cfg.amount as f32) / 127.0;
        let raw = match cfg.kind {
            ModKind::Off => 0.0,
            ModKind::AhdEnv => self.env.next(),
            _ => {
                let hz = 0.1 + ((cfg.rate as f32) / 255.0).powi(2) * 28.0;
                self.phase = (self.phase + hz / sample_rate) % 1.0;
                match cfg.kind {
                    ModKind::LfoSine => (self.phase * 2.0 * PI).sin(),
                    ModKind::LfoTri => 1.0 - 4.0 * (self.phase - 0.5).abs(),
                    ModKind::LfoRampDown => 1.0 - 2.0 * self.phase,
                    ModKind::LfoSquare => {
                        if self.phase < 0.5 {
                            1.0
                        } else {
                            -1.0
                        }
                    }
                    _ => 0.0,
                }
            }
        };
        raw * amt
    }
}
