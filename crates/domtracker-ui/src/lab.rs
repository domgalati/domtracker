//! The LAB screen: a zoomable waveform labelled with slices for `SLC` and offsets for `OFS`, the ones
//! the open phrase uses, and an editor for slices and how each one plays. The small waveforms on other screens are drawn here too, so they
//! always agree.

use domtracker_core::model::{
    Instrument, InstrumentKind, Jump, Project, SampleBuffer, SliceShape, MAX_SLICES, NOTE_OFF, PHRASE_STEPS,
};
use domtracker_core::slicer::{slice_hits, snap_to_zero};

use crate::framebuffer::{Color, Framebuffer, Theme, FB_W};
use crate::peaks::{Heard, Peaks};
use crate::state::{Screen, UiAction, UiState};

/// The closest zoom shows 1/256 of the sample.
const MAX_ZOOM: u8 = 8;

const SLICES_ARE_OFF: &str = "NO SLICES YET: CUT AT AN OFFSET, OR FIND HITS";

/// Hex digits in a slice's start, enough for over six minutes at 44.1 kHz.
const DIGITS: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LabRow {
    #[default]
    Slice,
    Start,
    Offset,
    Slices,
    Detect,
    // The second page: how the slice under the cursor plays
    Shape,
    End,
    Dir,
    Volume,
    Pitch,
    Fade,
}

impl LabRow {
    pub const ALL: [LabRow; 11] = [
        LabRow::Slice,
        LabRow::Start,
        LabRow::Offset,
        LabRow::Slices,
        LabRow::Detect,
        LabRow::Shape,
        LabRow::End,
        LabRow::Dir,
        LabRow::Volume,
        LabRow::Pitch,
        LabRow::Fade,
    ];
    const FIRST_PAGE: usize = 5;

    pub(crate) fn on_second_page(self) -> bool {
        self as usize >= Self::FIRST_PAGE
    }

    /// The rows shown along with this one.
    fn page(self) -> &'static [LabRow] {
        let (first, second) = Self::ALL.split_at(Self::FIRST_PAGE);
        if self.on_second_page() { second } else { first }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct LabState {
    /// Where the cursor is: an offset on the OFFSET row or while slices are off, or else a slice.
    pub at: Jump,
    /// Each step doubles the magnification.
    pub zoom: u8,
    pub row: LabRow,
    /// Which digit of the slice's start is being edited, from the left.
    pub digit: usize,
    /// How readily hits are found, 00 to FF.
    pub sensitivity: u8,
    /// On the OFFSET row, the slice the cursor was on before and the offset that gave. Going past
    /// without moving comes back to it, however close together the slices are.
    pub from_slice: Option<(u8, u8)>,
}

impl Default for LabState {
    fn default() -> Self {
        Self { at: Jump::Offset(0), zoom: 0, row: LabRow::Slice, digit: 3, sensitivity: 0x80, from_slice: None }
    }
}

/// An `OFS` or `SLC` in a phrase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Chop {
    pub row: usize,
    pub jump: Jump,
    /// On the row being edited.
    pub current: bool,
}

impl Chop {
    /// Slices and offsets are told apart by colour.
    fn color(self, t: &Theme) -> Color {
        match self.jump {
            Jump::Offset(_) => t.pink,
            Jump::Slice(_) => t.cyan,
        }
    }
}

/// Smallest power of two whose multiples are at least `min_px` apart.
fn spacing(px_per_ofs: f64, min_px: f64) -> usize {
    let mut step = 1;
    while (step as f64) * px_per_ofs < min_px && step < 256 {
        step *= 2;
    }
    step
}

/// Draws the part of a sample between two fractions of its length.
fn draw_wave(
    fb: &mut Framebuffer,
    heard: &Heard,
    (from, to): (f64, f64),
    (x, y, w, h): (usize, usize, usize, usize),
    t: &Theme,
) {
    let frames = heard.peaks.frames();
    if frames == 0 || w == 0 || h < 4 {
        return;
    }
    let mid = y + h / 2;
    let half = (h / 2 - 1) as f32;
    fb.fill_rect(x, mid, w, 1, t.faint);
    let frame_at = |col: usize| {
        ((from + (to - from) * col as f64 / w as f64) * frames as f64) as usize
    };
    for col in 0..w {
        let f0 = frame_at(col).min(frames - 1);
        let f1 = frame_at(col + 1).clamp(f0 + 1, frames);
        let amp = (heard.range(f0, f1).min(1.0) * half).round() as usize;
        fb.draw_line_v(x + col, mid - amp, mid + amp, t.accent);
    }
}

fn sample_of<'a>(project: &'a Project, inst: &Instrument) -> Option<&'a SampleBuffer> {
    if inst.kind != InstrumentKind::Sampler {
        return None;
    }
    project.samples.get(inst.sample_slot? as usize).filter(|s| s.frames() > 0)
}

/// The slice playing at `frame`, or without `sliced` the nearest offset.
fn nearest(inst: &Instrument, frames: usize, frame: f64, sliced: bool) -> Jump {
    let frames_f = frames.max(1) as f64;
    if !sliced || inst.slices == 0 {
        return Jump::Offset((frame / frames_f * 256.0).round().clamp(0.0, 255.0) as u8);
    }
    // Offsets are coarse, so one just short of a slice still means that slice
    let reach = frame + frames_f / 512.0;
    let starts = |i: &u8| inst.slice_frame(*i, frames).is_some_and(|f| f <= reach);
    Jump::Slice((0..inst.slices).rev().find(starts).unwrap_or(0))
}

/// Replaces the slices, along with how each one plays.
fn set_slices(inst: &mut Instrument, starts: Vec<u32>, shapes: Vec<SliceShape>) {
    inst.set_slice_starts(starts);
    inst.slice_shapes.clear();
    for (i, shape) in (0..inst.slices).zip(shapes) {
        inst.set_slice_shape(i, shape);
    }
}

impl UiState {
    /// Every jump in a phrase that moves `inst_id`, with or without a note.
    pub(crate) fn phrase_chops(
        &self,
        project: &Project,
        phrase_id: u8,
        inst_id: u8,
        cursor_row: Option<usize>,
    ) -> Vec<Chop> {
        let Some(phrase) = project.phrases.get(phrase_id as usize) else { return Vec::new() };
        (0..PHRASE_STEPS)
            .filter_map(|row| {
                let r = &phrase.rows[row];
                let jump = Jump::on_row(&r.fx)?;
                let here = self.resolve_phrase_instrument(project, phrase_id, row) == Some(inst_id);
                let current = cursor_row == Some(row);
                (here && r.note != NOTE_OFF).then_some(Chop { row, jump, current })
            })
            .collect()
    }

    /// Arriving on the LAB puts the cursor on the open phrase row's jump, if it has one.
    pub(crate) fn lab_enter(&mut self, project: &Project) {
        let chops = self.phrase_chops(project, self.phrase_id, self.inst_id, Some(self.phrase_row));
        if let Some(c) = chops.iter().find(|c| c.current) {
            self.lab.at = c.jump;
            self.lab.row = match c.jump {
                Jump::Offset(_) => LabRow::Offset,
                Jump::Slice(_) => LabRow::Slice,
            };
        } else if project.instruments[self.inst_id as usize].slices == 0
            && !matches!(self.lab.row, LabRow::Slices | LabRow::Detect)
        {
            self.lab.row = LabRow::Offset; // the other rows are about slices
        }
        self.lab_sync(project);
    }

