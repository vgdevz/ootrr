use std::collections::BTreeMap as BM;

use ootrr_game::bfres::{self, Mat};
use ootrr_game::tex::repaint;
use crate::ainb::build::{Spec, QUERY};
use crate::ainb::{audit, retitle, Ainb, Plug};
use crate::difficulty::backup::{feed, MAT33};
use crate::byml::{Byml, Node};
use crate::cow_clone::rows::heap;
use crate::custom_enemies::leevers::GLOBAL;
pub use crate::custom_enemies::pack::{actor_file, pack_of};
use crate::custom_enemies::pack::{self, current, Made};
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::pickup_pack::rows::{ACTOR_INFO, GAME_ACTOR_INFO};
use crate::pickup_pack::sizes::file_size;
use crate::pickup_pack::tag::{Table, TAG};
use crate::pickup_pack::PACK_DICT;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::zs;

pub const BASE: &str = "Enemy_Beamos";
pub const CLASS: &str = "Enemy_C_BeamosLongRange";
pub const FMDB: &str = "Enemy_CBeamo";
pub const AI_FILE: &str = "AI/Enemy_Beamos.root.ainb";
pub const AI_DST: &str = "AI/Enemy_C_BeamosLongRange.root.ainb";
pub const AI_ROOT_OLD: &str = "Work/AI/Root/Enemy_Beamos.root.ain";
pub const AI_ROOT_NEW: &str = "Work/AI/Root/Enemy_C_BeamosLongRange.root.ain";
pub const STATUE_KEY: &str = "OotrrBeamosStatue";
pub const WOKEN_KEY: &str = "OotrrBeamosWoken";
pub const WAKE_CENTER: [f32; 3] = [99.25, 103.94, -34.0];
pub const WAKE_RADIUS: f32 = 5.5;
pub const RANGE: f32 = 14.0;
pub const ANGLE: f32 = 60.0;
pub const MODEL_SRC: &str = "Model/Enemy_Beamos.Enemy_Beamos.bfres.zs";
pub const MODEL_DST: &str = "Model/Enemy_Beamos.Enemy_CBeamo.bfres.zs";
pub const BODY_TEX_SRC: &str = "Tex/Mt_Body_Enemy_Beamos_Alb.bntx.zs";
pub const BODY_TEX_DST: &str = "Tex/Mt_Body_Enemy_CBeamo_Alb.bntx.zs";
pub const MECHA_TEX_SRC: &str = "Tex/Mt_Mecha_Enemy_Beamos_Alb.bntx.zs";
pub const MECHA_TEX_DST: &str = "Tex/Mt_Mecha_Enemy_CBeamo_Alb.bntx.zs";
pub const BODY_TEX_OLD: &str = "Mt_Body_Enemy_Beamos_Alb";
pub const BODY_TEX_NEW: &str = "Mt_Body_Enemy_CBeamo_Alb";
pub const MECHA_TEX_OLD: &str = "Mt_Mecha_Enemy_Beamos_Alb";
pub const MECHA_TEX_NEW: &str = "Mt_Mecha_Enemy_CBeamo_Alb";
pub const SHADER_NAMES: &str = "Shader/ExternalBinaryString.bfres.zs";
const STONE_MATS: [&str; 4] = ["Mt_Body", "Mt_Body_Visibility", "Mt_Mecha", "Mt_Mecha_Visibility"];
const STONE_PETRIFY_RATIO: f32 = 0.90;
const STONE_DIRT_RATIO: f32 = 0.15;
const STONE_PETRIFY_COLOR: [f32; 4] = [0.44, 0.45, 0.48, 1.0];
const STONE_ALBEDO_TINT: [f32; 4] = [0.88, 0.90, 0.94, 1.0];
const AI_NODE_DAMAGE: usize = 32;
const AI_NODE_RIGID_BODY: usize = 95;
const AI_NODE_STATE: usize = 15;
const AI_NODE_ACTIVE: usize = 3;
const AI_NODE_DIE: usize = 106;
const AI_PLUG_UPDATE: usize = 1;
const AI_PLUG_LEAVE: usize = 2;
const OUT_LINKED: u32 = 0x8000_0000;

pub fn sight_file(name: &str) -> String {
    format!("Component/PerceptionReceiverParam/{name}.game__component__PerceptionReceiverParam.bgyml")
}

pub fn model_info_file(name: &str) -> String {
    format!("Component/ModelInfo/{name}.engine__component__ModelInfo.bgyml")
}

pub fn ai_info_file(name: &str) -> String {
    format!("AI/AIInfo/{name}.engine__actor__AIInfo.bgyml")
}

pub fn bb_info_file(name: &str) -> String {
    format!("Component/Blackboard/BlackboardInfo/{name}.engine__component__BlackboardInfo.bgyml")
}

pub fn bb_table_file(name: &str) -> String {
    format!("Component/Blackboard/BlackboardParamTable/{name}.engine__component__BlackboardParamTable.bgyml")
}

pub fn own() -> [String; 7] {
    [
        actor_file(CLASS),
        sight_file(CLASS),
        model_info_file(CLASS),
        ai_info_file(CLASS),
        bb_info_file(CLASS),
        bb_table_file(CLASS),
        AI_DST.to_string(),
    ]
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    crate::custom_enemies::pack::placed_of(rf, outs, &[CLASS])
}

fn work(p: &str) -> String {
    match p.strip_suffix(".bgyml") {
        Some(s) => format!("Work/{s}.gyml"),
        None => format!("Work/{p}"),
    }
}

fn unwork(p: &str) -> Option<String> {
    let rel: &str = p.strip_prefix("Work/")?;
    match rel.strip_suffix(".gyml") {
        Some(stem) => Some(format!("{stem}.bgyml")),
        None => Some(rel.to_string()),
    }
}

fn get<'a>(es: &'a [Entry], p: &str) -> Res<&'a Entry> {
    es.iter().find(|e| e.name == p).ok_or_else(|| E::Msg(format!("temple beamos: the {BASE} pack has no {p}, the game files differ")))
}

