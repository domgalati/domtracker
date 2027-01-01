//! Audio load: how much of each audio buffer's time the callback spends making it.
//!
//! The audio callback is the only writer. It times itself, lock wait included, and stores the
//! result in atomics that the UI thread reads without blocking it.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::OnceLock;
use std::time::Instant;

/// How many buffers' loads are kept, about 8 seconds of them.
const HISTORY: usize = 344;

/// A buffer that takes more than this share of its time counts as close to a dropout.
pub const HIGH_LOAD: f32 = 0.8;

pub struct LoadMeter {
    /// Smoothed load, as f32 bits.
    avg: AtomicU32,
    /// Highest load since the UI last took it, as f32 bits.
    window_peak: AtomicU32,
    callbacks: AtomicU64,
    busy_ns: AtomicU64,
    budget_ns: AtomicU64,
    /// Highest load ever, as f32 bits.
    max: AtomicU32,
    high: AtomicU64,
    overruns: AtomicU64,
    frames: AtomicU32,
    /// The latest loads, as f32 bits. Buffer n is at n % HISTORY.
    history: [AtomicU32; HISTORY],
    /// Longest wait between two buffers, and for the song's lock, since the UI last took them.
    gap_ns: AtomicU64,
    lock_ns: AtomicU64,
    /// When the last buffer was asked for, in ns after `epoch`.
    last_start: AtomicU64,
    epoch: OnceLock<Instant>,
}

impl LoadMeter {
    pub const fn new() -> Self {
        Self {
            avg: AtomicU32::new(0),
            window_peak: AtomicU32::new(0),
            callbacks: AtomicU64::new(0),
            busy_ns: AtomicU64::new(0),
            budget_ns: AtomicU64::new(0),
            max: AtomicU32::new(0),
            high: AtomicU64::new(0),
            overruns: AtomicU64::new(0),
            frames: AtomicU32::new(0),
            history: [const { AtomicU32::new(0) }; HISTORY],
            gap_ns: AtomicU64::new(0),
            lock_ns: AtomicU64::new(0),
            last_start: AtomicU64::new(0),
            epoch: OnceLock::new(),
        }
    }

    /// Called by the audio callback once its buffer is done. Only one thread may call it. `locked` is
    /// when it got hold of the song.
    pub fn record(&self, started: Instant, locked: Instant, frames: usize, sample_rate: u32) {
        let busy = started.elapsed().as_nanos() as u64;
        let budget = frames as u64 * 1_000_000_000 / sample_rate.max(1) as u64;
        if budget == 0 {
            return;
        }
        let load = busy as f32 / budget as f32;

        let avg = f32::from_bits(self.avg.load(Relaxed));
        let avg = if self.callbacks.load(Relaxed) == 0 { load } else { avg + (load - avg) * 0.05 };
        self.avg.store(avg.to_bits(), Relaxed);
        if load > f32::from_bits(self.window_peak.load(Relaxed)) {
            self.window_peak.store(load.to_bits(), Relaxed);
        }
        if load > f32::from_bits(self.max.load(Relaxed)) {
            self.max.store(load.to_bits(), Relaxed);
        }
        if load >= HIGH_LOAD {
            self.high.fetch_add(1, Relaxed);
        }
        if load >= 1.0 {
            self.overruns.fetch_add(1, Relaxed);
        }
        let n = self.callbacks.load(Relaxed);
        self.history[n as usize % HISTORY].store(load.to_bits(), Relaxed);
        let start = started.saturating_duration_since(*self.epoch.get_or_init(|| started)).as_nanos() as u64;
        let last = self.last_start.swap(start, Relaxed);
        if n > 0 {
            self.gap_ns.fetch_max(start.saturating_sub(last), Relaxed);
        }
        self.lock_ns.fetch_max(locked.saturating_duration_since(started).as_nanos() as u64, Relaxed);
        self.busy_ns.fetch_add(busy, Relaxed);
        self.budget_ns.fetch_add(budget, Relaxed);
        self.frames.store(frames as u32, Relaxed);
        self.callbacks.fetch_add(1, Relaxed);
    }

    /// The smoothed load, and the highest since the last call. None before audio has started.
    pub fn take_recent(&self) -> Option<(f32, f32)> {
        if self.callbacks.load(Relaxed) == 0 {
            return None;
        }
        let peak = f32::from_bits(self.window_peak.swap(0, Relaxed));
        Some((f32::from_bits(self.avg.load(Relaxed)), peak))
    }

    /// The loads of the latest buffers, oldest first.
    pub fn history(&self) -> Vec<f32> {
        let n = self.callbacks.load(Relaxed);
        let first = n.saturating_sub(HISTORY as u64);
        (first..n).map(|i| f32::from_bits(self.history[i as usize % HISTORY].load(Relaxed))).collect()
    }

