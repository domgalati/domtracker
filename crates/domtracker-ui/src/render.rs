//! Direction B Renderer — Horizontal Tab Deck + Split Lookahead + Switchable Hardware Themes.

use braids_sys::SHAPE_NAMES;
use domtracker_core::fx::{FxCategory, FxCmd};
use domtracker_core::model::{
    format_note, Instrument, InstrumentKind, Project, SampleBuffer, CHAIN_STEPS, EMPTY_U8,
    INSTRUMENT_COUNT, PHRASE_STEPS, SONG_ROWS, TABLE_STEPS, TRACK_COUNT,
};
use domtracker_core::sequencer::{PlayMode, TrackPlayhead};
use domtracker_dsp::engine::SCOPE_LEN;
use domtracker_dsp::wavsynth::WAVSYNTH_SHAPES;

use crate::framebuffer::{Color, Framebuffer, Theme, FB_W};
use crate::state::{Screen, UiState};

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
        let t = self.theme_id.palette();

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
        self.render_header(fb, project, play_mode, scope, &t);

        // 2. Main Split Workspace (y = 21..207)
        match self.screen {
            Screen::Song => self.render_song(fb, project, playheads, peaks, &t),
            Screen::Chain => self.render_chain(fb, project, playheads, &t),
            Screen::Phrase => self.render_phrase(fb, project, playheads, &t),
            Screen::Instrument => self.render_instrument(fb, project, &t),
            Screen::Table => self.render_table(fb, project, &t),
            Screen::Groove => self.render_groove(fb, project, &t),
            Screen::Mixer => self.render_mixer(fb, project, peaks, &t),
            Screen::Project => self.render_project(fb, project, &t),
        }

        // 3. Crisp Single-Line Context / Status Strip (y = 208..219)
        fb.fill_rect(0, 208, FB_W, 1, t.border);
        fb.fill_rect(0, 209, FB_W, 11, t.bg);
        if self.status_ttl > 0 {
            fb.draw_str_px(7, 211, &self.status_msg, t.accent, None);
        } else {
            let help = self.context_help(project);
            fb.draw_str_px(7, 211, &help, t.dim, None);
        }

        // 4. Direction B Horizontal Tab Deck (y = 220..240)
        self.render_tab_bar(fb, &t);
    }

    fn render_header(
        &self,
        fb: &mut Framebuffer,
        project: &Project,
        play_mode: PlayMode,
        scope: &[f32; SCOPE_LEN],
        t: &Theme,
    ) {
        fb.fill_rect(0, 0, FB_W, 20, t.panel);
        fb.blend_line_v(0, 10, 10, t.faint, 90);
        for x in 0..FB_W {
            fb.blend_pixel(x, 10, t.faint, 80);
        }

        // Continuous full-width oscilloscope waveform behind all header text
        let mut prev_y: usize = 10;
        for x in 0..FB_W {
            let pos = (x as f32 * (SCOPE_LEN - 1) as f32) / (FB_W - 1) as f32;
            let i0 = pos.floor() as usize;
            let i1 = (i0 + 1).min(SCOPE_LEN - 1);
            let frac = pos - i0 as f32;
            let s = ((scope[i0] * (1.0 - frac) + scope[i1] * frac) * 1.45).clamp(-1.0, 1.0);
            let y = (10.0 - s * 8.5).clamp(1.0, 18.0).round() as usize;
            if y != 10 {
                fb.blend_line_v(x, 10, y, t.wave_fill, 95);
            }
            if x > 0 {
                fb.blend_line_v(x, prev_y, y, t.wave_trace, 155);
            } else {
                fb.blend_pixel(x, y, t.wave_trace, 155);
            }
            prev_y = y;
        }
        fb.fill_rect(0, 20, FB_W, 1, t.border);

        // Left: Solid accent screen badge + optional hex ID + project filename
        let badge = match self.screen {
            Screen::Song => "SONG",
            Screen::Chain => "CHN",
            Screen::Phrase => "PHR",
            Screen::Instrument => "INST",
            Screen::Table => "TBL",
            Screen::Groove => "GRV",
            Screen::Mixer => "MIX",
            Screen::Project => "PROJ",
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

        fb.fill_rect(x_cur, 6, 1, 8, t.border_hi);
        x_cur += 6;
        fb.draw_str_px(x_cur, 6, &project.name, t.fg, None);

        // Right: symmetric 7px margin transport + BPM cluster
        let (play_tag, play_col, is_playing) = match play_mode {
            PlayMode::Stopped => ("STOP", t.dim, false),
            PlayMode::Song => ("PLAY", t.green, true),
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

    fn render_tab_bar(&self, fb: &mut Framebuffer, t: &Theme) {
        fb.fill_rect(0, 219, FB_W, 1, t.border);
        fb.fill_rect(0, 220, FB_W, 20, t.panel);

        const TABS: [(&str, Screen); 8] = [
            ("PRJ", Screen::Project),
            ("SNG", Screen::Song),
            ("CHN", Screen::Chain),
            ("PHR", Screen::Phrase),
            ("INS", Screen::Instrument),
            ("TBL", Screen::Table),
            ("GRV", Screen::Groove),
            ("MIX", Screen::Mixer),
        ];

        for (i, &(label, scr)) in TABS.iter().enumerate() {
            let tx = 8 + i * 39;
            if self.screen == scr {
                fb.fill_rect(tx - 3, 223, 24, 13, t.accent);
                fb.draw_str_px(tx, 226, label, t.on_accent, None);
            } else {
                fb.draw_str_px(tx, 226, label, t.dim, None);
            }
        }
    }

    fn context_help(&self, project: &Project) -> String {
        match self.screen {
            Screen::Phrase => {
                let row = project.phrases[self.phrase_id as usize].rows[self.phrase_row];
                if self.phrase_col >= 3 {
                    let fi = (self.phrase_col - 3) / 2;
                    if row.fx[fi].cmd == FxCmd::None && matches!(self.phrase_col, 3 | 5 | 7) {
                        return "HOLD Z/A: OPEN FX PICKER (66 COMMANDS)".to_string();
                    }
                    return row.fx[fi].cmd.help().to_string();
                }
                if row.instrument != EMPTY_U8 && (row.instrument as usize) < INSTRUMENT_COUNT {
                    let inst = &project.instruments[row.instrument as usize];
                    return format!("I{:02X} {} {}", row.instrument, inst.kind.name(), inst.name);
                }
                "Z+DPAD:EDIT  HOLD Z ON FX:PICKER  SHIFT+LT/RT:TABS".to_string()
            }
            Screen::Instrument => {
                let inst = &project.instruments[self.inst_id as usize];
                match inst.kind {
                    InstrumentKind::Macrosynth => format!(
                        "BRAIDS {:02X}: {}   (R1/CTRL: AUDITION)",
                        inst.shape,
                        SHAPE_NAMES[(inst.shape as usize) % SHAPE_NAMES.len()]
                    ),
                    InstrumentKind::Sampler => {
                        if self.inst_row == 1 {
                            "PRESS Z/A: BROWSE .WAV SAMPLES  (R1: AUDITION)".to_string()
                        } else {
                            format!(
                                "BEAT SYNC: {} ({} LINES)  SLICES: {}",
                                inst.beat_sync.name(),
                                inst.sync_lines,
                                inst.slices
                            )
                        }
                    }
                    _ => "LT/RT:SWITCH INST  Z+DPAD:EDIT  R1:AUDITION".to_string(),
                }
            }
            Screen::Mixer => "Z+DPAD:LEVEL  X/B:MUTE  SHIFT+X:SOLO".to_string(),
            Screen::Project => "Z+LT/RT:CHANGE BPM / THEME  Z:RUN ACTION".to_string(),
            _ => "SHIFT+LT/RT:TABS  Z+DPAD:EDIT  X+Z:CLR  SPC:PLAY".to_string(),
        }
    }

    // --- Shared Lookahead Helpers ---

    fn draw_split_pane(&self, fb: &mut Framebuffer, x: usize, y: usize, w: usize, h: usize, t: &Theme) {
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
            let py = 40 + i * 10;
            if i % 4 == 0 {
                fb.fill_rect(6, py.saturating_sub(1), 212, 9, t.row_alt);
            }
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
                let (fg, bg) = if is_cur {
                    (t.on_accent, Some(t.accent))
                } else if is_play {
                    (t.green, None)
                } else if c == EMPTY_U8 {
                    (t.faint, None)
                } else {
                    (t.fg, None)
                };
                if is_play && !is_cur {
                    fb.draw_str_px(tx.saturating_sub(6), py, ">", t.green, None);
                }
                fb.draw_str_px(tx, py, &txt, fg, bg);
            }
        }

        // Right Split Lookahead Pane (x=224..314, y=25..204): previews highlighted Chain!
        self.draw_split_pane(fb, 224, 25, 90, 179, t);
        let cur_chain = project.song[self.song_row][self.song_track];
        if cur_chain == EMPTY_U8 {
            fb.draw_str_px(230, 31, "EMPTY CELL", t.dim, None);
            fb.fill_rect(230, 41, 78, 1, t.border);
            fb.draw_str_px(230, 48, "TAP Z TO", t.dim, None);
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
            let py = 40 + r * 10;
            if r % 4 == 0 {
                fb.fill_rect(6, py.saturating_sub(1), 120, 9, t.row_alt);
            }
            let row = chain.rows[r];
            let playing = playheads
                .iter()
                .any(|p| p.active && p.chain == self.chain_id && p.chain_row == r);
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
            fb.draw_str_px(
                32,
                py,
                &ph_txt,
                if cur_p { t.on_accent } else if row.phrase == EMPTY_U8 { t.faint } else { t.fg },
                if cur_p { Some(t.accent) } else { None },
            );
            fb.draw_str_px(
                62,
                py,
                &tr_txt,
                if cur_t { t.on_accent } else { t.cyan },
                if cur_t { Some(t.accent) } else { None },
            );
        }

        // Right Split Lookahead: live Phrase preview for highlighted chain row!
        self.draw_split_pane(fb, 140, 25, 174, 179, t);
        let ph_id = chain.rows[self.chain_row].phrase;
        if ph_id == EMPTY_U8 {
            fb.draw_str_px(148, 31, "NO PHRASE", t.dim, None);
            fb.fill_rect(148, 41, 158, 1, t.border);
            fb.draw_str_px(148, 50, "TAP Z TO ASSIGN", t.dim, None);
        } else {
            fb.draw_str_px(148, 31, &format!("PHRASE {:02X} PREVIEW", ph_id), t.accent, None);
            fb.fill_rect(148, 41, 158, 1, t.border);
            let ph = &project.phrases[ph_id as usize];
            for r in 0..16 {
                let py = 45 + r * 9;
                if py + 8 > 200 {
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
            let py = 40 + r * 10;
            if r % 4 == 0 {
                fb.fill_rect(6, py.saturating_sub(1), 212, 9, t.row_alt);
            }
            let row = ph.rows[r];
            let playing = playheads
                .iter()
                .any(|p| p.active && p.phrase == self.phrase_id && p.phrase_row == r);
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
                fb.draw_str_px(
                    *px,
                    py,
                    text,
                    if is_cur { t.on_accent } else { *base_fg },
                    if is_cur { Some(t.accent) } else { None },
                );
            }
        }

        // Right Split Lookahead Pane (x=224..314, y=25..204): Instrument + Waveform/Env + FX card
        self.draw_split_pane(fb, 224, 25, 90, 179, t);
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
                InstrumentKind::None => {
                    fb.draw_str_px(230, 46, "EMPTY SLOT", t.dim, None);
                }
            }
        } else {
            fb.draw_str_px(230, 31, "NO INST", t.dim, None);
            fb.fill_rect(230, 41, 78, 1, t.border);
        }

        // Bottom half of Lookahead Pane: active row's FX badges!
        fb.fill_rect(230, 128, 78, 1, t.border);
        fb.draw_str_px(230, 134, "ROW FX", t.dim, None);
        let cur_row = ph.rows[self.phrase_row];
        let mut fy = 146usize;
        for (fi, fx) in cur_row.fx.iter().enumerate() {
            let txt = if fx.is_empty() {
                format!("{} --- --", fi + 1)
            } else {
                format!("{} {} {:02X}", fi + 1, fx.cmd.code(), fx.val)
            };
            let is_sel = self.phrase_col >= 3 && (self.phrase_col - 3) / 2 == fi;
            fb.draw_str_px(
                230,
                fy,
                &txt,
                if is_sel { t.accent } else if fx.is_empty() { t.faint } else { t.pink },
                None,
            );
            fy += 11;
        }
        fb.draw_str_px(230, 186, "HOLD Z:FX", t.dim, None);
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
            rows.push(("SAMPLE", format!("{} [Z]", sname)));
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
                _ => ("SHAPE", "--".to_string()),
            });
            rows.push(("TIMBRE", format!("{:02X}", inst.timbre)));
            rows.push(("COLOR", format!("{:02X}", inst.color)));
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

        fb.draw_str_px(
            8,
            26,
            &format!("I{:02X}  {}", self.inst_id, inst.name),
            t.dim,
            None,
        );
        fb.fill_rect(6, 35, 184, 1, t.border);

        for (i, (label, val)) in rows.iter().enumerate() {
            let py = 38 + i * 10;
            let is_cur = i == self.inst_row;
            fb.draw_str_px(8, py, label, t.dim, None);
            let val_fg = if is_cur {
                t.on_accent
            } else if inst.kind == InstrumentKind::Sampler && i == 1 {
                t.green
            } else {
                t.fg
            };
            fb.draw_str_px(
                68,
                py,
                val,
                val_fg,
                if is_cur { Some(t.accent) } else { None },
            );
        }

        // Wider Right Split Lookahead Pane (x=198..314, y=25..204): Waveform / Synth Visualizer!
        self.draw_split_pane(fb, 198, 25, 116, 179, t);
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
                    fb.draw_str_px(205, 68, "PRESS Z ON", t.dim, None);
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
                fb.draw_str_px(205, 184, "R1:AUDITION", t.dim, None);
            }
            InstrumentKind::None => {
                fb.draw_str_px(205, 31, "EMPTY SLOT", t.dim, None);
                fb.fill_rect(205, 41, 102, 1, t.border);
                fb.draw_str_px(205, 50, "HOLD Z+RT ON", t.dim, None);
                fb.draw_str_px(205, 60, "TYPE TO PICK", t.dim, None);
                fb.draw_str_px(205, 74, "- MACROSYN", t.accent, None);
                fb.draw_str_px(205, 84, "- WAVSYNTH", t.cyan, None);
                fb.draw_str_px(205, 94, "- SAMPLER", t.green, None);
            }
        }
    }

    fn render_table(&self, fb: &mut Framebuffer, project: &Project, t: &Theme) {
        fb.draw_str_px(8, 26, "ST TRN VL FX1    FX2    FX3", t.dim, None);
        fb.fill_rect(6, 36, 212, 1, t.border);
        let tbl = &project.tables[self.table_id as usize];
        for r in 0..TABLE_STEPS {
            let py = 40 + r * 10;
            if r % 4 == 0 {
                fb.fill_rect(6, py.saturating_sub(1), 212, 9, t.row_alt);
            }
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
                fb.draw_str_px(
                    *px,
                    py,
                    text,
                    if is_cur { t.on_accent } else { *base_fg },
                    if is_cur { Some(t.accent) } else { None },
                );
            }
        }

        self.draw_split_pane(fb, 224, 25, 90, 179, t);
        fb.draw_str_px(230, 31, &format!("TABLE {:02X}", self.table_id), t.accent, None);
        fb.fill_rect(230, 41, 78, 1, t.border);
        fb.draw_str_px(230, 48, "16 STEPS", t.fg, None);
        fb.draw_str_px(230, 58, "RUNS PER", t.dim, None);
        fb.draw_str_px(230, 68, "TICK DIV", t.dim, None);
        fb.draw_str_px(230, 86, "HOLD Z ON", t.cyan, None);
        fb.draw_str_px(230, 96, "FX FOR", t.cyan, None);
        fb.draw_str_px(230, 106, "PICKER", t.cyan, None);
    }

    fn render_groove(&self, fb: &mut Framebuffer, project: &Project, t: &Theme) {
        fb.draw_str_px(8, 26, "ST  TICKS  SWING BAR", t.dim, None);
        fb.fill_rect(6, 36, 180, 1, t.border);
        let g = &project.grooves[self.groove_id as usize];
        for r in 0..16 {
            let py = 40 + r * 10;
            let is_cur = r == self.groove_row;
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
        self.draw_split_pane(fb, 198, 25, 116, 179, t);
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
                let by = 160 - b * 7;
                let col = if b < pk_blocks {
                    if b >= 13 { t.red } else { t.green }
                } else if b < vol_blocks {
                    if project.mixer.track_muted[tr] { t.faint } else { t.cyan }
                } else {
                    t.panel
                };
                fb.fill_rect(bx, by, 14, 5, col);
            }

            fb.draw_str_px(
                bx + 1,
                174,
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
            fb.draw_str_px(bx + 1, 186, &format!("{}{}", tr + 1, flag), fcol, None);
        }

        // Right Split Pane: Master + Send FX Controls
        self.draw_split_pane(fb, 208, 25, 106, 179, t);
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
            let py = 48 + i * 24;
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
        fb.draw_str_px(8, 26, "PROJECT SETTINGS", t.dim, None);
        fb.fill_rect(6, 36, 200, 1, t.border);
        let items = [
            ("BPM", format!("{:3.0}", project.bpm)),
            ("THEME", format!("{} (Z+LT/RT)", self.theme_id.name())),
            ("SAVE", "WRITE domtracker.dtr".to_string()),
            ("LOAD", "LOAD  domtracker.dtr".to_string()),
            ("DEMO", "RESET BUILT-IN DEMO".to_string()),
            ("ENGINE", "BRAIDS + ROLLER + SYNC".to_string()),
        ];
        for (i, (k, v)) in items.iter().enumerate() {
            let py = 46 + i * 20;
            let is_cur = self.project_row == i;
            fb.draw_str_px(10, py, k, t.dim, None);
            fb.draw_str_px(
                62,
                py,
                v,
                if is_cur { t.on_accent } else { t.fg },
                if is_cur { Some(t.accent) } else { None },
            );
        }

        // Right Split Pane: Theme Swatch Preview!
        self.draw_split_pane(fb, 214, 25, 100, 179, t);
        fb.draw_str_px(220, 31, "PALETTE", t.accent, None);
        fb.fill_rect(220, 41, 88, 1, t.border);
        fb.draw_str_px(220, 48, self.theme_id.name(), t.fg, None);

        let swatches = [t.accent, t.cyan, t.green, t.pink, t.orange, t.red];
        for (i, &c) in swatches.iter().enumerate() {
            fb.fill_rect(220 + i * 14, 62, 11, 11, c);
        }

        fb.draw_str_px(220, 84, "THEMES:", t.dim, None);
        for (i, &tid) in crate::framebuffer::ThemeId::ALL.iter().enumerate() {
            let act = tid == self.theme_id;
            fb.draw_str_px(
                220,
                96 + i * 11,
                tid.name(),
                if act { t.on_accent } else { t.dim },
                if act { Some(t.accent) } else { None },
            );
        }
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
            Some(InstrumentKind::Macrosynth) | Some(InstrumentKind::Wavsynth) => t.accent,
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
        fb.draw_str_px(7, 229, "HOLD Z+DPAD:SELECT  RELEASE Z:APPLY  X:CLEAR", t.dim, None);
    }

    fn render_sample_browser(&self, fb: &mut Framebuffer, t: &Theme) {
        fb.clear(t.bg);

        fb.fill_rect(0, 0, FB_W, 19, t.panel);
        fb.fill_rect(0, 19, FB_W, 1, t.border);
        fb.draw_str_px(7, 6, "SAMPLES", t.on_accent, Some(t.accent));
        fb.fill_rect(54, 6, 1, 8, t.border_hi);
        fb.draw_str_px(61, 6, &format!("I{:02X}", self.sample_browser.target_inst), t.accent, None);

        let dir_str = self.sample_browser.dir.to_string_lossy();
        let max_chars = 35usize;
        let display_dir = if dir_str.len() > max_chars {
            format!("...{}", &dir_str[dir_str.len() - (max_chars - 3)..])
        } else {
            dir_str.into_owned()
        };
        fb.draw_str_px(86, 6, &display_dir, t.dim, None);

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
                fb.draw_str_px(10, 188, "NO .WAV FILES HERE - ENTER A DIR", t.dim, None);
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
                "FOLDER (Z/RT TO OPEN)"
            } else {
                "WAV SAMPLE (RT/R1:PREVIEW  Z:LOAD)"
            };
            fb.draw_str_px(7, 204, kind_lbl, if ent.is_dir { t.accent } else { t.green }, None);
            let short: String = ent.name.chars().take(50).collect();
            fb.draw_str_px(7, 215, &short, t.fg, None);
        }
        fb.draw_str_px(7, 228, "UP/DN:MOVE  LT:UP  RT/R1:PLAY  Z:LOAD  X:BACK", t.dim, None);
    }
}
