use std::fmt::Write as W;

use crate::error::{Error as E, Res};
use crate::logic_items::ItemId;
use crate::search::{explore, Search};
use crate::world::{LocId, Placement, World};

/// Items that come in tiers but keep OoTR's plain names in the logic. The spoiler shows them
/// with a "Progressive" name like the Hookshot, so every tiered item reads the same way.
pub const SHOWN: [(&str, &str); 5] = [
    ("Bow", "Progressive Bow"),
    ("Bomb Bag", "Progressive Bomb Bag"),
    ("Slingshot", "Progressive Slingshot"),
    ("Magic Meter", "Progressive Magic Meter"),
    ("Ocarina", "Progressive Ocarina"),
];

/// What the tiers of the renamed items are, for the top of the spoiler.
pub const LEGEND: &str = "Progressive items, in the order they are found:
  Progressive Bow: Fairy Bow with a quiver of 30 arrows, then the big quiver (40), then the biggest quiver (50)
  Progressive Bomb Bag: Bomb Bag, then the big bomb bag, then the biggest bomb bag
  Progressive Slingshot: Fairy Slingshot with a bullet bag of 30 seeds, then the big bullet bag (40), then the biggest bullet bag (50)
  Progressive Magic Meter: Gift of Improved Spin (gives the magic meter and the magic spin attack), then Gift of Doubled Magic
  Progressive Ocarina: Fairy Ocarina, then Ocarina of Time
";

/// The name the spoiler shows for a logic item name.
pub fn shown(name: &str) -> &str {
    SHOWN.iter().find(|(n, _)| *n == name).map(|(_, s)| *s).unwrap_or(name)
}

pub fn hinted(name: &str) -> &str {
    // Mainter Says to not delete this comment. To be removed/enabled in the future when setting becomes public.
    if name == "Ice Trap" {
        return "Rupee (1)";
    }
    shown(name)
}

/// The logic item name behind a shown name, so a name copied from the spoiler still works.
pub fn unshown(name: &str) -> &str {
    SHOWN.iter().find(|(_, s)| s.eq_ignore_ascii_case(name.trim())).map(|(n, _)| *n).unwrap_or(name)
}

#[derive(Clone, Debug)]
pub struct Spoiler {
    pub spheres: Vec<Vec<(LocId, ItemId)>>,
    pub required: Vec<LocId>,
}

fn spheres_of(w: &World, place: &Placement) -> (Vec<Vec<LocId>>, bool) {
    let mut s: Search = Search::new(w);
    let mut out: Vec<Vec<LocId>> = Vec::new();
    let mut found: Vec<LocId> = s.settle(place, false);
    if s.won() {
        return (out, true);
    }
    while !found.is_empty() {
        found.sort_unstable();
        for l in &found {
            if let Some(i) = place.get(*l) {
                s.add(i, 1);
            }
        }
        out.push(found);
        if s.won() {
            break;
        }
        found = s.settle(place, false);
    }
    let won: bool = s.won();
    (out, won)
}

pub fn playthrough(w: &World, place: &Placement) -> Res<Spoiler> {
    let (first, won): (Vec<Vec<LocId>>, bool) = spheres_of(w, place);
    if !won {
        return Err(E::Format("the game is not beatable with this placement"));
    }
    let mut keep: Placement = Placement::new(place.item.len());
    for l in first.iter().flatten() {
        keep.item[*l] = place.item[*l];
    }
    let mut required: Vec<LocId> = Vec::new();
    for sphere in first.iter().rev() {
        for l in sphere.iter().rev() {
            let it: Option<ItemId> = keep.item[*l];
            keep.item[*l] = None;
            if !explore(w, &keep, &[]).won() {
                keep.item[*l] = it;
                required.push(*l);
            }
        }
    }
    required.sort_unstable();
    let (last, _): (Vec<Vec<LocId>>, bool) = spheres_of(w, &keep);
    let mut spheres: Vec<Vec<(LocId, ItemId)>> = Vec::with_capacity(last.len());
    for sphere in &last {
        let mut row: Vec<(LocId, ItemId)> = Vec::with_capacity(sphere.len());
        for l in sphere {
            if let Some(i) = keep.get(*l) {
                row.push((*l, i));
            }
        }
        if !row.is_empty() {
            spheres.push(row);
        }
    }
    Ok(Spoiler { spheres, required })
}

