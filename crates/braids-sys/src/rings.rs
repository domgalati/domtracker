//! One voice of Mutable Instruments Rings: a resonator that can be struck, or fed sound.

use std::ptr::NonNull;

pub const BLOCK_SIZE: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Model {
    /// Bells, bars and plates, with this many resonances, as the module works them out.
    ModalOriginal(u8),
    /// The same, four resonances at a time.
    Modal(u8),
    /// One plucked string.
    String,
    /// A plucked string and others that ring along with it, this many altogether.
    Sympathetic(u8),
}

/// All from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub structure: f32,
    pub brightness: f32,
    pub damping: f32,
    pub position: f32,
}

#[repr(C)]
struct RingsVoice {
    _private: [u8; 0],
}

extern "C" {
    fn rings_new() -> *mut RingsVoice;
    fn rings_free(h: *mut RingsVoice);
    fn rings_init(h: *mut RingsVoice, model: i32, size: i32);
    fn rings_strike(h: *mut RingsVoice);
    fn rings_render(h: *mut RingsVoice, note: f32, settings: *const f32, in_out: *mut f32, right: *mut f32);
}

pub struct Rings {
    ptr: NonNull<RingsVoice>,
}

// Each voice owns its state and only reads shared tables. The noise generator is shared with
// Braids, where two threads at once can only make it more random.
unsafe impl Send for Rings {}

impl Rings {
    pub fn new(model: Model) -> Self {
        let ptr = NonNull::new(unsafe { rings_new() }).expect("rings_new returned null");
        let mut rings = Self { ptr };
        rings.init(model);
        rings
    }

    /// Changes model, and silences whatever was ringing.
    pub fn init(&mut self, model: Model) {
        let (model, size) = match model {
            Model::ModalOriginal(n) => (0, n),
            Model::Modal(n) => (1, n),
            Model::String => (2, 1),
            Model::Sympathetic(n) => (3, n),
        };
        unsafe { rings_init(self.ptr.as_ptr(), model, size as i32) };
    }

    /// Hits or plucks it at the start of the next block.
    pub fn strike(&mut self) {
        unsafe { rings_strike(self.ptr.as_ptr()) };
    }

    /// Runs `left` through it, at a MIDI note, and gives back its two sides in `left` and `right`.
    pub fn render_block(&mut self, note: f32, s: Settings, left: &mut [f32; BLOCK_SIZE], right: &mut [f32; BLOCK_SIZE]) {
        // Past these the tables run out, or the pitch is beyond hearing
        let settings = [s.structure, s.brightness, s.damping, s.position].map(|v| v.clamp(0.0, 0.9995));
        let note = note.clamp(0.0, 127.0);
        unsafe { rings_render(self.ptr.as_ptr(), note, settings.as_ptr(), left.as_mut_ptr(), right.as_mut_ptr()) };
    }
}

impl Drop for Rings {
    fn drop(&mut self) {
        unsafe { rings_free(self.ptr.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODELS: [Model; 6] = [
        Model::ModalOriginal(64),
        Model::Modal(64),
        Model::Modal(16),
        Model::String,
        Model::Sympathetic(8),
        Model::Sympathetic(2),
    ];
    const PLAIN: Settings = Settings { structure: 0.25, brightness: 0.5, damping: 0.7, position: 0.3 };

    fn ring(model: Model, note: f32, s: Settings, secs: f32, strikes: usize) -> Vec<f32> {
        let mut rings = Rings::new(model);
        let blocks = (secs * 44100.0) as usize / BLOCK_SIZE;
        let mut out = vec![];
        for b in 0..blocks {
            if b % (blocks / strikes) == 0 {
                rings.strike();
            }
            let (mut l, mut r) = ([0.0; BLOCK_SIZE], [0.0; BLOCK_SIZE]);
            rings.render_block(note, s, &mut l, &mut r);
            out.extend(l.iter().zip(&r).flat_map(|(l, r)| [*l, *r]));
        }
        out
    }

    /// How strongly `hz` sounds in the sum of both sides.
    fn strength(stereo: &[f32], hz: f32) -> f32 {
        let n = stereo.len() / 2;
        let (mut re, mut im) = (0.0f64, 0.0f64);
        // One turning point instead of a sine and cosine for every sample
        let (turn_im, turn_re) = (std::f64::consts::TAU * hz as f64 / 44100.0).sin_cos();
        let (mut x, mut y) = (1.0f64, 0.0f64);
        for (i, f) in stereo.chunks(2).enumerate() {
            let at = i as f64 / n as f64;
            let sound = (f[0] - f[1]) as f64 * at * (1.0 - at);
            re += sound * x;
            im += sound * y;
            (x, y) = (x * turn_re - y * turn_im, x * turn_im + y * turn_re);
        }
        re.hypot(im) as f32
    }

    #[test]
    fn plays_in_tune_at_44100() {
        for model in MODELS {
            for note in [36.0f32, 48.0, 60.0, 72.0] {
                let want = 440.0 * 2f32.powf((note - 69.0) / 12.0);
                let out = ring(model, note, PLAIN, 1.5, 1);
                // Out to 120 cents, so playing at the module's 48000 would show
                let cents = (-60..=60)
                    .map(|c| c as f32 * 2.0)
                    .map(|c| (strength(&out[8820..], want * 2f32.powf(c / 1200.0)), c))
                    .max_by(|a, b| a.0.total_cmp(&b.0))
                    .unwrap()
                    .1;
                assert!(cents.abs() <= 10.0, "{model:?} plays note {note} {cents} cents out");
            }
        }
    }

    #[test]
    fn stays_in_bounds_with_every_setting_at_its_ends() {
        for model in MODELS {
            for ends in 0..16 {
                let end = |bit| if ends >> bit & 1 == 1 { 1.0 } else { 0.0 };
                let s = Settings { structure: end(0), brightness: end(1), damping: end(2), position: end(3) };
                for note in [0.0, 60.0, 127.0] {
                    let out = ring(model, note, s, 0.25, 5);
                    let peak = out.iter().fold(0.0f32, |m, x| if x.is_finite() { m.max(x.abs()) } else { f32::MAX });
                    assert!(peak < 1.5, "{model:?} {s:?} at {note} reaches {peak}");
                }
            }
        }
    }

    #[test]
    fn four_at_a_time_sounds_like_the_original() {
        for note in [30.0, 48.0, 66.0, 90.0] {
            for structure in [0.1, 0.4, 0.8] {
                let s = Settings { structure, ..PLAIN };
                let a = ring(Model::ModalOriginal(60), note, s, 1.0, 3);
                let b = ring(Model::Modal(60), note, s, 1.0, 3);
                let power = |x: &mut dyn Iterator<Item = f32>| x.map(|v| v * v).sum::<f32>();
                // The original slides its pickup into place over the first block, so skip that
                let error = power(&mut a.iter().zip(&b).skip(48).map(|(a, b)| a - b));
                let below = 10.0 * (power(&mut a.iter().copied()) / error.max(1e-12)).log10();
                assert!(below > 25.0, "note {note} structure {structure}: only {below:.1} dB apart");
            }
        }
    }
}
