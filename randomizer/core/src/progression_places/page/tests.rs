use super::*;
use crate::progression_places::tests::{everything, everything_with};
use crate::progression_places::{GROUPS, SETTING};
use crate::slice::generate::{generate_data, prepare, GenOpts, Prep};

const SEEDS: [&str; 3] = ["pp-1", "pp-2", "pp-3"];
const MINOR: [&str; 9] = ["pots", "crates", "rocks", "grass", "hives", "loose", "cows", "scrubs", "merchants"];
const VANILLA_KEYS: [(&str, &str); 5] = [
    ("shuffle_chests", "off"),
    ("shuffle_smallkeys", "vanilla"),
    ("shuffle_bosskeys", "vanilla"),
    ("shuffle_mapcompass", "vanilla"),
    ("shuffle_ganon_bosskey", "vanilla"),
];

fn with(mut s: Settings, k: &str, v: &str) -> Settings {
    s.set(k, Va::s(v)).unwrap();
    s
}

fn turned(mut s: Settings, k: &str, on: bool) -> Settings {
    s.set(k, Va::Bool(on)).unwrap();
    s
}

fn without(mut s: Settings, off: &[&str]) -> Settings {
    let on: Vec<String> = BOXES.iter().map(|b| b.0).filter(|b| !off.contains(b)).map(|b| b.to_string()).collect();
    s.set(SETTING, Va::Set(on)).unwrap();
    s
}

fn keys_at_home() -> Settings {
    VANILLA_KEYS.iter().fold(Settings::default(), |s, (k, v)| with(s, k, v))
}

fn of<'a>(p: &'a PagePlaces, id: &str) -> &'a PlaceBox {
    p.boxes.iter().find(|b| b.id == id).unwrap()
}

fn noted(p: &PagePlaces, id: &str) -> String {
    let base: &str = BOXES.iter().find(|b| b.0 == id).unwrap().2;
    let tip: &str = &of(p, id).tip;
    assert!(tip.starts_with(base), "{id}: {tip}");
    tip[base.len()..].trim_start().to_string()
}

fn open_row(id: &str) -> &'static Open {
    OPEN.iter().find(|o| o.id == id).unwrap()
}

fn shut(s: &Settings, id: &str) -> (String, Option<&'static str>) {
    assert!(!is_open(s, id), "{id} is open");
    closed(s, open_row(id))
}

fn page_name(id: &str) -> String {
    match control(id).and_then(|c| c.view) {
        Some(v) => v.label.to_string(),
        None => schema().get(id).unwrap().label.clone(),
    }
}

#[test]
fn a_box_named_after_a_setting_reads_as_the_page_names_it() {
    for (id, setting) in [
        ("boss_hearts", "shuffle_boss_hearts"),
        ("rewards", "shuffle_dungeon_rewards"),
        ("skulltulas", "shuffle_skulltulas"),
        ("rocks", "shuffle_rocks"),
        ("loose", "shuffle_freestanding_items"),
    ] {
        let label: &str = BOXES.iter().find(|b| b.0 == id).unwrap().1;
        assert_eq!(label, page_name(setting), "{id}");
    }
}

#[test]
fn the_groups_hold_each_box_once_and_their_settings_sit_on_the_named_pages() {
    let mut seen: Vec<&str> = GROUPS.iter().flat_map(|g| g.1.iter().copied()).collect();
    seen.sort_unstable();
    let mut all: Vec<&str> = BOXES.iter().map(|b| b.0).collect();
    all.sort_unstable();
    assert_eq!(seen, all);
    let st: &Setting = schema().get(SETTING).unwrap();
    for (group, ids) in GROUPS {
        for id in ids {
            let c: &crate::settings::model::Choice = st.choices.iter().find(|c| c.id == *id).unwrap();
            assert_eq!(c.group, group, "{id}");
            let pages: Vec<&str> = open_row(id).any.iter().flat_map(|a| a.iter()).filter(|n| n.0 != "plant_beans").filter_map(|n| control(n.0)).map(|c| c.page.id).collect();
            match group {
                "Always shuffled" => assert!(pages.is_empty(), "{id}: {pages:?}"),
                "From the Shuffle and Dungeons pages" => {
                    assert!(pages.iter().all(|p| *p == "locations" || *p == "dungeon"), "{id}: {pages:?}");
                    assert!(!pages.is_empty() || *id == "scrubs", "{id}");
                }
                _ => {
                    assert!(pages.iter().all(|p| *p == "experimental"), "{id}: {pages:?}");
                    assert!(!pages.is_empty() || *id == "loose", "{id}");
                }
            }
        }
    }
    assert_eq!(control("shuffle_freestanding_items").unwrap().page.id, "experimental");
    assert_eq!(control("shuffle_scrubs_a").unwrap().page.id, "locations");
    assert!(control("shuffle_rewards").is_none() && control("shuffle_boss_hearts").is_none() && control("shuffle_chests").is_none());
}

