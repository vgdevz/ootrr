use crate::bfevfl::idx16;
use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::path::Path as P;

use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Case, Cont, Entry, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::debug_names::{actors, args_from, case_to, chest_event, current, has_row, parents, patch_pick_as, row_of, wait, wait_slot, Row, Wrap, ADD_DELAY, ADD_FLOWS, ADD_OWN, ASK_TEXT, DROP, EVENT, GET_FLOW, SCRUB_FLOW, SET_TEXT, WINDOW_PREFIX};
use crate::error::{Error as E, Res};
use crate::msbt::{self, Msbt};
use crate::placement::hash_of;
use crate::progressive::{add_children, add_rows, ANALYZED_TABLE, SETTING_TABLE};
use crate::romfs::Romfs;
use crate::sarc;
use crate::slice::data::Data;
use crate::staging::Out;
use crate::story_skip::{stage_late, stage_late_file};
use super::{action_slot, push, query_slot, HOLDER};

/// The Death Mountain Crater scrub's sold flag write (event 326), reached from his row
/// (Enemy_Scrub_Business_Heart_02) only after his sale set ScrubBusiness_BuySuccess.
const DMC_SOLD: &str = "Event576";
const POUCH_SYS: &str = "PouchSystemActor";
const IN_POUCH: &str = "EventQueryIsExistInPouch";
const POUCH_ADD: &str = "EventTriggerAddOrRemovePouchContent";

/// The String64 flag the pickup AI fills with the class of the actor it adds to the pouch.
pub const KEY_PICK: &str = "OOTRRKeyPick";
const KEY_SWEEP: &str = "OOTRRKeySweep";

/// A dungeon item that stands as a ground pickup or drops from a Gold Skulltula: the actor classes
/// it can be picked up as (its pack, the skulltula kit, the hanging and the falling copy), and the
/// dungeon credit its get runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyCredit {
    pub names: Vec<String>,
    /// The item's name, such as Small Key (Forest Temple): the get window shows it.
    pub label: String,
    /// The game's shared actor of the item (Item_Dungeon_SmallKey): its texts are copied.
    pub base: String,
    pub item: crate::gift_keys::Item,
    pub dungeon: &'static str,
    pub pack: Option<crate::dungeon_packs::Pack>,
}

pub fn key_credits(d: &Data, seed: &crate::settings::seed::SeedFile) -> Vec<KeyCredit> {
    let mut out: Vec<KeyCredit> = Vec::new();
    for (loc, item) in &seed.placements {
        if !crate::slice::skulls::is_skull(d, loc) {
            continue;
        }
        let Some(i) = d.item(item) else { continue };
        let Some((k, dg)) = crate::gift_keys::credited(i) else { continue };
        let Some(p) = crate::slice::key_spots::dungeon_pick(d, item) else { continue };
        let hang: String = p.hang();
        let mut names: Vec<String> = vec![
            p.pack.clone(),
            crate::pickup_pack::kit::name_of(&p.pack),
            hang.clone(),
            crate::pickup_pack::fall::name_of(&p.pack),
            crate::pickup_pack::fall::name_of(&hang),
        ];
        names.sort();
        names.dedup();
        if !out.iter().any(|c| c.names == names) {
            out.push(KeyCredit { names, label: item.clone(), base: i.actor.clone().unwrap_or_else(|| p.content.clone()), item: k, dungeon: dg, pack: crate::dungeon_packs::of(d, item) });
        }
    }
    out
}

