//! CHIPTUNE oscillator: the Game Boy (DMG) and NES (2A03) sound channels, plus the VRC6 cartridge saw.
//!
//! Each channel runs its hardware step sequence at a rate set by an integer timer, as the chips do.
//! Edges are smoothed with a two-sample triangle kernel (equivalent to a polyBLEP) to tame aliasing.

use std::sync::OnceLock;

pub const CHIP_SHAPES: [&str; 8] = [
    "GBPULSE", "GBWAVE", "GBNOISE", "NESPULSE", "NESTRI", "NESNOISE", "NESDPCM", "NESSAW",
];

const GB_PULSE: u8 = 0;
const GB_WAVE: u8 = 1;
const GB_NOISE: u8 = 2;
const NES_PULSE: u8 = 3;
const NES_TRI: u8 = 4;
const NES_NOISE: u8 = 5;
const NES_DPCM: u8 = 6;

const NES_CPU: f32 = 1_789_773.0; // NTSC
const DMC_BITS_PER_SEC: f32 = 33_143.9; // fastest DMC rate
const SWEEP_HZ: f32 = 64.0;

// Duty sequences, first step in the top bit
const GB_DUTY: [u8; 4] = [0b0000_0001, 0b1000_0001, 0b1000_0111, 0b0111_1110];
const NES_DUTY: [u8; 4] = [0b0100_0000, 0b0110_0000, 0b0111_1000, 0b1001_1111];
const GB_DUTY_NAMES: [&str; 4] = ["12.5%", "25%", "50%", "75%"];
const NES_DUTY_NAMES: [&str; 4] = ["12.5%", "25%", "50%", "25% INV"];

const WAVE_NAMES: [&str; 8] = ["SINE", "TRI", "ORGAN", "HOLLOW", "SAW", "BASS", "REED", "SYNC"];
/// Wave RAM contents: 32 four-bit samples, one hex digit each.
const WAVES: [&[u8; 32]; 8] = [
    b"89ABCDEEFFEEDCBA8765432110011234",
    b"0123456789ABCDEFFEDCBA9876543210",
    b"8CEFEDCBCDDCA8788775322343210137",
    b"8BCCCCCCCCCCCB877433333333333347",
    b"00112233445566778899AABBCCDDEEFF",
    b"FFEEDCBA987654433221111000000000",
    b"FF00FC00FA00F800FFFF0000CC008800",
    b"02468ACE02468ACE02468ACE048CF048",
];

const DPCM_NAMES: [&str; 4] = ["TOM", "SNARE", "KICK", "BASS"];

struct Tables {
    gb_noise: Vec<f32>, // LFSR clocks in Hz, ascending
    nes_noise: Vec<f32>,
    dmc: Vec<f32>,
    dpcm: [Vec<bool>; 4],
}

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let mut gb_noise = Vec::new();
        for shift in 0..14 {
            for div in [0.5f32, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0] {
                gb_noise.push(262_144.0 / div / (1u32 << shift) as f32);
            }
        }
        gb_noise.sort_by(f32::total_cmp);
        gb_noise.dedup();
        let from_periods = |p: [u32; 16]| p.iter().rev().map(|&p| NES_CPU / p as f32).collect();
        Tables {
            gb_noise,
            nes_noise: from_periods([
                4, 8, 16, 32, 64, 96, 128, 160, 202, 254, 380, 508, 762, 1016, 2034, 4068,
            ]),
            dmc: from_periods([
                54, 72, 84, 106, 128, 142, 160, 190, 214, 226, 254, 286, 320, 340, 380, 428,
            ]),
            dpcm: [0, 1, 2, 3].map(encode_dpcm),
        }
    })
}

