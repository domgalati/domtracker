pub mod analog;
pub mod chip;
pub mod choices;
pub mod components;
pub mod engine;
pub mod export;
pub mod fx_bus;
pub mod math;
pub mod plaits;
pub mod rings;
pub mod roller_fx;
pub mod voice;

#[cfg(test)]
mod tests {
    use domtracker_core::fx::FxCmd;
    use domtracker_core::io::create_demo_project;

    use crate::engine::AudioEngine;
    use crate::roller_fx::RollerRack;

    #[test]
    fn demo_project_renders_clean_non_silent_bounded_stereo_audio() {
        let project = create_demo_project(44100);
        let mut engine = AudioEngine::new(44100);
        engine.start_song(&project, 0);

        let mut buf = vec![0.0f32; 44100 * 2 * 2]; // 2 seconds stereo
        engine.render(&project, &mut buf);

        let mut peak = 0.0f32;
        let mut energy = 0.0f64;
        for &s in &buf {
            assert!(s.is_finite(), "NaN/Inf in DSP output!");
            peak = peak.max(s.abs());
            energy += (s as f64) * (s as f64);
        }
        let rms = (energy / buf.len() as f64).sqrt();
        assert!(peak > 0.15, "audio too quiet: peak={peak}");
        assert!(peak <= 1.0, "audio clipped above 1.0: peak={peak}");
        assert!(rms > 0.03, "RMS too low: rms={rms}");
    }

    #[test]
    fn beat_sync_sampler_scales_duration_with_bpm() {
        let mut project = create_demo_project(44100);
        project.mixer.track_solo[3] = true;

        let mut engine_slow = AudioEngine::new(44100);
        project.bpm = 90.0;
        engine_slow.start_song(&project, 0);
        let mut slow_buf = vec![0.0f32; 44100 * 2];
        engine_slow.render(&project, &mut slow_buf);

        let mut engine_fast = AudioEngine::new(44100);
        project.bpm = 170.0;
        engine_fast.start_song(&project, 0);
        let mut fast_buf = vec![0.0f32; 44100 * 2];
        engine_fast.render(&project, &mut fast_buf);

        let diff: f32 = slow_buf
            .iter()
            .zip(fast_buf.iter())
            .map(|(a, b)| (a - b).abs())
            .sum();
        assert!(diff > 100.0, "BPM change did not repitch beat-synced breakbeat!");
    }

    #[test]
    fn every_track_of_the_demo_song_is_heard_and_nothing_clips() {
        let p = domtracker_core::demo::demo_song();
        let mut engine = AudioEngine::new(44100);
        engine.start_song(&p, 0);
        let mut heard = [0.0f32; 8];
        let mut buf = vec![0.0f32; 4410 * 2];
        // Eight parts of four bars, and into the first again
        let tenths = (8.5 * 16.0 * 60.0 / p.bpm * 10.0) as usize;
        for i in 0..tenths {
            engine.render(&p, &mut buf);
            let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(peak > 0.005 && peak < 0.95, "{:.1} s: {peak}", i as f32 / 10.0);
            for (most, now) in heard.iter_mut().zip(engine.track_peaks) {
                *most = most.max(now);
            }
        }
        assert!(heard.iter().all(|&h| h > 0.02), "{heard:?}");
    }

    #[test]
    fn measuring_tracks_changes_no_sound_and_finds_the_busy_one() {
        use domtracker_core::model::InstrumentKind;
        use domtracker_core::perform::FxMove;
        let mut p = domtracker_core::io::create_demo_project(44100);
        // MACROSYN's sample rate is shared by every engine, and other tests change it
        for inst in p.instruments.iter_mut().filter(|i| i.kind == InstrumentKind::Macrosynth) {
            inst.set_kind(InstrumentKind::Analog);
        }
        let play = |measure: bool| {
            let mut engine = AudioEngine::new(44100);
            engine.profile(measure);
            engine.start_song(&p, 0);
            for cmd in [FxCmd::Shf, FxCmd::Drv, FxCmd::Det, FxCmd::Rsn] {
                engine.sequencer.set_fx(0, FxMove::live(FxMove::index_of(cmd), 1, 1), true);
            }
            let mut out = vec![0.0f32; 44100 * 2];
            engine.render(&p, &mut out);
            (out, engine.take_track_loads())
        };
        let ((plain, off), (measured, on)) = (play(false), play(true));
        assert_eq!(off, [[0.0; 2]; 8]);
        assert!(plain == measured);
        let most = (0..8).max_by(|&a, &b| on[a][1].total_cmp(&on[b][1]));
        assert_eq!(most, Some(0), "{on:?}");
    }

