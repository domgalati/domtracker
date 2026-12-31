# DomTracker

[![CI](https://github.com/domgalati/domtracker/actions/workflows/ci.yml/badge.svg)](https://github.com/domgalati/domtracker/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/domgalati/domtracker?include_prereleases)](https://github.com/domgalati/domtracker/releases)
[![Licence: GPL v3](https://img.shields.io/badge/licence-GPLv3-blue)](LICENSE)

**A free, open-source music studio for handhelds.** It has synths, a sampler, effects and live performance tools built in.

<p align="center">
  <img src="docs/images/phrase.png" width="48%" alt="The phrase screen: 16 steps of notes and effects beside a sliced drum break">
  <img src="docs/images/live.png" width="48%" alt="LIVE mode: a grid of chains, with playing cells marked and the next ones outlined">
</p>

> **This is a beta, and DomTracker is a working title.** It's ready to make music with, but save often and keep copies of songs you care about.

## What's a tracker?
If you've used a Dirtywave M8, LSDJ or Renoise, you'll feel at home. If you haven't, the [first five minutes](#your-first-five-minutes) section below will get you going.

## What it can do
- **8 tracks, each with its own instruments and effects.** Any track can play any sound.
- **Five kinds of instrument:**
  - 48 synth models from Mutable Instruments Braids, the well-known Eurorack module
  - a wave synth for basses, leads and pads
  - the sound channels of the NES and Game Boy
  - a low-ram juno emulator
  - a sampler that keeps drum loops in time with your song and slices them up
- **Mad effect commands**, from vibrato and arpeggios to tape stops, stutters, time-stretching and bitcrushing.
- **LIVE mode.** Launch parts of your song like clips, always in time with the bar.
- **PERFORM.** Loop, roll, reverse, shuffle or tape-stop any track on the fly.
- **Opens `.mod` files.** Turn old tracker modules into songs you can edit.
- **WAV export**, as one stereo mix or a file per track, to finish in other software.

<p align="center">
  <img src="docs/images/instrument.png" width="48%" alt="The instrument screen, set to an NES pulse channel">
  <img src="docs/images/perform.png" width="48%" alt="The PERFORM screen, with three tracks looped or reversed">
</p>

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

Your songs are saved in the `domtracker` folder. To update, copy the new files over the old ones; your songs stay put.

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

Your songs are saved in `DomTracker` inside your Music folder.

## Your first five minutes
DomTracker opens with a short demo song. Gamepads work on a PC too, and the hints at the bottom of the screen follow whichever you're using.

| | Handheld | Keyboard |
| --- | --- | --- |
| Move | D-pad | Arrow keys |
| Edit | A | `Z` |
| Option | B | `X` |
| Shift | L1 | `Shift` |
| Play / stop | Start | `Space` |
| Audition | R1 | `Ctrl` (`W` on a Mac) |

1. **Listen.** Press **Play**. You're on the SONG screen, where each column is a track and each number is a *chain*. Press it again to stop.
2. **Add a chain.** Move to the empty column 5 in the top row and press **Edit**.
3. **Go inside it.** Hold **Shift** and press **right** to open the chain, then press **Edit** to add a *phrase*. Hold **Shift** and press **right** again to open that.
4. **Write some notes.** Press **Edit** on a step to add a note. Hold **Edit** and use the D-pad or arrows to change it: left and right for semitones, up and down for octaves.
5. **Hear it.** Press **Play** to loop your phrase. To hear it with everything else, stop, then hold **Shift** and press **Play**.
6. **Change the sound.** Move to the `IN` column and hold **Edit** with left or right to pick another instrument. Hold **Shift** and press **right** to open it and change its settings.

Four things worth knowing early:
- **Lost?** Hold **Select** on a handheld, or **Shift** on a keyboard, to see a map of every screen.
- **Not sure what a button does?** Hold it, and the bottom of the screen shows what the others do together with it.
- **Made a mistake?** Hold **Audition** and press **Edit** to undo.
- **Saving** is on the PROJECT screen, above SONG.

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
| `crates/braids-sys` | the Braids synth code and its Rust wrapper |

## Help out
Bug reports and ideas are welcome in [issues](https://github.com/domgalati/domtracker/issues). For a bug, say what you're running it on and what you pressed, and attach the `.dtr` song file if you can. It helps a lot to hear how it runs on different handhelds.

## Licence and thanks
DomTracker is free software under the [GNU GPL, version 3 or later](LICENSE). You can use, study, share and change it, and anyone who passes on a version has to share its source too. Music you make with it is yours.

The Braids synth models are by Émilie Gillet of Mutable Instruments, used under the [MIT licence](licenses/BRAIDS.txt). DomTracker isn't affiliated with Mutable Instruments, Dirtywave, Nintendo or anyone else named here.
