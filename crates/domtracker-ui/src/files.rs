//! Reusing instruments: cloning, copying and pasting them, and the FILE page of the INST screen, which
//! names, loads and saves them.

use std::path::{Path, PathBuf};

use domtracker_core::model::{Instrument, InstrumentKind, Project, EMPTY_U8};
use domtracker_core::patch::{load_instrument, safe_file_name, INSTRUMENT_EXT};

use crate::framebuffer::{Framebuffer, Theme};
use crate::render::{Bar, PANE_H};
use crate::state::{BrowserMode, Button, InstPage, Screen, UiAction, UiState};

/// NAME, LOAD, SAVE and BUNDLE.
pub(crate) const FILE_ROWS: usize = 4;
const NAME: usize = 0;
const LOAD: usize = 1;
const SAVE: usize = 2;
const BUNDLE: usize = 3;

/// Where instruments are saved, beside the songs.
pub(crate) const INSTRUMENTS_DIR: &str = "instruments";

/// What to call an instrument in a message.
fn label(inst: &Instrument) -> &str {
    if inst.name.trim().is_empty() { inst.kind.name() } else { inst.name.trim() }
}

impl UiState {
    /// Shift + Edit on INST: copies the instrument and its table to unused ones, and goes there.
    pub(crate) fn clone_instrument(&mut self, project: &mut Project) {
        let from = self.inst_id;
        if project.instruments[from as usize].kind == InstrumentKind::None {
            self.set_status("NOTHING HERE TO CLONE");
            return;
        }
        let Some(to) = project.next_unused_instrument() else {
            self.set_status("NO UNUSED INSTRUMENTS LEFT");
            return;
        };
        let fits = project.put_patch(to as usize, project.take_patch(from as usize));
        (self.inst_id, self.last_inst) = (to, to);
        let note = if fits { "" } else { ", BUT NOT ITS TABLE: NONE ARE FREE" };
        self.set_status(format!("CLONED I{from:02X} -> I{to:02X}{note}"));
    }

    /// Shift + Edit on the TABLE row: gives the instrument a copy of its table.
    pub(crate) fn clone_table(&mut self, project: &mut Project) {
        let from = project.instruments[self.inst_id as usize].default_table;
        let Some(to) = project.next_unused_table() else {
            self.set_status("NO UNUSED TABLES LEFT");
            return;
        };
        project.tables[to as usize] = project.tables[from as usize].clone();
        project.instruments[self.inst_id as usize].default_table = to;
        self.last_table = to;
        self.set_status(format!("CLONED TABLE {from:02X} -> {to:02X}"));
    }

    pub(crate) fn copy_instrument(&mut self, project: &Project) {
        let inst = &project.instruments[self.inst_id as usize];
        if inst.kind == InstrumentKind::None {
            self.set_status("NOTHING HERE TO COPY");
            return;
        }
        self.inst_clip = Some(Box::new(project.take_patch(self.inst_id as usize)));
        self.set_status(format!("COPIED {} - {{A}}+{{O}}:PASTE", label(inst)));
    }

    pub(crate) fn paste_instrument(&mut self, project: &mut Project) {
        let Some(patch) = self.inst_clip.as_deref().cloned() else {
            self.set_status("CLIPBOARD EMPTY - {S}+{O}:COPY");
            return;
        };
        let what = label(&patch.inst).to_string();
        let fits = project.put_patch(self.inst_id as usize, patch);
        let note = if fits { "" } else { ", BUT NOT ITS TABLE: NONE ARE FREE" };
        self.set_status(format!("PASTED {what}{note}"));
    }

    /// The file this instrument is saved to.
    fn instrument_file(&self, inst: &Instrument) -> PathBuf {
        self.instruments_dir.join(format!("{}.{INSTRUMENT_EXT}", safe_file_name(&inst.name)))
    }

    /// The folder it's bundled in, with its sample.
    fn bundle_dir(&self, inst: &Instrument) -> PathBuf {
        self.instruments_dir.join(format!("{}_bundle", safe_file_name(&inst.name)))
    }

