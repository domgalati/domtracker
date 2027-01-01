//! Per-voice DC blocker, ZDF state-variable filter, envelope, and modulators.

use std::f32::consts::PI;

use domtracker_core::model::{EnvShape, FilterMode, ModKind, Modulator};

/// sin(2π·t) for t in turns, without the library call. Folds t into a quarter turn and uses the
/// Taylor series to x^11, which is within 6e-8 of `f64::sin` there: far below what an f32
/// sample can hold, and several times quicker on the handheld's ARM cores.
#[inline]
pub fn sin_turns(t: f64) -> f64 {
    let mut r = t - t.round(); // -0.5..=0.5
    if r > 0.25 {
        r = 0.5 - r;
    } else if r < -0.25 {
        r = -0.5 - r;
    }
    let x = std::f64::consts::TAU * r;
    let x2 = x * x;
    x * (1.0
        + x2 * (-1.0 / 6.0
            + x2 * (1.0 / 120.0
                + x2 * (-1.0 / 5040.0 + x2 * (1.0 / 362880.0 + x2 * (-1.0 / 39916800.0))))))
}

#[cfg(test)]
#[test]
fn sin_turns_matches_sin() {
    let mut worst = 0.0f64;
    for i in -40_000..=40_000 {
        let t = i as f64 / 9_973.0; // a little over 4 turns either way, off the round numbers
        worst = worst.max((sin_turns(t) - (std::f64::consts::TAU * t).sin()).abs());
    }
    assert!(worst < 1e-7, "sin_turns is off by {worst:e}");
}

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

    /// Takes over from an unfiltered signal that's at `x`, without a jump.
    pub fn start_at(&mut self, x: f32) {
        self.x1 = x;
        self.y1 = x;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = x - self.x1 + self.r * self.y1;
        self.x1 = x;
        self.y1 = if y.abs() < 1e-20 { 0.0 } else { y };
        self.y1
    }
}

/// Stereo filter: a Cytomic / ZDF state-variable filter, or a four-pole ladder for `LowPass24`.
#[derive(Debug, Clone, Default)]
pub struct StereoFilter {
    /// Integrator states of each channel. The state-variable filter uses the first two.
    left: [f32; 4],
    right: [f32; 4],
    /// The last cutoff and its tuning, which is slow to work out and often stays the same.
    tuned: Option<(f32, f32)>,
    /// The ladder's tuning on its way to `tuned`, the change per frame, and frames left.
    glide: (f32, f32, u32),
}

impl StereoFilter {
    /// Frames between retunings of the ladder while its cutoff moves.
    const RETUNE: u32 = 16;

    #[inline]
    fn tune(&mut self, c: f32, sample_rate: f32) -> f32 {
        if let Some((_, g)) = self.tuned.filter(|t| t.0 == c) {
            return g;
        }
        // Exponential mapping: 28 Hz .. 18500 Hz
        let freq = (28.0 * (18500.0f32 / 28.0).powf(c)).min(sample_rate * 0.45);
        let g = (PI * freq / sample_rate).tan();
        self.tuned = Some((c, g));
        g
    }

