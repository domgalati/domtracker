//! Finds drum hits in a sample, ported from the slicer in domgalati/roller.
//!
//! Works from per-hop energy sums rather than filtered copies of the audio, so a long sample costs
//! next to no extra memory on a handheld.

use crate::model::SampleBuffer;

/// Slices closer than this are merged.
const MIN_FRAMES: u32 = 16;

/// Bass, everything, and treble, so a loud snare tail can't hide the next kick, nor a kick a hat.
const BANDS: usize = 3;
const LOW: usize = 0;
const FULL: usize = 1;

fn lerp(t: f32, a: f32, b: f32) -> f32 {
    a + t * (b - a)
}

fn mono(s: &SampleBuffer, i: usize) -> f32 {
    (s.data[i * 2] + s.data[i * 2 + 1]) * 0.5
}

/// Splits the signal into bands one frame at a time.
struct Splitter {
    a: f32,
    lp: f32,
    x1: f32,
    x2: f32,
}

impl Splitter {
    fn new(rate: f32) -> Self {
        // One-pole lowpass at about 150 Hz; the top band is the second difference
        Self { a: (-std::f32::consts::TAU * 150.0 / rate).exp(), lp: 0.0, x1: 0.0, x2: 0.0 }
    }

    fn next(&mut self, x: f32) -> [f32; BANDS] {
        self.lp = (1.0 - self.a) * x + self.a * self.lp;
        let high = x - 2.0 * self.x1 + self.x2;
        (self.x2, self.x1) = (self.x1, x);
        [self.lp, x, high]
    }
}

/// Finds the frame where a hit really starts, given the hop it was noticed in.
fn refine(s: &SampleBuffer, band: usize, coarse: usize, hop: usize, lookback: usize) -> usize {
    const BLOCK: usize = 16;
    let len = s.frames();
    let a = coarse.saturating_sub(2 * hop).min(len - 1);
    let b = (coarse + 3 * hop).min(len);
    let blocks = b.saturating_sub(a) / BLOCK;
    if blocks < 3 {
        return coarse;
    }
    // Start early enough for the lowpass to have settled
    let warm = a.saturating_sub(s.sample_rate as usize / 100);
    let mut split = Splitter::new(s.sample_rate as f32);
    let mut env = vec![0.0f32; blocks];
    for i in warm..a + blocks * BLOCK {
        let v = split.next(mono(s, i))[band];
        if i >= a {
            env[(i - a) / BLOCK] += v * v;
        }
    }
    env.iter_mut().for_each(|e| *e = (*e / BLOCK as f32).sqrt());

    // The hit's peak, the quietest point before it, then the first block that clearly rises
    let first_best = |r: std::ops::Range<usize>, better: fn(f32, f32) -> bool| {
        r.reduce(|m, j| if better(env[j], env[m]) { j } else { m }).unwrap_or(0)
    };
    let peak = first_best(0..blocks, |x, m| x > m);
    let floor = first_best(0..peak + 1, |x, m| x < m);
    let trigger = env[floor] + 0.15 * (env[peak] - env[floor]);
    let start = (floor..=peak).find(|&j| env[j] > trigger).unwrap_or(peak);

    // Back up a little and settle on the quietest frame just before the attack
    let guess = a + start * BLOCK;
    let from = guess.saturating_sub(2 * BLOCK + lookback);
    let to = (guess + BLOCK / 2).min(len - 1);
    let mut best = (guess, f32::MAX);
    for i in (from..=to).rev() {
        let v = mono(s, i).abs();
        if v < best.1 {
            best = (i, v);
        }
    }
    best.0
}

/// Start frames of the hits in a sample. Higher `sensitivity` (0 to 1) finds quieter ones.
fn detect(s: &SampleBuffer, sensitivity: f32) -> Vec<usize> {
    let len = s.frames();
    let rate = s.sample_rate.max(1) as f32;
    let sens = sensitivity.clamp(0.0, 1.0);
    let peak = (0..len).map(|i| mono(s, i).abs()).fold(0.0f32, f32::max);
    if len < 256 || peak <= 0.0 {
        return vec![0];
    }

    // The first audible frame is slice 0: detection can't see a hit at the very start
    let first = (0..len)
        .find(|&i| mono(s, i).abs() >= peak * 0.02)
        .unwrap_or(0)
        .saturating_sub((0.001 * rate) as usize);

    let hop = ((rate * 0.0029).round() as usize).max(32);
    let win = hop * 4;
    let count = if len > win { (len - win) / hop + 1 } else { 0 };
    if count < 8 {
        return vec![first];
    }

    // Energy per hop, then in dB over windows of four hops
    let mut sums = vec![[0.0f64; BANDS]; count + 3];
    let mut split = Splitter::new(rate);
    for i in 0..(count + 3) * hop {
        for (sum, v) in sums[i / hop].iter_mut().zip(split.next(mono(s, i))) {
            *sum += v as f64 * v as f64;
        }
    }
    let level: Vec<[f32; BANDS]> = sums
        .windows(4)
        .map(|w| {
            std::array::from_fn(|b| {
                let e: f64 = w.iter().map(|h| h[b]).sum();
                (10.0 * (e / win as f64 + 1.0e-14).log10()) as f32
            })
        })
        .collect();
    let loudest: [f32; BANDS] =
        std::array::from_fn(|b| level.iter().map(|l| l[b]).fold(-200.0, f32::max));

    // Onset strength: the biggest jump in any band from the window just before. Bands that are
    // nearly silent don't count, as their jumps are only noise.
    let range = lerp(sens, 30.0, 48.0);
    let onset: Vec<(f32, usize)> = (0..count)
        .map(|k| {
            let mut best = (0.0f32, FULL);
            for b in 0..BANDS {
                if k >= 4 && level[k][b] > loudest[b] - range {
                    let rise = level[k][b] - level[k - 4][b];
                    if rise > best.0 {
                        best = (rise, b);
                    }
                }
            }
            best
        })
        .collect();

    let threshold = lerp(sens, 12.0, 1.5);
    let floor = loudest[FULL] - lerp(sens, 30.0, 50.0);
    let min_gap = (rate * lerp(sens, 0.090, 0.030)) as usize;
    let mut found = vec![first];
    for k in 4..count {
        let (v, band) = onset[k];
        let is_peak = onset[k - 3..(k + 4).min(count)].iter().all(|o| o.0 <= v);
        if v < threshold || level[k][FULL] < floor || !is_peak {
            continue;
        }
        // The lowpass lags a little, so look further back there: early beats clipping the attack
        let lookback = if band == LOW { (rate * 0.0015) as usize } else { 0 };
        let pos = refine(s, band, k * hop, hop, lookback);
        if pos >= found[found.len() - 1] + min_gap {
            found.push(pos);
        }
    }
    found
}

