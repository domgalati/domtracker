# DomTracker

[![CI](https://github.com/domgalati/domtracker/actions/workflows/ci.yml/badge.svg)](https://github.com/domgalati/domtracker/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/domgalati/domtracker?include_prereleases)](https://github.com/domgalati/domtracker/releases)
[![Licence: GPL v3](https://img.shields.io/badge/licence-GPLv3-blue)](LICENSE)

**A free, open-source music tracker for handhelds.** Write songs, chop up breaks and perform them live, using nothing but the buttons. It also runs on Windows, macOS and Linux, for convenience or if you don't have a handheld.

<p align="center">
  <img src="docs/images/phrase.png" width="48%" alt="A phrase that jumps around the slices of a drum break">
  <img src="docs/images/perform.png" width="48%" alt="The PERFORM screen: eight tracks with badges for the moves playing on each, and below them four pads laid out like the buttons, two of them held">
</p>

> **This is a beta, and DomTracker is a working title.** It's ready to make music with, but save often and keep copies of songs you care about.

## What's a tracker?
If you've used a Dirtywave M8, LSDJ or Renoise, you'll feel at home. If you haven't, the [first five minutes](#your-first-five-minutes) section below will get you going.

## What it can do

### Play your song like an instrument
Every track has its own playhead, and on the **PERFORM** screen you can grab it. The four face buttons are pads: hold one to loop the last few steps, tighten that into a roll, run the pattern backwards or tape-stop the whole band, and hold several to stack them. There are 24 moves, and the D-pad shapes them as they play. Let go, and the track drops back in exactly where it would have been. Nothing you do there changes the song.

Effects start the moment you press, or wait for the next beat or bar if you'd rather. Six empty banks are there for laying out your own pads.

**LIVE** mode turns your song into a grid of clips. Launch one part or a whole row, and it comes in on the next bar.

<p align="center">
  <img src="docs/images/live.png" width="48%" alt="LIVE mode: a grid of chains, with playing cells marked and the next ones outlined">
  <img src="docs/images/perform-pads.png" width="48%" alt="A PERFORM bank of your own, with STUTTER on two pads at different rates and a move being chosen for a third">
</p>

### Chop up breaks
Load a drum loop and set how many steps it lasts, and it follows your song's tempo. In the **LAB**, one button puts a slice on every drum hit. Each slice can have its own volume, pitch, fade and direction, and your `.wav` file never changes.

In a phrase, jump to any slice while the break is still ringing. The sound carries on through the jump, so you can reorder a loop without retriggering a note.

<p align="center">
  <img src="docs/images/lab.png" width="48%" alt="The LAB: a drum break cut into numbered slices">
  <img src="docs/images/lab-settings.png" width="48%" alt="Settings for each slice: one is louder, one fades out and one is reversed">
</p>

### Mad effect commands
There are over 80, and every step has room for three. Hold a button to browse them by group, with a short explanation of what each value does.

- **Glitch:** stutters, slowing rolls, shuffled slices, freezes, tape stops, spin-backs and Akai-style time-stretching.
- **Colour:** distortion, bitcrushing, ring modulation, a jet flanger, and a comb filter you can play tunes on.
- **Movement:** gates, pan chops, and throws that send a single snare into the echo.
- **The tracker classics:** arpeggios, slides, vibrato, retriggers, chance and jumps.

Tables run a tiny sequence inside a note, and any track can have its own groove.

<p align="center">
  <img src="docs/images/effects.png" width="48%" alt="The effect picker open beside a phrase, with the comb filter chosen">
  <img src="docs/images/mod.png" width="48%" alt="The MOD page: an envelope and an LFO, both moving a filter">
</p>

### Five kinds of instrument
There are 8 tracks, and any of them can play any sound.

- **MACROSYN:** 61 synth models from Mutable Instruments Braids and Plaits, two well-known Eurorack modules. They include whole chords on one track, 96 six-operator FM patches, and speech.
- **RINGS:** bells and plucked strings that ring over each other, from Mutable Instruments Rings.
- **ANALOG:** three oscillators and a sub, in the style of a Juno or SH-101, with FM between them. Tune them apart to play whole chords on one track.
- **CHIPTUNE:** the NES and Game Boy sound channels, plus the saw from the VRC6 cartridge chip.
- **SAMPLER:** your own `.wav` files, sliced, looped, reversed or matched to the tempo.

Each one has its own envelope, filter, effect sends and two modulators. Browse the synth models from a menu that shows what each control does and draws the sound's waveform and spectrum.

On the **MIXER**, any track can duck another, to make room for a kick or make a pad pump.

<p align="center">
  <img src="docs/images/shapes.png" width="48%" alt="The menu of synth models, with FM KEYS chosen, what its controls do, and its waveform and spectrum">
  <img src="docs/images/mixer.png" width="48%" alt="The MIXER: a level, pan and ducking for each track, and the shared chorus, delay and reverb">
</p>

### Light enough for a handheld
The sound engine is built for small, slow processors. On a TrimUI Brick, a test song with all 8 tracks busy and three effects on each uses less than half of the time there is for making sound.

### Bring songs in, and take them out
- **Open `.mod` files** and turn old tracker modules into songs you can edit.
- **Export WAV**, a whole song or just a few bars, as one stereo mix or a file per track, to finish in other software.
- **Save instruments** to use in any song, with their tables and samples.
- **Bundle a song with its samples** to move it between your handheld and a computer. If samples go missing, DomTracker helps you find them.

It's all explained in the **[manual](docs/MANUAL.md)**, which has [recipes to try](docs/MANUAL.md#recipes).

## Download
| System | Latest version |
| --- | --- |
| **TrimUI Brick** | [domtracker-trimui-brick.zip](https://github.com/domgalati/domtracker/releases/latest/download/domtracker-trimui-brick.zip) |
| **Windows** | [domtracker-windows-x86_64.zip](https://github.com/domgalati/domtracker/releases/latest/download/domtracker-windows-x86_64.zip) |
| **macOS** | [domtracker-macos.zip](https://github.com/domgalati/domtracker/releases/latest/download/domtracker-macos.zip) |
| **Linux** | [domtracker-linux-x86_64.tar.gz](https://github.com/domgalati/domtracker/releases/latest/download/domtracker-linux-x86_64.tar.gz) |

These links always get the newest version. See [what's new](https://github.com/domgalati/domtracker/releases/latest), or browse [older versions](https://github.com/domgalati/domtracker/releases).

### TrimUI Brick (Knulli)
1. Download [domtracker-trimui-brick.zip](https://github.com/domgalati/domtracker/releases/latest/download/domtracker-trimui-brick.zip) and unzip it.
2. Copy `DomTracker.sh` and the `domtracker` folder into `roms/ports` on your SD card or over the network.
3. Update the games list, then open **DomTracker** from Ports.

Your songs are saved in `domtracker/songs`, unless you choose another folder. To update, copy the new files over the old ones; your songs stay put.

Other 64-bit ARM Linux handhelds may work too, but haven't been tested. If the picture is the wrong size, change `DOMTRACKER_WIDTH` and `DOMTRACKER_HEIGHT` in `DomTracker.sh`.

### Windows
1. Download [domtracker-windows-x86_64.zip](https://github.com/domgalati/domtracker/releases/latest/download/domtracker-windows-x86_64.zip) and unzip it.
2. Open `domtracker.exe`.

Windows may warn that it doesn't recognise the app, because the program isn't signed. Choose **More info**, then **Run anyway**. Keep `SDL2.dll` in the same folder.

### Linux
1. Install SDL2 if you don't have it: `sudo apt install libsdl2-2.0-0` on Debian or Ubuntu.
2. Download [domtracker-linux-x86_64.tar.gz](https://github.com/domgalati/domtracker/releases/latest/download/domtracker-linux-x86_64.tar.gz), unpack it, and run:

```bash
cd domtracker
./domtracker
```

### macOS
Works on Apple silicon and Intel Macs, with macOS 11 or newer.

1. Download [domtracker-macos.zip](https://github.com/domgalati/domtracker/releases/latest/download/domtracker-macos.zip) and unzip it.
2. Drag **DomTracker** to your Applications folder and open it.
3. macOS will block it the first time, because the app isn't registered with Apple. Open **System Settings > Privacy & Security**, scroll down and choose **Open Anyway**. On macOS 14 or older, you can right-click the app and choose **Open** instead.

Your songs are saved in `DomTracker/songs` inside your Music folder, unless you choose another folder.

## Your first five minutes
DomTracker opens with a demo song the first time, and after that with the last song you had open. Gamepads work on a PC too, and the hints at the bottom of the screen follow whichever you're using.

| | Handheld | Keyboard |
| --- | --- | --- |
| Move | D-pad | Arrow keys |
| Edit | A | `Z` |
| Option | B | `X` |
| Shift | L1 | `Shift` |
| Play / stop | Start | `Space` |
| Audition | R1 | `Ctrl` (`W` on a Mac) |

1. **Listen.** Press **Play**. You're on the SONG screen, where each column is a track and each number is a *chain*. Press it again to stop.
2. **Add a chain.** Move to column 5 in the top row. The `0F` there is a silent chain, so hold **Option** and press **Edit** to clear it. Then hold **Shift** and press **Edit** to add a new one.
3. **Go inside it.** Hold **Shift** and press **right** to open the chain, then hold **Shift** and press **Edit** to add a new *phrase*. Hold **Shift** and press **right** again to open that.
4. **Write some notes.** Press **Edit** on a step to add a note. Hold **Edit** and use the D-pad or arrows to change it: left and right for semitones, up and down for octaves.
5. **Hear it.** Press **Play** to loop your phrase. To hear it with everything else, stop, then hold **Shift** and press **Play**.
6. **Change the sound.** Move to the `IN` column and hold **Edit** with left or right to pick another instrument. Hold **Shift** and press **right** to open it and change its settings.

Four things worth knowing early:
- **Lost?** Hold **Select** on a handheld, or **Shift** on a keyboard, to see a map of every screen.
- **Not sure what a button does?** Hold it, and the bottom of the screen shows what the others do together with it.
- **Made a mistake?** Hold **Audition** and press **Edit** to undo.
- **Saving** is on the PROJECT screen, above SONG. So are the settings, such as themes and swapping A and B.

The **[manual](docs/MANUAL.md)** covers everything else, including all the effect commands.

## Build it yourself
You need [Rust](https://rustup.rs) and `g++`. There are no other Rust packages to download, and SDL2 is only needed to run it.

```bash
git clone https://github.com/domgalati/domtracker.git
cd domtracker
cargo run --release
```

- **Tests:** `cargo test`
- **Windows:** install MinGW-w64 and build with `--target x86_64-pc-windows-gnu`. Put [`SDL2.dll`](https://github.com/libsdl-org/SDL/releases) next to the program.
- **macOS:** install the Xcode command line tools instead of `g++`, and SDL2 with `brew install sdl2`.
- **TrimUI Brick:** `./tools/brick/deploy.sh` builds it with Docker. Add `BRICK_HOST=<ip>` in front to copy it to your Brick as well.

| Folder | What's in it |
| --- | --- |
| `crates/domtracker-core` | songs, files, the sequencer and effect commands |
| `crates/domtracker-dsp` | synths, sampler, effects and mixing |
| `crates/domtracker-ui` | screens and controls, drawn at 320×240 |
| `crates/domtracker-app` | the window, audio and gamepads, through SDL2 |
| `crates/domtracker-bench` | a developer tool that times the audio engine |
| `crates/mutable-sys` | the Braids, Plaits and Rings synth code and its Rust wrapper |

## Help out
Bug reports and ideas are welcome in [issues](https://github.com/domgalati/domtracker/issues). For a bug, say what you're running it on and what you pressed, and attach the `.dtr` song file if you can. It helps a lot to hear how it runs on different handhelds.

## Licence and thanks
DomTracker is free software under the [GNU GPL, version 3 or later](LICENSE). You can use, study, share and change it, and anyone who passes on a version has to share its source too. Music you make with it is yours.

The Braids, Plaits and Rings synth models are by Émilie Gillet of Mutable Instruments, used under the [MIT licence](licenses/BRAIDS.txt). DomTracker isn't affiliated with Mutable Instruments, Dirtywave, Nintendo or anyone else named here.