    /// Like `tune`, but only works it out every few frames and moves smoothly in between.
    #[inline]
    fn glide_to(&mut self, c: f32, sample_rate: f32) -> f32 {
        let fresh = self.tuned.is_none();
        if self.glide.2 == 0 {
            let target = self.tune(c, sample_rate);
            if fresh || self.glide.0 == target {
                self.glide.0 = target;
                return target;
            }
            self.glide.1 = (target - self.glide.0) / Self::RETUNE as f32;
            self.glide.2 = Self::RETUNE;
        }
        self.glide.2 -= 1;
        self.glide.0 = match self.tuned {
            Some((_, target)) if self.glide.2 == 0 => target,
            _ => self.glide.0 + self.glide.1,
        };
        self.glide.0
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
        let c = cutoff_norm.clamp(0.0, 1.0);
        let g = if mode == FilterMode::LowPass24 {
            self.glide_to(c, sample_rate)
        } else {
            self.tune(c, sample_rate)
        };
        // The synths are mono up to here, so both sides are usually the same sum
        let mono = in_l == in_r && self.left == self.right;
        if mode == FilterMode::LowPass24 {
            let ladder = Ladder::new(g, res_norm);
            let l = ladder.process(in_l, &mut self.left);
            if mono {
                self.right = self.left;
                return (l, l);
            }
            return (l, ladder.process(in_r, &mut self.right));
        }

        let k = 2.0 - 1.92 * res_norm.clamp(0.0, 0.98);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;

        let proc_ch = |v0: f32, [ic1, ic2, ..]: &mut [f32; 4]| -> f32 {
            let v3 = v0 - *ic2;
            let v1 = a1 * *ic1 + a2 * v3;
            let v2 = *ic2 + a2 * *ic1 + a3 * v3;
            *ic1 = flush_denormal(2.0 * v1 - *ic1);
            *ic2 = flush_denormal(2.0 * v2 - *ic2);
            match mode {
                FilterMode::Off => v0,
                FilterMode::LowPass | FilterMode::LowPass24 => v2,
                FilterMode::BandPass => v1,
                FilterMode::HighPass => v0 - k * v1 - v2,
                FilterMode::LpHp => {
                    // Morph LP -> HP above 0.5
                    let hp = v0 - k * v1 - v2;
                    v2 * (1.0 - c) + hp * c
                }
            }
        };

        let out_l = proc_ch(in_l, &mut self.left);
        if mono {
            self.right = self.left;
            return (out_l, out_l);
        }
        (out_l, proc_ch(in_r, &mut self.right))
    }
}

#[inline]
fn flush_denormal(x: f32) -> f32 {
    if x.abs() < 1e-20 { 0.0 } else { x }
}

/// Four one-pole lowpasses in a row with feedback around them, as in the Juno and SH-101.
struct Ladder {
    /// Each pole's share of its input, and of its own state.
    a: f32,
    b: f32,
    feedback: f32,
    makeup: f32,
    solve: f32,
}

impl Ladder {
    #[inline]
    fn new(g: f32, res_norm: f32) -> Self {
        let b = 1.0 / (1.0 + g);
        let a = g * b;
        // Just past 4, where it starts to whistle by itself
        let feedback = 4.1 * res_norm.clamp(0.0, 1.0);
        Self {
            a,
            b,
            feedback,
            // Resonance takes the bass away; give back about half
            makeup: 1.0 + 0.5 * feedback,
            solve: 1.0 / (1.0 + feedback * a * a * a * a),
        }
    }

    #[inline]
    fn process(&self, x: f32, s: &mut [f32; 4]) -> f32 {
        let &Self { a, b, .. } = self;
        // What the output would be with no input, which the feedback has to allow for
        let held = b * (a * (a * (a * s[0] + s[1]) + s[2]) + s[3]);
        let mut v = soft_clip((x * self.makeup - self.feedback * held) * self.solve);
        for s in s {
            let y = a * v + b * *s;
            *s = flush_denormal(2.0 * y - *s);
            v = y;
        }
        v
    }
}

