//! PERFORM screen: four pads on the face buttons play bends and effects over the song while they're
//! held, and the D-pad shapes the last one pressed. Letting go drops the track back into the song.

use domtracker_core::fx::FxCmd;
use domtracker_core::model::{Project, EMPTY_U8, PHRASE_STEPS, TRACK_COUNT};
use domtracker_core::perform::{Bend, FxMove, LiveFx, Quantize};
use domtracker_core::sequencer::TrackPlayhead;

use crate::framebuffer::{Framebuffer, Theme};
use crate::state::{Button, UiAction, UiState};

/// Something to play on a track. A track can have one bend, and any effects on top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Move {
    Bend(Bend),
    Fx(LiveFx),
}

/// Moves are numbered: LOOP, REVERSE, then `FxMove::ALL`.
const LOOP: usize = 0;
const REVERSE: usize = 1;
const FIRST_FX: usize = 2;
const MOVES: usize = FIRST_FX + FxMove::COUNT;

/// What a pad plays.
#[derive(Debug, Clone, Copy)]
enum Pad {
    Loop,
    Reverse,
    Fx(FxCmd),
}

impl Pad {
    fn id(self) -> usize {
        match self {
            Pad::Loop => LOOP,
            Pad::Reverse => REVERSE,
            Pad::Fx(cmd) => FIRST_FX + FxMove::index_of(cmd),
        }
    }
}

/// The buttons the pads are on, in the order `BANKS` lists them.
const KEYS: [Button; 4] = [Button::Edit, Button::Opt, Button::PadTop, Button::PadLeft];

pub const BANK_COUNT: usize = 6;

/// The pads, four at a time. Only one GLITCH effect is heard at once on a track, so most banks mix
/// those with others that stack.
#[rustfmt::skip]
const BANKS: [(&str, [Pad; 4]); BANK_COUNT] = {
    use Pad::*;
    [
        ("MAIN",   [Loop, Fx(FxCmd::Lps), Fx(FxCmd::Eht), Fx(FxCmd::Gat)]),
        ("TAPE",   [Fx(FxCmd::Tps), Fx(FxCmd::Aka), Fx(FxCmd::Rvt), Fx(FxCmd::Slk)]),
        ("CHOP",   [Fx(FxCmd::Rnd), Fx(FxCmd::Stu), Fx(FxCmd::Pch), Fx(FxCmd::Skp)]),
        ("SPACE",  [Fx(FxCmd::Frz), Reverse, Fx(FxCmd::Det), Fx(FxCmd::Wob)]),
        ("TUNE",   [Fx(FxCmd::Rsn), Fx(FxCmd::Cmb), Fx(FxCmd::Shf), Fx(FxCmd::Rpt)]),
        ("DIRT",   [Fx(FxCmd::Drv), Fx(FxCmd::Cru), Fx(FxCmd::Rng), Fx(FxCmd::Jet)]),
    ]
};

/// A pad being held down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeldPad {
    key: Button,
    id: usize,
    /// The tracks it is playing on, one bit each.
    mask: u8,
    /// Pressed with Shift, to change its settings without playing it.
    silent: bool,
}

#[derive(Debug, Clone)]
pub struct PerformState {
    /// Which four pads are under the buttons.
    pub bank: usize,
    /// How each move is set, remembered per move: left and right, then up and down.
    settings: [[usize; 2]; MOVES],
    /// Tracks picked to be played together, one bit each. Empty means just the cursor's track.
    pub group: u8,
    /// Pads held down, oldest first. The D-pad shapes the last.
    pub held: Vec<HeldPad>,
    /// Alt is down and nothing else has been pressed since, so letting go will be a tap.
    pub alt_tap: bool,
    /// Shift was down too, so that tap changes `quantize`.
    quantize_tap: bool,
    /// When a pad starts playing after it's pressed. Kept with the user's settings.
    pub quantize: Quantize,
}

impl Default for PerformState {
    fn default() -> Self {
        let settings = std::array::from_fn(|id| match id {
            LOOP => [5, 0], // 4 steps
            REVERSE => [0, 0],
            _ => [FxMove::ALL[id - FIRST_FX].default, FxMove::ALL[id - FIRST_FX].shape_default],
        });
        Self {
            bank: 0,
            settings,
            group: 0,
            held: Vec::new(),
            alt_tap: false,
            quantize_tap: false,
            quantize: Quantize::default(),
        }
    }
}

