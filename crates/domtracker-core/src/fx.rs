//! Renoise-inspired + M8/LSDJ + Roller live glitch tracker effect commands.

use crate::model::InstrumentKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FxCategory {
    Seq,
    PitchSample,
    Mix,
    Synth,
    RollerTime,
    RollerColour,
}

impl FxCategory {
    pub const ALL: [FxCategory; 6] = [
        FxCategory::Seq,
        FxCategory::PitchSample,
        FxCategory::Mix,
        FxCategory::Synth,
        FxCategory::RollerTime,
        FxCategory::RollerColour,
    ];

    pub fn short_title(self) -> &'static str {
        match self {
            FxCategory::Seq => "SEQ",
            FxCategory::PitchSample => "PT/SM",
            FxCategory::Mix => "MIX",
            FxCategory::Synth => "SYNTH",
            FxCategory::RollerTime => "RL:TM",
            FxCategory::RollerColour => "RL:CL",
        }
    }

    pub fn full_title(self) -> &'static str {
        match self {
            FxCategory::Seq => "SEQUENCER",
            FxCategory::PitchSample => "PITCH & SAMPLER",
            FxCategory::Mix => "MIX & FILTER",
            FxCategory::Synth => "SYNTH / BRAIDS",
            FxCategory::RollerTime => "ROLLER TIME",
            FxCategory::RollerColour => "ROLLER COLOUR",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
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
    Slu, // SLU xx: pitch slide up (Renoise 0Uxx)
    Sld, // SLD xx: pitch slide down (Renoise 0Dxx)
    Prt, // PRT xx: tone portamento toward target note (Renoise 0Gxx)
    Vib, // VIB xy: vibrato speed x, depth y (Renoise 0Vxy)
    Pit, // PIT xx: instant pitch offset (0x80 = 0)
    // --- Sampler & Breakbeat ---
    Ofs, // OFS xx: sample slice / 00..FF offset (Renoise 0Sxx)
    Rev, // REV xx: 00=reverse, 01=forward, 02=toggle (Renoise 0Bxx)
    Bsy, // BSY xx: override sample beat-sync lines (00=off, 01..FF=lines)
    // --- Volume, Filter & Spatial ---
    Vol, // VOL xx: set voice volume
    Vsl, // VSL xy: volume slide x up / y down per tick
    Pan, // PAN xx: set stereo pan (00=L, 80=C, FF=R)
    Cut, // CUT xx: set filter cutoff
    Res, // RES xx: set filter resonance
    Flt, // FLT xx: filter cutoff slide (0x80 = 0)
    Cho, // CHO xx: chorus send level
    Dly, // DLY xx: delay send level
    Rvb, // RVB xx: reverb send level
    // --- Synth / Braids ---
    Shp, // SHP xx: synth shape / Braids model (00..2F)
    Tmb, // TMB xx: Braids timbre / wavsynth shape
    Clr, // CLR xx: Braids color / wavsynth mod
    Tsl, // TSL xx: timbre slide (0x80 = 0)
    Csl, // CSL xx: color slide (0x80 = 0)
    Atk, // ATK xx: envelope attack override
    Dec, // DEC xx: envelope decay override
    Trg, // TRG xx: re-strike Braids exciter without note reset
    // --- Roller Time / History-Buffer Glitch FX (per-track, latched; 00 = off) ---
    Stu, // STU xy: stutter x=div(1:1/4..5:1/64), y=gate/fade
    Rpd, // RPD xy: repeat pitching down x=semi, y=len
    Rpu, // RPU xy: repeat pitching up x=semi, y=len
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
    Cmb, // CMB xy: level-matched comb filter x=pitch, y=feedback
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
        FxCmd::Slu,
        FxCmd::Sld,
        FxCmd::Prt,
        FxCmd::Vib,
        FxCmd::Pit,
        // Sampler & Breakbeat
        FxCmd::Ofs,
        FxCmd::Rev,
        FxCmd::Bsy,
        // Volume, Filter & Spatial
        FxCmd::Vol,
        FxCmd::Vsl,
        FxCmd::Pan,
        FxCmd::Cut,
        FxCmd::Res,
        FxCmd::Flt,
        FxCmd::Cho,
        FxCmd::Dly,
        FxCmd::Rvb,
        // Synth / Braids
        FxCmd::Shp,
        FxCmd::Tmb,
        FxCmd::Clr,
        FxCmd::Tsl,
        FxCmd::Csl,
        FxCmd::Atk,
        FxCmd::Dec,
        FxCmd::Trg,
        // Roller Time Glitch FX
        FxCmd::Stu,
        FxCmd::Rpd,
        FxCmd::Rpu,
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

            FxCmd::Slu
            | FxCmd::Sld
            | FxCmd::Prt
            | FxCmd::Vib
            | FxCmd::Pit
            | FxCmd::Ofs
            | FxCmd::Rev
            | FxCmd::Bsy => FxCategory::PitchSample,

            FxCmd::Vol
            | FxCmd::Vsl
            | FxCmd::Pan
            | FxCmd::Cut
            | FxCmd::Res
            | FxCmd::Flt
            | FxCmd::Cho
            | FxCmd::Dly
            | FxCmd::Rvb => FxCategory::Mix,

            FxCmd::Shp
            | FxCmd::Tmb
            | FxCmd::Clr
            | FxCmd::Tsl
            | FxCmd::Csl
            | FxCmd::Atk
            | FxCmd::Dec
            | FxCmd::Trg => FxCategory::Synth,

            FxCmd::Stu
            | FxCmd::Rpd
            | FxCmd::Rpu
            | FxCmd::Rls
            | FxCmd::Frz
            | FxCmd::Rnd
            | FxCmd::Tps
            | FxCmd::Tpu
            | FxCmd::Spn
            | FxCmd::Hlf
            | FxCmd::Dbl
            | FxCmd::Aka
            | FxCmd::Slk => FxCategory::RollerTime,

            FxCmd::Pre
            | FxCmd::Cru
            | FxCmd::Drv
            | FxCmd::Jet
            | FxCmd::Cmb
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
            | FxCmd::Fxo => FxCategory::RollerColour,
        }
    }

    pub fn in_category(cat: FxCategory) -> Vec<FxCmd> {
        Self::ALL
            .iter()
            .copied()
            .filter(|c| c.category() == cat)
            .collect()
    }

    /// Context-aware availability check used by the FX Picker to grey out disqualified commands.
    /// Returns `Ok(())` when valid, or `Err(reason)` explaining why it is greyed out.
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
                FxCmd::Del | FxCmd::Prb | FxCmd::Grv | FxCmd::Tbl | FxCmd::Ofs | FxCmd::Bsy => {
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

            match self {
                // Sampler-only commands
                FxCmd::Ofs | FxCmd::Rev | FxCmd::Bsy => {
                    if kind != InstrumentKind::Sampler {
                        return Err("SAMPLER ONLY");
                    }
                }
                // Synth-only commands (Macrosynth, Wavsynth, Chiptune)
                FxCmd::Shp | FxCmd::Tmb | FxCmd::Clr | FxCmd::Tsl | FxCmd::Csl => {
                    if kind == InstrumentKind::Sampler {
                        return Err("SYNTH ONLY");
                    }
                }
                // Braids Macrosynth-only command
                FxCmd::Trg => {
                    if kind != InstrumentKind::Macrosynth {
                        return Err("BRAIDS ONLY");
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
            FxCmd::Slu | FxCmd::Sld | FxCmd::Prt => 0x10,
            FxCmd::Vib => 0x43,
            FxCmd::Pit | FxCmd::Pan | FxCmd::Flt | FxCmd::Tsl | FxCmd::Csl => 0x80,
            FxCmd::Ofs => 0x04,
            FxCmd::Rev => 0x00,
            FxCmd::Bsy => 0x10,
            FxCmd::Vol => 0xC0,
            FxCmd::Vsl => 0x04,
            FxCmd::Cut => 0x80,
            FxCmd::Res => 0x60,
            FxCmd::Cho | FxCmd::Dly | FxCmd::Rvb => 0x60,
            FxCmd::Shp => 0x00,
            FxCmd::Tmb | FxCmd::Clr => 0x80,
            FxCmd::Atk => 0x10,
            FxCmd::Dec => 0x60,
            FxCmd::Trg => 0x01,
            // Roller defaults tuned to sound awesome immediately!
            FxCmd::Stu => 0x30,
            FxCmd::Rpd | FxCmd::Rpu => 0x23,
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
            FxCmd::Cmb => 0x6B,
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
                | FxCmd::Rpd
                | FxCmd::Rpu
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
            FxCmd::Slu => "SLU",
            FxCmd::Sld => "SLD",
            FxCmd::Prt => "PRT",
            FxCmd::Vib => "VIB",
            FxCmd::Pit => "PIT",
            FxCmd::Ofs => "OFS",
            FxCmd::Rev => "REV",
            FxCmd::Bsy => "BSY",
            FxCmd::Vol => "VOL",
            FxCmd::Vsl => "VSL",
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
            FxCmd::Tsl => "TSL",
            FxCmd::Csl => "CSL",
            FxCmd::Atk => "ATK",
            FxCmd::Dec => "DEC",
            FxCmd::Trg => "TRG",
            FxCmd::Stu => "STU",
            FxCmd::Rpd => "RPD",
            FxCmd::Rpu => "RPU",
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
            FxCmd::Slu => "SLU XX: PITCH SLIDE UP",
            FxCmd::Sld => "SLD XX: PITCH SLIDE DOWN",
            FxCmd::Prt => "PRT XX: PORTAMENTO GLIDE",
            FxCmd::Vib => "VIB XY: VIBRATO SPD X DEP Y",
            FxCmd::Pit => "PIT XX: PITCH OFFSET (80=0)",
            FxCmd::Ofs => "OFS XX: SAMPLE OFFSET / SLICE",
            FxCmd::Rev => "REV XX: 00=REV 01=FWD 02=TOG",
            FxCmd::Bsy => "BSY XX: BEAT SYNC LINES",
            FxCmd::Vol => "VOL XX: VOICE VOLUME",
            FxCmd::Vsl => "VSL XY: VOL SLIDE X UP Y DN",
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
            FxCmd::Tsl => "TSL XX: TIMBRE SLIDE (80=0)",
            FxCmd::Csl => "CSL XX: COLOR SLIDE (80=0)",
            FxCmd::Atk => "ATK XX: ENVELOPE ATTACK",
            FxCmd::Dec => "DEC XX: ENVELOPE DECAY",
            FxCmd::Trg => "TRG XX: RE-STRIKE EXCITER",
            FxCmd::Stu => "STU XY: STUT X:1/2..1/2048 Y:GATE (00=OFF)",
            FxCmd::Rpd => "RPD XY: REPEAT PITCH DN X:SEMI Y:LEN (00=OFF)",
            FxCmd::Rpu => "RPU XY: REPEAT PITCH UP X:SEMI Y:LEN (00=OFF)",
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
            FxCmd::Cmb => "CMB XY: COMB FILTER X:PITCH Y:FB (00=OFF)",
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

    /// What the command does, without its code, X/Y legend or "(00=OFF)" suffix.
    pub fn summary(self) -> &'static str {
        match self {
            FxCmd::Arp => return "ARPEGGIO",
            FxCmd::Ret => return "RETRIGGER",
            FxCmd::Vib => return "VIBRATO",
            FxCmd::Vsl => return "VOLUME SLIDE",
            _ => {}
        }
        let h = self.help();
        let body = h.split_once(": ").map_or(h, |(_, b)| b);
        let end = [" X:", " Y:", " ("].iter().filter_map(|p| body.find(p)).min();
        &body[..end.unwrap_or(body.len())]
    }

    /// Meaning of the high and low digit for commands that take two separate values.
    pub fn xy_labels(self) -> Option<(&'static str, &'static str)> {
        match self {
            FxCmd::Arp => return Some(("SEMI", "SEMI")),
            FxCmd::Ret => return Some(("VOL", "TICKS")),
            FxCmd::Vib => return Some(("SPEED", "DEPTH")),
            FxCmd::Vsl => return Some(("UP", "DOWN")),
            FxCmd::Stu => return Some(("RATE", "GATE")),
            _ => {}
        }
        let h = self.help();
        let word = |tag: &str| {
            let rest = &h[h.find(tag)? + tag.len()..];
            Some(rest.split(' ').next().unwrap_or(rest))
        };
        Some((word(" X:")?, word(" Y:")?))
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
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
}
