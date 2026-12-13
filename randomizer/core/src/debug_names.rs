use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::Path as P;

use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Case, Cont, Entry, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::dungeon_credit::{action_slot, idx, push, query_slot, set_bool, talk, HOLDER, SET, TALK, TALKER};
use crate::dungeon_text::{FILE, FILE_ID};
use crate::error::{Error as E, Res};
use crate::msbt::{self, Msbt};
use crate::placement::hash_of;
use crate::progressive::{add_children, add_rows, Size, ANALYZED_TABLE, SETTING_TABLE};
use crate::romfs::Romfs;
use crate::sarc;
use crate::slice::data::Data;
use crate::staging::Out;
use crate::story_skip::{stage_late, stage_late_file};

pub const NUM: u16 = 142;
pub const SETTING: &str = "debug_location_names";
pub const NOTE: &str = "Debug: chests, NPC, song and event rewards, Gold Skulltulas and items on the ground show their location name in a text box after the item get. Items on the ground need a button press, and placed items missing from the location list say so.";
const PREFIX: &str = "OOTRR_Dbg_";
const ENTRY_PREFIX: &str = "Dbg_";
const LINE_PREFIX: &str = "OOTRR_DbgLoc_";
const FLOW_PREFIX: &str = "OOTRR_DbgFlow_";
const CHEST: &str = "Obj_TBox";
const EVENT: &str = "GetEventName";
const DROP: &str = "Drop__DropActor";
const CHART: &str = "FlowchartFileName";
const ENTRY: &str = "EntryPointName";
const ROW_ID: &str = "__RowId";
const KIDS: &str = "ChildEventList";
const GET_FLOW: &str = "GetPouchContent";
const WINDOW_PREFIX: &str = "OpenGetWindow";
const SWEEP: &str = "OOTRRDbgSweep";
const ADD_FLOWS: [&str; 2] = ["Dm_SY_Get", "Dm_SY_Get_WithoutPlayer"];
const WAIT: &str = "EventWait";
const WAITER: &str = "EventSystemActor";
const ADD_DELAY: i32 = 5;
const SWEEP_MISS: &str = "OOTRRDbgMiss";
const WAITING: &str = "OOTRRDbgWait";
const TAG_ASK: &str = "EventQueryCheckTagOnPouchActor";
const TOKEN_TAG: u32 = 3;
const TAG_CASES: u32 = 16;
pub const MISS_SPAWN: &str = "OOTRR_DbgMiss_Spawned";
const MISS_SPAWN_TEXT: &str = "Not in database
not placed in a scene";
const SKULL_KIND: &str = "gs";
const ASK_BOOL: &str = "EventQueryIsGameDataBool";
const SCRUB_FLOW: &str = "Enemy_Scrub_Business_Common";
/// The Death Mountain Crater scrub's sold flag write (event 326), reached from his row
/// (Enemy_Scrub_Business_Heart_02) only after his sale set ScrubBusiness_BuySuccess.
const DMC_SOLD: &str = "Event576";
pub const PICK: &str = "OOTRRDbgPick";
const PICK_TEMPLATE: &str = "UI_MessageTargetActorName";
const ASK_TEXT: &str = "EventQueryIsGameDataString64";
const SET_TEXT: &str = "EventTriggerSetGameDataString64";
const ADD_OWN: &str = "EventTriggerAddOwnToPouch";
const OWN_LINK: &str = "QueryGenericGetOwnActorLink";
const ACTOR_NAME: &str = "QueryGenericGetActorName";
const SET_STRING: &str = "OneShotSetNonStructGameDataString64";
const GLOBAL_AI: &str = "Pack/AI.Global.Product.111.pack.zs";
const PICKUP_KINDS: [&str; 4] = ["freestanding", "heart", "bossheart", "key"];
const MISS_PREFIX: &str = "OOTRR_DbgMiss_";
const GET_TYPE: &str = "GetType";
const GET_MEDIUM: &str = "Medium";
const ITEM_KINDS: [&str; 32] = [
    "Obj_Armor_Goron",
    "Obj_Armor_Zora",
    "Obj_ArrowBundle_Large",
    "Obj_ArrowBundle_Medium",
    "Obj_ArrowBundle_Small",
    "Obj_Bomb",
    "Obj_Bombchu",
    "Obj_DekuNut",
    "Obj_DekuSeed",
    "Obj_DekuStick",
    "Obj_Dungeon_SmallKey",
    "Obj_Dungeon_SmallKey_GerudoFortress_01",
    "Obj_Dungeon_SmallKey_GerudoFortress_02",
    "Obj_Dungeon_SmallKey_GerudoFortress_03",
    "Obj_Dungeon_SmallKey_GerudoFortress_04",
    "Obj_GerudoValley_Heart_Piece",
    "Obj_Heart",
    "Obj_Heart_Container",
    "Obj_Heart_InWater",
    "Obj_Heart_Piece",
    "Obj_Heart_Piece_Digging_Hole",
    "Obj_Heart_Shootable",
    "Obj_MagicJar_Large",
    "Obj_MagicJar_Small",
    "Obj_Rupee_Blue",
    "Obj_Rupee_Gold",
    "Obj_Rupee_Green",
    "Obj_Rupee_Purple",
    "Obj_Rupee_Red",
    "Obj_ScrubBusinessSeed",
    "Obj_Shield_Deku",
    "Obj_Shield_Hylian",
];
const DONE: &str = "OOTRRDbgDone";
const PRESS_FROM: &str = "Obj_Heart_Piece";
const AUTO_CLIENT: &str = "Auto_Item_Catch";
const PRESS_CLIENTS: [&str; 2] = ["Attention/ClientParam/Item_Catch.game__attention__ClientParam", "Attention/ClientParam/LookOnly_High_Medium.game__attention__ClientParam"];

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Wrap {
    pub loc: usize,
    pub old: String,
    pub id: String,
    pub entry: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub stem: String,
    pub entry: String,
}

pub fn line_label(loc: usize) -> String {
    format!("{LINE_PREFIX}{loc}")
}

pub fn line_id(loc: usize) -> String {
    format!("{FILE_ID}:{}", line_label(loc))
}

