//! Stereo send effects (Chorus, Tempo-Synced Ping-Pong Delay, Reverb) + Master Limiter.
//!
//! Works a block at a time, and each effect rests once nothing is sent to it and its tail is over.

use domtracker_core::model::MixerSettings;

use crate::math::{sin_turns, tanh};

/// The most frames the engine renders in one go. Every loop in here is longer than this, so a block
/// never needs to read back something it has written itself.
pub const BLOCK: usize = 64;

pub type Frame = [f32; 2];

/// 160 dB down. A tail that stays below this until nothing louder is left in its loop is over.
const QUIET: f32 = 1e-8;

pub struct FxBus {
    sample_rate: u32,
    // Chorus
    chorus_buf: Vec<Frame>,
    chorus_idx: usize,
    chorus_phase: f32,
    chorus_rest: Rest,
    // Stereo Ping-Pong Delay (max 2 seconds)
    delay_buf: Vec<Frame>,
    delay_idx: usize,
    delay_rest: Rest,
    // Schroeder/Freeverb-style Reverb
    /// Four for the left, then four for the right.
    combs: [Ring; 8],
    /// The combs' lowpasses.
    comb_lp: [f32; 8],
    /// Two in a row for the left, then the same for the right.
    allpasses: [Ring; 4],
    reverb_rest: Rest,
    // Master limiter gain
    lim_gain: f32,
    /// Settings worked out from the tempo and mixer, kept until either changes.
    params: BusParams,
}

/// What `render` needs from the tempo and mixer, worked out only when they change.
#[derive(Clone, Copy, Default)]
struct BusParams {
    /// The tempo's bits and the six mixer settings these come from.
    key: (u32, [u8; 6]),
    phase_inc: f32,
    depth: f32,
    d_samples: usize,
    fb: f32,
    rvb_fb: f32,
    rvb_damp: f32,
    master: f32,
}

impl BusParams {
    fn new(bpm: f32, mixer: &MixerSettings, sample_rate: u32, dlen: usize) -> Self {
        let step_secs = 60.0 / (bpm.max(40.0) * 4.0); // 16th note
        let steps = (mixer.delay_time.max(1) as f32).min(16.0);
        Self {
            key: Self::key(bpm, mixer),
            phase_inc: 0.65 / sample_rate as f32,
            depth: (mixer.chorus_depth as f32 / 255.0) * 180.0 + 15.0,
            d_samples: ((steps * step_secs * sample_rate as f32) as usize).clamp(BLOCK, dlen - 1),
            fb: (mixer.delay_feedback as f32 / 255.0) * 0.85,
            rvb_fb: 0.55 + (mixer.reverb_size as f32 / 255.0) * 0.36,
            rvb_damp: 0.1 + (mixer.reverb_damp as f32 / 255.0) * 0.65,
            master: (mixer.master_volume as f32 / 255.0) * 1.15,
        }
    }

    #[inline]
    fn key(bpm: f32, m: &MixerSettings) -> (u32, [u8; 6]) {
        let mix = [m.chorus_depth, m.delay_time, m.delay_feedback, m.reverb_size, m.reverb_damp, m.master_volume];
        (bpm.to_bits(), mix)
    }
}

/// Notices when an effect has nothing left to play.
struct Rest {
    /// How long it takes everything in the effect's loop to be replaced.
    after: usize,
    quiet_for: usize,
}

impl Rest {
    fn new(after: usize) -> Self {
        Self { after, quiet_for: after }
    }

    /// Whether the effect can be left out, unless something is `sent` to it.
    #[inline]
    fn resting(&self, sent: bool) -> bool {
        !sent && self.quiet_for >= self.after
    }

    /// Hears a block of what has gone into the loop.
    #[inline]
    fn hear(&mut self, loud: bool, frames: usize) {
        self.quiet_for = if loud { 0 } else { self.quiet_for + frames };
    }
}

/// Whether anything in a block is loud enough to matter. Without an early exit, so it runs several
/// samples at a time.
#[inline]
fn is_loud(block: &[Frame]) -> bool {
    block.iter().flatten().fold(false, |loud, x| loud | (x.abs() > QUIET))
}

/// `x % len` for `x` below `2 * len`, without the divide, which is slow on the handhelds' ARM cores.
#[inline]
fn wrap_once(x: usize, len: usize) -> usize {
    if x >= len {
        x - len
    } else {
        x
    }
}

