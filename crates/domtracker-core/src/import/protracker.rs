//! Reads ProTracker `.mod` files and the many variants with 31 samples and more channels.
//!
//! The files are big-endian: a title, 31 sample headers, the pattern order, a four-letter tag that
//! gives the number of channels, then the patterns and the sample data. Older files with 15 samples
//! have no tag to know them by, so they aren't read.

use super::module::{Cell, Module, Pattern, Sample};
use super::ImportError;

const TITLE_LEN: usize = 20;
const SAMPLES: usize = 31;
const SAMPLE_HEADER: usize = 30;
const ORDER_COUNT: usize = TITLE_LEN + SAMPLES * SAMPLE_HEADER;
const ORDERS: usize = ORDER_COUNT + 2;
const MAX_ORDERS: usize = 128;
const TAG: usize = ORDERS + MAX_ORDERS;
const HEADER: usize = TAG + 4;
const ROWS: usize = 64;
const CELL: usize = 4;
const MAX_CHANNELS: usize = 32;

/// The number of channels a tag stands for.
fn channels(tag: &[u8]) -> Option<usize> {
    let digit = |b: u8| (b as char).to_digit(10).map(|d| d as usize);
    let n = match tag {
        b"M.K." | b"M!K!" | b"M&K!" | b"N.T." | b"NSMS" | b"FLT4" => 4,
        b"FLT8" | b"CD81" | b"OKTA" | b"OCTA" => 8,
        [n, b'C', b'H', b'N'] | [b'T', b'D', b'Z', n] => digit(*n)?,
        [a, b, b'C', b'H' | b'N'] => digit(*a)? * 10 + digit(*b)?,
        _ => return None,
    };
    (1..=MAX_CHANNELS).contains(&n).then_some(n)
}

/// Names are padded with zeros, and some hold other bytes that can't be shown.
fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let show = |&b: &u8| if (b' '..=b'~').contains(&b) { b as char } else { ' ' };
    bytes[..end].iter().map(show).collect::<String>().trim().to_string()
}

fn cell(b: &[u8]) -> Cell {
    let sample = (b[0] & 0xF0) | (b[2] >> 4);
    Cell {
        period: u16::from_be_bytes([b[0] & 0x0F, b[1]]),
        sample: if sample as usize <= SAMPLES { sample } else { 0 },
        effect: b[2] & 0x0F,
        param: b[3],
    }
}

/// A loop inside a sample of `len` bytes, from a header's start and length.
fn sample_loop(start: usize, loop_len: usize, len: usize) -> Option<(usize, usize)> {
    // A length of one word means no loop
    if loop_len <= 2 {
        return None;
    }
    // Some old trackers gave the start in bytes, not words
    let start = if start + loop_len > len && start / 2 + loop_len <= len { start / 2 } else { start };
    let end = (start + loop_len).min(len);
    (start + 2 <= end).then_some((start, end))
}

