//! The screen map: where each screen sits, and the overlay that shows it while Select is held.
//!
//! ```text
//!   PROJECT    | GROOVE     LAB
//! SONG   CHAIN | PHRASE  INST  TABLE
//!    MIXER     |      PERFORM
//! ```

use domtracker_core::model::{Project, EMPTY_U8, INSTRUMENT_COUNT};

use crate::framebuffer::{Framebuffer, Theme, FB_H, FB_W};
use crate::state::{Button, ProjectSubView, Screen, UiState};

/// Each screen's row, and the first and last column it covers.
const MAP: [(Screen, usize, usize, usize); 10] = [
    (Screen::Project, 0, 0, 1),
    (Screen::Groove, 0, 2, 2),
    (Screen::Lab, 0, 3, 4),
    (Screen::Song, 1, 0, 0),
    (Screen::Chain, 1, 1, 1),
    (Screen::Phrase, 1, 2, 2),
    (Screen::Instrument, 1, 3, 3),
    (Screen::Table, 1, 4, 4),
    (Screen::Mixer, 2, 0, 1),
    (Screen::Perform, 2, 2, 4),
];

/// How long Shift is held on a keyboard before the map shows, so quick Shift chords don't flash it.
const PEEK_MS: u32 = 250;

const DIRS: [Button; 4] = [Button::Left, Button::Right, Button::Up, Button::Down];

fn place(screen: Screen) -> (usize, usize, usize) {
    let &(_, row, first, last) = MAP.iter().find(|m| m.0 == screen).expect("every screen is mapped");
    (row, first, last)
}

fn at(row: usize, col: usize) -> Option<Screen> {
    MAP.iter().find(|&&(_, r, first, last)| r == row && (first..=last).contains(&col)).map(|m| m.0)
}

impl UiState {
    /// The screen one move away on the map, and the column that move ends in. Wide screens remember
    /// the column they were entered from, so going up or down and back returns to the same place.
    fn neighbour(&self, dir: Button) -> Option<(Screen, usize)> {
        let (row, first, last) = place(self.screen);
        let col = if (first..=last).contains(&self.map_col) { self.map_col } else { first };
        match dir {
            Button::Up => at(row.checked_sub(1)?, col).map(|s| (s, col)),
            Button::Down => at(row + 1, col).map(|s| (s, col)),
            Button::Left => at(row, first.checked_sub(1)?).map(|s| (s, place(s).1)),
            Button::Right => at(row, last + 1).map(|s| (s, place(s).1)),
            _ => None,
        }
    }

    pub(crate) fn navigate_screen(&mut self, dir: Button, project: &Project) {
        let Some((next, col)) = self.neighbour(dir) else { return };
        // Moving right opens whatever is under the cursor
        match (self.screen, next) {
            (Screen::Song, Screen::Chain) => {
                let c = project.song[self.song_row][self.song_track];
                if c != EMPTY_U8 {
                    self.chain_id = c;
                }
            }
            (Screen::Chain, Screen::Phrase) => {
                let ph = project.chains[self.chain_id as usize].rows[self.chain_row].phrase;
                if ph != EMPTY_U8 {
                    self.phrase_id = ph;
                }
            }
            (Screen::Phrase, Screen::Instrument) => {
                let row = project.phrases[self.phrase_id as usize].rows[self.phrase_row];
                if row.instrument != EMPTY_U8 && (row.instrument as usize) < INSTRUMENT_COUNT {
                    self.inst_id = row.instrument;
                }
            }
            (Screen::Instrument, Screen::Table) => {
                let tbl = project.instruments[self.inst_id as usize].default_table;
                if tbl != EMPTY_U8 {
                    self.table_id = tbl;
                }
            }
            _ => {}
        }
        self.project_sub = ProjectSubView::Main;
        self.selection = None;
        self.map_col = col;
        self.screen = next;
        if next == Screen::Lab {
            self.lab_enter(project);
        }
    }

    fn map_allowed(&self) -> bool {
        self.confirm.is_none() && self.save_as.is_none() && !self.sample_browser.open && !self.fx_picker.open && self.kind_picker.is_none() && self.shape_picker.is_none() && self.naming_inst.is_none()
    }

    pub(crate) fn map_open(&self) -> bool {
        self.held.select && self.map_allowed()
    }

    /// The map also shows while Shift is held on a keyboard, where it is only for looking at:
    /// every Shift chord still works.
    pub(crate) fn map_visible(&self) -> bool {
        self.map_open() || (self.map_allowed() && self.map_peek.is_some_and(|ms| ms >= PEEK_MS))
    }

    /// Follows Shift on a keyboard. Gamepads have Select for the map, so L1 never shows it.
    pub(crate) fn track_map_peek(&mut self, btn: Button, down: bool) {
        if btn == Button::Shift {
            self.map_peek = (down && !self.pad_hints).then_some(0);
        } else if down && self.map_peek.is_some() {
            // Moving shows the map at once; any other chord puts it away until Shift is pressed again
            self.map_peek = DIRS.contains(&btn).then_some(PEEK_MS);
        }
    }

    /// With the map open the D-pad changes screen. Other buttons wait, except Play.
    /// Returns whether the press was used up.
    pub(crate) fn map_press(&mut self, btn: Button, project: &Project) -> bool {
        if !self.map_open() || btn == Button::Play {
            return false;
        }
        self.navigate_screen(btn, project);
        true
    }

    pub(crate) fn render_map(&self, fb: &mut Framebuffer, any_bent: bool, t: &Theme) {
        const CELL_W: usize = 48;
        const CELL_H: usize = 26;
        const X: usize = (FB_W - 5 * CELL_W) / 2;
        const Y: usize = (FB_H - 3 * CELL_H) / 2;
        fb.blend_rect(0, 0, FB_W, FB_H, t.bg, 170);
        self.draw_split_pane(fb, X - 7, Y - 7, 5 * CELL_W + 14, 3 * CELL_H + 14, t);
        fb.draw_rect_outline(X - 7, Y - 7, 5 * CELL_W + 14, 3 * CELL_H + 14, t.accent);

        for (screen, row, first, last) in MAP {
            let (x, y) = (X + first * CELL_W + 1, Y + row * CELL_H + 1);
            let (w, h) = ((last - first + 1) * CELL_W - 2, CELL_H - 2);
            let label = screen.title();
            let (lx, ly) = (x + (w - (label.len() * 6 - 1)) / 2, y + (h - 7) / 2);
            if screen == self.screen {
                fb.fill_rect(x, y, w, h, t.accent);
                fb.draw_str_px(lx, ly, label, t.on_accent, None);
                continue;
            }
            // One press away stands out from the rest
            let near = DIRS.iter().any(|&d| self.neighbour(d).is_some_and(|(s, _)| s == screen));
            fb.fill_rect(x, y, w, h, t.bg);
            fb.draw_rect_outline(x, y, w, h, if near { t.fg } else { t.border });
            let col = if screen == Screen::Perform && any_bent {
                t.accent
            } else if near {
                t.fg
            } else {
                t.dim
            };
            fb.draw_str_px(lx, ly, label, col, None);
        }
    }
}