/// Synthesizes one built-in drum and encodes it as 1-bit deltas, like a real DMC sample.
fn encode_dpcm(which: usize) -> Vec<bool> {
    let secs = [0.35, 0.22, 0.28, 0.6][which];
    let mut counter = 64i32;
    let mut phase = 0.0f32;
    let mut rng = 1u32;
    (0..(DMC_BITS_PER_SEC * secs) as usize)
        .map(|i| {
            let t = i as f32 / DMC_BITS_PER_SEC;
            let fade = (1.0 - t / secs).min(1.0);
            let hz = match which {
                0 => 85.0 + 90.0 * (-t * 14.0).exp(),
                1 => 170.0 + 60.0 * (-t * 40.0).exp(),
                2 => 45.0 + 170.0 * (-t * 32.0).exp(),
                _ => 65.406, // C-2 at the fastest rate
            };
            phase += hz / DMC_BITS_PER_SEC;
            let sine = (phase * std::f32::consts::TAU).sin();
            rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (rng >> 16) as f32 / 32_768.0 - 1.0;
            let v = match which {
                0 => sine * (-t * 9.0).exp(),
                1 => sine * (-t * 25.0).exp() * 0.5 + noise * (-t * 14.0).exp(),
                2 => sine * (-t * 8.0).exp(),
                _ => {
                    let pluck = (phase * 2.0 * std::f32::consts::TAU).sin() * (-t * 8.0).exp();
                    (sine + pluck * 0.6) * 0.7 * (-t * 3.0).exp()
                }
            };
            let up = 64.0 + v * fade * 60.0 > counter as f32;
            counter = dmc_step(counter, up);
            up
        })
        .collect()
}

/// The DMC's 7-bit output counter moves by 2 and refuses to leave 0..=127.
fn dmc_step(counter: i32, up: bool) -> i32 {
    let next = if up { counter + 2 } else { counter - 2 };
    if (0..=127).contains(&next) { next } else { counter }
}

/// Entry of an ascending rate table closest in pitch to `target`.
fn nearest(rates: &[f32], target: f32) -> f32 {
    let i = rates.partition_point(|&r| r < target);
    if i == 0 {
        return rates[0];
    }
    if i == rates.len() {
        return rates[i - 1];
    }
    let (lo, hi) = (rates[i - 1], rates[i]);
    if target * target < lo * hi { lo } else { hi }
}

fn pick(v: f32, n: usize) -> usize {
    ((v * n as f32) as usize).min(n - 1)
}

/// -7..=7, with 0 (off) around the centre value 0x80.
fn sweep_amount(color: f32) -> i32 {
    ((color - 0.5) * 14.0).round() as i32
}

fn is_short(timbre: f32) -> bool {
    timbre > 0.503 // 0x81 and up
}

/// Only 0x80 and up is full volume; lower settings shift bits away like GB register NR32.
fn wave_shift(color: f32) -> u32 {
    if color >= 0.5 { 0 } else if color >= 0.25 { 1 } else { 2 }
}

/// VRC6 accumulator rate. Above 42 the 8-bit accumulator overflows and the saw distorts.
fn saw_rate(timbre: f32) -> u32 {
    8 + (timbre * 55.0).round() as u32
}

