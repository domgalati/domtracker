//! DomTracker: a music tracker for Linux handhelds and Linux, Windows and macOS computers.

// No console window beside the tracker when it's opened from Explorer
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod alsa;
mod console;
mod dev;
mod load;
mod sdl2_dyn;
mod session;
mod timing;

use std::collections::HashSet;
use std::env;
use std::ffi::{c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use domtracker_core::fx::{FxCmd, FxSlot};
use domtracker_core::import::{self, convert::Report};
use domtracker_core::demo::demo_song;
use domtracker_core::io::{
    bundle_project, create_demo_project, load_wav, save_project, write_wav_stereo_i16, LoadReport,
};
use domtracker_core::model::{BeatSyncMode, InstrumentKind, Jump, ModDest, OscWave, Project, SamplePlayMode, SliceShape, EMPTY_U8, TRACK_COUNT};
use domtracker_core::patch::{bundle_instrument, save_instrument};
use domtracker_core::perform::{Bend, FxMove};
use domtracker_core::relink::{self, open_song};
use domtracker_core::sequencer::PlayMode;
use domtracker_dsp::engine::AudioEngine;
use domtracker_ui::dev::DevStats;
use domtracker_ui::edit::DpadRepeat;
use domtracker_ui::framebuffer::{Framebuffer, FB_H, FB_W};
use domtracker_ui::lab::{LabRow, LabState};
use domtracker_ui::saving::{same_file, show_dir, show_path, song_file_name, SongFile};
use domtracker_ui::settings::{OnStart, AUDIO_BUFFERS, MOST_AUDIO_DELAY};
use domtracker_ui::state::{Button, InstPage, ProjectSubView, RenderMode, Screen, UiAction, UiState};

use crate::dev::DevMonitor;
use crate::load::{LoadMeter, PeakHold};
use crate::sdl2_dyn::*;
use crate::session::{Autosave, ExportJob, SettingsFile, AUTOSAVE_BACKUP, AUTOSAVE_FILE};
use crate::timing::{frames_ahead, OnScreen, Pacer};

const SAMPLE_RATE: u32 = 44100;
const INPUT_POLL_MS: u32 = 3;
/// How often the log gets a line about audio load while the app runs.
const LOAD_LOG_SECS: u64 = 10;

static AUDIO_LOAD: LoadMeter = LoadMeter::new();

struct SharedState {
    project: Project,
    engine: AudioEngine,
    /// When the last buffer of sound was asked for, and its frames.
    last_buffer: (Instant, usize),
    /// How long sound takes to come out after that.
    device_delay: Duration,
}

impl SharedState {
    /// How many frames the sequencer is ahead of what can be heard.
    fn frames_ahead(&self) -> usize {
        let (at, frames) = self.last_buffer;
        frames_ahead(frames, at.elapsed(), self.device_delay, SAMPLE_RATE)
    }
}

/// Gives the engine a new song, and does what goes with it: `then` also gets the old one.
///
/// The old song is freed only after letting go of the lock. It can take a while, and the audio
/// thread may be waiting.
fn hand_over(shared: &Mutex<SharedState>, song: Project, then: impl FnOnce(&mut SharedState, &Project)) {
    let mut g = shared.lock().unwrap();
    let old = std::mem::replace(&mut g.project, song);
    then(&mut g, &old);
    drop(g);
    drop(old);
}

/// Plays a song just opened at its own tempo.
fn take_tempo(state: &mut SharedState, _old: &Project) {
    state.engine.sequencer.bpm = state.project.bpm;
}

unsafe extern "C" fn audio_callback(userdata: *mut c_void, stream: *mut u8, len: c_int) {
    let started = Instant::now();
    // Enable hardware FTZ + DAZ so subnormal filter tails can never cause CPU spikes.
    #[cfg(target_arch = "x86_64")]
    {
        let mut mxcsr: u32 = 0;
        std::arch::asm!("stmxcsr [{}]", in(reg) &mut mxcsr, options(nostack));
        mxcsr |= 0x8040;
        std::arch::asm!("ldmxcsr [{}]", in(reg) &mxcsr, options(nostack));
    }
    #[cfg(target_arch = "aarch64")]
    {
        let mut fpcr: u64;
        std::arch::asm!("mrs {}, fpcr", out(reg) fpcr, options(nostack));
        fpcr |= 1 << 24; // FZ (Flush-to-Zero)
        std::arch::asm!("msr fpcr, {}", in(reg) fpcr, options(nostack));
    }

    let shared = &*(userdata as *const Mutex<SharedState>);
    let floats = std::slice::from_raw_parts_mut(stream as *mut f32, (len as usize) / 4);
    let guard = shared.lock();
    let locked = Instant::now();
    if let Ok(mut guard) = guard {
        guard.last_buffer = (started, floats.len() / 2);
        let SharedState { project, engine, .. } = &mut *guard;
        engine.render(project, floats);
    } else {
        floats.fill(0.0);
    }
    AUDIO_LOAD.record(started, locked, floats.len() / 2, SAMPLE_RATE);
}

fn map_scancode(sc: i32) -> Option<Button> {
    match sc {
        SCANCODE_UP => Some(Button::Up),
        SCANCODE_DOWN => Some(Button::Down),
        SCANCODE_LEFT => Some(Button::Left),
        SCANCODE_RIGHT => Some(Button::Right),
        SCANCODE_Z | SCANCODE_S => Some(Button::Edit),
        SCANCODE_X | SCANCODE_A => Some(Button::Opt),
        SCANCODE_LSHIFT | SCANCODE_RSHIFT | SCANCODE_Q => Some(Button::Shift),
        SCANCODE_SPACE | SCANCODE_RETURN => Some(Button::Play),
        SCANCODE_LCTRL | SCANCODE_RCTRL | SCANCODE_W => Some(Button::Alt),
        SCANCODE_TAB => Some(Button::Select),
        SCANCODE_C => Some(Button::PadTop),
        SCANCODE_V => Some(Button::PadLeft),
        _ => None,
    }
}

fn map_controller_button(btn: u8) -> Option<Button> {
    match btn {
        CTRL_DPAD_UP => Some(Button::Up),
        CTRL_DPAD_DOWN => Some(Button::Down),
        CTRL_DPAD_LEFT => Some(Button::Left),
        CTRL_DPAD_RIGHT => Some(Button::Right),
        CTRL_A => Some(Button::Edit),
        CTRL_B => Some(Button::Opt),
        CTRL_LEFTSHOULDER => Some(Button::Shift),
        // SDL names these by where they are on an Xbox pad, whatever is printed on them
        CTRL_X => Some(Button::PadLeft),
        CTRL_Y => Some(Button::PadTop),
        CTRL_START => Some(Button::Play),
        CTRL_RIGHTSHOULDER => Some(Button::Alt),
        CTRL_BACK => Some(Button::Select),
        _ => None,
    }
}

/// TrimUI handhelds identify as an Xbox 360 pad, so SDL names their face buttons by Xbox position.
/// Theirs are the other way around: A is on the right and B at the bottom.
fn has_swapped_ab(name: &str) -> bool {
    name.to_ascii_lowercase().contains("trimui")
}

fn swap_ab(btn: u8) -> u8 {
    match btn {
        CTRL_A => CTRL_B,
        CTRL_B => CTRL_A,
        _ => btn,
    }
}

/// Raw joystick fallback tuned for TrimUI Brick (Knulli) and standard Linux handheld pads
/// when SDL's built-in GameControllerDB doesn't recognize the controller name.
fn map_raw_joy_button(btn: u8) -> Option<Button> {
    match btn {
        // TrimUI Brick (Knulli es_input.cfg): B=4, A=5, L1=8, R1=9, SELECT=12, START=13
        // Also support standard 0=A, 1=B, 4=L1, 5=R1, 7=START on generic USB pads via SDL_GameController
        5 => Some(Button::Edit),
        4 => Some(Button::Opt),
        6 => Some(Button::PadLeft),
        7 => Some(Button::PadTop),
        8 => Some(Button::Shift),
        9 => Some(Button::Alt),
        12 => Some(Button::Select),
        13 => Some(Button::Play),
        _ => None,
    }
}

fn read_linux_battery() -> (Option<u8>, String) {
    let base = std::path::Path::new("/sys/class/power_supply");
    if let Ok(rd) = std::fs::read_dir(base) {
        for ent in rd.flatten() {
            let p = ent.path();
            let cap_path = p.join("capacity");
            if cap_path.is_file() {
                if let Ok(cap_s) = std::fs::read_to_string(&cap_path) {
                    if let Ok(pct) = cap_s.trim().parse::<u8>() {
                        let status = std::fs::read_to_string(p.join("status"))
                            .unwrap_or_else(|_| "UNKNOWN".to_string())
                            .trim()
                            .to_uppercase();
                        return (Some(pct.min(100)), status);
                    }
                }
            }
        }
    }
    (None, "AC / DESKTOP".to_string())
}

/// A name like this one that no song or bundle in `dir` has yet.
fn copy_name(name: &str, dir: &Path) -> String {
    let taken = |name: &String| ["", "_bundle", ".dtr"].iter().any(|end| dir.join(format!("{name}{end}")).exists());
    let numbered = |n: u32| {
        let end = format!("_{n}");
        // Names can have 12 characters
        let start: String = song_file_name(name).chars().take(12 - end.len()).collect();
        start + &end
    };
    (2..=9999).map(numbered).find(|name| !taken(name)).unwrap_or_else(|| numbered(2))
}

/// The most important parts of an import's report, to fit a dialog.
fn import_notice(report: &Report) -> Vec<String> {
    let mut lines = vec![report.summary(), String::new()];
    if report.notes.is_empty() {
        lines.push("NOTHING WAS LEFT OUT.".to_string());
        return lines;
    }
    lines.push("LEFT OUT OR APPROXIMATED:".to_string());
    lines.extend(report.notes.iter().take(2).map(|(what, n)| format!("{n} {what}")));
    lines.push(format!("FULL REPORT: {}", import::REPORT_FILE));
    lines
}

/// Asks before saving a song from a newer version, and offers a name for a copy beside it.
fn ask_newer_save(ui: &mut UiState, project: &Project, next: UiAction) {
    let songs = ui.songs_dir();
    let dir = ui.song_file.path.parent().filter(|_| ui.song_file.exists()).unwrap_or(&songs);
    let copy = copy_name(&project.name, dir);
    ui.ask_newer_save(copy, next);
}

/// Where an export goes: beside the song, or with the songs if it has no file yet.
fn export_base(ui: &UiState, project: &Project) -> std::io::Result<PathBuf> {
    let dir = match ui.song_file.path.parent() {
        Some(dir) if ui.song_file.exists() => dir.to_path_buf(),
        _ => ui.songs_dir(),
    };
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join(song_file_name(&project.name)))
}

/// Shows a song just opened or started.
fn use_song(song: Project, file: SongFile, ui_project: &mut Project, shared: &Mutex<SharedState>, ui: &mut UiState) {
    *ui_project = song.clone();
    ui.sys_stats.restart_project_time();
    hand_over(shared, song, take_tempo);
    ui.reset_history();
    ui.set_song_file(file);
}

/// The file of a song that an autosave kept. Saving over it asks first.
fn recovered_file(home: Option<&PathBuf>, name: &str) -> SongFile {
    home.map_or_else(SongFile::default, |path| SongFile { ask: true, ..SongFile::new(path, name) })
}

