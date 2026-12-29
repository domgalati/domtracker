# DomTracker manual

New here? Start with the [README](../README.md), which covers what DomTracker is and how to install it.

## How a song is built
* **Phrase**: 16 steps of notes. Each step has a note, a velocity, an instrument and three effect columns.
* **Chain**: up to 16 phrases in a row, each with its own transpose.
* **Song**: a grid of chains, 8 tracks wide and up to 256 rows long.
* **Instrument**: a synth or a sample, with an envelope, filter, sends and two modulators.
* **Table**: a small sequence of transposes and effects that runs on every note of an instrument.
* **Groove**: how many ticks each step lasts, for swing and shuffle.

A song holds 255 chains, 255 phrases, 255 tables and 32 grooves. Numbers on screen are hexadecimal.

## Controls (D-Pad & Keyboard)

| Action | Handheld / Gamepad | Desktop Keyboard |
| --- | --- | --- |
| Move cursor | D-Pad / Hat 0 | Arrow keys |
| **Edit (A)** | A | `Z` or `S` |
| **Opt (B)** | B | `X` or `A` |
| **Shift (L1)** | L1 / X | `Shift` or `Q` |
| **Play (Start)** | Start | `Space` or `Enter` |
| **Audition (R1)** | R1 / Y | `Ctrl` or `W` |
| **Map (Select)** | Select | Hold `Shift`, or `Tab` |
| Quit | L1 + R1 + Start | `Esc` |

### Screen Map
```text
  PROJECT    | GROOVE     LAB
SONG   CHAIN | PHRASE  INST  TABLE
   MIXER     |      PERFORM
```
Going up or down and back returns you to the screen you came from. Moving right from `SONG` to `TABLE` opens whatever is under the cursor.

### M8 / LSDJ Chords
* **Hold `Select`** (keyboard: hold `Shift`, or `Tab`): Show the screen map; the D-Pad moves around it. On a gamepad, `L1 + D-Pad` makes the same moves without the map.
* **Tap `Edit`**: Insert value / audition note
* **`Edit + Left/Right`**: Fine adjust (`±1` / semitone)
* **`Edit + Up/Down`**: Coarse adjust (`±16` / octave)
* **`Opt + Edit`**: Clear/cut cell (on an already empty note: enter a note-off)
* **`Opt + D-Pad`**: Move without leaving the screen: previous/next track and phrase (`PHRASE`), track and song row (`CHAIN`), page (`SONG`), table (`TABLE`), ±16 (`INST`), sampler and zoom (`LAB`)
* **`Shift + Opt`**: Start a block selection; again for the whole screen, again to cancel. Then D-Pad resizes, `Opt` copies, `Edit` cuts (on `MIXER`: solo)
* **`Audition + Opt`**: Paste
* **`Audition + Edit`** (`Ctrl+Z`): Undo; add `Shift` to redo
* **`Shift + Edit`**: Clone Chain or Phrase into next unused slot
* **`Play`**: Play the song, or loop the current phrase on the `PHRASE` screen. `Shift + Play` does the other one

On-screen hints show gamepad or keyboard names, following whichever you used last.

### LIVE mode: launch chains like clips
On the `SONG` screen, `Shift + Left` switches between SONG and LIVE. In LIVE mode every cell is a clip and every row is a scene. Editing works as usual, and only what `Play` does here changes:

* **`Play`**: Launch the chain under the cursor. It takes over its track on the next bar and loops until you launch something else there. On an empty cell, stop the track.
* **`Shift + Play`**: Launch the whole row. Empty cells stop their tracks.
* **`Audition + Play`**: Stop everything.

Queued cells blink until the bar. If nothing is playing, a launch starts straight away. Launching ends any PERFORM move on that track, and moves made afterwards play on the clip and drop back into it.

Switching back to SONG interrupts nothing: each track finishes its chain, then plays on down the song from that row. Tracks may be on different rows by then; launch a row first to line them up.

### PERFORM: independent playheads and live effects
Every track has its own playhead that you can bend while the song plays, and effects you can play over it. The song keeps running silently underneath, so a track always comes home exactly on time, and nothing you do here edits the song.

