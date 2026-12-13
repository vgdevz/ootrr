use std::fs;
use std::path::PathBuf as PB;

use crate::ainb::{audit, retitle, Ainb, Input, Plug};
use crate::byml::{Byml, Node};
use crate::cow_clone::rows::heap;
use super::floormaster_mini::{file, rename, repoint, stem};
pub use crate::custom_enemies::pack::{actor_file, current, pack_of, perception_file, sized, work, Made};
use crate::difficulty::extras::EXT;
use crate::error::{Error, Res};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::pickup_pack::rows::{self, ACTOR_INFO, GAME_ACTOR_INFO, HEAP, ROW_ID};
use crate::pickup_pack::sizes::{file_size, pack_size};
use crate::pickup_pack::tag::{Table, TAG};
use crate::pickup_pack::PACK_DICT;
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::zs;

pub const BOOL: usize = 1;
pub const GLOBAL: &str = "Pack/AI.Global.Product.111.pack.zs";
pub const BASE: &str = "Enemy_Leever_Fixed";
pub const SMALL_CLASS: &str = "Enemy_C_Leever";
pub const GIANT_CLASS: &str = "Enemy_C_LeeverGiant";
pub const SET_VERB: &str = "ExecuteBSASetActionVerb";
pub const DISAPPEAR_VERB: i32 = 96;
pub const WAIT_VERB: i32 = 40;
pub const SAND_QUERY: &str = "QueryPhysicsIsMaterialContactToSphere";
pub const FORBID_QUERY: &str = "QuerySensorHitIsContactForbidAutoPlacementArea";
pub const DISAPPEAR_MOD: &str = "AI/Leever.action.Disappear.module.ainb";
pub const RUN_MOD: &str = "AI/Leever.action.Run.module.ainb";
pub const MODULES: [&str; 4] = [RUN_MOD, DISAPPEAR_MOD, "AI/Leever.action.InterruptRepelled.module.ainb", "AI/Leever.action.InterruptSmallHit.module.ainb"];
pub const BRAIN: &str = "AI/Enemy_Leever.brain.root.ainb";
pub const UTILITY: &str = "AI/Enemy_Leever.utility.root.ainb";
pub const TARGET_SEARCH: &str = "EnemyCommmon.PerceptionTargetSearchAndSet.module";
pub const ANCHOR_HOME: &str = "ExecuteSetHomePosFromRoomAnchor";
pub const LAND: &str = "AI/Enemy_Leever_LandBattle.actionseq.root.ainb";
pub const ACTION_ROOT: &str = "AI/Enemy_Leever_Fixed.action.root.ainb";
pub const BSA_FILE: &str = "Component/BSAParam/Enemy_Leever_Fixed.game__component__BSAParam.bgyml";
pub const SCHED_FILE: &str = "BSA/SchedulerParam/Enemy_Leever.game__bsa__SchedulerParam.bgyml";
pub const SEQ_FILE: &str = "Game/BSA/ActionSeqContainer/Enemy_Leever_LandBattle.game__bsa__ActionSeqContainer.bgyml";
const BSA_ACTION_OLD: &str = "Work/AI/Root/Enemy/Enemy_Leever_Fixed.action.root.ain";
const BSA_BRAIN_OLD: &str = "Work/AI/Root/Enemy/Enemy_Leever.brain.root.ain";
const BSA_UTIL_OLD: &str = "Work/AI/Root/Enemy_Leever.utility.root.ain";
const SEQ_AIN_OLD: &str = "Work/AI/Root/Enemy_Leever_LandBattle.actionseq.root.ain";
pub const PERC_FILE: &str = "Component/PerceptionReceiverParam/Enemy_Leever.game__component__PerceptionReceiverParam.bgyml";
pub const LIFE_FILE: &str = "Component/LifeParam/Enemy_Leever.game__component__LifeParam.bgyml";
pub const LIFE_PARAMS_FILE: &str = "Life/LifeParameters/Enemy_Leever.game__life__LifeParameters.bgyml";
pub const ATTACK_FILE: &str = "GameBalance/AttackParam/Enemy_Leever.game__gamebalance__AttackParam.bgyml";
pub const TABLE_FILE: &str = "GameParameter/GameParameterTable/Enemy_Leever_Fixed.engine__actor__GameParameterTable.bgyml";
pub const GIANT_LIFE: i32 = 16;
pub const GIANT_ATTACK: i32 = 3;
const SYSTEM_RANGE: f32 = 45.0;
const VEC3F: usize = 4;
pub const NOTE: &str = "At Lon Lon Ranch the guards are Leevers: a giant one with eight times the life and five small ones, which come up out of the grass and fight until you beat them. They are two new kinds copied from the Wasteland's fixed Leever with the sand test and the dive away cut out. The game's own Leevers are not touched.";

pub fn classes(giant: bool, placed: bool) -> Vec<&'static str> {
    match (giant, placed) {
        (true, _) => vec![SMALL_CLASS, GIANT_CLASS],
        (false, true) => vec![SMALL_CLASS],
        (false, false) => Vec::new(),
    }
}

pub fn is_custom(kind: &str) -> bool {
    kind == SMALL_CLASS || kind == GIANT_CLASS
}

pub fn base_of(kind: &str) -> Option<&'static str> {
    is_custom(kind).then_some(BASE)
}

fn matches_class(gy: &str, class: &str) -> bool {
    gy == class || gy.strip_prefix(class).is_some_and(|r: &str| r.starts_with("_Size"))
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    let mut small: bool = false;
    let mut giant: bool = false;
    for o in outs.iter().filter(|o: &&Out| o.path.starts_with("Banc/") && o.path.ends_with(EXT)) {
        let raw: Vec<u8> = rf.zs.decompress(&o.z)?;
        let y: Byml = Byml::parse(&raw)?;
        let acts: &[Node] = y.root.get("Actors").and_then(|l: &Node| l.as_arr()).unwrap_or(&[]);
        for a in acts {
            let Some(gy) = a.get("Gyaml").and_then(|v: &Node| v.as_str()) else {
                continue;
            };
            if matches_class(gy, SMALL_CLASS) {
                small = true;
            }
            if matches_class(gy, GIANT_CLASS) {
                giant = true;
            }
        }
        if small && giant {
            break;
        }
    }
    let mut out: Vec<&'static str> = Vec::new();
    if small {
        out.push(SMALL_CLASS);
    }
    if giant {
        out.push(GIANT_CLASS);
    }
    Ok(out)
}

