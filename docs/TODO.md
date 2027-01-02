# To do

## Check for effects, commands and instruments that overlap

Best done before 1.0, while things can still be removed or merged, and before adding more commands. Everything is listed in [OVERLAP.md](OVERLAP.md). So far only `WAVSYNTH` was removed.

Places to look first. These do similar jobs, but may each be worth keeping:

- **Instruments:** `ANALOG` beside the plain waves in `MACROSYN`. Bells and plucks in Braids beside `RINGS`. Drums, chords, FM and speech in both Braids and Plaits.
- **Sends:** `DLY` and `EHT`, `RVB` and `RVT`.
- **Tuned ringing:** `CMB` and `CMF` beside `RSN` and `RSD`.
- **Repeats:** `RET`, `STU`, `RPT` and `DBL`.
- **Slowing down:** `RLS`, `TPS` and `HLF`. `AKA` and `SLK` both stretch.
- **Chopping:** `GAT`, `PCH` and `SKP`.
- **Filter moves:** `FLT`, `LPS` and `HPS`.

- [ ] Listen to the ones that look alike, at matching settings. The pairs are rendered, in `overlap-check` beside this project's `docs`.

## Try two Airwindows effects

Dom likes the sound of both. Neither is decided yet: hear them in DomTracker first. [Airwindows](https://www.airwindows.com/) is MIT licensed, so its code can be ported to Rust as long as its licence text and a credit go in `licenses`.

**Brick costs here are guesses**, scaled up from timings of rough Rust versions on a PC.

### FatEQ, as an EQ on each instrument

There is no EQ today, only each instrument's filter.

- Turned on or off per instrument, off by default, with `HIGH`, `HMID`, `LMID` and `BASS`.
- All four in the middle does nothing, so turning it on should start from a gentle preset.
- It reacts to loudness, so put it after the filter but before instrument volume, track level and pan. Then turning a track down doesn't change its tone.
- Cost on the Brick: about 5 to 11% of the processor for each playing instrument that uses it, and nothing when off.

- [ ] Render a break, a bass and a pad with and without it, for Dom to compare.
- [ ] Time it on the Brick, with one instrument and with all eight tracks.
- [ ] Decide with Dom, then add it to `INST`, the manual and the changelog.

### CreamCoat, to replace the shared reverb

- It has 17 room shapes, a decay that can go on forever, and a predelay. It is also true stereo, where today's reverb mixes its input to mono.
- It has no damping. `DEREZ` darkens the whole reverb in steps instead, so `RVB DM` would have to change.
- Cost: about 3 times today's reverb at full quality, or about 1.5 times with `DEREZ` at half, which is darker. On the Brick that is roughly 6 to 16% of the processor, or 3 to 7% at half, against 2 to 6% today. There is only one shared reverb, so it doesn't grow with the number of tracks.

- [ ] Render the same sounds through both reverbs, for Dom to compare.
- [ ] Time both on the Brick, CreamCoat at full and at half.
- [ ] Decide with Dom whether it replaces today's reverb, and which controls go on `MIXER`.

## Full MIDI support

There is no MIDI today.

- [ ] Check that the TrimUI Brick, on Knulli, sees a USB MIDI adapter.
- [ ] Send clock, start and stop, so other gear can follow DomTracker.
- [ ] Follow another device's clock, start and stop.
- [ ] Play external gear: a MIDI instrument type, with channel, velocity and CCs.
- [ ] Take notes from a MIDI keyboard, to play instruments and enter notes.
- [ ] Support Linux and the Brick, then Windows and macOS.
- [ ] Update the manual and changelog.