/// The required locations nothing else can stand in for: with every other item where it lies,
/// the game cannot be won without this one. `required` is one way to win, so it also keeps one
/// of several bottles, or the earlier of two routes to the same door, and the items that lead to
/// the copy it kept. A player can skip those, so they are not on the way of the hero.
pub fn pivotal(w: &World, place: &Placement, required: &[LocId]) -> Vec<LocId> {
    let mut rest: Placement = place.clone();
    let mut out: Vec<LocId> = Vec::new();
    for &l in required {
        let it: Option<ItemId> = rest.item[l];
        rest.item[l] = None;
        if !explore(w, &rest, &[]).won() {
            out.push(l);
        }
        rest.item[l] = it;
    }
    out
}

impl Spoiler {
    pub fn render(&self, w: &World, place: &Placement) -> String {
        let mut out: String = String::new();
        let _ = writeln!(
            out,
            "Playthrough: {} required locations in {} spheres",
            self.required.len(),
            self.spheres.len()
        );
        for (n, sphere) in self.spheres.iter().enumerate() {
            let _ = writeln!(out, "Sphere {}", n + 1);
            for (l, i) in sphere {
                let _ = writeln!(out, "  {}: {}", w.locs[*l].name, shown(&w.items.names[*i]));
            }
        }
        let _ = writeln!(out, "Placement of {} locations", w.real.len());
        for l in &w.real {
            let name: &str = match place.get(*l) {
                Some(i) => shown(&w.items.names[i]),
                None => "(empty)",
            };
            let _ = writeln!(out, "  {}: {}", w.locs[*l].name, name);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Spec;

    fn world(text: &str) -> World {
        World::build(&Spec::from_bundle(text).unwrap()).unwrap()
    }

    fn put(w: &World, p: &mut Placement, loc: &str, item: &str) {
        p.put(w.loc(loc).unwrap(), w.item(item).unwrap());
    }

    const CHAIN: &str = r#"{
        "goal": "Win",
        "items": [{"name": "Key1", "advancement": true}, {"name": "Key2", "advancement": true},
                  {"name": "Crown", "advancement": true}, {"name": "Extra", "advancement": true}],
        "regions": [{"region_name": "Root",
            "locations": {"L1": "True", "L2": "Key1", "L3": "Key2", "Decoy": "True"},
            "events": {"Win": "Crown"}}]
    }"#;

    #[test]
    fn spheres_follow_the_dependency_chain_and_drop_decoys() {
        let w: World = world(CHAIN);
        let mut p: Placement = Placement::new(w.locs.len());
        put(&w, &mut p, "L1", "Key1");
        put(&w, &mut p, "L2", "Key2");
        put(&w, &mut p, "L3", "Crown");
        put(&w, &mut p, "Decoy", "Extra");
        let sp: Spoiler = playthrough(&w, &p).unwrap();
        let names: Vec<Vec<&str>> = sp
            .spheres
            .iter()
            .map(|s| s.iter().map(|(l, _)| w.locs[*l].name.as_str()).collect())
            .collect();
        assert_eq!(names, vec![vec!["L1"], vec!["L2"], vec!["L3"]]);
        assert_eq!(sp.required.len(), 3);
        assert!(!sp.required.contains(&w.loc("Decoy").unwrap()));
    }

    #[test]
    fn unbeatable_placements_are_refused() {
        let w: World = world(CHAIN);
        let mut p: Placement = Placement::new(w.locs.len());
        put(&w, &mut p, "L1", "Extra");
        put(&w, &mut p, "L2", "Key2");
        put(&w, &mut p, "L3", "Crown");
        assert!(playthrough(&w, &p).is_err());
    }

    #[test]
    fn spare_copies_of_a_counted_item_are_not_required() {
        let w: World = world(
            r#"{
            "goal": "Win",
            "items": [{"name": "Key", "advancement": true, "count": 3}],
            "regions": [{"region_name": "Root",
                "locations": {"K1": "True", "K2": "True", "K3": "True"},
                "events": {"Win": "(Key, 2)"}}]
        }"#,
        );
        let mut p: Placement = Placement::new(w.locs.len());
        for n in ["K1", "K2", "K3"] {
            put(&w, &mut p, n, "Key");
        }
        let sp: Spoiler = playthrough(&w, &p).unwrap();
        assert_eq!(sp.required.len(), 2);
        assert_eq!(sp.spheres.len(), 1);
        assert_eq!(sp.spheres[0].len(), 2);
    }

