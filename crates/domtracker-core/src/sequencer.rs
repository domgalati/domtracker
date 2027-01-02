//! Sample-accurate LSDJ/M8/Renoise tracker sequencer engine.

use crate::fx::{FxCmd, FxSlot, OscParam};
use crate::model::{
    InstrumentKind, Jump, Project, CHAIN_STEPS, EMPTY_U8, FX_COLS, NOTE_OFF, PHRASE_STEPS, SONG_ROWS, TABLE_STEPS,
    TRACK_COUNT,
};
use crate::perform::{Bend, FxMove, LiveFx, Overlay, Quantize, Request, Sounding, StepPos, TICKS_PER_BAR, TRAIL_LEN};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayMode {
    Stopped,
    Song,
    /// Clip launching: each track loops its own cell of the song until another is launched.
    Live,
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
        jump: Option<Jump>,
        reverse: Option<bool>,
        beat_sync_lines: Option<u16>,
    },
    /// Picks up a sample part-way through, `ticks_in` ticks after it was triggered.
    SampleResume {
        track: usize,
        instrument: u8,
        note: f32,
        velocity: f32,
        jump: Option<Jump>,
        reverse: Option<bool>,
        beat_sync_lines: Option<u16>,
        ticks_in: u32,
        /// Ticks since it was last at `jump`, which may have come after the note.
        since_jump: u32,
    },
    /// Moves a sample that is already playing, without starting a new note.
    SampleJump {
        track: usize,
        jump: Jump,
    },
    /// Lets go of the note, which then takes its release time to fade.
    NoteOff {
        track: usize,
    },
    /// Stops the note at once, whatever its release time.
    NoteCut {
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
    SetHarmonic {
        track: usize,
        harmonic: f32,
    },
    /// Changes an Analog oscillator
    SetOsc {
        track: usize,
        param: OscParam,
        which: usize,
        val: u8,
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
    /// The track's next Roller effect repeats what played this many frames ago, as if it had been on
    /// since then.
    RollerCatch {
        track: usize,
        frames_ago: u64,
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
    /// How PERFORM is bending this track right now, if it is.
    pub bend: Option<Bend>,
    /// The effects PERFORM is playing over this track right now, in the order of `FxMove::ALL`.
    pub fx: [Option<LiveFx>; FxMove::COUNT],
    /// The bend waiting for its time to start, if one is.
    pub bend_waiting: Option<Bend>,
    /// The effects waiting for their time to start, in the order of `FxMove::ALL`.
    pub fx_waiting: [Option<LiveFx>; FxMove::COUNT],
    /// Where the track would be without the bend. Same as the playhead when it isn't bent.
    pub ghost: StepPos,
    /// Song row whose cell takes over this track on the next bar. An empty cell stops it,
    /// and so does the playing cell if it was toggled off.
    pub queued: Option<usize>,
}

impl TrackPlayhead {
    /// Playing a phrase started on its own, which loops without belonging to any song cell.
    pub fn is_loose(&self) -> bool {
        self.chain == EMPTY_U8
    }

    /// Whether the track is playing its cell of this song row.
    pub fn plays_row(&self, row: usize) -> bool {
        self.active && !self.is_loose() && self.song_row == row
    }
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
    trem_speed: u8,
    trem_depth: u8,
    /// Where the tremolo is in its cycle, in 64ths. Every new note starts it over.
    trem_pos: u8,
    /// The volume last sent to the voice has tremolo in it.
    trem_heard: bool,
    vol_slide_per_tick: f32,
    flt_slide_per_tick: f32,
    tmb_slide_per_tick: f32,
    clr_slide_per_tick: f32,
    kill_tick: Option<u8>,
    /// A note-off held back by DEL.
    off_tick: Option<u8>,
    delay_tick: Option<u8>,
    delayed_note: Option<(u8, u8, f32, Option<Jump>, Option<bool>, Option<u16>)>,
    delayed_jump: Option<Jump>,
    /// Where the sample last started from, for retriggers.
    last_jump: Option<Jump>,
    retrig_interval: u8,
    retrig_vol_mode: u8,
    retrig_count: u8,
    table_divider: u8,
    table_tick_accum: u8,
    table_transpose: i8,
    /// The table transpose in the pitch last sent to the voice.
    table_heard: i8,
    /// Row to play next instead of the following one. Past the last row means the next phrase.
    hop_to: Option<u8>,
    /// It has played down to the end of its part of the song and gone back to the top.
    came_round: bool,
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
            trem_speed: 0,
            trem_depth: 0,
            trem_pos: 0,
            trem_heard: false,
            vol_slide_per_tick: 0.0,
            flt_slide_per_tick: 0.0,
            tmb_slide_per_tick: 0.0,
            clr_slide_per_tick: 0.0,
            kill_tick: None,
            off_tick: None,
            delay_tick: None,
            delayed_note: None,
            delayed_jump: None,
            last_jump: None,
            retrig_interval: 0,
            retrig_vol_mode: 0,
            retrig_count: 0,
            table_divider: 1,
            table_tick_accum: 0,
            table_transpose: 0,
            table_heard: 0,
            hop_to: None,
            came_round: false,
        }
    }
}

impl TrackRuntime {
    /// For a new note, which also starts at its own volume again.
    fn restart_tremolo(&mut self) {
        self.trem_pos = 0;
        self.trem_heard = false;
    }
}