pub fn classes_placed(rf: &mut Romfs, outs: &[Out], giant: bool, swapped: bool) -> Res<Vec<&'static str>> {
    let mut out: Vec<&'static str> = if giant {
        vec![SMALL_CLASS, GIANT_CLASS]
    } else {
        placed(rf, outs)?
    };
    if swapped && out.is_empty() {
        out.push(SMALL_CLASS);
    }
    Ok(out)
}

pub fn life_file(name: &str) -> String {
    format!("Component/LifeParam/{name}.game__component__LifeParam.bgyml")
}

pub fn life_params_file(name: &str) -> String {
    format!("Life/LifeParameters/{name}.game__life__LifeParameters.bgyml")
}

pub fn attack_file(name: &str) -> String {
    format!("GameBalance/AttackParam/{name}.game__gamebalance__AttackParam.bgyml")
}

pub fn table_file(name: &str) -> String {
    format!("GameParameter/GameParameterTable/{name}.engine__actor__GameParameterTable.bgyml")
}

pub fn bsa_file(name: &str) -> String {
    format!("Component/BSAParam/{name}.game__component__BSAParam.bgyml")
}

pub fn sched_file(name: &str) -> String {
    format!("BSA/SchedulerParam/{name}.game__bsa__SchedulerParam.bgyml")
}

pub fn seq_file(name: &str) -> String {
    format!("Game/BSA/ActionSeqContainer/{name}_LandBattle.game__bsa__ActionSeqContainer.bgyml")
}

pub fn land_file(name: &str) -> String {
    format!("AI/{name}_LandBattle.actionseq.root.ainb")
}

pub fn action_root_file(name: &str) -> String {
    format!("AI/{name}_Fixed.action.root.ainb")
}

pub fn brain_file(name: &str) -> String {
    format!("AI/{name}.brain.root.ainb")
}

pub fn utility_file(name: &str) -> String {
    format!("AI/{name}.utility.root.ainb")
}

pub fn mod_file_of(name: &str, m: &str) -> String {
    let suffix: &str = m.strip_prefix("AI/Leever.").unwrap_or(file(m));
    format!("AI/{name}.{suffix}")
}

pub fn own(class: &str) -> Vec<String> {
    let mut files: Vec<String> = vec![
        actor_file(class),
        perception_file(class),
        bsa_file(class),
        sched_file(class),
        seq_file(class),
        land_file(class),
        action_root_file(class),
        brain_file(class),
        utility_file(class),
    ];
    for m in MODULES {
        files.push(mod_file_of(class, m));
    }
    if class == GIANT_CLASS {
        files.extend([life_file(class), life_params_file(class), attack_file(class), table_file(class)]);
    }
    files
}

fn get<'a>(es: &'a [Entry], p: &str) -> Res<&'a Entry> {
    es.iter().find(|e| e.name == p).ok_or_else(|| Error::Msg(format!("leever gate: the pack has no {p}, the game files differ")))
}