fn apply_ui_action(
    action: UiAction,
    ui_project: &mut Project,
    shared: &Mutex<SharedState>,
    ui: &mut UiState,
    export: &mut Option<ExportJob>,
    running: &mut bool,
) {
    match action {
        UiAction::None => {}
        UiAction::TogglePlaySong { start_row } => {
            let mut g = shared.lock().unwrap();
            let SharedState { project, engine, .. } = &mut *g;
            if engine.sequencer.mode == PlayMode::Stopped && ui.live {
                engine.launch(project, start_row, 0xFF);
            } else if engine.sequencer.mode == PlayMode::Stopped {
                engine.start_song(project, start_row);
            } else {
                engine.stop(project);
            }
        }
        UiAction::LaunchOrStop { row, mask } => {
            let was_playing = {
                let mut g = shared.lock().unwrap();
                let SharedState { project, engine, .. } = &mut *g;
                engine.sequencer.toggle_stop(project, row, mask)
            };
            if !was_playing {
                let launch = UiAction::Launch { row, mask };
                apply_ui_action(launch, ui_project, shared, ui, export, running);
            }
        }
        UiAction::Launch { row, mask } => {
            let mut g = shared.lock().unwrap();
            let SharedState { project, engine, .. } = &mut *g;
            let playing = engine.sequencer.mode != PlayMode::Stopped;
            let has_clip = (0..TRACK_COUNT)
                .any(|t| mask & (1 << t) != 0 && project.song[row][t] != EMPTY_U8);
            if playing || has_clip {
                engine.launch(project, row, mask);
            } else {
                ui.set_status("NOTHING HERE TO LAUNCH");
            }
        }
        UiAction::SetLive(live) => shared.lock().unwrap().engine.sequencer.set_live(live),
        UiAction::StopAll => {
            let mut g = shared.lock().unwrap();
            let SharedState { project, engine, .. } = &mut *g;
            engine.stop(project);
        }
        UiAction::TogglePlayPhrase { track, phrase } => {
            let mut g = shared.lock().unwrap();
            let SharedState { project, engine, .. } = &mut *g;
            if engine.sequencer.mode == PlayMode::Stopped {
                engine.start_phrase(project, track, phrase);
            } else {
                engine.stop(project);
            }
        }
        UiAction::TogglePlayChain { track, song_row, chain, chain_row } => {
            let mut g = shared.lock().unwrap();
            let SharedState { project, engine, .. } = &mut *g;
            if engine.sequencer.mode != PlayMode::Stopped {
                engine.stop(project);
            } else if project.chains[chain as usize].active_len() == 0 {
                ui.set_status(format!("CHAIN {chain:02X} IS EMPTY"));
            } else {
                engine.start_chain(project, track, song_row, chain, chain_row);
            }
        }
        UiAction::Audition {
            track,
            instrument,
            note,
            jump,
        } => {
            let mut g = shared.lock().unwrap();
            let SharedState { project, engine, .. } = &mut *g;
            engine.audition_note(project, track, instrument, note, jump);
        }
        UiAction::PreviewWav { path } => match load_wav(&path) {
            Ok(sample) => {
                // Dropped here, once the lock is free
                let _old = shared.lock().unwrap().engine.preview_sample(sample);
            }
            Err(e) => ui.set_status(format!("WAV ERR: {e}")),
        },
        UiAction::StopPreview => {
            let _old = shared.lock().unwrap().engine.stop_preview();
        }
        UiAction::Bend { .. }
        | UiAction::LiveFx { .. } => {
            let mut g = shared.lock().unwrap();
            let ahead = g.frames_ahead();
            let seq = &mut g.engine.sequencer;
            if seq.mode == PlayMode::Stopped {
                let release =
                    matches!(action, UiAction::Bend { bend: None, .. } | UiAction::LiveFx { on: false, .. });
                if !release {
                    ui.set_status("PRESS {P} FIRST, THEN PLAY A MOVE");
                }
                return;
            }
            let tracks = |mask: u8| (0..TRACK_COUNT).filter(move |t| mask & (1 << t) != 0);
            match action {
                UiAction::Bend { mask, bend, start } => tracks(mask).for_each(|t| match (bend, start) {
                    (Some(bend), Some(quantize)) => seq.start_bend(t, bend, quantize, ahead),
                    _ => seq.set_bend(t, bend),
                }),
                UiAction::LiveFx { mask, fx, on, start } => {
                    let mut set = |t| match start {
                        Some(quantize) => seq.start_fx(t, fx, quantize, ahead),
                        None => seq.set_fx(t, fx, on),
                    };
                    if tracks(mask).filter(|&t| !set(t)).count() > 0 {
                        let info = fx.info();
                        ui.set_status(&format!("{} PLAYS ON {} TRACKS AT MOST", info.name, info.most_tracks()));
                    }
                }
                _ => {}
            }
        }
        UiAction::Regroup => {
            shared.lock().unwrap().engine.sequencer.regroup();
            ui.set_status("REGROUP ON THE NEXT BAR");
        }
        UiAction::LoadWav { instrument, path } => match load_wav(&path) {
            Ok(sample) => {
                let before = ui_project.clone();
                let sname = sample.name.clone();
                let slot = ui_project.add_sample(sample);
                let inst_idx = (instrument as usize).min(ui_project.instruments.len() - 1);
                {
                    let inst = &mut ui_project.instruments[inst_idx];
                    inst.set_kind(InstrumentKind::Sampler);
                    // Another sample's slices and loop mean nothing here, unless its file had gone missing
                    if inst.sample_slot.is_some() {
                        inst.slice_starts.clear();
                        inst.slice_shapes.clear();
                        inst.clear_loop_points();
                    }
                    inst.sample_slot = Some(slot);
                    inst.sample_name = sname.clone();
                    inst.sample_path = Some(path.to_string_lossy().into_owned());
                    if inst.name.is_empty() {
                        inst.name = sname.clone();
                    }
                }
                ui.record_change(before, ui_project);
                let updated = ui_project.clone();
                let mut preview = None;
                hand_over(shared, updated, |SharedState { project, engine, .. }, _| {
                    preview = engine.stop_preview();
                    engine.audition_note(project, ui.song_track, instrument, 60, None);
                });
                drop(preview);
                ui.set_status(format!("LOADED {} -> I{:02X}", sname, instrument));
            }
            Err(e) => ui.set_status(format!("LOAD WAV ERR: {e}")),
        },
        UiAction::SaveInstrument { instrument, path, bundle } => {
            let save = if bundle { bundle_instrument } else { save_instrument };
            ui.set_status(match save(ui_project, instrument as usize, &path) {
                Ok(()) if bundle => format!("BUNDLED -> {}/", path.parent().unwrap_or(&path).display()),
                Err(e) if bundle => format!("NOT BUNDLED: {e}"),
                Ok(()) => format!("SAVED {}", path.display()),
                Err(e) => format!("SAVE ERR: {e}"),
            });
        }
        UiAction::SaveProject => apply_ui_action(
            UiAction::SaveThen(Box::new(UiAction::None)),
            ui_project, shared, ui, export, running,
        ),
        UiAction::LoadProject => apply_ui_action(
            UiAction::LoadProjectFile { path: ui.song_file.path.clone() },
            ui_project, shared, ui, export, running,
        ),
        UiAction::LoadProjectFile { path } => match open_song(&path) {
            Ok((loaded, report)) => {
                let name = loaded.name.clone();
                // The next backup would replace it, so that's no place to save to
                let backup = path.file_name().is_some_and(|f| f == AUTOSAVE_BACKUP);
                let file = if backup { recovered_file(report.home.as_ref(), &name) } else { SongFile::new(&path, &name) };
                use_song(loaded, file, ui_project, shared, ui);
                Autosave::remove();
                ui.song_opened(&report);
                ui.dirty |= backup;
                ui.set_status(format!("LOADED {name}"));
            }
            Err(e) => ui.set_status(format!("LOAD ERR: {e}")),
        },
        UiAction::ImportModule { path } => match std::fs::create_dir_all(ui.songs_dir())
            .map_err(Into::into)
            .and_then(|_| import::import_file(&path, &ui.songs_dir()))
        {
            Ok((song, report)) => {
                apply_ui_action(
                    UiAction::LoadProjectFile { path: song.clone() },
                    ui_project, shared, ui, export, running,
                );
                if ui.song_file.path == song {
                    ui.notify("MODULE IMPORTED", import_notice(&report));
                }
            }
            Err(e) => ui.set_status(format!("CAN'T IMPORT: {e}")),
        },
        UiAction::BundleProject if ui.must_ask_to_save() => {
            ask_newer_save(ui, ui_project, UiAction::BundleProject);
        }
        UiAction::BundleProject => ui.open_save_as(ui_project, true, UiAction::None),
        UiAction::BundleTo { dir } => {
            let mut snapshot = ui_project.clone();
            snapshot.playtime_secs = ui.sys_stats.project_secs(ui_project);
            match bundle_project(&snapshot, &dir) {
                Ok(_) => {
                    ui.save_as = None;
                    ui.notify_bundle(ui_project);
                    ui.set_status(format!("BUNDLED -> {}", show_dir(&dir)));
                }
                Err(e) => ui.set_status(format!("BUNDLE ERR: {e}")),
            }
        }
        UiAction::NewBlankProject => {
            *ui_project = Project::default();
            ui.sys_stats.restart_project_time();
            let fresh = ui_project.clone();
            {
                let mut g = shared.lock().unwrap();
                let SharedState { project, engine, .. } = &mut *g;
                engine.stop(project);
                *project = fresh;
                engine.sequencer.bpm = project.bpm;
            }
            ui.reset_history();
            ui.set_song_file(SongFile::default()); // no file of its own yet
            Autosave::remove();
            ui.set_status("CREATED NEW BLANK SONG");
        }
        UiAction::RenderExport { mode, bars } => {
            if export.is_none() {
                match export_base(ui, ui_project) {
                    Ok(base) => {
                        ui.render_cfg.progress = Some(0.0);
                        *export = Some(ExportJob::start(ui_project.clone(), mode, bars, SAMPLE_RATE, base));
                    }
                    Err(e) => ui.set_status(format!("RENDER ERR: {e}")),
                }
            }
        }
        UiAction::CancelExport => {
            if let Some(job) = export {
                job.cancel();
            }
        }
        UiAction::SaveThen(next) if ui.must_ask_to_save() => {
            ask_newer_save(ui, ui_project, UiAction::SaveThen(next));
        }
        UiAction::SaveNewerThen(next) => {
            // A bundle is a separate copy, so approving one doesn't approve replacing the song
            let bundling = matches!(*next, UiAction::BundleProject);
            ui.newer_save_ok = true;
            apply_ui_action(*next, ui_project, shared, ui, export, running);
            ui.newer_save_ok &= !bundling;
        }
        UiAction::SaveCopyThen { name, next } => {
            let next = match *next {
                UiAction::SaveAs { path, next, .. } => {
                    UiAction::SaveAs { path: path.with_file_name(format!("{name}.dtr")), name: name.clone(), next }
                }
                next => next,
            };
            ui.rename_song(ui_project, name);
            ui.newer_save_ok = true;
            apply_ui_action(next, ui_project, shared, ui, export, running);
        }
        UiAction::SaveThen(next) => match ui.save_target(ui_project) {
            Some(path) => {
                let name = ui_project.name.clone();
                apply_ui_action(UiAction::SaveAs { path, name, next }, ui_project, shared, ui, export, running);
            }
            None => ui.open_save_as(ui_project, false, *next),
        },
        UiAction::SaveAs { path, name, next } => {
            // Another file leaves the original alone, so only saving over that can lose anything
            if ui.must_ask_to_save() && ui.song_file.exists() && same_file(&path, &ui.song_file.path) {
                ask_newer_save(ui, ui_project, UiAction::SaveAs { path, name, next });
            } else if ui.replaces_other(&path) {
                ui.ask_overwrite(path, name, next);
            } else {
                apply_ui_action(UiAction::SaveTo { path, name, next }, ui_project, shared, ui, export, running);
            }
        }
        UiAction::SaveTo { path, name, next } => {
            let mut snapshot = ui_project.clone();
            snapshot.name = name.clone();
            snapshot.playtime_secs = ui.sys_stats.project_secs(ui_project);
            // Disk write happens completely outside the audio mutex!
            let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
            if let Err(e) = folder.and_then(|_| save_project(&snapshot, &path)) {
                ui.set_status(format!("SAVE ERR: {e}"));
                return; // the song stays open, and so does SAVE AS
            }
            if name != ui_project.name {
                ui.rename_song(ui_project, name.clone());
            }
            ui.save_as = None;
            ui.set_song_file(SongFile::new(&path, &name));
            ui_project.playtime_secs = snapshot.playtime_secs;
            ui.sys_stats.restart_project_time();
            shared.lock().unwrap().project.playtime_secs = snapshot.playtime_secs;
            ui.dirty = false;
            (ui.newer_song, ui.newer_save_ok) = (None, false); // the file is this version's now
            Autosave::remove();
            ui.set_status(format!("SAVED {}", show_path(&path)));
            apply_ui_action(*next, ui_project, shared, ui, export, running);
        }
        UiAction::RecoverAutosave => match open_song(std::path::Path::new(AUTOSAVE_FILE)) {
            Ok((loaded, report)) => {
                let name = loaded.name.clone();
                let file = recovered_file(report.home.as_ref(), &name);
                use_song(loaded, file, ui_project, shared, ui);
                ui.song_opened(&report);
                ui.dirty = true; // recovered work still needs a real save
                ui.set_status(format!("RECOVERED {name} - REMEMBER TO SAVE"));
            }
            Err(e) => ui.set_status(format!("RECOVER ERR: {e}")),
        },
        UiAction::DismissAutosave => match Autosave::set_aside() {
            Ok(name) => ui.set_status(format!("KEPT AS {name}")),
            Err(e) => ui.set_status(format!("BACKUP ERR: {e}")),
        },
        UiAction::ResetDemo => {
            use_song(demo_song(), SongFile::default(), ui_project, shared, ui);
        }
        UiAction::Quit => {
            // Reached only once edits are saved or knowingly discarded, except while an older
            // autosave is still waiting for an answer.
            if !ui.recovery_pending() {
                ui.dirty = false;
                Autosave::remove();
            }
            *running = false;
        }
    }
}

fn now_ms(start: Instant) -> u64 {
    start.elapsed().as_millis() as u64
}

#[allow(clippy::too_many_arguments)]
fn dispatch_button(
    btn: Button,
    down: bool,
    ui: &mut UiState,
    ui_project: &mut Project,
    shared: &Mutex<SharedState>,
    export: &mut Option<ExportJob>,
    running: &mut bool,
) {
    let btn = ui.resolve_button(btn, down);
    // Run UI state & any directory browsing completely OUTSIDE the real-time audio mutex!
    let mut action = ui.set_button(btn, down, ui_project);
    // Sync cheap Arc-shared project snapshot to audio thread only on key press/release
    hand_over(shared, ui_project.clone(), |SharedState { project, engine, .. }, old| {
        // Only when the song's tempo was edited, or every button press would undo TMP commands
        if project.bpm != old.bpm {
            engine.sequencer.bpm = project.bpm;
        }
        if !down && matches!(btn, Button::Edit | Button::Alt) {
            engine.release_audition(project);
        }
        if engine.sequencer.mode != PlayMode::Stopped && ui.is_edit_preview(btn, &action) {
            action = UiAction::None;
        }
    });
    apply_ui_action(action, ui_project, shared, ui, export, running);
}

