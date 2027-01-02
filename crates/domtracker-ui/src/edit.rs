//! Editing safety and speed: undo/redo, block selection + clipboard, hold-to-confirm dialogs,
//! D-pad auto-repeat, and moving between tracks/phrases without leaving the screen.

use std::collections::VecDeque;
use std::path::PathBuf;

use domtracker_core::fx::{FxCmd, FxSlot};
use domtracker_core::model::{
    Project, CHAIN_STEPS, EMPTY_U8, INSTRUMENT_COUNT, PHRASE_STEPS, SONG_ROWS, TABLE_COUNT,
    TABLE_STEPS, TRACK_COUNT,
};

use crate::saving::show_path;
use crate::settings::KeyRepeat;
use crate::state::{fx_control, step_fx, Button, Screen, UiAction, UiState};

const UNDO_LIMIT: usize = 64;
/// How long Edit must be held to accept a dialog that discards work.
pub const CONFIRM_HOLD_MS: u32 = 700;

// --- Undo / redo ---

#[derive(Default)]
pub struct History {
    undo: VecDeque<Project>,
    redo: Vec<Project>,
    /// Set while Edit stays held, so one hold-and-adjust gesture is one undo step.
    gesture_open: bool,
}

impl History {
    /// Gives the song this name in every step.
    pub(crate) fn rename(&mut self, name: &str) {
        self.undo.iter_mut().chain(&mut self.redo).for_each(|p| p.name = name.to_string());
    }
}

impl UiState {
    /// Records the state before a change. Returns without effect if nothing really changed.
    pub fn record_change(&mut self, before: Project, after: &Project) {
        if before.same_content(after) {
            return;
        }
        self.mark_dirty();
        self.history.redo.clear();
        if !self.history.gesture_open {
            if self.history.undo.len() == UNDO_LIMIT {
                self.history.undo.pop_front();
            }
            self.history.undo.push_back(before);
        }
        self.history.gesture_open = self.held.edit;
    }

    /// After a gesture that put everything back, so there's nothing to undo.
    pub(crate) fn forget_gesture(&mut self, project: &Project) {
        if self.history.gesture_open && self.history.undo.back().is_some_and(|p| p.same_content(project)) {
            self.history.undo.pop_back();
        }
        self.end_gesture();
    }

    pub(crate) fn end_gesture(&mut self) {
        self.history.gesture_open = false;
    }

    pub(crate) fn mark_dirty(&mut self) {
        self.dirty = true;
        self.edit_rev = self.edit_rev.wrapping_add(1);
    }

    /// Call after a different song replaces the current one.
    pub fn reset_history(&mut self) {
        // What was last used in the old song means nothing in this one
        (self.last_chain, self.last_phrase, self.last_table) = (0, 0, 0);
        self.history = History::default();
        self.selection = None;
        self.dirty = false;
        // Nor does anything there was to say about it
        (self.confirm, self.search) = (None, None);
        self.waiting.clear();
        (self.newer_song, self.newer_save_ok) = (None, false);
    }

    pub(crate) fn undo(&mut self, project: &mut Project, redo: bool) {
        let next = if redo { self.history.redo.pop() } else { self.history.undo.pop_back() };
        let Some(mut next) = next else {
            self.set_status(if redo { "NOTHING TO REDO" } else { "NOTHING TO UNDO" });
            return;
        };
        // Mutes, solos and playtime are live state, not edits.
        next.mixer.track_muted = project.mixer.track_muted;
        next.mixer.track_solo = project.mixer.track_solo;
        next.playtime_secs = project.playtime_secs;
        let current = std::mem::replace(project, next);
        if redo {
            self.history.undo.push_back(current);
        } else {
            self.history.redo.push(current);
        }
        self.end_gesture();
        self.mark_dirty();
        let left = self.history.undo.len();
        self.set_status(format!("{} ({} LEFT)", if redo { "REDO" } else { "UNDO" }, left));
    }
}

// --- Block selection + clipboard ---

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub row: usize,
    pub col: usize,
}

/// One grid value, tagged by type so it can only be pasted where it makes sense.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cell {
    Chain(u8),
    Phrase(u8),
    Transpose(i8),
    Note(u8),
    Velocity(u8),
    Instrument(u8),
    FxCmd(FxCmd),
    FxVal(u8),
}

