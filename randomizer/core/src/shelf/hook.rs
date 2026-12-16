//! Shelf deals of progressive upgrades sell the next tier the player lacks, once per shelf.
//!
//! The shared shelf shop flow DisplayShop gets two entries:
//!
//! - [`PICK`] runs right after the player says yes to a purchase, before the shop asks whether the
//!   item can be carried (event 280). When Shop_SelectItemName names a tier of such a
//!   family, it asks each of the family's shelves whether one of its sold counters (Shop_SoldNum,
//!   one per keeper, kept across saves by shelf::counters) is above 0. Otherwise it writes the next tier the player lacks (the chest chain's
//!   question, progressive::chain) into Shop_SelectItemName, which the get scene, its fanfare and
//!   the get window and the grant all read (the keeper's AI adds the actor it names). A player who
//!   owns the top tier gets the top tier named. Game data writes are queued and land on a later
//!   frame, so [`PICK`] waits a few frames after its write before the shop goes on. Only the shelf
//!   cursor writes Shop_SelectItemName, and it has closed by then, so the name stays.
//! - The shop asks whether the pouch has room twice: when the player picks a shelf ([`AVAILABLE`])
//!   and after the purchase question ([`ROOM`]). An
//!   owned Hookshot answers "full" (seen in the game), so the shop refused the Longshot.
//!   [`tier_sales`] passes both questions while the family's shelves have a tier the player lacks,
//!   whichever of its tiers is named; only the price is asked. Otherwise the game's own answer
//!   stays. "Full" at [`ROOM`] led to an event that only reports an error, which ends the talk with
//!   the item still held up to the camera. It now goes back to the shelves, like a No to the
//!   purchase question.
//! - [`GIVE`] runs after every grant (the first purchase and the repeat purchase paths). It adds
//!   the tier Shop_SelectItemName names like Saria's gift, and for an Ocarina writes the equip slot
//!   (crate::ocarina_hold::after), so the player gets that tier whatever the game itself added for
//!   the shelf. A Bow or Slingshot then brings its starting bag (crate::starter_bags::after): no
//!   other give of the shop adds it, and a Bow came with 0 of 0 arrows. The tier comes last, so a first tier the game added cannot leave a higher one lower.
//!
//! - [`SYNC`] runs after every grant too, in seeds with deals in a shop that has a keeper per
//!   age (the Kokiri, Goron and Zora shops). Each keeper counts its own sales of a slot, so a deal
//!   bought from one keeper would still stand on the other's shelf. For every such deal slot, once
//!   any keeper's sold counter is above 0, it writes 1 to the counters of all of them, so the slot
//!   is sold out whichever keeper the player visits. The Kokiri Shop of a child before the Deku
//!   Tree quest is past Step02 counts a first purchase only after the grant, so [`SYNC`] also runs
//!   once that is done ([`COUNTED`]). Running it twice changes nothing.
//!
//! The keeper handles a grant on a later frame, so these entries run a few frames after it.

use crate::bfevfl::idx16;
use std::collections::{BTreeMap as BM, BTreeSet as BS};

use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Case, Cont, Entry, Event, Flow, Kind, Val};
use crate::dungeon_credit::sound;
use crate::error::{Error as E, Res};
use crate::progressive::{owners, tiers};
use crate::shelf::{Job, What};

pub const FLOW: &str = "Event/EventFlow/DisplayShop.bfevfl.zs";
pub const PICK: &str = "OOTRR_ShelfTier";
pub const GIVE: &str = "OOTRR_ShelfGive";
pub const SYNC: &str = "OOTRR_ShelfSync";
pub const CREDIT: &str = "OOTRR_ShelfCredit";

/// A deal slot that sells a dungeon item: its sold counters and the dungeon its sale credits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credit {
    pub counters: Vec<String>,
    pub item: crate::gift_keys::Item,
    pub dungeon: &'static str,
}
pub const NAME: &str = "Shop_SelectItemName";
/// The shop's item category question right after "buy it?", which every purchase passes.
pub const CHECK: (usize, &str) = (280, "Event27");
/// The grants and the events they lead to: the repeat purchase, and the first purchase of the
/// special item categories and of everything else (every upgrade).
pub const GRANTS: [(usize, &str, u16); 3] = [(156, "Event281", 277), (461, "Event543", 430), (16, "Event123", 462)];
/// The wait after every first purchase, once it is counted, and the event (the save) it leads to.
pub const COUNTED: (usize, &str, u16) = (315, "Event261", 276);
/// The pouch room question after the purchase question. Its answer 2 (full) only reports an error
/// and ends the talk, as the selection check already refuses a full pouch.
pub const ROOM: (usize, &str) = (6, "Event77");
/// "Buy it?": its answer 1 (no) closes the talk and opens the shelves again.
pub const CHOICE: (usize, &str) = (1, "Event17");

const TALK_CHOICE: &str = "EventQueryTalkChoice2";
const SYSTEM: &str = "GameSystemActor";
const ERROR: &str = "EventTriggerSendErrorToEventResource";
const RETURN: &str = "Buy_ReturnStart";
const GRANT: &str = "EventTriggerGetItemAtShop";
const STARTER: &str = "Npc_EventStarter";
const SORT: &str = "EventQueryCheckShopSelectItemName";
const DATA: &str = "GameDataActor";
const ASK: &str = "EventQueryIsGameDataString64";
const COUNT: &str = "EventQueryIsGameDataInt";
const OWNS: &str = "EventQueryCheckIsGet";
const PRICE: &str = "EventQueryCheckBuyResult";
const FITS: &str = "EventQueryCanAddToPorchByGameData";
const POUCH: &str = "PouchSystemActor";
const WAITER: &str = "EventSystemActor";
const WAIT: &str = "EventWait";
const SET: &str = "EventTriggerSetGameDataString64";
const SET_INT: &str = "EventTriggerSetGameDataInt";
const PREFIX: &str = "OOTRR_Tier";

/// A family sold tier by tier: the sold counters of each shelf that holds it, one per keeper.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sold {
    pub family: &'static str,
    pub shelves: Vec<Vec<String>>,
}

/// The families the seed's tiered shelves sell, in name order.
pub fn plan(jobs: &[Job]) -> Vec<Sold> {
    let mut by: BM<&'static str, Sold> = BM::new();
    for j in jobs {
        let (Some(f), What::Deal { .. }) = (j.tiered, &j.what) else {
            continue;
        };
        by.entry(f).or_insert_with(|| Sold { family: f, shelves: Vec::new() }).shelves.push(j.counters.clone());
    }
    by.into_values().collect()
}

/// The sold counters of each deal slot that more than one keeper sells, one list per slot.
pub fn shared(jobs: &[Job]) -> Vec<Vec<String>> {
    jobs.iter().filter(|j| j.once() && j.counters.len() > 1).map(|j| j.counters.clone()).collect()
}

fn push(f: &mut Flow, kind: Kind) -> Res<u16> {
    let i: u16 = idx16(f.events.len())?;
    f.events.push(Event { name: format!("{PREFIX}{i}"), kind });
    Ok(i)
}

fn cont(items: &[(&str, Val)]) -> Cont {
    Cont { items: items.iter().map(|(k, v)| (k.to_string(), v.clone())).collect() }
}

fn holder(f: &Flow, who: &str) -> Res<usize> {
    f.actors.iter().position(|a| a.name == who && a.sub.is_empty()).ok_or_else(|| E::Msg(format!("shelf tiers: the shop flow has no {who}, the game files differ")))
}

fn query(f: &mut Flow, who: &str, q: &str) -> Res<(u16, u16)> {
    let i: usize = holder(f, who)?;
    let j: usize = match f.actors[i].queries.iter().position(|x| x == q) {
        Some(j) => j,
        None => {
            f.actors[i].queries.push(q.to_string());
            f.actors[i].queries.len() - 1
        }
    };
    Ok((idx16(i)?, idx16(j)?))
}

pub(super) fn retarget(k: &mut Kind, from: u16, to: u16) -> usize {
    let mut n: usize = 0;
    let mut swap = |t: &mut u16| {
        if *t == from {
            *t = to;
            n += 1;
        }
    };
    match k {
        Kind::Action { next, .. } | Kind::Join { next } | Kind::Sub { next, .. } => swap(next),
        Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => cases.iter_mut().for_each(|c| swap(&mut c.ev)),
        Kind::Fork { join, forks } => {
            swap(join);
            forks.iter_mut().for_each(swap);
        }
        Kind::Label { .. } => {}
    }
    n
}

pub(super) fn reach(f: &Flow, from: u16) -> BS<u16> {
    let mut seen: BS<u16> = BS::new();
    let mut todo: Vec<u16> = vec![from];
    while let Some(i) = todo.pop() {
        if i == NONE || !seen.insert(i) {
            continue;
        }
        if let Some(e) = f.events.get(i as usize) {
            todo.extend(e.kind.nexts());
        }
    }
    seen
}

fn action_name(f: &Flow, actor: u16, act: u16) -> Option<(&str, &str)> {
    let a = f.actors.get(actor as usize)?;
    Some((a.name.as_str(), a.actions.get(act as usize)?.as_str()))
}

fn grant_ok(f: &Flow, i: usize, name: &str) -> Res<u16> {
    let e: &Event = f.events.get(i).ok_or_else(|| E::Msg(format!("shelf tiers: the shop flow has no event {i}, the game files differ")))?;
    let Kind::Action { next, actor, act, .. } = &e.kind else {
        return Err(E::Msg(format!("shelf tiers: event {i} is not an action, the game files differ")));
    };
    if e.name != name || action_name(f, *actor, *act) != Some((STARTER, GRANT)) {
        return Err(E::Msg(format!("shelf tiers: event {i} is not the shop grant {name}, the game files differ")));
    }
    Ok(*next)
}

fn counted_ok(f: &Flow) -> Res<()> {
    let (i, name, to): (usize, &str, u16) = COUNTED;
    match f.events.get(i) {
        Some(Event { name: n, kind: Kind::Action { next, actor, act, .. } }) if n == name && *next == to && action_name(f, *actor, *act) == Some((WAITER, WAIT)) => Ok(()),
        _ => Err(E::Msg(format!("shelf tiers: event {i} is not the wait {name} that leads to event {to}, the game files differ"))),
    }
}

fn check_ok(f: &Flow) -> Res<()> {
    let (i, name): (usize, &str) = CHECK;
    let ok: bool = f.events.get(i).is_some_and(|e| {
        e.name == name && matches!(&e.kind, Kind::Switch { actor, query, .. } if f.actors.get(*actor as usize).is_some_and(|a| a.name == STARTER && a.queries.get(*query as usize).is_some_and(|q| q == SORT)))
    });
    if !ok {
        return Err(E::Msg(format!("shelf tiers: event {i} is not the purchase question {name}, the game files differ")));
    }
    Ok(())
}

fn is_name(f: &mut Flow, value: &str, hit: u16, miss: u16) -> Res<u16> {
    let (a, q): (u16, u16) = query(f, DATA, ASK)?;
    let c: Cont = cont(&[("GameDataName", Val::Str(NAME.to_string())), ("Index", Val::Int(-1)), ("Value", Val::Str(value.to_string()))]);
    push(f, Kind::Switch { actor: a, query: q, cases: vec![Case { val: 0, ev: hit }, Case { val: 1, ev: miss }], params: Some(c) })
}

fn set_name(f: &mut Flow, value: &str, next: u16) -> Res<u16> {
    let (a, x): (u16, u16) = crate::start_state::slot(f, DATA, SET)?;
    let c: Cont = cont(&[("GameDataName", Val::Str(NAME.to_string())), ("Value", Val::Str(value.to_string())), ("Index", Val::Int(-1))]);
    push(f, Kind::Action { next, actor: a, act: x, params: Some(c) })
}

