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

pub const BASE: &str = "Enemy_MiddleBoss_Lizalfos";
pub const CLASS: &str = "Enemy_C_MiddleBossLizalfos";
pub const KIND: &str = CLASS;
pub const ANCHOR: &str = "DestinationAnchor";
pub const SCAFFOLD: &str = "Scaffold";
pub const RING_RADIUS: f32 = 2.0;

const BSA_SRC: &str = "Component/BSAParam/Enemy_MiddleBoss_Lizalfos.game__component__BSAParam.bgyml";
const BSA_DST: &str = "Component/BSAParam/Enemy_C_MiddleBossLizalfos.game__component__BSAParam.bgyml";
const BSA_REF: &str = "BSARef";
const BRAIN_KEY: &str = "BrainAinPath";
const OLD_BRAIN: &str = "Work/AI/Root/Enemy_MiddleBoss_Lizalfos.brain.root.ain";
const NEW_BRAIN: &str = "Work/AI/Root/Enemy_Lizalfos.brain.root.ain";
const EXT: &str = ".bcett.byml.zs";
const BANC: &str = "Banc/";
const OFFSETS: [[f32; 2]; 5] = [
    [0.0, 0.0],
    [RING_RADIUS, 0.0],
    [-RING_RADIUS, 0.0],
    [0.0, RING_RADIUS],
    [0.0, -RING_RADIUS],
];

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

fn patch_bsa(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    if y.root.get(BRAIN_KEY).and_then(Nd::as_str) != Some(OLD_BRAIN) {
        return Err(E::Format("enemy fix middle boss lizalfos: BSAParam BrainAinPath does not match vanilla"));
    }
    y.root.set(BRAIN_KEY, Nd::Str(NEW_BRAIN.to_string()));
    y.write()
}

pub fn build(base: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(E::Msg(format!("enemy fix middle boss lizalfos: the {from} pack already holds files named {class}")));
    }
    let bsa: &Entry = crate::sarc::get(base, BSA_SRC).ok_or(E::Format("enemy fix middle boss lizalfos: pack missing BSAParam"))?;
    let mut es: Vec<Entry> = base.to_vec();
    es.push(Entry { name: BSA_DST.to_string(), data: patch_bsa(&bsa.data)? });
    es.push(Entry { name: pk::actor_file(class), data: pk::actor_param_with(from, &[(BSA_REF, format!("?{BSA_DST}"))])? });
    Ok(es)
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    let mut m: Made = pk::stage_with(rf, have, rst, &[CLASS], base_of, build)?;
    pk::size_new(rf, have, rst, &mut m, BASE, CLASS, &[BSA_DST])?;
    Ok(m)
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    pk::write_with(rf, pack, rst, classes, base_of, build)
}

fn scaffold_link(src: u64, dst: u64) -> Nd {
    let mut lk: Nd = Nd::Map(Vec::new());
    lk.set("Dst", Nd::U64(dst));
    lk.set("Gyaml", Nd::Str(SCAFFOLD.to_string()));
    lk.set("Name", Nd::Str(SCAFFOLD.to_string()));
    lk.set("Src", Nd::U64(src));
    lk
}

fn patch_banc(rf: &mut Romfs, o: &mut Out) -> Res<bool> {
    let id: Option<u32> = dict_id(&o.z);
    let raw_bytes: Vec<u8> = rf.zs.decompress(&o.z)?;
    let mut y: Byml = Byml::parse(&raw_bytes)?;
    let mut seen: Map<u64, u32> = Map::new();
    tally(&y.root, &mut seen);
    let mut rng: Rng = Rng::from_text(&format!("middle-boss-lizalfos-scaffolds:{}", o.path));
    let mut added: Vec<Nd> = Vec::new();
    let list: &mut Vec<Nd> = y.root.get_mut("Actors").and_then(|v: &mut Nd| v.as_arr_mut()).ok_or(E::Format("enemy fix middle boss lizalfos: banc missing Actors"))?;
    for a in list.iter_mut() {
        if gy(a) != KIND || a.get("Links").is_some() {
            continue;
        }
        let h: u64 = hof(a).ok_or(E::Format("enemy fix middle boss lizalfos: placed actor missing Hash"))?;
        let at: [f32; 3] = pos(a).ok_or(E::Format("enemy fix middle boss lizalfos: placed actor missing Translate"))?;
        let rot: [f32; 3] = v3(a, "Rotate").unwrap_or([0.0; 3]);
        let mut links: Vec<Nd> = Vec::with_capacity(OFFSETS.len());
        for [dx, dz] in OFFSETS {
            let sh: u64 = fresh(&mut seen, &mut rng);
            let p: [f32; 3] = [at[0] + dx, at[1], at[2] + dz];
            links.push(scaffold_link(h, sh));
            added.push(am::actor(ANCHOR, sh, p, rot));
        }
        a.set("Links", Nd::Arr(links));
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
    fn middle_boss_lizalfos_pack_audits_stages_and_synthesizes_scaffolds() {
        let Some(root) = dump() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut rst: Rst = crate::rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &rst).unwrap();
        assert!(m.grown.is_empty(), "unexpected grown vanilla files: {:?}", m.grown);
        let po: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).unwrap();
        let es: Vec<Entry> = crate::sarc::parse(&rf.zs.decompress(&po.z).unwrap()).unwrap();
        let orig: Vec<Entry> = crate::sarc::parse(&rf.read_zs(&pk::pack_of(BASE)).unwrap()).unwrap();
        for b in &orig {
            let got: &Entry = es.iter().find(|e| e.name == b.name).unwrap();
            assert_eq!(got.data, b.data, "{CLASS} mutated vanilla path {}", b.name);
        }
        assert!(m.sizes.iter().any(|(k, _)| k == BSA_DST));
        assert!(pk::sized(&mut rf, &mut rst, &m).unwrap() >= m.sizes.len());
        assert!(rst.get(BSA_DST).is_some());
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
        assert!(placed_actor.get("Dynamic").and_then(|v: &Nd| v.get("IsIntendedForEventAppear")).is_none());
        let links: &[Nd] = placed_actor.get("Links").unwrap().as_arr().unwrap();
        assert_eq!(links.len(), 5);
        for lk in links {
            assert_eq!(lk.get("Gyaml").and_then(|v: &Nd| v.as_str()), Some(SCAFFOLD));
            assert_eq!(lk.get("Name").and_then(|v: &Nd| v.as_str()), Some(SCAFFOLD));
            let dst: u64 = lk.get("Dst").and_then(|v: &Nd| match v { Nd::U64(x) => Some(*x), _ => None }).unwrap();
            assert!(actors.iter().any(|a: &Nd| hof(a) == Some(dst) && gy(a) == ANCHOR));
        }
        assert_eq!(placed(&mut rf, &w.outs).unwrap(), vec![CLASS]);
    }
}
