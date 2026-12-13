use std::collections::{BTreeMap as Tree, BTreeSet as Set};

use crate::ainb::{audit, Ainb};
use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Flow, Kind, Val};
use crate::bool_exp::{self as bx, tok, OP_AND, OP_BOOL};
use crate::byml::{Byml, Node};
use crate::chest_slot::LIST;
use crate::difficulty::ambush::{actor, euler, fresh, link, list, vec3};
use crate::difficulty::enemy_bound::{Row, Verdict};
use crate::difficulty::enemy_presence::{flag, KEYS};
use crate::difficulty::enemy_shutters::souls_of;
use crate::difficulty::gates::{self, Gate};
use crate::enemy_rando::data as ed;
use crate::enemy_souls::souls::SOULS;
use crate::error::{Error as E, Res};
use crate::flags::hash_name;
use crate::flow_locations::dict_id;
use crate::msbt::{self, Msbt};
use crate::placement::hash_of;
use crate::progressive::ANALYZED_TABLE;
use crate::qol::{edit_zs, Have};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry as SarcEntry};
use crate::staging::{Out, BANC_DICT};
use crate::zs;

pub const TEMPLATE_LOGIC: &str = "Logic/SpiritTemple_Prefab_5299.logic.module.ainb";
pub const SEAL_LOGIC: &str = "Logic/Ootrr_SoulSeal_Check.logic.module.ainb";
pub const SEAL_MODULE: &str = "Logic/Module/Ootrr_SoulSeal_Check/Ootrr_SoulSeal_Check.logic.module.ain";
pub const CHECK_ID: &str = "CheckAttentionActor_8348";
pub const REQ_ID: &str = "EventRequestActor_7a32";
pub const TEMPLATE_FLOW: &str = "Field_TunnelTooSmall";
pub const EVENT_TABLE: &str = "RSDB/EventSetting.Product.111.rstbl.byml.zs";
pub const MSG_FILE: &str = "EventFlowMsg/AllSage.msbt";
pub const PREFIX: &str = "Ootrr_SoulSeal_";
pub const CHECK_PACK: &str = "Pack/Actor/CheckAttentionActor.pack.zs";
pub const SOUL_CHECK_PACK: &str = "Pack/Actor/CheckAttentionActor_Soul.pack.zs";
const SEED: &str = "ootrr enemy soul seals";
const BASE_CHECK_ACTOR: &str = "CheckAttentionActor";
const CHECK_ACTOR: &str = "CheckAttentionActor_Soul";
const REQ_ACTOR: &str = "EventRequestActor";
const CHECK_PARAM: &str = "Actor/CheckAttentionActor.engine__actor__ActorParam.bgyml";
const SOUL_CHECK_PARAM: &str = "Actor/CheckAttentionActor_Soul.engine__actor__ActorParam.bgyml";
const CHECK_SENDER: &str = "Component/AttentionSenderParam/CheckAttentionActor.game__component__AttentionSenderParam.bgyml";
const SOUL_CHECK_SENDER: &str = "Component/AttentionSenderParam/CheckAttentionActor_Soul.game__component__AttentionSenderParam.bgyml";
const CHECK_CLIENT: &str = "Attention/ClientParam/CheckAttentionActor_Check.game__attention__ClientParam.bgyml";
const SOUL_CHECK_CLIENT: &str = "Attention/ClientParam/CheckAttentionActor_Soul_Check.game__attention__ClientParam.bgyml";
const SOUL_CHECK_SENDER_REF: &str = "?Component/AttentionSenderParam/CheckAttentionActor_Soul.game__component__AttentionSenderParam.bgyml";
const SOUL_CHECK_CLIENT_REF: &str = "Work/Attention/ClientParam/CheckAttentionActor_Soul_Check.game__attention__ClientParam.gyml";

pub fn pack_peer(path: &str) -> Option<String> {
    (path == SOUL_CHECK_PACK).then(|| CHECK_PACK.to_string())
}

#[derive(Clone, Copy, Debug)]
pub struct ExitDoor {
    pub gate: &'static str,
    pub banc: &'static str,
    pub door_hash: u64,
    pub counter_kind: Option<&'static str>,
}

const fn door(gate: &'static str, banc: &'static str, door_hash: u64) -> ExitDoor {
    ExitDoor { gate, banc, door_hash, counter_kind: None }
}

const fn counter(gate: &'static str, banc: &'static str, door_hash: u64, kind: &'static str) -> ExitDoor {
    ExitDoor { gate, banc, door_hash, counter_kind: Some(kind) }
}

