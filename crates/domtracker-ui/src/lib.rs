pub mod edit;
mod files;
pub mod font;
pub mod framebuffer;
mod game;
mod hints;
mod kinds;
pub mod lab;
pub mod peaks;
mod loops;
pub mod map;
mod mods;
mod opening;
mod oscs;
pub mod dev;
pub mod perform;
pub mod render;
pub mod saving;
pub mod settings;
pub mod shapes;
pub mod state;

#[cfg(test)]
mod tests {
    use domtracker_core::fx::{FxCategory, FxCmd, FxSlot};
    use domtracker_core::io::create_demo_project;
    use domtracker_core::model::InstrumentKind;
    use domtracker_core::sequencer::{PlayMode, TrackPlayhead};
    use domtracker_dsp::engine::SCOPE_LEN;

    use crate::framebuffer::Framebuffer;
    use crate::lab::LabRow;
    use crate::state::{Button, InstPage, Screen, UiState};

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
        assert_eq!(ui.screen, Screen::Perform);
        ui.set_button(Button::Left, true, &mut proj);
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
    fn hold_edit_opens_fx_picker_with_only_what_works_and_applies_defaults() {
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
        assert!(FxCmd::Trg.check_available(Some(InstrumentKind::Chiptune), false).is_err());
        assert!(FxCmd::Trg.check_available(Some(InstrumentKind::Macrosynth), false).is_ok());
        assert!(FxCmd::Prb.check_available(Some(InstrumentKind::Macrosynth), true).is_err());

        // Hold Edit (Z) -> opens FX Picker
        ui.set_button(Button::Edit, true, &mut proj);
        assert!(ui.fx_picker.open);
        assert_eq!(ui.fx_picker.resolved_inst, Some(0)); // resolved Braids Inst 00 from row 0!

        // Render picker while open
        ui.render(&mut fb, &proj, PlayMode::Stopped, &heads, &peaks, &scope);

        // Only what works on a Macrosynth is offered: no sampler controls
        let sound = ui.picker_cmds(&proj, FxCategory::Inst);
        assert!(sound.contains(&FxCmd::Tmb) && !sound.contains(&FxCmd::Ofs));
        // and no oscillators
        let mut groups = FxCategory::ALL.to_vec();
        groups.retain(|&g| g != FxCategory::Oscs);
        assert_eq!(ui.picker_groups(&proj), groups);

        // It opens on the last effect used; walk one group right and down to AKA
        assert_eq!(ui.fx_picker.selected, FxCmd::Tmb);
        ui.set_button(Button::Right, true, &mut proj);
        assert_eq!(ui.fx_picker.selected, FxCmd::Stu);
        while ui.fx_picker.selected != FxCmd::Aka {
            ui.set_button(Button::Down, true, &mut proj);
        }
        // Each group remembers where you were
        ui.set_button(Button::Right, true, &mut proj);
        ui.set_button(Button::Left, true, &mut proj);
        assert_eq!(ui.fx_picker.selected, FxCmd::Aka);
        ui.set_button(Button::Edit, false, &mut proj);
        assert_eq!(proj.phrases[0].rows[1].fx[0], FxSlot::new(FxCmd::Aka, FxCmd::Aka.default_val()));

        // Reopening and letting go changes nothing, but another effect gets its own default
        proj.phrases[0].rows[1].fx[0].val = 0xC0;
        ui.set_button(Button::Edit, true, &mut proj);
        ui.set_button(Button::Edit, false, &mut proj);
        assert_eq!(proj.phrases[0].rows[1].fx[0], FxSlot::new(FxCmd::Aka, 0xC0));
        ui.set_button(Button::Edit, true, &mut proj);
        ui.set_button(Button::Down, true, &mut proj);
        ui.set_button(Button::Edit, false, &mut proj);
        assert_eq!(proj.phrases[0].rows[1].fx[0], FxSlot::new(FxCmd::Slk, FxCmd::Slk.default_val()));

        // An effect that can't work here is still shown, and kept, if the slot already has it
        proj.phrases[0].rows[1].fx[0] = FxSlot::new(FxCmd::Ofs, 0x07);
        ui.set_button(Button::Edit, true, &mut proj);
        assert_eq!(ui.fx_picker.selected, FxCmd::Ofs);
        ui.render(&mut fb, &proj, PlayMode::Stopped, &heads, &peaks, &scope);
        ui.set_button(Button::Edit, false, &mut proj);
        assert_eq!(proj.phrases[0].rows[1].fx[0], FxSlot::new(FxCmd::Ofs, 0x07));

        // An empty instrument slot leaves only the groups that need no sound
        proj.phrases[0].rows[1].fx[0] = FxSlot::EMPTY;
        let kind = std::mem::replace(&mut proj.instruments[0].kind, InstrumentKind::None);
        ui.set_button(Button::Edit, true, &mut proj);
        assert_eq!(ui.picker_groups(&proj), [FxCategory::Seq, FxCategory::Move]);
        ui.render(&mut fb, &proj, PlayMode::Stopped, &heads, &peaks, &scope);
        ui.set_button(Button::Edit, false, &mut proj);
        proj.instruments[0].kind = kind;

        // Hold Z + press Opt (X) -> clears the FX slot!
        proj.phrases[0].rows[1].fx[0] = FxSlot::new(FxCmd::Ofs, 0x07);
        ui.set_button(Button::Edit, true, &mut proj);
        assert!(ui.fx_picker.open);
        ui.set_button(Button::Opt, true, &mut proj);
        assert!(!ui.fx_picker.open);
        assert_eq!(proj.phrases[0].rows[1].fx[0].cmd, FxCmd::None);
        assert_eq!(proj.phrases[0].rows[1].fx[0].val, 0);
    }

    #[test]
    fn the_picker_has_a_page_of_the_instruments_settings() {
        use FxCmd::*;
        let mut p = create_demo_project(44100);
        let mut ui = phrase_ui(9, 0, 3);
        let mut fb = Framebuffer::new();
        p.phrases[9].rows[0].instrument = 9;
        let after = [Atk, Dec, Cut, Res, Vol, Pan, Cho, Dly, Rvb];
        for (kind, first, last) in [
            (InstrumentKind::Macrosynth, &[Shp, Tmb, Clr, Hrm][..], &[Trg][..]),
            (InstrumentKind::Rings, &[Shp, Tmb, Clr], &[Trg]),
            (InstrumentKind::Chiptune, &[Shp, Tmb, Clr], &[]),
            (InstrumentKind::Analog, &[Tmb, Clr], &[]),
            (InstrumentKind::Sampler, &[Ofs, Slc, Rev, Bsy], &[]),
        ] {
            p.instruments[9].set_kind(kind);
            ui.set_button(Button::Edit, true, &mut p);
            assert_eq!(ui.picker_cmds(&p, FxCategory::Inst), [first, &after, last].concat(), "{kind:?}");
            assert_eq!(ui.picker_groups(&p).contains(&FxCategory::Oscs), kind == InstrumentKind::Analog);
            ui.set_button(Button::Opt, true, &mut p);
            ui.set_button(Button::Opt, false, &mut p);
            ui.set_button(Button::Edit, false, &mut p);
        }

        // On Analog, SHP is the first oscillator's wave, and Right from it leaves the page
        p.instruments[9].set_kind(InstrumentKind::Analog);
        p.phrases[9].rows[0].fx[0] = FxSlot::new(Shp, 2);
        ui.set_button(Button::Edit, true, &mut p);
        let oscs = [Shp, Lv1, Tn1, Fn1, Fm1, Wv2, Lv2, Tn2, Fn2, Fm2, Wv3, Lv3, Tn3, Fn3];
        assert_eq!(ui.picker_cmds(&p, FxCategory::Oscs), oscs);
        ui.set_button(Button::Down, true, &mut p);
        assert_eq!(ui.fx_picker.selected, Lv1);
        ui.set_button(Button::Right, true, &mut p);
        assert_eq!(ui.fx_picker.selected, Stu);
        ui.set_button(Button::Edit, false, &mut p);

        // With no instrument to go by, everything is there, and scrolls
        p.phrases[9].rows[0].instrument = domtracker_core::model::EMPTY_U8;
        p.phrases[9].rows[0].fx[0] = FxSlot::new(Ofs, 0);
        ui.set_button(Button::Edit, true, &mut p);
        let n = ui.picker_cmds(&p, FxCategory::Inst).len();
        assert_eq!(n, 18);
        for _ in 0..n {
            ui.render(&mut fb, &p, PlayMode::Stopped, &[TrackPlayhead::default(); 8], &[0.0; 8], &[0.0; SCOPE_LEN]);
            ui.set_button(Button::Down, true, &mut p);
        }
        assert_eq!(ui.fx_picker.selected, Ofs);
        ui.set_button(Button::Edit, false, &mut p);

        // An octave at a time
        assert_eq!((Tn2.step_val(0x80, true, true), Tn2.step_val(0x80, false, false)), (0x8C, 0x7F));
    }

    #[test]
    fn new_effects_repeat_the_last_one_entered_or_cleared() {
        let mut p = create_demo_project(44100);
        let cut = FxSlot::new(FxCmd::Cut, 0x35);
        let vol = FxSlot::new(FxCmd::Vol, 0x21);
        p.phrases[9].rows[0].fx = [cut, vol, FxSlot::EMPTY];
        let mut ui = phrase_ui(9, 0, 4);

        // Changing a value remembers its command as well
        tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
        (ui.phrase_row, ui.phrase_col) = (1, 3);
        tap(&mut ui, &mut p, &[Button::Edit]);
        assert_eq!(p.phrases[9].rows[1].fx[0], FxSlot::new(FxCmd::Cut, 0x36));

        // Looking at an empty value doesn't disturb it
        (ui.phrase_row, ui.phrase_col) = (2, 4);
        tap(&mut ui, &mut p, &[Button::Edit]);
        assert_eq!((ui.last_fx_cmd, ui.last_fx_val), (FxCmd::Cut, 0x36));

        // Clearing counts too, whichever button goes down first and from either column
        for (btns, col) in [
            ([Button::Opt, Button::Edit], 5),
            ([Button::Edit, Button::Opt], 5),
            ([Button::Opt, Button::Edit], 6),
        ] {
            p.phrases[9].rows[0].fx[1] = vol;
            ui.remember_fx(cut);
            (ui.phrase_row, ui.phrase_col) = (0, col);
            tap(&mut ui, &mut p, &btns);
            assert_eq!(p.phrases[9].rows[0].fx[1], FxSlot::EMPTY);
            p.phrases[9].rows[3].fx[0] = FxSlot::EMPTY;
            (ui.phrase_row, ui.phrase_col) = (3, 3);
            tap(&mut ui, &mut p, &[Button::Edit]);
            assert_eq!(p.phrases[9].rows[3].fx[0], vol);
        }

        // So does cutting a block, and tables share the memory
        ui.remember_fx(cut);
        tap(&mut ui, &mut p, &[Button::Shift, Button::Opt]);
        tap(&mut ui, &mut p, &[Button::Opt, Button::Edit]);
        assert_eq!(p.phrases[9].rows[3].fx[0], FxSlot::EMPTY);
        (ui.screen, ui.table_id, ui.table_row, ui.table_col) = (Screen::Table, 9, 0, 2);
        tap(&mut ui, &mut p, &[Button::Edit]);
        assert_eq!(p.tables[9].rows[0].fx[0], vol);
    }

