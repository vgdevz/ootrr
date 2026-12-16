use crate::bfevfl::idx;
use std::collections::BTreeSet as BS;

use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Case, Cont, Event, Flow, Kind as Ev, Val};
use crate::boss_souls::{of_tag, Boss, Mode};
use crate::dungeon_grant::merge;
use crate::error::{Error as E, Res};
use crate::open_world::guard::{flow_mut, query_slot};
use crate::romfs::Romfs;
use crate::staging::Out;

pub const PATH: &str = "Event/EventFlow/Common_Dungeon_OpenShutterMove.bfevfl.zs";
pub const FLOW: &str = "Common_Dungeon_OpenShutterMove";
pub const ENTRY: &str = "UnlockGanonBossRoomMoveTo0";
pub const CALL: (&str, &str) = ("Defeat_Ganon", "InsideGanonCastle_Dungeon_BossAppear_1");
pub const TAG: &str = "Ganon";
const ASK: &str = "EventQueryIsGameDataBool";
const NAME: &str = "OOTRRSoulDoor";
const FADE: &str = "OOTRRSoulDoorFade";
const SOUND: &str = "SoundSystemActor";
const STOP: &str = "EventTriggerStopInGameBgm";

fn calls(f: &Flow) -> Vec<usize> {
    (0..f.events.len()).filter(|&i| matches!(&f.events[i].kind, Ev::Sub { flow, entry, .. } if flow == CALL.0 && entry == CALL.1)).collect()
}

fn stops(f: &Flow, main: u16) -> Vec<u16> {
    f.reach([main])
        .into_iter()
        .filter(|&i| match &f.events[usize::from(i)].kind {
            Ev::Action { actor, act, .. } => f.actors.get(usize::from(*actor)).is_some_and(|a| a.name == SOUND && a.actions.get(usize::from(*act)).is_some_and(|x| x == STOP)),
            _ => false,
        })
        .collect()
}

fn leads_to(k: &Ev, to: u16) -> bool {
    match k {
        Ev::Action { next, .. } | Ev::Sub { next, .. } | Ev::Join { next } => *next == to,
        Ev::Switch { cases, .. } | Ev::SubSwitch { cases, .. } => cases.iter().any(|c| c.ev == to),
        Ev::Fork { join, forks } => *join == to || forks.contains(&to),
        Ev::Label { .. } => false,
    }
}

fn retarget(k: &mut Ev, to: u16, by: u16) {
    match k {
        Ev::Action { next, .. } | Ev::Sub { next, .. } | Ev::Join { next } if *next == to => *next = by,
        Ev::Switch { cases, .. } | Ev::SubSwitch { cases, .. } => {
            for c in cases.iter_mut().filter(|c| c.ev == to) {
                c.ev = by;
            }
        }
        _ => {}
    }
}

pub fn before(f: &mut Flow, main: u16, to: u16, name: &str, b: &Boss) -> Res<u16> {
    let inside: BS<u16> = f.reach([main]);
    let from: Vec<usize> = (0..f.events.len()).filter(|&i| leads_to(&f.events[i].kind, to)).collect();
    if from.is_empty() || from.iter().any(|&i| !inside.contains(&idx(i).unwrap_or(NONE))) || f.entries.iter().any(|e| e.main == to) {
        return Err(E::Msg(format!("boss souls: event {to} of {FLOW} is reached from outside {ENTRY} or from nothing, the game files differ")));
    }
    if from.iter().any(|&i| matches!(f.events[i].kind, Ev::Fork { .. })) {
        return Err(E::Msg(format!("boss souls: event {to} of {FLOW} starts a fork branch, the game files differ")));
    }
    let (a, q): (u16, u16) = query_slot(f, ASK)?;
    let ask: u16 = idx(f.events.len())?;
    let c: Cont = Cont { items: vec![("GameDataName".to_string(), Val::Str(b.flag.to_string())), ("Index".to_string(), Val::Int(-1))] };
    f.events.push(Event { name: name.to_string(), kind: Ev::Switch { actor: a, query: q, cases: vec![Case { val: 0, ev: to }, Case { val: 1, ev: NONE }], params: Some(c) } });
    for i in from {
        retarget(&mut f.events[i].kind, to, ask);
    }
    Ok(ask)
}

pub fn gate(f: &mut Flow, b: &Boss) -> Res<(u16, u16)> {
    if f.events.iter().any(|e| e.name == NAME || e.name == FADE) {
        return Err(E::Msg("boss souls: the Ganon boss door is already gated".to_string()));
    }
    let at: usize = match calls(f).as_slice() {
        [i] => *i,
        v => return Err(E::Msg(format!("boss souls: {FLOW} calls {}:{} {} times and not once, the game files differ", CALL.0, CALL.1, v.len()))),
    };
    let main: u16 = f.entries.iter().find(|e| e.name == ENTRY).map(|e| e.main).ok_or_else(|| E::Msg(format!("boss souls: {FLOW} has no entry {ENTRY}")))?;
    if !f.reach([main]).contains(&idx(at)?) {
        return Err(E::Msg(format!("boss souls: {ENTRY} does not reach the intro call, the game files differ")));
    }
    let stop: u16 = match stops(f, main).as_slice() {
        [i] => *i,
        v => return Err(E::Msg(format!("boss souls: {ENTRY} stops the music {} times and not once, the game files differ", v.len()))),
    };
    let quiet: u16 = before(f, main, stop, FADE, b)?;
    let intro: u16 = before(f, main, idx(at)?, NAME, b)?;
    if let Some(m) = crate::dungeon_credit::sound(f).first() {
        return Err(E::Msg(format!("boss souls: {FLOW} is broken after the soul gate, {m}")));
    }
    Ok((quiet, intro))
}

