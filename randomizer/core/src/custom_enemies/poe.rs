use crate::ainb::build::Spec;
use crate::ainb::{audit, Ainb};
use crate::byml::{Byml, Node};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::difficulty::hook;
use crate::error::{Error as E, Res};
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::Entry;
use crate::staging::Out;

pub const HYRULE_BASE: &str = "Enemy_Poe_Hyrule";
pub const AMY_BASE: &str = "Enemy_Poe_Amy";
pub const BETH_BASE: &str = "Enemy_Poe_Beth";
pub const JOELLE_BASE: &str = "Enemy_Poe_Joelle";
pub const HYRULE: &str = "Enemy_C_PoeFire";
pub const AMY: &str = "Enemy_C_PoeGreen";
pub const BETH: &str = "Enemy_C_PoeBlue";
pub const JOELLE: &str = "Enemy_C_PoeRed";
pub const KINDS: [&str; 4] = [HYRULE, AMY, BETH, JOELLE];
pub const PAIRS: [(&str, &str); 4] = [(HYRULE_BASE, HYRULE), (AMY_BASE, AMY), (BETH_BASE, BETH), (JOELLE_BASE, JOELLE)];

pub fn base_of(g: &str) -> Option<&'static str> {
    PAIRS.iter().find(|p| p.1 == g).map(|p| p.0)
}

const HYRULE_TGT: &str = "Phive/RigidBodySensorParam/Enemy_Poe_Hyrule_Tgt.phive__RigidBodySensorParam.bgyml";
const HYRULE_DMG: &str = "Life/DamageParameters/Enemy_Poe_Hyrule.game__life__DamageParameters.bgyml";
const SISTERS_BRAIN: &str = "AI/Enemy_Poe_Sisters.brain.root.ainb";
const GUARD_CALC: u32 = 2299885945;
const GUARD_KEY: &str = "GuardCalculatorExtensionType";
const SUBLAYER_KEY: &str = "SubLayerSensor";
const REF_QUERY: &str = "QueryActorGetReferenceLinkDstActorInfo";
const LOGIC_BOOL: &str = "QueryLogicGetBool";
const DUMMY: &str = "ExecuteGenericDummyAction";
const SET_BRAIN: &str = "OneShotBSABrainVerbSetter";
const ANCHOR_NAME: &str = "PoeSistersMoveToAnchor";
const BOOT_PLUG: &str = "IsBoot";
const GETUP_VERB: i32 = 4;

pub fn is_hyrule(kind: &str) -> bool {
    kind == HYRULE
}

pub fn is_sister(kind: &str) -> bool {
    kind == AMY || kind == BETH || kind == JOELLE
}

pub fn is_fixed(kind: &str) -> bool {
    is_hyrule(kind) || is_sister(kind)
}

pub fn pack_of(kind: &str) -> String {
    format!("Pack/Actor/{kind}.pack.zs")
}

fn patch_hyrule_tgt(b: &[u8]) -> Res<(Vec<u8>, bool)> {
    let mut y: Byml = Byml::parse(b)?;
    let Node::Map(m) = &mut y.root else {
        return Err(E::Format("enemy fix poe: hyrule tgt is not a map"));
    };
    let n: usize = m.len();
    m.retain(|(k, _): &(String, Node)| k != SUBLAYER_KEY);
    if m.len() == n {
        return Ok((b.to_vec(), false));
    }
    Ok((y.write()?, true))
}