    /// Keeps the cursor on an offset or a slice, whichever the row is about, in the same place.
    fn lab_sync(&mut self, project: &Project) {
        let inst = &project.instruments[self.inst_id as usize];
        let sliced = self.lab.row != LabRow::Offset && inst.slices > 0;
        let fits = match self.lab.at {
            Jump::Offset(_) => !sliced,
            Jump::Slice(i) => sliced && i < inst.slices,
        };
        let was = self.lab.at;
        if let (false, Some((slice, offset)), true) = (fits, self.lab.from_slice, sliced) {
            if was == Jump::Offset(offset) && slice < inst.slices {
                self.lab.at = Jump::Slice(slice);
                return;
            }
        }
        if !fits {
            let frames = sample_of(project, inst).map_or(256, |s| s.frames());
            let frame = inst.jump_frame(self.lab.at, frames).unwrap_or(0.0);
            self.lab.at = nearest(inst, frames, frame, sliced);
            if let (Jump::Slice(s), Jump::Offset(o)) = (was, self.lab.at) {
                self.lab.from_slice = Some((s, o));
            }
        }
    }

    /// Moves to another offset or slice, wrapping at the ends.
    fn lab_step(&mut self, delta: i32, project: &Project) {
        self.lab_sync(project);
        let slices = project.instruments[self.inst_id as usize].slices.max(1) as i32;
        self.lab.at = match self.lab.at {
            Jump::Offset(o) => Jump::Offset((o as i32 + delta).rem_euclid(256) as u8),
            Jump::Slice(i) => Jump::Slice((i as i32 + delta).rem_euclid(slices) as u8),
        };
    }

    /// Up and down choose a row. Left and right choose a digit of the start, or else move along.
    pub(crate) fn lab_move(&mut self, dx: i32, dy: i32, project: &Project) {
        let row = (self.lab.row as i32 + dy).clamp(0, LabRow::ALL.len() as i32 - 1);
        self.lab.row = LabRow::ALL[row as usize];
        if self.lab.row == LabRow::Start && dx != 0 {
            self.lab.digit = (self.lab.digit as i32 + dx).clamp(0, DIGITS as i32 - 1) as usize;
        } else {
            self.lab_step(dx, project);
        }
    }

    /// Opt with up or down zooms. With left or right it finds the next loaded sampler, or on the
    /// START row the next slice.
    pub(crate) fn lab_quick_nav(&mut self, dx: i32, dy: i32, project: &Project) {
        self.lab.zoom = (self.lab.zoom as i32 - dy).clamp(0, MAX_ZOOM as i32) as u8;
        if dx == 0 {
            return;
        }
        if self.lab.row == LabRow::Start {
            self.lab_step(dx, project);
            return;
        }
        let n = project.instruments.len() as i32;
        let next = (1..=n)
            .map(|i| (self.inst_id as i32 + dx * i).rem_euclid(n))
            .find(|&i| sample_of(project, &project.instruments[i as usize]).is_some());
        if let Some(i) = next {
            self.inst_id = i as u8;
            self.lab.from_slice = None;
            self.lab_sync(project);
        }
    }

    /// Hears the sample from the cursor at its original pitch.
    pub(crate) fn lab_hear(&self, project: &Project) -> UiAction {
        UiAction::Audition {
            track: self.song_track,
            instrument: self.inst_id,
            note: project.instruments[self.inst_id as usize].base_note,
            jump: Some(self.lab.at),
        }
    }

    /// Applies `edit` to the open sampler, then puts the cursor on whatever now covers the frame it
    /// was on. Returns false if there is no sample.
    fn lab_reslice(
        &mut self,
        project: &mut Project,
        edit: impl FnOnce(&mut Instrument, &SampleBuffer),
    ) -> bool {
        let id = self.inst_id as usize;
        let Some(sample) = sample_of(project, &project.instruments[id]).cloned() else {
            return false;
        };
        let (inst, frames) = (&mut project.instruments[id], sample.frames());
        let at = inst.jump_frame(self.lab.at, frames).unwrap_or(0.0);
        inst.reslice(frames, |inst| edit(inst, &sample));
        self.lab.from_slice = None;
        self.lab.at = nearest(inst, frames, at, self.lab.row != LabRow::Offset);
        true
    }

    /// Edit with the D-pad changes the row under the cursor.
    pub(crate) fn lab_adjust(&mut self, project: &mut Project, sign: i32, coarse: bool) -> UiAction {
        let id = self.inst_id as usize;
        let slices = project.instruments[id].slices as i32;
        match self.lab.row {
            LabRow::Offset => self.lab_step(if coarse { sign * 16 } else { sign }, project),
            LabRow::Slice | LabRow::Shape if slices == 0 => self.set_status(SLICES_ARE_OFF),
            LabRow::End | LabRow::Dir | LabRow::Volume | LabRow::Pitch | LabRow::Fade => {
                return self.lab_shape(project, sign, coarse);
            }
            LabRow::Slice | LabRow::Shape => self.lab_step(if coarse { sign * 4 } else { sign }, project),
            LabRow::Start => return self.lab_nudge(project, sign),
            LabRow::Slices => {
                let n = (slices + if coarse { sign * 8 } else { sign }).clamp(0, MAX_SLICES as i32);
                if self.lab_reslice(project, |inst, _| inst.set_equal_slices(n as usize)) {
                    self.set_status(match n {
                        0 => "SLICES OFF".to_string(),
                        _ => format!("{n} EQUAL SLICES"),
                    });
                }
            }
            LabRow::Detect => {
                let step = if coarse { sign * 16 } else { sign };
                self.lab.sensitivity = (self.lab.sensitivity as i32 + step).clamp(0, 255) as u8;
                self.lab_find_hits(project);
            }
        }
        UiAction::None
    }

    /// Changes how the slice under the cursor plays, and plays it.
    fn lab_shape(&mut self, project: &mut Project, sign: i32, coarse: bool) -> UiAction {
        let Some((_, _, i)) = self.lab_slice(project) else { return UiAction::None };
        let inst = &mut project.instruments[self.inst_id as usize];
        let mut s = inst.slice_shape(i as u8);
        let step = |big: i32| if coarse { sign * big } else { sign };
        let moved = |v: i8, by: i32, max: i8| (v as i32 + by).clamp(-(max as i32), max as i32) as i8;
        match self.lab.row {
            LabRow::End if s.reverse || s.fade > 0 => {
                self.set_status(if s.reverse { "REVERSED SLICES ALWAYS STOP" } else { "FADED OUT, SO IT STOPS" });
                return UiAction::None;
            }
            LabRow::End => s.stop = sign > 0,
            LabRow::Dir => s.reverse = sign > 0,
            LabRow::Volume => s.volume = (s.volume as i32 + step(16)).clamp(0, 255) as u8,
            LabRow::Pitch => s.pitch = moved(s.pitch, step(12), SliceShape::MAX_PITCH),
            LabRow::Fade => s.fade = moved(s.fade, step(16), SliceShape::MAX_FADE),
            _ => {}
        }
        inst.set_slice_shape(i as u8, s);
        self.lab_hear(project)
    }

