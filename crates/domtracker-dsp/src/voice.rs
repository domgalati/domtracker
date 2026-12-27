//! Per-track stereo voice supporting Braids Macrosynth, Wavsynth, and Renoise Beat-Sync Sampler.

use braids_sys::{MacroOscillator, BLOCK_SIZE};
use domtracker_core::model::{
    BeatSyncMode, Instrument, InstrumentKind, ModDest, Project, SamplePlayMode,
};

use crate::components::{AhdEnv, DcBlocker, ModRuntime, StereoSvf};
use crate::wavsynth::WavsynthOsc;

pub struct Voice {
    sample_rate: u32,
    instrument_id: usize,
    active: bool,
    note: f32,
    velocity: f32,
    // Dynamic per-note overrides from FX commands
    volume_override: Option<f32>,
    pan_override: Option<f32>,
    cutoff_override: Option<f32>,
    res_override: Option<f32>,
    shape_override: Option<u8>,
    timbre_override: Option<f32>,
    color_override: Option<f32>,
    chorus_override: Option<f32>,
    delay_override: Option<f32>,
    reverb_override: Option<f32>,
    beat_sync_override: Option<u16>,
    // Oscillators & sample player
    braids: MacroOscillator,
    braids_fifo: [i16; BLOCK_SIZE],
    braids_pos: usize,
    wavsynth: WavsynthOsc,
    sample_pos: f64,
    sample_dir: f64, // +1.0 or -1.0
    // Per-voice processing
    dc: DcBlocker,
    env: AhdEnv,
    svf: StereoSvf,
    mods: [ModRuntime; 2],
}

