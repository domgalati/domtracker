//! Stereo send effects (Chorus, Tempo-Synced Ping-Pong Delay, Reverb) + Master Limiter.

use std::f32::consts::PI;
use domtracker_core::model::MixerSettings;

pub struct FxBus {
    sample_rate: u32,
    // Chorus
    chorus_buf_l: Vec<f32>,
    chorus_buf_r: Vec<f32>,
    chorus_idx: usize,
    chorus_phase: f32,
    // Stereo Ping-Pong Delay (max 2 seconds)
    delay_buf_l: Vec<f32>,
    delay_buf_r: Vec<f32>,
    delay_idx: usize,
    // Schroeder/Freeverb-style Reverb
    comb_l: [CombFilter; 4],
    comb_r: [CombFilter; 4],
    allpass_l: [AllpassFilter; 2],
    allpass_r: [AllpassFilter; 2],
    // Master limiter gain
    lim_gain: f32,
    /// Settings worked out from the tempo and mixer, kept until either changes.
    params: BusParams,
}

/// What `process_sample` needs from the tempo and mixer. Worked out with the same sums as
/// before, only when they change rather than on every sample, so the sound is unchanged.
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
            d_samples: ((steps * step_secs * sample_rate as f32) as usize).clamp(64, dlen - 1),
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

struct CombFilter {
    buf: Vec<f32>,
    idx: usize,
    lp: f32,
}

/// The index after `i` in a ring of `len`. The same as `(i + 1) % len`, without the divide,
/// which is slow on the handhelds' ARM cores and runs about 20 times a sample here.
#[inline]
fn next_idx(i: usize, len: usize) -> usize {
    if i + 1 == len {
        0
    } else {
        i + 1
    }
}

/// `x % len` for `x` below `2 * len`, without the divide.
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

impl CombFilter {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(16)],
            idx: 0,
            lp: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let out = self.buf[self.idx];
        self.lp = flush_denormal(out * (1.0 - damp) + self.lp * damp);
        self.buf[self.idx] = flush_denormal(input + self.lp * feedback);
        self.idx = next_idx(self.idx, self.buf.len());
        out
    }
}

struct AllpassFilter {
    buf: Vec<f32>,
    idx: usize,
}

impl AllpassFilter {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(8)],
            idx: 0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let delayed = self.buf[self.idx];
        let out = -input + delayed;
        self.buf[self.idx] = flush_denormal(input + delayed * 0.5);
        self.idx = next_idx(self.idx, self.buf.len());
        out
    }
}

impl FxBus {
    pub fn new(sample_rate: u32) -> Self {
        let scale = sample_rate as f32 / 44100.0;
        let s = |n: usize| ((n as f32 * scale) as usize).max(16);
        let chorus_len = s(2048);
        let delay_len = (sample_rate as usize) * 2;
        Self {
            sample_rate,
            chorus_buf_l: vec![0.0; chorus_len],
            chorus_buf_r: vec![0.0; chorus_len],
            chorus_idx: 0,
            chorus_phase: 0.0,
            delay_buf_l: vec![0.0; delay_len],
            delay_buf_r: vec![0.0; delay_len],
            delay_idx: 0,
            comb_l: [
                CombFilter::new(s(1116)),
                CombFilter::new(s(1188)),
                CombFilter::new(s(1277)),
                CombFilter::new(s(1356)),
            ],
            comb_r: [
                CombFilter::new(s(1139)),
                CombFilter::new(s(1211)),
                CombFilter::new(s(1300)),
                CombFilter::new(s(1379)),
            ],
            allpass_l: [AllpassFilter::new(s(556)), AllpassFilter::new(s(441))],
            allpass_r: [AllpassFilter::new(s(579)), AllpassFilter::new(s(464))],
            lim_gain: 1.0,
            // A NaN tempo, which no song has, so the first sample works the settings out
            params: BusParams { key: (u32::MAX, [0; 6]), ..Default::default() },
        }
    }

