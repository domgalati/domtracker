//! Finds samples that a song can't: their WAVs have moved since it was saved.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::{fs, io};

use crate::io::{load_project_report, load_wav, LoadReport};
use crate::model::{Instrument, InstrumentKind, Project, SampleBuffer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhyMissing {
    NotFound,
    /// The file is there, but isn't a WAV that can be read.
    Unreadable,
}

/// An instrument whose WAV couldn't be loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingSample {
    pub instrument: u8,
    pub path: String,
    pub why: WhyMissing,
}

impl MissingSample {
    pub fn file_name(&self) -> &str {
        file_name(&self.path)
    }
}

impl Instrument {
    /// The path of this sampler's WAV, if it has one that couldn't be loaded.
    pub fn missing_sample(&self) -> Option<&str> {
        let missing = self.kind == InstrumentKind::Sampler && self.sample_slot.is_none();
        self.sample_path.as_deref().filter(|_| missing)
    }
}

/// The parts of a path, last first. The song may have been saved on another system, so both slashes
/// count.
fn parts(path: &str) -> impl Iterator<Item = &str> {
    path.rsplit(['/', '\\']).filter(|p| !p.is_empty())
}

pub fn file_name(path: &str) -> &str {
    parts(path).next().unwrap_or(path)
}

/// Every sampler that is silent because its WAV couldn't be loaded.
pub fn missing_samples(project: &Project) -> Vec<MissingSample> {
    let missing = |(i, inst): (usize, &Instrument)| {
        let path = inst.missing_sample()?.to_string();
        let why = if Path::new(&path).is_file() { WhyMissing::Unreadable } else { WhyMissing::NotFound };
        Some(MissingSample { instrument: i as u8, path, why })
    };
    project.instruments.iter().enumerate().filter_map(missing).collect()
}

/// How far to look before giving up.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Levels of folders below the first.
    pub depth: usize,
    /// Files and folders in all.
    pub entries: usize,
}

impl Limits {
    /// Enough for a big sample collection, without reading a whole disk.
    pub const SEARCH: Limits = Limits { depth: 12, entries: 50_000 };
    /// Only the folder itself, as this is done while the song opens.
    const NEARBY: Limits = Limits { depth: 0, entries: 5_000 };
}

/// A missing sample that turned up.
#[derive(Debug)]
pub struct Found {
    /// The path in the song, which doesn't work any more.
    pub old: String,
    pub path: PathBuf,
    pub sample: SampleBuffer,
}

#[derive(Debug, Default)]
pub struct SearchResult {
    pub found: Vec<Found>,
    /// There was more to look through than the limits allow.
    pub cut_short: bool,
}

/// Looks in `folder` and the folders in it for WAVs named like the missing ones. If several are, the one
/// whose folders match best is used: `909/KICK.WAV` rather than `808/KICK.WAV`.
///
/// `going` is told how many files have been seen, and stops the search by returning false.
pub fn search(missing: &[MissingSample], folder: &Path, limits: Limits, going: &mut dyn FnMut(usize) -> bool) -> SearchResult {
    let mut result = SearchResult::default();
    // Instruments may share a WAV, so each path is looked for once
    let mut wanted: Vec<(&str, Vec<PathBuf>)> = Vec::new();
    for m in missing {
        if wanted.iter().all(|(path, _)| *path != m.path) {
            wanted.push((&m.path, Vec::new()));
        }
    }
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, (path, _)) in wanted.iter().enumerate() {
        by_name.entry(file_name(path).to_lowercase()).or_default().push(i);
    }

    let mut seen = 0;
    let mut folders = VecDeque::from([(folder.to_path_buf(), 0)]);
    'search: while let Some((dir, depth)) = folders.pop_front() {
        if !going(seen) {
            return SearchResult::default();
        }
        let here = if dir.as_os_str().is_empty() { Path::new(".") } else { &dir };
        let Ok(entries) = fs::read_dir(here) else { continue };
        for entry in entries.flatten() {
            if seen >= limits.entries {
                result.cut_short = true;
                break 'search;
            }
            seen += 1;
            if seen % 64 == 0 && !going(seen) {
                return SearchResult::default();
            }
            let name = entry.file_name();
            let Ok(kind) = entry.file_type() else { continue };
            // A link to a folder isn't a folder here, so going round in circles is impossible
            if kind.is_dir() {
                if name.to_string_lossy().starts_with('.') || limits.depth == 0 {
                    continue;
                }
                if depth < limits.depth {
                    folders.push_back((dir.join(name), depth + 1));
                } else {
                    result.cut_short = true;
                }
            } else if let Some(which) = by_name.get(&name.to_string_lossy().to_lowercase()) {
                for &i in which {
                    wanted[i].1.push(dir.join(&name));
                }
            }
        }
    }

    for (old, mut places) in wanted {
        // Folders are listed in any order, so ties go by name to always give the same answer
        places.sort_by_cached_key(|p| (std::cmp::Reverse(parts_in_common(old, p)), p.components().count(), p.clone()));
        for path in places {
            if !going(seen) {
                return SearchResult::default();
            }
            if let Ok(sample) = load_wav(&path) {
                result.found.push(Found { old: old.to_string(), path, sample });
                break;
            }
        }
    }
    result
}

