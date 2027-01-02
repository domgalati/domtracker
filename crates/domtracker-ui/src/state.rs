//! D-pad state machine, horizontal tab navigation, chorded editor, FX picker, and sample browser.

use mutable_sys::plaits_model;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use domtracker_core::fx::{FxCategory, FxCmd, FxSlot};
use domtracker_core::import::is_module_name;
use domtracker_core::model::{
    Instrument, InstrumentKind, Jump, Project, CHAIN_STEPS, EMPTY_U8, INSTRUMENT_COUNT, NOTE_OFF, PHRASE_STEPS, PhraseRow,
    TABLE_STEPS, TRACK_COUNT,
};
use domtracker_core::patch::{Patch, INSTRUMENT_EXT};
use domtracker_core::perform::{Bend, LiveFx, Quantize};
use domtracker_core::relink::SampleSearch;
use domtracker_core::fx::OscParam;
use domtracker_core::model::{Osc, OscWave};
use domtracker_dsp::chip::chip_params;
use domtracker_dsp::choices::{self, Control};
use mutable_sys::plaits::speech_bank;

use crate::edit::{Clipboard, Confirm, History, Selection};
use crate::files::FILE_ROWS;
use crate::font::FontId;
use crate::framebuffer::{Color, Theme, ThemeId};
use crate::game::{Game, HAMMER_MS, HAMMER_TAPS};
use crate::lab::{LabRow, LabState};
use crate::loops::{DIGITS as LOOP_DIGITS, LOOP_ROWS};
use crate::mods::MOD_ROWS;
use crate::oscs::OSC_ROWS;
use crate::perform::PerformState;
use crate::saving::{SaveAs, SongFile};
use crate::settings::Settings;
use crate::shapes::ShapePicker;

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
    Select, // Hold for the screen map
    PadLeft, // The face buttons besides Edit and Opt, by position. See `resolve_button`
    PadTop,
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
    pub select: bool,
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
    Perform,
    Lab,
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
            Screen::Perform => "PERFORM",
            Screen::Lab => "LAB",
        }
    }
}

