use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Actor, Bf, Case, Cont, Event, Flow, Kind, Val};
use crate::error::{Error, Res};
use crate::story_skip::ENDING_FLOW;

const WRITE: &str = "ChallengeSystemActor.EventExecuteProgressChallengeStep";
const ROLLBACK: &str = "ChallengeSystemActor.EventExecuteRollbackChallengeStep";
const STEPS: [&str; 4] = ["Step01_00", "Step01_00_01", "Step01_00_02", "Step01_00_03"];
pub const PRELUDE_FLOW: &str = "AllSage";
const PRELUDE_STEP: &str = "Step01_01";
const LAST_SAGE_PLAYED: &str = "HavePlayedEvent.Dm_SageRoom_0010";
const HOLDS: u32 = 0;
const NOT: u32 = 1;

fn param<'a>(e: &'a Event, k: &str) -> Option<&'a Val> {
    e.kind.params()?.items.iter().find(|(n, _)| n == k).map(|(_, v)| v)
}

fn str_param<'a>(e: &'a Event, k: &str) -> Option<&'a str> {
    match param(e, k) {
        Some(Val::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn allsage_step<'a>(f: &Flow, e: &'a Event, what: &str) -> Option<&'a str> {
    let Kind::Action { actor, act, .. } = &e.kind else { return None };
    let a: &Actor = f.actors.get(usize::from(*actor))?;
    if format!("{}.{}", a.name, a.actions.get(usize::from(*act))?) != what || str_param(e, "ChallengeName") != Some("AllSage") {
        return None;
    }
    str_param(e, "StepName").or_else(|| str_param(e, "ChallengeStep"))
}

fn point(k: &mut Kind, from: u16, to: u16) {
    match k {
        Kind::Action { next, .. } | Kind::Sub { next, .. } | Kind::Join { next } => {
            if *next == from {
                *next = to;
            }
        }
        Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => {
            for c in cases.iter_mut().filter(|c| c.ev == from) {
                c.ev = to;
            }
        }
        Kind::Fork { join, forks } => {
            if *join == from {
                *join = to;
            }
            for x in forks.iter_mut().filter(|x| **x == from) {
                *x = to;
            }
        }
        Kind::Label { .. } => {}
    }
}

fn skip_when(f: &mut Flow, i: usize, query: &str, flag: &str, name: &str) -> Res<()> {
    let (a, q): (u16, u16) = crate::dungeon_credit::query_slot(f, "GameDataActor", query)?;
    let w: u16 = crate::bfevfl::idx16(i)?;
    let Kind::Action { next, .. } = f.events[i].kind else {
        return Err(Error::Format("sage order: the guarded event is not an action"));
    };
    let mut cases: Vec<Case> = vec![Case { val: NOT, ev: w }];
    if next != NONE {
        cases.push(Case { val: HOLDS, ev: next });
    }
    let mut items: Vec<(String, Val)> = vec![("GameDataName".to_string(), Val::Str(flag.to_string()))];
    if query == "EventQueryIsGameDataBool" {
        items.push(("Index".to_string(), Val::Int(-1)));
    }
    let at: u16 = crate::bfevfl::idx16(f.events.len())?;
    for e in f.events.iter_mut() {
        point(&mut e.kind, w, at);
    }
    for e in f.entries.iter_mut().filter(|e| e.main == w) {
        e.main = at;
    }
    f.events.push(Event { name: format!("{name}{i}"), kind: Kind::Switch { actor: a, query: q, cases, params: Some(Cont { items }) } });
    Ok(())
}

pub fn patch(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == ENDING_FLOW).ok_or(Error::Format("sage order: the dungeon ending flow is missing"))?;
    let writes: Vec<(usize, &'static str)> =
        f.events.iter().enumerate().filter_map(|(i, e)| allsage_step(f, e, WRITE).and_then(|s| STEPS.iter().find(|x| **x == s)).map(|s| (i, *s))).collect();
    if !STEPS.iter().all(|s| writes.iter().any(|(_, w)| w == s)) {
        return Err(Error::Msg(format!("sage order: the dungeon endings write {:?} of the early AllSage steps, expected all of {STEPS:?}, the game files differ", writes.iter().map(|(_, s)| *s).collect::<Vec<_>>())));
    }
    for (i, step) in writes {
        skip_when(f, i, "EventQueryIsGameDataBoolExp", &format!("AllSage_IsAfter_{step}_Exp"), "OOTRRSageOrder")?;
    }
    Ok(())
}

pub fn patch_prelude(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == PRELUDE_FLOW).ok_or(Error::Format("sage order: AllSage has no AllSage flow"))?;
    let hits: Vec<usize> = (0..f.events.len()).filter(|&i| allsage_step(f, &f.events[i], ROLLBACK) == Some(PRELUDE_STEP)).collect();
    if hits.is_empty() {
        return Err(Error::Msg(format!("sage order: AllSage no longer rolls back to {PRELUDE_STEP}, the game files differ")));
    }
    for i in hits {
        skip_when(f, i, "EventQueryIsGameDataBool", LAST_SAGE_PLAYED, "OOTRRPreludeOrder")?;
    }
    Ok(())
}
