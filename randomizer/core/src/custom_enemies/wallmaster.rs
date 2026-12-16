use super::floormaster_mini::{file, rename, repoint, stem};
use crate::custom_enemies::readback as rb;
use crate::ainb::build::Spec;
use crate::ainb::Plug;
use crate::ainb::{retitle, Ainb};
use crate::bfevfl::{Bf, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::difficulty::hook;
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::pickup_pack::sizes::file_size;
use crate::romfs::Romfs as Rf;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::zs;

pub const BASE: &str = "Enemy_Wallmaster";
pub const CLASS: &str = "Enemy_C_Wallmaster";
pub const KIND: &str = CLASS;
pub const WAIT: &str = "AI/Wallmaster.brain.wait.module.ainb";
pub const LAND: &str = "AI/Wallmaster.brain.landbattle.module.ainb";
pub const BRAIN: &str = "AI/Enemy_Wallmaster.brain.root.ainb";
pub const LAND_SEQ: &str = "AI/Enemy_Wallmaster_LandBattle.actionseq.root.ainb";
pub const DISAPPEAR: &str = "AI/Wallmaster.action.disappear.module.ainb";
pub const FALLATTACK: &str = "AI/Wallmaster.action.fallattack.module.ainb";
pub const ACTION: &str = "AI/Enemy_Wallmaster.action.root.ainb";
pub const UTILITY: &str = "AI/Enemy_Wallmaster.utility.root.ainb";
pub const WAIT_NEW: &str = "AI/WallmasterC.brain.wait.module.ainb";
pub const LAND_NEW: &str = "AI/WallmasterC.brain.landbattle.module.ainb";
pub const BRAIN_NEW: &str = "AI/Enemy_C_Wallmaster.brain.root.ainb";
pub const LAND_SEQ_NEW: &str = "AI/Enemy_C_Wallmaster_LandBattle.actionseq.root.ainb";
pub const DISAPPEAR_NEW: &str = "AI/WallmasterC.action.disappear.module.ainb";
pub const FALLATTACK_NEW: &str = "AI/WallmasterC.action.fallattack.module.ainb";
pub const ACTION_NEW: &str = "AI/Enemy_C_Wallmaster.action.root.ainb";
pub const UTILITY_NEW: &str = "AI/Enemy_C_Wallmaster.utility.root.ainb";
pub const RETURN_FLOW: &str = "Event/EventFlow/Enemy_Wallmaster_ReturnToEntrance.bfevfl.zs";
const NO_INSTANCE_ENTRY: &str = "No_instanceName";
const LIFT_FADE_FRAMES: i32 = 5;
const LAND_ASC: &str = "Game/BSA/ActionSeqContainer/Enemy_Wallmaster_LandBattle.game__bsa__ActionSeqContainer.bgyml";
const LAND_ASC_NEW: &str = "Game/BSA/ActionSeqContainer/Enemy_C_Wallmaster_LandBattle.game__bsa__ActionSeqContainer.bgyml";
const SCHED: &str = "BSA/SchedulerParam/Enemy_Wallmaster.game__bsa__SchedulerParam.bgyml";
const SCHED_NEW: &str = "BSA/SchedulerParam/Enemy_C_Wallmaster.game__bsa__SchedulerParam.bgyml";
const BSA: &str = "Component/BSAParam/Enemy_Wallmaster.game__component__BSAParam.bgyml";
const BSA_NEW: &str = "Component/BSAParam/Enemy_C_Wallmaster.game__component__BSAParam.bgyml";
const BSA_REF: &str = "BSARef";
const ACTIVE_KEY: &str = "IsActive";
const ROOM_CHK: &str = "EnemyCommon.SelectorCheckDungeonRoom.module";
const NOOP: &str = "ExecuteGenericSetResultNone";
const STACK: &str = "SelectorStackNode";
const ANCHOR_HOME: &str = "ExecuteSetHomePosFromRoomAnchor";
const WAIT_MOD: &str = "Wallmaster.brain.wait.module";
const SET_BRAIN: &str = "OneShotBSABrainVerbSetter";
const GRAB_CHK: &str = "QueryWallmasterGetIsTargetEnableGrab";
const MULTI_BOOL: &str = "QueryGenericMultiBool";
const FADE_OUT: &str = "OneShotStartModelAlphaFadeOut";
const EVENT_REQ: &str = "EventRequestCommon.module";
const DUMMY: &str = "ExecuteGenericDummyAction";
const BOOL_KIND: usize = 1;
const BOOL_SEL: u16 = 7;
const UNMAPPED_VERB: i32 = 20;
const LAND_VERB: i32 = 12;
const PERC_REF: &str = "PerceptionReceiverRef";
const RANGE: f32 = 16.0;
const TRACK_RANGE: f32 = 24.0;

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

fn force_active(a: &mut Ainb, ctx: &str) -> Res<()> {
    let query: usize = a
        .find_els("QueryLogicGetBool")
        .into_iter()
        .find(|&i| a.in_str(i, "PlugName") == Some(ACTIVE_KEY))
        .ok_or_else(|| E::Msg(format!("wallmaster fix: {ctx} has no QueryLogicGetBool(IsActive)")))?;
    let sel: usize = (0..a.els.len())
        .find(|&i| a.find_in(i, 1, "Input").and_then(|g| a.input(1, g)).is_some_and(|inp| inp.src == query as i16))
        .ok_or_else(|| E::Msg(format!("wallmaster fix: {ctx} has no BoolSelector reading QueryLogicGetBool(IsActive)")))?;
    a.force_bool(sel, "Input", true)?;
    Ok(())
}

pub fn patch_wait(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    force_active(&mut a, "Wait module")?;
    retitle(&mut a, stem(WAIT_NEW));
    rb::sound(&a, format_args!("wallmaster fix: Wait module failed audit: "), "; ")?;
    a.write()
}

pub fn patch_land(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    force_active(&mut a, "LandBattle module")?;
    let rooms: Vec<usize> = a.find_els(ROOM_CHK);
    if rooms.len() != 1 {
        return Err(E::Format("wallmaster fix: LandBattle module should have one SelectorCheckDungeonRoom"));
    }
    let room_el: usize = rooms[0];
    let noop_el: usize = a
        .params
        .get(room_el)
        .and_then(|p| p.group(2).iter().find(|pl| a.s(pl.b) == "IsInRoom"))
        .map(|pl| pl.a as usize)
        .ok_or(E::Format("wallmaster fix: SelectorCheckDungeonRoom has no IsInRoom plug"))?;
    if a.el_name(noop_el) != NOOP {
        return Err(E::Format("wallmaster fix: IsInRoom target is not ExecuteGenericSetResultNone"));
    }
    let stacks: Vec<usize> = a.find_els(STACK);
    let (stack_el, pos): (usize, usize) = stacks
        .into_iter()
        .find_map(|st| a.params.get(st).and_then(|p| p.group(2).iter().position(|pl| pl.a as usize == room_el)).map(|pos| (st, pos)))
        .ok_or(E::Format("wallmaster fix: SelectorStackNode does not reference SelectorCheckDungeonRoom"))?;
    let old: Plug = a.params[stack_el].remove_plug(2, pos)?;
    a.params[stack_el].add_plug(2, pos, Plug { a: noop_el as u32, b: old.b, extra: old.extra })?;
    let mut rewrote: usize = 0;
    for i in a.find_els(SET_BRAIN) {
        if a.prop_s32(i, "BrainVerb") == Some(UNMAPPED_VERB) {
            a.set_prop_s32(i, "BrainVerb", LAND_VERB)?;
            rewrote += 1;
        }
    }
    if rewrote == 0 {
        return Err(E::Format("wallmaster fix: LandBattle module lacks BrainVerb 20 setter"));
    }
    retitle(&mut a, stem(LAND_NEW));
    rb::sound(&a, format_args!("wallmaster fix: LandBattle module failed audit: "), "; ")?;
    a.write()
}

pub fn patch_brain_root(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let waits: Vec<usize> = a.find_els(WAIT_MOD);
    let [wait_el] = waits.as_slice() else {
        return Err(E::Format("wallmaster fix: brain root should have one Wallmaster.brain.wait.module"));
    };
    a.set_prop_bool(*wait_el, "IsCheckTargetBySystem", true)?;
    rename(&mut a, *wait_el, stem(WAIT_NEW));
    repoint(&mut a, file(WAIT), file(WAIT_NEW))?;
    let lands: Vec<usize> = a.find_els(stem(LAND));
    if lands.is_empty() {
        return Err(E::Format("wallmaster fix: brain root lacks Wallmaster.brain.landbattle.module"));
    }
    for i in lands {
        rename(&mut a, i, stem(LAND_NEW));
    }
    repoint(&mut a, file(LAND), file(LAND_NEW))?;
    retitle(&mut a, stem(BRAIN_NEW));
    rb::sound(&a, format_args!("wallmaster fix: brain root failed audit: "), "; ")?;
    a.write()
}

pub fn patch_land_seq(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let grabs: Vec<usize> = a.find_els(GRAB_CHK);
    let [grab_el] = grabs.as_slice() else {
        return Err(E::Format("wallmaster fix: LandBattle seq should have one QueryWallmasterGetIsTargetEnableGrab"));
    };
    let grab_el: usize = *grab_el;
    let multi_el: usize = a
        .find_els(MULTI_BOOL)
        .into_iter()
        .find(|&i| a.params[i].group(0).iter().any(|pl| pl.a as usize == grab_el))
        .ok_or(E::Format("wallmaster fix: LandBattle seq lacks QueryGenericMultiBool reading grab check"))?;
    let sel_el: usize = (0..a.els.len())
        .find(|&i| a.el_type(i) == BOOL_SEL && a.find_in(i, BOOL_KIND, "Input").and_then(|g| a.input(BOOL_KIND, g)).is_some_and(|inp| inp.src == multi_el as i16))
        .ok_or(E::Format("wallmaster fix: LandBattle seq lacks BoolSelector reading multi bool"))?;
    a.force_bool(sel_el, "Input", false)?;
    a.link_bool(sel_el, "Input", grab_el as i16, 0)?;
    retitle(&mut a, stem(LAND_SEQ_NEW));
    rb::sound(&a, format_args!("wallmaster fix: LandBattle seq failed audit: "), "; ")?;
    rb::graph(&a, rb::Keep::Ins, E::Format("wallmaster fix: LandBattle seq does not read back"))
}

pub fn patch_disappear(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let sel_el: usize = (0..a.els.len())
        .find(|&i| {
            if a.el_type(i) != BOOL_SEL {
                return false;
            }
            let tr: Option<usize> = a.params[i].group(2).iter().find(|pl| a.s(pl.b) == "True").map(|pl| pl.a as usize);
            let fl: Option<usize> = a.params[i].group(2).iter().find(|pl| a.s(pl.b) == "False").map(|pl| pl.a as usize);
            let has_fade: bool = tr.is_some_and(|t| a.el_type(t) == 3 && a.params[t].group(2).iter().any(|pl| a.el_name(pl.a as usize) == FADE_OUT));
            let has_dummy: bool = fl.is_some_and(|f| a.el_name(f) == DUMMY);
            has_fade && has_dummy
        })
        .ok_or(E::Format("wallmaster fix: disappear module lacks fade-out BoolSelector"))?;
    a.force_bool(sel_el, "Input", true)?;
    retitle(&mut a, stem(DISAPPEAR_NEW));
    rb::sound(&a, format_args!("wallmaster fix: disappear module failed audit: "), "; ")?;
    rb::graph(&a, rb::Keep::Ins, E::Format("wallmaster fix: disappear module does not read back"))
}

pub fn patch_fallattack(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let reqs: Vec<usize> = a.find_els(EVENT_REQ);
    let [req_el] = reqs.as_slice() else {
        return Err(E::Format("wallmaster fix: fallattack module lacks unique EventRequestCommon.module"));
    };
    let req_el: usize = *req_el;
    let (seq_el, pos): (usize, usize) = (0..a.els.len())
        .filter(|&i| a.el_type(i) == 2)
        .find_map(|i| a.params.get(i).and_then(|p| p.group(2).iter().position(|pl| pl.a as usize == req_el)).map(|pos| (i, pos)))
        .ok_or(E::Format("wallmaster fix: fallattack Sequential does not call EventRequestCommon.module"))?;
    let fade_spec: Spec = Spec::node(FADE_OUT, "wallmaster hide on lift")
        .prop(1, "ExecuteEveryFrame", hook::flag(false))
        .idle(0, "FadeFrame", 0i32.to_le_bytes().to_vec());
    let fade_el: usize = a.add_node(&fade_spec)?;
    let tpl: Plug = a.params[seq_el].group(2)[pos].clone();
    a.params[seq_el].add_plug(2, pos, Plug { a: fade_el as u32, b: tpl.b, extra: vec![0; tpl.extra.len()] })?;
    retitle(&mut a, stem(FALLATTACK_NEW));
    rb::sound(&a, format_args!("wallmaster fix: fallattack module failed audit: "), "; ")?;
    rb::graph(&a, rb::Keep::Ins, E::Format("wallmaster fix: fallattack module does not read back"))
}

pub fn patch_action_root(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    for (old, new) in [(DISAPPEAR, DISAPPEAR_NEW), (FALLATTACK, FALLATTACK_NEW)] {
        let hits: Vec<usize> = a.find_els(stem(old));
        if hits.is_empty() {
            return Err(E::Msg(format!("wallmaster fix: action root lacks {}", stem(old))));
        }
        for i in hits {
            rename(&mut a, i, stem(new));
        }
        repoint(&mut a, file(old), file(new))?;
    }
    retitle(&mut a, stem(ACTION_NEW));
    rb::sound(&a, format_args!("wallmaster fix: action root failed audit: "), "; ")?;
    rb::graph(&a, rb::Keep::Ins, E::Format("wallmaster fix: action root does not read back"))
}

pub fn patch_utility(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let anchors: Vec<usize> = a.find_els(ANCHOR_HOME);
    if anchors.len() != 1 {
        return Err(E::Format("wallmaster fix: utility root should have one ExecuteSetHomePosFromRoomAnchor"));
    }
    let anchor_el: usize = anchors[0];
    let (sim_el, pos): (usize, usize) = (0..a.els.len())
        .filter(|&i| a.el_type(i) == 3)
        .find_map(|i| a.params.get(i).and_then(|p| p.group(2).iter().position(|pl| pl.a as usize == anchor_el)).map(|pos| (i, pos)))
        .ok_or(E::Format("wallmaster fix: utility Simultaneous does not call ExecuteSetHomePosFromRoomAnchor"))?;
    a.params[sim_el].remove_plug(2, pos)?;
    retitle(&mut a, stem(UTILITY_NEW));
    rb::sound(&a, format_args!("wallmaster fix: utility root failed audit: "), "; ")?;
    a.write()
}

fn patch_land_asc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let Node::Arr(seqs) = y.root.get_mut("ActionSeqs").ok_or(E::Format("wallmaster fix: ActionSeqContainer has no ActionSeqs"))? else {
        return Err(E::Format("wallmaster fix: ActionSeqs is not an array"));
    };
    let old_ain: String = format!("Work/AI/Root/Enemy/{}.ain", stem(LAND_SEQ));
    let new_ain: String = format!("Work/AI/Root/Enemy/{}.ain", stem(LAND_SEQ_NEW));
    let mut hit: usize = 0;
    for s in seqs.iter_mut() {
        if s.get("AinPath").and_then(Node::as_str) == Some(old_ain.as_str()) {
            s.set("AinPath", Node::Str(new_ain.clone()));
            hit += 1;
        }
    }
    if hit != 1 {
        return Err(E::Msg(format!("wallmaster fix: ActionSeqContainer does not reference {old_ain} once")));
    }
    y.write()
}

