use std::fs;
use std::path::PathBuf as PB;

use crate::ainb::{audit, Ainb};
use crate::byml::{Byml, Node};
use crate::custom_enemies::leevers::{sized, Made};
use crate::custom_enemies::tektites;
use crate::error::{Error as E, Res};
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::sarc::Entry;
use crate::staging::Out;

pub const BASE: &str = "Enemy_MiddleBoss_DarkLink";
pub const CLASS: &str = "Enemy_C_DarkLink";
pub const BRAIN: &str = "AI/Enemy_MiddleBoss_DarkLink.brain.root.ainb";
pub const MODULE: &str = "Common.MinimumPerceptionSetTarget.module";
pub const SYSTEM: &str = "IsCheckTargetBySystem";
pub const REF: &str = "PerceptionReceiverRef";
pub const FORCE: &str = "IsForceSystemRange";
pub const FORCE_RANGE: &str = "ForceSystemRange";
pub const SIGHT: &str = "SightParam";
pub const SIGHT_RANGE: &str = "DiscoverHorizontalRange";
pub const SIGHT_ANGLE: &str = "DiscoverAngle";
pub const RANGE: f32 = 30.0;
pub const ANGLE: f32 = 45.0;
pub const WAS_FORCE_RANGE: f32 = 25.0;
pub const WAS_SIGHT_RANGE: f32 = 6.0;
pub const WAS_SIGHT_ANGLE: f32 = -1.0;
pub const BOOL: usize = 1;
pub const BOOL_PROP: usize = 12;

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn beside_original(map: &str) -> Res<bool> {
    Ok(crate::enemy_rando::data::data()?.placements.iter().any(|p| p.kind == BASE && map.starts_with(p.map.as_str())))
}

pub fn perception_file(name: &str) -> String {
    format!("Component/PerceptionReceiverParam/{name}.game__component__PerceptionReceiverParam.bgyml")
}

pub fn sources() -> Vec<String> {
    vec![tektites::pack_of(BASE)]
}

fn get<'a>(es: &'a [Entry], p: &str) -> Res<&'a Entry> {
    es.iter().find(|e| e.name == p).ok_or_else(|| E::Msg(format!("dark link copy: the {BASE} pack has no {p}, the game files differ")))
}

fn change(n: &mut Node, k: &str, was: Node, now: Node) -> Res<()> {
    if n.get(k) != Some(&was) {
        return Err(E::Msg(format!("dark link copy: {k} holds {:?} and not {was:?}, the game files differ", n.get(k))));
    }
    n.set(k, now);
    Ok(())
}

pub fn perception(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    change(&mut y.root, FORCE, Node::Bool(false), Node::Bool(true))?;
    change(&mut y.root, FORCE_RANGE, Node::F32(WAS_FORCE_RANGE), Node::F32(RANGE))?;
    change(&mut y.root, "UseSight", Node::Bool(true), Node::Bool(false))?;
    let s: &mut Node = y.root.get_mut(SIGHT).ok_or(E::Format("dark link copy: the perception file has no sight parameters, the game files differ"))?;
    change(s, SIGHT_RANGE, Node::F32(WAS_SIGHT_RANGE), Node::F32(RANGE))?;
    change(s, SIGHT_ANGLE, Node::F32(WAS_SIGHT_ANGLE), Node::F32(ANGLE))?;
    let out: Vec<u8> = y.write()?;
    if Byml::parse(&out)?.root != y.root {
        return Err(E::Format("dark link copy: the perception file does not read back"));
    }
    Ok(out)
}

pub fn brain(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let els: Vec<usize> = a.find_els(MODULE);
    let [i] = els.as_slice() else {
        return Err(E::Format("dark link copy: the brain does not hold the perception module once, the game files differ"));
    };
    let (b, n): (usize, usize) = (a.params[*i].pe[BOOL][0] as usize, a.params[*i].pe[BOOL][1] as usize);
    let hits: Vec<usize> = (b..b + n).filter(|g| a.prop_name(BOOL, *g) == Some(SYSTEM)).collect();
    let [g] = hits.as_slice() else {
        return Err(E::Format("dark link copy: the perception module does not hold the system check once, the game files differ"));
    };
    let at: usize = g * BOOL_PROP + 8;
    let v: &mut [u8] = a.props[BOOL].get_mut(at..at + 4).ok_or(E::Format("dark link copy: the system check is out of range"))?;
    if v != 0u32.to_le_bytes() {
        return Err(E::Format("dark link copy: the brain already checks for Link by the system, the game files differ"));
    }
    v.copy_from_slice(&1u32.to_le_bytes());
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("dark link copy: the brain: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params || back.props != a.props {
        return Err(E::Format("dark link copy: the written brain does not read back"));
    }
    Ok(out)
}

