//! Built-in demo project + WAV loader/writer + clean human-readable project serializer.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::fx::{FxCmd, FxSlot};
use crate::model::{
    BeatSyncMode, FilterMode, Groove, Instrument, InstrumentKind, ModDest, ModKind, Modulator, Osc, OscWave, Project,
    SampleBuffer, SamplePlayMode, SliceShape, Table, EMPTY_U8, FX_COLS, GROOVE_STEPS, MAX_SLICES, PHRASE_STEPS, SONG_ROWS,
    TABLE_STEPS, TRACK_COUNT,
};
use crate::patch::{full_path, path_from};
use crate::relink::{missing_samples, MissingSample};

/// The number at the top of a song file. Raise it whenever a song could hold something that the
/// previous version would drop or misread, so that version can say so.
pub const FORMAT_VERSION: u32 = 1;

pub(crate) const DEMO_BREAK_NAME: &str = "BRK140";
pub(crate) const DEMO_BREAK_RATE: u32 = 44100;

/// Generates a crisp 1-bar synthesized drum break at 140 BPM native tempo so the
/// Sampler's Renoise-style Beat Sync (sync_lines = 16) can be demonstrated at any song BPM!
pub fn make_demo_breakbeat(sample_rate: u32) -> SampleBuffer {
    let native_bpm = 140.0f32;
    let bar_secs = 4.0 * 60.0 / native_bpm;
    let total_frames = (bar_secs * sample_rate as f32).round() as usize;
    let step_frames = total_frames / 16;
    let mut mono = vec![0.0f32; total_frames];
    let mut rng: u32 = 0x1234_5678;
    let mut next_noise = || -> f32 {
        rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
        ((rng >> 16) as i16) as f32 / 32768.0
    };

    // Classic jungle/breakbeat pattern over 16 steps:
    // Kicks on 0, 2, 10; Snares on 4, 12; Ghost snares on 7, 9, 15; Hats on even + 11, 14
    let kicks = [0usize, 2, 10];
    let snares = [(4usize, 1.0f32), (7, 0.35), (9, 0.3), (12, 1.0), (15, 0.4)];
    let hats = [0usize, 2, 4, 6, 8, 10, 11, 12, 14];

    for &st in &kicks {
        let start = st * step_frames;
        let len = (sample_rate as f32 * 0.14) as usize;
        for i in 0..len {
            if start + i >= total_frames {
                break;
            }
            let t = i as f32 / sample_rate as f32;
            let env = (-t * 24.0).exp();
            let freq = 48.0 + 135.0 * (-t * 45.0).exp();
            let s = (2.0 * std::f32::consts::PI * freq * t).sin() * env * 0.85;
            mono[start + i] += s;
        }
    }

    for &(st, amp) in &snares {
        let start = st * step_frames;
        let len = (sample_rate as f32 * 0.13) as usize;
        for i in 0..len {
            if start + i >= total_frames {
                break;
            }
            let t = i as f32 / sample_rate as f32;
            let env = (-t * 22.0).exp();
            let body = (2.0 * std::f32::consts::PI * 195.0 * t).sin() * (-t * 32.0).exp();
            let noise = next_noise() * env;
            mono[start + i] += (body * 0.45 + noise * 0.65) * amp * 0.8;
        }
    }

    for &st in &hats {
        let start = st * step_frames;
        let len = (sample_rate as f32 * 0.045) as usize;
        let mut prev = 0.0f32;
        for i in 0..len {
            if start + i >= total_frames {
                break;
            }
            let t = i as f32 / sample_rate as f32;
            let env = (-t * 70.0).exp();
            let n = next_noise();
            let hp = n - prev * 0.85;
            prev = n;
            mono[start + i] += hp * env * 0.28;
        }
    }

    // Soft-clip saturation for punchy breakbeat vibe
    for s in &mut mono {
        *s = (*s * 1.25).tanh() * 0.85;
    }

    SampleBuffer::from_mono(DEMO_BREAK_NAME, sample_rate, &mono)
}

