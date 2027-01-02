pub mod demo;
pub mod fx;
pub mod import;
pub mod io;
pub mod model;
pub mod patch;
pub mod perform;
pub mod relink;
pub mod sequencer;
pub mod slicer;
pub mod song_end;

#[cfg(test)]
mod tests {
    use super::fx::{FxCmd, FxSlot};
    use super::io::{create_demo_project, load_project, save_project};
    use super::model::{Project, EMPTY_U8};
    use super::sequencer::{SeqEvent, Sequencer};

    #[test]
    fn beat_sync_rate_locks_140bpm_break_to_128bpm_song() {
        // 1 bar at 140 BPM @ 44100 Hz = 75600 frames
        let sample_frames = (44100.0 * 4.0 * 60.0 / 140.0) as usize;
        // Target: 16 lines at 128 BPM (6 ticks/line -> 96 ticks/bar -> 82687.5 frames)
        let rate = Project::beat_sync_rate(sample_frames, 16, 128.0, 6.0, 44100);
        let expected = 128.0 / 140.0;
        assert!(
            (rate - expected).abs() < 0.001,
            "rate={rate}, expected={expected}"
        );
    }

    #[test]
    fn sequencer_emits_notes_arp_and_retrigger() {
        let mut p = create_demo_project(44100);
        let mut seq = Sequencer::new(44100);
        let mut events = Vec::new();
        seq.start_song(&p, 0, &mut events);
        // Advance 2 seconds of audio
        seq.advance_frames(&p, 88200, &mut events);

        let note_ons = events
            .iter()
            .filter(|e| matches!(e, SeqEvent::NoteOn { .. }))
            .count();
        let pitch_mods = events
            .iter()
            .filter(|e| matches!(e, SeqEvent::SetPitch { .. }))
            .count();
        assert!(note_ons >= 15, "expected many NoteOn events, got {note_ons}");
        assert!(pitch_mods >= 10, "expected ARP/VIB pitch events, got {pitch_mods}");

        // Verify PRB 00 suppresses notes cleanly
        p.phrases[0].rows[0].fx[1] = FxSlot::new(FxCmd::Prb, 0x00);
        let mut ev2 = Vec::new();
        seq.start_phrase(&p, 0, 0, &mut ev2);
        assert!(
            ev2.iter().all(|e| !matches!(e, SeqEvent::NoteOn { track: 0, .. })),
            "PRB 00 should prevent note trigger"
        );
    }

    #[test]
    fn a_chain_loops_on_its_own_from_the_row_it_starts_on() {
        let mut p = create_demo_project(48000);
        for (row, phrase) in [(0, 1), (1, 0), (2, 1), (3, EMPTY_U8)] {
            p.chains[9].rows[row].phrase = phrase;
        }
        let mut ev = Vec::new();
        // An empty row starts from the top
        for (from, want) in [(0, [0, 1, 2, 0]), (1, [1, 2, 0, 1]), (3, [0, 1, 2, 0])] {
            let mut seq = Sequencer::new(48000);
            seq.start_chain(&p, 2, 0, 9, from, &mut ev);
            for row in want {
                let heads = seq.playheads();
                assert_eq!((heads[2].chain, heads[2].chain_row), (9, row));
                assert_eq!(heads[2].phrase, p.chains[9].rows[row].phrase);
                assert!(heads.iter().enumerate().all(|(t, h)| h.active == (t == 2)), "only its own track plays");
                while seq.playheads()[2].chain_row == row {
                    ev.clear();
                    seq.advance_frames(&p, 64, &mut ev);
                }
            }
        }
    }

    #[test]
    fn save_and_load_round_trip() {
        let p = create_demo_project(44100);
        let tmp = std::env::temp_dir().join("domtracker_test_roundtrip.dtr");
        save_project(&p, &tmp).expect("save failed");
        let loaded = load_project(&tmp).expect("load failed");
        let _ = std::fs::remove_file(&tmp);

        assert_eq!(loaded.name, p.name);
        assert!((loaded.bpm - p.bpm).abs() < 0.01);
        assert_eq!(loaded.song[0], p.song[0]);
        assert_eq!(loaded.phrases[0].rows[0].note, p.phrases[0].rows[0].note);
        assert_eq!(loaded.phrases[5].rows[14].fx[1], p.phrases[5].rows[14].fx[1]);
        assert_eq!(loaded.instruments[3].sync_lines, 16);
        assert_eq!(loaded.song[1][0], EMPTY_U8);
    }

