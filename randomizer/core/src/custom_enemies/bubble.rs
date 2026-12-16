use super::floormaster_mini::{file, rename, repoint, stem};
use super::leevers::GLOBAL;
use crate::custom_enemies::readback as rb;
use crate::ainb::{retitle, Ainb};
use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::pack::{bsa_file, common_file, land_asc_file, sched_file, table_file as gpt_file, verb_id};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::modpack::Pack;
use crate::pickup_pack::sizes::file_size;
use crate::romfs::Romfs as Rf;
use crate::rsizetable::Rst;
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
const VOL_STATS_REF: &str = "VolumeStatsUserRef";
const SRC_PERC_BASE: &str = "Component/PerceptionReceiverParam/Enemy_BubbleBase.game__component__PerceptionReceiverParam.bgyml";
const SRC_PA: &str = "Component/PerimeterAnalyserParam/Enemy_Bubble_Blue.game__component__PerimeterAnalyserParam.bgyml";
const SRC_VOL_STATS: &str = "Component/VolumeStatsUserParam/Enemy.game__component__VolumeStatsUserParam.bgyml";
const SRC_BASE_BUBBLE: &str = "Game/Bubble/Enemy_BubbleBase.game__enemy__Bubble.bgyml";
const SRC_WHITE_MOV: &str = "BSA/MovementParam/Enemy_Bubble_White.game__bsa__MovementParam.bgyml";
const SRC_WHITE_LAND_ASC: &str = "Game/BSA/ActionSeqContainer/Enemy_Bubble_White_LandBattle.game__bsa__ActionSeqContainer.bgyml";
const SRC_BLUE_LAND_AIN: &str = "Work/AI/Root/Enemy/Enemy_Bubble_Blue_LandBattle.actionseq.root.ain";
const SRC_BLUE_LAND_AINB: &str = "AI/Enemy_Bubble_Blue_LandBattle.actionseq.root.ainb";
const SRC_BUBBLE_ACTION_AINB: &str = "AI/Enemy_BubbleBase.action.root.ainb";
const GREEN_BIG_LAND_AINB: &str = "AI/Enemy_C_BubbleGreenBig_LandBattle.actionseq.root.ainb";
const GREEN_BIG_ACTION_AINB: &str = "AI/Enemy_C_BubbleGreenBig.action.root.ainb";
const GREEN_BIG_LAND_AIN: &str = "Work/AI/Root/Enemy/Enemy_C_BubbleGreenBig_LandBattle.actionseq.root.ain";
const GREEN_BIG_ACTION_AIN: &str = "Work/AI/Root/Enemy/Enemy_C_BubbleGreenBig.action.root.ain";
const AS_QUERY: &str = "QueryASIsPlayingSame";
const STR_KIND: usize = 3;
const DISCOVER_RANGE: f32 = 12.0;
const SUB_DISCOVER_RANGE: f32 = 18.0;
const TRACK_RANGE: f32 = 20.0;
const INTUITION_RANGE: f32 = 4.0;
const FULL_ANGLE: f32 = 180.0;
const VERT_CLOSE_MIN: f32 = -15.0;
const VERT_MIN: f32 = -20.0;
const GROUND_RAY_LEN: f32 = 30.0;
const APPROACH_DIST: f32 = 12.0;
const FLOAT_HEIGHT: f32 = 1.0;
const CHANCE_TIME: f32 = 60.0;
const ESCAPE_TIME: f32 = 60.0;
const TOO_FAR_DIST: f32 = 28.0;
const MOVE_CIRCLE_RADIUS: f32 = 3.5;
const MOVE_ROT_ANGLE: f32 = 80.0;
const FLOATING_CHASE_SPEED: f32 = 2.75;
const WANDER_VERB: i64 = 696_969_026;
const BATTLE_VERB: i64 = 860_217_336;
const PATROL_VERB: i64 = 318_599_566;
#[cfg(test)]
const RETURN_HOME_VERB: i64 = 3_340_390_354;
const SRC_WHITE_WANDER_ASC: &str = "Game/BSA/ActionSeqContainer/Enemy_Bubble_White_Wander.game__bsa__ActionSeqContainer.bgyml";
const WHITE_WANDER_AIN: &str = "AI/Enemy_Bubble_White_Wander.actionseq.root.ainb";
const BLUE_BOMB_COND: &str = "BSA/ConditionContainer/Enemy_Bubble_LandBattle_MoveToBombAndAction.game__bsa__ConditionContainer.bgyml";
const WHITE_WANDER_FILES: [&str; 2] = [WHITE_WANDER_AIN, BLUE_BOMB_COND];
const BASIC_ATTACK_MOD: &str = "AI/Bubble.action.basicattack.module.ainb";
const FLY_MOD: &str = "AI/Bubble.action.fly.module.ainb";
const HOP_MOVE_MOD: &str = "AI/Bubble.action.HopMove.module.ainb";
const HOVER_WAIT_MOD: &str = "AI/Bubble.action.hoverwait.module.ainb";
const REPELLED_MOD: &str = "AI/Bubble.action.interruptrepelled.module.ainb";
const SMALL_DMG_MOD: &str = "AI/BubbleBase.action.interrutptsmalldamage.module.ainb";
const GREEN_BIG_BASIC_ATTACK_MOD: &str = "AI/BubbleGreenBig.action.basicattack.module.ainb";
const GREEN_BIG_FLY_MOD: &str = "AI/BubbleGreenBig.action.fly.module.ainb";
const GREEN_BIG_HOP_MOVE_MOD: &str = "AI/BubbleGreenBig.action.HopMove.module.ainb";
const GREEN_BIG_HOVER_WAIT_MOD: &str = "AI/BubbleGreenBig.action.hoverwait.module.ainb";
const GREEN_BIG_REPELLED_MOD: &str = "AI/BubbleGreenBig.action.interruptrepelled.module.ainb";
const GREEN_BIG_SMALL_DMG_MOD: &str = "AI/BubbleGreenBig.action.interrutptsmalldamage.module.ainb";
const AS_PLAY: &str = "ExecuteASPlay";
const STOP_PLAY_AS: &str = "Common.ExecuteStopAndPlayAS.module";
const ONE_SHOT_AS: &str = "OneShotASPlay";
const AS_CMD: &str = "ASCommand";
const PHYSICS_REF: &str = "PhysicsRef";
const SRC_PHYSICS: &str = "Component/Physics/Enemy_Bubble_Green_Big.engine__component__PhysicsParam.bgyml";
const SRC_CTRL_SET: &str = "Phive/ControllerSetParam/Enemy_Bubble_Green_Big.phive__ControllerSetParam.bgyml";
const SRC_BLUE_CCT: &str = "Phive/CharacterControllerParam/Enemy_Bubble.phive__CharacterControllerParam.bgyml";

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