#[inline]
fn flush_denormal(x: f32) -> f32 {
    if x.abs() < 1e-20 {
        0.0
    } else {
        x
    }
}

/// Copies out of a loop of samples, from `at` and round past its end.
#[inline]
fn read_loop<T: Copy>(buf: &[T], at: usize, out: &mut [T]) {
    let first = out.len().min(buf.len() - at);
    let (a, b) = out.split_at_mut(first);
    a.copy_from_slice(&buf[at..at + first]);
    b.copy_from_slice(&buf[..b.len()]);
}

/// Copies into a loop of samples, from `at` and round past its end.
#[inline]
fn write_loop<T: Copy>(buf: &mut [T], at: usize, from: &[T]) {
    let first = from.len().min(buf.len() - at);
    let (a, b) = from.split_at(first);
    buf[at..at + first].copy_from_slice(a);
    buf[..b.len()].copy_from_slice(b);
}

/// A delay of its own full length.
struct Ring {
    buf: Vec<f32>,
    idx: usize,
}

impl Ring {
    fn new(len: usize) -> Self {
        Self { buf: vec![0.0; len], idx: 0 }
    }

    /// What's coming out, before `push` replaces it.
    #[inline]
    fn peek(&self, out: &mut [f32]) {
        read_loop(&self.buf, self.idx, out);
    }

    #[inline]
    fn push(&mut self, block: &[f32]) {
        write_loop(&mut self.buf, self.idx, block);
        self.idx = wrap_once(self.idx + block.len(), self.buf.len());
    }

    #[inline]
    fn allpass(&mut self, x: &mut [f32]) {
        let mut delayed = [0.0f32; BLOCK];
        let delayed = &mut delayed[..x.len()];
        self.peek(delayed);
        for (x, d) in x.iter_mut().zip(delayed.iter_mut()) {
            let (input, old) = (*x, *d);
            *x = -input + old;
            *d = flush_denormal(input + old * 0.5);
        }
        self.push(delayed);
    }
}

/// What the tracks send to each effect, for one block.
pub struct Sends {
    pub chorus: [Frame; BLOCK],
    pub delay: [Frame; BLOCK],
    pub reverb: [Frame; BLOCK],
    /// Whether anything is sent to each of them. If not, its block is all zeros.
    pub used: [bool; 3],
}

impl Default for Sends {
    fn default() -> Self {
        let zero = [[0.0; 2]; BLOCK];
        Self { chorus: zero, delay: zero, reverb: zero, used: [false; 3] }
    }
}

impl Sends {
    /// Makes them silent again.
    pub fn clear(&mut self) {
        for (block, used) in [&mut self.chorus, &mut self.delay, &mut self.reverb].into_iter().zip(&mut self.used) {
            if std::mem::take(used) {
                *block = [[0.0; 2]; BLOCK];
            }
        }
    }
}

impl FxBus {
    pub fn new(sample_rate: u32) -> Self {
        let scale = sample_rate as f32 / 44100.0;
        let s = |n: usize| ((n as f32 * scale) as usize).max(BLOCK);
        let chorus_len = s(2048).max(512);
        let delay_len = ((sample_rate as usize) * 2).max(2 * BLOCK);
        let longest = s(1379) + s(579) + s(464);
        Self {
            sample_rate,
            chorus_buf: vec![[0.0; 2]; chorus_len],
            chorus_idx: 0,
            chorus_phase: 0.0,
            chorus_rest: Rest::new(chorus_len),
            delay_buf: vec![[0.0; 2]; delay_len],
            delay_idx: 0,
            delay_rest: Rest::new(delay_len),
            combs: [1116, 1188, 1277, 1356, 1139, 1211, 1300, 1379].map(|n| Ring::new(s(n))),
            comb_lp: [0.0; 8],
            allpasses: [556, 441, 579, 464].map(|n| Ring::new(s(n))),
            reverb_rest: Rest::new(longest),
            lim_gain: 1.0,
            // A NaN tempo, which no song has, so the first block works the settings out
            params: BusParams { key: (u32::MAX, [0; 6]), ..Default::default() },
        }
    }

