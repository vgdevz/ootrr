#[cfg(test)]
mod tests {
    use crate::logic_items::ItemId;
    use crate::logic_json::Json;
    use crate::search::{explore, Search};
    use crate::settings::{Settings, Value};
    use crate::slice::data::Data;
    use crate::slice::dungeon_items::chest_ok;
    use crate::slice::fill::vanilla_place;
    use crate::slice::generate::{generate_data, settle_keys, GenOpts, Generated};
    use crate::slice::logic::{spec, world, world_from, world_with};
    use crate::slice::pick::pick;
    use crate::slice::support::{plan, Plan};
    use crate::world::{Placement, World};

    const KEY: &str = "Small Key (Water Temple)";

    fn open(d: &Data) -> World {
        world_with(d, &[("open_door_of_time", "open")]).unwrap()
    }

    fn stripped(w: &World, d: &Data, names: &[&str]) -> Placement {
        let mut p: Placement = vanilla_place(w, d).unwrap();
        let f: ItemId = w.item("Rupees (5)").unwrap();
        let gone: Vec<ItemId> = names.iter().map(|n| w.item(n).unwrap()).collect();
        for l in &w.real {
            if p.get(*l).is_some_and(|i| gone.contains(&i)) {
                p.put(*l, f);
            }
        }
        p
    }

    fn ids(w: &World, names: &[&str]) -> Vec<ItemId> {
        names.iter().map(|n| w.item(n).unwrap()).collect()
    }

    fn reached(w: &World, p: &Placement, more: &[&str], loc: &str) -> bool {
        explore(w, p, &ids(w, more)).loc_access(w.loc(loc).unwrap())
    }

    fn region(w: &World, p: &Placement, more: &[&str], at: &str) -> bool {
        explore(w, p, &ids(w, more)).region_reached(w.region(at).unwrap(), None)
    }

    // The Dark Link room opens onto the river through bars the Longshot reaches past; the
    // N64 Song of Time block is gone.
    #[test]
    fn the_river_wants_the_longshot_and_not_the_song_of_time() {
        let d: Data = Data::load().unwrap();
        let w: World = open(&d);
        let p: Placement = stripped(&w, &d, &["Progressive Hookshot", "Song of Time"]);
        assert!(region(&w, &p, &["Progressive Hookshot"], "Water Temple Dark Link Region"));
        assert!(!region(&w, &p, &["Progressive Hookshot"], "Water Temple River"));
        assert!(region(&w, &p, &["Progressive Hookshot", "Progressive Hookshot"], "Water Temple River"));
        assert!(reached(&w, &p, &["Progressive Hookshot", "Progressive Hookshot"], "Water Temple GS On Wall Basements River"));
    }

    #[test]
    fn the_compass_wants_explosives_and_the_torches_want_fire() {
        let d: Data = Data::load().unwrap();
        let w: World = open(&d);
        let p: Placement = stripped(&w, &d, &["Bomb Bag", "Bow", "Dins Fire", "Bombchus (5)", "Bombchus (10)", "Bombchus (20)"]);
        assert!(!reached(&w, &p, &[], "Water Temple Basement South Big Chest"));
        assert!(reached(&w, &p, &["Bomb Bag"], "Water Temple Basement South Big Chest"));
        assert!(!reached(&w, &p, &["Bomb Bag"], "Water Temple East Basement Torches Chest"));
        assert!(reached(&w, &p, &["Bomb Bag", "Bow"], "Water Temple East Basement Torches Chest"));
    }