fn mov_file(name: &str) -> String {
    format!("BSA/MovementParam/{name}.game__bsa__MovementParam.bgyml")
}

fn wander_asc_file(name: &str) -> String {
    format!("Game/BSA/ActionSeqContainer/{name}_Wander.game__bsa__ActionSeqContainer.bgyml")
}

fn phys_file(name: &str) -> String {
    format!("Component/Physics/{name}.engine__component__PhysicsParam.bgyml")
}

fn ctrl_file(name: &str) -> String {
    format!("Phive/ControllerSetParam/{name}.phive__ControllerSetParam.bgyml")
}

fn cct_file(name: &str) -> String {
    format!("Phive/CharacterControllerParam/{name}.phive__CharacterControllerParam.bgyml")
}

fn patch_sight(sight: &mut Nd, range: f32) {
    sight.set("DiscoverAngle", Nd::F32(FULL_ANGLE));
    sight.set("DiscoverHorizontalRange", Nd::F32(range));
    sight.set("DiscoverVerticalCloseRangeMin", Nd::F32(VERT_CLOSE_MIN));
    sight.set("DiscoverVerticalRangeMin", Nd::F32(VERT_MIN));
    sight.set("TrackHorizontalRange", Nd::F32(TRACK_RANGE));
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

fn patch_bubble_param(raw: &[u8], with_move_circle: bool) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    by.root.set("$parent", Nd::Str(pk::work(SRC_BASE_BUBBLE)));
    by.root.set("FloatHeight", Nd::F32(FLOAT_HEIGHT));
    by.root.set("WanderApproachDistance", Nd::F32(APPROACH_DIST));
    by.root.set("EscapeTime", Nd::F32(ESCAPE_TIME));
    if with_move_circle {
        by.root.set("FloatingMoveTargetPosChaseSpeed", Nd::F32(FLOATING_CHASE_SPEED));
        by.root.set("MoveCircleRadius", Nd::F32(MOVE_CIRCLE_RADIUS));
        by.root.set("MoveTargetDirRotMaxAngle", Nd::F32(MOVE_ROT_ANGLE));
        by.root.set("MoveTargetDirRotMinAngle", Nd::F32(MOVE_ROT_ANGLE));
    }
    by.write()
}

fn patch_common(raw: &[u8]) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    if !by.root.set("SelectIdleBrainVerbDefault", Nd::U32(WANDER_VERB as u32)) {
        return Err(E::Format("bubble fix: EnemyCommonParam has no SelectIdleBrainVerbDefault"));
    }
    by.root.set("IsDirectionAngleAttackDirection", Nd::Bool(false));
    by.root.set("IsEnableOutRoomHomePos", Nd::Bool(true));
    by.root.set("ReturnToHomeTooFarDistance", Nd::F32(TOO_FAR_DIST));
    by.write()
}

fn rewrite_prop_cmd(a: &mut Ainb, el_name: &str, from_cmd: &str, to_cmd: &str, what: &str) -> Res<()> {
    let mut hit: usize = 0;
    for i in a.find_els(el_name) {
        if a.prop_str(i, AS_CMD) == Some(from_cmd) {
            a.set_prop_str(i, AS_CMD, to_cmd)?;
            if el_name == AS_PLAY && (to_cmd == "Walk" || to_cmd == "Run") {
                a.set_prop_bool(i, "BusyUntilFinished", false)?;
            }
            hit += 1;
        }
    }
    if hit == 0 {
        return Err(E::Msg(format!("bubble fix: {what} lacks {el_name} {from_cmd}")));
    }
    Ok(())
}

fn rewrite_in_cmd(a: &mut Ainb, el_name: &str, from_cmd: &str, to_cmd: &str, what: &str) -> Res<()> {
    let mut hit: usize = 0;
    for i in a.find_els(el_name) {
        if a.in_str(i, AS_CMD) == Some(from_cmd) {
            let g: usize = a.find_in(i, STR_KIND, AS_CMD).ok_or_else(|| E::Msg(format!("bubble fix: {what} {el_name} lacks {AS_CMD} input")))?;
            let off: u32 = a.pool.add(to_cmd);
            a.set_in_val(STR_KIND, g, &off.to_le_bytes())?;
            hit += 1;
        }
    }
    if hit == 0 {
        return Err(E::Msg(format!("bubble fix: {what} lacks {el_name} {from_cmd}")));
    }
    Ok(())
}

