//! The LOOP page of the INST screen: which part of a sampler's sample repeats, above its other settings.

use domtracker_core::model::{Instrument, InstrumentKind, Project, SampleBuffer, SamplePlayMode};

use crate::framebuffer::{Framebuffer, Theme};
use crate::render::{Bar, PANE_H};
use crate::state::UiState;

/// PLAYMODE, START and END.
pub(crate) const LOOP_ROWS: usize = 3;

/// Hex digits in a loop point, as for slices on the LAB.
pub(crate) const DIGITS: usize = 6;

fn sample_of<'a>(project: &'a Project, inst: &Instrument) -> Option<&'a SampleBuffer> {
    let slot = inst.sample_slot.filter(|_| inst.kind == InstrumentKind::Sampler)?;
    project.samples.get(slot as usize).filter(|s| s.frames() >= Instrument::MIN_LOOP)
}

pub(crate) fn loops(inst: &Instrument) -> bool {
    matches!(inst.play_mode, SamplePlayMode::FwdLoop | SamplePlayMode::PingPong)
}

impl UiState {
    /// Changes the play mode, or the digit of the loop point under the cursor, carrying into the
    /// others.
    pub(crate) fn loop_adjust(&mut self, project: &mut Project, at: usize, sign: i32) {
        let id = self.inst_id as usize;
        if at == 0 {
            let inst = &mut project.instruments[id];
            inst.play_mode = inst.play_mode.step(sign);
            return;
        }
        let Some(frames) = sample_of(project, &project.instruments[id]).map(|s| s.frames()) else {
            self.set_status("LOAD A SAMPLE FIRST");
            return;
        };
        let inst = &mut project.instruments[id];
        let (start, end) = inst.loop_range(frames);
        let by = sign as i64 * 16i64.pow((DIGITS - 1 - self.loop_digit) as u32);
        let min = Instrument::MIN_LOOP as i64;
        let (to, low, high) = if at == 1 {
            (start as i64 + by, 0, end as i64 - min)
        } else {
            (end as i64 + by, start as i64 + min, frames as i64)
        };
        if to < low || to > high {
            self.set_status(match (at, to < low) {
                (1, true) => "THAT IS BEFORE THE START OF THE SAMPLE",
                (1, false) => "THE LOOP HAS TO START BEFORE ITS END",
                (_, true) => "THE LOOP HAS TO END AFTER ITS START",
                _ => "THAT IS PAST THE END OF THE SAMPLE",
            });
            return;
        }
        let (start, end) = if at == 1 { (to as usize, end) } else { (start, to as usize) };
        inst.loop_start = start as u32;
        inst.loop_end = if end == frames { 0 } else { end as u32 };
    }

    /// Puts a loop point back at its end of the sample.
    pub(crate) fn loop_clear(inst: &mut Instrument, at: usize) {
        match at {
            1 => inst.loop_start = 0,
            2 => inst.loop_end = 0,
            _ => {}
        }
    }

    pub(crate) fn loop_help(at: usize) -> &'static str {
        if at == 0 { "{E}+{D}:EDIT  {O}+↓:BACK" } else { "←→:DIGIT  {E}+↑↓:CHANGE  {O}+{E}:RESET" }
    }

    pub(crate) fn render_loop(&self, fb: &mut Framebuffer, project: &Project, at: usize, t: &Theme) {
        let inst = &project.instruments[self.inst_id as usize];
        let sample = sample_of(project, inst);
        self.draw_inst_title(fb, inst, t);
        fb.draw_str_px(190 - 4 * 6, 38, "LOOP", t.cyan, None);
        self.draw_param_row(fb, 38, "PLAYMODE", inst.play_mode.name(), t.fg, Bar::None, at == 0, t);

        let range = sample.map(|s| inst.loop_range(s.frames()));
        for (row, label, point) in
            [(1, "START", range.map(|r| r.0)), (2, "END", range.map(|r| r.1))]
        {
            let y = 38 + row * 10;
            let is_cur = at == row;
            self.draw_param_row(fb, y, label, "", t.fg, Bar::None, is_cur, t);
            let Some(point) = point else {
                fb.draw_str_px(68, y, "--", t.dim, None);
                continue;
            };
            for (d, ch) in format!("{point:06X}").chars().enumerate() {
                let cur = is_cur && d == self.loop_digit;
                let (fg, bg) = if cur { (t.on_accent, Some(t.accent)) } else { (t.fg, None) };
                fb.draw_str_px(68 + d * 6, y, ch.encode_utf8(&mut [0; 4]), fg, bg);
            }
        }

        let tip = if sample.is_none() {
            ["LOAD A SAMPLE ON THE SAMPLE", "ROW FIRST"]
        } else if !loops(inst) {
            ["THIS PLAYS ONCE. FOR A LOOP,", "CHANGE PLAYMODE"]
        } else {
            ["PLAYS UP TO END, THEN REPEATS", "FROM START TO END"]
        };
        for (i, line) in tip.iter().enumerate() {
            fb.draw_str_px(8, 80 + i * 9, line, t.dim, None);
        }

        self.draw_split_pane(fb, 198, 25, 116, PANE_H, t);
        fb.draw_str_px(205, 31, "SAMPLE WAVE", t.green, None);
        fb.fill_rect(205, 41, 102, 1, t.border);
        if let (Some(buf), Some((start, end))) = (sample, range) {
            self.draw_sample_wave(fb, buf, inst, &[], (205, 47, 102, 58), t);
            let rate = buf.sample_rate.max(1) as f32;
            let len = end - start;
            fb.draw_str_px(205, 111, &format!("LEN {:.2}S", buf.frames() as f32 / rate), t.dim, None);
            let col = if loops(inst) { t.green } else { t.dim };
            fb.draw_str_px(205, 122, &format!("LOOP {:.3}S", len as f32 / rate), col, None);
            fb.draw_str_px(205, 133, &format!("{len} FRAMES"), t.dim, None);
        }
        fb.draw_str_px(205, 198, &self.hint("{A}:AUDITION"), t.dim, None);
        fb.draw_str_px(205, 207, &self.hint("{O}+↓:MAIN"), t.dim, None);
    }
}
