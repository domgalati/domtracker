//! M8 / LSDJ D-pad state machine, screen map, chorded editor, and pixel screen renderer.

use std::path::{Path, PathBuf};

use braids_sys::SHAPE_NAMES;
use domtracker_core::fx::{FxCategory, FxCmd};
use domtracker_core::model::{
    format_note, InstrumentKind, Project, CHAIN_STEPS, EMPTY_U8, INSTRUMENT_COUNT, NOTE_OFF,
    PHRASE_STEPS, SONG_ROWS, TABLE_STEPS, TRACK_COUNT,
};
use domtracker_core::sequencer::{PlayMode, TrackPlayhead};
use domtracker_dsp::engine::SCOPE_LEN;
use domtracker_dsp::wavsynth::WAVSYNTH_SHAPES;

use crate::framebuffer::{theme, Color, Framebuffer, COLS, FB_W};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Up,
    Down,
    Left,
    Right,
    Edit,  // M8 EDIT / Gamepad A
    Opt,   // M8 OPT  / Gamepad B
    Shift, // M8 SHIFT / L1
    Play,  // M8 PLAY  / Start
    Alt,   // R1 (Clone / Audition / Quick action)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ButtonState {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub edit: bool,
    pub opt: bool,
    pub shift: bool,
    pub play: bool,
    pub alt: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Project,
    Song,
    Chain,
    Phrase,
    Instrument,
    Table,
    Groove,
    Mixer,
}

impl Screen {
    pub fn title(self) -> &'static str {
        match self {
            Screen::Project => "PROJECT",
            Screen::Song => "SONG",
            Screen::Chain => "CHAIN",
            Screen::Phrase => "PHRASE",
            Screen::Instrument => "INST",
            Screen::Table => "TABLE",
            Screen::Groove => "GROOVE",
            Screen::Mixer => "MIXER",
        }
    }
}

#[derive(Debug, Clone)]
pub enum UiAction {
    TogglePlaySong { start_row: usize },
    TogglePlayPhrase { track: usize, phrase: u8 },
    Audition { track: usize, instrument: u8, note: u8 },
    PreviewWav { path: PathBuf },
    LoadWav { instrument: u8, path: PathBuf },
    StopPreview,
    SaveProject,
    LoadProject,
    ResetDemo,
    None,
}

pub struct UiState {
    pub screen: Screen,
    pub held: ButtonState,
    // Song view cursors
    pub song_track: usize,
    pub song_row: usize,
    pub song_scroll: usize,
    // Chain view
    pub chain_id: u8,
    pub chain_row: usize,
    pub chain_col: usize, // 0=phrase, 1=transpose
    // Phrase view
    pub phrase_id: u8,
    pub phrase_row: usize,
    pub phrase_col: usize, // 0=note, 1=vel, 2=inst, 3=fx1_cmd, 4=fx1_val, 5=fx2_cmd, 6=fx2_val, 7=fx3_cmd, 8=fx3_val
    // Instrument view
    pub inst_id: u8,
    pub inst_row: usize,
    // Table view
    pub table_id: u8,
    pub table_row: usize,
    pub table_col: usize, // 0=trn, 1=vel, 2=fx1c, 3=fx1v, 4=fx2c, 5=fx2v, 6=fx3c, 7=fx3v
    // Groove view
    pub groove_id: u8,
    pub groove_row: usize,
    // Mixer view
    pub mixer_col: usize, // 0..7 = tracks, 8..13 = master/fx
    // Project view
    pub project_row: usize,
    // Last-used values for LSDJ/M8 instant tap-to-insert
    pub last_chain: u8,
    pub last_phrase: u8,
    pub last_note: u8,
    pub last_vel: u8,
    pub last_inst: u8,
    pub last_fx_cmd: FxCmd,
    pub last_fx_val: u8,
    // Status toast
    pub status_msg: String,
    pub status_ttl: u16,
    // Hold-Edit (Z / A) categorized FX Command Picker modal
    pub fx_picker: FxPickerState,
    // In-app D-pad Sample Browser modal
    pub sample_browser: SampleBrowserState,
}

#[derive(Debug, Clone)]
pub struct BrowserEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_parent: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct SampleBrowserState {
    pub open: bool,
    pub target_inst: u8,
    pub dir: PathBuf,
    pub entries: Vec<BrowserEntry>,
    pub cursor: usize,
    pub scroll: usize,
    pub error: Option<String>,
}

impl SampleBrowserState {
    pub fn scan_dir(&mut self, dir: PathBuf) {
        self.dir = dir;
        self.entries.clear();
        self.cursor = 0;
        self.scroll = 0;
        self.error = None;

        if let Some(parent) = self.dir.parent() {
            self.entries.push(BrowserEntry {
                name: "..".to_string(),
                path: parent.to_path_buf(),
                is_dir: true,
                is_parent: true,
                size_bytes: 0,
            });
        }

        match std::fs::read_dir(&self.dir) {
            Ok(rd) => {
                let mut dirs = Vec::new();
                let mut wavs = Vec::new();
                for entry in rd.flatten() {
                    let path = entry.path();
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name.starts_with('.') {
                        continue;
                    }
                    let Ok(meta) = entry.metadata() else {
                        continue;
                    };
                    if meta.is_dir() {
                        dirs.push(BrowserEntry {
                            name,
                            path,
                            is_dir: true,
                            is_parent: false,
                            size_bytes: 0,
                        });
                    } else if meta.is_file() {
                        let is_wav = path
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.eq_ignore_ascii_case("wav"))
                            .unwrap_or(false);
                        if is_wav {
                            wavs.push(BrowserEntry {
                                name,
                                path,
                                is_dir: false,
                                is_parent: false,
                                size_bytes: meta.len(),
                            });
                        }
                    }
                }
                dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                wavs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                self.entries.extend(dirs);
                self.entries.extend(wavs);
            }
            Err(e) => {
                self.error = Some(format!("READ ERR: {e}"));
            }
        }
    }

    pub fn selected(&self) -> Option<&BrowserEntry> {
        self.entries.get(self.cursor)
    }

    pub fn move_cursor(&mut self, delta: i32, visible_rows: usize) {
        if self.entries.is_empty() {
            return;
        }
        let max_idx = (self.entries.len() - 1) as i32;
        self.cursor = (self.cursor as i32 + delta).clamp(0, max_idx) as usize;
        if self.cursor < self.scroll {
            self.scroll = self.cursor;
        } else if self.cursor >= self.scroll + visible_rows {
            self.scroll = self.cursor + 1 - visible_rows;
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct FxPickerState {
    pub open: bool,
    pub in_table: bool,
    pub fx_index: usize,
    pub cat_idx: usize,
    pub row_idx: usize,
    pub resolved_inst: Option<u8>,
    pub original_cmd: FxCmd,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            screen: Screen::Song,
            held: ButtonState::default(),
            song_track: 0,
            song_row: 0,
            song_scroll: 0,
            chain_id: 0,
            chain_row: 0,
            chain_col: 0,
            phrase_id: 0,
            phrase_row: 0,
            phrase_col: 0,
            inst_id: 0,
            inst_row: 0,
            table_id: 0,
            table_row: 0,
            table_col: 0,
            groove_id: 0,
            groove_row: 0,
            mixer_col: 0,
            project_row: 0,
            last_chain: 0,
            last_phrase: 0,
            last_note: 60,
            last_vel: 0x70,
            last_inst: 0,
            last_fx_cmd: FxCmd::Tmb,
            last_fx_val: 0x80,
            status_msg: "SPACE/START:PLAY  SHIFT+DPAD:NAV  Z/A:EDIT".to_string(),
            status_ttl: 300,
            fx_picker: FxPickerState::default(),
            sample_browser: SampleBrowserState::default(),
        }
    }
}

