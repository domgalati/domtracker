//! Reading songs from other trackers. A parser per format gives a common `Module`, and `convert`
//! turns that into a DomTracker song.

pub mod convert;
mod flow;
pub mod layout;
pub mod module;
mod protracker;

use std::path::{Path, PathBuf};
use std::{fmt, fs, io};

use crate::io::bundle_project;
use convert::Report;

pub use module::Module;

/// Why a file can't be imported, worded for the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    NotAModule,
    CutShort,
    Silent,
    /// The file couldn't be read, or the new song written.
    File(String),
    Damaged(&'static str),
    /// Everything the song has too much of.
    TooBig(Vec<Excess>),
}

/// Something a song needs more of than DomTracker has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Excess {
    pub what: &'static str,
    pub needed: usize,
    pub limit: usize,
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImportError::NotAModule => write!(f, "NOT A MOD FILE"),
            ImportError::CutShort => write!(f, "PART OF THIS FILE IS MISSING"),
            ImportError::Silent => write!(f, "THIS SONG HAS NO NOTES"),
            ImportError::File(e) => write!(f, "{e}"),
            ImportError::Damaged(what) => write!(f, "THIS FILE IS DAMAGED: {what}"),
            ImportError::TooBig(all) => {
                for (i, e) in all.iter().enumerate() {
                    let sep = if i > 0 { ", " } else { "" };
                    write!(f, "{sep}USES {} {}, MAX IS {}", e.needed, e.what, e.limit)?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for ImportError {}

impl From<io::Error> for ImportError {
    fn from(e: io::Error) -> Self {
        ImportError::File(e.to_string())
    }
}

/// Bigger than any real module, so opening the wrong file can't fill a handheld's memory.
const MAX_FILE: u64 = 16 << 20;

/// The report saved beside an imported song.
pub const REPORT_FILE: &str = "IMPORT.txt";

/// Whether a file's name says it's a module: `song.mod`, or `mod.song` as on the Amiga.
pub fn is_module_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".mod") || name.starts_with("mod.")
}

/// Converts a module into a new folder in `parent`, holding the song, its samples and a report.
/// Gives the path of the song. A folder that's already there is never touched.
pub fn import_file(path: &Path, parent: &Path) -> Result<(PathBuf, Report), ImportError> {
    if fs::metadata(path)?.len() > MAX_FILE {
        return Err(ImportError::NotAModule);
    }
    let module = read(&fs::read(path)?)?;
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    let lower = file.to_ascii_lowercase();
    let stem = if lower.ends_with(".mod") {
        &file[..file.len() - 4]
    } else if lower.starts_with("mod.") {
        &file[4..]
    } else {
        &file
    };
    let (project, report) = convert::convert(&module, stem)?;

    let dir = new_folder(parent, &project.name)?;
    let written = bundle_project(&project, &dir)
        .and_then(|song| fs::write(dir.join(REPORT_FILE), report.text(&file)).map(|_| song));
    match written {
        Ok(song) => Ok((song, report)),
        Err(e) => {
            // Made just now, so everything in it is ours
            let _ = fs::remove_dir_all(&dir);
            Err(e.into())
        }
    }
}

/// Makes a folder called `name`, or `name_2` and so on if that's taken.
fn new_folder(parent: &Path, name: &str) -> io::Result<PathBuf> {
    let mut n = 1;
    loop {
        let dir = parent.join(if n == 1 { name.to_string() } else { format!("{name}_{n}") });
        match fs::create_dir(&dir) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && n < 1000 => n += 1,
            made => return made.map(|_| dir),
        }
    }
}

/// Reads a module, telling its format from its contents.
pub fn read(bytes: &[u8]) -> Result<Module, ImportError> {
    protracker::read(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::load_project;

    /// A small `.mod` with a note on each of `used` channels.
    fn file(channels: usize, used: usize) -> Vec<u8> {
        let mut f = vec![0u8; 1084];
        f[..9].copy_from_slice(b"NEW  SONG");
        f[42..50].copy_from_slice(&[0, 32, 3, 48, 0, 8, 0, 16]);
        f[950] = 1;
        f[1080..1084].copy_from_slice(format!("{channels:02}CH").as_bytes());
        for i in 0..64 * channels {
            // C-2 with sample 1, and a break on row 9
            let break_here = i == 9 * channels;
            f.extend(match i {
                _ if i < used => [1, 0xAC, 0x10, 0],
                _ if break_here => [0, 0, 0x0D, 0],
                _ => [0; 4],
            });
        }
        f.extend((0..64).map(|i| (i * 4) as u8));
        f
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("domtracker_import_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn an_import_makes_a_folder_that_loads_as_the_same_song() {
        let dir = folder("loads");
        let path = dir.join("tune.mod");
        fs::write(&path, file(4, 2)).unwrap();
        let (song, report) = import_file(&path, &dir).unwrap();
        assert_eq!(song, dir.join("NEW_SONG").join("NEW_SONG.dtr"));
        let text = fs::read_to_string(dir.join("NEW_SONG").join(REPORT_FILE)).unwrap();
        assert!(text.starts_with("NEW_SONG was imported from tune.mod"), "{text}");
        assert_eq!(report.tracks, 2);

        let (made, _) = convert::convert(&read(&file(4, 2)).unwrap(), "").unwrap();
        let p = load_project(&song).unwrap();
        assert_eq!((p.name.as_str(), p.bpm), ("NEW_SONG", 125.0));
        assert!(p.phrases == made.phrases && p.chains == made.chains && p.song == made.song);
        assert!(p.grooves == made.grooves);
        assert_eq!(p.mixer, made.mixer);
        for i in 0..1 {
            let (a, b) = (&p.instruments[i], &made.instruments[i]);
            assert_eq!((a.fine_tune, a.volume, a.pan), (b.fine_tune, b.volume, b.pan));
            assert_eq!((a.loop_start, a.loop_end), (16, 48));
            let sample = &p.samples[a.sample_slot.unwrap() as usize];
            assert_eq!((sample.sample_rate, sample.frames()), (8287, 64));
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_import_never_touches_what_is_already_there() {
        let dir = folder("again");
        let path = dir.join("MOD.tune");
        fs::write(&path, file(4, 1)).unwrap();
        fs::create_dir(dir.join("NEW_SONG")).unwrap();
        fs::write(dir.join("NEW_SONG").join("NEW_SONG.dtr"), "MINE").unwrap();
        for n in ["NEW_SONG_2", "NEW_SONG_3"] {
            assert_eq!(import_file(&path, &dir).unwrap().0, dir.join(n).join("NEW_SONG.dtr"));
        }
        assert_eq!(fs::read_to_string(dir.join("NEW_SONG").join("NEW_SONG.dtr")).unwrap(), "MINE");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_song_that_cannot_be_imported_leaves_no_files() {
        let dir = folder("refused");
        let path = dir.join("big.mod");
        for (bytes, want) in [
            (file(12, 12), "USES 12 CHANNELS, MAX IS 8"),
            (file(4, 0), "THIS SONG HAS NO NOTES"),
            (b"RIFF".to_vec(), &ImportError::NotAModule.to_string()),
        ] {
            fs::write(&path, bytes).unwrap();
            assert_eq!(import_file(&path, &dir).unwrap_err().to_string(), want);
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        }
        assert!(matches!(import_file(&dir.join("gone.mod"), &dir), Err(ImportError::File(_))));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn modules_are_known_by_name() {
        for (name, is) in [("a.mod", true), ("A.MOD", true), ("mod.tune", true), ("a.model", false), ("a.dtr", false)] {
            assert_eq!(is_module_name(name), is, "{name}");
        }
    }
}