/// The demo from before `demo::demo_song`, kept for tests, benchmarks and pictures: showcases Braids, Analog, Beat-Synced Breakbeat Sampler,
/// and Renoise/M8 FX commands (ARP, TMB, PRB, OFS, RET, REV).
pub fn create_demo_project(sample_rate: u32) -> Project {
    let mut p = Project::default();
    p.name = "DEMO01".to_string();
    p.bpm = 132.0;

    // Sample 0: built-in 140 BPM breakbeat (synced to 16 lines so it locks cleanly to 132 BPM!)
    p.samples.push(make_demo_breakbeat(sample_rate));

    // Instrument 00: Braids CSAW Acid Bass
    p.instruments[0] = Instrument {
        name: "BR-BASS".to_string(),
        kind: InstrumentKind::Macrosynth,
        shape: 0, // CSAW
        timbre: 0x58,
        color: 0x70,
        env_attack: 0x02,
        env_hold: 0x08,
        env_decay: 0x68,
        filter_mode: FilterMode::LowPass,
        cutoff: 0x95,
        resonance: 0x58,
        volume: 0x88,
        pan: 0x80,
        delay_send: 0x18,
        mods: [
            Modulator {
                kind: ModKind::Envelope,
                dest: ModDest::Cutoff,
                amount: 64,
                rate: 0x01,
                decay: 0x45,
                ..Default::default()
            },
            Modulator::default(),
        ],
        ..Default::default()
    };

    // Instrument 01: Braids FM/BELL Lead
    p.instruments[1] = Instrument {
        name: "BR-BELL".to_string(),
        kind: InstrumentKind::Macrosynth,
        shape: 25, // FM
        timbre: 0x68,
        color: 0x54,
        env_attack: 0x02,
        env_hold: 0x0C,
        env_decay: 0x78,
        filter_mode: FilterMode::LowPass,
        cutoff: 0xD8,
        resonance: 0x20,
        volume: 0x70,
        pan: 0x94,
        chorus_send: 0x50,
        delay_send: 0x60,
        reverb_send: 0x58,
        ..Default::default()
    };

    // Instrument 02: Analog Pulse Arp
    p.instruments[2] = Instrument {
        name: "AN-PULS".to_string(),
        kind: InstrumentKind::Analog,
        oscs: [
            Osc { wave: OscWave::Pulse, level: 0xFF, tune: 0, fine: 0 },
            Osc { wave: OscWave::Saw, level: 0, tune: 0, fine: 0 },
            Osc { wave: OscWave::Saw, level: 0, tune: 0, fine: 0 },
        ],
        timbre: 0x40,
        color: 0x00,
        env_attack: 0x01,
        env_hold: 0x06,
        env_decay: 0x55,
        filter_mode: FilterMode::LowPass,
        cutoff: 0xC8,
        resonance: 0x28,
        volume: 0x62,
        pan: 0x68,
        delay_send: 0x50,
        reverb_send: 0x30,
        ..Default::default()
    };

    // Instrument 03: Renoise Beat-Synced Breakbeat Sampler!
    p.instruments[3] = Instrument {
        name: "SM-BRK".to_string(),
        kind: InstrumentKind::Sampler,
        sample_slot: Some(0),
        sample_name: "BRK140".to_string(),
        play_mode: SamplePlayMode::Forward,
        beat_sync: BeatSyncMode::Repitch,
        sync_lines: 16, // 16 lines = 1 bar locked to song BPM!
        slices: 16,     // 16 equal slices for SLC 00..0F chopping
        transpose_enabled: false, // keep breakbeats immune to global song transpose by default
        env_attack: 0x00,
        env_hold: 0xFF,
        env_decay: 0xFF,
        filter_mode: FilterMode::Off,
        cutoff: 0xFF,
        resonance: 0x00,
        volume: 0xA8,
        pan: 0x80,
        reverb_send: 0x18,
        ..Default::default()
    };

    // Track 0: Braids Bass (Chain 00 -> Phrase 00, Phrase 01)
    p.song[0][0] = 0;
    p.chains[0].rows[0].phrase = 0;
    p.chains[0].rows[1].phrase = 1;

    let bass_notes = [
        (0, 36, 0x70, FxSlot::new(FxCmd::Tmb, 0x40)),
        (2, 36, 0x55, FxSlot::EMPTY),
        (3, 48, 0x60, FxSlot::new(FxCmd::Tmb, 0x90)),
        (6, 39, 0x70, FxSlot::EMPTY),
        (8, 36, 0x70, FxSlot::new(FxCmd::Tmb, 0x55)),
        (10, 41, 0x68, FxSlot::new(FxCmd::Psl, 0x90)),
        (12, 43, 0x70, FxSlot::new(FxCmd::Tmb, 0xA8)),
        (14, 39, 0x58, FxSlot::new(FxCmd::Prb, 0xB0)),
    ];
    for &(step, note, vel, fx0) in &bass_notes {
        p.phrases[0].rows[step].note = note;
        p.phrases[0].rows[step].velocity = vel;
        p.phrases[0].rows[step].instrument = 0;
        p.phrases[0].rows[step].fx[0] = fx0;
        p.phrases[1].rows[step] = p.phrases[0].rows[step];
    }
    p.phrases[1].rows[14].note = 46;
    p.phrases[1].rows[15].note = 43;
    p.phrases[1].rows[15].instrument = 0;
    p.phrases[1].rows[15].fx[0] = FxSlot::new(FxCmd::Psl, 0x60);

    // Track 1: Braids FM Lead (Chain 01 -> Phrase 02)
    p.song[0][1] = 1;
    p.chains[1].rows[0].phrase = 2;
    let lead = [
        (0, 60, FxSlot::new(FxCmd::Clr, 0x48)),
        (3, 63, FxSlot::EMPTY),
        (6, 67, FxSlot::new(FxCmd::Vib, 0x43)),
        (10, 70, FxSlot::new(FxCmd::Clr, 0x90)),
        (12, 67, FxSlot::EMPTY),
        (14, 63, FxSlot::new(FxCmd::Prb, 0xC0)),
    ];
    for &(step, note, fx0) in &lead {
        p.phrases[2].rows[step].note = note;
        p.phrases[2].rows[step].velocity = 0x64;
        p.phrases[2].rows[step].instrument = 1;
        p.phrases[2].rows[step].fx[0] = fx0;
    }

    // Track 2: Analog Arp Chord (Chain 02 -> Phrase 03)
    p.song[0][2] = 2;
    p.chains[2].rows[0].phrase = 3;
    for &step in &[0usize, 4, 8, 12] {
        p.phrases[3].rows[step].note = if step == 8 { 53 } else if step == 12 { 55 } else { 48 };
        p.phrases[3].rows[step].velocity = 0x50;
        p.phrases[3].rows[step].instrument = 2;
        p.phrases[3].rows[step].fx[0] = FxSlot::new(FxCmd::Arp, 0x37); // minor triad arp
    }

    // Track 3: Beat-Synced Breakbeat Sampler with Renoise slice chops (Chain 03 -> Phrase 04, 05)
    p.song[0][3] = 3;
    p.chains[3].rows[0].phrase = 4;
    p.chains[3].rows[1].phrase = 5;
    // Phrase 04: straight 1-bar beat-synced breakbeat with subtle Decimort PreAmp warmth (FXO clears any latched FX)
    p.phrases[4].rows[0].note = 60;
    p.phrases[4].rows[0].velocity = 0x78;
    p.phrases[4].rows[0].instrument = 3;
    p.phrases[4].rows[0].fx[0] = FxSlot::new(FxCmd::Fxo, 0x00);
    p.phrases[4].rows[0].fx[1] = FxSlot::new(FxCmd::Pre, 0x38);
    // Phrase 05: chopped breakbeat with SLC + Roller Akai stretch + Echo throw!
    p.phrases[5].rows[0].note = 60;
    p.phrases[5].rows[0].velocity = 0x78;
    p.phrases[5].rows[0].instrument = 3;
    p.phrases[5].rows[8].note = 60;
    p.phrases[5].rows[8].instrument = 3;
    p.phrases[5].rows[8].fx[0] = FxSlot::new(FxCmd::Slc, 0x04); // snare slice
    p.phrases[5].rows[8].fx[1] = FxSlot::new(FxCmd::Eht, 0x90); // dub echo throw on snare
    p.phrases[5].rows[9].fx[0] = FxSlot::new(FxCmd::Eht, 0x00); // release throw (tail rings out!)
    p.phrases[5].rows[10].note = 60;
    p.phrases[5].rows[10].instrument = 3;
    p.phrases[5].rows[10].fx[0] = FxSlot::new(FxCmd::Slc, 0x02); // kick slice
    p.phrases[5].rows[12].note = 60;
    p.phrases[5].rows[12].instrument = 3;
    p.phrases[5].rows[12].fx[0] = FxSlot::new(FxCmd::Slc, 0x0C); // snare slice
    p.phrases[5].rows[12].fx[1] = FxSlot::new(FxCmd::Aka, 0x68); // Roller Akai cyclic stretch!
    p.phrases[5].rows[14].note = 60;
    p.phrases[5].rows[14].instrument = 3;
    p.phrases[5].rows[14].fx[0] = FxSlot::new(FxCmd::Aka, 0x00); // release Akai stretch
    p.phrases[5].rows[14].fx[1] = FxSlot::new(FxCmd::Slc, 0x0C);
    p.phrases[5].rows[14].fx[2] = FxSlot::new(FxCmd::Ret, 0x22); // retrigger roll!

    p
}

