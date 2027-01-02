//! Renoise-inspired + M8/LSDJ + Roller live glitch tracker effect commands.

use crate::model::{InstrumentKind, Osc, OscWave, format_note};

/// The groups the effect picker shows, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FxCategory {
    Seq,
    Pitch,
    /// Changes that go on through a step, apart from pitch.
    Slides,
    /// The instrument's own settings, in the order `INST` has them.
    Inst,
    /// An Analog instrument's oscillators.
    Oscs,
    /// Roller effects that replay what the track just played. Only one runs at a time.
    Glitch,
    /// Roller effects that change the tone.
    Color,
    /// Roller effects that chop, pan or throw the sound.
    Move,
}

/// The settings of an Analog instrument's oscillators that commands can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OscParam {
    Wave,
    Level,
    Tune,
    Fine,
    Fm,
}

impl OscParam {
    /// Puts a command's value into a copy of the instrument's settings.
    pub fn apply(self, which: usize, val: u8, oscs: &mut [Osc; 3], fm: &mut [u8; 2]) {
        let centred = |most: i8| (val as i16 - 0x80).clamp(-(most as i16), most as i16) as i8;
        match self {
            OscParam::Wave => oscs[which].wave = OscWave::from_index(val),
            OscParam::Level => oscs[which].level = val,
            OscParam::Tune => oscs[which].tune = centred(Osc::MAX_TUNE),
            OscParam::Fine => oscs[which].fine = centred(Osc::MAX_FINE),
            OscParam::Fm => fm[which] = val,
        }
    }
}

impl FxCategory {
    pub const ALL: [FxCategory; 8] = [
        FxCategory::Seq,
        FxCategory::Pitch,
        FxCategory::Slides,
        FxCategory::Inst,
        FxCategory::Oscs,
        FxCategory::Glitch,
        FxCategory::Color,
        FxCategory::Move,
    ];