fn sold_any(f: &mut Flow, counters: &[String], yes: u16, no: u16) -> Res<u16> {
    let mut ask: u16 = no;
    for n in counters.iter().rev() {
        let (a, q): (u16, u16) = query(f, DATA, COUNT)?;
        let c: Cont = cont(&[("GameDataName", Val::Str(n.clone())), ("Index", Val::Int(-1)), ("Value", Val::Int(0))]);
        ask = push(f, Kind::Switch { actor: a, query: q, cases: vec![Case { val: 0, ev: ask }, Case { val: 1, ev: ask }, Case { val: 2, ev: yes }], params: Some(c) })?;
    }
    Ok(ask)
}

fn sold_gate(f: &mut Flow, shelves: &[Vec<String>], sold: u16, open: u16) -> Res<u16> {
    let mut at: u16 = sold;
    for cs in shelves.iter().rev() {
        at = sold_any(f, cs, at, open)?;
    }
    Ok(at)
}

fn owned(f: &mut Flow, who: &str, yes: u16, no: u16) -> Res<u16> {
    let (a, q): (u16, u16) = query(f, DATA, OWNS)?;
    let c: Cont = cont(&[("ActorName", Val::Str(who.to_string()))]);
    push(f, Kind::Switch { actor: a, query: q, cases: vec![Case { val: 0, ev: yes }, Case { val: 1, ev: no }], params: Some(c) })
}

fn settle(f: &mut Flow, next: u16) -> Res<u16> {
    let (a, x): (u16, u16) = crate::start_state::slot(f, WAITER, WAIT)?;
    let c: Cont = cont(&[("IsWaitEnd", Val::Bool(1)), ("Frames", Val::Int(crate::pickup_tiers::SETTLE))]);
    push(f, Kind::Action { next, actor: a, act: x, params: Some(c) })
}

/// The question chain that names the next tier of `family` the player lacks, then waits until the
/// name can be read.
fn next_tier(f: &mut Flow, family: &str) -> Res<u16> {
    let o: &[&str] = owners(family)?;
    let wait: u16 = settle(f, NONE)?;
    let mut gives: Vec<u16> = Vec::new();
    for x in o {
        gives.push(set_name(f, x, wait)?);
    }
    let (a, q): (u16, u16) = crate::progressive::ensure(f, DATA, OWNS)?;
    let root: Kind = crate::progressive::chain(f, a, q, family, o, &gives)?;
    push(f, root)
}

fn pick_entry(f: &mut Flow, sold: &[Sold]) -> Res<u16> {
    let mut miss: u16 = NONE;
    for s in sold.iter().rev() {
        let open: u16 = next_tier(f, s.family)?;
        let gate: u16 = sold_gate(f, &s.shelves, NONE, open)?;
        for x in owners(s.family)?.iter().rev() {
            miss = is_name(f, x, gate, miss)?;
        }
    }
    Ok(miss)
}

fn distinct(sold: &[Sold]) -> Res<()> {
    for (i, a) in sold.iter().enumerate() {
        let oa: &[&str] = owners(a.family)?;
        for b in &sold[i + 1..] {
            if owners(b.family)?.iter().any(|x| oa.contains(x)) {
                return Err(E::Msg(format!("shelf tiers: {} and {} share a tier name and cannot be sold in one shop flow", a.family, b.family)));
            }
        }
    }
    Ok(())
}

fn give_entry(f: &mut Flow, sold: &[Sold]) -> Res<u16> {
    let mut miss: u16 = NONE;
    for s in sold.iter().rev() {
        let (t, o): (&[&str], &[&str]) = (tiers(s.family)?, owners(s.family)?);
        for (tier, owner) in t.iter().zip(o).rev() {
            let bag: u16 = crate::starter_bags::after(f, tier, NONE)?.unwrap_or(NONE);
            let add: u16 = crate::ocarina_hold::after(f, tier, bag)?;
            miss = is_name(f, owner, add, miss)?;
        }
    }
    Ok(miss)
}

fn set_int(f: &mut Flow, name: &str, value: i32, next: u16) -> Res<u16> {
    let (a, x): (u16, u16) = crate::start_state::slot(f, DATA, SET_INT)?;
    let c: Cont = cont(&[("GameDataName", Val::Str(name.to_string())), ("Value", Val::Int(value)), ("Index", Val::Int(-1))]);
    push(f, Kind::Action { next, actor: a, act: x, params: Some(c) })
}

/// For each dungeon item slot: once one of its counters is exactly 1 (just sold), its dungeon
/// credit runs and every counter of the slot becomes 2, which stays sold out and is never credited
/// again.
fn credit_entry(f: &mut Flow, cs: &[Credit]) -> Res<u16> {
    let mut next: u16 = NONE;
    for c in cs.iter().rev() {
        let mut mark: u16 = next;
        for n in c.counters.iter().rev() {
            mark = set_int(f, n, 2, mark)?;
        }
        let credit: u16 = crate::gift_keys::credit(f, c.item, c.dungeon, mark)?;
        let mut ask: u16 = next;
        for n in c.counters.iter().rev() {
            let (a, q): (u16, u16) = query(f, DATA, COUNT)?;
            let p: Cont = cont(&[("GameDataName", Val::Str(n.clone())), ("Index", Val::Int(-1)), ("Value", Val::Int(1))]);
            ask = push(f, Kind::Switch { actor: a, query: q, cases: vec![Case { val: 0, ev: ask }, Case { val: 1, ev: credit }, Case { val: 2, ev: ask }], params: Some(p) })?;
        }
        next = ask;
    }
    Ok(next)
}

/// For each slot: when any of its counters is above 0, all of them become 1.
fn sync_entry(f: &mut Flow, shared: &[Vec<String>]) -> Res<u16> {
    let mut next: u16 = NONE;
    for cs in shared.iter().rev() {
        let mut mark: u16 = next;
        for c in cs.iter().rev() {
            mark = set_int(f, c, 1, mark)?;
        }
        next = sold_any(f, cs, mark, next)?;
    }
    Ok(next)
}

fn call(f: &mut Flow, entry: &str, next: u16) -> Res<u16> {
    push(f, Kind::Sub { next, params: None, flow: String::new(), entry: entry.to_string() })
}

/// Adds the entries to the shop flow `f`: [`PICK`] before the purchase question and [`GIVE`]
/// after every grant when `sold` names families, [`SYNC`] after every grant and after [`COUNTED`]
/// when `shared` names slots. Every entry that reaches a new call preloads it.
pub fn apply(f: &mut Flow, sold: &[Sold], shared: &[Vec<String>]) -> Res<()> {
    apply_with(f, sold, shared, &[])
}

pub fn apply_with(f: &mut Flow, sold: &[Sold], shared: &[Vec<String>], credits: &[Credit]) -> Res<()> {
    let credited: Vec<&Vec<String>> = credits.iter().map(|c| &c.counters).collect();
    let shared: Vec<Vec<String>> = shared.iter().filter(|s| !credited.contains(s)).cloned().collect();
    let shared: &[Vec<String>] = &shared;
    if sold.is_empty() && shared.is_empty() && credits.is_empty() {
        return Err(E::Format("shelf tiers: no family is sold tier by tier and no slot is shared"));
    }
    distinct(sold)?;
    if f.entries.iter().any(|e| e.name == PICK || e.name == GIVE || e.name == SYNC || e.name == CREDIT) {
        return Err(E::Format("shelf tiers: the shop flow already holds the shelf entries"));
    }
    check_ok(f)?;
    counted_ok(f)?;
    for (i, name, next) in GRANTS {
        if grant_ok(f, i, name)? != next {
            return Err(E::Msg(format!("shelf tiers: the grant {name} does not lead to event {next}, the game files differ")));
        }
    }
    let pad: u16 = f.entries.first().map(|e| e.pad).ok_or(E::Format("shelf tiers: the shop flow has no entries"))?;
    let n: usize = f.events.len();
    let mut calls: Vec<u16> = Vec::new();
    let mut added: Vec<(&str, u16)> = Vec::new();
    if !sold.is_empty() {
        let pick: u16 = pick_entry(f, sold)?;
        let give: u16 = give_entry(f, sold)?;
        let at: u16 = idx16(CHECK.0)?;
        let before: u16 = call(f, PICK, at)?;
        let mut moved: usize = 0;
        for e in f.events.iter_mut().take(n) {
            moved += retarget(&mut e.kind, at, before);
        }
        if moved == 0 {
            return Err(E::Format("shelf tiers: nothing leads to the purchase question"));
        }
        calls.push(before);
        added.push((PICK, pick));
        added.push((GIVE, give));
    }
    if !shared.is_empty() {
        let sync: u16 = sync_entry(f, shared)?;
        added.push((SYNC, sync));
    }
    if !credits.is_empty() {
        let c: u16 = credit_entry(f, credits)?;
        added.push((CREDIT, c));
    }
    for (g, _, next) in GRANTS {
        let mut to: u16 = next;
        if !credits.is_empty() {
            to = call(f, CREDIT, to)?;
            calls.push(to);
        }
        if !shared.is_empty() {
            to = call(f, SYNC, to)?;
            calls.push(to);
        }
        if !sold.is_empty() {
            to = call(f, GIVE, to)?;
            calls.push(to);
        }
        let wait: u16 = settle(f, to)?;
        if let Kind::Action { next: x, .. } = &mut f.events[g].kind {
            *x = wait;
        }
    }
    if !shared.is_empty() {
        let (at, _, next): (usize, &str, u16) = COUNTED;
        let late: u16 = call(f, SYNC, next)?;
        calls.push(late);
        let wait: u16 = settle(f, late)?;
        if let Kind::Action { next: x, .. } = &mut f.events[at].kind {
            *x = wait;
        }
    }
    for k in 0..f.entries.len() {
        let r: BS<u16> = reach(f, f.entries[k].main);
        for c in &calls {
            if r.contains(c) && !f.entries[k].subs.contains(c) {
                f.entries[k].subs.push(*c);
            }
        }
    }
    for (name, main) in added {
        f.entries.push(Entry { name: name.to_string(), subs: Vec::new(), vars: Vec::new(), main, pad });
    }
    Ok(())
}

