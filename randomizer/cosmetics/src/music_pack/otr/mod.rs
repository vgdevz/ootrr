//! Songs from Ship of Harkinian music packs (.otr, and .o2r zips). A pack holds N64 sequences,
//! not audio: each is played here by an N64 audio engine model, with the instruments of the
//! player's own Ocarina of Time N64 ROM (NTSC 1.0), and the result is encoded like a WAV song.
//!
//! Ported from ootrando/ootrr PR #151 by Dean Rather (pack.rs, inflate.rs, n64rom.rs,
//! n64seq.rs, n64voice.rs, n64render.rs there; see NOTICE).

pub mod archive;
mod inflate;
pub mod render;
pub mod rom;
mod seq;
mod voice;

use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::path::Path as P;
use std::sync::Arc;

use crate::error::{Error as E, Res};
pub use archive::Tune;
use rom::{Rom, Sample};
use seq::Fonts;

/// The rate the engine model renders at.
pub const RATE: usize = render::RATE;

/// A ROM's instruments, read once for the tunes that need them.
pub struct Band {
    rom: Rom,
    fonts: Fonts,
    cache: BM<(usize, usize), Arc<Sample>>,
    missing: BS<u8>,
}

impl Band {
    pub fn open(rom: &P) -> Res<Band> {
        Ok(Band { rom: Rom::open(rom)?, fonts: Fonts::new(), cache: BM::new(), missing: BS::new() })
    }

    /// Reads the instrument sets `tunes` use; false for a tune whose sets the ROM lacks.
    pub fn load(&mut self, tune: &Tune) -> bool {
        for f in &tune.fonts {
            if self.fonts.contains_key(f) || self.missing.contains(f) {
                continue;
            }
            match self.rom.font(usize::from(*f), &mut self.cache) {
                Ok(font) => {
                    self.fonts.insert(*f, Arc::new(font));
                }
                Err(_) => {
                    self.missing.insert(*f);
                }
            }
        }
        tune.fonts.iter().all(|f| self.fonts.contains_key(f))
    }

    /// Plays a tune whose sets are loaded: left and right channels at `RATE` (-1..1), and the
    /// sample its loop starts at (none for a fanfare or a tune that does not repeat).
    pub fn play(&self, tune: &Tune) -> Res<(Vec<Vec<f32>>, Option<usize>)> {
        if !tune.fonts.iter().all(|f| self.fonts.contains_key(f)) {
            return Err(E::Format("the N64 ROM lacks an instrument set it uses"));
        }
        let take: render::Take = render::render(&tune.data, &tune.fonts, &self.fonts, &self.rom.tables, tune.fanfare);
        let ch: Vec<Vec<f32>> = (0..2).map(|s| take.audio.iter().map(|f| f[s] / 32768.0).collect()).collect();
        Ok((ch, take.repeat.map(|r| r.0)))
    }
}

/// Whether a file is a music pack, by its extension.
pub fn is_pack(name: &str) -> bool {
    let n: String = name.to_ascii_lowercase();
    n.ends_with(".otr") || n.ends_with(".o2r")
}
