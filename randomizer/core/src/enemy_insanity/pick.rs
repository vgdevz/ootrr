use std::collections::{BTreeMap as BM, BTreeSet as BS};

use crate::enemy_rando::data::{Data, Death, Kind, Placement, Scope, Source};
use crate::enemy_insanity::gone::{reason_of, STEERED};
use crate::pot_slice::pick::cut;
use crate::slice::support::Mode;
use crate::world::World;

pub const NOT_SWAPPABLE: &str = "not tested standing in the game, or a story actor";
pub const NO_KIND: &str = "kind is not in the enemy kinds table";
pub const NO_KILL: &str = "kind has no way to be killed";
pub const NOT_PROVEN: &str = "kind not proven to hold an item";
pub const NOT_ONCE: &str = "kind respawns every time, splits, revives or has no clean death";
pub const NO_SPOT: &str = "no logic region or item spot in the data";
pub const NO_REGION: &str = "region is not in the logic world";
pub const HELD_BACK: &str = STEERED;

fn key(p: &Placement) -> String {
    match p.hash {
        Some(h) => format!("{h:016x}"),
        None => p.id.clone(),
    }
}

fn dies_once(k: &Kind) -> bool {
    matches!(k.dies, Some(Death::Once) | Some(Death::RespawnsOnLoad)) && !k.id.ends_with("_AlwaysRespawn")
}

pub fn counts(k: &Kind) -> bool {
    k.can_kill.is_some() && k.holds_item == Some(true) && dies_once(k)
}

fn intrinsic(d: &Data, p: &Placement) -> Option<&'static str> {
    if !p.can_be_swapped {
        return Some(NOT_SWAPPABLE);
    }
    if let Some(r) = reason_of(p) {
        return Some(r);
    }
    let Some(k) = d.kinds.get(&p.kind) else {
        return Some(NO_KIND);
    };
    if !counts(k) {
        if k.can_kill.is_none() {
            return Some(NO_KILL);
        }
        if k.holds_item != Some(true) {
            return Some(NOT_PROVEN);
        }
        return Some(NOT_ONCE);
    }
    if p.region.is_none() || p.item_spot.is_none() || p.drop.is_none() {
        return Some(NO_SPOT);
    }
    None
}

pub fn passes(d: &Data, p: &Placement) -> bool {
    intrinsic(d, p).is_none()
}

pub fn held(d: &Data) -> BS<&str> {
    let mut hashes: BS<u64> = BS::new();
    let mut ids: BS<&str> = BS::new();
    for p in d.placements.iter().filter(|p| p.source == Source::Vanilla && p.scope == Scope::Enemy) {
        if let (None, Some(h)) = (intrinsic(d, p), p.hash) {
            hashes.insert(h);
        }
    }
    for p in d.placements.iter().filter(|p| p.source == Source::Vanilla && p.scope == Scope::Enemy) {
        if p.hash.is_some_and(|h| hashes.contains(&h)) || intrinsic(d, p).is_none() {
            ids.insert(p.id.as_str());
        }
    }
    ids
}

fn judge<'a>(d: &'a Data, w: &World, m: Mode, p: &'a Placement) -> Option<&'static str> {
    if let Some(r) = intrinsic(d, p) {
        return Some(r);
    }
    let Some(r) = p.region.as_deref() else {
        return Some(NO_SPOT);
    };
    let Some(i) = w.region(r) else {
        return Some(NO_REGION);
    };
    cut(m, w.regions[i].dungeon.is_some())
}

