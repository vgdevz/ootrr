use super::floormaster_mini::{file, rename, repoint, stem};
use super::gerudo;
use super::poe;
use crate::custom_enemies::readback as rb;
use crate::ainb::{audit, retitle, Ainb};
use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::difficulty::respawn;
use crate::error::{Error as E, Res};
use crate::modpack::Pack;
use crate::pickup_pack::sizes::file_size;
use crate::romfs::Romfs as Rf;
use crate::rsizetable::{self, Rst};
use crate::sarc::{self, Entry};
use crate::staging::Out;

pub const BASE: &str = "Enemy_SkullKid";
pub const CLASS: &str = "Enemy_C_SkullKid";
pub const KIND: &str = CLASS;

pub const BB_TABLE: &str = "Component/Blackboard/BlackboardParamTable/Enemy_SkullKid.engine__component__BlackboardParamTable.bgyml";
pub const BB_TABLE_NEW: &str = "Component/Blackboard/BlackboardParamTable/Enemy_C_SkullKid.engine__component__BlackboardParamTable.bgyml";
pub const BB_INFO: &str = "Component/Blackboard/BlackboardInfo/Enemy_SkullKid.engine__component__BlackboardInfo.bgyml";
pub const BB_INFO_NEW: &str = "Component/Blackboard/BlackboardInfo/Enemy_C_SkullKid.engine__component__BlackboardInfo.bgyml";
pub const BREAKING_UP: &str = "Game/BSA/ActionSeqContainer/Enemy_SkullKid_BreakingUp.game__bsa__ActionSeqContainer.bgyml";
pub const BREAKING_UP_NEW: &str = "Game/BSA/ActionSeqContainer/Enemy_C_SkullKid_BreakingUp.game__bsa__ActionSeqContainer.bgyml";
pub const SCHED: &str = "BSA/SchedulerParam/Enemy_SkullKid.game__bsa__SchedulerParam.bgyml";
pub const SCHED_NEW: &str = "BSA/SchedulerParam/Enemy_C_SkullKid.game__bsa__SchedulerParam.bgyml";
pub const BRAIN_ROOT: &str = "AI/Enemy_SkullKid.brain.root.ainb";
pub const BRAIN_ROOT_NEW: &str = "AI/Enemy_C_SkullKid.brain.root.ainb";
pub const BRAIN_BATTLE: &str = "AI/SkullKid.brain.landbattle.module.ainb";
pub const BRAIN_BATTLE_NEW: &str = "AI/SkullKidC.brain.landbattle.module.ainb";
pub const BRAIN_DMG: &str = "AI/SkullKid.brain.returnfromdamage.module.ainb";
pub const BRAIN_DMG_NEW: &str = "AI/SkullKidC.brain.returnfromdamage.module.ainb";
pub const BRAIN_WAIT: &str = "AI/SkullKid.brain.wait.module.ainb";
pub const BRAIN_WAIT_NEW: &str = "AI/SkullKidC.brain.wait.module.ainb";
pub const ACTION_ROOT: &str = "AI/Enemy_SkullKid.action.root.ainb";
pub const ACTION_ROOT_NEW: &str = "AI/Enemy_C_SkullKid.action.root.ainb";
pub const ACTION_HIT: &str = "AI/SkullKid.action.interruptsmallhit.module.ainb";
pub const ACTION_HIT_NEW: &str = "AI/SkullKidC.action.interruptsmallhit.module.ainb";
pub const UTIL_ROOT: &str = "AI/Enemy_SkullKid.utility.root.ainb";
pub const UTIL_ROOT_NEW: &str = "AI/Enemy_C_SkullKid.utility.root.ainb";
pub const BSA: &str = "Component/BSAParam/Enemy_SkullKid.game__component__BSAParam.bgyml";
pub const BSA_NEW: &str = "Component/BSAParam/Enemy_C_SkullKid.game__component__BSAParam.bgyml";
pub const DEATH: &str = "Component/DeathParam/Enemy_SkullKid.game__component__DeathParam.bgyml";
pub const DEATH_NEW: &str = "Component/DeathParam/Enemy_C_SkullKid.game__component__DeathParam.bgyml";
pub const DEATH_PROC: &str = "System/CombinationDataTableData/SkullKid_game__death__DeathReasonProcedures.pp__CombinationDataTableData.bgyml";
pub const DEATH_PROC_NEW: &str = "System/CombinationDataTableData/Enemy_C_SkullKid_game__death__DeathReasonProcedures.pp__CombinationDataTableData.bgyml";
pub const COMMON: &str = "GameParameter/EnemyCommonParam/Enemy_SkullKid.game__enemy__EnemyCommonParam.bgyml";
pub const COMMON_NEW: &str = "GameParameter/EnemyCommonParam/Enemy_C_SkullKid.game__enemy__EnemyCommonParam.bgyml";
pub const GPT: &str = "GameParameter/GameParameterTable/Enemy_SkullKid.engine__actor__GameParameterTable.bgyml";
pub const GPT_NEW: &str = "GameParameter/GameParameterTable/Enemy_C_SkullKid.engine__actor__GameParameterTable.bgyml";
pub const SRC_PERC: &str = "Component/PerceptionReceiverParam/Enemy_SkullKid.game__component__PerceptionReceiverParam.bgyml";
const PERC_REF: &str = "PerceptionReceiverRef";
const BSA_REF: &str = "BSARef";
const GPT_REF: &str = "GameParameterTableRef";
const BB_REF: &str = "BlackboardRef";
const DEATH_REF: &str = "DeathRef";
const DEATH_PROCS_KEY: &str = "DeathProcedures";
const IGNORE_DEATH: &str = "IsIgnoreThisDeathReason";
const ENABLE_DEATHS: [&str; 4] = ["FallIntoAbyss___Data", "Exploded___Data", "Burned___Data", "Crushed___Data"];
const TARGET_SEARCH: &str = "EnemyCommon.TargetSearchAndSet.module";
const SET_BOOL: &str = "ExecuteBlackboardSetBool";
const ACT_DODGE_KEY: &str = "SkullKid_IsActDodge";
const BOOL_SEL: u16 = 7;
const SIGHT_RANGE: f32 = 24.0;
const VERT_MIN: f32 = -30.0;

