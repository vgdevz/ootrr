use std::collections::BTreeMap as Tree;

use crate::enemy_rando::data::{self as ed, Dies, Kind};
use crate::error::{Error as E, Res};
use crate::json::Json;

pub const PREFIX: &str = "can_kill_";
pub const SHIELD: &str = "((is_child and Deku_Shield) or Hylian_Shield or (is_adult and Mirror_Shield))";

type Pick = fn(&Dies) -> Option<bool>;

pub const WEAPONS: &[(&str, Pick, &str)] = &[
    ("sword", |d: &Dies| d.sword, "has_sword"),
    ("bomb", |d: &Dies| d.bomb, "Bombs"),
    ("boomerang", |d: &Dies| d.boomerang, "can_use(Boomerang)"),
    ("stick", |d: &Dies| d.stick, "can_use(Sticks)"),
    ("slingshot", |d: &Dies| d.slingshot, "can_use(Slingshot)"),
    ("hammer", |d: &Dies| d.hammer, "can_use(Megaton_Hammer)"),
    ("dins_fire", |d: &Dies| d.dins_fire, "can_use(Dins_Fire)"),
    ("hookshot", |d: &Dies| d.hookshot, "can_use(Hookshot)"),
    ("shield", |d: &Dies| d.shield, SHIELD),
    ("bow", |d: &Dies| d.bow, "can_use(Bow)"),
    ("fire_arrows", |d: &Dies| d.fire_arrows, "can_use(Fire_Arrows)"),
];

pub fn families(d: &ed::Data) -> Res<Tree<String, Vec<&Kind>>> {
    let mut out: Tree<String, Vec<&Kind>> = Tree::new();
    for k in d.kinds.values() {
        let Some(f) = k.can_kill.as_ref() else {
            continue;
        };
        if !f.starts_with(PREFIX) {
            return Err(E::Msg(format!("kill helpers: {}: can_kill {f} does not start with {PREFIX}", k.id)));
        }
        out.entry(f.clone()).or_default().push(k);
    }
    for ks in out.values_mut() {
        if ks.iter().any(|k| k.can_be_hand_placed) {
            ks.retain(|k| k.can_be_hand_placed);
        }
    }
    Ok(out)
}

pub fn rule(family: &str, kinds: &[&Kind]) -> Res<String> {
    let soul: Option<&String> = kinds.first().and_then(|k| k.soul.as_ref());
    if let Some(k) = kinds.iter().find(|k| k.soul.as_ref() != soul) {
        return Err(E::Msg(format!("kill helpers: {family}: {} has soul {:?}, the family has {soul:?}", k.id, k.soul)));
    }
    let mut ways: Vec<String> = WEAPONS.iter().filter(|w| kinds.iter().all(|k| w.1(&k.dies_by) == Some(true))).map(|w| w.2.to_string()).collect();
    ways.extend(pair_terms(kinds));
    if ways.is_empty() {
        return Ok("False".to_string());
    }
    let any: String = ways.join(" or ");
    Ok(match soul {
        Some(s) => format!("has_soul({s}) and ({any})"),
        None => any,
    })
}

fn index(w: &str) -> Option<usize> {
    WEAPONS.iter().position(|x| x.0 == w)
}

fn alone(k: &Kind, i: usize) -> bool {
    WEAPONS[i].1(&k.dies_by) == Some(true)
}

fn takes(k: &Kind, p: [usize; 2]) -> bool {
    alone(k, p[0]) || alone(k, p[1]) || k.dies_by_combo.iter().any(|c| [index(c[0]), index(c[1])] == [Some(p[0]), Some(p[1])] || [index(c[0]), index(c[1])] == [Some(p[1]), Some(p[0])])
}

