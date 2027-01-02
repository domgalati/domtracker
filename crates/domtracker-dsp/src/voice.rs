//! Per-track stereo voice supporting Macrosynth (Braids and Plaits), Rings, Analog, Chiptune, and Renoise Beat-Sync Sampler.

use mutable_sys::{plaits_model, MacroOscillator, BLOCK_SIZE};
use domtracker_core::fx::OscParam;
use domtracker_core::model::{
    BeatSyncMode, EnvShape, Instrument, InstrumentKind, Jump, ModDest, Osc, OscWave, Project, SampleBuffer, SamplePlayMode,
    SliceShape,
};

use crate::analog::AnalogOscs;
use crate::chip::ChipOsc;
use crate::components::{DcBlocker, Envelope, ModRuntime, ModSetup, StereoFilter};
use crate::math::{exp2, sin_turns};
use crate::plaits::PlaitsOsc;
use crate::rings::RingsOsc;

/// The slice a sample last went to, if it has settings of its own.
#[derive(Clone, Copy)]
struct ShapedSlice {
    shape: SliceShape,
    start: f64,
    end: f64,
    /// Its pitch, as a change of speed.
    speed: f64,
    /// Played past its end and into the next one, so the fade is over.
    left: bool,
    /// Stopped at its end. The note carries on in silence, so `SLC` can still move it.
    resting: bool,
}

impl ShapedSlice {
    fn of(inst: &Instrument, jump: Option<Jump>, frames: usize) -> Option<Self> {
        let Some(Jump::Slice(i)) = jump else { return None };
        let shape = inst.slice_shape(i);
        if shape == SliceShape::default() {
            return None;
        }
        Some(Self {
            shape,
            start: inst.slice_frame(i, frames)?,
            end: inst.slice_end(i, frames)?,
            speed: 2.0f64.powf(shape.pitch as f64 / 12.0),
            left: false,
            resting: false,
        })
    }

    /// Where it starts from. Backwards, that's its end, unless it would play on into the last one.
    fn entry(&self, dir: f64) -> f64 {
        if dir < 0.0 && self.shape.stops() { (self.end - 1.0).max(self.start) } else { self.start }
    }

    fn contains(&self, pos: f64) -> bool {
        pos >= self.start && pos < self.end
    }

    fn gain_at(&self, pos: f64, dir: f64) -> f32 {
        if self.resting {
            return 0.0;
        }
        if self.left {
            return self.shape.volume as f32 / 128.0;
        }
        let through = (pos - self.start) / (self.end - self.start).max(1.0);
        self.shape.gain_at(if dir < 0.0 { 1.0 - through } else { through } as f32)
    }
}

/// What a sample was playing before a jump, fading out.
#[derive(Clone, Copy)]
struct Leaving {
    pos: f64,
    frames_left: u32,
    gain: f32,
    /// Its speed and direction, against those of where it went.
    speed: f64,
}

/// An Analog instrument's oscillators once commands have changed them, until the next note.
#[derive(Debug, Clone)]
struct OscSet {
    oscs: [Osc; 3],
    fm: [u8; 2],
    /// Where the levels and FM have got to, 0..255. They take a few ms, as a jump would click.
    levels: [f32; 3],
    depths: [f32; 2],
}

impl OscSet {
    fn of(inst: &Instrument) -> Self {
        let mut set = Self { oscs: inst.oscs, fm: inst.fm, levels: [0.0; 3], depths: [0.0; 2] };
        set.jump();
        set
    }

    fn jump(&mut self) {
        self.levels = self.oscs.map(|o| o.level as f32);
        self.depths = self.fm.map(|v| v as f32);
    }

    #[inline]
    fn glide(&mut self, sample_rate: f32) {
        let most = 255.0 / (0.005 * sample_rate);
        for (v, to) in self.levels.iter_mut().zip(self.oscs.map(|o| o.level as f32)) {
            *v += (to - *v).clamp(-most, most);
        }
        for (v, to) in self.depths.iter_mut().zip(self.fm.map(|v| v as f32)) {
            *v += (to - *v).clamp(-most, most);
        }
    }
}

/// What a note's frames have in common. Only events change any of it, and those come between blocks, so
/// it's worked out once for each rather than on every frame.
struct Setup<'a> {
    inst: &'a Instrument,
    sample: Option<SampleSetup<'a>>,
    mods: [ModSetup; 2],
    sample_rate: f32,
    midi: f32,
    shape: u8,
    timbre: f32,
    color: f32,
    harmonic: f32,
    cutoff: f32,
    res: f32,
    volume: f32,
    pan: f32,
    /// Analog's levels, from 0 to 255, and its FM.
    levels: [f32; 3],
    fm: [f32; 2],
    /// Analog's waves are bent by its settings.
    bent: bool,
}

struct SampleSetup<'a> {
    buf: &'a SampleBuffer,
    /// How far it moves a frame at its own pitch.
    step: f64,
    loop_range: (usize, usize),
    /// A forward loop's last frame blends into its first.
    joined: bool,
}

pub struct Voice {
    sample_rate: u32,
    instrument_id: usize,
    active: bool,
    note: f32,
    velocity: f32,
    /// How far the track moves the instrument's pan, from the mixer. 0 leaves it alone.
    pub track_pan: f32,
    // Dynamic per-note overrides from FX commands
    volume_override: Option<f32>,
    pan_override: Option<f32>,
    cutoff_override: Option<f32>,
    res_override: Option<f32>,
    shape_override: Option<u8>,
    timbre_override: Option<f32>,
    color_override: Option<f32>,
    harmonic_override: Option<f32>,
    osc_set: Option<OscSet>,
    /// Nothing of this note has been heard yet
    fresh: bool,
    /// A command has turned FM on, which stays true for the notes that run on from it
    fm_set: bool,
    chorus_override: Option<f32>,
    delay_override: Option<f32>,
    reverb_override: Option<f32>,
    beat_sync_override: Option<u16>,
    // Oscillators & sample player
    braids: MacroOscillator,
    braids_fifo: [i16; BLOCK_SIZE],
    braids_pos: usize,
    plaits: PlaitsOsc,
    chip: ChipOsc,
    analog: AnalogOscs,
    rings: RingsOsc,
    sample_pos: f64,
    sample_dir: f64, // +1.0 or -1.0
    leaving: Option<Leaving>,
    slice: Option<ShapedSlice>,
    /// The sample was last started or moved by a slice number.
    sliced: bool,
    // Per-voice processing
    dc: DcBlocker,
    env: Envelope,
    filter: StereoFilter,
    mods: [ModRuntime; 2],
    /// The last pitch, in octaves from the instrument's own, and the speed it comes to. Like the
    /// next, it's slow to work out and often stays the same.
    ratio: (f32, f64),
    /// The last pan, and how loud it makes each side.
    panned: (f32, [f32; 2]),
}

