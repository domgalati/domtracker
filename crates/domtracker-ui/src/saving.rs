//! Where songs are saved: the open song's file, the SAVE AS and BUNDLE panels, and the folder picker.

use std::path::{Path, PathBuf};

use domtracker_core::model::{InstrumentKind, Project};
use domtracker_core::patch::{full_path, path_from, safe_file_name};

use crate::framebuffer::{Framebuffer, Theme};
use crate::render::PANE_H;
use crate::state::{BrowserMode, Button, UiAction, UiState};

/// Where new songs go until another folder is chosen, in the folder DomTracker runs from.
pub const SONGS_DIR: &str = "songs";

/// How many characters fit across a side pane.
const PANE_CHARS: usize = 16;

/// The file of the open song.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SongFile {
    /// Empty if it has none yet.
    pub path: PathBuf,
    /// What the song was called when it was opened or last saved. A new name means a new file.
    pub name: String,
    /// Ask before replacing it, as what's open came from an autosave.
    pub ask: bool,
}

impl SongFile {
    pub fn new(path: &Path, name: &str) -> Self {
        Self { path: full_path(path), name: name.to_string(), ask: false }
    }

    pub fn exists(&self) -> bool {
        !self.path.as_os_str().is_empty()
    }
}

/// The SAVE AS panel, or the one for BUNDLE.
#[derive(Debug, Clone)]
pub struct SaveAs {
    pub dir: PathBuf,
    pub name: String,
    /// Makes a copy with its samples, and the open song keeps its own file.
    pub bundle: bool,
    pub row: usize,
    /// Something is there already.
    pub replaces: bool,
    /// The name editor is open.
    pub naming: bool,
    /// Done once the song is saved.
    pub next: Box<UiAction>,
}

pub const FOLDER: usize = 0;
pub const NAME: usize = 1;
pub const GO: usize = 2;

impl SaveAs {
    /// The file it makes, or the folder of a bundle.
    pub fn target(&self) -> PathBuf {
        let name = song_file_name(&self.name);
        self.dir.join(if self.bundle { format!("{name}_bundle") } else { format!("{name}.dtr") })
    }
}

/// The name of a song's file, without the extension.
pub fn song_file_name(name: &str) -> String {
    if name.trim().is_empty() { "UNTITLED".to_string() } else { safe_file_name(name) }
}

/// Whether both lead to the same file, even if it has more than one name, as on a disk that takes `A` for `a`.
pub fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => full_path(a) == full_path(b),
    }
}

/// The folder DomTracker runs from.
pub(crate) fn home() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"))
}

/// A path to show, which starts from DomTracker's folder if it's in there.
pub fn show_path(path: &Path) -> String {
    path.strip_prefix(home()).map_or_else(
        |_| path.to_string_lossy().into_owned(),
        |rest| rest.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"),
    )
}

/// The same for a folder.
pub fn show_dir(dir: &Path) -> String {
    match show_path(dir) {
        s if s.is_empty() => "./".to_string(),
        s if s.ends_with(['/', '\\']) => s,
        s => s + "/",
    }
}

/// The end of a long text, which is where paths differ.
fn tail(text: &str, width: usize) -> String {
    let len = text.chars().count();
    if len <= width {
        return text.to_string();
    }
    "..".to_string() + &text.chars().skip(len + 2 - width).collect::<String>()
}

/// Breaks a path into lines, leaving out the start if it needs too many.
fn lines_of(path: &str, width: usize, most: usize) -> Vec<String> {
    let chars: Vec<char> = tail(path, width * most).chars().collect();
    chars.chunks(width).map(|c| c.iter().collect()).collect()
}

impl UiState {
    /// Where new songs go, as a full path.
    pub fn songs_dir(&self) -> PathBuf {
        full_path(&home().join(&self.settings.songs_dir))
    }

    /// Call when a song has been opened from a file or saved to one.
    pub fn set_song_file(&mut self, file: SongFile) {
        // One that's still to be saved can't be opened next time
        if file.path.is_file() {
            self.settings.last_song = path_from(&home(), &file.path);
        }
        self.song_file = file;
    }

