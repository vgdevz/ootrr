use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::Path as P;

use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Actor, Bf, Cont, Entry, Event, Flow, Kind, Val};
use crate::dungeon_credit::{action_slot, idx, sound};
use crate::error::{Error, Res};
use crate::progressive::{BIG_FLOW, NO_BAG, SMALL_FLOW};
use crate::qol::chest_anim::{entry_events, remap, STARTER};
use crate::romfs::Romfs;
use crate::staging::Out;

pub const PREFIX: &str = "OOTRR_NoBag_";
const EVENT: &str = "OOTRRNoBag";
const DEEP: usize = 200;
const GUARD: &str = "AmmoGuard_";
const PLAYER: &str = "Player_Event";
const GUEST: &str = "PouchContentGuestPerformer";
const SYSTEM: &str = "EventSystemActor";
const WAIT: &str = "EventWait";
const WAKE: &str = "EventTriggerTBoxRequestCancelSleepActorHolderData";
const SLEEP: &str = "EventTriggerTBoxRequestSleepActorHolderData";
const DEATH: &str = "EventTriggerRequestDeath";
const HELD: [&str; 5] = ["EventPlayAS", "EventTriggerPlayerNoHit", "EventTriggerModelBindForItemGetDemo", "EventTriggerInvalidateShadow", "EventTriggerSetModelLodManual"];
pub const MAKE: &str = "EventCreateShowItemFromActorFileName";
pub const SHOW: &str = "EventIgnitionShowItem";
pub const DROP: &str = "EventDeleteShowItem";
const YES: Val = Val::Bool(0x8000_0001);
const NO: Val = Val::Bool(0);

type Spot = (usize, String);

#[derive(Clone, Copy)]
enum Swap {
    Wake,
    Held,
    PutAway,
}

pub fn flow_paths() -> [String; 3] {
    [SMALL_FLOW.to_string(), BIG_FLOW.to_string(), format!("Event/EventFlow/{}.bfevfl.zs", crate::slice::treasure::FLOW)]
}

fn cont(items: Vec<(&str, Val)>) -> Cont {
    Cont { items: items.into_iter().map(|(n, v)| (n.to_string(), v)).collect() }
}

pub fn make_params() -> Cont {
    cont(vec![("IsWaitEnd", YES), ("Actor", Val::Str(NO_BAG.to_string()))])
}

pub fn show_params() -> Cont {
    cont(vec![
        ("IsWaitEnd", YES),
        ("ItemPos", Val::Floats(vec![0.0, 0.0, 0.0])),
        ("IsScale", NO),
        ("CreateTime", Val::Float(0.0)),
        ("IsInvalidateShadow", YES),
        ("IsAsPlay", YES),
        ("ASCommand", Val::Str("Rotate_GetDemo".to_string())),
    ])
}

pub fn drop_params() -> Cont {
    cont(vec![("IsFadeOut", NO), ("IsScaleOut", NO), ("ChangeVisibleOffWithRequestDelete", YES), ("IsWaitEnd", NO)])
}

fn swap_of(f: &Flow, k: &Kind) -> Option<Swap> {
    let Kind::Action { actor, act, .. } = k else {
        return None;
    };
    let a: &crate::bfevfl::Actor = f.actors.get(usize::from(*actor))?;
    let x: &str = a.actions.get(usize::from(*act))?.as_str();
    match (a.name.as_str(), x) {
        (STARTER, WAKE) => Some(Swap::Wake),
        (STARTER, SLEEP) => Some(Swap::PutAway),
        (GUEST, DEATH) => Some(Swap::PutAway),
        (GUEST, x) if HELD.contains(&x) => Some(Swap::Held),
        _ => None,
    }
}

fn callee(flows: &[Flow], at: usize, k: &Kind) -> Option<Spot> {
    match k {
        Kind::Sub { flow, entry, .. } | Kind::SubSwitch { flow, entry, .. } => {
            let i: usize = if flow.is_empty() { at } else { flows.iter().position(|f| f.name == *flow)? };
            Some((i, entry.clone()))
        }
        _ => None,
    }
}

fn events_of(flows: &[Flow], s: &Spot) -> Res<BS<u16>> {
    let f: &Flow = &flows[s.0];
    Ok(entry_events(f, entry_named(f, &s.1)?))
}

fn guard_calls(flows: &[Flow]) -> Res<Vec<(usize, u16)>> {
    let mut out: BS<(usize, u16)> = BS::new();
    for (i, f) in flows.iter().enumerate() {
        for e in f.entries.iter().filter(|e| e.name.contains(GUARD)) {
            let had: usize = out.len();
            for s in &e.subs {
                let rupee: bool = match f.events.get(usize::from(*s)).map(|x| &x.kind) {
                    Some(Kind::Sub { params: Some(c), flow, .. }) => flow.is_empty() && c.get("ContentName") == Some(&Val::Str(NO_BAG.to_string())),
                    _ => false,
                };
                if rupee {
                    out.insert((i, *s));
                }
            }
            if out.len() == had {
                return Err(Error::Msg(format!("no bag view: {} of {} gives no Blue Rupee of its own", e.name, f.name)));
            }
        }
    }
    Ok(out.into_iter().collect())
}

