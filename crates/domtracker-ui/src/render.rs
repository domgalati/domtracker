//! Direction B Renderer — Split Lookahead + Switchable Hardware Themes.

use std::borrow::Cow;

use mutable_sys::{plaits_model, MACRO_NAMES};
use domtracker_core::fx::{FxCategory, FxCmd, FxSlot, OscParam};
use domtracker_core::model::{
    format_note, EnvShape, Instrument, InstrumentKind, Osc, OscWave, Project, CHAIN_STEPS, EMPTY_U8,
    PHRASE_STEPS, SONG_ROWS, TABLE_STEPS, TRACK_COUNT,
};
use domtracker_core::relink::file_name;
use domtracker_core::sequencer::{PlayMode, TrackPlayhead};
use domtracker_dsp::engine::SCOPE_LEN;
use domtracker_dsp::chip::{chip_params, CHIP_SHAPES};
use domtracker_dsp::rings::RINGS_MODELS;

use crate::edit::{ConfirmKind, CONFIRM_HOLD_MS};
use crate::opening::MISSING_LINES;
use crate::framebuffer::{Color, Framebuffer, Theme, FB_H, FB_W};
use crate::oscs::osc_summary;
use crate::loops::loops;
use crate::shapes::choice_name;
use crate::state::fx_control;
use domtracker_dsp::choices::Control;
use crate::state::{BrowserMode, InstPage, ProjectSubView, RenderMode, Screen, UiState};