/// A cheap `tanh`: warms up loud signals, and keeps the resonance from running away.
#[inline]
fn soft_clip(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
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
pub struct Envelope {
    stage: EnvStage,
    level: f32,
    hold_remaining: u32,
    attack_inc: f32,
    /// `None` stays at full level until released.
    decay_mul: Option<f32>,
    sustain: f32,
    /// `None` is the 4 ms fade that only avoids a click.
    release_mul: Option<f32>,
    cut_dec: f32,
}

impl Envelope {
    /// A fade this quiet counts as finished.
    const SILENT: f32 = 0.0005;

    pub fn new(sample_rate: u32) -> Self {
        Self {
            stage: EnvStage::Idle,
            level: 0.0,
            hold_remaining: 0,
            attack_inc: 0.01,
            decay_mul: Some(0.9995),
            sustain: 0.0,
            release_mul: None,
            cut_dec: 1.0 / (sample_rate as f32 * 0.004).max(1.0),
        }
    }

    pub fn trigger(&mut self, shape: EnvShape, sample_rate: u32) {
        let sr = sample_rate as f32;
        let curve = |v: u8| (v as f32 / 255.0).powi(2);
        // Per-frame multiplier that fades by 60 dB in `secs`
        let fade = |secs: f32| (-6.9 / (secs * sr).max(1.0)).exp();
        // Minimum 1.5ms attack when attack == 0 to avoid clicks on synth voices
        let attack_secs = if shape.attack == 0 { 0.0005 } else { 0.0015 + curve(shape.attack) * 1.5 };
        self.attack_inc = 1.0 / (attack_secs * sr).max(1.0);
        self.hold_remaining = (curve(shape.hold) * 1.2 * sr) as u32;
        self.decay_mul = (shape.decay != 0xFF).then(|| fade(0.015 + curve(shape.decay) * 3.5));
        self.sustain = shape.sustain as f32 / 255.0;
        self.release_mul = (shape.release > 0).then(|| fade(0.015 + curve(shape.release) * 8.0));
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
            if let Some(mul) = self.decay_mul {
                self.decay_by((mul as f64).powf(into_decay) as f32);
            }
        }
    }

    /// Moves towards the sustain level, or to silence if there isn't one.
    #[inline]
    fn decay_by(&mut self, mul: f32) {
        self.level = self.sustain + (self.level - self.sustain) * mul;
        if self.level - self.sustain < Self::SILENT {
            self.level = self.sustain;
            if self.sustain == 0.0 {
                self.stage = EnvStage::Idle;
            }
        }
    }

    pub fn release(&mut self) {
        if self.stage != EnvStage::Idle {
            self.stage = EnvStage::Release;
        }
    }

    /// Stops at once, whatever the release time.
    pub fn cut(&mut self) {
        self.release_mul = None;
        self.release();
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
                if let Some(mul) = self.decay_mul {
                    self.decay_by(mul);
                }
                self.level
            }
            EnvStage::Release => {
                let silent = match self.release_mul {
                    Some(mul) => {
                        self.level *= mul;
                        Self::SILENT
                    }
                    None => {
                        self.level -= self.cut_dec;
                        0.0
                    }
                };
                if self.level <= silent {
                    self.level = 0.0;
                    self.stage = EnvStage::Idle;
                }
                self.level
            }
        }
    }
}

/// An LFO's value, -1..=1, at a phase of 0..1. Zero for kinds that aren't LFOs.
#[inline]
pub fn lfo(kind: ModKind, phase: f32) -> f32 {
    match kind {
        ModKind::LfoSine => (phase * 2.0 * PI).sin(),
        ModKind::LfoTri => 1.0 - 4.0 * (phase - 0.5).abs(),
        ModKind::LfoRampDown => 1.0 - 2.0 * phase,
        ModKind::LfoSquare if phase < 0.5 => 1.0,
        ModKind::LfoSquare => -1.0,
        ModKind::Off | ModKind::Envelope => 0.0,
    }
}

#[derive(Debug, Clone)]
pub struct ModRuntime {
    phase: f32,
    env: Envelope,
}

