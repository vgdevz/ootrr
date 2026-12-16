use crate::ainb::build::Spec;
use crate::ainb::graft::{root as graft_root, set_root, SEQUENTIAL, SIMULTANEOUS};
use crate::ainb::{audit, Ainb, Input, Plug};
use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Actor, Bf, Case, Cont, Event, Flow, Kind, Val};
use crate::difficulty::flows::{
    AUTOSAVE, BOOT_FLOW, BOOT_KEY, DATA, HEART_MARK, IS_ENUM, OVER_FLOW, RETRY_KEY, RETRY_RESULT, RETRY_VALUE, SET_STR,
    SYSTEM,
};
use crate::error::{Error as E, Res};
use crate::flair::hud::{HUD_HIDDEN_FRAME, HUD_SHOWN_FRAME, HUD_TOGGLE_ANIM};
use crate::flair::state::{GAME_OVER_COUNT, PLAY_FRAMES, PLAY_HOURS, PLAY_MIN_ONES, PLAY_MIN_TENS, SAVED_COUNTERS};
use crate::romfs::Romfs;
use crate::staging::Out;
use std::path::Path as P;

pub const RETRY_AINB: &str = "Sequence/Retry.module.ainb";
pub const MAIN_UPDATE_AINB: &str = "Sequence/MainUpdate.module.ainb";
pub const PLAY_FRAMES_PER_MIN: i32 = 3600;

const ADD_INT: &str = "EventTriggerAddOrSubGameDataInt";
const DISPLAY_OVER: &str = "DisplayGameOver";
const OPEN_OVER: &str = "EventOpenGameOverScreen";
const SET_RESULT: &str = "EventSetEventResult";
const INC_NAME: &str = "Ootrr_FlairIncDeath";
const RES_NAME: &str = "Ootrr_FlairReserveBoot";
const SAVE_NAME: &str = "Ootrr_FlairDeathSave";
const WAIT_NAME: &str = "Ootrr_FlairWaitBoot";
const GATE_NAME: &str = "Ootrr_FlairRetryGate";
const AFTER_DESTROY: &str = "DoAfterDestroyBanc";
const GET_NODE: &str = "SeqQueryGetNonStructGameDataInt";
const SET_NODE: &str = "SeqOneShotSetNonStructGameDataInt";
const ADD_ONESHOT_NODE: &str = "SeqOneShotAddNonStructGameDataInt";
const ADD_EXEC_NODE: &str = "SeqExecuteAddNonStructGameDataInt";
const CMP_NODE: &str = "SeqSelectorMathCompareInt";
const UNLOAD_NODE: &str = "SeqExecuteCloseAndUnloadScreen";
const LOAD_NODE: &str = "SeqOneShotLoadScreen";
const VISIBLE_NODE: &str = "SeqOneShotSetScreenVisible";
const UNLOAD_ONESHOT_NODE: &str = "SeqOneShotUnloadScreen";
const LOAD_OPEN_NODE: &str = "SeqExecuteLoadAndOpenScreen";
const STOP_ANIM_NODE: &str = "SeqOneShotRequestStopAnimationScreen";
const GET_BOOL_NODE: &str = "SeqQueryGetGameDataBool";
const GET_STRUCT_NODE: &str = "SeqQueryGetNonStructGameDataStruct";
const HUD_SCREEN: &str = "PlayerStatus_00";
const PAUSE_SCREEN: &str = "MenuOverlay_00";
const OPTION_DATA: &str = "OptionData";
const SUBTITLES: &str = "VoiceSubtitle";
const FULL_NAME: &str = "GameDataFullName";
const BOOL_SELECTOR: u16 = 7;
const S32: usize = 0;
const BOOL: usize = 1;
const F32: usize = 2;
const STR: usize = 3;
const PTR: usize = 5;

pub const PLUS_MENU_AINB: &str = "Sequence/PlusMenu.module.ainb";
pub const MINUS_MENU_AINB: &str = "Sequence/MinusMenu.module.ainb";
pub const UI_FOR_MENU_AINB: &str = "Sequence/OpenCloseUnuseUIForMenu.module.ainb";
pub const UI_FOR_EVENT_AINB: &str = "Sequence/OpenCloseUnuseUIForEvent.module.ainb";

fn flow_mut<'a>(b: &'a mut Bf, name: &str) -> Res<&'a mut Flow> {
    b.flows.iter_mut().find(|f| f.name == name).ok_or_else(|| E::Msg(format!("flair gameover: missing flow {name}")))
}

fn actor_at(f: &mut Flow, name: &str) -> Res<usize> {
    if let Some(i) = f.actors.iter().position(|a| a.name == name && a.sub.is_empty()) {
        return Ok(i);
    }
    if f.actors.len() >= NONE as usize {
        return Err(E::Format("flair gameover: too many actors in flow"));
    }
    let like: &Actor = f.actors.iter().find(|a| a.name.ends_with("SystemActor")).or(f.actors.first()).ok_or(E::Format("flair gameover: flow has no actors"))?;
    let a: Actor = Actor {
        name: name.to_string(),
        sub: String::new(),
        arg: String::new(),
        actions: Vec::new(),
        queries: Vec::new(),
        params: like.params.clone(),
        ep: like.ep,
        cut: like.cut,
    };
    f.actors.push(a);
    Ok(f.actors.len() - 1)
}

fn slot(list: &mut Vec<String>, name: &str) -> u16 {
    if let Some(i) = list.iter().position(|s| s == name) {
        return i as u16;
    }
    list.push(name.to_string());
    (list.len() - 1) as u16
}

fn act_slot(f: &mut Flow, actor: &str, name: &str) -> Res<(u16, u16)> {
    let a: usize = actor_at(f, actor)?;
    Ok((a as u16, slot(&mut f.actors[a].actions, name)))
}

fn qry_slot(f: &mut Flow, actor: &str, name: &str) -> Res<(u16, u16)> {
    let a: usize = actor_at(f, actor)?;
    Ok((a as u16, slot(&mut f.actors[a].queries, name)))
}