impl Voice {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate,
            instrument_id: 0,
            active: false,
            note: 60.0,
            velocity: 1.0,
            track_pan: 0.0,
            volume_override: None,
            pan_override: None,
            cutoff_override: None,
            res_override: None,
            shape_override: None,
            timbre_override: None,
            color_override: None,
            harmonic_override: None,
            osc_set: None,
            fresh: true,
            fm_set: false,
            chorus_override: None,
            delay_override: None,
            reverb_override: None,
            beat_sync_override: None,
            braids: MacroOscillator::new(sample_rate),
            braids_fifo: [0; BLOCK_SIZE],
            braids_pos: BLOCK_SIZE,
            plaits: PlaitsOsc::new(sample_rate),
            chip: ChipOsc::default(),
            analog: AnalogOscs::default(),
            rings: RingsOsc::new(sample_rate),
            sample_pos: 0.0,
            sample_dir: 1.0,
            leaving: None,
            slice: None,
            sliced: false,
            dc: DcBlocker::new(sample_rate, 15.0),
            env: Envelope::new(sample_rate),
            filter: StereoFilter::default(),
            mods: [ModRuntime::new(sample_rate), ModRuntime::new(sample_rate)],
            ratio: (0.0, 1.0),
            panned: (f32::NAN, [0.0; 2]),
        }
    }

    pub fn note_on(
        &mut self,
        project: &Project,
        instrument_id: u8,
        note: f32,
        velocity: f32,
        jump: Option<Jump>,
        reverse: Option<bool>,
        beat_sync_lines: Option<u16>,
    ) {
        let idx = (instrument_id as usize).min(project.instruments.len() - 1);
        let inst = &project.instruments[idx];
        if inst.kind == InstrumentKind::None {
            return;
        }
        let was = project.instruments[self.instrument_id].kind;
        let sounding = self.active && self.env.is_active();
        self.fm_set &= sounding && self.instrument_id == idx;
        let ringing = sounding && was == InstrumentKind::Rings;
        let plaits_sounding = sounding && was == InstrumentKind::Macrosynth;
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
        self.harmonic_override = None;
        self.osc_set = None;
        self.fresh = true;
        self.chorus_override = None;
        self.delay_override = None;
        self.reverb_override = None;
        self.beat_sync_override = beat_sync_lines;

        self.env.trigger(inst.env(), self.sample_rate);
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
                self.plaits.note(plaits_sounding);
            }
            InstrumentKind::Chiptune => {
                self.chip.reset(inst.shape);
            }
            InstrumentKind::Rings => self.rings.note(ringing),
            InstrumentKind::Analog => {} // runs on from the last note
            InstrumentKind::Sampler => {
                if let Some(slot) = inst.sample_slot {
                    if let Some(buf) = project.samples.get(slot as usize) {
                        let frames = buf.frames();
                        if frames > 0 {
                            self.slice = ShapedSlice::of(inst, jump, frames);
                            self.sliced = matches!(jump, Some(Jump::Slice(_)));
                            let jump = jump.and_then(|j| inst.jump_frame(j, frames));
                            let start =
                                jump.unwrap_or(inst.sample_start as f64 / 256.0 * frames as f64);
                            self.leaving = None;

                            let is_rev = reverse.unwrap_or(inst.play_mode == SamplePlayMode::Reverse);
                            self.sample_dir = if is_rev { -1.0 } else { 1.0 };
                            self.sample_dir *= self.slice_turn();
                            if let Some(s) = self.slice {
                                self.sample_pos = s.entry(self.sample_dir);
                            } else if is_rev && jump.is_none() {
                                self.sample_pos = (frames - 1) as f64;
                            } else {
                                self.sample_pos = start.clamp(0.0, (frames - 1) as f64);
                            }
                        }
                    }
                }
            }
            InstrumentKind::None => {}
        }
    }

    pub fn note_off(&mut self, project: &Project) {
        self.env.release();
        self.plaits.release();
        // With no fade to shape, leave the modulators alone rather than jolt the last few ms
        if project.instruments[self.instrument_id].env_release > 0 {
            for m in &mut self.mods {
                m.release();
            }
        }
    }

    /// Releases the note if it would otherwise hold. One that's already fading is left to ring, and a
    /// sample plays to its end, or to the end of its slice.
    pub fn let_go(&mut self, project: &Project) {
        self.stop_after_slice(project);
        if self.env.holds() && !self.sample_to_go(project) {
            self.note_off(project);
        }
    }

    /// Keeps a slice from playing on into the next one.
    fn stop_after_slice(&mut self, project: &Project) {
        let inst = &project.instruments[self.instrument_id];
        let Some(buf) = inst.sample_slot.and_then(|s| project.samples.get(s as usize)) else { return };
        if !self.sliced || inst.kind != InstrumentKind::Sampler {
            return;
        }
        if let Some(s) = self.slice.as_mut().filter(|s| !s.left) {
            s.shape.stop = true;
            return;
        }
        let frames = buf.frames();
        let here = (0..inst.slices).find_map(|i| {
            let (start, end) = (inst.slice_frame(i, frames)?, inst.slice_end(i, frames)?);
            (start..end).contains(&self.sample_pos).then_some((start, end))
        });
        if let Some((start, end)) = here {
            let (volume, speed) = self.slice.map_or((SliceShape::default().volume, 1.0), |s| (s.shape.volume, s.speed));
            let shape = SliceShape { stop: true, volume, ..SliceShape::default() };
            self.slice = Some(ShapedSlice { shape, start, end, speed, left: false, resting: false });
        }
    }

    /// Whether a sample is playing that comes to an end by itself.
    pub fn sample_to_go(&self, project: &Project) -> bool {
        let inst = &project.instruments[self.instrument_id];
        let one_shot = matches!(inst.play_mode, SamplePlayMode::Forward | SamplePlayMode::Reverse);
        let loaded = inst.kind == InstrumentKind::Sampler && inst.sample_slot.is_some();
        loaded && self.active && self.env.is_active() && match self.slice {
            Some(s) if s.shape.stops() => !s.resting,
            _ => one_shot,
        }
    }

    pub fn note_cut(&mut self) {
        self.env.cut();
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

    pub fn set_harmonic(&mut self, h: f32) {
        self.harmonic_override = Some(h.clamp(0.0, 1.0));
    }

    pub fn set_osc(&mut self, project: &Project, param: OscParam, which: usize, val: u8) {
        let inst = &project.instruments[self.instrument_id];
        if inst.kind != InstrumentKind::Analog {
            return;
        }
        let set = self.osc_set.get_or_insert_with(|| OscSet::of(inst));
        param.apply(which, val, &mut set.oscs, &mut set.fm);
        if self.fresh {
            set.jump();
        }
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
        self.env.trigger(EnvShape { attack, ..inst.env() }, self.sample_rate);
    }

    pub fn set_decay(&mut self, project: &Project, decay: u8) {
        let inst = &project.instruments[self.instrument_id];
        self.env.trigger(EnvShape { decay, ..inst.env() }, self.sample_rate);
    }

    pub fn strike(&mut self) {
        self.braids.strike();
        self.plaits.strike();
        self.rings.strike();
    }

    /// Moves a playing sample to another place. The note, its envelope and its effects carry on.
    pub fn sample_jump(&mut self, project: &Project, jump: Jump) {
        let inst = &project.instruments[self.instrument_id];
        if !self.active || inst.kind != InstrumentKind::Sampler {
            return;
        }
        let Some(buf) = inst.sample_slot.and_then(|s| project.samples.get(s as usize)) else {
            return;
        };
        let last = buf.frames().saturating_sub(1) as f64;
        if let Some(to) = inst.jump_frame(jump, buf.frames()) {
            let (old, turn) = (self.slice, self.slice_turn());
            self.slice = ShapedSlice::of(inst, Some(jump), buf.frames());
            self.sliced = matches!(jump, Jump::Slice(_));
            // Only the slice it leaves was turned round, not the note
            let turned = turn * self.slice_turn();
            let speed = |s: Option<ShapedSlice>| s.map_or(1.0, |s| s.speed);
            self.leaving = (!old.is_some_and(|s| s.resting)).then(|| Leaving {
                pos: self.sample_pos,
                frames_left: self.fade_frames(),
                gain: old.map_or(1.0, |s| s.gain_at(self.sample_pos, self.sample_dir)),
                speed: turned * speed(old) / speed(self.slice),
            });
            self.sample_dir *= turned;
            self.sample_pos = self.slice.map_or(to, |s| s.entry(self.sample_dir)).clamp(0.0, last);
        }
    }

    /// -1 while the slice turns the note's direction round.
    fn slice_turn(&self) -> f64 {
        if self.slice.is_some_and(|s| s.shape.reverse) { -1.0 } else { 1.0 }
    }

    /// Length of the fade out of the old place after a jump: 2 ms.
    fn fade_frames(&self) -> u32 {
        self.sample_rate / 500
    }

    pub fn sample_reverse(&mut self, mode: u8) {
        match mode {
            0 => self.sample_dir = -self.slice_turn(),
            1 => self.sample_dir = self.slice_turn(),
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

    /// How much of the track goes to the chorus, delay and reverb. Still answers once the note is
    /// over, as Freeze and loops can go on sounding after it.
    pub fn sends(&self, project: &Project) -> [f32; 3] {
        let inst = &project.instruments[self.instrument_id];
        [
            self.chorus_override.unwrap_or(inst.chorus_send as f32 / 255.0),
            self.delay_override.unwrap_or(inst.delay_send as f32 / 255.0),
            self.reverb_override.unwrap_or(inst.reverb_send as f32 / 255.0),
        ]
    }

    fn setup<'a>(&self, project: &'a Project, bpm: f32, avg_ticks_per_line: f32) -> Setup<'a> {
        let inst = &project.instruments[self.instrument_id];
        let sample_rate = self.sample_rate as f32;
        let part = |set: Option<f32>, v: u8| set.unwrap_or(v as f32 / 255.0);
        Setup {
            inst,
            sample: self.sample_setup(project, inst, bpm, avg_ticks_per_line),
            mods: inst.mods.map(|m| ModSetup::new(m, sample_rate)),
            sample_rate,
            midi: self.effective_midi(inst, project.transpose),
            shape: self.shape_override.unwrap_or(inst.shape),
            timbre: part(self.timbre_override, inst.timbre),
            color: part(self.color_override, inst.color),
            harmonic: part(self.harmonic_override, inst.harmonic),
            cutoff: part(self.cutoff_override, inst.cutoff),
            res: part(self.res_override, inst.resonance),
            volume: part(self.volume_override, inst.volume),
            // `PAN` is an exact place, so the track doesn't move it
            pan: self.pan_override.unwrap_or(inst.pan as f32 / 255.0 + self.track_pan),
            levels: inst.oscs.map(|o| o.level as f32),
            fm: inst.fm.map(|v| v as f32 / 255.0),
            bent: inst.fm != [0; 2] || inst.mods.iter().any(|m| m.dest == ModDest::Fm),
        }
    }

    fn sample_setup<'a>(&self, project: &'a Project, inst: &Instrument, bpm: f32, avg_ticks_per_line: f32) -> Option<SampleSetup<'a>> {
        if inst.kind != InstrumentKind::Sampler {
            return None;
        }
        let buf = project.samples.get(inst.sample_slot? as usize)?;
        let sync_lines = match self.beat_sync_override {
            None if inst.beat_sync == BeatSyncMode::Repitch => inst.sync_lines,
            set => set.unwrap_or(0),
        };
        let step = if sync_lines > 0 {
            Project::beat_sync_rate(buf.frames(), sync_lines, bpm, avg_ticks_per_line, self.sample_rate) as f64
        } else {
            (buf.sample_rate as f64) / (self.sample_rate as f64)
        };
        Some(SampleSetup {
            buf,
            step,
            loop_range: inst.loop_range(buf.frames()),
            joined: inst.play_mode == SamplePlayMode::FwdLoop && inst.has_loop_points(),
        })
    }

    /// Whether there's a note to hear. Once there isn't, there won't be until the next one.
    #[inline]
    fn is_sounding(&mut self) -> bool {
        self.active &= self.env.is_active();
        self.active
    }

    /// Renders one stereo frame, before the track's effects and `sends`.
    pub fn next_frame(&mut self, project: &Project, bpm: f32, avg_ticks_per_line: f32, track_gain: f32) -> [f32; 2] {
        let mut out = [[0.0; 2]];
        self.render(project, bpm, avg_ticks_per_line, track_gain, &mut out);
        out[0]
    }

    /// Renders a block of stereo frames, before the track's effects and `sends`. Says whether there
    /// was a note: if not, they're all silent.
    pub fn render(&mut self, project: &Project, bpm: f32, avg_ticks_per_line: f32, track_gain: f32, out: &mut [[f32; 2]]) -> bool {
        if !self.is_sounding() || project.instruments[self.instrument_id].kind == InstrumentKind::None {
            self.active = false;
            out.fill([0.0; 2]);
            return false;
        }
        let setup = self.setup(project, bpm, avg_ticks_per_line);
        for frame in out {
            *frame = if self.is_sounding() { self.frame(&setup, track_gain) } else { [0.0; 2] };
        }
        true
    }

    /// 2^`octaves`.
    #[inline]
    fn speed(&mut self, octaves: f32) -> f64 {
        if self.ratio.0 != octaves {
            self.ratio = (octaves, exp2(octaves as f64));
        }
        self.ratio.1
    }

    #[inline]
    fn frame(&mut self, setup: &Setup, track_gain: f32) -> [f32; 2] {
        let &Setup { inst, sample_rate: sr_f, shape, .. } = setup;
        let env_val = self.env.next();
        self.fresh = false;

        // Evaluate per-instrument modulators
        let mut mod_pitch = 0.0f32;
        let mut mod_vol = 0.0f32;
        let mut mod_cut = 0.0f32;
        let mut mod_res = 0.0f32;
        let mut mod_tmb = 0.0f32;
        let mut mod_clr = 0.0f32;
        let mut mod_pan = 0.0f32;
        let mut mod_fm = 0.0f32;

        for i in 0..2 {
            let m = self.mods[i].next(&setup.mods[i]);
            match inst.mods[i].dest {
                ModDest::Off => {}
                ModDest::Pitch => mod_pitch += m * 12.0,
                ModDest::Volume => mod_vol += m * 0.5,
                ModDest::Cutoff => mod_cut += m * 0.65,
                ModDest::Res => mod_res += m * 0.5,
                ModDest::Timbre => mod_tmb += m * 0.5,
                ModDest::Color => mod_clr += m * 0.5,
                ModDest::Pan => mod_pan += m * 0.5,
                // All the way, so an envelope can do it alone
                ModDest::Fm => mod_fm += m,
            }
        }

        let midi = (setup.midi + mod_pitch).clamp(0.0, 127.0);
        let timbre = (setup.timbre + mod_tmb).clamp(0.0, 1.0);
        let color = (setup.color + mod_clr).clamp(0.0, 1.0);

        let (raw_l, raw_r) = match inst.kind {
            InstrumentKind::Macrosynth => {
                if let Some(model) = plaits_model(shape) {
                    self.plaits.next(model, midi, [setup.harmonic, timbre, color])
                } else {
                    self.plaits.leave();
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
            }
            InstrumentKind::Rings => {
                let at = |v: u8| v as f32 / 255.0;
                self.rings.next(shape, midi, [timbre, color, at(inst.damp), at(inst.position)])
            }
            InstrumentKind::Analog => {
                let (mut oscs, mut levels, mut fm) = (inst.oscs, setup.levels, setup.fm);
                if let Some(set) = &mut self.osc_set {
                    set.glide(sr_f);
                    (oscs, levels, fm) = (set.oscs, set.levels, set.depths.map(|v| v / 255.0));
                }
                if let Some(wave) = self.shape_override {
                    oscs[0].wave = OscWave::from_index(wave);
                }
                let fm = [(fm[0] + mod_fm).clamp(0.0, 1.0), fm[1]];
                let s = self.analog.next_at(&oscs, levels, fm, midi, timbre, color, sr_f);
                // Bent waves can sit off-centre. This goes by the settings, not the amount of the
                // moment, as switching it mid-note would click
                if !setup.bent && !self.fm_set && fm != [0.0; 2] {
                    self.fm_set = true;
                    self.dc.start_at(s);
                }
                let s = if setup.bent || self.fm_set { self.dc.process(s) } else { s };
                (s, s)
            }
            InstrumentKind::Chiptune => {
                let freq = (440.0 * self.speed((midi - 69.0) / 12.0)) as f32;
                let s = self.chip.next(shape, freq, timbre, color, sr_f);
                // Narrow duties and stopped DPCM samples sit off-centre
                let clean = self.dc.process(s);
                (clean, clean)
            }
            InstrumentKind::Sampler => match &setup.sample {
                Some(sample) => self.render_sampler_frame(inst, sample, midi),
                None => {
                    self.active = false;
                    (0.0, 0.0)
                }
            },
            InstrumentKind::None => (0.0, 0.0),
        };

        // Filter
        let cutoff = (setup.cutoff + mod_cut).clamp(0.0, 1.0);
        let res = (setup.res + mod_res).clamp(0.0, 1.0);
        let (flt_l, flt_r) = self
            .filter
            .process(inst.filter_mode, cutoff, res, sr_f, raw_l, raw_r);

        // Volume & equal-power pan
        let inst_vol = (setup.volume + mod_vol).clamp(0.0, 1.2);
        let gain = env_val * self.velocity * inst_vol * track_gain;
        let pan = (setup.pan + mod_pan).clamp(0.0, 1.0);
        if self.panned.0 != pan {
            // Hard left to hard right is a quarter turn
            let turns = pan as f64 * 0.25;
            let sides = [sin_turns(turns + 0.25), sin_turns(turns)];
            self.panned = (pan, sides.map(|x| (x * std::f64::consts::SQRT_2) as f32));
        }
        let [pan_l, pan_r] = self.panned.1;

        [flt_l * gain * pan_l, flt_r * gain * pan_r]
    }

    /// How far playback moves through the sample per output frame. Negative in reverse.
    #[inline]
    fn sample_step(&mut self, inst: &Instrument, sample: &SampleSetup, midi: f32) -> f64 {
        let pitch_ratio = self.speed((midi - inst.base_note as f32) / 12.0);
        sample.step * pitch_ratio * self.slice.map_or(1.0, |s| s.speed) * self.sample_dir
    }

    /// Plays a sample from where it would be `ticks_in` ticks after `note_on`. Keeps the FX
    /// overrides of a voice already playing the same instrument.
    pub fn resume_sample(
        &mut self,
        project: &Project,
        instrument_id: u8,
        note: f32,
        velocity: f32,
        (jump, reverse, beat_sync): (Option<Jump>, Option<bool>, Option<u16>),
        (ticks_in, since_jump, bpm): (u32, u32, f32),
    ) {
        let kept = (self.active && self.instrument_id == instrument_id as usize).then_some((
            self.volume_override,
            self.pan_override,
            self.cutoff_override,
            self.res_override,
            self.chorus_override,
            self.delay_override,
            self.reverb_override,
        ));
        self.note_on(project, instrument_id, note, velocity, jump, reverse, beat_sync);
        if let Some(k) = kept {
            (
                self.volume_override,
                self.pan_override,
                self.cutoff_override,
                self.res_override,
                self.chorus_override,
                self.delay_override,
                self.reverb_override,
            ) = k;
        }

        let inst = &project.instruments[self.instrument_id];
        let avg_ticks = project.grooves[0].avg_ticks_per_line();
        let Some(sample) = self.sample_setup(project, inst, bpm, avg_ticks) else {
            return;
        };
        let tick = self.sample_rate as f64 * 60.0 / (bpm as f64 * 24.0);
        let midi = self.effective_midi(inst, project.transpose);
        let step = self.sample_step(inst, &sample, midi);
        self.sample_pos += step * since_jump as f64 * tick;
        self.env.skip(ticks_in as f64 * tick);
        if let Some(s) = &mut self.slice {
            if s.shape.stops() {
                return; // the next frame notices if it's over
            }
            s.left = !s.contains(self.sample_pos);
        }

        // It may have gone round the loop several times by now
        let (pos, turned) = fold_into_loop(inst, sample.buf.frames(), self.sample_pos, self.sample_dir);
        self.sample_pos = pos;
        if turned {
            self.sample_dir = -self.sample_dir;
        }
    }

    #[inline]
    fn render_sampler_frame(&mut self, inst: &Instrument, sample: &SampleSetup, midi: f32) -> (f32, f32) {
        let buf = sample.buf;
        let frames = buf.frames();
        if frames < 2 {
            self.active = false;
            return (0.0, 0.0);
        }

        let mut step = self.sample_step(inst, sample, midi);

        let dir = self.sample_dir;
        let mut gain = 1.0;
        let fade_frames = self.fade_frames() as f64;
        if let Some(s) = &mut self.slice {
            if !s.contains(self.sample_pos) {
                s.resting |= s.shape.stops();
                s.left = true;
            }
            gain = s.gain_at(self.sample_pos, dir);
            if s.shape.stops() {
                // It ends as gently as it would before a jump
                let to_go = if dir < 0.0 { self.sample_pos - s.start } else { s.end - self.sample_pos };
                gain *= (to_go / step.abs().max(1e-9) / fade_frames).clamp(0.0, 1.0) as f32;
            }
        }
        if self.slice.is_some_and(|s| s.resting) {
            return (0.0, 0.0);
        }
        if self.slice.is_some_and(|s| s.shape.stops()) {
            // Loops and the end of the sample are nothing to do with it
        } else if matches!(inst.play_mode, SamplePlayMode::Forward | SamplePlayMode::Reverse) {
            // Only the end being played towards counts: reversed samples start on the last frame
            let last = (frames - 1) as f64;
            if if dir < 0.0 { self.sample_pos < 0.0 } else { self.sample_pos >= last } {
                self.active = false;
                return (0.0, 0.0);
            }
        } else {
            let (pos, turned) = fold_into_loop(inst, frames, self.sample_pos, dir);
            self.sample_pos = pos;
            if turned {
                self.sample_dir = -dir;
                step = -step;
            }
        }

        let &SampleSetup { loop_range: (loop_start, loop_end), joined, .. } = sample;

        // Linear interpolation
        let read = |pos: f64| {
            let i0 = (pos.max(0.0) as usize).min(frames - 1);
            let i1 = if joined && i0 + 1 == loop_end { loop_start } else { (i0 + 1).min(frames - 1) };
            let frac = (pos - i0 as f64).clamp(0.0, 1.0) as f32;
            let at = |ch: usize| buf.data[i0 * 2 + ch] * (1.0 - frac) + buf.data[i1 * 2 + ch] * frac;
            (at(0), at(1))
        };
        let (mut l, mut r) = read(self.sample_pos);
        (l, r) = (l * gain, r * gain);
        if let Some(Leaving { pos: from, frames_left: left, gain, speed }) = self.leaving {
            // The old place fades out while the new one comes in four times as fast, so the
            // attack it lands on stays sharp
            let total = self.fade_frames();
            let out = left as f32 / total as f32;
            let new = ((total - left) as f32 * 4.0 / total as f32).min(1.0);
            // A short loop can come round again before the fade is over
            let at = if inst.has_loop_points() { fold_into_loop(inst, frames, from, dir * speed.signum()).0 } else { from };
            let ((ol, or), out) = (read(at), out * gain);
            (l, r) = (l * new + ol * out, r * new + or * out);
            self.leaving =
                (left > 1).then_some(Leaving { pos: from + step * speed, frames_left: left - 1, gain, speed });
        }

        self.sample_pos += step;
        (l, r)
    }
}

