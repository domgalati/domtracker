//! PERFORM screen: bend each track's playhead or play effects over it, then drop it back into the song.

use domtracker_core::model::{Project, EMPTY_U8, PHRASE_STEPS, TRACK_COUNT};
use domtracker_core::perform::{Bend, FxMove, LiveFx};
use domtracker_core::sequencer::TrackPlayhead;

use crate::framebuffer::{Framebuffer, Theme};
use crate::render::PANE_H;
use crate::state::{Button, UiAction, UiState};

/// Something to play on a track. Bends and effects are separate, so a track can have one of each.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Move {
    Bend(Bend),
    Fx(LiveFx),
}

/// Rows of the move list: LOOP, REVERSE, then the effects.
const LOOP: usize = 0;
const REVERSE: usize = 1;
const FIRST_FX: usize = 2;
const MOVES: usize = FIRST_FX + FxMove::ALL.len();

#[derive(Debug, Clone)]
pub struct PerformState {
    /// Row of the move list.
    pub move_idx: usize,
    /// How far each move is turned up, remembered per row.
    amounts: [usize; MOVES],
    /// Tracks picked to be played together, one bit each. Empty means just the cursor's track.
    pub group: u8,
    /// Tracks being played by the Edit button for as long as it is held.
    pub held: u8,
    /// Alt is down and nothing else has been pressed since, so letting go will be a tap.
    pub alt_tap: bool,
}

impl Default for PerformState {
    fn default() -> Self {
        let amounts = std::array::from_fn(|row| match row {
            LOOP => 5, // 4 steps
            REVERSE => 0,
            _ => FxMove::ALL[row - FIRST_FX].default,
        });
        Self { move_idx: 0, amounts, group: 0, held: 0, alt_tap: false }
    }
}

impl PerformState {
    pub fn current(&self) -> Move {
        self.at(self.move_idx)
    }

    fn at(&self, row: usize) -> Move {
        let amount = self.amounts[row];
        match row {
            LOOP => Move::Bend(Bend::LOOPS[amount]),
            REVERSE => Move::Bend(Bend::Reverse),
            _ => Move::Fx(FxMove::ALL[row - FIRST_FX].at(amount)),
        }
    }

    /// Steps through the list. A held bend only swaps with the other bend, and a held effect with
    /// the other effects, because each replaces its own kind on the track.
    fn step_move(&mut self, up: bool) {
        let (start, len) = match self.current() {
            _ if self.held == 0 => (0, MOVES),
            Move::Bend(_) => (0, FIRST_FX),
            Move::Fx(_) => (FIRST_FX, MOVES - FIRST_FX),
        };
        let step = if up { len - 1 } else { 1 };
        self.move_idx = start + (self.move_idx - start + step) % len;
    }

    /// Turns the current move up or down, stopping at either end. Returns whether it changed.
    fn step_amount(&mut self, up: bool) -> bool {
        let count = match self.move_idx {
            LOOP => Bend::LOOPS.len(),
            REVERSE => 1,
            row => FxMove::ALL[row - FIRST_FX].amounts.len(),
        };
        let amount = &mut self.amounts[self.move_idx];
        let before = *amount;
        *amount = if up { (before + 1).min(count - 1) } else { before.saturating_sub(1) };
        *amount != before
    }

    /// The action that plays the current move on `mask`, or takes it off again.
    fn play(&self, mask: u8, on: bool) -> UiAction {
        match self.current() {
            Move::Bend(bend) => UiAction::Bend { mask, bend: on.then_some(bend) },
            Move::Fx(fx) => UiAction::LiveFx { mask, fx: on.then_some(fx) },
        }
    }
}

impl UiState {
    /// Tracks the next move will be played on.
    fn perform_targets(&self) -> u8 {
        if self.perform.group != 0 { self.perform.group } else { 1 << self.song_track }
    }

    /// Letting go of Edit always sends held tracks home, even if another screen is open by then.
    pub(crate) fn perform_release(&mut self) -> UiAction {
        match std::mem::take(&mut self.perform.held) {
            0 => UiAction::None,
            mask => self.perform.play(mask, false),
        }
    }

    /// Alt picks tracks: held with Up/Down it moves the cursor, tapped it groups the track there.
    pub(crate) fn perform_alt_release(&mut self) {
        if std::mem::take(&mut self.perform.alt_tap) {
            self.perform.group ^= 1 << self.song_track;
        }
    }

    /// Handles a press on the PERFORM screen, or returns `None` to leave it to the shared handling
    /// of Play and screen navigation.
    pub(crate) fn perform_press(&mut self, btn: Button) -> Option<UiAction> {
        let dpad = matches!(btn, Button::Up | Button::Down | Button::Left | Button::Right);
        if btn == Button::Play || (self.held.shift && dpad) {
            return None;
        }
        match btn {
            Button::Edit if self.held.shift => {
                self.perform.held = 0;
                return Some(UiAction::Regroup);
            }
            Button::Edit => {
                self.perform.held = self.perform_targets();
                return Some(self.perform.play(self.perform.held, true));
            }
            // Opt while Edit is held keeps the move going after Edit is released
            Button::Opt if self.perform.held != 0 => {
                self.perform.held = 0;
                self.set_status("LATCHED - {O}:RELEASE  {S}+{E}:REGROUP ALL");
            }
            Button::Opt => {
                let mask = self.perform_targets();
                return Some(match self.perform.current() {
                    Move::Bend(bend) => UiAction::ToggleBend { mask, bend },
                    Move::Fx(fx) => UiAction::ToggleFx { mask, fx },
                });
            }
            Button::Alt => self.perform.alt_tap = true,
            Button::Up | Button::Down if self.held.alt => {
                let step = if btn == Button::Up { TRACK_COUNT - 1 } else { 1 };
                self.song_track = (self.song_track + step) % TRACK_COUNT;
            }
            Button::Up | Button::Down => {
                self.perform.step_move(btn == Button::Up);
                if self.perform.held != 0 {
                    return Some(self.perform.play(self.perform.held, true));
                }
            }
            // Only heard if the move is being held; otherwise it is just set up for later
            Button::Left | Button::Right => {
                if self.perform.step_amount(btn == Button::Right) && self.perform.held != 0 {
                    return Some(self.perform.play(self.perform.held, true));
                }
            }
            _ => {}
        }
        Some(UiAction::None)
    }

