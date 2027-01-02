//! Finds where a song ends, by playing it through without any sound.

use crate::fx::FxCmd;
use crate::model::{InstrumentKind, PhraseRow, Project, CHAIN_STEPS, PHRASE_STEPS, SONG_ROWS, TRACK_COUNT};
use crate::sequencer::{SeqEvent, Sequencer, TrackPlayhead};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SongEnd {
    /// Where every track that plays a note has been through its part once. 0 if none of them do.
    pub frames: usize,
    /// It was still going at the most frames allowed, so this isn't really its end.
    pub cut_short: bool,
}

/// Where a track has been, to notice when it only goes round in circles.
struct Trail {
    /// The step each place was last played on, counting from 1.
    seen: Vec<u32>,
    step: u32,
    /// The last step with a `HOP` left to chance, which can lead out of a loop.
    chance: u32,
    notes: bool,
    end: Option<usize>,
}

impl Trail {
    fn new() -> Self {
        Self { seen: vec![0; SONG_ROWS * CHAIN_STEPS * PHRASE_STEPS], step: 0, chance: 0, notes: false, end: None }
    }

    /// Goes on to the track's next step. Returns whether it's in a loop that it can't get out of, as
    /// with a `HOP` back to an earlier row.
    fn visit(&mut self, project: &Project, head: &TrackPlayhead) -> bool {
        self.step += 1;
        let place = (head.song_row * CHAIN_STEPS + head.chain_row) * PHRASE_STEPS + head.phrase_row;
        let before = std::mem::replace(&mut self.seen[place], self.step);
        if before > self.chance {
            return true;
        }
        let row = project.phrases.get(head.phrase as usize).map(|p| &p.rows[head.phrase_row]);
        if row.is_some_and(hops_by_chance) {
            self.chance = self.step;
        }
        false
    }
}

fn hops_by_chance(row: &PhraseRow) -> bool {
    let has = |cmd| row.fx.iter().rev().find(|f| f.cmd == cmd);
    has(FxCmd::Hop).is_some() && has(FxCmd::Prb).is_some_and(|f| f.val < 0xFF)
}

/// Finds where the song ends, played from the top in steps of `block` frames as the engine does. A
/// track has had its turn when it goes back to the top of its part, or round a loop it can't leave.
/// Muted tracks count, so stems and mixes agree. Returns `None` if `go_on` says to stop.
pub fn find_song_end(
    project: &Project,
    sample_rate: u32,
    block: usize,
    most_frames: usize,
    go_on: &mut dyn FnMut() -> bool,
) -> Option<SongEnd> {
    const ASK_EVERY: usize = 4096;
    let mut seq = Sequencer::new(sample_rate);
    let mut events = Vec::new();
    let mut trails: [Option<Trail>; TRACK_COUNT] = std::array::from_fn(|_| None);
    seq.start_song(project, 0, &mut events);
    for (t, trail) in trails.iter_mut().enumerate() {
        *trail = seq.playhead(t).active.then(Trail::new);
    }

    // What the start plays, and then what each block does, is heard from the top of its block
    let mut more = look(project, &seq, &events, 0, &mut trails);
    for block_no in 0..most_frames / block {
        if block_no % ASK_EVERY == 0 && !go_on() {
            return None;
        }
        if !more {
            break;
        }
        events.clear();
        if seq.advance_frames(project, block, &mut events) > 0 {
            more = look(project, &seq, &events, block_no * block, &mut trails);
        }
    }

    let playing = || trails.iter().flatten().filter(|trail| trail.notes);
    Some(SongEnd {
        frames: playing().map(|trail| trail.end.unwrap_or(most_frames)).max().unwrap_or(0),
        cut_short: playing().any(|trail| trail.end.is_none()),
    })
}

