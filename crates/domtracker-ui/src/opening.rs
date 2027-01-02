//! What opening a song tells you: that samples are missing, and help to find them, or that it comes from
//! a newer version of DomTracker.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use domtracker_core::io::LoadReport;
use domtracker_core::model::Project;
use domtracker_core::relink::{missing_samples, relink, MissingSample, SampleSearch, WhyMissing};

use crate::edit::ConfirmKind;
use crate::render::wrap;
use crate::state::{BrowserMode, UiAction, UiState};

/// How many lines fit in a notice, and in the longer list of missing samples.
const NOTICE_LINES: usize = 6;
pub(crate) const MISSING_LINES: usize = 7;
/// How many characters fit on one.
const WIDTH: usize = 36;

/// Cuts the middle out of a long name, as the end often tells it from others.
pub(crate) fn shorten(name: &str, width: usize) -> String {
    let len = name.chars().count();
    if len <= width {
        return name.to_string();
    }
    let end = width / 2;
    let start: String = name.chars().take(width - end - 2).collect();
    start + ".." + &name.chars().skip(len - end).collect::<String>()
}

/// Lists missing samples below `lines`, up to `room` lines in all.
fn list_missing(mut lines: Vec<String>, missing: &[MissingSample], room: usize) -> Vec<String> {
    let room = room - lines.len();
    let shown = if missing.len() > room { room - 1 } else { missing.len() };
    for m in &missing[..shown] {
        let why = if m.why == WhyMissing::Unreadable { " (UNREADABLE)" } else { "" };
        let name = shorten(m.file_name(), WIDTH - 4 - why.len());
        lines.push(format!("I{:02X} {name}{why}", m.instrument));
    }
    if shown < missing.len() {
        lines.push(format!("AND {} MORE", missing.len() - shown));
    }
    lines
}

impl UiState {
    /// Call once a song has been opened, after `reset_history`.
    pub fn song_opened(&mut self, report: &LoadReport) {
        self.newer_song = report.newer_version;
        if report.newer_version.is_some() {
            self.notify("SONG FROM A NEWER VERSION", vec![
                "PARTS OF IT MAY BE MISSING OR SOUND".into(),
                "DIFFERENT HERE. UPDATE DOMTRACKER".into(),
                "TO HEAR AND SAVE ALL OF IT.".into(),
            ]);
        }
        let n = report.relinked;
        if n > 0 {
            self.mark_dirty(); // the new places still need saving
        }
        if !report.missing.is_empty() {
            let intro = match n {
                0 => "NO SOUND UNTIL THESE ARE FOUND:".to_string(),
                _ => format!("FOUND {n} BESIDE THE SONG, BUT NOT:"),
            };
            self.show_missing(vec![intro], &report.missing, None);
        } else if n > 0 {
            self.notify_found(format!("FOUND BESIDE THE SONG: {n}"));
        }
    }

    /// For a song that DomTracker was started with. The demo takes its place.
    pub fn notify_cant_open(&mut self, file: &str, why: &str) {
        let mut lines = vec![shorten(file, WIDTH)];
        lines.extend(wrap(why, WIDTH).into_iter().take(3));
        lines.push("THIS IS THE DEMO SONG INSTEAD.".into());
        self.notify("COULD NOT OPEN THE SONG", lines);
    }

    fn notify_found(&mut self, line: String) {
        self.notify("MOVED SAMPLES FOUND", vec![line, "SAVE TO REMEMBER WHERE THEY ARE.".into()]);
    }

    /// With `inst`, its WAV can also be picked by hand.
    fn show_missing(&mut self, intro: Vec<String>, missing: &[MissingSample], inst: Option<u8>) {
        let lines = list_missing(intro, missing, MISSING_LINES);
        self.show("SAMPLES ARE MISSING", ConfirmKind::Missing { lines, inst });
    }

    /// From the SAMPLE row of an instrument whose WAV is missing.
    pub(crate) fn find_sample(&mut self, project: &Project) {
        let mut missing = missing_samples(project);
        missing.sort_by_key(|m| m.instrument != self.inst_id);
        self.show_missing(vec!["NO SOUND UNTIL THESE ARE FOUND:".into()], &missing, Some(self.inst_id));
    }

