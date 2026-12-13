use std::collections::BTreeSet as BS;
use std::fmt::Write as _;

use crate::error::{Error as E, Res};
use crate::logic_json::Json;
use crate::settings::{Setting, Settings};
use crate::scrub_prices::Mode;
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::slice::support::Plan;
use crate::world::Spec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    None,
    Child,
    Adult,
    Giant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weights {
    pub w: [u8; 4],
    pub affordable: bool,
}

pub const DEFAULT: Weights = Weights { w: [0, 50, 30, 20], affordable: false };

const TIERS: [Tier; 4] = [Tier::None, Tier::Child, Tier::Adult, Tier::Giant];
const KIDS: [&str; 4] = ["none", "child", "adult", "giant"];
const NAMES: [&str; 4] = ["No Wallet", "Child Wallet", "Adult Wallet", "Giant Wallet"];
const WALLETS: [&str; 4] = ["", "Child", "Adult's", "Giant's"];
const STEP: i32 = crate::shops::price::STEP;
const UNTESTED: &str = "Untested in game.";
const FIXED: [&str; 2] = ["Colossus Great Fairy Reward", "OGC Great Fairy Reward"];
const FIXED_NEED: &str = " and Progressive_Wallet";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub key: &'static str,
    pub label: &'static str,
    pub one: &'static str,
    pub on: &'static str,
    pub first: u16,
}

pub const PLACES: [Place; 4] = [
    Place { key: "shop", label: "Shops", one: "shop deal", on: crate::shops::plan::PRICES, first: 263 },
    Place { key: "scrub", label: "Scrubs", one: "scrub", on: crate::scrub_prices::SETTING, first: 268 },
    Place { key: "merchant", label: "Merchants", one: "merchant", on: crate::merchant_prices::SETTING, first: 273 },
    Place { key: "fairy", label: "Great Fairies", one: "Great Fairy", on: crate::fairy_prices::SETTING, first: 278 },
];

pub fn tier(w: &Weights, roll: u64) -> Tier {
    let total: u64 = w.w.iter().map(|x| u64::from(*x)).sum();
    if total == 0 {
        return Tier::Child;
    }
    let mut r: u64 = roll % total;
    for (t, x) in TIERS.iter().zip(w.w) {
        let x: u64 = u64::from(x);
        if r < x {
            return *t;
        }
        r -= x;
    }
    Tier::Giant
}

pub fn range(t: Tier, affordable: bool) -> (i32, i32) {
    let (lo, hi): (i32, i32) = match t {
        Tier::None => (0, 0),
        Tier::Child => (STEP, crate::shops::price::CHILD),
        Tier::Adult => (crate::shops::price::CHILD + STEP, crate::shops::price::ADULT),
        Tier::Giant => (crate::shops::price::ADULT + STEP, crate::shops::plan::HIGH),
    };
    if affordable {
        (lo, lo)
    } else {
        (lo, hi)
    }
}

pub fn price(w: &Weights, cap: Option<i32>, tier_roll: u64, price_roll: u64) -> i32 {
    let mut t: Tier = tier(w, tier_roll);
    if matches!(t, Tier::Adult | Tier::Giant) && cap.is_some_and(|c| c < range(Tier::Adult, true).0) {
        t = Tier::Child;
    }
    let (lo, hi): (i32, i32) = range(t, w.affordable);
    let steps: u64 = ((hi - lo) / STEP + 1) as u64;
    lo + STEP * (price_roll % steps) as i32
}

fn id(p: &Place, kind: &str) -> String {
    format!("{}_wallet_{kind}", p.key)
}

fn when(p: &Place, s: Setting) -> Setting {
    let s: Setting = s.when(p.on, "wallet");
    if p.on == crate::shops::plan::PRICES {
        crate::shops::plan::with_deals(s)
    } else {
        s
    }
}

pub fn settings() -> Vec<Setting> {
    let mut out: Vec<Setting> = Vec::new();
    for p in &PLACES {
        for (i, kind) in KIDS.iter().enumerate() {
            let tip: String = if i == 0 {
                format!("How often a {} price is free. {UNTESTED}", p.one)
            } else {
                format!("How often a {} price needs the {} wallet. {UNTESTED}", p.one, WALLETS[i])
            };
            let s: Setting = Setting::number(p.first + i as u16, &id(p, kind), "shuffle", &format!("{} {} Weight", p.label, NAMES[i]), i64::from(DEFAULT.w[i]), 0, 100).tip(&tip);
            out.push(when(p, s));
        }
        let s: Setting = Setting::toggle(p.first + 4, &id(p, "affordable"), "shuffle", &format!("{} Affordable Prices", p.label), false)
            .tip(&format!("Each price is the lowest one its wallet allows: 0, 5, 205 or 505 rupees. {UNTESTED}"))
            .hide_off();
        out.push(when(p, s));
    }
    out
}

pub fn read(s: &Settings, key: &str, bad: &mut Vec<String>) -> Weights {
    let mut out: Weights = DEFAULT;
    let Some(p) = PLACES.iter().find(|p| p.key == key) else {
        bad.push(format!("wallet prices: no place {key}"));
        return out;
    };
    for (i, kind) in KIDS.iter().enumerate() {
        match s.int(&id(p, kind)) {
            Ok(n) => out.w[i] = n.clamp(0, 100) as u8,
            Err(e) => bad.push(e.to_string()),
        }
    }
    out.affordable = crate::slice::support::toggle(s, &id(p, "affordable"), bad);
    out
}

pub fn strip(files: &mut [Json], own: &[&str]) -> Res<()> {
    for name in FIXED.iter().filter(|n| own.contains(n)) {
        let mut done: bool = false;
        for f in files.iter_mut() {
            done |= strip_in(f, name);
        }
        if !done {
            return Err(E::Msg(format!("wallet prices: the rule of {name} does not end in{FIXED_NEED}")));
        }
    }
    Ok(())
}

fn strip_in(j: &mut Json, name: &str) -> bool {
    match j {
        Json::Arr(v) => v.iter_mut().fold(false, |a, x| strip_in(x, name) | a),
        Json::Obj(fields) => {
            let mut done: bool = false;
            for (k, v) in fields.iter_mut() {
                if k == "locations"
                    && let Json::Obj(rules) = v
                {
                    for (n, r) in rules.iter_mut() {
                        if n == name
                            && let Json::Str(t) = r
                            && let Some(x) = t.strip_suffix(FIXED_NEED)
                        {
                            *t = x.to_string();
                            done = true;
                        }
                    }
                } else {
                    done |= strip_in(v, name);
                }
            }
            done
        }
        _ => false,
    }
}

