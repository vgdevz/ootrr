use std::collections::{BTreeMap as BM, BTreeSet as BS};

use crate::error::{Error as E, Res};
use crate::logic_items::ItemId;
use crate::settings::model::{Cond as Cd, Dep as Dp, Setting, Value as Va};
use crate::settings::Settings;
use crate::slice::data::Data;
use crate::pot_slice::data::Kind as PK;
use crate::slice::support::{Keep, Plan, Songs, DUNGEON_REWARD_CAT};
use crate::world::{LocId, Placement, World};

pub mod need;
pub mod page;

pub const SETTING: &str = "progression_places";
pub const NUM: u16 = 710;
pub const TOKEN: &str = "Gold Skulltula Token";
pub const HEARTS: [&str; 3] = ["Piece of Heart", "Heart Container", "Piece of Heart (Treasure Chest Game)"];
pub const GS_REWARD_CAT: &str = "gs_reward";
pub const GRANNY: &str = "Kak Granny Buy Blue Potion";
pub const SKULLS_BOX: &str = "skulltulas";

pub const BOXES: [(&str, &str, &str); 19] = [
    ("chests", "Chests", "Treasure chests, in dungeons and outside."),
    ("shops", "Shops", "The special deals on the shelves of the shops."),
    ("hearts", "Pieces of Heart on the ground", "Heart pieces lying out in the open."),
    ("boss_hearts", "Boss Heart Containers", "The Heart Containers the bosses leave behind."),
    ("givers", "Quest givers and minigames", "People who hand you something, and the prizes of games."),
    ("fairies", "Great Fairies", "The gifts of the Great Fairies."),
    ("songs", "Songs", "The places you learn songs."),
    ("rewards", "Dungeon Rewards", "The Stones and Medallions the bosses give."),
    ("skulltulas", "Gold Skulltulas", "Gold Skulltulas, and also the Skulltula House rewards."),
    ("cows", "Cows", "The milk of the cows."),
    ("scrubs", "Business Scrubs", "Whatever the Business Scrubs sell."),
    ("merchants", "Merchants", "The Bean Salesman, Medigoron and the old potion seller."),
    ("loose", "Freestanding Items", "Rupees, hearts, small keys and Ruto's Letter lying out in the world, and the spots where silver rupees hung. Pieces of Heart on the ground have their own box."),
    ("pots", "Pots", "Pots, and the pots that fly."),
    ("crates", "Crates", "Wooden crates."),
    ("rocks", "Small Rocks", "Rocks you can lift."),
    ("grass", "Grass", "Tufts of grass."),
    ("hives", "Beehives", "The beehives."),
    ("enemies", "Enemies", "Enemies that give up an item when beaten."),
];

pub const GROUPS: [(&str, &[&str]); 3] = [
    ("Always shuffled", &["chests", "hearts", "boss_hearts", "givers", "fairies"]),
    ("From the Shuffle and Dungeons pages", &["shops", "songs", "rewards", "skulltulas", "cows", "scrubs", "merchants"]),
    ("From the Sanities above", &["pots", "crates", "rocks", "grass", "hives", "loose", "enemies"]),
];

pub fn settings() -> Vec<Setting> {
    let mut s: Setting = Setting::multi(NUM, SETTING, "shuffle", "Key Item Locations").tip(TIP);
    for (id, label, tip) in BOXES {
        s = s.opt(id, label, tip);
    }
    for (group, ids) in GROUPS {
        for id in ids {
            s = s.grouped(id, group);
        }
    }
    for o in OPEN.iter().filter(|o| !o.any.is_empty()) {
        s = s.open_when(o.id, o.any.iter().map(|alt| alt.iter().map(|(on, vs)| Dp { on: on.to_string(), cond: cond(vs) }).collect()).collect(), o.why);
    }
    vec![s.all_ticked()]
}

pub const TIP: &str = "Key Items are the items you may need to beat the game. Another choice can still put one in an unticked place.\n\nMaps, compasses, rupees and Deku Stick and Nut upgrades don't count. Hearts and Skulltula Tokens count only while something needs them.\n\nPlaces that aren't shuffled are greyed out.";

