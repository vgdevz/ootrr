//! What the gossip stones say. A seed's 40 stones share a mix of hints:
//! - Way of the Hero: an area that holds an item the seed cannot be beaten without (two stones each).
//! - Foolish: an area whose shuffled locations hold nothing the logic values (two stones each).
//! - Items: where an important item lies (a few get two stones).
//! - Junk: where a junk item lies, so an item hint is not always good news.
//! - Jokes: useless lines (crate::hints::jokes).
//!
//! No hint is told by more than COPIES stones, unless the seed has too little to say to fill them all.

use std::collections::{BTreeMap as BM, BTreeSet as BS};

use super::{area_of, candidates, item_text, sentence, Hint, LABEL, MINOR, SKIP};
use crate::error::Res;
use crate::rng::Rng;
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::world::{LocId, Placement, World};

/// The most stones that tell the same hint.
pub const COPIES: usize = 2;
/// Way of the Hero areas, two stones each.
pub const HERO: usize = 4;
/// Foolish areas, two stones each.
pub const FOOL: usize = 3;
/// Important item hints; the first DOUBLED of them get two stones.
pub const ITEMS: usize = 8;
pub const DOUBLED: usize = 3;
pub const SOULS: usize = 3;
/// Junk item hints, one stone each.
pub const JUNK: usize = 4;
/// Jokes, one stone each.
pub const JOKES: usize = 4;
/// A foolish area needs at least this many shuffled locations, or the hint says next to nothing.
pub const FOOL_SPOTS: usize = 2;