#[test]
fn every_closed_box_says_how_to_open_it_from_the_defaults() {
    let s: Settings = Settings::default();
    let want: [(&str, &str, &str); 11] = [
        ("shops", "shuffle_shops", "Shop deals aren't shuffled. Set Shopsanity to 1 Item or more, on the Shuffle page."),
        ("songs", "shuffle_songs", "Songs aren't shuffled. Turn on Songs, on the Shuffle page."),
        ("rewards", "shuffle_dungeon_rewards", "Dungeon Rewards aren't shuffled. Turn on Dungeon Rewards, on the Dungeons page."),
        ("cows", "shuffle_cows", "Cows aren't shuffled. Turn on Shuffle Cows, on the Shuffle page."),
        ("merchants", "shuffle_merchants", "Merchants aren't shuffled. Set Shuffle Merchants to All But Beans, on the Shuffle page."),
        ("pots", "shuffle_pots", "Pots aren't shuffled. Turn on Pots, on this page."),
        ("crates", "shuffle_crates", "Crates aren't shuffled. Turn on Crates, on this page."),
        ("rocks", "shuffle_rocks", "Small Rocks aren't shuffled. Set Small Rocks to Overworld only or Everywhere, on this page."),
        ("grass", "shuffle_grass", "Grass isn't shuffled. Turn on Grass, on this page."),
        ("hives", "shuffle_beehives", "Beehives aren't shuffled. Turn on Beehives, on this page."),
        ("enemies", "shuffle_enemy_items", "Enemy items aren't shuffled. Turn on Shuffle Enemy Items, on this page."),
    ];
    let shut_ids: Vec<&str> = BOXES.iter().map(|b| b.0).filter(|id| !is_open(&s, id)).collect();
    assert_eq!(shut_ids, want.iter().map(|w| w.0).collect::<Vec<_>>());
    for (id, goto, tip) in want {
        assert_eq!(shut(&s, id), (tip.to_string(), Some(goto)), "{id}");
    }
}

#[test]
fn a_closed_box_with_no_switch_on_the_page_says_so_and_goes_nowhere() {
    let s: Settings = turned(with(Settings::default(), "shuffle_rewards", "off"), "shuffle_boss_hearts", false);
    let story: &str = "Story and NPC rewards aren't shuffled.";
    for (id, why) in [
        ("boss_hearts", "Boss Heart Containers aren't shuffled."),
        ("givers", story),
        ("fairies", story),
        ("scrubs", story),
        ("cows", "Cows aren't shuffled."),
        ("rewards", "Dungeon Rewards aren't shuffled."),
        ("merchants", "Merchants aren't shuffled."),
    ] {
        assert_eq!(shut(&s, id), (format!("{why} The page has no switch for it. A preset or Reset all puts it back."), None), "{id}");
    }
    assert_eq!(shut(&s, "skulltulas"), ("Gold Skulltulas aren't shuffled. Turn on Gold Skulltulas, on the Shuffle page.".to_string(), Some("shuffle_skulltulas")));
}

#[test]
fn the_merchants_tip_follows_skip_planting_beans() {
    let beans: Settings = turned(Settings::default(), "plant_beans", true);
    assert_eq!(shut(&beans, "merchants"), ("Merchants aren't shuffled. Turn on Shuffle Merchants, on the Shuffle page.".to_string(), Some("shuffle_merchants")));
    assert!(is_open(&with(beans, "shuffle_merchants", "beans"), "merchants"));
    let no_beans: Settings = with(Settings::default(), "shuffle_merchants", "beans");
    assert_eq!(shut(&no_beans, "merchants").0, "Merchants aren't shuffled. Set Shuffle Merchants to All But Beans, on the Shuffle page.");
}

