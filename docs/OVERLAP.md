# What overlaps, and what only one thing can do

The first step of the [overlap check](TODO.md). It covers every instrument, model and command. **Dom's decision:** only `WAVSYNTH` goes, and `ANALOG` gets a triangle wave. Everything else stays, whatever the suggestions below say.

The measurements and recordings are from before that change, so they still include `WAVSYNTH`, and `ANALOG` has no triangle in them.

## How it was measured

Every model was played at C-2 and C-4 across a grid of its controls, 10,073 settings in all, with the filter off. Each setting was compared with every other model's by its spectrum at three moments, ignoring loudness. Effects were compared the same way on the built-in break and on a saw riff.

The result is a distance in dB: **under 2 is as good as the same, around 4 is close, and 8 or more is a different sound.** It can't say what matters to the ear, and a coarse grid can miss a closer match, so a big number is weaker evidence than a small one.

**To listen:** `overlap-check` in the project folder has 60 WAV files, 39 of synths and 21 of effects. Each plays one sound, half a second of silence, then its closest match at the same loudness. `S1` below is `synth 01`, and `E1` is `effect 01`. Git ignores the folder.

CPU cost isn't a reason to remove anything here: on a PC, one track of any WAVSYNTH, Braids or ANALOG sound costs 0.1 to 0.25%.

## Real overlaps, strongest first

| What | Finding | Suggestion |
| --- | --- | --- |
| `WAVSYNTH` `PULSE`, `SAW`, `SUPRSAW`, `SINE` | `ANALOG` makes all four: distance 0.0, 0.6, 1.5 and 2.4. `SAW` is a saw with the sub, `SUPRSAW` is three saws with `FINE` apart, and `SINE` is `FM 2>1` (S1, S2, S4, S7) | **Done:** removed, and `ANALOG` has a triangle wave. See below for what was lost |
| `SLK` | The same stretch as `AKA` with an 80 ms grain, plus a flanger that `JET 6B` matches. `SLK 0F` and `AKA 20` with `JET 6B` are 0.8 apart. Stretched, the pairs measure 6.1 to 7.7, as the two commands' speeds don't line up, so go by ear (E3 to E5) | If they sound alike, **remove `SLK`**, unless one slot, its lighter flanger or the `SILK` pad on PERFORM is worth a command |
| `SAW x3`, `SQ x3`, `SINE x3` | `ANALOG` with three of that wave and the same `TUNE`: 0.2 to 3.9 at 15 settings tried (S15, S16, S18) | Remove from `MACROSYN`. `TMB` and `CLR` tune them more easily than `TN2` and `TN3`, which is the one reason to keep them |
| `CSAW` | Within 2.1 of a plain `ANALOG` saw at nine settings in ten, so its notch hardly shows (S11) | Listen first. Remove if it's just a saw to you |
| `SAW/SQ`, `SUB SQ`, `SUB SAW` | Mostly `ANALOG` with a saw, a pulse and a sub (S12, S13). `SUB SQ` and `SUB SAW` are also close to each other (S14) | Keep one of the two `SUB`s at most |
| `NESTRI` | 1.1 from `GBWAVE` set to its triangle (S38) | Keep: it's what people look for in a NES |
| `GBPULSE`, `NESPULSE` | 0.6 apart without their sweeps, and 1.6 from `WAVSYNTH`'s `PULSE` (S35, S36). Only the sweeps differ | Keep both, for the same reason |
| `DLY` and `EHT`, `RVB` and `RVT` | The same sound: 0.2 and 1.0 (E1, E2). They differ in how long they last. `DLY` and `RVB` end with the note and replace the instrument's send. `EHT` and `RVT` stay on until `00` and add to it | Keep all four. PERFORM needs the throws, and a send that ends with its note needs the others |
| `SKP` every 2nd step, at 1/16 or 1/32 | `GAT 07` and `GAT 47`: 4.4 and 1.2 (E6, E7) | Keep both. `SKP` also drops every 3rd or 4th, and `GAT` changes the length of the gaps |

### What removing WAVSYNTH loses

- **`RING`:** nothing else comes near it. `MACROSYN`'s `RING` multiplies three sines, not two (17.5, S8).
- **`FOLD`:** its nearest match is 10.5 away at the middle settings (S9, S10).
- **`NOISE` slowed down:** 4.8 from `NESNOISE` and 5.9 from `MACROSYN`'s `NOISE` at `CLR C0` (S5, S6).
- **`TRI`:** `MACROSYN`'s `FOLD` comes close at most settings (2.8), and `ANALOG`'s new triangle covers it unfolded (S3).
- **Detune on one control:** `TMB`, `TSL` and a modulator all move `SUPRSAW`'s detune. On `ANALOG` it takes `FN2` and `FN3`, and no modulator reaches them.

