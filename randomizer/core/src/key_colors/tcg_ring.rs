use std::path::Path as P;

use super::actor::{info, tint_named, wear};
use super::look::{attached, model_file, SMALL_MODEL};
use super::{ring, Colors};
use crate::byml::Byml;
use crate::dungeon_packs::{Kind, Pack};
use crate::error::Res;
use crate::flow_locations::dict_id;
use crate::gift_keys::{SMALL_KEY_ITEM, SMALL_KEY_SHOWN};
use crate::pickup_pack::rows::ACTOR_INFO;
use crate::pickup_pack::write::start;
use crate::pickup_pack::{pack_of, PACK_DICT};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::staging::{edit_staged, Out};
use crate::zs;

pub const PROJECT: &str = "Item_KeyRing_Market";
pub const NOTE: &str = "Keyrings: the Treasure Chest Game ring looks like a single key at chests and characters in this seed, because a dungeon Small Key is handed over with the same look.";

pub fn pack() -> Pack {
    Pack { kind: Kind::Small, dungeon: crate::slice::tcg_keys::PACK_TAG }
}

pub fn files(rf: &mut Romfs, outs: &mut Vec<Out>) -> Res<()> {
    let mz: Vec<u8> = rf.read(&model_file(SMALL_MODEL, SMALL_MODEL))?;
    let r: ring::Ring = ring::model(&rf.zs.decompress(&mz)?)?;
    outs.push(Out { path: model_file(PROJECT, SMALL_MODEL), old: 0, new: r.bytes.len(), z: zs::compress_raw(&r.bytes, zs::dict_of(&mz))? });
    let az: Vec<u8> = rf.read(&attached(SMALL_MODEL))?;
    let n: usize = rf.zs.decompress(&az)?.len();
    outs.push(Out { path: attached(PROJECT), old: 0, new: n, z: az });
    Ok(())
}

pub fn shared(d: &Data, seed: &SeedFile, c: Colors) -> bool {
    seed.placements.iter().any(|(loc, item)| {
        let key: bool = d.item(item).is_some_and(|i| i.actor.as_deref() == Some(SMALL_KEY_ITEM));
        let plain: bool = key && !crate::dungeon_packs::of(d, item).is_some_and(|p| c.item(p).is_some());
        plain && (crate::gift_keys::spot(d, loc) || d.flow.by_name(loc).is_some())
    })
}

pub fn wear_actor(rf: &mut Romfs, work: &P, outs: &mut Vec<Out>) -> Res<()> {
    let path: String = pack_of(SMALL_KEY_SHOWN);
    let id: u32 = dict_id(&rf.read(&path)?).unwrap_or(PACK_DICT);
    let first: Vec<u8> = start(rf, Some(&work.to_path_buf()), &path)?;
    let mut es: Vec<Entry> = sarc::parse(&first)?;
    wear(&mut es, SMALL_KEY_SHOWN, Kind::Small, &info(rf, pack(), PROJECT)?)?;
    let raw: Vec<u8> = sarc::write(&es)?;
    outs.push(Out { path, old: first.len(), new: raw.len(), z: zs::compress_raw(&raw, Some(id))? });
    edit_staged(rf, outs, work, ACTOR_INFO, true, |b: &[u8]| {
        let mut y: Byml = Byml::parse(b)?;
        tint_named(&mut y, SMALL_KEY_SHOWN, Kind::Small, PROJECT)?;
        y.write()
    })
}
