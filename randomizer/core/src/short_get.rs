use crate::bfevfl::{Bf, Flow, Kind, Val};
use crate::error::{Error, Res};
use crate::romfs::Romfs;
use crate::staging::Out;

pub const SETTING: &str = "item_get_short";
pub const FLOW: &str = "GetPouchContent";
pub const NOTE: &str = "Item gets say only \"You got X!\": item descriptions, the pickup window and the other lines after the get message are dropped. Gold Skulltula tokens say the count, and the small key count lines stay.";

const PAIRS: [(&str, &str); 2] = [
    ("Event16", "Event18"), // DefaultGetMessage: GetMessage, GetCaption
    ("Event23", "Event72"), // bottle sold to the ghost shop: GetCaption
];
const GHOST_SECOND: (&str, &str) = ("Event43", "Event71");

const BY_ITEM: &str = "Event60";
const DEFAULT: &str = "Event21";
const KEEP: [u32; 3] = [0x2, 0x9, 0xa];

const BY_BOTTLE: &str = "Event73";
const BOTTLE_DEFAULT: &str = "Event42";

const TOKEN_COUNT: &str = "Event66";
const TOKEN_LINE: (&str, &str) = ("Event64", "ActorMsg/PouchContent:Item_Token_Gold_SecondGetCaption");

const PICKUP_WINDOW: &str = "UISystemActor.EventTriggerRequestOpenPickUpWindow";
pub const WINDOW_FLOWS: [&str; 4] = ["Dm_SY_Get", "Dm_SY_Get_WithoutPlayer", "Dm_SY_Treasurebox", "Dm_SY_TreasureboxSmall"];

fn find(f: &Flow, name: &str) -> Res<usize> {
    f.events.iter().position(|e| e.name == name).ok_or_else(|| Error::Msg(format!("short get: {} has no {name}, the game files differ", f.name)))
}

