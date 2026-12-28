pub mod edit;
pub mod framebuffer;
pub mod render;
pub mod settings;
pub mod state;

#[cfg(test)]
mod tests {
    use domtracker_core::fx::{FxCategory, FxCmd};
    use domtracker_core::io::create_demo_project;
    use domtracker_core::model::InstrumentKind;
    use domtracker_core::sequencer::{PlayMode, TrackPlayhead};
    use domtracker_dsp::engine::SCOPE_LEN;

    use crate::framebuffer::Framebuffer;
    use crate::state::{Button, Screen, UiState};

    #[test]
    fn shift_dpad_navigates_entire_m8_screen_map_and_renders() {
        let mut proj = create_demo_project(44100);
        let mut ui = UiState::default();
        let mut fb = Framebuffer::new();
        let heads = [TrackPlayhead::default(); 8];
        let peaks = [0.25f32; 8];
        let scope = [0.0f32; SCOPE_LEN];

        assert_eq!(ui.screen, Screen::Song);
        ui.render(&mut fb, &proj, PlayMode::Stopped, &heads, &peaks, &scope);

        ui.set_button(Button::Shift, true, &mut proj);
        ui.set_button(Button::Right, true, &mut proj);
        assert_eq!(ui.screen, Screen::Chain);
        ui.render(&mut fb, &proj, PlayMode::Stopped, &heads, &peaks, &scope);

        ui.set_button(Button::Right, true, &mut proj);
        assert_eq!(ui.screen, Screen::Phrase);
        ui.render(&mut fb, &proj, PlayMode::Stopped, &heads, &peaks, &scope);

        ui.set_button(Button::Right, true, &mut proj);
        assert_eq!(ui.screen, Screen::Instrument);
        ui.render(&mut fb, &proj, PlayMode::Stopped, &heads, &peaks, &scope);

        ui.set_button(Button::Right, true, &mut proj);
        assert_eq!(ui.screen, Screen::Table);
        ui.render(&mut fb, &proj, PlayMode::Stopped, &heads, &peaks, &scope);

        ui.set_button(Button::Down, true, &mut proj);
        assert_eq!(ui.screen, Screen::Mixer);
        ui.render(&mut fb, &proj, PlayMode::Stopped, &heads, &peaks, &scope);
        ui.set_button(Button::Shift, false, &mut proj);

        let non_black = fb
            .pixels
            .chunks_exact(4)
            .filter(|p| p[0] > 20 || p[1] > 20 || p[2] > 20)
            .count();
        assert!(non_black > 500, "framebuffer looks blank: {non_black}");
    }

