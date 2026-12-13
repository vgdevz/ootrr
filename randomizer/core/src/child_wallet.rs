pub mod look;

use crate::error::{Error as E, Res};
use crate::logic_json::Json;
use crate::settings::Settings;
use crate::slice::data::{Data, Item};
use crate::slice::place_rules::Spot;
use crate::slice::support::Plan;
use crate::world::{LocId, Placement, World};

pub const SETTING: &str = "shuffle_child_wallet";
pub const NUM: u16 = 243;
pub const LOGIC: &str = "ootrr_child_wallet";
pub const TIERS: [&str; 3] = ["Item_Wallet_Small", "Item_Wallet_Medium", "Item_Wallet_Large"];
pub const CAPS: [i32; 3] = [200, 500, 1000];
pub const FAMILY: &str = "WalletChild";
pub const ITEM: &str = "Progressive Wallet";
const WALLET: &str = "Progressive_Wallet";
pub const PAID: &[&str] = &[
    "GC Medigoron", "Wasteland Bombchu Salesman", "Kak Granny Buy Blue Potion", "ZR Magic Bean Salesman", "DMT Great Fairy Reward",
    "HC Great Fairy Reward", "ZF Great Fairy Reward", "DMC Great Fairy Reward", "DMC Deku Scrub", "LW Deku Scrub Near Bridge",
    "LW Deku Scrub Near Deku Theater Right", "LW Deku Scrub Near Deku Theater Left", "LW Deku Scrub Grotto Front", "LW Deku Scrub Grotto Rear",
    "SFM Deku Scrub Grotto Rear", "SFM Deku Scrub Grotto Front", "LLR Deku Scrub Grotto Left", "LLR Deku Scrub Grotto Right",
    "LLR Deku Scrub Grotto Center", "HF Paradox Deku Scrub Grotto", "GC Deku Scrub Grotto Left", "GC Deku Scrub Grotto Right", "GC Deku Scrub Grotto Center",
    "DMC Deku Scrub Grotto Left", "DMC Deku Scrub Grotto Right", "DMC Deku Scrub Grotto Center", "ZR Deku Scrub Grotto Rear",
    "ZR Deku Scrub Grotto Front", "LH Deku Scrub Grotto Left", "LH Deku Scrub Grotto Right", "LH Deku Scrub Grotto Center",
    "Colossus Deku Scrub Grotto Rear", "Colossus Deku Scrub Grotto Front", "GV Deku Scrub Grotto Rear", "GV Deku Scrub Grotto Front",
    "Jabu Jabus Belly Deku Scrub", "Dodongos Cavern Deku Scrub Lobby", "Dodongos Cavern Deku Scrub Side Room Near Dodongos",
    "Dodongos Cavern Deku Scrub Near Bomb Bag Right", "Dodongos Cavern Deku Scrub Near Bomb Bag Left", "Ganons Castle Deku Scrub Center-Left",
    "Ganons Castle Deku Scrub Center-Right", "Ganons Castle Deku Scrub Right", "Ganons Castle Deku Scrub Left", "Dodongos Cavern Business Scrub",
    "Bottom of the Well Business Scrub", "Shadow Temple Business Scrub", "HF Grotto South of LLR Wall Business Scrub Seeds",
    "HF Grotto South of LLR Wall Business Scrub Nuts", "HF Grotto South of LLR Wall Business Scrub Bombs", "LW Theater Business Scrub Potion",
    "LW Theater Business Scrub Bug", "Market Bombchu Bowling First Prize", "Market Bombchu Bowling Second Prize", "Market Bombchu Bowling Bombchus",
    "Market Bombchu Bowling Bomb", "Market Shooting Gallery Reward", "Kak Shooting Gallery Reward", "Market Treasure Chest Game Salesman",
    "Market Treasure Chest Game Room 1 Bottom", "Market Treasure Chest Game Room 1 Top", "Market Treasure Chest Game Room 2 Bottom",
    "Market Treasure Chest Game Room 2 Top", "Market Treasure Chest Game Room 3 Bottom", "Market Treasure Chest Game Room 3 Top",
    "Market Treasure Chest Game Room 4 Bottom", "Market Treasure Chest Game Room 4 Top", "Market Treasure Chest Game Room 5 Bottom",
    "Market Treasure Chest Game Room 5 Top", "Market Treasure Chest Game Reward", "LH Child Fishing", "LH Adult Fishing", "LH Loach Fishing",
    "Graveyard Dampe Gravedigging Tour", "ZD Diving Minigame", "LLR Talons Chickens", "GF HBA 1000 Points", "GF HBA 1500 Points",
    "Mask of Truth Access", "Market Mask Shop Item 5", "Market Mask Shop Item 7", "Market Mask Shop Item 8", "Epona", "Links Cow",
];

pub fn read(s: &Settings, bad: &mut Vec<String>) -> bool {
    crate::slice::support::toggle(s, SETTING, bad)
}

pub fn wanted(over: &[(&str, &str)]) -> bool {
    over.iter().any(|(k, v)| *k == LOGIC && *v == "true")
}

pub fn in_logic(s: &crate::logic_val::Settings) -> bool {
    matches!(s.get(LOGIC), Some(crate::logic_val::Val::Str(v)) if v == "true") || matches!(s.get(LOGIC), Some(crate::logic_val::Val::Bool(true)))
}