/// Loads an uncompressed PCM/Float WAV file (8/16/24/32-bit mono or stereo) into a stereo f32 SampleBuffer.
pub fn load_wav(path: &Path) -> io::Result<SampleBuffer> {
    let bytes = fs::read(path)?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not a WAV file"));
    }
    let mut pos = 12usize;
    let mut audio_fmt = 1u16;
    let mut channels = 1u16;
    let mut sample_rate = 44100u32;
    let mut bits_per_sample = 16u16;
    let mut pcm_data: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let data_start = pos + 8;
        let data_end = (data_start + size).min(bytes.len());
        if id == b"fmt " && size >= 16 && data_start + 16 <= bytes.len() {
            audio_fmt = u16::from_le_bytes([bytes[data_start], bytes[data_start + 1]]);
            channels = u16::from_le_bytes([bytes[data_start + 2], bytes[data_start + 3]]);
            sample_rate = u32::from_le_bytes(bytes[data_start + 4..data_start + 8].try_into().unwrap());
            bits_per_sample = u16::from_le_bytes([bytes[data_start + 14], bytes[data_start + 15]]);
        } else if id == b"data" {
            pcm_data = Some(&bytes[data_start..data_end]);
        }
        pos = data_start + size + (size & 1);
    }

    let raw = pcm_data.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing data chunk"))?;
    let bytes_per_sample = (bits_per_sample / 8) as usize;
    if bytes_per_sample == 0 || channels == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid WAV fmt"));
    }
    if !matches!((audio_fmt, bits_per_sample), (1, 8 | 16 | 24 | 32) | (3, 32)) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "unsupported WAV format"));
    }
    let frame_bytes = bytes_per_sample * channels as usize;
    let frames = raw.len() / frame_bytes;
    let mut out = Vec::with_capacity(frames * 2);

    let decode_sample = |slice: &[u8]| -> f32 {
        match (audio_fmt, bits_per_sample) {
            (1, 8) => (slice[0] as f32 - 128.0) / 128.0,
            (1, 16) => i16::from_le_bytes([slice[0], slice[1]]) as f32 / 32768.0,
            (1, 24) => {
                let v = (slice[0] as i32)
                    | ((slice[1] as i32) << 8)
                    | ((slice[2] as i8 as i32) << 16);
                v as f32 / 8388608.0
            }
            (1, 32) => {
                i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as f32 / 2147483648.0
            }
            (3, 32) => f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]),
            _ => 0.0,
        }
    };

    for f in 0..frames {
        let base = f * frame_bytes;
        let l = decode_sample(&raw[base..base + bytes_per_sample]);
        let r = if channels >= 2 {
            decode_sample(&raw[base + bytes_per_sample..base + 2 * bytes_per_sample])
        } else {
            l
        };
        out.push(l);
        out.push(r);
    }

    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("SAMPLE")
        .chars()
        .take(10)
        .collect::<String>()
        .to_uppercase();

    Ok(SampleBuffer {
        name,
        sample_rate,
        data: std::sync::Arc::new(out),
    })
}

/// Writes interleaved stereo f32 samples to a standard 16-bit PCM WAV file.
pub fn write_wav_stereo_i16(path: &Path, sample_rate: u32, stereo: &[f32]) -> io::Result<()> {
    let data_bytes = (stereo.len() * 2) as u32;
    let riff_size = 36 + data_bytes;
    let mut buf = Vec::with_capacity(44 + data_bytes as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&2u16.to_le_bytes()); // stereo
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 4).to_le_bytes());
    buf.extend_from_slice(&4u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in stereo {
        let q = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        buf.extend_from_slice(&q.to_le_bytes());
    }
    fs::write(path, buf)
}