/// The sweep entry: when KEY_PICK names one of the credited actors, run its dungeon credit and
/// clear the flag. Called at the end of every get window of GetPouchContent.
pub fn add_key_sweep(b: &mut Bf, cs: &[KeyCredit]) -> Res<usize> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == GET_FLOW).ok_or(E::Format("key credit: GetPouchContent has no flow"))?;
    if f.entries.iter().any(|e| e.name == KEY_SWEEP) || cs.is_empty() {
        return Ok(0);
    }
    let pad: u16 = f.entries.first().map(|e| e.pad).unwrap_or(0);
    let base: usize = f.events.len();
    let (qa, qt): (u16, u16) = crate::start_state::query_slot(f, HOLDER, ASK_TEXT)?;
    let (_, st): (u16, u16) = action_slot(f, HOLDER, SET_TEXT)?;
    let text_of = |v: &str| -> Cont {
        Cont { items: vec![("GameDataName".to_string(), Val::Str(KEY_PICK.to_string())), ("Index".to_string(), Val::Int(-1)), ("Value".to_string(), Val::Str(v.to_string()))] }
    };
    let _ = (qa, qt, st, &text_of);
    let (pa, pq): (u16, u16) = crate::start_state::query_slot(f, POUCH_SYS, IN_POUCH)?;
    let (ra, rm): (u16, u16) = action_slot(f, POUCH_SYS, POUCH_ADD)?;
    let mut next: u16 = NONE;
    for c in cs.iter().rev() {
        for n in c.names.iter().rev() {
            // In the pouch: take it out again, then credit its dungeon, then look again.
            let credit: u16 = crate::gift_keys::credit(f, c.item, c.dungeon, next)?;
            let take: Cont = Cont {
                items: vec![
                    ("Actor".to_string(), Val::Str(n.clone())),
                    ("Num".to_string(), Val::Int(-1)),
                    ("IsSetMessageTargetActorName".to_string(), Val::Bool(0)),
                    ("IsEquipDIrect".to_string(), Val::Bool(0)),
                    ("IsGetEvent".to_string(), Val::Bool(0)),
                ],
            };
            let out: u16 = push(f, Kind::Action { next: credit, actor: ra, act: rm, params: Some(take) })?;
            let ask: Cont = Cont { items: vec![("Actor".to_string(), Val::Str(n.clone())), ("Num".to_string(), Val::Int(1))] };
            next = push(f, Kind::Switch { actor: pa, query: pq, cases: vec![Case { val: 0, ev: out }, Case { val: 1, ev: next }], params: Some(ask) })?;
        }
    }
    f.entries.push(Entry { name: KEY_SWEEP.to_string(), subs: Vec::new(), vars: Vec::new(), main: next, pad });
    // Also at the start of every get window: a dungeon item still in the pouch from a get the
    // sweeps after it missed is credited at the next get.
    let firsts: Vec<usize> = f.entries.iter().enumerate().filter(|(_, e)| e.name.starts_with(WINDOW_PREFIX)).map(|(j, _)| j).collect();
    for j in firsts {
        let old: u16 = f.entries[j].main;
        let call: u16 = push(f, Kind::Sub { next: old, params: None, flow: String::new(), entry: KEY_SWEEP.to_string() })?;
        f.entries[j].main = call;
        f.entries[j].subs.push(call);
    }
    let starts: Vec<u16> = f.entries.iter().filter(|e| e.name.starts_with(WINDOW_PREFIX)).map(|e| e.main).collect();
    let mut seen: BS<u16> = BS::new();
    let mut todo: Vec<u16> = starts;
    let mut ends: Vec<u16> = Vec::new();
    while let Some(i) = todo.pop() {
        if i == NONE || usize::from(i) >= base || !seen.insert(i) {
            continue;
        }
        let k: &Kind = &f.events[usize::from(i)].kind;
        let nx: Vec<u16> = k.nexts();
        if matches!(k, Kind::Action { .. } | Kind::Sub { .. } | Kind::Join { .. } | Kind::Switch { .. } | Kind::SubSwitch { .. }) && nx.contains(&NONE) {
            ends.push(i);
        }
        todo.extend(nx);
    }
    let mut n: usize = 0;
    for i in ends {
        let call: u16 = push(f, Kind::Sub { next: NONE, params: None, flow: String::new(), entry: KEY_SWEEP.to_string() })?;
        let owners: Vec<usize> = f.entries.iter().enumerate().filter(|(_, e)| e.name.starts_with(WINDOW_PREFIX)).map(|(j, _)| j).collect();
        for j in owners {
            if !f.entries[j].subs.contains(&call) {
                f.entries[j].subs.push(call);
            }
        }
        match &mut f.events[usize::from(i)].kind {
            Kind::Action { next, .. } | Kind::Sub { next, .. } | Kind::Join { next } => *next = call,
            Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => {
                for c in cases.iter_mut().filter(|c| c.ev == NONE) {
                    c.ev = call;
                }
            }
            _ => {}
        }
        n += 1;
    }
    Ok(n)
}