pub const EXIT_DOORS: &[ExitDoor] = &[
    door("DodongoCavern/DodongoCavern_Level_Room_16_Prefab_e9f3", "Banc/DodongoCavern/DodongoCavern_Static.bcett.byml.zs", 0x24b4e7f12fdc85b9),
    door("DodongoCavern/Gimmick_DodongoCavern_MiddleBoss01_2807", "Banc/DodongoCavern/DodongoCavern_Static.bcett.byml.zs", 0x82ac27fbbee32010),
    door("FireTemple/FireTemple_Level_Room_03_Prefab_df07", "Banc/FireTemple/FireTemple_Static.bcett.byml.zs", 0xca5e6b1da4e60c25),
    door("FireTemple/FireTemple_Level_Room_24_Prefab_44c0", "Banc/FireTemple/FireTemple_Static.bcett.byml.zs", 0x7b5387070c1558d9),
    door("GerudoTrainingGround/GerudoTrainingGround_Level_Room_01_Prefab_dd8b", "Banc/GerudoTrainingGround/GerudoTrainingGround_Static.bcett.byml.zs", 0x3d1cb27e222f718f),
    door("GerudoTrainingGround/GerudoTrainingGround_Level_Room_05_Prefab_0136", "Banc/GerudoTrainingGround/GerudoTrainingGround_Static.bcett.byml.zs", 0x275ae2e367ff11cb),
    door("GerudoTrainingGround/GerudoTrainingGround_Level_Room_07_Prefab_13f4", "Banc/GerudoTrainingGround/GerudoTrainingGround_Static.bcett.byml.zs", 0x81a1d9ffbda3f27c),
    door("Graveyard_Child/RoyalFamilyTomb_Common_eea8", "Banc/Graveyard/Graveyard_Child_Static.bcett.byml.zs", 0x1bdd9050f374513c),
    door("Graveyard_Adult/RoyalFamilyTomb_Common_eea8", "Banc/Graveyard/Graveyard_Adult_Static.bcett.byml.zs", 0x1bdd9050f374513c),
    counter("IceCavern/IceCavern_Level_Room_01_Prefab_38f7", "Banc/IceCavern/IceCavern_Static.bcett.byml.zs", 0xc151edf5986cb613, "Obj_EnemyCounter_A_06"),
    door("InsideGanonCastle/InsideGanonCastle_Level_Room_12_Prefab_6f15", "Banc/InsideGanonCastle/InsideGanonCastle_Static.bcett.byml.zs", 0xf033c5914840b411),
    door("InsideGanonCastle/InsideGanonCastle_Level_Room_20_Prefab_d2ed", "Banc/InsideGanonCastle/InsideGanonCastle_Static.bcett.byml.zs", 0x5a8782c0c36fbe3f),
    door("InsideGanonCastle/InsideGanonCastle_Level_Room_22_Prefab_f5f8", "Banc/InsideGanonCastle/InsideGanonCastle_Static.bcett.byml.zs", 0x08bb8c87d69a8e72),
    door("InsideGanonCastle/InsideGanonCastle_Level_Room_24_Prefab_6066", "Banc/InsideGanonCastle/InsideGanonCastle_Static.bcett.byml.zs", 0x07c0b9a5cf27e735),
    counter("SacredForestMeadow_Child/Gimmick_DefeatEnemy_Open_03_c235", "Banc/SacredForestMeadow/SacredForestMeadow_Child_Static.bcett.byml.zs", 0x387acb0477ac9bfc, "Obj_EnemyCounter_A_08"),
    counter("ShadowTemple/ShadowTemple_Level_Room_B3FB4F_F_Prefab_6cf3", "Banc/ShadowTemple/ShadowTemple_Static.bcett.byml.zs", 0x926f5664820ffa4f, "Obj_EnemyCounter_A_01"),
    door("ShadowTemple/ShadowTemple_Level_Room_B3FB4F_H_Prefab_2671", "Banc/ShadowTemple/ShadowTemple_Static.bcett.byml.zs", 0xaa0bbd8292e4a414),
    door("SpiritTemple/SpiritTemple_Level_Room_02_Prefab_7258", "Banc/SpiritTemple/SpiritTemple_Static.bcett.byml.zs", 0xc25dbbf3c9610e75),
    door("SpiritTemple/SpiritTemple_Level_Room_12_Prefab_036c", "Banc/SpiritTemple/SpiritTemple_Static.bcett.byml.zs", 0x0ea74ac11d2228b2),
    door("SpiritTemple/SpiritTemple_Level_Room_22_01_Prefab_7277", "Banc/SpiritTemple/SpiritTemple_Static.bcett.byml.zs", 0x3d42a4f286bc8590),
    door("SpiritTemple/SpiritTemple_Level_Room_25_Prefab_1804", "Banc/SpiritTemple/SpiritTemple_Static.bcett.byml.zs", 0x0d296c61afbe0299),
    door("SpiritTemple/SpiritTemple_Level_Room_33_Prefab_b8ec", "Banc/SpiritTemple/SpiritTemple_Static.bcett.byml.zs", 0x68d180a86175b46b),
    door("WaterTemple/WaterTemple_Level_Room_22_Prefab_84cd", "Banc/WaterTemple/WaterTemple_Static.bcett.byml.zs", 0x0bc8590b77cbd3bd),
];

fn shown_of(soul: &str) -> String {
    let raw: String = SOULS.iter().find(|s| s.name == soul).map(|s| s.shown()).unwrap_or_else(|| soul.replace('_', " "));
    raw.strip_suffix(" Soul").unwrap_or(&raw).to_string()
}

fn article(word: &str) -> &'static str {
    match word.chars().next() {
        Some('A' | 'E' | 'I' | 'O' | 'U' | 'a' | 'e' | 'i' | 'o' | 'u') => "an",
        _ => "a",
    }
}

pub fn seal_text(souls: &[String]) -> String {
    let parts: Vec<String> = souls
        .iter()
        .map(|s| {
            if let Some(b) = crate::enemy_souls::souls::of_suffix(s) {
                if b.tag.starts_with('R') {
                    return b.name.to_string();
                }
            }
            let n: String = shown_of(s);
            format!("{} {n}", article(&n))
        })
        .collect();
    match parts.as_slice() {
        [] => String::new(),
        [one] => format!("The path is sealed by the soul of {one}."),
        [a, b] => format!("The path is sealed by the souls of {a} and {b}."),
        many => {
            let last: &str = many.last().map(String::as_str).unwrap_or("");
            let head: String = many[..many.len() - 1].join(", ");
            format!("The path is sealed by the souls of {head}, and {last}.")
        }
    }
}

pub fn seal_key(souls: &[String]) -> String {
    let joined: String = souls.join("_");
    let h: u32 = hash_name(&joined);
    format!("{h:08x}")
}

fn neg_presence(name: &str) -> Node {
    Node::Map(vec![
        (KEYS[0].to_string(), Node::Str(name.to_string())),
        (KEYS[1].to_string(), Node::Bool(true)),
        (KEYS[2].to_string(), Node::Bool(true)),
    ])
}

fn all_souls_formula(souls: &[String]) -> Vec<Node> {
    let mut v: Vec<Node> = Vec::new();
    for (i, s) in souls.iter().enumerate() {
        let f: String = flag(s);
        v.push(tok(OP_BOOL, Some(u64::from(hash_name(&f)))));
        if i > 0 {
            v.push(tok(OP_AND, None));
        }
    }
    v
}

fn clone_byml_entry(es: &[SarcEntry], src: &str, f: impl FnOnce(&mut Node) -> Res<()>) -> Res<Vec<u8>> {
    let e: &SarcEntry = es.iter().find(|e| e.name == src).ok_or_else(|| E::Msg(format!("enemy seals: {CHECK_ACTOR} source lacks {src}")))?;
    let mut y: Byml = Byml::parse(&e.data)?;
    f(&mut y.root)?;
    y.write()
}

