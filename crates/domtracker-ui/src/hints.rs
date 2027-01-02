//! What the bottom row says while a button is held: what the others do together with it.
//! With nothing held it shows `context_help` instead.

use mutable_sys::plaits_model;
use domtracker_core::fx::FxCmd;
use domtracker_dsp::choices::{list_len, Control};
use domtracker_core::model::{Instrument, InstrumentKind, Project, EMPTY_U8, TRACK_COUNT};

use crate::lab::LabRow;
use crate::state::{fx_control, InstPage, ProjectSubView, Screen, UiState};

const BY_16: &str = "←→:+-1  ↑↓:+-16";
const BY_8: &str = "←→:+-1  ↑↓:+-8";
const BY_10: &str = "←→:+-1  ↑↓:+-10";
const BY_NOTE: &str = "←→:SEMITONE  ↑↓:OCTAVE";

/// Joins the hints that apply, or `None` if there are none.
fn join(parts: &[Option<String>]) -> Option<String> {
    let parts: Vec<&str> = parts.iter().flatten().map(String::as_str).collect();
    (!parts.is_empty()).then(|| parts.join("  "))
}

fn some(s: &str) -> Option<String> {
    Some(s.to_string())
}

/// For a control that chooses from a list. `COARSE` of them are in the help.
const BY_CHOICE: &str = "←→:NEXT  ↑↓:+-4";

/// How an effect's value changes, which goes by notes if it is one.
fn by_fx(cmd: FxCmd, inst: Option<&Instrument>) -> &'static str {
    if cmd.by_octave() {
        return BY_NOTE;
    }
    fx_control(cmd).zip(inst).map_or(BY_16, |(control, inst)| by_control(inst, control))
}

fn by_control(inst: &Instrument, control: Control) -> &'static str {
    if list_len(inst, control).is_some() { BY_CHOICE } else { BY_16 }
}

impl UiState {
    /// The held buttons, and what the others do meanwhile. `None` if holding them changes nothing.
    pub(crate) fn held_help(&self, project: &Project) -> Option<(&'static str, String)> {
        if self.confirm.is_some() {
            return None;
        }
        if self.save_as.is_some() {
            return None;
        }
        if self.fx_picker.open {
            let clear = self.clear_label(project).unwrap_or("CLEAR");
            return Some(("", format!("←→:GROUP  ↑↓:EFFECT  RELEASE {{E}}:APPLY  {{O}}:{clear}")));
        }
        if self.kind_picker.is_some() {
            return Some(("", "{D}:TYPE  RELEASE {E}:APPLY  {O}:CANCEL".to_string()));
        }
        if self.shape_picker.is_some() {
            let move_by = match project.instruments[self.inst_id as usize].kind {
                InstrumentKind::Macrosynth => "←→:GROUP  ↑↓:SHAPE",
                _ => "{D}:SHAPE",
            };
            return Some(("", format!("{move_by}  {{A}}:HEAR  RELEASE:OK  {{O}}:CANCEL")));
        }
        let h = self.held;
        if self.naming_inst.is_some() {
            return h.shift.then(|| ("{S}+", "{O}:DELETE".to_string()));
        }
        if self.screen == Screen::Perform && (!h.shift || self.perform.is_setting()) && !self.map_open() {
            if let Some(help) = self.perform.held_help() {
                return Some(("", help));
            }
        }
        // In the order that presses are handled
        let (buttons, help) = if self.map_open() {
            // Keyboards have a key just for the map, besides Shift
            let live = (self.screen == Screen::Song).then(|| self.live_help());
            (if self.pad_hints { "{M}+" } else { "TAB+" }, join(&[live, some("{D}:SCREEN")]))
        } else if h.shift && h.alt {
            let redo = !matches!(self.screen, Screen::Perform) && !self.in_project_sub();
            let play = match self.screen {
                Screen::Perform => Some("{P}:DEV OVERLAY"),
                _ => (!self.in_project_sub()).then_some("{P}:QUIT"),
            };
            (
                "{S}+{A}+",
                join(&[redo.then(|| "{E}:REDO".into()), play.map(Into::into)]),
            )
        } else if h.shift {
            ("{S}+", self.shift_help(project))
        } else if h.alt {
            ("{A}+", self.alt_help(project))
        } else if h.edit {
            ("{E}+", self.edit_help(project))
        } else if h.opt {
            ("{O}+", self.opt_help(project))
        } else {
            return None;
        };
        Some((buttons, help?))
    }