const FORCE_NOT_DISAPPEAR: &str = "SkullKid_IsForceNotDisappear";
const BOOL_ARR: &str = "BlackboardParamBoolArray";
const BB_KEY: &str = "BBKey";
const INIT_VAL: &str = "InitVal";
const SEQS_KEY: &str = "ActionSeqs";
const ACTION_VERB: &str = "ActionVerb";
const DISAPPEAR_ACTION: u32 = 3114405272;
const WAIT_ACTION: u32 = 3229853217;

const BATTLE_MODULE: &str = "SkullKid.brain.landbattle.module";
const LOST_SIGHT_PROP: &str = "LostSightOfEnemyBrainVerb";
const TERRITORY_PROP: &str = "TerritoryOutSideSetBrainVerb";
const VERB_SETTER: &str = "OneShotBSABrainVerbSetter";
const BRAIN_VERB_PROP: &str = "BrainVerb";
const DISAPPEAR_BRAIN: i32 = 39;
const BATTLE_BRAIN: i32 = 12;

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn placed(rf: &mut Rf, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

fn patch_blackboard(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let Nd::Map(root) = &mut y.root else {
        return Err(E::Format("skull kid fix: blackboard root is not a map"));
    };
    let arr: &mut Nd = root.iter_mut().find(|e| e.0 == BOOL_ARR).map(|e| &mut e.1).ok_or(E::Format("skull kid fix: blackboard lacks bool array"))?;
    let Nd::Arr(items) = arr else {
        return Err(E::Format("skull kid fix: blackboard bool array is not an array"));
    };
    let mut hit: usize = 0;
    for item in items.iter_mut() {
        if item.get(BB_KEY) == Some(&Nd::Str(FORCE_NOT_DISAPPEAR.to_string())) {
            if item.get(INIT_VAL) != Some(&Nd::Bool(false)) {
                return Err(E::Format("skull kid fix: ForceNotDisappear InitVal is not false"));
            }
            item.set(INIT_VAL, Nd::Bool(true));
            hit += 1;
        }
    }
    if hit != 1 {
        return Err(E::Format("skull kid fix: ForceNotDisappear entry missing or duplicated"));
    }
    rb::byml(&y, E::Format("skull kid fix: blackboard does not read back"))
}

fn patch_bb_info(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let tables: &mut Vec<Nd> = y
        .root
        .get_mut("BlackboardParamTables")
        .and_then(|v: &mut Nd| v.as_arr_mut())
        .ok_or(E::Format("skull kid fix: BlackboardInfo missing BlackboardParamTables"))?;
    let want: String = pk::work(BB_TABLE);
    let next: String = pk::work(BB_TABLE_NEW);
    let mut hit: usize = 0;
    for item in tables.iter_mut() {
        if item.as_str() == Some(want.as_str()) {
            *item = Nd::Str(next.clone());
            hit += 1;
        }
    }
    if hit != 1 {
        return Err(E::Msg(format!("skull kid fix: BlackboardInfo does not reference {want} once")));
    }
    y.write()
}

fn patch_breaking_up(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let Nd::Map(root) = &mut y.root else {
        return Err(E::Format("skull kid fix: BreakingUp root is not a map"));
    };
    let seqs: &mut Nd = root.iter_mut().find(|e| e.0 == SEQS_KEY).map(|e| &mut e.1).ok_or(E::Format("skull kid fix: BreakingUp lacks ActionSeqs"))?;
    let Nd::Arr(arr) = seqs else {
        return Err(E::Format("skull kid fix: BreakingUp ActionSeqs is not an array"));
    };
    let first: &mut Nd = arr.first_mut().ok_or(E::Format("skull kid fix: BreakingUp ActionSeqs is empty"))?;
    if first.get(ACTION_VERB) != Some(&Nd::U32(DISAPPEAR_ACTION)) {
        return Err(E::Format("skull kid fix: BreakingUp ActionVerb is not Disappear"));
    }
    first.set(ACTION_VERB, Nd::U32(WAIT_ACTION));
    rb::byml(&y, E::Format("skull kid fix: BreakingUp does not read back"))
}

fn patch_scheduler(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let Nd::Arr(verbs) = y.root.get_mut("BrainVerbs").ok_or(E::Format("skull kid fix: SchedulerParam has no BrainVerbs"))? else {
        return Err(E::Format("skull kid fix: BrainVerbs is not an array"));
    };
    let old_asc: String = pk::work(BREAKING_UP);
    let new_asc: String = pk::work(BREAKING_UP_NEW);
    let mut hit: usize = 0;
    for v in verbs.iter_mut() {
        if v.get("ActionSeqContainer").and_then(Nd::as_str) == Some(old_asc.as_str()) {
            v.set("ActionSeqContainer", Nd::Str(new_asc.clone()));
            hit += 1;
        }
    }
    if hit != 1 {
        return Err(E::Msg(format!("skull kid fix: SchedulerParam does not reference {old_asc} once")));
    }
    y.write()
}

fn patch_brain_root(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let mods: Vec<usize> = a.find_els(BATTLE_MODULE);
    let [i] = mods.as_slice() else {
        return Err(E::Format("skull kid fix: brain root lacks unique landbattle module"));
    };
    let battle_el: usize = *i;
    for prop in [LOST_SIGHT_PROP, TERRITORY_PROP] {
        if a.prop_s32(battle_el, prop) != Some(DISAPPEAR_BRAIN) {
            return Err(E::Msg(format!("skull kid fix: brain root {prop} is not {DISAPPEAR_BRAIN}")));
        }
        a.set_prop_s32(battle_el, prop, BATTLE_BRAIN)?;
    }
    rename(&mut a, battle_el, stem(BRAIN_BATTLE_NEW));
    repoint(&mut a, file(BRAIN_BATTLE), file(BRAIN_BATTLE_NEW))?;
    let dmgs: Vec<usize> = a.find_els(stem(BRAIN_DMG));
    if dmgs.is_empty() {
        return Err(E::Format("skull kid fix: brain root lacks returnfromdamage module"));
    }
    for j in dmgs {
        rename(&mut a, j, stem(BRAIN_DMG_NEW));
    }
    repoint(&mut a, file(BRAIN_DMG), file(BRAIN_DMG_NEW))?;
    let waits: Vec<usize> = a.find_els(stem(BRAIN_WAIT));
    if waits.is_empty() {
        return Err(E::Format("skull kid fix: brain root lacks wait module"));
    }
    for j in waits {
        rename(&mut a, j, stem(BRAIN_WAIT_NEW));
    }
    repoint(&mut a, file(BRAIN_WAIT), file(BRAIN_WAIT_NEW))?;
    retitle(&mut a, stem(BRAIN_ROOT_NEW));
    rb::sound(&a, format_args!("skull kid fix: brain root failed audit: "), "; ")?;
    rb::graph(&a, rb::Keep::Params, E::Format("skull kid fix: brain root does not read back"))
}

fn patch_brain_module(raw: &[u8], new_path: &str) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let mut count: usize = 0;
    for i in a.find_els(VERB_SETTER) {
        if a.prop_s32(i, BRAIN_VERB_PROP) == Some(DISAPPEAR_BRAIN) {
            a.set_prop_s32(i, BRAIN_VERB_PROP, BATTLE_BRAIN)?;
            count += 1;
        }
    }
    if count == 0 {
        return Err(E::Format("skull kid fix: brain module has no disappear BrainVerb setter"));
    }
    retitle(&mut a, stem(new_path));
    rb::sound(&a, format_args!("skull kid fix: brain module failed audit: "), "; ")?;
    rb::graph(&a, rb::Keep::Params, E::Format("skull kid fix: brain module does not read back"))
}