impl Cell {
    fn cleared(self) -> Self {
        match self {
            Cell::Chain(_) => Cell::Chain(EMPTY_U8),
            Cell::Phrase(_) => Cell::Phrase(EMPTY_U8),
            Cell::Transpose(_) => Cell::Transpose(0),
            Cell::Note(_) => Cell::Note(EMPTY_U8),
            Cell::Velocity(_) => Cell::Velocity(EMPTY_U8),
            Cell::Instrument(_) => Cell::Instrument(EMPTY_U8),
            Cell::FxCmd(_) => Cell::FxCmd(FxCmd::None),
            Cell::FxVal(_) => Cell::FxVal(0),
        }
    }

    /// Moves a filled cell's value. Empty cells, note-offs and effect names stay as they are.
    fn adjusted(self, sign: i32, coarse: bool) -> Self {
        let step = if coarse { sign * 16 } else { sign };
        let semis = if coarse { sign * 12 } else { sign };
        let add = |v: u8, by: i32, max: i32| (v as i32 + by).clamp(0, max) as u8;
        match self {
            Cell::Chain(v) if v != EMPTY_U8 => Cell::Chain(add(v, step, 0xFE)),
            Cell::Phrase(v) if v != EMPTY_U8 => Cell::Phrase(add(v, step, 0xFE)),
            Cell::Transpose(v) => Cell::Transpose((v as i32 + semis).clamp(-48, 48) as i8),
            Cell::Note(v) if v < 128 => Cell::Note(add(v, semis, 127)),
            Cell::Velocity(v) if v != EMPTY_U8 => Cell::Velocity(add(v, step, 0x7F)),
            Cell::Instrument(v) if v != EMPTY_U8 => {
                Cell::Instrument(add(v, step, INSTRUMENT_COUNT as i32 - 1))
            }
            Cell::FxVal(v) => Cell::FxVal(add(v, step, 0xFF)),
            other => other,
        }
    }

    fn same_kind(self, o: Cell) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&o)
    }
}

#[derive(Default)]
pub struct Clipboard {
    cells: Vec<Vec<Cell>>,
    screen: Option<Screen>,
    col: usize,
}

impl UiState {
    fn grid_dims(&self) -> Option<(usize, usize)> {
        match self.screen {
            Screen::Song => Some((SONG_ROWS, TRACK_COUNT)),
            Screen::Chain => Some((CHAIN_STEPS, 2)),
            Screen::Phrase => Some((PHRASE_STEPS, 9)),
            Screen::Table => Some((TABLE_STEPS, 8)),
            _ => None,
        }
    }

    fn grid_cursor(&self) -> (usize, usize) {
        match self.screen {
            Screen::Song => (self.song_row, self.song_track),
            Screen::Chain => (self.chain_row, self.chain_col),
            Screen::Phrase => (self.phrase_row, self.phrase_col),
            _ => (self.table_row, self.table_col),
        }
    }

    fn set_grid_cursor(&mut self, row: usize, col: usize) {
        match self.screen {
            Screen::Song => {
                self.song_track = col;
                self.set_song_row(row);
            }
            Screen::Chain => (self.chain_row, self.chain_col) = (row, col),
            Screen::Phrase => (self.phrase_row, self.phrase_col) = (row, col),
            _ => (self.table_row, self.table_col) = (row, col),
        }
    }

    pub(crate) fn set_song_row(&mut self, row: usize) {
        self.song_row = row.min(SONG_ROWS - 1);
        if self.song_row < self.song_scroll {
            self.song_scroll = self.song_row;
        } else if self.song_row >= self.song_scroll + 16 {
            self.song_scroll = self.song_row - 15;
        }
    }

    fn read_cell(&self, p: &Project, row: usize, col: usize) -> Cell {
        match self.screen {
            Screen::Song => Cell::Chain(p.song[row][col]),
            Screen::Chain => {
                let r = &p.chains[self.chain_id as usize].rows[row];
                if col == 0 { Cell::Phrase(r.phrase) } else { Cell::Transpose(r.transpose) }
            }
            Screen::Phrase => {
                let r = &p.phrases[self.phrase_id as usize].rows[row];
                match col {
                    0 => Cell::Note(r.note),
                    1 => Cell::Velocity(r.velocity),
                    2 => Cell::Instrument(r.instrument),
                    c if c % 2 == 1 => Cell::FxCmd(r.fx[(c - 3) / 2].cmd),
                    c => Cell::FxVal(r.fx[(c - 3) / 2].val),
                }
            }
            _ => {
                let r = &p.tables[self.table_id as usize].rows[row];
                match col {
                    0 => Cell::Transpose(r.transpose),
                    1 => Cell::Velocity(r.velocity),
                    c if c % 2 == 0 => Cell::FxCmd(r.fx[(c - 2) / 2].cmd),
                    c => Cell::FxVal(r.fx[(c - 2) / 2].val),
                }
            }
        }
    }

