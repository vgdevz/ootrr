use crate::error::{Error as E, Res};
use crate::logic_json::Json as Lj;
use crate::pot_slice::rocks::{apply_with, named, Spot};

pub const KEY: &str = "menu_scrub_checks";
pub const ON: &str = "on";
pub const FIELD: &str = "Hyrule Field";
pub const GROTTO: &str = "HF Grotto South of LLR Wall";
pub const NEIGHBOUR: &str = "HF Grotto South of LLR Tower";
pub const HOLE: &str = "is_child and can_open_bomb_grotto";

const STUN: &str = "can_stun_deku";
const THEATER: &str = "is_child and can_stun_deku";

pub const LOCS: [(&str, &str, &str, &str); 8] = [
    ("Dodongos Cavern Business Scrub", "Dodongos Cavern Torch Room", "can_blast_or_smash or Progressive_Strength_Upgrade", "Dodongo's Cavern"),
    ("Bottom of the Well Business Scrub", "Bottom of the Well Left Side", STUN, "Bottom of the Well"),
    ("Shadow Temple Business Scrub", "Shadow Temple Huge Pit", "logic_lens_shadow_platform or can_use(Lens_of_Truth)", "Shadow Temple"),
    ("HF Grotto South of LLR Wall Business Scrub Seeds", GROTTO, STUN, FIELD),
    ("HF Grotto South of LLR Wall Business Scrub Nuts", GROTTO, STUN, FIELD),
    ("HF Grotto South of LLR Wall Business Scrub Bombs", GROTTO, STUN, FIELD),
    ("LW Theater Business Scrub Potion", "LW Beyond Mido", THEATER, "Lost Woods"),
    ("LW Theater Business Scrub Bug", "LW Beyond Mido", THEATER, "Lost Woods"),
];

pub fn wanted(over: &[(&str, &str)]) -> bool {
    over.iter().any(|(k, v)| *k == KEY && *v == ON)
}

pub fn area(name: &str) -> Option<&'static str> {
    LOCS.iter().find(|l| l.0 == name).map(|l| l.3)
}

pub fn spots() -> Vec<Spot> {
    LOCS.iter().map(|l| Spot { name: l.0.to_string(), region: l.1.to_string(), rule: l.2.to_string() }).collect()
}

fn grotto() -> Lj {
    Lj::Obj(vec![
        ("region_name".to_string(), Lj::Str(GROTTO.to_string())),
        ("scene".to_string(), Lj::Str(GROTTO.to_string())),
        ("exits".to_string(), Lj::Obj(vec![(FIELD.to_string(), Lj::Str("True".to_string()))])),
    ])
}

fn add_region(files: &mut [Lj]) -> Res<()> {
    let mut n: usize = 0;
    for f in files.iter_mut() {
        let Lj::Arr(regions) = f else {
            continue;
        };
        if regions.iter().any(|r| matches!(r, Lj::Obj(fields) if named(fields, GROTTO))) {
            return Err(E::Msg(format!("menu scrubs: {GROTTO} is already a region")));
        }
        if regions.iter().any(|r| matches!(r, Lj::Obj(fields) if named(fields, NEIGHBOUR))) {
            regions.push(grotto());
            n += 1;
        }
    }
    match n {
        1 => Ok(()),
        _ => Err(E::Msg(format!("menu scrubs: found {n} files with {NEIGHBOUR} instead of one"))),
    }
}

fn add_exit(files: &mut [Lj]) -> Res<()> {
    let mut n: usize = 0;
    for f in files.iter_mut() {
        let Lj::Arr(regions) = f else {
            continue;
        };
        for reg in regions.iter_mut() {
            let Lj::Obj(fields) = reg else {
                continue;
            };
            if !named(fields, FIELD) {
                continue;
            }
            let Some((_, Lj::Obj(exits))) = fields.iter_mut().find(|(k, _)| k == "exits") else {
                return Err(E::Msg(format!("menu scrubs: {FIELD} has no exits")));
            };
            exits.push((GROTTO.to_string(), Lj::Str(HOLE.to_string())));
            n += 1;
        }
    }
    match n {
        1 => Ok(()),
        _ => Err(E::Msg(format!("menu scrubs: found {n} regions named {FIELD} instead of one"))),
    }
}