fn patch_scheduler(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let Node::Arr(verbs) = y.root.get_mut("BrainVerbs").ok_or(E::Format("wallmaster fix: SchedulerParam has no BrainVerbs"))? else {
        return Err(E::Format("wallmaster fix: BrainVerbs is not an array"));
    };
    let old_asc: String = pk::work(LAND_ASC);
    let new_asc: String = pk::work(LAND_ASC_NEW);
    let mut hit: usize = 0;
    for v in verbs.iter_mut() {
        if v.get("ActionSeqContainer").and_then(Node::as_str) == Some(old_asc.as_str()) {
            v.set("ActionSeqContainer", Node::Str(new_asc.clone()));
            hit += 1;
        }
    }
    if hit != 1 {
        return Err(E::Msg(format!("wallmaster fix: SchedulerParam does not reference {old_asc} once")));
    }
    y.write()
}

fn patch_bsa(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let updates: [(&str, &str, &str); 3] = [
        ("ActionSlotMainAin", ACTION, ACTION_NEW),
        ("BrainAinPath", BRAIN, BRAIN_NEW),
        ("UtilityAinPath", UTILITY, UTILITY_NEW),
    ];
    for (key, old_path, new_path) in updates {
        let want: String = format!("Work/AI/Root/Enemy/{}.ain", stem(old_path));
        if y.root.get(key).and_then(Node::as_str) != Some(want.as_str()) {
            return Err(E::Msg(format!("wallmaster fix: BSAParam {key} does not match {want}")));
        }
        y.root.set(key, Node::Str(format!("Work/AI/Root/Enemy/{}.ain", stem(new_path))));
    }
    let old_sched: String = pk::work(SCHED);
    if y.root.get("SchedulerParamPath").and_then(Node::as_str) != Some(old_sched.as_str()) {
        return Err(E::Msg(format!("wallmaster fix: BSAParam SchedulerParamPath does not match {old_sched}")));
    }
    y.root.set("SchedulerParamPath", Node::Str(pk::work(SCHED_NEW)));
    y.write()
}

