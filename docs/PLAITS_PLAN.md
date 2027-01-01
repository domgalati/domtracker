# Plan: Plaits in MACROSYN

Status: built, apart from trying it on the Brick. The timings below are from before the last change to how the models run.

## Goal
Add 13 models from Mutable Instruments Plaits to `MACROSYN`, after the 48 from Braids, making 61. Existing model numbers stay the same.

## Design
- The instrument keeps the name `MACROSYN`, and its description becomes `BRAIDS+PLAITS`.
- Plaits' `TIMBRE` is our `TIMBRE`, and its `MORPH` is our `COLOR`, so their commands, slides and modulators work as they are.
- Its `HARMONICS` is a new row, `HARMONIC`, below `COLOR`. Braids models don't use it and show `--`.
- A new command, `HRM XX`, sets it from a phrase, so one instrument can play a chord progression.
- Chiptune plays whole chords. Its arpeggiator is left out, since `ARP` does that.

## Models

| Model | What `HARMONIC` does |
| --- | --- |
| Six-operator FM, three banks of 32 patches | Picks the patch |
| Chords, string machine, chiptune | Picks the chord |
| Speech | Moves between kinds of speech |
| Additive | Number of peaks in the harmonics |
| Grains | Spacing of the two formants |
| Wave terrain | Picks the terrain |
| Kick | Punch and drive |
| Snare, hi-hat | Balance of tone and noise |

Left out, because Braids, `RINGS` or another instrument covers them: both analog models, phase distortion, waveshaper, two-operator FM, wavetables, swarm, filtered noise, particles, string and modal.

## On the Brick
Flat out at each model's slowest settings, as a share of real time (`dtbench --plaits`, 31 December 2026):

| Model | 1 track | 8 tracks |
| --- | --- | --- |
| Six-operator FM, bank 1 | 1.8% | 14.9% |
| Six-operator FM, bank 2 | 1.9% | 15.0% |
| Six-operator FM, bank 3 | 1.9% | 15.3% |
| Chords | 1.6% | 13.1% |
| String machine | 1.3% | 10.7% |
| Chiptune | 0.8% | 6.9% |
| Speech | 1.4% | 10.9% |
| Additive | 2.1% | 16.5% |
| Grains | 1.9% | 15.5% |
| Wave terrain | 1.9% | 15.4% |
| Kick | 1.8% | 14.1% |
| Snare | 1.6% | 12.7% |
| Hi-hat | 1.5% | 11.9% |

`STRESS1` alone takes 38%. With the slowest model beside it on all eight tracks, that's 55%. Changing `HARMONIC` on every note, which can load new words, makes no buffer noticeably slower.

## Steps
- [x] Bundle the 13 models, set to 44100 Hz, with tests for tuning and stability.
- [x] Time them on the Brick.
- [x] Match their levels to Braids, by measuring them.
- [ ] Listen to each one (`dtbench --plaits-wav DIR`), and try them on the Brick.
- [x] Rename `braids-sys` to `mutable-sys`.
- [x] Play them from `MACROSYN`, including note-offs, and stop working once a drum has faded.
- [x] Add `HARMONIC` to `INST` and the file format, and `HRM` to the commands.
- [x] Update the picker, manual, README, changelog and pictures.
