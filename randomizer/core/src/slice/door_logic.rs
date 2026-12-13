#[cfg(test)]
mod tests {
    use crate::logic_items::ItemId;
    use crate::rules::Age;
    use crate::search::{explore, Search};
    use crate::slice::data::Data;
    use crate::slice::logic::{world, world_with};
    use crate::world::{Placement, World};

    const ROOM: &str = "Dodongos Cavern Upper Lizalfos";
    const BRIDGE: &str = "Dodongos Cavern Far Bridge";

    fn without_bow(w: &World, d: &Data) -> Placement {
        let mut p: Placement = crate::slice::fill::vanilla_place(w, d).unwrap();
        let bow: ItemId = w.item("Bow").unwrap();
        let f: ItemId = w.item("Rupees (5)").unwrap();
        for l in &w.real {
            if p.get(*l) == Some(bow) {
                p.put(*l, f);
            }
        }
        p
    }

    fn adult_at(w: &World, p: &Placement, more: &[&str], region: &str) -> bool {
        let extra: Vec<ItemId> = ["Hover Boots"].iter().chain(more.iter()).map(|n| w.item(n).unwrap()).collect();
        let s: Search = explore(w, p, &extra);
        s.region_reached(w.region(region).unwrap(), Some(Age::Adult))
    }