#[test]
fn no_preset_changes_the_settings_the_page_has_no_switch_for() {
    for p in crate::settings::presets::builtin().unwrap() {
        assert!(!p.values.iter().any(|v| v.0 == "shuffle_rewards" || v.0 == "shuffle_boss_hearts"), "{}", p.id);
    }
    let s: Settings = Settings::default();
    assert!(s.text("shuffle_rewards").unwrap() == "supported" && s.flag("shuffle_boss_hearts").unwrap());
}

fn matches_census(d: &Data, s: &Settings) -> PagePlaces {
    let got: PagePlaces = places(d, s, &[]);
    let pr: Prep = prepare(d, s, SEEDS[0], &[]).unwrap();
    let d2: &Data = pr.owned.as_ref().unwrap_or(d);
    assert_eq!(got.boxes.iter().map(|b| b.id).collect::<Vec<_>>(), BOXES.iter().map(|b| b.0).collect::<Vec<_>>());
    for b in &got.boxes {
        let seen: usize = pr.pk.free.iter().map(|l| &pr.w.locs[*l].name).filter(|n| !pr.p.excluded.contains(n) && box_of(d2, n).is_ok_and(|x| x == b.id)).count();
        assert_eq!(b.count, Some(if is_open(s, b.id) { seen } else { 0 }), "{}", b.id);
        assert!(!is_open(s, b.id) || b.goto.is_none(), "{}", b.id);
    }
    got
}

#[test]
fn the_default_counts_and_notes_match_the_census() {
    let d: Data = Data::load().unwrap();
    let got: PagePlaces = matches_census(&d, &Settings::default());
    assert_eq!(got.warning, "");
    assert_eq!(got.boxes.iter().filter_map(|b| b.count).sum::<usize>(), 245);
    for (id, n) in [("chests", 173), ("hearts", 15), ("boss_hearts", 8), ("loose", 1), ("skulltulas", 5), ("scrubs", 1)] {
        assert_eq!(of(&got, id).count, Some(n), "{id}");
    }
    assert_eq!(noted(&got, "chests"), "");
    assert_eq!(noted(&got, "boss_hearts"), "");
    assert_eq!(noted(&got, "givers"), "");
    assert_eq!(noted(&got, "hearts"), "Freestanding Items is off, but Pieces of Heart on the ground are always shuffled.");
    assert_eq!(noted(&got, "loose"), "Freestanding Items is off, but Ruto's Letter in Lake Hylia is still shuffled.");
    assert_eq!(noted(&got, "skulltulas"), "Gold Skulltulas is off, but the 5 Skulltula House rewards are still shuffled.");
    assert_eq!(noted(&got, "scrubs"), "Shuffle Scrubs is off, but the Hyrule Field grotto scrub is still shuffled.");
}

#[test]
fn the_counts_with_everything_shuffled_match_the_census() {
    let d: Data = Data::load().unwrap();
    for silver in [false, true] {
        let got: PagePlaces = matches_census(&d, &everything_with(silver));
        assert_eq!(got.warning, "");
        assert_eq!(noted(&got, "chests"), if silver { SILVER_PIN } else { "" });
        for id in ["hearts", "skulltulas", "scrubs", "loose"] {
            assert_eq!(noted(&got, id), "", "{id}");
        }
    }
}

#[test]
fn with_chest_shuffle_off_the_note_counts_the_chests_still_shuffled() {
    let d: Data = Data::load().unwrap();
    let got: PagePlaces = matches_census(&d, &keys_at_home());
    assert_eq!(of(&got, "chests").count, Some(2));
    assert_eq!(noted(&got, "chests"), "Chest shuffle is off, but 2 Piece of Heart chests are still shuffled.");
    let one: Option<String> = note(&d, &keys_at_home(), "chests", true, &[crate::slice::pickups::HELD[0].0]);
    assert_eq!(one.unwrap(), "Chest shuffle is off, but 1 Piece of Heart chest is still shuffled.");
    let mine: PagePlaces = places(&d, &with(Settings::default(), "shuffle_chests", "off"), &[]);
    let said: String = noted(&mine, "chests");
    println!("chests off, other keys at their defaults: {:?} places, {said:?}, warning {:?}", of(&mine, "chests").count, mine.warning);
    let unticked: PagePlaces = places(&d, &without(keys_at_home(), &["chests"]), &[]);
    assert_eq!(noted(&unticked, "chests"), "");
}