fn finish(a: Ainb) -> Res<Vec<u8>> {
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(Error::Msg(format!("leevers: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params || back.ins != a.ins {
        return Err(Error::Format("leevers: the written graph does not read back"));
    }
    Ok(out)
}

fn cut_query_bools(a: &mut Ainb, query_cls: &str, wrong_count: &'static str, unused: &'static str) -> Res<usize> {
    let queries: Vec<usize> = a.find_els(query_cls);
    if queries.len() != 1 {
        return Err(Error::Format(wrong_count));
    }
    let q: i16 = queries[0] as i16;
    let mut cut: Vec<(usize, String)> = Vec::new();
    for i in 0..a.els.len() {
        for g in a.input_ids(i, BOOL) {
            let Some(x) = a.input(BOOL, g) else {
                continue;
            };
            if x.src == q {
                cut.push((i, a.s(x.name).to_string()));
            }
        }
    }
    if cut.is_empty() {
        return Err(Error::Format(unused));
    }
    let n: usize = cut.len();
    for (i, name) in &cut {
        a.force_bool(*i, name, false)?;
    }
    Ok(n)
}

pub fn unbury(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    cut_query_bools(&mut a, SAND_QUERY, "leevers: the graph does not have exactly one sand test", "leevers: nothing reads the sand test")?;
    finish(a)
}

pub fn stay(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let verbs: Vec<usize> = a.find_els(SET_VERB).into_iter().filter(|i| a.in_s32(*i, "ActionVerb") == Some(DISAPPEAR_VERB)).collect();
    if verbs.len() != 1 {
        return Err(Error::Format("leevers: the graph does not have exactly one disappear verb"));
    }
    let mut cut: usize = 0;
    for i in 0..a.els.len() {
        if a.el_type(i) != 2 {
            continue;
        }
        for j in (0..a.params[i].group(2).len()).rev() {
            if a.params[i].group(2)[j].a as usize == verbs[0] {
                a.params[i].remove_plug(2, j)?;
                cut += 1;
            }
        }
    }
    if cut != 1 {
        return Err(Error::Format("leevers: the disappear verb is not the last step of exactly one sequence"));
    }
    finish(a)
}

pub fn chase_land(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let forces: Vec<usize> = a.find_els("SelectorGenericBoolForceResult");
    if forces.is_empty() {
        return Err(Error::Format("leevers: LandBattle has no SelectorGenericBoolForceResult"));
    }
    for i in forces {
        a.force_bool(i, "IsForce", false)?;
    }
    let target_el: usize = a
        .find_els("QueryTargetGetTargetInfoActor")
        .into_iter()
        .find(|&i| a.in_s32(i, "TargetSlot") == Some(0))
        .ok_or(Error::Format("leevers: LandBattle has no TargetSlot 0 query"))?;
    let valid_out: i16 = a
        .find_els("QueryLogicalConjunction")
        .into_iter()
        .find_map(|i| {
            let g: usize = a.find_in(i, BOOL, "ValueA")?;
            let inp: Input = a.input(BOOL, g)?;
            (inp.src >= 0 && a.el_name(inp.src as usize) == "QueryTargetGetTargetInfoActor").then_some(inp.plug)
        })
        .ok_or(Error::Format("leevers: LandBattle cannot locate IsValidTargetInfo output index"))?;
    let verbs: Vec<usize> = a.find_els(SET_VERB);
    if verbs.len() != 1 {
        return Err(Error::Format("leevers: LandBattle does not have exactly one SetActionVerb"));
    }
    let verb_el: usize = verbs[0];
    a.force_s32(verb_el, "ActionVerb", WAIT_VERB)?;
    a.set_prop_s32(verb_el, "ResultPolicy", 0)?;
    let seqs: Vec<usize> = (0..a.els.len()).filter(|&i| a.el_type(i) == 2).collect();
    if seqs.len() != 1 {
        return Err(Error::Format("leevers: LandBattle does not have exactly one Sequential"));
    }
    let seq_el: usize = seqs[0];
    let sel_el: usize = (0..a.els.len())
        .find(|&i| {
            a.el_type(i) == 7
                && a.params[i].group(2).iter().any(|p| p.a as usize == verb_el)
                && a.params[i].group(2).iter().any(|p| p.a as usize == seq_el)
        })
        .ok_or(Error::Format("leevers: LandBattle has no Wait/Run BoolSelector"))?;
    a.set_prop_s32(sel_el, "CalculateTiming", 1)?;
    let mut swapped: usize = 0;
    let g2_b: usize = a.params[sel_el].pl[2][1] as usize;
    let g2_n: usize = a.params[sel_el].pl[2][0] as usize;
    for j in g2_b..g2_b + g2_n {
        let name: Option<&str> = a.pool.get(a.params[sel_el].plugs[j].b);
        if name == Some("True") {
            a.params[sel_el].plugs[j].a = seq_el as u32;
            swapped += 1;
        } else if name == Some("False") {
            a.params[sel_el].plugs[j].a = verb_el as u32;
            swapped += 1;
        }
    }
    if swapped != 2 {
        return Err(Error::Format("leevers: LandBattle BoolSelector lacks True/False plugs"));
    }
    a.link_bool(sel_el, "Input", target_el as i16, valid_out)?;
    finish(a)
}

pub fn chase_run(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    cut_query_bools(&mut a, FORBID_QUERY, "leevers: Run does not have exactly one forbid test", "leevers: nothing reads Run forbid test")?;
    let cancel_el: usize = (0..a.els.len())
        .find(|&i| {
            a.el_type(i) == 7
                && a.params[i].group(2).iter().any(|p| a.pool.get(p.b) == Some("True") && a.el_name(p.a as usize) == "ExecuteGenericBoolForceResult")
                && a.params[i].group(2).iter().any(|p| a.pool.get(p.b) == Some("False") && a.el_name(p.a as usize) == "ExecuteGenericSetResultNone")
        })
        .ok_or(Error::Format("leevers: Run has no IsCancelMoveInSquadMode selector"))?;
    a.force_bool(cancel_el, "Input", false)?;
    let timer_q: usize = a
        .find_els("QueryVFRCounterF32Input")
        .into_iter()
        .next()
        .ok_or(Error::Format("leevers: Run has no VFR timer"))?;
    let timer_sel: usize = (0..a.els.len())
        .find(|&i| a.el_type(i) == 7 && a.input_ids(i, BOOL).into_iter().any(|g| a.input(BOOL, g).is_some_and(|x| x.src == timer_q as i16)))
        .ok_or(Error::Format("leevers: Run has no timer selector"))?;
    a.force_bool(timer_sel, "Input", false)?;
    let fwd_sel: usize = (0..a.els.len())
        .find(|&i| {
            a.el_type(i) == 7
                && a.input_ids(i, BOOL).into_iter().any(|g| a.input(BOOL, g).is_some_and(|x| x.src >= 0 && a.el_name(x.src as usize) == "QueryBSAGetActionVerbArgs"))
                && a.params[i].group(2).iter().any(|p| {
                    a.pool.get(p.b) == Some("True")
                        && a.el_name(p.a as usize) == "ExecuteBlackboardSetVec3fToBlackBoard"
                        && a.prop_str(p.a as usize, "BlackboardKey") == Some("MoveDir")
                })
        })
        .ok_or(Error::Format("leevers: Run has no Actor.Forward fallback selector"))?;
    a.force_bool(fwd_sel, "Input", false)?;
    let update_el: usize = a
        .find_els("ExecuteBlackboardSetVec3fToBlackBoard")
        .into_iter()
        .find(|&i| {
            if a.prop_str(i, "BlackboardKey") != Some("MoveDir") {
                return false;
            }
            let Some(g) = a.find_in(i, VEC3F, "Vector") else {
                return false;
            };
            let Some(inp) = a.input(VEC3F, g) else {
                return false;
            };
            inp.src >= 0
                && a.el_name(inp.src as usize) == "QueryMathCalcDirAndDistToTarget"
                && a.prop_bool(inp.src as usize, "CalcOnXZPlane") == Some(true)
                && a.prop_bool(inp.src as usize, "OutputOnlyOnEnter") == Some(false)
                && a.find_in(inp.src as usize, VEC3F, "StartPosition")
                    .and_then(|sg| a.input(VEC3F, sg))
                    .is_some_and(|x| x.src >= 0 && a.el_name(x.src as usize) == "QueryActorGetPosition")
        })
        .ok_or(Error::Format("leevers: Run has no live TargetDirection MoveDir setter"))?;
    a.set_prop_bool(update_el, "ExecuteOnce", false)?;
    let repel_sel: usize = (0..a.els.len())
        .find(|&i| a.el_type(i) == 7 && a.input_ids(i, BOOL).into_iter().any(|g| a.input(BOOL, g).is_some_and(|x| x.src >= 0 && a.el_name(x.src as usize) == "QueryPhysicsIsRepeledByOtherLeever")))
        .ok_or(Error::Format("leevers: Run has no repel selector"))?;
    let chase_sim: usize = a.params[repel_sel]
        .group(2)
        .iter()
        .find(|p| a.pool.get(p.b) == Some("False") && a.el_type(p.a as usize) == 3)
        .map(|p| p.a as usize)
        .ok_or(Error::Format("leevers: Run has no chase Simultaneous node"))?;
    let b: u32 = a.params[chase_sim].group(2).first().ok_or(Error::Format("leevers: Run chase Simultaneous has no children"))?.b;
    a.params[chase_sim].add_plug(2, 0, Plug { a: update_el as u32, b, extra: Vec::new() })?;
    finish(a)
}

pub fn chase_disappear(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    cut_query_bools(&mut a, FORBID_QUERY, "leevers: Disappear does not have exactly one forbid test", "leevers: nothing reads Disappear forbid test")?;
    finish(a)
}

pub fn chase_brain(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let searches: Vec<usize> = a.find_els(TARGET_SEARCH);
    let [search] = searches.as_slice() else {
        return Err(Error::Format("leevers: brain root does not have one PerceptionTargetSearchAndSet"));
    };
    let search: usize = *search;
    a.force_s32(search, "SenseType", 0)?;
    finish(a)
}

pub fn clean_utility(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let anchors: Vec<usize> = a.find_els(ANCHOR_HOME);
    let [anchor] = anchors.as_slice() else {
        return Err(Error::Format("leevers: utility root does not have one ExecuteSetHomePosFromRoomAnchor"));
    };
    let anchor: usize = *anchor;
    let (sim_el, pos): (usize, usize) = (0..a.els.len())
        .filter(|&i| a.el_type(i) == 3)
        .find_map(|i| a.params.get(i).and_then(|p| p.group(2).iter().position(|pl| pl.a as usize == anchor)).map(|pos| (i, pos)))
        .ok_or(Error::Format("leevers: utility Simultaneous does not call ExecuteSetHomePosFromRoomAnchor"))?;
    a.params[sim_el].remove_plug(2, pos)?;
    finish(a)
}

pub fn patch_perception(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let Node::Map(ref mut _root) = y.root else {
        return Err(Error::Format("leevers: perception root is not a map"));
    };
    y.root.set("IsForceNormalCalcMethod", Node::Bool(true));
    y.root.set("IsForceSystemRange", Node::Bool(true));
    y.root.set("ForceSystemRange", Node::F32(SYSTEM_RANGE));
    y.root.set("UseSight", Node::Bool(false));
    y.root.set("UseIntuition", Node::Bool(false));
    y.root.set("DisableIfInsideEnemyForbidArea", Node::Bool(false));
    y.root.set("NoReceiveEmitInEnemyForbidArea", Node::Bool(false));
    y.write()
}


pub fn actor_param(class: &str) -> Res<Vec<u8>> {
    let mut inner: Node = Node::Map(Vec::new());
    inner.set("BSARef", Node::Str(format!("?{}", bsa_file(class))));
    inner.set("PerceptionReceiverRef", Node::Str(format!("?{}", perception_file(class))));
    if class == GIANT_CLASS {
        inner.set("GameParameterTableRef", Node::Str(format!("?{}", table_file(class))));
        inner.set("LifeRef", Node::Str(format!("?{}", life_file(class))));
    }
    let y: Byml = Byml { root: Node::Map(vec![("$parent".to_string(), Node::Str(work(&actor_file(BASE)))), ("Components".to_string(), inner)]), version: 7, big: false };
    y.write()
}

fn titled(raw: &[u8], path: &str) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    retitle(&mut a, stem(path));
    finish(a)
}

pub fn patch_action_root(raw: &[u8], class: &str) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    for m in MODULES {
        let dst: String = mod_file_of(class, m);
        let at: Vec<usize> = a.find_els(stem(m));
        if at.len() != 1 {
            return Err(Error::Msg(format!("leever gate: action root does not name {} once", stem(m))));
        }
        rename(&mut a, at[0], stem(&dst));
        repoint(&mut a, file(m), file(&dst))?;
    }
    retitle(&mut a, stem(&action_root_file(class)));
    finish(a)
}