/// Where a looping sample really is once `pos` has run past the end of the loop it is playing
/// towards, and whether it has turned round. Outside the loop it plays on until it gets there, so
/// a forward sample is heard up to its loop, and a reversed one back to it.
#[inline]
fn fold_into_loop(inst: &Instrument, frames: usize, pos: f64, dir: f64) -> (f64, bool) {
    if frames < 2 {
        return (pos, false);
    }
    let (start, end) = inst.loop_range(frames);
    let (lo, hi) = (start as f64, (end - 1) as f64);
    let past = |far: f64| if dir < 0.0 { pos < lo } else { pos >= far };
    match inst.play_mode {
        SamplePlayMode::FwdLoop if past(end as f64) => {
            (lo + (pos - lo).rem_euclid((end - start) as f64), false)
        }
        SamplePlayMode::PingPong if past(hi) => {
            let len = hi - lo;
            let over = if dir < 0.0 { lo - pos } else { pos - hi } % (2.0 * len);
            match (over <= len, dir < 0.0) {
                (true, true) => (lo + over, true),
                (true, false) => (hi - over, true),
                // Far enough past to have turned at the other end too
                (false, true) => (hi - (over - len), false),
                (false, false) => (lo + (over - len), false),
            }
        }
        _ => (pos, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domtracker_core::io::create_demo_project;

    #[test]
    fn a_resumed_sample_matches_one_that_really_played() {
        const SR: u32 = 48000;
        const BPM: f32 = 125.0; // exactly 960 frames per tick
        let mut p = create_demo_project(SR);
        for (mode, points) in [
            (SamplePlayMode::Forward, (0, 0)),
            (SamplePlayMode::Forward, (30_000, 50_000)),
            (SamplePlayMode::Reverse, (0, 0)),
            (SamplePlayMode::FwdLoop, (0, 0)),
            (SamplePlayMode::FwdLoop, (30_000, 50_000)),
            (SamplePlayMode::FwdLoop, (1000, 1100)),
            (SamplePlayMode::PingPong, (0, 0)),
            (SamplePlayMode::PingPong, (30_000, 0)),
            (SamplePlayMode::PingPong, (1000, 1100)),
        ] {
            (p.instruments[3].loop_start, p.instruments[3].loop_end) = points;
            for decay in [0xFF, 0x80] {
                for ticks in [2u32, 30, 130, 250] {
                    p.instruments[3].play_mode = mode;
                    p.instruments[3].env_decay = decay;
                    let mut played = Voice::new(SR);
                    played.note_on(&p, 3, 60.0, 1.0, None, None, None);
                    for _ in 0..ticks * 960 {
                        played.next_frame(&p, BPM, 6.0, 1.0);
                    }
                    let mut resumed = Voice::new(SR);
                    resumed.resume_sample(&p, 3, 60.0, 1.0, (None, None, None), (ticks, ticks, BPM));
                    let what = format!("{mode:?} {points:?} decay {decay:X} after {ticks} ticks");
                    // One more frame lets a finished one-shot notice that it has ended
                    played.next_frame(&p, BPM, 6.0, 1.0);
                    resumed.next_frame(&p, BPM, 6.0, 1.0);
                    assert_eq!(played.active, resumed.active, "{what}");
                    if played.active {
                        let off = (played.sample_pos - resumed.sample_pos).abs();
                        assert!(off < 8.0, "{what}: {off} frames out");
                        assert_eq!(played.sample_dir, resumed.sample_dir, "{what}");
                        let (a, b) = (played.env.next(), resumed.env.next());
                        assert!((a - b).abs() < 0.01, "{what}: envelope {a} vs {b}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_track_moves_its_instruments_but_not_an_exact_pan() {
        let mut p = create_demo_project(48000);
        let sides = |p: &Project, track: f32, fx: Option<f32>| {
            let mut v = Voice::new(48000);
            v.note_on(p, 3, 60.0, 1.0, None, None, None);
            v.track_pan = track;
            fx.into_iter().for_each(|x| v.set_pan(x));
            (0..4800).fold((0.0f32, 0.0f32), |(l, r), _| {
                let f = v.next_frame(p, 125.0, 6.0, 1.0);
                (l + f[0].abs(), r + f[1].abs())
            })
        };
        p.instruments[3].pan = 0x40;
        let instrument = sides(&p, 0.0, None);
        assert!(instrument.0 > instrument.1 * 1.5);
        // To the centre and out the other side, and never past the end
        let (l, r) = sides(&p, 64.0 / 255.0, None);
        assert!((l / r - 1.0).abs() < 0.05, "{l} {r}");
        let (l, r) = sides(&p, 127.0 / 255.0, None);
        assert!(r > l * 1.5, "{l} {r}");
        assert!(sides(&p, -0.5, None).1 < 0.001);
        assert_eq!(sides(&p, 0.3, Some(0.2)), sides(&p, 0.0, Some(0.2)));
    }

    #[test]
    fn reversed_samples_are_heard() {
        let mut p = create_demo_project(48000);
        for (mode, rev_fx) in [
            (SamplePlayMode::Reverse, None),
            (SamplePlayMode::Forward, Some(true)),
            (SamplePlayMode::FwdLoop, Some(true)),
            (SamplePlayMode::PingPong, Some(true)),
        ] {
            p.instruments[3].play_mode = mode;
            let mut v = Voice::new(48000);
            v.note_on(&p, 3, 60.0, 1.0, None, rev_fx, None);
            let start = v.sample_pos;
            let peak = (0..48000)
                .map(|_| v.next_frame(&p, 125.0, 6.0, 1.0)[0].abs())
                .fold(0.0f32, f32::max);
            assert!(peak > 0.05, "{mode:?}: peak {peak}");
            assert!(v.sample_pos < start - 40000.0, "{mode:?} did not run backwards");
        }
    }

    #[test]
    fn a_resumed_ping_pong_sample_has_turned_round_at_each_end() {
        let mut p = create_demo_project(48000);
        p.instruments[3].play_mode = SamplePlayMode::PingPong;
        let last = (p.samples[0].frames() - 1) as f64;
        // The break is synced to 96 ticks, so it turns round at 96 and again at 192
        for (ticks, at, dir) in [(24, 0.25, 1.0), (120, 0.75, -1.0), (216, 0.25, 1.0)] {
            let mut v = Voice::new(48000);
            v.resume_sample(&p, 3, 60.0, 1.0, (None, None, None), (ticks, ticks, 125.0));
            assert!((v.sample_pos / last - at).abs() < 0.001, "{ticks}: {}", v.sample_pos / last);
            assert_eq!(v.sample_dir, dir, "{ticks}");
        }
    }

    /// The demo project, with instrument 3 looping part of a steady tone of 100 frames a cycle.
    fn looped_tone(mode: SamplePlayMode, start: u32, end: u32) -> Project {
        let mut p = create_demo_project(48000);
        let tone: Vec<f32> =
            (0..20_000).map(|i| (i as f32 * std::f32::consts::TAU / 100.0).sin() * 0.5).collect();
        p.samples[0] = SampleBuffer::from_mono("TONE", 48000, &tone);
        let inst = &mut p.instruments[3];
        inst.beat_sync = BeatSyncMode::Off;
        (inst.play_mode, inst.loop_start, inst.loop_end) = (mode, start, end);
        p
    }

    #[test]
    fn a_short_loop_holds_after_the_attack_without_clicks() {
        // One cycle, and pitches that land between frames. Ping-pong turns at the tone's peaks
        for (mode, start, end) in
            [(SamplePlayMode::FwdLoop, 5000, 5100), (SamplePlayMode::PingPong, 5025, 5076)]
        {
            for note in [60.0, 60.37, 67.0] {
                let p = looped_tone(mode, start, end);
                let mut v = Voice::new(48000);
                v.note_on(&p, 3, note, 1.0, None, None, None);
                let mut heard = Vec::new();
                for i in 0..48_000 {
                    heard.push(v.next_frame(&p, 125.0, 6.0, 1.0)[0]);
                    if i < 3000 {
                        assert!(v.sample_pos < 5000.0, "the attack comes first");
                    } else if i > 6000 {
                        let step = 2.0;
                        let range = start as f64 - step..end as f64 + step;
                        assert!(range.contains(&v.sample_pos), "{mode:?}: {}", v.sample_pos);
                    }
                }
                let steepest = |x: &[f32]| x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
                let (attack, held) = (steepest(&heard[1000..3000]), steepest(&heard[6000..]));
                assert!(held < attack * 1.05, "{mode:?} {note}: {held} against {attack}");
                assert!(held > attack * 0.9, "{mode:?} {note} is still sounding");
            }
        }
    }

    #[test]
    fn reversed_samples_play_back_to_the_loop_and_stay_there() {
        for mode in [SamplePlayMode::FwdLoop, SamplePlayMode::PingPong] {
            let p = looped_tone(mode, 5000, 5100);
            let mut v = Voice::new(48000);
            v.note_on(&p, 3, 60.0, 1.0, None, Some(true), None);
            assert_eq!(v.sample_pos, 19_999.0);
            for _ in 0..10_000 {
                v.next_frame(&p, 125.0, 6.0, 1.0);
            }
            assert_eq!(v.sample_pos, 9_999.0, "{mode:?}");
            for _ in 0..10_000 {
                v.next_frame(&p, 125.0, 6.0, 1.0);
            }
            assert!((4999.0..=5100.0).contains(&v.sample_pos), "{mode:?}: {}", v.sample_pos);
        }
    }

    #[test]
    fn jumps_past_the_loop_land_in_it() {
        let mut p = looped_tone(SamplePlayMode::FwdLoop, 5000, 5100);
        let mut v = Voice::new(48000);
        v.note_on(&p, 3, 60.0, 1.0, Some(Jump::Offset(0x80)), None, None);
        v.next_frame(&p, 125.0, 6.0, 1.0);
        assert_eq!(v.sample_pos, 5001.0);
        // One before it plays up to it
        v.sample_jump(&p, Jump::Offset(0x20));
        assert_eq!(v.sample_pos, 2500.0);
        // However short the loop and high the note, it stays inside
        for mode in [SamplePlayMode::FwdLoop, SamplePlayMode::PingPong] {
            (p.instruments[3].play_mode, p.instruments[3].loop_end) = (mode, 5002);
            v.note_on(&p, 3, 127.0, 1.0, None, None, None);
            for _ in 0..2000 {
                v.next_frame(&p, 125.0, 6.0, 1.0);
                let (at, _) = fold_into_loop(&p.instruments[3], 20_000, v.sample_pos, v.sample_dir);
                assert!(at < 5002.0);
            }
            assert!(v.active);
        }
    }

    #[test]
    fn loop_points_that_do_not_fit_loop_the_whole_sample() {
        let mut inst = Instrument::default();
        for (start, end, range) in [
            (0, 0, (0, 1000)),
            (100, 0, (100, 1000)),
            (100, 200, (100, 200)),
            (100, 5000, (100, 1000)),
            (0, 1, (0, 1000)),
            (200, 100, (0, 1000)),
            (5000, 0, (0, 1000)),
            (u32::MAX, u32::MAX, (0, 1000)),
        ] {
            (inst.loop_start, inst.loop_end) = (start, end);
            assert_eq!(inst.loop_range(1000), range, "{start} {end}");
        }
    }

    /// A steady tone in four slices of 5000 frames, slice 1 with the given settings.
    fn shaped_tone(shape: SliceShape) -> Project {
        let mut p = looped_tone(SamplePlayMode::Forward, 0, 0);
        p.instruments[3].env_decay = 0xFF;
        p.instruments[3].set_equal_slices(4);
        p.instruments[3].set_slice_shape(1, shape);
        p
    }

    fn peak(v: &mut Voice, p: &Project, n: usize) -> f32 {
        (0..n).map(|_| v.next_frame(p, 125.0, 6.0, 1.0)[0].abs()).fold(0.0, f32::max)
    }

    #[test]
    fn a_slice_that_stops_goes_quiet_until_the_next_jump() {
        for mode in [SamplePlayMode::Forward, SamplePlayMode::FwdLoop, SamplePlayMode::PingPong] {
            for (shape, rev) in [
                (SliceShape { stop: true, ..Default::default() }, None),
                (SliceShape { stop: true, ..Default::default() }, Some(true)),
                (SliceShape { reverse: true, ..Default::default() }, None),
                (SliceShape { reverse: true, ..Default::default() }, Some(true)),
            ] {
                let what = format!("{mode:?} {shape:?} {rev:?}");
                let mut p = shaped_tone(shape);
                p.instruments[3].play_mode = mode;
                let mut v = Voice::new(48000);
                v.note_on(&p, 3, 60.0, 1.0, Some(Jump::Slice(1)), rev, None);
                let back = shape.reverse != rev.unwrap_or(false);
                assert_eq!(v.sample_pos, if back { 9999.0 } else { 5000.0 }, "{what}");
                let mut heard = Vec::new();
                for _ in 0..4998 {
                    assert!((5000.0..10_000.0).contains(&v.sample_pos), "{what}: {}", v.sample_pos);
                    heard.push(v.next_frame(&p, 125.0, 6.0, 1.0)[0]);
                }
                assert!(heard[4998 - 5..].iter().all(|x| x.abs() < 0.05), "{what} ends without a click");
                peak(&mut v, &p, 200);
                assert_eq!(peak(&mut v, &p, 2000), 0.0, "{what}");
                // The note is still there to move, in its own direction
                v.sample_jump(&p, Jump::Slice(2));
                assert_eq!((v.sample_pos, v.sample_dir), (10_000.0, if rev == Some(true) { -1.0 } else { 1.0 }));
                assert!(peak(&mut v, &p, 1000) > 0.1, "{what}");
            }
        }
    }

    #[test]
    fn volume_and_pitch_carry_on_into_the_next_slice_until_a_jump() {
        let p = shaped_tone(SliceShape { volume: 0x40, pitch: 12, ..Default::default() });
        let plain = shaped_tone(SliceShape::default());
        let (mut v, mut w) = (Voice::new(48000), Voice::new(48000));
        v.note_on(&p, 3, 60.0, 1.0, Some(Jump::Slice(1)), None, None);
        w.note_on(&plain, 3, 60.0, 1.0, Some(Jump::Slice(1)), None, None);
        let (a, b) = (peak(&mut v, &p, 2000), peak(&mut w, &plain, 2000));
        assert!((a / b - 0.5).abs() < 0.05, "{a} {b}");
        assert_eq!((v.sample_pos, w.sample_pos), (9000.0, 7000.0));
        peak(&mut v, &p, 1000);
        assert_eq!(v.sample_pos, 11_000.0);
        assert!((peak(&mut v, &p, 1000) / b - 0.5).abs() < 0.05);
        for jump in [Jump::Slice(0), Jump::Offset(0)] {
            v.sample_jump(&p, Jump::Slice(1));
            v.sample_jump(&p, jump);
            assert_eq!(v.sample_pos, 0.0);
            peak(&mut v, &p, 1000);
            assert_eq!(v.sample_pos, 1000.0, "{jump:?} plays as recorded");
            assert!((peak(&mut v, &p, 1000) / b - 1.0).abs() < 0.05, "{jump:?}");
        }
    }

    #[test]
    fn slices_fade_in_and_out_the_way_they_are_heard() {
        for (fade, reverse) in [(0x7F, false), (0x7F, true), (-0x7F, false), (-0x7F, true)] {
            let p = shaped_tone(SliceShape { fade, reverse, ..Default::default() });
            let mut v = Voice::new(48000);
            v.note_on(&p, 3, 60.0, 1.0, Some(Jump::Slice(1)), None, None);
            let first = peak(&mut v, &p, 1000);
            peak(&mut v, &p, 2750);
            let last = peak(&mut v, &p, 1000);
            assert!(if fade > 0 { first > last * 3.0 } else { last > first * 3.0 }, "{fade} {reverse}: {first} {last}");
        }
    }

    #[test]
    fn a_resumed_slice_matches_one_that_really_played() {
        // 960 frames a tick, so the slice is over after 5.2
        for shape in [
            SliceShape { stop: true, ..Default::default() },
            SliceShape { reverse: true, pitch: -5, ..Default::default() },
            SliceShape { fade: -0x60, volume: 0xC0, ..Default::default() },
        ] {
            let p = shaped_tone(shape);
            for ticks in [2, 4, 9] {
                let (mut a, mut b) = (Voice::new(48000), Voice::new(48000));
                let jump = Some(Jump::Slice(1));
                a.note_on(&p, 3, 60.0, 1.0, jump, None, None);
                peak(&mut a, &p, ticks as usize * 960);
                b.resume_sample(&p, 3, 60.0, 1.0, (jump, None, None), (ticks, ticks, 125.0));
                let (x, y) = (peak(&mut a, &p, 300), peak(&mut b, &p, 300));
                assert!((x - y).abs() < 0.02, "{shape:?} after {ticks}: {x} {y}");
            }
        }
    }

    #[test]
    fn jumps_between_shaped_slices_do_not_click() {
        let mut p = shaped_tone(SliceShape { reverse: true, volume: 0xC0, pitch: 7, ..Default::default() });
        p.instruments[3].set_slice_shape(2, SliceShape { volume: 0x20, pitch: -12, ..Default::default() });
        let mut v = Voice::new(48000);
        v.note_on(&p, 3, 60.0, 1.0, Some(Jump::Slice(0)), None, None);
        let mut heard = Vec::new();
        for slice in [1, 2, 1, 0, 2] {
            heard.extend((0..1013).map(|_| v.next_frame(&p, 125.0, 6.0, 1.0)[0]));
            v.sample_jump(&p, Jump::Slice(slice));
        }
        let steepest = heard.windows(2).skip(100).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(steepest < 0.08, "{steepest}");
    }

    #[test]
    fn a_jump_moves_the_sample_without_a_click_or_a_new_note() {
        const SR: u32 = 48000;
        let mut p = create_demo_project(SR);
        // A steady tone, so any click stands out
        let tone: Vec<f32> = (0..96_000).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        p.samples[0] = SampleBuffer::from_mono("TONE", SR, &tone);
        let inst = &mut p.instruments[3];
        inst.beat_sync = BeatSyncMode::Off;
        inst.env_decay = 0x80;
        inst.set_slice_starts(vec![0, 30_011, 70_003]);

        let run = |v: &mut Voice, n: usize| -> Vec<f32> {
            (0..n).map(|_| v.next_frame(&p, 125.0, 6.0, 1.0)[0]).collect()
        };
        let (mut plain, mut jumped) = (Voice::new(SR), Voice::new(SR));
        let mut heard = [Vec::new(), Vec::new()];
        for (v, out) in [&mut plain, &mut jumped].into_iter().zip(&mut heard) {
            v.note_on(&p, 3, 60.0, 1.0, None, None, None);
            v.set_pan(0.0);
            out.extend(run(v, 4000));
        }
        jumped.sample_jump(&p, Jump::Slice(1));
        assert_eq!(jumped.sample_pos, 30_011.0);
        heard[0].extend(run(&mut plain, 1000));
        heard[1].extend(run(&mut jumped, 1000));
        let [a, b] = heard.map(|x| {
            x.windows(2).skip(100).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
        });
        assert!(b < a * 3.0, "steepest step {b}, against {a} without the jump");
        assert_eq!(jumped.pan_override, Some(0.0), "effects carry on");
        assert_eq!(plain.env.next(), jumped.env.next(), "and so does the envelope");

        // Halfway; then nowhere, with slices off or once the sample has stopped
        jumped.sample_jump(&p, Jump::Offset(0x80));
        assert_eq!(jumped.sample_pos, 48_000.0);
        p.instruments[3].set_equal_slices(0);
        jumped.sample_jump(&p, Jump::Slice(1));
        jumped.active = false;
        jumped.sample_jump(&p, Jump::Offset(0));
        assert_eq!(jumped.sample_pos, 48_000.0);
    }
}
