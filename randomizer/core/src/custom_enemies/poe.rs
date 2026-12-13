use std::fs;
use std::path::PathBuf as PB;

use super::floormaster_mini::{file, rename, repoint, stem};
use super::leevers::GLOBAL;
use crate::ainb::build::{Spec, LINKED};
use crate::ainb::{audit, retitle, Ainb, Plug};
use crate::byml::{Byml, Node};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::difficulty::hook;
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::pickup_pack::sizes::{file_size, pack_size};
use crate::pickup_pack::tag::{Table, TAG};
use crate::pickup_pack::{
    rows::{self, ACTOR_INFO, GAME_ACTOR_INFO, RESPAWN},
    PACK_DICT,
};
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::zs;

pub const HYRULE_BASE: &str = "Enemy_Poe_Hyrule";
pub const AMY_BASE: &str = "Enemy_Poe_Amy";
pub const BETH_BASE: &str = "Enemy_Poe_Beth";
pub const JOELLE_BASE: &str = "Enemy_Poe_Joelle";
pub const MEG_BASE: &str = "Enemy_MiddleBoss_Poe_Meg";
pub const FLAT_BASE: &str = "Enemy_Poe_Flat";
pub const SHARP_BASE: &str = "Enemy_Poe_Sharp";
pub const BIG_BASE: &str = "Enemy_Poe_Big";
pub const HYRULE: &str = "Enemy_C_PoeFire";
pub const AMY: &str = "Enemy_C_PoeGreen";
pub const BETH: &str = "Enemy_C_PoeBlue";
pub const JOELLE: &str = "Enemy_C_PoeRed";
pub const MEG: &str = "Enemy_C_PoeMeg";
pub const FLAT: &str = "Enemy_C_PoeFlat";
pub const SHARP: &str = "Enemy_C_PoeSharp";
pub const BIG: &str = "Enemy_C_PoeBig";
pub const KINDS: [&str; 8] = [HYRULE, AMY, BETH, JOELLE, MEG, FLAT, SHARP, BIG];
pub const PAIRS: [(&str, &str); 8] = [
    (HYRULE_BASE, HYRULE),
    (AMY_BASE, AMY),
    (BETH_BASE, BETH),
    (JOELLE_BASE, JOELLE),
    (MEG_BASE, MEG),
    (FLAT_BASE, FLAT),
    (SHARP_BASE, SHARP),
    (BIG_BASE, BIG),
];

pub fn base_of(g: &str) -> Option<&'static str> {
    PAIRS.iter().find(|p| p.1 == g).map(|p| p.0)
}

const HYRULE_TGT: &str = "Phive/RigidBodySensorParam/Enemy_Poe_Hyrule_Tgt.phive__RigidBodySensorParam.bgyml";
const HYRULE_DMG: &str = "Life/DamageParameters/Enemy_Poe_Hyrule.game__life__DamageParameters.bgyml";
const HYRULE_BRAIN: &str = "AI/Enemy_Poe_Hyrule.brain.root.ainb";
const HYRULE_BRAIN_NEW: &str = "AI/Enemy_C_PoeFire.brain.root.ainb";
const HYRULE_ACTION: &str = "AI/Enemy_Poe_Hyrule.action.root.ainb";
const HYRULE_ACTION_NEW: &str = "AI/Enemy_C_PoeFire.action.root.ainb";
const HYRULE_LAND: &str = "AI/PoeHyrule.brain.landbattle.module.ainb";
const HYRULE_LAND_NEW: &str = "AI/PoeFire.brain.landbattle.module.ainb";
const HYRULE_UTIL: &str = "AI/Enemy_Poe_Hyrule.utility.root.ainb";
const HYRULE_UTIL_NEW: &str = "AI/Enemy_C_PoeFire.utility.root.ainb";
const HYRULE_BSA: &str = "Component/BSAParam/Enemy_Poe_Hyrule.game__component__BSAParam.bgyml";
const HYRULE_BSA_NEW: &str = "Component/BSAParam/Enemy_C_PoeFire.game__component__BSAParam.bgyml";
const HYRULE_LIFE: &str = "Component/LifeParam/Enemy_Poe_Hyrule.game__component__LifeParam.bgyml";
const HYRULE_DEATH: &str = "Component/DeathParam/Enemy_Poe_Hyrule.game__component__DeathParam.bgyml";
const DROP_DEFAULT: &str = "Component/DropParam/Default.game__component__DropParam.bgyml";
const BIG_ACTION: &str = "AI/Enemy_Poe_Big.action.root.ainb";
const BIG_ACTION_NEW: &str = "AI/Enemy_C_PoeBig.action.root.ainb";
const BIG_GETUP: &str = "AI/PoeBig.action.getup.module.ainb";
const BIG_BRAIN_NEW: &str = "AI/Enemy_C_PoeBig.brain.root.ainb";
const BIG_LAND_NEW: &str = "AI/PoeBigCustom.brain.landbattle.module.ainb";
const BIG_DIE: &str = "AI/PoeBig.action.die.module.ainb";
const BIG_DIE_NEW: &str = "AI/PoeBigCustom.action.die.module.ainb";
const BIG_UTIL: &str = "AI/Enemy_Poe_Big.utility.root.ainb";
const BIG_UTIL_NEW: &str = "AI/Enemy_C_PoeBig.utility.root.ainb";
const BIG_ALPHA_UTIL: &str = "ExecutePoeAlphaParamProc";
const GET_ACTION_VERB: &str = "QueryBSAGetActionVerb";
const GETUP_ACTION_VERB: i32 = 90;
const DROP_RESERVE: &str = "OneShotDropReserveDropItemCreate";
const HYRULE_SCHED: &str = "BSA/SchedulerParam/Enemy_Poe_Hyrule.game__bsa__SchedulerParam.bgyml";
const HYRULE_SCHED_PATH: &str = "Work/BSA/SchedulerParam/Enemy_Poe_Hyrule.game__bsa__SchedulerParam.gyml";
const BIG_SCHED_PATH: &str = "Work/BSA/SchedulerParam/Enemy_Poe_Big.game__bsa__SchedulerParam.gyml";
const HYRULE_LAND_SEQ: &str = "Game/BSA/ActionSeqContainer/Enemy_Poe_Hyrule_LandBattle.game__bsa__ActionSeqContainer.bgyml";
const HYRULE_INT_SEQ: &str = "BSA/InterruptSeqParam/Enemy_Poe_Hyrule.game__bsa__InterruptSeqParam.bgyml";
const HYRULE_APPEAR_SEQ: &str = "AI/Enemy_Poe_Hyrule_Appear.actionseq.root.ainb";
const BIG_COPY_FROM_HYRULE: [&str; 4] = [HYRULE_SCHED, HYRULE_LAND_SEQ, HYRULE_INT_SEQ, HYRULE_APPEAR_SEQ];
const BIG_BSA: &str = "Component/BSAParam/Enemy_Poe_Big.game__component__BSAParam.bgyml";
const BIG_BSA_NEW: &str = "Component/BSAParam/Enemy_C_PoeBig.game__component__BSAParam.bgyml";
const BIG_DMG_NEW: &str = "Life/DamageParameters/Enemy_C_PoeBig.game__life__DamageParameters.bgyml";
const BIG_LIFE_NEW: &str = "Component/LifeParam/Enemy_C_PoeBig.game__component__LifeParam.bgyml";
const BIG_COMMON: &str = "GameParameter/EnemyCommonParam/Enemy_Poe_Big.game__enemy__EnemyCommonParam.bgyml";
const BIG_COMMON_NEW: &str = "GameParameter/EnemyCommonParam/Enemy_C_PoeBig.game__enemy__EnemyCommonParam.bgyml";
const BIG_GPT: &str = "GameParameter/GameParameterTable/Enemy_Poe_Big.engine__actor__GameParameterTable.bgyml";
const BIG_GPT_NEW: &str = "GameParameter/GameParameterTable/Enemy_C_PoeBig.engine__actor__GameParameterTable.bgyml";
const LIFE_REF: &str = "LifeRef";
const DROP_REF: &str = "DropRef";
const DEATH_REF: &str = "DeathRef";
const BIG_WALKBACK: &str = "PoeBig.actgion.walkbackwards.module";
const BIG_RESPAWN: &str = "OneShotPoeBigRequestSetIsRespawnFlag";
const BIG_INIT_GD: &str = "OneShotPoeBigInitGameDataProc";
const BIG_DROP_OW: &str = "OneShotDropSetOverWriteParam";
const BIG_RAIL_MOVE: &str = "ExecuteCloseRailMove";
const REQ_DEATH: &str = "OneShotDeathRequestDeath";
const INVINCIBLE: &str = "ExecutePoeBaseEnableInvincible.module";
const POE_WALK: &str = "Poe.action.walk.module";
const CMD_BYTES: usize = 24;
const SISTERS_BRAIN: &str = "AI/Enemy_Poe_Sisters.brain.root.ainb";
const SISTERS_LAND: &str = "AI/PoeSisters.brain.landbattle.module.ainb";
const SISTERS_UTIL: &str = "AI/Enemy_Poe_Sisters.utility.root.ainb";
const MEG_BRAIN: &str = "AI/Enemy_MiddleBoss_Poe_Meg.brain.root.ainb";
const MEG_BRAIN_NEW: &str = "AI/Enemy_C_PoeMeg.brain.root.ainb";
const MEG_LAND: &str = "AI/PoeMeg.brain.landbattle.module.ainb";
const MEG_LAND_NEW: &str = "AI/PoeMegCustom.brain.landbattle.module.ainb";
const MEG_UTIL: &str = "AI/Enemy_MiddleBoss_Poe_Meg.utility.root.ainb";
const MEG_UTIL_NEW: &str = "AI/Enemy_C_PoeMeg.utility.root.ainb";
const MEG_RETURN_EVENT: &str = "AI/ExecutePoeMegReturnFromEventAI.module.ainb";
const MEG_RETURN_EVENT_NEW: &str = "AI/Enemy_C_PoeMegReturnFromEventAI.module.ainb";
const MEG_BSA: &str = "Component/BSAParam/Enemy_MiddleBoss_Poe_Meg.game__component__BSAParam.bgyml";
const MEG_BSA_NEW: &str = "Component/BSAParam/Enemy_C_PoeMeg.game__component__BSAParam.bgyml";
const MEG_COMMON: &str = "GameParameter/EnemyCommonParam/Enemy_MiddleBoss_Poe_Meg.game__enemy__EnemyCommonParam.bgyml";
const MEG_COMMON_NEW: &str = "GameParameter/EnemyCommonParam/Enemy_C_PoeMeg.game__enemy__EnemyCommonParam.bgyml";
const MEG_GPT: &str = "GameParameter/GameParameterTable/Enemy_MiddleBoss_Poe_Meg.engine__actor__GameParameterTable.bgyml";
const MEG_GPT_NEW: &str = "GameParameter/GameParameterTable/Enemy_C_PoeMeg.engine__actor__GameParameterTable.bgyml";
const MEG_BB: &str = "Component/Blackboard/BlackboardParamTable/Enemy_MiddleBoss_Poe_Meg.engine__component__BlackboardParamTable.bgyml";
const MEG_BB_NEW: &str = "Component/Blackboard/BlackboardParamTable/Enemy_C_PoeMeg.engine__component__BlackboardParamTable.bgyml";
const MEG_BB_INFO: &str = "Component/Blackboard/BlackboardInfo/Enemy_MiddleBoss_Poe_Meg.engine__component__BlackboardInfo.bgyml";
const MEG_BB_INFO_NEW: &str = "Component/Blackboard/BlackboardInfo/Enemy_C_PoeMeg.engine__component__BlackboardInfo.bgyml";
const GPT_REF: &str = "GameParameterTableRef";
const BB_REF: &str = "BlackboardRef";
const MEG_BATTLE_DISABLED: &str = "PoeMeg_IsBattleDisabledUntilAppear";
const MEG_EVENT_VERB: i32 = 57;
const FILTER_NONE: &str = "PerceptionFilterNone";
const POE_BRAIN: &str = "AI/Enemy_Poe.brain.root.ainb";
const POE_ACTION: &str = "AI/Enemy_Poe.action.root.ainb";
const POE_INT_DIE: &str = "AI/Poe.action.interruptdie.module.ainb";
const POE_LAND: &str = "AI/Poe.brain.landbattle.module.ainb";
const POE_UTIL: &str = "AI/Enemy_Poe.utility.root.ainb";
const POE_BSA: &str = "Component/BSAParam/Enemy_Poe.game__component__BSAParam.bgyml";
const FLAT_BRAIN_NEW: &str = "AI/Enemy_C_PoeFlat.brain.root.ainb";
const FLAT_ACTION_NEW: &str = "AI/Enemy_C_PoeFlat.action.root.ainb";
const FLAT_INT_DIE_NEW: &str = "AI/PoeFlat.action.interruptdie.module.ainb";
const FLAT_LAND_NEW: &str = "AI/PoeFlat.brain.landbattle.module.ainb";
const FLAT_UTIL_NEW: &str = "AI/Enemy_C_PoeFlat.utility.root.ainb";
const FLAT_BSA_NEW: &str = "Component/BSAParam/Enemy_C_PoeFlat.game__component__BSAParam.bgyml";
const SHARP_BRAIN_NEW: &str = "AI/Enemy_C_PoeSharp.brain.root.ainb";
const SHARP_ACTION_NEW: &str = "AI/Enemy_C_PoeSharp.action.root.ainb";
const SHARP_INT_DIE_NEW: &str = "AI/PoeSharp.action.interruptdie.module.ainb";
const SHARP_LAND_NEW: &str = "AI/PoeSharp.brain.landbattle.module.ainb";
const SHARP_UTIL_NEW: &str = "AI/Enemy_C_PoeSharp.utility.root.ainb";
const SHARP_BSA_NEW: &str = "Component/BSAParam/Enemy_C_PoeSharp.game__component__BSAParam.bgyml";
const DROP_ALL_EQUIP: &str = "OneShotEquipmentUserRequestDropAll";
const EVENT_REF: &str = "EventPerformerRef";
const EVENT_COMMON: &str = "Component/EventPerformerParam/EnemyCommon.engine__component__EventPerformerParam.bgyml";
const COMPOSER_ANGLE: f32 = 180.0;
const COMPOSER_SIGHT: f32 = 20.0;
const COMPOSER_INTUITION: f32 = 8.0;
const BOKOBLIN_WAIT: &str = "Bokoblin.brain.wait.module";
const MEG_SIGHT: f32 = 20.0;
const MEG_INTUITION: f32 = 8.0;
const PERC_DIR: &str = "Component/PerceptionReceiverParam/";
const PERC_REF: &str = "PerceptionReceiverRef";
const BSA_REF: &str = "BSARef";
const TARGET_SEARCH: &str = "EnemyCommmon.PerceptionTargetSearchAndSet.module";
const TARGET_SEARCH_FILE: &str = "EnemyCommmon.PerceptionTargetSearchAndSet.module.ainb";
const ALPHA_PROC: &str = "ExecutePoeBaseModelAlphaFadeInOutProc";
const DELETE_ACTOR: &str = "OneShotGenericDeleteThisActor";
const REMOVE_EQUIP: &str = "OneShotEquipmentUserRemoveDynamicEquipment";
const SLEEP_AS: &str = "Common.ExecuteStopAndPlayAS.module";
const POE_WAIT: &str = "Poe.action.wait.module";
const ROOM_CHK: &str = "EnemyCommon.SelectorCheckDungeonRoom.module";
const NOOP: &str = "ExecuteGenericSetResultNone";
const STACK: &str = "SelectorStackNode";
const ANCHOR_HOME: &str = "ExecuteSetHomePosFromRoomAnchor";
const GUARD_CALC: u32 = 2299885945;
const VERT_MIN: f32 = -30.0;
const HYRULE_ANGLE: f32 = 180.0;
const HYRULE_SIGHT: f32 = 45.0;
const HYRULE_INTUITION: f32 = 8.0;
const LAND_VERB: i32 = 12;
const COMPOSER_WAIT_VERB: i32 = 38;
const RETURN_HOME_VERB: i32 = 16;
const BREAK_UP_VERB: i32 = 39;
const GUARD_KEY: &str = "GuardCalculatorExtensionType";
const SUBLAYER_KEY: &str = "SubLayerSensor";
const REF_QUERY: &str = "QueryActorGetReferenceLinkDstActorInfo";
const LOGIC_BOOL: &str = "QueryLogicGetBool";
const DUMMY: &str = "ExecuteGenericDummyAction";
const SET_BRAIN: &str = "OneShotBSABrainVerbSetter";
const ANCHOR_NAME: &str = "PoeSistersMoveToAnchor";
const BOOT_PLUG: &str = "IsBoot";
const GETUP_VERB: i32 = 4;
const TARGET_QUERY: &str = "QueryTargetGetTargetInfoActor";
const BRAIN_UPDATER: &str = "SelectorBSABrainVerbUpdater";
const LAND_CHILD_PLUG: &str = "__CHILD_ENUM[6]";
const OUT_LINKED_MASK: u32 = 0x3fff_ffff;
const OUT_SZ: [usize; 6] = [4, 4, 4, 4, 4, 8];

