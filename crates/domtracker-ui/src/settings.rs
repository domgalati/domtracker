//! Per-user settings as small readable text, and the SETTINGS view of PROJECT. File access lives in the app.

use crate::font::FontId;
use crate::framebuffer::{Color, Framebuffer, Theme, ThemeId};
use crate::render::PANE_H;
use crate::saving::{show_dir, SONGS_DIR};
use crate::state::{Button, ProjectSubView, UiAction, UiState};
use domtracker_core::perform::Quantize;

/// What DomTracker opens with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OnStart {
    #[default]
    LastSong,
    Demo,
    Blank,
}

/// How fast a held D-pad repeats on a gamepad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyRepeat {
    Slow,
    #[default]
    Normal,
    Fast,
}

impl OnStart {
    const ALL: [Self; 3] = [Self::LastSong, Self::Demo, Self::Blank];

    fn name(self) -> &'static str {
        match self {
            Self::LastSong => "LAST SONG",
            Self::Demo => "DEMO SONG",
            Self::Blank => "BLANK SONG",
        }
    }
}

impl KeyRepeat {
    const ALL: [Self; 3] = [Self::Slow, Self::Normal, Self::Fast];

    fn name(self) -> &'static str {
        match self {
            Self::Slow => "SLOW",
            Self::Normal => "NORMAL",
            Self::Fast => "FAST",
        }
    }

    /// The wait before the first repeat and between the others, in ms.
    pub(crate) fn times(self) -> (u64, u64) {
        match self {
            Self::Slow => (400, 90),
            Self::Normal => (280, 55),
            Self::Fast => (200, 33),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Where new songs go, from the folder DomTracker runs from.
    pub songs_dir: String,
    pub on_start: OnStart,
    /// 0 is off.
    pub autosave_secs: u16,
    pub key_repeat: KeyRepeat,
    /// A and B the other way around from what was detected.
    pub swap_ab: bool,
    /// In samples. Used from the next start.
    pub audio_buffer: u16,
    /// How long sound takes to come out after leaving the app, in ms.
    pub audio_delay: u16,
    /// The song that was opened or saved last, as `songs_dir`. Empty if there's none.
    pub last_song: String,
}

const AUTOSAVES: [u16; 4] = [0, 20, 60, 300];
pub const AUDIO_BUFFERS: [u16; 5] = [256, 512, 1024, 2048, 4096];
pub const MOST_AUDIO_DELAY: u16 = 500;

impl Default for Settings {
    fn default() -> Self {
        Self {
            songs_dir: SONGS_DIR.to_string(),
            on_start: OnStart::default(),
            autosave_secs: 20,
            key_repeat: KeyRepeat::default(),
            swap_ab: false,
            audio_buffer: 1024,
            // The TrimUI Brick's sound hardware holds 21 to 37 ms
            audio_delay: 25,
            last_song: String::new(),
        }
    }
}

// The rows of SETTINGS
const THEME: usize = 0;
const COLORS: usize = 1;
const FONT: usize = 2;
pub(crate) const SONGS: usize = 3;
const START: usize = 4;
const AUTOSAVE: usize = 5;
const REPEAT: usize = 6;
const SWAP: usize = 7;
const BUFFER: usize = 8;
const DELAY: usize = 9;
pub const SETTINGS_ROWS: usize = 10;

/// The next one in a list, stopping at its ends.
fn step<T: Copy + PartialEq>(list: &[T], now: T, sign: i32) -> T {
    let at = list.iter().position(|&v| v == now).unwrap_or(0) as i32;
    list[(at + sign).clamp(0, list.len() as i32 - 1) as usize]
}

/// The colours the theme editor can change, with their names in the settings file.
fn editable(t: &mut Theme) -> [(&'static str, &mut Color); 7] {
    [
        ("BG", &mut t.bg),
        ("PANEL", &mut t.panel),
        ("TEXT", &mut t.fg),
        ("ACCENT", &mut t.accent),
        ("CYAN", &mut t.cyan),
        ("GREEN", &mut t.green),
        ("FX", &mut t.pink),
    ]
}

impl UiState {
    pub fn settings_text(&self) -> String {
        let mut out = format!("THEME {}\nFONT {}\n", self.theme_id.name(), self.font.name());
        let mut theme = self.custom_theme;
        for (name, c) in editable(&mut theme) {
            out.push_str(&format!("COLOR {name} {:02X}{:02X}{:02X}\n", c.0, c.1, c.2));
        }
        let s = &self.settings;
        out.push_str(&format!("SONGS {}\nSTART {}\nAUTOSAVE {}\n", s.songs_dir, s.on_start.name(), s.autosave_secs));
        out.push_str(&format!("REPEAT {}\nSWAPAB {}\n", s.key_repeat.name(), s.swap_ab as u8));
        out.push_str(&format!("BUFFER {}\nDELAY {}\n", s.audio_buffer, s.audio_delay));
        if !s.last_song.is_empty() {
            out.push_str(&format!("LAST {}\n", s.last_song));
        }
        out.push_str(&format!("QUANTIZE {}\n", self.perform.quantize.name()));
        out.push_str(&self.perform.pads_text());
        if self.game_best > 0 {
            out.push_str(&format!("SIGNAL {}\n", self.game_best));
        }
        out
    }

    /// Applies saved settings, ignoring anything unrecognised.
    pub fn apply_settings(&mut self, text: &str) {
        for line in text.lines() {
            // These can have spaces in them
            if let Some((key, rest)) = line.split_once(' ') {
                let rest = rest.trim();
                match key {
                    "FONT" => {
                        if let Some(&id) = FontId::ALL.iter().find(|f| f.name() == rest) {
                            self.font = id;
                        }
                        continue;
                    }
                    "PAD" => {
                        self.perform.read_pad(rest);
                        continue;
                    }
                    "SONGS" if !rest.is_empty() => {
                        self.settings.songs_dir = rest.to_string();
                        continue;
                    }
                    "LAST" => {
                        self.settings.last_song = rest.to_string();
                        continue;
                    }
                    "START" => {
                        if let Some(&v) = OnStart::ALL.iter().find(|v| v.name() == rest) {
                            self.settings.on_start = v;
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            let s = &mut self.settings;
            let parts: Vec<&str> = line.split_whitespace().collect();
            match parts[..] {
                ["THEME", name] => {
                    if let Some(&id) = ThemeId::ALL.iter().find(|t| t.name() == name) {
                        self.set_theme_preset(id);
                    }
                }
                ["QUANTIZE", name] => {
                    if let Some(&q) = Quantize::ALL.iter().find(|q| q.name() == name) {
                        self.perform.quantize = q;
                    }
                }
                ["AUTOSAVE", v] => {
                    s.autosave_secs = v.parse().ok().filter(|v| AUTOSAVES.contains(v)).unwrap_or(s.autosave_secs)
                }
                ["REPEAT", name] => {
                    s.key_repeat = KeyRepeat::ALL.into_iter().find(|v| v.name() == name).unwrap_or(s.key_repeat)
                }
                ["SWAPAB", v] => s.swap_ab = v == "1",
                ["BUFFER", v] => {
                    s.audio_buffer = v.parse().ok().filter(|v| AUDIO_BUFFERS.contains(v)).unwrap_or(s.audio_buffer)
                }
                ["DELAY", v] => s.audio_delay = v.parse().map_or(s.audio_delay, |v: u16| v.min(MOST_AUDIO_DELAY)),
                ["SIGNAL", best] => self.game_best = best.parse().unwrap_or(0),
                ["COLOR", name, hex] if hex.len() == 6 => {
                    let Ok(v) = u32::from_str_radix(hex, 16) else { continue };
                    for (n, c) in editable(&mut self.custom_theme) {
                        if n == name {
                            *c = Color((v >> 16) as u8, (v >> 8) as u8, v as u8);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    pub(crate) fn settings_press(&mut self, btn: Button) -> UiAction {
        if btn == Button::Opt {
            self.project_sub = ProjectSubView::Main;
            return UiAction::None;
        }
        let dpad = match btn {
            Button::Right | Button::Up => 1,
            Button::Left | Button::Down => -1,
            _ => 0,
        };
        if self.held.edit && dpad != 0 {
            self.adjust_setting(dpad, matches!(btn, Button::Up | Button::Down));
            return UiAction::None;
        }
        match btn {
            Button::Up => self.settings_row = self.settings_row.saturating_sub(1),
            Button::Down => self.settings_row = (self.settings_row + 1).min(SETTINGS_ROWS - 1),
            Button::Edit if self.settings_row == COLORS => self.project_sub = ProjectSubView::ThemeView,
            Button::Edit if self.settings_row == SONGS => {
                let dir = self.songs_dir();
                self.open_folder_picker(&dir);
            }
            _ => {}
        }
        UiAction::None
    }

    fn adjust_setting(&mut self, sign: i32, coarse: bool) {
        let s = &mut self.settings;
        match self.settings_row {
            THEME => {
                let next = self.theme_id.step(sign);
                self.set_theme_preset(next);
            }
            FONT => self.font = self.font.step(sign),
            START => s.on_start = step(&OnStart::ALL, s.on_start, sign),
            AUTOSAVE => s.autosave_secs = step(&AUTOSAVES, s.autosave_secs, sign),
            REPEAT => s.key_repeat = step(&KeyRepeat::ALL, s.key_repeat, sign),
            SWAP => s.swap_ab = sign > 0,
            BUFFER => s.audio_buffer = step(&AUDIO_BUFFERS, s.audio_buffer, sign),
            DELAY => {
                let by = if coarse { 50 } else { 5 };
                s.audio_delay = (s.audio_delay as i32 + sign * by).clamp(0, MOST_AUDIO_DELAY as i32) as u16;
            }
            _ => {}
        }
    }

    /// For the bottom row while Edit is held.
    pub(crate) fn settings_edit_help(&self) -> Option<&'static str> {
        match self.settings_row {
            COLORS | SONGS => None,
            DELAY => Some("←→:+-5 MS  ↑↓:+-50 MS"),
            _ => Some("{D}:CHANGE"),
        }
    }

    pub(crate) fn settings_help(&self) -> &'static str {
        match self.settings_row {
            COLORS => "{E}:OPEN  {O}:BACK",
            SONGS => "{E}:CHOOSE A FOLDER  {O}:BACK",
            _ => "{E}+←→:CHANGE  {O}:BACK",
        }
    }

    pub(crate) fn render_settings(&self, fb: &mut Framebuffer, t: &Theme) {
        fb.draw_str_px(8, 25, &self.hint("SETTINGS  ({O}:BACK)"), t.cyan, None);
        fb.fill_rect(6, 34, 190, 1, t.border);
        let s = &self.settings;
        let autosave = match s.autosave_secs {
            0 => "OFF".to_string(),
            secs if secs < 60 => format!("EVERY {secs} SEC"),
            secs => format!("EVERY {} MIN", secs / 60),
        };
        let [forced_buffer, forced_delay] = self.forced_audio;
        let rows: [(usize, &str, String); SETTINGS_ROWS] = [
            (THEME, "THEME", self.theme_id.name().to_string()),
            (COLORS, "COLORS", "CHANGE THEM >".to_string()),
            (FONT, "FONT", self.font.name().to_string()),
            (SONGS, "SONGS FOLDER", {
                let dir = show_dir(&self.songs_dir());
                let skip = dir.chars().count().saturating_sub(17);
                dir.chars().skip(skip).collect()
            }),
            (START, "ON START", s.on_start.name().to_string()),
            (AUTOSAVE, "AUTOSAVE", autosave),
            (REPEAT, "KEY REPEAT", s.key_repeat.name().to_string()),
            (SWAP, "A/B BUTTONS", if s.swap_ab { "SWAPPED" } else { "NORMAL" }.to_string()),
            (BUFFER, "AUDIO BUFFER", forced_buffer.unwrap_or(s.audio_buffer).to_string()),
            (DELAY, "AUDIO DELAY", format!("{} MS", forced_delay.unwrap_or(s.audio_delay))),
        ];
        for (row, label, val) in rows {
            let (py, cur) = (42 + row * 14, self.settings_row == row);
            fb.draw_str_px(10, py, label, t.dim, None);
            fb.draw_str_px(90, py, &val, if cur { t.on_accent } else { t.fg }, cur.then_some(t.accent));
        }

        self.draw_split_pane(fb, 202, 25, 112, PANE_H, t);
        fb.draw_str_px(208, 31, rows_title(self.settings_row), t.accent, None);
        fb.fill_rect(208, 41, 100, 1, t.border);
        // Up to 16 characters a line
        let about: &[&str] = match self.settings_row {
            THEME | COLORS => &[],
            FONT => &["ABCDEFGHIJKLM", "NOPQRSTUVWXYZ", "0123456789", "C-4 7F 0A OFS"],
            SONGS => &["WHERE NEW SONGS", "ARE SAVED, AND", "WHERE LOAD", "STARTS LOOKING."],
            START => &["WHAT'S OPEN WHEN", "DOMTRACKER", "STARTS."],
            AUTOSAVE => &["KEEPS UNSAVED", "WORK SAFE IN A", "FILE OF ITS OWN.", "", "YOUR SONG'S FILE", "ONLY CHANGES", "WHEN YOU SAVE."],
            REPEAT => &["HOW FAST A HELD", "D-PAD REPEATS.", "", "KEYBOARDS GO BY", "THE COMPUTER'S", "OWN SETTING."],
            SWAP => &["IF A AND B DO", "EACH OTHER'S JOB", "ON YOUR DEVICE,", "SWAP THEM.", "", "CHANGES WHEN YOU", "LET GO."],
            _ if self.forced(self.settings_row) => &["SET WHERE", "DOMTRACKER IS", "STARTED, SO IT", "CAN'T CHANGE", "HERE."],
            BUFFER => &["RAISE IT IF THE", "SOUND CRACKLES.", "", "LOWER IT FOR", "QUICKER PADS.", "", "CHANGES THE NEXT", "TIME YOU START", "DOMTRACKER."],
            _ => &["RAISE IT IF PADS", "CATCH THE STEP", "AFTER THE ONE", "YOU HEARD.", "", "TRY 200 FOR", "BLUETOOTH."],
        };
        for (i, line) in about.iter().enumerate() {
            fb.draw_str_px(208, 48 + i * 11, line, t.fg, None);
        }
        if self.settings_row <= COLORS {
            fb.draw_str_px(208, 48, self.theme_id.name(), t.fg, None);
            for (i, &c) in [t.accent, t.cyan, t.green, t.pink, t.orange, t.red].iter().enumerate() {
                fb.fill_rect(208 + i * 16, 62, 13, 13, c);
            }
        }
    }

    /// Whether the system has set this one in place of the user.
    fn forced(&self, row: usize) -> bool {
        self.forced_audio[row - BUFFER].is_some()
    }
}

fn rows_title(row: usize) -> &'static str {
    ["THEME", "COLORS", "FONT", "SONGS FOLDER", "ON START", "AUTOSAVE", "KEY REPEAT", "A/B BUTTONS", "AUDIO BUFFER", "AUDIO DELAY"][row]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Screen;
    use domtracker_core::model::Project;

    fn on(row: usize) -> UiState {
        UiState { screen: Screen::Project, project_sub: ProjectSubView::Settings, settings_row: row, ..Default::default() }
    }

    fn tap(ui: &mut UiState, btns: &[Button]) {
        let mut p = Project::default();
        for &b in btns {
            ui.set_button(b, true, &mut p);
        }
        for &b in btns {
            ui.set_button(b, false, &mut p);
        }
    }

    #[test]
    fn every_setting_changes_with_buttons_and_is_kept() {
        for row in 0..SETTINGS_ROWS {
            let mut ui = on(row);
            let before = ui.settings_text();
            tap(&mut ui, &[Button::Edit, Button::Right]);
            if matches!(row, COLORS | SONGS) {
                continue; // these open something
            }
            let text = ui.settings_text();
            assert_ne!(text, before, "row {row}");
            assert!(!ui.dirty, "the song hasn't changed");
            let mut later = UiState::default();
            later.apply_settings(&text);
            assert_eq!(later.settings_text(), text, "row {row}");
            assert_eq!(later.settings, ui.settings);
            tap(&mut ui, &[Button::Edit, Button::Left]);
            assert_eq!(ui.settings_text(), before, "row {row}");
        }
    }

    #[test]
    fn settings_stay_in_range_and_ignore_nonsense() {
        let mut ui = on(DELAY);
        for _ in 0..20 {
            tap(&mut ui, &[Button::Edit, Button::Up]);
        }
        assert_eq!(ui.settings.audio_delay, MOST_AUDIO_DELAY);
        for _ in 0..20 {
            tap(&mut ui, &[Button::Edit, Button::Down]);
        }
        assert_eq!(ui.settings.audio_delay, 0);

        let mut ui = UiState::default();
        ui.apply_settings("SONGS \nSTART NOPE\nAUTOSAVE 7\nREPEAT\nREPEAT X\nBUFFER 1000\nDELAY -4\nSWAPAB maybe\n");
        assert_eq!(ui.settings, Settings::default());
        ui.apply_settings("SONGS my songs/live sets\nLAST my songs/A B.dtr\nDELAY 9999");
        assert_eq!((ui.settings.songs_dir.as_str(), ui.settings.last_song.as_str()), ("my songs/live sets", "my songs/A B.dtr"));
        assert_eq!(ui.settings.audio_delay, MOST_AUDIO_DELAY);
    }

    #[test]
    fn the_colors_lead_back_to_settings() {
        let mut ui = on(COLORS);
        tap(&mut ui, &[Button::Edit]);
        assert_eq!(ui.project_sub, ProjectSubView::ThemeView);
        tap(&mut ui, &[Button::Opt]);
        assert_eq!(ui.project_sub, ProjectSubView::Settings);
        tap(&mut ui, &[Button::Opt]);
        assert_eq!(ui.project_sub, ProjectSubView::Main);
    }
}