fn targets(k: &Kind) -> Vec<u16> {
    match k {
        Kind::Action { next, .. } | Kind::Join { next } | Kind::Sub { next, .. } => vec![*next],
        Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => cases.iter().map(|c| c.ev).collect(),
        Kind::Fork { join, forks } => forks.iter().copied().chain([*join]).collect(),
        Kind::Label { .. } => Vec::new(),
    }
}

fn player_act<'a>(f: &'a Flow, k: &Kind) -> Option<&'a str> {
    let Kind::Action { actor, act, .. } = k else {
        return None;
    };
    let a: &Actor = f.actors.get(usize::from(*actor))?;
    let x: &String = a.actions.get(usize::from(*act))?;
    (a.name == PLAYER).then_some(x.as_str())
}

fn ours(f: &Flow, k: &Kind) -> bool {
    player_act(f, k).is_some_and(|x| [MAKE, SHOW, DROP].contains(&x))
}

fn waits(f: &Flow, k: &Kind) -> bool {
    player_act(f, k).is_some() && matches!(k.params().and_then(|c| c.get("IsWaitEnd")), Some(Val::Bool(b)) if *b != 0)
}

fn runs(flows: &[Flow], at: usize, start: u16) -> BS<(usize, u16)> {
    let mut seen: BS<(usize, u16)> = BS::new();
    let mut todo: Vec<(usize, u16)> = vec![(at, start)];
    while let Some((i, x)) = todo.pop() {
        let Some(e) = flows[i].events.get(usize::from(x)) else {
            continue;
        };
        if !seen.insert((i, x)) {
            continue;
        }
        todo.extend(targets(&e.kind).into_iter().map(|t| (i, t)));
        if let Some((j, n)) = callee(flows, i, &e.kind)
            && let Some(e) = flows[j].entries.iter().find(|e| e.name == n)
        {
            todo.push((j, e.main));
        }
    }
    seen
}

fn clash(flows: &[Flow], at: usize, forks: &[u16]) -> Option<(usize, usize)> {
    let holds = |x: u16, t: fn(&Flow, &Kind) -> bool| -> bool { runs(flows, at, x).into_iter().any(|(i, e)| t(&flows[i], &flows[i].events[usize::from(e)].kind)) };
    let item: Vec<usize> = (0..forks.len()).filter(|n| holds(forks[*n], ours)).collect();
    item.into_iter().find_map(|a| (0..forks.len()).find(|b| *b != a && holds(forks[*b], waits)).map(|b| (a, b)))
}

fn forks_of(flows: &[Flow]) -> BS<(usize, u16)> {
    let mut out: BS<(usize, u16)> = BS::new();
    for (i, f) in flows.iter().enumerate() {
        for e in f.entries.iter().filter(|e| e.name.starts_with(PREFIX)) {
            out.extend(entry_events(f, e).into_iter().filter(|x| matches!(f.events[usize::from(*x)].kind, Kind::Fork { .. })).map(|x| (i, x)));
        }
    }
    out
}

fn lead(f: &mut Flow, at: u16, b: usize) -> Res<bool> {
    let Kind::Fork { join, mut forks } = f.events[usize::from(at)].kind.clone() else {
        return Ok(false);
    };
    let head: Kind = f.events[usize::from(forks[b])].kind.clone();
    if !waits(f, &head) {
        return Ok(false);
    }
    let Kind::Action { next, actor, act, params } = head else {
        return Ok(false);
    };
    if next == NONE {
        return Ok(false);
    }
    forks[b] = next;
    let rest: u16 = push(f, Kind::Fork { join, forks })?;
    f.events[usize::from(at)].kind = Kind::Action { next: rest, actor, act, params };
    Ok(true)
}

fn hoist(f: &mut Flow, at: u16, a: usize) -> Res<bool> {
    let Kind::Fork { join, forks } = f.events[usize::from(at)].kind.clone() else {
        return Ok(false);
    };
    let mut last: Option<u16> = None;
    let mut i: u16 = forks[a];
    loop {
        match &f.events[usize::from(i)].kind {
            Kind::Action { next, .. } | Kind::Sub { next, .. } if *next != NONE => {
                last = Some(i);
                i = *next;
            }
            Kind::Sub { entry, .. } if entry.starts_with(PREFIX) => break,
            _ => return Ok(false),
        }
    }
    let Some(last) = last else {
        return Ok(false);
    };
    let Kind::Join { next: after } = f.events[usize::from(join)].kind else {
        return Ok(false);
    };
    if let Kind::Action { next, .. } | Kind::Sub { next, .. } = &mut f.events[usize::from(last)].kind {
        *next = NONE;
    }
    if let Kind::Sub { next, .. } = &mut f.events[usize::from(i)].kind {
        *next = after;
    }
    f.events[usize::from(join)].kind = Kind::Join { next: i };
    Ok(true)
}

fn untangle(flows: &mut [Flow]) -> Res<()> {
    let mut left: BS<(usize, u16)> = forks_of(flows);
    while let Some((i, at)) = left.pop_first() {
        let Kind::Fork { forks, .. } = flows[i].events[usize::from(at)].kind.clone() else {
            continue;
        };
        let Some((a, b)) = clash(flows, i, &forks) else {
            continue;
        };
        if !lead(&mut flows[i], at, b)? && !hoist(&mut flows[i], at, a)? {
            return Err(Error::Msg(format!("no bag view: event {at} of {} shows the rupee while Link is made to do something else, the game files differ", flows[i].name)));
        }
        left = forks_of(flows);
    }
    Ok(())
}