pub fn is_hyrule(kind: &str) -> bool {
    kind == HYRULE
}

pub fn is_sister(kind: &str) -> bool {
    kind == AMY || kind == BETH || kind == JOELLE
}

pub fn is_meg(kind: &str) -> bool {
    kind == MEG
}

pub fn is_composer(kind: &str) -> bool {
    kind == FLAT || kind == SHARP
}

pub fn is_big(kind: &str) -> bool {
    kind == BIG
}

pub fn is_fixed(kind: &str) -> bool {
    is_hyrule(kind) || is_sister(kind) || is_meg(kind) || is_composer(kind) || is_big(kind)
}

fn composer_paths(class: &str) -> Option<(&'static str, &'static str, &'static str, &'static str, &'static str, &'static str)> {
    match class {
        FLAT => Some((FLAT_BRAIN_NEW, FLAT_LAND_NEW, FLAT_UTIL_NEW, FLAT_ACTION_NEW, FLAT_INT_DIE_NEW, FLAT_BSA_NEW)),
        SHARP => Some((SHARP_BRAIN_NEW, SHARP_LAND_NEW, SHARP_UTIL_NEW, SHARP_ACTION_NEW, SHARP_INT_DIE_NEW, SHARP_BSA_NEW)),
        _ => None,
    }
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

fn finish_ainb(a: Ainb, ctx: &str) -> Res<(Vec<u8>, bool)> {
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("enemy fix poe: {ctx}: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params || back.ins != a.ins {
        return Err(E::Msg(format!("enemy fix poe: patched {ctx} does not read back")));
    }
    Ok((out, true))
}

pub(super) fn patch_land_room(raw: &[u8], file: &str) -> Res<(Vec<u8>, bool)> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let rooms: Vec<usize> = a.find_els(ROOM_CHK);
    let [room_el] = rooms.as_slice() else {
        return Err(E::Msg(format!("enemy fix poe: {file} does not have one SelectorCheckDungeonRoom")));
    };
    let room_el: usize = *room_el;
    let noop_el: usize = a
        .params
        .get(room_el)
        .and_then(|p| p.group(2).iter().find(|pl| a.s(pl.b) == "IsInRoom"))
        .map(|pl| pl.a as usize)
        .ok_or_else(|| E::Msg(format!("enemy fix poe: {file} SelectorCheckDungeonRoom has no IsInRoom plug")))?;
    if a.el_name(noop_el) != NOOP {
        return Err(E::Msg(format!("enemy fix poe: {file} IsInRoom target is not {NOOP}")));
    }
    let stacks: Vec<usize> = a.find_els(STACK);
    let (stack_el, pos): (usize, usize) = stacks
        .into_iter()
        .find_map(|st| a.params.get(st).and_then(|p| p.group(2).iter().position(|pl| pl.a as usize == room_el)).map(|pos| (st, pos)))
        .ok_or_else(|| E::Msg(format!("enemy fix poe: {file} SelectorStackNode does not reference SelectorCheckDungeonRoom")))?;
    let old: Plug = a.params[stack_el].remove_plug(2, pos)?;
    a.params[stack_el].add_plug(2, pos, Plug { a: noop_el as u32, b: old.b, extra: old.extra })?;
    finish_ainb(a, file)
}

pub(super) fn patch_utility_anchor(raw: &[u8], file: &str) -> Res<(Vec<u8>, bool)> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let anchors: Vec<usize> = a.find_els(ANCHOR_HOME);
    let [anchor_el] = anchors.as_slice() else {
        return Err(E::Msg(format!("enemy fix poe: {file} does not have one {ANCHOR_HOME}")));
    };
    let anchor_el: usize = *anchor_el;
    let (sim_el, pos): (usize, usize) = (0..a.els.len())
        .filter(|&i| a.el_type(i) == 3)
        .find_map(|i| a.params.get(i).and_then(|p| p.group(2).iter().position(|pl| pl.a as usize == anchor_el)).map(|pos| (i, pos)))
        .ok_or_else(|| E::Msg(format!("enemy fix poe: {file} Simultaneous does not call {ANCHOR_HOME}")))?;
    a.params[sim_el].remove_plug(2, pos)?;
    finish_ainb(a, file)
}

fn patch_hyrule_brain_for(raw: &[u8], brain_new: &str, land_new: &str) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let land_els: Vec<usize> = a.find_els(stem(HYRULE_LAND));
    let [land_el] = land_els.as_slice() else {
        return Err(E::Format("enemy fix poe: hyrule brain does not name PoeHyrule landbattle once"));
    };
    rename(&mut a, *land_el, stem(land_new));
    repoint(&mut a, file(HYRULE_LAND), file(land_new))?;
    let searches: Vec<usize> = a.find_els(TARGET_SEARCH);
    let [search] = searches.as_slice() else {
        return Err(E::Format("enemy fix poe: hyrule brain does not have one PerceptionTargetSearchAndSet"));
    };
    let search: usize = *search;
    a.force_s32(search, "SenseType", 0)?;
    let nf_el: usize = a.params[search]
        .group(2)
        .iter()
        .find(|p| a.s(p.b) == "TargetNotFound")
        .map(|p| p.a as usize)
        .ok_or(E::Format("enemy fix poe: hyrule brain search lacks TargetNotFound"))?;
    if a.el_name(nf_el) != SET_BRAIN {
        return Err(E::Format("enemy fix poe: hyrule brain TargetNotFound is not OneShotBSABrainVerbSetter"));
    }
    a.set_prop_s32(nf_el, "BrainVerb", LAND_VERB)?;
    a.force_bool(nf_el, "ForceActionSequenceChange", false)?;
    retitle(&mut a, stem(brain_new));
    Ok(finish_ainb(a, brain_new)?.0)
}

fn patch_hyrule_brain(raw: &[u8]) -> Res<Vec<u8>> {
    patch_hyrule_brain_for(raw, HYRULE_BRAIN_NEW, HYRULE_LAND_NEW)
}

fn patch_big_brain(raw: &[u8]) -> Res<Vec<u8>> {
    let base: Vec<u8> = patch_hyrule_brain_for(raw, BIG_BRAIN_NEW, BIG_LAND_NEW)?;
    let mut a: Ainb = Ainb::parse(&base)?;
    let mut patched: usize = 0;
    for i in a.find_els(BOKOBLIN_WAIT) {
        if a.prop_s32(i, "BrainVerb") == Some(LAND_VERB) {
            a.set_prop_bool(i, "IsCheckTargetBySystem", true)?;
            patched += 1;
        }
    }
    if patched == 0 {
        return Err(E::Format("enemy fix poe: big brain lacks LandBattle Bokoblin.brain.wait.module"));
    }
    Ok(finish_ainb(a, BIG_BRAIN_NEW)?.0)
}

fn patch_hyrule_land_for(raw: &[u8], land_new: &str) -> Res<Vec<u8>> {
    let room_cut: Vec<u8> = patch_land_room(raw, HYRULE_LAND)?.0;
    let mut a: Ainb = Ainb::parse(&room_cut)?;
    let noop_el: u32 = *a.find_els(NOOP).first().ok_or(E::Format("enemy fix poe: hyrule land lacks ExecuteGenericSetResultNone"))? as u32;
    let bad: Vec<u32> = (0..a.els.len())
        .filter(|&i| a.el_name(i) == SET_BRAIN && matches!(a.prop_s32(i, "BrainVerb"), Some(RETURN_HOME_VERB) | Some(BREAK_UP_VERB)))
        .map(|i| i as u32)
        .collect();
    if bad.is_empty() {
        return Err(E::Format("enemy fix poe: hyrule land lacks ReturnToHomePosition setters"));
    }
    for p in &mut a.params {
        for pl in &mut p.plugs {
            if bad.contains(&pl.a) {
                pl.a = noop_el;
            }
        }
    }
    retitle(&mut a, stem(land_new));
    Ok(finish_ainb(a, land_new)?.0)
}

fn patch_hyrule_land(raw: &[u8]) -> Res<Vec<u8>> {
    patch_hyrule_land_for(raw, HYRULE_LAND_NEW)
}

fn patch_hyrule_action(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let alphas: Vec<usize> = a.find_els(ALPHA_PROC);
    let [alpha_el] = alphas.as_slice() else {
        return Err(E::Format("enemy fix poe: hyrule action lacks ExecutePoeBaseModelAlphaFadeInOutProc"));
    };
    let alpha_el: usize = *alpha_el;
    a.force_bool(alpha_el, "IsSleep", false)?;
    a.force_bool(alpha_el, "IsAppear", true)?;
    let wait_els: Vec<usize> = a.find_els(POE_WAIT);
    let [wait_el] = wait_els.as_slice() else {
        return Err(E::Format("enemy fix poe: hyrule action lacks Poe.action.wait.module"));
    };
    let wait_el: u32 = *wait_el as u32;
    let sleep_els: Vec<u32> = a
        .find_els(SLEEP_AS)
        .into_iter()
        .filter(|&i| a.prop_str(i, "ASCommand") == Some("Sleep"))
        .map(|i| i as u32)
        .collect();
    if sleep_els.is_empty() {
        return Err(E::Format("enemy fix poe: hyrule action lacks Sleep AS node"));
    }
    let dummy_el: u32 = *a.find_els(DUMMY).first().ok_or(E::Format("enemy fix poe: hyrule action lacks ExecuteGenericDummyAction"))? as u32;
    let mut del_els: Vec<u32> = a.find_els(DELETE_ACTOR).into_iter().map(|i| i as u32).collect();
    del_els.extend(a.find_els(REMOVE_EQUIP).into_iter().map(|i| i as u32));
    if del_els.is_empty() {
        return Err(E::Format("enemy fix poe: hyrule action lacks DeleteThisActor"));
    }
    for p in &mut a.params {
        for pl in &mut p.plugs {
            if sleep_els.contains(&pl.a) {
                pl.a = wait_el;
            } else if del_els.contains(&pl.a) {
                pl.a = dummy_el;
            }
        }
    }
    retitle(&mut a, stem(HYRULE_ACTION_NEW));
    Ok(finish_ainb(a, HYRULE_ACTION_NEW)?.0)
}

fn patch_hyrule_util(raw: &[u8]) -> Res<Vec<u8>> {
    let cleaned: Vec<u8> = patch_utility_anchor(raw, HYRULE_UTIL)?.0;
    let mut a: Ainb = Ainb::parse(&cleaned)?;
    retitle(&mut a, stem(HYRULE_UTIL_NEW));
    Ok(finish_ainb(a, HYRULE_UTIL_NEW)?.0)
}

fn patch_hyrule_bsa(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let updates: [(&str, &str, &str); 3] = [
        ("ActionSlotMainAin", HYRULE_ACTION, HYRULE_ACTION_NEW),
        ("BrainAinPath", HYRULE_BRAIN, HYRULE_BRAIN_NEW),
        ("UtilityAinPath", HYRULE_UTIL, HYRULE_UTIL_NEW),
    ];
    for (key, old_path, new_path) in updates {
        let want: String = format!("Work/AI/Root/Enemy/{}.ain", stem(old_path));
        if y.root.get(key).and_then(Node::as_str) != Some(want.as_str()) {
            return Err(E::Msg(format!("enemy fix poe: BSAParam {key} does not match {want}")));
        }
        y.root.set(key, Node::Str(format!("Work/AI/Root/Enemy/{}.ain", stem(new_path))));
    }
    y.write()
}

fn patch_hyrule_perc(raw: &[u8]) -> Res<Vec<u8>> {
    let base_perc: Vec<u8> = patch_perc(raw)?;
    let mut y: Byml = Byml::parse(&base_perc)?;
    y.root.set("UseIntuition", Node::Bool(true));
    let sight: &mut Node = y.root.get_mut("SightParam").ok_or(E::Format("enemy fix poe: perception file has no SightParam"))?;
    sight.set("DiscoverAngle", Node::F32(HYRULE_ANGLE));
    sight.set("DiscoverHorizontalRange", Node::F32(HYRULE_SIGHT));
    let intui: &mut Node = y.root.get_mut("IntuitionParam").ok_or(E::Format("enemy fix poe: perception file has no IntuitionParam"))?;
    intui.set("Range", Node::F32(HYRULE_INTUITION));
    intui.set("TrackRange", Node::F32(HYRULE_INTUITION));
    y.write()
}

pub fn patch_perc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    for k in ["DisableIfInsideEnemyForbidArea", "NoReceiveEmitInEnemyForbidArea"] {
        if y.root.get(k).is_none() {
            return Err(E::Msg(format!("enemy fix poe: perception file has no {k}")));
        }
        y.root.set(k, Node::Bool(false));
    }
    let sight: &mut Node = y.root.get_mut("SightParam").ok_or(E::Format("enemy fix poe: perception file has no SightParam"))?;
    for k in ["DiscoverVerticalCloseRangeMin", "DiscoverVerticalRangeMin"] {
        if sight.get(k).is_none() {
            return Err(E::Msg(format!("enemy fix poe: SightParam has no {k}")));
        }
        sight.set(k, Node::F32(VERT_MIN));
    }
    y.write()
}

fn bool_out_idx(a: &Ainb, el: usize, name: &str) -> Res<i16> {
    let p: &crate::ainb::Param = a.params.get(el).ok_or(E::Format("enemy fix poe: missing target query params"))?;
    let b: usize = p.ioe[1][2] as usize;
    let n: usize = p.ioe[1][3] as usize;
    for j in 0..n {
        let o: usize = (b + j) * 4;
        let w: u32 = u32_le(&a.outs[1], o)? & OUT_LINKED_MASK;
        if a.s(w) == name {
            return Ok(j as i16);
        }
    }
    Err(E::Msg(format!("enemy fix poe: {TARGET_QUERY} lacks {name} output")))
}

