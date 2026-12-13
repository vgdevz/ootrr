use std::fs;
use std::path::PathBuf as PB;

use super::floormaster_mini::{file, rename, repoint, stem};
use super::leevers::GLOBAL;
use crate::ainb::{audit, retitle, Ainb};
use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::modpack::Pack;
use crate::pickup_pack::sizes::file_size;
use crate::romfs::Romfs as Rf;
use crate::rsizetable::{self, Rst};
use crate::sarc::Entry;
use crate::staging::Out;

pub const WHITE_BASE: &str = "Enemy_Bubble_White";
pub const WHITE: &str = "Enemy_C_BubbleWhite";
pub const GREEN_BIG_BASE: &str = "Enemy_Bubble_Green_Big";
pub const GREEN_BIG: &str = "Enemy_C_BubbleGreenBig";
pub const BLUE_BASE: &str = "Enemy_Bubble_Blue";
pub const BLUE: &str = "Enemy_C_BubbleBlue";
pub const PAIRS: [(&str, &str); 3] = [(WHITE_BASE, WHITE), (GREEN_BIG_BASE, GREEN_BIG), (BLUE_BASE, BLUE)];

const REF: &str = "PerceptionReceiverRef";
const PA_REF: &str = "PerimeterAnalyserRef";
const GPT_REF: &str = "GameParameterTableRef";
const BSA_REF: &str = "BSARef";
const SRC_PERC_BASE: &str = "Component/PerceptionReceiverParam/Enemy_BubbleBase.game__component__PerceptionReceiverParam.bgyml";
const SRC_PA: &str = "Component/PerimeterAnalyserParam/Enemy_Bubble_Blue.game__component__PerimeterAnalyserParam.bgyml";
const SRC_BASE_BUBBLE: &str = "Game/Bubble/Enemy_BubbleBase.game__enemy__Bubble.bgyml";
const SRC_MOV: &str = "BSA/MovementParam/Enemy_Bubble_Blue.game__bsa__MovementParam.bgyml";
const SRC_LAND_ASC: &str = "Game/BSA/ActionSeqContainer/Enemy_BubbleBase_LandBattle.game__bsa__ActionSeqContainer.bgyml";
const SRC_BLUE_LAND_AINB: &str = "AI/Enemy_Bubble_Blue_LandBattle.actionseq.root.ainb";
const SRC_BUBBLE_ACTION_AINB: &str = "AI/Enemy_BubbleBase.action.root.ainb";
const GREEN_BIG_LAND_AINB: &str = "AI/Enemy_C_BubbleGreenBig_LandBattle.actionseq.root.ainb";
const GREEN_BIG_ACTION_AINB: &str = "AI/Enemy_C_BubbleGreenBig.action.root.ainb";
const GREEN_BIG_LAND_AIN: &str = "Work/AI/Root/Enemy/Enemy_C_BubbleGreenBig_LandBattle.actionseq.root.ain";
const GREEN_BIG_ACTION_AIN: &str = "Work/AI/Root/Enemy/Enemy_C_BubbleGreenBig.action.root.ain";
const AS_QUERY: &str = "QueryASIsPlayingSame";
const STR_KIND: usize = 3;
const DISCOVER_RANGE: f32 = 12.0;
const SUB_DISCOVER_RANGE: f32 = 30.0;
const INTUITION_RANGE: f32 = 4.0;
const FULL_ANGLE: f32 = 180.0;
const VERT_CLOSE_MIN: f32 = -15.0;
const VERT_MIN: f32 = -20.0;
const GROUND_RAY_LEN: f32 = 30.0;
const APPROACH_DIST: f32 = 12.0;
const FLOAT_HEIGHT: f32 = 1.0;
const WANDER_VERB: i64 = 696_969_026;
const BATTLE_VERB: i64 = 860_217_336;
const BLUE_WANDER_ASC: &str = "Game/BSA/ActionSeqContainer/Enemy_Bubble_Blue_Wander.game__bsa__ActionSeqContainer.bgyml";
const BLUE_WANDER_AIN: &str = "AI/Enemy_Bubble_Blue_Wander.actionseq.root.ainb";
const BLUE_BOMB_COND: &str = "BSA/ConditionContainer/Enemy_Bubble_LandBattle_MoveToBombAndAction.game__bsa__ConditionContainer.bgyml";
const BLUE_WANDER_FILES: [&str; 3] = [BLUE_WANDER_ASC, BLUE_WANDER_AIN, BLUE_BOMB_COND];
const BASIC_ATTACK_MOD: &str = "AI/Bubble.action.basicattack.module.ainb";
const FLY_MOD: &str = "AI/Bubble.action.fly.module.ainb";
const REPELLED_MOD: &str = "AI/Bubble.action.interruptrepelled.module.ainb";
const GREEN_BIG_BASIC_ATTACK_MOD: &str = "AI/BubbleGreenBig.action.basicattack.module.ainb";
const GREEN_BIG_FLY_MOD: &str = "AI/BubbleGreenBig.action.fly.module.ainb";
const GREEN_BIG_REPELLED_MOD: &str = "AI/BubbleGreenBig.action.interruptrepelled.module.ainb";
const AS_PLAY: &str = "ExecuteASPlay";
const STOP_PLAY_AS: &str = "Common.ExecuteStopAndPlayAS.module";
const ONE_SHOT_AS: &str = "OneShotASPlay";
const AS_CMD: &str = "ASCommand";

pub fn base_of(g: &str) -> Option<&'static str> {
    PAIRS.iter().find(|p| p.1 == g).map(|p| p.0)
}

fn find<'a>(base: &'a [Entry], path: &str) -> Res<&'a Entry> {
    base.iter().find(|e| e.name == path).ok_or_else(|| E::Msg(format!("bubble fix: pack is missing {path}")))
}

fn pa_file(name: &str) -> String {
    format!("Component/PerimeterAnalyserParam/{name}.game__component__PerimeterAnalyserParam.bgyml")
}

fn bubble_file(name: &str) -> String {
    format!("Game/Bubble/{name}.game__enemy__Bubble.bgyml")
}

fn common_file(name: &str) -> String {
    format!("GameParameter/EnemyCommonParam/{name}.game__enemy__EnemyCommonParam.bgyml")
}

