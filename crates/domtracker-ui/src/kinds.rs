//! The instrument picker: hold Edit on TYPE to read about each kind and choose one.

use domtracker_core::model::{InstrumentKind, Project};

use crate::framebuffer::{Framebuffer, Theme, FB_W};
use crate::state::{Button, InstPage, Screen, UiAction, UiState};

/// A short label for the list, then what it is, in up to eight lines.
/// The panel fits 13 letters, then lines of 22.
fn describe(kind: InstrumentKind) -> (&'static str, &'static str) {
    match kind {
        InstrumentKind::None => ("EMPTY", "EMPTY SLOT. MAKES NO\nSOUND."),
        InstrumentKind::Macrosynth => (
            "BRAIDS+PLAITS",
            "61 MODELS FROM MUTABLE\nINSTRUMENTS BRAIDS AND\nPLAITS.\n\nANALOG WAVES, CHORDS,\nFM, SPEECH, BELLS,\nPLUCKS, STRINGS, DRUMS\nAND NOISE.",
        ),
        InstrumentKind::Rings => (
            "RESONATOR",
            "A RESONATOR, STRUCK OR\nPLUCKED BY EACH NOTE.\nFROM MUTABLE\nINSTRUMENTS RINGS.\n\nMODELS: MODAL, STRING,\nSYMPATHETIC STRINGS.",
        ),
        InstrumentKind::Analog => (
            "3 OSC + SUB",
            "THREE OSCILLATORS WITH\nTHEIR OWN WAVE, LEVEL\nAND TUNING, PLUS A\nSQUARE SUB.\n\nFM FROM 3 TO 2, AND\nFROM 2 TO 1.",
        ),
        InstrumentKind::Chiptune => (
            "NES, GAME BOY",
            "THE SOUND CHANNELS OF\nTHE GAME BOY AND NES:\nPULSE, WAVE, TRIANGLE,\nNOISE AND DPCM, PLUS\nTHE VRC6 SAW.",
        ),
        InstrumentKind::Sampler => (
            "WAV FILES",
            "PLAYS WAV FILES, WITH\nSLICES, LOOP POINTS,\nREVERSE, AND BEAT SYNC\nTO THE SONG'S TEMPO.",
        ),
    }
}

impl UiState {
    pub(crate) fn on_type_row(&self, project: &Project) -> bool {
        self.screen == Screen::Instrument
            && self.inst_row == 0
            && self.page(&project.instruments[self.inst_id as usize]) == InstPage::Main
    }

    /// Nothing changes, or sounds, until Edit is let go. Opt closes it without a change.
    pub(crate) fn kind_picker_press(&mut self, from: InstrumentKind, btn: Button) -> UiAction {
        match btn {
            Button::Up | Button::Left => self.kind_picker = Some(from.step(-1)),
            Button::Down | Button::Right => self.kind_picker = Some(from.step(1)),
            Button::Opt => self.kind_picker = None,
            Button::Play => return UiAction::TogglePlaySong { start_row: self.song_row },
            _ => {}
        }
        UiAction::None
    }

    pub(crate) fn commit_kind_picker(&mut self, project: &mut Project) {
        let Some(kind) = self.kind_picker.take() else { return };
        let inst = &mut project.instruments[self.inst_id as usize];
        if inst.kind == kind {
            return;
        }
        inst.set_kind(kind);
        if kind == InstrumentKind::Sampler && inst.sample_slot.is_none() && inst.sample_path.is_none() && !project.samples.is_empty() {
            inst.sample_slot = Some(0);
            inst.sample_name = project.samples[0].name.clone();
            // Without its file the sample would be lost when the song is saved
            let path = project.instruments.iter().filter(|i| i.sample_slot == Some(0)).find_map(|i| i.sample_path.clone());
            project.instruments[self.inst_id as usize].sample_path = path;
        }
        self.set_status(format!("TYPE {}", kind.name()));
    }

