//! Direction B Renderer — Split Lookahead + Switchable Hardware Themes.

use braids_sys::SHAPE_NAMES;
use domtracker_core::fx::{FxCategory, FxCmd, FxSlot};
use domtracker_core::model::{
    format_note, Instrument, InstrumentKind, Project, SampleBuffer, CHAIN_STEPS, EMPTY_U8,
    PHRASE_STEPS, SONG_ROWS, TABLE_STEPS, TRACK_COUNT,
};
use domtracker_core::sequencer::{PlayMode, TrackPlayhead};
use domtracker_dsp::engine::SCOPE_LEN;
use domtracker_dsp::chip::{chip_params, CHIP_SHAPES};
use domtracker_dsp::wavsynth::WAVSYNTH_SHAPES;

use crate::edit::{ConfirmKind, CONFIRM_HOLD_MS};
use crate::framebuffer::{Color, Framebuffer, Theme, FB_H, FB_W};
use crate::state::{BrowserMode, ProjectSubView, RenderMode, Screen, UiState};

/// Height of the side panes, which start at y = 25 and end just above the hint line.
pub(crate) const PANE_H: usize = 199;

/// Spacing of the 16 rows on the grid screens.
const ROW_H: usize = 11;

fn format_hms(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    format!("{:02}:{:02}:{:02}", h, m, s)
}

