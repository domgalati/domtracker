//! dtbench: times DomTracker's audio engine without a window or sound card, so it also runs over
//! SSH on a handheld. A developer tool: `tools/package.sh` leaves it out of every release.
//!
//!   dtbench [--secs S] [--buf FRAMES] song.dtr...   load of each song, the idle engine and each track
//!   dtbench --probe [--secs S]                      cost of each instrument, filter and Roller effect
//!   dtbench --make-stress DIR                       write the STRESS1..4 songs used for testing

mod plaits;
mod rings;
mod stress;

use std::path::{Path, PathBuf};
use std::time::Instant;

use domtracker_core::fx::FxSlot;
use domtracker_core::io::{load_project, make_demo_breakbeat};
use domtracker_core::model::{Project, EMPTY_U8, SONG_ROWS, TRACK_COUNT};
use domtracker_dsp::engine::AudioEngine;

const SAMPLE_RATE: u32 = 44100;
const USAGE: &str = "\
usage: dtbench [--secs S] [--buf FRAMES] song.dtr...   load of each song, the idle engine and each track
       dtbench --probe [--secs S]                      cost of each instrument, filter and Roller effect
       dtbench --make-stress DIR                       write the STRESS1..4 songs used for testing
       dtbench --dump DIR                              render each Roller effect and STRESS song to raw f32
       dtbench --compare DIR_A DIR_B                   how far two dumps differ, file by file
       dtbench --parts [--secs S]                      what the idle engine spends its time on
       dtbench --rings [--secs S]                      what Mutable Instruments Rings would cost
       dtbench --rings-wav DIR                         a tune on each way of simplifying Rings
       dtbench --plaits [--secs S]                     what the Mutable Instruments Plaits models would cost
       dtbench --plaits-wav DIR                        a tune on each Plaits model
       dtbench --trace [--secs S] [--buf FRAMES]       where the slow buffers fall, rendering flat out
                                                       and paced like the app";

/// The load of each buffer of `frames` while the song plays for `secs`, as a share of its time.
fn loads(project: &Project, secs: f32, frames: usize) -> Vec<f64> {
    let mut engine = AudioEngine::new(SAMPLE_RATE);
    engine.start_song(project, 0);
    let mut buf = vec![0.0f32; frames * 2];
    let budget = frames as f64 / SAMPLE_RATE as f64;
    let count = ((secs as f64 / budget).ceil() as usize).max(1);
    (0..count)
        .map(|_| {
            let t = Instant::now();
            engine.render(project, &mut buf);
            t.elapsed().as_secs_f64() / budget
        })
        .collect()
}

/// Renders an empty song for `secs`, flat out or one buffer per buffer's worth of time as the
/// audio callback does, and says how the slow buffers are spread.
fn trace(secs: f32, frames: usize) {
    let project = Project::default();
    let budget = frames as f64 / SAMPLE_RATE as f64;
    let count = ((secs as f64 / budget).ceil() as usize).max(1);
    let freq = || {
        std::fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq")
            .map(|f| format!("{} MHz", f.trim().parse::<u64>().unwrap_or(0) / 1000))
            .unwrap_or_else(|_| "?".into())
    };
    for paced in [false, true] {
        let mut engine = AudioEngine::new(SAMPLE_RATE);
        engine.start_song(&project, 0);
        let mut buf = vec![0.0f32; frames * 2];
        let start = Instant::now();
        let mut l = Vec::with_capacity(count);
        let mut freqs = Vec::new();
        for i in 0..count {
            if paced {
                let due = start + std::time::Duration::from_secs_f64(i as f64 * budget);
                if let Some(wait) = due.checked_duration_since(Instant::now()) {
                    std::thread::sleep(wait);
                }
            }
            let t = Instant::now();
            engine.render(&project, &mut buf);
            l.push(t.elapsed().as_secs_f64() / budget);
            if i % (count / 4).max(1) == 0 {
                freqs.push(freq());
            }
        }
        let mut sorted = l.clone();
        sorted.sort_by(f64::total_cmp);
        let median = sorted[sorted.len() / 2];
        let slow: Vec<usize> = (0..l.len()).filter(|&i| l[i] > median * 1.5).collect();
        let gaps: Vec<usize> = slow.windows(2).map(|w| w[1] - w[0]).collect();
        let mut g = gaps.clone();
        g.sort();
        println!(
            "{}: {}  | {} of {} buffers over 1.5x the median",
            if paced { "paced    " } else { "flat out " },
            load_line(&l),
            slow.len(),
            l.len()
        );
        if !g.is_empty() {
            println!(
                "           gaps between them in buffers: min {} median {} max {}; first: {:?}",
                g[0],
                g[g.len() / 2],
                g[g.len() - 1],
                &gaps[..gaps.len().min(16)]
            );
        }
        let worst: Vec<String> = {
            let mut idx: Vec<usize> = (0..l.len()).collect();
            idx.sort_by(|&a, &b| l[b].total_cmp(&l[a]));
            idx.iter().take(6).map(|&i| format!("#{i} {:.1}%", l[i] * 100.0)).collect()
        };
        println!("           worst: {}   cpu0 clock: {}", worst.join(", "), freqs.join(" / "));
    }
}

