//! The audio thread must never ask for memory or give it back: either can wait on another thread, and
//! the sound would drop out. Plays every kind of instrument and effect, counting each time it does.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use domtracker_core::fx::{FxCmd, FxSlot};
use domtracker_core::model::{ChainRow, FilterMode, Instrument, InstrumentKind, Project, SampleBuffer, TRACK_COUNT};
use domtracker_dsp::engine::AudioEngine;

struct Counting;

thread_local! {
    static COUNT: Cell<Option<usize>> = const { Cell::new(None) };
}

fn count() {
    COUNT.with(|c| c.set(c.get().map(|n| n + 1)));
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count();
        System.dealloc(ptr, layout)
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count();
        System.realloc(ptr, layout, size)
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// How often rendering touches the allocator.
fn allocations(engine: &mut AudioEngine, project: &Project, buffers: usize) -> usize {
    let mut out = vec![0.0f32; 2048];
    COUNT.with(|c| c.set(Some(0)));
    for _ in 0..buffers {
        engine.render(project, &mut out);
    }
    COUNT.with(|c| c.take()).unwrap()
}

/// Every track busy, with all its effect columns in use on every step.
fn busy_song(kind: InstrumentKind, first_shape: u8) -> Project {
    let mut p = Project { bpm: 240.0, ..Default::default() };
    p.samples.push(domtracker_core::io::make_demo_breakbeat(44100));
    let effects: Vec<FxCmd> = FxCmd::ALL.iter().copied().collect();
    for t in 0..TRACK_COUNT {
        p.instruments[t] = Instrument {
            kind,
            shape: first_shape + t as u8,
            sample_slot: Some(0),
            filter_mode: FilterMode::LowPass24,
            env_sustain: 0xFF,
            reverb_send: 0x80,
            delay_send: 0x80,
            chorus_send: 0x80,
            ..Default::default()
        };
        for (s, row) in p.phrases[t].rows.iter_mut().enumerate() {
            (row.note, row.instrument) = (36 + (s * 5 + t * 7) as u8 % 48, t as u8);
            for (c, fx) in row.fx.iter_mut().enumerate() {
                *fx = FxSlot { cmd: effects[(t * 48 + s * 3 + c) % effects.len()], val: 0x46 };
            }
        }
        p.chains[t].rows[0] = ChainRow { phrase: t as u8, transpose: 0 };
        p.song[0][t] = t as u8;
    }
    p
}

#[test]
fn playing_never_touches_the_allocator() {
    use InstrumentKind::*;
    let kinds = [(Macrosynth, 0), (Macrosynth, 24), (Macrosynth, 40), (Macrosynth, 48), (Macrosynth, 53), (Wavsynth, 0),
        (Chiptune, 0), (Rings, 0), (Analog, 0), (Sampler, 0)];
    for (kind, shape) in kinds {
        let p = busy_song(kind, shape);
        let mut engine = AudioEngine::new(44100);
        engine.start_song(&p, 0);
        assert_eq!(allocations(&mut engine, &p, 130), 0, "{kind:?} from {shape}");
    }
}

#[test]
fn a_preview_that_ends_is_left_for_another_thread_to_free() {
    let p = Project::default();
    let mut engine = AudioEngine::new(44100);
    let tone: Vec<f32> = (0..3000).map(|i| (i as f32 * 0.05).sin()).collect();
    assert!(engine.preview_sample(SampleBuffer::from_mono("TONE", 44100, &tone)).is_none());
    assert_eq!(allocations(&mut engine, &p, 10), 0);
    assert!(engine.stop_preview().is_some());
}
