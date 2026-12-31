//! Turns a module into a DomTracker song.
//!
//! Rows are converted in the order they play. A module's effects lean on what came before, such as
//! the last volume or slide speed, so this keeps two pictures of each channel: what the module would
//! be sounding, and what DomTracker is. An effect is written only where the two would part.

use std::collections::{BTreeMap, BTreeSet};

use super::flow::{follow, PlayedRow};
use super::layout::{lay_out, Section, Usage};
use super::module::{Cell, Module, Sample};
use super::{Excess, ImportError};
use crate::fx::{FxCmd, FxSlot};
use crate::model::{
    FilterMode, Groove, Instrument, InstrumentKind, PhraseRow, Project, SampleBuffer, SamplePlayMode, EMPTY_U8,
    FX_COLS, GROOVE_COUNT, GROOVE_STEPS, PHRASE_STEPS, TRACK_COUNT,
};

/// The rate a PAL Amiga plays a sample at for period 428, which becomes C-4.
const MIDDLE_RATE: u32 = 8287;
const MIDDLE_PERIOD: f64 = 428.0;
const MIDDLE_NOTE: u8 = 60;

/// The Amiga put its channels hard left and right. Halfway keeps the width without being tiring on
/// headphones.
const LEFT: u8 = 0x40;
const RIGHT: u8 = 0xC0;

const MIN_TEMPO: u8 = 40;
const FULL_VELOCITY: u8 = 0x7F;
const MAX_NAME: usize = 16;

/// What an import did, and what it had to leave out or change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub name: String,
    pub usage: Usage,
    pub tracks: usize,
    pub instruments: usize,
    /// Each thing left out or approximated, with how many times. The most frequent come first.
    pub notes: Vec<(&'static str, usize)>,
}

impl Report {
    /// What the song uses, in a few words.
    pub fn summary(&self) -> String {
        let u = &self.usage;
        format!("{} TRACKS, {} PHRASES, {} INST", self.tracks, u.phrases, self.instruments)
    }

    /// The report as a text file.
    pub fn text(&self, source: &str) -> String {
        let u = &self.usage;
        let mut out = format!("{} was imported from {source}\n\n", self.name);
        out += &format!(
            "Tracks       {}\nInstruments  {}\nPhrases      {} of 255\nChains       {} of 255\nSong rows    {} of 256\n\n",
            self.tracks, self.instruments, u.phrases, u.chains, u.song_rows
        );
        if self.notes.is_empty() {
            out += "Nothing was left out.\n";
        } else {
            out += "Left out or approximated, and how many times:\n";
            for (what, n) in &self.notes {
                out += &format!("{n:>6}  {what}\n");
            }
        }
        out
    }
}

/// Counts what was lost.
#[derive(Default)]
struct Tally(BTreeMap<&'static str, usize>);

impl Tally {
    fn add(&mut self, what: &'static str) {
        *self.0.entry(what).or_default() += 1;
    }
}

/// Which effects to keep when a row has too many, most important first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Timing,
    /// Says how the row's note starts.
    Start,
    Pitch,
    Volume,
    Pan,
}

fn semitones(period: f64) -> f64 {
    MIDDLE_NOTE as f64 - 12.0 * (period / MIDDLE_PERIOD).log2()
}

fn note_of(period: f64) -> u8 {
    semitones(period).round().clamp(0.0, 127.0) as u8
}

/// A module's volume of 0 to 64 on DomTracker's scale.
fn level(volume: i32) -> f64 {
    volume as f64 * 255.0 / 64.0
}

#[derive(Default)]
struct Channel {
    /// Where its track is panned.
    side: u8,
    // In the module
    sample: u8,
    volume: i32,
    /// 0 until the first note.
    period: f64,
    /// Where a tone portamento is heading.
    target: Option<f64>,
    porta: u8,
    vibrato: (u8, u8),
    tremolo: (u8, u8),
    offset: u8,
    pan: Option<u8>,
    // In DomTracker
    /// Whether a note may still be sounding.
    alive: bool,
    level: f64,
    pan_heard: u8,
    /// The pitch now, and the note it started from.
    note: f64,
    base: u8,
    /// An arpeggio or vibrato left the pitch off its note.
    astray: bool,
    velocity: u8,
}

struct Converter<'a> {
    samples: &'a [Sample],
    /// The sample each instrument is made from, in order.
    used: Vec<u8>,
    periods: (f64, f64),
    tally: Tally,
}