pub fn apply(files: &mut [Lj]) -> Res<usize> {
    add_region(files)?;
    add_exit(files)?;
    apply_with(files, &spots())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet as BS;

    use super::*;
    use crate::flow_locations::Loc;
    use crate::logic_items::ItemId;
    use crate::rules::{eval, Age, Ctx};
    use crate::search::{explore, Search};
    use crate::settings::{Settings, Value};
    use crate::slice::data::Data;
    use crate::slice::fill::vanilla_place;
    use crate::slice::logic::{spec, world, world_from, world_with};
    use crate::slice::support::plan;
    use crate::world::{Placement, Spec, World};

    const NEW: [(&str, &str); 8] = [
        ("Dodongos Cavern Business Scrub", "Dodongos Cavern Torch Room"),
        ("Bottom of the Well Business Scrub", "Bottom of the Well Left Side"),
        ("Shadow Temple Business Scrub", "Shadow Temple Huge Pit"),
        ("HF Grotto South of LLR Wall Business Scrub Seeds", GROTTO),
        ("HF Grotto South of LLR Wall Business Scrub Nuts", GROTTO),
        ("HF Grotto South of LLR Wall Business Scrub Bombs", GROTTO),
        ("LW Theater Business Scrub Potion", "LW Beyond Mido"),
        ("LW Theater Business Scrub Bug", "LW Beyond Mido"),
    ];

    fn on() -> [(&'static str, &'static str); 1] {
        [(KEY, ON)]
    }

    fn with(rewards: &str, b: bool) -> Settings {
        let mut s: Settings = Settings::default();
        s.set("shuffle_rewards", Value::s(rewards)).unwrap();
        s.set(crate::scrubs_b::SETTING, Value::Bool(b)).unwrap();
        s
    }

    fn rule(w: &World, name: &str, age: Age, have: &[&str]) -> bool {
        let mut cnt: Vec<u32> = vec![0; w.items.names.len()];
        for h in have {
            cnt[w.item(h).unwrap()] += 1;
        }
        let l: &crate::world::Loc = &w.locs[w.loc(name).unwrap()];
        let c: Ctx = Ctx { cnt: &cnt, age: Some(age), tod: 0, region: l.region, q: None };
        l.rule.always || (!l.rule.never && eval(&l.rule.node, &c))
    }

    fn hole(w: &World, age: Age, have: &[&str]) -> bool {
        let (f, g): (usize, usize) = (w.region(FIELD).unwrap(), w.region(GROTTO).unwrap());
        let x: &crate::world::Exit = w.exits.iter().find(|x| x.from == f && x.to == g).unwrap();
        let mut cnt: Vec<u32> = vec![0; w.items.names.len()];
        for h in have {
            cnt[w.item(h).unwrap()] += 1;
        }
        let c: Ctx = Ctx { cnt: &cnt, age: Some(age), tod: 0, region: f, q: None };
        x.rule.always || (!x.rule.never && eval(&x.rule.node, &c))
    }

    fn field_exits(w: &World) -> BS<String> {
        let f: usize = w.region(FIELD).unwrap();
        w.exits.iter().filter(|x| x.from == f).map(|x| w.regions[x.to].name.clone()).collect()
    }

    fn every(w: &World, skip: &[&str]) -> Vec<ItemId> {
        let mut out: Vec<ItemId> = Vec::new();
        for (i, n) in w.items.names.iter().enumerate() {
            if w.items.adv[i] && !skip.contains(&n.as_str()) {
                out.extend([i; 3]);
            }
        }
        out
    }

    fn bare(w: &World, d: &Data) -> Placement {
        let mut p: Placement = vanilla_place(w, d).unwrap();
        for l in &w.real {
            p.item[*l] = None;
        }
        p
    }

    fn keyed(over: &[(&str, bool)]) -> (Data, World) {
        let d: Data = Data::load().unwrap();
        let mut sp: Spec = spec(&d, &on()).unwrap();
        for (k, v) in over {
            sp.settings.set_bool(k, *v);
        }
        let w: World = world_from(sp).unwrap();
        (d, w)
    }

    #[test]
    fn the_key_is_in_the_logic_only_with_supported_rewards_and_the_setting() {
        assert!(!plan(&Settings::default()).unwrap().logic().contains(&(KEY, ON)));
        assert!(plan(&with("supported", true)).unwrap().logic().contains(&(KEY, ON)));
        assert!(!plan(&with("off", true)).unwrap().logic().contains(&(KEY, ON)));
        assert!(!plan(&with("supported", false)).unwrap().logic().contains(&(KEY, ON)));
        assert!(wanted(&on()));
        assert!(!wanted(&[]));
        assert!(!wanted(&[(KEY, "off")]));
    }

    #[test]
    fn without_the_key_the_world_has_no_new_scrub_and_no_new_grotto() {
        let d: Data = Data::load().unwrap();
        let a: World = world(&d).unwrap();
        let b: World = world_with(&d, &[]).unwrap();
        for w in [&a, &b] {
            for (n, _) in NEW {
                assert!(w.loc(n).is_none(), "{n}");
            }
            assert!(w.region(GROTTO).is_none());
            assert!(!field_exits(w).contains(GROTTO));
        }
        let want: BS<String> = [
            "LW Bridge",
            "Lake Hylia",
            "Gerudo Valley",
            "Market Entrance",
            "Kakariko Village",
            "ZR Front",
            "Lon Lon Ranch",
            "HF Southeast Grotto",
            "HF Open Grotto",
            "HF Inside Fence Grotto",
            "HF Cow Grotto",
            "HF Near Market Grotto",
            "HF Fairy Grotto",
            "HF South Gossip Stone Grotto",
            "HF Grotto South of LLR Tower",
            "HF Grotto Near Zora River",
            "HF Storms Grotto Near Moat",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        for w in [&a, &b] {
            assert_eq!(field_exits(w), want);
            assert_eq!(w.exits.iter().filter(|x| x.from == w.region(FIELD).unwrap()).count(), want.len());
        }
    }

    #[test]
    fn with_the_key_the_eight_scrubs_sit_in_their_regions_and_the_field_gains_one_exit() {
        let d: Data = Data::load().unwrap();
        let off: World = world(&d).unwrap();
        let w: World = world_with(&d, &on()).unwrap();
        for (n, r) in NEW {
            let l: usize = w.loc(n).unwrap_or_else(|| panic!("{n} is not a location"));
            assert_eq!(w.regions[w.locs[l].region].name, r, "{n}");
            assert!(w.real.contains(&l), "{n}");
        }
        let g: usize = w.region(GROTTO).unwrap();
        let f: usize = w.region(FIELD).unwrap();
        assert!(w.exits.iter().any(|x| x.from == g && x.to == f && x.rule.always));
        let mut want: BS<String> = field_exits(&off);
        want.insert(GROTTO.to_string());
        assert_eq!(field_exits(&w), want);
        assert_eq!(w.exits.iter().filter(|x| x.from == f).count(), off.exits.iter().filter(|x| x.from == off.region(FIELD).unwrap()).count() + 1);
    }

    #[test]
    fn the_flow_data_holds_ten_ready_menu_scrubs_with_the_eight_new_ones_last() {
        let d: Data = Data::load().unwrap();
        let b: Vec<&Loc> = d.flow.locs.iter().filter(|l| crate::scrubs_b::is_b(l)).collect();
        assert_eq!(b.len(), 10);
        for l in &b {
            assert!(crate::scrubs_b::ok(&d, l), "{}", l.name);
        }
        let tail: BS<&str> = d.flow.locs[d.flow.locs.len() - 8..].iter().map(|l| l.name.as_str()).collect();
        let want: BS<&str> = NEW.iter().map(|(n, _)| *n).collect();
        assert_eq!(tail, want);
        for (n, _) in NEW {
            let v: &str = if n.ends_with("Seeds") { "Deku Seeds (30)" } else { "Deku Nuts (5)" };
            assert_eq!(d.vanilla_of(n), Some(v), "{n}");
        }
    }

    #[test]
    fn the_area_names_only_the_eight_new_scrubs() {
        for (n, _) in NEW {
            assert!(area(n).is_some(), "{n}");
        }
        for n in ["LW Deku Scrub Grotto Rear", "Jabu Jabus Belly Deku Scrub", "Shadow Temple Map Chest", "HF Cow Grotto Cow", "LW Deku Scrub Near Bridge", "Nowhere"] {
            assert!(area(n).is_none(), "{n}");
        }
    }

    #[test]
    fn the_world_with_the_key_builds_and_wins() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &on()).unwrap();
        for (n, _) in NEW {
            assert!(w.loc(n).is_some(), "{n}");
        }
        let s: Search = explore(&w, &vanilla_place(&w, &d).unwrap(), &every(&w, &[]));
        assert!(s.won());
        for (n, _) in NEW {
            assert!(s.loc_access(w.loc(n).unwrap()), "{n} is not reached with every item");
        }
    }

    #[test]
    fn the_rule_check_reads_an_existing_scrub_the_same_way() {
        let (_, w): (Data, World) = keyed(&[]);
        let n: &str = "LW Deku Scrub Near Bridge";
        assert!(!rule(&w, n, Age::Child, &[]));
        assert!(!rule(&w, n, Age::Child, &["Stone of Agony"]));
        assert!(rule(&w, n, Age::Child, &["Slingshot"]));
        assert!(rule(&w, n, Age::Adult, &[]));
    }

    #[test]
    fn the_dodongos_cavern_scrub_wants_a_blast_a_smash_or_strength() {
        let (_, w): (Data, World) = keyed(&[]);
        let n: &str = NEW[0].0;
        for a in [Age::Child, Age::Adult] {
            assert!(!rule(&w, n, a, &[]));
            assert!(!rule(&w, n, a, &["Slingshot", "Stone of Agony"]));
            assert!(rule(&w, n, a, &["Bomb Bag"]));
            assert!(rule(&w, n, a, &["Progressive Strength Upgrade"]));
        }
        assert!(rule(&w, n, Age::Adult, &["Megaton Hammer"]));
    }

    #[test]
    fn the_bottom_of_the_well_scrub_wants_a_way_to_stun_it() {
        let (_, w): (Data, World) = keyed(&[]);
        let n: &str = NEW[1].0;
        assert!(!rule(&w, n, Age::Child, &[]));
        assert!(!rule(&w, n, Age::Child, &["Stone of Agony"]));
        assert!(rule(&w, n, Age::Child, &["Slingshot"]));
        assert!(rule(&w, n, Age::Child, &["Kokiri Sword"]));
        assert!(rule(&w, n, Age::Adult, &[]));
    }

    #[test]
    fn the_shadow_temple_scrub_wants_the_lens_with_magic_or_the_trick() {
        let (d, w): (Data, World) = keyed(&[]);
        let n: &str = NEW[2].0;
        for a in [Age::Child, Age::Adult] {
            assert!(!rule(&w, n, a, &[]));
            assert!(!rule(&w, n, a, &["Lens of Truth"]));
            assert!(!rule(&w, n, a, &["Magic Meter"]));
            assert!(rule(&w, n, a, &["Lens of Truth", "Magic Meter"]));
        }
        let (_, t): (Data, World) = keyed(&[("logic_lens_shadow_platform", true)]);
        assert!(rule(&t, n, Age::Adult, &[]));
        let s: Search = explore(&w, &bare(&w, &d), &every(&w, &["Lens of Truth"]));
        assert!(!s.loc_access(w.loc(n).unwrap()));
        let s: Search = explore(&w, &vanilla_place(&w, &d).unwrap(), &every(&w, &[]));
        assert!(s.loc_access(w.loc(n).unwrap()));
    }

    #[test]
    fn the_field_grotto_scrubs_want_a_child_with_a_stun_behind_a_bombed_hole() {
        let (d, w): (Data, World) = keyed(&[("logic_grottos_without_agony", false)]);
        for (n, _) in &NEW[3..6] {
            assert!(!rule(&w, n, Age::Child, &[]), "{n}");
            assert!(rule(&w, n, Age::Child, &["Slingshot"]), "{n}");
        }
        assert!(hole(&w, Age::Child, &["Bomb Bag", "Stone of Agony"]));
        assert!(!hole(&w, Age::Child, &["Bomb Bag"]));
        assert!(!hole(&w, Age::Child, &["Stone of Agony"]));
        assert!(!hole(&w, Age::Adult, &["Bomb Bag", "Stone of Agony"]));
        let (_, t): (Data, World) = keyed(&[("logic_grottos_without_agony", true)]);
        assert!(hole(&t, Age::Child, &["Bomb Bag"]));
        assert!(!hole(&t, Age::Adult, &["Bomb Bag"]));
        let g: usize = w.region(GROTTO).unwrap();
        let all: Search = explore(&w, &bare(&w, &d), &every(&w, &[]));
        assert!(all.region_reached(g, Some(Age::Child)));
        assert!(!all.region_reached(g, Some(Age::Adult)));
        for (n, _) in &NEW[3..6] {
            assert!(all.loc_access(w.loc(n).unwrap()), "{n}");
        }
        let mute: Search = explore(&w, &bare(&w, &d), &every(&w, &["Stone of Agony"]));
        assert!(!mute.region_reached(g, None));
        for (n, _) in &NEW[3..6] {
            assert!(!mute.loc_access(w.loc(n).unwrap()), "{n}");
        }
    }

    #[test]
    fn the_theater_scrubs_want_a_child_with_a_stun() {
        let (_, w): (Data, World) = keyed(&[]);
        for (n, _) in &NEW[6..8] {
            assert!(!rule(&w, n, Age::Child, &[]), "{n}");
            assert!(rule(&w, n, Age::Child, &["Slingshot"]), "{n}");
            assert!(rule(&w, n, Age::Child, &["Kokiri Sword"]), "{n}");
            assert!(!rule(&w, n, Age::Adult, &[]), "{n}");
            assert!(!rule(&w, n, Age::Adult, &["Slingshot", "Kokiri Sword", "Bomb Bag", "Megaton Hammer"]), "{n}");
        }
    }
}
