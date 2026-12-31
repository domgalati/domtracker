# Plan: importing .mod

Status: all three steps are built, and imported songs work on the Brick.

## Goal
Open a ProTracker `.mod` file from the file browser and get a normal, editable DomTracker song. It should be in time, in tune and clearly recognisable, with a report of anything that was dropped or approximated.

**Not in scope**
- Matching the original playback exactly
- Saving to `.mod`
- Songs that use more than 8 channels. DomTracker stays at 8 tracks, and these get an error
- XM, S3M, IT and other formats (see [Later](#later))

## Order of work

| Step | Result | Depends on |
| --- | --- | --- |
| 1. Loop points | Samplers can loop part of a sample | - |
| 2. MOD parser | `.mod` files are read safely | - |
| 3. MOD import | `.mod` files open in the app | 1, 2 |

Each step should be its own branch and pull request.

## Step 1: sampler loop points
Loops currently cover the whole sample. Most module instruments play an attack, then loop a short section.

- [x] Add `loop_start` and `loop_end` to `Instrument`, in frames. The existing 1/256 steps used by `sample_start` are too coarse for short loops. Unset means the whole sample.
- [x] Use them for `FwdLoop` and `PingPong` in `render_sampler_frame`, including interpolation across the loop join.
- [x] Use them in `resume_sample`, which works out where a sample would be after a PERFORM bend. It assumes ping-pong covers the whole sample.
- [x] Decide how loops behave with reverse, slices, `OFS` and beat sync. Reversed notes play back to the loop and stay there, jumps past the loop land in it, and beat sync still fits the whole sample.
- [x] Save them on a new `.dtr` line, `LP`. The loader skips lines it doesn't know, so older versions can still open the song, without the loop points.
- [x] Add controls to the instrument screen, on a `LOOP` page above the main one, and describe them in the manual.
- [x] Make `sample_length` work or remove it. Removed: playback ignored it and nothing could change it. The file keeps a fixed 255 in its place.

**Done when** a sample can play its attack and hold a short loop without clicks, resumed samples match ones that really played, and existing songs sound the same.

## Step 2: MOD parser
New code goes in `crates/domtracker-core/src/import/`:

| File | Job |
| --- | --- |
| `module.rs` | Common structure: orders, patterns, instruments, samples |
| `protracker.rs` | Reads `.mod` into it |
| `flow.rs` | Finds the real playing order |
| `convert.rs` | Turns it into a `Project` and a report |
| `layout.rs` | Splits patterns into phrases, chains and song rows |

- [x] Write the parser by hand, with no new dependencies. Keep it separate from the converter, so other formats can be added later.
- [x] Treat every file as possibly damaged: check all lengths and offsets, cap allocations, and return errors instead of panicking.
- [x] Recognise files by their contents, not only their extension. Files with 1 to 32 channels are read by their four-letter tag. The oldest ones, with 15 samples, have no tag and are refused.
- [x] Write the part of the converter that splits patterns into phrases and chains and merges duplicates. It also ends short patterns early on every track and fills silent ones.
- [x] Check real songs against DomTracker's limits. See [Limits check results](#limits-check-results).

**Done when** the test MODs are read correctly, and truncated or corrupted files produce errors rather than crashes.

## Step 3: MOD import
- [x] Convert notes, samples and effects as described below.
- [x] Follow position jumps, pattern breaks and pattern loops to build the real playing order, and stop when the song starts repeating.
- [x] Show `.mod` files in the project browser.
- [x] Convert in memory, then write a new folder with `bundle_project`, which already saves a `.dtr` and its WAVs together. Never overwrite an existing folder.
- [x] Load the new song through the usual path, including the unsaved-changes check if there is one.
- [x] Show a short report on screen and save the full one as text beside the song.
- [x] Skip channels with no notes, as an effect alone can't be heard. If more than 8 are left, refuse the import with an error such as `USES 12 CHANNELS, MAX IS 8`. Check this before writing any files.
- [x] If a song doesn't fit in another way, say which limit it hit and by how much. Don't import part of it.

**Done when** a varied set of MODs plays in time and in tune next to OpenMPT, survives saving and reloading, and works on the Brick.

## How a song maps

| Module | DomTracker | Notes |
| --- | --- | --- |
| Channel | Track | 8 at most, not counting empty ones. More is an error |
| Pattern, one channel | Chain | A 64-row pattern is 4 phrases |
| Order list | Song rows | 128 orders at most, but unrolled loops and jumps can add more |
| 16 rows | Phrase | 255 at most, after merging duplicates |
| Sample | Sampler instrument | 31 at most in a MOD, 128 in DomTracker |
| Channel's side | Track pan on MIXER | So a sample used on both sides is still one instrument |
| Period 428 | MIDI note 60 | Give samples a rate of 8287 Hz, as on a PAL Amiga. 8363 Hz is 16 cents sharp of OpenMPT |
| Tempo (BPM) | Song BPM and `TMP` | Tick length is the same. DomTracker's minimum is 40, MOD's is 32 |
| Speed (ticks per row) | Groove and `GRV` | One uniform groove per speed used |

Chains can run out as well as phrases: 30 patterns of 8 channels is 240 chains before merging duplicates. Each pattern gets its own song row, which is easiest to edit, unless the song only fits with several patterns to a chain.

Silent phrases have a `HOP 10` on their last row. It changes nothing, but a blank phrase counts as unused, so the editor would offer it as a new one.

Imported instruments need the filter off and an envelope that holds at full level. The defaults fade out.

## How effects map

| MOD | DomTracker | Notes |
| --- | --- | --- |
| `0xy` arpeggio | `ARP` | Direct |
| `1xx`, `2xx` slides | `PSL` | Approximate. MOD slides change the period, so their size in semitones depends on the note |
| `3xx` tone portamento | `PRT` | Approximate, for the same reason |
| `4xy` vibrato | `VIB` | Speed and depth need rescaling |
| `8xx` pan | `PAN` | Direct |
| `9xx` sample offset | `OFS` | Convert from 256-frame units to 1/256 of the sample. Long samples lose precision |
| `Axy` volume slide | `VSL` | Direct |
| `Bxx`, `Dxx`, `E6x` | None | Unrolled into the playing order |
| `Cxx` volume | `VOL` | Rescale 0-64 to 0-255 |
| `E9x` retrigger | `RET` | Direct |
| `ECx` cut, `EDx` delay | `KIL`, `DEL` | Direct |
| `Fxx` speed / tempo | `GRV` / `TMP` | See below |
| `5xy`, `6xy` | Two effects | Uses two slots |
| `E1x`, `E2x`, `EAx`, `EBx` fine slides | None | Work out volume changes and write `VOL`. Pitch ones become a `PSL` over the row |
| `7xy` tremolo | `TRM` | Direct |

A row has three effect slots. If more are needed, keep timing first, then pitch, then volume, and report the rest.

## Things that will catch us out
- **Effect memory:** in modules, a zero value often means "use the last one". The converter has to track this per channel in playing order. The same pattern may then need different phrases in different places.
- **Speed changes arrive a row late.** `GRV` affects the next row, but module speed changes affect the current one. Put it one row earlier, or change the engine.
- **Speed is per track in DomTracker.** Every track needs the same `GRV` at the same moment, or they drift apart.
- **Patterns cut short by a break or jump:** these need `HOP 10` on the last row of every track. Silent tracks need placeholder phrases of the same length.
- **Volume slides:** `VSL` used to be four times weaker than a module's slide, so most were too slow to match. Its steps are now the same size, a 64th of full volume per tick.
- **Volume resets:** a note with an instrument number returns to the sample's default volume. Use that as the instrument volume, keep note velocity at `7F`, and write `VOL` only when it differs.
- **Samples without a note:** chiptunes change a held note's waveform by giving a new sample number alone. If both samples loop, start the note again with the new one. Report the rest.
- **Song names:** the `.dtr` loader keeps only the first word, so replace spaces.
- **Memory:** samples are held as stereo 32-bit floats, 8 times the size of 8-bit mono. Check large songs on the Brick.

## Testing
- **Parser:** build tiny MOD files in the tests, and also try them cut short at every length and with random bytes changed.
- **Converter:** test note pitch, speed changes, patterns cut short, jumps, effect memory and each limit, including 8 channels in use, 9 in use, and 10 with 2 empty.
- **Real files:** use [Modland](https://modland.com/pub/modules/), a large module archive sorted by format, then artist.
  - `Protracker/` has the main set of MODs. `Fasttracker/` and `Soundtracker/` are worth checking for less common MOD variants.
  - `https://modland.com/allmods.zip` is a list of names and sizes (about 6 MB), not the songs themselves, so a sample can be picked without crawling the folders.
  - Pick at random across many artists, so one person's style doesn't skew the limits check. Save the list of paths so the run can be repeated.
  - Reuse the 30 MODs under [Limits check results](#limits-check-results) before downloading more. Fetch any others one at a time with a pause between them, and keep them all outside the repo.
- **Too Fast by Celcius** (`too fast.mod`): a must-have test song. 4 channels, 180 phrases, 20 instruments, and it fits.
- **By ear:** compare a fixed list of real modules with OpenMPT.
- **Don't commit downloaded modules** unless their licence allows it. Keep a list of names and sources instead.

## Playback check results
Each song's samples were swapped for sine waves, then every track was played alone here and in libopenmpt, OpenMPT's playback library, and compared every 10 ms.

- All 29 songs that fit play the same rows in the same order, for the same length.
- Over the first 20 seconds, pitch is within 5 cents at the median on all 116 tracks.
- 106 of the 116 tracks differ in pitch or volume less than 2% of the time. The rest is mostly brief moments where a sample ends or a note changes.

## Limits check results
Run on 60 songs from Modland, 30 of each format, spread evenly across file sizes, plus Too Fast. A throwaway script followed each song's playing order, resolved effect memory, put speed changes on every track and merged duplicate phrases and chains.

- **MOD:** 28 of 30 fit, and so does Too Fast. The other two need 361 and 376 phrases.
- **XM:** 6 of 30 fit. The other 24 use more than 8 channels, and 9 of those also need more than 255 phrases.

| Track limit | XMs that fit | If phrases and chains had no limit |
| --- | --- | --- |
| 8 | 6 of 30 | 6 of 30 |
| 16 | 14 of 30 | 16 of 30 |
| 24 | 21 of 30 | 26 of 30 |
| 32 | 21 of 30 | 30 of 30 |

Songs that fit on tracks can still fail on phrases or chains. No song came close to the instrument or song row limits. Two songs drop to tempo 32, below DomTracker's minimum of 40.

These counts are estimates. They leave out extra phrases from volume slide workarounds and from moving `GRV` a row earlier. With 30 songs per format, treat them as rough proportions.

<details>
<summary>The 60 songs (Modland path, tracks used, phrases, chains)</summary>

| Song | Tracks | Phrases | Chains |
| --- | --- | --- | --- |
| Protracker/Elbie/xerox buttocks.mod | 4 | 28 | 4 |
| Protracker/Baroque/bemixremix.mod | 4 | 54 | 10 |
| Protracker/Danthalian/invasion.mod | 4 | 50 | 12 |
| Protracker/MTC/nevermind 43.mod | 4 | 67 | 12 |
| Protracker/The Assassin/loader4.mod | 4 | 36 | 8 |
| Protracker/Jess/ra 2a.mod | 4 | 58 | 8 |
| Protracker/Watts/lsd-58.mod | 4 | 59 | 14 |
| Protracker/Hein/zeer kort rockje.mod | 4 | 41 | 12 |
| Protracker/Arpegiator/atari karts - level 9 sea.mod | 4 | 199 | 24 |
| Protracker/_unknown/bigrun-1.mod | 4 | 40 | 8 |
| Protracker/Dexter (UK)/overworld.mod | 4 | 97 | 18 |
| Protracker/Silvio Banzi/endor wars.mod | 4 | 129 | 35 |
| Protracker/Martin Demsky/loader05.mod | 4 | 21 | 4 |
| Protracker/Moby/mobite.mod | 4 | 227 | 56 |
| Protracker/Francesco Poltero/metal reggae.mod | 4 | 72 | 29 |
| Protracker/Time Weaver/enigma of time.mod | 4 | 123 | 43 |
| Protracker/Peters/inspiration is none.mod | 4 | 171 | 31 |
| Protracker/Master Of Noise/livin'-aft-midnight.mod | 4 | 68 | 20 |
| Protracker/Fred (FR)/vrai.mod | 4 | 106 | 16 |
| Protracker/Monty/falling up.mod | 4 | 361 | 60 |
| Protracker/Eddi/dinkelatour.mod | 4 | 39 | 15 |
| Protracker/Judge (DE)/america.mod | 4 | 125 | 39 |
| Protracker/Goodnight/gn.beauty-diamonds.mod | 4 | 122 | 36 |
| Protracker/Michael/a dancey thang (2).mod | 4 | 205 | 53 |
| Protracker/Ambien/funhouse.mod | 4 | 82 | 37 |
| Protracker/Carebear/icewalk.mod | 4 | 124 | 32 |
| Protracker/Pete/dance 2 trance rx.mod | 4 | 187 | 44 |
| Protracker/KNS/magic nvn.mod | 4 | 97 | 28 |
| Protracker/Sidewinder/jasmine.mod | 4 | 184 | 49 |
| Protracker/Nutman/closeencountersfix.mod | 4 | 376 | 69 |
| Fasttracker 2/Dualtrax/crosnake ingametune.xm | 4 | 45 | 9 |
| Fasttracker 2/Makke/easy livin'.xm | 4 | 49 | 16 |
| Fasttracker 2/Lvnsk/absraka.xm | 12 | 144 | 55 |
| Fasttracker 2/Bzl/eccospot.xm | 4 | 130 | 25 |
| Fasttracker 2/Paledeth/dying in your arms.xm | 4 | 70 | 13 |
| Fasttracker 2/Kragle/firewalled.xm | 5 | 73 | 18 |
| Fasttracker 2/D Fast/alarmclock jammin.xm | 20 | 160 | 40 |
| Fasttracker 2/Slash (RU)/summer...-- hi !!!.xm | 12 | 142 | 49 |
| Fasttracker 2/Taco/flaming ice cube.xm | 18 | 101 | 94 |
| Fasttracker 2/Jennifer/kmqt.xm | 15 | 95 | 70 |
| Fasttracker 2/Holy Blood/gloom.xm | 20 | 284 | 100 |
| Fasttracker 2/Spyder/respire.xm | 12 | 274 | 69 |
| Fasttracker 2/The Fear/find blue, eat red.xm | 20 | 236 | 153 |
| Fasttracker 2/Chibi-Tech/smooch.xm | 8 | 60 | 20 |
| Fasttracker 2/Godhead/the future's breeze.xm | 32 | 603 | 252 |
| Fasttracker 2/Picoder/five chords.xm | 22 | 394 | 127 |
| Fasttracker 2/Antonio/poem.xm | 16 | 95 | 41 |
| Fasttracker 2/Pain Killer/time reflective.xm | 18 | 228 | 122 |
| Fasttracker 2/Gammis/arkiv z.xm | 11 | 49 | 39 |
| Fasttracker 2/Black Lotion/dimme!.xm | 10 | 88 | 48 |
| Fasttracker 2/Westis/alternative reality.xm | 26 | 481 | 300 |
| Fasttracker 2/Rebel/absolutely fabulous.xm | 16 | 159 | 80 |
| Fasttracker 2/Dreamz/last stand.xm | 22 | 109 | 83 |
| Fasttracker 2/Simm/the gift of light.xm | 12 | 310 | 117 |
| Fasttracker 2/Darth Nefelim/refueled.xm | 22 | 196 | 108 |
| Fasttracker 2/Nocturnal Beast/man without shadow.xm | 10 | 149 | 87 |
| Fasttracker 2/Mad God/das land ohne zeit.xm | 20 | 553 | 257 |
| Fasttracker 2/Secoone/in my head.xm | 32 | 824 | 264 |
| Fasttracker 2/Voice X/i'm your nightmare.xm | 24 | 225 | 153 |
| Fasttracker 2/DJ Dark/the prophecy.xm | 32 | 937 | 418 |

</details>

## Open questions
1. If a song is slightly over the phrase limit, should the app offer to import only the first part?
2. Should MOD's hard left/right panning be kept, or narrowed for headphones? Narrowed to halfway for now.
3. ~~Is a stronger volume slide effect worth adding?~~ `VSL` itself was made stronger, as no songs relied on it.

## Later
Let requests decide:
- **XM:** put on hold after the limits check. Only 6 of 30 XMs fit in 8 tracks, so most would show an error. It needs one of these first: more tracks (16 fits 14 of 30), a way to choose which 8 channels to keep, or accepting small XMs only. It also needs multi-sample instruments, envelopes and the volume column.
- **S3M:** similar to MOD, but some songs use AdLib FM instruments.
- **IT:** overlapping notes on one channel don't fit one voice per track.
- **Many formats at once:** consider libxmp instead of more parsers. Check its licence, its safety with damaged files, and builds for every platform.
- **LSDJ and M8:** the song, chain and phrase layout is close, but instruments would need rebuilding.