## Look alike, but aren't

| What | Why both are needed |
| --- | --- |
| `PLUCK` and `BELL` beside `RINGS` | 11.5 and 22.3 apart (S23, S24). `PLUCK` is three voices, so its notes overlap. `BELL` has fixed partials that don't depend on where it's struck |
| `KICK`, `SNARE`, `CYMBAL` beside `KICK 2`, `SNARE 2`, `HIHAT` | 9.6, 8.6 and 6.9 (S25 to S27). `CYMBAL` and `HIHAT` are the closest pair |
| `WT x4`, `CHORD`, `STRINGS`, `CHIP` | 8.4 to 12.9 (S29 to S31). `WT x4` has other chords and waves. `CHORD` and `CHIP` match only where both play plain squares |
| `FM`, `FB FM`, `WT FM`, and `ANALOG`'s FM | 12 or more (S20 to S22). `ANALOG` has no feedback, and the Braids ratios aren't whole semitones |
| `VOWEL`, `VOW FOF`, `SPEECH` | 7.2 at the closest (S32). Only `SPEECH` says words |
| `ZLPF`, `ZPKF`, `ZBPF`, `ZHPF` beside an instrument's `FILTER` | Their cutoff follows the note. The `FILTER`'s doesn't |
| `CMB` and `RSN`, with `CMF` and `RSD` | 7.6, and 10.5 when they ring longer (E9, E10). One buzzes, the other rings like a bell. `CMF` and `RSD` are the only way to set how long |
| `RET` and `STU` | A plain snare roll is 3.7 apart (E11). But `RET` starts the instrument again and can fade the hits (11.9, E12), and `STU` repeats the whole track, effects included |
| `STU`, `RPT`, `DBL`, `RLS` | 10.9 or more (E13 to E16). Only `RPT` changes pitch each time, only `DBL` plays faster, and only `RLS` slows down |
| `TPS`, `HLF`, `AKA` | 14.5 or more (E17, E18). `TPS` stops, `HLF` lowers the pitch, and `AKA` keeps it |
| `LPS` and `FLT` | 13.7 (E19). `FLT` needs the instrument's `FILTER` on and starts over with each note. `LPS` runs across notes. `HPS` is the only highpass sweep |
| `GAT` and `PCH` | One goes silent, the other moves sideways |
| `CHO` and `DET` | Close on a riff, 2.9 (E20). `CHO` is shared and mild, and `DET` goes wide, as far as 50 cents |
| `PRE` and `DRV` | 7.8 (E21). `PRE` gets louder and clips hard. `DRV` keeps its level and has a tone control |

## Instruments and models

"Nearest" is the model that copies it best, and the median distance across its settings.

### ANALOG, RINGS and SAMPLER

| What | Only it can |
| --- | --- |
| `ANALOG` | Mix three oscillators and a sub, each with its own wave, level and tuning, with FM between them, and change all of that from a phrase |
| `RINGS` `MODAL` | Ring like a struck bar, plate or bowl, with the strike moved along it |
| `RINGS` `STRING` | Play a string from nylon to stiff metal |
| `RINGS` `SYMPATH` | Set three other strings ringing along |
| `SAMPLER` | Play recordings, slices and loops |

### WAVSYNTH (removed)

| Model | Nearest | Only it can |
| --- | --- | --- |
| `PULSE` | `ANALOG` 0.0 | Nothing |
| `SAW` | `ANALOG` 0.6 | Nothing |
| `TRI` | `FOLD` 2.8 | Be a plain triangle that folds from one control |
| `SINE` | `ANALOG` 2.4 | Pick a whole-number FM ratio with `CLR` |
| `NOISE` | `QMARK` 4.5 | Slow its noise down without a pitch |
| `SUPRSAW` | `ANALOG` 1.5 | Detune with one control |
| `RING` | 14.2 | Ring-modulate two sines |
| `FOLD` | `ANALOG` 5.3 | Fold a sine with a softer layer over it |

### CHIPTUNE

| Channel | Nearest | Only it can |
| --- | --- | --- |
| `GBPULSE` | `SAW/SQ` 0.4 | Do the Game Boy pitch sweep |
| `GBWAVE` | `SAW/SQ` 5.0 | Play the 4-bit waves |
| `GBNOISE` | `NESNOISE` 3.3 | Play the short 7-bit noise |
| `NESPULSE` | `GBPULSE` 0.6 | Do the NES pitch sweep |
| `NESTRI` | `GBWAVE` 1.1 | Nothing |
| `NESNOISE` | `GBNOISE` 3.3 | Play the 93-step metallic noise |
| `NESDPCM` | 10.7 | Play 1-bit drums |
| `NESSAW` | `ANALOG` 3.2 | Overflow into a harsher saw, from `TMB 43` |

