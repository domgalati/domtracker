//! The MOD page of the INST screen: an instrument's two modulators, below its other settings.

use domtracker_core::model::{FilterMode, Instrument, InstrumentKind, ModDest, ModKind, Modulator, Project};
use domtracker_dsp::components::lfo;

use crate::framebuffer::{Framebuffer, Theme};
use crate::render::{Bar, PANE_H};
use crate::state::UiState;

/// Rows each modulator has: TYPE, DEST, AMOUNT, then four for its timing.
const ROWS_EACH: usize = 7;
pub(crate) const MOD_ROWS: usize = 2 * ROWS_EACH;

fn is_lfo(m: &Modulator) -> bool {
    !matches!(m.kind, ModKind::Off | ModKind::Envelope)
}

/// What a modulator moves, by the name `kind` gives it.
fn dest_name(kind: InstrumentKind, dest: ModDest) -> &'static str {
    match (kind, dest) {
        (InstrumentKind::Analog, ModDest::Timbre) => "WIDTH",
        (InstrumentKind::Analog, ModDest::Color) => "SUB",
        (InstrumentKind::Rings, ModDest::Timbre) => "STRUCT",
        (InstrumentKind::Rings, ModDest::Color) => "BRIGHT",
        _ => dest.name(),
    }
}

/// The label, value and bar of a row, or `None` where this kind has nothing to set.
fn row(kind: InstrumentKind, m: &Modulator, r: usize) -> Option<(&'static str, String, Bar)> {
    let level = |label, v: u8| Some((label, format!("{v:02X}"), Bar::Level(v)));
    match r {
        0 => Some(("TYPE", m.kind.name().to_string(), Bar::None)),
        _ if m.kind == ModKind::Off => None,
        1 => Some(("DEST", dest_name(kind, m.dest).to_string(), Bar::None)),
        2 => {
            let sign = if m.amount < 0 { '-' } else { '+' };
            let bar = Bar::Centred((m.amount as i16 + 0x80) as u8);
            Some(("AMOUNT", format!("{sign}{:02X}", m.amount.unsigned_abs()), bar))
        }
        3 if is_lfo(m) => level("RATE", m.rate),
        3 => level("ATTACK", m.rate),
        _ if is_lfo(m) => None,
        4 => level("DECAY", m.decay),
        5 => level("SUSTAIN", m.sustain),
        _ => level("RELEASE", m.release),
    }
}

impl UiState {
    /// Changes the MOD row under the cursor by one choice, or a value by `step`.
    pub(crate) fn mod_adjust(inst: &mut Instrument, at: usize, sign: i32, step: i32) {
        let kind = inst.kind;
        let m = &mut inst.mods[at / ROWS_EACH];
        if row(inst.kind, m, at % ROWS_EACH).is_none() {
            return;
        }
        let adj = |v: &mut u8| *v = (*v as i32 + step).clamp(0, 255) as u8;
        match at % ROWS_EACH {
            0 => m.step_kind(sign),
            1 => {
                m.dest = m.dest.step(sign);
                // Samplers have no timbre or color, and only Analog has FM
                while match m.dest {
                    ModDest::Timbre | ModDest::Color => kind == InstrumentKind::Sampler,
                    ModDest::Fm => kind != InstrumentKind::Analog,
                    _ => false,
                } {
                    m.dest = m.dest.step(sign);
                }
            }
            2 => m.amount = (m.amount as i32 + step).clamp(-127, 127) as i8,
            3 => adj(&mut m.rate),
            4 => adj(&mut m.decay),
            5 => adj(&mut m.sustain),
            _ => adj(&mut m.release),
        }
    }

    /// Removes the modulator if the cursor is on its TYPE row.
    pub(crate) fn mod_clear(inst: &mut Instrument, at: usize) {
        if at % ROWS_EACH == 0 {
            inst.mods[at / ROWS_EACH] = Modulator::default();
        }
    }