fn mean(l: &[f64]) -> f64 {
    l.iter().sum::<f64>() / l.len() as f64
}

fn load_line(l: &[f64]) -> String {
    let mut s = l.to_vec();
    s.sort_by(f64::total_cmp);
    let at = |q: f64| s[((s.len() - 1) as f64 * q).round() as usize] * 100.0;
    let over = s.iter().filter(|&&x| x >= 1.0).count();
    format!(
        "mean {:5.1}%  median {:5.1}%  p99 {:5.1}%  max {:5.1}%  overruns {over}",
        mean(&s) * 100.0,
        at(0.5),
        at(0.99),
        at(1.0)
    )
}

/// The app gives a song without samples the built-in drum break, so do the same here.
fn open_song(path: &Path) -> Result<Project, String> {
    let mut p = load_project(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if p.samples.is_empty() {
        p.samples.push(make_demo_breakbeat(SAMPLE_RATE));
    }
    Ok(p)
}

fn silent(project: &Project) -> Project {
    let mut p = project.clone();
    p.song = [[EMPTY_U8; TRACK_COUNT]; SONG_ROWS];
    p
}

fn bench_song(project: &Project, secs: f32, frames: usize) {
    println!(
        "{} at {:.0} BPM: {secs:.0}s in {frames}-frame buffers ({:.1} ms each)",
        project.name,
        project.bpm,
        frames as f64 * 1000.0 / SAMPLE_RATE as f64
    );
    println!("  {:<10}{}", "ALL", load_line(&loads(project, secs, frames)));
    let quiet = silent(project);
    println!("  {:<10}{}", "SILENT", load_line(&loads(&quiet, secs, frames)));
    for t in 0..TRACK_COUNT {
        if project.song.iter().all(|row| row[t] == EMPTY_U8) {
            continue;
        }
        let mut solo = quiet.clone();
        for (row, src) in solo.song.iter_mut().zip(project.song.iter()) {
            row[t] = src[t];
        }
        println!("  {:<10}{}", format!("TRACK {}", t + 1), load_line(&loads(&solo, secs, frames)));
    }
}

/// Best of three, so a busy moment elsewhere on the machine doesn't count against a setting.
fn best_mean(project: &Project, secs: f32) -> f64 {
    (0..3).map(|_| mean(&loads(project, secs, 1024))).fold(f64::MAX, f64::min) * 100.0
}

fn probe(secs: f32) {
    let base = stress::probe_song(None, &[]);
    let idle = best_mean(&silent(&base), secs);
    println!("idle engine: {idle:.2}% of real time. Below: one track's cost on top of that.");
    let mut rows: Vec<(String, f64)> = Vec::new();
    for (name, inst) in stress::probe_instruments() {
        let c = best_mean(&stress::probe_song(Some(inst), &[]), secs) - idle;
        println!("  {name:<30}{c:6.2}%");
        rows.push((name, c));
    }
    let plain = best_mean(&stress::probe_song(Some(stress::probe_analog()), &[]), secs);
    for cmd in stress::roller_cmds() {
        let fx = [FxSlot { cmd, val: 0x88 }];
        let c = best_mean(&stress::probe_song(Some(stress::probe_analog()), &fx), secs) - plain;
        let name = format!("roller {cmd:?} 88 (over analog)");
        println!("  {name:<30}{c:6.2}%");
        rows.push((name, c));
    }
    rows.sort_by(|a, b| b.1.total_cmp(&a.1));
    println!("costliest:");
    for (n, c) in rows.iter().take(12) {
        println!("  {n:<30}{c:6.2}%");
    }
}

/// The songs a dump renders: each Roller effect on its own, each instrument plain and with everything
/// about it moving, the STRESS songs, and the demo song with and without ducking and mutes.
///
/// Each is made only when it's needed, as they take longer to make than to play.
fn dump_songs() -> Vec<(String, Box<dyn Fn() -> Project + Sync>)> {
    let mut v: Vec<(String, Box<dyn Fn() -> Project + Sync>)> = Vec::new();
    for cmd in stress::roller_cmds() {
        let make = move || stress::probe_song(Some(stress::probe_analog()), &[FxSlot { cmd, val: 0x88 }]);
        v.push((format!("roller_{cmd:?}"), Box::new(make)));
    }
    for level in 1..=4 {
        let make = move || {
            let mut p = stress::stress_song(level);
            p.samples.push(make_demo_breakbeat(SAMPLE_RATE));
            p
        };
        v.push((format!("stress{level}"), Box::new(make)));
    }
    for (name, inst) in stress::probe_instruments() {
        let name = name.replace(' ', "_");
        for (n, moving) in stress::moving(&inst).into_iter().enumerate() {
            v.push((format!("moving{n}_{name}"), Box::new(move || stress::probe_song(Some(moving.clone()), &[]))));
        }
        v.push((format!("plain_{name}"), Box::new(move || stress::probe_song(Some(inst.clone()), &[]))));
    }
    v.push(("demo".into(), Box::new(domtracker_core::demo::demo_song)));
    let mixed = || {
        let mut p = domtracker_core::demo::demo_song();
        (p.mixer.duck_by[1], p.mixer.duck_amount[1]) = (1, 0xC0);
        p.mixer.track_muted[2] = true;
        p
    };
    v.push(("demo_ducked".into(), Box::new(mixed)));
    v
}

/// Renders each dump song, 10 s of it or 4 s for one instrument, in 1024-frame buffers, as the app would.
/// Each has a process of its own, as the synths with noise in them carry on from the last random number
/// used on their thread: this way a song sounds the same whatever else is rendered, and several can be at once.
fn dump(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    let songs = dump_songs();
    let exe = std::env::current_exe().unwrap();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some((name, _)) = songs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let done = std::process::Command::new(&exe).arg("--dump-song").arg(dir).arg(name).status().unwrap();
                    assert!(done.success(), "{name} failed");
                }
            });
        }
    });
    println!("dumped {} songs to {}", songs.len(), dir.display());
}

