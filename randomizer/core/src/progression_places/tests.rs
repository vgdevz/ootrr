use std::path::{Path as P, PathBuf as PB};

use super::*;
use crate::settings::Value;
use crate::slice::generate::{allowed, generate_data, prepare, GenOpts, Generated, Prep};

const SEEDS: [&str; 3] = ["pp-1", "pp-2", "pp-3"];
const MINOR: [&str; 9] = ["pots", "crates", "rocks", "grass", "hives", "loose", "cows", "scrubs", "merchants"];

pub(super) fn everything_with(silver: bool) -> Settings {
    let mut s: Settings = Settings::default();
    crate::slice::pick::shuffle_both(&mut s);
    for (k, v) in [
        ("open_forest", "open"),
        ("shuffle_smallkeys", "keysanity"),
        ("shuffle_bosskeys", "keysanity"),
        ("shuffle_mapcompass", "keysanity"),
        ("shuffle_ganon_bosskey", "keysanity"),
        ("shuffle_songs", "anywhere"),
        ("shuffle_chests", "all"),
        ("shuffle_pots", "all"),
        ("shuffle_crates", "all"),
        ("shuffle_rocks", "all"),
        ("shuffle_grass", "all"),
        ("shuffle_freestanding_items", "all"),
        ("shuffle_dungeon_rewards", "anywhere"),
        ("shuffle_merchants", "all"),
        ("shuffle_shops", "deals_4"),
        ("shuffle_skulltulas", crate::slice::skulls::ALL),
        (crate::slice::treasure::SETTING, crate::slice::treasure::REWARD),
    ] {
        s.set(k, Value::s(v)).unwrap();
    }
    for k in [
        "skip_child_zelda",
        "shuffle_scrubs_a",
        "shuffle_scrubs_b",
        "shuffle_cows",
        "shuffle_cows_other",
        "adult_trade_shuffle",
        "shuffle_beehives",
        crate::flow_extra::frogs::SONGS_SETTING,
        crate::flow_extra::frogs::BUG_SETTING,
        crate::flow_extra::potion::SETTING,
        crate::flow_extra::GERUDO_CARD,
    ] {
        s.set(k, Value::Bool(true)).unwrap();
    }
    s.set("shuffle_silver_rupees", Value::Bool(silver)).unwrap();
    s
}

pub(super) fn everything() -> Settings {
    everything_with(true)
}

fn ticked(off: &[&str]) -> Value {
    Value::Set(BOXES.iter().map(|b| b.0).filter(|b| !off.contains(b)).map(|b| b.to_string()).collect())
}

fn with_off(mut s: Settings, off: &[&str]) -> Settings {
    s.set(SETTING, ticked(off)).unwrap();
    s
}

fn with(mut s: Settings, k: &str, v: &str) -> Settings {
    s.set(k, Value::s(v)).unwrap();
    s
}

fn names(p: &Prep) -> Vec<String> {
    p.pk.free.iter().map(|l| p.w.locs[*l].name.clone()).collect()
}

fn faults(d: &Data, s: &Settings, seed: &str) -> Res<(Vec<String>, usize)> {
    let pr: Prep = prepare(d, s, seed, &[])?;
    let d2: &Data = pr.owned.as_ref().unwrap_or(d);
    let g: Generated = generate_data(d, s, seed, &GenOpts::default())?;
    let o: &Opts = &pr.p.places;
    let free: Vec<String> = names(&pr);
    let fb: need::Fallbacks = fallbacks(d2, &pr.w, &pr.p, &pr.pk.free, &pr.base);
    let stay: Vec<String> = fb.vanilla_stays.iter().map(|x| pr.w.locs[x.0].name.clone()).collect();
    let mut chest_rem: BM<String, usize> = fb.chest_counts.iter().map(|(i, n)| (pr.w.items.names[*i].clone(), *n)).collect();
    let mut bad: Vec<String> = Vec::new();
    let mut kept: usize = 0;
    if !o.all() {
        assert!(!g.places.need.is_empty(), "the seed names no item it needs");
    }
    for (loc, item) in g.seed_file.placements.iter() {
        if !free.contains(loc) || !g.places.need.contains(loc) {
            continue;
        }
        let shut: bool = box_of(d2, loc).is_ok_and(|b| o.off.contains(&b));
        if !shut || pinned(d2, &pr.p, loc, item) {
            continue;
        }
        if stay.contains(loc) {
            kept += 1;
            continue;
        }
        if box_of(d2, loc).is_ok_and(|b| b == "chests")
            && !reserved(d2, &pr.p, loc)
            && !pr.p.excluded.iter().any(|e| e == loc)
            && let Some(c) = chest_rem.get_mut(item)
            && *c > 0
        {
            *c -= 1;
            kept += 1;
            continue;
        }
        bad.push(format!("{item} at {loc}"));
    }
    Ok((bad, kept))
}

fn need_matches_the_playthrough(d: &Data, s: &Settings, seed: &str) {
    let g: Generated = generate_data(d, s, seed, &GenOpts { spoiler: true, ..GenOpts::default() }).unwrap();
    let steps: BS<String> = g.spheres.iter().flatten().map(|x| x.0.clone()).collect();
    let free: BS<String> = g.places.need.iter().filter(|l| !steps.contains(*l)).cloned().collect();
    let gone: BS<String> = steps.iter().filter(|l| !g.places.need.contains(*l)).cloned().collect();
    println!("{seed}: {} needed places, {} playthrough rows", g.places.need.len(), steps.len());
    assert!(free.is_empty() && gone.is_empty(), "{seed}: needed but not in the playthrough {free:?}, in the playthrough but not needed {gone:?}");
}

fn all_clear(s: &Settings) {
    let d: Data = Data::load().unwrap();
    for seed in SEEDS {
        let (bad, kept): (Vec<String>, usize) = faults(&d, s, seed).unwrap_or_else(|e| panic!("{seed}: {e}"));
        assert!(bad.is_empty(), "{seed}: {bad:?}");
        println!("{seed}: no item the seed needs in an unticked place ({kept} needed items stay in their usual unticked place)");
    }
}