/// What may differ from the game's flow: new events past its own, the retargeted way into the
/// purchase question, the nexts of the grants and of [`COUNTED`], new sub calls in the entries' preload lists, new
/// actions and questions on the game's own actors, and the two entries.
pub fn audit(a: &Flow, b: &Flow) -> Vec<String> {
    let mut bad: Vec<String> = sound(b);
    if a.name != b.name || b.actors.len() != a.actors.len() || b.events.len() <= a.events.len() || b.entries.len() <= a.entries.len() || b.entries.len() > a.entries.len() + 4 {
        bad.push("the flow lost or gained actors, events or entries it should not".to_string());
        return bad;
    }
    for (i, (x, y)) in a.actors.iter().zip(&b.actors).enumerate() {
        let grown: bool = y.actions.starts_with(&x.actions) && y.queries.starts_with(&x.queries) && {
            let mut z = y.clone();
            z.actions.truncate(x.actions.len());
            z.queries.truncate(x.queries.len());
            z == *x
        };
        if !grown {
            bad.push(format!("actor {i} {} changed in more than new actions and questions", x.name));
        }
    }
    let new = |t: u16| (t as usize) >= a.events.len() && t != NONE;
    for (i, (x, y)) in a.events.iter().zip(&b.events).enumerate() {
        if x == y {
            continue;
        }
        let (tx, ty): (Vec<u16>, Vec<u16>) = (x.kind.nexts(), y.kind.nexts());
        let same_but_targets: bool = x.name == y.name && tx.len() == ty.len() && {
            let mut z: Kind = y.kind.clone();
            for (p, q) in tx.iter().zip(&ty) {
                if p != q {
                    retarget(&mut z, *q, *p);
                }
            }
            z == x.kind
        };
        let moved: bool = tx.iter().zip(&ty).all(|(p, q)| p == q || (*p as usize == CHECK.0 || i == COUNTED.0 || GRANTS.iter().any(|g| g.0 == i)) && new(*q));
        if !same_but_targets || !moved {
            bad.push(format!("event {i} {} changed", x.name));
        }
    }
    for (x, y) in a.entries.iter().zip(&b.entries) {
        let mut z: Entry = y.clone();
        z.subs.truncate(x.subs.len());
        let added: bool = y.subs.len() >= x.subs.len() && y.subs[x.subs.len()..].iter().all(|s| matches!(b.events.get(*s as usize).map(|e| &e.kind), Some(Kind::Sub { entry, flow, .. }) if flow.is_empty() && (entry == PICK || entry == GIVE || entry == SYNC || entry == CREDIT)));
        if z != *x || !added {
            bad.push(format!("entry {} changed", x.name));
        }
    }
    let names: Vec<&str> = b.entries.iter().skip(a.entries.len()).map(|e| e.name.as_str()).collect();
    let known: bool = !names.is_empty() && names.iter().all(|n| [PICK, GIVE, SYNC, CREDIT].contains(n)) && (names.contains(&PICK) == names.contains(&GIVE));
    if !known {
        bad.push(format!("the new entries are {names:?}"));
    }
    // Every sub call an entry reaches is in its preload list (a missing one crashed the game).
    for e in &b.entries {
        for i in reach(b, e.main) {
            if (i as usize) >= a.events.len() && matches!(b.events.get(i as usize).map(|x| &x.kind), Some(Kind::Sub { .. })) && !e.subs.contains(&i) {
                bad.push(format!("entry {} reaches the call {i} without preloading it", e.name));
            }
        }
    }
    bad
}

/// The tunic question of the shop flow: entry [`CLOTH`] asks whether the player is a child once
/// Shop_SelectItemName names a tunic, and for a child goes on to the Goron and Zora shops'
/// "that outfit is for grown-ups" refusal. Other shops already sell a tunic to a child.
pub const CLOTH: &str = "Outofstock_SelectCloth";
pub const AGE: (usize, &str) = (84, "Event169");
const PLAYER: &str = "Player_Event";
const IS_CHILD: &str = "EventQueryPlayerIsChild";
/// The answer of a yes or no question that means yes (a child).
const YES: u32 = 0;

/// Lets a child buy a tunic in every shop: the child answer of the tunic age question leads where
/// the adult one does. Idempotent. Returns whether it changed the flow.
pub fn child_tunics(f: &mut Flow) -> Res<bool> {
    let (i, name): (usize, &str) = AGE;
    if !f.entries.iter().any(|e| e.name == CLOTH && reach(f, e.main).contains(&(i as u16))) {
        return Err(E::Msg(format!("child tunics: the shop flow entry {CLOTH} does not reach event {i}, the game files differ")));
    }
    let asks: bool = f.events.get(i).is_some_and(|e| {
        e.name == name
            && matches!(&e.kind, Kind::Switch { actor, query, cases, .. } if cases.len() == 2 && f.actors.get(*actor as usize).is_some_and(|a| a.name == PLAYER && a.queries.get(*query as usize).is_some_and(|q| q == IS_CHILD)))
    });
    if !asks {
        return Err(E::Msg(format!("child tunics: event {i} is not the age question {name}, the game files differ")));
    }
    let Kind::Switch { cases, .. } = &mut f.events[i].kind else {
        return Err(E::Format("child tunics: the age question is not a switch"));
    };
    let adult: u16 = cases.iter().find(|c| c.val != YES).map(|c| c.ev).ok_or(E::Format("child tunics: the age question has no adult answer"))?;
    let mut n: bool = false;
    for c in cases.iter_mut().filter(|c| c.ev != adult) {
        c.ev = adult;
        n = true;
    }
    Ok(n)
}

/// The shelf actors that sell Bombs. None names another pouch actor, so Shop_SelectItemName holds
/// these names, like the game's own captions for them ("Bomb bag required for purchase").
pub const BOMB_SHELVES: [&str; 4] = ["Shop_BombBundle_01", "Shop_BombBundle_02", "Shop_BombBundle_03", "Shop_BombBundle_04"];
/// The Bombchu shelves every shop sells from, which ask for the Bombchu Bag (crate::bombchu_bag).
pub const CHU_SHELVES: [&str; 8] = [
    "Shop_BombchuBundle_01",
    "Shop_BombchuBundle_02",
    "Shop_BombchuBundle_03",
    "Shop_BombchuBundle_04",
    "Shop_BombchuBundle_05",
    "Shop_BombchuBundle_06",
    "Shop_BombchuBundle_07",
    "Shop_BombchuBundle_08",
];
/// The item category of Bombs and Bombchus.
const BOMBS: u32 = 4;
/// Whether Goron's Ruby is done, which is all [`AVAILABLE`] asks for [`BOMBS`].
const RUBY: &str = "Get_StoneOfFire_IsCompleted_Exp";
const RUBY_ASK: &str = "EventQueryIsGameDataBoolExp";
/// The item category question of a refused selection: each answer says why.
pub const REFUSED: (usize, &str) = (285, "Event328");
const TALK: &str = "EventTalk";
const MESSAGE: &str = "MessageId";

/// The shop sells Bombs only to a player with a Bomb Bag, as it asks for the Quiver and the Bullet
/// Bag. The game has no such question, since its Dodongo's Cavern needs the bag; without one the
/// purchase set up a usable Bomb slot. Bombchus share the category and ask for the Bombchu Bag the
/// same way, as Bombchus bought without it would count as owning it. The
/// game's refusal says the Gorons cannot get into the cavern, so once the Ruby is done it says
/// [`crate::shelf::text::NO_BAG`] instead. Idempotent. Returns whether it changed the flow.
pub fn bomb_bag(f: &mut Flow, bag: crate::bombchu_bag::Bag) -> Res<bool> {
    let bad = |what: &str| E::Msg(format!("bomb bag: {what}, the game files differ"));
    let answer = |f: &Flow, (i, name): (usize, &str)| -> Res<u16> {
        sort_switch_kind(f, i, name).and_then(|k| case_of(k, BOMBS)).ok_or_else(|| bad(&format!("event {i} is not the item category question {name}")))
    };
    let (pick, why): (u16, u16) = (answer(f, AVAILABLE)?, answer(f, REFUSED)?);
    let line = |k: &Kind| matches!(k.params().and_then(|c| c.get(MESSAGE)), Some(Val::Str(s)) if s.ends_with(&format!(":{}", crate::shelf::text::NO_BAG)));
    if f.events.iter().any(|e| line(&e.kind)) {
        return Ok(false);
    }
    let ruby: Kind = match f.events.get(usize::from(pick)).map(|e| &e.kind) {
        Some(k @ Kind::Switch { actor, query, .. })
            if f.actors.get(usize::from(*actor)).is_some_and(|a| a.name == DATA && a.queries.get(usize::from(*query)).is_some_and(|q| q == RUBY_ASK))
                && k.params().and_then(|c| c.get("GameDataName")) == Some(&Val::Str(RUBY.to_string())) =>
        {
            k.clone()
        }
        _ => return Err(bad("the shop does not ask for Goron's Ruby before it sells Bombs")),
    };
    let refuse: u16 = case_of(&ruby, 1).ok_or_else(|| bad("the Goron's Ruby question has no refusal"))?;
    let mut say: Kind = match f.events.get(usize::from(why)).map(|e| &e.kind) {
        Some(k @ Kind::Action { actor, act, .. }) if action_name(f, *actor, *act) == Some((STARTER, TALK)) => k.clone(),
        _ => return Err(bad("the refusal of Bombs is not a line of the keeper")),
    };
    match say.params_mut().and_then(|c| c.items.iter_mut().find(|(k, _)| k == MESSAGE)) {
        Some((_, Val::Str(s))) if s.contains(':') => {
            let file: String = s.split(':').next().unwrap_or("").to_string();
            *s = format!("{file}:{}", crate::shelf::text::NO_BAG);
        }
        _ => return Err(bad("the refusal of Bombs names no message")),
    }
    let bags: &[&str] = crate::progressive::bags_of("Item_Bomb", bag).ok_or(E::Format("bomb bag: Bombs need no bag"))?;
    let mut ask: u16 = refuse;
    for b in bags.iter().rev() {
        ask = owned(f, b, pick, ask)?;
    }
    let mut head: u16 = pick;
    for s in BOMB_SHELVES.iter().rev() {
        head = is_name(f, s, ask, head)?;
    }
    let chu_bags: &[&str] = crate::progressive::bags_of(crate::bombchu_bag::BUNDLE, bag).ok_or(E::Format("bomb bag: Bombchus need no bag"))?;
    let mut ask_chu: u16 = refuse;
    for b in chu_bags.iter().rev() {
        ask_chu = owned(f, b, pick, ask_chu)?;
    }
    for s in CHU_SHELVES.iter().rev() {
        head = is_name(f, s, ask_chu, head)?;
    }
    let say: u16 = push(f, say)?;
    let mut which: Kind = ruby;
    if let Kind::Switch { cases, .. } = &mut which {
        *cases = vec![Case { val: YES, ev: say }, Case { val: 1, ev: why }];
    }
    let which: u16 = push(f, which)?;
    for ((i, _), to) in [(AVAILABLE, head), (REFUSED, which)] {
        if let Kind::Switch { cases, .. } = &mut f.events[i].kind {
            cases.iter_mut().filter(|c| c.val == BOMBS).for_each(|c| c.ev = to);
        }
    }
    // A deal shelf is known to the shop by the item it sells, which sorts as an ordinary item and
    // meets none of the questions above. Those names are asked in front of the category question:
    // with the bag the selection goes on as before, without it the keeper says the bag line.
    let sel: u16 = idx16(AVAILABLE.0)?;
    let n: usize = f.events.len();
    let mut deal: u16 = sel;
    let sets: Vec<&[&str]> = if chu_bags == bags { vec![bags] } else { vec![chu_bags, bags] };
    for bs in sets {
        let mut has: u16 = say;
        for b in bs.iter().rev() {
            has = owned(f, b, sel, has)?;
        }
        for a in crate::progressive::ammo_of(bs, bag).iter().rev() {
            deal = is_name(f, a, has, deal)?;
        }
    }
    front(f, n, sel, deal)?;
    Ok(true)
}

fn case_of(k: &Kind, val: u32) -> Option<u16> {
    match k {
        Kind::Switch { cases, .. } => cases.iter().find(|c| c.val == val).map(|c| c.ev),
        _ => None,
    }
}

/// The selection check (main of entry [`AVAILABLE_ENTRY`]): its bottle answer asks for an empty
/// bottle, as the purchase question [`CHECK`] then pours the goods into one.
pub const AVAILABLE: (usize, &str) = (284, "Event318");
pub const AVAILABLE_ENTRY: &str = "SelectItem_CheckAvailable";
/// The answer of the item category question for an ordinary item.
const PLAIN: u32 = 0;
const BOOL: &str = "EventQueryIsGameDataBool";
const INDEX: &str = "Shop_SelectItemIndex";
/// The flag each shop's keepers set while they talk (their flow's Root_Buy GameDataName), one per
/// shop: the keepers of both ages share it, as they share the shelves.
pub const TALKING: [(&str, &str); 8] = [
    ("KF Shop", "KokiriForest_Shop_Talking"),
    ("Market Bazaar", "Market_Hylia_018_Shop_Talking"),
    ("Kak Bazaar", "KakarikoVillage_Hylia_018_Shop_Talking"),
    ("Market Potion Shop", "Market_Hylia_020_Shop_Talking"),
    ("Kak Potion Shop", "KakarikoVillage_Hylia_020_Shop_Talking"),
    ("Market Bombchu Shop", "Market_Hylia_021_Shop_Talking"),
    ("GC Shop", "GoronCity_Shop_Talking"),
    ("ZD Shop", "ZoraDomain_Shop_Talking"),
];