pub fn pairs(kinds: &[&Kind]) -> Vec<[usize; 2]> {
    let mut out: Vec<[usize; 2]> = Vec::new();
    for k in kinds {
        for c in &k.dies_by_combo {
            let (Some(a), Some(b)) = (index(c[0]), index(c[1])) else {
                continue;
            };
            let p: [usize; 2] = [a.min(b), a.max(b)];
            let single: bool = p.iter().any(|i| kinds.iter().all(|x| alone(x, *i)));
            if !single && kinds.iter().all(|x| takes(x, p)) && !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

pub fn pair_terms(kinds: &[&Kind]) -> Vec<String> {
    pairs(kinds).iter().map(|p| format!("({} and {})", WEAPONS[p[0]].2, WEAPONS[p[1]].2)).collect()
}

pub const KEY: &str = "enemy_kill_rules";
pub const ON: &str = "on";
pub const SWORD: &str = "adult_sword or child_only(Kokiri_Sword)";
pub const GROTTOS: [(&str, &str); 2] = [("KF Storms Grotto Chest", "has_shield"), ("GV Octorok Grotto Chest", "can_use(Iron_Boots) and (Progressive_Strength_Upgrade, 2)")];

pub fn wanted(over: &[(&str, &str)]) -> bool {
    over.iter().any(|(k, v)| *k == KEY && *v == ON)
}

pub fn helpers() -> Res<String> {
    let mut j: Json = Json::obj();
    for (f, ks) in families(ed::data()?)? {
        j.put(&f, Json::from(rule(&f, &ks)?.as_str()));
    }
    j.put("has_sword", Json::from(SWORD));
    Ok(j.pretty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic_items::ItemId;
    use crate::rules::{eval, Age, Ctx};
    use crate::slice::data::Data;
    use crate::world::{Spec, World};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Dir {
        Narrower,
        Broader,
        Both,
    }

    fn old_text() -> String {
        let file: crate::logic_json::Json = crate::logic_json::parse(include_str!("../../../../data/logic/LogicHelpers.json")).unwrap();
        let rows: Vec<String> = file.as_obj().unwrap().iter().filter(|(k, _)| k.starts_with(PREFIX)).map(|(k, v)| format!("{k:?}: {:?}", v.as_str().unwrap())).collect();
        format!("{{{}}}", rows.join(", "))
    }

    const ALLOWED: &[(&str, Dir, &str)] = &[
        ("can_kill_baby_dodongo", Dir::Narrower, "only under shuffle_master_sword: upstream lets an adult with the Bow and no sword kill it, and the kind's dies_by_bow is not true"),
        ("can_kill_beamos", Dir::Broader, "the hammer and Din's Fire are in, seen in the remake, 4 Dec 2026"),
        ("can_kill_biri", Dir::Both, "the kind's dies_by_* values in data/enemy_kinds.json (5314c945) move the weapons both ways: the sword, the Boomerang, the Hookshot and the Bow count for either age without a second item beside them. Only the Nuts-with-bombchus way is lost (upstream's other Nuts, Magic_Meter and can_take_damage ways also need a sword, which now counts alone). The Hookshot and the Bow are adult items"),
        ("can_kill_blue_bubble", Dir::Both, "any one weapon the kind's dies_by values name kills it, and sticks are excluded"),
        ("can_kill_deku_baba", Dir::Both, "the three magic-arrow ways are gone (bow unknown); the sword (either age) and the hammer are in on the kind's dies_by values"),
        ("can_kill_dinolfos", Dir::Both, "the Slingshot-with-Nuts way is gone (the slingshot does not kill it); Din's Fire is in, seen in the remake, 4 Dec 2026"),
        ("can_kill_dodongo", Dir::Narrower, "only under shuffle_master_sword: upstream lets an adult with the Bow and no sword kill it, and the kind's dies_by_bow is not true"),
        ("can_kill_flare_dancer", Dir::Narrower, "only bomb-with-sword and hammer-with-sword kill it (dies_by_bomb and dies_by_hammer alone are false), so upstream's Hookshot, bomb-with-Sticks, and hammer-alone ways are gone"),
        ("can_kill_floormaster", Dir::Both, "the bombchus way and, under shuffle_master_sword, an adult's Bow alone are gone. Bombs alone count where upstream wants Bombs and Nuts"),
        ("can_kill_flying_peahat", Dir::Both, "upstream says child only, so an adult now counts with the weapons the kind's dies_by values name. The Bombs way of a child is gone (dies_by_bomb is false)"),
        ("can_kill_freezard", Dir::Both, "the sword counts for a child, and sticks are excluded"),
        ("can_kill_gohma_larva", Dir::Narrower, "only under shuffle_master_sword: upstream lets an adult with the Bow and no sword kill it, and the kind's dies_by_bow is not true"),
        ("can_kill_green_bubble", Dir::Both, "Deku Stick dropped and Din's Fire kills green bubble"),
        ("can_kill_guay", Dir::Narrower, "only under shuffle_master_sword: upstream lets an adult with the Bow and no sword kill it, and the kind's dies_by_bow is not true"),
        ("can_kill_iron_knuckle", Dir::Narrower, "the Sticks-with-Slingshot way of a child is gone"),
        ("can_kill_keese", Dir::Narrower, "the Nuts-with-Bombs way is gone. Under shuffle_master_sword an adult's Bow alone is gone too"),
        ("can_kill_like_like", Dir::Narrower, "only under shuffle_master_sword: upstream lets an adult with the Bow and no sword kill it, and the kind's dies_by_bow is not true"),
        ("can_kill_lizalfos", Dir::Both, "under shuffle_master_sword an adult's Bow alone is gone. Bombs alone count where upstream wants Bombs and Nuts"),
        ("can_kill_octorok", Dir::Broader, "the Mirror Shield, the Hylian Shield for a child, the hammer and the sword (the kind's dies_by_* values in data/enemy_kinds.json (5314c945)) now count. Nothing upstream gave is lost"),
        ("can_kill_peahat", Dir::Both, "upstream says child only so an adult now counts, and sticks are excluded"),
        ("can_kill_redead", Dir::Narrower, "sticks are excluded because Deku Sticks break in one hit"),
        ("can_kill_scrub", Dir::Narrower, "the Nuts-with-Bombs way is gone. Under shuffle_master_sword an adult's Bow alone is gone too"),
        ("can_kill_skulltula", Dir::Narrower, "the Boomerang way of a child (can_child_damage) is gone, and under shuffle_master_sword an adult's Bow alone. The kind's dies_by_boomerang and dies_by_bow are not true"),
        ("can_kill_stalfos", Dir::Broader, "Din's Fire is in, seen in the remake, 4 Dec 2026; nothing upstream gave is lost"),
        ("can_kill_stinger", Dir::Narrower, "only under shuffle_master_sword: upstream lets an adult with the Bow and no sword kill it, and the kind's dies_by_bow is not true"),
        ("can_kill_tailsparan", Dir::Both, "the sword and Boomerang kill it alone, and sticks are excluded"),
        ("can_kill_tektite", Dir::Narrower, "only under shuffle_master_sword: upstream lets an adult with the Bow and no sword kill it, and the kind's dies_by_bow is not true"),
        ("can_kill_torch_slug", Dir::Narrower, "sticks are excluded because Deku Sticks break in one hit"),
        ("can_kill_wallmaster", Dir::Narrower, "the Stick and Slingshot ways of a child (can_child_damage expanded) are gone (the kind's dies_by_* values in data/enemy_kinds.json (5314c945): dies_by_stick and dies_by_slingshot are not true), and under shuffle_master_sword an adult's Bow alone"),
        ("can_kill_withered_deku_baba", Dir::Broader, "the hammer is in on a sighting: an adult with no sword counts with it under shuffle_master_sword. A child cannot swing it"),
        ("can_kill_wolfos", Dir::Narrower, "only under shuffle_master_sword: upstream lets an adult with the Bow and no sword kill it, and the kind's dies_by_bow is not true"),
    ];

    const NEW: &[(&str, &str, &str)] = &[
        ("can_kill_dark_link", "no upstream helper: Dark Link is placed only by the enemy randomizer", "has_soul(Dark_Link) and (has_sword or can_use(Megaton_Hammer))"),
        ("can_kill_big_octo", "no upstream helper: Big Octo is placed only by the enemy randomizer", "has_soul(Octorok) and ((has_sword and can_use(Boomerang)))"),
        ("can_kill_meg", "no upstream helper: Meg is placed only by the enemy randomizer", "has_soul(Poe) and (Bombs or (has_sword and can_use(Boomerang)) or (has_sword and can_use(Slingshot)))"),
        ("can_kill_gerudo_fighter", "no upstream helper: our Gerudo fighter, with the thief she copies, is placed only by the enemy randomizer", "has_soul(Gerudo) and (has_sword or can_use(Megaton_Hammer))"),
        ("can_kill_bari_enemy", "upstream's can_kill_bari is not used by any world file, so the kind gets its own name", "has_soul(Biri) and (has_sword or Bombs or can_use(Boomerang) or can_use(Megaton_Hammer) or can_use(Dins_Fire))"),
        ("can_kill_bubble_red", "no upstream helper: the red Bubble is placed only by the enemy randomizer", "has_soul(Bubble) and (has_sword or Bombs or can_use(Slingshot) or can_use(Megaton_Hammer))"),
        ("can_kill_leever_gate", "no upstream helper: the gate Leever is placed only by the enemy randomizer", "has_soul(Leever) and (Bombs or can_use(Megaton_Hammer) or can_use(Dins_Fire))"),
        ("can_kill_moblin", "no upstream helper: the Moblin and the club Moblin are placed only by the enemy randomizer", "has_soul(Moblin) and (has_sword or Bombs or can_use(Boomerang) or can_use(Slingshot) or can_use(Megaton_Hammer) or can_use(Dins_Fire))"),
        ("can_kill_poe", "no upstream helper: the Poe is placed only by the enemy randomizer", "has_soul(Poe) and (has_sword or Bombs or can_use(Boomerang) or can_use(Megaton_Hammer))"),
        ("can_kill_shabom", "no upstream helper: the Shabom, with its always-respawning copy, is placed only by the enemy randomizer", "has_soul(Shabom) and (has_sword or can_use(Megaton_Hammer))"),
        ("can_kill_shell_blade", "no upstream helper: the Shell Blade is placed only by the enemy randomizer", "has_soul(Shell_Blade) and (has_sword or can_use(Megaton_Hammer))"),
        ("can_kill_skullwalltula", "no upstream helper: the Skullwalltula is placed only by the enemy randomizer", "has_soul(Skulltula) and (has_sword or Bombs or can_use(Megaton_Hammer) or can_use(Hookshot))"),
        ("can_kill_spike", "no upstream helper: the Spike is placed only by the enemy randomizer", "has_soul(Spike) and (has_sword or can_use(Megaton_Hammer))"),
        ("can_kill_stalchild", "no upstream helper: anytime Stalchild copies are placed only by the enemy randomizer", "has_soul(Stalchild) and (has_sword or Bombs or can_use(Slingshot) or can_use(Megaton_Hammer) or can_use(Dins_Fire) or can_use(Bow))"),
        ("can_kill_anubis", "no upstream helper: custom Anubis copy is placed only by the enemy randomizer", "has_soul(Anubis) and (can_use(Dins_Fire) or can_use(Fire_Arrows))"),
        ("can_kill_dead_hand", "no upstream helper: Dead Hand is placed only by the enemy randomizer", "has_soul(Dead_Hand) and (has_sword or can_use(Megaton_Hammer))"),
        ("can_kill_skull_kid", "no upstream helper: custom Skull Kid copy is placed only by the enemy randomizer", "has_soul(Skull_Kid) and (has_sword or can_use(Megaton_Hammer))"),
        ("can_kill_white_bubble", "no upstream helper: custom White Bubble copy is placed only by the enemy randomizer", "has_soul(Bubble) and (has_sword or can_use(Megaton_Hammer) or can_use(Dins_Fire))"),
        ("can_kill_poe_sister", "no upstream helper: custom Poe Sister copies are placed only by the enemy randomizer", "has_soul(Poe) and (has_sword or can_use(Megaton_Hammer))"),
        ("can_kill_poe_fire", "no upstream helper: custom Hyrule Poe copy is placed only by the enemy randomizer", "has_soul(Poe) and (can_use(Boomerang) or can_use(Slingshot) or can_use(Bow))"),
    ];

    fn new(f: &str) -> bool {
        NEW.iter().any(|n| n.0 == f)
    }

    const WORDS: &[(&str, &[&str])] = &[
        ("Kokiri_Sword", &["Kokiri Sword"]),
        ("has_sword", &["Kokiri Sword", "Master Sword", "Biggoron Sword"]),
        ("adult_sword", &["Master Sword", "Biggoron Sword"]),
        ("adult_sword_or_bow", &["Bow"]),
        ("adult_attack", &["Master Sword", "Biggoron Sword", "Megaton Hammer", "Bomb Bag", "Bow", "Dins Fire", "Magic Meter"]),
        ("Bombs", &["Bomb Bag"]),
        ("has_bombchus", &["Bombchu Bag", "Bombchu Drop"]),
        ("Nuts", &["Deku Nut Drop"]),
        ("Sticks", &["Deku Stick Drop"]),
        ("Slingshot", &["Slingshot"]),
        ("Boomerang", &["Boomerang"]),
        ("Megaton_Hammer", &["Megaton Hammer"]),
        ("Dins_Fire", &["Dins Fire", "Magic Meter"]),
        ("Magic_Meter", &["Magic Meter"]),
        ("can_take_damage", &["Nayrus Love"]),
        ("Bow", &["Bow"]),
        ("Hookshot", &["Progressive Hookshot"]),
        ("Deku_Shield", &["Deku Shield"]),
        ("Hylian_Shield", &["Hylian Shield"]),
        ("Mirror_Shield", &["Mirror Shield"]),
        ("Fire_Arrows", &["Fire Arrows", "Bow", "Magic Meter"]),
        ("Ice_Arrows", &["Ice Arrows", "Bow", "Magic Meter"]),
        ("Light_Arrows", &["Light Arrows", "Bow", "Magic Meter"]),
        ("can_child_damage", &["Slingshot", "Boomerang", "Deku Stick Drop", "Kokiri Sword", "Bomb Bag", "Dins Fire", "Magic Meter", "Megaton Hammer"]),
        ("can_child_attack", &["Slingshot", "Boomerang", "Deku Stick Drop", "Kokiri Sword", "Bomb Bag", "Dins Fire", "Magic Meter", "Megaton Hammer"]),
    ];

    fn world(shuffle: bool, ohko: bool) -> World {
        let d: Data = Data::load().unwrap();
        let mut over: Vec<(&str, &str)> = vec![(KEY, ON)];
        if ohko {
            over.push(("damage_multiplier", "ohko"));
        }
        let mut s: Spec = crate::slice::logic::spec(&d, &over).unwrap();
        s.settings.set_bool("shuffle_master_sword", shuffle);
        s.add_helpers(&old_text().replace("\"can_kill_", "\"old_can_kill_")).unwrap();
        let mut rows: Vec<String> = Vec::new();
        for (f, _) in families(ed::data().unwrap()).unwrap().into_iter().filter(|x| !new(&x.0)) {
            rows.push(format!("\"new {f}\": \"{f}\", \"old {f}\": \"old_{f}\""));
        }
        s.add_regions(&format!("[{{\"region_name\": \"Kill Table\", \"locations\": {{{}}}}}]", rows.join(", "))).unwrap();
        crate::slice::logic::world_from(s).unwrap()
    }

    fn says(w: &World, name: &str, cnt: &[u32], age: Age) -> bool {
        let l: &crate::world::Loc = &w.locs[w.loc(name).unwrap()];
        let c: Ctx = Ctx { cnt, age: Some(age), tod: 0, region: l.region, q: None };
        l.rule.always || (!l.rule.never && eval(&l.rule.node, &c))
    }

    fn universe(old: &str, new: &str) -> Vec<&'static str> {
        let mut out: Vec<&'static str> = Vec::new();
        for (word, items) in WORDS {
            if old.contains(word) || new.contains(word) {
                for i in *items {
                    if !out.contains(i) {
                        out.push(i);
                    }
                }
            }
        }
        out
    }

    #[test]
    fn every_generated_can_kill_helper_matches_the_old_text_except_where_the_allow_list_says_why() {
        let old: crate::logic_json::Json = crate::logic_json::parse(&old_text()).unwrap();
        let d: &ed::Data = ed::data().unwrap();
        let fams: Tree<String, Vec<&Kind>> = families(d).unwrap();
        assert_eq!(fams.len(), 52);
        assert!(ALLOWED.iter().all(|a| fams.contains_key(a.0) && !a.2.is_empty() && !new(a.0)));
        assert!(ALLOWED.iter().all(|a| a.0.starts_with(PREFIX)) && ALLOWED.len() < fams.len());
        for (f, why, text) in NEW {
            assert!(fams.contains_key(*f) && old.get(f).is_none() && !why.is_empty(), "{f}");
            assert_eq!(rule(f, &fams[*f]).unwrap(), *text, "{f}");
        }
        let mut checked: usize = 0;
        let mut tally: Tree<String, (usize, usize, String, String)> = Tree::new();
        for (shuffle, ohko) in [(false, false), (true, false), (false, true), (true, true)] {
            let w: World = world(shuffle, ohko);
            for (f, ks) in fams.iter().filter(|x| !new(x.0)) {
                let old_text: &str = old.get(f).and_then(|x| x.as_str()).unwrap();
                let new_text: String = rule(f, ks).unwrap();
                if ohko && !old_text.contains("can_take_damage") && !new_text.contains("can_take_damage") {
                    continue;
                }
                let items: Vec<&str> = universe(old_text, &new_text);
                assert!(items.len() <= 16, "{f}: {items:?}");
                let ids: Vec<ItemId> = items.iter().map(|n| w.item(n).unwrap_or_else(|| panic!("{n}"))).collect();
                let (new_name, old_name): (String, String) = (format!("new {f}"), format!("old {f}"));
                let t: &mut (usize, usize, String, String) = tally.entry(f.clone()).or_default();
                for age in [Age::Child, Age::Adult] {
                    for m in 0u32..(1u32 << items.len()) {
                        let mut cnt: Vec<u32> = vec![0; w.items.names.len()];
                        for (b, id) in ids.iter().enumerate() {
                            cnt[*id] = (m >> b) & 1;
                        }
                        let (o, n): (bool, bool) = (says(&w, &old_name, &cnt, age), says(&w, &new_name, &cnt, age));
                        checked += 1;
                        let have: Vec<&&str> = items.iter().enumerate().filter(|(b, _)| (m >> b) & 1 == 1).map(|x| x.1).collect();
                        if o && !n {
                            t.0 += 1;
                            if t.2.is_empty() {
                                t.2 = format!("{} shuffle {shuffle} ohko {ohko} {have:?}", age.name());
                            }
                        }
                        if n && !o {
                            t.1 += 1;
                            if t.3.is_empty() {
                                t.3 = format!("{} shuffle {shuffle} ohko {ohko} {have:?}", age.name());
                            }
                        }
                    }
                }
            }
        }
        let mut problems: Vec<String> = Vec::new();
        let mut differing: usize = 0;
        for (f, (narrow, broad, ex_n, ex_b)) in &tally {
            let dir: Option<Dir> = ALLOWED.iter().find(|a| a.0 == f).map(|a| a.1);
            let seen: Option<Dir> = match (*narrow > 0, *broad > 0) {
                (false, false) => None,
                (true, false) => Some(Dir::Narrower),
                (false, true) => Some(Dir::Broader),
                (true, true) => Some(Dir::Both),
            };
            println!("{f}: {seen:?} (narrower in {narrow} states, broader in {broad}); first narrower: {ex_n}; first broader: {ex_b}");
            differing += usize::from(seen.is_some());
            if dir != seen {
                problems.push(format!("{f}: the allow-list says {dir:?}, the truth table says {seen:?}; narrower {ex_n}; broader {ex_b}"));
            }
        }
        println!("{checked} states compared, {differing} of {} helpers differ", fams.len());
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[test]
    fn a_helper_is_generated_from_the_weapons_every_kind_of_its_family_takes() {
        let d: &ed::Data = ed::data().unwrap();
        let fams: Tree<String, Vec<&Kind>> = families(d).unwrap();
        assert_eq!(rule("can_kill_beamos", &fams["can_kill_beamos"]).unwrap(), "has_soul(Beamos) and (Bombs or can_use(Megaton_Hammer) or can_use(Dins_Fire))");
        assert_eq!(rule("can_kill_wolfos", &fams["can_kill_wolfos"]).unwrap(), "has_soul(Wolfos) and (has_sword or can_use(Slingshot) or can_use(Megaton_Hammer) or can_use(Dins_Fire))");
        assert_eq!(rule("can_kill_octorok", &fams["can_kill_octorok"]).unwrap(), format!("has_soul(Octorok) and (can_use(Boomerang) or can_use(Slingshot) or can_use(Hookshot) or {SHIELD} or can_use(Bow))"));
        assert_eq!(rule("can_kill_flare_dancer", &fams["can_kill_flare_dancer"]).unwrap(), "has_soul(Flare_Dancer) and ((has_sword and Bombs) or (has_sword and can_use(Megaton_Hammer)))");
        assert!(!rule("can_kill_wolfos", &fams["can_kill_wolfos"]).unwrap().contains("can_take_damage"));
        assert_eq!(fams["can_kill_octorok"].iter().map(|k| k.dies_by.sword).collect::<Vec<Option<bool>>>(), vec![Some(false)]);
        for (f, ks) in &fams {
            let text: String = pair_terms(ks).iter().fold(rule(f, ks).unwrap(), |t, p| t.replace(p.as_str(), ""));
            for (name, pick, term) in WEAPONS {
                let all: bool = ks.iter().all(|k| pick(&k.dies_by) == Some(true));
                assert_eq!(text.contains(term), all, "{f}: {name}");
            }
        }
        let j: crate::json::Json = crate::json::parse(&helpers().unwrap()).unwrap();
        assert_eq!(j.as_obj().unwrap().len(), fams.len() + 1);
    }

    fn pair_world() -> World {
        let d: Data = Data::load().unwrap();
        let mut s: Spec = crate::slice::logic::spec(&d, &[(KEY, ON)]).unwrap();
        s.add_regions("[{\"region_name\": \"Kill Table\", \"locations\": {\"new can_kill_big_octo\": \"can_kill_big_octo\", \"new can_kill_meg\": \"can_kill_meg\"}}]").unwrap();
        crate::slice::logic::world_from(s).unwrap()
    }

    fn with(w: &World, items: &[&str]) -> Vec<u32> {
        let mut cnt: Vec<u32> = vec![0; w.items.names.len()];
        for n in items {
            cnt[w.item(n).unwrap_or_else(|| panic!("{n}"))] = 1;
        }
        cnt
    }

    #[test]
    fn big_octos_helper_needs_both_the_boomerang_and_a_sword_and_neither_alone_passes() {
        let fams: Tree<String, Vec<&Kind>> = families(ed::data().unwrap()).unwrap();
        assert_eq!(pairs(&fams["can_kill_big_octo"]), vec![[0, 2]]);
        let w: World = pair_world();
        let octo = |items: &[&str], age: Age| -> bool { says(&w, "new can_kill_big_octo", &with(&w, items), age) };
        assert!(octo(&["Kokiri Sword", "Boomerang"], Age::Child));
        assert!(!octo(&["Kokiri Sword"], Age::Child) && !octo(&["Boomerang"], Age::Child) && !octo(&[], Age::Child));
        assert!(octo(&["Kokiri Sword", "Boomerang", "Megaton Hammer", "Bow", "Progressive Hookshot", "Bomb Bag", "Slingshot", "Deku Stick Drop", "Deku Shield"], Age::Child));
        assert!(!octo(&["Megaton Hammer", "Bow", "Progressive Hookshot"], Age::Adult) && !octo(&["Kokiri Sword", "Bomb Bag", "Slingshot", "Deku Stick Drop", "Deku Shield"], Age::Child));
        let meg = |items: &[&str], age: Age| -> bool { says(&w, "new can_kill_meg", &with(&w, items), age) };
        assert!(meg(&["Kokiri Sword", "Slingshot"], Age::Child) && meg(&["Kokiri Sword", "Boomerang"], Age::Child) && meg(&["Bomb Bag"], Age::Child));
        assert!(!meg(&["Kokiri Sword"], Age::Child) && !meg(&["Slingshot", "Boomerang"], Age::Child) && !meg(&["Megaton Hammer"], Age::Adult));
    }

    #[test]
    fn a_pair_joins_a_family_helper_only_when_every_kind_of_the_family_takes_it_and_never_beside_its_own_single() {
        let d: &ed::Data = ed::data().unwrap();
        let octo: &Kind = d.kind("Enemy_MiddleBoss_BigOcto").unwrap();
        let wolfos: &Kind = d.kind("Enemy_Wolfos").unwrap();
        let meg: &Kind = d.kind("Enemy_MiddleBoss_Poe_Meg").unwrap();
        let pair: Vec<String> = vec!["(has_sword and can_use(Boomerang))".to_string()];
        assert_eq!(pair_terms(&[octo, meg]), pair);
        assert_eq!(pair_terms(&[octo, wolfos]), pair, "a wolfos dies by the sword alone, so the pair kills it too");
        let bare: Kind = Kind { dies_by_combo: Vec::new(), soul: octo.soul.clone(), ..meg.clone() };
        assert!(pair_terms(&[octo, &bare]).is_empty());
        assert_eq!(rule("x", &[octo, &bare]).unwrap(), "False");
        let both: Kind = Kind { dies_by_combo: vec![["sword", "boomerang"]], ..wolfos.clone() };
        assert!(pairs(&[&both]).is_empty(), "a wolfos dies by the sword alone, so the pair adds nothing");
    }

    type LJ = crate::logic_json::Json;

    fn helper_texts(s: &Spec) -> Tree<String, String> {
        let mut out: Tree<String, String> = Tree::new();
        for h in &s.helpers {
            if let LJ::Obj(fields) = h {
                for (k, v) in fields {
                    assert!(out.insert(k.clone(), format!("{v:?}")).is_none(), "{k} is defined twice");
                }
            }
        }
        out
    }

    fn ours(m: Tree<String, String>, file: &Tree<String, String>) -> Tree<String, String> {
        m.into_iter().filter(|(k, _)| file.contains_key(k) || k.starts_with(PREFIX) || k.as_str() == "has_sword").collect()
    }

    fn location_rule(files: &[LJ], name: &str) -> String {
        let mut found: Vec<String> = Vec::new();
        for f in files {
            for r in f.as_arr().into_iter().flatten() {
                if let Some(v) = r.get("locations").and_then(|l| l.get(name)) {
                    found.push(format!("{v:?}"));
                }
            }
        }
        assert_eq!(found.len(), 1, "{name}");
        found.remove(0)
    }

    #[test]
    fn with_the_enemy_randomizer_off_every_helper_and_the_two_grotto_rules_are_the_committed_files_and_with_it_on_the_generated_ones() {
        let d: Data = Data::load().unwrap();
        let file: Tree<String, String> = match crate::logic_json::parse(include_str!("../../../../data/logic/LogicHelpers.json")).unwrap() {
            LJ::Obj(fields) => fields.into_iter().map(|(k, v)| (k, format!("{v:?}"))).collect(),
            _ => panic!("LogicHelpers.json is not an object"),
        };
        let grottos: Vec<LJ> = vec![crate::logic_json::parse(include_str!("../../../../data/logic/World/Overworld/Grottos.json")).unwrap()];
        let off: Spec = crate::slice::logic::spec(&d, &[]).unwrap();
        assert_eq!(ours(helper_texts(&off), &file), file);
        assert!(file.keys().filter(|k| k.starts_with(PREFIX)).count() >= 30);
        assert!(!file.contains_key("has_sword"));
        for (name, _) in GROTTOS {
            assert_eq!(location_rule(&off.regions, name), location_rule(&grottos, name), "{name}");
        }
        // The Octorok grotto chest needs no kill since the catalog edit of 2026-12-14 (Iron Boots and the
        // Silver Gauntlets), so only the scrub grotto names a kill helper.
        assert!(location_rule(&grottos, GROTTOS[0].0).contains("can_kill_scrub") && !location_rule(&grottos, GROTTOS[1].0).contains("can_kill_"));
        let on: Spec = crate::slice::logic::spec(&d, &[(KEY, ON)]).unwrap();
        let made: Tree<String, String> = match crate::logic_json::parse(&helpers().unwrap()).unwrap() {
            LJ::Obj(fields) => fields.into_iter().map(|(k, v)| (k, format!("{v:?}"))).collect(),
            _ => panic!("the generated helpers are not an object"),
        };
        let mut want: Tree<String, String> = file.into_iter().filter(|(k, _)| !k.starts_with(PREFIX)).collect();
        want.extend(made.clone());
        assert_eq!(ours(helper_texts(&on), &want), want);
        assert_eq!(made.len(), families(ed::data().unwrap()).unwrap().len() + 1);
        for (name, rule) in GROTTOS {
            assert_eq!(location_rule(&on.regions, name), format!("{:?}", LJ::Str(rule.to_string())), "{name}");
        }
    }

    #[test]
    fn every_can_kill_name_the_world_files_use_is_a_generated_helper() {
        let fams: Tree<String, Vec<&Kind>> = families(ed::data().unwrap()).unwrap();
        let mut used: Vec<String> = Vec::new();
        for t in crate::slice::world_files::all() {
            let mut rest: &str = t;
            while let Some(i) = rest.find(PREFIX) {
                let tail: &str = &rest[i..];
                let n: usize = tail.find(|c: char| !(c.is_ascii_lowercase() || c == '_')).unwrap_or(tail.len());
                let name: String = tail[..n].to_string();
                if !used.contains(&name) {
                    used.push(name);
                }
                rest = &tail[n..];
            }
        }
        used.sort();
        println!("used by the world files: {used:?}");
        assert!(used.len() >= 4, "{used:?}");
        for u in &used {
            assert!(fams.contains_key(u), "{u} is used in data/logic/World but not generated");
        }
    }
}
