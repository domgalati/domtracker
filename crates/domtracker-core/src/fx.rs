//! Renoise-inspired + M8/LSDJ tracker effect commands.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum FxCmd {
    #[default]
    None = 0,
    // --- Sequencer & Timing ---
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
}

impl FxCmd {
    pub const ALL: &'static [FxCmd] = &[
        FxCmd::None,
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
        FxCmd::Slu,
        FxCmd::Sld,
        FxCmd::Prt,
        FxCmd::Vib,
        FxCmd::Pit,
        FxCmd::Ofs,
        FxCmd::Rev,
        FxCmd::Bsy,
        FxCmd::Vol,
        FxCmd::Vsl,
        FxCmd::Pan,
        FxCmd::Cut,
        FxCmd::Res,
        FxCmd::Flt,
        FxCmd::Cho,
        FxCmd::Dly,
        FxCmd::Rvb,
        FxCmd::Shp,
        FxCmd::Tmb,
        FxCmd::Clr,
        FxCmd::Tsl,
        FxCmd::Csl,
        FxCmd::Atk,
        FxCmd::Dec,
        FxCmd::Trg,
    ];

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
        }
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