/// A shelf deal that sells a bottle item: its pouch identity, its slot and its shop's talk flag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bottle {
    pub who: String,
    pub slot: usize,
    pub talking: &'static str,
}

/// Whether a pouch identity is a bottle item. Every one (Item_Bottle and the Item_Bottle_* that
/// inherit its pouch) has SpecialDeal Bottle, which the shop sorts as bottle goods.
pub fn is_bottle(who: &str) -> bool {
    who == "Item_Bottle" || who.starts_with("Item_Bottle_")
}

/// The bottle deals of the seed's shelves: `who` names the pouch identity of a deal shelf actor.
pub fn bottles(jobs: &[Job], who: &dyn Fn(&str) -> Option<String>) -> Res<Vec<Bottle>> {
    let mut out: Vec<Bottle> = Vec::new();
    for j in jobs.iter().filter(|j| matches!(j.what, What::Deal { .. })) {
        let Some(w) = who(&j.shelf_actor()).filter(|w| is_bottle(w)) else {
            continue;
        };
        let talking: &'static str = TALKING.iter().find(|t| t.0 == j.shop).map(|t| t.1).ok_or_else(|| E::Msg(format!("bottle deals: {} has no talk flag", j.shop)))?;
        let b: Bottle = Bottle { who: w, slot: j.slot, talking };
        if !out.contains(&b) {
            out.push(b);
        }
    }
    Ok(out)
}

/// Event `i`, when it is the item category question `name`.
fn sort_switch_kind<'a>(f: &'a Flow, i: usize, name: &str) -> Option<&'a Kind> {
    let e: &Event = f.events.get(i)?;
    match &e.kind {
        k @ Kind::Switch { actor, query, .. } if e.name == name && f.actors.get(*actor as usize).is_some_and(|a| a.name == STARTER && a.queries.get(*query as usize).is_some_and(|q| q == SORT)) => Some(k),
        _ => None,
    }
}

fn sort_switch(f: &Flow, i: usize, name: &str) -> Res<u16> {
    let k: &Kind = sort_switch_kind(f, i, name).ok_or_else(|| E::Msg(format!("bottle deals: event {i} is not the item category question {name}, the game files differ")))?;
    case_of(k, PLAIN).ok_or_else(|| E::Msg(format!("bottle deals: {name} has no answer for an ordinary item")))
}

/// "Is the selected slot `slot`?": the int question answers 1 for equal.
fn is_slot(f: &mut Flow, slot: usize, hit: u16, miss: u16) -> Res<u16> {
    let (a, q): (u16, u16) = query(f, DATA, COUNT)?;
    let v: i32 = i32::try_from(slot).map_err(|_| E::Format("bottle deals: slot out of range"))?;
    let c: Cont = cont(&[("GameDataName", Val::Str(INDEX.to_string())), ("Index", Val::Int(-1)), ("Value", Val::Int(v))]);
    push(f, Kind::Switch { actor: a, query: q, cases: vec![Case { val: 0, ev: miss }, Case { val: 1, ev: hit }, Case { val: 2, ev: miss }], params: Some(c) })
}

/// "Is flag `name` set?": a bool question answers 0 for true.
pub(super) fn is_set(f: &mut Flow, name: &str, hit: u16, miss: u16) -> Res<u16> {
    let (a, q): (u16, u16) = query(f, DATA, BOOL)?;
    let c: Cont = cont(&[("GameDataName", Val::Str(name.to_string())), ("Index", Val::Int(-1))]);
    push(f, Kind::Switch { actor: a, query: q, cases: vec![Case { val: 0, ev: hit }, Case { val: 1, ev: miss }], params: Some(c) })
}

/// Lets each bottle deal of `bs` sell like any other item: in front of the selection check
/// [`AVAILABLE`] and the purchase question [`CHECK`], the deal's item in Shop_SelectItemName, its
/// slot in Shop_SelectItemIndex and its shop's talk flag go where an ordinary item does, so it
/// needs no empty bottle and is added as a new bottle. Bottle goods of the same content on any
/// other shelf keep the bottle path. Every call adds its questions in front of whatever leads to
/// the two events, so a later pass can add more deals. Returns how many deals it added.
pub fn bottle_deals(f: &mut Flow, bs: &[Bottle]) -> Res<usize> {
    if bs.is_empty() {
        return Ok(0);
    }
    if !f.entries.iter().any(|e| e.name == AVAILABLE_ENTRY) {
        return Err(E::Msg(format!("bottle deals: the shop flow has no entry {AVAILABLE_ENTRY}, the game files differ")));
    }
    let n: usize = f.events.len();
    for (i, name) in [AVAILABLE, CHECK] {
        let plain: u16 = sort_switch(f, i, name)?;
        let to: u16 = idx16(i)?;
        let mut head: u16 = to;
        for b in bs.iter().rev() {
            let talk: u16 = is_set(f, b.talking, plain, head)?;
            let slot: u16 = is_slot(f, b.slot, talk, head)?;
            head = is_name(f, &b.who, slot, head)?;
        }
        front(f, n, to, head)?;
    }
    Ok(bs.len())
}

fn front(f: &mut Flow, n: usize, to: u16, head: u16) -> Res<()> {
    let mut moved: usize = 0;
    for ev in f.events.iter_mut().take(n) {
        moved += retarget(&mut ev.kind, to, head);
    }
    for en in f.entries.iter_mut().filter(|x| x.main == to) {
        en.main = head;
        moved += 1;
    }
    if moved == 0 {
        return Err(E::Msg(format!("nothing in the shop flow leads to event {to}, the game files differ")));
    }
    Ok(())
}

fn asked(f: &Flow, i: u16, who: &str, what: &str) -> Res<(Kind, u16)> {
    match f.events.get(usize::from(i)).map(|e| &e.kind) {
        Some(k @ Kind::Switch { actor, query, cases, .. }) if f.actors.get(usize::from(*actor)).is_some_and(|a| a.name == who && a.queries.get(usize::from(*query)).is_some_and(|q| q == what)) => {
            let yes: u16 = cases.iter().find(|c| c.val == YES).map(|c| c.ev).ok_or_else(|| E::Msg(format!("tier sales: event {i} has no answer {YES}")))?;
            Ok((k.clone(), yes))
        }
        _ => Err(E::Msg(format!("tier sales: event {i} does not ask {what}, the game files differ"))),
    }
}

/// Goes to `open` while a shelf of `s` is unsold and the player lacks one of its tiers, else to
/// `closed`.
fn on_sale(f: &mut Flow, s: &Sold, open: u16, closed: u16) -> Res<u16> {
    let o: &[&str] = owners(s.family)?;
    let top: &str = o.last().copied().ok_or(E::Format("tier sales: a family has no tier"))?;
    let mut gives: Vec<u16> = vec![open; o.len() - 1];
    gives.push(owned(f, top, closed, open)?);
    let (a, q): (u16, u16) = query(f, DATA, OWNS)?;
    let root: Kind = crate::progressive::chain(f, a, q, s.family, o, &gives)?;
    let lacks: u16 = push(f, root)?;
    sold_gate(f, &s.shelves, closed, lacks)
}

/// Where a No to the purchase question goes: the call that opens the shelves again.
fn declined(f: &Flow) -> Res<u16> {
    let (i, name): (usize, &str) = CHOICE;
    let differs = || E::Msg(format!("tier sales: event {i} is not the purchase choice {name}, the game files differ"));
    let no: u16 = match f.events.get(i) {
        Some(Event { name: n, kind: Kind::Switch { actor, query, cases, .. } })
            if n == name && f.actors.get(usize::from(*actor)).is_some_and(|a| a.name == SYSTEM && a.queries.get(usize::from(*query)).is_some_and(|q| q == TALK_CHOICE)) =>
        {
            cases.iter().find(|c| c.val != YES).map(|c| c.ev).ok_or_else(differs)?
        }
        _ => return Err(differs()),
    };
    match f.events.get(usize::from(no)).map(|e| &e.kind) {
        Some(Kind::Sub { flow, entry, .. }) if flow.is_empty() && entry == RETURN => Ok(no),
        _ => Err(differs()),
    }
}

/// Sends the answer of the pouch room question [`ROOM`] that leads to the error event back to the
/// shelves instead. Every entry that reaches [`ROOM`] preloads that call, for a No.
fn no_dead_end(f: &mut Flow) -> Res<()> {
    let back: u16 = declined(f)?;
    let room: u16 = idx16(ROOM.0)?;
    if f.entries.iter().any(|e| reach(f, e.main).contains(&room) && !e.subs.contains(&back)) {
        return Err(E::Format("tier sales: a shop entry that asks for pouch room cannot go back to the shelves, the game files differ"));
    }
    let is_error = |t: u16| matches!(f.events.get(usize::from(t)).map(|e| &e.kind), Some(Kind::Action { actor, act, .. }) if action_name(f, *actor, *act) == Some((SYSTEM, ERROR)));
    let Some(Kind::Switch { cases, .. }) = f.events.get(ROOM.0).map(|e| &e.kind) else {
        return Err(E::Format("tier sales: the pouch room question is not a question, the game files differ"));
    };
    let bad: Vec<u32> = cases.iter().filter(|c| is_error(c.ev)).map(|c| c.val).collect();
    if bad.is_empty() && cases.iter().all(|c| c.ev != back) {
        return Err(E::Format("tier sales: no answer of the pouch room question is an error, the game files differ"));
    }
    if let Kind::Switch { cases, .. } = &mut f.events[ROOM.0].kind {
        cases.iter_mut().filter(|c| bad.contains(&c.val)).for_each(|c| c.ev = back);
    }
    Ok(())
}

/// Sells the next tier of a family to a player who owns the first one: the pouch room questions
/// of the selection ([`AVAILABLE`]) and of the purchase ([`ROOM`], about the
/// tier [`PICK`] named) pass while there is a tier the player lacks. Both ask the same, whichever
/// tier is named, so a shelf that can be picked can be bought. The selection still asks the price.
/// A full pouch at the purchase goes back to the shelves. Returns how many families it covers.
pub fn tier_sales(f: &mut Flow, sold: &[Sold]) -> Res<usize> {
    if sold.is_empty() {
        return Ok(0);
    }
    distinct(sold)?;
    if !f.entries.iter().any(|e| e.name == AVAILABLE_ENTRY) {
        return Err(E::Msg(format!("tier sales: the shop flow has no entry {AVAILABLE_ENTRY}, the game files differ")));
    }
    let n: usize = f.events.len();
    let (pick, room): (u16, u16) = (idx16(AVAILABLE.0)?, idx16(ROOM.0)?);
    if sort_switch(f, CHECK.0, CHECK.1)? != room || f.events.get(ROOM.0).is_none_or(|e| e.name != ROOM.1) {
        return Err(E::Format("tier sales: the purchase question does not lead to the pouch room question, the game files differ"));
    }
    let (_, go): (Kind, u16) = asked(f, room, POUCH, FITS)?;
    let priced: u16 = sort_switch(f, AVAILABLE.0, AVAILABLE.1)?;
    let (mut price, fits): (Kind, u16) = asked(f, priced, STARTER, PRICE)?;
    let (_, ok): (Kind, u16) = asked(f, fits, POUCH, FITS)?;
    no_dead_end(f)?;
    if let Kind::Switch { cases, .. } = &mut price {
        cases.iter_mut().filter(|c| c.val == YES).for_each(|c| c.ev = ok);
    }
    let pay: u16 = push(f, price)?;
    let (mut at_pick, mut at_room): (u16, u16) = (pick, room);
    for s in sold.iter().rev() {
        let o: &[&str] = owners(s.family)?;
        let picks: u16 = on_sale(f, s, pay, pick)?;
        let buys: u16 = on_sale(f, s, go, room)?;
        for x in o.iter().rev() {
            at_pick = is_name(f, x, picks, at_pick)?;
            at_room = is_name(f, x, buys, at_room)?;
        }
    }
    front(f, n, pick, at_pick)?;
    front(f, n, room, at_room)?;
    Ok(sold.len())
}