    #[test]
    fn clearing_an_empty_effect_enters_fxo() {
        let mut p = create_demo_project(44100);
        let cut = FxSlot::new(FxCmd::Cut, 0x35);
        let fxo = FxSlot::new(FxCmd::Fxo, 0);
        p.phrases[9].rows[0].fx = [FxSlot::EMPTY; 3];
        p.tables[9].rows[0].fx = [FxSlot::EMPTY; 3];
        let mut ui = phrase_ui(9, 0, 0);
        (ui.table_id, ui.table_row) = (9, 0);
        ui.remember_fx(cut);
        for (screen, first) in [(Screen::Phrase, 3), (Screen::Table, 2)] {
            ui.screen = screen;
            for i in 0..6 {
                (ui.phrase_col, ui.table_col) = (first + i, first + i);
                for btns in [[Button::Opt, Button::Edit], [Button::Edit, Button::Opt]] {
                    for (want, hint) in [(fxo, ":FXO 00"), (FxSlot::EMPTY, ":CLEAR")] {
                        let before = if want == fxo { FxSlot::EMPTY } else { fxo };
                        p.phrases[9].rows[0].fx[i / 2] = before;
                        p.tables[9].rows[0].fx[i / 2] = before;
                        ui.set_button(btns[0], true, &mut p);
                        let help = ui.held_help(&p).unwrap().1;
                        assert!(help.ends_with(hint), "{help}");
                        ui.set_button(btns[1], true, &mut p);
                        ui.set_button(btns[1], false, &mut p);
                        ui.set_button(btns[0], false, &mut p);
                        let fx = if screen == Screen::Phrase { p.phrases[9].rows[0].fx } else { p.tables[9].rows[0].fx };
                        assert_eq!(fx[i / 2], want, "{screen:?} {i} {btns:?}");
                        assert_eq!((ui.last_fx_cmd, ui.last_fx_val), (cut.cmd, cut.val), "new effects still copy the last one");
                    }
                }
            }
        }
    }

