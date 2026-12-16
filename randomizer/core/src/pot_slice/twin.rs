//! Gold twins of shuffled breakables.
//!
//! A breakable's content is a field of its placement, and the game saves one bit for it, "broken",
//! which it clears for the whole area so the pot comes back with the same content. A shuffled
//! breakable therefore becomes three actors on the same spot:
//! - a gold twin (its own actor class with a recoloured texture) that always respawns,
//! - the shuffled item as a pickup that the scene logic creates once the twin is broken,
//! - the game's own actor, untouched, with its own content and its own refill.
//!
//! A saved flag per location decides what is placed: the twin and the pickup while it is off, the
//! game's actor once it is on. The scene logic sets the flag from the pickup's `Dead` output,
//! which is how the game itself notices that placed pickups were taken. The child and the adult
//! copy of a location read the same flag, so the item is given once.
//!
//! An item left behind is not lost: the twin is set up like the `_Respawn` pots of the game, which
//! save nothing when they break, so it is whole again on the next load until the flag is on.
//! The game's actor checks the flag lazily, so it does not appear on the spot where the item was
//! just taken. The twin and the pickup check it at once.

pub mod logic;
pub mod look;
pub mod pack;
pub mod place;
pub mod steer;
#[cfg(test)]
mod whole;

use std::collections::BTreeSet as BS;
use std::path::Path as P;

use crate::error::Res;
use crate::murmur::murmur3_32;
use crate::romfs::Romfs;
use crate::staging::Out;

pub const SUFFIX: &str = "_Gold";
pub const FLAG_HEAD: &str = "RandoBrk.";
pub const SEED: &str = "ootrr gold twin";
pub const HIVE: &str = "Obj_Kokiri_Beehive_A_01";
/// How far above the breakable's base its revealed pickup stands, in metres.
pub const LIFT: f32 = 0.5;
/// The middle of the floor of the Kakariko hole that holds every shuffled beehive: the plants and
/// the anchors of the hole all stand at this height, in each version of the village.
pub const HOLE: [f32; 3] = [-6.13, 83.188, 66.73];

/// A breakable class that can have a gold twin: its actor, the model it shows and the albedo
/// texture that is recoloured. The gold texture name is as long as the game's and ends the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    pub from: &'static str,
    pub project: &'static str,
    pub fmdb: &'static str,
    pub tex: &'static str,
    pub gold: &'static str,
}

const fn pot(from: &'static str, fmdb: &'static str, tex: &'static str, gold: &'static str) -> Kind {
    Kind { from, project: "Obj_Pot_A", fmdb, tex, gold }
}

pub const KINDS: [Kind; 13] = [
    pot("Obj_Pot_A_01", "Obj_Pot_A_01", "Rock_Pot_A_Alb", "Gold_Pot_A_Alb"),
    pot("Obj_Pot_A_02", "Obj_Pot_A_02", "Rock_Pot_A_02_Alb", "Gold_Pot_A_02_Alb"),
    pot("Obj_Pot_A_03", "Obj_Pot_A_03", "Rock_Pot_A_03_Alb", "Gold_Pot_A_03_Alb"),
    pot("Obj_Pot_A_04", "Obj_Pot_A_04", "Rock_Pot_A_04_Alb", "Gold_Pot_A_04_Alb"),
    pot("Obj_Pot_A_05", "Obj_Pot_A_05", "Rock_Pot_A_05_Alb", "Gold_Pot_A_05_Alb"),
    pot("Obj_Pot_A_06", "Obj_Pot_A_06", "Rock_Pot_A_06_Alb", "Gold_Pot_A_06_Alb"),
    pot("Obj_Pot_A_07", "Obj_Pot_A_07", "Rock_Pot_A_07_Alb", "Gold_Pot_A_07_Alb"),
    pot("Obj_Pot_A_08", "Obj_Pot_A_08", "Rock_Pot_A_08_Alb", "Gold_Pot_A_08_Alb"),
    Kind { from: "Obj_BrokenBox_A_01", project: "Obj_BrokenBox_A", fmdb: "Obj_BrokenBox_A_04", tex: "Obj_BrokenBox_A_04_Alb", gold: "Gld_BrokenBox_A_04_Alb" },
    Kind { from: "Obj_BrokenBox_A_03", project: "Obj_BrokenBox_A", fmdb: "Obj_BrokenBox_A_03", tex: "Stone_BrokenBox_A_Alb", gold: "Golds_BrokenBox_A_Alb" },
    Kind { from: "Obj_Kokiri_Beehive_A_01", project: "Obj_Kokiri_Beehive_A", fmdb: "Obj_Kokiri_Beehive_A_01", tex: "Obj_HidingHole_Beehive_A_Alb", gold: "Gld_HidingHole_Beehive_A_Alb" },
    Kind { from: "Obj_LiftRock_A_01", project: "Obj_Rock_A", fmdb: "Obj_LiftRock_A_01", tex: "MT_Rock_LiftRock_A_01_Alb", gold: "MT_Gold_LiftRock_A_01_Alb" },
    Kind { from: "Obj_Plant_Grass_A_01", project: "Obj_Plant_A", fmdb: "Obj_Plant_Grass_A_02", tex: "Plant_LiftGrass_A_02_Alb", gold: "Plant_GoldGrass_A_02_Alb" },
];