    /// Puts the setting under the cursor back, or on the second page's SLICE row, all of them.
    fn lab_unshape(&mut self, project: &mut Project) {
        let Some((_, _, i)) = self.lab_slice(project) else { return };
        let inst = &mut project.instruments[self.inst_id as usize];
        let (mut s, plain) = (inst.slice_shape(i as u8), SliceShape::default());
        match self.lab.row {
            LabRow::End => s.stop = plain.stop,
            LabRow::Dir => s.reverse = plain.reverse,
            LabRow::Volume => s.volume = plain.volume,
            LabRow::Pitch => s.pitch = plain.pitch,
            LabRow::Fade => s.fade = plain.fade,
            _ => s = plain,
        }
        inst.set_slice_shape(i as u8, s);
        if self.lab.row == LabRow::Shape {
            self.set_status(format!("SLICE {i:02X} PLAYS AS RECORDED"));
        }
    }

    /// Puts a slice on every drum hit.
    pub(crate) fn lab_find_hits(&mut self, project: &mut Project) {
        let sensitivity = self.lab.sensitivity as f32 / 255.0;
        let mut found = 0;
        self.lab_reslice(project, |inst, sample| {
            let starts = slice_hits(sample, sensitivity);
            found = starts.len();
            inst.set_slice_starts(starts);
        });
        self.set_status(match found {
            0 => "NO SAMPLE TO SLICE".to_string(),
            n if n > MAX_SLICES => format!("FOUND {n} HITS, KEPT THE FIRST {MAX_SLICES}"),
            n => format!("{n} SLICES AT SENS {:02X}", self.lab.sensitivity),
        });
    }

    /// The open sample's slice starts, worked out if they are still equal, and its length.
    fn lab_starts(&self, project: &Project) -> Option<(Vec<u32>, usize)> {
        let inst = &project.instruments[self.inst_id as usize];
        let frames = sample_of(project, inst)?.frames();
        let starts = (0..inst.slices).filter_map(|i| inst.slice_frame(i, frames));
        Some((starts.map(|f| f as u32).collect(), frames))
    }

    /// As `lab_starts`, with the slice under the cursor. `None`, with a hint, if slices are off.
    fn lab_slice(&mut self, project: &Project) -> Option<(Vec<u32>, usize, usize)> {
        let (starts, frames) = self.lab_starts(project)?;
        match self.lab.at {
            Jump::Slice(i) if (i as usize) < starts.len() => Some((starts, frames, i as usize)),
            _ => {
                self.set_status(SLICES_ARE_OFF);
                None
            }
        }
    }

    /// Changes one digit of the slice's start, carrying into the others. Slices stay in order.
    fn lab_nudge(&mut self, project: &mut Project, sign: i32) -> UiAction {
        let Some((mut starts, frames, i)) = self.lab_slice(project) else { return UiAction::None };
        let place = 16i64.pow((DIGITS - 1 - self.lab.digit) as u32);
        let to = starts[i] as i64 + sign as i64 * place;
        let low = if i > 0 { starts[i - 1] as i64 + 1 } else { 0 };
        let high = starts.get(i + 1).map_or(frames as i64, |&s| s as i64) - 1;
        if to < low || to > high {
            self.set_status(match (to < low, i == 0, i + 1 == starts.len()) {
                (true, true, _) => "THAT IS BEFORE THE START OF THE SAMPLE",
                (false, _, true) => "THAT IS PAST THE END OF THE SAMPLE",
                _ => "ANOTHER SLICE IS IN THE WAY",
            });
            return UiAction::None;
        }
        starts[i] = to as u32;
        project.instruments[self.inst_id as usize].set_slice_starts(starts);
        self.lab_hear(project)
    }

    /// On the OFFSET row, starts a slice at the cursor. Otherwise cuts the cursor's slice in half and
    /// moves to the new one.
    pub(crate) fn lab_split(&mut self, project: &mut Project) -> UiAction {
        if self.lab.row.on_second_page() {
            return UiAction::None;
        }
        let id = self.inst_id as usize;
        let Some(sample) = sample_of(project, &project.instruments[id]).cloned() else {
            return UiAction::None;
        };
        let snap = |frame: u32| snap_to_zero(&sample, frame as usize) as u32;
        let (mut starts, new) = if self.lab.row == LabRow::Offset {
            let (mut starts, frames) = self.lab_starts(project).unwrap_or_default();
            if starts.is_empty() {
                starts.push(0);
            }
            let here = project.instruments[id].jump_frame(self.lab.at, frames).unwrap_or(0.0);
            (starts, snap(here as u32))
        } else {
            let Some((starts, frames, i)) = self.lab_slice(project) else { return UiAction::None };
            let (from, end) = (starts[i], starts.get(i + 1).map_or(frames as u32, |&s| s));
            let middle = from + (end - from) / 2;
            let snapped = snap(middle);
            (starts, if snapped > from && snapped < end { snapped } else { middle })
        };
        let Err(i) = starts.binary_search(&new) else {
            self.set_status("A SLICE ALREADY STARTS HERE");
            return UiAction::None;
        };
        if starts.len() >= MAX_SLICES {
            self.set_status("NO MORE SLICES FIT");
            return UiAction::None;
        }
        // Both halves play as the whole did
        let inst = &mut project.instruments[id];
        let mut shapes: Vec<_> = (0..starts.len() as u8).map(|s| inst.slice_shape(s)).collect();
        shapes.insert(i, i.checked_sub(1).map(|before| shapes[before]).unwrap_or_default());
        starts.insert(i, new);
        set_slices(inst, starts, shapes);
        self.lab.from_slice = None;
        if self.lab.row != LabRow::Offset {
            self.lab.at = Jump::Slice(i as u8);
        }
        self.set_status(format!("NEW SLICE {i:02X}, LATER ONES MOVE UP"));
        self.lab_hear(project)
    }

    /// Opt with Edit joins a slice to the one before, or on the SLICES row turns slices off.
    pub(crate) fn lab_clear(&mut self, project: &mut Project) {
        match self.lab.row {
            LabRow::Detect => {}
            LabRow::Slices => {
                if self.lab_reslice(project, |inst, _| inst.set_equal_slices(0)) {
                    self.set_status("SLICES OFF");
                }
            }
            LabRow::Offset => self.set_status("GO UP TO SLICE TO REMOVE ONE"),
            row if row.on_second_page() => self.lab_unshape(project),
            _ => {
                let Some((mut starts, _, i)) = self.lab_slice(project) else { return };
                if starts.len() == 1 {
                    self.set_status("THAT IS THE ONLY SLICE");
                    return;
                }
                let inst = &mut project.instruments[self.inst_id as usize];
                let mut shapes: Vec<_> = (0..starts.len() as u8).map(|s| inst.slice_shape(s)).collect();
                starts.remove(i);
                shapes.remove(i);
                self.lab.at = Jump::Slice(i.min(starts.len() - 1) as u8);
                set_slices(inst, starts, shapes);
                self.set_status(format!("REMOVED SLICE {i:02X}, LATER ONES MOVE DOWN"));
            }
        }
    }