    /// Writes a cell whose kind already matches the target column.
    fn write_cell(&self, p: &mut Project, row: usize, col: usize, cell: Cell) {
        let in_table = self.screen == Screen::Table;
        let fx_index = col.saturating_sub(if in_table { 2 } else { 3 }) / 2;
        let (chain, phrase, table) =
            (self.chain_id as usize, self.phrase_id as usize, self.table_id as usize);
        match cell {
            Cell::Chain(v) => p.song[row][col] = v,
            Cell::Phrase(v) => p.chains[chain].rows[row].phrase = v,
            Cell::Transpose(v) if in_table => p.tables[table].rows[row].transpose = v,
            Cell::Transpose(v) => p.chains[chain].rows[row].transpose = v,
            Cell::Note(v) => p.phrases[phrase].rows[row].note = v,
            Cell::Velocity(v) if in_table => p.tables[table].rows[row].velocity = v,
            Cell::Velocity(v) => p.phrases[phrase].rows[row].velocity = v,
            Cell::Instrument(v) => p.phrases[phrase].rows[row].instrument = v,
            Cell::FxCmd(v) if in_table => p.tables[table].rows[row].fx[fx_index].cmd = v,
            Cell::FxCmd(v) => p.phrases[phrase].rows[row].fx[fx_index].cmd = v,
            Cell::FxVal(v) if in_table => p.tables[table].rows[row].fx[fx_index].val = v,
            Cell::FxVal(v) => p.phrases[phrase].rows[row].fx[fx_index].val = v,
        }
    }

    fn is_fx_name(&self, col: usize) -> bool {
        match self.screen {
            Screen::Phrase => col >= 3 && col % 2 == 1,
            Screen::Table => col >= 2 && col % 2 == 0,
            _ => false,
        }
    }

    /// Inclusive (top, left, bottom, right) of the active block. An effect's name always brings its
    /// value along; a column of values can still be picked out alone.
    fn selection_rect(&self) -> Option<(usize, usize, usize, usize)> {
        let s = self.selection?;
        let (r, c) = self.grid_cursor();
        let (mut left, mut right) = (s.col.min(c), s.col.max(c));
        if left < right && left > 0 && self.is_fx_name(left - 1) {
            left -= 1;
        }
        if self.is_fx_name(right) {
            right += 1;
        }
        Some((s.row.min(r), left, s.row.max(r), right))
    }

    /// Moves the block's corner sideways, passing over columns that make no difference to it.
    fn resize_sideways(&mut self, dx: isize, cols: usize) {
        let before = self.selection_rect();
        let (r, mut c) = self.grid_cursor();
        while let Some(next) = c.checked_add_signed(dx).filter(|&n| n < cols) {
            c = next;
            self.set_grid_cursor(r, c);
            if self.selection_rect() != before {
                break;
            }
        }
    }

    pub(crate) fn is_selected(&self, row: usize, col: usize) -> bool {
        self.selection_rect()
            .is_some_and(|(r0, c0, r1, c1)| (r0..=r1).contains(&row) && (c0..=c1).contains(&col))
    }

    /// Shift+Opt cycles: start a block at the cursor -> its whole columns -> everything -> cancel.
    pub(crate) fn cycle_selection(&mut self) {
        let Some((rows, cols)) = self.grid_dims() else { return };
        let Some((top, left, bottom, right)) = self.selection_rect() else {
            let (row, col) = self.grid_cursor();
            self.selection = Some(Selection { row, col });
            return;
        };
        if (top, bottom) != (0, rows - 1) {
            self.selection = Some(Selection { row: 0, col: left });
            self.set_grid_cursor(rows - 1, right);
        } else if (left, right) != (0, cols - 1) {
            self.selection = Some(Selection { row: 0, col: 0 });
            self.set_grid_cursor(rows - 1, cols - 1);
        } else {
            self.selection = None;
            self.set_status("SELECTION CANCELLED");
        }
    }