#[test]
fn the_notes_read_right_for_one_and_for_many() {
    let d: Data = Data::load().unwrap();
    let s: Settings = Settings::default();
    let off: Settings = with(Settings::default(), "shuffle_chests", "off");
    let say = |s: &Settings, id: &str, here: &[&str]| note(&d, s, id, true, here).unwrap();
    assert_eq!(say(&off, "chests", &["KF Midos Top Left Chest", "KF Midos Top Right Chest", GROTTO]), "Chest shuffle is off, but 3 chests are still shuffled.");
    assert_eq!(say(&off, "chests", &["KF Midos Top Left Chest"]), "Chest shuffle is off, but 1 chest is still shuffled.");
    assert_eq!(say(&s, "skulltulas", &["a"]), "Gold Skulltulas is off, but 1 Skulltula House reward is still shuffled.");
    assert_eq!(say(&s, "scrubs", &["a"]), "Shuffle Scrubs is off, but 1 Business Scrub is still shuffled.");
    assert_eq!(say(&s, "scrubs", &[GROTTO, "a", "b"]), "Shuffle Scrubs is off, but 3 Business Scrubs are still shuffled.");
    assert_eq!(say(&s, "loose", &[LETTER, "Bottom of the Well Freestanding Key"]), "Freestanding Items is off, but 2 of these places are still shuffled: Ruto's Letter in Lake Hylia and 1 small key.");
    assert_eq!(say(&s, "loose", &["Bottom of the Well Freestanding Key"]), "Freestanding Items is off, but 1 of these places is still shuffled: 1 small key.");
    assert_eq!(note(&d, &s, "scrubs", false, &[GROTTO]), None);
    assert_eq!(note(&d, &s, "scrubs", true, &[]), None);
    for id in ["boss_hearts", "givers", "fairies", "songs", "rewards", "cows", "merchants", "pots"] {
        assert_eq!(note(&d, &s, id, true, &["a"]), None, "{id}");
    }
}

fn pinned_note(d: &Data, on: Settings, off: Settings, id: &str, said: &str) {
    for s in [on.clone(), without(on, &[id])] {
        let got: String = noted(&places(d, &s, &[]), id);
        assert!(got.split("\n\n").any(|x| x == said), "{id}: {got:?}");
    }
    for s in [off.clone(), without(off, &[id])] {
        let got: PagePlaces = places(d, &s, &[]);
        assert!(of(&got, id).count.is_some_and(|n| n > 0), "{id} is not open or not counted");
        assert!(got.boxes.iter().all(|b| !b.tip.contains(said)), "{id}");
    }
}

#[test]
fn songs_on_song_spots_are_noted_on_the_songs_box() {
    let d: Data = Data::load().unwrap();
    let on: Settings = with(Settings::default(), "shuffle_songs", "own");
    let off: Settings = with(Settings::default(), "shuffle_songs", "anywhere");
    pinned_note(&d, on, off, "songs", "Songs is on Song locations, so songs stay on song spots, ticked or not.");
}

#[test]
fn rewards_at_the_end_of_dungeons_are_noted_on_their_box() {
    let d: Data = Data::load().unwrap();
    let on: Settings = with(Settings::default(), "shuffle_dungeon_rewards", "dungeons");
    let off: Settings = with(Settings::default(), "shuffle_dungeon_rewards", "anywhere");
    pinned_note(&d, on, off, "rewards", "Dungeon Rewards is on End of dungeons, so Stones and Medallions stay at the end of dungeons, ticked or not.");
}

#[test]
fn the_boss_key_on_the_light_arrows_cutscene_is_noted_on_quest_givers() {
    let d: Data = Data::load().unwrap();
    let on: Settings = with(Settings::default(), "shuffle_ganon_bosskey", crate::lacs_key::VALUE);
    let off: Settings = with(Settings::default(), "shuffle_ganon_bosskey", "vanilla");
    pinned_note(&d, on, off, "givers", "Ganon's Boss Key still goes to the Light Arrows cutscene, ticked or not.");
}

#[test]
fn silver_rupees_in_chests_are_noted_on_the_chests_box() {
    let d: Data = Data::load().unwrap();
    let on: Settings = turned(Settings::default(), "shuffle_silver_rupees", true);
    let said: &str = "Silver Rupees still go into their chests, ticked or not.";
    pinned_note(&d, on.clone(), Settings::default(), "chests", said);
    let p: Plan = plan(&on).unwrap();
    assert!(pins(&d, &p, &[]).iter().all(|x| x.1 != said));
}