    pub(crate) fn lab_help(&self, project: &Project) -> &'static str {
        let sliced = project.instruments[self.inst_id as usize].slices > 0;
        match self.lab.row {
            LabRow::Offset => "{S}+{E}:CUT  {E}+{D}:JUMP  {A}:HEAR  {O}+↑↓:ZOOM",
            LabRow::Slice | LabRow::Start if !sliced => "↓:CUT AT AN OFFSET OR FIND HITS  {A}:HEAR",
            row if row.on_second_page() && !sliced => "↑:FIND HITS OR CUT AT AN OFFSET  {A}:HEAR",
            LabRow::Slice => "{S}+{E}:SPLIT  {O}+{E}:REMOVE  {A}:HEAR  {O}+↑↓:ZOOM",
            LabRow::Start => "←→:DIGIT  {E}+↑↓:CHANGE  {O}+←→:SLICE  {A}:HEAR",
            LabRow::Slices => "{E}+{D}:EQUAL SLICES  {O}+{E}:OFF",
            LabRow::Detect => "{E}:FIND HITS  {E}+{D}:SENSITIVITY",
            LabRow::Shape => "←→:SLICE  {O}+{E}:RESET ALL  {A}:HEAR  {O}+↑↓:ZOOM",
            _ => "{E}+{D}:CHANGE  ←→:SLICE  {O}+{E}:RESET  {A}:HEAR",
        }
    }

    /// The frame under the cursor.
    fn lab_frame(&self, inst: &Instrument, frames: usize) -> f64 {
        inst.jump_frame(self.lab.at, frames).unwrap_or(0.0)
    }

    /// The part of the sample in view, as fractions of its length. It follows the cursor.
    pub(crate) fn lab_window(&self, inst: &Instrument, frames: usize) -> (f64, f64) {
        let width = 1.0 / f64::from(1u32 << self.lab.zoom.min(MAX_ZOOM));
        let from = (self.lab_frame(inst, frames) / frames.max(1) as f64 - width / 2.0).clamp(0.0, 1.0 - width);
        (from, from + width)
    }

    /// The small waveform on PHRASE, CHAIN and INST: slices, offset ticks, and the chops in use.
    pub(crate) fn draw_sample_wave(
        &self,
        fb: &mut Framebuffer,
        sample: &SampleBuffer,
        inst: &Instrument,
        chops: &[Chop],
        (x, y, w, h): (usize, usize, usize, usize),
        t: &Theme,
    ) {
        fb.fill_rect(x, y, w, h, t.bg);
        fb.draw_rect_outline(x, y, w, h, t.border);
        if sample.frames() == 0 || w < 4 || h < 6 {
            return;
        }
        let iw = w - 2;
        let mut peaks = self.peaks.borrow_mut();
        let heard = Heard::new(Peaks::of(&mut peaks, sample), inst);
        draw_wave(fb, &heard, (0.0, 1.0), (x + 1, y + 1, iw, h - 2), t);
        let at = |jump: Jump| {
            let frames = sample.frames();
            let frame = inst.jump_frame(jump, frames)?;
            Some(x + 1 + ((frame / frames as f64 * iw as f64) as usize).min(iw - 1))
        };
        for ofs in (0x10..=0xF0u8).step_by(0x10) {
            let len = if ofs % 0x40 == 0 { 5 } else { 2 };
            if let Some(cx) = at(Jump::Offset(ofs)) {
                fb.fill_rect(cx, y + h - 1 - len, 1, len, t.dim);
            }
        }
        // Slices are left out where they are too close to tell apart, but never moved
        let mut last = x;
        for cx in (0..inst.slices).filter_map(|i| at(Jump::Slice(i))) {
            if cx >= last + 3 {
                fb.blend_line_v(cx, y + 1, y + h - 2, t.red, 145);
                last = cx;
            }
        }
        // Loop points, on the frames that play first and last
        if crate::loops::loops(inst) && inst.has_loop_points() {
            let (start, end) = inst.loop_range(sample.frames());
            for frame in [start, end - 1] {
                let cx = x + 1 + (frame * iw / sample.frames()).min(iw - 1);
                fb.draw_line_v(cx, y + 1, y + h - 2, t.green);
            }
        }
        // The current row goes last, on top
        for pass in [false, true] {
            for c in chops.iter().filter(|c| c.current == pass) {
                let col = if c.current { t.fg } else { c.color(t) };
                if let Some(cx) = at(c.jump) {
                    fb.draw_line_v(cx, y + 1, y + h - 2, col);
                }
            }
        }
    }

    pub(crate) fn render_lab(&self, fb: &mut Framebuffer, project: &Project, t: &Theme) {
        const X: usize = 7;
        const W: usize = FB_W - 2 * X;
        const WAVE_Y: usize = 72;
        const WAVE_H: usize = 78;

        let inst = &project.instruments[self.inst_id as usize];
        let is_sampler = inst.kind == InstrumentKind::Sampler;
        let name = if is_sampler { &inst.sample_name } else { &inst.name };
        let title = format!("I{:02X}  {name}", self.inst_id);
        fb.draw_str_px(X, 26, &title.chars().take(34).collect::<String>(), t.cyan, None);
        fb.fill_rect(X, 36, W, 1, t.border);

        let Some(sample) = sample_of(project, inst) else {
            let (what, how) = if inst.missing_sample().is_some() {
                ("ITS WAV IS MISSING", "FIND IT FROM THE SAMPLE ROW ON INST")
            } else if is_sampler {
                ("NO WAV LOADED", "LOAD ONE FROM THE SAMPLE ROW ON INST")
            } else {
                ("NOT A SAMPLER INSTRUMENT", "{O}+←→ FINDS THE NEXT ONE WITH A SAMPLE")
            };
            fb.draw_str_px(X, 60, what, t.fg, None);
            fb.draw_str_px(X, 74, &self.hint(how), t.dim, None);
            return;
        };

        let frames = sample.frames();
        let rate = sample.sample_rate.max(1) as f64;
        let len = format!("{:.2}S  {}X", frames as f64 / rate, 1u32 << self.lab.zoom);
        fb.draw_str_px(X + W - len.len() * 6, 26, &len, t.dim, None);

        // Overview, with the part in view boxed
        let (from, to) = self.lab_window(inst, frames);
        let mut peaks = self.peaks.borrow_mut();
        let heard = Heard::new(Peaks::of(&mut peaks, sample), inst);
        draw_wave(fb, &heard, (0.0, 1.0), (X, 40, W, 14), t);
        let (bx0, bx1) = ((from * W as f64) as usize, (to * W as f64) as usize);
        fb.blend_rect(X, 40, bx0, 14, t.bg, 170);
        fb.blend_rect(X + bx1, 40, W - bx1, 14, t.bg, 170);
        fb.draw_rect_outline(X + bx0, 39, bx1 - bx0, 16, t.border_hi);

        // The wave itself
        fb.fill_rect(X, WAVE_Y, W, WAVE_H, t.bg);
        fb.draw_rect_outline(X, WAVE_Y, W, WAVE_H, t.border);
        let (ix, iw) = (X + 1, W - 2);
        // On the second page, the slice it's about
        let slice = match self.lab.at {
            Jump::Slice(i) if self.lab.row.on_second_page() => Some(i),
            _ => None,
        };
        if let Some((start, end)) = slice.and_then(|i| inst.slice_frame(i, frames).zip(inst.slice_end(i, frames))) {
            let x = |f: f64| ix + (((f / frames as f64 - from) / (to - from)).clamp(0.0, 1.0) * iw as f64) as usize;
            fb.blend_rect(x(start), WAVE_Y + 1, x(end) - x(start), WAVE_H - 2, t.accent, 33);
        }
        draw_wave(fb, &heard, (from, to), (ix, WAVE_Y + 1, iw, WAVE_H - 2), t);
        let at = |jump: Jump| {
            let pos = (inst.jump_frame(jump, frames)? / frames as f64 - from) / (to - from);
            (0.0..1.0).contains(&pos).then(|| ix + (pos * iw as f64) as usize)
        };
        let cursor_x = at(self.lab.at);
        let on_slice = matches!(self.lab.at, Jump::Slice(_));
        let label_x = |cx: usize| cx.saturating_sub(5).clamp(X, X + W - 11);
        // Labels make way for the cursor's own, and for each other
        let clear = |cx: usize, other: Option<usize>| {
            other.is_none_or(|o| label_x(o).abs_diff(label_x(cx)) >= 14)
        };
        let (top, bottom) = (WAVE_Y + 1, WAVE_Y + WAVE_H - 2);
        const SLICE_Y: usize = WAVE_Y - 13;
        const OFFSET_Y: usize = WAVE_Y + WAVE_H + 5;

        // Offsets along the bottom: a tick for each that fits, and labels as often as they fit
        let px = iw as f64 / (to - from) / 256.0;
        let (tick, label) = (spacing(px, 3.0), spacing(px, 16.0));
        for ofs in (0..256).step_by(tick) {
            let Some(cx) = at(Jump::Offset(ofs as u8)) else { continue };
            let major = ofs % label == 0;
            let (len, col) = if major { (4, t.fg) } else { (2, t.dim) };
            fb.fill_rect(cx, WAVE_Y + WAVE_H, 1, len, col);
            if major && (on_slice || clear(cx, cursor_x)) {
                fb.draw_str_px(label_x(cx), OFFSET_Y, &format!("{ofs:02X}"), t.dim, None);
            }
            if major && inst.slices == 0 {
                fb.blend_line_v(cx, top, bottom, t.border_hi, 110);
            }
        }

        // Slices along the top, with a mark in the corner of each that stops at its end
        let mut last_label = None;
        for i in 0..inst.slices {
            let shape = inst.slice_shape(i);
            if let Some(end) = inst.slice_end(i, frames).filter(|_| shape.stops()) {
                let pos = (end / frames as f64 - from) / (to - from);
                if pos > 0.0 && pos <= 1.0 {
                    let cx = ix + (pos * iw as f64) as usize;
                    fb.fill_rect(cx.saturating_sub(4).max(ix), bottom - 3, 3, 3, t.orange);
                }
            }
            let Some(cx) = at(Jump::Slice(i)) else { continue };
            fb.fill_rect(cx, WAVE_Y - 4, 1, 4, t.red);
            fb.blend_line_v(cx, top, bottom, t.red, 110);
            if (!on_slice || clear(cx, cursor_x)) && clear(cx, last_label) {
                fb.draw_str_px(label_x(cx), SLICE_Y, &format!("{i:02X}"), if shape == SliceShape::default() { t.fg } else { t.orange }, None);
                last_label = Some(cx);
            }
        }

        // The open phrase's jumps, marked at the edge their labels are on
        let chops = self.phrase_chops(project, self.phrase_id, self.inst_id, None);
        for c in &chops {
            let Some(cx) = at(c.jump) else { continue };
            fb.draw_line_v(cx, top, bottom, c.color(t));
            let my = if matches!(c.jump, Jump::Slice(_)) { top } else { bottom - 2 };
            fb.fill_rect(cx.saturating_sub(1).max(ix), my, 3, 3, c.color(t));
        }

        // Cursor
        if let Some(cx) = cursor_x {
            fb.draw_line_v(cx, top, bottom, t.fg);
            let (ly, n) = match self.lab.at {
                Jump::Offset(o) => (OFFSET_Y, o),
                Jump::Slice(i) => (SLICE_Y, i),
            };
            fb.draw_str_px(label_x(cx), ly, &format!("{n:02X}"), t.on_accent, Some(t.accent));
        }

        // The controls, with what the cursor is on beside them
        const ROWS_Y: usize = 166;
        const VALUE_X: usize = X + 54;
        const NOTE_X: usize = X + 114;
        let sliced = inst.slices > 0;
        let frame = self.lab_frame(inst, frames);
        let steps: Vec<String> = chops
            .iter()
            .filter(|c| inst.jump_frame(c.jump, frames) == Some(frame))
            .map(|c| format!("{:X}", c.row))
            .collect();
        let used = match (chops.is_empty(), steps.is_empty()) {
            (true, _) => format!("PHRASE {:02X} HAS NO JUMPS", self.phrase_id),
            (_, true) => format!("NOT IN PHRASE {:02X}", self.phrase_id),
            _ => format!("PHRASE {:02X} STEP {}", self.phrase_id, steps.join(" ")),
        };
        // The row the cursor isn't on shows the nearest value of its own kind
        let shown = |slices: bool| match nearest(inst, frames, frame, slices) {
            _ if slices == on_slice => self.lab.at,
            other => other,
        };
        let page = self.lab.row.page();
        if !self.lab.row.on_second_page() {
            fb.draw_str_px(X, ROWS_Y + page.len() * 10, "↓ SLICE SETTINGS", t.faint, None);
        }
        for (i, &row) in page.iter().enumerate() {
            let y = ROWS_Y + i * 10;
            let is_cur = row == self.lab.row;
            if is_cur {
                fb.blend_rect(X - 2, y - 1, W + 4, 9, t.accent, 38);
            }
            let note_for = |slices: bool| if slices == on_slice { used.clone() } else { String::new() };
            let (label, value, note) = match row {
                LabRow::Offset => match shown(false) {
                    Jump::Offset(o) | Jump::Slice(o) => {
                        let used = !on_slice && !steps.is_empty();
                        let note = if used { note_for(false) } else { self.hint("{S}+{E}:CUT HERE") };
                        ("OFFSET", format!("{o:02X}"), note)
                    }
                },
                LabRow::Slice if !sliced => ("SLICE", "--".to_string(), String::new()),
                LabRow::Slice => match shown(true) {
                    Jump::Offset(i) | Jump::Slice(i) => ("SLICE", format!("{i:02X}"), note_for(true)),
                },
                LabRow::Start => {
                    ("START", format!("{:06X}", frame as usize), format!("{:.3}S", frame / rate))
                }
                LabRow::Slices => {
                    let how = match (sliced, inst.slice_starts.is_empty()) {
                        (false, _) => "",
                        (_, true) => "EQUAL",
                        _ => "CUSTOM",
                    };
                    let n = if sliced { inst.slices.to_string() } else { "OFF".to_string() };
                    ("SLICES", n, how.to_string())
                }
                LabRow::Detect => (
                    "SENS",
                    format!("{:02X}", self.lab.sensitivity),
                    self.hint("{E}:SLICE AT THE HITS"),
                ),
                _ => self.shape_row(row, inst),
            };
            fb.draw_str_px(X, y, label, if is_cur { t.fg } else { t.dim }, None);
            let used_row = if on_slice { LabRow::Slice } else { LabRow::Offset };
            let on_note = row == used_row && !steps.is_empty();
            let note_col = match (on_note, on_slice) {
                (false, _) => t.dim,
                (_, true) => t.cyan,
                _ => t.pink,
            };
            fb.draw_str_px(NOTE_X, y, &note, note_col, None);
            if row == LabRow::Start && is_cur && sliced {
                // One digit at a time
                for (d, ch) in value.chars().enumerate() {
                    let cur = d == self.lab.digit;
                    let (fg, bg) = if cur { (t.on_accent, Some(t.accent)) } else { (t.fg, None) };
                    fb.draw_str_px(VALUE_X + d * 6, y, ch.encode_utf8(&mut [0; 4]), fg, bg);
                }
            } else if is_cur && row != LabRow::Start {
                fb.draw_str_px(VALUE_X, y, &value, t.on_accent, Some(t.accent));
            } else {
                let other = matches!(row, LabRow::Offset) == on_slice
                    && matches!(row, LabRow::Offset | LabRow::Slice);
                let shape = slice.map(|i| inst.slice_shape(i)).unwrap_or_default();
                let plain = SliceShape::default();
                let changed = match row {
                    LabRow::End => shape.stops(),
                    LabRow::Dir => shape.reverse,
                    LabRow::Volume => shape.volume != plain.volume,
                    LabRow::Pitch => shape.pitch != plain.pitch,
                    LabRow::Fade => shape.fade != plain.fade,
                    _ => false,
                };
                let col = if other { t.dim } else if changed { t.orange } else { t.fg };
                fb.draw_str_px(VALUE_X, y, &value, col, None);
            }
        }
    }

    /// The name, value and meaning of a row on the second page.
    fn shape_row(&self, row: LabRow, inst: &Instrument) -> (&'static str, String, String) {
        let label = match row {
            LabRow::End => "END",
            LabRow::Dir => "DIR",
            LabRow::Volume => "VOL",
            LabRow::Pitch => "PITCH",
            LabRow::Fade => "FADE",
            _ => "SLICE",
        };
        let Jump::Slice(i) = self.lab.at else {
            return (label, "--".to_string(), String::new());
        };
        let s = inst.slice_shape(i);
        let percent = |v: f32| format!("{:.0}%", v * 100.0);
        let (value, note) = match row {
            LabRow::End => {
                let note = match (s.reverse, s.fade > 0, s.stop) {
                    (true, ..) => "REVERSED, SO IT STOPS".to_string(),
                    (_, true, _) => "FADES OUT, SO IT STOPS".to_string(),
                    (.., true) => "STOPS AT THE END OF THE SLICE".to_string(),
                    _ if i + 1 == inst.slices => "PLAYS TO THE END".to_string(),
                    _ => format!("PLAYS ON INTO {:02X}", i + 1),
                };
                (if s.stops() { "STOP" } else { "NEXT" }.to_string(), note)
            }
            LabRow::Dir if s.reverse => ("REV".to_string(), "BACKWARDS".to_string()),
            LabRow::Dir => ("FWD".to_string(), "FORWARDS".to_string()),
            LabRow::Volume if s.volume == 0 => ("00".to_string(), "MUTED".to_string()),
            LabRow::Volume => (format!("{:02X}", s.volume), percent(s.volume as f32 / 128.0)),
            LabRow::Pitch => {
                let n = s.pitch.unsigned_abs();
                let note = match s.pitch {
                    0 => "AS RECORDED".to_string(),
                    p => format!("{n} SEMITONE{} {}", if n == 1 { "" } else { "S" }, if p > 0 { "UP" } else { "DOWN" }),
                };
                (format!("{}{n:02}", if s.pitch < 0 { '-' } else { '+' }), note)
            }
            LabRow::Fade if s.fade == 0 => ("OFF".to_string(), String::new()),
            LabRow::Fade => {
                let n = s.fade.unsigned_abs();
                let (way, part) = if s.fade > 0 { ("OUT", "LAST") } else { ("IN", "FIRST") };
                let over = percent(n as f32 / SliceShape::MAX_FADE as f32);
                (format!("{way} {n:02X}"), format!("OVER THE {part} {over}"))
            }
            _ => {
                let own = s != SliceShape::default();
                (format!("{i:02X}"), if own { "HAS ITS OWN SETTINGS" } else { "PLAYS AS RECORDED" }.to_string())
            }
        };
        (label, value, note)
    }

    pub(crate) fn lab_open(&self) -> bool {
        self.screen == Screen::Lab
    }
}

