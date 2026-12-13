use std::collections::{BTreeSet as BS, HashMap as HM};

use crate::error::Res;
use crate::settings::menu::{control, Control};
use crate::settings::model::{Kind as K, Setting, Value as Va};
use crate::settings::{schema, Settings};
use crate::shops::plan::Level as L;
use crate::slice::data::Data;
use crate::slice::generate::{pooled, shuffled};
use crate::slice::pick::Pick;
use crate::slice::plando::Entry;
use crate::slice::support::{plan, Keep as Kp, Plan, Songs as Sg};
use crate::world::{LocId, Placement, World};

use super::{box_of, cond, is_open, Need, Open, Tally, BOXES, OPEN};

pub const SEED: &str = "key item locations";
const MOST: L = L::Deals(crate::shops::plan::MOST);
const LEAST: L = L::Shuffle;
const LETTER: &str = "LH Ruto's Letter";
const GROTTO: &str = "HF Paradox Deku Scrub Grotto";
const NO_CONTROL: &str = "The page has no switch for it. A preset or Reset all puts it back.";
const SONGS_PIN: &str = "Songs is on Song locations, so songs stay on song spots, ticked or not.";
const REWARDS_PIN: &str = "Dungeon Rewards is on End of dungeons, so Stones and Medallions stay at the end of dungeons, ticked or not.";
const LACS_PIN: &str = "Ganon's Boss Key still goes to the Light Arrows cutscene, ticked or not.";
const RANDOM_SHOPS: &str = "With Random Shopsanity the number of deals varies from game to game. The largest number is the most.";
const SILVER_PIN: &str = "Silver Rupees still go into their chests, ticked or not.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceBox {
    pub id: &'static str,
    pub count: Option<usize>,
    pub counts: Vec<usize>,
    pub tip: String,
    pub goto: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PagePlaces {
    pub boxes: Vec<PlaceBox>,
    pub warning: String,
}