#[test]
fn silver_rupee_spots_are_listed_while_freestanding_items_is_off() {
    let d: Data = Data::load().unwrap();
    let s: Settings = turned(Settings::default(), "shuffle_silver_rupees", true);
    let got: PagePlaces = matches_census(&d, &s);
    let n: usize = of(&got, "loose").count.unwrap();
    let said: String = noted(&got, "loose");
    println!("{said}");
    assert!(said.starts_with(&format!("Freestanding Items is off, but {n} of these places are still shuffled: Ruto's Letter in Lake Hylia")), "{said}");
    assert!(said.contains("silver rupee spot"), "{said}");
}

#[test]
fn random_shopsanity_shows_the_most_deals_ticked_or_not() {
    let d: Data = Data::load().unwrap();
    let s: Settings = with(Settings::default(), "shuffle_shops", "random");
    let got: PagePlaces = places(&d, &s, &[]);
    let n: usize = of(&got, "shops").count.unwrap();
    let eight: PagePlaces = places(&d, &with(Settings::default(), "shuffle_shops", "deals_8"), &[]);
    let four: PagePlaces = places(&d, &with(Settings::default(), "shuffle_shops", "deals_4"), &[]);
    assert_eq!(Some(n), of(&eight, "shops").count);
    assert!(n > of(&four, "shops").count.unwrap(), "{n}");
    let said: String = format!("Shopsanity is Random, so the number of deals varies from game to game. {n} is the most.");
    assert_eq!(noted(&got, "shops"), said);
    assert_eq!(noted(&places(&d, &without(s.clone(), &["shops"]), &[]), "shops"), said);
    for seed in SEEDS {
        let pr: Prep = prepare(&d, &s, seed, &[]).unwrap();
        assert!(pr.lay.unwrap().deal_count() <= n, "{seed}");
    }
}

#[test]
fn a_plando_item_on_a_shop_shelf_adds_that_place() {
    let d: Data = Data::load().unwrap();
    let s: Settings = with(Settings::default(), "shuffle_shops", "deals_1");
    let p: Plan = plan(&s).unwrap();
    let room: crate::shops::layout::Room = crate::shops::rules::room(&d, &p).unwrap();
    let lay: crate::shops::Layout = crate::shops::layout::of_with(&p.shops, SEED, room, &[]).unwrap().unwrap();
    let shelf: String = lay.places.iter().find(|x| !x.deal).unwrap().loc.clone();
    let plain: usize = of(&places(&d, &s, &[]), "shops").count.unwrap();
    let more: usize = of(&places(&d, &s, &[Entry { location: shelf, item: "Bomb Bag".to_string() }]), "shops").count.unwrap();
    assert_eq!(more, plain + 1);
}

#[test]
fn settings_that_cannot_be_planned_still_give_every_box() {
    let d: Data = Data::load().unwrap();
    let mut s: Settings = without(Settings::default(), &["chests"]);
    s.set("disabled_locations", Va::set(&["No Such Place"])).unwrap();
    let got: PagePlaces = places(&d, &s, &[]);
    assert_eq!(got.boxes.len(), BOXES.len());
    assert!(got.boxes.iter().all(|b| b.count == (!is_open(&s, b.id)).then_some(0)));
    assert_eq!(of(&got, "chests").count, None);
    assert_eq!(of(&got, "pots").count, Some(0));
    assert_eq!(got.warning, "");
    assert_eq!(of(&got, "scrubs").tip, BOXES[10].2);
    assert_eq!(of(&got, "pots").goto, Some("shuffle_pots"));
}