/// Moves `pos` to a zero crossing within 1.5 ms, preferring earlier ones so an attack is never cut.
pub fn snap_to_zero(s: &SampleBuffer, pos: usize) -> usize {
    let len = s.frames();
    if len < 2 || pos == 0 {
        return pos.min(len.saturating_sub(1));
    }
    let radius = (s.sample_rate as f32 * 0.0015) as usize;
    let crossing = |i: usize| {
        if i < 1 || i >= len {
            return None;
        }
        let (a, b) = (mono(s, i - 1), mono(s, i));
        let crosses = (a <= 0.0 && b > 0.0) || (a >= 0.0 && b < 0.0);
        crosses.then_some(if a.abs() < b.abs() { i - 1 } else { i })
    };
    (0..=radius.min(pos))
        .find_map(|d| crossing(pos - d))
        .or_else(|| (1..=radius / 4).find_map(|d| crossing(pos + d)))
        .unwrap_or(pos)
}

/// Slice starts on every hit, in order and ready for `Instrument::set_slice_starts`.
pub fn slice_hits(s: &SampleBuffer, sensitivity: f32) -> Vec<u32> {
    let mut starts: Vec<u32> =
        detect(s, sensitivity).into_iter().map(|p| snap_to_zero(s, p) as u32).collect();
    starts.sort_unstable();
    starts.dedup_by(|b, a| *b < *a + MIN_FRAMES);
    starts
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 44100.0;

    /// Two bars at 170 BPM of kicks, snares, ghost notes and hats, and where each one starts.
    fn synthetic_break() -> (SampleBuffer, Vec<usize>) {
        let sixteenth = 60.0 / 170.0 / 4.0;
        let len = (RATE * sixteenth * 32.0) as usize;
        let mut out = vec![0.0f32; len];
        let mut hits = Vec::new();
        let mut seed = 42u32;
        let mut noise = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32 * 2.0 - 1.0
        };
        for (step, c) in "K.h.S.hgK.Kh.gS.K.h.S.hgKKh.S.h.".chars().enumerate() {
            let (amp, decay) = match c {
                'K' => (0.9, 0.12),
                'S' => (0.8, 0.10),
                'g' => (0.18, 0.03),
                'h' => (0.25, 0.03),
                _ => continue,
            };
            let start = (step as f32 * sixteenth * RATE) as usize;
            hits.push(start);
            let mut prev = 0.0;
            for i in 0..((RATE * 0.2) as usize).min(len - start) {
                let t = i as f32 / RATE;
                let n = noise();
                let v = match c {
                    'K' => {
                        let hz = 60.0 + 90.0 * (-t * 30.0).exp();
                        (std::f32::consts::TAU * hz * t).sin() + if t < 0.002 { 0.5 * n } else { 0.0 }
                    }
                    'h' => 1.5 * (n - prev),
                    _ => n,
                };
                prev = n;
                out[start + i] += v * amp * (-t / decay).exp();
            }
        }
        let peak = out.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        out.iter_mut().for_each(|v| *v *= 0.8 / peak);
        (SampleBuffer::from_mono("BREAK", RATE as u32, &out), hits)
    }

    #[test]
    fn finds_every_hit_and_nothing_else() {
        let (s, hits) = synthetic_break();
        let found = slice_hits(&s, 0.5);
        assert_eq!(found.len(), hits.len(), "{found:?}\n{hits:?}");
        for (f, h) in found.iter().zip(&hits) {
            // On the hit or up to 4 ms before, never after its attack
            let off = *f as i64 - *h as i64;
            assert!((-176..=16).contains(&off), "slice at {f} for a hit at {h}");
        }
    }

    #[test]
    fn sensitivity_goes_from_few_to_many() {
        let (s, _) = synthetic_break();
        let n = |sens| slice_hits(&s, sens).len();
        assert!(n(0.0) < n(0.5) && n(0.5) <= n(1.0));
    }

    #[test]
    fn odd_samples_are_safe() {
        for frames in [0, 1, 2, 255, 256, 700, 3000] {
            for fill in [0.0, 0.5] {
                let s = SampleBuffer::from_mono("X", 44100, &vec![fill; frames]);
                for sens in [0.0, 1.0] {
                    let starts = slice_hits(&s, sens);
                    assert!(!starts.is_empty() && starts.iter().all(|&p| (p as usize) < frames.max(1)));
                }
            }
        }
    }
}