    #[test]
    fn bundle_project_exports_samples_and_reloads_portably() {
        let mut p = create_demo_project(44100);
        p.transpose = -3;
        p.playtime_secs = 420;
        let dir = std::env::temp_dir().join("domtracker_bundle_test");
        let _ = std::fs::remove_dir_all(&dir);

        let dtr = super::io::bundle_project(&p, &dir).expect("bundle failed");
        assert!(dtr.is_file());
        assert!(dir.join("samples").join("03_BRK140.wav").is_file());

        let reloaded = load_project(&dtr).expect("reload bundle failed");
        assert_eq!(reloaded.transpose, -3);
        assert_eq!(reloaded.playtime_secs, 420);
        assert_eq!(reloaded.samples.len(), 1);
        assert!(reloaded.samples[0].frames() > 10000);
        assert_eq!(reloaded.instruments[3].sample_slot, Some(0));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_keeps_every_editable_field() {
        let mut p = create_demo_project(44100);
        p.instruments[3].play_mode = super::model::SamplePlayMode::PingPong;
        p.instruments[3].set_slice_starts(vec![0, 0x1234, 0x1_0000]);
        p.instruments[3].set_slice_shape(
            1,
            super::model::SliceShape { stop: true, reverse: true, volume: 0xC0, pitch: -24, fade: -0x7F },
        );
        p.instruments[3].set_slice_shape(2, super::model::SliceShape { fade: 0x20, ..Default::default() });
        (p.instruments[3].loop_start, p.instruments[3].loop_end) = (0x0123, 0x1_4567);
        p.instruments[1].transpose = -7;
        (p.instruments[1].env_sustain, p.instruments[1].env_release) = (0x80, 0x90);
        (p.instruments[1].mods[1].sustain, p.instruments[1].mods[1].release) = (0x11, 0x22);
        p.instruments[1].default_table = 0x0A;
        p.instruments[2].oscs[1] =
            super::model::Osc { wave: super::model::OscWave::Noise, level: 0x12, tune: -24, fine: 33 };
        p.instruments[2].fm = [0x40, 0xFF];
        (p.instruments[2].damp, p.instruments[2].position) = (0x12, 0xFE);
        p.instruments[1].harmonic = 0x17;
        p.instruments[2].mods[0].dest = super::model::ModDest::Fm;
        p.grooves[2].steps[0] = 8;
        p.mixer.track_volume[4] = 0x33;
        (p.mixer.track_pan[0], p.mixer.track_pan[7]) = (0x00, 0xFF);
        (p.mixer.duck_by[1], p.mixer.duck_amount[1], p.mixer.duck_by[7]) = (8, 0x44, 1);
        assert!(!p.same_content(&create_demo_project(44100)));
        p.mixer.delay_time = 5;
        p.phrases[0].rows[1].note = super::model::NOTE_OFF;
        let tmp = std::env::temp_dir().join("domtracker_test_full_roundtrip.dtr");
        save_project(&p, &tmp).expect("save failed");
        let l = load_project(&tmp).expect("load failed");
        let _ = std::fs::remove_file(&tmp);

        assert_eq!(l.instruments, p.instruments);
        assert_eq!(l.grooves, p.grooves);
        assert_eq!(l.mixer, p.mixer);
        assert_eq!(l.phrases, p.phrases);
        assert_eq!(l.samples.len(), 1);
    }

    #[test]
    fn slices_keep_how_they_play_when_the_sample_is_sliced_again() {
        use super::model::{Instrument, SliceShape};
        let loud = SliceShape { volume: 0xFF, ..Default::default() };
        let mut inst = Instrument::default();
        inst.set_equal_slices(4);
        inst.set_slice_shape(2, loud);
        // Halfway is slice 4 of 8, and there again among hits
        inst.reslice(1600, |i| i.set_equal_slices(8));
        assert_eq!((inst.slice_shape(4), inst.slice_shape(2)), (loud, SliceShape::default()));
        inst.reslice(1600, |i| i.set_slice_starts(vec![0, 800, 900]));
        assert_eq!((inst.slice_shape(1), inst.slice_shapes.len()), (loud, 2));
        // Numbers past the last slice start again, as `SLC` does
        assert_eq!((inst.slice_shape(4), inst.slice_end(4, 1600)), (loud, Some(900.0)));
        inst.set_slice_shape(1, SliceShape::default());
        assert!(inst.slice_shapes.is_empty());
        inst.set_equal_slices(0);
        assert_eq!((inst.slice_shape(1), inst.slice_end(1, 1600)), (SliceShape::default(), None));
    }

    #[test]
    fn songs_without_slice_starts_keep_their_equal_slices() {
        let p = create_demo_project(44100);
        let tmp = std::env::temp_dir().join("domtracker_test_equal_slices.dtr");
        save_project(&p, &tmp).expect("save failed");
        let text = std::fs::read_to_string(&tmp).unwrap();
        assert!(!text.contains("\nSL "), "only songs that use them get the new line");
        assert!(!text.contains("\nLP "), "and the same for loop points");
        assert!(!text.contains("\nSS "), "and for how slices play");
        let l = load_project(&tmp).expect("load failed");
        assert_eq!((l.instruments[3].slices, l.instruments[3].slice_starts.len()), (16, 0));
        assert_eq!(l.instruments[3].slice_frame(4, 1600), Some(400.0));

        // Damaged lines fall back to equal slices too
        for bad in ["SL 03", "SL 03 10 zz", "SL 03 20 10", "SL FF 0", "SL 03 5 5"] {
            std::fs::write(&tmp, format!("{text}{bad}\n")).unwrap();
            let l = load_project(&tmp).expect("load failed");
            assert!(l.instruments[3] == p.instruments[3], "{bad}");
        }
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn every_instrument_kind_survives_a_save() {
        use crate::model::InstrumentKind;
        let mut p = crate::model::Project::default();
        let mut kind = InstrumentKind::None;
        for i in 0..InstrumentKind::ALL.len() {
            p.instruments[i].kind = kind;
            p.instruments[i].shape = 5;
            kind = kind.step(1);
        }
        assert_eq!(kind, InstrumentKind::None, "cover every kind");
        let path = std::env::temp_dir().join("domtracker_kinds_test.dtr");
        crate::io::save_project(&p, &path).unwrap();
        let q = crate::io::load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        for i in 1..InstrumentKind::ALL.len() {
            assert_eq!(q.instruments[i].kind, p.instruments[i].kind);
            assert_eq!(q.instruments[i].shape, 5);
        }
    }

    #[test]
    fn every_fx_is_named_and_its_value_explained() {
        for &c in FxCmd::ALL {
            assert!((1..=17).contains(&c.name().len()), "{}", c.code());
            assert!(c.xy_labels().is_none_or(|(x, y)| x.len() <= 9 && y.len() <= 9), "{}", c.code());
            assert_eq!(c.value_note().is_empty(), c.xy_labels().is_some(), "{}", c.code());
            assert!(c.value_note().lines().all(|l| l.len() <= 22), "{}", c.code());
            assert_eq!(c.xy_labels().is_some(), c.help().contains(" XY:"), "{}", c.code());
        }
        // The picker has room for 14 rows, and scrolls only when there's no instrument to go by
        use super::model::InstrumentKind::*;
        for kind in [Macrosynth, Rings, Analog, Chiptune, Sampler] {
            for group in super::fx::FxCategory::ALL {
                let fits = |c: &&FxCmd| c.category_for(Some(kind)) == group && c.check_available(Some(kind), false).is_ok();
                let n = FxCmd::ALL.iter().filter(fits).count();
                assert!(n <= 14, "{kind:?} has {n} in {}", group.name());
            }
        }
    }

    #[test]
    fn the_combs_values_are_notes() {
        assert_eq!(FxCmd::Cmb.note_name(60).as_deref(), Some("C-4"));
        assert_eq!(FxCmd::Rsn.note_name(0x30).as_deref(), Some("C-3"));
        assert_eq!((FxCmd::Cmb.note_name(0), FxCmd::Cmf.note_name(60)), (None, None));
        assert_eq!(FxCmd::Cmb.step_val(60, true, true), 72);
        assert_eq!(FxCmd::Cmb.step_val(0x7F, true, false), 0x7F);
        assert_eq!(FxCmd::Cut.step_val(0x20, false, true), 0x10);
        use super::perform::FxMove;
        for cmd in [FxCmd::Cmb, FxCmd::Rsn] {
            for &(name, val) in FxMove::ALL[FxMove::index_of(cmd)].amounts {
                assert_eq!(cmd.note_name(val).as_deref(), Some(name));
            }
        }
    }

    /// Up and down were once separate commands; songs saved with them must still open.
    #[test]
    fn old_up_and_down_effects_load_as_the_centered_ones() {
        let path = std::env::temp_dir().join("domtracker_old_fx_test.dtr");
        let song = "DOMTRACKER 1\nPH 00 0 3C 60 00 SLU 10 SLD 20 RPU 23\nTB 00 0 0 FF RPD 23 SLU FF SLD FF\n\
                    PH 00 1 3C 60 00 RPU C4 RPD C0 RPD 80\nPH 00 2 3C 60 00 RPU 00 RPD 00 SLU 00\n";
        std::fs::write(&path, song).unwrap();
        let p = crate::io::load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let vals = |fx: [FxSlot; 3], cmds: [FxCmd; 3]| {
            assert_eq!(fx.map(|f| f.cmd), cmds);
            fx.map(|f| f.val)
        };
        use FxCmd::{Psl, Rpt};
        let rows = &p.phrases[0].rows;
        assert_eq!(vals(rows[0].fx, [Psl, Psl, Rpt]), [0x90, 0x60, 0xA3]);
        assert_eq!(vals(p.tables[0].rows[0].fx, [Rpt, Psl, Psl]), [0x63, 0xFF, 0x00]);
        // Repeats reach 7 semitones up and 8 down, and none of them may turn into "off"
        assert_eq!(vals(rows[1].fx, [Rpt; 3]), [0xF4, 0x01, 0x01]);
        assert_eq!(vals(rows[2].fx, [Rpt, Rpt, Psl]), [0x80; 3]);
    }

    #[test]
    fn centered_effects_go_up_above_80_and_down_below() {
        let play = |cmd, val| {
            let mut p = Project::default();
            p.instruments[0].kind = crate::model::InstrumentKind::Analog;
            let row = &mut p.phrases[0].rows[0];
            (row.note, row.instrument, row.fx[0]) = (60, 0, FxSlot::new(cmd, val));
            let mut seq = Sequencer::new(48000);
            let mut ev = Vec::new();
            seq.start_phrase(&p, 0, 0, &mut ev);
            seq.advance_frames(&p, 5000, &mut ev);
            ev
        };
        let pitch = |val| {
            play(FxCmd::Psl, val).iter().rev().find_map(|e| match e {
                SeqEvent::SetPitch { note, .. } => Some(*note),
                _ => None,
            })
        };
        assert!(pitch(0x90).unwrap() > 60.0 && pitch(0x70).unwrap() < 60.0);
        assert_eq!(pitch(0x90).unwrap() - 60.0, 60.0 - pitch(0x70).unwrap());
        assert!(pitch(0x80).is_none_or(|n| n == 60.0));

        let repeat = |val| {
            play(FxCmd::Rpt, val).iter().find_map(|e| match e {
                SeqEvent::RollerFx { cmd: FxCmd::Rpt, val, .. } => Some(*val),
                _ => None,
            })
        };
        // Anywhere in the center is off, whatever the length
        assert_eq!([0x80, 0x83, 0x00].map(repeat), [Some(0); 3]);
        assert_eq!([0x73, 0x93].map(repeat), [Some(0x73), Some(0x93)]);
    }

    use super::model::TRACK_COUNT;
    use super::perform::{Bend, FxMove, LiveFx, Quantize, StepPos};

    const FRAMES_PER_TICK: usize = 1000;

    /// The demo song plus the FX most likely to leak out of a bend, at exactly 1000 frames a tick.
    fn perform_song() -> (Project, Sequencer) {
        let mut p = create_demo_project(48000);
        p.bpm = 120.0;
        p.phrases[0].rows[4].fx[2] = FxSlot::new(FxCmd::Prb, 0x80);
        p.phrases[0].rows[5].fx[1] = FxSlot::new(FxCmd::Stu, 0x30);
        p.phrases[0].rows[5].fx[2] = FxSlot::new(FxCmd::Cru, 0x66);
        p.phrases[0].rows[7].fx[1] = FxSlot::new(FxCmd::Fxo, 0x00);
        (p, Sequencer::new(48000))
    }

    fn run_steps(seq: &mut Sequencer, p: &Project, steps: usize) -> Vec<SeqEvent> {
        let mut ev = Vec::new();
        seq.advance_frames(p, steps * 6 * FRAMES_PER_TICK, &mut ev);
        ev
    }

    fn rows(seq: &mut Sequencer, p: &Project, track: usize, steps: usize) -> Vec<usize> {
        (0..steps)
            .map(|_| {
                run_steps(seq, p, 1);
                seq.playhead(track).phrase_row
            })
            .collect()
    }

    #[test]
    fn released_bends_rejoin_the_song_as_if_nothing_happened() {
        for bend in Bend::LOOPS.into_iter().chain([Bend::Reverse]) {
            let (p, mut plain) = perform_song();
            let (_, mut played) = perform_song();
            for seq in [&mut plain, &mut played] {
                seq.start_song(&p, 0, &mut Vec::new());
                run_steps(seq, &p, 6);
            }
            for t in 0..TRACK_COUNT {
                played.set_bend(t, Some(bend));
            }
            run_steps(&mut plain, &p, 13);
            run_steps(&mut played, &p, 13);
            for t in 0..TRACK_COUNT {
                played.set_bend(t, None);
            }
            run_steps(&mut plain, &p, 1);
            run_steps(&mut played, &p, 1);
            // Two full passes, including PRB rolls and latched FX
            assert_eq!(run_steps(&mut plain, &p, 64), run_steps(&mut played, &p, 64), "{bend:?}");
        }
    }

    #[test]
    fn loops_repeat_the_last_steps_while_other_tracks_and_the_ghost_move_on() {
        let (p, mut seq) = perform_song();
        seq.start_song(&p, 0, &mut Vec::new());
        run_steps(&mut seq, &p, 6); // now on row 6
        seq.set_bend(0, Some(Bend::Loop(3)));
        assert_eq!(rows(&mut seq, &p, 0, 7), [4, 5, 6, 4, 5, 6, 4]);
        assert_eq!(seq.playhead(0).bend, Some(Bend::Loop(3)));
        assert_eq!(seq.playhead(0).ghost.phrase_row, 13);
        assert_eq!(seq.playhead(1).phrase_row, 13);
        // Shortening the loop keeps the same material
        seq.set_bend(0, Some(Bend::Loop(1)));
        assert_eq!(rows(&mut seq, &p, 0, 2), [6, 6]);
        seq.set_bend(0, None);
        assert_eq!(rows(&mut seq, &p, 0, 2), [0, 1]);
        assert_eq!(seq.playhead(0).bend, None);
    }

    #[test]
    fn reverse_walks_back_through_phrases_and_wraps_the_song_block() {
        let (p, mut seq) = perform_song();
        seq.start_song(&p, 0, &mut Vec::new());
        run_steps(&mut seq, &p, 17); // chain 0 is phrases 0 and 1: now phrase 1, row 1
        assert_eq!((seq.playhead(0).phrase, seq.playhead(0).phrase_row), (1, 1));
        seq.set_bend(0, Some(Bend::Reverse));
        assert_eq!(rows(&mut seq, &p, 0, 3), [0, 15, 14]);
        assert_eq!(seq.playhead(0).phrase, 0);
        run_steps(&mut seq, &p, 15); // past the top of the song
        assert_eq!((seq.playhead(0).phrase, seq.playhead(0).phrase_row), (1, 15));
    }

    #[test]
    fn effects_latched_inside_a_loop_do_not_outlive_it() {
        let (p, mut seq) = perform_song();
        seq.start_song(&p, 0, &mut Vec::new());
        run_steps(&mut seq, &p, 6); // STU and CRU went on at row 5; FXO is waiting at row 7
        seq.set_bend(0, Some(Bend::Loop(2)));
        run_steps(&mut seq, &p, 6);
        seq.set_bend(0, None);
        let ev = run_steps(&mut seq, &p, 1);
        for cmd in [FxCmd::Stu, FxCmd::Cru] {
            assert!(ev.contains(&SeqEvent::RollerFx { track: 0, cmd, val: 0 }), "{cmd:?} stuck on");
        }
    }

    /// Runs one step at a time and returns the Roller events for track 0.
    fn roller(seq: &mut Sequencer, p: &Project, steps: usize) -> Vec<(FxCmd, u8)> {
        run_steps(seq, p, steps)
            .iter()
            .filter_map(|e| match *e {
                SeqEvent::RollerFx { track: 0, cmd, val } => Some((cmd, val)),
                _ => None,
            })
            .collect()
    }

    /// An effect on PERFORM as it starts out, apart from its amount.
    fn live_at(cmd: FxCmd, amount: usize) -> LiveFx {
        let id = FxMove::index_of(cmd);
        FxMove::live(id, amount, FxMove::ALL[id].shape_default)
    }

    fn live(cmd: FxCmd) -> LiveFx {
        live_at(cmd, FxMove::ALL[FxMove::index_of(cmd)].default)
    }

    fn live_now(seq: &Sequencer, track: usize) -> Vec<LiveFx> {
        seq.playhead(track).fx.into_iter().flatten().collect()
    }

    #[test]
    fn live_effects_have_valid_settings_and_never_send_off() {
        for (id, m) in FxMove::ALL.iter().enumerate() {
            assert!(m.default < m.amounts.len() && m.shape_default <= m.shapes.len().saturating_sub(1), "{}", m.name);
            assert_eq!(m.shape_name.is_empty(), m.shapes.is_empty(), "{}", m.name);
            assert_eq!(FxMove::index_of(m.cmd), id, "{} is listed twice", m.name);
            for (amount, &(_, a)) in m.amounts.iter().enumerate() {
                for shape in 0..m.shapes.len().max(1) {
                    let val = FxMove::live(id, amount, shape).val();
                    assert!(val != 0, "{}", m.name);
                    if let (Some(s), None) = (m.shapes.get(shape), m.shape_cmd) {
                        assert_eq!(a & s.1, 0, "{}: its settings share a digit", m.name);
                    }
                }
            }
        }
    }

    #[test]
    fn live_effects_leave_no_trace_with_or_without_a_bend() {
        for (id, m) in FxMove::ALL.iter().enumerate() {
            for (amount, bend) in (0..m.amounts.len()).flat_map(|i| [(i, None), (i, Some(Bend::Loop(3)))]) {
                let fx = FxMove::live(id, amount, amount % m.shapes.len().max(1));
                let (p, mut plain) = perform_song();
                let (_, mut played) = perform_song();
                for seq in [&mut plain, &mut played] {
                    seq.start_song(&p, 0, &mut Vec::new());
                    run_steps(seq, &p, 4);
                }
                for t in 0..TRACK_COUNT {
                    played.set_bend(t, bend);
                    played.set_fx(t, fx, true);
                }
                let ev = run_steps(&mut played, &p, 1);
                assert!(ev.contains(&SeqEvent::RollerFx { track: 0, cmd: fx.cmd(), val: fx.val() }));
                assert_eq!((played.playhead(0).bend, live_now(&played, 0)), (bend, vec![fx]));
                run_steps(&mut played, &p, 14);
                run_steps(&mut plain, &p, 15);
                for t in 0..TRACK_COUNT {
                    played.set_bend(t, None);
                    played.set_fx(t, fx, false);
                }
                run_steps(&mut plain, &p, 1);
                let ev = run_steps(&mut played, &p, 1);
                assert!(ev.contains(&SeqEvent::RollerFx { track: 0, cmd: fx.cmd(), val: 0 }));
                assert_eq!(run_steps(&mut plain, &p, 64), run_steps(&mut played, &p, 64), "{fx:?}");
            }
        }
    }

    #[test]
    fn freeze_plays_on_six_tracks_at_most() {
        let (mut p, mut seq) = perform_song();
        for t in 0..TRACK_COUNT {
            p.song[0][t] = 0;
        }
        seq.start_song(&p, 0, &mut Vec::new());
        let freeze = |amount| FxMove::live(FxMove::index_of(FxCmd::Frz), amount, 0);
        let frozen = |seq: &Sequencer| (0..TRACK_COUNT).filter(|&t| seq.playhead(t).fx[freeze(0).id as usize].is_some()).collect::<Vec<_>>();
        let taken: Vec<bool> = (0..TRACK_COUNT).map(|t| seq.set_fx(t, freeze(1), true)).collect();
        assert_eq!(taken, [true, true, true, true, true, true, false, false]);
        run_steps(&mut seq, &p, 2);
        assert_eq!(frozen(&seq), [0, 1, 2, 3, 4, 5]);
        assert!(seq.set_fx(5, freeze(2), true), "one that's playing can still change");
        assert!(seq.set_fx(7, freeze(1), false), "letting go is never refused");
        assert!(seq.set_fx(2, freeze(1), false) && seq.set_fx(7, freeze(1), true), "its place is free at once");
        run_steps(&mut seq, &p, 2);
        assert_eq!(frozen(&seq), [0, 1, 3, 4, 5, 7]);
        let gate = FxMove::live(FxMove::index_of(FxCmd::Gat), 1, 0);
        assert!((0..TRACK_COUNT).all(|t| seq.set_fx(t, gate, true)), "the others have no limit");
    }

    #[test]
    fn live_effects_stack_and_each_ends_on_its_own() {
        let (mut p, mut seq) = perform_song();
        // Nothing of the song's own to come back to
        p.phrases.iter_mut().flat_map(|ph| &mut ph.rows).for_each(|r| r.fx = Default::default());
        seq.start_song(&p, 0, &mut Vec::new());
        let [gate, echo] = [FxCmd::Gat, FxCmd::Eht].map(live);
        seq.set_fx(0, gate, true);
        seq.set_fx(0, echo, true);
        assert_eq!(roller(&mut seq, &p, 1), [(FxCmd::Gat, 0x48), (FxCmd::Eht, 0xC0)]);
        assert_eq!(live_now(&seq, 0), [gate, echo]);
        seq.set_fx(0, gate, false);
        assert_eq!(roller(&mut seq, &p, 1), [(FxCmd::Gat, 0)]);
        assert_eq!(live_now(&seq, 0), [echo]);

        // Only one time effect is heard: the last pressed, whichever is listed first. The other
        // comes back when it ends.
        for (first, second) in [(FxCmd::Tps, FxCmd::Frz), (FxCmd::Frz, FxCmd::Tps)] {
            let [a, b] = [first, second].map(live);
            seq.set_fx(0, a, true);
            assert!(roller(&mut seq, &p, 1).contains(&(a.cmd(), a.val())));
            seq.set_fx(0, b, true);
            assert!(roller(&mut seq, &p, 1).contains(&(b.cmd(), b.val())));
            seq.set_fx(0, b, false);
            assert!(roller(&mut seq, &p, 1).contains(&(a.cmd(), a.val())));
            seq.set_fx(0, a, false);
            assert!(roller(&mut seq, &p, 1).contains(&(a.cmd(), 0)));
        }
    }

    #[test]
    fn a_comb_played_live_brings_its_own_ring() {
        let (p, mut seq) = perform_song();
        seq.start_song(&p, 0, &mut Vec::new());
        let id = FxMove::index_of(FxCmd::Cmb);
        let long = FxMove::ALL[id].shapes.len() - 1;
        seq.set_fx(0, FxMove::live(id, 12, long), true);
        assert_eq!(roller(&mut seq, &p, 1), [(FxCmd::Cmb, 0x30), (FxCmd::Cmf, 0xFF)]);
        seq.set_fx(0, FxMove::live(id, 12, 0), true);
        assert_eq!(roller(&mut seq, &p, 1), [(FxCmd::Cmf, 0)], "back to the song's");
    }

    #[test]
    fn live_filter_sweeps_restart_at_their_own_length_until_released() {
        for (cmd, shape, amount, steps) in [(FxCmd::Lps, 1), (FxCmd::Hps, 6)]
            .into_iter()
            .flat_map(|(cmd, shape)| [2, 4, 8, 16].into_iter().enumerate().map(move |(i, n)| (cmd, shape, i, n)))
        {
            for bend in [None, Some(Bend::Loop(3))] {
                let (p, mut seq) = perform_song();
                seq.start_song(&p, 0, &mut Vec::new());
                let fx = FxMove::live(FxMove::index_of(FxCmd::Lps), amount, shape);
                seq.set_bend(0, bend);
                seq.set_fx(0, fx, true);
                let starts: Vec<usize> = (0..33)
                    .filter(|_| roller(&mut seq, &p, 1).contains(&(cmd, fx.val())))
                    .collect();
                let expected: Vec<usize> = (0..33).step_by(steps).collect();
                assert_eq!(starts, expected, "{} {bend:?}", fx.amount());

                seq.set_fx(0, fx, false);
                let after = roller(&mut seq, &p, 33);
                let sweeps: Vec<_> = after.iter().filter(|e| e.0 == cmd).collect();
                assert_eq!(sweeps, [&(cmd, 0)], "{} {bend:?}", fx.amount());
            }
        }
    }

    #[test]
    fn the_live_filter_swaps_lowpass_for_highpass_as_it_is_shaped() {
        let (p, mut seq) = perform_song();
        seq.start_song(&p, 0, &mut Vec::new());
        let id = FxMove::index_of(FxCmd::Lps);
        let sent = |seq: &mut Sequencer, shape| {
            seq.set_fx(0, FxMove::live(id, 2, shape), true);
            roller(seq, &p, 1)
        };
        assert_eq!(sent(&mut seq, 3), [(FxCmd::Lps, 0x6B)]);
        assert_eq!(sent(&mut seq, 4), [(FxCmd::Lps, 0), (FxCmd::Hps, 0x3B)]);
        assert_eq!(sent(&mut seq, 3), [(FxCmd::Lps, 0x6B), (FxCmd::Hps, 0)]);
    }

    #[test]
    fn releasing_a_live_effect_restores_the_phrases_own() {
        // Track 1's phrase has STU 30 and CRU 66 on row 5, and FXO on row 7
        let (p, mut seq) = perform_song();
        seq.start_song(&p, 0, &mut Vec::new());
        run_steps(&mut seq, &p, 5);
        seq.set_fx(0, live(FxCmd::Cru), true);
        assert_eq!(roller(&mut seq, &p, 1), [(FxCmd::Cru, 0xA8)]);
        seq.set_fx(0, live(FxCmd::Cru), false);
        assert_eq!(roller(&mut seq, &p, 1), [(FxCmd::Cru, 0x66), (FxCmd::Fxo, 0)]);
    }

    #[test]
    fn the_phrase_cannot_cancel_a_live_effect() {
        let (p, mut seq) = perform_song();
        seq.start_song(&p, 0, &mut Vec::new());
        run_steps(&mut seq, &p, 3);
        // A phrase's STU would replace a tape stop, but its CRU can play alongside
        seq.set_fx(0, live(FxCmd::Tps), true);
        assert_eq!(roller(&mut seq, &p, 1), [(FxCmd::Tps, 0x04)]);
        assert_eq!(roller(&mut seq, &p, 2), [(FxCmd::Cru, 0x66)]);
        // FXO clears the phrase's effects only
        assert_eq!(roller(&mut seq, &p, 1), [(FxCmd::Cru, 0)]);
        // Swapping one effect for another
        seq.set_fx(0, live(FxCmd::Tps), false);
        seq.set_fx(0, live(FxCmd::Gat), true);
        assert_eq!(roller(&mut seq, &p, 1), [(FxCmd::Tps, 0), (FxCmd::Gat, 0x48)]);
    }

    #[test]
    fn rolls_stutter_one_step_and_keep_the_playhead_on_it() {
        let (p, mut seq) = perform_song();
        seq.start_song(&p, 0, &mut Vec::new());
        run_steps(&mut seq, &p, 5); // STU 30 and CRU 66 have just gone on
        seq.set_bend(0, Some(Bend::Loop(1)));
        assert_eq!(rows(&mut seq, &p, 0, 2), [5, 5]);
        // The looped step's own STU doesn't replace the roll
        seq.set_bend(0, Some(Bend::Roll(2)));
        assert_eq!(roller(&mut seq, &p, 3), [(FxCmd::Stu, 0x40), (FxCmd::Cru, 0x66), (FxCmd::Cru, 0x66), (FxCmd::Cru, 0x66)]);
        assert_eq!(seq.playhead(0).phrase_row, 5);
        seq.set_bend(0, Some(Bend::Roll(4)));
        assert_eq!(roller(&mut seq, &p, 1)[0], (FxCmd::Stu, 0x50));
        // A live time effect takes over from the roll, and gives it back
        seq.set_fx(0, live(FxCmd::Tps), true);
        assert_eq!(roller(&mut seq, &p, 1)[0], (FxCmd::Tps, 0x04));
        seq.set_fx(0, live(FxCmd::Tps), false);
        assert_eq!(roller(&mut seq, &p, 1)[0], (FxCmd::Stu, 0x50));
        // Home is past the FXO on row 7, so everything goes off
        seq.set_bend(0, None);
        let ev = roller(&mut seq, &p, 1);
        assert!(ev.contains(&(FxCmd::Stu, 0)) && ev.contains(&(FxCmd::Cru, 0)), "{ev:?}");
    }

    #[test]
    fn the_32nd_roll_starts_on_an_eighth_and_repeats_the_step_there() {
        let roll = Some(Bend::Roll(2));
        // (steps played before pressing, rows heard after)
        for (before, heard) in [(6, [7, 8, 8]), (7, [8, 8, 8])] {
            let (p, mut seq) = perform_song();
            seq.start_song(&p, 0, &mut Vec::new());
            run_steps(&mut seq, &p, before);
            seq.set_bend(0, roll);
            assert_eq!(rows(&mut seq, &p, 0, 3), heard);
            assert_eq!(seq.playhead(0).bend, roll);
        }
        // Let go before the 1/8 note, it still plays one step there and comes home
        let (p, mut seq) = perform_song();
        seq.start_song(&p, 0, &mut Vec::new());
        run_steps(&mut seq, &p, 6);
        seq.set_bend(0, roll);
        assert!(!roller(&mut seq, &p, 1).contains(&(FxCmd::Stu, 0x40)));
        seq.set_bend(0, None);
        assert_eq!(roller(&mut seq, &p, 1)[0], (FxCmd::Stu, 0x40));
        run_steps(&mut seq, &p, 1);
        assert_eq!((seq.playhead(0).bend, seq.playhead(0).phrase_row), (None, 9));
        // Turned down from a loop, the loop goes on until the 1/8 note
        run_steps(&mut seq, &p, 1); // row 10
        seq.set_bend(0, Some(Bend::Loop(1)));
        run_steps(&mut seq, &p, 2); // home is on row 12
        seq.set_bend(0, roll);
        run_steps(&mut seq, &p, 1);
        assert_eq!(seq.playhead(0).bend, Some(Bend::Loop(1)));
        run_steps(&mut seq, &p, 1);
        assert_eq!((seq.playhead(0).bend, seq.playhead(0).phrase_row), (roll, 10));
        // The 1/16 loop still starts on the very next step
        let (p, mut seq) = perform_song();
        seq.start_song(&p, 0, &mut Vec::new());
        run_steps(&mut seq, &p, 6);
        seq.set_bend(0, Some(Bend::Loop(1)));
        assert_eq!(rows(&mut seq, &p, 0, 2), [6, 6]);
    }

    #[test]
    fn live_effects_tap_latch_regroup_and_end_on_launch() {
        let (p, mut seq) = perform_song();
        let gate = live(FxCmd::Gat);
        seq.start_song(&p, 0, &mut Vec::new());
        seq.set_fx(0, gate, true);
        seq.set_fx(0, gate, false);
        assert_eq!(roller(&mut seq, &p, 1), [(FxCmd::Gat, 0x48)]);
        assert_eq!(roller(&mut seq, &p, 1), [(FxCmd::Gat, 0)]);

        let all = [gate, live(FxCmd::Eht)];
        for (t, fx) in [(0, all[0]), (0, all[1]), (1, all[0]), (1, all[1])] {
            seq.set_fx(t, fx, true);
        }
        run_steps(&mut seq, &p, 8);
        seq.regroup();
        run_steps(&mut seq, &p, 5); // row 15
        assert_eq!([live_now(&seq, 0), live_now(&seq, 1)], [all, all]);
        run_steps(&mut seq, &p, 1);
        assert_eq!([live_now(&seq, 0), live_now(&seq, 1)], [[], []]);

        seq.set_fx(0, gate, true);
        run_steps(&mut seq, &p, 1);
        seq.set_live(true);
        seq.launch(&p, 0, 1);
        let ev = roller(&mut seq, &p, 15);
        assert_eq!((ev.last(), live_now(&seq, 0)), (Some(&(FxCmd::Gat, 0)), vec![]));
        seq.stop(&mut Vec::new());
        seq.set_fx(0, gate, true);
        assert_eq!(live_now(&seq, 0), [], "nothing is playing");
    }

    #[test]
    fn regroup_brings_every_track_home_on_the_bar() {
        let (p, mut seq) = perform_song();
        seq.start_song(&p, 0, &mut Vec::new());
        run_steps(&mut seq, &p, 5);
        (0..2).for_each(|t| seq.set_bend(t, Some(Bend::Loop(3))));
        run_steps(&mut seq, &p, 4);
        seq.regroup();
        run_steps(&mut seq, &p, 6); // row 15, the last step of the bar
        assert!(seq.playhead(0).bend.is_some() && seq.playhead(1).bend.is_some());
        run_steps(&mut seq, &p, 1);
        for t in 0..2 {
            let h = seq.playhead(t);
            assert_eq!((h.bend, h.phrase_row, StepPos::of(&h)), (None, 0, h.ghost));
        }
    }

    #[test]
    fn a_tap_shorter_than_a_step_still_plays_one() {
        let (p, mut seq) = perform_song();
        seq.start_song(&p, 0, &mut Vec::new());
        run_steps(&mut seq, &p, 6);
        seq.set_bend(0, Some(Bend::Loop(1)));
        seq.set_bend(0, None);
        assert_eq!(rows(&mut seq, &p, 0, 2), [6, 8]);
        // Stopping forgets every bend
        seq.set_bend(0, Some(Bend::Reverse));
        seq.stop(&mut Vec::new());
        assert_eq!(seq.playhead(0).bend, None);
    }

    #[test]
    fn moves_wait_for_the_quantize_to_start_but_not_to_change_or_end() {
        let gate = |amount| FxMove::live(FxMove::index_of(FxCmd::Gat), amount, 0);
        let g = gate(0).id as usize;
        // Pressed on row 5, the first step each one starts on
        for (quantize, starts) in Quantize::ALL.into_iter().zip([6, 6, 8, 8, 16]) {
            let (p, mut seq) = perform_song();
            seq.start_song(&p, 0, &mut Vec::new());
            run_steps(&mut seq, &p, 5);
            seq.start_bend(0, Bend::Loop(2), quantize, 0);
            assert!(seq.start_fx(0, gate(0), quantize, 0));
            for step in 6..starts {
                run_steps(&mut seq, &p, 1);
                let h = seq.playhead(0);
                assert_eq!((h.bend, h.fx[g]), (None, None), "{quantize:?} on step {step}");
                assert_eq!((h.bend_waiting, h.fx_waiting[g].is_some()), (Some(Bend::Loop(2)), true));
            }
            // Changed while it waits, it still waits
            seq.set_bend(0, Some(Bend::Loop(3)));
            run_steps(&mut seq, &p, 1);
            let h = seq.playhead(0);
            assert_eq!((h.bend, h.fx[g]), (Some(Bend::Loop(3)), Some(gate(0))), "{quantize:?}");
            assert_eq!((h.bend_waiting, h.fx_waiting[g].is_some()), (None, false));
            // Once it plays, changing it is immediate, even by pressing it again. So is letting go
            seq.start_bend(0, Bend::Loop(1), quantize, 0);
            seq.start_fx(0, gate(1), quantize, 0);
            run_steps(&mut seq, &p, 1);
            let h = seq.playhead(0);
            assert_eq!((h.bend, h.fx[g]), (Some(Bend::Loop(1)), Some(gate(1))), "{quantize:?}");
            seq.set_bend(0, None);
            seq.set_fx(0, gate(1), false);
            run_steps(&mut seq, &p, 1);
            let h = seq.playhead(0);
            assert_eq!((h.bend, h.fx[g]), (None, None), "{quantize:?}");
        }
    }

    /// Plays up to `row` and then part of it, in pieces as short as the engine's.
    fn play_into(seq: &mut Sequencer, p: &Project, row: usize, frames: usize) {
        for _ in 0..(row * 6 * FRAMES_PER_TICK + frames) / 50 {
            seq.advance_frames(p, 50, &mut Vec::new());
        }
    }

    #[test]
    fn loops_end_with_the_step_they_were_pressed_for_and_keep_time() {
        const STEP: usize = 6 * FRAMES_PER_TICK;
        // Pressed a tenth into row 8, with the sequencer this far ahead of what is heard.
        // LOOP 3 then plays as if it had started right after the last of its steps
        for (ahead, heard) in [
            (0, [6, 7, 8, 6]),               // on row 8
            (STEP * 3 / 10, [6, 7, 8, 6]),   // late in row 7, so early for row 8
            (STEP * 6 / 10, [6, 7, 5, 6]),   // halfway through row 7
            (STEP * 16 / 10, [6, 4, 5, 6]),  // halfway through row 6
        ] {
            let (p, mut seq) = perform_song();
            seq.start_song(&p, 0, &mut Vec::new());
            play_into(&mut seq, &p, 8, STEP / 10);
            seq.start_bend(0, Bend::Loop(3), Quantize::Off, ahead);
            assert_eq!(rows(&mut seq, &p, 0, 4), heard, "{ahead}");
            seq.set_bend(0, None);
            assert_eq!(rows(&mut seq, &p, 0, 1), [13], "home is where it would have been");
        }
        // Pressed just before row 9, which plays and then repeats
        for (bend, heard) in [(Bend::Loop(1), [9, 9, 9]), (Bend::Loop(2), [9, 8, 9]), (Bend::Roll(4), [9, 9, 9])] {
            let (p, mut seq) = perform_song();
            seq.start_song(&p, 0, &mut Vec::new());
            play_into(&mut seq, &p, 8, STEP * 9 / 10);
            seq.start_bend(0, bend, Quantize::Off, 0);
            assert_eq!(rows(&mut seq, &p, 0, 3), heard, "{bend:?}");
        }
    }

    #[test]
    fn effects_start_at_once_and_a_tap_lasts_through_the_next_step() {
        const STEP: usize = 6 * FRAMES_PER_TICK;
        let fx = |cmd| FxMove::live(FxMove::index_of(cmd), 1, 1);
        // Halfway into row 8. A repeat catches the start of it
        for (cmd, catches) in [(FxCmd::Gat, None), (FxCmd::Stu, Some(STEP as u64 / 2 + 50))] {
            let (p, mut seq) = perform_song();
            seq.start_song(&p, 0, &mut Vec::new());
            play_into(&mut seq, &p, 8, STEP / 2);
            seq.start_fx(0, fx(cmd), Quantize::Off, 0);
            seq.set_fx(0, fx(cmd), false);
            let mut ev = Vec::new();
            seq.advance_frames(&p, 50, &mut ev);
            assert!(ev.contains(&SeqEvent::RollerFx { track: 0, cmd, val: fx(cmd).val() }), "{ev:?}");
            let caught = ev.iter().find_map(|e| match e {
                SeqEvent::RollerCatch { track: 0, frames_ago } => Some(*frames_ago),
                _ => None,
            });
            assert_eq!(caught, catches);
            let on = |seq: &Sequencer| seq.playhead(0).fx[fx(cmd).id as usize].is_some();
            run_steps(&mut seq, &p, 1);
            assert!(on(&seq));
            run_steps(&mut seq, &p, 1);
            assert!(!on(&seq));
        }
        // Just before a step, a repeat waits for it
        let (p, mut seq) = perform_song();
        seq.start_song(&p, 0, &mut Vec::new());
        play_into(&mut seq, &p, 8, STEP * 9 / 10);
        seq.start_fx(0, fx(FxCmd::Stu), Quantize::Off, 0);
        assert!(roller(&mut seq, &p, 0).is_empty());
        seq.advance_frames(&p, 50, &mut Vec::new());
        assert!(seq.playhead(0).fx[fx(FxCmd::Stu).id as usize].is_none());
        assert!(roller(&mut seq, &p, 1).iter().any(|e| e.0 == FxCmd::Stu));
    }

    #[test]
    fn a_quantized_tap_plays_one_step_and_regroup_calls_it_off() {
        for regroup in [false, true] {
            let (p, mut seq) = perform_song();
            seq.start_song(&p, 0, &mut Vec::new());
            run_steps(&mut seq, &p, 6);
            seq.start_bend(0, Bend::Reverse, Quantize::Bar, 0);
            seq.set_bend(0, None);
            if regroup {
                seq.regroup();
            }
            run_steps(&mut seq, &p, 9);
            assert_eq!(seq.playhead(0).bend, None);
            run_steps(&mut seq, &p, 1);
            assert_eq!(seq.playhead(0).bend, (!regroup).then_some(Bend::Reverse));
            run_steps(&mut seq, &p, 1);
            assert_eq!(seq.playhead(0).bend, None);
        }
    }

    #[test]
    fn a_bend_goes_on_until_a_quantized_one_takes_over() {
        let (p, mut seq) = perform_song();
        seq.start_song(&p, 0, &mut Vec::new());
        run_steps(&mut seq, &p, 5);
        seq.set_bend(0, Some(Bend::Loop(2)));
        run_steps(&mut seq, &p, 1);
        seq.start_bend(0, Bend::Reverse, Quantize::Bar, 0);
        run_steps(&mut seq, &p, 9); // the last step of the bar
        assert_eq!(seq.playhead(0).bend, Some(Bend::Loop(2)));
        run_steps(&mut seq, &p, 1);
        assert_eq!(seq.playhead(0).bend, Some(Bend::Reverse));
        // With REVERSE let go, a LOOP that's still held is back at once
        seq.set_bend(0, Some(Bend::Loop(2)));
        run_steps(&mut seq, &p, 1);
        assert_eq!(seq.playhead(0).bend, Some(Bend::Loop(2)));
    }

    #[test]
    fn bends_jump_inside_a_ringing_break() {
        // Track 4 is one long break, triggered only on row 0
        let (p, mut seq) = perform_song();
        let resumes = |seq: &mut Sequencer, steps: usize| -> Vec<Option<u32>> {
            (0..steps)
                .map(|_| {
                    run_steps(seq, &p, 1).iter().find_map(|e| match e {
                        SeqEvent::SampleResume { track: 3, instrument: 3, ticks_in, .. } => {
                            Some(*ticks_in)
                        }
                        _ => None,
                    })
                })
                .collect()
        };
        seq.start_song(&p, 0, &mut Vec::new());
        assert_eq!(resumes(&mut seq, 6), [None; 6]); // untouched playback never jumps
        seq.set_bend(3, Some(Bend::Loop(2)));
        assert_eq!(resumes(&mut seq, 4), [Some(30), None, Some(30), None]); // rows 5, 6, 5, 6
        seq.set_bend(3, None);
        assert_eq!(resumes(&mut seq, 2), [Some(66), None]); // home on row 11
        seq.set_bend(3, Some(Bend::Reverse));
        assert_eq!(resumes(&mut seq, 3), [Some(66), Some(60), Some(54)]);
    }

    #[test]
    fn jumps_without_a_note_move_the_playing_sample() {
        use super::model::Jump::{self, Offset, Slice};
        let (mut p, mut seq) = perform_song();
        let ph = p.chains[p.song[0][3] as usize].rows[0].phrase as usize;
        for (row, cmd, val) in [(4, FxCmd::Slc, 3), (6, FxCmd::Ofs, 0x80), (8, FxCmd::Slc, 5)] {
            p.phrases[ph].rows[row].fx[0] = FxSlot::new(cmd, val);
        }
        p.phrases[ph].rows[8].fx[1] = FxSlot::new(FxCmd::Del, 2);
        let mut first = Vec::new();
        seq.start_song(&p, 0, &mut first); // plays the note on row 0
        let jumps: Vec<Jump> = run_steps(&mut seq, &p, 9)
            .iter()
            .filter_map(|e| match e {
                SeqEvent::SampleJump { track: 3, jump } => Some(*jump),
                SeqEvent::NoteOn { track: 3, .. } => panic!("started a note"),
                _ => None,
            })
            .collect();
        assert_eq!(jumps, [Slice(3), Offset(0x80), Slice(5)]);

        // A loop just after the last jump comes back to that slice, though the note is older:
        // the jump was 8 steps and 2 ticks after it
        seq.set_bend(3, Some(Bend::Loop(1)));
        let heard = run_steps(&mut seq, &p, 4);
        let resumed = heard.iter().find_map(|e| match e {
            SeqEvent::SampleResume { track: 3, jump, ticks_in, since_jump, .. } => {
                Some((*jump, ticks_in - since_jump))
            }
            _ => None,
        });
        assert_eq!(resumed, Some((Some(Slice(5)), 50)));
    }

    #[test]
    fn rolls_repeat_the_slice() {
        use super::model::Jump;
        let (mut p, mut seq) = perform_song();
        let ph = p.chains[p.song[0][3] as usize].rows[0].phrase as usize;
        p.phrases[ph].rows[0].fx =
            [FxSlot::new(FxCmd::Slc, 4), FxSlot::new(FxCmd::Ret, 2), FxSlot::EMPTY];
        let mut events = Vec::new();
        seq.start_song(&p, 0, &mut events);
        events.extend(run_steps(&mut seq, &p, 1));
        let starts: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                SeqEvent::NoteOn { track: 3, jump, .. } => Some(*jump),
                _ => None,
            })
            .collect();
        assert!(starts.len() > 1 && starts.iter().all(|j| *j == Some(Jump::Slice(4))), "{starts:?}");
    }