pub fn patch_perc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    for k in ["DisableIfInsideEnemyForbidArea", "NoReceiveEmitInEnemyForbidArea"] {
        if y.root.get(k).is_none() {
            return Err(E::Msg(format!("wallmaster fix: perception file has no {k}")));
        }
        y.root.set(k, Node::Bool(false));
    }
    let int: &mut Node = y.root.get_mut("IntuitionParam").ok_or(E::Format("wallmaster fix: perception file has no IntuitionParam"))?;
    if int.get("Range").is_none() || int.get("TrackRange").is_none() {
        return Err(E::Format("wallmaster fix: IntuitionParam missing Range or TrackRange"));
    }
    int.set("Range", Node::F32(RANGE));
    int.set("TrackRange", Node::F32(TRACK_RANGE));
    y.write()
}

fn entry<'a>(es: &'a [Entry], name: &str) -> Res<&'a Entry> {
    es.iter().find(|e| e.name == name).ok_or_else(|| E::Msg(format!("wallmaster fix: pack has no {name}")))
}

pub fn build(base: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(E::Msg(format!("wallmaster copy: the {from} pack already holds files named {class}")));
    }
    let mut out: Vec<Entry> = base.to_vec();
    out.push(Entry { name: WAIT_NEW.to_string(), data: patch_wait(&entry(base, WAIT)?.data)? });
    out.push(Entry { name: LAND_NEW.to_string(), data: patch_land(&entry(base, LAND)?.data)? });
    out.push(Entry { name: BRAIN_NEW.to_string(), data: patch_brain_root(&entry(base, BRAIN)?.data)? });
    out.push(Entry { name: LAND_SEQ_NEW.to_string(), data: patch_land_seq(&entry(base, LAND_SEQ)?.data)? });
    out.push(Entry { name: LAND_ASC_NEW.to_string(), data: patch_land_asc(&entry(base, LAND_ASC)?.data)? });
    out.push(Entry { name: SCHED_NEW.to_string(), data: patch_scheduler(&entry(base, SCHED)?.data)? });
    out.push(Entry { name: DISAPPEAR_NEW.to_string(), data: patch_disappear(&entry(base, DISAPPEAR)?.data)? });
    out.push(Entry { name: FALLATTACK_NEW.to_string(), data: patch_fallattack(&entry(base, FALLATTACK)?.data)? });
    out.push(Entry { name: ACTION_NEW.to_string(), data: patch_action_root(&entry(base, ACTION)?.data)? });
    out.push(Entry { name: UTILITY_NEW.to_string(), data: patch_utility(&entry(base, UTILITY)?.data)? });
    out.push(Entry { name: BSA_NEW.to_string(), data: patch_bsa(&entry(base, BSA)?.data)? });
    let src_perc: String = pk::perception_file(from);
    let dst_perc: String = pk::perception_file(class);
    out.push(Entry { name: dst_perc.clone(), data: patch_perc(&entry(base, &src_perc)?.data)? });
    out.push(Entry {
        name: pk::actor_file(class),
        data: pk::actor_param_with(from, &[(PERC_REF, format!("?{dst_perc}")), (BSA_REF, format!("?{BSA_NEW}"))])?,
    });
    Ok(out)
}

