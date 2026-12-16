use crate::bfevfl::idx;
use std::collections::BTreeSet as BS;
use std::path::Path;

use crate::bfevfl::{Bf, Case, Cont, Flow, Kind, Val};
use crate::bombchu_bag::CHU;
use crate::error::{Error as E, Res};
use crate::pickup_tiers::{action_is, next_of, reach, with_next, GETS, NAME, SETTLE};
use crate::progressive::NO_BAG;
use crate::romfs::Romfs;
use crate::staging::Out;

pub const PREFIX: &str = "OOTRR_ChuGuard";
/// The Bombchu packs a pickup spot can hold, and how many Bombchus each adds.
pub const PACKS: [(&str, i32); 3] = [("Item_BombchuBundle_Small", 5), ("Item_BombchuBundle_Medium", 10), ("Item_BombchuBundle_Large", 20)];
/// The game's own Bombchus (5) pickup. Its get event plays only the first time.
pub const SHIPPED: &str = "Obj_Bombchu";
pub const OWNED: &str = "IsGet.Item_Bombchu";
const DATA: &str = "GameDataActor";
const ASK: &str = "EventQueryIsGameDataString64";
const OWNS: &str = "EventQueryCheckIsGet";
const SET: &str = "EventTriggerSetGameDataBool";
const WAITER: &str = "EventSystemActor";
const WAIT: &str = "EventWait";
const POUCH: &str = "PouchSystemActor";
const ADD: &str = "EventTriggerAddOrRemovePouchContent";
const GUEST: &str = "PouchContentGuestPerformer";
const ADD_OWN: &str = "EventTriggerAddOwnToPouch";
const WINDOW: (&str, &str) = ("GetPouchContent", "OpenGetWindow");

/// Whether a pickup pack of `item` must play its get event every time. The guard lives in that
/// event, and the game skips the event once the pack's identity has played it.
pub fn replays(item: &str) -> bool {
    PACKS.iter().any(|p| p.0 == item)
}

/// Every name the picked pack of `bundle` can carry into the get event.
pub fn names(bundle: &str) -> Vec<String> {
    let mut out: BS<String> = BS::new();
    out.insert(bundle.to_string());
    if let Some(p) = crate::slice::key_spots::pick(bundle) {
        out.insert(p.kit());
        out.insert(p.hang());
        out.insert(p.pack);
    }
    if bundle == PACKS[0].0 {
        out.insert(SHIPPED.to_string());
    }
    out.into_iter().collect()
}

fn pouch(f: &mut Flow, actor: &str, num: i32, named: bool, next: u16) -> Res<u16> {
    let (a, x): (u16, u16) = crate::start_state::slot(f, POUCH, ADD)?;
    let c: Cont = Cont {
        items: vec![
            ("Num".to_string(), Val::Int(num)),
            ("IsEquipDIrect".to_string(), Val::Bool(0)),
            ("IsSetMessageTargetActorName".to_string(), Val::Bool(u32::from(named))),
            ("Actor".to_string(), Val::Str(actor.to_string())),
            ("IsGetEvent".to_string(), Val::Bool(0)),
        ],
    };
    f.push_as(PREFIX, Kind::Action { next, actor: a, act: x, params: Some(c) })
}

fn settle(f: &mut Flow, next: u16) -> Res<u16> {
    let (a, x): (u16, u16) = crate::start_state::slot(f, WAITER, WAIT)?;
    let c: Cont = Cont { items: vec![("IsWaitEnd".to_string(), Val::Bool(1)), ("Frames".to_string(), Val::Int(SETTLE))] };
    f.push_as(PREFIX, Kind::Action { next, actor: a, act: x, params: Some(c) })
}