pub fn flow_label(loc: usize) -> String {
    format!("{FLOW_PREFIX}{loc}")
}

pub fn flow_id(loc: usize) -> String {
    format!("{FILE_ID}:{}", flow_label(loc))
}

pub fn scene_line(d: &Data, loc: &str) -> Option<String> {
    d.flow.locs.iter().position(|l| l.name == loc).map(flow_id)
}

fn current(rf: &mut Romfs, more: &[Out], work: &P, path: &str) -> Res<Vec<u8>> {
    if let Some(o) = more.iter().find(|o| o.path == path) {
        return rf.zs.decompress(&o.z);
    }
    let at = path.split('/').fold(work.to_path_buf(), |a, s| a.join(s));
    let out: Res<Vec<u8>> = match fs::read(&at) {
        Ok(z) => rf.zs.decompress(&z),
        Err(_) => rf.read_zs(path),
    };
    out.map_err(|e| E::Msg(format!("debug names: {path}: {e}")))
}

fn text<'a>(n: &'a Node, k: &str) -> &'a str {
    n.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

fn actors(y: &mut Byml) -> Option<&mut Vec<Node>> {
    y.root.get_mut("Actors")?.as_arr_mut()
}

pub fn chest_event(a: &Node) -> Option<String> {
    let g: &str = text(a, "Gyaml");
    if !g.starts_with(CHEST) {
        return None;
    }
    let d: &Node = a.get("Dynamic")?;
    d.get(DROP)?;
    let ev: &str = d.get(EVENT).and_then(|v| v.as_str()).unwrap_or("");
    Some(if ev.is_empty() { Size::of_gyaml(g).template().to_string() } else { ev.to_string() })
}

pub fn row_of(y: &Byml, id: &str) -> Option<Row> {
    let r: &Node = y.root.as_arr()?.iter().find(|r| text(r, ROW_ID) == id)?;
    let chart: &str = text(r, CHART);
    let stem: &str = chart.rsplit('/').next()?.strip_suffix(".evfc")?;
    Some(Row { stem: stem.to_string(), entry: text(r, ENTRY).to_string() })
}

pub fn parents(y: &Byml, ws: &[Wrap]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let Some(rows) = y.root.as_arr() else { return out };
    for r in rows {
        let Some(kids) = r.get(KIDS).and_then(|k| k.as_arr()) else { continue };
        for w in ws {
            if kids.iter().any(|k| k.as_str() == Some(w.old.as_str())) {
                out.push((text(r, ROW_ID).to_string(), w.id.clone()));
            }
        }
    }
    out
}

fn has_row(y: &Byml, id: &str) -> bool {
    y.root.as_arr().is_some_and(|a| a.iter().any(|r| text(r, ROW_ID) == id))
}

fn next_of(k: &Kind) -> Vec<u16> {
    match k {
        Kind::Action { next, .. } | Kind::Join { next } | Kind::Sub { next, .. } => vec![*next],
        Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => cases.iter().map(|c| c.ev).collect(),
        Kind::Fork { join, forks } => forks.iter().copied().chain([*join]).collect(),
        Kind::Label { .. } => Vec::new(),
    }
}

pub fn args_from(f: &Flow, main: u16) -> BS<String> {
    let mut out: BS<String> = BS::new();
    let mut seen: BS<u16> = BS::new();
    let mut todo: Vec<u16> = vec![main];
    while let Some(i) = todo.pop() {
        if i == NONE || !seen.insert(i) {
            continue;
        }
        let Some(e) = f.events.get(usize::from(i)) else { continue };
        if let Some(c) = e.kind.params() {
            for (_, v) in &c.items {
                if let Val::Arg(a) = v {
                    out.insert(a.clone());
                }
            }
        }
        todo.extend(next_of(&e.kind));
    }
    out
}

pub fn wrap_flow(b: &mut Bf, stem: &str, ws: &[(&Wrap, &Row)]) -> Res<()> {
    let f: &mut Flow = match b.flows.iter().position(|f| f.name == stem) {
        Some(i) => &mut b.flows[i],
        None => b.flows.first_mut().ok_or_else(|| E::Msg(format!("debug names: {stem} has no flow")))?,
    };
    for (w, r) in ws {
        if f.entries.iter().any(|e| e.name == w.entry) {
            continue;
        }
        let (vars, pad, main) = {
            let e: &Entry = f.entries.iter().find(|e| e.name == r.entry).ok_or_else(|| E::Msg(format!("debug names: {stem} has no entry {}", r.entry)))?;
            (e.vars.clone(), e.pad, e.main)
        };
        let args: BS<String> = args_from(f, main);
        let params: Option<Cont> = if args.is_empty() { None } else { Some(Cont { items: args.iter().map(|a| (a.clone(), Val::Arg(a.clone()))).collect() }) };
        let (t, say): (u16, u16) = action_slot(f, TALKER, TALK)?;
        let at: u16 = idx(f.events.len())?;
        push(f, Kind::Sub { next: at + 1, params, flow: String::new(), entry: r.entry.clone() })?;
        push(f, Kind::Action { next: NONE, actor: t, act: say, params: Some(talk(line_id(w.loc))) })?;
        f.entries.push(Entry { name: w.entry.clone(), subs: vec![at], vars, main: at, pad });
    }
    Ok(())
}

pub fn put_lines(raw: &[u8], lines: &BM<String, String>) -> Res<Vec<u8>> {
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let e: &sarc::Entry = sarc::get(&es, FILE).ok_or_else(|| E::Msg(format!("the language archive has no {FILE}")))?;
    let mut m: Msbt = msbt::parse(&e.data)?;
    for (label, name) in lines {
        let t = msbt::from_markup(&format!("[{name}]"))?;
        m.put_tokens(label, &t)?;
    }
    sarc::set(&mut es, FILE, m.write()?);
    sarc::write(&es)
}