    /// Call after bundling a song. Returns whether there was anything to say.
    pub fn notify_bundle(&mut self, project: &Project) -> bool {
        let missing = missing_samples(project);
        if !missing.is_empty() {
            let lines = list_missing(vec!["THESE SAMPLES ARE NOT IN IT:".into()], &missing, NOTICE_LINES);
            self.notify("BUNDLE IS INCOMPLETE", lines);
        }
        !missing.is_empty()
    }

    /// For choosing where to look for missing samples. Starts where the last search was, or with the songs.
    pub fn open_folder_browser(&mut self) {
        let browser = &mut self.sample_browser;
        let again = browser.mode == BrowserMode::Folder && browser.dir.is_dir();
        let dir = if again {
            browser.dir.clone()
        } else {
            std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"))
        };
        browser.mode = BrowserMode::Folder;
        browser.open = true;
        browser.scan_dir(dir);
    }

    pub(crate) fn start_search(&mut self, project: &Project, folder: &Path) {
        self.search = Some(Rc::new(SampleSearch::start(missing_samples(project), folder.to_path_buf())));
        self.show("LOOKING FOR SAMPLES", ConfirmKind::Searching);
    }

    /// Call every frame. Returns true if the song got some of its samples back.
    pub fn poll_search(&mut self, project: &mut Project) -> bool {
        let Some(result) = self.search.as_ref().and_then(|s| s.poll()) else { return false };
        let before = project.clone();
        let n = relink(project, result.found);
        self.record_change(before, project);
        self.end_gesture();

        self.close_search();
        let missing = missing_samples(project);
        if missing.is_empty() {
            self.notify_found(format!("FOUND ALL THAT WERE MISSING: {n}"));
            return n > 0;
        }
        let mut intro = vec![];
        if result.cut_short {
            intro.push("TOO MUCH TO LOOK THROUGH IT ALL.".to_string());
        }
        intro.push(match n {
            0 => "NOT FOUND THERE. STILL MISSING:".to_string(),
            _ => format!("FOUND {n}. STILL MISSING:"),
        });
        self.show_missing(intro, &missing, None);
        n > 0
    }

    /// Whether saving has to be approved first, as it can lose parts of the song.
    pub fn must_ask_to_save(&self) -> bool {
        self.newer_song.is_some() && !self.newer_save_ok
    }

    /// Asks before saving a song from a newer version. `next` is what saves it, and `copy` a name that no
    /// other song has, to leave the original alone.
    pub fn ask_newer_save(&mut self, copy: String, next: UiAction) {
        self.ask("SAVE IN THIS OLDER VERSION?", ConfirmKind::NewerSave { copy, next: Box::new(next) });
    }