pub type Need = (&'static str, &'static [&'static str]);

pub struct Open {
    pub id: &'static str,
    pub any: &'static [&'static [Need]],
    pub why: &'static str,
}

const REWARDS: Need = ("shuffle_rewards", &["supported"]);
const SWITCHED: &[&str] = &["on"];
const WIDE: &[&str] = &["overworld", "dungeons", "all"];
const NO_DUNGEON_ROCKS: &[&str] = &["overworld", "all"];
const DEALS: &[&str] = &crate::shops::plan::DEAL_LEVELS;
const SKULLS: &[&str] = &[crate::slice::skulls::ALL, crate::slice::skulls::DUNGEONS];

pub const OPEN: [Open; 19] = [
    Open { id: "chests", any: &[], why: "" },
    Open { id: "shops", any: &[&[("shuffle_shops", DEALS)]], why: "Shop deals aren't shuffled." },
    Open { id: "hearts", any: &[], why: "" },
    Open { id: "boss_hearts", any: &[&[("shuffle_boss_hearts", SWITCHED)]], why: "Boss Heart Containers aren't shuffled." },
    Open { id: "givers", any: &[&[REWARDS]], why: "Story and NPC rewards aren't shuffled." },
    Open { id: "fairies", any: &[&[REWARDS]], why: "Story and NPC rewards aren't shuffled." },
    Open { id: "songs", any: &[&[("shuffle_songs", &["own", "anywhere"])]], why: "Songs aren't shuffled." },
    Open { id: "rewards", any: &[&[REWARDS, ("shuffle_dungeon_rewards", &["dungeons", "anywhere"])]], why: "Dungeon Rewards aren't shuffled." },
    Open { id: "skulltulas", any: &[&[REWARDS], &[("shuffle_skulltulas", SKULLS)]], why: "Gold Skulltulas aren't shuffled." },
    Open { id: "cows", any: &[&[REWARDS, ("shuffle_cows", SWITCHED)]], why: "Cows aren't shuffled." },
    Open { id: "scrubs", any: &[&[REWARDS]], why: "Story and NPC rewards aren't shuffled." },
    Open { id: "merchants", any: &[&[REWARDS, ("shuffle_merchants", &["no_beans", "all"])], &[REWARDS, ("shuffle_merchants", &["beans"]), ("plant_beans", &["on"])]], why: "Merchants aren't shuffled." },
    Open { id: "loose", any: &[], why: "" },
    Open { id: "pots", any: &[&[("shuffle_pots", WIDE)]], why: "Pots aren't shuffled." },
    Open { id: "crates", any: &[&[("shuffle_crates", WIDE)]], why: "Crates aren't shuffled." },
    Open { id: "rocks", any: &[&[("shuffle_rocks", NO_DUNGEON_ROCKS)]], why: "Small Rocks aren't shuffled." },
    Open { id: "grass", any: &[&[("shuffle_grass", WIDE)]], why: "Grass isn't shuffled." },
    Open { id: "hives", any: &[&[("shuffle_beehives", SWITCHED)]], why: "Beehives aren't shuffled." },
    Open { id: "enemies", any: &[&[(crate::enemy_insanity::plan::SETTING, WIDE)]], why: "Enemy items aren't shuffled." },
];

fn cond(vs: &[&str]) -> Cd {
    match vs {
        ["on"] => Cd::Is(Va::Bool(true)),
        [one] => Cd::Is(Va::s(one)),
        many => Cd::In(many.iter().map(|v| Va::s(v)).collect()),
    }
}

pub fn is_open(s: &Settings, id: &str) -> bool {
    let Some(o) = OPEN.iter().find(|o| o.id == id) else {
        return false;
    };
    o.any.is_empty() || o.any.iter().any(|alt| alt.iter().all(|(on, vs)| s.get(on).is_some_and(|v| cond(vs).holds(v))))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Opts {
    pub off: Vec<&'static str>,
    pub hearts: bool,
    pub tokens_asked: bool,
    pub tokens: bool,
    pub of: BM<String, &'static str>,
    pub need: BS<String>,
}

impl Default for Opts {
    fn default() -> Opts {
        Opts { off: Vec::new(), hearts: false, tokens_asked: false, tokens: true, of: BM::new(), need: BS::new() }
    }
}

impl Opts {
    pub fn all(&self) -> bool {
        self.off.is_empty()
    }

    pub fn note(&self) -> Option<String> {
        if self.all() {
            return None;
        }
        let names: Vec<&str> = self.off.iter().filter_map(|id| BOXES.iter().find(|b| b.0 == *id).map(|b| b.1)).collect();
        Some(format!("Key Items stay out of these places, which hold other items: {}.", names.join(", ")))
    }

    pub fn settle(&mut self, d: &Data, w: &World, free: &[LocId], excluded: &[String]) -> Res<()> {
        let reward_open = |name: &str| match w.loc(name) {
            Some(x) if free.contains(&x) => !self.off.contains(&SKULLS_BOX) && !excluded.iter().any(|e| e == name),
            _ => d.vanilla_of(name).and_then(|v| d.item(v)).is_some_and(|i| i.adv),
        };
        let open: bool = d.flow.locs.iter().filter(|l| l.cat == GS_REWARD_CAT).any(|l| reward_open(&l.name));
        self.tokens = self.tokens_asked || open;
        self.of.clear();
        if !self.all() {
            for l in free {
                let name: &str = &w.locs[*l].name;
                self.of.insert(name.to_string(), box_of(d, name)?);
            }
        }
        Ok(())
    }

    pub fn is_off(&self, d: &Data, name: &str) -> bool {
        match self.of.get(name) {
            Some(b) => self.off.contains(b),
            None => box_of(d, name).is_ok_and(|b| self.off.contains(&b)),
        }
    }
}

pub fn read(s: &Settings, bad: &mut Vec<String>) -> Opts {
    let mut o: Opts = Opts::default();
    match s.items(SETTING) {
        Ok(on) => o.off = BOXES.iter().map(|b| b.0).filter(|id| !on.iter().any(|x| x == id)).collect(),
        Err(e) => bad.push(e.to_string()),
    }
    let asks = |what: &str| ["bridge", "shuffle_ganon_bosskey"].iter().any(|k| s.text(k).is_ok_and(|v| v == what));
    o.hearts = asks("hearts");
    o.tokens_asked = asks("tokens");
    o.tokens = o.tokens_asked;
    o
}

fn by_cat(cat: &str) -> Option<&'static str> {
    match cat {
        "cow" => Some("cows"),
        "cutscene_gift" | "scene_gift" | "npc_gift" | "minigame" | "trade" | "potion_shop" => Some("givers"),
        "dungeon_reward" => Some("rewards"),
        "great_fairy" => Some("fairies"),
        "gs_reward" => Some(SKULLS_BOX),
        "scrub_menu" | "scrub_sale" => Some("scrubs"),
        "shop" => Some("merchants"),
        "bottle" => Some("givers"),
        "song" => Some("songs"),
        _ => None,
    }
}

fn by_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "chest" => Some("chests"),
        "bossheart" => Some("boss_hearts"),
        "heart" => Some("hearts"),
        "freestanding" | "key" => Some("loose"),
        "scrub" => Some("scrubs"),
        "cow" => Some("cows"),
        "gs" => Some(SKULLS_BOX),
        "pot" => Some("pots"),
        "crate" => Some("crates"),
        "other_drop" => Some("grass"),
        _ => None,
    }
}