impl Converter<'_> {
    fn default_volume(&self, sample: u8) -> i32 {
        self.samples.get(sample as usize - 1).map_or(0, |s| s.volume as i32)
    }

    fn cell(&mut self, ch: &mut Channel, cell: Cell, ticks: u8) -> (PhraseRow, Vec<(Rank, FxSlot)>) {
        let mut row = PhraseRow::default();
        let mut fx: Vec<(Rank, FxSlot)> = Vec::new();
        let mut put = |rank, cmd, val: u8| fx.push((rank, FxSlot::new(cmd, val)));
        let (x, y) = (cell.param >> 4, cell.param & 0x0F);
        let extended = if cell.effect == 0xE { Some((x, y)) } else { None };
        // Slides move on every tick but the first
        let moves = ticks as f64 - 1.0;

        let mut swaps = false;
        if cell.sample > 0 {
            // Chiptunes change a held note's waveform this way. Starting it again sounds the same if
            // both samples loop, but anything else would bring back the start of the sample
            if ch.alive && ch.sample != cell.sample && cell.period == 0 {
                let loops = |n: u8| self.samples.get(n as usize - 1).is_some_and(|s| s.looped.is_some());
                let (was, now) = (loops(ch.sample), loops(cell.sample));
                swaps = was && now && ch.note.fract() == 0.0;
                // If neither loops, the old one plays to its end and only the volume changes
                if !swaps && (was || now) {
                    self.tally.add("SAMPLE CHANGES WITHOUT A NOTE");
                }
            }
            ch.sample = cell.sample;
            ch.volume = self.default_volume(cell.sample);
        }

        // Does a note start here, and when?
        let gliding = matches!(cell.effect, 0x3 | 0x5);
        if cell.effect == 0x3 && cell.param > 0 {
            ch.porta = cell.param;
        }
        let mut start = (cell.period > 0).then_some(cell.period as f64);
        let mut late = 0;
        match extended {
            Some((0xD, y)) if y >= ticks => start = None, // the row is over before it would start
            Some((0xD, y)) => late = y,
            // Without a note, a retrigger restarts the last one straight away
            Some((0x9, 1..)) if start.is_none() && ch.alive && ch.note.fract() == 0.0 => {
                start = Some(ch.period);
            }
            _ if swaps => start = Some(ch.period),
            _ => {}
        }
        if let Some(to) = start.filter(|_| gliding && !swaps && ch.period > 0.0) {
            ch.target = Some(to);
            start = None;
            if ch.alive {
                row.note = note_of(to);
            }
        }
        let start = start.filter(|_| ch.sample > 0);

        // The volume the row starts at
        match (cell.effect, extended) {
            (0xC, _) => ch.volume = cell.param.min(64) as i32,
            (_, Some((0xA, up))) => ch.volume = (ch.volume + up as i32).min(64),
            (_, Some((0xB, down))) => ch.volume = (ch.volume - down as i32).max(0),
            _ => {}
        }
        if cell.effect == 0x9 && cell.param > 0 {
            ch.offset = cell.param;
        }
        match (cell.effect, extended) {
            (0x8, _) => ch.pan = Some(cell.param),
            (_, Some((0x8, x))) => ch.pan = Some(x * 17),
            _ => {}
        }

        if let Some(period) = start {
            let id = self.used.binary_search(&ch.sample).unwrap_or(0);
            let full = level(self.default_volume(ch.sample)).round();
            ch.period = period;
            if !swaps {
                ch.target = None;
            }
            ch.base = if swaps { ch.note as u8 } else { note_of(period) };
            ch.note = ch.base as f64;
            ch.astray = false;
            ch.alive = true;
            ch.pan_heard = ch.side;
            row.note = ch.base;
            row.instrument = id as u8;

            // Notes that start mid-row go back to the instrument's volume, so `VOL` can't set theirs
            let restarts = late > 0 || matches!(extended, Some((0x9, 1..)));
            let wanted = level(ch.volume);
            let mut velocity = FULL_VELOCITY;
            if restarts && (wanted - full).abs() > 2.0 {
                if wanted > full {
                    self.tally.add("LOUDER REPEATED OR LATE NOTES");
                } else {
                    velocity = (wanted / full * FULL_VELOCITY as f64).round() as u8;
                }
            }
            if velocity != ch.velocity {
                row.velocity = velocity;
                ch.velocity = velocity;
            }
            ch.level = full;
            if restarts {
                ch.volume = (full * velocity as f64 / 127.0 / level(1)).round() as i32;
            }

            if cell.effect == 0x9 {
                let sample = &self.samples[ch.sample as usize - 1];
                let from = ch.offset as usize * 256;
                if from < sample.data.len() || sample.looped.is_some() {
                    let at = (from as f64 / sample.data.len() as f64 * 256.0).round().min(255.0);
                    put(Rank::Start, FxCmd::Ofs, at as u8);
                } else if !sample.data.is_empty() {
                    // Past the end there is nothing to hear
                    put(Rank::Start, FxCmd::Kil, 0);
                    ch.alive = false;
                }
            }
            if late > 0 {
                put(Rank::Start, FxCmd::Del, late);
            }
        }

        // Pitch
        let clamp = |p: f64| p.clamp(self.periods.0, self.periods.1);
        let slide = match (cell.effect, extended) {
            (0x1, _) => Some(-(cell.param as f64) * moves),
            (0x2, _) => Some(cell.param as f64 * moves),
            (_, Some((0x1, y))) => Some(-(y as f64)),
            (_, Some((0x2, y))) => Some(y as f64),
            _ => None,
        };
        let mut settled = false; // the pitch gets set again on this row
        if let Some(by) = slide.filter(|_| ch.period > 0.0) {
            ch.period = clamp(ch.period + by);
            if ch.alive && moves > 0.0 {
                // Head for where the module really ends up, so rounding never adds up
                let per_tick = ((semitones(ch.period) - ch.note) * 16.0 / moves).round().clamp(-128.0, 127.0);
                if per_tick != 0.0 {
                    put(Rank::Pitch, FxCmd::Psl, (128.0 + per_tick) as u8);
                    ch.note += per_tick / 16.0 * moves;
                    settled = true;
                }
            }
        }
        if gliding && ch.alive && start.is_none() {
            let mut speed = None;
            if let Some(to) = ch.target.filter(|_| ch.porta > 0) {
                let (goal, distance) = (note_of(to) as f64, (to - ch.period).abs());
                let reach = ch.porta as f64 * moves;
                if distance <= reach {
                    let over = (distance / ch.porta as f64).ceil().max(1.0);
                    speed = Some(((goal - ch.note).abs() * 16.0 / over).ceil());
                    (ch.period, ch.note, ch.target) = (to, goal, None);
                } else if moves > 0.0 {
                    ch.period += (to - ch.period).signum() * reach;
                    let gap = goal - ch.note;
                    let v = ((semitones(ch.period) - ch.note).abs() * 16.0 / moves).round().clamp(1.0, 255.0);
                    ch.note += gap.signum() * gap.abs().min(v / 16.0 * moves);
                    speed = Some(v);
                }
            }
            // A note always needs its `PRT`, or it would start afresh
            if speed.is_some() || row.note != EMPTY_U8 {
                put(Rank::Start, FxCmd::Prt, speed.map_or(0.0, |s| s.clamp(1.0, 255.0)) as u8);
                settled = speed.is_some();
            }
        }
        let mut wobbles = false;
        match cell.effect {
            0x0 if cell.param > 0 && ch.alive => {
                put(Rank::Pitch, FxCmd::Arp, cell.param);
                wobbles = true;
                ch.astray = [0, x, y][(ticks as usize - 1) % 3] != 0;
            }
            0x4 | 0x6 => {
                if cell.effect == 0x4 {
                    let (speed, depth) = ch.vibrato;
                    ch.vibrato = (if x > 0 { x } else { speed }, if y > 0 { y } else { depth });
                }
                let (speed, depth) = ch.vibrato;
                if speed > 0 && depth > 0 && ch.alive {
                    // Both turn a sine: 64 steps a cycle here, 0.18 radians a step there. The depth is
                    // twice as many periods here, and 0.08 semitones there
                    let speed = (speed as f64 * std::f64::consts::TAU / 64.0 / 0.18).round().clamp(1.0, 15.0);
                    let wide = semitones((ch.period - 2.0 * depth as f64).max(1.0)) - semitones(ch.period);
                    let depth = (wide / 0.08).round().clamp(1.0, 15.0);
                    put(Rank::Pitch, FxCmd::Vib, (speed as u8) << 4 | depth as u8);
                    wobbles = true;
                    ch.astray = true;
                }
            }
            _ => {}
        }
        // The engine leaves a note wherever an arpeggio or vibrato last put it
        if ch.astray && !wobbles {
            if ch.alive && !settled {
                let quarters = ((ch.note - ch.base as f64) * 4.0).round().clamp(-128.0, 127.0);
                put(Rank::Pitch, FxCmd::Pit, (128.0 + quarters) as u8);
                ch.note = ch.base as f64 + quarters / 4.0;
            }
            ch.astray = false;
        }

        // Volume
        let scale = ch.velocity as f64 / FULL_VELOCITY as f64;
        if ch.alive && late == 0 {
            let wanted = (level(ch.volume) / scale.max(0.01)).round().min(255.0);
            if (wanted - ch.level).abs() > 2.0 || (wanted == 0.0 && ch.level > 0.5) {
                put(Rank::Volume, FxCmd::Vol, wanted as u8);
                ch.level = wanted;
            }
        }
        if matches!(cell.effect, 0xA | 0x5 | 0x6) && moves > 0.0 && cell.param > 0 {
            // Up wins if both are set
            let (by, sign) = if x > 0 { (x, 1.0) } else { (y, -1.0) };
            ch.volume = (ch.volume + (sign * by as f64 * moves) as i32).clamp(0, 64);
            if ch.alive {
                // `VSL` has the same steps, but notes made softer by their velocity need bigger ones
                let step = (by as f64 / scale.max(0.01)).round().min(15.0);
                put(Rank::Volume, FxCmd::Vsl, if x > 0 { (step as u8) << 4 } else { step as u8 });
                ch.level = (ch.level + sign * level(step as i32) * moves).clamp(0.0, 255.0);
            }
        }

        if cell.effect == 0x7 {
            let (speed, depth) = ch.tremolo;
            ch.tremolo = (if x > 0 { x } else { speed }, if y > 0 { y } else { depth });
            let (speed, depth) = ch.tremolo;
            if speed > 0 && depth > 0 && ch.alive {
                // The steps are the same, but as with `VSL`, softer notes need bigger ones
                let depth = (depth as f64 / scale.max(0.01)).round().min(15.0) as u8;
                put(Rank::Volume, FxCmd::Trm, speed << 4 | depth);
            }
        }

        if let Some(pan) = ch.pan.filter(|&p| ch.alive && late == 0 && p != ch.pan_heard) {
            put(Rank::Pan, FxCmd::Pan, pan);
            ch.pan_heard = pan;
        }

        match extended {
            Some((0x9, every @ 1..)) if every < ticks && ch.alive => put(Rank::Start, FxCmd::Ret, every),
            Some((0xC, at)) if at < ticks => {
                if ch.alive {
                    put(Rank::Start, FxCmd::Kil, at);
                }
                ch.alive = false;
                ch.volume = 0;
            }
            Some((0x3, 1..)) => self.tally.add("GLISSANDO (E3X)"),
            Some((0x4, 1..)) => self.tally.add("VIBRATO WAVEFORMS (E4X)"),
            Some((0x5, _)) => self.tally.add("FINETUNE CHANGES (E5X)"),
            Some((0x7, 1..)) => self.tally.add("TREMOLO WAVEFORMS (E7X)"),
            Some((0xF, 1..)) => self.tally.add("INVERTED LOOPS (EFX)"),
            _ => {}
        }
        (row, fx)
    }
}