    /// Edit on a row of the FILE page.
    pub(crate) fn file_tap(&mut self, project: &Project, at: usize) -> UiAction {
        let inst = &project.instruments[self.inst_id as usize];
        let empty = inst.kind == InstrumentKind::None;
        match at {
            LOAD => self.open_instrument_browser(),
            _ if empty => self.set_status("THIS SLOT IS EMPTY"),
            NAME => self.name_instrument(inst, UiAction::None),
            BUNDLE if inst.kind != InstrumentKind::Sampler => self.set_status("NO SAMPLE TO BUNDLE - USE SAVE"),
            // Without a name they'd all be saved over each other
            _ if inst.name.trim().is_empty() => {
                self.set_status("NAME IT TO SAVE IT");
                self.name_instrument(inst, UiAction::SaveInstrument {
                    instrument: self.inst_id,
                    path: PathBuf::new(),
                    bundle: at == BUNDLE,
                });
            }
            _ => return self.save_instrument(inst, at == BUNDLE),
        }
        UiAction::None
    }

    /// Asks first if there's a file, or a bundle, with this name.
    fn save_instrument(&mut self, inst: &Instrument, bundle: bool) -> UiAction {
        let file = self.instrument_file(inst);
        let (target, path) = if bundle {
            let dir = self.bundle_dir(inst);
            let path = dir.join(file.file_name().unwrap_or_default());
            (dir, path)
        } else {
            (file.clone(), file)
        };
        let save = UiAction::SaveInstrument { instrument: self.inst_id, path, bundle };
        if !target.exists() {
            return save;
        }
        self.ask_replace("REPLACE EXISTING INSTRUMENT?", target.to_string_lossy().into_owned(), save);
        UiAction::None
    }

    fn open_instrument_browser(&mut self) {
        let last = &self.sample_browser.dir;
        let dir = if self.sample_browser.mode == BrowserMode::Instrument && last.is_dir() {
            last.clone()
        } else {
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
            let saved = cwd.join(&self.instruments_dir);
            if saved.is_dir() { saved } else { cwd }
        };
        self.sample_browser.mode = BrowserMode::Instrument;
        self.sample_browser.target_inst = self.inst_id;
        self.sample_browser.open = true;
        self.sample_browser.scan_dir(dir);
    }

    /// Puts an instrument file in the slot the browser was opened for, and plays it.
    pub(crate) fn load_instrument_file(&mut self, project: &mut Project, path: &Path) -> UiAction {
        let instrument = self.sample_browser.target_inst;
        let (patch, problem) = match load_instrument(path) {
            Ok(loaded) => loaded,
            Err(e) => {
                self.set_status(format!("NOT LOADED: {e}"));
                return UiAction::None;
            }
        };
        let what = label(&patch.inst).to_string();
        let fits = project.put_patch(instrument as usize, patch);
        self.set_status(match problem {
            Some(problem) => format!("LOADED, BUT {problem}"),
            None if !fits => "LOADED WITHOUT ITS TABLE: NO UNUSED ONES LEFT".to_string(),
            None => format!("LOADED {what} -> I{instrument:02X}"),
        });
        UiAction::Audition { track: self.song_track, instrument, note: self.last_note, jump: None }
    }

    /// Opens the name editor. `then` is done once the new name is accepted.
    fn name_instrument(&mut self, inst: &Instrument, then: UiAction) {
        self.name_editor.start(inst.name.trim());
        self.naming_inst = Some(then);
    }

    pub(crate) fn naming_press(&mut self, btn: Button, project: &mut Project) -> UiAction {
        if btn == Button::Play {
            return UiAction::TogglePlaySong { start_row: self.song_row };
        }
        let Some(accepted) = self.name_editor_press(btn) else { return UiAction::None };
        let then = self.naming_inst.take();
        if !accepted {
            self.set_status("RENAME CANCELLED");
            return UiAction::None;
        }
        let inst = &mut project.instruments[self.inst_id as usize];
        inst.name = self.name_editor.as_string();
        self.set_status(format!("NAMED {}", inst.name));
        match then {
            Some(UiAction::SaveInstrument { bundle, .. }) => self.save_instrument(inst, bundle),
            _ => UiAction::None,
        }
    }