    /// Handles a press while a block is active. Returns false if normal handling should continue.
    pub(crate) fn selection_press(&mut self, btn: Button, project: &mut Project) -> bool {
        let Some((rows, cols)) = self.grid_dims() else {
            self.selection = None;
            return false;
        };
        let (r, c) = self.grid_cursor();
        // Opt copies when it's let go, so that Opt+Edit can cut whichever goes down first
        self.block_copy = btn == Button::Opt && !self.held.shift && !self.held.edit && !self.held.alt;
        match btn {
            Button::Play => return false,
            Button::Up | Button::Down | Button::Left | Button::Right if self.held.shift => {
                self.selection = None;
                return false;
            }
            Button::Up if self.held.edit => self.adjust_selection(project, 1, true),
            Button::Down if self.held.edit => self.adjust_selection(project, -1, true),
            Button::Left if self.held.edit => self.adjust_selection(project, -1, false),
            Button::Right if self.held.edit => self.adjust_selection(project, 1, false),
            Button::Up => self.set_grid_cursor(r.saturating_sub(1), c),
            Button::Down => self.set_grid_cursor((r + 1).min(rows - 1), c),
            Button::Left => self.resize_sideways(-1, cols),
            Button::Right => self.resize_sideways(1, cols),
            Button::Opt if self.held.shift => self.cycle_selection(),
            Button::Opt if self.held.alt => {
                // Paste over the block, from its top left corner
                if let Some((top, left, _, _)) = self.selection_rect() {
                    self.selection = None;
                    self.set_grid_cursor(top, left);
                    self.paste(project);
                }
            }
            Button::Edit if self.held.shift => self.fill_selection(project),
            Button::Opt if self.held.edit => self.copy_selection(project, true),
            Button::Edit if self.held.opt && !self.held.shift => self.copy_selection(project, true),
            Button::Opt | Button::Edit | Button::Alt | Button::Shift | Button::Select | Button::PadLeft | Button::PadTop => {}
        }
        true
    }

    /// Letting go of Opt copies the block, unless it was part of a chord.
    pub(crate) fn selection_release_opt(&mut self, project: &mut Project) {
        if std::mem::take(&mut self.block_copy) && self.selection.is_some() {
            self.copy_selection(project, false);
        }
    }

    /// Edit + D-pad on a block moves every value in it. The block stays, ready for more.
    fn adjust_selection(&mut self, project: &mut Project, sign: i32, coarse: bool) {
        let Some((r0, c0, r1, c1)) = self.selection_rect() else { return };
        let mut changes = Vec::new();
        let mut notes_at_end = false;
        for r in r0..=r1 {
            for c in c0..=c1 {
                let cell = self.read_cell(project, r, c);
                // The value of an empty effect slot isn't one
                if matches!(cell, Cell::FxVal(_))
                    && self.read_cell(project, r, c - 1) == Cell::FxCmd(FxCmd::None)
                {
                    continue;
                }
                if let Cell::Note(n) = cell {
                    let next = n as i32 + sign * if coarse { 12 } else { 1 };
                    notes_at_end |= n < 128 && !(0..128).contains(&next);
                }
                let mut next = cell.adjusted(sign, coarse);
                if let (Cell::FxVal(val), true) = (cell, c > 0) {
                    if let Cell::FxCmd(cmd) = self.read_cell(project, r, c - 1) {
                        // The ones that choose a sound go to the next one
                        if fx_control(cmd).is_some() || cmd == FxCmd::Shp || cmd.osc_param().is_some() {
                            let inst = self.fx_instrument(project, r);
                            next = Cell::FxVal(step_fx(FxSlot::new(cmd, val), inst.as_ref(), sign > 0, coarse));
                        }
                    }
                }
                changes.push((r, c, next));
            }
        }
        if notes_at_end {
            // Moving only some of the notes would change the tune
            changes.retain(|(_, _, cell)| !matches!(cell, Cell::Note(_)));
            self.set_status("NOTES CAN'T GO ANY FURTHER");
        }
        for (r, c, cell) in changes {
            self.write_cell(project, r, c, cell);
        }
    }

    /// What would fill the gaps in the block: volumes, and effects with their values, in even steps
    /// between the filled ones above and below. An effect's gap only fills between two of the same.
    fn gap_fills(&self, project: &Project) -> Vec<(usize, usize, Cell)> {
        let mut fills = Vec::new();
        let Some((r0, c0, r1, c1)) = self.selection_rect() else { return fills };
        for c in c0..=c1 {
            // The filled cell above: its row, its value, and its command if it's an effect
            let mut above: Option<(usize, u8, Option<FxCmd>)> = None;
            for r in r0..=r1 {
                let (val, cmd) = match self.read_cell(project, r, c) {
                    Cell::Velocity(EMPTY_U8) => continue,
                    Cell::Velocity(v) => (v, None),
                    Cell::FxVal(v) => match self.read_cell(project, r, c - 1) {
                        Cell::FxCmd(FxCmd::None) => continue,
                        Cell::FxCmd(cmd) => (v, Some(cmd)),
                        _ => continue,
                    },
                    _ => break, // not a column that fills
                };
                if let Some((top, from, _)) = above.filter(|a| a.2 == cmd) {
                    for gap in top + 1..r {
                        let along = (gap - top) as f32 / (r - top) as f32;
                        let v = (from as f32 + (val as f32 - from as f32) * along).round() as u8;
                        if let Some(cmd) = cmd {
                            fills.push((gap, c - 1, Cell::FxCmd(cmd)));
                            fills.push((gap, c, Cell::FxVal(v)));
                        } else {
                            fills.push((gap, c, Cell::Velocity(v)));
                        }
                    }
                }
                above = Some((r, val, cmd));
            }
        }
        fills
    }