* **`Up/Down`**: Choose a move: `LOOP` the last few steps, `REVERSE` through the pattern, or an effect.
* **`Left/Right`**: Change its amount. Nothing plays unless you're holding `Edit`, so you can set a move up first. `LOOP` goes from 8 steps down to 1, then to `1/2` and `1/4` of a step. Each move remembers its amount.
* **`Audition + Up/Down`**: Choose a track.
* **Hold `Edit`**: Play the move from the next step; let go to send the track home.
* **While holding `Edit`**: `Left/Right` changes the amount live, so turning `LOOP` down is a roll. `Up/Down` swaps `LOOP` with `REVERSE`, or one effect with another.
* **`Opt`**: Latch the move so it keeps going hands-free, or release it. After changing the amount of a latched move, press `Opt` to switch to the new one. Pressing `Opt` while holding `Edit` latches what you're playing.
* **Tap `Audition`**: Add the track to a group, or remove it. Moves are then played on the whole group.
* **`Shift + Edit`**: Regroup. Every bend and effect ends together on the next bar.

The effects are ordinary Roller commands, so you can write the same sound into a phrase:

| Effect | What it does | Amounts and their commands |
| --- | --- | --- |
| `SHUFFLE` | Play recent slices in a random order | `1/4` `RND C2`, `1/8` `RND 16`, `1/16` `RND 46`, `1/32` `RND 86` |
| `TAPE STOP` | Slow to a stop over some beats | `1/2BT` `TPS 02`, `1 BT` `TPS 04`, `2 BT` `TPS 08`, `4 BT` `TPS 10` |
| `FREEZE` | Hold the sound as a cloud of grains | `SMALL` `FRZ 44`, `MID` `FRZ 84`, `LARGE` `FRZ F4` |
| `GATE` | Chop into pulses | `1/8` `GAT 28`, `1/16` `GAT 48`, `1/32` `GAT 88`, `1/64` `GAT C8` |
| `CRUSH` | Bitcrush | `LOW` `CRU 64`, `MID` `CRU A8`, `HIGH` `CRU DC` |
| `LP SWEEP` | Close a lowpass filter over about this many beats | `1/2BT` `LPS C4`, `1 BT` `LPS C7`, `2 BT` `LPS CB`, `4 BT` `LPS CF` |
| `ECHO` | Throw the track into the echo; the tail rings on | `LOW` `EHT 60`, `MID` `EHT C0`, `HIGH` `EHT FF` |
| `REVERB` | Throw the track into the reverb; the tail rings on | `LOW` `RVT 60`, `MID` `RVT C0`, `HIGH` `RVT FF` |

A track can have one bend and one effect at a time: latch `LOOP 4`, then hold `LP SWEEP` over it. Letting go of an effect brings back whatever the phrase had set, and nothing in the phrase, not even `FXO`, can cut a live effect short.

The solid block is what you hear; the outline is where the track will come home to. The effect's name and amount appear above the track. The header says `BENT` on every screen while any track has a bend or effect. Loops of odd lengths (`LOOP 3`) drift against the other tracks. Long samples are cut and looped too, even if they were only triggered once.

### Saving
* A `*` after the song name means unsaved changes. `NEW SONG`, `LOAD` and `QUIT` then ask you to hold `Edit` to discard, or save first.
* `SAVE` asks before replacing a file that belongs to a different song. Re-saving the open song never asks.
* Unsaved work is autosaved every 20 seconds to `.domtracker-autosave.dtr` in the working directory and offered at the next launch.
* `THEME VIEW` and `FONT` on the PROJECT screen change how DomTracker looks. Hold `Edit` and press left or right on `FONT` to try all 12.
* The theme and font are stored in `~/.config/domtracker/settings.txt` (or under `$XDG_CONFIG_HOME`), and in `%APPDATA%\domtracker` on Windows.

