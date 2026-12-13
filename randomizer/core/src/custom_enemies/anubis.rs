use std::collections::HashMap as Map;

use super::floormaster_mini::stem;
use crate::ainb::build::Spec;
use crate::ainb::{audit, retitle, Ainb};
use crate::byml::{Byml, Node as Nd};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::difficulty::ambush::{self as am, vec3 as v3};
use crate::enemy_rando::plan::{Add, Pick};
use crate::difficulty::extras::{fresh, gyaml as gy, pos, tally};
use crate::difficulty::hook;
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

pub const BASE: &str = "Enemy_Anubis";
pub const CLASS: &str = "Enemy_C_Anubis";
pub const KIND: &str = CLASS;
pub const ANCHOR: &str = "DestinationAnchor";
pub const CENTER: &str = "Center";
pub const WAYPOINT: &str = "WayPoint";
pub const HOME_LINK: &str = "HomePos";

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

const BRAIN: &str = "AI/Enemy_Anubis.root.ainb";
const BRAIN_NEW: &str = "AI/Enemy_C_Anubis.root.ainb";
const AI_INFO: &str = "AI/AIInfo/Enemy_Anubis.engine__actor__AIInfo.bgyml";
const AI_INFO_NEW: &str = "AI/AIInfo/Enemy_C_Anubis.engine__actor__AIInfo.bgyml";
const AI_INFO_REF: &str = "AIInfoRef";
const REF_QUERY: &str = "QueryActorGetReferenceLinkDstActorInfo";
const LOGIC_BOOL: &str = "QueryLogicGetBool";
const FORCE_POS: &str = "ExecuteActorForceSetPos";
const OR_QUERY: &str = "QueryLogicalDisjunction";
const DUMMY: &str = "ExecuteGenericDummyAction";
const SYMMETRY_PLUG: &str = "PointSymmetryMoving";
const EXT: &str = ".bcett.byml.zs";
const BANC: &str = "Banc/";
const LINKED_MASK: u32 = 0x3fff_ffff;
const HOME_VALID_PLUG: i16 = 1;
const BOOL_INSZ: usize = 16;
const PTR_OUTSZ: usize = 8;

fn find_ref_by_links(a: &Ainb, link_name: &str, dst: &str) -> Vec<usize> {
    a.find_els(REF_QUERY)
        .into_iter()
        .filter(|i: &usize| a.in_str(*i, "LinkName") == Some(link_name) && a.in_str(*i, "LinkDstInstanceName") == Some(dst))
        .collect()
}

fn find_unique(a: &Ainb, name: &str) -> Res<usize> {
    let hits: Vec<usize> = a.find_els(name);
    match hits.as_slice() {
        [one] => Ok(*one),
        _ => Err(E::Msg(format!("enemy fix anubis: {BRAIN} lacks unique {name}"))),
    }
}

