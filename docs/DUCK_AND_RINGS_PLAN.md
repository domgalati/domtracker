# Plan: sends, ducking and Rings

Status: steps 1 and 2 are built. Dom has tried both on the Brick and likes them. Step 3 is done: Dom picked 32 resonances and 4 strings. Steps 4 and 5 are done too, and Dom has tried them on the Brick and likes them. What's left is the releases.

## Goal
Two betas. The first makes the shared effects follow each track properly and lets one track duck another. The second adds Mutable Instruments Rings, as an instrument and as a track effect.

**Decided**
- The sends hear a track after its glitch effects. The reverb, delay and chorus otherwise stay as they are.
- Ducking has two settings per track, with a fixed recovery time.
- Rings comes as an instrument and an effect together. The effect is played with commands, with no PERFORM move at first.
- If Rings is too heavy for the Brick, its sound is simplified. There's no limit on how many tracks can use it.
- Songs don't have to sound the same as before 1.0.

**Not in scope**
- Send levels per track, or levels for the reverb and delay themselves
- A compressor
- A drum kit instrument
- Plaits (see [Later](#later))

## Order of work

| Step | Result | Release | Depends on |
| --- | --- | --- | --- |
| 1. Sends | Reverb stops hearing notes that Freeze has hidden | First | - |
| 2. Ducking | One track dips when another plays | First | - |
| 3. Rings on the Brick | We know how much Rings we can afford | - | - |
| 4. Rings instrument | A new instrument type | Second | 3 |
| 5. Rings effect | Any track can ring at a note | Second | 3, 4 |

Each step should be its own branch.

## Step 1: sends after the glitch effects
`Voice::next_frame` used to work out the chorus, delay and reverb sends before the track went through its `RollerRack`. When `FRZ` held a sound, the notes underneath carried on silently and still fed the reverb. `TPS`, `GAT`, `CRU` and the rest had the same problem, in phrases and on PERFORM. `EHT` and `RVT` were already taken afterwards.

- [x] Return the voice's sound and its three send levels, and multiply them in `AudioEngine::render` after the rack.
- [x] Keep the last send levels when a voice ends, because Freeze and loops go on sounding after it.
- [x] Smooth changes in send level while a rack is active, so a new note under a frozen sound doesn't click.
- [x] Remove the instrument's `dry` level, which nothing in the app can change. The file keeps a fixed 255 in its place.
- [x] Test that a frozen track sends only the frozen sound, and that a stopped track stops sending.

**Done when** a frozen note with `REVERB` turned up has no trace of the notes underneath, and tracks without glitch effects render exactly as before.

## Step 2: ducking
Two more settings for each track on `MIXER`, below its pan:

| Setting | What it does |
| --- | --- |
| `DUCK BY` | The track that makes this one dip, `1` to `8`, or `-` for none. A track can't duck itself |
| `AMOUNT` | How far it dips. `00` is not at all, `FF` is to silence |

### Sound
- [x] Follow the level of each source track: a very fast attack, then a recovery of about 150 ms. Tune both by ear with a kick and a bass, and with a break and a pad.
- [x] Ordinary kicks should give the full `AMOUNT`, without the source having to be loud.
- [x] Work out all eight tracks first, then duck them, so track order makes no difference. Listen to each source before its own ducking, so two tracks can duck each other safely.
- [x] Duck the track's sends too. Reverb and echoes already ringing carry on.
- [x] Listen to the source before its mute. `INDIV STEMS` solos one track at a time, so stems would otherwise lose their ducking.
- [x] Skip the work when no track is ducked.

A side effect worth describing in the manual: **a muted track still ducks others**. A silent kick can pump a pad.

### Screen and file
- [x] Replace the `mixer_pan` switch with a row: level, pan, `DUCK BY`, `AMOUNT`. `Down` and `Up` move through them.
- [x] Shorten the level meters to make room for the two rows.
- [x] Show when a track is being ducked, so it's clear why it got quieter.
- [x] Save on a new `DK` line, only when something is set, like `TP` for pan. Include both settings in `same_content`, or the unsaved mark will miss them.
- [x] Update the hints, manual, changelog and pictures. Replace the "Make a pad pump" recipe, or keep it as the way to pump without a kick.

**Done when** a bass dips cleanly under a kick without clicks, stems match the mix, and songs without ducking render exactly as before.

**Release the first beta here**, following [RELEASING.md](RELEASING.md).

## Step 3: Rings on the Brick
Measure before designing any screens. This needs the Brick awake with Wi-Fi on, and Dom's OK to copy a test program to it.

### Bringing in the code
- [x] Put Rings in the same crate as Braids. It's still called `braids-sys`; rename it when Plaits joins. Both use Mutable's `stmlib`, and two copies would clash when linked. Plaits can go there later.
- [x] Take only the `Resonator`, `String` and `Plucker` parts. The full `Part` also carries four voices, an FM synth and a reverb, and we'd need one for each track.
- [x] Change its fixed 48000 Hz to our 44100 Hz, or everything plays about 1.5 semitones flat.
- [x] Define `TEST` when building. Otherwise `stmlib` uses 32-bit ARM instructions that don't exist on the Brick or a PC.
- [x] Extend the licence file to cover Rings, which is also MIT.

### Measuring
- [x] Work out four resonances of `MODAL` at a time. It matches the original in a test. On a PC, 64 cost what 16 did.
- [x] Add Rings to `dtbench` (`--rings`): `MODAL` with 64, 32, 24 and 16 resonances, one string, and sympathetic strings with 8, 4 and 2 strings.
- [x] Time one and eight of each on the Brick, running flat out. The in-app meter changes with the CPU clock, so it can't be compared.
- [x] Time it on top of the existing `STRESS` songs, since effects and instruments run together.
- [x] Render each setting to a WAV for Dom to compare by ear (`dtbench --rings-wav DIR`).

Results on the Brick, flat out, as a share of real time (31 December 2026):

| Sound | 1 track | 8 tracks |
| --- | --- | --- |
| `MODAL`, 64 resonances, original code | 11.4% | 92.2% |
| `MODAL`, 64 | 3.4% | 27.4% |
| `MODAL`, 32 | 1.9% | 15.6% |
| `MODAL`, 24 | 1.6% | 12.8% |
| `MODAL`, 16 | 1.2% | 10.0% |
| `STRING` | 1.8% | 14.6% |
| `SYMPATH`, 8 strings | 6.4% | 53.3% |
| `SYMPATH`, 4 strings | 3.6% | 29.3% |
| `SYMPATH`, 2 strings | 2.1% | 17.3% |

For scale, `STRESS1` alone takes 37.5%. `STRESS4` takes 159% without Rings, so it can't play in real time anyway.

Chosen: 32 resonances and 4 strings. With `SYMPATH` and the effect on all eight tracks, that adds about 45%.

**Done when** Dom has picked the richest sound that runs on all eight tracks, with room left for the rest of a busy song. That setting is used on every device, so songs sound the same everywhere.

## Step 4: the Rings instrument
A new type, `RINGS`, with three models to start with:

| Model | Sounds like |
| --- | --- |
| `MODAL` | Bells, bars, plates and bowls |
| `STRING` | A plucked string, from nylon to stiff metal |
| `SYMPATH` | A string that sets others ringing, like a sitar |

It has four controls:

| Control | What it does | In a phrase |
| --- | --- | --- |
| `STRUCT` | The material and shape, or how the strings are tuned | `TMB` |
| `BRIGHT` | How much high end | `CLR` |
| `DAMP` | How long it rings | - |
| `POSITN` | Where it's struck or plucked | - |

`STRUCT` and `BRIGHT` reuse the instrument's `timbre` and `color`, so slides (`TSL`, `CSL`), envelopes and LFOs work on them with nothing new to learn. `SHP` changes the model.

- [x] Add the type to `InstrumentKind`, the file format, `INST`, the MOD page, the hints and the effect picker. Save it as type 6, with `DAMP` and `POSITN` on a new line.
- [x] Strike it on each note. What was ringing carries on at the new pitch, as there's one voice per track.
- [x] Start with the volume envelope fully open, like samplers, so `DAMP` decides the length.
- [x] Stop working once it has faded, so finished notes cost nothing.
- [x] Test tuning across the range, every control at both ends, and fast repeated notes, checking for clicks and runaway levels.
- [x] Update the manual, README and changelog.

**Done when** it's in tune, stays stable at every setting, and eight at once play cleanly on the Brick.

## Step 5: the Rings effect
Runs the whole track through the `MODAL` model, so a break or synth sets it ringing. The names are a proposal:

| Command | What it sets |
| --- | --- |
| `RSN XX` | The note it rings at, like `CMB`. `00` is off |
| `RSD XY` | `X` is the structure and `Y` is how long it rings |

- [x] Add it to the `RollerRack` next to the comb filter, with the same slide between notes. Like the other `COLOR` effects, it lasts until `RSN 00` or `FXO`.
- [x] Feed it both channels mixed together, and use its two outputs as left and right. That takes half the work of running it twice.
- [x] Keep some of the original sound, so drums still hit. Set the balance by ear.
- [x] Match its level to the original, and limit it. Loud drums at a resonant note can get very loud.
- [x] Clear it when it's switched on, so it never plays what it last heard.
- [x] Fit 14 commands in the effect picker, by moving its rows closer together when there are more than 13. The FM commands in [TODO.md](TODO.md) may still need it to scroll.
- [x] Update the manual's effect tables, with a recipe for tuning a break to a song.

**Done when** a break rings in tune with the song without swamping it, and all eight tracks can use it on the Brick.

**On the Brick**, flat out: the demo song takes about 30% of the processor. `RSN` adds about 7% for each track, so all eight on top of the busy `STRESS1` song take 94%, up from 38%. Dom chose to leave it unless it causes trouble. On a PC the comb filter costs nearly as much, so most of that may be the cost of having any track effect on.

**Release the second beta here.**

## Risks

| Risk | What we do |
| --- | --- |
| Rings is too heavy, even simplified | Step 3 finds out before any screens are built. If so, Dom decides again |
| The instrument and the effect run on the same track, doubling the cost | Measure that case in step 3 |
| Ducking sounds like clicking, or pumps on quiet sounds | Tune by ear on real songs before adding the screen |
| `MIXER` gets crowded | Check a drawing of the screen before building it |

## Later
- **Plaits**, as extra models in `MACROSYN` after the existing 48. Only the ones that add something: six-operator FM, chords, speech, string machine and drums. They need a third control.
- **A PERFORM move for Rings**, once the commands have been used in songs.
- **Chords in Rings**: it has a mode that tunes its strings to chords.
- **Drum kits**: possibly a sampler built from several WAVs.