    /// Tracks 1 and 2 with one-phrase chains: rows 0 to 2 of track 1 play phrases A0, A1 and A2.
    fn clip_song() -> (Project, Sequencer) {
        let mut p = Project { bpm: 120.0, ..Default::default() };
        for i in 0..3 {
            p.chains[i].rows[0].phrase = 0xA0 + i as u8;
            p.phrases[0xA0 + i].rows[0] =
                super::model::PhraseRow { note: 60, velocity: 0x70, instrument: 0, ..Default::default() };
            p.song[i][0] = i as u8;
        }
        p.song[0][1] = 0;
        p.instruments[0].kind = super::model::InstrumentKind::Analog;
        (p, Sequencer::new(48000))
    }

    #[test]
    fn launched_clips_wait_for_the_bar_then_loop() {
        let (p, mut seq) = clip_song();
        seq.start_live(&p, 0, 1, &mut Vec::new());
        assert!(seq.playhead(0).active && !seq.playhead(1).active);
        run_steps(&mut seq, &p, 32);
        assert_eq!(seq.playhead(0).phrase, 0xA0, "a clip repeats instead of moving down the song");

        run_steps(&mut seq, &p, 5);
        seq.launch(&p, 2, 1);
        seq.launch(&p, 0, 0b10);
        assert_eq!((seq.playhead(0).queued, seq.playhead(1).queued), (Some(2), Some(0)));
        run_steps(&mut seq, &p, 10); // the bar's last step
        assert_eq!((seq.playhead(0).phrase, seq.playhead(0).phrase_row), (0xA0, 15));
        let ev = run_steps(&mut seq, &p, 1);
        for t in 0..2 {
            assert!(ev.iter().any(|e| matches!(e, SeqEvent::NoteOn { track, .. } if *track == t)));
            assert_eq!((seq.playhead(t).phrase_row, seq.playhead(t).queued), (0, None));
        }
        assert_eq!((seq.playhead(0).phrase, seq.playhead(0).song_row), (0xA2, 2));
        run_steps(&mut seq, &p, 32);
        assert_eq!((seq.playhead(0).phrase, seq.playhead(0).phrase_row), (0xA2, 0));
    }

