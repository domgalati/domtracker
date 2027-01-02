# Changelog

## 0.9.0-beta.10

Choose the folder and name when you save, and change how DomTracker looks and works on a new settings screen. It now opens with the last song you worked on.

### Files
- `SAVE` writes back to the file a song came from, in whatever folder that is. It used to make a second copy in DomTracker's own folder, even for a song opened from a bundle or an imported `.mod`. `PROJECT` shows the file it will write.
- `SAVE AS` saves a song under another name or in another folder, and can make new folders. It shows where the song will go, and whether that replaces a file.
- After renaming a song, `SAVE` makes a new file beside the old one.
- `BUNDLE` lets you choose the folder, and asks before replacing a bundle that's there. It used to replace it without asking.
- New songs go in a `songs` folder, where `LOAD` now starts. `.mod` files are imported there too.
- `RENDER VIEW` is now `EXPORT SONG`, with the other file rows on `PROJECT`. Exports go beside the song.
- `NEW SONG` is right under `NAME`.
- A song's folder can be moved together with the samples in it.
- A recovered autosave knows which file it's from. The first `SAVE` asks before replacing that.

### Settings
- `SETTINGS` on `PROJECT` replaces `THEME VIEW` and `FONT`, and has those and more:
  - `SONGS FOLDER` is where new songs go.
  - `ON START` opens your last song, the demo or a blank song. DomTracker now opens your last song unless you change it.
  - `AUTOSAVE` can be every 20 seconds, 1 minute or 5 minutes, or off.
  - `KEY REPEAT` sets how fast a held D-pad repeats.
  - `A/B BUTTONS` swaps A and B.
  - `AUDIO BUFFER` and `AUDIO DELAY` no longer need a text editor or a terminal.

### Mixer
- `AMOUNT` on `MIXER` is now `DUCK AMOUNT`, so it says what it does.

### Fixed
- Messages with an apostrophe show it, instead of a gap.

## 0.9.0-beta.9

PERFORM on four pads with 24 moves, 13 synth models from Mutable Instruments Plaits, whole-song exports, and instruments you can save and reuse. And it's more than twice as fast on the TrimUI Brick when a song is full of effects.

### Speed
- The sound engine is rebuilt to do far less work, which leaves more room before the sound drops out and is easier on the battery. It sounds the same. This is how much of the time it has for making sound it uses on the TrimUI Brick, in test songs with all 8 tracks busy on every step:

  | | Before | Now |
  | --- | --- | --- |
  | No track effects | 40% | 28% |
  | One on every track | 82% | 35% |
  | Three on every track | 98% | 42% |
  | Fifteen or more on every track | 161%, too much to play | 74% |

- While nothing plays, it uses under 1%, down from 9%. Anything silent is left out, including echoes and reverb once they've died away.
- `FREEZE` is less likely to make the sound drop out on the TrimUI Brick. It takes less work, and PERFORM plays it on six tracks at most.
- The screen is only redrawn when something on it has changed.
- Editing or opening a large song while it plays is less likely to interrupt the sound.

