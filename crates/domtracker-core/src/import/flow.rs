//! Follows a module's jumps, breaks and loops to find the rows it really plays, and how long each
//! one lasts.

use std::collections::HashSet;

use super::module::Module;
use crate::model::{CHAIN_STEPS, PHRASE_STEPS, SONG_ROWS};

/// Speed and tempo until a song sets its own.
const SPEED: u8 = 6;
const TEMPO: u8 = 125;

/// One more row than any song can hold, so a longer one is sure to be refused.
const MAX_ROWS: usize = SONG_ROWS * CHAIN_STEPS * PHRASE_STEPS + 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayedRow {
    pub pattern: usize,
    pub row: usize,
    /// The first row heard of a place in the order.
    pub starts: bool,
    pub ticks: u8,
    pub tempo: u8,
}

pub struct Flow {
    pub rows: Vec<PlayedRow>,
    /// Places in the order that playing from the start never reaches.
    pub unreached: usize,
}

/// The rows from the start of the song until it begins to repeat.
pub fn follow(module: &Module) -> Flow {
    let mut rows = Vec::new();
    let (mut order, mut row, mut starts) = (0, 0, true);
    let (mut speed, mut tempo) = (SPEED, TEMPO);
    // Each channel has its own pattern loop: where it goes back to, and how many times are left
    let mut loops = vec![(0usize, 0u8); module.channels];
    let mut seen = HashSet::new();
    let mut reached = vec![false; module.orders.len()];
    while rows.len() < MAX_ROWS {
        // Back at a row with the same loops still running, everything after it would repeat
        let running: Vec<_> = loops.iter().map(|l| if l.1 > 0 { *l } else { (0, 0) }).collect();
        if !seen.insert((order, row, running)) {
            break;
        }
        reached[order] = true;
        let pattern = module.orders[order];
        let (mut jump, mut break_to, mut back_to, mut repeats) = (None, None, None, 0);
        for (cell, (from, left)) in module.patterns[pattern].row(row).iter().zip(&mut loops) {
            let (hi, lo) = (cell.param >> 4, cell.param & 0x0F);
            match (cell.effect, hi) {
                (0xB, _) => jump = Some(cell.param as usize),
                (0xD, _) => break_to = Some(hi as usize * 10 + lo as usize),
                (0xE, 0x6) if lo == 0 => *from = row,
                (0xE, 0x6) => {
                    *left = if *left == 0 { lo } else { *left - 1 };
                    if *left > 0 {
                        back_to = Some(*from);
                    }
                }
                (0xE, 0xE) => repeats = lo,
                (0xF, _) if cell.param >= 0x20 => tempo = cell.param,
                (0xF, _) if cell.param > 0 => speed = cell.param,
                _ => {}
            }
        }
        let ticks = (speed as u16 * (1 + repeats as u16)).min(255) as u8;
        rows.push(PlayedRow { pattern, row, starts, ticks, tempo });

        starts = false;
        if jump.is_some() || break_to.is_some() {
            order = jump.unwrap_or(order + 1);
            row = break_to.unwrap_or(0);
            starts = true;
        } else {
            row = back_to.unwrap_or(row + 1);
        }
        if row >= module.patterns[pattern].len() {
            row = 0;
            if !starts {
                order += 1;
                starts = true;
            }
        }
        if order >= module.orders.len() {
            order = 0;
        }
        row = row.min(module.patterns[module.orders[order]].len() - 1);
    }
    Flow { rows, unreached: reached.iter().filter(|r| !**r).count() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::module::{Cell, Pattern};

    /// A module of blank two-channel patterns with some effects: pattern, row, channel, effect, value.
    fn module(orders: &[usize], effects: &[(usize, usize, usize, u8, u8)]) -> Module {
        let patterns = 1 + orders.iter().max().unwrap();
        let mut cells = vec![vec![Cell::default(); 128]; patterns];
        for &(p, row, ch, effect, param) in effects {
            cells[p][row * 2 + ch] = Cell { effect, param, ..Default::default() };
        }
        Module {
            title: String::new(),
            channels: 2,
            orders: orders.to_vec(),
            patterns: cells.into_iter().map(|c| Pattern::new(c, 2)).collect(),
            samples: Vec::new(),
        }
    }

    /// Runs of rows as (pattern, first row, how many).
    fn runs(m: &Module) -> Vec<(usize, usize, usize)> {
        let mut out: Vec<(usize, usize, usize)> = Vec::new();
        for r in follow(m).rows {
            match out.last_mut() {
                Some((p, from, n)) if !r.starts && *p == r.pattern && *from + *n == r.row => *n += 1,
                _ => out.push((r.pattern, r.row, 1)),
            }
        }
        out
    }

    #[test]
    fn plain_songs_play_their_order_once() {
        let f = follow(&module(&[1, 0, 1], &[]));
        assert_eq!((f.rows.len(), f.unreached), (192, 0));
        assert!(f.rows.iter().all(|r| (r.ticks, r.tempo) == (6, 125)));
        assert_eq!(runs(&module(&[1, 0, 1], &[])), [(1, 0, 64), (0, 0, 64), (1, 0, 64)]);
    }

    #[test]
    fn breaks_and_jumps_are_followed_until_the_song_repeats() {
        // A break's row is in decimal, and it can come with a jump
        assert_eq!(runs(&module(&[0, 1], &[(0, 3, 0, 0xD, 0x32)])), [(0, 0, 4), (1, 32, 32)]);
        let m = module(&[0, 1, 2], &[(0, 9, 0, 0xB, 2), (0, 9, 1, 0xD, 0x10), (2, 20, 0, 0xB, 2)]);
        assert_eq!(runs(&m), [(0, 0, 10), (2, 10, 11), (2, 0, 10)]);
        assert_eq!(follow(&m).unreached, 1);
        // Past the end, or to a row that isn't there
        assert_eq!(runs(&module(&[0, 1], &[(1, 0, 0, 0xB, 99)])), [(0, 0, 64), (1, 0, 1)]);
        assert_eq!(runs(&module(&[0, 1], &[(0, 0, 0, 0xD, 0x99)])), [(0, 0, 1), (1, 0, 64)]);
    }

    #[test]
    fn pattern_loops_repeat_and_then_carry_on() {
        let m = module(&[0], &[(0, 4, 0, 0xE, 0x60), (0, 7, 0, 0xE, 0x62)]);
        assert_eq!(runs(&m), [(0, 0, 8), (0, 4, 4), (0, 4, 60)]);
        assert_eq!(follow(&m).rows.iter().filter(|r| r.starts).count(), 1);
        // Each channel counts its own, and one loop can hold another
        let m = module(
            &[0],
            &[(0, 0, 0, 0xE, 0x60), (0, 1, 1, 0xE, 0x60), (0, 2, 1, 0xE, 0x61), (0, 3, 0, 0xE, 0x61)],
        );
        let rows: Vec<usize> = follow(&m).rows.iter().map(|r| r.row).take(13).collect();
        assert_eq!(rows, [0, 1, 2, 1, 2, 3, 0, 1, 2, 1, 2, 3, 4]);
    }

    #[test]
    fn speed_and_tempo_change_from_their_own_row() {
        let m = module(&[0], &[(0, 2, 0, 0xF, 3), (0, 4, 1, 0xF, 0x90), (0, 5, 0, 0xE, 0xE2), (0, 7, 0, 0xF, 0)]);
        let got: Vec<_> = follow(&m).rows.iter().take(8).map(|r| (r.ticks, r.tempo)).collect();
        assert_eq!(got, [(6, 125), (6, 125), (3, 125), (3, 125), (3, 144), (9, 144), (3, 144), (3, 144)]);
    }

    #[test]
    fn endless_unrolling_is_cut_off() {
        // Nested loops on many rows play far more than any song can hold
        let effects: Vec<_> = (0..64).map(|r| (0, r, r % 2, 0xE, 0x6F)).collect();
        assert!(follow(&module(&[0; 128], &effects)).rows.len() <= MAX_ROWS);
    }
}