### MACROSYN: Braids

| Model | Nearest | Only it can |
| --- | --- | --- |
| `00 CSAW` | `GBWAVE` 1.1, `ANALOG` 1.5 | Cut a notch in a saw |
| `01 MORPH` | `SAW/SQ` 4.2 | Blend triangle, saw, square and pulse on one control, then overdrive them |
| `02 SAW/SQ` | `ANALOG` 4.0 | Bend a saw's phase |
| `03 FOLD` | `ZLPF` 8.3 | Fold a sine or a triangle, or a mix |
| `04 BUZZ` | `WT FM` 7.4 | Set the number of harmonics |
| `05 SUB SQ` | `ANALOG` 3.9 | Move between subs one and two octaves down on one control |
| `06 SUB SAW` | `SUB SQ` 3.6 | The same, with a bent saw |
| `07 SYNC SQ` | `ANALOG` 4.8 | Hard sync with squares |
| `08 SYNC SAW` | `SAW/SQ` 3.3 | Hard sync with saws. The close matches are where the sync is low |
| `09 SAW x3` | `ANALOG`, with the same tuning | Nothing |
| `0A SQ x3` | `ANALOG`, with the same tuning | Nothing |
| `0B TRI x3` | 11.9 | Nothing, now that `ANALOG` has a triangle |
| `0C SINE x3` | `ANALOG`, with the same tuning | Nothing |
| `0D RING` | 15.2 | Multiply three sines |
| `0E SWARM` | `SAW/SQ` 7.9 | Seven saws, with a highpass that follows the note |
| `0F SAW CMB` | `MORPH` 7.1 | A comb filter that follows the note |
| `10 TOY` | `SAW CMB` 9.3 | Bend the bits of an 8-bit saw |
| `11 ZLPF` | `ZPKF` 5.4 | A lowpass sweep that follows the note |
| `12 ZPKF` | `ZLPF` 6.5 | The same with a peak |
| `13 ZBPF` | `ZHPF` 5.3 | The same with a bandpass |
| `14 ZHPF` | `ZBPF` 5.5 | The same with a highpass |
| `15 VOSIM` | `GRAINS` 9.6 | Two formants at fixed pitches |
| `16 VOWEL` | `ZPKF` 9.3 | Lo-fi vowels with a consonant |
| `17 VOW FOF` | `SPEECH` 7.2 | Sung vowels from bass to soprano |
| `18 HARMNC` | `ZBPF` 12.9 | Two peaks in 12 harmonics |
| `19 FM` | 15.1 | Plain FM with ratios in fine steps |
| `1A FB FM` | 11.4 | FM with phase feedback |
| `1B WT FM` | `FB FM` 10.8 | FM with frequency feedback, which breaks up sooner |
| `1C PLUCK` | `FM KEYS` 10.1 | Plucks that overlap on one track |
| `1D BOWED` | `SPEECH` 9.2 | A bowed string |
| `1E BLOWN` | `MORPH` 8.3 | A reed |
| `1F FLUTED` | `SPEECH` 10.9 | A flute |
| `20 BELL` | 13.2 | A bell whose partials spread apart |
| `21 DRUM` | `SNARE 2` 10.0 | A pitched metal drum |
| `22 KICK` | `KICK 2` 10.1 | An 808 kick with a pitch drop |
| `23 CYMBAL` | `HIHAT` 8.6 | A cymbal that lasts as long as the envelope |
| `24 SNARE` | `SNARE 2` 8.1 | An 808 snare with two tuned tones |
| `25 WTBL` | `WMAP` 6.6 | Sweep through 20 wavetables |
| `26 WMAP` | `TERRAIN` 7.3 | Cross a grid of waves in two directions |
| `27 WLINE` | `SAW/SQ` 8.8 | Step through waves without blending |
| `28 WT x4` | `STRINGS` 10.1 | 16 chords on 33 waves |
| `29 NOISE` | `FB FM` 9.9 | Noise through a filter that follows the note |
| `2A TWIN Q` | `NOISE` 5.6 | Noise through two tuned resonators |
| `2B CLK NSE` | `NOISE` 4.7 | Noise that repeats into a pitch |
| `2C CLOUD` | `TWIN Q` 9.3 | A cloud of sine grains |
| `2D PARTICL` | `TWIN Q` 6.5 | Random pings |
| `2E QPSK` | `ZLPF` 10.7 | A modem |
| `2F QMARK` | `ANALOG` noise 3.8 | Morse code |

### MACROSYN: Plaits