fn dump_song(dir: &Path, name: &str, p: &Project) {
    let secs = if name.starts_with("plain") || name.starts_with("moving") { 4 } else { 10 };
    let mut engine = AudioEngine::new(SAMPLE_RATE);
    engine.start_song(p, 0);
    let mut buf = vec![0.0f32; 2048];
    let mut out = Vec::with_capacity(SAMPLE_RATE as usize * secs * 2 * 4);
    for _ in 0..(SAMPLE_RATE as usize * secs / 1024) {
        engine.render(p, &mut buf);
        out.extend(buf.iter().flat_map(|x| x.to_le_bytes()));
    }
    std::fs::write(dir.join(format!("{name}.f32")), out).unwrap();
}

fn read_f32(path: &Path) -> Vec<f32> {
    let b = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    b.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect()
}

/// Largest sample difference, and the difference's level against the signal's, in dB.
fn compare(a: &Path, b: &Path) {
    let mut names: Vec<_> = std::fs::read_dir(a).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name()).collect();
    names.sort();
    for name in names {
        let (x, y) = (read_f32(&a.join(&name)), read_f32(&b.join(&name)));
        if x.len() != y.len() {
            println!("  {:<20} different lengths", name.to_string_lossy());
            continue;
        }
        let (mut max, mut err, mut sig) = (0.0f64, 0.0f64, 0.0f64);
        for (p, q) in x.iter().zip(&y) {
            let d = (*p as f64 - *q as f64).abs();
            max = max.max(d);
            err += d * d;
            sig += (*p as f64) * (*p as f64);
        }
        let verdict = if max == 0.0 {
            "identical".to_string()
        } else {
            format!("max diff {max:.2e}, diff {:.1} dB below the signal", 10.0 * (sig / err.max(1e-300)).log10())
        };
        println!("  {:<20} {verdict}", name.to_string_lossy().trim_end_matches(".f32"));
    }
}

