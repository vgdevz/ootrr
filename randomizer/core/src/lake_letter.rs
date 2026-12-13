//! The Lake Hylia bottle spot ("LH Ruto's Letter") stays until the child takes it.
//!
//! The spot's logic module (HyruleField_LakeHylia_Child_Prefab_9e98) deletes its actor
//! (Obj_Bottle_Letter_e0d5) once `Get_StoneOfWater_GetRutoLetter` is true. The game sets that flag
//! in Get_StoneOfWater:StoneOfWater_GetRutoletter, which the item get flows (Dm_SY_Get and
//! Dm_SY_Get_WithoutPlayer) run for Ruto's Letter wherever it is found. With the letter shuffled,
//! finding it anywhere else deleted whatever item the lake spot held, unseen.
//!
//! When the spot holds anything but Ruto's Letter, the actor is never deleted by that flag: the
//! placed pickup has its own saved row (pickups::NEW_ROWS), so it goes once taken. When the spot
//! holds Ruto's Letter itself, the game's rule stays (the letter's own get sets the flag, and the
//! vanilla actor keeps no row of its own).

use std::path::PathBuf as PB;

use crate::ainb::Ainb;
use crate::error::{Error, Res};
use crate::romfs::Romfs;
use crate::settings::seed::SeedFile;
use crate::staging::Out;

pub const LOC: &str = "LH Ruto's Letter";
pub const LETTER: &str = "Rutos Letter";
pub const MODULE: &str = "Logic/HyruleField_LakeHylia_Child_Prefab_9e98.logic.module.ainb";
pub const SPOT: &str = "Obj_Bottle_Letter_e0d5";
pub const SPOT_NODE: &str = "ActorLogicSimpleActor";
pub const FLAG: &str = "Get_StoneOfWater_GetRutoLetter";
const DELETE: &str = "Logic_Delete";

/// True when the spot is shuffled and holds something other than Ruto's Letter.
pub fn needed(seed: &SeedFile) -> bool {
    seed.placements.get(LOC).is_some_and(|i| i != LETTER)
}

fn spot(a: &Ainb) -> Res<usize> {
    let hits: Vec<usize> = a.find_els(SPOT_NODE).into_iter().filter(|&i| a.prop_str(i, "InstanceName") == Some(SPOT)).collect();
    match hits.as_slice() {
        [i] => Ok(*i),
        _ => Err(Error::Msg(format!("lake letter: expected one {SPOT} in {MODULE}, found {}, the game files differ", hits.len()))),
    }
}

/// The spot's actor is no longer deleted by the letter flag.
pub fn patch(a: &mut Ainb) -> Res<()> {
    let i: usize = spot(a)?;
    let g: usize = a.find_in(i, crate::gerudo_card::BOOL, DELETE).ok_or(Error::Format("lake letter: the spot has no delete input"))?;
    let x = a.input(crate::gerudo_card::BOOL, g).ok_or(Error::Format("lake letter: the spot has no delete input"))?;
    let reads: bool = x.src >= 0 && a.el_name(x.src as usize) == crate::gerudo_card::GET_BOOL && a.in_str(x.src as usize, "GameDataNameBool") == Some(FLAG);
    if !reads {
        return Err(Error::Format("lake letter: the spot is no longer deleted by the letter flag, the game files differ or the edit already ran"));
    }
    a.force_bool(i, DELETE, false)?;
    Ok(())
}

pub fn module_bytes(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    patch(&mut a)?;
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || !crate::ainb::audit(&back).is_empty() {
        return Err(Error::Format("lake letter: the patched module does not read back"));
    }
    Ok(out)
}

pub fn stage(rf: &mut Romfs, more: &mut Vec<Out>, work: &PB, seed: &SeedFile) -> Res<()> {
    if !needed(seed) {
        return Ok(());
    }
    crate::staging::edit_staged(rf, more, work, MODULE, false, module_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spot_is_no_longer_deleted_by_the_letter_flag() {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return;
        }
        let rf: Romfs = Romfs::open(&p).unwrap();
        let raw: Vec<u8> = rf.read(MODULE).unwrap();
        let out: Vec<u8> = module_bytes(&raw).unwrap();
        let a: Ainb = Ainb::parse(&out).unwrap();
        let i: usize = spot(&a).unwrap();
        let x = a.input(crate::gerudo_card::BOOL, a.find_in(i, crate::gerudo_card::BOOL, DELETE).unwrap()).unwrap();
        assert_eq!(x.src, -1);
        assert_eq!(&x.val[..4], &0u32.to_le_bytes());
        assert!(module_bytes(&out).is_err(), "the edit ran twice");
    }
}