    pub(crate) fn render_perform(
        &self,
        fb: &mut Framebuffer,
        project: &Project,
        heads: &[TrackPlayhead; TRACK_COUNT],
        t: &Theme,
    ) {
        const LANE_H: usize = 25;
        let targets = self.perform_targets();

        for (tr, head) in heads.iter().enumerate() {
            let y = 27 + tr * LANE_H;
            let targeted = targets & (1 << tr) != 0;
            if targeted {
                fb.blend_rect(4, y - 2, 200, LANE_H - 1, t.accent, 38);
            }
            if tr == self.song_track {
                fb.fill_rect(4, y - 2, 2, LANE_H - 1, t.accent);
            }
            let num = (tr + 1).to_string();
            let muted = project.mixer.track_muted[tr];
            let num_col = if muted { t.red } else if targeted { t.accent } else { t.fg };
            fb.draw_str_px(10, y, &num, num_col, None);

            let phrase = if head.active && head.phrase != EMPTY_U8 {
                project.phrases.get(head.phrase as usize)
            } else {
                None
            };
            match phrase {
                Some(_) => fb.draw_str_px(22, y, &format!("{:02X}", head.phrase), t.dim, None),
                None => fb.draw_str_px(22, y, "--", t.faint, None),
            }
            if let Some(bend) = head.bend {
                fb.draw_str_px(40, y, &bend.name(), t.accent, None);
                // An effect on top needs the room for its name
                let word = if head.fx.is_some() { "" } else { "HOME " };
                let home = format!("{word}{:02X}:{:X}", head.ghost.phrase, head.ghost.phrase_row);
                fb.draw_str_px(202 - home.len() * 6, y, &home, t.dim, None);
            }
            if let Some(fx) = head.fx {
                let x = if head.bend.is_some() { 88 } else { 40 };
                fb.draw_str_px(x, y, &format!("{} {}", fx.name, fx.amount), t.cyan, None);
            }

            for step in 0..PHRASE_STEPS {
                let x = 10 + step * 12;
                let cy = y + 10;
                let has_note = phrase.is_some_and(|p| p.rows[step].note != EMPTY_U8);
                let col = if has_note { t.cyan } else if step % 4 == 0 { t.border_hi } else { t.border };
                fb.fill_rect(x, cy, 10, 7, t.panel);
                fb.fill_rect(x + 1, cy + 2, 8, 3, col);
                if !head.active {
                    continue;
                }
                if head.bend.is_some() && head.ghost.phrase_row == step {
                    fb.draw_rect_outline(x, cy, 10, 7, t.fg);
                }
                if head.phrase_row == step {
                    let col = if head.bend.is_some() { t.accent } else { t.green };
                    fb.fill_rect(x, cy, 10, 7, col);
                }
            }
        }

        self.draw_split_pane(fb, 208, 25, 106, PANE_H, t);
        fb.draw_str_px(214, 30, "MOVE", t.accent, None);
        fb.fill_rect(214, 39, 94, 1, t.border);
        for row in 0..MOVES {
            // Bends and effects are separate layers, so leave a gap between them
            let y = 44 + row * 10 + if row >= FIRST_FX { 4 } else { 0 };
            let (name, amount) = match self.perform.at(row) {
                Move::Bend(Bend::Reverse) => ("REVERSE", String::new()),
                Move::Bend(bend) => ("LOOP", bend.amount()),
                Move::Fx(fx) => (fx.name, fx.amount.to_string()),
            };
            let is_cur = row == self.perform.move_idx;
            if is_cur {
                fb.fill_rect(212, y - 1, 98, 9, t.accent);
            }
            let (name_col, amount_col) = if is_cur { (t.on_accent, t.on_accent) } else { (t.fg, t.dim) };
            fb.draw_str_px(214, y, name, name_col, None);
            fb.draw_str_px(308 - amount.len() * 6, y, &amount, amount_col, None);
        }
        fb.fill_rect(214, 160, 94, 1, t.border);
        let keys = [
            ("{E}", "HOLD"),
            ("{O}", "LATCH"),
            ("{A}+↑↓", "TRACK"),
            ("{A}", "GROUP"),
            ("{S}+{E}", "REGROUP"),
        ];
        for (i, (key, what)) in keys.iter().enumerate() {
            let y = 165 + i * 11;
            let key = self.hint(key);
            fb.draw_str_px(214, y, &key, t.cyan, None);
            fb.draw_str_px(308 - what.len() * 6, y, what, t.dim, None);
        }
    }
}