/// Writes a table, as every kind of file keeps it.
pub(crate) fn write_table(out: &mut String, ti: usize, tbl: &Table) {
    if tbl.is_empty() {
        return;
    }
    for (ri, row) in tbl.rows.iter().enumerate() {
        if row.transpose != 0 || row.velocity != EMPTY_U8 || row.fx.iter().any(|f| !f.is_empty())
        {
            out.push_str(&format!(
                "TB {:02X} {:X} {} {:02X}",
                ti, ri, row.transpose, row.velocity
            ));
            for f in row.fx {
                out.push_str(&format!(" {} {:02X}", f.cmd.code(), f.val));
            }
            out.push('\n');
        }
    }
}

/// Writes an instrument, as every kind of file keeps it. A new setting goes here and in `read_instrument_line`.
pub(crate) fn write_instrument(out: &mut String, ii: usize, inst: &Instrument) {
    if inst.kind == InstrumentKind::None {
        return;
    }
    let kind_id = match inst.kind {
        InstrumentKind::None => 0,
        InstrumentKind::Macrosynth => 1,
        InstrumentKind::Sampler => 3,
        InstrumentKind::Chiptune => 4,
        InstrumentKind::Analog => 5,
        InstrumentKind::Rings => 6,
    };
    let sync_id = match inst.beat_sync {
        BeatSyncMode::Off => 0,
        BeatSyncMode::Repitch => 1,
    };
    let flt_id = match inst.filter_mode {
        FilterMode::Off => 0,
        FilterMode::LowPass => 1,
        FilterMode::HighPass => 2,
        FilterMode::BandPass => 3,
        FilterMode::LpHp => 4,
        FilterMode::LowPass24 => 5,
    };
    out.push_str(&format!(
        "IN {:02X} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}\n",
        ii,
        kind_id,
        inst.shape,
        inst.timbre,
        inst.color,
        sync_id,
        inst.sync_lines,
        inst.slices,
        inst.env_attack,
        inst.env_hold,
        inst.env_decay,
        flt_id,
        inst.cutoff,
        inst.resonance,
        inst.volume,
        inst.pan,
        inst.chorus_send,
        inst.delay_send,
        inst.reverb_send,
        if inst.transpose_enabled { 1 } else { 0 },
    ));
    if let Some(ref spath) = inst.sample_path {
        out.push_str(&format!("SP {:02X} {}\n", ii, spath));
    } else if inst.sample_slot.is_some() && inst.sample_name == DEMO_BREAK_NAME {
        // The built-in break has no file on disk, so record that it must be regenerated.
        out.push_str(&format!("SB {:02X}\n", ii));
    }
    if !inst.name.trim().is_empty() {
        out.push_str(&format!("INAME {:02X} {}\n", ii, inst.name.trim()));
    }
    out.push_str(&format!(
        "IX {:02X} {} {} {} {} {} {} 255 255", // a sample length and a dry level that nothing could change
        ii,
        inst.play_mode as u8,
        inst.transpose,
        inst.default_table,
        inst.fine_tune,
        inst.base_note,
        inst.sample_start,
    ));
    for m in &inst.mods {
        out.push_str(&format!(
            " {} {} {} {} {}",
            m.kind as u8, m.dest as u8, m.amount, m.rate, m.decay
        ));
    }
    out.push('\n');
    // Sustain and release of the volume envelope, then of each modulator's
    let [m1, m2] = &inst.mods;
    let ev = [inst.env_sustain, inst.env_release, m1.sustain, m1.release, m2.sustain, m2.release];
    if ev != [0; 6] {
        out.push_str(&format!("EV {:02X}", ii));
        for v in ev {
            out.push_str(&format!(" {}", v));
        }
        out.push('\n');
    }
    if inst.oscs != Osc::DEFAULT {
        out.push_str(&format!("OS {:02X}", ii));
        for o in &inst.oscs {
            out.push_str(&format!(" {} {} {} {}", o.wave as u8, o.level, o.tune, o.fine));
        }
        out.push('\n');
    }
    if inst.fm != [0; 2] {
        out.push_str(&format!("FM {:02X} {} {}\n", ii, inst.fm[0], inst.fm[1]));
    }
    if (inst.damp, inst.position) != (Instrument::DAMP, Instrument::POSITION) {
        out.push_str(&format!("RG {:02X} {} {}\n", ii, inst.damp, inst.position));
    }
    if inst.harmonic != Instrument::HARMONIC {
        out.push_str(&format!("HM {:02X} {}\n", ii, inst.harmonic));
    }
    if !inst.slice_starts.is_empty() {
        out.push_str(&format!("SL {:02X}", ii));
        for s in &inst.slice_starts {
            out.push_str(&format!(" {:06X}", s));
        }
        out.push('\n');
    }
    for (i, s) in inst.slice_shapes.iter().take(inst.slices as usize).enumerate() {
        if *s != SliceShape::default() {
            out.push_str(&format!(
                "SS {:02X} {:02X} {} {} {} {} {}\n",
                ii, i, s.stop as u8, s.reverse as u8, s.volume, s.pitch, s.fade
            ));
        }
    }
    if inst.has_loop_points() {
        out.push_str(&format!("LP {:02X} {:06X} {:06X}\n", ii, inst.loop_start, inst.loop_end));
    }
}

/// Writes beside the target, then renames, so losing power mid-save can't truncate a file.
pub(crate) fn write_text(path: &Path, text: &str) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    {
        let mut f = fs::File::create(&tmp)?;
        io::Write::write_all(&mut f, text.as_bytes())?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)
}

/// Saves a project in a clean, versioned plain-text `.dtr` format.
pub fn save_project(project: &Project, path: &Path) -> io::Result<()> {
    save_autosave(project, path, None, None)
}