    #[test]
    fn empty_cells_stop_their_track_and_the_clock_runs_on() {
        let (p, mut seq) = clip_song();
        seq.start_live(&p, 0, 0xFF, &mut Vec::new());
        seq.launch(&p, 9, 0xFF);
        assert_eq!(seq.playhead(5).queued, None, "nothing to stop there");
        let ev = run_steps(&mut seq, &p, 16);
        assert!(ev.contains(&SeqEvent::NoteOff { track: 0 }));
        assert!((0..TRACK_COUNT).all(|t| !seq.playhead(t).active));
        run_steps(&mut seq, &p, 3);
        seq.launch(&p, 1, 1);
        run_steps(&mut seq, &p, 12);
        assert!(!seq.playhead(0).active);
        run_steps(&mut seq, &p, 1);
        assert_eq!((seq.playhead(0).active, seq.playhead(0).phrase), (true, 0xA1));
        // An empty cell also takes back a launch that hasn't happened yet
        seq.launch(&p, 0, 0b10);
        seq.launch(&p, 9, 0b10);
        assert_eq!(seq.playhead(1).queued, None);
    }

    #[test]
    fn toggling_a_playing_clip_stops_it_on_the_bar() {
        let (p, mut seq) = clip_song();
        assert!(!seq.toggle_stop(&p, 0, 1), "nothing is playing yet");
        seq.start_live(&p, 0, 0b11, &mut Vec::new());
        assert!(!seq.toggle_stop(&p, 1, 1), "another cell of the track isn't playing");
        run_steps(&mut seq, &p, 5);
        assert!(seq.toggle_stop(&p, 0, 1));
        assert_eq!(seq.playhead(0).queued, Some(0));
        run_steps(&mut seq, &p, 10);
        assert!(seq.playhead(0).active, "plays to the end of the bar");
        let ev = run_steps(&mut seq, &p, 1);
        assert!(ev.contains(&SeqEvent::NoteOff { track: 0 }));
        assert_eq!((seq.playhead(0).active, seq.playhead(0).queued), (false, None));
        assert!(seq.playhead(1).active, "other tracks play on");

        // Toggling again before the bar takes it back; launching another cell replaces it
        assert!(seq.toggle_stop(&p, 0, 0b10) && seq.toggle_stop(&p, 0, 0b10));
        assert_eq!(seq.playhead(1).queued, None);
        run_steps(&mut seq, &p, 16);
        assert!(seq.playhead(1).active);
        seq.launch(&p, 0, 1);
        run_steps(&mut seq, &p, 16);
        seq.toggle_stop(&p, 0, 1);
        seq.launch(&p, 1, 1);
        run_steps(&mut seq, &p, 16);
        assert_eq!((seq.playhead(0).active, seq.playhead(0).phrase), (true, 0xA1));
    }