fn first_calls(f: &Flow, e: &Entry) -> Res<BS<u16>> {
    let mut out: BS<u16> = BS::new();
    let mut seen: BS<u16> = BS::new();
    let mut todo: Vec<u16> = vec![e.main];
    while let Some(i) = todo.pop() {
        let Some(x) = f.events.get(usize::from(i)) else {
            continue;
        };
        if !seen.insert(i) {
            continue;
        }
        match &x.kind {
            Kind::Sub { entry, .. } if entry.starts_with(PREFIX) => {
                out.insert(i);
            }
            Kind::Fork { .. } => return Err(Error::Msg(format!("no bag view: {} of {} splits before the chest opens, the game files differ", e.name, f.name))),
            k => todo.extend(targets(k)),
        }
    }
    Ok(out)
}

fn create(flows: &mut [Flow], roots: &BS<Spot>) -> Res<()> {
    for (at, name) in roots {
        let mut inner: BS<String> = BS::new();
        let main: u16 = entry_named(&flows[*at], name)?.main;
        for (i, x) in runs(flows, *at, main) {
            if let Some((j, n)) = callee(flows, i, &flows[i].events[usize::from(x)].kind)
                && roots.contains(&(j, n.clone()))
            {
                inner.insert(n);
            }
        }
        if !inner.is_empty() {
            continue;
        }
        let f: &mut Flow = &mut flows[*at];
        let calls: BS<u16> = first_calls(f, entry_named(f, name)?)?;
        if calls.is_empty() {
            return Err(Error::Msg(format!("no bag view: {name} of {} never opens the chest, the game files differ", f.name)));
        }
        for c in calls {
            let kept: Kind = f.events[usize::from(c)].kind.clone();
            let then: u16 = push(f, kept)?;
            let (a, x): (u16, u16) = action_slot(f, PLAYER, MAKE)?;
            f.events[usize::from(c)].kind = Kind::Action { next: then, actor: a, act: x, params: Some(make_params()) };
            for s in f.entries.iter_mut().flat_map(|e| e.subs.iter_mut()).filter(|s| **s == c) {
                *s = then;
            }
        }
    }
    Ok(())
}

fn entry_named<'a>(f: &'a Flow, name: &str) -> Res<&'a Entry> {
    f.entries.iter().find(|e| e.name == name).ok_or_else(|| Error::Msg(format!("no bag view: {} has no {name} entry", f.name)))
}

fn puts_away(flows: &[Flow], at: usize, start: u16, deep: usize) -> bool {
    let f: &Flow = &flows[at];
    let Some(e) = f.events.get(usize::from(start)) else {
        return false;
    };
    if deep == 0 {
        return false;
    }
    if matches!(swap_of(f, &e.kind), Some(Swap::PutAway)) {
        return true;
    }
    let inside: bool = callee(flows, at, &e.kind)
        .and_then(|(j, n)| flows[j].entries.iter().find(|e| e.name == n).map(|e| (j, e.main)))
        .is_some_and(|(j, m)| puts_away(flows, j, m, deep - 1));
    inside
        || match &e.kind {
            Kind::Action { next, .. } | Kind::Join { next } | Kind::Sub { next, .. } => puts_away(flows, at, *next, deep - 1),
            Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => cases.len() > 1 && cases.iter().all(|c| puts_away(flows, at, c.ev, deep - 1)),
            Kind::Fork { join, forks } => forks.iter().chain([join]).any(|x| puts_away(flows, at, *x, deep - 1)),
            Kind::Label { .. } => false,
        }
}

fn push(f: &mut Flow, kind: Kind) -> Res<u16> {
    let i: u16 = idx(f.events.len())?;
    f.events.push(Event { name: format!("{EVENT}{i}"), kind });
    Ok(i)
}

fn swap(f: &mut Flow, at: u16, how: Swap) -> Res<()> {
    let kept: Kind = f.events[usize::from(at)].kind.clone();
    let Kind::Action { next, .. } = kept else {
        return Err(Error::Format("no bag view: only an action can be swapped"));
    };
    let new: Kind = match how {
        Swap::Wake => {
            let (a, x): (u16, u16) = action_slot(f, PLAYER, SHOW)?;
            Kind::Action { next, actor: a, act: x, params: Some(show_params()) }
        }
        Swap::Held => {
            let (a, x): (u16, u16) = action_slot(f, SYSTEM, WAIT)?;
            Kind::Action { next, actor: a, act: x, params: Some(cont(vec![("IsWaitEnd", YES), ("Frames", Val::Int(1))])) }
        }
        Swap::PutAway => {
            let then: u16 = push(f, kept)?;
            let (a, x): (u16, u16) = action_slot(f, PLAYER, DROP)?;
            Kind::Action { next: then, actor: a, act: x, params: Some(drop_params()) }
        }
    };
    f.events[usize::from(at)].kind = new;
    Ok(())
}