fn node_outs(a: &Ainb, el: usize) -> Res<Vec<(usize, String, String)>> {
    let p: &crate::ainb::Param = a.params.get(el).ok_or(E::Format("enemy fix poe: missing search node params"))?;
    let mut out: Vec<(usize, String, String)> = Vec::new();
    for k in 0..6 {
        let b: usize = p.ioe[k][2] as usize;
        let n: usize = p.ioe[k][3] as usize;
        for j in 0..n {
            let o: usize = (b + j) * OUT_SZ[k];
            let nm: String = a.s(u32_le(&a.outs[k], o)? & OUT_LINKED_MASK).to_string();
            let cl: String = if k == crate::ainb::build::PTR {
                a.s(u32_le(&a.outs[k], o + 4)?).to_string()
            } else {
                String::new()
            };
            out.push((k, nm, cl));
        }
    }
    Ok(out)
}

fn add_modc(a: &mut Ainb, mod_file: &str) -> Res<()> {
    if a.modc.len() < 4 {
        return Err(E::Format("enemy fix poe: malformed ainb module catalog"));
    }
    let cnt: u32 = u32_le(&a.modc, 0)?;
    let p_off: u32 = a.pool.add(mod_file);
    let c_off: u32 = a.pool.add("AI");
    a.modc[0..4].copy_from_slice(&(cnt + 1).to_le_bytes());
    a.modc.extend_from_slice(&p_off.to_le_bytes());
    a.modc.extend_from_slice(&c_off.to_le_bytes());
    a.modc.extend_from_slice(&1u32.to_le_bytes());
    Ok(())
}

fn link_out_bool(a: &mut Ainb, el: usize, idx: i16) -> Res<()> {
    let p: &crate::ainb::Param = a.params.get(el).ok_or(E::Format("enemy fix poe: missing bool out params"))?;
    let b: usize = p.ioe[1][2] as usize;
    let n: usize = p.ioe[1][3] as usize;
    let j: usize = idx as usize;
    if idx < 0 || j >= n {
        return Err(E::Format("enemy fix poe: bool out index out of range"));
    }
    let o: usize = (b + j) * 4;
    let w: u32 = u32_le(&a.outs[1], o)? | LINKED;
    a.outs[1][o..o + 4].copy_from_slice(&w.to_le_bytes());
    Ok(())
}

fn patch_meg_land(raw: &[u8], brain_raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let tpl: Ainb = Ainb::parse(brain_raw)?;
    let searches: Vec<usize> = tpl.find_els(TARGET_SEARCH);
    let &search_tpl: &usize = searches.first().ok_or(E::Format("enemy fix poe: meg brain lacks PerceptionTargetSearchAndSet"))?;
    let sims: Vec<usize> = (0..a.els.len())
        .filter(|&i| a.el_type(i) == 3 && a.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| a.el_name(pl.a as usize) == "BossCommon.TargetBaseProcCheck.module")))
        .collect();
    let [sim_el] = sims.as_slice() else {
        return Err(E::Format("enemy fix poe: meg land lacks unique battle Simultaneous"));
    };
    let sim_el: usize = *sim_el;
    let queries: Vec<usize> = a.find_els(TARGET_QUERY).into_iter().filter(|&i| a.in_s32(i, "TargetSlot") == Some(0)).collect();
    let [target_query] = queries.as_slice() else {
        return Err(E::Format("enemy fix poe: meg land lacks unique QueryTargetGetTargetInfoActor(TargetSlot=0)"));
    };
    let target_query: usize = *target_query;
    let valid_out: i16 = bool_out_idx(&a, target_query, "IsValidTargetInfo")?;
    link_out_bool(&mut a, target_query, valid_out)?;
    let outs: Vec<(usize, String, String)> = node_outs(&tpl, search_tpl)?;
    let role: u8 = tpl.role(search_tpl);
    let dummy_found: usize = a.add_node(&Spec::node(DUMMY, "poe meg land search found"))?;
    let dummy_not_found: usize = a.add_node(&Spec::node(DUMMY, "poe meg land search not found"))?;
    let dummy_true: usize = a.add_node(&Spec::node(DUMMY, "poe meg land target valid"))?;
    let mut search_spec: Spec = Spec::node(TARGET_SEARCH, "poe meg land target search")
        .prop(0, "DifferentSenseToUpdateTarget", 1i32.to_le_bytes().to_vec())
        .prop(0, "ForceTargetAffliation", 0i32.to_le_bytes().to_vec())
        .prop(1, "IsForceTargetAffliation", hook::flag(false))
        .prop(1, "IsOnlyConsiderAfforadanceAttackable", hook::flag(false))
        .prop(1, "IsUseDifferentSenseToUpdateTarget", hook::flag(false))
        .prop(1, "TrackTarget", hook::flag(true))
        .idle(0, "SenseType", 0i32.to_le_bytes().to_vec())
        .idle(0, "TargetSlot", 0i32.to_le_bytes().to_vec())
        .kid(dummy_found, "TargetFound")
        .kid(dummy_not_found, "TargetNotFound");
    search_spec.role = role;
    for (k, nm, cl) in &outs {
        if *k == crate::ainb::build::PTR {
            search_spec = search_spec.spare_ptr(nm, cl);
        } else {
            search_spec = search_spec.spare(*k, nm);
        }
    }
    let search_el: usize = a.add_node(&search_spec)?;
    let mut sel_spec: Spec = Spec::composite(hook::SWITCH, "poe meg land target check")
        .prop(0, "CalculateTiming", vec![0; 4])
        .prop(1, "ChildFrameSync", hook::flag(false))
        .prop(1, "InputValue", hook::flag(false))
        .prop(1, "IsNoSelectWhenChildBusy", hook::flag(false))
        .linked(1, "Input", target_query, valid_out)
        .kid(dummy_true, "True")
        .kid(search_el, "False");
    sel_spec.link_extra = 8;
    let sel_el: usize = a.add_node(&sel_spec)?;
    let tpl_plug: Plug = a.params[sim_el].group(2).first().cloned().ok_or(E::Format("enemy fix poe: meg land Simultaneous empty"))?;
    let pos: usize = a.params[sim_el].group(2).len();
    a.params[sim_el].add_plug(2, pos, Plug { a: sel_el as u32, b: tpl_plug.b, extra: vec![0; tpl_plug.extra.len()] })?;
    add_modc(&mut a, TARGET_SEARCH_FILE)?;
    retitle(&mut a, stem(MEG_LAND_NEW));
    Ok(finish_ainb(a, MEG_LAND_NEW)?.0)
}

fn patch_meg_brain(raw: &[u8]) -> Res<Vec<u8>> {
    let (step1, _): (Vec<u8>, bool) = patch_sisters_brain(raw)?;
    let mut a: Ainb = Ainb::parse(&step1)?;
    let searches: Vec<usize> = a.find_els(TARGET_SEARCH);
    if searches.is_empty() {
        return Err(E::Format("enemy fix poe: meg brain lacks PerceptionTargetSearchAndSet"));
    }
    for &i in &searches {
        a.force_s32(i, "SenseType", 0)?;
        a.set_prop_bool(i, "TrackTarget", true)?;
    }
    let updaters: Vec<usize> = a.find_els(BRAIN_UPDATER);
    let [updater] = updaters.as_slice() else {
        return Err(E::Format("enemy fix poe: meg brain lacks unique SelectorBSABrainVerbUpdater"));
    };
    let updater: usize = *updater;
    let land_el: usize = a.params[updater]
        .group(2)
        .iter()
        .find(|pl| a.s(pl.b) == LAND_CHILD_PLUG)
        .map(|pl| pl.a as usize)
        .ok_or(E::Format("enemy fix poe: meg brain updater lacks __CHILD_ENUM[6]"))?;
    if a.el_name(land_el) != stem(MEG_LAND) {
        return Err(E::Format("enemy fix poe: meg brain __CHILD_ENUM[6] is not PoeMeg.brain.landbattle.module"));
    }
    rename(&mut a, land_el, stem(MEG_LAND_NEW));
    repoint(&mut a, file(MEG_LAND), file(MEG_LAND_NEW))?;
    let mut rewrote: usize = 0;
    for i in a.find_els(SET_BRAIN) {
        if a.prop_s32(i, "BrainVerb") == Some(GETUP_VERB) {
            a.set_prop_s32(i, "BrainVerb", LAND_VERB)?;
            rewrote += 1;
        }
    }
    if rewrote == 0 {
        return Err(E::Format("enemy fix poe: meg brain lacks GetUp BrainVerb setter"));
    }
    let waits: Vec<usize> = a.find_els(BOKOBLIN_WAIT);
    let [wait_el] = waits.as_slice() else {
        return Err(E::Format("enemy fix poe: meg brain lacks unique Bokoblin.brain.wait.module"));
    };
    a.set_prop_bool(*wait_el, "IsCheckTargetBySystem", true)?;
    let ret_els: Vec<usize> = a.find_els(stem(MEG_RETURN_EVENT));
    if ret_els.is_empty() {
        return Err(E::Format("enemy fix poe: meg brain lacks ExecutePoeMegReturnFromEventAI.module"));
    }
    for i in ret_els {
        rename(&mut a, i, stem(MEG_RETURN_EVENT_NEW));
    }
    repoint(&mut a, file(MEG_RETURN_EVENT), file(MEG_RETURN_EVENT_NEW))?;
    retitle(&mut a, stem(MEG_BRAIN_NEW));
    Ok(finish_ainb(a, MEG_BRAIN_NEW)?.0)
}

fn patch_meg_util(raw: &[u8]) -> Res<Vec<u8>> {
    let cleaned: Vec<u8> = patch_utility_anchor(raw, MEG_UTIL)?.0;
    let mut a: Ainb = Ainb::parse(&cleaned)?;
    retitle(&mut a, stem(MEG_UTIL_NEW));
    Ok(finish_ainb(a, MEG_UTIL_NEW)?.0)
}

fn patch_meg_return_event(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let mut rewrote: usize = 0;
    for i in a.find_els(SET_BRAIN) {
        if a.prop_s32(i, "BrainVerb") == Some(MEG_EVENT_VERB) {
            a.set_prop_s32(i, "BrainVerb", LAND_VERB)?;
            rewrote += 1;
        }
    }
    if rewrote == 0 {
        return Err(E::Format("enemy fix poe: meg return event module lacks BrainVerb 57 setter"));
    }
    retitle(&mut a, stem(MEG_RETURN_EVENT_NEW));
    Ok(finish_ainb(a, MEG_RETURN_EVENT_NEW)?.0)
}

fn patch_meg_bsa(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let updates: [(&str, &str, &str); 2] = [
        ("BrainAinPath", MEG_BRAIN, MEG_BRAIN_NEW),
        ("UtilityAinPath", MEG_UTIL, MEG_UTIL_NEW),
    ];
    for (key, old_path, new_path) in updates {
        let want: String = format!("Work/AI/Root/Enemy/{}.ain", stem(old_path));
        if y.root.get(key).and_then(Node::as_str) != Some(want.as_str()) {
            return Err(E::Msg(format!("enemy fix poe: meg BSAParam {key} does not match {want}")));
        }
        y.root.set(key, Node::Str(format!("Work/AI/Root/Enemy/{}.ain", stem(new_path))));
    }
    y.write()
}

fn patch_meg_common(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let verb: Node = y
        .root
        .get("EnterBattleOnInitBrainVerb")
        .cloned()
        .ok_or(E::Format("enemy fix poe: meg common has no EnterBattleOnInitBrainVerb"))?;
    y.root.set("SelectIdleBrainVerbDefault", verb);
    y.root.set("IsReturnToHomePosition", Node::Bool(false));
    y.root.set("IsEnableOutRoomHomePos", Node::Bool(true));
    y.write()
}

fn patch_meg_gpt(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let comps: &mut Node = y.root.get_mut("Components").ok_or(E::Format("enemy fix poe: meg GameParameterTable has no Components"))?;
    let want: String = format!("?{MEG_COMMON}");
    if comps.get("EnemyCommonParam").and_then(Node::as_str) != Some(want.as_str()) {
        return Err(E::Msg(format!("enemy fix poe: meg GameParameterTable EnemyCommonParam does not match {want}")));
    }
    comps.set("EnemyCommonParam", Node::Str(format!("?{MEG_COMMON_NEW}")));
    y.write()
}

fn patch_meg_bb_info(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let tables: &mut Vec<Node> = y
        .root
        .get_mut("BlackboardParamTables")
        .and_then(|v: &mut Node| v.as_arr_mut())
        .ok_or(E::Format("enemy fix poe: meg BlackboardInfo missing BlackboardParamTables"))?;
    let want: String = pk::work(MEG_BB);
    let next: String = pk::work(MEG_BB_NEW);
    let mut hit: usize = 0;
    for item in tables.iter_mut() {
        if item.as_str() == Some(want.as_str()) {
            *item = Node::Str(next.clone());
            hit += 1;
        }
    }
    if hit != 1 {
        return Err(E::Msg(format!("enemy fix poe: meg BlackboardInfo does not reference {want} once")));
    }
    y.write()
}

fn patch_meg_sight(sight: &mut Node) {
    sight.set("DefaultFilter", Node::Str(FILTER_NONE.to_string()));
    sight.set("DiscoverAngle", Node::F32(HYRULE_ANGLE));
    sight.set("DiscoverVerticalCloseRangeMin", Node::F32(VERT_MIN));
    sight.set("DiscoverVerticalRangeMin", Node::F32(VERT_MIN));
}

fn patch_meg_perc(raw: &[u8]) -> Res<Vec<u8>> {
    let base_perc: Vec<u8> = patch_perc(raw)?;
    let mut y: Byml = Byml::parse(&base_perc)?;
    y.root.set("IsForceSystemRange", Node::Bool(true));
    y.root.set("DefaultFilter", Node::Str(FILTER_NONE.to_string()));
    y.root.set("UseIntuition", Node::Bool(true));
    let sight: &mut Node = y.root.get_mut("SightParam").ok_or(E::Format("enemy fix poe: meg perception has no SightParam"))?;
    patch_meg_sight(sight);
    sight.set("DiscoverHorizontalRange", Node::F32(MEG_SIGHT));
    let custom: &mut Node = y.root.get_mut("CustomSightParam").ok_or(E::Format("enemy fix poe: meg perception has no CustomSightParam"))?;
    for k in ["Sleep", "LandBattle", "ForceBattle"] {
        let cs: &mut Node = custom.get_mut(k).ok_or_else(|| E::Msg(format!("enemy fix poe: meg CustomSightParam has no {k}")))?;
        patch_meg_sight(cs);
    }
    let intui: &mut Node = y.root.get_mut("IntuitionParam").ok_or(E::Format("enemy fix poe: meg perception has no IntuitionParam"))?;
    intui.set("Range", Node::F32(MEG_INTUITION));
    intui.set("TrackRange", Node::F32(MEG_INTUITION));
    y.write()
}