// Crates alone fell short of the item pool once the remake crate catalog shrank (2026-12-13).
const BIG: [&str; 4] = ["chests", "pots", "rocks", "grass"];

fn box_alone(k: usize) {
    let id: &str = BOXES[k].0;
    let d: Data = Data::load().unwrap();
    let others: Vec<&str> = BOXES.iter().map(|b| b.0).filter(|b| *b != id).collect();
    let s: Settings = with_off(everything_with(id != "chests"), &others);
    let pr: Prep = match prepare(&d, &s, SEEDS[0], &[]) {
        Ok(p) => p,
        Err(e) => {
            let e: String = e.to_string();
            println!("{id} alone: {e}");
            assert!(!BIG.contains(&id), "{id} alone: {e}");
            assert!(e.starts_with("Needs at least ") && e.contains("Tick more places"), "{id} alone: {e}");
            return;
        }
    };
    let d2: &Data = pr.owned.as_ref().unwrap_or(&d);
    let spots: usize = pr.pk.free.iter().filter(|l| box_of(d2, &pr.w.locs[**l].name).is_ok_and(|b| b == id)).count();
    match faults(&d, &s, SEEDS[0]) {
        Ok((bad, kept)) => {
            assert!(bad.is_empty(), "{id} alone: {bad:?}");
            println!("{id} alone: builds with {spots} places, {kept} needed items stay in their usual unticked place");
        }
        Err(e) => {
            let e: String = e.to_string();
            println!("{id} alone, {spots} places: {e}");
            assert!(!BIG.contains(&id), "{id} alone: {e}");
            assert!(e.contains("Tick more places"), "{id} alone: {e}");
        }
    }
}

parts!(
    box_alone,
    chests_alone = 0,
    shops_alone = 1,
    hearts_alone = 2,
    boss_hearts_alone = 3,
    givers_alone = 4,
    fairies_alone = 5,
    songs_alone = 6,
    rewards_alone = 7,
    skulltulas_alone = 8,
    cows_alone = 9,
    scrubs_alone = 10,
    merchants_alone = 11,
    loose_alone = 12,
    pots_alone = 13,
    crates_alone = 14,
    rocks_alone = 15,
    grass_alone = 16,
    hives_alone = 17,
    enemies_alone = 18,
);

fn default_alone(k: usize) {
    let id: &str = BOXES[k].0;
    let d: Data = Data::load().unwrap();
    let s: Settings = with_off(Settings::default(), &[id]);
    match faults(&d, &s, SEEDS[0]) {
        Ok((bad, kept)) => {
            assert!(bad.is_empty(), "{id}: {bad:?}");
            println!("{id}: default settings build, {kept} needed items stay in their usual unticked place");
        }
        Err(e) => {
            let e: String = e.to_string();
            println!("{id}: {e}");
            assert_eq!(id, "chests", "{e}");
            assert!(e.contains("Tick more places"), "{e}");
        }
    }
}

parts!(
    default_alone,
    default_without_chests = 0,
    default_without_shops = 1,
    default_without_hearts = 2,
    default_without_boss_hearts = 3,
    default_without_givers = 4,
    default_without_fairies = 5,
    default_without_songs = 6,
    default_without_rewards = 7,
    default_without_skulltulas = 8,
    default_without_cows = 9,
    default_without_scrubs = 10,
    default_without_merchants = 11,
    default_without_loose = 12,
    default_without_pots = 13,
    default_without_crates = 14,
    default_without_rocks = 15,
    default_without_grass = 16,
    default_without_hives = 17,
    default_without_enemies = 18,
);

#[test]
fn the_boxes_keep_their_order_because_it_is_the_wire_format() {
    let ids: Vec<&str> = BOXES.iter().map(|b| b.0).collect();
    assert_eq!(
        ids,
        [
            "chests",
            "shops",
            "hearts",
            "boss_hearts",
            "givers",
            "fairies",
            "songs",
            "rewards",
            "skulltulas",
            "cows",
            "scrubs",
            "merchants",
            "loose",
            "pots",
            "crates",
            "rocks",
            "grass",
            "hives",
            "enemies",
        ]
    );
}

#[test]
fn a_string_made_before_the_enemies_box_reads_it_ticked_and_keeps_every_other_box() {
    let real: &crate::settings::model::Schema = crate::settings::schema();
    let mut old: crate::settings::model::Schema = real.clone();
    old.settings.iter_mut().find(|s| s.id == SETTING).unwrap().choices.truncate(BOXES.len() - 1);
    assert_eq!(old.settings.iter().find(|s| s.id == SETTING).unwrap().choices.last().unwrap().id, "hives");
    let mut seen: usize = 0;
    for off in [&[][..], &["pots"], &["pots", "hives"], &["chests", "hives"], &["hives"]] {
        let on: Vec<String> = BOXES[..BOXES.len() - 1].iter().map(|b| b.0).filter(|b| !off.contains(b)).map(|b| b.to_string()).collect();
        let mut v: crate::settings::Vals = old.defaults();
        v.insert(SETTING.to_string(), Value::Set(on));
        let text: String = old.encode(&v).unwrap();
        let l: crate::settings::Loaded = Settings::decode(&text).unwrap();
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(read(&l.settings, &mut bad).off, off, "{off:?}");
        assert!(bad.is_empty());
        assert!(l.settings.items(SETTING).unwrap().iter().any(|x| x == "enemies"), "{off:?}");
        let want: String = if off.is_empty() { Settings::default().encode().unwrap() } else { text };
        assert_eq!(l.settings.encode().unwrap(), want, "{off:?}");
        seen += 1;
    }
    assert_eq!(seen, 5);
}

#[test]
fn every_name_in_the_data_is_in_exactly_one_box() {
    let d: Data = Data::load().unwrap();
    let mut all: Vec<&str> = Vec::new();
    all.extend(d.flow.locs.iter().map(|l| l.name.as_str()));
    all.extend(d.cat.locs.iter().map(|l| l.name.as_str()));
    all.extend(d.scan.rows.iter().map(|r| r.name.as_str()));
    all.extend(d.pots.locs.iter().map(|l| l.name.as_str()));
    all.sort_unstable();
    all.dedup();
    let bad: Vec<String> = all.iter().filter(|n| boxes_of(&d, n).len() != 1).map(|n| format!("{n}: {:?}", boxes_of(&d, n))).collect();
    println!("{} names checked", all.len());
    assert!(bad.is_empty(), "{} names are in no box or in two: {:?}", bad.len(), &bad[..bad.len().min(20)]);
}