pub fn actor_param(base: &[u8]) -> Res<Vec<u8>> {
    let y: Byml = Byml::parse(base)?;
    let want_sight: String = format!("?{}", sight_file(BASE));
    let want_model: String = format!("?{}", model_info_file(BASE));
    let want_ai: String = format!("?{}", ai_info_file(BASE));
    let want_bb: String = format!("?{}", bb_info_file(BASE));
    let comps: Option<&Node> = y.root.get("Components");
    for (k, want) in [
        ("PerceptionReceiverRef", want_sight),
        ("ModelInfoRef", want_model),
        ("AIInfoRef", want_ai),
        ("BlackboardRef", want_bb),
    ] {
        if comps.and_then(|c| c.get(k)).and_then(|v| v.as_str()) != Some(want.as_str()) {
            return Err(E::Msg(format!("temple beamos: the actor does not use {want}, the game files differ")));
        }
    }
    let mut inner: Node = Node::Map(Vec::new());
    inner.set("AIInfoRef", Node::Str(format!("?{}", ai_info_file(CLASS))));
    inner.set("BlackboardRef", Node::Str(format!("?{}", bb_info_file(CLASS))));
    inner.set("ModelInfoRef", Node::Str(format!("?{}", model_info_file(CLASS))));
    inner.set("PerceptionReceiverRef", Node::Str(format!("?{}", sight_file(CLASS))));
    let out: Byml = Byml { root: Node::Map(vec![("$parent".to_string(), Node::Str(work(&actor_file(BASE)))), ("Components".to_string(), inner)]), version: 7, big: false };
    out.write()
}

pub fn ai_info(base: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    if y.root.get("RootAIRef").and_then(|v| v.as_str()) != Some(AI_ROOT_OLD) {
        return Err(E::Msg(format!("temple beamos: AIInfo does not name {AI_ROOT_OLD}")));
    }
    y.root.set("RootAIRef", Node::Str(AI_ROOT_NEW.to_string()));
    y.write()
}

pub fn bb_info(base: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    let old_tbl: String = work(&bb_table_file(BASE));
    let new_tbl: String = work(&bb_table_file(CLASS));
    let Some(Node::Arr(arr)) = y.root.get_mut("BlackboardParamTables") else {
        return Err(E::Format("temple beamos: BlackboardInfo has no BlackboardParamTables"));
    };
    let mut found: bool = false;
    for item in arr.iter_mut() {
        if item.as_str() == Some(old_tbl.as_str()) {
            *item = Node::Str(new_tbl.clone());
            found = true;
        }
    }
    if !found {
        return Err(E::Msg(format!("temple beamos: BlackboardInfo does not name {old_tbl}")));
    }
    y.write()
}

fn bb_row(key: &str, instance: bool) -> Node {
    Node::Map(vec![
        ("BBKey".to_string(), Node::Str(key.to_string())),
        ("InitVal".to_string(), Node::Bool(false)),
        ("IsInstanceParam".to_string(), Node::Bool(instance)),
        ("IsRecord".to_string(), Node::Bool(false)),
        ("IsSafeParamForExternalTools".to_string(), Node::Bool(false)),
    ])
}

pub fn bb_table(base: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    let Some(Node::Arr(bools)) = y.root.get_mut("BlackboardParamBoolArray") else {
        return Err(E::Format("temple beamos: BlackboardParamTable has no BlackboardParamBoolArray"));
    };
    for key in [STATUE_KEY, WOKEN_KEY] {
        if bools.iter().any(|n| n.get("BBKey").and_then(|v| v.as_str()) == Some(key)) {
            return Err(E::Msg(format!("temple beamos: BlackboardParamTable already holds {key}")));
        }
    }
    bools.push(bb_row(STATUE_KEY, true));
    bools.push(bb_row(WOKEN_KEY, false));
    y.write()
}

pub fn model_info(base: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    if y.root.get("FmdbName").and_then(|v| v.as_str()) != Some(BASE) || y.root.get("ModelProjectName").and_then(|v| v.as_str()) != Some(BASE) {
        return Err(E::Msg(format!("temple beamos: model info does not name {BASE}.{BASE}")));
    }
    y.root.set("FmdbName", Node::Str(FMDB.to_string()));
    y.write()
}

fn rename_bfres_str(d: &mut [u8], old: &str, new: &str) -> Res<()> {
    if old.len() != new.len() {
        return Err(E::Msg(format!("temple beamos: {new} must match {old} length")));
    }
    let mut want: Vec<u8> = (old.len() as u16).to_le_bytes().to_vec();
    want.extend_from_slice(old.as_bytes());
    want.push(0);
    let hits: Vec<usize> = d.windows(want.len()).enumerate().filter(|(_, w)| *w == want.as_slice()).map(|(i, _)| i).collect();
    if hits.is_empty() {
        return Err(E::Msg(format!("temple beamos: model lacks name {old}")));
    }
    for at in hits {
        d[at + 2..at + 2 + new.len()].copy_from_slice(new.as_bytes());
    }
    Ok(())
}

pub fn recolor_model(raw: &[u8], keys: &BM<String, u64>) -> Res<Vec<u8>> {
    let ms: Vec<Mat> = bfres::mats(raw)?;
    let k_petrify_ratio: u64 = *keys.get("p_death_petrified_ratio").ok_or(E::Format("temple beamos: shader keys lack p_death_petrified_ratio"))?;
    let k_petrify_color: u64 = *keys.get("p_death_petrified_color").ok_or(E::Format("temple beamos: shader keys lack p_death_petrified_color"))?;
    let k_dirt_ratio: u64 = *keys.get("p_dirt_ratio").ok_or(E::Format("temple beamos: shader keys lack p_dirt_ratio"))?;
    let k_albedo: u64 = *keys.get("ns_param_color0").ok_or(E::Format("temple beamos: shader keys lack ns_param_color0"))?;
    let mut out: Vec<u8> = raw.to_vec();
    for name in STONE_MATS {
        let p_ratio: &bfres::Param = bfres::scalar(&ms, name, k_petrify_ratio).ok_or_else(|| E::Msg(format!("temple beamos: {name} lacks p_death_petrified_ratio")))?;
        let p_color: &bfres::Param = bfres::find(&ms, name, k_petrify_color).ok_or_else(|| E::Msg(format!("temple beamos: {name} lacks p_death_petrified_color")))?;
        let p_dirt: &bfres::Param = bfres::scalar(&ms, name, k_dirt_ratio).ok_or_else(|| E::Msg(format!("temple beamos: {name} lacks p_dirt_ratio")))?;
        let p_alb: &bfres::Param = bfres::find(&ms, name, k_albedo).ok_or_else(|| E::Msg(format!("temple beamos: {name} lacks ns_param_color0")))?;
        bfres::write1(&mut out, p_ratio.at, STONE_PETRIFY_RATIO)?;
        bfres::write4(&mut out, p_color.at, STONE_PETRIFY_COLOR)?;
        bfres::write1(&mut out, p_dirt.at, STONE_DIRT_RATIO)?;
        bfres::write4(&mut out, p_alb.at, STONE_ALBEDO_TINT)?;
    }
    rename_bfres_str(&mut out, BASE, FMDB)?;
    let pair_old: String = format!("{BASE}.{BASE}");
    let pair_new: String = format!("{BASE}.{FMDB}");
    rename_bfres_str(&mut out, &pair_old, &pair_new)?;
    rename_bfres_str(&mut out, BODY_TEX_OLD, BODY_TEX_NEW)?;
    rename_bfres_str(&mut out, MECHA_TEX_OLD, MECHA_TEX_NEW)?;
    Ok(out)
}