/// As `save_project`, and notes what would otherwise be forgotten: the newer version that the song came
/// from, and the file it's usually saved to.
pub fn save_autosave(project: &Project, path: &Path, newer: Option<u32>, home: Option<&Path>) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new(""));
    let mut out = String::new();
    out.push_str(&format!("DOMTRACKER {FORMAT_VERSION}\n"));
    if let Some(version) = newer {
        out.push_str(&format!("NEWER {version}\n"));
    }
    if let Some(home) = home {
        out.push_str(&format!("HOME {}\n", path_from(dir, home)));
    }
    out.push_str(&format!("NAME {}\n", project.name));
    out.push_str(&format!("BPM {:.2}\n", project.bpm));
    out.push_str(&format!("TRANSPOSE {}\n", project.transpose));
    out.push_str(&format!("OUTVOL {}\n", project.mixer.master_volume));
    out.push_str(&format!("PLAYTIME {}\n", project.playtime_secs));

    for r in 0..SONG_ROWS {
        if project.song[r].iter().any(|&c| c != EMPTY_U8) {
            out.push_str(&format!("SONG {:02X}", r));
            for t in 0..TRACK_COUNT {
                out.push_str(&format!(" {:02X}", project.song[r][t]));
            }
            out.push('\n');
        }
    }

    for (ci, chain) in project.chains.iter().enumerate() {
        if chain.is_empty() {
            continue;
        }
        for (ri, row) in chain.rows.iter().enumerate() {
            if row.phrase != EMPTY_U8 || row.transpose != 0 {
                out.push_str(&format!(
                    "CH {:02X} {:X} {:02X} {}\n",
                    ci, ri, row.phrase, row.transpose
                ));
            }
        }
    }

    for (pi, phrase) in project.phrases.iter().enumerate() {
        if phrase.is_empty() {
            continue;
        }
        for (ri, row) in phrase.rows.iter().enumerate() {
            if row.note != EMPTY_U8
                || row.velocity != EMPTY_U8
                || row.instrument != EMPTY_U8
                || row.fx.iter().any(|f| !f.is_empty())
            {
                out.push_str(&format!(
                    "PH {:02X} {:X} {:02X} {:02X} {:02X}",
                    pi, ri, row.note, row.velocity, row.instrument
                ));
                for f in row.fx {
                    out.push_str(&format!(" {} {:02X}", f.cmd.code(), f.val));
                }
                out.push('\n');
            }
        }
    }

    for (ti, tbl) in project.tables.iter().enumerate() {
        write_table(&mut out, ti, tbl);
    }

    for (ii, inst) in project.instruments.iter().enumerate() {
        match &inst.sample_path {
            Some(wav) => {
                let sample_path = Some(path_from(dir, Path::new(wav)));
                write_instrument(&mut out, ii, &Instrument { sample_path, ..inst.clone() });
            }
            None => write_instrument(&mut out, ii, inst),
        }
    }

    for (gi, groove) in project.grooves.iter().enumerate() {
        if *groove != Groove::default() {
            out.push_str(&format!("GR {:02X}", gi));
            for s in groove.steps {
                out.push_str(&format!(" {}", s));
            }
            out.push('\n');
        }
    }

    let mx = &project.mixer;
    out.push_str("MX");
    for v in mx.track_volume {
        out.push_str(&format!(" {}", v));
    }
    out.push_str(&format!(
        " {} {} {} {} {}\n",
        mx.chorus_depth, mx.delay_time, mx.delay_feedback, mx.reverb_size, mx.reverb_damp
    ));
    // A line of its own, which older versions skip
    if mx.track_pan != [0x80; TRACK_COUNT] {
        out.push_str("TP");
        for v in mx.track_pan {
            out.push_str(&format!(" {v}"));
        }
        out.push('\n');
    }
    if !mx.ducking_is_default() {
        out.push_str("DK");
        for v in mx.duck_by.iter().chain(&mx.duck_amount) {
            out.push_str(&format!(" {v}"));
        }
        out.push('\n');
    }

    write_text(path, &out)
}

/// Bundles the project and copies/exports every used sample into a self-contained folder:
/// `<bundle_dir>/<NAME>.dtr` + `<bundle_dir>/samples/<sample>.wav` with portable relative paths.
pub fn bundle_project(project: &Project, bundle_dir: &Path) -> io::Result<std::path::PathBuf> {
    let samples_dir = bundle_dir.join("samples");
    fs::create_dir_all(&samples_dir)?;

    let mut bundled = project.clone();
    for (ii, inst) in bundled.instruments.iter_mut().enumerate() {
        if inst.kind != InstrumentKind::Sampler {
            continue;
        }
        let Some(slot) = inst.sample_slot else {
            continue;
        };
        let Some(buf) = project.samples.get(slot as usize) else {
            continue;
        };
        let safe_name: String = buf
            .name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect();
        let file_name = format!(
            "{:02X}_{}.wav",
            ii,
            if safe_name.is_empty() { "SAMPLE" } else { &safe_name }
        );
        let dst_wav = samples_dir.join(&file_name);
        if let Some(ref src_path) = inst.sample_path {
            let src = Path::new(src_path);
            if src.is_file() && dst_wav.exists() && fs::canonicalize(src)? == fs::canonicalize(&dst_wav)? {
                // Copying a file onto itself would empty it
            } else if src.is_file() {
                fs::copy(src, &dst_wav)?;
            } else {
                write_wav_stereo_i16(&dst_wav, buf.sample_rate, &buf.data)?;
            }
        } else {
            write_wav_stereo_i16(&dst_wav, buf.sample_rate, &buf.data)?;
        }
        inst.sample_path = Some(dst_wav.to_string_lossy().into_owned());
    }

    let safe_proj: String = bundled
        .name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let dtr_name = format!("{}.dtr", if safe_proj.is_empty() { "UNTITLED" } else { &safe_proj });
    let dtr_path = bundle_dir.join(dtr_name);
    save_project(&bundled, &dtr_path)?;
    Ok(dtr_path)
}

