pub mod framebuffer;
pub mod render;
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
}