    /// The file SAVE writes: the one it came from, or beside that if it has a new name since.
    /// `None` if nobody has chosen a place for it.
    pub fn save_target(&self, project: &Project) -> Option<PathBuf> {
        let file = &self.song_file;
        if !file.exists() {
            return None;
        }
        Some(if project.name == file.name {
            file.path.clone()
        } else {
            file.path.with_file_name(format!("{}.dtr", song_file_name(&project.name)))
        })
    }

    /// Whether saving here would replace something other than the open song.
    pub fn replaces_other(&self, target: &Path) -> bool {
        target.exists() && (self.song_file.ask || !self.song_file.exists() || !same_file(target, &self.song_file.path))
    }

    /// Opens SAVE AS, or with `bundle` the panel for that. `next` is done after saving.
    pub fn open_save_as(&mut self, project: &Project, bundle: bool, next: UiAction) {
        let beside = self.song_file.path.parent().filter(|_| self.song_file.exists() && !bundle);
        let dir = beside.map_or_else(|| self.songs_dir(), Path::to_path_buf);
        self.save_as = Some(SaveAs {
            dir,
            name: project.name.clone(),
            bundle,
            row: if bundle { GO } else { NAME },
            replaces: false,
            naming: false,
            next: Box::new(next),
        });
        self.check_save_as();
    }

    /// Looks at what's there, so drawing doesn't have to.
    fn check_save_as(&mut self) {
        let Some(s) = &self.save_as else { return };
        let target = s.target();
        let replaces = if s.bundle { target.exists() } else { self.replaces_other(&target) };
        self.save_as.as_mut().unwrap().replaces = replaces;
    }

    /// Every button goes here while the panel is open.
    pub(crate) fn save_as_press(&mut self, btn: Button, project: &mut Project) -> UiAction {
        if self.sample_browser.open {
            return self.browser_press(btn, project);
        }
        if btn == Button::Play {
            return UiAction::TogglePlaySong { start_row: self.song_row };
        }
        let Some(s) = &mut self.save_as else { return UiAction::None };
        if s.naming {
            if let Some(accepted) = self.name_editor_press(btn) {
                let s = self.save_as.as_mut().unwrap();
                s.naming = false;
                if accepted {
                    (s.name, s.row) = (self.name_editor.as_string(), GO);
                }
                self.check_save_as();
            }
            return UiAction::None;
        }
        // A bundle is called what the song is
        let rows: &[usize] = if s.bundle { &[FOLDER, GO] } else { &[FOLDER, NAME, GO] };
        let at = rows.iter().position(|&r| r == s.row).unwrap_or(0);
        match btn {
            Button::Up => s.row = rows[at.saturating_sub(1)],
            Button::Down => s.row = rows[(at + 1).min(rows.len() - 1)],
            Button::Opt => {
                let what = if s.bundle { "NOT BUNDLED" } else { "NOT SAVED" };
                self.save_as = None;
                self.set_status(what);
            }
            Button::Edit => match s.row {
                FOLDER => {
                    let dir = s.dir.clone();
                    self.open_folder_picker(&dir);
                }
                NAME => {
                    s.naming = true;
                    let name = s.name.clone();
                    self.name_editor.start(&name);
                }
                _ => return self.save_as_go(),
            },
            _ => {}
        }
        UiAction::None
    }

    fn save_as_go(&mut self) -> UiAction {
        self.check_save_as();
        let Some(s) = self.save_as.clone() else { return UiAction::None };
        let path = s.target();
        if !s.bundle {
            return UiAction::SaveAs { path, name: s.name, next: s.next };
        }
        if self.song_file.exists() && self.song_file.path.parent().is_some_and(|d| same_file(d, &path)) {
            self.notify("ALREADY IN THIS BUNDLE", vec![
                "THE OPEN SONG IS IN THAT FOLDER.".into(),
                "USE SAVE TO UPDATE IT, OR CHOOSE".into(),
                "ANOTHER FOLDER FOR A COPY.".into(),
            ]);
            return UiAction::None;
        }
        let bundle = UiAction::BundleTo { dir: path.clone() };
        if !s.replaces {
            return bundle;
        }
        self.ask_replace("REPLACE EXISTING BUNDLE?", show_dir(&path), bundle);
        UiAction::None
    }

