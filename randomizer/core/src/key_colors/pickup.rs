use std::fs;
use std::path::{Path as P, PathBuf as PB};

use super::actor::{info, tint_named, wear};
use super::{painted, Colors};
use crate::byml::Byml;
use crate::dungeon_packs::{Kind, Pack};
use crate::error::{Error as E, Res};
use crate::pickup_pack::closure::actor_file;
use crate::pickup_pack::rows::ACTOR_INFO;
use crate::pickup_pack::{pack_of, sizes};
use crate::romfs::Romfs;
use crate::rsizetable::{Rst, TABLE_PATH};
use crate::sarc::{self, Entry};
use crate::slice::key_spots::DUNGEON_PREFIX;
use crate::staging::MARGIN;
use crate::zs;

pub fn key_of(pickup: &str) -> Option<Pack> {
    [Kind::Small, Kind::Boss].into_iter().flat_map(painted).map(|(p, _)| p).find(|p| {
        let kit: String = format!("{DUNGEON_PREFIX}{}_{}", p.kind.tag(), p.dungeon);
        pickup == p.name() || pickup == kit
    })
}

pub fn wanted(c: Colors, packs: &[(String, String)]) -> Vec<(String, Pack)> {
    packs.iter().filter_map(|(name, pick)| key_of(pick).filter(|p| c.shown(*p)).map(|p| (name.clone(), p))).collect()
}

pub fn paint(rf: &mut Romfs, base: &P, c: Colors, packs: &[(String, Pack)]) -> Res<()> {
    let mut worn: Vec<(String, Pack, String)> = Vec::new();
    for (name, p) in packs {
        worn.push((name.clone(), *p, c.item(*p).ok_or_else(|| E::Msg(format!("key colours: {} has no colour", p.name())))?));
    }
    paint_as(rf, base, &worn)
}

pub fn paint_as(rf: &mut Romfs, base: &P, packs: &[(String, Pack, String)]) -> Res<()> {
    if packs.is_empty() {
        return Ok(());
    }
    let (tp, ap): (PB, PB) = (base.join(TABLE_PATH), base.join(ACTOR_INFO));
    let mut rst: Rst = Rst::parse(&rf.zs.decompress(&fs::read(&tp)?)?)?;
    let az: Vec<u8> = fs::read(&ap)?;
    let mut y: Byml = Byml::parse(&rf.zs.decompress(&az)?)?;
    for (name, p, project) in packs {
        let path: String = pack_of(name);
        let z: Vec<u8> = fs::read(base.join(&path))?;
        let mut es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&z)?)?;
        let file: String = actor_file(name);
        let size = |es: &[Entry]| sarc::get(es, &file).map_or(0, |e| e.data.len() as u64);
        let old: u64 = size(&es);
        wear(&mut es, name, p.kind, &info(rf, *p, project)?)?;
        let new: u64 = size(&es);
        if new > old {
            rst.grow(&file, old, new, MARGIN)?;
        }
        let raw: Vec<u8> = sarc::write(&es)?;
        rst.set_size(&path, sizes::pack_size(raw.len())?)?;
        fs::write(base.join(&path), zs::compress_raw(&raw, zs::dict_of(&z))?)?;
        tint_named(&mut y, name, p.kind, project)?;
    }
    fs::write(&ap, zs::compress_raw(&y.write()?, zs::dict_of(&az))?)?;
    fs::write(&tp, rst.to_zs()?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_pickup_is_recognised_by_its_pick() {
        for kind in [Kind::Small, Kind::Boss] {
            for (p, _) in painted(kind) {
                assert_eq!(key_of(&p.name()), Some(p));
                assert_eq!(key_of(&format!("Obj_OOTRR_{}_{}", kind.tag(), p.dungeon)), Some(p));
            }
        }
        for n in ["Obj_Map_FireTemple", "Obj_OOTRR_Compass_FireTemple", "Obj_Hookshot", "Obj_SmallKey_IceCavern", "Obj_BossKey_BottomOfTheWell"] {
            assert_eq!(key_of(n), None, "{n}");
        }
    }

    #[test]
    fn a_kit_is_painted_under_its_own_name_and_only_when_its_kind_is_on() {
        let packs: Vec<(String, String)> = [
            ("Obj_OOTRR_SmallKey_FireTemple_GH", "Obj_OOTRR_SmallKey_FireTemple"),
            ("Obj_BossKey_WaterTemple", "Obj_BossKey_WaterTemple"),
            ("Obj_Hammer", "Obj_Hammer"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        let fire: Pack = Pack { kind: Kind::Small, dungeon: "FireTemple" };
        let water: Pack = Pack { kind: Kind::Boss, dungeon: "WaterTemple" };
        assert_eq!(wanted(Colors { small: true, boss: true, rings: 0 }, &packs), [("Obj_OOTRR_SmallKey_FireTemple_GH".to_string(), fire), ("Obj_BossKey_WaterTemple".to_string(), water)]);
        assert_eq!(wanted(Colors { small: true, boss: false, rings: 0 }, &packs), [("Obj_OOTRR_SmallKey_FireTemple_GH".to_string(), fire)]);
        assert!(wanted(Colors::default(), &packs).is_empty());
    }
}