    /// The longest waits since the last call, in ms: between buffers, and for the song's lock.
    pub fn take_waits(&self) -> (f32, f32) {
        let ms = |ns: &AtomicU64| ns.swap(0, Relaxed) as f32 / 1e6;
        (ms(&self.gap_ns), ms(&self.lock_ns))
    }

    pub fn totals(&self) -> LoadTotals {
        let budget = self.budget_ns.load(Relaxed);
        LoadTotals {
            callbacks: self.callbacks.load(Relaxed),
            frames: self.frames.load(Relaxed),
            seconds: budget as f64 / 1e9,
            mean: if budget == 0 { 0.0 } else { self.busy_ns.load(Relaxed) as f64 / budget as f64 },
            max: f32::from_bits(self.max.load(Relaxed)),
            high: self.high.load(Relaxed),
            overruns: self.overruns.load(Relaxed),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoadTotals {
    pub callbacks: u64,
    /// Frames in the latest buffer.
    pub frames: u32,
    /// Seconds of audio made.
    pub seconds: f64,
    pub mean: f64,
    pub max: f32,
    pub high: u64,
    pub overruns: u64,
}

impl LoadTotals {
    /// What's changed since `earlier`, for a summary of one stretch of time. `max` stays the
    /// highest ever, since the meter keeps no history.
    pub fn since(&self, earlier: &LoadTotals) -> LoadTotals {
        let secs = self.seconds - earlier.seconds;
        let mean = if secs > 0.0 {
            (self.mean * self.seconds - earlier.mean * earlier.seconds) / secs
        } else {
            0.0
        };
        LoadTotals {
            callbacks: self.callbacks - earlier.callbacks,
            frames: self.frames,
            seconds: secs,
            mean,
            max: self.max,
            high: self.high - earlier.high,
            overruns: self.overruns - earlier.overruns,
        }
    }

    pub fn summary(&self) -> String {
        format!(
            "mean {:.1}%, max {:.1}%, {} of {} buffers over {:.0}%, {} overruns, {:.1}s of audio in {}-frame buffers",
            self.mean * 100.0,
            self.max * 100.0,
            self.high,
            self.callbacks,
            HIGH_LOAD * 100.0,
            self.overruns,
            self.seconds,
            self.frames,
        )
    }
}

/// Holds the peak on screen for a while, so a short spike can be read.
pub struct PeakHold {
    value: f32,
    since: Instant,
}

impl PeakHold {
    const HOLD_SECS: f32 = 2.0;

    pub fn new() -> Self {
        Self { value: 0.0, since: Instant::now() }
    }

    pub fn update(&mut self, peak: f32) -> f32 {
        if peak >= self.value || self.since.elapsed().as_secs_f32() > Self::HOLD_SECS {
            self.value = peak;
            self.since = Instant::now();
        }
        self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn counts_loads_and_overruns() {
        let m = LoadMeter::new();
        assert_eq!(m.take_recent(), None);
        // 441 frames at 44.1 kHz leave 10 ms; sleeping 12 ms is an overrun
        let t = Instant::now() - Duration::from_millis(12);
        m.record(t, t + Duration::from_millis(3), 441, 44100);
        let (avg, peak) = m.take_recent().unwrap();
        assert!(avg >= 1.2 && peak >= 1.2, "{avg} {peak}");
        assert_eq!(m.take_recent().unwrap().1, 0.0, "the peak resets once taken");
        let tot = m.totals();
        assert_eq!((tot.callbacks, tot.high, tot.overruns, tot.frames), (1, 1, 1, 441));
        assert!((tot.seconds - 0.01).abs() < 1e-9);
        assert_eq!(m.take_waits(), (0.0, 3.0));
        // The next is asked for 25 ms later
        let t = t + Duration::from_millis(25);
        m.record(t, t, 441, 44100);
        assert_eq!(m.take_waits(), (25.0, 0.0));
        assert_eq!(m.history().len(), 2);
        (0..400).for_each(|_| m.record(Instant::now(), Instant::now(), 441, 44100));
        let history = m.history();
        assert!(history.len() == HISTORY && history.iter().all(|&l| l < 1.0), "the oldest make way");
    }

    #[test]
    fn since_gives_the_stretch_between() {
        let a = LoadTotals { callbacks: 10, frames: 1024, seconds: 10.0, mean: 0.2, max: 0.5, high: 1, overruns: 0 };
        let b = LoadTotals { callbacks: 30, frames: 1024, seconds: 30.0, mean: 0.3, max: 0.9, high: 4, overruns: 2 };
        let d = b.since(&a);
        assert_eq!((d.callbacks, d.high, d.overruns), (20, 3, 2));
        assert!((d.seconds - 20.0).abs() < 1e-9);
        assert!((d.mean - 0.35).abs() < 1e-9);
    }

    #[test]
    fn peak_holds_then_follows() {
        let mut h = PeakHold::new();
        assert_eq!(h.update(0.5), 0.5);
        assert_eq!(h.update(0.2), 0.5);
        h.since -= Duration::from_secs(3);
        assert_eq!(h.update(0.2), 0.2);
    }
}