/// Times the pieces the engine runs on every sample even when nothing plays, each fed silence.
fn parts(secs: f32) {
    use domtracker_core::model::MixerSettings;
    use domtracker_dsp::fx_bus::{FxBus, Sends, BLOCK};
    use domtracker_dsp::roller_fx::RollerRack;
    use domtracker_dsp::voice::Voice;
    let frames = (secs as f64 * SAMPLE_RATE as f64) as usize;
    let pct = |t: Instant| t.elapsed().as_secs_f64() / secs as f64 * 100.0;
    let project = Project::default();
    let mixer = MixerSettings::default();

    let mut bus = FxBus::new(SAMPLE_RATE);
    let t = Instant::now();
    let mut sink = 0.0f32;
    // As if something were sent to it, or it would rest
    let sends = Sends { used: [true; 3], ..Default::default() };
    let mut block = [[0.0f32; 2]; BLOCK];
    for _ in 0..frames / BLOCK {
        bus.render(&mut block, &sends, 120.0, &mixer);
        sink += block[0][0];
    }
    println!("  {:<34}{:6.2}%", "send bus (chorus, delay, reverb)", pct(t));

    let mut racks: Vec<RollerRack> = (0..TRACK_COUNT).map(|_| RollerRack::new(SAMPLE_RATE)).collect();
    let t = Instant::now();
    let (mut throws, beats) = ([[0.0f32; 4]; BLOCK], [0.0f64; BLOCK]);
    for _ in 0..frames / BLOCK {
        for rack in racks.iter_mut() {
            rack.render(&mut block, &mut throws, 120.0, &beats);
        }
        sink += block[0][0];
    }
    println!("  {:<34}{:6.2}%", "8 idle Roller racks", pct(t));

    let mut voices: Vec<Voice> = (0..TRACK_COUNT).map(|_| Voice::new(SAMPLE_RATE)).collect();
    let t = Instant::now();
    for _ in 0..frames / BLOCK {
        for v in voices.iter_mut() {
            v.render(&project, 120.0, 6.0, 1.0, &mut block);
        }
        sink += block[0][0];
    }
    println!("  {:<34}{:6.2}%", "8 silent voices", pct(t));

    let mut engine = AudioEngine::new(SAMPLE_RATE);
    let mut buf = vec![0.0f32; 2048];
    let t = Instant::now();
    for _ in 0..frames / 1024 {
        engine.render(&project, &mut buf);
        sink += buf[0];
    }
    println!("  {:<34}{:6.2}%", "whole engine, stopped", pct(t));
    engine.start_song(&project, 0);
    let t = Instant::now();
    for _ in 0..frames / 1024 {
        engine.render(&project, &mut buf);
        sink += buf[0];
    }
    println!("  {:<34}{:6.2}%", "whole engine, empty song playing", pct(t));
    std::hint::black_box(sink);
}

fn main() {
    let mut secs = 20.0f32;
    let mut frames = 1024usize;
    let mut songs: Vec<PathBuf> = Vec::new();
    let mut probe_mode = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut num = |what: &str| -> f64 {
            args.next().and_then(|v| v.parse().ok()).unwrap_or_else(|| panic!("{what} needs a number"))
        };
        match a.as_str() {
            "--secs" => secs = num("--secs") as f32,
            "--buf" => frames = num("--buf") as usize,
            "--probe" => probe_mode = true,
            "--trace" => {
                trace(secs, frames);
                return;
            }
            "--parts" => {
                parts(secs.min(10.0));
                return;
            }
            "--rings" => {
                rings::measure(secs.min(4.0));
                return;
            }
            "--rings-wav" => {
                rings::listen(Path::new(&args.next().expect("--rings-wav needs a folder")));
                return;
            }
            "--plaits" => {
                plaits::measure(secs.min(2.0));
                return;
            }
            "--plaits-wav" => {
                plaits::listen(Path::new(&args.next().expect("--plaits-wav needs a folder")));
                return;
            }
            "--make-stress" => {
                let dir = PathBuf::from(args.next().expect("--make-stress needs a folder"));
                for level in 1..=4 {
                    let path = dir.join(format!("STRESS{level}.dtr"));
                    domtracker_core::io::save_project(&stress::stress_song(level), &path)
                        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                    println!("wrote {}", path.display());
                }
                return;
            }
            "--dump" => {
                dump(Path::new(&args.next().expect("--dump needs a folder")));
                return;
            }
            "--dump-song" => {
                let dir = args.next().expect("--dump-song needs a folder");
                let name = args.next().expect("--dump-song needs a song");
                let (_, make) = dump_songs().into_iter().find(|s| s.0 == name).expect("no such song");
                dump_song(Path::new(&dir), &name, &make());
                return;
            }
            "--compare" => {
                let a = PathBuf::from(args.next().expect("--compare needs two folders"));
                let b = PathBuf::from(args.next().expect("--compare needs two folders"));
                compare(&a, &b);
                return;
            }
            "--help" | "-h" => {
                println!("{USAGE}");
                return;
            }
            _ => songs.push(PathBuf::from(a)),
        }
    }
    let secs = secs.clamp(1.0, 600.0);
    let frames = frames.clamp(64, 8192);
    if probe_mode {
        probe(secs.min(8.0));
        return;
    }
    if songs.is_empty() {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    for path in songs {
        match open_song(&path) {
            Ok(p) => bench_song(&p, secs, frames),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    }
}