/// What to tell someone who has just opened a song.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoadReport {
    pub missing: Vec<MissingSample>,
    /// The version the song was made with, if that's newer than `FORMAT_VERSION`.
    pub newer_version: Option<u32>,
    /// How many instruments had their sample found somewhere else. See `relink::open_song`.
    pub relinked: usize,
    /// The file an autosaved song is usually saved to.
    pub home: Option<PathBuf>,
}

/// Loads a `.dtr` text project file (resolving relative sample paths against the `.dtr` folder).
pub fn load_project(path: &Path) -> io::Result<Project> {
    load_project_report(path).map(|(project, _)| project)
}

/// As `load_project`, and says what is missing from the song.
pub fn load_project_report(path: &Path) -> io::Result<(Project, LoadReport)> {
    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let not_a_song = || io::Error::new(io::ErrorKind::InvalidData, "NOT A DOMTRACKER SONG");
    let text = String::from_utf8(fs::read(path)?).map_err(|_| not_a_song())?;
    let mut header = text.lines().next().unwrap_or("").split_whitespace();
    let version = match (header.next(), header.next().map(str::parse::<u32>)) {
        (Some("DOMTRACKER"), Some(Ok(version))) => version,
        _ => return Err(not_a_song()),
    };
    let mut report = LoadReport {
        newer_version: Some(version).filter(|&v| v > FORMAT_VERSION),
        ..Default::default()
    };
    let mut p = Project::default();
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.is_empty() {
            continue;
        }
        match parts[0] {
            "NAME" if parts.len() >= 2 => p.name = parts[1].to_string(),
            "BPM" if parts.len() >= 2 => {
                if let Ok(b) = parts[1].parse::<f32>() {
                    p.bpm = b.clamp(40.0, 300.0);
                }
            }
            "TRANSPOSE" if parts.len() >= 2 => {
                if let Ok(tr) = parts[1].parse::<i8>() {
                    p.transpose = tr.clamp(-24, 24);
                }
            }
            "OUTVOL" if parts.len() >= 2 => {
                if let Ok(v) = parts[1].parse::<u8>() {
                    p.mixer.master_volume = v;
                }
            }
            "PLAYTIME" if parts.len() >= 2 => {
                if let Ok(s) = parts[1].parse::<u64>() {
                    p.playtime_secs = s;
                }
            }
            "SONG" if parts.len() >= 2 + TRACK_COUNT => {
                if let Ok(r) = usize::from_str_radix(parts[1], 16) {
                    if r < SONG_ROWS {
                        for t in 0..TRACK_COUNT {
                            if let Ok(c) = u8::from_str_radix(parts[2 + t], 16) {
                                p.song[r][t] = c;
                            }
                        }
                    }
                }
            }
            "CH" if parts.len() >= 5 => {
                if let (Ok(ci), Ok(ri), Ok(ph), Ok(tr)) = (
                    usize::from_str_radix(parts[1], 16),
                    usize::from_str_radix(parts[2], 16),
                    u8::from_str_radix(parts[3], 16),
                    parts[4].parse::<i8>(),
                ) {
                    if ci < p.chains.len() && ri < 16 {
                        p.chains[ci].rows[ri].phrase = ph;
                        p.chains[ci].rows[ri].transpose = tr;
                    }
                }
            }
            "PH" if parts.len() >= 6 + FX_COLS * 2 => {
                if let (Ok(pi), Ok(ri), Ok(note), Ok(vel), Ok(inst)) = (
                    usize::from_str_radix(parts[1], 16),
                    usize::from_str_radix(parts[2], 16),
                    u8::from_str_radix(parts[3], 16),
                    u8::from_str_radix(parts[4], 16),
                    u8::from_str_radix(parts[5], 16),
                ) {
                    if pi < p.phrases.len() && ri < PHRASE_STEPS {
                        let row = &mut p.phrases[pi].rows[ri];
                        row.note = note;
                        row.velocity = vel;
                        row.instrument = inst;
                        for c in 0..FX_COLS {
                            let val = u8::from_str_radix(parts[7 + c * 2], 16).unwrap_or(0);
                            row.fx[c] = FxSlot::from_file(parts[6 + c * 2], val);
                        }
                    }
                }
            }
            "GR" if parts.len() >= 2 + GROOVE_STEPS => {
                if let Ok(gi) = usize::from_str_radix(parts[1], 16) {
                    if gi < p.grooves.len() {
                        for (s, v) in p.grooves[gi].steps.iter_mut().zip(&parts[2..]) {
                            *s = v.parse().unwrap_or(0);
                        }
                    }
                }
            }
            "MX" if parts.len() >= 6 + TRACK_COUNT => {
                let mx = &mut p.mixer;
                for (v, s) in mx.track_volume.iter_mut().zip(&parts[1..]) {
                    *v = s.parse().unwrap_or(*v);
                }
                let f = &parts[1 + TRACK_COUNT..];
                mx.chorus_depth = f[0].parse().unwrap_or(mx.chorus_depth);
                mx.delay_time = f[1].parse().unwrap_or(mx.delay_time);
                mx.delay_feedback = f[2].parse().unwrap_or(mx.delay_feedback);
                mx.reverb_size = f[3].parse().unwrap_or(mx.reverb_size);
                mx.reverb_damp = f[4].parse().unwrap_or(mx.reverb_damp);
            }
            "TP" if parts.len() > TRACK_COUNT => {
                for (v, s) in p.mixer.track_pan.iter_mut().zip(&parts[1..]) {
                    *v = s.parse().unwrap_or(*v);
                }
            }
            "DK" if parts.len() > TRACK_COUNT * 2 => {
                let (by, amount) = parts[1..].split_at(TRACK_COUNT);
                for (t, (by, amount)) in by.iter().zip(amount).enumerate() {
                    let by = by.parse().unwrap_or(0);
                    p.mixer.duck_by[t] = if by as usize > TRACK_COUNT || by as usize == t + 1 { 0 } else { by };
                    p.mixer.duck_amount[t] = amount.parse().unwrap_or(p.mixer.duck_amount[t]);
                }
            }
            "SP" if parts.len() >= 3 => {
                if let Ok(ii) = usize::from_str_radix(parts[1], 16) {
                    if ii < p.instruments.len() {
                        if let Some(rest) = line.get(6..) {
                            let path_str = rest.trim().to_string();
                            if !path_str.is_empty() {
                                let candidate = Path::new(&path_str);
                                let resolved = if candidate.is_absolute() {
                                    candidate.to_path_buf()
                                } else if candidate.has_root() {
                                    base_dir.join(candidate) // from another kind of computer
                                } else {
                                    full_path(&base_dir.join(candidate))
                                };
                                if let Ok(buf) = load_wav(&resolved) {
                                    let sname = buf.name.clone();
                                    let slot = p.add_sample(buf);
                                    p.instruments[ii].sample_slot = Some(slot);
                                    p.instruments[ii].sample_name = sname;
                                }
                                // Keep the resolved path so re-saving elsewhere still finds the WAV.
                                p.instruments[ii].sample_path =
                                    Some(resolved.to_string_lossy().into_owned());
                            }
                        }
                    }
                }
            }
            // An autosave of a song from a newer version
            "NEWER" if parts.len() >= 2 => {
                report.newer_version = parts[1].parse().ok().filter(|&v| v > FORMAT_VERSION);
            }
            "HOME" if parts.len() >= 2 => report.home = Some(full_path(&base_dir.join(line.trim()[4..].trim()))),
            _ => read_instrument_line(&mut p, &parts),
        }
    }
    report.missing = missing_samples(&p);
    Ok((p, report))
}