    /// Chooses the folder for SAVE AS or BUNDLE if that's open, and otherwise the songs folder.
    pub(crate) fn open_folder_picker(&mut self, dir: &Path) {
        if dir == self.songs_dir() {
            let _ = std::fs::create_dir_all(dir); // if it can't be made, the one around it opens
        }
        let dir = dir.ancestors().find(|d| d.is_dir()).map_or_else(home, Path::to_path_buf);
        self.sample_browser.mode = BrowserMode::Pick;
        self.sample_browser.open = true;
        self.sample_browser.scan_dir(dir);
    }

    pub(crate) fn pick_folder(&mut self, dir: PathBuf) {
        self.sample_browser.open = false;
        match &mut self.save_as {
            Some(s) => {
                (s.dir, s.row) = (dir, GO);
                self.check_save_as();
            }
            None => {
                let dir = path_from(&home(), &dir);
                self.settings.songs_dir = if dir.is_empty() { ".".into() } else { dir };
                self.set_status(format!("NEW SONGS GO IN {}", show_dir(&self.songs_dir())));
            }
        }
    }

    pub(crate) fn start_new_folder(&mut self) {
        self.name_editor.start("NEW");
        self.naming_folder = true;
    }

    /// The name editor while it's open for a new folder.
    pub(crate) fn new_folder_press(&mut self, btn: Button) {
        let Some(accepted) = self.name_editor_press(btn) else { return };
        self.naming_folder = false;
        if !accepted {
            return;
        }
        let dir = self.sample_browser.dir.join(self.name_editor.as_string());
        match std::fs::create_dir(&dir) {
            Err(e) if !dir.is_dir() => {
                let mut lines = vec![tail(&show_dir(&dir), 36)];
                lines.extend(crate::render::wrap(&e.to_string(), 36).into_iter().take(3));
                self.notify("COULD NOT MAKE THE FOLDER", lines);
            }
            _ => self.sample_browser.scan_dir(dir),
        }
    }

