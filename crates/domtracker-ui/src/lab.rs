//! The LAB screen: a zoomable waveform with every place `OFS` can jump to, and the ones the open
//! phrase uses. The small waveforms on other screens are drawn here too, so they always agree.

use domtracker_core::fx::FxCmd;
use domtracker_core::model::{
    Instrument, InstrumentKind, Project, SampleBuffer, EMPTY_U8, NOTE_OFF, PHRASE_STEPS,
};

use crate::framebuffer::{Framebuffer, Theme, FB_W};
use crate::state::{Screen, UiState};

/// The closest zoom shows 1/32 of the sample.
const MAX_ZOOM: u8 = 5;

/// Most frames looked at for one pixel column, so long samples stay cheap to draw.
const FRAMES_PER_COL: usize = 128;

#[derive(Debug, Clone, Copy, Default)]
pub struct LabState {
    /// The `OFS` value under the cursor: a slice number, or 256ths of the sample without slices.
    pub ofs: u8,
    /// Each step doubles the magnification.
    pub zoom: u8,
}

/// An `OFS` in a phrase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Chop {
    pub row: usize,
    pub ofs: u8,
    /// On the row being edited.
    pub current: bool,
}

/// Smallest power of two whose multiples are at least `min_px` apart.
fn spacing(px_per_ofs: f64, min_px: f64) -> usize {
    let mut step = 1;
    while (step as f64) * px_per_ofs < min_px && step < 256 {
        step *= 2;
    }
    step
}

/// Draws the part of a sample between two fractions of its length.
fn draw_wave(
    fb: &mut Framebuffer,
    sample: &SampleBuffer,
    (from, to): (f64, f64),
    (x, y, w, h): (usize, usize, usize, usize),
    t: &Theme,
) {
    let frames = sample.frames();
    if frames == 0 || w == 0 || h < 4 {
        return;
    }
    let mid = y + h / 2;
    let half = (h / 2 - 1) as f32;
    fb.fill_rect(x, mid, w, 1, t.faint);
    let frame_at = |col: usize| {
        ((from + (to - from) * col as f64 / w as f64) * frames as f64) as usize
    };
    for col in 0..w {
        let f0 = frame_at(col).min(frames - 1);
        let f1 = frame_at(col + 1).clamp(f0 + 1, frames);
        let peak = (f0..f1)
            .step_by(((f1 - f0) / FRAMES_PER_COL).max(1))
            .map(|f| ((sample.data[f * 2] + sample.data[f * 2 + 1]) * 0.5).abs())
            .fold(0.0f32, f32::max);
        let amp = (peak.min(1.0) * half).round() as usize;
        fb.draw_line_v(x + col, mid - amp, mid + amp, t.accent);
    }
}

fn sample_of<'a>(project: &'a Project, inst: &Instrument) -> Option<&'a SampleBuffer> {
    if inst.kind != InstrumentKind::Sampler {
        return None;
    }
    project.samples.get(inst.sample_slot? as usize).filter(|s| s.frames() > 0)
}

impl UiState {
    /// Every `OFS` in a phrase that plays `inst_id`. `cursor_row` is included even before it has a
    /// note, so its marker can be lined up first.
    pub(crate) fn phrase_chops(
        &self,
        project: &Project,
        phrase_id: u8,
        inst_id: u8,
        cursor_row: Option<usize>,
    ) -> Vec<Chop> {
        let Some(phrase) = project.phrases.get(phrase_id as usize) else { return Vec::new() };
        (0..PHRASE_STEPS)
            .filter_map(|row| {
                let r = &phrase.rows[row];
                let current = cursor_row == Some(row);
                // As in the sequencer, the last OFS on a row is the one that counts
                let fx = r.fx.iter().rev().find(|fx| fx.cmd == FxCmd::Ofs)?;
                let plays = r.note != EMPTY_U8 && r.note != NOTE_OFF;
                let here = self.resolve_phrase_instrument(project, phrase_id, row) == Some(inst_id);
                ((plays || current) && here).then_some(Chop { row, ofs: fx.val, current })
            })
            .collect()
    }