fn u32_le(b: &[u8], o: usize) -> Res<u32> {
    let s: &[u8] = b.get(o..o + 4).ok_or(E::Format("enemy fix poe: truncated byml u32"))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn u24_le(b: &[u8], o: usize) -> Res<usize> {
    let s: &[u8] = b.get(o..o + 3).ok_or(E::Format("enemy fix poe: truncated byml u24"))?;
    Ok(s[0] as usize | ((s[1] as usize) << 8) | ((s[2] as usize) << 16))
}

fn byml_key(b: &[u8], koff: usize, idx: usize) -> Res<&str> {
    if b.get(koff).copied() != Some(0xC2) {
        return Err(E::Format("enemy fix poe: bad byml key table"));
    }
    let count: usize = u24_le(b, koff + 1)?;
    if idx >= count {
        return Err(E::Format("enemy fix poe: byml key index out of range"));
    }
    let rel: usize = u32_le(b, koff + 4 + idx * 4)? as usize;
    let tail: &[u8] = b.get(koff + rel..).ok_or(E::Format("enemy fix poe: byml key out of range"))?;
    let end: usize = tail.iter().position(|c: &u8| *c == 0).ok_or(E::Format("enemy fix poe: unterminated byml key"))?;
    std::str::from_utf8(&tail[..end]).map_err(|_| E::Format("enemy fix poe: invalid byml key utf8"))
}

fn guard_val_offset(b: &[u8]) -> Res<usize> {
    if b.get(0..2) != Some(b"YB") {
        return Err(E::Format("enemy fix poe: unexpected damage byml header"));
    }
    let koff: usize = u32_le(b, 4)? as usize;
    let roff: usize = u32_le(b, 12)? as usize;
    if b.get(roff).copied() != Some(0xC1) {
        return Err(E::Format("enemy fix poe: damage byml root is not a map"));
    }
    let n: usize = u24_le(b, roff + 1)?;
    for i in 0..n {
        let p: usize = roff + 4 + i * 8;
        let k: usize = u24_le(b, p)?;
        if byml_key(b, koff, k)? != GUARD_KEY {
            continue;
        }
        let ty: u8 = *b.get(p + 3).ok_or(E::Format("enemy fix poe: truncated guard calc entry"))?;
        if ty != 0xD1 && ty != 0xD3 {
            return Err(E::Format("enemy fix poe: guard calc is not a 32-bit int"));
        }
        let _cur: u32 = u32_le(b, p + 4)?;
        return Ok(p + 4);
    }
    Err(E::Format("enemy fix poe: hyrule damage params missing guard calc"))
}

fn patch_hyrule_dmg(b: &[u8]) -> Res<(Vec<u8>, bool)> {
    let vo: usize = guard_val_offset(b)?;
    if u32_le(b, vo)? == GUARD_CALC {
        return Ok((b.to_vec(), false));
    }
    let mut out: Vec<u8> = b.to_vec();
    out[vo..vo + 4].copy_from_slice(&GUARD_CALC.to_le_bytes());
    Ok((out, true))
}

fn find_unique(a: &Ainb, name: &str, key: &str, want: &str) -> Res<usize> {
    let hits: Vec<usize> = a.find_els(name).into_iter().filter(|i: &usize| a.in_str(*i, key) == Some(want)).collect();
    match hits.as_slice() {
        [one] => Ok(*one),
        _ => Err(E::Msg(format!("enemy fix poe: {SISTERS_BRAIN} lacks unique {name}({key}={want})"))),
    }
}

fn find_boot_selector(a: &Ainb, boot: usize) -> Res<(usize, usize)> {
    let mut hits: Vec<(usize, usize)> = Vec::new();
    for i in 0..a.els.len() {
        if a.el_type(i) != hook::SWITCH {
            continue;
        }
        let reads: bool = a.input_ids(i, 1).into_iter().any(|g: usize| a.input(1, g).is_some_and(|x| x.src == boot as i16));
        if !reads {
            continue;
        }
        let b: usize = a.params[i].pl[2][1] as usize;
        for (j, pl) in a.params[i].group(2).iter().enumerate() {
            let child: usize = pl.a as usize;
            if a.el_name(child) == DUMMY || a.el_type(child) == hook::SWITCH {
                hits.push((i, b + j));
            }
        }
    }
    match hits.as_slice() {
        [one] => Ok(*one),
        _ => Err(E::Format("enemy fix poe: cannot locate IsBoot false branch in sisters brain")),
    }
}

fn anchor_at(a: &Ainb, anchor: usize) -> Res<i16> {
    for i in 0..a.els.len() {
        for g in a.input_ids(i, 1) {
            if let Some(x) = a.input(1, g) {
                if x.src == anchor as i16 {
                    return Ok(x.plug);
                }
            }
        }
    }
    Err(E::Format("enemy fix poe: anchor query has no bool reader"))
}

pub fn patch_sisters_brain(raw: &[u8]) -> Res<(Vec<u8>, bool)> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let anchor: usize = find_unique(&a, REF_QUERY, "LinkDstInstanceName", ANCHOR_NAME)?;
    let boot: usize = find_unique(&a, LOGIC_BOOL, "PlugName", BOOT_PLUG)?;
    let (boot_sel, plug_idx): (usize, usize) = find_boot_selector(&a, boot)?;
    let dummy: usize = a.params[boot_sel].plugs[plug_idx].a as usize;
    if a.el_type(dummy) == hook::SWITCH {
        return Ok((raw.to_vec(), false));
    }
    if a.el_name(dummy) != DUMMY {
        return Err(E::Format("enemy fix poe: unexpected IsBoot false child"));
    }
    let at: i16 = anchor_at(&a, anchor)?;
    let wake_spec: Spec = Spec::node(SET_BRAIN, "poe sister wake verb")
        .prop(0, "BrainVerb", GETUP_VERB.to_le_bytes().to_vec())
        .prop(1, "ExecuteEveryFrame", hook::flag(false))
        .prop(1, "ForceActionSequenceChange", hook::flag(false))
        .idle(1, "ForceActionSequenceChange", hook::flag(false));
    let wake: usize = a.add_node(&wake_spec)?;
    let mut gate_spec: Spec = Spec::composite(hook::SWITCH, "poe sister unlinked")
        .prop(0, "CalculateTiming", vec![0; 4])
        .prop(1, "ChildFrameSync", hook::flag(false))
        .prop(1, "InputValue", hook::flag(false))
        .prop(1, "IsNoSelectWhenChildBusy", hook::flag(false))
        .linked(1, "Input", anchor, at)
        .kid(dummy, "True")
        .kid(wake, "False");
    gate_spec.link_extra = 8;
    let gate: usize = a.add_node(&gate_spec)?;
    a.params[boot_sel].plugs[plug_idx].a = gate as u32;
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("enemy fix poe: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params || back.ins != a.ins {
        return Err(E::Format("enemy fix poe: patched sisters brain does not read back"));
    }
    Ok((out, true))
}

