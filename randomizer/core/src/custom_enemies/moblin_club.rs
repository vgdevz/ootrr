use std::fs;
use std::path::PathBuf as PB;

use crate::ainb::build::Spec;
use crate::ainb::{audit, Ainb, Plug};
use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::sarc::Entry;
use crate::staging::Out;

pub const BASE: &str = "Enemy_Moblin_Club";
pub const CLASS: &str = "Enemy_C_MoblinClub";
pub const KIND: &str = CLASS;
pub const LAND_BATTLE: &str = "AI/Enemy_Moblin_Club_LandBattle.actionseq.root.ainb";
pub const BASIC_ATTACK: &str = "AI/MoblinClub.action.basicattack.module.ainb";
pub const SIGHT: &str = "Component/PerceptionReceiverParam/Enemy_Moblin_Club.game__component__PerceptionReceiverParam.bgyml";
pub const REF: &str = "PerceptionReceiverRef";
pub const SIGHT_KEY: &str = "SightParam";
pub const DISCOVER_KEY: &str = "DiscoverAngle";
pub const DISCOVER_ANGLE: f32 = 360.0;

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

const INVOKE: &str = "ExecuteBSAInvokeActionVerbWithArgs";
const SELECTOR: &str = "SelectorRangeAntiChattering";
const TARGET_QUERY: &str = "QueryTargetGetTargetInfoActor";
const SET_VEC3: &str = "ExecuteBlackboardSetVec3fToBlackBoard";
const FWD_QUERY: &str = "QueryPhysicsCctGetForwardDir";
const OUTSIDE: &str = "OutsideRange";
const ACTION_VERB: &str = "ActionVerb";
const BB_KEY: &str = "BlackboardKey";
const HOME_FWD: &str = "HomeForwardDir";
const VEC_IN: &str = "Vector";
const TURN_VERB: i32 = 22;
const TARGET_POS_OUT: i16 = 3;
const INT_K: usize = 0;
const BOOL_K: usize = 1;
const F32_K: usize = 2;
const STR_K: usize = 3;
const VEC3_K: usize = 4;
const VEC3_INSZ: usize = 24;
const FAR: f32 = 999999.0;

fn far_vec3() -> Vec<u8> {
    let mut v: Vec<u8> = Vec::with_capacity(12);
    for _ in 0..3 {
        v.extend_from_slice(&FAR.to_le_bytes());
    }
    v
}