    pub fn name(self) -> &'static str {
        match self {
            FxCategory::Seq => "SEQ",
            FxCategory::Pitch => "PITCH",
            FxCategory::Slides => "SLIDES",
            FxCategory::Inst => "INST",
            FxCategory::Oscs => "OSCS",
            FxCategory::Glitch => "GLITCH",
            FxCategory::Color => "COLOR",
            FxCategory::Move => "MOVE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum FxCmd {
    #[default]
    None = 0,
    // --- Sequencer & Timing (LSDJ / M8 / Renoise) ---
    Arp, // ARP xy: arpeggio +x, +y semitones per tick
    Del, // DEL xx: delay note trigger by xx ticks
    Kil, // KIL xx: kill/cut note after xx ticks
    Ret, // RET xy: retrigger every y ticks with volume ramp x (Renoise 0Rxy)
    Prb, // PRB xx: probability 00..FF (0..100%) to trigger row
    Hop, // HOP xx: jump to step xx (or next chain row)
    Grv, // GRV xx: switch track groove
    Tmp, // TMP xx: set song BPM
    Tbl, // TBL xx: trigger table xx
    Tic, // TIC xx: set table tick speed divider
    // --- Pitch & Glide ---
    Psl, // PSL xx: pitch slide, up above 0x80 and down below (Renoise 0Uxx/0Dxx)
    Prt, // PRT xx: tone portamento toward target note (Renoise 0Gxx)
    Vib, // VIB xy: vibrato speed x, depth y (Renoise 0Vxy)
    Pit, // PIT xx: instant pitch offset (0x80 = 0)
    // --- Sampler & Breakbeat ---
    Ofs, // OFS xx: play the sample from xx/256 of the way in (Renoise 0Sxx)
    Slc, // SLC xx: play the sample from slice xx
    Rev, // REV xx: 00=reverse, 01=forward, 02=toggle (Renoise 0Bxx)
    Bsy, // BSY xx: override sample beat-sync lines (00=off, 01..FF=lines)
    // --- Volume, Filter & Spatial ---
    Vol, // VOL xx: set voice volume
    Vsl, // VSL xy: volume slide x up / y down per tick, in 64ths
    Trm, // TRM xy: tremolo speed x, depth y, in the steps modules use
    Pan, // PAN xx: set stereo pan (00=L, 80=C, FF=R)
    Cut, // CUT xx: set filter cutoff
    Res, // RES xx: set filter resonance
    Flt, // FLT xx: filter cutoff slide (0x80 = 0)
    Cho, // CHO xx: chorus send level
    Dly, // DLY xx: delay send level
    Rvb, // RVB xx: reverb send level
    // --- Synth / Braids ---
    Shp, // SHP xx: synth shape / Braids model (00..2F)
    Tmb, // TMB xx: the first sound control, such as Braids timbre
    Clr, // CLR xx: the second sound control, such as Braids color
    Hrm, // HRM xx: Plaits harmonics, such as its chord or patch
    Tsl, // TSL xx: timbre slide (0x80 = 0)
    Csl, // CSL xx: color slide (0x80 = 0)
    Atk, // ATK xx: envelope attack override
    Dec, // DEC xx: envelope decay override
    Trg, // TRG xx: re-strike a Braids or Rings exciter without note reset
    // --- Analog oscillators, whose first wave is SHP. See `osc_param` ---
    Lv1, // LVn xx: level of oscillator n
    Tn1, // TNn xx: its tuning in semitones (0x80 = 0)
    Fn1, // FNn xx: its fine tuning in cents (0x80 = 0)
    Fm1, // FMn xx: how far oscillator n+1 bends n
    Wv2, // WVn xx: its wave
    Lv2,
    Tn2,
    Fn2,
    Fm2,
    Wv3,
    Lv3,
    Tn3,
    Fn3,
    // --- Roller Time / History-Buffer Glitch FX (per-track, latched; 00 = off) ---
    Stu, // STU xy: stutter x=div(1:1/4..5:1/64), y=gate/fade
    Rpt, // RPT xy: repeat, pitching by x-8 semitones each time, y=len (x=8: off)
    Rls, // RLS xy: roll slower x=decel, y=start len
    Frz, // FRZ xy: granular freeze x=size, y=scatter/spread
    Rnd, // RND xy: randomize/shuffle x=step, y=range
    Tps, // TPS xx: tape stop xx=stop time + darken
    Tpu, // TPU xx: tape start xx=spin-up time
    Spn, // SPN xy: spin back x=speed, y=fade time
    Hlf, // HLF xy: half speed x=speed, y=tone LP
    Dbl, // DBL xy: double speed loop x=speed, y=len
    Aka, // AKA xy: Akai cyclic stretch x=cycle ms, y=stretch speed
    Slk, // SLK xy: Silk stretch + jet flanger x=stretch, y=flange
    // --- Roller Colour, PreAmp & Throw FX (per-track, stackable, latched; 00 = off) ---
    Pre, // PRE xx: Decimort-modeled preamp drive (00=off, FF=+30dB)
    Cru, // CRU xy: bitcrush x=bits, y=sample-rate drop
    Drv, // DRV xy: level-matched distortion x=gain, y=tone
    Jet, // JET xy: tempo-synced jet flanger x=rate, y=feedback
    Cmb, // CMB xx: level-matched comb filter tuned to note xx
    Cmf, // CMF xx: how long the comb filter rings (00 = the usual amount)
    Rsn, // RSN xx: Rings resonator tuned to note xx
    Rsd, // RSD xy: the resonator's structure and how long it rings (00 = the usual amounts)
    Rng, // RNG xy: ring mod x=freq, y=drift
    Det, // DET xy: detune spread x=cents, y=width
    Shf, // SHF xy: real-time pitch shift x=interval, y=mix
    Wob, // WOB xy: bandpass wobble x=rate, y=reso
    Gat, // GAT xy: trance gate x=rate, y=length
    Pch, // PCH xy: pan chop x=rate, y=width
    Skp, // SKP xy: beat-grid skip x=step, y=drop every N
    Lps, // LPS xy: lowpass sweep x=target cutoff, y=beats
    Hps, // HPS xy: highpass sweep x=target cutoff, y=beats
    Eht, // EHT xx: echo throw send (tails ring on after EHT 00)
    Rvt, // RVT xx: reverb throw send (tails ring on after RVT 00)
    Fxo, // FXO 00: clear all active Roller FX on this track
}

impl FxCmd {
    pub const ALL: &'static [FxCmd] = &[
        FxCmd::None,
        // Sequencer & Timing
        FxCmd::Arp,
        FxCmd::Del,
        FxCmd::Kil,
        FxCmd::Ret,
        FxCmd::Prb,
        FxCmd::Hop,
        FxCmd::Grv,
        FxCmd::Tmp,
        FxCmd::Tbl,
        FxCmd::Tic,
        // Pitch & Glide
        FxCmd::Psl,
        FxCmd::Prt,
        FxCmd::Vib,
        FxCmd::Pit,
        // Slides
        FxCmd::Vsl,
        FxCmd::Trm,
        FxCmd::Flt,
        FxCmd::Tsl,
        FxCmd::Csl,
        // Instrument settings, as on INST
        FxCmd::Ofs,
        FxCmd::Slc,
        FxCmd::Rev,
        FxCmd::Bsy,
        FxCmd::Shp,
        FxCmd::Tmb,
        FxCmd::Clr,
        FxCmd::Hrm,
        FxCmd::Atk,
        FxCmd::Dec,
        FxCmd::Cut,
        FxCmd::Res,
        FxCmd::Vol,
        FxCmd::Pan,
        FxCmd::Cho,
        FxCmd::Dly,
        FxCmd::Rvb,
        FxCmd::Trg,
        // Analog oscillators
        FxCmd::Lv1,
        FxCmd::Tn1,
        FxCmd::Fn1,
        FxCmd::Fm1,
        FxCmd::Wv2,
        FxCmd::Lv2,
        FxCmd::Tn2,
        FxCmd::Fn2,
        FxCmd::Fm2,
        FxCmd::Wv3,
        FxCmd::Lv3,
        FxCmd::Tn3,
        FxCmd::Fn3,
        // Roller Time Glitch FX
        FxCmd::Stu,
        FxCmd::Rpt,
        FxCmd::Rls,
        FxCmd::Frz,
        FxCmd::Rnd,
        FxCmd::Tps,
        FxCmd::Tpu,
        FxCmd::Spn,
        FxCmd::Hlf,
        FxCmd::Dbl,
        FxCmd::Aka,
        FxCmd::Slk,
        // Roller Colour, PreAmp & Throws
        FxCmd::Pre,
        FxCmd::Cru,
        FxCmd::Drv,
        FxCmd::Jet,
        FxCmd::Cmb,
        FxCmd::Cmf,
        FxCmd::Rsn,
        FxCmd::Rsd,
        FxCmd::Rng,
        FxCmd::Det,
        FxCmd::Shf,
        FxCmd::Wob,
        FxCmd::Gat,
        FxCmd::Pch,
        FxCmd::Skp,
        FxCmd::Lps,
        FxCmd::Hps,
        FxCmd::Eht,
        FxCmd::Rvt,
        FxCmd::Fxo,
    ];

