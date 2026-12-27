pub mod framebuffer;
pub mod state;

#[cfg(test)]
mod tests {
    use domtracker_core::io::create_demo_project;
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

        // Hold Shift, step Right: Song -> Chain -> Phrase -> Instrument -> Table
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

        // Ensure framebuffer was actively painted (not all black)
        let non_black = fb.pixels.chunks_exact(4).filter(|p| p[0] > 20 || p[1] > 20 || p[2] > 20).count();
        assert!(non_black > 500, "framebuffer looks blank: {non_black}");
    }
}