#[cfg(test)]
mod tests {
    use domtracker_core::fx::{FxCmd, FxSlot};
    use domtracker_core::io::create_demo_project;

    use super::*;
    use crate::state::{Button, UiAction};

    fn lab() -> (Project, UiState) {
        let mut p = create_demo_project(44100);
        p.instruments[3].slices = 0;
        let mut ui = UiState { screen: Screen::Lab, inst_id: 3, phrase_id: 5, ..Default::default() };
        ui.lab.row = LabRow::Offset;
        (p, ui)
    }

    fn tap(ui: &mut UiState, p: &mut Project, btns: &[Button]) -> UiAction {
        let mut action = UiAction::None;
        for &b in btns {
            action = ui.set_button(b, true, p);
        }
        for &b in btns {
            ui.set_button(b, false, p);
        }
        action
    }

    fn starts(p: &Project) -> Vec<u32> {
        p.instruments[3].slice_starts.clone()
    }

    #[test]
    fn browsing_moves_zooms_and_plays_without_editing() {
        let (mut p, mut ui) = lab();
        tap(&mut ui, &mut p, &[Button::Edit, Button::Up]);
        tap(&mut ui, &mut p, &[Button::Right]);
        assert_eq!(ui.lab.at, Jump::Offset(0x11));
        for _ in 0..12 {
            tap(&mut ui, &mut p, &[Button::Opt, Button::Up]);
        }
        assert_eq!(ui.lab.zoom, MAX_ZOOM);
        let heard = tap(&mut ui, &mut p, &[Button::Alt]);
        assert!(matches!(heard, UiAction::Audition { instrument: 3, jump: Some(Jump::Offset(0x11)), .. }));
        // With slices off there is nothing to split, remove or move
        for row in [LabRow::Slice, LabRow::Start] {
            ui.lab.row = row;
            for btn in [Button::Shift, Button::Opt] {
                tap(&mut ui, &mut p, &[btn, Button::Edit]);
            }
            tap(&mut ui, &mut p, &[Button::Edit, Button::Up]);
        }
        assert!(p.instruments[3].slices == 0 && !ui.dirty);
    }