/// Numbers a groove for each row length used, starting with the first row's.
struct Grooves {
    ticks: Vec<u8>,
}

impl Grooves {
    fn id(&mut self, ticks: u8, tally: &mut Tally) -> u8 {
        if let Some(i) = self.ticks.iter().position(|&t| t == ticks) {
            return i as u8;
        }
        if self.ticks.len() < GROOVE_COUNT {
            self.ticks.push(ticks);
            return self.ticks.len() as u8 - 1;
        }
        tally.add("SPEEDS PAST THE FIRST 32");
        (0..GROOVE_COUNT).min_by_key(|&i| self.ticks[i].abs_diff(ticks)).unwrap_or(0) as u8
    }
}

/// Song names are one word, and also name files.
fn song_name(title: &str, fallback: &str) -> String {
    let tidy = |s: &str| {
        let words = s.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty());
        let name: String = words.collect::<Vec<_>>().join("_").chars().take(MAX_NAME).collect();
        name.trim_end_matches('_').to_ascii_uppercase()
    };
    [tidy(title), tidy(fallback)].into_iter().find(|n| !n.is_empty()).unwrap_or("IMPORTED".to_string())
}

fn instrument(sample: &Sample, number: u8, slot: Option<u16>) -> Instrument {
    let name = if sample.name.is_empty() { format!("SAMPLE {number:02}") } else { sample.name.to_uppercase() };
    let mut inst = Instrument {
        name,
        kind: InstrumentKind::Sampler,
        sample_slot: slot,
        fine_tune: (sample.finetune as f32 * 12.5).round() as i8,
        base_note: MIDDLE_NOTE,
        // At full level until the sample ends or another note starts
        env_attack: 0,
        env_hold: 0,
        env_decay: 0xFF,
        filter_mode: FilterMode::Off,
        volume: level(sample.volume as i32).round() as u8,
        ..Default::default()
    };
    if let Some((start, end)) = sample.looped {
        inst.play_mode = SamplePlayMode::FwdLoop;
        inst.loop_start = start as u32;
        // Always written, as a loop without points of its own isn't joined end to start
        inst.loop_end = end as u32;
    }
    inst
}

