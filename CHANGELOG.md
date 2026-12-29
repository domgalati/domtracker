# Changelog

## Unreleased

### 29 December 2026

**Sound**
- New ANALOG instrument for pads and basses in the style of the Juno and SH-101: three oscillators, each a saw, pulse, sine or noise, plus a square sub an octave down. The oscillators have their own page above INST's settings.
- Every instrument's volume envelope now has `SUSTAIN` and `RELEASE`, so pads can hold and fade out. Existing songs sound the same.
- A note-off now fades the sound by its `RELEASE`. `KIL` still cuts it at once.
- New MOD page on INST, for filter envelopes, LFOs and more. Every instrument has two modulators, which used to have no controls. Press down past `TABLE`, or Option and down.
- New `LP 24DB` filter for every instrument: a steeper, warmer lowpass in the style of the Juno and SH-101. Filters also use less CPU while the cutoff stays still.
- Auditioning a sound that sustains lasts for as long as you hold the button.

**Slicing samples**
- Slice a break at its drum hits in the LAB, with a sensitivity control. The detection comes from Roller.
- Slices can have their own start times: cut one at the cursor, edit it digit by digit, split it in two or remove it. There can be up to 128, from 64.
- New `SLC` effect plays a slice. `OFS` is now always an offset from 00 to FF, even with slices on. **Songs that used `OFS` to pick slices need `SLC` there instead.**
- `SLC` and `OFS` work without a note: they move the sample that's already playing, keeping its pitch, envelope and effects.
- `RET` on a slice or offset now repeats that slice, not the start of the sample.

**Editing and performing**
- A new effect starts as a copy of the last one you entered or cleared, with the same value. Choosing a different effect starts at that effect's default.
- Clearing a note also clears the volume, instrument and effects on its step. Clearing a note-off leaves the rest of the step alone.
- Changing an instrument or slice while the song plays no longer plays a preview over it. Audition still does.
- On PERFORM, `LP SWEEP` starts over each time it closes, in time with the song, instead of leaving the track muffled.

**Fixes**
- Fixed: a table going back to `+00` left the note at the previous row's pitch, so looping chords never returned to their root.

**Also**
- New demo song, `DEMO01.dtr`, with a sliced drum break.
- The manual now covers every screen in much more detail, and the README is shorter.
- **Versions before this one can't play all of a new song:** they load ANALOG instruments as empty slots and `LP 24DB` as `LP+HP`, and ignore `SUSTAIN` and `RELEASE`.

### 28 December 2026

- New LAB screen, above INST: a large waveform you can zoom, labelled with slices and sample offsets and marked with the ones your phrase uses. Move the cursor and press Audition to hear it from there.
- The small waveforms on PHRASE and INST also mark the phrase's slices and offsets, and the one on the row you're editing moves as you change it.
- GROOVE is now only above PHRASE on the screen map, to make room for LAB.
- Fixed: waveforms left out or misplaced slice lines with more than 16 slices.
- Choose from 12 fonts with the new FONT setting on the PROJECT screen. It's remembered for next time, like the theme.
- Play effects live on PERFORM: shuffle, tape stop, freeze, gate, crush, lowpass sweep, echo and reverb. Hold or latch them like loops, on their own or on top of one. Letting go brings back the phrase's own effects.
- PERFORM has one LOOP move instead of six. Press left or right to change its length, from 8 steps down to a quarter of one, before or while you play it. Effects have amounts that work the same way.
- On PERFORM, choose a track with Audition and up or down. Tapping Audition still groups tracks.
- The effect picker now opens beside the step you're editing. It shows effects by name in seven clearer groups, explains their values, and leaves out ones the instrument can't use.
- Fixed: switching a slot from one effect to another kept the old value, which could make the new effect sound wrong. It now starts at its own default.

## 0.9.0-beta.1

The first public beta, for the TrimUI Brick, Linux and Windows. It's ready to make music with, but save often and keep copies of songs you care about.

### What's in it
- 8 tracks of phrases, chains and songs, with tables, grooves and three effect columns
- Four instruments: the 48 Mutable Instruments Braids models, a wave synth, NES and Game Boy sound channels, and a sampler that locks loops to the tempo
- Over 60 effect commands, including per-track stutters, repeats, stretches and freezes
- LIVE mode: launch chains like clips, in time with the bar
- PERFORM: loop or reverse a track while the song keeps its place underneath
- WAV export as a stereo mix or separate tracks
- Undo, autosave with recovery, and six themes

### Known issues
- The Windows build is new and has only been tested automatically, without a real screen or sound card.
- CHIPTUNE and LIVE mode are new and haven't had much real use yet.
- Songs saved by a newer version can lose parts if you open and re-save them in an older one.
- On Windows, the file browser can't switch drives.

### Installing
See the [README](https://github.com/domgalati/domtracker#download) for each system.