#[test]
fn the_boxes_list_matches_the_setting() {
    let s: &Setting = crate::settings::schema().get(SETTING).unwrap();
    assert_eq!(s.choices.len(), BOXES.len());
    for (c, b) in s.choices.iter().zip(BOXES.iter()) {
        assert_eq!(c.id, b.0);
    }
    assert_eq!(s.default, ticked(&[]));
}

fn census_of(s: &Settings, seed: &str) {
    let d: Data = Data::load().unwrap();
    let pr: Prep = prepare(&d, s, seed, &[]).unwrap();
    let d2: &Data = pr.owned.as_ref().unwrap_or(&d);
    let mut by: BM<&str, usize> = BM::new();
    let mut bad: Vec<String> = Vec::new();
    for n in names(&pr) {
        let b: Vec<&'static str> = boxes_of(d2, &n);
        if b.len() != 1 {
            bad.push(format!("{n}: {b:?}"));
        }
        for x in b {
            *by.entry(x).or_insert(0) += 1;
        }
    }
    println!("{} places {by:?}", names(&pr).len());
    assert!(bad.is_empty(), "places in no box or in two: {bad:?}");
}

#[test]
fn every_shuffled_place_is_in_exactly_one_box() {
    census_of(&everything(), "census");
}

#[test]
fn every_shuffled_place_is_in_one_box_with_entrances_shuffled() {
    census_of(&with(everything(), "shuffle_entrances", "dungeons"), "census-entrances");
}

#[test]
fn every_shuffled_place_is_in_one_box_with_stronger_settings() {
    let s: Settings = with(with(everything(), "shuffle_songs", "own"), "shuffle_dungeon_rewards", "dungeons");
    census_of(&with(s, "shuffle_ganon_bosskey", crate::lacs_key::VALUE), "census-pins");
}

#[test]
fn every_shuffled_place_is_in_one_box_with_the_defaults() {
    census_of(&Settings::default(), "census-default");
}

#[test]
fn a_place_in_no_box_is_an_error() {
    let d: Data = Data::load().unwrap();
    let e: String = box_of(&d, "No Such Place").unwrap_err().to_string();
    assert!(e.contains("No Such Place is not in any box of Key Item Locations"), "{e}");
}

#[test]
fn granny_is_a_merchant_and_the_other_bottle_gifts_are_givers() {
    let d: Data = Data::load().unwrap();
    assert_eq!(box_of(&d, "Kak Granny Buy Blue Potion").unwrap(), "merchants");
    assert_eq!(box_of(&d, "LLR Talons Chickens").unwrap(), "givers");
    assert_eq!(box_of(&d, "Market Potion Shop Red Potion").unwrap(), "givers");
}

#[test]
fn all_the_minor_boxes_unticked_with_everything_shuffled() {
    all_clear(&with_off(everything(), &MINOR));
}

#[test]
fn all_the_minor_boxes_unticked_with_the_defaults() {
    all_clear(&with_off(Settings::default(), &MINOR));
}

#[test]
fn all_the_minor_boxes_unticked_with_entrances_shuffled() {
    all_clear(&with_off(with(everything(), "shuffle_entrances", "dungeons"), &MINOR));
}

#[test]
fn every_box_unticked_is_the_plain_error() {
    let d: Data = Data::load().unwrap();
    let all: Vec<&str> = BOXES.iter().map(|b| b.0).collect();
    let e: String = generate_data(&d, &with_off(everything_with(false), &all), "pp-1", &GenOpts::default()).unwrap_err().to_string();
    assert!(e.starts_with("Needs at least ") && e.contains(" more locations. "), "{e}");
    assert!(e.contains("Tick more places"), "{e}");
}

#[test]
fn silver_rupees_with_chests_unticked_stay_in_chests_and_nothing_else_needed_does() {
    let d: Data = Data::load().unwrap();
    let s: Settings = with_off(everything(), &["chests"]);
    for seed in SEEDS {
        let (bad, _): (Vec<String>, usize) = faults(&d, &s, seed).unwrap_or_else(|e| panic!("{seed}: {e}"));
        assert!(bad.is_empty(), "{seed}: {bad:?}");
        let g: Generated = generate_data(&d, &s, seed, &GenOpts::default()).unwrap();
        let mut silver: usize = 0;
        for (loc, item) in g.seed_file.placements.iter() {
            if crate::slice::silver::is_item(item) {
                silver += 1;
                assert!(crate::slice::silver::chest_ok(&d, loc), "{item} at {loc} is not a chest");
            }
        }
        assert!(silver > 0, "{seed}: no silver rupee was placed");
        println!("{seed}: {silver} silver rupee items, all in chests, with Chests unticked");
    }
}

#[test]
fn songs_on_song_spots_stay_there_with_songs_unticked() {
    let s: Settings = with_off(with(everything(), "shuffle_songs", "own"), &["songs"]);
    all_clear(&s);
    let d: Data = Data::load().unwrap();
    let g: Generated = generate_data(&d, &s, "pp-1", &GenOpts::default()).unwrap();
    let n: usize = g.seed_file.placements.iter().filter(|(l, i)| d.song_ok(l) && d.item(i).is_some_and(|x| x.actor.as_deref().is_some_and(crate::slice::generate::is_song))).count();
    assert!(n >= 10, "{n} songs on song spots");
}

#[test]
fn end_of_dungeon_rewards_stay_there_with_rewards_unticked() {
    let s: Settings = with_off(with(everything(), "shuffle_dungeon_rewards", "dungeons"), &["rewards"]);
    all_clear(&s);
    let d: Data = Data::load().unwrap();
    let g: Generated = generate_data(&d, &s, "pp-1", &GenOpts::default()).unwrap();
    let n: usize = g.seed_file.placements.iter().filter(|(l, i)| d.item(i).is_some_and(|x| x.kind == "DungeonReward") && d.flow.by_name(l).is_some_and(|f| f.cat == DUNGEON_REWARD_CAT)).count();
    assert_eq!(n, 9);
}

