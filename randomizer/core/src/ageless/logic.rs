use crate::ageless::{ALL_IDS, BIGGORON_SWORD, BOW, DEKU_SHIELD, HOOKSHOT, HYLIAN_SHIELD, KOKIRI_SWORD, MASTER_SWORD, STRENGTH};
use crate::logic_json::Json;
use crate::rng::Rng;
use crate::rules::{eval, Age, Ctx};
use crate::slice::data::Data;
use crate::slice::logic::{spec, world_from};
use crate::world::{Spec, World};

fn probe(d: &Data, over: &[(&str, &str)], rules: &[&str]) -> World {
    let mut s: Spec = spec(d, over).unwrap();
    let locs: Vec<(String, Json)> = rules.iter().enumerate().map(|(i, r)| (format!("P{i}"), Json::Str((*r).to_string()))).collect();
    let r: Json = Json::Obj(vec![("region_name".to_string(), Json::Str("Probe".to_string())), ("locations".to_string(), Json::Obj(locs))]);
    s.regions.push(Json::Arr(vec![r]));
    world_from(s).unwrap()
}

fn holds(w: &World, i: usize, age: Age, items: &[&str]) -> bool {
    let mut cnt: Vec<u32> = vec![0; w.items.names.len()];
    for n in items {
        cnt[w.item(n).unwrap()] += 1;
    }
    let l: &crate::world::Loc = &w.locs[w.loc(&format!("P{i}")).unwrap()];
    let c: Ctx = Ctx { cnt: &cnt, age: Some(age), tod: 0, region: l.region, q: None };
    l.rule.always || (!l.rule.never && eval(&l.rule.node, &c))
}