fn patch_brain_wait(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let searches: Vec<usize> = a.find_els(TARGET_SEARCH);
    let [ts] = searches.as_slice() else {
        return Err(E::Format("skull kid fix: brain wait lacks unique TargetSearchAndSet module"));
    };
    let ts: usize = *ts;
    if a.in_s32(ts, "SenseType") != Some(1) {
        return Err(E::Format("skull kid fix: brain wait TargetSearchAndSet SenseType is not 1"));
    }
    a.force_s32(ts, "SenseType", 0)?;
    retitle(&mut a, stem(BRAIN_WAIT_NEW));
    let errs: Vec<String> = audit(&a);
    if !errs.is_empty() {
        return Err(E::Msg(format!("skull kid fix: brain wait failed audit: {}", errs.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params || back.ins != a.ins {
        return Err(E::Format("skull kid fix: brain wait does not read back"));
    }
    Ok(out)
}

fn reaches_el(a: &Ainb, from: usize, target: usize, seen: &mut Vec<usize>) -> bool {
    if from == target {
        return true;
    }
    if seen.contains(&from) {
        return false;
    }
    seen.push(from);
    let kids: Vec<usize> = a.params.get(from).map(|p| p.group(2).iter().map(|pl| pl.a as usize).collect()).unwrap_or_default();
    kids.into_iter().any(|k| reaches_el(a, k, target, seen))
}

fn patch_action_hit(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let dodges: Vec<usize> = a.find_els(SET_BOOL).into_iter().filter(|&i| a.prop_str(i, "BlackboardKey") == Some(ACT_DODGE_KEY)).collect();
    let [dodge_el] = dodges.as_slice() else {
        return Err(E::Format("skull kid fix: interruptsmallhit lacks unique SkullKid_IsActDodge setter"));
    };
    let dodge_el: usize = *dodge_el;
    let sels: Vec<usize> = (0..a.els.len())
        .filter(|&i| {
            a.el_type(i) == BOOL_SEL
                && a.params[i]
                    .group(2)
                    .iter()
                    .any(|pl| a.s(pl.b) == "True" && reaches_el(&a, pl.a as usize, dodge_el, &mut Vec::new()))
        })
        .collect();
    let [sel_el] = sels.as_slice() else {
        return Err(E::Format("skull kid fix: interruptsmallhit lacks unique dodge BoolSelector"));
    };
    a.force_bool(*sel_el, "Input", false)?;
    a.force_bool(dodge_el, "Bool", false)?;
    retitle(&mut a, stem(ACTION_HIT_NEW));
    rb::sound(&a, format_args!("skull kid fix: interruptsmallhit failed audit: "), "; ")?;
    rb::graph(&a, rb::Keep::Ins, E::Format("skull kid fix: interruptsmallhit does not read back"))
}

fn patch_action_root(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let hits: Vec<usize> = a.find_els(stem(ACTION_HIT));
    if hits.is_empty() {
        return Err(E::Format("skull kid fix: action root lacks interruptsmallhit module"));
    }
    for i in hits {
        rename(&mut a, i, stem(ACTION_HIT_NEW));
    }
    repoint(&mut a, file(ACTION_HIT), file(ACTION_HIT_NEW))?;
    retitle(&mut a, stem(ACTION_ROOT_NEW));
    rb::sound(&a, format_args!("skull kid fix: action root failed audit: "), "; ")?;
    rb::graph(&a, rb::Keep::Ins, E::Format("skull kid fix: action root does not read back"))
}

fn patch_death_param(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let want: String = pk::work(DEATH_PROC);
    if y.root.get(DEATH_PROCS_KEY).and_then(Nd::as_str) != Some(want.as_str()) {
        return Err(E::Msg(format!("skull kid fix: DeathParam {DEATH_PROCS_KEY} does not match {want}")));
    }
    y.root.set(DEATH_PROCS_KEY, Nd::Str(pk::work(DEATH_PROC_NEW)));
    y.write()
}

fn patch_death_proc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let cells: &mut Nd = y.root.get_mut(respawn::CELLS).ok_or(E::Format("skull kid fix: DeathReasonProcedures lacks CellList"))?;
    for k in ENABLE_DEATHS {
        let c: &mut Nd = cells.get_mut(k).ok_or_else(|| E::Msg(format!("skull kid fix: DeathReasonProcedures lacks {k}")))?;
        if c.get(IGNORE_DEATH) != Some(&Nd::Bool(true)) {
            return Err(E::Msg(format!("skull kid fix: DeathReasonProcedures {k} {IGNORE_DEATH} is not true")));
        }
        c.set(IGNORE_DEATH, Nd::Bool(false));
    }
    y.write()
}

fn patch_util(raw: &[u8]) -> Res<Vec<u8>> {
    let cleaned: Vec<u8> = poe::patch_utility_anchor(raw, UTIL_ROOT)?.0;
    let mut a: Ainb = Ainb::parse(&cleaned)?;
    retitle(&mut a, stem(UTIL_ROOT_NEW));
    rb::sound(&a, format_args!("skull kid fix: utility root failed audit: "), "; ")?;
    rb::graph(&a, rb::Keep::Params, E::Format("skull kid fix: utility root does not read back"))
}

fn patch_bsa(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let updates: [(&str, &str, &str); 3] = [
        ("ActionSlotMainAin", ACTION_ROOT, ACTION_ROOT_NEW),
        ("BrainAinPath", BRAIN_ROOT, BRAIN_ROOT_NEW),
        ("UtilityAinPath", UTIL_ROOT, UTIL_ROOT_NEW),
    ];
    for (key, old_path, new_path) in updates {
        let want: String = format!("Work/AI/Root/Enemy/{}.ain", stem(old_path));
        if y.root.get(key).and_then(Nd::as_str) != Some(want.as_str()) {
            return Err(E::Msg(format!("skull kid fix: BSAParam {key} does not match {want}")));
        }
        y.root.set(key, Nd::Str(format!("Work/AI/Root/Enemy/{}.ain", stem(new_path))));
    }
    let old_sched: String = pk::work(SCHED);
    if y.root.get("SchedulerParamPath").and_then(Nd::as_str) != Some(old_sched.as_str()) {
        return Err(E::Msg(format!("skull kid fix: BSAParam SchedulerParamPath does not match {old_sched}")));
    }
    y.root.set("SchedulerParamPath", Nd::Str(pk::work(SCHED_NEW)));
    y.write()
}

fn patch_common(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    y.root.set("IsEnableOutRoomHomePos", Nd::Bool(true));
    y.root.set("IsReturnToHomePosition", Nd::Bool(false));
    y.write()
}

fn patch_gpt(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let comps: &mut Nd = y.root.get_mut("Components").ok_or(E::Format("skull kid fix: GameParameterTable has no Components"))?;
    let want: String = format!("?{COMMON}");
    if comps.get("EnemyCommonParam").and_then(Nd::as_str) != Some(want.as_str()) {
        return Err(E::Msg(format!("skull kid fix: GameParameterTable EnemyCommonParam does not match {want}")));
    }
    comps.set("EnemyCommonParam", Nd::Str(format!("?{COMMON_NEW}")));
    y.write()
}

fn patch_sight(sight: &mut Nd) {
    sight.set("DiscoverHorizontalRange", Nd::F32(SIGHT_RANGE));
    sight.set("DiscoverVerticalRangeMin", Nd::F32(VERT_MIN));
    sight.set("DiscoverVerticalCloseRangeMin", Nd::F32(VERT_MIN));
}

fn patch_perc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    y.root.set("DisableIfInsideEnemyForbidArea", Nd::Bool(false));
    y.root.set("NoReceiveEmitInEnemyForbidArea", Nd::Bool(false));
    y.root.set("UseIntuition", Nd::Bool(true));
    let sight: &mut Nd = y.root.get_mut("SightParam").ok_or(E::Format("skull kid fix: perception lacks SightParam"))?;
    patch_sight(sight);
    let custom: &mut Nd = y.root.get_mut("CustomSightParam").ok_or(E::Format("skull kid fix: perception lacks CustomSightParam"))?;
    let ret: &mut Nd = custom.get_mut("ReturnFromDamage").ok_or(E::Format("skull kid fix: CustomSightParam lacks ReturnFromDamage"))?;
    patch_sight(ret);
    rb::byml(&y, E::Format("skull kid fix: perception does not read back"))
}

fn entry<'a>(es: &'a [Entry], path: &str) -> Res<&'a Entry> {
    es.iter().find(|e| e.name == path).ok_or_else(|| E::Msg(format!("skull kid fix: pack lacks {path}")))
}