    #[test]
    fn hold_z_opens_fx_picker_blocks_disqualified_and_applies_valid_with_default() {
        let mut proj = create_demo_project(44100);
        let mut ui = UiState::default();
        let mut fb = Framebuffer::new();
        let heads = [TrackPlayhead::default(); 8];
        let peaks = [0.0f32; 8];
        let scope = [0.0f32; SCOPE_LEN];

        // Navigate to Phrase 00 (uses Inst 00 = Braids Macrosynth), row 1, FX1 cmd col (3)
        ui.screen = Screen::Phrase;
        ui.phrase_id = 0;
        ui.phrase_row = 1;
        ui.phrase_col = 3;
        assert_eq!(proj.phrases[0].rows[1].fx[0].cmd, FxCmd::None);

        // Verify disqualification matrix for Macrosynth vs Sampler vs Table
        assert!(FxCmd::Ofs.check_available(Some(InstrumentKind::Macrosynth), false).is_err());
        assert!(FxCmd::Ofs.check_available(Some(InstrumentKind::Sampler), false).is_ok());
        assert!(FxCmd::Tmb.check_available(Some(InstrumentKind::Sampler), false).is_err());
        assert!(FxCmd::Trg.check_available(Some(InstrumentKind::Wavsynth), false).is_err());
        assert!(FxCmd::Trg.check_available(Some(InstrumentKind::Macrosynth), false).is_ok());
        assert!(FxCmd::Prb.check_available(Some(InstrumentKind::Macrosynth), true).is_err());

        // Hold Edit (Z) -> opens FX Picker
        ui.set_button(Button::Edit, true, &mut proj);
        assert!(ui.fx_picker.open);
        assert_eq!(ui.fx_picker.resolved_inst, Some(0)); // resolved Braids Inst 00 from row 0!

        // Render picker while open
        ui.render(&mut fb, &proj, PlayMode::Stopped, &heads, &peaks, &scope);

        // Move cursor onto OFS (in PitchSample col = 1, index 5) — disqualified on Macrosynth!
        let ofs_idx = FxCmd::in_category(FxCategory::PitchSample)
            .iter()
            .position(|&c| c == FxCmd::Ofs)
            .unwrap();
        ui.fx_picker.cat_idx = 1;
        ui.fx_picker.row_idx = ofs_idx;
        ui.render(&mut fb, &proj, PlayMode::Stopped, &heads, &peaks, &scope);

        // Release Z on disqualified OFS -> cell must remain unchanged!
        ui.set_button(Button::Edit, false, &mut proj);
        assert!(!ui.fx_picker.open);
        assert_eq!(proj.phrases[0].rows[1].fx[0].cmd, FxCmd::None);
        assert!(ui.status_msg.contains("BLOCKED"));

        // Hold Z again, pick AKA (Roller Time col = 4) -> valid on Macrosynth!
        ui.set_button(Button::Edit, true, &mut proj);
        let aka_idx = FxCmd::in_category(FxCategory::RollerTime)
            .iter()
            .position(|&c| c == FxCmd::Aka)
            .unwrap();
        ui.fx_picker.cat_idx = 4;
        ui.fx_picker.row_idx = aka_idx;
        ui.set_button(Button::Edit, false, &mut proj);

        assert_eq!(proj.phrases[0].rows[1].fx[0].cmd, FxCmd::Aka);
        assert_eq!(proj.phrases[0].rows[1].fx[0].val, FxCmd::Aka.default_val());

        // Hold Z + press Opt (X) -> clears the FX slot!
        ui.set_button(Button::Edit, true, &mut proj);
        assert!(ui.fx_picker.open);
        ui.set_button(Button::Opt, true, &mut proj);
        assert!(!ui.fx_picker.open);
        assert_eq!(proj.phrases[0].rows[1].fx[0].cmd, FxCmd::None);
        assert_eq!(proj.phrases[0].rows[1].fx[0].val, 0);
    }