pub fn read(bytes: &[u8]) -> Result<Module, ImportError> {
    let tag = bytes.get(TAG..HEADER).ok_or(ImportError::NotAModule)?;
    let channels = channels(tag).ok_or(ImportError::NotAModule)?;
    // Startrekker keeps 8 channels as pairs of 4-channel patterns, and orders by the first of each
    let paired = tag == b"FLT8";

    let count = bytes[ORDER_COUNT] as usize;
    if !(1..=MAX_ORDERS).contains(&count) {
        return Err(ImportError::Damaged("BAD SONG LENGTH"));
    }
    let listed: Vec<usize> =
        bytes[ORDERS..TAG].iter().map(|&o| if paired { o as usize / 2 } else { o as usize }).collect();

    let word = |at: usize| u16::from_be_bytes([bytes[at], bytes[at + 1]]) as usize * 2;
    let headers = (0..SAMPLES).map(|i| TITLE_LEN + i * SAMPLE_HEADER);
    let sample_bytes: usize = headers.clone().map(|h| word(h + 22)).sum();

    // Patterns are counted from the whole list, even past the end of the song. A few files have junk
    // there instead, which shows when only the played ones account for the file's size
    let pattern_size = ROWS * channels * CELL;
    let highest = |orders: &[usize]| orders.iter().max().map_or(0, |m| m + 1);
    let size = |patterns: usize| HEADER + patterns * pattern_size + sample_bytes;
    let (all, played) = (highest(&listed), highest(&listed[..count]));
    let stored = if size(played) == bytes.len() { played } else { all };
    if size(stored) > bytes.len() {
        return Err(ImportError::CutShort);
    }

    // Everything from here on is known to be inside the file
    let (patterns, mut data) = bytes[HEADER..].split_at(stored * pattern_size);
    let patterns = patterns
        .chunks_exact(pattern_size)
        .map(|p| {
            let cells = if paired {
                let (left, right) = p.split_at(pattern_size / 2);
                let half = channels / 2 * CELL;
                left.chunks_exact(half)
                    .zip(right.chunks_exact(half))
                    .flat_map(|(l, r)| l.chunks_exact(CELL).chain(r.chunks_exact(CELL)))
                    .map(cell)
                    .collect()
            } else {
                p.chunks_exact(CELL).map(cell).collect()
            };
            Pattern::new(cells, channels)
        })
        .collect();

    let samples = headers
        .map(|h| {
            let raw;
            (raw, data) = data.split_at(word(h + 22));
            // Unused slots often claim a word or so
            let raw = if raw.len() <= 2 { &[] } else { raw };
            Sample {
                name: text(&bytes[h..h + 22]),
                data: raw.iter().map(|&b| b as i8 as f32 / 128.0).collect(),
                finetune: ((bytes[h + 24] << 4) as i8) >> 4,
                volume: bytes[h + 25].min(64),
                looped: sample_loop(word(h + 26), word(h + 28), raw.len()),
            }
        })
        .collect();

    Ok(Module {
        title: text(&bytes[..TITLE_LEN]),
        channels,
        orders: listed[..count].to_vec(),
        patterns,
        samples,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file with 3 patterns and 2 samples. Every cell differs, so any mix-up shows.
    fn file(tag: &[u8; 4], channels: usize) -> Vec<u8> {
        let mut f = vec![0u8; HEADER];
        f[..9].copy_from_slice(b"TEST SONG");
        let mut header = |i: usize, name: &[u8], rest: [u8; 8]| {
            let h = TITLE_LEN + i * SAMPLE_HEADER;
            f[h..h + name.len()].copy_from_slice(name);
            f[h + 22..h + 30].copy_from_slice(&rest);
        };
        // Words: length, then finetune and volume, then loop start and length
        header(0, b"kick\x01!", [0, 8, 0x0F, 64, 0, 0, 0, 1]);
        header(4, b"pad", [0, 16, 0x07, 99, 0, 4, 0, 8]);
        f[ORDER_COUNT] = 4;
        f[ORDERS..ORDERS + 4].copy_from_slice(&[2, 0, 1, 2]);
        f[TAG..HEADER].copy_from_slice(tag);
        for i in 0..3 * ROWS * channels {
            f.extend([(i >> 8) as u8 & 0x0F, i as u8, 0x5C, i as u8]);
        }
        f.extend((0..48).map(|i| (i * 5) as u8));
        f
    }

    #[test]
    fn a_small_mod_is_read_correctly() {
        let m = read(&file(b"M.K.", 4)).unwrap();
        assert_eq!((m.title.as_str(), m.channels), ("TEST SONG", 4));
        assert_eq!((m.orders, m.patterns.len(), m.samples.len()), (vec![2, 0, 1, 2], 3, 31));
        assert_eq!(m.patterns[1].rows().len(), 64);
        let row = m.patterns[1].rows().nth(2).unwrap();
        // Pattern 1, row 2, channel 3
        let i = 256 + 2 * 4 + 3;
        assert_eq!(row[3], Cell { period: i, sample: 5, effect: 0xC, param: i as u8 });

        let (kick, pad) = (&m.samples[0], &m.samples[4]);
        assert_eq!((kick.name.as_str(), kick.finetune, kick.volume), ("kick !", -1, 64));
        assert_eq!((kick.data.len(), kick.looped), (16, None));
        assert_eq!((pad.name.as_str(), pad.finetune, pad.volume), ("pad", 7, 64));
        assert_eq!((pad.data.len(), pad.looped), (32, Some((8, 24))));
        // Its data follows the first sample's, as signed bytes
        assert_eq!(pad.data[0], 80.0 / 128.0);
        assert_eq!(pad.data[31], (235u8 as i8) as f32 / 128.0);
        assert_eq!(m.samples[1], Sample::default());
    }

    #[test]
    fn sample_numbers_use_both_halves_of_the_cell() {
        assert_eq!(cell(&[0x11, 0xAC, 0xFA, 0x0F]), Cell { period: 428, sample: 31, effect: 0xA, param: 0x0F });
        assert_eq!(cell(&[0xF1, 0xAC, 0xF0, 0]).sample, 0, "there are only 31");
    }

    #[test]
    fn tags_give_the_number_of_channels() {
        for (tag, n) in [
            (b"M!K!", Some(4)),
            (b"6CHN", Some(6)),
            (b"8CHN", Some(8)),
            (b"12CH", Some(12)),
            (b"32CN", Some(32)),
            (b"TDZ3", Some(3)),
            (b"0CHN", None),
            (b"99CH", None),
            (b"SCRM", None),
            (b"\0\0\0\0", None),
        ] {
            assert_eq!(channels(tag), n, "{tag:?}");
        }
        let m = read(&file(b"6CHN", 6)).unwrap();
        assert_eq!(m.patterns[2].rows().nth(63).unwrap()[5].period, 3 * 64 * 6 - 1);
        assert_eq!(read(b"RIFF"), Err(ImportError::NotAModule));
        assert_eq!(read(&[0; 5000]), Err(ImportError::NotAModule));
    }

    #[test]
    fn startrekker_pairs_become_eight_channels() {
        let mut f = file(b"FLT8", 8);
        f[ORDERS..ORDERS + 4].copy_from_slice(&[4, 0, 2, 4]);
        let m = read(&f).unwrap();
        assert_eq!((m.orders, m.patterns.len()), (vec![2, 0, 1, 2], 3));
        // Row 1 is the second row of each half, 64 rows of 4 channels apart
        let row: Vec<u16> = m.patterns[0].rows().nth(1).unwrap().iter().map(|c| c.period).collect();
        assert_eq!(row, [4, 5, 6, 7, 260, 261, 262, 263]);
    }

    #[test]
    fn unplayed_patterns_count_but_junk_orders_do_not() {
        let mut f = file(b"M.K.", 4);
        f[ORDERS..ORDERS + 4].copy_from_slice(&[0, 1, 0, 1]);
        f[ORDERS + 20] = 2; // past the end of the song, but the pattern is there
        assert_eq!(read(&f).unwrap().patterns.len(), 3);
        assert_eq!(read(&f).unwrap().samples[0].data[1], 5.0 / 128.0);
        let mut f = file(b"M.K.", 4);
        f[ORDERS + 20] = 77;
        assert_eq!(read(&f).unwrap().patterns.len(), 3);
        // Anything after the samples is ignored
        let mut f = file(b"M.K.", 4);
        f.extend([1, 2, 3]);
        assert!(read(&f).is_ok());
    }

    #[test]
    fn loops_stay_inside_their_samples() {
        for (start, len, want) in [
            (0, 2, None),
            (0, 0, None),
            (10, 20, Some((10, 30))),
            (60, 40, Some((60, 100))),
            (80, 60, Some((40, 100))), // a start in bytes, doubled by mistake
            (90, 80, Some((90, 100))),
            (100, 80, None),
            (5000, 5000, None),
        ] {
            assert_eq!(sample_loop(start, len, 100), want, "{start} {len}");
        }
        assert_eq!(sample_loop(0, 50, 0), None);
    }

    #[test]
    fn files_cut_short_anywhere_give_an_error() {
        for f in [file(b"M.K.", 4), file(b"8CHN", 8)] {
            for len in 0..f.len() {
                let want = if len < HEADER { ImportError::NotAModule } else { ImportError::CutShort };
                assert_eq!(read(&f[..len]), Err(want), "cut to {len}");
            }
        }
        for count in [0, 129, 255] {
            let mut f = file(b"M.K.", 4);
            f[ORDER_COUNT] = count;
            assert!(matches!(read(&f), Err(ImportError::Damaged(_))));
        }
    }

    #[test]
    fn random_damage_never_panics_or_leaves_anything_out_of_range() {
        let mut seed = 1u32;
        let mut rand = |n: usize| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as usize % n
        };
        let good = [file(b"M.K.", 4), file(b"FLT8", 8)];
        let mut read_ok = 0;
        for i in 0..6000 {
            let mut f = good[i % 2].clone();
            for _ in 0..1 + rand(8) {
                // Mostly in the header, where it matters
                let at = if rand(4) > 0 { rand(HEADER) } else { rand(f.len()) };
                f[at] = rand(256) as u8;
            }
            let Ok(m) = read(&f) else { continue };
            read_ok += 1;
            assert!(m.orders.iter().all(|&o| o < m.patterns.len()));
            for p in &m.patterns {
                assert_eq!(p.rows().len(), ROWS);
                assert!(p.rows().flatten().all(|c| c.sample as usize <= m.samples.len()));
            }
            for s in &m.samples {
                assert!(s.volume <= 64 && (-8..=7).contains(&s.finetune));
                assert!(s.looped.is_none_or(|(a, b)| a + 2 <= b && b <= s.data.len()));
            }
        }
        assert!(read_ok > 500, "only {read_ok} were still readable");
    }
}
