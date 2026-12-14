use crate::npc_hints::{self, Kind as NpcKind, Opts as NpcOpts, HI, LO};
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;

use super::ammo::{self, Bags};
use super::data::{AmmoMode, Entry, Phase, DAMPE, DAMPE_RACE_LOC, DAMPE_SECOND, ENTRIES, FISHING, FROGS, MIDO_LOCS, MIDO_SIGN, SHEIK, SHEIK_LINES, SIGNS};
use super::MYSTERY;

const VAGUE: &str = "something useful";
const MIDO_HIDDEN: &str = "Help yourself to what's in the treasure chests. You're welcome!|- Mido, Boss of the Kokiri";
const FISH_ANY: &str = "Bring me {0.3:0000}any fish{0.3:ffff}, big or small, and I'll give ya %1!";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub file: &'static str,
    pub key: &'static str,
    pub body: String,
    pub asks: Vec<Bags>,
    pub short: Vec<String>,
    pub flows: &'static [&'static str],
    pub keep_hint: bool,
}

struct Named {
    phrase: String,
    bags: Option<Bags>,
    short: &'static str,
}

pub fn colored(phrase: &str) -> String {
    format!("{HI}{phrase}{LO}")
}

fn mystery() -> Named {
    Named { phrase: colored(MYSTERY), bags: None, short: ammo::SHORT }
}

pub fn actual<'a>(seed: &'a SeedFile, loc: &str) -> Option<&'a str> {
    if !seed.placements.contains_key(loc) {
        return None;
    }
    seed.cold.get(loc).or_else(|| seed.placements.get(loc)).map(String::as_str)
}

fn is_home(d: &Data, loc: &str, item: &str) -> bool {
    d.vanilla_of(loc) == Some(item) && d.item(item).is_some_and(|i| i.tiers.is_empty())
}

fn named_for(d: &Data, loc: &str, item: &str, mode: AmmoMode, bag: crate::bombchu_bag::Bag) -> Named {
    let bags: Option<Bags> = ammo::bags(d, item, bag);
    let phrase: String = if mode == AmmoMode::Vague && bags.is_some() {
        colored(VAGUE)
    } else {
        colored(&npc_hints::item_phrase(item))
    };
    let kept: Option<Bags> = match mode {
        AmmoMode::Flow(_) => bags,
        AmmoMode::Named | AmmoMode::Vague => None,
    };
    Named { phrase, bags: kept, short: ammo::short(loc) }
}

fn mark(n: usize) -> String {
    format!("%{}", n + 1)
}

fn fill(text: &str, items: &[Named], asks: &[Bags], mask: usize) -> String {
    let mut body: String = text.to_string();
    for (n, item) in items.iter().enumerate() {
        let short: bool = item.bags.and_then(|b| asks.iter().position(|a| *a == b)).is_some_and(|i| mask >> i & 1 == 1);
        let word: String = if short { colored(item.short) } else { item.phrase.clone() };
        body = body.replace(&mark(n), &word);
    }
    body
}

fn make_edit(file: &'static str, key: &'static str, text: &str, items: &[Named], flows: &'static [&'static str], keep_hint: bool) -> Edit {
    let mut asks: Vec<Bags> = Vec::new();
    for (n, item) in items.iter().enumerate() {
        if let Some(b) = item.bags.filter(|b| text.contains(&mark(n)) && !asks.contains(b)) {
            asks.push(b);
        }
    }
    let body: String = fill(text, items, &asks, 0);
    let short: Vec<String> = (1..1usize << asks.len()).map(|mask| fill(text, items, &asks, mask)).collect();
    Edit { file, key, body, asks, short, flows, keep_hint }
}

fn flows_of(mode: AmmoMode) -> &'static [&'static str] {
    match mode {
        AmmoMode::Flow(fs) => fs,
        AmmoMode::Named | AmmoMode::Vague => &[],
    }
}

fn resolve_entry(d: &Data, seed: &SeedFile, e: &Entry) -> Option<(Vec<Named>, bool)> {
    let mut raw: Vec<(&str, &str)> = Vec::with_capacity(e.locs.len());
    for &loc in e.locs {
        let item: &str = actual(seed, loc)?;
        raw.push((loc, item));
    }
    let home: bool = raw.iter().all(|&(loc, item)| is_home(d, loc, item));
    let mut out: Vec<Named> = Vec::with_capacity(raw.len());
    let bag: crate::bombchu_bag::Bag = crate::bombchu_bag::of(seed);
    for (n, &(loc, item)) in raw.iter().enumerate() {
        let mut x: Named = named_for(d, loc, item, e.ammo, bag);
        x.bags = x.bags.filter(|b| !raw[..n].iter().any(|&(_, prev)| ammo::brings(d, prev, b)));
        out.push(x);
    }
    Some((out, home))
}

fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

fn mido(d: &Data, seed: &SeedFile, reveal: bool) -> Option<Edit> {
    if !MIDO_LOCS.iter().any(|l| seed.placements.contains_key(*l)) {
        return None;
    }
    if !reveal {
        return Some(make_edit(SIGNS, MIDO_SIGN, MIDO_HIDDEN, &[], &[], false));
    }
    if MIDO_LOCS.iter().all(|l| actual(seed, l).is_none_or(|i| is_home(d, l, i) || i.starts_with("Rupee"))) {
        return None;
    }
    let mut names: Vec<String> = Vec::new();
    let bag: crate::bombchu_bag::Bag = crate::bombchu_bag::of(seed);
    for l in MIDO_LOCS {
        let item: &str = actual(seed, l).or_else(|| d.vanilla_of(l))?;
        let name: String = named_for(d, l, item, AmmoMode::Vague, bag).phrase;
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let body: String = format!("Help yourself to {} in the treasure chests. You're welcome!|- Mido, Boss of the Kokiri", listed(&names));
    Some(make_edit(SIGNS, MIDO_SIGN, &body, &[], &[], false))
}

pub fn edits(d: &Data, seed: &SeedFile, any_fish: bool, npc: &NpcOpts, reveal: bool) -> Vec<Edit> {
    let mut out: Vec<Edit> = Vec::new();
    for e in ENTRIES {
        let Some((items, home)) = resolve_entry(d, seed, e) else {
            continue;
        };
        let flows: &[&str] = flows_of(e.ammo);
        for spec in e.lines {
            if e.file == FROGS && spec.key == "Talk_19" && npc.has(NpcKind::Frogs) {
                continue;
            }
            let text: &str = if any_fish && e.file == FISHING { FISH_ANY } else { spec.text };
            if reveal || spec.phase == Phase::After {
                if !home {
                    out.push(make_edit(e.file, spec.key, text, &items, flows, false));
                }
            } else {
                let hidden_text: &str = spec.hidden.unwrap_or(text);
                let hides: Vec<Named> = (0..e.locs.len()).map(|_| mystery()).collect();
                out.push(make_edit(e.file, spec.key, hidden_text, &hides, &[], false));
            }
        }
    }
    if seed.placements.contains_key(DAMPE_RACE_LOC) {
        for &(key, text) in &DAMPE_SECOND {
            out.push(make_edit(DAMPE, key, text, &[], &[], false));
        }
        if actual(seed, DAMPE_RACE_LOC) != Some("Progressive Hookshot") {
            for &(key, text) in &SHEIK_LINES {
                out.push(make_edit(SHEIK, key, text, &[], &[], true));
            }
        }
    }
    if let Some(m) = mido(d, seed, reveal) {
        out.push(m);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::npc_hints::Opts as NpcOpts;
    use crate::settings::Settings;
    use crate::slice::tcg_keys::KEY_ITEM;
    use std::collections::BTreeMap as BM;

    #[test]
    fn medigoron_with_reveal_on_names_the_treasure_chest_game_key_in_full() {
        let d: Data = crate::slice::tcg_keys::with(Data::load().unwrap(), true);
        let m: BM<String, String> = [("GC Medigoron".to_string(), KEY_ITEM.to_string())].into_iter().collect();
        let seed: SeedFile = SeedFile::new("s", &Settings::default(), "g", m).unwrap();
        let eds: Vec<Edit> = edits(&d, &seed, false, &NpcOpts::default(), true);
        let medi: Vec<&Edit> = eds.iter().filter(|e| e.file == crate::prize_text::data::MEDIGORON).collect();
        let want: String = colored("a Small Key (Treasure Chest Game)");
        for key in ["Talk_01", "Talk_09", "Talk_02", "Talk_03", "Talk_17", "Talk_18"] {
            let e: &Edit = medi.iter().find(|e| e.key == key).unwrap_or_else(|| panic!("no Medigoron line {key}: {:?}", medi.iter().map(|e| e.key).collect::<Vec<_>>()));
            assert!(e.body.contains(&want), "{key}: {}", e.body);
            assert!(!e.body.contains("the Small Key"), "{key}: {}", e.body);
            assert!(!e.body.contains(MYSTERY), "{key}: {}", e.body);
        }
    }
}
