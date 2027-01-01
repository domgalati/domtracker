//! Gathers what the developer overlay on PERFORM shows, and logs each spike with what was playing.

use std::time::{Duration, Instant};

use domtracker_core::model::TRACK_COUNT;
use domtracker_core::sequencer::TrackPlayhead;
use domtracker_dsp::engine::AudioEngine;
use domtracker_ui::dev::DevStats;

use crate::alsa;
use crate::load::{LoadMeter, LoadTotals, PeakHold};

/// Runs while the overlay is open.
pub struct DevMonitor {
    opened: LoadTotals,
    opened_dropouts: u64,
    stats: DevStats,
    peak: PeakHold,
    gap: PeakHold,
    lock: PeakHold,
    frame: PeakHold,
    last_profile: Instant,
    last_log: Instant,
    /// Late buffers and dropouts when a spike was last logged, and the worst load since.
    logged: (u64, u64),
    worst: f32,
}

impl DevMonitor {
    pub fn new(meter: &LoadMeter) -> Self {
        let now = Instant::now();
        // What happened before now isn't what's being looked at
        meter.take_waits();
        Self {
            opened: meter.totals(),
            opened_dropouts: alsa::dropouts().unwrap_or(0),
            stats: DevStats::default(),
            peak: PeakHold::new(),
            gap: PeakHold::new(),
            lock: PeakHold::new(),
            frame: PeakHold::new(),
            last_profile: now,
            last_log: now,
            logged: (0, 0),
            worst: 0.0,
        }
    }

    /// Takes each track's cost from the engine, a few times a second. Needs the engine locked.
    pub fn read_engine(&mut self, engine: &mut AudioEngine) {
        if self.last_profile.elapsed() < Duration::from_millis(250) {
            return;
        }
        self.last_profile = Instant::now();
        for (shown, now) in self.stats.tracks.iter_mut().flatten().zip(engine.take_track_loads().into_iter().flatten()) {
            *shown += (now - *shown) * 0.4;
        }
        (self.stats.cpu_mhz, self.stats.temp_c) = (None, None);
    }

    /// `recent` is the smoothed load and the highest since the last frame.
    pub fn update(&mut self, meter: &LoadMeter, recent: (f32, f32), frame_ms: f32, heads: &[TrackPlayhead; TRACK_COUNT]) -> DevStats {
        let s = &mut self.stats;
        let now = meter.totals().since(&self.opened);
        let (gap_ms, lock_ms) = meter.take_waits();
        s.history = meter.history();
        s.avg = recent.0;
        s.peak = self.peak.update(recent.1);
        s.max = s.max.max(recent.1);
        s.late = now.overruns;
        s.dropouts = alsa::dropouts().map(|n| n - self.opened_dropouts);
        s.buffer_ms = now.frames as f32 * 1000.0 / crate::SAMPLE_RATE as f32;
        s.gap_ms = self.gap.update(gap_ms);
        s.lock_ms = self.lock.update(lock_ms);
        s.frame_ms = self.frame.update(frame_ms);
        if s.cpu_mhz.is_none() {
            s.cpu_mhz = read_number("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq").map(|khz| khz / 1000);
            s.temp_c = read_number("/sys/class/thermal/thermal_zone0/temp").map(|milli| milli / 1000);
        }

        self.worst = self.worst.max(recent.1);
        let counts = (s.late, s.dropouts.unwrap_or(0));
        if counts != self.logged && self.last_log.elapsed() >= Duration::from_secs(1) {
            eprintln!(
                "[spike] {} late, {} dropouts, worst {:.0}%, avg {:.0}%, tracks {}, shared {:.0}%, gap {:.0} ms, lock {:.1} ms, {} MHz, {} C | {}",
                counts.0 - self.logged.0,
                counts.1 - self.logged.1,
                self.worst * 100.0,
                s.avg * 100.0,
                s.tracks.map(|[synth, fx]| format!("{:.0}+{:.0}", synth * 100.0, fx * 100.0)).join(" "),
                s.shared() * 100.0,
                s.gap_ms,
                s.lock_ms,
                s.cpu_mhz.unwrap_or(0),
                s.temp_c.unwrap_or(0),
                moves(heads),
            );
            self.logged = counts;
            self.last_log = Instant::now();
            self.worst = 0.0;
        }
        s.clone()
    }
}

fn read_number(path: &str) -> Option<u32> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// Every move playing, by track, such as "T1 LOOP 3, GATE 1/16".
fn moves(heads: &[TrackPlayhead; TRACK_COUNT]) -> String {
    let of = |h: &TrackPlayhead| -> Vec<String> {
        let fx = h.fx.iter().flatten().map(|f| format!("{} {}", f.info().name, f.amount()));
        h.bend.iter().map(|b| b.name()).chain(fx).collect()
    };
    let tracks: Vec<String> = heads
        .iter()
        .enumerate()
        .map(|(i, h)| (i + 1, of(h)))
        .filter(|(_, on)| !on.is_empty())
        .map(|(i, on)| format!("T{i} {}", on.join(", ")))
        .collect();
    if tracks.is_empty() { "no moves".into() } else { tracks.join("; ") }
}
