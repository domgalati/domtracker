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
    /// Walk the pattern backwards. The samples themselves still play forwards.
    Reverse,
}

impl Bend {
    pub const ALL: [Bend; 7] = [
        Bend::Loop(1),
        Bend::Loop(2),
        Bend::Loop(3),
        Bend::Loop(4),
        Bend::Loop(6),
        Bend::Loop(8),
        Bend::Reverse,
    ];

    pub fn name(self) -> String {
        match self {
            Bend::Loop(n) => format!("LOOP {n}"),
            Bend::Reverse => "REVERSE".to_string(),
        }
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

    pub fn absorb(&mut self, events: &[SeqEvent]) {
        for ev in events {
            match *ev {
                SeqEvent::NoteOn { .. } | SeqEvent::SampleResume { .. } => self.note_on = true,
                SeqEvent::NoteOff { .. } => self.note_on = false,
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