pub fn patch_bsa(raw: &[u8], class: &str) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let updates: [(&str, &str, String); 4] = [
        ("ActionSlotMainAin", BSA_ACTION_OLD, format!("Work/AI/Root/Enemy/{}.ain", stem(&action_root_file(class)))),
        ("BrainAinPath", BSA_BRAIN_OLD, format!("Work/AI/Root/Enemy/{}.ain", stem(&brain_file(class)))),
        ("UtilityAinPath", BSA_UTIL_OLD, format!("Work/AI/Root/{}.ain", stem(&utility_file(class)))),
        ("SchedulerParamPath", &work(SCHED_FILE), work(&sched_file(class))),
    ];
    for (key, want, next) in updates {
        if y.root.get(key).and_then(Node::as_str) != Some(want) {
            return Err(Error::Msg(format!("leever gate: BSAParam {key} does not match {want}")));
        }
        y.root.set(key, Node::Str(next));
    }
    y.write()
}

pub fn patch_sched(raw: &[u8], class: &str) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let verbs: &mut Vec<Node> = y.root.get_mut("BrainVerbs").and_then(Node::as_arr_mut).ok_or(Error::Format("leever gate: SchedulerParam has no BrainVerbs"))?;
    let first: &mut Node = verbs.first_mut().ok_or(Error::Format("leever gate: SchedulerParam BrainVerbs is empty"))?;
    if first.get("ActionSeqContainer").and_then(Node::as_str) != Some(work(SEQ_FILE).as_str()) {
        return Err(Error::Format("leever gate: SchedulerParam first verb does not reference Leever LandBattle"));
    }
    first.set("ActionSeqContainer", Node::Str(work(&seq_file(class))));
    y.write()
}