/// Follows every track after a tick, `at` frames in. Returns whether any has more to play.
fn look(
    project: &Project,
    seq: &Sequencer,
    events: &[SeqEvent],
    at: usize,
    trails: &mut [Option<Trail>; TRACK_COUNT],
) -> bool {
    for (t, trail) in trails.iter_mut().enumerate() {
        let Some(trail) = trail.as_mut().filter(|trail| trail.end.is_none()) else { continue };
        let head = seq.playhead(t);
        let round = head.tick_in_step == 0 && trail.visit(project, &head);
        if round || !head.active || seq.came_round(t) {
            trail.end = Some(at);
        }
    }
    for ev in events {
        let SeqEvent::NoteOn { track, instrument, .. } = *ev else { continue };
        let heard = project.instruments.get(instrument as usize).is_some_and(|i| i.kind != InstrumentKind::None);
        if let Some(trail) = trails[track].as_mut().filter(|trail| heard && trail.end.is_none()) {
            trail.notes = true;
        }
    }
    trails.iter().flatten().any(|trail| trail.end.is_none())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::FxSlot;
    use crate::model::EMPTY_U8;

    const RATE: u32 = 44100;
    /// A phrase of 16 steps at 120 BPM.
    const PHRASE: usize = 88200;

    /// Each track plays this many phrases, in one cell of the song each.
    fn song(lengths: &[usize]) -> Project {
        let mut p = Project::default();
        p.bpm = 120.0;
        p.instruments[0].kind = InstrumentKind::Macrosynth;
        for (t, &len) in lengths.iter().enumerate() {
            p.chains[t].rows[0].phrase = t as u8;
            p.phrases[t].rows[0].note = 60;
            p.phrases[t].rows[0].instrument = 0;
            for row in 0..len {
                p.song[row][t] = t as u8;
            }
        }
        p
    }

    fn end(p: &Project) -> SongEnd {
        find_song_end(p, RATE, 64, 60 * RATE as usize, &mut || true).unwrap()
    }

    #[track_caller]
    fn assert_ends(p: &Project, frames: usize) {
        let e = end(p);
        assert!(!e.cut_short && e.frames.abs_diff(frames) <= 64, "{e:?}, not {frames}");
    }

    #[test]
    fn the_longest_track_decides() {
        assert_ends(&song(&[1]), PHRASE);
        assert_ends(&song(&[1, 3, 2]), 3 * PHRASE);
        // A second phrase in the chain
        let mut p = song(&[1, 3]);
        for row in 1..4 {
            p.chains[0].rows[row].phrase = 0;
        }
        assert_ends(&p, 4 * PHRASE);
        p.mixer.track_muted[0] = true;
        assert_ends(&p, 4 * PHRASE);
    }

    #[test]
    fn a_track_without_notes_or_below_a_gap_does_not_count() {
        let mut p = song(&[1, 3]);
        p.phrases[1].rows[0].note = EMPTY_U8;
        assert_ends(&p, PHRASE);
        p.phrases[0].rows[0].note = EMPTY_U8;
        assert_eq!(end(&p), SongEnd { frames: 0, cut_short: false });
        assert_eq!(end(&Project::default()).frames, 0);
        let mut p = song(&[1]);
        p.song[2][0] = 0;
        p.song[1][1] = 0;
        assert_ends(&p, PHRASE);
    }

    #[test]
    fn tempo_grooves_and_short_phrases_count() {
        let mut p = song(&[2]);
        p.song[1][0] = 1;
        p.chains[1].rows[0].phrase = 1;
        p.phrases[1].rows[0].fx[0] = FxSlot { cmd: FxCmd::Tmp, val: 60 };
        assert_ends(&p, 3 * PHRASE);
        p.phrases[1].rows[0].fx[0] = FxSlot { cmd: FxCmd::None, val: 0 };
        p.phrases[1].rows[11].fx[0] = FxSlot { cmd: FxCmd::Hop, val: 0x10 };
        assert_ends(&p, PHRASE * 7 / 4);
        p.phrases[1] = Default::default();
        p.grooves[0].steps = [0; crate::model::GROOVE_STEPS];
        p.grooves[0].steps[0] = 12;
        assert_ends(&p, 4 * PHRASE);
    }

    #[test]
    fn going_round_for_ever_counts_once_but_chance_can_run_on() {
        let mut p = song(&[1, 3]);
        p.phrases[0].rows[11].fx[0] = FxSlot { cmd: FxCmd::Hop, val: 0 };
        assert_ends(&p, 3 * PHRASE);
        assert_ends(&{ let mut p = p.clone(); p.song[0][1] = EMPTY_U8; p }, PHRASE * 3 / 4);
        // A chance of 1 in 256 to leave, which doesn't come up in the minute allowed
        p.phrases[0].rows[11].fx[1] = FxSlot { cmd: FxCmd::Prb, val: 0xFE };
        assert_eq!(end(&p), SongEnd { frames: 60 * RATE as usize, cut_short: true });
        // Evens, so it goes round a few times and then on
        p.phrases[0].rows[11].fx[1].val = 0x80;
        let e = end(&p);
        assert!(!e.cut_short && e.frames >= 3 * PHRASE - 64);
        assert_eq!(e, end(&p), "the dice fall the same way every time");
    }

    #[test]
    fn it_can_be_stopped() {
        assert_eq!(find_song_end(&song(&[1]), RATE, 64, 1 << 20, &mut || false), None);
    }
}