fn ask_name(f: &mut Flow, value: &str, hit: u16, miss: u16) -> Res<u16> {
    let (a, q): (u16, u16) = crate::progressive::ensure(f, DATA, ASK)?;
    let c: Cont = Cont { items: vec![("GameDataName".to_string(), Val::Str(NAME.to_string())), ("Index".to_string(), Val::Int(-1)), ("Value".to_string(), Val::Str(value.to_string()))] };
    f.push_as(PREFIX, Kind::Switch { actor: a, query: q, cases: vec![Case { val: 0, ev: hit }, Case { val: 1, ev: miss }], params: Some(c) })
}

fn ask_bag(f: &mut Flow, bags: &[&str], owned: u16, none: u16) -> Res<u16> {
    let (a, q): (u16, u16) = crate::progressive::ensure(f, DATA, OWNS)?;
    let mut at: u16 = none;
    for b in bags.iter().rev() {
        let c: Cont = Cont { items: vec![("ActorName".to_string(), Val::Str(b.to_string()))] };
        at = f.push_as(PREFIX, Kind::Switch { actor: a, query: q, cases: vec![Case { val: 0, ev: owned }, Case { val: 1, ev: at }], params: Some(c) })?;
    }
    Ok(at)
}

fn forget(f: &mut Flow, next: u16) -> Res<u16> {
    let (a, x): (u16, u16) = crate::start_state::slot(f, DATA, SET)?;
    let c: Cont = Cont { items: vec![("Index".to_string(), Val::Int(-1)), ("Value".to_string(), Val::Bool(0)), ("GameDataName".to_string(), Val::Str(OWNED.to_string()))] };
    f.push_as(PREFIX, Kind::Action { next, actor: a, act: x, params: Some(c) })
}

fn is_window(k: &Kind) -> bool {
    matches!(k, Kind::Sub { flow, entry, .. } if flow == WINDOW.0 && entry == WINDOW.1)
}

fn retarget(k: &mut Kind, from: u16, to: u16) {
    let swap = |x: &mut u16| {
        if *x == from {
            *x = to;
        }
    };
    match k {
        Kind::Action { next, .. } | Kind::Sub { next, .. } | Kind::Join { next } => swap(next),
        Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => cases.iter_mut().for_each(|c| swap(&mut c.ev)),
        Kind::Fork { join, forks } => {
            swap(join);
            forks.iter_mut().for_each(swap);
        }
        Kind::Label { .. } => {}
    }
}

/// The get of a Bombchu pack by a player with no Bombchu Bag: a Blue Rupee is added and named for
/// the window, the pickup's own add still runs (the pickup marks itself taken there), and then the
/// Bombchus are taken back out and the game forgets it ever had any, so the bag is still not owned.
fn refuse(f: &mut Flow, window: &Kind, own: &Kind, n: i32, then: u16) -> Res<u16> {
    let mut next: u16 = forget(f, then)?;
    next = settle(f, next)?;
    next = pouch(f, CHU, -n, false, next)?;
    next = settle(f, next)?;
    next = f.push_as(PREFIX, with_next(own, next))?;
    next = f.push_as(PREFIX, with_next(window, next))?;
    pouch(f, NO_BAG, 1, true, next)
}