/// The meter beside a setting.
pub(crate) enum Bar {
    None,
    Level(u8),
    /// Extends left or right from the middle, 0x80
    Centred(u8),
}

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
pub(crate) fn wrap(text: &str, width: usize) -> Vec<String> {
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

/// How long an export of this many bars of 4 beats is.
fn bars_secs(bars: u16, project: &Project) -> f32 {
    bars as f32 * 4.0 * 60.0 / project.bpm.max(40.0)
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

/// What an effect is called on this instrument, which is what `INST` calls the setting it changes.
fn fx_name(cmd: FxCmd, inst: Option<&Instrument>) -> Cow<'static, str> {
    let Some(inst) = inst else { return cmd.name().into() };
    let control = |which: usize| match inst.kind {
        InstrumentKind::Analog => Some(["WIDTH", "SUB"][which]),
        InstrumentKind::Rings => Some(["STRUCT", "BRIGHT"][which]),
        InstrumentKind::Chiptune => {
            chip_params(inst.shape, inst.timbre, inst.color)[which].as_ref().map(|(name, _)| *name)
        }
        _ => None,
    };
    let name = match cmd {
        FxCmd::Shp => match inst.kind {
            InstrumentKind::Analog => Some("OSC 1 WAVE"),
            InstrumentKind::Rings => Some("MODEL"),
            InstrumentKind::Chiptune => Some("CHANNEL"),
            _ => None,
        },
        FxCmd::Tmb => control(0),
        FxCmd::Clr => control(1),
        FxCmd::Tsl | FxCmd::Csl => {
            let name = control((cmd == FxCmd::Csl) as usize);
            return name.map_or(cmd.name().into(), |n| format!("{n} SLIDE").into());
        }
        _ => None,
    };
    name.unwrap_or(cmd.name()).into()
}

/// What a value picks or sets, where the number alone doesn't say.
fn fx_value(cmd: FxCmd, val: u8, inst: Option<&Instrument>) -> Option<String> {
    if let Some((param, which)) = cmd.osc_param() {
        let (mut oscs, mut fm) = (Osc::DEFAULT, [0; 2]);
        param.apply(which, val, &mut oscs, &mut fm);
        return match param {
            OscParam::Wave => Some(oscs[which].wave.name().into()),
            OscParam::Tune => Some(format!("{:+03}", oscs[which].tune)),
            OscParam::Fine => Some(format!("{:+03}", oscs[which].fine)),
            OscParam::Level | OscParam::Fm => None,
        };
    }
    let inst = inst?;
    match (cmd, inst.kind) {
        (FxCmd::Shp, InstrumentKind::Analog) => Some(OscWave::from_index(val).name().into()),
        _ => choice_name(inst, fx_control(cmd)?, val).map(Into::into),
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
        if let Some(game) = &self.game {
            let help = self.hint("{D}:MOVE  {E}:MUTE NOISE  {P}:SONG  {O}:BACK");
            game.render(fb, &help, &self.hint("{E}:START"), &self.custom_theme);
        } else {
            self.render_screen(fb, project, play_mode, playheads, peaks, scope);
        }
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
        // Some have more to say
        let h = match c.kind {
            ConfirmKind::Missing { .. } => 136,
            ConfirmKind::Notice(_) | ConfirmKind::NewerSave { .. } => 114,
            _ => 92,
        };
        self.draw_split_pane(fb, 40, 74, 240, h, t);
        fb.draw_rect_outline(40, 74, 240, h, t.accent);
        fb.draw_str_px(52, 84, c.title, t.accent, None);
        fb.fill_rect(52, 95, 216, 1, t.border);
        match &c.kind {
            ConfirmKind::Notice(lines) => {
                for (i, line) in lines.iter().take(6).enumerate() {
                    fb.draw_str_px(52, 103 + i * 11, line, t.fg, None);
                }
                fb.draw_str_px(52, 172, &self.hint("{E}:OK"), t.green, None);
            }
            ConfirmKind::Missing { lines, inst } => {
                for (i, line) in lines.iter().take(MISSING_LINES).enumerate() {
                    fb.draw_str_px(52, 103 + i * 11, line, t.fg, None);
                }
                fb.draw_str_px(52, 183, &self.hint("{E}:LOOK IN A FOLDER"), t.green, None);
                let others = if inst.is_some() { "{O}:BACK  {A}:PICK ITS WAV" } else { "{O}:SKIP" };
                fb.draw_str_px(52, 195, &self.hint(others), t.dim, None);
            }
            ConfirmKind::Searching => {
                let seen = self.search.as_ref().map_or(0, |s| s.seen());
                fb.draw_str_px(52, 103, &format!("{seen} FILES SEEN"), t.fg, None);
                fb.draw_str_px(52, 148, &self.hint("{O}:STOP"), t.dim, None);
            }
            ConfirmKind::NewerSave { copy, .. } => {
                fb.draw_str_px(52, 103, "A NEWER VERSION MADE THIS SONG.", t.fg, None);
                fb.draw_str_px(52, 114, "THIS ONE CAN LOSE PARTS OF IT.", t.fg, None);
                fb.draw_str_px(52, 134, &self.hint("HOLD {E}:SAVE ANYWAY"), t.red, None);
                let frac = c.held_ms as f32 / CONFIRM_HOLD_MS as f32;
                fb.draw_blocks(178, 135, 15, frac, 5, 5, t.red, t.border);
                fb.draw_str_px(52, 150, &self.hint(&format!("{{A}}:SAVE A COPY, {copy}")), t.green, None);
                fb.draw_str_px(52, 166, &self.hint("{O}:CANCEL"), t.dim, None);
            }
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
        fb.clear(t.bg);

        // 1. Full-width Header Bar (y = 0..20) with Background Waveform
        let any_bent = playheads.iter().any(|h| h.bend.is_some() || h.fx.iter().any(Option::is_some));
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
            Screen::Lab => self.render_lab(fb, project, &t),
        }

        // 3. The effect or instrument picker beside what's being edited, or the screen map while Select (or
        // Shift on a keyboard) is held
        if self.fx_picker.open {
            self.render_fx_picker(fb, project, &t);
        } else if self.kind_picker.is_some() {
            self.render_kind_picker(fb, project, &t);
        } else if self.shape_picker.is_some() {
            self.render_shape_picker(fb, project, &t);
        } else if self.map_visible() {
            self.render_map(fb, any_bent, &t);
        }

        // 4. Controls (y = 227..239), clear of the map's shade. Nothing else goes here: messages
        // show in the header
        fb.fill_rect(0, 227, FB_W, 1, t.border);
        fb.fill_rect(0, 228, FB_W, 12, t.bg);
        if let Some((buttons, help)) = self.held_help(project) {
            // Brighter, to stand out as being about the held button
            let buttons = self.hint(buttons);
            fb.draw_str_px(7, 230, &buttons, t.accent, None);
            let x = if buttons.is_empty() { 7 } else { 7 + (buttons.chars().count() + 1) * 6 };
            fb.draw_str_px(x, 230, &self.hint(&help), t.fg, None);
        } else {
            fb.draw_str_px(7, 230, &self.hint(&self.context_help(project)), t.dim, None);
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
            Screen::Lab => "LAB",
        };
        let mut x_cur = 7usize;
        fb.draw_str_px(x_cur, 6, badge, t.on_accent, Some(t.accent));
        x_cur += badge.len() * 6 + 6;

        let sub_id: Option<String> = match self.screen {
            Screen::Chain => Some(format!("{:02X}", self.chain_id)),
            Screen::Phrase => Some(format!("{:02X}", self.phrase_id)),
            Screen::Instrument | Screen::Lab => Some(format!("{:02X}", self.inst_id)),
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
        self.render_transport(fb, project, play_mode, any_bent, t);

        // A message takes the place of the song name and oscilloscope for a moment
        if self.status_ttl > 0 {
            let lines = wrap(&self.hint(&self.status_msg), (224 - x_cur) / 6);
            let top = if lines.len() > 1 { 2 } else { 6 };
            for (i, line) in lines.iter().take(2).enumerate() {
                let line: String = line.chars().take((224 - x_cur) / 6).collect();
                fb.draw_str_px(x_cur, top + i * 9, &line, t.accent, None);
            }
            return;
        }
        if let Some(p) = self.render_cfg.progress {
            fb.draw_str_px(x_cur, 2, &format!("RENDERING {:3.0}%", p * 100.0), t.green, None);
            fb.draw_blocks(x_cur, 12, 20, p, 5, 5, t.green, t.border);
            return;
        }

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
    }

    /// Right end of the header: symmetric 7px margin transport + BPM cluster
    fn render_transport(
        &self,
        fb: &mut Framebuffer,
        project: &Project,
        play_mode: PlayMode,
        any_bent: bool,
        t: &Theme,
    ) {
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

    /// The controls for the cursor position, and only those. At most 52 characters fit.
    pub(crate) fn context_help(&self, project: &Project) -> String {
        if self.selection.is_some() {
            // Holding Shift and Audition shows the rest
            let more = if self.can_fill(project) { "{S}+{E}:FILL" } else { "{A}+{O}:PASTE" };
            return format!("{{E}}+{{D}}:CHANGE  {{O}}:COPY  {{O}}+{{E}}:CUT  {more}");
        }
        // Once there is something to paste, that matters more than how to select a block, which
        // holding Shift still shows
        let block = if self.can_paste(project) { "{A}+{O}:PASTE" } else { "{S}+{O}:BLOCK" };
        const NAME_HELP: &str = "↑↓:CHAR  ←→:POS  {A}:DEL  {E}:OK  {O}:BACK";
        match self.screen {
            _ if self.naming_inst.is_some() => NAME_HELP.to_string(),
            Screen::Phrase => {
                if matches!(self.phrase_col, 3 | 5 | 7) {
                    return format!("HOLD {{E}}:EFFECT  {{O}}+↑↓:PHRASE  {block}");
                }
                if self.phrase_col == 0 {
                    return format!("{{E}}+{{D}}:NOTE  {{O}}+↑↓:PHRASE  {block}");
                }
                format!("{{E}}+{{D}}:EDIT  {{O}}+↑↓:PHRASE  {block}")
            }
            Screen::Instrument => {
                let inst = &project.instruments[self.inst_id as usize];
                match self.page(inst) {
                    InstPage::Mod(at) => return Self::mod_help(at).to_string(),
                    InstPage::Osc(_) => return Self::OSC_HELP.to_string(),
                    InstPage::Loop(at) => return Self::loop_help(at).to_string(),
                    InstPage::File(at) => return Self::file_help(at).to_string(),
                    InstPage::Main => {}
                }
                if self.inst_row == 0 {
                    return "←→:INST  {O}+←→:+-16  HOLD {E}:CHOOSE A TYPE".to_string();
                }
                if inst.kind == InstrumentKind::Analog && self.inst_row == 1 {
                    return "{E}:OPEN THE OSCILLATORS  {A}:AUDITION".to_string();
                }
                if self.inst_row == Self::inst_table_row(inst.kind) {
                    return "{E}+{D}:SET TABLE  {S}+→:OPEN IT  {A}:AUDITION".to_string();
                }
                if inst.missing_sample().is_some() && self.inst_row == 1 {
                    return "{E}:FIND THE MISSING WAV".to_string();
                }
                if inst.kind == InstrumentKind::Sampler && self.inst_row == 1 {
                    return "{E}:BROWSE .WAV SAMPLES  {A}:AUDITION".to_string();
                }
                "←→:INST  {O}+←→:+-16  {E}+{D}:EDIT  {S}+{E}:CLONE".to_string()
            }
            Screen::Perform => self.perform.idle_help().to_string(),
            Screen::Mixer if self.mixer_col >= TRACK_COUNT => "↑↓:MOVE  ←:TRACKS  {E}+{D}:CHANGE".to_string(),
            Screen::Mixer => {
                let what = ["LEVEL", "PAN (80=C)", "DUCK BY", "AMOUNT"][self.mixer_row];
                format!("{{E}}+{{D}}:{what}  {{O}}:MUTE  {{S}}+{{O}}:SOLO")
            }
            Screen::Table => format!("{{O}}+{{D}}:TABLE  {{E}}+{{D}}:EDIT  {block}"),
            Screen::Lab => self.lab_help(project).to_string(),
            Screen::Groove => "←→:GROOVE  {E}+{D}:TICKS".to_string(),
            Screen::Chain => format!("{{O}}+{{D}}:TRACK/ROW  {{E}}+{{D}}:EDIT  {block}"),
            Screen::Song if self.on_song_row() => "{P}:LAUNCH/STOP ROW  {A}+{P}:STOP ALL".to_string(),
            Screen::Song if self.live => "{P}:LAUNCH  {S}+{P}:ROW  {A}+{P}:STOP ALL".to_string(),
            Screen::Song => format!("{{E}}+{{D}}:EDIT  {block}  {{M}}+←:LIVE MODE"),
            Screen::Project => match self.project_sub {
                ProjectSubView::Main => "{E}+{D}:EDIT  {E}:OPEN/RUN  HOLD {M}:MAP",
                ProjectSubView::NameEdit => NAME_HELP,
                ProjectSubView::ThemeView => "↑↓:COLOR  ←→:R/G/B  {E}+{D}:TUNE  {O}:BACK",
                ProjectSubView::RenderView => "{E}+←→:CHANGE  {E} ON START:EXPORT  {O}:BACK",
                ProjectSubView::TimeStats => "{O}:BACK",
            }
            .to_string(),
        }
    }

    // --- Shared Lookahead Helpers ---

    pub(crate) fn draw_split_pane(&self, fb: &mut Framebuffer, x: usize, y: usize, w: usize, h: usize, t: &Theme) {
        fb.fill_rect(x, y, w, h, t.panel);
        fb.draw_rect_outline(x, y, w, h, t.border);
    }

    pub(crate) fn draw_env_curve(
        &self,
        fb: &mut Framebuffer,
        env: EnvShape,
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

        let a_w = ((env.attack as f32 / 255.0) * span * 0.35).round() as i32;
        let h_w = ((env.hold as f32 / 255.0) * span * 0.30).round() as i32;
        let x_a = (x0 + a_w.max(2)).min(x_end - 2);
        let x_h = (x_a + h_w).min(x_end - 1);

        fb.draw_line(x0, y_bot, x_a, y_top, t.accent);
        fb.draw_line(x_a, y_top, x_h, y_top, t.accent);
        let d_w = (((env.decay as f32 / 255.0) * span * 0.65).max(4.0)) as i32;
        let level = if env.decay == 0xFF { 0xFF } else { env.sustain };
        if level == 0 {
            fb.draw_line(x_h, y_top, (x_h + d_w).min(x_end), y_bot, t.accent);
            return;
        }
        // The held part is as long as the note, so give it whatever room is left
        let r_w = ((env.release as f32 / 255.0) * span * 0.25).round() as i32;
        let x_r = x_end - r_w;
        let x_d = if env.decay == 0xFF { x_h } else { (x_h + d_w).min(x_r - 4).max(x_h) };
        let y_s = y_bot - ((y_bot - y_top) as f32 * level as f32 / 255.0).round() as i32;
        fb.draw_line(x_h, y_top, x_d, y_s, t.accent);
        fb.draw_line(x_d, y_s, x_r, y_s, t.cyan);
        fb.draw_line(x_r, y_s, x_end, y_bot, t.accent);
    }

    /// The instrument's name and its pages, in order. The open one is lit, and arrows point to the
    /// ones next to it.
    pub(crate) fn draw_inst_title(&self, fb: &mut Framebuffer, inst: &Instrument, t: &Theme) {
        const GAP: usize = 4;
        let title = |page: InstPage| match page {
            InstPage::Loop(_) => "LOOP",
            InstPage::Osc(_) => "OSCS",
            InstPage::Main => "MAIN",
            InstPage::Mod(_) => "MOD",
            InstPage::File(_) => "FILE",
        };
        let pages: Vec<&str> = Self::inst_pages(inst.kind).iter().map(|&p| title(p)).collect();
        let now = title(self.page(inst));
        let open = pages.iter().position(|&p| p == now).unwrap_or(0);
        // Each page has a space before it for its arrow
        let width = pages.iter().map(|p| (p.len() + 1) * 6 + GAP).sum::<usize>() - GAP;
        let mut x = 190 - width;
        // The header has the slot's number already, so that only fills in for a name
        let name: String = inst.name.chars().take((x - 8) / 6).collect();
        let name = if name.trim().is_empty() { format!("I{:02X}", self.inst_id) } else { name };
        fb.draw_str_px(8, 26, &name, t.dim, None);
        // The instrument picker would half cover them
        let pages = if self.kind_picker.is_some() { Vec::new() } else { pages };
        for (i, page) in pages.iter().enumerate() {
            if i + 1 == open {
                fb.draw_str_px(x, 26, "↑", t.accent, None);
            } else if i == open + 1 {
                fb.draw_str_px(x, 26, "↓", t.accent, None);
            }
            let (fg, bg) = if i == open { (t.on_accent, Some(t.accent)) } else { (t.dim, None) };
            fb.draw_str_px(x + 6, 26, page, fg, bg);
            x += (page.len() + 1) * 6 + GAP;
        }
        fb.fill_rect(6, 35, 184, 1, t.border);
    }

    /// One setting on the INST screen, highlighted if the cursor is on it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_param_row(
        &self,
        fb: &mut Framebuffer,
        py: usize,
        label: &str,
        val: &str,
        val_fg: Color,
        bar: Bar,
        is_cur: bool,
        t: &Theme,
    ) {
        if is_cur {
            fb.blend_rect(6, py - 1, 184, 9, t.accent, 38);
        }
        fb.draw_str_px(8, py, label, if is_cur { t.fg } else { t.dim }, None);
        let (fg, bg) = if is_cur { (t.on_accent, Some(t.accent)) } else { (val_fg, None) };
        if !val.is_empty() {
            fb.draw_str_px(68, py, val, fg, bg);
        }
        match bar {
            Bar::None => {}
            Bar::Level(v) => {
                fb.fill_rect(88, py + 2, 64, 3, t.border);
                fb.fill_rect(88, py + 2, v as usize / 4 + (v > 0) as usize, 3, t.cyan);
            }
            Bar::Centred(v) => {
                let (mid, pos) = (88 + 32, 88 + v as usize / 4);
                fb.fill_rect(88, py + 2, 64, 3, t.border);
                fb.fill_rect(mid.min(pos), py + 2, mid.abs_diff(pos) + 1, 3, t.cyan);
                fb.fill_rect(mid, py + 1, 1, 5, t.border_hi);
            }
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
        let on_row = self.on_song_row();
        // Clean track numbers 1..8 — NO "ROW" label!
        for tr in 0..TRACK_COUNT {
            let tx = 26 + tr * 24;
            let col = if project.mixer.track_muted[tr] {
                t.red
            } else if project.mixer.track_solo[tr] {
                t.accent
            } else if tr == self.song_track && !on_row {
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
            let on_number = on_row && r == self.song_row;
            if on_number {
                // Narrower than a cell's cursor, to end where track 1's play marker begins
                fb.fill_rect(6, py - 1, 13, 9, t.accent);
            }
            let fg = if on_number { t.on_accent } else { t.dim };
            fb.draw_str_px(7, py, &format!("{:02X}", r), fg, None);
            for tr in 0..TRACK_COUNT {
                let tx = 26 + tr * 24;
                let c = project.song[r][tr];
                let txt = if c == EMPTY_U8 {
                    "--".to_string()
                } else {
                    format!("{:02X}", c)
                };
                let is_cur = !on_row && r == self.song_row && tr == self.song_track;
                let is_play = playheads[tr].plays_row(r);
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
        if on_row {
            fb.draw_str_px(230, 31, &format!("ROW {:02X}", self.song_row), t.accent, None);
            fb.fill_rect(230, 41, 78, 1, t.border);
            for (tr, &c) in project.song[self.song_row].iter().enumerate() {
                let (txt, col) = if c == EMPTY_U8 {
                    ("--".to_string(), t.faint)
                } else {
                    (format!("CHAIN {c:02X}"), t.fg)
                };
                let py = 48 + tr * 10;
                fb.draw_str_px(230, py, &format!("{}", tr + 1), t.dim, None);
                fb.draw_str_px(242, py, &txt, col, None);
            }
            return;
        }
        let cur_chain = project.song[self.song_row][self.song_track];
        if cur_chain == EMPTY_U8 {
            fb.draw_str_px(230, 31, "EMPTY CELL", t.dim, None);
            fb.fill_rect(230, 41, 78, 1, t.border);
            fb.draw_str_px(230, 48, &self.hint("TAP {E}:"), t.dim, None);
            fb.draw_str_px(230, 58, &format!("CHAIN {:02X}", self.last_chain), t.accent, None);
            fb.draw_str_px(230, 74, &self.hint("{S}+{E}:"), t.dim, None);
            fb.draw_str_px(230, 84, "NEW CHAIN", t.accent, None);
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
                        self.draw_sample_wave(fb, buf, inst, &[], (230, 140, 78, 36), t);
                    }
                    fb.draw_str_px(230, 182, &format!("SYNC {:02}L", inst.sync_lines), t.green, None);
                } else {
                    let sub = match inst.kind {
                        InstrumentKind::Macrosynth => {
                            MACRO_NAMES[(inst.shape as usize) % MACRO_NAMES.len()]
                        }
                        InstrumentKind::Chiptune => CHIP_SHAPES[(inst.shape as usize) % CHIP_SHAPES.len()],
                        InstrumentKind::Analog => "ANALOG",
                        InstrumentKind::Rings => RINGS_MODELS[inst.shape as usize % RINGS_MODELS.len()],
                        _ => "--",
                    };
                    fb.draw_str_px(230, 139, sub, t.fg, None);
                    self.draw_env_curve(fb, inst.env(), 230, 150, 78, 44, t);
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
                        let chops =
                            self.phrase_chops(project, self.phrase_id, inst_id, Some(self.phrase_row));
                        self.draw_sample_wave(fb, buf, inst, &chops, (230, 68, 78, 46), t);
                    }
                }
                InstrumentKind::Macrosynth | InstrumentKind::Rings => {
                    let (from, names): (_, &[&str]) = match inst.kind {
                        InstrumentKind::Rings => ("RINGS", &RINGS_MODELS),
                        _ => ("BRAIDS+PLAITS", &MACRO_NAMES),
                    };
                    let sh = names[inst.shape as usize % names.len()];
                    fb.draw_str_px(230, 46, from, t.dim, None);
                    fb.draw_str_px(230, 56, sh, t.accent, None);
                    self.draw_env_curve(fb, inst.env(), 230, 68, 78, 30, t);
                    fb.draw_str_px(230, 103, "TMB", t.dim, None);
                    fb.draw_blocks(252, 104, 9, inst.timbre as f32 / 255.0, 5, 5, t.accent, t.border);
                    fb.draw_str_px(230, 113, "CLR", t.dim, None);
                    fb.draw_blocks(252, 114, 9, inst.color as f32 / 255.0, 5, 5, t.cyan, t.border);
                }
                InstrumentKind::Analog => {
                    fb.draw_str_px(230, 46, "ANALOG", t.dim, None);
                    fb.draw_str_px(230, 56, &osc_summary(&inst.oscs), t.accent, None);
                    self.draw_env_curve(fb, inst.env(), 230, 68, 78, 30, t);
                    fb.draw_str_px(230, 103, "WID", t.dim, None);
                    fb.draw_blocks(252, 104, 9, inst.timbre as f32 / 255.0, 5, 5, t.accent, t.border);
                    fb.draw_str_px(230, 113, "SUB", t.dim, None);
                    fb.draw_blocks(252, 114, 9, inst.color as f32 / 255.0, 5, 5, t.cyan, t.border);
                }
                InstrumentKind::Chiptune => {
                    let sh = CHIP_SHAPES[(inst.shape as usize) % CHIP_SHAPES.len()];
                    fb.draw_str_px(230, 46, "CHIPTUNE", t.dim, None);
                    fb.draw_str_px(230, 56, sh, t.accent, None);
                    self.draw_env_curve(fb, inst.env(), 230, 68, 78, 30, t);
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
            self.draw_fx_card(fb, fx, self.fx_instrument(project, self.phrase_row).as_ref(), 230, 134, t);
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
    fn draw_fx_card(&self, fb: &mut Framebuffer, fx: FxSlot, inst: Option<&Instrument>, x: usize, y: usize, t: &Theme) {
        if fx.is_empty() {
            fb.draw_str_px(x, y, "NO FX", t.dim, None);
            fb.draw_str_px(x, y + 14, &self.hint("HOLD {E} ON"), t.dim, None);
            fb.draw_str_px(x, y + 24, "--- TO PICK", t.dim, None);
            return;
        }
        fb.draw_str_px(x, y, &format!("{} {:02X}", fx.cmd.code(), fx.val), t.pink, None);
        let mut ly = y + 12;
        for line in wrap(&fx_name(fx.cmd, inst), 13).iter().take(3) {
            fb.draw_str_px(x, ly, line, t.fg, None);
            ly += 9;
        }
        ly += 3;
        if fx.cmd.is_off(fx.val) {
            fb.draw_str_px(x, ly, &format!("{:02X} = OFF", fx.val), t.dim, None);
        } else if let Some((xl, yl)) = fx.cmd.xy_labels() {
            fb.draw_str_px(x, ly, &format!("X:{:X} {}", fx.val >> 4, xl), t.cyan, None);
            fb.draw_str_px(x, ly + 10, &format!("Y:{:X} {}", fx.val & 15, yl), t.cyan, None);
        } else {
            match fx.cmd.note_name(fx.val).map(|note| format!("TUNED TO {note}")).or_else(|| fx_value(fx.cmd, fx.val, inst)) {
                Some(what) => fb.draw_str_px(x, ly, &what, t.cyan, None),
                None => fb.draw_blocks(x, ly + 1, 13, fx.val as f32 / 255.0, 5, 5, t.cyan, t.border),
            }
            // What the value means, where the name alone doesn't say
            let about = fx.cmd.help().split_once(": ").map_or("", |(_, about)| about);
            let lines = wrap(about, 13);
            if about != fx.cmd.name() && ly + 12 + lines.len() * 9 <= 222 {
                for (i, line) in lines.iter().enumerate() {
                    fb.draw_str_px(x, ly + 12 + i * 9, line, t.dim, None);
                }
            }
        }
    }

    fn render_instrument(&self, fb: &mut Framebuffer, project: &Project, t: &Theme) {
        let inst = &project.instruments[self.inst_id as usize];
        match self.page(inst) {
            InstPage::Mod(at) => return self.render_mods(fb, project, at, t),
            InstPage::Osc(at) => return self.render_oscs(fb, project, at, t),
            InstPage::Loop(at) => return self.render_loop(fb, project, at, t),
            InstPage::File(at) => return self.render_files(fb, project, at, t),
            InstPage::Main => {}
        }
        let mut rows: Vec<(&str, String)> = Vec::with_capacity(20);
        rows.push(("TYPE", inst.kind.name().to_string()));
        if inst.kind == InstrumentKind::Sampler {
            let sname = if inst.missing_sample().is_some() {
                "MISSING".to_string()
            } else if inst.sample_name.is_empty() {
                "(NONE)".to_string()
            } else {
                inst.sample_name.clone()
            };
            rows.push(("SAMPLE", self.hint(&format!("{sname} [{{E}}]"))));
            rows.push(("BEATSYNC", inst.beat_sync.name().to_string()));
            rows.push(("SYNCLINE", format!("{:03} L", inst.sync_lines)));
            let custom = if inst.slice_starts.is_empty() { "" } else { " CUSTOM" };
            rows.push(("SLICES", format!("{:02}{custom}", inst.slices)));
            let custom = if loops(inst) && inst.has_loop_points() { " CUSTOM" } else { "" };
            rows.push(("PLAYMODE", format!("{}{custom}", inst.play_mode.name())));
        } else {
            rows.push(match inst.kind {
                InstrumentKind::Macrosynth => (
                    "SHAPE",
                    format!(
                        "{:02X} {}",
                        inst.shape,
                        MACRO_NAMES[(inst.shape as usize) % MACRO_NAMES.len()]
                    ),
                ),
                InstrumentKind::Analog => ("OSCS", self.hint(&format!("{} [{{E}}]", osc_summary(&inst.oscs)))),
                InstrumentKind::Rings => {
                    let model = inst.shape as usize % RINGS_MODELS.len();
                    ("MODEL", format!("{:02X} {}", model, RINGS_MODELS[model]))
                }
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
            } else if inst.kind == InstrumentKind::Analog {
                rows.push(("WIDTH", format!("{:02X}", inst.timbre)));
                rows.push(("SUB", format!("{:02X}", inst.color)));
            } else if inst.kind == InstrumentKind::Rings {
                rows.push(("STRUCT", format!("{:02X}", inst.timbre)));
                rows.push(("BRIGHT", format!("{:02X}", inst.color)));
                rows.push(("DAMP", format!("{:02X}", inst.damp)));
                rows.push(("POSITN", format!("{:02X}", inst.position)));
            } else {
                rows.push(("TIMBRE", format!("{:02X}", inst.timbre)));
                let named = |control, v: u8| match choice_name(inst, control, v) {
                    Some(name) => format!("{v:02X} {name}"),
                    None => format!("{v:02X}"),
                };
                rows.push(("COLOR", named(Control::Color, inst.color)));
                if inst.kind == InstrumentKind::Macrosynth {
                    let harmonic = plaits_model(inst.shape).map(|_| named(Control::Harmonic, inst.harmonic));
                    rows.push(("HARMONIC", harmonic.unwrap_or("--".into())));
                }
            }
            rows.push(("TRANSPOS", format!("{:+03}", inst.transpose)));
        }
        rows.push(("ATTACK", format!("{:02X}", inst.env_attack)));
        rows.push(("HOLD", format!("{:02X}", inst.env_hold)));
        rows.push(("DECAY", format!("{:02X}", inst.env_decay)));
        rows.push(("SUSTAIN", format!("{:02X}", inst.env_sustain)));
        rows.push(("RELEASE", format!("{:02X}", inst.env_release)));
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

        self.draw_inst_title(fb, inst, t);

        // Rows 9px apart, with a ruled gap and heading at the start of each group. RINGS has one more
        // row than fits, so it goes without the gaps and is a little closer together
        let tight = rows.len() > 20;
        let mut py = 38usize;
        for (i, (label, val)) in rows.iter().enumerate() {
            let group = match *label {
                "TYPE" => "SOURCE",
                "ATTACK" => "ENV",
                "FILTER" => "FILTER",
                "VOLUME" => "MIX",
                "TABLE" => "SEQ",
                _ => "",
            };
            if i > 0 && !group.is_empty() {
                fb.fill_rect(6, py - 1, 184, 1, t.border);
                py += !tight as usize;
            }
            fb.draw_str_px(190 - group.len() * 6, py, group, t.cyan, None);

            let is_cur = i == self.inst_row;
            let bar = match *label {
                "TIMBRE" | "WIDTH" | "STRUCT" => Bar::Level(inst.timbre),
                // A word, chord or patch has its name there instead
                "COLOR" if choice_name(inst, Control::Color, inst.color).is_some() => Bar::None,
                "COLOR" | "SUB" | "BRIGHT" => Bar::Level(inst.color),
                "HARMONIC" if choice_name(inst, Control::Harmonic, inst.harmonic).is_some() => Bar::None,
                "HARMONIC" if plaits_model(inst.shape).is_some() => {
                    Bar::Level(inst.harmonic)
                }
                "DAMP" => Bar::Level(inst.damp),
                "POSITN" => Bar::Level(inst.position),
                "ATTACK" => Bar::Level(inst.env_attack),
                "HOLD" => Bar::Level(inst.env_hold),
                "DECAY" => Bar::Level(inst.env_decay),
                "SUSTAIN" => Bar::Level(inst.env_sustain),
                "RELEASE" => Bar::Level(inst.env_release),
                "CUTOFF" => Bar::Level(inst.cutoff),
                "RES" => Bar::Level(inst.resonance),
                "VOLUME" => Bar::Level(inst.volume),
                "CHORUS" => Bar::Level(inst.chorus_send),
                "DELAY" => Bar::Level(inst.delay_send),
                "REVERB" => Bar::Level(inst.reverb_send),
                "PAN" => Bar::Centred(inst.pan),
                _ => Bar::None,
            };
            let val_fg = match inst.kind {
                InstrumentKind::Sampler if i == 1 && inst.missing_sample().is_some() => t.red,
                InstrumentKind::Sampler if i == 1 => t.green,
                _ => t.fg,
            };
            self.draw_param_row(fb, py, label, val, val_fg, bar, is_cur, t);
            py = if tight { 38 + (i + 1) * 176 / (rows.len() - 1) } else { py + 9 };
        }

        // Wider Right Split Lookahead Pane (x=198..314, y=25..224): Waveform / Synth Visualizer!
        self.draw_split_pane(fb, 198, 25, 116, PANE_H, t);
        if inst.kind != InstrumentKind::None {
            let sampler = inst.kind == InstrumentKind::Sampler;
            let pages = if sampler { "{O}+↑↓:LOOP/MOD" } else { "{O}+↓:MOD" };
            fb.draw_str_px(205, 198, &self.hint(pages), t.dim, None);
        }
        if inst.kind == InstrumentKind::Analog {
            fb.draw_str_px(205, 207, &self.hint("{O}+↑:OSCS"), t.dim, None);
        }
        match inst.kind {
            InstrumentKind::Sampler => {
                fb.draw_str_px(205, 31, "SAMPLE WAVE", t.green, None);
                fb.fill_rect(205, 41, 102, 1, t.border);
                if let Some(buf) = inst.sample_slot.and_then(|s| project.samples.get(s as usize)) {
                    let chops = self.phrase_chops(project, self.phrase_id, self.inst_id, None);
                    self.draw_sample_wave(fb, buf, inst, &chops, (205, 47, 102, 58), t);
                    fb.draw_str_px(205, 207, &self.hint("{S}+↑:LAB"), t.dim, None);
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
                } else if let Some(path) = inst.missing_sample() {
                    fb.draw_str_px(205, 47, "ITS WAV IS GONE", t.red, None);
                    fb.draw_str_px(205, 57, "OR UNREADABLE:", t.red, None);
                    let name: Vec<char> = file_name(path).chars().collect();
                    for (i, line) in name.chunks(17).take(3).enumerate() {
                        fb.draw_str_px(205, 71 + i * 10, &line.iter().collect::<String>(), t.fg, None);
                    }
                    fb.draw_str_px(205, 109, &self.hint("PRESS {E} ON"), t.dim, None);
                    fb.draw_str_px(205, 119, "SAMPLE ROW", t.accent, None);
                    fb.draw_str_px(205, 129, "TO LOOK FOR IT", t.dim, None);
                } else {
                    fb.draw_str_px(205, 56, "NO WAV LOADED", t.dim, None);
                    fb.draw_str_px(205, 68, &self.hint("PRESS {E} ON"), t.dim, None);
                    fb.draw_str_px(205, 78, "SAMPLE ROW", t.accent, None);
                }
                fb.draw_str_px(205, 148, "ENVELOPE", t.dim, None);
                self.draw_env_curve(fb, inst.env(), 205, 158, 102, 38, t);
            }
            InstrumentKind::Macrosynth
            | InstrumentKind::Analog
            | InstrumentKind::Rings
            | InstrumentKind::Chiptune => {
                let shape = inst.shape as usize;
                let (hdr, sh) = match inst.kind {
                    InstrumentKind::Macrosynth => {
                        ("BRAIDS+PLAITS", MACRO_NAMES[shape % MACRO_NAMES.len()].to_string())
                    }
                    InstrumentKind::Analog => ("ANALOG", osc_summary(&inst.oscs)),
                    InstrumentKind::Rings => ("RINGS", RINGS_MODELS[shape % RINGS_MODELS.len()].to_string()),
                    _ => ("CHIPTUNE", CHIP_SHAPES[shape % CHIP_SHAPES.len()].to_string()),
                };
                fb.draw_str_px(205, 31, hdr, t.cyan, None);
                fb.fill_rect(205, 41, 102, 1, t.border);
                fb.draw_str_px(205, 47, &sh, t.accent, None);
                fb.draw_str_px(205, 62, "ENVELOPE", t.dim, None);
                let top = self.draw_own_controls(fb, inst, 205, t);
                self.draw_env_curve(fb, inst.env(), 205, 72, 102, top - 6 - 72, t);
                fb.draw_str_px(205, 184, &self.hint("{A}:AUDITION"), t.dim, None);
            }
            InstrumentKind::None => {
                fb.draw_str_px(205, 31, "EMPTY SLOT", t.dim, None);
                fb.fill_rect(205, 41, 102, 1, t.border);
                fb.draw_str_px(205, 50, &self.hint("HOLD {E} ON TYPE"), t.dim, None);
                fb.draw_str_px(205, 60, "TO CHOOSE ONE", t.dim, None);
                fb.draw_str_px(205, 80, &self.hint("{O}+↓:FILE"), t.dim, None);
                fb.draw_str_px(205, 90, "TO LOAD ONE", t.dim, None);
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
            self.draw_fx_card(fb, fx, self.fx_instrument(project, self.table_row).as_ref(), 230, 121, t);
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
        const BLOCKS: usize = 13;
        fb.draw_str_px(8, 26, "8-TRACK MIXER", t.dim, None);
        // The columns are too narrow to name their settings, so name the one under the cursor
        if self.mixer_col < TRACK_COUNT {
            let what = ["LEVEL", "PAN", "DUCK BY", "AMOUNT"][self.mixer_row];
            fb.draw_str_px(202 - what.len() * 6, 26, what, t.accent, None);
        }
        fb.fill_rect(6, 36, 196, 1, t.border);

        for tr in 0..TRACK_COUNT {
            let bx = 10 + tr * 24;
            let is_cur = self.mixer_col == tr;
            let on = |row| is_cur && self.mixer_row == row;
            let (on_level, on_pan) = (on(0), on(1));

            // Segmented vertical level meter, bottom-up
            let vol_blocks = ((project.mixer.track_volume[tr] as usize) * BLOCKS) / 255;
            let pk_blocks = ((peaks[tr].clamp(0.0, 1.0) * BLOCKS as f32).round() as usize).min(BLOCKS);
            for b in 0..BLOCKS {
                let by = 140 - b * 8;
                let col = if b < pk_blocks {
                    if b >= BLOCKS - 2 { t.red } else { t.green }
                } else if b < vol_blocks {
                    if project.mixer.track_muted[tr] { t.faint } else { t.cyan }
                } else {
                    t.panel
                };
                fb.fill_rect(bx, by, 14, 6, col);
            }

            fb.draw_str_px(
                bx + 1,
                151,
                &format!("{:02X}", project.mixer.track_volume[tr]),
                if on_level { t.on_accent } else { t.fg },
                if on_level { Some(t.accent) } else { None },
            );

            // Pan, as a mark between left and right
            let pan = project.mixer.track_pan[tr];
            fb.fill_rect(bx, 167, 15, 1, t.border_hi);
            fb.fill_rect(bx + pan as usize * 13 / 255, 164, 2, 7, if on_pan { t.accent } else { t.cyan });
            fb.draw_str_px(
                bx + 1,
                175,
                &format!("{pan:02X}"),
                if on_pan { t.on_accent } else { t.dim },
                if on_pan { Some(t.accent) } else { None },
            );

            // What ducks it, lit up while it does, and how far
            let by = project.mixer.duck_by[tr];
            let (by_txt, amount_col) = if by == 0 { ("--".into(), t.faint) } else { (format!("T{by}"), t.dim) };
            let by_col = if self.ducked[tr] > 0.05 { t.accent } else if by == 0 { t.faint } else { t.cyan };
            let amount = format!("{:02X}", project.mixer.duck_amount[tr]);
            for (row, y, txt, col) in [(2, 187, by_txt, by_col), (3, 198, amount, amount_col)] {
                let (fg, bg) = if on(row) { (t.on_accent, Some(t.accent)) } else { (col, None) };
                fb.draw_str_px(bx + 1, y, &txt, fg, bg);
            }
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
            fb.draw_str_px(bx + 1, 212, &format!("{}{}", tr + 1, flag), fcol, None);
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
            ProjectSubView::NameEdit => self.render_name_edit(fb, "RENAME SONG", t),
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
            (11, "TIME STATS", format_hms(self.sys_stats.project_secs(project))),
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
                let missing = project.instruments.iter().filter(|i| i.missing_sample().is_some()).count();
                if missing > 0 {
                    fb.draw_str_px(208, 120, &format!("MISSING: {missing}"), t.red, None);
                }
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
                let (length, note) = match self.render_cfg.bars {
                    Some(bars) => (format!("{bars:02} BARS"), format!("{:.1} SECS", bars_secs(bars, project))),
                    None => ("WHOLE SONG".into(), "AND ITS ECHOES".into()),
                };
                fb.draw_str_px(208, 60, &length, t.fg, None);
                fb.draw_str_px(208, 70, &note, t.dim, None);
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
                    &format_hms(self.sys_stats.project_secs(project)),
                    t.cyan,
                    None,
                );
                fb.fill_rect(208, 126, 100, 1, t.border);
                self.draw_audio_load(fb, 208, 134, t);
            }
        }
    }

    pub(crate) fn render_name_edit(&self, fb: &mut Framebuffer, title: &str, t: &Theme) {
        self.draw_split_pane(fb, 20, 44, 280, 128, t);
        fb.draw_str_px(30, 52, title, t.accent, None);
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

        let length = match self.render_cfg.bars {
            Some(bars) => format!("{bars:02} BARS ({:.1}S)", bars_secs(bars, project)),
            None => "WHOLE SONG".to_string(),
        };
        let items: [(usize, &str, String); 3] = [
            (0, "MODE", self.render_cfg.mode.name().to_string()),
            (1, "LENGTH", length),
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
            if let Some(mins) = self.render_cfg.cut_at {
                fb.draw_str_px(10, 160, &format!("CUT AT {mins} MIN: NO END FOUND"), t.accent, None);
            }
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

    /// How busy the audio is: the smoothed and peak share of each buffer's time, in 4 rows.
    fn draw_audio_load(&self, fb: &mut Framebuffer, x: usize, y: usize, t: &Theme) {
        fb.draw_str_px(x, y, "AUDIO LOAD", t.dim, None);
        let Some((avg, peak)) = self.sys_stats.audio_load else {
            fb.draw_str_px(x, y + 12, "NO AUDIO", t.faint, None);
            return;
        };
        let col = |v: f32| match v {
            v if v >= 0.8 => t.red,
            v if v >= 0.5 => t.orange,
            _ => t.green,
        };
        let pct = |v: f32| (v * 100.0).round().min(999.0) as u32;
        fb.draw_str_px(x, y + 12, &format!("AVG {:3}%", pct(avg)), col(avg), None);
        fb.draw_str_px(x + 56, y + 12, &format!("PK {:3}%", pct(peak)), col(peak), None);
        fb.draw_blocks(x, y + 24, 16, avg, 5, 5, col(avg), t.border);
        let over = self.sys_stats.audio_overruns;
        fb.draw_str_px(x, y + 34, &format!("OVERRUNS {over}"), if over > 0 { t.red } else { t.dim }, None);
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
            &format_hms(self.sys_stats.project_secs(project)),
            t.accent,
            None,
        );

        fb.draw_str_px(10, 134, "SAVED INSIDE .DTR", t.dim, None);
        fb.draw_str_px(10, 146, "ON EVERY SAVE/BUNDLE", t.dim, None);

        fb.fill_rect(6, 162, 190, 1, t.border);
        self.draw_audio_load(fb, 10, 172, t);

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

    /// The effect picker: one group of named effects at a time, over the side of the screen that
    /// doesn't hold the slot being edited.
    fn render_fx_picker(&self, fb: &mut Framebuffer, project: &Project, t: &Theme) {
        const W: usize = 150;
        const Y: usize = 24;
        const H: usize = 200;
        let pick = &self.fx_picker;
        let on_left = pick.fx_index == 2;
        let x = if on_left { 1 } else { 168 };
        if on_left {
            // Up to the FX3 column, so no half-covered FX2 values are left beside the panel
            let edge = if pick.in_table { W + 1 } else { 168 };
            fb.fill_rect(0, 21, edge, 206, t.bg);
        } else {
            fb.fill_rect(x - 2, 21, FB_W - x + 2, 206, t.bg);
        }
        fb.fill_rect(x, Y, W, H, t.panel);
        fb.draw_rect_outline(x, Y, W, H, t.accent);

        // Group names: the open one between the two that Left and Right lead to
        let kind = self.picker_inst_kind(project);
        let inst = pick.resolved_inst.map(|id| &project.instruments[id as usize]);
        let group = pick.selected.category_for(kind);
        // The settings page goes by the instrument it's for
        let title = match kind {
            Some(k) if group == FxCategory::Inst && k != InstrumentKind::None => k.name(),
            _ => group.name(),
        };
        let groups = self.picker_groups(project);
        let n = groups.len();
        let gi = groups.iter().position(|&g| g == group).unwrap_or(0);
        let mid = x + W / 2;
        fb.draw_str_px(mid - title.len() * 3, 30, title, t.accent, None);
        if n > 1 {
            let prev = groups[(gi + n - 1) % n].name();
            let next = groups[(gi + 1) % n].name();
            fb.draw_str_px(x + 4, 30, "←", t.fg, None);
            fb.draw_str_px(x + 12, 30, prev, t.dim, None);
            fb.draw_str_px(x + W - 12 - next.len() * 6, 30, next, t.dim, None);
            fb.draw_str_px(x + W - 10, 30, "→", t.fg, None);
        }
        for i in 0..n {
            let col = if i == gi { t.accent } else { t.border_hi };
            fb.fill_rect(mid - (n * 9 - 3) / 2 + i * 9, 41, 6, 2, col);
        }

        let cmds = self.picker_cmds(project, group);
        let spacing = if cmds.len() > 13 { 9 } else { 10 };
        // Without an instrument to go by there can be more than fit, so they scroll
        const ROWS: usize = 14;
        let at = cmds.iter().position(|&c| c == pick.selected).unwrap_or(0);
        let top = at.saturating_sub(ROWS / 2).min(cmds.len().saturating_sub(ROWS));
        if top > 0 {
            fb.draw_str_px(x + W - 10, 49, "↑", t.dim, None);
        }
        if top + ROWS < cmds.len() {
            fb.draw_str_px(x + W - 10, 49 + (ROWS - 1) * spacing, "↓", t.dim, None);
        }
        for (i, cmd) in cmds.into_iter().skip(top).take(ROWS).enumerate() {
            let y = 49 + i * spacing;
            let (code_col, name_col) = if cmd == pick.selected {
                fb.fill_rect(x + 3, y - 1, W - 6, 9, t.accent);
                (t.on_accent, t.on_accent)
            } else if cmd == pick.original_cmd {
                (t.green, t.green)
            } else {
                (t.cyan, t.fg)
            };
            fb.draw_str_px(x + 8, y, cmd.code(), code_col, None);
            fb.draw_str_px(x + 32, y, &fx_name(cmd, inst), name_col, None);
        }

        if let (Some(id), Some(InstrumentKind::None)) = (pick.resolved_inst, kind) {
            fb.draw_str_px(x + 8, 156, &format!("INSTRUMENT {id:02X} IS EMPTY."), t.dim, None);
            fb.draw_str_px(x + 8, 167, "MOST EFFECTS NEED ONE.", t.dim, None);
        }

        // What the value will be, and what it means
        fb.fill_rect(x + 8, 182, W - 16, 1, t.border);
        let cmd = pick.selected;
        if let Err(reason) = cmd.check_available(kind, pick.in_table) {
            fb.draw_str_px(x + 8, 188, "DOES NOTHING HERE:", t.red, None);
            fb.draw_str_px(x + 8, 200, reason, t.red, None);
            return;
        }
        let kept = cmd == pick.original_cmd;
        let slot = if pick.in_table {
            project.tables[self.table_id as usize].rows[self.table_row].fx[pick.fx_index]
        } else {
            project.phrases[self.phrase_id as usize].rows[self.phrase_row].fx[pick.fx_index]
        };
        let val = if kept { slot.val } else { self.new_fx_val(cmd) };
        if cmd != FxCmd::None {
            let label = if kept { "SET TO" } else { "STARTS AT" };
            fb.draw_str_px(x + 8, 188, label, t.dim, None);
            fb.draw_str_px(x + 14 + label.len() * 6, 188, &format!("{val:02X}"), t.accent, None);
            if let Some(note) = cmd.note_name(val).or_else(|| fx_value(cmd, val, inst)) {
                fb.draw_str_px(x + 32 + label.len() * 6, 188, &note, t.cyan, None);
            }
            if let Some(off) = cmd.off_val() {
                fb.draw_str_px(x + W - 8 - 36, 188, &format!("{off:02X}=OFF"), t.dim, None);
            }
        }
        if let Some((hi, lo)) = cmd.xy_labels() {
            for (y, digit, what, v) in [(200, "X", hi, val >> 4), (211, "Y", lo, val & 15)] {
                fb.draw_str_px(x + 8, y, digit, t.cyan, None);
                fb.draw_str_px(x + 20, y, what, t.fg, None);
                fb.draw_str_px(x + W - 14, y, &format!("{v:X}"), t.accent, None);
            }
        } else {
            for (i, line) in cmd.value_note().lines().enumerate() {
                fb.draw_str_px(x + 8, 200 + i * 11, line, t.fg, None);
            }
        }
    }

    fn render_sample_browser(&self, fb: &mut Framebuffer, t: &Theme) {
        fb.clear(t.bg);

        let is_proj = self.sample_browser.mode == BrowserMode::Project;
        let is_folder = self.sample_browser.mode == BrowserMode::Folder;
        let is_inst = self.sample_browser.mode == BrowserMode::Instrument;
        fb.fill_rect(0, 0, FB_W, 19, t.panel);
        fb.fill_rect(0, 19, FB_W, 1, t.border);
        fb.draw_str_px(
            7,
            6,
            if is_proj { "PROJECTS" } else if is_folder { "FOLDERS" } else if is_inst { "INSTS" } else { "SAMPLES" },
            t.on_accent,
            Some(t.accent),
        );
        fb.fill_rect(60, 6, 1, 8, t.border_hi);
        if !is_proj && !is_folder {
            fb.draw_str_px(67, 6, &format!("I{:02X}", self.sample_browser.target_inst), t.accent, None);
        }

        let dir_str = self.sample_browser.dir.to_string_lossy();
        let max_chars = 33usize;
        let dir_len = dir_str.chars().count();
        let display_dir = if dir_len > max_chars {
            format!("...{}", dir_str.chars().skip(dir_len - (max_chars - 3)).collect::<String>())
        } else {
            dir_str.into_owned()
        };
        fb.draw_str_px(if is_proj || is_folder { 67 } else { 92 }, 6, &display_dir, t.dim, None);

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
                } else if ent.is_module() {
                    "MOD"
                } else if is_proj {
                    "DTR"
                } else if is_folder {
                    "GO "
                } else if is_inst {
                    "DTI"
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
                let short_name: String = if ent.name.chars().count() > max_name {
                    format!("{}...", ent.name.chars().take(max_name - 3).collect::<String>())
                } else {
                    ent.name.clone()
                };
                fb.draw_str_px(34, py, &short_name, if is_cur { t.on_accent } else { t.fg }, None);

                if !ent.is_dir && !is_folder {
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
                    "NO .DTR OR .MOD SONGS HERE - ENTER A DIR"
                } else if is_inst {
                    "NO .DTI INSTRUMENTS HERE - ENTER A DIR"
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
            } else if ent.is_module() {
                "MODULE (PRESS {E} TO MAKE A SONG FROM IT)"
            } else if is_proj {
                "PROJECT FILE (PRESS {E} TO LOAD)"
            } else if is_folder {
                "PRESS {E} TO LOOK HERE, AND IN ALL FOLDERS INSIDE"
            } else if is_inst {
                "INSTRUMENT (PRESS {E} TO LOAD)"
            } else {
                "WAV SAMPLE (→/{A}:PREVIEW  {E}:LOAD)"
            };
            fb.draw_str_px(7, 204, &self.hint(kind_lbl), if ent.is_dir { t.accent } else { t.green }, None);
            let name = if is_folder && !ent.is_dir { "FOR THE SAMPLES THAT THE SONG IS MISSING" } else { &ent.name };
            let short: String = name.chars().take(50).collect();
            fb.draw_str_px(7, 215, &short, t.fg, None);
        }
        if self.held.shift {
            fb.draw_str_px(7, 228, &self.hint("{S}+"), t.accent, None);
            let x = 7 + self.hint("{S}+ ").chars().count() * 6;
            fb.draw_str_px(x, 228, "↑↓:JUMP 8 FILES", t.fg, None);
            return;
        }
        fb.draw_str_px(7, 228, &self.hint(if is_proj || is_inst {
            "↑↓:MOVE  ←:UP  {E}:LOAD  {O}:BACK"
        } else if is_folder {
            "↑↓:MOVE  ←:UP  {E}:CHOOSE  {O}:BACK"
        } else {
            "↑↓:MOVE  ←:UP  →/{A}:PLAY  {E}:LOAD  {O}:BACK"
        }), t.dim, None);
    }
}
