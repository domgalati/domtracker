//! Building blocks for PERFORM: bending one track's playhead while its true position keeps running.
//!
//! The real track never stops. While a track is bent, the sequencer runs it silently (the "ghost")
//! and plays a bent copy instead, so letting go lands exactly where the song would have been.

use crate::fx::FxCmd;
use crate::model::{Project, EMPTY_U8, PHRASE_STEPS, SONG_ROWS};
use crate::sequencer::{PlayMode, SeqEvent, TrackPlayhead};

/// Steps of history kept per track, and so the longest possible loop.
pub const TRAIL_LEN: usize = 16;

/// Sequencer ticks in a 4-beat bar.
pub const TICKS_PER_BAR: u64 = 96;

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

/// A Roller effect played live on top of whatever the track is already doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveFx {
    pub name: &'static str,
    /// The setting in musical terms, such as "1/16".
    pub amount: &'static str,
    pub cmd: FxCmd,
    pub val: u8,
}

impl LiveFx {
    /// How often the effect starts over while it's held, in ticks. Only the lowpass sweep does,
    /// so the track doesn't stay muffled once the filter has closed. Its time nibble is only close
    /// to a musical length, so this rounds to the 1/2, 1, 2 or 4 beats PERFORM shows.
    pub(crate) fn repeat_ticks(self) -> Option<u64> {
        let time = u64::from(self.val & 0x0F);
        (self.cmd == FxCmd::Lps).then(|| (TICKS_PER_BAR / 16) << ((time * 4 + 7) / 15))
    }
}

/// Three octaves for the comb filter to ring at.
#[rustfmt::skip]
const COMB_NOTES: &[(&str, u8)] = &[
    ("C-2", 0x24), ("C#2", 0x25), ("D-2", 0x26), ("D#2", 0x27), ("E-2", 0x28), ("F-2", 0x29),
    ("F#2", 0x2A), ("G-2", 0x2B), ("G#2", 0x2C), ("A-2", 0x2D), ("A#2", 0x2E), ("B-2", 0x2F),
    ("C-3", 0x30), ("C#3", 0x31), ("D-3", 0x32), ("D#3", 0x33), ("E-3", 0x34), ("F-3", 0x35),
    ("F#3", 0x36), ("G-3", 0x37), ("G#3", 0x38), ("A-3", 0x39), ("A#3", 0x3A), ("B-3", 0x3B),
    ("C-4", 0x3C), ("C#4", 0x3D), ("D-4", 0x3E), ("D#4", 0x3F), ("E-4", 0x40), ("F-4", 0x41),
    ("F#4", 0x42), ("G-4", 0x43), ("G#4", 0x44), ("A-4", 0x45), ("A#4", 0x46), ("B-4", 0x47),
    ("C-5", 0x48),
];

/// An effect offered on PERFORM: a Roller command and the values worth reaching for live.
#[derive(Debug)]
pub struct FxMove {
    pub name: &'static str,
    pub cmd: FxCmd,
    pub amounts: &'static [(&'static str, u8)],
    pub default: usize,
}

impl FxMove {
    #[rustfmt::skip]
    pub const ALL: [FxMove; 9] = [
        FxMove { name: "SHUFFLE", cmd: FxCmd::Rnd, default: 2,
            amounts: &[("1/4", 0xC2), ("1/8", 0x16), ("1/16", 0x46), ("1/32", 0x86)] },
        FxMove { name: "TAPE STOP", cmd: FxCmd::Tps, default: 1,
            amounts: &[("1/2BT", 0x02), ("1 BT", 0x04), ("2 BT", 0x08), ("4 BT", 0x10)] },
        FxMove { name: "FREEZE", cmd: FxCmd::Frz, default: 1,
            amounts: &[("SMALL", 0x44), ("MID", 0x84), ("LARGE", 0xF4)] },
        FxMove { name: "GATE", cmd: FxCmd::Gat, default: 1,
            amounts: &[("1/8", 0x28), ("1/16", 0x48), ("1/32", 0x88), ("1/64", 0xC8)] },
        FxMove { name: "CRUSH", cmd: FxCmd::Cru, default: 1,
            amounts: &[("LOW", 0x64), ("MID", 0xA8), ("HIGH", 0xDC)] },
        FxMove { name: "LP SWEEP", cmd: FxCmd::Lps, default: 2,
            amounts: &[("1/2BT", 0xC4), ("1 BT", 0xC7), ("2 BT", 0xCB), ("4 BT", 0xCF)] },
        FxMove { name: "COMB", cmd: FxCmd::Cmb, default: 12, amounts: COMB_NOTES },
        FxMove { name: "ECHO", cmd: FxCmd::Eht, default: 1,
            amounts: &[("LOW", 0x60), ("MID", 0xC0), ("HIGH", 0xFF)] },
        FxMove { name: "REVERB", cmd: FxCmd::Rvt, default: 1,
            amounts: &[("LOW", 0x60), ("MID", 0xC0), ("HIGH", 0xFF)] },
    ];

