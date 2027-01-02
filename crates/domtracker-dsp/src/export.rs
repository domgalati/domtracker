//! Exports to WAV, as one mix or a file for each track, of some bars or the whole song.

use std::fs::{self, File};
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use domtracker_core::model::{Project, EMPTY_U8, TRACK_COUNT};
use domtracker_core::song_end::find_song_end;

use crate::engine::{mute_target, AudioEngine};
use crate::fx_bus::BLOCK;

/// Called with 0.0..=1.0 as an export advances. Return `false` to cancel it.
pub type ExportProgress<'a> = &'a mut dyn FnMut(f32) -> bool;

/// A song that goes on for longer than this is cut here.
pub const MAX_SONG_MINS: u32 = 20;

/// Below the last bit of a 16-bit file.
const INAUDIBLE: f32 = 1.0 / 32768.0;
/// Longer than the longest gap between two echoes, which is 2 seconds.
const QUIET_SECS: f32 = 2.1;
/// Where a tail that won't die away ends, counted from the end of the last sample, and how long it takes
/// to fade out before that.
const TAIL_SECS: f32 = 30.0;
const TAIL_FADE_SECS: f32 = 5.0;
/// Only for the progress shown, as how long it takes can't be known.
const USUAL_TAIL_SECS: f32 = 4.0;

#[derive(Debug)]
pub struct Exported {
    /// Frames in each file.
    pub frames: usize,
    pub files: Vec<PathBuf>,
    /// The song was still going after `MAX_SONG_MINS`.
    pub cut_short: bool,
}

/// What to play, before any tail.
struct Plan {
    frames: usize,
    tail: bool,
    cut_short: bool,
}

impl Plan {
    /// `bars` of 4 beats at the song's own tempo, or the whole song and its tail.
    fn new(project: &Project, bars: Option<u16>, sample_rate: u32, mins: u32, progress: ExportProgress) -> io::Result<Self> {
        if used_tracks(project).is_empty() {
            return Err(nothing("NO NOTES TO EXPORT"));
        }
        let Some(bars) = bars else {
            let most = (mins * 60 * sample_rate) as usize;
            let end = find_song_end(project, sample_rate, BLOCK, most, &mut || progress(0.0)).ok_or_else(cancelled)?;
            if end.frames == 0 {
                return Err(nothing("NO NOTES TO EXPORT FROM ROW 00"));
            }
            return Ok(Self { frames: end.frames, tail: true, cut_short: end.cut_short });
        };
        let secs = bars.clamp(1, 128) as f64 * 4.0 * 60.0 / (project.bpm.max(40.0) as f64);
        Ok(Self { frames: (secs * sample_rate as f64).round() as usize, tail: false, cut_short: false })
    }
}

fn used_tracks(project: &Project) -> Vec<usize> {
    (0..TRACK_COUNT).filter(|&t| project.song.iter().any(|row| row[t] != EMPTY_U8)).collect()
}

fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "CANCELLED")
}

fn nothing(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why)
}

fn report(progress: ExportProgress, done: f32) -> io::Result<()> {
    if progress(done) { Ok(()) } else { Err(cancelled()) }
}

/// A 16-bit stereo WAV written as it's played, since a whole song wouldn't fit in a handheld's memory.
/// It only takes its own name, and the place of any earlier file, once `keep` is called.
struct WavFile {
    file: Option<BufWriter<File>>,
    sample_rate: u32,
    path: PathBuf,
    part: PathBuf,
    kept: bool,
}

impl WavFile {
    const HEADER: usize = 44;

    fn create(path: PathBuf, sample_rate: u32) -> io::Result<Self> {
        let mut part = path.clone().into_os_string();
        part.push(".part");
        let part = PathBuf::from(part);
        let mut file = BufWriter::new(File::create(&part)?);
        let started = file.write_all(&[0; Self::HEADER]);
        let wav = Self { file: Some(file), sample_rate, path, part, kept: false };
        started.map(|_| wav)
    }