    pub(crate) fn can_fill(&self, project: &Project) -> bool {
        !self.gap_fills(project).is_empty()
    }

    /// Shift + Edit on a block. The block stays, as when its values are moved.
    fn fill_selection(&mut self, project: &mut Project) {
        let fills = self.gap_fills(project);
        let n = fills.iter().filter(|f| !matches!(f.2, Cell::FxCmd(_))).count();
        for (r, c, cell) in fills {
            self.write_cell(project, r, c, cell);
        }
        self.set_status(match n {
            0 => "NO GAPS TO FILL BETWEEN VALUES".to_string(),
            1 => "FILLED 1 VALUE".to_string(),
            _ => format!("FILLED {n} VALUES"),
        });
    }

    fn copy_selection(&mut self, project: &mut Project, cut: bool) {
        let Some((r0, c0, r1, c1)) = self.selection_rect() else { return };
        self.clipboard = Clipboard {
            cells: (r0..=r1)
                .map(|r| (c0..=c1).map(|c| self.read_cell(project, r, c)).collect())
                .collect(),
            screen: Some(self.screen),
            col: c0,
        };
        if cut {
            for r in r0..=r1 {
                for c in c0..=c1 {
                    let cell = self.read_cell(project, r, c);
                    if let Cell::FxCmd(cmd) = cell {
                        if let Cell::FxVal(val) = self.read_cell(project, r, c + 1) {
                            self.remember_fx(FxSlot::new(cmd, val));
                        }
                    }
                    let cleared = cell.cleared();
                    self.write_cell(project, r, c, cleared);
                }
            }
        }
        self.selection = None;
        self.set_grid_cursor(r0, c0);
        self.set_status(format!(
            "{} {}X{}",
            if cut { "CUT" } else { "COPIED" },
            r1 - r0 + 1,
            c1 - c0 + 1
        ));
    }