    fn in_project_sub(&self) -> bool {
        self.screen == Screen::Project && self.project_sub != ProjectSubView::Main
    }

    fn live_help(&self) -> String {
        if self.live { "←:SONG MODE" } else { "←:LIVE MODE" }.to_string()
    }

    fn shift_help(&self, project: &Project) -> Option<String> {
        if self.in_project_sub() {
            let delete = self.project_sub == ProjectSubView::NameEdit;
            return join(&[delete.then(|| "{O}:DELETE".into()), some("{D}:SCREEN")]);
        }
        if self.screen == Screen::Perform {
            // Nothing lies right of it or below it on the map, and naming the D-pad would take too much room
            return some("↑←:SCREEN  PAD:SET  {A}:QUANT  {P}:PHRASE");
        }
        let play = match self.screen {
            Screen::Song if self.live && self.selection.is_none() => "{P}:ROW",
            Screen::Phrase => "{P}:SONG",
            Screen::Chain => "{P}:CHAIN",
            _ => "{P}:PHRASE",
        };
        // The map shows the other directions, and there is no room for both
        let dirs = if self.screen == Screen::Song && !self.pad_hints && self.selection.is_none() {
            self.live_help()
        } else {
            "{D}:SCREEN".to_string()
        };
        if let Some(next) = self.next_selection() {
            let fill = self.can_fill(project).then(|| "{E}:FILL".into());
            return join(&[Some(format!("{{O}}:{next}")), fill, Some(dirs), some(play)]);
        }
        let has_inst = project.instruments[self.inst_id as usize].kind != InstrumentKind::None;
        let edit = match self.screen {
            Screen::Song if self.on_song_row() => None,
            Screen::Song => {
                let empty = project.song[self.song_row][self.song_track] == EMPTY_U8;
                Some(if empty { "{E}:NEW" } else { "{E}:CLONE" })
            }
            Screen::Chain => {
                let phrase = project.chains[self.chain_id as usize].rows[self.chain_row].phrase;
                Some(if phrase == EMPTY_U8 { "{E}:NEW" } else { "{E}:CLONE" })
            }
            Screen::Instrument if self.on_empty_table_row(project) => Some("{E}:NEW TABLE"),
            Screen::Instrument if self.on_table_row(project) => Some("{E}:CLONE TABLE"),
            Screen::Instrument => has_inst.then_some("{E}:CLONE"),
            Screen::Lab if self.lab.row == LabRow::Offset => Some("{E}:CUT HERE"),
            Screen::Lab if self.lab.row.on_second_page() => None,
            Screen::Lab => self.lab_sliced(project).then_some("{E}:SPLIT"),
            _ => None,
        };
        let opt = match self.screen {
            Screen::Mixer if self.mixer_col < TRACK_COUNT => Some("{O}:SOLO"),
            _ if self.on_song_row() => None,
            // There's no room for this beside what Edit does to a table
            Screen::Instrument => (has_inst && !self.on_table_row(project)).then_some("{O}:COPY"),
            Screen::Song | Screen::Chain | Screen::Phrase | Screen::Table => Some("{O}:BLOCK"),
            _ => None,
        };
        join(&[Some(dirs), edit.map(Into::into), opt.map(Into::into), some(play)])
    }

    fn alt_help(&self, project: &Project) -> Option<String> {
        if self.in_project_sub() {
            return None;
        }
        if self.screen == Screen::Perform {
            // There is no room for REGROUP, which the panel beside the pads always shows
            return some("↑:ALL  ←:MUTE  →:SOLO  TAP:GROUP  PAD:LATCH");
        }
        let stop = self.live && self.screen == Screen::Song && self.selection.is_none();
        let paste = self.can_paste(project).then(|| "{O}:PASTE".into());
        join(&[stop.then(|| "{P}:STOP ALL".into()), paste, some("{E}:UNDO"), some("{S}+{E}:REDO")])
    }