    pub(crate) fn file_help(at: usize) -> &'static str {
        match at {
            NAME => "{E}:RENAME  ←→:INST  {O}+↑:BACK",
            LOAD => "{E}:CHOOSE A FILE  ←→:INST  {O}+↑:BACK",
            BUNDLE => "{E}:SAVE WITH ITS WAV  ←→:INST  {O}+↑:BACK",
            _ => "{E}:SAVE  ←→:INST  {A}:AUDITION  {O}+↑:BACK",
        }
    }

    pub(crate) fn render_files(&self, fb: &mut Framebuffer, project: &Project, at: usize, t: &Theme) {
        let inst = &project.instruments[self.inst_id as usize];
        let empty = inst.kind == InstrumentKind::None;
        let named = !inst.name.trim().is_empty();
        self.draw_inst_title(fb, inst, t);
        fb.draw_str_px(190 - 4 * 6, 38, "FILE", t.cyan, None);
        let open = self.hint("[{E}]");
        let name = if named { inst.name.trim().chars().take(15).collect() } else { "--".to_string() };
        let save = match (empty, named) {
            (true, _) => "--".to_string(),
            (_, false) => format!("NAME IT FIRST {open}"),
            _ => format!("AS A FILE {open}"),
        };
        let bundle = match (inst.kind, named) {
            (InstrumentKind::Sampler, true) => format!("WITH ITS WAV {open}"),
            (InstrumentKind::Sampler, false) => save.clone(),
            _ => "--".to_string(),
        };
        let load = format!("FROM A FILE {open}");
        for (row, label, val) in [(NAME, "NAME", name), (LOAD, "LOAD", load), (SAVE, "SAVE", save), (BUNDLE, "BUNDLE", bundle)] {
            self.draw_param_row(fb, 38 + row * 10, label, &val, t.fg, Bar::None, at == row, t);
        }

        // Up to 30 characters a line
        let mut tip: Vec<String> = Vec::new();
        match at {
            NAME => tip.push("FILES ARE NAMED AFTER THIS.".into()),
            LOAD if empty => tip.push(format!("LOADS INTO EMPTY SLOT {:02X}.", self.inst_id)),
            LOAD => {
                tip.push(format!("REPLACES INSTRUMENT {:02X}.", self.inst_id));
                tip.push("{A}+{E} UNDOES IT.".into());
            }
            _ if empty => tip.push("NOTHING HERE TO SAVE.".into()),
            BUNDLE if inst.kind != InstrumentKind::Sampler => {
                tip.push("ONLY SAMPLERS HAVE A WAV.".into());
                tip.push("SAVE KEEPS ALL OF THIS ONE.".into());
            }
            BUNDLE => {
                if named {
                    tip.push(format!("{}/", self.instruments_dir.to_string_lossy()));
                    tip.push(format!("  {}_bundle/", safe_file_name(&inst.name)));
                    tip.push(String::new());
                }
                tip.push("A FOLDER WITH A COPY OF THE".into());
                tip.push("WAV, TO TAKE ANYWHERE.".into());
            }
            _ => {
                if named {
                    tip.push(format!("{}/", self.instruments_dir.to_string_lossy()));
                    tip.push(format!("  {}.{INSTRUMENT_EXT}", safe_file_name(&inst.name)));
                    tip.push(String::new());
                }
                if inst.default_table != EMPTY_U8 {
                    tip.push(format!("TABLE {:02X} GOES WITH IT.", inst.default_table));
                }
                if inst.kind == InstrumentKind::Sampler && inst.sample_path.is_some() {
                    tip.push("THE WAV STAYS WHERE IT IS.".into());
                    tip.push("BUNDLE COPIES IT TOO.".into());
                }
            }
        }
        for (i, line) in tip.iter().enumerate() {
            let line: String = self.hint(line).chars().take(30).collect();
            fb.draw_str_px(8, 88 + i * 9, &line, t.dim, None);
        }

        self.draw_split_pane(fb, 198, 25, 116, PANE_H, t);
        fb.draw_str_px(205, 31, "USE IT AGAIN", t.cyan, None);
        fb.fill_rect(205, 41, 102, 1, t.border);
        let uses = [
            ("{S}+{E}:CLONE", "TO AN UNUSED SLOT"),
            ("{S}+{O}:COPY", "THEN IN ANY SLOT"),
            ("{A}+{O}:PASTE", "ALSO IN NEW SONGS"),
        ];
        // Only pasting works in an empty slot
        for (i, (keys, what)) in uses.iter().skip(if empty { 2 } else { 0 }).enumerate() {
            fb.draw_str_px(205, 47 + i * 24, &self.hint(keys), t.fg, None);
            fb.draw_str_px(205, 56 + i * 24, what, t.dim, None);
        }
        fb.draw_str_px(205, 197, &self.hint("{A}:AUDITION"), t.dim, None);
        fb.draw_str_px(205, 207, &self.hint(if empty { "{O}+↑:MAIN" } else { "{O}+↑:MOD" }), t.dim, None);
        if self.naming_inst.is_some() {
            self.render_name_edit(fb, "NAME INSTRUMENT", t);
        }
    }

    /// The page below this one, or above it with `dy` at -1, whatever its rows.
    pub(crate) fn next_inst_page(kind: InstrumentKind, page: InstPage, dy: i32) -> Option<InstPage> {
        let pages = Self::inst_pages(kind);
        let i = pages.iter().position(|p| std::mem::discriminant(p) == std::mem::discriminant(&page))?;
        pages.get(i.checked_add_signed(dy as isize)?).copied()
    }

    /// Its pages from top to bottom, each at its first row.
    pub(crate) fn inst_pages(kind: InstrumentKind) -> &'static [InstPage] {
        use InstPage::*;
        match kind {
            InstrumentKind::None => &[Main, File(0)],
            InstrumentKind::Sampler => &[Loop(0), Main, Mod(0), File(0)],
            InstrumentKind::Analog => &[Osc(0), Main, Mod(0), File(0)],
            _ => &[Main, Mod(0), File(0)],
        }
    }

    pub(crate) fn on_table_row(&self, project: &Project) -> bool {
        let inst = &project.instruments[self.inst_id as usize];
        self.screen == Screen::Instrument
            && self.page(inst) == InstPage::Main
            && self.inst_row == Self::inst_table_row(inst.kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domtracker_core::io::{create_demo_project, write_wav_stereo_i16};
    use domtracker_core::patch::save_instrument;

    fn tap(ui: &mut UiState, p: &mut Project, btns: &[Button]) -> UiAction {
        let mut last = UiAction::None;
        for &b in btns {
            last = ui.set_button(b, true, p);
        }
        for &b in btns {
            ui.set_button(b, false, p);
        }
        last
    }

    const CLONE: [Button; 2] = [Button::Shift, Button::Edit];
    const COPY: [Button; 2] = [Button::Shift, Button::Opt];
    const PASTE: [Button; 2] = [Button::Alt, Button::Opt];
    const UNDO: [Button; 2] = [Button::Alt, Button::Edit];

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("domtracker_files_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_clone_goes_in_an_unused_slot_and_is_independent() {
        let mut p = create_demo_project(44100);
        p.phrases[9].rows[0].instrument = 4; // empty, but played
        (p.instruments[3].default_table, p.tables[2].rows[0].transpose) = (2, 7);
        let was = p.clone();
        let mut ui = UiState { screen: Screen::Instrument, inst_id: 3, inst_row: 9, ..Default::default() };
        tap(&mut ui, &mut p, &CLONE);
        assert_eq!((ui.inst_id, ui.last_inst, ui.inst_row), (5, 5, 9));
        // It gets a copy of the table, so changing one leaves the other alone
        assert_eq!((p.instruments[3].default_table, p.instruments[5].default_table), (2, 0));
        assert_eq!(p.tables[0], p.tables[2]);
        assert_eq!(p.instruments[5], Instrument { default_table: 0, ..p.instruments[3].clone() });
        assert_eq!((p.samples.len(), &p.instruments[4]), (1, &was.instruments[4]));
        tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
        assert!(p.instruments[5] != p.instruments[3]);
        assert_eq!(p.instruments[3], was.instruments[3]);

        // On the TABLE row, only that is cloned
        ui.inst_row = UiState::inst_table_row(InstrumentKind::Sampler);
        tap(&mut ui, &mut p, &CLONE);
        assert_eq!((ui.inst_id, p.instruments[5].default_table), (5, 1));
        assert_eq!((p.instruments[3].default_table, &p.tables[1]), (2, &p.tables[2]));
        for _ in 0..3 {
            tap(&mut ui, &mut p, &UNDO);
        }
        assert!(p.same_content(&was));

        // From any page, but not from an empty slot
        (ui.inst_id, ui.inst_page) = (0, InstPage::Mod(3));
        tap(&mut ui, &mut p, &CLONE);
        assert_eq!((ui.inst_id, &p.instruments[5]), (5, &p.instruments[0]));
        (ui.inst_id, ui.inst_page) = (9, InstPage::File(0));
        tap(&mut ui, &mut p, &CLONE);
        assert_eq!(ui.inst_id, 9);
    }

    #[test]
    fn instruments_paste_onto_any_slot_and_into_other_songs() {
        let mut p = create_demo_project(44100);
        (p.instruments[3].default_table, p.tables[2].rows[0].transpose) = (2, 7);
        let was = p.clone();
        let mut ui = UiState { screen: Screen::Instrument, inst_id: 3, ..Default::default() };
        tap(&mut ui, &mut p, &PASTE);
        assert!(p.same_content(&was), "nothing copied yet");
        tap(&mut ui, &mut p, &COPY);
        ui.inst_id = 1;
        tap(&mut ui, &mut p, &PASTE);
        assert_eq!(p.instruments[1], Instrument { default_table: 0, ..p.instruments[3].clone() });
        assert_eq!((&p.tables[0], p.samples.len()), (&p.tables[2], 1));
        // Pasting it again doesn't use up another table
        tap(&mut ui, &mut p, &PASTE);
        assert_eq!((p.instruments[1].default_table, p.tables[1].is_empty()), (0, true));
        tap(&mut ui, &mut p, &UNDO);
        assert!(p.same_content(&was));

        // Another song gets its sample and table as well
        let mut other = Project::default();
        other.tables[2].rows[0].transpose = -1;
        tap(&mut ui, &mut other, &PASTE);
        let inst = &other.instruments[1];
        assert_eq!((inst.sample_slot, inst.default_table, other.samples.len()), (Some(0), 0, 1));
        assert_eq!((&other.tables[0], other.tables[2].rows[0].transpose), (&p.tables[2], -1));
    }

    #[test]
    fn the_file_page_is_below_the_others() {
        let mut p = create_demo_project(44100);
        let mut ui = UiState { screen: Screen::Instrument, inst_id: 3, ..Default::default() };
        for (btn, page) in [(Button::Down, InstPage::Mod(0)), (Button::Down, InstPage::File(0)), (Button::Down, InstPage::File(0)), (Button::Up, InstPage::Mod(0))] {
            tap(&mut ui, &mut p, &[Button::Opt, btn]);
            assert_eq!(ui.inst_page, page);
        }
        // An empty slot has nothing to modulate
        (ui.inst_id, ui.inst_page) = (9, InstPage::Main);
        tap(&mut ui, &mut p, &[Button::Opt, Button::Down]);
        assert_eq!(ui.inst_page, InstPage::File(0));
        tap(&mut ui, &mut p, &[Button::Up]);
        assert_eq!((ui.inst_page, ui.inst_row), (InstPage::Main, UiState::inst_table_row(InstrumentKind::None)));
        tap(&mut ui, &mut p, &[Button::Down]);
        assert_eq!(ui.inst_page, InstPage::File(0));
        tap(&mut ui, &mut p, &[Button::Left]);
        assert_eq!((ui.inst_page, ui.inst_id), (InstPage::File(0), 8));

        // Going down through a synth's modulators gets there, and back
        (ui.inst_id, ui.inst_page) = (0, InstPage::Mod(crate::mods::MOD_ROWS - 1));
        tap(&mut ui, &mut p, &[Button::Down]);
        assert_eq!(ui.inst_page, InstPage::File(0));
        tap(&mut ui, &mut p, &[Button::Up]);
        assert_eq!(ui.inst_page, InstPage::Mod(crate::mods::MOD_ROWS - 1));

        // Nothing here changes settings or clears the table
        let was = p.clone();
        for row in 0..FILE_ROWS {
            ui.inst_page = InstPage::File(row);
            ui.inst_row = UiState::inst_table_row(p.instruments[0].kind);
            p.instruments[0].default_table = 1;
            let before = p.clone();
            for b in [Button::Left, Button::Up] {
                ui.held.edit = true;
                ui.set_button(b, true, &mut p);
                ui.set_button(b, false, &mut p);
                ui.held.edit = false;
            }
            tap(&mut ui, &mut p, &[Button::Opt, Button::Edit]);
            assert!(p.same_content(&before), "row {row}");
        }
        p.instruments[0].default_table = was.instruments[0].default_table;
        assert!(p.same_content(&was));
    }

    #[test]
    fn saving_asks_for_a_name_and_before_replacing_a_file() {
        let dir = folder("save");
        let mut p = create_demo_project(44100);
        p.instruments[1].name.clear();
        let mut ui = UiState {
            screen: Screen::Instrument,
            inst_id: 1,
            inst_page: InstPage::File(SAVE),
            instruments_dir: dir.clone(),
            ..Default::default()
        };
        // Without a name, it asks for one and then saves
        assert!(matches!(tap(&mut ui, &mut p, &[Button::Edit]), UiAction::None));
        assert!(ui.naming_inst.is_some());
        tap(&mut ui, &mut p, &[Button::Up]);
        tap(&mut ui, &mut p, &[Button::Right]);
        let action = tap(&mut ui, &mut p, &[Button::Edit]);
        assert_eq!((p.instruments[1].name.as_str(), ui.naming_inst.is_none()), ("BA", true));
        let UiAction::SaveInstrument { instrument: 1, path, bundle: false } = action else { panic!("{action:?}") };
        assert_eq!(path, dir.join("BA.dti"));
        save_instrument(&p, 1, &path).unwrap();

        // Cancelling a name changes nothing, and Shift + Opt deletes a letter
        ui.inst_page = InstPage::File(NAME);
        tap(&mut ui, &mut p, &[Button::Edit]);
        tap(&mut ui, &mut p, &COPY);
        assert_eq!((ui.name_editor.as_string().as_str(), ui.naming_inst.is_some()), ("B", true));
        tap(&mut ui, &mut p, &[Button::Opt]);
        assert_eq!((p.instruments[1].name.as_str(), ui.naming_inst.is_some()), ("BA", false));

        // There's a file with that name now, so Edit has to be held
        ui.inst_page = InstPage::File(SAVE);
        assert!(matches!(tap(&mut ui, &mut p, &[Button::Edit]), UiAction::None));
        assert!(ui.confirm.is_some());
        tap(&mut ui, &mut p, &[Button::Edit]);
        assert!(matches!(ui.tick_frame(5000), UiAction::None), "a tap is not enough");
        ui.set_button(Button::Edit, true, &mut p);
        assert!(matches!(ui.tick_frame(800), UiAction::SaveInstrument { instrument: 1, path, bundle: false } if path == dir.join("BA.dti")));
        ui.set_button(Button::Edit, false, &mut p);

        // A bundle is only for samplers, and asks before replacing another
        ui.inst_page = InstPage::File(BUNDLE);
        assert!(matches!(tap(&mut ui, &mut p, &[Button::Edit]), UiAction::None));
        assert!(ui.confirm.is_none());
        ui.inst_id = 3;
        let bundle = dir.join("SM-BRK_bundle");
        let action = tap(&mut ui, &mut p, &[Button::Edit]);
        assert!(matches!(action, UiAction::SaveInstrument { instrument: 3, path, bundle: true } if path == bundle.join("SM-BRK.dti")));
        std::fs::create_dir(&bundle).unwrap();
        assert!(matches!(tap(&mut ui, &mut p, &[Button::Edit]), UiAction::None));
        assert!(ui.confirm.take().is_some());

        // An empty slot has nothing to save
        ui.inst_id = 9;
        assert!(matches!(tap(&mut ui, &mut p, &[Button::Edit]), UiAction::None));
        assert!(ui.confirm.is_none() && ui.naming_inst.is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_loads_from_the_browser_as_one_undo() {
        let dir = folder("load");
        let mut p = create_demo_project(44100);
        (p.instruments[3].default_table, p.tables[2].rows[0].transpose) = (2, 7);
        let wav = dir.join("amen.wav");
        write_wav_stereo_i16(&wav, 44100, &[0.25; 256]).unwrap();
        p.instruments[3].sample_path = Some(wav.to_string_lossy().into_owned());
        save_instrument(&p, 3, &dir.join("a.dti")).unwrap();
        std::fs::write(dir.join("b.DTI"), "DOMTRACKER 1\n").unwrap();

        let was = p.clone();
        let mut ui = UiState {
            screen: Screen::Instrument,
            inst_id: 1,
            inst_page: InstPage::File(LOAD),
            instruments_dir: dir.clone(),
            ..Default::default()
        };
        tap(&mut ui, &mut p, &[Button::Edit]);
        let names: Vec<&str> = ui.sample_browser.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["..", "a.dti", "b.DTI"]);
        tap(&mut ui, &mut p, &[Button::Down]);
        let action = tap(&mut ui, &mut p, &[Button::Edit]);
        assert!(matches!(action, UiAction::Audition { instrument: 1, .. }));
        assert!(ui.is_edit_preview(Button::Edit, &action), "it doesn't talk over the song");
        let inst = &p.instruments[1];
        assert_eq!((inst.name.as_str(), inst.sample_slot, inst.default_table), ("SM-BRK", Some(1), 0));
        assert_eq!((p.samples.len(), &p.tables[0]), (2, &was.tables[2]));
        assert!(ui.dirty);
        tap(&mut ui, &mut p, &UNDO);
        assert!(p.same_content(&was));

        // Not an instrument: says so, and changes nothing
        tap(&mut ui, &mut p, &[Button::Edit]);
        tap(&mut ui, &mut p, &[Button::Down]);
        tap(&mut ui, &mut p, &[Button::Down]);
        assert!(matches!(tap(&mut ui, &mut p, &[Button::Edit]), UiAction::None));
        assert_eq!(ui.status_msg, "NOT LOADED: NOT AN INSTRUMENT FILE");
        assert!(p.same_content(&was));

        // A missing WAV is named, and the rest comes
        std::fs::remove_file(&wav).unwrap();
        tap(&mut ui, &mut p, &[Button::Edit]);
        tap(&mut ui, &mut p, &[Button::Down]);
        tap(&mut ui, &mut p, &[Button::Edit]);
        assert_eq!(ui.status_msg, "LOADED, BUT amen.wav IS MISSING");
        assert_eq!((p.instruments[1].sample_slot, p.instruments[1].slices), (None, 16));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