    /// Adds the send effects to a block of the dry mix, of up to `BLOCK` frames, and then the master
    /// volume and limiter.
    pub fn render(&mut self, mix: &mut [Frame], sends: &Sends, bpm: f32, mixer: &MixerSettings) {
        if self.params.key != BusParams::key(bpm, mixer) {
            self.params = BusParams::new(bpm, mixer, self.sample_rate, self.delay_buf.len());
        }
        let n = mix.len();
        let [chorus, delay, reverb] = sends.used;
        if self.chorus_rest.resting(chorus) {
            self.chorus_phase = (self.chorus_phase + self.params.phase_inc * n as f32) % 1.0;
        } else {
            self.chorus(mix, &sends.chorus[..n]);
        }
        if !self.delay_rest.resting(delay) {
            self.delay(mix, &sends.delay[..n]);
        }
        if !self.reverb_rest.resting(reverb) {
            self.reverb(mix, &sends.reverb[..n]);
        }
        self.limit(mix);
    }

    fn chorus(&mut self, mix: &mut [Frame], input: &[Frame]) {
        self.chorus_rest.hear(is_loud(input), input.len());
        let BusParams { phase_inc, depth, .. } = self.params;
        let len = self.chorus_buf.len();
        for (out, &x) in mix.iter_mut().zip(input) {
            self.chorus_buf[self.chorus_idx] = x;
            let phase = self.chorus_phase + phase_inc;
            self.chorus_phase = if phase >= 1.0 { phase - 1.0 } else { phase };
            // The two sides are half a turn apart, so one is the other upside down
            let lfo = sin_turns(self.chorus_phase as f64) as f32;
            for (ch, lfo) in [lfo, -lfo].into_iter().enumerate() {
                let d = (lfo * 0.5 + 0.5) * depth + 160.0;
                let whole = d as usize;
                let i0 = wrap_once(self.chorus_idx + len - whole, len);
                let i1 = if i0 == 0 { len - 1 } else { i0 - 1 };
                let frac = d - whole as f32;
                let wet = self.chorus_buf[i0][ch] * (1.0 - frac) + self.chorus_buf[i1][ch] * frac;
                out[ch] += wet * 0.65;
            }
            self.chorus_idx = wrap_once(self.chorus_idx + 1, len);
        }
    }

    fn delay(&mut self, mix: &mut [Frame], input: &[Frame]) {
        let BusParams { d_samples, fb, .. } = self.params;
        let len = self.delay_buf.len();
        let mut echo = [[0.0f32; 2]; BLOCK];
        let echo = &mut echo[..input.len()];
        read_loop(&self.delay_buf, wrap_once(self.delay_idx + len - d_samples, len), echo);
        for ((out, e), x) in mix.iter_mut().zip(echo.iter_mut()).zip(input) {
            let [l, r] = *e;
            out[0] += l * 0.65;
            out[1] += r * 0.65;
            // Cross-feed for ping-pong stereo bounce (denormal-safe)
            *e = [(x[0] + r * fb).clamp(-2.0, 2.0), (x[1] + l * fb).clamp(-2.0, 2.0)].map(flush_denormal);
        }
        write_loop(&mut self.delay_buf, self.delay_idx, echo);
        self.delay_idx = wrap_once(self.delay_idx + echo.len(), len);
        self.delay_rest.hear(is_loud(echo), echo.len());
    }

    fn reverb(&mut self, mix: &mut [Frame], input: &[Frame]) {
        let BusParams { rvb_fb, rvb_damp, .. } = self.params;
        let n = input.len();
        let mut lines = [[0.0f32; BLOCK]; 8];
        for (comb, line) in self.combs.iter().zip(&mut lines) {
            comb.peek(&mut line[..n]);
        }
        // All eight combs side by side, which fits two of the ARM cores' vectors
        let (mut left, mut right) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
        let mut lp = self.comb_lp;
        for i in 0..n {
            let x = (input[i][0] + input[i][1]) * 0.25;
            let out: [f32; 8] = std::array::from_fn(|c| lines[c][i]);
            for c in 0..8 {
                lp[c] = flush_denormal(out[c] * (1.0 - rvb_damp) + lp[c] * rvb_damp);
            }
            let back: [f32; 8] = std::array::from_fn(|c| flush_denormal(x + lp[c] * rvb_fb));
            for c in 0..8 {
                lines[c][i] = back[c];
            }
            left[i] = out[0] + out[1] + out[2] + out[3];
            right[i] = out[4] + out[5] + out[6] + out[7];
        }
        self.comb_lp = lp;
        for (comb, line) in self.combs.iter_mut().zip(&lines) {
            comb.push(&line[..n]);
        }
        let heard = lines.iter().flat_map(|line| &line[..n]).fold(false, |loud, x| loud | (x.abs() > QUIET));
        let [a, b, c, d] = &mut self.allpasses;
        a.allpass(&mut left[..n]);
        b.allpass(&mut left[..n]);
        c.allpass(&mut right[..n]);
        d.allpass(&mut right[..n]);
        for (out, (l, r)) in mix.iter_mut().zip(left.iter().zip(&right)) {
            out[0] += l * 0.45;
            out[1] += r * 0.45;
        }
        self.reverb_rest.hear(heard, n);
    }