fn finish_ainb(a: &mut Ainb, dst: &str) -> Res<Vec<u8>> {
    retitle(a, stem(dst));
    rb::sound(a, format_args!("bubble fix: {dst} failed audit: "), "; ")?;
    rb::graph(a, rb::Keep::Bytes, E::Msg(format!("bubble fix: {dst} does not read back")))
}

fn repoint_mod(a: &mut Ainb, old: &str, new: &str, what: &str) -> Res<Vec<usize>> {
    let at: Vec<usize> = a.find_els(stem(old));
    if at.is_empty() {
        return Err(E::Msg(format!("bubble fix: {what} lacks {}", stem(old))));
    }
    for i in &at {
        rename(a, *i, stem(new));
    }
    repoint(a, file(old), file(new))?;
    Ok(at)
}

fn patch_fly_mod(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    rewrite_prop_cmd(&mut a, AS_PLAY, "AppearOneTime", "Walk", GREEN_BIG_FLY_MOD)?;
    for i in a.find_els(AS_PLAY) {
        if a.prop_str(i, AS_CMD) == Some("Walk") {
            a.set_prop_bool(i, "BusyUntilFinished", false)?;
        }
    }
    rewrite_in_cmd(&mut a, AS_QUERY, "Attack", "Run", GREEN_BIG_FLY_MOD)?;
    finish_ainb(&mut a, GREEN_BIG_FLY_MOD)
}

fn patch_basic_attack_mod(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    rewrite_prop_cmd(&mut a, AS_PLAY, "Attack_St", "Run", GREEN_BIG_BASIC_ATTACK_MOD)?;
    rewrite_prop_cmd(&mut a, ONE_SHOT_AS, "Attack", "Run", GREEN_BIG_BASIC_ATTACK_MOD)?;
    repoint_mod(&mut a, REPELLED_MOD, GREEN_BIG_REPELLED_MOD, GREEN_BIG_BASIC_ATTACK_MOD)?;
    finish_ainb(&mut a, GREEN_BIG_BASIC_ATTACK_MOD)
}

fn patch_repelled_mod(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    rewrite_prop_cmd(&mut a, ONE_SHOT_AS, "Escape", "Walk", GREEN_BIG_REPELLED_MOD)?;
    rewrite_prop_cmd(&mut a, AS_PLAY, "Escape_Ed", "Walk", GREEN_BIG_REPELLED_MOD)?;
    rewrite_prop_cmd(&mut a, AS_PLAY, "Miss_St", "Walk", GREEN_BIG_REPELLED_MOD)?;
    rewrite_prop_cmd(&mut a, ONE_SHOT_AS, "Miss_Lp", "Walk", GREEN_BIG_REPELLED_MOD)?;
    finish_ainb(&mut a, GREEN_BIG_REPELLED_MOD)
}

fn patch_small_dmg_mod(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    repoint_mod(&mut a, REPELLED_MOD, GREEN_BIG_REPELLED_MOD, GREEN_BIG_SMALL_DMG_MOD)?;
    finish_ainb(&mut a, GREEN_BIG_SMALL_DMG_MOD)
}

fn patch_hop_move_mod(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    rewrite_prop_cmd(&mut a, ONE_SHOT_AS, "Escape", "Walk", GREEN_BIG_HOP_MOVE_MOD)?;
    rewrite_prop_cmd(&mut a, AS_PLAY, "Escape_Ed", "Walk", GREEN_BIG_HOP_MOVE_MOD)?;
    finish_ainb(&mut a, GREEN_BIG_HOP_MOVE_MOD)
}

fn patch_hover_wait_mod(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    rewrite_prop_cmd(&mut a, ONE_SHOT_AS, "Move", "Walk", GREEN_BIG_HOVER_WAIT_MOD)?;
    finish_ainb(&mut a, GREEN_BIG_HOVER_WAIT_MOD)
}

fn patch_land_ainb(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    rewrite_in_cmd(&mut a, AS_QUERY, "AppearOneTime", "Walk", GREEN_BIG_LAND_AINB)?;
    rewrite_in_cmd(&mut a, AS_QUERY, "Attack", "Run", GREEN_BIG_LAND_AINB)?;
    finish_ainb(&mut a, GREEN_BIG_LAND_AINB)
}

