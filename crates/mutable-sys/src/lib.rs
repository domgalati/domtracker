//! Safe Rust wrapper around the audited Mutable Instruments Braids C++ macro oscillator, with Rings in [`rings`] and Plaits in [`plaits`].

pub mod plaits;
pub mod rings;

use std::ptr::NonNull;
use std::sync::atomic::{AtomicI32, Ordering};

pub const BLOCK_SIZE: usize = 24;
pub const SHAPE_COUNT: usize = 48;

pub const SHAPE_NAMES: [&str; SHAPE_COUNT] = [
    "CSAW", "MORPH", "SAW/SQ", "FOLD", "BUZZ",
    "SUB SQ", "SUB SAW", "SYNC SQ", "SYNC SAW",
    "SAW x3", "SQ x3", "TRI x3", "SINE x3",
    "RING", "SWARM", "SAW CMB", "TOY",
    "ZLPF", "ZPKF", "ZBPF", "ZHPF",
    "VOSIM", "VOWEL", "VOW FOF", "HARMNC",
    "FM", "FB FM", "WT FM",
    "PLUCK", "BOWED", "BLOWN", "FLUTED",
    "BELL", "DRUM", "KICK", "CYMBAL", "SNARE",
    "WTBL", "WMAP", "WLINE", "WT x4",
    "NOISE", "TWIN Q", "CLK NSE", "CLOUD", "PARTICL", "QPSK", "QMARK",
];

/// The models of MACROSYN: Braids, then Plaits.
pub const MACRO_NAMES: [&str; SHAPE_COUNT + plaits::NAMES.len()] = {
    let mut names = [""; SHAPE_COUNT + plaits::NAMES.len()];
    let mut i = 0;
    while i < names.len() {
        names[i] = if i < SHAPE_COUNT { SHAPE_NAMES[i] } else { plaits::NAMES[i - SHAPE_COUNT] };
        i += 1;
    }
    names
};

/// The Plaits model at a place in `MACRO_NAMES`, or `None` for one from Braids.
pub fn plaits_model(shape: u8) -> Option<plaits::Model> {
    plaits::Model::ALL.get((shape as usize).checked_sub(SHAPE_COUNT)?).copied()
}

#[repr(C)]
struct BraidsOsc {
    _private: [u8; 0],
}

extern "C" {
    fn braids_set_host_sample_rate(rate: i32);
    fn braids_host_pitch_offset() -> i16;
    fn braids_new() -> *mut BraidsOsc;
    fn braids_free(h: *mut BraidsOsc);
    fn braids_init(h: *mut BraidsOsc);
    fn braids_set_shape(h: *mut BraidsOsc, shape: u8);
    fn braids_set_pitch(h: *mut BraidsOsc, pitch: i16);
    fn braids_set_parameters(h: *mut BraidsOsc, timbre: i16, color: i16);
    fn braids_strike(h: *mut BraidsOsc);
    fn braids_render(h: *mut BraidsOsc, out_24: *mut i16);
}

static CONFIGURED_RATE: AtomicI32 = AtomicI32::new(0);

/// Sets the global host sample rate used by Braids' rate-rescaled DSP tables.
pub fn set_host_sample_rate(rate: u32) {
    let rate_i32 = rate as i32;
    if CONFIGURED_RATE.swap(rate_i32, Ordering::SeqCst) != rate_i32 {
        unsafe { braids_set_host_sample_rate(rate_i32) };
    }
}

/// What was last set, for a voice beside the ones that are playing.
pub fn host_sample_rate() -> u32 {
    match CONFIGURED_RATE.load(Ordering::SeqCst) {
        0 => 44100,
        rate => rate as u32,
    }
}

pub fn host_pitch_offset() -> i16 {
    unsafe { braids_host_pitch_offset() }
}

pub struct MacroOscillator {
    ptr: NonNull<BraidsOsc>,
    shape: u8,
}

// Each MacroOscillator owns its independent C++ voice state (only reading immutable host_rate).
unsafe impl Send for MacroOscillator {}

impl MacroOscillator {
    pub fn new(sample_rate: u32) -> Self {
        set_host_sample_rate(sample_rate);
        let ptr = NonNull::new(unsafe { braids_new() }).expect("braids_new returned null");
        Self { ptr, shape: 0 }
    }

    pub fn init(&mut self) {
        unsafe { braids_init(self.ptr.as_ptr()) };
    }

    pub fn set_shape(&mut self, shape: u8) {
        let clamped = if (shape as usize) < SHAPE_COUNT {
            shape
        } else {
            0
        };
        if clamped != self.shape {
            self.shape = clamped;
            unsafe { braids_set_shape(self.ptr.as_ptr(), clamped) };
        }
    }

    /// Sets MIDI pitch in fractional semitones (e.g. 60.0 = middle C), applying host_rate offset.
    pub fn set_pitch_midi(&mut self, midi_note: f32) {
        let raw = (midi_note * 128.0).round() as i32 + host_pitch_offset() as i32;
        let clamped = raw.clamp(0, i16::MAX as i32) as i16;
        unsafe { braids_set_pitch(self.ptr.as_ptr(), clamped) };
    }

    /// Sets timbre and color in 0..=255 tracker byte range (mapped to 0..=32640 for Braids).
    pub fn set_parameters_u8(&mut self, timbre: u8, color: u8) {
        let t = (timbre as i16) << 7;
        let c = (color as i16) << 7;
        unsafe { braids_set_parameters(self.ptr.as_ptr(), t, c) };
    }

    pub fn set_parameters_norm(&mut self, timbre: f32, color: f32) {
        let t = (timbre.clamp(0.0, 1.0) * 32767.0) as i16;
        let c = (color.clamp(0.0, 1.0) * 32767.0) as i16;
        unsafe { braids_set_parameters(self.ptr.as_ptr(), t, c) };
    }

    pub fn strike(&mut self) {
        unsafe { braids_strike(self.ptr.as_ptr()) };
    }

    pub fn render_block(&mut self, out: &mut [i16; BLOCK_SIZE]) {
        unsafe { braids_render(self.ptr.as_ptr(), out.as_mut_ptr()) };
    }
}

impl Drop for MacroOscillator {
    fn drop(&mut self) {
        unsafe { braids_free(self.ptr.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_48_shapes_render_nonzero_audio() {
        let mut osc = MacroOscillator::new(44100);
        let mut buf = [0i16; BLOCK_SIZE];
        for shape in 0..SHAPE_COUNT as u8 {
            osc.init();
            osc.set_shape(shape);
            osc.set_pitch_midi(60.0);
            osc.set_parameters_u8(0x80, 0x80);
            osc.strike();
            let mut peak = 0i32;
            // Long enough for PARTICL, which fires at random a hundred times a second or so
            for _ in 0..400 {
                osc.render_block(&mut buf);
                for &s in &buf {
                    peak = peak.max((s as i32).abs());
                }
            }
            assert!(
                peak > 0,
                "shape {shape} ({}) rendered silence",
                SHAPE_NAMES[shape as usize]
            );
        }
    }
}