impl UiState {
    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status_msg = msg.into();
        self.status_ttl = 180;
    }

    pub fn tick_frame(&mut self) {
        if self.status_ttl > 0 {
            self.status_ttl -= 1;
        }
    }

    pub fn set_button(&mut self, btn: Button, down: bool, project: &mut Project) -> UiAction {
        match btn {
            Button::Up => self.held.up = down,
            Button::Down => self.held.down = down,
            Button::Left => self.held.left = down,
            Button::Right => self.held.right = down,
            Button::Edit => self.held.edit = down,
            Button::Opt => self.held.opt = down,
            Button::Shift => self.held.shift = down,
            Button::Play => self.held.play = down,
            Button::Alt => self.held.alt = down,
        }
        // Releasing Edit (Z / A) while the FX Picker is open commits the selected FX command!
        if !down {
            if btn == Button::Edit && self.fx_picker.open {
                self.commit_fx_picker(project);
            }
            return UiAction::None;
        }
        self.on_press(btn, project)
    }

    fn resolve_phrase_instrument(&self, project: &Project, phrase_id: u8, row_idx: usize) -> Option<u8> {
        let ph = project.phrases.get(phrase_id as usize)?;
        // Walk backward from the current row to find the most recent instrument on this track
        for r in (0..=row_idx.min(PHRASE_STEPS - 1)).rev() {
            let inst = ph.rows[r].instrument;
            if inst != EMPTY_U8 && (inst as usize) < INSTRUMENT_COUNT {
                return Some(inst);
            }
        }
        // Fallback: if any row in this phrase specifies an instrument, use the first one
        for r in 0..PHRASE_STEPS {
            let inst = ph.rows[r].instrument;
            if inst != EMPTY_U8 && (inst as usize) < INSTRUMENT_COUNT {
                return Some(inst);
            }
        }
        None
    }

    fn resolve_table_instrument(&self, project: &Project, table_id: u8) -> Option<u8> {
        for (i, inst) in project.instruments.iter().enumerate() {
            if inst.default_table == table_id {
                return Some(i as u8);
            }
        }
        if (self.inst_id as usize) < INSTRUMENT_COUNT {
            Some(self.inst_id)
        } else {
            None
        }
    }

    fn picker_inst_kind(&self, project: &Project) -> Option<InstrumentKind> {
        self.fx_picker
            .resolved_inst
            .and_then(|id| project.instruments.get(id as usize))
            .map(|inst| inst.kind)
    }

    fn picker_selected_cmd(&self) -> FxCmd {
        let cat = FxCategory::ALL[self.fx_picker.cat_idx % FxCategory::ALL.len()];
        let cmds = FxCmd::in_category(cat);
        cmds[self.fx_picker.row_idx.min(cmds.len().saturating_sub(1))]
    }

    fn open_fx_picker(&mut self, project: &Project, in_table: bool, fx_index: usize) {
        let original_cmd = if in_table {
            project.tables[self.table_id as usize].rows[self.table_row].fx[fx_index].cmd
        } else {
            project.phrases[self.phrase_id as usize].rows[self.phrase_row].fx[fx_index].cmd
        };
        let resolved_inst = if in_table {
            self.resolve_table_instrument(project, self.table_id)
        } else {
            self.resolve_phrase_instrument(project, self.phrase_id, self.phrase_row)
        };
        let inst_kind = resolved_inst
            .and_then(|id| project.instruments.get(id as usize))
            .map(|i| i.kind);

        // Start cursor on the cell's current command, or last_fx_cmd if empty and valid here
        let start_cmd = if original_cmd != FxCmd::None {
            original_cmd
        } else if self.last_fx_cmd.check_available(inst_kind, in_table).is_ok() {
            self.last_fx_cmd
        } else {
            FxCmd::None
        };

        let cat = start_cmd.category();
        let cat_idx = FxCategory::ALL
            .iter()
            .position(|&c| c == cat)
            .unwrap_or(0);
        let cmds = FxCmd::in_category(cat);
        let row_idx = cmds.iter().position(|&c| c == start_cmd).unwrap_or(0);

        self.fx_picker = FxPickerState {
            open: true,
            in_table,
            fx_index,
            cat_idx,
            row_idx,
            resolved_inst,
            original_cmd,
        };
    }

    fn commit_fx_picker(&mut self, project: &mut Project) {
        self.fx_picker.open = false;
        let chosen = self.picker_selected_cmd();
        let inst_kind = self.picker_inst_kind(project);
        if let Err(reason) = chosen.check_available(inst_kind, self.fx_picker.in_table) {
            self.set_status(format!("{} BLOCKED: {}", chosen.code(), reason));
            return;
        }

        let fi = self.fx_picker.fx_index;
        let slot = if self.fx_picker.in_table {
            &mut project.tables[self.table_id as usize].rows[self.table_row].fx[fi]
        } else {
            &mut project.phrases[self.phrase_id as usize].rows[self.phrase_row].fx[fi]
        };

        let changed = slot.cmd != chosen;
        slot.cmd = chosen;
        if chosen == FxCmd::None {
            slot.val = 0;
            self.set_status("CLEARED FX");
        } else {
            if changed && (self.fx_picker.original_cmd == FxCmd::None || slot.val == 0) {
                slot.val = chosen.default_val();
            }
            self.last_fx_cmd = chosen;
            self.last_fx_val = slot.val;
            self.set_status(format!("SET {} {:02X}", chosen.code(), slot.val));
        }
    }

    pub fn open_sample_browser(&mut self, target_inst: u8, start_dir: Option<&Path>) {
        let dir = if let Some(d) = start_dir {
            d.to_path_buf()
        } else if !self.sample_browser.dir.as_os_str().is_empty() && self.sample_browser.dir.exists()
        {
            self.sample_browser.dir.clone()
        } else {
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
            let samples_sub = cwd.join("samples");
            if samples_sub.is_dir() {
                samples_sub
            } else {
                cwd
            }
        };
        self.sample_browser.target_inst = target_inst;
        self.sample_browser.open = true;
        self.sample_browser.scan_dir(dir);
    }

    fn on_press(&mut self, btn: Button, project: &mut Project) -> UiAction {
        // --- In-app Sample Browser modal ---
        if self.sample_browser.open {
            const VISIBLE: usize = 16;
            match btn {
                Button::Up => {
                    let step = if self.held.shift { -8 } else { -1 };
                    self.sample_browser.move_cursor(step, VISIBLE);
                }
                Button::Down => {
                    let step = if self.held.shift { 8 } else { 1 };
                    self.sample_browser.move_cursor(step, VISIBLE);
                }
                Button::Left => {
                    if let Some(parent) = self.sample_browser.dir.parent().map(|p| p.to_path_buf()) {
                        self.sample_browser.scan_dir(parent);
                    }
                }
                Button::Right | Button::Alt => {
                    if let Some(ent) = self.sample_browser.selected().cloned() {
                        if !ent.is_dir {
                            self.set_status(format!("PREVIEW: {}", ent.name));
                            return UiAction::PreviewWav { path: ent.path };
                        } else if btn == Button::Right {
                            self.sample_browser.scan_dir(ent.path);
                        }
                    }
                }
                Button::Edit => {
                    if let Some(ent) = self.sample_browser.selected().cloned() {
                        if ent.is_dir {
                            self.sample_browser.scan_dir(ent.path);
                        } else {
                            let inst = self.sample_browser.target_inst;
                            self.sample_browser.open = false;
                            self.set_status(format!("LOADING {}", ent.name));
                            return UiAction::LoadWav {
                                instrument: inst,
                                path: ent.path,
                            };
                        }
                    }
                }
                Button::Opt => {
                    self.sample_browser.open = false;
                    return UiAction::StopPreview;
                }
                Button::Play => {
                    return UiAction::TogglePlaySong {
                        start_row: self.song_row,
                    };
                }
                _ => {}
            }
            return UiAction::None;
        }

        // While the hold-Z FX Picker is open, D-pad browses the 6-column categorized grid & Opt clears!
        if self.fx_picker.open {
            match btn {
                Button::Left => {
                    self.fx_picker.cat_idx =
                        (self.fx_picker.cat_idx + FxCategory::ALL.len() - 1) % FxCategory::ALL.len();
                    let len = FxCmd::in_category(FxCategory::ALL[self.fx_picker.cat_idx]).len();
                    self.fx_picker.row_idx = self.fx_picker.row_idx.min(len.saturating_sub(1));
                }
                Button::Right => {
                    self.fx_picker.cat_idx = (self.fx_picker.cat_idx + 1) % FxCategory::ALL.len();
                    let len = FxCmd::in_category(FxCategory::ALL[self.fx_picker.cat_idx]).len();
                    self.fx_picker.row_idx = self.fx_picker.row_idx.min(len.saturating_sub(1));
                }
                Button::Up => {
                    let len = FxCmd::in_category(FxCategory::ALL[self.fx_picker.cat_idx]).len();
                    self.fx_picker.row_idx = (self.fx_picker.row_idx + len - 1) % len;
                }
                Button::Down => {
                    let len = FxCmd::in_category(FxCategory::ALL[self.fx_picker.cat_idx]).len();
                    self.fx_picker.row_idx = (self.fx_picker.row_idx + 1) % len;
                }
                Button::Opt => {
                    // Opt while holding Edit clears the FX slot cleanly
                    let fi = self.fx_picker.fx_index;
                    let slot = if self.fx_picker.in_table {
                        &mut project.tables[self.table_id as usize].rows[self.table_row].fx[fi]
                    } else {
                        &mut project.phrases[self.phrase_id as usize].rows[self.phrase_row].fx[fi]
                    };
                    slot.cmd = FxCmd::None;
                    slot.val = 0;
                    self.fx_picker.open = false;
                    self.set_status("CLEARED FX");
                }
                Button::Play => {
                    return UiAction::TogglePlaySong {
                        start_row: self.song_row,
                    };
                }
                _ => {}
            }
            return UiAction::None;
        }

        // Holding Edit (Z / A) on an FX command cell opens the full categorized FX Picker!
        if btn == Button::Edit && !self.held.shift && !self.held.opt {
            if self.screen == Screen::Phrase && matches!(self.phrase_col, 3 | 5 | 7) {
                self.open_fx_picker(project, false, (self.phrase_col - 3) / 2);
                return UiAction::None;
            }
            if self.screen == Screen::Table && matches!(self.table_col, 2 | 4 | 6) {
                self.open_fx_picker(project, true, (self.table_col - 2) / 2);
                return UiAction::None;
            }
            if self.screen == Screen::Instrument
                && self.inst_row == 1
                && project.instruments[self.inst_id as usize].kind == InstrumentKind::Sampler
            {
                let start_dir = project.instruments[self.inst_id as usize]
                    .sample_path
                    .as_deref()
                    .and_then(|p| Path::new(p).parent());
                self.open_sample_browser(self.inst_id, start_dir);
                return UiAction::None;
            }
        }
        // Play button: Song play or Shift+Play for Phrase solo loop
        if btn == Button::Play {
            if self.held.shift || self.screen == Screen::Phrase {
                return UiAction::TogglePlayPhrase {
                    track: self.song_track,
                    phrase: self.phrase_id,
                };
            }
            return UiAction::TogglePlaySong {
                start_row: self.song_row,
            };
        }

        // M8 / LSDJ Screen Navigation Map: SHIFT + D-PAD
        if self.held.shift {
            match btn {
                Button::Left | Button::Right | Button::Up | Button::Down => {
                    self.navigate_screen(btn, project);
                    return UiAction::None;
                }
                Button::Edit => {
                    // Clone chain or phrase into next empty slot
                    return self.clone_under_cursor(project);
                }
                Button::Opt if self.screen == Screen::Mixer && self.mixer_col < TRACK_COUNT => {
                    let t = self.mixer_col;
                    project.mixer.track_solo[t] = !project.mixer.track_solo[t];
                    self.set_status(format!("TRACK {} SOLO {}", t + 1, project.mixer.track_solo[t]));
                    return UiAction::None;
                }
                _ => {}
            }
        }

        // OPT + EDIT = Clear/Cut cell (classic LSDJ/M8 B+A)
        if (btn == Button::Edit && self.held.opt) || (btn == Button::Opt && self.held.edit) {
            self.clear_cell(project);
            return UiAction::None;
        }

        // Quick audition with Alt/R1 on Instrument or Phrase screen
        if btn == Button::Alt {
            let inst = if self.screen == Screen::Instrument {
                self.inst_id
            } else {
                self.last_inst
            };
            return UiAction::Audition {
                track: self.song_track,
                instrument: inst,
                note: self.last_note,
            };
        }

        // EDIT + D-PAD = Adjust value under cursor (Left/Right = fine ±1, Up/Down = coarse ±16/octave)
        if self.held.edit {
            match btn {
                Button::Right => return self.adjust_value(project, 1, false),
                Button::Left => return self.adjust_value(project, -1, false),
                Button::Up => return self.adjust_value(project, 1, true),
                Button::Down => return self.adjust_value(project, -1, true),
                Button::Edit => return self.tap_edit(project),
                _ => {}
            }
        }

        // Mixer single-button mute with Opt
        if btn == Button::Opt && self.screen == Screen::Mixer && self.mixer_col < TRACK_COUNT {
            let t = self.mixer_col;
            project.mixer.track_muted[t] = !project.mixer.track_muted[t];
            self.set_status(format!(
                "TRACK {} {}",
                t + 1,
                if project.mixer.track_muted[t] { "MUTED" } else { "UNMUTED" }
            ));
            return UiAction::None;
        }

        // Plain D-pad cursor movement
        match btn {
            Button::Up => self.move_cursor(0, -1, project),
            Button::Down => self.move_cursor(0, 1, project),
            Button::Left => self.move_cursor(-1, 0, project),
            Button::Right => self.move_cursor(1, 0, project),
            _ => {}
        }
        UiAction::None
    }

    fn navigate_screen(&mut self, dir: Button, project: &Project) {
        self.screen = match (self.screen, dir) {
            // Core horizontal chain: SONG <-> CHAIN <-> PHRASE <-> INSTRUMENT <-> TABLE
            (Screen::Song, Button::Right) => {
                let c = project.song[self.song_row][self.song_track];
                if c != EMPTY_U8 {
                    self.chain_id = c;
                }
                Screen::Chain
            }
            (Screen::Song, Button::Up) => Screen::Project,
            (Screen::Song, Button::Down) => Screen::Mixer,

            (Screen::Chain, Button::Left) => Screen::Song,
            (Screen::Chain, Button::Right) => {
                let ph = project.chains[self.chain_id as usize].rows[self.chain_row].phrase;
                if ph != EMPTY_U8 {
                    self.phrase_id = ph;
                }
                Screen::Phrase
            }
            (Screen::Chain, Button::Down) => Screen::Mixer,
            (Screen::Chain, Button::Up) => Screen::Project,

            (Screen::Phrase, Button::Left) => Screen::Chain,
            (Screen::Phrase, Button::Right) => {
                let row = project.phrases[self.phrase_id as usize].rows[self.phrase_row];
                if row.instrument != EMPTY_U8 && (row.instrument as usize) < INSTRUMENT_COUNT {
                    self.inst_id = row.instrument;
                }
                Screen::Instrument
            }
            (Screen::Phrase, Button::Up) => Screen::Groove,
            (Screen::Phrase, Button::Down) => Screen::Mixer,

            (Screen::Instrument, Button::Left) => Screen::Phrase,
            (Screen::Instrument, Button::Right) => Screen::Table,
            (Screen::Instrument, Button::Down) => Screen::Mixer,
            (Screen::Instrument, Button::Up) => Screen::Groove,

            (Screen::Table, Button::Left) => Screen::Instrument,
            (Screen::Table, Button::Down) => Screen::Mixer,

            (Screen::Project, Button::Down) => Screen::Song,
            (Screen::Project, Button::Right) => Screen::Groove,

            (Screen::Groove, Button::Down) => Screen::Phrase,
            (Screen::Groove, Button::Left) => Screen::Project,

            (Screen::Mixer, Button::Up) => Screen::Song,
            (s, _) => s,
        };
    }

    fn move_cursor(&mut self, dx: i32, dy: i32, project: &Project) {
        match self.screen {
            Screen::Song => {
                self.song_track = (self.song_track as i32 + dx).rem_euclid(TRACK_COUNT as i32) as usize;
                self.song_row = (self.song_row as i32 + dy).clamp(0, (SONG_ROWS - 1) as i32) as usize;
                if self.song_row < self.song_scroll {
                    self.song_scroll = self.song_row;
                } else if self.song_row >= self.song_scroll + 16 {
                    self.song_scroll = self.song_row - 15;
                }
            }
            Screen::Chain => {
                self.chain_col = (self.chain_col as i32 + dx).clamp(0, 1) as usize;
                self.chain_row = (self.chain_row as i32 + dy).rem_euclid(CHAIN_STEPS as i32) as usize;
            }
            Screen::Phrase => {
                self.phrase_col = (self.phrase_col as i32 + dx).clamp(0, 8) as usize;
                self.phrase_row = (self.phrase_row as i32 + dy).rem_euclid(PHRASE_STEPS as i32) as usize;
            }
            Screen::Instrument => {
                if dx != 0 {
                    self.inst_id = (self.inst_id as i32 + dx).rem_euclid(INSTRUMENT_COUNT as i32) as u8;
                }
                let max_row = if project.instruments[self.inst_id as usize].kind == InstrumentKind::Sampler {
                    16
                } else {
                    15
                };
                self.inst_row = (self.inst_row as i32 + dy).clamp(0, max_row) as usize;
            }
            Screen::Table => {
                self.table_col = (self.table_col as i32 + dx).clamp(0, 7) as usize;
                self.table_row = (self.table_row as i32 + dy).rem_euclid(TABLE_STEPS as i32) as usize;
            }
            Screen::Groove => {
                if dx != 0 {
                    self.groove_id = (self.groove_id as i32 + dx).rem_euclid(32) as u8;
                }
                self.groove_row = (self.groove_row as i32 + dy).rem_euclid(16) as usize;
            }
            Screen::Mixer => {
                self.mixer_col = (self.mixer_col as i32 + dx + dy).clamp(0, 13) as usize;
            }
            Screen::Project => {
                self.project_row = (self.project_row as i32 + dy).clamp(0, 4) as usize;
            }
        }
    }

    fn tap_edit(&mut self, project: &mut Project) -> UiAction {
        match self.screen {
            Screen::Song => {
                let cur = project.song[self.song_row][self.song_track];
                if cur == EMPTY_U8 {
                    let c = project.next_unused_chain().unwrap_or(self.last_chain);
                    project.song[self.song_row][self.song_track] = c;
                    self.last_chain = c;
                    self.chain_id = c;
                } else {
                    self.last_chain = cur;
                    self.chain_id = cur;
                }
            }
            Screen::Chain => {
                if self.chain_col == 0 {
                    let cur = project.chains[self.chain_id as usize].rows[self.chain_row].phrase;
                    if cur == EMPTY_U8 {
                        let ph = project.next_unused_phrase().unwrap_or(self.last_phrase);
                        project.chains[self.chain_id as usize].rows[self.chain_row].phrase = ph;
                        self.last_phrase = ph;
                        self.phrase_id = ph;
                    } else {
                        self.last_phrase = cur;
                        self.phrase_id = cur;
                    }
                }
            }
            Screen::Phrase => {
                let row = &mut project.phrases[self.phrase_id as usize].rows[self.phrase_row];
                match self.phrase_col {
                    0 => {
                        if row.note == EMPTY_U8 {
                            row.note = self.last_note;
                            if row.instrument == EMPTY_U8 {
                                row.instrument = self.last_inst;
                            }
                            if row.velocity == EMPTY_U8 {
                                row.velocity = self.last_vel;
                            }
                            return UiAction::Audition {
                                track: self.song_track,
                                instrument: row.instrument,
                                note: row.note,
                            };
                        } else if row.note != NOTE_OFF {
                            self.last_note = row.note;
                            return UiAction::Audition {
                                track: self.song_track,
                                instrument: if row.instrument != EMPTY_U8 {
                                    row.instrument
                                } else {
                                    self.last_inst
                                },
                                note: row.note,
                            };
                        }
                    }
                    1 => {
                        if row.velocity == EMPTY_U8 {
                            row.velocity = self.last_vel;
                        } else {
                            self.last_vel = row.velocity;
                        }
                    }
                    2 => {
                        if row.instrument == EMPTY_U8 {
                            row.instrument = self.last_inst;
                        } else {
                            self.last_inst = row.instrument;
                        }
                    }
                    3 | 5 | 7 => {
                        let fi = (self.phrase_col - 3) / 2;
                        if row.fx[fi].cmd == FxCmd::None {
                            row.fx[fi].cmd = self.last_fx_cmd;
                            row.fx[fi].val = self.last_fx_val;
                        } else {
                            self.last_fx_cmd = row.fx[fi].cmd;
                            self.last_fx_val = row.fx[fi].val;
                        }
                    }
                    4 | 6 | 8 => {
                        let fi = (self.phrase_col - 3) / 2;
                        self.last_fx_val = row.fx[fi].val;
                    }
                    _ => {}
                }
            }
            Screen::Instrument => {
                return UiAction::Audition {
                    track: self.song_track,
                    instrument: self.inst_id,
                    note: self.last_note,
                };
            }
            Screen::Project => match self.project_row {
                1 => {
                    self.set_status("SAVED domtracker.dtr");
                    return UiAction::SaveProject;
                }
                2 => {
                    self.set_status("LOADED domtracker.dtr");
                    return UiAction::LoadProject;
                }
                3 => {
                    self.set_status("DEMO PROJECT RESTORED");
                    return UiAction::ResetDemo;
                }
                _ => {}
            },
            _ => {}
        }
        UiAction::None
    }

    fn adjust_value(&mut self, project: &mut Project, sign: i32, coarse: bool) -> UiAction {
        let step = if coarse { sign * 16 } else { sign };
        match self.screen {
            Screen::Song => {
                let cell = &mut project.song[self.song_row][self.song_track];
                let base = if *cell == EMPTY_U8 { self.last_chain as i32 } else { *cell as i32 };
                let next = (base + step).clamp(0, 0xFE) as u8;
                *cell = next;
                self.last_chain = next;
                self.chain_id = next;
            }
            Screen::Chain => {
                let row = &mut project.chains[self.chain_id as usize].rows[self.chain_row];
                if self.chain_col == 0 {
                    let base = if row.phrase == EMPTY_U8 {
                        self.last_phrase as i32
                    } else {
                        row.phrase as i32
                    };
                    let next = (base + step).clamp(0, 0xFE) as u8;
                    row.phrase = next;
                    self.last_phrase = next;
                    self.phrase_id = next;
                } else {
                    let s = if coarse { sign * 12 } else { sign };
                    row.transpose = (row.transpose as i32 + s).clamp(-48, 48) as i8;
                }
            }
            Screen::Phrase => {
                let row = &mut project.phrases[self.phrase_id as usize].rows[self.phrase_row];
                match self.phrase_col {
                    0 => {
                        let s = if coarse { sign * 12 } else { sign };
                        let base = if row.note >= 128 { self.last_note as i32 } else { row.note as i32 };
                        let next = (base + s).clamp(0, 127) as u8;
                        row.note = next;
                        self.last_note = next;
                        if row.instrument == EMPTY_U8 {
                            row.instrument = self.last_inst;
                        }
                        return UiAction::Audition {
                            track: self.song_track,
                            instrument: row.instrument,
                            note: next,
                        };
                    }
                    1 => {
                        let base = if row.velocity == EMPTY_U8 {
                            self.last_vel as i32
                        } else {
                            row.velocity as i32
                        };
                        let next = (base + step).clamp(0, 0x7F) as u8;
                        row.velocity = next;
                        self.last_vel = next;
                    }
                    2 => {
                        let base = if row.instrument == EMPTY_U8 {
                            self.last_inst as i32
                        } else {
                            row.instrument as i32
                        };
                        let next = (base + step).clamp(0, (INSTRUMENT_COUNT - 1) as i32) as u8;
                        row.instrument = next;
                        self.last_inst = next;
                    }
                    3 | 5 | 7 => {
                        let fi = (self.phrase_col - 3) / 2;
                        let delta = if coarse { sign * 4 } else { sign };
                        row.fx[fi].cmd = row.fx[fi].cmd.step(delta);
                        self.last_fx_cmd = row.fx[fi].cmd;
                    }
                    4 | 6 | 8 => {
                        let fi = (self.phrase_col - 3) / 2;
                        let next = (row.fx[fi].val as i32 + step).clamp(0, 255) as u8;
                        row.fx[fi].val = next;
                        self.last_fx_val = next;
                    }
                    _ => {}
                }
            }
            Screen::Instrument => {
                let inst = &mut project.instruments[self.inst_id as usize];
                let adj_u8 = |v: &mut u8| {
                    *v = (*v as i32 + step).clamp(0, 255) as u8;
                };
                if inst.kind == InstrumentKind::Sampler {
                    match self.inst_row {
                        0 => inst.kind = inst.kind.step(sign),
                        1 => {
                            // Row 1 = SAMPLE (pressing Z opens Sample Browser; no-op on Z+arrows)
                        }
                        2 => inst.beat_sync = inst.beat_sync.step(sign),
                        3 => {
                            let d = if coarse { sign * 16 } else { sign };
                            inst.sync_lines = (inst.sync_lines as i32 + d).clamp(1, 512) as u16;
                        }
                        4 => {
                            let d = if coarse { sign * 8 } else { sign };
                            inst.slices = (inst.slices as i32 + d).clamp(0, 64) as u8;
                        }
                        5 => inst.play_mode = inst.play_mode.step(sign),
                        6 => adj_u8(&mut inst.env_attack),
                        7 => adj_u8(&mut inst.env_hold),
                        8 => adj_u8(&mut inst.env_decay),
                        9 => inst.filter_mode = inst.filter_mode.step(sign),
                        10 => adj_u8(&mut inst.cutoff),
                        11 => adj_u8(&mut inst.resonance),
                        12 => adj_u8(&mut inst.volume),
                        13 => adj_u8(&mut inst.pan),
                        14 => adj_u8(&mut inst.chorus_send),
                        15 => adj_u8(&mut inst.delay_send),
                        16 => adj_u8(&mut inst.reverb_send),
                        _ => {}
                    }
                } else {
                    match self.inst_row {
                        0 => {
                            inst.kind = inst.kind.step(sign);
                            if inst.kind == InstrumentKind::Sampler
                                && inst.sample_slot.is_none()
                                && !project.samples.is_empty()
                            {
                                inst.sample_slot = Some(0);
                                inst.sample_name = project.samples[0].name.clone();
                            }
                        }
                        1 => match inst.kind {
                            InstrumentKind::Macrosynth => {
                                let d = if coarse { sign * 8 } else { sign };
                                inst.shape = (inst.shape as i32 + d).rem_euclid(48) as u8;
                            }
                            InstrumentKind::Wavsynth => {
                                inst.shape = (inst.shape as i32 + sign).rem_euclid(8) as u8;
                            }
                            _ => {}
                        },
                        2 => adj_u8(&mut inst.timbre),
                        3 => adj_u8(&mut inst.color),
                        4 => inst.transpose = (inst.transpose as i32 + sign).clamp(-48, 48) as i8,
                        5 => adj_u8(&mut inst.env_attack),
                        6 => adj_u8(&mut inst.env_hold),
                        7 => adj_u8(&mut inst.env_decay),
                        8 => inst.filter_mode = inst.filter_mode.step(sign),
                        9 => adj_u8(&mut inst.cutoff),
                        10 => adj_u8(&mut inst.resonance),
                        11 => adj_u8(&mut inst.volume),
                        12 => adj_u8(&mut inst.pan),
                        13 => adj_u8(&mut inst.chorus_send),
                        14 => adj_u8(&mut inst.delay_send),
                        15 => adj_u8(&mut inst.reverb_send),
                        _ => {}
                    }
                }
                return UiAction::Audition {
                    track: self.song_track,
                    instrument: self.inst_id,
                    note: self.last_note,
                };
            }
            Screen::Table => {
                let row = &mut project.tables[self.table_id as usize].rows[self.table_row];
                match self.table_col {
                    0 => {
                        let s = if coarse { sign * 12 } else { sign };
                        row.transpose = (row.transpose as i32 + s).clamp(-48, 48) as i8;
                    }
                    1 => {
                        let base = if row.velocity == EMPTY_U8 { 0x60 } else { row.velocity as i32 };
                        row.velocity = (base + step).clamp(0, 0x7F) as u8;
                    }
                    2 | 4 | 6 => {
                        let fi = (self.table_col - 2) / 2;
                        row.fx[fi].cmd = row.fx[fi].cmd.step(sign);
                    }
                    3 | 5 | 7 => {
                        let fi = (self.table_col - 2) / 2;
                        row.fx[fi].val = (row.fx[fi].val as i32 + step).clamp(0, 255) as u8;
                    }
                    _ => {}
                }
            }
            Screen::Groove => {
                let g = &mut project.grooves[self.groove_id as usize];
                g.steps[self.groove_row] =
                    (g.steps[self.groove_row] as i32 + sign).clamp(0, 32) as u8;
            }
            Screen::Mixer => match self.mixer_col {
                0..=7 => {
                    let v = &mut project.mixer.track_volume[self.mixer_col];
                    *v = (*v as i32 + step).clamp(0, 255) as u8;
                }
                8 => {
                    project.mixer.master_volume =
                        (project.mixer.master_volume as i32 + step).clamp(0, 255) as u8;
                }
                9 => {
                    project.mixer.chorus_depth =
                        (project.mixer.chorus_depth as i32 + step).clamp(0, 255) as u8;
                }
                10 => {
                    project.mixer.delay_time =
                        (project.mixer.delay_time as i32 + sign).clamp(1, 16) as u8;
                }
                11 => {
                    project.mixer.delay_feedback =
                        (project.mixer.delay_feedback as i32 + step).clamp(0, 255) as u8;
                }
                12 => {
                    project.mixer.reverb_size =
                        (project.mixer.reverb_size as i32 + step).clamp(0, 255) as u8;
                }
                13 => {
                    project.mixer.reverb_damp =
                        (project.mixer.reverb_damp as i32 + step).clamp(0, 255) as u8;
                }
                _ => {}
            },
            Screen::Project => {
                if self.project_row == 0 {
                    let delta = if coarse { sign as f32 * 10.0 } else { sign as f32 };
                    project.bpm = (project.bpm + delta).clamp(40.0, 255.0);
                }
            }
        }
        UiAction::None
    }

    fn clear_cell(&mut self, project: &mut Project) {
        match self.screen {
            Screen::Song => {
                let c = project.song[self.song_row][self.song_track];
                if c != EMPTY_U8 {
                    self.last_chain = c;
                }
                project.song[self.song_row][self.song_track] = EMPTY_U8;
            }
            Screen::Chain => {
                let row = &mut project.chains[self.chain_id as usize].rows[self.chain_row];
                if self.chain_col == 0 {
                    row.phrase = EMPTY_U8;
                } else {
                    row.transpose = 0;
                }
            }
            Screen::Phrase => {
                let row = &mut project.phrases[self.phrase_id as usize].rows[self.phrase_row];
                match self.phrase_col {
                    0 => row.note = EMPTY_U8,
                    1 => row.velocity = EMPTY_U8,
                    2 => row.instrument = EMPTY_U8,
                    3..=8 => {
                        let fi = (self.phrase_col - 3) / 2;
                        row.fx[fi].cmd = FxCmd::None;
                        row.fx[fi].val = 0;
                    }
                    _ => {}
                }
            }
            Screen::Table => {
                let row = &mut project.tables[self.table_id as usize].rows[self.table_row];
                match self.table_col {
                    0 => row.transpose = 0,
                    1 => row.velocity = EMPTY_U8,
                    2..=7 => {
                        let fi = (self.table_col - 2) / 2;
                        row.fx[fi].cmd = FxCmd::None;
                        row.fx[fi].val = 0;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn clone_under_cursor(&mut self, project: &mut Project) -> UiAction {
        match self.screen {
            Screen::Song => {
                let cur = project.song[self.song_row][self.song_track];
                if cur != EMPTY_U8 {
                    if let Some(dst) = project.next_unused_chain() {
                        project.chains[dst as usize] = project.chains[cur as usize].clone();
                        project.song[self.song_row][self.song_track] = dst;
                        self.chain_id = dst;
                        self.last_chain = dst;
                        self.set_status(format!("CLONED CH {:02X} -> {:02X}", cur, dst));
                    }
                }
            }
            Screen::Chain => {
                let cur = project.chains[self.chain_id as usize].rows[self.chain_row].phrase;
                if cur != EMPTY_U8 {
                    if let Some(dst) = project.next_unused_phrase() {
                        project.phrases[dst as usize] = project.phrases[cur as usize].clone();
                        project.chains[self.chain_id as usize].rows[self.chain_row].phrase = dst;
                        self.phrase_id = dst;
                        self.last_phrase = dst;
                        self.set_status(format!("CLONED PH {:02X} -> {:02X}", cur, dst));
                    }
                }
            }
            _ => {}
        }
        UiAction::None
    }

    pub fn render(
        &self,
        fb: &mut Framebuffer,
        project: &Project,
        play_mode: PlayMode,
        playheads: &[TrackPlayhead; TRACK_COUNT],
        peaks: &[f32; TRACK_COUNT],
        scope: &[f32; SCOPE_LEN],
    ) {
        fb.clear(theme::BG);

        // --- Full-width Header Bar (y = 0..20) with Background Waveform ---
        fb.fill_rect(0, 0, FB_W, 20, theme::BG_BAR);
        fb.fill_rect(0, 10, FB_W, 1, Color(19, 23, 32)); // subtle zero-crossing hairline

        // Continuous full-width waveform trace behind all header text
        let mut prev_y: usize = 10;
        for x in 0..FB_W {
            let pos = (x as f32 * (SCOPE_LEN - 1) as f32) / (FB_W - 1) as f32;
            let i0 = pos.floor() as usize;
            let i1 = (i0 + 1).min(SCOPE_LEN - 1);
            let frac = pos - i0 as f32;
            let s = ((scope[i0] * (1.0 - frac) + scope[i1] * frac) * 1.45).clamp(-1.0, 1.0);
            let y = (10.0 - s * 8.5).clamp(1.0, 18.0).round() as usize;
            if y != 10 {
                fb.blend_line_v(x, 10, y, theme::SCOPE_FILL, 115);
            }
            if x > 0 {
                fb.blend_line_v(x, prev_y, y, theme::SCOPE_TRACE, 175);
            } else {
                fb.blend_pixel(x, y, theme::SCOPE_TRACE, 175);
            }
            prev_y = y;
        }
        fb.fill_rect(0, 20, FB_W, 1, theme::BORDER);

        // Clean, optically centered header typography (py = 6 inside 20px bar)
        let title = self.screen.title();
        let mut x_cur = 7usize;
        fb.draw_str_px(x_cur, 6, title, theme::FG_HEADER, None);
        x_cur += title.len() * 6;

        let sub_id: Option<String> = match self.screen {
            Screen::Chain => Some(format!("{:02X}", self.chain_id)),
            Screen::Phrase => Some(format!("{:02X}", self.phrase_id)),
            Screen::Instrument => Some(format!("{:02X}", self.inst_id)),
            Screen::Table => Some(format!("{:02X}", self.table_id)),
            Screen::Groove => Some(format!("{:02X}", self.groove_id)),
            _ => None,
        };
        if let Some(id) = sub_id {
            x_cur += 5;
            fb.draw_str_px(x_cur, 6, &id, theme::ACCENT, None);
            x_cur += id.len() * 6;
        }

        // Subtle divider + project name
        x_cur += 7;
        fb.fill_rect(x_cur, 6, 1, 8, theme::BORDER_HI);
        x_cur += 7;
        let proj_col = if self.screen == Screen::Song {
            theme::FG
        } else {
            Color(160, 170, 190)
        };
        fb.draw_str_px(x_cur, 6, &project.name, proj_col, None);

        // Right-aligned transport + BPM cluster
        let (play_tag, play_col, is_playing) = match play_mode {
            PlayMode::Stopped => ("STOP", theme::FG_DIM, false),
            PlayMode::Song => ("PLAY", theme::PLAYHEAD, true),
            PlayMode::Chain { .. } => ("CHN", theme::PLAYHEAD, true),
            PlayMode::Phrase { .. } => ("PHR", theme::PLAYHEAD, true),
        };
        // Status indicator dot/pip (symmetric 7px right margin matching left margin)
        if is_playing {
            // Tiny crisp 3x5 play arrow
            fb.fill_rect(228, 7, 1, 5, play_col);
            fb.fill_rect(229, 8, 1, 3, play_col);
            fb.fill_rect(230, 9, 1, 1, play_col);
        } else {
            fb.fill_rect(228, 8, 3, 3, theme::FG_MUTED);
        }
        fb.draw_str_px(235, 6, play_tag, play_col, None);

        // Vertical hairline between transport and BPM
        fb.fill_rect(266, 6, 1, 8, theme::BORDER_HI);

        // Right-aligned BPM readout (ends cleanly at x=313, matching 7px left margin)
        let bpm_num = format!("{:3.0}", project.bpm);
        fb.draw_str_px(274, 6, &bpm_num, theme::FG, None);
        fb.draw_str_px(295, 6, "BPM", theme::FG_DIM, None);

        // Main view area (rows 2..20)
        match self.screen {
            Screen::Song => self.render_song(fb, project, playheads),
            Screen::Chain => self.render_chain(fb, project, playheads),
            Screen::Phrase => self.render_phrase(fb, project, playheads),
            Screen::Instrument => self.render_instrument(fb, project),
            Screen::Table => self.render_table(fb, project),
            Screen::Groove => self.render_groove(fb, project),
            Screen::Mixer => self.render_mixer(fb, project, peaks),
            Screen::Project => self.render_project(fb, project),
        }

        // If the Sample Browser modal is open, render it full-screen!
        if self.sample_browser.open {
            self.render_sample_browser(fb);
            return;
        }

        // If the hold-Z FX Picker modal is open, render it full-screen over the tracker!
        if self.fx_picker.open {
            self.render_fx_picker(fb, project);
            return;
        }

        // Compact hardware screen map in bottom-right corner
        self.render_minimap(fb);

        // Refined bottom status & context help bar (y = 217..240)
        fb.fill_rect(0, 217, FB_W, 1, theme::BORDER);
        fb.fill_rect(0, 218, FB_W, 22, theme::BG_BAR);
        let help = self.context_help(project);
        fb.draw_str_px(7, 221, &help, theme::ACCENT_2, None);
        if self.status_ttl > 0 {
            fb.draw_str_px(7, 231, &self.status_msg, theme::FG_DIM, None);
        } else {
            fb.draw_str_px(
                7,
                231,
                "SHIFT+DPAD:MAP  Z+DPAD:EDIT  X+Z:CLR  SPC:PLAY",
                theme::FG_DIM,
                None,
            );
        }
    }

    fn render_minimap(&self, fb: &mut Framebuffer) {
        // Compact 49x35 px hardware node-tile map in the bottom-right corner
        let box_x = 264usize;
        let box_y = 176usize;
        let box_w = 49usize;
        let box_h = 35usize;
        fb.fill_rect(box_x, box_y, box_w, box_h, theme::BG_CARD);
        fb.draw_rect_outline(box_x, box_y, box_w, box_h, theme::BORDER);

        // 5x3 grid of 7x7 node tiles (step_x = 9, step_y = 10)
        let ox = box_x + 4;
        let oy = box_y + 4;
        let pos = |col: usize, row: usize| -> (usize, usize) { (ox + col * 9, oy + row * 10) };

        let nodes: [(usize, usize, char, Screen); 8] = [
            (0, 0, 'P', Screen::Project),
            (2, 0, 'G', Screen::Groove),
            (0, 1, 'S', Screen::Song),
            (1, 1, 'C', Screen::Chain),
            (2, 1, 'P', Screen::Phrase),
            (3, 1, 'I', Screen::Instrument),
            (4, 1, 'T', Screen::Table),
            (2, 2, 'M', Screen::Mixer),
        ];

        // Draw crisp 1px circuit connectors between adjacent Shift+D-pad neighbors
        let edges: [(Screen, Screen, usize, usize, usize, usize); 8] = [
            // Top horizontal: Project <-> Groove
            (Screen::Project, Screen::Groove, ox + 7, oy + 3, 11, 1),
            // Main horizontal spine: S-C, C-P, P-I, I-T
            (Screen::Song, Screen::Chain, ox + 7, oy + 13, 2, 1),
            (Screen::Chain, Screen::Phrase, ox + 16, oy + 13, 2, 1),
            (Screen::Phrase, Screen::Instrument, ox + 25, oy + 13, 2, 1),
            (Screen::Instrument, Screen::Table, ox + 34, oy + 13, 2, 1),
            // Vertical links: Project-Song, Groove-Phrase, Phrase-Mixer
            (Screen::Project, Screen::Song, ox + 3, oy + 7, 1, 3),
            (Screen::Groove, Screen::Phrase, ox + 21, oy + 7, 1, 3),
            (Screen::Phrase, Screen::Mixer, ox + 21, oy + 17, 1, 3),
        ];

        for (a, b, ex, ey, ew, eh) in edges {
            let lit = self.screen == a || self.screen == b;
            let col = if lit {
                Color(64, 118, 140)
            } else {
                Color(34, 40, 56)
            };
            fb.fill_rect(ex, ey, ew, eh, col);
        }

        // Draw 7x7 node tiles with centered 3x5 micro glyphs
        for (nc, nr, ch, scr) in nodes {
            let (nx, ny) = pos(nc, nr);
            if self.screen == scr {
                fb.fill_rect(nx, ny, 7, 7, theme::FG_HEADER);
                fb.draw_micro_char(nx + 2, ny + 1, ch, theme::BG);
            } else {
                fb.fill_rect(nx, ny, 7, 7, Color(19, 22, 31));
                fb.draw_rect_outline(nx, ny, 7, 7, Color(42, 50, 68));
                fb.draw_micro_char(nx + 2, ny + 1, ch, Color(108, 120, 144));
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
                    return format!(
                        "I{:02X} {} {}",
                        row.instrument,
                        inst.kind.name(),
                        inst.name
                    );
                }
                "PHRASE: NOTE VEL INST FX1 FX2 FX3".to_string()
            }
            Screen::Instrument => {
                let inst = &project.instruments[self.inst_id as usize];
                match inst.kind {
                    InstrumentKind::Macrosynth => {
                        format!(
                            "BRAIDS {:02X}: {}  (R1/ALT=AUDITION)",
                            inst.shape,
                            SHAPE_NAMES[(inst.shape as usize) % SHAPE_NAMES.len()]
                        )
                    }
                    InstrumentKind::Sampler => {
                        if self.inst_row == 1 {
                            "PRESS Z/A: BROWSE .WAV SAMPLES  (R1: AUDITION)".to_string()
                        } else {
                            format!(
                                "RENOISE BEAT SYNC: {} ({} LINES)",
                                inst.beat_sync.name(),
                                inst.sync_lines
                            )
                        }
                    }
                    _ => "L/R:SWITCH INST  Z+DPAD:EDIT  ALT:AUDITION".to_string(),
                }
            }
            Screen::Mixer => "Z+DPAD:LEVEL  X/B:MUTE  SHIFT+X:SOLO".to_string(),
            _ => format!(
                "TRK {}  CH:{:02X} PH:{:02X} IN:{:02X}",
                self.song_track + 1,
                self.chain_id,
                self.phrase_id,
                self.inst_id
            ),
        }
    }

    fn render_song(
        &self,
        fb: &mut Framebuffer,
        project: &Project,
        playheads: &[TrackPlayhead; TRACK_COUNT],
    ) {
        fb.draw_str(1, 2, "ROW  1   2   3   4   5   6   7   8", theme::FG_DIM, None);
        fb.fill_rect(6, 33, 212, 1, theme::BORDER);
        for t in 0..TRACK_COUNT {
            if project.mixer.track_muted[t] {
                fb.draw_str(5 + t * 4, 2, "M", theme::MUTED, None);
            } else if project.mixer.track_solo[t] {
                fb.draw_str(5 + t * 4, 2, "S", theme::ACCENT, None);
            }
        }
        for i in 0..16usize {
            let r = self.song_scroll + i;
            if r >= SONG_ROWS {
                break;
            }
            let y = 4 + i;
            if i % 4 == 0 {
                fb.fill_rect(6, y * 10, 212, 10, theme::BG_ROW_ALT);
            }
            fb.draw_str(1, y, &format!("{:02X}", r), theme::FG_DIM, None);
            for t in 0..TRACK_COUNT {
                let c = project.song[r][t];
                let txt = if c == EMPTY_U8 {
                    "--".to_string()
                } else {
                    format!("{:02X}", c)
                };
                let is_cur = r == self.song_row && t == self.song_track;
                let is_play = playheads[t].active && playheads[t].song_row == r;
                let fg = if is_cur {
                    theme::CURSOR_FG
                } else if is_play {
                    theme::PLAYHEAD
                } else if c == EMPTY_U8 {
                    theme::FG_DIM
                } else {
                    theme::FG
                };
                let bg = if is_cur { Some(theme::CURSOR_BG) } else { None };
                if is_play && !is_cur {
                    fb.draw_str(4 + t * 4, y, ">", theme::PLAYHEAD, None);
                }
                fb.draw_str(5 + t * 4, y, &txt, fg, bg);
            }
        }
    }

    fn render_chain(
        &self,
        fb: &mut Framebuffer,
        project: &Project,
        playheads: &[TrackPlayhead; TRACK_COUNT],
    ) {
        fb.draw_str(1, 2, "STEP  PHR  TRN", theme::FG_DIM, None);
        fb.fill_rect(6, 33, 120, 1, theme::BORDER);
        let chain = &project.chains[self.chain_id as usize];
        for r in 0..CHAIN_STEPS {
            let y = 4 + r;
            let row = chain.rows[r];
            let playing = playheads
                .iter()
                .any(|p| p.active && p.chain == self.chain_id && p.chain_row == r);
            fb.draw_str(
                1,
                y,
                &format!("{:X}", r),
                if playing { theme::PLAYHEAD } else { theme::FG_DIM },
                None,
            );
            if playing {
                fb.draw_str(3, y, ">", theme::PLAYHEAD, None);
            }
            let ph_txt = if row.phrase == EMPTY_U8 {
                "--".to_string()
            } else {
                format!("{:02X}", row.phrase)
            };
            let tr_txt = format!("{:+03}", row.transpose);
            let cur_p = r == self.chain_row && self.chain_col == 0;
            let cur_t = r == self.chain_row && self.chain_col == 1;
            fb.draw_str(
                7,
                y,
                &ph_txt,
                if cur_p { theme::CURSOR_FG } else { theme::FG },
                if cur_p { Some(theme::CURSOR_BG) } else { None },
            );
            fb.draw_str(
                12,
                y,
                &tr_txt,
                if cur_t { theme::CURSOR_FG } else { theme::ACCENT },
                if cur_t { Some(theme::CURSOR_BG) } else { None },
            );
        }
    }

    fn render_phrase(
        &self,
        fb: &mut Framebuffer,
        project: &Project,
        playheads: &[TrackPlayhead; TRACK_COUNT],
    ) {
        fb.draw_str(
            1,
            2,
            "ST NOTE VL IN FX1    FX2    FX3",
            theme::FG_DIM,
            None,
        );
        fb.fill_rect(6, 33, 210, 1, theme::BORDER);
        let ph = &project.phrases[self.phrase_id as usize];
        for r in 0..PHRASE_STEPS {
            let y = 4 + r;
            if r % 4 == 0 {
                fb.fill_rect(6, y * 10, 210, 10, theme::BG_ROW_ALT);
            }
            let row = ph.rows[r];
            let playing = playheads
                .iter()
                .any(|p| p.active && p.phrase == self.phrase_id && p.phrase_row == r);
            fb.draw_str(
                1,
                y,
                &format!("{:X}", r),
                if playing { theme::PLAYHEAD } else { theme::FG_DIM },
                None,
            );
            if playing {
                fb.draw_str(2, y, ">", theme::PLAYHEAD, None);
            }

            let cells: [(usize, String, Color); 9] = [
                (
                    4,
                    format_note(row.note),
                    if row.note == EMPTY_U8 { theme::FG_DIM } else { theme::FG },
                ),
                (
                    9,
                    if row.velocity == EMPTY_U8 {
                        "--".to_string()
                    } else {
                        format!("{:02X}", row.velocity)
                    },
                    if row.velocity == EMPTY_U8 {
                        theme::FG_DIM
                    } else {
                        theme::ACCENT_2
                    },
                ),
                (
                    12,
                    if row.instrument == EMPTY_U8 {
                        "--".to_string()
                    } else {
                        format!("{:02X}", row.instrument)
                    },
                    if row.instrument == EMPTY_U8 {
                        theme::FG_DIM
                    } else {
                        theme::ACCENT
                    },
                ),
                (
                    15,
                    row.fx[0].cmd.code().to_string(),
                    if row.fx[0].is_empty() { theme::FG_DIM } else { theme::FX_COLOR },
                ),
                (
                    19,
                    if row.fx[0].is_empty() {
                        "--".to_string()
                    } else {
                        format!("{:02X}", row.fx[0].val)
                    },
                    if row.fx[0].is_empty() { theme::FG_MUTED } else { theme::FG },
                ),
                (
                    22,
                    row.fx[1].cmd.code().to_string(),
                    if row.fx[1].is_empty() { theme::FG_DIM } else { theme::FX_COLOR },
                ),
                (
                    26,
                    if row.fx[1].is_empty() {
                        "--".to_string()
                    } else {
                        format!("{:02X}", row.fx[1].val)
                    },
                    if row.fx[1].is_empty() { theme::FG_MUTED } else { theme::FG },
                ),
                (
                    29,
                    row.fx[2].cmd.code().to_string(),
                    if row.fx[2].is_empty() { theme::FG_DIM } else { theme::FX_COLOR },
                ),
                (
                    33,
                    if row.fx[2].is_empty() {
                        "--".to_string()
                    } else {
                        format!("{:02X}", row.fx[2].val)
                    },
                    if row.fx[2].is_empty() { theme::FG_MUTED } else { theme::FG },
                ),
            ];

            for (ci, (col_x, text, base_fg)) in cells.iter().enumerate() {
                let is_cur = r == self.phrase_row && ci == self.phrase_col;
                fb.draw_str(
                    *col_x,
                    y,
                    text,
                    if is_cur { theme::CURSOR_FG } else { *base_fg },
                    if is_cur { Some(theme::CURSOR_BG) } else { None },
                );
            }
        }
    }

    fn render_instrument(&self, fb: &mut Framebuffer, project: &Project) {
        let inst = &project.instruments[self.inst_id as usize];
        let mut rows: Vec<(&str, String)> = Vec::with_capacity(17);
        rows.push(("TYPE", inst.kind.name().to_string()));
        if inst.kind == InstrumentKind::Sampler {
            let sname = if inst.sample_name.is_empty() {
                "(NONE)".to_string()
            } else {
                inst.sample_name.clone()
            };
            rows.push(("SAMPLE", format!("{}  [Z:BROWSE]", sname)));
            rows.push(("BEATSYNC", inst.beat_sync.name().to_string()));
            rows.push(("SYNCLINE", format!("{:03} LINES", inst.sync_lines)));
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

        fb.draw_str(
            1,
            2,
            &format!("INSTRUMENT {:02X}  {}", self.inst_id, inst.name),
            theme::FG_DIM,
            None,
        );
        fb.fill_rect(6, 33, 210, 1, theme::BORDER);

        for (i, (label, val)) in rows.iter().enumerate() {
            let py = 38 + i * 10;
            let is_cur = i == self.inst_row;
            fb.draw_str_px(12, py, label, theme::FG_DIM, None);
            let val_fg = if is_cur {
                theme::CURSOR_FG
            } else if inst.kind == InstrumentKind::Sampler && i == 1 {
                theme::ACCENT_2
            } else {
                theme::ACCENT
            };
            fb.draw_str_px(
                78,
                py,
                val,
                val_fg,
                if is_cur { Some(theme::CURSOR_BG) } else { None },
            );
        }
    }

    fn render_table(&self, fb: &mut Framebuffer, project: &Project) {
        fb.draw_str(1, 2, "ST TRN VL FX1    FX2    FX3", theme::FG_DIM, None);
        fb.fill_rect(6, 33, 210, 1, theme::BORDER);
        let tbl = &project.tables[self.table_id as usize];
        for r in 0..TABLE_STEPS {
            let y = 4 + r;
            let row = tbl.rows[r];
            fb.draw_str(1, y, &format!("{:X}", r), theme::FG_DIM, None);
            let cells: [(usize, String); 8] = [
                (4, format!("{:+03}", row.transpose)),
                (
                    8,
                    if row.velocity == EMPTY_U8 {
                        "--".to_string()
                    } else {
                        format!("{:02X}", row.velocity)
                    },
                ),
                (11, row.fx[0].cmd.code().to_string()),
                (15, format!("{:02X}", row.fx[0].val)),
                (18, row.fx[1].cmd.code().to_string()),
                (22, format!("{:02X}", row.fx[1].val)),
                (25, row.fx[2].cmd.code().to_string()),
                (29, format!("{:02X}", row.fx[2].val)),
            ];
            for (ci, (col_x, text)) in cells.iter().enumerate() {
                let is_cur = r == self.table_row && ci == self.table_col;
                fb.draw_str(
                    *col_x,
                    y,
                    text,
                    if is_cur { theme::CURSOR_FG } else { theme::FG },
                    if is_cur { Some(theme::CURSOR_BG) } else { None },
                );
            }
        }
    }

    fn render_groove(&self, fb: &mut Framebuffer, project: &Project) {
        fb.draw_str(1, 2, "STEP  TICKS", theme::FG_DIM, None);
        fb.fill_rect(6, 33, 96, 1, theme::BORDER);
        let g = &project.grooves[self.groove_id as usize];
        for r in 0..16 {
            let y = 4 + r;
            let is_cur = r == self.groove_row;
            fb.draw_str(1, y, &format!("{:X}", r), theme::FG_DIM, None);
            let txt = if g.steps[r] == 0 {
                "--".to_string()
            } else {
                format!("{:02X}", g.steps[r])
            };
            fb.draw_str(
                7,
                y,
                &txt,
                if is_cur { theme::CURSOR_FG } else { theme::ACCENT },
                if is_cur { Some(theme::CURSOR_BG) } else { None },
            );
        }
    }

    fn render_mixer(&self, fb: &mut Framebuffer, project: &Project, peaks: &[f32; TRACK_COUNT]) {
        fb.draw_str(1, 2, "TRACK MIXER & SEND FX", theme::FG_DIM, None);
        fb.fill_rect(6, 33, 210, 1, theme::BORDER);
        for t in 0..TRACK_COUNT {
            let col = 2 + t * 4;
            let is_cur = self.mixer_col == t;
            // Meter bar (80px tall from y=45..125)
            let bx = col * 6;
            fb.fill_rect(bx, 45, 16, 80, theme::BG_BAR);
            let h_vol = ((project.mixer.track_volume[t] as usize) * 80) / 255;
            let bar_col = if project.mixer.track_muted[t] {
                theme::MUTED
            } else {
                Color(46, 98, 160)
            };
            fb.fill_rect(bx + 2, 125 - h_vol, 12, h_vol, bar_col);
            let h_pk = ((peaks[t].clamp(0.0, 1.0) * 80.0) as usize).min(80);
            fb.fill_rect(bx + 5, 125 - h_pk, 6, h_pk, theme::PLAYHEAD);

            fb.draw_str(
                col,
                13,
                &format!("{:02X}", project.mixer.track_volume[t]),
                if is_cur { theme::CURSOR_FG } else { theme::FG },
                if is_cur { Some(theme::CURSOR_BG) } else { None },
            );
            let flag = if project.mixer.track_muted[t] {
                "M"
            } else if project.mixer.track_solo[t] {
                "S"
            } else {
                "-"
            };
            fb.draw_str(col, 14, &format!("T{}{}", t + 1, flag), theme::FG_DIM, None);
        }

        let fx_items = [
            (8, "MASTER", format!("{:02X}", project.mixer.master_volume)),
            (9, "CHO DP", format!("{:02X}", project.mixer.chorus_depth)),
            (10, "DLY TM", format!("{:02} ST", project.mixer.delay_time)),
            (11, "DLY FB", format!("{:02X}", project.mixer.delay_feedback)),
            (12, "RVB SZ", format!("{:02X}", project.mixer.reverb_size)),
            (13, "RVB DM", format!("{:02X}", project.mixer.reverb_damp)),
        ];
        for (i, (idx, name, val)) in fx_items.iter().enumerate() {
            let y = 16 + i;
            let is_cur = self.mixer_col == *idx;
            fb.draw_str(2, y, name, theme::FG_DIM, None);
            fb.draw_str(
                10,
                y,
                val,
                if is_cur { theme::CURSOR_FG } else { theme::ACCENT },
                if is_cur { Some(theme::CURSOR_BG) } else { None },
            );
        }
    }

    fn render_project(&self, fb: &mut Framebuffer, project: &Project) {
        fb.draw_str(1, 2, "DOMTRACKER PROJECT", theme::FG_DIM, None);
        fb.fill_rect(6, 33, 210, 1, theme::BORDER);
        let items = [
            ("BPM", format!("{:3.0}", project.bpm)),
            ("SAVE", "WRITE domtracker.dtr (PRESS Z/A)".to_string()),
            ("LOAD", "LOAD  domtracker.dtr (PRESS Z/A)".to_string()),
            ("DEMO", "RESET BUILT-IN BRAIDS + BREAKBEAT DEMO".to_string()),
            ("INFO", "BRAIDS + WAVSYNTH + BEAT-SYNC SAMPLER".to_string()),
        ];
        for (i, (k, v)) in items.iter().enumerate() {
            let y = 5 + i * 2;
            let is_cur = self.project_row == i;
            fb.draw_str(2, y, k, theme::FG_DIM, None);
            fb.draw_str(
                9,
                y,
                v,
                if is_cur { theme::CURSOR_FG } else { theme::ACCENT },
                if is_cur { Some(theme::CURSOR_BG) } else { None },
            );
        }
        let _ = COLS;
    }

    fn render_fx_picker(&self, fb: &mut Framebuffer, project: &Project) {
        // Full-screen high-contrast FX Command Picker (fits all 66 commands across 6 color-coded columns!)
        fb.clear(Color(10, 12, 18));

        // Top header bar (y = 0..19, optically centered at py = 6)
        fb.fill_rect(0, 0, FB_W, 19, theme::BG_BAR);
        fb.fill_rect(0, 19, FB_W, 1, theme::BORDER);
        fb.draw_str_px(7, 6, "FX PICKER", theme::FG_HEADER, None);
        fb.fill_rect(68, 6, 1, 8, theme::BORDER_HI);

        let inst_kind = self.picker_inst_kind(project);
        let ctx_label = match (self.fx_picker.in_table, self.fx_picker.resolved_inst, inst_kind) {
            (true, Some(id), Some(kind)) => format!(
                "TBL {:02X} FX{} | I{:02X} {}",
                self.table_id,
                self.fx_picker.fx_index + 1,
                id,
                kind.name()
            ),
            (true, _, _) => format!(
                "TBL {:02X} FX{} | ANY INST",
                self.table_id,
                self.fx_picker.fx_index + 1
            ),
            (false, Some(id), Some(kind)) => format!(
                "PHR {:02X} FX{} | I{:02X} {}",
                self.phrase_id,
                self.fx_picker.fx_index + 1,
                id,
                kind.name()
            ),
            (false, _, _) => format!(
                "PHR {:02X} FX{} | ANY INST",
                self.phrase_id,
                self.fx_picker.fx_index + 1
            ),
        };
        let ctx_color = match inst_kind {
            Some(InstrumentKind::Sampler) => theme::ACCENT_2,
            Some(InstrumentKind::Macrosynth) | Some(InstrumentKind::Wavsynth) => theme::ACCENT,
            Some(InstrumentKind::None) => theme::MUTED,
            None => theme::FG_DIM,
        };
        fb.draw_str_px(76, 6, &ctx_label, ctx_color, None);

        // 6 Category columns across 53 cols (x-positions in character cells)
        const COL_X: [usize; 6] = [1, 10, 19, 28, 37, 45];
        const CAT_COLORS: [Color; 6] = [
            Color(110, 224, 255), // SEQ: Cyan
            Color(138, 240, 148), // PT/SM: Mint
            Color(255, 210, 96),  // MIX: Gold
            Color(216, 148, 255), // SYNTH: Violet
            Color(255, 162, 88),  // RL:TM: Orange
            Color(255, 122, 178), // RL:CL: Coral
        ];
        const GREYED_OUT: Color = Color(50, 56, 70);
        const DISQ_CURSOR_BG: Color = Color(86, 36, 44);
        const DISQ_CURSOR_FG: Color = Color(210, 140, 148);

        for (ci, &cat) in FxCategory::ALL.iter().enumerate() {
            let cx = COL_X[ci];
            let px_col = cx * 6;
            let is_active_col = ci == self.fx_picker.cat_idx;

            // Subtle column highlight behind the active category
            if is_active_col {
                let col_px = px_col.saturating_sub(5);
                fb.fill_rect(col_px, 20, 48, 179, Color(15, 19, 28));
                fb.fill_rect(col_px, 32, 48, 1, CAT_COLORS[ci]);
            }

            // Category header (py = 23, cleanly spaced below header divider)
            fb.draw_str_px(
                px_col,
                23,
                cat.short_title(),
                if is_active_col {
                    CAT_COLORS[ci]
                } else {
                    Color(
                        CAT_COLORS[ci].0 / 2 + 25,
                        CAT_COLORS[ci].1 / 2 + 25,
                        CAT_COLORS[ci].2 / 2 + 25,
                    )
                },
                None,
            );

            // Command entries (py = 36 + ri * 9, fits all 17 items cleanly inside y=36..190!)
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
                        (theme::CURSOR_FG, Some(theme::CURSOR_BG))
                    } else {
                        (DISQ_CURSOR_FG, Some(DISQ_CURSOR_BG))
                    }
                } else if !avail {
                    (GREYED_OUT, None)
                } else if is_orig {
                    (theme::PLAYHEAD, None)
                } else {
                    (theme::FG, None)
                };

                if is_cur {
                    let marker = if avail { ">" } else { "X" };
                    fb.draw_str_px(
                        px_col.saturating_sub(6),
                        py,
                        marker,
                        if avail { CAT_COLORS[ci] } else { theme::MUTED },
                        None,
                    );
                } else if is_orig {
                    fb.draw_str_px(px_col.saturating_sub(6), py, "*", theme::PLAYHEAD, None);
                }
                fb.draw_str_px(px_col, py, cmd.code(), fg, bg);
            }
        }

        // Bottom inspector card (y = 198..240)
        fb.fill_rect(0, 198, FB_W, 1, theme::BORDER);
        fb.fill_rect(0, 199, FB_W, 41, theme::BG_BAR);

        let selected = self.picker_selected_cmd();
        let cat = selected.category();
        let avail = selected.check_available(inst_kind, self.fx_picker.in_table);

        fb.draw_str_px(
            7,
            204,
            selected.code(),
            if avail.is_ok() {
                CAT_COLORS[self.fx_picker.cat_idx]
            } else {
                theme::MUTED
            },
            None,
        );
        fb.draw_str_px(34, 204, cat.full_title(), theme::FG_DIM, None);

        match avail {
            Ok(()) => {
                let tag = if selected == FxCmd::None {
                    "[CLEAR SLOT]".to_string()
                } else {
                    format!("[OK  DEF:{:02X}]", selected.default_val())
                };
                let tx = FB_W.saturating_sub(7 + tag.len() * 6);
                fb.draw_str_px(tx, 204, &tag, theme::PLAYHEAD, None);
            }
            Err(reason) => {
                let tag = format!("[DISABLED: {}]", reason);
                let tx = FB_W.saturating_sub(7 + tag.len() * 6);
                fb.draw_str_px(tx, 204, &tag, theme::MUTED, None);
            }
        }

        fb.draw_str_px(
            7,
            216,
            selected.help(),
            if avail.is_ok() { theme::FG } else { theme::FG_DIM },
            None,
        );
        fb.draw_str_px(
            7,
            229,
            "HOLD Z+DPAD:SELECT  RELEASE Z:APPLY  X:CLEAR",
            theme::FG_DIM,
            None,
        );
    }

    fn render_sample_browser(&self, fb: &mut Framebuffer) {
        fb.clear(theme::BG);

        // Top header bar (y = 0..19)
        fb.fill_rect(0, 0, FB_W, 19, theme::BG_BAR);
        fb.fill_rect(0, 19, FB_W, 1, theme::BORDER);
        fb.draw_str_px(7, 6, "SAMPLES", theme::FG_HEADER, None);
        fb.fill_rect(54, 6, 1, 8, theme::BORDER_HI);
        fb.draw_str_px(
            61,
            6,
            &format!("I{:02X}", self.sample_browser.target_inst),
            theme::ACCENT,
            None,
        );

        // Truncated current directory path on the right
        let dir_str = self.sample_browser.dir.to_string_lossy();
        let max_chars = 35usize;
        let display_dir = if dir_str.len() > max_chars {
            format!("...{}", &dir_str[dir_str.len() - (max_chars - 3)..])
        } else {
            dir_str.into_owned()
        };
        fb.draw_str_px(86, 6, &display_dir, theme::FG_DIM, None);

        // Scrollable entry list (16 visible rows, y = 26..186, step = 10px)
        const VISIBLE: usize = 16;
        if let Some(ref err) = self.sample_browser.error {
            fb.draw_str_px(12, 40, err, theme::MUTED, None);
        } else if self.sample_browser.entries.is_empty() {
            fb.draw_str_px(12, 40, "EMPTY DIRECTORY", theme::FG_DIM, None);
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
                    fb.fill_rect(6, py.saturating_sub(1), FB_W - 18, 9, theme::CURSOR_BG);
                } else if i % 4 == 0 {
                    fb.fill_rect(6, py.saturating_sub(1), FB_W - 18, 9, theme::BG_ROW_ALT);
                }

                let badge = if ent.is_parent {
                    "UP "
                } else if ent.is_dir {
                    "DIR"
                } else {
                    "WAV"
                };
                let badge_col = if is_cur {
                    theme::CURSOR_FG
                } else if ent.is_dir {
                    theme::ACCENT
                } else {
                    theme::ACCENT_2
                };
                fb.draw_str_px(10, py, badge, badge_col, None);

                let max_name = 34usize;
                let short_name: String = if ent.name.len() > max_name {
                    format!("{}...", &ent.name[..max_name - 3])
                } else {
                    ent.name.clone()
                };
                let name_col = if is_cur {
                    theme::CURSOR_FG
                } else if ent.is_dir {
                    theme::FG
                } else {
                    Color(232, 238, 248)
                };
                fb.draw_str_px(34, py, &short_name, name_col, None);

                if !ent.is_dir {
                    let sz = if ent.size_bytes >= 1024 * 1024 {
                        format!("{:.1}M", ent.size_bytes as f64 / (1024.0 * 1024.0))
                    } else {
                        format!("{}K", (ent.size_bytes / 1024).max(1))
                    };
                    let sx = FB_W.saturating_sub(14 + sz.len() * 6);
                    fb.draw_str_px(
                        sx,
                        py,
                        &sz,
                        if is_cur { theme::CURSOR_FG } else { theme::FG_DIM },
                        None,
                    );
                }
            }

            if !has_wav {
                fb.draw_str_px(10, 188, "NO .WAV FILES HERE - ENTER A DIR", theme::FG_DIM, None);
            }

            // Crisp 3px right scrollbar when entries overflow
            if total > VISIBLE {
                let track_y = 26usize;
                let track_h = 160usize;
                fb.fill_rect(FB_W - 8, track_y, 2, track_h, theme::BORDER);
                let thumb_h = ((VISIBLE * track_h) / total).max(12);
                let max_scroll = total - VISIBLE;
                let thumb_y =
                    track_y + (self.sample_browser.scroll * (track_h - thumb_h)) / max_scroll.max(1);
                fb.fill_rect(FB_W - 8, thumb_y, 2, thumb_h, theme::FG_HEADER);
            }
        }

        // Bottom inspector card (y = 198..240)
        fb.fill_rect(0, 198, FB_W, 1, theme::BORDER);
        fb.fill_rect(0, 199, FB_W, 41, theme::BG_BAR);

        if let Some(ent) = self.sample_browser.selected() {
            let kind_lbl = if ent.is_parent {
                "PARENT FOLDER"
            } else if ent.is_dir {
                "FOLDER (Z/RT TO OPEN)"
            } else {
                "WAV SAMPLE (RT/R1:PREVIEW  Z:LOAD)"
            };
            fb.draw_str_px(
                7,
                204,
                kind_lbl,
                if ent.is_dir { theme::ACCENT } else { theme::ACCENT_2 },
                None,
            );
            let short: String = ent.name.chars().take(50).collect();
            fb.draw_str_px(7, 215, &short, theme::FG, None);
        }
        fb.draw_str_px(
            7,
            228,
            "UP/DN:MOVE  LT:UP  RT/R1:PLAY  Z:LOAD  X:BACK",
            theme::FG_DIM,
            None,
        );
    }
}