/// A ground pickup's add to the pouch runs in the Dm_SY_Get flows (EventTriggerAddOwnToPouch),
/// after its get window, so the pickup AI fills KEY_PICK only then. The key sweep therefore also
/// runs right after every such add, a few frames later (the AI handler writes the flag).
pub fn key_sweep_after_add(b: &mut Bf) -> Res<usize> {
    let mut n: usize = 0;
    for f in b.flows.iter_mut() {
        let Some((ai, a)) = f.actors.iter().enumerate().find(|(_, a)| a.actions.iter().any(|x| x == ADD_OWN)) else { continue };
        let Some(add) = a.actions.iter().position(|x| x == ADD_OWN) else { continue };
        let (who, what): (u16, u16) = (idx16(ai)?, idx16(add)?);
        if f.events.iter().any(|e| matches!(&e.kind, Kind::Sub { entry, .. } if entry == KEY_SWEEP)) {
            continue;
        }
        let sites: Vec<usize> = f.events.iter().enumerate().filter(|(_, e)| matches!(e.kind, Kind::Action { actor, act, .. } if actor == who && act == what)).map(|(i, _)| i).collect();
        let (wa, wt): (u16, u16) = wait_slot(f)?;
        for at in sites {
            let then: u16 = match &f.events[at].kind {
                Kind::Action { next, .. } => *next,
                _ => continue,
            };
            let owners: Vec<usize> = f.entries.iter().enumerate().filter(|(_, e)| f.reach([e.main]).contains(&idx16(at).unwrap_or(NONE))).map(|(j, _)| j).collect();
            let call: u16 = push(f, Kind::Sub { next: then, params: None, flow: GET_FLOW.to_string(), entry: KEY_SWEEP.to_string() })?;
            let hold: u16 = push(f, Kind::Action { next: call, actor: wa, act: wt, params: Some(wait(ADD_DELAY)) })?;
            if let Kind::Action { next, .. } = &mut f.events[at].kind {
                *next = hold;
            }
            for j in owners {
                f.entries[j].subs.push(call);
            }
            n += 1;
        }
    }
    Ok(n)
}

/// Stages the dungeon credit of ground and skulltula dungeon items: the KEY_PICK flag, the pickup
/// AI that fills it with the picked actor's class, and the sweep after every get window.
pub fn stage_key_credit(rf: &mut Romfs, work: &P, tail: &mut Vec<Out>, cs: &[KeyCredit]) -> Res<usize> {
    if cs.is_empty() {
        return Ok(0);
    }
    for l in crate::hints::languages(rf)? {
        let english: bool = crate::dungeon_text::is_english(&l);
        stage_late_file(rf, tail, work, &l, |raw: &[u8]| name_keys(raw, cs, english))?;
    }
    let mut n: usize = 0;
    stage_late(rf, tail, work, GET_FLOW, |b| add_key_sweep(b, cs).map(|k| n = k))?;
    for stem in ADD_FLOWS {
        stage_late(rf, tail, work, stem, |b| key_sweep_after_add(b).map(|_| ()))?;
    }
    Ok(n)
}

/// Names every dungeon item pickup in the item texts: its _Name is the item's own name (Small
/// Key (Forest Temple)), its other texts are the shared item's.
fn name_keys(raw: &[u8], cs: &[KeyCredit], english: bool) -> Res<Vec<u8>> {
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let names: &str = crate::dungeon_text::NAMES;
    let e: &sarc::Entry = sarc::get(&es, names).ok_or_else(|| E::Msg(format!("the language archive has no {names}")))?;
    let mut m: Msbt = msbt::parse(&e.data)?;
    let places: Msbt = crate::dungeon_packs::places_of(&es)?;
    for c in cs {
        for n in &c.names {
            if let Some(p) = c.pack {
                crate::dungeon_packs::put_texts(&mut m, &places, n, p, english)?;
                continue;
            }
            for sfx in ["_Caption", "_GetCaption", "_ShopCaption"] {
                let own: String = format!("{n}{sfx}");
                if m.find(&own).is_some() {
                    continue;
                }
                if let Some(b) = m.raw(&format!("{}{sfx}", c.base)).map(|b| b.to_vec()) {
                    m.add_raw(&own, b)?;
                }
            }
            let t = msbt::from_markup(&c.label)?;
            m.put_tokens(&format!("{n}_Name"), &t)?;
        }
    }
    sarc::set(&mut es, names, m.write()?);
    sarc::write(&es)
}

