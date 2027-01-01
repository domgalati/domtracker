//! Song, Chain, Phrase, Table, Groove, and Instrument data model (LSDJ/M8 lineage + Renoise features).

use std::sync::Arc;

use crate::fx::{FxCmd, FxSlot};

pub const TRACK_COUNT: usize = 8;
pub const SONG_ROWS: usize = 256;
pub const CHAIN_COUNT: usize = 255;
pub const CHAIN_STEPS: usize = 16;
pub const PHRASE_COUNT: usize = 255;
pub const PHRASE_STEPS: usize = 16;
pub const FX_COLS: usize = 3;
pub const TABLE_COUNT: usize = 255;
pub const TABLE_STEPS: usize = 16;
pub const INSTRUMENT_COUNT: usize = 128;
pub const GROOVE_COUNT: usize = 32;
pub const GROOVE_STEPS: usize = 16;

pub const MAX_SLICES: usize = 128;

pub const EMPTY_U8: u8 = 0xFF;
pub const NOTE_OFF: u8 = 0xFE;

pub fn format_note(note: u8) -> String {
    if note == EMPTY_U8 {
        return "---".to_string();
    }
    if note == NOTE_OFF {
        return "OFF".to_string();
    }
    const NAMES: [&str; 12] = [
        "C-", "C#", "D-", "D#", "E-", "F-", "F#", "G-", "G#", "A-", "A#", "B-",
    ];
    let octave = (note / 12).saturating_sub(1);
    let pitch = (note % 12) as usize;
    format!("{}{}", NAMES[pitch], octave)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChainRow {
    pub phrase: u8,     // 0x00..=0xFE or EMPTY_U8
    pub transpose: i8,  // semitones (-64..=63)
}

impl Default for ChainRow {
    fn default() -> Self {
        Self {
            phrase: EMPTY_U8,
            transpose: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chain {
    pub rows: [ChainRow; CHAIN_STEPS],
}

impl Default for Chain {
    fn default() -> Self {
        Self {
            rows: [ChainRow::default(); CHAIN_STEPS],
        }
    }
}

impl Chain {
    pub fn is_empty(&self) -> bool {
        self.rows.iter().all(|r| r.phrase == EMPTY_U8)
    }

    pub fn active_len(&self) -> usize {
        self.rows
            .iter()
            .position(|r| r.phrase == EMPTY_U8)
            .unwrap_or(CHAIN_STEPS)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PhraseRow {
    pub note: u8,         // 0..=127 MIDI, NOTE_OFF (0xFE), EMPTY_U8 (0xFF)
    pub velocity: u8,     // 0x00..=0x7F, or EMPTY_U8 (inherit/default 0x7F)
    pub instrument: u8,   // 0x00..=0x7F, or EMPTY_U8
    pub fx: [FxSlot; FX_COLS],
}

impl Default for PhraseRow {
    fn default() -> Self {
        Self {
            note: EMPTY_U8,
            velocity: EMPTY_U8,
            instrument: EMPTY_U8,
            fx: [FxSlot::EMPTY; FX_COLS],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Phrase {
    pub rows: [PhraseRow; PHRASE_STEPS],
}

impl Default for Phrase {
    fn default() -> Self {
        Self {
            rows: [PhraseRow::default(); PHRASE_STEPS],
        }
    }
}

impl Phrase {
    pub fn is_empty(&self) -> bool {
        self.rows.iter().all(|r| {
            r.note == EMPTY_U8
                && r.velocity == EMPTY_U8
                && r.instrument == EMPTY_U8
                && r.fx.iter().all(|f| f.is_empty())
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableRow {
    pub transpose: i8,
    pub velocity: u8, // EMPTY_U8 = unchanged
    pub fx: [FxSlot; FX_COLS],
}

impl Default for TableRow {
    fn default() -> Self {
        Self {
            transpose: 0,
            velocity: EMPTY_U8,
            fx: [FxSlot::EMPTY; FX_COLS],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub rows: [TableRow; TABLE_STEPS],
}

impl Default for Table {
    fn default() -> Self {
        Self {
            rows: [TableRow::default(); TABLE_STEPS],
        }
    }
}

impl Table {
    pub fn is_empty(&self) -> bool {
        self.rows.iter().all(|r| {
            r.transpose == 0 && r.velocity == EMPTY_U8 && r.fx.iter().all(|f| f.is_empty())
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Groove {
    pub steps: [u8; GROOVE_STEPS], // ticks per step; 0 = end/wrap
}

impl Default for Groove {
    fn default() -> Self {
        let mut steps = [0u8; GROOVE_STEPS];
        steps[0] = 6;
        steps[1] = 6;
        Self { steps }
    }
}

impl Groove {
    pub fn ticks_at(&self, step: usize) -> u8 {
        let len = self.steps.iter().position(|&t| t == 0).unwrap_or(GROOVE_STEPS);
        if len == 0 {
            return 6;
        }
        self.steps[step % len].max(1)
    }

    pub fn avg_ticks_per_line(&self) -> f32 {
        let len = self.steps.iter().position(|&t| t == 0).unwrap_or(GROOVE_STEPS);
        if len == 0 {
            return 6.0;
        }
        let sum: u32 = self.steps[..len].iter().map(|&x| x.max(1) as u32).sum();
        sum as f32 / len as f32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InstrumentKind {
    #[default]
    None,
    Macrosynth, // Mutable Instruments Braids (48 models) and Plaits (13)
    Wavsynth,   // Pure Rust chiptune/analog wave synth
    Chiptune,   // NES and Game Boy sound channels
    Sampler,    // WAV sampler with Renoise-style Beat Sync
    Analog,     // Three oscillators and a sub, for pads and basses
    Rings,      // Mutable Instruments Rings: bells and plucked strings
}

impl InstrumentKind {
    pub fn name(self) -> &'static str {
        match self {
            InstrumentKind::None => "NONE",
            InstrumentKind::Macrosynth => "MACROSYN",
            InstrumentKind::Wavsynth => "WAVSYNTH",
            InstrumentKind::Chiptune => "CHIPTUNE",
            InstrumentKind::Sampler => "SAMPLER",
            InstrumentKind::Analog => "ANALOG",
            InstrumentKind::Rings => "RINGS",
        }
    }

    /// In the order the picker lists them.
    pub const ALL: [InstrumentKind; 7] = [
        InstrumentKind::None,
        InstrumentKind::Macrosynth,
        InstrumentKind::Rings,
        InstrumentKind::Wavsynth,
        InstrumentKind::Analog,
        InstrumentKind::Chiptune,
        InstrumentKind::Sampler,
    ];

    pub fn step(self, delta: i32) -> Self {
        let idx = Self::ALL.iter().position(|&k| k == self).unwrap_or(0) as i32;
        Self::ALL[(idx + delta).rem_euclid(Self::ALL.len() as i32) as usize]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OscWave {
    #[default]
    Saw,
    Pulse,
    Sine,
    Noise,
}

impl OscWave {
    pub const ALL: [OscWave; 4] = [OscWave::Saw, OscWave::Pulse, OscWave::Sine, OscWave::Noise];

    pub fn name(self) -> &'static str {
        match self {
            OscWave::Saw => "SAW",
            OscWave::Pulse => "PULSE",
            OscWave::Sine => "SINE",
            OscWave::Noise => "NOISE",
        }
    }

    /// The wave with this number, going round again past the last.
    pub fn from_index(i: u8) -> Self {
        Self::ALL[i as usize % Self::ALL.len()]
    }

    pub fn step(self, delta: i32) -> Self {
        Self::from_index((self as i32 + delta).rem_euclid(Self::ALL.len() as i32) as u8)
    }
}

/// One of an Analog instrument's oscillators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Osc {
    pub wave: OscWave,
    pub level: u8, // 0 = off
    pub tune: i8,  // semitones
    pub fine: i8,  // cents
}

impl Osc {
    pub const MAX_TUNE: i8 = 36;
    pub const MAX_FINE: i8 = 50;
    /// A saw and a slightly sharp pulse. The third is off but ready to thicken them.
    pub const DEFAULT: [Osc; 3] = [
        Osc { wave: OscWave::Saw, level: 0xC0, tune: 0, fine: 0 },
        Osc { wave: OscWave::Pulse, level: 0x90, tune: 0, fine: 7 },
        Osc { wave: OscWave::Saw, level: 0x00, tune: 0, fine: -7 },
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FilterMode {
    #[default]
    Off,
    LowPass,
    LowPass24,
    HighPass,
    BandPass,
    LpHp,
}

impl FilterMode {
    pub fn name(self) -> &'static str {
        match self {
            FilterMode::Off => "OFF",
            FilterMode::LowPass => "LOWPASS",
            FilterMode::LowPass24 => "LP 24DB",
            FilterMode::HighPass => "HIGHPASS",
            FilterMode::BandPass => "BANDPASS",
            FilterMode::LpHp => "LP+HP",
        }
    }

    pub fn step(self, delta: i32) -> Self {
        const ALL: [FilterMode; 6] = [
            FilterMode::Off,
            FilterMode::LowPass,
            FilterMode::LowPass24,
            FilterMode::HighPass,
            FilterMode::BandPass,
            FilterMode::LpHp,
        ];
        let idx = ALL.iter().position(|&k| k == self).unwrap_or(0) as i32;
        ALL[(idx + delta).rem_euclid(ALL.len() as i32) as usize]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SamplePlayMode {
    #[default]
    Forward,
    Reverse,
    FwdLoop,
    PingPong,
}

impl SamplePlayMode {
    pub fn name(self) -> &'static str {
        match self {
            SamplePlayMode::Forward => "FWD",
            SamplePlayMode::Reverse => "REV",
            SamplePlayMode::FwdLoop => "FWDLOOP",
            SamplePlayMode::PingPong => "PINGPNG",
        }
    }

    pub fn step(self, delta: i32) -> Self {
        const ALL: [SamplePlayMode; 4] = [
            SamplePlayMode::Forward,
            SamplePlayMode::Reverse,
            SamplePlayMode::FwdLoop,
            SamplePlayMode::PingPong,
        ];
        let idx = ALL.iter().position(|&k| k == self).unwrap_or(0) as i32;
        ALL[(idx + delta).rem_euclid(ALL.len() as i32) as usize]
    }
}

/// Renoise-style Beat Sync mode for Sampler instruments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BeatSyncMode {
    #[default]
    Off,
    /// Classic Renoise Repitch: automatically calculates playback speed so the sample
    /// spans exactly `sync_lines` tracker lines at the current song BPM & groove.
    Repitch,
}

impl BeatSyncMode {
    pub fn name(self) -> &'static str {
        match self {
            BeatSyncMode::Off => "OFF",
            BeatSyncMode::Repitch => "REPITCH",
        }
    }

    pub fn step(self, delta: i32) -> Self {
        if delta % 2 == 0 {
            self
        } else {
            match self {
                BeatSyncMode::Off => BeatSyncMode::Repitch,
                BeatSyncMode::Repitch => BeatSyncMode::Off,
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModKind {
    #[default]
    Off,
    Envelope,
    LfoSine,
    LfoTri,
    LfoRampDown,
    LfoSquare,
}

impl ModKind {
    pub fn name(self) -> &'static str {
        match self {
            ModKind::Off => "OFF",
            ModKind::Envelope => "ENVELOPE",
            ModKind::LfoSine => "LFO SIN",
            ModKind::LfoTri => "LFO TRI",
            ModKind::LfoRampDown => "LFO RMP",
            ModKind::LfoSquare => "LFO SQR",
        }
    }

    pub fn step(self, delta: i32) -> Self {
        const ALL: [ModKind; 6] = [
            ModKind::Off,
            ModKind::Envelope,
            ModKind::LfoSine,
            ModKind::LfoTri,
            ModKind::LfoRampDown,
            ModKind::LfoSquare,
        ];
        let idx = ALL.iter().position(|&k| k == self).unwrap_or(0) as i32;
        ALL[(idx + delta).rem_euclid(ALL.len() as i32) as usize]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModDest {
    #[default]
    Off,
    Pitch,
    Volume,
    Cutoff,
    Res,
    Timbre,
    Color,
    Pan,
    /// How far oscillator 2 bends oscillator 1, which only Analog instruments have
    Fm,
}

impl ModDest {
    pub fn name(self) -> &'static str {
        match self {
            ModDest::Off => "OFF",
            ModDest::Pitch => "PITCH",
            ModDest::Volume => "VOLUME",
            ModDest::Cutoff => "CUTOFF",
            ModDest::Res => "RES",
            ModDest::Timbre => "TIMBRE",
            ModDest::Color => "COLOR",
            ModDest::Pan => "PAN",
            ModDest::Fm => "FM 2>1",
        }
    }

    pub fn step(self, delta: i32) -> Self {
        const ALL: [ModDest; 9] = [
            ModDest::Off,
            ModDest::Pitch,
            ModDest::Volume,
            ModDest::Cutoff,
            ModDest::Res,
            ModDest::Timbre,
            ModDest::Color,
            ModDest::Pan,
            ModDest::Fm,
        ];
        let idx = ALL.iter().position(|&k| k == self).unwrap_or(0) as i32;
        ALL[(idx + delta).rem_euclid(ALL.len() as i32) as usize]
    }
}

/// Settings of an envelope, each 0..=255.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EnvShape {
    pub attack: u8,
    pub hold: u8,
    /// 0xFF never decays, whatever the sustain level.
    pub decay: u8,
    /// Level the decay settles at until a note-off. 0 fades to silence.
    pub sustain: u8,
    /// Fade after a note-off. 0 stops at once, without a click.
    pub release: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modulator {
    pub kind: ModKind,
    pub dest: ModDest,
    pub amount: i8,   // -127..=127
    pub rate: u8,     // LFO rate or Env attack (0..=255)
    pub decay: u8,    // Env decay (0..=255)
    pub sustain: u8,  // Env sustain level (0..=255)
    pub release: u8,  // Env release (0..=255)
}

impl Modulator {
    const ENV_ATTACK: u8 = 0x00;
    const LFO_RATE: u8 = 0x50;

    pub fn env(&self) -> EnvShape {
        EnvShape {
            attack: self.rate,
            hold: 0,
            decay: self.decay,
            sustain: self.sustain,
            release: self.release,
        }
    }

    /// Changes the kind. One that was never set up starts with settings you can hear.
    pub fn step_kind(&mut self, delta: i32) {
        if *self == Self::default() {
            (self.dest, self.amount, self.decay) = (ModDest::Cutoff, 0x40, 0x60);
        }
        self.kind = self.kind.step(delta);
        // An envelope's attack and an LFO's rate share a field, so an untouched one follows the kind
        if self.rate == Self::ENV_ATTACK || self.rate == Self::LFO_RATE {
            let lfo = !matches!(self.kind, ModKind::Off | ModKind::Envelope);
            self.rate = if lfo { Self::LFO_RATE } else { Self::ENV_ATTACK };
        }
    }
}

/// How a slice plays when `SLC` goes to it. The sample itself never changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SliceShape {
    /// Stop at the end of the slice instead of playing on into the next. See `stops`.
    pub stop: bool,
    pub reverse: bool,
    /// 0x80 leaves it alone, and 0xFF is nearly twice as loud.
    pub volume: u8,
    /// Semitones.
    pub pitch: i8,
    /// How much of the slice fades, in 127ths: the end of it above 0, or the start below.
    pub fade: i8,
}

impl Default for SliceShape {
    fn default() -> Self {
        Self { stop: false, reverse: false, volume: 0x80, pitch: 0, fade: 0 }
    }
}

impl SliceShape {
    pub const MAX_PITCH: i8 = 24;
    pub const MAX_FADE: i8 = 0x7F;

    /// A reversed slice has nowhere to play on to, and a faded one has gone silent.
    pub fn stops(&self) -> bool {
        self.stop || self.reverse || self.fade > 0
    }

    /// The volume a fraction of the way through the slice, in the order it's heard.
    pub fn gain_at(&self, through: f32) -> f32 {
        let part = self.fade.unsigned_abs() as f32 / Self::MAX_FADE as f32;
        let fade = match self.fade {
            0 => 1.0,
            1.. => (1.0 - through) / part,
            _ => through / part,
        };
        fade.clamp(0.0, 1.0) * self.volume as f32 / 128.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instrument {
    pub name: String,
    pub kind: InstrumentKind,
    // Synth parameters (Macrosynth / Wavsynth / Chiptune; Analog uses timbre as its pulse width
    // and color as its sub level, and Rings uses them as its structure and brightness)
    pub shape: u8,    // 0..47 for Braids, then 48..60 for Plaits; 0..7 for Wavsynth and Chiptune; 0..2 for Rings
    pub timbre: u8,   // 0..=255
    pub color: u8,    // 0..=255
    /// The Plaits models of Macrosynth only: such as the chord or patch
    pub harmonic: u8,
    pub oscs: [Osc; 3], // Analog only
    /// Analog only: how far oscillator 2 bends 1, and 3 bends 2
    pub fm: [u8; 2],
    /// Rings only: how long it rings, and where it's struck
    pub damp: u8,
    pub position: u8,
    // Sampler parameters
    pub sample_slot: Option<u16>,
    pub sample_name: String,
    pub sample_path: Option<String>,
    pub play_mode: SamplePlayMode,
    pub beat_sync: BeatSyncMode,
    pub sync_lines: u16, // Renoise beat-sync length in tracker lines (e.g. 16 = 1 bar)
    pub sample_start: u8,
    /// First frame of the loop, and the frame after its last. An end of 0 is the end of the sample,
    /// so with both at 0 the whole sample loops. See `loop_range`.
    pub loop_start: u32,
    pub loop_end: u32,
    pub slices: u8,      // 0 = off, up to MAX_SLICES
    /// First frame of each slice, in order. Empty while the slices are equal.
    pub slice_starts: Vec<u32>,
    /// How each slice plays, up to the last one that's been changed. See `slice_shape`.
    pub slice_shapes: Vec<SliceShape>,
    pub base_note: u8,   // default 60 (C-4)
    // Common voice parameters
    pub transpose: i8,
    pub transpose_enabled: bool,
    pub fine_tune: i8,
    pub env_attack: u8,  // 0..=255
    pub env_hold: u8,    // 0..=255
    pub env_decay: u8,   // 0..=255 (0xFF = sustain until note off / next note)
    pub env_sustain: u8, // 0..=255 (0 = fade to silence)
    pub env_release: u8, // 0..=255 (0 = stop at once)
    pub filter_mode: FilterMode,
    pub cutoff: u8,      // 0..=255
    pub resonance: u8,   // 0..=255
    pub volume: u8,      // 0..=255
    pub pan: u8,         // 0..=255 (0x80 = center)
    pub chorus_send: u8,
    pub delay_send: u8,
    pub reverb_send: u8,
    pub default_table: u8, // 0x00..=0xFE or EMPTY_U8
    pub mods: [Modulator; 2],
}

impl Default for Instrument {
    fn default() -> Self {
        Self {
            name: String::new(),
            kind: InstrumentKind::None,
            shape: 0,
            timbre: 0x80,
            color: 0x80,
            harmonic: Self::HARMONIC,
            oscs: Osc::DEFAULT,
            fm: [0; 2],
            damp: Self::DAMP,
            position: Self::POSITION,
            sample_slot: None,
            sample_name: String::new(),
            sample_path: None,
            play_mode: SamplePlayMode::Forward,
            beat_sync: BeatSyncMode::Off,
            sync_lines: 16,
            sample_start: 0x00,
            loop_start: 0,
            loop_end: 0,
            slices: 0,
            slice_starts: Vec::new(),
            slice_shapes: Vec::new(),
            base_note: 60,
            transpose: 0,
            transpose_enabled: true,
            fine_tune: 0,
            env_attack: 0x02,
            env_hold: 0x10,
            env_decay: 0x90,
            env_sustain: 0x00,
            env_release: 0x00,
            filter_mode: FilterMode::LowPass,
            cutoff: 0xFF,
            resonance: 0x00,
            volume: 0xA0,
            pan: 0x80,
            chorus_send: 0x00,
            delay_send: 0x00,
            reverb_send: 0x00,
            default_table: EMPTY_U8,
            mods: [Modulator::default(); 2],
        }
    }
}

impl Instrument {
    pub const HARMONIC: u8 = 0x80;
    pub const DAMP: u8 = 0xA0;
    pub const POSITION: u8 = 0x40;

    /// The volume envelope.
    pub fn env(&self) -> EnvShape {
        EnvShape {
            attack: self.env_attack,
            hold: self.env_hold,
            decay: self.env_decay,
            sustain: self.env_sustain,
            release: self.env_release,
        }
    }

    /// The volume envelope an instrument of this kind starts with.
    fn default_env(kind: InstrumentKind) -> EnvShape {
        match kind {
            // Plays the sample as it is, until a note-off
            InstrumentKind::Sampler => EnvShape { sustain: 0xFF, ..Default::default() },
            // Its damping decides how long it lasts, and a note-off lets it fade
            InstrumentKind::Rings => EnvShape { sustain: 0xFF, release: 0x80, ..Default::default() },
            _ => Self::default().env(),
        }
    }

    /// Changes the kind. An untouched volume envelope becomes the new kind's default.
    pub fn set_kind(&mut self, kind: InstrumentKind) {
        if self.env() == Self::default_env(self.kind) {
            let env = Self::default_env(kind);
            self.env_attack = env.attack;
            self.env_hold = env.hold;
            self.env_decay = env.decay;
            self.env_sustain = env.sustain;
            self.env_release = env.release;
        }
        self.kind = kind;
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MixerSettings {
    pub master_volume: u8,
    pub track_volume: [u8; TRACK_COUNT],
    /// Moves everything on a track left or right of where its instruments are. `80` leaves them there.
    pub track_pan: [u8; TRACK_COUNT],
    /// The track that makes each one dip when it plays: 1 to 8, or 0 for none. Never the track itself.
    pub duck_by: [u8; TRACK_COUNT],
    /// How far it dips, from not at all to silence.
    pub duck_amount: [u8; TRACK_COUNT],
    pub track_muted: [bool; TRACK_COUNT],
    pub track_solo: [bool; TRACK_COUNT],
    pub chorus_depth: u8,
    pub delay_time: u8, // in 16th-note steps (e.g. 3 = dotted 8th)
    pub delay_feedback: u8,
    pub reverb_size: u8,
    pub reverb_damp: u8,
}

/// Enough to hear as soon as a track is chosen for `DUCK BY`.
const DUCK_AMOUNT: u8 = 0xC0;

impl MixerSettings {
    /// The track that ducks this one and how far, if it does anything.
    pub fn duck(&self, track: usize) -> Option<(usize, f32)> {
        let by = (self.duck_by[track] as usize).checked_sub(1)?;
        let amount = self.duck_amount[track];
        (by < TRACK_COUNT && by != track && amount > 0).then_some((by, amount as f32 / 255.0))
    }

    /// Steps `DUCK BY` through none and the other tracks.
    pub fn step_duck_by(&mut self, track: usize, sign: i32) {
        let mut by = self.duck_by[track] as i32 + sign;
        if by == track as i32 + 1 {
            by += sign;
        }
        if (0..=TRACK_COUNT as i32).contains(&by) {
            self.duck_by[track] = by as u8;
        }
    }

    pub fn ducking_is_default(&self) -> bool {
        self.duck_by == [0; TRACK_COUNT] && self.duck_amount == [DUCK_AMOUNT; TRACK_COUNT]
    }
}

impl Default for MixerSettings {
    fn default() -> Self {
        Self {
            master_volume: 0xC8,
            track_volume: [0xC0; TRACK_COUNT],
            track_pan: [0x80; TRACK_COUNT],
            duck_by: [0; TRACK_COUNT],
            duck_amount: [DUCK_AMOUNT; TRACK_COUNT],
            track_muted: [false; TRACK_COUNT],
            track_solo: [false; TRACK_COUNT],
            chorus_depth: 0x60,
            delay_time: 3,
            delay_feedback: 0x68,
            reverb_size: 0x88,
            reverb_damp: 0x50,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SampleBuffer {
    pub name: String,
    pub sample_rate: u32,
    pub data: Arc<Vec<f32>>, // interleaved stereo [L, R, L, R...] shared via Arc for O(1) snapshot clones
}

impl SampleBuffer {
    pub fn frames(&self) -> usize {
        self.data.len() / 2
    }

    pub fn from_mono(name: impl Into<String>, sample_rate: u32, mono: &[f32]) -> Self {
        let mut data = Vec::with_capacity(mono.len() * 2);
        for &s in mono {
            data.push(s);
            data.push(s);
        }
        Self {
            name: name.into(),
            sample_rate,
            data: Arc::new(data),
        }
    }
}

/// A place in a sample to play from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Jump {
    /// `OFS`: 256ths of the way through.
    Offset(u8),
    /// `SLC`: a slice number.
    Slice(u8),
}

impl Jump {
    /// The jump on a phrase row. If it has several, the last one counts.
    pub fn on_row(fx: &[FxSlot]) -> Option<Self> {
        fx.iter().rev().find_map(|f| match f.cmd {
            FxCmd::Ofs => Some(Jump::Offset(f.val)),
            FxCmd::Slc => Some(Jump::Slice(f.val)),
            _ => None,
        })
    }
}

impl Instrument {
    /// The frame slice `i` starts on, in a sample of `frames`. Past the last slice it starts again
    /// from the first. `None` if slices are off.
    pub fn slice_frame(&self, i: u8, frames: usize) -> Option<f64> {
        let i = (i as usize).checked_rem(self.slices as usize)?;
        Some(match self.slice_starts.get(i) {
            Some(&s) => (s as usize).min(frames.saturating_sub(1)) as f64,
            None => i as f64 / self.slices as f64 * frames as f64,
        })
    }

    /// The frame after the last one of slice `i`.
    pub fn slice_end(&self, i: u8, frames: usize) -> Option<f64> {
        let i = i.checked_rem(self.slices)?;
        if i + 1 == self.slices { Some(frames as f64) } else { self.slice_frame(i + 1, frames) }
    }

    pub fn slice_shape(&self, i: u8) -> SliceShape {
        let i = i.checked_rem(self.slices);
        i.and_then(|i| self.slice_shapes.get(i as usize)).copied().unwrap_or_default()
    }

    pub fn set_slice_shape(&mut self, i: u8, shape: SliceShape) {
        let i = i as usize;
        if self.slice_shapes.len() <= i {
            self.slice_shapes.resize(i + 1, SliceShape::default());
        }
        self.slice_shapes[i] = shape;
        self.trim_slice_shapes();
    }

    /// Drops the untouched ones off the end, so instruments that play the same are equal.
    fn trim_slice_shapes(&mut self) {
        while self.slice_shapes.last() == Some(&SliceShape::default()) {
            self.slice_shapes.pop();
        }
    }

    /// Slices a sample of `frames` some other way. Slices that still start on the same frame keep
    /// the way they play.
    pub fn reslice(&mut self, frames: usize, edit: impl FnOnce(&mut Self)) {
        let starts = |inst: &Self| -> Vec<u32> {
            (0..inst.slices).filter_map(|i| inst.slice_frame(i, frames)).map(|f| f as u32).collect()
        };
        let old: Vec<_> = starts(self).into_iter().zip(0..).map(|(f, i)| (f, self.slice_shape(i))).collect();
        edit(self);
        let kept = |f: u32| old.iter().find(|(start, _)| *start == f).map(|(_, shape)| *shape);
        self.slice_shapes = starts(self).into_iter().map(|f| kept(f).unwrap_or_default()).collect();
        self.trim_slice_shapes();
    }

    /// The frame a jump lands on. `None` for a slice while slices are off.
    pub fn jump_frame(&self, jump: Jump, frames: usize) -> Option<f64> {
        match jump {
            Jump::Offset(o) => Some(o as f64 / 256.0 * frames as f64),
            Jump::Slice(i) => self.slice_frame(i, frames),
        }
    }

    /// The part of a sample of `frames` that loops, as its first frame and the frame after its last.
    /// The whole sample, if the loop points don't fit it.
    pub fn loop_range(&self, frames: usize) -> (usize, usize) {
        let start = self.loop_start as usize;
        let end = match self.loop_end as usize {
            0 => frames,
            end => end.min(frames),
        };
        if start + Self::MIN_LOOP <= end { (start, end) } else { (0, frames) }
    }

    /// The fewest frames that can loop.
    pub const MIN_LOOP: usize = 2;

    pub fn has_loop_points(&self) -> bool {
        (self.loop_start, self.loop_end) != (0, 0)
    }

    /// Goes back to looping the whole sample.
    pub fn clear_loop_points(&mut self) {
        (self.loop_start, self.loop_end) = (0, 0);
    }

    /// Cuts the sample into `n` equal slices, or with 0 turns slices off.
    pub fn set_equal_slices(&mut self, n: usize) {
        self.slices = n.min(MAX_SLICES) as u8;
        self.slice_starts.clear();
    }

    /// Gives each slice its own start. They must be in order; extra ones are dropped.
    pub fn set_slice_starts(&mut self, mut starts: Vec<u32>) {
        starts.truncate(MAX_SLICES);
        self.slices = starts.len() as u8;
        self.slice_starts = starts;
    }
}

#[derive(Debug, Clone)]
pub struct Project {
    pub name: String,
    pub bpm: f32,
    pub transpose: i8,
    pub playtime_secs: u64,
    pub song: [[u8; TRACK_COUNT]; SONG_ROWS],
    pub chains: Vec<Chain>,
    pub phrases: Vec<Phrase>,
    pub tables: Vec<Table>,
    pub grooves: Vec<Groove>,
    pub instruments: Vec<Instrument>,
    pub samples: Vec<SampleBuffer>,
    pub mixer: MixerSettings,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            name: "UNTITLED".to_string(),
            bpm: 128.0,
            transpose: 0,
            playtime_secs: 0,
            song: [[EMPTY_U8; TRACK_COUNT]; SONG_ROWS],
            chains: vec![Chain::default(); CHAIN_COUNT],
            phrases: vec![Phrase::default(); PHRASE_COUNT],
            tables: vec![Table::default(); TABLE_COUNT],
            grooves: vec![Groove::default(); GROOVE_COUNT],
            instruments: vec![Instrument::default(); INSTRUMENT_COUNT],
            samples: Vec::new(),
            mixer: MixerSettings::default(),
        }
    }
}

impl Project {
    /// True when both projects hold the same song. Ignores playtime and mute/solo, which are
    /// performance state rather than edits. Samples compare by shared pointer, so it is cheap.
    pub fn same_content(&self, o: &Project) -> bool {
        let (a, b) = (&self.mixer, &o.mixer);
        self.name == o.name
            && self.bpm == o.bpm
            && self.transpose == o.transpose
            && self.song == o.song
            && self.chains == o.chains
            && self.phrases == o.phrases
            && self.tables == o.tables
            && self.grooves == o.grooves
            && self.instruments == o.instruments
            && a.master_volume == b.master_volume
            && a.track_volume == b.track_volume
            && a.track_pan == b.track_pan
            && a.duck_by == b.duck_by
            && a.duck_amount == b.duck_amount
            && a.chorus_depth == b.chorus_depth
            && a.delay_time == b.delay_time
            && a.delay_feedback == b.delay_feedback
            && a.reverb_size == b.reverb_size
            && a.reverb_damp == b.reverb_damp
            && self.samples.len() == o.samples.len()
            && self
                .samples
                .iter()
                .zip(&o.samples)
                .all(|(x, y)| Arc::ptr_eq(&x.data, &y.data))
    }

    pub fn next_unused_chain(&self) -> Option<u8> {
        self.chains
            .iter()
            .enumerate()
            .find(|(_, c)| c.is_empty())
            .map(|(i, _)| i as u8)
    }

    pub fn next_unused_phrase(&self) -> Option<u8> {
        self.phrases
            .iter()
            .enumerate()
            .find(|(_, p)| p.is_empty())
            .map(|(i, _)| i as u8)
    }

    pub fn next_unused_table(&self) -> Option<u8> {
        self.tables
            .iter()
            .enumerate()
            .find(|(_, t)| t.is_empty())
            .map(|(i, _)| i as u8)
    }

    pub fn next_unused_instrument(&self) -> Option<u8> {
        self.instruments
            .iter()
            .enumerate()
            .find(|(_, inst)| inst.kind == InstrumentKind::None)
            .map(|(i, _)| i as u8)
    }

    /// Computes exact Renoise-style beat-sync playback rate ratio for a sample
    /// given the sample's native length/rate, sync line count, current BPM, groove, and host sample rate.
    pub fn beat_sync_rate(
        sample_frames: usize,
        sync_lines: u16,
        bpm: f32,
        ticks_per_line: f32,
        host_sample_rate: u32,
    ) -> f32 {
        if sample_frames == 0 || sync_lines == 0 || bpm <= 0.0 || ticks_per_line <= 0.0 {
            return 1.0;
        }
        // Standard LSDJ/M8 clock: 24 ticks per quarter note (at 6 ticks/line = 4 lines/beat = 16 lines/bar).
        let frames_per_tick = (host_sample_rate as f32) * 60.0 / (bpm * 24.0);
        let target_frames = frames_per_tick * ticks_per_line * (sync_lines as f32);
        (sample_frames as f32) / target_frames
    }
}