/// Converts a whole module. `fallback` names songs without a title.
pub fn convert(module: &Module, fallback: &str) -> Result<(Project, Report), ImportError> {
    let flow = follow(module);
    let cells = |r: &PlayedRow| module.patterns[r.pattern].row(r.row);

    // A channel that never plays a note makes no sound, whatever effects it has
    let mut sounding = vec![false; module.channels];
    for r in &flow.rows {
        for (s, c) in sounding.iter_mut().zip(cells(r)) {
            *s |= c.period > 0;
        }
    }
    let used: Vec<usize> = (0..module.channels).filter(|&c| sounding[c]).collect();
    if used.is_empty() {
        return Err(ImportError::Silent);
    }
    if used.len() > TRACK_COUNT {
        let excess = Excess { what: "CHANNELS", needed: used.len(), limit: TRACK_COUNT };
        return Err(ImportError::TooBig(vec![excess]));
    }

    // Channels go left, right, right, left
    let side = |c: usize| if matches!(c % 4, 0 | 3) { LEFT } else { RIGHT };
    let mut numbers = BTreeSet::new();
    let (mut high, mut low) = (113, 856);
    for r in &flow.rows {
        for &c in &used {
            let cell = cells(r)[c];
            if cell.sample > 0 {
                numbers.insert(cell.sample);
            }
            if cell.period > 0 {
                (high, low) = (cell.period.min(high), cell.period.max(low));
            }
        }
    }

    // Slides stop at the ends of ProTracker's range, unless the song goes past them itself
    let periods = if (high, low) == (113, 856) { (113.0, 856.0) } else { (28.0, 3424.0) };
    let mut conv = Converter { samples: &module.samples, used: numbers.into_iter().collect(), periods, tally: Tally::default() };
    let mut channels: Vec<Channel> = used
        .iter()
        .map(|&c| Channel { side: side(c), velocity: FULL_VELOCITY, ..Default::default() })
        .collect();

    let (first, last) = (flow.rows[0], flow.rows[flow.rows.len() - 1]);
    let mut grooves = Grooves { ticks: vec![first.ticks] };
    let mut sections: Vec<Section> = Vec::new();
    let mut tempo = last.tempo; // the song goes back to its start from the last row
    for (i, played) in flow.rows.iter().enumerate() {
        if played.starts {
            sections.push(Section { tracks: vec![Vec::new(); used.len()] });
        }
        let next = flow.rows.get(i + 1);
        // `GRV` counts from the row after it
        let ticks_next = next.unwrap_or(&first).ticks;
        let groove = (ticks_next != played.ticks).then(|| grooves.id(ticks_next, &mut conv.tally));

        let mut rows: Vec<_> = channels
            .iter_mut()
            .zip(&used)
            .map(|(ch, &c)| conv.cell(ch, cells(played)[c], played.ticks))
            .collect();
        if played.tempo != tempo {
            tempo = played.tempo;
            if tempo < MIN_TEMPO {
                conv.tally.add("TEMPOS BELOW 40, RAISED TO 40");
            }
            // One is enough for the whole song, so it goes where there is most room
            if let Some((_, fx)) = rows.iter_mut().min_by_key(|(_, fx)| fx.len()) {
                fx.push((Rank::Timing, FxSlot::new(FxCmd::Tmp, tempo.max(MIN_TEMPO))));
            }
        }

        let section = &mut sections.last_mut().expect("the first row starts one").tracks;
        // A pattern that ends partway through a phrase needs a slot to say so
        let ends = next.is_none_or(|n| n.starts) && (section[0].len() + 1) % PHRASE_STEPS != 0;
        let room = FX_COLS - ends as usize;
        for ((mut row, mut fx), track) in rows.into_iter().zip(section) {
            if let Some(g) = groove {
                fx.push((Rank::Timing, FxSlot::new(FxCmd::Grv, g)));
            }
            fx.sort_by_key(|f| f.0);
            for (_, lost) in fx.drain(fx.len().min(room)..) {
                conv.tally.add("EFFECTS WITH NO SLOT LEFT");
                if lost.cmd == FxCmd::Prt {
                    row.note = EMPTY_U8; // without it, the note would start afresh
                }
            }
            for (slot, (_, f)) in row.fx.iter_mut().zip(fx) {
                *slot = f;
            }
            track.push(row);
        }
    }

    let mut project = Project { name: song_name(&module.title, fallback), ..Default::default() };
    project.bpm = first.tempo.max(MIN_TEMPO) as f32;
    let usage = lay_out(&mut project, &sections)?;
    for (groove, &ticks) in project.grooves.iter_mut().zip(&grooves.ticks) {
        let mut steps = [0; GROOVE_STEPS];
        steps[0] = ticks;
        *groove = Groove { steps };
    }

    for (track, ch) in channels.iter().enumerate() {
        project.mixer.track_pan[track] = ch.side;
    }

    for (id, &number) in conv.used.iter().enumerate() {
        let sample = &module.samples[number as usize - 1];
        let slot = (!sample.data.is_empty()).then(|| {
            let name = if sample.name.is_empty() { "SAMPLE" } else { &sample.name };
            let name: String = name.chars().take(10).collect::<String>().to_uppercase();
            project.samples.push(SampleBuffer::from_mono(name, MIDDLE_RATE, &sample.data));
            project.samples.len() as u16 - 1
        });
        project.instruments[id] = instrument(sample, number, slot);
        if let Some(slot) = slot {
            project.instruments[id].sample_name = project.samples[slot as usize].name.clone();
        }
    }

    if flow.unreached > 0 {
        *conv.tally.0.entry("UNREACHED PLACES IN THE ORDER").or_default() += flow.unreached;
    }
    let mut notes: Vec<_> = conv.tally.0.into_iter().collect();
    notes.sort_by_key(|n| std::cmp::Reverse(n.1));
    let name = project.name.clone();
    let instruments = conv.used.len();
    Ok((project, Report { name, usage, tracks: used.len(), instruments, notes }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::module::Pattern;
    use crate::model::NOTE_OFF;
    use crate::sequencer::{SeqEvent, Sequencer};

    const SR: u32 = 48000;

    fn c(period: u16, sample: u8, effect: u8, param: u8) -> Cell {
        Cell { period, sample, effect, param }
    }

    /// One 64-row pattern. Sample 1 is a plain one at volume 64, 2 loops at volume 32, 3 loops at 64.
    fn module(channels: usize, cells: &[(usize, usize, Cell)]) -> Module {
        let mut all = vec![Cell::default(); 64 * channels];
        for &(row, ch, cell) in cells {
            all[row * channels + ch] = cell;
        }
        let sample = |name: &str, volume, looped, finetune| Sample {
            name: name.to_string(),
            data: vec![0.5; 1024],
            finetune,
            volume,
            looped,
        };
        let mut samples = vec![
            sample("hit", 64, None, -8),
            sample("wave a", 32, Some((0, 1024)), 0),
            sample("", 64, Some((256, 512)), 7),
        ];
        samples.resize(31, Sample::default()); // as in every file
        Module {
            title: "my  song!".to_string(),
            channels,
            orders: vec![0],
            patterns: vec![Pattern::new(all, channels)],
            samples,
        }
    }

    fn song(cells: &[(usize, usize, Cell)]) -> (Project, Report) {
        convert(&module(4, cells), "file").unwrap()
    }

    /// The first track's row, wherever it was put.
    fn row(p: &Project, at: usize) -> PhraseRow {
        let chain = &p.chains[p.song[0][0] as usize];
        p.phrases[chain.rows[at / PHRASE_STEPS].phrase as usize].rows[at % PHRASE_STEPS]
    }

    fn fx(row: PhraseRow) -> Vec<(FxCmd, u8)> {
        row.fx.iter().filter(|f| !f.is_empty()).map(|f| (f.cmd, f.val)).collect()
    }

    /// Everything the song does in its first `ticks`, at 125 BPM.
    fn play(p: &Project, ticks: usize) -> Vec<(usize, SeqEvent)> {
        let mut seq = Sequencer::new(SR);
        let (mut out, mut all) = (Vec::new(), Vec::new());
        seq.start_song(p, 0, &mut out);
        for tick in 0..ticks {
            all.extend(out.drain(..).map(|e| (tick, e)));
            seq.advance_frames(p, 960, &mut out);
        }
        all
    }

    fn notes(p: &Project, ticks: usize) -> Vec<(usize, usize, f32)> {
        play(p, ticks)
            .into_iter()
            .filter_map(|(at, e)| match e {
                SeqEvent::NoteOn { track, note, .. } => Some((at, track, note)),
                _ => None,
            })
            .collect()
    }

    /// Where the pitch and volume of the first track end up.
    fn state(p: &Project, ticks: usize) -> (f32, f32) {
        let (mut pitch, mut volume) = (0.0, 0.0);
        for (_, e) in play(p, ticks) {
            match e {
                SeqEvent::NoteOn { track: 0, note, instrument, .. } => {
                    (pitch, volume) = (note, p.instruments[instrument as usize].volume as f32 / 255.0);
                }
                SeqEvent::SetPitch { track: 0, note } => pitch = note,
                SeqEvent::SetVolume { track: 0, volume: v } => volume = v,
                _ => {}
            }
        }
        (pitch, volume)
    }

    #[test]
    fn samples_become_instruments_in_tune() {
        let (p, r) = song(&[(0, 0, c(428, 1, 0, 0)), (1, 0, c(214, 2, 0, 0)), (2, 1, c(856, 3, 0, 0)), (3, 0, c(453, 3, 0, 0))]);
        assert_eq!((r.name.as_str(), r.tracks, r.instruments), ("MY_SONG", 2, 3));
        assert_eq!([0, 1, 3].map(|i| row(&p, i).note), [60, 72, 59]);
        let i = &p.instruments;
        assert_eq!(p.samples[0].sample_rate, 8287);
        assert_eq!([&i[0], &i[1], &i[2]].map(|i| i.fine_tune), [-100, 0, 88]);
        assert_eq!([&i[0], &i[1], &i[2]].map(|i| i.volume), [255, 128, 255]);
        assert_eq!([&i[0], &i[1], &i[2]].map(|i| (i.loop_start, i.loop_end)), [(0, 0), (0, 1024), (256, 512)]);
        assert_eq!((i[0].play_mode, i[1].play_mode), (SamplePlayMode::Forward, SamplePlayMode::FwdLoop));
        assert_eq!((p.samples.len(), i[2].name.as_str()), (3, "SAMPLE 03"));
        // Tracks have the sides, so sample 3 is one instrument though it plays on both
        assert_eq!(p.mixer.track_pan[..3], [LEFT, RIGHT, 0x80]);
        assert!(i[..3].iter().all(|i| i.pan == 0x80));
    }

    #[test]
    fn speed_counts_from_its_own_row_on_every_track() {
        let (p, _) = song(&[
            (0, 0, c(428, 1, 0xF, 3)),
            (1, 1, c(428, 1, 0, 0)),
            (2, 1, c(214, 1, 0xF, 7)),
            (3, 0, c(214, 1, 0, 0)),
            (4, 1, c(428, 1, 0xF, 3)),
            (5, 0, c(428, 1, 0, 0)),
        ]);
        let got = notes(&p, 3 * 61 + 7 * 2 + 20);
        // Rows start at 0, 3, 6, 13, 20, 23, and the song comes round after 58 more of 3 ticks
        let round = 23 + 59 * 3;
        assert_eq!(
            got,
            [(0, 0, 60.0), (3, 1, 60.0), (6, 1, 72.0), (13, 0, 72.0), (20, 1, 60.0), (23, 0, 60.0),
             (round, 0, 60.0), (round + 3, 1, 60.0), (round + 6, 1, 72.0), (round + 13, 0, 72.0)]
        );
    }

    #[test]
    fn tempo_is_set_once_and_again_when_the_song_repeats() {
        let (p, r) = song(&[(0, 0, c(428, 1, 0xF, 0x90)), (8, 0, c(0, 0, 0xF, 0x21))]);
        assert_eq!(p.bpm, 144.0);
        assert_eq!(fx(row(&p, 0)), [(FxCmd::Tmp, 144)]);
        assert_eq!(fx(row(&p, 8)), [(FxCmd::Tmp, 40)]);
        assert_eq!(r.notes, [("TEMPOS BELOW 40, RAISED TO 40", 1)]);
        let (p, _) = song(&[(0, 0, c(428, 1, 0xF, 0x90))]);
        assert_eq!(fx(row(&p, 0)), []);
    }

    #[test]
    fn volumes_follow_the_module() {
        let (p, r) = song(&[
            (0, 0, c(428, 1, 0, 0)),
            (1, 0, c(428, 1, 0xC, 32)),
            (2, 0, c(428, 0, 0, 0)),   // no sample number, so the volume stays
            (3, 0, c(0, 0, 0xA, 0x02)), // 32 - 2 * 5 = 22
            (4, 0, c(0, 0, 0xE, 0xA4)),
            (5, 0, c(0, 0, 0xE, 0xB1)),
            (6, 0, c(0, 1, 0, 0)), // and a sample number brings it back
            (7, 0, c(0, 0, 0xA, 0x0F)),
            (8, 0, c(0, 0, 0, 0)),
        ]);
        let after = |rows: usize| (state(&p, rows * 6).1 * 64.0 * 4.0).round() / 4.0;
        for (rows, want) in [(1, 64.0), (2, 32.0), (3, 32.0), (4, 22.0), (5, 26.0), (6, 25.0), (7, 64.0), (9, 0.0)] {
            assert!((after(rows) - want).abs() <= 1.3, "after {rows} rows: {} not {want}", after(rows));
        }
        // The slides end up where the module does, so no `VOL` has to put them right
        assert_eq!(fx(row(&p, 4)), [(FxCmd::Vol, 104)]);
        assert_eq!(fx(row(&p, 7)), [(FxCmd::Vsl, 0x0F)]);
        assert_eq!(fx(row(&p, 8)), []);
        assert_eq!(r.notes, []);
        // The fastest one is silent on the same tick, not only by the next row
        for (tick, want) in [(1, 64.0 - 15.0), (3, 64.0 - 45.0), (5, 0.0)] {
            assert!((state(&p, 7 * 6 + tick + 1).1 * 64.0 - want).abs() < 0.3, "tick {tick}");
        }
    }

    #[test]
    fn slides_reach_the_same_pitch_and_remember_their_speed() {
        let (p, _) = song(&[
            (0, 0, c(428, 1, 0, 0)),
            (1, 0, c(0, 0, 0x1, 8)),     // 428 - 8 * 5 = 388
            (2, 0, c(0, 0, 0xE, 0x24)),  // 392
            (3, 0, c(214, 0, 0x3, 0x10)), // 312
            (4, 0, c(0, 0, 0x3, 0)),      // 232
            (5, 0, c(0, 0, 0x3, 0)),      // 214
            (6, 0, c(0, 0, 0x3, 0)),
        ]);
        for (rows, period) in [(2, 388.0), (3, 392.0), (4, 312.0), (5, 232.0), (6, 214.0), (7, 214.0)] {
            let (got, want) = (state(&p, rows * 6).0 as f64, semitones(period));
            assert!((got - want).abs() < 0.2, "after {rows} rows: {got} not {want}");
        }
        assert_eq!(state(&p, 42).0, 72.0);
        assert_eq!(notes(&p, 60).len(), 1, "a slide to a note doesn't start it");
    }

    #[test]
    fn notes_return_to_pitch_after_an_arpeggio_or_vibrato() {
        for effect in [c(0, 0, 0, 0x37), c(0, 0, 0x4, 0x8F), c(0, 0, 0x4, 0x8F)] {
            let (p, _) = song(&[(0, 0, c(428, 1, 0, 0)), (1, 0, effect), (2, 0, c(0, 0, effect.effect, effect.param))]);
            assert_ne!(play(&p, 18).iter().filter(|(_, e)| matches!(e, SeqEvent::SetPitch { .. })).count(), 0);
            assert_eq!(state(&p, 24).0, 60.0, "{effect:?}");
        }
        // Vibrato keeps its speed and depth
        let (p, _) = song(&[(0, 0, c(428, 1, 0x4, 0x8F)), (1, 0, c(0, 0, 0x4, 0)), (2, 0, c(0, 0, 0x6, 0x01))]);
        assert_eq!(fx(row(&p, 0)), fx(row(&p, 1)));
        assert_eq!(fx(row(&p, 2))[0], fx(row(&p, 0))[0]);
        assert_eq!(fx(row(&p, 2))[1], (FxCmd::Vsl, 1));
    }

    #[test]
    fn tremolo_remembers_its_speed_and_depth() {
        let (p, r) = song(&[
            (0, 0, c(0, 0, 0x7, 0x40)), // nothing to hear yet, but the speed is kept
            (1, 0, c(428, 1, 0xC, 32)),
            (2, 0, c(0, 0, 0x7, 0x06)),
            (3, 0, c(0, 0, 0x7, 0)),
            (4, 0, c(0, 0, 0x7, 0x80)),
        ]);
        assert_eq!([0, 2, 3, 4].map(|i| fx(row(&p, i))), [vec![], vec![(FxCmd::Trm, 0x46)], vec![(FxCmd::Trm, 0x46)], vec![(FxCmd::Trm, 0x86)]]);
        assert_eq!(fx(row(&p, 5)), [], "the volume comes back by itself");
        assert!((state(&p, 36).1 * 64.0 - 32.0).abs() < 0.3);
        assert_eq!(r.notes, []);
    }

    #[test]
    fn effects_that_shape_a_note_are_kept() {
        let (p, r) = song(&[
            (0, 0, c(428, 1, 0x9, 2)),
            (1, 0, c(428, 1, 0x9, 0)), // the same place again
            (2, 0, c(428, 1, 0x9, 9)), // past the end
            (3, 0, c(428, 1, 0xE, 0xD2)),
            (4, 0, c(428, 1, 0xE, 0xD6)), // too late to be heard
            (5, 0, c(428, 1, 0xE, 0x92)),
            (6, 0, c(428, 1, 0xE, 0xC4)),
            (7, 0, c(428, 1, 0x8, 0xFF)),
            (8, 0, c(428, 1, 0xE, 0x55)),
        ]);
        let want: [&[(FxCmd, u8)]; 9] = [
            &[(FxCmd::Ofs, 0x80)],
            &[(FxCmd::Ofs, 0x80)],
            &[(FxCmd::Kil, 0)],
            &[(FxCmd::Del, 2)],
            &[],
            &[(FxCmd::Ret, 2)],
            &[(FxCmd::Kil, 4)],
            &[(FxCmd::Pan, 0xFF)],
            &[(FxCmd::Pan, 0xFF)], // panning lasts, though a note clears it here
        ];
        for (i, want) in want.iter().enumerate() {
            assert_eq!(fx(row(&p, i)), *want, "row {i}");
        }
        assert_eq!(row(&p, 4).note, EMPTY_U8);
        assert_eq!(r.notes, [("FINETUNE CHANGES (E5X)", 1)]);
    }

    #[test]
    fn a_held_note_can_change_waveform() {
        let (p, r) = song(&[(0, 0, c(428, 2, 0, 0)), (1, 0, c(0, 3, 0, 0)), (2, 0, c(0, 3, 0, 0)), (3, 0, c(0, 1, 0, 0)), (4, 0, c(0, 4, 0, 0))]);
        assert_eq!((row(&p, 1).note, row(&p, 1).instrument), (60, 1 + row(&p, 0).instrument));
        assert_eq!(row(&p, 2), PhraseRow::default());
        assert_eq!(row(&p, 3).note, EMPTY_U8, "the plain one would play its start again");
        assert_eq!(r.notes, [("SAMPLE CHANGES WITHOUT A NOTE", 1)]);
    }

    #[test]
    fn only_channels_with_notes_need_a_track() {
        let all = |n: usize, skip: &[usize]| {
            let cells: Vec<_> = (0..n).filter(|c| !skip.contains(c)).map(|ch| (ch, ch, c(428, 1, 0, 0))).collect();
            // An effect alone can't be heard, but its timing still counts
            convert(&module(n, &[&cells[..], &[(9, n - 1, c(0, 0, 0xF, 3))]].concat()), "")
        };
        assert_eq!(all(8, &[]).unwrap().1.tracks, 8);
        assert_eq!(all(10, &[2, 9]).unwrap().1.tracks, 8);
        let (p, _) = all(10, &[2, 9]).unwrap();
        assert_eq!(notes(&p, 60).iter().map(|n| n.1).collect::<Vec<_>>(), (0..8).collect::<Vec<_>>());
        assert_eq!(all(9, &[]).unwrap_err().to_string(), "USES 9 CHANNELS, MAX IS 8");
        assert_eq!(all(4, &[0, 1, 2, 3]).unwrap_err(), ImportError::Silent);
    }

    #[test]
    fn names_are_one_word() {
        assert_eq!(song_name("  Space Debris (final)", "x"), "SPACE_DEBRIS_FIN");
        assert_eq!(song_name("***", "12th-warrior"), "12TH_WARRIOR");
        assert_eq!(song_name("", "\u{e9}"), "IMPORTED");
    }

    #[test]
    fn report_lines_fit_a_dialog() {
        let source = include_str!("convert.rs");
        for what in source.split("tally.add(\"").skip(1).map(|s| s.split('"').next().unwrap()) {
            assert!(what.len() <= 31, "{what}");
        }
    }

    #[test]
    fn random_modules_convert_and_never_leave_the_songs_limits() {
        let mut seed = 7u32;
        let mut rand = |n: usize| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as usize % n
        };
        let mut heard = 0;
        for _ in 0..400 {
            let mut m = module(4, &[]);
            let cells: Vec<Cell> = (0..64 * 4)
                .map(|_| match rand(3) {
                    0 => Cell::default(),
                    1 => c(rand(4096) as u16, rand(32) as u8, rand(16) as u8, rand(256) as u8),
                    _ => c(113 + rand(743) as u16, rand(4) as u8, rand(11) as u8, rand(256) as u8),
                })
                .collect();
            m.patterns = vec![Pattern::new(cells.clone(), 4), Pattern::new(cells, 4)];
            m.orders = vec![0, 1, 1];
            let Ok((p, _)) = convert(&m, "R") else { continue };
            heard += 1;
            for r in p.phrases.iter().flat_map(|ph| ph.rows) {
                assert!(r.note <= 127 || r.note == EMPTY_U8 && r.note != NOTE_OFF);
                assert!(r.instrument == EMPTY_U8 || (r.instrument as usize) < p.instruments.len());
            }
            for (_, e) in play(&p, 400) {
                if let SeqEvent::SetPitch { note, .. } = e {
                    assert!((0.0..=127.0).contains(&note));
                }
            }
        }
        assert!(heard > 200, "only {heard} converted");
    }
}