    /// Gives the song a name that undoing earlier edits won't take away.
    pub fn rename_song(&mut self, project: &mut Project, name: String) {
        self.history.rename(&name);
        project.name = name;
        self.mark_dirty();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framebuffer::Framebuffer;
    use crate::state::{Button, Screen};
    use domtracker_core::io::{create_demo_project, write_wav_stereo_i16};
    use domtracker_core::model::InstrumentKind;
    use domtracker_core::sequencer::{PlayMode, TrackPlayhead};

    fn tap(ui: &mut UiState, p: &mut Project, btn: Button) -> UiAction {
        let action = ui.set_button(btn, true, p);
        ui.set_button(btn, false, p);
        action
    }

    /// The demo, with instruments 3 and up having lost these samples.
    fn lost(names: &[&str]) -> (Project, UiState) {
        let mut p = create_demo_project(44100);
        for (inst, name) in p.instruments[3..].iter_mut().zip(names) {
            inst.set_kind(InstrumentKind::Sampler);
            (inst.sample_slot, inst.sample_name) = (None, String::new());
            inst.sample_path = Some(format!("/old/{name}"));
        }
        (p, UiState { screen: Screen::Instrument, inst_id: 3, inst_row: 1, ..Default::default() })
    }

    fn kind(ui: &UiState) -> Option<&ConfirmKind> {
        ui.confirm.as_ref().map(|c| &c.kind)
    }

    fn lines(ui: &UiState) -> &[String] {
        match kind(ui) {
            Some(ConfirmKind::Missing { lines, .. } | ConfirmKind::Notice(lines)) => lines,
            other => panic!("nothing to read: {other:?}"),
        }
    }

    fn finish_search(ui: &mut UiState, p: &mut Project) -> bool {
        for _ in 0..5000 {
            if ui.poll_search(p) {
                return true;
            }
            if ui.search.is_none() {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("the search never ended");
    }

    #[test]
    fn a_missing_sample_can_be_found_from_its_row_with_buttons_only() {
        let dir = std::env::temp_dir().join(format!("domtracker_find_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("kits")).unwrap();
        write_wav_stereo_i16(&dir.join("kits/KICK.WAV"), 44100, &[0.5; 64]).unwrap();
        let (mut p, mut ui) = lost(&["kick.wav", "gone.wav"]);
        p.instruments[3].slice_starts = vec![0x100, 0x200];
        let before = p.clone();

        tap(&mut ui, &mut p, Button::Edit);
        assert_eq!(lines(&ui)[1..], ["I03 kick.wav", "I04 gone.wav"]);
        assert!(!ui.sample_browser.open);
        tap(&mut ui, &mut p, Button::Edit);
        assert!(ui.confirm.is_none() && ui.sample_browser.mode == BrowserMode::Folder);

        // Go into the folder with the samples, and choose it
        ui.sample_browser.scan_dir(dir.clone());
        let names: Vec<&str> = ui.sample_browser.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["SEARCH THIS FOLDER", "..", "kits"]);
        tap(&mut ui, &mut p, Button::Down);
        tap(&mut ui, &mut p, Button::Down);
        tap(&mut ui, &mut p, Button::Edit);
        assert!(ui.sample_browser.dir.ends_with("kits") && ui.sample_browser.open);
        tap(&mut ui, &mut p, Button::Edit);
        assert!(matches!(kind(&ui), Some(ConfirmKind::Searching)) && !ui.sample_browser.open);
        assert!(finish_search(&mut ui, &mut p));

        assert_eq!(lines(&ui), ["FOUND 1. STILL MISSING:", "I04 gone.wav"]);
        assert!(ui.dirty, "the new place has to be saved");
        let inst = &p.instruments[3];
        assert!(inst.sample_slot.is_some() && inst.sample_path.as_ref().unwrap().ends_with("KICK.WAV"));
        assert_eq!(inst.slice_starts, [0x100, 0x200]);

        // Skipping the other changes nothing, and it can be looked for again
        tap(&mut ui, &mut p, Button::Opt);
        assert!(ui.confirm.is_none());
        assert_eq!(p.instruments[4], before.instruments[4]);
        ui.inst_id = 4;
        tap(&mut ui, &mut p, Button::Edit);
        assert_eq!(lines(&ui)[1..], ["I04 gone.wav"]);
        // Or picked by hand
        tap(&mut ui, &mut p, Button::Alt);
        assert!(ui.sample_browser.open && ui.sample_browser.mode == BrowserMode::Wav);
        assert_eq!(ui.sample_browser.target_inst, 4);
        tap(&mut ui, &mut p, Button::Opt);

        // Finding it is one step to undo
        ui.undo(&mut p, false);
        assert!(p.same_content(&before));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_search_can_be_stopped_and_ends_with_its_song() {
        let (mut p, mut ui) = lost(&["a.wav"]);
        let folder = std::env::temp_dir();
        ui.start_search(&p, &folder);
        tap(&mut ui, &mut p, Button::Opt);
        assert!(ui.confirm.is_none() && ui.search.is_none());
        ui.start_search(&p, &folder);
        ui.reset_history();
        assert!(ui.confirm.is_none() && ui.search.is_none());
        assert!(!ui.poll_search(&mut p));
    }

    #[test]
    fn dialogs_wait_for_each_other() {
        let (mut p, mut ui) = lost(&["a.wav"]);
        ui.offer_recovery();
        ui.song_opened(&LoadReport { missing: missing_samples(&p), newer_version: Some(9), relinked: 0, ..Default::default() });
        ui.notify("MODULE IMPORTED", vec!["REPORT".into()]);

        assert!(ui.recovery_pending());
        assert!(matches!(tap(&mut ui, &mut p, Button::Opt), UiAction::DismissAutosave));
        assert!(lines(&ui)[0].contains("MISSING OR SOUND"));
        // One press answers one dialog, however long it's held
        ui.set_button(Button::Edit, true, &mut p);
        assert_eq!(lines(&ui)[1], "I03 a.wav");
        ui.tick_frame(5000);
        assert_eq!(lines(&ui)[1], "I03 a.wav");
        ui.set_button(Button::Edit, false, &mut p);

        // A question goes first, and what it covered comes back
        ui.ask_newer_save("A_2".into(), UiAction::SaveThen(Box::new(UiAction::None)));
        assert!(matches!(kind(&ui), Some(ConfirmKind::NewerSave { .. })));
        tap(&mut ui, &mut p, Button::Opt);
        assert_eq!(lines(&ui)[1], "I03 a.wav");
        tap(&mut ui, &mut p, Button::Opt);
        assert_eq!(lines(&ui), ["REPORT"]);
        tap(&mut ui, &mut p, Button::Edit);
        assert!(ui.confirm.is_none() && ui.waiting.is_empty());
    }

    #[test]
    fn saving_over_a_newer_song_needs_a_hold_or_makes_a_copy() {
        let (mut p, mut ui) = lost(&[]);
        let save = || UiAction::SaveThen(Box::new(UiAction::Quit));
        ui.ask_newer_save("SONG_2".into(), save());
        tap(&mut ui, &mut p, Button::Edit);
        assert!(matches!(ui.tick_frame(5000), UiAction::None), "a tap is not enough");
        ui.set_button(Button::Edit, true, &mut p);
        assert!(matches!(ui.tick_frame(800), UiAction::SaveNewerThen(next) if matches!(*next, UiAction::SaveThen(_))));
        ui.set_button(Button::Edit, false, &mut p);

        ui.ask_newer_save("SONG_2".into(), save());
        let action = tap(&mut ui, &mut p, Button::Alt);
        assert!(matches!(action, UiAction::SaveCopyThen { name, .. } if name == "SONG_2"));
        assert!(ui.confirm.is_none());
    }

    #[test]
    fn long_lists_and_names_fit_their_dialogs() {
        let long = "A_VERY_LONG_NAME_FOR_A_SAMPLE_THAT_GOES_ON_AND_ON_01.wav";
        let (p, mut ui) = lost(&[long; 20]);
        let mut missing = missing_samples(&p);
        missing[0].why = WhyMissing::Unreadable;
        let fits = |ui: &UiState, room: usize| {
            assert!(lines(ui).len() <= room);
            for line in lines(ui) {
                assert!(line.chars().count() <= WIDTH, "too long: {line}");
            }
            let heads = [TrackPlayhead::default(); 8];
            ui.render(&mut Framebuffer::new(), &p, PlayMode::Stopped, &heads, &[0.0; 8], &[0.0; domtracker_dsp::engine::SCOPE_LEN]);
        };
        for relinked in [0, 128] {
            ui.confirm = None;
            ui.song_opened(&LoadReport { missing: missing.clone(), newer_version: None, relinked, home: None });
            fits(&ui, MISSING_LINES);
            assert!(lines(&ui)[1].starts_with("I03 A_VERY") && lines(&ui)[1].ends_with("01.wav (UNREADABLE)"));
            assert_eq!(lines(&ui).last().unwrap(), "AND 15 MORE");
        }
        ui.confirm = None;
        assert!(ui.notify_bundle(&p));
        fits(&ui, NOTICE_LINES);
        assert_eq!(lines(&ui).last().unwrap(), "AND 16 MORE");
        for report in [
            LoadReport { newer_version: Some(2), ..Default::default() },
            LoadReport { relinked: 128, ..Default::default() },
        ] {
            ui.confirm = None;
            ui.song_opened(&report);
            fits(&ui, NOTICE_LINES);
        }
        ui.confirm = None;
        ui.notify_cant_open(long, "The process cannot access the file because it is being used by another process. (os error 32)");
        fits(&ui, NOTICE_LINES);
    }
}
