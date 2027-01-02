//! Per-track Roller glitch FX engine + D16 Decimort-modeled PreAmp, ported from domgalati/roller.
//!
//! Designed for 512 MB RAM Linux handhelds:
//! - ~1.14 MB per track (~9.1 MB total across all 8 tracks)
//! - Zero heap allocations on the audio thread
//! - Latched tracker ergonomics: non-zero `val` engages/updates an effect, `00` turns it off,
//!   and `FXO 00` clears all active Roller effects on the track.

use std::f32::consts::PI;

use domtracker_core::fx::FxCmd;

use crate::fx_bus::{Frame, BLOCK};
use crate::math::{exp2, sin_turns, sin_turns_f32, tanh};
use crate::rings::Resonator;

const TWO_PI: f64 = std::f64::consts::TAU;

/// Samples between updates of slow-moving controls: filter sweeps, the wobble and ring-mod drift.
/// 16 samples is 0.36 ms at 44.1 kHz, far quicker than any of them moves.
const CONTROL_RATE: u32 = 16;

fn next_pow2(v: usize) -> usize {
    let mut p = 1usize;
    while p < v {
        p <<= 1;
    }
    p
}

/// Simple power-of-2 delay ring with linear tap interpolation, for `N` channels side by side.
#[derive(Clone)]
struct Ring<const N: usize> {
    d: Vec<[f32; N]>,
    mask: usize,
    w: usize,
}

impl<const N: usize> Ring<N> {
    fn new(min_len: usize) -> Self {
        let len = next_pow2(min_len.max(16));
        Self {
            d: vec![[0.0; N]; len],
            mask: len - 1,
            w: 0,
        }
    }

    fn clear(&mut self) {
        self.d.fill([0.0; N]);
        self.w = 0;
    }

    fn mem_bytes(&self) -> usize {
        std::mem::size_of_val(&self.d[..])
    }

    #[inline]
    fn push(&mut self, x: [f32; N]) {
        self.d[self.w] = x;
        self.w = (self.w + 1) & self.mask;
    }

    fn push_block(&mut self, x: &[[f32; N]]) {
        write_ring(&mut self.d, self.w, x);
        self.w = (self.w + x.len()) & self.mask;
    }

    /// Fills the ring with the latest `self.d.len()` samples of `hist`, the last one at `end - 1`.
    fn fill_from(&mut self, hist: &[[f32; N]], hist_mask: usize, end: usize) {
        let len = self.d.len();
        for (i, x) in self.d.iter_mut().enumerate() {
            *x = hist[end.wrapping_sub(len).wrapping_add(i) & hist_mask];
        }
        self.w = 0;
    }

    /// What went in `delay` samples before the latest, or before the one `back` samples before that.
    #[inline(always)]
    fn tap(&self, delay: f64, back: usize) -> [f32; N] {
        let whole = delay as u32;
        let f = (delay - whole as f64) as f32;
        let i = self.w.wrapping_sub(1 + back + whole as usize);
        let newer = self.d[i & self.mask];
        let older = self.d[i.wrapping_sub(1) & self.mask];
        std::array::from_fn(|ch| newer[ch] + (older[ch] - newer[ch]) * f)
    }
}

/// Writes `x` into a buffer that goes round, from `at`.
#[inline]
fn write_ring<T: Copy>(ring: &mut [T], at: usize, x: &[T]) {
    let (first, rest) = x.split_at(x.len().min(ring.len() - at));
    ring[at..at + first.len()].copy_from_slice(first);
    ring[..rest.len()].copy_from_slice(rest);
}

/// TPT State-Variable Filter (stereo) matching Roller's `FxEngine::Svf`.
#[derive(Clone, Default)]
struct RollerSvf {
    ic1: Frame,
    ic2: Frame,
}

const LOW_PASS: u8 = 0;
const BAND_PASS: u8 = 1;
const HIGH_PASS: u8 = 2;

impl RollerSvf {
    fn reset(&mut self) {
        *self = Self::default();
    }

    /// Filters `audio` into `out`, with `g` the cutoff's setting at each frame.
    #[inline(always)]
    fn run<const MODE: u8>(&mut self, audio: &[Frame], g: &[f32], k: f32, out: &mut [Frame]) {
        let mut a1 = [0.0f32; BLOCK];
        let a1 = &mut a1[..audio.len()];
        let at = |g: f32| 1.0 / (1.0 + g * (g + k));
        if g.iter().all(|&x| x == g[0]) {
            a1.fill(at(g[0]));
        } else {
            for (a1, &g) in a1.iter_mut().zip(g) {
                *a1 = at(g);
            }
        }
        let (mut ic1, mut ic2) = (self.ic1, self.ic2);
        for (((x, out), &a1), &g) in audio.iter().zip(out).zip(&*a1).zip(g) {
            let a2 = g * a1;
            let a3 = g * a2;
            for ch in 0..2 {
                let v3 = x[ch] - ic2[ch];
                let v1 = a1 * ic1[ch] + a2 * v3;
                let v2 = ic2[ch] + a2 * ic1[ch] + a3 * v3;
                ic1[ch] = 2.0 * v1 - ic1[ch];
                ic2[ch] = 2.0 * v2 - ic2[ch];
                out[ch] = match MODE {
                    LOW_PASS => v2,
                    BAND_PASS => v1,
                    _ => x[ch] - k * v1 - v2,
                };
            }
        }
        (self.ic1, self.ic2) = (ic1, ic2);
    }
}

/// D16 Decimort-modeled Pre-Amp ported directly from `roller/Source/PreAmp.h`:
/// clean gain -> symmetric hard clip at 0 dBFS (no oversampling, gritty folded harmonics) ->
/// 2-stage RBJ low-pass rolloff (-1.9 dB @ 12 kHz, -4.7 dB @ 16 kHz, -13.6 dB @ 19 kHz).
#[derive(Clone)]
pub struct DecimortPreAmp {
    stages: [RbjStage; 2],
    state: [BiquadState; 2],
    smooth_coef: f64,
    gain: f64,
    tone: f64,
    drive_db: f32,
    /// The gain `drive_db` asks for, kept so it isn't worked out again on every sample.
    target_gain: f64,
}

/// What a stage remembers, left and right.
#[derive(Clone, Copy, Default)]
struct BiquadState {
    z1: Frame,
    z2: Frame,
}

#[derive(Clone, Copy, Default)]
struct RbjStage {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl RbjStage {
    fn low_pass(fc: f64, q: f64, sr: f64) -> Self {
        let w = TWO_PI * fc / sr;
        let c = w.cos();
        let alpha = w.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        let b0 = (1.0 - c) / 2.0 / a0;
        let b1 = (1.0 - c) / a0;
        Self {
            b0: b0 as f32,
            b1: b1 as f32,
            b2: b0 as f32,
            a1: (-2.0 * c / a0) as f32,
            a2: ((1.0 - alpha) / a0) as f32,
        }
    }

    #[inline(always)]
    fn run(&self, x: Frame, s: &mut BiquadState) -> Frame {
        let y: Frame = std::array::from_fn(|ch| self.b0 * x[ch] + s.z1[ch]);
        s.z1 = std::array::from_fn(|ch| self.b1 * x[ch] - self.a1 * y[ch] + s.z2[ch]);
        s.z2 = std::array::from_fn(|ch| self.b2 * x[ch] - self.a2 * y[ch]);
        y
    }
}

impl DecimortPreAmp {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate as f64;
        Self {
            stages: [
                RbjStage::low_pass(18374.0f64.min(0.45 * sr), 0.455, sr),
                RbjStage::low_pass(19460.0f64.min(0.46 * sr), 0.479, sr),
            ],
            state: [BiquadState::default(); 2],
            smooth_coef: (-1.0 / (0.02 * sr)).exp(),
            gain: 1.0,
            tone: 0.0,
            drive_db: 0.0,
            target_gain: 1.0,
        }
    }

    pub fn reset(&mut self) {
        self.state = [BiquadState::default(); 2];
        self.drive_db = 0.0;
        self.target_gain = 1.0;
        self.gain = 1.0;
        self.tone = 0.0;
    }

    pub fn set_drive_db(&mut self, db: f32) {
        self.drive_db = db.clamp(0.0, 30.0);
        self.target_gain = if self.drive_db > 0.0 {
            10.0f64.powf(self.drive_db as f64 / 20.0)
        } else {
            1.0
        };
    }

    /// Whether sound passes straight through, with no drive on or fading out.
    #[inline]
    fn is_idle(&self) -> bool {
        self.drive_db <= 0.0 && self.gain == 1.0 && self.tone == 0.0
    }

    /// Runs a block through it, in place.
    fn render(&mut self, audio: &mut [Frame]) {
        let target_tone = (self.drive_db as f64 / 2.0).clamp(0.0, 1.0);
        let (mut gain, mut tone) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
        let (gain, tone) = (&mut gain[..audio.len()], &mut tone[..audio.len()]);
        if self.gain == self.target_gain && self.tone == target_tone {
            gain.fill(self.gain as f32);
            tone.fill(self.tone as f32);
        } else {
            for (gain, tone) in gain.iter_mut().zip(tone.iter_mut()) {
                self.gain = self.target_gain + (self.gain - self.target_gain) * self.smooth_coef;
                self.tone = target_tone + (self.tone - target_tone) * self.smooth_coef;
                (*gain, *tone) = (self.gain as f32, self.tone as f32);
            }
            if (self.gain - self.target_gain).abs() < 1e-6 && (self.tone - target_tone).abs() < 1e-6 {
                (self.gain, self.tone) = (self.target_gain, target_tone);
            }
        }
        for (x, gain) in audio.iter_mut().zip(gain) {
            *x = x.map(|x| (x * *gain).clamp(-1.0, 1.0));
        }
        let mut state = self.state;
        for (x, tone) in audio.iter_mut().zip(tone) {
            let lp = self.stages[1].run(self.stages[0].run(*x, &mut state[0]), &mut state[1]);
            *x = std::array::from_fn(|ch| x[ch] + *tone * (lp[ch] - x[ch]));
        }
        self.state = state;
    }
}

/// A slow control, worked out every `CONTROL_RATE` samples and slid between.
#[derive(Clone, Default)]
struct Ramp {
    value: f64,
    step: f64,
    left: u32,
    ready: bool,
}