impl Kind {
    pub fn name(&self) -> String {
        format!("{}{SUFFIX}", self.from)
    }

    pub fn gold_project(&self) -> String {
        format!("{}{SUFFIX}", self.project)
    }
}

/// The twin class of an actor. A pot or grass that grows back on every visit gets the twin of its
/// plain class: the game's actor keeps growing back once the item is taken.
pub fn kind_of(gyaml: &str) -> Option<&'static Kind> {
    let g: &str = crate::pot_slice::data::plain(gyaml);
    KINDS.iter().find(|k| k.from == g)
}

/// The placement hash of the gold twin of the actor `h`. It depends on nothing but `h`, so the
/// tracker and the Archipelago client can watch the twin's saved row without the built files.
pub fn twin_hash(h: u64) -> u64 {
    let s: String = format!("{SEED} {h}");
    let b: &[u8] = s.as_bytes();
    let t: u64 = (u64::from(murmur3_32(b, 1)) << 32) | u64::from(murmur3_32(b, 2));
    if t == 0 { 1 } else { t }
}

/// The placement hash of the pickup the gold twin of `h` reveals. Like `twin_hash`, it depends on
/// nothing but `h`.
pub fn pick_hash(h: u64) -> u64 {
    let s: String = format!("{SEED} pickup {h}");
    let b: &[u8] = s.as_bytes();
    let t: u64 = (u64::from(murmur3_32(b, 1)) << 32) | u64::from(murmur3_32(b, 2));
    if t == 0 { 1 } else { t }
}

/// Where the pickup of a twin stands, given the base of the breakable. A beehive hangs out of
/// reach, so its pickup stands on the floor of the hole below, half way to the middle of the
/// hole, which keeps it clear of the walls.
pub fn seat(k: &Kind, base: [f32; 3]) -> [f32; 3] {
    if k.from == HIVE {
        return [(base[0] + HOLE[0]) / 2.0, HOLE[1] + LIFT, (base[2] + HOLE[2]) / 2.0];
    }
    [base[0], base[1] + LIFT, base[2]]
}