/// Edits the shop flow: the tier entries when `sold` names families, and with `tunics` a child
/// may buy a tunic anywhere ([`child_tunics`]), and the sold sync when `shared` names slots.
/// [`edit_with`] also takes the dungeon item credits and the bottle deals ([`bottle_deals`]).
pub fn edit(raw: &[u8], sold: &[Sold], shared: &[Vec<String>], tunics: bool) -> Res<Vec<u8>> {
    edit_with(raw, sold, shared, &[], &[], tunics)
}

pub fn edit_with(raw: &[u8], sold: &[Sold], shared: &[Vec<String>], credits: &[Credit], bottles: &[Bottle], tunics: bool) -> Res<Vec<u8>> {
    let orig: Bf = Bf::parse(raw)?;
    let mut bf: Bf = orig.clone();
    let f: &mut Flow = bf.flows.first_mut().ok_or(E::Format("shelf tiers: the shop flow file holds no flow"))?;
    if tunics {
        child_tunics(f)?;
        let a: &Flow = orig.flows.first().ok_or(E::Format("shelf tiers: the shop flow file holds no flow"))?;
        let changed: Vec<usize> = (0..a.events.len().max(f.events.len())).filter(|&i| a.events.get(i) != f.events.get(i)).collect();
        if a.entries != f.entries || a.actors != f.actors || changed.iter().any(|&i| i != AGE.0) {
            return Err(E::Msg(format!("child tunics: the shop flow changed in more than the age question: events {changed:?}")));
        }
    }
    bottle_deals(f, bottles)?;
    tier_sales(f, sold)?;
    crate::shelf::owned::lines(f)?;
    if !sold.is_empty() || !shared.is_empty() || !credits.is_empty() {
        let before: Flow = f.clone();
        apply_with(f, sold, shared, credits)?;
        if let Some(m) = audit(&before, f).first() {
            return Err(E::Msg(format!("shelf tiers: the edited shop flow fails its audit, {m}")));
        }
    }
    let out: Vec<u8> = bf.write_checked()?;
    Ok(out)
}