pub fn build(base: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(E::Msg(format!("skull kid copy: the {from} pack already holds files named {class}")));
    }
    let mut out: Vec<Entry> = base.to_vec();
    out.push(Entry { name: BB_TABLE_NEW.to_string(), data: patch_blackboard(&entry(base, BB_TABLE)?.data)? });
    out.push(Entry { name: BB_INFO_NEW.to_string(), data: patch_bb_info(&entry(base, BB_INFO)?.data)? });
    out.push(Entry { name: BREAKING_UP_NEW.to_string(), data: patch_breaking_up(&entry(base, BREAKING_UP)?.data)? });
    out.push(Entry { name: SCHED_NEW.to_string(), data: patch_scheduler(&entry(base, SCHED)?.data)? });
    out.push(Entry { name: BRAIN_ROOT_NEW.to_string(), data: patch_brain_root(&entry(base, BRAIN_ROOT)?.data)? });
    let room_cut: Vec<u8> = poe::patch_land_room(&entry(base, BRAIN_BATTLE)?.data, BRAIN_BATTLE)?.0;
    out.push(Entry { name: BRAIN_BATTLE_NEW.to_string(), data: patch_brain_module(&room_cut, BRAIN_BATTLE_NEW)? });
    out.push(Entry { name: BRAIN_DMG_NEW.to_string(), data: patch_brain_module(&entry(base, BRAIN_DMG)?.data, BRAIN_DMG_NEW)? });
    out.push(Entry { name: BRAIN_WAIT_NEW.to_string(), data: patch_brain_wait(&entry(base, BRAIN_WAIT)?.data)? });
    out.push(Entry { name: ACTION_HIT_NEW.to_string(), data: patch_action_hit(&entry(base, ACTION_HIT)?.data)? });
    out.push(Entry { name: ACTION_ROOT_NEW.to_string(), data: patch_action_root(&entry(base, ACTION_ROOT)?.data)? });
    out.push(Entry { name: UTIL_ROOT_NEW.to_string(), data: patch_util(&entry(base, UTIL_ROOT)?.data)? });
    out.push(Entry { name: BSA_NEW.to_string(), data: patch_bsa(&entry(base, BSA)?.data)? });
    out.push(Entry { name: DEATH_NEW.to_string(), data: patch_death_param(&entry(base, DEATH)?.data)? });
    out.push(Entry { name: COMMON_NEW.to_string(), data: patch_common(&entry(base, COMMON)?.data)? });
    out.push(Entry { name: GPT_NEW.to_string(), data: patch_gpt(&entry(base, GPT)?.data)? });
    let dst_perc: String = pk::perception_file(class);
    out.push(Entry { name: dst_perc.clone(), data: patch_perc(&entry(base, SRC_PERC)?.data)? });
    out.push(Entry {
        name: pk::actor_file(class),
        data: pk::actor_param_with(
            from,
            &[
                (PERC_REF, format!("?{dst_perc}")),
                (BSA_REF, format!("?{BSA_NEW}")),
                (DEATH_REF, format!("?{DEATH_NEW}")),
                (GPT_REF, format!("?{GPT_NEW}")),
                (BB_REF, format!("?{BB_INFO_NEW}")),
            ],
        )?,
    });
    Ok(out)
}