    // The 2F rooms hang on the central pillar: no Lullaby, no water at 2F.
    #[test]
    fn the_second_floor_is_reached_through_the_central_pillar() {
        let d: Data = Data::load().unwrap();
        let w: World = open(&d);
        let p: Placement = stripped(&w, &d, &["Progressive Hookshot"]);
        let all: [&str; 2] = ["Progressive Hookshot", "Progressive Hookshot"];
        assert!(region(&w, &p, &all, "Water Temple Central Pillar"));
        assert!(reached(&w, &p, &all, "Water Temple GS Ceiling Central Structure"));
        assert!(reached(&w, &p, &all, "Water Temple Central Structure Basement Chest"));
        assert!(reached(&w, &p, &all, "Water Temple East Second Floor Bombable Wall Room Chest"));
        assert!(reached(&w, &p, &all, "Water Temple North Eye Switch Chest"));
        assert!(!reached(&w, &p, &["Progressive Hookshot"], "Water Temple North Eye Switch Chest"));
    }

    fn opens_with(d: &Data, lay: &str, n: usize, at: &str) -> bool {
        let w: World = world_with(d, &[("open_door_of_time", "open"), ("water_key_layout", lay)]).unwrap();
        let k: ItemId = w.item(KEY).unwrap();
        let mut p: Placement = vanilla_place(&w, d).unwrap();
        for l in &w.real {
            if p.get(*l) == Some(k) {
                p.item[*l] = None;
            }
        }
        let mut extra: Vec<ItemId> = Vec::new();
        for (i, name) in w.items.names.iter().enumerate() {
            if w.items.adv[i] && !name.starts_with(KEY) {
                extra.extend([i; 3]);
            }
        }
        extra.extend(vec![k; n]);
        let s: Search = explore(&w, &p, &extra);
        match w.loc(at) {
            Some(l) => s.loc_access(l),
            None => s.region_reached(w.region(at).unwrap(), None),
        }
    }

    // The 3F door can take a key on the first visit and the north door one as soon as Link has
    // the Longshot. Keys that can leave the temple leave room for both.
    #[test]
    fn each_water_key_door_leaves_room_for_both_early_doors_when_keys_roam() {
        let d: Data = Data::load().unwrap();
        let doors: [(usize, usize, &str); 4] = [
            (1, 3, "Water Temple Central Pillar"),
            (2, 4, "Water Temple High Water Room"),
            (3, 4, "Water Temple Falling Platform Room"),
            (4, 4, "Water Temple North Basement"),
        ];
        for (own, roam, at) in doors {
            for (lay, n) in [("vanilla", own), ("shuffled", roam)] {
                assert!(!opens_with(&d, lay, n - 1, at), "{lay} {at} opens with {}", n - 1);
                assert!(opens_with(&d, lay, n, at), "{lay} {at} stays shut with {n}");
            }
        }
    }

    // The target above the north door is about 14 m from the platform. The Hookshot reaches 10 m
    // and the Longshot 20 m. Unlocked, the door costs no key.
    #[test]
    fn the_north_door_wants_the_longshot_and_no_key_once_it_is_unlocked() {
        let d: Data = Data::load().unwrap();
        for door in ["locked", "open"] {
            let w: World = world_with(&d, &[("open_door_of_time", "open"), ("water_north_door", door)]).unwrap();
            let p: Placement = stripped(&w, &d, &["Progressive Hookshot", KEY]);
            let north = |hooks: usize, keys: usize| -> bool {
                let more: Vec<&str> = [vec!["Progressive Hookshot"; hooks], vec![KEY; keys]].concat();
                region(&w, &p, &more, "Water Temple North Basement")
            };
            assert!(!north(1, 4), "{door}");
            assert!(north(2, 4), "{door}");
            assert_eq!(north(2, 1), door == "open");
            assert!(!north(2, 0), "{door}");
        }
    }

    const PILLAR: u8 = 1;
    const PINK: u8 = 2;
    const THIRD: u8 = 4;
    const NORTH: u8 = 8;
    /// The Map Chest was taken on the first visit, before the water went down.
    const MAP: u8 = 16;
    const DOOR: &str = "Test North Door";