fn stone_gray(rgb: [u8; 3]) -> [u8; 3] {
    let lum: u32 = (54 * u32::from(rgb[0]) + 183 * u32::from(rgb[1]) + 19 * u32::from(rgb[2])) >> 8;
    [((lum * 56) / 100).min(255) as u8, ((lum * 59) / 100).min(255) as u8, ((lum * 65) / 100).min(255) as u8]
}

pub fn stone_tex(raw: &[u8], old: &str, new: &str) -> Res<Vec<u8>> {
    let mut out: Vec<u8> = raw.to_vec();
    rename_bfres_str(&mut out, old, new)?;
    repaint::repaint(&mut out, &stone_gray)?;
    Ok(out)
}

pub fn sight(base: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    let s: &mut Node = y.root.get_mut("SightParam").ok_or(E::Format("temple beamos: the perception file has no sight"))?;
    for (k, v) in [("DiscoverHorizontalRange", RANGE), ("DiscoverAngle", ANGLE)] {
        if !matches!(s.get(k), Some(Node::F32(_))) || !s.set(k, Node::F32(v)) {
            return Err(E::Msg(format!("temple beamos: the sight has no number {k}, the game files differ")));
        }
    }
    y.write()
}

fn b_bytes(v: bool) -> Vec<u8> {
    if v { 1u32 } else { 0u32 }.to_le_bytes().to_vec()
}