fn run_headless_render(project: &Project, out_path: &PathBuf, secs: f32) -> Result<(), String> {
    let mut engine = AudioEngine::new(SAMPLE_RATE);
    engine.start_song(project, 0);
    let total_frames = (SAMPLE_RATE as f32 * secs.clamp(0.1, 120.0)) as usize;
    let mut buf = vec![0.0f32; total_frames * 2];
    engine.render(project, &mut buf);
    write_wav_stereo_i16(out_path, SAMPLE_RATE, &buf).map_err(|e| e.to_string())?;
    println!(
        "Rendered {:.2}s ({} frames @ {} Hz) to {}",
        secs,
        total_frames,
        SAMPLE_RATE,
        out_path.display()
    );
    Ok(())
}

/// The audio buffer and delay that the environment asks for, in place of the settings.
fn forced_audio() -> [Option<u16>; 2] {
    let number = |name| env::var(name).ok()?.parse::<u16>().ok();
    let (smallest, largest) = (AUDIO_BUFFERS[0], AUDIO_BUFFERS[AUDIO_BUFFERS.len() - 1]);
    [
        number("DOMTRACKER_AUDIO_BUF").map(|v| v.clamp(smallest, largest)),
        number("DOMTRACKER_AUDIO_DELAY").map(|v| v.min(MOST_AUDIO_DELAY)),
    ]
}

fn device_delay(ui: &UiState) -> Duration {
    Duration::from_millis(ui.forced_audio[1].unwrap_or(ui.settings.audio_delay) as u64)
}

fn write_ppm(path: &std::path::Path, pixels: &[u8], w: usize, h: usize) -> std::io::Result<()> {
    let mut out = format!("P6\n{} {}\n255\n", w, h).into_bytes();
    out.reserve(w * h * 3);
    for px in pixels.chunks_exact(4) {
        out.push(px[0]);
        out.push(px[1]);
        out.push(px[2]);
    }
    std::fs::write(path, out)
}

