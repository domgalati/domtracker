//! What Mutable Instruments Rings would cost, and how each way of simplifying it sounds.

use std::path::Path;
use std::time::Instant;

use mutable_sys::rings::{Model, Rings, Settings, BLOCK_SIZE};
use domtracker_core::io::{make_demo_breakbeat, write_wav_stereo_i16};
use domtracker_dsp::engine::AudioEngine;

use crate::{stress, SAMPLE_RATE};

const MODELS: [(&str, Model); 10] = [
    ("modal_64_original", Model::ModalOriginal(64)),
    ("modal_16_original", Model::ModalOriginal(16)),
    ("modal_64", Model::Modal(64)),
    ("modal_32", Model::Modal(32)),
    ("modal_24", Model::Modal(24)),
    ("modal_16", Model::Modal(16)),
    ("string", Model::String),
    ("sympath_8", Model::Sympathetic(8)),
    ("sympath_4", Model::Sympathetic(4)),
    ("sympath_2", Model::Sympathetic(2)),
];

/// Low notes, where every resonance is within hearing and has to be worked out.
const NOTES: [f32; 8] = [36.0, 43.0, 39.0, 48.0, 34.0, 41.0, 46.0, 38.0];
const RINGING: Settings = Settings { structure: 0.3, brightness: 0.6, damping: 0.75, position: 0.3 };

/// Runs every voice for a buffer's worth of blocks, striking each four times a second.
fn play(voices: &mut [Rings], from: usize, blocks: usize) -> f32 {
    let mut sum = 0.0;
    for b in from..from + blocks {
        let hit = b % (SAMPLE_RATE as usize / 4 / BLOCK_SIZE) == 0;
        for (v, note) in voices.iter_mut().zip(NOTES) {
            if hit {
                v.strike();
            }
            let (mut l, mut r) = ([0.0; BLOCK_SIZE], [0.0; BLOCK_SIZE]);
            v.render_block(note, RINGING, &mut l, &mut r);
            sum += l[0] + r[0];
        }
    }
    sum
}

/// Best of three, as a share of real time.
fn cost(model: Model, count: usize, secs: f32) -> f64 {
    let blocks = (secs * SAMPLE_RATE as f32) as usize / BLOCK_SIZE;
    (0..3)
        .map(|_| {
            let mut voices: Vec<Rings> = (0..count).map(|_| Rings::new(model)).collect();
            let t = Instant::now();
            std::hint::black_box(play(&mut voices, 0, blocks));
            t.elapsed().as_secs_f64() / secs as f64 * 100.0
        })
        .fold(f64::MAX, f64::min)
}

/// A STRESS song with a voice for each track beside it, buffer by buffer as the app would.
fn with_song(level: usize, model: Option<Model>, secs: f32) -> f64 {
    let mut p = stress::stress_song(level as _);
    p.samples.push(make_demo_breakbeat(SAMPLE_RATE));
    let mut engine = AudioEngine::new(SAMPLE_RATE);
    engine.start_song(&p, 0);
    let mut voices: Vec<Rings> = model.iter().flat_map(|&m| (0..8).map(move |_| Rings::new(m))).collect();
    let mut buf = vec![0.0f32; 2 * BLOCK_SIZE * 43]; // Close to the app's 1024 frames
    let buffers = (secs * SAMPLE_RATE as f32) as usize / (BLOCK_SIZE * 43);
    let t = Instant::now();
    for b in 0..buffers {
        engine.render(&p, &mut buf);
        std::hint::black_box(play(&mut voices, b * 43, 43));
    }
    t.elapsed().as_secs_f64() / secs as f64 * 100.0
}

pub fn measure(secs: f32) {
    println!("Rings, as a share of real time, flat out:");
    println!("  {:<20}{:>9}{:>9}", "", "1 track", "8 tracks");
    for (name, model) in MODELS {
        println!("  {name:<20}{:>8.2}%{:>8.2}%", cost(model, 1, secs), cost(model, 8, secs));
    }
    println!("Beside a busy song, on all 8 tracks:");
    for level in [1, 4] {
        println!("  STRESS{level} alone{:>14.2}%", with_song(level, None, secs));
        for (name, model) in [MODELS[2], MODELS[5], MODELS[6], MODELS[7]] {
            println!("  STRESS{level} + {name:<10}{:>8.2}%", with_song(level, Some(model), secs));
        }
    }
}

/// The same short tune for each model, ending with a longer note to hear it fade.
pub fn listen(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    let tune = [(48.0, 0.3), (55.0, 0.3), (60.0, 0.3), (63.0, 0.3), (67.0, 0.6), (60.0, 0.6), (36.0, 2.6)];
    for (name, model) in MODELS {
        let mut out = vec![];
        for structure in [0.2, 0.45, 0.8] {
            let mut voice = Rings::new(model);
            for (note, secs) in tune {
                voice.strike();
                for _ in 0..(secs * SAMPLE_RATE as f32) as usize / BLOCK_SIZE {
                    let (mut l, mut r) = ([0.0; BLOCK_SIZE], [0.0; BLOCK_SIZE]);
                    voice.render_block(note, Settings { structure, ..RINGING }, &mut l, &mut r);
                    out.extend(l.iter().zip(&r).flat_map(|(l, r)| [l * 0.7, r * 0.7]));
                }
            }
        }
        write_wav_stereo_i16(&dir.join(format!("{name}.wav")), SAMPLE_RATE, &out).unwrap();
    }
    println!("wrote {} WAVs to {}", MODELS.len(), dir.display());
}