    #[test]
    fn toggling_a_row_stops_it_only_once_all_of_it_plays() {
        let (mut p, mut seq) = clip_song();
        p.song[0][2] = 9; // a chain with nothing in it never plays, so it can't hold the row back
        p.song[1][3] = 1;
        seq.start_live(&p, 0, 1, &mut Vec::new());
        assert!(!seq.toggle_stop(&p, 0, 0xFF), "track 2 isn't playing yet");
        seq.launch(&p, 0, 0b10);
        seq.launch(&p, 1, 0b1000);
        run_steps(&mut seq, &p, 16);
        assert!(seq.toggle_stop(&p, 0, 0xFF) && seq.toggle_stop(&p, 0, 0xFF));
        assert!((0..TRACK_COUNT).all(|t| seq.playhead(t).queued.is_none()), "taken back");
        // Tracks already about to stop still do
        assert!(seq.toggle_stop(&p, 0, 1) && seq.toggle_stop(&p, 0, 0xFF));
        run_steps(&mut seq, &p, 16);
        let active: [bool; 4] = std::array::from_fn(|t| seq.playhead(t).active);
        assert_eq!(active, [false, false, false, true], "clips from other rows play on");
        assert!(!seq.toggle_stop(&p, 0, 0xFF), "nothing left to stop");
    }