pub fn actor_param(from: &str, class: &str) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(&tektites::actor_param(from)?)?;
    let c: &mut Node = y.root.get_mut("Components").ok_or(E::Format("dark link copy: the actor file has no Components"))?;
    c.set(REF, Node::Str(format!("?{}", perception_file(class))));
    y.write()
}

pub fn build(base: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(E::Msg(format!("dark link copy: the {from} pack already holds files named {class}")));
    }
    let mut out: Vec<Entry> = base.to_vec();
    let e: &mut Entry = out.iter_mut().find(|e| e.name == BRAIN).ok_or_else(|| E::Msg(format!("dark link copy: the {from} pack has no {BRAIN}, the game files differ")))?;
    e.data = brain(&e.data)?;
    out.push(Entry { name: perception_file(class), data: perception(&get(base, &perception_file(from))?.data)? });
    out.push(Entry { name: tektites::actor_file(class), data: actor_param(from, class)? });
    Ok(out)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    let mut m: Made = tektites::stage_with(rf, have, rst, &[CLASS], base_of, build)?;
    let parent: u32 = rst.get(&perception_file(BASE)).ok_or(E::Format("dark link copy: the perception file has no size table entry"))?;
    m.sizes.push((perception_file(CLASS), parent));
    Ok(m)
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    tektites::placed_of(rf, outs, &[CLASS])
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    if !classes.contains(&CLASS) {
        return Ok(0);
    }
    let root: PB = pk.work.join("romfs");
    if rst.is_none() {
        *rst = Some(rsizetable::load(rf)?);
    }
    let t: &mut Rst = rst.as_mut().ok_or(E::Format("dark link copy: no size table"))?;
    let have = |p: &str| -> Option<Vec<u8>> { fs::read(p.split('/').fold(root.clone(), |a, s| a.join(s))).ok() };
    let m: Made = stage(rf, &have, t)?;
    for o in &m.outs {
        pk.write_romfs(&o.path, &o.z)?;
    }
    sized(rf, t, &m)?;
    Ok(m.outs.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemy_rando::data::{data, Data, Kind};
    use crate::sarc;

    fn dump() -> Option<PB> {
        let p: PB = std::env::var_os("OOTRR_ROMFS").map(PB::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn leaves(n: &Node, at: &str, out: &mut Vec<(String, String)>) {
        match n {
            Node::Map(m) => m.iter().for_each(|(k, v)| leaves(v, &format!("{at}/{k}"), out)),
            Node::Arr(a) => a.iter().enumerate().for_each(|(i, v)| leaves(v, &format!("{at}[{i}]"), out)),
            x => out.push((at.to_string(), format!("{x:?}"))),
        }
    }

    fn differing(a: &[u8], b: &[u8]) -> Vec<(usize, u8, u8)> {
        a.iter().zip(b).enumerate().filter(|(_, (x, y))| x != y).map(|(i, (x, y))| (i, *x, *y)).collect()
    }

    #[test]
    fn the_copy_takes_every_data_fact_of_the_original_and_replaces_it_in_the_draw_and_the_caps() {
        let d: &Data = data().unwrap();
        let (k, v): (&Kind, &Kind) = (d.kind(CLASS).unwrap(), d.kind(BASE).unwrap());
        assert!(k.can_be_placed && !v.can_be_placed && !CLASS.contains("MiddleBoss"));
        assert_eq!(k.base.as_deref(), Some(BASE));
        assert_eq!((k.dies_by.clone(), k.rank, k.can_kill.clone(), k.soul.clone(), k.body.clone(), k.needs.clone()), (v.dies_by.clone(), v.rank, v.can_kill.clone(), v.soul.clone(), v.body.clone(), v.needs.clone()));
        assert_eq!((k.enters_voids, k.outputs.clone(), k.family.clone(), k.anchors.clone()), (v.enters_voids, v.outputs.clone(), v.family.clone(), v.anchors.clone()));
        assert!(k.max_per_room.is_some());
        assert_eq!(k.enters_voids, Some(true));
        assert_eq!((base_of(CLASS), base_of(BASE)), (Some(BASE), None));
        assert!(perception_file(CLASS).contains(CLASS) && !perception_file(CLASS).contains(BASE));
    }

    #[test]
    fn the_copy_is_refused_in_a_map_that_holds_the_original_and_allowed_elsewhere() {
        assert!(beside_original("WaterTemple").unwrap() && !beside_original("ShadowTemple").unwrap() && !beside_original("HyruleField_Adult").unwrap());
    }

    #[test]
    fn the_copy_pack_is_the_original_pack_with_exactly_the_perception_values_and_the_brain_check_changed() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &t).unwrap();
        assert!(!m.outs.iter().any(|o| o.path == tektites::pack_of(BASE)) && m.grown.is_empty());
        let was: Vec<Entry> = sarc::parse(&rf.read_zs(&tektites::pack_of(BASE)).unwrap()).unwrap();
        let o: &Out = m.outs.iter().find(|o| o.path == tektites::pack_of(CLASS)).unwrap();
        let now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
        let mut changed: Vec<&str> = now.iter().filter(|e| sarc::get(&was, &e.name).is_some_and(|w| w.data != e.data)).map(|e| e.name.as_str()).collect();
        let mut added: Vec<&str> = now.iter().filter(|e| sarc::get(&was, &e.name).is_none()).map(|e| e.name.as_str()).collect();
        changed.sort();
        added.sort();
        let (own, seen): (String, String) = (tektites::actor_file(CLASS), perception_file(CLASS));
        assert_eq!((changed, added), (vec![BRAIN], vec![own.as_str(), seen.as_str()]));
        assert_eq!(now.len(), was.len() + 2);

        let (b0, b1): (&[u8], &[u8]) = (&sarc::get(&was, BRAIN).unwrap().data, &sarc::get(&now, BRAIN).unwrap().data);
        assert_eq!(differing(b0, b1).len(), 1, "{:?}", differing(b0, b1));
        assert_eq!(b0.len(), b1.len());
        let at: usize = differing(b0, b1)[0].0;
        assert_eq!((differing(b0, b1)[0].1, differing(b0, b1)[0].2), (0, 1));
        let (a0, a1): (Ainb, Ainb) = (Ainb::parse(b0).unwrap(), Ainb::parse(b1).unwrap());
        let i: usize = a0.find_els(MODULE)[0];
        let g: usize = (a0.params[i].pe[BOOL][0] as usize..(a0.params[i].pe[BOOL][0] + a0.params[i].pe[BOOL][1]) as usize).find(|g| a0.prop_name(BOOL, *g) == Some(SYSTEM)).unwrap();
        assert_eq!(a0.props[BOOL][g * BOOL_PROP + 8..g * BOOL_PROP + 12], 0u32.to_le_bytes());
        assert_eq!(a1.props[BOOL][g * BOOL_PROP + 8..g * BOOL_PROP + 12], 1u32.to_le_bytes());
        assert_eq!(a1.params, a0.params);
        println!("brain: byte {at} of {} goes from 0 to 1, element {i} {MODULE} {SYSTEM}", b0.len());

        let (p0, p1): (Byml, Byml) = (Byml::parse(&sarc::get(&was, &perception_file(BASE)).unwrap().data).unwrap(), Byml::parse(&sarc::get(&now, &seen).unwrap().data).unwrap());
        let (mut l0, mut l1): (Vec<(String, String)>, Vec<(String, String)>) = (Vec::new(), Vec::new());
        leaves(&p0.root, "", &mut l0);
        leaves(&p1.root, "", &mut l1);
        assert_eq!(l0.len(), l1.len());
        let mut diff: Vec<(String, String, String)> = l0.iter().zip(&l1).filter(|(x, y)| x != y).map(|(x, y)| (x.0.clone(), x.1.clone(), y.1.clone())).collect();
        diff.sort();
        let want: Vec<(&str, &str, &str)> = vec![("/ForceSystemRange", "F32(25.0)", "F32(30.0)"), ("/IsForceSystemRange", "Bool(false)", "Bool(true)"), ("/SightParam/DiscoverAngle", "F32(-1.0)", "F32(45.0)"), ("/SightParam/DiscoverHorizontalRange", "F32(6.0)", "F32(30.0)"), ("/UseSight", "Bool(true)", "Bool(false)")];
        assert_eq!(diff.iter().map(|d| (d.0.as_str(), d.1.as_str(), d.2.as_str())).collect::<Vec<_>>(), want);
        println!("perception: {diff:?}");
        assert_eq!(sarc::get(&was, &perception_file(BASE)).unwrap().data.len(), sarc::get(&now, &seen).unwrap().data.len());
        assert!(m.sizes.iter().any(|s| s.0 == seen && Some(s.1) == t.get(&perception_file(BASE))));

        let a: Byml = Byml::parse(&sarc::get(&now, &own).unwrap().data).unwrap();
        assert_eq!(a.root.get("$parent").and_then(Node::as_str), Some(format!("Work/Actor/{BASE}.engine__actor__ActorParam.gyml").as_str()));
        assert_eq!(a.root.get("Components").and_then(|c| c.get(REF)).and_then(Node::as_str), Some(format!("?{seen}").as_str()));
    }

    #[test]
    fn an_edit_is_refused_on_a_file_that_is_not_the_game_s_own_and_a_pack_that_holds_the_class_is_refused() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let was: Vec<Entry> = sarc::parse(&rf.read_zs(&tektites::pack_of(BASE)).unwrap()).unwrap();
        let made: Vec<Entry> = build(&was, BASE, CLASS).unwrap();
        assert!(perception(&sarc::get(&made, &perception_file(CLASS)).unwrap().data).is_err());
        assert!(brain(&sarc::get(&made, BRAIN).unwrap().data).is_err());
        assert!(build(&made, BASE, CLASS).is_err());
    }
}