fn message(f: &Flow, i: usize) -> Option<&str> {
    match f.events[i].kind.params().and_then(|c| c.get("MessageId")) {
        Some(Val::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn action(f: &Flow, i: usize) -> Option<String> {
    let Kind::Action { actor, act, .. } = &f.events[i].kind else {
        return None;
    };
    let a = f.actors.get(*actor as usize)?;
    Some(format!("{}.{}", a.name, a.actions.get(*act as usize)?))
}

fn next_mut(k: &mut Kind) -> Option<&mut u16> {
    match k {
        Kind::Action { next, .. } | Kind::Sub { next, .. } | Kind::Join { next } => Some(next),
        _ => None,
    }
}

pub(crate) fn cut(f: &mut Flow, say: &str, caption: &str) -> Res<()> {
    let s: usize = find(f, say)?;
    let c: usize = find(f, caption)?;
    let after: u16 = match (&f.events[s].kind, &f.events[c].kind) {
        (Kind::Action { next, .. }, Kind::Action { next: then, .. }) if *next as usize == c => *then,
        _ => return Err(Error::Msg(format!("short get: {say} no longer leads to {caption}, the game files differ"))),
    };
    if !message(f, c).is_some_and(|m| m.contains("Caption")) {
        return Err(Error::Msg(format!("short get: {caption} no longer shows a caption, the game files differ")));
    }
    if let Some(n) = next_mut(&mut f.events[s].kind) {
        *n = after;
    }
    Ok(())
}

pub fn patch(b: &mut Bf, extra: &[u32]) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == FLOW).ok_or(Error::Format("short get: GetPouchContent has no flow"))?;
    for (say, caption) in PAIRS {
        cut(f, say, caption)?;
    }
    cut(f, GHOST_SECOND.0, GHOST_SECOND.1)?;
    let default: u16 = crate::dungeon_credit::idx(find(f, DEFAULT)?)?;
    if !matches!(&f.events[default as usize].kind, Kind::Sub { entry, .. } if entry == "DefaultGetMessage") {
        return Err(Error::Format("short get: the get window's default path is not where it was, the game files differ"));
    }
    let by: usize = find(f, BY_ITEM)?;
    match &mut f.events[by].kind {
        Kind::Switch { cases, .. } => {
            for c in cases.iter_mut().filter(|c| !KEEP.contains(&c.val) && !extra.contains(&c.val)) {
                c.ev = default;
            }
        }
        _ => return Err(Error::Format("short get: the get window no longer picks a path by the item, the game files differ")),
    }
    let bottle: u16 = crate::dungeon_credit::idx(find(f, BOTTLE_DEFAULT)?)?;
    if !matches!(&f.events[bottle as usize].kind, Kind::Sub { entry, .. } if entry == "DefaultGetMessage") {
        return Err(Error::Format("short get: the bottle path's default is not where it was, the game files differ"));
    }
    let by_bottle: usize = find(f, BY_BOTTLE)?;
    match &mut f.events[by_bottle].kind {
        Kind::Switch { cases, .. } => {
            for c in cases.iter_mut() {
                c.ev = bottle;
            }
        }
        _ => return Err(Error::Format("short get: the bottle path no longer picks by the bottle, the game files differ")),
    }
    let line: usize = find(f, TOKEN_LINE.0)?;
    if message(f, line) != Some(TOKEN_LINE.1) {
        return Err(Error::Format("short get: the Gold Skulltula count line is not where it was, the game files differ"));
    }
    let count: usize = find(f, TOKEN_COUNT)?;
    let to: u16 = crate::dungeon_credit::idx(line)?;
    match next_mut(&mut f.events[count].kind) {
        Some(n) => *n = to,
        None => return Err(Error::Format("short get: the Gold Skulltula count step is not an action, the game files differ")),
    }
    Ok(())
}

pub fn patch_pickup_window(b: &mut Bf) -> Res<usize> {
    let mut n: usize = 0;
    for f in b.flows.iter_mut() {
        let windows: Vec<(u16, u16)> = (0..f.events.len())
            .filter(|&i| action(f, i).as_deref() == Some(PICKUP_WINDOW))
            .map(|i| {
                let after: u16 = match &f.events[i].kind {
                    Kind::Action { next, .. } => *next,
                    _ => crate::bfevfl::flow::NONE,
                };
                (i as u16, after)
            })
            .collect();
        for (w, after) in windows {
            for ev in f.events.iter_mut() {
                match &mut ev.kind {
                    Kind::Action { next, .. } | Kind::Sub { next, .. } | Kind::Join { next } if *next == w => *next = after,
                    Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => {
                        for c in cases.iter_mut().filter(|c| c.ev == w) {
                            c.ev = after;
                        }
                    }
                    Kind::Fork { forks, .. } if forks.contains(&w) => {
                        return Err(Error::Msg(format!("short get: a fork in {} starts on the pickup window", f.name)));
                    }
                    _ => {}
                }
            }
            for e in f.entries.iter_mut() {
                if e.main == w {
                    e.main = after;
                }
                e.subs.retain(|&s| s != w);
            }
            n += 1;
        }
    }
    Ok(n)
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &std::path::Path, extra: &[u32]) -> Res<()> {
    crate::story_skip::stage_late(rf, late, work, FLOW, |b| patch(b, extra))?;
    for w in WINDOW_FLOWS {
        crate::story_skip::stage_late(rf, late, work, w, |b| {
            if patch_pickup_window(b)? == 0 {
                return Err(Error::Msg(format!("short get: {w} no longer opens the pickup window, the game files differ")));
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rf() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {}", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    #[test]
    fn the_real_get_window_says_only_the_get_message() {
        let Some(mut rf) = rf() else { return };
        let raw: Vec<u8> = rf.read_zs(&format!("Event/EventFlow/{FLOW}.bfevfl.zs")).unwrap();
        let mut b: Bf = Bf::parse(&raw).unwrap();
        patch(&mut b, &[]).unwrap();
        let f: &Flow = &b.flows[0];
        let Kind::Switch { cases, .. } = &f.events[find(f, BY_ITEM).unwrap()].kind else { panic!() };
        let default: u16 = find(f, DEFAULT).unwrap() as u16;
        assert!(cases.iter().filter(|c| !KEEP.contains(&c.val)).all(|c| c.ev == default));
        let Kind::Switch { cases, .. } = &f.events[find(f, BY_BOTTLE).unwrap()].kind else { panic!() };
        let bottle: u16 = find(f, BOTTLE_DEFAULT).unwrap() as u16;
        assert!(cases.iter().all(|c| c.ev == bottle));
        assert!(crate::dungeon_credit::sound(f).is_empty());
    }

    #[test]
    fn the_real_get_flows_skip_the_pickup_window() {
        let Some(mut rf) = rf() else { return };
        for w in WINDOW_FLOWS {
            let raw: Vec<u8> = rf.read_zs(&format!("Event/EventFlow/{w}.bfevfl.zs")).unwrap();
            let mut b: Bf = Bf::parse(&raw).unwrap();
            assert!(patch_pickup_window(&mut b).unwrap() > 0, "{w}");
            assert!(crate::dungeon_credit::sound(&b.flows[0]).is_empty(), "{w}");
        }
    }

    use crate::flow_sim::db::{Def, Ty};
    use crate::flow_sim::run::{Env, Fin, Mach, Sim};
    use crate::flow_sim::state::{State, V};
    use crate::slice::tcg_keys::{credit_window, WINDOW_CASE, WINDOW_ENTRY};
    use std::collections::HashMap;

    fn vanilla(rf: &mut Romfs) -> Bf {
        Bf::parse(&rf.read_zs(&format!("Event/EventFlow/{FLOW}.bfevfl.zs")).unwrap()).unwrap()
    }

    fn case_of(f: &Flow, v: u32) -> u16 {
        let Kind::Switch { cases, .. } = &f.events[find(f, BY_ITEM).unwrap()].kind else { panic!("{BY_ITEM} is not a switch") };
        cases.iter().find(|c| c.val == v).unwrap().ev
    }

    fn set_case(f: &mut Flow, v: u32, to: u16) {
        let i: usize = find(f, BY_ITEM).unwrap();
        let Kind::Switch { cases, .. } = &mut f.events[i].kind else { panic!("{BY_ITEM} is not a switch") };
        cases.iter_mut().find(|c| c.val == v).unwrap().ev = to;
    }

    fn doors_set(f: &Fin) -> Vec<String> {
        f.m.writes.iter().filter(|(k, _)| k.starts_with("OOTRR_TCG_Door_")).map(|(k, v)| format!("{k}={v}")).collect()
    }

    #[test]
    fn with_the_minigame_key_case_kept_the_window_still_calls_the_key_entry_and_sets_one_door_flag() {
        let Some(mut rf) = rf() else { return };
        let old: Bf = vanilla(&mut rf);
        let to: u16 = case_of(&old.flows[0], WINDOW_CASE);
        assert!(matches!(&old.flows[0].events[usize::from(to)].kind, Kind::Sub { entry, .. } if entry == WINDOW_ENTRY));
        let mut b: Bf = old.clone();
        credit_window(&mut b).unwrap();
        patch(&mut b, &[WINDOW_CASE]).unwrap();
        let f: &Flow = &b.flows[0];
        let now: u16 = case_of(f, WINDOW_CASE);
        assert!(matches!(&f.events[usize::from(now)].kind, Kind::Sub { entry, .. } if entry == WINDOW_ENTRY), "case 0x4 goes to {:?}", f.events[usize::from(now)]);
        let default: u16 = find(f, DEFAULT).unwrap() as u16;
        let Kind::Switch { cases, .. } = &f.events[find(f, BY_ITEM).unwrap()].kind else { panic!() };
        assert!(cases.iter().filter(|c| !KEEP.contains(&c.val) && c.val != WINDOW_CASE).all(|c| c.ev == default));
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        let fl: HashMap<String, Flow> = HashMap::from([(FLOW.to_string(), f.clone())]);
        let mut s: Sim = crate::flow_extra::sim::sim(&p, fl).unwrap();
        let mut st: State = State::new();
        for n in 1..=6 {
            let h: u32 = s.db.reg(&format!("OOTRR_TCG_Door_{n}"));
            s.db.defs.insert(h, Def { ty: Ty::Bool, dv: V::B(false), vals: Vec::new(), exp: Vec::new() });
            st.v.insert(h, V::B(false));
        }
        s.opts.answers.insert("EventQueryCheckUIMessageTargetActorName".to_string(), WINDOW_CASE);
        let m: Mach = s.start(FLOW, "OpenGetWindow", st, Env::new()).unwrap();
        let fins: Vec<Fin> = s.explore(m);
        assert!(!fins.is_empty());
        for x in &fins {
            assert_eq!(doors_set(x), vec!["OOTRR_TCG_Door_1=true".to_string()], "{:?}", x.m.writes);
        }
    }

    #[test]
    fn with_no_extra_case_the_patch_reroutes_the_minigame_key_case_and_differs_from_the_kept_one_only_there() {
        let Some(mut rf) = rf() else { return };
        let old: Bf = vanilla(&mut rf);
        let mut off: Bf = old.clone();
        patch(&mut off, &[]).unwrap();
        let mut on: Bf = old.clone();
        patch(&mut on, &[WINDOW_CASE]).unwrap();
        let default: u16 = find(&off.flows[0], DEFAULT).unwrap() as u16;
        assert_eq!(case_of(&off.flows[0], WINDOW_CASE), default);
        assert_ne!(case_of(&on.flows[0], WINDOW_CASE), default, "the kept case was rerouted too");
        let mut want: Bf = on.clone();
        set_case(&mut want.flows[0], WINDOW_CASE, default);
        assert_eq!(off.write().unwrap(), want.write().unwrap());
    }
}