/// What TIMBRE and COLOR do on a channel, as `(label, current value)`. `None` = no effect.
pub fn chip_params(shape: u8, timbre: u8, color: u8) -> [Option<(&'static str, String)>; 2] {
    let (t, c) = (timbre as f32 / 255.0, color as f32 / 255.0);
    let sweep = || {
        let text = match sweep_amount(c) {
            0 => "OFF".to_string(),
            s if s > 0 => format!("UP {s}"),
            s => format!("DOWN {}", -s),
        };
        Some(("SWEEP", text))
    };
    let mode = || Some(("MODE", if is_short(t) { "SHORT" } else { "LONG" }.to_string()));
    match shape % 8 {
        GB_PULSE => [Some(("DUTY", GB_DUTY_NAMES[pick(t, 4)].to_string())), sweep()],
        GB_WAVE => [
            Some(("WAVERAM", WAVE_NAMES[pick(t, 8)].to_string())),
            Some(("LEVEL", ["100%", "50%", "25%"][wave_shift(c) as usize].to_string())),
        ],
        GB_NOISE | NES_NOISE => [mode(), None],
        NES_PULSE => [Some(("DUTY", NES_DUTY_NAMES[pick(t, 4)].to_string())), sweep()],
        NES_TRI => [None, None],
        NES_DPCM => [Some(("DRUM", DPCM_NAMES[pick(t, 4)].to_string())), None],
        _ => {
            let r = saw_rate(t);
            [Some(("ACCUM", format!("{r}{}", if r > 42 { " DIST" } else { "" }))), None]
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChipOsc {
    step: usize,
    frac: f32, // how far through the current step, 0..1
    carry: f32,
    lfsr: u16,
    dmc: i32,
    sweep_ofs: i32, // added to the timer register by the sweep unit
    sweep_clock: f32,
    muted: bool, // the sweep ran out of range
    // Step rate in Hz, kept until something it depends on changes
    rate: f32,
    rate_key: (u8, f32, i32),
}

impl Default for ChipOsc {
    fn default() -> Self {
        tables(); // build now, not on the audio thread's first note
        Self {
            step: 0,
            frac: 0.0,
            carry: 0.0,
            lfsr: 0x7FFF,
            dmc: 64,
            sweep_ofs: 0,
            sweep_clock: 0.0,
            muted: false,
            rate: 1.0,
            rate_key: (0xFF, 0.0, 0),
        }
    }
}

impl ChipOsc {
    pub fn reset(&mut self, shape: u8) {
        // The NES triangle has no phase reset, so its notes join without a click
        if shape % 8 != NES_TRI {
            self.step = 0;
            self.frac = 0.0;
        }
        self.lfsr = if shape % 8 == NES_NOISE { 1 } else { 0x7FFF };
        self.dmc = 64;
        self.sweep_ofs = 0;
        self.sweep_clock = 0.0;
        self.muted = false;
    }

    /// GB frequency register for a note. Goes below 0 so notes under 64 Hz still play in tune.
    fn gb_reg(freq: f32, base: f32) -> i32 {
        (2048 - (base / freq).round() as i32).min(2047)
    }

    /// NES timer period for a note. Not capped at 2047, so notes under 55 Hz still play in tune.
    fn nes_period(freq: f32, clocks: f32) -> i32 {
        ((NES_CPU / (clocks * freq)).round() as i32 - 1).max(8)
    }

    fn step_rate(&self, shape: u8, freq: f32) -> f32 {
        let gb = |base: f32, ofs: i32| base / (2048 - Self::gb_reg(freq, base) - ofs).max(1) as f32;
        let nes = |clocks: f32, ofs: i32| {
            NES_CPU / (clocks * (Self::nes_period(freq, clocks) + ofs + 1).max(1) as f32)
        };
        match shape {
            GB_PULSE => gb(131_072.0, self.sweep_ofs) * 8.0,
            GB_WAVE => gb(65_536.0, 0) * 32.0,
            // Clocked so that SHORT mode's repeating pattern lands near the played note
            GB_NOISE => nearest(&tables().gb_noise, freq * 127.0),
            NES_PULSE => nes(16.0, self.sweep_ofs) * 8.0,
            NES_TRI => nes(32.0, 0) * 32.0,
            NES_NOISE => nearest(&tables().nes_noise, freq * 93.0),
            // C-4 plays samples at full speed; lower notes slow them down
            NES_DPCM => nearest(&tables().dmc, DMC_BITS_PER_SEC * freq / 261.626),
            _ => nes(14.0, 0) * 7.0,
        }
    }

    fn clock_sweep(&mut self, shape: u8, freq: f32, amount: i32) {
        if self.muted {
            return;
        }
        let shift = 8 - amount.abs();
        if shape == GB_PULSE {
            let reg = Self::gb_reg(freq, 131_072.0) + self.sweep_ofs;
            let delta = reg.max(0) >> shift;
            if amount > 0 && reg + delta > 2047 {
                self.muted = true;
            } else {
                self.sweep_ofs += delta * amount.signum();
            }
        } else {
            let period = Self::nes_period(freq, 16.0) + self.sweep_ofs;
            let next = period - (period >> shift) * amount.signum();
            if next < 8 || (amount < 0 && next > 2047) {
                self.muted = true;
            } else {
                self.sweep_ofs += next - period;
            }
        }
    }

    /// Current output of the channel's DAC, -1..=1.
    fn level(&self, shape: u8, timbre: f32, color: f32) -> f32 {
        let bipolar = |v: f32, max: f32| v / max * 2.0 - 1.0;
        let bit = |on: bool| if on { 1.0 } else { -1.0 };
        match shape {
            GB_PULSE => bit(GB_DUTY[pick(timbre, 4)] << (self.step % 8) & 0x80 != 0),
            NES_PULSE => bit(NES_DUTY[pick(timbre, 4)] << (self.step % 8) & 0x80 != 0),
            GB_WAVE => {
                let digit = WAVES[pick(timbre, 8)][self.step % 32] as char;
                let v = digit.to_digit(16).unwrap_or(0) >> wave_shift(color);
                bipolar(v as f32, 15.0)
            }
            GB_NOISE | NES_NOISE => bit(self.lfsr & 1 == 0),
            NES_TRI => {
                let s = self.step % 32;
                bipolar(if s < 16 { 15 - s } else { s - 16 } as f32, 15.0)
            }
            NES_DPCM => bipolar(self.dmc as f32, 127.0),
            _ => {
                let accum = (saw_rate(timbre) * (self.step % 7) as u32) & 0xFF;
                bipolar((accum >> 3) as f32, 31.0)
            }
        }
    }

    fn advance(&mut self, shape: u8, timbre: f32) {
        match shape {
            GB_NOISE | NES_NOISE => {
                let short = is_short(timbre);
                // A state the short feedback path can never leave: restart it
                if self.lfsr == 0 || (shape == GB_NOISE && short && self.lfsr & 0x7F == 0) {
                    self.lfsr = 0x7FFF;
                }
                let tap = if shape == NES_NOISE && short { 6 } else { 1 };
                let fb = (self.lfsr ^ (self.lfsr >> tap)) & 1;
                self.lfsr = (self.lfsr >> 1) | (fb << 14);
                if shape == GB_NOISE && short {
                    self.lfsr = (self.lfsr & !0x40) | (fb << 6);
                }
            }
            NES_DPCM => {
                if let Some(&up) = tables().dpcm[pick(timbre, 4)].get(self.step) {
                    self.dmc = dmc_step(self.dmc, up);
                    self.step += 1;
                }
            }
            // 224 = 8 * 28 = 32 * 7: a whole number of cycles for every sequence length
            _ => self.step = (self.step + 1) % 224,
        }
    }

    #[inline]
    pub fn next(&mut self, shape: u8, freq_hz: f32, timbre: f32, color: f32, sample_rate: f32) -> f32 {
        let shape = shape % 8;
        if shape == GB_PULSE || shape == NES_PULSE {
            let amount = sweep_amount(color);
            if amount == 0 {
                self.sweep_ofs = 0;
                self.muted = false;
            } else {
                self.sweep_clock += SWEEP_HZ / sample_rate;
                if self.sweep_clock >= 1.0 {
                    self.sweep_clock -= 1.0;
                    self.clock_sweep(shape, freq_hz, amount);
                }
            }
        } else {
            self.muted = false;
        }

        let key = (shape, freq_hz, self.sweep_ofs);
        if key != self.rate_key {
            self.rate_key = key;
            self.rate = self.step_rate(shape, freq_hz);
        }
        let rate = self.rate / sample_rate; // steps per output sample

        // Walk every step inside this sample period, weighting each level by the kernel:
        // the falling half finishes this output, the rising half is carried into the next.
        let mut out = self.carry;
        let mut carry = 0.0;
        let mut t = 0.0f32;
        loop {
            let step_end = t + (1.0 - self.frac) / rate;
            let end = step_end.min(1.0);
            let level = if self.muted { 0.0 } else { self.level(shape, timbre, color) };
            let rise = (end * end - t * t) * 0.5;
            carry += level * rise;
            out += level * (end - t - rise);
            if step_end > 1.0 {
                self.frac = (self.frac + (1.0 - t) * rate).min(1.0);
                break;
            }
            self.frac = 0.0;
            self.advance(shape, timbre);
            t = end;
        }
        self.carry = carry;
        out * 0.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 44_100.0;
    const MID: f32 = 128.0 / 255.0; // the default 0x80

    fn render(shape: u8, freq: f32, timbre: f32, color: f32, n: usize) -> Vec<f32> {
        let mut o = ChipOsc::default();
        o.reset(shape);
        (0..n).map(|_| o.next(shape, freq, timbre, color, SR)).collect()
    }

    /// Strength of one frequency in a signal, by correlation.
    fn tone(buf: &[f32], hz: f32) -> f32 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, &s) in buf.iter().enumerate() {
            let a = std::f64::consts::TAU * hz as f64 * i as f64 / SR as f64;
            re += s as f64 * a.cos();
            im += s as f64 * a.sin();
        }
        ((re * re + im * im).sqrt() / buf.len() as f64) as f32
    }

    #[test]
    fn every_channel_is_audible_and_bounded_at_any_setting() {
        for shape in 0..8 {
            for freq in [8.2, 55.0, 440.0, 12_543.0] {
                for timbre in [0.0, 0.25, MID, 0.75, 1.0] {
                    for color in [0.0, MID, 1.0] {
                        let buf = render(shape, freq, timbre, color, 8820);
                        let name = CHIP_SHAPES[shape as usize];
                        assert!(buf.iter().all(|s| s.is_finite() && s.abs() <= 0.51), "{name}");
                        if freq == 440.0 {
                            let (lo, hi) = buf.iter().fold((9.0f32, -9.0f32), |(l, h), &s| (l.min(s), h.max(s)));
                            assert!(hi - lo > 0.1, "{name} silent at timbre {timbre} color {color}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn pitched_channels_play_in_tune() {
        for shape in [GB_PULSE, GB_WAVE, NES_PULSE, NES_TRI, 7] {
            for freq in [41.2, 110.0, 440.0] {
                let buf = render(shape, freq, MID, MID, 44_100);
                let on = tone(&buf, freq);
                assert!(on > 0.05, "{} weak at {freq}", CHIP_SHAPES[shape as usize]);
                assert!(on > 5.0 * tone(&buf, freq * 1.0595), "{} off pitch", CHIP_SHAPES[shape as usize]);
            }
        }
    }

    #[test]
    fn noise_registers_repeat_at_the_hardware_lengths() {
        for (shape, timbre, expect) in [
            (GB_NOISE, 0.0, 32_767),
            (GB_NOISE, 1.0, 127),
            (NES_NOISE, 0.0, 32_767),
            (NES_NOISE, 1.0, 93),
        ] {
            let mut o = ChipOsc::default();
            o.reset(shape);
            for _ in 0..64 {
                o.advance(shape, timbre); // let bits outside the short loop flush
            }
            let start = o.lfsr;
            let mut n = 0;
            loop {
                o.advance(shape, timbre);
                n += 1;
                if o.lfsr == start || n > 40_000 {
                    break;
                }
            }
            assert_eq!(n, expect, "{} {timbre}", CHIP_SHAPES[shape as usize]);
        }
    }

    #[test]
    fn sweep_moves_pitch_and_upward_sweep_ends_in_silence() {
        for shape in [GB_PULSE, NES_PULSE] {
            let up = render(shape, 440.0, MID, 1.0, 44_100);
            assert!(up[40_000..].iter().all(|s| s.abs() < 1e-6));
            let slow_down = render(shape, 440.0, MID, 0.4, 22_050);
            assert!(tone(&slow_down[11_025..], 440.0) < 0.05);
        }
    }
}