pub fn boxes_of(d: &Data, name: &str) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    if crate::shops::is_loc(name) {
        out.push("shops");
    }
    if let Some(k) = d.pots.kind_of(name) {
        out.push(match k {
            PK::Pot | PK::Flying => "pots",
            PK::Crate => "crates",
            PK::Hive => "hives",
            PK::Rock => "rocks",
            PK::Grass => "grass",
        });
    }
    if crate::slice::skulls::is_skull(d, name) {
        out.push(SKULLS_BOX);
    }
    if crate::enemy_insanity::check::is_check(name) {
        out.push("enemies");
    }
    if crate::slice::silver::is_spot(name) {
        out.push("loose");
    }
    if name == GRANNY {
        out.push("merchants");
    } else if let Some(b) = d.flow.by_name(name).and_then(|l| by_cat(&l.cat)) {
        out.push(b);
    }
    if let Some(b) = d.cat.by_name(name).and_then(|c| by_kind(&c.kind)) {
        out.push(b);
    }
    if d.scan.rows.iter().any(|r| r.name == name) {
        out.push("chests");
    }
    out.sort_unstable();
    out.dedup();
    out
}

pub fn box_of(d: &Data, name: &str) -> Res<&'static str> {
    let b: Vec<&'static str> = boxes_of(d, name);
    match b.as_slice() {
        [one] => Ok(one),
        [] => Err(E::Msg(format!("{name} is not in any box of Key Item Locations, so it is not known whether Key Items may go there. This is a fault in the randomizer, not in your settings"))),
        _ => Err(E::Msg(format!("{name} is in more than one box of Key Item Locations ({}), so it is not known whether Key Items may go there. This is a fault in the randomizer, not in your settings", b.join(", ")))),
    }
}