fn patch_check_client(root: &mut Node) -> Res<()> {
    let list: &mut Vec<Node> = root.get_mut("CheckList").and_then(Node::as_arr_mut).ok_or(E::Format("enemy seals: ClientParam lacks CheckList"))?;
    for entry in list {
        if let Some(ang) = entry.get_mut("CheckTypeAngle").and_then(|n| n.get_mut("Angle"))
            && matches!(ang, Node::F32(v) if *v > 0.0)
        {
            *ang = Node::F32(120.0);
        }
        if let Some(fan) = entry.get_mut("CheckTypeAreaFan")
            && matches!(fan.get("AttentionFanRadius"), Some(Node::F32(v)) if *v > 0.0)
        {
            fan.set("AttentionFanAngle", Node::F32(180.0));
            fan.set("AttentionFanBottom", Node::F32(2.0));
            fan.set("AttentionFanTop", Node::F32(2.5));
            fan.set("AttentionFanRadius", Node::F32(3.0));
            fan.set("IsAreaExpandFromPlayer", Node::Bool(true));
        }
        if let Some(rad) = entry.get_mut("CheckTypeAreaSphere").and_then(|n| n.get_mut("AttentionRadius"))
            && matches!(rad, Node::F32(v) if *v > 0.0)
        {
            *rad = Node::F32(4.0);
        }
    }
    Ok(())
}

fn stage_check_pack(rf: &mut Romfs, have: Have) -> Res<Vec<Out>> {
    if rf.has(SOUL_CHECK_PACK)? {
        return Err(E::Msg(format!("enemy seals: the game already ships {CHECK_ACTOR}")));
    }
    let (raw, dict): (Vec<u8>, Option<u32>) = gates::read_zs(rf, have, CHECK_PACK)?;
    let mut es: Vec<SarcEntry> = sarc::parse(&raw)?;
    if es.iter().any(|e| matches!(e.name.as_str(), SOUL_CHECK_PARAM | SOUL_CHECK_SENDER | SOUL_CHECK_CLIENT)) {
        return Err(E::Msg(format!("enemy seals: {BASE_CHECK_ACTOR} pack already holds {CHECK_ACTOR} files")));
    }
    let param_data: Vec<u8> = clone_byml_entry(&es, CHECK_PARAM, |root| {
        let comps: &mut Node = root.get_mut("Components").ok_or(E::Format("enemy seals: ActorParam lacks Components"))?;
        comps.set("AttentionSenderRef", Node::Str(SOUL_CHECK_SENDER_REF.to_string()));
        Ok(())
    })?;
    let sender_data: Vec<u8> = clone_byml_entry(&es, CHECK_SENDER, |root| {
        root.set("ClientList", Node::Arr(vec![Node::Str(SOUL_CHECK_CLIENT_REF.to_string())]));
        Ok(())
    })?;
    let client_data: Vec<u8> = clone_byml_entry(&es, CHECK_CLIENT, patch_check_client)?;
    es.retain(|e| !matches!(e.name.as_str(), CHECK_PARAM | CHECK_SENDER | CHECK_CLIENT));
    es.push(SarcEntry { name: SOUL_CHECK_PARAM.to_string(), data: param_data });
    es.push(SarcEntry { name: SOUL_CHECK_SENDER.to_string(), data: sender_data });
    es.push(SarcEntry { name: SOUL_CHECK_CLIENT.to_string(), data: client_data });
    let new_raw: Vec<u8> = sarc::write(&es)?;
    let mut outs: Vec<Out> = vec![Out { path: SOUL_CHECK_PACK.to_string(), old: 0, new: new_raw.len(), z: zs::compress_raw(&new_raw, dict)? }];
    outs.extend(gates::clone_actor_rsdb(rf, have, BASE_CHECK_ACTOR, CHECK_ACTOR, raw.len(), new_raw.len())?);
    Ok(outs)
}

fn build_logic(rf: &mut Romfs, have: Have) -> Res<Out> {
    let raw: Vec<u8> = match have(TEMPLATE_LOGIC) {
        Some(b) => b,
        None => rf.read(TEMPLATE_LOGIC)?,
    };
    let a: Ainb = Ainb::parse(&raw)?;
    for id in [CHECK_ID, REQ_ID] {
        let count: usize = (0..a.els.len()).filter(|&i| a.prop_str(i, "InstanceName") == Some(id)).count();
        if count != 1 {
            return Err(E::Msg(format!("enemy seals: {TEMPLATE_LOGIC} has {count} {id} elements")));
        }
    }
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("enemy seals: {SEAL_LOGIC} failed audit: {}", bad.join(", "))));
    }
    let z: Vec<u8> = a.write()?;
    Ok(Out { path: SEAL_LOGIC.to_string(), old: 0, new: z.len(), z })
}

