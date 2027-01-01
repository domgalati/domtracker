//! A hidden overlay on PERFORM for finding out what makes the audio drop out. Shift + Alt + Play shows
//! it, in place of each track's steps. It's left out of the manual on purpose.

use domtracker_core::model::TRACK_COUNT;
use domtracker_core::sequencer::TrackPlayhead;

use crate::framebuffer::{Color, Framebuffer, Theme};
use crate::state::UiState;

/// What the overlay shows. Loads are shares of the time a buffer lasts, so 1.0 is the limit.
#[derive(Debug, Clone, Default)]
pub struct DevStats {
    /// The load of each of the latest buffers, oldest first.
    pub history: Vec<f32>,
    pub avg: f32,
    /// The highest of the last few seconds.
    pub peak: f32,
    /// The highest since the overlay was opened, as are the counts.
    pub max: f32,
    /// Buffers that took longer to make than they last.
    pub late: u64,
    /// Times the sound really ran out, if the audio system says.
    pub dropouts: Option<u64>,
    /// How long a buffer lasts, in ms.
    pub buffer_ms: f32,
    /// The longest recent wait from one buffer being asked for to the next.
    pub gap_ms: f32,
    /// The longest recent wait for the rest of the app to let go of the song.
    pub lock_ms: f32,
    /// The longest recent time between two pictures on the screen.
    pub frame_ms: f32,
    pub cpu_mhz: Option<u32>,
    pub temp_c: Option<u32>,
    /// Each track's synth, then its effects.
    pub tracks: [[f32; 2]; TRACK_COUNT],
}

impl DevStats {
    /// What's left of the load once every track is taken out: the mix, chorus, delay and reverb.
    pub fn shared(&self) -> f32 {
        (self.avg - self.tracks.iter().flatten().sum::<f32>()).max(0.0)
    }
}

fn percent(load: f32) -> u32 {
    (load * 100.0).round().clamp(0.0, 999.0) as u32
}

fn load_colour(load: f32, t: &Theme) -> Color {
    match load {
        l if l >= 1.0 => t.red,
        l if l >= 0.8 => t.orange,
        _ => t.green,
    }
}

impl UiState {
    pub(crate) fn render_dev(&self, fb: &mut Framebuffer, heads: &[TrackPlayhead; TRACK_COUNT], t: &Theme) {
        const TOP: usize = 23;
        const BOTTOM: usize = 145;
        /// The numbers, 14 letters across, with the graph below them.
        const X: usize = 81;
        const W: usize = 86;
        fb.fill_rect(34, TOP, 135, BOTTOM - TOP, t.bg);
        let Some(s) = &self.sys_stats.dev else { return };

        // In line with each track: its share of a buffer, with the synth in cyan and effects in orange
        for (tr, &[synth, fx]) in s.tracks.iter().enumerate() {
            const FULL: f32 = 0.25;
            const BAR: usize = 20;
            let y = 27 + tr * 15;
            let px = |load: f32| ((load / FULL * BAR as f32).round() as usize).min(BAR);
            let (synth_end, end) = (px(synth), px(synth + fx));
            fb.draw_str_px(36, y, &format!("{:2}%", percent(synth + fx).min(99)), t.fg, None);
            fb.fill_rect(56, y + 1, BAR, 5, t.panel);
            fb.fill_rect(56, y + 1, synth_end, 5, t.cyan);
            fb.fill_rect(56 + synth_end, y + 1, end - synth_end, 5, t.orange);
        }

        let now = s.history.last().copied().unwrap_or(0.0);
        let bad = |n: u64| if n > 0 { t.red } else { t.green };
        let ms = |v: f32| format!("{v:.1}MS");
        let limit = |v: f32| load_colour(v / s.buffer_ms.max(0.1), t);
        let live = heads.iter().filter(|h| h.bend.is_some() || h.fx.iter().any(Option::is_some)).count();
        let moves: usize = heads.iter().map(|h| h.bend.is_some() as usize + h.fx.iter().flatten().count()).sum();
        let clock = s.cpu_mhz.map_or("--".into(), |mhz| format!("{mhz}MHZ"));
        let temp = s.temp_c.map_or("--".into(), |c| format!("{c}C"));
        let lines = [
            (format!("NOW{:3}%", percent(now)), format!("AV{:3}%", percent(s.avg)), load_colour(now, t)),
            (format!("PK {:3}%", percent(s.peak)), format!("MX{:3}%", percent(s.max)), load_colour(s.peak, t)),
            ("LATE".into(), s.late.to_string(), bad(s.late)),
            ("DROPOUTS".into(), s.dropouts.map_or("--".into(), |n| n.to_string()), bad(s.dropouts.unwrap_or(0))),
            ("BUFFER".into(), ms(s.buffer_ms), t.fg),
            ("MAKE".into(), ms(s.peak * s.buffer_ms), limit(s.peak * s.buffer_ms)),
            ("GAP".into(), ms(s.gap_ms), t.fg),
            ("LOCK".into(), ms(s.lock_ms), limit(s.lock_ms * 4.0)),
            ("SCREEN".into(), ms(s.frame_ms), t.fg),
            ("SHARED".into(), format!("{}%", percent(s.shared())), t.fg),
            ("LIVE".into(), format!("{live}TR {moves}FX"), t.fg),
            (clock, temp, t.fg),
        ];
        for (i, (left, right, col)) in lines.iter().enumerate() {
            let y = TOP + 1 + i * 8;
            fb.draw_str_px(X, y, left, if i < 2 { *col } else { t.dim }, None);
            fb.draw_str_px(X + W - 1 - right.len() * 6, y, right, *col, None);
        }

        // The worst load in each column, up to 150%, with a line at the limit
        const H: usize = 22;
        let y_of = |load: f32| BOTTOM - ((load / 1.5).min(1.0) * H as f32).round() as usize;
        fb.fill_rect(X, BOTTOM - H, W, H, t.panel);
        let per = s.history.len().div_ceil(W).max(1);
        for (x, col) in s.history.chunks(per).enumerate() {
            let worst = col.iter().fold(0.0f32, |m, &l| m.max(l));
            let y = y_of(worst);
            fb.fill_rect(X + x, y, 1, BOTTOM - y, load_colour(worst, t));
        }
        fb.fill_rect(X, y_of(1.0), W, 1, t.border_hi);
    }
}