    /// Master volume + soft limiter.
    fn limit(&mut self, mix: &mut [Frame]) {
        let master = self.params.master;
        let mut gain = self.lim_gain;
        for [l, r] in mix.iter_mut() {
            (*l, *r) = (*l * master, *r * master);
            let peak = l.abs().max(r.abs());
            let target = if peak > 0.92 { 0.92 / peak } else { 1.0 };
            // Quick to turn down, slow to come back
            gain += (target - gain) * if target < gain { 0.25 } else { 0.0015 };
            (*l, *r) = (*l * gain, *r * gain);
        }
        self.lim_gain = gain;
        for x in mix.as_flattened_mut() {
            *x = tanh(*x);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(bus: &mut FxBus, hits: bool, blocks: usize) -> f32 {
        let mut sends = Sends::default();
        let mut peak = 0.0f32;
        for b in 0..blocks {
            sends.clear();
            if hits && b == 0 {
                sends.used = [true; 3];
                for s in [&mut sends.chorus, &mut sends.delay, &mut sends.reverb] {
                    s[3] = [0.5, -0.25];
                    s[4] = [0.5, 0.5];
                }
            }
            let mut mix = [[0.0; 2]; BLOCK];
            bus.render(&mut mix, &sends, 120.0, &MixerSettings::default());
            peak = mix.iter().flatten().fold(peak, |m, x| m.max(x.abs()));
        }
        peak
    }

    /// An effect that rested too soon would cut its own tail off; one that never did would cost the same
    /// in silence as in a song.
    #[test]
    fn effects_rest_only_once_their_tails_are_over() {
        let mut bus = FxBus::new(44100);
        assert!(bus.chorus_rest.resting(false) && bus.delay_rest.resting(false) && bus.reverb_rest.resting(false));
        assert!(run(&mut bus, true, 44100 / BLOCK) > 0.05);
        assert!(!bus.delay_rest.resting(false) && !bus.reverb_rest.resting(false));
        let mut blocks = 0;
        while !(bus.chorus_rest.resting(false) && bus.delay_rest.resting(false) && bus.reverb_rest.resting(false)) {
            run(&mut bus, false, 1);
            blocks += 1;
            assert!(blocks < 120 * 44100 / BLOCK, "two minutes on, something is still going");
        }
        let left = bus.combs.iter().chain(&bus.allpasses).flat_map(|r| &r.buf).chain(bus.delay_buf.iter().flatten());
        let loudest = left.fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(loudest < 1e-7, "{loudest:e} was still in there");
        assert_eq!(run(&mut bus, false, 10), 0.0);
        // And they come back
        assert!(run(&mut bus, true, 44100 / BLOCK) > 0.05);
    }

    #[test]
    fn the_block_size_makes_no_difference() {
        let input = |i: usize| ((i as f32 * 0.37).sin() * 0.4, (i as f32 * 0.11).sin() * 0.4);
        let play = |sizes: &[usize]| {
            let mut bus = FxBus::new(44100);
            let mut out = Vec::new();
            for &n in sizes.iter().cycle() {
                let mut sends = Sends { used: [true; 3], ..Default::default() };
                let mut mix = [[0.0; 2]; BLOCK];
                for (i, frame) in mix[..n].iter_mut().enumerate() {
                    let (l, r) = input(out.len() + i);
                    *frame = [l, r];
                    (sends.chorus[i], sends.delay[i], sends.reverb[i]) = ([l, r], [r, l], [l, l]);
                }
                bus.render(&mut mix[..n], &sends, 174.0, &MixerSettings::default());
                out.extend_from_slice(&mix[..n]);
                if out.len() >= 50_000 {
                    out.truncate(50_000);
                    return out;
                }
            }
            unreachable!()
        };
        assert!(play(&[64]) == play(&[1, 64, 17, 40]));
    }
}
