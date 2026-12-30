//! What a module file holds, whichever format it came from.

#[derive(Debug, Clone, PartialEq)]
pub struct Module {
    pub title: String,
    pub channels: usize,
    /// Patterns in the order they play, before any jumps. Each one is in `patterns`.
    pub orders: Vec<usize>,
    pub patterns: Vec<Pattern>,
    /// Cells number these from 1.
    pub samples: Vec<Sample>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    /// Row by row, with a cell for each channel.
    cells: Vec<Cell>,
    channels: usize,
}

impl Pattern {
    /// `channels` is at least 1, and `cells` holds whole rows.
    pub fn new(cells: Vec<Cell>, channels: usize) -> Self {
        debug_assert!(channels > 0 && cells.len().is_multiple_of(channels));
        Self { cells, channels }
    }

    pub fn rows(&self) -> impl ExactSizeIterator<Item = &[Cell]> {
        self.cells.chunks_exact(self.channels)
    }

    pub fn len(&self) -> usize {
        self.cells.len() / self.channels
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    pub fn row(&self, row: usize) -> &[Cell] {
        &self.cells[row * self.channels..][..self.channels]
    }
}

/// One channel's part of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cell {
    /// Amiga period, 0 for no note. 428 plays a sample at its own pitch; lower is higher.
    pub period: u16,
    /// Sample number from 1, or 0 for none.
    pub sample: u8,
    /// Effect number and its two digits. Effect 0 with a value of 0 is none.
    pub effect: u8,
    pub param: u8,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sample {
    pub name: String,
    /// Mono, from -1 to 1. Empty if the slot is unused.
    pub data: Vec<f32>,
    /// Eighths of a semitone, -8 to 7.
    pub finetune: i8,
    /// 0 to 64.
    pub volume: u8,
    /// First frame of the loop and the frame after its last, always inside `data`.
    pub looped: Option<(usize, usize)>,
}