fn copy(flows: &mut [Flow], at: usize, dirty: &BS<Spot>) -> Res<()> {
    let names: Vec<String> = dirty.iter().filter(|s| s.0 == at).map(|s| s.1.clone()).collect();
    if names.is_empty() {
        return Ok(());
    }
    let mut all: BS<u16> = BS::new();
    for n in &names {
        all.extend(events_of(flows, &(at, n.clone()))?);
    }
    let base: usize = flows[at].events.len();
    let mut m: BM<u16, u16> = BM::new();
    for (k, i) in all.iter().enumerate() {
        m.insert(*i, idx(base + k)?);
    }
    let mut done: BS<u16> = BS::new();
    for n in &names {
        let own: BS<u16> = events_of(flows, &(at, n.clone()))?;
        let mut gone: bool = false;
        for i in &own {
            if let Some((j, n)) = callee(flows, at, &flows[at].events[usize::from(*i)].kind) {
                gone |= puts_away(flows, j, entry_named(&flows[j], &n)?.main, DEEP);
            }
        }
        if gone {
            done.extend(own);
        }
    }
    let mut add: Vec<(Kind, Option<Swap>)> = Vec::new();
    for i in &all {
        let src: &Kind = &flows[at].events[usize::from(*i)].kind;
        let how: Option<Swap> = swap_of(&flows[at], src).filter(|h| !(matches!(h, Swap::PutAway) && done.contains(i)));
        let to: bool = callee(flows, at, src).is_some_and(|c| dirty.contains(&c));
        let mut k: Kind = remap(src, &m);
        if to && let Kind::Sub { entry, .. } | Kind::SubSwitch { entry, .. } = &mut k {
            *entry = format!("{PREFIX}{entry}");
        }
        add.push((k, how));
    }
    let f: &mut Flow = &mut flows[at];
    let mut swaps: Vec<(u16, Swap)> = Vec::new();
    for (k, how) in add {
        let i: u16 = push(f, k)?;
        if let Some(how) = how {
            swaps.push((i, how));
        }
    }
    for (i, how) in swaps {
        swap(f, i, how)?;
    }
    let get = |x: u16| -> u16 { m.get(&x).copied().unwrap_or(NONE) };
    let copies: Vec<Entry> = f
        .entries
        .iter()
        .filter(|e| names.contains(&e.name))
        .map(|e| Entry { name: format!("{PREFIX}{}", e.name), subs: e.subs.iter().map(|x| get(*x)).collect(), vars: e.vars.clone(), main: get(e.main), pad: e.pad })
        .collect();
    f.entries.extend(copies);
    Ok(())
}

pub fn apply(flows: &mut [Flow]) -> Res<usize> {
    if flows.iter().any(|f| f.entries.iter().any(|e| e.name.starts_with(PREFIX))) {
        return Err(Error::Format("no bag view: the chest flows were already patched"));
    }
    let calls: Vec<(usize, u16)> = guard_calls(flows)?;
    let roots: Vec<Spot> = calls.iter().filter_map(|(i, s)| callee(flows, *i, &flows[*i].events[usize::from(*s)].kind)).collect();
    let mut seen: BS<Spot> = BS::new();
    let mut todo: Vec<Spot> = roots.clone();
    while let Some(s) = todo.pop() {
        if seen.contains(&s) {
            continue;
        }
        for i in events_of(flows, &s)? {
            todo.extend(callee(flows, s.0, &flows[s.0].events[usize::from(i)].kind));
        }
        seen.insert(s);
    }
    let mut dirty: BS<Spot> = BS::new();
    loop {
        let was: usize = dirty.len();
        for s in &seen {
            let f: &Flow = &flows[s.0];
            let hit: bool = events_of(flows, s)?.into_iter().any(|i| {
                let k: &Kind = &f.events[usize::from(i)].kind;
                swap_of(f, k).is_some() || callee(flows, s.0, k).is_some_and(|c| dirty.contains(&c))
            });
            if hit {
                dirty.insert(s.clone());
            }
        }
        if dirty.len() == was {
            break;
        }
    }
    if let Some(r) = roots.iter().find(|r| !dirty.contains(r)) {
        return Err(Error::Msg(format!("no bag view: {} of {} never holds the chest's item up, the game files differ", r.1, flows[r.0].name)));
    }
    for at in 0..flows.len() {
        copy(flows, at, &dirty)?;
    }
    untangle(flows)?;
    let made: BS<Spot> = roots.iter().map(|(i, n)| (*i, format!("{PREFIX}{n}"))).collect();
    create(flows, &made)?;
    for (i, s) in &calls {
        if let Kind::Sub { entry, .. } = &mut flows[*i].events[usize::from(*s)].kind {
            *entry = format!("{PREFIX}{entry}");
        }
    }
    if let Some(m) = flows.iter().flat_map(sound).next() {
        return Err(Error::Msg(format!("no bag view: a chest flow is broken, {m}")));
    }
    Ok(calls.len())
}