## Instruments
* **MACROSYN**: the 48 models of Mutable Instruments Braids.
* **WAVSYNTH**: `PULSE`, `SAW`, `TRI`, `SINE`, `NOISE`, `SUPRSAW`, `RING` and `FOLD`.
* **CHIPTUNE**: the Game Boy and NES sound channels: `GBPULSE`, `GBWAVE`, `GBNOISE`, `NESPULSE`, `NESTRI`, `NESNOISE`, `NESDPCM` (built-in 1-bit drums) and `NESSAW` (the VRC6 cartridge chip; a stock NES has no saw). The two parameter rows are named for the channel, such as `DUTY` and `SWEEP`. `TMB` and `CLR` control them, and `SHP` switches channel.
* **SAMPLER**: PCM or float `.wav` files. With `BEATSYNC` set to `REPITCH`, a loop of `SYNCLINE` steps follows the song's tempo. `SLICES` cuts it into equal parts for `OFS` to jump between.

### LAB: find sample offsets
`LAB` is above `INST` on the map and shows the same instrument's sample. Nothing here edits the song. The ruler is labelled with `OFS` values: `00` to `FF` across the whole sample, or slice numbers if `SLICES` is on. Zoom in to see every one labelled.

* **`Left/Right`**: Move the cursor by one offset. **`Up/Down`** moves by `10`, or by 4 slices.
* **`Audition`**: Hear the sample from the cursor.
* **`Opt + Up/Down`**: Zoom in or out, up to 32 times.
* **`Opt + Left/Right`**: Go to the previous or next instrument with a sample.

Blue lines are the offsets the open phrase plays on this instrument, and the bottom line says which steps use the one under the cursor. If the phrase row you came from has an `OFS`, the cursor starts there. `START` is the cursor's position in sample frames.

The small waveform on `PHRASE` has the same markers. The current row's is brighter and moves as you change its `OFS`.

## Effect commands
Hold `Edit` on an effect column to open the picker beside it. `Left/Right` changes group, `Up/Down` chooses an effect, and letting go puts it in the slot. `Opt` clears the slot instead. The picker only offers effects that work with the step's instrument, and shows what each value means. A new effect starts at its own default value.

| Group | What's in it |
| --- | --- |
| `SEQ` | Timing, chance, jumps, tempo and tables |
| `PITCH` | Slides, vibrato and offsets |
| `MIX` | Volume, pan, filter and sends |
| `SOUND` | The instrument's own controls: slices and direction for a sampler, shape and timbre for a synth |
| `GLITCH` | Stutters, stretches and tape effects. One at a time per track |
| `COLOR` | Distortion, flangers, pitch and filter sweeps |
| `MOVE` | Gates, pan chops, echo and reverb throws, and `FXO` |

Values are hexadecimal. `XX` is one value; `XY` is two, one per digit. Effects marked `00=OFF` stay on until you switch them off, and `FXO` clears them all.

