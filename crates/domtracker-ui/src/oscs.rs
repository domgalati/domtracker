//! The OSC page of the INST screen: an ANALOG instrument's three oscillators and FM, above its other settings.

use domtracker_core::model::{Instrument, Osc, OscWave, Project};
use domtracker_dsp::analog::{draw_together, shape};

use crate::framebuffer::{Framebuffer, Theme};
use crate::render::{Bar, PANE_H};
use crate::state::UiState;

/// WAVE, LEVEL, TUNE and FINE.
const ROWS_EACH: usize = 4;
/// The first of the two FM rows, below the oscillators.
const FM_ROW: usize = 3 * ROWS_EACH;
pub(crate) const OSC_ROWS: usize = FM_ROW + 2;
const FM_LABELS: [&str; 2] = ["FM 2>1", "FM 3>2"];

/// The label, value and bar of a row, or `None` where there is nothing to set.
fn row(o: &Osc, r: usize) -> Option<(&'static str, String, Bar)> {
    match r {
        0 => Some(("WAVE", o.wave.name().to_string(), Bar::None)),
        1 => Some(("LEVEL", format!("{:02X}", o.level), Bar::Level(o.level))),
        // Noise has no pitch
        _ if o.wave == OscWave::Noise => None,
        2 => Some(("TUNE", format!("{:+03}", o.tune), Bar::None)),
        _ => Some(("FINE", format!("{:+03}", o.fine), Bar::None)),
    }
}

/// The waves in use, such as `SAW+PULSE`, shortened if there are three.
pub(crate) fn osc_summary(oscs: &[Osc; 3]) -> String {
    let on: Vec<&str> = oscs.iter().filter(|o| o.level > 0).map(|o| o.wave.name()).collect();
    match on.len() {
        0 => "SUB ONLY".to_string(),
        3 => on.iter().map(|n| &n[..3]).collect::<Vec<_>>().join("+"),
        _ => on.join("+"),
    }
}

impl UiState {
    /// Changes the OSC row under the cursor by one choice, or a value by `step`.
    pub(crate) fn osc_adjust(inst: &mut Instrument, at: usize, sign: i32, coarse: bool) {
        let by = |big: i32| if coarse { sign * big } else { sign };
        if at >= FM_ROW {
            let v = &mut inst.fm[at - FM_ROW];
            *v = (*v as i32 + by(16)).clamp(0, 255) as u8;
            return;
        }
        let o = &mut inst.oscs[at / ROWS_EACH];
        let signed = |v: i8, d: i32, max: i8| (v as i32 + d).clamp(-max as i32, max as i32) as i8;
        match at % ROWS_EACH {
            0 => o.wave = o.wave.step(sign),
            1 => o.level = (o.level as i32 + by(16)).clamp(0, 255) as u8,
            _ if o.wave == OscWave::Noise => {}
            2 => o.tune = signed(o.tune, by(12), Osc::MAX_TUNE),
            _ => o.fine = signed(o.fine, by(10), Osc::MAX_FINE),
        }
    }