/// Sends every Bombchu pack picked up through the get flow `f` past a bag question, just before
/// the get window opens. `at` is the flow's pouch add, named `name`. Runs after pickup_tiers,
/// whose own check needs the window right behind the naming event.
pub fn patch(f: &mut Flow, at: usize, name: &str, bags: &[&str]) -> Res<bool> {
    if f.events.iter().any(|e| e.name.starts_with(PREFIX)) {
        return Ok(false);
    }
    if f.events.get(at).map(|e| e.name.as_str()) != Some(name) || !action_is(f, at, GUEST, ADD_OWN) {
        return Err(E::Msg(format!("bombchu bag: event {at} of {} is not the pouch add {name}, the game files differ", f.name)));
    }
    let own_at: u16 = idx(at)?;
    let own: Kind = f.events[at].kind.clone();
    let then: u16 = next_of(&own).ok_or(E::Format("bombchu bag: the pouch add has no next"))?;
    let wins: Vec<usize> = (0..f.events.len()).filter(|&i| is_window(&f.events[i].kind) && idx(i).is_ok_and(|w| reach(&f.events, w).contains(&own_at))).collect();
    let [win] = wins.as_slice() else {
        return Err(E::Msg(format!("bombchu bag: {} opens the get window before its pouch add {} times, expected once", f.name, wins.len())));
    };
    let open: u16 = idx(*win)?;
    let window: Kind = f.events[*win].kind.clone();
    let old: usize = f.events.len();
    let mut miss: u16 = open;
    for (bundle, n) in PACKS.iter().rev() {
        let none: u16 = refuse(f, &window, &own, *n, then)?;
        let hit: u16 = ask_bag(f, bags, open, none)?;
        for nm in names(bundle).iter().rev() {
            miss = ask_name(f, nm, hit, miss)?;
        }
    }
    let first: u16 = settle(f, miss)?;
    for e in f.events.iter_mut().take(old) {
        retarget(&mut e.kind, open, first);
    }
    let calls: Vec<u16> = (old..f.events.len()).filter(|&i| matches!(f.events[i].kind, Kind::Sub { .. })).filter_map(|i| idx(i).ok()).collect();
    for k in 0..f.entries.len() {
        let r: BS<u16> = reach(&f.events, f.entries[k].main);
        for c in &calls {
            if r.contains(c) && !f.entries[k].subs.contains(c) {
                f.entries[k].subs.push(*c);
            }
        }
    }
    Ok(true)
}