pub fn patch(s: &mut Spec, priced: &[(String, i32)]) -> Res<usize> {
    let set: crate::logic_val::Settings = s.settings.clone();
    let mut seen: Vec<&str> = Vec::new();
    let n: usize = crate::shops::logic::each_rule(s, "wallet prices", |name| {
        let (k, p): &(String, i32) = priced.iter().find(|(n, _)| n == name)?;
        seen.push(k.as_str());
        let (w, k): (Option<&'static str>, Option<&'static str>) = crate::shops::logic::price_rules(&set, *p);
        Some(w.into_iter().chain(k).collect())
    })?;
    if let Some((missing, _)) = priced.iter().find(|(n, _)| !seen.contains(&n.as_str())) {
        return Err(E::Msg(format!("wallet prices: {missing} is not in the logic")));
    }
    Ok(n)
}

fn is_wallet(m: Mode) -> bool {
    matches!(m, Mode::Wallet(_))
}

pub fn priced(d: &Data, p: &Plan, seed: &str) -> Vec<(String, i32)> {
    let r: &crate::flow_extra::Rewards = &p.rewards;
    let mut names: Vec<(&str, Mode)> = Vec::new();
    if is_wallet(r.scrub_prices) {
        let mut q: Plan = p.clone();
        q.excluded = p.excluded.iter().map(|e| d.flow.locs.iter().find(|l| l.name.eq_ignore_ascii_case(e)).map_or_else(|| e.clone(), |l| l.name.clone())).collect();
        for l in d.flow.locs.iter().filter(|l| crate::scrub_prices::sellable(l) && crate::slice::pick::flow_pick(d, &q, l) == crate::slice::pick::FlowPick::Take) {
            names.push((l.name.as_str(), r.scrub_prices));
        }
    }
    if is_wallet(r.merchant_prices) {
        if r.medigoron {
            names.push((crate::merchant_prices::MEDIGORON, r.merchant_prices));
        }
        if r.bean_sale {
            names.push((crate::open_world::skips::BEAN_SALESMAN, r.merchant_prices));
        }
    }
    if is_wallet(r.fairy_prices) {
        names.extend(crate::fairy_prices::FOUNTAINS.iter().map(|f| (f.loc, r.fairy_prices)));
    }
    let mut out: Vec<(String, i32)> = names.into_iter().filter_map(|(n, m)| crate::scrub_prices::price(m, seed, n).map(|v| (n.to_string(), v))).collect();
    out.sort();
    out
}

pub fn check(d: &Data, seed: &SeedFile, priced: &[(String, i32)]) -> Res<()> {
    let mut bad: Vec<String> = Vec::new();
    if !is_wallet(crate::scrub_prices::read(&seed.settings()?.settings, &mut bad)) {
        return Ok(());
    }
    let sells = |n: &str| d.flow.by_name(n).is_some_and(crate::scrub_prices::sellable);
    let want: BS<&str> = priced.iter().map(|(n, _)| n.as_str()).filter(|n| sells(n)).collect();
    let have: BS<&str> = seed.placements.keys().map(|n| n.as_str()).filter(|n| sells(n)).collect();
    if let Some(n) = want.symmetric_difference(&have).next() {
        return Err(E::Msg(format!("wallet prices: the logic and the mod disagree on the price of {n}")));
    }
    Ok(())
}