fn i_bytes(v: i32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn f_bytes(v: f32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn v3_bytes(v: [f32; 3]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(12);
    for c in v {
        out.extend_from_slice(&c.to_le_bytes());
    }
    out
}

fn mark_out_linked(a: &mut Ainb, el: usize, k: usize, slot: usize, want_name: &str) -> Res<()> {
    let sz: usize = if k == 5 { 8 } else { 4 };
    let base: usize = a.params[el].ioe[k][2] as usize;
    let count: usize = a.params[el].ioe[k][3] as usize;
    if slot >= count {
        return Err(E::Msg(format!("temple beamos: element {el} type {k} lacks output slot {slot}")));
    }
    let off: usize = (base + slot) * sz;
    let raw: u32 = u32::from_le_bytes([a.outs[k][off], a.outs[k][off + 1], a.outs[k][off + 2], a.outs[k][off + 3]]);
    let name: Option<&str> = a.pool.get(raw & !OUT_LINKED);
    if name != Some(want_name) {
        return Err(E::Msg(format!("temple beamos: element {el} output {slot} is {name:?}, expected {want_name}")));
    }
    let marked: u32 = raw | OUT_LINKED;
    a.outs[k][off..off + 4].copy_from_slice(&marked.to_le_bytes());
    Ok(())
}

pub fn statue_ai(ai_raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(ai_raw)?;
    if a.els.len() <= AI_NODE_DIE {
        return Err(E::Format("temple beamos: the AI graph is smaller than expected, the game files differ"));
    }
    if a.el_name(AI_NODE_DAMAGE) != "QueryDamageCalculatorGetDamage" {
        return Err(E::Format("temple beamos: damage query node moved, the game files differ"));
    }
    if a.el_name(AI_NODE_RIGID_BODY) != "QueryPhysicsGetMainRigidBody" {
        return Err(E::Format("temple beamos: rigid body query node moved, the game files differ"));
    }
    let state_ty: u16 = a.el_type(AI_NODE_STATE);
    let active_ty: u16 = a.el_type(AI_NODE_ACTIVE);
    let die_ty: u16 = a.el_type(AI_NODE_DIE);
    if state_ty != 500 || active_ty != 3 || die_ty != 2 {
        return Err(E::Format("temple beamos: Beamos state graph layout changed, the game files differ"));
    }
    let p15: &[Plug] = &a.params[AI_NODE_STATE].plugs;
    if p15.len() < 3 || p15[AI_PLUG_UPDATE].a as usize != AI_NODE_ACTIVE || p15[AI_PLUG_LEAVE].a as usize != AI_NODE_ACTIVE {
        return Err(E::Format("temple beamos: Beamos root plugs changed, the game files differ"));
    }
    retitle(&mut a, "Enemy_C_BeamosLongRange.root");
    mark_out_linked(&mut a, AI_NODE_DAMAGE, 1, 0, "IsDamaged")?;
    mark_out_linked(&mut a, AI_NODE_RIGID_BODY, 5, 0, "MainBody")?;

    let k_statue: Vec<u8> = a.pool.add(STATUE_KEY).to_le_bytes().to_vec();
    let k_woken: Vec<u8> = a.pool.add(WOKEN_KEY).to_le_bytes().to_vec();
    let k_on_beam: Vec<u8> = a.pool.add("IsOnBeam").to_le_bytes().to_vec();
    let k_power: Vec<u8> = a.pool.add("BeamPowerRate").to_le_bytes().to_vec();
    let k_sleep_as: Vec<u8> = a.pool.add("Sleep_St").to_le_bytes().to_vec();
    let k_empty: Vec<u8> = a.pool.add("").to_le_bytes().to_vec();

    let q_statue: usize = a.add_node(
        &Spec::query("QueryBlackboardGetBoolNoError", "beamos#statue")
            .prop(0, "BlackboardType", i_bytes(1))
            .prop(3, "BlackboardKey", k_statue)
            .out(1, "Bool"),
    )?;
    let q_woken: usize = a.add_node(
        &Spec::query("QueryBlackboardGetBoolNoError", "beamos#woken")
            .prop(0, "BlackboardType", i_bytes(1))
            .prop(3, "BlackboardKey", k_woken.clone())
            .out(1, "Bool"),
    )?;
    let q_not_woken: usize = a.add_node(
        &Spec::query("QueryInvertBool", "beamos#not_woken")
            .linked(1, "Bool", q_woken, 0)
            .out(1, "Bool"),
    )?;
    let q_sleeping: usize = a.add_node(
        &Spec::query("QueryLogicalConjunction", "beamos#sleeping")
            .linked(1, "ValueA", q_statue, 0)
            .linked(1, "ValueB", q_not_woken, 0)
            .out(1, "Result"),
    )?;
    let q_player: usize = a.add_node(
        &Spec::query("QueryNaviGetPlayerPosAndRot", "beamos#player")
            .out(4, "Position")
            .spare(4, "Speed")
            .spare_ptr("Rot", MAT33),
    )?;
    let mut dist_spec: Spec<'_> = Spec::node("QueryMathCalcVectorDistance", "beamos#dist");
    dist_spec.role = QUERY;
    let q_dist: usize = a.add_node(
        &dist_spec
            .prop(1, "IsCalcSquareDistance", b_bytes(false))
            .prop(1, "IsCalcXZDistance", b_bytes(false))
            .prop(1, "OutputOnlyOnEnter", b_bytes(false))
            .linked(4, "FromVector", q_player, 0)
            .constant(4, "ToVector", v3_bytes(WAKE_CENTER))
            .out(2, "F32"),
    )?;
    let q_sphere: usize = a.add_node(
        &Spec::query("QueryMathLessOrEqualF32", "beamos#sphere")
            .linked(2, "F32", q_dist, 0)
            .constant(2, "F32Base", f_bytes(WAKE_RADIUS))
            .out(1, "Bool"),
    )?;
    let q_wake_cond: usize = a.add_node(
        &Spec::query("QueryLogicalDisjunction", "beamos#wake_cond")
            .linked(1, "ValueA", q_sphere, 0)
            .linked(1, "ValueB", AI_NODE_DAMAGE, 0)
            .out(1, "Result"),
    )?;
    let q_life: usize = a.add_node(
        &Spec::query("QueryActorLife", "beamos#life")
            .out(0, "Max")
            .out(0, "Now")
            .out(2, "RemainingPercent"),
    )?;

    let a_wake_latch: usize = a.add_node(
        &Spec::node("ExecuteBlackboardSetBool", "beamos#latch")
            .prop(0, "BlackboardType", i_bytes(1))
            .prop(1, "ExecuteOnce", b_bytes(true))
            .prop(1, "IsIgnoreNotExistsError", b_bytes(false))
            .prop(3, "BlackboardKey", k_woken)
            .constant(1, "Bool", b_bytes(true)),
    )?;
    let a_wake_idle: usize = a.add_node(&Spec::node("ExecuteGenericDummyAction", "beamos#wake_idle"))?;
    let mut s_wake_spec: Spec<'_> = Spec::composite(7, "beamos#s_wake")
        .prop(0, "CalculateTiming", i_bytes(0))
        .prop(1, "ChildFrameSync", b_bytes(false))
        .prop(1, "InputValue", b_bytes(false))
        .prop(1, "IsNoSelectWhenChildBusy", b_bytes(false))
        .linked(1, "Input", q_wake_cond, 0)
        .kid(a_wake_latch, "True")
        .kid(a_wake_idle, "False");
    s_wake_spec.link_extra = 8;
    let s_wake: usize = a.add_node(&s_wake_spec)?;

    let a_sleep_die: usize = a.add_node(
        &Spec::node("ExecuteBlackboardSetBool", "beamos#sleep_die")
            .prop(0, "BlackboardType", i_bytes(0))
            .prop(1, "ExecuteOnce", b_bytes(true))
            .prop(1, "IsIgnoreNotExistsError", b_bytes(false))
            .prop(3, "BlackboardKey", k_on_beam.clone())
            .constant(1, "Bool", b_bytes(false)),
    )?;
    a.params[a_sleep_die].plugs = vec![Plug { a: AI_NODE_DIE as u32, b: 2, extra: Vec::new() }];
    a.params[a_sleep_die].pl[3] = [1, 0];
    for g in 4..10 {
        a.params[a_sleep_die].pl[g] = [0, 1];
    }

    let a_alive_idle: usize = a.add_node(&Spec::node("ExecuteGenericDummyAction", "beamos#alive_idle"))?;
    let s_dead: usize = a.add_node(
        &Spec::node("SelectorMathLessOrEqualS32", "beamos#s_dead")
            .prop(1, "NoChangeWhenChildIsBusy", b_bytes(false))
            .prop(1, "SelectChildOnEnterOnly", b_bytes(false))
            .linked(0, "S32", q_life, 1)
            .constant(0, "S32Base", i_bytes(0))
            .kid(a_sleep_die, "if_true")
            .kid(a_alive_idle, "if_false"),
    )?;
    let link_s32: Plug = a.params[s_dead].plugs.remove(0);
    a.params[s_dead].plugs.push(link_s32);
    a.params[s_dead].pl[0] = [0, 0];
    a.params[s_dead].pl[1] = [0, 0];
    a.params[s_dead].pl[2] = [2, 0];
    a.params[s_dead].pl[3] = [0, 2];
    a.params[s_dead].pl[4] = [0, 2];
    a.params[s_dead].pl[5] = [1, 2];

    let a_sleep_as: usize = a.add_node(
        &Spec::node("OneShotASPlay", "beamos#sleep_as")
            .prop(1, "ExecuteEveryFrame", b_bytes(false))
            .prop(1, "IsIgnoreSameCommand", b_bytes(false))
            .prop(2, "PlayRate", f_bytes(1.0))
            .prop(3, "ASCommand", k_sleep_as)
            .prop(3, "Partial", k_empty),
    )?;
    let a_pause_ik: usize = a.add_node(
        &Spec::node("OneshotSetLookIKPauseEnable", "beamos#pause_ik")
            .prop(1, "ExecuteEveryFrame", b_bytes(false))
            .constant(1, "Bool", b_bytes(true)),
    )?;
    let a_unpause_ik: usize = a.add_node(
        &Spec::node("OneshotSetLookIKPauseEnable", "beamos#unpause_ik")
            .prop(1, "ExecuteEveryFrame", b_bytes(false))
            .constant(1, "Bool", b_bytes(false)),
    )?;
    let a_beam_off: usize = a.add_node(
        &Spec::node("ExecuteBlackboardSetBool", "beamos#beam_off")
            .prop(0, "BlackboardType", i_bytes(0))
            .prop(1, "ExecuteOnce", b_bytes(true))
            .prop(1, "IsIgnoreNotExistsError", b_bytes(false))
            .prop(3, "BlackboardKey", k_on_beam)
            .constant(1, "Bool", b_bytes(false)),
    )?;
    let a_power_zero: usize = a.add_node(
        &Spec::node("ExecuteBlackboardSetF32", "beamos#power_zero")
            .prop(0, "BlackboardType", i_bytes(1))
            .prop(1, "ExecuteOnce", b_bytes(true))
            .prop(1, "IsIgnoreNotExistsError", b_bytes(false))
            .prop(3, "BlackboardKey", k_power)
            .constant(2, "F32", f_bytes(0.0)),
    )?;
    let a_beam_dev: usize = a.add_node(
        &Spec::node("ExecuteBeamDevice", "beamos#beam_dev")
            .constant(1, "IsOn", b_bytes(false))
            .constant(2, "BeamPowerRate", f_bytes(0.0)),
    )?;
    let a_cct_move: usize = a.add_node(
        &Spec::node("OneShotPhysicsCctChangeMoveState", "beamos#cct_move")
            .prop(1, "ExecuteEveryFrame", b_bytes(false))
            .constant(0, "NextMoveState", i_bytes(2)),
    )?;
    let a_rb_motion: usize = a.add_node(
        &Spec::node("OneShotPhysicsChangeRigidBodyMotionTypeEntity", "beamos#rb_motion")
            .prop(1, "ExecuteEveryFrame", b_bytes(false))
            .constant(0, "MotionType", i_bytes(0))
            .linked_ptr("RigidBodyEntity", "phive::RigidBodyEntity", AI_NODE_RIGID_BODY),
    )?;
    feed(&mut a, AI_NODE_RIGID_BODY, a_rb_motion, "MainBody")?;

    let sleep_enter: usize = a.add_node(
        &Spec::composite(3, "beamos#sleep_enter")
            .prop(0, "EndPolicy", i_bytes(0))
            .prop(0, "ResultPolicy", i_bytes(0))
            .kid(a_sleep_as, "")
            .kid(a_pause_ik, "")
            .kid(a_beam_off, "")
            .kid(a_power_zero, "")
            .kid(a_cct_move, "")
            .kid(a_rb_motion, ""),
    )?;
    let sleep_update: usize = a.add_node(
        &Spec::composite(3, "beamos#sleep_update")
            .prop(0, "EndPolicy", i_bytes(0))
            .prop(0, "ResultPolicy", i_bytes(0))
            .kid(a_beam_dev, "")
            .kid(s_dead, "")
            .kid(s_wake, ""),
    )?;
    let sleep_leave: usize = a.add_node(
        &Spec::composite(3, "beamos#sleep_leave")
            .prop(0, "EndPolicy", i_bytes(0))
            .prop(0, "ResultPolicy", i_bytes(0))
            .kid(a_unpause_ik, ""),
    )?;
    let sleep_fsm: usize = a.add_node(
        &Spec::composite(500, "beamos#sleep_fsm")
            .prop(0, "ChildStateSyncPolicy", i_bytes(0))
            .kid(sleep_enter, "Enter")
            .kid(sleep_update, "Update")
            .kid(sleep_leave, "Leave"),
    )?;
    let mut gate_spec: Spec<'_> = Spec::composite(7, "beamos#gate")
        .prop(0, "CalculateTiming", i_bytes(0))
        .prop(1, "ChildFrameSync", b_bytes(false))
        .prop(1, "InputValue", b_bytes(false))
        .prop(1, "IsNoSelectWhenChildBusy", b_bytes(false))
        .linked(1, "Input", q_sleeping, 0)
        .kid(sleep_fsm, "True")
        .kid(AI_NODE_ACTIVE, "False");
    gate_spec.link_extra = 8;
    let gate: usize = a.add_node(&gate_spec)?;

    a.params[AI_NODE_STATE].plugs[AI_PLUG_UPDATE].a = gate as u32;
    a.params[AI_NODE_STATE].plugs[AI_PLUG_LEAVE].a = gate as u32;

    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("temple beamos: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params || back.ins != a.ins {
        return Err(E::Format("temple beamos: the written AI graph does not read back"));
    }
    Ok(out)
}

pub fn build(base: &[Entry], ai_raw: &[u8]) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(CLASS)) {
        return Err(E::Msg(format!("temple beamos: the {BASE} pack already holds files named {CLASS}")));
    }
    let mut out: Vec<Entry> = base.to_vec();
    out.push(Entry { name: actor_file(CLASS), data: actor_param(&get(base, &actor_file(BASE))?.data)? });
    out.push(Entry { name: sight_file(CLASS), data: sight(&get(base, &sight_file(BASE))?.data)? });
    out.push(Entry { name: model_info_file(CLASS), data: model_info(&get(base, &model_info_file(BASE))?.data)? });
    out.push(Entry { name: ai_info_file(CLASS), data: ai_info(&get(base, &ai_info_file(BASE))?.data)? });
    out.push(Entry { name: bb_info_file(CLASS), data: bb_info(&get(base, &bb_info_file(BASE))?.data)? });
    out.push(Entry { name: bb_table_file(CLASS), data: bb_table(&get(base, &bb_table_file(BASE))?.data)? });
    out.push(Entry { name: AI_DST.to_string(), data: statue_ai(ai_raw)? });
    Ok(out)
}