fn push(f: &mut Flow, name: &str, kind: Kind) -> Res<u16> {
    if f.events.len() >= NONE as usize {
        return Err(E::Format("flair gameover: too many events in flow"));
    }
    f.events.push(Event { name: name.to_string(), kind });
    Ok((f.events.len() - 1) as u16)
}

fn cont(items: Vec<(&str, Val)>) -> Option<Cont> {
    Some(Cont { items: items.into_iter().map(|(k, v)| (k.to_string(), v)).collect() })
}

fn swap_links(kind: &mut Kind, from: u16, to: u16) -> usize {
    let mut n: usize = 0;
    let mut swap = |ev: &mut u16| {
        if *ev == from {
            *ev = to;
            n += 1;
        }
    };
    match kind {
        Kind::Action { next, .. } | Kind::Join { next } | Kind::Sub { next, .. } => swap(next),
        Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => cases.iter_mut().for_each(|c| swap(&mut c.ev)),
        Kind::Fork { forks, .. } => forks.iter_mut().for_each(swap),
        Kind::Label { .. } => {}
    }
    n
}

fn redirect(f: &mut Flow, upto: usize, from: u16, to: u16) {
    for e in f.events.iter_mut().take(upto) {
        swap_links(&mut e.kind, from, to);
    }
    for e in f.entries.iter_mut() {
        if e.main == from {
            e.main = to;
        }
    }
}

pub fn patch_game_over_flow(b: &mut Bf) -> Res<()> {
    let fl: &mut Flow = flow_mut(b, OVER_FLOW)?;
    if fl.events.iter().any(|e| e.name == INC_NAME) {
        return Err(E::Format("flair gameover: game over flow already patched"));
    }
    let old_len: usize = fl.events.len();
    let target_idx: u16 = match fl.entries.iter().find(|e| e.name == DISPLAY_OVER) {
        Some(en) => en.main,
        None => {
            let open_pos: usize = fl
                .events
                .iter()
                .position(|e| matches!(
                    &e.kind,
                    Kind::Action { actor, act, .. }
                        if fl.actors.get(*actor as usize).is_some_and(|a| a.name == SYSTEM && a.actions.get(*act as usize).map(String::as_str) == Some(OPEN_OVER))
                ))
                .ok_or(E::Format("flair gameover: EventOpenGameOverScreen not found"))?;
            u16::try_from(open_pos).map_err(|_| E::Format("flair gameover: open index overflow"))?
        }
    };
    let retry_pos: usize = fl
        .events
        .iter()
        .position(|e| matches!(
            &e.kind,
            Kind::Action { actor, act, params: Some(c), .. }
                if fl.actors.get(*actor as usize).is_some_and(|a| a.name == SYSTEM && a.actions.get(*act as usize).map(String::as_str) == Some(SET_RESULT))
                    && c.get("EventResult") == Some(&Val::Str(RETRY_RESULT.to_string()))
        ))
        .ok_or(E::Format("flair gameover: Retry EventSetEventResult not found"))?;
    let retry_idx: u16 = u16::try_from(retry_pos).map_err(|_| E::Format("flair gameover: retry index overflow"))?;
    let (da, add_i): (u16, u16) = act_slot(fl, DATA, ADD_INT)?;
    let inc_idx: u16 = push(
        fl,
        INC_NAME,
        Kind::Action {
            next: target_idx,
            actor: da,
            act: add_i,
            params: cont(vec![
                ("Index", Val::Int(-1)),
                ("GameDataName", Val::Str(GAME_OVER_COUNT.to_string())),
                ("Value", Val::Int(1)),
            ]),
        },
    )?;
    redirect(fl, old_len, target_idx, inc_idx);

    let (da2, set_s): (u16, u16) = act_slot(fl, DATA, SET_STR)?;
    let res_idx: u16 = push(
        fl,
        RES_NAME,
        Kind::Action {
            next: retry_idx,
            actor: da2,
            act: set_s,
            params: cont(vec![
                ("Index", Val::Int(-1)),
                ("GameDataName", Val::Str(BOOT_KEY.to_string())),
                ("Value", Val::Str(BOOT_FLOW.to_string())),
            ]),
        },
    )?;
    redirect(fl, old_len, retry_idx, res_idx);
    Ok(())
}

enum BootEntry {
    Action { actor: u16, act: u16, params: Option<Cont> },
    LoseHeart,
}

pub fn patch_boot_flow(b: &mut Bf) -> Res<()> {
    let fl: &mut Flow = flow_mut(b, BOOT_FLOW)?;
    if fl.events.iter().any(|e| e.name == GATE_NAME || e.name == SAVE_NAME) {
        return Err(E::Format("flair gameover: boot flow already patched"));
    }
    let orig_main: u16 = fl.entries.first().map(|e| e.main).filter(|m| *m != NONE).ok_or(E::Format("flair gameover: boot flow has no entry"))?;
    let gate_name: String = format!("{HEART_MARK}Gate");
    let wait_name: String = format!("{HEART_MARK}Wait");
    let entry: BootEntry = match fl.events.get(orig_main as usize) {
        Some(Event { kind: Kind::Action { actor, act, params, .. }, .. }) => BootEntry::Action {
            actor: *actor,
            act: *act,
            params: params.clone(),
        },
        Some(Event { name, kind: Kind::Switch { cases, .. } })
            if *name == gate_name
                && cases.iter().any(|c| c.val == 0 && fl.events.get(c.ev as usize).is_some_and(|e| e.name == wait_name && matches!(e.kind, Kind::Action { .. })))
                && cases.iter().any(|c| c.val == 1 && c.ev != NONE) =>
        {
            BootEntry::LoseHeart
        }
        _ => return Err(E::Format("flair gameover: boot flow does not start with a transition")),
    };

    let old_len: usize = fl.events.len();
    let (sa, save_act): (u16, u16) = act_slot(fl, SYSTEM, AUTOSAVE)?;
    let save_idx: u16 = push(fl, SAVE_NAME, Kind::Action { next: NONE, actor: sa, act: save_act, params: None })?;
    match entry {
        BootEntry::Action { actor: ta, act: tn, params: tp } => {
            let (qa, is_e): (u16, u16) = qry_slot(fl, DATA, IS_ENUM)?;
            let wait_idx: u16 = push(fl, WAIT_NAME, Kind::Action { next: save_idx, actor: ta, act: tn, params: tp })?;
            let gate_idx: u16 = push(
                fl,
                GATE_NAME,
                Kind::Switch {
                    actor: qa,
                    query: is_e,
                    cases: vec![Case { val: 0, ev: wait_idx }, Case { val: 1, ev: orig_main }],
                    params: cont(vec![
                        ("Index", Val::Int(-1)),
                        ("GameDataName", Val::Str(RETRY_KEY.to_string())),
                        ("Value", Val::Str(RETRY_VALUE.to_string())),
                    ]),
                },
            )?;
            fl.entries[0].main = gate_idx;
        }
        BootEntry::LoseHeart => {
            let mut n: usize = 0;
            for e in fl.events.iter_mut().take(old_len) {
                if e.name.starts_with(HEART_MARK) && e.name != gate_name {
                    n += swap_links(&mut e.kind, NONE, save_idx);
                }
            }
            if n == 0 {
                return Err(E::Format("flair gameover: lose heart boot events have no NONE exit"));
            }
        }
    }
    Ok(())
}