/// Dungeon items that only open their own dungeon. Needed in their own dungeon they do not make it
/// a Way of the Hero area (the dungeon's real prize does); needed elsewhere they do.
pub const LOCAL: [&str; 9] = [
    "SmallKey",
    "BossKey",
    "GanonBossKey",
    "SmallKeyRing",
    "SilverRupee",
    "HideoutSmallKey",
    "HideoutSmallKeyRing",
    "TCGSmallKey",
    "TCGSmallKeyRing",
];
/// The item kinds a junk hint may name.
pub const JUNK_KINDS: [&str; 3] = ["Item", "Refill", "Drop"];
pub const NOT_JUNK: [&str; 4] = ["Nothing", "Fairy Drop", "Sold Out", "Business Scrub Seed"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    Item(Hint),
    Hero(String),
    Fool(String),
    Joke(&'static str),
}

impl Said {
    pub fn text(&self) -> String {
        match self {
            Said::Item(h) => sentence(h),
            Said::Hero(p) => format!("They say that {p} is on the way of the hero."),
            Said::Fool(p) => format!("They say that clearing {p} is a foolish choice."),
            Said::Joke(t) => t.to_string(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Areas {
    pub hero: Vec<String>,
    pub fool: Vec<String>,
}

/// Item kinds that are not items to find: what a bush, a fairy spot or a shop shelf always gives,
/// and the logic's own events. They sit at locations of their own, so an area is not worth a
/// visit, nor on the way of the hero, for holding one.
pub const FIXTURES: [&str; 3] = ["Drop", "Event", "Shop"];

/// What the logic books when a bottle's content is handed over. No item is found there either.
pub const DEEDS: [&str; 2] = ["Deliver Letter", "Sell Big Poe"];

fn fixture(i: &crate::slice::data::Item) -> bool {
    FIXTURES.contains(&i.kind.as_str()) || DEEDS.contains(&i.name.as_str())
}

/// Whether an item is worth going to `place` for: anything the logic can ask for. Hearts and
/// tokens are not, nor a dungeon's own keys, map and compass while they lie in that dungeon. An
/// unknown item (another player's) counts.
pub fn valuable(d: &Data, item: &str, place: &str) -> bool {
    let Some(i) = d.item(item) else {
        return true;
    };
    let k: &str = i.kind.as_str();
    if !i.adv || fixture(i) || MINOR.contains(&item) {
        return false;
    }
    if LOCAL.contains(&k) {
        return leads(d, item, place);
    }
    !SKIP.contains(&k)
}

/// The area a dungeon item belongs to: its dungeon, or the place its name gives in brackets.
fn home(i: &crate::slice::data::Item, name: &str) -> Option<&'static str> {
    let inner: String = i.dungeon.clone().or_else(|| name.rsplit_once(" (").map(|(_, x)| x.trim_end_matches(')').to_string()))?;
    if inner == TCG {
        return super::area::canon("Market");
    }
    super::area::of_text(&inner)
}

const TCG: &str = "Treasure Chest Game";

/// Whether a required item makes the area that holds it a Way of the Hero area.
pub fn leads(d: &Data, item: &str, place: &str) -> bool {
    let Some(i) = d.item(item) else {
        return true;
    };
    if fixture(i) {
        return false;
    }
    match i.kind.as_str() {
        "Map" | "Compass" | "Token" => false,
        k if LOCAL.contains(&k) => home(i, item).is_some_and(|h| super::area::canon(place) != Some(h)),
        _ => true,
    }
}

#[derive(Default)]
struct Tally {
    shuffled: usize,
    valuable: bool,
    hero: bool,
}

/// Way of the Hero and foolish areas, from the seed's own playthrough. A seed the logic cannot beat
/// on its own (an Archipelago slot) has neither.
///
/// The playthrough is one way to win. Where two items do the same job (one of several bottles, two
/// routes to one door) it walks through one of them, and neither is on the way of the hero: only an
/// item the seed cannot be beaten without is (`spoiler::pivotal`).
pub fn areas(d: &Data, seed: &SeedFile) -> Areas {
    let seed: &SeedFile = &crate::key_rings::whole(seed);
    let Ok((w, place)) = crate::slice::starts::rebuild(d, seed) else {
        return Areas::default();
    };
    let Ok(sp) = crate::spoiler::playthrough(&w, &place) else {
        return Areas::default();
    };
    let hero: BS<LocId> = crate::spoiler::pivotal(&w, &place, &sp.required).into_iter().collect();
    let required: BS<LocId> = sp.required.into_iter().collect();
    sort_areas(d, seed, &w, &place, &required, &hero)
}

/// What a dungeon's boss gives. Left with its boss it is no find: the area only counts for it when
/// the playthrough needs it.
const REWARD: &str = "DungeonReward";

///
/// `required` are the locations of the playthrough, which keep an area from being foolish. `hero`
/// are the ones among them that nothing else can stand in for, which put it on the way of the hero.
pub fn sort_areas(d: &Data, seed: &SeedFile, w: &World, place: &Placement, required: &BS<LocId>, hero: &BS<LocId>) -> Areas {
    let mut by: BM<String, Tally> = BM::new();
    let mut covered: BS<&str> = BS::new();
    // The seed's own world knows the locations a setting adds that are named after no place.
    let own: BM<String, &'static str> = super::area::atlas(w);
    let area = |name: &str| area_of(d, name).or_else(|| own.get(name).map(|a| a.to_string()));
    for &l in &w.real {
        let name: &str = &w.locs[l].name;
        let Some(area) = area(name) else {
            continue;
        };
        covered.insert(name);
        let t: &mut Tally = by.entry(area.clone()).or_default();
        let shuffled: bool = seed.placements.contains_key(name);
        if shuffled {
            t.shuffled += 1;
        }
        let Some(item) = seed.placements.get(name).cloned().or_else(|| place.get(l).map(|i| w.items.names[i].clone())) else {
            continue;
        };
        let need: bool = required.contains(&l);
        let left: bool = !shuffled && d.item(&item).is_some_and(|i| i.kind == REWARD);
        t.valuable |= need || (!left && valuable(d, &item, &area));
        t.hero |= hero.contains(&l) && leads(d, &item, &area);
    }
    // Placed locations the logic world does not know still hold what they hold.
    for (name, item) in &seed.placements {
        if covered.contains(name.as_str()) {
            continue;
        }
        if let Some(area) = area(name) {
            let t: &mut Tally = by.entry(area.clone()).or_default();
            t.shuffled += 1;
            t.valuable |= valuable(d, item, &area);
        }
    }
    Areas {
        hero: by.iter().filter(|(_, t)| t.hero).map(|(a, _)| a.clone()).collect(),
        fool: by.iter().filter(|(_, t)| !t.valuable && t.shuffled >= FOOL_SPOTS).map(|(a, _)| a.clone()).collect(),
    }
}

/// Where the junk items lie.
pub fn junk(d: &Data, seed: &SeedFile) -> Vec<Hint> {
    let mut seen: BS<(String, String)> = BS::new();
    let mut out: Vec<Hint> = Vec::new();
    for (loc, item) in &seed.placements {
        if seed.cold.contains_key(loc) || crate::enemy_insanity::check::is_check(loc) {
            continue;
        }
        let Some(i) = d.item(item) else {
            continue;
        };
        if i.adv || !JUNK_KINDS.contains(&i.kind.as_str()) || NOT_JUNK.contains(&item.as_str()) || item.starts_with("Buy ") {
            continue;
        }
        let Some(place) = area_of(d, loc) else {
            continue;
        };
        let h: Hint = Hint { item: item_text(item), place };
        if seen.insert((h.item.clone(), h.place.clone())) {
            out.push(h);
        }
    }
    out
}

/// Shuffled, with one hint per item first, so the stones name many different items.
pub fn varied(mut v: Vec<Hint>, rng: &mut Rng) -> Vec<Hint> {
    rng.shuffle(&mut v);
    let mut seen: BS<String> = BS::new();
    let (first, rest): (Vec<Hint>, Vec<Hint>) = v.into_iter().partition(|h| seen.insert(h.item.clone()));
    first.into_iter().chain(rest).collect()
}

struct Plan {
    rows: Vec<(Said, usize)>,
    room: usize,
}

impl Plan {
    fn add(&mut self, s: Said, copies: usize) {
        let n: usize = copies.min(self.room);
        if n > 0 {
            self.room -= n;
            self.rows.push((s, n));
        }
    }
}

/// The hints for `slots` stones, in a shuffled order.
pub fn mix(slots: usize, rng: &mut Rng, areas: Areas, items: Vec<Hint>, junk: Vec<Hint>) -> Vec<Said> {
    mix_with(slots, rng, areas, items, Vec::new(), junk)
}

pub fn mix_with(slots: usize, rng: &mut Rng, areas: Areas, items: Vec<Hint>, souls: Vec<Hint>, junk: Vec<Hint>) -> Vec<Said> {
    if slots == 0 {
        return Vec::new();
    }
    let (mut hero, mut fool): (Vec<String>, Vec<String>) = (areas.hero, areas.fool);
    rng.shuffle(&mut hero);
    rng.shuffle(&mut fool);
    let mut jokes: Vec<&'static str> = super::jokes::LINES.to_vec();
    rng.shuffle(&mut jokes);
    let mut hero = hero.into_iter().map(Said::Hero);
    let mut fool = fool.into_iter().map(Said::Fool);
    let mut items = items.into_iter().map(Said::Item);
    let mut souls: std::iter::Map<std::vec::IntoIter<Hint>, fn(Hint) -> Said> = souls.into_iter().map(Said::Item as fn(Hint) -> Said);
    let mut junk = junk.into_iter().map(Said::Item);
    let mut jokes = jokes.into_iter().map(Said::Joke);
    let mut p: Plan = Plan { rows: Vec::new(), room: slots };
    for s in hero.by_ref().take(HERO) {
        p.add(s, COPIES);
    }
    for s in fool.by_ref().take(FOOL) {
        p.add(s, COPIES);
    }
    for (n, s) in items.by_ref().take(ITEMS).enumerate() {
        p.add(s, if n < DOUBLED { COPIES } else { 1 });
    }
    for s in souls.by_ref().take(SOULS) {
        p.add(s, 1);
    }
    for s in junk.by_ref().take(JUNK) {
        p.add(s, 1);
    }
    for s in jokes.by_ref().take(JOKES) {
        p.add(s, 1);
    }
    while p.room > 0 {
        let mut any: bool = false;
        let mut turn = |s: Option<Said>, copies: usize, p: &mut Plan| {
            if let Some(s) = s {
                any = true;
                p.add(s, copies);
            }
        };
        turn(hero.next(), COPIES, &mut p);
        turn(fool.next(), COPIES, &mut p);
        turn(junk.next(), 1, &mut p);
        turn(jokes.next(), 1, &mut p);
        turn(items.next(), 1, &mut p);
        turn(souls.next(), 1, &mut p);
        if !any {
            break;
        }
    }
    for r in p.rows.iter_mut() {
        if p.room == 0 {
            break;
        }
        if r.1 < COPIES {
            r.1 += 1;
            p.room -= 1;
        }
    }
    let mut out: Vec<Said> = p.rows.iter().flat_map(|(s, n)| std::iter::repeat_n(s.clone(), *n)).collect();
    let told: usize = out.len();
    while told > 0 && out.len() < slots {
        let s: Said = out[out.len() % told].clone();
        out.push(s);
    }
    rng.shuffle(&mut out);
    out
}

fn soul_candidates(d: &Data, seed: &SeedFile) -> Res<(Vec<Hint>, Vec<Hint>)> {
    let seed: &SeedFile = &crate::key_rings::whole(seed);
    let req: BS<String> = if crate::slice::data::away().items.is_empty() {
        let (w, place): (World, Placement) = crate::slice::starts::rebuild(d, seed)?;
        let sp: crate::spoiler::Spoiler = crate::spoiler::playthrough(&w, &place)?;
        sp.required.into_iter().map(|l| w.locs[l].name.clone()).collect()
    } else {
        crate::slice::starts::rebuild(d, seed)
            .ok()
            .and_then(|(w, place)| {
                let sp: crate::spoiler::Spoiler = crate::spoiler::playthrough(&w, &place).ok()?;
                Some(sp.required.into_iter().map(|l| w.locs[l].name.clone()).collect())
            })
            .unwrap_or_default()
    };
    let mut seen: BS<(String, String)> = BS::new();
    let mut need: Vec<Hint> = Vec::new();
    let mut rest: Vec<Hint> = Vec::new();
    for (loc, item) in &seed.placements {
        if !crate::enemy_souls::is_item(item) {
            continue;
        }
        let Some(place) = area_of(d, loc) else {
            continue;
        };
        if seen.insert((item.clone(), place.clone())) {
            let h: Hint = Hint { item: item_text(item), place };
            if req.contains(loc) {
                need.push(h);
            } else {
                rest.push(h);
            }
        }
    }
    for (item, place) in crate::slice::data::away().items {
        if crate::enemy_souls::is_item(&item) && seen.insert((item.clone(), place.clone())) {
            rest.push(Hint { item: item_text(&item), place });
        }
    }
    Ok((need, rest))
}

fn regular_candidates(d: &Data, seed: &SeedFile) -> Vec<Hint> {
    let mut seen: BS<(String, String)> = BS::new();
    let mut out: Vec<Hint> = Vec::new();
    let told = |item: &str| {
        !crate::enemy_souls::is_item(item) && d.item(item).is_some_and(|i| i.adv && !SKIP.contains(&i.kind.as_str()) && !MINOR.contains(&item))
    };
    for (loc, item) in &seed.placements {
        if !told(item) {
            continue;
        }
        let Some(place) = area_of(d, loc) else {
            continue;
        };
        if seen.insert((item.clone(), place.clone())) {
            out.push(Hint { item: item_text(item), place });
        }
    }
    for (item, place) in crate::slice::data::away().items {
        if told(&item) && seen.insert((item.clone(), place.clone())) {
            out.push(Hint { item: item_text(&item), place });
        }
    }
    out
}

pub fn pick(d: &Data, seed: &SeedFile, slots: usize) -> Res<Vec<Said>> {
    if slots == 0 {
        return Ok(Vec::new());
    }
    let mut rng: Rng = Rng::from_text(&format!("{}/hints", seed.seed));
    let has_souls: bool = seed.placements.values().any(|i| crate::enemy_souls::is_item(i))
        || crate::slice::data::away().items.iter().any(|(i, _)| crate::enemy_souls::is_item(i));
    if !has_souls {
        let items: Vec<Hint> = varied(candidates(d, seed), &mut rng);
        let junk: Vec<Hint> = varied(junk(d, seed), &mut rng);
        return Ok(mix(slots, &mut rng, areas(d, seed), items, junk));
    }
    let items: Vec<Hint> = varied(regular_candidates(d, seed), &mut rng);
    let (need, rest): (Vec<Hint>, Vec<Hint>) = soul_candidates(d, seed)?;
    let souls: Vec<Hint> = varied(need, &mut rng).into_iter().chain(varied(rest, &mut rng)).collect();
    let junk: Vec<Hint> = varied(junk(d, seed), &mut rng);
    Ok(mix_with(slots, &mut rng, areas(d, seed), items, souls, junk))
}

/// The area a stone stands in: GOSSIP_KOKIRI_FOREST_01 -> KOKIRI_FOREST.
pub fn stone_area(label: &str) -> &str {
    let l: &str = label.strip_prefix(LABEL).unwrap_or(label);
    l.rsplit_once('_').map(|(a, _)| a).unwrap_or(l)
}

/// One hint per label, moved so two copies of a hint never stand in the same area. The order only
/// depends on the labels and the hints, so every language gets the same stones.
pub fn spread(labels: &[String], hints: &[Said]) -> Vec<Said> {
    if hints.is_empty() {
        return Vec::new();
    }
    let mut hs: Vec<Said> = hints.iter().cycle().take(labels.len()).cloned().collect();
    let n: usize = hs.len();
    let clash = |hs: &[Said], i: usize| (0..n).any(|k| k != i && hs[k] == hs[i] && stone_area(&labels[k]) == stone_area(&labels[i]));
    for i in 0..n {
        if !clash(&hs, i) {
            continue;
        }
        for j in 0..n {
            if hs[j] == hs[i] {
                continue;
            }
            hs.swap(i, j);
            if !clash(&hs, i) && !clash(&hs, j) {
                break;
            }
            hs.swap(i, j);
        }
    }
    hs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hints::markup;

    fn hint(item: &str, place: &str) -> Hint {
        Hint { item: item.to_string(), place: place.to_string() }
    }

    fn most(v: &[Said]) -> usize {
        v.iter().map(|s| v.iter().filter(|x| *x == s).count()).max().unwrap_or(0)
    }

    fn plenty() -> (Areas, Vec<Hint>, Vec<Hint>) {
        let areas: Areas = Areas {
            hero: (0..8).map(|n| format!("Hero {n}")).collect(),
            fool: (0..8).map(|n| format!("Fool {n}")).collect(),
        };
        let items: Vec<Hint> = (0..30).map(|n| hint(&format!("the Item {n}"), "Kokiri Forest")).collect();
        let junk: Vec<Hint> = (0..30).map(|n| hint(&format!("the Junk {n}"), "Lake Hylia")).collect();
        (areas, items, junk)
    }

    #[test]
    fn forty_stones_hold_every_kind_and_no_hint_more_than_twice() {
        let (areas, items, junk) = plenty();
        let v: Vec<Said> = mix(40, &mut Rng::from_text("mix"), areas, items, junk);
        assert_eq!(v.len(), 40);
        assert!(most(&v) <= COPIES);
        let count = |f: fn(&Said) -> bool| v.iter().filter(|s| f(s)).count();
        let hero: usize = count(|s| matches!(s, Said::Hero(_)));
        let fool: usize = count(|s| matches!(s, Said::Fool(_)));
        let items: usize = count(|s| matches!(s, Said::Item(h) if h.item.contains("Item")));
        let junk: usize = count(|s| matches!(s, Said::Item(h) if h.item.contains("Junk")));
        let jokes: usize = count(|s| matches!(s, Said::Joke(_)));
        assert!(hero >= HERO * COPIES && fool >= FOOL * COPIES, "{hero} {fool}");
        assert!(items <= 15, "item hints are a minority: {items}");
        assert!(junk >= JUNK && jokes >= JOKES, "{junk} {jokes}");
        assert!(v.iter().any(|s| matches!(s, Said::Hero(_))) && v.iter().filter(|s| matches!(s, Said::Hero(_))).all(|s| v.iter().filter(|x| *x == s).count() == COPIES));
    }

    #[test]
    fn a_seed_with_nothing_to_hint_still_fills_every_stone() {
        let v: Vec<Said> = mix(40, &mut Rng::from_text("empty"), Areas::default(), Vec::new(), Vec::new());
        assert_eq!(v.len(), 40);
        assert!(most(&v) <= COPIES);
        assert!(v.iter().all(|s| matches!(s, Said::Joke(_))));
    }

    #[test]
    fn the_mix_follows_the_seed() {
        let (a, i, j) = plenty();
        let one: Vec<Said> = mix(40, &mut Rng::from_text("same"), a.clone(), i.clone(), j.clone());
        assert_eq!(one, mix(40, &mut Rng::from_text("same"), a.clone(), i.clone(), j.clone()));
        assert_ne!(one, mix(40, &mut Rng::from_text("other"), a, i, j));
    }

    #[test]
    fn every_joke_fits_a_stone_and_the_classics_are_there() {
        for t in super::super::jokes::LINES {
            assert!(markup(t).is_ok(), "{t}");
        }
        let all: BS<&str> = super::super::jokes::LINES.into_iter().collect();
        assert_eq!(all.len(), super::super::jokes::LINES.len(), "a joke is listed twice");
        assert!(all.contains("Behind you."));
        assert!(all.iter().any(|t| t.contains("Hookshot Storage")));
    }

    #[test]
    fn hero_and_foolish_lines_read_well_and_fit() {
        assert_eq!(Said::Hero("the Lost Woods".to_string()).text(), "They say that the Lost Woods is on the way of the hero.");
        assert_eq!(Said::Fool("Kokiri Forest".to_string()).text(), "They say that clearing Kokiri Forest is a foolish choice.");
        assert!(markup(&Said::Fool("the area outside Ganon's Castle".to_string()).text()).is_ok());
    }

    #[test]
    fn copies_never_share_an_area() {
        let labels: Vec<String> = ["GOSSIP_KOKIRI_FOREST_01", "GOSSIP_KOKIRI_FOREST_02", "GOSSIP_LAKE_HYLIA_01", "GOSSIP_LAKE_HYLIA_02", "GOSSIP_GRAVEYARD_01"].map(String::from).to_vec();
        let x: Said = Said::Hero("X".to_string());
        let y: Said = Said::Hero("Y".to_string());
        let z: Said = Said::Joke("Behind you.");
        let hs: Vec<Said> = spread(&labels, &[x.clone(), x.clone(), y.clone(), y.clone(), z]);
        assert_eq!(hs.len(), labels.len());
        for i in 0..hs.len() {
            for k in 0..hs.len() {
                if i != k && hs[i] == hs[k] {
                    assert_ne!(stone_area(&labels[i]), stone_area(&labels[k]), "{hs:?}");
                }
            }
        }
        assert_eq!(stone_area("GOSSIP_KOKIRI_FOREST_01"), "KOKIRI_FOREST");
        assert_eq!(hs.iter().filter(|s| **s == x).count(), 2);
    }

    #[test]
    fn own_dungeon_keys_do_not_make_a_hero_area() {
        let d: Data = Data::load().unwrap();
        let key: &str = d.items.iter().find(|i| i.kind == "SmallKey" && i.dungeon.as_deref() == Some("Forest Temple")).map(|i| i.name.as_str()).unwrap();
        assert!(!leads(&d, key, "the Forest Temple"));
        assert!(leads(&d, key, "Kokiri Forest"));
        assert!(leads(&d, "Progressive Hookshot", "the Forest Temple"));
        assert!(!valuable(&d, "Rupees (5)", "Kokiri Forest"));
        assert!(valuable(&d, "Progressive Hookshot", "Kokiri Forest"));
    }

    #[test]
    fn an_area_is_worth_a_visit_for_what_the_logic_can_ask_for() {
        let d: Data = Data::load().unwrap();
        for i in ["Progressive Hookshot", "Progressive Strength Upgrade", "Bow", "Bomb Bag", "Mirror Shield", "Zeldas Lullaby", "Bottle", "Eyedrops", "Gerudo Membership Card", "Queen Gohma Soul"] {
            assert!(valuable(&d, i, "the Gerudo Fortress"), "{i}");
        }
        // Junk, hearts, tokens and what the logic never asks for.
        for i in ["Rupees (50)", "Bombs (20)", "Recovery Heart", "Piece of Heart", "Heart Container", "Gold Skulltula Token", "Double Defense", "Deku Nut Capacity", "Ice Trap", "Map (Fire Temple)", "Compass (Fire Temple)"] {
            assert!(!valuable(&d, i, "the Gerudo Fortress"), "{i}");
        }
        // What a bush, a fairy spot or a shop shelf always gives is not a find.
        for i in ["Bugs", "Fairy", "Deku Stick Drop", "Blue Fire", "Time Travel", "Buy Deku Shield", "Buy Bombchu (10)", "Deliver Letter", "Sell Big Poe"] {
            assert!(!valuable(&d, i, "Kokiri Forest") && !leads(&d, i, "Kokiri Forest"), "{i}");
        }
        // A dungeon's keys are a find anywhere but in their own dungeon.
        assert!(valuable(&d, "Small Key (Fire Temple)", "the Gerudo Fortress"));
        assert!(!valuable(&d, "Small Key (Fire Temple)", "the Fire Temple"));
        assert!(valuable(&d, "Boss Key (Ganons Castle)", "the Temple of Time"));
        assert!(!valuable(&d, "Boss Key (Ganons Castle)", "Ganon's Castle"));
        assert!(!valuable(&d, "Small Key (Thieves Hideout)", "the Gerudo Fortress"));
        assert!(valuable(&d, "Small Key (Thieves Hideout)", "Lake Hylia"));
        assert!(!valuable(&d, "Small Key (Treasure Chest Game)", "the Market"));
        assert!(!valuable(&d, "Silver Rupee (Dodongos Cavern Staircase)", "Dodongo's Cavern"));
        assert!(valuable(&d, "Silver Rupee (Dodongos Cavern Staircase)", "Hyrule Field"));
    }

    fn seed_of(d: &Data, set: &[(&str, &str)], name: &str) -> SeedFile {
        use crate::settings::{Settings, Value};
        use crate::slice::generate::{generate_data, GenOpts};
        let mut s: Settings = Settings::default();
        for (k, v) in set {
            s.set(k, Value::s(v)).unwrap();
        }
        SeedFile::parse(&generate_data(d, &s, name, &GenOpts::default()).unwrap().seed_file.to_text()).unwrap()
    }

    /// The report: a stone called the Gerudo Fortress foolish while a Hookshot lay there. The cow
    /// and the archery prizes were "the Gerudo Fortress", the roof chest "Gerudo's Fortress" and the
    /// jails nowhere, so each half was judged without the other.
    #[test]
    fn a_hookshot_anywhere_in_the_fortress_keeps_it_from_being_foolish() {
        let d: Data = Data::load().unwrap();
        let base: SeedFile = seed_of(&d, &[("shuffle_chests", "all")], "fortress");
        let (w, place) = crate::slice::starts::rebuild(&d, &base).unwrap();
        let fortress: Vec<String> = base.placements.keys().filter(|l| area_of(&d, l).as_deref() == Some("the Gerudo Fortress")).cloned().collect();
        assert!(fortress.iter().any(|l| l == "GF Top Chest"), "{fortress:?}");
        for spot in &fortress {
            let mut s: SeedFile = base.clone();
            for l in &fortress {
                s.placements.insert(l.clone(), "Rupee (1)".to_string());
            }
            let none: Areas = sort_areas(&d, &s, &w, &place, &BS::new(), &BS::new());
            assert!(none.fool.iter().any(|a| a == "the Gerudo Fortress"), "{:?}", none.fool);
            assert!(!none.fool.iter().any(|a| a.contains("Gerudo's") || a.contains("Hideout")), "{:?}", none.fool);
            s.placements.insert(spot.clone(), "Progressive Hookshot".to_string());
            let one: Areas = sort_areas(&d, &s, &w, &place, &BS::new(), &BS::new());
            assert!(!one.fool.iter().any(|a| a == "the Gerudo Fortress"), "{spot} holds a Hookshot");
        }
    }

    /// Whatever the settings shuffle, a foolish area holds nothing the logic can ask for at any
    /// of its shuffled spots, every shuffled spot belongs to an area, and no area has two names.
    #[test]
    fn foolish_areas_hold_nothing_of_value_whatever_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let known: BS<&str> = crate::hints::area::AREAS.iter().map(|a| a.0).collect();
        for (n, set) in [
            (0, vec![("shuffle_chests", "all")]),
            (1, vec![("shuffle_chests", "all"), ("shuffle_songs", "anywhere"), ("shuffle_smallkeys", "keysanity")]),
        ] {
            let seed: SeedFile = seed_of(&d, &set, &format!("foolish {n}"));
            for l in seed.placements.keys() {
                assert!(area_of(&d, l).is_some(), "{l} has no area");
            }
            let a: Areas = areas(&d, &seed);
            for f in a.fool.iter().chain(a.hero.iter()) {
                assert!(known.contains(f.as_str()), "{f}");
            }
            for f in &a.fool {
                assert!(!a.hero.contains(f), "{f} is both");
                for (loc, item) in &seed.placements {
                    if area_of(&d, loc).as_deref() == Some(f.as_str()) {
                        assert!(!valuable(&d, item, f), "{f} is foolish but {loc} holds {item}");
                    }
                }
            }
        }
    }

    /// Whether the area holds an item that, taken away alone, leaves the seed unbeatable.
    fn cannot_skip(d: &Data, w: &World, place: &Placement, area: &str) -> bool {
        w.real.iter().any(|&l| {
            if place.get(l).is_none() || area_of(d, &w.locs[l].name).as_deref() != Some(area) {
                return false;
            }
            let mut rest: Placement = place.clone();
            rest.item[l] = None;
            !crate::search::explore(w, &rest, &[]).won()
        })
    }

    /// The report: a stone put an area on the way of the hero for a trade item that led to nothing
    /// the seed needed. The playthrough is one way to win, and it had walked through that trade
    /// although another item did the same job. Only what no route can skip makes a hero area.
    #[test]
    fn a_hero_area_holds_an_item_no_route_can_skip() {
        use crate::settings::{Settings, Value};
        use crate::slice::generate::{generate_data, GenOpts};
        let d: Data = Data::load().unwrap();
        let mut loose: usize = 0;
        for n in 0..3 {
            let mut s: Settings = Settings::default();
            s.set("shuffle_chests", Value::s("all")).unwrap();
            s.set("adult_trade_shuffle", Value::Bool(true)).unwrap();
            let g = generate_data(&d, &s, &format!("way of the hero {n}"), &GenOpts::default()).unwrap();
            let seed: SeedFile = SeedFile::parse(&g.seed_file.to_text()).unwrap();
            let (w, place) = crate::slice::starts::rebuild(&d, &seed).unwrap();
            let sp = crate::spoiler::playthrough(&w, &place).unwrap();
            let hero: BS<LocId> = crate::spoiler::pivotal(&w, &place, &sp.required).into_iter().collect();
            loose += sp.required.len() - hero.len();
            let a: Areas = areas(&d, &seed);
            assert!(!a.hero.is_empty(), "seed {n}");
            for h in &a.hero {
                assert!(cannot_skip(&d, &w, &place, h), "seed {n}: {h}");
            }
            // The playthrough alone names no hero area, and keeps its areas from being foolish.
            let required: BS<LocId> = sp.required.iter().copied().collect();
            let none: Areas = sort_areas(&d, &seed, &w, &place, &required, &BS::new());
            assert!(none.hero.is_empty(), "{:?}", none.hero);
            assert_eq!(none.fool, a.fool);
        }
        assert!(loose > 0, "the playthrough of these seeds walks through nothing another item could replace");
    }

    #[test]
    fn a_build_with_keyrings_plays_the_seed_through_for_its_hints() {
        use crate::key_rings::{self, Scope};
        use crate::settings::{Settings, Value};
        use crate::slice::generate::{generate_data, GenOpts, Generated};
        let d: Data = Data::load().unwrap();
        let mut s: Settings = Settings::default();
        for (k, v) in [("shuffle_chests", Value::s("all")), (key_rings::SMALL, Value::s("keysanity")), (key_rings::MODE, Value::s("count")), (key_rings::COUNT, Value::Int(7)), (crate::enemy_souls::SETTING, Value::Bool(true))] {
            s.set(k, v).unwrap();
        }
        let s: Settings = s.finish().unwrap();
        let g: Generated = generate_data(&d, &s, "keyring hints", &GenOpts::default()).unwrap();
        let full: SeedFile = SeedFile::parse(&g.seed_file.to_text()).unwrap();
        let built: SeedFile = key_rings::prepare(&full);
        let (w, place) = crate::slice::starts::rebuild(&d, &built).unwrap();
        assert!(crate::spoiler::playthrough(&w, &place).is_err(), "the single keys beat this seed, so it shows nothing");
        let want: (Areas, Vec<Said>) = (areas(&d, &full), pick(&d, &full, crate::hints::STONES).unwrap());
        assert!(!want.0.hero.is_empty());
        let _on: Scope = key_rings::enter(&full);
        assert_eq!(key_rings::whole(&built).placements, full.placements);
        assert_eq!(areas(&d, &built), want.0);
        let (need, _) = soul_candidates(&d, &built).unwrap();
        assert_eq!(need, soul_candidates(&d, &full).unwrap().0);
        assert_eq!(pick(&d, &built, crate::hints::STONES).unwrap().len(), want.1.len());
    }

    const WANTED: [&str; 5] = ["Bow", "Bomb Bag", "Mirror Shield", "Zeldas Lullaby", "Progressive Hookshot"];

    fn planted(d: &Data, name: &str, at: &dyn Fn(usize) -> String) -> SeedFile {
        let mut put: BM<String, String> = WANTED.iter().enumerate().map(|(i, x)| (at(i), x.to_string())).collect();
        put.insert(at(WANTED.len()), "Bombs (20)".to_string());
        put.insert("KF Midos Top Left Chest".to_string(), "Progressive Strength Upgrade".to_string());
        SeedFile::new(name, &crate::settings::Settings::default(), &d.scan.game, put).unwrap()
    }

    #[test]
    fn no_enemy_check_is_chosen_for_a_hint_over_fifty_seeds() {
        let d: Data = Data::load().unwrap();
        let enemy: SeedFile = planted(&d, "hints", &|i| format!("HF Enemy {}", i + 1));
        let plain: SeedFile = planted(&d, "hints", &|i| format!("HF Spot {}", i + 1));
        let told: Vec<String> = WANTED.iter().map(|x| item_text(x)).chain(std::iter::once(item_text("Bombs (20)"))).collect();
        assert_eq!(candidates(&d, &enemy).len(), 1);
        assert!(junk(&d, &enemy).is_empty());
        assert_eq!(candidates(&d, &plain).len(), 1 + WANTED.len());
        assert_eq!(junk(&d, &plain).len(), 1);
        let (mut said_enemy, mut said_plain): (usize, usize) = (0, 0);
        for n in 0..50 {
            let (mut a, mut b): (SeedFile, SeedFile) = (enemy.clone(), plain.clone());
            a.seed = format!("hint-{n}");
            b.seed = format!("hint-{n}");
            let from = |v: &[Said]| v.iter().filter(|s| matches!(s, Said::Item(h) if told.contains(&h.item))).count();
            said_enemy += from(&pick(&d, &a, 40).unwrap());
            said_plain += from(&pick(&d, &b, 40).unwrap());
        }
        println!("over 50 seeds: {said_enemy} stones name an item held by an enemy check, {said_plain} name the same items held by ordinary locations");
        assert_eq!(said_enemy, 0);
        assert!(said_plain >= 50, "{said_plain}");
    }

    #[test]
    fn enemy_checks_count_toward_barren_and_way_of_the_hero_areas() {
        use crate::enemy_insanity::apply::tests::{built, proven};
        let e: crate::enemy_rando::data::Data = proven();
        let (w, _, names): (World, Vec<crate::enemy_rando::plan::Pick>, Vec<String>) = built(&e, "hint-areas");
        let d: Data = Data::load().unwrap();
        let own: BM<String, &'static str> = super::super::area::atlas(&w);
        let mut by: BM<&str, Vec<&str>> = BM::new();
        for n in &names {
            if let Some(a) = own.get(n.as_str()) {
                by.entry(*a).or_default().push(n.as_str());
            }
        }
        let hero: (&str, &str) = by.iter().find(|(_, v)| !v.is_empty()).map(|(a, v)| (*a, v[0])).unwrap();
        let barren: (&str, &Vec<&str>) = by.iter().find(|(a, v)| v.len() >= FOOL_SPOTS && **a != hero.0).map(|(a, v)| (*a, v)).unwrap();
        let base: SeedFile = SeedFile::new("areas", &crate::settings::Settings::default(), &d.scan.game, BM::new()).unwrap();
        let mut seed: SeedFile = base.clone();
        let mut place: Placement = Placement::new(w.locs.len());
        let hook: usize = w.item("Progressive Hookshot").unwrap();
        let rupee: usize = w.item("Rupees (5)").unwrap();
        let l: LocId = w.loc(hero.1).unwrap();
        assert!(w.real.contains(&l));
        seed.placements.insert(hero.1.to_string(), "Progressive Hookshot".to_string());
        place.put(l, hook);
        for n in barren.1 {
            seed.placements.insert(n.to_string(), "Rupees (5)".to_string());
            place.put(w.loc(n).unwrap(), rupee);
        }
        let need: BS<LocId> = [l].into_iter().collect();
        let got: Areas = sort_areas(&d, &seed, &w, &place, &need, &need);
        assert_eq!(got.hero, vec![hero.0.to_string()]);
        assert!(got.fool.iter().any(|a| a == barren.0) && !got.fool.iter().any(|a| a == hero.0), "{:?}", got.fool);
        let none: Areas = sort_areas(&d, &base, &w, &Placement::new(w.locs.len()), &BS::new(), &BS::new());
        assert!(none.hero.is_empty() && !none.fool.iter().any(|a| a == barren.0));
        println!("way of the hero: {} (one enemy check holding a Hookshot); barren: {} ({} enemy checks holding rupees)", hero.0, barren.0, barren.1.len());
    }

    #[test]
    fn a_seed_names_hero_and_foolish_areas_that_match_its_playthrough() {
        use crate::settings::Settings;
        use crate::slice::generate::{generate_data, GenOpts};
        let d: Data = Data::load().unwrap();
        let mut s: Settings = Settings::default();
        s.set("shuffle_chests", crate::settings::Value::s("all")).unwrap();
        let g = generate_data(&d, &s, "gossip mix", &GenOpts::default()).unwrap();
        let seed: SeedFile = SeedFile::parse(&g.seed_file.to_text()).unwrap();
        let (w, place) = crate::slice::starts::rebuild(&d, &seed).unwrap();
        let sp = crate::spoiler::playthrough(&w, &place).unwrap();
        let a: Areas = areas(&d, &seed);
        assert!(!a.hero.is_empty(), "a beatable seed has a way of the hero");
        for h in &a.hero {
            assert!(sp.required.iter().any(|l| area_of(&d, &w.locs[*l].name).as_deref() == Some(h.as_str())), "{h}");
            assert!(cannot_skip(&d, &w, &place, h), "{h} holds nothing the seed cannot be beaten without");
            assert!(!a.fool.contains(h), "{h} is both");
        }
        for f in &a.fool {
            for (loc, item) in &seed.placements {
                if area_of(&d, loc).as_deref() == Some(f.as_str()) {
                    assert!(!valuable(&d, item, f), "{f} is foolish but {loc} holds {item}");
                }
            }
        }
        let v: Vec<Said> = pick(&d, &seed, 40).unwrap();
        assert_eq!(v.len(), 40);
        assert!(most(&v) <= COPIES);
        for s in &v {
            assert!(markup(&s.text()).is_ok(), "{}", s.text());
        }
        let shown: Vec<String> = v.iter().map(Said::text).collect();
        eprintln!("{}", shown.join("\n"));
    }
}