pub fn patch_meg_bb(raw: &[u8]) -> Res<(Vec<u8>, bool)> {
    let mut y: Byml = Byml::parse(raw)?;
    let arr: &mut Vec<Node> = y
        .root
        .get_mut("BlackboardParamBoolArray")
        .and_then(|v: &mut Node| v.as_arr_mut())
        .ok_or(E::Format("enemy fix poe: meg blackboard missing BlackboardParamBoolArray"))?;
    let mut changed: bool = false;
    for item in arr.iter_mut() {
        if item.get("BBKey").and_then(Node::as_str) == Some(MEG_BATTLE_DISABLED) {
            if item.get("InitVal") != Some(&Node::Bool(false)) {
                item.set("InitVal", Node::Bool(false));
                changed = true;
            }
        }
    }
    if !changed {
        return Ok((raw.to_vec(), false));
    }
    Ok((y.write()?, true))
}

fn patch_composer_brain(raw: &[u8], brain_new: &str, land_new: &str) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let boot: usize = find_unique(&a, LOGIC_BOOL, "PlugName", BOOT_PLUG)?;
    let (boot_sel, plug_idx): (usize, usize) = find_boot_selector(&a, boot)?;
    let wake_el: u32 = a.params[boot_sel]
        .group(2)
        .iter()
        .find(|pl| a.s(pl.b) == "True")
        .map(|pl| pl.a)
        .ok_or(E::Format("enemy fix poe: composer brain IsBoot selector lacks True branch"))?;
    if a.el_name(wake_el as usize) != SET_BRAIN || a.prop_s32(wake_el as usize, "BrainVerb") != Some(GETUP_VERB) {
        return Err(E::Format("enemy fix poe: composer brain IsBoot True branch is not GetUp setter"));
    }
    a.params[boot_sel].plugs[plug_idx].a = wake_el;
    let land_els: Vec<usize> = a.find_els(stem(POE_LAND));
    let [land_el] = land_els.as_slice() else {
        return Err(E::Format("enemy fix poe: composer brain does not name Poe landbattle once"));
    };
    rename(&mut a, *land_el, stem(land_new));
    repoint(&mut a, file(POE_LAND), file(land_new))?;
    let searches: Vec<usize> = a.find_els(TARGET_SEARCH);
    let [search] = searches.as_slice() else {
        return Err(E::Format("enemy fix poe: composer brain does not have one PerceptionTargetSearchAndSet"));
    };
    a.force_s32(*search, "SenseType", 0)?;
    let mut patched_wait: usize = 0;
    for i in a.find_els(BOKOBLIN_WAIT) {
        if matches!(a.prop_s32(i, "BrainVerb"), Some(LAND_VERB) | Some(COMPOSER_WAIT_VERB)) {
            a.set_prop_bool(i, "IsCheckTargetBySystem", true)?;
            patched_wait += 1;
        }
    }
    if patched_wait < 2 {
        return Err(E::Format("enemy fix poe: composer brain lacks expected Bokoblin.brain.wait.module nodes"));
    }
    retitle(&mut a, stem(brain_new));
    Ok(finish_ainb(a, brain_new)?.0)
}

fn patch_composer_land(raw: &[u8], land_new: &str) -> Res<Vec<u8>> {
    let room_cut: Vec<u8> = patch_land_room(raw, POE_LAND)?.0;
    let mut a: Ainb = Ainb::parse(&room_cut)?;
    let noop_el: u32 = *a.find_els(NOOP).first().ok_or(E::Format("enemy fix poe: composer land lacks ExecuteGenericSetResultNone"))? as u32;
    let bad: Vec<u32> = (0..a.els.len())
        .filter(|&i| a.el_name(i) == SET_BRAIN && matches!(a.prop_s32(i, "BrainVerb"), Some(RETURN_HOME_VERB) | Some(BREAK_UP_VERB)))
        .map(|i| i as u32)
        .collect();
    if bad.is_empty() {
        return Err(E::Format("enemy fix poe: composer land lacks ReturnToHomePosition setters"));
    }
    for p in &mut a.params {
        for pl in &mut p.plugs {
            if bad.contains(&pl.a) {
                pl.a = noop_el;
            }
        }
    }
    retitle(&mut a, stem(land_new));
    Ok(finish_ainb(a, land_new)?.0)
}

fn patch_composer_util(raw: &[u8], util_new: &str) -> Res<Vec<u8>> {
    let cleaned: Vec<u8> = patch_utility_anchor(raw, POE_UTIL)?.0;
    let mut a: Ainb = Ainb::parse(&cleaned)?;
    retitle(&mut a, stem(util_new));
    Ok(finish_ainb(a, util_new)?.0)
}

fn patch_composer_int_die(raw: &[u8], die_new: &str) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let dummy_el: u32 = *a.find_els(DUMMY).first().ok_or(E::Format("enemy fix poe: composer interruptdie lacks ExecuteGenericDummyAction"))? as u32;
    let drops: Vec<u32> = a.find_els(DROP_ALL_EQUIP).into_iter().map(|i| i as u32).collect();
    if drops.is_empty() {
        return Err(E::Format("enemy fix poe: composer interruptdie lacks OneShotEquipmentUserRequestDropAll"));
    }
    let mut rewired: usize = 0;
    for p in &mut a.params {
        let s: usize = p.pl[2][1] as usize;
        let n: usize = p.pl[2][0] as usize;
        for pl in &mut p.plugs[s..s + n] {
            if drops.contains(&pl.a) {
                pl.a = dummy_el;
                rewired += 1;
            }
        }
    }
    if rewired == 0 {
        return Err(E::Format("enemy fix poe: composer interruptdie had no plugs to OneShotEquipmentUserRequestDropAll"));
    }
    retitle(&mut a, stem(die_new));
    Ok(finish_ainb(a, die_new)?.0)
}

fn patch_composer_action(raw: &[u8], action_new: &str, die_new: &str) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let dies: Vec<usize> = a.find_els(stem(POE_INT_DIE));
    if dies.is_empty() {
        return Err(E::Format("enemy fix poe: composer action root lacks Poe.action.interruptdie.module"));
    }
    for i in dies {
        rename(&mut a, i, stem(die_new));
    }
    repoint(&mut a, file(POE_INT_DIE), file(die_new))?;
    retitle(&mut a, stem(action_new));
    Ok(finish_ainb(a, action_new)?.0)
}

fn patch_composer_bsa(raw: &[u8], brain_new: &str, util_new: &str, action_new: &str) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let updates: [(&str, &str, &str); 3] = [
        ("ActionSlotMainAin", POE_ACTION, action_new),
        ("BrainAinPath", POE_BRAIN, brain_new),
        ("UtilityAinPath", POE_UTIL, util_new),
    ];
    for (key, old_path, new_path) in updates {
        let want: String = format!("Work/AI/Root/Enemy/{}.ain", stem(old_path));
        if y.root.get(key).and_then(Node::as_str) != Some(want.as_str()) {
            return Err(E::Msg(format!("enemy fix poe: composer BSAParam {key} does not match {want}")));
        }
        y.root.set(key, Node::Str(format!("Work/AI/Root/Enemy/{}.ain", stem(new_path))));
    }
    y.write()
}

fn patch_composer_perc(raw: &[u8]) -> Res<Vec<u8>> {
    let base_perc: Vec<u8> = patch_perc(raw)?;
    let mut y: Byml = Byml::parse(&base_perc)?;
    y.root.set("UseIntuition", Node::Bool(true));
    let sight: &mut Node = y.root.get_mut("SightParam").ok_or(E::Format("enemy fix poe: composer perception has no SightParam"))?;
    sight.set("DiscoverAngle", Node::F32(COMPOSER_ANGLE));
    sight.set("DiscoverHorizontalRange", Node::F32(COMPOSER_SIGHT));
    let custom: &mut Node = y.root.get_mut("CustomSightParam").ok_or(E::Format("enemy fix poe: composer perception has no CustomSightParam"))?;
    let sleep: &mut Node = custom.get_mut("Sleep").ok_or(E::Format("enemy fix poe: composer CustomSightParam has no Sleep"))?;
    patch_meg_sight(sleep);
    let intui: &mut Node = y.root.get_mut("IntuitionParam").ok_or(E::Format("enemy fix poe: composer perception has no IntuitionParam"))?;
    intui.set("Range", Node::F32(COMPOSER_INTUITION));
    intui.set("TrackRange", Node::F32(COMPOSER_INTUITION));
    y.write()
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

fn remove_sim_child(a: &mut Ainb, target: usize, ctx: &str) -> Res<()> {
    let (sim_el, pos): (usize, usize) = (0..a.els.len())
        .filter(|&i| a.el_type(i) == 3)
        .find_map(|i| a.params.get(i).and_then(|p| p.group(2).iter().position(|pl| pl.a as usize == target)).map(|pos| (i, pos)))
        .ok_or_else(|| E::Msg(format!("enemy fix poe: {ctx} Simultaneous does not call target {target}")))?;
    a.params[sim_el].remove_plug(2, pos)?;
    Ok(())
}

fn patch_big_util(raw: &[u8]) -> Res<Vec<u8>> {
    let cleaned: Vec<u8> = patch_utility_anchor(raw, BIG_UTIL)?.0;
    let mut a: Ainb = Ainb::parse(&cleaned)?;
    let rail_el: usize = *a.find_els(BIG_RAIL_MOVE).first().ok_or(E::Format("enemy fix poe: big util lacks ExecuteCloseRailMove"))?;
    let (rail_sim, rail_pos): (usize, usize) = (0..a.els.len())
        .filter(|&i| a.el_type(i) == 3)
        .find_map(|i| {
            a.params.get(i).and_then(|p| {
                p.group(2).iter().position(|pl| {
                    let k: usize = pl.a as usize;
                    a.el_type(k) == 2 && reaches_el(&a, k, rail_el, &mut Vec::new())
                })
            }).map(|pos| (i, pos))
        })
        .ok_or(E::Format("enemy fix poe: big util lacks rail Sequential under Simultaneous"))?;
    a.params[rail_sim].remove_plug(2, rail_pos)?;
    for nm in [BIG_INIT_GD, BIG_DROP_OW] {
        let hits: Vec<usize> = a.find_els(nm);
        let [el] = hits.as_slice() else {
            return Err(E::Msg(format!("enemy fix poe: big util lacks unique {nm}")));
        };
        remove_sim_child(&mut a, *el, nm)?;
    }
    let dummy_el: u32 = *a.find_els(DUMMY).first().ok_or(E::Format("enemy fix poe: big util lacks ExecuteGenericDummyAction"))? as u32;
    let respawns: Vec<u32> = a.find_els(BIG_RESPAWN).into_iter().map(|i| i as u32).collect();
    if respawns.is_empty() {
        return Err(E::Format("enemy fix poe: big util lacks OneShotPoeBigRequestSetIsRespawnFlag"));
    }
    for p in &mut a.params {
        let s: usize = p.pl[2][1] as usize;
        let n: usize = p.pl[2][0] as usize;
        for pl in &mut p.plugs[s..s + n] {
            if respawns.contains(&pl.a) {
                pl.a = dummy_el;
            }
        }
    }
    let selectors: Vec<usize> = (0..a.els.len())
        .filter(|&i| a.el_type(i) == 1 && a.params.get(i).is_some_and(|p| p.group(5).iter().any(|pl| a.el_name(pl.a as usize) == GET_ACTION_VERB)))
        .collect();
    let [sel_el] = selectors.as_slice() else {
        return Err(E::Format("enemy fix poe: big util lacks unique ActionVerb S32Selector"));
    };
    let sel_el: usize = *sel_el;
    let cases: &[Plug] = a.params[sel_el].group(2);
    let last_plug: &Plug = cases.last().ok_or(E::Format("enemy fix poe: big util ActionVerb S32Selector has no cases"))?;
    if a.el_name(last_plug.a as usize) != BIG_ALPHA_UTIL || last_plug.extra.len() != 8 {
        return Err(E::Format("enemy fix poe: big util ActionVerb S32Selector default is not ExecutePoeAlphaParamProc"));
    }
    if !cases.iter().any(|pl| pl.extra.len() == 8 && i32::from_le_bytes([pl.extra[4], pl.extra[5], pl.extra[6], pl.extra[7]]) == GETUP_ACTION_VERB) {
        let tpl: Plug = cases[0].clone();
        if tpl.extra.len() != 8 {
            return Err(E::Format("enemy fix poe: big util ActionVerb S32Selector case layout unexpected"));
        }
        let mut extra: Vec<u8> = tpl.extra[0..4].to_vec();
        extra.extend_from_slice(&GETUP_ACTION_VERB.to_le_bytes());
        let pos: usize = cases.len() - 1;
        a.params[sel_el].add_plug(2, pos, Plug { a: dummy_el, b: tpl.b, extra })?;
    }
    retitle(&mut a, stem(BIG_UTIL_NEW));
    Ok(finish_ainb(a, BIG_UTIL_NEW)?.0)
}

fn cmd_el(a: &Ainb, cmd_name: &str) -> Res<usize> {
    let n: usize = a.cmds.len() / CMD_BYTES;
    for i in 0..n {
        let o: usize = i * CMD_BYTES;
        let noff: u32 = u32::from_le_bytes([a.cmds[o], a.cmds[o + 1], a.cmds[o + 2], a.cmds[o + 3]]);
        if a.s(noff) == cmd_name {
            return Ok(u16::from_le_bytes([a.cmds[o + 20], a.cmds[o + 21]]) as usize);
        }
    }
    Err(E::Msg(format!("enemy fix poe: big action lacks command {cmd_name}")))
}

fn redirect_cmd(a: &mut Ainb, cmd_name: &str, to_el: u16) -> Res<()> {
    let n: usize = a.cmds.len() / CMD_BYTES;
    for i in 0..n {
        let o: usize = i * CMD_BYTES;
        let noff: u32 = u32::from_le_bytes([a.cmds[o], a.cmds[o + 1], a.cmds[o + 2], a.cmds[o + 3]]);
        if a.s(noff) == cmd_name {
            a.cmds[o + 20..o + 22].copy_from_slice(&to_el.to_le_bytes());
            return Ok(());
        }
    }
    Err(E::Msg(format!("enemy fix poe: big action lacks command {cmd_name}")))
}

fn patch_big_die(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let dummy_el: u32 = *a.find_els(DUMMY).first().ok_or(E::Format("enemy fix poe: big die lacks ExecuteGenericDummyAction"))? as u32;
    let drops: Vec<u32> = a.find_els(DROP_RESERVE).into_iter().map(|i| i as u32).collect();
    if drops.is_empty() {
        return Err(E::Format("enemy fix poe: big die lacks OneShotDropReserveDropItemCreate"));
    }
    for p in &mut a.params {
        let s: usize = p.pl[2][1] as usize;
        let n: usize = p.pl[2][0] as usize;
        for pl in &mut p.plugs[s..s + n] {
            if drops.contains(&pl.a) {
                pl.a = dummy_el;
            }
        }
    }
    retitle(&mut a, stem(BIG_DIE_NEW));
    Ok(finish_ainb(a, BIG_DIE_NEW)?.0)
}

fn patch_big_action(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let alphas: Vec<usize> = a.find_els(ALPHA_PROC);
    let [alpha_el] = alphas.as_slice() else {
        return Err(E::Format("enemy fix poe: big action lacks ExecutePoeBaseModelAlphaFadeInOutProc"));
    };
    let alpha_el: usize = *alpha_el;
    a.force_bool(alpha_el, "IsSleep", false)?;
    a.force_bool(alpha_el, "IsAppear", true)?;
    let wait_els: Vec<usize> = a.find_els(POE_WAIT);
    let [wait_el] = wait_els.as_slice() else {
        return Err(E::Format("enemy fix poe: big action lacks Poe.action.wait.module"));
    };
    let wait_el: u32 = *wait_el as u32;
    let walk_el: u16 = *a.find_els(POE_WALK).first().ok_or(E::Format("enemy fix poe: big action lacks Poe.action.walk.module"))? as u16;
    let dummy_el: u32 = *a.find_els(DUMMY).first().ok_or(E::Format("enemy fix poe: big action lacks ExecuteGenericDummyAction"))? as u32;
    let sleep_vanish: Vec<u32> = a
        .find_els(SLEEP_AS)
        .into_iter()
        .filter(|&i| matches!(a.prop_str(i, "ASCommand"), Some("Sleep" | "Vanish")))
        .map(|i| i as u32)
        .collect();
    if sleep_vanish.len() < 2 {
        return Err(E::Format("enemy fix poe: big action lacks Sleep/Vanish AS nodes"));
    }
    let mut bad_els: Vec<u32> = Vec::new();
    for nm in [REQ_DEATH, BIG_RESPAWN, INVINCIBLE, BIG_WALKBACK] {
        let hits: Vec<usize> = a.find_els(nm);
        if hits.is_empty() {
            return Err(E::Msg(format!("enemy fix poe: big action lacks {nm}")));
        }
        bad_els.extend(hits.into_iter().map(|i| i as u32));
    }
    for p in &mut a.params {
        let s: usize = p.pl[2][1] as usize;
        let n: usize = p.pl[2][0] as usize;
        for pl in &mut p.plugs[s..s + n] {
            if sleep_vanish.contains(&pl.a) {
                pl.a = wait_el;
            } else if bad_els.contains(&pl.a) {
                pl.a = dummy_el;
            }
        }
    }
    redirect_cmd(&mut a, "WalkBackwards", walk_el)?;
    let getup_el: usize = cmd_el(&a, "GetUp")?;
    if a.el_name(getup_el) != stem(BIG_GETUP) {
        return Err(E::Msg(format!("enemy fix poe: big action GetUp does not target {}", stem(BIG_GETUP))));
    }
    let die_els: Vec<usize> = a.find_els(stem(BIG_DIE));
    let [die_el] = die_els.as_slice() else {
        return Err(E::Format("enemy fix poe: big action lacks unique PoeBig.action.die.module"));
    };
    rename(&mut a, *die_el, stem(BIG_DIE_NEW));
    repoint(&mut a, file(BIG_DIE), file(BIG_DIE_NEW))?;
    retitle(&mut a, stem(BIG_ACTION_NEW));
    Ok(finish_ainb(a, BIG_ACTION_NEW)?.0)
}

fn patch_big_bsa(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let updates: [(&str, &str, &str); 3] = [
        ("ActionSlotMainAin", BIG_ACTION, BIG_ACTION_NEW),
        ("BrainAinPath", HYRULE_BRAIN, BIG_BRAIN_NEW),
        ("UtilityAinPath", BIG_UTIL, BIG_UTIL_NEW),
    ];
    for (key, old_path, new_path) in updates {
        let want: String = format!("Work/AI/Root/Enemy/{}.ain", stem(old_path));
        if y.root.get(key).and_then(Node::as_str) != Some(want.as_str()) {
            return Err(E::Msg(format!("enemy fix poe: big BSAParam {key} does not match {want}")));
        }
        y.root.set(key, Node::Str(format!("Work/AI/Root/Enemy/{}.ain", stem(new_path))));
    }
    if y.root.get("SchedulerParamPath").and_then(Node::as_str) != Some(BIG_SCHED_PATH) {
        return Err(E::Msg(format!("enemy fix poe: big BSAParam SchedulerParamPath does not match {BIG_SCHED_PATH}")));
    }
    y.root.set("SchedulerParamPath", Node::Str(HYRULE_SCHED_PATH.to_string()));
    y.write()
}

fn patch_big_life(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let want: String = format!("Work/{}.gyml", HYRULE_DMG.strip_suffix(".bgyml").unwrap_or(HYRULE_DMG));
    if y.root.get("DamageParameters").and_then(Node::as_str) != Some(want.as_str()) {
        return Err(E::Msg(format!("enemy fix poe: big LifeParam DamageParameters does not match {want}")));
    }
    let next: String = format!("Work/{}.gyml", BIG_DMG_NEW.strip_suffix(".bgyml").unwrap_or(BIG_DMG_NEW));
    y.root.set("DamageParameters", Node::Str(next));
    y.write()
}

fn patch_big_common(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let verb: Node = y
        .root
        .get("EnterBattleOnInitBrainVerb")
        .cloned()
        .ok_or(E::Format("enemy fix poe: big common has no EnterBattleOnInitBrainVerb"))?;
    y.root.set("SelectIdleBrainVerbDefault", verb);
    y.root.set("IsReturnToHomePosition", Node::Bool(false));
    y.root.set("IsEnableOutRoomHomePos", Node::Bool(true));
    y.write()
}

fn patch_big_gpt(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let comps: &mut Node = y.root.get_mut("Components").ok_or(E::Format("enemy fix poe: big GameParameterTable has no Components"))?;
    let want: String = format!("?{BIG_COMMON}");
    if comps.get("EnemyCommonParam").and_then(Node::as_str) != Some(want.as_str()) {
        return Err(E::Msg(format!("enemy fix poe: big GameParameterTable EnemyCommonParam does not match {want}")));
    }
    comps.set("EnemyCommonParam", Node::Str(format!("?{BIG_COMMON_NEW}")));
    y.write()
}

fn replace_entry(es: &mut [Entry], name: &str, f: fn(&[u8]) -> Res<(Vec<u8>, bool)>) -> Res<bool> {
    let pos: usize = es.iter().position(|e: &Entry| e.name == name).ok_or_else(|| E::Msg(format!("enemy fix poe: pack missing {name}")))?;
    let (next, changed): (Vec<u8>, bool) = f(&es[pos].data)?;
    if changed {
        es[pos].data = next;
    }
    Ok(changed)
}

fn entry<'a>(es: &'a [Entry], name: &str) -> Res<&'a Entry> {
    sarc::get(es, name).ok_or_else(|| E::Msg(format!("enemy fix poe: pack missing {name}")))
}