#[test]
fn ageless_helpers_build_and_gate_every_item_individually() {
    let d: Data = Data::load().unwrap();
    let rules: [&str; 17] = [
        "can_use(Bow)",
        "can_use(Fire_Arrows)",
        "can_use(Hookshot)",
        "can_use(Longshot)",
        "can_use(Megaton_Hammer)",
        "can_use(Slingshot)",
        "can_use(Sticks)",
        "can_use(Silver_Gauntlets)",
        "can_use(Boomerang)",
        "has_shield",
        "can_shield",
        "can_finish_boss",
        "can_use(Iron_Boots)",
        "can_use(Hover_Boots)",
        "can_use(Goron_Tunic)",
        "can_use(Zora_Tunic)",
        "can_use(Scarecrow)",
    ];
    let all: Vec<(&str, &str)> = ALL_IDS.iter().map(|&k| (k, "true")).collect();
    let w_all: World = probe(&d, &all, &rules);
    assert!(holds(&w_all, 0, Age::Child, &["Bow"]));
    assert!(holds(&w_all, 1, Age::Child, &["Bow", "Fire Arrows", "Magic Meter"]));
    assert!(holds(&w_all, 2, Age::Child, &["Progressive Hookshot"]));
    assert!(holds(&w_all, 3, Age::Child, &["Progressive Hookshot", "Progressive Hookshot"]));
    assert!(holds(&w_all, 4, Age::Child, &["Megaton Hammer"]));
    assert!(holds(&w_all, 5, Age::Adult, &["Slingshot"]));
    assert!(holds(&w_all, 6, Age::Adult, &["Deku Stick Drop"]));
    assert!(holds(&w_all, 7, Age::Child, &["Progressive Strength Upgrade", "Progressive Strength Upgrade"]));
    assert!(holds(&w_all, 8, Age::Adult, &["Boomerang"]));
    assert!(holds(&w_all, 9, Age::Child, &["Hylian Shield"]));
    assert!(holds(&w_all, 10, Age::Child, &["Hylian Shield"]));
    assert!(holds(&w_all, 9, Age::Adult, &["Deku Shield"]));
    assert!(holds(&w_all, 10, Age::Adult, &["Deku Shield"]));
    assert!(holds(&w_all, 11, Age::Child, &["Time Travel"]));
    assert!(!holds(&w_all, 12, Age::Child, &["Iron Boots"]));
    assert!(holds(&w_all, 12, Age::Adult, &["Iron Boots"]));
    assert!(!holds(&w_all, 13, Age::Child, &["Hover Boots"]));
    assert!(holds(&w_all, 13, Age::Adult, &["Hover Boots"]));
    assert!(!holds(&w_all, 14, Age::Child, &["Goron Tunic"]));
    assert!(holds(&w_all, 14, Age::Adult, &["Goron Tunic"]));
    assert!(!holds(&w_all, 15, Age::Child, &["Zora Tunic"]));
    assert!(holds(&w_all, 15, Age::Adult, &["Zora Tunic"]));
    assert!(!holds(&w_all, 16, Age::Child, &["Progressive Hookshot", "Ocarina", "Scarecrow Song"]));
    assert!(holds(&w_all, 16, Age::Adult, &["Progressive Hookshot", "Ocarina", "Scarecrow Song"]));
    assert!(!holds(&w_all, 11, Age::Child, &["Giants Knife"]));

    let w_hook_only: World = probe(&d, &[(HOOKSHOT, "true")], &rules);
    assert!(holds(&w_hook_only, 2, Age::Child, &["Progressive Hookshot"]));
    assert!(holds(&w_hook_only, 3, Age::Child, &["Progressive Hookshot", "Progressive Hookshot"]));
    assert!(!holds(&w_hook_only, 0, Age::Child, &["Bow"]));
    assert!(!holds(&w_hook_only, 4, Age::Child, &["Megaton Hammer"]));
    assert!(!holds(&w_hook_only, 5, Age::Adult, &["Slingshot"]));
    assert!(!holds(&w_hook_only, 6, Age::Adult, &["Deku Stick Drop"]));
    assert!(!holds(&w_hook_only, 7, Age::Child, &["Progressive Strength Upgrade", "Progressive Strength Upgrade"]));
    assert!(!holds(&w_hook_only, 8, Age::Adult, &["Boomerang"]));
    assert!(!holds(&w_hook_only, 9, Age::Child, &["Hylian Shield"]));
    assert!(!holds(&w_hook_only, 10, Age::Child, &["Hylian Shield"]));
    assert!(!holds(&w_hook_only, 9, Age::Adult, &["Deku Shield"]));

    let w_ms: World = probe(&d, &[(MASTER_SWORD, "true"), (crate::master_sword::SETTING, "true")], &rules);
    assert!(!holds(&w_ms, 11, Age::Child, &["Time Travel"]));
    assert!(holds(&w_ms, 11, Age::Child, &["Master Sword"]));

    let w_bgs: World = probe(&d, &[(BIGGORON_SWORD, "true")], &rules);
    assert!(holds(&w_bgs, 11, Age::Child, &["Biggoron Sword"]));

    let w_ks: World = probe(&d, &[(KOKIRI_SWORD, "true"), (crate::master_sword::SETTING, "true")], &rules);
    assert!(holds(&w_ks, 11, Age::Adult, &["Kokiri Sword"]));

    let w_hylian: World = probe(&d, &[(HYLIAN_SHIELD, "true")], &rules);
    assert!(holds(&w_hylian, 9, Age::Child, &["Hylian Shield"]));
    assert!(holds(&w_hylian, 10, Age::Child, &["Hylian Shield"]));
    assert!(!holds(&w_hylian, 9, Age::Adult, &["Deku Shield"]));

    let w_deku: World = probe(&d, &[(DEKU_SHIELD, "true")], &rules);
    assert!(holds(&w_deku, 9, Age::Adult, &["Deku Shield"]));
    assert!(holds(&w_deku, 10, Age::Adult, &["Deku Shield"]));
    assert!(!holds(&w_deku, 9, Age::Child, &["Hylian Shield"]));

    let w_boss: World = probe(&d, &[(HOOKSHOT, "true"), (BOW, "true")], &[]);
    let pg: &crate::world::Loc = &w_boss.locs[w_boss.loc("Defeat Phantom Ganon from Phantom Ganon Boss Room").unwrap()];
    let mo: &crate::world::Loc = &w_boss.locs[w_boss.loc("Defeat Morpha from Morpha Boss Room").unwrap()];
    let eval_loc = |l: &crate::world::Loc, age: Age, items: &[&str]| -> bool {
        let mut cnt: Vec<u32> = vec![0; w_boss.items.names.len()];
        for n in items {
            cnt[w_boss.item(n).unwrap()] += 1;
        }
        let c: Ctx = Ctx { cnt: &cnt, age: Some(age), tod: 0, region: l.region, q: None };
        l.rule.always || (!l.rule.never && eval(&l.rule.node, &c))
    };
    assert!(!eval_loc(pg, Age::Child, &["Progressive Hookshot"]));
    assert!(eval_loc(pg, Age::Child, &["Progressive Hookshot", "Kokiri Sword"]));
    assert!(!eval_loc(pg, Age::Child, &["Bow"]));
    assert!(eval_loc(pg, Age::Child, &["Bow", "Kokiri Sword"]));
    assert!(!eval_loc(mo, Age::Child, &["Progressive Hookshot"]));
    assert!(eval_loc(mo, Age::Child, &["Progressive Hookshot", "Kokiri Sword"]));
}