fn move_name(id: usize) -> &'static str {
    match id {
        LOOP => "LOOP",
        REVERSE => "REVERSE",
        _ => FxMove::ALL[id - FIRST_FX].name,
    }
}

/// What the D-pad changes about a move: left and right, then up and down. Empty for nothing.
fn axis_names(id: usize) -> [&'static str; 2] {
    match id {
        LOOP => ["STEPS", ""],
        REVERSE => ["", ""],
        _ => [FxMove::ALL[id - FIRST_FX].amount_name, FxMove::ALL[id - FIRST_FX].shape_name],
    }
}

/// How many settings there are along each of those.
fn axis_lens(id: usize) -> [usize; 2] {
    match id {
        LOOP => [Bend::LOOPS.len(), 0],
        REVERSE => [0, 0],
        _ => [FxMove::ALL[id - FIRST_FX].amounts.len(), FxMove::ALL[id - FIRST_FX].shapes.len()],
    }
}

/// Whether a move is playing on a track.
fn is_on(head: &TrackPlayhead, id: usize) -> bool {
    match id {
        LOOP => head.bend.is_some_and(|b| b != Bend::Reverse),
        REVERSE => head.bend == Some(Bend::Reverse),
        _ => head.fx[id - FIRST_FX].is_some(),
    }
}

/// Whether a move has been pressed for a track but hasn't started yet.
fn is_waiting(head: &TrackPlayhead, id: usize) -> bool {
    match id {
        LOOP => head.bend_waiting.is_some_and(|b| b != Bend::Reverse),
        REVERSE => head.bend_waiting == Some(Bend::Reverse),
        _ => head.fx_waiting[id - FIRST_FX],
    }
}

impl PerformState {
    fn current(&self, id: usize) -> Move {
        let [amount, shape] = self.settings[id];
        match id {
            LOOP => Move::Bend(Bend::LOOPS[amount]),
            REVERSE => Move::Bend(Bend::Reverse),
            _ => Move::Fx(FxMove::live(id - FIRST_FX, amount, shape)),
        }
    }

    /// Where a move stands on each of its axes, in words.
    fn setting_names(&self, id: usize) -> [String; 2] {
        let [amount, shape] = self.settings[id];
        match id {
            LOOP => [Bend::LOOPS[amount].amount(), String::new()],
            REVERSE => Default::default(),
            _ => {
                let m = &FxMove::ALL[id - FIRST_FX];
                [m.amounts[amount].0.to_string(), m.shapes.get(shape).map_or(String::new(), |s| s.0.to_string())]
            }
        }
    }

    /// Turns a move up or down along an axis, stopping at either end. Returns whether it changed.
    fn step(&mut self, id: usize, axis: usize, up: bool) -> bool {
        let last = axis_lens(id)[axis].saturating_sub(1);
        let at = &mut self.settings[id][axis];
        let before = *at;
        *at = if up { (before + 1).min(last) } else { before.saturating_sub(1) };
        *at != before
    }

    /// The action for a pad that was just pressed, which waits for `quantize`.
    fn press(&self, pad: HeldPad) -> UiAction {
        let mut action = self.play(pad, true);
        if let UiAction::Bend { start, .. } | UiAction::LiveFx { start, .. } = &mut action {
            *start = Some(self.quantize);
        }
        action
    }

    /// The action that changes how a pressed pad plays, or takes it off again.
    fn play(&self, pad: HeldPad, on: bool) -> UiAction {
        if pad.silent {
            return UiAction::None;
        }
        match self.current(pad.id) {
            Move::Bend(bend) => UiAction::Bend { mask: pad.mask, bend: on.then_some(bend), start: None },
            Move::Fx(fx) => UiAction::LiveFx { mask: pad.mask, fx, on, start: None },
        }
    }

    /// Whether the D-pad is setting a pad that isn't playing.
    pub(crate) fn is_setting(&self) -> bool {
        self.held.last().is_some_and(|h| h.silent)
    }