    /// What another Shift+Opt will do to the block. `None` if there isn't one.
    pub(crate) fn next_selection(&self) -> Option<&'static str> {
        let (rows, cols) = self.grid_dims()?;
        let (top, left, bottom, right) = self.selection_rect()?;
        Some(if (top, bottom) != (0, rows - 1) {
            "COLUMN"
        } else if (left, right) != (0, cols - 1) {
            "ALL"
        } else {
            "CANCEL"
        })
    }

    /// Whether the clipboard has something that would go in here.
    pub(crate) fn can_paste(&self, project: &Project) -> bool {
        if self.screen == Screen::Instrument {
            return self.inst_clip.is_some();
        }
        let Some(&first) = self.clipboard.cells.first().and_then(|r| r.first()) else { return false };
        if self.grid_dims().is_none() || self.on_song_row() {
            return false;
        }
        let (row, col) = self.selection_rect().map_or(self.grid_cursor(), |(top, left, ..)| (top, left));
        let here = self.read_cell(project, row, col);
        self.clipboard.screen == Some(self.screen)
            || here.same_kind(first)
            || matches!((here, first), (Cell::FxVal(_), Cell::FxCmd(_)))
    }

    pub(crate) fn paste(&mut self, project: &mut Project) {
        if self.screen == Screen::Instrument {
            return self.paste_instrument(project);
        }
        let Some((rows, cols)) = self.grid_dims() else {
            self.set_status("CAN'T PASTE ON THIS SCREEN");
            return;
        };
        let clip = std::mem::take(&mut self.clipboard);
        let Some(&first) = clip.cells.first().and_then(|r| r.first()) else {
            self.set_status("CLIPBOARD EMPTY - {S}+{O}:SELECT");
            return;
        };
        let (row, mut col) = self.grid_cursor();
        let here = self.read_cell(project, row, col);
        if matches!((here, first), (Cell::FxVal(_), Cell::FxCmd(_))) {
            col -= 1; // whole effects go in the slot under the cursor
        } else if !here.same_kind(first) && clip.screen == Some(self.screen) {
            // On a column of another type, fall back to the column the block came from
            col = clip.col;
        }
        let mut pasted = 0usize;
        let mut skipped = 0usize;
        for (dr, line) in clip.cells.iter().enumerate() {
            // A command that isn't allowed here is skipped together with its value.
            let mut skip_val = false;
            for (dc, &cell) in line.iter().enumerate() {
                let (r, c) = (row + dr, col + dc);
                if r >= rows || c >= cols || !self.read_cell(project, r, c).same_kind(cell) {
                    skipped += 1;
                    continue;
                }
                if let Cell::FxCmd(cmd) = cell {
                    skip_val = cmd
                        .check_available(None, self.screen == Screen::Table)
                        .is_err();
                }
                if skip_val && matches!(cell, Cell::FxCmd(_) | Cell::FxVal(_)) {
                    skipped += 1;
                    continue;
                }
                self.write_cell(project, r, c, cell);
                pasted += 1;
            }
        }
        self.clipboard = clip;
        self.set_status(match (pasted, skipped) {
            (0, _) => "CAN'T PASTE THAT HERE".to_string(),
            (_, 0) => "PASTED".to_string(),
            _ => format!("PASTED ({skipped} CELLS DIDN'T FIT)"),
        });
    }

    // --- Previous / next without leaving the screen (Opt + D-pad) ---

    pub(crate) fn quick_nav(&mut self, btn: Button, project: &Project) {
        let (dx, dy): (i32, i32) = match btn {
            Button::Left => (-1, 0),
            Button::Right => (1, 0),
            Button::Up => (0, -1),
            _ => (0, 1),
        };
        match self.screen {
            Screen::Song => self.set_song_row((self.song_row as i32 + dy * 16).max(0) as usize),
            Screen::Chain | Screen::Phrase if dx != 0 => self.step_track(dx, project),
            Screen::Chain => {
                self.step_song_row(dy, project);
            }
            Screen::Phrase => self.step_phrase(dy, project),
            Screen::Instrument => {
                let n = project.instruments.len() as i32;
                self.inst_id = (self.inst_id as i32 + dx * 16).rem_euclid(n) as u8;
                let inst = &project.instruments[self.inst_id as usize];
                if let Some(page) = Self::next_inst_page(inst.kind, self.page(inst), dy).filter(|_| dy != 0) {
                    self.inst_page = page;
                }
            }
            Screen::Table => {
                self.table_id =
                    (self.table_id as i32 + dx + dy * 16).rem_euclid(TABLE_COUNT as i32) as u8;
            }
            Screen::Lab => self.lab_quick_nav(dx, dy, project),
            _ => {}
        }
    }

    /// Opens the chain at the current song position. Fails if it has nothing for this screen.
    fn follow_song_cell(&mut self, row: usize, track: usize, from_end: bool, p: &Project) -> bool {
        let id = p.song[row][track];
        if id == EMPTY_U8 {
            return false;
        }
        let filled = |r: &usize| p.chains[id as usize].rows[*r].phrase != EMPTY_U8;
        let target = if filled(&self.chain_row) && !from_end && row == self.song_row {
            Some(self.chain_row)
        } else if from_end {
            (0..CHAIN_STEPS).rev().find(filled)
        } else {
            (0..CHAIN_STEPS).find(filled)
        };
        if self.screen == Screen::Phrase {
            let Some(r) = target else { return false };
            self.chain_row = r;
            self.phrase_id = p.chains[id as usize].rows[r].phrase;
        }
        self.chain_id = id;
        self.song_track = track;
        self.set_song_row(row);
        true
    }

    fn step_track(&mut self, dx: i32, p: &Project) {
        for n in 1..TRACK_COUNT as i32 {
            let tr = (self.song_track as i32 + dx * n).rem_euclid(TRACK_COUNT as i32) as usize;
            if self.follow_song_cell(self.song_row, tr, false, p) {
                return;
            }
        }
        self.set_status(format!("NO OTHER TRACK ON SONG ROW {:02X}", self.song_row));
    }

    fn step_song_row(&mut self, dy: i32, p: &Project) -> bool {
        let row = self.song_row as i32 + dy;
        let ok = (0..SONG_ROWS as i32).contains(&row)
            && self.follow_song_cell(row as usize, self.song_track, dy < 0, p);
        if !ok {
            self.set_status(if dy < 0 { "START OF TRACK" } else { "END OF TRACK" });
        }
        ok
    }

    fn step_phrase(&mut self, dy: i32, p: &Project) {
        let mut r = self.chain_row as i32 + dy;
        while (0..CHAIN_STEPS as i32).contains(&r) {
            let ph = p.chains[self.chain_id as usize].rows[r as usize].phrase;
            if ph != EMPTY_U8 {
                self.chain_row = r as usize;
                self.phrase_id = ph;
                return;
            }
            r += dy;
        }
        self.step_song_row(dy, p);
    }
}

