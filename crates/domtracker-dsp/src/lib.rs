pub mod components;
pub mod engine;
pub mod fx_bus;
pub mod voice;
pub mod wavsynth;

#[cfg(test)]
mod tests {
    use domtracker_core::io::create_demo_project;

    use crate::engine::AudioEngine;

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
        // Isolate track 3 (beat-synced breakbeat)
        project.mixer.track_solo[3] = true;

        let mut engine_slow = AudioEngine::new(44100);
        project.bpm = 90.0;
        engine_slow.start_song(&project, 0);
        let mut slow_buf = vec![0.0f32; 44100 * 2]; // 1s
        engine_slow.render(&project, &mut slow_buf);

        let mut engine_fast = AudioEngine::new(44100);
        project.bpm = 170.0;
        engine_fast.start_song(&project, 0);
        let mut fast_buf = vec![0.0f32; 44100 * 2]; // 1s
        engine_fast.render(&project, &mut fast_buf);

        // Both must be non-silent and have distinct waveforms due to beat-sync repitch!
        let diff: f32 = slow_buf
            .iter()
            .zip(fast_buf.iter())
            .map(|(a, b)| (a - b).abs())
            .sum();
        assert!(diff > 100.0, "BPM change did not repitch beat-synced breakbeat!");
    }
}