/// Greedy word wrap for the narrow side panels.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match lines.last_mut() {
            Some(l) if l.len() + 1 + word.len() <= width => {
                l.push(' ');
                l.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

/// Row shading: every 4th row, then the playing row, then the cursor row on top.
fn draw_row_bg(
    fb: &mut Framebuffer,
    (x, y, w): (usize, usize, usize),
    row: usize,
    is_cursor: bool,
    is_playing: bool,
    t: &Theme,
) {
    let y = y.saturating_sub(1);
    if row % 4 == 0 {
        fb.blend_rect(x, y, w, 10, t.border, 95);
    }
    if is_playing {
        fb.blend_rect(x, y, w, 10, t.green, 60);
    }
    if is_cursor {
        fb.blend_rect(x, y, w, 10, t.accent, 38);
    }
}

impl UiState {
    pub fn render(
        &self,
        fb: &mut Framebuffer,
        project: &Project,
        play_mode: PlayMode,
        playheads: &[TrackPlayhead; TRACK_COUNT],
        peaks: &[f32; TRACK_COUNT],
        scope: &[f32; SCOPE_LEN],
    ) {
        fb.font = self.font;
        self.render_screen(fb, project, play_mode, playheads, peaks, scope);
        self.render_confirm(fb, &self.custom_theme);
    }

    /// Text and background colours for one grid cell.
    fn cell_colors(
        &self,
        row: usize,
        col: usize,
        is_cur: bool,
        base: Color,
        t: &Theme,
    ) -> (Color, Option<Color>) {
        if is_cur {
            (t.on_accent, Some(t.accent))
        } else if self.is_selected(row, col) {
            (t.bg, Some(t.cyan))
        } else {
            (base, None)
        }
    }

    fn render_confirm(&self, fb: &mut Framebuffer, t: &Theme) {
        let Some(c) = &self.confirm else { return };
        fb.blend_rect(0, 0, FB_W, FB_H, t.bg, 170);
        self.draw_split_pane(fb, 40, 74, 240, 92, t);
        fb.draw_rect_outline(40, 74, 240, 92, t.accent);
        fb.draw_str_px(52, 84, c.title, t.accent, None);
        fb.fill_rect(52, 95, 216, 1, t.border);
        match &c.kind {
            ConfirmKind::Recover => {
                fb.draw_str_px(52, 103, "THE LAST SESSION ENDED WITHOUT", t.fg, None);
                fb.draw_str_px(52, 114, "SAVING. ITS EDITS WERE KEPT.", t.fg, None);
                fb.draw_str_px(52, 134, &self.hint("{E}:RECOVER"), t.green, None);
                fb.draw_str_px(52, 148, &self.hint("{O}:SKIP (KEEPS A BACKUP)"), t.dim, None);
            }
            ConfirmKind::Overwrite { file, .. } => {
                let file: String = file.chars().take(36).collect();
                fb.draw_str_px(52, 103, &file, t.fg, None);
                fb.draw_str_px(52, 118, &self.hint("HOLD {E}:REPLACE"), t.red, None);
                let frac = c.held_ms as f32 / CONFIRM_HOLD_MS as f32;
                fb.draw_blocks(166, 119, 17, frac, 5, 5, t.red, t.border);
                fb.draw_str_px(52, 134, "TO KEEP BOTH, CANCEL AND RENAME", t.dim, None);
                fb.draw_str_px(52, 148, &self.hint("{O}:CANCEL"), t.dim, None);
            }
            ConfirmKind::Discard(_) => {
                fb.draw_str_px(52, 103, "THIS SONG HAS UNSAVED CHANGES.", t.fg, None);
                fb.draw_str_px(52, 118, &self.hint("HOLD {E}:DISCARD"), t.red, None);
                let frac = c.held_ms as f32 / CONFIRM_HOLD_MS as f32;
                fb.draw_blocks(166, 119, 17, frac, 5, 5, t.red, t.border);
                fb.draw_str_px(52, 134, &self.hint("{A}:SAVE FIRST"), t.green, None);
                fb.draw_str_px(52, 148, &self.hint("{O}:CANCEL"), t.dim, None);
            }
        }
    }

    fn render_screen(
        &self,
        fb: &mut Framebuffer,
        project: &Project,
        play_mode: PlayMode,
        playheads: &[TrackPlayhead; TRACK_COUNT],
        peaks: &[f32; TRACK_COUNT],
        scope: &[f32; SCOPE_LEN],
    ) {
        let t = self.custom_theme;

        // Full-screen modals take priority while keeping the active theme!
        if self.sample_browser.open {
            self.render_sample_browser(fb, &t);
            return;
        }
        if self.fx_picker.open {
            self.render_fx_picker(fb, project, &t);
            return;
        }

        fb.clear(t.bg);

        // 1. Full-width Header Bar (y = 0..20) with Background Waveform
        let any_bent = playheads.iter().any(|h| h.bend.is_some() || h.fx.is_some());
        self.render_header(fb, project, play_mode, any_bent, scope, &t);

        // 2. Main Split Workspace (y = 21..224)
        match self.screen {
            Screen::Song => self.render_song(fb, project, playheads, peaks, &t),
            Screen::Chain => self.render_chain(fb, project, playheads, &t),
            Screen::Phrase => self.render_phrase(fb, project, playheads, &t),
            Screen::Instrument => self.render_instrument(fb, project, &t),
            Screen::Table => self.render_table(fb, project, playheads, &t),
            Screen::Groove => self.render_groove(fb, project, &t),
            Screen::Mixer => self.render_mixer(fb, project, peaks, &t),
            Screen::Project => self.render_project(fb, project, &t),
            Screen::Perform => self.render_perform(fb, project, playheads, &t),
        }

        // 3. Crisp Single-Line Context / Status Strip (y = 227..239)
        fb.fill_rect(0, 227, FB_W, 1, t.border);
        fb.fill_rect(0, 228, FB_W, 12, t.bg);
        if self.status_ttl > 0 {
            fb.draw_str_px(7, 230, &self.hint(&self.status_msg), t.accent, None);
        } else if let Some(p) = self.render_cfg.progress {
            fb.draw_str_px(7, 230, &format!("RENDERING {:3.0}%", p * 100.0), t.green, None);
            fb.draw_blocks(100, 231, 35, p, 5, 5, t.green, t.border);
        } else {
            let help = self.hint(&self.context_help(project));
            fb.draw_str_px(7, 230, &help, t.dim, None);
        }

        // 4. Screen map while Select (or Shift on a keyboard) is held
        if self.map_visible() {
            self.render_map(fb, any_bent, &t);
        }
    }

    fn render_header(
        &self,
        fb: &mut Framebuffer,
        project: &Project,
        play_mode: PlayMode,
        any_bent: bool,
        scope: &[f32; SCOPE_LEN],
        t: &Theme,
    ) {
        fb.fill_rect(0, 0, FB_W, 20, t.panel);
        fb.fill_rect(0, 20, FB_W, 1, t.border);

        // Left: Solid accent screen badge + optional hex ID + project filename
        let badge = match self.screen {
            Screen::Song if self.live => "LIVE",
            Screen::Song => "SONG",
            Screen::Chain => "CHN",
            Screen::Phrase => "PHR",
            Screen::Instrument => "INST",
            Screen::Table => "TBL",
            Screen::Groove => "GRV",
            Screen::Mixer => "MIX",
            Screen::Project => "PROJ",
            Screen::Perform => "PERFORM",
        };
        let mut x_cur = 7usize;
        fb.draw_str_px(x_cur, 6, badge, t.on_accent, Some(t.accent));
        x_cur += badge.len() * 6 + 6;

        let sub_id: Option<String> = match self.screen {
            Screen::Chain => Some(format!("{:02X}", self.chain_id)),
            Screen::Phrase => Some(format!("{:02X}", self.phrase_id)),
            Screen::Instrument => Some(format!("{:02X}", self.inst_id)),
            Screen::Table => Some(format!("{:02X}", self.table_id)),
            Screen::Groove => Some(format!("{:02X}", self.groove_id)),
            _ => None,
        };
        if let Some(id) = sub_id {
            fb.draw_str_px(x_cur, 6, &id, t.accent, None);
            x_cur += id.len() * 6 + 6;
        }

        // Which song track the open chain / phrase was reached from
        if matches!(self.screen, Screen::Chain | Screen::Phrase) {
            fb.draw_str_px(x_cur, 6, &format!("T{}", self.song_track + 1), t.cyan, None);
            x_cur += 18;
        }

        fb.fill_rect(x_cur, 6, 1, 8, t.border_hi);
        x_cur += 6;
        let name: String = project.name.chars().take(12).collect();
        fb.draw_str_px(x_cur, 6, &name, t.fg, None);
        x_cur += name.chars().count() * 6;
        if self.dirty {
            fb.draw_str_px(x_cur, 6, "*", t.accent, None);
        }
        x_cur += 12;

        // Oscilloscope fills the gap between the song name and the transport, never the text
        const SCOPE_END: usize = 220;
        let span = SCOPE_END.saturating_sub(x_cur);
        let mut prev_y: usize = 10;
        for i in 0..span {
            let x = x_cur + i;
            let pos = (i * (SCOPE_LEN - 1)) as f32 / span.max(2).saturating_sub(1) as f32;
            let i0 = (pos as usize).min(SCOPE_LEN - 1);
            let i1 = (i0 + 1).min(SCOPE_LEN - 1);
            let frac = pos - i0 as f32;
            let v = ((scope[i0] * (1.0 - frac) + scope[i1] * frac) * 1.45).clamp(-1.0, 1.0);
            let y = (10.0 - v * 8.5).clamp(1.0, 18.0).round() as usize;
            fb.blend_line_v(x, 10, y, t.wave_fill, 110);
            fb.blend_line_v(x, if i == 0 { y } else { prev_y }, y, t.wave_trace, 220);
            prev_y = y;
        }

        // Right: symmetric 7px margin transport + BPM cluster
        let (play_tag, play_col, is_playing) = match play_mode {
            PlayMode::Stopped => ("STOP", t.dim, false),
            // Latched moves carry on under other screens, so keep a reminder in view
            _ if any_bent => ("BENT", t.accent, true),
            PlayMode::Song => ("PLAY", t.green, true),
            PlayMode::Live => ("LIVE", t.pink, true),
            PlayMode::Chain { .. } => ("CHN", t.green, true),
            PlayMode::Phrase { .. } => ("PHR", t.green, true),
        };
        if is_playing {
            fb.fill_rect(228, 7, 1, 5, play_col);
            fb.fill_rect(229, 8, 1, 3, play_col);
            fb.fill_rect(230, 9, 1, 1, play_col);
        } else {
            fb.fill_rect(228, 8, 3, 3, t.faint);
        }
        fb.draw_str_px(235, 6, play_tag, play_col, None);

        fb.fill_rect(266, 6, 1, 8, t.border_hi);

        let bpm_num = format!("{:3.0}", project.bpm);
        fb.draw_str_px(274, 6, &bpm_num, t.fg, None);
        fb.draw_str_px(295, 6, "BPM", t.dim, None);
    }

    /// One-line help for the cursor position. At most 52 characters fit.
    pub(crate) fn context_help(&self, project: &Project) -> String {
        if self.selection.is_some() {
            return "{D}:SIZE  {O}:COPY  {E}:CUT  {S}+{O}:ALL/CANCEL".to_string();
        }
        match self.screen {
            Screen::Phrase => {
                let row = project.phrases[self.phrase_id as usize].rows[self.phrase_row];
                if self.phrase_col >= 3 {
                    let fi = (self.phrase_col - 3) / 2;
                    if row.fx[fi].cmd == FxCmd::None && matches!(self.phrase_col, 3 | 5 | 7) {
                        return "HOLD {E}:OPEN FX PICKER".to_string();
                    }
                    return row.fx[fi].cmd.help().to_string();
                }
                if self.phrase_col == 0 {
                    return "{E}+{D}:NOTE  {O}+{E}:CLEAR/OFF  {S}+{O}:BLOCK".to_string();
                }
                "{E}+{D}:EDIT  {O}+{E}:CLEAR  {S}+{O}:BLOCK".to_string()
            }
            Screen::Instrument => {
                let inst = &project.instruments[self.inst_id as usize];
                if self.inst_row == Self::inst_table_row(inst.kind) {
                    return "TABLE RUN BY EACH NOTE  {E}+{D}:SET  {S}+→:OPEN".to_string();
                }
                if inst.kind == InstrumentKind::Sampler && self.inst_row == 1 {
                    return "{E}:BROWSE .WAV SAMPLES  {A}:AUDITION".to_string();
                }
                "←→:INST  {O}+←→:+-16  {E}+{D}:EDIT".to_string()
            }
            Screen::Perform if self.perform.held != 0 => {
                "↑↓:MOVE  ←→:AMOUNT  {O}:LATCH".to_string()
            }
            Screen::Perform => "↑↓:MOVE  ←→:AMOUNT  HOLD {E}:PLAY IT".to_string(),
            Screen::Mixer => "{E}+{D}:LEVEL  {O}:MUTE  {S}+{O}:SOLO".to_string(),
            Screen::Table => "{O}+{D}:TABLE  {E}+{D}:EDIT  {S}+{O}:BLOCK".to_string(),
            Screen::Groove => "←→:GROOVE  {E}+{D}:TICKS".to_string(),
            Screen::Chain => "{O}+{D}:TRACK/ROW  {E}+{D}:EDIT  {S}+{O}:BLOCK".to_string(),
            Screen::Song if self.live => "{P}:LAUNCH  {S}+{P}:ROW  {A}+{P}:STOP ALL".to_string(),
            Screen::Song => "{E}+{D}:EDIT  {S}+{O}:BLOCK  {S}+←:LIVE MODE".to_string(),
            Screen::Project => match self.project_sub {
                ProjectSubView::Main => "{E}+{D}:EDIT  {E}:OPEN/RUN  HOLD {M}:MAP",
                ProjectSubView::NameEdit => "↑↓:CHAR  ←→:POS  {A}:DEL  {E}:OK  {O}:BACK",
                ProjectSubView::ThemeView => "↑↓:COLOR  ←→:R/G/B  {E}+{D}:TUNE  {O}:BACK",
                ProjectSubView::RenderView => "{E}+←→:CHANGE  {E} ON START:EXPORT  {O}:BACK",
                ProjectSubView::TimeStats => "LIVE BATTERY & PROJECT PLAYTIME  {O}:BACK",
            }
            .to_string(),
        }
    }

    // --- Shared Lookahead Helpers ---

    pub(crate) fn draw_split_pane(&self, fb: &mut Framebuffer, x: usize, y: usize, w: usize, h: usize, t: &Theme) {
        fb.fill_rect(x, y, w, h, t.panel);
        fb.draw_rect_outline(x, y, w, h, t.border);
    }

    fn draw_sample_wave(
        &self,
        fb: &mut Framebuffer,
        sample: &SampleBuffer,
        slices: u8,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        t: &Theme,
    ) {
        fb.fill_rect(x, y, w, h, t.bg);
        fb.draw_rect_outline(x, y, w, h, t.border);
        let frames = sample.frames();
        if frames == 0 || w < 4 || h < 6 {
            return;
        }
        let inner_w = w - 2;
        let mid_y = y + h / 2;
        let half_h = (h / 2).saturating_sub(2) as f32;

        // Center hairline
        fb.fill_rect(x + 1, mid_y, inner_w, 1, t.faint);

        // Min/max envelope per pixel column
        for col in 0..inner_w {
            let f0 = (col * frames) / inner_w;
            let f1 = (((col + 1) * frames) / inner_w).max(f0 + 1).min(frames);
            let step = ((f1 - f0) / 32).max(1);
            let mut peak = 0.0f32;
            let mut f = f0;
            while f < f1 {
                let s = (sample.data[f * 2] + sample.data[f * 2 + 1]) * 0.5;
                peak = peak.max(s.abs());
                f += step;
            }
            let amp = (peak.clamp(0.0, 1.0) * half_h).round() as usize;
            fb.draw_line_v(x + 1 + col, mid_y.saturating_sub(amp), mid_y + amp, t.accent);
        }

        // Crisp slice division ticks
        if slices > 1 {
            let max_ticks = (slices as usize).min(16);
            for s in 1..max_ticks {
                let sx = x + 1 + (s * inner_w) / max_ticks;
                fb.blend_line_v(sx, y + 1, y + h - 2, t.red, 145);
            }
        }
    }

    fn draw_env_curve(
        &self,
        fb: &mut Framebuffer,
        inst: &Instrument,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        t: &Theme,
    ) {
        fb.fill_rect(x, y, w, h, t.bg);
        fb.draw_rect_outline(x, y, w, h, t.border);
        let x0 = (x + 3) as i32;
        let x_end = (x + w - 4) as i32;
        let y_bot = (y + h - 4) as i32;
        let y_top = (y + 4) as i32;
        let span = (x_end - x0).max(6) as f32;

        let a_w = ((inst.env_attack as f32 / 255.0) * span * 0.35).round() as i32;
        let h_w = ((inst.env_hold as f32 / 255.0) * span * 0.30).round() as i32;
        let x_a = (x0 + a_w.max(2)).min(x_end - 2);
        let x_h = (x_a + h_w).min(x_end - 1);

        fb.draw_line(x0, y_bot, x_a, y_top, t.accent);
        fb.draw_line(x_a, y_top, x_h, y_top, t.accent);
        if inst.env_decay == 0xFF {
            fb.draw_line(x_h, y_top, x_end, y_top, t.cyan);
        } else {
            let d_w = (((inst.env_decay as f32 / 255.0) * span * 0.65).max(4.0)) as i32;
            let x_d = (x_h + d_w).min(x_end);
            fb.draw_line(x_h, y_top, x_d, y_bot, t.accent);
        }
    }

    // --- Screens ---

    fn render_song(
        &self,
        fb: &mut Framebuffer,
        project: &Project,
        playheads: &[TrackPlayhead; TRACK_COUNT],
        peaks: &[f32; TRACK_COUNT],
        t: &Theme,
    ) {
        // Clean track numbers 1..8 — NO "ROW" label!
        for tr in 0..TRACK_COUNT {
            let tx = 26 + tr * 24;
            let col = if project.mixer.track_muted[tr] {
                t.red
            } else if project.mixer.track_solo[tr] {
                t.accent
            } else if tr == self.song_track {
                t.fg
            } else {
                t.dim
            };
            let lbl = if project.mixer.track_muted[tr] {
                "M".to_string()
            } else if project.mixer.track_solo[tr] {
                "S".to_string()
            } else {
                format!("{}", tr + 1)
            };
            fb.draw_str_px(tx + 3, 26, &lbl, col, None);
            // Tiny live peak pip directly under track number
            let pk_w = ((peaks[tr].clamp(0.0, 1.0) * 12.0).round() as usize).min(12);
            if pk_w > 0 {
                fb.fill_rect(tx, 34, pk_w, 1, t.green);
            }
        }
        fb.fill_rect(6, 36, 212, 1, t.border);

        for i in 0..16usize {
            let r = self.song_scroll + i;
            if r >= SONG_ROWS {
                break;
            }
            let py = 40 + i * ROW_H;
            draw_row_bg(fb, (6, py, 212), r, r == self.song_row, false, t);
            fb.draw_str_px(8, py, &format!("{:02X}", r), t.dim, None);
            for tr in 0..TRACK_COUNT {
                let tx = 26 + tr * 24;
                let c = project.song[r][tr];
                let txt = if c == EMPTY_U8 {
                    "--".to_string()
                } else {
                    format!("{:02X}", c)
                };
                let is_cur = r == self.song_row && tr == self.song_track;
                let is_play = playheads[tr].active && playheads[tr].song_row == r;
                let base = if c == EMPTY_U8 { t.faint } else { t.fg };
                let (fg, bg) = self.cell_colors(r, tr, is_cur, base, t);
                if is_play {
                    fb.blend_rect(tx - 7, py - 1, 22, 9, t.green, 80);
                    fb.draw_str_px(tx - 6, py, ">", t.green, None);
                }
                // Waiting for the bar: blinks until it takes over. An empty cell will stop the track.
                if playheads[tr].queued == Some(r) && self.blink_ms % 300 < 180 {
                    fb.draw_rect_outline(tx - 7, py - 2, 22, 11, t.pink);
                }
                fb.draw_str_px(tx, py, &txt, fg, bg);
            }
        }

        // Right Split Lookahead Pane (x=224..314, y=25..224): previews highlighted Chain!
        self.draw_split_pane(fb, 224, 25, 90, PANE_H, t);
        let cur_chain = project.song[self.song_row][self.song_track];
        if cur_chain == EMPTY_U8 {
            fb.draw_str_px(230, 31, "EMPTY CELL", t.dim, None);
            fb.fill_rect(230, 41, 78, 1, t.border);
            fb.draw_str_px(230, 48, &self.hint("TAP {E} TO"), t.dim, None);
            fb.draw_str_px(230, 58, "CREATE NEW", t.dim, None);
            fb.draw_str_px(230, 68, "CHAIN", t.accent, None);
        } else {
            fb.draw_str_px(230, 31, &format!("CHAIN {:02X}", cur_chain), t.accent, None);
            fb.fill_rect(230, 41, 78, 1, t.border);
            let ch = &project.chains[cur_chain as usize];
            let mut first_inst: Option<u8> = None;
            let mut shown = 0usize;
            for (ci, crow) in ch.rows.iter().enumerate() {
                if crow.phrase != EMPTY_U8 {
                    if first_inst.is_none() {
                        first_inst = self.resolve_phrase_instrument(project, crow.phrase, 0);
                    }
                    if shown < 5 {
                        let py = 46 + shown * 10;
                        fb.draw_str_px(
                            230,
                            py,
                            &format!("{:X} P{:02X} {:+03}", ci, crow.phrase, crow.transpose),
                            t.fg,
                            None,
                        );
                        shown += 1;
                    }
                }
            }
            if shown == 0 {
                fb.draw_str_px(230, 46, "EMPTY CHAIN", t.dim, None);
            }

            // Track live meter
            fb.draw_str_px(230, 102, &format!("TRK {} LVL", self.song_track + 1), t.dim, None);
            fb.draw_blocks(230, 112, 13, peaks[self.song_track], 5, 5, t.green, t.border);

            // Instrument preview in lower half
            if let Some(id) = first_inst {
                let inst = &project.instruments[id as usize];
                fb.fill_rect(230, 123, 78, 1, t.border);
                fb.draw_str_px(230, 128, &format!("I{:02X} {}", id, inst.kind.name()), t.cyan, None);
                if inst.kind == InstrumentKind::Sampler {
                    if let Some(buf) = inst.sample_slot.and_then(|s| project.samples.get(s as usize))
                    {
                        self.draw_sample_wave(fb, buf, inst.slices, 230, 140, 78, 36, t);
                    }
                    fb.draw_str_px(230, 182, &format!("SYNC {:02}L", inst.sync_lines), t.green, None);
                } else {
                    let sub = match inst.kind {
                        InstrumentKind::Macrosynth => {
                            SHAPE_NAMES[(inst.shape as usize) % SHAPE_NAMES.len()]
                        }
                        InstrumentKind::Wavsynth => {
                            WAVSYNTH_SHAPES[(inst.shape as usize) % WAVSYNTH_SHAPES.len()]
                        }
                        InstrumentKind::Chiptune => CHIP_SHAPES[(inst.shape as usize) % CHIP_SHAPES.len()],
                        _ => "--",
                    };
                    fb.draw_str_px(230, 139, sub, t.fg, None);
                    self.draw_env_curve(fb, inst, 230, 150, 78, 44, t);
                }
            }
        }
    }

    fn render_chain(
        &self,
        fb: &mut Framebuffer,
        project: &Project,
        playheads: &[TrackPlayhead; TRACK_COUNT],
        t: &Theme,
    ) {
        fb.draw_str_px(8, 26, "ST  PHR  TRN", t.dim, None);
        fb.fill_rect(6, 36, 120, 1, t.border);
        let chain = &project.chains[self.chain_id as usize];
        for r in 0..CHAIN_STEPS {
            let py = 40 + r * ROW_H;
            let row = chain.rows[r];
            let playing = playheads
                .iter()
                .any(|p| p.active && p.chain == self.chain_id && p.chain_row == r);
            draw_row_bg(fb, (6, py, 120), r, r == self.chain_row, playing, t);
            fb.draw_str_px(8, py, &format!("{:X}", r), if playing { t.green } else { t.dim }, None);
            if playing {
                fb.draw_str_px(18, py, ">", t.green, None);
            }
            let ph_txt = if row.phrase == EMPTY_U8 {
                "--".to_string()
            } else {
                format!("{:02X}", row.phrase)
            };
            let tr_txt = format!("{:+03}", row.transpose);
            let cur_p = r == self.chain_row && self.chain_col == 0;
            let cur_t = r == self.chain_row && self.chain_col == 1;
            let base = if row.phrase == EMPTY_U8 { t.faint } else { t.fg };
            let (fg, bg) = self.cell_colors(r, 0, cur_p, base, t);
            fb.draw_str_px(32, py, &ph_txt, fg, bg);
            let base = if row.transpose == 0 { t.faint } else { t.cyan };
            let (fg, bg) = self.cell_colors(r, 1, cur_t, base, t);
            fb.draw_str_px(62, py, &tr_txt, fg, bg);
        }

        // Right Split Lookahead: live Phrase preview for highlighted chain row!
        self.draw_split_pane(fb, 140, 25, 174, PANE_H, t);
        let ph_id = chain.rows[self.chain_row].phrase;
        if ph_id == EMPTY_U8 {
            fb.draw_str_px(148, 31, "NO PHRASE", t.dim, None);
            fb.fill_rect(148, 41, 158, 1, t.border);
            fb.draw_str_px(148, 50, &self.hint("TAP {E} TO ASSIGN"), t.dim, None);
        } else {
            fb.draw_str_px(148, 31, &format!("PHRASE {:02X} PREVIEW", ph_id), t.accent, None);
            fb.fill_rect(148, 41, 158, 1, t.border);
            let ph = &project.phrases[ph_id as usize];
            for r in 0..16 {
                let py = 45 + r * 11;
                if py + 8 > 222 {
                    break;
                }
                let row = ph.rows[r];
                fb.draw_str_px(148, py, &format!("{:X}", r), t.dim, None);
                fb.draw_str_px(
                    160,
                    py,
                    &format_note(row.note),
                    if row.note == EMPTY_U8 { t.faint } else { t.fg },
                    None,
                );
                let in_s = if row.instrument == EMPTY_U8 {
                    "--".to_string()
                } else {
                    format!("{:02X}", row.instrument)
                };
                fb.draw_str_px(
                    184,
                    py,
                    &in_s,
                    if row.instrument == EMPTY_U8 { t.faint } else { t.accent },
                    None,
                );
                let f0 = row.fx[0];
                if !f0.is_empty() {
                    fb.draw_str_px(204, py, &format!("{} {:02X}", f0.cmd.code(), f0.val), t.pink, None);
                }
                let f1 = row.fx[1];
                if !f1.is_empty() {
                    fb.draw_str_px(250, py, &format!("{} {:02X}", f1.cmd.code(), f1.val), t.cyan, None);
                }
            }
        }
    }

    fn render_phrase(
        &self,
        fb: &mut Framebuffer,
        project: &Project,
        playheads: &[TrackPlayhead; TRACK_COUNT],
        t: &Theme,
    ) {
        fb.draw_str_px(8, 26, "ST NOTE VL IN FX1    FX2    FX3", t.dim, None);
        fb.fill_rect(6, 36, 212, 1, t.border);
        let ph = &project.phrases[self.phrase_id as usize];

        for r in 0..PHRASE_STEPS {
            let py = 40 + r * ROW_H;
            let row = ph.rows[r];
            let playing = playheads
                .iter()
                .any(|p| p.active && p.phrase == self.phrase_id && p.phrase_row == r);
            draw_row_bg(fb, (6, py, 212), r, r == self.phrase_row, playing, t);
            fb.draw_str_px(8, py, &format!("{:X}", r), if playing { t.green } else { t.dim }, None);
            if playing {
                fb.draw_str_px(14, py, ">", t.green, None);
            }

            let cells: [(usize, String, Color); 9] = [
                (26, format_note(row.note), if row.note == EMPTY_U8 { t.faint } else { t.fg }),
                (
                    50,
                    if row.velocity == EMPTY_U8 { "--".into() } else { format!("{:02X}", row.velocity) },
                    if row.velocity == EMPTY_U8 { t.faint } else { t.green },
                ),
                (
                    68,
                    if row.instrument == EMPTY_U8 { "--".into() } else { format!("{:02X}", row.instrument) },
                    if row.instrument == EMPTY_U8 { t.faint } else { t.accent },
                ),
                (
                    86,
                    row.fx[0].cmd.code().into(),
                    if row.fx[0].is_empty() { t.faint } else { t.pink },
                ),
                (
                    108,
                    if row.fx[0].is_empty() { "--".into() } else { format!("{:02X}", row.fx[0].val) },
                    if row.fx[0].is_empty() { t.faint } else { t.fg },
                ),
                (
                    128,
                    row.fx[1].cmd.code().into(),
                    if row.fx[1].is_empty() { t.faint } else { t.pink },
                ),
                (
                    150,
                    if row.fx[1].is_empty() { "--".into() } else { format!("{:02X}", row.fx[1].val) },
                    if row.fx[1].is_empty() { t.faint } else { t.fg },
                ),
                (
                    170,
                    row.fx[2].cmd.code().into(),
                    if row.fx[2].is_empty() { t.faint } else { t.pink },
                ),
                (
                    192,
                    if row.fx[2].is_empty() { "--".into() } else { format!("{:02X}", row.fx[2].val) },
                    if row.fx[2].is_empty() { t.faint } else { t.fg },
                ),
            ];

            for (ci, (px, text, base_fg)) in cells.iter().enumerate() {
                let is_cur = r == self.phrase_row && ci == self.phrase_col;
                let (fg, bg) = self.cell_colors(r, ci, is_cur, *base_fg, t);
                fb.draw_str_px(*px, py, text, fg, bg);
            }
        }

        // Right Split Lookahead Pane (x=224..314, y=25..224): Instrument + Waveform/Env + FX card
        self.draw_split_pane(fb, 224, 25, 90, PANE_H, t);
        if let Some(inst_id) = self.resolve_phrase_instrument(project, self.phrase_id, self.phrase_row) {
            let inst = &project.instruments[inst_id as usize];
            fb.draw_str_px(230, 31, &format!("I{:02X} {}", inst_id, inst.name), t.cyan, None);
            fb.fill_rect(230, 41, 78, 1, t.border);

            match inst.kind {
                InstrumentKind::Sampler => {
                    fb.draw_str_px(230, 46, &format!("SYNC {:02}L", inst.sync_lines), t.green, None);
                    fb.draw_str_px(230, 56, &format!("SLICE {:02}", inst.slices), t.dim, None);
                    if let Some(buf) = inst.sample_slot.and_then(|s| project.samples.get(s as usize)) {
                        self.draw_sample_wave(fb, buf, inst.slices, 230, 68, 78, 46, t);
                    }
                }
                InstrumentKind::Macrosynth => {
                    let sh = SHAPE_NAMES[(inst.shape as usize) % SHAPE_NAMES.len()];
                    fb.draw_str_px(230, 46, "BRAIDS", t.dim, None);
                    fb.draw_str_px(230, 56, sh, t.accent, None);
                    self.draw_env_curve(fb, inst, 230, 68, 78, 30, t);
                    fb.draw_str_px(230, 103, "TMB", t.dim, None);
                    fb.draw_blocks(252, 104, 9, inst.timbre as f32 / 255.0, 5, 5, t.accent, t.border);
                    fb.draw_str_px(230, 113, "CLR", t.dim, None);
                    fb.draw_blocks(252, 114, 9, inst.color as f32 / 255.0, 5, 5, t.cyan, t.border);
                }
                InstrumentKind::Wavsynth => {
                    let sh = WAVSYNTH_SHAPES[(inst.shape as usize) % WAVSYNTH_SHAPES.len()];
                    fb.draw_str_px(230, 46, "WAVSYNTH", t.dim, None);
                    fb.draw_str_px(230, 56, sh, t.accent, None);
                    self.draw_env_curve(fb, inst, 230, 68, 78, 36, t);
                }
                InstrumentKind::Chiptune => {
                    let sh = CHIP_SHAPES[(inst.shape as usize) % CHIP_SHAPES.len()];
                    fb.draw_str_px(230, 46, "CHIPTUNE", t.dim, None);
                    fb.draw_str_px(230, 56, sh, t.accent, None);
                    self.draw_env_curve(fb, inst, 230, 68, 78, 30, t);
                    let params = chip_params(inst.shape, inst.timbre, inst.color);
                    for (i, (_, val)) in params.iter().flatten().enumerate() {
                        fb.draw_str_px(230, 103 + i * 10, val, t.cyan, None);
                    }
                }
                InstrumentKind::None => {
                    fb.draw_str_px(230, 46, "EMPTY SLOT", t.dim, None);
                }
            }
        } else {
            fb.draw_str_px(230, 31, "NO INST", t.dim, None);
            fb.fill_rect(230, 41, 78, 1, t.border);
        }

        fb.fill_rect(230, 128, 78, 1, t.border);
        if self.phrase_col >= 3 {
            let fx = ph.rows[self.phrase_row].fx[(self.phrase_col - 3) / 2];
            self.draw_fx_card(fb, fx, 230, 134, t);
        } else {
            // Where this phrase sits in the song, and how to move from here
            let pos = format!("T{} CH{:02X}:{:X}", self.song_track + 1, self.chain_id, self.chain_row);
            fb.draw_str_px(230, 134, &pos, t.fg, None);
            fb.draw_str_px(230, 150, &self.hint("{O}+←→:"), t.dim, None);
            fb.draw_str_px(230, 160, "PREV/NEXT TRK", t.cyan, None);
            fb.draw_str_px(230, 176, &self.hint("{O}+↑↓:"), t.dim, None);
            fb.draw_str_px(230, 186, "PREV/NEXT PHR", t.cyan, None);
        }
    }

    /// Explains one FX slot: what it does and what its current value means. 13 characters wide.
    fn draw_fx_card(&self, fb: &mut Framebuffer, fx: FxSlot, x: usize, y: usize, t: &Theme) {
        if fx.is_empty() {
            fb.draw_str_px(x, y, "NO FX", t.dim, None);
            fb.draw_str_px(x, y + 14, &self.hint("HOLD {E} ON"), t.dim, None);
            fb.draw_str_px(x, y + 24, "--- TO PICK", t.dim, None);
            return;
        }
        fb.draw_str_px(x, y, &format!("{} {:02X}", fx.cmd.code(), fx.val), t.pink, None);
        let mut ly = y + 12;
        for line in wrap(fx.cmd.summary(), 13).iter().take(3) {
            fb.draw_str_px(x, ly, line, t.fg, None);
            ly += 9;
        }
        ly += 3;
        if fx.val == 0 && fx.cmd.help().contains("(00=OFF)") {
            fb.draw_str_px(x, ly, "00 = OFF", t.dim, None);
        } else if let Some((xl, yl)) = fx.cmd.xy_labels() {
            fb.draw_str_px(x, ly, &format!("X:{:X} {}", fx.val >> 4, xl), t.cyan, None);
            fb.draw_str_px(x, ly + 10, &format!("Y:{:X} {}", fx.val & 15, yl), t.cyan, None);
        } else {
            fb.draw_blocks(x, ly + 1, 13, fx.val as f32 / 255.0, 5, 5, t.cyan, t.border);
        }
    }

    fn render_instrument(&self, fb: &mut Framebuffer, project: &Project, t: &Theme) {
        let inst = &project.instruments[self.inst_id as usize];
        let mut rows: Vec<(&str, String)> = Vec::with_capacity(17);
        rows.push(("TYPE", inst.kind.name().to_string()));
        if inst.kind == InstrumentKind::Sampler {
            let sname = if inst.sample_name.is_empty() {
                "(NONE)".to_string()
            } else {
                inst.sample_name.clone()
            };
            rows.push(("SAMPLE", self.hint(&format!("{sname} [{{E}}]"))));
            rows.push(("BEATSYNC", inst.beat_sync.name().to_string()));
            rows.push(("SYNCLINE", format!("{:03} L", inst.sync_lines)));
            rows.push(("SLICES", format!("{:02}", inst.slices)));
            rows.push(("PLAYMODE", inst.play_mode.name().to_string()));
        } else {
            rows.push(match inst.kind {
                InstrumentKind::Macrosynth => (
                    "SHAPE",
                    format!(
                        "{:02X} {}",
                        inst.shape,
                        SHAPE_NAMES[(inst.shape as usize) % SHAPE_NAMES.len()]
                    ),
                ),
                InstrumentKind::Wavsynth => (
                    "WAVE",
                    format!(
                        "{:02X} {}",
                        inst.shape,
                        WAVSYNTH_SHAPES[(inst.shape as usize) % WAVSYNTH_SHAPES.len()]
                    ),
                ),
                InstrumentKind::Chiptune => {
                    let sh = inst.shape as usize % CHIP_SHAPES.len();
                    ("CHANNEL", format!("{:02X} {}", sh, CHIP_SHAPES[sh]))
                }
                _ => ("SHAPE", "--".to_string()),
            });
            if inst.kind == InstrumentKind::Chiptune {
                // Named after what they do on this channel; still TMB and CLR to the FX commands
                let raw = [inst.timbre, inst.color];
                for (param, v) in chip_params(inst.shape, raw[0], raw[1]).into_iter().zip(raw) {
                    rows.push(match param {
                        Some((label, val)) => (label, format!("{v:02X} {val}")),
                        None => ("--", "--".to_string()),
                    });
                }
            } else {
                rows.push(("TIMBRE", format!("{:02X}", inst.timbre)));
                rows.push(("COLOR", format!("{:02X}", inst.color)));
            }
            rows.push(("TRANSPOS", format!("{:+03}", inst.transpose)));
        }
        rows.push(("ATTACK", format!("{:02X}", inst.env_attack)));
        rows.push(("HOLD", format!("{:02X}", inst.env_hold)));
        rows.push(("DECAY", format!("{:02X}", inst.env_decay)));
        rows.push(("FILTER", inst.filter_mode.name().to_string()));
        rows.push(("CUTOFF", format!("{:02X}", inst.cutoff)));
        rows.push(("RES", format!("{:02X}", inst.resonance)));
        rows.push(("VOLUME", format!("{:02X}", inst.volume)));
        rows.push(("PAN", format!("{:02X}", inst.pan)));
        rows.push(("CHORUS", format!("{:02X}", inst.chorus_send)));
        rows.push(("DELAY", format!("{:02X}", inst.delay_send)));
        rows.push(("REVERB", format!("{:02X}", inst.reverb_send)));
        rows.push((
            "TABLE",
            if inst.default_table == EMPTY_U8 {
                "--".to_string()
            } else {
                format!("{:02X}", inst.default_table)
            },
        ));

        fb.draw_str_px(
            8,
            26,
            &format!("I{:02X}  {}", self.inst_id, inst.name),
            t.dim,
            None,
        );
        fb.fill_rect(6, 35, 184, 1, t.border);

        // Rows 10px apart, with a ruled gap and heading at the start of each group
        let mut py = 38usize;
        for (i, (label, val)) in rows.iter().enumerate() {
            let group = match *label {
                "TYPE" => "SOURCE",
                "ATTACK" => "ENV",
                "FILTER" => "FILTER",
                "VOLUME" => "MIX",
                "TABLE" => "MOD",
                _ => "",
            };
            if i > 0 && !group.is_empty() {
                fb.fill_rect(6, py - 1, 184, 1, t.border);
                py += 1;
            }
            fb.draw_str_px(190 - group.len() * 6, py, group, t.cyan, None);

            let is_cur = i == self.inst_row;
            if is_cur {
                fb.blend_rect(6, py - 1, 184, 9, t.accent, 38);
            }
            fb.draw_str_px(8, py, label, if is_cur { t.fg } else { t.dim }, None);
            let val_fg = if is_cur {
                t.on_accent
            } else if inst.kind == InstrumentKind::Sampler && i == 1 {
                t.green
            } else {
                t.fg
            };
            fb.draw_str_px(68, py, val, val_fg, if is_cur { Some(t.accent) } else { None });

            let level = match *label {
                "TIMBRE" => Some(inst.timbre),
                "COLOR" => Some(inst.color),
                "ATTACK" => Some(inst.env_attack),
                "HOLD" => Some(inst.env_hold),
                "DECAY" => Some(inst.env_decay),
                "CUTOFF" => Some(inst.cutoff),
                "RES" => Some(inst.resonance),
                "VOLUME" => Some(inst.volume),
                "CHORUS" => Some(inst.chorus_send),
                "DELAY" => Some(inst.delay_send),
                "REVERB" => Some(inst.reverb_send),
                _ => None,
            };
            if let Some(v) = level {
                fb.fill_rect(88, py + 2, 64, 3, t.border);
                fb.fill_rect(88, py + 2, v as usize / 4 + (v > 0) as usize, 3, t.cyan);
            } else if *label == "PAN" {
                // Centre-origin bar: extends left or right from the middle
                let (mid, pos) = (88 + 32, 88 + inst.pan as usize / 4);
                fb.fill_rect(88, py + 2, 64, 3, t.border);
                fb.fill_rect(mid.min(pos), py + 2, mid.abs_diff(pos) + 1, 3, t.cyan);
                fb.fill_rect(mid, py + 1, 1, 5, t.border_hi);
            }
            py += 10;
        }

        // Wider Right Split Lookahead Pane (x=198..314, y=25..224): Waveform / Synth Visualizer!
        self.draw_split_pane(fb, 198, 25, 116, PANE_H, t);
        match inst.kind {
            InstrumentKind::Sampler => {
                fb.draw_str_px(205, 31, "SAMPLE WAVE", t.green, None);
                fb.fill_rect(205, 41, 102, 1, t.border);
                if let Some(buf) = inst.sample_slot.and_then(|s| project.samples.get(s as usize)) {
                    self.draw_sample_wave(fb, buf, inst.slices, 205, 47, 102, 58, t);
                    let secs = buf.frames() as f32 / buf.sample_rate.max(1) as f32;
                    fb.draw_str_px(205, 111, &format!("LEN {:.2}S", secs), t.fg, None);
                    fb.draw_str_px(205, 122, &format!("{} SLICES", inst.slices), t.dim, None);
                    fb.draw_str_px(
                        205,
                        133,
                        &format!("{} {}L", inst.beat_sync.name(), inst.sync_lines),
                        t.cyan,
                        None,
                    );
                } else {
                    fb.draw_str_px(205, 56, "NO WAV LOADED", t.dim, None);
                    fb.draw_str_px(205, 68, &self.hint("PRESS {E} ON"), t.dim, None);
                    fb.draw_str_px(205, 78, "SAMPLE ROW", t.accent, None);
                }
                fb.draw_str_px(205, 148, "ENVELOPE", t.dim, None);
                self.draw_env_curve(fb, inst, 205, 158, 102, 38, t);
            }
            InstrumentKind::Macrosynth | InstrumentKind::Wavsynth => {
                let hdr = if inst.kind == InstrumentKind::Macrosynth {
                    "BRAIDS MACRO"
                } else {
                    "WAVSYNTH"
                };
                fb.draw_str_px(205, 31, hdr, t.cyan, None);
                fb.fill_rect(205, 41, 102, 1, t.border);
                let sh = if inst.kind == InstrumentKind::Macrosynth {
                    SHAPE_NAMES[(inst.shape as usize) % SHAPE_NAMES.len()]
                } else {
                    WAVSYNTH_SHAPES[(inst.shape as usize) % WAVSYNTH_SHAPES.len()]
                };
                fb.draw_str_px(205, 47, sh, t.accent, None);
                fb.draw_str_px(205, 62, "ENVELOPE", t.dim, None);
                self.draw_env_curve(fb, inst, 205, 72, 102, 42, t);

                fb.draw_str_px(205, 122, "TIMBRE", t.dim, None);
                fb.draw_blocks(205, 131, 16, inst.timbre as f32 / 255.0, 5, 5, t.accent, t.border);
                fb.draw_str_px(205, 142, "COLOR", t.dim, None);
                fb.draw_blocks(205, 151, 16, inst.color as f32 / 255.0, 5, 5, t.cyan, t.border);
                fb.draw_str_px(205, 162, "CUTOFF", t.dim, None);
                fb.draw_blocks(205, 171, 16, inst.cutoff as f32 / 255.0, 5, 5, t.green, t.border);
                fb.draw_str_px(205, 184, &self.hint("{A}:AUDITION"), t.dim, None);
            }
            InstrumentKind::Chiptune => {
                let sh = inst.shape as usize % CHIP_SHAPES.len();
                fb.draw_str_px(205, 31, "CHIPTUNE", t.cyan, None);
                fb.fill_rect(205, 41, 102, 1, t.border);
                // Every channel at a glance, the selected one highlighted
                for (i, name) in CHIP_SHAPES.iter().enumerate() {
                    let fg = if i == sh { t.accent } else { t.dim };
                    fb.draw_str_px(205, 47 + i * 10, &format!("{i:02X} {name}"), fg, None);
                }
                fb.draw_str_px(205, 134, "ENVELOPE", t.dim, None);
                self.draw_env_curve(fb, inst, 205, 144, 102, 34, t);
                fb.draw_str_px(205, 184, &self.hint("{A}:AUDITION"), t.dim, None);
            }
            InstrumentKind::None => {
                fb.draw_str_px(205, 31, "EMPTY SLOT", t.dim, None);
                fb.fill_rect(205, 41, 102, 1, t.border);
                fb.draw_str_px(205, 50, &self.hint("HOLD {E}+→ ON"), t.dim, None);
                fb.draw_str_px(205, 60, "TYPE TO PICK", t.dim, None);
                fb.draw_str_px(205, 74, "- MACROSYN", t.accent, None);
                fb.draw_str_px(205, 84, "- WAVSYNTH", t.cyan, None);
                fb.draw_str_px(205, 94, "- CHIPTUNE", t.cyan, None);
                fb.draw_str_px(205, 104, "- SAMPLER", t.green, None);
            }
        }
    }

    fn render_table(
        &self,
        fb: &mut Framebuffer,
        project: &Project,
        playheads: &[TrackPlayhead; TRACK_COUNT],
        t: &Theme,
    ) {
        fb.draw_str_px(8, 26, "ST TRN VL FX1    FX2    FX3", t.dim, None);
        fb.fill_rect(6, 36, 212, 1, t.border);
        let tbl = &project.tables[self.table_id as usize];
        for r in 0..TABLE_STEPS {
            let py = 40 + r * ROW_H;
            let playing = playheads.iter().any(|p| p.active && p.table == self.table_id && p.table_row == r);
            draw_row_bg(fb, (6, py, 212), r, r == self.table_row, playing, t);
            let row = tbl.rows[r];
            fb.draw_str_px(8, py, &format!("{:X}", r), t.dim, None);
            let cells: [(usize, String, Color); 8] = [
                (26, format!("{:+03}", row.transpose), if row.transpose == 0 { t.faint } else { t.fg }),
                (
                    50,
                    if row.velocity == EMPTY_U8 { "--".into() } else { format!("{:02X}", row.velocity) },
                    if row.velocity == EMPTY_U8 { t.faint } else { t.green },
                ),
                (68, row.fx[0].cmd.code().into(), if row.fx[0].is_empty() { t.faint } else { t.pink }),
                (90, if row.fx[0].is_empty() { "--".into() } else { format!("{:02X}", row.fx[0].val) }, if row.fx[0].is_empty() { t.faint } else { t.fg }),
                (110, row.fx[1].cmd.code().into(), if row.fx[1].is_empty() { t.faint } else { t.pink }),
                (132, if row.fx[1].is_empty() { "--".into() } else { format!("{:02X}", row.fx[1].val) }, if row.fx[1].is_empty() { t.faint } else { t.fg }),
                (152, row.fx[2].cmd.code().into(), if row.fx[2].is_empty() { t.faint } else { t.pink }),
                (174, if row.fx[2].is_empty() { "--".into() } else { format!("{:02X}", row.fx[2].val) }, if row.fx[2].is_empty() { t.faint } else { t.fg }),
            ];
            for (ci, (px, text, base_fg)) in cells.iter().enumerate() {
                let is_cur = r == self.table_row && ci == self.table_col;
                let (fg, bg) = self.cell_colors(r, ci, is_cur, *base_fg, t);
                fb.draw_str_px(*px, py, text, fg, bg);
            }
        }

        self.draw_split_pane(fb, 224, 25, 90, PANE_H, t);
        fb.draw_str_px(230, 31, &format!("TABLE {:02X}", self.table_id), t.accent, None);
        fb.fill_rect(230, 41, 78, 1, t.border);
        fb.draw_str_px(230, 48, "USED BY", t.dim, None);
        let users: Vec<(usize, &Instrument)> = project
            .instruments
            .iter()
            .enumerate()
            .filter(|(_, i)| i.default_table == self.table_id)
            .collect();
        if users.is_empty() {
            fb.draw_str_px(230, 58, "NO INSTRUMENT", t.faint, None);
        }
        for (n, (id, inst)) in users.iter().take(5).enumerate() {
            let name: String = inst.name.chars().take(9).collect();
            fb.draw_str_px(230, 58 + n * 10, &format!("I{id:02X} {name}"), t.cyan, None);
        }
        fb.fill_rect(230, 114, 78, 1, t.border);
        if self.table_col >= 2 {
            let fx = tbl.rows[self.table_row].fx[(self.table_col - 2) / 2];
            self.draw_fx_card(fb, fx, 230, 121, t);
        } else {
            fb.draw_str_px(230, 121, "SET THE TABLE", t.dim, None);
            fb.draw_str_px(230, 131, "ROW ON THE", t.dim, None);
            fb.draw_str_px(230, 141, "INST SCREEN,", t.dim, None);
            fb.draw_str_px(230, 151, "OR USE TBL FX", t.dim, None);
        }
    }

    fn render_groove(&self, fb: &mut Framebuffer, project: &Project, t: &Theme) {
        fb.draw_str_px(8, 26, "ST  TICKS  SWING BAR", t.dim, None);
        fb.fill_rect(6, 36, 180, 1, t.border);
        let g = &project.grooves[self.groove_id as usize];
        for r in 0..16 {
            let py = 40 + r * ROW_H;
            let is_cur = r == self.groove_row;
            draw_row_bg(fb, (6, py, 180), r, is_cur, false, t);
            fb.draw_str_px(8, py, &format!("{:X}", r), t.dim, None);
            let txt = if g.steps[r] == 0 {
                "--".to_string()
            } else {
                format!("{:02X}", g.steps[r])
            };
            fb.draw_str_px(
                32,
                py,
                &txt,
                if is_cur { t.on_accent } else if g.steps[r] == 0 { t.faint } else { t.fg },
                if is_cur { Some(t.accent) } else { None },
            );
            if g.steps[r] > 0 {
                fb.draw_blocks(64, py + 1, 16, g.steps[r] as f32 / 16.0, 5, 5, t.cyan, t.border);
            }
        }
        self.draw_split_pane(fb, 198, 25, 116, PANE_H, t);
        fb.draw_str_px(205, 31, &format!("GROOVE {:02X}", self.groove_id), t.accent, None);
        fb.fill_rect(205, 41, 102, 1, t.border);
        fb.draw_str_px(205, 48, &format!("AVG {:.1} TK/L", g.avg_ticks_per_line()), t.fg, None);
        fb.draw_str_px(205, 64, "DEFAULT 06/06", t.dim, None);
        fb.draw_str_px(205, 76, "SWING   07/05", t.dim, None);
        fb.draw_str_px(205, 88, "HEAVY   08/04", t.dim, None);
    }

    fn render_mixer(
        &self,
        fb: &mut Framebuffer,
        project: &Project,
        peaks: &[f32; TRACK_COUNT],
        t: &Theme,
    ) {
        fb.draw_str_px(8, 26, "8-TRACK MIXER", t.dim, None);
        fb.fill_rect(6, 36, 196, 1, t.border);

        for tr in 0..TRACK_COUNT {
            let bx = 10 + tr * 24;
            let is_cur = self.mixer_col == tr;

            // Segmented vertical level meter (16 blocks, bottom-up!)
            let vol_blocks = ((project.mixer.track_volume[tr] as usize) * 16) / 255;
            let pk_blocks = ((peaks[tr].clamp(0.0, 1.0) * 16.0).round() as usize).min(16);
            for b in 0..16 {
                let by = 176 - b * 8;
                let col = if b < pk_blocks {
                    if b >= 13 { t.red } else { t.green }
                } else if b < vol_blocks {
                    if project.mixer.track_muted[tr] { t.faint } else { t.cyan }
                } else {
                    t.panel
                };
                fb.fill_rect(bx, by, 14, 6, col);
            }

            fb.draw_str_px(
                bx + 1,
                190,
                &format!("{:02X}", project.mixer.track_volume[tr]),
                if is_cur { t.on_accent } else { t.fg },
                if is_cur { Some(t.accent) } else { None },
            );
            let flag = if project.mixer.track_muted[tr] {
                "M"
            } else if project.mixer.track_solo[tr] {
                "S"
            } else {
                " "
            };
            let fcol = if project.mixer.track_muted[tr] {
                t.red
            } else if project.mixer.track_solo[tr] {
                t.accent
            } else {
                t.dim
            };
            fb.draw_str_px(bx + 1, 203, &format!("{}{}", tr + 1, flag), fcol, None);
        }

        // Right Split Pane: Master + Send FX Controls
        self.draw_split_pane(fb, 208, 25, 106, PANE_H, t);
        fb.draw_str_px(214, 31, "MASTER & FX", t.accent, None);
        fb.fill_rect(214, 41, 94, 1, t.border);

        let fx_items = [
            (8, "MASTER", format!("{:02X}", project.mixer.master_volume), project.mixer.master_volume as f32 / 255.0),
            (9, "CHO DP", format!("{:02X}", project.mixer.chorus_depth), project.mixer.chorus_depth as f32 / 255.0),
            (10, "DLY TM", format!("{:02}ST", project.mixer.delay_time), project.mixer.delay_time as f32 / 16.0),
            (11, "DLY FB", format!("{:02X}", project.mixer.delay_feedback), project.mixer.delay_feedback as f32 / 255.0),
            (12, "RVB SZ", format!("{:02X}", project.mixer.reverb_size), project.mixer.reverb_size as f32 / 255.0),
            (13, "RVB DM", format!("{:02X}", project.mixer.reverb_damp), project.mixer.reverb_damp as f32 / 255.0),
        ];
        for (i, (idx, name, val, frac)) in fx_items.iter().enumerate() {
            let py = 50 + i * 28;
            let is_cur = self.mixer_col == *idx;
            fb.draw_str_px(214, py, name, t.dim, None);
            fb.draw_str_px(
                280,
                py,
                val,
                if is_cur { t.on_accent } else { t.fg },
                if is_cur { Some(t.accent) } else { None },
            );
            fb.draw_blocks(214, py + 10, 14, *frac, 5, 4, if is_cur { t.accent } else { t.cyan }, t.border);
        }
    }

    fn render_project(&self, fb: &mut Framebuffer, project: &Project, t: &Theme) {
        match self.project_sub {
            ProjectSubView::Main => self.render_project_main(fb, project, t),
            ProjectSubView::NameEdit => self.render_project_name_edit(fb, t),
            ProjectSubView::ThemeView => self.render_theme_view(fb, t),
            ProjectSubView::RenderView => self.render_render_view(fb, project, t),
            ProjectSubView::TimeStats => self.render_time_stats(fb, project, t),
        }
    }

    fn render_project_main(&self, fb: &mut Framebuffer, project: &Project, t: &Theme) {
        // Section 1: Global Song Parameters
        fb.draw_str_px(8, 25, "GLOBAL SONG", t.cyan, None);
        fb.fill_rect(6, 34, 190, 1, t.border);

        let global_rows: [(usize, &str, String); 3] = [
            (0, "TEMPO", format!("{:3.0} BPM", project.bpm)),
            (1, "TRANSPOSE", format!("{:+03} ST", project.transpose)),
            (2, "OUT VOL", format!("{:02X}", project.mixer.master_volume)),
        ];
        for (idx, lbl, val) in global_rows {
            let py = 38 + idx * 11;
            let is_cur = self.project_row == idx;
            fb.draw_str_px(10, py, lbl, t.dim, None);
            fb.draw_str_px(
                76,
                py,
                &val,
                if is_cur { t.on_accent } else { t.fg },
                if is_cur { Some(t.accent) } else { None },
            );
            if idx == 2 {
                fb.draw_blocks(
                    102,
                    py + 1,
                    12,
                    project.mixer.master_volume as f32 / 255.0,
                    5,
                    5,
                    t.green,
                    t.border,
                );
            }
        }

        // Section 2: File Management
        fb.draw_str_px(8, 81, "FILE MANAGEMENT", t.cyan, None);
        fb.fill_rect(6, 90, 190, 1, t.border);

        let file_rows: [(usize, &str, String); 5] = [
            (3, "NAME", self.hint(&format!("{} [{{E}}]", project.name))),
            (4, "LOAD", "BROWSE .DTR >".to_string()),
            (5, "SAVE", format!("{}.DTR", project.name)),
            (6, "BUNDLE", "SONG + SAMPLES".to_string()),
            (7, "NEW SONG", "BLANK PROJECT".to_string()),
        ];
        for (i, (idx, lbl, val)) in file_rows.iter().enumerate() {
            let py = 94 + i * 11;
            let is_cur = self.project_row == *idx;
            fb.draw_str_px(10, py, lbl, t.dim, None);
            fb.draw_str_px(
                76,
                py,
                val,
                if is_cur { t.on_accent } else { t.fg },
                if is_cur { Some(t.accent) } else { None },
            );
        }

        // Section 3: Sub-Views & Utilities
        fb.draw_str_px(8, 155, "UTILITIES", t.cyan, None);
        fb.fill_rect(6, 164, 190, 1, t.border);

        let util_rows: [(usize, &str, String); 5] = [
            (8, "THEME VIEW", format!("{} >", self.theme_id.name())),
            (9, "FONT", format!("< {} >", self.font.name())),
            (10, "RENDER VIEW", format!("{} >", self.render_cfg.mode.name())),
            (11, "TIME STATS", format_hms(project.playtime_secs + self.sys_stats.session_secs)),
            (12, "QUIT", "EXIT TRACKER".to_string()),
        ];
        for (i, (idx, lbl, val)) in util_rows.iter().enumerate() {
            let py = 168 + i * 11;
            let is_cur = self.project_row == *idx;
            fb.draw_str_px(10, py, lbl, t.dim, None);
            fb.draw_str_px(
                84,
                py,
                val,
                if is_cur {
                    t.on_accent
                } else if *idx == 12 {
                    t.red
                } else {
                    t.accent
                },
                if is_cur { Some(t.accent) } else { None },
            );
        }

        // Right Split Lookahead Pane (x=202..314, y=25..224): Context-aware preview!
        self.draw_split_pane(fb, 202, 25, 112, PANE_H, t);
        match self.project_row {
            0..=2 => {
                fb.draw_str_px(208, 31, "SONG GLOBALS", t.accent, None);
                fb.fill_rect(208, 41, 100, 1, t.border);
                fb.draw_str_px(208, 48, &format!("BPM    {:3.0}", project.bpm), t.fg, None);
                fb.draw_str_px(208, 60, &format!("TRN    {:+03} ST", project.transpose), t.fg, None);
                fb.draw_str_px(208, 78, "OUTPUT VOL", t.dim, None);
                fb.draw_blocks(
                    208,
                    88,
                    15,
                    project.mixer.master_volume as f32 / 255.0,
                    5,
                    6,
                    t.green,
                    t.border,
                );
                fb.draw_str_px(208, 104, "SYNCED WITH", t.dim, None);
                fb.draw_str_px(208, 114, "MIXER VIEW", t.cyan, None);
            }
            3..=7 => {
                fb.draw_str_px(208, 31, "PROJECT FILES", t.accent, None);
                fb.fill_rect(208, 41, 100, 1, t.border);
                fb.draw_str_px(208, 48, &project.name, t.fg, None);
                let used_s = project
                    .instruments
                    .iter()
                    .filter(|i| i.kind == InstrumentKind::Sampler && i.sample_slot.is_some())
                    .count();
                fb.draw_str_px(208, 62, &format!("SAMPLES: {}", used_s), t.green, None);
                fb.draw_str_px(208, 78, "BUNDLE WRITES:", t.dim, None);
                fb.draw_str_px(208, 89, &format!("{}_BND/", &project.name.chars().take(8).collect::<String>()), t.cyan, None);
                fb.draw_str_px(208, 100, " + SONG .DTR", t.dim, None);
                fb.draw_str_px(208, 110, " + SAMPLES/*", t.dim, None);
                fb.draw_str_px(208, 132, &self.hint("PRESS {E} TO RUN"), t.accent, None);
            }
            8 => {
                fb.draw_str_px(208, 31, "THEME PREVIEW", t.accent, None);
                fb.fill_rect(208, 41, 100, 1, t.border);
                fb.draw_str_px(208, 48, self.theme_id.name(), t.fg, None);
                let swatches = [t.accent, t.cyan, t.green, t.pink, t.orange, t.red];
                for (i, &c) in swatches.iter().enumerate() {
                    fb.fill_rect(208 + i * 16, 62, 13, 13, c);
                }
                fb.draw_str_px(208, 86, &self.hint("PRESS {E} TO"), t.dim, None);
                fb.draw_str_px(208, 96, "CUSTOMIZE RGB", t.cyan, None);
                fb.draw_str_px(208, 106, "OR PRESETS", t.cyan, None);
            }
            9 => {
                fb.draw_str_px(208, 31, "FONT PREVIEW", t.accent, None);
                fb.fill_rect(208, 41, 100, 1, t.border);
                let lines = ["ABCDEFGHIJKLM", "NOPQRSTUVWXYZ", "0123456789", "C-4 7F 0A OFS"];
                for (i, line) in lines.iter().enumerate() {
                    fb.draw_str_px(208, 48 + i * 12, line, t.fg, None);
                }
                fb.draw_str_px(208, 104, &self.hint("{E}+←→:CHANGE"), t.cyan, None);
            }
            10 => {
                fb.draw_str_px(208, 31, "WAV EXPORT", t.accent, None);
                fb.fill_rect(208, 41, 100, 1, t.border);
                fb.draw_str_px(208, 48, self.render_cfg.mode.name(), t.green, None);
                let secs = self.render_cfg.bars as f32 * 4.0 * 60.0 / project.bpm.max(40.0);
                fb.draw_str_px(208, 60, &format!("{:02} BARS", self.render_cfg.bars), t.fg, None);
                fb.draw_str_px(208, 70, &format!("{:.1} SECS", secs), t.dim, None);
                fb.draw_str_px(208, 88, "44.1K 16B WAV", t.dim, None);
                fb.draw_str_px(208, 106, &self.hint("PRESS {E} FOR"), t.dim, None);
                fb.draw_str_px(208, 116, "RENDER VIEW", t.cyan, None);
            }
            _ => {
                fb.draw_str_px(208, 31, "TIME & POWER", t.accent, None);
                fb.fill_rect(208, 41, 100, 1, t.border);
                let bat_str = match self.sys_stats.battery_pct {
                    Some(p) => format!("BAT {}%", p),
                    None => "AC POWER".to_string(),
                };
                fb.draw_str_px(208, 48, &bat_str, t.green, None);
                if let Some(p) = self.sys_stats.battery_pct {
                    fb.draw_blocks(208, 59, 14, p as f32 / 100.0, 5, 5, t.green, t.border);
                }
                fb.draw_str_px(208, 76, "SESSION", t.dim, None);
                fb.draw_str_px(208, 86, &format_hms(self.sys_stats.session_secs), t.fg, None);
                fb.draw_str_px(208, 102, "PROJECT", t.dim, None);
                fb.draw_str_px(
                    208,
                    112,
                    &format_hms(project.playtime_secs + self.sys_stats.session_secs),
                    t.cyan,
                    None,
                );
            }
        }
    }

    fn render_project_name_edit(&self, fb: &mut Framebuffer, t: &Theme) {
        self.draw_split_pane(fb, 20, 44, 280, 128, t);
        fb.draw_str_px(30, 52, "RENAME SONG", t.accent, None);
        fb.fill_rect(30, 62, 260, 1, t.border);

        // Large spaced character slots
        let start_x = 36usize;
        let slot_y = 94usize;
        for i in 0..12usize {
            let sx = start_x + i * 20;
            let is_cur = i == self.name_editor.cursor;
            let ch = self.name_editor.chars.get(i).copied().unwrap_or(' ');
            fb.fill_rect(sx, slot_y, 16, 18, if is_cur { t.accent } else { t.bg });
            fb.draw_rect_outline(sx, slot_y, 16, 18, if is_cur { t.accent } else { t.border });
            if ch != ' ' {
                fb.draw_char_px(
                    sx + 5,
                    slot_y + 5,
                    ch,
                    if is_cur { t.on_accent } else { t.fg },
                    None,
                );
            }
            if is_cur {
                fb.draw_str_px(sx + 5, slot_y - 11, "+", t.accent, None);
                fb.draw_str_px(sx + 5, slot_y + 22, "-", t.accent, None);
            }
        }

        fb.draw_str_px(30, 146, &self.hint("↑↓:CHAR  ←→:MOVE  {A}:DEL"), t.dim, None);
        fb.draw_str_px(30, 157, &self.hint("{E}:CONFIRM   {O}:CANCEL"), t.green, None);
    }

    fn render_theme_view(&self, fb: &mut Framebuffer, t: &Theme) {
        fb.draw_str_px(8, 25, &self.hint("THEME VIEW  ({O}:BACK)"), t.cyan, None);
        fb.fill_rect(6, 34, 194, 1, t.border);

        // Row 0: Preset
        let cur0 = self.theme_editor.cursor == 0;
        fb.draw_str_px(10, 40, "PRESET", t.dim, None);
        fb.draw_str_px(
            62,
            40,
            &format!("< {} >", self.theme_id.name()),
            if cur0 { t.on_accent } else { t.accent },
            if cur0 { Some(t.accent) } else { None },
        );

        let slots: [(usize, &str, Color); 7] = [
            (1, "BG", t.bg),
            (2, "PANEL", t.panel),
            (3, "TEXT", t.fg),
            (4, "ACCENT", t.accent),
            (5, "CYAN", t.cyan),
            (6, "GREEN", t.green),
            (7, "FX", t.pink),
        ];
        for (idx, name, col) in slots {
            let py = 46 + idx * 16;
            let is_row = self.theme_editor.cursor == idx;
            fb.draw_str_px(10, py, name, if is_row { t.fg } else { t.dim }, None);
            fb.fill_rect(52, py, 10, 8, col);
            fb.draw_rect_outline(52, py, 10, 8, t.border_hi);

            let vals = [("R", col.0, 68), ("G", col.1, 106), ("B", col.2, 144)];
            for (ci, (ch_lbl, v, vx)) in vals.iter().enumerate() {
                let is_ch = is_row && self.theme_editor.channel == ci;
                fb.draw_str_px(
                    *vx,
                    py,
                    &format!("{}{:02X}", ch_lbl, v),
                    if is_ch { t.on_accent } else { t.fg },
                    if is_ch { Some(t.accent) } else { None },
                );
            }
        }

        let cur8 = self.theme_editor.cursor == 8;
        fb.draw_str_px(
            10,
            180,
            "[RESET TO PRESET]",
            if cur8 { t.on_accent } else { t.red },
            if cur8 { Some(t.accent) } else { None },
        );

        // Right Split Pane: Live RGB bars & palette swatches
        self.draw_split_pane(fb, 206, 25, 108, PANE_H, t);
        fb.draw_str_px(212, 31, "LIVE PREVIEW", t.accent, None);
        fb.fill_rect(212, 41, 96, 1, t.border);

        let active_col = match self.theme_editor.cursor {
            1 => t.bg,
            2 => t.panel,
            3 => t.fg,
            4 => t.accent,
            5 => t.cyan,
            6 => t.green,
            7 => t.pink,
            _ => t.accent,
        };
        fb.fill_rect(212, 48, 96, 22, active_col);
        fb.draw_rect_outline(212, 48, 96, 22, t.border_hi);

        fb.draw_str_px(212, 78, &format!("R {:03}", active_col.0), t.dim, None);
        fb.draw_blocks(246, 79, 10, active_col.0 as f32 / 255.0, 5, 5, t.red, t.border);
        fb.draw_str_px(212, 91, &format!("G {:03}", active_col.1), t.dim, None);
        fb.draw_blocks(246, 92, 10, active_col.1 as f32 / 255.0, 5, 5, t.green, t.border);
        fb.draw_str_px(212, 104, &format!("B {:03}", active_col.2), t.dim, None);
        fb.draw_blocks(246, 105, 10, active_col.2 as f32 / 255.0, 5, 5, t.cyan, t.border);

        fb.fill_rect(212, 120, 96, 1, t.border);
        fb.draw_str_px(212, 127, "C-4 78 03", t.fg, None);
        fb.draw_str_px(212, 138, "AKA 68  PRE 38", t.pink, None);
        fb.draw_str_px(212, 152, "←→: R/G/B", t.dim, None);
        fb.draw_str_px(212, 163, &self.hint("{E}+{D}: TUNE"), t.dim, None);
    }

    fn render_render_view(&self, fb: &mut Framebuffer, project: &Project, t: &Theme) {
        fb.draw_str_px(8, 25, &self.hint("RENDER VIEW  ({O}:BACK)"), t.cyan, None);
        fb.fill_rect(6, 34, 190, 1, t.border);

        let secs = self.render_cfg.bars as f32 * 4.0 * 60.0 / project.bpm.max(40.0);
        let items: [(usize, &str, String); 3] = [
            (0, "MODE", self.render_cfg.mode.name().to_string()),
            (1, "LENGTH", format!("{:02} BARS ({:.1}S)", self.render_cfg.bars, secs)),
            (
                2,
                "ACTION",
                if self.render_cfg.progress.is_some() { "[CANCEL RENDER]" } else { "[START RENDER]" }
                    .to_string(),
            ),
        ];
        for (idx, lbl, val) in items {
            let py = 46 + idx * 22;
            let is_cur = self.render_cfg.cursor == idx;
            fb.draw_str_px(10, py, lbl, t.dim, None);
            fb.draw_str_px(
                62,
                py,
                &val,
                if is_cur {
                    t.on_accent
                } else if idx == 2 {
                    t.green
                } else {
                    t.fg
                },
                if is_cur { Some(t.accent) } else { None },
            );
        }

        if let Some(p) = self.render_cfg.progress {
            fb.draw_str_px(10, 110, &format!("RENDERING {:3.0}%", p * 100.0), t.green, None);
            fb.draw_blocks(100, 111, 15, p, 5, 5, t.green, t.border);
        }
        if let Some(ref last) = self.render_cfg.last_export {
            fb.fill_rect(6, 128, 190, 1, t.border);
            fb.draw_str_px(10, 136, "LAST EXPORT:", t.dim, None);
            let short: String = last.chars().take(30).collect();
            fb.draw_str_px(10, 148, &short, t.green, None);
        }

        // Right Split Pane: Output & Active Stems summary
        self.draw_split_pane(fb, 202, 25, 112, PANE_H, t);
        fb.draw_str_px(208, 31, "EXPORT TARGET", t.accent, None);
        fb.fill_rect(208, 41, 100, 1, t.border);

        let target_lbl = match self.render_cfg.mode {
            RenderMode::StereoMix => format!("{}_MIX.WAV", &project.name.chars().take(8).collect::<String>()),
            RenderMode::Stems => format!("{}_STEMS/", &project.name.chars().take(8).collect::<String>()),
        };
        fb.draw_str_px(208, 48, &target_lbl, t.fg, None);
        fb.draw_str_px(208, 62, "44.1KHZ 16-BIT", t.dim, None);
        fb.draw_str_px(208, 72, "STEREO PCM WAV", t.dim, None);

        fb.fill_rect(208, 88, 100, 1, t.border);
        fb.draw_str_px(208, 95, "ACTIVE TRACKS", t.dim, None);
        for tr in 0..TRACK_COUNT {
            let active = project.song.iter().any(|row| row[tr] != EMPTY_U8);
            let tx = 208 + (tr % 4) * 24;
            let ty = 108 + (tr / 4) * 14;
            fb.draw_str_px(
                tx,
                ty,
                &format!("T{}", tr + 1),
                if active { t.on_accent } else { t.faint },
                if active { Some(t.green) } else { None },
            );
        }
    }

    fn render_time_stats(&self, fb: &mut Framebuffer, project: &Project, t: &Theme) {
        fb.draw_str_px(8, 25, &self.hint("TIME & POWER STATS  ({O}:BACK)"), t.cyan, None);
        fb.fill_rect(6, 34, 190, 1, t.border);

        // Battery block
        fb.draw_str_px(10, 44, "BATTERY", t.dim, None);
        let bat_txt = match self.sys_stats.battery_pct {
            Some(p) => format!("{:3}%  {}", p, self.sys_stats.battery_status),
            None => self.sys_stats.battery_status.clone(),
        };
        fb.draw_str_px(10, 56, &bat_txt, t.green, None);
        let bat_frac = self.sys_stats.battery_pct.map(|p| p as f32 / 100.0).unwrap_or(1.0);
        let bat_col = if bat_frac < 0.2 { t.red } else { t.green };
        fb.draw_blocks(10, 68, 26, bat_frac, 5, 7, bat_col, t.border);

        fb.fill_rect(6, 88, 190, 1, t.border);

        // Playtime tracking
        fb.draw_str_px(10, 98, "SESSION TIME", t.dim, None);
        fb.draw_str_px(104, 98, &format_hms(self.sys_stats.session_secs), t.fg, None);

        fb.draw_str_px(10, 116, "PROJECT TOTAL", t.dim, None);
        fb.draw_str_px(
            104,
            116,
            &format_hms(project.playtime_secs + self.sys_stats.session_secs),
            t.accent,
            None,
        );

        fb.draw_str_px(10, 144, "SAVED INSIDE .DTR", t.dim, None);
        fb.draw_str_px(10, 156, "ON EVERY SAVE/BUNDLE", t.dim, None);

        // Right Split Pane: Song Footprint
        self.draw_split_pane(fb, 202, 25, 112, PANE_H, t);
        fb.draw_str_px(208, 31, "SONG METRICS", t.accent, None);
        fb.fill_rect(208, 41, 100, 1, t.border);

        let used_ch = project.chains.iter().filter(|c| !c.is_empty()).count();
        let used_ph = project.phrases.iter().filter(|p| !p.is_empty()).count();
        let used_in = project
            .instruments
            .iter()
            .filter(|i| i.kind != InstrumentKind::None)
            .count();
        let used_tb = project.tables.iter().filter(|tb| !tb.is_empty()).count();

        fb.draw_str_px(208, 50, &format!("CHAINS {:03}/255", used_ch), t.fg, None);
        fb.draw_str_px(208, 64, &format!("PHRASE {:03}/255", used_ph), t.fg, None);
        fb.draw_str_px(208, 78, &format!("INSTS  {:03}/128", used_in), t.fg, None);
        fb.draw_str_px(208, 92, &format!("TABLES {:03}/255", used_tb), t.fg, None);
        fb.draw_str_px(208, 106, &format!("WAVS   {:03}", project.samples.len()), t.green, None);

        fb.fill_rect(208, 124, 100, 1, t.border);
        fb.draw_str_px(208, 132, "ROLLER FX RAM", t.dim, None);
        let mb = self.sys_stats.roller_ram_kb as f32 / 1024.0;
        fb.draw_str_px(208, 144, &format!("{:.1} MB / 512M", mb), t.cyan, None);
    }

    // --- Full-Screen Themed Modals ---

    fn render_fx_picker(&self, fb: &mut Framebuffer, project: &Project, t: &Theme) {
        fb.clear(t.bg);

        fb.fill_rect(0, 0, FB_W, 19, t.panel);
        fb.fill_rect(0, 19, FB_W, 1, t.border);
        fb.draw_str_px(7, 6, "FX PICKER", t.on_accent, Some(t.accent));
        fb.fill_rect(68, 6, 1, 8, t.border_hi);

        let inst_kind = self.picker_inst_kind(project);
        let ctx_label = match (self.fx_picker.in_table, self.fx_picker.resolved_inst, inst_kind) {
            (true, Some(id), Some(kind)) => format!(
                "TBL {:02X} FX{} | I{:02X} {}",
                self.table_id,
                self.fx_picker.fx_index + 1,
                id,
                kind.name()
            ),
            (true, _, _) => format!("TBL {:02X} FX{} | ANY INST", self.table_id, self.fx_picker.fx_index + 1),
            (false, Some(id), Some(kind)) => format!(
                "PHR {:02X} FX{} | I{:02X} {}",
                self.phrase_id,
                self.fx_picker.fx_index + 1,
                id,
                kind.name()
            ),
            (false, _, _) => format!("PHR {:02X} FX{} | ANY INST", self.phrase_id, self.fx_picker.fx_index + 1),
        };
        let ctx_color = match inst_kind {
            Some(InstrumentKind::Sampler) => t.green,
            Some(
                InstrumentKind::Macrosynth | InstrumentKind::Wavsynth | InstrumentKind::Chiptune,
            ) => t.accent,
            Some(InstrumentKind::None) => t.red,
            None => t.dim,
        };
        fb.draw_str_px(76, 6, &ctx_label, ctx_color, None);

        const COL_X: [usize; 6] = [1, 10, 19, 28, 37, 45];
        let cat_colors = [t.cyan, t.green, t.accent, t.pink, t.orange, t.red];

        for (ci, &cat) in FxCategory::ALL.iter().enumerate() {
            let cx = COL_X[ci];
            let px_col = cx * 6;
            let is_active_col = ci == self.fx_picker.cat_idx;

            if is_active_col {
                let col_px = px_col.saturating_sub(5);
                fb.fill_rect(col_px, 20, 48, 178, t.row_alt);
                fb.fill_rect(col_px, 32, 48, 1, cat_colors[ci]);
            }

            fb.draw_str_px(
                px_col,
                23,
                cat.short_title(),
                if is_active_col { cat_colors[ci] } else { t.dim },
                None,
            );

            let cmds = FxCmd::in_category(cat);
            for (ri, &cmd) in cmds.iter().enumerate() {
                let py = 36 + ri * 9;
                if py + 8 > 196 {
                    break;
                }
                let avail = cmd.check_available(inst_kind, self.fx_picker.in_table).is_ok();
                let is_cur = is_active_col && ri == self.fx_picker.row_idx;
                let is_orig = cmd == self.fx_picker.original_cmd && cmd != FxCmd::None;

                let (fg, bg) = if is_cur {
                    if avail {
                        (t.on_accent, Some(t.accent))
                    } else {
                        (t.disq_fg, Some(t.disq_bg))
                    }
                } else if !avail {
                    (t.faint, None)
                } else if is_orig {
                    (t.green, None)
                } else {
                    (t.fg, None)
                };

                if is_cur {
                    let marker = if avail { ">" } else { "X" };
                    fb.draw_str_px(
                        px_col.saturating_sub(6),
                        py,
                        marker,
                        if avail { cat_colors[ci] } else { t.red },
                        None,
                    );
                } else if is_orig {
                    fb.draw_str_px(px_col.saturating_sub(6), py, "*", t.green, None);
                }
                fb.draw_str_px(px_col, py, cmd.code(), fg, bg);
            }
        }

        fb.fill_rect(0, 198, FB_W, 1, t.border);
        fb.fill_rect(0, 199, FB_W, 41, t.panel);

        let selected = self.picker_selected_cmd();
        let cat = selected.category();
        let avail = selected.check_available(inst_kind, self.fx_picker.in_table);

        fb.draw_str_px(
            7,
            204,
            selected.code(),
            if avail.is_ok() { cat_colors[self.fx_picker.cat_idx] } else { t.red },
            None,
        );
        fb.draw_str_px(34, 204, cat.full_title(), t.dim, None);

        match avail {
            Ok(()) => {
                let tag = if selected == FxCmd::None {
                    "[CLEAR SLOT]".to_string()
                } else {
                    format!("[OK  DEF:{:02X}]", selected.default_val())
                };
                let tx = FB_W.saturating_sub(7 + tag.len() * 6);
                fb.draw_str_px(tx, 204, &tag, t.green, None);
            }
            Err(reason) => {
                let tag = format!("[DISABLED: {}]", reason);
                let tx = FB_W.saturating_sub(7 + tag.len() * 6);
                fb.draw_str_px(tx, 204, &tag, t.red, None);
            }
        }

        fb.draw_str_px(7, 216, selected.help(), if avail.is_ok() { t.fg } else { t.dim }, None);
        fb.draw_str_px(7, 229, &self.hint("HOLD {E}+{D}:SELECT  RELEASE {E}:APPLY  {O}:CLEAR"), t.dim, None);
    }

    fn render_sample_browser(&self, fb: &mut Framebuffer, t: &Theme) {
        fb.clear(t.bg);

        let is_proj = self.sample_browser.mode == BrowserMode::Project;
        fb.fill_rect(0, 0, FB_W, 19, t.panel);
        fb.fill_rect(0, 19, FB_W, 1, t.border);
        fb.draw_str_px(
            7,
            6,
            if is_proj { "PROJECTS" } else { "SAMPLES" },
            t.on_accent,
            Some(t.accent),
        );
        fb.fill_rect(60, 6, 1, 8, t.border_hi);
        if !is_proj {
            fb.draw_str_px(67, 6, &format!("I{:02X}", self.sample_browser.target_inst), t.accent, None);
        }

        let dir_str = self.sample_browser.dir.to_string_lossy();
        let max_chars = 33usize;
        let display_dir = if dir_str.len() > max_chars {
            format!("...{}", &dir_str[dir_str.len() - (max_chars - 3)..])
        } else {
            dir_str.into_owned()
        };
        fb.draw_str_px(if is_proj { 67 } else { 92 }, 6, &display_dir, t.dim, None);

        const VISIBLE: usize = 16;
        if let Some(ref err) = self.sample_browser.error {
            fb.draw_str_px(12, 40, err, t.red, None);
        } else if self.sample_browser.entries.is_empty() {
            fb.draw_str_px(12, 40, "EMPTY DIRECTORY", t.dim, None);
        } else {
            let total = self.sample_browser.entries.len();
            let has_wav = self.sample_browser.entries.iter().any(|e| !e.is_dir);

            for i in 0..VISIBLE {
                let idx = self.sample_browser.scroll + i;
                if idx >= total {
                    break;
                }
                let ent = &self.sample_browser.entries[idx];
                let py = 26 + i * 10;
                let is_cur = idx == self.sample_browser.cursor;

                if is_cur {
                    fb.fill_rect(6, py.saturating_sub(1), FB_W - 18, 9, t.accent);
                } else if i % 4 == 0 {
                    fb.fill_rect(6, py.saturating_sub(1), FB_W - 18, 9, t.row_alt);
                }

                let badge = if ent.is_parent {
                    "UP "
                } else if ent.is_dir {
                    "DIR"
                } else if is_proj {
                    "DTR"
                } else {
                    "WAV"
                };
                let badge_col = if is_cur {
                    t.on_accent
                } else if ent.is_dir {
                    t.accent
                } else {
                    t.green
                };
                fb.draw_str_px(10, py, badge, badge_col, None);

                let max_name = 34usize;
                let short_name: String = if ent.name.len() > max_name {
                    format!("{}...", &ent.name[..max_name - 3])
                } else {
                    ent.name.clone()
                };
                fb.draw_str_px(34, py, &short_name, if is_cur { t.on_accent } else { t.fg }, None);

                if !ent.is_dir {
                    let sz = if ent.size_bytes >= 1024 * 1024 {
                        format!("{:.1}M", ent.size_bytes as f64 / (1024.0 * 1024.0))
                    } else {
                        format!("{}K", (ent.size_bytes / 1024).max(1))
                    };
                    let sx = FB_W.saturating_sub(14 + sz.len() * 6);
                    fb.draw_str_px(sx, py, &sz, if is_cur { t.on_accent } else { t.dim }, None);
                }
            }

            if !has_wav {
                let empty_msg = if is_proj {
                    "NO .DTR PROJECTS HERE - ENTER A DIR"
                } else {
                    "NO .WAV FILES HERE - ENTER A DIR"
                };
                fb.draw_str_px(10, 188, empty_msg, t.dim, None);
            }

            if total > VISIBLE {
                let track_y = 26usize;
                let track_h = 160usize;
                fb.fill_rect(FB_W - 8, track_y, 2, track_h, t.border);
                let thumb_h = ((VISIBLE * track_h) / total).max(12);
                let max_scroll = total - VISIBLE;
                let thumb_y =
                    track_y + (self.sample_browser.scroll * (track_h - thumb_h)) / max_scroll.max(1);
                fb.fill_rect(FB_W - 8, thumb_y, 2, thumb_h, t.accent);
            }
        }

        fb.fill_rect(0, 198, FB_W, 1, t.border);
        fb.fill_rect(0, 199, FB_W, 41, t.panel);

        if let Some(ent) = self.sample_browser.selected() {
            let kind_lbl = if ent.is_parent {
                "PARENT FOLDER"
            } else if ent.is_dir {
                "FOLDER ({E}/→ TO OPEN)"
            } else if is_proj {
                "PROJECT FILE (PRESS {E} TO LOAD)"
            } else {
                "WAV SAMPLE (→/{A}:PREVIEW  {E}:LOAD)"
            };
            fb.draw_str_px(7, 204, &self.hint(kind_lbl), if ent.is_dir { t.accent } else { t.green }, None);
            let short: String = ent.name.chars().take(50).collect();
            fb.draw_str_px(7, 215, &short, t.fg, None);
        }
        fb.draw_str_px(7, 228, &self.hint(if is_proj {
            "↑↓:MOVE  ←:UP  {E}:LOAD  {O}:BACK"
        } else {
            "↑↓:MOVE  ←:UP  →/{A}:PLAY  {E}:LOAD  {O}:BACK"
        }), t.dim, None);
    }
}