#[test]
fn the_light_arrows_key_stays_with_quest_givers_unticked() {
    let s: Settings = with_off(with(everything(), "shuffle_ganon_bosskey", crate::lacs_key::VALUE), &["givers"]);
    all_clear(&s);
    let d: Data = Data::load().unwrap();
    let g: Generated = generate_data(&d, &s, "pp-1", &GenOpts::default()).unwrap();
    assert_eq!(g.seed_file.placements.get(crate::lacs_key::LOC).map(|x| x.as_str()), Some(crate::lacs_key::ITEM));
}

#[test]
fn a_pin_spares_only_its_own_item() {
    let d: Data = Data::load().unwrap();
    let s: Settings = with_off(with(with(everything(), "shuffle_songs", "own"), "shuffle_dungeon_rewards", "dungeons"), &["songs", "rewards"]);
    let pr: Prep = prepare(&d, &s, "pp-1", &[]).unwrap();
    let d2: &Data = pr.owned.as_ref().unwrap_or(&d);
    for n in names(&pr) {
        for item in ["Bomb Bag", "Hookshot", "Boss Key (Ganons Castle)", "Zeldas Lullaby", "Kokiri Emerald", "Light Medallion"] {
            if pr.w.item(item).is_none() {
                continue;
            }
            let yes: bool = pinned(d2, &pr.p, &n, item);
            let own: bool = (d2.song_ok(&n) && item == "Zeldas Lullaby") || (d2.flow.by_name(&n).is_some_and(|l| l.cat == DUNGEON_REWARD_CAT) && ["Kokiri Emerald", "Light Medallion"].contains(&item));
            assert_eq!(yes, own, "{item} at {n}");
        }
    }
}

#[test]
fn keys_that_stay_in_their_own_dungeon_use_only_ticked_places_there() {
    let d: Data = Data::load().unwrap();
    let keys = |k: &str| with(with(everything(), "shuffle_smallkeys", k), "shuffle_bosskeys", k);
    for k in ["dungeon", "vanilla"] {
        let s: Settings = with_off(keys(k), &["pots", "crates", "grass"]);
        for seed in SEEDS {
            match faults(&d, &s, seed) {
                Ok((bad, _)) => assert!(bad.is_empty(), "{k} {seed}: {bad:?}"),
                Err(e) => panic!("{k} {seed}: {e}"),
            }
        }
    }
    match faults(&d, &with_off(keys("dungeon"), &["chests"]), SEEDS[0]) {
        Ok((bad, kept)) => {
            assert!(bad.is_empty(), "{bad:?}");
            println!("own-dungeon keys with Chests unticked: builds, {kept} needed items stay in their usual place");
        }
        Err(e) => {
            println!("own-dungeon keys with Chests unticked: {e}");
            assert!(e.to_string().contains("Tick more places"), "{e}");
        }
    }
    generate_data(&d, &with_off(keys("vanilla"), &["chests"]), SEEDS[0], &GenOpts::default()).unwrap();
}

#[test]
fn a_plando_item_you_need_at_an_unticked_place_is_refused() {
    let d: Data = Data::load().unwrap();
    let plando = |x: &str| GenOpts { plando: vec![crate::slice::plando::parse(x).unwrap()], ..GenOpts::default() };
    let e: String = generate_data(&d, &with_off(everything(), &["chests"]), "pp-1", &plando("KF Midos Top Left Chest=Bomb Bag")).unwrap_err().to_string();
    assert!(e.contains("is not ticked in Key Item Locations"), "{e}");
    generate_data(&d, &everything(), "pp-1", &plando("KF Midos Top Left Chest=Bomb Bag")).unwrap();
    generate_data(&d, &with_off(everything(), &["chests"]), "pp-1", &plando("KF Midos Top Left Chest=Rupees (5)")).unwrap();
}

#[test]
fn hearts_count_only_for_a_hearts_goal_and_tokens_for_a_tokens_goal_or_an_open_reward() {
    let d: Data = Data::load().unwrap();
    let mut o: Opts = Opts::default();
    for h in HEARTS {
        assert!(!progression(&d, &o, h), "{h}");
    }
    assert!(!progression(&d, &Opts { tokens: false, ..Opts::default() }, TOKEN));
    assert!(progression(&d, &Opts::default(), TOKEN));
    o.hearts = true;
    for h in HEARTS {
        assert!(progression(&d, &o, h), "{h}");
    }
    for (k, v, hearts, tokens) in [("bridge", "hearts", true, false), ("bridge", "tokens", false, true), ("shuffle_ganon_bosskey", "hearts", true, false), ("shuffle_ganon_bosskey", "tokens", false, true)] {
        let mut s: Settings = Settings::default();
        s.set(k, Value::s(v)).unwrap();
        let r: Opts = read(&s, &mut Vec::new());
        assert_eq!((r.hearts, r.tokens_asked), (hearts, tokens), "{k} {v}");
    }
    let r: Opts = read(&Settings::default(), &mut Vec::new());
    assert!(!r.hearts && !r.tokens_asked);
}

#[test]
fn a_heart_piece_may_sit_in_an_unticked_place_when_no_goal_asks_for_hearts() {
    let d: Data = Data::load().unwrap();
    let s: Settings = with_off(everything(), &MINOR);
    let mut seen: usize = 0;
    for seed in SEEDS {
        let pr: Prep = prepare(&d, &s, seed, &[]).unwrap();
        let g: Generated = generate_data(&d, &s, seed, &GenOpts::default()).unwrap();
        let d2: &Data = pr.owned.as_ref().unwrap_or(&d);
        assert!(!pr.p.places.hearts);
        for (l, i) in g.seed_file.placements.iter() {
            seen += usize::from(HEARTS.contains(&i.as_str()) && box_of(d2, l).is_ok_and(|b| MINOR.contains(&b)));
        }
    }
    println!("{seen} hearts in unticked places over {} seeds", SEEDS.len());
    assert!(seen > 0);
}