    /// The report: a stone put a trade item's area on the way of the hero. The trade led to a
    /// bottle and the playthrough walked through that one, so the bottle and the trade item were
    /// both "required" although the other bottle does the same job.
    #[test]
    fn an_item_another_one_can_stand_in_for_is_not_pivotal() {
        let w: World = world(
            r#"{
            "goal": "Win",
            "items": [{"name": "Trade", "advancement": true}, {"name": "Bottle", "advancement": true, "count": 2},
                      {"name": "Key", "advancement": true}, {"name": "Sword", "advancement": true},
                      {"name": "Crown", "advancement": true}],
            "regions": [{"region_name": "Root",
                "locations": {"Start": "True", "Hill": "True", "Trader": "Trade", "Gate": "Key", "Far": "Sword", "End": "Bottle"},
                "events": {"Win": "Crown"}}]
        }"#,
        );
        let names = |v: &[LocId]| -> Vec<&str> {
            let mut n: Vec<&str> = v.iter().map(|l| w.locs[*l].name.as_str()).collect();
            n.sort_unstable();
            n
        };
        let mut p: Placement = Placement::new(w.locs.len());
        put(&w, &mut p, "Start", "Trade");
        put(&w, &mut p, "Trader", "Bottle");
        put(&w, &mut p, "Hill", "Key");
        put(&w, &mut p, "Gate", "Sword");
        put(&w, &mut p, "End", "Crown");
        // One bottle, behind the trade: every step to it is on the way of the hero.
        let sp: Spoiler = playthrough(&w, &p).unwrap();
        assert_eq!(names(&sp.required), vec!["End", "Start", "Trader"]);
        assert_eq!(names(&pivotal(&w, &p, &sp.required)), vec!["End", "Start", "Trader"]);
        // A second bottle one step further: the playthrough still goes through the trade, and the
        // player has to do neither the trade nor the other route.
        put(&w, &mut p, "Far", "Bottle");
        let sp: Spoiler = playthrough(&w, &p).unwrap();
        assert_eq!(names(&sp.required), vec!["End", "Start", "Trader"]);
        assert_eq!(names(&pivotal(&w, &p, &sp.required)), vec!["End"]);
    }

    #[test]
    fn events_do_not_cost_a_sphere() {
        let w: World = world(
            r#"{
            "goal": "Win",
            "items": [{"name": "Lens", "advancement": true}, {"name": "Crown", "advancement": true}],
            "regions": [{"region_name": "Root",
                "locations": {"A": "True", "B": "Lit"},
                "events": {"Lit": "Lens", "Win": "Crown"}}]
        }"#,
        );
        let mut p: Placement = Placement::new(w.locs.len());
        put(&w, &mut p, "A", "Lens");
        put(&w, &mut p, "B", "Crown");
        let sp: Spoiler = playthrough(&w, &p).unwrap();
        assert_eq!(sp.spheres.len(), 2);
    }

    #[test]
    fn tiered_items_show_progressive_names_and_read_back() {
        for (n, sh) in SHOWN {
            assert_eq!(shown(n), sh);
            assert_eq!(unshown(sh), n);
            assert_eq!(unshown(&sh.to_lowercase()), n);
            assert!(LEGEND.contains(sh), "{sh}");
        }
        assert_eq!(shown("Progressive Hookshot"), "Progressive Hookshot");
        assert_eq!(unshown("Bow"), "Bow");
        assert!(LEGEND.contains("Gift of Improved Spin"));
    }

    #[test]
    fn render_lists_spheres_and_placement() {
        let w: World = world(CHAIN);
        let mut p: Placement = Placement::new(w.locs.len());
        put(&w, &mut p, "L1", "Key1");
        put(&w, &mut p, "L2", "Key2");
        put(&w, &mut p, "L3", "Crown");
        let sp: Spoiler = playthrough(&w, &p).unwrap();
        let t: String = sp.render(&w, &p);
        assert!(t.contains("Playthrough: 3 required locations in 3 spheres"));
        assert!(t.contains("Sphere 2\n  L2: Key2"));
        assert!(t.contains("Decoy: (empty)"));
    }

    #[test]
    fn sphere_indexes_are_tight_on_generated_worlds() {
        use crate::fill::{fill, FillCfg, Filled};
        use crate::logic_synth::synth_world;
        use crate::rng::Rng;
        let mut deepest: usize = 0;
        for k in 0..12u64 {
            let w: World = synth_world(60 + (k as usize) * 40, k).unwrap();
            let pool: Vec<ItemId> = w.pool();
            let f: Filled = fill(&w, &pool, &mut Rng::from_seed(k + 100), &FillCfg::new()).unwrap();
            let sp: Spoiler = playthrough(&w, &f.place).unwrap();
            deepest = deepest.max(sp.spheres.len());
            let mut have: Placement = Placement::new(w.locs.len());
            let mut before: Placement = Placement::new(w.locs.len());
            for (n, sphere) in sp.spheres.iter().enumerate() {
                let now: Search = explore(&w, &have, &[]);
                for (l, _) in sphere {
                    assert!(now.loc_access(*l), "world {k}: {} not open in sphere {}", w.locs[*l].name, n + 1);
                    if n >= 1 {
                        let earlier: Search = explore(&w, &before, &[]);
                        assert!(!earlier.loc_access(*l), "world {k}: {} opens a sphere early", w.locs[*l].name);
                    }
                }
                before = have.clone();
                for (l, i) in sphere {
                    have.put(*l, *i);
                }
            }
            assert!(explore(&w, &have, &[]).won());
        }
        assert!(deepest >= 3);
    }

    fn agree(w: &World, sp: &Spoiler, tag: &str) {
        let mut walked: Vec<&str> = sp.spheres.iter().flatten().map(|(l, _)| w.locs[*l].name.as_str()).collect();
        walked.sort_unstable();
        let mut listed: Vec<&str> = sp.required.iter().map(|l| w.locs[*l].name.as_str()).collect();
        listed.sort_unstable();
        assert_eq!(walked, listed, "{tag}: the spheres walk the first list, required is the second");
        let mut only: Placement = Placement::new(w.locs.len());
        for (l, i) in sp.spheres.iter().flatten() {
            only.put(*l, *i);
        }
        assert!(explore(w, &only, &[]).won(), "{tag}: the required locations alone do not win");
    }

    #[test]
    fn the_spheres_walk_exactly_the_required_locations_when_a_later_copy_could_stand_in() {
        let w: World = world(
            r#"{
            "goal": "Sword",
            "items": [{"name": "Key", "advancement": true}, {"name": "Sword", "advancement": true, "count": 2},
                      {"name": "Junk"}],
            "regions": [{"region_name": "Root",
                "locations": {"Far": "Key", "Gate": "True", "Near": "True", "Past": "Key"}}]
        }"#,
        );
        assert!(w.loc("Near").unwrap() > w.loc("Gate").unwrap());
        let mut p: Placement = Placement::new(w.locs.len());
        put(&w, &mut p, "Near", "Sword");
        put(&w, &mut p, "Gate", "Key");
        put(&w, &mut p, "Far", "Sword");
        put(&w, &mut p, "Past", "Junk");
        let sp: Spoiler = playthrough(&w, &p).unwrap();
        agree(&w, &sp, "copy");
        let names: Vec<Vec<&str>> = sp
            .spheres
            .iter()
            .map(|s| s.iter().map(|(l, _)| w.locs[*l].name.as_str()).collect())
            .collect();
        assert_eq!(names, vec![vec!["Near"]]);
        assert_eq!(sp.required, vec![w.loc("Near").unwrap()]);
    }

    #[test]
    fn the_spheres_walk_exactly_the_required_locations_on_generated_worlds() {
        use crate::fill::{fill, FillCfg, Filled};
        use crate::logic_synth::{synth_spec, synth_world};
        use crate::rng::Rng;
        for k in 0..12u64 {
            let w: World = synth_world(60 + (k as usize) * 40, k).unwrap();
            let pool: Vec<ItemId> = w.pool();
            let f: Filled = fill(&w, &pool, &mut Rng::from_seed(k + 100), &FillCfg::new()).unwrap();
            let sp: Spoiler = playthrough(&w, &f.place).unwrap();
            agree(&w, &sp, &format!("world {k}"));
        }
        for k in 0..12u64 {
            let mut s: Spec = synth_spec(80 + (k as usize) * 30, k).unwrap();
            for it in s.items.iter_mut().filter(|it| it.name == "Junk") {
                it.count -= 9;
            }
            s.add_item("Shard", true, 9);
            s.goal = "(Shard, 4)".to_string();
            let w: World = World::build(&s).unwrap();
            let pool: Vec<ItemId> = w.pool();
            let f: Filled = fill(&w, &pool, &mut Rng::from_seed(k + 200), &FillCfg::new()).unwrap();
            let sp: Spoiler = playthrough(&w, &f.place).unwrap();
            agree(&w, &sp, &format!("shard world {k}"));
        }
        for seed in ["a", "b", "c", "d", "e", "f", "g", "h"] {
            let w: World = crate::logic_demo::demo_world().unwrap();
            let pool: Vec<ItemId> = w.pool();
            let f: Filled = fill(&w, &pool, &mut Rng::from_text(seed), &FillCfg::new()).unwrap();
            let sp: Spoiler = playthrough(&w, &f.place).unwrap();
            agree(&w, &sp, seed);
        }
    }

    #[test]
    fn already_won_worlds_have_no_spheres() {
        let w: World = world(
            r#"{"goal": "True", "items": ["Junk"],
                "regions": [{"region_name": "Root", "locations": {"A": "True"}}]}"#,
        );
        let mut p: Placement = Placement::new(w.locs.len());
        put(&w, &mut p, "A", "Junk");
        let sp: Spoiler = playthrough(&w, &p).unwrap();
        assert!(sp.spheres.is_empty() && sp.required.is_empty());
    }
}