/// Pages of the INST screen, top to bottom, with the cursor's row on the extra ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InstPage {
    /// The loop points, which only samplers have
    Loop(usize),
    /// The oscillators, which only ANALOG instruments have
    Osc(usize),
    /// Everything else; its row is `inst_row`
    #[default]
    Main,
    Mod(usize),
    /// The instrument's name, and loading and saving it
    File(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProjectSubView {
    #[default]
    Main,
    NameEdit,
    ThemeView,
    RenderView,
    TimeStats,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderMode {
    #[default]
    StereoMix,
    Stems,
}

impl RenderMode {
    pub fn name(self) -> &'static str {
        match self {
            RenderMode::StereoMix => "STEREO MIX",
            RenderMode::Stems => "INDIV STEMS",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            RenderMode::StereoMix => RenderMode::Stems,
            RenderMode::Stems => RenderMode::StereoMix,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RenderSettings {
    pub mode: RenderMode,
    /// `None` for the whole song.
    pub bars: Option<u16>,
    pub cursor: usize, // 0=MODE, 1=LENGTH, 2=START RENDER
    pub last_export: Option<String>,
    /// The minutes the last export was cut at, if the song didn't end before that.
    pub cut_at: Option<u32>,
    /// 0.0..=1.0 while a background export is running.
    pub progress: Option<f32>,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            mode: RenderMode::StereoMix,
            bars: None,
            cursor: 0,
            last_export: None,
            cut_at: None,
            progress: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ThemeEditorState {
    pub cursor: usize,  // 0=PRESET, 1..=7=colors, 8=RESET
    pub channel: usize, // 0=R, 1=G, 2=B
}

#[derive(Debug, Clone, Default)]
pub struct NameEditorState {
    pub chars: Vec<char>,
    pub cursor: usize,
}

impl NameEditorState {
    const ALPHABET: &'static [char] = &[
        'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P', 'Q', 'R',
        'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9',
        '_', '-',
    ];

    pub fn start(&mut self, current: &str) {
        self.chars = current
            .chars()
            .take(12)
            .map(|c| {
                let u = c.to_ascii_uppercase();
                if Self::ALPHABET.contains(&u) { u } else { '_' }
            })
            .collect();
        if self.chars.is_empty() {
            self.chars.push('A');
        }
        self.cursor = self.chars.len().saturating_sub(1);
    }

    pub fn step_char(&mut self, delta: i32) {
        if self.cursor >= self.chars.len() {
            self.chars.push('A');
        }
        let ch = self.chars[self.cursor];
        let idx = Self::ALPHABET.iter().position(|&c| c == ch).unwrap_or(0) as i32;
        let len = Self::ALPHABET.len() as i32;
        self.chars[self.cursor] = Self::ALPHABET[(idx + delta).rem_euclid(len) as usize];
    }

    pub fn move_cursor(&mut self, delta: i32) {
        if delta > 0 {
            if self.cursor + 1 < self.chars.len() {
                self.cursor += 1;
            } else if self.chars.len() < 12 {
                self.chars.push('A');
                self.cursor = self.chars.len() - 1;
            }
        } else if delta < 0 && self.cursor > 0 {
            self.cursor -= 1;
        }
    }

    pub fn backspace(&mut self) {
        if self.chars.len() > 1 {
            self.chars.remove(self.cursor);
            if self.cursor >= self.chars.len() {
                self.cursor = self.chars.len() - 1;
            }
        }
    }

    pub fn as_string(&self) -> String {
        self.chars.iter().collect()
    }
}

#[derive(Debug, Clone)]
pub struct SystemStats {
    pub battery_pct: Option<u8>,
    pub battery_status: String,
    pub session_secs: u64,
    /// How much of the session isn't the open song's to add: it was spent on another song, or a save
    /// has already put it in the song's playtime.
    pub counted_secs: u64,
    pub roller_ram_kb: usize,
    /// Share of each audio buffer's time spent making it: smoothed, and the recent peak.
    /// None until audio has started.
    pub audio_load: Option<(f32, f32)>,
    /// Buffers that took longer than they last, each a likely click.
    pub audio_overruns: u64,
    /// For the developer overlay, while it's open.
    pub dev: Option<crate::dev::DevStats>,
}

impl Default for SystemStats {
    fn default() -> Self {
        Self {
            battery_pct: None,
            battery_status: "AC / DESKTOP".to_string(),
            session_secs: 0,
            counted_secs: 0,
            roller_ram_kb: 0,
            audio_load: None,
            audio_overruns: 0,
            dev: None,
        }
    }
}

impl SystemStats {
    /// Time spent on the open song, including what hasn't been saved yet.
    pub fn project_secs(&self, project: &Project) -> u64 {
        project.playtime_secs.saturating_add(self.session_secs.saturating_sub(self.counted_secs))
    }

    /// Counts the open song's time from now on. Call it once a song is opened or its time saved.
    pub fn restart_project_time(&mut self) {
        self.counted_secs = self.session_secs;
    }
}

#[derive(Debug, Clone)]
pub enum UiAction {
    TogglePlaySong { start_row: usize },
    TogglePlayPhrase { track: usize, phrase: u8 },
    TogglePlayChain { track: usize, song_row: usize, chain: u8, chain_row: usize },
    /// LIVE mode: launch one song row's cells on the tracks in `mask`, or stop them on the next bar
    /// if they are all playing already.
    LaunchOrStop { row: usize, mask: u8 },
    /// LIVE mode: play one song row's cells on the tracks in `mask` from the next bar.
    Launch { row: usize, mask: u8 },
    /// Loop song cells until told otherwise, or go back to playing down the song.
    SetLive(bool),
    StopAll,
    /// `jump` starts a sample part-way in, like `OFS` or `SLC`.
    Audition { track: usize, instrument: u8, note: u8, jump: Option<Jump> },
    PreviewWav { path: PathBuf },
    LoadWav { instrument: u8, path: PathBuf },
    /// Write an instrument to a file of its own, over any that's there.
    /// With `bundle`, its WAV is copied beside it.
    SaveInstrument { instrument: u8, path: PathBuf, bundle: bool },
    StopPreview,
    /// Bend the tracks in `mask`, or with no `bend` send them home. `start` is when a pad that was
    /// just pressed comes in; without it, this changes or ends what was pressed before.
    Bend { mask: u8, bend: Option<Bend>, start: Option<Quantize> },
    /// Play an effect over the tracks in `mask`, along with any others, or take it off.
    LiveFx { mask: u8, fx: LiveFx, on: bool, start: Option<Quantize> },
    /// End every bend and live effect on the next bar.
    Regroup,
    SaveProject,
    LoadProject,
    LoadProjectFile { path: PathBuf },
    /// Turn another tracker's song into a new one, and open it.
    ImportModule { path: PathBuf },
    /// Choose where to put a copy of the song with its samples.
    BundleProject,
    /// Make that copy in this folder, over any that's there.
    BundleTo { dir: PathBuf },
    NewBlankProject,
    RenderExport { mode: RenderMode, bars: Option<u16> },
    CancelExport,
    /// Save the song to its file, then run the next action only if that worked. Without a file, this asks
    /// for one.
    SaveThen(Box<UiAction>),
    /// Save the song to this file under this name, and ask before replacing another.
    SaveAs { path: PathBuf, name: String, next: Box<UiAction> },
    /// As `SaveAs`, once replacing the file has been approved.
    SaveTo { path: PathBuf, name: String, next: Box<UiAction> },
    /// Go on with saving or bundling a song from a newer version, once that has been approved.
    SaveNewerThen(Box<UiAction>),
    /// As `SaveNewerThen`, but under another name, to keep the original.
    SaveCopyThen { name: String, next: Box<UiAction> },
    RecoverAutosave,
    DismissAutosave,
    ResetDemo,
    Quit,
    None,
}

pub struct UiState {
    pub screen: Screen,
    /// Column of the screen map we are in, for screens wider than one (see map.rs)
    pub map_col: usize,
    /// How long Shift has been held on a keyboard, while that may show the map
    pub map_peek: Option<u32>,
    pub theme_id: ThemeId,
    pub custom_theme: Theme,
    pub font: FontId,
    pub held: ButtonState,
    // Song view cursors
    pub song_track: usize,
    pub song_row: usize,
    pub song_scroll: usize,
    /// LIVE mode: Play on the SONG screen launches cells instead of the whole song
    pub live: bool,
    /// LIVE mode: the cursor is on the row numbers, left of track 1. See `on_song_row`.
    pub on_row_column: bool,
    /// Free-running clock for blinking things
    pub blink_ms: u32,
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
    pub inst_page: InstPage,
    /// Which digit of a loop point is being edited, from the left.
    pub loop_digit: usize,
    // Table view
    pub table_id: u8,
    pub table_row: usize,
    pub table_col: usize, // 0=trn, 1=vel, 2=fx1c, 3=fx1v, 4=fx2c, 5=fx2v, 6=fx3c, 7=fx3v
    // Groove view
    pub groove_id: u8,
    pub groove_row: usize,
    // Mixer view
    pub mixer_col: usize, // 0..7 = tracks, 8..13 = master/fx
    /// Which of a track's settings: level, pan, `DUCK BY` or `DUCK AMOUNT`
    pub mixer_row: usize,
    /// How far each track is being ducked right now, from 0 to 1
    pub ducked: [f32; TRACK_COUNT],
    // Perform view (see perform.rs); its track cursor is `song_track`
    pub perform: PerformState,
    /// Whether PadLeft and PadTop were standing in for Shift and Alt when they were last pressed.
    pub pad_is_other: [bool; 2],
    /// The gamepad has A at the bottom and B on the right, unlike the Brick.
    pub xbox_pad: bool,
    // Lab view (see lab.rs); it shows `inst_id`
    pub lab: LabState,
    /// For drawing the last sample shown.
    pub peaks: std::cell::RefCell<Option<crate::peaks::Peaks>>,
    // Project view & sub-views
    pub project_row: usize,
    pub project_sub: ProjectSubView,
    pub settings: Settings,
    pub settings_row: usize,
    /// The audio buffer and delay the system asks for, which win over the settings.
    pub forced_audio: [Option<u16>; 2],
    /// Where the open song is saved (see saving.rs)
    pub song_file: SongFile,
    /// SAVE AS or BUNDLE, over whatever screen is open
    pub save_as: Option<SaveAs>,
    /// The name editor is open for a new folder, over the browser
    pub naming_folder: bool,
    pub name_editor: NameEditorState,
    pub theme_editor: ThemeEditorState,
    pub render_cfg: RenderSettings,
    pub sys_stats: SystemStats,
    /// Shows audio load in detail on PERFORM.
    pub dev_overlay: bool,
    // Last-used values for LSDJ/M8 instant tap-to-insert
    pub last_chain: u8,
    pub last_phrase: u8,
    pub last_table: u8,
    pub last_note: u8,
    pub last_vel: u8,
    pub last_inst: u8,
    pub last_fx_cmd: FxCmd,
    pub last_fx_val: u8,
    // Undo, block selection, dialogs (see edit.rs)
    pub history: History,
    pub selection: Option<Selection>,
    pub clipboard: Clipboard,
    /// A copied instrument, kept apart from copied blocks
    pub inst_clip: Option<Box<Patch>>,
    /// Where instruments are saved
    pub instruments_dir: PathBuf,
    /// Set while the name editor is open on an instrument, with what to do after
    pub naming_inst: Option<UiAction>,
    /// Opt went down on a block, and copies it when let go
    pub block_copy: bool,
    pub confirm: Option<Confirm>,
    /// Dialogs to show after that one.
    pub waiting: VecDeque<Confirm>,
    /// Looks for missing samples in the background (see opening.rs).
    pub search: Option<Rc<SampleSearch>>,
    /// The version the song was made with, if newer than this one, until it's been saved here.
    pub newer_song: Option<u32>,
    /// Saving it, which can lose parts, has been approved.
    pub newer_save_ok: bool,
    /// Edits since the last save, and a counter so autosave can tell when there are new ones.
    pub dirty: bool,
    pub edit_rev: u64,
    /// Show gamepad button names in hints. Follows whichever input was used last.
    pub pad_hints: bool,
    // Status toast
    pub status_msg: String,
    pub status_ttl: u16,
    // Hold-Edit (Z / A) categorized FX Command Picker modal
    pub fx_picker: FxPickerState,
    /// The kind chosen so far while the instrument picker is open.
    pub kind_picker: Option<InstrumentKind>,
    pub shape_picker: Option<Box<ShapePicker>>,
    // In-app D-pad Sample Browser modal
    pub sample_browser: SampleBrowserState,
    /// The hidden game, over everything while it is open (see game.rs)
    pub game: Option<Box<Game>>,
    pub game_best: u32,
    /// How many times Edit was hammered on TIME STATS, and `blink_ms` at the last one
    pub hammer: (u32, u32),
}

#[derive(Debug, Clone)]
pub struct BrowserEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_parent: bool,
    pub size_bytes: u64,
}

impl BrowserEntry {
    pub fn is_module(&self) -> bool {
        !self.is_dir && is_module_name(&self.name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BrowserMode {
    #[default]
    Wav,
    Project,
    /// Chooses where to look for missing samples.
    Folder,
    /// Chooses where to save, or where the songs go. See saving.rs.
    Pick,
    Instrument,
}

/// Where NEW FOLDER is when choosing a folder to save in.
pub(crate) const NEW_FOLDER_ROW: usize = 1;

#[derive(Debug, Clone, Default)]
pub struct SampleBrowserState {
    pub open: bool,
    pub mode: BrowserMode,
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

        let first: &[&str] = match self.mode {
            BrowserMode::Folder => &["SEARCH THIS FOLDER"],
            BrowserMode::Pick => &["USE THIS FOLDER", "NEW FOLDER"],
            _ => &[],
        };
        for name in first {
            self.entries.push(BrowserEntry {
                name: name.to_string(),
                path: self.dir.clone(),
                is_dir: false,
                is_parent: false,
                size_bytes: 0,
            });
        }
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
                let mut files = Vec::new();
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
                        let has = |ext: &str| path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext));
                        let matches = match self.mode {
                            BrowserMode::Wav => has("wav"),
                            BrowserMode::Project => has("dtr") || is_module_name(&name),
                            BrowserMode::Folder | BrowserMode::Pick => false,
                            BrowserMode::Instrument => has(INSTRUMENT_EXT),
                        };
                        if matches {
                            files.push(BrowserEntry {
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
                files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                self.entries.extend(dirs);
                self.entries.extend(files);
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
    pub selected: FxCmd,
    /// The last command looked at in each group, kept between uses.
    pub places: [FxCmd; FxCategory::ALL.len()],
    pub resolved_inst: Option<u8>,
    pub original_cmd: FxCmd,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            screen: Screen::Song,
            map_col: 0,
            map_peek: None,
            theme_id: ThemeId::Wave,
            custom_theme: ThemeId::Wave.palette(),
            font: FontId::default(),
            held: ButtonState::default(),
            song_track: 0,
            song_row: 0,
            song_scroll: 0,
            live: false,
            on_row_column: false,
            blink_ms: 0,
            chain_id: 0,
            chain_row: 0,
            chain_col: 0,
            phrase_id: 0,
            phrase_row: 0,
            phrase_col: 0,
            inst_id: 0,
            inst_row: 0,
            inst_page: InstPage::Main,
            loop_digit: 3,
            table_id: 0,
            table_row: 0,
            table_col: 0,
            groove_id: 0,
            groove_row: 0,
            mixer_col: 0,
            mixer_row: 0,
            ducked: [0.0; TRACK_COUNT],
            perform: PerformState::default(),
            pad_is_other: [false; 2],
            xbox_pad: false,
            lab: LabState::default(),
            peaks: Default::default(),
            project_row: 0,
            project_sub: ProjectSubView::Main,
            settings: Settings::default(),
            settings_row: 0,
            forced_audio: [None; 2],
            song_file: SongFile::default(),
            save_as: None,
            naming_folder: false,
            name_editor: NameEditorState::default(),
            theme_editor: ThemeEditorState::default(),
            render_cfg: RenderSettings::default(),
            sys_stats: SystemStats::default(),
            dev_overlay: false,
            last_chain: 0,
            last_phrase: 0,
            last_table: 0,
            last_note: 60,
            last_vel: 0x70,
            last_inst: 0,
            last_fx_cmd: FxCmd::Tmb,
            last_fx_val: 0x80,
            history: History::default(),
            selection: None,
            block_copy: false,
            clipboard: Clipboard::default(),
            inst_clip: None,
            instruments_dir: crate::files::INSTRUMENTS_DIR.into(),
            naming_inst: None,
            confirm: None,
            waiting: VecDeque::new(),
            search: None,
            newer_song: None,
            newer_save_ok: false,
            dirty: false,
            edit_rev: 0,
            pad_hints: false,
            status_msg: "HOLD {M}:MAP  {P}:PLAY".to_string(),
            status_ttl: 300,
            fx_picker: FxPickerState::default(),
            kind_picker: None,
            shape_picker: None,
            sample_browser: SampleBrowserState::default(),
            game: None,
            game_best: 0,
            hammer: (0, 0),
        }
    }
}

/// The key hints name for Audition. macOS takes Ctrl with the arrows to switch desktops, so they name W there.
pub(crate) const AUDITION_KEY: &str = if cfg!(target_os = "macos") { "W" } else { "CTRL" };

/// Opt + Edit on an effect: clears it, or enters `FXO 00` if there was none, as an empty note
/// gets a note-off. Returns what was there.
fn clear_fx(slot: &mut FxSlot) -> FxSlot {
    let new = if slot.is_empty() { FxSlot::new(FxCmd::Fxo, 0) } else { FxSlot::EMPTY };
    std::mem::replace(slot, new)
}

/// The control on `INST` that an effect sets.
pub(crate) fn fx_control(cmd: FxCmd) -> Option<Control> {
    match cmd {
        FxCmd::Tmb => Some(Control::Timbre),
        FxCmd::Clr => Some(Control::Color),
        FxCmd::Hrm => Some(Control::Harmonic),
        _ => None,
    }
}

/// An instrument with the shape and harmonic that effects give it.
fn with_fx<'a>(inst: &Instrument, fx: impl Iterator<Item = &'a FxSlot>) -> Instrument {
    let mut inst = inst.clone();
    for slot in fx {
        match slot.cmd {
            FxCmd::Shp if inst.kind != InstrumentKind::Analog => inst.shape = slot.val,
            FxCmd::Hrm => inst.harmonic = slot.val,
            _ => {}
        }
    }
    inst
}

/// An effect's value turned up or down, past any that would sound the same on `inst`.
pub(crate) fn step_fx(fx: FxSlot, inst: Option<&Instrument>, up: bool, coarse: bool) -> u8 {
    let plain = |v: u8| fx.cmd.step_val(v, up, coarse);
    // These go round again past the last, so stop there
    let list = |n: usize| (plain(fx.val % n as u8) as usize).min(n - 1) as u8;
    match (fx.cmd, inst) {
        (FxCmd::Wv2 | FxCmd::Wv3, _) => list(OscWave::ALL.len()),
        (FxCmd::Shp, Some(inst)) => match inst.kind {
            InstrumentKind::Analog => list(OscWave::ALL.len()),
            kind => match crate::shapes::names(kind).len() {
                0 => plain(fx.val),
                n => list(n),
            },
        },
        (cmd, Some(inst)) if fx_control(cmd).is_some() => {
            choices::step(inst, fx_control(cmd).unwrap(), fx.val, up, coarse)
        }
        (cmd, _) => {
            let most = match cmd.osc_param() {
                Some((OscParam::Tune, _)) => Osc::MAX_TUNE,
                Some((OscParam::Fine, _)) => Osc::MAX_FINE,
                _ => return plain(fx.val),
            } as u8;
            // Past these is no further out of tune
            let (low, high) = (0x80 - most, 0x80 + most);
            plain(fx.val.clamp(low, high)).clamp(low, high)
        }
    }
}

impl UiState {
    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status_msg = msg.into();
        self.status_ttl = 180;
    }

    /// Fills in the button names of the current input device. Hints name buttons by role:
    /// {E}dit, {O}pt, {S}hift, {P}lay, {A}lt and {M}ap. {D} is all four directions; single ones are written as ← → ↑ ↓.
    pub fn hint(&self, s: &str) -> String {
        let names = if self.pad_hints {
            ["A", "B", "L1", "START", "R1", "SELECT", "DPAD"]
        } else {
            ["Z", "X", "SHIFT", "SPACE", AUDITION_KEY, "SHIFT", "ARROWS"]
        };
        ["{E}", "{O}", "{S}", "{P}", "{A}", "{M}", "{D}"]
            .iter()
            .zip(names)
            .fold(s.to_string(), |acc, (token, name)| acc.replace(token, name))
    }

    /// Advances timers. Returns the action of a dialog whose hold just completed.
    pub fn tick_frame(&mut self, dt_ms: u32) -> UiAction {
        self.status_ttl = self.status_ttl.saturating_sub(1);
        self.blink_ms = self.blink_ms.wrapping_add(dt_ms);
        self.map_peek = self.map_peek.map(|ms| ms.saturating_add(dt_ms));
        if let Some(game) = self.game.as_mut().filter(|_| self.confirm.is_none()) {
            game.tick(dt_ms);
            self.game_best = game.best();
        }
        self.tick_confirm(dt_ms)
    }

    /// Whether the cursor is on a whole row of the song rather than one of its cells.
    pub(crate) fn on_song_row(&self) -> bool {
        self.screen == Screen::Song && self.live && self.on_row_column
    }

    /// Nothing lies left of SONG on the map, so that move switches LIVE mode.
    fn toggle_live(&mut self) -> UiAction {
        self.live = !self.live;
        self.on_row_column = false;
        self.set_status(if self.live {
            "LIVE: {P} LAUNCHES THE CELL UNDER THE CURSOR"
        } else {
            "SONG: TRACKS PLAY ON DOWN THE SONG"
        });
        UiAction::SetLive(self.live)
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
            Button::Select => self.held.select = down,
            Button::PadLeft | Button::PadTop => {}
        }
        if self.confirm.is_none() {
            if let Some(game) = &mut self.game {
                match btn {
                    Button::Opt if down => self.game = None,
                    Button::Play if down => return UiAction::TogglePlaySong { start_row: self.song_row },
                    _ => game.button(btn, down),
                }
                return UiAction::None;
            }
        }
        self.track_map_peek(btn, down);
        if btn != Button::Alt {
            self.perform.alt_tap &= !down;
        } else if !down {
            self.perform_alt_release();
        }
        if !down {
            if let Some(action) = self.perform_release(btn) {
                return action;
            }
        }
        if self.confirm.is_some() {
            return self.confirm_button(btn, down);
        }
        if self.save_as.is_some() {
            return if down { self.save_as_press(btn, project) } else { UiAction::None };
        }
        if btn == Button::Opt && !down {
            self.selection_release_opt(project);
        }
        if down && btn == Button::Left && self.screen == Screen::Song && self.map_open() {
            return self.toggle_live();
        }
        // Undo / redo swap whole snapshots, so they must not be recorded as edits themselves.
        if down && self.map_press(btn, project) {
            return UiAction::None;
        }
        if down && self.screen == Screen::Perform {
            if let Some(action) = self.perform_press(btn, project) {
                return action;
            }
        }
        let modal = self.sample_browser.open
            || self.fx_picker.open
            || self.kind_picker.is_some()
            || self.shape_picker.is_some()
            || self.naming_inst.is_some()
            || (self.screen == Screen::Project && self.project_sub != ProjectSubView::Main);
        if down && btn == Button::Edit && self.held.alt && !modal {
            self.undo(project, self.held.shift);
            return UiAction::None;
        }
        // Releasing Edit (Z / A) while a picker is open commits what's selected
        let commits_picker =
            !down && btn == Button::Edit && (self.fx_picker.open || self.kind_picker.is_some());
        let mut action = UiAction::None;
        if down || commits_picker {
            let before = project.clone();
            let cancels = btn == Button::Opt && self.shape_picker.is_some();
            if down {
                action = self.on_press(btn, project);
            } else if self.kind_picker.is_some() {
                self.commit_kind_picker(project);
            } else {
                self.commit_fx_picker(project);
            }
            if cancels {
                self.forget_gesture(project);
            } else {
                self.record_change(before, project);
            }
        }
        if btn == Button::Edit && !down {
            self.shape_picker = None;
            self.end_gesture();
        }
        action
    }

    /// Whether `action`, from pressing `btn`, only previews an edit to an instrument or its sample.
    /// That would talk over a playing song, which already lets the change be heard. The Audition
    /// button always plays.
    pub fn is_edit_preview(&self, btn: Button, action: &UiAction) -> bool {
        btn != Button::Alt
            && matches!(self.screen, Screen::Instrument | Screen::Lab)
            && matches!(action, UiAction::Audition { .. })
    }

    /// The instrument that the effects on a step work on, with the shape and harmonic that it has by
    /// then. That's the phrase's, or what uses the table, if that's all the same sound.
    pub(crate) fn fx_instrument(&self, project: &Project, row: usize) -> Option<Instrument> {
        if self.screen != Screen::Table {
            let id = self.resolve_phrase_instrument(project, self.phrase_id, row)?;
            let rows = &project.phrases[self.phrase_id as usize].rows[..=row];
            // A new note goes back to the instrument's own. One that slides or stops doesn't
            let starts = |r: &PhraseRow| {
                r.note != EMPTY_U8 && r.note != NOTE_OFF && r.fx.iter().all(|f| f.cmd != FxCmd::Prt)
            };
            let note = rows.iter().rposition(starts).unwrap_or(0);
            return Some(with_fx(&project.instruments[id as usize], rows[note..].iter().flat_map(|r| &r.fx)));
        }
        let rows = &project.tables[self.table_id as usize].rows[..=row];
        let mut users = project
            .instruments
            .iter()
            .filter(|i| i.kind != InstrumentKind::None && i.default_table == self.table_id)
            .map(|i| with_fx(i, rows.iter().flat_map(|r| &r.fx)));
        let first = users.next()?;
        // SPEECH has other words for each bank
        let bank = |i: &Instrument| {
            (i.kind == InstrumentKind::Macrosynth && i.shape == 0x36).then(|| speech_bank(i.harmonic))
        };
        let same = |i: Instrument| (i.kind, i.shape, bank(&i)) == (first.kind, first.shape, bank(&first));
        users.all(same).then_some(first)
    }

    pub(crate) fn resolve_phrase_instrument(
        &self,
        project: &Project,
        phrase_id: u8,
        row_idx: usize,
    ) -> Option<u8> {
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

    pub(crate) fn picker_inst_kind(&self, project: &Project) -> Option<InstrumentKind> {
        self.fx_picker
            .resolved_inst
            .and_then(|id| project.instruments.get(id as usize))
            .map(|inst| inst.kind)
    }

    /// The commands in a group that work here. What the slot already holds is always included.
    pub(crate) fn picker_cmds(&self, project: &Project, group: FxCategory) -> Vec<FxCmd> {
        let kind = self.picker_inst_kind(project);
        let mut cmds: Vec<FxCmd> = FxCmd::ALL.iter().copied().filter(|c| c.category_for(kind) == group).collect();
        if group == FxCategory::Oscs {
            // Oscillator 1's wave first, as on its page
            cmds.sort_by_key(|&c| c != FxCmd::Shp);
        }
        cmds.retain(|c| {
            *c == self.fx_picker.original_cmd || c.check_available(kind, self.fx_picker.in_table).is_ok()
        });
        cmds
    }

    /// The groups that have anything to offer here.
    pub(crate) fn picker_groups(&self, project: &Project) -> Vec<FxCategory> {
        let mut groups = FxCategory::ALL.to_vec();
        groups.retain(|&g| !self.picker_cmds(project, g).is_empty());
        groups
    }

    /// Up/Down goes through the group's commands, Left/Right through the groups. Both wrap round.
    fn picker_step(&mut self, project: &Project, btn: Button) {
        fn step<T: Copy + PartialEq>(list: &[T], from: T, forwards: bool) -> T {
            let i = list.iter().position(|&x| x == from).unwrap_or(0);
            list[(i + if forwards { 1 } else { list.len() - 1 }) % list.len()]
        }
        let from = self.fx_picker.selected;
        let group = from.category_for(self.picker_inst_kind(project));
        self.fx_picker.selected = if matches!(btn, Button::Up | Button::Down) {
            step(&self.picker_cmds(project, group), from, btn == Button::Down)
        } else {
            let group = step(&self.picker_groups(project), group, btn == Button::Right);
            let cmds = self.picker_cmds(project, group);
            let place = self.fx_picker.places[group as usize];
            if cmds.contains(&place) { place } else { cmds[0] }
        };
        self.picker_remember(project);
    }

    fn picker_remember(&mut self, project: &Project) {
        let cmd = self.fx_picker.selected;
        let group = cmd.category_for(self.picker_inst_kind(project));
        self.fx_picker.places[group as usize] = cmd;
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

        self.fx_picker = FxPickerState {
            open: true,
            in_table,
            fx_index,
            selected: start_cmd,
            places: self.fx_picker.places,
            resolved_inst,
            original_cmd,
        };
        self.picker_remember(project);
    }

    /// Remembers an effect that was entered or cleared, so the next new one starts out the same.
    /// Not `FXO`, which has its own shortcut: Opt + Edit on an empty slot.
    pub(crate) fn remember_fx(&mut self, slot: FxSlot) {
        if !slot.is_empty() && slot.cmd != FxCmd::Fxo {
            self.last_fx_cmd = slot.cmd;
            self.last_fx_val = slot.val;
        }
    }

    /// Follows [`clear_fx`], given what was in the slot.
    fn fx_cleared(&mut self, old: FxSlot) {
        if old.is_empty() {
            self.set_status("SET FXO 00");
        } else {
            self.remember_fx(old);
            self.set_status("CLEARED FX");
        }
    }

    /// The value a command gets when it's put in a slot that held something else.
    pub(crate) fn new_fx_val(&self, cmd: FxCmd) -> u8 {
        if cmd == self.last_fx_cmd { self.last_fx_val } else { cmd.default_val() }
    }

    fn commit_fx_picker(&mut self, project: &mut Project) {
        self.fx_picker.open = false;
        let chosen = self.fx_picker.selected;
        let new_val = self.new_fx_val(chosen);

        let fi = self.fx_picker.fx_index;
        let slot = if self.fx_picker.in_table {
            &mut project.tables[self.table_id as usize].rows[self.table_row].fx[fi]
        } else {
            &mut project.phrases[self.phrase_id as usize].rows[self.phrase_row].fx[fi]
        };

        let changed = slot.cmd != chosen;
        if chosen == FxCmd::None {
            let old = std::mem::take(slot);
            self.remember_fx(old);
            self.set_status("CLEARED FX");
        } else {
            // A value left over from another command would mean something else entirely
            if changed {
                *slot = FxSlot::new(chosen, new_val);
            }
            let slot = *slot;
            self.remember_fx(slot);
            self.set_status(format!("SET {} {:02X}", slot.cmd.code(), slot.val));
        }
    }

    pub fn open_sample_browser(&mut self, target_inst: u8, start_dir: Option<&Path>) {
        let dir = if let Some(d) = start_dir {
            d.to_path_buf()
        } else if self.sample_browser.mode == BrowserMode::Wav
            && !self.sample_browser.dir.as_os_str().is_empty()
            && self.sample_browser.dir.exists()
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
        self.sample_browser.mode = BrowserMode::Wav;
        self.sample_browser.target_inst = target_inst;
        self.sample_browser.open = true;
        self.sample_browser.scan_dir(dir);
    }

    pub fn open_project_browser(&mut self, start_dir: Option<&Path>) {
        let dir = start_dir
            .map(|p| p.to_path_buf())
            .or_else(|| Some(self.songs_dir()).filter(|d| d.is_dir()))
            .unwrap_or_else(crate::saving::home);
        self.sample_browser.mode = BrowserMode::Project;
        self.sample_browser.open = true;
        self.sample_browser.scan_dir(dir);
    }

    pub fn set_theme_preset(&mut self, id: ThemeId) {
        self.theme_id = id;
        self.custom_theme = id.palette();
    }

    fn adjust_theme_color(&mut self, delta: i32) {
        let slot: &mut Color = match self.theme_editor.cursor {
            1 => &mut self.custom_theme.bg,
            2 => &mut self.custom_theme.panel,
            3 => &mut self.custom_theme.fg,
            4 => &mut self.custom_theme.accent,
            5 => &mut self.custom_theme.cyan,
            6 => &mut self.custom_theme.green,
            7 => &mut self.custom_theme.pink,
            _ => return,
        };
        let ch = match self.theme_editor.channel {
            0 => &mut slot.0,
            1 => &mut slot.1,
            _ => &mut slot.2,
        };
        *ch = (*ch as i32 + delta).clamp(0, 255) as u8;
    }

    /// Whether a press accepts the name being edited or cancels it. `None` if it does neither.
    pub(crate) fn name_editor_press(&mut self, btn: Button) -> Option<bool> {
        match btn {
            Button::Up => self.name_editor.step_char(1),
            Button::Down => self.name_editor.step_char(-1),
            Button::Right => self.name_editor.move_cursor(1),
            Button::Left => self.name_editor.move_cursor(-1),
            Button::Edit => return Some(true),
            Button::Opt if !self.held.shift => return Some(false),
            Button::Opt | Button::Alt => self.name_editor.backspace(),
            _ => {}
        }
        None
    }

    fn handle_project_subview(&mut self, btn: Button, project: &mut Project) -> UiAction {
        match self.project_sub {
            ProjectSubView::Main => UiAction::None,
            ProjectSubView::NameEdit => {
                match self.name_editor_press(btn) {
                    Some(true) => {
                        let new_name = self.name_editor.as_string();
                        project.name = new_name.clone();
                        self.project_sub = ProjectSubView::Main;
                        self.set_status(format!("RENAMED SONG -> {new_name}"));
                    }
                    Some(false) => {
                        self.project_sub = ProjectSubView::Main;
                        self.set_status("RENAME CANCELLED");
                    }
                    None => {}
                }
                UiAction::None
            }
            ProjectSubView::ThemeView => {
                if btn == Button::Opt {
                    self.project_sub = ProjectSubView::Settings;
                    return UiAction::None;
                }
                if self.held.edit {
                    match btn {
                        Button::Left | Button::Right | Button::Up | Button::Down => {
                            let sign = if matches!(btn, Button::Right | Button::Up) { 1 } else { -1 };
                            let coarse = matches!(btn, Button::Up | Button::Down);
                            if self.theme_editor.cursor == 0 {
                                let next = self.theme_id.step(sign);
                                self.set_theme_preset(next);
                                self.set_status(format!("THEME PRESET: {}", next.name()));
                            } else if (1..=7).contains(&self.theme_editor.cursor) {
                                let step = if coarse { sign * 24 } else { sign * 4 };
                                self.adjust_theme_color(step);
                            }
                            return UiAction::None;
                        }
                        Button::Edit => {
                            if self.theme_editor.cursor == 0 {
                                let next = self.theme_id.step(1);
                                self.set_theme_preset(next);
                                self.set_status(format!("THEME PRESET: {}", next.name()));
                            } else if self.theme_editor.cursor == 8 {
                                self.custom_theme = self.theme_id.palette();
                                self.set_status(format!("RESET {} PALETTE", self.theme_id.name()));
                            }
                            return UiAction::None;
                        }
                        _ => {}
                    }
                }
                match btn {
                    Button::Up => {
                        self.theme_editor.cursor = (self.theme_editor.cursor + 8) % 9;
                    }
                    Button::Down => {
                        self.theme_editor.cursor = (self.theme_editor.cursor + 1) % 9;
                    }
                    Button::Left => {
                        self.theme_editor.channel = (self.theme_editor.channel + 2) % 3;
                    }
                    Button::Right => {
                        self.theme_editor.channel = (self.theme_editor.channel + 1) % 3;
                    }
                    _ => {}
                }
                UiAction::None
            }
            ProjectSubView::Settings => self.settings_press(btn),
            ProjectSubView::RenderView => {
                if btn == Button::Opt {
                    self.project_sub = ProjectSubView::Main;
                    return UiAction::None;
                }
                if self.held.edit {
                    match btn {
                        Button::Left | Button::Right | Button::Up | Button::Down => {
                            let sign = if matches!(btn, Button::Right | Button::Up) { 1 } else { -1 };
                            let coarse = matches!(btn, Button::Up | Button::Down);
                            match self.render_cfg.cursor {
                                0 => self.render_cfg.mode = self.render_cfg.mode.toggle(),
                                1 => {
                                    let d = if coarse { sign * 8 } else { sign };
                                    // The whole song comes before 1 bar
                                    let bars = self.render_cfg.bars.unwrap_or(0) as i32 + d;
                                    self.render_cfg.bars = (bars > 0).then_some(bars.min(64) as u16);
                                }
                                _ => {}
                            }
                            return UiAction::None;
                        }
                        Button::Edit => match self.render_cfg.cursor {
                            0 => {
                                self.render_cfg.mode = self.render_cfg.mode.toggle();
                                return UiAction::None;
                            }
                            2 if self.render_cfg.progress.is_some() => {
                                return UiAction::CancelExport;
                            }
                            2 => {
                                return UiAction::RenderExport {
                                    mode: self.render_cfg.mode,
                                    bars: self.render_cfg.bars,
                                };
                            }
                            _ => return UiAction::None,
                        },
                        _ => {}
                    }
                }
                match btn {
                    Button::Up => self.render_cfg.cursor = (self.render_cfg.cursor + 2) % 3,
                    Button::Down => self.render_cfg.cursor = (self.render_cfg.cursor + 1) % 3,
                    _ => {}
                }
                UiAction::None
            }
            ProjectSubView::TimeStats => {
                if btn == Button::Opt {
                    self.project_sub = ProjectSubView::Main;
                }
                if btn != Button::Edit {
                    self.hammer.0 = 0;
                    return UiAction::None;
                }
                let (taps, last) = self.hammer;
                let quick = self.blink_ms.wrapping_sub(last) <= HAMMER_MS;
                self.hammer = (if quick { taps + 1 } else { 1 }, self.blink_ms);
                if self.hammer.0 >= HAMMER_TAPS {
                    self.hammer.0 = 0;
                    self.game = Some(Box::new(Game::new(self.blink_ms, self.game_best)));
                }
                UiAction::None
            }
        }
    }

    pub(crate) fn browser_press(&mut self, btn: Button, project: &mut Project) -> UiAction {
        if self.naming_folder {
            self.new_folder_press(btn);
            return UiAction::None;
        }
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
                        if self.sample_browser.mode == BrowserMode::Wav {
                            self.set_status(format!("PREVIEW: {}", ent.name));
                            return UiAction::PreviewWav { path: ent.path };
                        }
                    } else if btn == Button::Right {
                        self.sample_browser.scan_dir(ent.path);
                    }
                }
            }
            Button::Edit => {
                if let Some(ent) = self.sample_browser.selected().cloned() {
                    if ent.is_dir {
                        self.sample_browser.scan_dir(ent.path);
                    } else if self.sample_browser.mode == BrowserMode::Pick && self.sample_browser.cursor == NEW_FOLDER_ROW {
                        self.start_new_folder();
                    } else {
                        self.sample_browser.open = false;
                        match self.sample_browser.mode {
                            BrowserMode::Wav => {
                                let inst = self.sample_browser.target_inst;
                                self.set_status(format!("LOADING {}", ent.name));
                                return UiAction::LoadWav {
                                    instrument: inst,
                                    path: ent.path,
                                };
                            }
                            BrowserMode::Project => {
                                let action = if ent.is_module() {
                                    UiAction::ImportModule { path: ent.path }
                                } else {
                                    UiAction::LoadProjectFile { path: ent.path }
                                };
                                return self.guard_unsaved("LOAD SONG", action);
                            }
                            BrowserMode::Folder => self.start_search(project, &ent.path),
                            BrowserMode::Pick => self.pick_folder(ent.path),
                            BrowserMode::Instrument => return self.load_instrument_file(project, &ent.path),
                        }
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
        UiAction::None
    }

    fn on_press(&mut self, btn: Button, project: &mut Project) -> UiAction {
        // --- In-app Sample / Project File Browser modal ---
        if self.sample_browser.open {
            return self.browser_press(btn, project);
        }

        // --- Project Sub-Views ---
        if self.screen == Screen::Project && self.project_sub != ProjectSubView::Main {
            if btn == Button::Play {
                return UiAction::TogglePlaySong {
                    start_row: self.song_row,
                };
            }
            if self.held.shift && matches!(btn, Button::Left | Button::Right | Button::Up | Button::Down)
            {
                self.navigate_screen(btn, project);
                return UiAction::None;
            }
            return self.handle_project_subview(btn, project);
        }

        // While the hold-Edit effect picker is open, the D-pad browses it and Opt clears the slot
        if self.fx_picker.open {
            match btn {
                Button::Left | Button::Right | Button::Up | Button::Down => {
                    self.picker_step(project, btn);
                }
                Button::Opt => {
                    // The same as holding Opt first: clears the slot, or enters FXO 00 in an empty one
                    let fi = self.fx_picker.fx_index;
                    let slot = if self.fx_picker.in_table {
                        &mut project.tables[self.table_id as usize].rows[self.table_row].fx[fi]
                    } else {
                        &mut project.phrases[self.phrase_id as usize].rows[self.phrase_row].fx[fi]
                    };
                    let old = clear_fx(slot);
                    self.fx_picker.open = false;
                    self.fx_cleared(old);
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

        if let Some(kind) = self.kind_picker {
            return self.kind_picker_press(kind, btn);
        }
        if self.shape_picker.is_some() {
            return self.shape_picker_press(project, btn);
        }

        if self.naming_inst.is_some() {
            return self.naming_press(btn, project);
        }

        if self.selection.is_some() && self.selection_press(btn, project) {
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
            let inst = &project.instruments[self.inst_id as usize];
            if self.on_type_row(project) {
                self.kind_picker = Some(inst.kind);
                return UiAction::None;
            }
            if self.on_shape_row(project) {
                self.open_shape_picker(project);
                return UiAction::None;
            }
            let inst = &project.instruments[self.inst_id as usize];
            let on_source =
                self.screen == Screen::Instrument && self.page(inst) == InstPage::Main && self.inst_row == 1;
            if on_source && inst.kind == InstrumentKind::Analog {
                self.inst_page = InstPage::Osc(0);
                return UiAction::None;
            }
            if on_source && inst.missing_sample().is_some() {
                self.find_sample(project);
                return UiAction::None;
            }
            if on_source && inst.kind == InstrumentKind::Sampler {
                let start_dir = project.instruments[self.inst_id as usize]
                    .sample_path
                    .as_deref()
                    .and_then(|p| Path::new(p).parent());
                self.open_sample_browser(self.inst_id, start_dir);
                return UiAction::None;
            }
        }
        // Play button: L1 + R1 + Start (Shift + Alt + Play) exits cleanly on handhelds;
        // otherwise Song play or Shift+Play to loop the phrase (swapped on the Phrase screen),
        // or the chain on the Chain screen.
        if btn == Button::Play {
            if self.held.shift && self.held.alt {
                return self.guard_unsaved("QUIT", UiAction::Quit);
            }
            if self.live && self.screen == Screen::Song {
                if self.held.alt {
                    return UiAction::StopAll;
                }
                if self.held.shift {
                    return UiAction::Launch { row: self.song_row, mask: 0xFF };
                }
                let mask = if self.on_song_row() { 0xFF } else { 1 << self.song_track };
                return UiAction::LaunchOrStop { row: self.song_row, mask };
            }
            if self.held.shift && self.screen == Screen::Chain {
                return UiAction::TogglePlayChain {
                    track: self.song_track,
                    song_row: self.song_row,
                    chain: self.chain_id,
                    chain_row: self.chain_row,
                };
            }
            if self.held.shift != (self.screen == Screen::Phrase) {
                return UiAction::TogglePlayPhrase {
                    track: self.song_track,
                    phrase: self.phrase_id,
                };
            }
            return UiAction::TogglePlaySong {
                start_row: self.song_row,
            };
        }

        // The row numbers in LIVE mode only launch: there is no cell under the cursor to edit
        if self.on_song_row() {
            let dpad = matches!(btn, Button::Left | Button::Right | Button::Up | Button::Down);
            if btn == Button::Edit {
                self.set_status("MOVE ONTO A TRACK TO EDIT");
            }
            if matches!(btn, Button::Edit | Button::Opt) || (dpad && self.held.edit && !self.held.shift) {
                return UiAction::None;
            }
        }

        // M8 / LSDJ Screen Navigation Map: SHIFT + D-PAD
        if self.held.shift {
            match btn {
                // Shift also stands in for Select on a keyboard; a gamepad has the real one
                Button::Left if self.screen == Screen::Song && !self.pad_hints => {
                    self.map_peek = None; // don't cover up what just changed
                    return self.toggle_live();
                }
                Button::Left | Button::Right | Button::Up | Button::Down => {
                    self.navigate_screen(btn, project);
                    return UiAction::None;
                }
                Button::Edit => {
                    // Clone chain, phrase or instrument into next empty slot, or start a new one on an empty cell
                    return self.clone_under_cursor(project);
                }
                Button::Opt if self.screen == Screen::Mixer && self.mixer_col < TRACK_COUNT => {
                    let t = self.mixer_col;
                    project.mixer.track_solo[t] = !project.mixer.track_solo[t];
                    self.set_status(format!("TRACK {} SOLO {}", t + 1, project.mixer.track_solo[t]));
                    return UiAction::None;
                }
                Button::Opt if !self.held.edit && self.screen == Screen::Instrument => {
                    self.copy_instrument(project);
                    return UiAction::None;
                }
                Button::Opt if !self.held.edit => {
                    self.cycle_selection();
                    return UiAction::None;
                }
                _ => {}
            }
        }

        if btn == Button::Opt && self.held.alt {
            self.paste(project);
            return UiAction::None;
        }

        // OPT + D-PAD = previous / next track, phrase, table... without leaving the screen
        if self.held.opt
            && !self.held.edit
            && matches!(btn, Button::Left | Button::Right | Button::Up | Button::Down)
        {
            self.quick_nav(btn, project);
            return UiAction::None;
        }

        // OPT + EDIT = Clear/Cut cell (classic LSDJ/M8 B+A)
        if (btn == Button::Edit && self.held.opt) || (btn == Button::Opt && self.held.edit) {
            self.clear_cell(project);
            return UiAction::None;
        }

        // In LIVE mode Alt is only a modifier: a stray note would be heard over the clips
        if btn == Button::Alt && self.live && self.screen == Screen::Song {
            return UiAction::None;
        }

        // On the LAB, hear the sample from the cursor at its original pitch
        if btn == Button::Alt && self.lab_open() {
            return self.lab_hear(project);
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
                jump: None,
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

    /// The page showing for `inst`. The cursor may have come from one that `inst` doesn't have.
    pub(crate) fn page(&self, inst: &Instrument) -> InstPage {
        match self.inst_page {
            InstPage::Osc(_) if inst.kind != InstrumentKind::Analog => InstPage::Main,
            InstPage::Loop(_) if inst.kind != InstrumentKind::Sampler => InstPage::Main,
            InstPage::Mod(_) if inst.kind == InstrumentKind::None => InstPage::Main,
            page => page,
        }
    }

    /// Index of the ATTACK row on the Instrument screen. From there down, every kind has the same rows.
    pub(crate) fn inst_shared_row(kind: InstrumentKind) -> usize {
        match kind {
            InstrumentKind::Rings => 7,
            InstrumentKind::Sampler | InstrumentKind::Macrosynth => 6,
            _ => 5,
        }
    }

    /// Index of the TABLE row, the last on the Instrument screen's main page.
    pub(crate) fn inst_table_row(kind: InstrumentKind) -> usize {
        Self::inst_shared_row(kind) + 13
    }

    /// On the TABLE row of an instrument that has no table yet.
    pub(crate) fn on_empty_table_row(&self, project: &Project) -> bool {
        self.on_table_row(project) && project.instruments[self.inst_id as usize].default_table == EMPTY_U8
    }

    fn move_cursor(&mut self, dx: i32, dy: i32, project: &Project) {
        match self.screen {
            Screen::Song => {
                // LIVE mode has one more column, the row numbers, between the last track and the first
                let tracks = TRACK_COUNT as i32;
                let columns = tracks + self.live as i32;
                let col = if self.on_song_row() { tracks } else { self.song_track as i32 };
                let col = (col + dx).rem_euclid(columns);
                self.on_row_column = col == tracks;
                if !self.on_row_column {
                    self.song_track = col as usize;
                }
                self.set_song_row((self.song_row as i32 + dy).max(0) as usize);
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
                let on_digits = matches!(
                    self.page(&project.instruments[self.inst_id as usize]),
                    InstPage::Loop(1..)
                );
                if on_digits && dx != 0 {
                    self.loop_digit = (self.loop_digit as i32 + dx).clamp(0, LOOP_DIGITS as i32 - 1) as usize;
                } else if dx != 0 {
                    self.inst_id = (self.inst_id as i32 + dx).rem_euclid(INSTRUMENT_COUNT as i32) as u8;
                }
                let inst = &project.instruments[self.inst_id as usize];
                let max_row = Self::inst_table_row(inst.kind);
                let moved = |r: usize, last: usize| (r as i32 + dy).clamp(0, last as i32) as usize;
                // Going past either end of a page carries on to the next
                match self.page(inst) {
                    InstPage::Osc(r) if dy > 0 && r + 1 >= OSC_ROWS => {
                        (self.inst_page, self.inst_row) = (InstPage::Main, 0);
                    }
                    InstPage::Osc(r) => self.inst_page = InstPage::Osc(moved(r, OSC_ROWS - 1)),
                    InstPage::Loop(r) if dy > 0 && r + 1 >= LOOP_ROWS => {
                        (self.inst_page, self.inst_row) = (InstPage::Main, 0);
                    }
                    InstPage::Loop(r) => self.inst_page = InstPage::Loop(moved(r, LOOP_ROWS - 1)),
                    InstPage::Main if dy > 0 && self.inst_row >= max_row => {
                        self.inst_page = Self::next_inst_page(inst.kind, InstPage::Main, 1).unwrap_or_default();
                    }
                    InstPage::Main
                        if dy < 0 && self.inst_row == 0 && inst.kind == InstrumentKind::Analog =>
                    {
                        self.inst_page = InstPage::Osc(OSC_ROWS - 1);
                    }
                    InstPage::Main
                        if dy < 0 && self.inst_row == 0 && inst.kind == InstrumentKind::Sampler =>
                    {
                        self.inst_page = InstPage::Loop(LOOP_ROWS - 1);
                    }
                    InstPage::Main => {
                        (self.inst_page, self.inst_row) = (InstPage::Main, moved(self.inst_row, max_row));
                    }
                    InstPage::Mod(0) if dy < 0 => {
                        (self.inst_page, self.inst_row) = (InstPage::Main, max_row);
                    }
                    InstPage::Mod(r) if dy > 0 && r + 1 >= MOD_ROWS => self.inst_page = InstPage::File(0),
                    InstPage::Mod(r) => self.inst_page = InstPage::Mod(moved(r, MOD_ROWS - 1)),
                    InstPage::File(0) if dy < 0 && inst.kind == InstrumentKind::None => {
                        (self.inst_page, self.inst_row) = (InstPage::Main, max_row);
                    }
                    InstPage::File(0) if dy < 0 => self.inst_page = InstPage::Mod(MOD_ROWS - 1),
                    InstPage::File(r) => self.inst_page = InstPage::File(moved(r, FILE_ROWS - 1)),
                }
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
                // Tracks run across, with their settings below them; the settings beside them run down
                let col = self.mixer_col as i32;
                self.mixer_col = if self.mixer_col < TRACK_COUNT {
                    self.mixer_row = (self.mixer_row as i32 + dy).clamp(0, 3) as usize;
                    (col + dx).clamp(0, TRACK_COUNT as i32)
                } else if dx < 0 {
                    TRACK_COUNT as i32 - 1
                } else {
                    (col + dy).clamp(TRACK_COUNT as i32, 13)
                } as usize;
            }
            Screen::Project => {
                self.project_row = (self.project_row as i32 + dy).clamp(0, 12) as usize;
            }
            Screen::Perform => {} // see perform_press
            Screen::Lab => self.lab_move(dx, dy, project),
        }
    }

    fn tap_edit(&mut self, project: &mut Project) -> UiAction {
        match self.screen {
            Screen::Song => {
                let cur = project.song[self.song_row][self.song_track];
                if cur == EMPTY_U8 {
                    // The last one again. Shift + Edit starts a new one
                    project.song[self.song_row][self.song_track] = self.last_chain;
                    self.chain_id = self.last_chain;
                } else {
                    self.last_chain = cur;
                    self.chain_id = cur;
                }
            }
            Screen::Chain => {
                if self.chain_col == 0 {
                    let cur = project.chains[self.chain_id as usize].rows[self.chain_row].phrase;
                    if cur == EMPTY_U8 {
                        project.chains[self.chain_id as usize].rows[self.chain_row].phrase = self.last_phrase;
                        self.phrase_id = self.last_phrase;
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
                                jump: None,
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
                                jump: None,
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
                            let slot = row.fx[fi];
                            self.remember_fx(slot);
                        }
                    }
                    4 | 6 | 8 => {
                        let fi = (self.phrase_col - 3) / 2;
                        let slot = row.fx[fi];
                        self.remember_fx(slot);
                    }
                    _ => {}
                }
            }
            Screen::Instrument => {
                let inst = &project.instruments[self.inst_id as usize];
                if let InstPage::File(at) = self.page(inst) {
                    return self.file_tap(project, at);
                }
                if self.page(inst) == InstPage::Main && self.inst_row == Self::inst_table_row(inst.kind) {
                    let inst = &mut project.instruments[self.inst_id as usize];
                    if inst.default_table == EMPTY_U8 {
                        inst.default_table = self.last_table;
                        self.set_status(format!("TABLE {:02X} - {{S}}+→:OPEN", self.last_table));
                    } else {
                        self.last_table = inst.default_table;
                    }
                    return UiAction::None;
                }
                return UiAction::Audition {
                    track: self.song_track,
                    instrument: self.inst_id,
                    note: self.last_note,
                    jump: None,
                };
            }
            Screen::Perform => {} // see perform_press
            Screen::Lab if self.lab.row == LabRow::Detect => self.lab_find_hits(project),
            Screen::Lab => {}
            Screen::Project => match self.project_row {
                3 => {
                    self.name_editor.start(&project.name);
                    self.project_sub = ProjectSubView::NameEdit;
                }
                4 => {
                    return self.guard_unsaved("NEW SONG", UiAction::NewBlankProject);
                }
                5 => {
                    self.open_project_browser(None);
                }
                6 => {
                    return UiAction::SaveProject;
                }
                7 => self.open_save_as(project, false, UiAction::None),
                8 => return UiAction::BundleProject,
                9 => {
                    self.project_sub = ProjectSubView::RenderView;
                }
                10 => {
                    self.project_sub = ProjectSubView::TimeStats;
                }
                11 => {
                    self.project_sub = ProjectSubView::Settings;
                }
                12 => {
                    return self.guard_unsaved("QUIT", UiAction::Quit);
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
                let inst = self.fx_instrument(project, self.phrase_row);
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
                            jump: None,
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
                        let slot = row.fx[fi];
                        self.remember_fx(slot);
                    }
                    4 | 6 | 8 => {
                        let fi = (self.phrase_col - 3) / 2;
                        row.fx[fi].val = step_fx(row.fx[fi], inst.as_ref(), sign > 0, coarse);
                        let slot = row.fx[fi];
                        self.remember_fx(slot);
                    }
                    _ => {}
                }
            }
            Screen::Instrument => {
                if self.on_type_row(project) {
                    return UiAction::None; // its picker does this
                }
                let inst = &mut project.instruments[self.inst_id as usize];
                let page = self.page(inst);
                if page == InstPage::Main && self.inst_row == Self::inst_table_row(inst.kind) {
                    // Below table 00 is "no table".
                    let cur = if inst.default_table == EMPTY_U8 { -1 } else { inst.default_table as i32 };
                    let next = (cur + step).clamp(-1, 0xFE);
                    inst.default_table = if next < 0 { EMPTY_U8 } else { next as u8 };
                    if next >= 0 {
                        self.last_table = next as u8;
                    }
                    return UiAction::None;
                }
                let adj_u8 = |v: &mut u8| {
                    *v = (*v as i32 + step).clamp(0, 255) as u8;
                };
                let shared = Self::inst_shared_row(inst.kind);
                if let InstPage::File(_) = page {
                    return UiAction::None;
                } else if let InstPage::Mod(at) = page {
                    Self::mod_adjust(inst, at, sign, step);
                } else if let InstPage::Osc(at) = page {
                    Self::osc_adjust(inst, at, sign, coarse);
                } else if let InstPage::Loop(at) = page {
                    self.loop_adjust(project, at, sign);
                } else if self.inst_row >= shared {
                    match self.inst_row - shared {
                        0 => adj_u8(&mut inst.env_attack),
                        1 => adj_u8(&mut inst.env_hold),
                        2 => adj_u8(&mut inst.env_decay),
                        3 => adj_u8(&mut inst.env_sustain),
                        4 => adj_u8(&mut inst.env_release),
                        5 => inst.filter_mode = inst.filter_mode.step(sign),
                        6 => adj_u8(&mut inst.cutoff),
                        7 => adj_u8(&mut inst.resonance),
                        8 => adj_u8(&mut inst.volume),
                        9 => adj_u8(&mut inst.pan),
                        10 => adj_u8(&mut inst.chorus_send),
                        11 => adj_u8(&mut inst.delay_send),
                        12 => adj_u8(&mut inst.reverb_send),
                        _ => {}
                    }
                } else if inst.kind == InstrumentKind::Sampler {
                    match self.inst_row {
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
                            let n = (inst.slices as i32 + d).max(0) as usize;
                            let sample = inst.sample_slot.and_then(|s| project.samples.get(s as usize));
                            inst.reslice(sample.map_or(0, |s| s.frames()), |i| i.set_equal_slices(n));
                        }
                        5 => inst.play_mode = inst.play_mode.step(sign),
                        _ => {}
                    }
                } else {
                    match self.inst_row {
                        1 => return UiAction::None, // it has a menu
                        // Chip channels without this control show "--", so leave it alone
                        r @ (2 | 3)
                            if inst.kind == InstrumentKind::Chiptune
                                && chip_params(inst.shape, 0, 0)[r - 2].is_none() => {}
                        2 => inst.timbre = choices::step(inst, Control::Timbre, inst.timbre, sign > 0, coarse),
                        3 => inst.color = choices::step(inst, Control::Color, inst.color, sign > 0, coarse),
                        4 if inst.kind == InstrumentKind::Macrosynth => {
                            // Braids models show "--" here, so leave it alone
                            if plaits_model(inst.shape).is_some() {
                                inst.harmonic = choices::step(inst, Control::Harmonic, inst.harmonic, sign > 0, coarse);
                            }
                        }
                        4 if inst.kind == InstrumentKind::Rings => adj_u8(&mut inst.damp),
                        5 if inst.kind == InstrumentKind::Rings => adj_u8(&mut inst.position),
                        4..=6 => inst.transpose = (inst.transpose as i32 + sign).clamp(-48, 48) as i8,
                        _ => {}
                    }
                }
                return UiAction::Audition {
                    track: self.song_track,
                    instrument: self.inst_id,
                    note: self.last_note,
                    jump: None,
                };
            }
            Screen::Table => {
                let inst = self.fx_instrument(project, self.table_row);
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
                        let slot = row.fx[fi];
                        self.remember_fx(slot);
                    }
                    3 | 5 | 7 => {
                        let fi = (self.table_col - 2) / 2;
                        row.fx[fi].val = step_fx(row.fx[fi], inst.as_ref(), sign > 0, coarse);
                        let slot = row.fx[fi];
                        self.remember_fx(slot);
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
                0..=7 if self.mixer_row == 2 => project.mixer.step_duck_by(self.mixer_col, sign),
                0..=7 => {
                    let mx = &mut project.mixer;
                    let v = match self.mixer_row {
                        0 => &mut mx.track_volume,
                        1 => &mut mx.track_pan,
                        _ => &mut mx.duck_amount,
                    };
                    let v = &mut v[self.mixer_col];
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
            Screen::Perform => {} // see perform_press
            Screen::Lab => return self.lab_adjust(project, sign, coarse),
            Screen::Project => match self.project_row {
                0 => {
                    let delta = if coarse { sign as f32 * 10.0 } else { sign as f32 };
                    project.bpm = (project.bpm + delta).clamp(40.0, 255.0);
                }
                1 => {
                    let delta = if coarse { sign * 12 } else { sign };
                    project.transpose = (project.transpose as i32 + delta).clamp(-24, 24) as i8;
                }
                2 => {
                    project.mixer.master_volume =
                        (project.mixer.master_volume as i32 + step).clamp(0, 255) as u8;
                }
                _ => {}
            },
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
                    // Clearing an already empty note enters a note-off, as on the M8.
                    0 if row.note == EMPTY_U8 => {
                        row.note = NOTE_OFF;
                        self.set_status("NOTE OFF");
                    }
                    0 if row.note == NOTE_OFF => row.note = EMPTY_U8,
                    // The rest of the step belongs to the note, so it goes too.
                    0 => {
                        let old = std::mem::take(row);
                        for slot in old.fx {
                            self.remember_fx(slot);
                        }
                    }
                    1 => row.velocity = EMPTY_U8,
                    2 => row.instrument = EMPTY_U8,
                    3..=8 => {
                        let fi = (self.phrase_col - 3) / 2;
                        let old = clear_fx(&mut row.fx[fi]);
                        self.fx_cleared(old);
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
                        let old = clear_fx(&mut row.fx[fi]);
                        self.fx_cleared(old);
                    }
                    _ => {}
                }
            }
            Screen::Instrument => {
                let inst = &mut project.instruments[self.inst_id as usize];
                let page = self.page(inst);
                if let InstPage::Mod(at) = page {
                    Self::mod_clear(inst, at);
                } else if let InstPage::Osc(at) = page {
                    Self::osc_clear(inst, at);
                } else if let InstPage::Loop(at) = page {
                    Self::loop_clear(inst, at);
                } else if page == InstPage::Main && self.inst_row == Self::inst_table_row(inst.kind) {
                    inst.default_table = EMPTY_U8;
                }
            }
            Screen::Lab => self.lab_clear(project),
            _ => {}
        }
    }

    fn clone_under_cursor(&mut self, project: &mut Project) -> UiAction {
        match self.screen {
            Screen::Lab => return self.lab_split(project),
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
                } else if let Some(new) = project.next_unused_chain() {
                    project.song[self.song_row][self.song_track] = new;
                    self.chain_id = new;
                    self.last_chain = new;
                    self.set_status(format!("NEW CHAIN {new:02X}"));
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
                } else if let Some(new) = project.next_unused_phrase() {
                    project.chains[self.chain_id as usize].rows[self.chain_row].phrase = new;
                    self.phrase_id = new;
                    self.last_phrase = new;
                    self.set_status(format!("NEW PHRASE {new:02X}"));
                }
            }
            Screen::Instrument if self.on_empty_table_row(project) => {
                if let Some(new) = project.next_unused_table() {
                    project.instruments[self.inst_id as usize].default_table = new;
                    self.last_table = new;
                    self.set_status(format!("TABLE {new:02X} - {{S}}+→:OPEN"));
                }
            }
            Screen::Instrument if self.on_table_row(project) => self.clone_table(project),
            Screen::Instrument => self.clone_instrument(project),
            _ => {}
        }
        UiAction::None
    }

}