#[test]
fn tokens_count_while_a_skulltula_house_reward_can_hold_progression() {
    let d: Data = Data::load().unwrap();
    let on: Prep = prepare(&d, &everything(), "pp-1", &[]).unwrap();
    let rewards: usize = names(&on).iter().filter(|n| d.flow.by_name(n).is_some_and(|l| l.cat == GS_REWARD_CAT)).count();
    println!("{rewards} Skulltula House rewards are shuffled");
    let all: Vec<&str> = BOXES.iter().map(|b| b.0).collect();
    let mut p: Opts = Opts { off: all.into_iter().filter(|b| *b != "chests").collect(), ..Opts::default() };
    let mut q: Opts = p.clone();
    q.off.retain(|b| *b != SKULLS_BOX);
    q.off.push("pots");
    p.settle(&d, &on.w, &on.pk.free, &[]).unwrap();
    q.settle(&d, &on.w, &on.pk.free, &[]).unwrap();
    println!("tokens with skulltulas unticked: {}, ticked: {}", p.tokens, q.tokens);
    assert!(rewards > 0);
    assert!(q.tokens);
    assert!(!p.tokens);
    let house: Vec<String> = names(&on).into_iter().filter(|n| d.flow.by_name(n).is_some_and(|l| l.cat == GS_REWARD_CAT)).collect();
    let mut x: Opts = Opts { off: q.off.clone(), ..Opts::default() };
    x.settle(&d, &on.w, &on.pk.free, &house).unwrap();
    println!("tokens with every Skulltula House reward excluded: {}", x.tokens);
    assert!(!x.tokens);
    let mut y: Opts = Opts { off: q.off.clone(), ..Opts::default() };
    y.settle(&d, &on.w, &on.pk.free, &house[..1]).unwrap();
    assert!(y.tokens, "one excluded reward leaves the others open");
}

fn counts(dir: &P, found: &mut BM<(String, &'static str), usize>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let path: PB = e.unwrap().path();
        if path.is_dir() {
            counts(&path, found);
            continue;
        }
        let Ok(t) = std::fs::read_to_string(&path) else {
            continue;
        };
        for what in ["Gold_Skulltula_Token", "has_hearts", "Piece_of_Heart", "Heart_Container"] {
            let n: usize = t.matches(what).count();
            if n > 0 {
                found.insert((path.file_name().unwrap().to_string_lossy().to_string(), what), n);
            }
        }
    }
}