fn patch_action_ainb(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    rewrite_prop_cmd(&mut a, AS_PLAY, "Find", "Walk", GREEN_BIG_ACTION_AINB)?;
    rewrite_prop_cmd(&mut a, STOP_PLAY_AS, "AppearOneTime", "Walk", GREEN_BIG_ACTION_AINB)?;
    for i in a.find_els(STOP_PLAY_AS) {
        if a.prop_str(i, AS_CMD) == Some("Walk") {
            a.set_prop_bool(i, "BusyUntilFinish", false)?;
        }
    }
    rewrite_prop_cmd(&mut a, ONE_SHOT_AS, "Appear", "Walk", GREEN_BIG_ACTION_AINB)?;
    for (old, new) in [
        (BASIC_ATTACK_MOD, GREEN_BIG_BASIC_ATTACK_MOD),
        (FLY_MOD, GREEN_BIG_FLY_MOD),
        (HOP_MOVE_MOD, GREEN_BIG_HOP_MOVE_MOD),
        (HOVER_WAIT_MOD, GREEN_BIG_HOVER_WAIT_MOD),
        (REPELLED_MOD, GREEN_BIG_REPELLED_MOD),
        (SMALL_DMG_MOD, GREEN_BIG_SMALL_DMG_MOD),
    ] {
        let at: Vec<usize> = repoint_mod(&mut a, old, new, GREEN_BIG_ACTION_AINB)?;
        if old == BASIC_ATTACK_MOD {
            for i in at {
                a.set_prop_f32(i, "ChanceTime", CHANCE_TIME)?;
            }
        }
    }
    finish_ainb(&mut a, GREEN_BIG_ACTION_AINB)
}

fn patch_gpt(raw: &[u8], comps: &[(&str, String)]) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    let c: &mut Nd = by.root.get_mut("Components").ok_or(E::Format("bubble fix: GameParameterTable has no Components"))?;
    for (k, v) in comps {
        c.set(k, Nd::Str(v.clone()));
    }
    by.write()
}

fn zero_forbid(seqs: &mut [Nd]) {
    for s in seqs {
        s.set("SuccessForbidFrames", Nd::F32(0.0));
        s.set("FailureForbidFrames", Nd::F32(0.0));
    }
}

fn patch_wander_asc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    let Nd::Arr(seqs) = by.root.get_mut("ActionSeqs").ok_or(E::Format("bubble fix: Wander ActionSeqContainer has no ActionSeqs"))? else {
        return Err(E::Format("bubble fix: Wander ActionSeqs is not an array"));
    };
    zero_forbid(seqs);
    by.write()
}

fn patch_land_asc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    let Nd::Arr(seqs) = by.root.get_mut("ActionSeqs").ok_or(E::Format("bubble fix: ActionSeqContainer has no ActionSeqs"))? else {
        return Err(E::Format("bubble fix: ActionSeqs is not an array"));
    };
    let mut hit: usize = 0;
    for s in seqs.iter_mut() {
        if s.get("AinPath").and_then(Nd::as_str) == Some(SRC_BLUE_LAND_AIN) {
            s.set("AinPath", Nd::Str(GREEN_BIG_LAND_AIN.to_string()));
            hit += 1;
        }
    }
    if hit == 0 {
        return Err(E::Format("bubble fix: LandBattle ActionSeqs has no Blue LandBattle entry"));
    }
    zero_forbid(seqs);
    by.write()
}

fn patch_scheduler(raw: &[u8], wander_path: &str, land_path: &str) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    let Nd::Arr(verbs) = by.root.get_mut("BrainVerbs").ok_or(E::Format("bubble fix: SchedulerParam has no BrainVerbs"))? else {
        return Err(E::Format("bubble fix: BrainVerbs is not an array"));
    };
    let wander_work: String = pk::work(wander_path);
    let wander: &mut Nd = verbs
        .iter_mut()
        .find(|n| verb_id(n) == Some(WANDER_VERB))
        .ok_or(E::Format("bubble fix: SchedulerParam has no Wander verb"))?;
    wander.set("ActionSeqContainer", Nd::Str(wander_work.clone()));
    let battle: &mut Nd = verbs
        .iter_mut()
        .find(|n| verb_id(n) == Some(BATTLE_VERB))
        .ok_or(E::Format("bubble fix: SchedulerParam has no LandBattle verb"))?;
    battle.set("ActionSeqContainer", Nd::Str(pk::work(land_path)));
    let patrol: &mut Nd = verbs
        .iter_mut()
        .find(|n| verb_id(n) == Some(PATROL_VERB))
        .ok_or(E::Format("bubble fix: SchedulerParam has no Patrol verb"))?;
    patrol.set("ActionSeqContainer", Nd::Str(wander_work));
    by.write()
}

fn patch_bsa(raw: &[u8], sched_path: &str) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    by.root.set("SchedulerParamPath", Nd::Str(pk::work(sched_path)));
    by.root.set("ActionSlotMainAin", Nd::Str(GREEN_BIG_ACTION_AIN.to_string()));
    by.write()
}

fn patch_physics(raw: &[u8], ctrl_path: &str) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    by.root.set("ControllerSetPath", Nd::Str(pk::work(ctrl_path)));
    by.write()
}