    #[test]
    fn finding_hits_is_one_undo_step_and_follows_the_sensitivity() {
        let (mut p, mut ui) = lab();
        ui.lab.row = LabRow::Detect;
        ui.set_button(Button::Edit, true, &mut p);
        // The demo break has twelve clear hits
        assert_eq!((p.instruments[3].slices, starts(&p).len()), (12, 12));
        for _ in 0..16 {
            ui.set_button(Button::Down, true, &mut p);
        }
        assert_eq!((ui.lab.sensitivity, starts(&p).len()), (0, 12));
        ui.set_button(Button::Edit, false, &mut p);
        tap(&mut ui, &mut p, &[Button::Alt, Button::Edit]);
        assert_eq!((p.instruments[3].slices, starts(&p).len()), (0, 0));
    }

    #[test]
    fn digits_move_a_slice_carry_and_stop_at_its_neighbours() {
        let (mut p, mut ui) = lab();
        p.instruments[3].set_slice_starts(vec![0, 0x0FFF, 0x2000]);
        (ui.lab.row, ui.lab.at, ui.lab.digit) = (LabRow::Start, Jump::Slice(1), 0);
        for _ in 0..5 {
            tap(&mut ui, &mut p, &[Button::Right]);
        }
        assert_eq!(ui.lab.digit, 5);
        let heard = tap(&mut ui, &mut p, &[Button::Edit, Button::Up]);
        assert_eq!(starts(&p), [0, 0x1000, 0x2000]);
        assert!(matches!(heard, UiAction::Audition { jump: Some(Jump::Slice(1)), .. }));

        // Left twice reaches the thousands: 2000 is taken, and 0 is too
        tap(&mut ui, &mut p, &[Button::Left]);
        tap(&mut ui, &mut p, &[Button::Left]);
        tap(&mut ui, &mut p, &[Button::Left]);
        for btn in [Button::Up, Button::Down] {
            tap(&mut ui, &mut p, &[Button::Edit, btn]);
            assert_eq!(starts(&p), [0, 0x1000, 0x2000]);
        }
        // Opt with left and right changes slice; the first can go no lower than 0
        tap(&mut ui, &mut p, &[Button::Opt, Button::Left]);
        assert_eq!((ui.lab.at, ui.inst_id), (Jump::Slice(0), 3));
        tap(&mut ui, &mut p, &[Button::Edit, Button::Down]);
        assert_eq!(starts(&p)[0], 0);
    }