    #[test]
    fn leaving_live_mode_plays_on_down_the_song() {
        let (p, mut seq) = clip_song();
        seq.start_live(&p, 1, 1, &mut Vec::new());
        run_steps(&mut seq, &p, 20);
        seq.set_live(false);
        assert_eq!((seq.playhead(0).phrase, seq.playhead(0).phrase_row), (0xA1, 4));
        run_steps(&mut seq, &p, 12);
        assert_eq!((seq.playhead(0).phrase, seq.playhead(0).phrase_row), (0xA2, 0));
        seq.set_live(true);
        run_steps(&mut seq, &p, 16);
        assert_eq!(seq.playhead(0).phrase, 0xA2);
    }

    #[test]
    fn a_phrase_started_on_its_own_plays_on_when_clips_are_launched() {
        let (p, mut seq) = clip_song();
        seq.start_phrase(&p, 0, 0xA2, &mut Vec::new());
        run_steps(&mut seq, &p, 5);
        seq.set_live(true);
        assert!(!seq.playhead(0).plays_row(0), "it isn't the song's first cell");
        assert!(!seq.toggle_stop(&p, 0, 1));
        seq.launch(&p, 0, 0b10);
        let ev = run_steps(&mut seq, &p, 11);
        assert!(!ev.contains(&SeqEvent::NoteOff { track: 0 }));
        for t in 0..2 {
            assert!(ev.iter().any(|e| matches!(e, SeqEvent::NoteOn { track, .. } if *track == t)));
        }
        assert_eq!((seq.playhead(0).phrase, seq.playhead(0).phrase_row), (0xA2, 0));
        assert!(seq.playhead(1).plays_row(0));

        // Reversing past its start stays in the phrase
        seq.set_bend(0, Some(Bend::Reverse));
        run_steps(&mut seq, &p, 3);
        assert_eq!((seq.playhead(0).phrase, seq.playhead(0).phrase_row), (0xA2, 13));
        seq.set_bend(0, None);

        // It keeps looping back in SONG mode, until a cell takes over its track
        seq.set_live(false);
        run_steps(&mut seq, &p, 29);
        assert_eq!((seq.playhead(0).phrase, seq.playhead(0).phrase_row), (0xA2, 0));
        seq.set_live(true);
        seq.launch(&p, 1, 1);
        run_steps(&mut seq, &p, 16);
        assert_eq!(seq.playhead(0).phrase, 0xA1);
        assert!(seq.playhead(0).plays_row(1));
    }