pub fn add<'a>(d: &'a Data, w: &World, m: Mode, left: &mut BM<String, usize>) -> (usize, Vec<&'a Placement>) {
    let mut out: Vec<&Placement> = Vec::new();
    if m == Mode::Off {
        return (0, out);
    }
    let mut groups: BM<String, Vec<&Placement>> = BM::new();
    for p in &d.placements {
        if p.source == Source::Vanilla && p.scope == Scope::Enemy {
            groups.entry(key(p)).or_default().push(p);
        }
    }
    let seen: usize = groups.len();
    for g in groups.values() {
        let verdicts: Vec<Option<&'static str>> = g.iter().map(|p| judge(d, w, m, p)).collect();
        match verdicts.iter().position(|v| v.is_none()) {
            Some(i) => out.push(g[i]),
            None => {
                if let Some(Some(r)) = verdicts.first() {
                    *left.entry(r.to_string()).or_insert(0) += 1;
                }
            }
        }
    }
    (seen, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemy_rando::data::data;
    use crate::slice::data::Data as SliceData;
    use crate::slice::logic::world;

    struct Fix {
        d: Data,
        w: World,
        dun: String,
        ove: String,
    }

    fn fix() -> Fix {
        let sd: SliceData = SliceData::load().unwrap();
        let w: World = world(&sd).unwrap();
        let dun: String = w.regions.iter().find(|r| r.dungeon.is_some()).map(|r| r.name.clone()).unwrap();
        let ove: String = w.regions.iter().find(|r| r.dungeon.is_none()).map(|r| r.name.clone()).unwrap();
        let real: &Data = data().unwrap();
        let k0: Kind = real.kinds.values().next().unwrap().clone();
        let p0: Placement = real.placements.iter().find(|p| p.source == Source::Vanilla && p.scope == Scope::Enemy).unwrap().clone();
        let mut d: Data = Data::default();
        for (id, holds, dies, kill) in [
            ("KGood", Some(true), Some(Death::Once), true),
            ("KUnproven", None, Some(Death::Once), true),
            ("KNo", Some(false), Some(Death::Once), true),
            ("KSplits", Some(true), Some(Death::Splits), true),
            ("KNoKill", Some(true), Some(Death::Once), false),
        ] {
            let k: Kind = Kind { id: id.to_string(), holds_item: holds, dies, can_kill: if kill { Some("True".to_string()) } else { None }, ..k0.clone() };
            d.kinds.insert(id.to_string(), k);
        }
        let mk = |id: &str, hash: u64, kind: &str, region: Option<&str>| -> Placement {
            Placement {
                id: id.to_string(),
                hash: Some(hash),
                source: Source::Vanilla,
                scope: Scope::Enemy,
                kind: kind.to_string(),
                can_be_swapped: true,
                cannot_be_swapped_reason: None,
                region: region.map(|r| r.to_string()),
                item_spot: region.map(|_| [0.0, 0.0, 0.0]),
                requires: None,
                room: None,
                ..p0.clone()
            }
        };
        d.placements.push(mk("a", 1, "KGood", Some(&dun)));
        d.placements.push(mk("b", 2, "KGood", Some(&dun)));
        d.placements.push(mk("c", 3, "KGood", Some(&ove)));
        d.placements.push(mk("d", 4, "KGood", Some(&ove)));
        d.placements.push(mk("e", 5, "KGood", Some(&ove)));
        d.placements.push(mk("f", 6, "KUnproven", Some(&ove)));
        d.placements.push(mk("g", 7, "KNo", Some(&ove)));
        d.placements.push(mk("h", 8, "KSplits", Some(&ove)));
        d.placements.push(mk("i", 9, "KNoKill", Some(&ove)));
        d.placements.push(mk("j", 10, "KGood", None));
        d.placements.push(mk("k", 11, "KGood", Some("No Such Region")));
        let mut l: Placement = mk("l", 12, "KGood", Some(&ove));
        l.can_be_swapped = false;
        l.cannot_be_swapped_reason = Some("story actor".to_string());
        d.placements.push(l);
        let mut m: Placement = mk("m", 13, "KGood", Some(&ove));
        m.scope = Scope::Boss;
        d.placements.push(m);
        let mut n: Placement = mk("n", 14, "KGood", Some(&ove));
        n.source = Source::Custom;
        d.placements.push(n);
        d.placements.push(mk("pair_adult", 3, "KGood", Some(&ove)));
        d.placements.push(mk("o", 15, "KNotInTheTable", Some(&ove)));
        Fix { d, w, dun, ove }
    }

    fn run(f: &Fix, m: Mode) -> (usize, Vec<String>, BM<String, usize>) {
        let mut left: BM<String, usize> = BM::new();
        let (seen, out): (usize, Vec<&Placement>) = add(&f.d, &f.w, m, &mut left);
        (seen, out.iter().map(|p| p.id.clone()).collect(), left)
    }

    #[test]
    fn off_gives_an_empty_list() {
        let f: Fix = fix();
        let (seen, ids, left): (usize, Vec<String>, BM<String, usize>) = run(&f, Mode::Off);
        assert_eq!(seen, 0);
        assert!(ids.is_empty() && left.is_empty());
    }

    #[test]
    fn overworld_and_dungeons_are_disjoint_and_their_union_is_all() {
        let f: Fix = fix();
        let all: Vec<String> = run(&f, Mode::All).1;
        let dun: Vec<String> = run(&f, Mode::Dungeons).1;
        let ove: Vec<String> = run(&f, Mode::Overworld).1;
        assert_eq!(all, vec!["a", "b", "c", "d", "e"]);
        assert_eq!(dun, vec!["a", "b"]);
        assert_eq!(ove, vec!["c", "d", "e"]);
        assert!(dun.iter().all(|x| !ove.contains(x)));
        let mut u: Vec<String> = dun.iter().chain(ove.iter()).cloned().collect();
        u.sort();
        assert_eq!(u, all);
        assert!(!f.dun.is_empty() && !f.ove.is_empty());
    }

    #[test]
    fn a_kind_not_proven_to_hold_an_item_is_left_out_with_its_reason() {
        let f: Fix = fix();
        let (_, ids, left): (usize, Vec<String>, BM<String, usize>) = run(&f, Mode::All);
        assert!(!ids.contains(&"f".to_string()) && !ids.contains(&"g".to_string()));
        assert_eq!(left.get("kind not proven to hold an item"), Some(&2));
        assert_eq!(left.get(NOT_ONCE), Some(&1));
        assert_eq!(left.get(NO_KILL), Some(&1));
        assert_eq!(left.get("kind is not in the enemy kinds table"), Some(&1));
        assert!(!ids.contains(&"o".to_string()));
        assert_eq!(left.get(NO_SPOT), Some(&1));
        assert_eq!(left.get(NO_REGION), Some(&1));
        assert_eq!(left.get(NOT_SWAPPABLE), Some(&1));
    }

    #[test]
    fn a_held_back_placement_is_left_out_with_its_reason_and_an_unlisted_one_counts() {
        let mut f: Fix = fix();
        let base: Placement = f.d.placements.iter().find(|p| p.id == "c").unwrap().clone();
        let listed: Placement = Placement { id: "gone1".to_string(), hash: Some(101), drop: Some("Sacred Forest Meadow Enemy 1".to_string()), ..base.clone() };
        let other: Placement = Placement { id: "gone2".to_string(), hash: Some(102), drop: Some("Sacred Forest Meadow Enemy 2".to_string()), ..base };
        f.d.placements.push(listed.clone());
        f.d.placements.push(other.clone());
        assert!(!passes(&f.d, &listed));
        assert!(passes(&f.d, &other));
        assert!(!held(&f.d).contains("gone1"));
        assert!(held(&f.d).contains("gone2"));
        let (_, ids, left): (usize, Vec<String>, BM<String, usize>) = run(&f, Mode::All);
        assert!(!ids.contains(&"gone1".to_string()));
        assert!(ids.contains(&"gone2".to_string()));
        assert_eq!(left.get(HELD_BACK), Some(&1));
    }

    #[test]
    fn a_named_dungeon_room_placement_counts_and_an_unnamed_one_is_left_out() {
        let mut f: Fix = fix();
        let base: Placement = f.d.placements.iter().find(|p| p.id == "c").unwrap().clone();
        let free: Placement = Placement { id: "room1".to_string(), hash: Some(201), room: Some(7), drop: Some("Dodongos Cavern Beginning Enemy 1".to_string()), ..base.clone() };
        let steered: Placement = Placement { id: "room2".to_string(), hash: Some(202), room: Some(7), drop: Some("Bottom of the Well Main Area Enemy 5".to_string()), ..base.clone() };
        let unnamed: Placement = Placement { id: "room3".to_string(), hash: Some(0x95c6281cedf26cef), room: Some(7), drop: None, ..base };
        f.d.placements.push(free.clone());
        f.d.placements.push(steered.clone());
        f.d.placements.push(unnamed.clone());
        assert!(passes(&f.d, &free));
        assert!(passes(&f.d, &steered));
        assert!(!passes(&f.d, &unnamed));
        assert!(held(&f.d).contains("room1"));
        assert!(held(&f.d).contains("room2"));
        assert!(!held(&f.d).contains("room3"));
        let (_, ids, _): (usize, Vec<String>, BM<String, usize>) = run(&f, Mode::All);
        assert!(ids.contains(&"room1".to_string()));
        assert!(ids.contains(&"room2".to_string()));
        assert!(!ids.contains(&"room3".to_string()));
    }

    #[test]
    fn the_tier_cut_is_counted_per_mode_and_a_pair_is_one_check() {
        let f: Fix = fix();
        let (seen, ids, left): (usize, Vec<String>, BM<String, usize>) = run(&f, Mode::Dungeons);
        assert_eq!(left.get("its shuffle setting is dungeons only"), Some(&3));
        assert_eq!(ids.iter().filter(|x| x.as_str() == "c" || x.as_str() == "pair_adult").count(), 0);
        assert_eq!(seen, 13);
        let left_all: usize = run(&f, Mode::All).2.values().sum();
        assert_eq!(seen, run(&f, Mode::All).1.len() + left_all);
    }

    #[test]
    fn the_real_data_lists_only_placements_that_pass_every_rule() {
        let sd: SliceData = SliceData::load().unwrap();
        let w: World = world(&sd).unwrap();
        let d: &Data = data().unwrap();
        let mut left: BM<String, usize> = BM::new();
        let (seen, out): (usize, Vec<&Placement>) = add(d, &w, Mode::All, &mut left);
        assert_eq!(seen, out.len() + left.values().sum::<usize>());
        assert!(out.iter().all(|p| d.kinds[&p.kind].holds_item == Some(true) && p.region.is_some() && p.item_spot.is_some()));
        assert!(seen > 0);
    }
}