pub fn shift(rule: &str) -> String {
    let mut out: String = String::with_capacity(rule.len() + 8);
    let mut rest: &str = rule;
    while let Some(i) = rest.find(WALLET) {
        let after: &str = &rest[i + WALLET.len()..];
        let counted: Option<(usize, u8)> = rest[..i]
            .trim_end()
            .ends_with('(')
            .then(|| after.find(')'))
            .flatten()
            .and_then(|c| after[..c].trim_start_matches(|ch: char| ch == ',' || ch.is_whitespace()).trim().parse::<u8>().ok().map(|n| (c, n)));
        match counted {
            Some((c, n)) => {
                out.push_str(&rest[..i]);
                out.push_str(&format!("{WALLET}, {})", n + 1));
                rest = &after[c + 1..];
            }
            None => {
                out.push_str(&rest[..i]);
                out.push_str(&format!("({WALLET}, 2)"));
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn gate_rules(j: &mut Json, skip: &[&str]) {
    match j {
        Json::Arr(v) => v.iter_mut().for_each(|x| gate_rules(x, skip)),
        Json::Obj(fields) => {
            for (k, v) in fields.iter_mut() {
                if !matches!(k.as_str(), "locations" | "exits" | "events") {
                    gate_rules(v, skip);
                    continue;
                }
                let paid: bool = k != "exits";
                let Json::Obj(rules) = v else {
                    continue;
                };
                for (name, r) in rules.iter_mut() {
                    let Json::Str(t) = r else {
                        continue;
                    };
                    if t.contains(WALLET) {
                        *t = shift(t);
                    }
                    let base: &str = name.split(crate::slice::data::SEP).next().unwrap_or(name);
                    if paid && PAID.contains(&base) && !skip.contains(&base) {
                        *t = format!("({t}) and {WALLET}");
                    }
                }
            }
        }
        _ => {}
    }
}

pub fn gate_all(files: &mut [Json], helpers: &mut String, skip: &[&str]) {
    files.iter_mut().for_each(|f| gate_rules(f, skip));
    *helpers = shift(helpers);
}

pub fn on(s: &Settings) -> Res<bool> {
    Ok(s.flag(SETTING)?)
}

pub fn with(mut d: Data, on: bool) -> Data {
    if !on {
        return d;
    }
    let Some(i) = d.item_ix.get(ITEM).copied() else {
        return d;
    };
    let it: &mut Item = &mut d.items[i];
    it.actor = Some(TIERS[0].to_string());
    it.tiers = TIERS.iter().map(|t| t.to_string()).collect();
    if !d.flow.accept.iter().any(|a| a == TIERS[0]) {
        d.flow.accept.push(TIERS[0].to_string());
    }
    d
}

pub fn load(s: &Settings) -> Res<Data> {
    Ok(with(Data::load()?, on(s)?))
}

pub fn pool(d: &Data, w: &World, p: &Plan, free: &[LocId], base: &mut Placement) -> Res<Vec<String>> {
    if !p.child_wallet {
        return Ok(Vec::new());
    }
    let it: crate::logic_items::ItemId = w.item(ITEM).ok_or_else(|| E::Msg(format!("{SETTING}: {ITEM} is not a logic item")))?;
    let l: LocId = *crate::boss_souls::pool::spots(d, w, free, base)
        .first()
        .ok_or_else(|| E::Msg(format!("{SETTING}: the pool holds no junk item to turn into the third {ITEM}. Shuffle more checks")))?;
    base.put(l, it);
    Ok(vec![format!("Shuffle Child Wallet: one junk item of the pool became a third {ITEM}.")])
}

pub fn fit_actors(d: &Data, on: bool, item: &str, want: usize, acts: &mut Vec<String>) {
    if !on {
        return;
    }
    if item == ITEM && acts.len() < want {
        crate::slice::chest_targets::adjust(d, item, (want - acts.len()) as isize, acts);
    }
    crate::boss_souls::pool::fit_actors(d, item, want, acts);
}

pub fn spot(s: &Spot) -> Option<bool> {
    if !s.p.child_wallet || s.item != ITEM {
        return None;
    }
    let loose: bool = crate::boss_souls::carrier::lost(s.d, s.name)
        || s.d.cat.by_name(s.name).is_some_and(crate::slice::pickups::is_world)
        || crate::slice::skulls::is_skull(s.d, s.name);
    loose.then_some(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::menu::{control, Page, IN_DEV, MENU};
    use crate::settings::{schema, Kind, Setting, Settings, Value};
    use crate::slice::support::plan;
    use crate::slice::data::{Data, Item};
    use crate::slice::generate::{generate_data, prepare, GenOpts, Generated, Prep};
    use crate::slice::tier_order;
    use crate::boss_souls::carrier::{self, Carrier};
    use std::collections::BTreeMap as BM;

    fn on() -> Settings {
        let mut s: Settings = Settings::default();
        s.set(SETTING, Value::Bool(true)).unwrap();
        s
    }

    #[test]
    fn the_setting_is_toggle_243_in_the_shuffle_group_and_defaults_off() {
        let s: &Setting = schema().get(SETTING).unwrap();
        assert_eq!(s.num, 243);
        assert_eq!(NUM, 243);
        assert_eq!(s.label, "Shuffle Child Wallet");
        assert_eq!(s.group, "shuffle");
        assert_eq!(s.kind, Kind::Toggle);
        assert_eq!(s.default, Value::Bool(false));
        let same: usize = schema().settings.iter().filter(|x| x.num == NUM).count();
        assert_eq!(same, 1);
    }

    #[test]
    fn the_default_settings_read_off_and_keep_the_default_string() {
        let d: Settings = Settings::default();
        let mut bad: Vec<String> = Vec::new();
        assert!(!read(&d, &mut bad));
        assert!(bad.is_empty(), "{bad:?}");
        let mut off: Settings = Settings::default();
        off.set(SETTING, Value::Bool(false)).unwrap();
        assert_eq!(off.encode().unwrap(), d.encode().unwrap());
        assert_ne!(on().encode().unwrap(), d.encode().unwrap());
    }

    #[test]
    fn the_setting_on_round_trips_in_the_settings_string_and_reads_on() {
        let s: Settings = on();
        let t: String = s.encode().unwrap();
        let l: crate::settings::Loaded = Settings::decode(&t).unwrap();
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        assert!(l.settings.flag(SETTING).unwrap());
        assert_eq!(l.settings, s);
        assert_eq!(l.settings.encode().unwrap(), t);
        let mut bad: Vec<String> = Vec::new();
        assert!(read(&l.settings, &mut bad));
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn the_setting_sits_in_the_shuffle_item_pool_section() {
        assert!(!MENU.iter().any(|p| p.id == "child_wallet"));
        assert!(!MENU.iter().any(|p: &Page| p.heading == IN_DEV && p.sections.iter().any(|s| s.ids.contains(&SETTING))));
        assert_eq!(control(SETTING).map(|c| c.page.id), Some("locations"));
        let pool: &[crate::settings::menu::Entry] = crate::settings::menu::LOCATIONS_TAB.iter().find(|s| s.label == "Item Pool").unwrap().entries;
        assert!(pool.iter().any(|e| matches!(e, crate::settings::menu::Entry::Plain(x) if *x == SETTING)));
        let homes: usize = MENU.iter().flat_map(|p| p.sections.iter()).filter(|s| s.ids.contains(&SETTING)).count();
        assert_eq!(homes, 0);
        assert_eq!(crate::settings::menu::problems(schema()), Vec::<String>::new());
    }

    #[test]
    fn the_tip_ends_untested_in_game_with_no_semicolon_or_em_dash() {
        let t: &str = schema().get(SETTING).unwrap().tip.as_str();
        assert!(t.ends_with("Untested in game."), "{t}");
        assert!(!t.contains(';') && !t.contains('\u{2014}'), "{t}");
    }

    #[test]
    fn the_plan_turns_the_logic_key_on_only_with_the_setting() {
        let p: crate::slice::support::Plan = plan(&on()).unwrap();
        assert!(p.child_wallet);
        assert!(p.logic().contains(&(LOGIC, "true")), "{:?}", p.logic());
        let d: crate::slice::support::Plan = plan(&Settings::default()).unwrap();
        assert!(!d.child_wallet);
        assert!(!d.logic().iter().any(|(k, _)| *k == LOGIC), "{:?}", d.logic());
    }

    const PW: &str = "Progressive Wallet";

    fn roll(s: &Settings, n: usize, spoiler: bool) -> Generated {
        let d: Data = Data::load().unwrap();
        let o: GenOpts = GenOpts { spoiler, ..GenOpts::default() };
        generate_data(&d, s, &format!("child wallet {n}"), &o).unwrap_or_else(|e| panic!("seed {n}: {e}"))
    }

    fn wallets(g: &Generated) -> Vec<String> {
        g.seed_file.placements.iter().filter(|(_, i)| i.as_str() == PW).map(|(l, _)| l.clone()).collect()
    }

    fn data_of(g: &Generated) -> Data {
        let s: Settings = g.seed_file.settings().unwrap().settings;
        load(&s).unwrap()
    }

    #[test]
    fn with_off_returns_the_data_unchanged_and_the_wallet_keeps_its_two_tiers() {
        let d: Data = Data::load().unwrap();
        let x: Data = with(d.clone(), false);
        assert_eq!(x.items, d.items);
        assert_eq!(x.item_ix, d.item_ix);
        assert_eq!(x.flow.accept, d.flow.accept);
        assert_eq!(x.family(PW), Some("Wallet"));
        assert_eq!(x.item(PW).unwrap().tiers, vec!["Item_Wallet_Medium".to_string(), "Item_Wallet_Large".to_string()]);
    }

    #[test]
    fn with_on_makes_the_wallet_a_three_step_family_from_the_child_wallet_and_leaves_every_other_item() {
        let d: Data = Data::load().unwrap();
        let x: Data = with(d.clone(), true);
        let i: &Item = x.item(PW).unwrap();
        assert_eq!(i.actor.as_deref(), Some("Item_Wallet_Small"));
        let t: Vec<&str> = i.tiers.iter().map(|s| s.as_str()).collect();
        assert_eq!(t, TIERS.to_vec());
        assert_eq!(FAMILY, "WalletChild");
        assert_eq!(x.family(PW), Some(FAMILY));
        assert!(x.flow_accepts(i));
        assert_eq!(x.items.len(), d.items.len());
        assert_eq!(x.item_ix, d.item_ix);
        for (a, b) in x.items.iter().zip(d.items.iter()) {
            assert_eq!(a.name, b.name);
            if a.name != PW {
                assert_eq!(a, b, "{}", a.name);
            }
        }
    }

    #[test]
    fn load_follows_the_setting() {
        assert_eq!(load(&on()).unwrap().family(PW), Some(FAMILY));
        assert_eq!(load(&Settings::default()).unwrap().family(PW), Some("Wallet"));
        let mut off: Settings = Settings::default();
        off.set(SETTING, Value::Bool(false)).unwrap();
        assert_eq!(load(&off).unwrap().family(PW), Some("Wallet"));
    }

    #[test]
    fn the_fill_data_holds_the_three_step_wallet_with_and_without_shopsanity() {
        let d: Data = Data::load().unwrap();
        let p: Prep = prepare(&d, &on(), "child wallet prep", &[]).unwrap();
        let o: &Data = p.owned.as_ref().expect("the setting on gives the fill its own data");
        assert_eq!(o.family(PW), Some(FAMILY));
        assert_eq!(o.item(PW).unwrap().tiers.len(), 3);
        let mut shops: Settings = on();
        shops.set("shuffle_shops", Value::s("deals_4")).unwrap();
        let p: Prep = prepare(&d, &shops, "child wallet prep", &[]).unwrap();
        let o: &Data = p.owned.as_ref().unwrap();
        assert_eq!(o.family(PW), Some(FAMILY));
        assert_eq!(o.item(PW).unwrap().tiers.len(), 3);
        assert_eq!(crate::shops::rules::class(o, PW), Some(crate::shops::rules::Class::Upgrade));
        let mut plain: Settings = Settings::default();
        plain.set("shuffle_shops", Value::s("deals_4")).unwrap();
        for s in [Settings::default(), plain] {
            let p: Prep = prepare(&d, &s, "child wallet prep", &[]).unwrap();
            let o: &Data = p.owned.as_ref().unwrap_or(&d);
            assert_eq!(o.family(PW), Some("Wallet"));
            assert_eq!(o.item(PW).unwrap().tiers.len(), 2);
        }
    }

    #[test]
    fn npc_wallet_rewards_stay_shuffled_and_the_first_wallet_a_chest_shows_is_the_child_wallet() {
        let off: Generated = roll(&Settings::default(), 0, false);
        for k in ["Kak 10 Gold Skulltula Reward", "Kak 30 Gold Skulltula Reward"] {
            assert!(off.seed_file.placements.contains_key(k), "off {k}");
        }
        let mut gifts: usize = 0;
        let mut small: usize = 0;
        for n in 0..20 {
            let g: Generated = roll(&on(), n, false);
            for k in ["Kak 10 Gold Skulltula Reward", "Kak 30 Gold Skulltula Reward"] {
                assert!(g.seed_file.placements.contains_key(k), "seed {n} {k}");
            }
            let d: Data = data_of(&g);
            let mine: Vec<String> = wallets(&g);
            gifts += mine.iter().filter(|l| matches!(carrier::of(&d, l), Some(Carrier::Gift | Carrier::Npc))).count();
            let v: BM<String, String> = tier_order::chest_views(&d, &g.seed_file).unwrap();
            for l in &mine {
                if let Some(a) = v.get(l) {
                    assert!(TIERS.contains(&a.as_str()), "seed {n} {l} {a}");
                    small += usize::from(a == "Item_Wallet_Small");
                }
            }
        }
        assert!(gifts > 0, "no Progressive Wallet landed on an NPC gift in 20 seeds");
        assert!(small > 0, "no chest showed the child wallet in 20 seeds");
    }

    fn tier_order_holds(part: usize) {
        for n in (0..20).filter(|n| n % 4 == part) {
            let g: Generated = roll(&on(), n, false);
            let d: Data = data_of(&g);
            assert_eq!(d.family(PW), Some(FAMILY));
            let v: tier_order::Verdict = tier_order::fixed_actors(&d, &g.seed_file).unwrap();
            assert!(v.bad.is_empty(), "seed {n}: out of upgrade tier order {:?}", v.bad);
            for (l, a) in &v.assign {
                if g.seed_file.placements.get(l).map(|x| x.as_str()) == Some(PW) {
                    assert!(TIERS.contains(&a.as_str()), "seed {n} {l} {a}");
                }
            }
        }
    }

    parts!(
        tier_order_holds,
        seeds_with_the_child_wallet_keep_upgrade_tier_order_part_0 = 0,
        seeds_with_the_child_wallet_keep_upgrade_tier_order_part_1 = 1,
        seeds_with_the_child_wallet_keep_upgrade_tier_order_part_2 = 2,
        seeds_with_the_child_wallet_keep_upgrade_tier_order_part_3 = 3,
    );

    fn three_wallets(part: usize) {
        for n in (0..20).filter(|n| n % 4 == part) {
            let g: Generated = roll(&on(), n, false);
            assert_eq!(wallets(&g).len(), 3, "seed {n}: {:?}", wallets(&g));
        }
    }

    parts!(
        three_wallets,
        a_seed_with_the_child_wallet_places_three_progressive_wallets_part_0 = 0,
        a_seed_with_the_child_wallet_places_three_progressive_wallets_part_1 = 1,
        a_seed_with_the_child_wallet_places_three_progressive_wallets_part_2 = 2,
        a_seed_with_the_child_wallet_places_three_progressive_wallets_part_3 = 3,
    );

    fn loose_spots(part: usize) {
        let mut s: Settings = on();
        for (k, v) in [("shuffle_pots", "all"), ("shuffle_crates", "all"), ("shuffle_freestanding_items", "all"), ("shuffle_skulltulas", "all")] {
            s.set(k, Value::s(v)).unwrap();
        }
        let d: Data = Data::load().unwrap();
        for n in (0..20).filter(|n| n % 4 == part) {
            let g: Generated = roll(&s, n, false);
            for l in wallets(&g) {
                assert!(!carrier::lost(&d, &l), "seed {n}: a wallet in a pot or crate at {l}");
                assert!(!d.cat.by_name(&l).is_some_and(crate::slice::pickups::is_world), "seed {n}: a wallet on a freestanding spot at {l}");
                assert!(!crate::slice::skulls::is_skull(&d, &l), "seed {n}: a wallet on a Gold Skulltula at {l}");
            }
        }
    }

    parts!(
        loose_spots,
        the_child_wallet_never_lands_in_a_pot_crate_freestanding_or_skulltula_spot_part_0 = 0,
        the_child_wallet_never_lands_in_a_pot_crate_freestanding_or_skulltula_spot_part_1 = 1,
        the_child_wallet_never_lands_in_a_pot_crate_freestanding_or_skulltula_spot_part_2 = 2,
        the_child_wallet_never_lands_in_a_pot_crate_freestanding_or_skulltula_spot_part_3 = 3,
    );

    fn off_is_unchanged(part: usize) {
        let mut off: Settings = Settings::default();
        off.set(SETTING, Value::Bool(false)).unwrap();
        let d: Data = Data::load().unwrap();
        let x: Data = load(&off).unwrap();
        let o: GenOpts = GenOpts { spoiler: true, ..GenOpts::default() };
        for n in (0..20).filter(|n| n % 4 == part) {
            let a: Generated = roll(&Settings::default(), n, true);
            let b: Generated = roll(&off, n, true);
            let c: Generated = generate_data(&x, &off, &format!("child wallet {n}"), &o).unwrap();
            assert_eq!(a.seed_file.to_text(), b.seed_file.to_text(), "seed {n}");
            assert_eq!(a.spoiler, b.spoiler, "seed {n}");
            assert_eq!(a.seed_file.to_text(), c.seed_file.to_text(), "seed {n}");
            assert_eq!(a.spoiler, c.spoiler, "seed {n}");
            assert_eq!(tier_order::fixed_actors(&d, &a.seed_file).unwrap(), tier_order::fixed_actors(&x, &a.seed_file).unwrap(), "seed {n}");
        }
    }

    parts!(
        off_is_unchanged,
        the_setting_off_gives_the_same_seeds_and_spoilers_as_the_key_left_at_its_default_part_0 = 0,
        the_setting_off_gives_the_same_seeds_and_spoilers_as_the_key_left_at_its_default_part_1 = 1,
        the_setting_off_gives_the_same_seeds_and_spoilers_as_the_key_left_at_its_default_part_2 = 2,
        the_setting_off_gives_the_same_seeds_and_spoilers_as_the_key_left_at_its_default_part_3 = 3,
    );

    use crate::logic_items::ItemId;
    use crate::slice::pick::Pick;
    use crate::slice::support::Plan;
    use crate::world::{LocId, Placement, World};

    fn setup(s: &Settings) -> (Data, World, Plan, Placement, Pick) {
        let d: Data = load(s).unwrap();
        let p: Plan = plan(s).unwrap();
        let mut w: World = crate::slice::logic::world_with(&d, &p.logic()).unwrap();
        crate::slice::starts::add(&d, &p, &mut w, "child wallet pool").unwrap();
        let v: Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
        let pk: Pick = crate::slice::pick::pick(&d, &w, &p);
        (d, w, p, v, pk)
    }

    fn held(w: &World, b: &Placement, ls: &[LocId]) -> usize {
        let it: ItemId = w.item(PW).unwrap();
        ls.iter().filter(|l| b.get(**l) == Some(it)).count()
    }

    fn started(w: &World) -> u32 {
        let it: ItemId = w.item(PW).unwrap();
        w.start.iter().filter(|(i, _)| *i == it).map(|(_, n)| *n).sum()
    }

    #[test]
    fn pool_turns_exactly_one_junk_item_into_the_third_progressive_wallet() {
        let (d, w, p, v, pk) = setup(&on());
        let mut b: Placement = v.clone();
        let notes: Vec<String> = pool(&d, &w, &p, &pk.free, &mut b).unwrap();
        assert_eq!(notes.len(), 1, "{notes:?}");
        let pw: ItemId = w.item(PW).unwrap();
        let moved: Vec<LocId> = (0..w.locs.len()).filter(|l| b.get(*l) != v.get(*l)).collect();
        assert_eq!(moved.len(), 1, "{:?}", moved.iter().map(|l| w.locs[*l].name.as_str()).collect::<Vec<&str>>());
        let l: LocId = moved[0];
        assert!(pk.free.contains(&l), "{}", w.locs[l].name);
        assert_eq!(b.get(l), Some(pw));
        let was: &str = &w.items.names[v.get(l).unwrap()];
        assert!(crate::boss_souls::pool::fits(&d, was), "{} held {was}", w.locs[l].name);
        assert_eq!(held(&w, &b, &pk.free), held(&w, &v, &pk.free) + 1);
        assert_eq!(held(&w, &b, &pk.free), 3);
    }

    #[test]
    fn pool_with_no_junk_spot_free_is_refused_by_the_setting_name_and_leaves_the_pool_alone() {
        let (d, w, p, v, pk) = setup(&on());
        let junk: Vec<LocId> = crate::boss_souls::pool::spots(&d, &w, &pk.free, &v);
        assert!(!junk.is_empty());
        let rest: Vec<LocId> = pk.free.iter().copied().filter(|l| !junk.contains(l)).collect();
        let mut b: Placement = v.clone();
        let e: String = pool(&d, &w, &p, &rest, &mut b).unwrap_err().to_string();
        assert!(e.contains("shuffle_child_wallet"), "{e}");
        assert!((0..w.locs.len()).all(|l| b.get(l) == v.get(l)));
        let mut none: Placement = v.clone();
        let e: String = pool(&d, &w, &p, &[], &mut none).unwrap_err().to_string();
        assert!(e.contains("shuffle_child_wallet"), "{e}");
    }

    #[test]
    fn pool_with_the_setting_off_changes_nothing_and_writes_no_note() {
        let mut off: Settings = Settings::default();
        off.set(SETTING, Value::Bool(false)).unwrap();
        for s in [Settings::default(), off] {
            let (d, w, p, v, pk) = setup(&s);
            let mut b: Placement = v.clone();
            let notes: Vec<String> = pool(&d, &w, &p, &pk.free, &mut b).unwrap();
            assert!(notes.is_empty(), "{notes:?}");
            assert!((0..w.locs.len()).all(|l| b.get(l) == v.get(l)));
        }
    }

    fn start_with(wallet: &str, child: bool) -> Settings {
        let mut s: Settings = Settings::default();
        s.set(SETTING, Value::Bool(child)).unwrap();
        s.set("starting_items", Value::set(&[wallet])).unwrap();
        s
    }

    fn wallet_split(s: &Settings, n: usize) -> (usize, u32, usize) {
        let d: Data = Data::load().unwrap();
        let seed: String = format!("child wallet start {n}");
        let pr: Prep = prepare(&d, s, &seed, &[]).unwrap_or_else(|e| panic!("seed {n}: {e}"));
        let g: Generated = generate_data(&d, s, &seed, &GenOpts::default()).unwrap_or_else(|e| panic!("seed {n}: {e}"));
        (held(&pr.w, &pr.base, &pr.w.real), started(&pr.w), wallets(&g).len())
    }

    #[test]
    fn with_the_child_wallet_a_giant_wallet_start_leaves_no_wallet_in_the_pool_and_the_logic_starts_with_three() {
        for n in 0..3 {
            let (pool_n, start_n, placed): (usize, u32, usize) = wallet_split(&start_with("giant_wallet", true), n);
            assert_eq!(start_n, 3, "seed {n}: logic start count");
            assert_eq!(pool_n, 0, "seed {n}: wallets left in the pool");
            assert_eq!(placed, 0, "seed {n}: wallets placed");
        }
    }

    #[test]
    fn with_the_child_wallet_an_adult_wallet_start_leaves_one_wallet_in_the_pool_and_the_logic_starts_with_two() {
        for n in 0..3 {
            let (pool_n, start_n, placed): (usize, u32, usize) = wallet_split(&start_with("adult_wallet", true), n);
            assert_eq!(start_n, 2, "seed {n}: logic start count");
            assert_eq!(pool_n, 1, "seed {n}: wallets left in the pool");
            assert_eq!(placed, 1, "seed {n}: wallets placed");
        }
    }

    #[test]
    fn without_the_child_wallet_wallet_starts_keep_their_old_pool_and_start_counts() {
        for n in 0..2 {
            let (pool_n, start_n, placed): (usize, u32, usize) = wallet_split(&start_with("giant_wallet", false), n);
            assert_eq!((pool_n, start_n, placed), (0, 2, 0), "seed {n}: giant");
            let (pool_n, start_n, placed): (usize, u32, usize) = wallet_split(&start_with("adult_wallet", false), n);
            assert_eq!((pool_n, start_n, placed), (1, 1, 1), "seed {n}: adult");
        }
    }

    use crate::logic_json::{parse, Json};
    use crate::search::{explore, Search};
    use crate::settings::seed::SeedFile;
    use crate::shops::layout::{home, Layout};
    use crate::shops::price::need;
    use crate::slice::logic::{spec, world_with};
    use crate::world::Spec;
    use std::collections::BTreeSet as BS;

    const WALLET: &str = "Progressive_Wallet";

    fn over_on(scrubs: bool) -> Vec<(&'static str, &'static str)> {
        let mut o: Vec<(&'static str, &'static str)> = plan(&on()).unwrap().logic();
        if scrubs {
            o.push((crate::scrubs_b::logic::KEY, crate::scrubs_b::logic::ON));
        }
        o
    }

    fn named(files: &[Json], kinds: &[&str]) -> BM<String, String> {
        let mut out: BM<String, String> = BM::new();
        for f in files {
            let Json::Arr(rs) = f else {
                continue;
            };
            for r in rs {
                let Json::Obj(fs) = r else {
                    continue;
                };
                for (k, v) in fs {
                    if !kinds.contains(&k.as_str()) {
                        continue;
                    }
                    let Json::Obj(ls) = v else {
                        continue;
                    };
                    for (n, t) in ls {
                        if let Json::Str(t) = t {
                            out.entry(n.clone()).or_insert_with(|| t.clone());
                        }
                    }
                }
            }
        }
        out
    }

    fn base(n: &str) -> &str {
        n.split(crate::slice::data::SEP).next().unwrap_or(n)
    }

    fn spots(w: &World, n: &str) -> Vec<LocId> {
        let ev: String = format!("{n} from ");
        let mut out: Vec<LocId> = w.loc(n).into_iter().collect();
        out.extend((0..w.locs.len()).filter(|i| w.locs[*i].event.is_some() && w.locs[*i].name.starts_with(&ev)));
        out
    }

    fn helper(s: &Spec, name: &str) -> String {
        s.helpers.iter().find_map(|h| h.get(name).and_then(|v| v.as_str()).map(|v| v.to_string())).unwrap_or_else(|| panic!("no helper {name}"))
    }

    #[test]
    fn shift_adds_one_to_every_wallet_count_and_leaves_rules_without_a_wallet() {
        assert_eq!(shift("can_play(Zeldas_Lullaby) and Progressive_Wallet"), "can_play(Zeldas_Lullaby) and (Progressive_Wallet, 2)");
        assert_eq!(shift("(Progressive_Wallet, 2)"), "(Progressive_Wallet, 3)");
        assert_eq!(shift("Progressive_Wallet"), "(Progressive_Wallet, 2)");
        assert_eq!(shift("is_adult or (Progressive_Wallet, 2) and Progressive_Wallet"), "is_adult or (Progressive_Wallet, 3) and (Progressive_Wallet, 2)");
        assert_eq!(shift("is_child and can_stun_deku"), "is_child and can_stun_deku");
        assert_eq!(shift("True"), "True");
    }

    #[test]
    fn gate_all_shifts_every_rule_and_helper_and_adds_one_wallet_to_the_paid_rules() {
        let mut files: Vec<Json> = vec![parse(
            r#"[{"region_name": "R",
                 "locations": {"GC Medigoron": "is_adult", "Colossus Great Fairy Reward": "can_play(Zeldas_Lullaby) and Progressive_Wallet", "Free Chest": "True"},
                 "events": {"Epona": "can_play(Eponas_Song) and is_adult", "Free Event": "is_child"},
                 "exits": {"Shop": "(Progressive_Wallet, 2)"}}]"#,
        )
        .unwrap()];
        let mut h: String = r#"{"can_plant_bean": "x and Progressive_Wallet", "big": "(Progressive_Wallet, 2)", "free": "is_child"}"#.to_string();
        gate_all(&mut files, &mut h, &[]);
        assert_eq!(h, r#"{"can_plant_bean": "x and (Progressive_Wallet, 2)", "big": "(Progressive_Wallet, 3)", "free": "is_child"}"#);
        let r: BM<String, String> = named(&files, &["locations", "events"]);
        let m: &str = r["GC Medigoron"].as_str();
        assert!(m.contains("is_adult") && m.ends_with(" and Progressive_Wallet"), "{m}");
        let e: &str = r["Epona"].as_str();
        assert!(e.contains("can_play(Eponas_Song) and is_adult") && e.ends_with(" and Progressive_Wallet"), "{e}");
        assert_eq!(r["Colossus Great Fairy Reward"], "can_play(Zeldas_Lullaby) and (Progressive_Wallet, 2)");
        assert_eq!(r["Free Chest"], "True");
        assert_eq!(r["Free Event"], "is_child");
        let Json::Arr(rs) = &files[0] else { panic!() };
        let x: &str = rs[0].get("exits").and_then(|e| e.get("Shop")).and_then(|v| v.as_str()).unwrap();
        assert_eq!(x, "(Progressive_Wallet, 3)");
    }

    #[test]
    fn gate_all_adds_no_wallet_to_a_skipped_paid_name_and_still_gates_the_rest() {
        let mut files: Vec<Json> = vec![parse(
            r#"[{"region_name": "R",
                 "locations": {"GC Medigoron": "is_adult", "DMC Deku Scrub": "is_child and can_stun_deku"},
                 "events": {"Epona": "can_play(Eponas_Song) and is_adult"}}]"#,
        )
        .unwrap()];
        let mut h: String = r#"{"free": "is_child"}"#.to_string();
        gate_all(&mut files, &mut h, &["GC Medigoron", "Epona"]);
        let r: BM<String, String> = named(&files, &["locations", "events"]);
        assert_eq!(r["GC Medigoron"], "is_adult");
        assert_eq!(r["Epona"], "can_play(Eponas_Song) and is_adult");
        let s: &str = r["DMC Deku Scrub"].as_str();
        assert!(s.contains("is_child and can_stun_deku") && s.ends_with(" and Progressive_Wallet"), "{s}");
    }

    #[test]
    fn paid_holds_at_least_every_spot_the_plan_lists() {
        let want: [&str; 31] = [
            "GC Medigoron", "Wasteland Bombchu Salesman", "Kak Granny Buy Blue Potion", "ZR Magic Bean Salesman",
            "DMT Great Fairy Reward", "HC Great Fairy Reward", "ZF Great Fairy Reward", "DMC Great Fairy Reward",
            "DMC Deku Scrub", "LW Deku Scrub Near Bridge", "LW Deku Scrub Grotto Front", "LW Deku Scrub Grotto Rear",
            "HF Paradox Deku Scrub Grotto", "Jabu Jabus Belly Deku Scrub", "Market Bombchu Bowling First Prize", "Market Bombchu Bowling Second Prize",
            "Market Shooting Gallery Reward", "Kak Shooting Gallery Reward", "Market Treasure Chest Game Reward", "LH Child Fishing",
            "LH Adult Fishing", "LH Loach Fishing", "Graveyard Dampe Gravedigging Tour", "ZD Diving Minigame",
            "LLR Talons Chickens", "GF HBA 1000 Points", "GF HBA 1500 Points", "Market Treasure Chest Game Salesman",
            "Market Bombchu Bowling Bombchus", "Market Bombchu Bowling Bomb", "Mask of Truth Access",
        ];
        let missing: Vec<&str> = want.iter().copied().filter(|n| !PAID.contains(n)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn paid_names_each_spot_once_and_holds_ingos_fee_for_epona_and_links_cow() {
        let got: BS<&str> = PAID.iter().copied().collect();
        assert_eq!(got.len(), PAID.len(), "PAID repeats a name");
        assert!(got.contains("Epona") && got.contains("Links Cow"));
    }

    #[test]
    fn every_paid_name_is_a_location_or_event_of_the_logic_world() {
        let d: Data = load(&on()).unwrap();
        let w: World = world_with(&d, &over_on(true)).unwrap();
        let gone: Vec<&str> = PAID.iter().copied().filter(|n| spots(&w, n).is_empty()).collect();
        assert!(gone.is_empty(), "{gone:?}");
    }

    #[test]
    fn every_deku_and_business_scrub_is_paid_or_already_needs_a_wallet() {
        let d: Data = Data::load().unwrap();
        let s: Spec = spec(&d, &[(crate::scrubs_b::logic::KEY, crate::scrubs_b::logic::ON)]).unwrap();
        let r: BM<String, String> = named(&s.regions, &["locations"]);
        let scrubs: Vec<(&String, &String)> = r.iter().filter(|(n, _)| base(n).contains("Deku Scrub") || base(n).contains("Business Scrub")).collect();
        assert_eq!(scrubs.len(), 44, "{:?}", scrubs.iter().map(|(n, _)| n.as_str()).collect::<Vec<&str>>());
        let loose: Vec<&str> = scrubs.iter().filter(|(n, t)| !PAID.contains(&base(n)) && !t.contains(WALLET)).map(|(n, _)| n.as_str()).collect();
        assert!(loose.is_empty(), "{loose:?}");
    }

    #[test]
    fn with_the_logic_key_every_paid_rule_and_every_scrub_rule_needs_a_wallet() {
        let d: Data = load(&on()).unwrap();
        let s: Spec = spec(&d, &over_on(true)).unwrap();
        let r: BM<String, String> = named(&s.regions, &["locations", "events"]);
        let bad: Vec<&str> = PAID.iter().copied().filter(|n| !r.get(*n).is_some_and(|t| t.contains(WALLET))).collect();
        assert!(bad.is_empty(), "{bad:?}");
        let locs: BM<String, String> = named(&s.regions, &["locations"]);
        let scrubs: Vec<&str> = locs.iter().filter(|(n, t)| (base(n).contains("Deku Scrub") || base(n).contains("Business Scrub")) && !t.contains(WALLET)).map(|(n, _)| n.as_str()).collect();
        assert!(scrubs.is_empty(), "{scrubs:?}");
        assert_eq!(r["Colossus Great Fairy Reward"], "can_play(Zeldas_Lullaby) and (Progressive_Wallet, 2)");
        assert_eq!(r["OGC Great Fairy Reward"], "can_play(Zeldas_Lullaby) and (Progressive_Wallet, 2)");
        assert!(helper(&s, "can_plant_bean").contains("(Progressive_Wallet, 2)"), "{}", helper(&s, "can_plant_bean"));
    }

    #[test]
    fn the_logic_key_off_or_missing_leaves_every_rule_and_helper_as_before() {
        let d: Data = Data::load().unwrap();
        for extra in [vec![], vec![(crate::scrubs_b::logic::KEY, crate::scrubs_b::logic::ON)]] {
            let mut base: Vec<(&str, &str)> = plan(&Settings::default()).unwrap().logic();
            base.extend(extra);
            let mut off: Vec<(&str, &str)> = base.clone();
            off.push((LOGIC, "false"));
            let a: Spec = spec(&d, &base).unwrap();
            let b: Spec = spec(&d, &off).unwrap();
            assert!(a.regions == b.regions, "the key at false changed a rule");
            assert!(a.helpers == b.helpers, "the key at false changed a helper");
            let mut on: Vec<(&str, &str)> = base.clone();
            on.push((LOGIC, "true"));
            let c: Spec = spec(&d, &on).unwrap();
            assert!(a.regions != c.regions, "the key at true changed no rule");
            assert!(a.helpers != c.helpers, "the key at true changed no helper");
        }
    }

    fn no_wallets(w: &World, d: &Data) -> Placement {
        let mut v: Placement = crate::slice::fill::vanilla_place(w, d).unwrap();
        let pw: ItemId = w.item(PW).unwrap();
        let junk: ItemId = w.item("Rupees (5)").unwrap();
        for l in &w.real {
            if v.get(*l) == Some(pw) {
                v.put(*l, junk);
            }
        }
        v
    }

    #[test]
    fn with_no_wallet_the_vanilla_world_reaches_no_paid_name_and_no_priced_shelf() {
        let d: Data = load(&on()).unwrap();
        let w: World = world_with(&d, &over_on(true)).unwrap();
        assert_eq!(started(&w), 0);
        let v: Placement = no_wallets(&w, &d);
        let pw: ItemId = w.item(PW).unwrap();
        let l: Layout = home().unwrap();
        let priced: Vec<&str> = l.places.iter().filter(|p| p.price > 0).map(|p| p.loc.as_str()).collect();
        assert!(!priced.is_empty());
        let s0: Search = explore(&w, &v, &[]);
        let gone: Vec<&str> = PAID.iter().copied().filter(|n| spots(&w, n).is_empty()).collect();
        assert!(gone.is_empty(), "{gone:?}");
        for e in ["Epona", "Links Cow", "Mask of Truth Access"] {
            assert!(spots(&w, e).iter().all(|i| w.locs[*i].event.is_some()), "{e}");
        }
        let hit: Vec<&str> = PAID.iter().copied().chain(priced.iter().copied()).filter(|n| spots(&w, n).iter().any(|i| s0.loc_access(*i))).collect();
        assert!(hit.is_empty(), "reached with no wallet: {hit:?}");
        assert!(s0.loc_access(w.loc("KF Midos Top Left Chest").unwrap()));
        let s3: Search = explore(&w, &v, &[pw, pw, pw]);
        let shut: Vec<&str> = priced.iter().copied().filter(|n| !s3.loc_access(w.loc(n).unwrap())).collect();
        assert!(shut.is_empty(), "priced shelves shut with three wallets: {shut:?}");
        let open: usize = PAID.iter().filter(|n| spots(&w, n).iter().any(|i| s3.loc_access(*i))).count();
        assert!(open * 2 > PAID.len(), "only {open} of {} paid names open with three wallets", PAID.len());
    }

    #[test]
    fn medigoron_needs_one_wallet_the_colossus_fairy_two_and_a_600_rupee_tunic_three() {
        let d: Data = load(&on()).unwrap();
        let w: World = world_with(&d, &over_on(false)).unwrap();
        let v: Placement = no_wallets(&w, &d);
        let pw: ItemId = w.item(PW).unwrap();
        let tunic: &str = "GC Shop Left Side Bottom Right";
        assert_eq!(home().unwrap().get(tunic).map(|p| p.price), Some(600));
        let at = |n: usize, loc: &str| -> bool { explore(&w, &v, &vec![pw; n]).loc_access(w.loc(loc).unwrap()) };
        assert!(!at(0, "GC Medigoron"));
        assert!(at(1, "GC Medigoron"));
        assert!(!at(1, "Colossus Great Fairy Reward"));
        assert!(at(2, "Colossus Great Fairy Reward"));
        assert!(!at(2, tunic));
        assert!(at(3, tunic));
    }

    #[test]
    fn with_the_skulltula_repeat_gate_the_bean_counts_only_upgrades_above_the_child_wallet() {
        let d: Data = load(&on()).unwrap();
        let ev: &str = crate::skull_repeat::shop_rule();
        let mut adult: Vec<(&str, &str)> = over_on(false);
        adult.extend([(crate::skull_repeat::KEY_TOKENS, "50"), (crate::skull_repeat::KEY_SHOPS, "1")]);
        let b: String = helper(&spec(&d, &adult).unwrap(), "can_plant_bean");
        assert!(b.contains(ev) && b.contains("(Progressive_Wallet, 2)"), "{b}");
        let mut giant: Vec<(&str, &str)> = over_on(false);
        giant.extend([(crate::skull_repeat::KEY_TOKENS, "50"), (crate::skull_repeat::KEY_SHOPS, "2")]);
        let b: String = helper(&spec(&d, &giant).unwrap(), "can_plant_bean");
        assert!(!b.contains(ev) && b.contains("(Progressive_Wallet, 2)"), "{b}");
    }

    fn shop_seeds(part: usize) {
        let mut s: Settings = on();
        s.set("shuffle_shops", Value::s("deals_4")).unwrap();
        s.set("shopsanity_prices", Value::s("giant")).unwrap();
        let mut bought: usize = 0;
        for n in (0..20).filter(|n| n % 4 == part) {
            let g: Generated = roll(&s, n, false);
            let back: SeedFile = SeedFile::parse(&g.seed_file.to_text()).unwrap();
            assert_eq!(back.shops.len(), 64, "seed {n}");
            let d: Data = data_of(&g);
            let a: crate::shops::check::Audit = crate::shops::check::audit(&d, &back).unwrap();
            assert!(a.won, "seed {n}");
            assert!(a.bad.is_empty(), "seed {n}: {:?}", a.bad);
            let (w, place): (World, Placement) = crate::slice::starts::rebuild(&d, &back).unwrap();
            let sp: crate::spoiler::Spoiler = crate::spoiler::playthrough(&w, &place).unwrap();
            let pw: ItemId = w.item(PW).unwrap();
            let mut held: u8 = started(&w) as u8;
            let mut short: Vec<String> = Vec::new();
            for sphere in &sp.spheres {
                for (l, _) in sphere {
                    let name: &str = &w.locs[*l].name;
                    let Some(e) = back.shops.get(name) else {
                        continue;
                    };
                    bought += 1;
                    if need(e.price as i32, true) > held {
                        short.push(format!("{name} at {} with {held}", e.price));
                    }
                }
                held = held.saturating_add(sphere.iter().filter(|(_, i)| *i == pw).count() as u8);
            }
            assert!(short.is_empty(), "seed {n}: bought with too few wallets {short:?}");
        }
        assert!(bought > 0, "no shelf bought in the playthroughs, the test proves nothing");
    }

    parts!(
        shop_seeds,
        child_wallet_shop_seeds_at_giant_prices_never_buy_with_fewer_wallets_than_the_price_needs_part_0 = 0,
        child_wallet_shop_seeds_at_giant_prices_never_buy_with_fewer_wallets_than_the_price_needs_part_1 = 1,
        child_wallet_shop_seeds_at_giant_prices_never_buy_with_fewer_wallets_than_the_price_needs_part_2 = 2,
        child_wallet_shop_seeds_at_giant_prices_never_buy_with_fewer_wallets_than_the_price_needs_part_3 = 3,
    );
}
