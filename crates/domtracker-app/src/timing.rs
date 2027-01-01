//! Keeps pads on time: how far what you hear lags behind the sequencer, and when to draw so the
//! buttons go unchecked for as short a time as possible.

use std::time::{Duration, Instant};

/// How long sound takes to come out after leaving the app, unless `DOMTRACKER_AUDIO_DELAY` says
/// otherwise. The TrimUI Brick's sound hardware holds 21 to 37 ms.
pub const DEVICE_DELAY: Duration = Duration::from_millis(25);

/// How many frames the sequencer is ahead of what is being heard. `since` is how long ago the
/// last buffer of `block` frames was asked for. The one before it was still waiting to be played.
pub fn frames_ahead(block: usize, since: Duration, device_delay: Duration, rate: u32) -> usize {
    let frames = |d: Duration| (d.as_secs_f64() * rate as f64) as usize;
    (2 * block + frames(device_delay)).saturating_sub(frames(since))
}

/// Showing a frame can block until the screen's next refresh, and the buttons can't be checked
/// meanwhile. This learns to wait before drawing instead, where they can.
#[derive(Default)]
pub struct Pacer {
    extra: f32,
    /// How long frames usually take, in ms.
    usual: f32,
}

impl Pacer {
    const WAIT: f32 = 16.0;
    const MOST_EXTRA: f32 = 12.0;
    /// Spare time to leave before the refresh, as drawing doesn't always take as long.
    const MARGIN: f32 = 4.0;

    /// How long to wait before drawing the next frame, in ms.
    pub fn wait(&self) -> f32 {
        Self::WAIT + self.extra
    }

    /// Call after each frame, with how long it took to show and how long after the last one it was.
    pub fn shown(&mut self, blocked: f32, period: f32) {
        if self.usual == 0.0 {
            self.usual = period;
        }
        if period > self.usual * 1.3 {
            // Too late for the refresh, so this frame stayed up for another one
            self.extra /= 2.0;
        } else if blocked > Self::MARGIN {
            self.extra = (self.extra + 0.5).min(Self::MOST_EXTRA);
        } else if blocked < Self::MARGIN / 2.0 {
            self.extra = (self.extra - 1.0).max(0.0);
        }
        self.usual += (period - self.usual) * 0.05;
    }
}

/// Remembers the picture on the screen, so that drawing the same one again can be skipped.
#[derive(Default)]
pub struct OnScreen {
    pixels: Vec<u8>,
    /// `None` if it has to be drawn again whatever it looks like.
    at: Option<Instant>,
}

impl OnScreen {
    /// It's drawn this often anyway, in case the screen lost it without saying so.
    const REFRESH: Duration = Duration::from_secs(1);

    /// Whether `pixels` has to be shown. If so, takes it that it will be.
    pub fn replace(&mut self, pixels: &[u8], now: Instant) -> bool {
        let fresh = self.at.is_some_and(|at| now.saturating_duration_since(at) < Self::REFRESH);
        if fresh && self.pixels == pixels {
            return false;
        }
        self.pixels.clear();
        self.pixels.extend_from_slice(pixels);
        self.at = Some(now);
        true
    }

    /// The screen may no longer have it.
    pub fn lost(&mut self) {
        self.at = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_shown_once_until_it_changes_or_is_lost() {
        let (mut screen, start) = (OnScreen::default(), Instant::now());
        let after = |ms| start + Duration::from_millis(ms);
        assert!(screen.replace(&[1, 2], start));
        assert!(!screen.replace(&[1, 2], after(16)));
        assert!(screen.replace(&[1, 3], after(32)));
        assert!(!screen.replace(&[1, 3], after(48)));
        screen.lost();
        assert!(screen.replace(&[1, 3], after(64)));
        assert!(!screen.replace(&[1, 3], after(1000)));
        assert!(screen.replace(&[1, 3], after(1064)), "now and then it's drawn again anyway");
    }

    #[test]
    fn what_is_heard_lags_by_the_buffers_and_the_device() {
        let ms = Duration::from_millis;
        // At 1000 Hz a frame is 1 ms
        assert_eq!(frames_ahead(23, ms(0), ms(25), 1000), 23 + 23 + 25);
        assert_eq!(frames_ahead(23, ms(20), ms(25), 1000), 23 + 23 + 25 - 20);
        assert_eq!(frames_ahead(23, ms(500), ms(25), 1000), 0);
    }

    /// Runs frames on a made-up screen. Returns the average time blocked and between frames.
    fn run(pacer: &mut Pacer, refresh: Option<f32>, draw: impl Fn(usize) -> f32) -> (f32, f32) {
        let (mut now, mut blocked_sum) = (0.0f32, 0.0);
        const FRAMES: usize = 400;
        for i in 0..FRAMES {
            let start = now;
            now += pacer.wait() + draw(i);
            let blocked = refresh.map_or(0.0, |r| (now / r).ceil() * r - now);
            now += blocked;
            blocked_sum += blocked;
            pacer.shown(blocked, now - start);
        }
        (blocked_sum / FRAMES as f32, now / FRAMES as f32)
    }

    #[test]
    fn waits_where_buttons_are_checked_without_dropping_frames() {
        for draw in [1.5, 3.0, 6.0, 10.0, 14.0] {
            let jitter = move |i: usize| draw + (i * 7 % 5) as f32 * 0.3;
            let (blocked, period) = run(&mut Pacer::default(), Some(1000.0 / 60.0), jitter);
            assert!(blocked < 6.0, "{draw} ms to draw: blocked for {blocked}");
            assert!(period < 34.5, "{draw} ms to draw: {period} ms a frame");
        }
        // With nothing to wait for, it's as before
        let mut pacer = Pacer::default();
        run(&mut pacer, None, |_| 3.0);
        assert_eq!(pacer.wait(), Pacer::WAIT);
    }
}