    #[test]
    fn moving_an_equal_slice_leaves_the_others_where_they_were() {
        let (mut p, mut ui) = lab();
        p.instruments[3].set_equal_slices(16);
        let frames = p.samples[0].frames();
        let before: Vec<u32> =
            (0..16).map(|i| p.instruments[3].slice_frame(i, frames).unwrap() as u32).collect();
        (ui.lab.row, ui.lab.at) = (LabRow::Start, Jump::Slice(4));
        tap(&mut ui, &mut p, &[Button::Edit, Button::Up]);
        let mut want = before;
        want[4] += 0x100;
        assert_eq!(starts(&p), want);
        // Choosing a number of slices goes back to equal ones
        ui.lab.row = LabRow::Slices;
        tap(&mut ui, &mut p, &[Button::Edit, Button::Right]);
        assert_eq!((p.instruments[3].slices, starts(&p).len()), (17, 0));
    }

    #[test]
    fn split_and_remove() {
        let (mut p, mut ui) = lab();
        p.instruments[3].set_slice_starts(vec![0, 0x4000]);
        (ui.lab.row, ui.lab.at) = (LabRow::Slice, Jump::Slice(0));
        tap(&mut ui, &mut p, &[Button::Shift, Button::Edit]);
        let s = starts(&p);
        assert!(s.len() == 3 && s[1] > 0x1F00 && s[1] < 0x2100 && ui.lab.at == Jump::Slice(1));
        tap(&mut ui, &mut p, &[Button::Opt, Button::Edit]);
        assert_eq!(starts(&p), [0, 0x4000]);
        for _ in 0..3 {
            tap(&mut ui, &mut p, &[Button::Edit, Button::Opt]);
        }
        assert_eq!((starts(&p).len(), ui.lab.at), (1, Jump::Slice(0)));
    }

    #[test]
    fn cutting_at_offsets_makes_slices_by_hand() {
        let (mut p, mut ui) = lab();
        for ofs in [0x80, 0x40, 0x40] {
            ui.lab.at = Jump::Offset(ofs);
            tap(&mut ui, &mut p, &[Button::Shift, Button::Edit]);
            assert_eq!(ui.lab.at, Jump::Offset(ofs), "the cursor stays put");
        }
        let (s, frames) = (starts(&p), p.samples[0].frames() as u32);
        assert!(s.len() == 3 && s[0] == 0, "{s:x?}");
        assert!(s[1].abs_diff(frames / 4) < 70 && s[2].abs_diff(frames / 2) < 70, "{s:x?}");
        // Up to START lands on the one just cut, and back down on its offset
        tap(&mut ui, &mut p, &[Button::Up]);
        assert_eq!((ui.lab.row, ui.lab.at), (LabRow::Start, Jump::Slice(1)));
        tap(&mut ui, &mut p, &[Button::Down]);
        assert_eq!(ui.lab.at, Jump::Offset(0x40));
    }

    #[test]
    fn going_past_offset_keeps_the_slice_and_opens_the_second_page() {
        let (mut p, mut ui) = lab();
        // Far closer together than offsets
        p.instruments[3].set_slice_starts(vec![0, 30_000, 30_010, 30_020]);
        (ui.lab.row, ui.lab.at) = (LabRow::Slice, Jump::Slice(1));
        for _ in 0..5 {
            tap(&mut ui, &mut p, &[Button::Down]);
        }
        assert_eq!((ui.lab.row, ui.lab.at), (LabRow::Shape, Jump::Slice(1)));
        for _ in 0..5 {
            tap(&mut ui, &mut p, &[Button::Up]);
        }
        assert_eq!((ui.lab.row, ui.lab.at), (LabRow::Slice, Jump::Slice(1)));
        // Unless the cursor moved while it was there
        tap(&mut ui, &mut p, &[Button::Down]);
        tap(&mut ui, &mut p, &[Button::Down]);
        ui.lab.at = Jump::Offset(0);
        tap(&mut ui, &mut p, &[Button::Down]);
        assert_eq!(ui.lab.at, Jump::Slice(0));
    }