/// How many parts two paths share, counted from the end.
fn parts_in_common(old: &str, path: &Path) -> usize {
    let path = path.to_string_lossy();
    parts(old).zip(parts(&path)).take_while(|(a, b)| a.to_lowercase() == b.to_lowercase()).count()
}

/// Gives instruments the samples that were found, and leaves the rest of their settings alone.
/// Returns how many instruments got one.
pub fn relink(project: &mut Project, found: Vec<Found>) -> usize {
    let mut count = 0;
    for Found { old, path, sample } in found {
        let lost = |i: &Instrument| i.missing_sample() == Some(&old);
        if !project.instruments.iter().any(lost) {
            continue;
        }
        let name = sample.name.clone();
        let slot = project.add_sample(sample);
        for inst in project.instruments.iter_mut().filter(|i| lost(i)) {
            inst.sample_slot = Some(slot);
            inst.sample_name = name.clone();
            inst.sample_path = Some(path.to_string_lossy().into_owned());
            count += 1;
        }
    }
    count
}

/// Loads a song, and looks for samples that aren't where it says in its `samples` folder and beside it.
pub fn open_song(path: &Path) -> io::Result<(Project, LoadReport)> {
    let (mut project, mut report) = load_project_report(path)?;
    let dir = path.parent().unwrap_or(Path::new(""));
    for folder in [dir.join("samples"), dir.to_path_buf()] {
        if report.missing.is_empty() {
            break;
        }
        let found = search(&report.missing, &folder, Limits::NEARBY, &mut |_| true).found;
        report.relinked += relink(&mut project, found);
        report.missing = missing_samples(&project);
    }
    Ok((project, report))
}

/// A search on its own thread, as a handheld's SD card can take a while. Dropping it stops it.
#[derive(Debug)]
pub struct SampleSearch {
    result: mpsc::Receiver<SearchResult>,
    seen: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
}

impl SampleSearch {
    pub fn start(missing: Vec<MissingSample>, folder: PathBuf) -> Self {
        let (tx, result) = mpsc::channel();
        let job = Self { result, seen: Default::default(), stop: Default::default() };
        let (seen, stop) = (job.seen.clone(), job.stop.clone());
        std::thread::spawn(move || {
            let mut going = |n| {
                seen.store(n, Ordering::Relaxed);
                !stop.load(Ordering::Relaxed)
            };
            let _ = tx.send(search(&missing, &folder, Limits::SEARCH, &mut going));
        });
        job
    }

    /// How many files and folders it has looked at so far.
    pub fn seen(&self) -> usize {
        self.seen.load(Ordering::Relaxed)
    }

    /// The result, once it's done.
    pub fn poll(&self) -> Option<SearchResult> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(SearchResult::default()),
        }
    }
}

