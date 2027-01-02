//! What outlives a single frame or session: autosave, saved settings and background exports.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::Instant;
use std::{env, fs, io};

use domtracker_core::io::save_autosave;
use domtracker_core::model::Project;
use domtracker_dsp::export::{export_stems, export_stereo_mix, MAX_SONG_MINS};
use domtracker_ui::saving::{show_dir, show_path};
use domtracker_ui::state::{RenderMode, UiState};

/// Kept in the working directory beside the songs. The dot hides it from the song browser.
pub const AUTOSAVE_FILE: &str = ".domtracker-autosave.dtr";
pub const AUTOSAVE_BACKUP: &str = "autosave-backup.dtr";

/// Finder starts apps in `/`, where nothing can be saved, so work in `~/Music/DomTracker` instead.
/// Started from a terminal, the current folder is kept, as on other systems.
#[cfg(target_os = "macos")]
pub fn enter_songs_folder() {
    if env::current_dir().is_ok_and(|d| d != Path::new("/")) {
        return;
    }
    let Some(home) = env::var_os("HOME") else { return };
    let dir = PathBuf::from(home).join("Music").join("DomTracker");
    if let Err(e) = fs::create_dir_all(&dir).and_then(|_| env::set_current_dir(&dir)) {
        eprintln!("[songs] {}: {e}", dir.display());
    }
}

pub struct Autosave {
    last: Instant,
    saved_rev: u64,
}

impl Autosave {
    pub fn new() -> Self {
        Self { last: Instant::now(), saved_rev: 0 }
    }

    pub fn exists() -> bool {
        Path::new(AUTOSAVE_FILE).is_file()
    }

    pub fn remove() {
        let _ = fs::remove_file(AUTOSAVE_FILE);
    }

    /// Moves a declined autosave out of the way without deleting it.
    pub fn set_aside() -> io::Result<&'static str> {
        fs::rename(AUTOSAVE_FILE, AUTOSAVE_BACKUP)?;
        Ok(AUTOSAVE_BACKUP)
    }

    pub fn tick(&mut self, ui: &mut UiState, project: &Project) {
        let every = ui.settings.autosave_secs as u64;
        if every > 0 && ui.dirty && ui.edit_rev != self.saved_rev && self.last.elapsed().as_secs() >= every {
            self.write(ui, project);
        }
    }

    pub fn write(&mut self, ui: &mut UiState, project: &Project) {
        if ui.recovery_pending() {
            return; // the last one hasn't been answered for yet
        }
        self.last = Instant::now();
        self.saved_rev = ui.edit_rev;
        if let Err(e) = save_autosave(project, Path::new(AUTOSAVE_FILE), ui.newer_song, ui.save_target(project).as_deref()) {
            eprintln!("[autosave] {e}");
            ui.set_status(format!("AUTOSAVE ERR: {e}"));
        }
    }
}

pub struct SettingsFile {
    path: Option<PathBuf>,
    saved: String,
}

impl SettingsFile {
    pub fn load(ui: &mut UiState) -> Self {
        let path = env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| env::var_os("APPDATA").filter(|_| cfg!(windows)).map(PathBuf::from))
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|d| d.join("domtracker").join("settings.txt"));
        if let Some(text) = path.as_ref().and_then(|p| fs::read_to_string(p).ok()) {
            ui.apply_settings(&text);
        }
        Self { path, saved: ui.settings_text() }
    }

    /// Waits for Edit and any pads to be released, so tuning a colour or a pad writes once rather than
    /// every step.
    pub fn save_if_changed(&mut self, ui: &UiState) {
        if ui.held.edit || !ui.perform.held.is_empty() {
            return;
        }
        let text = ui.settings_text();
        if text == self.saved {
            return;
        }
        if let Some(p) = &self.path {
            let result = p.parent().map_or(Ok(()), fs::create_dir_all).and_then(|_| fs::write(p, &text));
            if let Err(e) = result {
                eprintln!("[settings] {}: {e}", p.display());
            }
        }
        self.saved = text;
    }
}

enum ExportMsg {
    Progress(f32),
    /// What it made, and whether the song had to be cut short.
    Done(io::Result<(String, bool)>),
}

/// A WAV export on its own thread, so the UI and playback keep running.
pub struct ExportJob {
    rx: mpsc::Receiver<ExportMsg>,
    cancelled: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl ExportJob {
    pub fn start(project: Project, mode: RenderMode, bars: Option<u16>, rate: u32, base: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        let thread = std::thread::spawn(move || {
            let mut progress = |f: f32| {
                let _ = tx.send(ExportMsg::Progress(f));
                !stop.load(Ordering::Relaxed)
            };
            let with_end = |end: &str| {
                let name = base.file_name().unwrap_or_default().to_string_lossy();
                base.with_file_name(format!("{name}{end}"))
            };
            let result = match mode {
                RenderMode::StereoMix => {
                    let file = with_end("_mix.wav");
                    export_stereo_mix(&project, bars, rate, &file, &mut progress)
                        .map(|done| (show_path(&file), done.cut_short))
                }
                RenderMode::Stems => {
                    let dir = with_end("_stems");
                    export_stems(&project, bars, rate, &dir, &mut progress)
                        .map(|done| (format!("{} ({} STEMS)", show_dir(&dir), done.files.len()), done.cut_short))
                }
            };
            let _ = tx.send(ExportMsg::Done(result));
        });
        Self { rx, cancelled, thread }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn join(self) {
        let _ = self.thread.join();
    }

    /// Passes news to the UI. Returns true once the job is over.
    pub fn poll(&mut self, ui: &mut UiState) -> bool {
        loop {
            match self.rx.try_recv() {
                Ok(ExportMsg::Progress(f)) => ui.render_cfg.progress = Some(f),
                Ok(ExportMsg::Done(result)) => {
                    ui.render_cfg.progress = None;
                    match result {
                        Ok((label, cut_short)) => {
                            ui.render_cfg.cut_at = cut_short.then_some(MAX_SONG_MINS);
                            ui.set_status(if cut_short {
                                format!("EXPORTED, BUT CUT AT {MAX_SONG_MINS} MIN: NO END FOUND")
                            } else {
                                format!("EXPORTED {label}")
                            });
                            ui.render_cfg.last_export = Some(label);
                        }
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => {
                            ui.set_status("RENDER CANCELLED");
                        }
                        // Nothing to export, which says so itself
                        Err(e) if e.kind() == io::ErrorKind::InvalidInput => ui.set_status(e.to_string()),
                        Err(e) => ui.set_status(format!("RENDER ERR: {e}")),
                    }
                    return true;
                }
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(mpsc::TryRecvError::Disconnected) => {
                    ui.render_cfg.progress = None;
                    ui.set_status("RENDER FAILED");
                    return true;
                }
            }
        }
    }
}