impl ModRuntime {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            phase: 0.0,
            env: Envelope::new(sample_rate),
        }
    }

    pub fn trigger(&mut self, cfg: Modulator, sample_rate: u32) {
        if cfg.kind == ModKind::Envelope {
            self.env.trigger(cfg.env(), sample_rate);
        } else {
            self.phase = 0.0;
        }
    }

    pub fn release(&mut self) {
        self.env.release();
    }

    #[inline]
    pub fn next(&mut self, cfg: Modulator, sample_rate: f32) -> f32 {
        if cfg.kind == ModKind::Off || cfg.amount == 0 {
            return 0.0;
        }
        let amt = (cfg.amount as f32) / 127.0;
        let raw = match cfg.kind {
            ModKind::Off => 0.0,
            ModKind::Envelope => self.env.next(),
            kind => {
                let hz = 0.1 + ((cfg.rate as f32) / 255.0).powi(2) * 28.0;
                self.phase = (self.phase + hz / sample_rate) % 1.0;
                lfo(kind, self.phase)
            }
        };
        raw * amt
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = 48000;

    fn after(env: &mut Envelope, frames: u32) -> f32 {
        (0..frames).fold(0.0, |_, _| env.next())
    }

    #[test]
    fn an_envelope_sustains_until_released_then_fades() {
        let shape = EnvShape { decay: 0x40, sustain: 0x80, release: 0x80, ..Default::default() };
        let mut env = Envelope::new(SR);
        env.trigger(shape, SR);
        let held = 128.0 / 255.0;
        assert_eq!(after(&mut env, SR), held);
        assert_eq!(after(&mut env, SR * 5), held, "for as long as the note lasts");
        env.release();
        let fading = after(&mut env, SR / 10);
        assert!(fading > 0.1 && fading < held, "{fading}");
        assert_eq!(after(&mut env, SR * 3), 0.0);
        assert!(!env.is_active());

        // A cut ignores the release time
        env.trigger(shape, SR);
        after(&mut env, SR);
        env.cut();
        assert_eq!(after(&mut env, SR / 200), 0.0);
        assert!(!env.is_active());
    }

    #[test]
    fn without_sustain_or_release_an_envelope_acts_as_it_used_to() {
        // Decay alone runs to silence; 0xFF holds until the note-off, which takes 4 ms
        let mut env = Envelope::new(SR);
        env.trigger(EnvShape { decay: 0x40, ..Default::default() }, SR);
        assert_eq!(after(&mut env, SR), 0.0);
        assert!(!env.is_active());
        env.trigger(EnvShape { decay: 0xFF, ..Default::default() }, SR);
        assert_eq!(after(&mut env, SR), 1.0);
        env.release();
        assert!(after(&mut env, 96) > 0.4);
        assert_eq!(after(&mut env, 200), 0.0);
    }

    #[test]
    fn skipping_ahead_lands_where_playing_would() {
        let shape = EnvShape { attack: 0x20, hold: 0x20, decay: 0x60, sustain: 0x50, release: 0 };
        for frames in [100, 2000, 6000, 20_000, 90_000] {
            let (mut played, mut skipped) = (Envelope::new(SR), Envelope::new(SR));
            played.trigger(shape, SR);
            skipped.trigger(shape, SR);
            after(&mut played, frames);
            skipped.skip(frames as f64);
            let (a, b) = (played.next(), skipped.next());
            assert!((a - b).abs() < 0.01, "after {frames}: {a} vs {b}");
        }
    }

    /// Level of a quiet sine after the filter, relative to before it.
    fn response(mode: FilterMode, cutoff: f32, res: f32, hz: f32) -> f32 {
        let mut f = StereoFilter::default();
        let mut peak = 0.0f32;
        for i in 0..SR {
            let x = ((hz as f64 * i as f64 / SR as f64).fract() as f32 * 2.0 * PI).sin() * 0.01;
            let (l, r) = f.process(mode, cutoff, res, SR as f32, x, x);
            assert_eq!(l, r);
            if i > SR / 2 {
                peak = peak.max(l.abs());
            }
        }
        peak / 0.01
    }

    #[test]
    fn the_ladder_falls_at_24_db_per_octave() {
        let cutoff = (500.0f32 / 28.0).ln() / (18500.0f32 / 28.0).ln();
        let db = |mode, res, hz| 20.0 * response(mode, cutoff, res, hz).log10();
        for (mode, slope) in [(FilterMode::LowPass, 12.0), (FilterMode::LowPass24, 24.0)] {
            assert!(db(mode, 0.0, 40.0).abs() < 0.5, "{mode:?} leaves the bass alone");
            let fall = db(mode, 0.0, 3000.0) - db(mode, 0.0, 6000.0);
            assert!((fall - slope).abs() < 1.5, "{mode:?} falls {fall} dB");
        }
        // Resonance peaks at the cutoff
        let peak = db(FilterMode::LowPass24, 0.9, 500.0);
        let low = db(FilterMode::LowPass24, 0.9, 40.0);
        assert!(peak > low + 12.0, "{peak} against {low}");
        assert!(low > -6.5, "the bass stays: {low}");
    }

    #[test]
    fn the_ladder_stays_bounded_while_everything_moves() {
        let mut f = StereoFilter::default();
        for i in 0..SR * 4 {
            let t = i as f32 / SR as f32;
            let cutoff = 0.5 + 0.5 * (t * 90.0).sin();
            let res = if i < SR * 2 { 1.0 } else { 0.5 + 0.5 * (t * 7.0).sin() };
            let x = if (t * 110.0) % 1.0 < 0.5 { 1.5 } else { -1.5 };
            let (l, r) = f.process(FilterMode::LowPass24, cutoff, res, SR as f32, x, -x);
            assert!(l.abs() < 4.0 && r.abs() < 4.0, "{l} {r} at {t}");
        }
    }
}