    fn write(&mut self, audio: &[f32]) -> io::Result<()> {
        let Some(file) = &mut self.file else { return Ok(()) };
        for &s in audio {
            let q = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            file.write_all(&q.to_le_bytes())?;
        }
        Ok(())
    }

    /// Ends it after `frames`, leaving out what comes later or adding silence.
    fn close(&mut self, frames: usize) -> io::Result<()> {
        let Some(mut file) = self.file.take() else { return Ok(()) };
        let data = (frames * 4) as u32;
        file.seek(SeekFrom::Start(0))?;
        file.write_all(b"RIFF")?;
        file.write_all(&(36 + data).to_le_bytes())?;
        file.write_all(b"WAVEfmt ")?;
        file.write_all(&16u32.to_le_bytes())?;
        file.write_all(&1u16.to_le_bytes())?; // PCM
        file.write_all(&2u16.to_le_bytes())?; // stereo
        file.write_all(&self.sample_rate.to_le_bytes())?;
        file.write_all(&(self.sample_rate * 4).to_le_bytes())?;
        file.write_all(&4u16.to_le_bytes())?;
        file.write_all(&16u16.to_le_bytes())?;
        file.write_all(b"data")?;
        file.write_all(&data.to_le_bytes())?;
        file.flush()?;
        file.get_ref().set_len((Self::HEADER + frames * 4) as u64)
    }

    fn keep(mut self) -> io::Result<PathBuf> {
        fs::rename(&self.part, &self.path)?;
        self.kept = true;
        Ok(std::mem::take(&mut self.path))
    }
}

impl Drop for WavFile {
    fn drop(&mut self) {
        // Windows can't delete it while it's open
        self.file = None;
        if !self.kept {
            let _ = fs::remove_file(&self.part);
        }
    }
}

/// Plays the song from the top into `out`, reporting progress several times per second of audio.
/// Returns how many frames there are until it's silent.
fn render(project: &Project, plan: &Plan, out: &mut WavFile, progress: ExportProgress) -> io::Result<usize> {
    const CHUNK_FRAMES: usize = 8192; // multiple of the engine's 64-frame sub-block
    let secs = |s: f32| (s * out.sample_rate as f32) as usize;
    let (quiet, ring, fade, usual) = (secs(QUIET_SECS), secs(TAIL_SECS), secs(TAIL_FADE_SECS), secs(USUAL_TAIL_SECS));
    let mut engine = AudioEngine::new(out.sample_rate);
    engine.start_song(project, 0);
    let mut buf = vec![0.0f32; CHUNK_FRAMES * 2];

    let song_part = plan.frames as f32 / (plan.frames + if plan.tail { usual } else { 0 }).max(1) as f32;
    let mut done = 0;
    while done < plan.frames {
        report(progress, done as f32 / plan.frames as f32 * song_part)?;
        let n = (plan.frames - done).min(CHUNK_FRAMES);
        engine.render(project, &mut buf[..n * 2]);
        out.write(&buf[..n * 2])?;
        done += n;
    }
    if !plan.tail {
        return Ok(done);
    }

    engine.finish(project);
    let (mut tail, mut heard, mut most) = (0, 0, ring);
    loop {
        // However long a sample is, it plays out. Only one slowed down enormously would get to the limit
        let samples = engine.samples_to_go(project);
        if samples {
            most = (tail + ring).min((MAX_SONG_MINS * 60 * out.sample_rate) as usize);
        }
        if tail >= most || !samples && tail - heard >= quiet {
            break;
        }
        report(progress, song_part + (1.0 - song_part) * tail as f32 / (tail + usual) as f32)?;
        let n = (most - tail).min(CHUNK_FRAMES);
        engine.render(project, &mut buf[..n * 2]);
        for (i, frame) in buf[..n * 2].as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let left = most - tail - i;
            if left < fade {
                *frame = frame.map(|s| s * left as f32 / fade as f32);
            }
            if frame.iter().any(|s| s.abs() > INAUDIBLE) {
                heard = tail + i + 1;
            }
        }
        out.write(&buf[..n * 2])?;
        tail += n;
    }
    Ok(done + heard)
}