// --- Dialogs ---

#[derive(Debug, Clone)]
pub enum ConfirmKind {
    /// Proceeding throws away unsaved edits, so Edit must be held.
    Discard(Box<UiAction>),
    /// `next` would replace a different song's file or an instrument's, so Edit must be held.
    Overwrite { file: String, next: Box<UiAction> },
    /// An autosave from a previous session was found.
    Recover,
    /// Something to read, with nothing to decide.
    Notice(Vec<String>),
    /// Samples that couldn't be loaded, with the offer to look for them. See opening.rs.
    Missing { lines: Vec<String>, inst: Option<u8> },
    /// Shown while a search for them runs.
    Searching,
    /// Saving a song from a newer version can lose parts, so Edit must be held. `copy` is another name
    /// for it, which leaves the original alone.
    NewerSave { copy: String, next: Box<UiAction> },
}

#[derive(Debug, Clone)]
pub struct Confirm {
    pub kind: ConfirmKind,
    pub title: &'static str,
    pub held_ms: u32,
    /// The press that opened the dialog must be released before it can count as an answer.
    armed: bool,
}

impl UiState {
    /// Runs `action` right away, or asks first when there are unsaved edits.
    pub(crate) fn guard_unsaved(&mut self, title: &'static str, action: UiAction) -> UiAction {
        if !self.dirty {
            return action;
        }
        self.ask(title, ConfirmKind::Discard(Box::new(action)));
        UiAction::None
    }

    /// Opens a dialog that can't wait. One that's already open comes back after it.
    pub(crate) fn ask(&mut self, title: &'static str, kind: ConfirmKind) {
        let new = Confirm { kind, title, held_ms: 0, armed: !self.held.edit };
        if let Some(open) = self.confirm.replace(new) {
            self.waiting.push_front(open);
        }
    }

    /// Opens a dialog, or keeps it until the ones before it have been answered.
    pub(crate) fn show(&mut self, title: &'static str, kind: ConfirmKind) {
        let new = Confirm { kind, title, held_ms: 0, armed: !self.held.edit };
        match self.confirm {
            Some(_) => self.waiting.push_back(new),
            None => self.confirm = Some(new),
        }
    }

    /// Goes on to the next dialog, if there is one.
    fn close_confirm(&mut self) {
        if matches!(&self.confirm, Some(c) if matches!(c.kind, ConfirmKind::Searching)) {
            self.search = None; // which stops it
        }
        self.confirm = self.waiting.pop_front();
        if let Some(next) = &mut self.confirm {
            (next.armed, next.held_ms) = (!self.held.edit, 0);
        }
    }

    /// Takes away the dialog of a search that's done, wherever it is.
    pub(crate) fn close_search(&mut self) {
        self.search = None;
        self.waiting.retain(|c| !matches!(c.kind, ConfirmKind::Searching));
        if matches!(&self.confirm, Some(c) if matches!(c.kind, ConfirmKind::Searching)) {
            self.close_confirm();
        }
    }

    /// Asks before saving over another song, or one that an autosave came from. `next` runs after the save.
    pub fn ask_overwrite(&mut self, path: PathBuf, name: String, next: Box<UiAction>) {
        let file = show_path(&path);
        self.ask_replace("REPLACE EXISTING SONG?", file, UiAction::SaveTo { path, name, next });
    }

    /// Asks before replacing a file. `next` does it.
    pub(crate) fn ask_replace(&mut self, title: &'static str, file: String, next: UiAction) {
        self.ask(title, ConfirmKind::Overwrite { file, next: Box::new(next) });
    }

    pub fn offer_recovery(&mut self) {
        self.ask("RECOVER UNSAVED SONG?", ConfirmKind::Recover);
    }

    /// Shows `lines` of up to 36 characters until they are dismissed. There is room for 6.
    pub fn notify(&mut self, title: &'static str, lines: Vec<String>) {
        self.show(title, ConfirmKind::Notice(lines));
    }

    pub fn recovery_pending(&self) -> bool {
        matches!(&self.confirm, Some(c) if matches!(c.kind, ConfirmKind::Recover))
    }