pub fn patch_return_flow(raw: &[u8]) -> Res<Vec<u8>> {
    let mut bf: Bf = Bf::parse(raw)?;
    let flow: &mut Flow = bf.flows.first_mut().ok_or(E::Format("wallmaster fix: return flow has no flow"))?;
    let main_idx: usize = flow
        .entries
        .iter()
        .find(|e| e.name == NO_INSTANCE_ENTRY)
        .map(|e| e.main as usize)
        .ok_or(E::Format("wallmaster fix: return flow lacks No_instanceName entry"))?;
    let ev: &mut crate::bfevfl::Event = flow
        .events
        .get_mut(main_idx)
        .ok_or(E::Format("wallmaster fix: No_instanceName main event out of range"))?;
    let Kind::Sub { params: Some(cont), .. } = &mut ev.kind else {
        return Err(E::Format("wallmaster fix: No_instanceName main event is not a Sub with params"));
    };
    let frames: &mut i32 = cont
        .items
        .iter_mut()
        .find_map(|(k, v)| match (k.as_str(), v) {
            ("Frames", Val::Int(n)) => Some(n),
            _ => None,
        })
        .ok_or(E::Format("wallmaster fix: No_instanceName Sub lacks Frames int param"))?;
    *frames = LIFT_FADE_FRAMES;
    let out: Vec<u8> = bf.write()?;
    if Bf::parse(&out)?.write()? != out {
        return Err(E::Format("wallmaster fix: patched return flow does not read back"));
    }
    Ok(out)
}

