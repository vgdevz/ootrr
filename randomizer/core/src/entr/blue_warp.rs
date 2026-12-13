use std::collections::{BTreeMap as BM, BTreeSet as BS, HashMap as HM};
use std::path::Path as P;

use crate::bfevfl::{Actor, Bf, Case, Cont, Entry as En, Event, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::entr::build::actor;
use crate::entr::data::{Cat, Door};
use crate::entr::layout::Layout;
use crate::entr::pools::{find, DUNGEONS};
use crate::event_chests::resolve::{table, Row};
use crate::error::{Error as E, Res};
use crate::romfs::Romfs;
use crate::staging::Out;
use crate::start_state::{query_slot, slot};
use crate::story_skip::{BOSS_WARPS, ENDING_FLOW};

pub const PREFIX: &str = "OOTRRBlueWarp";
pub const SAME: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

pub const BOSSES: [&str; 8] = ["Deku Tree", "Dodongos Cavern", "Jabu Jabus Belly", "Forest Temple", "Fire Temple", "Water Temple", "Shadow Temple", "Spirit Temple"];

pub const WARPS: [&str; 8] = [
    "Queen Gohma Blue Warp",
    "King Dodongo Blue Warp",
    "Barinade Blue Warp",
    "Phantom Ganon Blue Warp",
    "Volvagia Blue Warp",
    "Morpha Blue Warp",
    "Bongo Bongo Blue Warp",
    "Twinrova Blue Warp",
];

const AGES: [&str; 2] = ["Child", "Adult"];
const SYSTEM: &str = "GameSystemActor";
const CHANGE: &str = "EventReserveBancChange";
const DATA: &str = "GameDataActor";
const SET_BOOL: &str = "EventTriggerSetGameDataBool";
const STEPS: &str = "ChallengeSystemActor";
const PLAYER: &str = "Player_Event";
const IS_CHILD: &str = "EventQueryPlayerIsChild";
const SCENE: &str = "EventSystemActor";
const TRANSITION: &str = "EventTransition";
const CLOCK: &str = "EventWorldManagerController";
const PRELOAD: &str = "EventTriggerBancRequestBeforehandLoad";
pub const SCENE_WARPS: [(&str, &str, usize); 1] = [("Dm_InsideJabu_Jabu_0050", "Get_StoneOfWater_Complete", 2)];
const TRUE: u32 = 0x8000_0001;
const NONE: u16 = 0xFFFF;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Landing {
    pub banc: String,
    pub start: String,
    pub own: bool,
}

type Pad = (&'static str, &'static str, &'static str);

fn pad(spot: usize, age: usize) -> Option<Pad> {
    match DUNGEONS[spot].name {
        "Deku Tree" => Some(("KokiriForest", ["WarpFromDekuTree", "WarpFromForestTemple"][age], "KF Outside Deku Tree")),
        "Dodongos Cavern" => Some(("DeathMountainTrail", "DodongoCavernFront", "Death Mountain")),
        "Jabu Jabus Belly" => Some(("ZoraFountain", "EntrancePos", "Zoras Fountain")),
        "Forest Temple" => Some(("SacredForestMeadow", "ForestMinuet", "Sacred Forest Meadow")),
        "Fire Temple" => Some(("DeathMountainCrater", "FireBolero", "DMC Central Local")),
        "Water Temple" => Some(("HyruleField", "WaterSerenade", "Lake Hylia")),
        "Shadow Temple" => Some(("Graveyard", "ShadowNocturne", "Graveyard Warp Pad Region")),
        "Spirit Temple" => Some(("DesertColossus", "SpiritRequiem", "Desert Colossus")),
        _ => None,
    }
}

pub fn region(spot: usize) -> Res<&'static str> {
    let [child, adult]: [&'static str; 2] = [0, 1].map(|age| pad(spot, age).map_or(DUNGEONS[spot].exit.1, |p| p.2));
    if child != adult {
        return Err(E::Msg(format!("blue warp: the {} entrance lands a child and an adult in two places", DUNGEONS[spot].name)));
    }
    Ok(child)
}

fn made_for(boss: &str, age: &str) -> bool {
    match boss {
        "Dodongos Cavern" => true,
        "Deku Tree" | "Jabu Jabus Belly" => age == "Child",
        "Forest Temple" => false,
        _ => age == "Adult",
    }
}

pub fn has_arrival(cat: &Cat, spot: usize, age: usize) -> Res<bool> {
    Ok(pad(spot, age).is_some() || cat.door(DUNGEONS[spot].back)?.ok_for(&AGES[age].to_ascii_lowercase()))
}

fn doorstep(rf: &mut Romfs, cat: &Cat, spot: usize, age: &str) -> Res<(String, String)> {
    let door: &Door = cat.door(DUNGEONS[spot].back)?;
    let y: Byml = Byml::parse(&rf.read_zs(&door.file)?)?;
    let n: &Node = actor(&y, DUNGEONS[spot].back).ok_or_else(|| E::Msg(format!("blue warp: the exit of {} was not found in {}, the game files differ", DUNGEONS[spot].name, door.file)))?;
    let dy: &Node = n.get("Dynamic").ok_or(E::Format("blue warp: the exit actor has no Dynamic map"))?;
    let s = |k: &str| -> Res<String> {
        dy.get(k)
            .and_then(|v| v.as_str())
            .filter(|v| !v.is_empty())
            .map(|v| v.to_string())
            .ok_or_else(|| E::Msg(format!("blue warp: the exit of {} has no {k}", DUNGEONS[spot].name)))
    };
    Ok((s(&format!("NextBancParamName{age}"))?, s("NextStartPosName")?))
}

pub fn landings(rf: &mut Romfs, cat: &Cat, l: &Layout, src: &[usize; 8]) -> Res<Vec<[Landing; 2]>> {
    l.check()?;
    let mut out: Vec<[Landing; 2]> = Vec::new();
    for (b, boss) in BOSSES.into_iter().enumerate() {
        let j: usize = find(boss).ok_or(E::Format("blue warp: a boss dungeon is not in the pool"))?;
        let from: usize = find(BOSSES[src[b]]).ok_or(E::Format("blue warp: a boss dungeon is not in the pool"))?;
        let spot: usize = l.spot_of(from);
        let mut two: Vec<Landing> = Vec::new();
        for n in 0..AGES.len() {
            let n: usize = if has_arrival(cat, spot, n)? { n } else { 1 - n };
            let age: &str = AGES[n];
            // A boss behind another dungeon's door clears that dungeon, never its own: its warp
            // never plays its own dungeon's arrival.
            let own: bool = spot == j && src[b] == b && made_for(boss, age);
            let (banc, start): (String, String) = match pad(spot, n) {
                Some(p) => (format!("{}_{age}", p.0), p.1.to_string()),
                None => doorstep(rf, cat, spot, age)?,
            };
            two.push(Landing { banc, start, own });
        }
        let [child, adult]: [Landing; 2] = two.try_into().map_err(|_| E::Format("blue warp: two ages"))?;
        out.push([child, adult]);
    }
    Ok(out)
}

fn idx(n: usize) -> Res<u16> {
    if n >= NONE as usize {
        return Err(E::Format("blue warp: too many events in the flow"));
    }
    Ok(n as u16)
}

fn push(f: &mut Flow, kind: Kind) -> Res<u16> {
    let at: u16 = idx(f.events.len())?;
    f.events.push(Event { name: format!("{PREFIX}{at}"), kind });
    Ok(at)
}

fn who(f: &Flow, i: usize) -> Option<(&str, &str)> {
    match &f.events.get(i)?.kind {
        Kind::Action { actor, act, .. } => {
            let a: &Actor = f.actors.get(*actor as usize)?;
            Some((a.name.as_str(), a.actions.get(*act as usize)?.as_str()))
        }
        Kind::Switch { actor, query, .. } => {
            let a: &Actor = f.actors.get(*actor as usize)?;
            Some((a.name.as_str(), a.queries.get(*query as usize)?.as_str()))
        }
        _ => None,
    }
}

fn text(f: &Flow, i: usize, k: &str) -> Option<String> {
    match f.events.get(i)?.kind.params()?.get(k)? {
        Val::Str(s) => Some(s.clone()),
        _ => None,
    }
}

fn nexts(k: &Kind) -> Vec<u16> {
    match k {
        Kind::Action { next, .. } | Kind::Join { next } | Kind::Sub { next, .. } => vec![*next],
        Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => cases.iter().map(|c| c.ev).collect(),
        Kind::Fork { join, forks } => forks.iter().copied().chain([*join]).collect(),
        Kind::Label { .. } => Vec::new(),
    }
}

fn reach(f: &Flow, from: u16) -> Vec<usize> {
    let mut seen: Vec<bool> = vec![false; f.events.len()];
    let mut todo: Vec<u16> = vec![from];
    while let Some(i) = todo.pop() {
        let i: usize = i as usize;
        if i >= seen.len() || seen[i] {
            continue;
        }
        seen[i] = true;
        todo.extend(nexts(&f.events[i].kind));
    }
    (0..seen.len()).filter(|&i| seen[i]).collect()
}

fn entry(f: &Flow, name: &str) -> Option<u16> {
    f.entries.iter().find(|e| e.name == name).map(|e| e.main)
}

fn set_flag(f: &mut Flow, flag: &str, next: u16) -> Res<u16> {
    let (a, x): (u16, u16) = slot(f, DATA, SET_BOOL)?;
    let items: Vec<(String, Val)> = vec![
        ("Index".to_string(), Val::Int(-1)),
        ("GameDataName".to_string(), Val::Str(flag.to_string())),
        ("Value".to_string(), Val::Bool(TRUE)),
    ];
    push(f, Kind::Action { next, actor: a, act: x, params: Some(Cont { items }) })
}

fn writes_only(f: &mut Flow, i: u16, then: u16, done: &mut BM<u16, u16>, depth: usize) -> Res<u16> {
    if i == NONE {
        return Ok(then);
    }
    if depth > 128 {
        return Err(E::Format("blue warp: an arrival event does not end, the game files differ"));
    }
    if let Some(x) = done.get(&i) {
        return Ok(*x);
    }
    let kind: Kind = f.events.get(i as usize).ok_or(E::Format("blue warp: an arrival event leads nowhere"))?.kind.clone();
    let named: Option<(String, String)> = who(f, i as usize).map(|(a, b)| (a.to_string(), b.to_string()));
    let actor_name: &str = named.as_ref().map(|n| n.0.as_str()).unwrap_or("");
    let out: u16 = match kind {
        Kind::Action { next, actor, act, params } => {
            let rest: u16 = writes_only(f, next, then, done, depth + 1)?;
            if actor_name == DATA || actor_name == STEPS || actor_name == CLOCK {
                push(f, Kind::Action { next: rest, actor, act, params })?
            } else if actor_name == SCENE && named.as_ref().is_some_and(|n| n.1 == TRANSITION) {
                let scene: String = text(f, i as usize, "EventName").ok_or(E::Format("blue warp: a scene has no name"))?;
                set_flag(f, &format!("HavePlayedEvent.{scene}"), rest)?
            } else {
                rest
            }
        }
        Kind::Sub { next, params, flow, entry: name } => {
            let rest: u16 = writes_only(f, next, then, done, depth + 1)?;
            if flow.starts_with("Navi") || name.contains("Navi") {
                rest
            } else {
                push(f, Kind::Sub { next: rest, params, flow, entry: name })?
            }
        }
        Kind::Join { next } => writes_only(f, next, then, done, depth + 1)?,
        Kind::Fork { join, forks } => {
            let mut head: u16 = writes_only(f, join, then, done, depth + 1)?;
            for x in forks.iter().rev() {
                let mut seen: BM<u16, u16> = done.clone();
                seen.insert(join, head);
                head = writes_only(f, *x, head, &mut seen, depth + 1)?;
            }
            head
        }
        Kind::Switch { actor, query, cases, params } => {
            if actor_name != DATA {
                return Err(E::Msg(format!("blue warp: an arrival event branches on {actor_name}, which is not known")));
            }
            let mut copied: Vec<Case> = Vec::new();
            for c in &cases {
                copied.push(Case { val: c.val, ev: writes_only(f, c.ev, then, done, depth + 1)? });
            }
            for val in [0, 1] {
                if !copied.iter().any(|c| c.val == val) {
                    copied.push(Case { val, ev: then });
                }
            }
            copied.sort_by_key(|c| c.val);
            push(f, Kind::Switch { actor, query, cases: copied, params })?
        }
        Kind::SubSwitch { .. } | Kind::Label { .. } => return Err(E::Format("blue warp: an arrival event has a kind that is not known")),
    };
    done.insert(i, out);
    Ok(out)
}

fn retarget(kind: &mut Kind, to: &Landing) -> Res<()> {
    let p: &mut Cont = kind.params_mut().ok_or(E::Format("blue warp: a map change has no parameters"))?;
    for (k, v) in p.items.iter_mut() {
        match k.as_str() {
            "NextBanc" => *v = Val::Str(to.banc.clone()),
            "NextStartPos" => *v = Val::Str(to.start.clone()),
            "BootEventName" if !to.own => *v = Val::Str(String::new()),
            "NextPosition" | "NextStartRot" => *v = Val::Floats(vec![0.0, 0.0, 0.0]),
            _ => {}
        }
    }
    Ok(())
}

fn arrival_writes(f: &mut Flow, rows: &HM<String, Row>, boot: &str, then: u16) -> Res<u16> {
    if boot.is_empty() {
        return Ok(then);
    }
    let row: &Row = rows.get(boot).ok_or_else(|| E::Msg(format!("blue warp: the arrival event {boot} is not in the event table")))?;
    if row.stem == ENDING_FLOW {
        let main: u16 = entry(f, &row.entry).ok_or_else(|| E::Msg(format!("blue warp: the ending flow has no {}", row.entry)))?;
        return writes_only(f, main, then, &mut BM::new(), 0);
    }
    if row.stem.starts_with("Dm_") {
        return set_flag(f, &format!("HavePlayedEvent.{boot}"), then);
    }
    Err(E::Msg(format!("blue warp: the arrival event {boot} is in {}, which is not known", row.stem)))
}

fn own_change(change: &Kind, to: &Landing) -> Res<Kind> {
    let mut k: Kind = change.clone();
    if let Some(p) = k.params_mut() {
        for (key, v) in p.items.iter_mut().filter(|x| x.0 == "NextBanc") {
            let Val::Str(s) = v else { return Err(E::Format("blue warp: a map name is not text")) };
            let age: &str = if to.banc.ends_with("_Child") { "_Child" } else { "_Adult" };
            let stem: &str = s.rsplit_once('_').map(|x| x.0).ok_or_else(|| E::Msg(format!("blue warp: {key} has no age")))?;
            *s = format!("{stem}{age}");
        }
    }
    Ok(k)
}

fn preload_path(banc: &str) -> Res<String> {
    let dir: &str = banc.rsplit_once('_').map(|x| x.0).ok_or(E::Format("blue warp: a map has no age"))?;
    Ok(format!("Work/Banc/Scene/{dir}/{banc}.bcett.json"))
}

fn change_for(f: &mut Flow, change: &Kind, preload: Option<&Kind>, to: &Landing) -> Res<u16> {
    let mut k: Kind = if to.own { own_change(change, to)? } else { change.clone() };
    if !to.own {
        retarget(&mut k, to)?;
    }
    let banc: Option<String> = k.params().and_then(|p| p.get("NextBanc")).and_then(|v| match v {
        Val::Str(s) => Some(s.clone()),
        _ => None,
    });
    let banc: String = banc.ok_or(E::Format("blue warp: a map change names no map"))?;
    let at: u16 = push(f, k)?;
    let Some(p) = preload else {
        return Ok(at);
    };
    let mut load: Kind = p.clone();
    let path: String = preload_path(&banc)?;
    let items: &mut Cont = load.params_mut().ok_or(E::Format("blue warp: a preload has no parameters"))?;
    let x: &mut (String, Val) = items.items.iter_mut().find(|x| x.0 == "BancPath").ok_or(E::Format("blue warp: a preload names no map"))?;
    x.1 = Val::Str(path);
    let Kind::Action { next, .. } = &mut load else {
        return Err(E::Format("blue warp: a preload is not an action"));
    };
    *next = at;
    push(f, load)
}

fn repoint(f: &mut Flow, from: u16, to: u16) {
    for e in f.events.iter_mut() {
        let hit = |x: &mut u16| {
            if *x == from {
                *x = to;
            }
        };
        match &mut e.kind {
            Kind::Action { next, .. } | Kind::Join { next } | Kind::Sub { next, .. } => hit(next),
            Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => cases.iter_mut().for_each(|c| hit(&mut c.ev)),
            Kind::Fork { join, forks } => {
                forks.iter_mut().for_each(hit);
                hit(join);
            }
            Kind::Label { .. } => {}
        }
    }
    for e in f.entries.iter_mut().filter(|e| e.main == from) {
        e.main = to;
    }
}

fn take_preload(f: &mut Flow, change: usize) -> Res<Option<Kind>> {
    let at: u16 = idx(change)?;
    let found: Vec<usize> = (0..f.events.len())
        .filter(|&i| who(f, i) == Some((SYSTEM, PRELOAD)) && matches!(f.events[i].kind, Kind::Action { next, .. } if next == at))
        .collect();
    let mut kept: Option<Kind> = None;
    for i in found {
        kept = Some(f.events[i].kind.clone());
        repoint(f, idx(i)?, at);
    }
    Ok(kept)
}

#[derive(Clone)]
pub struct Ask {
    actor: Actor,
    params: Option<Cont>,
}

pub fn ask(b: &Bf) -> Res<Ask> {
    let f: &Flow = b.flows.iter().find(|f| f.name == ENDING_FLOW).ok_or(E::Format("blue warp: the dungeon ending flow is missing"))?;
    for e in &f.events {
        if let Kind::Switch { actor, query, params, .. } = &e.kind {
            let a: &Actor = f.actors.get(*actor as usize).ok_or(E::Format("blue warp: a switch has no actor"))?;
            if a.name == PLAYER && a.queries.get(*query as usize).is_some_and(|q| q == IS_CHILD) {
                return Ok(Ask { actor: a.clone(), params: params.clone() });
            }
        }
    }
    Err(E::Format("blue warp: the flow never asks Link's age, the game files differ"))
}

fn age_switch(f: &mut Flow, how: &Ask, young: u16, old: u16) -> Res<Kind> {
    if !f.actors.iter().any(|a| a.name == PLAYER && a.sub.is_empty()) {
        let mut a: Actor = how.actor.clone();
        a.actions.clear();
        a.queries.clear();
        f.actors.push(a);
    }
    let (actor, query): (u16, u16) = query_slot(f, PLAYER, IS_CHILD)?;
    Ok(Kind::Switch { actor, query, cases: vec![Case { val: 0, ev: young }, Case { val: 1, ev: old }], params: how.params.clone() })
}

fn fixed_changes(f: &Flow, among: impl IntoIterator<Item = usize>) -> Vec<usize> {
    among
        .into_iter()
        .filter(|&i| who(f, i) == Some((SYSTEM, CHANGE)) && text(f, i, "NextBanc").is_some_and(|s| s.ends_with("_Child") || s.ends_with("_Adult")))
        .collect()
}

fn untouched(f: &Flow) -> Res<()> {
    if f.events.iter().any(|e| e.name.starts_with(PREFIX)) {
        return Err(E::Msg(format!("blue warp: {} was already patched", f.name)));
    }
    Ok(())
}

/// The writes a boss's warp makes before its map change `then`: its own dungeon's arrival when
/// the boss stands behind its own door, else the ending of the dungeon whose door led to it
/// ([`credit`]).
#[allow(clippy::too_many_arguments)]
fn arrive(f: &mut Flow, orig: &Flow, rows: &HM<String, Row>, boss: usize, src: &[usize; 8], boot: &str, then: u16) -> Res<u16> {
    if src[boss] == boss {
        return arrival_writes(f, rows, boot, then);
    }
    credit(f, orig, rows, boss, src[boss], then)
}

pub fn patch(b: &mut Bf, to: &[[Landing; 2]], rows: &HM<String, Row>, src: &[usize; 8]) -> Res<()> {
    let how: Ask = ask(b)?;
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == ENDING_FLOW).ok_or(E::Format("blue warp: the dungeon ending flow is missing"))?;
    untouched(f)?;
    let orig: Flow = f.clone();
    for boss in 0..BOSSES.len() {
        if src[boss] != boss {
            strip(f, boss)?;
        }
    }
    let mut jobs: BM<usize, usize> = BM::new();
    for (boss, (_, name)) in BOSS_WARPS.iter().enumerate() {
        let main: u16 = entry(f, name).ok_or_else(|| E::Msg(format!("blue warp: the ending flow has no {name}")))?;
        let found: Vec<usize> = fixed_changes(f, reach(f, main));
        if found.is_empty() {
            return Err(E::Msg(format!("blue warp: {name} changes to no map, the game files differ")));
        }
        for i in found {
            if jobs.insert(i, boss).is_some_and(|x| x != boss) {
                return Err(E::Msg(format!("blue warp: two bosses share a map change at {name}")));
            }
        }
    }
    for (scene, boot, boss) in SCENE_WARPS {
        let landing: &[Landing; 2] = to.get(boss).ok_or(E::Format("blue warp: a boss has no landing"))?;
        let hits: Vec<usize> = (0..f.events.len())
            .filter(|&i| who(f, i) == Some((SCENE, TRANSITION)) && text(f, i, "EventName").as_deref() == Some(scene))
            .collect();
        if hits.is_empty() {
            return Err(E::Msg(format!("blue warp: no ending plays {scene}, the game files differ")));
        }
        for i in hits {
            let moved: u16 = push(f, f.events[i].kind.clone())?;
            let mut heads: [u16; 2] = [moved, moved];
            for (head, land) in heads.iter_mut().zip(landing.iter()) {
                if !land.own {
                    *head = arrive(f, &orig, rows, boss, src, boot, moved)?;
                }
            }
            let kind: Kind = age_switch(f, &how, heads[0], heads[1])?;
            f.events[i] = Event { name: format!("{PREFIX}{i}"), kind };
        }
    }
    for (i, boss) in jobs {
        let landing: &[Landing; 2] = to.get(boss).ok_or(E::Format("blue warp: a boss has no landing"))?;
        if BOSSES[boss] == "Dodongos Cavern" && landing.iter().all(|x| x.own) {
            continue;
        }
        let preload: Option<Kind> = take_preload(f, i)?;
        let change: Kind = f.events[i].kind.clone();
        let boot: String = text(f, i, "BootEventName").unwrap_or_default();
        let mut heads: [u16; 2] = [0, 0];
        for (head, land) in heads.iter_mut().zip(landing.iter()) {
            let at: u16 = change_for(f, &change, preload.as_ref(), land)?;
            *head = if land.own { at } else { arrive(f, &orig, rows, boss, src, &boot, at)? };
        }
        let kind: Kind = age_switch(f, &how, heads[0], heads[1])?;
        f.events[i] = Event { name: format!("{PREFIX}{i}"), kind };
    }
    declare_subs(f);
    Ok(())
}

const REWARD: &str = "OOTRRReward";
const WARP_MENU: &str = "Common_Dungeon_WarpFromBossArea";
const NAVI: &str = "Navi";

fn is_navi(k: &Kind) -> bool {
    matches!(k, Kind::Sub { flow, entry, .. } if flow.starts_with(NAVI) || entry.contains(NAVI))
}

/// The one event a reward give (crate::story_skip::patch_reward_gives) goes on to.
fn reward_exit(f: &Flow, from: u16) -> Res<u16> {
    let mut seen: Vec<bool> = vec![false; f.events.len()];
    let mut todo: Vec<u16> = vec![from];
    let mut out: BS<u16> = BS::new();
    while let Some(i) = todo.pop() {
        if i == NONE || !f.events.get(i as usize).is_some_and(|e| e.name.starts_with(REWARD)) {
            out.insert(i);
            continue;
        }
        if std::mem::replace(&mut seen[i as usize], true) {
            continue;
        }
        todo.extend(nexts(&f.events[i as usize].kind));
    }
    match out.into_iter().collect::<Vec<u16>>().as_slice() {
        [x] => Ok(*x),
        _ => Err(E::Format("blue warp: a reward give goes on to more than one event")),
    }
}

/// Copies the writes of the ending chain of `orig` from `i` into `f`, ending on `then`: the
/// quest, data and clock writes, the subs (not Navi's), each scene as its played flag and each
/// map change as the writes of the arrival it boots. The reward give and the boss shuffle's own
/// events are left out, and so is everything after a map change. Age and data switches are kept.
#[allow(clippy::too_many_arguments)]
fn credit_writes(f: &mut Flow, orig: &Flow, rows: &HM<String, Row>, door: usize, i: u16, then: u16, done: &mut BM<u16, u16>, depth: usize) -> Res<u16> {
    if i == NONE {
        return Ok(then);
    }
    if depth > 256 {
        return Err(E::Format("blue warp: an ending does not end, the game files differ"));
    }
    if let Some(x) = done.get(&i) {
        return Ok(*x);
    }
    let e: &Event = orig.events.get(i as usize).ok_or(E::Format("blue warp: an ending event leads nowhere"))?;
    if e.name.starts_with(REWARD) {
        let exit: u16 = reward_exit(orig, i)?;
        let out: u16 = credit_writes(f, orig, rows, door, exit, then, done, depth + 1)?;
        done.insert(i, out);
        return Ok(out);
    }
    let kind: Kind = e.kind.clone();
    let own: bool = e.name.starts_with(crate::boss_shuffle::PREFIX);
    let named: Option<(String, String)> = who(orig, i as usize).map(|(a, b)| (a.to_string(), b.to_string()));
    let (actor_name, act_name): (&str, &str) = named.as_ref().map(|n| (n.0.as_str(), n.1.as_str())).unwrap_or(("", ""));
    let out: u16 = match kind {
        Kind::Action { next, actor, act, params } => {
            if actor_name == SYSTEM && act_name == CHANGE {
                let boot: String = text(orig, i as usize, "BootEventName").unwrap_or_default();
                arrival_writes(f, rows, &boot, then)?
            } else if actor_name == SCENE && act_name == TRANSITION {
                let scene: String = text(orig, i as usize, "EventName").ok_or(E::Format("blue warp: a scene has no name"))?;
                match SCENE_WARPS.iter().find(|w| w.0 == scene) {
                    Some((_, boot, _)) => arrival_writes(f, rows, boot, then)?,
                    None => {
                        let rest: u16 = credit_writes(f, orig, rows, door, next, then, done, depth + 1)?;
                        set_flag(f, &format!("HavePlayedEvent.{scene}"), rest)?
                    }
                }
            } else {
                let rest: u16 = credit_writes(f, orig, rows, door, next, then, done, depth + 1)?;
                if !own && (actor_name == DATA || actor_name == STEPS || actor_name == CLOCK) {
                    push(f, Kind::Action { next: rest, actor, act, params })?
                } else {
                    rest
                }
            }
        }
        Kind::Sub { next, params, flow, entry: name } => {
            let rest: u16 = credit_writes(f, orig, rows, door, next, then, done, depth + 1)?;
            if flow.starts_with(NAVI) || name.contains(NAVI) {
                rest
            } else {
                push(f, Kind::Sub { next: rest, params, flow, entry: name })?
            }
        }
        Kind::Join { next } => credit_writes(f, orig, rows, door, next, then, done, depth + 1)?,
        Kind::Fork { join, forks } => {
            let mut head: u16 = credit_writes(f, orig, rows, door, join, then, done, depth + 1)?;
            for x in forks.iter().rev() {
                let mut seen: BM<u16, u16> = done.clone();
                seen.insert(join, head);
                head = credit_writes(f, orig, rows, door, *x, head, &mut seen, depth + 1)?;
            }
            head
        }
        Kind::Switch { actor, query, cases, params } => {
            if let Some(yes) = door_quest_reads(orig, i as usize, door)? {
                // Bool switch cases: 0 is true, 1 is false.
                let want: u32 = if yes { 0 } else { 1 };
                let ev: u16 = cases.iter().find(|c| c.val == want).map(|c| c.ev).unwrap_or(NONE);
                let out: u16 = credit_writes(f, orig, rows, door, ev, then, done, depth + 1)?;
                done.insert(i, out);
                return Ok(out);
            }
            if actor_name != DATA && !(actor_name == PLAYER && act_name == IS_CHILD) {
                return Err(E::Msg(format!("blue warp: an ending branches on {actor_name}.{act_name}, which is not known")));
            }
            let mut copied: Vec<Case> = Vec::new();
            for c in &cases {
                copied.push(Case { val: c.val, ev: credit_writes(f, orig, rows, door, c.ev, then, done, depth + 1)? });
            }
            push(f, Kind::Switch { actor, query, cases: copied, params })?
        }
        // The warp menu (warp out or stay): the boss's own warp already asked it, so the copy goes
        // on the way the warp does.
        Kind::SubSwitch { flow, cases, .. } if flow == WARP_MENU && cases.len() == 1 => credit_writes(f, orig, rows, door, cases[0].ev, then, done, depth + 1)?,
        Kind::SubSwitch { flow, entry: name, .. } => return Err(E::Msg(format!("blue warp: the first visit of an ending asks {flow}:{name}, which is not known"))),
        Kind::Label { .. } => return Err(E::Format("blue warp: an ending event has a kind that is not known")),
    };
    done.insert(i, out);
    Ok(out)
}

/// What a switch of the ending of `door` on its own quest answers when that dungeon's boss door
/// was just cleared by another boss: its quest stands before its boss steps (its own boss room
/// never moved it), so the ending takes the first visit path. None for any other switch.
fn door_quest_reads(orig: &Flow, i: usize, door: usize) -> Res<Option<bool>> {
    if !matches!(who(orig, i), Some((DATA, _))) {
        return Ok(None);
    }
    let Some(q) = text(orig, i, "GameDataName") else { return Ok(None) };
    let a: &crate::boss_shuffle::arena::Arena = &crate::boss_shuffle::arena::ARENAS[door];
    let Some(new) = crate::boss_shuffle::arena::read_exp(a, &[], &q)? else { return Ok(None) };
    Ok(Some(new == crate::boss_shuffle::arena::always(a.tag, true) || new.contains("_Before")))
}

/// The dungeon `door` is cleared by `boss`, which stands behind its door: the writes of `door`'s
/// own ending, then the flag that `boss`'s warp ran, then `then`.
fn credit(f: &mut Flow, orig: &Flow, rows: &HM<String, Row>, boss: usize, door: usize, then: u16) -> Res<u16> {
    let tag: &str = crate::boss_shuffle::arena::ARENAS[boss].tag;
    let ran: u16 = set_flag(f, &crate::boss_shuffle::arena::done(tag), then)?;
    let name: &str = BOSS_WARPS[door].1;
    let main: u16 = entry(orig, name).ok_or_else(|| E::Msg(format!("blue warp: the ending flow has no {name}")))?;
    credit_writes(f, orig, rows, door, main, ran, &mut BM::new(), 0)
}

/// The warp of a boss behind another dungeon's door no longer ends its own dungeon: its chain
/// keeps the reward give, its map changes and the boss shuffle's own events, and drops its
/// quest, data and clock writes, its scenes (but the one that holds the map change) and its subs
/// (but Navi's). Its first visit switches ask whether its own warp ran.
fn strip(f: &mut Flow, boss: usize) -> Res<()> {
    let name: &str = BOSS_WARPS[boss].1;
    let main: u16 = entry(f, name).ok_or_else(|| E::Msg(format!("blue warp: the ending flow has no {name}")))?;
    let mine: Vec<usize> = reach(f, main);
    let mut others: BS<usize> = BS::new();
    for e in f.entries.iter().filter(|e| e.name != name) {
        others.extend(reach(f, e.main));
    }
    let a: &crate::boss_shuffle::arena::Arena = &crate::boss_shuffle::arena::ARENAS[boss];
    let mut cut: Vec<(usize, u16)> = Vec::new();
    let mut asked: usize = 0;
    for i in mine {
        let e: &Event = &f.events[i];
        if e.name.starts_with(REWARD) || e.name.starts_with(crate::boss_shuffle::PREFIX) {
            continue;
        }
        let named: Option<(String, String)> = who(f, i).map(|(a, b)| (a.to_string(), b.to_string()));
        let (actor_name, act_name): (&str, &str) = named.as_ref().map(|n| (n.0.as_str(), n.1.as_str())).unwrap_or(("", ""));
        match &e.kind {
            Kind::Action { next, .. } => {
                let scene: Option<String> = text(f, i, "EventName");
                let drop: bool = actor_name == DATA
                    || actor_name == STEPS
                    || actor_name == CLOCK
                    || (actor_name == SCENE && act_name == TRANSITION && !SCENE_WARPS.iter().any(|w| Some(w.0) == scene.as_deref()));
                if drop {
                    cut.push((i, *next));
                }
            }
            Kind::Sub { next, .. } if !is_navi(&e.kind) => cut.push((i, *next)),
            Kind::Switch { .. } if actor_name == DATA => {
                let Some(q) = text(f, i, "GameDataName") else { continue };
                let Some(new) = crate::boss_shuffle::arena::read_exp(a, &[], &q)? else { continue };
                if let Some(p) = f.events[i].kind.params_mut() {
                    for (k, v) in p.items.iter_mut() {
                        if k == "GameDataName" {
                            *v = Val::Str(new.clone());
                        }
                    }
                }
                asked += 1;
            }
            _ => {}
        }
    }
    if asked == 0 {
        return Err(E::Msg(format!("blue warp: {name} never asks whether its dungeon is done, the game files differ")));
    }
    for (i, _) in &cut {
        if others.contains(i) {
            return Err(E::Msg(format!("blue warp: event {i} of {name} is shared with another entry, the game files differ")));
        }
    }
    // A cut event may lead on to another: follow each next past every cut event.
    let skip: BM<usize, u16> = cut.iter().copied().collect();
    let past = |mut n: u16| -> Res<u16> {
        let mut hops: usize = 0;
        while let Some(x) = skip.get(&(n as usize)) {
            n = *x;
            hops += 1;
            if hops > skip.len() {
                return Err(E::Format("blue warp: the dropped events of an ending form a loop"));
            }
        }
        Ok(n)
    };
    for (i, next) in &cut {
        let to: u16 = past(*next)?;
        repoint(f, idx(*i)?, to);
    }
    // An entry declares the subs it may call, and the event's analyzed row lists their flows
    // from the events it reaches (crate::flow_extra::analyzed). A cut sub left declared names a
    // flow the row no longer has, and the game then never starts the warp's event.
    let gone: BS<u16> = cut.iter().map(|(i, _)| idx(*i)).collect::<Res<_>>()?;
    for e in f.entries.iter_mut() {
        e.subs.retain(|s| !gone.contains(s));
    }
    Ok(())
}

pub fn patch_scene(b: &mut Bf, scene: &str, to: &[Landing; 2], how: &Ask) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == scene).ok_or_else(|| E::Msg(format!("blue warp: no flow {scene}")))?;
    untouched(f)?;
    let found: Vec<usize> = fixed_changes(f, 0..f.events.len());
    if found.is_empty() {
        return Err(E::Msg(format!("blue warp: {scene} changes to no map, the game files differ")));
    }
    for i in found {
        let preload: Option<Kind> = take_preload(f, i)?;
        let change: Kind = f.events[i].kind.clone();
        let young: u16 = change_for(f, &change, preload.as_ref(), &to[0])?;
        let old: u16 = change_for(f, &change, preload.as_ref(), &to[1])?;
        let kind: Kind = age_switch(f, how, young, old)?;
        f.events[i] = Event { name: format!("{PREFIX}{i}"), kind };
    }
    Ok(())
}