/// The saved flag of a location, named after the smallest hash of its copies so that every copy
/// agrees on it.
pub fn flag_of(hashes: impl Iterator<Item = u64>) -> Option<String> {
    hashes.min().map(|h| format!("{FLAG_HEAD}{h:016x}"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spot {
    pub loc: String,
    pub hash: u64,
    pub twin: u64,
    /// The pickup the twin reveals.
    pub pick: u64,
    pub file: String,
    pub flag: String,
    pub kind: &'static Kind,
}

#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub spots: Vec<Spot>,
    /// Hashes that keep the old behaviour: the game's actor holds the item and its row is made
    /// permanent, so it gives once and never returns.
    pub legacy: Vec<u64>,
    pub graphs: Vec<(String, Vec<u8>)>,
    /// Graphs of the scenes that get a copy with the twins of the breakables they steer. They are
    /// written late (`stage`), so that a copy keeps what the rest of the build changed.
    pub copies: Vec<steer::Copy>,
}

impl Plan {
    pub fn kinds(&self) -> Vec<&'static Kind> {
        KINDS.iter().filter(|k| self.spots.iter().any(|s| s.kind == *k)).collect()
    }

    /// The revealed pickups, whose rows are permanent. The twins have no row, as they always respawn.
    pub fn picks(&self) -> Vec<u64> {
        let v: BS<u64> = self.spots.iter().map(|s| s.pick).collect();
        v.into_iter().collect()
    }

    pub fn flags(&self) -> Vec<String> {
        let v: BS<&str> = self.spots.iter().map(|s| s.flag.as_str()).collect();
        v.into_iter().map(|s| s.to_string()).collect()
    }

    /// The locations with at least one gold twin.
    pub fn locs(&self) -> BS<String> {
        self.spots.iter().map(|s| s.loc.clone()).collect()
    }

    pub fn legacy_rows(&self) -> Vec<u64> {
        let v: BS<u64> = self.legacy.iter().copied().collect();
        v.into_iter().collect()
    }

    pub fn note(&self) -> Option<String> {
        if self.spots.is_empty() {
            return None;
        }
        Some(format!(
            "{} breakables got a gold twin ({} saved flags, {} logic groups): breaking it reveals the item, the gold twin returns until the item is taken, and after that the game's own actor is back with its own content. {} breakables keep the old behaviour and give once without returning.",
            self.spots.len(),
            self.flags().len(),
            self.graphs.len() + self.copies.len(),
            self.legacy_rows().len()
        ))
    }
}

/// The new files of the twins: models and textures, actor packs, their table rows and the logic
/// graphs. The scene files and the saved rows are edited by the seed build itself.
pub fn stage(rf: &mut Romfs, work: &P, outs: &mut Vec<Out>, plan: &Plan) -> Res<()> {
    let kinds: Vec<&'static Kind> = plan.kinds();
    if kinds.is_empty() {
        return Ok(());
    }
    look::stage(rf, outs, &kinds)?;
    pack::stage(rf, work, outs, &kinds)?;
    for (path, bytes) in &plan.graphs {
        outs.push(Out { path: path.clone(), old: 0, new: bytes.len(), z: bytes.clone() });
    }
    for c in &plan.copies {
        let local: std::path::PathBuf = c.from.split('/').fold(work.to_path_buf(), |a, s| a.join(s));
        let raw: Vec<u8> = if local.is_file() { std::fs::read(&local)? } else { rf.read(&c.from)? };
        let z: Vec<u8> = steer::build(&raw, &c.twins)?;
        outs.push(Out { path: c.path.clone(), old: 0, new: z.len(), z });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gold_texture_names_keep_their_length_and_their_end() {
        let mut seen: BS<&str> = BS::new();
        for k in &KINDS {
            assert_eq!(k.tex.len(), k.gold.len(), "{}", k.from);
            assert_eq!(k.tex[k.tex.len() - 4..], k.gold[k.gold.len() - 4..], "{}", k.from);
            assert_ne!(k.tex, k.gold);
            assert!(seen.insert(k.gold), "{} is used twice", k.gold);
            assert!(seen.insert(k.from));
            assert_eq!(kind_of(k.from), Some(k));
            assert!(kind_of(&k.name()).is_none());
        }
    }

    #[test]
    fn a_twin_hash_follows_only_the_actor_and_a_flag_only_the_smallest_copy() {
        assert_eq!(twin_hash(7), twin_hash(7));
        assert_ne!(twin_hash(7), twin_hash(8));
        assert_ne!(twin_hash(7), 7);
        assert!(pick_hash(7) != twin_hash(7) && pick_hash(7) != pick_hash(8));
        assert_eq!(seat(kind_of("Obj_Pot_A_01").unwrap(), [1.0, 2.0, 3.0]), [1.0, 2.0 + LIFT, 3.0]);
        let h: [f32; 3] = seat(kind_of(HIVE).unwrap(), [HOLE[0] + 2.0, HOLE[1] + 5.0, HOLE[2] - 4.0]);
        assert!((h[0] - HOLE[0] - 1.0).abs() < 1e-3 && h[1] == HOLE[1] + LIFT && (h[2] - HOLE[2] + 2.0).abs() < 1e-3, "{h:?}");
        assert_eq!(flag_of([9u64, 3, 5].into_iter()), flag_of([3u64, 9].into_iter()));
        assert_eq!(flag_of([255u64].into_iter()).as_deref(), Some("RandoBrk.00000000000000ff"));
        assert_eq!(flag_of(std::iter::empty()), None);
        let p: Plan = Plan::default();
        assert!(p.note().is_none() && p.kinds().is_empty());
    }
}