fn rd32(b: &[u8], o: usize) -> Res<u32> {
    let s: &[u8] = b.get(o..o + 4).ok_or(E::Format("enemy fix anubis: truncated ainb u32"))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn ptr_outs(a: &Ainb, el: usize) -> Res<Vec<(String, String)>> {
    let p: &crate::ainb::Param = a.params.get(el).ok_or(E::Format("enemy fix anubis: missing ref node params"))?;
    let start: usize = p.ioe[5][2] as usize;
    let count: usize = p.ioe[5][3] as usize;
    let mut out: Vec<(String, String)> = Vec::with_capacity(count);
    for idx in start..start + count {
        let base: usize = idx * PTR_OUTSZ;
        let nm: u32 = rd32(&a.outs[5], base)? & LINKED_MASK;
        let cl: u32 = rd32(&a.outs[5], base + 4)? & LINKED_MASK;
        out.push((a.s(nm).to_string(), a.s(cl).to_string()));
    }
    Ok(out)
}

fn relink_bool_inputs(a: &mut Ainb, old_src: usize, new_src: usize, new_plug: i16) -> Res<()> {
    let old_qp: u16 = a.query_pos(old_src).ok_or(E::Format("enemy fix anubis: source is not a query"))? as u16;
    let new_qp: u16 = a.query_pos(new_src).ok_or(E::Format("enemy fix anubis: disjunction is not a query"))? as u16;
    let mut touched: usize = 0;
    for reader in 0..new_src {
        let mut reader_hit: bool = false;
        for g in a.input_ids(reader, 1) {
            if a.input(1, g).is_some_and(|x| x.src == old_src as i16) {
                let off: usize = g * BOOL_INSZ;
                let slot: &mut [u8] = a.ins[1].get_mut(off + 4..off + 8).ok_or(E::Format("enemy fix anubis: input out of range"))?;
                slot[0..2].copy_from_slice(&(new_src as i16).to_le_bytes());
                slot[2..4].copy_from_slice(&new_plug.to_le_bytes());
                reader_hit = true;
            }
        }
        if !reader_hit {
            continue;
        }
        touched += 1;
        let n0: usize = a.params[reader].pl[0][0] as usize;
        for pl in a.params[reader].plugs.iter_mut().take(n0) {
            if pl.a == old_src as u32 {
                pl.a = new_src as u32;
            }
        }
        let el: &[u8] = &a.els[reader];
        let qb: usize = u16::from_le_bytes([el[0x24], el[0x25]]) as usize;
        let qc: usize = u16::from_le_bytes([el[0x26], el[0x27]]) as usize;
        for qi in qb..qb + qc {
            let qo: usize = qi * 4;
            let qslice: &mut [u8] = a.qids.get_mut(qo..qo + 2).ok_or(E::Format("enemy fix anubis: qids out of range"))?;
            if u16::from_le_bytes([qslice[0], qslice[1]]) == old_qp {
                qslice.copy_from_slice(&new_qp.to_le_bytes());
            }
        }
    }
    if touched != 1 {
        return Err(E::Format("enemy fix anubis: expected single reader per symmetry query"));
    }
    Ok(())
}

fn splice_or(a: &mut Ainb, sym: usize, home: usize, seed: &str) -> Res<()> {
    let spec: Spec = Spec::query(OR_QUERY, seed)
        .linked(1, "ValueA", sym, 0)
        .linked(1, "ValueB", home, HOME_VALID_PLUG)
        .out(1, "Result");
    let or_id: usize = a.add_node(&spec)?;
    relink_bool_inputs(a, sym, or_id, 0)
}

pub fn patch_brain(raw: &[u8]) -> Res<(Vec<u8>, bool)> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if !find_ref_by_links(&a, HOME_LINK, CENTER).is_empty() {
        return Ok((raw.to_vec(), false));
    }
    let center: usize = match find_ref_by_links(&a, "Reference", CENTER).as_slice() {
        [one] => *one,
        _ => return Err(E::Format("enemy fix anubis: brain lacks unique Reference(Center)")),
    };
    let syms: Vec<usize> = a.find_els(LOGIC_BOOL).into_iter().filter(|i: &usize| a.in_str(*i, "PlugName") == Some(SYMMETRY_PLUG)).collect();
    if syms.len() != 2 {
        return Err(E::Format("enemy fix anubis: expected two PointSymmetryMoving queries"));
    }
    let force_pos: usize = find_unique(&a, FORCE_POS)?;
    let (par, slot): (usize, usize) = a.parent_of(force_pos)?;
    let ptrs: Vec<(String, String)> = ptr_outs(&a, center)?;
    let dst_s: Vec<u8> = a.pool.add(CENTER).to_le_bytes().to_vec();
    let link_s: Vec<u8> = a.pool.add(HOME_LINK).to_le_bytes().to_vec();
    let mut home_spec: Spec = Spec::query(REF_QUERY, "anubis er home anchor")
        .constant(3, "LinkDstInstanceName", dst_s)
        .constant(3, "LinkName", link_s)
        .spare(0, "TransceiverID")
        .spare(1, "IsValid")
        .out(1, "IsValidPreActor")
        .spare(1, "PreActorIsDisableDisplay")
        .spare(4, "LastAngularVelocity")
        .spare(4, "LastLinearVelocity")
        .spare(4, "Position")
        .spare(4, "PreActorPos")
        .spare(4, "PreActorRot")
        .spare(4, "Rotation");
    for (nm, cl) in &ptrs {
        home_spec = home_spec.spare_ptr(nm, cl);
    }
    let home: usize = a.add_node(&home_spec)?;
    for (idx, sym) in syms.into_iter().enumerate() {
        splice_or(&mut a, sym, home, &format!("anubis er sym or {idx}"))?;
    }
    let noop: usize = a.add_node(&Spec::node(DUMMY, "anubis er skip warp noop"))?;
    let mut gate_spec: Spec = Spec::composite(hook::SWITCH, "anubis er skip warp")
        .prop(0, "CalculateTiming", vec![0; 4])
        .prop(1, "ChildFrameSync", hook::flag(false))
        .prop(1, "InputValue", hook::flag(false))
        .prop(1, "IsNoSelectWhenChildBusy", hook::flag(false))
        .linked(1, "Input", home, HOME_VALID_PLUG)
        .kid(noop, "True")
        .kid(force_pos, "False");
    gate_spec.link_extra = 8;
    let gate: usize = a.add_node(&gate_spec)?;
    a.params[par].plugs[slot].a = gate as u32;
    retitle(&mut a, stem(BRAIN_NEW));
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("enemy fix anubis: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params || back.ins != a.ins || back.outs != a.outs || back.qids != a.qids {
        return Err(E::Format("enemy fix anubis: patched brain does not read back"));
    }
    Ok((out, true))
}

