//! Sample-accurate LSDJ/M8/Renoise tracker sequencer engine.

use crate::fx::{FxCmd, FxSlot};
use crate::model::{
    Project, CHAIN_STEPS, EMPTY_U8, FX_COLS, NOTE_OFF, PHRASE_STEPS, SONG_ROWS, TABLE_STEPS,
    TRACK_COUNT,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayMode {
    Stopped,
    Song,
    Chain { track: usize, chain: u8 },
    Phrase { track: usize, phrase: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SeqEvent {
    NoteOn {
        track: usize,
        instrument: u8,
        note: f32,
        velocity: f32,
        sample_offset: Option<u8>,
        reverse: Option<bool>,
        beat_sync_lines: Option<u16>,
    },
    NoteOff {
        track: usize,
    },
    SetPitch {
        track: usize,
        note: f32,
    },
    SetVolume {
        track: usize,
        volume: f32,
    },
    SetPan {
        track: usize,
        pan: f32,
    },
    SetCutoff {
        track: usize,
        cutoff: f32,
    },
    SetResonance {
        track: usize,
        res: f32,
    },
    SetShape {
        track: usize,
        shape: u8,
    },
    SetTimbre {
        track: usize,
        timbre: f32,
    },
    SetColor {
        track: usize,
        color: f32,
    },
    SetSends {
        track: usize,
        chorus: Option<f32>,
        delay: Option<f32>,
        reverb: Option<f32>,
    },
    SetAttack {
        track: usize,
        attack: u8,
    },
    SetDecay {
        track: usize,
        decay: u8,
    },
    Strike {
        track: usize,
    },
    SampleReverse {
        track: usize,
        mode: u8, // 0=rev, 1=fwd, 2=toggle
    },
    RollerFx {
        track: usize,
        cmd: FxCmd,
        val: u8,
    },
}

#[derive(Debug, Clone, Copy, Default)]
pub struct TrackPlayhead {
    pub active: bool,
    pub song_row: usize,
    pub chain: u8,
    pub chain_row: usize,
    pub phrase: u8,
    pub phrase_row: usize,
    pub table: u8,
    pub table_row: usize,
    pub groove: u8,
    pub groove_step: usize,
    pub tick_in_step: u8,
    pub ticks_for_step: u8,
}

#[derive(Debug, Clone)]
struct TrackRuntime {
    head: TrackPlayhead,
    current_instrument: u8,
    base_note: f32,
    current_note: f32,
    target_note: f32,
    velocity: f32,
    volume: f32,
    cutoff: f32,
    timbre: f32,
    color: f32,
    // Per-step / per-tick Renoise-style FX state
    arp_x: i8,
    arp_y: i8,
    arp_phase: u8,
    slide_per_tick: f32,
    porta_speed: f32,
    vib_speed: u8,
    vib_depth: u8,
    vib_phase: f32,
    vol_slide_per_tick: f32,
    flt_slide_per_tick: f32,
    tmb_slide_per_tick: f32,
    clr_slide_per_tick: f32,
    kill_tick: Option<u8>,
    delay_tick: Option<u8>,
    delayed_note: Option<(u8, u8, f32, Option<u8>, Option<bool>, Option<u16>)>,
    retrig_interval: u8,
    retrig_vol_mode: u8,
    retrig_count: u8,
    table_divider: u8,
    table_tick_accum: u8,
    table_transpose: i8,
}

impl Default for TrackRuntime {
    fn default() -> Self {
        Self {
            head: TrackPlayhead {
                chain: EMPTY_U8,
                phrase: EMPTY_U8,
                table: EMPTY_U8,
                ticks_for_step: 6,
                ..Default::default()
            },
            current_instrument: 0,
            base_note: 60.0,
            current_note: 60.0,
            target_note: 60.0,
            velocity: 1.0,
            volume: 1.0,
            cutoff: 1.0,
            timbre: 0.5,
            color: 0.5,
            arp_x: 0,
            arp_y: 0,
            arp_phase: 0,
            slide_per_tick: 0.0,
            porta_speed: 0.0,
            vib_speed: 0,
            vib_depth: 0,
            vib_phase: 0.0,
            vol_slide_per_tick: 0.0,
            flt_slide_per_tick: 0.0,
            tmb_slide_per_tick: 0.0,
            clr_slide_per_tick: 0.0,
            kill_tick: None,
            delay_tick: None,
            delayed_note: None,
            retrig_interval: 0,
            retrig_vol_mode: 0,
            retrig_count: 0,
            table_divider: 1,
            table_tick_accum: 0,
            table_transpose: 0,
        }
    }
}

pub struct Sequencer {
    pub mode: PlayMode,
    pub sample_rate: u32,
    pub bpm: f32,
    sample_accum: f64,
    tracks: [TrackRuntime; TRACK_COUNT],
    rng_state: u64,
    pub global_tick: u64,
}

impl Sequencer {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            mode: PlayMode::Stopped,
            sample_rate,
            bpm: 128.0,
            sample_accum: 0.0,
            tracks: std::array::from_fn(|_| TrackRuntime::default()),
            rng_state: 0xD0A7_CAFE_1337_5EED,
            global_tick: 0,
        }
    }

    pub fn set_seed(&mut self, seed: u64) {
        self.rng_state = if seed == 0 { 1 } else { seed };
    }

    fn next_rand_u8(&mut self) -> u8 {
        // xorshift64*
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        ((x.wrapping_mul(0x2545F4914F6CDD1D)) >> 56) as u8
    }

    pub fn playhead(&self, track: usize) -> TrackPlayhead {
        self.tracks[track].head
    }

    pub fn playheads(&self) -> [TrackPlayhead; TRACK_COUNT] {
        std::array::from_fn(|t| self.tracks[t].head)
    }

    pub fn stop(&mut self, out: &mut Vec<SeqEvent>) {
        self.mode = PlayMode::Stopped;
        for (t, tr) in self.tracks.iter_mut().enumerate() {
            tr.head.active = false;
            out.push(SeqEvent::NoteOff { track: t });
        }
    }

    pub fn start_song(&mut self, project: &Project, start_row: usize, out: &mut Vec<SeqEvent>) {
        self.bpm = project.bpm.clamp(40.0, 300.0);
        self.mode = PlayMode::Song;
        self.sample_accum = 0.0;
        self.global_tick = 0;

        for t in 0..TRACK_COUNT {
            self.tracks[t] = TrackRuntime::default();
            let chain_id = project.song[start_row.min(SONG_ROWS - 1)][t];
            if chain_id != EMPTY_U8 && (chain_id as usize) < project.chains.len() {
                let phrase_id = project.chains[chain_id as usize].rows[0].phrase;
                if phrase_id != EMPTY_U8 {
                    let tr = &mut self.tracks[t];
                    tr.head.active = true;
                    tr.head.song_row = start_row.min(SONG_ROWS - 1);
                    tr.head.chain = chain_id;
                    tr.head.chain_row = 0;
                    tr.head.phrase = phrase_id;
                    tr.head.phrase_row = 0;
                    tr.head.tick_in_step = 0;
                    tr.head.ticks_for_step = project.grooves[0].ticks_at(0);
                }
            }
        }
        self.process_tick(project, out);
    }

    pub fn start_phrase(
        &mut self,
        project: &Project,
        track: usize,
        phrase: u8,
        out: &mut Vec<SeqEvent>,
    ) {
        self.bpm = project.bpm.clamp(40.0, 300.0);
        self.mode = PlayMode::Phrase { track, phrase };
        self.sample_accum = 0.0;
        self.global_tick = 0;
        for t in 0..TRACK_COUNT {
            self.tracks[t] = TrackRuntime::default();
        }
        let tr = &mut self.tracks[track];
        tr.head.active = true;
        tr.head.phrase = phrase;
        tr.head.phrase_row = 0;
        tr.head.tick_in_step = 0;
        tr.head.ticks_for_step = project.grooves[0].ticks_at(0);
        self.process_tick(project, out);
    }

    /// Advances the sequencer by `frames` audio samples, emitting exact tick events.
    /// Returns the number of ticks processed in this slice.
    pub fn advance_frames(
        &mut self,
        project: &Project,
        frames: usize,
        out: &mut Vec<SeqEvent>,
    ) -> usize {
        if self.mode == PlayMode::Stopped {
            return 0;
        }
        let mut ticks = 0;
        self.sample_accum += frames as f64;
        loop {
            let frames_per_tick = (self.sample_rate as f64) * 60.0 / (self.bpm as f64 * 24.0);
            if self.sample_accum < frames_per_tick {
                break;
            }
            self.sample_accum -= frames_per_tick;
            self.advance_one_tick(project, out);
            ticks += 1;
        }
        ticks
    }

    fn advance_one_tick(&mut self, project: &Project, out: &mut Vec<SeqEvent>) {
        self.global_tick += 1;
        for t in 0..TRACK_COUNT {
            if !self.tracks[t].head.active {
                continue;
            }
            self.tracks[t].head.tick_in_step += 1;
            if self.tracks[t].head.tick_in_step >= self.tracks[t].head.ticks_for_step {
                self.tracks[t].head.tick_in_step = 0;
                self.advance_step(project, t);
            }
        }
        self.process_tick(project, out);
    }

    fn advance_step(&mut self, project: &Project, t: usize) {
        let tr = &mut self.tracks[t];
        tr.head.groove_step = tr.head.groove_step.wrapping_add(1);
        let g = (tr.head.groove as usize).min(project.grooves.len() - 1);
        tr.head.ticks_for_step = project.grooves[g].ticks_at(tr.head.groove_step);

        tr.head.phrase_row += 1;
        if tr.head.phrase_row < PHRASE_STEPS {
            return;
        }
        tr.head.phrase_row = 0;

        match self.mode {
            PlayMode::Phrase { .. } => {
                // Loop current phrase
            }
            PlayMode::Chain { chain, .. } => {
                let c = &project.chains[chain as usize];
                let len = c.active_len().max(1);
                tr.head.chain_row = (tr.head.chain_row + 1) % len;
                tr.head.phrase = c.rows[tr.head.chain_row].phrase;
            }
            PlayMode::Song => {
                let c_idx = tr.head.chain as usize;
                if c_idx < project.chains.len() {
                    let next_cr = tr.head.chain_row + 1;
                    if next_cr < CHAIN_STEPS
                        && project.chains[c_idx].rows[next_cr].phrase != EMPTY_U8
                    {
                        tr.head.chain_row = next_cr;
                        tr.head.phrase = project.chains[c_idx].rows[next_cr].phrase;
                        return;
                    }
                }
                // Advance to next song row on this track; wrap to top of contiguous block
                let mut next_sr = tr.head.song_row + 1;
                if next_sr >= SONG_ROWS || project.song[next_sr][t] == EMPTY_U8 {
                    // Walk back to start of contiguous song block for this track
                    let mut start = tr.head.song_row;
                    while start > 0 && project.song[start - 1][t] != EMPTY_U8 {
                        start -= 1;
                    }
                    next_sr = start;
                }
                let next_chain = project.song[next_sr][t];
                if next_chain == EMPTY_U8 {
                    tr.head.active = false;
                } else {
                    tr.head.song_row = next_sr;
                    tr.head.chain = next_chain;
                    tr.head.chain_row = 0;
                    tr.head.phrase = project.chains[next_chain as usize].rows[0].phrase;
                }
            }
            PlayMode::Stopped => {}
        }
    }

    fn process_tick(&mut self, project: &Project, out: &mut Vec<SeqEvent>) {
        for t in 0..TRACK_COUNT {
            if !self.tracks[t].head.active {
                continue;
            }
            let tick = self.tracks[t].head.tick_in_step;
            if tick == 0 {
                self.process_step_start(project, t, out);
            }
            self.process_continuous_tick(project, t, tick, out);
        }
    }

    fn process_step_start(&mut self, project: &Project, t: usize, out: &mut Vec<SeqEvent>) {
        let phrase_id = self.tracks[t].head.phrase;
        if phrase_id == EMPTY_U8 || (phrase_id as usize) >= project.phrases.len() {
            return;
        }
        let row_idx = self.tracks[t].head.phrase_row;
        let row = project.phrases[phrase_id as usize].rows[row_idx];
        let chain_transpose = if self.tracks[t].head.chain != EMPTY_U8 {
            project.chains[self.tracks[t].head.chain as usize].rows[self.tracks[t].head.chain_row]
                .transpose
        } else {
            0
        };

        // Reset per-step transient modifiers
        {
            let tr = &mut self.tracks[t];
            tr.arp_x = 0;
            tr.arp_y = 0;
            tr.arp_phase = 0;
            tr.slide_per_tick = 0.0;
            tr.porta_speed = 0.0;
            tr.vib_speed = 0;
            tr.vib_depth = 0;
            tr.vol_slide_per_tick = 0.0;
            tr.flt_slide_per_tick = 0.0;
            tr.tmb_slide_per_tick = 0.0;
            tr.clr_slide_per_tick = 0.0;
            tr.kill_tick = None;
            tr.delay_tick = None;
            tr.delayed_note = None;
            tr.retrig_interval = 0;
            tr.retrig_count = 0;
        }

        // Pre-scan FX for probability (PRB), delay (DEL), portamento (PRT), offset (OFS), rev (REV), beat-sync (BSY), hop (HOP)
        let mut prob: Option<u8> = None;
        let mut delay: Option<u8> = None;
        let mut has_porta = false;
        let mut sample_offset: Option<u8> = None;
        let mut reverse: Option<bool> = None;
        let mut beat_sync_lines: Option<u16> = None;
        let mut hop_target: Option<u8> = None;

        for fx in row.fx {
            match fx.cmd {
                FxCmd::Prb => prob = Some(fx.val),
                FxCmd::Del => delay = Some(fx.val),
                FxCmd::Prt => has_porta = true,
                FxCmd::Ofs => sample_offset = Some(fx.val),
                FxCmd::Rev => match fx.val {
                    0 => reverse = Some(true),
                    1 => reverse = Some(false),
                    _ => {}
                },
                FxCmd::Bsy => beat_sync_lines = Some(fx.val as u16),
                FxCmd::Hop => hop_target = Some(fx.val),
                _ => {}
            }
        }

        if let Some(p) = prob {
            if p < 0xFF {
                let roll = self.next_rand_u8();
                if roll > p {
                    // Probability roll missed: skip triggering this row!
                    return;
                }
            }
        }

        // Handle instrument change
        if row.instrument != EMPTY_U8 && (row.instrument as usize) < project.instruments.len() {
            self.tracks[t].current_instrument = row.instrument;
            let inst = &project.instruments[row.instrument as usize];
            self.tracks[t].volume = (inst.volume as f32) / 255.0;
            self.tracks[t].cutoff = (inst.cutoff as f32) / 255.0;
            self.tracks[t].timbre = (inst.timbre as f32) / 255.0;
            self.tracks[t].color = (inst.color as f32) / 255.0;
            if inst.default_table != EMPTY_U8 {
                self.tracks[t].head.table = inst.default_table;
                self.tracks[t].head.table_row = 0;
                self.tracks[t].table_tick_accum = 0;
            }
        }

        if row.velocity != EMPTY_U8 {
            self.tracks[t].velocity = (row.velocity.min(0x7F) as f32) / 127.0;
        }

        // Trigger or queue note
        if row.note == NOTE_OFF {
            if let Some(d) = delay.filter(|&v| v > 0) {
                self.tracks[t].kill_tick = Some(d);
            } else {
                out.push(SeqEvent::NoteOff { track: t });
            }
        } else if row.note != EMPTY_U8 {
            let final_note = (row.note as i16 + chain_transpose as i16).clamp(0, 127) as u8;
            let inst_id = self.tracks[t].current_instrument;
            let vel = self.tracks[t].velocity;

            if has_porta {
                self.tracks[t].target_note = final_note as f32;
            } else if let Some(d) = delay.filter(|&v| v > 0) {
                self.tracks[t].delay_tick = Some(d);
                self.tracks[t].delayed_note =
                    Some((inst_id, final_note, vel, sample_offset, reverse, beat_sync_lines));
            } else {
                self.tracks[t].base_note = final_note as f32;
                self.tracks[t].current_note = final_note as f32;
                self.tracks[t].target_note = final_note as f32;
                out.push(SeqEvent::NoteOn {
                    track: t,
                    instrument: inst_id,
                    note: final_note as f32,
                    velocity: vel,
                    sample_offset,
                    reverse,
                    beat_sync_lines,
                });
            }
        }

        // Apply all FX slots on step start
        for fx in row.fx {
            self.apply_fx_slot(project, t, fx, out);
        }

        // Apply HOP at end of step setup (jumps phrase row for next step)
        if let Some(target) = hop_target {
            if (target as usize) < PHRASE_STEPS {
                self.tracks[t].head.phrase_row = (target as usize).saturating_sub(1);
            } else {
                self.tracks[t].head.phrase_row = PHRASE_STEPS - 1;
            }
        }
    }

    fn apply_fx_slot(
        &mut self,
        project: &Project,
        t: usize,
        fx: FxSlot,
        out: &mut Vec<SeqEvent>,
    ) {
        if fx.cmd == FxCmd::None {
            return;
        }
        let val = fx.val;
        let hi = val >> 4;
        let lo = val & 0x0F;

        match fx.cmd {
            FxCmd::None | FxCmd::Prb | FxCmd::Del | FxCmd::Hop | FxCmd::Ofs | FxCmd::Bsy => {}
            FxCmd::Arp => {
                self.tracks[t].arp_x = hi as i8;
                self.tracks[t].arp_y = lo as i8;
            }
            FxCmd::Kil => {
                if val == 0 {
                    out.push(SeqEvent::NoteOff { track: t });
                } else {
                    self.tracks[t].kill_tick = Some(val);
                }
            }
            FxCmd::Ret => {
                self.tracks[t].retrig_vol_mode = hi;
                self.tracks[t].retrig_interval = lo.max(1);
            }
            FxCmd::Grv => {
                self.tracks[t].head.groove = val.min((project.grooves.len() - 1) as u8);
            }
            FxCmd::Tmp => {
                if val >= 40 {
                    self.bpm = val as f32;
                }
            }
            FxCmd::Tbl => {
                if val == EMPTY_U8 || (val as usize) >= project.tables.len() {
                    self.tracks[t].head.table = EMPTY_U8;
                    self.tracks[t].table_transpose = 0;
                } else {
                    self.tracks[t].head.table = val;
                    self.tracks[t].head.table_row = 0;
                    self.tracks[t].table_tick_accum = 0;
                }
            }
            FxCmd::Tic => {
                self.tracks[t].table_divider = val.max(1);
            }
            FxCmd::Slu => {
                self.tracks[t].slide_per_tick = (val as f32) / 16.0;
            }
            FxCmd::Sld => {
                self.tracks[t].slide_per_tick = -(val as f32) / 16.0;
            }
            FxCmd::Prt => {
                self.tracks[t].porta_speed = (val as f32) / 16.0;
            }
            FxCmd::Vib => {
                self.tracks[t].vib_speed = hi;
                self.tracks[t].vib_depth = lo;
            }
            FxCmd::Pit => {
                let offset = (val as i16 - 0x80) as f32 * 0.25;
                self.tracks[t].current_note = (self.tracks[t].base_note + offset).clamp(0.0, 127.0);
                out.push(SeqEvent::SetPitch {
                    track: t,
                    note: self.tracks[t].current_note,
                });
            }
            FxCmd::Rev => {
                out.push(SeqEvent::SampleReverse { track: t, mode: val });
            }
            FxCmd::Vol => {
                let v = (val as f32) / 255.0;
                self.tracks[t].volume = v;
                out.push(SeqEvent::SetVolume { track: t, volume: v });
            }
            FxCmd::Vsl => {
                let up = (hi as f32) / 255.0;
                let dn = (lo as f32) / 255.0;
                self.tracks[t].vol_slide_per_tick = up - dn;
            }
            FxCmd::Pan => {
                out.push(SeqEvent::SetPan {
                    track: t,
                    pan: (val as f32) / 255.0,
                });
            }
            FxCmd::Cut => {
                let c = (val as f32) / 255.0;
                self.tracks[t].cutoff = c;
                out.push(SeqEvent::SetCutoff { track: t, cutoff: c });
            }
            FxCmd::Res => {
                out.push(SeqEvent::SetResonance {
                    track: t,
                    res: (val as f32) / 255.0,
                });
            }
            FxCmd::Flt => {
                self.tracks[t].flt_slide_per_tick = (val as i16 - 0x80) as f32 / 512.0;
            }
            FxCmd::Cho => {
                out.push(SeqEvent::SetSends {
                    track: t,
                    chorus: Some((val as f32) / 255.0),
                    delay: None,
                    reverb: None,
                });
            }
            FxCmd::Dly => {
                out.push(SeqEvent::SetSends {
                    track: t,
                    chorus: None,
                    delay: Some((val as f32) / 255.0),
                    reverb: None,
                });
            }
            FxCmd::Rvb => {
                out.push(SeqEvent::SetSends {
                    track: t,
                    chorus: None,
                    delay: None,
                    reverb: Some((val as f32) / 255.0),
                });
            }
            FxCmd::Shp => {
                out.push(SeqEvent::SetShape { track: t, shape: val });
            }
            FxCmd::Tmb => {
                let v = (val as f32) / 255.0;
                self.tracks[t].timbre = v;
                out.push(SeqEvent::SetTimbre { track: t, timbre: v });
            }
            FxCmd::Clr => {
                let v = (val as f32) / 255.0;
                self.tracks[t].color = v;
                out.push(SeqEvent::SetColor { track: t, color: v });
            }
            FxCmd::Tsl => {
                self.tracks[t].tmb_slide_per_tick = (val as i16 - 0x80) as f32 / 512.0;
            }
            FxCmd::Csl => {
                self.tracks[t].clr_slide_per_tick = (val as i16 - 0x80) as f32 / 512.0;
            }
            FxCmd::Atk => {
                out.push(SeqEvent::SetAttack { track: t, attack: val });
            }
            FxCmd::Dec => {
                out.push(SeqEvent::SetDecay { track: t, decay: val });
            }
            FxCmd::Trg => {
                out.push(SeqEvent::Strike { track: t });
            }
            cmd if cmd.is_roller_fx() => {
                out.push(SeqEvent::RollerFx {
                    track: t,
                    cmd,
                    val,
                });
            }
            _ => {}
        }
    }

    fn process_continuous_tick(
        &mut self,
        project: &Project,
        t: usize,
        tick: u8,
        out: &mut Vec<SeqEvent>,
    ) {
        // Delayed note trigger
        if let Some(dt) = self.tracks[t].delay_tick {
            if tick == dt {
                if let Some((inst_id, note, vel, ofs, rev, bsy)) = self.tracks[t].delayed_note.take()
                {
                    self.tracks[t].base_note = note as f32;
                    self.tracks[t].current_note = note as f32;
                    self.tracks[t].target_note = note as f32;
                    out.push(SeqEvent::NoteOn {
                        track: t,
                        instrument: inst_id,
                        note: note as f32,
                        velocity: vel,
                        sample_offset: ofs,
                        reverse: rev,
                        beat_sync_lines: bsy,
                    });
                }
            }
        }

        // Kill / cut note
        if let Some(kt) = self.tracks[t].kill_tick {
            if tick == kt {
                out.push(SeqEvent::NoteOff { track: t });
            }
        }

        // Retrigger (Renoise 0Rxy)
        if tick > 0 && self.tracks[t].retrig_interval > 0 {
            self.tracks[t].retrig_count += 1;
            if self.tracks[t].retrig_count >= self.tracks[t].retrig_interval {
                self.tracks[t].retrig_count = 0;
                let mode = self.tracks[t].retrig_vol_mode;
                let mut v = self.tracks[t].velocity;
                match mode {
                    1..=7 => v = (v - (mode as f32) * 0.08).max(0.05),
                    9..=15 => v = (v + ((mode - 8) as f32) * 0.08).min(1.0),
                    _ => {}
                }
                self.tracks[t].velocity = v;
                let inst = self.tracks[t].current_instrument;
                let note = self.tracks[t].current_note;
                out.push(SeqEvent::NoteOn {
                    track: t,
                    instrument: inst,
                    note,
                    velocity: v,
                    sample_offset: None,
                    reverse: None,
                    beat_sync_lines: None,
                });
            }
        }

        // Table execution
        let table_id = self.tracks[t].head.table;
        if table_id != EMPTY_U8 && (table_id as usize) < project.tables.len() {
            let div = self.tracks[t].table_divider.max(1);
            if self.tracks[t].table_tick_accum == 0 {
                let row_idx = self.tracks[t].head.table_row;
                let trow = project.tables[table_id as usize].rows[row_idx];
                self.tracks[t].table_transpose = trow.transpose;
                if trow.velocity != EMPTY_U8 {
                    let v = (trow.velocity.min(0x7F) as f32) / 127.0;
                    self.tracks[t].volume = v;
                    out.push(SeqEvent::SetVolume { track: t, volume: v });
                }
                let mut hop: Option<u8> = None;
                for i in 0..FX_COLS {
                    let fx = trow.fx[i];
                    if fx.cmd == FxCmd::Hop {
                        hop = Some(fx.val);
                    } else if !fx.is_empty() {
                        self.apply_fx_slot(project, t, fx, out);
                    }
                }
                if let Some(h) = hop {
                    self.tracks[t].head.table_row = (h as usize) % TABLE_STEPS;
                } else {
                    self.tracks[t].head.table_row = (row_idx + 1) % TABLE_STEPS;
                }
            }
            self.tracks[t].table_tick_accum = (self.tracks[t].table_tick_accum + 1) % div;
        }

        // Pitch slides, portamento, arpeggio, vibrato
        let mut pitch_dirty = false;
        if tick > 0 && self.tracks[t].slide_per_tick != 0.0 {
            self.tracks[t].current_note =
                (self.tracks[t].current_note + self.tracks[t].slide_per_tick).clamp(0.0, 127.0);
            pitch_dirty = true;
        }
        if tick > 0 && self.tracks[t].porta_speed > 0.0 {
            let diff = self.tracks[t].target_note - self.tracks[t].current_note;
            let step = self.tracks[t].porta_speed;
            if diff.abs() <= step {
                self.tracks[t].current_note = self.tracks[t].target_note;
            } else {
                self.tracks[t].current_note += diff.signum() * step;
            }
            pitch_dirty = true;
        }

        let arp_semi = if self.tracks[t].arp_x != 0 || self.tracks[t].arp_y != 0 {
            let phase = self.tracks[t].arp_phase % 3;
            self.tracks[t].arp_phase = self.tracks[t].arp_phase.wrapping_add(1);
            pitch_dirty = true;
            match phase {
                0 => 0.0,
                1 => self.tracks[t].arp_x as f32,
                _ => self.tracks[t].arp_y as f32,
            }
        } else {
            0.0
        };

        let vib_semi = if self.tracks[t].vib_depth > 0 && self.tracks[t].vib_speed > 0 {
            self.tracks[t].vib_phase += (self.tracks[t].vib_speed as f32) * 0.18;
            pitch_dirty = true;
            self.tracks[t].vib_phase.sin() * (self.tracks[t].vib_depth as f32) * 0.08
        } else {
            0.0
        };

        if self.tracks[t].table_transpose != 0 {
            pitch_dirty = true;
        }

        if pitch_dirty {
            let note = (self.tracks[t].current_note
                + arp_semi
                + vib_semi
                + self.tracks[t].table_transpose as f32)
                .clamp(0.0, 127.0);
            out.push(SeqEvent::SetPitch { track: t, note });
        }

        // Volume / Filter / Timbre / Color slides
        if tick > 0 && self.tracks[t].vol_slide_per_tick != 0.0 {
            self.tracks[t].volume =
                (self.tracks[t].volume + self.tracks[t].vol_slide_per_tick).clamp(0.0, 1.0);
            out.push(SeqEvent::SetVolume {
                track: t,
                volume: self.tracks[t].volume,
            });
        }
        if tick > 0 && self.tracks[t].flt_slide_per_tick != 0.0 {
            self.tracks[t].cutoff =
                (self.tracks[t].cutoff + self.tracks[t].flt_slide_per_tick).clamp(0.0, 1.0);
            out.push(SeqEvent::SetCutoff {
                track: t,
                cutoff: self.tracks[t].cutoff,
            });
        }
        if tick > 0 && self.tracks[t].tmb_slide_per_tick != 0.0 {
            self.tracks[t].timbre =
                (self.tracks[t].timbre + self.tracks[t].tmb_slide_per_tick).clamp(0.0, 1.0);
            out.push(SeqEvent::SetTimbre {
                track: t,
                timbre: self.tracks[t].timbre,
            });
        }
        if tick > 0 && self.tracks[t].clr_slide_per_tick != 0.0 {
            self.tracks[t].color =
                (self.tracks[t].color + self.tracks[t].clr_slide_per_tick).clamp(0.0, 1.0);
            out.push(SeqEvent::SetColor {
                track: t,
                color: self.tracks[t].color,
            });
        }
    }
}