    pub(crate) fn osc_clear_label(at: usize) -> Option<&'static str> {
        if at >= FM_ROW {
            return Some("FM OFF");
        }
        [None, Some("SILENCE"), Some("RESET"), Some("RESET")][at % ROWS_EACH]
    }

    /// What the D-pad does while Edit is held.
    pub(crate) fn osc_edit_help(at: usize) -> &'static str {
        match at % ROWS_EACH {
            _ if at >= FM_ROW => "←→:+-1  ↑↓:+-16",
            0 => "{D}:CHANGE",
            1 => "←→:+-1  ↑↓:+-16",
            2 => "←→:SEMITONE  ↑↓:OCTAVE",
            _ => "←→:+-1  ↑↓:+-10",
        }
    }

    /// Silences an oscillator from its LEVEL row, puts it back in tune, or turns FM off.
    pub(crate) fn osc_clear(inst: &mut Instrument, at: usize) {
        if at >= FM_ROW {
            inst.fm[at - FM_ROW] = 0;
            return;
        }
        let o = &mut inst.oscs[at / ROWS_EACH];
        match at % ROWS_EACH {
            1 => o.level = 0,
            2 => o.tune = 0,
            3 => o.fine = 0,
            _ => {}
        }
    }

    pub(crate) const OSC_HELP: &'static str = "{E}+{D}:EDIT  {O}+{E}:CLEAR  {O}+↓:BACK";

    pub(crate) fn render_oscs(&self, fb: &mut Framebuffer, project: &Project, at: usize, t: &Theme) {
        let inst = &project.instruments[self.inst_id as usize];
        self.draw_inst_title(fb, inst, t);
        self.draw_split_pane(fb, 198, 25, 116, PANE_H, t);
        let width = inst.timbre as f32 / 255.0;
        for (i, o) in inst.oscs.iter().enumerate() {
            let top = 38 + i * (ROWS_EACH * 10 + 6);
            if i > 0 {
                fb.fill_rect(6, top - 4, 184, 1, t.border);
            }
            let title = ["OSC 1", "OSC 2", "OSC 3"][i];
            fb.draw_str_px(190 - title.len() * 6, top, title, t.cyan, None);
            for r in 0..ROWS_EACH {
                let (label, val, bar) = row(o, r).unwrap_or(("--", "--".to_string(), Bar::None));
                let is_cur = at == i * ROWS_EACH + r;
                self.draw_param_row(fb, top + r * 10, label, &val, t.fg, bar, is_cur, t);
            }

            let y = 31 + i * 40;
            fb.draw_str_px(205, y, title, if o.level > 0 { t.accent } else { t.dim }, None);
            draw_wave(fb, (205, y + 10, 102, 25), t, |x| {
                shape(o.wave, x * 2.0 % 1.0, width) * o.level as f32 / 255.0
            });
        }

        let top = 38 + 3 * (ROWS_EACH * 10 + 6);
        fb.fill_rect(6, top - 4, 184, 1, t.border);
        fb.draw_str_px(190 - 2 * 6, top, "FM", t.cyan, None);
        for (i, (label, v)) in FM_LABELS.into_iter().zip(inst.fm).enumerate() {
            let is_cur = at == FM_ROW + i;
            self.draw_param_row(fb, top + i * 10, label, &format!("{v:02X}"), t.fg, Bar::Level(v), is_cur, t);
        }

        let tip = match at % ROWS_EACH {
            _ if at == FM_ROW && inst.oscs[0].level == 0 => ["OSC 1 IS SILENT, SO RAISE", "ITS LEVEL TO HEAR THIS"],
            _ if at == FM_ROW => ["OSC 2 BENDS OSC 1, EVEN WITH", "ITS OWN LEVEL AT 00"],
            _ if at > FM_ROW => ["OSC 3 BENDS OSC 2. ADD", "FM 2>1 TO SMASH ALL THREE"],
            2 => ["TRY +00 +04 +07 FOR A CHORD", "FROM EACH NOTE"],
            3 => ["A FEW CENTS APART SOUNDS", "WIDER AND THICKER"],
            _ => ["", ""],
        };
        for (i, line) in tip.iter().enumerate() {
            fb.draw_str_px(8, 200 + i * 9, line, t.dim, None);
        }

        // All three at their own pitches, with the sub
        fb.draw_str_px(205, 151, "TOGETHER", t.cyan, None);
        let sub = inst.color as f32 / 255.0;
        let total = sub + inst.oscs.iter().map(|o| o.level as f32 / 255.0).sum::<f32>();
        let mut wave = [0.0; 98];
        draw_together(&inst.oscs, inst.fm.map(|v| v as f32 / 255.0), width, sub, &mut wave);
        draw_wave(fb, (205, 161, 102, 33), t, |x| {
            wave[(x * (wave.len() - 1) as f32).round() as usize] / total.max(1.0)
        });
        fb.draw_str_px(205, 198, &self.hint("{A}:AUDITION"), t.dim, None);
        fb.draw_str_px(205, 207, &self.hint("{O}+↓:MAIN"), t.dim, None);
    }
}

/// Plots `f`, which takes 0..1 across the box and gives -1..=1.
fn draw_wave(
    fb: &mut Framebuffer,
    (x, y, w, h): (usize, usize, usize, usize),
    t: &Theme,
    f: impl Fn(f32) -> f32,
) {
    fb.fill_rect(x, y, w, h, t.bg);
    fb.draw_rect_outline(x, y, w, h, t.border);
    let mid = (y + h / 2) as f32;
    let py = |i: usize| (mid - f(i as f32 / (w - 5) as f32) * (h as f32 / 2.0 - 3.0)).round() as i32;
    for i in 1..w - 5 {
        fb.draw_line((x + 1 + i) as i32, py(i - 1), (x + 2 + i) as i32, py(i), t.accent);
    }
}