pub fn stage(rf: &mut Romfs, d: &Data, work: &P, more: &mut Vec<Out>) -> Res<usize> {
    let mut by_file: BM<String, BM<u64, usize>> = BM::new();
    for (i, l) in d.cat.locs.iter().enumerate() {
        for r in &l.refs {
            for f in &r.files {
                by_file.entry(f.clone()).or_default().insert(r.hash, i);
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
            let Some(i) = want.get(&h) else { continue };
            if let Some(ev) = chest_event(a) {
                found.entry(f.clone()).or_default().push((h, *i, ev));
            }
        }
    }
    let pairs: BS<(usize, String)> = found.values().flatten().map(|(_, i, ev)| (*i, ev.clone())).collect();
    if pairs.is_empty() {
        return Ok(0);
    }
    let wraps: Vec<Wrap> = pairs.iter().enumerate().map(|(n, (i, ev))| Wrap { loc: *i, old: ev.clone(), id: format!("{PREFIX}{n}"), entry: format!("{ENTRY_PREFIX}{n}") }).collect();
    let id_of: BM<(usize, String), String> = wraps.iter().map(|w| ((w.loc, w.old.clone()), w.id.clone())).collect();
    let table: Byml = Byml::parse(&current(rf, more, work, SETTING_TABLE)?)?;
    let mut rows: Vec<(&Wrap, Row)> = Vec::new();
    for w in &wraps {
        let r: Row = row_of(&table, &w.old).ok_or_else(|| E::Msg(format!("debug names: the event table has no {} row for {}", w.old, d.cat.locs[w.loc].name)))?;
        rows.push((w, r));
    }
    let mut by_flow: BM<String, Vec<(&Wrap, &Row)>> = BM::new();
    for (w, r) in &rows {
        by_flow.entry(r.stem.clone()).or_default().push((w, r));
    }
    for (stem, ws) in &by_flow {
        stage_late(rf, more, work, stem, |b| wrap_flow(b, stem, ws))?;
    }
    for t in [SETTING_TABLE, ANALYZED_TABLE] {
        let analyzed: bool = t == ANALYZED_TABLE;
        stage_late_file(rf, more, work, t, |raw: &[u8]| {
            let mut y: Byml = Byml::parse(raw)?;
            for w in &wraps {
                if analyzed && !has_row(&y, &w.old) {
                    continue;
                }
                add_rows(&mut y, &w.old, &[(w.id.clone(), if analyzed { None } else { Some(w.entry.clone()) })])?;
            }
            if analyzed {
                let kids: Vec<(String, String)> = parents(&y, &wraps);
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
                    let Some((_, i, ev)) = hits.iter().find(|x| x.0 == h) else { continue };
                    let Some(id) = id_of.get(&(*i, ev.clone())) else { continue };
                    if let Some(dy) = a.get_mut("Dynamic") {
                        dy.set(EVENT, Node::Str(id.clone()));
                    }
                }
            }
            y.write()
        })?;
    }
    let lines: BM<String, String> = wraps.iter().map(|w| (line_label(w.loc), d.cat.locs[w.loc].name.clone())).collect();
    for l in crate::hints::languages(rf)? {
        stage_late_file(rf, more, work, &l, |raw: &[u8]| put_lines(raw, &lines))?;
    }
    Ok(found.values().map(|v| v.len()).sum())
}

fn say_after(f: &mut Flow, at: usize, id: String) -> Res<bool> {
    let then: u16 = match &f.events[at].kind {
        Kind::Action { next, .. } | Kind::Sub { next, .. } => *next,
        _ => return Ok(false),
    };
    let (t, say): (u16, u16) = action_slot(f, TALKER, TALK)?;
    let n: u16 = push(f, Kind::Action { next: then, actor: t, act: say, params: Some(talk(id)) })?;
    match &mut f.events[at].kind {
        Kind::Action { next, .. } | Kind::Sub { next, .. } => *next = n,
        _ => {}
    }
    Ok(true)
}

fn say_before(f: &mut Flow, at: usize, id: String) -> Res<()> {
    let (t, say): (u16, u16) = action_slot(f, TALKER, TALK)?;
    let w: u16 = idx(at)?;
    before(f, at, Kind::Action { next: w, actor: t, act: say, params: Some(talk(id)) })?;
    Ok(())
}

/// Puts `k` right before event `at`, on every way into it.
pub fn before(f: &mut Flow, at: usize, k: Kind) -> Res<u16> {
    let w: u16 = idx(at)?;
    let n: u16 = push(f, k)?;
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
    Ok(n)
}

pub fn hook(b: &mut Bf, event: &str, id: &str) -> Res<bool> {
    for f in b.flows.iter_mut() {
        let Some(at) = f.events.iter().position(|e| e.name == event) else { continue };
        if !say_after(f, at, id.to_string())? {
            say_before(f, at, id.to_string())?;
        }
        return Ok(true);
    }
    Ok(false)
}

pub fn stage_flows(rf: &mut Romfs, d: &Data, work: &P, late: &mut Vec<Out>, scenes: &BS<&str>, sales: &[(String, String)]) -> Res<Vec<String>> {
    let mut missed: Vec<String> = Vec::new();
    let mut by_file: BM<String, Vec<(String, String)>> = BM::new();
    for (i, l) in d.flow.locs.iter().enumerate() {
        if scenes.contains(l.name.as_str()) {
            continue;
        }
        if sales.iter().any(|(_, loc)| loc == &l.name) {
            continue;
        }
        let mut grants: Vec<&crate::flow_locations::Edit> = l.edits.iter().filter(|e| e.role == "grant").collect();
        if grants.is_empty() {
            grants = l.edits.iter().filter(|e| e.role == "offer").collect();
        }
        if grants.is_empty() {
            missed.push(l.name.clone());
            continue;
        }
        for e in grants {
            for f in std::iter::once(&e.file).chain(e.also.iter()) {
                let stem: String = f.trim_end_matches(".bfevfl").to_string();
                by_file.entry(stem).or_default().push((e.event.clone(), flow_id(i)));
            }
        }
    }
    for (stem, hs) in &by_file {
        let path: String = format!("Event/EventFlow/{stem}.bfevfl.zs");
        let staged: bool = late.iter().any(|o| o.path == path) || path.split('/').fold(work.to_path_buf(), |a, s| a.join(s)).is_file();
        if !staged && !rf.has(&path)? {
            missed.extend(hs.iter().map(|(ev, _)| format!("{stem}:{ev}")));
            continue;
        }
        let mut found: Vec<bool> = Vec::new();
        stage_late(rf, late, work, stem, |b| {
            for (ev, id) in hs {
                found.push(hook(b, ev, id)?);
            }
            Ok(())
        })?;
        for ((ev, _), ok) in hs.iter().zip(found) {
            if !ok {
                missed.push(format!("{stem}:{ev}"));
            }
        }
    }
    if !sales.is_empty() {
        let mut found: Vec<bool> = Vec::new();
        stage_late(rf, late, work, SCRUB_FLOW, |b| {
            for (entry, loc) in sales {
                let i: Option<usize> = d.flow.locs.iter().position(|l| &l.name == loc);
                found.push(match i {
                    Some(i) => hook_sale(b, entry, &flow_id(i))?,
                    None => false,
                });
            }
            Ok(())
        })?;
        for ((_, loc), ok) in sales.iter().zip(found) {
            if !ok {
                missed.push(loc.clone());
            }
        }
    }
    let lines: BM<String, String> = d.flow.locs.iter().enumerate().map(|(i, l)| (flow_label(i), l.name.clone())).collect();
    for l in crate::hints::languages(rf)? {
        stage_late_file(rf, late, work, &l, |raw: &[u8]| put_lines(raw, &lines))?;
    }
    Ok(missed)
}

