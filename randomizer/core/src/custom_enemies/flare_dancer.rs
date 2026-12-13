use std::collections::HashMap as Map;

use crate::byml::{Byml, Node as Nd};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::difficulty::ambush::{self as am, vec3 as v3};
use crate::difficulty::extras::{fresh, gyaml as gy, pos, tally};
use crate::enemy_rando::plan::{Add, Pick};
use crate::enemy_rando::swap_plando::Entry as En;
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::placement::hash_of as hof;
use crate::rng::Rng;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::Entry;
use crate::staging::Out;
use crate::zs;

pub const BASE: &str = "Enemy_MiddleBoss_FlareDancer";
pub const CLASS: &str = "Enemy_C_FlareDancer";
pub const KIND: &str = CLASS;
pub const ANCHOR: &str = "DestinationAnchor";
pub const AVOID_ANCHOR: &str = "AvoidTargetAnchor";
pub const FIRST_JUMP: &str = "FirstJumpTargetPos";

const EXT: &str = ".bcett.byml.zs";
const BANC: &str = "Banc/";

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn build(base: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(E::Msg(format!("enemy fix flare dancer: the {from} pack already holds files named {class}")));
    }
    let mut es: Vec<Entry> = base.to_vec();
    es.push(Entry { name: pk::actor_file(class), data: pk::actor_param(from)? });
    Ok(es)
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    pk::stage_with(rf, have, rst, &[CLASS], base_of, build)
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    pk::write_with(rf, pack, rst, classes, base_of, build)
}

fn ref_link(src: u64, dst: u64) -> Nd {
    let mut lk: Nd = Nd::Map(Vec::new());
    lk.set("Dst", Nd::U64(dst));
    lk.set("Gyaml", Nd::Str("Reference".to_string()));
    lk.set("Name", Nd::Str("Reference".to_string()));
    lk.set("Src", Nd::U64(src));
    lk
}

fn anchor_node(name: &str, hash: u64, at: [f32; 3], rot: [f32; 3]) -> Nd {
    let mut n: Nd = am::actor(ANCHOR, hash, at, rot);
    n.set("Name", Nd::Str(name.to_string()));
    n
}

fn patch_banc(rf: &mut Romfs, o: &mut Out) -> Res<bool> {
    let id: Option<u32> = dict_id(&o.z);
    let raw_bytes: Vec<u8> = rf.zs.decompress(&o.z)?;
    let mut y: Byml = Byml::parse(&raw_bytes)?;
    let mut seen: Map<u64, u32> = Map::new();
    tally(&y.root, &mut seen);
    let mut rng: Rng = Rng::from_text(&format!("flare-dancer-anchors:{}", o.path));
    let mut added: Vec<Nd> = Vec::new();
    let list: &mut Vec<Nd> = y.root.get_mut("Actors").and_then(|v: &mut Nd| v.as_arr_mut()).ok_or(E::Format("enemy fix flare dancer: banc missing Actors"))?;
    for a in list.iter_mut() {
        if gy(a) != KIND || a.get("Links").is_some() {
            continue;
        }
        let h: u64 = hof(a).ok_or(E::Format("enemy fix flare dancer: placed actor missing Hash"))?;
        let at: [f32; 3] = pos(a).ok_or(E::Format("enemy fix flare dancer: placed actor missing Translate"))?;
        let rot: [f32; 3] = v3(a, "Rotate").unwrap_or([0.0; 3]);
        let ah: u64 = fresh(&mut seen, &mut rng);
        let jh: u64 = fresh(&mut seen, &mut rng);
        a.set("Links", Nd::Arr(vec![ref_link(h, ah), ref_link(h, jh)]));
        added.push(anchor_node(AVOID_ANCHOR, ah, at, rot));
        added.push(anchor_node(FIRST_JUMP, jh, at, rot));
    }
    if added.is_empty() {
        return Ok(false);
    }
    list.extend(added);
    let next: Vec<u8> = y.write()?;
    *o = Out { path: o.path.clone(), old: o.old, new: next.len(), z: zs::compress_raw(&next, id)? };
    Ok(true)
}