    #[inline]
    pub fn process_sample(
        &mut self,
        dry_l: f32,
        dry_r: f32,
        cho_l: f32,
        cho_r: f32,
        dly_l: f32,
        dly_r: f32,
        rvb_l: f32,
        rvb_r: f32,
        bpm: f32,
        mixer: &MixerSettings,
    ) -> (f32, f32) {
        if self.params.key != BusParams::key(bpm, mixer) {
            self.params = BusParams::new(bpm, mixer, self.sample_rate, self.delay_buf_l.len());
        }
        let p = self.params;

        // --- Chorus ---
        let clen = self.chorus_buf_l.len();
        self.chorus_buf_l[self.chorus_idx] = cho_l;
        self.chorus_buf_r[self.chorus_idx] = cho_r;
        // Wrapping by subtraction gives exactly what `% 1.0` did, without the library call
        let phase = self.chorus_phase + p.phase_inc;
        self.chorus_phase = if phase >= 1.0 { phase - 1.0 } else { phase };
        let depth = p.depth;
        let lfo_l = ((self.chorus_phase * 2.0 * PI).sin() * 0.5 + 0.5) * depth + 160.0;
        let lfo_r = (((self.chorus_phase + 0.5) * 2.0 * PI).sin() * 0.5 + 0.5) * depth + 160.0;

        let read_frac = |buf: &[f32], write_idx: usize, delay: f32| -> f32 {
            let len = buf.len();
            let d = delay.clamp(1.0, (len - 2) as f32);
            let i0 = wrap_once(write_idx + len - d as usize, len);
            let i1 = if i0 == 0 { len - 1 } else { i0 - 1 };
            let frac = d - d.floor();
            buf[i0] * (1.0 - frac) + buf[i1] * frac
        };
        let cho_out_l = read_frac(&self.chorus_buf_l, self.chorus_idx, lfo_l);
        let cho_out_r = read_frac(&self.chorus_buf_r, self.chorus_idx, lfo_r);
        self.chorus_idx = next_idx(self.chorus_idx, clen);

        // --- Tempo-Synced Stereo Ping-Pong Delay ---
        let dlen = self.delay_buf_l.len();
        let d_samples = p.d_samples;
        let d_read = wrap_once(self.delay_idx + dlen - d_samples, dlen);
        let dl = self.delay_buf_l[d_read];
        let dr = self.delay_buf_r[d_read];
        let fb = p.fb;
        // Cross-feed for ping-pong stereo bounce (denormal-safe)
        self.delay_buf_l[self.delay_idx] = flush_denormal((dly_l + dr * fb).clamp(-2.0, 2.0));
        self.delay_buf_r[self.delay_idx] = flush_denormal((dly_r + dl * fb).clamp(-2.0, 2.0));
        self.delay_idx = next_idx(self.delay_idx, dlen);

        // --- Reverb ---
        let rvb_in = (rvb_l + rvb_r) * 0.25;
        let (rvb_fb, rvb_damp) = (p.rvb_fb, p.rvb_damp);
        let mut rl = 0.0;
        let mut rr = 0.0;
        for c in &mut self.comb_l {
            rl += c.process(rvb_in, rvb_fb, rvb_damp);
        }
        for c in &mut self.comb_r {
            rr += c.process(rvb_in, rvb_fb, rvb_damp);
        }
        for ap in &mut self.allpass_l {
            rl = ap.process(rl);
        }
        for ap in &mut self.allpass_r {
            rr = ap.process(rr);
        }

        // Mix dry + sends + master volume + soft limiter
        let master = p.master;
        let mut out_l = (dry_l + cho_out_l * 0.65 + dl * 0.65 + rl * 0.45) * master;
        let mut out_r = (dry_r + cho_out_r * 0.65 + dr * 0.65 + rr * 0.45) * master;

        let peak = out_l.abs().max(out_r.abs());
        let target_gain = if peak > 0.92 { 0.92 / peak } else { 1.0 };
        if target_gain < self.lim_gain {
            self.lim_gain += (target_gain - self.lim_gain) * 0.25;
        } else {
            self.lim_gain += (target_gain - self.lim_gain) * 0.0015;
        }
        out_l = (out_l * self.lim_gain).tanh();
        out_r = (out_r * self.lim_gain).tanh();
        (out_l, out_r)
    }
}