    #[test]
    fn bends_come_home_to_the_clip_and_end_when_another_is_launched() {
        let (mut p, mut seq) = clip_song();
        p.phrases[0xA1].rows[2].fx[0] = FxSlot::new(FxCmd::Cru, 0x66);
        seq.start_live(&p, 1, 1, &mut Vec::new());
        run_steps(&mut seq, &p, 1);
        seq.set_bend(0, Some(Bend::Reverse));
        run_steps(&mut seq, &p, 3); // back past the start of the clip
        assert_eq!((seq.playhead(0).phrase, seq.playhead(0).phrase_row), (0xA1, 14));
        seq.set_bend(0, None);
        run_steps(&mut seq, &p, 1);
        assert_eq!((seq.playhead(0).phrase, seq.playhead(0).phrase_row), (0xA1, 5));

        seq.set_bend(0, Some(Bend::Loop(4)));
        seq.launch(&p, 0, 1);
        let ev = run_steps(&mut seq, &p, 11);
        let h = seq.playhead(0);
        assert_eq!((h.bend, h.phrase, h.phrase_row), (None, 0xA0, 0));
        assert!(ev.contains(&SeqEvent::RollerFx { track: 0, cmd: FxCmd::Cru, val: 0 }), "CRU stuck on");
    }

    #[test]
    fn a_playing_clip_picks_up_edits_to_its_cell() {
        let (mut p, mut seq) = clip_song();
        seq.start_live(&p, 0, 1, &mut Vec::new());
        p.song[0][0] = 2;
        run_steps(&mut seq, &p, 16);
        assert_eq!(seq.playhead(0).phrase, 0xA2);
        p.song[0][0] = EMPTY_U8; // clearing it doesn't cut the music
        run_steps(&mut seq, &p, 16);
        assert_eq!((seq.playhead(0).active, seq.playhead(0).phrase), (true, 0xA2));
    }