fn after_destroy(a: &Ainb) -> Res<usize> {
    let hits: Vec<usize> = a.params.iter().flat_map(|p| p.group(2).iter().filter(|g| a.s(g.b) == AFTER_DESTROY).map(|g| g.a as usize)).collect();
    match hits.as_slice() {
        [seq] if *seq < a.els.len() && a.el_type(*seq) == SEQUENTIAL => Ok(*seq),
        [_] => Err(E::Format("flair retry: DoAfterDestroyBanc is not a Sequential node")),
        [] => Err(E::Format("flair retry: the Retry graph has no DoAfterDestroyBanc plug")),
        _ => Err(E::Format("flair retry: the Retry graph has more than one DoAfterDestroyBanc plug")),
    }
}

fn add_get_int(a: &mut Ainb, flag: &str, seed: &str) -> Res<usize> {
    let nm: Vec<u8> = a.pool.add(flag).to_le_bytes().to_vec();
    a.add_node(
        &Spec::query(GET_NODE, seed)
            .idle(S32, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
            .constant(BOOL, "IsDirect", 1u32.to_le_bytes().to_vec())
            .constant(STR, FULL_NAME, nm)
            .out(S32, "Value"),
    )
}

fn add_set_int_linked(a: &mut Ainb, flag: &str, from: usize, seed: &str) -> Res<usize> {
    let nm: Vec<u8> = a.pool.add(flag).to_le_bytes().to_vec();
    let idx: usize = a.add_node(
        &Spec::node(SET_NODE, seed)
            .prop(BOOL, "ExecuteEveryFrame", vec![0; 4])
            .idle(S32, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
            .linked(S32, "Value", from, 0)
            .constant(STR, FULL_NAME, nm),
    )?;
    a.params[idx].pl = [[0, 0], [0, 0], [0, 0], [0, 0], [0, 0], [1, 0], [0, 1], [0, 1], [0, 1], [0, 1]];
    Ok(idx)
}

fn add_set_int_const(a: &mut Ainb, flag: &str, val: i32, seed: &str) -> Res<usize> {
    let nm: Vec<u8> = a.pool.add(flag).to_le_bytes().to_vec();
    a.add_node(
        &Spec::node(SET_NODE, seed)
            .prop(BOOL, "ExecuteEveryFrame", vec![0; 4])
            .idle(S32, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
            .constant(S32, "Value", val.to_le_bytes().to_vec())
            .constant(STR, FULL_NAME, nm),
    )
}

fn add_inc_oneshot(a: &mut Ainb, flag: &str, val: i32, seed: &str) -> Res<usize> {
    let nm: Vec<u8> = a.pool.add(flag).to_le_bytes().to_vec();
    a.add_node(
        &Spec::node(ADD_ONESHOT_NODE, seed)
            .prop(BOOL, "ExecuteEveryFrame", vec![0; 4])
            .idle(S32, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
            .constant(S32, "Value", val.to_le_bytes().to_vec())
            .constant(STR, FULL_NAME, nm),
    )
}

fn add_cmp_int(a: &mut Ainb, flag: &str, limit: i32, smaller: usize, eq_big: usize, tag: &str) -> Res<usize> {
    let get_s: String = format!("ootrr-flair#get-{tag}");
    let cmp_s: String = format!("ootrr-flair#cmp-{tag}");
    let get: usize = add_get_int(a, flag, &get_s)?;
    let cmp: usize = a.add_node(
        &Spec::node(CMP_NODE, &cmp_s)
            .prop(BOOL, "NoChangeWhenChildIsBusy", vec![0; 4])
            .prop(BOOL, "SelectChildOnEnterOnly", vec![0; 4])
            .linked(S32, "ValueA", get, 0)
            .constant(S32, "ValueB", limit.to_le_bytes().to_vec())
            .kid(smaller, "Smaller")
            .kid(eq_big, "Equal")
            .kid(eq_big, "Bigger"),
    )?;
    a.params[cmp].pl = [[0, 0], [0, 0], [3, 0], [0, 3], [0, 3], [1, 3], [0, 4], [0, 4], [0, 4], [0, 4]];
    Ok(cmp)
}

fn check_and_write(a: &Ainb, label: &str) -> Res<Vec<u8>> {
    let bad: Vec<String> = audit(a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("flair {label}: patched graph fails audit: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out {
        return Err(E::Msg(format!("flair {label}: patched graph does not read back")));
    }
    Ok(out)
}

pub fn add_retry_count(a: &mut Ainb) -> Res<usize> {
    if (0..a.els.len()).any(|i| a.in_str(i, FULL_NAME) == Some(GAME_OVER_COUNT)) {
        return Err(E::Format("flair retry: the Retry graph already carries counters"));
    }
    let seq: usize = after_destroy(a)?;
    let mut pre: Vec<usize> = Vec::with_capacity(SAVED_COUNTERS.len());
    let mut post: Vec<usize> = Vec::with_capacity(SAVED_COUNTERS.len() + 4);
    for (idx, &(saved_flag, carry_flag)) in SAVED_COUNTERS.iter().enumerate() {
        let g1: usize = add_get_int(a, saved_flag, &format!("ootrr-flair#retry-gs-{idx}"))?;
        let s1: usize = add_set_int_linked(a, carry_flag, g1, &format!("ootrr-flair#retry-sc-{idx}"))?;
        let g2: usize = add_get_int(a, carry_flag, &format!("ootrr-flair#retry-gc-{idx}"))?;
        let s2: usize = add_set_int_linked(a, saved_flag, g2, &format!("ootrr-flair#retry-ss-{idx}"))?;
        pre.push(s1);
        post.push(s2);
    }
    let hud_nm: Vec<u8> = a.pool.add(HUD_SCREEN).to_le_bytes().to_vec();
    let unload: usize = a.add_node(
        &Spec::node(UNLOAD_NODE, "ootrr-flair#retry-hud-unload")
            .constant(BOOL, "IsDirect", 1u32.to_le_bytes().to_vec())
            .constant(STR, "ScreenName", hud_nm.clone()),
    )?;
    let load: usize = a.add_node(
        &Spec::node(LOAD_NODE, "ootrr-flair#retry-hud-load")
            .prop(BOOL, "ExecuteEveryFrame", vec![0; 4])
            .constant(STR, "ScreenName", hud_nm),
    )?;
    post.push(unload);
    post.push(load);
    let b: u32 = match a.params[seq].group(2).last().map(|g| g.b) {
        Some(b) => b,
        None => a.pool.add(""),
    };
    for (i, node) in pre.into_iter().enumerate() {
        a.params[seq].add_plug(2, i, Plug { a: node as u32, b, extra: Vec::new() })?;
    }
    let first_post: usize = post[0];
    for node in post {
        let at: usize = a.params[seq].group(2).len();
        a.params[seq].add_plug(2, at, Plug { a: node as u32, b, extra: Vec::new() })?;
    }
    Ok(first_post)
}

pub fn patch_retry_ainb(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    add_retry_count(&mut a)?;
    check_and_write(&a, "retry")
}

fn add_sequential(a: &mut Ainb, seed: &str, next_in_frame: bool, kids: &[usize]) -> Res<usize> {
    let nif: Vec<u8> = u32::from(next_in_frame).to_le_bytes().to_vec();
    let mut s: Spec = Spec::composite(SEQUENTIAL, seed)
        .prop(S32, "BusyPolicy", vec![0; 4])
        .prop(S32, "NumLoop", vec![0; 4])
        .prop(S32, "PlayPolicy", vec![0; 4])
        .prop(S32, "ResultPolicy", vec![0; 4])
        .prop(BOOL, "IsDelayJudge", vec![0; 4])
        .prop(BOOL, "IsLoop", vec![0; 4])
        .prop(BOOL, "IsUpdateNextInFrame", nif);
    for &k in kids {
        s = s.kid(k, "");
    }
    a.add_node(&s)
}

pub fn patch_main_update_ainb(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if (0..a.els.len()).any(|i| a.in_str(i, FULL_NAME) == Some(PLAY_FRAMES)) {
        return Err(E::Format("flair playtime: MainUpdate already ticks playtime"));
    }
    if a.els.is_empty() || a.el_type(0) != SIMULTANEOUS {
        return Err(E::Format("flair playtime: MainUpdate node 0 is not Simultaneous"));
    }
    let inc_h: usize = add_inc_oneshot(&mut a, PLAY_HOURS, 1, "ootrr-flair#inc-hours")?;
    let cap_h: usize = add_set_int_const(&mut a, PLAY_HOURS, 999, "ootrr-flair#cap-hours")?;
    let step_h: usize = add_cmp_int(&mut a, PLAY_HOURS, 999, inc_h, cap_h, "hours")?;

    let zero_mt: usize = add_set_int_const(&mut a, PLAY_MIN_TENS, 0, "ootrr-flair#zero-mt")?;
    let roll_mt: usize = add_sequential(&mut a, "ootrr-flair#roll-mt", true, &[zero_mt, step_h])?;
    let inc_mt: usize = add_inc_oneshot(&mut a, PLAY_MIN_TENS, 1, "ootrr-flair#inc-mt")?;
    let step_mt: usize = add_cmp_int(&mut a, PLAY_MIN_TENS, 5, inc_mt, roll_mt, "mt")?;

    let zero_mo: usize = add_set_int_const(&mut a, PLAY_MIN_ONES, 0, "ootrr-flair#zero-mo")?;
    let roll_mo: usize = add_sequential(&mut a, "ootrr-flair#roll-mo", true, &[zero_mo, step_mt])?;
    let inc_mo: usize = add_inc_oneshot(&mut a, PLAY_MIN_ONES, 1, "ootrr-flair#inc-mo")?;
    let step_mo: usize = add_cmp_int(&mut a, PLAY_MIN_ONES, 9, inc_mo, roll_mo, "mo")?;

    let zero_f: usize = add_set_int_const(&mut a, PLAY_FRAMES, 0, "ootrr-flair#zero-f")?;
    let roll_f: usize = add_sequential(&mut a, "ootrr-flair#roll-f", true, &[zero_f, step_mo])?;
    let f_nm: Vec<u8> = a.pool.add(PLAY_FRAMES).to_le_bytes().to_vec();
    let inc_f: usize = a.add_node(
        &Spec::node(ADD_EXEC_NODE, "ootrr-flair#inc-f")
            .idle(S32, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
            .constant(S32, "Value", 1i32.to_le_bytes().to_vec())
            .constant(STR, FULL_NAME, f_nm),
    )?;
    let root_cmp: usize = add_cmp_int(&mut a, PLAY_FRAMES, PLAY_FRAMES_PER_MIN, inc_f, roll_f, "frames")?;
    let at: usize = a.params[0].group(2).len();
    let label: u32 = a.pool.add(&format!("Child {}", at + 1));
    a.params[0].add_plug(2, at, Plug { a: root_cmp as u32, b: label, extra: Vec::new() })?;
    check_and_write(&a, "main_update")
}

fn in_bool_const(a: &Ainb, i: usize, name: &str) -> Option<bool> {
    let x: Input = a.input(BOOL, a.find_in(i, BOOL, name)?)?;
    if x.src >= 0 {
        return None;
    }
    Some(x.val.first().is_some_and(|b| *b != 0))
}

fn shown_screen_parent(a: &Ainb, screen: &str) -> Res<usize> {
    let mut hits: Vec<usize> = Vec::new();
    for i in a.find_els(VISIBLE_NODE) {
        if a.in_str(i, "ScreenName") != Some(screen) || in_bool_const(a, i, "IsVisible") != Some(true) {
            continue;
        }
        let (p, _): (usize, usize) = a.parent_of(i)?;
        if a.el_type(p) == SIMULTANEOUS {
            hits.push(p);
        }
    }
    match hits.as_slice() {
        [one] => Ok(*one),
        [] => Err(E::Msg(format!("flair ui: no Simultaneous node shows {screen}"))),
        _ => Err(E::Msg(format!("flair ui: more than one Simultaneous node shows {screen}"))),
    }
}

fn append_kid(a: &mut Ainb, parent: usize, kid: usize) -> Res<()> {
    let b: u32 = match a.params[parent].group(2).last().map(|g| g.b) {
        Some(b) => b,
        None => a.pool.add(""),
    };
    let at: usize = a.params[parent].group(2).len();
    a.params[parent].add_plug(2, at, Plug { a: kid as u32, b, extra: Vec::new() })
}

fn str_val(a: &mut Ainb, s: &str) -> Vec<u8> {
    a.pool.add(s).to_le_bytes().to_vec()
}

fn redirect_children(a: &mut Ainb, from: usize, to: usize) -> usize {
    let mut n: usize = 0;
    for i in 0..a.params.len() {
        if i == to {
            continue;
        }
        let b: usize = a.params[i].pl[2][1] as usize;
        let c: usize = a.params[i].pl[2][0] as usize;
        for g in a.params[i].plugs.iter_mut().skip(b).take(c) {
            if g.a as usize == from {
                g.a = to as u32;
                n += 1;
            }
        }
    }
    n
}

pub fn patch_menu_refresh_ainb(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if a.find_els(LOAD_OPEN_NODE).into_iter().any(|i| a.in_str(i, "ScreenName") == Some(PAUSE_SCREEN)) {
        return Err(E::Format("flair menu refresh: the graph already reloads the pause overlay"));
    }
    let parent: usize = shown_screen_parent(&a, PAUSE_SCREEN)?;
    let unload_nm: Vec<u8> = str_val(&mut a, PAUSE_SCREEN);
    let unload: usize = a.add_node(
        &Spec::node(UNLOAD_ONESHOT_NODE, "ootrr-flair#pause-unload")
            .prop(BOOL, "ExecuteEveryFrame", vec![0; 4])
            .constant(STR, "ScreenName", unload_nm),
    )?;
    let load_nm: Vec<u8> = str_val(&mut a, PAUSE_SCREEN);
    let load_open: usize = a.add_node(&Spec::node(LOAD_OPEN_NODE, "ootrr-flair#pause-load-open").constant(STR, "ScreenName", load_nm))?;
    let seq: usize = add_sequential(&mut a, "ootrr-flair#pause-refresh", true, &[unload, load_open, parent])?;
    let mut moved: usize = redirect_children(&mut a, parent, seq);
    if moved == 0 && graft_root(&a) == Some(parent) {
        set_root(&mut a, seq)?;
        moved += 1;
    }
    if moved == 0 {
        return Err(E::Format("flair menu refresh: nothing pointed at the pause overlay node"));
    }
    check_and_write(&a, "menu refresh")
}

fn subtitle_query(a: &Ainb) -> Res<usize> {
    let hits: Vec<usize> = a
        .find_els(GET_BOOL_NODE)
        .into_iter()
        .filter(|&i| a.in_str(i, "GameDataName") == Some(SUBTITLES))
        .filter(|&i| {
            let src: Option<i16> = a.find_in(i, PTR, "ParentStruct").and_then(|g| a.input(PTR, g)).map(|x| x.src);
            src.and_then(|s| usize::try_from(s).ok()).is_some_and(|s| s < a.els.len() && a.el_name(s) == GET_STRUCT_NODE && a.in_str(s, FULL_NAME) == Some(OPTION_DATA))
        })
        .collect();
    match hits.as_slice() {
        [one] => Ok(*one),
        [] => Err(E::Format("flair hud toggle: no OptionData.VoiceSubtitle query in the graph")),
        _ => Err(E::Format("flair hud toggle: more than one OptionData.VoiceSubtitle query in the graph")),
    }
}

fn add_stop(a: &mut Ainb, frame: f32, seed: &str) -> Res<usize> {
    let anim: Vec<u8> = str_val(a, HUD_TOGGLE_ANIM.0);
    let screen: Vec<u8> = str_val(a, HUD_SCREEN);
    a.add_node(
        &Spec::node(STOP_ANIM_NODE, seed)
            .prop(BOOL, "ExecuteEveryFrame", vec![0; 4])
            .constant(F32, "Frame", frame.to_le_bytes().to_vec())
            .constant(STR, "AnimationName", anim)
            .constant(STR, "ScreenName", screen),
    )
}

pub fn patch_hud_toggle_ainb(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if a.find_els(STOP_ANIM_NODE).into_iter().any(|i| a.in_str(i, "ScreenName") == Some(HUD_SCREEN) && a.in_str(i, "AnimationName") == Some(HUD_TOGGLE_ANIM.0)) {
        return Err(E::Format("flair hud toggle: the graph already toggles the HUD icons"));
    }
    let parent: usize = shown_screen_parent(&a, HUD_SCREEN)?;
    let query: usize = subtitle_query(&a)?;
    let show: usize = add_stop(&mut a, HUD_SHOWN_FRAME, "ootrr-flair#hud-icons-show")?;
    let hide: usize = add_stop(&mut a, HUD_HIDDEN_FRAME, "ootrr-flair#hud-icons-hide")?;
    let mut sel: Spec = Spec::composite(BOOL_SELECTOR, "ootrr-flair#hud-icons-toggle")
        .prop(S32, "CalculateTiming", vec![0; 4])
        .prop(BOOL, "ChildFrameSync", vec![0; 4])
        .prop(BOOL, "InputValue", vec![0; 4])
        .prop(BOOL, "IsNoSelectWhenChildBusy", vec![0; 4])
        .linked(BOOL, "Input", query, 0)
        .kid(show, "True")
        .kid(hide, "False");
    sel.link_extra = 8;
    let node: usize = a.add_node(&sel)?;
    append_kid(&mut a, parent, node)?;
    check_and_write(&a, "hud toggle")
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &P) -> Res<()> {
    crate::story_skip::stage_late(rf, late, work, OVER_FLOW, patch_game_over_flow)?;
    crate::story_skip::stage_late(rf, late, work, BOOT_FLOW, patch_boot_flow)?;
    let have = |p: &str| -> Option<Vec<u8>> { std::fs::read(p.split('/').fold(work.to_path_buf(), |a, s| a.join(s))).ok() };
    late.push(crate::qol::edit_plain(rf, &have, RETRY_AINB, patch_retry_ainb)?);
    late.push(crate::qol::edit_plain(rf, &have, MAIN_UPDATE_AINB, patch_main_update_ainb)?);
    late.push(crate::qol::edit_plain(rf, &have, PLUS_MENU_AINB, patch_menu_refresh_ainb)?);
    late.push(crate::qol::edit_plain(rf, &have, MINUS_MENU_AINB, patch_menu_refresh_ainb)?);
    late.push(crate::qol::edit_plain(rf, &have, UI_FOR_MENU_AINB, patch_hud_toggle_ainb)?);
    late.push(crate::qol::edit_plain(rf, &have, UI_FOR_EVENT_AINB, patch_hud_toggle_ainb)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::build::ROLE;
    use crate::ainb::{Input, Param};
    use crate::difficulty::flows::{Keep, BOOT_FILE, OVER_FILE};
    use std::path::PathBuf as PB;

    fn romfs() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack/ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    fn check_over(obf: &mut Bf) {
        let orig_main: u16 = obf.flows.iter().find(|f| f.name == OVER_FLOW).unwrap().entries.iter().find(|e| e.name == DISPLAY_OVER).unwrap().main;
        patch_game_over_flow(obf).unwrap();
        let fl: &Flow = obf.flows.iter().find(|f| f.name == OVER_FLOW).unwrap();
        let inc: u16 = fl.events.iter().position(|e| e.name == INC_NAME).unwrap() as u16;
        assert_eq!(fl.entries.iter().find(|e| e.name == DISPLAY_OVER).unwrap().main, inc);
        match &fl.events[inc as usize].kind {
            Kind::Action { next, actor, act, params: Some(c) } => {
                assert_eq!(*next, orig_main);
                assert_eq!(fl.actors[*actor as usize].name, DATA);
                assert_eq!(fl.actors[*actor as usize].actions[*act as usize], ADD_INT);
                assert_eq!(c.get("GameDataName"), Some(&Val::Str(GAME_OVER_COUNT.to_string())));
                assert_eq!(c.get("Value"), Some(&Val::Int(1)));
            }
            _ => panic!("the death step must be an action with params"),
        }
        let res: &Event = fl.events.iter().find(|e| e.name == RES_NAME).unwrap();
        match &res.kind {
            Kind::Action { actor, act, params: Some(c), .. } => {
                assert_eq!(fl.actors[*actor as usize].name, DATA);
                assert_eq!(fl.actors[*actor as usize].actions[*act as usize], SET_STR);
                assert_eq!(c.get("GameDataName"), Some(&Val::Str(BOOT_KEY.to_string())));
                assert_eq!(c.get("Value"), Some(&Val::Str(BOOT_FLOW.to_string())));
            }
            _ => panic!("the reserve boot step must be an action with params"),
        }
        let out: Vec<u8> = obf.write().unwrap();
        assert_eq!(&Bf::parse(&out).unwrap(), &*obf);
        assert!(patch_game_over_flow(obf).is_err());
    }

    #[test]
    fn real_romfs_game_over_and_boot_flows_count_and_autosave_on_retry() {
        let Some(mut rf) = romfs() else { return };
        let oraw: Vec<u8> = rf.read_zs(OVER_FILE).unwrap();
        check_over(&mut Bf::parse(&oraw).unwrap());
        let lraw: Vec<u8> = crate::difficulty::flows::lose_heart_with(&oraw).unwrap();
        check_over(&mut Bf::parse(&lraw).unwrap());

        let braw: Vec<u8> = rf.read_zs(BOOT_FILE).unwrap();
        let mut b1: Bf = Bf::parse(&braw).unwrap();
        patch_boot_flow(&mut b1).unwrap();
        let f1: &Flow = b1.flows.iter().find(|f| f.name == BOOT_FLOW).unwrap();
        assert!(f1.events.iter().any(|e| e.name == GATE_NAME));
        assert!(f1.events.iter().any(|e| e.name == SAVE_NAME));
        assert_eq!(Bf::parse(&b1.write().unwrap()).unwrap(), b1);
        assert!(patch_boot_flow(&mut b1).is_err());

        let lbraw: Vec<u8> = crate::difficulty::flows::lose_heart_boot_with(&braw, Keep::Count).unwrap();
        let mut b2: Bf = Bf::parse(&lbraw).unwrap();
        patch_boot_flow(&mut b2).unwrap();
        let f2: &Flow = b2.flows.iter().find(|f| f.name == BOOT_FLOW).unwrap();
        let save_idx: u16 = f2.events.iter().position(|e| e.name == SAVE_NAME).unwrap() as u16;
        assert!(f2.events.iter().any(|e| e.name.starts_with(HEART_MARK) && matches!(e.kind, Kind::Action { next, .. } if next == save_idx)));
        assert_eq!(Bf::parse(&b2.write().unwrap()).unwrap(), b2);
        assert!(patch_boot_flow(&mut b2).is_err());
    }

    #[test]
    fn real_romfs_retry_graph_carries_all_counters_and_reloads_screens() {
        let Some(rf) = romfs() else { return };
        let raw: Vec<u8> = rf.read(RETRY_AINB).unwrap();
        let before: Ainb = Ainb::parse(&raw).unwrap();
        let seq: usize = after_destroy(&before).unwrap();
        let kids_before: Vec<u32> = before.params[seq].group(2).iter().map(|g| g.a).collect();
        assert!(!kids_before.is_empty());

        let out: Vec<u8> = patch_retry_ainb(&raw).unwrap();
        let back: Ainb = Ainb::parse(&out).unwrap();
        assert!(audit(&back).is_empty(), "{:?}", audit(&back));
        assert_eq!(back.write().unwrap(), out);
        assert_eq!(back.els.len(), before.els.len() + SAVED_COUNTERS.len() * 4 + 2);
        let kids: Vec<u32> = back.params[seq].group(2).iter().map(|g| g.a).collect();
        assert_eq!(kids.len(), kids_before.len() + SAVED_COUNTERS.len() * 2 + 2);
        let screens: Vec<&str> = (before.els.len()..back.els.len()).filter_map(|i| back.in_str(i, "ScreenName")).collect();
        assert_eq!(screens, vec![HUD_SCREEN, HUD_SCREEN]);
        assert_eq!(&kids[SAVED_COUNTERS.len()..SAVED_COUNTERS.len() + kids_before.len()], kids_before.as_slice());
        assert!(patch_retry_ainb(&out).is_err());
    }

    #[test]
    fn real_romfs_playtime_sequence_graph_audits_cleanly() {
        let Some(rf) = romfs() else { return };
        let raw: Vec<u8> = rf.read(MAIN_UPDATE_AINB).unwrap();
        let out: Vec<u8> = patch_main_update_ainb(&raw).unwrap();
        let back: Ainb = Ainb::parse(&out).unwrap();
        assert!(audit(&back).is_empty(), "{MAIN_UPDATE_AINB}: {:?}", audit(&back));
        assert_eq!(back.write().unwrap(), out, "{MAIN_UPDATE_AINB}");
        assert!(patch_main_update_ainb(&out).is_err(), "{MAIN_UPDATE_AINB} patched twice");
        let before_n: usize = Ainb::parse(&raw).unwrap().els.len();
        assert!((before_n..back.els.len()).all(|i| back.in_str(i, "ScreenName").is_none()), "MainUpdate must not touch screens");
    }

    fn f32_in(a: &Ainb, i: usize, name: &str) -> f32 {
        let x: Input = a.input(F32, a.find_in(i, F32, name).unwrap()).unwrap();
        f32::from_le_bytes([x.val[0], x.val[1], x.val[2], x.val[3]])
    }

    fn kids_of(a: &Ainb, i: usize) -> Vec<(usize, String)> {
        a.params[i].group(2).iter().map(|g| (g.a as usize, a.s(g.b).to_string())).collect()
    }

    #[test]
    fn real_romfs_plus_and_minus_menus_refresh_playtime_and_deaths_when_the_overlay_shows() {
        let Some(rf) = romfs() else { return };
        for (path, want_parent) in [(PLUS_MENU_AINB, 130usize), (MINUS_MENU_AINB, 5usize)] {
            let raw: Vec<u8> = rf.read(path).unwrap();
            let before: Ainb = Ainb::parse(&raw).unwrap();
            let parent: usize = shown_screen_parent(&before, PAUSE_SCREEN).unwrap();
            assert_eq!(parent, want_parent, "{path}");
            let kids_before: Vec<(usize, String)> = kids_of(&before, parent);
            let out: Vec<u8> = patch_menu_refresh_ainb(&raw).unwrap();
            let back: Ainb = Ainb::parse(&out).unwrap();
            assert!(audit(&back).is_empty(), "{path}: {:?}", audit(&back));
            assert_eq!(back.write().unwrap(), out);
            assert_eq!(back.els.len(), before.els.len() + 3, "{path}");
            let seq: usize = back.els.len() - 1;
            assert_eq!(back.el_type(seq), SEQUENTIAL, "{path}");
            let steps: Vec<(usize, String)> = kids_of(&back, seq);
            assert_eq!(steps.len(), 3, "{path}");
            assert_eq!(back.el_name(steps[0].0), UNLOAD_ONESHOT_NODE, "{path}");
            assert_eq!(back.el_name(steps[1].0), LOAD_OPEN_NODE, "{path}");
            assert_eq!(steps[2].0, parent, "{path}");
            for (node, _) in &steps[..2] {
                assert_eq!(back.in_str(*node, "ScreenName"), Some(PAUSE_SCREEN), "{path}");
            }
            assert_eq!(kids_of(&back, parent), kids_before, "{path}");
            let owners: Vec<usize> = (0..back.els.len()).filter(|i| kids_of(&back, *i).iter().any(|k| k.0 == parent)).collect();
            assert_eq!(owners, vec![seq], "{path}");
            assert!(patch_menu_refresh_ainb(&out).is_err(), "{path} patched twice");
        }
    }

    #[test]
    fn real_romfs_hud_icons_follow_the_subtitle_option_when_the_hud_shows() {
        let Some(rf) = romfs() else { return };
        let vanilla_sel: Ainb = Ainb::parse(&rf.read(UI_FOR_MENU_AINB).unwrap()).unwrap();
        let like: usize = 61;
        assert_eq!(vanilla_sel.el_type(like), BOOL_SELECTOR);
        for (path, want_parent, want_query) in [(UI_FOR_MENU_AINB, 43usize, 73usize), (UI_FOR_EVENT_AINB, 54usize, 92usize)] {
            let raw: Vec<u8> = rf.read(path).unwrap();
            let before: Ainb = Ainb::parse(&raw).unwrap();
            assert_eq!(shown_screen_parent(&before, HUD_SCREEN).unwrap(), want_parent, "{path}");
            assert_eq!(subtitle_query(&before).unwrap(), want_query, "{path}");
            let kids_before: Vec<(usize, String)> = kids_of(&before, want_parent);
            let out: Vec<u8> = patch_hud_toggle_ainb(&raw).unwrap();
            let back: Ainb = Ainb::parse(&out).unwrap();
            assert!(audit(&back).is_empty(), "{path}: {:?}", audit(&back));
            assert_eq!(back.write().unwrap(), out);
            assert_eq!(back.els.len(), before.els.len() + 3, "{path}");
            let kids: Vec<(usize, String)> = kids_of(&back, want_parent);
            assert_eq!(&kids[..kids_before.len()], kids_before.as_slice(), "{path}");
            let sel: usize = kids.last().unwrap().0;
            assert_eq!(kids.len(), kids_before.len() + 1);
            assert_eq!(back.el_type(sel), BOOL_SELECTOR);
            assert_eq!(shape(&back, sel), shape(&vanilla_sel, like), "{path}");
            assert_eq!(back.params[sel].pl, vanilla_sel.params[like].pl, "{path}");
            let link: &Plug = &back.params[sel].group(0)[0];
            assert_eq!((link.a as usize, back.s(link.b), link.extra.len()), (want_query, "Input", 8));
            let x: Input = back.input(BOOL, back.find_in(sel, BOOL, "Input").unwrap()).unwrap();
            assert_eq!((x.src as usize, x.plug), (want_query, 0));
            let branch: Vec<(usize, String)> = kids_of(&back, sel);
            assert_eq!(branch.iter().map(|k| k.1.as_str()).collect::<Vec<&str>>(), vec!["True", "False"]);
            for ((node, _), frame) in branch.iter().zip([HUD_SHOWN_FRAME, HUD_HIDDEN_FRAME]) {
                assert_eq!(back.el_name(*node), STOP_ANIM_NODE);
                assert_eq!(back.in_str(*node, "ScreenName"), Some(HUD_SCREEN));
                assert_eq!(back.in_str(*node, "AnimationName"), Some(HUD_TOGGLE_ANIM.0));
                assert_eq!(f32_in(&back, *node, "Frame"), frame);
            }
            assert!(patch_hud_toggle_ainb(&out).is_err(), "{path} patched twice");
        }
    }

    fn shape(a: &Ainb, i: usize) -> Vec<String> {
        let p: &Param = &a.params[i];
        let mut s: Vec<String> = vec![format!("type {} role {}", a.el_type(i), a.els[i][ROLE])];
        for k in 0..6 {
            for g in p.pe[k][0] as usize..(p.pe[k][0] + p.pe[k][1]) as usize {
                s.push(format!("prop {k} {}", a.prop_name(k, g).unwrap_or("?")));
            }
        }
        for k in 0..6 {
            for g in a.input_ids(i, k) {
                let x: Input = a.input(k, g).unwrap();
                s.push(format!("in {k} {}", a.s(x.name)));
            }
        }
        for k in 0..6 {
            s.push(format!("outs {k} {}", p.ioe[k][3]));
        }
        s
    }

    #[test]
    fn real_romfs_added_node_has_the_shape_of_the_games_own() {
        let Some(rf) = romfs() else { return };
        let checked: [&str; 10] = [
            GET_NODE,
            SET_NODE,
            ADD_ONESHOT_NODE,
            ADD_EXEC_NODE,
            CMP_NODE,
            UNLOAD_NODE,
            LOAD_NODE,
            UNLOAD_ONESHOT_NODE,
            LOAD_OPEN_NODE,
            STOP_ANIM_NODE,
        ];
        let mut by_name: std::collections::HashMap<&str, Vec<Vec<String>>> = std::collections::HashMap::new();
        for f in rf.list("Sequence").unwrap() {
            if !f.ends_with(".ainb") {
                continue;
            }
            let a: Ainb = Ainb::parse(&rf.read(&f).unwrap()).unwrap();
            for name in checked {
                for i in a.find_els(name) {
                    by_name.entry(name).or_default().push(shape(&a, i));
                }
            }
        }
        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for (path, f) in [
            (RETRY_AINB, patch_retry_ainb as fn(&[u8]) -> Res<Vec<u8>>),
            (MAIN_UPDATE_AINB, patch_main_update_ainb as fn(&[u8]) -> Res<Vec<u8>>),
            (PLUS_MENU_AINB, patch_menu_refresh_ainb as fn(&[u8]) -> Res<Vec<u8>>),
            (MINUS_MENU_AINB, patch_menu_refresh_ainb as fn(&[u8]) -> Res<Vec<u8>>),
            (UI_FOR_MENU_AINB, patch_hud_toggle_ainb as fn(&[u8]) -> Res<Vec<u8>>),
            (UI_FOR_EVENT_AINB, patch_hud_toggle_ainb as fn(&[u8]) -> Res<Vec<u8>>),
        ] {
            let raw: Vec<u8> = rf.read(path).unwrap();
            let before_n: usize = Ainb::parse(&raw).unwrap().els.len();
            let back: Ainb = Ainb::parse(&f(&raw).unwrap()).unwrap();
            for idx in before_n..back.els.len() {
                let name: &str = back.el_name(idx);
                if !checked.contains(&name) {
                    continue;
                }
                let want: &Vec<Vec<String>> = by_name.get(name).unwrap_or_else(|| panic!("{name}: no vanilla node to compare"));
                seen.insert(checked.iter().copied().find(|c| *c == name).unwrap());
                let have: Vec<String> = shape(&back, idx);
                assert!(want.iter().any(|w| *w == have), "{path} {name}: {have:?} matches none of {want:?}");
            }
        }
        assert!(seen.contains(UNLOAD_ONESHOT_NODE) && seen.contains(LOAD_OPEN_NODE) && seen.contains(STOP_ANIM_NODE), "{seen:?}");
    }

    #[test]
    fn retry_patch_refuses_a_graph_without_do_after_destroy_banc() {
        let Some(rf) = romfs() else { return };
        let mut a: Ainb = Ainb::parse(&rf.read(RETRY_AINB).unwrap()).unwrap();
        let other: u32 = a.pool.add("SomethingElse");
        let target: u32 = a.pool.find(AFTER_DESTROY).unwrap();
        for p in a.params.iter_mut() {
            for g in p.plugs.iter_mut() {
                if g.b == target {
                    g.b = other;
                }
            }
        }
        assert!(add_retry_count(&mut a).is_err());
    }
}
