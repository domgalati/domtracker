//! Building blocks for PERFORM: bending one track's playhead while its true position keeps running.
//!
//! The real track never stops. While a track is bent, the sequencer runs it silently (the "ghost")
//! and plays a bent copy instead, so letting go lands exactly where the song would have been.

use crate::fx::FxCmd;
use crate::model::{Project, EMPTY_U8, PHRASE_STEPS, SONG_ROWS, TRACK_COUNT};
use crate::sequencer::{PlayMode, SeqEvent, TrackPlayhead};

/// Steps of history kept per track, and so the longest possible loop.
pub const TRAIL_LEN: usize = 16;

/// Sequencer ticks in a 4-beat bar.
pub const TICKS_PER_BAR: u64 = 96;

/// When a move pressed on PERFORM starts. Letting one go always ends it on the next step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Quantize {
    /// Straight away for effects, and on the track's next step for bends.
    #[default]
    Off,
    Eighth,
    Quarter,
    Half,
    Bar,
}

impl Quantize {
    pub const ALL: [Quantize; 5] =
        [Quantize::Off, Quantize::Eighth, Quantize::Quarter, Quantize::Half, Quantize::Bar];

    /// Also how it's written in the settings file.
    pub fn name(self) -> &'static str {
        match self {
            Quantize::Off => "OFF",
            Quantize::Eighth => "1/8",
            Quantize::Quarter => "1/4",
            Quantize::Half => "1/2",
            Quantize::Bar => "BAR",
        }
    }

    /// The next one, going around from the last to the first.
    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }

    /// The first tick that a move pressed at `now` may start on. Moves only ever start on a step, so
    /// with a groove that has none there, it's the first step after it.
    pub(crate) fn start_after(self, now: u64) -> u64 {
        let every = match self {
            Quantize::Off => return now,
            Quantize::Eighth => TICKS_PER_BAR / 8,
            Quantize::Quarter => TICKS_PER_BAR / 4,
            Quantize::Half => TICKS_PER_BAR / 2,
            Quantize::Bar => TICKS_PER_BAR,
        };
        (now / every + 1) * every
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bend {
    /// Repeat the last N steps that were played.
    Loop(u8),
    /// Repeat only the first 1/N of the last step.
    Roll(u8),
    /// Walk the pattern backwards. The samples themselves still play forwards.
    Reverse,
}

impl Bend {
    /// The lengths offered on PERFORM, shortest first.
    pub const LOOPS: [Bend; 8] = [
        Bend::Roll(4),
        Bend::Roll(2),
        Bend::Loop(1),
        Bend::Loop(2),
        Bend::Loop(3),
        Bend::Loop(4),
        Bend::Loop(6),
        Bend::Loop(8),
    ];

    /// The length in steps, for moves that have one.
    pub fn amount(self) -> String {
        match self {
            Bend::Loop(n) => n.to_string(),
            Bend::Roll(n) => format!("1/{n}"),
            Bend::Reverse => String::new(),
        }
    }

    /// The sequencer can't repeat less than a step, so rolls loop one step and stutter its sound.
    pub(crate) fn stutter(self) -> Option<(FxCmd, u8)> {
        match self {
            Bend::Roll(2) => Some((FxCmd::Stu, 0x40)), // 1/32
            Bend::Roll(_) => Some((FxCmd::Stu, 0x50)), // 1/64
            Bend::Loop(_) | Bend::Reverse => None,
        }
    }

    /// The 1/32 roll waits for the next 1/8 note, because it's hard to hit in time by hand.
    pub(crate) fn starts_on_eighth(self) -> bool {
        self == Bend::Roll(2)
    }

    pub fn name(self) -> String {
        match self {
            Bend::Loop(_) | Bend::Roll(_) => format!("LOOP {}", self.amount()),
            Bend::Reverse => "REVERSE".to_string(),
        }
    }
}

/// A Roller effect played live on top of whatever the track is already doing: one of `FxMove::ALL`
/// and how its two settings stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveFx {
    /// Index into `FxMove::ALL`.
    pub id: u8,
    amount: u8,
    shape: u8,
}