fn flow_mut<'a>(b: &'a mut Bf, name: &str) -> Res<&'a mut Flow> {
    b.flows.iter_mut().find(|f| f.name == name).ok_or_else(|| E::Msg(format!("bombchu bag: no {name} flow")))
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &Path, bag: crate::bombchu_bag::Bag) -> Res<()> {
    for (flow, i, name) in GETS {
        crate::story_skip::stage_late(rf, late, work, flow, |b| patch(flow_mut(b, flow)?, i, name, bag.bags()).map(|_| ()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bfevfl::Event;
    use crate::bfevfl::flow::NONE;

    fn dump() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            None
        }
    }

    fn act_of<'a>(f: &'a Flow, k: &Kind) -> &'a str {
        match k {
            Kind::Action { actor, act, .. } => &f.actors[usize::from(*actor)].actions[usize::from(*act)],
            Kind::Switch { actor, query, .. } => &f.actors[usize::from(*actor)].queries[usize::from(*query)],
            _ => "",
        }
    }

    /// What the flow does from event `from` when the picked pack is named `picked` and the bag is
    /// owned or not. Every other question takes its first case.
    fn walk(f: &Flow, from: u16, picked: &str, bag: bool) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut at: u16 = from;
        let mut steps: usize = 0;
        while at != NONE && steps < 200 {
            steps += 1;
            let e: &Event = &f.events[usize::from(at)];
            at = match &e.kind {
                Kind::Switch { cases, params, .. } => {
                    let q: &str = act_of(f, &e.kind);
                    let v: u32 = match (q, params.as_ref()) {
                        (ASK, Some(c)) => u32::from(c.get("Value") != Some(&Val::Str(picked.to_string()))),
                        (OWNS, Some(c)) if c.get("ActorName") == Some(&Val::Str(CHU.to_string())) => u32::from(!bag),
                        (OWNS, _) => 1,
                        _ => cases.first().map(|c| c.val).unwrap_or(0),
                    };
                    cases.iter().find(|c| c.val == v).map(|c| c.ev).unwrap_or(NONE)
                }
                Kind::Action { next, params, .. } => {
                    let what: &str = act_of(f, &e.kind);
                    let s = |k: &str| match params.as_ref().and_then(|c| c.get(k)) {
                        Some(Val::Str(s)) => format!(" {s}"),
                        Some(Val::Int(n)) => format!(" {n}"),
                        Some(Val::Bool(b)) => format!(" {}", *b != 0),
                        _ => String::new(),
                    };
                    let value: String = if what == SET { s("Value") } else { String::new() };
                    out.push(format!("{what}{}{}{}{value}", s("Actor"), s("Num"), s("GameDataName")));
                    *next
                }
                Kind::Sub { next, flow, entry, .. } => {
                    out.push(format!("{flow}:{entry}"));
                    *next
                }
                _ => NONE,
            };
        }
        out
    }

    fn name_event(f: &Flow) -> u16 {
        let sets: Vec<usize> = (0..f.events.len()).filter(|&i| action_is(f, i, GUEST, "EventTriggerSetOwnNameToMessage")).collect();
        idx(*sets.last().unwrap()).unwrap()
    }

    fn check(f: &Flow, flow: &str) {
        assert!(crate::dungeon_credit::sound(f).is_empty(), "{flow} {:?}", crate::dungeon_credit::sound(f));
        let from: u16 = name_event(f);
        let window: String = format!("{}:{}", WINDOW.0, WINDOW.1);
        for (bundle, n) in PACKS {
            for nm in names(bundle) {
                let none: Vec<String> = walk(f, from, &nm, false);
                let i: usize = none.iter().position(|s| s == &format!("{ADD} {NO_BAG} 1")).unwrap_or_else(|| panic!("{flow} {nm} {none:?}"));
                let want: Vec<String> = vec![window.clone(), ADD_OWN.to_string(), WAIT.to_string(), format!("{ADD} {CHU} -{n}"), WAIT.to_string(), format!("{SET} {OWNED} false")];
                assert_eq!(&none[i + 1..i + 7], want.as_slice(), "{flow} {nm}");
                assert_eq!(none.iter().filter(|s| *s == ADD_OWN).count(), 1, "{flow} {nm} {none:?}");
                assert_eq!(none.iter().filter(|s| **s == window).count(), 1, "{flow} {nm} {none:?}");
                let has: Vec<String> = walk(f, from, &nm, true);
                assert!(!has.iter().any(|s| s.starts_with(ADD) || s.starts_with(SET)), "{flow} {nm} {has:?}");
                assert_eq!(has.iter().filter(|s| *s == ADD_OWN).count(), 1, "{flow} {nm} {has:?}");
                assert_eq!(has.iter().filter(|s| **s == window).count(), 1, "{flow} {nm} {has:?}");
            }
        }
        for other in ["Obj_Rupee_Red", "Obj_BombchuBag", "Item_BombchuBag", "Obj_BombchuBag_GH", "Item_Bombchu", "Obj_Bomb"] {
            for bag in [false, true] {
                let w: Vec<String> = walk(f, from, other, bag);
                assert!(!w.iter().any(|s| s.starts_with(ADD) || s.starts_with(SET)), "{flow} {other} {w:?}");
                assert_eq!(w.iter().filter(|s| *s == ADD_OWN).count(), 1, "{flow} {other} {w:?}");
            }
        }
    }

    #[test]
    fn a_bombchu_pack_picked_up_without_the_bag_gives_a_rupee_and_leaves_no_bombchus() {
        let Some(root) = dump() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        for (flow, i, name) in GETS {
            let raw: Vec<u8> = rf.read_zs(&format!("Event/EventFlow/{flow}.bfevfl.zs")).unwrap();
            let mut plain: Bf = Bf::parse(&raw).unwrap();
            assert!(patch(flow_mut(&mut plain, flow).unwrap(), i, name, crate::bombchu_bag::Bag::One.bags()).unwrap());
            let plain: Bf = Bf::parse(&plain.write().unwrap()).unwrap();
            check(plain.flows.iter().find(|x| x.name == flow).unwrap(), flow);
            let mut twice: Bf = plain.clone();
            assert!(!patch(flow_mut(&mut twice, flow).unwrap(), i, name, crate::bombchu_bag::Bag::One.bags()).unwrap());
            assert!(twice == plain);
            let mut tiered: Bf = Bf::parse(&raw).unwrap();
            let fams: BS<&str> = ["Strength", "BombBag"].into_iter().collect();
            assert!(crate::pickup_tiers::patch(flow_mut(&mut tiered, flow).unwrap(), i, name, &fams).unwrap());
            assert!(patch(flow_mut(&mut tiered, flow).unwrap(), i, name, crate::bombchu_bag::Bag::One.bags()).unwrap());
            let tiered: Bf = Bf::parse(&tiered.write().unwrap()).unwrap();
            check(tiered.flows.iter().find(|x| x.name == flow).unwrap(), flow);
        }
    }

    #[test]
    fn every_new_window_call_is_listed_by_the_entry_that_reaches_it() {
        let Some(root) = dump() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        for (flow, i, name) in GETS {
            let mut b: Bf = Bf::parse(&rf.read_zs(&format!("Event/EventFlow/{flow}.bfevfl.zs")).unwrap()).unwrap();
            let f: &mut Flow = flow_mut(&mut b, flow).unwrap();
            patch(f, i, name, crate::bombchu_bag::Bag::One.bags()).unwrap();
            let new: Vec<u16> = (0..f.events.len()).filter(|&k| f.events[k].name.starts_with(PREFIX) && is_window(&f.events[k].kind)).map(|k| idx(k).unwrap()).collect();
            assert_eq!(new.len(), PACKS.len(), "{flow}");
            for c in new {
                assert!(f.entries.iter().any(|e| e.subs.contains(&c)), "{flow} event {c}");
            }
        }
    }

    #[test]
    fn the_pack_counts_are_the_game_rows() {
        let Some(root) = dump() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let t: crate::byml::Byml = crate::byml::Byml::parse(&rf.read_zs(crate::pickup_pack::rows::POUCH_INFO).unwrap()).unwrap();
        for (bundle, n) in PACKS {
            let r: &crate::byml::Node = crate::pickup_pack::rows::find(&t, bundle).unwrap();
            assert_eq!(r.get("BundleActorNum"), Some(&crate::byml::Node::I32(n)), "{bundle}");
            assert_eq!(r.get("BundleActor").and_then(|v| v.as_str()), Some(crate::bombchu_bag::actor_path(CHU).as_str()), "{bundle}");
        }
        let r: &crate::byml::Node = crate::pickup_pack::rows::find(&t, SHIPPED).unwrap();
        assert_eq!(r.get("BundleActorNum"), Some(&crate::byml::Node::I32(PACKS[0].1)));
    }

    #[test]
    fn every_bombchu_item_names_a_guarded_pack_and_the_bag_names_none() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        for item in ["Bombchus (5)", "Bombchus (10)", "Bombchus (20)", "Bombchus"] {
            let a: String = d.item(item).and_then(|i| i.actor.clone()).unwrap();
            assert!(replays(&a), "{item} is {a}");
            assert!(crate::progressive::bags_of(&a, crate::bombchu_bag::Bag::One).is_some(), "{item}");
            assert!(crate::pot_slice::pickup::of(item).is_none(), "{item} would drop the shipped pickup, which plays its get event once");
            let p: crate::slice::key_spots::Pick = crate::slice::key_spots::resolve(&d, item, None).unwrap();
            let ns: Vec<String> = names(&a);
            for n in [p.pack.clone(), p.kit(), p.hang()] {
                assert!(ns.contains(&n), "{item} {n}");
            }
        }
        let bag: crate::slice::key_spots::Pick = crate::bombchu_bag::pick();
        let all: Vec<String> = PACKS.iter().flat_map(|p| names(p.0)).collect();
        for n in [bag.pack.clone(), bag.kit(), bag.hang(), crate::bombchu_bag::ACTOR.to_string(), CHU.to_string()] {
            assert!(!all.contains(&n), "{n}");
        }
    }
}