pub fn spoiler(priced: &[(String, i32)]) -> String {
    if priced.is_empty() {
        return String::new();
    }
    let mut out: String = String::from("Wallet prices\n");
    for (n, p) in priced {
        let _ = writeln!(out, "  {n}: {p} rupees");
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::rng::Rng;
    use crate::settings::model::{Kind, Value};

    const ALL: [Tier; 4] = [Tier::None, Tier::Child, Tier::Adult, Tier::Giant];

    fn rolls(n: usize) -> Vec<(u64, u64)> {
        let mut r: Rng = Rng::from_text("wallet prices");
        (0..n).map(|_| (r.next_u64(), r.next_u64())).collect()
    }

    fn w(x: [u8; 4], affordable: bool) -> Weights {
        Weights { w: x, affordable }
    }

    #[test]
    fn range_gives_each_wallet_its_price_span() {
        let got: Vec<(i32, i32)> = ALL.iter().map(|t| range(*t, false)).collect();
        assert_eq!(got, vec![(0, 0), (5, 200), (205, 500), (505, 995)]);
    }

    #[test]
    fn range_with_affordable_gives_the_lowest_price_of_each_wallet() {
        let got: Vec<(i32, i32)> = ALL.iter().map(|t| range(*t, true)).collect();
        assert_eq!(got, vec![(0, 0), (5, 5), (205, 205), (505, 505)]);
    }

    #[test]
    fn tier_picks_by_roll_modulo_the_weight_total() {
        let x: Weights = w([10, 30, 15, 10], false);
        for r in 0..=64u64 {
            let want: Tier = match r {
                0..=9 => Tier::None,
                10..=39 => Tier::Child,
                40..=54 => Tier::Adult,
                _ => Tier::Giant,
            };
            assert_eq!(tier(&x, r), want, "roll {r}");
        }
        assert_eq!(tier(&x, 65), Tier::None);
    }

    #[test]
    fn tier_with_all_weights_zero_is_always_child() {
        let x: Weights = w([0, 0, 0, 0], false);
        for (a, _) in rolls(200) {
            assert_eq!(tier(&x, a), Tier::Child, "roll {a}");
        }
        for r in 0..100u64 {
            assert_eq!(tier(&x, r), Tier::Child, "roll {r}");
        }
    }

    #[test]
    fn tier_with_only_giant_weight_is_always_giant() {
        let x: Weights = w([0, 0, 0, 100], false);
        for (a, _) in rolls(200) {
            assert_eq!(tier(&x, a), Tier::Giant, "roll {a}");
        }
        for r in 0..200u64 {
            assert_eq!(tier(&x, r), Tier::Giant, "roll {r}");
        }
    }

    #[test]
    fn default_prices_are_paid_multiples_of_5_and_cover_every_paid_tier() {
        let mut seen: [bool; 3] = [false; 3];
        for (a, b) in rolls(2000) {
            let p: i32 = price(&DEFAULT, None, a, b);
            assert!((5..=995).contains(&p), "price {p}");
            assert_eq!(p % 5, 0, "price {p}");
            match p {
                5..=200 => seen[0] = true,
                205..=500 => seen[1] = true,
                _ => seen[2] = true,
            }
        }
        assert_eq!(seen, [true, true, true]);
    }

    #[test]
    fn a_cap_of_200_lowers_adult_and_giant_prices_into_the_child_span() {
        let x: Weights = w([0, 0, 50, 50], false);
        for (a, b) in rolls(2000) {
            let p: i32 = price(&x, Some(200), a, b);
            assert!((5..=200).contains(&p), "price {p}");
        }
    }

    #[test]
    fn a_cap_of_200_with_affordable_makes_every_price_5() {
        let x: Weights = w([0, 0, 50, 50], true);
        for (a, b) in rolls(2000) {
            assert_eq!(price(&x, Some(200), a, b), 5);
        }
    }

    #[test]
    fn only_the_none_weight_makes_every_price_free() {
        let x: Weights = w([100, 0, 0, 0], false);
        for (a, b) in rolls(500) {
            assert_eq!(price(&x, None, a, b), 0);
            assert_eq!(price(&x, Some(200), a, b), 0);
        }
    }

    #[test]
    fn places_name_their_key_their_price_setting_and_first_number() {
        let got: Vec<(&str, &str, u16)> = PLACES.iter().map(|p| (p.key, p.on, p.first)).collect();
        assert_eq!(
            got,
            vec![
                ("shop", "shopsanity_prices", 263),
                ("scrub", "scrub_prices", 268),
                ("merchant", "merchant_prices", 273),
                ("fairy", "fairy_prices", 278),
            ]
        );
    }

    #[test]
    fn settings_are_20_numbered_263_to_282_with_no_gap() {
        let s: Vec<Setting> = settings();
        let nums: Vec<u16> = s.iter().map(|x| x.num).collect();
        let want: Vec<u16> = (263..=282).collect();
        assert_eq!(nums, want);
    }

    #[test]
    fn settings_hold_four_weights_and_a_toggle_per_place_in_order() {
        let s: Vec<Setting> = settings();
        let want_ids: Vec<String> = PLACES
            .iter()
            .flat_map(|p| ["none", "child", "adult", "giant", "affordable"].iter().map(move |t| format!("{}_wallet_{t}", p.key)))
            .collect();
        let ids: Vec<String> = s.iter().map(|x| x.id.clone()).collect();
        assert_eq!(ids, want_ids);
        for (i, x) in s.iter().enumerate() {
            match i % 5 {
                4 => {
                    assert_eq!(x.kind, Kind::Toggle, "{}", x.id);
                    assert_eq!(x.default, Value::Bool(false), "{}", x.id);
                }
                k => {
                    let d: [i64; 4] = [0, 50, 30, 20];
                    assert_eq!(x.kind, Kind::Number, "{}", x.id);
                    assert_eq!((x.min, x.max), (0, 100), "{}", x.id);
                    assert_eq!(x.default, Value::Int(d[k]), "{}", x.id);
                }
            }
        }
    }

    #[test]
    fn every_setting_tip_ends_untested_in_game_with_no_semicolon_or_em_dash() {
        let s: Vec<Setting> = settings();
        assert_eq!(s.len(), 20);
        for x in &s {
            let t: &str = x.tip.as_str();
            assert!(t.ends_with("Untested in game."), "{}: {t}", x.id);
            assert!(!t.contains(';') && !t.contains('\u{2014}'), "{}: {t}", x.id);
        }
    }

    #[test]
    fn every_weight_tip_names_one_price_of_its_place_and_the_wallet_it_needs() {
        let s: Vec<Setting> = settings();
        let ones: [&str; 4] = ["shop deal", "scrub", "merchant", "Great Fairy"];
        let wallets: [&str; 3] = ["Child", "Adult's", "Giant's"];
        for (i, p) in PLACES.iter().enumerate() {
            assert_eq!(p.one, ones[i], "{}", p.key);
            let tip = |k: &str| -> String { s.iter().find(|x| x.id == format!("{}_wallet_{k}", p.key)).unwrap().tip.clone() };
            assert_eq!(tip("none"), format!("How often a {} price is free. Untested in game.", ones[i]));
            for (k, wl) in ["child", "adult", "giant"].iter().zip(wallets) {
                assert_eq!(tip(k), format!("How often a {} price needs the {wl} wallet. Untested in game.", ones[i]), "{} {k}", p.key);
            }
        }
    }

    use crate::open_world::tests::NIGHTLY_DEFAULT as BASE_DEFAULT;
    const BASE_SHOPS: &str = "OOTRR1-EYAQCJYBAEZQCAJ2AEDE4AICL4AQGYQBAJUQCAEHAEAQB6QBAEAD5JY";
    const KINDS: [&str; 5] = ["none", "child", "adult", "giant", "affordable"];

    fn on(p: &Place) -> Settings {
        let mut s: Settings = Settings::default();
        if p.key == "shop" {
            s.set(crate::shops::plan::SETTING, Value::s("deals_4")).unwrap();
        }
        s.set(p.on, Value::s("wallet")).unwrap();
        s
    }

    fn ids(p: &Place) -> Vec<String> {
        KINDS.iter().map(|k| format!("{}_wallet_{k}", p.key)).collect()
    }

    fn trip(s: &Settings, what: &str) {
        let t: String = s.encode().unwrap();
        let l: crate::settings::Loaded = Settings::decode(&t).unwrap();
        assert!(l.warnings.is_empty(), "{what}: {:?}", l.warnings);
        assert_eq!(&l.settings, s, "{what}");
        assert_eq!(l.settings.encode().unwrap(), t, "{what}");
    }

    fn choice_ids(id: &str) -> Vec<String> {
        crate::settings::schema().get(id).unwrap().choices.iter().map(|c| c.id.clone()).collect()
    }

    #[test]
    fn the_default_settings_string_is_the_base_branch_one() {
        assert_eq!(Settings::default().encode().unwrap(), BASE_DEFAULT);
        let l: crate::settings::Loaded = Settings::decode(BASE_DEFAULT).unwrap();
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        assert_eq!(l.settings, Settings::default());
    }

    #[test]
    fn a_base_string_with_random_shops_giant_prices_and_fixed_scrubs_decodes_to_the_same_values() {
        let l: crate::settings::Loaded = Settings::decode(BASE_SHOPS).unwrap();
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        assert_eq!(l.settings.text(crate::shops::plan::SETTING).unwrap(), "random");
        assert_eq!(l.settings.text(crate::shops::plan::PRICES).unwrap(), "giant");
        assert_eq!(l.settings.text(crate::scrub_prices::SETTING).unwrap(), "fixed");
        assert_eq!(l.settings.encode().unwrap(), BASE_SHOPS);
        let mut s: Settings = Settings::default();
        s.set(crate::shops::plan::SETTING, Value::s("random")).unwrap();
        s.set(crate::shops::plan::PRICES, Value::s("giant")).unwrap();
        s.set(crate::scrub_prices::SETTING, Value::s("fixed")).unwrap();
        assert_eq!(l.settings, s);
        assert_eq!(s.encode().unwrap(), BASE_SHOPS);
    }

    #[test]
    fn the_new_choices_are_appended_after_the_old_ones_and_the_defaults_stay() {
        let sch: &crate::settings::Schema = crate::settings::schema();
        assert_eq!(choice_ids("shuffle_shops"), vec!["off", "shuffle", "deals_1", "deals_2", "deals_3", "deals_4", "random", "deals_5", "deals_6", "deals_7", "deals_8"]);
        let labels: Vec<String> = sch.get("shuffle_shops").unwrap().choices.iter().skip(7).map(|c| c.label.clone()).collect();
        assert_eq!(labels, vec!["5 Items", "6 Items", "7 Items", "8 Items"]);
        assert_eq!(choice_ids("shopsanity_prices"), vec!["affordable", "cheap", "adult", "giant", "wallet"]);
        for id in ["scrub_prices", "merchant_prices", "fairy_prices"] {
            assert_eq!(choice_ids(id), vec!["vanilla", "cheap", "fixed", "wallet"], "{id}");
        }
        for id in ["shopsanity_prices", "scrub_prices", "merchant_prices", "fairy_prices"] {
            let c: &crate::settings::model::Choice = sch.get(id).unwrap().choices.last().unwrap();
            assert_eq!(c.label, "Set By Wallet", "{id}");
        }
        let defaults: Vec<Value> = ["shuffle_shops", "shopsanity_prices", "scrub_prices", "merchant_prices", "fairy_prices"].iter().map(|id| sch.get(id).unwrap().default.clone()).collect();
        assert_eq!(defaults, vec![Value::s("off"), Value::s("cheap"), Value::s("vanilla"), Value::s("vanilla"), Value::s("vanilla")]);
    }

    #[test]
    fn the_twenty_wallet_settings_are_in_the_schema_with_their_numbers() {
        let sch: &crate::settings::Schema = crate::settings::schema();
        let mine: Vec<Setting> = settings();
        for x in &mine {
            let s: &Setting = sch.get(&x.id).unwrap_or_else(|| panic!("{} is not in the schema", x.id));
            assert_eq!(s.num, x.num, "{}", x.id);
            assert_eq!(sch.by_num(x.num).unwrap().id, x.id);
        }
        assert_eq!(mine.len(), 20);
    }

    #[test]
    fn every_new_choice_round_trips_through_the_settings_string() {
        for v in ["deals_5", "deals_6", "deals_7", "deals_8"] {
            let mut s: Settings = Settings::default();
            s.set(crate::shops::plan::SETTING, Value::s(v)).unwrap();
            trip(&s, v);
            assert_eq!(Settings::decode(&s.encode().unwrap()).unwrap().settings.text(crate::shops::plan::SETTING).unwrap(), v);
            assert_ne!(s.encode().unwrap(), BASE_DEFAULT, "{v}");
        }
        for p in &PLACES {
            let s: Settings = on(p);
            trip(&s, p.on);
            assert_eq!(Settings::decode(&s.encode().unwrap()).unwrap().settings.text(p.on).unwrap(), "wallet", "{}", p.on);
        }
        for v in ["deals_5", "deals_8"] {
            let mut s: Settings = Settings::default();
            s.set(crate::shops::plan::SETTING, Value::s(v)).unwrap();
            s.set(crate::shops::plan::PRICES, Value::s("wallet")).unwrap();
            trip(&s, v);
        }
    }

    #[test]
    fn every_wallet_setting_at_its_default_minimum_and_maximum_round_trips() {
        let sch: &crate::settings::Schema = crate::settings::schema();
        for p in &PLACES {
            let base: String = on(p).encode().unwrap();
            for id in ids(p) {
                let x: &Setting = sch.get(&id).unwrap_or_else(|| panic!("{id} is not in the schema"));
                let vals: Vec<Value> = match x.kind {
                    Kind::Toggle => vec![Value::Bool(false), Value::Bool(true)],
                    _ => vec![x.default.clone(), Value::Int(x.min), Value::Int(x.max)],
                };
                for v in vals {
                    let mut s: Settings = on(p);
                    s.set(&id, v.clone()).unwrap();
                    trip(&s, &format!("{id} {v:?}"));
                    let back: Settings = Settings::decode(&s.encode().unwrap()).unwrap().settings;
                    assert_eq!(back.get(&id), Some(&v), "{id}");
                    assert_eq!(s.encode().unwrap() == base, v == x.default, "{id} {v:?}");
                }
            }
        }
    }

    #[test]
    fn the_wallet_settings_of_a_place_are_active_only_when_its_price_setting_is_wallet() {
        for p in &PLACES {
            let mut s: Settings = Settings::default();
            if p.key == "shop" {
                s.set(crate::shops::plan::SETTING, Value::s("deals_4")).unwrap();
            }
            let others: Vec<String> = choice_ids(p.on).into_iter().filter(|c| c != "wallet").collect();
            assert!(!others.is_empty(), "{}", p.on);
            for c in others {
                s.set(p.on, Value::s(&c)).unwrap();
                for id in ids(p) {
                    assert!(!s.is_enabled(&id), "{id} with {} {c}", p.on);
                }
            }
            let w: Settings = on(p);
            for id in ids(p) {
                assert!(w.is_enabled(&id), "{id} with {} wallet", p.on);
            }
            for q in PLACES.iter().filter(|q| q.key != p.key) {
                for id in ids(q) {
                    assert!(!w.is_enabled(&id), "{id} with only {} wallet", p.on);
                }
            }
        }
    }

    #[test]
    fn with_shops_off_the_shop_wallet_settings_are_inactive_and_not_written() {
        let shop: &Place = &PLACES[0];
        let mut a: Settings = on(shop);
        let mut b: Settings = on(shop);
        b.set("shop_wallet_none", Value::Int(40)).unwrap();
        b.set("shop_wallet_child", Value::Int(70)).unwrap();
        b.set("shop_wallet_giant", Value::Int(0)).unwrap();
        b.set("shop_wallet_affordable", Value::Bool(true)).unwrap();
        assert_ne!(a.encode().unwrap(), b.encode().unwrap());
        for s in [&mut a, &mut b] {
            s.set(crate::shops::plan::SETTING, Value::s("off")).unwrap();
            s.normalize();
        }
        for id in ids(shop) {
            assert!(!a.is_enabled(&id), "{id}");
            assert!(!b.is_enabled(&id), "{id}");
        }
        assert_eq!(a.encode().unwrap(), b.encode().unwrap());
        assert_eq!(a.encode().unwrap(), BASE_DEFAULT);
    }

    #[test]
    fn read_gives_the_scrub_weights_set_and_the_shop_defaults() {
        let mut s: Settings = Settings::default();
        s.set(crate::scrub_prices::SETTING, Value::s("wallet")).unwrap();
        s.set("scrub_wallet_child", Value::Int(70)).unwrap();
        s.set("scrub_wallet_affordable", Value::Bool(true)).unwrap();
        let mut bad: Vec<String> = Vec::new();
        let got: Weights = read(&s, "scrub", &mut bad);
        assert_eq!(got.w[1], 70);
        assert!(got.affordable);
        assert_eq!(got, Weights { w: [0, 70, 30, 20], affordable: true });
        let shop: Weights = read(&s, "shop", &mut bad);
        assert_eq!(shop, DEFAULT);
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn every_new_option_tip_ends_untested_in_game_with_no_semicolon_or_em_dash() {
        let sch: &crate::settings::Schema = crate::settings::schema();
        let want: [(&str, &str); 9] = [
            ("shuffle_shops", "random"),
            ("shuffle_shops", "deals_5"),
            ("shuffle_shops", "deals_6"),
            ("shuffle_shops", "deals_7"),
            ("shuffle_shops", "deals_8"),
            ("shopsanity_prices", "wallet"),
            ("scrub_prices", "wallet"),
            ("merchant_prices", "wallet"),
            ("fairy_prices", "wallet"),
        ];
        for (id, c) in want {
            let x: &crate::settings::model::Choice = sch.get(id).unwrap().choices.iter().find(|x| x.id == c).unwrap_or_else(|| panic!("{id} has no choice {c}"));
            let t: &str = x.tip.as_str();
            assert!(t.ends_with("Untested in game."), "{id} {c}: {t}");
            assert!(!t.contains(';') && !t.contains('\u{2014}'), "{id} {c}: {t}");
        }
        let r: &crate::settings::model::Choice = sch.get("shuffle_shops").unwrap().choices.iter().find(|x| x.id == "random").unwrap();
        assert!(r.tip.contains("the Bombchu Shop at most 7"), "{}", r.tip);
    }

    const LW: &str = "LW Deku Scrub Near Bridge";
    const DMC: &str = "DMC Deku Scrub";
    const COLOSSUS: &str = "Colossus Great Fairy Reward";
    const OGC: &str = "OGC Great Fairy Reward";
    const HC: &str = "HC Great Fairy Reward";
    const DMT: &str = "DMT Great Fairy Reward";
    const KID: (&str, &str) = (crate::child_wallet::LOGIC, "true");
    const OPEN: [(&str, &str); 3] = [("open_forest", "open"), ("open_kakariko", "open"), ("open_door_of_time", "open")];

    fn data_for(child: bool) -> crate::slice::data::Data {
        crate::child_wallet::with(crate::slice::data::Data::load().unwrap(), child)
    }

    fn over_for(child: bool) -> Vec<(&'static str, &'static str)> {
        if child { vec![KID] } else { vec![] }
    }

    fn needs(d: &crate::slice::data::Data, over: &[(&str, &str)], priced: &[(String, i32)], locs: &[&str]) -> Vec<Option<usize>> {
        reach(d, over, priced, locs).into_iter().map(|(_, l)| l).collect()
    }

    fn reach(d: &crate::slice::data::Data, over: &[(&str, &str)], priced: &[(String, i32)], locs: &[&str]) -> Vec<(Option<usize>, Option<usize>)> {
        use crate::logic_items::ItemId;
        use crate::world::{Placement, World};
        let w: World = crate::slice::logic::world_for(d, over, None, priced).unwrap();
        let pw: ItemId = w.item("Progressive Wallet").unwrap();
        let junk: ItemId = w.item("Rupees (5)").unwrap();
        let st: ItemId = w.item("Progressive Strength Upgrade").unwrap();
        let mut v: Placement = crate::slice::fill::vanilla_place(&w, d).unwrap();
        for l in &w.real {
            if v.get(*l) == Some(pw) {
                v.put(*l, junk);
            }
        }
        let ss: Vec<crate::search::Search> = (0..=4)
            .map(|n| {
                let mut extra: Vec<ItemId> = vec![st; 3];
                extra.extend(vec![pw; n]);
                crate::search::explore(&w, &v, &extra)
            })
            .collect();
        locs.iter()
            .map(|n| {
                let l: crate::world::LocId = w.loc(n).unwrap();
                let r: usize = w.locs[l].region;
                (ss.iter().position(|s| s.region_reached(r, None)), ss.iter().position(|s| s.loc_access(l)))
            })
            .collect()
    }

    fn list(locs: &[&str], p: i32) -> Vec<(String, i32)> {
        locs.iter().map(|n| (n.to_string(), p)).collect()
    }

    #[test]
    fn a_priced_scrub_or_fountain_needs_the_wallets_of_its_price_and_no_fixed_wallet() {
        let locs: [&str; 4] = [LW, DMC, COLOSSUS, OGC];
        for child in [false, true] {
            let d: crate::slice::data::Data = data_for(child);
            let mut o: Vec<(&str, &str)> = over_for(child);
            o.extend(OPEN);
            let table: [(i32, usize, usize); 4] = [(0, 0, 0), (200, 0, 1), (300, 1, 2), (600, 2, 3)];
            for (p, plain, kid) in table {
                let want: usize = if child { kid } else { plain };
                let mut look: Vec<&str> = locs.to_vec();
                look.push(DMT);
                let got: Vec<(Option<usize>, Option<usize>)> = reach(&d, &o, &list(&locs, p), &look);
                for (i, n) in locs.iter().enumerate() {
                    let far: usize = usize::from(child && *n == COLOSSUS);
                    assert_eq!(got[i].0, Some(far), "child {child} price {p} region of {n}");
                    assert_eq!(got[i].1, Some(want.max(far)), "child {child} price {p} {n}");
                }
                assert_eq!(got[4], (Some(0), Some(usize::from(child))), "child {child} price {p} unpriced {DMT}");
            }
        }
    }

    #[test]
    fn with_the_child_wallet_and_nothing_priced_every_paid_scrub_keeps_its_wallet_need() {
        let d: crate::slice::data::Data = data_for(true);
        let got: Vec<Option<usize>> = needs(&d, &[KID], &[], &[LW, DMC, COLOSSUS, OGC]);
        assert_eq!(got, vec![Some(1), Some(1), Some(2), Some(2)]);
        let s: crate::world::Spec = crate::slice::logic::spec_with(&d, &[KID, (crate::scrubs_b::logic::KEY, crate::scrubs_b::logic::ON)], &[]).unwrap();
        let bad: Vec<&str> = crate::child_wallet::PAID
            .iter()
            .copied()
            .filter(|n| n.contains("Deku Scrub") || n.contains("Business Scrub"))
            .filter(|n| !crate::shops::logic::tests::rule_in(&s, n).contains("Progressive_Wallet"))
            .collect();
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn spec_with_strips_the_paid_wallet_only_from_the_names_it_owns() {
        let d: crate::slice::data::Data = data_for(true);
        let s: crate::world::Spec = crate::slice::logic::spec_with(&d, &[KID], &[LW]).unwrap();
        let lw: String = crate::shops::logic::tests::rule_in(&s, LW);
        assert!(!lw.contains("Progressive_Wallet"), "{lw}");
        let dmc: String = crate::shops::logic::tests::rule_in(&s, DMC);
        assert!(dmc.contains("Progressive_Wallet"), "{dmc}");
    }

    fn skull_rule(child: bool, shops: &'static str, name: &str, p: i32) -> String {
        let d: crate::slice::data::Data = data_for(child);
        let mut o: Vec<(&str, &str)> = over_for(child);
        o.extend([(crate::skull_repeat::KEY_TOKENS, "50"), (crate::skull_repeat::KEY_SHOPS, shops)]);
        let mut s: crate::world::Spec = crate::slice::logic::spec_with(&d, &o, &[name]).unwrap();
        patch(&mut s, &[(name.to_string(), p)]).unwrap();
        crate::shops::logic::tests::rule_in(&s, name)
    }

    #[test]
    fn a_priced_fountain_needs_the_skulltula_rule_from_the_chosen_wallet_up() {
        let ev: &str = crate::skull_repeat::shop_rule();
        for f in [HC, COLOSSUS] {
            let a3: String = skull_rule(false, "1", f, 300);
            assert!(a3.contains(ev), "{f} adult 300: {a3}");
            let a2: String = skull_rule(false, "1", f, 200);
            assert!(!a2.contains(ev), "{f} adult 200: {a2}");
            let g6: String = skull_rule(false, "2", f, 600);
            assert!(g6.contains(ev), "{f} giant 600: {g6}");
            let g3: String = skull_rule(false, "2", f, 300);
            assert!(!g3.contains(ev), "{f} giant 300: {g3}");
        }
    }

    #[test]
    fn with_the_child_wallet_a_priced_fountain_and_a_shop_shelf_get_the_skulltula_rule_at_the_same_prices() {
        let ev: &str = crate::skull_repeat::shop_rule();
        let d: crate::slice::data::Data = data_for(true);
        let prices: [i32; 9] = [0, 5, 200, 205, 300, 500, 505, 600, 995];
        let mut hits: usize = 0;
        for shops in ["1", "2"] {
            let o: Vec<(&str, &str)> = vec![KID, (crate::skull_repeat::KEY_TOKENS, "50"), (crate::skull_repeat::KEY_SHOPS, shops)];
            let mut l: crate::shops::Layout = crate::shops::layout::home().unwrap();
            for (i, p) in prices.iter().enumerate() {
                l.places[i].price = *p;
            }
            let mut ss: crate::world::Spec = crate::slice::logic::spec(&d, &o).unwrap();
            crate::shops::logic::patch(&mut ss, &l).unwrap();
            for (i, p) in prices.iter().enumerate() {
                let shelf: bool = crate::shops::logic::tests::rule_in(&ss, &l.places[i].loc).contains(ev);
                let mut fs: crate::world::Spec = crate::slice::logic::spec_with(&d, &o, &[HC]).unwrap();
                patch(&mut fs, &[(HC.to_string(), *p)]).unwrap();
                let fountain: String = crate::shops::logic::tests::rule_in(&fs, HC);
                assert_eq!(fountain.contains(ev), shelf, "shops {shops} price {p}: {fountain}");
                hits += usize::from(shelf);
            }
        }
        assert!(hits > 0);
    }

    #[test]
    fn patch_counts_the_priced_rules_and_an_empty_list_changes_nothing() {
        let d: crate::slice::data::Data = data_for(false);
        let base: crate::world::Spec = crate::slice::logic::spec_with(&d, &[], &[]).unwrap();
        let mut s: crate::world::Spec = base.clone();
        assert_eq!(patch(&mut s, &[]).unwrap(), 0);
        assert!(s.regions == base.regions);
        let mut t: crate::world::Spec = crate::slice::logic::spec_with(&d, &[], &[LW, HC]).unwrap();
        assert_eq!(patch(&mut t, &list(&[LW, HC], 300)).unwrap(), 2);
        let r: String = crate::shops::logic::tests::rule_in(&t, LW);
        assert!(r.contains("Progressive_Wallet"), "{r}");
    }

    #[test]
    fn a_priced_location_missing_from_the_logic_is_an_error_naming_it() {
        let d: crate::slice::data::Data = data_for(false);
        let gone: &str = "Nowhere Deku Scrub Of Testing";
        let mut s: crate::world::Spec = crate::slice::logic::spec_with(&d, &[], &[]).unwrap();
        let e: String = patch(&mut s, &[(gone.to_string(), 300)]).unwrap_err().to_string();
        assert!(e.contains(gone), "{e}");
        let w: String = match crate::slice::logic::world_for(&d, &[], None, &[(gone.to_string(), 300)]) {
            Ok(_) => String::from("world_for built a world"),
            Err(x) => x.to_string(),
        };
        assert!(w.contains(gone), "{w}");
    }

    #[test]
    fn with_no_logic_every_rule_of_a_priced_world_is_open() {
        use crate::world::{Placement, World};
        for child in [false, true] {
            let d: crate::slice::data::Data = data_for(child);
            let mut o: Vec<(&str, &str)> = over_for(child);
            o.push((crate::slice::no_logic::LOGIC_KEY, "true"));
            let w: World = crate::slice::logic::world_for(&d, &o, None, &list(&[LW, DMC, COLOSSUS, OGC, HC], 600)).unwrap();
            let shut: Vec<&str> = crate::slice::no_logic::tests::shut(&w, &Placement::new(w.locs.len()));
            assert!(shut.is_empty(), "child {child}: {} spots still shut, e.g. {:?}", shut.len(), &shut[..shut.len().min(5)]);
        }
    }

    const SINGLE: [&str; 4] = ["DMC Deku Scrub", "HF Paradox Deku Scrub Grotto", "LW Deku Scrub Grotto Front", "LW Deku Scrub Near Bridge"];
    const HF: &str = "HF Paradox Deku Scrub Grotto";

    pub(crate) fn wallet_on(s: &mut Settings, keys: &[&str], x: [u8; 4]) {
        for k in keys {
            let p: &Place = PLACES.iter().find(|p| p.key == *k).unwrap();
            s.set(p.on, Value::s("wallet")).unwrap();
            for (i, kind) in KIDS.iter().enumerate() {
                s.set(&id(p, kind), Value::Int(i64::from(x[i]))).unwrap();
            }
        }
    }

    pub(crate) fn every_seller(s: &mut Settings) {
        s.set(crate::scrubs_a::SETTING, Value::Bool(true)).unwrap();
        s.set(crate::flow_extra::MERCHANTS_SETTING, Value::s("all")).unwrap();
        s.set(crate::open_world::BEANS, Value::Bool(true)).unwrap();
    }

    pub(crate) fn all_wallet(x: [u8; 4]) -> Settings {
        let mut s: Settings = Settings::default();
        every_seller(&mut s);
        wallet_on(&mut s, &["scrub", "merchant", "fairy"], x);
        s
    }

    fn plan_of(s: &Settings) -> crate::slice::support::Plan {
        crate::slice::support::plan(s).unwrap()
    }

    fn names(pr: &[(String, i32)]) -> Vec<&str> {
        pr.iter().map(|(n, _)| n.as_str()).collect()
    }

    fn is_menu(d: &crate::slice::data::Data, n: &str) -> bool {
        d.flow.by_name(n).is_some_and(|l| l.cat == crate::scrubs_b::CAT) || crate::scrubs_b::book().unwrap().by_location(n).is_some()
    }

    #[test]
    fn with_only_scrubs_on_wallet_priced_lists_the_single_sale_scrubs_at_their_wallet_price() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: Settings = Settings::default();
        every_seller(&mut s);
        s.set(crate::scrubs_b::SETTING, Value::Bool(true)).unwrap();
        wallet_on(&mut s, &["scrub"], DEFAULT.w);
        let p: crate::slice::support::Plan = plan_of(&s);
        let t: &str = "only scrubs";
        let got: Vec<(String, i32)> = priced(&d, &p, t);
        assert_eq!(names(&got), SINGLE.to_vec());
        for (n, x) in &got {
            assert_eq!(crate::scrub_prices::price(p.rewards.scrub_prices, t, n), Some(*x), "{n}");
        }
    }

    #[test]
    fn with_vanilla_cheap_or_fixed_on_all_three_places_nothing_is_priced() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        for m in ["vanilla", "cheap", "fixed"] {
            let mut s: Settings = Settings::default();
            every_seller(&mut s);
            s.set(crate::scrubs_b::SETTING, Value::Bool(true)).unwrap();
            for k in [crate::scrub_prices::SETTING, crate::merchant_prices::SETTING, crate::fairy_prices::SETTING] {
                s.set(k, Value::s(m)).unwrap();
            }
            let got: Vec<(String, i32)> = priced(&d, &plan_of(&s), "not wallet");
            assert!(got.is_empty(), "{m}: {got:?}");
        }
    }

    #[test]
    fn with_shuffle_scrubs_all_priced_holds_no_menu_scrub() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: Settings = all_wallet(DEFAULT.w);
        s.set(crate::scrubs_b::SETTING, Value::Bool(true)).unwrap();
        let got: Vec<(String, i32)> = priced(&d, &plan_of(&s), "menu");
        let menu: Vec<&str> = names(&got).into_iter().filter(|n| is_menu(&d, n)).collect();
        assert!(menu.is_empty(), "{menu:?}");
        for n in SINGLE {
            assert!(names(&got).contains(&n), "{n} missing from {got:?}");
        }
    }

    #[test]
    fn with_shuffle_scrubs_off_and_rewards_at_default_priced_holds_the_field_grotto_scrub_only() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: Settings = Settings::default();
        wallet_on(&mut s, &["scrub"], DEFAULT.w);
        let got: Vec<(String, i32)> = priced(&d, &plan_of(&s), "grotto");
        assert_eq!(names(&got), vec![HF]);
    }

    #[test]
    fn with_shuffle_rewards_off_priced_holds_only_a_disabled_scrub_in_any_case() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: Settings = Settings::default();
        s.set("shuffle_rewards", Value::s("off")).unwrap();
        wallet_on(&mut s, &["scrub"], DEFAULT.w);
        let none: Vec<(String, i32)> = priced(&d, &plan_of(&s), "off");
        assert!(none.is_empty(), "{none:?}");
        for typed in [HF, "hf paradox deku scrub grotto", "HF PARADOX DEKU SCRUB GROTTO"] {
            s.set("disabled_locations", Value::set(&[typed])).unwrap();
            let got: Vec<(String, i32)> = priced(&d, &plan_of(&s), "off");
            assert_eq!(names(&got), vec![HF], "{typed}");
        }
    }

    #[test]
    fn check_passes_a_real_seed_and_names_a_priced_scrub_the_placements_lack() {
        use crate::slice::generate::{generate_data, GenOpts, Generated};
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: Settings = Settings::default();
        every_seller(&mut s);
        wallet_on(&mut s, &["scrub"], DEFAULT.w);
        let t: &str = "check seed";
        let g: Generated = generate_data(&d, &s, t, &GenOpts::default()).unwrap();
        let pr: Vec<(String, i32)> = priced(&d, &plan_of(&s), t);
        assert_eq!(names(&pr), SINGLE.to_vec());
        check(&d, &g.seed_file, &pr).unwrap();
        let mut gone: crate::settings::seed::SeedFile = g.seed_file.clone();
        gone.placements.remove(SINGLE[0]);
        let e: String = check(&d, &gone, &pr).map(|_| String::from("check passed")).unwrap_or_else(|x| x.to_string());
        assert!(e.contains(SINGLE[0]) && e != "check passed", "{e}");
        let fewer: Vec<(String, i32)> = pr.iter().filter(|(n, _)| n != SINGLE[3]).cloned().collect();
        let f: String = check(&d, &g.seed_file, &fewer).map(|_| String::from("check passed")).unwrap_or_else(|x| x.to_string());
        assert!(f.contains(SINGLE[3]) && f != "check passed", "{f}");
    }

    #[test]
    fn spoiler_lists_each_priced_location_under_wallet_prices_and_nothing_when_empty() {
        assert_eq!(spoiler(&[]), "");
        let t: String = spoiler(&[(DMC.to_string(), 0), ("GC Medigoron".to_string(), 305)]);
        let lines: Vec<&str> = t.lines().filter(|l| !l.trim().is_empty()).collect();
        assert_eq!(lines, vec!["Wallet prices", "  DMC Deku Scrub: 0 rupees", "  GC Medigoron: 305 rupees"]);
    }

    #[test]
    fn a_wallet_seed_spoiler_holds_the_wallet_prices_block_after_the_shops_and_a_default_one_has_none() {
        use crate::slice::generate::{generate_data, GenOpts};
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let o: GenOpts = GenOpts { spoiler: true, ..GenOpts::default() };
        let mut s: Settings = all_wallet(DEFAULT.w);
        s.set(crate::shops::plan::SETTING, Value::s("deals_1")).unwrap();
        let t: &str = "spoiler seed";
        let sp: String = generate_data(&d, &s, t, &o).unwrap().spoiler.unwrap();
        let pr: Vec<(String, i32)> = priced(&d, &plan_of(&s), t);
        assert!(!pr.is_empty());
        let block: String = spoiler(&pr);
        assert!(block.starts_with("Wallet prices"), "{block}");
        assert!(sp.contains(&block), "the spoiler lacks the block:\n{block}");
        let at: usize = sp.find("Wallet prices").unwrap();
        let shops: usize = sp.find("Shops, ").unwrap();
        assert!(shops < at, "shops at {shops}, wallet prices at {at}");
        let plain: String = generate_data(&d, &Settings::default(), t, &o).unwrap().spoiler.unwrap();
        assert!(!plain.contains("Wallet prices"));
    }

    fn rules_of(w: &crate::world::World, pr: &[(String, i32)]) -> Vec<(String, String)> {
        pr.iter().map(|(n, _)| (n.clone(), format!("{:?}", w.locs[w.loc(n).unwrap_or_else(|| panic!("{n} is not in the world"))].rule))).collect()
    }

    #[test]
    fn rebuild_gives_every_priced_location_the_rule_of_the_fill_world() {
        use crate::slice::generate::{generate_data, prepare, GenOpts, Prep};
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let s: Settings = all_wallet(DEFAULT.w);
        let t: &str = "rebuild seed";
        let prep: Prep = prepare(&d, &s, t, &[]).unwrap();
        let pr: Vec<(String, i32)> = priced(&d, &prep.p, t);
        assert!(!pr.is_empty());
        let fill: Vec<(String, String)> = rules_of(&prep.w, &pr);
        let want: crate::world::World = crate::slice::logic::world_for(&d, &prep.p.logic(), prep.lay.as_ref(), &pr).unwrap();
        assert_eq!(fill, rules_of(&want, &pr));
        let plain: crate::world::World = crate::slice::logic::world_for(&d, &prep.p.logic(), prep.lay.as_ref(), &[]).unwrap();
        assert_ne!(fill, rules_of(&plain, &pr));
        let g: crate::slice::generate::Generated = generate_data(&d, &s, t, &GenOpts::default()).unwrap();
        let (w, _): (crate::world::World, crate::world::Placement) = crate::slice::starts::rebuild(&d, &g.seed_file).unwrap();
        assert_eq!(rules_of(&w, &pr), fill);
    }

    #[test]
    fn real_world_gives_every_priced_location_the_rule_of_the_priced_world() {
        use crate::slice::generate::{prepare, Prep};
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: Settings = all_wallet(DEFAULT.w);
        s.set("logic_rules", Value::s("no_logic")).unwrap();
        let t: &str = "real world seed";
        let prep: Prep = prepare(&d, &s, t, &[]).unwrap();
        let pr: Vec<(String, i32)> = priced(&d, &prep.p, t);
        assert!(!pr.is_empty());
        let logic: Vec<(&str, &str)> = prep.p.logic().into_iter().filter(|(k, _)| *k != crate::slice::no_logic::LOGIC_KEY).collect();
        let want: crate::world::World = crate::slice::logic::world_for(&d, &logic, prep.lay.as_ref(), &pr).unwrap();
        let plain: crate::world::World = crate::slice::logic::world_for(&d, &logic, prep.lay.as_ref(), &[]).unwrap();
        let real: crate::world::World = crate::slice::no_logic::real_world(&d, &prep.p, prep.lay.as_ref(), t, prep.gates.as_ref(), prep.spawn.as_ref()).unwrap();
        assert_eq!(rules_of(&real, &pr), rules_of(&want, &pr));
        assert_ne!(rules_of(&want, &pr), rules_of(&plain, &pr));
    }

    fn wins(child: bool, from: usize) {
        use crate::slice::generate::{generate_data, GenOpts, Generated};
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: Settings = all_wallet([10, 30, 30, 30]);
        if child {
            s.set(crate::child_wallet::SETTING, Value::Bool(true)).unwrap();
        }
        let p: crate::slice::support::Plan = plan_of(&s);
        for n in from..from + 5 {
            let t: String = format!("wallet win {n}");
            let g: Generated = generate_data(&d, &s, &t, &GenOpts::default()).unwrap_or_else(|e| panic!("child {child} {n}: {e}"));
            let pr: Vec<(String, i32)> = priced(&d, &p, &t);
            assert!(!pr.is_empty(), "child {child} {n}");
            let (w, place): (crate::world::World, crate::world::Placement) = crate::slice::starts::rebuild(&d, &g.seed_file).unwrap();
            let sr: crate::search::Search = crate::search::explore(&w, &place, &[]);
            assert!(sr.won(), "child {child} {n}");
            let pw: crate::logic_items::ItemId = w.item("Progressive Wallet").unwrap();
            for (name, x) in &pr {
                let l: crate::world::LocId = w.loc(name).unwrap();
                if place.get(l) == Some(pw) {
                    assert!(sr.loc_access(l), "child {child} {n}: {name} at {x} holds the wallet it needs");
                }
            }
        }
    }

    #[test]
    fn a_progressive_wallet_put_at_a_priced_scrub_that_needs_two_wallets_is_not_reached_with_it() {
        use crate::slice::generate::{generate_data, GenOpts, Generated};
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: Settings = Settings::default();
        every_seller(&mut s);
        wallet_on(&mut s, &["scrub"], [0, 0, 0, 100]);
        let t: &str = "wallet at its own spot";
        let pr: Vec<(String, i32)> = priced(&d, &plan_of(&s), t);
        let (n, x): (String, i32) = pr.iter().find(|(_, x)| *x > 500).cloned().unwrap_or_else(|| panic!("no price above 500 in {pr:?}"));
        let e: crate::slice::plando::Entry = crate::slice::plando::parse(&format!("{n}=Progressive Wallet")).unwrap();
        let g: Generated = generate_data(&d, &s, t, &GenOpts { plando: vec![e], ..GenOpts::default() }).unwrap();
        let (w, place): (crate::world::World, crate::world::Placement) = crate::slice::starts::rebuild(&d, &g.seed_file).unwrap();
        let pw: crate::logic_items::ItemId = w.item("Progressive Wallet").unwrap();
        let l: crate::world::LocId = w.loc(&n).unwrap();
        assert_eq!(place.get(l), Some(pw), "{n}");
        let sr: crate::search::Search = crate::search::explore(&w, &place, &[]);
        assert!(sr.won(), "{n}");
        assert!(!sr.loc_access(l), "{n} at {x} is reached with the wallet it holds");
        let two: crate::search::Search = crate::search::explore(&w, &place, &[pw, pw]);
        assert!(two.loc_access(l), "{n} at {x} with two more wallets");
    }

    fn wins_plain(from: usize) {
        wins(false, from)
    }

    fn wins_child(from: usize) {
        wins(true, from)
    }

    parts!(
        wins_plain,
        wallet_priced_seeds_0_to_4_win_on_the_rebuilt_world = 0,
        wallet_priced_seeds_5_to_9_win_on_the_rebuilt_world = 5,
        wallet_priced_seeds_10_to_14_win_on_the_rebuilt_world = 10,
        wallet_priced_seeds_15_to_19_win_on_the_rebuilt_world = 15,
    );

    parts!(
        wins_child,
        wallet_priced_seeds_0_to_4_with_the_child_wallet_win_on_the_rebuilt_world = 0,
        wallet_priced_seeds_5_to_9_with_the_child_wallet_win_on_the_rebuilt_world = 5,
        wallet_priced_seeds_10_to_14_with_the_child_wallet_win_on_the_rebuilt_world = 10,
        wallet_priced_seeds_15_to_19_with_the_child_wallet_win_on_the_rebuilt_world = 15,
    );
}