fn build_flow(base: &Bf, event_name: &str, dict: Option<u32>) -> Res<(Vec<u8>, usize)> {
    let mut bf: Bf = base.clone();
    bf.name = event_name.to_string();
    let f: &mut Flow = bf.flows.first_mut().ok_or(E::Format("enemy seals: template flow is empty"))?;
    f.name = event_name.to_string();
    let part_idx: Option<usize> = f
        .events
        .iter()
        .position(|e| matches!(&e.kind, Kind::Action { actor, act, .. } if f.actors.get(usize::from(*actor)).is_some_and(|a| a.name == "Player_Event" && a.actions.get(usize::from(*act)).is_some_and(|x| x == "EventTriggerParticipateEvent"))));
    let speak_idx: usize = f
        .events
        .iter()
        .position(|e| matches!(&e.kind, Kind::Action { actor, act, .. } if f.actors.get(usize::from(*actor)).is_some_and(|a| a.name == "Npc_Navi" && a.actions.get(usize::from(*act)).is_some_and(|x| x == "EventTriggerBecomeSpeaker"))))
        .ok_or(E::Format("enemy seals: template flow lacks Npc_Navi.EventTriggerBecomeSpeaker"))?;
    let cam_idx: Option<usize> = f
        .events
        .iter()
        .position(|e| matches!(&e.kind, Kind::Action { actor, act, .. } if f.actors.get(usize::from(*actor)).is_some_and(|a| a.name == "EventCamera" && a.actions.get(usize::from(*act)).is_some_and(|x| x == "EventSendEventTalkMessageToPlayerCamera"))));
    let talk_idx: usize = f
        .events
        .iter()
        .position(|e| matches!(&e.kind, Kind::Action { actor, act, .. } if f.actors.get(usize::from(*actor)).is_some_and(|a| a.name == "Npc_Navi" && a.actions.get(usize::from(*act)).is_some_and(|x| x == "EventTalk"))))
        .ok_or(E::Format("enemy seals: template flow lacks Npc_Navi.EventTalk"))?;
    let speak_u16: u16 = u16::try_from(speak_idx).map_err(|_| E::Format("enemy seals: speak event index overflow"))?;
    let talk_u16: u16 = u16::try_from(talk_idx).map_err(|_| E::Format("enemy seals: talk event index overflow"))?;
    let after_speak: u16 = match cam_idx {
        Some(ci) => {
            if let Kind::Action { next, .. } = &mut f.events[ci].kind {
                *next = talk_u16;
            }
            u16::try_from(ci).map_err(|_| E::Format("enemy seals: camera event index overflow"))?
        }
        None => talk_u16,
    };
    if let Kind::Action { next, .. } = &mut f.events[speak_idx].kind {
        *next = after_speak;
    }
    if let Kind::Action { next, params, .. } = &mut f.events[talk_idx].kind {
        *next = NONE;
        if let Some(c) = params.as_mut() {
            let msg_id: String = format!("EventFlowMsg/AllSage:{event_name}");
            let mut set_done: bool = false;
            for (k, v) in &mut c.items {
                if k == "MessageId" {
                    *v = Val::Str(msg_id.clone());
                    set_done = true;
                }
            }
            if !set_done {
                return Err(E::Format("enemy seals: template EventTalk has no MessageId"));
            }
        }
    }
    let first: u16 = match part_idx {
        Some(pi) => {
            if let Kind::Action { next, .. } = &mut f.events[pi].kind {
                *next = speak_u16;
            }
            u16::try_from(pi).map_err(|_| E::Format("enemy seals: participate event index overflow"))?
        }
        None => speak_u16,
    };
    let entry: &mut crate::bfevfl::Entry = f.entries.first_mut().ok_or(E::Format("enemy seals: template flow has no entry"))?;
    entry.main = first;
    let bad: Vec<String> = crate::dungeon_credit::sound(f);
    if !bad.is_empty() {
        return Err(E::Msg(format!("enemy seals: {event_name} flow broken: {}", bad.join(", "))));
    }
    let raw: Vec<u8> = bf.write()?;
    let n: usize = raw.len();
    Ok((zs::compress_raw(&raw, dict)?, n))
}

fn add_event_rows(raw: &[u8], names: &Set<String>) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let arr: &mut Vec<Node> = y.root.as_arr_mut().ok_or(E::Format("enemy seals: EventSetting root is not an array"))?;
    let tpl: Node = arr
        .iter()
        .find(|r| r.get("__RowId").and_then(Node::as_str) == Some(TEMPLATE_FLOW))
        .cloned()
        .ok_or(E::Format("enemy seals: EventSetting lacks Field_TunnelTooSmall"))?;
    for name in names {
        if arr.iter().any(|r| r.get("__RowId").and_then(Node::as_str) == Some(name.as_str())) {
            continue;
        }
        let mut r: Node = tpl.clone();
        r.set("__RowId", Node::Str(name.clone()));
        r.set("FlowchartFileName", Node::Str(format!("Work/Event/EventFlow/{name}.evfc")));
        r.set("EntryPointName", Node::Str("EntryPoint0".to_string()));
        let at: usize = arr.partition_point(|x| x.get("__RowId").and_then(Node::as_str).unwrap_or("") < name.as_str());
        arr.insert(at, r);
    }
    y.write()
}

fn add_analyzed_rows(raw: &[u8], names: &Set<String>) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let arr: &mut Vec<Node> = y.root.as_arr_mut().ok_or(E::Format("enemy seals: AnalyzedEventInfo root is not an array"))?;
    let tpl: Node = arr
        .iter()
        .find(|r| r.get("__RowId").and_then(Node::as_str) == Some(TEMPLATE_FLOW))
        .cloned()
        .ok_or(E::Format("enemy seals: AnalyzedEventInfo lacks Field_TunnelTooSmall"))?;
    for name in names {
        if arr.iter().any(|r| r.get("__RowId").and_then(Node::as_str) == Some(name.as_str())) {
            continue;
        }
        let mut r: Node = tpl.clone();
        r.set("__RowId", Node::Str(name.clone()));
        let at: usize = arr.partition_point(|x| x.get("__RowId").and_then(Node::as_str).unwrap_or("") < name.as_str());
        arr.insert(at, r);
    }
    y.write()
}

fn add_msbt_lines(raw: &[u8], texts: &Tree<String, String>) -> Res<Vec<u8>> {
    let mut es: Vec<SarcEntry> = sarc::parse(raw)?;
    let entry: &SarcEntry = sarc::get(&es, MSG_FILE).ok_or(E::Format("enemy seals: language archive lacks AllSage.msbt"))?;
    let mut m: Msbt = msbt::parse(&entry.data)?;
    for (label, text) in texts {
        m.put_markup(label, text)?;
    }
    sarc::set(&mut es, MSG_FILE, m.write()?);
    sarc::write(&es)
}

fn source(rf: &mut Romfs, have: Have, p: &str) -> Res<Vec<u8>> {
    match have(p) {
        Some(b) => Ok(b),
        None => rf.read(p),
    }
}

fn find_banc(rf: &mut Romfs, have: Have, short_path: &str) -> Option<String> {
    if source(rf, have, short_path).is_ok() {
        return Some(short_path.to_string());
    }
    let file: &str = short_path.rsplit('/').next()?;
    for dir in ["Banc/MainField", "Banc/LargeDungeon", "Banc/SmallDungeon", "Banc/Dungeon"] {
        let p: String = format!("{dir}/{file}");
        if source(rf, have, &p).is_ok() {
            return Some(p);
        }
    }
    None
}