    fn rule(files: &mut [Json], region: &str, part: &str, key: &str, text: &str) {
        for f in files {
            let Json::Arr(rs) = f else { continue };
            for r in rs {
                let Json::Obj(fields) = r else { continue };
                if !fields.iter().any(|(k, v)| k == "region_name" && v.as_str() == Some(region)) {
                    continue;
                }
                for (_, v) in fields.iter_mut().filter(|(k, _)| k == part) {
                    let Json::Obj(rules) = v else { continue };
                    rules.retain(|(k, _)| k != key);
                    rules.push((key.to_string(), Json::Str(text.to_string())));
                    return;
                }
            }
        }
        panic!("no {part} in {region}");
    }

    /// The temple with the doors in `open` unlocked and the others shut, whatever keys Link has.
    /// `low` is false on the first visit, while the water is still at 3F.
    fn doors(d: &Data, p: &Plan, open: u8, low: bool) -> World {
        let mut s = spec(d, &p.logic()).unwrap();
        let on = |b: u8, text: &'static str| if open & b != 0 { text } else { "False" };
        let f: &mut Vec<Json> = &mut s.regions;
        if !low {
            rule(f, "Water Temple Dive", "exits", "Water Temple Lowered Water Levels", "False");
        }
        if open & MAP != 0 {
            rule(f, "Water Temple Dive", "locations", "Water Temple Map Chest", "True");
        }
        rule(f, "Water Temple Lowered Water Levels", "exits", "Water Temple Central Pillar", on(PILLAR, "True"));
        rule(f, "Water Temple Middle Water Level", "exits", "Water Temple High Water Room", on(PINK, "True"));
        rule(f, "Water Temple High Water Room", "exits", "Water Temple Falling Platform Room", on(THIRD, "can_play(Zeldas_Lullaby)"));
        for level in ["Water Temple Lowered Water Levels", "Water Temple Middle Water Level"] {
            rule(f, level, "exits", "Water Temple North Basement", on(NORTH, "can_use(Longshot)"));
            rule(f, level, "exits", DOOR, "can_use(Longshot)");
        }
        f.push(Json::Arr(vec![Json::Obj(vec![("region_name".to_string(), Json::Str(DOOR.to_string()))])]));
        world_from(s).unwrap()
    }

    fn placed(d: &Data, w: &World, g: &Generated) -> Placement {
        let mut p: Placement = vanilla_place(w, d).unwrap();
        for (loc, item) in &g.seed_file.placements {
            if let (Some(l), Some(i)) = (w.loc(loc), w.item(item)) {
                p.put(l, i);
            }
        }
        p
    }

    fn keys_found(w: &World, p: &Placement, s: &Search) -> u32 {
        let k: ItemId = w.item(KEY).unwrap();
        w.real.iter().filter(|l| p.get(**l) == Some(k) && s.loc_access(**l)).count() as u32
    }

