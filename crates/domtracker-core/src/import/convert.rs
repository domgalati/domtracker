//! Turns a module into a DomTracker song.
//!
//! So far this lays rows out as phrases, chains and song rows. Turning notes, samples and effects
//! into those rows comes next.

use std::collections::HashMap;
use std::hash::Hash;

use super::{Excess, ImportError};
use crate::fx::{FxCmd, FxSlot};
use crate::model::{
    Chain, Phrase, PhraseRow, Project, CHAIN_COUNT, CHAIN_STEPS, EMPTY_U8, PHRASE_COUNT, PHRASE_STEPS, SONG_ROWS,
    TRACK_COUNT,
};

/// Goes on to the next phrase after this row.
const NEXT_PHRASE: FxSlot = FxSlot::new(FxCmd::Hop, PHRASE_STEPS as u8);

/// One pattern as it plays: the rows of each track, all equally long. A pattern left early by a jump
/// or break has only the rows that are heard.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Section {
    pub tracks: Vec<Vec<PhraseRow>>,
}

/// How much of a project a song takes up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    pub phrases: usize,
    pub chains: usize,
    pub song_rows: usize,
    /// Effects given up to end a pattern early, on rows whose slots were all taken.
    pub effects_lost: usize,
}

/// Numbers things in the order they first turn up, giving equal ones the same number.
struct Pool<T> {
    ids: HashMap<T, usize>,
    items: Vec<T>,
}

impl<T: Clone + Eq + Hash> Pool<T> {
    fn new() -> Self {
        Self { ids: HashMap::new(), items: Vec::new() }
    }

    fn id(&mut self, item: T) -> usize {
        let items = &mut self.items;
        *self.ids.entry(item).or_insert_with_key(|item| {
            items.push(item.clone());
            items.len() - 1
        })
    }
}

/// Up to 16 rows as a phrase that lasts exactly that long. Also says whether an effect was lost.
fn phrase(rows: &[PhraseRow]) -> (Phrase, bool) {
    let mut phrase = Phrase::default();
    phrase.rows[..rows.len()].copy_from_slice(rows);
    // Silence is marked too: a blank phrase counts as unused, so the editor would hand it out as a
    // new one while the song still played it
    let mut lost = false;
    if rows.len() < PHRASE_STEPS || phrase.is_empty() {
        let fx = &mut phrase.rows[rows.len() - 1].fx;
        let free = fx.iter().position(|f| f.is_empty());
        lost = free.is_none();
        fx[free.unwrap_or(fx.len() - 1)] = NEXT_PHRASE;
    }
    (phrase, lost)
}

/// The phrases of one song row, for each track.
type SongRow = Vec<Vec<usize>>;

/// Joins song rows while they fit in one chain, to use fewer chains and rows.
fn pack(rows: &[SongRow]) -> Vec<SongRow> {
    let len = |row: &SongRow| row.first().map_or(0, Vec::len);
    let mut packed: Vec<SongRow> = Vec::new();
    for row in rows {
        match packed.last_mut() {
            Some(last) if last.len() == row.len() && len(last) + len(row) <= CHAIN_STEPS => {
                for (chain, more) in last.iter_mut().zip(row) {
                    chain.extend(more);
                }
            }
            _ => packed.push(row.clone()),
        }
    }
    packed
}