    /// What the D-pad does to the pad being held, if there is one.
    pub(crate) fn held_help(&self) -> Option<String> {
        let [amount, shape] = axis_names(self.held.last()?.id);
        let mut help = String::new();
        for (arrows, name) in [("←→", amount), ("↑↓", shape)] {
            if !name.is_empty() {
                help += &format!("{arrows}:{name}  ");
            }
        }
        Some(help + if self.is_setting() { "NOT PLAYING" } else { "{A}:LATCH" })
    }
}

impl UiState {
    /// X and Y are pads on PERFORM, and a second Shift and Audition everywhere else. Returns what a
    /// button is for now, which for a release is whatever it was when it was pressed.
    pub fn resolve_button(&mut self, btn: Button, down: bool) -> Button {
        let (i, other) = match btn {
            Button::PadLeft => (0, Button::Shift),
            Button::PadTop => (1, Button::Alt),
            _ => return btn,
        };
        if down {
            self.pad_is_other[i] = self.screen != crate::state::Screen::Perform
                || self.confirm.is_some()
                || self.game.is_some();
        }
        if self.pad_is_other[i] { other } else { btn }
    }

    /// Tracks the next move will be played on.
    fn perform_targets(&self) -> u8 {
        if self.perform.group != 0 { self.perform.group } else { 1 << self.song_track }
    }

    /// Letting go of a pad always ends its move, even if another screen is open by then. `None` if
    /// the button wasn't holding one.
    pub(crate) fn perform_release(&mut self, btn: Button) -> Option<UiAction> {
        let at = self.perform.held.iter().position(|h| h.key == btn)?;
        let pad = self.perform.held.remove(at);
        if pad.id < FIRST_FX && !pad.silent {
            // A track has one bend, so another that's still held takes over, or already has
            if let Some(&other) = self.perform.held.iter().rev().find(|h| h.id < FIRST_FX && !h.silent) {
                return Some(self.perform.play(other, true));
            }
        }
        Some(self.perform.play(pad, false))
    }

    /// A tap of Alt adds the track to the group, or takes it out. With Shift, it changes when pads
    /// start instead.
    pub(crate) fn perform_alt_release(&mut self) {
        if !std::mem::take(&mut self.perform.alt_tap) {
            return;
        }
        if self.perform.quantize_tap {
            self.perform.quantize = self.perform.quantize.next();
            self.set_status(match self.perform.quantize {
                Quantize::Step => "PADS START ON THE NEXT STEP".to_string(),
                Quantize::Bar => "PADS START ON THE NEXT BAR".to_string(),
                q => format!("PADS START ON THE NEXT {} NOTE", q.name()),
            });
        } else {
            self.perform.group ^= 1 << self.song_track;
        }
    }

    /// Flips the targeted tracks' mutes or solos: all on, unless they all are already.
    fn perform_flip(&self, flags: &mut [bool; TRACK_COUNT]) -> bool {
        let targets = self.perform_targets();
        let picked = |t: &usize| targets & (1 << t) != 0;
        let on = !(0..TRACK_COUNT).filter(picked).all(|t| flags[t]);
        (0..TRACK_COUNT).filter(picked).for_each(|t| flags[t] = on);
        on
    }