impl Ramp {
    /// The control's value now. `at(n)` gives its exact value `n` samples from now; it's asked
    /// for the end of each block, and the control slides there in a straight line, so it never
    /// lags behind the exact value as a held one would.
    #[inline]
    fn next(&mut self, at: impl Fn(f64) -> f64) -> f64 {
        if self.left == 0 {
            if !self.ready {
                self.value = at(0.0);
                self.ready = true;
            }
            self.step = (at(CONTROL_RATE as f64) - self.value) / CONTROL_RATE as f64;
            self.left = CONTROL_RATE;
        }
        self.left -= 1;
        let v = self.value;
        self.value += self.step;
        v
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TimeEffect {
    None,
    Stutter,
    RepeatPitch,
    RollSlower,
    Freeze,
    Randomize,
    TapeStop,
    TapeStart,
    SpinBack,
    HalfSpeed,
    DoubleLoop,
    Akai,
    Silk,
}

#[derive(Clone)]
struct Reader {
    kind: TimeEffect,
    w0: i64,
    t: f64,
    len: f64,
    seg_t: f64,
    pos: f64,
    param: f64,
    param2: f64,
    k: i32,
    cycle_start: f64,
    cycle_count: f64,
    prev_start: f64,
    prev_len: f64,
    grain_pos: [f64; 2],
    grain_pos_r: [f64; 2],
    grain_age: [f64; 2],
    grain_clock: f64,
    chunk_src: f64,
    lp: [f32; 2],
    /// How far its lowpass moves towards each sample.
    lp_coef: Ramp,
    seed: u32,
    /// The stretch of history a repeating effect goes on using, from the first sample to past the
    /// last. It's copied out of the history buffer before that comes round and overwrites it.
    keep: (i64, i64),
    /// How far the copy has got.
    copied: i64,
}

impl Default for Reader {
    fn default() -> Self {
        Self {
            kind: TimeEffect::None,
            w0: 0,
            t: 0.0,
            len: 64.0,
            seg_t: 0.0,
            pos: 0.0,
            param: 0.0,
            param2: 0.0,
            k: 0,
            cycle_start: 0.0,
            cycle_count: 0.0,
            prev_start: 0.0,
            prev_len: 64.0,
            grain_pos: [0.0; 2],
            grain_pos_r: [0.0; 2],
            grain_age: [1e12, 1e12],
            grain_clock: 0.0,
            chunk_src: 0.0,
            lp: [0.0; 2],
            lp_coef: Ramp::default(),
            seed: 1,
            keep: (0, 0),
            copied: 0,
        }
    }
}

impl Reader {
    /// The kept stretch, once all of it is copied.
    #[inline]
    fn kept(&self) -> Option<(i64, i64)> {
        (self.keep.1 > self.keep.0 && self.copied >= self.keep.1).then_some(self.keep)
    }

    #[inline]
    fn rnd(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.seed >> 8) as f32) / 16777216.0
    }
}

/// How much of the track is left under the resonator, so its hits still cut through, and how much
/// ringing goes over it.
const RESONATOR_DRY: f32 = 0.6;
const RESONATOR_WET: f32 = 0.5;