#[test]
fn ageless_preserves_enemy_soul_requirements_in_kill_rules() {
    let d: Data = Data::load().unwrap();
    let rules: [&str; 5] = [
        "can_kill_stalfos",
        "can_kill_octorok",
        "can_kill_peahat",
        "can_kill_biri",
        "can_kill_bari",
    ];
    let mut over: Vec<(&str, &str)> = ALL_IDS.iter().map(|&k| (k, "true")).collect();
    over.push((crate::enemy_souls::LOGIC, crate::enemy_souls::Mode::Enemies.logic_val()));
    let w: World = probe(&d, &over, &rules);
    assert!(!holds(&w, 0, Age::Adult, &[]));
    assert!(holds(&w, 0, Age::Adult, &["Stalfos Soul"]));
    assert!(!holds(&w, 1, Age::Adult, &["Bow"]));
    assert!(holds(&w, 1, Age::Adult, &["Bow", "Octorok Soul"]));
    assert!(!holds(&w, 2, Age::Child, &["Slingshot"]));
    assert!(holds(&w, 2, Age::Child, &["Slingshot", "Peahat Soul"]));
    assert!(!holds(&w, 3, Age::Child, &["Bomb Bag"]));
    assert!(holds(&w, 3, Age::Child, &["Bomb Bag", "Biri Soul"]));
    assert!(!holds(&w, 4, Age::Child, &["Bomb Bag"]));
    assert!(holds(&w, 4, Age::Child, &["Bomb Bag", "Biri Soul"]));
}

#[test]
fn ageless_preserves_enemy_randomizer_kill_rules() {
    let d: Data = Data::load().unwrap();
    let rules: [&str; 2] = ["can_kill_stalfos", "can_kill_peahat"];
    let mut over: Vec<(&str, &str)> = ALL_IDS.iter().map(|&k| (k, "true")).collect();
    over.push((crate::enemy_rando::kill_gen::KEY, crate::enemy_rando::kill_gen::ON));
    let w: World = probe(&d, &over, &rules);
    assert!(holds(&w, 0, Age::Child, &["Dins Fire", "Magic Meter"]));
    assert!(holds(&w, 1, Age::Adult, &[]));
}

#[test]
fn enabling_only_ageless_strength_leaves_unrelated_helpers_identical_to_default() {
    let d: Data = Data::load().unwrap();
    let helpers: [&str; 17] = [
        "adult_attack",
        "adult_cut",
        "adult_melee",
        "adult_sword",
        "adult_sword_or_bow",
        "armed_sword",
        "armed_melee",
        "armed_any",
        "can_stun_deku",
        "can_light_sun_switch",
        "first_person_item",
        "has_shield",
        "can_shield",
        "can_kill_stalfos",
        "can_kill_octorok",
        "can_kill_biri",
        "can_kill_peahat",
    ];
    let items: [&str; 17] = [
        "Kokiri Sword",
        "Master Sword",
        "Biggoron Sword",
        "Megaton Hammer",
        "Bomb Bag",
        "Bow",
        "Fire Arrows",
        "Light Arrows",
        "Magic Meter",
        "Dins Fire",
        "Slingshot",
        "Boomerang",
        "Deku Stick Drop",
        "Deku Nut Drop",
        "Deku Shield",
        "Hylian Shield",
        "Mirror Shield",
    ];
    for ms in [false, true] {
        let mut base_over: Vec<(&str, &str)> = Vec::new();
        let mut str_over: Vec<(&str, &str)> = vec![(STRENGTH, "true")];
        if ms {
            base_over.push((crate::master_sword::SETTING, "true"));
            str_over.push((crate::master_sword::SETTING, "true"));
        }
        let w_base: World = probe(&d, &base_over, &helpers);
        let w_str: World = probe(&d, &str_over, &helpers);
        let mut rng: Rng = Rng::from_text("ageless-strength-isolation");
        for _ in 0..512 {
            let mask: u64 = rng.next_u64();
            let picked: Vec<&str> = items.iter().enumerate().filter(|(i, _)| (mask >> i) & 1 == 1).map(|(_, n)| *n).collect();
            for age in Age::BOTH {
                for (i, h) in helpers.iter().enumerate() {
                    let a: bool = holds(&w_base, i, age, &picked);
                    let b: bool = holds(&w_str, i, age, &picked);
                    assert_eq!(a, b, "ms={ms} age={age:?} helper={h} items={picked:?}");
                }
            }
        }
        assert!(!holds(&w_str, 0, Age::Child, &["Bomb Bag"]));
        assert!(!holds(&w_str, 0, Age::Child, &["Dins Fire", "Magic Meter"]));
        assert!(!holds(&w_str, 1, Age::Child, &["Bomb Bag"]));
        assert!(!holds(&w_str, 8, Age::Adult, &["Hylian Shield"]) || !ms);
        assert!(holds(&w_str, 9, Age::Child, &["Mirror Shield"]));
        assert!(holds(&w_str, 10, Age::Adult, &["Fire Arrows"]));
    }
}
