# To do

## Effect commands for the ANALOG FM amounts

Make `FM 2>1` and `FM 3>2` settable from phrases and tables. The names are a proposal: the number is the oscillator being bent.

| Command | What it sets |
| --- | --- |
| `FM1 XX` | `FM 2>1`, how far oscillator 2 bends oscillator 1 |
| `FM2 XX` | `FM 3>2`, how far oscillator 3 bends oscillator 2 |

Like `TMB` and `CLR`, each replaces the slider's value until the next note, from `00` to `FF`. Modulators still add to `FM1`. Older versions drop the commands when they open a song.

- [ ] Create `feat/fm-commands` from master.
- [ ] Add `FM1` and `FM2` to `crates/domtracker-core/src/fx.rs`, with their names, help and default values.
- [ ] Offer them in the effect picker for `ANALOG` instruments only.
- [ ] Send them from the sequencer to the voice, from phrases and tables (`sequencer.rs`, `engine.rs`).
- [ ] Override the sliders until the next note (`voice.rs`).
- [ ] Start FM without a click in the middle of a note. The filter that keeps the wave centred goes by the instrument's settings, so a command can start FM while it's off. Songs without FM must sound the same as before.
- [ ] Make room in the effect picker. With no instrument known, `SOUND` would list 14 commands, and 13 fit above the help.
- [ ] Test phrases, tables, saving and loading, the reset on a new note, and clicks.
- [ ] Update the manual's effect table and `ANALOG` section, and the changelog.
- [ ] Run all the tests and `tools/check-docs.py`, compare existing sounds with master, and build for the Brick.
