//! Reading songs from other trackers. A parser per format gives a common `Module`, and `convert`
//! turns that into a DomTracker song.

pub mod convert;
pub mod module;
mod protracker;

use std::fmt;

pub use module::Module;

/// Why a file can't be imported, worded for the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    NotAModule,
    CutShort,
    Damaged(&'static str),
    /// Everything the song has too much of.
    TooBig(Vec<Excess>),
}

/// Something a song needs more of than DomTracker has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Excess {
    pub what: &'static str,
    pub needed: usize,
    pub limit: usize,
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImportError::NotAModule => write!(f, "NOT A MOD FILE"),
            ImportError::CutShort => write!(f, "PART OF THIS FILE IS MISSING"),
            ImportError::Damaged(what) => write!(f, "THIS FILE IS DAMAGED: {what}"),
            ImportError::TooBig(all) => {
                for (i, e) in all.iter().enumerate() {
                    let sep = if i > 0 { ", " } else { "" };
                    write!(f, "{sep}USES {} {}, MAX IS {}", e.needed, e.what, e.limit)?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for ImportError {}

/// Reads a module, telling its format from its contents.
pub fn read(bytes: &[u8]) -> Result<Module, ImportError> {
    protracker::read(bytes)
}