    fn edit_help(&self, project: &Project) -> Option<String> {
        if self.selection.is_some() {
            return some("←→:FINE  ↑↓:COARSE  {O}:CUT");
        }
        let adjust = match self.screen {
            Screen::Song => (!self.on_song_row()).then_some(BY_16),
            Screen::Chain => Some(if self.chain_col == 0 { BY_16 } else { BY_NOTE }),
            Screen::Phrase => Some(match self.phrase_col {
                0 => BY_NOTE,
                3 | 5 | 7 => "{D}:EFFECT",
                col @ (4 | 6 | 8) => {
                    let row = &project.phrases[self.phrase_id as usize].rows[self.phrase_row];
                    by_fx(row.fx[(col - 3) / 2].cmd, self.fx_instrument(project, self.phrase_row).as_ref())
                }
                _ => BY_16,
            }),
            Screen::Table => Some(match self.table_col {
                0 => BY_NOTE,
                2 | 4 | 6 => "{D}:EFFECT",
                col @ (3 | 5 | 7) => {
                    let row = &project.tables[self.table_id as usize].rows[self.table_row];
                    by_fx(row.fx[(col - 2) / 2].cmd, self.fx_instrument(project, self.table_row).as_ref())
                }
                _ => BY_16,
            }),
            Screen::Instrument => self.inst_edit_help(project),
            Screen::Groove => Some("{D}:+-1 TICK"),
            Screen::Mixer => Some(if self.mixer_col == 10 || (self.mixer_col < TRACK_COUNT && self.mixer_row == 2) { "{D}:+-1" } else { BY_16 }),
            Screen::Project => self.project_edit_help(),
            Screen::Perform => None,
            Screen::Lab => match self.lab.row {
                LabRow::Offset | LabRow::Detect => Some(BY_16),
                LabRow::Slices => Some(BY_8),
                // The rest are about a slice
                _ if !self.lab_sliced(project) => None,
                LabRow::Slice | LabRow::Shape => Some("←→:SLICE  ↑↓:4 SLICES"),
                LabRow::Start | LabRow::End | LabRow::Dir => Some("{D}:CHANGE"),
                LabRow::Volume | LabRow::Fade => Some(BY_16),
                LabRow::Pitch => Some(BY_NOTE),
            },
        };
        let clear = self.clear_label(project).map(|what| format!("{{O}}:{what}"));
        join(&[adjust.map(Into::into), clear])
    }