pub fn skull_flag(h: u64) -> String {
    format!("IsGoldSkullDead.IsGoldSkullDead_{h}")
}

pub fn shown_flag(h: u64) -> String {
    format!("OOTRRDbgGs_{h}")
}

/// Every skulltula hash with the catalog row whose name it shows. A `skull_names.json` row wins
/// over the catalog hash of its name, as it does where the token's item is placed
/// (`skull_names::hashes`), so the box names the location whose item the skulltula drops.
pub fn skulls(d: &Data) -> Vec<(u64, usize)> {
    let mut out: Vec<(u64, usize)> = Vec::new();
    let named = d.cat.locs.iter().enumerate().filter(|(_, l)| l.kind == SKULL_KIND).map(|(i, l)| (i, l.name.as_str()));
    let extra = crate::slice::skull_names::extra(d).into_iter().filter_map(|n| d.cat.locs.iter().position(|l| l.name == n).map(|i| (i, n)));
    for (i, n) in named.chain(extra) {
        for h in crate::slice::skull_names::hashes(d, n) {
            if !out.iter().any(|x| x.0 == h) {
                out.push((h, i));
            }
        }
    }
    out
}

fn row_hash(r: &Node) -> Option<u32> {
    match r.get("Hash") {
        Some(Node::U32(h)) => Some(*h),
        _ => None,
    }
}

pub fn add_shown(raw: &[u8], gs: &[(u64, usize)]) -> Res<(Vec<u8>, Vec<u64>)> {
    let mut y: Byml = Byml::parse(raw)?;
    let list: &mut Vec<Node> = y.root.get_mut("Data").and_then(|d| d.get_mut("Bool")).and_then(|b| b.as_arr_mut()).ok_or(E::Format("debug names: the game data list has no Bool table"))?;
    let have: BS<u32> = list.iter().filter_map(row_hash).collect();
    let mut added: Vec<u64> = Vec::new();
    for (h, _) in gs {
        let k: u32 = crate::flags::hash_name(&skull_flag(*h));
        let Some(base) = list.iter().find(|r| row_hash(r) == Some(k)).cloned() else { continue };
        let n: u32 = crate::flags::hash_name(&shown_flag(*h));
        if have.contains(&n) {
            return Err(E::Msg(format!("debug names: the flag {} clashes with a game flag", shown_flag(*h))));
        }
        let mut r: Node = base;
        r.set("Hash", Node::U32(n));
        r.set("DefaultValue", Node::Bool(false));
        list.push(r);
        added.push(*h);
    }
    Ok((y.write()?, added))
}

fn ask(f: &mut Flow, name: &str, yes: u16, no: u16) -> Res<Kind> {
    let (a, q): (u16, u16) = crate::start_state::query_slot(f, "GameDataActor", ASK_BOOL)?;
    Ok(Kind::Switch {
        actor: a,
        query: q,
        cases: vec![Case { val: 0, ev: yes }, Case { val: 1, ev: no }],
        params: Some(Cont { items: vec![("GameDataName".to_string(), Val::Str(name.to_string())), ("Index".to_string(), Val::Int(-1))] }),
    })
}