impl LiveFx {
    pub fn info(self) -> &'static FxMove {
        &FxMove::ALL[self.id as usize]
    }

    pub fn cmd(self) -> FxCmd {
        match self.info().upper {
            Some((from, cmd)) if self.shape as usize >= from => cmd,
            _ => self.info().cmd,
        }
    }

    /// The main setting in musical terms, such as "1/16".
    pub fn amount(self) -> &'static str {
        self.info().amounts[self.amount as usize].0
    }

    pub fn val(self) -> u8 {
        let val = self.info().amounts[self.amount as usize].1;
        // A shape with a command of its own is sent beside this one
        if self.info().shape_cmd.is_some() { val } else { val | self.shape_val() }
    }

    fn shape_val(self) -> u8 {
        self.info().shapes.get(self.shape as usize).map_or(0, |s| s.1)
    }

    /// How often the effect starts over while it's held, in ticks. Only the filter sweeps do, so
    /// the track doesn't stay muffled or thin once the filter has arrived. Their time nibble is only
    /// close to a musical length, so this rounds to the 1/2, 1, 2 or 4 beats PERFORM shows.
    pub(crate) fn repeat_ticks(self) -> Option<u64> {
        let time = u64::from(self.val() & 0x0F);
        matches!(self.cmd(), FxCmd::Lps | FxCmd::Hps).then(|| (TICKS_PER_BAR / 16) << ((time * 4 + 7) / 15))
    }
}

/// Three octaves for the comb filter and the resonator to ring at.
#[rustfmt::skip]
const NOTES: Values = &[
    ("C-2", 0x24), ("C#2", 0x25), ("D-2", 0x26), ("D#2", 0x27), ("E-2", 0x28), ("F-2", 0x29),
    ("F#2", 0x2A), ("G-2", 0x2B), ("G#2", 0x2C), ("A-2", 0x2D), ("A#2", 0x2E), ("B-2", 0x2F),
    ("C-3", 0x30), ("C#3", 0x31), ("D-3", 0x32), ("D#3", 0x33), ("E-3", 0x34), ("F-3", 0x35),
    ("F#3", 0x36), ("G-3", 0x37), ("G#3", 0x38), ("A-3", 0x39), ("A#3", 0x3A), ("B-3", 0x3B),
    ("C-4", 0x3C), ("C#4", 0x3D), ("D-4", 0x3E), ("D#4", 0x3F), ("E-4", 0x40), ("F-4", 0x41),
    ("F#4", 0x42), ("G-4", 0x43), ("G#4", 0x44), ("A-4", 0x45), ("A#4", 0x46), ("B-4", 0x47),
    ("C-5", 0x48),
];

type Values = &'static [(&'static str, u8)];

/// Steps through the first digit of a value, for settings without a musical unit.
const HIGH: Values = &[
    ("1", 0x10), ("2", 0x30), ("3", 0x50), ("4", 0x70), ("5", 0x90), ("6", 0xB0), ("7", 0xD0), ("8", 0xF0),
];
/// The same for the second digit.
const LOW: Values = &[
    ("1", 0x01), ("2", 0x03), ("3", 0x05), ("4", 0x07), ("5", 0x09), ("6", 0x0B), ("7", 0x0D), ("8", 0x0F),
];
const SWEEP_TIMES: Values = &[("1/2BT", 0x04), ("1 BT", 0x07), ("2 BT", 0x0B), ("4 BT", 0x0F)];
const TAPE_TIMES: Values = &[("1/2BT", 0x02), ("1 BT", 0x04), ("2 BT", 0x08), ("4 BT", 0x10)];
const THROWS: Values = &[("LOW", 0x60), ("MID", 0xC0), ("HIGH", 0xFF)];

/// An effect offered on PERFORM: a Roller command, and the values worth reaching for live.
#[derive(Debug)]
pub struct FxMove {
    /// At most 9 letters, to fit on a pad.
    pub name: &'static str,
    pub cmd: FxCmd,
    /// What left and right change.
    pub amount_name: &'static str,
    pub amounts: Values,
    pub default: usize,
    /// What up and down change. Empty if the effect has one setting.
    pub shape_name: &'static str,
    pub shapes: Values,
    pub shape_default: usize,
    /// The command that sets the shape, if it isn't a digit of `cmd`. Its value 0 leaves the song's.
    pub shape_cmd: Option<FxCmd>,
    /// From this shape up, another command is played instead of `cmd`.
    pub upper: Option<(usize, FxCmd)>,
}