fn attach_banc(rf: &mut Romfs, active: bool, outs: &mut Vec<Out>) -> Res<()> {
    if !active {
        return Ok(());
    }
    for o in outs.iter_mut() {
        if o.path.starts_with(BANC) && o.path.ends_with(EXT) {
            patch_banc(rf, o)?;
        }
    }
    Ok(())
}

pub fn attach_banc_forced(rf: &mut Romfs, picks: &[Pick], forced: &[En], outs: &mut Vec<Out>) -> Res<()> {
    let active: bool = picks.iter().any(|p: &Pick| p.to == KIND) || forced.iter().any(|e: &En| e.kind == KIND);
    attach_banc(rf, active, outs)
}

pub fn attach_banc_extras(rf: &mut Romfs, adds: &[&Add], outs: &mut Vec<Out>) -> Res<()> {
    let active: bool = adds.iter().any(|a: &&Add| a.kind == KIND);
    attach_banc(rf, active, outs)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::ainb::{audit, Ainb};
    use crate::enemy_rando::data::{self as ed, Placement, Scope, Source as Src};
    use crate::enemy_rando::write as ew;

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn dump() -> Option<PB> {
        let s: String = std::env::var("OOTRR_ROMFS").ok()?;
        let p: PB = PB::from(s);
        p.is_dir().then_some(p)
    }

    #[test]
    fn flare_dancer_pack_audits_stages_and_synthesizes_anchors() {
        let Some(root) = dump() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let rst: Rst = crate::rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &rst).unwrap();
        let po: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).unwrap();
        let es: Vec<Entry> = crate::sarc::parse(&rf.zs.decompress(&po.z).unwrap()).unwrap();
        let mut ainbs: usize = 0;
        for e in es.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            let errs: Vec<String> = audit(&a);
            assert!(errs.is_empty(), "{}: {errs:?}", e.name);
            ainbs += 1;
        }
        assert!(ainbs >= 10);
        assert!(es.iter().any(|e| e.name == pk::actor_file(CLASS)));

        let d: &ed::Data = ed::data().unwrap();
        let from: &Placement = d.placements.iter().find(|p: &&Placement| p.scope == Scope::Enemy && p.source == Src::Vanilla && p.kind == "Enemy_Keese" && p.can_be_swapped).unwrap();
        let pki: Pick = Pick { id: from.id.clone(), map: from.map.clone(), hash: from.hash.unwrap(), from: from.kind.clone(), to: KIND.to_string() };
        let w: ew::Written = ew::write(&mut rf, &none, &[pki]).unwrap();
        let banc: &Out = w.outs.iter().find(|o: &&Out| o.path.ends_with(EXT)).unwrap();
        let by: Byml = Byml::parse(&rf.zs.decompress(&banc.z).unwrap()).unwrap();
        let actors: &[Nd] = by.root.get("Actors").unwrap().as_arr().unwrap();
        let placed_actor: &Nd = actors.iter().find(|a: &&Nd| hof(a) == from.hash && gy(a) == KIND).unwrap();
        let links: &[Nd] = placed_actor.get("Links").unwrap().as_arr().unwrap();
        assert_eq!(links.len(), 2);
        let dsts: Vec<u64> = links.iter().map(|l: &Nd| l.get("Dst").and_then(|v: &Nd| match v { Nd::U64(x) => Some(*x), _ => None }).unwrap()).collect();
        assert!(actors.iter().any(|a: &Nd| hof(a) == Some(dsts[0]) && gy(a) == ANCHOR && a.get("Name").and_then(|v: &Nd| v.as_str()) == Some(AVOID_ANCHOR)));
        assert!(actors.iter().any(|a: &Nd| hof(a) == Some(dsts[1]) && gy(a) == ANCHOR && a.get("Name").and_then(|v: &Nd| v.as_str()) == Some(FIRST_JUMP)));
        assert_eq!(placed(&mut rf, &w.outs).unwrap(), vec![CLASS]);
    }
}
