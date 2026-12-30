# Plan: importing .mod and .xm

Status: proposed, nothing built yet.

## Goal
Open a ProTracker `.mod` or FastTracker 2 `.xm` file from the file browser and get a normal, editable DomTracker song. It should be in time, in tune and clearly recognisable, with a report of anything that was dropped or approximated.

**Not in scope**
- Matching the original playback exactly
- Saving to `.mod` or `.xm`
- S3M, IT and other formats (see [Later](#later))

## Order of work

| Step | Result | Depends on |
| --- | --- | --- |
| 1. Loop points | Samplers can loop part of a sample | - |
| 2. Parsers and limits check | We know how many real songs fit | - |
| 3. MOD import | `.mod` files open in the app | 1, 2 |
| 4. XM import | `.xm` files open in the app | 3 |

Each step should be its own branch and pull request.

## Step 1: sampler loop points
Loops currently cover the whole sample. Most module instruments play an attack, then loop a short section.

- [ ] Add `loop_start` and `loop_end` to `Instrument`, in frames. The existing 1/256 steps used by `sample_start` are too coarse for short loops. Unset means the whole sample.
- [ ] Use them for `FwdLoop` and `PingPong` in `render_sampler_frame`, including interpolation across the loop join.
- [ ] Use them in `resume_sample`, which works out where a sample would be after a PERFORM bend. It assumes ping-pong covers the whole sample.
- [ ] Decide how loops behave with reverse, slices, `OFS` and beat sync.
- [ ] Save them on a new `.dtr` line. The loader skips lines it doesn't know, so older versions can still open the song, without the loop points.
- [ ] Add controls to the instrument screen and describe them in the manual.
- [ ] Make `sample_length` work or remove it. It is saved and loaded, but playback ignores it.

**Done when** a sample can play its attack and hold a short loop without clicks, resumed samples match ones that really played, and existing songs sound the same.

## Step 2: parsers and limits check
New code goes in `crates/domtracker-core/src/import/`:

| File | Job |
| --- | --- |
| `module.rs` | Common structure: orders, patterns, instruments, samples |
| `protracker.rs` | Reads `.mod` into it |
| `xm.rs` | Reads `.xm` into it |
| `convert.rs` | Turns it into a `Project` and a report |

- [ ] Write both parsers by hand, with no new dependencies.
- [ ] Treat every file as possibly damaged: check all lengths and offsets, cap allocations, and return errors instead of panicking.
- [ ] Recognise files by their contents, not only their extension.
- [ ] Write the part of the converter that splits patterns into phrases and chains and merges duplicates.
- [ ] Run it over a varied batch of real modules and record phrases, chains, instruments and channels used.

**Decision point:** if many songs don't fit, settle the limits before building any screens. Phrase and chain numbers are stored as one byte, so raising the limits affects the song model, file format, sequencer and UI.

**Done when** we have those counts, and truncated or corrupted files produce errors rather than crashes.

## Step 3: MOD import
- [ ] Convert notes, samples and effects as described below.
- [ ] Follow position jumps, pattern breaks and pattern loops to build the real playing order, and stop when the song starts repeating.
- [ ] Show `.mod` files in the project browser.
- [ ] Convert in memory, then write a new folder with `bundle_project`, which already saves a `.dtr` and its WAVs together. Never overwrite an existing folder.
- [ ] Load the new song through the usual path, including the unsaved-changes check if there is one.
- [ ] Show a short report on screen and save the full one as text beside the song.
- [ ] If a song doesn't fit, say which limit it hit and by how much. Don't import part of it.

**Done when** a varied set of MODs plays in time and in tune next to OpenMPT, survives saving and reloading, and works on the Brick.

## Step 4: XM import
- [ ] Split instruments that use several samples into one DomTracker instrument per sample used.
- [ ] Convert 8 and 16-bit samples, relative notes and finetune.
- [ ] Approximate volume envelopes and fadeout with attack, hold, decay, sustain and release. Approximate auto-vibrato with a pitch LFO.
- [ ] Convert the volume column.
- [ ] Skip channels with no notes. If more than 8 remain, let the user choose which to keep, starting with the busiest.

**Done when** XMs with different channel counts, pattern lengths and envelopes pass the same checks as MOD.

## How a song maps

| Module | DomTracker | Notes |
| --- | --- | --- |
| Channel | Track | 8 at most |
| Pattern, one channel | Chain | 16 phrases of 16 rows covers XM's 256-row maximum |
| Order list | Song rows | 256 in both, but unrolled loops and jumps can add more |
| 16 rows | Phrase | 255 at most, after merging duplicates |
| Instrument or sample | Sampler instrument | 128 at most |
| C-4 in XM, period 428 in MOD | MIDI note 60 | Give samples a rate of 8363 Hz |
| Tempo (BPM) | Song BPM and `TMP` | Tick length is the same. DomTracker's minimum is 40, XM's is 32 |
| Speed (ticks per row) | Groove and `GRV` | One uniform groove per speed used |

Chains can run out as well as phrases: 30 patterns of 8 channels is 240 chains before merging duplicates. Putting several patterns in one chain would help.

Imported instruments need the filter off and an envelope that holds at full level. The defaults fade out.

## How effects map

| MOD / XM | DomTracker | Notes |
| --- | --- | --- |
| `0xy` arpeggio | `ARP` | Direct |
| `1xx`, `2xx` slides | `PSL` | Same 1/16 semitone unit as XM linear slides. Approximate for MOD and XM's Amiga mode |
| `3xx` tone portamento | `PRT` | Same unit and same caveat |
| `4xy` vibrato | `VIB` | Speed and depth need rescaling |
| `8xx` pan | `PAN` | Direct |
| `9xx` sample offset | `OFS` | Convert from 256-frame units to 1/256 of the sample. Long samples lose precision |
| `Axy` volume slide | `VSL` | See below |
| `Bxx`, `Dxx`, `E6x` | None | Unrolled into the playing order |
| `Cxx` volume | `VOL` | Rescale 0-64 to 0-255 |
| `E9x`, `Rxy` retrigger | `RET` | Volume changes are approximate |
| `ECx` cut, `EDx` delay | `KIL`, `DEL` | Direct |
| `Fxx` speed / tempo | `GRV` / `TMP` | See below |
| `5xy`, `6xy` | Two effects | Uses two slots |
| `E1x`, `E2x`, `EAx`, `EBx` fine slides | None | Work out volume changes and write `VOL`. Report pitch ones |
| `7xy` tremolo, `Gxx`, `Hxy` global volume | None | Report |

A row has three effect slots. If more are needed, keep timing first, then pitch, then volume, and report the rest.

## Things that will catch us out
- **Effect memory:** in modules, a zero value often means "use the last one". The converter has to track this per channel in playing order. The same pattern may then need different phrases in different places.
- **Speed changes arrive a row late.** `GRV` affects the next row, but module speed changes affect the current one. Put it one row earlier, or change the engine.
- **Speed is per track in DomTracker.** Every track needs the same `GRV` at the same moment, or they drift apart.
- **Odd pattern lengths:** these need `HOP 10` on the last row of every track. Silent tracks need placeholder phrases of the same length.
- **Volume slides:** one module step is about four `VSL` steps, so `VSL` can only match slides of up to 3. For faster ones, write a `VOL` on each row, or add a stronger slide effect.
- **Volume resets:** a note with an instrument number returns to the sample's default volume. Use that as the instrument volume, keep note velocity at `7F`, and write `VOL` only when it differs.
- **Song names:** the `.dtr` loader keeps only the first word, so replace spaces.
- **Memory:** samples are held as stereo 32-bit floats, 8 times the size of 8-bit mono. Check large songs on the Brick.

## Testing
- **Parsers:** build tiny MOD and XM files in the tests, and also try them cut short at every length and with random bytes changed.
- **Converter:** test note pitch, speed changes, odd pattern lengths, jumps, effect memory and each limit.
- **By ear:** compare a fixed list of real modules with OpenMPT.
- **Don't commit downloaded modules** unless their licence allows it. Keep a list of names and sources instead.

## Open questions
1. If a song is slightly over the phrase limit, should the app offer to import only the first part?
2. Should MOD's hard left/right panning be kept, or narrowed for headphones?
3. Is a stronger volume slide effect worth adding for everyone, or only worth working around in the importer?

## Later
Let requests decide:
- **S3M:** similar to MOD, but some songs use AdLib FM instruments.
- **IT:** overlapping notes on one channel don't fit one voice per track.
- **Many formats at once:** consider libxmp instead of more parsers. Check its licence, its safety with damaged files, and builds for every platform.
- **LSDJ and M8:** the song, chain and phrase layout is close, but instruments would need rebuilding.