    /// Arriving on the LAB puts the cursor on the open phrase row's offset, if it has one.
    pub(crate) fn lab_enter(&mut self, project: &Project) {
        let chops = self.phrase_chops(project, self.phrase_id, self.inst_id, Some(self.phrase_row));
        if let Some(c) = chops.iter().find(|c| c.current) {
            self.lab.ofs = c.ofs;
        }
        self.lab_move(0, 0, project);
    }

    /// Left and right move by one offset; up and down by 10 (hex), or 4 slices.
    pub(crate) fn lab_move(&mut self, dx: i32, dy: i32, project: &Project) {
        let inst = &project.instruments[self.inst_id as usize];
        let coarse = if inst.slices > 0 { 4 } else { 16 };
        let n = inst.offset_count() as i32;
        self.lab.ofs = (self.lab.ofs as i32 + dx - dy * coarse).rem_euclid(n) as u8;
    }

    /// Opt with left or right finds the next loaded sampler; with up or down it zooms.
    pub(crate) fn lab_quick_nav(&mut self, dx: i32, dy: i32, project: &Project) {
        self.lab.zoom = (self.lab.zoom as i32 - dy).clamp(0, MAX_ZOOM as i32) as u8;
        if dx == 0 {
            return;
        }
        let n = project.instruments.len() as i32;
        let next = (1..=n)
            .map(|i| (self.inst_id as i32 + dx * i).rem_euclid(n))
            .find(|&i| sample_of(project, &project.instruments[i as usize]).is_some());
        if let Some(i) = next {
            self.inst_id = i as u8;
            self.lab_move(0, 0, project);
        }
    }

    /// The part of the sample in view, as fractions of its length. It follows the cursor.
    pub(crate) fn lab_window(&self, inst: &Instrument) -> (f64, f64) {
        let width = 1.0 / f64::from(1u32 << self.lab.zoom.min(MAX_ZOOM));
        let from = (inst.offset_frac(self.lab.ofs) - width / 2.0).clamp(0.0, 1.0 - width);
        (from, from + width)
    }

    /// The small waveform on PHRASE, CHAIN and INST: quarter marks or slices, and the chops in use.
    pub(crate) fn draw_sample_wave(
        &self,
        fb: &mut Framebuffer,
        sample: &SampleBuffer,
        inst: &Instrument,
        chops: &[Chop],
        (x, y, w, h): (usize, usize, usize, usize),
        t: &Theme,
    ) {
        fb.fill_rect(x, y, w, h, t.bg);
        fb.draw_rect_outline(x, y, w, h, t.border);
        if sample.frames() == 0 || w < 4 || h < 6 {
            return;
        }
        let iw = w - 2;
        draw_wave(fb, sample, (0.0, 1.0), (x + 1, y + 1, iw, h - 2), t);
        let at = |ofs: usize| x + 1 + (inst.offset_frac(ofs as u8) * iw as f64) as usize;
        let count = inst.offset_count();
        if inst.slices > 0 {
            // Thinned out when there are too many to tell apart, but never moved
            for s in (0..count).step_by(spacing(iw as f64 / count as f64, 3.0)).skip(1) {
                fb.blend_line_v(at(s), y + 1, y + h - 2, t.red, 145);
            }
        } else {
            for ofs in (0x10..count).step_by(0x10) {
                let len = if ofs % 0x40 == 0 { 5 } else { 2 };
                fb.fill_rect(at(ofs), y + h - 1 - len, 1, len, t.dim);
            }
        }
        // The current row goes last, on top
        for pass in [false, true] {
            for c in chops.iter().filter(|c| c.current == pass) {
                let col = if c.current { t.fg } else { t.cyan };
                fb.draw_line_v(at(c.ofs as usize), y + 1, y + h - 2, col);
            }
        }
    }

