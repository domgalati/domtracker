## Notes
[DomTracker](https://github.com/domgalati/domtracker) by domgalati, free software under the GPL, version 3 or later. The synth models are by Émilie Gillet of Mutable Instruments (MIT). Packaged for PortMaster by domgalati.

## Controls
| Button | Action |
|--|--|
| D-Pad | Move cursor |
| A | Edit |
| B | Opt |
| L1 or left face button | Shift |
| R1 or top face button | Audition |
| Start | Play / stop |
| Select (hold) | Screen map |
| L1 + R1 + Start | Quit (not on PERFORM) |

On PERFORM, the left and top face buttons are pads.

## Compile
On an aarch64 machine, in the source repository:

```bash
docker run --rm -v "$PWD:/src" -w /src rust:1-bullseye cargo build --release --locked
tools/package.sh portmaster target/release/domtracker
```
