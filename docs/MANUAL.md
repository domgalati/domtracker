# DomTracker manual

New here? Start with the [README](../README.md), which covers what DomTracker is and how to install it.

## How a song is built
* **Phrase**: 16 steps of notes. Each step has a note, a velocity, an instrument and three effect columns.
* **Chain**: up to 16 phrases in a row, each with its own transpose.
* **Song**: a grid of chains, 8 tracks wide and up to 256 rows long.
* **Instrument**: a synth or a sample, with its own envelope, filter, effect sends and two modulators.
* **Table**: a small, fast sequence of transposes and effects that an instrument can run on its notes.
* **Groove**: how many ticks each step lasts, for swing and shuffle.

A song holds 255 chains, 255 phrases, 128 instruments, 255 tables and 32 grooves. Numbers on screen are hexadecimal.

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

On a Mac, use `W` for Audition: macOS uses `Ctrl` with the arrow keys to switch desktops.

### Screen Map
```text
  PROJECT    | GROOVE     LAB
SONG   CHAIN | PHRASE  INST  TABLE
   MIXER     |      PERFORM
```
Going up or down and back returns you to the screen you came from. Moving right from `SONG` to `TABLE` opens whatever is under the cursor.

### M8 / LSDJ Chords
* **Hold `Select`** (keyboard: hold `Shift`, or `Tab`): Show the screen map; the D-Pad moves around it. On a gamepad, `L1 + D-Pad` makes the same moves without the map.
* **Tap `Edit`**: Insert value / audition note. While the song plays, editing on `INST` and `LAB` doesn't audition; press `Audition` to hear the sound on its own
* **`Edit + Left/Right`**: Fine adjust (`±1` / semitone)
* **`Edit + Up/Down`**: Coarse adjust (`±16` / octave)
* **`Opt + Edit`**: Clear/cut cell. Clearing a note also clears the volume, instrument and effects on its step (on an already empty note: enter a note-off)
* **`Opt + D-Pad`**: Move without leaving the screen: previous/next track and phrase (`PHRASE`), track and song row (`CHAIN`), page (`SONG`), table (`TABLE`), ±16 and the instrument's other pages (`INST`), sampler and zoom (`LAB`)
* **`Shift + Opt`**: Start a block selection (on `MIXER`: solo). See [Working with blocks](#working-with-blocks)
* **`Audition + Opt`**: Paste
* **`Audition + Edit`** (`Ctrl+Z`): Undo; add `Shift` to redo
* **`Shift + Edit`**: Clone Chain or Phrase into next unused slot
* **`Play`**: Play the song, or loop the current phrase on the `PHRASE` screen. `Shift + Play` does the other one

The bottom row always shows the controls for where you are, with gamepad or keyboard names, following whichever you used last. While you hold `Edit`, `Opt`, `Shift`, `Audition` or `Select`, it shows what the other buttons do together with it. Messages appear at the top, in place of the song name for a moment.

### Working with blocks
Blocks work on `SONG`, `CHAIN`, `PHRASE` and `TABLE`. Press `Shift + Opt` to select the cell under the cursor. Press it again for the whole column, again for everything, and once more to cancel. The D-Pad resizes the block, and an effect's name always brings its value along. Once you've copied something, the bottom row shows how to paste it wherever it fits.

* **`Edit + Left/Right`**: Move every value in the block by 1, or notes by a semitone
* **`Edit + Up/Down`**: Move every value by 16, or notes by an octave
* **`Opt`**: Copy
* **`Opt + Edit`**: Cut
* **`Audition + Opt`**: Paste. With a block selected, it pastes from the block's top left corner
* **`Audition + Edit`**: Undo. Everything you change while holding `Edit` once is a single undo, and the block stays selected

Adjusting everything changes instrument numbers too, so select just the note column to transpose. Empty cells, note-offs and effect names don't change. Notes stop together when one reaches the end of the range, so a tune keeps its shape; other values each stop at their own limit.

### LIVE mode: launch chains like clips
On the `SONG` screen, `Select + Left` (keyboard: `Shift + Left`) switches between SONG and LIVE. In LIVE mode every cell is a clip and every row is a scene. Editing works as usual, and only what `Play` does here changes:

* **`Play`**: Launch the chain under the cursor. It takes over its track on the next bar and loops until you launch something else there. If that chain is already playing, stop it on the next bar; press again before then to keep it going. On an empty cell, stop the track.
* **`Play` on a row number**: Launch the whole row, or stop it on the next bar if all of it is already playing. The row numbers are one step left of track 1, and only in LIVE mode. Nothing can be edited there.
* **`Shift + Play`**: Launch the whole row from any track, restarting any of its chains that are already playing. Empty cells stop their tracks.
* **`Audition + Play`**: Stop everything.

Queued cells blink until the bar. If nothing is playing, a launch starts straight away. A phrase you started on the `PHRASE` screen keeps looping while you launch chains on other tracks. To stop it, launch something else on its track, or press `Play` on an empty cell there. Launching ends any PERFORM move on that track, and moves made afterwards play on the clip and drop back into it.

Switching back to SONG interrupts nothing: each track finishes its chain, then plays on down the song from that row. A phrase started on the `PHRASE` screen just keeps looping. Tracks may be on different rows by then; launch a row first to line them up.

### PERFORM: independent playheads and live effects
Every track has its own playhead that you can bend while the song plays, and effects you can play over it. The song keeps running silently underneath, so a track always comes home exactly on time, and nothing you do here edits the song.

* **`Up/Down`**: Choose a move: `LOOP` the last few steps, `REVERSE` through the pattern, or an effect.
* **`Left/Right`**: Change its amount. Nothing plays unless you're holding `Edit`, so you can set a move up first. `LOOP` goes from 8 steps down to 1, then to `1/2` and `1/4` of a step. Each move remembers its amount.
* **`Audition + Up/Down`**: Choose a track.
* **Hold `Edit`**: Play the move from the next step; let go to send the track home. `LOOP 1/2`, the 1/32 stutter, waits for the next 1/8 note and repeats the sound that lands there.
* **While holding `Edit`**: `Left/Right` changes the amount live, so turning `LOOP` down is a roll. `Up/Down` swaps `LOOP` with `REVERSE`, or one effect with another.
* **`Opt`**: Latch the move so it keeps going hands-free, or release it. After changing the amount of a latched move, press `Opt` to switch to the new one. Pressing `Opt` while holding `Edit` latches what you're playing.
* **Tap `Audition`**: Add the track to a group, or remove it. Moves are then played on the whole group.
* **`Shift + Edit`**: Regroup. Every bend and effect ends together on the next bar.

The effects are ordinary Roller commands, so you can write the same sound into a phrase. `LP SWEEP` repeats only on PERFORM: in a phrase, each `LPS` closes the filter once and leaves it closed.

| Effect | What it does | Amounts and their commands |
| --- | --- | --- |
| `SHUFFLE` | Play recent slices in a random order | `1/4` `RND C2`, `1/8` `RND 16`, `1/16` `RND 46`, `1/32` `RND 86` |
| `TAPE STOP` | Slow to a stop over some beats | `1/2BT` `TPS 02`, `1 BT` `TPS 04`, `2 BT` `TPS 08`, `4 BT` `TPS 10` |
| `FREEZE` | Hold the sound as a cloud of grains | `SMALL` `FRZ 44`, `MID` `FRZ 84`, `LARGE` `FRZ F4` |
| `GATE` | Chop into pulses | `1/8` `GAT 28`, `1/16` `GAT 48`, `1/32` `GAT 88`, `1/64` `GAT C8` |
| `CRUSH` | Bitcrush | `LOW` `CRU 64`, `MID` `CRU A8`, `HIGH` `CRU DC` |
| `LP SWEEP` | Close a lowpass filter over this many beats, then open it and start again | `1/2BT` `LPS C4`, `1 BT` `LPS C7`, `2 BT` `LPS CB`, `4 BT` `LPS CF` |
| `COMB` | Ring at a note, like a plucked string or a metal tube. Changing the note while it plays slides to it | `C-2` to `C-5` in semitones: `C-2` `CMB 24`, `C-3` `CMB 30`, `C-4` `CMB 3C`, `C-5` `CMB 48` |
| `ECHO` | Throw the track into the echo; the tail rings on | `LOW` `EHT 60`, `MID` `EHT C0`, `HIGH` `EHT FF` |
| `REVERB` | Throw the track into the reverb; the tail rings on | `LOW` `RVT 60`, `MID` `RVT C0`, `HIGH` `RVT FF` |

A track can have one bend and one effect at a time: latch `LOOP 4`, then hold `LP SWEEP` over it. Letting go of an effect brings back whatever the phrase had set, and nothing in the phrase, not even `FXO`, can cut a live effect short.

The solid block is what you hear; the outline is where the track will come home to. The effect's name and amount appear above the track. The header says `BENT` on every screen while any track has a bend or effect. Loops of odd lengths (`LOOP 3`) drift against the other tracks. Long samples are cut and looped too, even if they were only triggered once.

### MIXER: levels, pan, mutes and shared effects
`Left/Right` moves along the eight tracks and then to the settings on the right. On a track, `Down` goes to its pan and `Up` back to its level. `Edit + D-Pad` changes the value.

Pan moves everything on the track left (`00`) or right (`FF`) of where its instruments are. `80` leaves them where they are. The `PAN` effect sets an exact position instead, which the track's pan doesn't move.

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

## PROJECT: song settings, files and export
`Edit + D-Pad` changes a value, and `Edit` opens or runs the other rows.

| Row | What it does |
| --- | --- |
| `TEMPO` | 40 to 255 BPM |
| `TRANSPOSE` | Shifts every instrument by up to 24 semitones either way, samples and drums included |
| `OUT VOL` | Volume of the whole song |
| `NAME` | Renames the song. `Up/Down` changes the letter, `Left/Right` moves, `Audition` deletes, `Edit` accepts and `Opt` cancels |
| `LOAD` | Opens a `.dtr` song, or [makes a song from a `.mod` file](#opening-mod-files) |
| `SAVE` | Saves to a file named after the song |
| `BUNDLE` | Saves a copy of the song together with its samples |
| `NEW SONG` | Starts a blank song |
| `THEME VIEW`, `FONT` | Changes how DomTracker looks |
| `RENDER VIEW` | Exports WAV files |
| `TIME STATS` | Shows the battery, time spent on the song and how much of it is used |
| `QUIT` | Closes DomTracker |

Songs, bundles and exports are saved in the folder DomTracker runs from. On the TrimUI Brick, that's the `domtracker` folder. On a Mac, it's `DomTracker` in your Music folder, unless you start it from a terminal.

### Saving
* A `*` after the song name means unsaved changes. `NEW SONG`, `LOAD` and `QUIT` then ask you to hold `Edit` to discard, or save first.
* `SAVE` asks before replacing a file that belongs to a different song. Re-saving the open song never asks.
* Unsaved work is autosaved every 20 seconds to `.domtracker-autosave.dtr` in the working directory and offered at the next launch.

### Bundling a song with its samples
**A song remembers where its WAV files are, but doesn't contain them.** If you move or delete a sample, or copy only the `.dtr` to another device, that instrument will be silent.

`BUNDLE` makes a folder called `SONGNAME_bundle` with the song and a copy of every sample it uses. Move that whole folder to back the song up, share it, or take it from your PC to your handheld.

### Opening .mod files
`LOAD` also lists `.mod` files, the format of ProTracker and many other trackers. Choosing one makes it into a DomTracker song and opens it. The `.mod` itself isn't changed.

* The song goes in a new folder named after it, with its samples and a report, `IMPORT.txt`. A folder that's already there is never replaced: the new one gets a number instead.
* The report lists anything that was left out or approximated.
* The song plays through once in the order the module does, so jumps and loops inside patterns are written out in full.
* Channels become tracks, and the ones without notes are skipped. The Amiga's hard left and right panning is narrowed to halfway. You can change it for each track on `MIXER`.
* `SAVE` works as usual and puts the song in the folder DomTracker runs from. It still uses the samples in the new folder, so keep that.

A module can't be opened if it uses more than 8 channels or more than 255 different phrases. The message says by how much. The oldest `.mod` files, with 15 samples, can't be read either.

These sound different from the original:

| In the module | In DomTracker |
| --- | --- |
| Glissando (`E3x`), finetune changes (`E5x`), vibrato and tremolo waveforms (`E4x`, `E7x`), inverted loops (`EFx`) | Left out |
| Tempos below 40 | Raised to 40 |

Playing from partway through can start at the wrong speed, because the module set it earlier in the song. It's right again at the next speed change.

### Exporting to WAV
Open `RENDER VIEW`, set these with `Edit + D-Pad`, then go down to `ACTION` and press `Edit`:

* **`MODE`**: `STEREO MIX` makes one file, `SONGNAME_mix.wav`. `INDIV STEMS` makes a file for each track used in the song, `trk1.wav` to `trk8.wav`, in a folder called `SONGNAME_stems`.
* **`LENGTH`**: How much to export, from 1 to 64 bars of 4 beats.

Exports always start from the top of the song. They stop exactly at the last bar, so add one if you want echoes and reverb to ring out. A stereo mix leaves out muted tracks; stems ignore mutes and solos. PERFORM moves aren't recorded.

You can keep working while it exports. Press `Edit` again to cancel. Exporting again replaces the earlier files, so rename any you want to keep. For more than 64 bars, use `--render` from the [command line](#command-line).

### Themes and fonts
* Hold `Edit` and press left or right on `FONT` to try all 12.
* In `THEME VIEW`, hold `Edit` and press left or right on `PRESET` to try the 6 themes.
* To make your own, choose a colour with `Up/Down` and red, green or blue with `Left/Right`, then change it with `Edit + D-Pad`. The last row puts the preset's colours back.
* Your theme and font are remembered in `~/.config/domtracker/settings.txt` (or under `$XDG_CONFIG_HOME`), and in `%APPDATA%\domtracker` on Windows.

## Instruments
On `INST`, `Left/Right` chooses an instrument, `Up/Down` chooses a row and `Edit + D-Pad` changes it. The strip at the top shows the instrument's pages, with the open one lit and arrows to the ones above and below. `TYPE` sets what kind it is:

* **MACROSYN**: the 48 models of Mutable Instruments Braids.
* **WAVSYNTH**: `PULSE`, `SAW`, `TRI`, `SINE`, `NOISE`, `SUPRSAW`, `RING` and `FOLD`.
* **ANALOG**: three oscillators and a sub, for pads and basses. See [below](#analog-pads-and-basses).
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
| `TABLE` | The table its notes run, if any. `Edit` picks an unused one, `Opt + Edit` removes it |

The synths also have a sound to choose (`SHAPE`, `WAVE` or `CHANNEL`), two controls for shaping it, and `TRANSPOS`, which shifts the instrument by up to 48 semitones either way.

A new `SAMPLER` starts with `SUSTAIN` at `FF` and the rest of its envelope at `00`, so the sample plays as it is until a note-off, the next note or its end. If you change `TYPE` after editing the envelope, your settings stay.

When you audition a sound with `SUSTAIN`, it lasts for as long as you hold the button. For a pad, try a slow `ATTACK`, some `SUSTAIN` and a long `RELEASE`, then end its notes with note-offs. `KIL` still cuts a note dead, whatever its `RELEASE`.

### MOD: envelopes and LFOs for the filter and more
Every instrument has two modulators, on a second page of `INST`. Press `Down` past `TABLE`, or `Opt + Down`, to open it, and `Opt + Up` to go back.

| Rows | What they do |
| --- | --- |
| `TYPE` | `ENVELOPE`, which runs once per note, or an LFO, which repeats: `LFO SIN`, `LFO TRI`, `LFO RMP` or `LFO SQR`. `Opt + Edit` here removes the modulator |
| `DEST` | What it moves: `PITCH`, `VOLUME`, `CUTOFF`, `RES`, `TIMBRE`, `COLOR` or `PAN`. On `ANALOG`, those two are `WIDTH` and `SUB`, and there is also `FM 2>1`. Samplers have neither |
| `AMOUNT` | How far, from `-7F` to `+7F`. Negative amounts move it the other way |
| `ATTACK`, `DECAY`, `SUSTAIN`, `RELEASE` | An envelope's shape. They work like the volume envelope's |
| `RATE` | An LFO's speed |

**For a filter envelope, turn `CUTOFF` down first.** The envelope adds to it, so a filter that's already open has nowhere to go. A modulator's `RELEASE` is only heard while the sound is fading, so the instrument needs some `RELEASE` too.

### ANALOG: pads and basses
Three oscillators play together through one filter, in the style of a Juno or SH-101. Press `Edit` on `OSCS`, or `Opt + Up`, to open their page, and `Opt + Down` to go back.

| Rows | What they do |
| --- | --- |
| `WAVE` | `SAW`, `PULSE`, `SINE` or `NOISE` |
| `LEVEL` | How loud it is in the mix. `00` turns it off |
| `TUNE`, `FINE` | Semitones and cents above or below the note |
| `FM 2>1` | How far oscillator 2 bends oscillator 1: a little growls, a lot clangs |
| `FM 3>2` | How far oscillator 3 bends oscillator 2. With `FM 2>1` up too, it reaches oscillator 1 |

On the main page, `WIDTH` is the pulse width of every `PULSE` oscillator (`80` is a square), and `SUB` is the level of a square one octave below oscillator 1. In a phrase, `TMB` sets the width, `CLR` the sub, and `SHP 00` to `SHP 03` the wave of oscillator 1.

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

WAV files can be 8, 16, 24 or 32-bit PCM, or 32-bit float, in mono or stereo. With `BEATSYNC` off, `C-4` plays a sample at its original speed.

`PLAYMODE` sets what happens at the end:

| Mode | |
| --- | --- |
| `FWD` | Play once |
| `REV` | Play once, backwards |
| `FWDLOOP` | Go back to the start of the loop and keep going |
| `PINGPNG` | Play forwards, then backwards, and so on |

The whole sample loops unless you set loop points.

### Looping part of a sample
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

#### How each slice plays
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

## Tables: a sequence inside a note
A table has 16 rows, each with a transpose (`TRN`), a volume (`VL`) and three effects. It runs much faster than a phrase, one row every tick, and a normal step is 6 ticks long. That makes it good for quick runs of notes, pitch sweeps and tremolo.

1. On `INST`, go to `TABLE` and press `Edit` to give the instrument an unused table.
2. Hold `Shift` and press right to open it.
3. Fill in rows the way you would in a phrase. `Opt + Left/Right` changes table, and `Opt + Up/Down` moves by `10`.

After row `F` the table goes round again. To stop it, put `HOP` on a row with that row's own number, and it stays there. `HOP` to an earlier row loops just part of the table. `TIC XX` slows it to one row every `XX` ticks.

```text
     TRN  VL  FX1
0    +00  --  ------    the note
1    +04  --  ------    up 4 semitones
2    +07  --  HOP 02    up 7, and stay there
```

The table starts over on every step that names an instrument. In a phrase, `TBL XX` starts any table on the track and `TBL FF` stops it. Some commands only work in phrases, so the picker leaves them out here.

## Grooves: swing and shuffle
A groove sets how many ticks each step lasts. The normal length is 6. On `GROOVE`, `Left/Right` chooses a groove, `Up/Down` a row, and `Edit + D-Pad` changes the ticks.

The rows are used in turn and repeat, stopping at the first empty one (`--`). For swing, make the first step longer than the second:

| Rows | Feel |
| --- | --- |
| `06` `06` | Straight |
| `07` `05` | Swing |
| `08` `04` | Heavy swing |

Pairs that add up to 12 keep the song at the same speed. Every track starts on groove `00`, so changing that one swings the whole song. To swing just one track, set up another groove and put `GRV XX` in its phrase; it lasts until the next `GRV`.

## Effect commands
Hold `Edit` on an effect column to open the picker beside it. `Left/Right` changes group, `Up/Down` chooses an effect, and letting go puts it in the slot. `Opt` clears the slot instead. The picker only offers effects that work with the step's instrument, and shows what each value means. A new effect starts as a copy of the last one you entered or cleared, value included. Choose a different effect and it starts at its own default value.

| Group | What's in it |
| --- | --- |
| `SEQ` | Timing, chance, jumps, tempo and tables |
| `PITCH` | Slides, vibrato and offsets |
| `MIX` | Volume, tremolo, pan, filter and sends |
| `SOUND` | The instrument's own controls: slices and direction for a sampler, shape and timbre for a synth |
| `GLITCH` | Stutters, stretches and tape effects. One at a time per track |
| `COLOR` | Distortion, flangers, pitch and filter sweeps |
| `MOVE` | Gates, pan chops, echo and reverb throws, and `FXO` |

Values are hexadecimal. `XX` is one value; `XY` is two, one per digit. Effects marked `00=OFF` or `80=OFF` stay on until you switch them off, and `FXO` clears them all.

Some effects go both ways from a center of `80`: higher values go up and lower ones go down, faster or further the more you move away. `PSL 90` slides the pitch up and `PSL 70` slides it down just as fast. For `RPT`, only the first digit does this: each repeat goes up a semitone with `9`, two with `A`, and down a semitone with `7`, two with `6`. `8` is off.

`VSL` slides the volume while its step plays: the first digit slides up and the second slides down, in 64ths of full volume on each tick after the first. At the usual 6 ticks a step, `VSL 0F` takes a full-volume note to silence within the step, and `VSL 04` takes off about a third. To keep sliding, put it on the next steps too.

`TRM` makes the volume rise and fall while its step plays, then puts it back. The first digit is the speed: `4` takes 16 ticks to go up and down once, `8` takes 8. The second is how far it goes each way, in 16ths of full volume, so `TRM 84` moves a quarter up and a quarter down. A note already at full volume can only get quieter. Put it on the next steps too to keep it going. Either digit at `0` does nothing.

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
| `PSL` | `XX` | PITCH SLIDE (80=0) |
| `PRT` | `XX` | PORTAMENTO GLIDE |
| `VIB` | `XY` | VIBRATO SPD X DEP Y |
| `PIT` | `XX` | PITCH OFFSET (80=0) |
| `OFS` | `XX` | JUMP TO SAMPLE OFFSET (80=HALFWAY) |
| `SLC` | `XX` | JUMP TO SLICE XX |
| `REV` | `XX` | 00=REV 01=FWD 02=TOG |
| `BSY` | `XX` | BEAT SYNC LINES |
| `VOL` | `XX` | VOICE VOLUME |
| `VSL` | `XY` | VOL SLIDE X UP Y DN |
| `TRM` | `XY` | TREMOLO SPD X DEP Y |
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
| `RPT` | `XY` | REPEAT PITCH X:DN/UP Y:LEN (80=OFF) |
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
| `CMB` | `XX` | COMB FILTER NOTE (00=OFF) |
| `CMF` | `XX` | COMB FEEDBACK (00=NORMAL) |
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

`CMB` tunes the comb filter to a note, so you can play melodies on it: each step with a `CMB` slides it to that note, and `CMB 00` switches it off. On its value, a big step is an octave, and the panel beside the phrase names the note. The note is always the one you set, whatever the chain transposes. `CMF` sets how long it rings, and lasts until `CMF 00` or `FXO`. It also changes `COMB` on PERFORM.

## Command line
```text
domtracker --project song.dtr      Open a song
domtracker --sample break.wav      Load a WAV into instrument 03
domtracker --render out.wav 30     Render 30 seconds to a WAV without opening a window
domtracker --version               Show the version
```
`DOMTRACKER_WIDTH` and `DOMTRACKER_HEIGHT` set the window size. `DOMTRACKER_AUDIO_BUF` sets the audio buffer in samples, 256 to 4096: raise it if you hear crackling.