    fn inst_edit_help(&self, project: &Project) -> Option<&'static str> {
        let inst = &project.instruments[self.inst_id as usize];
        match self.page(inst) {
            InstPage::Mod(at) => return Some(Self::mod_edit_help(at)),
            InstPage::Osc(at) => return Some(Self::osc_edit_help(at)),
            InstPage::Loop(_) => return Some("{D}:CHANGE"),
            InstPage::File(_) => return None,
            InstPage::Main => {}
        }
        if self.inst_row == 0 || self.on_shape_row(project) {
            return None; // their pickers have their own
        }
        let shared = Self::inst_shared_row(inst.kind);
        if self.inst_row >= shared {
            // FILTER is a choice, the rest are values
            return Some(if self.inst_row - shared == 5 { "{D}:CHANGE" } else { BY_16 });
        }
        match (inst.kind, self.inst_row) {
            // These open something instead
            (InstrumentKind::Sampler | InstrumentKind::Analog, 1) => None,
            (InstrumentKind::Sampler, 3) => Some(BY_16),
            (InstrumentKind::Sampler, 4) => Some(BY_8),
            (InstrumentKind::Sampler, _) => Some("{D}:CHANGE"),
            (InstrumentKind::Macrosynth, 4) => plaits_model(inst.shape).map(|_| by_control(inst, Control::Harmonic)),
            (_, 2) => Some(by_control(inst, Control::Timbre)),
            (_, 3) => Some(by_control(inst, Control::Color)),
            (InstrumentKind::Rings, 4 | 5) => Some(BY_16),
            (InstrumentKind::Rings, 6) | (InstrumentKind::Macrosynth, 5) | (_, 4) => Some("{D}:SEMITONE"),
            _ => Some(BY_16),
        }
    }

    fn project_edit_help(&self) -> Option<&'static str> {
        match self.project_sub {
            ProjectSubView::Main => match self.project_row {
                0 => Some(BY_10),
                1 => Some(BY_NOTE),
                2 => Some(BY_16),
                _ => None,
            },
            ProjectSubView::ThemeView => match self.theme_editor.cursor {
                0 => Some("{D}:THEME"),
                1..=7 => Some("←→:FINE  ↑↓:COARSE"),
                _ => None,
            },
            ProjectSubView::RenderView => match self.render_cfg.cursor {
                0 => Some("{D}:MODE"),
                1 => Some(BY_8),
                _ => None,
            },
            ProjectSubView::Settings => self.settings_edit_help(),
            ProjectSubView::NameEdit | ProjectSubView::TimeStats => None,
        }
    }

    fn opt_help(&self, project: &Project) -> Option<String> {
        if self.selection.is_some() {
            return join(&[self.block_copy.then(|| "RELEASE:COPY".into()), some("{E}:CUT")]);
        }
        let go = match self.screen {
            Screen::Song => Some("↑↓:16 ROWS"),
            Screen::Chain => Some("←→:TRACK  ↑↓:SONG ROW"),
            Screen::Phrase => Some("←→:TRACK  ↑↓:PHRASE"),
            Screen::Table => Some("←→:TABLE  ↑↓:16 TABLES"),
            Screen::Instrument => {
                let inst = &project.instruments[self.inst_id as usize];
                Some(match (self.page(inst), inst.kind) {
                    (InstPage::File(_), InstrumentKind::None) => "←→:16 INSTS  ↑:MAIN",
                    (InstPage::File(_), _) => "←→:16 INSTS  ↑:MOD",
                    (InstPage::Main, InstrumentKind::None) => "←→:16 INSTS  ↓:FILE",
                    (InstPage::Mod(_), _) => "←→:16 INSTS  ↑:MAIN  ↓:FILE",
                    (InstPage::Osc(_) | InstPage::Loop(_), _) => "←→:16 INSTS  ↓:MAIN",
                    (InstPage::Main, InstrumentKind::Analog) => "←→:16 INSTS  ↑:OSCS  ↓:MOD",
                    (InstPage::Main, InstrumentKind::Sampler) => "←→:16 INSTS  ↑:LOOP  ↓:MOD",
                    (InstPage::Main, _) => "←→:16 INSTS  ↓:MOD",
                })
            }
            Screen::Lab if self.lab.row == LabRow::Start => Some("←→:SLICE  ↑↓:ZOOM"),
            Screen::Lab => Some("←→:SAMPLE  ↑↓:ZOOM"),
            Screen::Groove | Screen::Mixer | Screen::Project | Screen::Perform => None,
        };
        let clear = self.clear_label(project).map(|what| format!("{{E}}:{what}"));
        join(&[go.map(Into::into), clear])
    }

    /// What Opt and Edit together do to the value under the cursor.
    fn clear_label(&self, project: &Project) -> Option<&'static str> {
        match self.screen {
            Screen::Song => (!self.on_song_row()).then_some("CLEAR"),
            Screen::Phrase => {
                let row = &project.phrases[self.phrase_id as usize].rows[self.phrase_row];
                Some(match self.phrase_col {
                    0 if row.note == EMPTY_U8 => "NOTE OFF",
                    col @ 3..=8 if row.fx[(col - 3) / 2].is_empty() => "FXO 00",
                    _ => "CLEAR",
                })
            }
            Screen::Table => {
                let row = &project.tables[self.table_id as usize].rows[self.table_row];
                Some(match self.table_col {
                    col @ 2..=7 if row.fx[(col - 2) / 2].is_empty() => "FXO 00",
                    _ => "CLEAR",
                })
            }
            Screen::Chain => Some("CLEAR"),
            Screen::Instrument => {
                let inst = &project.instruments[self.inst_id as usize];
                match self.page(inst) {
                    InstPage::Mod(at) => Self::mod_clear_label(at),
                    InstPage::Osc(at) => Self::osc_clear_label(at),
                    InstPage::Loop(at) => (at > 0).then_some("RESET"),
                    InstPage::File(_) => None,
                    InstPage::Main => {
                        (self.inst_row == Self::inst_table_row(inst.kind)).then_some("NO TABLE")
                    }
                }
            }
            Screen::Lab => match self.lab.row {
                LabRow::Slices => Some("SLICES OFF"),
                LabRow::Offset | LabRow::Detect => None,
                _ if !self.lab_sliced(project) => None,
                LabRow::Slice | LabRow::Start => Some("REMOVE"),
                LabRow::Shape => Some("RESET ALL"),
                _ => Some("RESET"),
            },
            _ => None,
        }
    }

    fn lab_sliced(&self, project: &Project) -> bool {
        project.instruments[self.inst_id as usize].slices > 0
    }
}