fn door_prompt_pos(door_pos: [f32; 3], target: [f32; 3], offset: f32) -> ([f32; 3], f32) {
    let dx: f32 = target[0] - door_pos[0];
    let dz: f32 = target[2] - door_pos[2];
    let len: f32 = dx.hypot(dz);
    if len < 1e-3 {
        return ([door_pos[0], door_pos[1], door_pos[2]], 0.0);
    }
    ([door_pos[0] + dx / len * offset, door_pos[1], door_pos[2] + dz / len * offset], dx.atan2(dz))
}

fn enemy_centroid(d: &ed::Data, gate: &str) -> Option<[f32; 3]> {
    let g: &ed::Gate = d.gates.get(gate)?;
    let mut sum: [f32; 3] = [0.0; 3];
    let mut n: f32 = 0.0;
    for w in &g.watches {
        if let Some(p) = d.placement(&w.placement) {
            sum[0] += p.pos[0] as f32;
            sum[1] += p.pos[1] as f32;
            sum[2] += p.pos[2] as f32;
            n += 1.0;
        }
    }
    if n > 0.0 { Some([sum[0] / n, sum[1] / n, sum[2] / n]) } else { None }
}

struct Prompt {
    seed_id: String,
    pos: [f32; 3],
    yaw: f32,
    souls: Vec<String>,
}

fn gate_souls(d: &ed::Data, rows: &[Row], g: &Gate, mode: crate::enemy_souls::Mode) -> Vec<String> {
    let gid: String = format!("extra/gate_{:02}", g.id);
    let traced: bool = d.gates.get(&gid).is_some_and(|x| x.is_gate && x.opens.as_ref().is_some_and(|o| !(o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty())));
    if !traced {
        return Vec::new();
    }
    let by_id: std::collections::HashMap<&str, &str> = rows
        .iter()
        .filter_map(|r| match &r.verdict {
            Verdict::Bound(s) => Some((r.id.as_str(), s.as_str())),
            Verdict::Unbound(_) => None,
        })
        .collect();
    let mut out: Set<String> = Set::new();
    let mut j: usize = 0;
    while let Some(s) = by_id.get(format!("extra/gate/{:02}/{j}", g.id).as_str()) {
        out.insert((*s).to_string());
        j += 1;
    }
    if out.is_empty() {
        for s in souls_of(d, rows, &gid) {
            out.insert(s);
        }
    }
    if out.is_empty() {
        if let Some(gate) = d.gates.get(&gid) {
            for id in crate::slice::enemy_rules::watched(d, gate) {
                if let Some(s) = by_id.get(id.as_str()) {
                    out.insert((*s).to_string());
                }
            }
        }
    }
    if out.is_empty() {
        for kind in [g.new_kind, g.more_kind].into_iter().filter(|k| !k.is_empty()) {
            if let Some(k) = d.kind(kind).filter(|k| !k.soul_exempt) {
                if mode.regional() {
                    if let Some(s) = crate::enemy_souls::souls::region_for_map(g.map).and_then(|b| b.flag.strip_prefix(crate::enemy_souls::souls::FLAG_PREFIX)) {
                        out.insert(s.to_string());
                    }
                } else if let Some(s) = &k.soul {
                    out.insert(s.clone());
                }
            }
        }
    }
    out.into_iter().collect()
}

pub fn stage(rf: &mut Romfs, have: Have, d: &ed::Data, rows: &[Row], active_gates: &[Gate]) -> Res<(Vec<Out>, usize)> {
    stage_mode(rf, have, d, rows, active_gates, crate::enemy_souls::Mode::Enemies)
}