### New
- `MACROSYN` has 13 more models, from Mutable Instruments Plaits: three banks of six-operator FM patches, chords, a string machine, chip chords, speech, additive, grains, wave terrain, and a kick, snare and hi-hat. They follow the 48 from Braids, as `30` to `3C`. Older versions open songs that use them, but play the first Braids model instead.
- Those models have a third control, `HARMONIC`, below `COLOR` on `INST`. It picks the chord or FM patch, shown by name, or changes the character of the others.
- Every oscillator setting of `ANALOG` has a command, for chords and FM that change from note to note: `LV1` to `LV3` for the levels, `TN1` to `TN3` and `FN1` to `FN3` for the tuning, `WV2` and `WV3` for the waves, and `FM1` and `FM2`. `SHP` already sets the first wave. Older versions ignore them.
- `ANALOG` has a triangle wave, `TRI`, on any of its oscillators. `SHP`, `WV2` and `WV3` now go `00` saw, `01` pulse, `02` triangle, `03` sine, `04` noise.
- The effect picker has a page for the step's instrument, with its settings in the order `INST` has them, and one more for the `ANALOG` oscillators. They replace `SOUND` and `MIX`, and what slides is together in `SLIDES`.
- `HRM` sets `HARMONIC` from a phrase or table, so one instrument can play a chord progression. Older versions ignore it.
- PERFORM has 13 more effects: `STUTTER`, `PITCH RPT`, `STRETCH`, `SILK`, `DRIVE`, `WOBBLE`, `RESONATE`, `RING MOD`, `DETUNE`, `PITCH`, `JET`, `PAN CHOP` and `SKIP`. `LP SWEEP` is now `FILTER`, which sweeps a highpass filter too. Effects now stack on a track, except those that replay what it just played.
- PERFORM has `QUANTIZE`, which makes pads wait for the next 1/8, 1/4 or 1/2 note, or the next bar, before they start. Hold `Shift` and tap `Audition` to change it. A pad blinks while it waits. Letting go still ends a move on the next step.
- PERFORM has six empty banks, `USER 1` to `USER 6`, for laying out your own pads. Hold an empty pad and choose its move with the D-pad. Each pad has its own settings, so a bank can have the same effect at four different rates. To change a pad, hold `Shift` and press it, then tap `Audition`. They're kept for every song.
- Export a whole song: `LENGTH` in `RENDER VIEW` now starts at `WHOLE SONG`. It finds where the song ends, counting tempo changes, grooves and `HOP`, and lets samples play to their end, and echoes and reverb ring out. You can still choose 1 to 64 bars.
- `INST` has a `FILE` page below `MOD`, to name an instrument, save it to a file, and load it into any song. Its table goes with it. `BUNDLE` there saves a sampler in a folder with a copy of its WAV.
- Opening a song tells you which samples are missing. Choose a folder, and DomTracker searches it and everything inside, then fills in all it finds. Samples beside the song are found by themselves. To look again later, press `Edit` on `SAMPLE` on `INST`. `BUNDLE` says which samples it couldn't include.
- Songs made with a newer version of DomTracker say so when you open them. Saving one asks first, and can make a copy instead.

### Removed
- `WAVSYNTH` is gone, as `ANALOG` makes the same plain waves: turn two oscillators down to `00` for just one, or set three `SAW`s a few cents apart for a supersaw. Its `RING` and `FOLD` waves, and the control that slowed its noise down, went with it.

### Controls
- `Shift + Edit` on `INST` clones the instrument into an unused slot, with its own copy of its table. On a filled-in `TABLE` row, it clones the table instead.
- `Shift + Opt` on `INST` copies the instrument, and `Audition + Opt` pastes it over another, also in another song.
- PERFORM is played on four pads: `A`, `B`, `X` and `Y`, or `Z`, `X`, `C` and `V` on a keyboard. Hold one to play it, or several to stack them, and shape the last one with the D-pad: most effects have two settings. With nothing held, the D-pad picks the track and the bank. Hold `Shift` as you press a pad to change its settings without playing it. `Audition` latches what you're holding, and tapping the pad ends it. `Audition` with the D-pad groups every track, regroups, mutes or solos. Each track shows everything playing on it.
- Hold `Edit` on `SHAPE`, `MODEL` or `CHANNEL` on `INST` to choose from a menu. It puts the 61 `MACROSYN` models in ten groups. For each shape it shows the synthesis method, the range of each control, and a waveform, spectrum and level measured at `C-3` with the instrument's settings. `Opt` cancels. The D-pad now moves around the menu, rather than stepping by 1 or 8.
- The box on the right of `INST` names what `TIMBRE`, `COLOR` and `HARMONIC` do to the current model. It also shows all four controls of `RINGS`, the FM depths of `ANALOG`, and the controls of each `CHIPTUNE` channel. `CUTOFF` no longer takes up room there.
- `SPEECH` shows the name of the word and its bank, or of the speech method below the words, on `INST`, and beside `CLR` and `HRM` in phrases and tables.
- `Edit + D-pad` skips values that sound the same. On controls that choose from a list, such as FM patches, chords, wavetables, words and pulse duties, each press reaches the next choice. It works on `INST`, in phrases and tables, and on selected blocks, and goes by the last `SHP` and `HRM` since the note started. `SHP`, `WV2` and `WV3` stop at the last shape, and `TN1` to `FN3` at the end of their range.
- `Opt + Edit` on an empty effect in a phrase or table enters `FXO 00`, which switches off the track's `GLITCH`, `COLOR` and `MOVE` effects. Press it again to clear it.
- Tapping `Edit` on an empty cell on `SONG` or `CHAIN`, or on an instrument's empty `TABLE`, repeats the last number you used instead of moving on to an unused one. `Shift + Edit` there puts in an unused one.
- `Shift + Play` on `CHAIN` loops just that chain, from the row the cursor is on. It used to loop the phrase, which `Play` on `PHRASE` still does.
- The bottom row on `PHRASE` shows that `Opt + Up/Down` moves between phrases.
- With a block selected on `PHRASE` or `TABLE`, `Shift + Edit` fills the gaps between volumes or effect values in even steps, so `00 -- -- 03` becomes `00 01 02 03`. The bottom row also shows that `Edit + D-pad` changes everything in a block.
- While you hold `Audition` on `PERFORM`, the bottom row shows that pressing a pad latches it, and with `Shift` it shows that `Play` loops the phrase. The help for choosing a `MACROSYN` model no longer runs off the screen on a keyboard.

