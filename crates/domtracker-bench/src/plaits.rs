//! What the Mutable Instruments Plaits models would cost, and how they sound.

use std::path::Path;
use std::time::Instant;

use mutable_sys::plaits::{Model, Plaits, Settings, BLOCK_SIZE};
use domtracker_core::io::{make_demo_breakbeat, write_wav_stereo_i16};
use domtracker_dsp::engine::AudioEngine;

use crate::{stress, SAMPLE_RATE};

const NOTES: [f32; 8] = [36.0, 43.0, 39.0, 48.0, 34.0, 41.0, 46.0, 38.0];
/// Close to the app's 1024 frames.
const BUFFER: usize = 43;
const HIT: usize = SAMPLE_RATE as usize / 4 / BLOCK_SIZE;

fn blocks(secs: f32) -> usize {
    (secs * SAMPLE_RATE as f32) as usize / BLOCK_SIZE
}

/// Runs every voice for some blocks, striking each four times a second.
fn play(voices: &mut [Plaits], s: Settings, from: usize, count: usize) -> f32 {
    let mut sum = 0.0;
    for b in from..from + count {
        for (v, note) in voices.iter_mut().zip(NOTES) {
            if b % HIT == 0 {
                v.strike();
            }
            let (mut out, mut aux) = ([0.0; BLOCK_SIZE], [0.0; BLOCK_SIZE]);
            v.render_block(note, s, &mut out, &mut aux);
            sum += out[0];
        }
    }
    sum
}

/// Best of three, as a share of real time.
fn cost(model: Model, s: Settings, count: usize, secs: f32) -> f64 {
    (0..3)
        .map(|_| {
            let mut voices: Vec<Plaits> = (0..count).map(|_| Plaits::new(model)).collect();
            let t = Instant::now();
            std::hint::black_box(play(&mut voices, s, 0, blocks(secs)));
            t.elapsed().as_secs_f64() / secs as f64 * 100.0
        })
        .fold(f64::MAX, f64::min)
}

/// The settings that take the longest. Every FM patch gets a turn, and every kind of speech.
fn worst(model: Model) -> Settings {
    let mut most = (0.0, Settings { harmonics: 0.0, timbre: 0.0, morph: 0.0 });
    for h in 0..32 {
        for v in [0.1, 0.5, 0.9] {
            let s = Settings { harmonics: h as f32 / 31.0, timbre: v, morph: v };
            let c = cost(model, s, 1, 0.1);
            if c > most.0 {
                most = (c, s);
            }
        }
    }
    most.1
}

/// The slowest buffer while `HARMONIC` jumps on every note, which can load new words or patches.
/// The best of five runs, so that what the system does in between isn't counted.
fn slowest_buffer(model: Model) -> f64 {
    let run = || {
        let mut voice = [Plaits::new(model)];
        let mut most = 0.0f64;
        for b in 0..40 {
            let s = Settings { harmonics: (b * 7 % 11) as f32 / 10.0, timbre: 0.5, morph: 0.5 };
            voice[0].strike();
            let t = Instant::now();
            std::hint::black_box(play(&mut voice, s, 1, BUFFER));
            most = most.max(t.elapsed().as_secs_f64());
        }
        most / ((BUFFER * BLOCK_SIZE) as f64 / SAMPLE_RATE as f64) * 100.0
    };
    (0..5).map(|_| run()).fold(f64::MAX, f64::min)
}

/// The busy song that plays in real time, with a voice for each track beside it.
fn with_song(add: Option<(Model, Settings)>, secs: f32) -> f64 {
    let mut p = stress::stress_song(1);
    p.samples.push(make_demo_breakbeat(SAMPLE_RATE));
    let mut engine = AudioEngine::new(SAMPLE_RATE);
    engine.start_song(&p, 0);
    let mut voices: Vec<Plaits> = add.iter().flat_map(|&(m, _)| (0..8).map(move |_| Plaits::new(m))).collect();
    let s = add.map_or(Settings { harmonics: 0.0, timbre: 0.0, morph: 0.0 }, |(_, s)| s);
    let mut buf = vec![0.0f32; 2 * BLOCK_SIZE * BUFFER];
    let t = Instant::now();
    for b in 0..blocks(secs) / BUFFER {
        engine.render(&p, &mut buf);
        std::hint::black_box(play(&mut voices, s, b * BUFFER, BUFFER));
    }
    t.elapsed().as_secs_f64() / secs as f64 * 100.0
}

pub fn measure(secs: f32) {
    println!("Plaits at each model's slowest settings, as a share of real time, flat out:");
    println!("  {:<15}{:>9}{:>9}{:>11}   harmonics, timbre and morph", "", "1 track", "8 tracks", "one buffer");
    let mut heaviest = vec![];
    for model in Model::ALL {
        let s = worst(model);
        let eight = cost(model, s, 8, secs);
        println!(
            "  {:<15}{:>8.2}%{:>8.2}%{:>10.2}%   {:.2} {:.1}",
            format!("{model:?}"), cost(model, s, 1, secs), eight, slowest_buffer(model), s.harmonics, s.timbre
        );
        heaviest.push((eight, model, s));
    }
    heaviest.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("Beside a busy song, on all 8 tracks:");
    println!("  STRESS1 alone{:>19.2}%", with_song(None, secs));
    for &(_, model, s) in &heaviest[..3] {
        println!("  STRESS1 + {:<14}{:>8.2}%", format!("{model:?}"), with_song(Some((model, s)), secs));
    }
}

/// The same short tune for each model at three places on HARMONIC, fading each note as a volume
/// envelope would.
pub fn listen(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    let tune = [(48.0, 0.3), (55.0, 0.3), (60.0, 0.3), (63.0, 0.3), (36.0, 1.3)];
    for model in Model::ALL {
        let mut all = vec![];
        for harmonics in [0.1, 0.35, 0.6, 0.85] {
            let mut voice = Plaits::new(model);
            for (note, secs) in tune {
                voice.strike();
                let count = blocks(secs);
                for b in 0..count {
                    let (mut out, mut aux) = ([0.0; BLOCK_SIZE], [0.0; BLOCK_SIZE]);
                    if b == count / 2 {
                        voice.release();
                    }
                    let s = Settings { harmonics, timbre: 0.5, morph: 0.5 };
                    voice.render_block(note, s, &mut out, &mut aux);
                    for (i, x) in out.iter().enumerate() {
                        let left = 1.0 - (b * BLOCK_SIZE + i) as f32 / (count * BLOCK_SIZE) as f32;
                        all.extend([x * 0.7 * left.min(0.5) * 2.0; 2]);
                    }
                }
            }
        }
        write_wav_stereo_i16(&dir.join(format!("{model:?}.wav")), SAMPLE_RATE, &all).unwrap();
    }
    println!("wrote {} WAVs to {}", Model::ALL.len(), dir.display());
}
