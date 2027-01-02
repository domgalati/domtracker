//! Instruments on their own: finding unused slots, carrying one to another slot or song, and
//! instrument files.

use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::{fs, path};

use crate::fx::{FxCmd, FxSlot};
use crate::io::{
    load_wav, read_instrument_line, write_instrument, write_table, write_text, write_wav_stereo_i16, DEMO_BREAK_NAME,
};
use crate::relink;
use crate::model::{Instrument, InstrumentKind, Project, SampleBuffer, Table, EMPTY_U8};

/// Ends the name of an instrument file.
pub const INSTRUMENT_EXT: &str = "dti";
const HEADER: &str = "DOMTRACKER-INSTRUMENT";
const VERSION: u32 = 1;

/// An instrument and what it needs to play anywhere: its sample and its table.
#[derive(Debug, Clone)]
pub struct Patch {
    pub inst: Instrument,
    pub sample: Option<SampleBuffer>,
    /// Gets a number of its own where it's put. Without one, the instrument's `default_table` stays as it is.
    pub table: Option<Table>,
}

fn uses_table(fx: &[FxSlot], table: u8) -> bool {
    fx.iter().any(|f| f.cmd == FxCmd::Tbl && f.val == table)
}

impl Project {
    /// Whether anything starts this table, leaving out the instrument in slot `except`.
    fn table_is_used(&self, table: u8, except: Option<usize>) -> bool {
        self.instruments.iter().enumerate().any(|(i, inst)| Some(i) != except && inst.default_table == table)
            || self.phrases.iter().flat_map(|p| &p.rows).any(|r| uses_table(&r.fx, table))
            || self.tables.iter().flat_map(|t| &t.rows).any(|r| uses_table(&r.fx, table))
    }

    /// An empty table that nothing uses yet.
    pub fn next_unused_table(&self) -> Option<u8> {
        (0..self.tables.len()).find(|&t| self.tables[t].is_empty() && !self.table_is_used(t as u8, None)).map(|t| t as u8)
    }

    /// A slot that nobody has touched and no phrase plays. No command chooses an instrument, or that
    /// would count too.
    pub fn next_unused_instrument(&self) -> Option<u8> {
        let mut used = vec![false; self.instruments.len()];
        for row in self.phrases.iter().flat_map(|p| &p.rows) {
            if let Some(used) = used.get_mut(row.instrument as usize) {
                *used = true;
            }
        }
        let empty = Instrument::default();
        (0..used.len()).find(|&i| !used[i] && self.instruments[i] == empty).map(|i| i as u8)
    }

    /// The slot of this sample, which is added unless the song has the same sound already.
    pub fn add_sample(&mut self, sample: SampleBuffer) -> u16 {
        let same = |s: &SampleBuffer| {
            s.sample_rate == sample.sample_rate && (Arc::ptr_eq(&s.data, &sample.data) || s.data == sample.data)
        };
        let slot = self.samples.iter().position(same).unwrap_or_else(|| {
            self.samples.push(sample);
            self.samples.len() - 1
        });
        slot as u16
    }

    /// A copy of an instrument with its sample and table.
    pub fn take_patch(&self, id: usize) -> Patch {
        let inst = self.instruments[id].clone();
        Patch {
            sample: inst.sample_slot.and_then(|s| self.samples.get(s as usize)).cloned(),
            table: self.tables.get(inst.default_table as usize).cloned(),
            inst,
        }
    }