    #[test]
    fn slice_settings_change_play_reset_and_undo() {
        let (mut p, mut ui) = lab();
        p.instruments[3].set_equal_slices(4);
        ui.lab.at = Jump::Slice(1);
        let shape = |p: &Project| p.instruments[3].slice_shape(1);
        for (row, btn, want) in [
            (LabRow::End, Button::Right, SliceShape { stop: true, ..Default::default() }),
            (LabRow::Dir, Button::Up, SliceShape { reverse: true, ..Default::default() }),
            (LabRow::Volume, Button::Up, SliceShape { volume: 0x90, ..Default::default() }),
            (LabRow::Pitch, Button::Down, SliceShape { pitch: -12, ..Default::default() }),
            (LabRow::Fade, Button::Left, SliceShape { fade: -1, ..Default::default() }),
        ] {
            ui.lab.row = row;
            let heard = tap(&mut ui, &mut p, &[Button::Edit, btn]);
            assert_eq!(shape(&p), want);
            assert!(matches!(heard, UiAction::Audition { jump: Some(Jump::Slice(1)), .. }), "{row:?}");
            tap(&mut ui, &mut p, &[Button::Alt, Button::Edit]);
            assert_eq!(shape(&p), SliceShape::default(), "{row:?} undone");
            tap(&mut ui, &mut p, &[Button::Edit, btn]);
            tap(&mut ui, &mut p, &[Button::Opt, Button::Edit]);
            assert_eq!(shape(&p), SliceShape::default(), "{row:?} reset");
        }
        // Reversed slices stop whatever END says
        let own = SliceShape { reverse: true, volume: 0x20, ..Default::default() };
        p.instruments[3].set_slice_shape(1, own);
        ui.lab.row = LabRow::End;
        tap(&mut ui, &mut p, &[Button::Edit, Button::Left]);
        assert_eq!(shape(&p), own);
        // Left and right change slice from any row, and SLICE resets everything
        ui.lab.row = LabRow::Volume;
        tap(&mut ui, &mut p, &[Button::Right]);
        assert_eq!(ui.lab.at, Jump::Slice(2));
        tap(&mut ui, &mut p, &[Button::Left]);
        ui.lab.row = LabRow::Shape;
        tap(&mut ui, &mut p, &[Button::Shift, Button::Edit]);
        assert_eq!((p.instruments[3].slices, shape(&p)), (4, own), "there's no splitting here");
        tap(&mut ui, &mut p, &[Button::Opt, Button::Edit]);
        assert_eq!((p.instruments[3].slices, shape(&p)), (4, SliceShape::default()));
    }

    #[test]
    fn splitting_and_removing_slices_keeps_the_others_settings() {
        let (mut p, mut ui) = lab();
        let quiet = SliceShape { volume: 0x10, ..Default::default() };
        let high = SliceShape { pitch: 5, ..Default::default() };
        p.instruments[3].set_slice_starts(vec![0, 0x4000, 0x8000]);
        p.instruments[3].set_slice_shape(1, quiet);
        p.instruments[3].set_slice_shape(2, high);
        (ui.lab.row, ui.lab.at) = (LabRow::Slice, Jump::Slice(1));
        tap(&mut ui, &mut p, &[Button::Shift, Button::Edit]);
        let plain = SliceShape::default();
        assert_eq!(p.instruments[3].slice_shapes, [plain, quiet, quiet, high]);
        tap(&mut ui, &mut p, &[Button::Opt, Button::Edit]);
        assert_eq!(p.instruments[3].slice_shapes, [plain, quiet, high]);
        // Cutting by hand, from no slices at all
        p.instruments[3].set_equal_slices(0);
        p.instruments[3].slice_shapes.clear();
        (ui.lab.row, ui.lab.at) = (LabRow::Offset, Jump::Offset(0x80));
        tap(&mut ui, &mut p, &[Button::Shift, Button::Edit]);
        assert!(p.instruments[3].slices == 2 && p.instruments[3].slice_shapes.is_empty());
    }

    #[test]
    fn slices_and_offsets_wrap_separately() {
        let (mut p, mut ui) = lab();
        p.instruments[3].slices = 24;
        (ui.lab.row, ui.lab.at) = (LabRow::Slice, Jump::Slice(23));
        tap(&mut ui, &mut p, &[Button::Right]);
        assert_eq!(ui.lab.at, Jump::Slice(0));
        tap(&mut ui, &mut p, &[Button::Edit, Button::Down]);
        assert_eq!(ui.lab.at, Jump::Slice(20));
        (ui.lab.row, ui.lab.at) = (LabRow::Offset, Jump::Offset(0xFF));
        tap(&mut ui, &mut p, &[Button::Right]);
        assert_eq!(ui.lab.at, Jump::Offset(0));
    }

    #[test]
    fn view_always_contains_the_cursor_and_stays_inside_the_sample() {
        let (p, mut ui) = lab();
        for zoom in 0..=MAX_ZOOM {
            for ofs in 0..=255 {
                ui.lab = LabState { at: Jump::Offset(ofs), zoom, ..Default::default() };
                let (inst, frames) = (&p.instruments[3], p.samples[0].frames());
                let (from, to) = ui.lab_window(inst, frames);
                assert!(from >= 0.0 && to <= 1.0);
                assert!((from..to).contains(&(ofs as f64 / 256.0)));
            }
        }
    }

    #[test]
    fn chops_are_the_jumps_that_will_be_heard() {
        let (mut p, ui) = lab();
        for r in &mut p.phrases[9].rows {
            *r = Default::default();
        }
        let (ofs, slc) = (|v| FxSlot::new(FxCmd::Ofs, v), |v| FxSlot::new(FxCmd::Slc, v));
        let rows = &mut p.phrases[9].rows;
        (rows[0].note, rows[0].instrument, rows[0].fx[0]) = (60, 3, ofs(0x40));
        rows[2].fx[0] = slc(5); // moves the sample without a note
        (rows[4].note, rows[4].fx[0], rows[4].fx[2]) = (60, ofs(0x60), slc(7)); // last one wins
        (rows[5].note, rows[5].fx[0]) = (NOTE_OFF, ofs(0x10));
        (rows[6].note, rows[6].instrument, rows[6].fx[0]) = (60, 0, ofs(0x80)); // another instrument
        let found: Vec<_> = ui.phrase_chops(&p, 9, 3, None).iter().map(|c| (c.row, c.jump)).collect();
        assert_eq!(found, [(0, Jump::Offset(0x40)), (2, Jump::Slice(5)), (4, Jump::Slice(7))]);
    }

    #[test]
    fn opens_from_inst_on_the_phrase_rows_offset() {
        let (mut p, mut ui) = lab();
        let r = &mut p.phrases[5].rows[8];
        (r.note, r.instrument, r.fx[0]) = (60, 3, FxSlot::new(FxCmd::Ofs, 0x9C));
        (ui.screen, ui.phrase_row) = (Screen::Instrument, 8);
        tap(&mut ui, &mut p, &[Button::Shift, Button::Up]);
        assert_eq!((ui.screen, ui.lab.at), (Screen::Lab, Jump::Offset(0x9C)));

        // A slice opens on the SLICE row
        p.instruments[3].set_equal_slices(16);
        p.phrases[5].rows[8].fx[0] = FxSlot::new(FxCmd::Slc, 6);
        ui.screen = Screen::Instrument;
        tap(&mut ui, &mut p, &[Button::Shift, Button::Up]);
        assert_eq!((ui.lab.row, ui.lab.at), (LabRow::Slice, Jump::Slice(6)));
    }

    #[test]
    fn draws_at_every_zoom_and_without_a_sample() {
        let (mut p, mut ui) = lab();
        let mut fb = Framebuffer::new();
        let t = ui.custom_theme;
        for slices in [0, 1, 24, 64] {
            p.instruments[3].slices = slices;
            p.instruments[3].set_slice_shape(0, SliceShape { reverse: true, fade: 0x40, ..Default::default() });
            for zoom in 0..=MAX_ZOOM {
                for ofs in [0, 0x7F, 0xFF] {
                    for row in LabRow::ALL {
                        ui.lab = LabState { at: Jump::Offset(ofs), zoom, row, ..Default::default() };
                        ui.lab_sync(&p);
                        ui.render_lab(&mut fb, &p, &t);
                    }
                }
            }
        }
        for id in [0, 100] {
            ui.inst_id = id;
            ui.render_lab(&mut fb, &p, &t);
        }
    }
}