    pub(crate) fn mod_clear_label(at: usize) -> Option<&'static str> {
        (at % ROWS_EACH == 0).then_some("REMOVE")
    }

    /// What the D-pad does while Edit is held.
    pub(crate) fn mod_edit_help(at: usize) -> &'static str {
        if at % ROWS_EACH < 2 { "{D}:CHANGE" } else { "←→:+-1  ↑↓:+-16" }
    }

    pub(crate) fn mod_help(at: usize) -> &'static str {
        match at % ROWS_EACH {
            0 => "{E}+←→:ENVELOPE OR LFO  {O}+{E}:REMOVE",
            _ => "{E}+{D}:EDIT  {A}:AUDITION  {O}+↑:BACK",
        }
    }

    /// Why a modulator on the cutoff can't be heard, as two lines of up to 17 characters.
    fn mod_tip(inst: &Instrument, at: usize) -> Option<[&'static str; 2]> {
        let m = &inst.mods[at / ROWS_EACH];
        if m.kind == ModKind::Off || m.dest != ModDest::Cutoff {
            None
        } else if inst.filter_mode == FilterMode::Off {
            Some(["FILTER IS OFF, SO", "THIS DOES NOTHING"])
        } else if m.amount > 0 && inst.cutoff >= 0xE0 {
            Some(["LOWER THE CUTOFF", "SO THIS OPENS IT"])
        } else {
            None
        }
    }

    pub(crate) fn render_mods(&self, fb: &mut Framebuffer, project: &Project, at: usize, t: &Theme) {
        let inst = &project.instruments[self.inst_id as usize];
        self.draw_inst_title(fb, inst, t);
        self.draw_split_pane(fb, 198, 25, 116, PANE_H, t);
        for (i, m) in inst.mods.iter().enumerate() {
            let top = 38 + i * (ROWS_EACH * 10 + 6);
            if i > 0 {
                fb.fill_rect(6, top - 4, 184, 1, t.border);
            }
            let title = ["MOD 1", "MOD 2"][i];
            fb.draw_str_px(190 - title.len() * 6, top, title, t.cyan, None);
            for r in 0..ROWS_EACH {
                let (label, val, bar) =
                    row(inst.kind, m, r).unwrap_or(("--", "--".to_string(), Bar::None));
                let is_cur = at == i * ROWS_EACH + r;
                self.draw_param_row(fb, top + r * 10, label, &val, t.fg, bar, is_cur, t);
            }

            // What it does to the sound, over time
            let y = 31 + i * 78;
            fb.draw_str_px(205, y, title, t.cyan, None);
            fb.fill_rect(205, y + 10, 102, 1, t.border);
            if m.kind == ModKind::Off {
                fb.draw_str_px(205, y + 16, "OFF", t.dim, None);
                continue;
            }
            fb.draw_str_px(205, y + 16, &format!("{}>{}", m.kind.name(), dest_name(inst.kind, m.dest)), t.accent, None);
            if is_lfo(m) {
                draw_lfo(fb, m.kind, (205, y + 27, 102, 38), t);
            } else {
                self.draw_env_curve(fb, m.env(), 205, y + 27, 102, 38, t);
            }
        }
        for (i, line) in Self::mod_tip(inst, at).into_iter().flatten().enumerate() {
            fb.draw_str_px(205, 178 + i * 9, line, t.accent, None);
        }
        fb.draw_str_px(205, 197, &self.hint("{A}:AUDITION"), t.dim, None);
        fb.draw_str_px(205, 207, &self.hint("{O}+↑↓:MAIN/FILE"), t.dim, None);
    }
}

/// Two cycles of an LFO.
fn draw_lfo(fb: &mut Framebuffer, kind: ModKind, (x, y, w, h): (usize, usize, usize, usize), t: &Theme) {
    fb.fill_rect(x, y, w, h, t.bg);
    fb.draw_rect_outline(x, y, w, h, t.border);
    let mid = (y + h / 2) as f32;
    let py = |i: usize| {
        let phase = (i as f32 * 2.0 / (w - 6) as f32) % 1.0;
        (mid - lfo(kind, phase) * (h as f32 / 2.0 - 4.0)).round() as i32
    };
    for i in 1..w - 6 {
        fb.draw_line((x + 2 + i) as i32, py(i - 1), (x + 3 + i) as i32, py(i), t.accent);
    }
}