    pub fn category(self) -> FxCategory {
        match self {
            FxCmd::None
            | FxCmd::Arp
            | FxCmd::Del
            | FxCmd::Kil
            | FxCmd::Ret
            | FxCmd::Prb
            | FxCmd::Hop
            | FxCmd::Grv
            | FxCmd::Tmp
            | FxCmd::Tbl
            | FxCmd::Tic => FxCategory::Seq,

            FxCmd::Psl
            | FxCmd::Prt
            | FxCmd::Vib
            | FxCmd::Pit => FxCategory::Pitch,

            FxCmd::Vsl
            | FxCmd::Trm
            | FxCmd::Flt
            | FxCmd::Tsl
            | FxCmd::Csl => FxCategory::Slides,

            FxCmd::Ofs
            | FxCmd::Slc
            | FxCmd::Rev
            | FxCmd::Bsy
            | FxCmd::Shp
            | FxCmd::Tmb
            | FxCmd::Clr
            | FxCmd::Hrm
            | FxCmd::Atk
            | FxCmd::Dec
            | FxCmd::Cut
            | FxCmd::Res
            | FxCmd::Vol
            | FxCmd::Pan
            | FxCmd::Cho
            | FxCmd::Dly
            | FxCmd::Rvb
            | FxCmd::Trg => FxCategory::Inst,

            FxCmd::Lv1
            | FxCmd::Tn1
            | FxCmd::Fn1
            | FxCmd::Fm1
            | FxCmd::Wv2
            | FxCmd::Lv2
            | FxCmd::Tn2
            | FxCmd::Fn2
            | FxCmd::Fm2
            | FxCmd::Wv3
            | FxCmd::Lv3
            | FxCmd::Tn3
            | FxCmd::Fn3 => FxCategory::Oscs,

            FxCmd::Stu
            | FxCmd::Rpt
            | FxCmd::Rls
            | FxCmd::Frz
            | FxCmd::Rnd
            | FxCmd::Tps
            | FxCmd::Tpu
            | FxCmd::Spn
            | FxCmd::Hlf
            | FxCmd::Dbl
            | FxCmd::Aka
            | FxCmd::Slk => FxCategory::Glitch,

            FxCmd::Pre
            | FxCmd::Cru
            | FxCmd::Drv
            | FxCmd::Jet
            | FxCmd::Cmb
            | FxCmd::Cmf
            | FxCmd::Rsn
            | FxCmd::Rsd
            | FxCmd::Rng
            | FxCmd::Det
            | FxCmd::Shf
            | FxCmd::Wob
            | FxCmd::Lps
            | FxCmd::Hps => FxCategory::Color,

            FxCmd::Gat
            | FxCmd::Pch
            | FxCmd::Skp
            | FxCmd::Eht
            | FxCmd::Rvt
            | FxCmd::Fxo => FxCategory::Move,
        }
    }

    /// The group it's listed in for an instrument: an Analog's `SHP` is a setting of oscillator 1.
    pub fn category_for(self, kind: Option<InstrumentKind>) -> FxCategory {
        match self {
            FxCmd::Shp if kind == Some(InstrumentKind::Analog) => FxCategory::Oscs,
            _ => self.category(),
        }
    }

    /// The oscillator setting it changes, and which one, from 0.
    pub fn osc_param(self) -> Option<(OscParam, usize)> {
        Some(match self {
            FxCmd::Wv2 => (OscParam::Wave, 1),
            FxCmd::Wv3 => (OscParam::Wave, 2),
            FxCmd::Lv1 => (OscParam::Level, 0),
            FxCmd::Lv2 => (OscParam::Level, 1),
            FxCmd::Lv3 => (OscParam::Level, 2),
            FxCmd::Tn1 => (OscParam::Tune, 0),
            FxCmd::Tn2 => (OscParam::Tune, 1),
            FxCmd::Tn3 => (OscParam::Tune, 2),
            FxCmd::Fn1 => (OscParam::Fine, 0),
            FxCmd::Fn2 => (OscParam::Fine, 1),
            FxCmd::Fn3 => (OscParam::Fine, 2),
            FxCmd::Fm1 => (OscParam::Fm, 0),
            FxCmd::Fm2 => (OscParam::Fm, 1),
            _ => return None,
        })
    }

    pub fn in_category(cat: FxCategory) -> Vec<FxCmd> {
        Self::ALL
            .iter()
            .copied()
            .filter(|c| c.category() == cat)
            .collect()
    }

    /// Context-aware availability check used by the effect picker to leave out commands that can't work.
    /// Returns `Ok(())` when valid, or `Err(reason)` explaining why not.
    pub fn check_available(
        self,
        inst_kind: Option<InstrumentKind>,
        in_table: bool,
    ) -> Result<(), &'static str> {
        if self == FxCmd::None {
            return Ok(());
        }

        // Table-location disqualifications
        if in_table {
            match self {
                FxCmd::Del | FxCmd::Prb | FxCmd::Grv | FxCmd::Tbl | FxCmd::Ofs | FxCmd::Slc | FxCmd::Bsy => {
                    return Err("PHRASE ONLY");
                }
                _ => {}
            }
        }

        // Instrument-type disqualifications (when an instrument is resolved on this track/row)
        if let Some(kind) = inst_kind {
            if kind == InstrumentKind::None {
                match self {
                    FxCmd::Hop | FxCmd::Grv | FxCmd::Tmp | FxCmd::Tbl | FxCmd::Tic | FxCmd::Fxo => {
                        return Ok(());
                    }
                    _ => return Err("EMPTY INST SLOT"),
                }
            }

            if self.osc_param().is_some() && kind != InstrumentKind::Analog {
                return Err("ANALOG ONLY");
            }
            match self {
                // Sampler-only commands
                FxCmd::Ofs | FxCmd::Slc | FxCmd::Rev | FxCmd::Bsy => {
                    if kind != InstrumentKind::Sampler {
                        return Err("SAMPLER ONLY");
                    }
                }
                // Synth-only commands (every kind but the Sampler)
                FxCmd::Shp | FxCmd::Tmb | FxCmd::Clr | FxCmd::Tsl | FxCmd::Csl => {
                    if kind == InstrumentKind::Sampler {
                        return Err("SYNTH ONLY");
                    }
                }
                FxCmd::Hrm => {
                    if kind != InstrumentKind::Macrosynth {
                        return Err("MACROSYN ONLY");
                    }
                }
                // Only for models that are struck
                FxCmd::Trg => {
                    if !matches!(kind, InstrumentKind::Macrosynth | InstrumentKind::Rings) {
                        return Err("MACROSYN/RINGS");
                    }
                }
                _ => {}
            }
        }