pub const NOT_SHUFFLED: &str = "Not shuffled";
pub const KEY: &str = "Key";
pub const JUNK: &str = "Junk";

pub fn place_label(d: &Data, name: &str) -> &'static str {
    match box_of(d, name) {
        Ok(id) => BOXES.iter().find(|b| b.0 == id).map_or(NOT_SHUFFLED, |b| b.1),
        Err(_) => NOT_SHUFFLED,
    }
}

pub fn item_kind(o: &Opts, loc: &str) -> &'static str {
    if o.need.contains(loc) { KEY } else { JUNK }
}

pub fn progression(d: &Data, o: &Opts, item: &str) -> bool {
    let Some(i) = d.item(item) else {
        return false;
    };
    if !i.adv {
        return false;
    }
    if HEARTS.contains(&item) {
        return o.hearts;
    }
    if item == TOKEN {
        return o.tokens;
    }
    true
}

pub fn reserved(d: &Data, p: &Plan, name: &str) -> bool {
    (p.songs == Songs::Own && d.song_ok(name))
        || (p.rewards.dungeon_own && d.flow.by_name(name).is_some_and(|l| l.cat == DUNGEON_REWARD_CAT))
        || (p.keys.ganon == Keep::Lacs && name == crate::lacs_key::LOC)
}

pub fn pinned(d: &Data, p: &Plan, name: &str, item: &str) -> bool {
    let Some(i) = d.item(item) else {
        return false;
    };
    (p.songs == Songs::Own && i.actor.as_deref().is_some_and(crate::slice::generate::is_song) && d.song_ok(name))
        || (p.rewards.dungeon_own && i.kind == "DungeonReward" && d.flow.by_name(name).is_some_and(|l| l.cat == DUNGEON_REWARD_CAT))
        || (p.keys.ganon == Keep::Lacs && item == crate::lacs_key::ITEM && name == crate::lacs_key::LOC)
        || (p.silver && crate::slice::silver::is_item(item) && crate::slice::silver::chest_ok(d, name))
}

pub fn refuses(d: &Data, p: &Plan, name: &str, item: &str) -> bool {
    !p.places.all() && progression(d, &p.places, item) && p.places.is_off(d, name) && !pinned(d, p, name, item)
}

