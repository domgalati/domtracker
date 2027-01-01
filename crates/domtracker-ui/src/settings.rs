//! Per-user settings (theme, font, and PERFORM's quantize and the user's own pads) as small readable text. File access lives in the app.

use crate::font::FontId;
use crate::framebuffer::{Color, Theme, ThemeId};
use crate::state::UiState;
use domtracker_core::perform::Quantize;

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
            // Font names can have spaces
            if let Some(name) = line.strip_prefix("FONT ") {
                if let Some(&id) = FontId::ALL.iter().find(|f| f.name() == name.trim()) {
                    self.font = id;
                }
                continue;
            }
            // So can moves
            if let Some(pad) = line.strip_prefix("PAD ") {
                self.perform.read_pad(pad);
                continue;
            }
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
}