/// The tier each owned-tier answer leads [`PICK`] to name, and whether a shelf sells, walked on
/// the edited flow: `owned` tells which tier owners the player has, `sold` the counter values.
pub fn run_pick(f: &Flow, name: &str, owned: &dyn Fn(&str) -> bool, sold: &dyn Fn(&str) -> i32) -> Res<String> {
    let e: &Entry = f.entries.iter().find(|e| e.name == PICK).ok_or_else(|| E::Msg(format!("the shop flow has no {PICK}")))?;
    let mut at: u16 = e.main;
    let mut cur: String = name.to_string();
    for _ in 0..4096 {
        if at == NONE {
            return Ok(cur);
        }
        let ev: &Event = f.events.get(at as usize).ok_or_else(|| E::Msg(format!("{PICK} leads to event {at} outside the flow")))?;
        at = match &ev.kind {
            Kind::Switch { actor, query, cases, params } => {
                let q: &str = f.actors.get(*actor as usize).and_then(|a| a.queries.get(*query as usize)).map(|s| s.as_str()).unwrap_or("");
                let p = |k: &str| params.as_ref().and_then(|c| c.get(k)).cloned();
                let val: u32 = match q {
                    ASK => u32::from(p("Value") != Some(Val::Str(cur.clone()))),
                    OWNS => match p("ActorName") {
                        Some(Val::Str(a)) => u32::from(!owned(&a)),
                        _ => return Err(E::Msg(format!("{} asks about no actor", ev.name))),
                    },
                    COUNT => match (p("GameDataName"), p("Value")) {
                        (Some(Val::Str(g)), Some(Val::Int(v))) => match sold(&g).cmp(&v) {
                            std::cmp::Ordering::Less => 0,
                            std::cmp::Ordering::Equal => 1,
                            std::cmp::Ordering::Greater => 2,
                        },
                        _ => return Err(E::Msg(format!("{} counts nothing", ev.name))),
                    },
                    _ => return Err(E::Msg(format!("{} asks {q}", ev.name))),
                };
                cases.iter().find(|c| c.val == val).map(|c| c.ev).unwrap_or(NONE)
            }
            Kind::Action { next, params, .. } => {
                if let Some(Val::Str(v)) = params.as_ref().and_then(|c| c.get("Value")) {
                    cur = v.clone();
                }
                *next
            }
            _ => return Err(E::Msg(format!("{PICK} reaches {}, which is neither a question nor an action", ev.name))),
        };
    }
    Err(E::Format("the tier entry does not end"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::romfs::Romfs;

    fn real() -> Option<Romfs> {
        let p = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Romfs::open(&p).ok()
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn job(f: &'static str, item: &str, counters: &[&str]) -> Job {
        Job {
            label: "x".into(),
            shop: "KF Shop".into(),
            slot: 0,
            keepers: Vec::new(),
            bancs: Vec::new(),
            counters: counters.iter().map(|s| s.to_string()).collect(),
            what: What::Deal { item: item.to_string(), price: 10, model: None },
            tiered: Some(f),
        }
    }

    #[test]
    fn the_plan_counts_the_shelves_and_their_counters_per_family() {
        let mut plain: Job = job("Hookshot", "Item_Hookshot", &["C.0"]);
        plain.tiered = None;
        let js: Vec<Job> = vec![job("Strength", "Item_Gauntlet_Goron", &["A.1", "B.1"]), job("Strength", "Item_Gauntlet_Goron", &["A.2"]), plain];
        assert_eq!(plan(&js), vec![Sold { family: "Strength", shelves: vec![vec!["A.1".into(), "B.1".into()], vec!["A.2".into()]] }]);
    }

    #[test]
    fn the_shop_sells_the_next_tier_once_per_shelf_and_adds_it_after_the_grant() {
        let Some(mut rf) = real() else { return };
        let raw: Vec<u8> = rf.read_zs(FLOW).unwrap();
        let sold: Vec<Sold> = vec![
            Sold { family: "Hookshot", shelves: vec![vec!["H.0".into()]] },
            Sold { family: "Strength", shelves: vec![vec!["S.0".into(), "T.0".into()], vec!["S.1".into()]] },
        ];
        let out: Vec<u8> = edit(&raw, &sold, &[], false).unwrap();
        let b: Bf = Bf::parse(&out).unwrap();
        let f: &Flow = &b.flows[0];
        let none = |_: &str| 0;
        let owns = |have: Vec<&'static str>| move |a: &str| have.contains(&a);
        assert_eq!(run_pick(f, "Item_Hookshot", &owns(vec![]), &none).unwrap(), "Item_Hookshot");
        assert_eq!(run_pick(f, "Item_Hookshot", &owns(vec!["Item_Hookshot"]), &none).unwrap(), "Item_Longshot");
        let once = |g: &str| i32::from(g == "H.0");
        assert_eq!(run_pick(f, "Item_Hookshot", &owns(vec!["Item_Hookshot"]), &once).unwrap(), "Item_Hookshot", "a sold shelf names the owned first tier");
        let g = "Armor_Child_Gauntlet_Goron";
        assert_eq!(run_pick(f, g, &owns(vec![g]), &|c: &str| i32::from(c == "S.1")).unwrap(), "Armor_Adult_Gauntlet_Silver");
        assert_eq!(run_pick(f, g, &owns(vec![g]), &|c: &str| i32::from(c != "S.1")).unwrap(), "Armor_Adult_Gauntlet_Silver", "every keeper's counter of one shelf is one sale");
        for k in ["S.0", "T.0"] {
            assert_eq!(run_pick(f, g, &owns(vec![g, "Armor_Adult_Gauntlet_Silver"]), &|c: &str| i32::from(c == k || c == "S.1")).unwrap(), g, "{k}: both shelves are sold");
        }
        assert_eq!(run_pick(f, "Item_Boomerang", &owns(vec![]), &none).unwrap(), "Item_Boomerang");
        for (g, _, next) in GRANTS {
            let Kind::Action { next: w, .. } = &f.events[g].kind else { panic!() };
            let Kind::Action { next: s, actor, act, .. } = &f.events[*w as usize].kind else { panic!("the grant {g} is not followed by a wait") };
            assert_eq!(action_name(f, *actor, *act), Some((WAITER, WAIT)));
            assert!(matches!(&f.events[*s as usize].kind, Kind::Sub { next: n, entry, .. } if *n == next && entry == GIVE));
        }
        let n: usize = Bf::parse(&raw).unwrap().flows[0].events.len();
        let into: Vec<usize> = (0..n).filter(|&i| f.events[i].kind.nexts().contains(&(CHECK.0 as u16))).collect();
        assert!(into.iter().all(|&i| matches!(&f.events[i].kind, Kind::Sub { entry, .. } if entry == PICK)), "{into:?}");
        assert!(edit(&out, &sold, &[], false).is_err());
    }

    struct Buyer<'a> {
        name: &'a str,
        has: &'a [&'a str],
        sold: &'a [&'a str],
        poor: bool,
    }

    /// Where the question `at` sends the buyer.
    fn answer(f: &Flow, at: u16, b: &Buyer) -> u16 {
        let Kind::Switch { actor, query, cases, params } = &f.events[at as usize].kind else { panic!("{at} is not a question") };
        let p = |k: &str| match params.as_ref().and_then(|c| c.get(k)) {
            Some(Val::Str(v)) => v.clone(),
            _ => String::new(),
        };
        let ans: u32 = match f.actors[*actor as usize].queries[*query as usize].as_str() {
            ASK if p("GameDataName") == NAME => u32::from(p("Value") != b.name),
            OWNS => u32::from(!b.has.contains(&p("ActorName").as_str())),
            COUNT => if b.sold.contains(&p("GameDataName").as_str()) { 2 } else { 1 },
            PRICE => u32::from(b.poor),
            SORT => PLAIN,
            FITS => if b.has.contains(&b.name) { 2 } else { 0 },
            q => panic!("{at} asks {q}"),
        };
        cases.iter().find(|c| c.val == ans).unwrap().ev
    }

    fn walk_sale(f: &Flow, from: u16, b: &Buyer, stop: &[u16]) -> u16 {
        let mut at: u16 = from;
        for _ in 0..4096 {
            if !matches!(&f.events[at as usize].kind, Kind::Switch { .. }) || stop.contains(&at) {
                return at;
            }
            at = answer(f, at, b);
        }
        panic!("the questions do not end");
    }

    /// Walks a purchase from `from` the way the game runs it: a game data write is queued and is
    /// read only after a wait. A name in `owned` makes the pouch answer full. Returns the event in
    /// `stop` it reaches (or the first event past the questions and the hook) and the name the
    /// shop then reads.
    fn walk_buy(f: &Flow, from: u16, b: &Buyer, stop: &[u16]) -> (u16, String) {
        let mut name: String = b.name.to_string();
        let mut queued: Option<String> = None;
        let mut back: Vec<u16> = Vec::new();
        let mut at: u16 = from;
        for _ in 0..4096 {
            if at == NONE {
                let Some(to) = back.pop() else { return (NONE, name) };
                at = to;
                continue;
            }
            if stop.contains(&at) {
                return (at, name);
            }
            match &f.events[at as usize].kind {
                Kind::Switch { .. } => at = answer(f, at, &Buyer { name: &name, has: b.has, sold: b.sold, poor: b.poor }),
                Kind::Sub { flow, entry, next, .. } if flow.is_empty() && entry == PICK => {
                    back.push(*next);
                    at = f.entries.iter().find(|e| e.name == PICK).unwrap().main;
                }
                Kind::Action { next, actor, act, params } => match action_name(f, *actor, *act) {
                    Some((DATA, SET)) => {
                        let p = |k: &str| params.as_ref().and_then(|c| c.get(k)).cloned();
                        assert_eq!(p("GameDataName"), Some(Val::Str(NAME.to_string())));
                        let Some(Val::Str(v)) = p("Value") else { panic!("{at} writes no name") };
                        queued = Some(v);
                        at = *next;
                    }
                    Some((WAITER, WAIT)) => {
                        name = queued.take().unwrap_or(name);
                        at = *next;
                    }
                    _ => return (at, name),
                },
                _ => return (at, name),
            }
        }
        panic!("the purchase does not end");
    }

    #[test]
    fn a_purchase_reads_the_tier_the_hook_named_and_never_ends_on_the_error_event() {
        let Some(mut rf) = real() else { return };
        let raw: Vec<u8> = rf.read_zs(FLOW).unwrap();
        let a: Flow = Bf::parse(&raw).unwrap().flows[0].clone();
        let is_error = |f: &Flow, t: u16| matches!(&f.events[t as usize].kind, Kind::Action { actor, act, .. } if action_name(f, *actor, *act) == Some((SYSTEM, ERROR)));
        assert!(is_error(&a, target_of(&a, ROOM.0, 2)), "a full pouch after the purchase question is an error in the game's own flow");
        for sold in two_lists() {
            purchase_reads_the_named_tier(&raw, &a, &sold);
        }
    }

    fn two_lists() -> Vec<Vec<Sold>> {
        let fams: Vec<&'static str> = crate::progressive::FAMILIES.iter().map(|x| x.0).collect();
        [crate::child_wallet::FAMILY, "Wallet"]
            .iter()
            .map(|out| fams.iter().filter(|x| *x != out).map(|x| Sold { family: x, shelves: vec![vec![format!("{x}.A"), format!("{x}.B")], vec![format!("{x}.C")]] }).collect())
            .collect()
    }

    fn purchase_reads_the_named_tier(raw: &[u8], a: &Flow, sold: &[Sold]) {
        let fams: Vec<&'static str> = sold.iter().map(|s| s.family).collect();
        let out: Vec<u8> = edit(raw, sold, &[], true).unwrap();
        let f: Flow = Bf::parse(&out).unwrap().flows[0].clone();
        let (room, goes, back): (u16, u16, u16) = (ROOM.0 as u16, target_of(a, ROOM.0, 0), target_of(a, CHOICE.0, 1));
        let yes: u16 = target_of(&f, CHOICE.0, 0);
        let check: u16 = CHECK.0 as u16;
        for fam in &fams {
            let o: &[&str] = owners(fam).unwrap();
            let [one, two, three]: [String; 3] = ["A", "B", "C"].map(|x| format!("{fam}.{x}"));
            for k in 0..o.len() {
                for s in [&[][..], &[one.as_str()][..]] {
                    let b = Buyer { name: o[0], has: &o[..k], sold: s, poor: false };
                    assert_eq!(walk_buy(&f, yes, &b, &[room, goes]), (goes, o[k].to_string()), "{fam} owning {k} tiers, sold {s:?}");
                    // Even if the shop still read the first tier, the question would let it through.
                    assert_eq!(walk_buy(&f, check, &b, &[room, goes]).0, goes, "{fam} owning {k} tiers with the old name, sold {s:?}");
                }
            }
            for b in [Buyer { name: o[0], has: o, sold: &[], poor: false }, Buyer { name: o[0], has: &o[..1], sold: &[&two, &three], poor: false }] {
                assert_eq!(walk_buy(&f, yes, &b, &[room, goes]).0, room, "{fam}: nothing is left to sell");
                assert_eq!(walk_buy(&f, yes, &b, &[goes, back]).0, back, "{fam}: a full pouch goes back to the shelves");
            }
        }
        let other = Buyer { name: "Item_Boomerang", has: &["Item_Boomerang"], sold: &[], poor: false };
        assert_eq!(walk_buy(&f, yes, &other, &[goes, back]).0, back, "a full pouch of any item goes back to the shelves");
        assert_eq!(walk_buy(&f, yes, &Buyer { has: &[], ..other }, &[goes, back]).0, goes);
        for v in [0, 1] {
            assert_eq!(target_of(&f, ROOM.0, v), target_of(a, ROOM.0, v), "the other answers stay");
        }
        for e in f.entries.iter().filter(|e| e.name != PICK && reach(&f, e.main).contains(&room)) {
            assert!(e.subs.contains(&back), "{} preloads the way back", e.name);
        }
        // Every write of the hook is followed by a wait before anything can read it.
        let main: u16 = f.entries.iter().find(|e| e.name == PICK).unwrap().main;
        for i in reach(&f, main) {
            let Kind::Action { next, actor, act, .. } = &f.events[i as usize].kind else { continue };
            if action_name(&f, *actor, *act) == Some((DATA, SET)) {
                let Kind::Action { next: end, actor, act, .. } = &f.events[*next as usize].kind else { panic!("the write {i} is not followed by a wait") };
                assert_eq!((action_name(&f, *actor, *act), *end), (Some((WAITER, WAIT)), NONE));
            }
        }
    }

    fn child_wallet_base(rf: &mut Romfs) -> std::path::PathBuf {
        let b: std::path::PathBuf = std::env::temp_dir().join("ocw-shelf");
        let _ = std::fs::remove_dir_all(&b);
        std::fs::create_dir_all(&b).unwrap();
        let mut outs: Vec<crate::staging::Out> = Vec::new();
        crate::child_wallet::look::stage(rf, &b, &mut outs).unwrap();
        let path: String = crate::pickup_pack::pack_of(crate::child_wallet::TIERS[0]);
        let o: &crate::staging::Out = outs.iter().find(|o| o.path == path).unwrap();
        let f: std::path::PathBuf = path.split('/').fold(b.clone(), |a, x| a.join(x));
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, &o.z).unwrap();
        b
    }

    #[test]
    fn a_shelf_sells_the_next_tier_of_every_family_to_a_player_who_owns_the_first() {
        let Some(mut rf) = real() else { return };
        let raw: Vec<u8> = rf.read_zs(FLOW).unwrap();
        let a: Flow = Bf::parse(&raw).unwrap().flows[0].clone();
        let t = crate::shops::data::table().unwrap();
        let fams: Vec<&'static str> = crate::progressive::FAMILIES.iter().map(|x| x.0).collect();
        assert!(fams.iter().all(|x| t.upgrades.iter().any(|u| u == x)) && fams.len() == t.upgrades.len(), "every upgrade a shelf sells is covered");
        let lists: Vec<Vec<Sold>> = two_lists();
        let held: BS<&str> = lists.iter().flatten().map(|s| s.family).collect();
        assert_eq!(held, t.upgrades.iter().map(|u| u.as_str()).collect::<BS<&str>>(), "the two edits cover every upgrade");
        for l in &lists {
            let names: Vec<&str> = l.iter().map(|s| s.family).collect();
            assert!(!(names.contains(&"Wallet") && names.contains(&crate::child_wallet::FAMILY)), "{names:?}");
        }
        let base: std::path::PathBuf = child_wallet_base(&mut rf);
        for fam in &fams {
            let (tier, o): (&[&str], &[&str]) = (tiers(fam).unwrap(), owners(fam).unwrap());
            for (j, x) in tier.iter().enumerate() {
                let d: Option<String> = crate::shops::jobs::donor(t, x);
                let b: Option<&std::path::PathBuf> = (*x == crate::child_wallet::TIERS[0]).then_some(&base);
                let sh = crate::shelf::actor::make(&mut rf, b, x, d.as_deref(), &crate::shelf::shelf_name(x, 10), 10).unwrap();
                assert_eq!(sh.who, o[j], "{fam}: the shop names the shelf of tier {j} by the tier the hook asks about");
            }
        }
        let main = |f: &Flow| f.entries.iter().find(|e| e.name == AVAILABLE_ENTRY).unwrap().main;
        let (check, room): (u16, u16) = (CHECK.0 as u16, ROOM.0 as u16);
        let free = Buyer { name: "Item_Boomerang", has: &[], sold: &[], poor: false };
        let sells: u16 = walk_sale(&a, main(&a), &free, &[]);
        let full: u16 = walk_sale(&a, main(&a), &Buyer { has: &["Item_Boomerang"], ..free }, &[]);
        let dear: u16 = walk_sale(&a, main(&a), &Buyer { poor: true, ..free }, &[]);
        let goes: u16 = target_of(&a, ROOM.0, 0);
        assert!(sells != full && sells != dear && full != dear);
        for sold in &lists {
            let f: Flow = Bf::parse(&edit(&raw, sold, &[], true).unwrap()).unwrap().flows[0].clone();
            for s in sold {
                let fam: &str = s.family;
                let o: &[&str] = owners(fam).unwrap();
                let (one, all): (Vec<String>, Vec<String>) = (vec![format!("{fam}.A"), format!("{fam}.B")], vec![format!("{fam}.B"), format!("{fam}.C")]);
                let (one, all): (Vec<&str>, Vec<&str>) = (one.iter().map(|x| x.as_str()).collect(), all.iter().map(|x| x.as_str()).collect());
                for j in 0..o.len() {
                    for k in 0..o.len() {
                        for s in [&[][..], &one[..]] {
                            let b = Buyer { name: o[j], has: &o[..k], sold: s, poor: false };
                            assert_eq!(walk_sale(&f, main(&f), &b, &[]), sells, "{fam} shelf {j}, owning {k} tiers, sold {s:?}");
                            assert_eq!(walk_sale(&f, main(&f), &Buyer { poor: true, ..b }, &[]), dear, "{fam} shelf {j}, owning {k} tiers without the rupees");
                            let next: String = run_pick(&f, o[j], &|x: &str| o[..k].contains(&x), &|c: &str| i32::from(s.contains(&c))).unwrap();
                            assert_eq!(next, o[k], "{fam} shelf {j}, owning {k} tiers, sold {s:?}");
                            assert_eq!(walk_sale(&f, check, &Buyer { name: &next, ..b }, &[room, goes]), goes, "{fam} shelf {j} buying {next}");
                        }
                        let kept: String = run_pick(&f, o[j], &|x: &str| o[..k].contains(&x), &|c: &str| i32::from(all.contains(&c))).unwrap();
                        assert_eq!(kept, o[j], "{fam} shelf {j}, owning {k} tiers, every shelf sold");
                    }
                    let done = Buyer { name: o[j], has: o, sold: &[], poor: false };
                    assert_eq!(walk_sale(&f, main(&f), &done, &[]), full, "{fam} shelf {j}: the top tier is owned");
                    assert_eq!(walk_sale(&f, main(&f), &Buyer { has: &o[..=j], sold: &all, ..done }, &[]), full, "{fam} shelf {j}: every shelf sold");
                    assert_eq!(walk_sale(&f, check, &done, &[room, goes]), room, "{fam} shelf {j}: an owned tier asks the pouch");
                }
            }
            let owned = Buyer { has: &["Item_Boomerang"], ..free };
            let poor = Buyer { poor: true, ..free };
            for b in [&free, &owned, &poor] {
                assert_eq!(walk_sale(&f, main(&f), b, &[]), walk_sale(&a, main(&a), b, &[]), "Item_Boomerang has {:?} poor {}", b.has, b.poor);
                assert_eq!(walk_sale(&f, check, b, &[room, goes]), walk_sale(&a, check, b, &[room, goes]), "Item_Boomerang has {:?} poor {}", b.has, b.poor);
            }
            assert_eq!(run_pick(&f, "Item_Boomerang", &|_: &str| true, &|_: &str| 0).unwrap(), "Item_Boomerang");
            assert_eq!(f.events.iter().filter(|e| matches!(&e.kind, Kind::Action { actor, act, .. } if action_name(&f, *actor, *act) == Some((STARTER, GRANT)))).count(), GRANTS.len(), "every grant of the shop is hooked");
        }
    }

    #[test]
    fn an_edit_that_sells_both_wallet_families_names_both() {
        let Some(mut rf) = real() else { return };
        let raw: Vec<u8> = rf.read_zs(FLOW).unwrap();
        let sold: Vec<Sold> = ["Wallet", crate::child_wallet::FAMILY].iter().map(|x| Sold { family: x, shelves: vec![vec![format!("{x}.A")]] }).collect();
        let e: String = edit(&raw, &sold, &[], false).err().map(|x| x.to_string()).unwrap_or_default();
        assert!(e.contains(crate::child_wallet::FAMILY) && e.replace(crate::child_wallet::FAMILY, "").contains("Wallet"), "{e}");
    }

    #[test]
    fn an_early_kokiri_sale_is_synced_after_it_is_counted_and_before_the_save() {
        const ADD_SOLD: &str = "EventTriggerAddShopItemSoldNum";
        let Some(mut rf) = real() else { return };
        let raw: Vec<u8> = rf.read_zs(FLOW).unwrap();
        let a: Flow = Bf::parse(&raw).unwrap().flows[0].clone();
        let (at, _, save): (usize, &str, u16) = COUNTED;
        let counts = |f: &Flow, i: u16| f.events.get(i as usize).is_some_and(|e| matches!(&e.kind, Kind::Action { actor, act, .. } if action_name(f, *actor, *act) == Some((STARTER, ADD_SOLD))));
        // The first purchase grants, then the fork after it counts the early Kokiri sale and joins
        // into the wait.
        let after: BS<u16> = reach(&a, GRANTS[1].2);
        let Kind::Fork { join, forks } = &a.events[GRANTS[1].2 as usize].kind else { panic!("the grant does not lead to the fork") };
        assert!(after.contains(&(at as u16)) && a.events[*join as usize].kind.nexts() == vec![at as u16]);
        assert_eq!(forks.iter().filter(|x| reach(&a, **x).iter().any(|i| counts(&a, *i))).count(), 1, "one branch of the fork counts a sale");
        assert_eq!((0..a.events.len()).filter(|&i| a.events[i].kind.nexts().contains(&save)).collect::<Vec<_>>(), vec![at], "nothing else leads to the save");

        let slots: Vec<Vec<String>> = vec![vec!["Child.4".into(), "Short.4".into(), "Adult.4".into()]];
        let f: Flow = Bf::parse(&edit(&raw, &[], &slots, false).unwrap()).unwrap().flows[0].clone();
        let Kind::Action { next: wait, .. } = &f.events[at].kind else { panic!() };
        let Kind::Action { next: sync, actor, act, .. } = &f.events[*wait as usize].kind else { panic!("the count is not followed by a wait") };
        assert_eq!(action_name(&f, *actor, *act), Some((WAITER, WAIT)));
        assert!(matches!(&f.events[*sync as usize].kind, Kind::Sub { next, entry, .. } if *next == save && entry == SYNC));
        let into: Vec<&Entry> = f.entries.iter().filter(|e| reach(&f, e.main).contains(sync)).collect();
        assert!(!into.is_empty() && into.iter().all(|e| e.subs.contains(sync)), "every entry that reaches the sync preloads it");
        // The sync closes the slot for every keeper, whichever of them sold it, and only then.
        let main: u16 = f.entries.iter().find(|e| e.name == SYNC).unwrap().main;
        for sold in [None, Some("Child.4"), Some("Short.4"), Some("Adult.4")] {
            let have: Vec<&str> = sold.into_iter().collect();
            let b = Buyer { name: "", has: &[], sold: &have, poor: false };
            let (mut i, mut set): (u16, Vec<String>) = (main, Vec::new());
            while i != NONE {
                match &f.events[i as usize].kind {
                    Kind::Switch { .. } => i = answer(&f, i, &b),
                    Kind::Action { next, params, .. } => {
                        let Some(Val::Str(n)) = params.as_ref().and_then(|c| c.get("GameDataName")) else { panic!("{i} writes nothing") };
                        assert_eq!(params.as_ref().and_then(|c| c.get("Value")), Some(&Val::Int(1)));
                        set.push(n.clone());
                        i = *next;
                    }
                    _ => panic!("{i} is neither a question nor a write"),
                }
            }
            assert_eq!(set, if sold.is_some() { slots[0].clone() } else { Vec::new() }, "sold {sold:?}");
        }
        // Without shared slots the wait goes on to the save as before.
        let solo: Vec<Sold> = vec![Sold { family: "Hookshot", shelves: vec![vec!["H.0".into()]] }];
        let g: Flow = Bf::parse(&edit(&raw, &solo, &[], false).unwrap()).unwrap().flows[0].clone();
        assert_eq!(g.events[at], a.events[at]);
    }

    #[test]
    fn a_child_may_buy_a_tunic_and_the_edit_runs_twice() {
        let Some(mut rf) = real() else { return };
        let raw: Vec<u8> = rf.read_zs(FLOW).unwrap();
        let a: Bf = Bf::parse(&raw).unwrap();
        let Kind::Switch { cases, .. } = &a.flows[0].events[AGE.0].kind else { panic!() };
        let (child, adult): (u16, u16) = (cases.iter().find(|c| c.val == YES).unwrap().ev, cases.iter().find(|c| c.val != YES).unwrap().ev);
        assert_ne!(child, adult);
        let out: Vec<u8> = edit(&raw, &[], &[], true).unwrap();
        let b: Bf = Bf::parse(&out).unwrap();
        let Kind::Switch { cases, .. } = &b.flows[0].events[AGE.0].kind else { panic!() };
        assert!(cases.iter().all(|c| c.ev == adult), "{cases:?}");
        assert_eq!(edit(&out, &[], &[], true).unwrap(), out, "a seed mod read back is edited again without change");
        let sold: Vec<Sold> = vec![Sold { family: "Hookshot", shelves: vec![vec!["H.0".into()]] }];
        let both: Bf = Bf::parse(&edit(&raw, &sold, &[], true).unwrap()).unwrap();
        assert!(both.flows[0].entries.iter().any(|e| e.name == PICK));
        assert_eq!(both.flows[0].events[AGE.0], b.flows[0].events[AGE.0]);
    }
    /// What the selected shelf looks like to the shop flow: its pouch name, its slot and the talk
    /// flag that is set.
    struct Sel<'a> {
        name: &'a str,
        slot: i32,
        talking: &'a str,
    }

    /// Where the bottle deal questions in front of `from` send the selection `s`.
    fn past_deals(f: &Flow, from: u16, s: &Sel) -> u16 {
        let mut at: u16 = from;
        loop {
            let Kind::Switch { actor, query, cases, params } = &f.events[at as usize].kind else { return at };
            let q: &str = &f.actors[*actor as usize].queries[*query as usize];
            let p = |k: &str| params.as_ref().and_then(|c| c.get(k)).cloned();
            let ans: u32 = match q {
                ASK => u32::from(p("Value") != Some(Val::Str(s.name.to_string()))),
                COUNT if p("GameDataName") == Some(Val::Str(INDEX.to_string())) => match p("Value") {
                    Some(Val::Int(v)) => match s.slot.cmp(&v) {
                        std::cmp::Ordering::Less => 0,
                        std::cmp::Ordering::Equal => 1,
                        std::cmp::Ordering::Greater => 2,
                    },
                    _ => panic!("{at} compares no slot"),
                },
                BOOL if TALKING.iter().any(|t| p("GameDataName") == Some(Val::Str(t.1.to_string()))) => u32::from(p("GameDataName") != Some(Val::Str(s.talking.to_string()))),
                _ => return at,
            };
            at = cases.iter().find(|c| c.val == ans).unwrap().ev;
        }
    }

    fn target_of(f: &Flow, i: usize, val: u32) -> u16 {
        let Kind::Switch { cases, .. } = &f.events[i].kind else { panic!("{i} is not a switch") };
        cases.iter().find(|c| c.val == val).unwrap().ev
    }

    /// Where the questions from `at` lead with `name` selected, in the category of Bombs.
    fn bombs_lead(f: &Flow, at: u16, name: &str, bag: Option<&str>, ruby: bool) -> u16 {
        let mut at: u16 = at;
        for _ in 0..256 {
            let Kind::Switch { actor, query, cases, params } = &f.events[usize::from(at)].kind else { return at };
            let text = |k: &str| match params.as_ref().and_then(|c| c.get(k)) {
                Some(Val::Str(s)) => s.as_str(),
                _ => "",
            };
            let val: u32 = match f.actors[usize::from(*actor)].queries[usize::from(*query)].as_str() {
                SORT => BOMBS,
                ASK => u32::from(text("Value") != name),
                OWNS => u32::from(bag != Some(text("ActorName"))),
                RUBY_ASK => u32::from(!ruby),
                _ => return at,
            };
            at = cases.iter().find(|c| c.val == val).unwrap().ev;
        }
        panic!("the questions do not end");
    }

    /// Where the questions from `at` lead with the deal `name` selected, up to the category question.
    fn deal_lead(f: &Flow, at: u16, name: &str, bag: Option<&str>) -> u16 {
        let mut at: u16 = at;
        for _ in 0..256 {
            let Kind::Switch { actor, query, cases, params } = &f.events[usize::from(at)].kind else { return at };
            let text = |k: &str| match params.as_ref().and_then(|c| c.get(k)) {
                Some(Val::Str(s)) => s.as_str(),
                _ => "",
            };
            let val: u32 = match f.actors[usize::from(*actor)].queries[usize::from(*query)].as_str() {
                ASK => u32::from(text("Value") != name),
                OWNS => u32::from(bag != Some(text("ActorName"))),
                _ => return at,
            };
            at = cases.iter().find(|c| c.val == val).unwrap().ev;
        }
        panic!("the questions do not end");
    }

    #[test]
    fn bombs_need_a_bomb_bag_and_bombchus_need_the_bombchu_bag() {
        let Some(mut rf) = real() else { return };
        let raw: Vec<u8> = rf.read_zs(FLOW).unwrap();
        let vanilla: Bf = Bf::parse(&raw).unwrap();
        let mut bf: Bf = vanilla.clone();
        assert!(bomb_bag(&mut bf.flows[0], crate::bombchu_bag::Bag::One).unwrap());
        let once: Bf = bf.clone();
        assert!(!bomb_bag(&mut bf.flows[0], crate::bombchu_bag::Bag::One).unwrap());
        assert_eq!(bf, once);
        let patched: Vec<u8> = bf.write().unwrap();
        assert_eq!(Bf::parse(&patched).unwrap(), bf);
        let a: &Flow = &vanilla.flows[0];
        let (sells, shut): (u16, u16) = (172, 188);
        let old: u16 = target_of(a, REFUSED.0, BOMBS);
        assert_eq!(bombs_lead(a, AVAILABLE.0 as u16, BOMB_SHELVES[0], None, true), sells, "the game sells Bombs without a bag");
        // The shelf edits of a seed with deals go on top of it.
        let sold: Vec<Sold> = vec![Sold { family: "BombBag", shelves: vec![vec!["B.0".into()]] }];
        let bs: Vec<Bottle> = vec![Bottle { who: "Item_Bottle".into(), slot: 6, talking: "GoronCity_Shop_Talking" }];
        let shelves: Vec<u8> = edit_with(&patched, &sold, &[], &[], &bs, true).unwrap();
        for f in [bf.flows[0].clone(), Bf::parse(&shelves).unwrap().flows.remove(0)] {
            let main: u16 = f.entries.iter().find(|e| e.name == AVAILABLE_ENTRY).unwrap().main;
            let bags: &[&str] = crate::progressive::bags_of("Item_Bomb", crate::bombchu_bag::Bag::One).unwrap();
            for name in BOMB_SHELVES {
                for ruby in [false, true] {
                    assert_eq!(bombs_lead(&f, main, name, None, ruby), shut, "{name} {ruby}");
                    assert_eq!(bombs_lead(&f, main, name, Some("Item_Quiver_Small"), ruby), shut, "{name} {ruby}");
                    for bag in bags {
                        assert_eq!(bombs_lead(&f, main, name, Some(bag), ruby), if ruby { sells } else { shut }, "{name} {bag} {ruby}");
                    }
                }
            }
            for chu in CHU_SHELVES {
                assert_eq!(bombs_lead(&f, main, chu, Some(crate::bombchu_bag::CHU), true), sells, "{chu}");
                assert_eq!(bombs_lead(&f, main, chu, Some(crate::bombchu_bag::CHU), false), shut, "{chu}");
                assert_eq!(bombs_lead(&f, main, chu, None, true), shut, "{chu}");
                assert_eq!(bombs_lead(&f, main, chu, Some("Item_BombBag_Small"), true), shut, "{chu}: a bomb bag is not the Bombchu Bag");
            }
            // A deal shelf goes by the name of its item and sorts as an ordinary item.
            let pass: u16 = AVAILABLE.0 as u16;
            for (deal, bag, other) in [("Item_BombchuBundle_Large", crate::bombchu_bag::CHU, "Item_BombBag_Large"), ("Item_BombchuBundle_Small", crate::bombchu_bag::CHU, "Item_BombBag_Small"), ("Item_BombBundle_Small", "Item_BombBag_Medium", crate::bombchu_bag::CHU), ("Item_Bomb", "Item_BombBag_Small", "Item_Quiver_Small")] {
                assert_eq!(deal_lead(&f, main, deal, Some(bag)), pass, "{deal}");
                for none in [None, Some(other)] {
                    let no: u16 = deal_lead(&f, main, deal, none);
                    assert_eq!(f.events[usize::from(no)].kind.params().and_then(|c| c.get(MESSAGE)), Some(&Val::Str(format!("EventFlowMsg/Npc_Kokiri_001_Shop_Child:{}", crate::shelf::text::NO_BAG))), "{deal} {none:?}");
                }
            }
            for free in [crate::bombchu_bag::ACTOR, "Item_Hookshot", "Shop_Heart"] {
                assert_eq!(deal_lead(&f, main, free, None), pass, "{free}");
            }
            // Before the Ruby the game's own line, after it the one about the missing bag.
            let why: u16 = REFUSED.0 as u16;
            assert_eq!(bombs_lead(&f, why, BOMB_SHELVES[0], None, false), old);
            let say: u16 = bombs_lead(&f, why, BOMB_SHELVES[0], None, true);
            let (x, y) = (&f.events[usize::from(say)].kind, &a.events[usize::from(old)].kind);
            assert_eq!(x.params().unwrap().get(MESSAGE), Some(&Val::Str(format!("EventFlowMsg/Npc_Kokiri_001_Shop_Child:{}", crate::shelf::text::NO_BAG))));
            assert_eq!(x.params().unwrap().get("ChangeMstxtForActor"), y.params().unwrap().get("ChangeMstxtForActor"));
            assert_eq!(x.nexts(), y.nexts(), "both lines go on to the same event");
        }
    }

    #[test]
    fn the_bomb_shelves_are_every_bomb_actor_a_shop_sells_by_the_name_the_game_gives_them() {
        let t = crate::shops::data::table().unwrap();
        let sold: BS<&str> = t.slots.iter().map(|s| s.actor.as_str()).chain(t.stack.iter().map(|s| s.1.as_str())).filter(|a| a.starts_with("Shop_BombBundle")).collect();
        assert_eq!(sold, BOMB_SHELVES.into_iter().collect());
        let Some(mut rf) = real() else { return };
        let l: String = crate::hints::languages(&rf).unwrap().into_iter().find(|l| l.contains("USen")).unwrap();
        let es = crate::sarc::parse(&rf.read_zs(&l).unwrap()).unwrap();
        let m = crate::msbt::parse(&crate::sarc::get(&es, crate::shelf::text::POUCH_MSG).unwrap().data).unwrap();
        for a in BOMB_SHELVES {
            assert!(m.find(&crate::shelf::text::caption(a)).is_some(), "{a}");
            let pack = crate::sarc::parse(&rf.read_zs(&format!("Pack/Actor/{a}.pack.zs")).unwrap()).unwrap();
            let pouch = crate::sarc::get(&pack, &crate::pickup_pack::actor::pouch_file(a)).unwrap();
            let y = crate::byml::Byml::parse(&pouch.data).unwrap();
            assert!(y.root.get(crate::pickup_pack::actor::POUCH_ACTOR).is_none(), "{a} is known to the pouch by another name");
        }
    }

    #[test]
    fn the_bottle_deals_are_the_deal_shelves_of_bottle_items() {
        let d = crate::slice::data::Data::load().unwrap();
        let js: Vec<Job> = ["Market Potion Shop Right Side Top Left=Bottle with Red Potion@30", "GC Shop Right Side Bottom Left=Bottle@20", "Kak Bazaar Right Side Top Left=Rutos Letter@20", "KF Shop Right Side Bottom Left=Boomerang@20", "Market Potion Shop Left Side Top Left=Buy Red Potion for 30 Rupees@30"]
            .iter()
            .map(|x| crate::shops::jobs::parse(&d, x).unwrap())
            .collect();
        // A deal shelf is named by its item's pouch identity (checked against the game below).
        let who = |a: &str| js.iter().find_map(|j| match &j.what {
            What::Deal { item, .. } if j.shelf_actor() == a => Some(item.clone()),
            _ => None,
        });
        let bs: Vec<Bottle> = bottles(&js, &who).unwrap();
        assert_eq!(
            bs,
            vec![
                Bottle { who: "Item_Bottle_RedPotion".into(), slot: 4, talking: "Market_Hylia_020_Shop_Talking" },
                Bottle { who: "Item_Bottle".into(), slot: 6, talking: "GoronCity_Shop_Talking" },
                Bottle { who: "Item_Bottle_Letter".into(), slot: 4, talking: "KakarikoVillage_Hylia_018_Shop_Talking" },
            ]
        );
        let shops: Vec<String> = crate::shops::data::table().unwrap().shops.iter().map(|s| s.shop.clone()).collect();
        assert_eq!(shops, TALKING.iter().map(|t| t.0.to_string()).collect::<Vec<_>>(), "every shelf shop has a talk flag");
        let Some(mut rf) = real() else { return };
        for (i, b) in ["Item_Bottle", "Item_Bottle_Milk", "Item_Bottle_Letter", "Item_Bottle_RedPotion", "Item_Bottle_BigPoe"].iter().enumerate() {
            let sh = crate::shelf::actor::make(&mut rf, None, b, None, &crate::shelf::shelf_name(b, 10 + i as i32), 10).unwrap();
            assert_eq!(sh.who, *b, "the shop names the {b} shelf by its pouch identity");
        }
    }

    #[test]
    fn a_bottle_deal_sells_like_any_item_and_bottle_goods_keep_the_bottle_path() {
        let Some(mut rf) = real() else { return };
        let raw: Vec<u8> = rf.read_zs(FLOW).unwrap();
        let a: Flow = Bf::parse(&raw).unwrap().flows[0].clone();
        let (avail, check): (u16, u16) = (AVAILABLE.0 as u16, CHECK.0 as u16);
        // The vanilla selection check asks for an empty bottle on the bottle answer (5).
        assert_ne!(target_of(&a, AVAILABLE.0, 5), target_of(&a, AVAILABLE.0, PLAIN));
        assert_eq!(edit(&raw, &[], &[], true).unwrap(), edit(&edit(&raw, &[], &[], true).unwrap(), &[], &[], true).unwrap(), "no bottle deal, no change on a second pass");
        let bs: Vec<Bottle> = vec![
            Bottle { who: "Item_Bottle_RedPotion".into(), slot: 4, talking: "Market_Hylia_020_Shop_Talking" },
            Bottle { who: "Item_Bottle".into(), slot: 6, talking: "GoronCity_Shop_Talking" },
        ];
        let sold: Vec<Sold> = vec![Sold { family: "Hookshot", shelves: vec![vec!["H.0".into()]] }];
        for tiers in [false, true] {
            let s: &[Sold] = if tiers { &sold } else { &[] };
            let out: Vec<u8> = edit_with(&raw, s, &[], &[], &bs, true).unwrap();
            let f: Flow = Bf::parse(&out).unwrap().flows[0].clone();
            let main: u16 = f.entries.iter().find(|e| e.name == AVAILABLE_ENTRY).unwrap().main;
            // Into the purchase question: the talk choice "buy it?" yes (event 1, answer 0).
            assert_eq!(target_of(&a, 1, 0), check);
            let into: u16 = target_of(&f, 1, 0);
            let (plain_avail, plain_check): (u16, u16) = (target_of(&a, AVAILABLE.0, PLAIN), target_of(&a, CHECK.0, PLAIN));
            let ok = [Sel { name: "Item_Bottle_RedPotion", slot: 4, talking: "Market_Hylia_020_Shop_Talking" }, Sel { name: "Item_Bottle", slot: 6, talking: "GoronCity_Shop_Talking" }];
            for s in &ok {
                assert_eq!(past_deals(&f, main, s), plain_avail, "{} {}", s.name, s.slot);
                assert_eq!(past_deals(&f, into, s), plain_check, "{} {}", s.name, s.slot);
            }
            // Red Potion goods on another shelf, in another shop, or anything else: the vanilla path.
            let pick = |at: u16| if tiers { matches!(&f.events[at as usize].kind, Kind::Sub { entry, next, .. } if entry == PICK && *next == check) } else { at == check };
            let keep = [
                Sel { name: "Item_Bottle_RedPotion", slot: 0, talking: "Market_Hylia_020_Shop_Talking" },
                Sel { name: "Item_Bottle_RedPotion", slot: 4, talking: "KakarikoVillage_Hylia_020_Shop_Talking" },
                Sel { name: "Item_Bottle", slot: 4, talking: "GoronCity_Shop_Talking" },
                Sel { name: "Item_Boomerang", slot: 4, talking: "Market_Hylia_020_Shop_Talking" },
            ];
            for s in &keep {
                assert_eq!(past_deals(&f, main, s), avail, "{} {} {}", s.name, s.slot, s.talking);
                assert!(pick(past_deals(&f, into, s)), "{} {} {}", s.name, s.slot, s.talking);
            }
            assert_eq!(f.events[..a.events.len()].iter().map(|e| &e.name).collect::<Vec<_>>(), a.events.iter().map(|e| &e.name).collect::<Vec<_>>());
            // A later pass (a hand made deal on a built mod) adds its deal in front.
            let more: Vec<Bottle> = vec![Bottle { who: "Item_Bottle_Milk".into(), slot: 5, talking: "ZoraDomain_Shop_Talking" }];
            let g: Flow = Bf::parse(&edit_with(&out, &[], &[], &[], &more, true).unwrap()).unwrap().flows[0].clone();
            let gm: u16 = g.entries.iter().find(|e| e.name == AVAILABLE_ENTRY).unwrap().main;
            assert_eq!(past_deals(&g, gm, &Sel { name: "Item_Bottle_Milk", slot: 5, talking: "ZoraDomain_Shop_Talking" }), plain_avail);
            assert_eq!(past_deals(&g, gm, &ok[0]), plain_avail);
            assert_eq!(past_deals(&g, gm, &keep[0]), avail);
        }
    }
}