struct Run {
    free: Vec<(String, &'static str)>,
    pins: Vec<(&'static str, &'static str)>,
    look: super::Look,
    all: bool,
}

fn run(d: &Data, s: &Settings, level: Option<L>, forced: &[String], full: bool) -> Res<Run> {
    let mut p: Plan = plan(s)?;
    let room: crate::shops::layout::Room = crate::shops::rules::room(d, &p)?;
    let mut shops: crate::shops::Opts = p.shops;
    shops.level = level.unwrap_or(shops.level);
    let lay: Option<crate::shops::Layout> = crate::shops::layout::of_with(&shops, SEED, room, forced)?;
    let owned: Option<Data> = crate::slice::generate::seed_data(d, &p, lay.as_ref())?;
    let d: &Data = owned.as_ref().unwrap_or(d);
    let (w, vanilla, pk): (World, Placement, Pick) = shuffled(d, &mut p, lay.as_ref(), SEED)?;
    let base: Placement = pooled(d, s, &w, &mut p, &vanilla, &pk.free, SEED)?;
    let mut free: Vec<(String, &'static str)> = Vec::with_capacity(pk.free.len());
    for l in pk.free.iter().map(|l: &LocId| &w.locs[*l]).filter(|l| !p.excluded.contains(&l.name)) {
        free.push((l.name.clone(), box_of(d, &l.name)?));
    }
    if !full {
        return Ok(Run { free, pins: Vec::new(), look: super::Look { tally: Tally { open: 0, need: 0 }, stuck: None }, all: p.places.all() });
    }
    let pins: Vec<(&'static str, &'static str)> = pins(d, &p, &free);
    Ok(Run { free, pins, look: super::look(d, &w, &p, &pk.free, &base), all: p.places.all() })
}

fn pins(d: &Data, p: &Plan, free: &[(String, &'static str)]) -> Vec<(&'static str, &'static str)> {
    let silver: bool = p.silver && free.iter().any(|f| f.1 == "chests" && crate::slice::silver::chest_ok(d, &f.0));
    [
        (p.songs == Sg::Own, "songs", SONGS_PIN),
        (p.rewards.dungeon_own, "rewards", REWARDS_PIN),
        (p.keys.ganon == Kp::Lacs, "givers", LACS_PIN),
        (silver, "chests", SILVER_PIN),
    ]
    .into_iter()
    .filter(|x| x.0)
    .map(|x| (x.1, x.2))
    .collect()
}

fn counted(d: &Data, s: &Settings, forced: &[String]) -> Res<Run> {
    if !s.text(crate::shops::plan::SETTING).is_ok_and(|v| v == "random") {
        return run(d, s, None, forced, true);
    }
    let mut most: Run = run(d, s, Some(MOST), forced, true)?;
    most.look.tally.need = run(d, s, Some(LEAST), forced, true)?.look.tally.need;
    Ok(most)
}

fn census(d: &Data, s: &Settings, forced: &[String]) -> Res<Run> {
    let random: bool = s.text(crate::shops::plan::SETTING).is_ok_and(|v| v == "random");
    run(d, s, random.then_some(MOST), forced, false)
}

type Combo = Vec<(&'static str, &'static str)>;

fn combos(o: &Open) -> Vec<Combo> {
    let mut out: Vec<Combo> = Vec::new();
    for alt in o.any {
        let mut now: Vec<Combo> = vec![Vec::new()];
        for n in alt.iter() {
            now = now
                .into_iter()
                .flat_map(|c| {
                    n.1.iter().map(move |v| {
                        let mut c: Combo = c.clone();
                        c.push((n.0, *v));
                        c
                    })
                })
                .collect();
        }
        for c in now {
            if !out.contains(&c) {
                out.push(c);
            }
        }
    }
    out
}

fn with_combo(s: &Settings, c: &Combo) -> Option<Settings> {
    let mut v: Settings = s.clone();
    for (k, x) in c {
        v.set(k, if *x == "on" { Va::Bool(true) } else { Va::s(x) }).ok()?;
    }
    Some(v)
}

type Seen = HM<Combo, Option<Vec<(&'static str, usize)>>>;

fn census_of(d: &Data, s: &Settings, forced: &[String], c: &Combo) -> Option<Vec<(&'static str, usize)>> {
    let r: Run = with_combo(s, c).and_then(|v| census(d, &v, forced).ok())?;
    Some(BOXES.iter().map(|b| (b.0, r.free.iter().filter(|f| f.1 == b.0).count())).collect())
}

fn census_all(d: &Data, s: &Settings, forced: &[String]) -> Seen {
    let mut all: Vec<Combo> = Vec::new();
    for (o, b) in OPEN.iter().zip(BOXES.iter()) {
        if is_open(s, b.0) {
            continue;
        }
        for c in combos(o) {
            if !all.contains(&c) {
                all.push(c);
            }
        }
    }
    let lanes: usize = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8);
    let size: usize = all.len().div_ceil(lanes).max(1);
    let mut seen: Seen = HM::new();
    std::thread::scope(|sc| {
        let hands: Vec<_> = all.chunks(size).map(|part| sc.spawn(move || part.iter().map(|c| (c.clone(), census_of(d, s, forced, c))).collect::<Vec<_>>())).collect();
        for h in hands {
            if let Ok(rows) = h.join() {
                seen.extend(rows);
            }
        }
    });
    seen
}

fn shut_counts(seen: &Seen, id: &'static str, o: &Open) -> Vec<usize> {
    let mut out: BS<usize> = BS::new();
    for c in combos(o) {
        let by: Option<&Vec<(&'static str, usize)>> = seen.get(&c).and_then(|x| x.as_ref());
        if let Some(n) = by.and_then(|x| x.iter().find(|y| y.0 == id)) {
            out.insert(n.1);
        }
    }
    out.into_iter().collect()
}

pub fn places(d: &Data, s: &Settings, plando: &[Entry]) -> PagePlaces {
    let forced: Vec<String> = plando.iter().map(|e| e.location.clone()).collect();
    let got: Option<Run> = counted(d, s, &forced).ok();
    let ticked: &[String] = s.items(super::SETTING).unwrap_or_default();
    let seen: Seen = if got.is_some() { census_all(d, s, &forced) } else { HM::new() };
    let boxes: Vec<PlaceBox> = BOXES
        .iter()
        .zip(OPEN.iter())
        .map(|((id, _, base), o)| {
            let id: &'static str = id;
            if !is_open(s, id) {
                let (mut tip, goto): (String, Option<&'static str>) = closed(s, o);
                let counts: Vec<usize> = if got.is_some() { shut_counts(&seen, id, o) } else { Vec::new() };
                if id == "shops" && combos(o).iter().any(|c| c.contains(&(crate::shops::plan::SETTING, "random"))) && counts.len() > 1 {
                    tip = format!("{tip}\n\n{RANDOM_SHOPS}");
                }
                return PlaceBox { id, count: Some(0), counts, tip, goto };
            }
            let here: Vec<&str> = got.iter().flat_map(|r| r.free.iter()).filter(|f| f.1 == id).map(|f| f.0.as_str()).collect();
            let mut tip: String = base.to_string();
            let pinned: Vec<String> = got.iter().flat_map(|r| r.pins.iter()).filter(|x| x.0 == id).map(|x| x.1.to_string()).collect();
            for n in note(d, s, id, ticked.iter().any(|t| t == id), &here).into_iter().chain(pinned) {
                tip = format!("{tip}\n\n{n}");
            }
            PlaceBox { id, count: got.as_ref().map(|_| here.len()), counts: Vec::new(), tip, goto: None }
        })
        .collect();
    let warning: String = got
        .filter(|r| !r.all)
        .and_then(|r| super::warning(&r.look))
        .unwrap_or_default();
    PagePlaces { boxes, warning }
}

fn holds(s: &Settings, n: &Need) -> bool {
    s.get(n.0).is_some_and(|v| cond(n.1).holds(v))
}

pub fn closed(s: &Settings, o: &Open) -> (String, Option<&'static str>) {
    let usable: Option<&&[Need]> = o.any.iter().find(|alt| alt.iter().all(|n| holds(s, n) || control(n.0).is_some()));
    let step: Option<(String, &'static str)> = usable.and_then(|alt| alt.iter().find(|n| !holds(s, n))).and_then(|n| action(s, o, n.0).map(|a| (a, n.0)));
    match step {
        Some((a, on)) => (format!("{} {a}", o.why), Some(on)),
        None => (format!("{} {NO_CONTROL}", o.why), None),
    }
}

fn opening(s: &Settings, o: &Open, on: &str) -> Vec<&'static str> {
    o.any
        .iter()
        .filter(|alt| alt.iter().all(|n| n.0 == on || control(n.0).is_none() || holds(s, n)))
        .flat_map(|alt| alt.iter().filter(|n| n.0 == on))
        .flat_map(|n| n.1.iter().copied())
        .collect()
}

struct Pickable {
    id: &'static str,
    label: &'static str,
    live: bool,
    offered: bool,
}

fn pickable(s: &Settings, c: &Control, st: &'static Setting) -> Vec<Pickable> {
    match c.view {
        Some(v) => v
            .opts
            .iter()
            .map(|o| Pickable { id: o.ours, label: o.label, live: o.live, offered: o.live && (o.needs.is_empty() || s.flag(o.needs).unwrap_or(false)) })
            .collect(),
        None => st.choices.iter().map(|x| Pickable { id: &x.id, label: &x.label, live: true, offered: true }).collect(),
    }
}

fn action(s: &Settings, o: &Open, on: &str) -> Option<String> {
    let c: Control = control(on)?;
    let st: &'static Setting = schema().get(on)?;
    let name: &str = c.view.map_or(st.label.as_str(), |v| v.label);
    let at: String = if c.page.id == "experimental" { "this page".to_string() } else { format!("the {} page", c.page.label) };
    let turn_on: String = format!("Turn on {name}, on {at}.");
    if st.kind == K::Toggle {
        return Some(turn_on);
    }
    let all: Vec<Pickable> = pickable(s, &c, st);
    let want: Vec<&str> = opening(s, o, on);
    let off: &Va = st.off_value();
    if all.iter().filter(|x| x.live && *off != Va::s(x.id)).all(|x| want.contains(&x.id)) {
        return Some(turn_on);
    }
    let offered: Vec<&Pickable> = all.iter().filter(|x| x.offered).collect();
    let fit: Vec<&str> = offered.iter().filter(|x| want.contains(&x.id)).map(|x| x.label).collect();
    let tail: bool = offered.iter().rev().take(fit.len()).all(|x| want.contains(&x.id));
    let list: String = match fit.as_slice() {
        [] => return None,
        [one] => one.to_string(),
        [first, _, _, ..] if tail => format!("{first} or more"),
        [head @ .., last] => format!("{} or {last}", head.join(", ")),
    };
    Some(format!("Set {name} to {list}, on {at}."))
}

fn numbered(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

fn are(n: usize) -> &'static str {
    if n == 1 { "is" } else { "are" }
}

fn note(d: &Data, s: &Settings, id: &str, ticked: bool, here: &[&str]) -> Option<String> {
    let n: usize = here.len();
    if n == 0 {
        return None;
    }
    let set = |k: &str, v: &str| s.text(k).is_ok_and(|x| x == v);
    if id == "shops" {
        return set(crate::shops::plan::SETTING, "random").then(|| format!("Shopsanity is Random, so the number of deals varies from game to game. {n} is the most."));
    }
    if !ticked {
        return None;
    }
    let loose_off: bool = set("shuffle_freestanding_items", "off");
    match id {
        "chests" if set("shuffle_chests", "off") => {
            let kind: &str = if here.iter().all(|x| crate::slice::pickups::HELD.iter().any(|h| h.0 == *x)) { "Piece of Heart " } else { "" };
            Some(format!("Chest shuffle is off, but {} {} still shuffled.", numbered(n, &format!("{kind}chest"), &format!("{kind}chests")), are(n)))
        }
        "hearts" if loose_off => Some("Freestanding Items is off, but Pieces of Heart on the ground are always shuffled.".to_string()),
        "loose" if loose_off => Some(loose(d, here)),
        "skulltulas" if set("shuffle_skulltulas", "off") => {
            let which: String = if n == 1 { "1 Skulltula House reward is".to_string() } else { format!("the {n} Skulltula House rewards are") };
            Some(format!("Gold Skulltulas is off, but {which} still shuffled."))
        }
        "scrubs" if !s.flag("shuffle_scrubs_a").unwrap_or(false) => {
            let which: String = if here == [GROTTO] { "the Hyrule Field grotto scrub".to_string() } else { numbered(n, "Business Scrub", "Business Scrubs") };
            Some(format!("Shuffle Scrubs is off, but {which} {} still shuffled.", are(n)))
        }
        _ => None,
    }
}

fn loose(d: &Data, here: &[&str]) -> String {
    if here == [LETTER] {
        return "Freestanding Items is off, but Ruto's Letter in Lake Hylia is still shuffled.".to_string();
    }
    let n: usize = here.len();
    let letter: usize = here.iter().filter(|x| **x == LETTER).count();
    let keys: usize = here.iter().filter(|x| d.cat.by_name(x).is_some_and(|c| c.kind == "key")).count();
    let silver: usize = here.iter().filter(|x| crate::slice::silver::is_spot(x)).count();
    let mut parts: Vec<String> = Vec::new();
    if letter > 0 {
        parts.push("Ruto's Letter in Lake Hylia".to_string());
    }
    if keys > 0 {
        parts.push(numbered(keys, "small key", "small keys"));
    }
    if silver > 0 {
        parts.push(numbered(silver, "silver rupee spot", "silver rupee spots"));
    }
    let list: String = match parts.as_slice() {
        _ if letter + keys + silver != n => String::new(),
        [] => String::new(),
        [one] => format!(": {one}"),
        [head @ .., last] => format!(": {} and {last}", head.join(", ")),
    };
    format!("Freestanding Items is off, but {n} of these places {} still shuffled{list}.", are(n))
}

#[cfg(test)]
mod tests;