fn mov_file(name: &str) -> String {
    format!("BSA/MovementParam/{name}.game__bsa__MovementParam.bgyml")
}

fn gpt_file(name: &str) -> String {
    format!("GameParameter/GameParameterTable/{name}.engine__actor__GameParameterTable.bgyml")
}

fn land_asc_file(name: &str) -> String {
    format!("Game/BSA/ActionSeqContainer/{name}_LandBattle.game__bsa__ActionSeqContainer.bgyml")
}

fn sched_file(name: &str) -> String {
    format!("BSA/SchedulerParam/{name}.game__bsa__SchedulerParam.bgyml")
}

fn bsa_file(name: &str) -> String {
    format!("Component/BSAParam/{name}.game__component__BSAParam.bgyml")
}

fn patch_sight(sight: &mut Nd, range: f32) {
    sight.set("DiscoverAngle", Nd::F32(FULL_ANGLE));
    sight.set("DiscoverHorizontalRange", Nd::F32(range));
    sight.set("DiscoverVerticalCloseRangeMin", Nd::F32(VERT_CLOSE_MIN));
    sight.set("DiscoverVerticalRangeMin", Nd::F32(VERT_MIN));
}

fn patch_perc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    let Nd::Map(ref mut root) = by.root else {
        return Err(E::Format("bubble fix: perception root is not a map"));
    };
    let sight: &mut Nd = root.iter_mut().find(|e| e.0 == "SightParam").map(|e| &mut e.1).ok_or(E::Format("bubble fix: perception has no SightParam"))?;
    patch_sight(sight, DISCOVER_RANGE);
    let mut sub_sight: Nd = sight.clone();
    patch_sight(&mut sub_sight, SUB_DISCOVER_RANGE);
    let custom: &mut Nd = root.iter_mut().find(|e| e.0 == "CustomSightParam").map(|e| &mut e.1).ok_or(E::Format("bubble fix: perception has no CustomSightParam"))?;
    match custom.get_mut("Sub") {
        Some(existing) => patch_sight(existing, SUB_DISCOVER_RANGE),
        None => {
            custom.set("Sub", sub_sight);
        }
    }
    let intui: &mut Nd = root.iter_mut().find(|e| e.0 == "IntuitionParam").map(|e| &mut e.1).ok_or(E::Format("bubble fix: perception has no IntuitionParam"))?;
    intui.set("Range", Nd::F32(INTUITION_RANGE));
    intui.set("TrackRange", Nd::F32(INTUITION_RANGE));
    by.root.set("DefaultFilter", Nd::Str("PerceptionFilterEnemy".to_string()));
    by.root.set("DisableIfInsideEnemyForbidArea", Nd::Bool(false));
    by.root.set("NoReceiveEmitInEnemyForbidArea", Nd::Bool(false));
    by.root.set("UseIntuition", Nd::Bool(true));
    by.write()
}

fn patch_perimeter(raw: &[u8]) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    let det: &mut Nd = by.root.get_mut("DetectorList").ok_or(E::Format("bubble fix: perimeter has no DetectorList"))?;
    let ground: &mut Nd = det.get_mut("game__pa__DetectorParamGround").ok_or(E::Format("bubble fix: perimeter has no ground detector"))?;
    let Nd::Arr(checks) = ground.get_mut("GroundCheckParams").ok_or(E::Format("bubble fix: ground detector has no GroundCheckParams"))? else {
        return Err(E::Format("bubble fix: GroundCheckParams is not an array"));
    };
    let ray: &mut Nd = checks
        .iter_mut()
        .find(|n| n.get("$type") == Some(&Nd::Str("game__pa__DetectorCheckParamGroundRayCast".to_string())))
        .ok_or(E::Format("bubble fix: perimeter has no GroundRayCast check"))?;
    ray.set("GroundCheckLength", Nd::F32(GROUND_RAY_LEN));
    let ofs: &mut Nd = ray.get_mut("RayCastEndOffset").ok_or(E::Format("bubble fix: GroundRayCast has no RayCastEndOffset"))?;
    ofs.set("Y", Nd::F32(-GROUND_RAY_LEN));
    by.write()
}

fn patch_bubble_param(raw: &[u8]) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    by.root.set("$parent", Nd::Str(pk::work(SRC_BASE_BUBBLE)));
    by.root.set("FloatHeight", Nd::F32(FLOAT_HEIGHT));
    by.root.set("WanderApproachDistance", Nd::F32(APPROACH_DIST));
    by.write()
}

fn patch_common(raw: &[u8]) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    if !by.root.set("SelectIdleBrainVerbDefault", Nd::U32(WANDER_VERB as u32)) {
        return Err(E::Format("bubble fix: EnemyCommonParam has no SelectIdleBrainVerbDefault"));
    }
    by.root.set("IsDirectionAngleAttackDirection", Nd::Bool(false));
    by.root.set("IsEnableOutRoomHomePos", Nd::Bool(true));
    by.write()
}

fn rewrite_prop_cmd(a: &mut Ainb, el_name: &str, from_cmd: &str, to_cmd: &str, what: &str) -> Res<()> {
    let mut hit: usize = 0;
    for i in a.find_els(el_name) {
        if a.prop_str(i, AS_CMD) == Some(from_cmd) {
            a.set_prop_str(i, AS_CMD, to_cmd)?;
            hit += 1;
        }
    }
    if hit == 0 {
        return Err(E::Msg(format!("bubble fix: {what} lacks {el_name} {from_cmd}")));
    }
    Ok(())
}