    #[test]
    fn roller_ram_budget_fits_512mb_handhelds_easily() {
        let engine = AudioEngine::new(44100);
        let bytes = engine.roller_mem_bytes();
        // Two 3 s buffers a track: what was played, and what a repeating effect holds on to
        assert!(
            bytes < 20 * 1024 * 1024,
            "Roller racks used {} bytes (limit 20 MB)",
            bytes
        );
    }

    #[test]
    fn all_roller_commands_render_finite_audio_and_latch_cleanly() {
        let mut rack = RollerRack::new(44100);
        // Prime history buffer with 0.5s of test tone
        for i in 0..22050 {
            let s = (i as f32 * 0.03).sin() * 0.5;
            rack.process_sample(s, s, 132.0, i as f64 / 20045.0);
        }

        let all_roller: Vec<FxCmd> = FxCmd::ALL
            .iter()
            .copied()
            .filter(|c| c.is_roller_fx())
            .collect();
        assert!(all_roller.len() >= 29);

        let mut sample_idx = 22050usize;
        for &cmd in &all_roller {
            rack.apply_command(cmd, 0x68, 132.0);
            // CMF and RSD only shape an effect that's on
            if !matches!(cmd, FxCmd::Fxo | FxCmd::Cmf | FxCmd::Rsd) {
                assert!(rack.has_active_fx(), "{:?} did not latch active", cmd);
            }
            for _ in 0..1024 {
                let s = (sample_idx as f32 * 0.03).sin() * 0.5;
                let out = rack.process_sample(s, s, 132.0, sample_idx as f64 / 20045.0);
                for v in out {
                    assert!(v.is_finite(), "{:?} produced NaN/Inf", cmd);
                    assert!(v.abs() < 16.0, "{:?} blew up: {v}", cmd);
                }
                sample_idx += 1;
            }
            // Turning off with 00 must cleanly release
            rack.apply_command(cmd, 0x00, 132.0);
            assert!(
                !rack.has_active_fx(),
                "{:?} 00 did not release latched FX",
                cmd
            );
        }

        // Verify FXO clears stacked Time + Colour + PreAmp + Throw FX simultaneously
        rack.apply_command(FxCmd::Aka, 0x68, 132.0);
        rack.apply_command(FxCmd::Pre, 0x80, 132.0);
        rack.apply_command(FxCmd::Cru, 0x66, 132.0);
        rack.apply_command(FxCmd::Eht, 0x90, 132.0);
        assert!(rack.has_active_fx());
        rack.apply_command(FxCmd::Fxo, 0x00, 132.0);
        assert!(!rack.has_active_fx());
    }

    #[test]
    fn repeat_pitch_climbs_above_its_center_and_falls_below() {
        // How often the third repeat of a steady tone crosses zero
        let crossings = |val| {
            let mut rack = RollerRack::new(44100);
            let tone = |i: usize| (i as f32 * 0.06).sin() * 0.5;
            for i in 0..44100 {
                rack.process_sample(tone(i), tone(i), 120.0, 0.0);
            }
            rack.apply_command(FxCmd::Rpt, val, 120.0);
            let len = 22050 / 4; // a length digit of 3 is a 1/16 note
            let out: Vec<f32> = (0..len * 3)
                .map(|i| rack.process_sample(tone(44100 + i), 0.0, 120.0, 0.0)[0])
                .collect();
            let third = &out[len * 2 + 200..len * 3 - 200];
            third.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count() as f32
        };
        // Two repeats of 3 semitones is half an octave either way
        let (up, down) = (crossings(0xB3), crossings(0x53));
        assert!((up / down - 2.0).abs() < 0.1, "{up} up, {down} down");
    }