    #[test]
    fn the_upper_lizalfos_room_opens_only_from_the_eye_switch_door() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        let p: Placement = without_bow(&w, &d);
        assert!(adult_at(&w, &p, &[], BRIDGE));
        assert!(!adult_at(&w, &p, &[], ROOM));
        assert!(adult_at(&w, &p, &["Bow"], ROOM));
    }

    fn stripped(w: &World, d: &Data, names: &[&str]) -> Placement {
        let mut p: Placement = crate::slice::fill::vanilla_place(w, d).unwrap();
        let f: ItemId = w.item("Rupees (5)").unwrap();
        let gone: Vec<ItemId> = names.iter().map(|n| w.item(n).unwrap()).collect();
        for l in &w.real {
            if p.get(*l).is_some_and(|i| gone.contains(&i)) {
                p.put(*l, f);
            }
        }
        p
    }

    // An adult gets into the cavern without a strength upgrade, but the lobby wall still wants
    // the Hammer, explosives or the upgrade. The upgrade also opens the right side, so an adult
    // reaches the torch room through the Lower Lizalfos without Bow or Din's Fire.
    #[test]
    fn an_adult_reaches_the_torch_room_through_the_lower_lizalfos() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &[("open_door_of_time", "open")]).unwrap();
        let p: Placement = stripped(&w, &d, &["Bow", "Dins Fire", "Bomb Bag", "Progressive Strength Upgrade"]);
        let torch: &str = "Dodongos Cavern Torch Room";
        assert!(adult_at(&w, &p, &[], "Dodongos Cavern Beginning"));
        assert!(!adult_at(&w, &p, &[], "Dodongos Cavern Lobby"));
        assert!(adult_at(&w, &p, &["Megaton Hammer"], "Dodongos Cavern Lobby"));
        assert!(adult_at(&w, &p, &["Progressive Strength Upgrade"], "Dodongos Cavern Lobby"));
        assert!(adult_at(&w, &p, &["Progressive Strength Upgrade"], torch));
    }

    #[test]
    fn the_hammer_opens_the_mouth_without_explosives() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &[("open_door_of_time", "open")]).unwrap();
        let p: Placement = stripped(&w, &d, &["Bomb Bag", "Megaton Hammer"]);
        let mouth: &str = "Dodongos Cavern Mouth";
        let base: [&str; 2] = ["Bow", "Progressive Strength Upgrade"];
        assert!(adult_at(&w, &p, &base, "Dodongos Cavern Far Bridge"));
        assert!(!adult_at(&w, &p, &base, mouth));
        assert!(adult_at(&w, &p, &["Bow", "Progressive Strength Upgrade", "Megaton Hammer"], mouth));
    }

    fn reached(w: &World, p: &Placement, more: &[&str], loc: &str) -> bool {
        let extra: Vec<ItemId> = more.iter().map(|n| w.item(n).unwrap()).collect();
        explore(w, p, &extra).loc_access(w.loc(loc).unwrap())
    }

    #[test]
    fn jabus_map_sits_before_the_boomerang_and_the_compass_after_it() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        let p: Placement = stripped(&w, &d, &["Boomerang"]);
        assert!(reached(&w, &p, &[], "Jabu Jabus Belly Map Chest"));
        assert!(reached(&w, &p, &[], "Jabu Jabus Belly Deku Scrub"));
        assert!(!reached(&w, &p, &[], "Jabu Jabus Belly Compass Chest"));
        assert!(reached(&w, &p, &["Boomerang"], "Jabu Jabus Belly Compass Chest"));
    }

    #[test]
    fn the_forest_east_courtyard_opens_from_the_well_and_not_from_the_hall() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &[("open_door_of_time", "open")]).unwrap();
        let east: &str = "Forest Temple NE Outdoors";
        let p: Placement = stripped(&w, &d, &["Song of Time"]);
        assert!(adult_at(&w, &p, &["Bow"], "Forest Temple Block Push Room"));
        assert!(!adult_at(&w, &p, &["Bow"], east));
        assert!(adult_at(&w, &p, &["Bow", "Song of Time"], east));
        assert!(adult_at(&w, &p, &["Song of Time"], "Forest Temple Well"));
    }

    #[test]
    fn the_forest_raised_island_skulltula_waits_past_the_frozen_eye() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &[("open_door_of_time", "open")]).unwrap();
        let p: Placement = stripped(&w, &d, &["Bow"]);
        assert!(reached(&w, &p, &[], "Forest Temple Well Chest"));
        assert!(reached(&w, &p, &[], "Forest Temple Map Chest"));
        for spot in ["Forest Temple GS Scarecrow Ledge", "Forest Temple Falling Ceiling Room Chest"] {
            assert!(!reached(&w, &p, &[], spot), "{spot}");
            assert!(reached(&w, &p, &["Bow"], spot), "{spot}");
        }
    }

    #[test]
    fn child_bosses_want_the_kokiri_sword_and_not_sticks() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        let p: Placement = stripped(&w, &d, &["Kokiri Sword"]);
        for boss in ["Deku Tree Queen Gohma Heart", "Jabu Jabus Belly Barinade Heart"] {
            assert!(!reached(&w, &p, &["Deku Stick (1)"], boss), "{boss}");
            assert!(reached(&w, &p, &["Kokiri Sword"], boss), "{boss}");
        }
    }

    const ADULT: [(&str, &str); 3] = [("starting_age", "adult"), ("skip_reward_from_rauru", "free"), ("open_door_of_time", "sot")];
    const PLAIN: [&str; 2] = ["Ocarina", "Song of Time"];
    const STONES: [&str; 3] = ["Kokiri Emerald", "Goron Ruby", "Zora Sapphire"];
    const PEDESTAL: &str = "Master Sword Pedestal";
    const GIFT: &str = "HF Ocarina of Time Item";

    fn at(w: &World, p: &Placement, more: &[&str], region: &str, age: Age) -> bool {
        let extra: Vec<ItemId> = more.iter().map(|n| w.item(n).unwrap()).collect();
        explore(w, p, &extra).region_reached(w.region(region).unwrap(), Some(age))
    }

    #[test]
    fn an_adult_start_with_the_song_door_reaches_only_the_rauru_reward_with_nothing_held() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &ADULT).unwrap();
        let p: Placement = stripped(&w, &d, &PLAIN);
        assert!(at(&w, &p, &[], "Temple of Time", Age::Adult));
        assert!(!at(&w, &p, &[], "KF Links House", Age::Child));
        assert!(reached(&w, &p, &[], "ToT Reward from Rauru"));
        assert!(!reached(&w, &p, &[], PEDESTAL));
        assert!(!reached(&w, &p, &[], "Sheik at Temple"));
    }

    #[test]
    fn an_adult_start_with_the_song_door_needs_both_the_ocarina_and_the_song_for_the_pedestal() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &ADULT).unwrap();
        let p: Placement = stripped(&w, &d, &PLAIN);
        assert!(!reached(&w, &p, &["Ocarina"], PEDESTAL));
        assert!(!reached(&w, &p, &["Song of Time"], PEDESTAL));
        assert!(reached(&w, &p, &PLAIN, PEDESTAL));
        assert!(at(&w, &p, &PLAIN, "KF Links House", Age::Child));
    }

    #[test]
    fn an_adult_start_with_the_song_door_lets_the_child_earn_the_ocarina_of_time() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &ADULT).unwrap();
        let p: Placement = stripped(&w, &d, &PLAIN);
        assert!(reached(&w, &p, &PLAIN, GIFT));
    }

    #[test]
    fn the_adjusted_classic_door_opens_without_stones_and_the_ocarina_of_time_waits_for_all_three() {
        let d: Data = Data::load().unwrap();
        let mut over: Vec<(&str, &str)> = ADULT.to_vec();
        over.push(("door_of_time_condition", "stones"));
        let w: World = world_with(&d, &over).unwrap();
        let gone: Vec<&str> = PLAIN.iter().chain(STONES.iter()).copied().collect();
        let p: Placement = stripped(&w, &d, &gone);
        let two: Vec<&str> = PLAIN.iter().chain(STONES[..2].iter()).copied().collect();
        assert!(reached(&w, &p, &PLAIN, PEDESTAL));
        assert!(!reached(&w, &p, &two, GIFT));
        assert!(reached(&w, &p, &gone, GIFT));
    }

    #[test]
    fn the_unadjusted_vanilla_door_keeps_an_adult_start_from_the_pedestal_with_every_item() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &[("starting_age", "adult"), ("skip_reward_from_rauru", "free"), ("open_door_of_time", "req")]).unwrap();
        let p: Placement = stripped(&w, &d, &PLAIN);
        let tt: ItemId = w.item("Time Travel").unwrap();
        let all: Vec<ItemId> = (0..w.items.len()).filter(|i| w.items.adv[*i] && !w.items.event[*i] && *i != tt).collect();
        let extra: Vec<ItemId> = all.iter().flat_map(|i| [*i; 3]).collect();
        assert!(all.len() > 50);
        assert!(!explore(&w, &p, &extra).loc_access(w.loc(PEDESTAL).unwrap()));
    }

    #[test]
    fn a_child_start_with_the_song_door_matches_the_adult_row() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &[("open_door_of_time", "sot")]).unwrap();
        let p: Placement = stripped(&w, &d, &PLAIN);
        assert!(reached(&w, &p, &PLAIN, PEDESTAL));
        assert!(at(&w, &p, &PLAIN, "Temple of Time", Age::Adult));
    }

    const SARIA: &str = "LW Gift from Saria";
    const LW_BRIDGE: &str = "LW Bridge From Forest";
    const OPEN_ADULT: [(&str, &str); 3] = [("starting_age", "adult"), ("skip_reward_from_rauru", "free"), ("open_door_of_time", "open")];

    #[test]
    fn an_adult_start_with_the_song_door_reaches_the_lost_woods_bridge_but_not_the_gift_from_saria() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &ADULT).unwrap();
        let p: Placement = stripped(&w, &d, &PLAIN);
        assert!(at(&w, &p, &[], LW_BRIDGE, Age::Adult));
        assert!(!reached(&w, &p, &[], SARIA));
    }

    #[test]
    fn an_adult_start_with_the_open_door_lets_the_child_earn_the_gift_from_saria() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &OPEN_ADULT).unwrap();
        let p: Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
        assert!(reached(&w, &p, &[], SARIA));
        assert!(at(&w, &p, &[], LW_BRIDGE, Age::Child));
    }

    #[test]
    fn an_adult_start_with_the_open_door_and_a_closed_forest_needs_the_kokiri_sword_for_the_gift_from_saria() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &OPEN_ADULT).unwrap();
        let p: Placement = stripped(&w, &d, &["Kokiri Sword"]);
        assert!(!reached(&w, &p, &[], SARIA));
    }

    #[test]
    fn a_child_start_with_an_open_forest_earns_the_gift_from_saria_without_the_kokiri_sword() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &[("open_forest", "open")]).unwrap();
        let p: Placement = stripped(&w, &d, &["Kokiri Sword"]);
        assert!(reached(&w, &p, &[], SARIA));
    }

    #[test]
    fn a_child_start_with_a_closed_forest_needs_the_kokiri_sword_for_the_gift_from_saria() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        let p: Placement = stripped(&w, &d, &["Kokiri Sword"]);
        assert!(!reached(&w, &p, &[], SARIA));
        assert!(reached(&w, &p, &["Kokiri Sword"], SARIA));
    }
}