fn parent_path(data: &[u8]) -> Option<String> {
    let y: Byml = Byml::parse(data).ok()?;
    let p: &str = y.root.get("$parent")?.as_str()?;
    unwork(p)
}

fn entry_size(rst: &Rst, near: &[(String, usize)], path: &str, data: &[u8], src_path: &str, src_len: usize) -> Res<u32> {
    let own_sz: u32 = file_size(rst, near, path, data.len())?;
    let src_rst: u32 = rst.get(src_path).ok_or_else(|| E::Msg(format!("temple beamos: {src_path} has no size table entry")))?;
    let grow: usize = data.len().saturating_sub(src_len);
    let pad_grow: u32 = if grow == 0 { 0 } else { ((grow + 63) & !63) as u32 };
    let from_src: u32 = src_rst.saturating_add(pad_grow);
    let base_sz: u32 = own_sz.max(from_src);
    match parent_path(data) {
        Some(par) => {
            let par_rst: u32 = rst.get(&par).ok_or_else(|| E::Msg(format!("temple beamos: parent {par} has no size table entry")))?;
            Ok(own_sz.saturating_add(par_rst).max(base_sz))
        }
        None => Ok(base_sz),
    }
}

pub fn rows(info: &mut Byml, game: &mut Byml, base_len: usize, len: usize) -> Res<usize> {
    pack::rows_by("temple beamos", info, game, BASE, CLASS, |own| heap(own, base_len, len), &[("FmdbName", Node::Str(FMDB.to_string()))])
}