impl FxMove {
    pub const COUNT: usize = 22;

    /// How many tracks can play this at once on PERFORM. `FREEZE` costs the TrimUI Brick the most,
    /// and made the sound drop out on more than six.
    pub fn most_tracks(&self) -> usize {
        if self.cmd == FxCmd::Frz { 6 } else { TRACK_COUNT }
    }

    /// Whether it repeats one step, the one its pad was pressed for. The others start from whatever
    /// plays next, or are about more than one step.
    pub fn catches(&self) -> bool {
        matches!(self.cmd, FxCmd::Stu | FxCmd::Rpt)
    }

    const fn new(
        name: &'static str,
        cmd: FxCmd,
        (amount_name, amounts, default): (&'static str, Values, usize),
        (shape_name, shapes, shape_default): (&'static str, Values, usize),
    ) -> Self {
        Self { name, cmd, amount_name, amounts, default, shape_name, shapes, shape_default, shape_cmd: None, upper: None }
    }

    const fn shaped_by(mut self, cmd: FxCmd) -> Self {
        self.shape_cmd = Some(cmd);
        self
    }

    const fn switching_at(mut self, shape: usize, cmd: FxCmd) -> Self {
        self.upper = Some((shape, cmd));
        self
    }

    /// For effects with a single setting.
    const NO_SHAPE: (&'static str, Values, usize) = ("", &[], 0);

    #[rustfmt::skip]
    pub const ALL: [FxMove; Self::COUNT] = [
        // Replay what the track just played. One of these is heard at a time
        Self::new("SHUFFLE", FxCmd::Rnd,
            ("SLICE", &[("1/4", 0xC0), ("1/8", 0x10), ("1/16", 0x40), ("1/32", 0x80)], 2),
            ("RANGE", &[("2", 0x00), ("4", 0x02), ("8", 0x06), ("16", 0x0E)], 2)),
        Self::new("STUTTER", FxCmd::Stu,
            ("RATE", &[("1/8", 0x20), ("1/16", 0x30), ("1/32", 0x40), ("1/64", 0x50), ("1/128", 0x70),
                ("1/256", 0x90), ("1/512", 0xB0), ("BUZZ", 0xD0)], 1),
            ("GATE", LOW, 7)),
        Self::new("TAPE STOP", FxCmd::Tps, ("TIME", TAPE_TIMES, 1), Self::NO_SHAPE),
        Self::new("FREEZE", FxCmd::Frz,
            ("GRAIN", &[("TINY", 0x40), ("MID", 0x80), ("BIG", 0xF0)], 1),
            ("SCATTER", &[("OFF", 0x00), ("LOW", 0x04), ("MID", 0x08), ("HIGH", 0x0F)], 1)),
        Self::new("PITCH RPT", FxCmd::Rpt,
            ("DOWN/UP", &[("-7", 0x10), ("-5", 0x30), ("-3", 0x50), ("-2", 0x60), ("-1", 0x70), ("+1", 0x90),
                ("+2", 0xA0), ("+3", 0xB0), ("+5", 0xD0), ("+7", 0xF0)], 6),
            ("LENGTH", &[("1/32", 0x06), ("1/16", 0x03), ("1/8", 0x00), ("1/4", 0x09), ("1/2", 0x0F)], 1)),
        Self::new("STRETCH", FxCmd::Aka, ("STRETCH", LOW, 3), ("GRAIN", HIGH, 4)),
        Self::new("SILK", FxCmd::Slk, ("STRETCH", HIGH, 3), ("FLANGE", LOW, 3)),
        // Change the tone
        Self::new("DRIVE", FxCmd::Drv, ("GAIN", HIGH, 3), ("TONE", LOW, 2)),
        Self::new("CRUSH", FxCmd::Cru,
            ("BITS", &[("LOW", 0x60), ("MID", 0xA0), ("HIGH", 0xD0)], 1),
            ("RATE", &[("OFF", 0x00), ("LOW", 0x04), ("MID", 0x08), ("HIGH", 0x0C)], 2)),
        Self::new("FILTER", FxCmd::Lps, ("TIME", SWEEP_TIMES, 2),
            ("LP/HP", &[("LP4", 0xF0), ("LP3", 0xC0), ("LP2", 0x90), ("LP1", 0x60),
                ("HP1", 0x30), ("HP2", 0x60), ("HP3", 0x90), ("HP4", 0xC0)], 1))
            .switching_at(4, FxCmd::Hps),
        Self::new("WOBBLE", FxCmd::Wob,
            ("RATE", &[("1/2", 0x10), ("1/4", 0x40), ("1/8", 0x70), ("1/16", 0xA0), ("1/32", 0xD0)], 2),
            ("RESONANCE", LOW, 4)),
        Self::new("COMB", FxCmd::Cmb, ("NOTE", NOTES, 12),
            ("RING", &[("SONG", 0x00), ("SHORT", 0x80), ("MID", 0xC0), ("LONG", 0xFF)], 0))
            .shaped_by(FxCmd::Cmf),
        Self::new("RESONATE", FxCmd::Rsn, ("NOTE", NOTES, 12),
            ("RING", &[("SONG", 0x00), ("SHORT", 0x43), ("MID", 0x48), ("LONG", 0x4C), ("MAX", 0x4F)], 0))
            .shaped_by(FxCmd::Rsd),
        Self::new("RING MOD", FxCmd::Rng, ("FREQUENCY", HIGH, 3), ("DRIFT", LOW, 1)),
        Self::new("DETUNE", FxCmd::Det, ("CENTS", HIGH, 3), ("WIDTH", LOW, 7)),
        Self::new("PITCH", FxCmd::Shf,
            ("INTERVAL", &[("-12", 0x10), ("-7", 0x20), ("-5", 0x30), ("+3", 0xB0), ("+5", 0x40), ("+7", 0x50),
                ("+12", 0x60), ("+24", 0x70)], 6),
            ("MIX", &[("25%", 0x04), ("50%", 0x08), ("75%", 0x0B), ("100%", 0x0F)], 3)),
        Self::new("JET", FxCmd::Jet,
            ("RATE", &[("16BT", 0x10), ("8BT", 0x40), ("4BT", 0x70), ("2BT", 0xA0), ("1BT", 0xD0)], 2),
            ("FEEDBACK", &[("LOW", 0x06), ("MID", 0x0A), ("HIGH", 0x0F)], 1)),
        // Chop, pan or throw the sound
        Self::new("GATE", FxCmd::Gat,
            ("RATE", &[("1/8", 0x20), ("1/16", 0x40), ("1/32", 0x80), ("1/64", 0xC0)], 1),
            ("GAP", &[("10%", 0x00), ("25%", 0x03), ("50%", 0x08), ("75%", 0x0C), ("90%", 0x0F)], 2)),
        Self::new("PAN CHOP", FxCmd::Pch,
            ("RATE", &[("1/4", 0x10), ("1/8", 0x40), ("1/16", 0x70), ("1/32", 0xA0), ("1/64", 0xD0)], 2),
            ("WIDTH", LOW, 7)),
        Self::new("SKIP", FxCmd::Skp,
            ("STEP", &[("1/4", 0x10), ("1/8", 0x50), ("1/16", 0x90), ("1/32", 0xD0)], 2),
            ("EVERY", &[("2ND", 0x02), ("3RD", 0x07), ("4TH", 0x0C)], 1)),
        Self::new("ECHO", FxCmd::Eht, ("SEND", THROWS, 1), Self::NO_SHAPE),
        Self::new("REVERB", FxCmd::Rvt, ("SEND", THROWS, 1), Self::NO_SHAPE),
    ];

    /// Where a command is in `ALL`.
    pub fn index_of(cmd: FxCmd) -> usize {
        Self::ALL.iter().position(|m| m.cmd == cmd).expect("on PERFORM")
    }

    /// The effect at `id` with its settings at these places in `amounts` and `shapes`.
    pub fn live(id: usize, amount: usize, shape: usize) -> LiveFx {
        let m = &Self::ALL[id];
        LiveFx {
            id: id as u8,
            amount: amount.min(m.amounts.len() - 1) as u8,
            shape: shape.min(m.shapes.len().saturating_sub(1)) as u8,
        }
    }
}

/// Something a `Request` can ask for.
pub(crate) trait Playable: Copy {
    /// Whether going from `self` to `other` only changes a setting, which never waits.
    fn same_move(self, other: Self) -> bool;
}

impl Playable for Bend {
    fn same_move(self, other: Self) -> bool {
        (self == Bend::Reverse) == (other == Bend::Reverse)
    }
}

impl Playable for LiveFx {
    fn same_move(self, other: Self) -> bool {
        self.id == other.id
    }
}

/// What the player has asked one track to do. It is picked up on the track's next step, or on the
/// first one from `start_at` if it isn't playing yet.
#[derive(Debug, Clone)]
pub(crate) struct Request<T> {
    pub wanted: Option<T>,
    /// Set on every press so that even a tap shorter than one step is heard.
    tapped: Option<T>,
    regroup_at: Option<u64>,
    start_at: u64,
}

impl<T> Default for Request<T> {
    fn default() -> Self {
        Self { wanted: None, tapped: None, regroup_at: None, start_at: 0 }
    }
}

impl<T: Playable> Request<T> {
    pub fn set(&mut self, wanted: Option<T>) {
        self.wanted = wanted;
        if wanted.is_some() {
            self.tapped = wanted;
            self.regroup_at = None;
        }
    }

    /// Like `set`, but it waits for the tick `at` to start.
    pub fn start(&mut self, wanted: T, at: u64) {
        self.set(Some(wanted));
        self.start_at = at;
    }

    /// What is waiting for its time to start, if anything is. `current` is what's playing.
    pub fn waiting(&self, now: u64, current: Option<T>) -> Option<T> {
        let next = self.peek()?;
        (now < self.start_at && !current.is_some_and(|c| c.same_move(next))).then_some(next)
    }

    /// What `take` would return if it weren't waiting, leaving it to be taken too.
    pub fn peek(&self) -> Option<T> {
        self.tapped.or(self.wanted)
    }

    /// Puts off something `take` returned until a later step, even if it's let go before then.
    pub fn postpone(&mut self, wanted: T) {
        self.tapped = Some(wanted);
    }

    pub fn regroup(&mut self, at: u64) {
        self.regroup_at = Some(at);
    }

    /// Whether the next `take` will return something, if nothing changes first.
    pub fn is_set(&self) -> bool {
        self.wanted.is_some() || self.tapped.is_some()
    }

    /// What to play for the step starting now, after `current`.
    pub fn take(&mut self, track_active: bool, now: u64, current: Option<T>) -> Option<T> {
        if !track_active || self.regroup_at.is_some_and(|at| now >= at) {
            *self = Self::default();
        }
        if self.waiting(now, current).is_some() {
            // What's playing goes on until then, unless everything has been let go
            return self.wanted.and(current);
        }
        self.tapped.take().or(self.wanted)
    }
}

/// Where in the song a step comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StepPos {
    pub song_row: usize,
    pub chain: u8,
    pub chain_row: usize,
    pub phrase: u8,
    pub phrase_row: usize,
}

impl StepPos {
    pub fn of(h: &TrackPlayhead) -> Self {
        Self {
            song_row: h.song_row,
            chain: h.chain,
            chain_row: h.chain_row,
            phrase: h.phrase,
            phrase_row: h.phrase_row,
        }
    }

    pub fn put(self, h: &mut TrackPlayhead) {
        h.song_row = self.song_row;
        h.chain = self.chain;
        h.chain_row = self.chain_row;
        h.phrase = self.phrase;
        h.phrase_row = self.phrase_row;
    }

    /// The last row that plays before a phrase repeats or moves on: its first HOP, or the end.
    fn last_row(project: &Project, phrase: u8) -> usize {
        project
            .phrases
            .get(phrase as usize)
            .and_then(|p| p.rows.iter().position(|r| r.fx.iter().any(|f| f.cmd == FxCmd::Hop)))
            .unwrap_or(PHRASE_STEPS - 1)
    }

    /// History for a track that has only just started: its first phrase, as if already looping.
    pub fn initial_trail(self, project: &Project) -> [StepPos; TRAIL_LEN] {
        let len = Self::last_row(project, self.phrase) + 1;
        std::array::from_fn(|i| StepPos { phrase_row: len - 1 - i % len, ..self })
    }

    /// One step back through the phrase, chain and song block, wrapping to the end of the block.
    pub fn step_back(&mut self, mode: PlayMode, project: &Project, track: usize) {
        if self.phrase_row > 0 {
            self.phrase_row -= 1;
            return;
        }
        let phrase_at = |chain: u8, row: usize| {
            project.chains.get(chain as usize).map_or(EMPTY_U8, |c| c.rows[row].phrase)
        };
        match mode {
            // A phrase started on its own only loops
            PlayMode::Live | PlayMode::Song if self.chain == EMPTY_U8 => {}
            PlayMode::Chain { chain, .. } => {
                let len = project.chains[chain as usize].active_len().max(1);
                self.chain_row = (self.chain_row + len - 1) % len;
                self.phrase = phrase_at(chain, self.chain_row);
            }
            PlayMode::Live => {
                let len = project.chains.get(self.chain as usize).map_or(1, |c| c.active_len().max(1));
                self.chain_row = (self.chain_row + len - 1) % len;
                self.phrase = phrase_at(self.chain, self.chain_row);
            }
            PlayMode::Song => {
                if self.chain_row > 0 {
                    self.chain_row -= 1;
                } else {
                    let filled = |row: usize| project.song[row][track] != EMPTY_U8;
                    let mut row = self.song_row;
                    if row > 0 && filled(row - 1) {
                        row -= 1;
                    } else {
                        while row + 1 < SONG_ROWS && filled(row + 1) {
                            row += 1;
                        }
                    }
                    if filled(row) {
                        self.song_row = row;
                        self.chain = project.song[row][track];
                    }
                    self.chain_row = project.chains.get(self.chain as usize).map_or(0, |c| {
                        c.rows.iter().take_while(|r| r.phrase != EMPTY_U8).count().saturating_sub(1)
                    });
                }
                self.phrase = phrase_at(self.chain, self.chain_row);
            }
            PlayMode::Phrase { .. } | PlayMode::Stopped => {}
        }
        self.phrase_row = Self::last_row(project, self.phrase);
    }
}

/// Everything PERFORM plays on top of the song's Roller effects, added up. Later additions win.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Overlay {
    time: Option<(FxCmd, u8)>,
    /// Indexed like `Sounding::colour`. 0 leaves the song's.
    colour: [u8; Sounding::SLOTS],
}

impl Overlay {
    /// A roll's stutter, which any other time effect takes over from.
    pub fn of_roll(stutter: Option<(FxCmd, u8)>) -> Self {
        Self { time: stutter, ..Self::default() }
    }