#[allow(dead_code)]
fn patch_key_pack(raw: &[u8]) -> Res<Option<Vec<u8>>> {
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let mut any: bool = false;
    for e in es.iter_mut().filter(|e| e.name.ends_with(".event.root.ainb")) {
        if let Some(out) = patch_pick_as(&e.data, &e.name, KEY_PICK, true)? {
            e.data = out;
            any = true;
        }
    }
    Ok(if any { Some(sarc::write(&es)?) } else { None })
}

/// A dungeon item at a location whose get no other edit credits: an NPC that builds its own
/// events (cows, frogs, the potion shop, scrubs), a sale offer (Medigoron), a chest that runs a
/// story event, the Treasure Chest Game prize.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocCredit {
    pub loc: String,
    pub item: crate::gift_keys::Item,
    pub dungeon: &'static str,
}

/// Points every way into event `w` at event `n` instead (n itself, the entries included).
fn retarget_to(f: &mut Flow, w: u16, n: u16) {
    for (i, ev) in f.events.iter_mut().enumerate() {
        if i == usize::from(n) {
            continue;
        }
        match &mut ev.kind {
            Kind::Action { next, .. } | Kind::Sub { next, .. } | Kind::Join { next } if *next == w => *next = n,
            Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => {
                for c in cases.iter_mut().filter(|c| c.ev == w) {
                    c.ev = n;
                }
            }
            Kind::Fork { forks, join } => {
                for x in forks.iter_mut().filter(|x| **x == w) {
                    *x = n;
                }
                if *join == w {
                    *join = n;
                }
            }
            _ => {}
        }
    }
    for e in f.entries.iter_mut() {
        if e.main == w {
            e.main = n;
        }
    }
}