pub fn placed(rf: &mut Rf, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

pub fn stage(rf: &mut Rf, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    let mut m: Made = pk::stage_with(rf, have, rst, &[CLASS], base_of, build)?;
    let bz: Vec<u8> = pk::read_z(rf, have, &pk::pack_of(BASE))?;
    let braw: Vec<u8> = rf.zs.decompress(&bz)?;
    let base: Vec<Entry> = sarc::parse(&braw)?;
    let near: Vec<(String, usize)> = base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    let out_pack: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).ok_or(E::Format("wallmaster fix: missing staged pack"))?;
    let raw: Vec<u8> = rf.zs.decompress(&out_pack.z)?;
    let es: Vec<Entry> = sarc::parse(&raw)?;
    let new_paths: [String; 12] = [
        pk::perception_file(CLASS),
        WAIT_NEW.to_string(),
        LAND_NEW.to_string(),
        BRAIN_NEW.to_string(),
        LAND_SEQ_NEW.to_string(),
        LAND_ASC_NEW.to_string(),
        SCHED_NEW.to_string(),
        DISAPPEAR_NEW.to_string(),
        FALLATTACK_NEW.to_string(),
        ACTION_NEW.to_string(),
        UTILITY_NEW.to_string(),
        BSA_NEW.to_string(),
    ];
    for p in new_paths {
        let len: usize = entry(&es, &p)?.data.len();
        m.sizes.push((p.clone(), file_size(rst, &near, &p, len)?));
    }
    let rf_z: Vec<u8> = match have(RETURN_FLOW) {
        Some(z) => z,
        None => rf.read(RETURN_FLOW)?,
    };
    let rf_raw: Vec<u8> = rf.zs.decompress(&rf_z)?;
    let rf_out: Vec<u8> = patch_return_flow(&rf_raw)?;
    let rf_id: Option<u32> = dict_id(&rf_z);
    if rf_out.len() > rf_raw.len() {
        m.grown.push((RETURN_FLOW.to_string(), rf_raw.len(), rf_out.len()));
    }
    m.outs.push(Out { path: RETURN_FLOW.to_string(), z: zs::compress_raw(&rf_out, rf_id)?, old: rf_raw.len(), new: rf_out.len() });
    Ok(m)
}