fn patch_as_mod(raw: &[u8], from_cmd: &str, to_cmd: &str, dst: &str) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    rewrite_prop_cmd(&mut a, AS_PLAY, from_cmd, to_cmd, dst)?;
    retitle(&mut a, stem(dst));
    let errs: Vec<String> = audit(&a);
    if !errs.is_empty() {
        return Err(E::Msg(format!("bubble fix: {dst} failed audit: {}", errs.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    if Ainb::parse(&out)?.write()? != out {
        return Err(E::Msg(format!("bubble fix: {dst} does not read back")));
    }
    Ok(out)
}

fn patch_basic_attack_mod(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    rewrite_prop_cmd(&mut a, AS_PLAY, "Attack_St", "Attack", GREEN_BIG_BASIC_ATTACK_MOD)?;
    let at: Vec<usize> = a.find_els(stem(REPELLED_MOD));
    if at.is_empty() {
        return Err(E::Msg(format!("bubble fix: {GREEN_BIG_BASIC_ATTACK_MOD} lacks {}", stem(REPELLED_MOD))));
    }
    for i in at {
        rename(&mut a, i, stem(GREEN_BIG_REPELLED_MOD));
    }
    repoint(&mut a, file(REPELLED_MOD), file(GREEN_BIG_REPELLED_MOD))?;
    retitle(&mut a, stem(GREEN_BIG_BASIC_ATTACK_MOD));
    let errs: Vec<String> = audit(&a);
    if !errs.is_empty() {
        return Err(E::Msg(format!("bubble fix: {GREEN_BIG_BASIC_ATTACK_MOD} failed audit: {}", errs.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    if Ainb::parse(&out)?.write()? != out {
        return Err(E::Msg(format!("bubble fix: {GREEN_BIG_BASIC_ATTACK_MOD} does not read back")));
    }
    Ok(out)
}

fn patch_repelled_mod(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    rewrite_prop_cmd(&mut a, ONE_SHOT_AS, "Escape", "Walk", GREEN_BIG_REPELLED_MOD)?;
    rewrite_prop_cmd(&mut a, AS_PLAY, "Escape_Ed", "Walk", GREEN_BIG_REPELLED_MOD)?;
    retitle(&mut a, stem(GREEN_BIG_REPELLED_MOD));
    let errs: Vec<String> = audit(&a);
    if !errs.is_empty() {
        return Err(E::Msg(format!("bubble fix: {GREEN_BIG_REPELLED_MOD} failed audit: {}", errs.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    if Ainb::parse(&out)?.write()? != out {
        return Err(E::Msg(format!("bubble fix: {GREEN_BIG_REPELLED_MOD} does not read back")));
    }
    Ok(out)
}

fn patch_land_ainb(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let mut hit: usize = 0;
    for i in a.find_els(AS_QUERY) {
        if a.in_str(i, AS_CMD) == Some("AppearOneTime") {
            let g: usize = a.find_in(i, STR_KIND, AS_CMD).ok_or(E::Format("bubble fix: QueryASIsPlayingSame lacks ASCommand input"))?;
            let off: u32 = a.pool.add("Walk");
            a.set_in_val(STR_KIND, g, &off.to_le_bytes())?;
            hit += 1;
        }
    }
    if hit == 0 {
        return Err(E::Format("bubble fix: LandBattle lacks QueryASIsPlayingSame AppearOneTime"));
    }
    retitle(&mut a, stem(GREEN_BIG_LAND_AINB));
    let errs: Vec<String> = audit(&a);
    if !errs.is_empty() {
        return Err(E::Msg(format!("bubble fix: {GREEN_BIG_LAND_AINB} failed audit: {}", errs.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    if Ainb::parse(&out)?.write()? != out {
        return Err(E::Msg(format!("bubble fix: {GREEN_BIG_LAND_AINB} does not read back")));
    }
    Ok(out)
}

fn patch_action_ainb(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    rewrite_prop_cmd(&mut a, AS_PLAY, "Find", "Walk", GREEN_BIG_ACTION_AINB)?;
    rewrite_prop_cmd(&mut a, STOP_PLAY_AS, "AppearOneTime", "Walk", GREEN_BIG_ACTION_AINB)?;
    rewrite_prop_cmd(&mut a, ONE_SHOT_AS, "Appear", "Walk", GREEN_BIG_ACTION_AINB)?;
    for (old, new) in [
        (BASIC_ATTACK_MOD, GREEN_BIG_BASIC_ATTACK_MOD),
        (FLY_MOD, GREEN_BIG_FLY_MOD),
        (REPELLED_MOD, GREEN_BIG_REPELLED_MOD),
    ] {
        let at: Vec<usize> = a.find_els(stem(old));
        if at.is_empty() {
            return Err(E::Msg(format!("bubble fix: {GREEN_BIG_ACTION_AINB} lacks {}", stem(old))));
        }
        for i in at {
            rename(&mut a, i, stem(new));
        }
        repoint(&mut a, file(old), file(new))?;
    }
    retitle(&mut a, stem(GREEN_BIG_ACTION_AINB));
    let errs: Vec<String> = audit(&a);
    if !errs.is_empty() {
        return Err(E::Msg(format!("bubble fix: {GREEN_BIG_ACTION_AINB} failed audit: {}", errs.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    if Ainb::parse(&out)?.write()? != out {
        return Err(E::Msg(format!("bubble fix: {GREEN_BIG_ACTION_AINB} does not read back")));
    }
    Ok(out)
}

fn movement_param() -> Res<Vec<u8>> {
    let f = |k: &str, v: f32| -> (String, Nd) { (k.to_string(), Nd::F32(v)) };
    let b = |k: &str, v: bool| -> (String, Nd) { (k.to_string(), Nd::Bool(v)) };
    let root: Nd = Nd::Map(vec![
        f("AngularVelReduceRatioNormal", 0.45),
        f("AngularVelReduceRatioStrong", 0.2),
        f("AngularVelReduceRatioWeak", 0.7),
        f("DashRotateSpeed", 180.0),
        f("DashRotateSpeedApproachRatio", 1.0),
        f("DashSpeed", 8.4),
        f("DashSpeedApproachRatio", 0.1),
        f("EscapeRotateSpeed", 600.0),
        f("EscapeSpeed", 9.0),
        f("JogRotateSpeed", 240.0),
        f("JogRotateSpeedApproachRatio", 1.0),
        f("JogSpeed", 4.2),
        f("JogSpeedApproachRatio", 0.1),
        f("LiftWalkSpeed", 1.5),
        f("LinearVelReduceRatioNormal", 0.1),
        f("LinearVelReduceRatioStrong", 0.05),
        f("LinearVelReduceRatioWeak", 0.7),
        f("LinearVelUpReduceRatio", -1.0),
        f("PeVaActiveRange", 2.0),
        f("PeVaActiveRangeWait", 1.0),
        b("PeVaAvoidAimTerror", false),
        b("PeVaAvoidFire", false),
        f("PeVaAvoidVecMultiSpeedRatio", 0.0),
        f("PeVaAvoidVectorAddRatio", 0.28),
        f("PeVaIgnoreAngleToDesiredForward", 120.0),
        f("PeVaInactiveVerticalRange", 3.0),
        f("PeVaXZSpacing", 2.0),
        f("RotateSpeed", 900.0),
        f("RunRotateSpeed", 240.0),
        f("RunRotateSpeedApproachRatio", 1.0),
        f("RunSpeed", 6.5),
        f("RunSpeedApproachRatio", 0.5),
        f("SpecialMoveRotateSpeed", 240.0),
        f("SpecialMoveSpeed", 3.0),
        f("StrafeSpeed", 3.0),
        b("UsePerceptionAvoidance", false),
        f("WalkBackwardsRotateSpeed", 450.0),
        f("WalkBackwardsSpeed", -3.0),
        f("WalkRotateSpeed", 240.0),
        f("WalkRotateSpeedApproachRatio", 1.0),
        f("WalkSpeed", 1.5),
        f("WalkSpeedApproachRatio", 0.1),
    ]);
    By { root, version: 7, big: false }.write()
}

fn patch_gpt(raw: &[u8], comps: &[(&str, String)]) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    let c: &mut Nd = by.root.get_mut("Components").ok_or(E::Format("bubble fix: GameParameterTable has no Components"))?;
    for (k, v) in comps {
        c.set(k, Nd::Str(v.clone()));
    }
    by.write()
}

fn patch_land_asc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    let Nd::Arr(seqs) = by.root.get_mut("ActionSeqs").ok_or(E::Format("bubble fix: ActionSeqContainer has no ActionSeqs"))? else {
        return Err(E::Format("bubble fix: ActionSeqs is not an array"));
    };
    let first: &mut Nd = seqs.first_mut().ok_or(E::Format("bubble fix: ActionSeqs is empty"))?;
    first.set("AinPath", Nd::Str(GREEN_BIG_LAND_AIN.to_string()));
    by.write()
}

fn verb_id(n: &Nd) -> Option<i64> {
    match n.get("BrainVerb") {
        Some(Nd::I32(v)) => Some(i64::from(*v)),
        Some(Nd::U32(v)) => Some(i64::from(*v)),
        Some(Nd::I64(v)) => Some(*v),
        _ => None,
    }
}

fn patch_scheduler(raw: &[u8], land_path: &str) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    let Nd::Arr(verbs) = by.root.get_mut("BrainVerbs").ok_or(E::Format("bubble fix: SchedulerParam has no BrainVerbs"))? else {
        return Err(E::Format("bubble fix: BrainVerbs is not an array"));
    };
    let wander: &mut Nd = verbs
        .iter_mut()
        .find(|n| verb_id(n) == Some(WANDER_VERB))
        .ok_or(E::Format("bubble fix: SchedulerParam has no Wander verb"))?;
    wander.set("ActionSeqContainer", Nd::Str(pk::work(BLUE_WANDER_ASC)));
    let battle: &mut Nd = verbs
        .iter_mut()
        .find(|n| verb_id(n) == Some(BATTLE_VERB))
        .ok_or(E::Format("bubble fix: SchedulerParam has no LandBattle verb"))?;
    battle.set("ActionSeqContainer", Nd::Str(pk::work(land_path)));
    by.write()
}

fn patch_bsa(raw: &[u8], sched_path: &str) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    by.root.set("SchedulerParamPath", Nd::Str(pk::work(sched_path)));
    by.root.set("ActionSlotMainAin", Nd::Str(GREEN_BIG_ACTION_AIN.to_string()));
    by.write()
}

pub fn build_with(base: &[Entry], extra: &[Entry], global: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(E::Msg(format!("bubble copy: the {from} pack already holds files named {class}")));
    }
    if base_of(class) != Some(from) {
        return Err(E::Msg(format!("bubble copy: unknown class {class}")));
    }
    let mut out: Vec<Entry> = base.to_vec();
    let src_perc: String = if class == BLUE { SRC_PERC_BASE.to_string() } else { pk::perception_file(from) };
    let dst_perc: String = pk::perception_file(class);
    out.push(Entry { name: dst_perc.clone(), data: patch_perc(&find(base, &src_perc)?.data)? });
    let dst_pa: String = pa_file(class);
    out.push(Entry { name: dst_pa.clone(), data: patch_perimeter(&find(base, SRC_PA)?.data)? });
    let mut comps: Vec<(&str, String)> = vec![(REF, format!("?{dst_perc}")), (PA_REF, format!("?{dst_pa}"))];
    if class == WHITE {
        let dst_bub: String = bubble_file(class);
        out.push(Entry { name: dst_bub.clone(), data: patch_bubble_param(&find(base, &bubble_file(from))?.data)? });
        let dst_com: String = common_file(class);
        out.push(Entry { name: dst_com.clone(), data: patch_common(&find(base, &common_file(from))?.data)? });
        let dst_gpt: String = gpt_file(class);
        out.push(Entry {
            name: dst_gpt.clone(),
            data: patch_gpt(
                &find(base, &gpt_file(from))?.data,
                &[("BubbleBaseParam", format!("?{dst_bub}")), ("EnemyCommonParam", format!("?{dst_com}"))],
            )?,
        });
        comps.push((GPT_REF, format!("?{dst_gpt}")));
    } else if class == BLUE {
        let dst_bub: String = bubble_file(class);
        out.push(Entry { name: dst_bub.clone(), data: patch_bubble_param(&find(base, SRC_BASE_BUBBLE)?.data)? });
        let dst_gpt: String = gpt_file(class);
        out.push(Entry { name: dst_gpt.clone(), data: patch_gpt(&find(base, &gpt_file(from))?.data, &[("BubbleBaseParam", format!("?{dst_bub}"))])? });
        comps.push((GPT_REF, format!("?{dst_gpt}")));
    } else if class == GREEN_BIG {
        for p in BLUE_WANDER_FILES {
            if !out.iter().any(|e| e.name == p) {
                out.push(find(extra, p)?.clone());
            }
        }
        let dst_bub: String = bubble_file(class);
        out.push(Entry { name: dst_bub.clone(), data: patch_bubble_param(&find(base, &bubble_file(from))?.data)? });
        out.push(Entry {
            name: GREEN_BIG_BASIC_ATTACK_MOD.to_string(),
            data: patch_basic_attack_mod(&find(base, BASIC_ATTACK_MOD)?.data)?,
        });
        out.push(Entry {
            name: GREEN_BIG_FLY_MOD.to_string(),
            data: patch_as_mod(&find(base, FLY_MOD)?.data, "AppearOneTime", "Walk", GREEN_BIG_FLY_MOD)?,
        });
        out.push(Entry {
            name: GREEN_BIG_REPELLED_MOD.to_string(),
            data: patch_repelled_mod(&find(global, REPELLED_MOD)?.data)?,
        });
        out.push(Entry { name: GREEN_BIG_LAND_AINB.to_string(), data: patch_land_ainb(&find(global, SRC_BLUE_LAND_AINB)?.data)? });
        out.push(Entry { name: GREEN_BIG_ACTION_AINB.to_string(), data: patch_action_ainb(&find(global, SRC_BUBBLE_ACTION_AINB)?.data)? });
        let dst_com: String = common_file(class);
        out.push(Entry { name: dst_com.clone(), data: patch_common(&find(base, &common_file(from))?.data)? });
        let dst_mov: String = mov_file(class);
        out.push(Entry { name: dst_mov.clone(), data: movement_param()? });
        let dst_gpt: String = gpt_file(class);
        out.push(Entry {
            name: dst_gpt.clone(),
            data: patch_gpt(
                &find(base, &gpt_file(from))?.data,
                &[
                    ("BubbleBaseParam", format!("?{dst_bub}")),
                    ("EnemyCommonParam", format!("?{dst_com}")),
                    ("MovementParam", format!("?{dst_mov}")),
                ],
            )?,
        });
        let dst_asc: String = land_asc_file(class);
        out.push(Entry { name: dst_asc.clone(), data: patch_land_asc(&find(base, SRC_LAND_ASC)?.data)? });
        let dst_sched: String = sched_file(class);
        out.push(Entry { name: dst_sched.clone(), data: patch_scheduler(&find(base, &sched_file(from))?.data, &dst_asc)? });
        let dst_bsa: String = bsa_file(class);
        out.push(Entry { name: dst_bsa.clone(), data: patch_bsa(&find(base, &bsa_file(from))?.data, &dst_sched)? });
        comps.push((GPT_REF, format!("?{dst_gpt}")));
        comps.push((BSA_REF, format!("?{dst_bsa}")));
    }
    out.push(Entry { name: pk::actor_file(class), data: pk::actor_param_with(from, &comps)? });
    Ok(out)
}

pub fn build(base: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    build_with(base, &[], &[], from, class)
}

pub fn placed(rf: &mut Rf, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[WHITE, GREEN_BIG, BLUE])
}

fn sized_copy(rst: &Rst, out_es: &[Entry], near: &[(String, usize)], dst: &str, sample: &str) -> Res<(String, u32)> {
    let data: &[u8] = &find(out_es, dst)?.data;
    let mut base_peers: Vec<(String, usize)> = near.to_vec();
    if !base_peers.iter().any(|p| p.0 == sample) {
        if let Some(sz) = rst.get(sample) {
            base_peers.push((sample.to_string(), data.len().min(sz as usize)));
        }
    }
    let sz: u32 = file_size(rst, &base_peers, dst, data.len())?;
    Ok((dst.to_string(), sz))
}

pub fn stage(rf: &mut Rf, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str]) -> Res<Made> {
    let (blue_entries, global_entries): (Vec<Entry>, Vec<Entry>) = if classes.contains(&GREEN_BIG) {
        let bz: Vec<u8> = match have(&pk::pack_of(BLUE_BASE)) {
            Some(z) => z,
            None => rf.read(&pk::pack_of(BLUE_BASE))?,
        };
        let b_es: Vec<Entry> = crate::sarc::parse(&rf.zs.decompress(&bz)?)?;
        let g_es: Vec<Entry> = crate::sarc::parse(&rf.read_zs(GLOBAL)?)?;
        (b_es, g_es)
    } else {
        (Vec::new(), Vec::new())
    };
    let mut m: Made = Made::default();
    let (iraw, iid): (Vec<u8>, u32) = pk::current(rf, have, crate::pickup_pack::rows::ACTOR_INFO)?;
    let (graw, gid): (Vec<u8>, u32) = pk::current(rf, have, crate::pickup_pack::rows::GAME_ACTOR_INFO)?;
    let (traw, tid): (Vec<u8>, u32) = pk::current(rf, have, crate::pickup_pack::tag::TAG)?;
    let mut info: By = By::parse(&iraw)?;
    let mut game: By = By::parse(&graw)?;
    let mut tag: crate::pickup_pack::tag::Table = crate::pickup_pack::tag::Table::parse(&traw)?;
    for c in classes {
        let from: &str = base_of(c).ok_or_else(|| E::Msg(format!("bubble copy: unknown class {c}")))?;
        if rf.has(&pk::pack_of(c))? {
            return Err(E::Msg(format!("bubble copy: the game already ships {c}")));
        }
        let bz: Vec<u8> = match have(&pk::pack_of(from)) {
            Some(z) => z,
            None => rf.read(&pk::pack_of(from))?,
        };
        let braw: Vec<u8> = rf.zs.decompress(&bz)?;
        let base: Vec<Entry> = crate::sarc::parse(&braw)?;
        let pid: u32 = crate::flow_locations::dict_id(&bz).unwrap_or(crate::pickup_pack::PACK_DICT);
        let near: Vec<(String, usize)> = base.iter().chain(global_entries.iter()).map(|e| (e.name.clone(), e.data.len())).collect();
        let out_es: Vec<Entry> = build_with(&base, &blue_entries, &global_entries, from, c)?;
        let raw: Vec<u8> = crate::sarc::write(&out_es)?;
        let own: String = pk::actor_file(c);
        m.sizes.push((own.clone(), file_size(rst, &near, &own, find(&out_es, &own)?.data.len())?));
        let src_perc: String = if *c == BLUE { SRC_PERC_BASE.to_string() } else { pk::perception_file(from) };
        m.sizes.push(sized_copy(rst, &out_es, &near, &pk::perception_file(c), &src_perc)?);
        m.sizes.push(sized_copy(rst, &out_es, &near, &pa_file(c), SRC_PA)?);
        if *c == WHITE {
            m.sizes.push(sized_copy(rst, &out_es, &near, &bubble_file(c), &bubble_file(from))?);
            m.sizes.push(sized_copy(rst, &out_es, &near, &common_file(c), &common_file(from))?);
            m.sizes.push(sized_copy(rst, &out_es, &near, &gpt_file(c), &gpt_file(from))?);
        } else if *c == BLUE {
            m.sizes.push(sized_copy(rst, &out_es, &near, &bubble_file(c), SRC_BASE_BUBBLE)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, &gpt_file(c), &gpt_file(from))?);
        } else if *c == GREEN_BIG {
            m.sizes.push(sized_copy(rst, &out_es, &near, &bubble_file(c), &bubble_file(from))?);
            m.sizes.push(sized_copy(rst, &out_es, &near, &common_file(c), &common_file(from))?);
            let mov_sz: u32 = rst.get(SRC_MOV).ok_or(E::Format("bubble copy: MovementParam has no size table entry"))?;
            m.sizes.push((mov_file(c), mov_sz));
            m.sizes.push(sized_copy(rst, &out_es, &near, &gpt_file(c), &gpt_file(from))?);
            m.sizes.push(sized_copy(rst, &out_es, &near, &land_asc_file(c), SRC_LAND_ASC)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, GREEN_BIG_BASIC_ATTACK_MOD, BASIC_ATTACK_MOD)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, GREEN_BIG_FLY_MOD, FLY_MOD)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, GREEN_BIG_REPELLED_MOD, REPELLED_MOD)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, GREEN_BIG_LAND_AINB, SRC_BLUE_LAND_AINB)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, GREEN_BIG_ACTION_AINB, SRC_BUBBLE_ACTION_AINB)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, &sched_file(c), &sched_file(from))?);
            m.sizes.push(sized_copy(rst, &out_es, &near, &bsa_file(c), &bsa_file(from))?);
        }
        for e in out_es.iter().filter(|e| rst.get(&e.name).is_some()) {
            let was: usize = base.iter().chain(blue_entries.iter()).find(|b| b.name == e.name).map(|b| b.data.len()).unwrap_or(e.data.len());
            if e.data.len() > was {
                m.grown.push((e.name.clone(), was, e.data.len()));
            }
        }
        m.sizes.push((pk::pack_of(c), crate::pickup_pack::sizes::pack_size(raw.len())?));
        m.outs.push(Out { path: pk::pack_of(c), z: crate::zs::compress_raw(&raw, Some(pid))?, old: 0, new: raw.len() });
        pk::rows(&mut info, &mut game, from, c, braw.len(), raw.len())?;
        pk::tags(&mut tag, from, c)?;
    }
    for (p, y, old, id) in [(crate::pickup_pack::rows::ACTOR_INFO, &info, iraw.len(), iid), (crate::pickup_pack::rows::GAME_ACTOR_INFO, &game, graw.len(), gid)] {
        let out: Vec<u8> = y.write()?;
        m.outs.push(Out { path: p.to_string(), z: crate::zs::compress_raw(&out, Some(id))?, old, new: out.len() });
    }
    let tout: Vec<u8> = tag.write()?;
    m.outs.push(Out { path: crate::pickup_pack::tag::TAG.to_string(), z: crate::zs::compress_raw(&tout, Some(tid))?, old: traw.len(), new: tout.len() });
    Ok(m)
}

pub fn write(rf: &mut Rf, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    if classes.is_empty() {
        return Ok(0);
    }
    let root: PB = pack.work.join("romfs");
    if rst.is_none() {
        *rst = Some(rsizetable::load(rf)?);
    }
    let t: &mut Rst = rst.as_mut().ok_or(E::Format("bubble copy: no size table"))?;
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
    use super::*;
    use crate::sarc;

    fn game() -> Option<Rf> {
        let p: PB = PB::from(std::env::var_os("OOTRR_ROMFS")?);
        Rf::open(&p).ok()
    }

    #[test]
    fn bubble_pack_patches_update_perception_on_custom_copies() {
        let Some(mut rf) = game() else {
            return;
        };
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &|_| None, &rst, &[WHITE, GREEN_BIG, BLUE]).unwrap();

        let w_out: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(WHITE)).unwrap();
        let w_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&w_out.z).unwrap()).unwrap();
        let w_by: By = By::parse(&w_es.iter().find(|e| e.name == pk::perception_file(WHITE)).unwrap().data).unwrap();
        assert_eq!(w_by.root.get("DefaultFilter"), Some(&Nd::Str("PerceptionFilterEnemy".to_string())));
        assert_eq!(w_by.root.get("DisableIfInsideEnemyForbidArea"), Some(&Nd::Bool(false)));
        assert_eq!(w_by.root.get("NoReceiveEmitInEnemyForbidArea"), Some(&Nd::Bool(false)));
        assert_eq!(w_by.root.get("SightParam").and_then(|n| n.get("DiscoverHorizontalRange")), Some(&Nd::F32(DISCOVER_RANGE)));
        assert_eq!(w_by.root.get("SightParam").and_then(|n| n.get("DiscoverVerticalCloseRangeMin")), Some(&Nd::F32(VERT_CLOSE_MIN)));
        assert_eq!(w_by.root.get("CustomSightParam").and_then(|n| n.get("Sub")).and_then(|n| n.get("DiscoverAngle")), Some(&Nd::F32(FULL_ANGLE)));
        assert_eq!(w_by.root.get("CustomSightParam").and_then(|n| n.get("Sub")).and_then(|n| n.get("DiscoverHorizontalRange")), Some(&Nd::F32(SUB_DISCOVER_RANGE)));
        assert_eq!(w_by.root.get("CustomSightParam").and_then(|n| n.get("Sub")).and_then(|n| n.get("DiscoverVerticalCloseRangeMin")), Some(&Nd::F32(VERT_CLOSE_MIN)));
        assert_eq!(w_by.root.get("IntuitionParam").and_then(|n| n.get("Range")), Some(&Nd::F32(INTUITION_RANGE)));
        let w_bub: By = By::parse(&w_es.iter().find(|e| e.name == bubble_file(WHITE)).unwrap().data).unwrap();
        assert_eq!(w_bub.root.get("BubbleType"), Some(&Nd::U32(514_191_206)));
        assert_eq!(w_bub.root.get("FloatHeight"), Some(&Nd::F32(FLOAT_HEIGHT)));
        assert_eq!(w_bub.root.get("WanderApproachDistance"), Some(&Nd::F32(APPROACH_DIST)));
        let w_com: By = By::parse(&w_es.iter().find(|e| e.name == common_file(WHITE)).unwrap().data).unwrap();
        assert_eq!(w_com.root.get("SelectIdleBrainVerbDefault"), Some(&Nd::U32(WANDER_VERB as u32)));
        assert_eq!(w_com.root.get("IsEnableOutRoomHomePos"), Some(&Nd::Bool(true)));
        let w_gpt: By = By::parse(&w_es.iter().find(|e| e.name == gpt_file(WHITE)).unwrap().data).unwrap();
        assert_eq!(w_gpt.root.get("Components").and_then(|n| n.get("BubbleBaseParam")), Some(&Nd::Str(format!("?{}", bubble_file(WHITE)))));
        assert_eq!(w_gpt.root.get("Components").and_then(|n| n.get("EnemyCommonParam")), Some(&Nd::Str(format!("?{}", common_file(WHITE)))));

        let g_out: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(GREEN_BIG)).unwrap();
        let g_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&g_out.z).unwrap()).unwrap();
        let g_by: By = By::parse(&g_es.iter().find(|e| e.name == pk::perception_file(GREEN_BIG)).unwrap().data).unwrap();
        assert_eq!(g_by.root.get("DefaultFilter"), Some(&Nd::Str("PerceptionFilterEnemy".to_string())));
        assert_eq!(g_by.root.get("DisableIfInsideEnemyForbidArea"), Some(&Nd::Bool(false)));
        assert_eq!(g_by.root.get("SightParam").and_then(|n| n.get("DiscoverAngle")), Some(&Nd::F32(FULL_ANGLE)));
        assert_eq!(g_by.root.get("CustomSightParam").and_then(|n| n.get("Sub")).and_then(|n| n.get("DiscoverAngle")), Some(&Nd::F32(FULL_ANGLE)));
        assert_eq!(g_by.root.get("CustomSightParam").and_then(|n| n.get("Sub")).and_then(|n| n.get("DiscoverHorizontalRange")), Some(&Nd::F32(SUB_DISCOVER_RANGE)));
        assert_eq!(g_by.root.get("IntuitionParam").and_then(|n| n.get("Range")), Some(&Nd::F32(INTUITION_RANGE)));
        assert_eq!(g_by.root.get("UseIntuition"), Some(&Nd::Bool(true)));
        let g_com: By = By::parse(&g_es.iter().find(|e| e.name == common_file(GREEN_BIG)).unwrap().data).unwrap();
        assert_eq!(g_com.root.get("SelectIdleBrainVerbDefault"), Some(&Nd::U32(WANDER_VERB as u32)));
        let g_bub: By = By::parse(&g_es.iter().find(|e| e.name == bubble_file(GREEN_BIG)).unwrap().data).unwrap();
        assert_eq!(g_bub.root.get("$parent"), Some(&Nd::Str(pk::work(SRC_BASE_BUBBLE))));
        assert_eq!(g_bub.root.get("BubbleType"), Some(&Nd::U32(4_207_945_946)));
        assert_eq!(g_bub.root.get("FloatHeight"), Some(&Nd::F32(FLOAT_HEIGHT)));
        assert_eq!(g_bub.root.get("WanderApproachDistance"), Some(&Nd::F32(APPROACH_DIST)));
        let g_asc: By = By::parse(&g_es.iter().find(|e| e.name == land_asc_file(GREEN_BIG)).unwrap().data).unwrap();
        assert_eq!(
            g_asc.root.get("ActionSeqs").and_then(|n| match n {
                Nd::Arr(v) => v.first(),
                _ => None,
            }).and_then(|n| n.get("AinPath")),
            Some(&Nd::Str(GREEN_BIG_LAND_AIN.to_string()))
        );
        let g_bsa: By = By::parse(&g_es.iter().find(|e| e.name == bsa_file(GREEN_BIG)).unwrap().data).unwrap();
        assert_eq!(g_bsa.root.get("ActionSlotMainAin"), Some(&Nd::Str(GREEN_BIG_ACTION_AIN.to_string())));
        let g_land: Ainb = Ainb::parse(&g_es.iter().find(|e| e.name == GREEN_BIG_LAND_AINB).unwrap().data).unwrap();
        assert!(audit(&g_land).is_empty());
        assert!(!g_land.find_els(AS_QUERY).into_iter().any(|i| g_land.in_str(i, AS_CMD) == Some("AppearOneTime")));
        let g_act: Ainb = Ainb::parse(&g_es.iter().find(|e| e.name == GREEN_BIG_ACTION_AINB).unwrap().data).unwrap();
        assert!(audit(&g_act).is_empty());
        assert!(!g_act.find_els(AS_PLAY).into_iter().any(|i| g_act.prop_str(i, AS_CMD) == Some("Find")));
        for i in 0..g_act.els.len() {
            assert_ne!(g_act.prop_str(i, AS_CMD), Some("AppearOneTime"), "el {i} still plays AppearOneTime");
            assert_ne!(g_act.prop_str(i, AS_CMD), Some("Appear"), "el {i} still plays Appear");
            for g in g_act.input_ids(i, STR_KIND) {
                if let Some(inp) = g_act.input(STR_KIND, g) {
                    let k: &str = g_act.s(inp.name);
                    assert_ne!(g_act.in_str(i, k), Some("AppearOneTime"), "el {i} input {k} still has AppearOneTime");
                    assert_ne!(g_act.in_str(i, k), Some("Appear"), "el {i} input {k} still has Appear");
                }
            }
        }
        assert!(g_act.find_els(stem(BASIC_ATTACK_MOD)).is_empty());
        assert!(g_act.find_els(stem(FLY_MOD)).is_empty());
        assert!(g_act.find_els(stem(REPELLED_MOD)).is_empty());
        assert!(!g_act.find_els(stem(GREEN_BIG_BASIC_ATTACK_MOD)).is_empty());
        assert!(!g_act.find_els(stem(GREEN_BIG_FLY_MOD)).is_empty());
        assert!(!g_act.find_els(stem(GREEN_BIG_REPELLED_MOD)).is_empty());
        let g_act_files: Vec<&str> = super::super::floormaster_mini::files(&g_act);
        assert!(g_act_files.contains(&file(GREEN_BIG_BASIC_ATTACK_MOD)));
        assert!(g_act_files.contains(&file(GREEN_BIG_FLY_MOD)));
        assert!(g_act_files.contains(&file(GREEN_BIG_REPELLED_MOD)));
        assert!(!g_act_files.contains(&file(BASIC_ATTACK_MOD)));
        assert!(!g_act_files.contains(&file(FLY_MOD)));
        assert!(!g_act_files.contains(&file(REPELLED_MOD)));
        let g_atk: Ainb = Ainb::parse(&g_es.iter().find(|e| e.name == GREEN_BIG_BASIC_ATTACK_MOD).unwrap().data).unwrap();
        assert!(audit(&g_atk).is_empty());
        assert!(!g_atk.find_els(AS_PLAY).into_iter().any(|i| g_atk.prop_str(i, AS_CMD) == Some("Attack_St")));
        assert!(g_atk.find_els(stem(REPELLED_MOD)).is_empty());
        assert!(!g_atk.find_els(stem(GREEN_BIG_REPELLED_MOD)).is_empty());
        let g_atk_files: Vec<&str> = super::super::floormaster_mini::files(&g_atk);
        assert!(g_atk_files.contains(&file(GREEN_BIG_REPELLED_MOD)));
        assert!(!g_atk_files.contains(&file(REPELLED_MOD)));
        let g_rep: Ainb = Ainb::parse(&g_es.iter().find(|e| e.name == GREEN_BIG_REPELLED_MOD).unwrap().data).unwrap();
        assert!(audit(&g_rep).is_empty());
        assert!(!g_rep.find_els(ONE_SHOT_AS).into_iter().any(|i| g_rep.prop_str(i, AS_CMD) == Some("Escape")));
        assert!(!g_rep.find_els(AS_PLAY).into_iter().any(|i| g_rep.prop_str(i, AS_CMD) == Some("Escape_Ed")));
        let g_fly: Ainb = Ainb::parse(&g_es.iter().find(|e| e.name == GREEN_BIG_FLY_MOD).unwrap().data).unwrap();
        assert!(audit(&g_fly).is_empty());
        assert!(!g_fly.find_els(AS_PLAY).into_iter().any(|i| g_fly.prop_str(i, AS_CMD) == Some("AppearOneTime")));
        let g_base: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(GREEN_BIG_BASE)).unwrap()).unwrap();
        for b in &g_base {
            let got: &Entry = g_es.iter().find(|e| e.name == b.name).unwrap();
            assert_eq!(got.data, b.data, "vanilla shared path mutated: {}", b.name);
        }
        assert!(m.grown.is_empty(), "unexpected grown vanilla files: {:?}", m.grown);
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_BASIC_ATTACK_MOD));
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_FLY_MOD));
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_REPELLED_MOD));
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_LAND_AINB));
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_ACTION_AINB));
        let g_sched: By = By::parse(&g_es.iter().find(|e| e.name == sched_file(GREEN_BIG)).unwrap().data).unwrap();
        let g_wander: Option<&Nd> = g_sched.root.get("BrainVerbs").and_then(|n| match n {
            Nd::Arr(v) => v.iter().find(|b| verb_id(b) == Some(WANDER_VERB)),
            _ => None,
        });
        assert_eq!(g_wander.and_then(|n| n.get("ActionSeqContainer")), Some(&Nd::Str(pk::work(BLUE_WANDER_ASC))));
        assert!(BLUE_WANDER_FILES.iter().all(|p| g_es.iter().any(|e| e.name == *p)));
        let gw_ain: crate::ainb::Ainb = crate::ainb::Ainb::parse(&g_es.iter().find(|e| e.name == BLUE_WANDER_AIN).unwrap().data).unwrap();
        assert!(crate::ainb::audit(&gw_ain).is_empty());

        let b_out: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(BLUE)).unwrap();
        let b_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&b_out.z).unwrap()).unwrap();
        let b_perc: By = By::parse(&b_es.iter().find(|e| e.name == pk::perception_file(BLUE)).unwrap().data).unwrap();
        assert_eq!(b_perc.root.get("DefaultFilter"), Some(&Nd::Str("PerceptionFilterEnemy".to_string())));
        assert_eq!(b_perc.root.get("SightParam").and_then(|n| n.get("DiscoverVerticalCloseRangeMin")), Some(&Nd::F32(VERT_CLOSE_MIN)));
        assert_eq!(b_perc.root.get("CustomSightParam").and_then(|n| n.get("Sub")).and_then(|n| n.get("DiscoverAngle")), Some(&Nd::F32(FULL_ANGLE)));
        assert_eq!(b_perc.root.get("IntuitionParam").and_then(|n| n.get("Range")), Some(&Nd::F32(INTUITION_RANGE)));
        let b_bub: By = By::parse(&b_es.iter().find(|e| e.name == bubble_file(BLUE)).unwrap().data).unwrap();
        assert_eq!(b_bub.root.get("FloatHeight"), Some(&Nd::F32(FLOAT_HEIGHT)));
        assert_eq!(b_bub.root.get("WanderApproachDistance"), Some(&Nd::F32(APPROACH_DIST)));

        assert!(pk::sized(&mut rf, &mut rst, &m).unwrap() >= m.sizes.len());
        for (p, sz) in &m.sizes {
            assert_eq!(rst.get(p), Some(*sz), "missing rsize for {p}");
        }
    }
}