pub fn tags(t: &mut Table) -> Res<()> {
    let own_tags: Vec<String> = t.tags_of(BASE);
    if own_tags.is_empty() {
        return Err(E::Msg(format!("temple beamos: {BASE} has no tag row, the game files differ")));
    }
    if t.find(CLASS).is_some() {
        return Err(E::Msg(format!("temple beamos: the tag table already holds {CLASS}")));
    }
    t.insert(CLASS, &own_tags)?;
    Ok(())
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    let mut m: Made = Made::default();
    if rf.has(&pack_of(CLASS))? {
        return Err(E::Msg(format!("temple beamos: the game already ships {CLASS}")));
    }
    let bz: Vec<u8> = pack::read_z(rf, have, &pack_of(BASE))?;
    let braw: Vec<u8> = rf.zs.decompress(&bz)?;
    let base: Vec<Entry> = sarc::parse(&braw)?;
    let pid: u32 = dict_id(&bz).unwrap_or(PACK_DICT);
    let gz: Vec<u8> = match have(GLOBAL) {
        Some(z) => z,
        None => rf.read(GLOBAL)?,
    };
    let graw: Vec<u8> = rf.zs.decompress(&gz)?;
    let gs: Vec<Entry> = sarc::parse(&graw)?;
    let ai_raw: &[u8] = &get(&gs, AI_FILE)?.data;
    let es: Vec<Entry> = build(&base, ai_raw)?;
    let raw: Vec<u8> = sarc::write(&es)?;
    let mut near: Vec<(String, usize)> = base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    near.push((AI_FILE.to_string(), ai_raw.len()));
    let pairs: [(String, String, usize); 7] = [
        (actor_file(CLASS), actor_file(BASE), get(&base, &actor_file(BASE))?.data.len()),
        (sight_file(CLASS), sight_file(BASE), get(&base, &sight_file(BASE))?.data.len()),
        (model_info_file(CLASS), model_info_file(BASE), get(&base, &model_info_file(BASE))?.data.len()),
        (ai_info_file(CLASS), ai_info_file(BASE), get(&base, &ai_info_file(BASE))?.data.len()),
        (bb_info_file(CLASS), bb_info_file(BASE), get(&base, &bb_info_file(BASE))?.data.len()),
        (bb_table_file(CLASS), bb_table_file(BASE), get(&base, &bb_table_file(BASE))?.data.len()),
        (AI_DST.to_string(), AI_FILE.to_string(), ai_raw.len()),
    ];
    for (dst, src, src_len) in &pairs {
        let data: &[u8] = &get(&es, dst)?.data;
        m.sizes.push((dst.clone(), entry_size(rst, &near, dst, data, src, *src_len)?));
    }
    pack::packed(&mut m, CLASS, &raw, pid)?;
    let mz: Vec<u8> = pack::read_z(rf, have, MODEL_SRC)?;
    let mid: Option<u32> = dict_id(&mz);
    let mraw: Vec<u8> = rf.zs.decompress(&mz)?;
    let skeys: BM<String, u64> = bfres::keys(&rf.read_zs(SHADER_NAMES)?)?;
    let mnew: Vec<u8> = recolor_model(&mraw, &skeys)?;
    let msz: u32 = rst.get(MODEL_SRC).unwrap_or(mnew.len() as u32);
    m.sizes.push((MODEL_DST.to_string(), msz));
    m.outs.push(Out { path: MODEL_DST.to_string(), z: zs::compress_raw(&mnew, mid)?, old: 0, new: mnew.len() });
    for (src, dst, old_n, new_n) in [
        (BODY_TEX_SRC, BODY_TEX_DST, BODY_TEX_OLD, BODY_TEX_NEW),
        (MECHA_TEX_SRC, MECHA_TEX_DST, MECHA_TEX_OLD, MECHA_TEX_NEW),
    ] {
        let tz: Vec<u8> = match have(src) {
            Some(z) => z,
            None => rf.read(src)?,
        };
        let tid: Option<u32> = dict_id(&tz);
        let traw: Vec<u8> = rf.zs.decompress(&tz)?;
        let tnew: Vec<u8> = stone_tex(&traw, old_n, new_n)?;
        let near_tex: [(String, usize); 1] = [(src.to_string(), traw.len())];
        let tsz: u32 = entry_size(rst, &near_tex, dst, &tnew, src, traw.len())?;
        m.sizes.push((dst.to_string(), tsz));
        m.outs.push(Out { path: dst.to_string(), z: zs::compress_raw(&tnew, tid)?, old: 0, new: tnew.len() });
    }
    let (iraw, iid): (Vec<u8>, u32) = current(rf, have, ACTOR_INFO)?;
    let (graw_i, gid): (Vec<u8>, u32) = current(rf, have, GAME_ACTOR_INFO)?;
    let mut info: Byml = Byml::parse(&iraw)?;
    let mut game: Byml = Byml::parse(&graw_i)?;
    rows(&mut info, &mut game, braw.len(), raw.len())?;
    for (p, y, old, id) in [(ACTOR_INFO, &info, iraw.len(), iid), (GAME_ACTOR_INFO, &game, graw_i.len(), gid)] {
        let out: Vec<u8> = y.write()?;
        m.outs.push(Out { path: p.to_string(), z: zs::compress_raw(&out, Some(id))?, old, new: out.len() });
    }
    let (traw, tid): (Vec<u8>, u32) = current(rf, have, TAG)?;
    let mut t: Table = Table::parse(&traw)?;
    tags(&mut t)?;
    let tout: Vec<u8> = t.write()?;
    m.outs.push(Out { path: TAG.to_string(), z: zs::compress_raw(&tout, Some(tid))?, old: traw.len(), new: tout.len() });
    Ok(m)
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>) -> Res<usize> {
    pack::write_staged(rf, pk, rst, "temple beamos: no size table", stage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf as PB;
    use crate::pickup_pack::rows;
    use crate::rsizetable;

    fn root() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack/Actor").is_dir() { Some(p) } else { None }
    }

    fn base(rf: &mut Romfs) -> Vec<Entry> {
        sarc::parse(&rf.read_zs(&pack_of(BASE)).unwrap()).unwrap()
    }

    fn vanilla_ai(rf: &mut Romfs) -> Vec<u8> {
        let gs: Vec<Entry> = sarc::parse(&rf.read_zs(GLOBAL).unwrap()).unwrap();
        get(&gs, AI_FILE).unwrap().data.clone()
    }

    fn number(y: &Byml, k: &str) -> f32 {
        match y.root.get("SightParam").and_then(|s| s.get(k)) {
            Some(Node::F32(v)) => *v,
            other => panic!("no number {k}: {other:?}"),
        }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    #[test]
    fn the_clone_adds_seven_files_and_tunes_sight_and_ai() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let b: Vec<Entry> = base(&mut rf);
        let ai_raw: Vec<u8> = vanilla_ai(&mut rf);
        let es: Vec<Entry> = build(&b, &ai_raw).unwrap();
        assert_eq!(es.len(), b.len() + 7);
        for e in &b {
            assert_eq!(get(&es, &e.name).unwrap().data, e.data, "{}", e.name);
        }
        let was: Byml = Byml::parse(&get(&b, &sight_file(BASE)).unwrap().data).unwrap();
        let now: Byml = Byml::parse(&get(&es, &sight_file(CLASS)).unwrap().data).unwrap();
        assert!(number(&was, "DiscoverHorizontalRange") < 9.5 && number(&now, "DiscoverHorizontalRange") > 9.5);
        assert_eq!(number(&now, "DiscoverHorizontalRange"), RANGE);
        assert_eq!(number(&now, "DiscoverAngle"), ANGLE);
        let a: Byml = Byml::parse(&get(&es, &actor_file(CLASS)).unwrap().data).unwrap();
        assert_eq!(a.root.get("Components").and_then(|c| c.get("PerceptionReceiverRef")).and_then(|v| v.as_str()), Some(format!("?{}", sight_file(CLASS)).as_str()));
        assert_eq!(a.root.get("Components").and_then(|c| c.get("ModelInfoRef")).and_then(|v| v.as_str()), Some(format!("?{}", model_info_file(CLASS)).as_str()));
        assert_eq!(a.root.get("Components").and_then(|c| c.get("AIInfoRef")).and_then(|v| v.as_str()), Some(format!("?{}", ai_info_file(CLASS)).as_str()));
        assert_eq!(a.root.get("Components").and_then(|c| c.get("BlackboardRef")).and_then(|v| v.as_str()), Some(format!("?{}", bb_info_file(CLASS)).as_str()));
        let mi: Byml = Byml::parse(&get(&es, &model_info_file(CLASS)).unwrap().data).unwrap();
        assert_eq!(mi.root.get("FmdbName").and_then(|v| v.as_str()), Some(FMDB));
        assert_eq!(mi.root.get("ModelProjectName").and_then(|v| v.as_str()), Some(BASE));
        let aii: Byml = Byml::parse(&get(&es, &ai_info_file(CLASS)).unwrap().data).unwrap();
        assert_eq!(aii.root.get("RootAIRef").and_then(|v| v.as_str()), Some(AI_ROOT_NEW));
        let bbi: Byml = Byml::parse(&get(&es, &bb_info_file(CLASS)).unwrap().data).unwrap();
        let Node::Arr(tbls) = bbi.root.get("BlackboardParamTables").unwrap() else { panic!() };
        assert_eq!(tbls.last().and_then(|v| v.as_str()), Some(work(&bb_table_file(CLASS)).as_str()));
        let bbt: Byml = Byml::parse(&get(&es, &bb_table_file(CLASS)).unwrap().data).unwrap();
        let Node::Arr(bools) = bbt.root.get("BlackboardParamBoolArray").unwrap() else { panic!() };
        let st: &Node = bools.iter().find(|n| n.get("BBKey").and_then(|v| v.as_str()) == Some(STATUE_KEY)).unwrap();
        let wk: &Node = bools.iter().find(|n| n.get("BBKey").and_then(|v| v.as_str()) == Some(WOKEN_KEY)).unwrap();
        assert_eq!(st.get("InitVal"), Some(&Node::Bool(false)));
        assert_eq!(st.get("IsInstanceParam"), Some(&Node::Bool(true)));
        assert_eq!(wk.get("InitVal"), Some(&Node::Bool(false)));
        assert_eq!(wk.get("IsInstanceParam"), Some(&Node::Bool(false)));
    }

    #[test]
    fn the_statue_ai_gates_sleep_and_round_trips_cleanly() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let ai_raw: Vec<u8> = vanilla_ai(&mut rf);
        let out: Vec<u8> = statue_ai(&ai_raw).unwrap();
        let g: Ainb = Ainb::parse(&out).unwrap();
        assert!(audit(&g).is_empty(), "{:?}", audit(&g));
        assert_eq!(g.write().unwrap(), out);
        assert_eq!(crate::ainb::title(&g), Some("Enemy_C_BeamosLongRange.root"));
        assert_eq!(g.find_els("QueryNaviGetPlayerPosAndRot").len(), 1);
        assert_eq!(g.find_els("QueryMathCalcVectorDistance").len(), 1);
        assert_eq!(g.find_els("QueryMathLessOrEqualF32").len(), 2);
        assert_eq!(g.params[AI_NODE_STATE].plugs[AI_PLUG_UPDATE].a, g.params[AI_NODE_STATE].plugs[AI_PLUG_LEAVE].a);
        let gate: usize = g.params[AI_NODE_STATE].plugs[AI_PLUG_UPDATE].a as usize;
        assert_eq!(g.el_type(gate), 7);
        let gp: &[Plug] = &g.params[gate].plugs;
        assert_eq!(gp[2].a as usize, AI_NODE_ACTIVE);
        assert_ne!(gp[1].a as usize, AI_NODE_ACTIVE);
        let rb_plugs: &[Plug] = &g.params[AI_NODE_RIGID_BODY].plugs;
        let cloned_rb: usize = rb_plugs
            .iter()
            .filter(|p| p.a as usize != 93 && g.pool.get(p.b) == Some("MainBody"))
            .map(|p| p.a as usize)
            .next()
            .expect("missing group-0 feed plug on AI_NODE_RIGID_BODY");
        assert_eq!(g.el_name(cloned_rb), "OneShotPhysicsChangeRigidBodyMotionTypeEntity");
        assert!(g.params[cloned_rb].plugs.is_empty());
    }

    #[test]
    fn every_clone_parent_entry_covers_its_parent_and_vanilla_stays_untouched() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &t).unwrap();
        assert!(m.outs.iter().all(|o| o.path != pack_of(BASE) && o.path != MODEL_SRC && o.path != BODY_TEX_SRC && o.path != MECHA_TEX_SRC && o.path != GLOBAL));
        assert!(m.outs.iter().any(|o| o.path == pack_of(CLASS)));
        assert!(m.outs.iter().any(|o| o.path == BODY_TEX_DST) && m.outs.iter().any(|o| o.path == MECHA_TEX_DST));
        let bto: &Out = m.outs.iter().find(|o| o.path == BODY_TEX_DST).unwrap();
        let btraw: Vec<u8> = rf.zs.decompress(&bto.z).unwrap();
        assert_eq!(ootrr_game::tex::bntx::parse(&btraw).unwrap()[0].name, BODY_TEX_NEW);
        assert!(m.sizes.iter().any(|(p, sz)| p == BODY_TEX_DST && *sz >= btraw.len() as u32));
        let mo: &Out = m.outs.iter().find(|o| o.path == MODEL_DST).unwrap();
        let mraw: Vec<u8> = rf.zs.decompress(&mo.z).unwrap();
        let skeys: BM<String, u64> = bfres::keys(&rf.read_zs(SHADER_NAMES).unwrap()).unwrap();
        let ms: Vec<Mat> = bfres::mats(&mraw).unwrap();
        let p_col: &bfres::Param = bfres::find(&ms, "Mt_Body", skeys["p_death_petrified_color"]).unwrap();
        assert_eq!(bfres::read4(&mraw, p_col.at).unwrap(), STONE_PETRIFY_COLOR);
        assert!(m.sizes.iter().all(|(p, _)| p == MODEL_DST || !p.contains(&format!("/{BASE}."))));
        let packed: Vec<Entry> = sarc::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == pack_of(CLASS)).unwrap().z).unwrap()).unwrap();
        for (p, sz) in &m.sizes {
            if let Some(par) = packed.iter().find(|e| e.name == *p).and_then(|e| parent_path(&e.data)) {
                let par_rst: u32 = t.get(&par).unwrap();
                let own_len: u32 = get(&packed, p).unwrap().data.len() as u32;
                assert!(*sz >= par_rst + own_len, "{p}: size {sz} < parent {par} ({par_rst}) + own ({own_len})");
            }
        }
        let ai_sz: u32 = m.sizes.iter().find(|(p, _)| p == AI_DST).unwrap().1;
        assert!(ai_sz >= t.get(AI_FILE).unwrap(), "cloned AI size {ai_sz} < vanilla {}", t.get(AI_FILE).unwrap());
        let o: crate::difficulty::Opts = crate::difficulty::Opts { encounters: true, extra: 100, ..crate::difficulty::Opts::default() };
        let outs: Vec<Out> = crate::difficulty::stage(&mut rf, &o, &none, "seed").unwrap();
        assert!(outs.iter().all(|x| x.path != pack_of(BASE) && x.path != GLOBAL));
        let kept: Byml = Byml::parse(&get(&packed, &sight_file(BASE)).unwrap().data).unwrap();
        let shipped: Byml = Byml::parse(&get(&base(&mut rf), &sight_file(BASE)).unwrap().data).unwrap();
        assert_eq!(kept.root, shipped.root);
    }

    #[test]
    fn a_sight_without_the_numbers_is_refused() {
        let y: Byml = Byml { root: Node::Map(vec![("SightParam".to_string(), Node::Map(Vec::new()))]), version: 7, big: false };
        assert!(sight(&y.write().unwrap()).is_err());
    }

    #[test]
    fn the_actor_rows_and_tags_follow_the_ordinary_beamos() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &t).unwrap();
        let info: Byml = Byml::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == ACTOR_INFO).unwrap().z).unwrap()).unwrap();
        let game: Byml = Byml::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == GAME_ACTOR_INFO).unwrap().z).unwrap()).unwrap();
        assert!(rows::find(&info, CLASS).is_some() && rows::find(&game, CLASS).is_some() && rows::find(&info, BASE).is_some());
        let tt: Table = Table::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == TAG).unwrap().z).unwrap()).unwrap();
        assert_eq!(tt.tags_of(CLASS), tt.tags_of(BASE));
    }

    #[test]
    fn the_clone_actor_entry_covers_the_actor_it_is_a_child_of() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &t).unwrap();
        let size = |p: &str| -> u32 { m.sizes.iter().find(|s| s.0 == p).unwrap().1 };
        let child: String = actor_file(CLASS);
        let parent: String = actor_file(BASE);
        assert!(size(&child) >= t.get(&parent).unwrap(), "{} against {}", size(&child), t.get(&parent).unwrap());
    }
}