pub fn write(rf: &mut Rf, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    if classes.is_empty() {
        return Ok(0);
    }
    if !classes.iter().all(|&c| c == CLASS) {
        return Err(E::Msg(format!("wallmaster fix: unknown class in {classes:?}")));
    }
    pk::write_staged(rf, pack, rst, "custom enemy: no size table", stage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf as PB;
    use crate::ainb::audit;
    use crate::rsizetable;

    fn game() -> Option<Rf> {
        let p: PB = PB::from(std::env::var_os("OOTRR_ROMFS")?);
        Rf::open(&p).ok()
    }

    fn assert_active_forced(a: &Ainb) {
        assert!(audit(a).is_empty(), "{:?}", audit(a));
        let query: usize = a.find_els("QueryLogicGetBool").into_iter().find(|&i| a.in_str(i, "PlugName") == Some(ACTIVE_KEY)).unwrap();
        let sel: usize = (0..a.els.len()).find(|&i| a.find_in(i, 1, "Input").and_then(|g| a.input(1, g)).is_some_and(|inp| inp.src < 0 && inp.val == &[1, 0, 0, 0]) && a.el_type(i) == 7).unwrap();
        assert_ne!(sel, query);
    }

    #[test]
    fn wallmaster_patches_wait_landbattle_utility_and_perception_and_passes_audit() {
        let Some(mut rf) = game() else {
            return;
        };
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let m1: Made = stage(&mut rf, &|_| None, &rst).unwrap();
        let m2: Made = stage(&mut rf, &|_| None, &rst).unwrap();
        let p1: &Out = m1.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).unwrap();
        let p2: &Out = m2.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).unwrap();
        assert_eq!(p1.z, p2.z);
        assert!(m1.grown.is_empty(), "unexpected grown vanilla files: {:?}", m1.grown);

        let raw: Vec<u8> = rf.zs.decompress(&p1.z).unwrap();
        let es: Vec<Entry> = sarc::parse(&raw).unwrap();
        let vanilla: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(BASE)).unwrap()).unwrap();
        for b in &vanilla {
            let got: &Entry = es.iter().find(|e| e.name == b.name).unwrap();
            assert_eq!(got.data, b.data, "{CLASS} mutated vanilla path {}", b.name);
        }

        let act: Byml = Byml::parse(&es.iter().find(|x| x.name == pk::actor_file(CLASS)).unwrap().data).unwrap();
        assert_eq!(act.root.get("Components").and_then(|c| c.get(PERC_REF)).and_then(Node::as_str), Some(format!("?{}", pk::perception_file(CLASS)).as_str()));
        assert_eq!(act.root.get("Components").and_then(|c| c.get(BSA_REF)).and_then(Node::as_str), Some(format!("?{BSA_NEW}").as_str()));

        let bsa: Byml = Byml::parse(&es.iter().find(|x| x.name == BSA_NEW).unwrap().data).unwrap();
        assert_eq!(bsa.root.get("ActionSlotMainAin").and_then(Node::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(ACTION_NEW)).as_str()));
        assert_eq!(bsa.root.get("BrainAinPath").and_then(Node::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(BRAIN_NEW)).as_str()));
        assert_eq!(bsa.root.get("UtilityAinPath").and_then(Node::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(UTILITY_NEW)).as_str()));
        assert_eq!(bsa.root.get("SchedulerParamPath").and_then(Node::as_str), Some(pk::work(SCHED_NEW).as_str()));

        let sched: Byml = Byml::parse(&es.iter().find(|x| x.name == SCHED_NEW).unwrap().data).unwrap();
        let Node::Arr(verbs) = sched.root.get("BrainVerbs").unwrap() else {
            panic!("SchedulerParam BrainVerbs");
        };
        assert!(verbs.iter().any(|v| v.get("ActionSeqContainer").and_then(Node::as_str) == Some(pk::work(LAND_ASC_NEW).as_str())));
        assert!(!verbs.iter().any(|v| v.get("ActionSeqContainer").and_then(Node::as_str) == Some(pk::work(LAND_ASC).as_str())));

        let asc: Byml = Byml::parse(&es.iter().find(|x| x.name == LAND_ASC_NEW).unwrap().data).unwrap();
        let Node::Arr(seqs) = asc.root.get("ActionSeqs").unwrap() else {
            panic!("ActionSeqContainer ActionSeqs");
        };
        let want_seq_ain: String = format!("Work/AI/Root/Enemy/{}.ain", stem(LAND_SEQ_NEW));
        assert!(seqs.iter().any(|s| s.get("AinPath").and_then(Node::as_str) == Some(want_seq_ain.as_str())));

        let wait: Ainb = Ainb::parse(&es.iter().find(|x| x.name == WAIT_NEW).unwrap().data).unwrap();
        assert_active_forced(&wait);

        let land: Ainb = Ainb::parse(&es.iter().find(|x| x.name == LAND_NEW).unwrap().data).unwrap();
        assert_active_forced(&land);
        let room_el: usize = land.find_els(ROOM_CHK)[0];
        let stack_el: usize = land.find_els(STACK)[0];
        assert!(!land.params[stack_el].group(2).iter().any(|pl| pl.a as usize == room_el));
        for i in land.find_els(SET_BRAIN) {
            assert_ne!(land.prop_s32(i, "BrainVerb"), Some(UNMAPPED_VERB));
        }

        let br: Ainb = Ainb::parse(&es.iter().find(|x| x.name == BRAIN_NEW).unwrap().data).unwrap();
        assert!(audit(&br).is_empty(), "{:?}", audit(&br));
        let bw: usize = br.find_els(stem(WAIT_NEW))[0];
        assert_eq!(br.prop_bool(bw, "IsCheckTargetBySystem"), Some(true));
        assert!(br.find_els(WAIT_MOD).is_empty());
        assert!(br.find_els(stem(LAND)).is_empty());
        assert!(!br.find_els(stem(LAND_NEW)).is_empty());
        let br_files: Vec<&str> = super::super::floormaster_mini::files(&br);
        assert!(br_files.contains(&file(WAIT_NEW)));
        assert!(br_files.contains(&file(LAND_NEW)));
        assert!(!br_files.contains(&file(WAIT)));
        assert!(!br_files.contains(&file(LAND)));

        let ls: Ainb = Ainb::parse(&es.iter().find(|x| x.name == LAND_SEQ_NEW).unwrap().data).unwrap();
        assert!(audit(&ls).is_empty(), "{:?}", audit(&ls));
        let grab_el: i16 = ls.find_els(GRAB_CHK)[0] as i16;
        assert!((0..ls.els.len()).any(|i| ls.el_type(i) == BOOL_SEL && ls.find_in(i, BOOL_KIND, "Input").and_then(|g| ls.input(BOOL_KIND, g)).is_some_and(|inp| inp.src == grab_el)));

        let ds: Ainb = Ainb::parse(&es.iter().find(|x| x.name == DISAPPEAR_NEW).unwrap().data).unwrap();
        assert!(audit(&ds).is_empty(), "{:?}", audit(&ds));
        assert!((0..ds.els.len()).any(|i| {
            ds.el_type(i) == BOOL_SEL
                && ds.find_in(i, BOOL_KIND, "Input").and_then(|g| ds.input(BOOL_KIND, g)).is_some_and(|inp| inp.src < 0 && inp.val == &[1, 0, 0, 0])
                && ds.params[i].group(2).iter().any(|pl| ds.s(pl.b) == "True" && ds.params[pl.a as usize].group(2).iter().any(|q| ds.el_name(q.a as usize) == FADE_OUT))
        }));

        let ac: Ainb = Ainb::parse(&es.iter().find(|x| x.name == ACTION_NEW).unwrap().data).unwrap();
        assert!(audit(&ac).is_empty(), "{:?}", audit(&ac));
        assert!(ac.find_els(stem(DISAPPEAR)).is_empty());
        assert!(!ac.find_els(stem(DISAPPEAR_NEW)).is_empty());
        assert!(ac.find_els(stem(FALLATTACK)).is_empty());
        assert!(!ac.find_els(stem(FALLATTACK_NEW)).is_empty());
        let ac_files: Vec<&str> = super::super::floormaster_mini::files(&ac);
        assert!(ac_files.contains(&file(DISAPPEAR_NEW)));
        assert!(ac_files.contains(&file(FALLATTACK_NEW)));
        assert!(!ac_files.contains(&file(DISAPPEAR)));
        assert!(!ac_files.contains(&file(FALLATTACK)));

        let fa: Ainb = Ainb::parse(&es.iter().find(|x| x.name == FALLATTACK_NEW).unwrap().data).unwrap();
        assert!(audit(&fa).is_empty(), "{:?}", audit(&fa));
        let fa_req: usize = fa.find_els(EVENT_REQ)[0];
        let (fa_seq, fa_pos): (usize, usize) = (0..fa.els.len())
            .filter(|&i| fa.el_type(i) == 2)
            .find_map(|i| fa.params[i].group(2).iter().position(|pl| pl.a as usize == fa_req).map(|pos| (i, pos)))
            .unwrap();
        assert!(fa_pos > 0);
        let fa_hide: usize = fa.params[fa_seq].group(2)[fa_pos - 1].a as usize;
        assert_eq!(fa.el_name(fa_hide), FADE_OUT);
        assert_eq!(fa.in_s32(fa_hide, "FadeFrame"), Some(0));

        let util: Ainb = Ainb::parse(&es.iter().find(|x| x.name == UTILITY_NEW).unwrap().data).unwrap();
        assert!(audit(&util).is_empty(), "{:?}", audit(&util));
        let anchor_el: usize = util.find_els(ANCHOR_HOME)[0];
        assert!(!(0..util.els.len()).filter(|&i| util.el_type(i) == 3).any(|i| util.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == anchor_el))));

        for e in es.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            assert!(audit(&a).is_empty(), "{CLASS} {}: {:?}", e.name, audit(&a));
        }

        let perc: Byml = Byml::parse(&es.iter().find(|x| x.name == pk::perception_file(CLASS)).unwrap().data).unwrap();
        assert_eq!(perc.root.get("DisableIfInsideEnemyForbidArea"), Some(&Node::Bool(false)));
        assert_eq!(perc.root.get("NoReceiveEmitInEnemyForbidArea"), Some(&Node::Bool(false)));
        let int: &Node = perc.root.get("IntuitionParam").unwrap();
        assert_eq!(int.get("Range"), Some(&Node::F32(RANGE)));
        assert_eq!(int.get("TrackRange"), Some(&Node::F32(TRACK_RANGE)));

        for p in [
            pk::actor_file(CLASS),
            pk::perception_file(CLASS),
            pk::pack_of(CLASS),
            WAIT_NEW.to_string(),
            LAND_NEW.to_string(),
            BRAIN_NEW.to_string(),
            LAND_SEQ_NEW.to_string(),
            LAND_ASC_NEW.to_string(),
            SCHED_NEW.to_string(),
            DISAPPEAR_NEW.to_string(),
            FALLATTACK_NEW.to_string(),
            ACTION_NEW.to_string(),
            UTILITY_NEW.to_string(),
            BSA_NEW.to_string(),
        ] {
            assert!(m1.sizes.iter().any(|(k, _)| k == &p), "missing size for {p}");
        }
        assert!(pk::sized(&mut rf, &mut rst, &m1).unwrap() >= m1.sizes.len());
        for (p, sz) in &m1.sizes {
            assert_eq!(rst.get(p), Some(*sz), "missing rsize for {p}");
        }
        let rf_out: &Out = m1.outs.iter().find(|o| o.path == RETURN_FLOW).unwrap();
        let rf_bf: Bf = Bf::parse(&rf.zs.decompress(&rf_out.z).unwrap()).unwrap();
        let rf_flow: &Flow = rf_bf.flows.first().unwrap();
        let no_inst: usize = rf_flow.entries.iter().find(|e| e.name == NO_INSTANCE_ENTRY).unwrap().main as usize;
        let Kind::Sub { params: Some(cont), .. } = &rf_flow.events[no_inst].kind else {
            panic!("No_instanceName main event is not a Sub");
        };
        assert!(cont.items.iter().any(|(k, v)| k == "Frames" && v == &Val::Int(LIFT_FADE_FRAMES)));
    }
}