fn declare_subs(f: &mut Flow) {
    for n in 0..f.entries.len() {
        let calls: Vec<u16> = reach(f, f.entries[n].main).into_iter().filter(|&i| matches!(f.events[i].kind, Kind::Sub { .. })).map(|i| i as u16).collect();
        let e: &mut En = &mut f.entries[n];
        for c in calls {
            if f.events[c as usize].name.starts_with(PREFIX) && !e.subs.contains(&c) {
                e.subs.push(c);
            }
        }
    }
}

const CLEARING: (&str, &str, [f32; 3]) = ("KokiriForest_Adult", "WarpFromForestTemple", [88.054, 115.302, -24.756]);

pub const STARTS: [&str; 2] = ["Banc/BancBasedResource/StartPos.byml.zs", "AoC1/Banc/BancBasedResource/StartPos.byml.zs"];

fn move_start(raw: &[u8], map: &str, name: &str, at: [f32; 3]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let row: &mut Node = y
        .root
        .get_mut(map)
        .and_then(|m| m.get_mut(name))
        .filter(|r| r.get("Trans").is_some())
        .ok_or_else(|| E::Msg(format!("blue warp: {map} has no start point {name}, the game files differ")))?;
    row.set("Trans", Node::Arr(at.iter().map(|v| Node::F32(*v)).collect()));
    y.write()
}