        Ok(())
    }

    /// Musical default byte value seeded when selecting a fresh command from the FX Picker.
    pub fn default_val(self) -> u8 {
        match self {
            FxCmd::None | FxCmd::Fxo => 0x00,
            FxCmd::Arp => 0x37,
            FxCmd::Del => 0x02,
            FxCmd::Kil => 0x03,
            FxCmd::Ret => 0x02,
            FxCmd::Prb => 0xC0,
            FxCmd::Hop | FxCmd::Grv | FxCmd::Tbl => 0x00,
            FxCmd::Tmp => 0x80,
            FxCmd::Tic => 0x02,
            FxCmd::Psl => 0x90,
            FxCmd::Prt => 0x10,
            FxCmd::Vib => 0x43,
            FxCmd::Pit | FxCmd::Pan | FxCmd::Flt | FxCmd::Tsl | FxCmd::Csl => 0x80,
            FxCmd::Ofs => 0x40,
            FxCmd::Slc => 0x01,
            FxCmd::Rev => 0x00,
            FxCmd::Bsy => 0x10,
            FxCmd::Vol => 0xC0,
            FxCmd::Vsl => 0x01,
            FxCmd::Trm => 0x88,
            FxCmd::Cut => 0x80,
            FxCmd::Res => 0x60,
            FxCmd::Cho | FxCmd::Dly | FxCmd::Rvb => 0x60,
            FxCmd::Shp => 0x00,
            FxCmd::Tmb | FxCmd::Clr | FxCmd::Hrm => 0x80,
            FxCmd::Atk => 0x10,
            FxCmd::Dec => 0x60,
            FxCmd::Trg => 0x01,
            FxCmd::Lv1 | FxCmd::Lv2 | FxCmd::Lv3 => 0xC0,
            FxCmd::Tn1 | FxCmd::Tn2 | FxCmd::Tn3 | FxCmd::Fn1 | FxCmd::Fn2 | FxCmd::Fn3 => 0x80,
            FxCmd::Wv2 | FxCmd::Wv3 => 0x00,
            FxCmd::Fm1 | FxCmd::Fm2 => 0x40,
            // Roller defaults tuned to sound awesome immediately!
            FxCmd::Stu => 0x30,
            FxCmd::Rpt => 0xA3,
            FxCmd::Rls => 0x64,
            FxCmd::Frz => 0x48,
            FxCmd::Rnd => 0x46,
            FxCmd::Tps | FxCmd::Tpu => 0x08,
            FxCmd::Spn => 0x76,
            FxCmd::Hlf => 0x80,
            FxCmd::Dbl => 0x24,
            FxCmd::Aka => 0x68,
            FxCmd::Slk => 0x6A,
            FxCmd::Pre => 0x48,
            FxCmd::Cru => 0x46,
            FxCmd::Drv => 0x56,
            FxCmd::Jet => 0x6A,
            FxCmd::Cmb => 0x30,
            FxCmd::Cmf => 0xF0,
            FxCmd::Rsn => 0x30,
            FxCmd::Rsd => 0x4B,
            FxCmd::Rng => 0x52,
            FxCmd::Det => 0x5C,
            FxCmd::Shf => 0x6F,
            FxCmd::Wob => 0x68,
            FxCmd::Gat => 0x68,
            FxCmd::Pch => 0x6F,
            FxCmd::Skp => 0x83,
            FxCmd::Lps => 0x84,
            FxCmd::Hps => 0x84,
            FxCmd::Eht | FxCmd::Rvt => 0x90,
        }
    }

    pub fn is_roller_fx(self) -> bool {
        matches!(
            self,
            FxCmd::Stu
                | FxCmd::Rpt
                | FxCmd::Rls
                | FxCmd::Frz
                | FxCmd::Rnd
                | FxCmd::Tps
                | FxCmd::Tpu
                | FxCmd::Spn
                | FxCmd::Hlf
                | FxCmd::Dbl
                | FxCmd::Aka
                | FxCmd::Slk
                | FxCmd::Pre
                | FxCmd::Cru
                | FxCmd::Drv
                | FxCmd::Jet
                | FxCmd::Cmb
                | FxCmd::Cmf
                | FxCmd::Rsn
                | FxCmd::Rsd
                | FxCmd::Rng
                | FxCmd::Det
                | FxCmd::Shf
                | FxCmd::Wob
                | FxCmd::Gat
                | FxCmd::Pch
                | FxCmd::Skp
                | FxCmd::Lps
                | FxCmd::Hps
                | FxCmd::Eht
                | FxCmd::Rvt
                | FxCmd::Fxo
        )
    }

    pub fn code(self) -> &'static str {
        match self {
            FxCmd::None => "---",
            FxCmd::Arp => "ARP",
            FxCmd::Del => "DEL",
            FxCmd::Kil => "KIL",
            FxCmd::Ret => "RET",
            FxCmd::Prb => "PRB",
            FxCmd::Hop => "HOP",
            FxCmd::Grv => "GRV",
            FxCmd::Tmp => "TMP",
            FxCmd::Tbl => "TBL",
            FxCmd::Tic => "TIC",
            FxCmd::Psl => "PSL",
            FxCmd::Prt => "PRT",
            FxCmd::Vib => "VIB",
            FxCmd::Pit => "PIT",
            FxCmd::Ofs => "OFS",
            FxCmd::Slc => "SLC",
            FxCmd::Rev => "REV",
            FxCmd::Bsy => "BSY",
            FxCmd::Vol => "VOL",
            FxCmd::Vsl => "VSL",
            FxCmd::Trm => "TRM",
            FxCmd::Pan => "PAN",
            FxCmd::Cut => "CUT",
            FxCmd::Res => "RES",
            FxCmd::Flt => "FLT",
            FxCmd::Cho => "CHO",
            FxCmd::Dly => "DLY",
            FxCmd::Rvb => "RVB",
            FxCmd::Shp => "SHP",
            FxCmd::Tmb => "TMB",
            FxCmd::Clr => "CLR",
            FxCmd::Hrm => "HRM",
            FxCmd::Tsl => "TSL",
            FxCmd::Csl => "CSL",
            FxCmd::Atk => "ATK",
            FxCmd::Dec => "DEC",
            FxCmd::Trg => "TRG",
            FxCmd::Lv1 => "LV1",
            FxCmd::Tn1 => "TN1",
            FxCmd::Fn1 => "FN1",
            FxCmd::Fm1 => "FM1",
            FxCmd::Wv2 => "WV2",
            FxCmd::Lv2 => "LV2",
            FxCmd::Tn2 => "TN2",
            FxCmd::Fn2 => "FN2",
            FxCmd::Fm2 => "FM2",
            FxCmd::Wv3 => "WV3",
            FxCmd::Lv3 => "LV3",
            FxCmd::Tn3 => "TN3",
            FxCmd::Fn3 => "FN3",
            FxCmd::Stu => "STU",
            FxCmd::Rpt => "RPT",
            FxCmd::Rls => "RLS",
            FxCmd::Frz => "FRZ",
            FxCmd::Rnd => "RND",
            FxCmd::Tps => "TPS",
            FxCmd::Tpu => "TPU",
            FxCmd::Spn => "SPN",
            FxCmd::Hlf => "HLF",
            FxCmd::Dbl => "DBL",
            FxCmd::Aka => "AKA",
            FxCmd::Slk => "SLK",
            FxCmd::Pre => "PRE",
            FxCmd::Cru => "CRU",
            FxCmd::Drv => "DRV",
            FxCmd::Jet => "JET",
            FxCmd::Cmb => "CMB",
            FxCmd::Cmf => "CMF",
            FxCmd::Rsn => "RSN",
            FxCmd::Rsd => "RSD",
            FxCmd::Rng => "RNG",
            FxCmd::Det => "DET",
            FxCmd::Shf => "SHF",
            FxCmd::Wob => "WOB",
            FxCmd::Gat => "GAT",
            FxCmd::Pch => "PCH",
            FxCmd::Skp => "SKP",
            FxCmd::Lps => "LPS",
            FxCmd::Hps => "HPS",
            FxCmd::Eht => "EHT",
            FxCmd::Rvt => "RVT",
            FxCmd::Fxo => "FXO",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            FxCmd::None => "NO FX",
            FxCmd::Arp => "ARP XY: ARPEGGIO +X +Y SEMI",
            FxCmd::Del => "DEL XX: DELAY NOTE XX TICKS",
            FxCmd::Kil => "KIL XX: CUT NOTE AFTER XX TICKS",
            FxCmd::Ret => "RET XY: RETRIG Y TICKS VOL X",
            FxCmd::Prb => "PRB XX: NOTE PROBABILITY 00-FF",
            FxCmd::Hop => "HOP XX: JUMP TO STEP XX",
            FxCmd::Grv => "GRV XX: SELECT GROOVE XX",
            FxCmd::Tmp => "TMP XX: SET SONG BPM",
            FxCmd::Tbl => "TBL XX: START TABLE XX",
            FxCmd::Tic => "TIC XX: TABLE TICK DIVIDER",
            FxCmd::Psl => "PSL XX: PITCH SLIDE (80=0)",
            FxCmd::Prt => "PRT XX: PORTAMENTO GLIDE",
            FxCmd::Vib => "VIB XY: VIBRATO SPD X DEP Y",
            FxCmd::Pit => "PIT XX: PITCH OFFSET (80=0)",
            FxCmd::Ofs => "OFS XX: JUMP TO SAMPLE OFFSET (80=HALFWAY)",
            FxCmd::Slc => "SLC XX: JUMP TO SLICE XX",
            FxCmd::Rev => "REV XX: 00=REV 01=FWD 02=TOG",
            FxCmd::Bsy => "BSY XX: BEAT SYNC LINES",
            FxCmd::Vol => "VOL XX: VOICE VOLUME",
            FxCmd::Vsl => "VSL XY: VOL SLIDE X UP Y DN",
            FxCmd::Trm => "TRM XY: TREMOLO SPD X DEP Y",
            FxCmd::Pan => "PAN XX: STEREO PAN (80=C)",
            FxCmd::Cut => "CUT XX: FILTER CUTOFF",
            FxCmd::Res => "RES XX: FILTER RESONANCE",
            FxCmd::Flt => "FLT XX: CUTOFF SLIDE (80=0)",
            FxCmd::Cho => "CHO XX: CHORUS SEND",
            FxCmd::Dly => "DLY XX: DELAY SEND",
            FxCmd::Rvb => "RVB XX: REVERB SEND",
            FxCmd::Shp => "SHP XX: BRAIDS/WAVE SHAPE",
            FxCmd::Tmb => "TMB XX: TIMBRE / PULSE WIDTH",
            FxCmd::Clr => "CLR XX: COLOR / MOD",
            FxCmd::Hrm => "HRM XX: CHORD, PATCH OR CHARACTER",
            FxCmd::Tsl => "TSL XX: TIMBRE SLIDE (80=0)",
            FxCmd::Csl => "CSL XX: COLOR SLIDE (80=0)",
            FxCmd::Atk => "ATK XX: ENVELOPE ATTACK",
            FxCmd::Dec => "DEC XX: ENVELOPE DECAY",
            FxCmd::Trg => "TRG XX: RE-STRIKE EXCITER",
            FxCmd::Lv1 => "LV1 XX: OSC 1 LEVEL",
            FxCmd::Tn1 => "TN1 XX: OSC 1 SEMITONES (80=0)",
            FxCmd::Fn1 => "FN1 XX: OSC 1 CENTS (80=0)",
            FxCmd::Fm1 => "FM1 XX: OSC 2 BENDS OSC 1",
            FxCmd::Wv2 => "WV2 XX: OSC 2 WAVE",
            FxCmd::Lv2 => "LV2 XX: OSC 2 LEVEL",
            FxCmd::Tn2 => "TN2 XX: OSC 2 SEMITONES (80=0)",
            FxCmd::Fn2 => "FN2 XX: OSC 2 CENTS (80=0)",
            FxCmd::Fm2 => "FM2 XX: OSC 3 BENDS OSC 2",
            FxCmd::Wv3 => "WV3 XX: OSC 3 WAVE",
            FxCmd::Lv3 => "LV3 XX: OSC 3 LEVEL",
            FxCmd::Tn3 => "TN3 XX: OSC 3 SEMITONES (80=0)",
            FxCmd::Fn3 => "FN3 XX: OSC 3 CENTS (80=0)",
            FxCmd::Stu => "STU XY: STUT X:1/2..1/2048 Y:GATE (00=OFF)",
            FxCmd::Rpt => "RPT XY: REPEAT PITCH X:DN/UP Y:LEN (80=OFF)",
            FxCmd::Rls => "RLS XY: ROLL SLOWER X:DECEL Y:LEN (00=OFF)",
            FxCmd::Frz => "FRZ XY: FREEZE X:GRAIN Y:SCATTER (00=OFF)",
            FxCmd::Rnd => "RND XY: SHUFFLE X:STEP Y:RANGE (00=OFF)",
            FxCmd::Tps => "TPS XX: TAPE STOP TIME (00=OFF)",
            FxCmd::Tpu => "TPU XX: TAPE START TIME (00=OFF)",
            FxCmd::Spn => "SPN XY: SPIN BACK X:SPD Y:FADE (00=OFF)",
            FxCmd::Hlf => "HLF XY: HALF SPEED X:SPD Y:TONE (00=OFF)",
            FxCmd::Dbl => "DBL XY: 2X LOOP X:SPD Y:LEN (00=OFF)",
            FxCmd::Aka => "AKA XY: AKAI STRETCH X:CYC Y:SPD (00=OFF)",
            FxCmd::Slk => "SLK XY: SILK STRETCH+JET X:SPD Y:FLG (00=OFF)",
            FxCmd::Pre => "PRE XX: DECIMORT PREAMP 00-FF=+30DB (00=OFF)",
            FxCmd::Cru => "CRU XY: BITCRUSH X:BITS Y:RATE (00=OFF)",
            FxCmd::Drv => "DRV XY: DISTORT PEDAL X:GAIN Y:TONE (00=OFF)",
            FxCmd::Jet => "JET XY: JET FLANGER X:RATE Y:FB (00=OFF)",
            FxCmd::Cmb => "CMB XX: COMB FILTER NOTE (00=OFF)",
            FxCmd::Cmf => "CMF XX: COMB FEEDBACK (00=NORMAL)",
            FxCmd::Rsn => "RSN XX: RESONATOR NOTE (00=OFF)",
            FxCmd::Rsd => "RSD XY: RESONATOR STRUCT/DAMP (00=NORMAL)",
            FxCmd::Rng => "RNG XY: RING MOD X:FREQ Y:DRIFT (00=OFF)",
            FxCmd::Det => "DET XY: DETUNE SPREAD X:CENTS Y:WID (00=OFF)",
            FxCmd::Shf => "SHF XY: PITCH SHIFT X:INT Y:MIX (00=OFF)",
            FxCmd::Wob => "WOB XY: BAND WOBBLE X:RATE Y:RES (00=OFF)",
            FxCmd::Gat => "GAT XY: TRANCE GATE X:RATE Y:LEN (00=OFF)",
            FxCmd::Pch => "PCH XY: PAN CHOP X:RATE Y:WIDTH (00=OFF)",
            FxCmd::Skp => "SKP XY: GRID SKIP X:STEP Y:EVERY (00=OFF)",
            FxCmd::Lps => "LPS XY: LP SWEEP X:CUT Y:BEATS (00=OFF)",
            FxCmd::Hps => "HPS XY: HP SWEEP X:CUT Y:BEATS (00=OFF)",
            FxCmd::Eht => "EHT XX: ECHO THROW SEND (00=RELEASE)",
            FxCmd::Rvt => "RVT XX: REVERB THROW SEND (00=RELEASE)",
            FxCmd::Fxo => "FXO 00: CLEAR ALL ROLLER FX ON TRACK",
        }
    }

    /// What the command is called. At most 17 characters.
    pub fn name(self) -> &'static str {
        match self {
            FxCmd::None => "NO EFFECT",
            FxCmd::Arp => "ARPEGGIO",
            FxCmd::Del => "DELAY NOTE",
            FxCmd::Kil => "CUT NOTE",
            FxCmd::Ret => "RETRIGGER",
            FxCmd::Prb => "PROBABILITY",
            FxCmd::Hop => "JUMP TO STEP",
            FxCmd::Grv => "GROOVE",
            FxCmd::Tmp => "TEMPO",
            FxCmd::Tbl => "START TABLE",
            FxCmd::Tic => "TABLE SPEED",
            FxCmd::Psl => "PITCH SLIDE",
            FxCmd::Prt => "PORTAMENTO",
            FxCmd::Vib => "VIBRATO",
            FxCmd::Pit => "PITCH OFFSET",
            FxCmd::Ofs => "SAMPLE OFFSET",
            FxCmd::Slc => "SLICE",
            FxCmd::Rev => "REVERSE",
            FxCmd::Bsy => "BEAT SYNC",
            FxCmd::Vol => "VOLUME",
            FxCmd::Vsl => "VOLUME SLIDE",
            FxCmd::Trm => "TREMOLO",
            FxCmd::Pan => "PAN",
            FxCmd::Cut => "CUTOFF",
            FxCmd::Res => "RESONANCE",
            FxCmd::Flt => "CUTOFF SLIDE",
            FxCmd::Cho => "CHORUS",
            FxCmd::Dly => "DELAY",
            FxCmd::Rvb => "REVERB",
            FxCmd::Shp => "SHAPE",
            FxCmd::Tmb => "TIMBRE",
            FxCmd::Clr => "COLOR",
            FxCmd::Hrm => "HARMONIC",
            FxCmd::Tsl => "TIMBRE SLIDE",
            FxCmd::Csl => "COLOR SLIDE",
            FxCmd::Atk => "ATTACK",
            FxCmd::Dec => "DECAY",
            FxCmd::Trg => "STRIKE AGAIN",
            FxCmd::Lv1 => "OSC 1 LEVEL",
            FxCmd::Tn1 => "OSC 1 TUNE",
            FxCmd::Fn1 => "OSC 1 FINE",
            FxCmd::Fm1 => "FM 2>1",
            FxCmd::Wv2 => "OSC 2 WAVE",
            FxCmd::Lv2 => "OSC 2 LEVEL",
            FxCmd::Tn2 => "OSC 2 TUNE",
            FxCmd::Fn2 => "OSC 2 FINE",
            FxCmd::Fm2 => "FM 3>2",
            FxCmd::Wv3 => "OSC 3 WAVE",
            FxCmd::Lv3 => "OSC 3 LEVEL",
            FxCmd::Tn3 => "OSC 3 TUNE",
            FxCmd::Fn3 => "OSC 3 FINE",
            FxCmd::Stu => "STUTTER",
            FxCmd::Rpt => "REPEAT PITCH",
            FxCmd::Rls => "ROLL SLOWER",
            FxCmd::Frz => "FREEZE",
            FxCmd::Rnd => "SHUFFLE",
            FxCmd::Tps => "TAPE STOP",
            FxCmd::Tpu => "TAPE START",
            FxCmd::Spn => "SPIN BACK",
            FxCmd::Hlf => "HALF SPEED",
            FxCmd::Dbl => "DOUBLE SPEED LOOP",
            FxCmd::Aka => "AKAI STRETCH",
            FxCmd::Slk => "SILK STRETCH",
            FxCmd::Pre => "PREAMP",
            FxCmd::Cru => "BITCRUSH",
            FxCmd::Drv => "DISTORTION",
            FxCmd::Jet => "JET FLANGER",
            FxCmd::Cmb => "COMB FILTER",
            FxCmd::Cmf => "COMB FEEDBACK",
            FxCmd::Rsn => "RESONATOR",
            FxCmd::Rsd => "RESONATOR SHAPE",
            FxCmd::Rng => "RING MOD",
            FxCmd::Det => "DETUNE",
            FxCmd::Shf => "PITCH SHIFT",
            FxCmd::Wob => "WOBBLE",
            FxCmd::Gat => "GATE",
            FxCmd::Pch => "PAN CHOP",
            FxCmd::Skp => "SKIP",
            FxCmd::Lps => "LOWPASS SWEEP",
            FxCmd::Hps => "HIGHPASS SWEEP",
            FxCmd::Eht => "ECHO THROW",
            FxCmd::Rvt => "REVERB THROW",
            FxCmd::Fxo => "ALL OFF",
        }
    }

    /// Meaning of the high and low digit for commands that take two separate values.
    /// At most 9 characters each.
    pub fn xy_labels(self) -> Option<(&'static str, &'static str)> {
        Some(match self {
            FxCmd::Arp => ("2ND NOTE", "3RD NOTE"),
            FxCmd::Ret => ("VOLUME", "TICKS"),
            FxCmd::Vib => ("SPEED", "DEPTH"),
            FxCmd::Vsl => ("UP", "DOWN"),
            FxCmd::Trm => ("SPEED", "DEPTH"),
            FxCmd::Stu => ("RATE", "GATE"),
            FxCmd::Rpt => ("DOWN/UP", "LENGTH"),
            FxCmd::Rls => ("SLOWDOWN", "LENGTH"),
            FxCmd::Frz => ("GRAIN", "SCATTER"),
            FxCmd::Rnd => ("SLICE", "RANGE"),
            FxCmd::Spn => ("SPEED", "FADE"),
            FxCmd::Hlf => ("SPEED", "TONE"),
            FxCmd::Dbl => ("SPEED", "LENGTH"),
            FxCmd::Aka => ("GRAIN", "STRETCH"),
            FxCmd::Slk => ("STRETCH", "FLANGE"),
            FxCmd::Cru => ("BITS", "RATE"),
            FxCmd::Drv => ("GAIN", "TONE"),
            FxCmd::Jet => ("RATE", "FEEDBACK"),
            FxCmd::Rng => ("FREQUENCY", "DRIFT"),
            FxCmd::Rsd => ("STRUCTURE", "DAMP"),
            FxCmd::Det => ("CENTS", "WIDTH"),
            FxCmd::Shf => ("INTERVAL", "MIX"),
            FxCmd::Wob => ("RATE", "RESONANCE"),
            FxCmd::Gat => ("RATE", "GAP"),
            FxCmd::Pch => ("RATE", "WIDTH"),
            FxCmd::Skp => ("STEP", "EVERY"),
            FxCmd::Lps => ("CUTOFF", "TIME"),
            FxCmd::Hps => ("CUTOFF", "TIME"),
            _ => return None,
        })
    }

    /// How to read the value of a command that takes a single one: up to two lines of 22 characters.
    pub fn value_note(self) -> &'static str {
        match self {
            FxCmd::Del => "TICKS TO WAIT",
            FxCmd::Kil => "TICKS UNTIL IT STOPS",
            FxCmd::Prb => "00 IS NEVER\nFF IS ALWAYS",
            FxCmd::Hop => "THE STEP TO JUMP TO",
            FxCmd::Grv => "GROOVE NUMBER",
            FxCmd::Tmp => "BPM, WRITTEN IN HEX\n80 IS 128 BPM",
            FxCmd::Tbl => "TABLE NUMBER\nFF STOPS THE TABLE",
            FxCmd::Tic => "TICKS PER TABLE STEP",
            FxCmd::Prt => "HIGHER IS FASTER",
            FxCmd::Pit => "80 IS NO CHANGE\n4 PER SEMITONE",
            FxCmd::Ofs => "80 IS HALFWAY\nWORKS WITHOUT A NOTE",
            FxCmd::Slc => "SLICE NUMBER\nWORKS WITHOUT A NOTE",
            FxCmd::Rev => "00 BACK, 01 FORWARD\n02 SWITCH DIRECTION",
            FxCmd::Bsy => "STEPS THE SAMPLE LASTS",
            FxCmd::Vol => "FF IS LOUDEST",
            FxCmd::Pan => "00 LEFT, FF RIGHT\n80 CENTER",
            FxCmd::Cut => "FF IS FULLY OPEN",
            FxCmd::Res => "FF IS STRONGEST",
            FxCmd::Psl | FxCmd::Flt | FxCmd::Tsl | FxCmd::Csl => "80 IS NO CHANGE\nUP ABOVE, DOWN BELOW",
            FxCmd::Cho | FxCmd::Dly | FxCmd::Rvb => "HOW MUCH TO SEND",
            FxCmd::Shp => "MODEL OR WAVE NUMBER",
            FxCmd::Tmb | FxCmd::Clr => "FROM 00 TO FF",
            FxCmd::Hrm => "PLAITS MODELS: CHORD,\nFM PATCH OR CHARACTER",
            FxCmd::Atk | FxCmd::Dec => "HIGHER IS LONGER",
            FxCmd::Trg => "ANY VALUE WORKS",
            FxCmd::Lv1 => "00 IS OFF",
            FxCmd::Lv2 | FxCmd::Lv3 => "00 IS OFF, THOUGH ITS\nFM STILL WORKS",
            FxCmd::Tn1 | FxCmd::Tn2 | FxCmd::Tn3 => "80 IS +00\nONE PER SEMITONE",
            FxCmd::Fn1 | FxCmd::Fn2 | FxCmd::Fn3 => "80 IS +00\nONE PER CENT",
            FxCmd::Wv2 | FxCmd::Wv3 => "0 SAW, 1 PULSE, 2 TRI\n3 SINE, 4 NOISE",
            FxCmd::Fm1 => "HOW FAR OSCILLATOR 2\nBENDS OSCILLATOR 1",
            FxCmd::Fm2 => "HOW FAR OSCILLATOR 3\nBENDS OSCILLATOR 2",
            FxCmd::Tps | FxCmd::Tpu => "LENGTH IN 1/16 NOTES",
            FxCmd::Pre => "HIGHER IS DIRTIER",
            FxCmd::Cmb | FxCmd::Rsn => "THE NOTE IT RINGS AT\n0C IS AN OCTAVE",
            FxCmd::Cmf => "HIGHER RINGS LONGER\n00 IS NORMAL (E0)",
            FxCmd::Eht | FxCmd::Rvt => "HOW MUCH TO SEND\n00 STOPS THE SEND",
            FxCmd::Fxo => "STOPS ALL GLITCH,\nCOLOR AND MOVE EFFECTS",
            FxCmd::None => "LEAVES THIS STEP EMPTY",
            _ => "",
        }
    }

    /// The name of the note `val` stands for, for a command whose value is one.
    pub fn note_name(self, val: u8) -> Option<String> {
        (matches!(self, FxCmd::Cmb | FxCmd::Rsn) && val > 0).then(|| format_note(val.min(0x7F)))
    }

    /// Whether its value counts semitones, one each.
    pub fn by_octave(self) -> bool {
        matches!(self, FxCmd::Cmb | FxCmd::Rsn | FxCmd::Tn1 | FxCmd::Tn2 | FxCmd::Tn3)
    }

    /// `val` turned up or down by one step, or a coarse one: 10, or an octave where it's a note.
    pub fn step_val(self, val: u8, up: bool, coarse: bool) -> u8 {
        let octave = if self.by_octave() { 12 } else { 16 };
        let max = if matches!(self, FxCmd::Cmb | FxCmd::Rsn) { 0x7F } else { 0xFF };
        let step = if coarse { octave } else { 1 };
        (val as i32 + if up { step } else { -step }).clamp(0, max) as u8
    }

    /// For an effect that stays on until it's switched off, the value that does so.
    pub fn off_val(self) -> Option<u8> {
        match self {
            FxCmd::Rpt => Some(0x80),
            _ => self.help().contains("(00=OFF)").then_some(0),
        }
    }

    /// Whether this value switches off an effect that stays on. 00 always does, and RPT is also
    /// off anywhere its pitch digit is centered.
    pub fn is_off(self, val: u8) -> bool {
        self.off_val().is_some() && (val == 0 || (self == FxCmd::Rpt && val >> 4 == 8))
    }

    pub fn from_code(s: &str) -> Self {
        for &c in Self::ALL {
            if c.code().eq_ignore_ascii_case(s) {
                return c;
            }
        }
        FxCmd::None
    }

    pub fn step(self, delta: i32) -> Self {
        let len = Self::ALL.len() as i32;
        let idx = Self::ALL.iter().position(|&c| c == self).unwrap_or(0) as i32;
        let next = (idx + delta).rem_euclid(len) as usize;
        Self::ALL[next]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct FxSlot {
    pub cmd: FxCmd,
    pub val: u8,
}

impl FxSlot {
    pub const EMPTY: Self = Self {
        cmd: FxCmd::None,
        val: 0,
    };

    pub const fn new(cmd: FxCmd, val: u8) -> Self {
        Self { cmd, val }
    }

    pub fn is_empty(self) -> bool {
        self.cmd == FxCmd::None
    }

    /// Reads a slot from a song file. Up and down used to be separate commands, SLU and SLD for
    /// slides and RPU and RPD for repeats, so those become the one that replaced them.
    pub fn from_file(code: &str, val: u8) -> Self {
        let (semis, len) = ((val >> 4).max(1), val & 0x0F);
        match code {
            "SLU" => Self::new(FxCmd::Psl, 0x80 + val.min(0x7F)),
            "SLD" => Self::new(FxCmd::Psl, 0x80 - val.min(0x80)),
            "RPU" | "RPD" if val == 0 => Self::new(FxCmd::Rpt, 0x80),
            "RPU" => Self::new(FxCmd::Rpt, (8 + semis.min(7)) << 4 | len),
            // Lengths 0 and 1 are the same, and 00 would be off
            "RPD" => Self::new(FxCmd::Rpt, ((8 - semis.min(8)) << 4 | len).max(1)),
            _ => Self::new(FxCmd::from_code(code), val),
        }
    }
}