    pub(crate) fn render_kind_picker(&self, fb: &mut Framebuffer, project: &Project, t: &Theme) {
        const X: usize = 168;
        const W: usize = 150;
        let Some(selected) = self.kind_picker else { return };
        let now = project.instruments[self.inst_id as usize].kind;
        // From the end of the bars, so no half-covered headings are left beside the panel
        fb.fill_rect(153, 21, FB_W - 153, 206, t.bg);
        fb.fill_rect(X, 24, W, 200, t.panel);
        fb.draw_rect_outline(X, 24, W, 200, t.accent);
        let title = "INSTRUMENT TYPE";
        fb.draw_str_px(X + W / 2 - title.len() * 3, 30, title, t.accent, None);

        for (i, kind) in InstrumentKind::ALL.into_iter().enumerate() {
            let y = 45 + i * 10;
            let (name_col, gist_col) = if kind == selected {
                fb.fill_rect(X + 3, y - 1, W - 6, 9, t.accent);
                (t.on_accent, t.on_accent)
            } else if kind == now {
                (t.green, t.green)
            } else {
                (t.cyan, t.fg)
            };
            fb.draw_str_px(X + 8, y, kind.name(), name_col, None);
            fb.draw_str_px(X + 65, y, describe(kind).0, gist_col, None);
        }

        fb.fill_rect(X + 8, 121, W - 16, 1, t.border);
        for (i, line) in describe(selected).1.lines().enumerate() {
            fb.draw_str_px(X + 8, 129 + i * 11, line, t.fg, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptions_fit_the_panel() {
        for kind in InstrumentKind::ALL {
            let (gist, about) = describe(kind);
            assert!(gist.len() <= 13, "{kind:?}");
            assert!(about.lines().count() <= 8, "{kind:?}");
            for line in about.lines() {
                assert!(line.len() <= 22, "{line}");
            }
        }
    }

    #[test]
    fn holding_edit_on_type_picks_a_kind_without_a_sound() {
        let mut p = domtracker_core::io::create_demo_project(44100);
        let was = p.instruments[0].kind;
        let mut ui = UiState { screen: Screen::Instrument, ..Default::default() };
        let press = |ui: &mut UiState, p: &mut Project, b, down| {
            assert!(!matches!(ui.set_button(b, down, p), UiAction::Audition { .. }), "{b:?} made a sound");
        };
        // Browsing changes nothing, and Opt leaves it that way, even with Edit still held
        press(&mut ui, &mut p, Button::Edit, true);
        assert_eq!(ui.kind_picker, Some(was));
        press(&mut ui, &mut p, Button::Down, true);
        assert_eq!((ui.kind_picker, p.instruments[0].kind), (Some(was.step(1)), was));
        for b in [Button::Opt, Button::Right] {
            press(&mut ui, &mut p, b, true);
            press(&mut ui, &mut p, b, false);
        }
        press(&mut ui, &mut p, Button::Edit, false);
        assert_eq!((ui.kind_picker, p.instruments[0].kind), (None, was));

        // Letting go chooses it, as one undo however far it went
        press(&mut ui, &mut p, Button::Edit, true);
        for _ in 0..3 {
            press(&mut ui, &mut p, Button::Down, true);
            press(&mut ui, &mut p, Button::Down, false);
        }
        press(&mut ui, &mut p, Button::Edit, false);
        assert_eq!(p.instruments[0].kind, was.step(3));
        for b in [Button::Alt, Button::Edit] {
            ui.set_button(b, true, &mut p);
        }
        assert_eq!(p.instruments[0].kind, was, "undone");
    }

    #[test]
    fn a_new_sampler_borrows_the_first_sample_and_its_file() {
        let mut p = domtracker_core::io::create_demo_project(44100);
        p.instruments[3].sample_path = Some("a.wav".into());
        let mut ui = UiState { screen: Screen::Instrument, inst_id: 9, ..Default::default() };
        ui.kind_picker = Some(InstrumentKind::Sampler);
        ui.commit_kind_picker(&mut p);
        assert_eq!((p.instruments[9].sample_slot, p.instruments[9].sample_path.as_deref()), (Some(0), Some("a.wav")));
    }
}