    /// Replaces an instrument. The patch's table goes in an unused one, so no other instrument
    /// changes, or in the one it's already in if only this slot uses that. Returns false if there was
    /// no room for the table, which is then left out.
    pub fn put_patch(&mut self, id: usize, patch: Patch) -> bool {
        let Patch { mut inst, sample, table } = patch;
        inst.sample_slot = sample.map(|s| self.add_sample(s));
        let mut fits = true;
        if let Some(mut table) = table {
            let was = inst.default_table;
            // Only its own number means anything here. The app never puts TBL in a table, but a file could
            let stray = |f: &FxSlot| f.cmd == FxCmd::Tbl && f.val != was && f.val != EMPTY_U8;
            table.rows.iter_mut().flat_map(|r| &mut r.fx).filter(|f| stray(f)).for_each(|f| *f = FxSlot::EMPTY);
            let moved = |to: u8| {
                let mut table = table.clone();
                let own = |f: &&mut FxSlot| f.cmd == FxCmd::Tbl && f.val == was;
                table.rows.iter_mut().flat_map(|r| &mut r.fx).filter(own).for_each(|f| f.val = to);
                table
            };
            let free = |p: &Self, t: u8| !p.table_is_used(t, Some(id));
            let all = 0..self.tables.len() as u8;
            let to = all
                .clone()
                .find(|&t| self.tables[t as usize] == moved(t) && free(self, t))
                .or_else(|| all.clone().find(|&t| self.tables[t as usize].is_empty() && free(self, t)));
            fits = to.is_some();
            if let Some(to) = to {
                self.tables[to as usize] = moved(to);
            }
            inst.default_table = to.unwrap_or(EMPTY_U8);
        }
        self.instruments[id] = inst;
        fits
    }
}

/// A file name for something with this name, without an extension.
pub fn safe_file_name(name: &str) -> String {
    let ok = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let s: String = name.trim().chars().map(|c| if ok(c) { c } else { '_' }).collect();
    if s.is_empty() { "UNNAMED".to_string() } else { s }
}