fn dump_ui_screens(project: &Project, dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut engine = AudioEngine::new(SAMPLE_RATE);
    engine.start_song(project, 0);
    // Advance ~1200 frames right into the opening kick + Braids bass transient so the header scope shines!
    let mut audio = vec![0.0f32; 1200 * 2];
    engine.render(project, &mut audio);

    let mut fb = Framebuffer::new();
    let mut ui = UiState::default();
    let heads = engine.playheads();

    // 1. Song screen while playing
    ui.render(&mut fb, project, engine.sequencer.mode, &heads, &engine.track_peaks, &engine.scope);
    write_ppm(&dir.join("song.ppm"), &fb.pixels, FB_W, FB_H).map_err(|e| e.to_string())?;

    // 2. Phrase 05 screen while playing
    ui.screen = domtracker_ui::state::Screen::Phrase;
    ui.phrase_id = 5;
    ui.phrase_row = 12;
    ui.phrase_col = 5;
    ui.render(&mut fb, project, engine.sequencer.mode, &heads, &engine.track_peaks, &engine.scope);
    write_ppm(&dir.join("phrase.ppm"), &fb.pixels, FB_W, FB_H).map_err(|e| e.to_string())?;

    // 3. Hold-Z FX Picker on Phrase 05 (on a sampler, so without the synth commands)
    let mut proj_copy = project.clone();
    ui.set_button(Button::Edit, true, &mut proj_copy);
    ui.render(&mut fb, &proj_copy, engine.sequencer.mode, &heads, &engine.track_peaks, &engine.scope);
    write_ppm(&dir.join("fx_picker.ppm"), &fb.pixels, FB_W, FB_H).map_err(|e| e.to_string())?;
    // ...and on FX3, where it opens on the other side
    let mut ui_fx3 = UiState { screen: Screen::Phrase, phrase_id: 5, phrase_row: 14, phrase_col: 7, ..Default::default() };
    ui_fx3.set_button(Button::Edit, true, &mut proj_copy);
    ui_fx3.render(&mut fb, &proj_copy, engine.sequencer.mode, &heads, &engine.track_peaks, &engine.scope);
    write_ppm(&dir.join("fx_picker_fx3.ppm"), &fb.pixels, FB_W, FB_H).map_err(|e| e.to_string())?;

    // 4. Sample Browser screen (using a temp showcase dir or current dir)
    let mut ui_sb = UiState::default();
    ui_sb.screen = domtracker_ui::state::Screen::Instrument;
    ui_sb.inst_id = 3;
    ui_sb.inst_row = 1;
    ui_sb.render(&mut fb, project, engine.sequencer.mode, &heads, &engine.track_peaks, &engine.scope);
    write_ppm(&dir.join("sampler_inst.ppm"), &fb.pixels, FB_W, FB_H).map_err(|e| e.to_string())?;

    ui_sb.open_sample_browser(3, None);
    ui_sb.render(&mut fb, project, engine.sequencer.mode, &heads, &engine.track_peaks, &engine.scope);
    write_ppm(&dir.join("sample_browser.ppm"), &fb.pixels, FB_W, FB_H).map_err(|e| e.to_string())?;

    // Block selection, FX explanation, synth instrument, table, chain and mixer
    let mut shot = |name: &str, setup: &dyn Fn(&mut UiState, &mut Project)| -> Result<(), String> {
        let mut u = UiState { pad_hints: true, status_ttl: 0, ..Default::default() };
        let mut p = project.clone();
        setup(&mut u, &mut p);
        u.render(&mut fb, &p, engine.sequencer.mode, &heads, &engine.track_peaks, &engine.scope);
        write_ppm(&dir.join(format!("{name}.ppm")), &fb.pixels, FB_W, FB_H).map_err(|e| e.to_string())
    };
    let tap = |u: &mut UiState, p: &mut Project, btns: &[Button]| {
        for &b in btns {
            u.set_button(b, true, p);
        }
        for &b in btns {
            u.set_button(b, false, p);
        }
    };
    shot("phrase_select", &|u, p| {
        u.screen = Screen::Phrase;
        u.phrase_row = 2;
        tap(u, p, &[Button::Shift, Button::Opt]);
        for b in [Button::Down, Button::Down, Button::Right, Button::Right] {
            tap(u, p, &[b]);
        }
    })?;
    shot("phrase_fx", &|u, _| {
        u.screen = Screen::Phrase;
        u.phrase_id = 5;
        (u.phrase_row, u.phrase_col, u.song_track) = (12, 6, 3);
        u.dirty = true;
    })?;
    let comb = |u: &mut UiState, p: &mut Project| {
        (u.screen, u.phrase_id) = (Screen::Phrase, 5);
        (u.phrase_row, u.phrase_col, u.song_track) = (12, 6, 3);
        p.phrases[5].rows[12].fx[1] = domtracker_core::fx::FxSlot::new(domtracker_core::fx::FxCmd::Cmb, 0x3D);
    };
    shot("phrase_comb", &|u, p| comb(u, p))?;
    shot("phrase_comb_picker", &|u, p| {
        comb(u, p);
        u.phrase_col = 5;
        u.set_button(Button::Edit, true, p);
    })?;
    shot("inst_synth", &|u, _| (u.screen, u.inst_row) = (Screen::Instrument, 12))?;
    shot("inst_pad", &|u, p| {
        (u.screen, u.inst_row) = (Screen::Instrument, 9);
        let inst = &mut p.instruments[0];
        (inst.env_attack, inst.env_decay, inst.env_sustain, inst.env_release) = (0x60, 0x70, 0xA0, 0xB0);
    })?;
    shot("inst_mod", &|u, p| {
        (u.screen, u.inst_page) = (Screen::Instrument, InstPage::Mod(2));
        p.instruments[0].cutoff = 0xFF;
        (p.instruments[0].mods[0].sustain, p.instruments[0].mods[0].release) = (0x60, 0x80);
        p.instruments[0].mods[1].step_kind(2);
    })?;
    shot("inst_analog", &|u, p| {
        (u.screen, u.inst_row) = (Screen::Instrument, 2);
        p.instruments[0].kind = InstrumentKind::Analog;
    })?;
    shot("inst_oscs", &|u, p| {
        (u.screen, u.inst_page) = (Screen::Instrument, InstPage::Osc(5));
        p.instruments[0].kind = InstrumentKind::Analog;
        (p.instruments[0].oscs[2].wave, p.instruments[0].oscs[2].level) = (OscWave::Noise, 0x30);
    })?;
    shot("inst_fm", &|u, p| {
        (u.screen, u.inst_page) = (Screen::Instrument, InstPage::Osc(12));
        let inst = &mut p.instruments[0];
        (inst.kind, inst.fm) = (InstrumentKind::Analog, [0x90, 0x40]);
        (inst.oscs[1].wave, inst.oscs[1].level, inst.oscs[1].tune) = (OscWave::Sine, 0, 12);
    })?;
    shot("inst_mod_fm", &|u, p| {
        (u.screen, u.inst_page) = (Screen::Instrument, InstPage::Mod(1));
        p.instruments[0].kind = InstrumentKind::Analog;
        p.instruments[0].mods[0].dest = ModDest::Fm;
    })?;
    for (name, id, row) in [("inst_file", 1, 2), ("inst_file_sampler", 3, 2), ("inst_file_bundle", 3, 3), ("inst_file_load", 2, 1), ("inst_file_empty", 0x7F, 1)] {
        shot(name, &|u, p| {
            (u.screen, u.inst_id, u.inst_page) = (Screen::Instrument, id, InstPage::File(row));
            p.instruments[1].default_table = 0;
            (p.instruments[3].sample_path, p.instruments[3].default_table) = (Some("samples/brk.wav".into()), 4);
        })?;
    }
    shot("inst_browser", &|u, p| {
        (u.screen, u.inst_id, u.inst_page) = (Screen::Instrument, 1, InstPage::File(1));
        tap(u, p, &[Button::Edit]);
        u.sample_browser.move_cursor(100, 16);
    })?;
    shot("inst_file_name", &|u, p| {
        (u.screen, u.inst_id, u.inst_page) = (Screen::Instrument, 1, InstPage::File(0));
        tap(u, p, &[Button::Edit]);
    })?;
    let looped = |p: &mut Project| {
        let inst = &mut p.instruments[3];
        (inst.play_mode, inst.loop_start, inst.loop_end) = (SamplePlayMode::FwdLoop, 0x4A00, 0x9400);
    };
    shot("inst_loop", &|u, p| {
        (u.screen, u.inst_id, u.inst_page) = (Screen::Instrument, 3, InstPage::Loop(1));
        looped(p);
    })?;
    shot("inst_looped", &|u, p| {
        (u.screen, u.inst_id, u.inst_row) = (Screen::Instrument, 3, 5);
        looped(p);
    })?;
    shot("phrase_analog", &|u, p| {
        u.screen = Screen::Phrase;
        p.instruments[0].kind = InstrumentKind::Analog;
        p.instruments[0].oscs[2].level = 0x30;
    })?;
    for (name, shape) in [("inst_rings", 0), ("inst_rings_sympath", 2)] {
        shot(name, &|u, p| {
            (u.screen, u.inst_row) = (Screen::Instrument, 1);
            let inst = &mut p.instruments[0];
            *inst = Default::default();
            inst.set_kind(InstrumentKind::Rings);
            (inst.shape, inst.name) = (shape, "BELL".into());
        })?;
    }
    for (name, shape, harmonic) in [("inst_plaits", 0x31, 0x00), ("inst_plaits_speech", 0x36, 0xB2), ("inst_plaits_phoneme", 0x36, 0x20)] {
        shot(name, &|u, p| {
            (u.screen, u.inst_row) = (Screen::Instrument, 4);
            let inst = &mut p.instruments[0];
            *inst = Default::default();
            inst.set_kind(InstrumentKind::Macrosynth);
            (inst.shape, inst.harmonic, inst.name) = (shape, harmonic, "KEYS".into());
        })?;
    }
    for (name, kind, cmd, val) in [
        ("picker_macrosyn", InstrumentKind::Macrosynth, FxCmd::Hrm, 0x50),
        ("picker_analog", InstrumentKind::Analog, FxCmd::Clr, 0x50),
        ("picker_oscs", InstrumentKind::Analog, FxCmd::Tn2, 0x87),
        ("picker_rings", InstrumentKind::Rings, FxCmd::Tmb, 0x40),
        ("picker_sampler", InstrumentKind::Sampler, FxCmd::Slc, 0x02),
        ("picker_slides", InstrumentKind::Macrosynth, FxCmd::Flt, 0x90),
        ("picker_unknown", InstrumentKind::Macrosynth, FxCmd::Pan, 0x80),
    ] {
        shot(name, &|u, p| {
            (u.screen, u.phrase_id, u.phrase_row, u.phrase_col) = (Screen::Phrase, 0, 0, 3);
            p.instruments[0].set_kind(kind);
            p.instruments[0].shape = if kind == InstrumentKind::Macrosynth { 0x33 } else { 0 };
            p.phrases[0].rows[0].fx[0] = FxSlot::new(cmd, val);
            if name == "picker_unknown" {
                p.phrases[0].rows.iter_mut().for_each(|r| r.instrument = domtracker_core::model::EMPTY_U8);
            }
            u.set_button(Button::Edit, true, p);
        })?;
    }
    shot("phrase_harmonic", &|u, p| {
        (u.screen, u.phrase_row, u.phrase_col) = (Screen::Phrase, 0, 4);
        (p.instruments[0].shape, p.phrases[0].rows[0].instrument) = (0x33, 0);
        p.phrases[0].rows[0].fx[0] = FxSlot::new(FxCmd::Hrm, 0x50);
        u.phrase_id = 0;
    })?;
    shot("inst_kinds", &|u, p| {
        u.screen = Screen::Instrument;
        for b in [Button::Edit, Button::Down] {
            u.set_button(b, true, p);
        }
    })?;
    for (name, kind, shape, [timbre, color, harmonic]) in [
        ("shapes", InstrumentKind::Macrosynth, 0x31, [0x80, 0x80, 0x00]),
        ("shapes_analog", InstrumentKind::Macrosynth, 0x01, [0x60, 0x20, 0x00]),
        ("shapes_speech", InstrumentKind::Macrosynth, 0x36, [0x80, 0x40, 0xC0]),
        ("shapes_drum", InstrumentKind::Macrosynth, 0x22, [0x80, 0x60, 0x00]),
        ("shapes_chip", InstrumentKind::Chiptune, 0x04, [0x60, 0x80, 0x00]),
        ("shapes_rings", InstrumentKind::Rings, 0x00, [0x60, 0x80, 0x00]),
    ] {
        shot(name, &|u, p| {
            (u.screen, u.inst_row) = (Screen::Instrument, 1);
            let inst = &mut p.instruments[0];
            *inst = Default::default();
            inst.set_kind(kind);
            (inst.shape, inst.timbre, inst.color, inst.harmonic) = (shape, timbre, color, harmonic);
            u.set_button(Button::Edit, true, p);
        })?;
    }
    shot("inst_none", &|u, _| (u.screen, u.inst_id) = (Screen::Instrument, 0x7F))?;
    shot("inst_chip", &|u, p| {
        (u.screen, u.inst_row) = (Screen::Instrument, 2);
        (p.instruments[0].kind, p.instruments[0].shape) = (InstrumentKind::Chiptune, 3);
    })?;
    shot("inst_chip_tri", &|u, p| {
        (u.screen, u.inst_row) = (Screen::Instrument, 1);
        (p.instruments[0].kind, p.instruments[0].shape) = (InstrumentKind::Chiptune, 4);
    })?;
    shot("phrase_chip", &|u, p| {
        u.screen = Screen::Phrase;
        (p.instruments[0].kind, p.instruments[0].shape) = (InstrumentKind::Chiptune, 0);
    })?;
    shot("table", &|u, p| {
        u.screen = Screen::Table;
        p.instruments[1].default_table = 0;
    })?;
    shot("chain", &|u, _| u.screen = Screen::Chain)?;
    shot("mixer", &|u, _| u.screen = Screen::Mixer)?;
    shot("mixer_pan", &|u, p| {
        (u.screen, u.mixer_col, u.mixer_row) = (Screen::Mixer, 1, 2);
        (p.mixer.duck_by[1], p.mixer.duck_by[2], p.mixer.duck_amount[2]) = (4, 4, 0x60);
        u.ducked[1] = 0.5;
        p.mixer.track_pan = [0x40, 0xC0, 0xC0, 0x40, 0x80, 0x00, 0xFF, 0x80];
        p.mixer.track_muted[4] = true;
    })?;
    let chopped = |p: &mut Project| {
        p.instruments[3].slices = 0;
        for (row, ofs) in [(4, 0x40), (8, 0x9C), (12, 0xC0)] {
            let r = &mut p.phrases[5].rows[row];
            (r.note, r.instrument, r.fx[0]) = (60, 3, FxSlot::new(FxCmd::Ofs, ofs));
        }
    };
    let lab = |at, zoom| UiState {
        screen: Screen::Lab,
        inst_id: 3,
        phrase_id: 5,
        lab: LabState {
            at,
            zoom,
            row: if matches!(at, Jump::Slice(_)) { LabRow::Slice } else { LabRow::Offset },
            ..Default::default()
        },
        status_ttl: 0,
        ..Default::default()
    };
    shot("lab", &|u, p| (*u = lab(Jump::Offset(0x40), 0), chopped(p)).1)?;
    shot("lab_zoom", &|u, p| (*u = lab(Jump::Offset(0x9C), 4), chopped(p)).1)?;
    shot("lab_slices", &|u, _| *u = lab(Jump::Slice(4), 0))?;
    shot("lab_24_slices", &|u, p| (*u = lab(Jump::Slice(4), 0), p.instruments[3].slices = 24).1)?;
    let sliced = |u: &mut UiState, p: &mut Project, sens| {
        *u = lab(Jump::Offset(0), 0);
        (u.lab.row, u.lab.sensitivity) = (LabRow::Detect, sens);
        p.instruments[3].slices = 0;
        tap(u, p, &[Button::Edit]);
        u.status_ttl = 0;
    };
    shot("lab_hits", &|u, p| sliced(u, p, 0x80))?;
    shot("lab_hits_pad", &|u, p| {
        sliced(u, p, 0x80);
        (u.pad_hints, u.lab.row, u.lab.at) = (true, LabRow::Slice, Jump::Slice(5));
        p.phrases[5].rows[4].fx[0] = FxSlot::new(FxCmd::Ofs, 0xA8);
    })?;
    shot("lab_start", &|u, p| {
        sliced(u, p, 0x80);
        (u.lab.row, u.lab.at, u.lab.zoom) = (LabRow::Start, Jump::Slice(6), 3);
    })?;
    shot("lab_settings", &|u, p| {
        sliced(u, p, 0x80);
        (u.pad_hints, u.lab.row, u.lab.at) = (true, LabRow::Volume, Jump::Slice(4));
        let inst = &mut p.instruments[3];
        inst.set_slice_shape(2, SliceShape { fade: 0x60, ..Default::default() });
        inst.set_slice_shape(4, SliceShape { volume: 0xD0, ..Default::default() });
        inst.set_slice_shape(9, SliceShape { reverse: true, ..Default::default() });
    })?;
    shot("lab_settings_off", &|u, p| {
        (*u = lab(Jump::Offset(0), 0), p.instruments[3].slices = 0).1;
        u.lab.row = LabRow::End;
    })?;
    shot("lab_synth", &|u, _| (*u = lab(Jump::Offset(0), 0), u.inst_id = 0).1)?;
    shot("lab_off_grid", &|u, p| (*u = lab(Jump::Offset(0x13), 1), chopped(p)).1)?;
    shot("phrase_chops", &|u, p| {
        *u = UiState { screen: Screen::Phrase, phrase_row: 8, phrase_col: 4, ..lab(Jump::Offset(0), 0) };
        chopped(p);
    })?;
    shot("inst_chops", &|u, p| (*u = UiState { screen: Screen::Instrument, ..lab(Jump::Offset(0), 0) }, chopped(p)).1)?;
    shot("groove", &|u, _| u.screen = Screen::Groove)?;
    shot("map_phrase", &|u, p| {
        u.screen = Screen::Phrase;
        u.set_button(Button::Select, true, p);
    })?;
    shot("map_mixer", &|u, p| {
        u.screen = Screen::Chain;
        u.set_button(Button::Select, true, p);
        u.set_button(Button::Down, true, p);
    })?;
    // The hidden game: its rules, then a little way in
    let signal = |u: &mut UiState, p: &mut Project| {
        (u.screen, u.project_sub) = (Screen::Project, ProjectSubView::TimeStats);
        for _ in 0..8 {
            tap(u, p, &[Button::Edit]);
        }
        u.tick_frame(1000);
    };
    shot("signal_intro", &signal)?;
    shot("signal", &|u, p| {
        signal(u, p);
        tap(u, p, &[Button::Edit]);
        u.tick_frame(1300);
        for b in [Button::Right, Button::Up, Button::Right, Button::Down, Button::Right] {
            tap(u, p, &[b]);
            u.tick_frame(150);
        }
        tap(u, p, &[Button::Edit]);
        u.tick_frame(200);
    })?;
    shot("perform_idle", &|u, _| u.screen = Screen::Perform)?;
    // A bank of the user's own: STUTTER twice, set differently, and a move being chosen for a third pad
    let own_pads = |u: &mut UiState, p: &mut Project| {
        u.screen = Screen::Perform;
        u.perform.bank = domtracker_ui::perform::BANK_COUNT - domtracker_ui::perform::USER_BANKS;
        for (pad, faster) in [(Button::Edit, 0), (Button::Opt, 2)] {
            u.set_button(pad, true, p);
            for b in [Button::Right, Button::Right, Button::Right, Button::Down, Button::Alt] {
                tap(u, p, &[b]);
            }
            for _ in 0..faster {
                tap(u, p, &[Button::Right]);
            }
            u.set_button(pad, false, p);
        }
    };
    shot("perform_own", &own_pads)?;
    shot("perform_pick", &|u, p| {
        own_pads(u, p);
        u.set_button(Button::PadTop, true, p);
        for b in [Button::Right, Button::Right, Button::Down, Button::Down] {
            tap(u, p, &[b]);
        }
    })?;
    shot("perform_pick_none", &|u, p| {
        own_pads(u, p);
        u.set_button(Button::PadLeft, true, p);
    })?;
    shot("confirm", &|u, p| {
        (u.screen, u.project_row, u.dirty) = (Screen::Project, 4, true);
        tap(u, p, &[Button::Edit]);
    })?;
    shot("overwrite", &|u, _| u.ask_overwrite("songs/DEMO01.dtr".into(), "DEMO01".into(), Box::new(UiAction::None)))?;
    shot("recover", &|u, _| u.offer_recovery())?;
    let filed = |u: &mut UiState, p: &Project, file: &str| {
        (u.screen, u.project_row) = (Screen::Project, 6);
        u.set_song_file(SongFile::new(Path::new(file), &p.name));
    };
    shot("project_new", &|u, _| (u.screen, u.project_row) = (Screen::Project, 4))?;
    shot("mixer_duck_amount", &|u, _| (u.screen, u.mixer_col, u.mixer_row) = (Screen::Mixer, 1, 3))?;
    shot("project_export", &|u, _| (u.screen, u.project_row) = (Screen::Project, 9))?;
    shot("project_files", &|u, p| filed(u, p, "songs/live/NEON.dtr"))?;
    shot("project_renamed", &|u, p| {
        filed(u, p, "songs/a_rather_long_folder_name/for_the_live_sets_of_2027/and_more_besides/NEON.dtr");
        p.name = "NEON_TWO".into();
    })?;
    shot("save_as", &|u, p| {
        filed(u, p, "songs/live/NEON.dtr");
        u.open_save_as(p, false, UiAction::None);
    })?;
    shot("save_as_replace", &|u, p| {
        filed(u, p, "songs/NEON.dtr");
        u.open_save_as(p, false, UiAction::None);
        let panel = u.save_as.as_mut().unwrap();
        (panel.name, panel.row, panel.replaces) = ("GLASS_HOUSE".into(), 2, true);
    })?;
    shot("save_as_name", &|u, p| {
        u.open_save_as(p, false, UiAction::None);
        tap(u, p, &[Button::Edit]);
    })?;
    shot("save_as_folder", &|u, p| {
        u.open_save_as(p, false, UiAction::None);
        u.settings.songs_dir = "elsewhere".into(); // so looking doesn't make the folder
        tap(u, p, &[Button::Up]);
        tap(u, p, &[Button::Edit]);
    })?;
    shot("bundle", &|u, p| u.open_save_as(p, true, UiAction::None))?;
    for row in 0..domtracker_ui::settings::SETTINGS_ROWS {
        let name = if row == 3 { "settings".to_string() } else { format!("settings_{row}") };
        shot(&name, &|u, _| {
            (u.screen, u.project_sub, u.settings_row) = (Screen::Project, ProjectSubView::Settings, row);
            u.forced_audio[1] = (row == 9).then_some(60);
        })?;
    }
    let lost = |p: &mut Project, n: u8| {
        for (i, inst) in p.instruments.iter_mut().enumerate().skip(3).take(n as usize) {
            let dir = ["DRUMS", "LONG_LOST_BREAKS_FROM_THE_ATTIC"][i % 2];
            inst.set_kind(InstrumentKind::Sampler);
            inst.sample_slot = None;
            inst.sample_path = Some(format!("/old/{dir}/{dir}_{i:02}.wav"));
        }
        relink::missing_samples(p)
    };
    let report = |missing, newer_version, relinked| LoadReport { missing, newer_version, relinked, home: None };
    shot("newer_notice", &|u, _| u.song_opened(&report(vec![], Some(2), 0)))?;
    shot("newer_save", &|u, _| u.ask_newer_save("SPACE_DEB_12".into(), UiAction::None))?;
    shot("cant_open", &|u, _| u.notify_cant_open("SONG.dtr", "NOT A DOMTRACKER SONG"))?;
    shot("missing", &|u, p| u.song_opened(&report(lost(p, 2), None, 0)))?;
    shot("missing_many", &|u, p| u.song_opened(&report(lost(p, 14), None, 12)))?;
    shot("missing_found", &|u, _| u.song_opened(&report(vec![], None, 3)))?;
    shot("missing_bundle", &|u, p| {
        lost(p, 9);
        u.screen = Screen::Project;
        u.project_row = 8;
        u.notify_bundle(p);
    })?;
    shot("missing_project", &|u, p| {
        lost(p, 9);
        (u.screen, u.project_row) = (Screen::Project, 8);
    })?;
    shot("missing_inst", &|u, p| {
        lost(p, 2);
        (u.screen, u.inst_id, u.inst_row) = (Screen::Instrument, 3, 0);
    })?;
    shot("missing_inst_find", &|u, p| {
        lost(p, 2);
        (u.screen, u.inst_id, u.inst_row) = (Screen::Instrument, 4, 1);
        tap(u, p, &[Button::Edit]);
    })?;
    shot("missing_lab", &|u, p| {
        lost(p, 2);
        (u.screen, u.inst_id) = (Screen::Lab, 3);
    })?;
    shot("folder_browser", &|u, _| u.open_folder_browser())?;
    shot("searching", &|u, p| {
        lost(p, 2);
        u.open_folder_browser();
        tap(u, p, &[Button::Edit]);
    })?;
    shot("song_browser", &|u, _| {
        u.open_project_browser(None);
        u.sample_browser.move_cursor(100, 16);
    })?;
    shot("import_notice", &|u, _| {
        u.screen = Screen::Project;
        let usage = import::layout::Usage { phrases: 104, chains: 48, song_rows: 12, effects_lost: 0 };
        let notes = vec![("SAMPLE CHANGES WITHOUT A NOTE", 412), ("FINETUNE CHANGES (E5X)", 38)];
        let report = Report { name: "SPACE_DEBRIS".to_string(), usage, tracks: 4, instruments: 22, notes };
        u.notify("MODULE IMPORTED", import_notice(&report));
    })?;
    shot("message", &|u, _| {
        u.screen = Screen::Perform;
        u.set_status("LATCHED - TAP THE PAD TO END IT");
    })?;
    shot("message_short", &|u, p| {
        (u.screen, u.phrase_id) = (Screen::Phrase, 5);
        tap(u, p, &[Button::Shift, Button::Opt]);
        tap(u, p, &[Button::Opt]);
    })?;
    shot("held_shift_keys", &|u, p| {
        (u.pad_hints, u.screen) = (false, Screen::Phrase);
        u.set_button(Button::Shift, true, p);
        u.map_peek = Some(999);
    })?;
    shot("held_edit", &|u, p| {
        u.screen = Screen::Phrase;
        u.set_button(Button::Edit, true, p);
    })?;
    shot("rendering", &|u, _| {
        u.screen = Screen::Project;
        u.project_sub = ProjectSubView::RenderView;
        u.render_cfg.progress = Some(0.43);
    })?;
    shot("export_cut", &|u, _| {
        u.screen = Screen::Project;
        u.project_sub = ProjectSubView::RenderView;
        u.render_cfg.last_export = Some("SONG_mix.wav".into());
        u.render_cfg.cut_at = Some(20);
        u.set_status("EXPORTED, BUT CUT AT 20 MIN: NO END FOUND");
    })?;

    // PERFORM: LOOP and GATE held on two tracks, with others latched
    let mut live = AudioEngine::new(SAMPLE_RATE);
    live.start_song(project, 0);
    let step = (SAMPLE_RATE as f32 * 15.0 / project.bpm) as usize;
    live.render(project, &mut vec![0.0; step * 6 * 2]);
    let mut ui_prf = UiState { screen: Screen::Perform, status_ttl: 0, pad_hints: true, ..Default::default() };
    ui_prf.perform.group = 0b101;
    let fx = |cmd, amount| {
        let id = FxMove::index_of(cmd);
        FxMove::live(id, amount, FxMove::ALL[id].shape_default)
    };
    live.sequencer.set_fx(1, fx(FxCmd::Rvt, 1), true);
    live.sequencer.set_bend(3, Some(Bend::Reverse));
    for (cmd, amount) in [(FxCmd::Frz, 1), (FxCmd::Cru, 0), (FxCmd::Eht, 1)] {
        live.sequencer.set_fx(3, fx(cmd, amount), true);
    }
    let mut copy = project.clone();
    for btn in [Button::Edit, Button::Left, Button::PadLeft] {
        match ui_prf.set_button(btn, true, &mut copy) {
            UiAction::Bend { mask, bend, .. } => (0..TRACK_COUNT).filter(|t| mask & (1 << t) != 0).for_each(|t| live.sequencer.set_bend(t, bend)),
            UiAction::LiveFx { mask, fx, on, .. } => (0..TRACK_COUNT).filter(|t| mask & (1 << t) != 0).for_each(|t| _ = live.sequencer.set_fx(t, fx, on)),
            _ => {}
        }
    }
    live.render(project, &mut vec![0.0; step * 5 * 2]);
    for (name, pad) in [("perform", true), ("perform_keys", false)] {
        ui_prf.pad_hints = pad;
        ui_prf.render(&mut fb, project, live.sequencer.mode, &live.playheads(), &live.track_peaks, &live.scope);
        write_ppm(&dir.join(format!("{name}.ppm")), &fb.pixels, FB_W, FB_H).map_err(|e| e.to_string())?;
    }
    // Every bank, with the group let go
    ui_prf.pad_hints = true;
    for btn in [Button::Edit, Button::PadLeft] {
        ui_prf.set_button(btn, false, &mut copy);
    }
    for btn in [Button::Shift, Button::Opt] {
        ui_prf.set_button(btn, true, &mut copy);
    }
    ui_prf.render(&mut fb, project, live.sequencer.mode, &live.playheads(), &live.track_peaks, &live.scope);
    write_ppm(&dir.join("perform_set.ppm"), &fb.pixels, FB_W, FB_H).map_err(|e| e.to_string())?;
    for btn in [Button::Opt, Button::Shift] {
        ui_prf.set_button(btn, false, &mut copy);
    }
    // The developer overlay, with made-up numbers
    for btn in [Button::Shift, Button::Alt, Button::Play] {
        ui_prf.set_button(btn, true, &mut copy);
    }
    for btn in [Button::Play, Button::Alt, Button::Shift] {
        ui_prf.set_button(btn, false, &mut copy);
    }
    ui_prf.status_ttl = 0;
    ui_prf.sys_stats.dev = Some(DevStats {
        history: (0..344).map(|i| 0.55 + 0.3 * (i as f32 * 0.07).sin() + if i % 90 == 89 { 0.5 } else { 0.0 }).collect(),
        avg: 0.62,
        peak: 1.24,
        max: 1.63,
        late: 12,
        dropouts: Some(3),
        buffer_ms: 23.2,
        gap_ms: 31.4,
        lock_ms: 0.3,
        frame_ms: 17.2,
        cpu_mhz: Some(1416),
        temp_c: Some(62),
        tracks: std::array::from_fn(|t| if t < 4 { [0.04 + 0.01 * t as f32, 0.02 * t as f32] } else { [0.01, 0.0] }),
    });
    ui_prf.render(&mut fb, project, live.sequencer.mode, &live.playheads(), &live.track_peaks, &live.scope);
    write_ppm(&dir.join("perform_dev.ppm"), &fb.pixels, FB_W, FB_H).map_err(|e| e.to_string())?;
    ui_prf.dev_overlay = false;
    for bank in 0..domtracker_ui::perform::BANK_COUNT {
        ui_prf.perform.bank = bank;
        ui_prf.render(&mut fb, project, live.sequencer.mode, &live.playheads(), &live.track_peaks, &live.scope);
        write_ppm(&dir.join(format!("perform_bank{}.ppm", bank + 1)), &fb.pixels, FB_W, FB_H).map_err(|e| e.to_string())?;
    }

    // SONG in LIVE mode: tracks on different rows, some about to change
    let mut jam = project.clone();
    jam.song[1] = jam.song[0];
    jam.song[2][0] = jam.song[0][0];
    let mut clips = AudioEngine::new(SAMPLE_RATE);
    clips.launch(&jam, 0, 0xFF);
    clips.launch(&jam, 1, 0b0110);
    clips.render(&jam, &mut vec![0.0; step * 20 * 2]);
    clips.launch(&jam, 2, 0b1001);
    let mut ui_live = UiState { live: true, status_ttl: 0, song_row: 1, ..Default::default() };
    for (name, pad, peek) in [("song_live", true, None), ("song_live_keys", false, None), ("song_live_map", false, Some(999))] {
        (ui_live.pad_hints, ui_live.map_peek) = (pad, peek);
        ui_live.render(&mut fb, &jam, clips.sequencer.mode, &clips.playheads(), &clips.track_peaks, &clips.scope);
        write_ppm(&dir.join(format!("{name}.ppm")), &fb.pixels, FB_W, FB_H).map_err(|e| e.to_string())?;
    }

    (ui_live.map_peek, ui_live.on_row_column) = (None, true);
    ui_live.render(&mut fb, &jam, clips.sequencer.mode, &clips.playheads(), &clips.track_peaks, &clips.scope);
    write_ppm(&dir.join("song_live_row.ppm"), &fb.pixels, FB_W, FB_H).map_err(|e| e.to_string())?;

    // 5. Revamped Project Hub + Sub-Views (Theme, Render, Time Stats)
    let mut ui_prj = UiState::default();
    ui_prj.screen = Screen::Project;
    ui_prj.sys_stats.battery_pct = Some(86);
    ui_prj.sys_stats.battery_status = "DISCHARGING".to_string();
    ui_prj.sys_stats.session_secs = 742;
    ui_prj.sys_stats.roller_ram_kb = engine.roller_mem_bytes() / 1024;
    ui_prj.sys_stats.audio_load = Some((0.31, 0.57));
    ui_prj.render(&mut fb, project, engine.sequencer.mode, &heads, &engine.track_peaks, &engine.scope);
    write_ppm(&dir.join("project_main.ppm"), &fb.pixels, FB_W, FB_H).map_err(|e| e.to_string())?;

    ui_prj.project_sub = ProjectSubView::Settings;
    ui_prj.settings_row = 2;
    for font in domtracker_ui::font::FontId::ALL {
        let name = font.name().to_lowercase().replace(' ', "_");
        ui_prj.font = font;
        ui_prj.render(&mut fb, project, engine.sequencer.mode, &heads, &engine.track_peaks, &engine.scope);
        write_ppm(&dir.join(format!("font_{name}.ppm")), &fb.pixels, FB_W, FB_H).map_err(|e| e.to_string())?;
    }
    ui_prj.font = Default::default();

    ui_prj.project_sub = ProjectSubView::ThemeView;
    ui_prj.theme_editor.cursor = 4; // Accent color
    ui_prj.render(&mut fb, project, engine.sequencer.mode, &heads, &engine.track_peaks, &engine.scope);
    write_ppm(&dir.join("project_theme.ppm"), &fb.pixels, FB_W, FB_H).map_err(|e| e.to_string())?;

    ui_prj.project_sub = ProjectSubView::RenderView;
    ui_prj.render_cfg.mode = RenderMode::Stems;
    ui_prj.render(&mut fb, project, engine.sequencer.mode, &heads, &engine.track_peaks, &engine.scope);
    write_ppm(&dir.join("project_render.ppm"), &fb.pixels, FB_W, FB_H).map_err(|e| e.to_string())?;

    ui_prj.project_sub = ProjectSubView::TimeStats;
    ui_prj.render(&mut fb, project, engine.sequencer.mode, &heads, &engine.track_peaks, &engine.scope);
    write_ppm(&dir.join("project_stats.ppm"), &fb.pixels, FB_W, FB_H).map_err(|e| e.to_string())?;

    Ok(())
}