    pub(crate) fn save_as_help(&self) -> &'static str {
        match &self.save_as {
            Some(s) if s.naming => "↑↓:CHAR  ←→:POS  {A}:DEL  {E}:OK  {O}:BACK",
            Some(s) => match s.row {
                FOLDER => "{E}:CHOOSE A FOLDER  {O}:CANCEL",
                NAME => "{E}:RENAME  {O}:CANCEL",
                _ if s.bundle => "{E}:BUNDLE  {O}:CANCEL",
                _ => "{E}:SAVE  {O}:CANCEL",
            },
            None => "",
        }
    }

    pub(crate) fn render_save_as(&self, fb: &mut Framebuffer, s: &SaveAs, project: &Project, t: &Theme) {
        let title = if s.bundle { "BUNDLE: A COPY WITH ITS SAMPLES" } else { "SAVE AS" };
        fb.draw_str_px(8, 25, title, t.cyan, None);
        fb.fill_rect(6, 34, 190, 1, t.border);
        let rows = [
            (FOLDER, "FOLDER", tail(&show_dir(&s.dir), 21)),
            (NAME, "NAME", s.name.chars().take(21).collect()),
            (GO, "", if s.bundle { "[BUNDLE HERE]" } else { "[SAVE HERE]" }.to_string()),
        ];
        for (row, label, val) in rows {
            let (py, cur) = (44 + row * 16, s.row == row);
            fb.draw_str_px(10, py, label, t.dim, None);
            let col = match row {
                _ if cur => t.on_accent,
                GO => t.green,
                NAME if s.bundle => t.dim,
                _ => t.fg,
            };
            fb.draw_str_px(62, py, &val, col, cur.then_some(t.accent));
        }

        fb.fill_rect(6, 98, 190, 1, t.border);
        fb.draw_str_px(10, 106, "WRITES", t.dim, None);
        let target = if s.bundle { show_dir(&s.target()) } else { show_path(&s.target()) };
        for (i, line) in lines_of(&target, 30, 4).iter().enumerate() {
            fb.draw_str_px(10, 118 + i * 10, line, t.fg, None);
        }
        let own = !s.bundle && !s.replaces && self.song_file.exists() && same_path(&s.target(), &self.song_file.path);
        let (note, col) = match (s.replaces, s.bundle) {
            (true, true) => ("REPLACES A BUNDLE: ASKS FIRST", t.red),
            (true, false) => ("REPLACES A FILE: ASKS FIRST", t.red),
            _ if own => ("THIS SONG'S OWN FILE", t.cyan),
            (false, true) => ("A NEW FOLDER", t.green),
            (false, false) => ("A NEW FILE", t.green),
        };
        fb.draw_str_px(10, 164, note, col, None);

        self.draw_split_pane(fb, 202, 25, 112, PANE_H, t);
        fb.draw_str_px(208, 31, if s.bundle { "THE COPY HAS" } else { "AFTER SAVING" }, t.accent, None);
        fb.fill_rect(208, 41, 100, 1, t.border);
        let lines: &[&str] = match (s.bundle, self.song_file.exists()) {
            (true, _) => &["THE SONG", "ITS WAV FILES", "", "MOVE THE WHOLE", "FOLDER ANYWHERE.", "", "YOU CARRY ON IN", "THE ORIGINAL."],
            (false, true) => &["SAVE WRITES TO", "THE NEW FILE.", "", "THE OLD ONE", "STAYS AS IT IS."],
            (false, false) => &["SAVE WRITES TO", "THIS FILE."],
        };
        for (i, line) in lines.iter().enumerate() {
            fb.draw_str_px(208, 48 + i * 11, line, t.fg, None);
        }
        let samplers = project.instruments.iter().filter(|i| i.kind == InstrumentKind::Sampler && i.sample_path.is_some());
        if !s.bundle && samplers.count() > 0 {
            for (i, line) in ["WAV FILES STAY", "WHERE THEY ARE.", "BUNDLE COPIES", "THEM TOO."].iter().enumerate() {
                fb.draw_str_px(208, 120 + i * 11, line, t.dim, None);
            }
        }
        if s.naming {
            self.render_name_edit(fb, "SONG NAME", t);
        }
    }

    /// The side pane for the file rows of PROJECT.
    pub(crate) fn render_file_pane(&self, fb: &mut Framebuffer, project: &Project, t: &Theme) {
        fb.draw_str_px(208, 31, "SAVE WRITES TO", t.accent, None);
        fb.fill_rect(208, 41, 100, 1, t.border);
        match self.save_target(project) {
            Some(path) => {
                let lines = lines_of(&show_path(&path), PANE_CHARS, 5);
                for (i, line) in lines.iter().enumerate() {
                    fb.draw_str_px(208, 48 + i * 10, line, t.fg, None);
                }
                let renamed = path != self.song_file.path;
                let note: &[&str] = match (renamed, self.song_file.ask) {
                    (true, _) => &["A NEW FILE, FOR", "THE NEW NAME"],
                    (_, true) => &["RECOVERED, SO IT", "ASKS FIRST"],
                    _ => &["THIS SONG'S FILE"],
                };
                for (i, line) in note.iter().enumerate() {
                    fb.draw_str_px(208, 104 + i * 10, line, if renamed { t.accent } else { t.cyan }, None);
                }
            }
            None => {
                for (i, line) in ["NO FILE YET.", "SAVE ASKS FOR A", "FOLDER AND NAME."].iter().enumerate() {
                    fb.draw_str_px(208, 48 + i * 10, line, t.fg, None);
                }
            }
        }
        let samples = project.instruments.iter().filter(|i| i.kind == InstrumentKind::Sampler && i.sample_slot.is_some());
        fb.draw_str_px(208, 136, &format!("SAMPLES: {}", samples.count()), t.green, None);
        let missing = project.instruments.iter().filter(|i| i.missing_sample().is_some()).count();
        if missing > 0 {
            fb.draw_str_px(208, 147, &format!("MISSING: {missing}"), t.red, None);
        }
        fb.draw_str_px(208, 168, &self.hint("PRESS {E} TO RUN"), t.accent, None);
    }

    /// What the SAVE row of PROJECT shows.
    pub(crate) fn save_row(&self, project: &Project) -> String {
        self.save_target(project).map_or("CHOOSE A PLACE >".to_string(), |path| tail(&show_path(&path), 19))
    }
}