    pub(crate) fn render_lab(&self, fb: &mut Framebuffer, project: &Project, t: &Theme) {
        const X: usize = 7;
        const W: usize = FB_W - 2 * X;
        const WAVE_Y: usize = 74;
        const WAVE_H: usize = 108;

        let inst = &project.instruments[self.inst_id as usize];
        let is_sampler = inst.kind == InstrumentKind::Sampler;
        let name = if is_sampler { &inst.sample_name } else { &inst.name };
        let title = format!("I{:02X}  {name}", self.inst_id);
        fb.draw_str_px(X, 26, &title.chars().take(34).collect::<String>(), t.cyan, None);
        fb.fill_rect(X, 36, W, 1, t.border);

        let Some(sample) = sample_of(project, inst) else {
            let (what, how) = if is_sampler {
                ("NO WAV LOADED", "LOAD ONE FROM THE SAMPLE ROW ON INST")
            } else {
                ("NOT A SAMPLER INSTRUMENT", "{O}+←→ FINDS THE NEXT ONE WITH A SAMPLE")
            };
            fb.draw_str_px(X, 60, what, t.fg, None);
            fb.draw_str_px(X, 74, &self.hint(how), t.dim, None);
            return;
        };

        let frames = sample.frames();
        let rate = sample.sample_rate.max(1) as f64;
        let len = format!("{:.2}S  {}X", frames as f64 / rate, 1u32 << self.lab.zoom);
        fb.draw_str_px(X + W - len.len() * 6, 26, &len, t.dim, None);

        // Overview, with the part in view boxed
        let (from, to) = self.lab_window(inst);
        draw_wave(fb, sample, (0.0, 1.0), (X, 40, W, 14), t);
        let (bx0, bx1) = ((from * W as f64) as usize, (to * W as f64) as usize);
        fb.blend_rect(X, 40, bx0, 14, t.bg, 170);
        fb.blend_rect(X + bx1, 40, W - bx1, 14, t.bg, 170);
        fb.draw_rect_outline(X + bx0, 39, bx1 - bx0, 16, t.border_hi);

        // The wave itself
        fb.fill_rect(X, WAVE_Y, W, WAVE_H, t.bg);
        fb.draw_rect_outline(X, WAVE_Y, W, WAVE_H, t.border);
        let (ix, iw) = (X + 1, W - 2);
        draw_wave(fb, sample, (from, to), (ix, WAVE_Y + 1, iw, WAVE_H - 2), t);
        let at = |ofs: usize| {
            let pos = (inst.offset_frac(ofs as u8) - from) / (to - from);
            (0.0..1.0).contains(&pos).then(|| ix + (pos * iw as f64) as usize)
        };

        // Ruler: a tick for every offset that fits, and labels as often as they fit
        let count = inst.offset_count();
        let px = iw as f64 / (to - from) / count as f64;
        let (tick, label) = (spacing(px, 3.0), spacing(px, 16.0));
        let label_x = |cx: usize| cx.saturating_sub(5).clamp(X, X + W - 11);
        let cursor_x = at(self.lab.ofs as usize);
        for ofs in (0..count).step_by(tick) {
            let Some(cx) = at(ofs) else { continue };
            let labelled = ofs % label == 0;
            let len = if labelled { 4 } else { 2 };
            fb.fill_rect(cx, WAVE_Y - len, 1, len, if labelled { t.fg } else { t.dim });
            // Labels make way for the cursor's own
            if labelled && cursor_x.is_none_or(|c| label_x(c).abs_diff(label_x(cx)) >= 13) {
                fb.draw_str_px(label_x(cx), WAVE_Y - 13, &format!("{ofs:02X}"), t.dim, None);
            }
            if inst.slices > 0 {
                fb.blend_line_v(cx, WAVE_Y + 1, WAVE_Y + WAVE_H - 2, t.red, 110);
            } else if labelled {
                fb.blend_line_v(cx, WAVE_Y + 1, WAVE_Y + WAVE_H - 2, t.border_hi, 110);
            }
        }

        // The open phrase's chops, each with the step it is on underneath
        let chops = self.phrase_chops(project, self.phrase_id, self.inst_id, None);
        let same = |a: u8, b: u8| a as usize % count == b as usize % count;
        for c in &chops {
            let Some(cx) = at(c.ofs as usize) else { continue };
            fb.draw_line_v(cx, WAVE_Y + 1, WAVE_Y + WAVE_H - 2, t.cyan);
            fb.fill_rect(cx.saturating_sub(1).max(X), WAVE_Y + WAVE_H, 3, 3, t.cyan);
        }

        // Cursor
        if let Some(cx) = cursor_x {
            fb.draw_line_v(cx, WAVE_Y - 4, WAVE_Y + WAVE_H - 2, t.fg);
            let ofs = format!("{:02X}", self.lab.ofs);
            fb.draw_str_px(label_x(cx), WAVE_Y - 13, &ofs, t.on_accent, Some(t.accent));
        }

        // What the cursor is on
        let frame = inst.offset_frac(self.lab.ofs) * frames as f64;
        let y = 193;
        fb.draw_str_px(X, y, &format!("OFS {:02X}", self.lab.ofs), t.accent, None);
        fb.draw_str_px(X + 54, y, &format!("START {:06X}", frame as usize), t.fg, None);
        fb.draw_str_px(X + 144, y, &format!("{:.3}S", frame / rate), t.fg, None);
        let unit = if inst.slices > 0 {
            format!("{} SLICES", inst.slices)
        } else {
            "SLICES OFF".to_string()
        };
        fb.draw_str_px(X + W - unit.len() * 6, y, &unit, t.dim, None);

        let steps: Vec<String> = chops
            .iter()
            .filter(|c| same(c.ofs, self.lab.ofs))
            .map(|c| format!("{:X}", c.row))
            .collect();
        let used = match (chops.is_empty(), steps.is_empty()) {
            (true, _) => format!("PHRASE {:02X} HAS NO OFS FOR THIS SAMPLE", self.phrase_id),
            (_, true) => format!("PHRASE {:02X} IS NOT USING THIS OFFSET", self.phrase_id),
            _ => format!("PHRASE {:02X} STEP {}", self.phrase_id, steps.join(" ")),
        };
        fb.draw_str_px(X, y + 14, &used, if steps.is_empty() { t.dim } else { t.cyan }, None);
    }

