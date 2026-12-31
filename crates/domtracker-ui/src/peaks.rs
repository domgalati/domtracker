//! How loud each part of a sample is, worked out once so a waveform of any length is exact and
//! cheap to draw.

use std::sync::Arc;

use domtracker_core::model::{Instrument, SampleBuffer, SliceShape};

/// Each level holds the peak of every 64 values of the one below.
const STEP: usize = 64;

pub struct Peaks {
    data: Arc<Vec<f32>>,
    levels: Vec<Vec<f32>>,
}

impl Peaks {
    fn new(data: Arc<Vec<f32>>) -> Self {
        let peak = |values: &[f32]| values.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        let mut levels: Vec<Vec<f32>> = vec![data.chunks(STEP * 2).map(peak).collect()];
        while levels[levels.len() - 1].len() > STEP {
            levels.push(levels[levels.len() - 1].chunks(STEP).map(peak).collect());
        }
        Self { data, levels }
    }

    /// The peaks of `sample`, kept in `cache` until another one is asked for.
    pub fn of<'a>(cache: &'a mut Option<Self>, sample: &SampleBuffer) -> &'a Self {
        if !cache.as_ref().is_some_and(|p| Arc::ptr_eq(&p.data, &sample.data)) {
            *cache = None;
        }
        cache.get_or_insert_with(|| Self::new(sample.data.clone()))
    }

    pub fn frames(&self) -> usize {
        self.data.len() / 2
    }

    /// The loudest either side gets from frame `a` up to `b`.
    pub fn range(&self, mut a: usize, mut b: usize) -> f32 {
        b = b.min(self.frames());
        let mut peak = 0.0f32;
        for level in 0..=self.levels.len() {
            let at = |i: usize| match level {
                0 => self.data[i * 2].abs().max(self.data[i * 2 + 1].abs()),
                _ => self.levels[level - 1][i],
            };
            let last = level == self.levels.len();
            while a < b && (last || !a.is_multiple_of(STEP)) {
                peak = peak.max(at(a));
                a += 1;
            }
            while a < b && !b.is_multiple_of(STEP) {
                b -= 1;
                peak = peak.max(at(b));
            }
            if a >= b {
                break;
            }
            (a, b) = (a / STEP, b / STEP);
        }
        peak
    }
}

/// A sample as its slices play it: reversed, louder or faded.
pub struct Heard<'a> {
    pub peaks: &'a Peaks,
    shaped: Vec<(usize, usize, SliceShape)>,
}

impl<'a> Heard<'a> {
    pub fn new(peaks: &'a Peaks, inst: &Instrument) -> Self {
        let frames = peaks.frames();
        let shaped = (0..inst.slices.min(inst.slice_shapes.len() as u8))
            .map(|i| (i, inst.slice_shape(i)))
            .filter(|(_, shape)| *shape != SliceShape::default())
            .filter_map(|(i, shape)| {
                Some((inst.slice_frame(i, frames)? as usize, inst.slice_end(i, frames)? as usize, shape))
            })
            .collect();
        Self { peaks, shaped }
    }

    pub fn range(&self, mut a: usize, b: usize) -> f32 {
        let mut peak = 0.0f32;
        for &(start, end, shape) in &self.shaped {
            if end <= a || start >= b || end <= start {
                continue;
            }
            if start > a {
                peak = peak.max(self.peaks.range(a, start));
            }
            let (from, to) = (a.max(start), b.min(end));
            let raw = if shape.reverse {
                self.peaks.range(start + end - to, start + end - from)
            } else {
                self.peaks.range(from, to)
            };
            let gain = |f: usize| shape.gain_at((f - start) as f32 / (end - start) as f32);
            peak = peak.max(raw * gain(from).max(gain(to)));
            a = to;
        }
        if a < b { peak.max(self.peaks.range(a, b)) } else { peak }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peaks_match_looking_at_every_frame() {
        for frames in [1, 63, 64, 65, 5000, 300_001] {
            let mono: Vec<f32> = (0..frames).map(|i| ((i * 7919 % 10_007) as f32 / 10_007.0) - 0.4).collect();
            let sample = SampleBuffer::from_mono("X", 44100, &mono);
            let mut cache = None;
            let peaks = Peaks::of(&mut cache, &sample);
            for (a, b) in [(0, frames), (0, 1), (frames / 3, frames / 2 + 1), (frames - 1, frames), (frames / 7, frames)] {
                let want = mono[a..b].iter().fold(0.0f32, |m, x| m.max(x.abs()));
                assert_eq!(peaks.range(a, b), want, "{a}..{b} of {frames}");
            }
        }
    }

    #[test]
    fn a_waveform_shows_what_its_slices_do() {
        // Only the first frame of each half is loud
        let mut mono = vec![0.0; 2000];
        (mono[0], mono[1000]) = (0.5, 0.5);
        let sample = SampleBuffer::from_mono("X", 44100, &mono);
        let mut inst = Instrument::default();
        inst.set_equal_slices(2);
        inst.set_slice_shape(1, SliceShape { reverse: true, volume: 0x40, ..Default::default() });
        let mut cache = None;
        let heard = Heard::new(Peaks::of(&mut cache, &sample), &inst);
        assert_eq!((heard.range(0, 10), heard.range(1000, 1999), heard.range(1999, 2000)), (0.5, 0.0, 0.25));
        assert_eq!(heard.range(0, 2000), 0.5);
    }
}