pub fn patch_land_battle(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let already: bool = a.find_els(INVOKE).into_iter().any(|i| {
        a.find_in(i, INT_K, ACTION_VERB)
            .and_then(|g| a.input(INT_K, g))
            .is_some_and(|x| x.src < 0 && x.val == TURN_VERB.to_le_bytes())
    });
    if already {
        return Ok(raw.to_vec());
    }
    let sels: Vec<usize> = a.find_els(SELECTOR);
    let tgts: Vec<usize> = a.find_els(TARGET_QUERY);
    let ([sel], [tgt]) = (sels.as_slice(), tgts.as_slice()) else {
        return Err(E::Format("club moblin: LandBattle is missing its range selector or target query"));
    };
    let empty: Vec<u8> = a.pool.add("").to_le_bytes().to_vec();
    let spec: Spec = Spec::node(INVOKE, "ootrr club moblin turn")
        .prop(INT_K, "ActionSlot", 0i32.to_le_bytes().to_vec())
        .prop(INT_K, "ResultPolicy", 0i32.to_le_bytes().to_vec())
        .constant(INT_K, ACTION_VERB, TURN_VERB.to_le_bytes().to_vec())
        .idle(INT_K, "TargetSlot", 0i32.to_le_bytes().to_vec())
        .idle(BOOL_K, "NotUseMoveControlSequence", 0u32.to_le_bytes().to_vec())
        .idle(BOOL_K, "UseNavMeshCharacterAvoidance", 0u32.to_le_bytes().to_vec())
        .idle(BOOL_K, "UsePathfinding", 0u32.to_le_bytes().to_vec())
        .idle(BOOL_K, "UsePerceptionAvoidance", 0u32.to_le_bytes().to_vec())
        .idle(F32_K, "DesiredDistanceFromTarget", (-1.0f32).to_le_bytes().to_vec())
        .idle(STR_K, "ActionVerbVariation", empty)
        .idle(VEC3_K, "AttackPos", far_vec3())
        .idle(VEC3_K, "DesiredVelocity", far_vec3())
        .linked(VEC3_K, "TargetPos", *tgt, TARGET_POS_OUT);
    let turn: usize = a.add_node(&spec)?;
    a.params[turn].remove_plug(0, 0)?;
    let out_pos: usize = a.params[*sel]
        .group(2)
        .iter()
        .position(|q| a.pool.get(q.b) == Some(OUTSIDE))
        .ok_or(E::Format("club moblin: LandBattle selector has no OutsideRange branch"))?;
    let base: usize = a.params[*sel].pl[2][1] as usize;
    a.params[*sel].plugs[base + out_pos].a = turn as u32;
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("club moblin: LandBattle: {}", bad.join(", "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params || back.ins != a.ins || back.outs != a.outs || back.qids != a.qids || back.att_idx != a.att_idx || back.atts.len() != a.atts.len() {
        return Err(E::Format("club moblin: patched LandBattle does not read back"));
    }
    Ok(out)
}

pub fn patch_basic_attack(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if !a.find_els(FWD_QUERY).is_empty() {
        return Ok(raw.to_vec());
    }
    let sets: Vec<usize> = a.find_els(SET_VEC3).into_iter().filter(|&i| a.prop_str(i, BB_KEY) == Some(HOME_FWD)).collect();
    let [set_home] = sets.as_slice() else {
        return Err(E::Format("club moblin: basicattack does not hold a single HomeForwardDir setter"));
    };
    let g: usize = a.find_in(*set_home, VEC3_K, VEC_IN).ok_or(E::Format("club moblin: HomeForwardDir setter has no Vector input"))?;
    let old_src: usize = a
        .input(VEC3_K, g)
        .and_then(|x| usize::try_from(x.src).ok())
        .ok_or(E::Format("club moblin: HomeForwardDir Vector input is not linked"))?;
    let fwd: usize = a.add_node(&Spec::query(FWD_QUERY, "ootrr club moblin fwd").out(VEC3_K, VEC_IN))?;
    let vec_nm: u32 = a.pool.add(VEC_IN);
    a.params[fwd].add_plug(0, 0, Plug { a: *set_home as u32, b: vec_nm, extra: Vec::new() })?;
    if let Some(pos) = a.params[old_src].group(0).iter().position(|q| q.a == *set_home as u32) {
        a.params[old_src].remove_plug(0, pos)?;
    }
    let off: usize = g * VEC3_INSZ;
    let rec: &mut [u8] = a.ins[VEC3_K].get_mut(off..off + VEC3_INSZ).ok_or(E::Format("club moblin: Vector input out of range"))?;
    rec[4..6].copy_from_slice(&(fwd as i16).to_le_bytes());
    rec[6..8].copy_from_slice(&0i16.to_le_bytes());
    let qstart: usize = u16::from_le_bytes([a.els[*set_home][0x24], a.els[*set_home][0x25]]) as usize;
    let qcnt: usize = u16::from_le_bytes([a.els[*set_home][0x26], a.els[*set_home][0x27]]) as usize;
    if qcnt != 1 || 4 * (qstart + 1) > a.qids.len() {
        return Err(E::Format("club moblin: unexpected query list on HomeForwardDir setter"));
    }
    let qpos: usize = a.query_pos(fwd).ok_or(E::Format("club moblin: forward query has no query index"))?;
    a.qids[4 * qstart..4 * qstart + 2].copy_from_slice(&(qpos as u16).to_le_bytes());
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("club moblin: basicattack: {}", bad.join(", "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params || back.ins != a.ins || back.outs != a.outs || back.qids != a.qids {
        return Err(E::Format("club moblin: patched basicattack does not read back"));
    }
    Ok(out)
}

pub fn patch_sight(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let s: &mut Nd = y.root.get_mut(SIGHT_KEY).ok_or(E::Format("club moblin: perception file has no SightParam"))?;
    match s.get(DISCOVER_KEY) {
        Some(Nd::F32(v)) if (*v - DISCOVER_ANGLE).abs() <= f32::EPSILON => return Ok(raw.to_vec()),
        Some(Nd::F32(_)) => {}
        _ => return Err(E::Format("club moblin: SightParam has no float DiscoverAngle")),
    }
    if !s.set(DISCOVER_KEY, Nd::F32(DISCOVER_ANGLE)) {
        return Err(E::Format("club moblin: could not set DiscoverAngle"));
    }
    let out: Vec<u8> = y.write()?;
    if By::parse(&out)?.root != y.root {
        return Err(E::Format("club moblin: patched PerceptionReceiverParam does not read back"));
    }
    Ok(out)
}

pub fn build(base: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(E::Msg(format!("club moblin: the {from} pack already holds files named {class}")));
    }
    let mut out: Vec<Entry> = base.to_vec();
    let mut n: usize = 0;
    let mut sight_raw: Option<Vec<u8>> = None;
    for e in out.iter_mut() {
        if e.name == LAND_BATTLE {
            e.data = patch_land_battle(&e.data)?;
            n += 1;
        } else if e.name == BASIC_ATTACK {
            e.data = patch_basic_attack(&e.data)?;
            n += 1;
        } else if e.name == SIGHT {
            sight_raw = Some(patch_sight(&e.data)?);
            n += 1;
        }
    }
    let sight_data: Vec<u8> = sight_raw.ok_or(E::Format("club moblin: Enemy_Moblin_Club pack is missing PerceptionReceiverParam"))?;
    if n != 3 {
        return Err(E::Format("club moblin: Enemy_Moblin_Club pack is missing LandBattle, basicattack, or PerceptionReceiverParam"));
    }
    let dst_perc: String = pk::perception_file(class);
    out.push(Entry { name: dst_perc.clone(), data: sight_data });
    out.push(Entry { name: pk::actor_file(class), data: pk::actor_param_with(from, &[(REF, format!("?{dst_perc}"))])? });
    Ok(out)
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    let mut m: Made = pk::stage_with(rf, have, rst, &[CLASS], base_of, build)?;
    let parent: u32 = rst.get(SIGHT).ok_or(E::Format("club moblin: the perception file has no size table entry"))?;
    m.sizes.push((pk::perception_file(CLASS), parent));
    Ok(m)
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    if !classes.contains(&CLASS) {
        return Ok(0);
    }
    let root: PB = pack.work.join("romfs");
    if rst.is_none() {
        *rst = Some(rsizetable::load(rf)?);
    }
    let t: &mut Rst = rst.as_mut().ok_or(E::Format("club moblin: no size table"))?;
    let have = |p: &str| -> Option<Vec<u8>> { fs::read(p.split('/').fold(root.clone(), |a, s| a.join(s))).ok() };
    let m: Made = stage(rf, &have, t)?;
    for o in &m.outs {
        pack.write_romfs(&o.path, &o.z)?;
    }
    pk::sized(rf, t, &m)?;
    Ok(m.outs.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::romfs::Romfs as Rf;

    fn game() -> Option<Rf> {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            eprintln!("OOTRR_ROMFS is not set: this game-file test is skipped");
            return None;
        };
        Some(Rf::open(std::path::Path::new(&root)).unwrap())
    }

    fn byml_bytes(root: Nd) -> Vec<u8> {
        By { root, version: 7, big: false }.write().unwrap()
    }

    #[test]
    fn patches_sight_and_is_idempotent() {
        let sight: Nd = Nd::Map(vec![(DISCOVER_KEY.to_string(), Nd::F32(90.0))]);
        let raw: Vec<u8> = byml_bytes(Nd::Map(vec![(SIGHT_KEY.to_string(), sight)]));
        let one: Vec<u8> = patch_sight(&raw).unwrap();
        let y: By = By::parse(&one).unwrap();
        assert_eq!(y.root.get(SIGHT_KEY).and_then(|s| s.get(DISCOVER_KEY)), Some(&Nd::F32(DISCOVER_ANGLE)));
        let two: Vec<u8> = patch_sight(&one).unwrap();
        assert_eq!(two, one);
    }

    #[test]
    fn rejects_bad_sight() {
        let no_sight: Vec<u8> = byml_bytes(Nd::Map(vec![("Other".to_string(), Nd::Bool(true))]));
        assert!(patch_sight(&no_sight).is_err());
        let no_angle: Vec<u8> = byml_bytes(Nd::Map(vec![(SIGHT_KEY.to_string(), Nd::Map(vec![]))]));
        assert!(patch_sight(&no_angle).is_err());
    }

    #[test]
    fn stage_pack_wires_turn_and_home_forward_and_audits_all_ainbs() {
        let Some(mut rf) = game() else {
            return;
        };
        let raw_pack: Vec<u8> = rf.read_zs(&pk::pack_of(BASE)).unwrap();
        let before: Vec<Entry> = crate::sarc::parse(&raw_pack).unwrap();
        let lb0: &Entry = before.iter().find(|e| e.name == LAND_BATTLE).unwrap();
        let ab0: Ainb = Ainb::parse(&lb0.data).unwrap();
        assert_eq!(ab0.atts.len(), 1);
        assert!(audit(&ab0).is_empty());
        assert_eq!(ab0.write().unwrap(), lb0.data);

        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &|_| None, &rst).unwrap();
        let out1: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).unwrap();
        let after1: Vec<Entry> = crate::sarc::parse(&rf.zs.decompress(&out1.z).unwrap()).unwrap();
        assert_eq!(after1.len(), before.len() + 2);

        let lb1: Ainb = Ainb::parse(&after1.iter().find(|e| e.name == LAND_BATTLE).unwrap().data).unwrap();
        assert_eq!(lb1.els.len(), ab0.els.len() + 1);
        assert_eq!(lb1.atts.len(), 1);
        let sel: usize = lb1.find_els(SELECTOR)[0];
        let out_plug: &Plug = lb1.params[sel].group(2).iter().find(|q| lb1.pool.get(q.b) == Some(OUTSIDE)).unwrap();
        let turn: usize = out_plug.a as usize;
        assert_eq!(lb1.el_name(turn), INVOKE);
        assert!(lb1.params[turn].plugs.is_empty());
        let verb_g: usize = lb1.find_in(turn, INT_K, ACTION_VERB).unwrap();
        assert_eq!(lb1.input(INT_K, verb_g).unwrap().val, TURN_VERB.to_le_bytes());

        let ba1: Ainb = Ainb::parse(&after1.iter().find(|e| e.name == BASIC_ATTACK).unwrap().data).unwrap();
        let fwd: usize = ba1.find_els(FWD_QUERY)[0];
        let set_home: usize = ba1.find_els(SET_VEC3).into_iter().find(|&i| ba1.prop_str(i, BB_KEY) == Some(HOME_FWD)).unwrap();
        let vg: usize = ba1.find_in(set_home, VEC3_K, VEC_IN).unwrap();
        assert_eq!(ba1.input(VEC3_K, vg).unwrap().src, fwd as i16);

        let asg: &Entry = after1.iter().find(|e| e.name == pk::perception_file(CLASS)).unwrap();
        assert_eq!(By::parse(&asg.data).unwrap().root.get(SIGHT_KEY).and_then(|s| s.get(DISCOVER_KEY)), Some(&Nd::F32(DISCOVER_ANGLE)));

        let mut audited: usize = 0;
        for e in &after1 {
            if e.name.ends_with(".ainb") {
                let ab: Ainb = Ainb::parse(&e.data).unwrap();
                assert!(audit(&ab).is_empty(), "{}: {:?}", e.name, audit(&ab));
                assert_eq!(ab.write().unwrap(), e.data, "round-trip mismatch: {}", e.name);
                audited += 1;
            }
        }
        assert_eq!(audited, 10);
    }
}