    /// Handles a press on the PERFORM screen, or returns `None` to leave it to the shared handling
    /// of Play and screen navigation.
    pub(crate) fn perform_press(&mut self, btn: Button, project: &mut Project) -> Option<UiAction> {
        let dpad = matches!(btn, Button::Up | Button::Down | Button::Left | Button::Right);
        if btn == Button::Play && self.held.shift && self.held.alt {
            self.dev_overlay = !self.dev_overlay;
            self.set_status(if self.dev_overlay { "DEV OVERLAY ON" } else { "DEV OVERLAY OFF" });
            return Some(UiAction::None);
        }
        if btn == Button::Play || (self.held.shift && dpad && !self.perform.is_setting()) {
            return None;
        }
        if let Some(slot) = KEYS.iter().position(|&k| k == btn) {
            let id = BANKS[self.perform.bank].1[slot].id();
            let pad = HeldPad { key: btn, id, mask: self.perform_targets(), silent: self.held.shift };
            self.perform.held.retain(|h| h.key != btn);
            // With Alt already down it is latched from the start
            if pad.silent || !self.held.alt {
                self.perform.held.push(pad);
            }
            return Some(self.perform.press(pad));
        }
        if btn == Button::Alt {
            // Forgetting what's held leaves it playing
            if self.perform.held.is_empty() {
                self.perform.alt_tap = true;
                self.perform.quantize_tap = self.held.shift;
            } else if self.perform.held.iter().any(|h| !h.silent) {
                self.perform.held.retain(|h| h.silent);
                self.set_status("LATCHED - TAP THE PAD TO END IT");
            }
            return Some(UiAction::None);
        }
        if !dpad {
            return Some(UiAction::None);
        }
        let up = matches!(btn, Button::Up | Button::Right);
        if let Some(&pad) = self.perform.held.last() {
            let axis = matches!(btn, Button::Up | Button::Down) as usize;
            if self.perform.step(pad.id, axis, up) {
                return Some(self.perform.play(pad, true));
            }
        } else if self.held.alt {
            match btn {
                Button::Up => self.perform.group = if self.perform.group == 0xFF { 0 } else { 0xFF },
                Button::Down => return Some(UiAction::Regroup),
                Button::Left => {
                    let on = self.perform_flip(&mut project.mixer.track_muted);
                    self.set_status(if on { "MUTED" } else { "UNMUTED" });
                }
                _ => {
                    let on = self.perform_flip(&mut project.mixer.track_solo);
                    self.set_status(if on { "SOLO ON" } else { "SOLO OFF" });
                }
            }
        } else {
            match btn {
                Button::Up | Button::Down => {
                    let step = if up { TRACK_COUNT - 1 } else { 1 };
                    self.song_track = (self.song_track + step) % TRACK_COUNT;
                }
                _ => {
                    let step = if up { 1 } else { BANKS.len() - 1 };
                    self.perform.bank = (self.perform.bank + step) % BANKS.len();
                }
            }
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
        for (tr, head) in heads.iter().enumerate() {
            self.render_lane(fb, project, tr, head, t);
        }
        if self.dev_overlay {
            self.render_dev(fb, heads, t);
        }
        fb.fill_rect(4, 146, 312, 1, t.border);
        self.render_pads(fb, heads, t);
        self.render_pad_shape(fb, t);
    }

    /// One track: its number, phrase and steps, then a badge for everything playing on it.
    fn render_lane(&self, fb: &mut Framebuffer, project: &Project, tr: usize, head: &TrackPlayhead, t: &Theme) {
        const LANE_H: usize = 15;
        const STEP_W: usize = 8;
        let y = 27 + tr * LANE_H;
        let targeted = self.perform_targets() & (1 << tr) != 0;
        if targeted {
            fb.blend_rect(4, y - 3, 312, LANE_H - 1, t.accent, 38);
        }
        if tr == self.song_track {
            fb.fill_rect(4, y - 3, 2, LANE_H - 1, t.accent);
        }
        let mx = &project.mixer;
        let silent = mx.track_muted[tr] || (mx.track_solo.contains(&true) && !mx.track_solo[tr]);
        let num_col = match () {
            _ if silent => t.red,
            _ if mx.track_solo[tr] => t.green,
            _ if targeted => t.accent,
            _ => t.fg,
        };
        fb.draw_str_px(10, y, &(tr + 1).to_string(), num_col, None);

        let phrase = if head.active && head.phrase != EMPTY_U8 {
            project.phrases.get(head.phrase as usize)
        } else {
            None
        };
        match phrase {
            Some(_) => fb.draw_str_px(20, y, &format!("{:02X}", head.phrase), t.dim, None),
            None => fb.draw_str_px(20, y, "--", t.faint, None),
        }
        for step in 0..PHRASE_STEPS {
            let x = 36 + step * STEP_W;
            let has_note = phrase.is_some_and(|p| p.rows[step].note != EMPTY_U8);
            let col = if has_note { t.cyan } else if step % 4 == 0 { t.border_hi } else { t.border };
            fb.fill_rect(x, y, STEP_W - 1, 7, t.panel);
            fb.fill_rect(x + 1, y + 2, STEP_W - 3, 3, col);
            if !head.active {
                continue;
            }
            if head.phrase_row == step {
                let col = if head.bend.is_some() { t.accent } else { t.green };
                fb.fill_rect(x, y, STEP_W - 1, 7, col);
            }
            // Where it will come home to
            if head.bend.is_some() && head.ghost.phrase_row == step {
                fb.draw_rect_outline(x, y, STEP_W - 1, 7, t.fg);
            }
        }

        let bend = head.bend.map(|b| (if b == Bend::Reverse { REVERSE } else { LOOP }, b.amount()));
        let fx = head.fx.iter().flatten().map(|f| (FIRST_FX + f.id as usize, f.amount().to_string()));
        let on: Vec<(usize, String)> = bend.into_iter().chain(fx).collect();
        const LEFT: usize = 170;
        const RIGHT: usize = 316;
        let width = |s: &str| s.len() * 6 + 5;
        let full = |(id, amount): &(usize, String)| format!("{} {amount}", move_name(*id)).trim_end().to_string();
        let brief = |(id, _): &(usize, String)| move_name(*id).to_string();
        let mut labels: Vec<String> = on.iter().map(full).collect();
        if labels.iter().map(|l| width(l)).sum::<usize>() > RIGHT - LEFT {
            labels = on.iter().map(brief).collect();
        }
        let mut x = LEFT;
        for (i, (label, (id, _))) in labels.iter().zip(&on).enumerate() {
            // Leave room to say how many more there are
            let more = if i + 1 < on.len() { width("+9") } else { 0 };
            if x + width(label) + more > RIGHT {
                fb.draw_str_px(x + 2, y, &format!("+{}", on.len() - i), t.cyan, None);
                break;
            }
            let w = width(label) - 1;
            let held = self.perform.held.iter().any(|h| h.id == *id && !h.silent && h.mask & (1 << tr) != 0);
            if held {
                fb.fill_rect(x, y - 2, w, 11, t.accent);
            } else {
                fb.draw_rect_outline(x, y - 2, w, 11, t.cyan);
            }
            fb.draw_str_px(x + 2, y, label, if held { t.on_accent } else { t.cyan }, None);
            x += w + 1;
        }
    }

    /// The four pads, laid out like the buttons they're on.
    fn render_pads(&self, fb: &mut Framebuffer, heads: &[TrackPlayhead; TRACK_COUNT], t: &Theme) {
        const W: usize = 69;
        const H: usize = 23;
        let place = |col: usize, row: usize| (4 + col * (W + 1), 150 + row * (H + 1));
        let (right, bottom, top, left) = (place(2, 1), place(1, 2), place(1, 0), place(0, 1));
        let (names, places) = match (self.pad_hints, self.xbox_pad) {
            (true, false) => (["A", "B", "X", "Y"], [right, bottom, top, left]),
            (true, true) => (["A", "B", "Y", "X"], [bottom, right, top, left]),
            (false, _) => (["Z", "X", "C", "V"], [right, bottom, top, left]),
        };
        let (bank, pads) = &BANKS[self.perform.bank];
        let targets = self.perform_targets();
        for (slot, pad) in pads.iter().enumerate() {
            let ((x, y), id) = (places[slot], pad.id());
            let pressed = self.perform.held.iter().find(|h| h.key == KEYS[slot]);
            let on_any = |tracks: u8, is: fn(&TrackPlayhead, usize) -> bool| {
                heads.iter().enumerate().any(|(tr, h)| tracks & (1 << tr) != 0 && is(h, id))
            };
            let latched = on_any(targets, is_on);
            // Blinks until its time comes, like a queued cell on SONG
            let held = if on_any(pressed.map_or(targets, |h| h.mask), is_waiting) {
                self.blink_ms % 300 < 180
            } else {
                pressed.is_some_and(|h| !h.silent)
            };
            fb.fill_rect(x, y, W, H, if held { t.accent } else { t.panel });
            fb.draw_rect_outline(x, y, W, H, if pressed.is_some() { t.accent } else if latched { t.cyan } else { t.border });
            let (key_col, name_col, set_col) =
                if held { (t.on_accent, t.on_accent, t.on_accent) } else { (t.cyan, t.fg, t.dim) };
            fb.draw_str_px(x + 3, y + 3, names[slot], key_col, None);
            fb.draw_str_px(x + 12, y + 3, move_name(id), name_col, None);
            let set = self.perform.setting_names(id).join(" ");
            fb.draw_str_px(x + 12, y + 13, set.trim_end(), set_col, None);
        }
        let (x, y) = place(1, 1);
        let count = format!("BANK {}/{}", self.perform.bank + 1, BANKS.len());
        fb.draw_str_px(x + (W - count.len() * 6) / 2, y + 3, &count, t.dim, None);
        fb.draw_str_px(x + (W - bank.len() * 6) / 2, y + 13, bank, t.accent, None);
        let (x, y) = place(0, 0);
        fb.draw_str_px(x + 3, y + 3, "QUANTIZE", t.dim, None);
        fb.draw_str_px(x + 3, y + 13, self.perform.quantize.name(), t.accent, None);
    }

    /// What the D-pad is doing to the pad being held, or what it's for when none is.
    fn render_pad_shape(&self, fb: &mut Framebuffer, t: &Theme) {
        const X: usize = 218;
        const Y: usize = 150;
        const W: usize = 86;
        self.draw_split_pane(fb, X, Y, 98, 71, t);
        let Some(pad) = self.perform.held.last() else {
            let keys = [("↑↓", "TRACK"), ("←→", "BANK"), ("{A}", "GROUP"), ("{A}+↓", "REGROUP"), ("{A}+←", "MUTE"), ("{A}+→", "SOLO")];
            for (i, (key, what)) in keys.iter().enumerate() {
                let y = Y + 5 + i * 11;
                fb.draw_str_px(X + 6, y, &self.hint(key), t.cyan, None);
                fb.draw_str_px(X + 92 - what.len() * 6, y, what, t.dim, None);
            }
            return;
        };
        fb.draw_str_px(X + 6, Y + 5, move_name(pad.id), t.accent, None);
        if pad.silent {
            fb.draw_str_px(X + 92 - 18, Y + 5, "SET", t.cyan, None);
        }
        let lens = axis_lens(pad.id);
        let [across, down] = lens.map(|n| n.max(1));
        let [at_x, at_y] = self.perform.settings[pad.id];
        let (top, height) = (Y + 16, 28);
        // Up on the D-pad is up here
        for col in 0..across {
            for row in 0..down {
                let (x0, x1) = (col * W / across, (col + 1) * W / across);
                let (y0, y1) = (row * height / down, (row + 1) * height / down);
                let (on_x, on_y) = (col == at_x, down - 1 - row == at_y);
                let col = match () {
                    _ if on_x && on_y => t.accent,
                    _ if on_x || (on_y && down > 1) => t.border_hi,
                    _ => t.border,
                };
                fb.fill_rect(X + 6 + x0, top + y0, x1 - x0 - 1, y1 - y0 - 1, col);
            }
        }
        let set = self.perform.setting_names(pad.id);
        for (i, (arrows, name)) in ["←→", "↑↓"].iter().zip(axis_names(pad.id)).enumerate() {
            if name.is_empty() {
                continue;
            }
            let y = Y + 48 + i * 11;
            fb.draw_str_px(X + 6, y, arrows, t.cyan, None);
            fb.draw_str_px(X + 18, y, name, t.dim, None);
            fb.draw_str_px(X + 92 - set[i].len() * 6, y, &set[i], t.fg, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_move_has_a_pad_and_fits_on_it() {
        let ids: Vec<usize> = BANKS.iter().flat_map(|b| b.1.map(Pad::id)).collect();
        assert_eq!(ids.len(), MOVES, "a move is on two pads");
        for id in 0..MOVES {
            assert!(ids.contains(&id), "{} is on no pad", move_name(id));
            assert!(move_name(id).len() <= 9, "{}", move_name(id));
            let mut s = PerformState::default();
            for amount in 0..axis_lens(id)[0].max(1) {
                for shape in 0..axis_lens(id)[1].max(1) {
                    s.settings[id] = [amount, shape];
                    let set = s.setting_names(id);
                    assert!(set.join(" ").trim_end().len() <= 9, "{}: {set:?}", move_name(id));
                    for (name, set) in axis_names(id).iter().zip(&set) {
                        assert!(2 + name.len() + set.len() <= 14, "{}: {name} {set}", move_name(id));
                    }
                }
            }
        }
    }
}