| Command | Value | What it does |
| --- | --- | --- |
| `ARP` | `XY` | ARPEGGIO +X +Y SEMI |
| `DEL` | `XX` | DELAY NOTE XX TICKS |
| `KIL` | `XX` | CUT NOTE AFTER XX TICKS |
| `RET` | `XY` | RETRIG Y TICKS VOL X |
| `PRB` | `XX` | NOTE PROBABILITY 00-FF |
| `HOP` | `XX` | JUMP TO STEP XX |
| `GRV` | `XX` | SELECT GROOVE XX |
| `TMP` | `XX` | SET SONG BPM |
| `TBL` | `XX` | START TABLE XX |
| `TIC` | `XX` | TABLE TICK DIVIDER |
| `SLU` | `XX` | PITCH SLIDE UP |
| `SLD` | `XX` | PITCH SLIDE DOWN |
| `PRT` | `XX` | PORTAMENTO GLIDE |
| `VIB` | `XY` | VIBRATO SPD X DEP Y |
| `PIT` | `XX` | PITCH OFFSET (80=0) |
| `OFS` | `XX` | SAMPLE OFFSET / SLICE |
| `REV` | `XX` | 00=REV 01=FWD 02=TOG |
| `BSY` | `XX` | BEAT SYNC LINES |
| `VOL` | `XX` | VOICE VOLUME |
| `VSL` | `XY` | VOL SLIDE X UP Y DN |
| `PAN` | `XX` | STEREO PAN (80=C) |
| `CUT` | `XX` | FILTER CUTOFF |
| `RES` | `XX` | FILTER RESONANCE |
| `FLT` | `XX` | CUTOFF SLIDE (80=0) |
| `CHO` | `XX` | CHORUS SEND |
| `DLY` | `XX` | DELAY SEND |
| `RVB` | `XX` | REVERB SEND |
| `SHP` | `XX` | BRAIDS/WAVE SHAPE |
| `TMB` | `XX` | TIMBRE / PULSE WIDTH |
| `CLR` | `XX` | COLOR / MOD |
| `TSL` | `XX` | TIMBRE SLIDE (80=0) |
| `CSL` | `XX` | COLOR SLIDE (80=0) |
| `ATK` | `XX` | ENVELOPE ATTACK |
| `DEC` | `XX` | ENVELOPE DECAY |
| `TRG` | `XX` | RE-STRIKE EXCITER |
| `STU` | `XY` | STUT X:1/2..1/2048 Y:GATE (00=OFF) |
| `RPD` | `XY` | REPEAT PITCH DN X:SEMI Y:LEN (00=OFF) |
| `RPU` | `XY` | REPEAT PITCH UP X:SEMI Y:LEN (00=OFF) |
| `RLS` | `XY` | ROLL SLOWER X:DECEL Y:LEN (00=OFF) |
| `FRZ` | `XY` | FREEZE X:GRAIN Y:SCATTER (00=OFF) |
| `RND` | `XY` | SHUFFLE X:STEP Y:RANGE (00=OFF) |
| `TPS` | `XX` | TAPE STOP TIME (00=OFF) |
| `TPU` | `XX` | TAPE START TIME (00=OFF) |
| `SPN` | `XY` | SPIN BACK X:SPD Y:FADE (00=OFF) |
| `HLF` | `XY` | HALF SPEED X:SPD Y:TONE (00=OFF) |
| `DBL` | `XY` | 2X LOOP X:SPD Y:LEN (00=OFF) |
| `AKA` | `XY` | AKAI STRETCH X:CYC Y:SPD (00=OFF) |
| `SLK` | `XY` | SILK STRETCH+JET X:SPD Y:FLG (00=OFF) |
| `PRE` | `XX` | DECIMORT PREAMP 00-FF=+30DB (00=OFF) |
| `CRU` | `XY` | BITCRUSH X:BITS Y:RATE (00=OFF) |
| `DRV` | `XY` | DISTORT PEDAL X:GAIN Y:TONE (00=OFF) |
| `JET` | `XY` | JET FLANGER X:RATE Y:FB (00=OFF) |
| `CMB` | `XY` | COMB FILTER X:PITCH Y:FB (00=OFF) |
| `RNG` | `XY` | RING MOD X:FREQ Y:DRIFT (00=OFF) |
| `DET` | `XY` | DETUNE SPREAD X:CENTS Y:WID (00=OFF) |
| `SHF` | `XY` | PITCH SHIFT X:INT Y:MIX (00=OFF) |
| `WOB` | `XY` | BAND WOBBLE X:RATE Y:RES (00=OFF) |
| `GAT` | `XY` | TRANCE GATE X:RATE Y:LEN (00=OFF) |
| `PCH` | `XY` | PAN CHOP X:RATE Y:WIDTH (00=OFF) |
| `SKP` | `XY` | GRID SKIP X:STEP Y:EVERY (00=OFF) |
| `LPS` | `XY` | LP SWEEP X:CUT Y:BEATS (00=OFF) |
| `HPS` | `XY` | HP SWEEP X:CUT Y:BEATS (00=OFF) |
| `EHT` | `XX` | ECHO THROW SEND (00=RELEASE) |
| `RVT` | `XX` | REVERB THROW SEND (00=RELEASE) |
| `FXO` | `00` | CLEAR ALL ROLLER FX ON TRACK |

## Command line
```text
domtracker --project song.dtr      Open a song
domtracker --sample break.wav      Load a WAV into instrument 03
domtracker --render out.wav 30     Render 30 seconds to a WAV without opening a window
domtracker --version               Show the version
```
`DOMTRACKER_WIDTH` and `DOMTRACKER_HEIGHT` set the window size. `DOMTRACKER_AUDIO_BUF` sets the audio buffer in samples, 256 to 4096: raise it if you hear crackling.
