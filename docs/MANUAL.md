# DomTracker manual

New here? Start with the [README](../README.md), which covers what DomTracker is, how to install it, and your first five minutes. This manual covers everything else.

| I want to... | Go to |
| --- | --- |
| Write my first notes | [README, first five minutes](../README.md#your-first-five-minutes) |
| Find my way between screens | [Getting around](#getting-around) |
| Swing a track | [Grooves: swing and shuffle](#grooves-swing-and-shuffle) |
| Chop up a drum break | [Chop up a drum break](#chop-up-a-drum-break) |
| Make a pad or a bass | [ANALOG: pads and basses](#analog-pads-and-basses) |
| Use a sound again, here or in another song | [Cloning, copying and saving instruments](#cloning-copying-and-saving-instruments) |
| Look up an effect | [Effects](#effects) |
| Jam with parts of a song | [LIVE mode: launch chains like clips](#live-mode-launch-chains-like-clips) |
| Move a song to another device | [Bundling a song with its samples](#bundling-a-song-with-its-samples) |
| Change the theme, buttons or sound settings | [SETTINGS](#settings) |
| Export a WAV | [Exporting to WAV](#exporting-to-wav) |
| Fix something that isn't working | [Troubleshooting](#troubleshooting) |

## Contents
* **[The basics](#the-basics)**
  * [How a song is built](#how-a-song-is-built)
  * [Buttons and keys](#buttons-and-keys)
  * [Getting around](#getting-around)
  * [Editing](#editing)
  * [Working with blocks](#working-with-blocks)
* **[Writing a song](#writing-a-song)**
  * [SONG: arrange the chains](#song-arrange-the-chains)
  * [CHAIN: put phrases in order](#chain-put-phrases-in-order)
  * [PHRASE: write the notes](#phrase-write-the-notes)
  * [Grooves: swing and shuffle](#grooves-swing-and-shuffle)
  * [Tables: a sequence inside a note](#tables-a-sequence-inside-a-note)
* **[Making sounds](#making-sounds)**
  * [Choosing an instrument](#choosing-an-instrument)
  * [Shaping the sound](#shaping-the-sound)
  * [MOD: envelopes and LFOs for the filter and more](#mod-envelopes-and-lfos-for-the-filter-and-more)
  * [MACROSYN: models from Braids and Plaits](#macrosyn-models-from-braids-and-plaits)
  * [RINGS: bells and plucked strings](#rings-bells-and-plucked-strings)
  * [ANALOG: pads and basses](#analog-pads-and-basses)
  * [Loading a sample](#loading-a-sample)
  * [Looping part of a sample](#looping-part-of-a-sample)
  * [Playing slices and offsets](#playing-slices-and-offsets)
  * [LAB: find offsets and slice samples](#lab-find-offsets-and-slice-samples)
  * [How each slice plays](#how-each-slice-plays)
  * [Cloning, copying and saving instruments](#cloning-copying-and-saving-instruments)
* **[Playing live](#playing-live)**
  * [LIVE mode: launch chains like clips](#live-mode-launch-chains-like-clips)
  * [PERFORM: independent playheads and live effects](#perform-independent-playheads-and-live-effects)
  * [MIXER: levels, pan, ducking, mutes and shared effects](#mixer-levels-pan-ducking-mutes-and-shared-effects)
* **[Songs and files](#songs-and-files)**
  * [PROJECT: song settings, files and export](#project-song-settings-files-and-export)
  * [Saving](#saving)
  * [Choosing a folder and name](#choosing-a-folder-and-name)
  * [Bundling a song with its samples](#bundling-a-song-with-its-samples)
  * [Finding missing samples](#finding-missing-samples)
  * [Opening songs from a newer version](#opening-songs-from-a-newer-version)
  * [Opening .mod files](#opening-mod-files)
  * [Exporting to WAV](#exporting-to-wav)
  * [SETTINGS](#settings)
  * [Making your own theme](#making-your-own-theme)
* **[Effects](#effects)**
  * [Entering effects](#entering-effects)
  * [How long effects last](#how-long-effects-last)
  * [SEQ: timing, chance and tables](#seq-timing-chance-and-tables)
  * [PITCH: slides and vibrato](#pitch-slides-and-vibrato)
  * [SLIDES: volume, filter and timbre](#slides-volume-filter-and-timbre)
  * [INST: the instrument's settings](#inst-the-instruments-settings)
  * [OSCS: the oscillators of ANALOG](#oscs-the-oscillators-of-analog)
  * [GLITCH: stutters, stretches and tape effects](#glitch-stutters-stretches-and-tape-effects)
  * [COLOR: distortion, flangers and sweeps](#color-distortion-flangers-and-sweeps)
  * [MOVE: gates, pan chops and throws](#move-gates-pan-chops-and-throws)
* **[Recipes](#recipes)**
  * [Chop up a drum break](#chop-up-a-drum-break)
  * [Make a pad pump](#make-a-pad-pump)
  * [Throw one snare into the echo](#throw-one-snare-into-the-echo)
  * [Tune a break to a song](#tune-a-break-to-a-song)
  * [Build a snare roll](#build-a-snare-roll)
  * [Play chords like an old game](#play-chords-like-an-old-game)
  * [Loosen up the hi-hats](#loosen-up-the-hi-hats)
  * [End a section](#end-a-section)
* **[Troubleshooting](#troubleshooting)**
  * [There's no sound](#theres-no-sound)
  * [A note never ends, or ends too soon](#a-note-never-ends-or-ends-too-soon)
  * [An effect does nothing](#an-effect-does-nothing)
  * [An effect won't stop](#an-effect-wont-stop)
  * [A note plays at the wrong pitch](#a-note-plays-at-the-wrong-pitch)
  * [The filter envelope does nothing](#the-filter-envelope-does-nothing)
  * [Tracks drift apart](#tracks-drift-apart)
  * [Pads catch the wrong step](#pads-catch-the-wrong-step)
  * [The sound crackles](#the-sound-crackles)
  * [I can't find my song](#i-cant-find-my-song)
  * [A and B are the wrong way around](#a-and-b-are-the-wrong-way-around)
  * [It says a file is NOT A DOMTRACKER SONG](#it-says-a-file-is-not-a-domtracker-song)
  * [Something else](#something-else)
* **[Words used here](#words-used-here)**
* **[Command line](#command-line)**

## The basics

### How a song is built
* **Phrase**: 16 steps of notes. Each step has a note, a velocity, an instrument and three effect columns.
* **Chain**: up to 16 phrases in a row, each with its own transpose.
* **Song**: a grid of chains, 8 tracks wide and up to 256 rows long.
* **Instrument**: a synth or a sample, with its own envelope, filter, effect sends and two modulators.
* **Table**: a small, fast sequence of transposes and effects that an instrument can run on its notes.
* **Groove**: how many ticks each step lasts, for swing and shuffle.

A song holds 255 chains, 255 phrases, 128 instruments, 255 tables and 32 grooves. Numbers on screen are hexadecimal.

### Buttons and keys
| Action | Handheld / Gamepad | Desktop Keyboard |
| --- | --- | --- |
| Move cursor | D-Pad / Hat 0 | Arrow keys |
| **Edit (A)** | A | `Z` or `S` |
| **Opt (B)** | B | `X` or `A` |
| **Shift (L1)** | L1, or the left face button | `Shift` or `Q` |
| **Play (Start)** | Start | `Space` or `Enter` |
| **Audition (R1)** | R1, or the top face button | `Ctrl` or `W` |
| **Map (Select)** | Select | Hold `Shift`, or `Tab` |
| Quit | L1 + R1 + Start, except on `PERFORM` | `Esc` |

On [`PERFORM`](#perform-independent-playheads-and-live-effects), the left and top face buttons are pads instead. On a keyboard, those are `V` and `C`.

On a Mac, use `W` for Audition: macOS uses `Ctrl` with the arrow keys to switch desktops.

The bottom row of the screen always shows the controls for where you are, with gamepad or keyboard names, following whichever you used last. **Hold `Edit`, `Opt`, `Shift`, `Audition` or `Select`, and it shows what the other buttons do together with it.** Messages appear at the top, in place of the song name for a moment.

### Getting around
<p align="center">
  <img src="images/map.png" alt="The screen map: PROJECT, GROOVE and LAB along the top, SONG, CHAIN, PHRASE, INST and TABLE in the middle, MIXER and PERFORM at the bottom">
</p>

Hold `Select` to see the screen map, and use the D-Pad to move around it. On a keyboard, hold `Shift` or `Tab`. On a gamepad, `L1 + D-Pad` makes the same moves without the map.

Going up or down and back returns you to the screen you came from. Moving right from `SONG` to `TABLE` opens whatever is under the cursor.

### Editing
These work nearly everywhere:

| Buttons | What they do |
| --- | --- |
| **Tap `Edit`** | Fill in an empty cell with the last value you used, or hear the note under the cursor |
| **`Edit + Left/Right`** | Change the value by 1, or a note by a semitone |
| **`Edit + Up/Down`** | Change it by 16 (`10` in hexadecimal), or a note by an octave |
| **`Opt + Edit`** | Clear the cell. An empty note gets a note-off instead, and an empty effect gets `FXO 00` |
| **`Audition + Edit`** (`Ctrl+Z`) | Undo. Add `Shift` to redo |
| **`Shift + Opt`** | Start [selecting a block](#working-with-blocks), or copy the instrument on `INST` |
| **`Audition + Opt`** | Paste |
| **`Shift + Edit`** | On an empty cell on `SONG` or `CHAIN`, or an instrument's empty `TABLE`, put in an unused number, to start something new. On a chain or phrase, or a filled-in `TABLE`, copy it into an unused one, and use that instead. Anywhere else on `INST`, [copy the instrument](#cloning-copying-and-saving-instruments) |
| **`Play`** | Play the song, or stop. On `PHRASE`, loop the phrase instead |
| **`Shift + Play`** | Loop the phrase, or on `CHAIN`, just that chain. On `PHRASE`, play the song |

While the song plays, editing on `INST` and `LAB` doesn't make a sound of its own. Press `Audition` to hear it.

`Opt + D-Pad` moves further without leaving the screen:

| Screen | `Opt + Left/Right` | `Opt + Up/Down` |
| --- | --- | --- |
| `SONG` | | 16 rows |
| `CHAIN` | Track | Song row |
| `PHRASE` | Track | Phrase |
| `INST` | 16 instruments | The instrument's other pages |
| `TABLE` | Table | 16 tables |
| `LAB` | Instrument with a sample | Zoom |

### Working with blocks
Blocks work on `SONG`, `CHAIN`, `PHRASE` and `TABLE`. Press `Shift + Opt` to select the cell under the cursor. Press it again for the whole column, again for everything, and once more to cancel. The D-Pad resizes the block, and an effect's name always brings its value along. Once you've copied something, the bottom row shows how to paste it wherever it fits.

* **`Edit + Left/Right`**: Move every value in the block by 1, or notes by a semitone
* **`Edit + Up/Down`**: Move every value by 16, or notes by an octave
* **`Shift + Edit`**: Fill the gaps between values in even steps, on `PHRASE` and `TABLE`
* **`Opt`**: Copy
* **`Opt + Edit`**: Cut
* **`Audition + Opt`**: Paste. With a block selected, it pastes from the block's top left corner
* **`Audition + Edit`**: Undo. Everything you change while holding `Edit` once is a single undo, and the block stays selected

To fade or sweep over several steps, put in just the first and last values, select from one to the other, and press `Shift + Edit`. `CUT 00` and `CUT 03` with two empty steps between them become `CUT 00`, `01`, `02` and `03`. It fills volumes and effects, but not notes or instruments, and never changes what's already there. For effects, both ends have to be the same one.

Adjusting everything changes instrument numbers too, so select just the note column to transpose. Empty cells, note-offs and effect names don't change. Notes stop together when one reaches the end of the range, so a tune keeps its shape; other values each stop at their own limit.

## Writing a song

### SONG: arrange the chains
Each column is a track, and each number is a chain. Press `Shift + Edit` on an empty cell to add a new chain, then move right on the map to open it. Tapping `Edit` repeats the last chain you used.

`Play` starts from the row the cursor is on. From there, every track plays down its own column:

* When a track reaches an empty cell, it goes back to the top of that run of chains and plays it again. Tracks can be different lengths.
* **A track with an empty cell on the row you start from stays silent.** To bring a track in later, give it a chain with an empty phrase in it until then.

To use a chain again, tap `Edit` on it, then on each empty cell where you want it. Changing a chain changes it everywhere it's used, so clone it with `Shift + Edit` first if you want a variation.

### CHAIN: put phrases in order
<p align="center">
  <img src="images/chain.png" alt="The CHAIN screen: phrases 00 and 01 in a row, with a preview of phrase 00 beside them">
</p>

A chain plays its phrases from the top and ends at the first empty row. `PHR` is the phrase. `TRN` transposes it by up to 48 semitones either way, so one bass line can follow a chord progression. As on `SONG`, `Shift + Edit` on an empty row adds a new phrase, and tapping `Edit` repeats the last one you used.

Press `Shift + Play` to loop just this chain, on its own track, starting from the row the cursor is on. An empty row starts from the top. Press it again to stop.

### PHRASE: write the notes
<p align="center">
  <img src="images/phrase.png" alt="The PHRASE screen: notes and effects in columns, with a sliced drum break and an explanation of the effect on the right">
</p>

A phrase has 16 steps. At the normal groove that's one bar. `Opt + Down` opens the next phrase of the chain, and carries on into the track's next chain. `Opt + Up` goes back.

| Column | What goes in it |
| --- | --- |
| `NOTE` | The note. `Opt + Edit` on a note clears the whole step, and on an empty one it enters `OFF`, a note-off |
| `VL` | How hard it's played, up to `7F`. Left empty, it stays as it was |
| `IN` | The instrument. Left empty, the track carries on with the last one |
| `FX1` to `FX3` | [Effects](#effects) and their values |

A track plays one note at a time, so a new note cuts off the last one. A note lasts for as long as its instrument lets it. To end it sooner, enter a note-off or use `KIL`.

### Grooves: swing and shuffle
A groove sets how many ticks each step lasts. The normal length is 6. On `GROOVE`, `Left/Right` chooses a groove, `Up/Down` a row, and `Edit + D-Pad` changes the ticks.

The rows are used in turn and repeat, stopping at the first empty one (`--`). For swing, make the first step longer than the second:

| Rows | Feel |
| --- | --- |
| `06` `06` | Straight |
| `07` `05` | Swing |
| `08` `04` | Heavy swing |

Pairs that add up to 12 keep the song at the same speed. Every track starts on groove `00`, so changing that one swings the whole song. To swing just one track, set up another groove and put `GRV XX` in its phrase; it lasts until the next `GRV`.

### Tables: a sequence inside a note
A table has 16 rows, each with a transpose (`TRN`), a volume (`VL`) and three effects. It runs much faster than a phrase, one row every tick, and a normal step is 6 ticks long. That makes it good for quick runs of notes, pitch sweeps and tremolo.

1. On `INST`, go to `TABLE` and press `Shift + Edit` to give the instrument an unused table.
2. Hold `Shift` and press right to open it.
3. Fill in rows the way you would in a phrase. `Opt + Left/Right` changes table, and `Opt + Up/Down` moves by `10`.

After row `F` the table goes round again. To stop it, put `HOP` on a row with that row's own number, and it stays there. `HOP` to an earlier row loops just part of the table. `TIC XX` slows it to one row every `XX` ticks.

```text
     TRN  VL  FX1
0    +00  --  ------    the note
1    +04  --  ------    up 4 semitones
2    +07  --  HOP 02    up 7, and stay there
```

The table starts over on every step that names an instrument. In a phrase, `TBL XX` starts any table on the track and `TBL FF` stops it. **Changing to an instrument without a table doesn't stop the last one**, so use `TBL FF` there too. Some commands only work in phrases, so the picker leaves them out here.

## Making sounds

### Choosing an instrument
<p align="center">
  <img src="images/instrument.png" alt="The INST screen, set to an NES pulse channel, with its settings on the left and its wave and envelope on the right">
</p>

On `INST`, `Left/Right` chooses an instrument, `Up/Down` chooses a row and `Edit + D-Pad` changes it. The strip at the top shows the instrument's pages, with the open one lit and arrows to the ones above and below.

`TYPE` sets what kind it is. Hold `Edit` on it to open a list that describes each one, choose with the D-pad and let go. `Opt` closes the list without changing anything.

<p align="center">
  <img src="images/instrument-types.png" alt="The list of instrument types open on INST, describing RINGS">
</p>

* **MACROSYN**: 61 models from Mutable Instruments Braids and Plaits. See [below](#macrosyn-models-from-braids-and-plaits).
* **RINGS**: bells and plucked strings, from Mutable Instruments Rings. See [below](#rings-bells-and-plucked-strings).
* **ANALOG**: three oscillators and a sub, for pads, basses and plain waves. See [below](#analog-pads-and-basses).
* **CHIPTUNE**: the Game Boy and NES sound channels: `GBPULSE`, `GBWAVE`, `GBNOISE`, `NESPULSE`, `NESTRI`, `NESNOISE`, `NESDPCM` (built-in 1-bit drums) and `NESSAW` (the VRC6 cartridge chip; a stock NES has no saw). The two parameter rows are named for the channel, such as `DUTY` and `SWEEP`. `TMB` and `CLR` control them, and `SHP` switches channel.
* **SAMPLER**: PCM or float `.wav` files. With `BEATSYNC` set to `REPITCH`, a loop of `SYNCLINE` steps follows the song's tempo. `SLICES` cuts it into equal parts for `SLC` to jump between; the LAB can cut it at the drum hits instead.

### Shaping the sound
Every kind of instrument has these:

| Rows | What they do |
| --- | --- |
| `ATTACK`, `HOLD`, `DECAY` | The volume envelope: fade in, stay at full, then fade out. A `DECAY` of `FF` never fades, so the sound lasts until a note-off, the next note or the end of the sample |
| `SUSTAIN` | The level `DECAY` settles at and holds until a note-off or the next note. `00` fades to silence |
| `RELEASE` | How long the sound takes to fade after a note-off, up to about 8 seconds. `00` stops at once |
| `FILTER` | `OFF`, `LOWPASS`, `LP 24DB` (steeper and warmer, like a Juno or SH-101; it starts to whistle by itself with `RES` near `FF`), `HIGHPASS`, `BANDPASS`, or `LP+HP`, which goes from lowpass to highpass as `CUTOFF` rises |
| `CUTOFF`, `RES` | Where the filter works, and how much it rings there |
| `VOLUME`, `PAN` | Level and stereo position. `80` is the centre |
| `CHORUS`, `DELAY`, `REVERB` | How much goes to the shared effects on `MIXER` |
| `TABLE` | The table its notes run, if any. `Edit` repeats the last one you used, `Shift + Edit` picks an unused one, or copies the one that's there into an unused one, and `Opt + Edit` removes it |

The synths also have a sound to choose (`SHAPE`, `MODEL`, `OSCS` or `CHANNEL`), two controls or more for shaping it, and `TRANSPOS`, which shifts the instrument by up to 48 semitones either way.

The box on the right of `INST` says what each of these controls does to the current shape. `TIMBRE` is the `NOTCH WIDTH` of `CSAW`, for example, and the `MODULATOR LEVEL` of `FM KEYS`.

Some controls choose from a list, such as the 32 patches of `FM KEYS`, the chords of `CHORD` or the duty of a pulse channel. Several values in a row then sound the same, so `Edit + Left/Right` goes straight to the next choice, and `Edit + Up/Down` moves by at least 4. `TMB`, `CLR` and `HRM` do the same in phrases, and in a table when every instrument that uses it has the same shape.

<p align="center">
  <img src="images/shapes.png" alt="The shape menu open on a MACROSYN instrument, with the FM group listed on the left and the specs, waveform and spectrum of FM KEYS on the right">
</p>

Hold `Edit` on that row to open the shape menu. `Up/Down` chooses, and on `MACROSYN`, `Left/Right` changes group. Each choice is heard as you reach it, or through the song if it's playing, and `Audition` plays it again. Let go to keep it, or press `Opt` to go back to the one you had, shown in green.

The right side shows how the shape makes its sound, and what each control does from `00` to `FF`. Below are its waveform and spectrum at `C-3` with the instrument's own control settings, before its envelope, filter and effects. `PEAK` and `RMS` are its level, in dB below full scale. In the specs, `ST` is semitones, `LP`, `BP` and `HP` are lowpass, bandpass and highpass, `>` means "into", and a number with a `+`, such as `80+`, is where something starts.

A new `SAMPLER` starts with `SUSTAIN` at `FF` and the rest of its envelope at `00`, so the sample plays as it is until a note-off, the next note or its end. A new `RINGS` instrument is the same, except that `RELEASE` is `80`, so it fades after a note-off. If you change `TYPE` after editing the envelope, your settings stay.

When you audition a sound with `SUSTAIN`, it lasts for as long as you hold the button. For a pad, try a slow `ATTACK`, some `SUSTAIN` and a long `RELEASE`, then end its notes with note-offs. `KIL` still cuts a note dead, whatever its `RELEASE`.

### MOD: envelopes and LFOs for the filter and more
<p align="center">
  <img src="images/mod.png" alt="The MOD page: an envelope and a sine LFO, both moving the cutoff">
</p>

Every instrument has two modulators, on a page of `INST` below the main one. Press `Down` past `TABLE`, or `Opt + Down`, to open it, and `Opt + Up` to go back.

| Rows | What they do |
| --- | --- |
| `TYPE` | `ENVELOPE`, which runs once per note, or an LFO, which repeats: `LFO SIN`, `LFO TRI`, `LFO RMP` or `LFO SQR`. `Opt + Edit` here removes the modulator |
| `DEST` | What it moves: `PITCH`, `VOLUME`, `CUTOFF`, `RES`, `TIMBRE`, `COLOR` or `PAN`. On `ANALOG`, those two are `WIDTH` and `SUB`, and there is also `FM 2>1`. On `RINGS`, they're `STRUCT` and `BRIGHT`. Samplers have neither |
| `AMOUNT` | How far, from `-7F` to `+7F`. Negative amounts move it the other way |
| `ATTACK`, `DECAY`, `SUSTAIN`, `RELEASE` | An envelope's shape. They work like the volume envelope's |
| `RATE` | An LFO's speed |

**For a filter envelope, turn `CUTOFF` down first.** The envelope adds to it, so a filter that's already open has nowhere to go. A modulator's `RELEASE` is only heard while the sound is fading, so the instrument needs some `RELEASE` too.

### MACROSYN: models from Braids and Plaits
<p align="center">
  <img src="images/plaits.png" alt="A MACROSYN instrument on INST, with the FM KEYS model and HARMONIC set to E.PIANO 1">
</p>

`SHAPE` chooses the model, from ten groups in the [shape menu](#shaping-the-sound). `00` to `2F` are the 48 from Braids, and `TIMBRE` and `COLOR` shape them. `30` to `3C` are from Plaits, and have a third control, `HARMONIC`. On the others it shows `--`.

| Model | `HARMONIC` | `TIMBRE` | `COLOR` |
| --- | --- | --- | --- |
| `30 FM BASS` | One of 32 patches: basses and synths | Brightness | How long it takes to change and fade |
| `31 FM KEYS` | One of 32 patches: keys, mallets, bells and drums | The same | The same |
| `32 FM PADS` | One of 32 patches: organs, pads, strings and brass | The same | The same |
| `33 CHORD` | The chord | Which notes are on top | The waveform |
| `34 STRINGS` | The chord | Filter and chorus | The waveform |
| `35 CHIP` | The chord | Which notes are on top | The pulse shape |
| `36 SPEECH` | The speech method. From `72`, one of five banks of words | Formant shift | The phoneme, or the word |
| `37 ADDITIV` | Number of peaks in the harmonics | Which harmonics are loudest | How narrow the peaks are |
| `38 GRAINS` | The gap between its two vowel-like tones | How high those tones are | Their shape |
| `39 TERRAIN` | The landscape its wave is read from | How far it travels | Where it travels |
| `3A KICK 2` | Punch, then drive | Tone | Length |
| `3B SNARE 2` | From drum to noise | Tone | Length |
| `3C HIHAT` | From metal to noise | Tone | Length |

`HRM` sets `HARMONIC` from a phrase, so one instrument can play a chord progression. The step's effect panel names the chord. These are the lowest values for each:

| `HRM` | Chord | `HRM` | Chord |
| --- | --- | --- | --- |
| `00` | Octave | `8C` | Minor 11 |
| `18` | Fifth | `A3` | 6/9 |
| `2F` | Sus4 | `BB` | Major 9 |
| `46` | Minor | `D2` | Major 7 |
| `5E` | Minor 7 | `E9` | Major |
| `75` | Minor 9 | | |

* **Pads and long notes:** the volume envelope starts out short. For `STRINGS`, `FM PADS` or a long word, turn `SUSTAIN` up to `FF` and add some `RELEASE`.
* **Play a progression:** put `HRM` on the same step as each note. A chord can also change while it's playing, but an FM patch only changes with a new note or `TRG`.
* **Talking:** use `SPEECH` with `HARMONIC` at `72` or more and `SUSTAIN` at `FF`, and change `CLR` on each note for a different word. `INST` and the step's effect panel name the word. Below `72`, `COLOR` blends from vowel to vowel. `HARMONIC` blends from filtered formants (`FORMANT`) at `00` to `SAM` at `2A` and `LPC` at `55`, and shows which. From `2B`, each note starts with a consonant that depends on `COLOR`, `TIMBRE` and the pitch.

These are the banks of words in `SPEECH`, and the lowest `HARMONIC` for each:

| `HRM` | Bank | Words |
| --- | --- | --- |
| `72` | `COLORS` | 7, `RED` to `VIOLET` |
| `8C` | `NUMBERS` | 11, `ZERO` to `TEN` |
| `A5` | `LETTERS` | 26, `A` to `Z` |
| `BF` | `NATO` | 26, `ALPHA` to `ZULU` |
| `D9` | `SYNTH` | 22, `ANALOG` to `WAVEFORM` |

### RINGS: bells and plucked strings
<p align="center">
  <img src="images/rings.png" alt="A RINGS instrument on INST, with the MODAL model and its STRUCT, BRIGHT, DAMP and POSITN">
</p>

Each note strikes or plucks something, then leaves it to ring. `MODEL` chooses what:

| Model | Sounds like |
| --- | --- |
| `MODAL` | Bells, bars, plates and bowls |
| `STRING` | One plucked string, from nylon to stiff metal |
| `SYMPATH` | A plucked string with three others that ring along with it, a little like a sitar |

| Rows | What they do | In a phrase |
| --- | --- | --- |
| `STRUCT` | On `MODAL` and `STRING`, what it's made of: around `40` is the most in tune, and higher is more metallic. On `SYMPATH`, the octaves and fifths the other strings are tuned to | `TMB` |
| `BRIGHT` | How much high end it has | `CLR` |
| `DAMP` | How long it rings: higher is longer | |
| `POSITN` | Where it's struck: `00` and `FF` are the ends, and `80` is the middle, which sounds hollow | |

A new note doesn't cut off what's still ringing, but carries it to the new pitch, as there's one voice for each track. `SHP 00` to `SHP 02` change the model, and `TRG` strikes it again without a new note.

* **Leave the volume envelope alone to start with.** It stays open, so `DAMP` decides the length. For a shorter note, lower `DAMP`, or use a note-off and a small `RELEASE`.
* **Notes that never stop:** a string with `DAMP` near `FF` rings until a note-off, `KIL` or the next note.
* **On `SYMPATH`, the other strings shimmer on quietly for many seconds, even with `DAMP` at `00`.** That's how Rings works. A note-off fades them too.
* **Glassy bell:** `MODAL` with `STRUCT` around `90`, `DAMP` around `C0` and some `REVERB`.
* **Moving pluck:** `STRING`, with an `LFO` on `STRUCT` or `BRIGHT` from the MOD page, so each pluck is a little different.

### ANALOG: pads and basses
Three oscillators play together through one filter, in the style of a Juno or SH-101. Press `Edit` on `OSCS`, or `Opt + Up`, to open their page, and `Opt + Down` to go back.

| Rows | What they do |
| --- | --- |
| `WAVE` | `SAW`, `PULSE`, `TRI`, `SINE` or `NOISE` |
| `LEVEL` | How loud it is in the mix. `00` turns it off |
| `TUNE`, `FINE` | Semitones and cents above or below the note |
| `FM 2>1` | How far oscillator 2 bends oscillator 1: a little growls, a lot clangs |
| `FM 3>2` | How far oscillator 3 bends oscillator 2. With `FM 2>1` up too, it reaches oscillator 1 |

On the main page, `WIDTH` is the pulse width of every `PULSE` oscillator (`80` is a square), and `SUB` is the level of a square one octave below oscillator 1. In a phrase, `TMB` sets the width, `CLR` the sub, and `SHP 00` to `SHP 04` the wave of oscillator 1. The other oscillator settings have [commands](#oscs-the-oscillators-of-analog) too.

* **Pad:** use two or three oscillators, a few cents apart. Give it a slow `ATTACK`, some `SUSTAIN` and a long `RELEASE`, then point a slow `LFO TRI` at `WIDTH` and turn up `CHORUS`.
* **Chords from one track:** tune the oscillators to `+00`, `+04` and `+07` for major, or `+00`, `+03` and `+07` for minor. The shape is the same on every note, and a new note cuts off the last one's tail.
* **Mono bass:** use one `SAW` with plenty of `SUB`, and `LP 24DB` with `CUTOFF` around `40` and `RES` around `A0`. Add a short envelope to `CUTOFF` on the MOD page. `PRT` on a step slides to its note without starting it again.
* **FM bell or pluck:** an oscillator bends the next one even with its `LEVEL` at `00`. Make oscillators 1 and 2 `SINE`, turn 2 down to `00` and tune it to `+19`. Leave `FM 2>1` at `00`, and on the MOD page point an `ENVELOPE` with a short `DECAY` at it. A `TUNE` of `+12` or `+19` sounds musical, and `+06` or `+11` clangs.

### Loading a sample
1. On `INST`, choose an instrument and set `TYPE` to `SAMPLER`.
2. Go down to `SAMPLE` and press `Edit` to open the browser. It starts in a `samples` folder beside your songs, if there is one.
3. Find a `.wav` file and press `Edit` to load it.

| In the browser | |
| --- | --- |
| `Up/Down` | Move, or by 8 with `Shift` |
| `Right` | Open a folder, or hear a file |
| `Left` | Go up a folder |
| `Audition` | Hear a file |
| `Edit` | Load the file, or open the folder |
| `Opt` | Close |

WAV files can be 8, 16, 24 or 32-bit PCM, or 32-bit float, in mono or stereo. Others, such as compressed ones, won't load. With `BEATSYNC` off, `C-4` plays a sample at its original speed.

`PLAYMODE` sets what happens at the end:

| Mode | |
| --- | --- |
| `FWD` | Play once |
| `REV` | Play once, backwards |
| `FWDLOOP` | Go back to the start of the loop and keep going |
| `PINGPNG` | Play forwards, then backwards, and so on |

The whole sample loops unless you set loop points.

### Looping part of a sample
<p align="center">
  <img src="images/loop.png" alt="The LOOP page of a sampler, with START and END set to hold the middle of a sample">
</p>

A sampler has a `LOOP` page above its other settings. Press `Up` past `TYPE`, or `Opt + Up`, to open it, and `Opt + Down` to go back. With `PLAYMODE` on `FWDLOOP` or `PINGPNG`, a note plays from the beginning up to `END`, then repeats from `START` to `END`. That lets a short sample keep its attack and hold for as long as the note does.

| Rows | What they do |
| --- | --- |
| `PLAYMODE` | The same setting as on the main page |
| `START`, `END` | Where the loop starts, and the frame just after it, as six hex digits. `Left/Right` chooses a digit, `Edit + Up/Down` changes it and plays the sound, `Opt + Edit` puts it back to the start or end of the sample |

* To hold a note, `DECAY` has to be `FF`, or `SUSTAIN` above `00`.
* If the loop clicks, move `START` or `END` a little until the wave joins up. `PINGPNG` is often smoother.
* A reversed note starts at the end of the sample, plays back to the loop and stays there.
* `SLC` and `OFS` still reach the whole sample, but a jump past `END` lands inside the loop.
* `BEATSYNC` still fits the whole sample to `SYNCLINE`, not the loop.
* Loading a different sample clears the loop points.

### Playing slices and offsets
Two commands choose where a sample plays from:

* **`SLC XX`** goes to slice `XX`, numbered as in the LAB. Past the last slice it starts again from the first. It does nothing while slices are off.
* **`OFS XX`** goes to a point in the whole sample, from `00` to `FF`, whether or not slices are on. `80` is halfway.

On a step with a note, they start the note from there. **On a step without one, they move the sample that's already playing.** Its pitch, envelope and effects carry on, so if it has already finished or been cut off there is nothing to move, and it stays silent. `DEL` on the same step makes the move late. If a step has both commands, the one furthest right counts.

```text
0   C-4  03  SLC 00    start the break
4   ---  --  SLC 05    jump to slice 05
8   ---  --  OFS 80    jump halfway through
C   C-4  03  SLC 02    a new note, from slice 02
```

A slice plays on into the next one until something moves or stops it, unless its `END` is `STOP` [in the LAB](#how-each-slice-plays). `RET` repeats from the last slice or offset.

### LAB: find offsets and slice samples
<p align="center">
  <img src="images/lab.png" alt="The LAB screen: a drum break cut into 12 slices, numbered along the top, with offsets along the bottom and the rows for slicing it underneath">
</p>

`LAB` is above `INST` on the map and shows the same instrument's sample. If it has none yet, [load one](#loading-a-sample) first. Slices are red and labelled along the top; offsets are labelled along the bottom. Zoom in to see every one labelled.

`Up/Down` chooses a row, and `Edit + D-Pad` changes it:

| Row | What it does |
| --- | --- |
| `SLICE` | `Left/Right` moves the cursor by one slice, `Edit + Up/Down` by 4. `Shift + Edit` splits it in two, and `Opt + Edit` removes it, joining it to the one before |
| `START` | Where the slice starts, in sample frames, as six hex digits. `Left/Right` chooses a digit, `Edit + Up/Down` changes it and plays the slice, `Opt + Left/Right` changes slice |
| `OFFSET` | For finding `OFS` values, and for adding a slice exactly where you want one. `Left/Right` moves the cursor by one offset, `Edit + Up/Down` by `10`. `Shift + Edit` starts a slice here |
| `SLICES` | How many equal slices. This replaces any you've placed yourself. `Opt + Edit` turns slices off |
| `SENS` | `Edit` puts a slice on every drum hit. Keep holding it and use the D-Pad to change the sensitivity: higher finds quieter hits |

* **`Audition`**: Hear the sample from the cursor.
* **`Opt + Up/Down`**: Zoom in or out.
* **`Opt + Left/Right`**: Go to the previous or next instrument with a sample (except on `START`).

Slices stay in order, so one can't be moved past its neighbours. Adding or removing a slice renumbers the ones after it, and slicing again can renumber them all, but `SLC` values in your phrases don't change. If you slice again, slices that still start in the same place keep [their settings](#how-each-slice-plays), and the rest lose them. It's easiest to finish slicing before writing the phrase. All of it can be undone.

Bright lines are the jumps in the open phrase: blue for `SLC`, purple for `OFS`. The `OFFSET` or `SLICE` row says which steps use the one under the cursor. If the phrase row you came from has a jump, the cursor starts there.

### How each slice plays
<p align="center">
  <img src="images/lab-settings.png" alt="The second page of the LAB: slice 04 is highlighted and louder, slice 02 fades out and slice 09 is reversed, with rows for END, DIR, VOL, PITCH and FADE underneath">
</p>

Go down past `SENS` for a second page, with settings for the slice under the cursor. Every `SLC` that goes to the slice uses them. Your `.wav` file never changes.

`Left/Right` changes slice from any row, so you can stay on `VOL` and level a whole break. `Edit + D-Pad` changes a setting and plays the slice, and `Opt + Edit` puts it back.

| Row | What it does |
| --- | --- |
| `SLICE` | The slice these settings are for. `Opt + Edit` puts them all back |
| `END` | `NEXT` plays on into the next slice, and `STOP` goes quiet at the end of this one. Reversed slices and ones that fade out always stop |
| `DIR` | `FWD` plays forwards, and `REV` backwards from the end of the slice. In a sample that's already playing backwards, `REV` turns the slice forwards |
| `VOL` | `80` leaves the volume alone, `00` mutes the slice and `FF` nearly doubles it |
| `PITCH` | Up to 24 semitones either way. Like a note, it changes the speed too |
| `FADE` | How much of the slice fades: `OUT 7F` fades out over all of it, and `IN 7F` fades in. Turn it up for `OUT` and down for `IN` |

The waveform shows the result. Slices with settings of their own have orange numbers, and an orange dot marks the end of each one that stops.

When a slice plays on into the next, its volume and pitch carry on too, until an `SLC`, an `OFS` or a new note. A slice that has stopped only goes quiet: the note is still there, so an `SLC` without a note starts it again.

The small waveform on `PHRASE` has the same markers. The current row's is brighter and moves as you change its value.

### Cloning, copying and saving instruments
<p align="center">
  <img src="images/file.png" alt="The FILE page of an instrument, with NAME, LOAD, SAVE and BUNDLE on the left and the buttons for cloning, copying and pasting on the right">
</p>

These work on every page of `INST`:

* **`Shift + Edit`**: Clone the instrument into an unused slot, and go to it. A slot is unused if it's empty and no phrase plays it. On the `TABLE` row, this [works on the table](#shaping-the-sound) instead.
* **`Shift + Opt`**: Copy the instrument.
* **`Audition + Opt`**: Paste it over the instrument you're on. It also works after opening another song.

A clone or a pasted copy has its own settings, and **its own copy of the table**, so you can change either without changing the original. If every table is in use, it goes without one, and a message says so.

To keep an instrument for other songs, go to the `FILE` page, below `MOD`. Press `Down` past the last modulator, or `Opt + Down`. An empty slot has no `MOD` page, so `FILE` comes straight after the main one.

| Row | What it does |
| --- | --- |
| `NAME` | Renames the instrument, in the same way as `NAME` on `PROJECT` |
| `LOAD` | Opens the browser, to choose an instrument to put in this slot. It replaces what's there, and one undo brings that back |
| `SAVE` | Saves the instrument to a file named after it, such as `BASS.dti`, in the `instruments` folder inside DomTracker's own. It asks before replacing a file |
| `BUNDLE` | For samplers: saves the instrument with a copy of its WAV, in a folder such as `instruments/BASS_bundle`. Move that whole folder to use it on another device. To load it, open the folder and choose the `.dti` in it |

* **Its table is saved with it.** Loading puts that in an unused table, so nothing else in the song changes.
* **`SAVE` doesn't copy a sampler's WAV**, but `BUNDLE` does. The file remembers where it is. If the WAV is in the folder DomTracker runs from, such as in `samples`, you can move or copy that whole folder to another device and it's still found. If a WAV has gone missing, the rest of the instrument loads, and a message names the WAV.
* Songs keep their own copy of an instrument's settings. Saving over an instrument file, or deleting it, doesn't change any song.

## Playing live

### LIVE mode: launch chains like clips
<p align="center">
  <img src="images/live.png" alt="LIVE mode: a grid of chains, with the playing cells marked and the next ones outlined">
</p>

On the `SONG` screen, `Select + Left` (keyboard: `Shift + Left`) switches between SONG and LIVE. In LIVE mode every cell is a clip and every row is a scene. Editing works as usual, and only what `Play` does here changes:

* **`Play`**: Launch the chain under the cursor. It takes over its track on the next bar and loops until you launch something else there. If that chain is already playing, stop it on the next bar; press again before then to keep it going. On an empty cell, stop the track.
* **`Play` on a row number**: Launch the whole row, or stop it on the next bar if all of it is already playing. The row numbers are one step left of track 1, and only in LIVE mode. Nothing can be edited there.
* **`Shift + Play`**: Launch the whole row from any track, restarting any of its chains that are already playing. Empty cells stop their tracks.
* **`Audition + Play`**: Stop everything.

Queued cells blink until the bar. If nothing is playing, a launch starts straight away. A phrase you started on the `PHRASE` screen keeps looping while you launch chains on other tracks. To stop it, launch something else on its track, or press `Play` on an empty cell there. Launching ends any PERFORM move on that track, and moves made afterwards play on the clip and drop back into it.

Switching back to SONG interrupts nothing: each track finishes its chain, then plays on down the song from that row. A phrase started on the `PHRASE` screen just keeps looping. Tracks may be on different rows by then; launch a row first to line them up.

### PERFORM: independent playheads and live effects
<p align="center">
  <img src="images/perform.png" alt="The PERFORM screen: eight tracks with badges for the moves playing on each, and below them four pads laid out like the buttons, two of them held">
</p>

Every track has its own playhead that you can bend while the song plays, and effects you can play over it. The song keeps running silently underneath, so a track always comes home exactly on time, and nothing you do here edits the song.

The four face buttons are pads. **Hold one to play its move straight away, or [later](#start-pads-in-time), and let go to send the track home.** Hold several to stack them. The pads on screen sit where the buttons are.

| | With no pad held | While holding a pad |
| --- | --- | --- |
| **`Left/Right`** | Change bank: six sets of four pads, then six [you lay out yourself](#lay-out-your-own-pads) | Change its main setting, such as the length of `LOOP` or the rate of `GATE` |
| **`Up/Down`** | Choose a track | Change its second setting, if it has one |
| **Tap `Audition`** | Add the track to a group, or remove it. Moves are then played on the whole group | Latch everything you're holding, so it keeps going hands-free |

* **The D-pad shapes the last pad you pressed.** The box at the bottom right names both settings. Each move remembers them.
* **To set a pad without playing it**, hold `Shift` and press the pad, then use the D-pad while you hold the pad. It plays that way next time. A move that's already latched keeps its old settings until you press its pad again: hold it and tap `Audition` to latch the new ones.
* **To end a latched move**, tap its pad with the same tracks chosen. Hold the pad instead to change its settings, then tap `Audition` to latch it again.
* **`Audition` + a pad** latches it, without having to hold it.
* **`Shift` + tap `Audition`**: Change `QUANTIZE`, which sets when pads start. See [below](#start-pads-in-time).
* **`Audition + Up`**: Group all eight tracks, or none.
* **`Audition + Down`**: Regroup. Every bend and effect ends together on the next bar.
* **`Audition + Left`** and **`Audition + Right`**: Mute or solo the track or group, as on `MIXER`.

#### Catch a hit
Effects start the moment you press. `LOOP`, `STUTTER` and `PITCH RPT` repeat a step, so they go by the one you pressed for: **press just before a snare or as it sounds, and they repeat the snare, in time with the song.** A press in the last third of a step counts for the next one.

To repeat just the one hit, use `LOOP 1`, or a rate or length of `1/16`. Changing the setting while you hold the pad keeps the same hit. `LOOP 1/2` is different: it repeats the step on the next 1/8 note.

Sound takes a moment to reach your ears, and DomTracker allows for that. If pads keep catching the step before or after the one you wanted, [adjust the delay](#pads-catch-the-wrong-step).

#### Start pads in time
`QUANTIZE`, at the top left of the pads, sets when a move starts after you press its pad. Hold `Shift` and tap `Audition` to go through the choices:

| `QUANTIZE` | A move starts on |
| --- | --- |
| `OFF` | Straight away for effects, and the track's next step for `LOOP` and `REVERSE` |
| `1/8`, `1/4`, `1/2` | The next 1/8, 1/4 or 1/2 note |
| `BAR` | The next bar, along with cells launched in LIVE mode |

A pad blinks while it waits. Keep holding it, or latch it. If you let go early, it still plays one step when its time comes; `Audition + Down` calls it off.

With `QUANTIZE` on, `LOOP` repeats the steps before it starts, and `STUTTER` and `PITCH RPT` the step they start on.

Only the start waits. Letting go, ending a latched move and changing a move's settings while it plays all happen on the next step. If you press `REVERSE` during a `LOOP`, or the other way around, the first goes on until the second takes over. DomTracker remembers `QUANTIZE` for every song.

#### Lay out your own pads
<p align="center">
  <img src="images/perform-pads.png" alt="The PERFORM screen on bank USER 1, with STUTTER on two pads at different rates, and a move being chosen for a third">
</p>

Banks 7 to 12, `USER 1` to `USER 6`, start empty. From `MAIN`, press left to reach `USER 6`.

1. Hold an empty pad.
2. Choose a move: `Left/Right` goes through the banks below, and `Up/Down` through the moves in each.
3. To set its values too, tap `Audition`, then use the D-pad.
4. Let go of the pad.

It now plays like any other pad. **Each of these pads has its own settings**, so you can put `STUTTER` on all four at different rates. A new one starts with the values the move has on its own bank.

To change a pad, hold `Shift` and press it. The D-pad then sets its values, and a tap of `Audition` switches to choosing its move. Choose `NONE`, to the left of `MAIN`, to empty it.

A track plays each move one way at a time. With two `STUTTER` pads held, you hear the last one you pressed; let it go and the other comes back. Tapping either ends a latched `STUTTER`.

DomTracker remembers these pads for every song.

#### Banks and moves
| Bank | `Edit` | `Opt` | Top | Left |
| --- | --- | --- | --- | --- |
| `MAIN` | `LOOP` | `FILTER` | `ECHO` | `GATE` |
| `TAPE` | `TAPE STOP` | `STRETCH` | `REVERB` | `SILK` |
| `CHOP` | `SHUFFLE` | `STUTTER` | `PAN CHOP` | `SKIP` |
| `SPACE` | `FREEZE` | `REVERSE` | `DETUNE` | `WOBBLE` |
| `TUNE` | `RESONATE` | `COMB` | `PITCH` | `PITCH RPT` |
| `DIRT` | `DRIVE` | `CRUSH` | `RING MOD` | `JET` |

`LOOP` and `REVERSE` bend the playhead, so a track can have one of them at a time. `LOOP` repeats the last few steps, from 8 down to 1, then `1/2` and `1/4` of a step: turn it down while you hold it for a roll. `LOOP 1/2`, the 1/32 stutter, waits for the next 1/8 note and repeats the sound that lands there.

The rest are the same effects you can [write into a phrase](#effects). `FILTER` repeats only on PERFORM: in a phrase, each `LPS` or `HPS` moves the filter once and leaves it there.

| Effect | What it does | `Left/Right` | `Up/Down` | Command |
| --- | --- | --- | --- | --- |
| `SHUFFLE` | Play recent slices in a random order | Slice length | How many slices back it reaches | `RND` |
| `STUTTER` | Repeat the step you [pressed it for](#catch-a-hit), down to a buzz | Rate | How much of each repeat sounds | `STU` |
| `TAPE STOP` | Slow to a stop, then stay silent | Time | | `TPS` |
| `FREEZE` | Hold the sound as a cloud of grains | Grain size | Scatter | `FRZ` |
| `PITCH RPT` | Repeat the step you pressed it for, moving up or down in pitch each time | Semitones each time | Length | `RPT` |
| `STRETCH` | Stretch time like an old Akai sampler | How far | Grain: higher is buzzier | `AKA` |
| `SILK` | Smooth stretch with a flanger | How far | Flanger | `SLK` |
| `DRIVE` | Distortion at an even level | Gain | Tone: higher is darker | `DRV` |
| `CRUSH` | Bitcrush | Bits lost | Sample rate lost | `CRU` |
| `FILTER` | Sweep a filter, then start again | Time | `LP` closes a lowpass and `HP` thins the sound out with a highpass. `LP4` and `HP4` go furthest | `LPS`, `HPS` |
| `WOBBLE` | Bandpass filter that moves with the beat | Rate | Resonance | `WOB` |
| `COMB` | Ring at a note, like a plucked string or a metal tube. Changing the note slides to it | Note, `C-2` to `C-5` | How long it rings | `CMB`, `CMF` |
| `RESONATE` | Set Mutable Instruments Rings ringing at a note | Note, `C-2` to `C-5` | How long it rings | `RSN`, `RSD` |
| `RING MOD` | Metallic ring modulation | Frequency | Drift | `RNG` |
| `DETUNE` | Spread it wide with two detuned copies | Detune | Width | `DET` |
| `PITCH` | Shift the pitch without changing the speed | Semitones | Mix | `SHF` |
| `JET` | Flanger in time with the song | Time for one sweep | Feedback | `JET` |
| `GATE` | Chop into pulses | Rate | Gap | `GAT` |
| `PAN CHOP` | Jump between left and right | Rate | Width | `PCH` |
| `SKIP` | Leave out every 2nd, 3rd or 4th step | Step length | Which to leave out | `SKP` |
| `ECHO` | Throw the track into the echo; the tail rings on | Send | | `EHT` |
| `REVERB` | Throw the track into the reverb; the tail rings on | Send | | `RVT` |

Effects stack, on their own or over a bend, with one exception: the first seven, from `SHUFFLE` to `SILK`, all replay what the track just played, so only the last one pressed is heard. Let it go and the one before comes back. You can hold them as long as you like. `FREEZE` plays on six tracks at most, because it works the TrimUI Brick hardest: to freeze another, end one first. `STRETCH` and `SILK` fall further behind the song as they go, and skip ahead by whole beats before they are 3 seconds late. On `COMB` and `RESONATE`, the ring setting `SONG` keeps whatever `CMF` or `RSD` has set.

Letting go of an effect brings back whatever the phrase had set, and nothing in the phrase, not even `FXO`, can cut a live effect short.

On each track, the solid block is what you hear, and the outline is where it will come home to. The badges beside it name what's playing: filled for held, outlined for latched. Latched pads are outlined too. The header says `BENT` on every screen while any track has a bend or effect. Loops of odd lengths (`LOOP 3`) drift against the other tracks. Long samples are cut and looped too, even if they were only triggered once.

### MIXER: levels, pan, ducking, mutes and shared effects
<p align="center">
  <img src="images/mixer.png" alt="The MIXER screen: a level, pan and ducking for each track, with tracks 2 and 3 ducked by track 4, track 5 muted, and the shared effects on the right">
</p>

`Left/Right` moves along the eight tracks and then to the settings on the right. On a track, `Up/Down` moves through its level, pan, `DUCK BY` and `DUCK AMOUNT`. The one you're on is named above the tracks. `Edit + D-Pad` changes the value.

Pan moves everything on the track left (`00`) or right (`FF`) of where its instruments are. `80` leaves them where they are. The `PAN` effect sets an exact position instead, which the track's pan doesn't move.

**Ducking** turns a track down whenever another one plays, then lets it back up. Use it to make room for a kick, or to make a pad pump.

| Setting | What it does |
| --- | --- |
| `DUCK BY` | The track that makes this one dip, `T1` to `T8`, or `--` for none. It lights up during a dip |
| `DUCK AMOUNT` | How far it dips: `00` not at all, `80` to half, `FF` to silence. It does nothing until `DUCK BY` is set |

The track comes back over about 150 ms once the other one goes quiet. Its reverb and echoes dip too, but the ones already ringing carry on. Only very quiet sounds duck it less. The other track's effects count too: tape-stop it and it stops ducking.

**A muted track still ducks others**, so you can mute a kick and keep the pumping. To stop it, set `DUCK BY` to `--`.

* **`Opt`**: Mute or unmute the track. **`Shift + Opt`**: Solo it, or end the solo.

| Setting | What it does |
| --- | --- |
| `MASTER` | Volume of the whole song. It's the same setting as `OUT VOL` on `PROJECT` |
| `CHO DP` | Depth of the chorus |
| `DLY TM` | Delay time in 16th-note steps, `1` to `16`, so it follows the tempo |
| `DLY FB` | Delay feedback: higher means more repeats |
| `RVB SZ` | Size of the reverb |
| `RVB DM` | Damping: higher makes the reverb darker |

All tracks share one chorus, one delay and one reverb. How much goes to each is set by the instrument's sends, or by `CHO`, `DLY` and `RVB` in a phrase. Mutes and solos aren't saved with the song.

## Songs and files

### PROJECT: song settings, files and export
`Edit + D-Pad` changes a value, and `Edit` opens or runs the other rows.

| Row | What it does |
| --- | --- |
| `TEMPO` | 40 to 255 BPM |
| `TRANSPOSE` | Shifts every instrument by up to 24 semitones either way, samples and drums included |
| `OUT VOL` | Volume of the whole song |
| `NAME` | Renames the song. `Up/Down` changes the letter, `Left/Right` moves, `Audition` deletes, `Edit` accepts and `Opt` cancels |
| `NEW SONG` | Starts a blank song |
| `LOAD` | Opens a `.dtr` song, or [makes a song from a `.mod` file](#opening-mod-files) |
| `SAVE` | Saves the song to its file, which it shows. A new song opens `SAVE AS` instead |
| `SAVE AS` | Saves to another name or folder |
| `BUNDLE` | Saves a copy of the song together with its samples, in a folder you choose |
| `EXPORT SONG` | [Exports the song](#exporting-to-wav) as one WAV, or one for each track |
| `TIME STATS` | Shows the battery, time spent on the song and how much of it is used |
| `SETTINGS` | Changes [how DomTracker looks and works](#settings) |
| `QUIT` | Closes DomTracker |

New songs go in the `songs` folder inside the one DomTracker runs from, unless you choose another in [`SETTINGS`](#settings). On the TrimUI Brick, that's the `domtracker` folder. On a Mac, it's `DomTracker` in your Music folder, unless you start it from a terminal.

### Saving
* A `*` after the song name means unsaved changes. `NEW SONG`, `LOAD` and `QUIT` then ask you to hold `Edit` to discard, or save first.
* **`SAVE` writes back to the file the song came from**, in whatever folder that is, without asking. Go to the row to see which file it is.
* **A song without a file yet** asks for a folder and name the first time.
* **After you rename a song**, `SAVE` makes a new file with that name in the same folder. The old one stays.
* **`SAVE AS`** saves to any folder and name, and you carry on in the new file.
* Replacing any other file means holding `Edit`, so a tap can't do it.
* Unsaved work is autosaved every 20 seconds, in DomTracker's folder. [`SETTINGS`](#settings) can change how often. If DomTracker closes before you save, it offers that work the next time you open it. If you say no, it's kept as `autosave-backup.dtr`, which you can open with `LOAD` until another one replaces it. The song still knows which file it's from, and the first `SAVE` asks before replacing that.

### Choosing a folder and name
<p align="center">
  <img src="images/save-as.png" alt="SAVE AS, with a folder, a name and SAVE HERE, above the file it will write">
</p>

`SAVE AS` and `BUNDLE` show where they will write before they do it, and say so in red if something is there already.

* **`FOLDER`**: press `Edit` to browse. Go into a folder and press `Edit` on `USE THIS FOLDER`. `NEW FOLDER` makes one there and opens it.
* **`NAME`**: press `Edit` to change it, in the same way as `NAME` on `PROJECT`. A bundle always has the song's name.
* **`SAVE HERE`** or **`BUNDLE HERE`**: press `Edit` to do it. `Opt` cancels.

### Bundling a song with its samples
**A song remembers where its WAV files are, but doesn't contain them.** Samples in the song's own folder can move along with it. If you move or delete any other sample, or copy only the `.dtr` to another device, that instrument will be silent until you [find it again](#finding-missing-samples). [Instrument files](#cloning-copying-and-saving-instruments) are the same, and have a `BUNDLE` of their own.

`BUNDLE` makes a folder called `SONGNAME_bundle` with the song and a copy of every sample it uses. Move that whole folder to back the song up, share it, or take it from your PC to your handheld. You carry on in the original, not the copy. To work on the copy, `LOAD` the song in it: `SAVE` then writes there too.

If a sample is already [missing](#finding-missing-samples), the bundle can't include it. DomTracker then says which ones are not in it.

### Finding missing samples
When you open a song, DomTracker looks for samples that have moved in the song's folder and its `samples` folder. If any are still missing, it lists the instruments that will be silent:

* **`Edit`** opens a browser to choose a folder to look in. Go to the folder and press `Edit` on `SEARCH THIS FOLDER`. All the folders inside it are searched too, and every match is filled in. If several files have the same name, it takes the one whose folders match best. `Opt` stops the search.
* **`Opt`** skips it. The song remembers where the samples were, so nothing is lost.

To look again later, press `Edit` on `SAMPLE` on `INST`, which says `MISSING`. There, `Audition` picks a WAV by hand instead. Slices, loop points and other settings are kept either way.

Save the song afterwards, so it remembers where the samples are now. A search stops after 50,000 files, or 12 folders deep, and says so: choose a folder closer to the samples.

### Opening songs from a newer version
DomTracker says so when a song was made with a newer version that it doesn't fully understand. You can still open and play it, but parts may be missing or sound different.

Saving it can lose those parts for good, so `SAVE`, `BUNDLE` and saving before you quit or load another song ask first:

* **Hold `Edit`** to save anyway. It won't ask again for that song, except that approving a bundle doesn't approve saving.
* **`Audition`** saves a copy under a new name, such as `MYSONG_2`, and leaves the original alone. You carry on in the copy.
* **`Opt`** cancels.

To keep everything, update DomTracker instead.

### Opening .mod files
`LOAD` also lists `.mod` files, the format of ProTracker and many other trackers. Choosing one makes it into a DomTracker song and opens it. The `.mod` itself isn't changed.

* The song goes in a new folder named after it, in your songs folder, with its samples and a report, `IMPORT.txt`. A folder that's already there is never replaced: the new one gets a number instead.
* The report lists anything that was left out or approximated.
* The song plays through once in the order the module does, so jumps and loops inside patterns are written out in full.
* Channels become tracks, and the ones without notes are skipped. The Amiga's hard left and right panning is narrowed to halfway. You can change it for each track on `MIXER`.
* `SAVE` writes to the song in that folder, beside its samples, so you can move the whole folder.

A module can't be opened if it uses more than 8 channels or more than 255 different phrases. The message says by how much. The oldest `.mod` files, with 15 samples, can't be read either.

These sound different from the original:

| In the module | In DomTracker |
| --- | --- |
| Glissando (`E3x`), finetune changes (`E5x`), vibrato and tremolo waveforms (`E4x`, `E7x`), inverted loops (`EFx`) | Left out |
| Tempos below 40 | Raised to 40 |

Playing from partway through can start at the wrong speed, because the module set it earlier in the song. It's right again at the next speed change.

### Exporting to WAV
Open `EXPORT SONG` on `PROJECT`, set these with `Edit + D-Pad`, then go down to `ACTION` and press `Edit`:

* **`MODE`**: `STEREO MIX` makes one file, `SONGNAME_mix.wav`. `INDIV STEMS` makes a file for each track used in the song, `trk1.wav` to `trk8.wav`, in a folder called `SONGNAME_stems`. Both go beside the song's file, or in your songs folder if it has none yet.
* **`LENGTH`**: `WHOLE SONG`, or from 1 to 64 bars of 4 beats.

Exports always start from the top of the song.

**`WHOLE SONG`** ends once every track has played down its column one time, so a shorter track goes round again until the longest is done. Tempo changes, grooves and `HOP` all count. Muted tracks count too, but tracks without any notes don't. A track that only goes round in circles, such as with `HOP 00` in its phrase, counts as done after once round.

Then samples play to their end, however long they are, and a slice to the end of that slice. Looping samples and other held notes are let go. Everything rings out until it's silent, for 30 seconds at most after the last sample. Any stutter, freeze or other repeating effect still on stops there, but filters and the like stay on. A song that hasn't ended after 20 minutes is cut there, and DomTracker tells you so.

A number of **bars** stops exactly at the last one, without ringing out. Their length goes by the `TEMPO` on `PROJECT`, whatever the song does to it.

Stems start together and are all the same length, so they line up in other software. Chance (`PRB`) falls the same way in every export, so they match each other and the mix, but not always what you last heard.

A stereo mix leaves out muted tracks; stems ignore mutes and solos. PERFORM moves aren't recorded.

You can keep working while it exports. Press `Edit` again to cancel, which leaves any earlier files as they were. Exporting again replaces the earlier files, so rename any you want to keep.

### SETTINGS
<p align="center">
  <img src="images/settings.png" alt="SETTINGS, with its rows on the left and what the chosen one does on the right">
</p>

Open `SETTINGS` on `PROJECT`. `Edit + Left/Right` changes a row, and `Opt` goes back. These are for DomTracker as a whole, not for one song.

| Setting | What it does |
| --- | --- |
| `THEME` | 6 themes to choose from |
| `COLORS` | Press `Edit` to [change the theme's colours](#making-your-own-theme) |
| `FONT` | 12 fonts to choose from |
| `SONGS FOLDER` | Where new songs are saved, and where `LOAD` starts. Press `Edit` to choose a folder. Songs you already have stay where they are |
| `ON START` | What opens first: `LAST SONG`, `DEMO SONG` or `BLANK SONG`. Until you've saved or opened a song, `LAST SONG` opens the demo |
| `AUTOSAVE` | How often unsaved work is kept safe: every 20 seconds, 1 minute or 5 minutes, or `OFF`. Even then, it's kept if the window is closed |
| `KEY REPEAT` | How fast a held D-pad repeats. Keyboards go by the computer's own setting |
| `A/B BUTTONS` | `SWAPPED` makes A and B do each other's job, if your device has them the wrong way around |
| `AUDIO BUFFER` | 256 to 4096 samples. Raise it if [the sound crackles](#the-sound-crackles), and lower it for a quicker response. Used from the next time you start DomTracker |
| `AUDIO DELAY` | How long the sound takes to reach you, for [pads that catch the wrong step](#pads-catch-the-wrong-step). `Up/Down` changes it by 50 ms |

They're kept in `~/.config/domtracker/settings.txt` (or under `$XDG_CONFIG_HOME`), and in `%APPDATA%\domtracker` on Windows, together with `QUANTIZE` and your own pads from PERFORM.

### Making your own theme
Press `Edit` on `COLORS`. Choose a colour with `Up/Down` and red, green or blue with `Left/Right`, then change it with `Edit + D-Pad`. The last row puts the preset's colours back.

## Effects

### Entering effects
<p align="center">
  <img src="images/effects.png" alt="The effect picker open beside a phrase, on the COLOR group">
</p>

Hold `Edit` on an effect column to open the picker beside it. `Left/Right` changes group, `Up/Down` chooses an effect, and letting go puts it in the slot. `Opt` clears the slot instead. If the slot is already empty, `Opt + Edit` enters `FXO 00`, which [switches off the track's effects](#move-gates-pan-chops-and-throws). Press them again to clear that. The picker only offers effects that work with the step's instrument, and shows what each value means. A new effect starts as a copy of the last one you entered or cleared, other than `FXO`, value included. Choose a different effect and it starts at its own default value.

Values are hexadecimal. `XX` is one value. `XY` is two, one per digit: in `ARP 37`, X is `3` and Y is `7`. Some values go both ways from a centre of `80`: higher ones go up and lower ones go down, faster or further the more you move away. `PSL 90` slides the pitch up and `PSL 70` slides it down just as fast.

### How long effects last
| Effects | They last |
| --- | --- |
| `ARP`, `RET`, `VIB`, `TRM`, `PRT` and the slides (`PSL`, `VSL`, `FLT`, `TSL`, `CSL`) | For their own step. Repeat them on the next steps to keep going |
| `VOL`, `PAN`, `CUT`, `RES`, `CHO`, `DLY`, `RVB`, `SHP`, `TMB`, `CLR`, `HRM`, `PIT` and everything in `OSCS` | Until the next note, which goes back to the instrument's own settings |
| `GRV`, `TMP`, `TBL`, `TIC` | Until you change them, or start playing again |
| Everything in `GLITCH`, `COLOR` and `MOVE` | **Until you switch them off**, even into the next phrase. `00` switches one off (`80` for `RPT`), and `FXO` all of them |

The times below are for the normal groove, 6 ticks a step. Note lengths like 1/16 are at the song's tempo, and a step is 1/16.

### SEQ: timing, chance and tables
| Effect | What it does |
| --- | --- |
| `ARP XY` | Arpeggio: plays the note, then X semitones up, then Y semitones up, one per tick, over and over. `ARP 37` is a minor chord and `ARP 47` a major one. When it ends, the pitch stays on the last one it played |
| `DEL XX` | Plays the step's note, note-off or slice jump XX ticks late. At `06` or more the step is already over, so it never plays |
| `KIL XX` | Cuts the note after XX ticks. `KIL 00` cuts it at once. At `06` or more it does nothing |
| `RET XY` | Plays the note again every Y ticks until the step ends: `RET 03` is 2 hits, `RET 02` is 3 and `RET 01` is 6. X makes each hit quieter (`1` to `7`) or louder (`9` to `F`) |
| `PRB XX` | The chance that the step plays: `80` is about half the time and `FF` is always. If it doesn't, the step's effects are skipped too |
| `HOP XX` | Plays step XX next. `HOP 10` or higher ends the phrase early and goes on to the next one, which is how you write a bar of 12 steps. In a table, it goes to a row |
| `GRV XX` | Switches this track to groove XX from the next step |
| `TMP XX` | Sets the tempo of the whole song. It's in hexadecimal, so `TMP 80` is 128 BPM. Values below `28` (40 BPM) do nothing |
| `TBL XX` | Starts table XX on this track. `TBL FF` stops it |
| `TIC XX` | Makes tables on this track move one row every XX ticks. `01` is normal |

### PITCH: slides and vibrato
| Effect | What it does |
| --- | --- |
| `PSL XX` | Slides the pitch up above `80` or down below it. `PSL 90` rises 5 semitones over a step, and `PSL 81` about a third of one. The pitch stays where it ends up until the next note |
| `PRT XX` | Glides to the step's note instead of starting it again. `10` moves 5 semitones a step, and higher is faster. If it doesn't get there in one step, put `PRT` on the next ones too, without a note |
| `VIB XY` | Vibrato, with speed X and depth Y. `F` is the deepest, a little over a semitone each way |
| `PIT XX` | Moves the pitch at once, in quarters of a semitone from `80`: `84` is a semitone up and `7C` one down |

### SLIDES: volume, filter and timbre
| Effect | What it does |
| --- | --- |
| `VSL XY` | Slides the volume up by X or down by Y on each tick after the first, in 64ths of full volume. `VSL 0F` takes a full-volume note to silence within the step, and `VSL 04` takes off about a third |
| `TRM XY` | Tremolo: the volume rises and falls, then goes back to where it was. X is the speed: `4` takes 16 ticks to go up and down once, `8` takes 8. Y is how far it goes each way, in 16ths of full volume, so `TRM 84` moves a quarter up and a quarter down |
| `FLT XX` | Slides the cutoff up above `80` or down below it. `FLT 90` adds about `28` over a step |
| `TSL XX` | Synths: slides `TMB`, up above `80` and down below it, as fast as `FLT` |
| `CSL XX` | Synths: slides `CLR` the same way |

A note already at full volume can only get quieter with `TRM`. Either digit at `0` does nothing.

### INST: the instrument's settings
In the picker, this group has the name of the step's instrument, such as `MACROSYN` or `SAMPLER`. It lists the settings on `INST` that have a command, in the same order and mostly under the same names: `TMB` is `WIDTH` on `ANALOG`, for example, and `STRUCT` on `RINGS`.

| Effect | What it does |
| --- | --- |
| `OFS XX` | Samplers: plays from a point in the sample, where `80` is halfway. See [slices and offsets](#playing-slices-and-offsets) |
| `SLC XX` | Samplers: plays from slice XX |
| `REV XX` | Samplers: `00` plays backwards and `01` forwards. `02` turns a sample round while it's playing, so use it on a step without a note |
| `BSY XX` | Samplers: makes this note's sample last XX steps, whatever `BEATSYNC` says. `BSY 00` plays it at its own speed. Only works on a step with a note |
| `SHP XX` | Synths: chooses the model or channel by number. `MACROSYN` has `00` to `3C`, `CHIPTUNE` `00` to `07`, `RINGS` `00` to `02`, in the order `INST` lists them. On `ANALOG` it's the wave of oscillator 1 |
| `TMB XX` | Synths: sets the first of the two sound controls. On `INST` it may have another name, such as `WIDTH` or `DUTY` |
| `CLR XX` | Synths: sets the second one |
| `HRM XX` | `MACROSYN`: sets `HARMONIC`, such as the [chord](#macrosyn-models-from-braids-and-plaits). Only the models from Plaits have it |
| `ATK XX` | Starts the volume envelope again with this `ATTACK`. On a step without a note, the sound swells again without restarting |
| `DEC XX` | Starts the volume envelope again with this `DECAY` |
| `CUT XX` | Sets the filter's `CUTOFF`. The instrument's `FILTER` has to be on |
| `RES XX` | Sets the filter's `RES` |
| `VOL XX` | Replaces the instrument's `VOLUME` |
| `PAN XX` | Sets the exact position: `00` left, `80` centre, `FF` right. The track's pan on `MIXER` doesn't move it |
| `CHO XX` | How much goes to the shared chorus |
| `DLY XX` | How much goes to the shared delay |
| `RVB XX` | How much goes to the shared reverb |
| `TRG XX` | `MACROSYN` and `RINGS`: strikes the model again without a new note. On `MACROSYN`, it's for the plucked, bell, FM, speech and drum models. Any value works |

### OSCS: the oscillators of ANALOG
Only for `ANALOG` instruments. These replace the settings on the `OSCS` page until the next note. `SHP`, which is in this group too, sets the wave of oscillator 1.

| Effect | What it does |
| --- | --- |
| `LV1 XX` | Sets the `LEVEL` of oscillator 1. `00` turns it off |
| `TN1 XX` | Sets its `TUNE`, in semitones from `80`: `87` is `+07`, and `74` is an octave down. It goes up to 36 either way |
| `FN1 XX` | Sets its `FINE`, in cents from `80`. It goes up to 50 either way |
| `FM1 XX` | Sets `FM 2>1`, how far oscillator 2 bends oscillator 1 |
| `WV2 XX` | Sets the `WAVE` of oscillator 2: `00` saw, `01` pulse, `02` triangle, `03` sine, `04` noise |
| `LV2 XX` | Sets its `LEVEL` |
| `TN2 XX` | Sets its `TUNE` |
| `FN2 XX` | Sets its `FINE` |
| `FM2 XX` | Sets `FM 3>2`, how far oscillator 3 bends oscillator 2 |
| `WV3 XX` | Sets the `WAVE` of oscillator 3 |
| `LV3 XX` | Sets its `LEVEL` |
| `TN3 XX` | Sets its `TUNE` |
| `FN3 XX` | Sets its `FINE` |

* **Chords that change:** with all three oscillators up, `TN2` and `TN3` on each note set the chord. `TN2 84` with `TN3 87` is major, and `TN2 83` with `TN3 87` is minor.
* **A note that growls halfway through:** put `FM1 60` on a later step, without a note.

### GLITCH: stutters, stretches and tape effects
These replay what the track has just played, up to about 3 seconds of it. A track has one at a time: starting another replaces it.

| Effect | What it does |
| --- | --- |
| `STU XY` | Stutter: repeats a short piece. X is its length: `0` 1/2, `1` 1/4, `2` 1/8, `3` 1/16, `4` 1/32, `5` 1/64. Above that it turns into a buzzing note, higher with each step up to `F`. Y is how much of each repeat you hear: `1` is only the start, `F` and `0` all of it |
| `RPT XY` | Repeats a piece, changing its pitch each time: X `9` goes up a semitone, `A` two, `7` down one, `6` two, as far as 2 octaves. `8` is off. Y is the length: `0`-`2` 1/8, `3`-`5` 1/16, `6`-`8` 1/32, `9`-`B` 1/4, `C`-`F` 1/2 |
| `RLS XY` | A roll that slows down. Higher X slows more with each repeat. Y is where it starts: `0`-`3` 1/32, `4`-`7` 1/16, `8`-`B` 1/64, `C`-`F` 1/128 |
| `FRZ XY` | Holds the sound as a cloud of grains. X is their size, from 20 to 250 ms. Y scatters them in time and across the stereo field |
| `RND XY` | Shuffles recent pieces into a random order. X is their length: `0`-`3` 1/8, `4`-`7` 1/16, `8`-`B` 1/32, `C`-`F` 1/4. Higher Y reaches further back |
| `TPS XX` | Tape stop: slows to a standstill over XX steps, then stays silent until you switch it off. `TPS 08` takes 2 beats, and `TPS 20` is the longest |
| `TPU XX` | Tape start: speeds up from a standstill over XX steps |
| `SPN XY` | Spins back like a record. X is the speed, from 1 to 8 times. Y is how long it takes to fade, from 1/16 to a bar. It stays silent until you switch it off |
| `HLF XY` | Slows the track down and lowers its pitch. X `8` is about half speed, and higher is slower still. Higher Y is darker |
| `DBL XY` | Loops the last piece at high speed. X: `0`-`3` 2 times, `4`-`7` 1.5, `8`-`B` 3, `C`-`F` 4. Y is the length: `0`-`3` 1/4, `4`-`7` 1/8, `8`-`B` 1/16, `C`-`F` 1/2 |
| `AKA XY` | Stretches time without changing the pitch, with the grainy sound of old Akai samplers. X is the grain: `0` is long and smooth, `F` short and buzzy. Y is the stretch: `8` is about half speed, `F` a tenth |
| `SLK XY` | A smoother stretch with a flanger over it. Higher X stretches more, and higher Y sweeps the flanger wider |

### COLOR: distortion, flangers and sweeps
These change the tone. You can stack as many as you like.

| Effect | What it does |
| --- | --- |
| `PRE XX` | A preamp turned up until it clips, by up to 30 dB. It gets louder as well as dirtier |
| `CRU XY` | Bitcrush. Higher X leaves fewer bits, from 16 down to 2. Higher Y lowers the sample rate, down to 2 kHz |
| `DRV XY` | Distortion that keeps the volume about the same. Higher X is more gain, and higher Y is darker |
| `JET XY` | Flanger. X is how long a sweep takes: `0`-`2` 4 bars, `3`-`5` 2 bars, `6`-`8` 1 bar, `9`-`B` 2 beats, `C`-`F` 1 beat. Higher Y rings more, from `7` up |
| `CMB XX` | Comb filter: rings at a note, so you can play melodies on it. `CMB 30` is C-3, and adding `0C` goes up an octave |
| `CMF XX` | How long the comb filter rings. Higher is longer, and `00` is the normal amount, the same as `E0` |
| `RSN XX` | Resonator: runs the track through Mutable Instruments Rings, so every hit and note sets it ringing at note XX. `RSN 30` is C-3. Some of the original stays underneath |
| `RSD XY` | The resonator's shape. X is its structure: `4` is the most in tune, and higher is more metallic. Higher Y rings longer. `00` is the normal amount, the same as `48` |
| `RNG XY` | Ring modulator, for bells and robots. X is the frequency, from 30 Hz to 5 kHz. Y makes it drift |
| `DET XY` | Thickens the sound with a copy tuned up and one tuned down. X is how far, from 3 to 50 cents. Y is the stereo width, and `0` is full width |
| `SHF XY` | Pitch shift. X in semitones: `1` -12, `2` -7, `3` -5, `4` +5, `5` +7, `6` +12, `7` +24, and `9` to `F` +1 to +7. Y mixes in the original: low is mostly original, `F` and `0` none of it |
| `WOB XY` | Wobbles a bandpass filter in time. X is how long a wobble takes: `0`-`2` 1/2, `3`-`5` 1/4, `6`-`8` 1/8, `9`-`B` 1/16, `C`-`F` 1/32. Higher Y is wider and rings more |
| `LPS XY` | Closes a lowpass filter, then leaves it closed. Higher X closes further. Y is how long it takes: `0` 1/16, `7` or `8` about a beat, `B` about 2, `F` a bar |
| `HPS XY` | The same with a highpass filter, which takes away the bass |

Each step with a `CMB` slides it to that note, and `CMB 00` switches it off. On its value, a big step is an octave, and the panel beside the phrase names the note. The note is always the one you set, whatever the chain transposes. `CMF` lasts until `CMF 00` or `FXO`, and also changes `COMB` on PERFORM while its ring is set to `SONG`.

`RSN` and `RSD` work the same way. The comb filter buzzes like a string or a tube, and the resonator sounds more like a bell or a bowl.

### MOVE: gates, pan chops and throws
You can stack these too, and use them with `COLOR`.

| Effect | What it does |
| --- | --- |
| `GAT XY` | Chops the sound into pulses. X is the rate: `0`-`3` 1/8, `4`-`7` 1/16, `8`-`B` 1/32, `C`-`F` 1/64. Higher Y makes the gaps longer |
| `PCH XY` | Jumps between left and right. X is the rate: `0`-`2` 1/4, `3`-`5` 1/8, `6`-`8` 1/16, `9`-`B` 1/32, `C`-`F` 1/64. Y is how far to the sides, and `0` is all the way |
| `SKP XY` | Drops pieces in time with the beat. X is their length: `0`-`3` 1/4, `4`-`7` 1/8, `8`-`B` 1/16, `C`-`F` 1/32. Y is which ones: `0`-`4` every 2nd, `5`-`9` every 3rd, `A`-`F` every 4th |
| `EHT XX` | Throws the track into the shared delay. After `EHT 00` the echoes ring on |
| `RVT XX` | Throws the track into the shared reverb. After `RVT 00` the tail rings on |
| `FXO 00` | Switches off every `GLITCH`, `COLOR` and `MOVE` effect on the track |

**What comes first:** a track goes through its `GLITCH` effect, then `PRE`, the rest of `COLOR` and `MOVE`, and only then to the shared chorus, delay and reverb. They hear what you hear: stop or gate a track and it stops feeding them too, while echoes and reverb already sounding ring out. That goes for the instrument's `CHORUS`, `DELAY` and `REVERB`, for `CHO`, `DLY` and `RVB`, and for `EHT` and `RVT`.

## Recipes
Each of these takes a minute or two to try. They assume the normal groove of 6 ticks a step.

### Chop up a drum break
1. [Load the break](#loading-a-sample), set `BEATSYNC` to `REPITCH`, and set `SYNCLINE` to the number of steps it lasts: 16 for one bar.
2. Open `LAB`, go to `SENS` and press `Edit` to put a slice on every drum hit.
3. In a phrase, put a note on step `0` with `SLC 00`. On later steps, use `SLC` without a note to jump to any other hit.

```text
ST  NOTE IN  FX1
0   C-4  03  SLC 00    start the break
6   ---  --  SLC 03    jump to another hit
8   ---  --  SLC 02
E   ---  --  SLC 05
F   ---  --  SLC 05    and hit it again
```

Try `REV 02` on a step to turn the break round, or `RND 46` for a bar of random chops. Switch that one off afterwards with `RND 00`.

### Make a pad pump
With a kick on another track, let it duck the pad:

1. Put the kick on track 1 and a pad with some `SUSTAIN` on track 2.
2. On `MIXER`, go to track 2 and press `Down` twice, to `DUCK BY`. Set it to `T1` with `Edit + Right`.
3. Press `Down` again and set `DUCK AMOUNT` to taste. `C0` pumps clearly, and `60` just makes room for the kick.

To pump without the kick being heard, mute track 1.

**Without a kick at all**, a table can dip the volume and let it back up once a beat:

1. Make a pad with some `SUSTAIN`, so it holds.
2. On its `TABLE` row, press `Edit` to give it a table, and open it.
3. Fill in the volumes below. They replace the instrument's `VOLUME`, so make them all lower or higher to taste.

```text
     TRN  VL  FX1
0    +00  08  ------
1    +00  18  ------
2    +00  28  ------
3    +00  38  ------
4    +00  48  ------
5    +00  50  HOP 00    round again
```

4. In the phrase, put `TIC 04` on the same step as the pad's note. That makes 6 rows of 4 ticks: exactly one beat.

`TIC` also slows other tables on that track. `TIC 01` puts it back.

### Throw one snare into the echo
Put `EHT C0` on the snare and `EHT 00` on the next step. Only the snare goes into the delay, and its echoes ring on over whatever comes next.

```text
ST  NOTE IN  FX1
4   C-4  02  EHT C0
5   ---  --  EHT 00
```

Set the echoes with `DLY TM` and `DLY FB` on `MIXER`. A `DLY TM` of 3 gives the classic off-beat bounce. For a big wash, use `RVT` the same way.

### Tune a break to a song
Give drums a pitch that follows the chords:

1. Put a break on its own track, on step `0` of a phrase.
2. On the same step, add `RSN` with the root of the chord. The panel beside the phrase names the note.
3. Next to it, add `RSD 4A` for a longer ring.
4. Copy the phrase for each chord and change its `RSN`.

Low notes, from `RSN 24` to `RSN 38`, sound like tuned drums, and higher ones like bells. For a part where the break plays plain again, put `RSN 00` or `FXO` on its first step. The demo song does this in its quiet middle part.

### Build a snare roll
Fill the last four steps of a phrase with notes that repeat faster and faster:

```text
ST  NOTE IN  FX1
C   C-4  02  RET 03    2 hits
D   C-4  02  RET 03    2 hits
E   C-4  02  RET 02    3 hits
F   C-4  02  RET 91    6 hits, each louder
```

Turn `VL` up a little on each step from `C` to `E`, and back down on `F`, so the last hits have somewhere to climb.

### Play chords like an old game
Give a `CHIPTUNE` instrument some `SUSTAIN`, then put `ARP` on every step the chord should last, and a note on the first only:

```text
ST  NOTE IN  FX1
0   C-4  04  ARP 37    C minor
1   ---  --  ARP 37
2   ---  --  ARP 37
3   ---  --  ARP 37
4   A#3  04  ARP 47    A# major
5   ---  --  ARP 47
```

### Loosen up the hi-hats
* Vary `VL`: louder on the beat, quieter between.
* Put `PRB 80` on one or two extra hits, so they come and go.
* Put `DEL 01` on some of the hits between beats, to drag them slightly.
* Swing the track with [its own groove](#grooves-swing-and-shuffle).

### End a section
On the last phrase, put `TPS 08` on step `8` to wind the track down over the last two beats. Or put `HPS CF` on step `0`, to thin it out over the whole bar.

Then put `FXO 00` on step `0` of the phrase that follows, or the track stays that way. Each effect only works on its own track, so do the same on every track that should wind down. It's a good habit to start any phrase that way if it comes after one with effects.

## Troubleshooting

### There's no sound
* **In a new song:** every instrument starts empty. On `INST`, set `TYPE` to something first.
* **From one track:** look on `MIXER` for a mute, or a solo on another track. Then check that the track has a chain on the song row you started from: if that cell is empty, [the track stays silent](#song-arrange-the-chains).
* **From a sampler:** if `SAMPLE` on `INST` says `MISSING`, its `.wav` file has been moved or deleted, or can't be read. Press `Edit` there to [look for it](#finding-missing-samples). [Bundle songs](#bundling-a-song-with-its-samples) before moving them, so it doesn't happen.
* **After an effect:** `TPS` and `SPN` leave the track silent until you switch them off. Put `FXO 00` on a step.

### A note never ends, or ends too soon
* **It never ends:** a `DECAY` of `FF`, or any `SUSTAIN`, holds the note until a note-off or the next note. Enter an `OFF`, use `KIL`, or turn `SUSTAIN` down to `00`.
* **It ends too soon:** turn up `HOLD`, `DECAY` or `SUSTAIN`. If the next note cuts it off, use another track: each one plays a single note at a time.
* **It ends with a snap after a note-off:** turn up `RELEASE`.

### An effect does nothing
* **`DEL` or `KIL`:** the value has to be less than the ticks in the step, usually 6.
* **`RET`:** the second digit has to be less than that too.
* **`VOL`, `PAN`, `CUT` and others beside `DEL` or `RET`:** a note starts with the instrument's own settings. With `DEL`, the effect comes before the note and is lost. With `RET`, only the first hit has it.
* **`CUT`, `RES` or `FLT`:** the instrument's `FILTER` is `OFF`.
* **`SLC`:** the instrument has no slices, or the sample has already finished and the step has no note.

### An effect won't stop
`GLITCH`, `COLOR` and `MOVE` effects stay on until you switch them off, even in the next phrase. Put `FXO 00` where they should end. If the header says `BENT`, it's a move on `PERFORM`: press `Audition + Down` there to end them all.

### A note plays at the wrong pitch
* **A table is still running** from an earlier instrument. Put `TBL FF` on the step.
* **An arpeggio or slide has just ended**, and left the pitch where it was. Start a new note, or keep `ARP` going until the end.
* **The chain or song is transposed.** Check `TRN` on `CHAIN` and `TRANSPOSE` on `PROJECT`. That one moves drums and samples too.
* **It's a sample** with `BEATSYNC` on, so its speed follows the tempo. Turn it off to hear it as recorded, on `C-4`.

### The filter envelope does nothing
Turn `CUTOFF` down. The envelope adds to it, so a filter that's already open has nowhere to go. Check that `FILTER` isn't `OFF`, too.

### Tracks drift apart
* Their grooves add up to different lengths. Pairs of steps should add up to 12.
* One of them uses `HOP`, so its phrases are shorter.
* The song columns are different lengths, so they loop at different times.
* A track has an odd-length `LOOP` on `PERFORM`.

### Pads catch the wrong step
DomTracker allows 25 ms for the sound to get from the app to your ears, on top of its own buffers. Bluetooth and some sound cards take longer. Change `AUDIO DELAY` in [`SETTINGS`](#settings): raise it if pads catch the step after the one you heard, and lower it if they catch the one before. Try `60`, or `200` for Bluetooth. You'll hear the difference straight away.

### The sound crackles
`TIME STATS` on `PROJECT` shows the audio load. If it gets near 100%, the device can't keep up: switch off some `GLITCH`, `COLOR` or `MOVE` effects, or use fewer tracks at once.

If it crackles anyway, raise `AUDIO BUFFER` in [`SETTINGS`](#settings) from its usual 1024 to `2048`, then start DomTracker again. Buttons will feel slightly slower.

If it only distorts when it's loud, turn down the tracks or `MASTER` on `MIXER` instead.

### I can't find my song
`LOAD` on `PROJECT` starts in your songs folder, which is `songs` inside [the folder DomTracker runs from](#project-song-settings-files-and-export) unless you chose another in [`SETTINGS`](#settings). If you saved it somewhere else, go there in the browser. If DomTracker closed before you saved, look for [the autosave](#saving).

### A and B are the wrong way around
Set `A/B BUTTONS` in [`SETTINGS`](#settings) to `SWAPPED`.

### It says a file is NOT A DOMTRACKER SONG
The file is damaged, or is something else with a name that ends in `.dtr`. The song you had open stays open.

### Something else
[Report it](https://github.com/domgalati/domtracker/issues), with the device you're using, what you pressed, and the song if you can. On the TrimUI Brick, attach `log.txt` from the `domtracker` folder too.

## Words used here
| Word | Meaning |
| --- | --- |
| Audition | To hear a sound without playing the song |
| Clip, scene | In LIVE mode, one cell of the song, and a whole row of them |
| Hexadecimal | Counting with 16 digits, `0` to `9` then `A` to `F`. `10` is 16, `80` is 128 and `FF` is 255 |
| LFO | A slow wave that moves a setting up and down, over and over |
| Note-off | A step that lets go of the note, shown as `OFF`. The sound then fades for its `RELEASE` time |
| Roller effects | The `GLITCH`, `COLOR` and `MOVE` effects, which came from another project called Roller |
| Send | How much of a sound goes to a shared effect, such as the reverb |
| Step | One row of a phrase, normally a 1/16 note |
| Tick | The smallest unit of time: 24 to a beat, and normally 6 to a step |
| Transpose | To move notes up or down by a number of semitones |

## Command line
```text
domtracker --project song.dtr      Open a song, whatever ON START says
domtracker --sample break.wav      Load a WAV into instrument 03
domtracker --render out.wav 30     Render 30 seconds to a WAV without opening a window. 120 at most
domtracker --version               Show the version
```
`DOMTRACKER_WIDTH` and `DOMTRACKER_HEIGHT` set the window size. `DOMTRACKER_AUDIO_BUF` and `DOMTRACKER_AUDIO_DELAY` set the audio buffer, in samples, and the audio delay, in milliseconds. They win over those in [`SETTINGS`](#settings).