    #[test]
    fn hop_lands_on_its_target_row() {
        for (target, after) in [(0x00, [3, 0, 1]), (0x01, [3, 1, 2]), (0x04, [3, 4, 5])] {
            let (mut p, mut seq) = perform_song();
            p.phrases[0].rows[3].fx[2] = FxSlot::new(FxCmd::Hop, target);
            seq.start_song(&p, 0, &mut Vec::new());
            run_steps(&mut seq, &p, 2);
            assert_eq!(rows(&mut seq, &p, 0, 3), after, "HOP {target:02X}");
            assert_eq!(seq.playhead(0).phrase, 0);
        }
        // Past the last row means the next phrase in the chain
        let (mut p, mut seq) = perform_song();
        p.phrases[0].rows[3].fx[2] = FxSlot::new(FxCmd::Hop, 0xFF);
        seq.start_song(&p, 0, &mut Vec::new());
        run_steps(&mut seq, &p, 4);
        assert_eq!((seq.playhead(0).phrase, seq.playhead(0).phrase_row), (1, 0));
    }

    #[test]
    fn a_table_brings_the_pitch_back_to_the_note() {
        use super::fx::FxSlot;
        let mut p = Project::default();
        p.instruments[0].kind = super::model::InstrumentKind::Analog;
        p.instruments[0].default_table = 0;
        (p.phrases[0].rows[0].note, p.phrases[0].rows[0].instrument) = (60, 0);
        for (row, trn) in p.tables[0].rows.iter_mut().zip([0, 4, 7]) {
            row.transpose = trn;
        }
        p.tables[0].rows[2].fx[0] = FxSlot { cmd: FxCmd::Hop, val: 0 };
        let pitches = |p: &Project| -> Vec<f32> {
            let (mut seq, mut ev) = (Sequencer::new(48000), Vec::new());
            seq.start_phrase(p, 0, 0, &mut ev);
            ev.extend(run_steps(&mut seq, p, 2));
            ev.iter()
                .filter_map(|e| match *e {
                    SeqEvent::NoteOn { note, .. } | SeqEvent::SetPitch { note, .. } => Some(note),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(pitches(&p)[..7], [60.0, 64.0, 67.0, 60.0, 64.0, 67.0, 60.0]);

        // Switching the table off part-way through a chord does too
        p.phrases[0].rows[1].fx[0] = FxSlot { cmd: FxCmd::Tbl, val: 0xFF };
        p.tables[0].rows[2].fx[0].val = 2;
        assert_eq!(pitches(&p).last(), Some(&60.0));
    }

    #[test]
    fn tremolo_swings_the_volume_and_puts_it_back() {
        let mut p = Project::default();
        p.instruments[0].kind = super::model::InstrumentKind::Analog;
        p.instruments[0].volume = 255;
        let rows = &mut p.phrases[0].rows;
        (rows[0].note, rows[0].instrument) = (60, 0);
        rows[0].fx[0] = FxSlot::new(FxCmd::Vol, 0x80);
        for row in &mut rows[1..3] {
            row.fx[0] = FxSlot::new(FxCmd::Trm, 0x84); // 8 ticks a cycle, a quarter of full volume
        }
        let volumes = |p: &Project, steps: usize| -> Vec<f32> {
            let (mut seq, mut ev) = (Sequencer::new(48000), Vec::new());
            seq.start_phrase(p, 0, 0, &mut ev);
            ev.extend(run_steps(&mut seq, p, steps));
            ev.iter().filter_map(|e| if let SeqEvent::SetVolume { volume, .. } = *e { Some(volume) } else { None }).collect()
        };
        let base = 128.0 / 255.0;
        let half = 0.25 * std::f32::consts::FRAC_1_SQRT_2;
        // Five ticks a step, carrying on in the next one, and the volume comes back after them
        let swing = [0.0, half, 0.25, half, 0.0, -half, -0.25, -half, 0.0, half];
        let mut want = vec![base];
        want.extend(swing.map(|s| base + s));
        want.push(base);
        let got = volumes(&p, 6);
        assert_eq!(got.len(), want.len(), "{got:?}");
        assert!(got.iter().zip(&want).all(|(g, w)| (g - w).abs() < 1e-4), "{got:?} not {want:?}");

        // A new note starts the cycle over
        (p.phrases[0].rows[2].note, p.phrases[0].rows[2].instrument) = (60, 0);
        assert_eq!(volumes(&p, 6)[6..8], [1.0, 1.0]);
        // It never goes past silent or full, and nothing happens without a speed or a depth
        p.phrases[0].rows[1].fx[0].val = 0x8F;
        assert!(volumes(&p, 2).iter().all(|v| (0.0..=1.0).contains(v)));
        for val in [0x80, 0x0F] {
            (p.phrases[0].rows[1].fx[0].val, p.phrases[0].rows[2].fx[0].val) = (val, val);
            assert_eq!(volumes(&p, 6), [base]);
        }
    }

    #[test]
    fn a_bend_that_ends_during_tremolo_puts_the_volume_back() {
        let mut p = Project { bpm: 120.0, ..Default::default() };
        p.instruments[0].volume = 128;
        (p.phrases[0].rows[0].note, p.phrases[0].rows[0].instrument) = (60, 0);
        p.phrases[0].rows[1].fx[0] = FxSlot::new(FxCmd::Trm, 0x34);
        p.chains[0].rows[0].phrase = 0;
        p.song[0][0] = 0;
        let mut seq = Sequencer::new(48000);
        seq.start_song(&p, 0, &mut Vec::new());
        run_steps(&mut seq, &p, 1);
        seq.set_bend(0, Some(Bend::Loop(1)));
        run_steps(&mut seq, &p, 3);
        seq.set_bend(0, None);
        let last = run_steps(&mut seq, &p, 2).into_iter().rev().find_map(|e| match e {
            SeqEvent::SetVolume { volume, .. } => Some(volume),
            _ => None,
        });
        assert_eq!(last, Some(128.0 / 255.0));
    }

    #[test]
    fn every_command_survives_a_save() {
        let mut p = Project::default();
        let cmds: Vec<_> = FxCmd::ALL.iter().copied().filter(|&c| c != FxCmd::None).collect();
        for (i, &cmd) in cmds.iter().enumerate() {
            p.phrases[i / 16].rows[i % 16].fx[1] = FxSlot::new(cmd, i as u8 + 1);
            p.tables[i / 16].rows[i % 16].fx[2] = FxSlot::new(cmd, i as u8 + 1);
        }
        let tmp = std::env::temp_dir().join("domtracker_test_commands.dtr");
        save_project(&p, &tmp).unwrap();
        let l = load_project(&tmp).unwrap();
        let _ = std::fs::remove_file(&tmp);
        for (i, &cmd) in cmds.iter().enumerate() {
            let want = FxSlot::new(cmd, i as u8 + 1);
            assert_eq!(l.phrases[i / 16].rows[i % 16].fx[1], want);
            assert_eq!(l.tables[i / 16].rows[i % 16].fx[2], want);
        }
    }

    #[test]
    fn the_manual_lists_every_effect() {
        let manual = include_str!("../../../docs/MANUAL.md");
        for cmd in FxCmd::ALL.iter().filter(|&&c| c != FxCmd::None) {
            // Under the heading for its group in the picker, as in "### SEQ: timing"
            let group = cmd.category().name();
            let section = manual.split("\n### ").find(|s| s.starts_with(&format!("{group}: ")));
            let section = section.unwrap_or_else(|| panic!("docs/MANUAL.md needs a section for {group}"));
            let row = format!("| `{}` | ", cmd.help().split_once(": ").unwrap().0);
            assert!(section.contains(&row), "docs/MANUAL.md needs a row in {group} starting: {row}");
        }
    }

    #[test]
    fn every_filter_survives_a_save() {
        use super::model::FilterMode;
        let mut p = create_demo_project(44100);
        let mut mode = FilterMode::Off;
        for i in 0..6 {
            p.instruments[i].kind = super::model::InstrumentKind::Analog;
            p.instruments[i].filter_mode = mode;
            mode = mode.step(1);
        }
        assert_eq!(mode, FilterMode::Off, "cover every filter");
        let tmp = std::env::temp_dir().join("domtracker_test_filters.dtr");
        save_project(&p, &tmp).unwrap();
        let l = load_project(&tmp).unwrap();
        let _ = std::fs::remove_file(&tmp);
        for i in 0..6 {
            assert_eq!(l.instruments[i].filter_mode, p.instruments[i].filter_mode);
        }
    }
}