pub fn patch_seq(raw: &[u8], class: &str) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let seqs: &mut Vec<Node> = y.root.get_mut("ActionSeqs").and_then(Node::as_arr_mut).ok_or(Error::Format("leever gate: ActionSeqContainer has no ActionSeqs"))?;
    let battle: &mut Node = seqs.get_mut(1).ok_or(Error::Format("leever gate: ActionSeqContainer lacks LandBattle entry"))?;
    if battle.get("AinPath").and_then(Node::as_str) != Some(SEQ_AIN_OLD) {
        return Err(Error::Format("leever gate: ActionSeqContainer LandBattle AinPath differs"));
    }
    battle.set("AinPath", Node::Str(format!("Work/AI/Root/{}.ain", stem(&land_file(class)))));
    y.write()
}

fn set_int(y: &mut Byml, key: &str, v: i32) -> Res<()> {
    let n: Node = match y.root.get(key) {
        Some(Node::I32(_)) => Node::I32(v),
        Some(Node::U32(_)) => Node::U32(v as u32),
        Some(Node::F32(_)) => Node::F32(v as f32),
        _ => return Err(Error::Msg(format!("leever gate: the file has no number {key}, the game files differ"))),
    };
    y.root.set(key, n);
    Ok(())
}

pub fn life(base: &[u8], class: &str) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    if !matches!(y.root.get("LifeParameters"), Some(Node::Str(_))) {
        return Err(Error::Format("leever gate: the life file does not name its life parameters"));
    }
    y.root.set("LifeParameters", Node::Str(work(&life_params_file(class))));
    y.write()
}

pub fn life_params(base: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    set_int(&mut y, "MaxLife", GIANT_LIFE)?;
    y.write()
}

pub fn attack(base: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    set_int(&mut y, "BaseAttackPower", GIANT_ATTACK)?;
    y.write()
}

pub fn table(class: &str) -> Res<Vec<u8>> {
    let y: Byml = Byml { root: Node::Map(vec![("$parent".to_string(), Node::Str(work(TABLE_FILE))), ("Components".to_string(), Node::Map(vec![("gamebalance_AttackParam".to_string(), Node::Str(format!("?{}", attack_file(class))))]))]), version: 7, big: false };
    y.write()
}

pub fn build(base: &[Entry], modules: &[Entry], class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(Error::Msg(format!("leever gate: the {BASE} pack already holds files named {class}")));
    }
    let mut out: Vec<Entry> = base.to_vec();
    let land_path: String = land_file(class);
    let land_data: Vec<u8> = chase_land(&stay(&unbury(&get(base, LAND)?.data)?)?)?;
    out.push(Entry { name: land_path.clone(), data: titled(&land_data, &land_path)? });
    out.push(Entry { name: action_root_file(class), data: patch_action_root(&get(base, ACTION_ROOT)?.data, class)? });
    for m in MODULES {
        let dst: String = mod_file_of(class, m);
        let unburied: Vec<u8> = unbury(&get(modules, m)?.data)?;
        let patched: Vec<u8> = if m == RUN_MOD {
            chase_run(&unburied)?
        } else if m == DISAPPEAR_MOD {
            chase_disappear(&unburied)?
        } else {
            unburied
        };
        out.push(Entry { name: dst.clone(), data: titled(&patched, &dst)? });
    }
    let b_path: String = brain_file(class);
    out.push(Entry { name: b_path.clone(), data: titled(&chase_brain(&get(modules, BRAIN)?.data)?, &b_path)? });
    let u_path: String = utility_file(class);
    out.push(Entry { name: u_path.clone(), data: titled(&clean_utility(&get(modules, UTILITY)?.data)?, &u_path)? });
    out.push(Entry { name: bsa_file(class), data: patch_bsa(&get(base, BSA_FILE)?.data, class)? });
    out.push(Entry { name: sched_file(class), data: patch_sched(&get(base, SCHED_FILE)?.data, class)? });
    out.push(Entry { name: seq_file(class), data: patch_seq(&get(base, SEQ_FILE)?.data, class)? });
    out.push(Entry { name: perception_file(class), data: patch_perception(&get(base, PERC_FILE)?.data)? });
    out.push(Entry { name: actor_file(class), data: actor_param(class)? });
    if class == GIANT_CLASS {
        out.push(Entry { name: life_file(class), data: life(&get(base, LIFE_FILE)?.data, class)? });
        out.push(Entry { name: life_params_file(class), data: life_params(&get(base, LIFE_PARAMS_FILE)?.data)? });
        out.push(Entry { name: attack_file(class), data: attack(&get(base, ATTACK_FILE)?.data)? });
        out.push(Entry { name: table_file(class), data: table(class)? });
    }
    Ok(out)
}

pub fn rows(info: &mut Byml, game: &mut Byml, class: &str, base_len: usize, len: usize) -> Res<usize> {
    let mut a: Node = rows::need(info, BASE, ACTOR_INFO)?.clone();
    let h: i32 = heap(rows::own_heap(info, BASE)?, base_len, len)?;
    let v: Node = match a.get(HEAP) {
        Some(Node::U32(_)) => Node::U32(h.max(0) as u32),
        _ => Node::I32(h),
    };
    a.set(HEAP, v);
    a.set(ROW_ID, Node::Str(class.to_string()));
    let mut g: Node = rows::need(game, BASE, GAME_ACTOR_INFO)?.clone();
    g.set(ROW_ID, Node::Str(class.to_string()));
    if rows::find(info, class).is_some() || rows::find(game, class).is_some() {
        return Err(Error::Msg(format!("leever gate: the actor tables already hold {class}")));
    }
    let i: usize = rows::insert(info, a)?;
    let j: usize = rows::insert(game, g)?;
    if i != j {
        return Err(Error::Msg(format!("leever gate: {class} sits at {i} in the actor table and at {j} in the game actor table")));
    }
    Ok(i)
}