fn pinned_item(d: &Data, p: &Plan, item: &str) -> bool {
    let Some(i) = d.item(item) else {
        return false;
    };
    (p.songs == Songs::Own && i.actor.as_deref().is_some_and(crate::slice::generate::is_song))
        || (p.rewards.dungeon_own && i.kind == "DungeonReward")
        || (p.keys.ganon == Keep::Lacs && item == crate::lacs_key::ITEM)
        || (p.silver && crate::slice::silver::is_item(item))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tally {
    pub open: usize,
    pub need: usize,
}

pub struct Look {
    pub tally: Tally,
    pub stuck: Option<Stuck>,
}

pub fn look(d: &Data, w: &World, p: &Plan, free: &[LocId], base: &Placement) -> Look {
    let shut = |l: LocId| {
        let name: &str = &w.locs[l].name;
        !reserved(d, p, name) && (p.places.is_off(d, name) || p.excluded.iter().any(|e| e == name))
    };
    let spots: usize = free.iter().filter(|l| !reserved(d, p, &w.locs[**l].name)).count();
    let closed: usize = free.iter().filter(|l| shut(**l)).count();
    let open: usize = spots - closed;
    if p.places.all() {
        return Look { tally: Tally { open, need: 0 }, stuck: None };
    }
    let ok = |i: ItemId, l: LocId| crate::slice::generate::allowed(d, w, p, i, l);
    let fb: need::Fallbacks = need::Ctx { d, w, p, free, fixed: &[], ok: &ok }.fallbacks(base, &[]);
    let (u_est, c_est): (&[(LocId, ItemId)], &[(LocId, ItemId)]) = if open == 0 { (&[], &[]) } else { (&fb.unlocks, &fb.caps) };
    let Some(n) = need::estimate(d, w, p, base, free, u_est, c_est) else {
        return Look { tally: Tally { open, need: 0 }, stuck: None };
    };
    let stay: Vec<LocId> = if open == 0 { Vec::new() } else { fb.unlocks.iter().chain(fb.caps.iter()).map(|x| x.0).collect() };
    let need: usize = free
        .iter()
        .filter(|l| n.contains(l) && !stay.contains(l))
        .filter(|l| base.get(**l).is_some_and(|i| !pinned_item(d, p, &w.items.names[i])))
        .count();
    Look { tally: Tally { open, need }, stuck: stuck_of(d, w, p, free, &n, &fb) }
}

pub fn tally(d: &Data, w: &World, p: &Plan, free: &[LocId], base: &Placement) -> Tally {
    look(d, w, p, free, base).tally
}

pub fn warning(l: &Look) -> Option<String> {
    short(&l.tally).or_else(|| l.stuck.as_ref().map(|s| s.text()))
}

pub fn stays(d: &Data, w: &World, p: &Plan, free: &[LocId], base: &Placement) -> Vec<(LocId, ItemId)> {
    let ok = |i: ItemId, l: LocId| crate::slice::generate::allowed(d, w, p, i, l);
    need::Ctx { d, w, p, free, fixed: &[], ok: &ok }.stays(base, &[])
}

pub fn fallbacks(d: &Data, w: &World, p: &Plan, free: &[LocId], base: &Placement) -> need::Fallbacks {
    let ok = |i: ItemId, l: LocId| crate::slice::generate::allowed(d, w, p, i, l);
    need::Ctx { d, w, p, free, fixed: &[], ok: &ok }.fallbacks(base, &[])
}

pub fn names_text(names: &[String]) -> String {
    match names {
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        [a, b, c] => format!("{a}, {b} and {c}"),
        [a, b, c, ..] => format!("{a}, {b}, {c} and others"),
        [] => String::new(),
    }
}

pub fn chest_note(names: &[String]) -> Option<String> {
    match names {
        [] => None,
        [one] => Some(format!("One Key Item can't go in any ticked place, so it goes in a random chest instead: {one}.")),
        many => Some(format!("Some Key Items can't go in any ticked place, so they go in random chests instead: {}.", names_text(many))),
    }
}

pub fn stay_note(names: &[String]) -> Option<String> {
    match names {
        [] => None,
        [one] => Some(format!("One Key Item can't go in any ticked place, so it stays in its usual place: {one}.")),
        many => Some(format!("Some Key Items can't go in any ticked place, so they stay in their usual places: {}.", names_text(many))),
    }
}

pub fn left_text(names: &[String]) -> String {
    format!("No seed can be made with these settings, no ticked place could take {}. Tick more places in Key Item Locations", names_text(names))
}

pub fn short(t: &Tally) -> Option<String> {
    (t.need > t.open).then(|| {
        let more: usize = t.need - t.open;
        format!("Needs at least {more} more {}", if more == 1 { "location" } else { "locations" })
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stuck {
    pub chest: Vec<String>,
    pub names: Vec<String>,
    pub boxes: Vec<&'static str>,
}

impl Stuck {
    pub fn names_text(&self) -> String {
        names_text(&self.names)
    }

    pub fn text(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(c) = chest_note(&self.chest) {
            parts.push(c);
        }
        if let Some(s) = stay_note(&self.names) {
            parts.push(s);
            if !self.boxes.is_empty() {
                parts.push(self.tick_text());
            }
        }
        parts.join(" ")
    }

    pub fn tick_text(&self) -> String {
        let labels: Vec<&str> = self.boxes.iter().filter_map(|id| BOXES.iter().find(|b| b.0 == *id).map(|b| b.1)).collect();
        let them: &str = if self.names.len() == 1 { "it" } else { "them" };
        match labels.as_slice() {
            [one] => format!("Tick {one} in Key Item Locations to let {them} move."),
            many => format!("Tick each of these in Key Item Locations to let {them} move: {}.", many.join(", ")),
        }
    }
}

pub fn stuck(d: &Data, w: &World, p: &Plan, free: &[LocId], base: &Placement) -> Option<Stuck> {
    look(d, w, p, free, base).stuck
}

fn stuck_of(d: &Data, w: &World, p: &Plan, free: &[LocId], need: &BS<LocId>, fb: &need::Fallbacks) -> Option<Stuck> {
    let mut chest_seen: Vec<ItemId> = Vec::new();
    let mut chest: Vec<String> = Vec::new();
    for (l, i) in fb.unlocks.iter().chain(fb.caps.iter()).copied() {
        if chest_seen.contains(&i) || !need.contains(&l) || !fb.chest_counts.contains_key(&i) {
            continue;
        }
        chest_seen.push(i);
        chest.push(w.items.names[i].clone());
    }
    let mut seen: Vec<ItemId> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut fits: Vec<Vec<&'static str>> = Vec::new();
    for (l, i) in fb.vanilla_stays.iter().copied() {
        if seen.contains(&i) || !need.contains(&l) {
            continue;
        }
        seen.push(i);
        let name: &str = &w.items.names[i];
        let mut here: Vec<&'static str> = Vec::new();
        for l in free.iter().filter(|l| crate::slice::generate::allowed(d, w, p, i, **l)) {
            if let Ok(b) = box_of(d, &w.locs[*l].name)
                && p.places.off.contains(&b)
                && !here.contains(&b)
            {
                here.push(b);
            }
        }
        names.push(name.to_string());
        fits.push(here);
    }
    let mut left: Vec<usize> = (0..names.len()).collect();
    let mut boxes: Vec<&'static str> = Vec::new();
    while !left.is_empty() {
        let mut best: Option<(&'static str, usize)> = None;
        for b in BOXES.iter().map(|b| b.0) {
            let n: usize = left.iter().filter(|k| fits[**k].contains(&b)).count();
            if n > best.map_or(0, |x| x.1) {
                best = Some((b, n));
            }
        }
        let Some((b, _)) = best else {
            break;
        };
        boxes.push(b);
        left.retain(|k| !fits[*k].contains(&b));
    }
    (!chest.is_empty() || !names.is_empty()).then_some(Stuck { chest, names, boxes })
}

pub fn check(d: &Data, w: &World, p: &Plan, free: &[LocId], base: &Placement) -> Res<()> {
    if p.places.all() {
        return Ok(());
    }
    let t: Tally = tally(d, w, p, free, base);
    match short(&t) {
        Some(m) => Err(E::Msg(format!("{m}. Tick more places in Key Item Locations or shuffle fewer items"))),
        None => Ok(()),
    }
}

pub fn verify(d: &Data, w: &World, p: &Plan, free: &[LocId], got: &Placement) -> Res<()> {
    for l in free {
        let Some(i) = got.get(*l) else {
            continue;
        };
        if refuses(d, p, &w.locs[*l].name, &w.items.names[i]) {
            return Err(E::Msg(format!("{} is a Key Item, and {} is not ticked in Key Item Locations", w.items.names[i], w.locs[*l].name)));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