    pub fn at(&self, amount: usize) -> LiveFx {
        let (label, val) = self.amounts[amount.min(self.amounts.len() - 1)];
        LiveFx { name: self.name, amount: label, cmd: self.cmd, val }
    }
}

/// What the player has asked one track to do. It is picked up on the track's next step.
#[derive(Debug, Clone)]
pub(crate) struct Request<T> {
    pub wanted: Option<T>,
    /// Set on every press so that even a tap shorter than one step is heard.
    tapped: Option<T>,
    regroup_at: Option<u64>,
}

impl<T> Default for Request<T> {
    fn default() -> Self {
        Self { wanted: None, tapped: None, regroup_at: None }
    }
}

impl<T: Copy> Request<T> {
    pub fn set(&mut self, wanted: Option<T>) {
        self.wanted = wanted;
        if wanted.is_some() {
            self.tapped = wanted;
            self.regroup_at = None;
        }
    }

    /// Puts off something `take` returned until a later step, even if it's let go before then.
    pub fn postpone(&mut self, wanted: T) {
        self.tapped = Some(wanted);
    }

    pub fn regroup(&mut self, at: u64) {
        self.regroup_at = Some(at);
    }

    /// What to play for the step starting now.
    pub fn take(&mut self, track_active: bool, now: u64) -> Option<T> {
        if !track_active || self.regroup_at.is_some_and(|at| now >= at) {
            *self = Self::default();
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

/// Roller effects PERFORM plays on top of the song's: a roll's stutter, then the live effect.
/// Later ones win.
pub(crate) type Overlay = [Option<(FxCmd, u8)>; 2];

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

    fn is_time(cmd: FxCmd) -> bool {
        (FxCmd::Stu as usize..Self::FIRST).contains(&(cmd as usize))
    }

    /// This state as it is heard with PERFORM's effects on top.
    pub fn with(mut self, over: Overlay) -> Self {
        for (cmd, val) in over.into_iter().flatten() {
            if Self::is_time(cmd) {
                self.time = Some((cmd, val));
            } else {
                self.colour[cmd as usize - Self::FIRST] = val;
            }
        }
        self
    }

    /// Like `absorb`, but also passes the events on to `out` without letting them disturb `over`.
    pub fn absorb_under(
        &mut self,
        over: Overlay,
        events: &[SeqEvent],
        track: usize,
        out: &mut Vec<SeqEvent>,
    ) {
        // Only one time effect is heard at once, so any on top hides all of the song's
        let hidden = |cmd| {
            over.iter().flatten().any(|&(c, _)| c == cmd || (Self::is_time(c) && Self::is_time(cmd)))
        };
        for ev in events {
            let before = *self;
            self.absorb(std::slice::from_ref(ev));
            match *ev {
                // FXO would clear the effects on top too, so switch the others off one by one
                SeqEvent::RollerFx { cmd: FxCmd::Fxo, .. } => {
                    before.with(over).morph_fx(&self.with(over), track, out);
                }
                SeqEvent::RollerFx { cmd, .. } if hidden(cmd) => {}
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