| Model | Nearest | Only it can |
| --- | --- | --- |
| `30 FM BASS`, `31 FM KEYS`, `32 FM PADS` | Each other, 11.1 to 14.3 | Play 96 six-operator DX7 patches |
| `33 CHORD` | `CHIP` 12.0 | Chords with inversions, from organ to wavetable |
| `34 STRINGS` | `WT x4` 10.6 | A string machine with its own ensemble |
| `35 CHIP` | `CHORD` 10.2 | Chords of synced squares |
| `36 SPEECH` | `FLUTED` 12.4 | Say words |
| `37 ADDITIV` | 16.3 | Shape 24 harmonics |
| `38 GRAINS` | `TERRAIN` 6.4 | Two formants that follow each other |
| `39 TERRAIN` | `WMAP` 7.5 | Trace a path over a landscape |
| `3A KICK 2` | `SNARE 2` 9.3 | A kick with FM punch and drive |
| `3B SNARE 2` | `SNARE` 10.7 | Go from drum to noise, with its own decay |
| `3C HIHAT` | `SPEECH` 11.5 | Go from metal to noise, with its own decay |

## Commands

### SEQ, PITCH and SLIDES

| Command | Only it can |
| --- | --- |
| `ARP` | Cycle three notes within a step |
| `DEL` | Play a step late |
| `KIL` | Cut a note dead partway through a step. A note-off lets it release, and waits for a step |
| `RET` | Start the instrument again within a step, louder or quieter each time |
| `PRB` | Leave a step to chance |
| `HOP` | Jump, or end a phrase early |
| `GRV`, `TMP` | Change groove or tempo partway through |
| `TBL`, `TIC` | Start a table, or change its speed |
| `PSL` | Slide the pitch with no target |
| `PRT` | Slide to a note |
| `VIB` | Vibrato on chosen steps. An `LFO` on `PITCH` does it for the whole instrument |
| `PIT` | Jump in quarters of a semitone |
| `VSL` | Fade on chosen steps |
| `TRM` | Tremolo on chosen steps. An `LFO` on `VOLUME` does it for the whole instrument |
| `FLT`, `TSL`, `CSL` | Move the cutoff, `TMB` or `CLR` smoothly on chosen steps |

### INST and OSCS

Each of these sets one thing from `INST` for one note, and nothing else reaches it from a phrase.

| Command | Sets |
| --- | --- |
| `OFS`, `SLC` | Where a sample plays from, by position or by slice. An even cut makes them overlap, but only `SLC` follows uneven slices |
| `REV`, `BSY` | A sample's direction, and how many steps it lasts |
| `SHP`, `TMB`, `CLR`, `HRM` | The model and its controls |
| `ATK`, `DEC` | The volume envelope, starting it again |
| `CUT`, `RES` | The filter |
| `VOL`, `PAN` | Level and position |
| `CHO`, `DLY`, `RVB` | The sends, until the next note |
| `TRG` | A new strike without a new note |
| `LV1`, `TN1`, `FN1`, `FM1`, `WV2`, `LV2`, `TN2`, `FN2`, `FM2`, `WV3`, `LV3`, `TN3`, `FN3` | One setting each of `ANALOG`'s oscillators |

### GLITCH

| Command | Only it can |
| --- | --- |
| `STU` | Repeat a piece unchanged, down to a buzz |
| `RPT` | Change the pitch of each repeat |
| `RLS` | Slow a roll down |
| `FRZ` | Hold a sound still |
| `RND` | Shuffle what just played |
| `TPS`, `TPU` | Stop and start like tape |
| `SPN` | Rewind |
| `HLF` | Play slow and low at a steady speed |
| `DBL` | Loop a piece faster |
| `AKA` | Stretch time, from smooth to buzzy |
| `SLK` | Stretch and flange in one slot. Otherwise it's `AKA 2x` with `JET 6x` |

### COLOR and MOVE

| Command | Only it can |
| --- | --- |
| `PRE` | Overload a clean preamp |
| `CRU` | Lower the bits and sample rate |
| `DRV` | Distort without getting louder |
| `JET` | Flange in time |
| `CMB`, `CMF` | Ring like a string or a tube, and for how long |
| `RSN`, `RSD` | Ring like a bell or a bowl, and for how long |
| `RNG` | Ring-modulate a whole track |
| `DET` | Spread a track wide |
| `SHF` | Move the pitch without changing the speed |
| `WOB` | Move a bandpass in time with the beat |
| `LPS`, `HPS` | Sweep a filter over a whole track, across notes |
| `GAT` | Chop, with gaps of any length |
| `PCH` | Jump from side to side in time |
| `SKP` | Drop every 3rd or 4th piece |
| `EHT`, `RVT` | Keep a send on across notes, on top of the instrument's own |
| `FXO` | Switch every effect off at once |