pub fn stage(rf: &mut Romfs, work: &P) -> Res<Vec<Out>> {
    let staged = |p: &str| -> Option<Vec<u8>> { fs::read(p.split('/').fold(work.to_path_buf(), |a, s| a.join(s))).ok() };
    let paths: [String; 3] = flow_paths();
    let mut guarded: bool = false;
    for p in &paths {
        if let Some(z) = staged(p) {
            let b: Bf = Bf::parse(&rf.zs.decompress(&z)?)?;
            guarded |= !guard_calls(&b.flows)?.is_empty();
        }
    }
    if !guarded {
        return Ok(Vec::new());
    }
    let mut files: Vec<(Bf, usize, Option<u32>)> = Vec::new();
    let mut flows: Vec<Flow> = Vec::new();
    for p in &paths {
        let z: Vec<u8> = match staged(p) {
            Some(z) => z,
            None => rf.read(p)?,
        };
        let raw: Vec<u8> = rf.zs.decompress(&z)?;
        let b: Bf = Bf::parse(&raw)?;
        flows.push(b.flows.first().cloned().ok_or(Error::Format("no bag view: a chest flow file has no flow"))?);
        files.push((b, raw.len(), crate::flow_locations::dict_id(&z)));
    }
    apply(&mut flows)?;
    let mut outs: Vec<Out> = Vec::new();
    for ((p, (mut b, old, id)), f) in paths.iter().zip(files).zip(flows) {
        if b.flows[0] == f {
            continue;
        }
        b.flows[0] = f;
        let out: Vec<u8> = b.write()?;
        if Bf::parse(&out)? != b {
            return Err(Error::Format("no bag view: the written flow does not parse back to the edited model"));
        }
        outs.push(Out { path: p.clone(), old, new: out.len(), z: crate::zs::compress_raw(&out, id)? });
    }
    Ok(outs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bfevfl::Case;
    use crate::settings::{Settings, Value};
    use crate::slice::data::Data;
    use crate::slice::generate::{generate_data, GenOpts, Generated};

    fn actor(name: &str, acts: &[&str], queries: &[&str]) -> Actor {
        Actor { name: name.to_string(), sub: String::new(), arg: String::new(), actions: acts.iter().map(|s| s.to_string()).collect(), queries: queries.iter().map(|s| s.to_string()).collect(), params: None, ep: 0xFFFF, cut: 1 }
    }

    fn act(n: usize, actor: u16, act: u16, next: u16) -> Event {
        Event { name: format!("E{n}"), kind: Kind::Action { next, actor, act, params: None } }
    }

    fn call(n: usize, entry: &str, content: Val, next: u16) -> Event {
        Event { name: format!("E{n}"), kind: Kind::Sub { next, params: Some(cont(vec![("ContentName", content)])), flow: String::new(), entry: entry.to_string() } }
    }

    fn entry(name: &str, main: u16, subs: Vec<u16>) -> Entry {
        Entry { name: name.to_string(), subs, vars: Vec::new(), main, pad: 3 }
    }

    fn chest() -> Flow {
        let held: Vec<&str> = HELD.to_vec();
        Flow {
            name: "Dm_SY_TreasureboxSmall".to_string(),
            actors: vec![actor(STARTER, &[WAKE, SLEEP], &[]), actor(GUEST, &held, &[]), actor(SYSTEM, &[WAIT], &[]), actor(PLAYER, &[], &["EventQueryPlayerIsChild"])],
            events: vec![
                call(0, "Display", Val::Arg("ContentName".to_string()), 1),
                act(1, 0, 1, NONE),
                act(2, 0, 0, 3),
                act(3, 1, 2, 4),
                act(4, 1, 0, NONE),
                Event { name: "E5".to_string(), kind: Kind::Switch { actor: 3, query: 0, cases: vec![Case { val: 0, ev: 6 }, Case { val: 1, ev: 7 }], params: None } },
                call(6, "Success_", Val::Arg("ContentName".to_string()), NONE),
                call(7, "Success_", Val::Str(NO_BAG.to_string()), NONE),
                call(8, "Plain", Val::Arg("ContentName".to_string()), NONE),
                act(9, 2, 0, NONE),
            ],
            entries: vec![entry("Success_", 0, vec![0]), entry("Display", 2, vec![]), entry("Success_Prog_AmmoGuard_X", 5, vec![6, 7]), entry("Other", 8, vec![8]), entry("Plain", 9, vec![])],
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    enum Held {
        Nothing,
        Made,
        Shown,
        Gone,
    }

    #[derive(Clone, Copy)]
    struct Run {
        mini: Option<bool>,
        starter: bool,
    }

    fn follow(flows: &[Flow], i: usize, at: u16, run: Run, was: Held, bad: &mut BS<String>) -> BS<Held> {
        let Some(e) = flows[i].events.get(usize::from(at)) else {
            return BS::from([was]);
        };
        let f: &Flow = &flows[i];
        let mut now: BS<Held> = BS::from([was]);
        if let Some(x) = player_act(f, &e.kind) {
            let to: Option<Held> = match (x, was) {
                (MAKE, Held::Nothing) => Some(Held::Made),
                (SHOW, Held::Made) => Some(Held::Shown),
                (DROP, Held::Made | Held::Shown) => Some(Held::Gone),
                (MAKE | SHOW | DROP, _) => {
                    bad.insert(format!("{} event {at}: {x} while {was:?}", f.name));
                    None
                }
                _ => None,
            };
            now = BS::from([to.unwrap_or(was)]);
        }
        if let Some((j, n)) = callee(flows, i, &e.kind) {
            let inner: Option<bool> = match e.kind.params().and_then(|c| c.get("IsMiniGame")) {
                Some(Val::Bool(b)) => Some(*b != 0),
                Some(Val::Arg(_)) => run.mini,
                _ => None,
            };
            let main: u16 = entry_named(&flows[j], &n).unwrap().main;
            now = follow(flows, j, main, Run { mini: inner, ..run }, was, bad);
        }
        let mut nexts: BS<u16> = targets(&e.kind).into_iter().collect();
        match &e.kind {
            Kind::Switch { actor, query, cases, params } => {
                let q: &str = f.actors[usize::from(*actor)].queries[usize::from(*query)].as_str();
                let asks: bool = q == "EventQueryIsBool" && params.as_ref().and_then(|c| c.get("BoolValue")) == Some(&Val::Arg("IsMiniGame".to_string()));
                let known: Option<bool> = if q == "EventQueryExistEventStarter" { Some(run.starter) } else { run.mini.filter(|_| asks) };
                if let Some(yes) = known {
                    nexts = BS::from([cases.iter().find(|c| c.val == u32::from(!yes)).map_or(NONE, |c| c.ev)]);
                } else if cases.len() < 2 {
                    nexts.insert(NONE);
                }
            }
            Kind::Fork { join, forks } => {
                for x in forks {
                    now = now.into_iter().flat_map(|h| follow(flows, i, *x, run, h, bad)).collect();
                }
                nexts = BS::from([*join]);
            }
            _ => {}
        }
        if nexts.is_empty() {
            return now;
        }
        let mut out: BS<Held> = BS::new();
        for h in now {
            for n in &nexts {
                out.extend(follow(flows, i, *n, run, h, bad));
            }
        }
        out
    }

    fn beside(flows: &[Flow]) -> Vec<String> {
        forks_of(flows)
            .into_iter()
            .filter_map(|(i, at)| match &flows[i].events[usize::from(at)].kind {
                Kind::Fork { forks, .. } => clash(flows, i, forks).map(|(a, b)| format!("{} fork {at} branches {a} and {b}", flows[i].name)),
                _ => None,
            })
            .collect()
    }

    fn split() -> Flow {
        let mut f: Flow = chest();
        f.actors[3].actions = vec!["EventPlayerTurnAndLook".to_string(), "EventPlayerPlayASForFlowchart".to_string()];
        let wait = |n: usize, next: u16| -> Event { Event { name: format!("E{n}"), kind: Kind::Action { next, actor: 3, act: 0, params: Some(cont(vec![("IsWaitEnd", YES)])) } } };
        f.events.extend([
            Event { name: "E10".to_string(), kind: Kind::Fork { join: 11, forks: vec![12, 14] } },
            Event { name: "E11".to_string(), kind: Kind::Join { next: 15 } },
            act(12, 2, 0, 13),
            call(13, "Display", Val::Arg("ContentName".to_string()), NONE),
            wait(14, NONE),
            act(15, 2, 0, NONE),
        ]);
        f.entries.push(entry("Open", 10, vec![13]));
        f.events[0] = call(0, "Open", Val::Arg("ContentName".to_string()), 1);
        f
    }

    #[test]
    fn the_rupee_is_made_before_the_chest_opens_and_shown_after_link_has_turned() {
        let mut flows: Vec<Flow> = vec![split()];
        apply(&mut flows).unwrap();
        assert_eq!(beside(&flows), Vec::<String>::new());
        let f: &Flow = &flows[0];
        let root: &Entry = entry_named(f, "OOTRR_NoBag_Success_").unwrap();
        assert_eq!(player_act(f, &f.events[usize::from(root.main)].kind), Some(MAKE));
        assert!(root.subs.iter().all(|s| matches!(f.events[usize::from(*s)].kind, Kind::Sub { .. })));
        let mut bad: BS<String> = BS::new();
        let end: BS<Held> = follow(&flows, 0, root.main, Run { mini: Some(false), starter: true }, Held::Nothing, &mut bad);
        assert_eq!((end, bad), (BS::from([Held::Gone]), BS::new()));
        let mut lead_first: Flow = split();
        lead_first.events[14].kind = Kind::Action { next: 16, actor: 3, act: 0, params: Some(cont(vec![("IsWaitEnd", YES)])) };
        lead_first.events.push(act(16, 3, 1, NONE));
        let mut flows: Vec<Flow> = vec![lead_first];
        apply(&mut flows).unwrap();
        assert_eq!(beside(&flows), Vec::<String>::new());
        let f: &Flow = &flows[0];
        assert!(waits(f, &f.events[usize::from(entry_named(f, "OOTRR_NoBag_Open").unwrap().main)].kind));
        let mut stuck: Flow = split();
        stuck.events[12] = Event { name: "E12".to_string(), kind: Kind::Switch { actor: 3, query: 0, cases: vec![Case { val: 0, ev: 13 }], params: None } };
        assert!(apply(&mut [stuck]).is_err());
    }

    #[test]
    fn a_guard_entry_that_gives_no_rupee_of_its_own_is_refused() {
        let mut f: Flow = chest();
        f.events[7] = call(7, "Success_", Val::Arg("ContentName".to_string()), NONE);
        assert!(apply(&mut [f]).is_err());
        let mut f: Flow = chest();
        f.entries[2].subs = vec![6];
        assert!(apply(&mut [f]).is_err());
    }

    fn walk(flows: &[Flow], start: Spot2) -> Vec<(String, String, Option<Cont>)> {
        let mut seen: BS<Spot2> = BS::new();
        let mut todo: Vec<Spot2> = vec![start];
        let mut out: Vec<(String, String, Option<Cont>)> = Vec::new();
        while let Some((i, at)) = todo.pop() {
            if at == NONE || !seen.insert((i, at)) {
                continue;
            }
            let f: &Flow = &flows[i];
            let k: &Kind = &f.events[usize::from(at)].kind;
            match k {
                Kind::Action { next, actor, act, params } => {
                    let a: &Actor = &f.actors[usize::from(*actor)];
                    out.push((a.name.clone(), a.actions[usize::from(*act)].clone(), params.clone()));
                    todo.push((i, *next));
                }
                Kind::Switch { cases, .. } => todo.extend(cases.iter().map(|c| (i, c.ev))),
                Kind::Fork { join, forks } => todo.extend(forks.iter().chain([join]).map(|x| (i, *x))),
                Kind::Join { next } => todo.push((i, *next)),
                Kind::Sub { next, .. } => todo.push((i, *next)),
                Kind::SubSwitch { cases, .. } => todo.extend(cases.iter().map(|c| (i, c.ev))),
                Kind::Label { .. } => {}
            }
            if let Some((j, n)) = callee(flows, i, k)
                && let Some(e) = flows[j].entries.iter().find(|e| e.name == n)
            {
                todo.push((j, e.main));
            }
        }
        out
    }

    type Spot2 = (usize, u16);

    fn did(w: &[(String, String, Option<Cont>)], actor: &str, act: &str) -> bool {
        w.iter().any(|x| x.0 == actor && x.1 == act)
    }

    #[test]
    fn the_player_without_the_bag_is_shown_the_rupee_and_the_owner_the_chest() {
        let mut flows: Vec<Flow> = vec![chest()];
        assert_eq!(apply(&mut flows).unwrap(), 1);
        let none: Vec<(String, String, Option<Cont>)> = walk(&flows, (0, 7));
        assert!(!did(&none, STARTER, WAKE));
        assert!(HELD.iter().all(|h| !did(&none, GUEST, h)));
        assert!(did(&none, PLAYER, MAKE) && did(&none, PLAYER, SHOW) && did(&none, PLAYER, DROP) && did(&none, STARTER, SLEEP));
        assert!(none.iter().any(|x| x.1 == MAKE && x.2.as_ref().and_then(|c| c.get("Actor")) == Some(&Val::Str(NO_BAG.to_string()))));
        let keep: Vec<(String, String, Option<Cont>)> = walk(&flows, (0, 6));
        assert!(did(&keep, STARTER, WAKE) && did(&keep, GUEST, HELD[2]) && !did(&keep, PLAYER, MAKE) && !did(&keep, PLAYER, DROP));
        let before: Flow = chest();
        for i in (0..before.events.len()).filter(|i| *i != 7) {
            assert_eq!(flows[0].events[i], before.events[i], "event {i}");
        }
        assert_eq!(flows[0].entries[..before.entries.len()], before.entries[..]);
        let made: Vec<&str> = flows[0].entries[before.entries.len()..].iter().map(|e| e.name.as_str()).collect();
        assert_eq!(made, vec!["OOTRR_NoBag_Success_", "OOTRR_NoBag_Display"]);
        let root: &Entry = flows[0].entries.iter().find(|e| e.name == "OOTRR_NoBag_Success_").unwrap();
        assert_eq!(player_act(&flows[0], &flows[0].events[usize::from(root.main)].kind), Some(MAKE));
        let Kind::Action { next, .. } = &flows[0].events[usize::from(root.main)].kind else { panic!("the root does not start with the create") };
        assert_eq!(root.subs, vec![*next]);
        assert!(sound(&flows[0]).is_empty());
    }

    #[test]
    fn a_flow_with_no_guarded_chest_is_left_alone_and_a_second_patch_is_refused() {
        let mut plain: Flow = chest();
        plain.entries.retain(|e| !e.name.contains(GUARD));
        let mut flows: Vec<Flow> = vec![plain.clone()];
        assert_eq!(apply(&mut flows).unwrap(), 0);
        assert_eq!(flows[0], plain);
        let mut flows: Vec<Flow> = vec![chest()];
        apply(&mut flows).unwrap();
        assert!(apply(&mut flows).is_err());
        let mut dull: Flow = chest();
        dull.events[2] = act(2, 2, 0, NONE);
        dull.events[1] = act(1, 2, 0, NONE);
        assert!(apply(&mut [dull]).is_err());
        let empty: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr_no_bag_empty_{}", std::process::id()));
        if let Some(root) = romfs() {
            let mut rf: Romfs = Romfs::open(&root).unwrap();
            assert!(stage(&mut rf, &empty).unwrap().is_empty());
        }
    }

    fn romfs() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            None
        }
    }

    #[test]
    fn the_new_actions_take_the_parameters_the_game_gives_them() {
        let Some(root) = romfs() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read_zs("Event/EventFlow/Dm_SY_GetInEvent.bfevfl.zs").unwrap();
        let b: Bf = Bf::parse(&raw).unwrap();
        let f: &Flow = &b.flows[0];
        let all = |name: &str| -> Vec<Cont> {
            f.events
                .iter()
                .filter_map(|e| match &e.kind {
                    Kind::Action { actor, act, params: Some(c), .. } if f.actors[usize::from(*actor)].name == PLAYER && f.actors[usize::from(*actor)].actions[usize::from(*act)] == name => Some(c.clone()),
                    _ => None,
                })
                .collect()
        };
        let mut made: Cont = make_params();
        made.items.iter_mut().filter(|i| i.0 == "Actor").for_each(|i| i.1 = Val::Arg("ActorName".to_string()));
        assert!(all(MAKE).contains(&made), "{:?}", all(MAKE));
        assert!(all(SHOW).contains(&show_params()), "{:?}", all(SHOW));
        assert!(all(DROP).contains(&drop_params()), "{:?}", all(DROP));
    }

    fn place(g: &mut Generated, spot: &str, item: &str) {
        let from: String = g.seed_file.placements.iter().find(|(l, i)| i.as_str() == item && l.as_str() != spot).map(|(l, _)| l.clone()).unwrap_or_else(|| panic!("the seed holds no {item}"));
        let there: String = g.seed_file.placements[spot].clone();
        g.seed_file.placements.insert(from, there);
        g.seed_file.placements.insert(spot.to_string(), item.to_string());
    }

    #[test]
    fn no_built_chest_shows_ammo_to_a_player_without_its_bag() {
        let Some(root) = romfs() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        for (fast, seed) in [(false, "no bag view slow"), (true, "no bag view fast")] {
            let mut s: Settings = Settings::default();
            crate::slice::pick::shuffle_both(&mut s);
            s.set(crate::qol::chest_anim::SETTING, Value::Bool(fast)).unwrap();
            s.set(crate::slice::treasure::SETTING, Value::s(crate::slice::treasure::REWARD)).unwrap();
            let mut g: Generated = generate_data(&d, &s, seed, &GenOpts::default()).unwrap();
            place(&mut g, "KF Midos Bottom Right Chest", "Arrows (10)");
            place(&mut g, "KF Kokiri Sword Chest", "Bombs (20)");
            place(&mut g, crate::slice::treasure::LOC, "Bombs (5)");
            let load: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr_no_bag_{}_{fast}", std::process::id()));
            let _ = std::fs::remove_dir_all(&load);
            let out: std::path::PathBuf = crate::slice::edit::build(&g.seed_file, &root, &load, seed).unwrap().root.join("romfs");
            let mut rf: Romfs = Romfs::open(&root).unwrap();
            let flows: Vec<Flow> = flow_paths()
                .iter()
                .map(|p| {
                    let z: Vec<u8> = std::fs::read(p.split('/').fold(out.clone(), |a, x| a.join(x))).unwrap_or_else(|e| panic!("{p}: {e}"));
                    Bf::parse(&rf.zs.decompress(&z).unwrap()).unwrap().flows.remove(0)
                })
                .collect();
            let side: Vec<String> = beside(&flows);
            println!("faster chests {fast}: {} forks run a new player action beside one the scene waits for: {side:?}", side.len());
            let mut guards: BS<String> = BS::new();
            let mut wrong: Vec<String> = Vec::new();
            let mut steps: BS<String> = BS::new();
            let mut owners: usize = 0;
            for (i, f) in flows.iter().enumerate() {
                assert!(sound(f).is_empty(), "{}", f.name);
                for e in f.entries.iter().filter(|e| e.name.contains(GUARD) && !e.name.starts_with(PREFIX)) {
                    guards.insert(format!("{}:{}", f.name, e.name));
                    for at in &e.subs {
                        let Kind::Sub { params: Some(c), .. } = &f.events[usize::from(*at)].kind else {
                            panic!("{}: a guard entry lists a call without parameters", e.name);
                        };
                        let w: Vec<(String, String, Option<Cont>)> = walk(&flows, (i, *at));
                        let held: bool = did(&w, STARTER, WAKE) || did(&w, GUEST, HELD[2]);
                        if c.get("ContentName") == Some(&Val::Str(NO_BAG.to_string())) {
                            if held || !did(&w, PLAYER, MAKE) || !did(&w, PLAYER, SHOW) || !did(&w, PLAYER, DROP) {
                                wrong.push(format!("{}:{}", f.name, e.name));
                            }
                            for starter in [true, false] {
                                let mut bad: BS<String> = BS::new();
                                let ends: BS<Held> = follow(&flows, i, *at, Run { mini: None, starter }, Held::Nothing, &mut bad);
                                println!("{}:{} starter {starter} ends with the rupee {ends:?}, {} bad steps {bad:?}", f.name, e.name, bad.len());
                                steps.extend(bad);
                                if starter && ends != BS::from([Held::Gone]) || ends.iter().any(|h| ![Held::Nothing, Held::Gone].contains(h)) {
                                    steps.insert(format!("{}:{} ends with the rupee {ends:?}", f.name, e.name));
                                }
                            }
                        } else {
                            owners += 1;
                            assert!(held && !did(&w, PLAYER, MAKE), "{}:{} changed what a bag owner sees", f.name, e.name);
                        }
                    }
                }
            }
            println!("faster chests {fast}: {} of {} guarded chest gives still show the chest's ammo without its bag: {wrong:?}", wrong.len(), guards.len());
            assert!(guards.iter().any(|x| x.starts_with("Dm_SY_TreasureboxSmall:")), "{guards:?}");
            assert!(guards.iter().any(|x| x.starts_with("Dm_SY_Treasurebox:")), "{guards:?}");
            assert!(guards.iter().any(|x| x.starts_with("MiniGame_SequentialChoiceTreasure:")), "{guards:?}");
            assert_eq!(owners, guards.len());
            assert_eq!(wrong, Vec::<String>::new());
            assert_eq!(side, Vec::<String>::new());
            assert_eq!(steps, BS::new(), "a path shows or removes a rupee that was not made");
            let _ = std::fs::remove_dir_all(&load);
        }
    }
}