fn patch_ai_info(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let old_ai: String = format!("Work/AI/Root/{}.ain", stem(BRAIN));
    if y.root.get("RootAIRef").and_then(Nd::as_str) != Some(old_ai.as_str()) {
        return Err(E::Msg(format!("enemy fix anubis: AIInfo RootAIRef does not match {old_ai}")));
    }
    y.root.set("RootAIRef", Nd::Str(format!("Work/AI/Root/{}.ain", stem(BRAIN_NEW))));
    y.write()
}

pub fn build(base: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(E::Msg(format!("enemy fix anubis: the {from} pack already holds files named {class}")));
    }
    let mut es: Vec<Entry> = base.to_vec();
    let brain_e: &Entry = crate::sarc::get(base, BRAIN).ok_or(E::Format("enemy fix anubis: pack missing brain"))?;
    let ai_e: &Entry = crate::sarc::get(base, AI_INFO).ok_or(E::Format("enemy fix anubis: pack missing AIInfo"))?;
    let (next, _): (Vec<u8>, bool) = patch_brain(&brain_e.data)?;
    es.push(Entry { name: BRAIN_NEW.to_string(), data: next });
    es.push(Entry { name: AI_INFO_NEW.to_string(), data: patch_ai_info(&ai_e.data)? });
    es.push(Entry { name: pk::actor_file(class), data: pk::actor_param_with(from, &[(AI_INFO_REF, format!("?{AI_INFO_NEW}"))])? });
    Ok(es)
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    let mut m: Made = pk::stage_with(rf, have, rst, &[CLASS], base_of, build)?;
    pk::size_new(rf, have, rst, &mut m, BASE, CLASS, &[BRAIN_NEW, AI_INFO_NEW])?;
    Ok(m)
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    pk::write_with(rf, pack, rst, classes, base_of, build)
}