pub fn patch(raw: &[u8]) -> Res<Vec<u8>> {
    let b: &Boss = of_tag(TAG).ok_or(E::Format("boss souls: no Ganon row"))?;
    let mut bf: Bf = Bf::parse(raw)?;
    let f: &mut Flow = flow_mut(&mut bf, FLOW)?;
    gate(f, b)?;
    let out: Vec<u8> = bf.write_checked()?;
    Ok(out)
}

pub fn stage(rf: &mut Romfs, more: &mut Vec<Out>, m: Mode) -> Res<()> {
    if !m.ganon() {
        return Ok(());
    }
    merge(rf, more, PATH, patch)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn real() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            return None;
        }
        Romfs::open(&p).ok()
    }

    fn reached(f: &Flow, from: u16, soul: bool) -> BS<String> {
        let mut seen: BS<u16> = BS::new();
        let mut out: BS<String> = BS::new();
        let mut todo: Vec<u16> = vec![from];
        while let Some(i) = todo.pop() {
            if i == NONE || !seen.insert(i) {
                continue;
            }
            let e: &Event = &f.events[usize::from(i)];
            match &e.kind {
                Ev::Action { next, actor, act, .. } => {
                    let a: &crate::bfevfl::Actor = &f.actors[usize::from(*actor)];
                    out.insert(format!("{}.{}", a.name, a.actions[usize::from(*act)]));
                    out.insert(e.name.clone());
                    todo.push(*next);
                }
                Ev::Sub { next, flow, entry, .. } => {
                    out.insert(format!("call {flow}:{entry}"));
                    todo.push(*next);
                }
                Ev::Join { next } => todo.push(*next),
                Ev::Fork { join, forks } => todo.extend(std::iter::once(*join).chain(forks.iter().copied())),
                Ev::Switch { cases, .. } | Ev::SubSwitch { cases, .. } => {
                    let ours: bool = e.name == NAME || e.name == FADE;
                    let want: u32 = if ours && !soul { 1 } else { 0 };
                    todo.extend(cases.iter().filter(|c| !ours || c.val == want).map(|c| c.ev));
                }
                Ev::Label { .. } => {}
            }
        }
        out
    }

    #[test]
    fn the_ganon_boss_door_runs_the_intro_only_with_the_soul_and_is_a_plain_door_pass_without_it() {
        let Some(mut rf) = real() else { return };
        let raw: Vec<u8> = rf.read_zs(PATH).unwrap();
        let old: Bf = Bf::parse(&raw).unwrap();
        let new: Bf = Bf::parse(&patch(&raw).unwrap()).unwrap();
        let (o, n): (&Flow, &Flow) = (old.flows.iter().find(|f| f.name == FLOW).unwrap(), new.flows.iter().find(|f| f.name == FLOW).unwrap());
        assert_eq!(n.events.len(), o.events.len() + 2);
        let main: u16 = n.entries.iter().find(|e| e.name == ENTRY).unwrap().main;
        let vanilla: BS<String> = reached(o, main, true);
        let with: BS<String> = reached(n, main, true);
        let without: BS<String> = reached(n, main, false);
        let intro: String = format!("call {}:{}", CALL.0, CALL.1);
        let fade: &str = "UISystemActor.EventEventFadeOut";
        let stop: String = format!("{SOUND}.{STOP}");
        assert_eq!(with, vanilla);
        for k in [intro.as_str(), fade, stop.as_str()] {
            assert!(vanilla.contains(k), "{k}");
            assert!(!without.contains(k), "{k}");
        }
        let gone: BS<String> = vanilla.difference(&without).cloned().collect();
        let want: BS<String> = [intro, fade.to_string(), stop, "Event438".to_string(), "Event123".to_string(), "Event107".to_string()].into_iter().collect();
        assert_eq!(gone, want);
        for k in ["DoorShutter_EventStarter.EventDoorOpen", "DoorShutter_EventStarter.EventDoorClose", "DoorShutter_EventStarter.EventDoorUnlockChain", "GameDataActor.EventTriggerSetGameDataBool", "SoundSystemActor.EventSoundStartSound"] {
            assert!(without.contains(k), "{k}");
        }
        assert_eq!((0..o.events.len()).filter(|&i| o.events[i] != n.events[i]).count(), 2);
        assert!(crate::dungeon_credit::sound(n).is_empty());
        assert!(patch(&patch(&raw).unwrap()).is_err());
        for e in &o.entries {
            if e.name != ENTRY {
                assert_eq!(reached(o, e.main, true), reached(n, e.main, false), "{}", e.name);
            }
        }
        assert_eq!(calls(o).len(), 1);
        let owners: Vec<&str> = o.entries.iter().filter(|e| o.reach([e.main]).contains(&(calls(o)[0] as u16))).map(|e| e.name.as_str()).collect();
        assert_eq!(owners, vec![ENTRY]);
    }
}