    #[test]
    fn sample_browser_opens_from_sampler_row_previews_and_loads_wav() {
        use crate::state::UiAction;
        let tmp_dir = std::env::temp_dir().join("domtracker_sb_test");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(tmp_dir.join("breaks")).unwrap();
        let wav_path = tmp_dir.join("breaks").join("amen.wav");
        domtracker_core::io::write_wav_stereo_i16(&wav_path, 44100, &[0.0; 256]).unwrap();

        let mut proj = create_demo_project(44100);
        let mut ui = UiState::default();
        let mut fb = Framebuffer::new();
        let heads = [TrackPlayhead::default(); 8];
        let peaks = [0.0f32; 8];
        let scope = [0.0f32; SCOPE_LEN];

        ui.screen = Screen::Instrument;
        ui.inst_id = 3; // Sampler
        ui.inst_row = 1; // SAMPLE row
        ui.open_sample_browser(3, Some(&tmp_dir));
        assert!(ui.sample_browser.open);
        ui.render(&mut fb, &proj, PlayMode::Stopped, &heads, &peaks, &scope);

        // Move down past ".." onto "breaks" folder and press Edit to enter
        ui.set_button(Button::Down, true, &mut proj);
        ui.set_button(Button::Edit, true, &mut proj);
        assert!(ui.sample_browser.dir.ends_with("breaks"));

        // Move down onto "amen.wav", press Right to preview, then Edit to load!
        ui.set_button(Button::Down, true, &mut proj);
        ui.render(&mut fb, &proj, PlayMode::Stopped, &heads, &peaks, &scope);
        let act_prev = ui.set_button(Button::Right, true, &mut proj);
        assert!(matches!(act_prev, UiAction::PreviewWav { .. }));

        let act_load = ui.set_button(Button::Edit, true, &mut proj);
        assert!(matches!(act_load, UiAction::LoadWav { instrument: 3, .. }));
        assert!(!ui.sample_browser.open);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    fn tap(ui: &mut UiState, p: &mut domtracker_core::model::Project, btns: &[Button]) {
        for &b in btns {
            ui.set_button(b, true, p);
        }
        for &b in btns {
            ui.set_button(b, false, p);
        }
    }

    fn phrase_ui(id: u8, row: usize, col: usize) -> UiState {
        UiState {
            screen: Screen::Phrase,
            phrase_id: id,
            phrase_row: row,
            phrase_col: col,
            ..Default::default()
        }
    }

    #[test]
    fn undo_treats_one_held_adjustment_as_one_step() {
        let mut p = create_demo_project(44100);
        let original = p.clone();
        let mut ui = phrase_ui(0, 0, 0);
        ui.set_button(Button::Edit, true, &mut p);
        for _ in 0..5 {
            tap(&mut ui, &mut p, &[Button::Right]);
        }
        ui.set_button(Button::Edit, false, &mut p);
        assert_eq!(p.phrases[0].rows[0].note, 41);
        assert!(ui.dirty);

        p.mixer.track_muted[2] = true;
        tap(&mut ui, &mut p, &[Button::Alt, Button::Edit]);
        assert!(p.same_content(&original));
        assert!(p.mixer.track_muted[2], "undo must leave live mutes alone");
        tap(&mut ui, &mut p, &[Button::Shift, Button::Alt, Button::Edit]);
        assert_eq!(p.phrases[0].rows[0].note, 41);
    }

    #[test]
    fn block_copy_cut_and_paste() {
        let mut p = create_demo_project(44100);
        let src = p.phrases[0].clone();
        let mut ui = phrase_ui(0, 0, 0);
        tap(&mut ui, &mut p, &[Button::Shift, Button::Opt]);
        tap(&mut ui, &mut p, &[Button::Shift, Button::Opt]); // whole phrase
        tap(&mut ui, &mut p, &[Button::Edit]); // cut
        assert!(p.phrases[0].is_empty());

        ui.phrase_id = 9;
        tap(&mut ui, &mut p, &[Button::Alt, Button::Opt]);
        assert_eq!(p.phrases[9], src);

        // Pasting past the end clips instead of wrapping
        ui.phrase_id = 10;
        ui.phrase_row = 14;
        tap(&mut ui, &mut p, &[Button::Alt, Button::Opt]);
        assert_eq!(p.phrases[10].rows[14..], src.rows[..2]);

        // Song cells can't take notes
        let song = p.song;
        ui.screen = Screen::Song;
        tap(&mut ui, &mut p, &[Button::Alt, Button::Opt]);
        assert_eq!(p.song, song);
    }

    #[test]
    fn discarding_unsaved_work_needs_a_fresh_full_hold() {
        use crate::state::UiAction;
        let mut p = create_demo_project(44100);
        let mut ui = UiState { screen: Screen::Project, project_row: 7, ..Default::default() };
        assert!(matches!(ui.set_button(Button::Edit, true, &mut p), UiAction::NewBlankProject));
        ui.set_button(Button::Edit, false, &mut p);

        ui.dirty = true;
        assert!(matches!(ui.set_button(Button::Edit, true, &mut p), UiAction::None));
        assert!(matches!(ui.tick_frame(5000), UiAction::None), "the opening press can't confirm");
        ui.set_button(Button::Edit, false, &mut p);
        ui.set_button(Button::Edit, true, &mut p);
        assert!(matches!(ui.tick_frame(300), UiAction::None));
        ui.set_button(Button::Edit, false, &mut p);
        ui.set_button(Button::Edit, true, &mut p);
        assert!(matches!(ui.tick_frame(500), UiAction::None), "releasing restarts the hold");
        assert!(matches!(ui.tick_frame(500), UiAction::NewBlankProject));
        assert!(ui.confirm.is_none());

        assert!(matches!(ui.escape(), UiAction::None));
        assert!(matches!(ui.set_button(Button::Alt, true, &mut p), UiAction::SaveThen(_)));
    }

    #[test]
    fn previously_unreachable_features_work() {
        use crate::state::UiAction;
        use domtracker_core::model::{EMPTY_U8, NOTE_OFF};
        let mut p = create_demo_project(44100);

        // Note-off: clear an already empty note
        let mut ui = phrase_ui(0, 1, 0);
        tap(&mut ui, &mut p, &[Button::Opt, Button::Edit]);
        assert_eq!(p.phrases[0].rows[1].note, NOTE_OFF);
        tap(&mut ui, &mut p, &[Button::Opt, Button::Edit]);
        assert_eq!(p.phrases[0].rows[1].note, EMPTY_U8);

        // Song playback from Phrase; plain Play still loops the phrase
        assert!(matches!(ui.set_button(Button::Play, true, &mut p), UiAction::TogglePlayPhrase { .. }));
        ui.set_button(Button::Shift, true, &mut p);
        assert!(matches!(ui.set_button(Button::Play, true, &mut p), UiAction::TogglePlaySong { .. }));
        ui.set_button(Button::Shift, false, &mut p);

        // Assign a table to an instrument, then open that table
        ui.screen = Screen::Instrument;
        ui.inst_id = 0;
        for _ in 0..30 {
            tap(&mut ui, &mut p, &[Button::Down]);
        }
        tap(&mut ui, &mut p, &[Button::Edit, Button::Up]);
        assert_eq!(p.instruments[0].default_table, 0x10);
        tap(&mut ui, &mut p, &[Button::Shift, Button::Right]);
        assert_eq!((ui.screen, ui.table_id), (Screen::Table, 0x10));
        tap(&mut ui, &mut p, &[Button::Opt, Button::Right]);
        assert_eq!(ui.table_id, 0x11);
    }

    #[test]
    fn opt_dpad_moves_between_tracks_and_phrases() {
        let mut p = create_demo_project(44100);
        let mut ui = phrase_ui(0, 0, 0);
        tap(&mut ui, &mut p, &[Button::Opt, Button::Down]);
        assert_eq!((ui.phrase_id, ui.chain_row), (1, 1));
        tap(&mut ui, &mut p, &[Button::Opt, Button::Left]); // wraps past empty tracks 5-8
        assert_eq!((ui.song_track, ui.chain_id, ui.phrase_id), (3, 3, 5));
        tap(&mut ui, &mut p, &[Button::Opt, Button::Down]);
        assert_eq!(ui.phrase_id, 5, "stays put at the end of the track");
    }

    #[test]
    fn dpad_repeats_after_a_delay_until_released() {
        let mut rep = crate::edit::DpadRepeat::default();
        rep.on_button(Button::Down, true, 0);
        assert_eq!(rep.poll(100), None);
        assert_eq!(rep.poll(300), Some(Button::Down));
        assert_eq!(rep.poll(310), None);
        assert_eq!(rep.poll(360), Some(Button::Down));
        rep.on_button(Button::Down, false, 361);
        assert_eq!(rep.poll(2000), None);
    }

    #[test]
    fn settings_round_trip_and_hints_follow_the_input_device() {
        use crate::framebuffer::{Color, ThemeId};
        let mut a = UiState::default();
        a.set_theme_preset(ThemeId::Reef);
        a.custom_theme.accent = Color(1, 2, 0xFE);
        let mut b = UiState::default();
        b.apply_settings(&a.settings_text());
        b.apply_settings("garbage\nCOLOR BG zzzzzz\nCOLOR BG \n");
        assert_eq!((b.theme_id, b.custom_theme), (a.theme_id, a.custom_theme));

        assert_eq!(a.hint("{E}+{A}"), "Z+CTRL");
        a.pad_hints = true;
        assert_eq!(a.hint("{E}+{A}"), "A+R1");
    }

    #[test]
    fn replacing_another_song_needs_a_hold_and_can_be_cancelled() {
        use crate::state::UiAction;
        let mut p = create_demo_project(44100);
        let mut ui = UiState::default();
        ui.ask_overwrite("A.dtr".into(), Box::new(UiAction::Quit));
        tap(&mut ui, &mut p, &[Button::Edit]);
        assert!(matches!(ui.tick_frame(5000), UiAction::None), "a tap is not enough");
        ui.set_button(Button::Edit, true, &mut p);
        assert!(matches!(ui.tick_frame(800), UiAction::OverwriteThen(next) if matches!(*next, UiAction::Quit)));
        ui.set_button(Button::Edit, false, &mut p);

        ui.ask_overwrite("A.dtr".into(), Box::new(UiAction::Quit));
        tap(&mut ui, &mut p, &[Button::Opt]);
        assert!(ui.confirm.is_none());
    }
}