    /// The effect that replays the track, and its value.
    pub fn time(&self) -> Option<(FxCmd, u8)> {
        self.time
    }

    pub fn add(&mut self, fx: LiveFx) {
        self.set(fx.cmd(), fx.val());
        if let Some(cmd) = fx.info().shape_cmd {
            self.set(cmd, fx.shape_val());
        }
    }

    fn set(&mut self, cmd: FxCmd, val: u8) {
        if Sounding::is_time(cmd) {
            self.time = Some((cmd, val));
        } else {
            self.colour[cmd as usize - Sounding::FIRST] = val;
        }
    }

    /// Whether the song's `cmd` can't be heard under this. Only one time effect sounds at once, so
    /// any here hides all of the song's.
    fn hides(&self, cmd: FxCmd) -> bool {
        if Sounding::is_time(cmd) {
            return self.time.is_some();
        }
        self.colour.get((cmd as usize).wrapping_sub(Sounding::FIRST)).is_some_and(|&v| v != 0)
    }
}

/// Sound state that outlives a step: latched Roller FX, and whether a note is held.
/// Without this, a stutter switched on inside a loop could stay on after the track returns home.
#[derive(Debug, Clone, Copy)]
pub struct Sounding {
    pub note_on: bool,
    /// Only one Roller time effect runs at once; a new one replaces the last.
    time: Option<(FxCmd, u8)>,
    /// Stackable Roller effects, indexed by command. 0 = off.
    colour: [u8; Self::SLOTS],
}

impl Default for Sounding {
    fn default() -> Self {
        Self { note_on: false, time: None, colour: [0; Self::SLOTS] }
    }
}

impl Sounding {
    const FIRST: usize = FxCmd::Pre as usize;
    const SLOTS: usize = FxCmd::Fxo as usize - Self::FIRST;