#[test]
fn the_logic_reads_hearts_and_tokens_only_where_the_rule_expects() {
    let mut found: BM<(String, &'static str), usize> = BM::new();
    counts(&P::new(env!("CARGO_MANIFEST_DIR")).join("../../data/logic"), &mut found);
    let want: [((&str, &str), usize); 5] = [
        (("LogicHelpers.json", "Gold_Skulltula_Token"), 3),
        (("LogicHelpers.json", "has_hearts"), 3),
        (("Kakariko Village.json", "Gold_Skulltula_Token"), 6),
        (("shims.json", "Piece_of_Heart"), 1),
        (("shims.json", "has_hearts"), 1),
    ];
    let want: BM<(String, &'static str), usize> = want.iter().map(|((f, w), n)| ((f.to_string(), *w), *n)).collect();
    let got: BM<(String, &'static str), usize> = found;
    let diff: Vec<String> = want.keys().chain(got.keys()).filter(|k| want.get(*k) != got.get(*k)).map(|k| format!("{} in {}: expected {:?}, found {:?}", k.1, k.0, want.get(k), got.get(k))).collect();
    assert!(
        diff.is_empty(),
        "The logic files read hearts or tokens in a way Key Item Locations does not expect: {diff:?}. Look at progression() in progression_places.rs: it decides when hearts and tokens count as Key Items, and it must still match what these logic files ask for. Then update the counts in this test."
    );
}

#[test]
fn a_race_seed_with_unticked_boxes_builds_again_from_its_file() {
    let s: Settings = with_off(Settings::default(), &MINOR);
    let (g, rf): (Generated, crate::race::RaceFile) = crate::race::generate(&s, "race places", &GenOpts::default()).unwrap();
    assert_eq!(rf.settings_string, s.encode().unwrap());
    let again: crate::settings::seed::SeedFile = crate::race::make(&rf).unwrap();
    assert_eq!(again, g.seed_file);
}

#[test]
fn the_settings_string_grows_by_a_few_characters_per_unticked_box() {
    let base: usize = Settings::default().encode().unwrap().len();
    let all: Vec<&str> = BOXES.iter().map(|b| b.0).collect();
    let one: usize = with_off(Settings::default(), &["pots"]).encode().unwrap().len();
    let minor: usize = with_off(Settings::default(), &MINOR).encode().unwrap().len();
    let every: usize = with_off(Settings::default(), &all).encode().unwrap().len();
    println!("settings string: default {base}, one box unticked {one}, nine minor boxes unticked {minor}, all nineteen unticked {every}");
    assert!(one - base <= 12 && minor - base <= 30 && every - base <= 50);
}

fn all_names() -> Vec<String> {
    BOXES.iter().map(|b| b.0.to_string()).collect()
}

#[test]
fn the_default_settings_string_is_the_one_without_the_setting() {
    let real: &crate::settings::model::Schema = crate::settings::schema();
    let mut old: crate::settings::model::Schema = real.clone();
    old.settings.retain(|s| s.id != SETTING);
    let t: String = Settings::default().encode().unwrap();
    assert_eq!(t, old.encode(&old.defaults()).unwrap());
    assert_eq!(Settings::default().items(SETTING).unwrap(), all_names().as_slice());
    let back: Settings = Settings::decode(&t).unwrap().settings;
    assert_eq!(back.items(SETTING).unwrap(), all_names().as_slice());
}

#[test]
fn unticked_boxes_survive_the_settings_string() {
    let s: Settings = with_off(Settings::default(), &["pots", "hives"]);
    let t: String = s.encode().unwrap();
    assert_ne!(t, Settings::default().encode().unwrap());
    let l: crate::settings::Loaded = Settings::decode(&t).unwrap();
    assert!(l.warnings.is_empty());
    assert_eq!(l.settings, s);
    let mut bad: Vec<String> = Vec::new();
    assert_eq!(read(&l.settings, &mut bad).off, vec!["pots", "hives"]);
    assert!(bad.is_empty());
}

#[test]
fn every_box_unticked_reads_back_as_none_ticked() {
    let all: Vec<&str> = BOXES.iter().map(|b| b.0).collect();
    let s: Settings = with_off(Settings::default(), &all);
    let l: crate::settings::Loaded = Settings::decode(&s.encode().unwrap()).unwrap();
    assert!(l.settings.items(SETTING).unwrap().is_empty());
    assert_eq!(read(&l.settings, &mut Vec::new()).off.len(), BOXES.len());
}

#[test]
fn json_settings_read_the_boxes() {
    let none: crate::settings::Loaded = Settings::from_json(&crate::json::parse("{\"progression_places\": []}").unwrap()).unwrap();
    assert!(none.settings.items(SETTING).unwrap().is_empty());
    let some: crate::settings::Loaded = Settings::from_json(&crate::json::parse("{\"progression_places\": [\"chests\", \"pots\"]}").unwrap()).unwrap();
    assert_eq!(some.settings.items(SETTING).unwrap(), ["chests".to_string(), "pots".to_string()].as_slice());
    let missing: crate::settings::Loaded = Settings::from_json(&crate::json::parse("{}").unwrap()).unwrap();
    assert_eq!(missing.settings.items(SETTING).unwrap(), all_names().as_slice());
    let s: Settings = with_off(Settings::default(), &["grass"]);
    let again: crate::settings::Loaded = Settings::from_json(&crate::json::parse(&s.to_json().to_string()).unwrap()).unwrap();
    assert_eq!(again.settings, s);
}

#[test]
fn presets_leave_every_box_ticked() {
    for p in crate::settings::presets::builtin().unwrap() {
        let s: Settings = p.apply(&Settings::default()).unwrap();
        assert_eq!(s.items(SETTING).unwrap(), all_names().as_slice(), "{}", p.id);
    }
}

const SHUFFLES: [&str; 15] = [
    "shuffle_rewards",
    "shuffle_boss_hearts",
    "shuffle_songs",
    "shuffle_dungeon_rewards",
    "shuffle_cows",
    "shuffle_merchants",
    "shuffle_pots",
    "shuffle_crates",
    "shuffle_rocks",
    "shuffle_grass",
    "shuffle_beehives",
    "shuffle_shops",
    "shuffle_skulltulas",
    "shuffle_freestanding_items",
    "plant_beans",
];

fn reads_open(d: &Data, s: &Settings, seed: &str) -> Vec<String> {
    let pr: Prep = prepare(d, s, seed, &[]).unwrap();
    let d2: &Data = pr.owned.as_ref().unwrap_or(d);
    let keys: Vec<ItemId> = ["Bomb Bag", "Zeldas Lullaby", "Kokiri Emerald"].iter().map(|n| pr.w.item(n).unwrap()).collect();
    let mut bad: Vec<String> = Vec::new();
    for (id, _, _) in BOXES {
        let real: bool = pr.pk.free.iter().any(|l| boxes_of(d2, &pr.w.locs[*l].name) == [id] && keys.iter().any(|k| allowed(d2, &pr.w, &pr.p, *k, *l)));
        if real != is_open(s, id) {
            bad.push(format!("{id}: the page says {}, the seed has {}", is_open(s, id), real));
        }
    }
    bad
}

fn sweep_open(base: Settings, name: &str) {
    let d: Data = Data::load().unwrap();
    let mut runs: usize = 0;
    let mut bad: Vec<String> = Vec::new();
    let mut try_one = |s: Settings, what: String| {
        let Ok(s) = s.finish() else {
            return;
        };
        if prepare(&d, &s, "open", &[]).is_err() {
            return;
        }
        runs += 1;
        bad.extend(reads_open(&d, &s, "open").into_iter().map(|b| format!("{name} {what}: {b}")));
    };
    try_one(base.clone(), "as it is".to_string());
    for m in ["beans", "no_beans", "all"] {
        let mut s: Settings = with(base.clone(), "shuffle_merchants", m);
        s.set("plant_beans", Value::Bool(true)).unwrap();
        try_one(s, format!("plant_beans on, shuffle_merchants = {m}"));
    }
    for k in SHUFFLES {
        let st: &Setting = crate::settings::schema().get(k).unwrap();
        let vals: Vec<Value> = match st.kind {
            crate::settings::model::Kind::Toggle => vec![Value::Bool(true), Value::Bool(false)],
            _ => st.choices.iter().map(|c| Value::s(&c.id)).collect(),
        };
        for v in vals {
            let mut s: Settings = base.clone();
            if s.set(k, v.clone()).is_ok() {
                try_one(s, format!("{k} = {v:?}"));
            }
        }
    }
    println!("{name}: {runs} settings checked");
    assert!(runs > 20, "{name}: only {runs} settings could be prepared");
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn a_box_reads_ticked_exactly_when_a_place_of_it_is_shuffled_from_the_defaults() {
    sweep_open(Settings::default(), "defaults");
}

#[test]
fn a_box_reads_ticked_exactly_when_a_place_of_it_is_shuffled_from_nothing_shuffled() {
    let mut s: Settings = with(Settings::default(), "shuffle_rewards", "off");
    s.set("shuffle_boss_hearts", Value::Bool(false)).unwrap();
    sweep_open(s, "nothing");
}

#[test]
fn a_box_reads_ticked_exactly_when_a_place_of_it_is_shuffled_from_everything() {
    sweep_open(everything_with(false), "everything");
}

#[test]
fn the_open_table_names_every_box_in_order_and_only_real_settings_and_values() {
    assert_eq!(OPEN.iter().map(|o| o.id).collect::<Vec<_>>(), BOXES.iter().map(|b| b.0).collect::<Vec<_>>());
    let sch: &crate::settings::Schema = crate::settings::schema();
    for o in &OPEN {
        assert_eq!(o.any.is_empty(), o.why.is_empty(), "{}", o.id);
        for (on, vs) in o.any.iter().flat_map(|a| a.iter()) {
            let st: &Setting = sch.get(on).unwrap_or_else(|| panic!("{} needs {on}, which is not a setting", o.id));
            for v in *vs {
                match st.kind {
                    crate::settings::model::Kind::Toggle => assert_eq!(*v, "on", "{on}"),
                    _ => assert!(st.choice_index(v).is_some(), "{} needs {on} = {v}, which is not a choice", o.id),
                }
            }
        }
    }
}

#[test]
fn the_always_open_boxes_are_the_ones_with_no_condition() {
    let none: Vec<&str> = OPEN.iter().filter(|o| o.any.is_empty()).map(|o| o.id).collect();
    assert_eq!(none, ["chests", "hearts", "loose"]);
}

#[test]
fn the_default_stored_value_is_every_box_so_a_shuffle_turned_on_later_is_ticked() {
    let d: Data = Data::load().unwrap();
    let s: Settings = with(Settings::default(), "shuffle_pots", "all");
    assert!(read(&s, &mut Vec::new()).all());
    let pr: Prep = prepare(&d, &s, "pots-on", &[]).unwrap();
    assert!(pr.p.places.all());
    let d2: &Data = pr.owned.as_ref().unwrap_or(&d);
    let bomb_bag: ItemId = pr.w.item("Bomb Bag").unwrap();
    let pots: Vec<LocId> = pr.pk.free.iter().copied().filter(|l| box_of(d2, &pr.w.locs[*l].name).is_ok_and(|b| b == "pots")).collect();
    assert!(!pots.is_empty());
    assert!(pots.iter().any(|l| allowed(d2, &pr.w, &pr.p, bomb_bag, *l)), "no pot takes a Key Item with the box untouched");
}

#[test]
fn the_dump_carries_the_conditions_of_the_boxes_that_have_one() {
    let ps: Vec<crate::settings::presets::Preset> = crate::settings::presets::builtin().unwrap();
    let j: crate::json::Json = crate::settings::export::schema_json(crate::settings::schema(), &ps);
    let s: &crate::json::Json = j.get("settings").and_then(|x| x.as_arr()).unwrap().iter().find(|s| s.get("id").and_then(|x| x.as_str()) == Some(SETTING)).unwrap();
    let cs: &[crate::json::Json] = s.get("choices").and_then(|x| x.as_arr()).unwrap();
    for (c, o) in cs.iter().zip(OPEN.iter()) {
        assert_eq!(c.get("needs").is_some(), !o.any.is_empty(), "{}", o.id);
        assert_eq!(c.get("why").and_then(|x| x.as_str()).unwrap_or(""), o.why, "{}", o.id);
        let group: &str = GROUPS.iter().find(|g| g.1.contains(&o.id)).unwrap().0;
        assert_eq!(c.get("group").and_then(|x| x.as_str()), Some(group), "{}", o.id);
    }
    let pots: &crate::json::Json = &cs[13];
    assert_eq!(pots.get("needs").unwrap().to_string(), "[[{\"on\":\"shuffle_pots\",\"in\":[\"overworld\",\"dungeons\",\"all\"]}]]");
}

#[test]
fn the_wording_says_key_items_and_never_progression_items() {
    let st: &Setting = crate::settings::schema().get(SETTING).unwrap();
    assert_eq!(st.label, "Key Item Locations");
    assert!(st.tip.ends_with("Places that aren't shuffled are greyed out."), "{}", st.tip);
    assert!(st.tip.contains("Key Items are the items you may need to beat the game"));
    let all: String = format!("{} {} {}", st.label, st.tip, Opts { off: vec!["pots"], ..Opts::default() }.note().unwrap());
    assert!(!all.to_lowercase().contains("progression"), "{all}");
}

#[test]
fn the_spoiler_words_name_the_box_and_say_key_or_junk() {
    let d: Data = Data::load().unwrap();
    let o: Opts = Opts { need: ["KF Midos Top Left Chest".to_string()].into_iter().collect(), ..Opts::default() };
    assert_eq!(item_kind(&o, "KF Midos Top Left Chest"), KEY);
    assert_eq!(item_kind(&o, "KF Midos Top Right Chest"), JUNK);
    assert_eq!(item_kind(&Opts::default(), "KF Midos Top Left Chest"), JUNK);
    assert_eq!(place_label(&d, "KF Midos Top Left Chest"), "Chests");
    assert_eq!(place_label(&d, "Kak Granny Buy Blue Potion"), "Merchants");
    assert_eq!(place_label(&d, "Not A Place At All"), NOT_SHUFFLED);
    for b in BOXES {
        assert_ne!(b.1, NOT_SHUFFLED);
    }
}

#[test]
fn an_enemy_check_is_in_the_enemies_box_and_in_no_other() {
    let d: Data = Data::load().unwrap();
    for n in ["Hyrule Field Enemy 12", "Dodongos Cavern Lobby Enemy 3", "Test Enemy 1"] {
        assert_eq!(boxes_of(&d, n), ["enemies"], "{n}");
        assert_eq!(box_of(&d, n).unwrap(), "enemies");
        assert_eq!(place_label(&d, n), "Enemies");
    }
    let o: Opts = Opts { off: vec!["enemies"], ..Opts::default() };
    assert!(o.is_off(&d, "Hyrule Field Enemy 12") && !o.is_off(&d, "Kak Granny Buy Blue Potion"));
    assert_eq!(OPEN.iter().find(|x| x.id == "enemies").unwrap().any.len(), 1);
}

#[test]
fn the_settings_dump_lists_the_boxes_all_ticked() {
    let ps: Vec<crate::settings::presets::Preset> = crate::settings::presets::builtin().unwrap();
    let j: String = crate::settings::export::schema_json(crate::settings::schema(), &ps).to_string();
    let at: usize = j.find("\"id\":\"progression_places\"").expect("the dump has the setting");
    let row: &str = &j[at..];
    let end: usize = row.find("\"num\"").map_or(row.len().min(6000), |n| n + 6000).min(row.len());
    for b in BOXES {
        assert!(row[..end].contains(&format!("\"{}\"", b.0)), "{}", b.0);
    }
}

const NO_CHESTS: &str = "OOTRR1-BEAQGJQBAETQCAJTAEAUCAIBJYAQEVQBANLQCA3JAEAIOAIBACVQCAIBYYCQUCIAAIBQIBIIBEFAYK3P";

fn no_chests(add: &[&str]) -> Settings {
    let mut s: Settings = Settings::decode(NO_CHESTS).unwrap().settings;
    let mut on: Vec<String> = s.items(SETTING).unwrap().to_vec();
    on.extend(add.iter().map(|a| a.to_string()));
    s.set(SETTING, Value::Set(on)).unwrap();
    s
}

fn made(d: &Data, s: &Settings) -> Res<Generated> {
    generate_data(d, s, "kip", &GenOpts { extras: true, ..GenOpts::default() })
}

fn only(s: &Settings, on: &[&str]) -> Settings {
    let mut s: Settings = s.clone();
    s.set(SETTING, Value::Set(on.iter().map(|x| x.to_string()).collect())).unwrap();
    s
}

fn user_case(s: &Settings, what: &str) {
    let d: Data = Data::load().unwrap();
    let g: Generated = made(&d, s).unwrap_or_else(|e| panic!("{what}: {e}"));
    let (bad, kept): (Vec<String>, usize) = faults(&d, s, "kip").unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(bad.is_empty(), "{what}: {bad:?}");
    let note: Option<&str> = g.report.lines().find(|l| l.contains("can't go in any ticked place"));
    println!("{what}: builds, {} needed places, {kept} needed items stay in their usual unticked place. {note:?}", g.places.need.len());
    assert_eq!(kept > 0, note.is_some(), "{what}: {note:?}");
}

#[test]
fn the_users_pots_rocks_and_grass_seed_builds() {
    let s: Settings = no_chests(&[]);
    println!("ticked: {:?}", s.items(SETTING).unwrap());
    user_case(&s, "pots, rocks and grass");
}

#[test]
fn the_users_seed_with_only_pots_ticked_builds() {
    user_case(&only(&no_chests(&[]), &["pots"]), "pots only");
}

#[test]
fn the_users_seed_with_only_rocks_ticked_builds() {
    user_case(&only(&no_chests(&[]), &["rocks"]), "rocks only");
}

#[test]
fn the_users_seed_with_only_grass_ticked_builds() {
    user_case(&only(&no_chests(&[]), &["grass"]), "grass only");
}

#[test]
fn the_needed_places_are_the_playthrough_rows() {
    let d: Data = Data::load().unwrap();
    need_matches_the_playthrough(&d, &no_chests(&[]), "kip");
    need_matches_the_playthrough(&d, &with_off(everything(), &MINOR), "pp-1");
}

#[test]
fn unplaceable_key_items_land_in_random_chests_instead_of_vanilla() {
    let d: Data = Data::load().unwrap();
    let s: Settings = only(&no_chests(&[]), &["pots"]);
    let mut spots: BS<String> = BS::new();
    for seed in ["rc-1", "rc-2", "rc-3", "rc-4"] {
        let g: Generated = generate_data(&d, &s, seed, &GenOpts::default()).unwrap();
        let loc: &str = g.seed_file.placements.iter().find(|(_, i)| i.as_str() == "Rutos Letter").unwrap().0;
        assert_eq!(box_of(&d, loc).unwrap(), "chests", "{seed}: Rutos Letter landed at {loc}");
        assert_ne!(loc, "LH Ruto's Letter", "{seed}: Rutos Letter stayed vanilla");
        spots.insert(loc.to_string());
    }
    assert!(spots.len() >= 2, "Rutos Letter should move across random chests: {spots:?}");
}

#[test]
fn the_places_note_names_key_items_that_go_in_random_chests() {
    let d: Data = Data::load().unwrap();
    let w: String = page::places(&d, &no_chests(&[]), &[]).warning;
    println!("{w}");
    assert!(w.starts_with("Some Key Items can't go in any ticked place, so they go in random chests instead: ") || w.starts_with("One Key Item can't go in any ticked place, so it goes in a random chest instead: "), "{w}");
    assert!(!w.contains("Needs at least"), "{w}");
    assert_eq!(page::places(&d, &no_chests(&["chests"]), &[]).warning, "");
    assert_eq!(page::places(&d, &Settings::default(), &[]).warning, "");
}

#[test]
fn the_shortfall_text_says_how_many_more_locations_are_needed() {
    assert_eq!(short(&Tally { open: 5, need: 5 }), None);
    assert_eq!(short(&Tally { open: 4, need: 5 }).unwrap(), "Needs at least 1 more location");
    assert_eq!(short(&Tally { open: 37, need: 88 }).unwrap(), "Needs at least 51 more locations");
    assert_eq!(short(&Tally { open: 0, need: 88 }).unwrap(), "Needs at least 88 more locations");
}

#[test]
fn the_tick_advice_names_boxes_by_their_labels() {
    let s: Stuck = Stuck { chest: Vec::new(), names: vec!["A".into(), "B".into(), "C".into(), "D".into()], boxes: vec!["chests", "givers"] };
    assert_eq!(s.names_text(), "A, B, C and others");
    assert_eq!(s.tick_text(), "Tick each of these in Key Item Locations to let them move: Chests, Quest givers and minigames.");
    assert_eq!(s.text(), "Some Key Items can't go in any ticked place, so they stay in their usual places: A, B, C and others. Tick each of these in Key Item Locations to let them move: Chests, Quest givers and minigames.");
    let one: Stuck = Stuck { chest: Vec::new(), names: vec!["A".into()], boxes: vec!["givers"] };
    assert_eq!(one.names_text(), "A");
    assert_eq!(one.tick_text(), "Tick Quest givers and minigames in Key Item Locations to let it move.");
    assert_eq!(one.text(), "One Key Item can't go in any ticked place, so it stays in its usual place: A. Tick Quest givers and minigames in Key Item Locations to let it move.");
    let none: Stuck = Stuck { chest: Vec::new(), names: vec!["A".into(), "B".into()], boxes: Vec::new() };
    assert_eq!(none.text(), "Some Key Items can't go in any ticked place, so they stay in their usual places: A and B.");
    let ch: Stuck = Stuck { chest: vec!["Rutos Letter".into()], names: Vec::new(), boxes: Vec::new() };
    assert_eq!(ch.text(), "One Key Item can't go in any ticked place, so it goes in a random chest instead: Rutos Letter.");
}