    pub(crate) fn lab_open(&self) -> bool {
        self.screen == Screen::Lab
    }
}

#[cfg(test)]
mod tests {
    use domtracker_core::fx::FxSlot;
    use domtracker_core::io::create_demo_project;

    use super::*;
    use crate::state::{Button, UiAction};

    fn lab() -> (Project, UiState) {
        let mut p = create_demo_project(44100);
        p.instruments[3].slices = 0;
        (p, UiState { screen: Screen::Lab, inst_id: 3, phrase_id: 5, ..Default::default() })
    }

    fn tap(ui: &mut UiState, p: &mut Project, btns: &[Button]) -> UiAction {
        let mut action = UiAction::None;
        for &b in btns {
            action = ui.set_button(b, true, p);
        }
        for &b in btns {
            ui.set_button(b, false, p);
        }
        action
    }

    #[test]
    fn cursor_moves_zooms_and_plays_without_editing() {
        let (mut p, mut ui) = lab();
        let before = p.instruments.clone();
        tap(&mut ui, &mut p, &[Button::Up]);
        tap(&mut ui, &mut p, &[Button::Right]);
        assert_eq!(ui.lab.ofs, 0x11);
        for _ in 0..9 {
            tap(&mut ui, &mut p, &[Button::Opt, Button::Up]);
        }
        assert_eq!(ui.lab.zoom, MAX_ZOOM);
        let heard = tap(&mut ui, &mut p, &[Button::Alt]);
        assert!(matches!(heard, UiAction::Audition { instrument: 3, offset: Some(0x11), .. }));
        for btns in [&[Button::Edit][..], &[Button::Edit, Button::Up], &[Button::Edit, Button::Opt]] {
            tap(&mut ui, &mut p, btns);
        }
        assert!(p.instruments == before && !ui.dirty);
    }