impl Drop for SampleSearch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{load_project, save_autosave, save_project, write_wav_stereo_i16, FORMAT_VERSION};

    /// A new folder, removed when the test ends.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("domtracker_{name}_{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        /// Writes a WAV of `frames` frames, so tests can tell which one was loaded.
        fn wav(&self, name: &str, frames: usize) -> String {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            write_wav_stereo_i16(&path, 44100, &vec![0.5; frames * 2]).unwrap();
            path.to_string_lossy().into_owned()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn song(paths: &[&str]) -> Project {
        let mut p = Project::default();
        for (inst, path) in p.instruments.iter_mut().zip(paths) {
            inst.kind = InstrumentKind::Sampler;
            inst.sample_path = Some(path.to_string());
        }
        p
    }

    fn all(folder: &Path, missing: &[MissingSample]) -> SearchResult {
        search(missing, folder, Limits::SEARCH, &mut |_| true)
    }

    #[test]
    fn missing_samples_are_reported_and_keep_their_paths() {
        let dir = Folder::new("missing");
        let good = dir.wav("good.wav", 10);
        let bad = dir.0.join("bad.wav").to_string_lossy().into_owned();
        fs::write(&bad, "not a wav, but long enough to look like it could be one").unwrap();
        let gone = dir.0.join("gone.wav").to_string_lossy().into_owned();
        let mut p = song(&[&good, &bad, &gone, &gone]);
        p.instruments[3].kind = InstrumentKind::Analog; // doesn't play it, so nothing to warn about
        let file = dir.0.join("song.dtr");
        save_project(&p, &file).unwrap();

        let (loaded, report) = load_project_report(&file).unwrap();
        let missing = |instrument, path: &String, why| MissingSample { instrument, path: path.clone(), why };
        assert_eq!(report.missing, [missing(1, &bad, WhyMissing::Unreadable), missing(2, &gone, WhyMissing::NotFound)]);
        assert_eq!((report.newer_version, report.relinked), (None, 0));

        save_project(&loaded, &file).unwrap();
        let again = load_project(&file).unwrap();
        let paths: Vec<_> = again.instruments[..4].iter().map(|i| i.sample_path.clone().unwrap()).collect();
        assert_eq!(paths, [good, bad, gone.clone(), gone]);
    }

    #[test]
    fn broken_wavs_are_errors_rather_than_silence_or_a_crash() {
        let dir = Folder::new("broken_wavs");
        let wav = PathBuf::from(dir.wav("a.wav", 10));
        let whole = fs::read(&wav).unwrap();
        for len in 0..whole.len() {
            fs::write(&wav, &whole[..len]).unwrap();
            let _ = load_wav(&wav);
        }
        // The format at the very end, cut short
        let mut late = whole[..12].to_vec();
        late.extend(b"junk\x18\0\0\0");
        late.extend([0; 24]);
        late.extend(b"fmt \x10\0\0\0\x01\0");
        fs::write(&wav, late).unwrap();
        assert!(load_wav(&wav).is_err());
        // Compressed
        let mut adpcm = whole;
        adpcm[20] = 2;
        fs::write(&wav, adpcm).unwrap();
        assert!(load_wav(&wav).is_err());
    }

    #[test]
    fn relinking_fills_matches_and_keeps_settings() {
        let dir = Folder::new("relink");
        dir.wav("808/kick.wav", 8);
        dir.wav("deep/er/909/Kick.WAV", 9);
        dir.wav("loop.wav", 7);
        let mut p = song(&["C:\\packs\\909\\KICK.wav", "/old/loop.wav", "/old/loop.wav", "/old/gone.wav"]);
        p.instruments[1].slice_starts = vec![0x1000, 0x2000];
        (p.instruments[1].slices, p.instruments[1].loop_start, p.instruments[1].name) = (2, 0x100, "BREAK".into());
        let before = p.clone();

        let result = all(&dir.0, &missing_samples(&p));
        assert!(!result.cut_short);
        assert_eq!(relink(&mut p, result.found), 3);
        let frames = |i: usize| p.samples[p.instruments[i].sample_slot.unwrap() as usize].frames();
        assert_eq!((frames(0), frames(1), frames(2)), (9, 7, 7), "the kick from the folder that matches");
        assert_eq!(p.samples.len(), 2, "instruments share a sample");
        assert_eq!(p.instruments[1].sample_path, Some(dir.0.join("loop.wav").to_string_lossy().into_owned()));
        let still: Vec<u8> = missing_samples(&p).iter().map(|m| m.instrument).collect();
        assert_eq!(still, [3]);
        assert_eq!(p.instruments[3], before.instruments[3]);

        // Only the sample changed
        let inst = &mut p.instruments[1];
        (inst.sample_slot, inst.sample_name) = (None, String::new());
        inst.sample_path = before.instruments[1].sample_path.clone();
        assert_eq!(p.instruments[1], before.instruments[1]);
    }

    #[test]
    fn a_file_that_cant_be_read_isnt_a_match() {
        let dir = Folder::new("unreadable_match");
        dir.wav("other/a.wav", 5);
        fs::create_dir_all(dir.0.join("kit")).unwrap();
        fs::write(dir.0.join("kit/a.wav"), "junk").unwrap();
        let found = all(&dir.0, &missing_samples(&song(&["/x/kit/a.wav"]))).found;
        assert_eq!((found.len(), found[0].sample.frames()), (1, 5));
    }

    #[test]
    fn searches_are_bounded() {
        let dir = Folder::new("bounded");
        dir.wav("1/2/3/a.wav", 5);
        for i in 0..20 {
            fs::write(dir.0.join(format!("{i}.txt")), "").unwrap();
        }
        let missing = missing_samples(&song(&["/x/a.wav"]));
        let look = |depth, entries| {
            let result = search(&missing, &dir.0, Limits { depth, entries }, &mut |_| true);
            (result.found.len(), result.cut_short)
        };
        assert_eq!(look(3, 100), (1, false));
        assert_eq!(look(2, 100), (0, true));
        assert_eq!(look(3, 10), (0, true));
        let stopped = search(&missing, &dir.0, Limits::SEARCH, &mut |_| false);
        assert!(stopped.found.is_empty());

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&dir.0, dir.0.join("1/2/3/round")).unwrap();
            let mut most = 0;
            search(&missing, &dir.0, Limits::SEARCH, &mut |n| {
                most = n;
                true
            });
            assert_eq!(most, 25, "the link isn't followed");
        }
    }

    #[test]
    fn a_search_runs_in_the_background() {
        let dir = Folder::new("background");
        dir.wav("sub/a.wav", 5);
        let search = SampleSearch::start(missing_samples(&song(&["/x/a.wav"])), dir.0.clone());
        let started = std::time::Instant::now();
        let result = loop {
            if let Some(result) = search.poll() {
                break result;
            }
            assert!(started.elapsed().as_secs() < 20, "the search never ended");
            std::thread::sleep(std::time::Duration::from_millis(2));
        };
        assert_eq!((result.found.len(), search.seen()), (1, 2));
    }

    #[test]
    fn samples_beside_the_song_are_found_as_it_opens() {
        let dir = Folder::new("nearby");
        dir.wav("samples/A.WAV", 4);
        dir.wav("b.wav", 5);
        dir.wav("other/c.wav", 6);
        let file = dir.0.join("song.dtr");
        save_project(&song(&["/pc/a.wav", "/pc/b.wav", "/pc/c.wav"]), &file).unwrap();
        let (p, report) = open_song(&file).unwrap();
        assert_eq!((report.relinked, p.samples.len()), (2, 2));
        assert_eq!(report.missing.iter().map(|m| m.file_name()).collect::<Vec<_>>(), ["c.wav"]);
    }

    #[test]
    fn newer_songs_say_so_and_other_files_are_refused() {
        let dir = Folder::new("versions");
        let file = dir.0.join("song.dtr");
        let newer = |text: &str| {
            fs::write(&file, text).unwrap();
            load_project_report(&file).map(|(p, report)| (p.name, report.newer_version))
        };
        let next = FORMAT_VERSION + 1;
        assert_eq!(newer(&format!("DOMTRACKER {FORMAT_VERSION}\nNAME A\n")).unwrap(), ("A".into(), None));
        assert_eq!(newer(&format!("DOMTRACKER {next}\nNAME A\nXYZ 1 2\n")).unwrap(), ("A".into(), Some(next)));
        for junk in ["", "hello", "DOMTRACKER", "DOMTRACKER X", "NAME A\nDOMTRACKER 1"] {
            assert_eq!(newer(junk).unwrap_err().to_string(), "NOT A DOMTRACKER SONG", "{junk}");
        }
        fs::write(&file, [0xFF, 0xFE, 0x00]).unwrap();
        assert_eq!(load_project(&file).unwrap_err().to_string(), "NOT A DOMTRACKER SONG");

        // An autosave remembers, and a real save doesn't
        let home = dir.0.join("my songs").join("A.dtr");
        save_autosave(&Project::default(), &file, Some(next), Some(&home)).unwrap();
        assert!(fs::read_to_string(&file).unwrap().contains("\nHOME my songs/A.dtr\n"));
        let report = load_project_report(&file).unwrap().1;
        assert_eq!((report.newer_version, report.home), (Some(next), Some(home)));
        save_project(&Project::default(), &file).unwrap();
        let report = load_project_report(&file).unwrap().1;
        assert_eq!((report.newer_version, report.home), (None, None));
    }

    #[test]
    fn a_song_and_its_samples_can_be_moved_together_after_saving() {
        let dir = Folder::new("together");
        let (songs, wavs) = (dir.0.join("set/songs"), dir.0.join("set/samples"));
        fs::create_dir_all(songs.join("samples")).unwrap();
        fs::create_dir_all(&wavs).unwrap();
        let mut p = Project::default();
        let places = [songs.join("samples/a.wav"), wavs.join("b.wav"), dir.0.join("c.wav")];
        for (i, wav) in places.iter().enumerate() {
            write_wav_stereo_i16(wav, 44100, &[0.1 * (i + 1) as f32; 64]).unwrap();
            p.instruments[i].set_kind(InstrumentKind::Sampler);
            p.instruments[i].sample_path = Some(wav.to_string_lossy().into_owned());
        }
        save_project(&p, &songs.join("A.dtr")).unwrap();
        let text = fs::read_to_string(songs.join("A.dtr")).unwrap();
        assert!(text.contains("SP 00 samples/a.wav\n") && text.contains("SP 01 ../samples/b.wav\n"), "{text}");
        fs::rename(dir.0.join("set"), dir.0.join("moved")).unwrap();
        let (p, report) = load_project_report(&dir.0.join("moved/songs/A.dtr")).unwrap();
        assert!(report.missing.is_empty(), "the one further away keeps its full path: {report:?}");
        assert!(p.instruments[..3].iter().all(|i| i.sample_slot.is_some()));
        // Worked out in full, without any `..` in it
        let wav = dir.0.join("moved").join("samples").join("b.wav");
        assert_eq!(p.instruments[1].sample_path.as_deref(), wav.to_str());
    }
}