/// Keeps a ringing comb within +/-4: untouched up to 2, then rounded off instead of clipped.
#[inline]
fn soft_limit(x: f32) -> f32 {
    let over = x.abs() - 2.0;
    if over <= 0.0 { x } else { (2.0 + 2.0 * tanh(0.5 * over)).copysign(x) }
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
enum ColourSlot {
    SilkFlange = 0,
    PitchShift = 1,
    DetuneSpread = 2,
    Crush = 3,
    Drive = 4,
    RingMod = 5,
    Comb = 6,
    JetFlanger = 7,
    LowpassSweep = 8,
    HighpassSweep = 9,
    BandWobble = 10,
    Gate = 11,
    Skip = 12,
    PanChop = 13,
    Resonator = 14,
}

const NUM_COLOUR: usize = 15;

/// Half a turn on from a phase of 0 to 1.
#[inline(always)]
fn half_on(phase: f64) -> f64 {
    if phase >= 0.5 { phase - 0.5 } else { phase + 0.5 }
}

/// Moves a phase of 0 to 1 on by less than a turn, either way.
#[inline(always)]
fn turn(phase: &mut f64, by: f64) -> f64 {
    let p = *phase + by;
    *phase = if p < 0.0 {
        p + 1.0
    } else if p >= 1.0 {
        p - 1.0
    } else {
        p
    };
    *phase
}

/// cos(π·x) for `x` within half a turn of 0, as a Taylor series that is right to the last digit or so of
/// an f32. It's how loud a piece of sound is, `x` of its length from its middle.
#[inline(always)]
fn swell(x: f32) -> f32 {
    let y = PI * x;
    let y2 = y * y;
    1.0 + y2 * (-0.5 + y2 * (1.0 / 24.0 + y2 * (-1.0 / 720.0 + y2 * (1.0 / 40320.0 - y2 / 3628800.0))))
}

/// The two pieces a pitch shifter plays at once, half a turn apart.
struct Pieces {
    phase: [f64; BLOCK],
    /// How loud each is.
    gain: [[f32; 2]; BLOCK],
}

impl Pieces {
    /// Moves `phase` on by `by` for each of `n` samples.
    #[inline(always)]
    fn new(phase: &mut f64, by: f64, n: usize) -> Self {
        let mut s = Self { phase: [0.0; BLOCK], gain: [[0.0; 2]; BLOCK] };
        for p in &mut s.phase[..n] {
            *p = turn(phase, by);
        }
        for (gain, p) in s.gain[..n].iter_mut().zip(&s.phase[..n]) {
            let p = *p as f32;
            *gain = [swell(p - 0.5), swell(if p >= 0.5 { p - 1.0 } else { p })];
        }
        s
    }

    /// What sample `i` of `n` sounds like, from a ring that already holds all `n`. The pieces are `w` long.
    #[inline(always)]
    fn play<const N: usize>(&self, ring: &Ring<N>, w: f64, i: usize, n: usize) -> [f32; N] {
        let (p, [g1, g2]) = (self.phase[i], self.gain[i]);
        let a = ring.tap(p * w + 2.0, n - 1 - i);
        let b = ring.tap(half_on(p) * w + 2.0, n - 1 - i);
        std::array::from_fn(|ch| a[ch] * g1 + b[ch] * g2)
    }
}

#[derive(Clone, Default)]
struct ColourState {
    active: bool,
    val: u8,
    amount: f32,
    start: i64,
    phase: f64,
    phase2: f64,
    hold: [f32; 2],
    level: [f32; 2],
    env_in: f32,
    env_out: f32,
    dc_x: [f32; 2],
    dc_y: [f32; 2],
    /// Constants that depend only on `val` and the sample rate, set by `set_colour`. What each
    /// holds depends on the slot; see `colour_params`.
    p: [f64; 6],
    /// A filter setting, the ring mod's step, or a flanger's delay, left and right.
    ctl: [Ramp; 2],
}

pub struct RollerRack {
    sr: f64,
    now: i64,
    smooth_coef: f32,
    fast_coef: f32,
    /// How quickly a sounding comb slides to a new pitch and feedback: 15 ms.
    comb_glide: f64,
    /// Drive's 250 ms level follower.
    env_coef: f32,
    fade_samples: f64,
    // Compact ~3.0s stereo history buffer (131,072 samples @ 44.1kHz = 1 MB per track)
    hist: Vec<Frame>,
    hist_mask: usize,
    /// What the current repeating effect keeps, in the same places as in the history buffer. This is
    /// as big again, so that recording never has to stop for it.
    kept: Vec<[f32; 2]>,
    // Time effect switching with 3ms crossfade
    current: Reader,
    previous: Reader,
    switch_fade_left: i32,
    switch_fade_len: i32,
    /// How many samples back the next time effect starts replaying from.
    catch: i64,
    // Colour effects + Decimort PreAmp
    preamp: DecimortPreAmp,
    colour: [ColourState; NUM_COLOUR],
    flange_ring: Ring<2>,
    pitch_ring: Ring<2>,
    comb_ring: Ring<2>,
    /// The comb's last `CMF`, which waits here for a `CMB` if none is on.
    comb_feedback: u8,
    resonator: Resonator,
    /// The last `RSD`, which waits here for an `RSN` if none is on.
    resonator_shape: u8,
    jet_ring: Ring<2>,
    spread_ring: Ring<1>,
    lp_sweep: RollerSvf,
    hp_sweep: RollerSvf,
    band: RollerSvf,
    // Throw sends (smoothly gated; tails ring in master FxBus after release!)
    echo_throw_target: f32,
    echo_throw_amt: f32,
    reverb_throw_target: f32,
    reverb_throw_amt: f32,
    /// What `is_completely_idle` said after the last sample, kept so an idle track skips the
    /// check, which walks every colour slot. Anything that can engage an effect clears it.
    idle: bool,
}

impl RollerRack {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate as f64;
        // 2^17 = 131,072 frames (~2.97 s @ 44.1 kHz) -> 1.0 MB per track (8 MB for all 8 tracks)
        let hist_len = next_pow2((sr * 2.5) as usize);
        Self {
            sr,
            now: 0,
            smooth_coef: (1.0 - (-1.0 / (0.004 * sr)).exp()) as f32,
            fast_coef: (1.0 - (-1.0 / (0.001 * sr)).exp()) as f32,
            comb_glide: 1.0 - (-1.0 / (0.015 * sr)).exp(),
            env_coef: (1.0 - (-1.0 / (0.25 * sr)).exp()) as f32,
            fade_samples: 0.0015 * sr,
            hist: vec![[0.0; 2]; hist_len],
            hist_mask: hist_len - 1,
            kept: vec![[0.0; 2]; hist_len],
            current: Reader::default(),
            previous: Reader::default(),
            switch_fade_left: 0,
            catch: 0,
            switch_fade_len: ((0.003 * sr) as i32).max(1),
            preamp: DecimortPreAmp::new(sample_rate),
            colour: std::array::from_fn(|_| ColourState::default()),
            // Each is as long as its effect reaches back, and no longer, as that's less to go round
            flange_ring: Ring::new((sr * 0.0075) as usize),
            pitch_ring: Ring::new((sr * 0.05) as usize + BLOCK + 8),
            comb_ring: Ring::new((sr / 20.0) as usize),
            comb_feedback: 0,
            resonator: Resonator::new(sample_rate),
            resonator_shape: 0,
            jet_ring: Ring::new((sr * 0.0075) as usize),
            spread_ring: Ring::new((sr * 0.04) as usize + BLOCK + 8),
            lp_sweep: RollerSvf::default(),
            hp_sweep: RollerSvf::default(),
            band: RollerSvf::default(),
            echo_throw_target: 0.0,
            echo_throw_amt: 0.0,
            reverb_throw_target: 0.0,
            reverb_throw_amt: 0.0,
            idle: true,
        }
    }

    /// Approximate heap bytes owned by this track's Roller rack (for 512 MB budget verification).
    pub fn mem_bytes(&self) -> usize {
        std::mem::size_of_val(&self.hist[..])
            + std::mem::size_of_val(&self.kept[..])
            + self.flange_ring.mem_bytes()
            + self.pitch_ring.mem_bytes()
            + self.comb_ring.mem_bytes()
            + self.jet_ring.mem_bytes()
            + self.spread_ring.mem_bytes()
    }

    pub fn clear_all(&mut self) {
        if self.current.kind != TimeEffect::None {
            self.switch_to(Reader::default());
        }
        for c in &mut self.colour {
            c.active = false;
        }
        self.comb_feedback = 0;
        self.resonator_shape = 0;
        self.preamp.set_drive_db(0.0);
        self.echo_throw_target = 0.0;
        self.reverb_throw_target = 0.0;
        self.idle = self.is_completely_idle();
    }

    pub fn reset(&mut self) {
        self.hist.fill([0.0; 2]);
        self.flange_ring.clear();
        self.pitch_ring.clear();
        self.comb_ring.clear();
        self.jet_ring.clear();
        self.spread_ring.clear();
        self.lp_sweep.reset();
        self.hp_sweep.reset();
        self.band.reset();
        self.preamp.reset();
        self.current = Reader::default();
        self.previous = Reader::default();
        self.switch_fade_left = 0;
        for c in &mut self.colour {
            *c = ColourState::default();
        }
        self.comb_feedback = 0;
        self.resonator_shape = 0;
        self.echo_throw_target = 0.0;
        self.echo_throw_amt = 0.0;
        self.reverb_throw_target = 0.0;
        self.reverb_throw_amt = 0.0;
        self.now = 0;
        self.idle = true;
    }

    pub fn has_active_fx(&self) -> bool {
        self.current.kind != TimeEffect::None
            || self.colour.iter().any(|c| c.active)
            || self.preamp.drive_db > 0.0
            || self.echo_throw_target > 0.0
            || self.reverb_throw_target > 0.0
    }

    #[inline]
    fn is_completely_idle(&self) -> bool {
        self.current.kind == TimeEffect::None
            && self.switch_fade_left == 0
            && self.preamp.drive_db <= 0.0
            && self.preamp.tone < 1e-6
            && self.echo_throw_target == 0.0
            && self.echo_throw_amt == 0.0
            && self.reverb_throw_target == 0.0
            && self.reverb_throw_amt == 0.0
            && !self.colour.iter().any(|c| c.active || c.amount > 0.0)
    }

    /// Whether sound passes straight through, with no effect on or fading out.
    #[inline]
    pub fn is_idle(&self) -> bool {
        self.idle
    }

    /// Whether an effect is playing old sound in place of the new, and won't fade out by itself as
    /// `TPS` and `SPN` do.
    pub fn repeats(&self) -> bool {
        !matches!(self.current.kind, TimeEffect::None | TimeEffect::TapeStop | TimeEffect::SpinBack)
    }

    /// Applies a latched Roller tracker command (`val == 0` disables that effect; `FXO` clears all).
    /// The next effect repeats what played this long ago, in time with it, if it's one that repeats
    /// and that is still in the history. An effect already repeating it goes on with its own copy.
    pub fn catch(&mut self, frames_ago: u64) {
        self.catch = frames_ago.min(i64::MAX as u64) as i64;
    }

    pub fn apply_command(&mut self, cmd: FxCmd, val: u8, bpm: f32) {
        self.apply(cmd, val, bpm);
        self.idle = self.is_completely_idle();
    }

    fn apply(&mut self, cmd: FxCmd, val: u8, bpm: f32) {
        let spb = self.sr * 60.0 / (bpm.max(40.0) as f64);
        let catch = std::mem::take(&mut self.catch);

        if cmd == FxCmd::Fxo {
            self.clear_all();
            return;
        }

        // --- Decimort PreAmp ---
        if cmd == FxCmd::Pre {
            let db = if val == 0 {
                0.0
            } else {
                (val as f32 / 255.0) * 30.0
            };
            self.preamp.set_drive_db(db);
            return;
        }

        // --- Comb Feedback ---
        if cmd == FxCmd::Cmf {
            self.comb_feedback = val;
            let comb = &self.colour[ColourSlot::Comb as usize];
            if comb.active {
                self.set_colour(ColourSlot::Comb, comb.val);
            }
            return;
        }

        // --- Resonator Shape ---
        if cmd == FxCmd::Rsd {
            self.resonator_shape = val;
            let resonator = &self.colour[ColourSlot::Resonator as usize];
            if resonator.active {
                self.set_colour(ColourSlot::Resonator, resonator.val);
            }
            return;
        }

        // --- Throw Sends ---
        if cmd == FxCmd::Eht {
            self.echo_throw_target = (val as f32) / 255.0;
            return;
        }
        if cmd == FxCmd::Rvt {
            self.reverb_throw_target = (val as f32) / 255.0;
            return;
        }

        // --- Time Effects ---
        let time_kind = match cmd {
            FxCmd::Stu => Some(TimeEffect::Stutter),
            FxCmd::Rpt => Some(TimeEffect::RepeatPitch),
            FxCmd::Rls => Some(TimeEffect::RollSlower),
            FxCmd::Frz => Some(TimeEffect::Freeze),
            FxCmd::Rnd => Some(TimeEffect::Randomize),
            FxCmd::Tps => Some(TimeEffect::TapeStop),
            FxCmd::Tpu => Some(TimeEffect::TapeStart),
            FxCmd::Spn => Some(TimeEffect::SpinBack),
            FxCmd::Hlf => Some(TimeEffect::HalfSpeed),
            FxCmd::Dbl => Some(TimeEffect::DoubleLoop),
            FxCmd::Aka => Some(TimeEffect::Akai),
            FxCmd::Slk => Some(TimeEffect::Silk),
            _ => None,
        };

        if let Some(kind) = time_kind {
            if val == 0 {
                if self.current.kind == kind {
                    self.switch_to(Reader::default());
                }
                if kind == TimeEffect::Silk {
                    self.colour[ColourSlot::SilkFlange as usize].active = false;
                }
            } else {
                let from = self.now - catch;
                let mut reader = self.make_reader(kind, val, spb, from);
                if catch > 0 {
                    let c = &self.current;
                    if c.kind == kind && c.w0 == from && c.kept().is_some() && reader.keep.1 <= c.keep.1 {
                        (reader.keep, reader.copied) = (c.keep, c.copied);
                        (reader.t, reader.seg_t) = (catch as f64, catch as f64 % reader.len);
                    } else if catch as f64 > self.history_room() {
                        reader = self.make_reader(kind, val, spb, self.now);
                    } else {
                        (reader.t, reader.seg_t) = (catch as f64, catch as f64 % reader.len);
                        // Changing it starts the pitch over
                        reader.k = if c.kind == kind { 0 } else { (catch as f64 / reader.len) as i32 };
                    }
                }
                self.switch_to(reader);
                // Silk also engages its companion tempo-synced Jet Flanger
                if kind == TimeEffect::Silk {
                    self.set_colour(ColourSlot::SilkFlange, val);
                } else {
                    self.colour[ColourSlot::SilkFlange as usize].active = false;
                }
            }
            return;
        }

        // --- Colour Effects ---
        let colour_slot = match cmd {
            FxCmd::Cru => Some(ColourSlot::Crush),
            FxCmd::Drv => Some(ColourSlot::Drive),
            FxCmd::Jet => Some(ColourSlot::JetFlanger),
            FxCmd::Cmb => Some(ColourSlot::Comb),
            FxCmd::Rsn => Some(ColourSlot::Resonator),
            FxCmd::Rng => Some(ColourSlot::RingMod),
            FxCmd::Det => Some(ColourSlot::DetuneSpread),
            FxCmd::Shf => Some(ColourSlot::PitchShift),
            FxCmd::Wob => Some(ColourSlot::BandWobble),
            FxCmd::Gat => Some(ColourSlot::Gate),
            FxCmd::Pch => Some(ColourSlot::PanChop),
            FxCmd::Skp => Some(ColourSlot::Skip),
            FxCmd::Lps => Some(ColourSlot::LowpassSweep),
            FxCmd::Hps => Some(ColourSlot::HighpassSweep),
            _ => None,
        };

        if let Some(slot) = colour_slot {
            if val == 0 {
                self.colour[slot as usize].active = false;
            } else {
                self.set_colour(slot, val);
            }
        }
    }

    /// The constants a colour effect needs for `val`, worked out here once rather than on every
    /// sample. The same sums as before, in the same order and precision, so the sound is unchanged.
    fn colour_params(&self, slot: ColourSlot, val: u8) -> [f64; 6] {
        let sr = self.sr;
        let hi = (val >> 4) as f64;
        let lo = (val & 0x0F) as f64;
        let svf_g = |fc: f64| -> f32 { (PI * (fc.clamp(20.0, sr * 0.45) / sr) as f32).tan() };
        let q_to_k = |reso: f64| -> f32 { (1.0 / (0.5 + 7.5 * reso.clamp(0.0, 1.0))) as f32 };
        match slot {
            ColourSlot::PitchShift => {
                let semis = match val >> 4 {
                    1 => -12.0,
                    2 => -7.0,
                    3 => -5.0,
                    4 => 5.0,
                    5 => 7.0,
                    6 => 12.0,
                    7 => 24.0,
                    n => (n as f64) - 8.0,
                };
                let ratio = 2.0f64.powf(semis / 12.0);
                let w = (0.05 * sr).clamp(0.005 * sr, self.pitch_ring.mask as f64 - (BLOCK + 4) as f64);
                let mix = if (val & 0x0F) == 0 { 1.0 } else { (lo / 15.0) as f32 };
                [(1.0 - ratio) / w, w, mix as f64, 0.0, 0.0, 0.0]
            }
            ColourSlot::DetuneSpread => {
                let cents = 3.0 + (hi / 15.0) * 47.0;
                let width = if (val & 0x0F) == 0 { 1.0 } else { lo / 15.0 };
                let w = 0.04 * sr;
                let up = 2.0f64.powf(cents / 1200.0);
                let hi_side = (0.5 + 0.5 * width) as f32;
                [(1.0 - up) / w, (1.0 - 1.0 / up) / w, w, hi_side as f64, (1.0 - hi_side) as f64, 0.0]
            }
            ColourSlot::Crush => {
                let bits = 16.0 - (hi / 15.0) * 14.0; // 16..2 bits
                let rate = 44100.0 * (2000.0f64 / 44100.0).powf(lo / 15.0);
                let q = 2.0f32.powf(bits as f32 - 1.0);
                [rate / sr, q as f64, (1.0 / q) as f64, 0.0, 0.0, 0.0]
            }
            ColourSlot::Drive => {
                let gain_db = 20.0 + (hi / 15.0) * 30.0;
                let tone_hz = 10000.0 * (1000.0f64 / 10000.0).powf(lo / 15.0);
                let gain = 10.0f32.powf(gain_db as f32 / 20.0);
                let bias_out = 0.2f32.tanh();
                let hp_r = (-TWO_PI * 100.0 / sr).exp() as f32;
                let lp_a = (1.0 - (-TWO_PI * tone_hz.min(sr * 0.45) / sr).exp()) as f32;
                [gain as f64, bias_out as f64, hp_r as f64, lp_a as f64, 0.0, 0.0]
            }
            ColourSlot::RingMod => [30.0 * (5000.0f64 / 30.0).powf(hi / 15.0), lo / 15.0, 0.0, 0.0, 0.0, 0.0],
            ColourSlot::Comb => {
                let note = val.min(0x7F) as f64;
                let pitch_hz = 440.0 * 2.0f64.powf((note - 69.0) / 12.0);
                // The ring is read before this sample goes in, which is one sample of delay already
                let d = (sr / pitch_hz - 1.0).clamp(1.0, self.comb_ring.mask as f64 - 2.0);
                let fb = 0.98 * if self.comb_feedback == 0 { 0xE0 } else { self.comb_feedback } as f64 / 255.0;
                [d, fb, 0.0, 0.0, 0.0, 0.0]
            }
            ColourSlot::Resonator => {
                // Structure is most in tune at 4
                let shape = if self.resonator_shape == 0 { 0x48 } else { self.resonator_shape };
                let digit = |d: u8| d as f64 / 15.0;
                [val.min(0x7F) as f64, digit(shape >> 4), digit(shape & 0x0F), 0.0, 0.0, 0.0]
            }
            ColourSlot::LowpassSweep | ColourSlot::HighpassSweep => {
                let is_lp = slot == ColourSlot::LowpassSweep;
                let sweep_beats = 0.25 * (16.0f64).powf(lo / 15.0); // 0.25..4 beats
                let target_fc = if is_lp {
                    5000.0 * (100.0f64 / 5000.0).powf(hi / 15.0)
                } else {
                    500.0 * (10000.0f64 / 500.0).powf(hi / 15.0)
                };
                // The cutoff once the sweep has arrived, as the per-sample sum gives it at 1.0
                let end_fc = if is_lp {
                    18000.0 * (target_fc / 18000.0).powf(1.0)
                } else {
                    20.0 * (target_fc / 20.0).powf(1.0)
                };
                let k = q_to_k(if is_lp { 0.35 } else { 0.22 });
                [sweep_beats, target_fc, svf_g(end_fc) as f64, k as f64, 0.0, 0.0]
            }
            ColourSlot::BandWobble => {
                let rate_beats = match val >> 4 {
                    0..=2 => 2.0,
                    3..=5 => 1.0,
                    6..=8 => 0.5,
                    9..=11 => 0.25,
                    _ => 0.125,
                };
                [rate_beats, 1.5 + 2.5 * (lo / 15.0), q_to_k(0.35 + 0.45 * (lo / 15.0)) as f64, 0.0, 0.0, 0.0]
            }
            _ => [0.0; 6],
        }
    }

    fn set_colour(&mut self, slot: ColourSlot, val: u8) {
        let params = self.colour_params(slot, val);
        // An idle rack doesn't feed the comb's rings, so they still hold whatever it last played
        if slot == ColourSlot::Comb && self.idle {
            let end = self.now as usize;
            self.comb_ring.fill_from(&self.hist, self.hist_mask, end);
        }
        let s = &mut self.colour[slot as usize];
        let fresh = s.amount < 1e-3;
        s.active = true;
        s.val = val;
        s.p = params;
        s.ctl = Default::default();
        s.start = self.now;
        match slot {
            ColourSlot::Crush => s.phase = 1.0,
            ColourSlot::Drive if fresh => {
                s.env_out = 2.0 * 0.6 * 0.6;
                s.dc_x = [0.0; 2];
                s.dc_y = [0.0; 2];
                s.hold = [0.0; 2];
                s.level = [0.0; 2];
            }
            // Its delay and feedback, which slide to new values only while it is sounding
            ColourSlot::Comb if fresh => (s.phase, s.phase2) = (params[0], params[1]),
            ColourSlot::Resonator if fresh => {
                self.resonator.start([params[0] as f32, params[1] as f32, params[2] as f32]);
            }
            ColourSlot::LowpassSweep if fresh => self.lp_sweep.reset(),
            ColourSlot::HighpassSweep if fresh => self.hp_sweep.reset(),
            ColourSlot::BandWobble if fresh => self.band.reset(),
            ColourSlot::Skip if fresh => s.level[0] = 1.0,
            _ => {}
        }
    }

    fn switch_to(&mut self, next: Reader) {
        self.previous = self.current.clone();
        self.current = next;
        self.switch_fade_left = self.switch_fade_len;
    }

    /// The longest stretch of history an effect can count on, leaving time to start copying it.
    fn history_room(&self) -> f64 {
        self.hist_mask as f64 - 1024.0
    }

    /// Copies what the current effect keeps, as it comes in. It waits for the last effect to finish
    /// fading out, as that may still be playing its own.
    #[inline]
    fn keep_history(&mut self, r: &mut Reader) {
        if r.copied >= r.keep.1 || self.switch_fade_left > 0 {
            return;
        }
        // Faster than the recording that is on its way to overwrite it
        let end = (r.copied + 8).min(r.keep.1).min(self.now + 1);
        for p in r.copied..end {
            let i = p as usize & self.hist_mask;
            self.kept[i] = self.hist[i];
        }
        r.copied = end.max(r.copied);
    }

    /// `from` is the sample that repeating effects repeat from.
    fn make_reader(&self, kind: TimeEffect, val: u8, spb: f64, from: i64) -> Reader {
        let hi = (val >> 4) as f64;
        let lo = (val & 0x0F) as f64;
        let mut r = Reader {
            kind,
            w0: from,
            t: 0.0,
            pos: self.now as f64,
            seed: ((self.now as u64).wrapping_mul(2654435761) as u32) | 1,
            ..Default::default()
        };

        match kind {
            TimeEffect::Stutter => {
                // High nibble 0..=F spans musical divisions down into audio-rate micro-stutter buzz!
                // From 5 (1/64) upward, alternating powers of 2 and 3/2 triplets climbs in fifths & octaves.
                let div = match val >> 4 {
                    0 => 2.0,           // 1/2
                    1 => 1.0,           // 1/4
                    2 => 0.5,           // 1/8
                    3 => 0.25,          // 1/16
                    4 => 0.125,         // 1/32
                    5 => 0.0625,        // 1/64
                    6 => 1.0 / 24.0,    // 1/96
                    7 => 0.03125,       // 1/128
                    8 => 1.0 / 48.0,    // 1/192
                    9 => 0.015625,      // 1/256
                    10 => 1.0 / 96.0,   // 1/384
                    11 => 0.0078125,    // 1/512
                    12 => 1.0 / 192.0,  // 1/768
                    13 => 0.00390625,   // 1/1024
                    14 => 1.0 / 384.0,  // 1/1536
                    _ => 0.001953125,   // 1/2048 (~1 ms audio-rate buzz)
                };
                r.len = spb * div;
                r.param = if (val & 0x0F) == 0 {
                    1.0
                } else {
                    0.1 + 0.9 * (lo / 15.0)
                }; // gate
            }
            TimeEffect::RepeatPitch => {
                let beats = match val & 0x0F {
                    0..=2 => 0.5,
                    3..=5 => 0.25,
                    6..=8 => 0.125,
                    9..=11 => 1.0,
                    _ => 2.0,
                };
                r.param = hi - 8.0; // semitones per repeat, down or up
                r.len = spb * beats;
                // At most 2 octaves. Going up reads further, so a long piece stops sooner
                let most = 12.0 * (self.history_room() / r.len).log2();
                r.param2 = if r.param > 0.0 { most.floor().clamp(0.0, 24.0) } else { 24.0 };
            }
            TimeEffect::RollSlower => {
                r.param = 1.05 + (hi / 15.0) * 0.95; // decel factor
                let start_beats = match val & 0x0F {
                    0..=3 => 0.125,  // 1/32
                    4..=7 => 0.25,   // 1/16
                    8..=11 => 0.0625,// 1/64
                    _ => 0.03125,    // 1/128
                };
                r.len = spb * start_beats;
                r.param2 = spb * 1.0; // longest = 1 beat
            }
            TimeEffect::Freeze => {
                let ms = 20.0 * (250.0f64 / 20.0).powf(hi / 15.0);
                r.len = self.sr * ms * 0.001;
                r.param = lo / 15.0; // scatter & stereo spread
            }
            TimeEffect::Randomize => {
                let step_beats = match val >> 4 {
                    0..=3 => 0.5,
                    4..=7 => 0.25,
                    8..=11 => 0.125,
                    _ => 1.0,
                };
                r.len = spb * step_beats;
                let max_steps = (self.history_room() / r.len.max(16.0)).floor().max(1.0);
                let wanted = (2.0 + lo).min(max_steps);
                r.param2 = wanted;
            }
            TimeEffect::TapeStop | TimeEffect::TapeStart => {
                // val = duration in 16th-note steps (e.g. 04 = 1 beat, 08 = 2 beats, 10 = 1 bar)
                let beats = (val as f64) * 0.25;
                r.len = spb * beats.clamp(0.125, 8.0);
                r.param2 = 0.35; // gentle tape darkening
            }
            TimeEffect::SpinBack => {
                r.param = 1.0 + (hi / 15.0) * 7.0; // rewind speed 1x..8x
                r.len = spb * (0.25 * (16.0f64).powf(lo / 15.0)); // fade 0.25..4 beats
                r.param2 = 0.3;
            }
            TimeEffect::HalfSpeed => {
                r.param = 0.25 + (1.0 - hi / 15.0) * 0.5; // 0x80 -> ~0.5
                r.param2 = 20000.0 * (1000.0f64 / 20000.0).powf(lo / 15.0); // tone LP
            }
            TimeEffect::DoubleLoop => {
                r.param = match val >> 4 {
                    0..=3 => 2.0,
                    4..=7 => 1.5,
                    8..=11 => 3.0,
                    _ => 4.0,
                };
                let beats = match val & 0x0F {
                    0..=3 => 1.0,
                    4..=7 => 0.5,
                    8..=11 => 0.25,
                    _ => 2.0,
                };
                r.len = spb * beats;
            }
            TimeEffect::Akai => {
                // High nibble = cycle length (0 = 120ms smooth -> F = 5ms classic buzzy Akai)
                let cycle_ms = 120.0 * (5.0f64 / 120.0).powf(hi / 15.0);
                let stretch = 1.0 - (lo / 15.0) * 0.9; // 1.0 -> 0.1 (lo=8 => ~0.52)
                r.len = self.sr * cycle_ms * 0.001;
                r.pos = 0.0; // how far it has skipped ahead
                r.param = stretch;
                r.param2 = cycle_ms;
            }
            TimeEffect::Silk => {
                let stretch = 1.0 - (hi / 15.0) * 0.85;
                r.len = self.sr * 0.080; // 80 ms classic silk cycle
                r.pos = 0.0;
                r.param = stretch;
                r.param2 = 80.0;
            }
            TimeEffect::None => {}
        }

        r.len = r.len.round().max(16.0);

        // How far before and after now it will go on reading
        let (before, after) = match kind {
            TimeEffect::Stutter => (self.fade_samples, r.len),
            TimeEffect::RepeatPitch => (0.0, r.len * 2.0f64.powf(if r.param > 0.0 { r.param2 / 12.0 } else { 0.0 })),
            TimeEffect::RollSlower => (0.0, r.param2),
            TimeEffect::Freeze => (r.len * (1.0 + 1.5 * r.param), 0.0),
            TimeEffect::Randomize => (r.len * r.param2, 0.0),
            TimeEffect::DoubleLoop => (r.len, 0.0),
            _ => return r,
        };
        // The ends are padded for the interpolation
        let start = from - before.min(self.history_room()) as i64 - 4;
        let end = (from + after as i64 + 5).min(start + self.history_room() as i64);
        r.keep = (start.max(0), end);
        r.copied = r.keep.0;
        r
    }

    /// The sound at `p`, which is kept within the history.
    #[inline(always)]
    fn read_history(&self, kept: Option<(i64, i64)>, p: f64) -> (f32, f32) {
        let (buf, first, last) = match kept {
            Some((start, end)) => (&self.kept, start, end - 1),
            None => (&self.hist, self.now - self.hist_mask as i64 + 8, self.now),
        };
        let p = p.clamp(first as f64, last as f64);
        let fl = p.floor();
        let (i, f) = (fl as i64, (p - fl) as f32);
        let at = |k: i64| buf[(i + k).clamp(first, last) as usize & self.hist_mask];
        let around = [at(-1), at(0), at(1), at(2)];
        let [l, r] = std::array::from_fn(|ch| Self::hermite(f, around.map(|x| x[ch])));
        (l, r)
    }

    /// The left of one place and the right of another.
    #[inline(always)]
    fn read_history_apart(&self, kept: Option<(i64, i64)>, left: f64, right: f64) -> (f32, f32) {
        (self.read_history(kept, left).0, self.read_history(kept, right).1)
    }

    /// The value `f` of the way from `x0` to `x1`.
    #[inline(always)]
    fn hermite(f: f32, [xm1, x0, x1, x2]: [f32; 4]) -> f32 {
        let c1 = 0.5 * (x1 - xm1);
        let c2 = xm1 - 2.5 * x0 + 2.0 * x1 - 0.5 * x2;
        let c3 = 0.5 * (x2 - xm1) + 1.5 * (x0 - x1);
        ((c3 * f + c2) * f + c1) * f + x0
    }

    /// A Hann window, `a` of the way through a grain.
    #[inline(always)]
    fn grain_window(a: f32) -> f32 {
        let c = swell(a - 0.5);
        c * c
    }

    #[inline]
    fn trap_over(ph: f64, len: f64, fade: f64) -> f32 {
        if fade < 1.0 {
            return if ph < len { 1.0 } else { 0.0 };
        }
        ((ph / fade).min((len - ph) / fade)).clamp(0.0, 1.0) as f32
    }

    #[inline]
    fn render_reader(
        &self,
        r: &mut Reader,
        in_l: f32,
        in_r: f32,
        spb: f64,
    ) -> (f32, f32) {
        if r.kind == TimeEffect::None || r.t < 0.0 {
            r.t += 1.0;
            return (in_l, in_r);
        }

        let t = r.t;
        let w0 = r.w0 as f64;
        let xfade = self.fade_samples.min(r.len * 0.25);
        let mut l: f32;
        let mut rr: f32;
        let mut g = 1.0f32;

        // `fc` is the cutoff a number of samples from now
        let apply_lp = |lp: &mut [f32; 2], coef: &mut Ramp, a: &mut f32, b: &mut f32, fc: &dyn Fn(f64) -> f64| {
            let k = coef.next(|n| 1.0 - (-TWO_PI * fc(n).clamp(30.0, self.sr * 0.45) / self.sr).exp()) as f32;
            lp[0] += k * (*a - lp[0]);
            lp[1] += k * (*b - lp[1]);
            *a = lp[0];
            *b = lp[1];
        };

        match r.kind {
            TimeEffect::Stutter => {
                let gate = r.param;
                let n = (t / r.len).floor();
                let ph = t - n * r.len;
                if gate >= 0.999 {
                    let (mut ol, mut or) = self.read_history(r.kept(), w0 + ph);
                    if xfade >= 1.0 && ph > r.len - xfade {
                        let (bl, br) = self.read_history(r.kept(), w0 + ph - r.len);
                        let f = ((ph - (r.len - xfade)) / xfade) as f32;
                        ol += (bl - ol) * f;
                        or += (br - or) * f;
                    }
                    l = ol;
                    rr = or;
                } else {
                    let len = r.len * gate;
                    if ph < len {
                        let (ol, or) = self.read_history(r.kept(), w0 + ph);
                        l = ol;
                        rr = or;
                        g = Self::trap_over(ph, len, xfade.max(1.0));
                    } else {
                        l = 0.0;
                        rr = 0.0;
                    }
                }
            }
            TimeEffect::RollSlower => {
                let (ol, or) = self.read_history(r.kept(), w0 + r.seg_t);
                l = ol;
                rr = or;
                g = Self::trap_over(r.seg_t, r.len, xfade);
                r.seg_t += 1.0;
                if r.seg_t >= r.len {
                    r.seg_t = 0.0;
                    r.len = (r.len * r.param).round().min(r.param2.round()).max(16.0);
                }
            }
            TimeEffect::RepeatPitch => {
                let semis = (r.k as f64 * r.param).clamp(-r.param2, r.param2);
                let sp = exp2(semis / 12.0);
                let (ol, or) = self.read_history(r.kept(), w0 + r.seg_t * sp);
                l = ol;
                rr = or;
                g = Self::trap_over(r.seg_t, r.len, xfade);
                r.seg_t += 1.0;
                if r.seg_t >= r.len {
                    r.seg_t = 0.0;
                    r.k += 1;
                }
            }
            TimeEffect::Freeze => {
                if r.grain_clock <= 0.0 {
                    let s = (r.k & 1) as usize;
                    let scatter = r.param;
                    let r1 = r.rnd() as f64;
                    let r2 = r.rnd() as f64;
                    r.grain_pos[s] = w0 - r.len - r1 * r.len * scatter;
                    r.grain_pos_r[s] = if scatter > 0.0 {
                        r.grain_pos[s] - r2 * r.len * scatter * 0.5
                    } else {
                        r.grain_pos[s]
                    };
                    r.grain_age[s] = 0.0;
                    r.k += 1;
                    r.grain_clock = r.len * 0.5;
                }
                l = 0.0;
                rr = 0.0;
                let per_sample = 1.0 / r.len;
                for s in 0..2 {
                    if r.grain_age[s] >= r.len {
                        continue;
                    }
                    let a = r.grain_age[s] * per_sample;
                    let w = if r.k == 1 && a < 0.5 {
                        1.0
                    } else {
                        Self::grain_window(a as f32)
                    };
                    let (left, right) = (r.grain_pos[s] + r.grain_age[s], r.grain_pos_r[s] + r.grain_age[s]);
                    let (gl, gr) = if (right - left).abs() > 0.5 {
                        self.read_history_apart(r.kept(), left, right)
                    } else {
                        self.read_history(r.kept(), left)
                    };
                    l += gl * w;
                    rr += gr * w;
                    r.grain_age[s] += 1.0;
                }
                r.grain_clock -= 1.0;
            }
            TimeEffect::Randomize => {
                if r.seg_t == 0.0 {
                    let repeat = r.k > 0 && r.rnd() < 0.33;
                    if !repeat {
                        let pick = (r.rnd() as f64 * r.param2).floor();
                        r.chunk_src = w0 - r.len * (1.0 + pick);
                    }
                    r.k += 1;
                }
                let (ol, or) = self.read_history(r.kept(), r.chunk_src + r.seg_t);
                l = ol;
                rr = or;
                g = Self::trap_over(r.seg_t, r.len, xfade);
                r.seg_t += 1.0;
                if r.seg_t >= r.len {
                    r.seg_t = 0.0;
                }
            }
            TimeEffect::DoubleLoop => {
                let ph = (r.param * t) % r.len;
                let (ol, or) = self.read_history(r.kept(), w0 - r.len + ph);
                l = ol;
                rr = or;
                g = Self::trap_over(ph, r.len, xfade.max(1.0));
            }
            TimeEffect::TapeStop | TimeEffect::TapeStart => {
                let (kind, len) = (r.kind, r.len);
                let speed = |t: f64| {
                    let done = (t / len).min(1.0);
                    if kind == TimeEffect::TapeStop {
                        let left = 1.0 - done;
                        left * left.sqrt() // To the power of 1.5
                    } else {
                        done * done
                    }
                };
                let sp = speed(t);
                g = if kind == TimeEffect::TapeStop { sp * 30.0 } else { t / (0.25 * len) }.min(1.0) as f32;
                let (mut ol, mut or) = self.read_history(r.kept(), r.pos);
                r.pos += sp;
                let dark = 2.0 * r.param2;
                apply_lp(&mut r.lp, &mut r.lp_coef, &mut ol, &mut or, &|n| 20000.0 * speed(t + n).max(0.01).powf(dark));
                l = ol;
                rr = or;
            }
            TimeEffect::SpinBack => {
                let sp = -r.param * (t / (0.08 * spb)).min(1.0);
                let (mut ol, mut or) = self.read_history(r.kept(), r.pos);
                r.pos += sp;
                let left = (1.0 - t / r.len).max(0.0);
                g = left as f32;
                let (len, dark) = (r.len, 2.0 * r.param2);
                apply_lp(&mut r.lp, &mut r.lp_coef, &mut ol, &mut or, &|n| 20000.0 * (1.0 - (t + n) / len).max(0.01).powf(dark));
                l = ol;
                rr = or;
            }
            TimeEffect::HalfSpeed => {
                let speed = r.param;
                if r.k == 0 {
                    r.seg_t = t * speed;
                    r.k = 1;
                }
                let (mut ol, mut or) = self.read_history(r.kept(), w0 + r.seg_t);
                r.seg_t += speed;
                if r.param2 < 19000.0 {
                    let fc = r.param2;
                    apply_lp(&mut r.lp, &mut r.lp_coef, &mut ol, &mut or, &|_| fc);
                }
                l = ol;
                rr = or;
            }
            TimeEffect::Akai | TimeEffect::Silk => {
                let stretch = r.param;
                if r.k == 0 || r.cycle_count >= r.len {
                    r.prev_start = r.cycle_start;
                    r.prev_len = r.len;
                    // It falls further behind all the time. Before the history runs out, it skips
                    // ahead by a whole number of beats, so it comes back in time with the song
                    let beats = (self.history_room() - r.len) / spb;
                    let skip = spb * 2.0f64.powf(beats.max(1.0).log2().floor());
                    if t * (1.0 - stretch) - r.pos >= skip {
                        r.pos += skip;
                    }
                    r.cycle_start = w0 + t * stretch + r.pos;
                    r.cycle_count = 0.0;
                    r.len = (self.sr * r.param2 * 0.001).round().max(16.0);
                    r.k += 1;
                }
                (l, rr) = self.read_history(r.kept(), r.cycle_start + r.cycle_count);
                // The piece before plays on for a moment under the start of this one, so the join
                // doesn't click
                let fade = (r.len * 0.25).min(self.sr * 0.010);
                if r.k > 1 && r.cycle_count < fade {
                    let f = (r.cycle_count / fade) as f32;
                    let f = f * f * (3.0 - 2.0 * f);
                    let (pl, pr) = self.read_history(r.kept(), r.prev_start + r.prev_len + r.cycle_count);
                    l = pl + (l - pl) * f;
                    rr = pr + (rr - pr) * f;
                }
                r.cycle_count += 1.0;
            }
            TimeEffect::None => {
                l = in_l;
                rr = in_r;
            }
        }

        r.t += 1.0;
        (l * g, rr * g)
    }

    /// A flanger: the sound over itself, a delay behind that sweeps to and fro.
    #[inline(always)]
    fn jet_sweep(
        ring: &mut Ring<2>,
        ctl: &mut [Ramp; 2],
        audio: &[Frame],
        wet: &mut [Frame],
        sr: f64,
        cycles: impl Fn(f64) -> f64,
        depth: f64,
        fb: f32,
    ) {
        let makeup = (1.0 - fb * fb).max(0.01).sqrt();
        // cos(x) is sin(x + a quarter turn)
        let delay = |turns: f64| ((0.0003 + 0.0067 * depth * (0.5 - 0.5 * sin_turns(turns + 0.25))) * sr).max(1.0);
        for (i, (x, wet)) in audio.iter().zip(wet).enumerate() {
            let left = ctl[0].next(|n| delay(cycles(i as f64 + n)));
            let right = ctl[1].next(|n| delay(cycles(i as f64 + n) + 0.04));
            let y = [ring.tap(left, 0)[0], ring.tap(right, 0)[1]];
            ring.push(std::array::from_fn(|ch| (x[ch] + fb * y[ch]).clamp(-2.0, 2.0)));
            *wet = std::array::from_fn(|ch| 0.71 * (x[ch] + makeup * y[ch]));
        }
    }

    /// What an effect that is off does with a block. Some take in the sound anyway, so that turning
    /// them on is click-free and instant.
    #[inline(always)]
    fn listen(&mut self, slot: ColourSlot, audio: &[Frame]) {
        match slot {
            ColourSlot::SilkFlange => self.flange_ring.push_block(audio),
            ColourSlot::PitchShift => self.pitch_ring.push_block(audio),
            ColourSlot::DetuneSpread => self.feed_spread(audio),
            ColourSlot::Comb => self.comb_ring.push_block(audio),
            ColourSlot::JetFlanger => self.jet_ring.push_block(audio),
            ColourSlot::Drive => {
                let a = self.env_coef;
                let mut env = self.colour[slot as usize].env_in;
                for [l, r] in audio {
                    env += a * (l * l + r * r - env);
                }
                self.colour[slot as usize].env_in = if env.abs() < 1e-20 { 0.0 } else { env };
            }
            _ => {}
        }
    }

    #[inline(always)]
    fn feed_spread(&mut self, audio: &[Frame]) {
        let mut mono = [[0.0f32; 1]; BLOCK];
        for (m, [l, r]) in mono.iter_mut().zip(audio) {
            *m = [0.5 * (l + r)];
        }
        self.spread_ring.push_block(&mono[..audio.len()]);
    }

    /// Works out what a block sounds like through one colour effect, fully on. Returns how much of that
    /// its setting mixes in, up to 1.
    #[inline(always)]
    fn render_wet(
        &mut self,
        slot: ColourSlot,
        audio: &[Frame],
        wet: &mut [Frame],
        now: i64,
        spb: f64,
        beats: &[f64],
    ) -> f32 {
        let n = audio.len();
        let sr = self.sr;
        let s = &mut self.colour[slot as usize];
        let val = s.val;
        let lo = (val & 0x0F) as f64;
        let elapsed = (now - s.start) as f64;
        let svf_g = |fc: f64| -> f32 { (PI * (fc.clamp(20.0, sr * 0.45) / sr) as f32).tan() };

        match slot {
            ColourSlot::SilkFlange => {
                let per_sample = 1.0 / (spb * 4.0).max(1.0);
                let depth = (lo / 15.0).max(0.2);
                let cycles = |i: f64| (elapsed + i) * per_sample;
                Self::jet_sweep(&mut self.flange_ring, &mut s.ctl, audio, wet, sr, cycles, depth, 0.75);
            }
            ColourSlot::JetFlanger => {
                let cycle_beats = match val >> 4 {
                    0..=2 => 16.0,
                    3..=5 => 8.0,
                    6..=8 => 4.0,
                    9..=11 => 2.0,
                    _ => 1.0,
                };
                let per_sample = 1.0 / (spb * cycle_beats).max(1.0);
                let fb = ((lo / 15.0) * 0.94).max(0.4) as f32;
                let cycles = |i: f64| (elapsed + i) * per_sample;
                Self::jet_sweep(&mut self.jet_ring, &mut s.ctl, audio, wet, sr, cycles, 1.0, fb);
            }
            ColourSlot::PitchShift => {
                let [inc, w, mix, ..] = s.p;
                let pieces = Pieces::new(&mut s.phase, inc, n);
                self.pitch_ring.push_block(audio);
                for (i, wet) in wet.iter_mut().enumerate() {
                    *wet = pieces.play(&self.pitch_ring, w, i, n);
                }
                return mix as f32;
            }
            ColourSlot::DetuneSpread => {
                let [inc_up, inc_down, w, hi_side, lo_side, _] = s.p;
                let up = Pieces::new(&mut s.phase, inc_up, n);
                let down = Pieces::new(&mut s.phase2, inc_down, n);
                self.feed_spread(audio);
                let (hi_side, lo_side) = (hi_side as f32, lo_side as f32);
                for (i, (wet, [l, r])) in wet.iter_mut().zip(audio).enumerate() {
                    let [a] = up.play(&self.spread_ring, w, i, n);
                    let [b] = down.play(&self.spread_ring, w, i, n);
                    *wet = [
                        0.75 * l + 0.65 * (a * hi_side + b * lo_side),
                        0.75 * r + 0.65 * (a * lo_side + b * hi_side),
                    ];
                }
            }
            ColourSlot::Crush => {
                let rate = s.p[0];
                let (q, one_step) = (s.p[1] as f32, s.p[2] as f32);
                let (mut phase, mut hold) = (s.phase, s.hold);
                for (x, wet) in audio.iter().zip(wet) {
                    phase += rate;
                    if phase >= 1.0 {
                        phase -= phase.floor();
                        hold = x.map(|x| (x * q).round() * one_step);
                    }
                    *wet = hold;
                }
                (s.phase, s.hold) = (phase, hold);
            }
            ColourSlot::Drive => {
                let bias = 0.2f32;
                let a = self.env_coef;
                let [gain, bias_out, hp_r, lp_a, ..] = s.p.map(|x| x as f32);
                let (mut dc_x, mut dc_y) = (s.dc_x, s.dc_y);
                for (x, wet) in audio.iter().zip(wet.iter_mut()) {
                    for ch in 0..2 {
                        dc_y[ch] = x[ch] - dc_x[ch] + hp_r * dc_y[ch];
                        dc_x[ch] = x[ch];
                        wet[ch] = gain * dc_y[ch] + bias;
                    }
                }
                (s.dc_x, s.dc_y) = (dc_x, dc_y);
                for x in wet.as_flattened_mut() {
                    *x = tanh(*x) - bias_out;
                }
                let (mut hold, mut level) = (s.hold, s.level);
                let (mut env_in, mut env_out) = (s.env_in, s.env_out);
                let mut envs = [[0.0f32; 2]; BLOCK];
                for ((x, wet), envs) in audio.iter().zip(wet.iter_mut()).zip(&mut envs) {
                    for ch in 0..2 {
                        hold[ch] += lp_a * (wet[ch] - hold[ch]);
                        level[ch] += lp_a * (hold[ch] - level[ch]);
                    }
                    *wet = level;
                    env_in += a * (x[0] * x[0] + x[1] * x[1] - env_in);
                    env_out += a * (level[0] * level[0] + level[1] * level[1] - env_out);
                    *envs = [env_in, env_out];
                }
                (s.hold, s.level, s.env_in, s.env_out) = (hold, level, env_in, env_out);
                // As loud as it went in
                for (wet, [env_in, env_out]) in wet.iter_mut().zip(envs) {
                    let makeup = (env_in / env_out.max(1e-12)).sqrt().clamp(0.02, 2.0);
                    let makeup = if env_out > 1e-12 { makeup } else { 0.3 };
                    *wet = wet.map(|x| x * makeup);
                }
            }
            ColourSlot::RingMod => {
                let [freq, drift_amt, ..] = s.p;
                let mut phases = [0.0f64; BLOCK];
                for (i, phase) in phases[..n].iter_mut().enumerate() {
                    // The drift wanders at 0.13 and 0.37 Hz, so its step only needs working out now and then
                    let step = s.ctl[0].next(|n| {
                        let ts = (elapsed + i as f64 + n) / sr;
                        let drift = drift_amt * (sin_turns(0.13 * ts) + 0.5 * sin_turns(0.37 * ts));
                        freq * exp2(drift) / sr
                    });
                    *phase = turn(&mut s.phase, step);
                }
                for ((x, wet), phase) in audio.iter().zip(wet).zip(phases) {
                    let m = sin_turns_f32(phase);
                    *wet = x.map(|x| x * m);
                }
            }
            ColourSlot::Comb => {
                let glide = self.comb_glide;
                let (to_delay, to_fb) = (s.p[0], s.p[1]);
                let (mut delay, mut feedback) = (s.phase, s.phase2);
                let loudness = |fb: f32| (1.0 - fb * fb).max(0.01).sqrt();
                let mut makeup = loudness(feedback as f32);
                for (x, wet) in audio.iter().zip(wet) {
                    delay += (to_delay - delay) * glide;
                    if feedback != to_fb {
                        feedback += (to_fb - feedback) * glide;
                        makeup = loudness(feedback as f32);
                    }
                    let fb = feedback as f32;
                    let late = self.comb_ring.tap(delay, 0);
                    let y = std::array::from_fn(|ch| soft_limit(x[ch] + fb * late[ch]));
                    self.comb_ring.push(y);
                    *wet = y.map(|y| y * makeup);
                }
                // A billionth of the way off is as good as there
                if (to_fb - feedback).abs() < 1e-9 {
                    feedback = to_fb;
                }
                (s.phase, s.phase2) = (delay, feedback);
            }
            ColourSlot::Resonator => {
                let [note, structure, damping, ..] = s.p;
                let settings = [note as f32, structure as f32, damping as f32];
                for (&[l, r], wet) in audio.iter().zip(wet) {
                    let (rl, rr) = self.resonator.next(0.5 * (l + r), settings);
                    *wet = [
                        soft_limit(l * RESONATOR_DRY + rl * RESONATOR_WET),
                        soft_limit(r * RESONATOR_DRY + rr * RESONATOR_WET),
                    ];
                }
            }
            ColourSlot::LowpassSweep | ColourSlot::HighpassSweep => {
                let is_lp = slot == ColourSlot::LowpassSweep;
                let [sweep_beats, target_fc, end_g, k, ..] = s.p;
                let from_fc = if is_lp { 18000.0 } else { 20.0 };
                let span = (spb * sweep_beats).max(1.0);
                let mut g = [end_g as f32; BLOCK];
                for (i, g) in g[..n].iter_mut().enumerate() {
                    let elapsed = elapsed + i as f64;
                    // Once the sweep arrives the cutoff stops moving
                    if elapsed >= span {
                        break;
                    }
                    *g = s.ctl[0].next(|n| {
                        let sweep = ((elapsed + n) / span).min(1.0);
                        svf_g(from_fc * (target_fc / from_fc).powf(sweep)) as f64
                    }) as f32;
                }
                if is_lp {
                    self.lp_sweep.run::<LOW_PASS>(audio, &g[..n], k as f32, wet);
                } else {
                    self.hp_sweep.run::<HIGH_PASS>(audio, &g[..n], k as f32, wet);
                }
            }
            ColourSlot::BandWobble => {
                let [rate_beats, span, k, ..] = s.p;
                let mut g = [0.0f32; BLOCK];
                for (g, beats) in g.iter_mut().zip(beats) {
                    // The song moves on one beat every `spb` samples
                    *g = s.ctl[0].next(|n| {
                        let lfo = 0.5 + 0.5 * sin_turns((beats + n / spb) / rate_beats);
                        svf_g(948.7 * exp2(span * (lfo - 0.5))) as f64
                    }) as f32;
                }
                self.band.run::<BAND_PASS>(audio, &g[..n], k as f32, wet);
                for x in wet.as_flattened_mut() {
                    *x *= 1.6;
                }
            }
            ColourSlot::Gate => {
                let steps_per_beat = match val >> 4 {
                    0..=3 => 2.0,
                    4..=7 => 4.0,
                    8..=11 => 8.0,
                    _ => 16.0,
                };
                let len = 0.9 - (lo / 15.0) * 0.8;
                let mut level = s.level[0];
                for ((x, wet), beats) in audio.iter().zip(wet).zip(beats) {
                    let steps = beats * steps_per_beat;
                    let open = if steps - steps.floor() < len { 1.0 } else { 0.0 };
                    level += (open - level) * self.fast_coef;
                    *wet = x.map(|x| x * level);
                }
                s.level[0] = level;
            }
            ColourSlot::Skip => {
                let steps_per_beat = match val >> 4 {
                    0..=3 => 1.0,
                    4..=7 => 2.0,
                    8..=11 => 4.0,
                    _ => 8.0,
                };
                let every = match val & 0x0F {
                    0..=4 => 2i64,
                    5..=9 => 3,
                    _ => 4,
                };
                let mut level = s.level[0];
                for ((x, wet), beats) in audio.iter().zip(wet).zip(beats) {
                    let step = (beats * steps_per_beat).floor() as i64;
                    let want = if step.rem_euclid(every) == every - 1 { 0.0 } else { 1.0 };
                    level += (want - level) * self.fast_coef;
                    *wet = x.map(|x| x * level);
                }
                s.level[0] = level;
            }
            ColourSlot::PanChop => {
                let steps_per_beat = match val >> 4 {
                    0..=2 => 1.0,
                    3..=5 => 2.0,
                    6..=8 => 4.0,
                    9..=11 => 8.0,
                    _ => 16.0,
                };
                let width = if (val & 0x0F) == 0 { 1.0 } else { (lo / 15.0) as f32 };
                let (hi_side, lo_side) = (0.5 + 0.5 * width, 0.5 - 0.5 * width);
                let mut level = s.level;
                for ((&[l, r], wet), beats) in audio.iter().zip(wet).zip(beats) {
                    let right = ((beats * steps_per_beat).floor() as i64) & 1 != 0;
                    let want = if right { [lo_side, hi_side] } else { [hi_side, lo_side] };
                    let m = 0.5 * (l + r) * 1.41;
                    for ch in 0..2 {
                        level[ch] += (want[ch] - level[ch]) * self.fast_coef;
                        wet[ch] = m * level[ch];
                    }
                }
                s.level = level;
            }
        }
        1.0
    }

    /// Processes one stereo track frame, as `render` does a block.
    pub fn process_sample(&mut self, in_l: f32, in_r: f32, bpm: f32, beats: f64) -> [f32; 6] {
        let (mut audio, mut throws) = ([[in_l, in_r]], [[0.0; 4]]);
        self.render(&mut audio, &mut throws, bpm, &[beats]);
        let ([[l, r]], [[dl, dr, rl, rr]]) = (audio, throws);
        [l, r, dl, dr, rl, rr]
    }

    /// Runs a block of a track, of up to `BLOCK` frames, in place, through:
    /// History buffer -> Time FX -> Decimort PreAmp -> Colour FX Stack -> Throw Sends.
    ///
    /// `beats` is where the song is at each frame. `throws` gets what goes to the delay and reverb on
    /// top of the track's own sends, left and right of each. If that's nothing, they're left as they
    /// were and this says so by returning `false`.
    #[inline]
    pub fn render(&mut self, audio: &mut [[f32; 2]], throws: &mut [[f32; 4]], bpm: f32, beats: &[f64]) -> bool {
        // Nothing to hear or fade out: all there is to do is remember, for the time effects
        if self.idle {
            self.record(audio);
            return false;
        }
        self.render_active(audio, throws, bpm, beats)
    }

    /// Writes a block into the history.
    fn record(&mut self, audio: &[[f32; 2]]) {
        write_ring(&mut self.hist, self.now as usize & self.hist_mask, audio);
        self.now += audio.len() as i64;
    }

    #[inline(always)]
    fn record_frame(&mut self, frame: Frame) {
        self.hist[self.now as usize & self.hist_mask] = frame;
    }

    #[inline(never)]
    fn render_active(&mut self, audio: &mut [[f32; 2]], throws: &mut [[f32; 4]], bpm: f32, beats: &[f64]) -> bool {
        let spb = self.sr * 60.0 / (bpm.max(40.0) as f64);
        let start = self.now;

        // 1. Time effect (with 3 ms crossfade when switching)
        if self.switch_fade_left > 0 || self.current.kind != TimeEffect::None {
            self.render_time(audio, spb);
        } else {
            self.record(audio);
        }

        // 2. Decimort Pre-Amp
        if !self.preamp.is_idle() {
            self.preamp.render(audio);
        }

        // 3. Colour stack (in Roller's exact musical order), each over the whole block before the next
        let mut wet = [[0.0f32; 2]; BLOCK];
        macro_rules! colours {
            ($($slot:ident)*) => { $(self.render_colour::<{ ColourSlot::$slot as usize }>(ColourSlot::$slot, audio, &mut wet, start, spb, beats);)* };
        }
        colours!(SilkFlange PitchShift DetuneSpread Crush Drive RingMod Comb Resonator JetFlanger
            LowpassSweep HighpassSweep BandWobble Gate Skip PanChop);

        // 4. Throw sends (gated input; tails ring naturally inside master FxBus!)
        let throwing = [self.echo_throw_target, self.echo_throw_amt, self.reverb_throw_target, self.reverb_throw_amt] != [0.0; 4];
        if throwing {
            let slide = |amt: &mut f32, target: f32, coef: f32| {
                *amt += (target - *amt) * coef;
                if target == 0.0 && *amt < 1e-5 {
                    *amt = 0.0;
                }
                *amt
            };
            for (&[l, r], throw) in audio.iter().zip(throws) {
                let echo = slide(&mut self.echo_throw_amt, self.echo_throw_target, self.smooth_coef);
                let reverb = slide(&mut self.reverb_throw_amt, self.reverb_throw_target, self.smooth_coef);
                *throw = [l * echo, r * echo, l * reverb, r * reverb];
            }
        }

        self.idle = self.is_completely_idle();
        throwing
    }

    /// Replaces a block with what the time effect plays from the history.
    fn render_time(&mut self, audio: &mut [[f32; 2]], spb: f64) {
        let mut current = std::mem::take(&mut self.current);
        let mut previous = std::mem::take(&mut self.previous);
        for frame in audio {
            let [l, r] = *frame;
            self.record_frame(*frame);
            let (cl, cr) = self.render_reader(&mut current, l, r, spb);
            *frame = [cl, cr];
            if self.switch_fade_left > 0 {
                let (pl, pr) = self.render_reader(&mut previous, l, r, spb);
                let f = 1.0 - (self.switch_fade_left as f32 / self.switch_fade_len as f32);
                self.switch_fade_left -= 1;
                *frame = [pl + (cl - pl) * f, pr + (cr - pr) * f];
            }
            self.keep_history(&mut current);
            self.now += 1;
        }
        (self.current, self.previous) = (current, previous);
    }

    /// Runs a block through one colour effect. There's a copy of this for each, with only that effect
    /// in it, so the choice between them isn't made on every sample.
    #[inline(never)]
    fn render_colour<const SLOT: usize>(
        &mut self,
        slot: ColourSlot,
        audio: &mut [Frame],
        wet: &mut [Frame; BLOCK],
        start: i64,
        spb: f64,
        beats: &[f64],
    ) {
        let state = &self.colour[SLOT];
        let target = if state.active { 1.0 } else { 0.0 };
        if state.amount == target && !state.active {
            self.listen(slot, audio);
            return;
        }
        let wet = &mut wet[..audio.len()];
        let mix = self.render_wet(slot, audio, wet, start, spb, beats);

        let state = &mut self.colour[SLOT];
        if state.amount != target {
            for (x, wet) in audio.iter_mut().zip(wet) {
                state.amount += (target - state.amount) * self.smooth_coef;
                if (target - state.amount).abs() < 1e-4 {
                    state.amount = target;
                }
                let amount = state.amount * mix;
                *x = std::array::from_fn(|ch| x[ch] + (wet[ch] - x[ch]) * amount);
            }
        } else if mix >= 1.0 {
            audio.copy_from_slice(wet);
        } else {
            for (x, wet) in audio.iter_mut().zip(wet) {
                *x = std::array::from_fn(|ch| x[ch] + (wet[ch] - x[ch]) * mix);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = 44100;

    fn sine(hz: f64, i: usize) -> f32 {
        (0.2 * (TWO_PI * hz * i as f64 / SR as f64).sin()) as f32
    }

    /// Runs `n` samples of `input` through the rack and returns the left side.
    fn run(rack: &mut RollerRack, n: usize, input: impl Fn(usize) -> f32) -> Vec<f32> {
        (0..n).map(|i| rack.process_sample(input(i), input(i), 120.0, 0.0)[0]).collect()
    }

    /// The engine cuts its blocks short at every step of the song, so their length mustn't be heard.
    #[test]
    fn every_effect_sounds_the_same_in_blocks_of_any_length() {
        use FxCmd::*;
        let all = [
            Stu, Rpt, Rls, Frz, Rnd, Tps, Tpu, Spn, Hlf, Dbl, Aka, Slk, Pre, Cru, Drv, Jet, Cmb, Rng, Det, Shf, Wob,
            Gat, Pch, Skp, Lps, Hps, Eht, Rvt, Rsn,
        ];
        // On at a quarter of a second, off at three quarters
        let play = |cmd: FxCmd, lengths: &[usize]| -> Vec<[f32; 6]> {
            let mut rack = RollerRack::new(SR);
            let (mut out, mut at) = (Vec::new(), 0);
            let mut lengths = lengths.iter().cycle();
            while at < SR as usize {
                let next = [11025, 33075, 44100].into_iter().find(|&x| x > at).unwrap();
                let n = (*lengths.next().unwrap()).min(next - at);
                let mut audio: Vec<Frame> = (at..at + n).map(|i| [sine(220.0, i), sine(331.0, i)]).collect();
                let beats: Vec<f64> = (at..at + n).map(|i| i as f64 * 2.0 / SR as f64).collect();
                let mut throws = vec![[0.0; 4]; n];
                rack.render(&mut audio, &mut throws, 120.0, &beats);
                out.extend(audio.iter().zip(&throws).map(|(a, t)| [a[0], a[1], t[0], t[1], t[2], t[3]]));
                at += n;
                match at {
                    11025 => rack.apply_command(cmd, 0x88, 120.0),
                    33075 => rack.apply_command(cmd, 0, 120.0),
                    _ => {}
                }
            }
            out
        };
        for cmd in all {
            let one = play(cmd, &[1]);
            for lengths in [&[BLOCK][..], &[7, 64, 1, 33]] {
                let blocks = play(cmd, lengths);
                assert_eq!(one.len(), blocks.len());
                let apart = one.iter().flatten().zip(blocks.iter().flatten()).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
                assert!(apart < 1e-4, "{cmd:?} in blocks of {lengths:?} is {apart} apart");
            }
        }
    }

    #[test]
    fn a_ring_written_in_blocks_goes_round() {
        let (mut one, mut blocks) = (Ring::<1>::new(16), Ring::<1>::new(16));
        let x: Vec<[f32; 1]> = (0..50).map(|i| [i as f32]).collect();
        for part in x.chunks(7) {
            part.iter().for_each(|x| one.push(*x));
            blocks.push_block(part);
        }
        assert_eq!((&one.d, one.w), (&blocks.d, blocks.w));
        assert_eq!(blocks.tap(0.0, 0), [49.0]);
        assert_eq!(blocks.tap(2.5, 3), [43.5]);
    }

    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0, |m, s| m.max(s.abs()))
    }

    fn biggest_step(x: &[f32]) -> f32 {
        x.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
    }

    /// Plays 12 s of a track whose level says what time it is, with `cmd` on from 3 s. Returns the
    /// second of the song each sample was taken from.
    fn heard_from(cmd: FxCmd, val: u8, then: Option<FxCmd>) -> Vec<f32> {
        let mut rack = RollerRack::new(44100);
        (0..12 * 44100)
            .map(|i| {
                if i == 3 * 44100 {
                    rack.apply_command(cmd, val, 120.0);
                }
                if let (Some(next), 485_100) = (then, i) {
                    rack.apply_command(next, 0x80, 120.0); // at 11 s
                }
                let x = i as f32 / 44100.0 / 40.0;
                rack.process_sample(x, x, 120.0, i as f64 / 22050.0)[0] * 40.0
            })
            .collect()
    }

    #[test]
    fn repeating_effects_hold_on_to_their_piece_however_long_they_last() {
        use FxCmd::{Dbl, Frz, Rls, Rnd, Rpt, Stu};
        for (cmd, val) in [(Stu, 0x3F), (Stu, 0x38), (Rpt, 0xA3), (Rpt, 0xF0), (Rpt, 0x69), (Rls, 0x74),
            (Frz, 0xFF), (Rnd, 0x46), (Rnd, 0xCF), (Dbl, 0x01)]
        {
            let heard = heard_from(cmd, val, Some(Frz));
            let late = &heard[8 * 44100..11 * 44100];
            let (latest, loudest) = (peak(late), late.iter().filter(|&&x| x > 0.5).count());
            assert!((1.0..4.05).contains(&latest), "{cmd:?} {val:02X} plays what came at {latest} s");
            assert!(loudest > late.len() / 3, "{cmd:?} {val:02X} fell silent");
            // Another effect started now finds what has just been played, not the old piece
            let next = peak(&heard[505_000..]);
            assert!((10.5..11.1).contains(&next), "after {cmd:?} {val:02X}: {next} s");
        }
    }

    /// Each 1/16 of the input is its own level, so the output says which one is playing.
    #[test]
    fn a_caught_step_is_repeated_even_after_changing_the_rate_much_later() {
        const SR: usize = 44100;
        let step = SR / 8; // 120 BPM
        let level = |i: usize| (1 + (i / step) % 7) as f32 * 0.1;
        for cmd in [FxCmd::Stu, FxCmd::Rpt] {
            let (sixteenth, shorter) = if cmd == FxCmd::Stu { (0x30, 0x40) } else { (0x83, 0x86) };
            let mut rack = RollerRack::new(SR as u32);
            let mut at = 0;
            let mut run = |rack: &mut RollerRack, n: usize| -> Vec<f32> {
                let out = (at..at + n).map(|i| rack.process_sample(level(i), level(i), 120.0, 0.0)[0]).collect();
                at += n;
                out
            };
            let middle = |x: &[f32]| x.chunks(step / 2).map(|half| half[half.len() / 2]).collect::<Vec<_>>();
            run(&mut rack, step * 6);
            rack.catch(step as u64 * 2); // the fifth step, of level 0.5
            rack.apply_command(cmd, sixteenth, 120.0);
            let out = run(&mut rack, step * 40); // longer than the history lasts
            assert!(middle(&out).iter().all(|x| (x - 0.5).abs() < 0.01), "{cmd:?}: {:?}", middle(&out));
            rack.catch(step as u64 * 42);
            rack.apply_command(cmd, shorter, 120.0);
            let out = run(&mut rack, step * 4);
            assert!(out.chunks(step / 2).all(|half| (half[half.len() / 2] - 0.5).abs() < 0.01), "{cmd:?} changed");
        }
    }

    #[test]
    fn stretches_join_their_pieces_without_clicks() {
        // A low sine hardly bends from one sample to the next, and a cut does
        let bend = |x: &[f32]| x.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0f32, f32::max);
        for (cmd, vals) in [(FxCmd::Aka, [0x01u8, 0x77, 0x97, 0xF7]), (FxCmd::Slk, [0x10, 0x50, 0x93, 0xF0])] {
            for val in vals {
                let mut rack = RollerRack::new(SR);
                run(&mut rack, 44100, |i| sine(110.0, i));
                rack.apply_command(cmd, val, 120.0);
                let out = run(&mut rack, 5 * 44100, |i| sine(110.0, i + 44100));
                assert!(bend(&out[1000..]) < 0.004, "{cmd:?} {val:02X} clicks: {}", bend(&out[1000..]));
            }
        }
    }

    #[test]
    fn stretches_skip_ahead_by_whole_beats_and_never_run_out() {
        for val in [0x97, 0x0F, 0xF1] {
            let heard = heard_from(FxCmd::Aka, val, None);
            let behind: Vec<f32> = heard.iter().enumerate().map(|(i, x)| i as f32 / 44100.0 - x).collect();
            let on = &behind[3 * 44100..];
            assert!(peak(on) < 2.2, "{val:02X} falls {} s behind", peak(on));
            // Later on it's still stretching, rather than playing at a fixed distance
            let late = &on[6 * 44100..];
            let least = late.iter().fold(9.0f32, |m, &x| m.min(x));
            assert!(peak(late) - least > 0.05, "{val:02X}");
        }
    }

    #[test]
    fn the_comb_rings_at_its_pitch_and_hollows_out_between() {
        // Every note must be loudest at its own pitch, and clearly quieter a quarter tone either side
        for note in [28u8, 36, 48, 61, 69, 72, 84] {
            let level = |semis: f64| {
                let hz = 440.0 * 2.0f64.powf((note as f64 + semis - 69.0) / 12.0);
                let mut rack = RollerRack::new(SR);
                rack.apply_command(FxCmd::Cmb, note, 120.0);
                rack.apply_command(FxCmd::Cmf, 0xFF, 120.0);
                peak(&run(&mut rack, 44100, |i| 0.1 * sine(hz, i))[33075..])
            };
            let on = level(0.0);
            assert!(on > 0.1, "{note}: {on}");
            for cents in [-10.0, 10.0] {
                assert!(level(cents / 100.0) < on, "{note} is out of tune by {cents} cents or more");
            }
            for semis in [-0.5, 0.5, -6.0, 6.0] {
                assert!(level(semis) < 0.6 * on, "{note} {semis}: {} against {on}", level(semis));
            }
        }
    }

    #[test]
    fn comb_feedback_sets_how_long_it_rings_in_either_order() {
        let ring = |cmds: &[(FxCmd, u8)]| {
            let mut rack = RollerRack::new(SR);
            for &(cmd, val) in cmds {
                rack.apply_command(cmd, val, 120.0);
            }
            run(&mut rack, 4410, |i| sine(220.0, i));
            peak(&run(&mut rack, 4410, |_| 0.0)[2205..])
        };
        let (cmb, usual) = ((FxCmd::Cmb, 57), ring(&[(FxCmd::Cmb, 57)]));
        assert!(ring(&[cmb, (FxCmd::Cmf, 0xFF)]) > 1.5 * usual);
        assert!(ring(&[cmb, (FxCmd::Cmf, 0x40)]) < 0.1 * usual);
        assert_eq!(ring(&[(FxCmd::Cmf, 0xFF), cmb]), ring(&[cmb, (FxCmd::Cmf, 0xFF)]));
        assert_eq!(ring(&[(FxCmd::Cmf, 0xFF), (FxCmd::Fxo, 0), cmb]), usual);
    }

    #[test]
    fn a_sounding_comb_slides_to_a_new_pitch_without_a_click() {
        let mut rack = RollerRack::new(SR);
        let mut at = 0;
        let mut play = |rack: &mut RollerRack, n| {
            let from = at;
            at += n;
            run(rack, n, |i| sine(220.0, from + i))
        };
        rack.apply_command(FxCmd::Cmb, 48, 120.0);
        let mut out = play(&mut rack, 20000);
        for (note, feedback) in [(60, 0), (36, 0xFF), (72, 0x40), (57, 0xF0)] {
            rack.apply_command(FxCmd::Cmb, note, 120.0);
            rack.apply_command(FxCmd::Cmf, feedback, 120.0);
            out.extend(play(&mut rack, 5000));
        }
        // A 220 Hz sine of this size moves 0.006 a sample
        assert!(biggest_step(&out[2000..]) < 0.06, "{}", biggest_step(&out[2000..]));
    }

    #[test]
    fn the_comb_never_replays_what_it_held_last_time() {
        let mut rack = RollerRack::new(SR);
        rack.apply_command(FxCmd::Cmb, 42, 120.0);
        run(&mut rack, 10000, |i| sine(94.0, i));
        rack.apply_command(FxCmd::Cmb, 0, 120.0);
        run(&mut rack, 10000, |_| 0.0);
        rack.apply_command(FxCmd::Cmb, 42, 120.0);
        assert_eq!(peak(&run(&mut rack, 10000, |_| 0.0)), 0.0);
    }

    #[test]
    fn the_comb_stays_bounded_on_loud_input() {
        let mut rack = RollerRack::new(SR);
        rack.apply_command(FxCmd::Cmb, 83, 120.0);
        rack.apply_command(FxCmd::Cmf, 0xFF, 120.0);
        let out = run(&mut rack, SR as usize, |i| 10.0 * sine(987.77, i));
        // Past the fade in, which starts from the dry input
        let ringing = peak(&out[4410..]);
        assert!(ringing > 0.5 && ringing < 1.2, "{ringing}");
    }

    #[test]
    fn the_resonator_rings_at_its_pitch() {
        for note in [36u8, 48, 57, 69, 81] {
            let level = |semis: f64| {
                let hz = 440.0 * 2.0f64.powf((note as f64 + semis - 69.0) / 12.0);
                let mut rack = RollerRack::new(SR);
                rack.apply_command(FxCmd::Rsn, note, 120.0);
                run(&mut rack, 22050, |i| 0.1 * sine(hz, i));
                // What's left after the sound stops is all ringing
                peak(&run(&mut rack, 4410, |_| 0.0)[100..])
            };
            let on = level(0.0);
            for semis in [-0.5, 0.5, -6.0, 6.0] {
                assert!(level(semis) < 0.7 * on, "{note} {semis}: {} against {on}", level(semis));
            }
        }
    }

    #[test]
    fn resonator_shape_sets_how_long_it_rings_in_either_order() {
        let ring = |cmds: &[(FxCmd, u8)]| {
            let mut rack = RollerRack::new(SR);
            for &(cmd, val) in cmds {
                rack.apply_command(cmd, val, 120.0);
            }
            run(&mut rack, 4410, |i| sine(220.0, i));
            peak(&run(&mut rack, 44100, |_| 0.0)[33075..])
        };
        let (rsn, usual) = ((FxCmd::Rsn, 57), ring(&[(FxCmd::Rsn, 57)]));
        assert!(ring(&[rsn, (FxCmd::Rsd, 0x4E)]) > 1.5 * usual);
        assert!(ring(&[rsn, (FxCmd::Rsd, 0x44)]) < 0.3 * usual);
        assert_eq!(ring(&[(FxCmd::Rsd, 0x4E), rsn]), ring(&[rsn, (FxCmd::Rsd, 0x4E)]));
        assert_eq!(ring(&[(FxCmd::Rsd, 0x4E), (FxCmd::Fxo, 0), rsn]), usual);
    }

    #[test]
    fn a_sounding_resonator_slides_to_a_new_pitch_without_a_click() {
        let mut rack = RollerRack::new(SR);
        let mut at = 0;
        let mut play = |rack: &mut RollerRack, n| {
            let from = at;
            at += n;
            run(rack, n, |i| sine(220.0, from + i))
        };
        rack.apply_command(FxCmd::Rsn, 57, 120.0);
        play(&mut rack, 20000);
        let mut out = vec![];
        for (note, shape) in [(60, 0), (45, 0x4F), (69, 0x86), (57, 0x2C)] {
            rack.apply_command(FxCmd::Rsn, note, 120.0);
            rack.apply_command(FxCmd::Rsd, shape, 120.0);
            out.extend(play(&mut rack, 5000));
        }
        rack.apply_command(FxCmd::Rsn, 0, 120.0);
        out.extend(play(&mut rack, 5000));
        assert!(biggest_step(&out) < 0.08, "{}", biggest_step(&out));
        assert!(!rack.has_active_fx() && rack.is_idle());
    }

    #[test]
    fn the_resonator_starts_silent_and_stays_bounded() {
        let mut rack = RollerRack::new(SR);
        for (note, shape) in [(33, 0x4F), (57, 0x4F), (81, 0xFF), (57, 0x0F)] {
            rack.apply_command(FxCmd::Rsn, note, 120.0);
            assert_eq!(peak(&run(&mut rack, 5000, |_| 0.0)), 0.0, "played what it last heard");
            rack.apply_command(FxCmd::Rsd, shape, 120.0);
            let hz = 440.0 * 2.0f64.powf((note as f64 - 69.0) / 12.0);
            let loud = peak(&run(&mut rack, SR as usize, |i| 5.0 * sine(hz, i)));
            assert!(loud > 0.2 && loud < 2.5, "{note} {shape:02X}: {loud}");
            rack.apply_command(FxCmd::Rsn, 0, 120.0);
            run(&mut rack, 5000, |_| 0.0);
        }
    }
}