    /// Esc on the desktop: closes an open question, otherwise asks to quit.
    pub fn escape(&mut self) -> UiAction {
        if self.recovery_pending() {
            return UiAction::Quit; // leaves the autosave in place for next time
        }
        if self.confirm.is_some() {
            self.close_confirm();
            return UiAction::None;
        }
        if self.game.take().is_some() {
            return UiAction::None;
        }
        if self.save_as.take().is_some() {
            (self.sample_browser.open, self.naming_folder) = (false, false);
            return UiAction::None;
        }
        self.guard_unsaved("QUIT", UiAction::Quit)
    }

    pub(crate) fn confirm_button(&mut self, btn: Button, down: bool) -> UiAction {
        let Some(c) = &mut self.confirm else { return UiAction::None };
        if btn == Button::Edit {
            c.held_ms = 0;
            if !down {
                c.armed = true;
                return UiAction::None;
            }
        }
        if !down {
            return UiAction::None;
        }
        match (&c.kind, btn) {
            (ConfirmKind::Recover, Button::Edit) if c.armed => {
                self.close_confirm();
                UiAction::RecoverAutosave
            }
            (ConfirmKind::Recover, Button::Opt) => {
                self.close_confirm();
                UiAction::DismissAutosave
            }
            (ConfirmKind::Notice(_), Button::Edit) if c.armed => {
                self.close_confirm();
                UiAction::None
            }
            (ConfirmKind::Missing { .. }, Button::Edit) if c.armed => {
                self.close_confirm();
                self.open_folder_browser();
                UiAction::None
            }
            (&ConfirmKind::Missing { inst: Some(inst), .. }, Button::Alt) => {
                self.close_confirm();
                self.open_sample_browser(inst, None);
                UiAction::None
            }
            (_, Button::Opt) => {
                self.close_confirm();
                UiAction::None
            }
            (ConfirmKind::Discard(next), Button::Alt) => {
                let next = next.clone();
                self.close_confirm();
                UiAction::SaveThen(next)
            }
            (ConfirmKind::NewerSave { copy, next }, Button::Alt) => {
                let action = UiAction::SaveCopyThen { name: copy.clone(), next: next.clone() };
                self.close_confirm();
                action
            }
            _ => UiAction::None,
        }
    }

    pub(crate) fn tick_confirm(&mut self, dt_ms: u32) -> UiAction {
        let holding = self.held.edit;
        let Some(c) = &mut self.confirm else { return UiAction::None };
        let accepted = match &c.kind {
            ConfirmKind::Discard(next) | ConfirmKind::Overwrite { next, .. } => (**next).clone(),
            ConfirmKind::NewerSave { next, .. } => UiAction::SaveNewerThen(next.clone()),
            ConfirmKind::Recover
            | ConfirmKind::Notice(_)
            | ConfirmKind::Missing { .. }
            | ConfirmKind::Searching => return UiAction::None,
        };
        if !(holding && c.armed) {
            return UiAction::None;
        }
        c.held_ms += dt_ms;
        if c.held_ms < CONFIRM_HOLD_MS {
            return UiAction::None;
        }
        self.close_confirm();
        accepted
    }

    /// Holding Shift+D-pad or Select+D-pad would fly through every screen, so only browser paging repeats there.
    pub fn allows_repeat(&self) -> bool {
        self.confirm.is_none()
            && self.game.is_none()
            && (!(self.held.shift || self.held.select) || self.sample_browser.open || self.perform.is_setting())
    }
}

// --- D-pad auto-repeat for gamepads (keyboards already repeat via the OS) ---

#[derive(Debug, Default)]
pub struct DpadRepeat {
    held: Option<(Button, u64)>, // button, next repeat time in ms
    pub speed: KeyRepeat,
}

impl DpadRepeat {
    pub fn on_button(&mut self, btn: Button, down: bool, now_ms: u64) {
        let delay = self.speed.times().0;
        let is_dpad = matches!(btn, Button::Up | Button::Down | Button::Left | Button::Right);
        if down {
            // Pressing another button changes what the D-pad does, so restart the delay.
            if is_dpad {
                self.held = Some((btn, now_ms + delay));
            } else if let Some((_, at)) = &mut self.held {
                *at = now_ms + delay;
            }
        } else if self.held.is_some_and(|(b, _)| b == btn) {
            self.held = None;
        }
    }

    pub fn poll(&mut self, now_ms: u64) -> Option<Button> {
        let (btn, at) = self.held.as_mut()?;
        if now_ms < *at {
            return None;
        }
        *at = now_ms + self.speed.times().1;
        Some(*btn)
    }
}