    #[test]
    fn export_stereo_mix_and_individual_stems_work() {
        let p = create_demo_project(44100);
        let dir = std::env::temp_dir().join("domtracker_export_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mix_wav = dir.join("mix.wav");
        let mix = crate::export::export_stereo_mix(&p, Some(1), 44100, &mix_wav, &mut |_| true).unwrap();
        assert_eq!(mix.frames, (44100.0 * 240.0 / p.bpm).round() as usize);
        assert!(mix_wav.is_file());

        let stems_dir = dir.join("stems");
        let mut last = 0.0f32;
        let stems = crate::export::export_stems(&p, Some(1), 44100, &stems_dir, &mut |f| {
            assert!(f >= last && f <= 1.0, "progress must only move forward");
            last = f;
            true
        })
        .unwrap()
        .files;
        assert!(last > 0.9);
        let cancelled = dir.join("cancelled.wav");
        assert!(crate::export::export_stereo_mix(&p, Some(1), 44100, &cancelled, &mut |f| f < 0.5).is_err());
        assert!(!cancelled.exists());
        assert_eq!(stems.len(), 4, "demo song has 4 active tracks");
        for s in &stems {
            assert!(s.is_file());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn chiptune_channels_play_through_the_engine() {
        use domtracker_core::model::{InstrumentKind, Project};
        for shape in 0..8 {
            let mut p = Project::default();
            p.song[0][0] = 0;
            p.chains[0].rows[0].phrase = 0;
            p.instruments[0].kind = InstrumentKind::Chiptune;
            p.instruments[0].shape = shape;
            p.phrases[0].rows[0].note = 60;
            p.phrases[0].rows[0].instrument = 0;
            p.phrases[0].rows[0].velocity = 0x7F;
            let mut engine = AudioEngine::new(44100);
            engine.start_song(&p, 0);
            let mut buf = vec![0.0f32; 44100];
            engine.render(&p, &mut buf);
            let peak = buf.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            println!("{} peak {peak:.3}", crate::chip::CHIP_SHAPES[shape as usize]);
            assert!(peak > 0.05 && peak <= 1.0, "shape {shape}: peak {peak}");
        }
    }

    #[test]
    fn sparse_one_track_pattern_has_no_denormal_cpu_spike() {
        use domtracker_core::model::{InstrumentKind, Project};
        let mut p = Project::default();
        p.song[0][0] = 0;
        p.chains[0].rows[0].phrase = 0;
        p.instruments[0].kind = InstrumentKind::Macrosynth;
        p.instruments[0].reverb_send = 0x50;
        p.instruments[0].delay_send = 0x50;
        // Just 1 short note on step 0, followed by 15 steps of silence (classic denormal trap!)
        p.phrases[0].rows[0].note = 48;
        p.phrases[0].rows[0].instrument = 0;
        p.phrases[0].rows[0].velocity = 0x60;

        // Denormals make near-silence slower than sound, so compare each second of the decaying
        // tail with the first, on this machine. The best of three runs hides other programs' load.
        let mut best = [f64::MAX; 4];
        for _ in 0..3 {
            let mut engine = AudioEngine::new(44100);
            engine.start_song(&p, 0);
            let mut buf = vec![0.0f32; 44100 * 2];
            for secs in &mut best {
                let t0 = std::time::Instant::now();
                engine.render(&p, &mut buf);
                *secs = secs.min(t0.elapsed().as_secs_f64());
            }
        }
        println!("seconds to render each second: {best:.3?}");
        assert!(best.iter().all(|&s| s < 1.0), "slower than real time: {best:.3?}");
        assert!(best[1..].iter().all(|&s| s < best[0] * 2.5), "denormal spike? {best:.3?}");
    }

    /// Mute and solo must also silence audio the Roller has already captured and is replaying.
    #[test]
    fn mute_and_solo_silence_latched_roller_fx_and_unmute_brings_them_back() {
        use domtracker_core::fx::FxSlot;
        let peak = |buf: &[f32]| buf.iter().fold(0.0f32, |m, s| m.max(s.abs()));

        for cmd in [FxCmd::Stu, FxCmd::Frz, FxCmd::Rpt, FxCmd::Hlf, FxCmd::Dbl, FxCmd::Aka] {
            for use_solo in [false, true] {
                let mut p = create_demo_project(44100);
                p.instruments[3].reverb_send = 0; // a reverb tail may ring on; the track may not
                p.phrases[4].rows[0].fx = [FxSlot::EMPTY; 3];
                p.phrases[4].rows[1].fx[0] = FxSlot::new(cmd, cmd.default_val()); // on the kick

                let mut engine = AudioEngine::new(44100);
                engine.start_phrase(&p, 3, 4);
                let mut buf = vec![0.0f32; 44100];
                engine.render(&p, &mut buf);
                assert!(peak(&buf[22050..]) > 0.01, "{} inaudible before mute", cmd.code());

                let toggle = |p: &mut domtracker_core::model::Project, on: bool| {
                    if use_solo {
                        p.mixer.track_solo[0] = on;
                    } else {
                        p.mixer.track_muted[3] = on;
                    }
                };
                toggle(&mut p, true);
                engine.render(&p, &mut buf);
                let leak = peak(&buf[8820..]); // skip 100 ms: fade plus master settling
                assert!(leak < 1e-3, "{} leaks while muted (solo={use_solo}): {leak}", cmd.code());

                toggle(&mut p, false);
                engine.render(&p, &mut buf);
                assert!(peak(&buf) > 0.01, "{} did not return after unmute", cmd.code());
            }
        }
    }

    /// A PERFORM effect is heard through the whole engine, and letting go brings the track back.
    #[test]
    fn a_live_tape_stop_silences_its_track_until_released() {
        use domtracker_core::perform::FxMove;
        let peak = |buf: &[f32]| buf.iter().fold(0.0f32, |m, s| m.max(s.abs()));

        let mut p = create_demo_project(44100);
        p.instruments[3].reverb_send = 0;
        let mut engine = AudioEngine::new(44100);
        engine.start_phrase(&p, 3, 4);
        let mut buf = vec![0.0f32; 44100 * 2];
        engine.render(&p, &mut buf);
        assert!(peak(&buf) > 0.01);

        let stop = FxMove::live(FxMove::index_of(FxCmd::Tps), 1, 0);
        engine.sequencer.set_fx(3, stop, true);
        engine.render(&p, &mut buf); // it takes a beat to stop
        engine.render(&p, &mut buf);
        assert!(peak(&buf) < 1e-3, "still sounding: {}", peak(&buf));

        engine.sequencer.set_fx(3, stop, false);
        engine.render(&p, &mut buf);
        assert!(peak(&buf) > 0.01, "did not come back");
    }

    /// One short hit on row 4, and pads pressed just before it, during it and a little after.
    #[test]
    fn a_pad_pressed_before_or_during_a_hit_repeats_it_in_time() {
        use domtracker_core::fx::FxSlot;
        use domtracker_core::model::{InstrumentKind, Project};
        use domtracker_core::perform::{Bend, FxMove, Quantize};
        let mut p = Project::default();
        p.bpm = 120.0;
        p.instruments[0].kind = InstrumentKind::Chiptune;
        let row = &mut p.phrases[0].rows[4];
        (row.note, row.instrument, row.velocity) = (60, 0, 0xFF);
        row.fx[0] = FxSlot::new(FxCmd::Kil, 0x02);
        let step = 44100 / 8;
        // What the press was aimed at is heard this long after the sequencer gets there
        let ahead = step / 2;
        // How loud the first and last thirds of rows 6 to 9 are, for a press heard at `tenths` of a step
        let after = |pad: Option<FxCmd>, tenths: usize| -> Vec<[f32; 2]> {
            let mut engine = AudioEngine::new(44100);
            engine.start_phrase(&p, 0, 0);
            let pressed = step * tenths / 10 + ahead;
            engine.render(&p, &mut vec![0.0; pressed * 2]);
            match pad {
                Some(cmd) => {
                    let m = FxMove::index_of(cmd);
                    let fx = FxMove::live(m, FxMove::ALL[m].default, FxMove::ALL[m].shape_default);
                    assert!(engine.sequencer.start_fx(0, fx, Quantize::Off, ahead));
                }
                None => engine.sequencer.start_bend(0, Bend::Loop(1), Quantize::Off, ahead),
            }
            engine.render(&p, &mut vec![0.0; (step * 6 - pressed) * 2]);
            let mut buf = vec![0.0; step * 4 * 2];
            engine.render(&p, &mut buf);
            let peak = |s: &[f32]| s.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            // Notes start with a block of 64 frames, so the next one can be that early
            buf.chunks(step * 2).map(|s| [peak(&s[..step * 2 / 3]), peak(&s[step * 4 / 3..(step - 80) * 2])]).collect()
        };
        for pad in [None, Some(FxCmd::Stu), Some(FxCmd::Rpt)] {
            for tenths in [38, 41, 45] {
                let heard = after(pad, tenths);
                assert!(heard.iter().all(|[hit, rest]| *hit > 0.05 && *rest < 0.02), "{pad:?} at {tenths}: {heard:?}");
            }
            for tenths in [33, 52] {
                let heard = after(pad, tenths);
                assert!(heard.iter().all(|[hit, _]| *hit < 0.02), "{pad:?} at {tenths} is another step: {heard:?}");
            }
        }
    }

    /// Every shared effect hears the track after its Roller effects, so a stopped track goes quiet
    /// there too once the tails have rung out.
    #[test]
    fn sends_stop_with_a_tape_stop() {
        use domtracker_core::perform::FxMove;
        let peak = |buf: &[f32]| buf.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        for send in 0..3 {
            let mut p = create_demo_project(44100);
            let inst = &mut p.instruments[3];
            (inst.chorus_send, inst.delay_send, inst.reverb_send) = (0, 0, 0);
            *[&mut inst.chorus_send, &mut inst.delay_send, &mut inst.reverb_send][send] = 0xFF;
            p.mixer.delay_feedback = 0x20;
            let mut engine = AudioEngine::new(44100);
            engine.start_phrase(&p, 3, 4);
            let stop = FxMove::live(FxMove::index_of(FxCmd::Tps), 1, 0);
            engine.sequencer.set_fx(3, stop, true);
            engine.render(&p, &mut vec![0.0f32; 44100 * 2 * 8]);
            let mut buf = vec![0.0f32; 44100 * 2];
            engine.render(&p, &mut buf);
            assert!(peak(&buf) < 1e-3, "send {send} still hears the track: {}", peak(&buf));

            engine.sequencer.set_fx(3, stop, false);
            engine.render(&p, &mut buf);
            assert!(peak(&buf) > 0.01, "send {send}: did not come back");
        }
    }

    /// Freeze holds one sound while the phrase plays on silently. The reverb must hear the frozen
    /// sound, even once the note that made it is over, and none of the notes behind it.
    #[test]
    fn the_reverb_hears_frozen_sound_and_not_the_notes_behind_it() {
        use domtracker_core::fx::FxSlot;
        use domtracker_core::model::{InstrumentKind, Project};
        let play = |hidden_notes: bool, reverb: u8| {
            let mut p = Project::default();
            p.instruments[0].kind = InstrumentKind::Chiptune;
            p.instruments[0].reverb_send = reverb;
            let rows = &mut p.phrases[0].rows;
            (rows[0].note, rows[0].instrument) = (48, 0);
            rows[1].fx[0] = FxSlot::new(FxCmd::Frz, 0x84);
            if hidden_notes {
                for row in [4, 7, 10] {
                    (rows[row].note, rows[row].instrument) = (72, 0);
                }
            }
            let mut engine = AudioEngine::new(44100);
            engine.start_phrase(&p, 0, 0);
            let mut buf = vec![0.0f32; 44100 * 3]; // 1.5 s, inside the phrase
            engine.render(&p, &mut buf);
            buf
        };
        let difference = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
        let frozen = play(false, 0xFF);
        let leak = difference(&frozen, &play(true, 0xFF));
        assert!(leak < 1e-4, "hidden notes reach the reverb: {leak}");
        let late = 44100 * 2;
        let wet = difference(&frozen[late..], &play(false, 0)[late..]);
        assert!(wet > 0.01, "the frozen sound doesn't reach the reverb: {wet}");
    }

    /// Track 1 plays short thumps and track 2 holds a note, which is all that's returned.
    fn ducked_note(edit: impl Fn(&mut domtracker_core::model::Project)) -> Vec<f32> {
        use domtracker_core::model::{InstrumentKind, Project};
        let mut p = Project::default();
        for i in 0..2 {
            p.instruments[i].kind = InstrumentKind::Chiptune;
            p.instruments[i].reverb_send = 0;
        }
        (p.instruments[0].env_decay, p.instruments[0].env_sustain) = (0x18, 0);
        p.instruments[1].env_sustain = 0xFF;
        for row in [4, 12] {
            (p.phrases[0].rows[row].note, p.phrases[0].rows[row].instrument) = (36, 0);
        }
        (p.phrases[1].rows[0].note, p.phrases[1].rows[0].instrument) = (60, 1);
        for t in 0..2 {
            p.chains[t].rows[0].phrase = t as u8;
            p.song[0][t] = t as u8;
        }
        p.mixer.track_solo[1] = true;
        edit(&mut p);
        let mut engine = AudioEngine::new(44100);
        engine.start_song(&p, 0);
        let mut buf = vec![0.0f32; 44100 * 3]; // 1.5 s, inside the phrase
        engine.render(&p, &mut buf);
        buf
    }

    /// Loudest sample between two steps of a 16-step phrase at the default tempo.
    fn loudest(buf: &[f32], from: f32, to: f32) -> f32 {
        let step = 60.0 / domtracker_core::model::Project::default().bpm / 4.0 * 44100.0;
        let at = |s: f32| (s * step) as usize * 2;
        buf[at(from)..at(to)].iter().fold(0.0, |m, s| m.max(s.abs()))
    }

    #[test]
    fn a_track_dips_under_the_one_that_ducks_it() {
        let plain = ducked_note(|_| {});
        for (amount, left) in [(0xFF, 0.0), (0x80, 0.5)] {
            // Soloed, as stems are, so the thumps themselves are silent but still duck
            let ducked = ducked_note(|p| (p.mixer.duck_by[1], p.mixer.duck_amount[1]) = (1, amount));
            assert_eq!(loudest(&ducked, 0.5, 3.9), loudest(&plain, 0.5, 3.9), "before the thump");
            let dip = loudest(&ducked, 4.12, 4.2) / loudest(&plain, 4.12, 4.2);
            assert!((dip - left).abs() < 0.03, "{amount:02X} leaves {dip}");
            let back = loudest(&ducked, 11.0, 11.9) / loudest(&plain, 11.0, 11.9);
            assert!(back > 0.95, "comes back to {back}");
        }
        // Nothing to do, so nothing changes
        assert!(ducked_note(|p| (p.mixer.duck_by[1], p.mixer.duck_amount[1]) = (1, 0)) == plain);
        assert!(ducked_note(|p| p.mixer.duck_by[1] = 5) == plain, "an empty track ducks nothing");
    }

    #[test]
    fn a_ducked_track_never_clicks() {
        let jump = |b: &[f32]| b.chunks(2).zip(b.chunks(2).skip(1)).map(|(a, b)| (a[0] - b[0]).abs()).fold(0.0, f32::max);
        // A smooth wave, so a sudden change of level would show
        let sine = |p: &mut domtracker_core::model::Project| p.instruments[1].shape = 0;
        let plain = ducked_note(sine);
        let ducked = ducked_note(|p| {
            sine(p);
            (p.mixer.duck_by[1], p.mixer.duck_amount[1]) = (1, 0xFF);
        });
        let past_start = 44100 / 5;
        let (was, now) = (jump(&plain[past_start..]), jump(&ducked[past_start..]));
        assert!(now < was * 1.25 + 0.005, "{now} against {was}");
    }

    #[test]
    fn ducking_quietens_the_sends_and_two_tracks_can_duck_each_other() {
        let wet = |amount| {
            ducked_note(|p| {
                p.instruments[1].reverb_send = 0xFF;
                (p.mixer.duck_by[1], p.mixer.duck_amount[1]) = (1, amount);
                p.phrases[0].rows[0] = p.phrases[0].rows[4];
                p.instruments[0].env_sustain = 0xFF; // Ducks for as long as the note lasts
            })
        };
        assert!(loudest(&wet(0xFF), 1.0, 3.9) < 0.1 * loudest(&wet(0), 1.0, 3.9));

        let both = ducked_note(|p| (p.mixer.duck_by[0], p.mixer.duck_by[1]) = (2, 1));
        let one = ducked_note(|p| p.mixer.duck_by[1] = 1);
        assert!(both == one, "a track is heard before its own ducking");
    }

    /// Launching from the SONG screen joins a phrase started on the PHRASE screen, not replaces it.
    #[test]
    fn launching_a_clip_keeps_a_lone_phrase_playing() {
        let p = create_demo_project(44100);
        let mut engine = AudioEngine::new(44100);
        engine.start_phrase(&p, 3, 4);
        let mut buf = vec![0.0f32; 44100 * 2];
        engine.render(&p, &mut buf);
        let before = engine.playheads()[3].phrase_row;
        assert!(before > 0);
        engine.launch(&p, 0, 1);
        let heads = engine.playheads();
        assert_eq!((heads[3].active, heads[3].phrase, heads[3].phrase_row), (true, 4, before));
        assert_eq!((heads[0].active, heads[0].queued), (false, Some(0)));
        for _ in 0..2 {
            engine.render(&p, &mut buf);
        }
        let heads = engine.playheads();
        assert_eq!((heads[0].active, heads[3].active, heads[3].phrase), (true, true, 4));
        assert!(engine.track_peaks[3] > 0.0);
    }

    /// A half-step roll repeats the same slice of audio every 1/32 note.
    #[test]
    fn a_roll_repeats_faster_than_a_step() {
        use domtracker_core::perform::Bend;
        // How much the sound differs from itself one slice later: 0 is identical
        let difference = |bend: Bend| {
            let mut p = create_demo_project(48000);
            p.bpm = 120.0; // a step is 6000 frames
            p.instruments[3].reverb_send = 0;
            let mut engine = AudioEngine::new(48000);
            engine.start_phrase(&p, 3, 4);
            engine.render(&p, &mut vec![0.0; 6000 * 2 * 2]);
            engine.sequencer.set_bend(3, Some(bend));
            engine.render(&p, &mut vec![0.0; 6000 * 2 * 4]);
            let mut buf = vec![0.0f32; 6000 * 2 * 4];
            engine.render(&p, &mut buf);
            let slice = 3000 * 2;
            let sum: f32 = buf[slice..].iter().map(|s| s * s).sum();
            assert!(sum > 1.0, "{bend:?} is silent: {sum}");
            buf.iter().zip(&buf[slice..]).map(|(a, b)| (a - b) * (a - b)).sum::<f32>() / sum
        };
        let (roll, step) = (difference(Bend::Roll(2)), difference(Bend::Loop(1)));
        assert!(roll < 0.05 && step > 0.5, "roll {roll}, one-step loop {step}");
    }

    #[test]
    fn auditioning_from_an_offset_starts_there() {
        let mut project = create_demo_project(44100);
        let inst = &mut project.instruments[3];
        inst.beat_sync = domtracker_core::model::BeatSyncMode::Off;
        inst.set_slice_starts(vec![0, 5000, 0x49D4]);
        let slot = inst.sample_slot.unwrap() as usize;
        let mut cut = project.clone();
        let from = 0x49D4;
        let data = project.samples[slot].data[from * 2..].to_vec();
        cut.samples[slot].data = std::sync::Arc::new(data);

        let play = |p: &_, offset| {
            let mut engine = AudioEngine::new(44100);
            engine.audition_note(p, 3, 3, 60, offset);
            let mut out = vec![0.0f32; 4000];
            engine.render(p, &mut out);
            out
        };
        let heard = play(&project, Some(domtracker_core::model::Jump::Slice(2)));
        assert!(heard.iter().any(|s| s.abs() > 0.05));
        // The same as playing a copy with everything before the offset cut off
        let want = play(&cut, None);
        assert!(heard.iter().zip(&want).all(|(a, b)| (a - b).abs() < 0.02));
        assert!(play(&project, None) != heard);
    }

    #[test]
    fn note_offs_fade_kills_cut_and_auditions_end_when_let_go() {
        use domtracker_core::fx::{FxCmd, FxSlot};
        use domtracker_core::model::{Project, NOTE_OFF};
        let mut p = create_demo_project(44100);
        (p.instruments[2].env_decay, p.instruments[2].env_sustain) = (0x40, 0xC0);
        p.instruments[2].env_release = 0xA0;
        (p.instruments[2].chorus_send, p.instruments[2].delay_send, p.instruments[2].reverb_send) = (0, 0, 0);
        // Nothing but one held note, so whatever ends it is all we hear
        for row in &mut p.phrases[9].rows {
            *row = Default::default();
        }
        (p.phrases[9].rows[0].note, p.phrases[9].rows[0].instrument) = (60, 2);
        let peak = |engine: &mut AudioEngine, p: &Project, secs: f32| {
            let mut out = vec![0.0f32; (secs * 44100.0) as usize * 2];
            engine.render(p, &mut out);
            out.iter().fold(0.0f32, |a, s| a.max(s.abs()))
        };
        let ending = |p: &Project| {
            let mut engine = AudioEngine::new(44100);
            engine.start_phrase(p, 0, 9);
            let step = 60.0 / p.bpm / 4.0;
            let held = peak(&mut engine, p, step * 3.9);
            peak(&mut engine, p, step * 0.6);
            (held, peak(&mut engine, p, step))
        };
        let (held, after) = ending(&p);
        assert!(after > held * 0.5, "sustains: {held} then {after}");
        let mut off = p.clone();
        off.phrases[9].rows[4].note = NOTE_OFF;
        let fading = ending(&off).1;
        assert!(fading > 0.01 && fading < after, "{fading} against {after} while held");
        let mut kill = p.clone();
        kill.phrases[9].rows[4].fx[0] = FxSlot { cmd: FxCmd::Kil, val: 0 };
        assert!(ending(&kill).1 < 0.001);

        // An audition holds, then goes when let go
        let mut engine = AudioEngine::new(44100);
        engine.audition_note(&p, 0, 2, 60, None);
        peak(&mut engine, &p, 3.0);
        assert!(peak(&mut engine, &p, 1.0) > 0.01);
        engine.release_audition(&p);
        peak(&mut engine, &p, 5.0);
        assert!(peak(&mut engine, &p, 0.5) < 0.001);
        // ...unless the song has since played a note over it
        engine.audition_note(&p, 0, 2, 60, None);
        engine.start_phrase(&p, 0, 9);
        engine.release_audition(&p);
        peak(&mut engine, &p, 0.2);
        assert!(peak(&mut engine, &p, 0.1) > 0.01);
    }
}