/// Exports a stereo mix of `bars` bars, or of the whole song. Muted tracks are left out.
pub fn export_stereo_mix(
    project: &Project,
    bars: Option<u16>,
    sample_rate: u32,
    out_wav: &Path,
    progress: ExportProgress,
) -> io::Result<Exported> {
    mix_up_to(MAX_SONG_MINS, project, bars, sample_rate, out_wav, progress)
}

fn mix_up_to(
    mins: u32,
    project: &Project,
    bars: Option<u16>,
    sample_rate: u32,
    out_wav: &Path,
    progress: ExportProgress,
) -> io::Result<Exported> {
    let plan = Plan::new(project, bars, sample_rate, mins, progress)?;
    if used_tracks(project).iter().all(|&t| mute_target(project, t) == 0.0) {
        return Err(nothing("EVERY TRACK IS MUTED"));
    }
    let mut wav = WavFile::create(out_wav.to_path_buf(), sample_rate)?;
    let frames = render(project, &plan, &mut wav, progress)?;
    wav.close(frames)?;
    report(progress, 1.0)?;
    Ok(Exported { frames, files: vec![wav.keep()?], cut_short: plan.cut_short })
}

/// Exports a stereo stem (`trk1.wav`..`trk8.wav`) for each track used in the song, whatever is muted.
/// They all start together and are as long as the one that takes longest to die away.
pub fn export_stems(
    project: &Project,
    bars: Option<u16>,
    sample_rate: u32,
    out_dir: &Path,
    progress: ExportProgress,
) -> io::Result<Exported> {
    let plan = Plan::new(project, bars, sample_rate, MAX_SONG_MINS, progress)?;
    let is_new = !out_dir.exists();
    fs::create_dir_all(out_dir)?;
    let result = write_stems(project, &plan, sample_rate, out_dir, progress);
    if result.is_err() && is_new {
        let _ = fs::remove_dir(out_dir);
    }
    result
}

fn write_stems(
    project: &Project,
    plan: &Plan,
    sample_rate: u32,
    out_dir: &Path,
    progress: ExportProgress,
) -> io::Result<Exported> {
    let used = used_tracks(project);
    let mut wavs = Vec::new();
    let mut frames = 0;
    for (n, &t) in used.iter().enumerate() {
        // The other tracks still play unheard, so the dice, tempo changes and ducking stay the same
        let mut isolated = project.clone();
        isolated.mixer.track_muted = [false; TRACK_COUNT];
        isolated.mixer.track_solo = [false; TRACK_COUNT];
        isolated.mixer.track_solo[t] = true;

        let mut wav = WavFile::create(out_dir.join(format!("trk{}.wav", t + 1)), sample_rate)?;
        let length = render(&isolated, plan, &mut wav, &mut |f| progress((n as f32 + f) / used.len() as f32))?;
        frames = frames.max(length);
        wavs.push(wav);
    }
    for wav in &mut wavs {
        wav.close(frames)?;
    }
    report(progress, 1.0)?;
    let files = wavs.into_iter().map(WavFile::keep).collect::<io::Result<_>>()?;
    Ok(Exported { frames, files, cut_short: plan.cut_short })
}

#[cfg(test)]
mod tests {
    use super::*;
    use domtracker_core::fx::{FxCmd, FxSlot};
    use domtracker_core::io::load_wav;
    use domtracker_core::model::InstrumentKind;

    const RATE: u32 = 44100;
    /// A phrase of 16 steps at 120 BPM.
    const PHRASE: usize = 88200;