### Fixed
- Cancelling an export no longer leaves some of the stems behind, and earlier files are only replaced once the new ones are done.
- Exporting an empty or fully muted song tells you so instead of making a silent file.
- A new sampler that started with the song's first sample no longer loses it when the song is saved and opened again.
- Files that aren't DomTracker songs are refused, and the song you had open stays open.
- WAV files in a format DomTracker can't read give an error instead of loading as silence.
- Effects on PERFORM start the moment you press the pad, not on the next step. Press `LOOP`, `STUTTER` or `PITCH RPT` just before a hit or as it sounds, and they repeat that hit, in time. They used to miss it, because the sequencer runs slightly ahead of what you hear. If your sound takes longer to come out, set `DOMTRACKER_AUDIO_DELAY`.
- Buttons respond sooner: they are checked every few milliseconds instead of once a frame.
- `STRETCH` and `SILK` no longer click, on PERFORM or as `AKA` and `SLK` in phrases. Each piece of sound now fades into the next.
- `STU`, `RPT`, `RLS`, `FRZ`, `RND` and `DBL` go on repeating the same piece for as long as they're on, in phrases and on PERFORM. After about 3 seconds they used to stop, and play the track 3 seconds late. `AKA` and `SLK` now skip ahead by whole beats instead of doing the same.
- Exporting while a song plays no longer shares one random number generator with it, for `MACROSYN` and `RINGS`.
- Saving a song no longer adds the whole session to its `PROJECT` time again, and time spent on one song no longer counts towards the next one you open.

## 0.9.0-beta.8

Bells and plucked strings from Mutable Instruments Rings, tracks that duck each other, and a new demo song.

### New
- Ducking: a track can dip whenever another one plays, to make room for a kick or make a pad pump. On `MIXER`, set `DUCK BY` and `AMOUNT` below a track's pan. Exported mixes and stems include it. Older versions can open songs that use it, but leave it out.
- `RINGS` is a new instrument, from Mutable Instruments Rings: bells and bars (`MODAL`), a plucked string (`STRING`), or a string that sets others ringing (`SYMPATH`). Notes ring over each other, and `DAMP` sets how long. `TRG` works on it too. Older versions open songs that use it, but leave the instrument empty.
- `RSN` runs a whole track through Rings, so a break or a synth rings at the note you choose. `RSD` sets its structure and how long it rings. They're in the picker's `COLOR` group. Older versions ignore them.
- A new demo song, LOWTIDE, opens when DomTracker starts. It's slow, in D minor, and uses `RINGS`, `RSN` and ducking.

### Controls
- Hold `Edit` on `TYPE` on `INST` to choose the kind of instrument from a list that describes each one. Browsing no longer plays a sound or changes anything until you let go, and `Opt` cancels.

### Sound
- The shared chorus, delay and reverb now hear a track after its `GLITCH`, `COLOR` and `MOVE` effects, in phrases and on PERFORM. Freeze or tape-stop a track with reverb on it, and the reverb follows instead of playing on with the notes underneath. Songs that use those effects on a track with `CHORUS`, `DELAY` or `REVERB` turned up will sound different. Others sound the same.

## 0.9.0-beta.7

A manual you can find your way around, and a little something extra.

### New
- There's something hidden in here. Finding it is up to you.

### Controls
- On TIME STATS, only Option goes back now. Edit used to as well.

### Docs
- The manual has a contents list, a new order that follows how you make a song, and more pictures.
- Every effect is explained in plain words, with what its digits do and how long it lasts.
- New sections on arranging a song, recipes to try, and what to do when something isn't working.
- The README says more about what DomTracker can do, with more pictures.
- Pictures in the README and the manual now come with the downloads.

## 0.9.0-beta.6