/// Runs the dungeon credit right after event `at`, or right before it when it does not lead on.
/// After a call into a whole sale (a one time scrub sale), which also returns when the player
/// refused or could not pay, the credit runs only when the sale's flag says it sold.
fn credit_at(f: &mut Flow, at: usize, c: &LocCredit) -> Res<bool> {
    let (then, sold): (Option<u16>, Option<&str>) = match &f.events[at].kind {
        Kind::Action { next, .. } => (Some(*next), None),
        Kind::Sub { next, entry, .. } => (Some(*next), crate::gift_keys::sale_flag(entry)),
        _ => (None, None),
    };
    match then {
        Some(t) => {
            let mut first: u16 = crate::gift_keys::credit(f, c.item, c.dungeon, t)?;
            if let Some(flag) = sold {
                first = crate::gift_keys::only_if_bought(f, flag, first, t)?;
            }
            if let Kind::Action { next, .. } | Kind::Sub { next, .. } = &mut f.events[at].kind {
                *next = first;
            }
        }
        None => {
            let w: u16 = idx16(at)?;
            let first: u16 = crate::gift_keys::credit(f, c.item, c.dungeon, w)?;
            retarget_to(f, w, first);
        }
    }
    Ok(true)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Spot {
    Event(String),
    Once(String),
    First(String),
}

fn credit_first(f: &mut Flow, at: usize, c: &LocCredit) -> Res<bool> {
    let Kind::Sub { next, flow, entry, params } = f.events[at].kind.clone() else {
        return Err(E::Msg(format!("key credit: {} is not a call, the game files differ", f.events[at].name)));
    };
    let flag: Val = params
        .as_ref()
        .and_then(|p| p.get("GameDataName"))
        .cloned()
        .ok_or_else(|| E::Msg(format!("key credit: {} has no GameDataName to ask before it", f.events[at].name)))?;
    let w: u16 = idx16(at)?;
    let first: u16 = crate::gift_keys::credit(f, c.item, c.dungeon, next)?;
    let copy: u16 = push(f, Kind::Sub { next: first, flow, entry, params })?;
    let (qa, qi): (u16, u16) = query_slot(f, HOLDER, "EventQueryIsGameDataBool")?;
    let ask: Cont = Cont { items: vec![("Index".to_string(), Val::Int(-1)), ("GameDataName".to_string(), flag)] };
    let head: u16 = push(f, Kind::Switch { actor: qa, query: qi, cases: vec![Case { val: 0, ev: w }, Case { val: 1, ev: copy }], params: Some(ask) })?;
    retarget_to(f, w, head);
    for e in f.entries.iter_mut().filter(|e| e.subs.contains(&w)) {
        e.subs.push(copy);
    }
    Ok(true)
}

fn once_grant_at(f: &Flow, flag: &str) -> Option<usize> {
    let want: Val = Val::Str(flag.to_string());
    let mut found: Vec<usize> = Vec::new();
    for e in &f.events {
        let Kind::Switch { params: Some(p), .. } = &e.kind else { continue };
        if p.get("GameDataName") != Some(&want) {
            continue;
        }
        let Some(set) = case_to(&e.kind, 1) else { continue };
        let Some(Kind::Action { next, .. }) = f.events.get(usize::from(set)).map(|x| &x.kind) else { continue };
        if matches!(f.events.get(usize::from(*next)).map(|x| &x.kind), Some(Kind::Sub { .. })) {
            found.push(usize::from(*next));
        }
    }
    match found.as_slice() {
        [one] => Some(*one),
        _ => None,
    }
}

pub fn credit_flow(f: &mut Flow, spot: &Spot, c: &LocCredit) -> Res<bool> {
    let at: Option<usize> = match spot {
        Spot::Event(event) | Spot::First(event) => f.events.iter().position(|e| e.name == *event),
        Spot::Once(flag) => once_grant_at(f, flag),
    };
    match (at, spot) {
        (Some(at), Spot::First(_)) => credit_first(f, at, c),
        (Some(at), _) => credit_at(f, at, c),
        (None, _) => Ok(false),
    }
}

fn credit_hook(b: &mut Bf, spot: &Spot, c: &LocCredit) -> Res<bool> {
    for f in b.flows.iter_mut() {
        if credit_flow(f, spot, c)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn spots_of(d: &Data, c: &LocCredit) -> Res<Vec<(String, Spot)>> {
    if let Some((file, flag)) = crate::flow_extra::cows::once_of(&c.loc) {
        return Ok(vec![(file.trim_end_matches(".bfevfl").to_string(), Spot::Once(flag))]);
    }
    let l: &crate::flow_locations::Loc = d.flow.by_name(&c.loc).ok_or_else(|| E::Msg(format!("key credit: {} is not a flow location", c.loc)))?;
    let mut grants: Vec<&crate::flow_locations::Edit> = l.edits.iter().filter(|e| e.role == "grant").collect();
    if grants.is_empty() {
        grants = l.edits.iter().filter(|e| e.role == "offer").collect();
    }
    if grants.is_empty() {
        return Err(E::Msg(format!("key credit: {} has no grant to credit its dungeon after", c.loc)));
    }
    let once: bool = crate::flow_extra::frogs::is_song(&c.loc);
    let mut out: Vec<(String, Spot)> = Vec::new();
    // The Death Mountain Crater scrub's grant is the shared one time sale, which every menu scrub
    // sale also runs once crate::scrubs_b moves its item into the arguments, so a credit there would
    // pay out on their sales too. His own row writes his sold flag only after a sale of his.
    if let [e] = grants.as_slice()
        && crate::scrubs_b::flow::is_sale(e.index, &e.event)
        && e.also.is_empty()
    {
        out.push((e.file.trim_end_matches(".bfevfl").to_string(), Spot::Event(DMC_SOLD.to_string())));
        return Ok(out);
    }
    for e in grants {
        for f in std::iter::once(&e.file).chain(e.also.iter()) {
            let spot: Spot = if once { Spot::First(e.event.clone()) } else { Spot::Event(e.event.clone()) };
            out.push((f.trim_end_matches(".bfevfl").to_string(), spot));
        }
    }
    Ok(out)
}

fn credit_sale(b: &mut Bf, entry: &str, c: &LocCredit) -> Res<bool> {
    let Some(f) = b.flows.iter_mut().find(|f| f.name == SCRUB_FLOW) else { return Ok(false) };
    let Some(gate) = f.entries.iter().find(|e| e.name == entry).map(|e| e.main) else { return Ok(false) };
    let Some(sub) = case_to(&f.events[usize::from(gate)].kind, 1) else { return Ok(false) };
    let chk: u16 = match &f.events[usize::from(sub)].kind {
        Kind::Sub { next, .. } => *next,
        _ => return Ok(false),
    };
    let Some(set) = case_to(&f.events[usize::from(chk)].kind, 0) else { return Ok(false) };
    credit_at(f, usize::from(set), c)
}

/// Credits the dungeon items of NPC, offer and scrub sale locations after their grant. `sales`
/// maps a menu scrub's one time sale entry (crate::scrubs_b) to its location.
pub fn stage_credit_flows(rf: &mut Romfs, d: &Data, work: &P, late: &mut Vec<Out>, cs: &[LocCredit], sales: &[(String, String)]) -> Res<()> {
    let mut by_file: BM<String, Vec<(Spot, LocCredit)>> = BM::new();
    let mut by_sale: Vec<(String, LocCredit)> = Vec::new();
    for c in cs {
        if let Some((entry, _)) = sales.iter().find(|(_, loc)| loc == &c.loc) {
            by_sale.push((entry.clone(), c.clone()));
            continue;
        }
        for (stem, spot) in spots_of(d, c)? {
            by_file.entry(stem).or_default().push((spot, c.clone()));
        }
    }
    for (stem, hs) in &by_file {
        let mut miss: Vec<String> = Vec::new();
        stage_late(rf, late, work, stem, |b| {
            for (sp, c) in hs {
                if !credit_hook(b, sp, c)? {
                    miss.push(format!("{} ({sp:?})", c.loc));
                }
            }
            Ok(())
        })?;
        if let Some(m) = miss.first() {
            return Err(E::Msg(format!("key credit: {stem} has no grant event for {m}")));
        }
    }
    if !by_sale.is_empty() {
        let mut miss: Vec<String> = Vec::new();
        stage_late(rf, late, work, SCRUB_FLOW, |b| {
            for (entry, c) in &by_sale {
                if !credit_sale(b, entry, c)? {
                    miss.push(c.loc.clone());
                }
            }
            Ok(())
        })?;
        if let Some(m) = miss.first() {
            return Err(E::Msg(format!("key credit: the scrub sale of {m} was not found")));
        }
    }
    Ok(())
}

/// Credits the dungeon items of chests whose get runs a story event: the chest's get event is
/// wrapped into a new entry that runs the story event, then the credit.
pub fn stage_credit_chests(rf: &mut Romfs, d: &Data, work: &P, more: &mut Vec<Out>, cs: &[LocCredit]) -> Res<()> {
    if cs.is_empty() {
        return Ok(());
    }
    let mut by_file: BM<String, BM<u64, usize>> = BM::new();
    for (n, c) in cs.iter().enumerate() {
        let l = d.cat.by_name(&c.loc).ok_or_else(|| E::Msg(format!("key credit: {} is not a chest", c.loc)))?;
        for r in &l.refs {
            for f in &r.files {
                by_file.entry(f.clone()).or_default().insert(r.hash, n);
            }
        }
    }
    let mut found: BM<String, Vec<(u64, usize, String)>> = BM::new();
    for (f, want) in &by_file {
        let raw: Vec<u8> = current(rf, more, work, f)?;
        let mut y: Byml = Byml::parse(&raw)?;
        let Some(list) = actors(&mut y) else { continue };
        for a in list.iter() {
            let Some(h) = hash_of(a) else { continue };
            let Some(n) = want.get(&h) else { continue };
            // The Treasure Chest Game prize is no Obj_TBox, but it drops its item like one.
            let ev: Option<String> = chest_event(a).or_else(|| {
                let dy: &Node = a.get("Dynamic")?;
                dy.get(DROP)?;
                dy.get(EVENT).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(|s| s.to_string())
            });
            if let Some(ev) = ev {
                found.entry(f.clone()).or_default().push((h, *n, ev));
            }
        }
    }
    let pairs: BS<(usize, String)> = found.values().flatten().map(|(_, n, ev)| (*n, ev.clone())).collect();
    if pairs.len() < cs.len() {
        let have: BS<usize> = pairs.iter().map(|p| p.0).collect();
        let miss: Vec<&str> = cs.iter().enumerate().filter(|(n, _)| !have.contains(n)).map(|(_, c)| c.loc.as_str()).collect();
        return Err(E::Msg(format!("key credit: no chest with a get event found for {}", miss.join(", "))));
    }
    let wraps: Vec<(Wrap, usize)> = pairs.iter().enumerate().map(|(k, (n, ev))| (Wrap { loc: *n, old: ev.clone(), id: format!("OOTRR_KeyCredit_{k}"), entry: format!("KeyCredit_{k}") }, *n)).collect();
    let id_of: BM<(usize, String), String> = wraps.iter().map(|(w, n)| ((*n, w.old.clone()), w.id.clone())).collect();
    let table: Byml = Byml::parse(&current(rf, more, work, SETTING_TABLE)?)?;
    let mut by_flow: BM<String, Vec<(Wrap, Row, LocCredit)>> = BM::new();
    for (w, n) in &wraps {
        let r: Row = row_of(&table, &w.old).ok_or_else(|| E::Msg(format!("key credit: the event table has no {} row for {}", w.old, cs[*n].loc)))?;
        by_flow.entry(r.stem.clone()).or_default().push((w.clone(), r, cs[*n].clone()));
    }
    for (stem, ws) in &by_flow {
        stage_late(rf, more, work, stem, |b| {
            let f: &mut Flow = match b.flows.iter().position(|f| f.name == *stem) {
                Some(i) => &mut b.flows[i],
                None => b.flows.first_mut().ok_or_else(|| E::Msg(format!("key credit: {stem} has no flow")))?,
            };
            for (w, r, c) in ws {
                if f.entries.iter().any(|e| e.name == w.entry) {
                    continue;
                }
                let (vars, pad, main) = {
                    let e: &Entry = f.entries.iter().find(|e| e.name == r.entry).ok_or_else(|| E::Msg(format!("key credit: {stem} has no entry {}", r.entry)))?;
                    (e.vars.clone(), e.pad, e.main)
                };
                let args: BS<String> = args_from(f, main);
                let params: Option<Cont> = if args.is_empty() { None } else { Some(Cont { items: args.iter().map(|a| (a.clone(), Val::Arg(a.clone()))).collect() }) };
                let at: u16 = idx16(f.events.len())?;
                push(f, Kind::Sub { next: NONE, params, flow: String::new(), entry: r.entry.clone() })?;
                let first: u16 = crate::gift_keys::credit(f, c.item, c.dungeon, NONE)?;
                if let Kind::Sub { next, .. } = &mut f.events[usize::from(at)].kind {
                    *next = first;
                }
                f.entries.push(Entry { name: w.entry.clone(), subs: vec![at], vars, main: at, pad });
            }
            Ok(())
        })?;
    }
    let all: Vec<Wrap> = wraps.iter().map(|(w, _)| w.clone()).collect();
    for t in [SETTING_TABLE, ANALYZED_TABLE] {
        let analyzed: bool = t == ANALYZED_TABLE;
        stage_late_file(rf, more, work, t, |raw: &[u8]| {
            let mut y: Byml = Byml::parse(raw)?;
            for w in &all {
                if analyzed && !has_row(&y, &w.old) {
                    continue;
                }
                add_rows(&mut y, &w.old, &[(w.id.clone(), if analyzed { None } else { Some(w.entry.clone()) })])?;
            }
            if analyzed {
                let kids: Vec<(String, String)> = parents(&y, &all);
                add_children(&mut y, &kids);
            }
            y.write()
        })?;
    }
    for (f, hits) in &found {
        stage_late_file(rf, more, work, f, |raw: &[u8]| {
            let mut y: Byml = Byml::parse(raw)?;
            if let Some(list) = actors(&mut y) {
                for a in list.iter_mut() {
                    let Some(h) = hash_of(a) else { continue };
                    let Some((_, n, ev)) = hits.iter().find(|x| x.0 == h) else { continue };
                    let Some(id) = id_of.get(&(*n, ev.clone())) else { continue };
                    if let Some(dy) = a.get_mut("Dynamic") {
                        dy.set(EVENT, Node::Str(id.clone()));
                    }
                }
            }
            y.write()
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::debug_names::SKULL_KIND;


    #[test]
    fn a_soul_or_a_key_at_a_cow_is_credited_at_the_once_grant() {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Event/EventFlow").is_dir() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            return;
        }
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let d: crate::flow_locations::Data = crate::flow_locations::Data::load().unwrap();
        let os: BM<String, Vec<crate::flow_extra::Op>> = crate::flow_extra::ops_for(&crate::flow_extra::cows::changes(d.by_name("GV Cow").unwrap(), "Item_Longshot").unwrap()).unwrap();
        let raw: Vec<u8> = rf.read_zs(&crate::flow_locations::path_of("Animal_Cow.bfevfl")).unwrap();
        let gated: Bf = crate::flow_extra::edit_flow(&raw, &[], &os["Animal_Cow.bfevfl"]).unwrap();
        let (file, flag): (String, String) = crate::flow_extra::cows::once_of("GV Cow").unwrap();
        assert_eq!(file, "Animal_Cow.bfevfl");
        let give: usize = once_grant_at(&gated.flows[0], &flag).unwrap();
        let milk: usize = gated.flows[0].events.iter().position(|e| e.name == "Event114").unwrap();
        assert_ne!(give, milk);
        for (item, dungeon) in [(crate::gift_keys::Item::Small, "FireTemple"), (crate::gift_keys::Item::Soul("Bongo"), "Bongo")] {
            let mut b: Bf = gated.clone();
            let c: LocCredit = LocCredit { loc: "GV Cow".to_string(), item, dungeon };
            assert!(credit_hook(&mut b, &Spot::Once(flag.clone()), &c).unwrap());
            assert_ne!(b.flows[0].events[give], gated.flows[0].events[give], "{item:?}");
            assert_eq!(b.flows[0].events[milk], gated.flows[0].events[milk], "{item:?}");
        }
    }

    #[test]
    fn a_small_key_in_a_pot_of_its_own_dungeon_gets_a_dungeon_credit() {
        let d: Data = Data::load().unwrap();
        let skull: String = d.cat.locs.iter().find(|l| l.kind == SKULL_KIND).map(|l| l.name.clone()).unwrap();
        let m: std::collections::BTreeMap<String, String> = [("Forest Temple Center Room Left Pot 2", "Small Key (Forest Temple)"), ("Forest Temple First Room Chest", "Small Key (Forest Temple)"), (skull.as_str(), "Small Key (Forest Temple)")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let seed: crate::settings::seed::SeedFile = crate::settings::seed::SeedFile::new("s", &crate::settings::Settings::default(), "g", m).unwrap();
        let forest = crate::dungeon_packs::Pack { kind: crate::dungeon_packs::Kind::Small, dungeon: crate::dungeon_grant::struct_of("Forest Temple").unwrap() };
        assert_eq!(crate::dungeon_packs::picked_up(&d, &seed), [forest].into_iter().collect());
        let cs: Vec<KeyCredit> = key_credits(&d, &seed);
        assert_eq!(cs.len(), 1, "only the skulltula key is swept");
        assert_eq!((cs[0].item, cs[0].dungeon), (crate::gift_keys::Item::Small, forest.dungeon));
        let pack: String = crate::slice::key_spots::dungeon_pick(&d, "Small Key (Forest Temple)").unwrap().pack;
        assert!(cs[0].names.contains(&pack), "{:?} {pack}", cs[0].names);
    }

    #[test]
    fn a_boss_key_at_a_skulltula_named_only_by_skull_names_gets_its_texts_and_credit() {
        let d: Data = Data::load().unwrap();
        let extra: Vec<&str> = crate::slice::skull_names::extra(&d);
        assert!(extra.contains(&"Colossus GS Hill"), "{extra:?}");
        for loc in extra {
            assert!(d.cat.by_name(loc).is_none(), "{loc} has a catalog row now");
            let m: std::collections::BTreeMap<String, String> = [(loc.to_string(), "Boss Key (Spirit Temple)".to_string())].into_iter().collect();
            let seed: crate::settings::seed::SeedFile = crate::settings::seed::SeedFile::new("s", &crate::settings::Settings::default(), "g", m).unwrap();
            let cs: Vec<KeyCredit> = key_credits(&d, &seed);
            assert_eq!(cs.len(), 1, "{loc}");
            let hang: String = crate::slice::key_spots::dungeon_pick(&d, "Boss Key (Spirit Temple)").unwrap().hang();
            assert!(cs[0].names.contains(&hang), "{loc} {:?} {hang}", cs[0].names);
            assert_eq!(cs[0].pack.map(|p| p.kind), Some(crate::dungeon_packs::Kind::Boss), "{loc}");
            assert!(crate::dungeon_packs::credits(&d, &seed).contains_key(&hang), "{loc}");
        }
    }
}
