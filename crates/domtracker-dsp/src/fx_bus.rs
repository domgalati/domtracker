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
}

struct CombFilter {
    buf: Vec<f32>,
    idx: usize,
    lp: f32,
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
        self.idx = (self.idx + 1) % self.buf.len();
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
        self.idx = (self.idx + 1) % self.buf.len();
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
        // --- Chorus ---
        let clen = self.chorus_buf_l.len();
        self.chorus_buf_l[self.chorus_idx] = cho_l;
        self.chorus_buf_r[self.chorus_idx] = cho_r;
        self.chorus_phase = (self.chorus_phase + 0.65 / self.sample_rate as f32) % 1.0;
        let depth = (mixer.chorus_depth as f32 / 255.0) * 180.0 + 15.0;
        let lfo_l = ((self.chorus_phase * 2.0 * PI).sin() * 0.5 + 0.5) * depth + 160.0;
        let lfo_r = (((self.chorus_phase + 0.5) * 2.0 * PI).sin() * 0.5 + 0.5) * depth + 160.0;

        let read_frac = |buf: &[f32], write_idx: usize, delay: f32| -> f32 {
            let len = buf.len();
            let d = delay.clamp(1.0, (len - 2) as f32);
            let i0 = (write_idx + len - d as usize) % len;
            let i1 = (i0 + len - 1) % len;
            let frac = d - d.floor();
            buf[i0] * (1.0 - frac) + buf[i1] * frac
        };
        let cho_out_l = read_frac(&self.chorus_buf_l, self.chorus_idx, lfo_l);
        let cho_out_r = read_frac(&self.chorus_buf_r, self.chorus_idx, lfo_r);
        self.chorus_idx = (self.chorus_idx + 1) % clen;

        // --- Tempo-Synced Stereo Ping-Pong Delay ---
        let dlen = self.delay_buf_l.len();
        let step_secs = 60.0 / (bpm.max(40.0) * 4.0); // 16th note
        let steps = (mixer.delay_time.max(1) as f32).min(16.0);
        let d_samples = ((steps * step_secs * self.sample_rate as f32) as usize).clamp(64, dlen - 1);
        let d_read = (self.delay_idx + dlen - d_samples) % dlen;
        let dl = self.delay_buf_l[d_read];
        let dr = self.delay_buf_r[d_read];
        let fb = (mixer.delay_feedback as f32 / 255.0) * 0.85;
        // Cross-feed for ping-pong stereo bounce (denormal-safe)
        self.delay_buf_l[self.delay_idx] = flush_denormal((dly_l + dr * fb).clamp(-2.0, 2.0));
        self.delay_buf_r[self.delay_idx] = flush_denormal((dly_r + dl * fb).clamp(-2.0, 2.0));
        self.delay_idx = (self.delay_idx + 1) % dlen;

        // --- Reverb ---
        let rvb_in = (rvb_l + rvb_r) * 0.25;
        let rvb_fb = 0.55 + (mixer.reverb_size as f32 / 255.0) * 0.36;
        let rvb_damp = 0.1 + (mixer.reverb_damp as f32 / 255.0) * 0.65;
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
        let master = (mixer.master_volume as f32 / 255.0) * 1.15;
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
