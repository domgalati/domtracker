## Notes
[DomTracker](https://github.com/domgalati/domtracker) is a music tracker by domgalati, free software under the GPL, version 3 or later. Thanks to Émilie Gillet of Mutable Instruments for Braids, Plaits and Rings (MIT), which make many of its sounds.

Songs are saved in `ports/domtracker/songs`. Copy them somewhere safe before you uninstall the port. To use your own sounds, put WAV files in `ports/domtracker/samples`.

The [manual](https://github.com/domgalati/domtracker/blob/master/docs/MANUAL.md) explains every screen. If A and B are the wrong way around, swap them in `SETTINGS` on the `PROJECT` screen.

## Controls
| Button | Action |
|--|--|
| D-Pad | Move cursor |
| A | Edit |
| B | Option, back |
| L1 or left face button | Shift |
| R1 or top face button | Hear the sound |
| Start | Play / stop |
| Select (hold) + D-Pad | Change screen |
| L1 + R1 + Start | Quit, and ask about unsaved work (not on PERFORM) |
| Select + Start | Force quit |

On PERFORM, the left and top face buttons are pads.

## Compile
SDL2 comes from the system when it starts. On an aarch64 machine with Docker:

```shell
git clone https://github.com/domgalati/domtracker
cd domtracker
docker run --rm -v "$PWD:/src" -w /src rust:1-bullseye cargo build --release --locked
cp target/release/domtracker domtracker.aarch64
```