fn clearing(rf: &mut Romfs, to: &[[Landing; 2]], late: &mut Vec<Out>, work: &P) -> Res<()> {
    let (map, start, at): (&str, &str, [f32; 3]) = CLEARING;
    if !to.iter().any(|t| t.iter().any(|x| x.banc == map && x.start == start)) {
        return Ok(());
    }
    for (n, file) in STARTS.into_iter().enumerate() {
        if n > 0 && !rf.has(file)? {
            continue;
        }
        crate::staging::edit_staged(rf, late, work, file, true, |raw| move_start(raw, map, start, at))?;
    }
    Ok(())
}

pub fn stage(rf: &mut Romfs, cat: &Cat, l: &Layout, src: &[usize; 8], late: &mut Vec<Out>, work: &P) -> Res<()> {
    let to: Vec<[Landing; 2]> = landings(rf, cat, l, src)?;
    clearing(rf, &to, late, work)?;
    let rows: HM<String, Row> = table(rf)?;
    let mut how: Option<Ask> = None;
    crate::story_skip::stage_late(rf, late, work, ENDING_FLOW, |b| {
        how = Some(ask(b)?);
        patch(b, &to, &rows, src)
    })?;
    let how: Ask = how.ok_or(E::Format("blue warp: the ending flow was not staged"))?;
    for (scene, _, boss) in SCENE_WARPS {
        crate::story_skip::stage_late(rf, late, work, scene, |b| patch_scene(b, scene, &to[boss], &how))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entr::data::load;
    use crate::story_skip::ENDING_FILE;
    use std::collections::BTreeSet as BS;
    use std::path::PathBuf as PB;

    fn real() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(Romfs::open(&p).unwrap())
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn vanilla(rf: &mut Romfs) -> Bf {
        let mut b: Bf = Bf::parse(&rf.read_zs(ENDING_FILE).unwrap()).unwrap();
        crate::story_skip::patch_endings(&mut b).unwrap();
        crate::story_skip::patch_fire_ending(&mut b).unwrap();
        let gives: Vec<(&str, &[&str], crate::story_skip::SceneGive)> = crate::story_skip::REWARD_SCENES
            .iter()
            .map(|(_, scene, extra)| (*scene, *extra, crate::story_skip::SceneGive { actor: "Item_Bottle".to_string(), family: None, key: None, line: None, mark: None, bag: crate::bombchu_bag::Bag::One }))
            .collect();
        crate::story_skip::patch_reward_gives(&mut b, &gives).unwrap();
        b
    }

    fn read(rf: &mut Romfs, name: &str) -> Bf {
        Bf::parse(&rf.read_zs(&format!("Event/EventFlow/{name}.bfevfl.zs")).unwrap()).unwrap()
    }

    fn steps_done(f: &Flow, name: &str, age: u32) -> BS<String> {
        let mut seen: Vec<bool> = vec![false; f.events.len()];
        let mut todo: Vec<u16> = vec![entry(f, name).unwrap()];
        let mut out: BS<String> = BS::new();
        while let Some(i) = todo.pop() {
            let i: usize = i as usize;
            if i >= seen.len() || seen[i] {
                continue;
            }
            seen[i] = true;
            if text(f, i, "StepName").as_deref() == Some("Complete") {
                out.insert(text(f, i, "ChallengeName").unwrap());
            }
            match (&f.events[i].kind, who(f, i)) {
                (Kind::Switch { cases, .. }, Some((PLAYER, IS_CHILD))) => todo.extend(cases.iter().filter(|c| c.val == age).map(|c| c.ev)),
                (Kind::Sub { next, flow, entry: sub, .. }, _) => {
                    todo.push(*next);
                    if flow.is_empty() {
                        todo.extend(entry(f, sub));
                    }
                }
                (k, _) => todo.extend(nexts(k)),
            }
        }
        out
    }

    #[test]
    fn every_dungeon_still_counts_as_done_when_its_arrival_scene_is_left_out() {
        let Some(mut rf) = real() else {
            return;
        };
        let cat: Cat = load().unwrap();
        let rows: HM<String, Row> = table(&mut rf).unwrap();
        let quests: [&str; 8] = ["Get_StoneOfForest", "Get_StoneOfFire", "Get_StoneOfWater", "SageOfForest", "SageOfFire", "SageOfWater", "SageOfShadow", "SageOfSpirit"];
        let l: Layout = Layout::vanilla();
        let mut to: Vec<[Landing; 2]> = landings(&mut rf, &cat, &l, &SAME).unwrap();
        for x in to.iter_mut().flatten() {
            x.own = false;
        }
        let mut b: Bf = vanilla(&mut rf);
        patch(&mut b, &to, &rows, &SAME).unwrap();
        for (n, (_, name)) in BOSS_WARPS.iter().enumerate() {
            for a in 0..2 {
                let got: BS<String> = steps_done(flow(&b), name, a);
                assert!(got.contains(quests[n]), "{name} {a}: {got:?}");
            }
        }
    }

    fn reached(f: &Flow, name: &str, age: u32) -> Vec<usize> {
        let mut seen: Vec<bool> = vec![false; f.events.len()];
        let mut todo: Vec<u16> = vec![entry(f, name).unwrap()];
        while let Some(i) = todo.pop() {
            let i: usize = i as usize;
            if i >= seen.len() || seen[i] {
                continue;
            }
            seen[i] = true;
            match (&f.events[i].kind, who(f, i)) {
                (Kind::Switch { cases, .. }, Some((PLAYER, IS_CHILD))) => todo.extend(cases.iter().filter(|c| c.val == age).map(|c| c.ev)),
                (k, _) => todo.extend(nexts(k)),
            }
        }
        (0..seen.len()).filter(|&i| seen[i]).collect()
    }

    /// Under a few door pairings, the warp of every boss ends the dungeon whose door led to it,
    /// never its own (unless that is its own door), still gives its own reward and marks its own
    /// warp as run.
    #[test]
    fn a_boss_behind_another_door_clears_that_dungeon_and_not_its_own() {
        let Some(mut rf) = real() else {
            return;
        };
        let cat: Cat = load().unwrap();
        let rows: HM<String, Row> = table(&mut rf).unwrap();
        let quests: [&str; 8] = ["Get_StoneOfForest", "Get_StoneOfFire", "Get_StoneOfWater", "SageOfForest", "SageOfFire", "SageOfWater", "SageOfShadow", "SageOfSpirit"];
        let pairings: [[usize; 8]; 4] = [[1, 2, 0, 4, 5, 6, 7, 3], [2, 0, 1, 7, 3, 4, 5, 6], [3, 1, 2, 0, 4, 5, 7, 6], [7, 6, 5, 4, 3, 2, 1, 0]];
        for to_boss in pairings {
            let p: crate::boss_shuffle::Pairing = crate::boss_shuffle::Pairing { to: to_boss };
            let src: [usize; 8] = std::array::from_fn(|b| p.from(b));
            let to: Vec<[Landing; 2]> = landings(&mut rf, &cat, &Layout::vanilla(), &src).unwrap();
            let mut b: Bf = vanilla(&mut rf);
            crate::boss_shuffle::patch_endings(&mut b).unwrap();
            // Events from here on are copies of other dungeons' endings (the credit), which may
            // ask about any quest.
            let own_events: usize = flow(&b).events.len();
            patch(&mut b, &to, &rows, &src).unwrap();
            assert_eq!(Bf::parse(&b.write().unwrap()).unwrap(), b);
            let f: &Flow = flow(&b);
            for boss in 0..8 {
                let (name, c): (&str, usize) = (BOSS_WARPS[boss].1, src[boss]);
                let tag: &str = crate::boss_shuffle::arena::ARENAS[boss].tag;
                for a in 0..2u32 {
                    let got: BS<String> = steps_done(f, name, a);
                    // An own landing plays the dungeon's own arrival, which completes the quest.
                    assert!(to[boss][a as usize].own || got.contains(quests[c]), "{name} behind {} {a}: {got:?}", quests[c]);
                    let at: Vec<usize> = reached(f, name, a);
                    assert!(at.iter().any(|&i| f.events[i].name.starts_with("OOTRRReward")), "{name} {a} gives no reward");
                    if c == boss {
                        continue;
                    }
                    assert!(!to[boss][a as usize].own, "{name} {a}");
                    assert!(!got.contains(quests[boss]), "{name} behind {} {a} still ends its own dungeon: {got:?}", quests[c]);
                    let marks: bool = at.iter().any(|&i| text(f, i, "GameDataName").as_deref() == Some(crate::boss_shuffle::arena::done(tag).as_str()));
                    assert!(marks, "{name} {a} never marks its warp as run");
                    let mine: String = format!("OOTRR_Boss{tag}_");
                    let asks: bool = at.iter().any(|&i| matches!(f.events[i].kind, Kind::Switch { .. }) && text(f, i, "GameDataName").is_some_and(|g| g.starts_with(&mine) && g.ends_with("_Exp")));
                    assert!(asks, "{name} {a} never asks whether its warp ran");
                    for &i in at.iter().filter(|i| **i < own_events) {
                        if let Some(g) = text(f, i, "GameDataName") {
                            assert!(!g.starts_with(&format!("{}_Is", quests[boss])) || quests[c] == quests[boss], "{name} {a} still asks {g}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn no_other_scene_a_blue_warp_plays_holds_a_map_change_of_its_own() {
        let Some(mut rf) = real() else {
            return;
        };
        let b: Bf = vanilla(&mut rf);
        let f: &Flow = flow(&b);
        let mut scenes: BS<String> = BS::new();
        for (_, name) in BOSS_WARPS {
            for i in reach(f, entry(f, name).unwrap()) {
                if who(f, i) == Some((SCENE, TRANSITION)) {
                    scenes.insert(text(f, i, "EventName").unwrap());
                }
            }
        }
        let mut holding: BS<String> = BS::new();
        for scene in &scenes {
            let Ok(raw) = rf.read_zs(&format!("Event/EventFlow/{scene}.bfevfl.zs")) else { continue };
            let s: Bf = Bf::parse(&raw).unwrap();
            if s.flows.iter().any(|g| !fixed_changes(g, 0..g.events.len()).is_empty()) {
                holding.insert(scene.clone());
            }
        }
        let known: BS<String> = SCENE_WARPS.iter().map(|x| x.0.to_string()).collect();
        assert_eq!(holding, known);
    }

    fn flow(b: &Bf) -> &Flow {
        b.flows.iter().find(|f| f.name == ENDING_FLOW).unwrap()
    }

    fn lands(f: &Flow, name: &str, age: u32) -> Vec<(String, String)> {
        let mut seen: Vec<bool> = vec![false; f.events.len()];
        let mut todo: Vec<u16> = vec![entry(f, name).unwrap()];
        let mut out: Vec<(String, String)> = Vec::new();
        while let Some(i) = todo.pop() {
            let i: usize = i as usize;
            if i >= seen.len() || seen[i] {
                continue;
            }
            seen[i] = true;
            if who(f, i) == Some((SYSTEM, CHANGE)) {
                let map: String = text(f, i, "NextBanc").unwrap();
                if map != "SageRoom" {
                    out.push((map, text(f, i, "NextStartPos").unwrap()));
                }
            }
            match (&f.events[i].kind, who(f, i)) {
                (Kind::Switch { cases, .. }, Some((PLAYER, IS_CHILD))) => todo.extend(cases.iter().filter(|c| c.val == age).map(|c| c.ev)),
                (k, _) => todo.extend(nexts(k)),
            }
        }
        out.sort();
        out.dedup();
        out
    }

    fn start_exists(rf: &mut Romfs, map: &str, start: &str) -> bool {
        let y: Byml = table_of(rf, STARTS[0]);
        row_of(&y, map, start, "Trans").is_some()
    }

    fn check(rf: &mut Romfs, l: &Layout) -> Bf {
        let cat: Cat = load().unwrap();
        let to: Vec<[Landing; 2]> = landings(rf, &cat, l, &SAME).unwrap();
        let mut b: Bf = vanilla(rf);
        let rows: HM<String, Row> = table(rf).unwrap();
        patch(&mut b, &to, &rows, &SAME).unwrap();
        assert_eq!(Bf::parse(&b.write().unwrap()).unwrap(), b);
        let how: Ask = ask(&b).unwrap();
        for (scene, _, boss) in SCENE_WARPS {
            let mut s: Bf = read(rf, scene);
            patch_scene(&mut s, scene, &to[boss], &how).unwrap();
            assert_eq!(Bf::parse(&s.write().unwrap()).unwrap(), s);
            let g: &Flow = s.flows.iter().find(|f| f.name == scene).unwrap();
            assert!(patch_scene(&mut s.clone(), scene, &to[boss], &how).is_err());
            for i in fixed_changes(g, 0..g.events.len()) {
                let map: String = text(g, i, "NextBanc").unwrap();
                assert!(to[boss].iter().any(|x| x.banc == map), "{scene}: {map}");
            }
        }
        for (n, (_, name)) in BOSS_WARPS.iter().enumerate() {
            for (a, age) in AGES.iter().enumerate() {
                let got: Vec<(String, String)> = lands(flow(&b), name, a as u32);
                assert!(!got.is_empty(), "{name} {age}");
                let spot: usize = l.spot_of(find(BOSSES[n]).unwrap());
                if has_arrival(&cat, spot, a).unwrap() {
                    for (map, start) in &got {
                        assert!(map.ends_with(&format!("_{age}")), "{name} {age} lands in {map} {l:?}");
                        assert!(start_exists(rf, map, start), "{name} {age}: {map} has no start {start}");
                    }
                }
                if !(BOSSES[n] == "Deku Tree" && to[n][a].own) {
                    assert!(got.iter().all(|x| x.0 == to[n][a].banc), "{name} {age}: {got:?}");
                }
            }
        }
        assert!(patch(&mut b, &to, &rows, &SAME).is_err());
        b
    }

    #[test]
    fn every_blue_warp_keeps_links_age_and_lands_on_a_real_start_with_the_dungeons_in_place() {
        let Some(mut rf) = real() else {
            return;
        };
        check(&mut rf, &Layout::vanilla());
    }

    #[test]
    fn every_blue_warp_keeps_links_age_wherever_its_dungeon_sits() {
        let Some(mut rf) = real() else {
            return;
        };
        let cat: Cat = load().unwrap();
        let mut tried: usize = 0;
        for a in 0..DUNGEONS.len() {
            for b in a + 1..DUNGEONS.len() {
                let mut l: Layout = Layout::vanilla();
                l.at.swap(a, b);
                if crate::entr::layout::ages_fit(&cat, &l).unwrap().is_empty() {
                    check(&mut rf, &l);
                    tried += 1;
                }
            }
        }
        assert!(tried > 20, "{tried}");
    }

    fn flips(f: &Flow, l: &Layout) -> usize {
        let cat: Cat = load().unwrap();
        let mut n: usize = 0;
        for (b, (_, name)) in BOSS_WARPS.iter().enumerate() {
            let j: usize = find(BOSSES[b]).unwrap();
            for age in crate::entr::layout::inside(&cat, l.spot_of(j), j).unwrap() {
                let a: usize = usize::from(age == "adult");
                if lands(f, name, a as u32).iter().any(|(map, _)| !map.ends_with(&format!("_{}", AGES[a]))) {
                    n += 1;
                }
            }
        }
        n
    }

    #[test]
    fn the_unpatched_flow_changes_links_age_and_the_patched_one_never_does() {
        let Some(mut rf) = real() else {
            return;
        };
        let cat: Cat = load().unwrap();
        let rows: HM<String, Row> = table(&mut rf).unwrap();
        let (mut before, mut after, mut layouts): (usize, usize, usize) = (0, 0, 0);
        for a in 0..DUNGEONS.len() {
            for b in a + 1..DUNGEONS.len() {
                let mut l: Layout = Layout::vanilla();
                l.at.swap(a, b);
                if !crate::entr::layout::ages_fit(&cat, &l).unwrap().is_empty() {
                    continue;
                }
                let plain: Bf = vanilla(&mut rf);
                before += flips(flow(&plain), &l);
                let to: Vec<[Landing; 2]> = landings(&mut rf, &cat, &l, &SAME).unwrap();
                let mut fixed: Bf = vanilla(&mut rf);
                patch(&mut fixed, &to, &rows, &SAME).unwrap();
                after += flips(flow(&fixed), &l);
                layouts += 1;
            }
        }
        eprintln!("age changes over {layouts} layouts: unpatched {before}, patched {after}");
        assert!(before > 0);
        assert_eq!(after, 0);
    }

    const PLACES: [(&str, &str, &[&str]); 8] = [
        ("KF Outside Deku Tree", "KokiriForest", &["WarpFromDekuTree", "WarpFromDekuTree_2", "WarpFromForestTemple"]),
        ("Death Mountain", "DeathMountainTrail", &["DodongoCavernFront"]),
        ("Zoras Fountain", "ZoraFountain", &["EntrancePos", "ClearJabuJabu"]),
        ("Sacred Forest Meadow", "SacredForestMeadow", &["ForestMinuet"]),
        ("DMC Central Local", "DeathMountainCrater", &["FireBolero"]),
        ("Lake Hylia", "HyruleField", &["WaterSerenade"]),
        ("Graveyard Warp Pad Region", "Graveyard", &["ShadowNocturne"]),
        ("Desert Colossus", "DesertColossus", &["SpiritRequiem"]),
    ];

    #[test]
    fn with_entrances_off_every_warp_keeps_links_age_and_lands_where_the_logic_says() {
        let Some(mut rf) = real() else {
            return;
        };
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let w: crate::world::World = crate::slice::logic::world(&d).unwrap();
        let g: crate::slice::generate::Generated =
            crate::slice::generate::generate_data(&d, &crate::settings::Settings::default(), "warps off", &crate::slice::generate::GenOpts::default()).unwrap();
        assert!(g.seed_file.entrances.is_empty());
        let start: Bf = vanilla(&mut rf);
        let mut late: Vec<Out> = Vec::new();
        crate::dungeon_grant::merge(&mut rf, &mut late, ENDING_FILE, |_| start.write()).unwrap();
        crate::entr::story::stage(&mut rf, &g.seed_file, &mut late, P::new("no such work folder")).unwrap();
        let o: &Out = late.iter().find(|o| o.path == ENDING_FILE).unwrap();
        let b: Bf = Bf::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
        let jabu: Bf = match late.iter().find(|o| o.path.ends_with("Dm_InsideJabu_Jabu_0050.bfevfl.zs")) {
            Some(o) => Bf::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap(),
            None => read(&mut rf, SCENE_WARPS[0].0),
        };
        let mut bad: Vec<String> = Vec::new();
        for (n, (_, name)) in BOSS_WARPS.iter().enumerate() {
            let exits: Vec<&crate::world::Exit> = w.exits.iter().filter(|x| x.name.starts_with(&format!("{} -> ", WARPS[n]))).collect();
            assert_eq!(exits.len(), 1);
            let place: &str = &w.regions[exits[0].to].name;
            let (_, map, starts) = *PLACES.iter().find(|p| p.0 == place).unwrap_or(&(place, "", &[]));
            for (a, age) in AGES.iter().enumerate() {
                let mut got: Vec<(String, String)> = lands(flow(&b), name, a as u32);
                if n == SCENE_WARPS[0].2 {
                    let f: &Flow = jabu.flows.iter().find(|f| f.name == SCENE_WARPS[0].0).unwrap();
                    for entry in &f.entries {
                        got.extend(lands(f, &entry.name, a as u32));
                    }
                }
                assert!(!got.is_empty(), "{name} {age}");
                for (m, s) in got {
                    if m != format!("{map}_{age}") || !starts.contains(&s.as_str()) || !start_exists(&mut rf, &m, &s) {
                        bad.push(format!("{} {age}: {m} {s}, the logic says {place}", WARPS[n]));
                    }
                }
            }
        }
        eprintln!("warps that differ: {}", bad.len());
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn no_age_that_can_be_inside_a_dungeon_is_without_an_arrival() {
        let cat: Cat = load().unwrap();
        let mut seen: usize = 0;
        for spot in 0..DUNGEONS.len() {
            for boss in BOSSES {
                let back: &Door = cat.door(DUNGEONS[spot].back).unwrap();
                let ages: BS<String> = crate::entr::layout::inside(&cat, spot, find(boss).unwrap()).unwrap();
                if ages.iter().all(|a| back.ok_for(a)) {
                    for a in ages {
                        assert!(has_arrival(&cat, spot, usize::from(a == "adult")).unwrap(), "{boss} behind {}: {a}", DUNGEONS[spot].name);
                        seen += 1;
                    }
                }
            }
        }
        assert!(seen > 50, "{seen}");
    }

    #[test]
    fn the_logic_place_of_every_spot_is_where_its_own_warp_led_and_the_doorstep_elsewhere() {
        for (n, boss) in BOSSES.iter().enumerate() {
            assert_eq!(region(find(boss).unwrap()).unwrap(), PLACES[n].0);
        }
        for (spot, c) in DUNGEONS.iter().enumerate() {
            let r: &str = region(spot).unwrap();
            match pad(spot, 1) {
                Some(p) => assert_eq!((r, p.0), PLACES.iter().find(|x| x.0 == r).map(|x| (x.0, x.1)).unwrap()),
                None => assert_eq!(r, c.exit.1),
            }
        }
    }

    fn spots(rf: &mut Romfs, map: &str, gyaml: &str, name: Option<&str>) -> Vec<Vec<f32>> {
        let dir: &str = map.rsplit_once('_').unwrap().0;
        let mut out: Vec<Vec<f32>> = Vec::new();
        for kind in ["Static", "Dynamic"] {
            let y: Byml = Byml::parse(&rf.read_zs(&format!("Banc/{dir}/{map}_{kind}.bcett.byml.zs")).unwrap()).unwrap();
            for a in y.root.get("Actors").and_then(|a| a.as_arr()).unwrap() {
                let text = |k: &str| a.get(k).and_then(|v| v.as_str());
                if text("Gyaml") == Some(gyaml) && name.map_or(true, |n| text("Name") == Some(n)) {
                    let at: &[Node] = a.get("Translate").and_then(|t| t.as_arr()).unwrap();
                    out.push(at.iter().map(|v| if let Node::F32(x) = v { *x } else { panic!("{map} {gyaml}") }).collect());
                }
            }
        }
        out
    }

    fn row_of(y: &Byml, map: &str, start: &str, key: &str) -> Option<Vec<f32>> {
        let at: &[Node] = y.root.get(map)?.get(start)?.get(key)?.as_arr()?;
        at.iter().map(|v| if let Node::F32(x) = v { Some(*x) } else { None }).collect()
    }

    fn table_of(rf: &mut Romfs, file: &str) -> Byml {
        Byml::parse(&rf.read_zs(file).unwrap()).unwrap()
    }

    fn place_of(rf: &mut Romfs, map: &str, start: &str) -> Vec<f32> {
        let y: Byml = table_of(rf, STARTS[0]);
        row_of(&y, map, start, "Trans").unwrap_or_else(|| panic!("{map} {start} is not in the start table"))
    }

    #[test]
    fn every_start_a_blue_warp_can_land_on_is_a_row_of_the_game_start_table() {
        let Some(mut rf) = real() else {
            return;
        };
        let y: Byml = table_of(&mut rf, STARTS[0]);
        let mut seen: usize = 0;
        for spot in 0..DUNGEONS.len() {
            for age in 0..2 {
                if let Some((map, start, _)) = pad(spot, age) {
                    let m: String = format!("{map}_{}", AGES[age]);
                    assert!(row_of(&y, &m, start, "Trans").is_some() && row_of(&y, &m, start, "Rot").is_some(), "{m} {start}");
                    seen += 1;
                }
            }
        }
        assert!(seen >= 14, "{seen}");
    }

    #[test]
    fn a_blue_warp_to_a_temple_door_lands_on_the_medallion_platform_at_the_songs_start() {
        let Some(mut rf) = real() else {
            return;
        };
        let cat: Cat = load().unwrap();
        let temples: [(&str, &str, &str); 5] = [
            ("Forest Temple", "ForestMinuet", "Obj_WarpPoint_A_02"),
            ("Fire Temple", "FireBolero", "Obj_DeathMtCrater_WarpPoint_A_01"),
            ("Water Temple", "WaterSerenade", "Obj_LakeHrl_WarpPoint_A_01"),
            ("Shadow Temple", "ShadowNocturne", "Obj_Graveyard_WarpPoint_A_01"),
            ("Spirit Temple", "SpiritRequiem", "Obj_DesertColossus_WarpPoint_A_01"),
        ];
        let mut checked: usize = 0;
        for (temple, song, platform) in temples {
            for (n, boss) in BOSSES.iter().enumerate() {
                let mut l: Layout = Layout::vanilla();
                l.at.swap(find(temple).unwrap(), find(boss).unwrap());
                if !crate::entr::layout::ages_fit(&cat, &l).unwrap().is_empty() {
                    continue;
                }
                let to: [Landing; 2] = landings(&mut rf, &cat, &l, &SAME).unwrap().swap_remove(n);
                for to in to {
                    assert_eq!(to.start, song, "{boss} behind {temple}");
                    let pads: Vec<Vec<f32>> = vec![place_of(&mut rf, &to.banc, song)];
                    let discs: Vec<Vec<f32>> = spots(&mut rf, &to.banc, platform, None);
                    assert!(discs.len() == 1, "{} {song}", to.banc);
                    for p in pads {
                        let d: f32 = p.iter().zip(&discs[0]).map(|(a, b)| (a - b) * (a - b)).sum::<f32>().sqrt();
                        assert!(d < 1.5, "{boss} behind {temple}: {} {song} {d} from the platform", to.banc);
                    }
                    checked += 1;
                }
            }
        }
        eprintln!("landings checked against the platform: {checked}");
        assert!(checked >= 5 * 2 * 4, "{checked}");
    }

    #[test]
    fn an_adult_warp_to_the_deku_tree_lands_where_the_player_stood_in_the_clearing() {
        let Some(mut rf) = real() else {
            return;
        };
        let cat: Cat = load().unwrap();
        let deku: usize = find("Deku Tree").unwrap();
        let vanilla: Vec<f32> = place_of(&mut rf, CLEARING.0, CLEARING.1);
        eprintln!("vanilla start point {vanilla:?}");
        assert!((vanilla[0] - 78.33).abs() < 0.01, "{vanilla:?}");
        for (n, boss) in BOSSES.iter().enumerate() {
            let mut l: Layout = Layout::vanilla();
            l.at.swap(deku, find(boss).unwrap());
            let to: Landing = landings(&mut rf, &cat, &l, &SAME).unwrap().swap_remove(n)[1].clone();
            assert_eq!(to, Landing { banc: CLEARING.0.to_string(), start: CLEARING.1.to_string(), own: false }, "{boss}");
        }
        let to: Vec<[Landing; 2]> = landings(&mut rf, &cat, &Layout::vanilla(), &SAME).unwrap();
        let mut late: Vec<Out> = Vec::new();
        clearing(&mut rf, &to, &mut late, P::new("no such work folder")).unwrap();
        let tables: Vec<&str> = STARTS.into_iter().enumerate().filter(|(n, f)| *n == 0 || rf.has(f).unwrap()).map(|(_, f)| f).collect();
        assert_eq!(late.iter().map(|o| o.path.as_str()).collect::<Vec<&str>>(), tables);
        for (o, file) in late.iter().zip(&tables) {
            let got: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let mut want: Byml = table_of(&mut rf, file);
            let rot: Option<Vec<f32>> = row_of(&want, CLEARING.0, CLEARING.1, "Rot");
            assert!(rot.is_some());
            assert_eq!(row_of(&got, CLEARING.0, CLEARING.1, "Trans"), Some(vec![88.054_f32, 115.302, -24.756]), "{file}");
            assert_eq!(row_of(&got, CLEARING.0, CLEARING.1, "Rot"), rot, "{file}");
            want.root.get_mut(CLEARING.0).and_then(|m| m.get_mut(CLEARING.1)).unwrap().set("Trans", Node::Arr([88.054_f32, 115.302, -24.756].iter().map(|v| Node::F32(*v)).collect()));
            assert_eq!(got, want, "{file}: more than the one row differs");
        }
    }

    #[test]
    fn no_entry_of_the_patched_ending_flow_reaches_phantom_ganons_old_scene_in_kokiri_forest() {
        let Some(mut rf) = real() else {
            return;
        };
        let deku: usize = find("Deku Tree").unwrap();
        let mut seen: usize = 0;
        let mut layouts: Vec<Layout> = vec![Layout::vanilla()];
        for boss in BOSSES {
            let mut l: Layout = Layout::vanilla();
            l.at.swap(deku, find(boss).unwrap());
            layouts.push(l);
        }
        for l in layouts {
            let b: Bf = check(&mut rf, &l);
            let f: &Flow = flow(&b);
            for (_, name) in BOSS_WARPS {
                for i in reach(f, entry(f, name).unwrap()) {
                    assert_ne!(text(f, i, "BootEventName").as_deref(), Some("ForestTemple_SageOfForest_EscapeFromTempleOutSide"), "{name} reaches event {i}");
                    assert_ne!(text(f, i, "NextBanc").as_deref(), Some("SageRoom"), "{name} reaches event {i}");
                    seen += 1;
                }
            }
        }
        assert!(seen > 100, "{seen}");
    }

    #[test]
    fn a_boss_behind_another_door_lands_outside_that_door() {
        let Some(mut rf) = real() else {
            return;
        };
        let cat: Cat = load().unwrap();
        let mut l: Layout = Layout::vanilla();
        l.at.swap(find("Deku Tree").unwrap(), find("Forest Temple").unwrap());
        let to: Vec<[Landing; 2]> = landings(&mut rf, &cat, &l, &SAME).unwrap();
        assert_eq!(to[0][1].banc, "SacredForestMeadow_Adult");
        assert_eq!(to[3][1].banc, "KokiriForest_Adult");
        assert_eq!(to[3][0], Landing { banc: "KokiriForest_Child".to_string(), start: "WarpFromDekuTree".to_string(), own: false });
        let b: Bf = check(&mut rf, &l);
        let f: &Flow = flow(&b);
        assert!(f.events.iter().any(|e| e.name.starts_with(PREFIX) && matches!(&e.kind, Kind::Action { params: Some(p), .. } if matches!(p.get("ChallengeName"), Some(Val::Str(s)) if s == "SageOfForest"))));
    }
}