fn patch_ctrl_set(raw: &[u8], cct_path: &str) -> Res<Vec<u8>> {
    let mut by: By = By::parse(raw)?;
    by.root.set("PathCharacterController", Nd::Str(pk::work(cct_path)));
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
        out.push(Entry { name: dst_bub.clone(), data: patch_bubble_param(&find(base, &bubble_file(from))?.data, false)? });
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
        out.push(Entry { name: dst_bub.clone(), data: patch_bubble_param(&find(base, SRC_BASE_BUBBLE)?.data, false)? });
        let dst_gpt: String = gpt_file(class);
        out.push(Entry { name: dst_gpt.clone(), data: patch_gpt(&find(base, &gpt_file(from))?.data, &[("BubbleBaseParam", format!("?{dst_bub}"))])? });
        comps.push((GPT_REF, format!("?{dst_gpt}")));
    } else if class == GREEN_BIG {
        for p in WHITE_WANDER_FILES {
            if !out.iter().any(|e| e.name == p) {
                out.push(find(extra, p)?.clone());
            }
        }
        if !out.iter().any(|e| e.name == SRC_VOL_STATS) {
            out.push(find(extra, SRC_VOL_STATS)?.clone());
        }
        let dst_bub: String = bubble_file(class);
        out.push(Entry { name: dst_bub.clone(), data: patch_bubble_param(&find(base, &bubble_file(from))?.data, true)? });
        out.push(Entry {
            name: GREEN_BIG_BASIC_ATTACK_MOD.to_string(),
            data: patch_basic_attack_mod(&find(base, BASIC_ATTACK_MOD)?.data)?,
        });
        out.push(Entry {
            name: GREEN_BIG_FLY_MOD.to_string(),
            data: patch_fly_mod(&find(base, FLY_MOD)?.data)?,
        });
        out.push(Entry {
            name: GREEN_BIG_HOP_MOVE_MOD.to_string(),
            data: patch_hop_move_mod(&find(base, HOP_MOVE_MOD)?.data)?,
        });
        out.push(Entry {
            name: GREEN_BIG_HOVER_WAIT_MOD.to_string(),
            data: patch_hover_wait_mod(&find(base, HOVER_WAIT_MOD)?.data)?,
        });
        out.push(Entry {
            name: GREEN_BIG_REPELLED_MOD.to_string(),
            data: patch_repelled_mod(&find(global, REPELLED_MOD)?.data)?,
        });
        out.push(Entry {
            name: GREEN_BIG_SMALL_DMG_MOD.to_string(),
            data: patch_small_dmg_mod(&find(base, SMALL_DMG_MOD)?.data)?,
        });
        out.push(Entry { name: GREEN_BIG_LAND_AINB.to_string(), data: patch_land_ainb(&find(global, SRC_BLUE_LAND_AINB)?.data)? });
        out.push(Entry { name: GREEN_BIG_ACTION_AINB.to_string(), data: patch_action_ainb(&find(global, SRC_BUBBLE_ACTION_AINB)?.data)? });
        let dst_com: String = common_file(class);
        out.push(Entry { name: dst_com.clone(), data: patch_common(&find(base, &common_file(from))?.data)? });
        let dst_mov: String = mov_file(class);
        out.push(Entry { name: dst_mov.clone(), data: find(extra, SRC_WHITE_MOV)?.data.clone() });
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
        let dst_wander_asc: String = wander_asc_file(class);
        out.push(Entry { name: dst_wander_asc.clone(), data: patch_wander_asc(&find(extra, SRC_WHITE_WANDER_ASC)?.data)? });
        let dst_asc: String = land_asc_file(class);
        out.push(Entry { name: dst_asc.clone(), data: patch_land_asc(&find(extra, SRC_WHITE_LAND_ASC)?.data)? });
        let dst_sched: String = sched_file(class);
        out.push(Entry { name: dst_sched.clone(), data: patch_scheduler(&find(base, &sched_file(from))?.data, &dst_wander_asc, &dst_asc)? });
        let dst_bsa: String = bsa_file(class);
        out.push(Entry { name: dst_bsa.clone(), data: patch_bsa(&find(base, &bsa_file(from))?.data, &dst_sched)? });
        let dst_cct: String = cct_file(class);
        out.push(Entry { name: dst_cct.clone(), data: find(extra, SRC_BLUE_CCT)?.data.clone() });
        let dst_ctrl: String = ctrl_file(class);
        out.push(Entry { name: dst_ctrl.clone(), data: patch_ctrl_set(&find(base, SRC_CTRL_SET)?.data, &dst_cct)? });
        let dst_phys: String = phys_file(class);
        out.push(Entry { name: dst_phys.clone(), data: patch_physics(&find(base, SRC_PHYSICS)?.data, &dst_ctrl)? });
        comps.push((GPT_REF, format!("?{dst_gpt}")));
        comps.push((BSA_REF, format!("?{dst_bsa}")));
        comps.push((PHYSICS_REF, format!("?{dst_phys}")));
        comps.push((VOL_STATS_REF, format!("?{SRC_VOL_STATS}")));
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
    let (extra_entries, global_entries): (Vec<Entry>, Vec<Entry>) = if classes.contains(&GREEN_BIG) {
        let mut ex: Vec<Entry> = Vec::new();
        for src in [WHITE_BASE, BLUE_BASE] {
            let z: Vec<u8> = match have(&pk::pack_of(src)) {
                Some(z) => z,
                None => rf.read(&pk::pack_of(src))?,
            };
            for e in crate::sarc::parse(&rf.zs.decompress(&z)?)? {
                if !ex.iter().any(|x| x.name == e.name) {
                    ex.push(e);
                }
            }
        }
        let g_es: Vec<Entry> = crate::sarc::parse(&rf.read_zs(GLOBAL)?)?;
        (ex, g_es)
    } else {
        (Vec::new(), Vec::new())
    };
    let mut m: Made = Made::default();
    let mut t: pk::Tables = pk::Tables::load(rf, have)?;
    for c in classes {
        let from: &str = base_of(c).ok_or_else(|| E::Msg(format!("bubble copy: unknown class {c}")))?;
        if rf.has(&pk::pack_of(c))? {
            return Err(E::Msg(format!("bubble copy: the game already ships {c}")));
        }
        let bz: Vec<u8> = pk::read_z(rf, have, &pk::pack_of(from))?;
        let braw: Vec<u8> = rf.zs.decompress(&bz)?;
        let base: Vec<Entry> = crate::sarc::parse(&braw)?;
        let pid: u32 = crate::flow_locations::dict_id(&bz).unwrap_or(crate::pickup_pack::PACK_DICT);
        let near: Vec<(String, usize)> = base.iter().chain(extra_entries.iter()).chain(global_entries.iter()).map(|e| (e.name.clone(), e.data.len())).collect();
        let out_es: Vec<Entry> = build_with(&base, &extra_entries, &global_entries, from, c)?;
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
            m.sizes.push(sized_copy(rst, &out_es, &near, &mov_file(c), SRC_WHITE_MOV)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, &gpt_file(c), &gpt_file(from))?);
            m.sizes.push(sized_copy(rst, &out_es, &near, &wander_asc_file(c), SRC_WHITE_WANDER_ASC)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, &land_asc_file(c), SRC_WHITE_LAND_ASC)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, GREEN_BIG_BASIC_ATTACK_MOD, BASIC_ATTACK_MOD)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, GREEN_BIG_FLY_MOD, FLY_MOD)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, GREEN_BIG_HOP_MOVE_MOD, HOP_MOVE_MOD)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, GREEN_BIG_HOVER_WAIT_MOD, HOVER_WAIT_MOD)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, GREEN_BIG_REPELLED_MOD, REPELLED_MOD)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, GREEN_BIG_SMALL_DMG_MOD, SMALL_DMG_MOD)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, GREEN_BIG_LAND_AINB, SRC_BLUE_LAND_AINB)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, GREEN_BIG_ACTION_AINB, SRC_BUBBLE_ACTION_AINB)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, &sched_file(c), &sched_file(from))?);
            m.sizes.push(sized_copy(rst, &out_es, &near, &bsa_file(c), &bsa_file(from))?);
            m.sizes.push(sized_copy(rst, &out_es, &near, &cct_file(c), SRC_BLUE_CCT)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, &ctrl_file(c), SRC_CTRL_SET)?);
            m.sizes.push(sized_copy(rst, &out_es, &near, &phys_file(c), SRC_PHYSICS)?);
        }
        for e in out_es.iter().filter(|e| rst.get(&e.name).is_some()) {
            let was: usize = base.iter().chain(extra_entries.iter()).find(|b| b.name == e.name).map(|b| b.data.len()).unwrap_or(e.data.len());
            if e.data.len() > was {
                m.grown.push((e.name.clone(), was, e.data.len()));
            }
        }
        m.sizes.push((pk::pack_of(c), crate::pickup_pack::sizes::pack_size(raw.len())?));
        m.outs.push(Out { path: pk::pack_of(c), z: crate::zs::compress_raw(&raw, Some(pid))?, old: 0, new: raw.len() });
        pk::rows(&mut t.info, &mut t.game, from, c, braw.len(), raw.len())?;
        pk::tags(&mut t.tag, from, c)?;
    }
    t.outs(&mut m.outs)?;
    Ok(m)
}