    /// Each track plays a short note at the top of its phrase, this many times over.
    fn song(lengths: &[usize]) -> Project {
        let mut p = Project::default();
        p.bpm = 120.0;
        for (t, &len) in lengths.iter().enumerate() {
            let inst = &mut p.instruments[t];
            inst.kind = InstrumentKind::Chiptune;
            (inst.env_hold, inst.env_decay, inst.env_sustain) = (0, 0x20, 0);
            p.chains[t].rows[0].phrase = t as u8;
            p.phrases[t].rows[0].note = 48 + 7 * t as u8;
            p.phrases[t].rows[0].instrument = t as u8;
            for row in 0..len {
                p.song[row][t] = t as u8;
            }
        }
        p
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("domtracker_export_{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn mix(name: &str, p: &Project) -> (Exported, Vec<f32>) {
        let dir = temp(name);
        let done = export_stereo_mix(p, None, RATE, &dir.join("mix.wav"), &mut |_| true).unwrap();
        let audio = load_wav(&done.files[0]).unwrap().data.to_vec();
        assert_eq!(audio.len(), done.frames * 2);
        let _ = fs::remove_dir_all(&dir);
        (done, audio)
    }

    fn peak(audio: &[f32]) -> f32 {
        audio.iter().fold(0.0, |m, s| m.max(s.abs()))
    }

    #[test]
    fn a_whole_song_goes_by_its_tempo_and_longest_track() {
        let mut p = song(&[1, 3]);
        // The last phrase at half speed, so 1 + 1 + 2 phrases long, and silent by then
        p.song[2][1] = 2;
        p.chains[2].rows[0].phrase = 2;
        p.phrases[2].rows[0].fx[0] = FxSlot { cmd: FxCmd::Tmp, val: 60 };
        p.phrases[2].rows[15] = p.phrases[1].rows[0];
        p.instruments[1].env_decay = 0x60;
        let (done, audio) = mix("tempo", &p);
        assert!(!done.cut_short);
        // The last step starts a 16th of 4 seconds before the end, and its note rings over it
        let last_note = 4 * PHRASE - PHRASE / 8;
        assert!(peak(&audio[(last_note - 400) * 2..(last_note - 100) * 2]) < 0.01);
        assert!(peak(&audio[last_note * 2..(last_note + 2000) * 2]) > 0.05);
        assert!(done.frames > 4 * PHRASE && done.frames < 5 * PHRASE, "{}", done.frames);
        // The short track would start again right at the end
        assert!(peak(&audio[(4 * PHRASE + 3000) * 2..]) < peak(&audio[last_note * 2..]) * 0.5);
    }

    #[test]
    fn echoes_and_reverb_ring_out_without_a_click() {
        let dry = mix("dry", &song(&[1])).0.frames;
        assert!(dry.abs_diff(PHRASE) < 200, "nothing rings, so it stops at the end: {dry}");
        let mut p = song(&[1]);
        p.phrases[0].rows[12] = p.phrases[0].rows[0];
        (p.instruments[0].delay_send, p.instruments[0].reverb_send) = (0xFF, 0xFF);
        let (done, audio) = mix("wet", &p);
        assert!(done.frames > PHRASE + RATE as usize);
        assert!(peak(&audio[PHRASE * 2..(PHRASE + 20000) * 2]) > 0.01);
        assert!(peak(&audio[audio.len() - 200..]) < 3.0 / 32768.0);
        // The most feedback, on the longest delay, would go on for minutes
        (p.mixer.delay_feedback, p.mixer.delay_time) = (0xFF, 16);
        let (done, audio) = mix("feedback", &p);
        let most = PHRASE + (TAIL_SECS * RATE as f32) as usize;
        assert!(done.frames > most - 3 * RATE as usize && done.frames <= most, "{}", done.frames);
        assert!(peak(&audio[audio.len() - 200..]) < 3.0 / 32768.0);
    }

    #[test]
    fn held_notes_and_repeating_effects_end_with_the_song() {
        let mut p = song(&[1]);
        (p.instruments[0].env_decay, p.instruments[0].env_release) = (0xFF, 0x60);
        let (done, audio) = mix("held", &p);
        assert!(done.frames > PHRASE + 20000 && done.frames < PHRASE + 3 * RATE as usize, "{}", done.frames);
        assert!(peak(&audio[(PHRASE - 2000) * 2..PHRASE * 2]) > 0.05);
        p.phrases[0].rows[8].fx[0] = FxSlot { cmd: FxCmd::Stu, val: 0x30 };
        let (done, audio) = mix("stutter", &p);
        assert!(peak(&audio[(PHRASE - 2000) * 2..(PHRASE - 100) * 2]) > 0.05);
        assert!(done.frames < PHRASE + 400, "{}", done.frames);
        // Once the tape has stopped, the note doesn't come back
        p.phrases[0].rows[8].fx[0] = FxSlot { cmd: FxCmd::Tps, val: 0x04 };
        assert!(mix("tape", &p).0.frames < PHRASE);
    }

    #[test]
    fn samples_play_out_but_loops_and_later_slices_do_not() {
        use domtracker_core::model::{SampleBuffer, SamplePlayMode};
        const SECS: usize = 40;
        // Longer than any tail, with a silence in it that's longer than what ends one
        let sound: Vec<f32> = (0..SECS * 1000).map(|i| if (5000..9000).contains(&i) { 0.0 } else if i % 20 < 10 { 0.4 } else { -0.4 }).collect();
        let mut p = song(&[1]);
        p.samples.push(SampleBuffer::from_mono("LONG", 1000, &sound));
        let inst = &mut p.instruments[0];
        (inst.kind, inst.sample_slot) = (InstrumentKind::Sampler, Some(0));
        (inst.env_hold, inst.env_decay, inst.env_sustain) = (0xFF, 0xFF, 0xFF);
        p.phrases[0].rows[0].note = inst.base_note;
        let secs = |p: &Project, name| mix(name, p).0.frames as f32 / RATE as f32;
        let (done, audio) = mix("whole_sample", &p);
        assert!(done.frames.abs_diff(SECS * RATE as usize) < 2000, "{}", done.frames);
        assert!(peak(&audio[(SECS - 1) * RATE as usize * 2..]) > 0.05, "and it doesn't fade");

        // An eighth is 5 seconds. The others after it aren't heard, whether or not it has a shape
        p.instruments[0].slices = 8;
        p.phrases[0].rows[0].fx[0] = FxSlot { cmd: FxCmd::Slc, val: 3 };
        assert!((secs(&p, "slice") - 5.0).abs() < 0.1);
        p.instruments[0].set_slice_shape(3, domtracker_core::model::SliceShape { pitch: 12, ..Default::default() });
        assert!((secs(&p, "shaped_slice") - 2.5).abs() < 0.1);

        // A loop has no end to wait for, so it's let go
        p.phrases[0].rows[0].fx[0] = FxSlot::EMPTY;
        p.instruments[0].play_mode = SamplePlayMode::FwdLoop;
        assert!(secs(&p, "loop") < 2.5);
    }

    #[test]
    fn a_song_that_never_ends_is_cut() {
        let mut p = song(&[1]);
        p.phrases[0].rows[3].fx = [
            FxSlot { cmd: FxCmd::Hop, val: 0 },
            FxSlot { cmd: FxCmd::Prb, val: 0xFE },
            FxSlot::EMPTY,
        ];
        let dir = temp("endless");
        let done = mix_up_to(1, &p, None, RATE, &dir.join("mix.wav"), &mut |_| true).unwrap();
        assert!(done.cut_short);
        assert!(done.frames.abs_diff(60 * RATE as usize) < 20000, "{}", done.frames);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_to_hear_is_an_error_and_makes_no_file() {
        let dir = temp("empty");
        let out = dir.join("mix.wav");
        let mut no_notes = song(&[1, 1]);
        no_notes.phrases[0] = Default::default();
        no_notes.phrases[1] = Default::default();
        let mut muted = song(&[1, 1]);
        muted.mixer.track_muted = [true; TRACK_COUNT];
        for (p, bars) in [(&Project::default(), None), (&Project::default(), Some(4)), (&no_notes, None), (&muted, None)] {
            let e = export_stereo_mix(p, bars, RATE, &out, &mut |_| true).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::InvalidInput);
        }
        assert!(export_stems(&no_notes, None, RATE, &dir.join("stems"), &mut |_| true).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stems_are_the_same_length_and_add_up_to_the_mix() {
        let mut p = song(&[1, 2, 1]);
        // Quiet enough to keep the limiter out of it
        p.mixer.master_volume = 0x20;
        p.instruments[1].reverb_send = 0xFF;
        // Dice that change how many times track 1 plays, and when track 3 does
        for row in 1..16 {
            p.phrases[2].rows[row] = p.phrases[2].rows[0];
            p.phrases[2].rows[row].fx[0] = FxSlot { cmd: FxCmd::Prb, val: 0x80 };
        }
        p.phrases[0].rows[7].fx[0] = FxSlot { cmd: FxCmd::Hop, val: 4 };
        p.phrases[0].rows[7].fx[1] = FxSlot { cmd: FxCmd::Prb, val: 0xA0 };
        let (done, audio) = mix("sum_mix", &p);
        p.mixer.track_muted[1] = true; // stems don't mind
        let dir = temp("sum_stems");
        let stems = export_stems(&p, None, RATE, &dir, &mut |_| true).unwrap();
        assert_eq!(stems.files.len(), 3);
        let loaded: Vec<_> = stems.files.iter().map(|f| load_wav(f).unwrap()).collect();
        assert!(loaded.iter().all(|s| s.frames() == stems.frames && peak(&s.data) > 0.01));
        assert!(stems.frames.abs_diff(done.frames) < RATE as usize / 4);
        for (i, &s) in audio.iter().enumerate().take(stems.frames * 2) {
            let sum: f32 = loaded.iter().map(|stem| stem.data[i]).sum();
            assert!((sum - s).abs() < 0.002, "at {i}: {sum}, not {s}");
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancelling_at_any_point_leaves_no_trace() {
        let mut p = song(&[1, 1]);
        p.instruments[0].reverb_send = 0xFF;
        let dir = temp("cancel");
        let (out, stems) = (dir.join("mix.wav"), dir.join("stems"));
        fs::write(&out, "the last one").unwrap();
        let mut total = [0, 0];
        for (kind, total) in total.iter_mut().enumerate() {
            let export = |progress: ExportProgress| {
                if kind == 0 {
                    export_stereo_mix(&p, None, RATE, &dir.join("full.wav"), progress).map(|_| ())
                } else {
                    export_stems(&p, None, RATE, &dir.join("full"), progress).map(|_| ())
                }
            };
            let mut last = 0.0;
            export(&mut |f| {
                assert!(f >= last && f <= 1.0, "{f} after {last}");
                last = f;
                *total += 1;
                true
            })
            .unwrap();
            assert_eq!(last, 1.0);
        }
        // While looking for the end, at the start, in the song, in the tail, and at the last moment
        for (kind, total) in total.into_iter().enumerate() {
            for stop_at in [1, 2, total / 4, total * 3 / 4, total] {
                let mut calls = 0;
                let progress = &mut |_| {
                    calls += 1;
                    calls < stop_at
                };
                let result = if kind == 0 {
                    export_stereo_mix(&p, None, RATE, &out, progress)
                } else {
                    export_stems(&p, None, RATE, &stems, progress)
                };
                assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
                assert_eq!(calls, stop_at, "it stops at once");
                assert_eq!(fs::read(&out).unwrap(), b"the last one");
                assert!(!stems.exists() && !dir.join("mix.wav.part").exists());
            }
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