pub fn stage_mode(rf: &mut Romfs, have: Have, d: &ed::Data, rows: &[Row], active_gates: &[Gate], mode: crate::enemy_souls::Mode) -> Res<(Vec<Out>, usize)> {
    let mut by_banc: Tree<String, Vec<Prompt>> = Tree::new();
    for g in active_gates {
        let souls: Vec<String> = gate_souls(d, rows, g, mode);
        if souls.is_empty() {
            continue;
        }
        let path: String = gates::file(g, "Static");
        let m: [f32; 3] = gates::mid(g);
        let (pos, yaw): ([f32; 3], f32) = door_prompt_pos(m, g.spot, 0.8);
        by_banc.entry(path).or_default().push(Prompt { seed_id: format!("gate_{:02}", g.id), pos, yaw, souls });
    }
    let mut door_prompts: Tree<String, Vec<(&ExitDoor, Vec<String>)>> = Tree::new();
    for edoor in EXIT_DOORS {
        let souls: Vec<String> = souls_of(d, rows, edoor.gate);
        if souls.is_empty() {
            continue;
        }
        let Some(banc) = find_banc(rf, have, edoor.banc) else {
            continue;
        };
        door_prompts.entry(banc).or_default().push((edoor, souls));
    }
    let mut outs: Vec<Out> = Vec::new();
    let mut exps: Tree<String, Vec<Node>> = Tree::new();
    let mut texts: Tree<String, String> = Tree::new();
    let mut flow_names: Set<String> = Set::new();
    let mut need_barriers: Set<&'static str> = Set::new();
    let mut placed: usize = 0;

    let all_bancs: Set<String> = by_banc.keys().chain(door_prompts.keys()).cloned().collect();
    for banc in all_bancs {
        let zs_b: Vec<u8> = source(rf, have, &banc)?;
        let dict: u32 = dict_id(&zs_b).unwrap_or(BANC_DICT);
        let raw_b: Vec<u8> = rf.zs.decompress(&zs_b)?;
        let mut y: Byml = Byml::parse(&raw_b)?;
        let mut prompts: Vec<Prompt> = by_banc.remove(&banc).unwrap_or_default();
        if let Some(dlist) = door_prompts.remove(&banc) {
            for (edoor, souls) in dlist {
                let dpos: Option<[f32; 3]> = {
                    let actors: &mut [Node] = list(&mut y, "Actors")?.as_mut_slice();
                    let found: Option<&mut Node> = actors.iter_mut().find(|a| hash_of(a) == Some(edoor.door_hash));
                    match (found, edoor.counter_kind) {
                        (None, Some(base)) => return Err(E::Msg(format!("enemy seals: {banc} lacks counter {:016x} ({base})", edoor.door_hash))),
                        (None, None) => None,
                        (Some(da), Some(base)) => {
                            let cur: Option<&str> = da.get("Gyaml").and_then(Node::as_str);
                            if cur != Some(base) {
                                return Err(E::Msg(format!("enemy seals: {banc} {:016x} has {cur:?} instead of {base}", edoor.door_hash)));
                            }
                            let p: [f32; 3] = vec3(da, "Translate").unwrap_or([0.0; 3]);
                            let sb: &gates::SoulBarrier = gates::soul_barrier_of(base).ok_or_else(|| E::Msg(format!("enemy seals: unsupported counter kind {base}")))?;
                            da.set("Gyaml", Node::Str(sb.name.to_string()));
                            need_barriers.insert(sb.base);
                            Some(p)
                        }
                        (Some(da), None) => Some(vec3(da, "Translate").unwrap_or([0.0; 3])),
                    }
                };
                if let Some(dpos) = dpos {
                    let target: [f32; 3] = enemy_centroid(d, edoor.gate).unwrap_or(dpos);
                    let (pos, yaw): ([f32; 3], f32) = door_prompt_pos(dpos, target, 1.5);
                    prompts.push(Prompt { seed_id: format!("door_{:016x}", edoor.door_hash), pos, yaw, souls });
                }
            }
        }
        if prompts.is_empty() {
            continue;
        }
        let raws: [&[u8]; 1] = [&raw_b];
        let mut used: Vec<u64> = y.root.get("Actors").and_then(Node::as_arr).map(|a| a.iter().filter_map(hash_of).collect()).unwrap_or_default();
        for p in prompts {
            let key: String = seal_key(&p.souls);
            let ev_name: String = format!("{PREFIX}{key}");
            texts.entry(ev_name.clone()).or_insert_with(|| seal_text(&p.souls));
            flow_names.insert(ev_name.clone());
            let pres_flag: String = if p.souls.len() == 1 {
                flag(&p.souls[0])
            } else {
                let exp: String = format!("{PREFIX}{key}_All");
                exps.entry(exp.clone()).or_insert_with(|| all_souls_formula(&p.souls));
                exp
            };
            let mut h_chk: u64 = fresh(&raws, &format!("{SEED} {banc} {} chk", p.seed_id));
            while used.contains(&h_chk) {
                h_chk = h_chk.wrapping_add(1);
            }
            used.push(h_chk);
            let mut h_req: u64 = fresh(&raws, &format!("{SEED} {banc} {} req", p.seed_id));
            while used.contains(&h_req) {
                h_req = h_req.wrapping_add(1);
            }
            used.push(h_req);
            let mut chk: Node = actor(CHECK_ACTOR, h_chk, p.pos, euler(0.0, p.yaw));
            chk.set("Presence", neg_presence(&pres_flag));
            let mut req: Node = actor(REQ_ACTOR, h_req, p.pos, euler(0.0, p.yaw));
            req.set("Dynamic", Node::Map(vec![("RequestEventName".to_string(), Node::Str(ev_name))]));
            list(&mut y, "Actors")?.push(chk);
            list(&mut y, "Actors")?.push(req);
            for gname in ["SimultaneousGroups", "FarDeleteGroups"] {
                if y.root.get(gname).is_some() {
                    list(&mut y, gname)?.push(Node::Arr(vec![Node::U64(h_chk), Node::U64(h_req)]));
                }
            }
            let grp_h: u64 = fresh(&raws, &format!("{SEED} {banc} {} grp", p.seed_id));
            let mut grp: Node = Node::Map(Vec::new());
            grp.set("Hash", Node::U64(grp_h));
            grp.set("Logic", Node::Str(SEAL_MODULE.to_string()));
            grp.set("References", Node::Arr(vec![link(CHECK_ID, h_chk), link(REQ_ID, h_req)]));
            let gs: &mut Vec<Node> = list(&mut y, "AiGroups")?;
            let at: usize = gs.iter().position(|x| hash_of(x).is_some_and(|v| v > grp_h)).unwrap_or(gs.len());
            gs.insert(at, grp);
            placed += 1;
        }
        let bs: Vec<u8> = y.write()?;
        outs.push(Out { path: banc, old: raw_b.len(), new: bs.len(), z: zs::compress_raw(&bs, Some(dict))? });
    }
    if placed == 0 {
        return Ok((Vec::new(), 0));
    }
    outs.extend(stage_check_pack(rf, have)?);
    if !need_barriers.is_empty() {
        let bases: Vec<&str> = need_barriers.into_iter().collect();
        let barrier_outs: Vec<Out> = {
            let seen = |p: &str| -> Option<Vec<u8>> { outs.iter().rev().find(|o| o.path == p).map(|o| o.z.clone()).or_else(|| have(p)) };
            gates::stage_soul_barriers(rf, &seen, &bases)?
        };
        crate::difficulty::merge(&mut outs, barrier_outs);
    }
    outs.push(build_logic(rf, have)?);
    let tpl_path: String = format!("Event/EventFlow/{TEMPLATE_FLOW}.bfevfl.zs");
    let tpl_zs: Vec<u8> = source(rf, have, &tpl_path)?;
    let tpl_dict: Option<u32> = dict_id(&tpl_zs);
    let tpl_raw: Vec<u8> = rf.zs.decompress(&tpl_zs)?;
    let tpl_bf: Bf = Bf::parse(&tpl_raw)?;
    for name in &flow_names {
        let (z, new_len): (Vec<u8>, usize) = build_flow(&tpl_bf, name, tpl_dict)?;
        outs.push(Out { path: format!("Event/EventFlow/{name}.bfevfl.zs"), old: 0, new: new_len, z });
    }
    outs.push(edit_zs(rf, have, EVENT_TABLE, |raw| add_event_rows(raw, &flow_names))?);
    outs.push(edit_zs(rf, have, ANALYZED_TABLE, |raw| add_analyzed_rows(raw, &flow_names))?);
    for l in crate::hints::languages(rf)? {
        outs.push(edit_zs(rf, have, &l, |raw| add_msbt_lines(raw, &texts))?);
    }
    if !exps.is_empty() {
        let zs_l: Vec<u8> = source(rf, have, LIST)?;
        let raw_l: Vec<u8> = rf.zs.decompress(&zs_l)?;
        let mut ly: Byml = Byml::parse(&raw_l)?;
        let pairs: Vec<(String, Vec<Node>)> = exps.into_iter().collect();
        bx::add(&mut ly, &pairs, "enemy seals")?;
        let bs: Vec<u8> = ly.write()?;
        outs.push(Out { path: LIST.to_string(), old: raw_l.len(), new: bs.len(), z: zs::compress_raw(&bs, dict_id(&zs_l))? });
    }
    Ok((outs, placed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::difficulty::enemy_bound;

    #[test]
    fn seal_text_uses_correct_articles_and_grammar() {
        assert_eq!(seal_text(&["Stalfos".to_string()]), "The path is sealed by the soul of a Stalfos.");
        assert_eq!(seal_text(&["Iron_Knuckle".to_string()]), "The path is sealed by the soul of an Iron Knuckle.");
        assert_eq!(seal_text(&["Anubis".to_string()]), "The path is sealed by the soul of an Anubis.");
        assert_eq!(
            seal_text(&["Beamos".to_string(), "Dinolfos".to_string()]),
            "The path is sealed by the souls of a Beamos and a Dinolfos."
        );
        assert_eq!(
            seal_text(&["Armos".to_string(), "Beamos".to_string(), "Stalfos".to_string()]),
            "The path is sealed by the souls of an Armos, a Beamos, and a Stalfos."
        );
        assert_eq!(seal_text(&["Region_HField".to_string()]), "The path is sealed by the soul of Hyrule Field.");
    }

    #[test]
    fn gate_souls_respects_regional_mode_on_swapped_fallback_and_skips_exempt() {
        let d: &ed::Data = ed::data().unwrap();
        let mut g20: Gate = *gates::all().iter().find(|g| g.id == 20).unwrap();
        g20.new_kind = "Enemy_Stalfos";
        assert_eq!(gate_souls(d, &[], &g20, crate::enemy_souls::Mode::Enemies), vec!["Stalfos".to_string()]);
        assert_eq!(gate_souls(d, &[], &g20, crate::enemy_souls::Mode::Regional), vec!["Region_HField".to_string()]);
        g20.new_kind = "Enemy_DekuScrub";
        assert!(gate_souls(d, &[], &g20, crate::enemy_souls::Mode::Regional).is_empty());
    }

    fn dump() -> Option<std::path::PathBuf> {
        let w: String = std::env::var("OOTRR_TESTS").ok()?;
        if !w.split(',').any(|x| matches!(x.trim(), "difficulty" | "all")) {
            return None;
        }
        std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from)
    }

    #[test]
    fn door_prompt_pos_keeps_ground_y_and_faces_target() {
        let (pos, yaw): ([f32; 3], f32) = door_prompt_pos([10.0, 150.0, 184.0], [10.0, 150.0, 168.0], 0.8);
        assert!((pos[0] - 10.0).abs() < 1e-4);
        assert!((pos[1] - 150.0).abs() < 1e-4);
        assert!((pos[2] - 183.2).abs() < 1e-4);
        assert!((yaw - std::f32::consts::PI).abs() < 1e-4);
        let (_, yaw_east): ([f32; 3], f32) = door_prompt_pos([0.0, 100.0, 0.0], [5.0, 100.0, 0.0], 1.0);
        assert!((yaw_east - std::f32::consts::FRAC_PI_2).abs() < 1e-4);
    }

    #[test]
    fn sealed_path_prompts_stage_cleanly_against_romfs() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_TESTS=difficulty and OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let d: &ed::Data = ed::data().unwrap();
        let rows: Vec<Row> = enemy_bound::bound(d, true, &[], &[]);
        let g20: Gate = *gates::all().iter().find(|g| g.id == 20).unwrap();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let (outs, placed): (Vec<Out>, usize) = stage(&mut rf, &none, d, &rows, &[g20]).unwrap();
        assert!(placed >= 15, "placed={placed}");
        assert!(outs.iter().any(|o| o.path == SEAL_LOGIC));
        assert!(outs.iter().any(|o| o.path == SOUL_CHECK_PACK));
        assert!(outs.iter().any(|o| o.path == EVENT_TABLE));
        let flow_out: &Out = outs.iter().find(|o| o.path.starts_with("Event/EventFlow/Ootrr_SoulSeal_")).unwrap();
        let raw_flow: Vec<u8> = rf.zs.decompress(&flow_out.z).unwrap();
        let bf: Bf = Bf::parse(&raw_flow).unwrap();
        let f: &Flow = bf.flows.first().unwrap();
        let main: usize = usize::from(f.entries.first().unwrap().main);
        let Kind::Action { actor: a0, act: c0, next: n0, .. } = &f.events[main].kind else { panic!() };
        assert_eq!(f.actors[usize::from(*a0)].actions[usize::from(*c0)], "EventTriggerParticipateEvent");
        let Kind::Action { actor: a1, act: c1, next: n1, .. } = &f.events[usize::from(*n0)].kind else { panic!() };
        assert_eq!(f.actors[usize::from(*a1)].actions[usize::from(*c1)], "EventTriggerBecomeSpeaker");
        let Kind::Action { actor: a2, act: c2, next: n2, .. } = &f.events[usize::from(*n1)].kind else { panic!() };
        assert_eq!(f.actors[usize::from(*a2)].actions[usize::from(*c2)], "EventSendEventTalkMessageToPlayerCamera");
        let Kind::Action { actor: a3, act: c3, next: n3, .. } = &f.events[usize::from(*n2)].kind else { panic!() };
        assert_eq!(f.actors[usize::from(*a3)].actions[usize::from(*c3)], "EventTalk");
        assert_eq!(*n3, NONE);
        let check_pack: &Out = outs.iter().find(|o| o.path == SOUL_CHECK_PACK).unwrap();
        let mut table: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        assert!(crate::staging::grow_out(&mut rf, &mut table, check_pack).unwrap() >= 3);
        assert!(table.get(SOUL_CHECK_PACK).is_some());
        assert!(table.get(SOUL_CHECK_PARAM).is_some());
        assert!(table.get(SOUL_CHECK_SENDER).is_some());
        assert!(table.get(SOUL_CHECK_CLIENT).is_some());
    }

    #[test]
    fn vanilla_counter_barriers_convert_to_soul_barriers_and_place_seals_in_both_modes() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_TESTS=difficulty and OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let d: &ed::Data = ed::data().unwrap();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let cases: [(&str, u64, &str, &str, &str, &str); 3] = [
            ("Banc/SacredForestMeadow/SacredForestMeadow_Child_Static.bcett.byml.zs", 0x387acb0477ac9bfc, "Obj_EnemyCounter_Soul", "Ootrr_EnemySoul_Wolfos", "Ootrr_EnemySoul_Region_SFM", "Pack/Actor/Obj_EnemyCounter_Soul.pack.zs"),
            ("Banc/IceCavern/IceCavern_Static.bcett.byml.zs", 0xc151edf5986cb613, "Obj_EnemyCounter_Soul_06", "Ootrr_EnemySoul_Freezard", "Ootrr_EnemySoul_Region_Ice", "Pack/Actor/Obj_EnemyCounter_Soul_06.pack.zs"),
            ("Banc/ShadowTemple/ShadowTemple_Static.bcett.byml.zs", 0x926f5664820ffa4f, "Obj_EnemyCounter_Soul_01", "Ootrr_EnemySoul_Keese", "Ootrr_EnemySoul_Region_Shadow", "Pack/Actor/Obj_EnemyCounter_Soul_01.pack.zs"),
        ];
        for mode in [crate::enemy_souls::Mode::Enemies, crate::enemy_souls::Mode::Regional] {
            let rows: Vec<Row> = enemy_bound::bound_mode(d, mode, &[], &[]);
            let (outs, _): (Vec<Out>, usize) = stage_mode(&mut rf, &none, d, &rows, &[], mode).unwrap();
            let mut rst: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
            for o in &outs {
                crate::staging::grow_out(&mut rf, &mut rst, o).unwrap();
            }
            let info_y: Byml = Byml::parse(&rf.zs.decompress(&outs.iter().find(|o| o.path == crate::pickup_pack::rows::ACTOR_INFO).unwrap().z).unwrap()).unwrap();
            let game_y: Byml = Byml::parse(&rf.zs.decompress(&outs.iter().find(|o| o.path == crate::pickup_pack::rows::GAME_ACTOR_INFO).unwrap().z).unwrap()).unwrap();
            assert!(crate::pickup_pack::rows::find(&info_y, CHECK_ACTOR).is_some());
            let mut ai_copies: Vec<Vec<u8>> = Vec::new();
            let mut info_copies: Vec<Vec<u8>> = Vec::new();
            for (banc, hash, soul_actor, enemy_flag, region_flag, pack) in cases {
                let want_flag: &str = if mode.regional() { region_flag } else { enemy_flag };
                let out: &Out = outs.iter().find(|o| o.path == banc).unwrap();
                let byml: Byml = Byml::parse(&rf.zs.decompress(&out.z).unwrap()).unwrap();
                let actors: &[Node] = byml.root.get("Actors").and_then(Node::as_arr).unwrap();
                let counter: &Node = actors.iter().find(|a| hash_of(a) == Some(hash)).unwrap();
                assert_eq!(counter.get("Gyaml").and_then(Node::as_str), Some(soul_actor), "{banc}");
                let seals: Vec<&Node> = actors.iter().filter(|a| a.get("Gyaml").and_then(Node::as_str) == Some(CHECK_ACTOR)).collect();
                assert!(seals.iter().any(|a| a.get("Presence").and_then(|p| p.get("FlagName")).and_then(Node::as_str) == Some(want_flag)), "{banc}: {want_flag}");
                let pout: &Out = outs.iter().find(|o| o.path == pack).unwrap();
                let es: Vec<SarcEntry> = sarc::parse(&rf.zs.decompress(&pout.z).unwrap()).unwrap();
                let ai_raw: &[u8] = &sarc::get(&es, gates::SOUL_AI).unwrap().data;
                let info_raw: &[u8] = &sarc::get(&es, gates::SOUL_AI_INFO).unwrap().data;
                let ai: Ainb = Ainb::parse(ai_raw).unwrap();
                assert!(audit(&ai).is_empty(), "{pack}: {:?}", audit(&ai));
                let param_path: String = format!("Actor/{soul_actor}.engine__actor__ActorParam.bgyml");
                assert!(es.iter().any(|e| e.name == param_path), "{param_path}");
                assert!(crate::pickup_pack::rows::find(&info_y, soul_actor).is_some(), "{soul_actor}");
                assert!(crate::pickup_pack::rows::find(&game_y, soul_actor).is_some(), "{soul_actor}");
                assert!(rst.get(pack).is_some(), "{pack}");
                assert!(rst.get(gates::SOUL_AI).is_some(), "{}", gates::SOUL_AI);
                assert!(rst.get(gates::SOUL_AI_INFO).is_some(), "{}", gates::SOUL_AI_INFO);
                assert!(rst.get(&param_path).is_some(), "{param_path}");
                ai_copies.push(ai_raw.to_vec());
                info_copies.push(info_raw.to_vec());
            }
            assert_eq!(ai_copies.len(), 3);
            assert!(ai_copies.windows(2).all(|w| w[0] == w[1]), "cloned barriers must emit identical shared SOUL_AI bytes");
            assert_eq!(info_copies.len(), 3);
            assert!(info_copies.windows(2).all(|w| w[0] == w[1]), "cloned barriers must emit identical shared SOUL_AI_INFO bytes");
            let already = |p: &str| -> Option<Vec<u8>> { outs.iter().find(|o| o.path == p).map(|o| o.z.clone()) };
            assert!(stage_mode(&mut rf, &already, d, &rows, &[], mode).is_err(), "{mode:?}: second pass must refuse already-converted counter");
        }
    }
}