pub fn write(rf: &mut Rf, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    if classes.is_empty() {
        return Ok(0);
    }
    pk::write_staged(rf, pack, rst, "bubble copy: no size table", |rf, have, t| stage(rf, have, t, classes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf as PB;
    use crate::ainb::audit;
    use crate::rsizetable;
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
        assert_eq!(g_bub.root.get("MoveCircleRadius"), Some(&Nd::F32(MOVE_CIRCLE_RADIUS)));
        assert_eq!(g_bub.root.get("MoveTargetDirRotMaxAngle"), Some(&Nd::F32(MOVE_ROT_ANGLE)));
        assert_eq!(g_bub.root.get("MoveTargetDirRotMinAngle"), Some(&Nd::F32(MOVE_ROT_ANGLE)));
        let g_actor: By = By::parse(&g_es.iter().find(|e| e.name == pk::actor_file(GREEN_BIG)).unwrap().data).unwrap();
        assert_eq!(g_actor.root.get("Components").and_then(|n| n.get(VOL_STATS_REF)), Some(&Nd::Str(format!("?{SRC_VOL_STATS}"))));
        let b_base: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(BLUE_BASE)).unwrap()).unwrap();
        assert_eq!(
            g_es.iter().find(|e| e.name == SRC_VOL_STATS).unwrap().data,
            b_base.iter().find(|e| e.name == SRC_VOL_STATS).unwrap().data
        );
        let g_asc: By = By::parse(&g_es.iter().find(|e| e.name == land_asc_file(GREEN_BIG)).unwrap().data).unwrap();
        let Nd::Arr(g_lseqs) = g_asc.root.get("ActionSeqs").unwrap() else {
            panic!("ActionSeqs is not an array");
        };
        assert!(g_lseqs.iter().any(|s| s.get("AinPath") == Some(&Nd::Str(GREEN_BIG_LAND_AIN.to_string()))));
        for s in g_lseqs {
            assert_eq!(s.get("SuccessForbidFrames"), Some(&Nd::F32(0.0)));
            assert_eq!(s.get("FailureForbidFrames"), Some(&Nd::F32(0.0)));
        }
        let g_wasc: By = By::parse(&g_es.iter().find(|e| e.name == wander_asc_file(GREEN_BIG)).unwrap().data).unwrap();
        let Nd::Arr(g_wseqs) = g_wasc.root.get("ActionSeqs").unwrap() else {
            panic!("Wander ActionSeqs is not an array");
        };
        for s in g_wseqs {
            assert_eq!(s.get("SuccessForbidFrames"), Some(&Nd::F32(0.0)));
            assert_eq!(s.get("FailureForbidFrames"), Some(&Nd::F32(0.0)));
        }
        let g_bsa: By = By::parse(&g_es.iter().find(|e| e.name == bsa_file(GREEN_BIG)).unwrap().data).unwrap();
        assert_eq!(g_bsa.root.get("ActionSlotMainAin"), Some(&Nd::Str(GREEN_BIG_ACTION_AIN.to_string())));
        let g_land: Ainb = Ainb::parse(&g_es.iter().find(|e| e.name == GREEN_BIG_LAND_AINB).unwrap().data).unwrap();
        assert!(audit(&g_land).is_empty());
        assert!(!g_land.find_els(AS_QUERY).into_iter().any(|i| g_land.in_str(i, AS_CMD) == Some("AppearOneTime")));
        assert!(!g_land.find_els(AS_QUERY).into_iter().any(|i| g_land.in_str(i, AS_CMD) == Some("Attack")));
        assert!(g_land.find_els(AS_QUERY).into_iter().any(|i| g_land.in_str(i, AS_CMD) == Some("Walk")));
        assert!(g_land.find_els(AS_QUERY).into_iter().any(|i| g_land.in_str(i, AS_CMD) == Some("Run")));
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
        assert!(g_act.find_els(stem(SMALL_DMG_MOD)).is_empty());
        assert!(!g_act.find_els(stem(GREEN_BIG_BASIC_ATTACK_MOD)).is_empty());
        assert!(!g_act.find_els(stem(GREEN_BIG_FLY_MOD)).is_empty());
        assert!(!g_act.find_els(stem(GREEN_BIG_REPELLED_MOD)).is_empty());
        assert!(!g_act.find_els(stem(GREEN_BIG_SMALL_DMG_MOD)).is_empty());
        let g_act_files: Vec<&str> = super::super::floormaster_mini::files(&g_act);
        assert!(g_act_files.contains(&file(GREEN_BIG_BASIC_ATTACK_MOD)));
        assert!(g_act_files.contains(&file(GREEN_BIG_FLY_MOD)));
        assert!(g_act_files.contains(&file(GREEN_BIG_REPELLED_MOD)));
        assert!(g_act_files.contains(&file(GREEN_BIG_SMALL_DMG_MOD)));
        assert!(!g_act_files.contains(&file(BASIC_ATTACK_MOD)));
        assert!(!g_act_files.contains(&file(FLY_MOD)));
        assert!(!g_act_files.contains(&file(REPELLED_MOD)));
        assert!(!g_act_files.contains(&file(SMALL_DMG_MOD)));
        let g_atk: Ainb = Ainb::parse(&g_es.iter().find(|e| e.name == GREEN_BIG_BASIC_ATTACK_MOD).unwrap().data).unwrap();
        assert!(audit(&g_atk).is_empty());
        assert!(!g_atk.find_els(AS_PLAY).into_iter().any(|i| g_atk.prop_str(i, AS_CMD) == Some("Attack_St")));
        assert!(!g_atk.find_els(AS_PLAY).into_iter().any(|i| g_atk.prop_str(i, AS_CMD) == Some("Attack")));
        assert!(!g_atk.find_els(ONE_SHOT_AS).into_iter().any(|i| g_atk.prop_str(i, AS_CMD) == Some("Attack")));
        assert!(g_atk.find_els(AS_PLAY).into_iter().any(|i| g_atk.prop_str(i, AS_CMD) == Some("Run")));
        assert!(g_atk.find_els(ONE_SHOT_AS).into_iter().any(|i| g_atk.prop_str(i, AS_CMD) == Some("Run")));
        assert!(g_atk.find_els(stem(REPELLED_MOD)).is_empty());
        assert!(!g_atk.find_els(stem(GREEN_BIG_REPELLED_MOD)).is_empty());
        let g_atk_files: Vec<&str> = super::super::floormaster_mini::files(&g_atk);
        assert!(g_atk_files.contains(&file(GREEN_BIG_REPELLED_MOD)));
        assert!(!g_atk_files.contains(&file(REPELLED_MOD)));
        let g_smd: Ainb = Ainb::parse(&g_es.iter().find(|e| e.name == GREEN_BIG_SMALL_DMG_MOD).unwrap().data).unwrap();
        assert!(audit(&g_smd).is_empty());
        assert!(g_smd.find_els(stem(REPELLED_MOD)).is_empty());
        assert!(!g_smd.find_els(stem(GREEN_BIG_REPELLED_MOD)).is_empty());
        let g_smd_files: Vec<&str> = super::super::floormaster_mini::files(&g_smd);
        assert!(g_smd_files.contains(&file(GREEN_BIG_REPELLED_MOD)));
        assert!(!g_smd_files.contains(&file(REPELLED_MOD)));
        let g_rep: Ainb = Ainb::parse(&g_es.iter().find(|e| e.name == GREEN_BIG_REPELLED_MOD).unwrap().data).unwrap();
        assert!(audit(&g_rep).is_empty());
        assert!(!g_rep.find_els(ONE_SHOT_AS).into_iter().any(|i| g_rep.prop_str(i, AS_CMD) == Some("Escape")));
        assert!(!g_rep.find_els(AS_PLAY).into_iter().any(|i| g_rep.prop_str(i, AS_CMD) == Some("Escape_Ed")));
        assert!(!g_rep.find_els(AS_PLAY).into_iter().any(|i| g_rep.prop_str(i, AS_CMD) == Some("Miss_St")));
        assert!(!g_rep.find_els(ONE_SHOT_AS).into_iter().any(|i| g_rep.prop_str(i, AS_CMD) == Some("Miss_Lp")));
        for i in g_act.find_els(stem(GREEN_BIG_BASIC_ATTACK_MOD)) {
            assert_eq!(g_act.prop_f32(i, "ChanceTime"), Some(CHANCE_TIME));
        }
        let g_com: By = By::parse(&g_es.iter().find(|e| e.name == common_file(GREEN_BIG)).unwrap().data).unwrap();
        assert_eq!(g_com.root.get("ReturnToHomeTooFarDistance"), Some(&Nd::F32(TOO_FAR_DIST)));
        let g_cct: By = By::parse(&g_es.iter().find(|e| e.name == cct_file(GREEN_BIG)).unwrap().data).unwrap();
        assert_eq!(
            g_cct.root.get("UpdateComponentParam").and_then(|n| n.get("Rotate")).and_then(|n| n.get("DefaultRotateType")),
            Some(&Nd::Str("AlignForwarDirGivenY".to_string()))
        );
        let g_fly: Ainb = Ainb::parse(&g_es.iter().find(|e| e.name == GREEN_BIG_FLY_MOD).unwrap().data).unwrap();
        assert!(audit(&g_fly).is_empty());
        assert!(!g_fly.find_els(AS_PLAY).into_iter().any(|i| g_fly.prop_str(i, AS_CMD) == Some("AppearOneTime")));
        assert!(!g_fly.find_els(AS_QUERY).into_iter().any(|i| g_fly.in_str(i, AS_CMD) == Some("Attack")));
        assert!(g_fly.find_els(AS_QUERY).into_iter().any(|i| g_fly.in_str(i, AS_CMD) == Some("Run")));
        let g_base: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(GREEN_BIG_BASE)).unwrap()).unwrap();
        for b in &g_base {
            let got: &Entry = g_es.iter().find(|e| e.name == b.name).unwrap();
            assert_eq!(got.data, b.data, "vanilla shared path mutated: {}", b.name);
        }
        assert!(m.grown.is_empty(), "unexpected grown vanilla files: {:?}", m.grown);
        assert!(m.sizes.iter().any(|(k, _)| k == &wander_asc_file(GREEN_BIG)));
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_BASIC_ATTACK_MOD));
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_FLY_MOD));
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_REPELLED_MOD));
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_SMALL_DMG_MOD));
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_LAND_AINB));
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_ACTION_AINB));
        let g_sched: By = By::parse(&g_es.iter().find(|e| e.name == sched_file(GREEN_BIG)).unwrap().data).unwrap();
        let g_wander: Option<&Nd> = g_sched.root.get("BrainVerbs").and_then(|n| match n {
            Nd::Arr(v) => v.iter().find(|b| verb_id(b) == Some(WANDER_VERB)),
            _ => None,
        });
        let g_home: Option<&Nd> = g_sched.root.get("BrainVerbs").and_then(|n| match n {
            Nd::Arr(v) => v.iter().find(|b| verb_id(b) == Some(RETURN_HOME_VERB)),
            _ => None,
        });
        let g_patrol: Option<&Nd> = g_sched.root.get("BrainVerbs").and_then(|n| match n {
            Nd::Arr(v) => v.iter().find(|b| verb_id(b) == Some(PATROL_VERB)),
            _ => None,
        });
        let w_work: String = pk::work(&wander_asc_file(GREEN_BIG));
        let rh_work: String = "Work/Game/BSA/ActionSeqContainer/EnemyBase_ReturnToHomePosition.game__bsa__ActionSeqContainer.gyml".to_string();
        assert_eq!(g_wander.and_then(|n| n.get("ActionSeqContainer")), Some(&Nd::Str(w_work.clone())));
        assert_eq!(g_patrol.and_then(|n| n.get("ActionSeqContainer")), Some(&Nd::Str(w_work)));
        assert_eq!(g_home.and_then(|n| n.get("ActionSeqContainer")), Some(&Nd::Str(rh_work)));
        assert!(WHITE_WANDER_FILES.iter().all(|p| g_es.iter().any(|e| e.name == *p)));
        let ww_ain: crate::ainb::Ainb = crate::ainb::Ainb::parse(&g_es.iter().find(|e| e.name == WHITE_WANDER_AIN).unwrap().data).unwrap();
        assert!(crate::ainb::audit(&ww_ain).is_empty());
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_HOP_MOVE_MOD));
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_HOVER_WAIT_MOD));
        assert_eq!(g_bub.root.get("FloatingMoveTargetPosChaseSpeed"), Some(&Nd::F32(FLOATING_CHASE_SPEED)));
        for i in g_fly.find_els(AS_PLAY) {
            if g_fly.prop_str(i, AS_CMD) == Some("Walk") {
                assert_eq!(g_fly.prop_bool(i, "BusyUntilFinished"), Some(false));
            }
        }
        for i in g_act.find_els(STOP_PLAY_AS) {
            if g_act.prop_str(i, AS_CMD) == Some("Walk") {
                assert_eq!(g_act.prop_bool(i, "BusyUntilFinish"), Some(false));
            }
        }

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