/// Replaces the project's song, chains and phrases with `sections`, one after another. Equal phrases
/// and chains are shared. If it doesn't all fit, the project is left alone.
///
/// Each section gets its own song row, which is easiest to follow, unless they only fit joined up.
/// Every track gets a chain on every song row, silent or not: tracks keep their own time, and one
/// with a gap would go back to its start.
pub fn lay_out(project: &mut Project, sections: &[Section]) -> Result<Usage, ImportError> {
    let mut phrases = Pool::new();
    let mut rows: Vec<SongRow> = Vec::new();
    let mut effects_lost = 0;
    for section in sections {
        let len = section.tracks.first().map_or(0, Vec::len);
        debug_assert!(section.tracks.iter().all(|t| t.len() == len));
        // Longer than a chain, a pattern carries on in the next song row
        for from in (0..len).step_by(PHRASE_STEPS * CHAIN_STEPS) {
            let to = (from + PHRASE_STEPS * CHAIN_STEPS).min(len);
            let row = section.tracks.iter().map(|track| {
                let phrases = track[from..to].chunks(PHRASE_STEPS).map(|rows| {
                    let (phrase, lost) = phrase(rows);
                    effects_lost += lost as usize;
                    phrases.id(phrase)
                });
                phrases.collect()
            });
            rows.push(row.collect());
        }
    }

    let chain_up = |rows: &[SongRow]| {
        let mut chains = Pool::new();
        let song: Vec<Vec<usize>> =
            rows.iter().map(|row| row.iter().map(|ids| chains.id(ids.clone())).collect()).collect();
        (chains, song)
    };
    let (mut chains, mut song) = chain_up(&rows);
    if chains.items.len() > CHAIN_COUNT || song.len() > SONG_ROWS {
        (chains, song) = chain_up(&pack(&rows));
    }

    let tracks = sections.iter().map(|s| s.tracks.len()).max().unwrap_or(0);
    let excess: Vec<Excess> = [
        ("CHANNELS", tracks, TRACK_COUNT),
        ("PHRASES", phrases.items.len(), PHRASE_COUNT),
        ("CHAINS", chains.items.len(), CHAIN_COUNT),
        ("SONG ROWS", song.len(), SONG_ROWS),
    ]
    .into_iter()
    .filter(|&(_, needed, limit)| needed > limit)
    .map(|(what, needed, limit)| Excess { what, needed, limit })
    .collect();
    if !excess.is_empty() {
        return Err(ImportError::TooBig(excess));
    }

    let usage = Usage {
        phrases: phrases.items.len(),
        chains: chains.items.len(),
        song_rows: song.len(),
        effects_lost,
    };
    // The limits checked above keep every number below EMPTY_U8
    project.phrases = phrases.items;
    project.phrases.resize(PHRASE_COUNT, Phrase::default());
    project.chains = vec![Chain::default(); CHAIN_COUNT];
    for (chain, ids) in project.chains.iter_mut().zip(&chains.items) {
        for (row, &id) in chain.rows.iter_mut().zip(ids) {
            row.phrase = id as u8;
        }
    }
    project.song = [[EMPTY_U8; TRACK_COUNT]; SONG_ROWS];
    for (cells, ids) in project.song.iter_mut().zip(&song) {
        for (cell, &id) in cells.iter_mut().zip(ids) {
            *cell = id as u8;
        }
    }
    Ok(usage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sequencer::{SeqEvent, Sequencer};

    fn note(note: u8) -> PhraseRow {
        PhraseRow { note, instrument: 0, ..Default::default() }
    }

    /// `rows` rows on each track, blank but for a different note at the top of each track.
    fn section(tracks: usize, rows: usize, first: u8) -> Section {
        let track = |t: usize| {
            let mut v = vec![PhraseRow::default(); rows];
            v[0] = note(first + t as u8);
            v
        };
        Section { tracks: (0..tracks).map(track).collect() }
    }

    fn too_big(what: &'static str, needed: usize, limit: usize) -> Result<Usage, ImportError> {
        Err(ImportError::TooBig(vec![Excess { what, needed, limit }]))
    }

    #[test]
    fn patterns_become_shared_phrases_and_chains() {
        let mut p = Project::default();
        let (a, b) = (section(2, 64, 40), section(2, 64, 50));
        let usage = lay_out(&mut p, &[a.clone(), b, a]).unwrap();
        // Four phrases start with a note, and one silent one is shared by all the rest
        assert_eq!(usage, Usage { phrases: 5, chains: 4, song_rows: 3, effects_lost: 0 });
        assert_eq!(p.song[0], p.song[2]);
        assert_eq!(&p.song[0][..3], &[0, 1, EMPTY_U8]);
        assert_eq!(&p.song[1][..3], &[2, 3, EMPTY_U8]);
        assert_eq!(p.song[3], [EMPTY_U8; TRACK_COUNT]);
        let ids: Vec<u8> = p.chains[0].rows.iter().map(|r| r.phrase).collect();
        assert_eq!(ids[..5], [0, 1, 1, 1, EMPTY_U8]);
        assert_eq!((p.phrases.len(), p.chains.len()), (PHRASE_COUNT, CHAIN_COUNT));
        // The editor won't mistake the silent phrase for a free one
        assert_eq!((p.next_unused_phrase(), p.next_unused_chain()), (Some(5), Some(4)));
    }

    #[test]
    fn every_track_keeps_time_through_silence_and_short_patterns() {
        let mut p = Project::default();
        p.instruments[0].kind = crate::model::InstrumentKind::Wavsynth;
        // Track 2 is silent until the last pattern, which every track should reach together
        let mut quiet = section(2, 21, 40);
        quiet.tracks[1][0] = PhraseRow::default();
        let sections = [quiet, section(2, 64, 50), section(2, 1, 60), section(2, 16, 70)];
        lay_out(&mut p, &sections).unwrap();

        let mut seq = Sequencer::new(48000);
        let mut out = Vec::new();
        let mut heard = Vec::new();
        seq.start_song(&p, 0, &mut out);
        let tick = 48000.0 * 60.0 / (p.bpm as f64 * 24.0);
        for i in 0..(21 + 64 + 1 + 16 + 1) * 6 {
            for e in out.drain(..) {
                if let SeqEvent::NoteOn { track, note, .. } = e {
                    heard.push((i / 6, track, note as u8));
                }
            }
            // One tick, give or take the rounding
            let frames = ((i + 1) as f64 * tick) as usize - (i as f64 * tick) as usize;
            seq.advance_frames(&p, frames, &mut out);
        }
        let want = [
            (0, 0, 40),
            (21, 0, 50),
            (21, 1, 51),
            (85, 0, 60),
            (85, 1, 61),
            (86, 0, 70),
            (86, 1, 71),
            (102, 0, 40), // and round again
        ];
        assert_eq!(heard, want);
    }

    #[test]
    fn ending_early_takes_a_free_slot_or_else_the_last() {
        let vol = FxSlot::new(FxCmd::Vol, 0x40);
        for (used, slot, lost) in [(0, 0, 0), (2, 2, 0), (3, 2, 1)] {
            let mut s = section(1, 5, 40);
            s.tracks[0][4].fx[..used].fill(vol);
            let mut p = Project::default();
            assert_eq!(lay_out(&mut p, &[s]).unwrap().effects_lost, lost);
            assert_eq!(p.phrases[0].rows[4].fx[slot], NEXT_PHRASE);
            assert_eq!(p.phrases[0].rows[4].fx.iter().filter(|&&f| f == vol).count(), used.min(2));
        }
    }

    #[test]
    fn patterns_share_chains_only_when_they_have_to() {
        // 8 channels, with every order of 8 phrases different on each: 40 patterns need 320 chains
        let pattern = |i: usize| Section {
            tracks: (0..8)
                .map(|t| (0..64).map(|r| note(((i * 8 + t) >> (r / 16 * 3) & 7) as u8 + 60)).collect())
                .collect(),
        };
        let mut p = Project::default();
        let few: Vec<Section> = (0..30).map(pattern).collect();
        let usage = lay_out(&mut p, &few).unwrap();
        assert_eq!((usage.phrases, usage.chains, usage.song_rows), (8, 240, 30));
        let many: Vec<Section> = (0..40).map(pattern).collect();
        let usage = lay_out(&mut p, &many).unwrap();
        assert_eq!((usage.phrases, usage.chains, usage.song_rows), (8, 80, 10));
        // Still every phrase, in order
        for (i, s) in many.iter().enumerate() {
            for (t, track) in s.tracks.iter().enumerate() {
                let chain = &p.chains[p.song[i / 4][t] as usize];
                for (r, rows) in track.chunks(16).enumerate() {
                    assert_eq!(p.phrases[chain.rows[i % 4 * 4 + r].phrase as usize].rows, rows);
                }
            }
        }
    }

    #[test]
    fn songs_at_each_limit_fit_and_past_it_say_by_how_much() {
        let mut p = Project::default();
        // Each section is one new phrase and chain
        let unique = |n: usize| -> Vec<Section> {
            (0..n)
                .map(|i| {
                    let mut s = section(1, 16, (i % 100) as u8);
                    s.tracks[0][1] = note((i / 100) as u8);
                    s
                })
                .collect()
        };
        let usage = lay_out(&mut p, &unique(255)).unwrap();
        assert_eq!((usage.phrases, usage.chains, usage.song_rows), (255, 255, 255));
        assert_eq!(p.song[254][0], 254);
        let before = p.clone();
        let err = lay_out(&mut p, &unique(256)).unwrap_err();
        assert_eq!(err.to_string(), "USES 256 PHRASES, MAX IS 255");
        assert!(p.same_content(&before), "a song that doesn't fit changes nothing");

        assert_eq!(lay_out(&mut p, &vec![section(1, 64, 40); 256]).unwrap().song_rows, 256);
        assert_eq!(lay_out(&mut p, &vec![section(1, 64, 40); 1025]), too_big("SONG ROWS", 257, 256));
        assert!(lay_out(&mut p, &[section(8, 64, 40)]).is_ok());
        assert_eq!(lay_out(&mut p, &[section(9, 64, 40)]), too_big("CHANNELS", 9, 8));
        // A pattern longer than a chain runs on, and an empty one takes no room
        assert_eq!(lay_out(&mut p, &[section(1, 300, 40)]).unwrap().song_rows, 2);
        assert_eq!(lay_out(&mut p, &[]).unwrap().phrases, 0);
    }
}