pub fn add_sweep(b: &mut Bf, gs: &[(u64, usize)], picks: &[(String, String)]) -> Res<usize> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == GET_FLOW).ok_or(E::Format("debug names: GetPouchContent has no flow"))?;
    if f.entries.iter().any(|e| e.name == SWEEP) || (gs.is_empty() && picks.is_empty()) {
        return Ok(0);
    }
    let pad: u16 = f.entries.first().map(|e| e.pad).unwrap_or(0);
    let base: usize = f.events.len();
    let (ta, ts): (u16, u16) = action_slot(f, TALKER, TALK)?;
    let (sa, ss): (u16, u16) = action_slot(f, HOLDER, SET)?;
    let tail: usize = base + 4 * gs.len() + 3 * picks.len();
    for (k, (h, i)) in gs.iter().enumerate() {
        let at: usize = base + 4 * k;
        let after: u16 = idx(at + 4)?;
        let dead: Kind = ask(f, &skull_flag(*h), idx(at + 1)?, after)?;
        let seen: Kind = ask(f, &shown_flag(*h), after, idx(at + 2)?)?;
        push(f, dead)?;
        push(f, seen)?;
        push(f, Kind::Action { next: idx(at + 3)?, actor: ta, act: ts, params: Some(talk(line_id(*i))) })?;
        push(f, Kind::Action { next: after, actor: sa, act: ss, params: Some(set_bool(shown_flag(*h))) })?;
    }
    let (qa, qt): (u16, u16) = crate::start_state::query_slot(f, HOLDER, ASK_TEXT)?;
    let (_, st): (u16, u16) = action_slot(f, HOLDER, SET_TEXT)?;
    let text_of = |v: &str| -> Cont { Cont { items: vec![("GameDataName".to_string(), Val::Str(PICK.to_string())), ("Index".to_string(), Val::Int(-1)), ("Value".to_string(), Val::Str(v.to_string()))] } };
    for (k, (name, label)) in picks.iter().enumerate() {
        let at: usize = base + 4 * gs.len() + 3 * k;
        let after: u16 = idx(at + 3)?;
        push(f, Kind::Switch { actor: qa, query: qt, cases: vec![Case { val: 0, ev: idx(at + 1)? }, Case { val: 1, ev: after }], params: Some(text_of(name)) })?;
        push(f, Kind::Action { next: idx(at + 2)?, actor: qa, act: st, params: Some(text_of(DONE)) })?;
        push(f, Kind::Action { next: after, actor: ta, act: ts, params: Some(talk(format!("{FILE_ID}:{label}"))) })?;
    }
    let (wa, wt): (u16, u16) = wait_slot(f)?;
    if push(f, Kind::Action { next: NONE, actor: wa, act: wt, params: Some(wait(0)) })? != idx(tail)? {
        return Err(E::Format("debug names: the sweep events are out of order"));
    }
    f.entries.push(Entry { name: SWEEP.to_string(), subs: Vec::new(), vars: Vec::new(), main: idx(base)?, pad });
    let m: usize = f.events.len();
    push(f, Kind::Switch { actor: qa, query: qt, cases: vec![Case { val: 0, ev: NONE }, Case { val: 1, ev: idx(m + 1)? }], params: Some(text_of(DONE)) })?;
    push(f, Kind::Switch { actor: qa, query: qt, cases: vec![Case { val: 0, ev: NONE }, Case { val: 1, ev: idx(m + 2)? }], params: Some(text_of(WAITING)) })?;
    push(f, Kind::Action { next: idx(m + 3)?, actor: ta, act: ts, params: Some(talk(format!("{FILE_ID}:{MISS_SPAWN}"))) })?;
    push(f, Kind::Action { next: NONE, actor: qa, act: st, params: Some(text_of(DONE)) })?;
    f.entries.push(Entry { name: SWEEP_MISS.to_string(), subs: Vec::new(), vars: Vec::new(), main: idx(m)?, pad });
    let starts: Vec<u16> = f.entries.iter().filter(|e| e.name.starts_with(WINDOW_PREFIX)).map(|e| e.main).collect();
    let mut seen: BS<u16> = BS::new();
    let mut todo: Vec<u16> = starts;
    let mut ends: Vec<u16> = Vec::new();
    while let Some(i) = todo.pop() {
        if i == NONE || usize::from(i) >= base || !seen.insert(i) {
            continue;
        }
        let k: &Kind = &f.events[usize::from(i)].kind;
        let nx: Vec<u16> = next_of(k);
        if matches!(k, Kind::Action { .. } | Kind::Sub { .. } | Kind::Join { .. } | Kind::Switch { .. } | Kind::SubSwitch { .. }) && nx.contains(&NONE) {
            ends.push(i);
        }
        todo.extend(nx);
    }
    let mut n: usize = 0;
    for i in ends {
        let call: u16 = push(f, Kind::Sub { next: NONE, params: None, flow: String::new(), entry: SWEEP.to_string() })?;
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

fn reach(f: &Flow, from: u16) -> BS<u16> {
    let mut seen: BS<u16> = BS::new();
    let mut todo: Vec<u16> = vec![from];
    while let Some(i) = todo.pop() {
        if i == NONE || usize::from(i) >= f.events.len() || !seen.insert(i) {
            continue;
        }
        todo.extend(next_of(&f.events[usize::from(i)].kind));
    }
    seen
}

pub fn wait_slot(f: &mut Flow) -> Res<(u16, u16)> {
    match f.actors.iter().find(|a| a.sub.is_empty() && a.actions.iter().any(|x| x == WAIT)) {
        Some(a) => {
            let who: String = a.name.clone();
            action_slot(f, &who, WAIT)
        }
        None => action_slot(f, WAITER, WAIT),
    }
}

pub fn wait(frames: i32) -> Cont {
    Cont { items: vec![("IsWaitEnd".to_string(), Val::Bool(1)), ("Frames".to_string(), Val::Int(frames))] }
}

pub fn sweep_after_add(b: &mut Bf) -> Res<usize> {
    let mut n: usize = 0;
    for f in b.flows.iter_mut() {
        let Some((ai, a)) = f.actors.iter().enumerate().find(|(_, a)| a.actions.iter().any(|x| x == ADD_OWN)) else { continue };
        let Some(add) = a.actions.iter().position(|x| x == ADD_OWN) else { continue };
        let adder: String = a.name.clone();
        let (who, what): (u16, u16) = (idx(ai)?, idx(add)?);
        if f.events.iter().any(|e| matches!(&e.kind, Kind::Sub { entry, .. } if entry == SWEEP)) {
            continue;
        }
        let sites: Vec<usize> = f.events.iter().enumerate().filter(|(_, e)| matches!(e.kind, Kind::Action { actor, act, .. } if actor == who && act == what)).map(|(i, _)| i).collect();
        let (wa, wt): (u16, u16) = wait_slot(f)?;
        let (ga, gt): (u16, u16) = crate::start_state::query_slot(f, &adder, TAG_ASK)?;
        let (ha, hs): (u16, u16) = action_slot(f, HOLDER, SET_TEXT)?;
        let reset: Cont = Cont { items: vec![("GameDataName".to_string(), Val::Str(PICK.to_string())), ("Index".to_string(), Val::Int(-1)), ("Value".to_string(), Val::Str(WAITING.to_string()))] };
        for at in sites {
            let then: u16 = match &f.events[at].kind {
                Kind::Action { next, .. } => *next,
                _ => continue,
            };
            let owners: Vec<usize> = f.entries.iter().enumerate().filter(|(_, e)| reach(f, e.main).contains(&idx(at).unwrap_or(NONE))).map(|(j, _)| j).collect();
            let miss: u16 = push(f, Kind::Sub { next: then, params: None, flow: GET_FLOW.to_string(), entry: SWEEP_MISS.to_string() })?;
            let cases: Vec<Case> = (0..TAG_CASES).map(|v| Case { val: v, ev: if v == TOKEN_TAG { then } else { miss } }).collect();
            let tag: u16 = push(f, Kind::Switch { actor: ga, query: gt, cases, params: None })?;
            let call: u16 = push(f, Kind::Sub { next: tag, params: None, flow: GET_FLOW.to_string(), entry: SWEEP.to_string() })?;
            let hold: u16 = push(f, Kind::Action { next: call, actor: wa, act: wt, params: Some(wait(ADD_DELAY)) })?;
            if let Kind::Action { next, .. } = &mut f.events[at].kind {
                *next = hold;
            }
            before(f, at, Kind::Action { next: idx(at)?, actor: ha, act: hs, params: Some(reset.clone()) })?;
            for j in owners {
                f.entries[j].subs.push(call);
                f.entries[j].subs.push(miss);
            }
            n += 1;
        }
    }
    Ok(n)
}

pub fn add_pick_flag(raw: &[u8]) -> Res<Vec<u8>> {
    add_text_flag(raw, PICK)
}

pub fn add_text_flag(raw: &[u8], flag: &str) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let list: &mut Vec<Node> = y.root.get_mut("Data").and_then(|d| d.get_mut("String64")).and_then(|b| b.as_arr_mut()).ok_or(E::Format("debug names: the game data list has no String64 table"))?;
    let k: u32 = crate::flags::hash_name(PICK_TEMPLATE);
    let n: u32 = crate::flags::hash_name(flag);
    if !list.iter().any(|r| row_hash(r) == Some(n)) {
        let mut r: Node = list.iter().find(|r| row_hash(r) == Some(k)).cloned().ok_or(E::Format("debug names: the game data list has no UI_MessageTargetActorName row"))?;
        r.set("Hash", Node::U32(n));
        r.set("DefaultValue", Node::Str(String::new()));
        list.push(r);
    }
    y.write()
}