/// The bent copy of a track that is heard while the real one runs on silently.
#[derive(Debug, Clone)]
struct BentTrack {
    bend: Bend,
    step: usize,
    pos: StepPos,
    /// This step doesn't follow on from the last one, so a ringing sample has to jump too.
    jumped: bool,
    /// The steps leading up to the bend, newest first. Loops repeat a window of these.
    trail: [StepPos; TRAIL_LEN],
    runtime: TrackRuntime,
    sounding: Sounding,
}

/// The step a pad was pressed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Aim {
    /// One that has started, this many steps before the track's latest.
    Back(usize),
    /// The one about to start.
    Next,
}

/// One effect PERFORM can play over a track.
#[derive(Debug, Clone, Default)]
struct FxLayer {
    request: Request<LiveFx>,
    on: Option<LiveFx>,
    /// The tick it started on, for effects that repeat.
    start: u64,
    /// When it was last asked for. The latest time effect is the one heard.
    press: u32,
    /// The frame that the step it was pressed for started on, for effects that repeat it.
    caught: Option<u64>,
    /// Just pressed, and not to wait for the next step.
    at_once: bool,
}

#[derive(Debug, Clone, Default)]
struct PerformTrack {
    bend_request: Request<Bend>,
    /// One for each of `FxMove::ALL`, so any of them can play together.
    fx: [FxLayer; FxMove::COUNT],
    /// How many times an effect has been asked for, which orders them by press.
    presses: u32,
    /// Everything PERFORM has on top of the song's own effects. `sounding` never includes it.
    over: Overlay,
    trail: [StepPos; TRAIL_LEN],
    /// The frame each step of `trail` started on, or `None` for those from before playback.
    trail_at: [Option<u64>; TRAIL_LEN],
    /// The step that a loop waiting to start should end with. Without it, that's the latest one.
    aim: Option<Aim>,
    sounding: Sounding,
    bent: Option<BentTrack>,
    /// The bend has just ended, so a ringing sample has to jump back to where it would be.
    rejoining: bool,
}

impl PerformTrack {
    /// Which step of the trail was playing at a frame, or the first one played if that's later.
    fn step_at(&self, frame: u64) -> usize {
        let played = self.trail_at.iter().map_while(|at| *at);
        let after = played.clone().take_while(|&at| at > frame).count();
        after.min(played.count().saturating_sub(1))
    }

    /// The step a press was for, if `frame` was being heard. The last third of a step counts as
    /// being early for the next one. The latest step lasts `len` frames.
    fn aim(&self, frame: u64, len: u64) -> Aim {
        let back = self.step_at(frame);
        let Some(start) = self.trail_at[back] else { return Aim::Next };
        let len = if back == 0 { len } else { self.trail_at[back - 1].map_or(len, |next| next - start) };
        match back {
            _ if frame.saturating_sub(start) * 3 <= len * 2 => Aim::Back(back),
            0 => Aim::Next,
            _ => Aim::Back(back - 1),
        }
    }
}

/// A cell of the song waiting to take over its track, or to stop it.
#[derive(Debug, Clone, Copy)]
struct Launch {
    at: u64,
    song_row: usize,
    stop: bool,
}

pub struct Sequencer {
    pub mode: PlayMode,
    pub sample_rate: u32,
    pub bpm: f32,
    sample_accum: f64,
    /// Frames advanced so far. Only ever compared with itself, so it never starts over.
    frames: u64,
    tracks: [TrackRuntime; TRACK_COUNT],
    perform: [PerformTrack; TRACK_COUNT],
    launches: [Option<Launch>; TRACK_COUNT],
    scratch: Vec<SeqEvent>, // reused so PERFORM never allocates on the audio thread
    rng_state: u64,
    /// Bent tracks roll their own dice, so performing never changes the song's own PRB results.
    bend_rng_state: u64,
    pub global_tick: u64,
}