fn replace_entry(es: &mut [Entry], name: &str, f: fn(&[u8]) -> Res<(Vec<u8>, bool)>) -> Res<bool> {
    let pos: usize = es.iter().position(|e: &Entry| e.name == name).ok_or_else(|| E::Msg(format!("enemy fix poe: pack missing {name}")))?;
    let (next, changed): (Vec<u8>, bool) = f(&es[pos].data)?;
    if changed {
        es[pos].data = next;
    }
    Ok(changed)
}

pub fn build(base: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(E::Msg(format!("enemy fix poe: the {from} pack already holds files named {class}")));
    }
    let mut es: Vec<Entry> = base.to_vec();
    if is_hyrule(class) {
        replace_entry(&mut es, HYRULE_TGT, patch_hyrule_tgt)?;
        replace_entry(&mut es, HYRULE_DMG, patch_hyrule_dmg)?;
    } else {
        replace_entry(&mut es, SISTERS_BRAIN, patch_sisters_brain)?;
    }
    es.push(Entry { name: pk::actor_file(class), data: pk::actor_param(from)? });
    Ok(es)
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &KINDS)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str]) -> Res<Made> {
    pk::stage_with(rf, have, rst, classes, base_of, build)
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    pk::write_with(rf, pack, rst, classes, base_of, build)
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
    fn kind_predicates_match_four_fixed_poes_and_exclude_vanilla_poe() {
        assert!(is_hyrule(HYRULE) && !is_sister(HYRULE));
        for k in [AMY, BETH, JOELLE] {
            assert!(is_sister(k) && is_fixed(k));
        }
        assert!(!is_fixed("Enemy_Poe") && !is_fixed("Enemy_Poe_Big"));
    }

    #[test]
    fn hyrule_poe_and_all_three_sisters_patch_audit_and_stage_idempotently() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let rst: Rst = crate::rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &rst, &KINDS).unwrap();
        let ho: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(HYRULE)).unwrap();
        let hes: Vec<Entry> = crate::sarc::parse(&rf.zs.decompress(&ho.z).unwrap()).unwrap();
        assert!(hes.iter().any(|e| e.name == pk::actor_file(HYRULE)));
        let tgt: Byml = Byml::parse(&crate::sarc::get(&hes, HYRULE_TGT).unwrap().data).unwrap();
        assert!(tgt.root.get(SUBLAYER_KEY).is_none());
        let dmg_raw: &[u8] = &crate::sarc::get(&hes, HYRULE_DMG).unwrap().data;
        let dmg_vo: usize = guard_val_offset(dmg_raw).unwrap();
        assert_eq!(u32_le(dmg_raw, dmg_vo).unwrap(), GUARD_CALC);
        for e in hes.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            assert!(audit(&a).is_empty(), "{HYRULE} {}: {:?}", e.name, audit(&a));
        }

        for k in [AMY, BETH, JOELLE] {
            let so: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(k)).unwrap();
            let es: Vec<Entry> = crate::sarc::parse(&rf.zs.decompress(&so.z).unwrap()).unwrap();
            assert!(es.iter().any(|e| e.name == pk::actor_file(k)));
            let mut ainbs: usize = 0;
            for e in es.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
                let a: Ainb = Ainb::parse(&e.data).unwrap();
                let errs: Vec<String> = audit(&a);
                assert!(errs.is_empty(), "{k} {}: {errs:?}", e.name);
                ainbs += 1;
            }
            assert!(ainbs >= 9, "{k}: {ainbs}");
        }

        let d: &ed::Data = ed::data().unwrap();
        let from: &Placement = d.placements.iter().find(|p: &&Placement| p.scope == Scope::Enemy && p.source == Src::Vanilla && p.kind == "Enemy_Keese" && p.can_be_swapped).unwrap();
        let pki: crate::enemy_rando::plan::Pick = crate::enemy_rando::plan::Pick { id: from.id.clone(), map: from.map.clone(), hash: from.hash.unwrap(), from: from.kind.clone(), to: HYRULE.to_string() };
        let w: ew::Written = ew::write(&mut rf, &none, &[pki]).unwrap();
        assert_eq!(placed(&mut rf, &w.outs).unwrap(), vec![HYRULE]);

        let fe: crate::enemy_rando::swap_plando::Entry = pe(&format!("{}:{:016x}={AMY}", from.map, from.hash.unwrap())).unwrap();
        let fpk: crate::enemy_rando::plan::Pick = crate::enemy_rando::plan::Pick { id: from.id.clone(), map: from.map.clone(), hash: from.hash.unwrap(), from: from.kind.clone(), to: BETH.to_string() };
        let fw: ew::Written = ew::write_forced(&mut rf, &none, &[fpk], &[fe]).unwrap();
        assert_eq!(placed(&mut rf, &fw.outs).unwrap(), vec![BETH]);

        let add: crate::enemy_rando::plan::Add = crate::enemy_rando::plan::Add { id: "extra-pj".to_string(), map: from.map.clone(), age: Age::Both, room: from.room, kind: JOELLE.to_string(), pos: [from.pos[0], from.pos[1], from.pos[2]], rot_y: 0.0, scale: None, behavior: None };
        let xs: Vec<Out> = ew::write_extras(&mut rf, &none, &[add]).unwrap();
        assert_eq!(placed(&mut rf, &xs).unwrap(), vec![JOELLE]);
    }
}