/// As `same_file`, without looking at the disk.
fn same_path(a: &Path, b: &Path) -> bool {
    full_path(a) == full_path(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{ProjectSubView, Screen};
    use domtracker_core::io::create_demo_project;
    use domtracker_core::sequencer::{PlayMode, TrackPlayhead};
    use std::fs;

    fn tap(ui: &mut UiState, p: &mut Project, btn: Button) -> UiAction {
        let action = ui.set_button(btn, true, p);
        ui.set_button(btn, false, p);
        let heads = [TrackPlayhead::default(); 8];
        ui.render(&mut Framebuffer::new(), p, PlayMode::Stopped, &heads, &[0.0; 8], &[0.0; domtracker_dsp::engine::SCOPE_LEN]);
        action
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("domtracker_saving_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn panel(ui: &UiState) -> &SaveAs {
        ui.save_as.as_ref().expect("the panel is open")
    }

    #[test]
    fn save_goes_back_to_the_songs_own_file_until_it_has_a_new_name() {
        let mut p = create_demo_project(44100);
        let mut ui = UiState::default();
        assert_eq!(ui.save_target(&p), None);
        // The file can be called something else than the song
        let file = folder("own").join("OLD_COPY.dtr");
        ui.set_song_file(SongFile::new(&file, &p.name));
        assert_eq!(ui.save_target(&p), Some(file.clone()));
        fs::write(&file, "").unwrap();
        assert!(!ui.replaces_other(&file));
        p.name = "RENAMED".into();
        let renamed = file.with_file_name("RENAMED.dtr");
        assert_eq!(ui.save_target(&p), Some(renamed.clone()));
        assert!(!ui.replaces_other(&renamed));
        fs::write(&renamed, "").unwrap();
        assert!(ui.replaces_other(&renamed));
        // One that was recovered asks, even about its own
        ui.song_file.ask = true;
        assert!(ui.replaces_other(&file));
        // Only a file that's there is opened next time
        ui.set_song_file(SongFile::new(&file, "OLD"));
        ui.set_song_file(SongFile::new(&file.with_file_name("NOT_YET.dtr"), "NOT_YET"));
        assert!(ui.settings.last_song.ends_with("OLD_COPY.dtr"));
        fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }

    #[test]
    fn save_as_picks_a_folder_and_name_with_buttons_only() {
        let dir = folder("as");
        fs::write(dir.join("SONG.dtr"), "").unwrap();
        let mut p = create_demo_project(44100);
        p.name = "SONG".into();
        // From any screen, as saving before quitting can lead here
        let mut ui = UiState { screen: Screen::Perform, ..Default::default() };
        ui.settings.songs_dir = dir.to_string_lossy().into_owned();
        ui.open_save_as(&p, false, UiAction::Quit);
        assert!(panel(&ui).replaces && panel(&ui).dir == dir && panel(&ui).row == NAME);

        tap(&mut ui, &mut p, Button::Edit);
        tap(&mut ui, &mut p, Button::Up);
        assert_eq!(panel(&ui).name, "SONG", "not until it's accepted");
        tap(&mut ui, &mut p, Button::Edit);
        assert_eq!((panel(&ui).name.as_str(), panel(&ui).row, panel(&ui).replaces), ("SONH", GO, false));

        // Into a new folder
        tap(&mut ui, &mut p, Button::Up);
        tap(&mut ui, &mut p, Button::Up);
        tap(&mut ui, &mut p, Button::Edit);
        let names: Vec<&str> = ui.sample_browser.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["USE THIS FOLDER", "NEW FOLDER", ".."]);
        tap(&mut ui, &mut p, Button::Down);
        tap(&mut ui, &mut p, Button::Edit);
        assert!(ui.naming_folder);
        tap(&mut ui, &mut p, Button::Opt);
        assert!(!ui.naming_folder && ui.sample_browser.open);
        tap(&mut ui, &mut p, Button::Edit);
        tap(&mut ui, &mut p, Button::Edit);
        assert_eq!(ui.sample_browser.dir, dir.join("NEW"));
        tap(&mut ui, &mut p, Button::Edit);
        assert!(!ui.sample_browser.open && ui.settings.songs_dir == dir.to_string_lossy());
        let action = tap(&mut ui, &mut p, Button::Edit);
        let UiAction::SaveAs { path, name, next } = action else { panic!("{action:?}") };
        assert_eq!((path, name.as_str()), (dir.join("NEW").join("SONH.dtr"), "SONH"));
        assert!(matches!(*next, UiAction::Quit) && p.name == "SONG" && !ui.dirty);

        // It stays open until the song is saved, and can be left
        tap(&mut ui, &mut p, Button::Opt);
        assert!(ui.save_as.is_none() && ui.screen == Screen::Perform);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_bundle_asks_before_replacing_and_never_replaces_the_open_song() {
        let dir = folder("bundle");
        let mut p = create_demo_project(44100);
        p.name = "SONG".into();
        let mut ui = UiState::default();
        ui.settings.songs_dir = dir.to_string_lossy().into_owned();
        ui.open_save_as(&p, true, UiAction::None);
        let bundle = dir.join("SONG_bundle");
        assert!(matches!(tap(&mut ui, &mut p, Button::Edit), UiAction::BundleTo { dir } if dir == bundle));
        fs::create_dir(&bundle).unwrap();
        assert!(matches!(tap(&mut ui, &mut p, Button::Edit), UiAction::None));
        ui.set_button(Button::Edit, true, &mut p);
        assert!(matches!(ui.tick_frame(800), UiAction::BundleTo { dir } if dir == bundle));
        ui.set_button(Button::Edit, false, &mut p);

        ui.set_song_file(SongFile::new(&bundle.join("SONG.dtr"), "SONG"));
        assert!(matches!(tap(&mut ui, &mut p, Button::Edit), UiAction::None));
        assert_eq!(ui.confirm.take().unwrap().title, "ALREADY IN THIS BUNDLE");
        // The name can't be reached, as a bundle has the song's
        tap(&mut ui, &mut p, Button::Up);
        assert_eq!(panel(&ui).row, FOLDER);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_songs_folder_is_picked_from_settings() {
        let dir = folder("pick");
        fs::create_dir(dir.join("LIVE")).unwrap();
        let mut p = create_demo_project(44100);
        let mut ui = UiState { screen: Screen::Project, project_sub: ProjectSubView::Settings, ..Default::default() };
        ui.settings.songs_dir = dir.to_string_lossy().into_owned();
        ui.settings_row = crate::settings::SONGS;
        tap(&mut ui, &mut p, Button::Edit);
        for btn in [Button::Down, Button::Down, Button::Down, Button::Edit, Button::Edit] {
            tap(&mut ui, &mut p, btn);
        }
        assert_eq!(ui.songs_dir(), dir.join("LIVE"));
        assert!(!ui.sample_browser.open && ui.project_sub == ProjectSubView::Settings);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn paths_fit_where_they_are_shown() {
        assert_eq!(show_path(&home().join("songs").join("A.dtr")), "songs/A.dtr");
        assert_eq!((show_dir(&home()).as_str(), show_dir(&home().join("songs")).as_str()), ("./", "songs/"));
        let long = "abcdefghij".repeat(20);
        assert_eq!(tail(&long, 19).chars().count(), 19);
        assert!(lines_of(&long, 16, 5).len() == 5 && lines_of(&long, 16, 5)[4].ends_with("hij"));
        assert_eq!(lines_of("a.dtr", 16, 5), ["a.dtr"]);
    }
}