FM for `ANALOG`, a comb filter you can play, settings for every slice, and hints for whichever button you hold.

### New
- `TRM` is a tremolo effect: the first digit is its speed and the second its depth. Older versions can open songs that use it, but leave it out.
- Tremolo in `.mod` files (`7xy`) is kept, as `TRM`. To get it in a song you've already made from a `.mod`, open the `.mod` again.
- Each slice can play its own way: reversed, louder or quieter, tuned, faded, or stopping at its end instead of playing on. The settings are on a new second page of the LAB, below `SENS`, and never change the `.wav`. Older versions can open these songs, but play the slices as recorded.
- `ANALOG` has FM, at the bottom of its `OSCS` page: `FM 2>1` makes oscillator 2 bend oscillator 1, and `FM 3>2` makes oscillator 3 bend oscillator 2. Envelopes and LFOs on the MOD page can move `FM 2>1`. Older versions can open songs that use it, but play them without the FM.
- The comb filter is tuned to notes, so you can play melodies on it. `CMB` now takes a note, such as `CMB 30` for C-3, and `CMF` sets how long it rings. The digits of `CMB` used to be pitch and feedback, so songs that already use it will sound different until you set the notes again.
- `COMB` on PERFORM plays the comb filter live, over three octaves. Change the note while holding it to slide there.

### Sound
- The comb filter slides between notes instead of clicking, and rounds off loud ringing instead of clipping it.
- New samplers start with `SUSTAIN` at `FF` and the rest of the volume envelope at `00`, so samples play in full instead of fading out. Samplers in your songs keep their settings.

### Controls
- In LIVE mode, `Play` on a chain that's already playing stops it on the next bar, instead of restarting it.
- In LIVE mode, move left from track 1 onto the row numbers. `Play` there launches the whole row, or stops it.
- On the LAB, the slice rows come first and `OFFSET` is below `START`.
- While you hold a button, the bottom row shows what the others do together with it.
- The bottom row shows how to paste while a block is selected, and after you copy one. The `COPIED` message no longer does.

### Fixes
- Waveforms of long samples show every peak. They used to skip parts, so hits could be missing or too small.
- A phrase started on the PHRASE screen keeps playing when you launch chains in LIVE mode. It used to stop at the first launch.
- Switching on `CMB` no longer lets through a bit of whatever it last played.

## 0.9.0-beta.5

Open `.mod` files and edit them as DomTracker songs.

### New
- Open `.mod` files. Pick one with `LOAD` on PROJECT, and DomTracker makes it into a song you can edit, in a new folder with its samples. Songs need to fit in 8 tracks and 255 phrases. A few effects are left out or approximated, and a report lists them.

### Sound
- Samplers can loop part of a sample: a note plays its attack, then holds a short loop. Set `START` and `END` on the new LOOP page, above the other settings on INST. Older versions can open these songs, but loop the whole sample.
- Volume slides (`VSL`) are four times stronger, with the same steps as in modules. `0F` now fades a note to silence in 5 ticks. In songs that already use `VSL`, divide its digits by four.
- Each track has a pan on MIXER, below its level. Older versions can open these songs, but ignore it.

### Controls
- On MIXER, up and down switch between a track's level and pan, instead of moving along the tracks.
- INST shows which pages an instrument has, which one is open, and which way the others are.

## 0.9.0-beta.4

DomTracker now runs on Macs.

### New
- A macOS version, for Apple silicon and Intel Macs. Songs are saved in `DomTracker` in your Music folder.

### Known issues
- The macOS build has only been tested automatically, without a real sound card or gamepad.

## 0.9.0-beta.3

Easier block editing, controls that stay on screen, and a much lighter engine on the TrimUI Brick.

### Controls
- The bottom row now always shows the controls for where you are. Messages like `COPIED` appear at the top instead, in place of the song name for a moment.
- What an effect's value means is now in the panel beside the phrase.

### Editing
- Adjust everything in a block at once: select it, then hold Edit and use the D-pad. Each hold is one undo, and the block stays selected.
- Selecting an effect's name now takes its value too, so copying an effect needs no resizing. Effects paste into the slot under the cursor, from its name or its value.
- Shift and Option selects one cell, then its whole column, then everything.
- Cutting a block is now Option and Edit together, like clearing a cell. Edit alone used to cut it.

### Performing
- On a gamepad, switch between SONG and LIVE with Select and left. L1 and left no longer does it.