pub fn stage(rf: &mut Rf, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    let mut m: Made = pk::stage_with(rf, have, rst, &[CLASS], base_of, build)?;
    let bz: Vec<u8> = pk::read_z(rf, have, &pk::pack_of(BASE))?;
    let braw: Vec<u8> = rf.zs.decompress(&bz)?;
    let base: Vec<Entry> = sarc::parse(&braw)?;
    let near: Vec<(String, usize)> = base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    let out_pack: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).ok_or(E::Format("skull kid fix: missing staged pack"))?;
    let raw: Vec<u8> = rf.zs.decompress(&out_pack.z)?;
    let es: Vec<Entry> = sarc::parse(&raw)?;
    let new_paths: [String; 16] = [
        pk::perception_file(CLASS),
        BB_TABLE_NEW.to_string(),
        BB_INFO_NEW.to_string(),
        BREAKING_UP_NEW.to_string(),
        SCHED_NEW.to_string(),
        BRAIN_ROOT_NEW.to_string(),
        BRAIN_BATTLE_NEW.to_string(),
        BRAIN_DMG_NEW.to_string(),
        BRAIN_WAIT_NEW.to_string(),
        ACTION_ROOT_NEW.to_string(),
        ACTION_HIT_NEW.to_string(),
        UTIL_ROOT_NEW.to_string(),
        BSA_NEW.to_string(),
        DEATH_NEW.to_string(),
        COMMON_NEW.to_string(),
        GPT_NEW.to_string(),
    ];
    for p in new_paths {
        let len: usize = entry(&es, &p)?.data.len();
        let learned: u32 = file_size(rst, &near, &p, len)?;
        let floor: u32 = if p == DEATH_NEW {
            rst.get(DEATH).map_or(0, |n| n.saturating_add(rsizetable::align(len as u64) as u32))
        } else {
            0
        };
        m.sizes.push((p.clone(), learned.max(floor)));
    }
    let peer: Vec<u8> = rf.read(DEATH_PROC)?;
    let dsrc: Vec<u8> = match have(DEATH_PROC) {
        Some(b) => b,
        None => peer.clone(),
    };
    let dt: Vec<u8> = patch_death_proc(&dsrc)?;
    m.sizes.push((DEATH_PROC_NEW.to_string(), gerudo::table_size(rst, DEATH_PROC, &peer, &dt)?));
    m.outs.push(Out { path: DEATH_PROC_NEW.to_string(), old: 0, new: dt.len(), z: dt });
    Ok(m)
}