    #[test]
    fn removing_a_note_clears_its_whole_step() {
        use domtracker_core::model::{PhraseRow, NOTE_OFF};
        let mut p = create_demo_project(44100);
        let fx = FxSlot::new(FxCmd::Cut, 0x35);
        let step = PhraseRow { note: 60, velocity: 0x40, instrument: 0, fx: [fx, FxSlot::EMPTY, FxSlot::EMPTY] };
        p.phrases[9].rows[0] = step;
        let mut ui = phrase_ui(9, 0, 0);
        tap(&mut ui, &mut p, &[Button::Opt, Button::Edit]);
        assert_eq!(p.phrases[9].rows[0], PhraseRow::default());
        assert_eq!((ui.last_fx_cmd, ui.last_fx_val), (fx.cmd, fx.val));
        tap(&mut ui, &mut p, &[Button::Alt, Button::Edit]);
        assert_eq!(p.phrases[9].rows[0], step, "one undo brings the step back");

        // Taking a note-off away leaves an effect on its own step alone
        p.phrases[9].rows[1] = PhraseRow { note: NOTE_OFF, fx: step.fx, ..Default::default() };
        ui.phrase_row = 1;
        tap(&mut ui, &mut p, &[Button::Opt, Button::Edit]);
        assert_eq!(p.phrases[9].rows[1], PhraseRow { fx: step.fx, ..Default::default() });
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

    #[test]
    fn modules_open_from_the_song_browser_and_show_a_report() {
        use crate::state::UiAction;
        let dir = std::env::temp_dir().join(format!("domtracker_mod_browser_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["a.dtr", "b.MOD", "c.wav", "mod.d"] {
            std::fs::write(dir.join(f), "").unwrap();
        }
        let mut p = create_demo_project(44100);
        let mut ui = UiState::default();
        ui.open_project_browser(Some(&dir));
        let names: Vec<&str> = ui.sample_browser.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["..", "a.dtr", "b.MOD", "mod.d"]);
        ui.sample_browser.cursor = 1;
        assert!(matches!(ui.set_button(Button::Edit, true, &mut p), UiAction::LoadProjectFile { .. }));
        ui.set_button(Button::Edit, false, &mut p);

        // Unsaved work is asked about first, as when loading a song
        ui.dirty = true;
        ui.open_project_browser(Some(&dir));
        ui.sample_browser.cursor = 2;
        assert!(matches!(ui.set_button(Button::Edit, true, &mut p), UiAction::None));
        ui.set_button(Button::Edit, false, &mut p);
        ui.set_button(Button::Edit, true, &mut p);
        assert!(matches!(ui.tick_frame(2000), UiAction::ImportModule { path } if path.ends_with("b.MOD")));

        // The press that got here can't dismiss the report
        ui.notify("DONE", vec!["LINE".to_string()]);
        assert!(matches!(ui.tick_frame(5000), UiAction::None));
        assert!(ui.confirm.is_some());
        ui.set_button(Button::Edit, false, &mut p);
        assert!(matches!(ui.set_button(Button::Edit, true, &mut p), UiAction::None));
        assert!(ui.confirm.is_none());
        std::fs::remove_dir_all(&dir).unwrap();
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
        tap(&mut ui, &mut p, &[Button::Shift, Button::Opt]); // whole column
        tap(&mut ui, &mut p, &[Button::Shift, Button::Opt]); // whole phrase
        tap(&mut ui, &mut p, &[Button::Edit, Button::Opt]); // cut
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
    fn one_press_selects_a_whole_effect_to_copy() {
        let mut p = create_demo_project(44100);
        let fx = FxSlot::new(FxCmd::Cut, 0x35);
        p.phrases[9].rows[0].fx[0] = fx;
        let mut ui = phrase_ui(9, 0, 3);
        tap(&mut ui, &mut p, &[Button::Shift, Button::Opt]);
        assert!(ui.selection.is_some(), "letting go of the chord doesn't copy");
        assert!(ui.is_selected(0, 4) && !ui.is_selected(0, 5));
        tap(&mut ui, &mut p, &[Button::Right]);
        assert!(ui.is_selected(0, 6), "one press takes in the next effect");
        tap(&mut ui, &mut p, &[Button::Left]);
        tap(&mut ui, &mut p, &[Button::Opt]);
        assert!(ui.selection.is_none());
        assert_eq!(p.phrases[9].rows[0].fx[0], fx);

        // Pasting works from either half of a slot
        for (row, col, slot) in [(1, 5, 1), (2, 8, 2)] {
            (ui.phrase_row, ui.phrase_col) = (row, col);
            tap(&mut ui, &mut p, &[Button::Alt, Button::Opt]);
            assert_eq!(p.phrases[9].rows[row].fx[slot], fx);
        }
    }

    #[test]
    fn filling_a_block_steps_evenly_between_its_values() {
        use domtracker_core::model::EMPTY_U8;
        let mut p = create_demo_project(44100);
        let (cut, vol) = (|v| FxSlot::new(FxCmd::Cut, v), |v| FxSlot::new(FxCmd::Vol, v));
        let none = FxSlot::EMPTY;
        let rows = &mut p.phrases[9].rows;
        (rows[0].fx[0], rows[3].fx[0]) = (cut(0), cut(3));
        // Down again, unevenly, then a different effect, which has nothing to do with the first
        (rows[6].fx[0], rows[8].fx[0]) = (cut(0), vol(0x40));
        (rows[0].velocity, rows[4].velocity) = (0x10, 0x50);
        (rows[0].note, rows[4].note) = (60, 64);
        (rows[0].instrument, rows[4].instrument) = (0, 4);
        let before = p.phrases[9].clone();

        // Just the column of values, from the first to the last
        let mut ui = phrase_ui(9, 0, 4);
        tap(&mut ui, &mut p, &[Button::Shift, Button::Opt]);
        for _ in 0..3 {
            tap(&mut ui, &mut p, &[Button::Down]);
        }
        ui.pad_hints = true;
        assert!(ui.hint(&ui.context_help(&p)).ends_with("L1+A:FILL"));
        tap(&mut ui, &mut p, &[Button::Shift, Button::Edit]);
        let fx = |p: &domtracker_core::model::Project| p.phrases[9].rows.map(|r| r.fx[0]);
        assert_eq!(fx(&p)[..5], [cut(0), cut(1), cut(2), cut(3), none]);
        assert!(ui.selection.is_some() && !ui.context_help(&p).contains("FILL"));
        // Ready to be moved together
        tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
        assert_eq!(fx(&p)[..5], [cut(1), cut(2), cut(3), cut(4), none]);
        tap(&mut ui, &mut p, &[Button::Alt, Button::Edit]);
        tap(&mut ui, &mut p, &[Button::Alt, Button::Edit]);
        assert_eq!(p.phrases[9], before, "filling is one undo");

        // Everything: volumes and effects fill, but not notes or instruments
        for _ in 0..2 {
            tap(&mut ui, &mut p, &[Button::Shift, Button::Opt]);
        }
        tap(&mut ui, &mut p, &[Button::Shift, Button::Edit]);
        let rows = &p.phrases[9].rows;
        assert_eq!(fx(&p)[3..10], [cut(3), cut(2), cut(1), cut(0), none, vol(0x40), none]);
        assert_eq!(rows.map(|r| r.velocity)[..6], [0x10, 0x20, 0x30, 0x40, 0x50, EMPTY_U8]);
        assert!(rows[1..4].iter().all(|r| r.note == EMPTY_U8 && r.instrument == EMPTY_U8));

        // Tables too
        (p.tables[9].rows[2].fx[1], p.tables[9].rows[4].fx[1]) = (cut(0x20), cut(0x10));
        let mut ui = UiState { screen: Screen::Table, table_id: 9, table_row: 2, table_col: 4, ..Default::default() };
        ui.selection = Some(crate::edit::Selection { row: 4, col: 4 });
        tap(&mut ui, &mut p, &[Button::Shift, Button::Edit]);
        assert_eq!(p.tables[9].rows[3].fx[1], cut(0x18));
    }

    #[test]
    fn adjusting_a_block_moves_every_value_and_undoes_in_one_step() {
        use domtracker_core::model::{PhraseRow, EMPTY_U8, NOTE_OFF};
        let mut p = create_demo_project(44100);
        let fx = |val| [FxSlot::new(FxCmd::Cut, val), FxSlot::EMPTY, FxSlot::EMPTY];
        let row = |note, velocity, instrument, val| PhraseRow { note, velocity, instrument, fx: fx(val) };
        p.phrases[9].rows[0] = row(60, 0x40, 2, 0x10);
        p.phrases[9].rows[1] = row(64, 0x7F, 2, 0xFF);
        p.phrases[9].rows[2].note = NOTE_OFF;
        let before = p.phrases[9].clone();

        let mut ui = phrase_ui(9, 0, 0);
        for _ in 0..3 {
            tap(&mut ui, &mut p, &[Button::Shift, Button::Opt]);
        }
        ui.set_button(Button::Edit, true, &mut p);
        for _ in 0..2 {
            tap(&mut ui, &mut p, &[Button::Right]);
        }
        ui.set_button(Button::Edit, false, &mut p);
        assert_eq!(p.phrases[9].rows[0], row(62, 0x42, 4, 0x12));
        assert_eq!(p.phrases[9].rows[1], row(66, 0x7F, 4, 0xFF));
        assert_eq!(p.phrases[9].rows[2..], before.rows[2..], "nothing appears on empty steps");
        assert!(ui.selection.is_some());

        tap(&mut ui, &mut p, &[Button::Alt, Button::Edit]);
        assert_eq!(p.phrases[9], before, "the whole hold is one undo");
        assert!(ui.selection.is_some());
        tap(&mut ui, &mut p, &[Button::Shift, Button::Alt, Button::Edit]);
        assert_eq!(p.phrases[9].rows[0].note, 62);
        tap(&mut ui, &mut p, &[Button::Alt, Button::Edit]);

        // Two presses select one column, so the rest stays put
        tap(&mut ui, &mut p, &[Button::Shift, Button::Opt]); // cancel
        assert!(ui.selection.is_none());
        (ui.phrase_row, ui.phrase_col) = (1, 0);
        tap(&mut ui, &mut p, &[Button::Shift, Button::Opt]);
        tap(&mut ui, &mut p, &[Button::Shift, Button::Opt]);
        tap(&mut ui, &mut p, &[Button::Edit, Button::Up]);
        assert_eq!(p.phrases[9].rows[0], row(72, 0x40, 2, 0x10));

        // At the top of the range the tune stays in shape
        for _ in 0..9 {
            tap(&mut ui, &mut p, &[Button::Edit, Button::Up]);
        }
        let notes = [p.phrases[9].rows[0].note, p.phrases[9].rows[1].note];
        assert_eq!(notes, [120, 124]);
        assert_eq!(p.phrases[9].rows[3].note, EMPTY_U8);
    }

    #[test]
    fn discarding_unsaved_work_needs_a_fresh_full_hold() {
        use crate::state::UiAction;
        let mut p = create_demo_project(44100);
        let mut ui = UiState { screen: Screen::Project, project_row: 4, ..Default::default() };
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
        for _ in 0..19 {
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
    fn inserting_repeats_the_last_one_and_shift_starts_a_new_one() {
        use domtracker_core::model::EMPTY_U8;
        let mut p = create_demo_project(44100);
        let (insert, new) = ([Button::Edit], [Button::Shift, Button::Edit]);

        let mut ui = UiState { song_row: 0x40, last_chain: 2, ..Default::default() };
        for row in 0x40..0x42 {
            ui.song_row = row;
            tap(&mut ui, &mut p, &insert);
            assert_eq!((p.song[row][0], ui.chain_id, ui.song_row), (2, 2, row));
        }
        ui.song_row = 0x42;
        let free = p.next_unused_chain().unwrap();
        tap(&mut ui, &mut p, &new);
        assert_eq!((p.song[0x42][0], ui.chain_id, ui.last_chain), (free, free, free));

        // The chain is empty so far
        (ui.screen, ui.last_phrase) = (Screen::Chain, 3);
        for row in 0..2 {
            ui.chain_row = row;
            tap(&mut ui, &mut p, &insert);
            assert_eq!((p.chains[free as usize].rows[row].phrase, ui.phrase_id, ui.chain_row), (3, 3, row));
        }
        ui.chain_row = 2;
        let phrase = p.next_unused_phrase().unwrap();
        tap(&mut ui, &mut p, &new);
        assert_eq!((p.chains[free as usize].rows[2].phrase, ui.last_phrase), (phrase, phrase));

        (ui.screen, ui.last_table) = (Screen::Instrument, 7);
        for id in 0..3 {
            p.instruments[id].default_table = EMPTY_U8;
            (ui.inst_id, ui.inst_row) = (id as u8, UiState::inst_table_row(p.instruments[id].kind));
            let want = if id < 2 { 7 } else { p.next_unused_table().unwrap() };
            tap(&mut ui, &mut p, if id < 2 { &insert[..] } else { &new[..] });
            assert_eq!(p.instruments[id].default_table, want);
        }
    }

    #[test]
    fn shift_play_on_chain_loops_the_chain() {
        use crate::state::UiAction;
        let mut p = create_demo_project(44100);
        let mut ui = UiState { screen: Screen::Chain, chain_id: 3, chain_row: 1, song_track: 2, ..Default::default() };
        assert!(matches!(ui.set_button(Button::Play, true, &mut p), UiAction::TogglePlaySong { .. }));
        ui.set_button(Button::Shift, true, &mut p);
        let action = ui.set_button(Button::Play, true, &mut p);
        assert!(matches!(action, UiAction::TogglePlayChain { track: 2, song_row: 0, chain: 3, chain_row: 1 }));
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
        a.font = crate::font::FontId::CutCorner; // a name with a space in it
        let mut b = UiState::default();
        b.apply_settings(&a.settings_text());
        b.apply_settings("garbage\nCOLOR BG zzzzzz\nCOLOR BG \n");
        b.apply_settings("FONT NOPE\nFONT \n");
        assert_eq!((b.theme_id, b.custom_theme, b.font), (a.theme_id, a.custom_theme, a.font));

        assert_eq!(a.hint("{E}+{A}"), format!("Z+{}", crate::state::AUDITION_KEY));
        a.pad_hints = true;
        assert_eq!(a.hint("{E}+{A}"), "A+R1");
    }

    #[test]
    fn every_font_is_complete_and_keeps_hex_digits_apart() {
        use crate::font::FontId;
        for font in FontId::ALL {
            for ch in ('A'..='Z').chain('0'..='9') {
                let g = font.glyph(ch);
                assert!(g.iter().any(|&r| r != 0), "{} has no {ch}", font.name());
                assert!(g.iter().all(|&r| r < 32), "{} {ch} is too wide", font.name());
                assert_eq!(g, font.glyph(ch.to_ascii_lowercase()));
            }
            let hex: Vec<_> = "0123456789ABCDEF".chars().map(|c| font.glyph(c)).collect();
            for (i, a) in hex.iter().enumerate() {
                assert!(!hex[..i].contains(a), "{} repeats hex digit {i:X}", font.name());
            }
        }
    }

    #[test]
    fn font_row_steps_through_fonts_without_touching_the_song() {
        use crate::font::FontId;
        let mut p = create_demo_project(44100);
        let mut ui = UiState {
            screen: Screen::Project,
            project_sub: crate::state::ProjectSubView::Settings,
            settings_row: 2,
            ..Default::default()
        };
        tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
        assert_eq!(ui.font, FontId::Square);
        tap(&mut ui, &mut p, &[Button::Edit, Button::Left]);
        tap(&mut ui, &mut p, &[Button::Edit, Button::Left]);
        assert_eq!(ui.font, FontId::Mainframe);
        assert!(!ui.dirty);
    }

    #[test]
    fn help_lines_fit_the_screen_on_every_device() {
        use crate::state::ProjectSubView as Sub;
        let mut p = create_demo_project(44100);
        let mut ui = phrase_ui(0, 0, 0);
        // With something to paste, as that adds to the hints
        tap(&mut ui, &mut p, &[Button::Shift, Button::Opt]);
        tap(&mut ui, &mut p, &[Button::Opt]);
        let check = |ui: &mut UiState| {
            for (pad, dirs) in [(true, "DPAD"), (false, "ARROWS")] {
                ui.pad_hints = pad;
                let help = ui.hint(&ui.context_help(&p));
                assert!(help.chars().count() <= 52, "too long: {help}");
                assert!(!help.contains('{'), "unknown button in: {help}");
                assert_eq!(ui.hint("{D}"), dirs);
                // Every combination of held buttons
                for bits in 1..32u8 {
                    let on = |i: u8| bits & (1 << i) != 0;
                    let h = &mut ui.held;
                    (h.edit, h.opt, h.shift, h.alt, h.select) = (on(0), on(1), on(2), on(3), on(4));
                    if let Some((buttons, help)) = ui.held_help(&p) {
                        let line = format!("{} {}", ui.hint(buttons), ui.hint(&help));
                        assert!(line.chars().count() <= 52, "too long: {line}");
                        assert!(!line.contains('{'), "unknown button in: {line}");
                    }
                }
                ui.held = Default::default();
            }
        };
        use Screen::*;
        for screen in [Song, Chain, Phrase, Instrument, Table, Groove, Mixer, Perform, Lab] {
            ui.screen = screen;
            for col in 0..4 {
                (ui.phrase_col, ui.inst_row, ui.inst_id) = (col, col, 3);
                check(&mut ui);
            }
            for row in LabRow::ALL {
                ui.lab.row = row;
                check(&mut ui);
            }
            ui.inst_row = 19; // a sampler's TABLE row
            check(&mut ui);
            for col in 0..14 {
                (ui.phrase_col, ui.table_col, ui.chain_col) = (col.min(8), col.min(7), col.min(1));
                (ui.mixer_col, ui.mixer_row, ui.chain_row) = (col, col % 4, col);
                check(&mut ui);
            }
            for row in 0..crate::mods::MOD_ROWS {
                ui.inst_page = InstPage::Mod(row);
                check(&mut ui);
            }
            for row in 0..crate::loops::LOOP_ROWS {
                ui.inst_page = InstPage::Loop(row);
                check(&mut ui);
            }
            for row in 0..crate::oscs::OSC_ROWS {
                (ui.inst_id, ui.inst_page) = (5, InstPage::Osc(row));
                check(&mut ui);
            }
            for row in 0..crate::files::FILE_ROWS {
                for id in [3, 9] {
                    (ui.inst_id, ui.inst_page) = (id, InstPage::File(row));
                    check(&mut ui);
                }
            }
            ui.inst_page = InstPage::Main;
        }
        // Empty cells, and the row numbers in LIVE mode
        (ui.screen, ui.song_row) = (Song, 0x50);
        check(&mut ui);
        (ui.live, ui.on_row_column) = (true, true);
        check(&mut ui);
        ui.on_row_column = false;
        check(&mut ui);
        ui.selection = Some(crate::edit::Selection { row: 0, col: 0 });
        check(&mut ui);
        ui.selection = None;
        ui.screen = Project;
        for sub in [Sub::Main, Sub::NameEdit, Sub::ThemeView, Sub::RenderView, Sub::TimeStats] {
            ui.project_sub = sub;
            check(&mut ui);
        }
        ui.project_sub = Sub::Settings;
        for row in 0..crate::settings::SETTINGS_ROWS {
            ui.settings_row = row;
            check(&mut ui);
        }
        for bundle in [false, true] {
            ui.open_save_as(&p, bundle, crate::state::UiAction::None);
            for (row, naming) in [(0, false), (1, false), (1, true), (2, false)] {
                let panel = ui.save_as.as_mut().unwrap();
                (panel.row, panel.naming) = (row, naming);
                check(&mut ui);
            }
        }
    }

    #[test]
    fn help_fits_for_every_instrument_and_picker() {
        use domtracker_core::model::{InstrumentKind, EMPTY_U8};
        let mut p = create_demo_project(44100);
        let fits = |ui: &mut UiState, p: &domtracker_core::model::Project| {
            for pad in [true, false] {
                ui.pad_hints = pad;
                let (buttons, help) = ui.held_help(p).unwrap_or_else(|| ("", ui.context_help(p)));
                let gap = !buttons.is_empty() as usize;
                let len = ui.hint(buttons).chars().count() + gap + ui.hint(&help).chars().count();
                assert!(len <= 52, "too long: {buttons} {help}");
            }
        };
        for kind in InstrumentKind::ALL {
            p.instruments[0].set_kind(kind);
            let clip = Some(Box::new(p.take_patch(3)));
            for (inst_row, table) in (0..=UiState::inst_table_row(kind)).flat_map(|r| [(r, EMPTY_U8), (r, 5)]) {
                p.instruments[0].default_table = table;
                let mut ui = UiState { screen: Screen::Instrument, inst_row, inst_clip: clip.clone(), ..Default::default() };
                fits(&mut ui, &p);
                for btn in [Button::Shift, Button::Alt, Button::Opt] {
                    ui.set_button(btn, true, &mut p);
                    fits(&mut ui, &p);
                    ui.set_button(btn, false, &mut p);
                }
            }
            // Holding Edit on TYPE and SHAPE opens their pickers
            for inst_row in 0..2 {
                let mut ui = UiState { screen: Screen::Instrument, inst_row, ..Default::default() };
                ui.set_button(Button::Edit, true, &mut p);
                fits(&mut ui, &p);
            }
            for &cmd in FxCmd::ALL {
                p.phrases[0].rows[0].fx[0] = FxSlot::new(cmd, 0x21);
                for col in [3, 4] {
                    let mut ui = phrase_ui(0, 0, col);
                    ui.held.edit = true;
                    fits(&mut ui, &p);
                    ui.fx_picker.open = true;
                    fits(&mut ui, &p);
                }
            }
        }
        // Blocks with a gap to fill
        for (screen, col) in [(Screen::Phrase, 4), (Screen::Table, 3)] {
            let slot = FxSlot::new(FxCmd::Cut, 0x21);
            for row in [0, 2] {
                p.phrases[9].rows[row].fx[0] = slot;
                p.tables[9].rows[row].fx[0] = slot;
            }
            let mut ui = phrase_ui(9, 2, col);
            (ui.screen, ui.table_id, ui.table_row, ui.table_col) = (screen, 9, 2, col);
            ui.selection = Some(crate::edit::Selection { row: 0, col });
            assert!(ui.can_fill(&p));
            fits(&mut ui, &p);
            ui.held.shift = true;
            fits(&mut ui, &p);
            (ui.phrase_row, ui.table_row) = (15, 15); // whole columns, so next is ALL
            fits(&mut ui, &p);
        }
        // Setting pads, and choosing what goes on empty ones
        for bank in 0..crate::perform::BANK_COUNT {
            let mut ui = UiState { screen: Screen::Perform, ..Default::default() };
            ui.perform.bank = bank;
            fits(&mut ui, &p);
            ui.set_button(Button::Shift, true, &mut p);
            ui.set_button(Button::Edit, true, &mut p);
            for _ in 0..30 {
                fits(&mut ui, &p);
                ui.set_button(Button::Down, true, &mut p);
            }
        }
    }

    #[test]
    fn perform_says_what_its_chords_do() {
        let mut p = create_demo_project(44100);
        let mut ui = UiState { screen: Screen::Perform, pad_hints: true, ..Default::default() };
        ui.set_button(Button::Alt, true, &mut p);
        assert!(ui.held_help(&p).unwrap().1.contains("PAD:LATCH"));
        ui.set_button(Button::Shift, true, &mut p);
        assert_eq!(ui.held_help(&p).unwrap().1, "{P}:DEV OVERLAY", "it doesn't quit here");
        ui.set_button(Button::Alt, false, &mut p);
        assert!(ui.held_help(&p).unwrap().1.contains("{P}:PHRASE"));
    }

    #[test]
    fn the_bottom_row_says_what_a_held_button_does() {
        let mut p = create_demo_project(44100);
        let mut ui = phrase_ui(0, 0, 0);
        ui.pad_hints = true;
        let line = |ui: &UiState, p: &domtracker_core::model::Project| match ui.held_help(p) {
            Some((buttons, help)) => format!("{} {}", ui.hint(buttons), ui.hint(&help)),
            None => ui.hint(&ui.context_help(p)),
        };
        let idle = line(&ui, &p);
        assert!(idle.contains("L1+B:BLOCK"), "{idle}");
        for (btn, want) in [
            (Button::Edit, "A+ ←→:SEMITONE  ↑↓:OCTAVE  B:CLEAR"),
            (Button::Opt, "B+ ←→:TRACK  ↑↓:PHRASE  A:CLEAR"),
            (Button::Shift, "L1+ DPAD:SCREEN  B:BLOCK  START:SONG"),
            (Button::Alt, "R1+ A:UNDO  L1+A:REDO"),
            (Button::Select, "SELECT+ DPAD:SCREEN"),
        ] {
            ui.set_button(btn, true, &mut p);
            assert_eq!(line(&ui, &p), want);
            ui.set_button(btn, false, &mut p);
            assert_eq!(line(&ui, &p), idle);
        }

        // Selecting a block shows how to paste over it, and holding a button what that does to it
        tap(&mut ui, &mut p, &[Button::Shift, Button::Opt]);
        assert_eq!(line(&ui, &p), "A+DPAD:CHANGE  B:COPY  B+A:CUT  R1+B:PASTE");
        ui.set_button(Button::Shift, true, &mut p);
        assert!(line(&ui, &p).contains("B:COLUMN"));
        ui.set_button(Button::Shift, false, &mut p);
        ui.set_button(Button::Opt, true, &mut p);
        assert_eq!(line(&ui, &p), "B+ RELEASE:COPY  A:CUT");
        ui.set_button(Button::Opt, false, &mut p);

        // Once copied, the message leaves pasting to the bottom row, wherever the block can go
        assert_eq!(ui.status_msg, "COPIED 1X1");
        assert!(line(&ui, &p).contains("R1+B:PASTE"));
        ui.set_button(Button::Alt, true, &mut p);
        assert!(line(&ui, &p).contains("B:PASTE"));
        ui.set_button(Button::Alt, false, &mut p);
        ui.screen = Screen::Song;
        assert!(!line(&ui, &p).contains("PASTE"), "notes don't go in the song");

        // The LAB's second page changes how a slice plays, not where it is
        (ui.screen, ui.inst_id, ui.held.shift) = (Screen::Lab, 3, true);
        for (row, splits) in [(LabRow::Slice, true), (LabRow::Pitch, false)] {
            ui.lab.row = row;
            assert_eq!(line(&ui, &p).contains("A:SPLIT"), splits);
        }
        (ui.held.shift, ui.held.edit) = (false, true);
        assert_eq!(line(&ui, &p), "A+ ←→:SEMITONE  ↑↓:OCTAVE  B:RESET");

        // FM is below the oscillators, and isn't laid out like them
        (ui.screen, ui.inst_id) = (Screen::Instrument, 5);
        p.instruments[5].kind = InstrumentKind::Analog;
        for row in [12, 13] {
            ui.inst_page = InstPage::Osc(row);
            assert_eq!(line(&ui, &p), "A+ ←→:+-1  ↑↓:+-16  B:FM OFF");
        }

        // CMB's value is a note
        (ui.screen, ui.phrase_col, ui.table_col) = (Screen::Phrase, 4, 3);
        for (cmd, want) in [(FxCmd::Cut, "↑↓:+-16"), (FxCmd::Cmb, "↑↓:OCTAVE")] {
            p.phrases[ui.phrase_id as usize].rows[ui.phrase_row].fx[0].cmd = cmd;
            p.tables[ui.table_id as usize].rows[ui.table_row].fx[0].cmd = cmd;
            for screen in [Screen::Phrase, Screen::Table] {
                ui.screen = screen;
                assert!(line(&ui, &p).contains(want), "{}", line(&ui, &p));
            }
        }
    }

    #[test]
    fn messages_leave_the_controls_in_view() {
        let p = create_demo_project(44100);
        let shot = |ui: &UiState| {
            let mut fb = Framebuffer::new();
            let heads = [TrackPlayhead::default(); 8];
            ui.render(&mut fb, &p, PlayMode::Stopped, &heads, &[0.0; 8], &[0.0; SCOPE_LEN]);
            fb.pixels
        };
        let bottom = crate::framebuffer::FB_W * 4 * 21; // everything below the header
        for screen in [Screen::Song, Screen::Phrase, Screen::Instrument, Screen::Perform] {
            let mut ui = UiState { screen, status_ttl: 0, ..Default::default() };
            let quiet = shot(&ui);
            ui.set_status("LATCHED - TAP THE PAD TO END IT");
            let message = shot(&ui);
            assert!(message[..bottom] != quiet[..bottom], "the message shows in the header");
            assert!(message[bottom..] == quiet[bottom..], "and covers nothing else");
            ui.status_ttl = 0;
            ui.render_cfg.progress = Some(0.5);
            assert!(shot(&ui)[bottom..] == quiet[bottom..]);
        }
    }

    #[test]
    fn the_whole_song_comes_before_one_bar() {
        use crate::state::{ProjectSubView, UiAction};
        let mut p = create_demo_project(44100);
        let mut ui = UiState { screen: Screen::Project, project_sub: ProjectSubView::RenderView, ..Default::default() };
        ui.render_cfg.cursor = 1;
        ui.set_button(Button::Edit, true, &mut p);
        for (btn, bars) in [
            (Button::Left, None),
            (Button::Right, Some(1)),
            (Button::Up, Some(9)),
            (Button::Down, Some(1)),
            (Button::Left, None),
            (Button::Up, Some(8)),
            (Button::Down, None),
        ] {
            tap(&mut ui, &mut p, &[btn]);
            assert_eq!(ui.render_cfg.bars, bars);
        }
        ui.set_button(Button::Edit, false, &mut p);
        ui.render_cfg.cursor = 2;
        let action = ui.set_button(Button::Edit, true, &mut p);
        assert!(matches!(action, UiAction::RenderExport { bars: None, .. }));
    }

    #[test]
    fn replacing_another_song_needs_a_hold_and_can_be_cancelled() {
        use crate::state::UiAction;
        let mut p = create_demo_project(44100);
        let mut ui = UiState::default();
        ui.ask_overwrite("A.dtr".into(), "A".into(), Box::new(UiAction::Quit));
        tap(&mut ui, &mut p, &[Button::Edit]);
        assert!(matches!(ui.tick_frame(5000), UiAction::None), "a tap is not enough");
        ui.set_button(Button::Edit, true, &mut p);
        assert!(matches!(ui.tick_frame(800), UiAction::SaveTo { next, .. } if matches!(*next, UiAction::Quit)));
        ui.set_button(Button::Edit, false, &mut p);

        ui.ask_overwrite("A.dtr".into(), "A".into(), Box::new(UiAction::Quit));
        tap(&mut ui, &mut p, &[Button::Opt]);
        assert!(ui.confirm.is_none());
    }

    #[test]
    fn mixer_pans_tracks_below_their_levels() {
        let mut p = create_demo_project(44100);
        let mut ui = UiState { screen: Screen::Mixer, ..Default::default() };
        let volumes = p.mixer.track_volume;
        tap(&mut ui, &mut p, &[Button::Right]);
        tap(&mut ui, &mut p, &[Button::Down]);
        tap(&mut ui, &mut p, &[Button::Right]);
        assert_eq!((ui.mixer_col, ui.mixer_row), (2, 1));
        tap(&mut ui, &mut p, &[Button::Edit, Button::Left]);
        assert_eq!((p.mixer.track_pan[2], p.mixer.track_volume), (0x7F, volumes));
        tap(&mut ui, &mut p, &[Button::Up]);
        tap(&mut ui, &mut p, &[Button::Edit, Button::Left]);
        assert_eq!((p.mixer.track_pan[2], p.mixer.track_volume[2]), (0x7F, volumes[2] - 1));

        // Ducking is below pan, and skips the track itself
        tap(&mut ui, &mut p, &[Button::Down]);
        tap(&mut ui, &mut p, &[Button::Down]);
        let mut seen = vec![];
        for _ in 0..9 {
            tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
            seen.push(p.mixer.duck_by[2]);
        }
        assert_eq!(seen, [1, 2, 4, 5, 6, 7, 8, 8, 8]);
        for _ in 0..9 {
            tap(&mut ui, &mut p, &[Button::Edit, Button::Left]);
        }
        assert_eq!(p.mixer.duck_by, [0; 8]);
        tap(&mut ui, &mut p, &[Button::Down]);
        tap(&mut ui, &mut p, &[Button::Down]);
        tap(&mut ui, &mut p, &[Button::Edit, Button::Left]);
        assert_eq!((ui.mixer_row, p.mixer.duck_amount[2]), (3, 0xBF));

        // The settings on the right are a list, and left goes back to the tracks
        for _ in 0..9 {
            tap(&mut ui, &mut p, &[Button::Right]);
        }
        assert_eq!(ui.mixer_col, 8);
        tap(&mut ui, &mut p, &[Button::Up]);
        assert_eq!(ui.mixer_col, 8);
        for _ in 0..9 {
            tap(&mut ui, &mut p, &[Button::Down]);
        }
        assert_eq!(ui.mixer_col, 13);
        tap(&mut ui, &mut p, &[Button::Left]);
        assert_eq!(ui.mixer_col, 7);
    }

    #[test]
    fn perform_pads_hold_stack_latch_and_outlive_the_screen() {
        use crate::state::UiAction;
        use domtracker_core::fx::FxCmd;
        use domtracker_core::perform::Bend;

        let mut p = create_demo_project(44100);
        let before = p.phrases.clone();
        let mut ui = UiState { screen: Screen::Perform, ..Default::default() };
        // LOOP is on Edit and GATE on the left pad. The D-pad shapes whichever was pressed last
        let a = ui.set_button(Button::Edit, true, &mut p);
        assert!(matches!(a, UiAction::Bend { mask: 1, bend: Some(Bend::Loop(4)), .. }));
        let a = ui.set_button(Button::Left, true, &mut p);
        assert!(matches!(a, UiAction::Bend { mask: 1, bend: Some(Bend::Loop(3)), .. }));
        assert!(matches!(ui.set_button(Button::Up, true, &mut p), UiAction::None), "LOOP has one setting");
        let gate = |a: &UiAction| match *a {
            UiAction::LiveFx { mask, fx, on, .. } if fx.cmd() == FxCmd::Gat => Some((mask, fx.val(), on)),
            _ => None,
        };
        assert_eq!(gate(&ui.set_button(Button::PadLeft, true, &mut p)), Some((1, 0x48, true)));
        assert_eq!(gate(&ui.set_button(Button::Right, true, &mut p)), Some((1, 0x88, true)));
        assert_eq!(gate(&ui.set_button(Button::Up, true, &mut p)), Some((1, 0x8C, true)));
        assert_eq!((ui.song_track, ui.perform.bank), (0, 0), "the D-pad only shapes while a pad is held");
        // Letting one go leaves the other, which the D-pad goes back to
        assert_eq!(gate(&ui.set_button(Button::PadLeft, false, &mut p)), Some((1, 0x8C, false)));
        let a = ui.set_button(Button::Left, true, &mut p);
        assert!(matches!(a, UiAction::Bend { bend: Some(Bend::Loop(2)), .. }));
        // A hold ends when it's let go, even after leaving the screen
        ui.set_button(Button::Shift, true, &mut p);
        ui.set_button(Button::Left, true, &mut p);
        ui.set_button(Button::Shift, false, &mut p);
        assert_eq!(ui.screen, Screen::Mixer);
        let a = ui.set_button(Button::Edit, false, &mut p);
        assert!(matches!(a, UiAction::Bend { mask: 1, bend: None, .. }));
        ui.screen = Screen::Perform;

        // Alt latches everything held, and a latched pad ends with a tap. Its settings are kept
        ui.set_button(Button::PadLeft, true, &mut p);
        ui.set_button(Button::Edit, true, &mut p);
        ui.set_button(Button::Alt, true, &mut p);
        ui.set_button(Button::Alt, false, &mut p);
        assert_eq!(ui.perform.group, 0, "latching is not a tap");
        for btn in [Button::Edit, Button::PadLeft] {
            assert!(matches!(ui.set_button(btn, false, &mut p), UiAction::None));
        }
        assert_eq!(gate(&ui.set_button(Button::PadLeft, true, &mut p)), Some((1, 0x8C, true)));
        assert_eq!(gate(&ui.set_button(Button::PadLeft, false, &mut p)), Some((1, 0x8C, false)));
        // With Alt down first, a pad starts latched
        ui.set_button(Button::Alt, true, &mut p);
        assert!(gate(&ui.set_button(Button::PadLeft, true, &mut p)).is_some());
        assert!(matches!(ui.set_button(Button::PadLeft, false, &mut p), UiAction::None));
        ui.set_button(Button::Alt, false, &mut p);
        assert_eq!(ui.perform.group, 0);

        // Performing never edits the song
        assert_eq!(p.phrases, before);
        assert!(!ui.dirty);
    }

    #[test]
    fn a_hidden_chord_on_perform_shows_the_developer_overlay() {
        use crate::state::UiAction;
        let mut p = create_demo_project(44100);
        let mut ui = UiState { screen: Screen::Perform, ..Default::default() };
        for (chord, on) in [([Button::Shift, Button::Alt], true), ([Button::Alt, Button::Shift], false)] {
            for btn in chord.into_iter().chain([Button::Play]) {
                assert!(matches!(ui.set_button(btn, true, &mut p), UiAction::None), "it doesn't start the song");
            }
            for btn in chord.into_iter().chain([Button::Play]) {
                ui.set_button(btn, false, &mut p);
            }
            assert_eq!((ui.dev_overlay, ui.perform.group), (on, 0));
        }
        // Play still plays
        assert!(matches!(ui.set_button(Button::Play, true, &mut p), UiAction::TogglePlaySong { .. }));
    }

    #[test]
    fn shift_sets_a_pad_without_playing_it() {
        use crate::state::UiAction;
        let mut p = create_demo_project(44100);
        let mut ui = UiState { screen: Screen::Perform, ..Default::default() };
        let gate = |a: &UiAction| match *a {
            UiAction::LiveFx { fx, on, .. } => Some((fx.val(), on)),
            _ => None,
        };
        // Nothing is sent for the press, the changes, a latch or the release, nor does the screen change
        for (btn, down) in [
            (Button::Shift, true),
            (Button::PadLeft, true),
            (Button::Right, true),
            (Button::Right, false),
            (Button::Alt, true),
            (Button::Alt, false),
            (Button::Shift, false),
            (Button::Up, true),
            (Button::Up, false),
            (Button::PadLeft, false),
        ] {
            assert!(matches!(ui.set_button(btn, down, &mut p), UiAction::None), "{btn:?}");
            assert_eq!((ui.screen, ui.song_track, ui.perform.bank), (Screen::Perform, 0, 0));
        }
        assert_eq!(ui.perform.group, 0);
        // The pad then plays as it was set
        assert_eq!(gate(&ui.set_button(Button::PadLeft, true, &mut p)), Some((0x8C, true)));
        // Setting another pad leaves this one playing, and the D-pad comes back to it
        ui.set_button(Button::Shift, true, &mut p);
        assert!(matches!(ui.set_button(Button::Edit, true, &mut p), UiAction::None));
        assert!(ui.allows_repeat());
        assert!(matches!(ui.set_button(Button::Left, true, &mut p), UiAction::None));
        assert!(matches!(ui.set_button(Button::Edit, false, &mut p), UiAction::None));
        ui.set_button(Button::Shift, false, &mut p);
        assert_eq!(gate(&ui.set_button(Button::Left, true, &mut p)), Some((0x4C, true)));
        assert_eq!(gate(&ui.set_button(Button::PadLeft, false, &mut p)), Some((0x4C, false)));
    }

    #[test]
    fn perform_picks_tracks_banks_mutes_and_solos() {
        use crate::state::UiAction;
        let mut p = create_demo_project(44100);
        let mut ui = UiState { screen: Screen::Perform, ..Default::default() };
        tap(&mut ui, &mut p, &[Button::Alt]);
        tap(&mut ui, &mut p, &[Button::Down]);
        tap(&mut ui, &mut p, &[Button::Down]);
        tap(&mut ui, &mut p, &[Button::Alt]);
        assert_eq!((ui.song_track, ui.perform.group), (2, 0b101));
        let a = ui.set_button(Button::Edit, true, &mut p);
        assert!(matches!(a, UiAction::Bend { mask: 0b101, bend: Some(_), .. }));
        ui.set_button(Button::Edit, false, &mut p);

        // Mutes and solos go by the group too, and make it all the same before switching it off
        p.mixer.track_muted[0] = true;
        tap(&mut ui, &mut p, &[Button::Alt, Button::Left]);
        assert_eq!(p.mixer.track_muted[..4], [true, false, true, false]);
        tap(&mut ui, &mut p, &[Button::Alt, Button::Left]);
        assert!(!p.mixer.track_muted.contains(&true));
        tap(&mut ui, &mut p, &[Button::Alt, Button::Right]);
        assert_eq!(p.mixer.track_solo[..4], [true, false, true, false]);
        tap(&mut ui, &mut p, &[Button::Alt, Button::Up]);
        assert_eq!(ui.perform.group, 0xFF);
        tap(&mut ui, &mut p, &[Button::Alt, Button::Up]);
        assert_eq!(ui.perform.group, 0);
        ui.set_button(Button::Alt, true, &mut p);
        assert!(matches!(ui.set_button(Button::Down, true, &mut p), UiAction::Regroup));
        ui.set_button(Button::Alt, false, &mut p);

        // Banks wrap, and put other moves under the same buttons
        tap(&mut ui, &mut p, &[Button::Left]);
        assert_eq!(ui.perform.bank, crate::perform::BANK_COUNT - 1);
        tap(&mut ui, &mut p, &[Button::Right]);
        tap(&mut ui, &mut p, &[Button::Right]);
        assert_eq!((ui.perform.bank, ui.song_track), (1, 2));
        let a = ui.set_button(Button::Edit, true, &mut p);
        assert!(matches!(a, UiAction::LiveFx { mask: 0b100, fx, on: true, .. } if fx.cmd() == FxCmd::Tps));
        assert!(!ui.dirty);
    }

    #[test]
    fn letting_go_of_reverse_goes_back_to_a_bend_still_held() {
        use crate::state::UiAction;
        use domtracker_core::perform::Bend;
        let mut p = create_demo_project(44100);
        let mut ui = UiState { screen: Screen::Perform, ..Default::default() };
        ui.set_button(Button::Edit, true, &mut p); // LOOP
        ui.perform.bank = 3; // REVERSE is on Opt here
        let a = ui.set_button(Button::Opt, true, &mut p);
        assert!(matches!(a, UiAction::Bend { bend: Some(Bend::Reverse), .. }));
        let a = ui.set_button(Button::Opt, false, &mut p);
        assert!(matches!(a, UiAction::Bend { bend: Some(Bend::Loop(4)), .. }));
    }

    #[test]
    fn the_extra_face_buttons_are_pads_only_on_perform() {
        let mut ui = UiState::default();
        assert_eq!(ui.resolve_button(Button::PadLeft, true), Button::Shift);
        // Let go on PERFORM, it's still the Shift it was pressed as, and the other way around
        ui.screen = Screen::Perform;
        assert_eq!(ui.resolve_button(Button::PadLeft, false), Button::Shift);
        assert_eq!(ui.resolve_button(Button::PadTop, true), Button::PadTop);
        ui.screen = Screen::Song;
        assert_eq!(ui.resolve_button(Button::PadTop, false), Button::PadTop);
        assert_eq!(ui.resolve_button(Button::PadTop, true), Button::Alt);
        assert_eq!(ui.resolve_button(Button::Edit, true), Button::Edit);
    }

    #[test]
    fn shift_and_a_tap_of_alt_choose_when_pads_start() {
        use crate::state::UiAction;
        use domtracker_core::perform::Quantize;
        let mut p = create_demo_project(44100);
        let mut ui = UiState { screen: Screen::Perform, ..Default::default() };
        for expect in [Quantize::Eighth, Quantize::Quarter, Quantize::Half, Quantize::Bar, Quantize::Off, Quantize::Eighth] {
            // Shift may be let go first
            for (btn, down) in [(Button::Shift, true), (Button::Alt, true), (Button::Shift, false), (Button::Alt, false)] {
                ui.set_button(btn, down, &mut p);
            }
            assert_eq!((ui.perform.quantize, ui.perform.group), (expect, 0));
        }
        // Only the press waits. Changing it and letting go don't
        let start = |a: UiAction| match a {
            UiAction::Bend { start, .. } | UiAction::LiveFx { start, .. } => start,
            a => panic!("{a:?}"),
        };
        for btn in [Button::Edit, Button::PadLeft] {
            assert_eq!(start(ui.set_button(btn, true, &mut p)), Some(Quantize::Eighth));
            assert_eq!(start(ui.set_button(Button::Left, true, &mut p)), None);
            assert_eq!(start(ui.set_button(btn, false, &mut p)), None);
        }
        // It's remembered
        let mut later = UiState::default();
        later.apply_settings(&ui.settings_text());
        later.apply_settings("QUANTIZE NOPE");
        assert_eq!(later.perform.quantize, Quantize::Eighth);
    }

    #[test]
    fn empty_banks_take_moves_with_settings_of_their_own() {
        use crate::perform::{BANK_COUNT, USER_BANKS};
        use crate::state::UiAction;
        let mut p = create_demo_project(44100);
        let mut ui = UiState { screen: Screen::Perform, ..Default::default() };
        ui.perform.bank = BANK_COUNT - USER_BANKS;
        let stutter = |a: UiAction| match a {
            UiAction::LiveFx { fx, on, .. } if fx.cmd() == FxCmd::Stu => Some((fx.amount(), on)),
            UiAction::None => None,
            a => panic!("{a:?}"),
        };
        let help = |ui: &UiState, p: &_| {
            let help = ui.hint(&ui.held_help(p).unwrap().1);
            assert!(help.chars().count() <= 52, "{help}");
            help
        };
        // Letting go without choosing leaves it empty, and latching an empty pad does nothing
        tap(&mut ui, &mut p, &[Button::Edit]);
        tap(&mut ui, &mut p, &[Button::Alt, Button::Edit]);
        assert!(!ui.settings_text().contains("PAD "));
        assert_eq!(ui.perform.group, 0);

        // STUTTER is the second move of the third bank. Audition goes on to its settings
        for (pad, faster) in [(Button::Edit, 0), (Button::Opt, 2)] {
            assert_eq!(stutter(ui.set_button(pad, true, &mut p)), None);
            tap(&mut ui, &mut p, &[Button::Alt]);
            for btn in [Button::Right, Button::Right, Button::Right, Button::Down] {
                assert_eq!(stutter(ui.set_button(btn, true, &mut p)), None);
            }
            assert!(help(&ui, &p).contains("SET VALUES"));
            tap(&mut ui, &mut p, &[Button::Alt]);
            assert!(help(&ui, &p).contains("CHANGE MOVE"));
            for _ in 0..faster {
                assert_eq!(stutter(ui.set_button(Button::Right, true, &mut p)), None);
            }
            assert_eq!(stutter(ui.set_button(pad, false, &mut p)), None);
        }
        assert_eq!((ui.song_track, ui.perform.group), (0, 0));

        // Each plays its own way. Letting one go brings back the other, which is still held
        assert_eq!(stutter(ui.set_button(Button::Edit, true, &mut p)), Some(("1/16", true)));
        assert_eq!(stutter(ui.set_button(Button::Opt, true, &mut p)), Some(("1/64", true)));
        assert_eq!(stutter(ui.set_button(Button::Opt, false, &mut p)), Some(("1/16", true)));
        assert_eq!(stutter(ui.set_button(Button::Edit, false, &mut p)), Some(("1/16", false)));
        // So does the one on CHOP
        ui.perform.bank = 2;
        assert_eq!(stutter(ui.set_button(Button::Opt, true, &mut p)), Some(("1/16", true)));
        ui.set_button(Button::Opt, false, &mut p);

        // They're remembered, whatever else is in the file
        let text = ui.settings_text();
        let mut later = UiState { screen: Screen::Perform, ..Default::default() };
        later.apply_settings(&text);
        assert_eq!(later.settings_text(), text);
        for bad in ["PAD", "PAD 7 1 0 0 LOOP", "PAD 0 0 0 0 LOOP", "PAD 1 3 0 0 NOPE", "PAD 1 3 LOOP"] {
            later.apply_settings(bad);
        }
        assert_eq!(later.settings_text(), text);
        later.apply_settings("PAD 6 4 99 99 TAPE STOP");
        later.perform.bank = BANK_COUNT - 1;
        let a = later.set_button(Button::PadLeft, true, &mut p);
        assert!(matches!(a, UiAction::LiveFx { fx, .. } if fx.cmd() == FxCmd::Tps && fx.amount() == "4 BT"));

        // Shift and a pad, then Audition, chooses again. Going back to the same move keeps its settings
        ui.perform.bank = BANK_COUNT - USER_BANKS;
        let change = |ui: &mut UiState, p: &mut _, steps: &[Button]| {
            ui.set_button(Button::Shift, true, p);
            ui.set_button(Button::Opt, true, p);
            ui.set_button(Button::Shift, false, p);
            tap(ui, p, &[Button::Alt]);
            for &b in steps {
                tap(ui, p, &[b]);
            }
            ui.set_button(Button::Opt, false, p);
        };
        change(&mut ui, &mut p, &[Button::Right, Button::Left]);
        assert_eq!(ui.settings_text(), text);
        change(&mut ui, &mut p, &[Button::Left, Button::Left, Button::Left]);
        assert_eq!(ui.settings_text().matches("PAD ").count(), 1, "NONE empties it");
        assert!(!ui.dirty);
    }

    #[test]
    fn help_fits_for_every_pad_held() {
        let mut p = create_demo_project(44100);
        for pad_hints in [true, false] {
            let mut ui = UiState { screen: Screen::Perform, pad_hints, ..Default::default() };
            for bank in 0..crate::perform::BANK_COUNT - crate::perform::USER_BANKS {
                ui.perform.bank = bank;
                for btn in [Button::Edit, Button::Opt, Button::PadTop, Button::PadLeft] {
                    ui.set_button(btn, true, &mut p);
                    let (_, help) = ui.held_help(&p).unwrap();
                    let help = ui.hint(&help);
                    assert!(help.chars().count() <= 52 && help.contains("LATCH"), "{help}");
                    ui.set_button(btn, false, &mut p);
                }
            }
        }
    }

    #[test]
    fn live_mode_has_a_row_column_that_launches_but_never_edits() {
        use crate::state::UiAction;
        let mut p = create_demo_project(44100);
        let before = p.song.clone();
        let mut ui = UiState { live: true, song_row: 1, ..Default::default() };
        let mut tap = |ui: &mut UiState, held: &[Button], btn: Button| {
            for &b in held {
                ui.set_button(b, true, &mut p);
            }
            let action = ui.set_button(btn, true, &mut p);
            for &b in held.iter().chain([&btn]) {
                ui.set_button(b, false, &mut p);
            }
            action
        };
        tap(&mut ui, &[], Button::Left);
        assert!(ui.on_song_row());
        assert!(matches!(tap(&mut ui, &[], Button::Play), UiAction::LaunchOrStop { row: 1, mask: 0xFF }));
        for (held, btn) in [
            (&[][..], Button::Edit),
            (&[Button::Edit], Button::Up),
            (&[Button::Edit], Button::Opt),
            (&[Button::Opt], Button::Edit),
            (&[Button::Shift], Button::Edit),
            (&[Button::Shift], Button::Opt),
            (&[Button::Alt], Button::Opt),
        ] {
            assert!(matches!(tap(&mut ui, held, btn), UiAction::None));
        }
        assert!(ui.selection.is_none() && !ui.dirty);
        tap(&mut ui, &[], Button::Down);
        assert_eq!((ui.on_song_row(), ui.song_row), (true, 2));
        tap(&mut ui, &[], Button::Left);
        assert_eq!((ui.on_song_row(), ui.song_track), (false, 7));
        tap(&mut ui, &[], Button::Right);
        assert!(ui.on_song_row());
        tap(&mut ui, &[], Button::Right);
        assert_eq!((ui.on_song_row(), ui.song_track), (false, 0));
        // SONG mode has no such column
        tap(&mut ui, &[], Button::Left);
        tap(&mut ui, &[Button::Shift], Button::Left);
        assert_eq!((ui.live, ui.on_song_row()), (false, false));
        tap(&mut ui, &[], Button::Left);
        assert_eq!((ui.on_song_row(), ui.song_track), (false, 7));
        assert!(p.song == before);
    }

    #[test]
    fn live_mode_launches_cells_and_rows_without_editing() {
        use crate::state::UiAction;
        let mut p = create_demo_project(44100);
        let mut ui = UiState { song_row: 2, song_track: 3, ..Default::default() };
        let before = p.song.clone();
        let mut press = |ui: &mut UiState, held: &[Button], btn: Button| {
            for &b in held {
                assert!(matches!(ui.set_button(b, true, &mut p), UiAction::None | UiAction::Audition { .. }));
            }
            let action = ui.set_button(btn, true, &mut p);
            for &b in held.iter().chain([&btn]) {
                ui.set_button(b, false, &mut p);
            }
            action
        };
        assert!(matches!(press(&mut ui, &[], Button::Play), UiAction::TogglePlaySong { start_row: 2 }));
        assert!(matches!(press(&mut ui, &[Button::Shift], Button::Left), UiAction::SetLive(true)));
        assert_eq!(ui.screen, Screen::Song);
        assert!(matches!(press(&mut ui, &[], Button::Play), UiAction::LaunchOrStop { row: 2, mask: 0b1000 }));
        assert!(matches!(press(&mut ui, &[Button::Shift], Button::Play), UiAction::Launch { row: 2, mask: 0xFF }));
        assert!(matches!(press(&mut ui, &[], Button::Alt), UiAction::None), "no stray audition note");
        assert!(matches!(press(&mut ui, &[Button::Alt], Button::Play), UiAction::StopAll));
        // The other screens keep their usual Play button
        ui.screen = Screen::Phrase;
        assert!(matches!(press(&mut ui, &[], Button::Play), UiAction::TogglePlayPhrase { .. }));
        ui.screen = Screen::Song;
        assert!(matches!(press(&mut ui, &[Button::Shift], Button::Left), UiAction::SetLive(false)));
        // A gamepad uses Select instead, whose other moves still follow the map
        ui.pad_hints = true;
        assert!(matches!(press(&mut ui, &[Button::Shift], Button::Left), UiAction::None));
        assert!(matches!(press(&mut ui, &[Button::Select], Button::Left), UiAction::SetLive(true)));
        assert!(matches!(press(&mut ui, &[Button::Select], Button::Left), UiAction::SetLive(false)));
        assert_eq!(ui.screen, Screen::Song);
        press(&mut ui, &[Button::Select], Button::Right);
        assert_eq!(ui.screen, Screen::Chain);
        press(&mut ui, &[Button::Select], Button::Left);
        assert_eq!((ui.screen, ui.live), (Screen::Song, false));
        assert_eq!((p.song == before, ui.dirty), (true, false));
    }

    #[test]
    fn select_opens_a_map_that_the_dpad_follows() {
        let mut p = create_demo_project(44100);
        let mut ui = UiState { screen: Screen::Phrase, phrase_row: 3, ..Default::default() };
        let before = p.phrases.clone();
        ui.set_button(Button::Select, true, &mut p);
        assert!(ui.map_open() && !ui.allows_repeat());

        let mut go = |ui: &mut UiState, btn: Button| {
            ui.set_button(btn, true, &mut p);
            ui.set_button(btn, false, &mut p);
            ui.screen
        };
        // Up or down and back returns to the same screen, from every column
        for (screen, up, down) in [
            (Screen::Song, Screen::Project, Screen::Mixer),
            (Screen::Chain, Screen::Project, Screen::Mixer),
            (Screen::Phrase, Screen::Groove, Screen::Perform),
            (Screen::Instrument, Screen::Lab, Screen::Perform),
            (Screen::Table, Screen::Lab, Screen::Perform),
        ] {
            ui.screen = screen;
            assert_eq!([go(&mut ui, Button::Up), go(&mut ui, Button::Down)], [up, screen]);
            assert_eq!([go(&mut ui, Button::Down), go(&mut ui, Button::Up)], [down, screen]);
        }
        // Wide screens sit side by side, and the edges stop
        assert_eq!(go(&mut ui, Button::Down), Screen::Perform);
        assert_eq!(go(&mut ui, Button::Left), Screen::Mixer);
        assert_eq!(go(&mut ui, Button::Left), Screen::Mixer);
        assert_eq!(go(&mut ui, Button::Down), Screen::Mixer);
        assert_eq!(go(&mut ui, Button::Right), Screen::Perform);

        // Nothing is edited while looking at the map
        for btn in [Button::Edit, Button::Opt, Button::Alt] {
            go(&mut ui, btn);
        }
        assert_eq!((p.phrases, ui.dirty, ui.perform.group), (before, false, 0));
    }

    #[test]
    fn holding_shift_on_a_keyboard_shows_the_map_but_chords_still_work() {
        let mut p = create_demo_project(44100);
        let mut ui = UiState::default();
        ui.set_button(Button::Shift, true, &mut p);
        ui.tick_frame(100);
        assert!(!ui.map_visible(), "a quick chord must not flash the map");
        ui.tick_frame(200);
        assert!(ui.map_visible());
        // Shift+Opt still starts a block selection, and puts the map away
        ui.set_button(Button::Opt, true, &mut p);
        ui.set_button(Button::Opt, false, &mut p);
        ui.tick_frame(1000);
        assert!(ui.selection.is_some() && !ui.map_visible());
        ui.set_button(Button::Shift, false, &mut p);

        // Shift+arrow moves and shows the map straight away, until Shift is let go
        ui.set_button(Button::Shift, true, &mut p);
        ui.set_button(Button::Right, true, &mut p);
        assert!(ui.screen == Screen::Chain && ui.map_visible());
        ui.set_button(Button::Shift, false, &mut p);
        assert!(!ui.map_visible());

        // L1 on a gamepad stays out of the way: Select is the map button there
        ui.pad_hints = true;
        ui.set_button(Button::Shift, true, &mut p);
        ui.tick_frame(1000);
        assert!(!ui.map_visible());
        ui.set_button(Button::Shift, false, &mut p);
        ui.set_button(Button::Select, true, &mut p);
        assert!(ui.map_visible());
    }

    #[test]
    fn only_instrument_edits_count_as_previews() {
        use crate::state::UiAction;
        let mut p = create_demo_project(44100);
        let mut ui = UiState { inst_id: 3, ..Default::default() };
        let mut preview = |ui: &mut UiState, btns: &[Button]| {
            let mut last = false;
            for &b in btns {
                let action = ui.set_button(b, true, &mut p);
                assert!(matches!(action, UiAction::Audition { .. }) || b == Button::Edit, "{b:?}");
                last = ui.is_edit_preview(b, &action);
            }
            for &b in btns {
                ui.set_button(b, false, &mut p);
            }
            last
        };
        // Changing a parameter, or a slice's start, but not asking to hear it
        (ui.screen, ui.inst_row) = (Screen::Instrument, 12);
        assert!(preview(&mut ui, &[Button::Edit]));
        assert!(preview(&mut ui, &[Button::Edit, Button::Right]));
        assert!(!preview(&mut ui, &[Button::Alt]));
        (ui.screen, ui.lab.row) = (Screen::Lab, LabRow::Start);
        ui.lab.at = domtracker_core::model::Jump::Slice(4);
        assert!(preview(&mut ui, &[Button::Edit, Button::Up]));
        assert!(!preview(&mut ui, &[Button::Alt]));
        // Entering notes still plays them
        ui.screen = Screen::Phrase;
        assert!(!preview(&mut ui, &[Button::Edit, Button::Right]));
    }

    #[test]
    fn modulators_are_edited_on_their_own_page() {
        use domtracker_core::model::{ModDest, ModKind, Modulator, Project};
        let mut p = create_demo_project(44100);
        let mut ui = UiState { screen: Screen::Instrument, inst_id: 3, inst_row: 19, ..Default::default() };
        let tap = |ui: &mut UiState, p: &mut Project, btns: &[Button]| {
            for &b in btns {
                ui.set_button(b, true, p);
            }
            for &b in btns {
                ui.set_button(b, false, p);
            }
        };
        // Past the last row, and back
        tap(&mut ui, &mut p, &[Button::Down]);
        assert_eq!(ui.inst_page, InstPage::Mod(0));
        tap(&mut ui, &mut p, &[Button::Up]);
        assert_eq!((ui.inst_page, ui.inst_row), (InstPage::Main, 19));
        tap(&mut ui, &mut p, &[Button::Opt, Button::Down]);
        assert_eq!(ui.inst_page, InstPage::Mod(0));

        // Switched on, a modulator does something straight away
        let before = p.instruments[3].clone();
        tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
        let m = p.instruments[3].mods[0];
        assert_eq!((m.kind, m.dest), (ModKind::Envelope, ModDest::Cutoff));
        assert!(m.amount > 0 && m.decay > 0);
        // An untouched rate suits an LFO; one that was set is kept
        tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
        assert!(p.instruments[3].mods[0].rate > 0);
        tap(&mut ui, &mut p, &[Button::Edit, Button::Left]);
        assert_eq!(p.instruments[3].mods[0].rate, 0);

        // Every row changes its own value and nothing on the main page; samplers have no timbre
        for (row, get) in [
            (2, (|m| m.amount as i32) as fn(&Modulator) -> i32),
            (3, |m| m.rate as i32),
            (4, |m| m.decay as i32),
            (5, |m| m.sustain as i32),
            (6, |m| m.release as i32),
        ] {
            ui.inst_page = InstPage::Mod(row);
            let was = get(&p.instruments[3].mods[0]);
            tap(&mut ui, &mut p, &[Button::Edit, Button::Up]);
            assert_eq!(get(&p.instruments[3].mods[0]), was + 16, "row {row}");
        }
        ui.inst_page = InstPage::Mod(1);
        for _ in 0..8 {
            tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
            assert!(!matches!(p.instruments[3].mods[0].dest, ModDest::Timbre | ModDest::Color | ModDest::Fm));
        }
        ui.inst_page = InstPage::Mod(7);
        tap(&mut ui, &mut p, &[Button::Edit, Button::Left]);
        assert_eq!(p.instruments[3].mods[1].kind, ModKind::LfoSquare);
        ui.inst_page = InstPage::Mod(11);
        tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
        assert_eq!(p.instruments[3].mods[1].decay, 0x60, "an LFO has no decay to change");

        // Removing both puts the instrument back as it was
        for row in [0, 7] {
            ui.inst_page = InstPage::Mod(row);
            tap(&mut ui, &mut p, &[Button::Opt, Button::Edit]);
        }
        assert_eq!(p.instruments[3], before);
    }

    #[test]
    fn a_new_sampler_starts_with_an_open_envelope() {
        use domtracker_core::model::{EnvShape, Instrument};
        let open = EnvShape { attack: 0, hold: 0, decay: 0, sustain: 0xFF, release: 0 };
        let mut p = create_demo_project(44100);
        let mut ui = UiState { screen: Screen::Instrument, inst_id: 9, ..Default::default() };
        let mut step = |p: &mut domtracker_core::model::Project, dir: Button| {
            for (b, down) in [(Button::Edit, true), (dir, true), (dir, false), (Button::Edit, false)] {
                ui.set_button(b, down, p);
            }
        };
        // SAMPLER is one step back from NONE
        step(&mut p, Button::Left);
        assert_eq!((p.instruments[9].kind, p.instruments[9].env()), (InstrumentKind::Sampler, open));
        // Other kinds keep their own default
        step(&mut p, Button::Left);
        assert_eq!(p.instruments[9].env(), Instrument::default().env());
        // An envelope someone has set stays as it is
        p.instruments[9].env_release = 0x40;
        let edited = p.instruments[9].env();
        step(&mut p, Button::Right);
        assert_eq!((p.instruments[9].kind, p.instruments[9].env()), (InstrumentKind::Sampler, edited));
    }

    #[test]
    fn rings_has_two_more_rows_than_the_other_synths() {
        use domtracker_core::model::Instrument;
        let mut p = create_demo_project(44100);
        p.instruments[9] = Instrument { kind: InstrumentKind::Rings, shape: 0x2F, ..Default::default() };
        let mut ui = UiState { screen: Screen::Instrument, inst_id: 9, ..Default::default() };
        let before = p.instruments[9].clone();
        for row in 0..=20 {
            assert_eq!((ui.inst_page, ui.inst_row), (InstPage::Main, row));
            if row > 0 {
                tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
            }
            tap(&mut ui, &mut p, &[Button::Down]);
        }
        assert_eq!(ui.inst_page, InstPage::Mod(0));
        let i = &p.instruments[9];
        assert_eq!(i.shape, 0, "two is the last model");
        assert_eq!((i.timbre, i.color, i.damp, i.position), (0x81, 0x81, Instrument::DAMP + 1, Instrument::POSITION + 1));
        assert_eq!((i.transpose, i.env_attack, i.reverb_send), (1, before.env_attack + 1, 1));
        assert_ne!(i.default_table, before.default_table);
    }

    #[test]
    fn harmonic_is_only_for_plaits_models() {
        use domtracker_core::model::Instrument;
        let mut p = create_demo_project(44100);
        p.instruments[9] = Instrument { kind: InstrumentKind::Macrosynth, shape: 0x2F, ..Default::default() };
        let mut ui = UiState { screen: Screen::Instrument, inst_id: 9, inst_row: 4, ..Default::default() };
        // The last Braids model has none
        tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
        assert_eq!(p.instruments[9], Instrument { kind: InstrumentKind::Macrosynth, shape: 0x2F, ..Default::default() });
        // The first from Plaits does
        p.instruments[9].shape = 0x30;
        for row in 4..=19 {
            ui.inst_row = row;
            tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
        }
        let i = &p.instruments[9];
        assert_eq!((i.shape, i.harmonic, i.transpose), (0x30, 0x8B, 1)); // the next patch
        assert_eq!(i.reverb_send, 1);
        assert_ne!(i.default_table, Instrument::default().default_table);
    }

    #[test]
    fn values_that_sound_the_same_are_skipped() {
        use domtracker_dsp::choices::Control;
        use domtracker_core::fx::{FxCmd, FxSlot};
        use domtracker_core::model::Instrument;
        let mut p = create_demo_project(44100);
        let keys = Instrument { kind: InstrumentKind::Macrosynth, shape: 0x31, ..Default::default() };
        p.instruments[9] = keys.clone();
        let patch = |v: u8| mutable_sys::plaits_model(0x31).unwrap().choice(v).unwrap();

        // On INST
        let mut ui = UiState { screen: Screen::Instrument, inst_id: 9, inst_row: 4, ..Default::default() };
        p.instruments[9].harmonic = 0;
        tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
        assert_eq!(patch(p.instruments[9].harmonic), "FENDER 1");

        // In a phrase, by the step's instrument
        let row = &mut p.phrases[0x50].rows[0];
        (row.instrument, row.fx[0]) = (9, FxSlot::new(FxCmd::Hrm, 0));
        let mut ui = UiState { screen: Screen::Phrase, phrase_id: 0x50, phrase_col: 4, ..Default::default() };
        tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
        assert_eq!(patch(p.phrases[0x50].rows[0].fx[0].val), "FENDER 1");
        // SPEECH goes from word to word of the bank that HRM chooses on the same step
        let speech = p.phrases[0x50].rows[0].clone();
        p.instruments[9].shape = 0x36;
        p.phrases[0x50].rows[0].fx = [FxSlot::new(FxCmd::Hrm, 0xB2), FxSlot::new(FxCmd::Clr, 0), FxSlot::EMPTY];
        ui.phrase_col = 6;
        let mut heard = vec![];
        for _ in 0..26 {
            let inst = ui.fx_instrument(&p, 0).unwrap();
            heard.push(crate::shapes::choice_name(&inst, Control::Color, p.phrases[0x50].rows[0].fx[1].val).unwrap());
            tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
        }
        assert_eq!(heard.concat(), "ABCDEFGHIJKLMNOPQRSTUVWXYZ");
        let voice = |v| crate::shapes::choice_name(&p.instruments[9], Control::Harmonic, v).unwrap();
        assert_eq!([0x00, 0x15, 0x2A, 0x40, 0x55, 0x71, 0x72].map(voice),
            ["FORMANT", "FORMANT>SAM", "SAM", "SAM>LPC", "LPC", "LPC", "COLORS"]);
        p.phrases[0x50].rows[0] = speech;
        p.instruments[9].shape = 0x31;
        // There's no shape after the last
        p.phrases[0x50].rows[0].fx[1] = FxSlot::new(FxCmd::Shp, 0x3C);
        ui.phrase_col = 6;
        tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
        assert_eq!(p.phrases[0x50].rows[0].fx[1].val, 0x3C);
        p.phrases[0x50].rows[0].fx[1] = FxSlot::EMPTY;

        // On a block of them
        ui.phrase_col = 4;
        tap(&mut ui, &mut p, &[Button::Shift, Button::Opt]);
        tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
        assert_eq!(patch(p.phrases[0x50].rows[0].fx[0].val), "WINTRHODES");

        // In a table, by what uses it, unless that's different sounds
        p.tables[0x60].rows[0].fx[0] = FxSlot::new(FxCmd::Hrm, 0);
        p.instruments[9].default_table = 0x60;
        let mut ui = UiState { screen: Screen::Table, table_id: 0x60, table_col: 3, ..Default::default() };
        tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
        let val = p.tables[0x60].rows[0].fx[0].val;
        assert_eq!(patch(val), "FENDER 1");
        p.instruments[10] = Instrument { shape: 0x33, default_table: 0x60, ..keys };
        tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
        assert_eq!(p.tables[0x60].rows[0].fx[0].val, val + 1);

        // The same goes for the tuning of an ANALOG oscillator
        let fine = FxSlot::new(FxCmd::Fn2, 0xFF);
        assert_eq!(crate::state::step_fx(fine, None, true, false), 0x80 + 50);
        assert_eq!(crate::state::step_fx(fine, None, false, false), 0x80 + 49);
    }

    #[test]
    fn steps_go_by_the_shape_and_harmonic_that_still_hold() {
        use domtracker_core::fx::{FxCmd, FxSlot};
        use domtracker_core::model::{Instrument, EMPTY_U8, NOTE_OFF};
        let mut p = create_demo_project(44100);
        let base = Instrument { kind: InstrumentKind::Macrosynth, shape: 0x36, harmonic: 0x80, ..Default::default() };
        p.instruments[9] = base.clone();
        let ui = UiState { screen: Screen::Phrase, phrase_id: 0x50, ..Default::default() };
        let rows = &mut p.phrases[0x50].rows;
        (rows[0].note, rows[0].instrument) = (60, 9);
        rows[0].fx[0] = FxSlot::new(FxCmd::Hrm, 0xB2);
        let harmonic = |p: &_, row| ui.fx_instrument(p, row).unwrap().harmonic;
        // Until the next note, which has to start afresh
        for (note, cmd, held) in [
            (EMPTY_U8, FxCmd::None, true),
            (NOTE_OFF, FxCmd::None, true),
            (62, FxCmd::Prt, true),
            (62, FxCmd::None, false),
        ] {
            let row = &mut p.phrases[0x50].rows[2];
            (row.note, row.fx[0]) = (note, FxSlot::new(cmd, 0));
            assert_eq!(harmonic(&p, 3), if held { 0xB2 } else { 0x80 }, "{note} {cmd:?}");
        }

        // A table keeps them too, and two banks of words aren't the same sound
        p.instruments[9].default_table = 0x60;
        p.instruments[10] = Instrument { harmonic: 0xB2, default_table: 0x60, ..base };
        let ui = UiState { screen: Screen::Table, table_id: 0x60, ..Default::default() };
        assert!(ui.fx_instrument(&p, 3).is_none());
        p.tables[0x60].rows[0].fx[0] = FxSlot::new(FxCmd::Hrm, 0xFF);
        assert_eq!(ui.fx_instrument(&p, 3).unwrap().harmonic, 0xFF);
    }

    #[test]
    fn long_names_leave_the_page_strip_alone() {
        use domtracker_core::model::Instrument;
        let ui = UiState { screen: Screen::Instrument, ..Default::default() };
        let t = ui.theme_id.palette();
        for kind in [InstrumentKind::Sampler, InstrumentKind::Analog, InstrumentKind::Chiptune] {
            let title = |name: &str| {
                let mut fb = Framebuffer::new();
                ui.draw_inst_title(&mut fb, &Instrument { kind, name: name.into(), ..Default::default() }, &t);
                fb.pixels
            };
            let room = if kind == InstrumentKind::Chiptune { 15 } else { 9 };
            assert!(title(&"W".repeat(room)) == title(&"W".repeat(40)), "{kind:?}");
            assert!(title(&"W".repeat(room)) != title(&"W".repeat(room - 1)), "{kind:?}");
        }
    }

    #[test]
    fn a_samplers_loop_points_have_a_page_above() {
        let mut p = create_demo_project(44100);
        let frames = p.samples[0].frames() as u32;
        let mut ui = UiState { screen: Screen::Instrument, inst_id: 3, ..Default::default() };
        let mut tap = |ui: &mut UiState, btns: &[Button]| {
            for &b in btns {
                ui.set_button(b, true, &mut p);
            }
            for &b in btns {
                ui.set_button(b, false, &mut p);
            }
            (p.instruments[3].loop_start, p.instruments[3].loop_end)
        };
        // Up past TYPE, and back down; Option moves between pages
        tap(&mut ui, &[Button::Up]);
        assert_eq!(ui.inst_page, InstPage::Loop(2));
        tap(&mut ui, &[Button::Down]);
        assert_eq!((ui.inst_page, ui.inst_row), (InstPage::Main, 0));
        for (dir, page) in [
            (Button::Up, InstPage::Loop(0)),
            (Button::Down, InstPage::Main),
            (Button::Down, InstPage::Mod(0)),
            (Button::Up, InstPage::Main),
            (Button::Up, InstPage::Loop(0)),
        ] {
            tap(&mut ui, &[Button::Opt, dir]);
            assert_eq!(ui.inst_page, page);
        }

        // Digits are chosen without changing instrument, and carry
        tap(&mut ui, &[Button::Down]);
        assert_eq!(ui.loop_digit, 3);
        assert_eq!(tap(&mut ui, &[Button::Edit, Button::Up]), (0x100, 0));
        tap(&mut ui, &[Button::Right]);
        assert_eq!((ui.loop_digit, ui.inst_id), (4, 3));
        assert_eq!(tap(&mut ui, &[Button::Edit, Button::Down]), (0xF0, 0));
        // An untouched end is the sample's, and nothing goes past it or before the start
        tap(&mut ui, &[Button::Down]);
        assert_eq!(tap(&mut ui, &[Button::Edit, Button::Up]), (0xF0, 0));
        assert_eq!(tap(&mut ui, &[Button::Edit, Button::Down]), (0xF0, frames - 16));
        assert_eq!(tap(&mut ui, &[Button::Edit, Button::Up]), (0xF0, 0), "back at the end, it follows it");
        tap(&mut ui, &[Button::Edit, Button::Down]);
        tap(&mut ui, &[Button::Up]);
        ui.loop_digit = 0;
        assert_eq!(tap(&mut ui, &[Button::Edit, Button::Up]), (0xF0, frames - 16));
        assert_eq!(tap(&mut ui, &[Button::Edit, Button::Down]), (0xF0, frames - 16));
        // Clearing puts each back
        assert_eq!(tap(&mut ui, &[Button::Opt, Button::Edit]), (0, frames - 16));
        tap(&mut ui, &[Button::Down]);
        assert_eq!(tap(&mut ui, &[Button::Opt, Button::Edit]), (0, 0));

        // Only samplers have the page
        tap(&mut ui, &[Button::Up]);
        tap(&mut ui, &[Button::Up]);
        tap(&mut ui, &[Button::Left]);
        assert_eq!(ui.inst_id, 2);
        tap(&mut ui, &[Button::Opt, Button::Down]);
        assert_eq!(ui.inst_page, InstPage::Mod(0));
        // Without a sample there is nothing to set
        p.instruments[3].sample_slot = None;
        (ui.inst_id, ui.inst_page) = (3, InstPage::Loop(1));
        ui.set_button(Button::Edit, true, &mut p);
        ui.set_button(Button::Up, true, &mut p);
        assert!(!p.instruments[3].has_loop_points());
    }

    #[test]
    fn an_analog_instruments_oscillators_have_a_page_above() {
        use domtracker_core::model::{Instrument, Osc, OscWave};
        let mut p = create_demo_project(44100);
        p.instruments[5].kind = InstrumentKind::Analog;
        let mut ui = UiState { screen: Screen::Instrument, inst_id: 5, ..Default::default() };
        let mut tap = |ui: &mut UiState, btns: &[Button]| {
            for &b in btns {
                ui.set_button(b, true, &mut p);
            }
            for &b in btns {
                ui.set_button(b, false, &mut p);
            }
            p.instruments[5].clone()
        };
        // Up past TYPE, and back down
        tap(&mut ui, &[Button::Up]);
        assert_eq!(ui.inst_page, InstPage::Osc(13));
        tap(&mut ui, &[Button::Down]);
        assert_eq!((ui.inst_page, ui.inst_row), (InstPage::Main, 0));
        // Edit on OSCS opens it too; Option moves between pages
        tap(&mut ui, &[Button::Down]);
        tap(&mut ui, &[Button::Edit]);
        assert_eq!(ui.inst_page, InstPage::Osc(0));
        for (dir, page) in [
            (Button::Down, InstPage::Main),
            (Button::Down, InstPage::Mod(0)),
            (Button::Up, InstPage::Main),
            (Button::Up, InstPage::Osc(0)),
        ] {
            tap(&mut ui, &[Button::Opt, dir]);
            assert_eq!(ui.inst_page, page);
        }

        let was = Osc::DEFAULT;
        assert_eq!(tap(&mut ui, &[Button::Edit, Button::Right]).oscs[0].wave, OscWave::Pulse);
        ui.inst_page = InstPage::Osc(5);
        assert_eq!(tap(&mut ui, &[Button::Edit, Button::Up]).oscs[1].level, was[1].level + 16);
        ui.inst_page = InstPage::Osc(10);
        assert_eq!(tap(&mut ui, &[Button::Edit, Button::Down]).oscs[2].tune, -12);
        assert_eq!(tap(&mut ui, &[Button::Opt, Button::Edit]).oscs[2].tune, 0);
        ui.inst_page = InstPage::Osc(11);
        for _ in 0..80 {
            tap(&mut ui, &[Button::Edit, Button::Right]);
        }
        assert_eq!(tap(&mut ui, &[]).oscs[2].fine, Osc::MAX_FINE);

        // FM is below the oscillators and leaves them alone
        for (row, fm) in [(12, [16, 0]), (13, [16, 16])] {
            ui.inst_page = InstPage::Osc(row);
            let oscs = tap(&mut ui, &[]).oscs;
            assert_eq!(tap(&mut ui, &[Button::Edit, Button::Up]).oscs, oscs);
            assert_eq!(tap(&mut ui, &[]).fm, fm);
        }
        tap(&mut ui, &[Button::Opt, Button::Edit]);
        assert_eq!(tap(&mut ui, &[]).fm, [16, 0]);

        // Other kinds don't have the page, even arriving from one that does
        ui.inst_id = 4;
        assert_eq!(ui.page(&Instrument::default()), InstPage::Main);
        tap(&mut ui, &[Button::Down]);
        assert_eq!(ui.inst_page, InstPage::Main);
    }
}