    #[test]
    fn slices_limit_the_cursor() {
        let (mut p, mut ui) = lab();
        p.instruments[3].slices = 24;
        ui.lab.ofs = 23;
        tap(&mut ui, &mut p, &[Button::Right]);
        assert_eq!(ui.lab.ofs, 0);
        tap(&mut ui, &mut p, &[Button::Down]);
        assert_eq!(ui.lab.ofs, 20);
    }

    #[test]
    fn view_always_contains_the_cursor_and_stays_inside_the_sample() {
        let (p, mut ui) = lab();
        for zoom in 0..=MAX_ZOOM {
            for ofs in 0..=255 {
                ui.lab = LabState { ofs, zoom };
                let inst = &p.instruments[3];
                let (from, to) = ui.lab_window(inst);
                assert!(from >= 0.0 && to <= 1.0);
                assert!((from..to).contains(&inst.offset_frac(ofs)));
            }
        }
    }

    #[test]
    fn chops_are_the_offsets_that_will_be_heard() {
        let (mut p, ui) = lab();
        for r in &mut p.phrases[9].rows {
            *r = Default::default();
        }
        let ofs = |v| FxSlot::new(FxCmd::Ofs, v);
        let rows = &mut p.phrases[9].rows;
        (rows[0].note, rows[0].instrument, rows[0].fx[0]) = (60, 3, ofs(0x40));
        rows[2].fx[0] = ofs(0x50); // no note, so nothing plays
        (rows[4].note, rows[4].fx[0], rows[4].fx[2]) = (60, ofs(0x60), ofs(0x70)); // last one wins
        (rows[6].note, rows[6].instrument, rows[6].fx[0]) = (60, 0, ofs(0x80)); // another instrument
        let found = |cur| -> Vec<_> {
            ui.phrase_chops(&p, 9, 3, cur).iter().map(|c| (c.row, c.ofs)).collect()
        };
        assert_eq!(found(None), [(0, 0x40), (4, 0x70)]);
        assert_eq!(found(Some(2)), [(0, 0x40), (2, 0x50), (4, 0x70)]);
    }

    #[test]
    fn opens_from_inst_on_the_phrase_rows_offset() {
        let (mut p, mut ui) = lab();
        let r = &mut p.phrases[5].rows[8];
        (r.note, r.instrument, r.fx[0]) = (60, 3, FxSlot::new(FxCmd::Ofs, 0x9C));
        (ui.screen, ui.phrase_row) = (Screen::Instrument, 8);
        tap(&mut ui, &mut p, &[Button::Shift, Button::Up]);
        assert_eq!((ui.screen, ui.lab.ofs), (Screen::Lab, 0x9C));
    }

    #[test]
    fn draws_at_every_zoom_and_without_a_sample() {
        let (mut p, mut ui) = lab();
        let mut fb = Framebuffer::new();
        let t = ui.custom_theme;
        for slices in [0, 1, 24, 64] {
            p.instruments[3].slices = slices;
            for zoom in 0..=MAX_ZOOM {
                for ofs in [0, 0x7F, 0xFF] {
                    ui.lab = LabState { ofs: (ofs % p.instruments[3].offset_count()) as u8, zoom };
                    ui.render_lab(&mut fb, &p, &t);
                }
            }
        }
        for id in [0, 100] {
            ui.inst_id = id;
            ui.render_lab(&mut fb, &p, &t);
        }
    }
}