/// Reads a line that `write_table` or `write_instrument` wrote, except for `SP`. Ignores any other.
pub(crate) fn read_instrument_line(p: &mut Project, parts: &[&str]) {
    match parts[0] {
        "TB" if parts.len() >= 5 + FX_COLS * 2 => {
            if let (Ok(ti), Ok(ri), Ok(tr), Ok(vel)) = (
                usize::from_str_radix(parts[1], 16),
                usize::from_str_radix(parts[2], 16),
                parts[3].parse::<i8>(),
                u8::from_str_radix(parts[4], 16),
            ) {
                if ti < p.tables.len() && ri < TABLE_STEPS {
                    let row = &mut p.tables[ti].rows[ri];
                    row.transpose = tr;
                    row.velocity = vel;
                    for c in 0..FX_COLS {
                        let val = u8::from_str_radix(parts[6 + c * 2], 16).unwrap_or(0);
                        row.fx[c] = FxSlot::from_file(parts[5 + c * 2], val);
                    }
                }
            }
        }
        "IN" if parts.len() >= 20 => {
            if let Ok(ii) = usize::from_str_radix(parts[1], 16) {
                if ii < p.instruments.len() {
                    let inst = &mut p.instruments[ii];
                    inst.kind = match parts[2].parse::<u8>().unwrap_or(0) {
                        1 => InstrumentKind::Macrosynth,
                        3 => InstrumentKind::Sampler,
                        4 => InstrumentKind::Chiptune,
                        5 => InstrumentKind::Analog,
                        6 => InstrumentKind::Rings,
                        _ => InstrumentKind::None,
                    };
                    inst.shape = parts[3].parse().unwrap_or(0);
                    inst.timbre = parts[4].parse().unwrap_or(0x80);
                    inst.color = parts[5].parse().unwrap_or(0x80);
                    inst.beat_sync = if parts[6].parse::<u8>().unwrap_or(0) == 1 {
                        BeatSyncMode::Repitch
                    } else {
                        BeatSyncMode::Off
                    };
                    inst.sync_lines = parts[7].parse().unwrap_or(16);
                    inst.slices = parts[8].parse().unwrap_or(0);
                    inst.env_attack = parts[9].parse().unwrap_or(2);
                    inst.env_hold = parts[10].parse().unwrap_or(16);
                    inst.env_decay = parts[11].parse().unwrap_or(0x90);
                    inst.filter_mode = match parts[12].parse::<u8>().unwrap_or(1) {
                        0 => FilterMode::Off,
                        1 => FilterMode::LowPass,
                        2 => FilterMode::HighPass,
                        3 => FilterMode::BandPass,
                        5 => FilterMode::LowPass24,
                        _ => FilterMode::LpHp,
                    };
                    inst.cutoff = parts[13].parse().unwrap_or(0xFF);
                    inst.resonance = parts[14].parse().unwrap_or(0);
                    inst.volume = parts[15].parse().unwrap_or(0xA0);
                    inst.pan = parts[16].parse().unwrap_or(0x80);
                    inst.chorus_send = parts[17].parse().unwrap_or(0);
                    inst.delay_send = parts[18].parse().unwrap_or(0);
                    inst.reverb_send = parts[19].parse().unwrap_or(0);
                    inst.transpose_enabled = if parts.len() >= 21 {
                        parts[20].parse::<u8>().unwrap_or(1) != 0
                    } else {
                        inst.kind != InstrumentKind::Sampler
                    };
                }
            }
        }
        "SB" if parts.len() >= 2 => {
            if let Ok(ii) = usize::from_str_radix(parts[1], 16) {
                if ii < p.instruments.len() {
                    let slot = p.add_sample(make_demo_breakbeat(DEMO_BREAK_RATE));
                    p.instruments[ii].sample_slot = Some(slot);
                    p.instruments[ii].sample_name = DEMO_BREAK_NAME.to_string();
                }
            }
        }
        "INAME" if parts.len() >= 3 => {
            if let Ok(ii) = usize::from_str_radix(parts[1], 16) {
                if ii < p.instruments.len() {
                    p.instruments[ii].name = parts[2..].join(" ");
                }
            }
        }
        "IX" if parts.len() >= 20 => {
            if let Ok(ii) = usize::from_str_radix(parts[1], 16) {
                if ii < p.instruments.len() {
                    let inst = &mut p.instruments[ii];
                    inst.play_mode =
                        SamplePlayMode::Forward.step(parts[2].parse::<u8>().unwrap_or(0) as i32);
                    inst.transpose = parts[3].parse().unwrap_or(0);
                    inst.default_table = parts[4].parse().unwrap_or(EMPTY_U8);
                    inst.fine_tune = parts[5].parse().unwrap_or(0);
                    inst.base_note = parts[6].parse().unwrap_or(60);
                    inst.sample_start = parts[7].parse().unwrap_or(0);
                    for (mi, m) in inst.mods.iter_mut().enumerate() {
                        let f = &parts[10 + mi * 5..15 + mi * 5];
                        m.kind = ModKind::Off.step(f[0].parse::<u8>().unwrap_or(0) as i32);
                        m.dest = ModDest::Off.step(f[1].parse::<u8>().unwrap_or(0) as i32);
                        m.amount = f[2].parse().unwrap_or(0);
                        m.rate = f[3].parse().unwrap_or(0);
                        m.decay = f[4].parse().unwrap_or(0);
                    }
                }
            }
        }
        // Older versions skip this, so their envelopes fade to silence and stop at once
        "EV" if parts.len() >= 8 => {
            if let Ok(ii) = usize::from_str_radix(parts[1], 16) {
                if ii < p.instruments.len() {
                    let v = |i: usize| parts[2 + i].parse().unwrap_or(0);
                    let inst = &mut p.instruments[ii];
                    (inst.env_sustain, inst.env_release) = (v(0), v(1));
                    for (mi, m) in inst.mods.iter_mut().enumerate() {
                        (m.sustain, m.release) = (v(2 + mi * 2), v(3 + mi * 2));
                    }
                }
            }
        }
        "OS" if parts.len() >= 14 => {
            if let Ok(ii) = usize::from_str_radix(parts[1], 16) {
                if ii < p.instruments.len() {
                    for (o, f) in p.instruments[ii].oscs.iter_mut().zip(parts[2..].chunks(4)) {
                        let signed = |s: &str, max: i8| s.parse().unwrap_or(0i8).clamp(-max, max);
                        *o = Osc {
                            wave: OscWave::from_index(f[0].parse().unwrap_or(0)),
                            level: f[1].parse().unwrap_or(0),
                            tune: signed(f[2], Osc::MAX_TUNE),
                            fine: signed(f[3], Osc::MAX_FINE),
                        };
                    }
                }
            }
        }
        // Oscillators bending each other; older versions skip this and play them plain
        "FM" if parts.len() >= 4 => {
            if let Ok(ii) = usize::from_str_radix(parts[1], 16) {
                if ii < p.instruments.len() {
                    p.instruments[ii].fm = [parts[2].parse().unwrap_or(0), parts[3].parse().unwrap_or(0)];
                }
            }
        }
        // What only the Plaits models have; older versions don't have those either
        "HM" if parts.len() >= 3 => {
            if let Ok(ii) = usize::from_str_radix(parts[1], 16) {
                if let Some(inst) = p.instruments.get_mut(ii) {
                    inst.harmonic = parts[2].parse().unwrap_or(Instrument::HARMONIC);
                }
            }
        }
        // How long Rings rings, and where it's struck
        "RG" if parts.len() >= 4 => {
            if let Ok(ii) = usize::from_str_radix(parts[1], 16) {
                if let Some(inst) = p.instruments.get_mut(ii) {
                    inst.damp = parts[2].parse().unwrap_or(Instrument::DAMP);
                    inst.position = parts[3].parse().unwrap_or(Instrument::POSITION);
                }
            }
        }
        // Slices with their own starts; older versions skip this and cut equal ones instead
        "SL" if parts.len() >= 3 => {
            let starts: Result<Vec<u32>, _> =
                parts[2..].iter().map(|s| u32::from_str_radix(s, 16)).collect();
            if let (Ok(ii), Ok(starts)) = (usize::from_str_radix(parts[1], 16), starts) {
                if ii < p.instruments.len() && starts.windows(2).all(|w| w[0] < w[1]) {
                    p.instruments[ii].set_slice_starts(starts);
                }
            }
        }
        // How a slice plays; older versions skip this and play it as recorded
        "SS" if parts.len() >= 8 => {
            if let (Ok(ii), Ok(i)) = (usize::from_str_radix(parts[1], 16), u8::from_str_radix(parts[2], 16)) {
                if ii < p.instruments.len() && (i as usize) < MAX_SLICES {
                    let signed = |s: &str, max: i8| s.parse().unwrap_or(0i8).clamp(-max, max);
                    let shape = SliceShape {
                        stop: parts[3] == "1",
                        reverse: parts[4] == "1",
                        volume: parts[5].parse().unwrap_or(0x80),
                        pitch: signed(parts[6], SliceShape::MAX_PITCH),
                        fade: signed(parts[7], SliceShape::MAX_FADE),
                    };
                    p.instruments[ii].set_slice_shape(i, shape);
                }
            }
        }
        // Loop points; older versions skip this and loop the whole sample
        "LP" if parts.len() >= 4 => {
            let frame = |s: &str| u32::from_str_radix(s, 16);
            if let (Ok(ii), Ok(start), Ok(end)) =
                (usize::from_str_radix(parts[1], 16), frame(parts[2]), frame(parts[3]))
            {
                if ii < p.instruments.len() {
                    (p.instruments[ii].loop_start, p.instruments[ii].loop_end) = (start, end);
                }
            }
        }
        _ => {}
    }
}
