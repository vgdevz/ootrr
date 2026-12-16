use crate::bfevfl::{Bf, Case, Flow, Kind};
use crate::error::{Error, Res};
use crate::romfs::Romfs;
use crate::staging::Out;

use super::guard::{self, text};

pub const MINIGAME: &str = "Minigame_CatchCucco";
pub const BANC_GO: &str = "Dm_SY_BancChangeGo";
pub const FLOWS: [&str; 2] = [MINIGAME, BANC_GO];
pub const WAIT_QUERY: &str = "EventQueryCheckElapsedTime";
pub const WAIT_FLAG: &str = "CatchCucco_ElapsedTime";
pub const PASSED: u32 = 0;
pub const WAITING: u32 = 1;
pub const LOTTERY: &str = "EventTriggerMiniGameCatchCuccoPositionLottery";

pub const NOTE: &str = "After Anju's quest, her Cuccos are back out at their first spots every time you come back to Kakariko, instead of at random spots three days later.";

fn named<'a>(f: &'a Flow, actor: u16, i: u16, query: bool) -> Option<&'a str> {
    let a = f.actors.get(actor as usize)?;
    let v: &Vec<String> = if query { &a.queries } else { &a.actions };
    v.get(i as usize).map(|s| s.as_str())
}

fn waits(f: &Flow) -> Vec<usize> {
    (0..f.events.len())
        .filter(|&i| match &f.events[i].kind {
            Kind::Switch { actor, query, .. } => named(f, *actor, *query, true) == Some(WAIT_QUERY) && text(&f.events[i].kind, "GameDataName") == Some(WAIT_FLAG),
            _ => false,
        })
        .collect()
}

fn lotteries(f: &Flow) -> Vec<usize> {
    (0..f.events.len())
        .filter(|&i| match &f.events[i].kind {
            Kind::Action { actor, act, .. } => named(f, *actor, *act, false) == Some(LOTTERY),
            _ => false,
        })
        .collect()
}

pub fn no_wait(f: &mut Flow) -> Res<()> {
    let w: Vec<usize> = waits(f);
    let [i] = w.as_slice() else {
        return Err(Error::Msg(format!("cucco reset: expected one {WAIT_FLAG} wait in {}, found {}", f.name, w.len())));
    };
    let Kind::Switch { cases, .. } = &mut f.events[*i].kind else {
        return Err(Error::Format("cucco reset: the wait is not a switch"));
    };
    let to: u16 = cases.iter().find(|c| c.val == PASSED).map(|c| c.ev).ok_or(Error::Format("cucco reset: the wait has no passed case"))?;
    *cases = vec![Case { val: PASSED, ev: to }, Case { val: WAITING, ev: to }];
    Ok(())
}

pub fn no_lottery(f: &mut Flow) -> Res<()> {
    let l: Vec<usize> = lotteries(f);
    let [i] = l.as_slice() else {
        return Err(Error::Msg(format!("cucco reset: expected one {LOTTERY} in {}, found {}", f.name, l.len())));
    };
    let Kind::Action { next, .. } = f.events[*i].kind else {
        return Err(Error::Format("cucco reset: the lottery is not an action"));
    };
    let from: u16 = crate::bfevfl::idx(*i)?;
    if next == from || guard::retarget(f, from, next) == 0 {
        return Err(Error::Msg(format!("cucco reset: nothing leads to the lottery in {}", f.name)));
    }
    Ok(())
}

pub fn edit(flow: &str, b: &mut Bf) -> Res<()> {
    let f: &mut Flow = guard::flow_mut(b, flow)?;
    no_wait(f)?;
    no_lottery(f)
}

pub fn stage_late(rf: &mut Romfs, late: &mut Vec<Out>, work: &std::path::Path) -> Res<()> {
    for flow in FLOWS {
        crate::story_skip::stage_late(rf, late, work, flow, |b| edit(flow, b))?;
    }
    Ok(())
}