### Fixes
- A and B were swapped on the TrimUI Brick.

### Speed
- The engine uses less than half the CPU when idle on the TrimUI Brick, and busy songs use less too, most of all with Roller effects.
- TIME STATS now shows the audio load, average and peak, with a count of overruns.

### Known issues
- The Windows build has only been tested automatically, without a real screen or sound card.
- On Windows, the file browser can't switch drives.

## 0.9.0-beta.2

A new synth, a sample lab, live effects on PERFORM and a much easier effect picker.

### Sound
- New ANALOG instrument for pads and basses in the style of the Juno and SH-101: three oscillators, each a saw, pulse, sine or noise, plus a square sub an octave down. The oscillators have their own page above INST's settings.
- Every instrument's volume envelope now has `SUSTAIN` and `RELEASE`, so pads can hold and fade out.
- A note-off now fades the sound by its `RELEASE`. `KIL` still cuts it at once.
- New MOD page on INST, for filter envelopes, LFOs and more. Every instrument has two modulators, which used to have no controls. Press down past `TABLE`, or Option and down.
- New `LP 24DB` filter for every instrument: a steeper, warmer lowpass in the style of the Juno and SH-101. Filters also use less CPU while the cutoff stays still.
- Auditioning a sound that sustains lasts for as long as you hold the button.

### Slicing samples
- New LAB screen, above INST: a large waveform you can zoom, labelled with slices and sample offsets and marked with the ones your phrase uses. Move the cursor and press Audition to hear it from there. GROOVE is now only above PHRASE on the screen map, to make room.
- Slice a break at its drum hits in the LAB, with a sensitivity control. The detection comes from Roller.
- Slices can have their own start times: cut one at the cursor, edit it digit by digit, split it in two or remove it. There can be up to 128, from 64.
- New `SLC` effect plays a slice. `OFS` is now always an offset from 00 to FF, even with slices on.
- `SLC` and `OFS` work without a note: they move the sample that's already playing, keeping its pitch, envelope and effects.
- `RET` on a slice or offset now repeats that slice, not the start of the sample.
- The small waveforms on PHRASE and INST also mark the phrase's slices and offsets, and the one on the row you're editing moves as you change it.

### Performing
- Play effects live on PERFORM: shuffle, tape stop, freeze, gate, crush, lowpass sweep, echo and reverb. Hold or latch them like loops, on their own or on top of one. Letting go brings back the phrase's own effects.
- `LP SWEEP` starts over each time it closes, in time with the song.
- PERFORM has one LOOP move instead of six. Press left or right to change its length, from 8 steps down to a quarter of one, before or while you play it. Effects have amounts that work the same way.
- `LOOP 1/2`, a 1/32 stutter, waits for the next 1/8 note and repeats the sound there, so it's easy to play in time.
- Choose a track with Audition and up or down. Tapping Audition still groups tracks.

### Effects and editing
- The effect picker now opens beside the step you're editing. It shows effects by name in seven clearer groups, explains their values, and leaves out ones the instrument can't use.
- Effects with separate up and down versions are now one effect with `80` as its center: higher goes up, lower goes down. `PSL` replaces `SLU` and `SLD`, and `RPT` replaces `RPU` and `RPD`.
- A new effect starts as a copy of the last one you entered or cleared, with the same value. Choosing a different effect starts at that effect's default.
- Clearing a note also clears the volume, instrument and effects on its step. Clearing a note-off leaves the rest of the step alone.
- Changing an instrument or slice while the song plays no longer plays a preview over it. Audition still does.
- Choose from 12 fonts with the new FONT setting on the PROJECT screen. It's remembered for next time, like the theme.

### Fixes
- A table going back to `+00` left the note at the previous row's pitch, so looping chords never returned to their root.
- Waveforms left out or misplaced slice lines with more than 16 slices.
- Switching a slot from one effect to another kept the old value, which could make the new effect sound wrong.

### Songs from beta 1
- Where a song used `OFS` to pick slices, use `SLC` instead.
- `SLU`, `SLD`, `RPU` and `RPD` are converted when you open a song. Repeats now move at most 7 semitones up or 8 down each time.
- Beta 1 can't play all of a song saved in this version.

### Also
- New demo song, `DEMO01.dtr`, with a sliced drum break.
- The manual now covers every screen in much more detail, and the README is shorter.

### Known issues
- The Windows build has only been tested automatically, without a real screen or sound card.
- On Windows, the file browser can't switch drives.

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