    /// Opens the doors of a seed in every order Link can and returns the orders that leave
    /// checks out of reach for good.
    fn locks(d: &Data, s: &Settings, seeds: &[String]) -> Vec<String> {
        let mut p: Plan = plan(s).unwrap();
        let w0: World = world_with(d, &p.logic()).unwrap();
        settle_keys(d, &mut p, &w0);
        let free: u8 = if p.water_north_open() { NORTH } else { 0 };
        let worlds: Vec<World> = (0..32).map(|o| doors(d, &p, o, true)).collect();
        let first: [World; 2] = [doors(d, &p, 0, false), doors(d, &p, MAP, false)];
        let mut out: Vec<String> = Vec::new();
        for seed in seeds {
            let g: Generated = generate_data(d, s, seed, &GenOpts::default()).unwrap();
            let all: &World = &worlds[15];
            let ap: Placement = placed(d, all, &g);
            let full: Search = explore(all, &ap, &[]);
            let mut todo: Vec<u8> = vec![free];
            for (w, got) in first.iter().zip([0, MAP]) {
                let fp: Placement = placed(d, w, &g);
                let x: Search = explore(w, &fp, &[]);
                if x.region_reached(w.region("Water Temple Dive").unwrap(), None) && keys_found(w, &fp, &x) > 0 {
                    todo.push(free | THIRD | got);
                }
            }
            let mut seen = [false; 32];
            while let Some(open) = todo.pop() {
                if std::mem::replace(&mut seen[open as usize], true) {
                    continue;
                }
                let w: &World = &worlds[open as usize];
                let wp: Placement = placed(d, w, &g);
                let x: Search = explore(w, &wp, &[]);
                let spent: u32 = (open & 15 & !free).count_ones();
                let mut moved: bool = false;
                if keys_found(w, &wp, &x) > spent {
                    for (b, at) in [
                        (PILLAR, "Water Temple Lowered Water Levels"),
                        (PINK, "Water Temple Middle Water Level"),
                        (THIRD, "Water Temple High Water Room"),
                        (NORTH, DOOR),
                    ] {
                        if open & b == 0 && x.region_reached(w.region(at).unwrap(), None) {
                            moved = true;
                            todo.push(open | b);
                        }
                    }
                }
                let lost = || all.real.iter().filter(|l| full.loc_access(**l) && !x.loc_access(w.loc(&all.locs[**l].name).unwrap())).count();
                if !moved && lost() > 0 {
                    out.push(format!("{seed}: doors {open:05b} lose {} checks", lost()));
                }
            }
        }
        out
    }

    #[test]
    fn no_door_order_locks_a_seed_in_any_key_mode() {
        let d: Data = Data::load().unwrap();
        for mode in ["vanilla", "dungeon", "any_dungeon", "keysanity"] {
            let mut s: Settings = Settings::default();
            s.set("shuffle_smallkeys", Value::s(mode)).unwrap();
            let seeds: Vec<String> = (0..4).map(|n| format!("wt {n}")).collect();
            let bad: Vec<String> = locks(&d, &s, &seeds);
            assert!(bad.is_empty(), "{mode}: {bad:?}");
        }
    }

    // One key before the pillar is enough, so two of the three chests there can be excluded.
    #[test]
    fn own_dungeon_keys_fit_with_two_of_the_three_early_chests_excluded() {
        let d: Data = Data::load().unwrap();
        let early: [&str; 3] = ["Water Temple East Basement Torches Chest", "Water Temple Basement South Big Chest", "Water Temple Dragon Chest"];
        for left in 0..3 {
            let gone: Vec<&str> = (0..3).filter(|n| *n != left).map(|n| early[n]).collect();
            let mut s: Settings = Settings::default();
            s.set("disabled_locations", Value::set(&gone)).unwrap();
            let g: Generated = generate_data(&d, &s, "early", &GenOpts::default()).unwrap_or_else(|e| panic!("{gone:?}: {e}"));
            assert_eq!(g.seed_file.placements.get(early[left]).map(|i| i.as_str()).or(d.vanilla_of(early[left])), Some(KEY));
        }
    }

    // The video places the room 8 and room 20 key chests, so the N64 Dragon and Central Bow
    // Target names hold them.
    #[test]
    fn the_paired_key_chests_are_shuffled() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        let mut s: Settings = Settings::default();
        s.set("shuffle_smallkeys", Value::s("keysanity")).unwrap();
        let p: Plan = plan(&s).unwrap();
        let free: Vec<String> = pick(&d, &w, &p).free.iter().map(|l| w.locs[*l].name.clone()).collect();
        for n in ["Water Temple Dragon Chest", "Water Temple North Eye Switch Chest", "Water Temple East Basement Torches Chest", "Water Temple East Second Floor Bombable Wall Room Chest"] {
            assert!(chest_ok(&d, n), "{n} is {:?}", d.state_of(n));
            assert_eq!(d.vanilla_of(n), Some(KEY), "{n}");
            assert!(free.iter().any(|f| f == n), "{n} is not shuffled");
        }
    }
}