pub fn tags(t: &mut Table, class: &str) -> Res<()> {
    let own: Vec<String> = t.tags_of(BASE);
    if own.is_empty() {
        return Err(Error::Msg(format!("leever gate: {BASE} has no tag row, the game files differ")));
    }
    if t.find(class).is_some() {
        return Err(Error::Msg(format!("leever gate: the tag table already holds {class}")));
    }
    t.insert(class, &own)?;
    Ok(())
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str]) -> Res<Made> {
    let mut m: Made = Made::default();
    let bz: Vec<u8> = match have(&pack_of(BASE)) {
        Some(z) => z,
        None => rf.read(&pack_of(BASE))?,
    };
    let braw: Vec<u8> = rf.zs.decompress(&bz)?;
    let base: Vec<Entry> = sarc::parse(&braw)?;
    let pid: u32 = dict_id(&bz).unwrap_or(PACK_DICT);
    let modules: Vec<Entry> = sarc::parse(&rf.read_zs(GLOBAL)?)?;
    let near: Vec<(String, usize)> = base.iter().chain(modules.iter()).map(|e| (e.name.clone(), e.data.len())).collect();
    let (iraw, iid): (Vec<u8>, u32) = current(rf, have, ACTOR_INFO)?;
    let (graw, gid): (Vec<u8>, u32) = current(rf, have, GAME_ACTOR_INFO)?;
    let (traw, tid): (Vec<u8>, u32) = current(rf, have, TAG)?;
    let mut info: Byml = Byml::parse(&iraw)?;
    let mut game: Byml = Byml::parse(&graw)?;
    let mut tag: Table = Table::parse(&traw)?;
    for class in classes {
        if rf.has(&pack_of(class))? {
            return Err(Error::Msg(format!("leever gate: the game already ships {class}")));
        }
        let es: Vec<Entry> = build(&base, &modules, class)?;
        let raw: Vec<u8> = sarc::write(&es)?;
        for p in own(class) {
            m.sizes.push((p.clone(), file_size(rst, &near, &p, get(&es, &p)?.data.len())?));
        }
        for e in es.iter().filter(|e| rst.get(&e.name).is_some()) {
            let was: usize = base.iter().chain(modules.iter()).find(|b| b.name == e.name).map(|b| b.data.len()).unwrap_or(e.data.len());
            if e.data.len() > was {
                m.grown.push((e.name.clone(), was, e.data.len()));
            }
        }
        m.sizes.push((pack_of(class), pack_size(raw.len())?));
        m.outs.push(Out { path: pack_of(class), z: zs::compress_raw(&raw, Some(pid))?, old: 0, new: raw.len() });
        rows(&mut info, &mut game, class, braw.len(), raw.len())?;
        tags(&mut tag, class)?;
    }
    for (p, y, old, id) in [(ACTOR_INFO, &info, iraw.len(), iid), (GAME_ACTOR_INFO, &game, graw.len(), gid)] {
        let out: Vec<u8> = y.write()?;
        m.outs.push(Out { path: p.to_string(), z: zs::compress_raw(&out, Some(id))?, old, new: out.len() });
    }
    let tout: Vec<u8> = tag.write()?;
    m.outs.push(Out { path: TAG.to_string(), z: zs::compress_raw(&tout, Some(tid))?, old: traw.len(), new: tout.len() });
    Ok(m)
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    if classes.is_empty() {
        return Ok(0);
    }
    let root: PB = pk.work.join("romfs");
    if rst.is_none() {
        *rst = Some(rsizetable::load(rf)?);
    }
    let t: &mut Rst = rst.as_mut().ok_or(Error::Format("leever gate: no size table"))?;
    let have = |p: &str| -> Option<Vec<u8>> { fs::read(p.split('/').fold(root.clone(), |a, s| a.join(s))).ok() };
    let m: Made = stage(rf, &have, t, classes)?;
    for o in &m.outs {
        pk.write_romfs(&o.path, &o.z)?;
    }
    sized(rf, t, &m)?;
    Ok(m.outs.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dump() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn readers(a: &Ainb) -> usize {
        let q: i16 = a.find_els(SAND_QUERY)[0] as i16;
        (0..a.els.len()).map(|i| a.input_ids(i, BOOL).into_iter().filter(|g| a.input(BOOL, *g).is_some_and(|x| x.src == q)).count()).sum()
    }

    fn entries(rf: &mut Romfs, path: &str) -> Vec<Entry> {
        sarc::parse(&rf.read_zs(path).unwrap()).unwrap()
    }

    fn made(rf: &mut Romfs) -> Made {
        let t: Rst = rsizetable::load(rf).unwrap();
        stage(rf, &none, &t, &[SMALL_CLASS, GIANT_CLASS]).unwrap()
    }

    #[test]
    fn a_graph_without_a_sand_test_is_refused() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let es: Vec<Entry> = entries(&mut rf, &pack_of("Enemy_Leever"));
        assert!(unbury(&get(&es, "AI/Enemy_Leever.action.root.ainb").unwrap().data).is_err());
    }

    #[test]
    fn the_clone_graphs_do_not_read_the_sand_test_and_keep_every_other_node() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let base: Vec<Entry> = entries(&mut rf, &pack_of(BASE));
        let modules: Vec<Entry> = entries(&mut rf, GLOBAL);
        let es: Vec<Entry> = build(&base, &modules, SMALL_CLASS).unwrap();
        for n in MODULES.iter().copied().chain([LAND]) {
            let (from, dst): (&[Entry], String) = if n == LAND { (&base, land_file(SMALL_CLASS)) } else { (&modules, mod_file_of(SMALL_CLASS, n)) };
            let old: Ainb = Ainb::parse(&get(from, n).unwrap().data).unwrap();
            let new: Ainb = Ainb::parse(&get(&es, &dst).unwrap().data).unwrap();
            assert!(readers(&old) > 0, "{n}");
            assert_eq!(readers(&new), 0, "{dst}");
            assert!(audit(&new).is_empty(), "{dst}");
            assert_eq!(new.els.len(), old.els.len(), "{dst}");
        }
    }

    #[test]
    fn the_clone_packs_isolate_their_ai_from_global_and_patch_all_graphs() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let base: Vec<Entry> = entries(&mut rf, &pack_of(BASE));
        let modules: Vec<Entry> = entries(&mut rf, GLOBAL);
        for class in [SMALL_CLASS, GIANT_CLASS] {
            let es: Vec<Entry> = build(&base, &modules, class).unwrap();
            let owned: Vec<String> = own(class);
            assert_eq!(es.len(), base.len() + owned.len(), "{class}");
            for b in &base {
                assert_eq!(get(&es, &b.name).unwrap().data, b.data, "{}", b.name);
            }
            for p in &owned {
                assert!(es.iter().any(|e| e.name == *p), "{class} missing {p}");
                assert!(modules.iter().all(|g| g.name != *p), "{class} collides with AI.Global: {p}");
            }
            let act: Byml = Byml::parse(&get(&es, &actor_file(class)).unwrap().data).unwrap();
            assert_eq!(act.root.get("Components").and_then(|c| c.get("BSARef")).and_then(Node::as_str), Some(format!("?{}", bsa_file(class)).as_str()));
            let bsa: Byml = Byml::parse(&get(&es, &bsa_file(class)).unwrap().data).unwrap();
            assert_eq!(bsa.root.get("BrainAinPath").and_then(Node::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(&brain_file(class))).as_str()));
            assert_eq!(bsa.root.get("UtilityAinPath").and_then(Node::as_str), Some(format!("Work/AI/Root/{}.ain", stem(&utility_file(class))).as_str()));
            assert_eq!(bsa.root.get("ActionSlotMainAin").and_then(Node::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(&action_root_file(class))).as_str()));
            assert_eq!(bsa.root.get("SchedulerParamPath").and_then(Node::as_str), Some(work(&sched_file(class)).as_str()));
            let aroot: Ainb = Ainb::parse(&get(&es, &action_root_file(class)).unwrap().data).unwrap();
            assert!(audit(&aroot).is_empty(), "{class} action root audit: {:?}", audit(&aroot));
            for m in MODULES {
                let dst: String = mod_file_of(class, m);
                assert!(super::super::floormaster_mini::files(&aroot).contains(&file(&dst)));
            }
            let perc: Byml = Byml::parse(&get(&es, &perception_file(class)).unwrap().data).unwrap();
            assert_eq!(perc.root.get("IsForceNormalCalcMethod"), Some(&Node::Bool(true)));
            assert_eq!(perc.root.get("IsForceSystemRange"), Some(&Node::Bool(true)));
            assert_eq!(perc.root.get("ForceSystemRange"), Some(&Node::F32(SYSTEM_RANGE)));
            assert_eq!(perc.root.get("UseSight"), Some(&Node::Bool(false)));
            assert_eq!(perc.root.get("UseIntuition"), Some(&Node::Bool(false)));
            assert_eq!(perc.root.get("DisableIfInsideEnemyForbidArea"), Some(&Node::Bool(false)));
            assert_eq!(perc.root.get("NoReceiveEmitInEnemyForbidArea"), Some(&Node::Bool(false)));
            let brain: Ainb = Ainb::parse(&get(&es, &brain_file(class)).unwrap().data).unwrap();
            assert!(audit(&brain).is_empty(), "{class} brain audit: {:?}", audit(&brain));
            let ts: usize = brain.find_els(TARGET_SEARCH)[0];
            assert_eq!(brain.in_s32(ts, "SenseType"), Some(0));
            assert_eq!(brain.in_s32(ts, "TargetSlot"), Some(0));
            let util: Ainb = Ainb::parse(&get(&es, &utility_file(class)).unwrap().data).unwrap();
            assert!(audit(&util).is_empty(), "{class} utility audit: {:?}", audit(&util));
            let anch: usize = util.find_els(ANCHOR_HOME)[0];
            assert!(!(0..util.els.len()).filter(|&i| util.el_type(i) == 3).any(|i| util.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == anch))));
            let land: Ainb = Ainb::parse(&get(&es, &land_file(class)).unwrap().data).unwrap();
            assert!(audit(&land).is_empty(), "{class} land audit: {:?}", audit(&land));
            let v: usize = land.find_els(SET_VERB)[0];
            assert_eq!(land.in_s32(v, "ActionVerb"), Some(WAIT_VERB));
            assert_eq!(land.prop_s32(v, "ResultPolicy"), Some(0));
            let f_el: usize = land.find_els("SelectorGenericBoolForceResult")[0];
            let f_g: usize = land.find_in(f_el, BOOL, "IsForce").unwrap();
            assert_eq!(land.input(BOOL, f_g).map(|x| x.src), Some(-1));
            let sel: usize = (0..land.els.len()).find(|&i| land.el_type(i) == 7).unwrap();
            assert_eq!(land.prop_s32(sel, "CalculateTiming"), Some(1));
            let tgt_el: usize = land.find_els("QueryTargetGetTargetInfoActor").into_iter().find(|&i| land.in_s32(i, "TargetSlot") == Some(0)).unwrap();
            let tgt_in: crate::ainb::Input = land.input(BOOL, land.find_in(sel, BOOL, "Input").unwrap()).unwrap();
            assert_eq!(tgt_in.src, tgt_el as i16);
            let out_off: usize = (land.params[tgt_el].ioe[BOOL][2] as usize + tgt_in.plug as usize) * 4;
            let out_word: u32 = u32::from_le_bytes(land.outs[BOOL][out_off..out_off + 4].try_into().unwrap());
            assert_ne!(out_word & crate::ainb::build::LINKED, 0);
            let qs: usize = u16::from_le_bytes([land.els[sel][0x24], land.els[sel][0x25]]) as usize;
            let qn: usize = u16::from_le_bytes([land.els[sel][0x26], land.els[sel][0x27]]) as usize;
            assert_eq!(qn, 1);
            assert_eq!(u16::from_le_bytes([land.qids[qs * 4], land.qids[qs * 4 + 1]]) as usize, land.query_pos(tgt_el).unwrap());
            let run: Ainb = Ainb::parse(&get(&es, &mod_file_of(class, RUN_MOD)).unwrap().data).unwrap();
            assert!(audit(&run).is_empty(), "{class} run audit: {:?}", audit(&run));
            let f: i16 = run.find_els(FORBID_QUERY)[0] as i16;
            assert!((0..run.els.len()).all(|i| run.input_ids(i, BOOL).into_iter().all(|g| run.input(BOOL, g).is_none_or(|x| x.src != f))));
            let mv: usize = run.find_els("ExecuteBlackboardSetVec3fToBlackBoard").into_iter().find(|&i| run.prop_bool(i, "ExecuteOnce") == Some(false)).unwrap();
            assert_eq!(run.prop_str(mv, "BlackboardKey"), Some("MoveDir"));
            let g_mv: usize = run.find_in(mv, VEC3F, "Vector").unwrap();
            let dir_q: usize = run.input(VEC3F, g_mv).unwrap().src as usize;
            let sp_q: usize = run.input(VEC3F, run.find_in(dir_q, VEC3F, "StartPosition").unwrap()).unwrap().src as usize;
            assert_eq!(run.el_name(sp_q), "QueryActorGetPosition");
        }
    }

    #[test]
    fn the_giant_has_eight_times_the_life_and_more_attack_and_the_small_clone_keeps_the_fixed_ones() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let base: Vec<Entry> = entries(&mut rf, &pack_of(BASE));
        let modules: Vec<Entry> = entries(&mut rf, GLOBAL);
        let small: f32 = match Byml::parse(&get(&base, LIFE_PARAMS_FILE).unwrap().data).unwrap().root.get("MaxLife") {
            Some(Node::F32(v)) => *v,
            Some(Node::I32(v)) => *v as f32,
            Some(Node::U32(v)) => *v as f32,
            other => panic!("no life: {other:?}"),
        };
        assert_eq!(GIANT_LIFE as f32, small * 8.0);
        let es: Vec<Entry> = build(&base, &modules, GIANT_CLASS).unwrap();
        let l: Byml = Byml::parse(&get(&es, &life_params_file(GIANT_CLASS)).unwrap().data).unwrap();
        assert_eq!(l.root.get("MaxLife").map(|n| format!("{n:?}")), Byml::parse(&life_params(&get(&base, LIFE_PARAMS_FILE).unwrap().data).unwrap()).unwrap().root.get("MaxLife").map(|n| format!("{n:?}")));
        let a: Byml = Byml::parse(&get(&es, &attack_file(GIANT_CLASS)).unwrap().data).unwrap();
        let was: Byml = Byml::parse(&get(&base, ATTACK_FILE).unwrap().data).unwrap();
        assert_eq!(was.root.get("BaseAttackPower").map(|n| format!("{n:?}")), Some("I32(2)".to_string()));
        assert_eq!(a.root.get("BaseAttackPower").map(|n| format!("{n:?}")), Some(format!("I32({GIANT_ATTACK})")));
        let small_es: Vec<Entry> = build(&base, &modules, SMALL_CLASS).unwrap();
        assert!(small_es.iter().all(|e| e.name != life_file(SMALL_CLASS)));
    }

    #[test]
    fn the_vanilla_leever_packs_and_the_shared_ai_pack_are_never_written() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let vanilla: Vec<String> = ["Enemy_Leever", "Enemy_Leever_Big", "Enemy_Leever_Fixed"].iter().map(|n| pack_of(n)).chain([GLOBAL.to_string()]).collect();
        let m: Made = made(&mut rf);
        assert!(m.outs.iter().all(|o| !vanilla.contains(&o.path)));
        let paths: Vec<&str> = m.outs.iter().map(|o| o.path.as_str()).collect();
        assert!(paths.contains(&pack_of(SMALL_CLASS).as_str()) && paths.contains(&pack_of(GIANT_CLASS).as_str()));
        let o: crate::difficulty::Opts = crate::difficulty::Opts { gates: true, ..crate::difficulty::Opts::default() };
        let outs: Vec<Out> = crate::difficulty::stage(&mut rf, &o, &none, "seed").unwrap();
        assert!(!outs.is_empty());
        assert!(outs.iter().all(|x| !vanilla.contains(&x.path)));
    }

    #[test]
    fn the_actor_rows_and_tags_of_both_clones_follow_the_fixed_leever() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let m: Made = made(&mut rf);
        let info: Byml = Byml::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == ACTOR_INFO).unwrap().z).unwrap()).unwrap();
        let game: Byml = Byml::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == GAME_ACTOR_INFO).unwrap().z).unwrap()).unwrap();
        for c in [SMALL_CLASS, GIANT_CLASS] {
            assert!(rows::find(&info, c).is_some() && rows::find(&game, c).is_some(), "{c}");
        }
        assert!(rows::find(&info, BASE).is_some());
        let t: Table = Table::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == TAG).unwrap().z).unwrap()).unwrap();
        assert_eq!(t.tags_of(SMALL_CLASS), t.tags_of(BASE));
        assert_eq!(t.tags_of(GIANT_CLASS), t.tags_of(BASE));
    }

    #[test]
    fn the_edit_is_the_same_every_time() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let a: Made = made(&mut rf);
        let b: Made = made(&mut rf);
        assert!(a.outs.iter().zip(b.outs.iter()).all(|(x, y)| x.path == y.path && x.z == y.z));
        assert_eq!(a.sizes, b.sizes);
    }
}