impl Sequencer {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            mode: PlayMode::Stopped,
            sample_rate,
            bpm: 128.0,
            sample_accum: 0.0,
            frames: 0,
            tracks: std::array::from_fn(|_| TrackRuntime::default()),
            perform: std::array::from_fn(|_| PerformTrack::default()),
            launches: [None; TRACK_COUNT],
            scratch: Vec::with_capacity(1024),
            rng_state: 0xD0A7_CAFE_1337_5EED,
            bend_rng_state: 0x5EED_1337_CAFE_D0A7,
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
        let mut head = self.tracks[track].head;
        let perf = &self.perform[track];
        head.ghost = if head.active { perf.trail[0] } else { StepPos::of(&head) };
        if let Some(b) = &perf.bent {
            b.pos.put(&mut head);
            head.bend = Some(b.bend);
        }
        head.fx = std::array::from_fn(|i| perf.fx[i].on);
        head.bend_waiting = perf.bend_request.waiting(self.global_tick, head.bend);
        head.fx_waiting =
            std::array::from_fn(|i| perf.fx[i].request.waiting(self.global_tick, perf.fx[i].on));
        head.queued = self.launches[track].map(|l| l.song_row);
        head
    }

    pub fn playheads(&self) -> [TrackPlayhead; TRACK_COUNT] {
        std::array::from_fn(|t| self.playhead(t))
    }

    /// Whether a track has been through its part of the song and started again.
    pub fn came_round(&self, track: usize) -> bool {
        self.tracks[track].came_round
    }

    /// Bends a track from the next step, or with `None` sends it home. Ignored if it isn't playing.
    pub fn set_bend(&mut self, track: usize, bend: Option<Bend>) {
        if self.tracks[track].head.active {
            self.perform[track].bend_request.set(bend);
        }
    }

    fn frames_per_tick(&self) -> f64 {
        (self.sample_rate as f64) * 60.0 / (self.bpm as f64 * 24.0)
    }

    /// The step a pad pressed now is for. The sequencer is `ahead` frames ahead of what is heard.
    fn aim(&self, track: usize, ahead: usize) -> Aim {
        let len = self.tracks[track].head.ticks_for_step as f64 * self.frames_per_tick();
        self.perform[track].aim(self.frames.saturating_sub(ahead as u64), len as u64)
    }

    /// Like `set_bend`, but a bend that isn't playing yet waits for its time to start. Without
    /// `quantize`, loops end with the step that was being heard, or was just about to be. The
    /// sequencer is `ahead` frames ahead of that.
    pub fn start_bend(&mut self, track: usize, bend: Bend, quantize: Quantize, ahead: usize) {
        if self.tracks[track].head.active {
            let aim = (quantize == Quantize::Off).then(|| self.aim(track, ahead));
            let perf = &mut self.perform[track];
            perf.aim = aim;
            perf.bend_request.start(bend, quantize.start_after(self.global_tick));
        }
    }

    /// Plays an effect over a track from the next step along with any others, or takes it off. The
    /// song's own effects come back underneath. Ignored if the track isn't playing. Returns false if
    /// as many other tracks as can play the effect already are.
    pub fn set_fx(&mut self, track: usize, fx: LiveFx, on: bool) -> bool {
        if self.tracks[track].head.active {
            let plays = |t: &usize| self.tracks[*t].head.active && self.perform[*t].fx[fx.id as usize].request.is_set();
            let others = (0..TRACK_COUNT).filter(|&t| t != track).filter(plays).count();
            if on && others >= fx.info().most_tracks() {
                return false;
            }
            let perf = &mut self.perform[track];
            let layer = &mut perf.fx[fx.id as usize];
            layer.request.set(on.then_some(fx));
            if on {
                perf.presses += 1;
                layer.press = perf.presses;
            }
        }
        true
    }

    /// Like `set_fx`, but an effect that isn't playing yet waits for its time to start. Without
    /// `quantize` it starts at once, and those that repeat a step repeat the one that was being
    /// heard, or was just about to be. The sequencer is `ahead` frames ahead of that.
    pub fn start_fx(&mut self, track: usize, fx: LiveFx, quantize: Quantize, ahead: usize) -> bool {
        let fits = self.set_fx(track, fx, true);
        if fits && self.tracks[track].head.active {
            let aim = self.aim(track, ahead);
            let perf = &mut self.perform[track];
            let layer = &mut perf.fx[fx.id as usize];
            if layer.on.is_none() {
                let off = quantize == Quantize::Off;
                (layer.caught, layer.at_once) = match aim {
                    Aim::Back(back) if off && fx.info().catches() => (perf.trail_at[back], true),
                    Aim::Next if fx.info().catches() => (None, false),
                    _ => (None, off),
                };
            }
            layer.request.start(fx, quantize.start_after(self.global_tick));
        }
        fits
    }

    /// Ends every bend and live effect together on the next bar.
    pub fn regroup(&mut self) {
        let bar = (self.global_tick / TICKS_PER_BAR + 1) * TICKS_PER_BAR;
        for perf in &mut self.perform {
            perf.bend_request.regroup(bar);
            perf.fx.iter_mut().for_each(|layer| layer.request.regroup(bar));
        }
    }

    pub fn stop(&mut self, out: &mut Vec<SeqEvent>) {
        self.mode = PlayMode::Stopped;
        self.launches = [None; TRACK_COUNT];
        for (t, tr) in self.tracks.iter_mut().enumerate() {
            tr.head.active = false;
            self.perform[t] = PerformTrack::default();
            out.push(SeqEvent::NoteOff { track: t });
        }
    }

    pub fn start_song(&mut self, project: &Project, start_row: usize, out: &mut Vec<SeqEvent>) {
        self.start_cells(project, PlayMode::Song, start_row, 0xFF, out);
    }

    /// Starts playing from nothing in LIVE mode, with one song row's cells on the tracks in `mask`.
    pub fn start_live(&mut self, project: &Project, row: usize, mask: u8, out: &mut Vec<SeqEvent>) {
        self.start_cells(project, PlayMode::Live, row, mask, out);
    }

    fn start_cells(
        &mut self,
        project: &Project,
        mode: PlayMode,
        row: usize,
        mask: u8,
        out: &mut Vec<SeqEvent>,
    ) {
        self.bpm = project.bpm.clamp(40.0, 300.0);
        self.mode = mode;
        self.sample_accum = 0.0;
        self.global_tick = 0;
        self.launches = [None; TRACK_COUNT];
        for t in 0..TRACK_COUNT {
            self.tracks[t] = TrackRuntime::default();
            if mask & (1 << t) != 0 {
                self.load_cell(project, t, row);
            }
        }
        self.reset_perform(project);
        self.process_tick(project, out);
    }

    /// The phrase a song cell starts with, or `EMPTY_U8` if it has nothing to play.
    fn cell_phrase(project: &Project, t: usize, row: usize) -> u8 {
        let chain = project.song[row][t] as usize;
        project.chains.get(chain).map_or(EMPTY_U8, |c| c.rows[0].phrase)
    }

    /// Puts a track at the start of a song cell, or leaves it stopped if there is nothing to play.
    fn load_cell(&mut self, project: &Project, t: usize, row: usize) {
        self.tracks[t] = TrackRuntime::default();
        let row = row.min(SONG_ROWS - 1);
        let chain = project.song[row][t];
        let phrase = Self::cell_phrase(project, t, row);
        if phrase == EMPTY_U8 {
            return;
        }
        let head = &mut self.tracks[t].head;
        head.active = true;
        head.song_row = row;
        head.chain = chain;
        head.phrase = phrase;
        head.ticks_for_step = project.grooves[0].ticks_at(0);
    }

    /// Queues one song row's cells on the tracks in `mask` for the next bar. Empty cells stop
    /// their track, or just cancel what was queued if it isn't playing.
    pub fn launch(&mut self, project: &Project, row: usize, mask: u8) {
        let song_row = row.min(SONG_ROWS - 1);
        let at = (self.global_tick / TICKS_PER_BAR + 1) * TICKS_PER_BAR;
        for t in (0..TRACK_COUNT).filter(|t| mask & (1 << t) != 0) {
            let wanted = self.tracks[t].head.active || project.song[song_row][t] != EMPTY_U8;
            self.launches[t] = wanted.then_some(Launch { at, song_row, stop: false });
        }
    }

    /// If every cell of this song row on the tracks in `mask` is playing, stops them on the next
    /// bar, or lets them play on if they were all about to stop. Returns whether they were playing.
    pub fn toggle_stop(&mut self, project: &Project, song_row: usize, mask: u8) -> bool {
        if !matches!(self.mode, PlayMode::Song | PlayMode::Live) {
            return false;
        }
        let (mut playing, mut stopping) = (0u8, true);
        for t in (0..TRACK_COUNT).filter(|t| mask & (1 << t) != 0) {
            let head = &self.tracks[t].head;
            if head.plays_row(song_row) {
                playing |= 1 << t;
                stopping &= self.launches[t].is_some_and(|l| l.stop);
            } else if Self::cell_phrase(project, t, song_row) != EMPTY_U8 {
                return false;
            }
        }
        let at = (self.global_tick / TICKS_PER_BAR + 1) * TICKS_PER_BAR;
        for t in (0..TRACK_COUNT).filter(|t| playing & (1 << t) != 0) {
            self.launches[t] = (!stopping).then_some(Launch { at, song_row, stop: true });
        }
        playing != 0
    }

    /// Switches between looping cells and playing down the song, without interrupting anything.
    /// A phrase playing on its own joins LIVE mode too, and loops until something replaces it.
    pub fn set_live(&mut self, live: bool) {
        match self.mode {
            PlayMode::Stopped => {}
            _ if live => self.mode = PlayMode::Live,
            PlayMode::Live => self.mode = PlayMode::Song,
            _ => {}
        }
    }

    /// Swaps a track over to its queued cell if the bar has come round. Held notes, latched Roller
    /// FX and any PERFORM move end with the old cell. Returns whether it did.
    fn take_launch(&mut self, project: &Project, t: usize, out: &mut Vec<SeqEvent>) -> bool {
        let Some(launch) = self.launches[t].filter(|l| self.global_tick >= l.at) else {
            return false;
        };
        self.launches[t] = None;
        let old = std::mem::take(&mut self.perform[t]);
        let heard = old.bent.map_or(old.sounding, |b| b.sounding);
        heard.with(old.over).morph_into(&Sounding::default(), t, out);
        if launch.stop {
            self.tracks[t] = TrackRuntime::default();
        } else {
            self.load_cell(project, t, launch.song_row);
        }
        let head = &self.tracks[t].head;
        if head.active {
            self.perform[t].trail = StepPos::of(head).initial_trail(project);
        }
        true
    }

    pub fn start_phrase(
        &mut self,
        project: &Project,
        track: usize,
        phrase: u8,
        out: &mut Vec<SeqEvent>,
    ) {
        self.start_phrase_as(project, PlayMode::Phrase { track, phrase }, track, phrase, |_| {}, out);
    }

    /// Starts one track on its own in `mode`, once `place` has said where in the song it is.
    fn start_phrase_as(
        &mut self,
        project: &Project,
        mode: PlayMode,
        track: usize,
        phrase: u8,
        place: impl FnOnce(&mut TrackPlayhead),
        out: &mut Vec<SeqEvent>,
    ) {
        self.bpm = project.bpm.clamp(40.0, 300.0);
        self.mode = mode;
        self.launches = [None; TRACK_COUNT];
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
        place(&mut tr.head);
        self.reset_perform(project);
        self.process_tick(project, out);
    }

    /// Loops one chain on its own, from `chain_row`, or from the top if that row is never reached.
    /// `song_row` is where the chain was opened from, which LIVE mode goes on from.
    pub fn start_chain(
        &mut self,
        project: &Project,
        track: usize,
        song_row: usize,
        chain: u8,
        chain_row: usize,
        out: &mut Vec<SeqEvent>,
    ) {
        let c = &project.chains[chain as usize];
        let chain_row = if chain_row < c.active_len() { chain_row } else { 0 };
        self.start_phrase_as(project, PlayMode::Chain { track, chain }, track, c.rows[chain_row].phrase, |head| {
            (head.chain, head.chain_row, head.song_row) = (chain, chain_row, song_row);
        }, out);
    }

    fn reset_perform(&mut self, project: &Project) {
        for (perf, tr) in self.perform.iter_mut().zip(&self.tracks) {
            *perf = PerformTrack::default();
            if tr.head.active {
                perf.trail = StepPos::of(&tr.head).initial_trail(project);
            }
        }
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
        self.frames += frames as u64;
        for t in 0..TRACK_COUNT {
            if self.perform[t].fx.iter().any(|layer| layer.at_once) {
                self.advance_fx(t, false, out);
            }
        }
        loop {
            let frames_per_tick = self.frames_per_tick();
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
            if self.take_launch(project, t, out) || !self.tracks[t].head.active {
                continue;
            }
            self.tracks[t].head.tick_in_step += 1;
            if self.tracks[t].head.tick_in_step >= self.tracks[t].head.ticks_for_step {
                self.tracks[t].head.tick_in_step = 0;
                self.advance_step(project, t);
                self.advance_bend(project, t, out);
                self.advance_fx(t, true, out);
            }
            self.repeat_fx(t, out);
        }
        self.process_tick(project, out);
    }

    /// Starts, moves or ends a track's bend. Runs as the real track reaches a new step, which keeps
    /// both on one clock.
    fn advance_bend(&mut self, project: &Project, t: usize, out: &mut Vec<SeqEvent>) {
        let tr = &self.tracks[t];
        let perf = &mut self.perform[t];
        let current = perf.bent.as_ref().map(|b| b.bend);
        let mut wanted = perf.bend_request.take(tr.head.active, self.global_tick, current);
        if let Some(bend) = wanted.filter(|&b| b.starts_on_eighth() && wanted != current) {
            if !tr.head.phrase_row.is_multiple_of(2) {
                perf.bend_request.postpone(bend);
                wanted = current;
            }
        }
        let Some(bend) = wanted else {
            if !perf.bend_request.is_set() {
                perf.aim = None;
            }
            if let Some(b) = perf.bent.take() {
                b.sounding.with(perf.over).morph_into(&perf.sounding.with(perf.over), t, out);
                perf.rejoining = true;
                self.tracks[t].trem_heard |= b.runtime.trem_heard;
            }
            return;
        };
        let fresh = perf.bent.is_none();
        let b = perf.bent.get_or_insert_with(|| {
            let mut trail = perf.trail;
            let len = if let Bend::Loop(n) = bend { n as usize } else { 1 };
            // Where in the loop it would be by now, had it started right after the step aimed at
            let mut step = 0;
            if bend.starts_on_eighth() || (perf.aim == Some(Aim::Next) && bend != Bend::Reverse) {
                // Repeat the step that is only now starting, not the one before it
                trail.copy_within(0..TRAIL_LEN - 1, 1);
                trail[0] = StepPos::of(&tr.head);
                step = len - 1;
            } else if let (Some(Aim::Back(back)), Bend::Loop(_) | Bend::Roll(_)) = (perf.aim, bend) {
                trail.copy_within(back.., 0);
                step = back;
            }
            BentTrack {
                bend,
                step,
                pos: trail[0],
                jumped: true,
                trail,
                runtime: tr.clone(),
                sounding: perf.sounding,
            }
        });
        perf.aim = None;
        if b.bend != bend {
            b.bend = bend;
            b.step = 0;
        }
        match bend {
            Bend::Loop(_) | Bend::Roll(_) => {
                let len = if let Bend::Loop(n) = bend { (n as usize).clamp(1, TRAIL_LEN) } else { 1 };
                b.pos = b.trail[len - 1 - b.step % len];
                b.jumped = fresh || b.step % len == 0;
            }
            Bend::Reverse => {
                b.pos.step_back(self.mode, project, t);
                b.jumped = true;
            }
        }
        b.step += 1;
    }

    /// Starts, changes or ends the effects on top of a track. Runs on each step after its bend is
    /// settled, and between steps to start those that were just pressed.
    fn advance_fx(&mut self, t: usize, on_step: bool, out: &mut Vec<SeqEvent>) {
        let head = self.tracks[t].head;
        let perf = &mut self.perform[t];
        let mut over = Overlay::of_roll(perf.bent.as_ref().and_then(|b| b.bend.stutter()));
        let mut latest_time = 0;
        let mut caught = None;
        for layer in &mut perf.fx {
            let on = if on_step {
                layer.request.take(head.active, self.global_tick, layer.on)
            } else if layer.at_once {
                // Left for the next step to take too, so that a tap is never too short to hear
                layer.request.peek()
            } else {
                layer.on
            };
            layer.at_once = false;
            if on != layer.on {
                layer.on = on;
                layer.start = self.global_tick - u64::from(head.tick_in_step);
            }
            let Some(fx) = on else {
                if !layer.request.is_set() {
                    layer.caught = None;
                }
                continue;
            };
            if Sounding::is_time(fx.cmd()) {
                if layer.press < latest_time {
                    continue;
                }
                latest_time = layer.press;
                caught = layer.caught.filter(|_| fx.info().catches());
            }
            over.add(fx);
        }
        if over != perf.over {
            if let Some(at) = caught.filter(|_| over.time() != perf.over.time()) {
                out.push(SeqEvent::RollerCatch { track: t, frames_ago: self.frames - at });
            }
            let under = perf.bent.as_ref().map_or(perf.sounding, |b| b.sounding);
            under.with(perf.over).morph_fx(&under.with(over), t, out);
            perf.over = over;
        }
    }

    /// Starts repeating live effects over when their time is up, in step with the song.
    fn repeat_fx(&self, t: usize, out: &mut Vec<SeqEvent>) {
        for layer in &self.perform[t].fx {
            let Some(fx) = layer.on else { continue };
            let held = self.global_tick - layer.start;
            if held > 0 && fx.repeat_ticks().is_some_and(|every| held.is_multiple_of(every)) {
                out.push(SeqEvent::RollerFx { track: t, cmd: fx.cmd(), val: fx.val() });
            }
        }
    }

    /// Notes what a track's events since `from` leave sounding, keeping PERFORM's effects on top.
    fn absorb(&mut self, t: usize, sounding: &mut Sounding, from: usize, out: &mut Vec<SeqEvent>) {
        let over = self.perform[t].over;
        if over == Overlay::default() {
            sounding.absorb(&out[from..]);
        } else {
            self.scratch.clear();
            self.scratch.extend(out.drain(from..));
            sounding.absorb_under(over, &self.scratch, t, out);
        }
    }

    fn advance_step(&mut self, project: &Project, t: usize) {
        let tr = &mut self.tracks[t];
        tr.head.groove_step = tr.head.groove_step.wrapping_add(1);
        let g = (tr.head.groove as usize).min(project.grooves.len() - 1);
        tr.head.ticks_for_step = project.grooves[g].ticks_at(tr.head.groove_step);

        tr.head.phrase_row = tr.hop_to.take().map_or(tr.head.phrase_row + 1, usize::from);
        if tr.head.phrase_row < PHRASE_STEPS {
            return;
        }
        tr.head.phrase_row = 0;

        match self.mode {
            PlayMode::Phrase { .. } => {
                // Loop current phrase
            }
            PlayMode::Live | PlayMode::Song if tr.head.is_loose() => {}
            PlayMode::Chain { chain, .. } => {
                let c = &project.chains[chain as usize];
                let len = c.active_len().max(1);
                tr.head.chain_row = (tr.head.chain_row + 1) % len;
                tr.head.phrase = c.rows[tr.head.chain_row].phrase;
            }
            PlayMode::Live => {
                // Loop this cell, picking up any edits made to it since
                let phrase_at = |chain: u8, row: usize| {
                    project.chains.get(chain as usize).map_or(EMPTY_U8, |c| c.rows[row].phrase)
                };
                let next = tr.head.chain_row + 1;
                if next < CHAIN_STEPS && phrase_at(tr.head.chain, next) != EMPTY_U8 {
                    tr.head.chain_row = next;
                } else {
                    let cell = project.song[tr.head.song_row][t];
                    if phrase_at(cell, 0) != EMPTY_U8 {
                        tr.head.chain = cell;
                    }
                    tr.head.chain_row = 0;
                }
                tr.head.phrase = phrase_at(tr.head.chain, tr.head.chain_row);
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
                    tr.came_round = true;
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
            if self.tracks[t].head.tick_in_step == 0 {
                let perf = &mut self.perform[t];
                perf.trail.copy_within(0..TRAIL_LEN - 1, 1);
                perf.trail[0] = StepPos::of(&self.tracks[t].head);
                perf.trail_at.copy_within(0..TRAIL_LEN - 1, 1);
                perf.trail_at[0] = Some(self.frames);
            }
            let Some(mut bent) = self.perform[t].bent.take() else {
                let from = out.len();
                self.process_track_tick(project, t, out);
                let perf = &mut self.perform[t];
                if std::mem::take(&mut perf.rejoining) && perf.sounding.note_on {
                    let pos = perf.trail[0];
                    self.resume_sample(project, t, pos, from, out);
                }
                let mut sounding = self.perform[t].sounding;
                self.absorb(t, &mut sounding, from, out);
                self.perform[t].sounding = sounding;
                continue;
            };

            // The real track runs on as the ghost. Its tempo changes still count; its sound doesn't.
            let mut ghost_events = std::mem::take(&mut self.scratch);
            ghost_events.clear();
            self.process_track_tick(project, t, &mut ghost_events);
            self.perform[t].sounding.absorb(&ghost_events);
            self.scratch = ghost_events;

            let clock = self.tracks[t].head;
            let bpm = self.bpm;
            std::mem::swap(&mut self.tracks[t], &mut bent.runtime);
            std::mem::swap(&mut self.rng_state, &mut self.bend_rng_state);
            let head = &mut self.tracks[t].head;
            bent.pos.put(head);
            head.tick_in_step = clock.tick_in_step;
            head.ticks_for_step = clock.ticks_for_step;
            let from = out.len();
            self.process_track_tick(project, t, out);
            if clock.tick_in_step == 0 && bent.jumped {
                self.resume_sample(project, t, bent.pos, from, out);
            }
            self.absorb(t, &mut bent.sounding, from, out);
            std::mem::swap(&mut self.rng_state, &mut self.bend_rng_state);
            std::mem::swap(&mut self.tracks[t], &mut bent.runtime);
            self.bpm = bpm;
            self.perform[t].bent = Some(bent);
        }
    }

    /// After a jump to `pos`, restarts the sample that would still be ringing there from an earlier
    /// row. Without this, looping the middle of a long break would just let it play on.
    /// Does nothing if the events since `from` already started or stopped a note.
    fn resume_sample(
        &self,
        project: &Project,
        t: usize,
        mut pos: StepPos,
        from: usize,
        out: &mut Vec<SeqEvent>,
    ) {
        const MAX_STEPS_BACK: usize = 64;
        let triggers = |e: &SeqEvent| {
            matches!(e, SeqEvent::NoteOn { .. } | SeqEvent::NoteOff { .. } | SeqEvent::NoteCut { .. })
        };
        if out[from..].iter().any(triggers) {
            return;
        }
        let groove = &project.grooves[self.tracks[t].head.groove as usize];
        let mut ticks_in = 0u32;
        let mut found = None;
        let mut moved = None; // the last jump since the note, and how long ago
        let (mut instrument, mut velocity) = (EMPTY_U8, EMPTY_U8);
        for _ in 0..MAX_STEPS_BACK {
            pos.step_back(self.mode, project, t);
            let Some(phrase) = project.phrases.get(pos.phrase as usize) else { return };
            let row = phrase.rows[pos.phrase_row];
            let fx = |cmd: FxCmd| row.fx.iter().find(|f| f.cmd == cmd).map(|f| f.val);
            if found.is_none() {
                ticks_in += groove.ticks_at(pos.phrase_row) as u32;
                if row.note == NOTE_OFF || fx(FxCmd::Kil).is_some() {
                    return;
                }
                // Glides don't retrigger, and a note left to chance may not have played
                let certain = fx(FxCmd::Prb).is_none_or(|p| p == 0xFF);
                let late = fx(FxCmd::Del).unwrap_or(0) as u32;
                if row.note != EMPTY_U8 && certain && fx(FxCmd::Prt).is_none() {
                    ticks_in = ticks_in.saturating_sub(late);
                    found = Some((row, pos));
                } else if certain && moved.is_none() {
                    moved = Jump::on_row(&row.fx).map(|j| (j, ticks_in.saturating_sub(late)));
                }
            }
            if found.is_some() {
                if instrument == EMPTY_U8 {
                    instrument = row.instrument;
                }
                if velocity == EMPTY_U8 {
                    velocity = row.velocity;
                }
                if instrument != EMPTY_U8 && velocity != EMPTY_U8 {
                    break;
                }
            }
        }
        let Some((row, at)) = found else { return };
        let is_sampler = project
            .instruments
            .get(instrument as usize)
            .is_some_and(|i| i.kind == InstrumentKind::Sampler);
        if !is_sampler {
            return;
        }
        let transpose = project.chains.get(at.chain as usize).map_or(0, |c| c.rows[at.chain_row].transpose);
        let fx = |cmd: FxCmd| row.fx.iter().find(|f| f.cmd == cmd).map(|f| f.val);
        let resume = SeqEvent::SampleResume {
            track: t,
            instrument,
            note: (row.note as i16 + transpose as i16).clamp(0, 127) as f32,
            velocity: velocity.min(0x7F) as f32 / 127.0,
            jump: moved.map(|m| m.0).or(Jump::on_row(&row.fx)),
            reverse: fx(FxCmd::Rev).filter(|&v| v < 2).map(|v| v == 0),
            beat_sync_lines: fx(FxCmd::Bsy).map(u16::from),
            ticks_in,
            since_jump: moved.map_or(ticks_in, |m| m.1),
        };
        out.insert(from, resume); // before this row's own FX
    }

    fn process_track_tick(&mut self, project: &Project, t: usize, out: &mut Vec<SeqEvent>) {
        let tick = self.tracks[t].head.tick_in_step;
        if tick == 0 {
            self.process_step_start(project, t, out);
        }
        self.process_continuous_tick(project, t, tick, out);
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
            tr.trem_speed = 0;
            tr.trem_depth = 0;
            tr.vol_slide_per_tick = 0.0;
            tr.flt_slide_per_tick = 0.0;
            tr.tmb_slide_per_tick = 0.0;
            tr.clr_slide_per_tick = 0.0;
            tr.kill_tick = None;
            tr.off_tick = None;
            tr.delay_tick = None;
            tr.delayed_note = None;
            tr.delayed_jump = None;
            tr.retrig_interval = 0;
            tr.retrig_count = 0;
        }

        // Pre-scan FX for probability (PRB), delay (DEL), portamento (PRT), jumps (OFS, SLC), rev (REV), beat-sync (BSY), hop (HOP)
        let mut prob: Option<u8> = None;
        let mut delay: Option<u8> = None;
        let mut has_porta = false;
        let jump = Jump::on_row(&row.fx);
        let mut reverse: Option<bool> = None;
        let mut beat_sync_lines: Option<u16> = None;
        let mut hop_target: Option<u8> = None;

        for fx in row.fx {
            match fx.cmd {
                FxCmd::Prb => prob = Some(fx.val),
                FxCmd::Del => delay = Some(fx.val),
                FxCmd::Prt => has_porta = true,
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
                self.tracks[t].off_tick = Some(d);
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
                    Some((inst_id, final_note, vel, jump, reverse, beat_sync_lines));
            } else {
                self.tracks[t].base_note = final_note as f32;
                self.tracks[t].current_note = final_note as f32;
                self.tracks[t].target_note = final_note as f32;
                self.tracks[t].last_jump = jump;
                self.tracks[t].restart_tremolo();
                out.push(SeqEvent::NoteOn {
                    track: t,
                    instrument: inst_id,
                    note: final_note as f32,
                    velocity: vel,
                    jump,
                    reverse,
                    beat_sync_lines,
                });
            }
        }

        // Without a new note, a jump moves whatever is already playing
        let new_note = row.note != EMPTY_U8 && !(has_porta && row.note != NOTE_OFF);
        if let Some(jump) = jump.filter(|_| !new_note) {
            if let Some(d) = delay.filter(|&v| v > 0) {
                self.tracks[t].delay_tick = Some(d);
                self.tracks[t].delayed_jump = Some(jump);
            } else {
                self.tracks[t].last_jump = Some(jump);
                out.push(SeqEvent::SampleJump { track: t, jump });
            }
        }

        // Apply all FX slots on step start
        for fx in row.fx {
            self.apply_fx_slot(project, t, fx, out);
        }

        self.tracks[t].hop_to = hop_target;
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
            FxCmd::None | FxCmd::Prb | FxCmd::Del | FxCmd::Hop | FxCmd::Bsy => {}
            FxCmd::Ofs | FxCmd::Slc => {} // see Jump::on_row
            FxCmd::Arp => {
                self.tracks[t].arp_x = hi as i8;
                self.tracks[t].arp_y = lo as i8;
            }
            FxCmd::Kil => {
                if val == 0 {
                    out.push(SeqEvent::NoteCut { track: t });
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
            FxCmd::Psl => {
                self.tracks[t].slide_per_tick = (val as i16 - 0x80) as f32 / 16.0;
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
                // 64ths, as in modules: F empties a full note in 5 ticks
                let up = (hi as f32) / 64.0;
                let dn = (lo as f32) / 64.0;
                self.tracks[t].vol_slide_per_tick = up - dn;
            }
            FxCmd::Trm => {
                self.tracks[t].trem_speed = hi;
                self.tracks[t].trem_depth = lo;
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
            FxCmd::Hrm => {
                out.push(SeqEvent::SetHarmonic { track: t, harmonic: (val as f32) / 255.0 });
            }
            _ if fx.cmd.osc_param().is_some() => {
                let (param, which) = fx.cmd.osc_param().unwrap();
                out.push(SeqEvent::SetOsc { track: t, param, which, val });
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
                // From here on, 0 is off for every Roller effect
                let val = if cmd.is_off(val) { 0 } else { val };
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
                if let Some((inst_id, note, vel, jump, rev, bsy)) = self.tracks[t].delayed_note.take()
                {
                    self.tracks[t].base_note = note as f32;
                    self.tracks[t].current_note = note as f32;
                    self.tracks[t].target_note = note as f32;
                    self.tracks[t].last_jump = jump;
                    self.tracks[t].restart_tremolo();
                    out.push(SeqEvent::NoteOn {
                        track: t,
                        instrument: inst_id,
                        note: note as f32,
                        velocity: vel,
                        jump,
                        reverse: rev,
                        beat_sync_lines: bsy,
                    });
                }
                if let Some(jump) = self.tracks[t].delayed_jump.take() {
                    self.tracks[t].last_jump = Some(jump);
                    out.push(SeqEvent::SampleJump { track: t, jump });
                }
            }
        }

        if self.tracks[t].off_tick == Some(tick) {
            out.push(SeqEvent::NoteOff { track: t });
        }

        // Kill / cut note
        if self.tracks[t].kill_tick == Some(tick) {
            out.push(SeqEvent::NoteCut { track: t });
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
                    jump: self.tracks[t].last_jump, // roll the slice, not the whole sample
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

        // Back at zero, the note still has to be told to return
        if self.tracks[t].table_transpose != 0 || self.tracks[t].table_heard != 0 {
            pitch_dirty = true;
        }

        if pitch_dirty {
            self.tracks[t].table_heard = self.tracks[t].table_transpose;
            let note = (self.tracks[t].current_note
                + arp_semi
                + vib_semi
                + self.tracks[t].table_transpose as f32)
                .clamp(0.0, 127.0);
            out.push(SeqEvent::SetPitch { track: t, note });
        }

        // Volume / Filter / Timbre / Color slides
        let tr = &mut self.tracks[t];
        let slides = tick > 0 && tr.vol_slide_per_tick != 0.0;
        if slides {
            tr.volume = (tr.volume + tr.vol_slide_per_tick).clamp(0.0, 1.0);
        }
        if tr.trem_speed > 0 && tr.trem_depth > 0 {
            // As in modules: 64 steps a cycle, each depth step is 4/64 of full volume, and it holds
            // on the first tick. The volume underneath stays as it was
            if tick > 0 {
                let swing = (tr.trem_pos as f32 * std::f32::consts::TAU / 64.0).sin();
                let volume = (tr.volume + swing * tr.trem_depth as f32 / 16.0).clamp(0.0, 1.0);
                tr.trem_pos = (tr.trem_pos + tr.trem_speed) % 64;
                tr.trem_heard = true;
                out.push(SeqEvent::SetVolume { track: t, volume });
            }
        } else if slides || tr.trem_heard {
            tr.trem_heard = false;
            out.push(SeqEvent::SetVolume { track: t, volume: tr.volume });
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