/// The full path, with any `..` worked out.
pub fn full_path(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path::absolute(p).unwrap_or_else(|_| p.to_path_buf()).components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// How a file in `dir` refers to another, such as a WAV. One in `dir` or the folder around it is found
/// from there, so the whole folder can be moved. So is any other if both are in the folder DomTracker
/// runs from. The rest keep their full path.
pub fn path_from(dir: &Path, file: &Path) -> String {
    let home = std::env::current_dir().ok().filter(|d| d.parent().is_some());
    path_from_home(dir, file, home.as_deref())
}

fn path_from_home(dir: &Path, file: &Path, home: Option<&Path>) -> String {
    let (dir, full) = (full_path(dir), full_path(file));
    for (up, from) in dir.ancestors().enumerate() {
        // Further up than that, they have nothing to do with each other
        if up > 1 && !home.is_some_and(|home| from.starts_with(home)) {
            break;
        }
        if let Ok(rest) = full.strip_prefix(from) {
            let rest: Vec<_> = rest.components().map(|c| c.as_os_str().to_string_lossy()).collect();
            return "../".repeat(up) + &rest.join("/");
        }
    }
    // One from another kind of computer is kept as it was written
    if file.has_root() { file } else { &full }.to_string_lossy().into_owned()
}

/// Saves an instrument and its table to a file of its own, in the same lines as a song. It refers to
/// its WAV rather than holding a copy, unless the sample isn't in any file: then that's written beside it.
pub fn save_instrument(project: &Project, id: usize, path: &Path) -> io::Result<()> {
    let Patch { mut inst, sample, table } = project.take_patch(id);
    let dir = path.parent().unwrap_or(Path::new(""));
    if !dir.as_os_str().is_empty() {
        fs::create_dir_all(dir)?;
    }
    if inst.kind != InstrumentKind::Sampler {
        // One it had before its type was changed
        (inst.sample_slot, inst.sample_path) = (None, None);
        inst.sample_name.clear();
    }
    let on_disk = inst.sample_path.as_ref().is_some_and(|p| Path::new(p).is_file());
    let built_in = inst.sample_path.is_none() && inst.sample_name == DEMO_BREAK_NAME;
    match sample.filter(|_| inst.sample_slot.is_some() && !on_disk && !built_in) {
        Some(sample) => {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let names = (1..).map(|n| if n == 1 { format!("{stem}.wav") } else { format!("{stem}-{n}.wav") });
            let name = names.into_iter().find(|n| !dir.join(n).exists()).unwrap_or_default();
            write_wav_stereo_i16(&dir.join(&name), sample.sample_rate, &sample.data)?;
            inst.sample_path = Some(name);
        }
        None => inst.sample_path = inst.sample_path.map(|p| path_from(dir, Path::new(&p))),
    }

    write_patch(path, &inst, table)
}

/// Saves an instrument as `save_instrument` does, with a copy of its WAV in a `samples` folder beside it,
/// so that the folder it's in can go anywhere.
pub fn bundle_instrument(project: &Project, id: usize, path: &Path) -> io::Result<()> {
    let Patch { mut inst, sample, table } = project.take_patch(id);
    let old = inst.sample_path.take();
    let Some(sample) = sample.filter(|_| inst.kind == InstrumentKind::Sampler) else {
        let why = old.map_or("IT HAS NO SAMPLE".to_string(), |p| format!("{} IS MISSING", relink::file_name(&p)));
        return Err(io::Error::new(io::ErrorKind::NotFound, why));
    };
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let name = old.as_deref().map_or(format!("{stem}.wav"), |p| relink::file_name(p).to_string());
    let samples = path.parent().unwrap_or(Path::new("")).join("samples");
    fs::create_dir_all(&samples)?;
    let to = samples.join(&name);
    match old.as_deref().map(Path::new).filter(|p| p.is_file()) {
        // Copying a file onto itself would empty it
        Some(from) if to.exists() && fs::canonicalize(from)? == fs::canonicalize(&to)? => {}
        Some(from) => {
            fs::copy(from, &to)?;
        }
        None => write_wav_stereo_i16(&to, sample.sample_rate, &sample.data)?,
    }
    inst.sample_path = Some(format!("samples/{name}"));
    write_patch(path, &inst, table)
}

fn write_patch(path: &Path, inst: &Instrument, table: Option<Table>) -> io::Result<()> {
    let mut out = format!("{HEADER} {VERSION}\n");
    if let Some(table) = table {
        write_table(&mut out, inst.default_table as usize, &table);
    }
    write_instrument(&mut out, 0, inst);
    write_text(path, &out)
}

/// Reads an instrument file. If its WAV can't be loaded, the rest still is, with a message about that.
pub fn load_instrument(path: &Path) -> io::Result<(Patch, Option<String>)> {
    let bad = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why);
    let text = String::from_utf8(fs::read(path)?).map_err(|_| bad("NOT AN INSTRUMENT FILE"))?;
    let mut lines = text.lines();
    let version = lines.next().and_then(|l| l.strip_prefix(HEADER)).and_then(|v| v.trim().parse::<u32>().ok());
    match version {
        None => return Err(bad("NOT AN INSTRUMENT FILE")),
        Some(v) if v > VERSION => return Err(bad("MADE BY A NEWER DOMTRACKER")),
        _ => {}
    }

    let mut p = Project::default();
    let mut problem = None;
    for line in lines {
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.first() {
            None => {}
            Some(&"SP") => {
                let wav = line.get(6..).unwrap_or("").trim();
                if wav.is_empty() {
                    continue;
                }
                let wav = full_path(&path.parent().unwrap_or(Path::new("")).join(wav));
                match load_wav(&wav) {
                    Ok(sample) => {
                        p.instruments[0].sample_name = sample.name.clone();
                        p.instruments[0].sample_slot = Some(p.add_sample(sample));
                    }
                    Err(e) => {
                        let name = wav.file_name().unwrap_or_default().to_string_lossy();
                        let missing = e.kind() == io::ErrorKind::NotFound;
                        problem = Some(format!("{name} {}", if missing { "IS MISSING" } else { "IS DAMAGED" }));
                    }
                }
                // Kept even if it's missing, so saving the song doesn't forget it
                p.instruments[0].sample_path = Some(wav.to_string_lossy().into_owned());
            }
            _ => read_instrument_line(&mut p, &parts),
        }
    }
    if p.instruments[0].kind == InstrumentKind::None {
        return Err(bad("NO INSTRUMENT IN THIS FILE"));
    }
    Ok((p.take_patch(0), problem))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{load_project, make_demo_breakbeat, save_project};
    use crate::model::*;

    /// A folder for one test, emptied first.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("domtracker_patch_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Every setting away from its default. Naming them all means a new one has to be added here.
    fn changed(kind: InstrumentKind) -> Instrument {
        let sampler = kind == InstrumentKind::Sampler;
        let shape = SliceShape { stop: true, reverse: true, volume: 0xC0, pitch: -24, fade: 0x20 };
        Instrument {
            name: "MY SOUND".into(),
            kind,
            shape: 2,
            timbre: 1,
            color: 2,
            harmonic: 3,
            oscs: [Osc { wave: OscWave::Noise, level: 4, tune: -5, fine: 6 }; 3],
            fm: [7, 8],
            damp: 9,
            position: 10,
            sample_slot: sampler.then_some(0),
            sample_name: if sampler { "HIT".into() } else { String::new() },
            sample_path: None,
            play_mode: SamplePlayMode::PingPong,
            beat_sync: BeatSyncMode::Repitch,
            sync_lines: 300,
            sample_start: 11,
            loop_start: 12,
            loop_end: 90,
            slices: 2,
            slice_starts: vec![0, 50],
            slice_shapes: vec![SliceShape::default(), shape],
            base_note: 48,
            transpose: -13,
            transpose_enabled: false,
            fine_tune: 14,
            env_attack: 15,
            env_hold: 17,
            env_decay: 18,
            env_sustain: 19,
            env_release: 20,
            filter_mode: FilterMode::LpHp,
            cutoff: 21,
            resonance: 22,
            volume: 23,
            pan: 24,
            chorus_send: 25,
            delay_send: 26,
            reverb_send: 27,
            default_table: 9,
            mods: [ModDest::Fm, ModDest::Pan].map(|dest| Modulator {
                kind: ModKind::LfoSquare,
                dest,
                amount: -28,
                rate: 29,
                decay: 30,
                sustain: 31,
                release: 32,
            }),
        }
    }

    fn table(transpose: i8) -> Table {
        let mut t = Table::default();
        t.rows[3] = TableRow { transpose, velocity: 0x40, fx: [FxSlot::new(FxCmd::Hop, 2); FX_COLS] };
        t
    }

    fn beep(level: f32) -> SampleBuffer {
        SampleBuffer::from_mono("HIT", 22050, &[level; 100])
    }

    /// Slot 2 of an otherwise empty song: a sampler playing `samples/hit.wav` in `dir`.
    fn with_wav(dir: &Path) -> Project {
        let wav = dir.join("samples").join("hit.wav");
        fs::create_dir_all(wav.parent().unwrap()).unwrap();
        write_wav_stereo_i16(&wav, 22050, &beep(0.5).data).unwrap();
        let mut p = Project::default();
        p.samples.push(load_wav(&wav).unwrap());
        p.instruments[2] = Instrument {
            sample_path: Some(wav.to_string_lossy().into_owned()),
            ..changed(InstrumentKind::Sampler)
        };
        p.tables[9] = table(7);
        p
    }

    #[test]
    fn every_setting_of_every_kind_survives_a_file_and_a_song() {
        let dir = folder("round_trip");
        let mut p = with_wav(&dir);
        let wav = p.instruments[2].sample_path.clone();
        for kind in InstrumentKind::ALL.into_iter().filter(|&k| k != InstrumentKind::None) {
            p.instruments[2] = changed(kind);
            if kind == InstrumentKind::Sampler {
                p.instruments[2].sample_path = wav.clone();
            }
            let file = dir.join("instruments").join("a.dti");
            save_instrument(&p, 2, &file).unwrap();
            let (patch, problem) = load_instrument(&file).unwrap();
            assert_eq!((&patch.inst, problem), (&p.instruments[2], None));
            assert_eq!(patch.table, Some(table(7)));

            save_project(&p, &dir.join("a.dtr")).unwrap();
            let song = load_project(&dir.join("a.dtr")).unwrap();
            assert_eq!(song.instruments, p.instruments);
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_bundle_holds_its_own_wav_and_can_move() {
        let dir = folder("bundle");
        let mut p = with_wav(&dir);
        let wav = PathBuf::from(p.instruments[2].sample_path.clone().unwrap());
        let file = dir.join("A_bundle").join("A.dti");
        bundle_instrument(&p, 2, &file).unwrap();
        assert_eq!(p.instruments[2].sample_path.as_deref(), wav.to_str(), "the song goes on using its own");
        // Bundling one loaded from there keeps the WAV
        let (patch, _) = load_instrument(&file).unwrap();
        p.put_patch(3, patch);
        bundle_instrument(&p, 3, &file).unwrap();
        let moved = dir.join("moved");
        fs::rename(dir.join("A_bundle"), &moved).unwrap();
        fs::remove_file(&wav).unwrap();
        let (patch, problem) = load_instrument(&moved.join("A.dti")).unwrap();
        assert_eq!((problem, patch.table), (None, Some(table(7))));
        assert_eq!(patch.sample.unwrap().data, p.samples[0].data);

        // Its file is gone, but the song still has the sound. Without either, there's nothing to bundle
        bundle_instrument(&p, 2, &file).unwrap();
        assert_eq!(load_instrument(&file).unwrap().1, None);
        p.instruments[2].sample_slot = None;
        let none = dir.join("B_bundle").join("B.dti");
        assert_eq!(bundle_instrument(&p, 2, &none).unwrap_err().to_string(), "hit.wav IS MISSING");
        assert!(!none.parent().unwrap().exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unused_slots_are_empty_and_nothing_plays_them() {
        let mut p = Project::default();
        assert_eq!((p.next_unused_instrument(), p.next_unused_table()), (Some(0), Some(0)));
        p.instruments[0].kind = InstrumentKind::Analog;
        p.instruments[1].name = "LATER".into(); // turned off, but set up
        p.phrases[200].rows[15].instrument = 2;
        assert_eq!(p.next_unused_instrument(), Some(3));

        p.tables[0] = table(1);
        p.instruments[5].default_table = 1;
        p.phrases[0].rows[0].fx[2] = FxSlot::new(FxCmd::Tbl, 2);
        assert_eq!(p.next_unused_table(), Some(3));

        p.instruments.iter_mut().for_each(|i| i.kind = InstrumentKind::Rings);
        assert_eq!(p.next_unused_instrument(), None);
    }

    #[test]
    fn samplers_find_their_wav_from_another_song_and_a_moved_folder() {
        let dir = folder("wav");
        let p = with_wav(&dir);
        let file = dir.join("instruments").join("hit.dti");
        save_instrument(&p, 2, &file).unwrap();
        assert!(fs::read_to_string(&file).unwrap().contains("\nSP 00 ../samples/hit.wav\n"));

        // Loaded over and over, the song gets one copy of it
        let mut song = Project::default();
        for id in 0..3 {
            song.put_patch(id, load_instrument(&file).unwrap().0);
            assert_eq!(song.instruments[id].sample_slot, Some(0));
        }
        assert_eq!(song.samples.len(), 1);
        song.add_sample(beep(0.25));
        assert_eq!(song.samples.len(), 2, "a different sound with the same name and length");
        // So does a song that's opened with several instruments using it
        save_project(&song, &dir.join("a.dtr")).unwrap();
        assert_eq!(load_project(&dir.join("a.dtr")).unwrap().samples.len(), 1);

        let moved = folder("wav_moved");
        fs::remove_dir(&moved).unwrap();
        fs::rename(&dir, &moved).unwrap();
        let file = moved.join("instruments").join("hit.dti");
        let (patch, problem) = load_instrument(&file).unwrap();
        assert_eq!(problem, None);
        assert_eq!(patch.inst.sample_path, Some(moved.join("samples").join("hit.wav").to_string_lossy().into_owned()));

        // Anywhere else, the full path is kept
        let away = folder("wav_away");
        let mut p = with_wav(&away);
        save_instrument(&p, 2, &file).unwrap();
        let (patch, _) = load_instrument(&file).unwrap();
        assert_eq!(patch.inst.sample_path, p.instruments[2].sample_path);

        // A missing WAV is named, and the rest still loads
        fs::remove_dir_all(&away).unwrap();
        let (patch, problem) = load_instrument(&file).unwrap();
        assert_eq!(problem.as_deref(), Some("hit.wav IS MISSING"));
        assert_eq!((patch.inst.cutoff, patch.inst.sample_slot), (21, None));
        assert_eq!(patch.inst.sample_path, p.instruments[2].sample_path);
        fs::write(moved.join("samples").join("hit.wav"), "junk").unwrap();
        p.instruments[2].sample_path = Some(moved.join("samples").join("hit.wav").to_string_lossy().into_owned());
        save_instrument(&p, 2, &file).unwrap();
        assert_eq!(load_instrument(&file).unwrap().1.as_deref(), Some("hit.wav IS DAMAGED"));
        fs::remove_dir_all(&moved).unwrap();
    }

    #[test]
    fn samples_without_a_file_are_built_in_or_written_beside_the_instrument() {
        let dir = folder("no_wav");
        let file = dir.join("brk.dti");
        let mut p = Project::default();
        p.samples = vec![make_demo_breakbeat(44100), beep(0.5)];
        p.instruments[0] = Instrument {
            sample_name: DEMO_BREAK_NAME.into(),
            default_table: EMPTY_U8,
            ..changed(InstrumentKind::Sampler)
        };
        save_instrument(&p, 0, &file).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "no WAV for the built-in break");
        let (patch, problem) = load_instrument(&file).unwrap();
        assert_eq!((&patch.inst, problem), (&p.instruments[0], None));
        assert_eq!(patch.sample.unwrap().data, p.samples[0].data);

        // Never over a WAV that's already there, as a song may be using it
        fs::write(dir.join("brk.wav"), "mine").unwrap();
        (p.instruments[0].sample_slot, p.instruments[0].sample_name) = (Some(1), "HIT".into());
        save_instrument(&p, 0, &file).unwrap();
        assert_eq!(fs::read(dir.join("brk.wav")).unwrap(), b"mine");
        let (patch, _) = load_instrument(&file).unwrap();
        assert!(patch.inst.sample_path.unwrap().ends_with("brk-2.wav"));
        assert_eq!(patch.sample.unwrap().frames(), 100);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_table_comes_along_without_changing_the_songs_own() {
        let tbl = |n| FxSlot::new(FxCmd::Tbl, n);
        let mut patch = Patch { inst: changed(InstrumentKind::Analog), sample: None, table: Some(table(7)) };
        let mut p = Project::default();
        (p.tables[0], p.instruments[1].default_table) = (table(7), 0);
        p.tables[9] = table(-1);
        let before = p.clone();
        // Table 0 is the same but belongs to another instrument, so editing this one mustn't change it
        assert!(p.put_patch(4, patch.clone()));
        assert_eq!((p.instruments[4].default_table, &p.tables[1]), (1, &table(7)));
        assert_eq!((&p.tables[0], &p.tables[9]), (&before.tables[0], &before.tables[9]));
        // Loading it there again uses the same one
        assert!(p.put_patch(4, patch.clone()));
        assert_eq!(p.instruments[4].default_table, 1);
        assert!(p.tables[2].is_empty());

        // TBL follows the table to its new number. Ones to tables that stayed behind go
        patch.table.as_mut().unwrap().rows[5].fx = [tbl(9), tbl(8), tbl(0xFF)];
        assert!(p.put_patch(5, patch.clone()));
        assert_eq!(p.instruments[5].default_table, 2);
        assert_eq!(p.tables[2].rows[5].fx, [tbl(2), FxSlot::EMPTY, tbl(0xFF)]);

        // With no room, the instrument still comes
        p.tables.iter_mut().for_each(|t| t.rows[0].transpose = 1);
        let tables = p.tables.clone();
        assert!(!p.put_patch(6, patch));
        assert_eq!((p.instruments[6].default_table, p.instruments[6].cutoff), (EMPTY_U8, 21));
        assert_eq!(p.tables, tables);
    }

    #[test]
    fn files_that_are_not_instruments_are_refused() {
        let dir = folder("bad");
        let file = dir.join("a.dti");
        save_project(&Project::default(), &file).unwrap();
        let error = || load_instrument(&file).unwrap_err().to_string();
        assert_eq!(error(), "NOT AN INSTRUMENT FILE");
        for bytes in [&b""[..], b"\xFF\xFE\0", b"DOMTRACKER-INSTRUMENT", b"DOMTRACKER-INSTRUMENTS 1\n"] {
            fs::write(&file, bytes).unwrap();
            assert_eq!(error(), "NOT AN INSTRUMENT FILE");
        }
        fs::write(&file, "DOMTRACKER-INSTRUMENT 2\n").unwrap();
        assert_eq!(error(), "MADE BY A NEWER DOMTRACKER");
        fs::write(&file, "DOMTRACKER-INSTRUMENT 1\nSP\nIN 00\nIX\nTB 99\n").unwrap();
        assert_eq!(error(), "NO INSTRUMENT IN THIS FILE");
        fs::remove_dir_all(&dir).unwrap();
    }
}