impl Voice {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate,
            instrument_id: 0,
            active: false,
            note: 60.0,
            velocity: 1.0,
            volume_override: None,
            pan_override: None,
            cutoff_override: None,
            res_override: None,
            shape_override: None,
            timbre_override: None,
            color_override: None,
            chorus_override: None,
            delay_override: None,
            reverb_override: None,
            beat_sync_override: None,
            braids: MacroOscillator::new(sample_rate),
            braids_fifo: [0; BLOCK_SIZE],
            braids_pos: BLOCK_SIZE,
            wavsynth: WavsynthOsc::default(),
            sample_pos: 0.0,
            sample_dir: 1.0,
            dc: DcBlocker::new(sample_rate, 15.0),
            env: AhdEnv::new(sample_rate),
            svf: StereoSvf::default(),
            mods: [ModRuntime::new(sample_rate), ModRuntime::new(sample_rate)],
        }
    }

    pub fn note_on(
        &mut self,
        project: &Project,
        instrument_id: u8,
        note: f32,
        velocity: f32,
        sample_offset: Option<u8>,
        reverse: Option<bool>,
        beat_sync_lines: Option<u16>,
    ) {
        let idx = (instrument_id as usize).min(project.instruments.len() - 1);
        let inst = &project.instruments[idx];
        if inst.kind == InstrumentKind::None {
            return;
        }
        self.instrument_id = idx;
        self.active = true;
        self.note = note;
        self.velocity = velocity.clamp(0.0, 1.0);

        // Reset FX overrides on fresh note
        self.volume_override = None;
        self.pan_override = None;
        self.cutoff_override = None;
        self.res_override = None;
        self.shape_override = None;
        self.timbre_override = None;
        self.color_override = None;
        self.chorus_override = None;
        self.delay_override = None;
        self.reverb_override = None;
        self.beat_sync_override = beat_sync_lines;

        self.env
            .trigger(inst.env_attack, inst.env_hold, inst.env_decay, self.sample_rate);
        for i in 0..2 {
            self.mods[i].trigger(inst.mods[i], self.sample_rate);
        }

        match inst.kind {
            InstrumentKind::Macrosynth => {
                self.braids.set_shape(inst.shape);
                self.braids.set_pitch_midi(self.effective_midi(inst, project.transpose));
                self.braids.set_parameters_u8(inst.timbre, inst.color);
                self.braids.strike();
                self.braids_pos = BLOCK_SIZE;
            }
            InstrumentKind::Wavsynth => {
                self.wavsynth.reset();
            }
            InstrumentKind::Sampler => {
                if let Some(slot) = inst.sample_slot {
                    if let Some(buf) = project.samples.get(slot as usize) {
                        let frames = buf.frames();
                        if frames > 0 {
                            let start_frac = if let Some(ofs) = sample_offset {
                                if inst.slices > 0 {
                                    ((ofs as usize) % (inst.slices as usize)) as f64
                                        / (inst.slices as f64)
                                } else {
                                    (ofs as f64) / 256.0
                                }
                            } else {
                                (inst.sample_start as f64) / 256.0
                            };

                            let is_rev = reverse.unwrap_or(inst.play_mode == SamplePlayMode::Reverse);
                            self.sample_dir = if is_rev { -1.0 } else { 1.0 };
                            if is_rev && sample_offset.is_none() {
                                self.sample_pos = (frames - 1) as f64;
                            } else {
                                self.sample_pos = (start_frac * frames as f64).clamp(0.0, (frames - 1) as f64);
                            }
                        }
                    }
                }
            }
            InstrumentKind::None => {}
        }
    }

    pub fn note_off(&mut self) {
        self.env.release();
    }

    pub fn set_pitch(&mut self, note: f32) {
        self.note = note;
    }

    pub fn set_volume(&mut self, v: f32) {
        self.volume_override = Some(v.clamp(0.0, 1.0));
    }

    pub fn set_pan(&mut self, p: f32) {
        self.pan_override = Some(p.clamp(0.0, 1.0));
    }

    pub fn set_cutoff(&mut self, c: f32) {
        self.cutoff_override = Some(c.clamp(0.0, 1.0));
    }

    pub fn set_resonance(&mut self, r: f32) {
        self.res_override = Some(r.clamp(0.0, 1.0));
    }

    pub fn set_shape(&mut self, s: u8) {
        self.shape_override = Some(s);
    }

    pub fn set_timbre(&mut self, t: f32) {
        self.timbre_override = Some(t.clamp(0.0, 1.0));
    }

    pub fn set_color(&mut self, c: f32) {
        self.color_override = Some(c.clamp(0.0, 1.0));
    }

    pub fn set_sends(&mut self, cho: Option<f32>, dly: Option<f32>, rvb: Option<f32>) {
        if let Some(v) = cho {
            self.chorus_override = Some(v.clamp(0.0, 1.0));
        }
        if let Some(v) = dly {
            self.delay_override = Some(v.clamp(0.0, 1.0));
        }
        if let Some(v) = rvb {
            self.reverb_override = Some(v.clamp(0.0, 1.0));
        }
    }

    pub fn set_attack(&mut self, project: &Project, attack: u8) {
        let inst = &project.instruments[self.instrument_id];
        self.env
            .trigger(attack, inst.env_hold, inst.env_decay, self.sample_rate);
    }

    pub fn set_decay(&mut self, project: &Project, decay: u8) {
        let inst = &project.instruments[self.instrument_id];
        self.env
            .trigger(inst.env_attack, inst.env_hold, decay, self.sample_rate);
    }

    pub fn strike(&mut self) {
        self.braids.strike();
    }

    pub fn sample_reverse(&mut self, mode: u8) {
        match mode {
            0 => self.sample_dir = -1.0,
            1 => self.sample_dir = 1.0,
            _ => self.sample_dir = -self.sample_dir,
        }
    }

    #[inline]
    fn effective_midi(&self, inst: &Instrument, global_transpose: i8) -> f32 {
        let g = if inst.transpose_enabled {
            global_transpose as f32
        } else {
            0.0
        };
        self.note + inst.transpose as f32 + g + (inst.fine_tune as f32) / 100.0
    }

    /// Renders one stereo frame, returning `(dry_l, dry_r, cho_l, cho_r, dly_l, dly_r, rvb_l, rvb_r)`.
    #[inline]
    pub fn next_frame(
        &mut self,
        project: &Project,
        bpm: f32,
        avg_ticks_per_line: f32,
        track_gain: f32,
    ) -> [f32; 8] {
        if !self.active || !self.env.is_active() {
            self.active = false;
            return [0.0; 8];
        }
        let inst = &project.instruments[self.instrument_id];
        if inst.kind == InstrumentKind::None {
            self.active = false;
            return [0.0; 8];
        }

        let sr_f = self.sample_rate as f32;
        let env_val = self.env.next();

        // Evaluate per-instrument modulators
        let mut mod_pitch = 0.0f32;
        let mut mod_vol = 0.0f32;
        let mut mod_cut = 0.0f32;
        let mut mod_res = 0.0f32;
        let mut mod_tmb = 0.0f32;
        let mut mod_clr = 0.0f32;
        let mut mod_pan = 0.0f32;

        for i in 0..2 {
            let cfg = inst.mods[i];
            let m = self.mods[i].next(cfg, sr_f);
            match cfg.dest {
                ModDest::Off => {}
                ModDest::Pitch => mod_pitch += m * 12.0,
                ModDest::Volume => mod_vol += m * 0.5,
                ModDest::Cutoff => mod_cut += m * 0.65,
                ModDest::Res => mod_res += m * 0.5,
                ModDest::Timbre => mod_tmb += m * 0.5,
                ModDest::Color => mod_clr += m * 0.5,
                ModDest::Pan => mod_pan += m * 0.5,
            }
        }

        let midi = (self.effective_midi(inst, project.transpose) + mod_pitch).clamp(0.0, 127.0);
        let shape = self.shape_override.unwrap_or(inst.shape);
        let timbre = (self.timbre_override.unwrap_or(inst.timbre as f32 / 255.0) + mod_tmb)
            .clamp(0.0, 1.0);
        let color =
            (self.color_override.unwrap_or(inst.color as f32 / 255.0) + mod_clr).clamp(0.0, 1.0);

        let (raw_l, raw_r) = match inst.kind {
            InstrumentKind::Macrosynth => {
                if self.braids_pos >= BLOCK_SIZE {
                    self.braids.set_shape(shape);
                    self.braids.set_pitch_midi(midi);
                    self.braids.set_parameters_norm(timbre, color);
                    self.braids.render_block(&mut self.braids_fifo);
                    self.braids_pos = 0;
                }
                let s = (self.braids_fifo[self.braids_pos] as f32) / 32768.0;
                self.braids_pos += 1;
                // DC blocker + default -6 dB headroom (Braids runs hot)
                let clean = self.dc.process(s) * 0.55;
                (clean, clean)
            }
            InstrumentKind::Wavsynth => {
                let freq = 440.0 * 2.0f32.powf((midi - 69.0) / 12.0);
                let s = self.wavsynth.next(shape, freq, timbre, color, sr_f);
                (s, s)
            }
            InstrumentKind::Sampler => {
                self.render_sampler_frame(project, inst, midi, bpm, avg_ticks_per_line)
            }
            InstrumentKind::None => (0.0, 0.0),
        };

        // Filter
        let cutoff =
            (self.cutoff_override.unwrap_or(inst.cutoff as f32 / 255.0) + mod_cut).clamp(0.0, 1.0);
        let res =
            (self.res_override.unwrap_or(inst.resonance as f32 / 255.0) + mod_res).clamp(0.0, 1.0);
        let (flt_l, flt_r) = self
            .svf
            .process(inst.filter_mode, cutoff, res, sr_f, raw_l, raw_r);

        // Volume & equal-power pan
        let inst_vol = (self.volume_override.unwrap_or(inst.volume as f32 / 255.0) + mod_vol)
            .clamp(0.0, 1.2);
        let gain = env_val * self.velocity * inst_vol * track_gain;
        let pan = (self.pan_override.unwrap_or(inst.pan as f32 / 255.0) + mod_pan).clamp(0.0, 1.0);
        let angle = pan * std::f32::consts::FRAC_PI_2;
        let pan_l = angle.cos() * std::f32::consts::SQRT_2;
        let pan_r = angle.sin() * std::f32::consts::SQRT_2;

        let sig_l = flt_l * gain * pan_l;
        let sig_r = flt_r * gain * pan_r;

        let dry = inst.dry as f32 / 255.0;
        let cho = self.chorus_override.unwrap_or(inst.chorus_send as f32 / 255.0);
        let dly = self.delay_override.unwrap_or(inst.delay_send as f32 / 255.0);
        let rvb = self.reverb_override.unwrap_or(inst.reverb_send as f32 / 255.0);

        [
            sig_l * dry,
            sig_r * dry,
            sig_l * cho,
            sig_r * cho,
            sig_l * dly,
            sig_r * dly,
            sig_l * rvb,
            sig_r * rvb,
        ]
    }

    #[inline]
    fn render_sampler_frame(
        &mut self,
        project: &Project,
        inst: &Instrument,
        midi: f32,
        bpm: f32,
        avg_ticks_per_line: f32,
    ) -> (f32, f32) {
        let Some(slot) = inst.sample_slot else {
            self.active = false;
            return (0.0, 0.0);
        };
        let Some(buf) = project.samples.get(slot as usize) else {
            self.active = false;
            return (0.0, 0.0);
        };
        let frames = buf.frames();
        if frames < 2 {
            self.active = false;
            return (0.0, 0.0);
        }

        // Compute playback step per output sample
        let pitch_ratio = 2.0f64.powf(((midi - inst.base_note as f32) / 12.0) as f64);
        let sync_lines = match self.beat_sync_override {
            Some(0) => None,
            Some(n) => Some(n),
            None => {
                if inst.beat_sync == BeatSyncMode::Repitch && inst.sync_lines > 0 {
                    Some(inst.sync_lines)
                } else {
                    None
                }
            }
        };

        let base_step = if let Some(lines) = sync_lines {
            Project::beat_sync_rate(frames, lines, bpm, avg_ticks_per_line, self.sample_rate) as f64
        } else {
            (buf.sample_rate as f64) / (self.sample_rate as f64)
        };
        let step = base_step * pitch_ratio * self.sample_dir;

        // Bounds check
        let pos = self.sample_pos;
        if pos < 0.0 || pos >= (frames - 1) as f64 {
            match inst.play_mode {
                SamplePlayMode::FwdLoop => {
                    self.sample_pos = pos.rem_euclid(frames as f64);
                }
                SamplePlayMode::PingPong => {
                    self.sample_dir = -self.sample_dir;
                    self.sample_pos = pos.clamp(0.0, (frames - 1) as f64);
                }
                SamplePlayMode::Forward | SamplePlayMode::Reverse => {
                    self.active = false;
                    return (0.0, 0.0);
                }
            }
        }

        // Linear interpolation
        let i0 = (self.sample_pos.floor() as usize).min(frames - 1);
        let i1 = (i0 + 1).min(frames - 1);
        let frac = (self.sample_pos - i0 as f64) as f32;
        let l = buf.data[i0 * 2] * (1.0 - frac) + buf.data[i1 * 2] * frac;
        let r = buf.data[i0 * 2 + 1] * (1.0 - frac) + buf.data[i1 * 2 + 1] * frac;

        self.sample_pos += step;
        (l, r)
    }
}