fn main() {
    console::attach();
    #[cfg(target_os = "macos")]
    session::enter_songs_folder();
    let args: Vec<String> = env::args().collect();
    let mut project_path: Option<PathBuf> = None;
    let mut render_out: Option<(PathBuf, f32)> = None;
    let mut custom_sample: Option<PathBuf> = None;
    let mut max_frames: Option<u32> = None;
    let mut dump_dir: Option<PathBuf> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--dump-ui" if i + 1 < args.len() => {
                dump_dir = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--render" if i + 1 < args.len() => {
                let path = PathBuf::from(&args[i + 1]);
                let secs = args
                    .get(i + 2)
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(6.0);
                render_out = Some((path, secs));
                i += 2;
            }
            "--project" if i + 1 < args.len() => {
                project_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--sample" if i + 1 < args.len() => {
                custom_sample = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--smoke-frames" if i + 1 < args.len() => {
                max_frames = args[i + 1].parse::<u32>().ok();
                i += 2;
            }
            "--version" | "-V" => {
                println!("domtracker {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--help" | "-h" => {
                println!("domtracker {} - a music tracker for handhelds and PCs", env!("CARGO_PKG_VERSION"));
                println!("Usage:");
                println!("  domtracker                          Launch interactive tracker");
                println!("  domtracker --render out.wav [secs]  Render song offline to WAV");
                println!("  domtracker --project file.dtr       Load/save target project file");
                println!("  domtracker --sample break.wav       Load WAV into Beat-Sync Sampler (inst 03)");
                return;
            }
            _ => i += 1,
        }
    }

    let mut ui = UiState::default();
    let interactive = dump_dir.is_none() && render_out.is_none();
    let mut settings = interactive.then(|| SettingsFile::load(&mut ui));
    // Without a song to open, it's up to the settings
    let on_start = ui.settings.on_start;
    let mut is_last = false;
    if interactive && project_path.is_none() && on_start == OnStart::LastSong && !ui.settings.last_song.is_empty() {
        (project_path, is_last) = (Some(PathBuf::from(&ui.settings.last_song)), true);
    }

    let mut opened = Ok(LoadReport::default());
    let mut file = SongFile::default();
    let mut project = if let Some(project_path) = project_path.as_ref().filter(|p| is_last || p.exists()) {
        let mut p = match open_song(project_path) {
            Ok((p, report)) => {
                opened = Ok(report);
                file = SongFile::new(project_path, &p.name);
                p
            }
            Err(e) => {
                if is_last && e.kind() == std::io::ErrorKind::NotFound {
                    ui.settings.last_song.clear(); // so it only says so once
                }
                let file = project_path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                eprintln!("Can't open {}: {e}", project_path.display());
                if render_out.is_some() {
                    std::process::exit(1);
                }
                opened = Err((file, e.to_string()));
                demo_song()
            }
        };
        if p.samples.is_empty() {
            p.samples.push(domtracker_core::io::make_demo_breakbeat(SAMPLE_RATE));
        }
        p
    } else if dump_dir.is_some() {
        create_demo_project(SAMPLE_RATE) // what the pictures were set up around
    } else if interactive && project_path.is_none() && on_start == OnStart::Blank {
        Project::default()
    } else {
        let demo = demo_song();
        // A file that's still to be made
        if let Some(path) = &project_path {
            file = SongFile::new(path, &demo.name);
        }
        demo
    };

    if let Some(wav_path) = custom_sample {
        match load_wav(&wav_path) {
            Ok(sample) => {
                let slot = project.samples.len() as u16;
                let sname = sample.name.clone();
                project.samples.push(sample);
                let inst = &mut project.instruments[3];
                inst.set_kind(InstrumentKind::Sampler);
                inst.sample_slot = Some(slot);
                inst.sample_name = sname;
                inst.sample_path = Some(wav_path.to_string_lossy().into_owned());
                inst.beat_sync = BeatSyncMode::Repitch;
                inst.sync_lines = 16;
                inst.set_equal_slices(16);
                inst.clear_loop_points();
            }
            Err(e) => eprintln!("Failed to load WAV {}: {e}", wav_path.display()),
        }
    }

    if let Some(dir) = dump_dir {
        if let Err(e) = dump_ui_screens(&project, &dir) {
            eprintln!("UI dump failed: {e}");
            std::process::exit(1);
        }
        return;
    }

    if let Some((out_path, secs)) = render_out {
        let report = opened.unwrap_or_default();
        for m in &report.missing {
            eprintln!("Instrument {:02X} is silent: can't load {}", m.instrument, m.path);
        }
        if report.newer_version.is_some() {
            eprintln!("This song was made with a newer version of DomTracker. Parts of it may be missing.");
        }
        if let Err(e) = run_headless_render(&project, &out_path, secs) {
            eprintln!("Render failed: {e}");
            std::process::exit(1);
        }
        return;
    }

    // --- Interactive SDL2 Application ---
    let sdl = Sdl2::load().unwrap_or_else(|e| {
        console::fatal(&e)
    });

    unsafe {
        let hint_k = CString::new("SDL_RENDER_SCALE_QUALITY").unwrap();
        let hint_v = CString::new("0").unwrap();
        (sdl.set_hint)(hint_k.as_ptr(), hint_v.as_ptr());

        if (sdl.init)(SDL_INIT_VIDEO | SDL_INIT_AUDIO | SDL_INIT_JOYSTICK | SDL_INIT_GAMECONTROLLER)
            != 0
        {
            console::fatal(&format!("SDL_Init failed: {}", sdl.last_error()));
        }
    }

    // Window size: default 960x720 (3x 320x240) or override via DOMTRACKER_WIDTH / DOMTRACKER_HEIGHT
    let win_w = env::var("DOMTRACKER_WIDTH")
        .ok()
        .and_then(|s| s.parse::<c_int>().ok())
        .unwrap_or(960);
    let win_h = env::var("DOMTRACKER_HEIGHT")
        .ok()
        .and_then(|s| s.parse::<c_int>().ok())
        .unwrap_or(720);

    // Without this, macOS draws at half resolution on Retina screens and blurs the pixels
    let highdpi = if cfg!(target_os = "macos") { SDL_WINDOW_ALLOW_HIGHDPI } else { 0 };
    let title = CString::new("DomTracker").unwrap();
    let window = unsafe {
        (sdl.create_window)(
            title.as_ptr(),
            SDL_WINDOWPOS_CENTERED,
            SDL_WINDOWPOS_CENTERED,
            win_w,
            win_h,
            SDL_WINDOW_SHOWN | SDL_WINDOW_RESIZABLE | highdpi,
        )
    };
    if window.is_null() {
        console::fatal(&format!("SDL_CreateWindow failed: {}", sdl.last_error()));
    }

    let mut renderer = unsafe {
        (sdl.create_renderer)(
            window,
            -1,
            SDL_RENDERER_ACCELERATED | SDL_RENDERER_PRESENTVSYNC,
        )
    };
    if renderer.is_null() {
        renderer = unsafe { (sdl.create_renderer)(window, -1, SDL_RENDERER_SOFTWARE) };
    }
    if renderer.is_null() {
        console::fatal(&format!("SDL_CreateRenderer failed: {}", sdl.last_error()));
    }
    unsafe {
        (sdl.render_set_logical_size)(renderer, FB_W as c_int, FB_H as c_int);
    }

    let texture = unsafe {
        (sdl.create_texture)(
            renderer,
            SDL_PIXELFORMAT_ABGR8888,
            SDL_TEXTUREACCESS_STREAMING,
            FB_W as c_int,
            FB_H as c_int,
        )
    };
    if texture.is_null() {
        console::fatal(&format!("SDL_CreateTexture failed: {}", sdl.last_error()));
    }

    // Open all connected GameControllers AND raw fallback Joysticks (never skipped by power/vol keys!)
    let mut opened_controllers: Vec<*mut c_void> = Vec::new();
    let mut opened_joysticks: Vec<*mut c_void> = Vec::new();
    let mut controller_ids: HashSet<i32> = HashSet::new();
    let mut swapped_ab_ids: HashSet<i32> = HashSet::new();
    unsafe {
        let count = (sdl.num_joysticks)();
        for idx in 0..count {
            if (sdl.is_game_controller)(idx) != 0 {
                let gc = (sdl.game_controller_open)(idx);
                if !gc.is_null() {
                    opened_controllers.push(gc);
                }
            }
            let joy = (sdl.joystick_open)(idx);
            if !joy.is_null() {
                let id = (sdl.joystick_instance_id)(joy);
                if (sdl.is_game_controller)(idx) != 0 {
                    controller_ids.insert(id);
                }
                let name_ptr = (sdl.joystick_name)(joy);
                let jname = if name_ptr.is_null() {
                    "unknown".to_string()
                } else {
                    CStr::from_ptr(name_ptr).to_string_lossy().into_owned()
                };
                eprintln!("[input] opened joystick #{idx} (id={id}): {jname}");
                if has_swapped_ab(&jname) {
                    swapped_ab_ids.insert(id);
                }
                opened_joysticks.push(joy);
            }
        }
    }

    // Initialize shared audio state & UI-owned project mirror (Arc-shared WAVs = zero audio lock during UI render!)
    let mut ui_project = project.clone();
    let shared = Arc::new(Mutex::new(SharedState {
        project,
        engine: AudioEngine::new(SAMPLE_RATE),
        last_buffer: (Instant::now(), 0),
        device_delay: Duration::ZERO, // set from the settings below
    }));

    ui.forced_audio = forced_audio();
    let audio_buf_samples = ui.forced_audio[0].unwrap_or(ui.settings.audio_buffer);

    let desired = SDL_AudioSpec {
        freq: SAMPLE_RATE as c_int,
        format: AUDIO_F32LSB,
        channels: 2,
        samples: audio_buf_samples,
        callback: Some(audio_callback),
        userdata: Arc::as_ptr(&shared) as *mut c_void,
        ..Default::default()
    };
    let driver = sdl.audio_driver();
    alsa::listen(&driver);
    let mut obtained = SDL_AudioSpec::default();
    let audio_dev = unsafe {
        (sdl.open_audio_device)(std::ptr::null(), 0, &desired, &mut obtained, 0)
    };
    if audio_dev == 0 {
        eprintln!(
            "[audio] warning: SDL_OpenAudioDevice failed ({}); continuing silent",
            sdl.last_error()
        );
    } else {
        eprintln!(
            "[audio] {driver}, {} Hz, {}-frame buffers ({:.1} ms)",
            obtained.freq,
            obtained.samples,
            obtained.samples as f32 * 1000.0 / obtained.freq.max(1) as f32
        );
        unsafe { (sdl.pause_audio_device)(audio_dev, 0) };
    }

    ui.set_song_file(file);
    {
        let g = shared.lock().unwrap();
        ui.sys_stats.roller_ram_kb = g.engine.roller_mem_bytes() / 1024;
    }
    let (bpct, bstat) = read_linux_battery();
    ui.sys_stats.battery_pct = bpct;
    ui.sys_stats.battery_status = bstat;
    let session_start = Instant::now();
    let mut last_bat_poll = Instant::now();

    let mut autosave = Autosave::new();
    if Autosave::exists() {
        ui.offer_recovery();
    }
    match opened {
        Ok(report) => ui.song_opened(&report),
        Err((file, why)) => ui.notify_cant_open(&file, &why),
    }
    let mut export: Option<ExportJob> = None;
    let mut repeat = DpadRepeat::default();
    let mut last_frame = Instant::now();
    ui.pad_hints = !opened_controllers.is_empty() || !opened_joysticks.is_empty();

    let mut fb = Framebuffer::new();
    let mut ev = SDL_Event::default();
    let mut running = true;
    let mut prev_hat: u8 = 0;
    let mut pacer = Pacer::default();
    let mut on_screen = OnScreen::default();
    let mut shown_at = Instant::now();
    let mut draw_at = shown_at;
    let mut frame_count: u32 = 0;
    let mut load_peak = PeakHold::new();
    let mut dev: Option<DevMonitor> = None;
    let mut logged_dropouts = 0;
    let mut ab_swapped = ui.settings.swap_ab;
    let mut delay = None;
    let mut last_load_log = Instant::now();
    let mut logged_totals = AUDIO_LOAD.totals();

    while running {
        // A pad has to be on time, so the wait between frames is spent checking the buttons
        loop {
            while unsafe { (sdl.poll_event)(&mut ev) } != 0 {
                match ev.event_type() {
                    SDL_QUIT => running = false,
                    // Uncovered, resized or back from sleep: what was on the screen may be gone
                    SDL_WINDOWEVENT | SDL_RENDER_TARGETS_RESET | SDL_RENDER_DEVICE_RESET => on_screen.lost(),
                    SDL_KEYDOWN | SDL_KEYUP => {
                        let down = ev.event_type() == SDL_KEYDOWN;
                        let sc = ev.key_scancode();
                        if down && sc == SCANCODE_ESCAPE {
                            let action = ui.escape();
                            apply_ui_action(
                                action, &mut ui_project, &shared, &mut ui,
                                &mut export, &mut running,
                            );
                            continue;
                        }
                        // Allow key repeat on D-pad movement, suppress repeat on toggles/modifiers
                        let is_repeat = ev.key_repeat() != 0;
                        if let Some(btn) = map_scancode(sc) {
                            let allow_repeat = matches!(
                                btn,
                                Button::Up | Button::Down | Button::Left | Button::Right
                            );
                            ui.pad_hints = false;
                            if !is_repeat || (allow_repeat && ui.allows_repeat()) {
                                dispatch_button(btn, down, &mut ui, &mut ui_project, &shared, &mut export, &mut running);
                            }
                        }
                    }
                    SDL_CONTROLLERBUTTONDOWN | SDL_CONTROLLERBUTTONUP => {
                        let down = ev.event_type() == SDL_CONTROLLERBUTTONDOWN;
                        let raw = ev.joy_button();
                        let swapped = swapped_ab_ids.contains(&ev.joy_which()) != ab_swapped;
                        ui.xbox_pad = !swapped;
                        let raw = if swapped { swap_ab(raw) } else { raw };
                        if let Some(btn) = map_controller_button(raw) {
                            ui.pad_hints = true;
                            repeat.on_button(btn, down, now_ms(session_start));
                            dispatch_button(btn, down, &mut ui, &mut ui_project, &shared, &mut export, &mut running);
                        }
                    }
                    SDL_JOYBUTTONDOWN | SDL_JOYBUTTONUP => {
                        // Only handle raw joystick events if not already mapped via SDL_GameController
                        if !controller_ids.contains(&ev.joy_which()) {
                            let down = ev.event_type() == SDL_JOYBUTTONDOWN;
                            let btn = match map_raw_joy_button(ev.joy_button()) {
                                Some(Button::Edit) if ab_swapped => Some(Button::Opt),
                                Some(Button::Opt) if ab_swapped => Some(Button::Edit),
                                btn => btn,
                            };
                            if let Some(btn) = btn {
                                ui.pad_hints = true;
                            repeat.on_button(btn, down, now_ms(session_start));
                            dispatch_button(btn, down, &mut ui, &mut ui_project, &shared, &mut export, &mut running);
                            }
                        }
                    }
                    SDL_JOYHATMOTION => {
                        if !controller_ids.contains(&ev.joy_which()) {
                            let (_hat, val) = ev.joy_hat();
                            let dirs = [
                                (SDL_HAT_UP, Button::Up),
                                (SDL_HAT_DOWN, Button::Down),
                                (SDL_HAT_LEFT, Button::Left),
                                (SDL_HAT_RIGHT, Button::Right),
                            ];
                            for (bit, btn) in dirs {
                                let was = (prev_hat & bit) != 0;
                                let now = (val & bit) != 0;
                                if was != now {
                                    ui.pad_hints = true;
                                    repeat.on_button(btn, now, now_ms(session_start));
                                    dispatch_button(btn, now, &mut ui, &mut ui_project, &shared, &mut export, &mut running);
                                }
                            }
                            prev_hat = val;
                        }
                    }
                    _ => {}
                }
            }
            if !running || Instant::now() >= draw_at {
                break;
            }
            unsafe { (sdl.delay)(INPUT_POLL_MS) };
        }

        if let Some(btn) = repeat.poll(now_ms(session_start)) {
            if ui.allows_repeat() {
                dispatch_button(btn, true, &mut ui, &mut ui_project, &shared, &mut export, &mut running);
            }
        }

        let frame_ms = last_frame.elapsed().as_secs_f32() * 1000.0;
        let dt_ms = last_frame.elapsed().as_millis().min(100) as u32;
        last_frame = Instant::now();
        let action = ui.tick_frame(dt_ms);
        apply_ui_action(
            action, &mut ui_project, &shared, &mut ui, &mut export, &mut running,
        );

        if ui.poll_search(&mut ui_project) {
            hand_over(&shared, ui_project.clone(), |_, _| {});
        }
        if let Some(job) = &mut export {
            if job.poll(&mut ui) {
                export = None;
            }
        }
        autosave.tick(&mut ui, &ui_project);
        if let Some(settings) = &mut settings {
            settings.save_if_changed(&ui);
        }
        repeat.speed = ui.settings.key_repeat;
        if !ui.held.edit && !ui.held.opt {
            ab_swapped = ui.settings.swap_ab; // or a held button would be let go as the other one
        }
        if delay != Some(device_delay(&ui)) {
            delay = Some(device_delay(&ui));
            shared.lock().unwrap().device_delay = device_delay(&ui);
        }

        ui.sys_stats.session_secs = session_start.elapsed().as_secs();
        let recent = AUDIO_LOAD.take_recent();
        if let Some((avg, peak)) = recent {
            ui.sys_stats.audio_load = Some((avg, load_peak.update(peak)));
            ui.sys_stats.audio_overruns = AUDIO_LOAD.totals().overruns;
        }
        if last_load_log.elapsed().as_secs() >= LOAD_LOG_SECS {
            let now = AUDIO_LOAD.totals();
            if now.callbacks > logged_totals.callbacks {
                let dropouts = alsa::dropouts().unwrap_or(0);
                let new = dropouts - logged_dropouts;
                eprintln!("[load] last {}s: {}, {new} dropouts", LOAD_LOG_SECS, now.since(&logged_totals).summary());
                logged_dropouts = dropouts;
            }
            logged_totals = now;
            last_load_log = Instant::now();
        }
        if last_bat_poll.elapsed().as_secs() >= 5 {
            let (bpct, bstat) = read_linux_battery();
            ui.sys_stats.battery_pct = bpct;
            ui.sys_stats.battery_status = bstat;
            last_bat_poll = Instant::now();
        }

        if ui.dev_overlay != dev.is_some() {
            dev = ui.dev_overlay.then(|| DevMonitor::new(&AUDIO_LOAD));
        }

        // Take a ~1-microsecond telemetry snapshot, then render the entire UI completely unlocked!
        let (play_mode, heads, peaks, ducked, scope) = {
            let mut g = shared.lock().unwrap();
            g.engine.profile(ui.dev_overlay);
            if let Some(dev) = &mut dev {
                dev.read_engine(&mut g.engine);
            }
            (
                g.engine.sequencer.mode,
                g.engine.playheads(),
                g.engine.track_peaks,
                g.engine.ducked(),
                g.engine.scope,
            )
        };
        ui.ducked = ducked;
        ui.sys_stats.dev = dev.as_mut().zip(recent).map(|(d, recent)| d.update(&AUDIO_LOAD, recent, frame_ms, &heads));
        ui.render(&mut fb, &ui_project, play_mode, &heads, &peaks, &scope);

        // Most of the time nothing has moved, and then there's no need to wake the graphics chip
        if on_screen.replace(&fb.pixels, Instant::now()) {
            unsafe {
                (sdl.update_texture)(
                    texture,
                    std::ptr::null(),
                    fb.pixels.as_ptr() as *const c_void,
                    (FB_W * 4) as c_int,
                );
                (sdl.set_render_draw_color)(renderer, 0, 0, 0, 255);
                (sdl.render_clear)(renderer);
                (sdl.render_copy)(renderer, texture, std::ptr::null(), std::ptr::null());
                let showing = Instant::now();
                (sdl.render_present)(renderer);
                let ms = |d: Duration| d.as_secs_f32() * 1000.0;
                pacer.shown(ms(showing.elapsed()), ms(shown_at.elapsed()));
                shown_at = Instant::now();
            }
        } else {
            shown_at = Instant::now();
        }
        draw_at = shown_at + Duration::from_secs_f32(pacer.wait() / 1000.0);

        frame_count += 1;
        if let Some(limit) = max_frames {
            if frame_count >= limit {
                running = false;
            }
        }
    }

    // The window can close without asking, so keep unsaved work for the next launch.
    if ui.dirty {
        autosave.write(&mut ui, &ui_project);
    }
    if let Some(job) = export {
        job.cancel();
        job.join();
    }

    // Clean shutdown
    unsafe {
        if audio_dev != 0 {
            (sdl.close_audio_device)(audio_dev);
            eprintln!("[load] whole session: {}, {} dropouts", AUDIO_LOAD.totals().summary(), alsa::dropouts().unwrap_or(0));
        }
        for gc in opened_controllers {
            (sdl.game_controller_close)(gc);
        }
        for j in opened_joysticks {
            (sdl.joystick_close)(j);
        }
        (sdl.destroy_texture)(texture);
        (sdl.destroy_renderer)(renderer);
        (sdl.destroy_window)(window);
        (sdl.quit)();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domtracker_core::io::load_project;

    #[test]
    fn trimui_face_buttons_follow_their_labels() {
        assert!(has_swapped_ab("TRIMUI Brick Controller"));
        assert!(!has_swapped_ab("Xbox 360 Controller"));

        // The Brick's A is where an Xbox pad has B
        assert!(matches!(map_controller_button(swap_ab(CTRL_B)), Some(Button::Edit)));
        assert!(matches!(map_controller_button(swap_ab(CTRL_A)), Some(Button::Opt)));
        assert_eq!(swap_ab(CTRL_START), CTRL_START);
    }

    #[test]
    fn saving_counts_project_time_once() {
        let _turn = SAVING.lock().unwrap_or_else(|e| e.into_inner());
        let mut project = Project { name: "PLAYTIMETEST".into(), playtime_secs: 100, ..Project::default() };
        let file = PathBuf::from(format!("{}.dtr", project.name));
        let shared = Mutex::new(SharedState {
            project: project.clone(),
            engine: AudioEngine::new(SAMPLE_RATE),
            last_buffer: (Instant::now(), 0),
            device_delay: Duration::ZERO,
        });
        let (mut ui, mut export, mut running) = (UiState::default(), None, true);
        ui.set_song_file(SongFile::new(&file, &project.name));
        let mut run = |ui: &mut UiState, project: &mut Project, action| {
            apply_ui_action(action, project, &shared, ui, &mut export, &mut running)
        };

        let mut saved = Vec::new();
        for session_secs in [60, 60, 70] {
            ui.sys_stats.session_secs = session_secs;
            run(&mut ui, &mut project, UiAction::SaveProject);
            let on_disk = load_project(&file).map(|p| p.playtime_secs).ok();
            saved.push((on_disk, ui.sys_stats.project_secs(&project)));
        }
        let _ = std::fs::remove_file(&file);
        assert_eq!(saved, [(Some(160), 160), (Some(160), 160), (Some(170), 170)]);

        // Another song starts from its own time
        run(&mut ui, &mut project, UiAction::NewBlankProject);
        assert_eq!(ui.sys_stats.project_secs(&project), 0);
        ui.sys_stats.session_secs = 75;
        assert_eq!(ui.sys_stats.project_secs(&project), 5);
    }

    /// Tests that save or open songs take turns, as they share the autosave in the working folder.
    static SAVING: Mutex<()> = Mutex::new(());

    /// The app without its window.
    struct App {
        project: Project,
        shared: Mutex<SharedState>,
        ui: UiState,
        export: Option<ExportJob>,
        running: bool,
    }

    impl App {
        fn new() -> Self {
            let project = Project { name: "OPEN_SONG".into(), ..Project::default() };
            let shared = Mutex::new(SharedState {
                project: project.clone(),
                engine: AudioEngine::new(SAMPLE_RATE),
                last_buffer: (Instant::now(), 0),
                device_delay: Duration::ZERO,
            });
            Self { project, shared, ui: UiState::default(), export: None, running: true }
        }

        fn run(&mut self, action: UiAction) {
            apply_ui_action(
                action, &mut self.project, &self.shared, &mut self.ui, &mut self.export, &mut self.running,
            );
        }

        /// With the songs in a new folder.
        fn in_folder(name: &str) -> (Self, PathBuf) {
            let dir = std::env::temp_dir().join(format!("domtracker_app_{name}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut app = Self::new();
            app.ui.settings.songs_dir = dir.to_string_lossy().into_owned();
            (app, dir)
        }

        /// A change to the song, as made with the buttons.
        fn edit(&mut self, bpm: f32) {
            let before = self.project.clone();
            self.project.bpm = bpm;
            self.ui.record_change(before, &self.project);
        }

        fn open(&mut self, path: &std::path::Path) {
            self.run(UiAction::LoadProjectFile { path: path.to_path_buf() });
        }

        fn tap(&mut self, btn: Button) {
            for down in [true, false] {
                dispatch_button(
                    btn, down, &mut self.ui, &mut self.project, &self.shared, &mut self.export, &mut self.running,
                );
            }
        }

        fn hold_edit(&mut self) {
            self.ui.set_button(Button::Edit, true, &mut self.project);
            let action = self.ui.tick_frame(1000);
            self.run(action);
            self.ui.set_button(Button::Edit, false, &mut self.project);
        }

        fn title(&self) -> &str {
            self.ui.confirm.as_ref().map_or("", |c| c.title)
        }
    }

    const SAVE_NEWER: &str = "SAVE IN THIS OLDER VERSION?";

    /// A song from a newer version in the songs folder. Gives its file and what's in it.
    fn newer_song(name: &str) -> (PathBuf, String) {
        let (file, text) = (PathBuf::from(format!("{name}.dtr")), format!("DOMTRACKER 99\nNAME {name}\nNEWTHING 1\n"));
        std::fs::write(&file, &text).unwrap();
        (file, text)
    }

    #[test]
    fn every_way_of_saving_a_newer_song_asks_first() {
        let _turn = SAVING.lock().unwrap_or_else(|e| e.into_inner());
        let (file, text) = newer_song("NEWERTEST");
        let other = PathBuf::from("NEWERTEST_X.dtr");
        save_project(&Project { name: "OTHER".into(), ..Project::default() }, &other).unwrap();
        let unchanged = || std::fs::read_to_string(&file).unwrap() == text;
        let (mut app, dir) = App::in_folder("newer");
        let bundle = dir.join("NEWERTEST_bundle");
        app.open(&file);
        assert_eq!((app.title(), app.project.name.as_str()), ("SONG FROM A NEWER VERSION", "NEWERTEST"));
        app.tap(Button::Edit);
        assert_eq!(app.title(), "");

        // SAVE, and saving before quitting or loading another
        app.run(UiAction::SaveProject);
        assert_eq!(app.title(), SAVE_NEWER);
        app.tap(Button::Opt);
        app.ui.dirty = true;
        let action = app.ui.escape();
        app.run(action);
        app.tap(Button::Alt);
        assert_eq!(app.title(), SAVE_NEWER);
        app.tap(Button::Opt);
        app.run(UiAction::SaveThen(Box::new(UiAction::LoadProjectFile { path: other.clone() })));
        assert_eq!(app.title(), SAVE_NEWER);
        app.tap(Button::Opt);
        assert!(app.running && unchanged() && app.project.name == "NEWERTEST");

        // Approving a bundle doesn't approve saving
        app.run(UiAction::BundleProject);
        assert!(app.title() == SAVE_NEWER && !bundle.exists());
        app.hold_edit();
        app.tap(Button::Edit);
        assert!(bundle.join("NEWERTEST.dtr").exists());
        app.run(UiAction::SaveProject);
        assert_eq!(app.title(), SAVE_NEWER);
        app.tap(Button::Opt);

        // An autosave remembers, and then there's the question about replacing the file too
        app.ui.dirty = true;
        Autosave::new().write(&mut app.ui, &app.project);
        let mut app = App::new();
        app.ui.offer_recovery();
        app.tap(Button::Edit);
        assert_eq!((app.title(), app.project.name.as_str()), ("SONG FROM A NEWER VERSION", "NEWERTEST"));
        app.tap(Button::Edit);
        app.run(UiAction::SaveProject);
        assert_eq!(app.title(), SAVE_NEWER);
        app.hold_edit();
        assert!(app.title() == "REPLACE EXISTING SONG?" && unchanged());
        app.hold_edit();
        assert_eq!(app.title(), "");
        assert!(std::fs::read_to_string(&file).unwrap().starts_with("DOMTRACKER 1\n"));

        // Once is enough
        app.run(UiAction::SaveProject);
        assert!(app.title().is_empty() && !app.ui.dirty);
        app.ui.dirty = true;
        app.run(UiAction::SaveThen(Box::new(UiAction::Quit)));
        assert!(!app.running);

        for f in [&file, &other] {
            std::fs::remove_file(f).unwrap();
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_newer_song_can_be_saved_as_a_copy() {
        let _turn = SAVING.lock().unwrap_or_else(|e| e.into_inner());
        let (file, text) = newer_song("LONG_NAME_12");
        let mut app = App::new();
        app.open(&file);
        app.tap(Button::Edit);
        app.edit(99.0);

        app.run(UiAction::SaveThen(Box::new(UiAction::Quit)));
        app.tap(Button::Alt);
        let copy = PathBuf::from("LONG_NAME__2.dtr");
        let saved = open_song(&copy).unwrap().0;
        assert_eq!((saved.name.as_str(), saved.bpm), ("LONG_NAME__2", 99.0));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text, "the original is untouched");
        assert!(!app.running && same_file(&app.ui.song_file.path, &copy));

        // Undoing can't lead back to the original's file
        for btn in [Button::Alt, Button::Edit] {
            app.ui.set_button(btn, true, &mut app.project);
        }
        assert_ne!(app.project.bpm, 99.0);
        assert_eq!(app.project.name, "LONG_NAME__2");
        assert_eq!(copy_name("LONG_NAME_12", Path::new("")), "LONG_NAME__3");
        for f in [file, copy] {
            std::fs::remove_file(f).unwrap();
        }
    }

    #[test]
    fn a_file_that_isnt_a_song_leaves_the_open_one_alone() {
        let _turn = SAVING.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("domtracker_notasong_{}.dtr", std::process::id()));
        std::fs::write(&file, "NAME X\nBPM 90\n").unwrap();
        let mut app = App::new();
        app.ui.set_song_file(SongFile::new(Path::new("OPEN_SONG.dtr"), "OPEN_SONG"));
        app.ui.dirty = true;
        app.open(&file);
        assert!(app.project.name == "OPEN_SONG" && app.ui.song_file.path.ends_with("OPEN_SONG.dtr"));
        assert!(app.ui.dirty && app.ui.status_msg.contains("NOT A DOMTRACKER SONG"));
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn opening_and_bundling_say_which_samples_are_missing() {
        let _turn = SAVING.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("domtracker_app_missing_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("samples")).unwrap();
        write_wav_stereo_i16(&dir.join("samples/near.wav"), SAMPLE_RATE, &[0.5; 64]).unwrap();
        let file = dir.join("song.dtr");
        let song = |second: &str| {
            format!("DOMTRACKER 99\nNAME MISSINGTEST\nIN 00 3{0}\nSP 00 /old/near.wav\nIN 01 3{0}\nSP 01 /old/{second}\n", " 0".repeat(18))
        };
        std::fs::write(&file, song("gone.wav")).unwrap();
        let mut app = App::new();
        app.open(&file);
        assert_eq!(app.title(), "SONG FROM A NEWER VERSION");
        app.tap(Button::Edit);
        assert_eq!(app.title(), "SAMPLES ARE MISSING");
        assert!(app.ui.dirty, "one was beside the song, and its place has to be saved");
        assert!(app.project.instruments[0].sample_slot.is_some());
        assert!(app.shared.lock().unwrap().project.instruments[0].sample_slot.is_some());
        assert!(app.project.instruments[1].missing_sample().is_some_and(|p| p.ends_with("gone.wav")));
        app.tap(Button::Opt);

        app.ui.settings.songs_dir = dir.to_string_lossy().into_owned();
        app.run(UiAction::BundleProject);
        app.hold_edit();
        app.tap(Button::Edit);
        assert_eq!(app.title(), "BUNDLE IS INCOMPLETE");

        // An autosave still waiting for an answer is never replaced, even if the song opened with it changed
        std::fs::write(&file, song("near.wav")).unwrap();
        let mut app = App::new();
        std::fs::write(AUTOSAVE_FILE, "DOMTRACKER 1\nNAME KEPT\n").unwrap();
        app.ui.offer_recovery();
        app.ui.song_opened(&open_song(&file).unwrap().1);
        assert!(app.ui.dirty);
        Autosave::new().write(&mut app.ui, &app.project);
        app.tap(Button::Edit);
        assert_eq!(app.project.name, "KEPT");
        assert_eq!(app.title(), "", "what there was to say about the other song is gone");
        Autosave::remove();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_song_in_a_folder_is_saved_back_to_it_and_nowhere_else() {
        let _turn = SAVING.lock().unwrap_or_else(|e| e.into_inner());
        let (mut app, dir) = App::in_folder("back");
        app.project = create_demo_project(SAMPLE_RATE);
        app.project.name = "SONG".into();
        app.run(UiAction::BundleProject);
        app.tap(Button::Edit);
        let file = dir.join("SONG_bundle/SONG.dtr");
        assert!(file.is_file() && app.ui.save_as.is_none() && !app.ui.song_file.exists());

        app.open(&file);
        app.edit(99.0);
        app.run(UiAction::SaveProject);
        assert!(app.title().is_empty() && !app.ui.dirty);
        assert_eq!(load_project(&file).unwrap().bpm, 99.0);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no second copy");
        // It can still be moved with its samples
        std::fs::rename(dir.join("SONG_bundle"), dir.join("MOVED")).unwrap();
        let moved = dir.join("MOVED/SONG.dtr");
        assert!(std::fs::read_to_string(&moved).unwrap().contains(" samples/"));
        assert!(open_song(&moved).unwrap().1 == LoadReport::default());

        // With a new name, it goes beside the old one, and asks if something's there
        app.open(&moved);
        app.project.name = "OTHER".into();
        std::fs::write(dir.join("MOVED/OTHER.dtr"), "MINE").unwrap();
        app.run(UiAction::SaveProject);
        assert_eq!(app.title(), "REPLACE EXISTING SONG?");
        app.tap(Button::Opt);
        assert_eq!(std::fs::read_to_string(dir.join("MOVED/OTHER.dtr")).unwrap(), "MINE");
        app.run(UiAction::SaveProject);
        app.hold_edit();
        assert_eq!(load_project(&dir.join("MOVED/OTHER.dtr")).unwrap().name, "OTHER");
        assert!(moved.is_file() && app.ui.song_file.path.ends_with("OTHER.dtr"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn saving_a_new_song_before_quitting_asks_where() {
        let _turn = SAVING.lock().unwrap_or_else(|e| e.into_inner());
        let (mut app, dir) = App::in_folder("where");
        app.ui.settings.songs_dir = dir.join("songs").to_string_lossy().into_owned();
        app.edit(99.0);
        let action = app.ui.escape();
        app.run(action);
        app.tap(Button::Alt);
        assert!(app.running && app.ui.save_as.is_some());
        // Leaving the panel doesn't quit
        app.tap(Button::Opt);
        assert!(app.running && app.ui.dirty && app.ui.save_as.is_none());
        let action = app.ui.escape();
        app.run(action);
        app.tap(Button::Alt);
        app.tap(Button::Down);
        app.tap(Button::Edit);
        assert!(!app.running && !app.ui.dirty);
        // The folder is made when it's needed, and the song is the one to open next time
        let file = dir.join("songs/OPEN_SONG.dtr");
        assert!(file.is_file() && app.ui.settings.last_song == file.to_string_lossy());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_as_keeps_the_old_file_and_moves_to_the_new_one() {
        let _turn = SAVING.lock().unwrap_or_else(|e| e.into_inner());
        let (mut app, dir) = App::in_folder("saveas");
        let save_as = |name: &str| UiAction::SaveAs {
            path: dir.join("live").join(format!("{name}.dtr")),
            name: name.into(),
            next: Box::new(UiAction::None),
        };
        app.run(save_as("ONE"));
        app.edit(99.0);
        app.run(save_as("TWO"));
        let bpm = |name: &str| load_project(&dir.join("live").join(name)).unwrap().bpm;
        assert_eq!((bpm("ONE.dtr") == 99.0, bpm("TWO.dtr"), app.project.name.as_str()), (false, 99.0, "TWO"));
        // Undoing what came before doesn't bring back the old name, or SAVE would go to the old file
        for btn in [Button::Alt, Button::Edit] {
            app.ui.set_button(btn, true, &mut app.project);
        }
        for btn in [Button::Edit, Button::Alt] {
            app.ui.set_button(btn, false, &mut app.project);
        }
        assert_eq!(app.ui.save_target(&app.project), Some(dir.join("live/TWO.dtr")));
        app.run(save_as("ONE"));
        assert_eq!(app.title(), "REPLACE EXISTING SONG?");
        app.tap(Button::Opt);

        // One that can't be written leaves the song as it was
        std::fs::write(dir.join("file"), "").unwrap();
        app.ui.dirty = true;
        app.run(UiAction::SaveAs { path: dir.join("file/X.dtr"), name: "X".into(), next: Box::new(UiAction::Quit) });
        assert!(app.ui.status_msg.starts_with("SAVE ERR") && app.running && app.ui.dirty && app.project.name == "TWO");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn recovered_songs_remember_their_file_and_ask_before_replacing_it() {
        let _turn = SAVING.lock().unwrap_or_else(|e| e.into_inner());
        let (mut app, dir) = App::in_folder("recover");
        let file = dir.join("SONG.dtr");
        save_project(&Project { name: "SONG".into(), ..Project::default() }, &file).unwrap();
        // Recovered, or opened later from the backup
        for backup in [false, true] {
            app.open(&file);
            app.edit(99.0);
            app.ui.settings.autosave_secs = 0;
            let mut autosave = Autosave::new();
            autosave.tick(&mut app.ui, &app.project);
            assert!(!Autosave::exists());
            autosave.write(&mut app.ui, &app.project);
            let mut next = App::new();
            next.ui.offer_recovery();
            if backup {
                next.tap(Button::Opt);
                next.open(Path::new(AUTOSAVE_BACKUP));
                std::fs::remove_file(AUTOSAVE_BACKUP).unwrap();
            } else {
                next.tap(Button::Edit);
            }
            assert!(next.ui.dirty && next.project.bpm == 99.0);
            assert_eq!(next.ui.save_target(&next.project), Some(file.clone()));
            next.run(UiAction::SaveProject);
            assert_eq!(next.title(), "REPLACE EXISTING SONG?");
            next.hold_edit();
            assert!(!next.ui.dirty);
            next.ui.dirty = true;
            next.run(UiAction::SaveProject);
            assert!(next.title().is_empty(), "once is enough");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn exports_go_beside_the_song() {
        let (mut app, dir) = App::in_folder("export");
        assert_eq!(export_base(&app.ui, &app.project).unwrap(), dir.join("OPEN_SONG"));
        app.ui.set_song_file(SongFile::new(&dir.join("set/A.dtr"), "A"));
        app.project = create_demo_project(SAMPLE_RATE);
        app.project.name = "A".into();
        for mode in [RenderMode::StereoMix, RenderMode::Stems] {
            app.run(UiAction::RenderExport { mode, bars: Some(1) });
            let mut job = app.export.take().unwrap();
            while !job.poll(&mut app.ui) {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        assert!(dir.join("set/A_mix.wav").is_file() && dir.join("set/A_stems").is_dir(), "{}", app.ui.status_msg);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_instrument_goes_to_another_song_even_if_its_wav_has_moved() {
        let _turn = SAVING.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("domtracker_app_inst_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("moved")).unwrap();
        write_wav_stereo_i16(&dir.join("hit.wav"), SAMPLE_RATE, &[0.5; 64]).unwrap();
        let file = dir.join("instruments/HIT.dti");

        // Edit on SAVE writes it, and then asks before replacing it
        let mut app = App::new();
        app.run(UiAction::LoadWav { instrument: 2, path: dir.join("hit.wav") });
        app.project.instruments[2].name = "HIT".into();
        app.ui.instruments_dir = dir.join("instruments");
        (app.ui.screen, app.ui.inst_id, app.ui.inst_page) = (Screen::Instrument, 2, InstPage::File(2));
        app.tap(Button::Edit);
        assert!(file.is_file(), "{}", app.ui.status_msg);
        app.project.instruments[2].volume = 0x42;
        app.tap(Button::Edit);
        assert_eq!(app.title(), "REPLACE EXISTING INSTRUMENT?");
        app.hold_edit();
        assert!(app.title().is_empty());
        app.ui.inst_page = InstPage::File(3);
        app.tap(Button::Edit);
        assert!(dir.join("instruments/HIT_bundle/samples/hit.wav").is_file(), "{}", app.ui.status_msg);
        std::fs::remove_dir_all(dir.join("instruments/HIT_bundle")).unwrap();

        // Its WAV moves, and the instrument is loaded into a new song, where it can be found again
        std::fs::rename(dir.join("hit.wav"), dir.join("moved/HIT.WAV")).unwrap();
        let mut app = App::new();
        let (patch, problem) = domtracker_core::patch::load_instrument(&file).unwrap();
        assert!(problem.is_some());
        app.project.put_patch(5, patch);
        assert_eq!(app.project.instruments[5].volume, 0x42);
        let missing = relink::missing_samples(&app.project);
        assert_eq!((missing.len(), missing[0].instrument), (1, 5));
        let found = relink::search(&missing, &dir, relink::Limits::SEARCH, &mut |_| true).found;
        assert_eq!(relink::relink(&mut app.project, found), 1);
        assert!(app.project.instruments[5].sample_slot.is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
