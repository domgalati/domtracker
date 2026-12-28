//! PERFORM screen: bend each track's playhead live, then drop it back into the song.

use domtracker_core::model::{Project, EMPTY_U8, PHRASE_STEPS, TRACK_COUNT};
use domtracker_core::perform::Bend;
use domtracker_core::sequencer::TrackPlayhead;

use crate::framebuffer::{Framebuffer, Theme};
use crate::render::PANE_H;
use crate::state::{Button, UiAction, UiState};

#[derive(Debug, Clone, Default)]
pub struct PerformState {
    pub move_idx: usize,
    /// Tracks picked to be played together, one bit each. Empty means just the cursor's track.
    pub group: u8,
    /// Tracks being bent by the Edit button for as long as it is held.
    pub held: u8,
}

impl PerformState {
    pub fn bend(&self) -> Bend {
        Bend::ALL[self.move_idx.min(Bend::ALL.len() - 1)]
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
            mask => UiAction::Bend { mask, bend: None },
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
                return Some(self.perform_held_bend());
            }
            // Opt while Edit is held keeps the bend going after Edit is released
            Button::Opt if self.perform.held != 0 => {
                self.perform.held = 0;
                self.set_status("LATCHED - {O}:RELEASE  {S}+{E}:REGROUP ALL");
            }
            Button::Opt => {
                return Some(UiAction::ToggleBend {
                    mask: self.perform_targets(),
                    bend: self.perform.bend(),
                });
            }
            Button::Alt => self.perform.group ^= 1 << self.song_track,
            Button::Up | Button::Down => {
                let n = Bend::ALL.len();
                let step = if btn == Button::Up { n - 1 } else { 1 };
                self.perform.move_idx = (self.perform.move_idx + step) % n;
                if self.perform.held != 0 {
                    return Some(self.perform_held_bend());
                }
            }
            Button::Left | Button::Right => {
                let step = if btn == Button::Left { TRACK_COUNT - 1 } else { 1 };
                self.song_track = (self.song_track + step) % TRACK_COUNT;
            }
            _ => {}
        }
        Some(UiAction::None)
    }

    fn perform_held_bend(&self) -> UiAction {
        UiAction::Bend { mask: self.perform.held, bend: Some(self.perform.bend()) }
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
                let home = format!("HOME {:02X}:{:X}", head.ghost.phrase, head.ghost.phrase_row);
                fb.draw_str_px(202 - home.len() * 6, y, &home, t.dim, None);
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
        fb.draw_str_px(214, 31, "MOVE", t.accent, None);
        fb.fill_rect(214, 41, 94, 1, t.border);
        for (i, bend) in Bend::ALL.iter().enumerate() {
            let is_cur = i == self.perform.move_idx;
            fb.draw_str_px(
                214,
                47 + i * 14,
                &bend.name(),
                if is_cur { t.on_accent } else { t.fg },
                if is_cur { Some(t.accent) } else { None },
            );
        }
        fb.fill_rect(214, 150, 94, 1, t.border);
        let keys = [
            ("{E}", "HOLD"),
            ("{O}", "LATCH"),
            ("{A}", "+TRACK"),
            ("{S}+{E}", "REGROUP"),
        ];
        for (i, (key, what)) in keys.iter().enumerate() {
            let y = 158 + i * 16;
            let key = self.hint(key);
            fb.draw_str_px(214, y, &key, t.cyan, None);
            fb.draw_str_px(308 - what.len() * 6, y, what, t.dim, None);
        }
    }
}
