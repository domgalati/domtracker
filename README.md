# DomTracker *(working title)*

An open-source, DRM-free, Dirtywave M8 / LSDJ / Renoise-inspired music tracker built in Rust for Linux desktop and Linux ARM handhelds (TrimUI Brick, Anbernic XX/353/40XX, PortMaster).

## Phase 1 Highlights
* **Mutable Instruments Braids (48 models):** Wraps the audited, rate-rescaled C++ Braids engine (`crates/braids-sys`, compiled with `-fwrapv`) with a 15 Hz DC blocker, click-free AHD envelope, ZDF state-variable filter, and 2 per-instrument modulators.
* **Pure-Rust Wavsynth:** 8 band-limited / digital synth shapes (`PULSE`, `SAW`, `TRI`, `SINE`, `NOISE`, `SUPRSAW`, `RING`, `FOLD`).
* **Chiptune:** the Game Boy and NES sound channels: `GBPULSE`, `GBWAVE`, `GBNOISE`, `NESPULSE`, `NESTRI`, `NESNOISE`, `NESDPCM` (built-in 1-bit drums) and `NESSAW` (the VRC6 cartridge chip; a stock NES has no saw). The two parameter rows are named for the channel (`DUTY`, `SWEEP`, `MODE`...) and respond to `TMB` / `CLR`; `SHP` switches channel.
* **Renoise-Style Beat Sync Sampler:** Load any PCM/Float `.wav` (or play the built-in breakbeat), set `BEATSYNC = REPITCH` and `SYNCLINE` (e.g. `16` lines = 1 bar), and the sample stays mathematically locked to your song BPM & groove—plus equal beat slicing (`SLICES`) for `OFS` breakbeat chopping and `REV` direction flips.
* **LSDJ / M8 Sequencer + Renoise & Roller Glitch FX Commands:** 8 tracks, 256 song rows, 255 chains, 255 phrases (note, velocity, instrument, **3 FX columns**), 255 tables (transpose, velocity, **3 FX columns**), 32 grooves, classic Renoise/M8 FX (`ARP`, `DEL`, `KIL`, `RET`, `PRB`, `SLU`/`SLD`/`PRT`/`VIB`, `OFS`/`REV`/`BSY`, `TMB`/`CLR`/`TRG`), plus **per-track Roller live glitch FX** (`STU`, `RPD`/`RPU`, `RLS`, `FRZ`, `RND`, `TPS`/`TPU`/`SPN`, `HLF`/`DBL`, `AKA` Akai stretch, `SLK` Silk stretch+jet, `PRE` Decimort-modeled preamp, `CRU`, `DRV`, `JET`, `CMB`, `RNG`, `DET`, `SHF`, `WOB`, `GAT`, `PCH`, `SKP`, `LPS`/`HPS`, `EHT`/`RVT` throws, `FXO` clear — all latched, ~9 MB total RAM across all 8 tracks for 512 MB handhelds).
* **D-Pad First UI & Zero-Sysroot SDL2 Runtime:** Crisp 320×240 pixel framebuffer with live oscilloscope and a hold-Select screen map, dynamically loading system `libSDL2-2.0.so.0` (compatible with Knulli's custom `mali` SDL2 driver on the TrimUI Brick, and never disabled by handheld power/volume input devices).

## Build & Run (Linux Desktop)
Requires `cargo` and `g++` (and system runtime `libSDL2-2.0.so.0`; no `libsdl2-dev` needed):

```bash
cargo run --release
```

Offline render test (exports 6 seconds of the built-in Braids + Beat-Sync breakbeat demo to WAV):
```bash
cargo run --release -- --render demo.wav 6
```

Load your own breakbeat `.wav` into the Beat-Synced Sampler (Instrument `03`):
```bash
cargo run --release -- --sample /path/to/amen.wav
```

Run the full unit & DSP test suite:
```bash
cargo test
```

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
  PROJECT    |      GROOVE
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
* **`Opt + D-Pad`**: Move without leaving the screen: previous/next track and phrase (`PHRASE`), track and song row (`CHAIN`), page (`SONG`), table (`TABLE`), ±16 (`INST`)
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

Queued cells blink until the bar. If nothing is playing, a launch starts straight away. Launching ends any PERFORM move on that track, and moves made afterwards bend the clip and drop back into it.

Switching back to SONG interrupts nothing: each track finishes its chain, then plays on down the song from that row. Tracks may be on different rows by then; launch a row first to line them up.

### PERFORM: independent playheads
Every track has its own playhead that you can bend while the song plays. The song keeps running silently underneath, so a track always comes home exactly on time, and nothing you do here edits the song.

* **`Left/Right`**: Choose a track. **`Up/Down`**: Choose a move: `LOOP` the last 1, 2, 3, 4, 6 or 8 steps, or `REVERSE` through the pattern.
* **Hold `Edit`**: Play the move from the next step; let go to send the track home. `Up/Down` while holding changes the move live, so 8 → 4 → 2 → 1 is a roll.
* **`Opt`**: Latch the move so it keeps going hands-free, or release it. Pressing `Opt` while holding `Edit` latches what you're playing.
* **`Audition`**: Add the track to a group, or remove it. Moves are then played on the whole group.
* **`Shift + Edit`**: Regroup. Every bent track comes home together on the next bar.

The solid block is what you hear; the outline is where the track will come home to. The header says `BENT` on every screen while any track is bent. Loops of odd lengths (`LOOP 3`) drift against the other tracks. Long samples are cut and looped too, even if they were only triggered once.

### Saving
* A `*` after the song name means unsaved changes. `NEW SONG`, `LOAD` and `QUIT` then ask you to hold `Edit` to discard, or save first.
* `SAVE` asks before replacing a file that belongs to a different song. Re-saving the open song never asks.
* Unsaved work is autosaved every 20 seconds to `.domtracker-autosave.dtr` in the working directory and offered at the next launch.
* The theme is stored in `~/.config/domtracker/settings.txt` (or under `$XDG_CONFIG_HOME`).

## TrimUI Brick (Knulli) Cross-Compile & Deploy
```bash
BRICK_HOST=<brick-ip> ./tools/brick/deploy.sh
```
Or build the ARM64 binary locally without deploying:
```bash
./tools/brick/deploy.sh
```