fn warned_means_refused(k: usize) {
    let d: Data = Data::load().unwrap();
    let bases: [Settings; 6] = [
        Settings::default(),
        everything_with(false),
        keys_at_home(),
        with(Settings::default(), "shuffle_shops", "random"),
        with(everything(), "shuffle_shops", "random"),
        with(everything_with(false), "shuffle_entrances", "dungeons"),
    ];
    let base: &Settings = &bases[k];
    let open: Vec<&str> = BOXES.iter().map(|b| b.0).filter(|id| is_open(base, id)).collect();
    let all: Vec<&str> = BOXES.iter().map(|b| b.0).collect();
    let varies: bool = base.text("shuffle_shops").unwrap() == "random" || base.text("shuffle_entrances").unwrap() != "off";
    let sets: [&[&str]; 7] = [&[], &["chests"], &["chests", "givers"], &["chests", "hearts", "boss_hearts", "givers", "fairies"], &MINOR, &open, &all];
    let mut warned: usize = 0;
    for off in sets {
        let s: Settings = without(base.clone(), off);
        let said: String = places(&d, &s, &[]).warning;
        println!("base {k} without {off:?}: {said:?}");
        if said.is_empty() {
            continue;
        }
        warned += 1;
        assert!(!off.is_empty(), "base {k}: {said}");
        let phrase: &str = if varies { "Needs at least " } else { &said };
        let stay: bool = said.starts_with("Some Key Items can't go") || said.starts_with("One Key Item can't go");
        for seed in SEEDS {
            let got: Res<crate::slice::generate::Generated> = generate_data(&d, &s, seed, &GenOpts::default());
            if stay {
                if base.text("shuffle_shops").unwrap() == "random"
                    && let Err(ref e) = got
                {
                    let m: String = e.to_string();
                    assert!(m.starts_with("Needs at least ") || m.contains("Tick more places"), "base {k} without {off:?}, {seed}: noted {said:?}, generation said {m}");
                    continue;
                }
                assert!(got.is_ok(), "base {k} without {off:?}, {seed}: noted {said:?}, generation said {:?}", got.err());
                continue;
            }
            let e: String = got.unwrap_err().to_string();
            assert!(e.starts_with(phrase), "base {k} without {off:?}, {seed}: warned {said:?}, generation said {e}");
        }
    }
    assert!(warned >= 1, "base {k}: only {warned} warnings");
    let none: String = places(&d, &without(base.clone(), &open), &[]).warning;
    assert!(none.starts_with("Needs at least ") && none.ends_with(" more locations"), "base {k}: {none}");
}

parts!(
    warned_means_refused,
    a_warning_means_no_seed_from_the_defaults = 0,
    a_warning_means_no_seed_with_everything = 1,
    a_warning_means_no_seed_with_chests_off = 2,
    a_warning_means_no_seed_with_random_shops = 3,
    a_warning_means_no_seed_with_everything_and_random_shops = 4,
    a_warning_means_no_seed_with_entrances = 5,
);

fn shut_box_counts(k: usize) {
    let d: Data = Data::load().unwrap();
    let id: &str = BOXES[k].0;
    let base: Settings = Settings::default();
    let got: PagePlaces = places(&d, &base, &[]);
    if is_open(&base, id) {
        assert!(of(&got, id).counts.is_empty(), "{id}");
        return;
    }
    let listed: Vec<usize> = of(&got, id).counts.clone();
    assert!(!listed.is_empty(), "{id}");
    assert!(listed.windows(2).all(|w| w[0] < w[1]), "{id}: {listed:?}");
    let mut want: BS<usize> = BS::new();
    for c in combos(open_row(id)) {
        let s: Settings = with_combo(&base, &c).unwrap();
        assert!(is_open(&s, id), "{id} {c:?}");
        let n: usize = of(&places(&d, &s, &[]), id).count.unwrap();
        want.insert(n);
    }
    assert_eq!(listed, want.into_iter().collect::<Vec<usize>>(), "{id}");
    println!("{id}: {listed:?}");
}

parts!(
    shut_box_counts,
    chests_listed_counts = 0,
    shops_listed_counts = 1,
    hearts_listed_counts = 2,
    boss_hearts_listed_counts = 3,
    givers_listed_counts = 4,
    fairies_listed_counts = 5,
    songs_listed_counts = 6,
    rewards_listed_counts = 7,
    skulltulas_listed_counts = 8,
    cows_listed_counts = 9,
    scrubs_listed_counts = 10,
    merchants_listed_counts = 11,
    loose_listed_counts = 12,
    pots_listed_counts = 13,
    crates_listed_counts = 14,
    rocks_listed_counts = 15,
    grass_listed_counts = 16,
    hives_listed_counts = 17,
    enemies_listed_counts = 18,
);

#[test]
fn a_shut_shops_box_says_the_largest_number_is_the_most_under_random() {
    let d: Data = Data::load().unwrap();
    let got: PagePlaces = places(&d, &Settings::default(), &[]);
    assert!(of(&got, "shops").tip.contains("The largest number is the most."), "{}", of(&got, "shops").tip);
    assert!(!of(&got, "pots").tip.contains("largest number"));
    assert!(of(&got, "pots").counts.len() == 3, "{:?}", of(&got, "pots").counts);
}