fn ptr_class(a: &crate::ainb::Ainb, el: usize) -> Option<String> {
    let st: usize = a.params.get(el)?.ioe[5][2] as usize;
    let rec: &[u8] = a.outs[5].get(st * 8..st * 8 + 8)?;
    let o: u32 = u32::from_le_bytes([rec[4], rec[5], rec[6], rec[7]]);
    a.pool.get(o).map(|x| x.to_string())
}

pub fn patch_pick(raw: &[u8], tag: &str) -> Res<Option<Vec<u8>>> {
    patch_pick_as(raw, tag, PICK, false)
}

/// Writes the name of the actor a pickup adds to the pouch into the String64 flag `flag` at every
/// EventTriggerAddOwnToPouch handler: its instance name (the banc Name), or with `class_name` its
/// actor name (its class, which a Gold Skulltula drop spawned at run time also has).
pub fn patch_pick_as(raw: &[u8], tag: &str, flag: &str, class_name: bool) -> Res<Option<Vec<u8>>> {
    use crate::ainb::build::Spec;
    use crate::ainb::{audit, Ainb, Plug};
    let mut a: Ainb = Ainb::parse(raw)?;
    let sites: Vec<usize> = a.find_els(ADD_OWN);
    if sites.is_empty() || a.find_els(SET_STRING).iter().any(|&i| a.in_str(i, "GameDataFullName") == Some(flag)) {
        return Ok(None);
    }
    let class: String = a.find_els(OWN_LINK).into_iter().find_map(|i| ptr_class(&a, i)).ok_or_else(|| E::Msg(format!("debug names: {tag} has no actor link to copy")))?;
    for (n, site) in sites.into_iter().enumerate() {
        let kid: usize = {
            let p = &a.params[site];
            p.plugs.get(p.pl[2][1] as usize).map(|x| x.a as usize).ok_or_else(|| E::Msg(format!("debug names: the add handler in {tag} has no body")))?
        };
        if a.el_type(kid) != 3 {
            return Err(E::Msg(format!("debug names: the add handler in {tag} is not a parallel")));
        }
        let seed: String = if flag == PICK { format!("ootrr debug pick {tag} {n}") } else { format!("ootrr {flag} pick {tag} {n}") };
        let s1: String = format!("{seed} link");
        let s2: String = format!("{seed} name");
        let s3: String = format!("{seed} set");
        let link: usize = a.add_node(&Spec::query(OWN_LINK, &s1).out_ptr("Actor", &class))?;
        let q: Spec = Spec::query(ACTOR_NAME, &s2).linked_ptr("Actor", &class, link).spare(3, "ActorFileName");
        let q: Spec = if class_name { q.spare(3, "ActorInstanceName").out(3, "ActorName") } else { q.out(3, "ActorInstanceName").spare(3, "ActorName") };
        let out_at: i16 = if class_name { 2 } else { 1 };
        let name: usize = a.add_node(&q)?;
        let key: Vec<u8> = a.pool.add(flag).to_le_bytes().to_vec();
        let set: usize = a.add_node(
            &Spec::node(SET_STRING, &s3)
                .prop(1, "ExecuteEveryFrame", vec![0; 4])
                .constant(0, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
                .constant(3, "GameDataFullName", key)
                .linked(3, "Value", name, out_at),
        )?;
        let at: usize = a.params[kid].pl[2][0] as usize;
        let nm: u32 = a.pool.add("");
        a.params[kid].add_plug(2, at, Plug { a: set as u32, b: nm, extra: Vec::new() })?;
    }
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("debug names: {tag}: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out {
        return Err(E::Msg(format!("debug names: {tag} does not read back")));
    }
    Ok(Some(out))
}

fn work_path(f: &str) -> String {
    format!("Work/{f}.gyml")
}

pub fn press(es: &mut Vec<sarc::Entry>, clients: &[sarc::Entry]) -> Res<bool> {
    let mut hit: bool = false;
    for e in es.iter_mut().filter(|e| e.name.contains("AttentionSenderParam/") && e.name.ends_with(".bgyml")) {
        let mut y: Byml = Byml::parse(&e.data)?;
        let auto: bool = y.root.get("ClientList").and_then(|l| l.as_arr()).is_some_and(|l| l.iter().any(|c| c.as_str().is_some_and(|s| s.contains(AUTO_CLIENT))));
        if !auto {
            continue;
        }
        y.root.set("ClientList", Node::Arr(PRESS_CLIENTS.iter().map(|c| Node::Str(work_path(c))).collect()));
        e.data = y.write()?;
        hit = true;
    }
    if hit {
        for c in clients {
            if sarc::get(es, &c.name).is_none() {
                es.push(c.clone());
            }
        }
    }
    let pressed: bool = es.iter().filter(|e| e.name.contains("AttentionSenderParam/") && e.name.ends_with(".bgyml")).any(|e| Byml::parse(&e.data).ok().and_then(|y| y.root.get("ClientList").and_then(|l| l.as_arr()).map(|l| l.iter().any(|c| c.as_str().is_some_and(|s| s.contains("/Item_Catch."))))).unwrap_or(false));
    if !pressed {
        return Ok(hit);
    }
    for e in es.iter_mut().filter(|e| e.name.contains("PouchContentParam/") && e.name.ends_with(".bgyml")) {
        let mut y: Byml = Byml::parse(&e.data)?;
        let want: [(&str, bool); 3] = [("DefaultAutoGet", false), ("PlayGetEventManyTimes", true), ("IsPlayGetEventPouchMax", true)];
        let typed: bool = y.root.get(GET_TYPE).is_some();
        if typed && want.iter().all(|(k, v)| y.root.get(k) == Some(&Node::Bool(*v))) {
            continue;
        }
        for (k, v) in want {
            y.root.set(k, Node::Bool(v));
        }
        if !typed {
            y.root.set(GET_TYPE, Node::U32(crate::flags::hash_name(GET_MEDIUM)));
        }
        e.data = y.write()?;
        hit = true;
    }
    Ok(hit)
}

pub fn unpress(es: &mut [sarc::Entry], stock: &[sarc::Entry]) -> Res<()> {
    let mut pressed: Vec<sarc::Entry> = stock.to_vec();
    press(&mut pressed, &[])?;
    for (s, p) in stock.iter().zip(&pressed).filter(|(s, p)| s.data != p.data) {
        if let Some(e) = es.iter_mut().find(|e| e.name == s.name && e.data == p.data) {
            e.data = s.data.clone();
        }
    }
    Ok(())
}

pub fn press_clients(rf: &mut Romfs) -> Res<Vec<sarc::Entry>> {
    let raw: Vec<u8> = rf.read_zs(&crate::pickup_pack::pack_of(PRESS_FROM))?;
    let es: Vec<sarc::Entry> = sarc::parse(&raw)?;
    PRESS_CLIENTS
        .iter()
        .map(|c| sarc::get(&es, &format!("{c}.bgyml")).cloned().ok_or_else(|| E::Msg(format!("debug names: {PRESS_FROM} has no {c}"))))
        .collect()
}

pub fn patch_pack(raw: &[u8], tag: &str, clients: &[sarc::Entry]) -> Res<Option<Vec<u8>>> {
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let mut hit: bool = !clients.is_empty() && press(&mut es, clients)?;
    for e in es.iter_mut().filter(|e| e.name.ends_with(".event.root.ainb")) {
        if let Some(out) = patch_pick(&e.data, &format!("{tag} {}", e.name))? {
            e.data = out;
            hit = true;
        }
    }
    if hit {
        Ok(Some(sarc::write(&es)?))
    } else {
        Ok(None)
    }
}

fn edit_pack(rf: &mut Romfs, tail: &mut Vec<Out>, work: &P, path: &str, f: impl FnOnce(&[u8]) -> Res<Vec<u8>>) -> Res<()> {
    let at = path.split('/').fold(work.to_path_buf(), |a, s| a.join(s));
    let z: Vec<u8> = match tail.iter().find(|o| o.path == path) {
        Some(o) => o.z.clone(),
        None => match fs::read(&at) {
            Ok(z) => z,
            Err(_) => rf.read(path)?,
        },
    };
    let id: Option<u32> = crate::zs::dict_of(&z);
    let raw: Vec<u8> = rf.zs.decompress(&z)?;
    let out: Vec<u8> = f(&raw)?;
    let o: Out = Out { path: path.to_string(), z: crate::zs::compress_raw(&out, id)?, old: raw.len(), new: out.len() };
    match tail.iter().position(|x| x.path == path) {
        Some(i) => tail[i] = o,
        None => tail.push(o),
    }
    Ok(())
}

pub fn pick_name(h: u64) -> String {
    format!("OOTRRDbg{h}")
}

pub fn miss_label(h: u64) -> String {
    format!("{MISS_PREFIX}{h}")
}

fn miss_text(g: &str, h: u64, f: &str) -> String {
    let short: &str = f.trim_start_matches("Banc/").trim_end_matches(".bcett.byml.zs");
    format!("Not in database
{g} {h}
{short}")
}

pub fn stage_sweep(rf: &mut Romfs, d: &Data, work: &P, tail: &mut Vec<Out>) -> Res<(usize, usize)> {
    let gs: Vec<(u64, usize)> = skulls(d);
    let mut listed: BM<u64, usize> = BM::new();
    for (i, l) in d.cat.locs.iter().enumerate().filter(|(_, l)| PICKUP_KINDS.contains(&l.kind.as_str())) {
        for r in &l.refs {
            listed.insert(r.hash, i);
        }
    }
    let known: BS<u64> = d.cat.locs.iter().flat_map(|l| l.refs.iter().map(|r| r.hash)).collect();
    let files: Vec<String> = rf.list("Banc")?.into_iter().filter(|f| f.ends_with(".bcett.byml.zs")).collect();
    let mut picks: BM<String, String> = BM::new();
    let mut lines: BM<String, String> = BM::new();
    let mut seen: BS<String> = ITEM_KINDS.iter().map(|g| g.to_string()).collect();
    for f in &files {
        let raw: Vec<u8> = current(rf, tail, work, f)?;
        let y: Byml = Byml::parse(&raw)?;
        let Some(list) = y.root.get("Actors").and_then(|x| x.as_arr()) else { continue };
        let mut names: BM<u64, String> = BM::new();
        for a in list {
            let Some(h) = hash_of(a) else { continue };
            let g: &str = text(a, "Gyaml");
            if g.starts_with(CHEST) {
                continue;
            }
            let label: String = match listed.get(&h) {
                Some(i) => {
                    lines.insert(line_label(*i), d.cat.locs[*i].name.clone());
                    line_label(*i)
                }
                None if !known.contains(&h) && ITEM_KINDS.contains(&g) => {
                    lines.entry(miss_label(h)).or_insert_with(|| miss_text(g, h, f));
                    miss_label(h)
                }
                None => continue,
            };
            let name: String = match a.get("Name").and_then(|v| v.as_str()) {
                Some(n) if !n.is_empty() => n.to_string(),
                _ => pick_name(h),
            };
            seen.insert(g.to_string());
            picks.insert(name.clone(), label);
            names.insert(h, name);
        }
        if names.is_empty() {
            continue;
        }
        stage_late_file(rf, tail, work, f, |raw: &[u8]| {
            let mut y: Byml = Byml::parse(raw)?;
            if let Some(list) = actors(&mut y) {
                for a in list.iter_mut() {
                    let Some(h) = hash_of(a) else { continue };
                    if let Some(n) = names.get(&h)
                        && a.get("Name").is_none()
                    {
                        a.set("Name", Node::Str(n.clone()));
                    }
                }
            }
            y.write()
        })?;
    }
    let clients: Vec<sarc::Entry> = press_clients(rf)?;
    let mut packs: Vec<(String, bool)> = vec![(GLOBAL_AI.to_string(), false)];
    packs.extend(seen.iter().map(|g| (crate::pickup_pack::pack_of(g), true)));
    for (p, own) in &packs {
        let cl: &[sarc::Entry] = if *own { &clients } else { &[] };
        let Ok(raw) = current(rf, tail, work, p) else { continue };
        if patch_pack(&raw, p, cl)?.is_none() {
            continue;
        }
        edit_pack(rf, tail, work, p, |raw: &[u8]| Ok(patch_pack(raw, p, cl)?.unwrap_or_else(|| raw.to_vec())))?;
    }
    let mut added: Vec<u64> = Vec::new();
    stage_late_file(rf, tail, work, crate::chest_slot::LIST, |raw: &[u8]| {
        let (b, a) = add_shown(raw, &gs)?;
        added = a;
        add_pick_flag(&b)
    })?;
    let live: Vec<(u64, usize)> = gs.into_iter().filter(|x| added.contains(&x.0)).collect();
    let pl: Vec<(String, String)> = picks.into_iter().collect();
    stage_late(rf, tail, work, GET_FLOW, |b| add_sweep(b, &live, &pl).map(|_| ()))?;
    if !pl.is_empty() {
        for stem in ADD_FLOWS {
            stage_late(rf, tail, work, stem, |b| sweep_after_add(b).map(|_| ()))?;
        }
    }
    lines.extend(live.iter().map(|(_, i)| (line_label(*i), d.cat.locs[*i].name.clone())));
    lines.insert(MISS_SPAWN.to_string(), MISS_SPAWN_TEXT.to_string());
    for l in crate::hints::languages(rf)? {
        stage_late_file(rf, tail, work, &l, |raw: &[u8]| put_lines(raw, &lines))?;
    }
    Ok((live.len(), pl.len()))
}

fn case_to(k: &Kind, val: u32) -> Option<u16> {
    match k {
        Kind::Switch { cases, .. } => cases.iter().find(|c| c.val == val).map(|c| c.ev),
        _ => None,
    }
}

pub fn hook_sale(b: &mut Bf, entry: &str, id: &str) -> Res<bool> {
    let Some(f) = b.flows.iter_mut().find(|f| f.name == SCRUB_FLOW) else { return Ok(false) };
    let Some(gate) = f.entries.iter().find(|e| e.name == entry).map(|e| e.main) else { return Ok(false) };
    let Some(mut sub) = case_to(&f.events[usize::from(gate)].kind, 1) else { return Ok(false) };
    // An upgrade or ammo first asks what the player owns, so follow one answer to its sale call.
    while let Some(k @ Kind::Switch { .. }) = f.events.get(usize::from(sub)).map(|e| &e.kind) {
        let Some(next) = case_to(k, 0) else { return Ok(false) };
        sub = next;
    }
    let chk: u16 = match &f.events[usize::from(sub)].kind {
        Kind::Sub { next, .. } => *next,
        _ => return Ok(false),
    };
    let Some(set) = case_to(&f.events[usize::from(chk)].kind, 0) else { return Ok(false) };
    say_after(f, usize::from(set), id.to_string())
}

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
        let nx: Vec<u16> = next_of(k);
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
        let (who, what): (u16, u16) = (idx(ai)?, idx(add)?);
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
            let owners: Vec<usize> = f.entries.iter().enumerate().filter(|(_, e)| reach(f, e.main).contains(&idx(at).unwrap_or(NONE))).map(|(j, _)| j).collect();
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
            let w: u16 = idx(at)?;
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
    let w: u16 = idx(at)?;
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
                let at: u16 = idx(f.events.len())?;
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

    fn shown(d: &Data, h: u64) -> Option<String> {
        skulls(d).into_iter().find(|x| x.0 == h).map(|x| d.cat.locs[x.1].name.clone())
    }

    #[test]
    fn skulltula_boxes_name_the_skull_names_row_of_their_hash() {
        let d: Data = Data::load().unwrap();
        for (h, n) in [
            (8470399761714006011u64, "Dodongos Cavern GS Climbable Wall Above Staircase"),
            (4565265801822094851, "Dodongos Cavern GS Before Bridge Bombable Wall"),
            (6789992996625105554, "Fire Temple GS Song of Time Block Room"),
            (12751796212121957464, "Fire Temple GS Boulder Maze Bombable Wall"),
            (17796658857969527112, "LW GS Bean Patch Near Theater"),
        ] {
            assert_eq!(shown(&d, h).as_deref(), Some(n), "{h}");
        }
        let gs: Vec<(u64, usize)> = skulls(&d);
        for (i, l) in d.cat.locs.iter().enumerate().filter(|(_, l)| l.kind == SKULL_KIND) {
            for h in crate::slice::skull_names::hashes(&d, &l.name) {
                assert!(gs.contains(&(h, i)), "{} {h}", l.name);
            }
        }
    }
}