pub fn build_with_global(base: &[Entry], modules: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    build_with_sources(base, modules, &[], from, class)
}

fn build_with_sources(base: &[Entry], modules: &[Entry], hyrule: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(E::Msg(format!("enemy fix poe: the {from} pack already holds files named {class}")));
    }
    let mut es: Vec<Entry> = base.to_vec();
    let dst_perc: String = pk::perception_file(class);
    let p_entry: &Entry = base
        .iter()
        .find(|e| e.name.starts_with(PERC_DIR))
        .ok_or_else(|| E::Msg(format!("enemy fix poe: the {from} pack has no PerceptionReceiverParam")))?;
    if is_hyrule(class) {
        replace_entry(&mut es, HYRULE_TGT, patch_hyrule_tgt)?;
        replace_entry(&mut es, HYRULE_DMG, patch_hyrule_dmg)?;
        let brain_src: &Entry = entry(modules, HYRULE_BRAIN)?;
        es.push(Entry { name: HYRULE_BRAIN_NEW.to_string(), data: patch_hyrule_brain(&brain_src.data)? });
        es.push(Entry { name: HYRULE_ACTION_NEW.to_string(), data: patch_hyrule_action(&entry(base, HYRULE_ACTION)?.data)? });
        es.push(Entry { name: HYRULE_LAND_NEW.to_string(), data: patch_hyrule_land(&entry(base, HYRULE_LAND)?.data)? });
        es.push(Entry { name: HYRULE_UTIL_NEW.to_string(), data: patch_hyrule_util(&entry(base, HYRULE_UTIL)?.data)? });
        es.push(Entry { name: HYRULE_BSA_NEW.to_string(), data: patch_hyrule_bsa(&entry(base, HYRULE_BSA)?.data)? });
        es.push(Entry { name: dst_perc.clone(), data: patch_hyrule_perc(&p_entry.data)? });
        es.push(Entry { name: pk::actor_file(class), data: pk::actor_param_with(from, &[(PERC_REF, format!("?{dst_perc}")), (BSA_REF, format!("?{HYRULE_BSA_NEW}"))])? });
    } else if is_big(class) {
        let brain_src: &Entry = entry(modules, HYRULE_BRAIN)?;
        es.push(Entry { name: BIG_BRAIN_NEW.to_string(), data: patch_big_brain(&brain_src.data)? });
        es.push(Entry { name: BIG_ACTION_NEW.to_string(), data: patch_big_action(&entry(base, BIG_ACTION)?.data)? });
        es.push(Entry { name: BIG_DIE_NEW.to_string(), data: patch_big_die(&entry(base, BIG_DIE)?.data)? });
        es.push(Entry { name: BIG_LAND_NEW.to_string(), data: patch_hyrule_land_for(&entry(base, HYRULE_LAND)?.data, BIG_LAND_NEW)? });
        es.push(Entry { name: BIG_UTIL_NEW.to_string(), data: patch_big_util(&entry(base, BIG_UTIL)?.data)? });
        es.push(Entry { name: BIG_BSA_NEW.to_string(), data: patch_big_bsa(&entry(base, BIG_BSA)?.data)? });
        es.push(Entry { name: BIG_DMG_NEW.to_string(), data: patch_hyrule_dmg(&entry(base, HYRULE_DMG)?.data)?.0 });
        es.push(Entry { name: BIG_LIFE_NEW.to_string(), data: patch_big_life(&entry(base, HYRULE_LIFE)?.data)? });
        es.push(Entry { name: BIG_COMMON_NEW.to_string(), data: patch_big_common(&entry(base, BIG_COMMON)?.data)? });
        es.push(Entry { name: BIG_GPT_NEW.to_string(), data: patch_big_gpt(&entry(base, BIG_GPT)?.data)? });
        for p in BIG_COPY_FROM_HYRULE {
            if !es.iter().any(|e| e.name == p) {
                es.push(entry(hyrule, p)?.clone());
            }
        }
        es.push(Entry { name: dst_perc.clone(), data: patch_hyrule_perc(&p_entry.data)? });
        es.push(Entry {
            name: pk::actor_file(class),
            data: pk::actor_param_with(
                from,
                &[
                    (PERC_REF, format!("?{dst_perc}")),
                    (BSA_REF, format!("?{BIG_BSA_NEW}")),
                    (LIFE_REF, format!("?{BIG_LIFE_NEW}")),
                    (DROP_REF, format!("?{DROP_DEFAULT}")),
                    (DEATH_REF, format!("?{HYRULE_DEATH}")),
                    (GPT_REF, format!("?{BIG_GPT_NEW}")),
                ],
            )?,
        });
    } else if is_meg(class) {
        es.push(Entry { name: MEG_BRAIN_NEW.to_string(), data: patch_meg_brain(&entry(base, MEG_BRAIN)?.data)? });
        es.push(Entry { name: MEG_LAND_NEW.to_string(), data: patch_meg_land(&entry(base, MEG_LAND)?.data, &entry(base, MEG_BRAIN)?.data)? });
        es.push(Entry { name: MEG_UTIL_NEW.to_string(), data: patch_meg_util(&entry(base, MEG_UTIL)?.data)? });
        es.push(Entry { name: MEG_RETURN_EVENT_NEW.to_string(), data: patch_meg_return_event(&entry(base, MEG_RETURN_EVENT)?.data)? });
        es.push(Entry { name: MEG_BSA_NEW.to_string(), data: patch_meg_bsa(&entry(base, MEG_BSA)?.data)? });
        es.push(Entry { name: MEG_COMMON_NEW.to_string(), data: patch_meg_common(&entry(base, MEG_COMMON)?.data)? });
        es.push(Entry { name: MEG_GPT_NEW.to_string(), data: patch_meg_gpt(&entry(base, MEG_GPT)?.data)? });
        es.push(Entry { name: MEG_BB_NEW.to_string(), data: patch_meg_bb(&entry(base, MEG_BB)?.data)?.0 });
        es.push(Entry { name: MEG_BB_INFO_NEW.to_string(), data: patch_meg_bb_info(&entry(base, MEG_BB_INFO)?.data)? });
        es.push(Entry { name: dst_perc.clone(), data: patch_meg_perc(&p_entry.data)? });
        es.push(Entry {
            name: pk::actor_file(class),
            data: pk::actor_param_with(
                from,
                &[
                    (PERC_REF, format!("?{dst_perc}")),
                    (BSA_REF, format!("?{MEG_BSA_NEW}")),
                    (GPT_REF, format!("?{MEG_GPT_NEW}")),
                    (BB_REF, format!("?{MEG_BB_INFO_NEW}")),
                    (EVENT_REF, format!("?{EVENT_COMMON}")),
                ],
            )?,
        });
    } else if let Some((brain_new, land_new, util_new, action_new, die_new, bsa_new)) = composer_paths(class) {
        es.push(Entry { name: brain_new.to_string(), data: patch_composer_brain(&entry(base, POE_BRAIN)?.data, brain_new, land_new)? });
        es.push(Entry { name: land_new.to_string(), data: patch_composer_land(&entry(modules, POE_LAND)?.data, land_new)? });
        es.push(Entry { name: util_new.to_string(), data: patch_composer_util(&entry(modules, POE_UTIL)?.data, util_new)? });
        es.push(Entry { name: die_new.to_string(), data: patch_composer_int_die(&entry(base, POE_INT_DIE)?.data, die_new)? });
        es.push(Entry { name: action_new.to_string(), data: patch_composer_action(&entry(base, POE_ACTION)?.data, action_new, die_new)? });
        es.push(Entry { name: bsa_new.to_string(), data: patch_composer_bsa(&entry(base, POE_BSA)?.data, brain_new, util_new, action_new)? });
        es.push(Entry { name: dst_perc.clone(), data: patch_composer_perc(&p_entry.data)? });
        es.push(Entry {
            name: pk::actor_file(class),
            data: pk::actor_param_with(from, &[(PERC_REF, format!("?{dst_perc}")), (BSA_REF, format!("?{bsa_new}")), (EVENT_REF, format!("?{EVENT_COMMON}"))])?,
        });
    } else {
        replace_entry(&mut es, SISTERS_BRAIN, patch_sisters_brain)?;
        replace_entry(&mut es, SISTERS_LAND, |b| patch_land_room(b, SISTERS_LAND))?;
        replace_entry(&mut es, SISTERS_UTIL, |b| patch_utility_anchor(b, SISTERS_UTIL))?;
        es.push(Entry { name: dst_perc.clone(), data: patch_perc(&p_entry.data)? });
        es.push(Entry { name: pk::actor_file(class), data: pk::actor_param_with(from, &[(PERC_REF, format!("?{dst_perc}"))])? });
    }
    Ok(es)
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &KINDS)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str]) -> Res<Made> {
    let mut m: Made = Made::default();
    if classes.is_empty() {
        return Ok(m);
    }
    let modules: Vec<Entry> = sarc::parse(&rf.read_zs(GLOBAL)?)?;
    let hyrule_pack: Vec<Entry> = if classes.iter().any(|c| is_big(c)) {
        let hz: Vec<u8> = match have(&pk::pack_of(HYRULE_BASE)) {
            Some(z) => z,
            None => rf.read(&pk::pack_of(HYRULE_BASE))?,
        };
        sarc::parse(&rf.zs.decompress(&hz)?)?
    } else {
        Vec::new()
    };
    let (iraw, iid): (Vec<u8>, u32) = pk::current(rf, have, ACTOR_INFO)?;
    let (graw, gid): (Vec<u8>, u32) = pk::current(rf, have, GAME_ACTOR_INFO)?;
    let (traw, tid): (Vec<u8>, u32) = pk::current(rf, have, TAG)?;
    let mut info: Byml = Byml::parse(&iraw)?;
    let mut game: Byml = Byml::parse(&graw)?;
    let mut tag: Table = Table::parse(&traw)?;
    for class in classes {
        let from: &str = base_of(class).ok_or_else(|| E::Msg(format!("enemy fix poe: {class} is not one of the clones")))?;
        if rf.has(&pk::pack_of(class))? {
            return Err(E::Msg(format!("enemy fix poe: the game already ships {class}")));
        }
        let bz: Vec<u8> = match have(&pk::pack_of(from)) {
            Some(z) => z,
            None => rf.read(&pk::pack_of(from))?,
        };
        let braw: Vec<u8> = rf.zs.decompress(&bz)?;
        let base: Vec<Entry> = sarc::parse(&braw)?;
        let pid: u32 = dict_id(&bz).unwrap_or(PACK_DICT);
        let near: Vec<(String, usize)> = base.iter().chain(modules.iter()).chain(hyrule_pack.iter()).map(|e| (e.name.clone(), e.data.len())).collect();
        let es: Vec<Entry> = build_with_sources(&base, &modules, &hyrule_pack, from, class)?;
        let raw: Vec<u8> = sarc::write(&es)?;
        let mut own: Vec<String> = vec![pk::actor_file(class), pk::perception_file(class)];
        if is_hyrule(class) {
            own.extend([HYRULE_BRAIN_NEW, HYRULE_ACTION_NEW, HYRULE_LAND_NEW, HYRULE_UTIL_NEW, HYRULE_BSA_NEW].into_iter().map(str::to_string));
        } else if is_big(class) {
            own.extend([BIG_BRAIN_NEW, BIG_ACTION_NEW, BIG_DIE_NEW, BIG_LAND_NEW, BIG_UTIL_NEW, BIG_BSA_NEW, BIG_DMG_NEW, BIG_LIFE_NEW, BIG_COMMON_NEW, BIG_GPT_NEW].into_iter().map(str::to_string));
            for p in BIG_COPY_FROM_HYRULE {
                if rst.get(p).is_none() {
                    own.push(p.to_string());
                }
            }
        } else if is_meg(class) {
            own.extend(
                [MEG_BRAIN_NEW, MEG_LAND_NEW, MEG_UTIL_NEW, MEG_RETURN_EVENT_NEW, MEG_BSA_NEW, MEG_COMMON_NEW, MEG_GPT_NEW, MEG_BB_NEW, MEG_BB_INFO_NEW]
                    .into_iter()
                    .map(str::to_string),
            );
        } else if let Some((brain_new, land_new, util_new, action_new, die_new, bsa_new)) = composer_paths(class) {
            own.extend([brain_new, land_new, util_new, action_new, die_new, bsa_new].into_iter().map(str::to_string));
        }
        for p in own {
            let len: usize = entry(&es, &p)?.data.len();
            m.sizes.push((p.clone(), file_size(rst, &near, &p, len)?));
        }
        for e in es.iter().filter(|e| rst.get(&e.name).is_some()) {
            let was: usize = base.iter().chain(modules.iter()).chain(hyrule_pack.iter()).find(|b| b.name == e.name).map(|b| b.data.len()).unwrap_or(e.data.len());
            if e.data.len() > was {
                m.grown.push((e.name.clone(), was, e.data.len()));
            }
        }
        m.sizes.push((pk::pack_of(class), pack_size(raw.len())?));
        m.outs.push(Out { path: pk::pack_of(class), z: zs::compress_raw(&raw, Some(pid))?, old: 0, new: raw.len() });
        pk::rows(&mut info, &mut game, from, class, braw.len(), raw.len())?;
        if is_big(class) {
            let arr: &mut Vec<Node> = game.root.as_arr_mut().ok_or(E::Format("enemy fix poe: game actor info is not a list"))?;
            let row: &mut Node = arr.iter_mut().find(|r| rows::id(r) == Some(class)).ok_or(E::Format("enemy fix poe: missing big poe game actor row"))?;
            row.set(RESPAWN, Node::Bool(true));
        }
        pk::tags(&mut tag, from, class)?;
    }
    for (p, y, old, id) in [(ACTOR_INFO, &info, iraw.len(), iid), (GAME_ACTOR_INFO, &game, graw.len(), gid)] {
        let out: Vec<u8> = y.write()?;
        m.outs.push(Out { path: p.to_string(), z: zs::compress_raw(&out, Some(id))?, old, new: out.len() });
    }
    let tout: Vec<u8> = tag.write()?;
    m.outs.push(Out { path: TAG.to_string(), z: zs::compress_raw(&tout, Some(tid))?, old: traw.len(), new: tout.len() });
    Ok(m)
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    if classes.is_empty() {
        return Ok(0);
    }
    let root: PB = pack.work.join("romfs");
    if rst.is_none() {
        *rst = Some(rsizetable::load(rf)?);
    }
    let t: &mut Rst = rst.as_mut().ok_or(E::Format("enemy fix poe: no size table"))?;
    let have = |p: &str| -> Option<Vec<u8>> { fs::read(p.split('/').fold(root.clone(), |a, s| a.join(s))).ok() };
    let m: Made = stage(rf, &have, t, classes)?;
    for o in &m.outs {
        pack.write_romfs(&o.path, &o.z)?;
    }
    pk::sized(rf, t, &m)?;
    Ok(m.outs.len())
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
        for k in [FLAT, SHARP] {
            assert!(is_composer(k) && is_fixed(k));
        }
        assert!(is_big(BIG) && is_fixed(BIG));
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
        let h_act: Byml = Byml::parse(&crate::sarc::get(&hes, &pk::actor_file(HYRULE)).unwrap().data).unwrap();
        assert_eq!(h_act.root.get("Components").and_then(|c| c.get(PERC_REF)).and_then(Node::as_str), Some(format!("?{}", pk::perception_file(HYRULE)).as_str()));
        assert_eq!(h_act.root.get("Components").and_then(|c| c.get(BSA_REF)).and_then(Node::as_str), Some(format!("?{HYRULE_BSA_NEW}").as_str()));
        let h_bsa: Byml = Byml::parse(&crate::sarc::get(&hes, HYRULE_BSA_NEW).unwrap().data).unwrap();
        assert_eq!(h_bsa.root.get("BrainAinPath").and_then(Node::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(HYRULE_BRAIN_NEW)).as_str()));
        assert_eq!(h_bsa.root.get("ActionSlotMainAin").and_then(Node::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(HYRULE_ACTION_NEW)).as_str()));
        let h_perc: Byml = Byml::parse(&crate::sarc::get(&hes, &pk::perception_file(HYRULE)).unwrap().data).unwrap();
        assert_eq!(h_perc.root.get("DisableIfInsideEnemyForbidArea"), Some(&Node::Bool(false)));
        assert_eq!(h_perc.root.get("NoReceiveEmitInEnemyForbidArea"), Some(&Node::Bool(false)));
        assert_eq!(h_perc.root.get("UseIntuition"), Some(&Node::Bool(true)));
        assert_eq!(h_perc.root.get("SightParam").and_then(|s| s.get("DiscoverAngle")), Some(&Node::F32(HYRULE_ANGLE)));
        assert_eq!(h_perc.root.get("SightParam").and_then(|s| s.get("DiscoverHorizontalRange")), Some(&Node::F32(HYRULE_SIGHT)));
        assert_eq!(h_perc.root.get("SightParam").and_then(|s| s.get("DiscoverVerticalCloseRangeMin")), Some(&Node::F32(VERT_MIN)));
        assert_eq!(h_perc.root.get("SightParam").and_then(|s| s.get("DiscoverVerticalRangeMin")), Some(&Node::F32(VERT_MIN)));
        let h_brain: Ainb = Ainb::parse(&crate::sarc::get(&hes, HYRULE_BRAIN_NEW).unwrap().data).unwrap();
        let h_ts: usize = h_brain.find_els(TARGET_SEARCH)[0];
        assert_eq!(h_brain.in_s32(h_ts, "SenseType"), Some(0));
        let h_nf: usize = h_brain.params[h_ts].group(2).iter().find(|p| h_brain.s(p.b) == "TargetNotFound").unwrap().a as usize;
        assert_eq!(h_brain.prop_s32(h_nf, "BrainVerb"), Some(LAND_VERB));
        assert!(super::super::floormaster_mini::files(&h_brain).contains(&file(HYRULE_LAND_NEW)));
        let h_action: Ainb = Ainb::parse(&crate::sarc::get(&hes, HYRULE_ACTION_NEW).unwrap().data).unwrap();
        let h_alpha: usize = h_action.find_els(ALPHA_PROC)[0];
        let h_sleep_g: usize = h_action.find_in(h_alpha, 1, "IsSleep").unwrap();
        assert_eq!(h_action.input(1, h_sleep_g).map(|x| x.val[0]), Some(0));
        for p in &h_action.params {
            for pl in &p.plugs {
                assert!(h_action.el_name(pl.a as usize) != DELETE_ACTOR);
            }
        }
        let h_land: Ainb = Ainb::parse(&crate::sarc::get(&hes, HYRULE_LAND_NEW).unwrap().data).unwrap();
        let h_room: usize = h_land.find_els(ROOM_CHK)[0];
        let h_stack: usize = h_land.find_els(STACK)[0];
        assert!(!h_land.params[h_stack].group(2).iter().any(|pl| pl.a as usize == h_room));
        for p in &h_land.params {
            for pl in &p.plugs {
                assert!(h_land.el_name(pl.a as usize) != SET_BRAIN || !matches!(h_land.prop_s32(pl.a as usize, "BrainVerb"), Some(RETURN_HOME_VERB) | Some(BREAK_UP_VERB)));
            }
        }
        let h_util: Ainb = Ainb::parse(&crate::sarc::get(&hes, HYRULE_UTIL_NEW).unwrap().data).unwrap();
        let h_anch: usize = h_util.find_els(ANCHOR_HOME)[0];
        assert!(!(0..h_util.els.len()).filter(|&i| h_util.el_type(i) == 3).any(|i| h_util.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == h_anch))));
        for p in [HYRULE_BRAIN_NEW, HYRULE_ACTION_NEW, HYRULE_LAND_NEW, HYRULE_UTIL_NEW, HYRULE_BSA_NEW] {
            assert!(m.sizes.iter().any(|(s, _)| s == p), "missing size {p}");
        }
        assert!(m.sizes.iter().any(|(p, _)| p == &pk::perception_file(HYRULE)));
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
            let s_act: Byml = Byml::parse(&crate::sarc::get(&es, &pk::actor_file(k)).unwrap().data).unwrap();
            assert_eq!(s_act.root.get("Components").and_then(|c| c.get(PERC_REF)).and_then(Node::as_str), Some(format!("?{}", pk::perception_file(k)).as_str()));
            let s_perc: Byml = Byml::parse(&crate::sarc::get(&es, &pk::perception_file(k)).unwrap().data).unwrap();
            assert_eq!(s_perc.root.get("DisableIfInsideEnemyForbidArea"), Some(&Node::Bool(false)));
            assert_eq!(s_perc.root.get("NoReceiveEmitInEnemyForbidArea"), Some(&Node::Bool(false)));
            assert_eq!(s_perc.root.get("SightParam").and_then(|s| s.get("DiscoverVerticalCloseRangeMin")), Some(&Node::F32(VERT_MIN)));
            assert_eq!(s_perc.root.get("SightParam").and_then(|s| s.get("DiscoverVerticalRangeMin")), Some(&Node::F32(VERT_MIN)));
            let s_land: Ainb = Ainb::parse(&crate::sarc::get(&es, SISTERS_LAND).unwrap().data).unwrap();
            let s_room: usize = s_land.find_els(ROOM_CHK)[0];
            let s_stack: usize = s_land.find_els(STACK)[0];
            assert!(!s_land.params[s_stack].group(2).iter().any(|pl| pl.a as usize == s_room));
            let s_util: Ainb = Ainb::parse(&crate::sarc::get(&es, SISTERS_UTIL).unwrap().data).unwrap();
            let s_anch: usize = s_util.find_els(ANCHOR_HOME)[0];
            assert!(!(0..s_util.els.len()).filter(|&i| s_util.el_type(i) == 3).any(|i| s_util.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == s_anch))));
            assert!(m.sizes.iter().any(|(p, _)| p == &pk::perception_file(k)));
            let mut ainbs: usize = 0;
            for e in es.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
                let a: Ainb = Ainb::parse(&e.data).unwrap();
                let errs: Vec<String> = audit(&a);
                assert!(errs.is_empty(), "{k} {}: {errs:?}", e.name);
                ainbs += 1;
            }
            assert!(ainbs >= 9, "{k}: {ainbs}");
        }

        let mo: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(MEG)).unwrap();
        let mes: Vec<Entry> = crate::sarc::parse(&rf.zs.decompress(&mo.z).unwrap()).unwrap();
        assert!(mes.iter().any(|e| e.name == pk::actor_file(MEG)));
        let m_vanilla: Vec<Entry> = crate::sarc::parse(&rf.read_zs(&pk::pack_of(MEG_BASE)).unwrap()).unwrap();
        for b in &m_vanilla {
            let got: &Entry = crate::sarc::get(&mes, &b.name).unwrap();
            assert_eq!(got.data, b.data, "{MEG} mutated vanilla path {}", b.name);
        }
        let m_act: Byml = Byml::parse(&crate::sarc::get(&mes, &pk::actor_file(MEG)).unwrap().data).unwrap();
        assert_eq!(m_act.root.get("Components").and_then(|c| c.get(PERC_REF)).and_then(Node::as_str), Some(format!("?{}", pk::perception_file(MEG)).as_str()));
        assert_eq!(m_act.root.get("Components").and_then(|c| c.get(BSA_REF)).and_then(Node::as_str), Some(format!("?{MEG_BSA_NEW}").as_str()));
        assert_eq!(m_act.root.get("Components").and_then(|c| c.get(GPT_REF)).and_then(Node::as_str), Some(format!("?{MEG_GPT_NEW}").as_str()));
        assert_eq!(m_act.root.get("Components").and_then(|c| c.get(BB_REF)).and_then(Node::as_str), Some(format!("?{MEG_BB_INFO_NEW}").as_str()));
        assert_eq!(m_act.root.get("Components").and_then(|c| c.get(EVENT_REF)).and_then(Node::as_str), Some(format!("?{EVENT_COMMON}").as_str()));
        let m_bsa: Byml = Byml::parse(&crate::sarc::get(&mes, MEG_BSA_NEW).unwrap().data).unwrap();
        assert_eq!(m_bsa.root.get("BrainAinPath").and_then(Node::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(MEG_BRAIN_NEW)).as_str()));
        assert_eq!(m_bsa.root.get("UtilityAinPath").and_then(Node::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(MEG_UTIL_NEW)).as_str()));
        let m_gpt: Byml = Byml::parse(&crate::sarc::get(&mes, MEG_GPT_NEW).unwrap().data).unwrap();
        assert_eq!(m_gpt.root.get("Components").and_then(|c| c.get("EnemyCommonParam")).and_then(Node::as_str), Some(format!("?{MEG_COMMON_NEW}").as_str()));
        let m_bb_info: Byml = Byml::parse(&crate::sarc::get(&mes, MEG_BB_INFO_NEW).unwrap().data).unwrap();
        let m_bb_tables: &[Node] = m_bb_info.root.get("BlackboardParamTables").unwrap().as_arr().unwrap();
        assert!(m_bb_tables.iter().any(|x| x.as_str() == Some(pk::work(MEG_BB_NEW).as_str())));
        assert!(!m_bb_tables.iter().any(|x| x.as_str() == Some(pk::work(MEG_BB).as_str())));
        let m_bb: Byml = Byml::parse(&crate::sarc::get(&mes, MEG_BB_NEW).unwrap().data).unwrap();
        let m_bools: &[Node] = m_bb.root.get("BlackboardParamBoolArray").unwrap().as_arr().unwrap();
        assert!(m_bools.iter().any(|x| x.get("BBKey").and_then(Node::as_str) == Some(MEG_BATTLE_DISABLED) && x.get("InitVal") == Some(&Node::Bool(false))));
        let m_perc: Byml = Byml::parse(&crate::sarc::get(&mes, &pk::perception_file(MEG)).unwrap().data).unwrap();
        assert_eq!(m_perc.root.get("DisableIfInsideEnemyForbidArea"), Some(&Node::Bool(false)));
        assert_eq!(m_perc.root.get("IsForceSystemRange"), Some(&Node::Bool(true)));
        assert_eq!(m_perc.root.get("DefaultFilter"), Some(&Node::Str(FILTER_NONE.to_string())));
        for s_node in [
            m_perc.root.get("SightParam").unwrap(),
            m_perc.root.get("CustomSightParam").unwrap().get("Sleep").unwrap(),
            m_perc.root.get("CustomSightParam").unwrap().get("LandBattle").unwrap(),
            m_perc.root.get("CustomSightParam").unwrap().get("ForceBattle").unwrap(),
        ] {
            assert_eq!(s_node.get("DefaultFilter"), Some(&Node::Str(FILTER_NONE.to_string())));
            assert_eq!(s_node.get("DiscoverAngle"), Some(&Node::F32(HYRULE_ANGLE)));
            assert_eq!(s_node.get("DiscoverVerticalCloseRangeMin"), Some(&Node::F32(VERT_MIN)));
            assert_eq!(s_node.get("DiscoverVerticalRangeMin"), Some(&Node::F32(VERT_MIN)));
        }
        let m_com: Byml = Byml::parse(&crate::sarc::get(&mes, MEG_COMMON_NEW).unwrap().data).unwrap();
        assert_eq!(m_com.root.get("IsEnableOutRoomHomePos"), Some(&Node::Bool(true)));
        assert_eq!(m_com.root.get("IsReturnToHomePosition"), Some(&Node::Bool(false)));
        assert_eq!(m_com.root.get("SelectIdleBrainVerbDefault"), m_com.root.get("EnterBattleOnInitBrainVerb"));
        let m_brain: Ainb = Ainb::parse(&crate::sarc::get(&mes, MEG_BRAIN_NEW).unwrap().data).unwrap();
        assert!(super::super::floormaster_mini::files(&m_brain).contains(&file(MEG_RETURN_EVENT_NEW)));
        assert!(!super::super::floormaster_mini::files(&m_brain).contains(&file(MEG_RETURN_EVENT)));
        assert!(super::super::floormaster_mini::files(&m_brain).contains(&file(MEG_LAND_NEW)));
        assert!(!super::super::floormaster_mini::files(&m_brain).contains(&file(MEG_LAND)));
        assert!(!m_brain.find_els(stem(MEG_RETURN_EVENT_NEW)).is_empty());
        assert!(m_brain.find_els(stem(MEG_RETURN_EVENT)).is_empty());
        for i in m_brain.find_els(TARGET_SEARCH) {
            assert_eq!(m_brain.in_s32(i, "SenseType"), Some(0));
            assert_eq!(m_brain.prop_bool(i, "TrackTarget"), Some(true));
        }
        let m_updater: usize = m_brain.find_els(BRAIN_UPDATER)[0];
        let m_land_node: usize = m_brain.params[m_updater].group(2).iter().find(|pl| m_brain.s(pl.b) == LAND_CHILD_PLUG).unwrap().a as usize;
        assert_ne!(m_brain.el_type(m_land_node), hook::PARALLEL);
        assert_ne!(m_brain.el_type(m_land_node), 3);
        assert_ne!(m_brain.role(m_land_node), 4);
        assert_eq!(m_brain.el_name(m_land_node), stem(MEG_LAND_NEW));
        let m_land: Ainb = Ainb::parse(&crate::sarc::get(&mes, MEG_LAND_NEW).unwrap().data).unwrap();
        let g_es: Vec<Entry> = crate::sarc::parse(&rf.read_zs(GLOBAL).unwrap()).unwrap();
        let m_land_mods: Vec<&str> = super::super::floormaster_mini::files(&m_land);
        assert!(m_land_mods.contains(&TARGET_SEARCH_FILE));
        for mf in &m_land_mods {
            assert!(mf.ends_with(".ainb"), "{MEG_LAND_NEW} modc entry missing .ainb: {mf}");
            let ai_path: String = format!("AI/{mf}");
            assert!(
                crate::sarc::get(&mes, &ai_path).is_some() || crate::sarc::get(&g_es, &ai_path).is_some(),
                "{MEG_LAND_NEW} modc entry {mf} not found in pack or {GLOBAL}"
            );
        }
        let m_sim: usize = (0..m_land.els.len())
            .find(|&i| m_land.el_type(i) == 3 && m_land.params[i].group(2).iter().any(|pl| m_land.el_name(pl.a as usize) == "BossCommon.TargetBaseProcCheck.module"))
            .unwrap();
        let m_sel: usize = *m_land.params[m_sim].group(2).iter().map(|pl| pl.a as usize).collect::<Vec<_>>().last().unwrap();
        assert_eq!(m_land.el_type(m_sel), hook::SWITCH);
        let m_sel_in: crate::ainb::Input = m_land.input(1, m_land.find_in(m_sel, 1, "Input").unwrap()).unwrap();
        let m_tq: usize = m_sel_in.src as usize;
        assert_eq!(m_land.el_name(m_tq), TARGET_QUERY);
        assert_eq!(m_land.in_s32(m_tq, "TargetSlot"), Some(0));
        let m_tq_out: i16 = bool_out_idx(&m_land, m_tq, "IsValidTargetInfo").unwrap();
        let m_tq_base: usize = m_land.params[m_tq].ioe[1][2] as usize;
        let m_tq_word: u32 = u32_le(&m_land.outs[1], (m_tq_base + m_tq_out as usize) * 4).unwrap();
        assert_ne!(m_tq_word & LINKED, 0);
        let m_true: usize = m_land.params[m_sel].group(2).iter().find(|pl| m_land.s(pl.b) == "True").unwrap().a as usize;
        assert_eq!(m_land.el_name(m_true), DUMMY);
        let m_false: usize = m_land.params[m_sel].group(2).iter().find(|pl| m_land.s(pl.b) == "False").unwrap().a as usize;
        assert_eq!(m_land.el_name(m_false), TARGET_SEARCH);
        assert_eq!(m_land.in_s32(m_false, "SenseType"), Some(0));
        assert_eq!(m_land.input(0, m_land.find_in(m_false, 0, "SenseType").unwrap()).unwrap().flags, crate::ainb::build::IDLE);
        assert_eq!(m_land.input(0, m_land.find_in(m_false, 0, "TargetSlot").unwrap()).unwrap().flags, crate::ainb::build::IDLE);
        assert_eq!(m_land.prop_bool(m_false, "TrackTarget"), Some(true));
        let m_false_plugs: Vec<&str> = m_land.params[m_false].group(2).iter().map(|pl| m_land.s(pl.b)).collect();
        assert_eq!(m_false_plugs, vec!["TargetFound", "TargetNotFound"]);
        for k in ["TargetFound", "TargetNotFound"] {
            let m_end: usize = m_land.params[m_false].group(2).iter().find(|pl| m_land.s(pl.b) == k).unwrap().a as usize;
            assert_eq!(m_land.el_name(m_end), DUMMY);
        }
        assert!(audit(&m_land).is_empty());
        for i in m_brain.find_els(SET_BRAIN) {
            assert_ne!(m_brain.prop_s32(i, "BrainVerb"), Some(GETUP_VERB));
        }
        let m_ret: Ainb = Ainb::parse(&crate::sarc::get(&mes, MEG_RETURN_EVENT_NEW).unwrap().data).unwrap();
        for i in m_ret.find_els(SET_BRAIN) {
            assert_ne!(m_ret.prop_s32(i, "BrainVerb"), Some(MEG_EVENT_VERB));
            assert_eq!(m_ret.prop_s32(i, "BrainVerb"), Some(LAND_VERB));
        }
        let m_util: Ainb = Ainb::parse(&crate::sarc::get(&mes, MEG_UTIL_NEW).unwrap().data).unwrap();
        let m_anch: usize = m_util.find_els(ANCHOR_HOME)[0];
        assert!(!(0..m_util.els.len()).filter(|&i| m_util.el_type(i) == 3).any(|i| m_util.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == m_anch))));
        for p in [MEG_BRAIN_NEW, MEG_LAND_NEW, MEG_UTIL_NEW, MEG_RETURN_EVENT_NEW, MEG_BSA_NEW, MEG_COMMON_NEW, MEG_GPT_NEW, MEG_BB_NEW, MEG_BB_INFO_NEW] {
            assert!(m.sizes.iter().any(|(s, _)| s == p), "{MEG} missing size {p}");
        }
        assert!(m.sizes.iter().any(|(p, _)| p == &pk::actor_file(MEG)));
        assert!(m.sizes.iter().any(|(p, _)| p == &pk::perception_file(MEG)));
        assert!(m.sizes.iter().any(|(p, _)| p == &pk::pack_of(MEG)));
        let m_only: Made = stage(&mut rf, &none, &rst, &[MEG]).unwrap();
        assert!(m_only.grown.is_empty(), "{MEG} unexpected grown vanilla files: {:?}", m_only.grown);
        for e in mes.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            assert!(audit(&a).is_empty(), "{MEG} {}: {:?}", e.name, audit(&a));
        }

        for (k, base_k) in [(FLAT, FLAT_BASE), (SHARP, SHARP_BASE)] {
            let (brain_new, land_new, util_new, action_new, die_new, bsa_new): (&str, &str, &str, &str, &str, &str) = composer_paths(k).unwrap();
            assert_eq!(base_of(k), Some(base_k));
            let co: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(k)).unwrap();
            let ces: Vec<Entry> = crate::sarc::parse(&rf.zs.decompress(&co.z).unwrap()).unwrap();
            assert!(ces.iter().any(|e| e.name == pk::actor_file(k)));
            let c_act: Byml = Byml::parse(&crate::sarc::get(&ces, &pk::actor_file(k)).unwrap().data).unwrap();
            assert_eq!(c_act.root.get("Components").and_then(|c| c.get(PERC_REF)).and_then(Node::as_str), Some(format!("?{}", pk::perception_file(k)).as_str()));
            assert_eq!(c_act.root.get("Components").and_then(|c| c.get(BSA_REF)).and_then(Node::as_str), Some(format!("?{bsa_new}").as_str()));
            assert_eq!(c_act.root.get("Components").and_then(|c| c.get(EVENT_REF)).and_then(Node::as_str), Some(format!("?{EVENT_COMMON}").as_str()));
            let c_bsa: Byml = Byml::parse(&crate::sarc::get(&ces, bsa_new).unwrap().data).unwrap();
            assert_eq!(c_bsa.root.get("ActionSlotMainAin").and_then(Node::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(action_new)).as_str()));
            assert_eq!(c_bsa.root.get("BrainAinPath").and_then(Node::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(brain_new)).as_str()));
            assert_eq!(c_bsa.root.get("UtilityAinPath").and_then(Node::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(util_new)).as_str()));
            let c_perc: Byml = Byml::parse(&crate::sarc::get(&ces, &pk::perception_file(k)).unwrap().data).unwrap();
            assert_eq!(c_perc.root.get("DisableIfInsideEnemyForbidArea"), Some(&Node::Bool(false)));
            assert_eq!(c_perc.root.get("NoReceiveEmitInEnemyForbidArea"), Some(&Node::Bool(false)));
            assert_eq!(c_perc.root.get("UseIntuition"), Some(&Node::Bool(true)));
            assert_eq!(c_perc.root.get("SightParam").and_then(|s| s.get("DiscoverAngle")), Some(&Node::F32(COMPOSER_ANGLE)));
            assert_eq!(c_perc.root.get("SightParam").and_then(|s| s.get("DiscoverHorizontalRange")), Some(&Node::F32(COMPOSER_SIGHT)));
            let c_sleep: &Node = c_perc.root.get("CustomSightParam").unwrap().get("Sleep").unwrap();
            assert_eq!(c_sleep.get("DefaultFilter"), Some(&Node::Str(FILTER_NONE.to_string())));
            assert_eq!(c_sleep.get("DiscoverAngle"), Some(&Node::F32(COMPOSER_ANGLE)));
            assert_eq!(c_sleep.get("DiscoverVerticalCloseRangeMin"), Some(&Node::F32(VERT_MIN)));
            assert_eq!(c_sleep.get("DiscoverVerticalRangeMin"), Some(&Node::F32(VERT_MIN)));
            assert_eq!(c_perc.root.get("IntuitionParam").and_then(|s| s.get("Range")), Some(&Node::F32(COMPOSER_INTUITION)));
            let c_brain: Ainb = Ainb::parse(&crate::sarc::get(&ces, brain_new).unwrap().data).unwrap();
            let c_boot: usize = find_unique(&c_brain, LOGIC_BOOL, "PlugName", BOOT_PLUG).unwrap();
            for i in 0..c_brain.els.len() {
                if c_brain.el_type(i) == hook::SWITCH && c_brain.input_ids(i, 1).into_iter().any(|g: usize| c_brain.input(1, g).is_some_and(|x| x.src == c_boot as i16)) {
                    for pl in c_brain.params[i].group(2) {
                        assert_eq!(c_brain.el_name(pl.a as usize), SET_BRAIN);
                        assert_eq!(c_brain.prop_s32(pl.a as usize, "BrainVerb"), Some(GETUP_VERB));
                    }
                }
            }
            let c_waits: Vec<usize> = c_brain.find_els(BOKOBLIN_WAIT);
            assert!(c_waits.len() >= 2);
            for w_el in c_waits {
                if matches!(c_brain.prop_s32(w_el, "BrainVerb"), Some(LAND_VERB) | Some(COMPOSER_WAIT_VERB)) {
                    assert_eq!(c_brain.prop_bool(w_el, "IsCheckTargetBySystem"), Some(true), "{k} wait node {w_el}");
                }
            }
            let c_ts: usize = c_brain.find_els(TARGET_SEARCH)[0];
            assert_eq!(c_brain.in_s32(c_ts, "SenseType"), Some(0));
            assert!(super::super::floormaster_mini::files(&c_brain).contains(&file(land_new)));
            let c_land: Ainb = Ainb::parse(&crate::sarc::get(&ces, land_new).unwrap().data).unwrap();
            let c_room: usize = c_land.find_els(ROOM_CHK)[0];
            let c_stack: usize = c_land.find_els(STACK)[0];
            assert!(!c_land.params[c_stack].group(2).iter().any(|pl| pl.a as usize == c_room));
            for p in &c_land.params {
                for pl in &p.plugs {
                    assert!(c_land.el_name(pl.a as usize) != SET_BRAIN || !matches!(c_land.prop_s32(pl.a as usize, "BrainVerb"), Some(RETURN_HOME_VERB) | Some(BREAK_UP_VERB)));
                }
            }
            let c_util: Ainb = Ainb::parse(&crate::sarc::get(&ces, util_new).unwrap().data).unwrap();
            let c_anch: usize = c_util.find_els(ANCHOR_HOME)[0];
            assert!(!(0..c_util.els.len()).filter(|&i| c_util.el_type(i) == 3).any(|i| c_util.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == c_anch))));
            let c_action: Ainb = Ainb::parse(&crate::sarc::get(&ces, action_new).unwrap().data).unwrap();
            assert!(c_action.find_els(stem(POE_INT_DIE)).is_empty());
            assert!(!c_action.find_els(stem(die_new)).is_empty());
            assert!(super::super::floormaster_mini::files(&c_action).contains(&file(die_new)));
            assert!(!super::super::floormaster_mini::files(&c_action).contains(&file(POE_INT_DIE)));
            let c_die: Ainb = Ainb::parse(&crate::sarc::get(&ces, die_new).unwrap().data).unwrap();
            for p in &c_die.params {
                for pl in p.group(2) {
                    assert_ne!(c_die.el_name(pl.a as usize), DROP_ALL_EQUIP, "{k} still calls {DROP_ALL_EQUIP}");
                }
            }
            for p in [brain_new, land_new, util_new, action_new, die_new, bsa_new] {
                assert!(m.sizes.iter().any(|(s, _)| s == p), "{k} missing size {p}");
            }
            let m_comp: Made = stage(&mut rf, &none, &rst, &[k]).unwrap();
            assert!(m_comp.grown.is_empty(), "{k} unexpected grown vanilla files: {:?}", m_comp.grown);
            assert!(m.sizes.iter().any(|(p, _)| p == &pk::actor_file(k)));
            assert!(m.sizes.iter().any(|(p, _)| p == &pk::perception_file(k)));
            assert!(m.sizes.iter().any(|(p, _)| p == &pk::pack_of(k)));
            for e in ces.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
                let a: Ainb = Ainb::parse(&e.data).unwrap();
                assert!(audit(&a).is_empty(), "{k} {}: {:?}", e.name, audit(&a));
            }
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

        let add_f: crate::enemy_rando::plan::Add = crate::enemy_rando::plan::Add { id: "extra-pf".to_string(), map: from.map.clone(), age: Age::Both, room: from.room, kind: FLAT.to_string(), pos: [from.pos[0], from.pos[1], from.pos[2]], rot_y: 0.0, scale: None, behavior: None };
        let add_s: crate::enemy_rando::plan::Add = crate::enemy_rando::plan::Add { id: "extra-ps".to_string(), map: from.map.clone(), age: Age::Both, room: from.room, kind: SHARP.to_string(), pos: [from.pos[0], from.pos[1], from.pos[2]], rot_y: 0.0, scale: None, behavior: None };
        let add_b: crate::enemy_rando::plan::Add = crate::enemy_rando::plan::Add { id: "extra-pb".to_string(), map: from.map.clone(), age: Age::Both, room: from.room, kind: BIG.to_string(), pos: [from.pos[0], from.pos[1], from.pos[2]], rot_y: 0.0, scale: None, behavior: None };
        let xcs: Vec<Out> = ew::write_extras(&mut rf, &none, &[add_f, add_s, add_b]).unwrap();
        assert_eq!(placed(&mut rf, &xcs).unwrap(), vec![FLAT, SHARP, BIG]);

        let bo: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(BIG)).unwrap();
        let bes: Vec<Entry> = crate::sarc::parse(&rf.zs.decompress(&bo.z).unwrap()).unwrap();
        assert!(bes.iter().any(|e| e.name == pk::actor_file(BIG)));
        let b_act: Byml = Byml::parse(&crate::sarc::get(&bes, &pk::actor_file(BIG)).unwrap().data).unwrap();
        assert_eq!(b_act.root.get("Components").and_then(|c| c.get(PERC_REF)).and_then(Node::as_str), Some(format!("?{}", pk::perception_file(BIG)).as_str()));
        assert_eq!(b_act.root.get("Components").and_then(|c| c.get(BSA_REF)).and_then(Node::as_str), Some(format!("?{BIG_BSA_NEW}").as_str()));
        assert_eq!(b_act.root.get("Components").and_then(|c| c.get(LIFE_REF)).and_then(Node::as_str), Some(format!("?{BIG_LIFE_NEW}").as_str()));
        assert_eq!(b_act.root.get("Components").and_then(|c| c.get(DROP_REF)).and_then(Node::as_str), Some(format!("?{DROP_DEFAULT}").as_str()));
        assert_eq!(b_act.root.get("Components").and_then(|c| c.get(DEATH_REF)).and_then(Node::as_str), Some(format!("?{HYRULE_DEATH}").as_str()));
        assert_eq!(b_act.root.get("Components").and_then(|c| c.get(GPT_REF)).and_then(Node::as_str), Some(format!("?{BIG_GPT_NEW}").as_str()));
        assert!(b_act.root.get("Components").and_then(|c| c.get("ActorGameDataSetting")).is_none());
        let b_game: Byml = Byml::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == GAME_ACTOR_INFO).unwrap().z).unwrap()).unwrap();
        let b_game_row: &Node = crate::pickup_pack::rows::find(&b_game, BIG).unwrap();
        assert_eq!(b_game_row.get(RESPAWN), Some(&Node::Bool(true)));
        let b_gpt: Byml = Byml::parse(&crate::sarc::get(&bes, BIG_GPT_NEW).unwrap().data).unwrap();
        assert_eq!(b_gpt.root.get("Components").and_then(|c| c.get("EnemyCommonParam")).and_then(Node::as_str), Some(format!("?{BIG_COMMON_NEW}").as_str()));
        let b_com: Byml = Byml::parse(&crate::sarc::get(&bes, BIG_COMMON_NEW).unwrap().data).unwrap();
        let b_vanilla: Vec<Entry> = crate::sarc::parse(&rf.read_zs(&pk::pack_of(BIG_BASE)).unwrap()).unwrap();
        let b_vanilla_com: Byml = Byml::parse(&crate::sarc::get(&b_vanilla, BIG_COMMON).unwrap().data).unwrap();
        assert_eq!(b_com.root.get("EnterBattleOnInitBrainVerb"), b_vanilla_com.root.get("EnterBattleOnInitBrainVerb"));
        assert_eq!(b_com.root.get("EnterBattleOnInitBrainVerb"), b_com.root.get("SelectIdleBrainVerbDefault"));
        assert_eq!(b_com.root.get("IsReturnToHomePosition"), Some(&Node::Bool(false)));
        assert_eq!(b_com.root.get("IsEnableOutRoomHomePos"), Some(&Node::Bool(true)));
        let b_bsa: Byml = Byml::parse(&crate::sarc::get(&bes, BIG_BSA_NEW).unwrap().data).unwrap();
        assert_eq!(b_bsa.root.get("BrainAinPath").and_then(Node::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(BIG_BRAIN_NEW)).as_str()));
        assert_eq!(b_bsa.root.get("ActionSlotMainAin").and_then(Node::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(BIG_ACTION_NEW)).as_str()));
        assert_eq!(b_bsa.root.get("UtilityAinPath").and_then(Node::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(BIG_UTIL_NEW)).as_str()));
        assert_eq!(b_bsa.root.get("SchedulerParamPath").and_then(Node::as_str), Some(HYRULE_SCHED_PATH));
        for p in BIG_COPY_FROM_HYRULE {
            assert!(crate::sarc::get(&bes, p).is_some(), "missing copied {p}");
            assert!(rst.get(p).is_some() || m.sizes.iter().any(|(s, _)| s == p), "missing rst {p}");
        }
        let b_life: Byml = Byml::parse(&crate::sarc::get(&bes, BIG_LIFE_NEW).unwrap().data).unwrap();
        assert_eq!(b_life.root.get("DamageParameters").and_then(Node::as_str), Some("Work/Life/DamageParameters/Enemy_C_PoeBig.game__life__DamageParameters.gyml"));
        let b_dmg_raw: &[u8] = &crate::sarc::get(&bes, BIG_DMG_NEW).unwrap().data;
        assert_eq!(u32_le(b_dmg_raw, guard_val_offset(b_dmg_raw).unwrap()).unwrap(), GUARD_CALC);
        assert_eq!(crate::sarc::get(&bes, HYRULE_TGT).unwrap().data, crate::sarc::get(&b_vanilla, HYRULE_TGT).unwrap().data);
        let b_perc: Byml = Byml::parse(&crate::sarc::get(&bes, &pk::perception_file(BIG)).unwrap().data).unwrap();
        assert_eq!(b_perc.root.get("DisableIfInsideEnemyForbidArea"), Some(&Node::Bool(false)));
        assert_eq!(b_perc.root.get("NoReceiveEmitInEnemyForbidArea"), Some(&Node::Bool(false)));
        assert_eq!(b_perc.root.get("UseIntuition"), Some(&Node::Bool(true)));
        assert_eq!(b_perc.root.get("SightParam").and_then(|s| s.get("DiscoverAngle")), Some(&Node::F32(HYRULE_ANGLE)));
        let b_brain: Ainb = Ainb::parse(&crate::sarc::get(&bes, BIG_BRAIN_NEW).unwrap().data).unwrap();
        assert!(super::super::floormaster_mini::files(&b_brain).contains(&file(BIG_LAND_NEW)));
        assert_eq!(b_brain.el_name(5), BOKOBLIN_WAIT);
        assert_eq!(b_brain.prop_bool(5, "IsCheckTargetBySystem"), Some(true));
        let b_action: Ainb = Ainb::parse(&crate::sarc::get(&bes, BIG_ACTION_NEW).unwrap().data).unwrap();
        let b_getup_el: usize = (0..b_action.cmds.len() / CMD_BYTES)
            .find_map(|i| {
                let o: usize = i * CMD_BYTES;
                let noff: u32 = u32::from_le_bytes([b_action.cmds[o], b_action.cmds[o + 1], b_action.cmds[o + 2], b_action.cmds[o + 3]]);
                (b_action.s(noff) == "GetUp").then(|| u16::from_le_bytes([b_action.cmds[o + 20], b_action.cmds[o + 21]]) as usize)
            })
            .unwrap();
        assert_ne!(b_action.el_name(b_getup_el), DUMMY);
        assert_eq!(b_action.el_name(b_getup_el), stem(BIG_GETUP));
        assert!(super::super::floormaster_mini::files(&b_action).contains(&file(BIG_DIE_NEW)));
        assert!(!super::super::floormaster_mini::files(&b_action).contains(&file(BIG_DIE)));
        let b_die: Ainb = Ainb::parse(&crate::sarc::get(&bes, BIG_DIE_NEW).unwrap().data).unwrap();
        for p in &b_die.params {
            for pl in p.group(2) {
                assert_ne!(b_die.el_name(pl.a as usize), DROP_RESERVE);
            }
        }
        let b_getup: Ainb = Ainb::parse(&crate::sarc::get(&bes, BIG_GETUP).unwrap().data).unwrap();
        let vis_true: bool = b_getup.find_els("ExecuteModelSetVisible").into_iter().any(|i| b_getup.find_in(i, 1, "IsVisible").and_then(|g| b_getup.input(1, g)).is_some_and(|x| x.val[0] == 1));
        assert!(vis_true);
        let alpha_getup: usize = b_getup.find_els(ALPHA_PROC)[0];
        let alpha_getup_in: usize = b_getup.find_in(alpha_getup, 1, "IsGetUp").unwrap();
        assert_eq!(b_getup.input(1, alpha_getup_in).map(|x| x.val[0]), Some(1));
        let b_alpha: usize = b_action.find_els(ALPHA_PROC)[0];
        let b_sleep_g: usize = b_action.find_in(b_alpha, 1, "IsSleep").unwrap();
        let b_appear_g: usize = b_action.find_in(b_alpha, 1, "IsAppear").unwrap();
        assert_eq!(b_action.input(1, b_sleep_g).map(|x| x.val[0]), Some(0));
        assert_eq!(b_action.input(1, b_appear_g).map(|x| x.val[0]), Some(1));
        for p in &b_action.params {
            for pl in p.group(2) {
                let nm: &str = b_action.el_name(pl.a as usize);
                assert!(nm != BIG_RESPAWN && nm != REQ_DEATH && nm != INVINCIBLE && nm != BIG_WALKBACK, "{nm}");
            }
        }
        let b_util: Ainb = Ainb::parse(&crate::sarc::get(&bes, BIG_UTIL_NEW).unwrap().data).unwrap();
        let b_verb_sel: usize = (0..b_util.els.len())
            .find(|&i| b_util.el_type(i) == 1 && b_util.params[i].group(5).iter().any(|pl| b_util.el_name(pl.a as usize) == GET_ACTION_VERB))
            .unwrap();
        let b_verb_cases: Vec<(i32, &str)> = b_util.params[b_verb_sel]
            .group(2)
            .iter()
            .map(|pl| (i32::from_le_bytes([pl.extra[4], pl.extra[5], pl.extra[6], pl.extra[7]]), b_util.el_name(pl.a as usize)))
            .collect();
        assert!(b_verb_cases.contains(&(GETUP_ACTION_VERB, DUMMY)));
        assert_eq!(b_verb_cases.last(), Some(&(0, BIG_ALPHA_UTIL)));
        for p in &b_util.params {
            for pl in p.group(2) {
                let nm: &str = b_util.el_name(pl.a as usize);
                assert!(nm != BIG_RESPAWN && nm != BIG_INIT_GD && nm != BIG_DROP_OW && nm != ANCHOR_HOME, "{nm}");
            }
        }
        for p in [BIG_BRAIN_NEW, BIG_ACTION_NEW, BIG_DIE_NEW, BIG_LAND_NEW, BIG_UTIL_NEW, BIG_BSA_NEW, BIG_DMG_NEW, BIG_LIFE_NEW, BIG_COMMON_NEW, BIG_GPT_NEW] {
            assert!(m.sizes.iter().any(|(s, _)| s == p), "missing size {p}");
        }
        let m_mb: Made = stage(&mut rf, &none, &rst, &[MEG, BIG]).unwrap();
        assert!(m_mb.grown.is_empty(), "grown vanilla entries for meg/big: {:?}", m_mb.grown);
        assert!(m.sizes.iter().any(|(p, _)| p == &pk::actor_file(BIG)));
        assert!(m.sizes.iter().any(|(p, _)| p == &pk::perception_file(BIG)));
        assert!(m.sizes.iter().any(|(p, _)| p == &pk::pack_of(BIG)));
        for e in bes.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            assert!(audit(&a).is_empty(), "{BIG} {}: {:?}", e.name, audit(&a));
        }
    }
}