    pub fn is_time(cmd: FxCmd) -> bool {
        (FxCmd::Stu as usize..Self::FIRST).contains(&(cmd as usize))
    }

    /// This state as it is heard with PERFORM's effects on top.
    pub(crate) fn with(mut self, over: Overlay) -> Self {
        self.time = over.time.or(self.time);
        for (mine, top) in self.colour.iter_mut().zip(over.colour) {
            if top != 0 {
                *mine = top;
            }
        }
        self
    }

    /// Like `absorb`, but also passes the events on to `out` without letting them disturb `over`.
    pub(crate) fn absorb_under(
        &mut self,
        over: Overlay,
        events: &[SeqEvent],
        track: usize,
        out: &mut Vec<SeqEvent>,
    ) {
        for ev in events {
            let before = *self;
            self.absorb(std::slice::from_ref(ev));
            match *ev {
                // FXO would clear the effects on top too, so switch the others off one by one
                SeqEvent::RollerFx { cmd: FxCmd::Fxo, .. } => {
                    before.with(over).morph_fx(&self.with(over), track, out);
                }
                SeqEvent::RollerFx { cmd, .. } if over.hides(cmd) => {}
                _ => out.push(*ev),
            }
        }
    }

    pub fn absorb(&mut self, events: &[SeqEvent]) {
        for ev in events {
            match *ev {
                SeqEvent::NoteOn { .. } | SeqEvent::SampleResume { .. } => self.note_on = true,
                SeqEvent::NoteOff { .. } | SeqEvent::NoteCut { .. } => self.note_on = false,
                SeqEvent::RollerFx { cmd: FxCmd::Fxo, .. } => {
                    self.time = None;
                    self.colour = [0; Self::SLOTS];
                }
                SeqEvent::RollerFx { cmd, val, .. } if (cmd as usize) >= Self::FIRST => {
                    self.colour[cmd as usize - Self::FIRST] = val;
                }
                SeqEvent::RollerFx { cmd, val, .. } => {
                    if val > 0 {
                        self.time = Some((cmd, val));
                    } else if self.time.is_some_and(|(c, _)| c == cmd) {
                        self.time = None;
                    }
                }
                _ => {}
            }
        }
    }

    /// Emits whatever turns this state into `target`, leaving matching effects undisturbed.
    pub fn morph_into(&self, target: &Sounding, track: usize, out: &mut Vec<SeqEvent>) {
        if self.note_on && !target.note_on {
            out.push(SeqEvent::NoteOff { track });
        }
        self.morph_fx(target, track, out);
    }

    /// The Roller half of `morph_into`.
    pub fn morph_fx(&self, target: &Sounding, track: usize, out: &mut Vec<SeqEvent>) {
        if self.time != target.time {
            if let Some((cmd, val)) = target.time.or(self.time.map(|(c, _)| (c, 0))) {
                out.push(SeqEvent::RollerFx { track, cmd, val });
            }
        }
        for &cmd in FxCmd::ALL {
            let i = (cmd as usize).wrapping_sub(Self::FIRST);
            if i < Self::SLOTS && self.colour[i] != target.colour[i] {
                out.push(SeqEvent::RollerFx { track, cmd, val: target.colour[i] });
            }
        }
    }
}