pub fn write(rf: &mut Rf, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    if classes.is_empty() {
        return Ok(0);
    }
    pk::write_staged(rf, pack, rst, "skull kid copy: no size table", stage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::audit;
    use std::path::PathBuf as PB;

    fn game() -> Option<Rf> {
        let p: PB = PB::from(std::env::var_os("OOTRR_ROMFS")?);
        Rf::open(&p).ok()
    }

    #[test]
    fn skull_kid_copy_disables_all_disappear_triggers_and_passes_audit() {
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
        let made: Vec<Entry> = sarc::parse(&raw).unwrap();
        let vanilla: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(BASE)).unwrap()).unwrap();
        for b in &vanilla {
            let got: &Entry = made.iter().find(|e| e.name == b.name).unwrap();
            assert_eq!(got.data, b.data, "{CLASS} mutated vanilla path {}", b.name);
        }

        let act: By = By::parse(&made.iter().find(|e| e.name == pk::actor_file(CLASS)).unwrap().data).unwrap();
        assert_eq!(act.root.get("Components").and_then(|c| c.get(PERC_REF)).and_then(Nd::as_str), Some(format!("?{}", pk::perception_file(CLASS)).as_str()));
        assert_eq!(act.root.get("Components").and_then(|c| c.get(BSA_REF)).and_then(Nd::as_str), Some(format!("?{BSA_NEW}").as_str()));
        assert_eq!(act.root.get("Components").and_then(|c| c.get(DEATH_REF)).and_then(Nd::as_str), Some(format!("?{DEATH_NEW}").as_str()));
        assert_eq!(act.root.get("Components").and_then(|c| c.get(GPT_REF)).and_then(Nd::as_str), Some(format!("?{GPT_NEW}").as_str()));
        assert_eq!(act.root.get("Components").and_then(|c| c.get(BB_REF)).and_then(Nd::as_str), Some(format!("?{BB_INFO_NEW}").as_str()));

        let bb: By = By::parse(&made.iter().find(|e| e.name == BB_TABLE_NEW).unwrap().data).unwrap();
        let Some(Nd::Arr(items)) = bb.root.get(BOOL_ARR) else {
            panic!("missing bool array");
        };
        let row: &Nd = items.iter().find(|i| i.get(BB_KEY) == Some(&Nd::Str(FORCE_NOT_DISAPPEAR.to_string()))).unwrap();
        assert_eq!(row.get(INIT_VAL), Some(&Nd::Bool(true)));

        let bb_info: By = By::parse(&made.iter().find(|e| e.name == BB_INFO_NEW).unwrap().data).unwrap();
        let Some(Nd::Arr(tables)) = bb_info.root.get("BlackboardParamTables") else {
            panic!("missing BlackboardParamTables");
        };
        assert!(tables.iter().any(|t| t.as_str() == Some(pk::work(BB_TABLE_NEW).as_str())));
        assert!(!tables.iter().any(|t| t.as_str() == Some(pk::work(BB_TABLE).as_str())));

        let bu: By = By::parse(&made.iter().find(|e| e.name == BREAKING_UP_NEW).unwrap().data).unwrap();
        let Some(Nd::Arr(seqs)) = bu.root.get(SEQS_KEY) else {
            panic!("missing ActionSeqs");
        };
        assert_eq!(seqs[0].get(ACTION_VERB), Some(&Nd::U32(WAIT_ACTION)));

        let sched: By = By::parse(&made.iter().find(|e| e.name == SCHED_NEW).unwrap().data).unwrap();
        let Some(Nd::Arr(verbs)) = sched.root.get("BrainVerbs") else {
            panic!("missing BrainVerbs");
        };
        assert!(verbs.iter().any(|v| v.get("ActionSeqContainer").and_then(Nd::as_str) == Some(pk::work(BREAKING_UP_NEW).as_str())));
        assert!(!verbs.iter().any(|v| v.get("ActionSeqContainer").and_then(Nd::as_str) == Some(pk::work(BREAKING_UP).as_str())));

        let bsa: By = By::parse(&made.iter().find(|e| e.name == BSA_NEW).unwrap().data).unwrap();
        assert_eq!(bsa.root.get("ActionSlotMainAin").and_then(Nd::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(ACTION_ROOT_NEW)).as_str()));
        assert_eq!(bsa.root.get("BrainAinPath").and_then(Nd::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(BRAIN_ROOT_NEW)).as_str()));
        assert_eq!(bsa.root.get("UtilityAinPath").and_then(Nd::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(UTIL_ROOT_NEW)).as_str()));
        assert_eq!(bsa.root.get("SchedulerParamPath").and_then(Nd::as_str), Some(pk::work(SCHED_NEW).as_str()));

        let dp: By = By::parse(&made.iter().find(|e| e.name == DEATH_NEW).unwrap().data).unwrap();
        assert_eq!(dp.root.get(DEATH_PROCS_KEY).and_then(Nd::as_str), Some(pk::work(DEATH_PROC_NEW).as_str()));
        let dpo: &Out = m1.outs.iter().find(|o| o.path == DEATH_PROC_NEW).unwrap();
        let dt: By = By::parse(&dpo.z).unwrap();
        let dcells: &Nd = dt.root.get(respawn::CELLS).unwrap();
        for k in ENABLE_DEATHS {
            assert_eq!(dcells.get(k).and_then(|c| c.get(IGNORE_DEATH)), Some(&Nd::Bool(false)), "{k}");
        }

        let common: By = By::parse(&made.iter().find(|e| e.name == COMMON_NEW).unwrap().data).unwrap();
        assert_eq!(common.root.get("IsEnableOutRoomHomePos"), Some(&Nd::Bool(true)));
        assert_eq!(common.root.get("IsReturnToHomePosition"), Some(&Nd::Bool(false)));

        let gpt: By = By::parse(&made.iter().find(|e| e.name == GPT_NEW).unwrap().data).unwrap();
        assert_eq!(gpt.root.get("Components").and_then(|c| c.get("EnemyCommonParam")).and_then(Nd::as_str), Some(format!("?{COMMON_NEW}").as_str()));

        let perc: By = By::parse(&made.iter().find(|e| e.name == pk::perception_file(CLASS)).unwrap().data).unwrap();
        assert_eq!(perc.root.get("DisableIfInsideEnemyForbidArea"), Some(&Nd::Bool(false)));
        assert_eq!(perc.root.get("NoReceiveEmitInEnemyForbidArea"), Some(&Nd::Bool(false)));
        assert_eq!(perc.root.get("UseIntuition"), Some(&Nd::Bool(true)));
        let sight: &Nd = perc.root.get("SightParam").unwrap();
        assert_eq!(sight.get("DiscoverHorizontalRange"), Some(&Nd::F32(SIGHT_RANGE)));
        assert_eq!(sight.get("DiscoverVerticalRangeMin"), Some(&Nd::F32(VERT_MIN)));
        assert_eq!(sight.get("DiscoverVerticalCloseRangeMin"), Some(&Nd::F32(VERT_MIN)));
        let ret_sight: &Nd = perc.root.get("CustomSightParam").and_then(|c| c.get("ReturnFromDamage")).unwrap();
        assert_eq!(ret_sight.get("DiscoverHorizontalRange"), Some(&Nd::F32(SIGHT_RANGE)));
        assert_eq!(ret_sight.get("DiscoverVerticalRangeMin"), Some(&Nd::F32(VERT_MIN)));
        assert_eq!(ret_sight.get("DiscoverVerticalCloseRangeMin"), Some(&Nd::F32(VERT_MIN)));

        let br: Ainb = Ainb::parse(&made.iter().find(|e| e.name == BRAIN_ROOT_NEW).unwrap().data).unwrap();
        assert!(audit(&br).is_empty(), "{:?}", audit(&br));
        let bm: usize = br.find_els(stem(BRAIN_BATTLE_NEW))[0];
        assert_eq!(br.prop_s32(bm, LOST_SIGHT_PROP), Some(BATTLE_BRAIN));
        assert_eq!(br.prop_s32(bm, TERRITORY_PROP), Some(BATTLE_BRAIN));
        assert!(br.find_els(BATTLE_MODULE).is_empty());
        assert!(br.find_els(stem(BRAIN_DMG)).is_empty());
        assert!(!br.find_els(stem(BRAIN_DMG_NEW)).is_empty());
        assert!(br.find_els(stem(BRAIN_WAIT)).is_empty());
        assert!(!br.find_els(stem(BRAIN_WAIT_NEW)).is_empty());
        let br_files: Vec<&str> = super::super::floormaster_mini::files(&br);
        assert!(br_files.contains(&file(BRAIN_BATTLE_NEW)));
        assert!(br_files.contains(&file(BRAIN_DMG_NEW)));
        assert!(br_files.contains(&file(BRAIN_WAIT_NEW)));
        assert!(!br_files.contains(&file(BRAIN_BATTLE)));
        assert!(!br_files.contains(&file(BRAIN_DMG)));
        assert!(!br_files.contains(&file(BRAIN_WAIT)));

        let bw: Ainb = Ainb::parse(&made.iter().find(|e| e.name == BRAIN_WAIT_NEW).unwrap().data).unwrap();
        assert!(audit(&bw).is_empty(), "{:?}", audit(&bw));
        let bw_ts: usize = bw.find_els(TARGET_SEARCH)[0];
        assert_eq!(bw.in_s32(bw_ts, "SenseType"), Some(0));

        let ar: Ainb = Ainb::parse(&made.iter().find(|e| e.name == ACTION_ROOT_NEW).unwrap().data).unwrap();
        assert!(audit(&ar).is_empty(), "{:?}", audit(&ar));
        assert!(ar.find_els(stem(ACTION_HIT)).is_empty());
        assert!(!ar.find_els(stem(ACTION_HIT_NEW)).is_empty());
        let ar_files: Vec<&str> = super::super::floormaster_mini::files(&ar);
        assert!(ar_files.contains(&file(ACTION_HIT_NEW)));
        assert!(!ar_files.contains(&file(ACTION_HIT)));

        let ah: Ainb = Ainb::parse(&made.iter().find(|e| e.name == ACTION_HIT_NEW).unwrap().data).unwrap();
        assert!(audit(&ah).is_empty(), "{:?}", audit(&ah));
        let dodge_el: usize = ah.find_els(SET_BOOL).into_iter().find(|&i| ah.prop_str(i, "BlackboardKey") == Some(ACT_DODGE_KEY)).unwrap();
        let dodge_g: usize = ah.find_in(dodge_el, 1, "Bool").unwrap();
        assert_eq!(ah.input(1, dodge_g).map(|x| x.val[0]), Some(0));
        let sel_el: usize = (0..ah.els.len())
            .find(|&i| ah.el_type(i) == BOOL_SEL && ah.params[i].group(2).iter().any(|pl| ah.s(pl.b) == "True" && reaches_el(&ah, pl.a as usize, dodge_el, &mut Vec::new())))
            .unwrap();
        let sel_g: usize = ah.find_in(sel_el, 1, "Input").unwrap();
        assert_eq!(ah.input(1, sel_g).map(|x| (x.src, x.val[0])), Some((-1, 0)));

        for p in [BRAIN_BATTLE_NEW, BRAIN_DMG_NEW] {
            let a: Ainb = Ainb::parse(&made.iter().find(|e| e.name == p).unwrap().data).unwrap();
            assert!(audit(&a).is_empty(), "{p}");
            for i in a.find_els(VERB_SETTER) {
                assert_ne!(a.prop_s32(i, BRAIN_VERB_PROP), Some(DISAPPEAR_BRAIN), "{p} node {i}");
            }
        }

        for e in made.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            assert!(audit(&a).is_empty(), "{CLASS} {}: {:?}", e.name, audit(&a));
        }

        for p in [
            pk::actor_file(CLASS),
            pk::perception_file(CLASS),
            pk::pack_of(CLASS),
            BB_TABLE_NEW.to_string(),
            BB_INFO_NEW.to_string(),
            BREAKING_UP_NEW.to_string(),
            SCHED_NEW.to_string(),
            BRAIN_ROOT_NEW.to_string(),
            BRAIN_BATTLE_NEW.to_string(),
            BRAIN_DMG_NEW.to_string(),
            BRAIN_WAIT_NEW.to_string(),
            ACTION_ROOT_NEW.to_string(),
            ACTION_HIT_NEW.to_string(),
            UTIL_ROOT_NEW.to_string(),
            BSA_NEW.to_string(),
            DEATH_NEW.to_string(),
            DEATH_PROC_NEW.to_string(),
            COMMON_NEW.to_string(),
            GPT_NEW.to_string(),
        ] {
            assert!(m1.sizes.iter().any(|(k, _)| k == &p), "missing size for {p}");
        }
        assert!(pk::sized(&mut rf, &mut rst, &m1).unwrap() >= m1.sizes.len());
        for (p, sz) in &m1.sizes {
            assert_eq!(rst.get(p), Some(*sz), "missing rsize for {p}");
        }
    }
}
