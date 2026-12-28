pub mod fx;
pub mod io;
pub mod model;
pub mod sequencer;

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
        p.instruments[1].transpose = -7;
        p.instruments[1].default_table = 0x0A;
        p.grooves[2].steps[0] = 8;
        p.mixer.track_volume[4] = 0x33;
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
    fn every_fx_has_a_readable_summary() {
        for &c in FxCmd::ALL {
            assert!(!c.summary().is_empty(), "{}", c.code());
            assert_eq!(c.xy_labels().is_some(), c.help().contains(" XY:"), "{}", c.code());
        }
        assert_eq!(FxCmd::Aka.summary(), "AKAI STRETCH");
        assert_eq!(FxCmd::Aka.xy_labels(), Some(("CYC", "SPD")));
    }
}