fn ref_link(src: u64, dst: u64, name: &str) -> Nd {
    let mut lk: Nd = Nd::Map(Vec::new());
    lk.set("Dst", Nd::U64(dst));
    lk.set("Gyaml", Nd::Str("Reference".to_string()));
    lk.set("Name", Nd::Str(name.to_string()));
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
    let mut rng: Rng = Rng::from_text(&format!("anubis-anchors:{}", o.path));
    let mut added: Vec<Nd> = Vec::new();
    let list: &mut Vec<Nd> = y.root.get_mut("Actors").and_then(|v: &mut Nd| v.as_arr_mut()).ok_or(E::Format("enemy fix anubis: banc missing Actors"))?;
    for a in list.iter_mut() {
        if gy(a) != KIND || a.get("Links").is_some() {
            continue;
        }
        let h: u64 = hof(a).ok_or(E::Format("enemy fix anubis: placed actor missing Hash"))?;
        let at: [f32; 3] = pos(a).ok_or(E::Format("enemy fix anubis: placed actor missing Translate"))?;
        let rot: [f32; 3] = v3(a, "Rotate").unwrap_or([0.0; 3]);
        if a.get("Name").is_none() {
            a.set("Name", Nd::Str(WAYPOINT.to_string()));
        }
        let ch: u64 = fresh(&mut seen, &mut rng);
        let wh: u64 = fresh(&mut seen, &mut rng);
        a.set("Links", Nd::Arr(vec![ref_link(h, ch, "Reference"), ref_link(h, wh, "Reference"), ref_link(h, ch, HOME_LINK)]));
        added.push(anchor_node(CENTER, ch, at, rot));
        added.push(anchor_node(WAYPOINT, wh, at, rot));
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
    use crate::enemy_rando::data::{self as ed, Age, Placement, Scope, Source as Src};
    use crate::enemy_rando::write as ew;
    use crate::enemy_rando::swap_plando::parse as pe;

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn dump() -> Option<PB> {
        let s: String = std::env::var("OOTRR_ROMFS").ok()?;
        let p: PB = PB::from(s);
        p.is_dir().then_some(p)
    }

    #[test]
    fn anubis_pack_patches_audits_stages_idempotently_and_synthesizes_anchors() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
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
        let mut ainbs: usize = 0;
        for e in es.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            let errs: Vec<String> = audit(&a);
            assert!(errs.is_empty(), "{}: {errs:?}", e.name);
            ainbs += 1;
        }
        assert!(ainbs >= 2);
        let brain: Ainb = Ainb::parse(&crate::sarc::get(&es, BRAIN_NEW).unwrap().data).unwrap();
        assert_eq!(find_ref_by_links(&brain, HOME_LINK, CENTER).len(), 1);
        assert!(es.iter().any(|e| e.name == pk::actor_file(CLASS)));
        for p in [BRAIN_NEW, AI_INFO_NEW] {
            assert!(m.sizes.iter().any(|(k, _)| k == p), "missing size for {p}");
        }
        assert!(pk::sized(&mut rf, &mut rst, &m).unwrap() >= m.sizes.len());
        for (p, sz) in &m.sizes {
            assert_eq!(rst.get(p), Some(*sz), "missing rsize for {p}");
        }

        let d: &ed::Data = ed::data().unwrap();
        let from: &Placement = d.placements.iter().find(|p: &&Placement| p.scope == Scope::Enemy && p.source == Src::Vanilla && p.kind == "Enemy_Keese" && p.can_be_swapped).unwrap();
        let pki: Pick = Pick { id: from.id.clone(), map: from.map.clone(), hash: from.hash.unwrap(), from: from.kind.clone(), to: KIND.to_string() };
        let w: ew::Written = ew::write(&mut rf, &none, &[pki]).unwrap();
        let banc: &Out = w.outs.iter().find(|o: &&Out| o.path.ends_with(EXT)).unwrap();
        let by: Byml = Byml::parse(&rf.zs.decompress(&banc.z).unwrap()).unwrap();
        let actors: &[Nd] = by.root.get("Actors").unwrap().as_arr().unwrap();
        let placed_actor: &Nd = actors.iter().find(|a: &&Nd| hof(a) == from.hash && gy(a) == KIND).unwrap();
        assert_eq!(placed_actor.get("Name").and_then(|v: &Nd| v.as_str()), Some(WAYPOINT));
        let links: &[Nd] = placed_actor.get("Links").unwrap().as_arr().unwrap();
        assert_eq!(links.len(), 3);
        let dsts: Vec<u64> = links.iter().map(|l: &Nd| l.get("Dst").and_then(|v: &Nd| match v { Nd::U64(x) => Some(*x), _ => None }).unwrap()).collect();
        assert!(actors.iter().any(|a: &Nd| hof(a) == Some(dsts[0]) && gy(a) == ANCHOR && a.get("Name").and_then(|v: &Nd| v.as_str()) == Some(CENTER)));
        assert!(actors.iter().any(|a: &Nd| hof(a) == Some(dsts[1]) && gy(a) == ANCHOR && a.get("Name").and_then(|v: &Nd| v.as_str()) == Some(WAYPOINT)));
        assert_eq!(placed(&mut rf, &w.outs).unwrap(), vec![CLASS]);

        let fe: En = pe(&format!("{}:{:016x}={KIND}", from.map, from.hash.unwrap())).unwrap();
        let fpk: Pick = Pick { id: from.id.clone(), map: from.map.clone(), hash: from.hash.unwrap(), from: from.kind.clone(), to: KIND.to_string() };
        let fw: ew::Written = ew::write_forced(&mut rf, &none, &[fpk], &[fe]).unwrap();
        assert_eq!(placed(&mut rf, &fw.outs).unwrap(), vec![CLASS]);

        let add: Add = Add { id: "extra-anubis".to_string(), map: from.map.clone(), age: Age::Both, room: from.room, kind: KIND.to_string(), pos: [from.pos[0], from.pos[1], from.pos[2]], rot_y: 0.0, scale: None, behavior: None };
        let xs: Vec<Out> = ew::write_extras(&mut rf, &none, &[add]).unwrap();
        assert_eq!(placed(&mut rf, &xs).unwrap(), vec![CLASS]);
        let xbanc: &Out = xs.iter().find(|o: &&Out| o.path.ends_with(EXT)).unwrap();
        let xby: Byml = Byml::parse(&rf.zs.decompress(&xbanc.z).unwrap()).unwrap();
        let xactors: &[Nd] = xby.root.get("Actors").unwrap().as_arr().unwrap();
        assert!(xactors.iter().any(|a: &Nd| gy(a) == ANCHOR && a.get("Name").and_then(|v: &Nd| v.as_str()) == Some(CENTER)));
    }
}
