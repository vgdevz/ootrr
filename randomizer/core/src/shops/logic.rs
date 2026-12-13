use crate::error::{Error as E, Res};
use crate::logic_json::Json;
use crate::shops::data::{table, Table};
use crate::shops::layout::{Layout, Place};
use crate::shops::price;
use crate::slice::data::{Data, Item};
use crate::world::{Spec, World};

pub const BOMBS: &str = "'Dodongos Cavern Cleared'";
pub const BOTTLE: &str = "has_bottle";

pub fn data_with(d: &Data, l: &Layout) -> Res<Data> {
    let t: &Table = table()?;
    let mut out: Data = d.clone();
    for n in &t.items {
        if out.item(&n.name).is_some() {
            continue;
        }
        out.item_ix.insert(n.name.clone(), out.items.len());
        out.items.push(Item {
            name: n.name.clone(),
            kind: "Shop".to_string(),
            adv: false,
            actor: Some(n.actor.clone()),
            conf: "exact".to_string(),
            dungeon: None,
            tiers: Vec::new(),
            world: Vec::new(),
        });
    }
    for p in &l.places {
        let v: &str = l.logic_item(&p.loc).unwrap_or("");
        if out.item(v).is_none() {
            return Err(E::Msg(format!("shops: {v} at {} is not a known item", p.loc)));
        }
        out.remake.insert(p.loc.clone(), v.to_string());
    }
    Ok(out)
}

pub fn extra(t: &Table, p: &Place, child: bool) -> Vec<&'static str> {
    price::rule_for(p.price, child).into_iter().chain(goods(t, p)).collect()
}

fn goods(t: &Table, p: &Place) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    if !p.deal && t.bottle.contains(&p.item) {
        out.push(BOTTLE);
    }
    if !p.deal && t.bombs.contains(&p.item) {
        out.push(BOMBS);
    }
    out
}

pub fn rule_of(old: &str, more: &[&str]) -> String {
    if more.is_empty() {
        return old.to_string();
    }
    format!("({}) and {}", old.trim(), more.join(" and "))
}

pub fn price_rules(s: &crate::logic_val::Settings, price: i32) -> (Option<&'static str>, Option<&'static str>) {
    let child: bool = crate::child_wallet::in_logic(s);
    let skull: bool = crate::skull_repeat::shop_wallets(s).is_some_and(|m| price::need(price, child) >= m + u8::from(child));
    (price::rule_for(price, child), skull.then(crate::skull_repeat::shop_rule))
}

pub fn each_rule(s: &mut Spec, what: &str, mut f: impl FnMut(&str) -> Option<Vec<&'static str>>) -> Res<usize> {
    let mut n: usize = 0;
    for file in s.regions.iter_mut() {
        let Json::Arr(regions) = file else {
            continue;
        };
        for r in regions.iter_mut() {
            let Json::Obj(fields) = r else {
                continue;
            };
            for (k, v) in fields.iter_mut() {
                if k != "locations" {
                    continue;
                }
                let Json::Obj(locs) = v else {
                    continue;
                };
                for (name, rule) in locs.iter_mut() {
                    let Some(more) = f(name) else {
                        continue;
                    };
                    let Json::Str(old) = rule else {
                        return Err(E::Msg(format!("{what}: the rule of {name} is not text")));
                    };
                    *old = rule_of(old, &more);
                    n += 1;
                }
            }
        }
    }
    Ok(n)
}

pub fn patch(s: &mut Spec, l: &Layout) -> Res<usize> {
    let t: &Table = table()?;
    let set: crate::logic_val::Settings = s.settings.clone();
    let n: usize = each_rule(s, "shops", |name| {
        let p: &Place = l.get(name)?;
        let (w, k): (Option<&'static str>, Option<&'static str>) = price_rules(&set, p.price);
        Some(w.into_iter().chain(goods(t, p)).chain(k).collect())
    })?;
    if n != l.places.len() {
        return Err(E::Msg(format!("shops: {n} of {} shop locations found in the logic", l.places.len())));
    }
    Ok(n)
}

pub fn world(d: &Data, over: &[(&str, &str)], l: &Layout) -> Res<World> {
    crate::slice::logic::world_for(d, over, Some(l), &[])
}


#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::logic_items::ItemId;
    use crate::rng::Rng;
    use crate::search::{explore, Search};
    use crate::shops::layout::{home, make};
    use crate::shops::plan::{Level, Opts, Prices};
    use crate::slice::fill::vanilla_place;
    use crate::slice::logic::{spec, world};
    use crate::world::Placement;

    fn opts(l: Level) -> Opts {
        Opts { level: l, prices: Prices::Weighted, min: 10, max: 300, kinds: crate::shops::plan::Kinds::default() }
    }

    #[test]
    fn rules_gain_the_wallet_and_the_buyer_needs() {
        let t: &Table = table().unwrap();
        let p = |item: &str, price: i32, deal: bool| Place { loc: "x".into(), item: item.into(), actor: String::new(), price, deal, pool: String::new() };
        assert!(extra(t, &p("Buy Heart", 5, false), false).is_empty());
        assert_eq!(extra(t, &p("Buy Goron Tunic", 600, false), false), vec!["(Progressive_Wallet, 2)"]);
        assert_eq!(extra(t, &p("Buy Fish", 50, false), false), vec![BOTTLE]);
        assert_eq!(extra(t, &p("Buy Bombchu (20)", 240, false), false), vec!["Progressive_Wallet", BOMBS]);
        assert_eq!(extra(t, &p("Buy Fish", 250, true), false), vec!["Progressive_Wallet"]);
        assert_eq!(rule_of("True", &[]), "True");
        assert_eq!(rule_of("is_adult", &["has_bottle"]), "(is_adult) and has_bottle");
    }

    #[test]
    fn the_remake_shelves_as_vanilla_still_win_and_deals_hold_their_pool_item() {
        let d: Data = Data::load().unwrap();
        let plain: World = world(&d).unwrap();
        let l: Layout = home().unwrap();
        let sd: Data = data_with(&d, &l).unwrap();
        let w: World = super::world(&sd, &[], &l).unwrap();
        assert_eq!(w.locs.len(), plain.locs.len());
        let v: Placement = vanilla_place(&w, &sd).unwrap();
        assert!(explore(&w, &v, &[]).won());
        for s in &table().unwrap().slots {
            assert_eq!(sd.vanilla_of(&s.name), Some(s.item.as_str()), "{}", s.name);
        }
        assert!(table().unwrap().slots.iter().any(|s| s.name == "KF Shop Right Side Top Right" && s.item.contains("Deku")));
        assert_eq!(d.vanilla_of("KF Shop Right Side Top Right"), Some("Buy Arrows (30)"));
        let m: Layout = make(&opts(Level::Deals(2)), "logic", crate::shops::layout::Room::any(64)).unwrap();
        let md: Data = data_with(&d, &m).unwrap();
        let mw: World = super::world(&md, &[], &m).unwrap();
        let mv: Placement = vanilla_place(&mw, &md).unwrap();
        for p in &m.places {
            let i: ItemId = mv.get(mw.loc(&p.loc).unwrap()).unwrap();
            assert_eq!(mw.items.names[i], if p.deal { p.pool.as_str() } else { p.item.as_str() });
        }
    }

    #[test]
    fn a_six_hundred_rupee_tunic_needs_both_wallets() {
        let d: Data = Data::load().unwrap();
        let l: Layout = home().unwrap();
        let tunic: &str = "GC Shop Left Side Bottom Right";
        assert_eq!(l.get(tunic).map(|p| (p.item.as_str(), p.price)), Some(("Buy Goron Tunic", 600)));
        let sd: Data = data_with(&d, &l).unwrap();
        let w: World = super::world(&sd, &[], &l).unwrap();
        let wallet: ItemId = w.item("Progressive Wallet").unwrap();
        let mut v: Placement = vanilla_place(&w, &sd).unwrap();
        let junk: ItemId = w.item("Rupees (5)").unwrap();
        for x in &w.real {
            if v.get(*x) == Some(wallet) {
                v.put(*x, junk);
            }
        }
        let at = |extra: &[ItemId]| -> bool {
            let s: Search = explore(&w, &v, extra);
            s.loc_access(w.loc(tunic).unwrap())
        };
        assert!(!at(&[]));
        assert!(!at(&[wallet]));
        assert!(at(&[wallet, wallet]));
    }

    pub(crate) fn rule_in(s: &Spec, name: &str) -> String {
        for f in &s.regions {
            let Json::Arr(rs) = f else {
                continue;
            };
            for r in rs {
                if let Some(t) = r.get("locations").and_then(|ls| ls.get(name)).and_then(|t| t.as_str()) {
                    return t.to_string();
                }
            }
        }
        panic!("no rule for {name}")
    }

    fn shelves(over: &[(&str, &str)], prices: &[i32]) -> Vec<String> {
        let d: Data = Data::load().unwrap();
        let mut l: Layout = home().unwrap();
        for (i, p) in prices.iter().enumerate() {
            l.places[i].price = *p;
        }
        let mut s: Spec = spec(&d, over).unwrap();
        patch(&mut s, &l).unwrap();
        (0..prices.len()).map(|i| rule_in(&s, &l.places[i].loc)).collect()
    }

    #[test]
    fn with_the_child_wallet_a_shelf_needs_one_wallet_per_step_and_without_it_keeps_todays_rule() {
        let on: Vec<String> = shelves(&[(crate::child_wallet::LOGIC, "true")], &[150, 300, 600]);
        assert!(on[0].contains("Progressive_Wallet") && !on[0].contains("(Progressive_Wallet, "), "{}", on[0]);
        assert!(on[1].contains("(Progressive_Wallet, 2)"), "{}", on[1]);
        assert!(on[2].contains("(Progressive_Wallet, 3)"), "{}", on[2]);
        let off: Vec<String> = shelves(&[], &[150, 300, 600]);
        assert!(!off[0].contains("Progressive_Wallet"), "{}", off[0]);
        assert!(off[1].contains("Progressive_Wallet") && !off[1].contains("(Progressive_Wallet, "), "{}", off[1]);
        assert!(off[2].contains("(Progressive_Wallet, 2)"), "{}", off[2]);
    }

    #[test]
    fn with_the_child_wallet_the_skulltula_shop_gate_counts_upgrades_above_the_child_wallet() {
        let ev: &str = crate::skull_repeat::shop_rule();
        let k: &str = crate::skull_repeat::KEY_SHOPS;
        let t: (&str, &str) = (crate::skull_repeat::KEY_TOKENS, "50");
        let c: (&str, &str) = (crate::child_wallet::LOGIC, "true");
        let adult: Vec<String> = shelves(&[c, t, (k, "1")], &[300, 150]);
        assert!(adult[0].contains(ev) && adult[0].contains("(Progressive_Wallet, 2)"), "{}", adult[0]);
        assert!(!adult[1].contains(ev) && adult[1].contains("Progressive_Wallet"), "{}", adult[1]);
        let giant: Vec<String> = shelves(&[c, t, (k, "2")], &[600, 300]);
        assert!(giant[0].contains(ev) && giant[0].contains("(Progressive_Wallet, 3)"), "{}", giant[0]);
        assert!(!giant[1].contains(ev) && giant[1].contains("(Progressive_Wallet, 2)"), "{}", giant[1]);
    }

    #[test]
    fn a_free_wallet_deal_needs_no_wallet_with_the_child_wallet_shuffled() {
        assert_eq!(price::rule_for(0, true), None);
        let t: &Table = table().unwrap();
        let o: Opts = Opts { prices: Prices::Wallet(crate::wallet_prices::Weights { w: [100, 0, 0, 0], affordable: false }), ..opts(Level::Deals(4)) };
        let l: Layout = make(&o, "free deals", crate::shops::layout::Room::any(64)).unwrap();
        assert_eq!(l.deal_count(), 32);
        let d: Data = Data::load().unwrap();
        let mut s: Spec = spec(&d, &[(crate::child_wallet::LOGIC, "true")]).unwrap();
        patch(&mut s, &l).unwrap();
        for p in l.deals() {
            assert_eq!(p.price, 0, "{}", p.loc);
            assert!(extra(t, p, true).is_empty(), "{}: {:?}", p.loc, extra(t, p, true));
            let r: String = rule_in(&s, &p.loc);
            assert!(!r.contains("Progressive_Wallet"), "{}: {r}", p.loc);
        }
    }

    const PW1: Option<&str> = Some("Progressive_Wallet");
    const PW2: Option<&str> = Some("(Progressive_Wallet, 2)");
    const PW3: Option<&str> = Some("(Progressive_Wallet, 3)");

    fn logic_settings(over: &[(&str, &str)]) -> crate::logic_val::Settings {
        let d: Data = Data::load().unwrap();
        spec(&d, over).unwrap().settings
    }

    fn skull_over(child: bool, shops: &'static str) -> Vec<(&'static str, &'static str)> {
        let mut o: Vec<(&'static str, &'static str)> = vec![(crate::skull_repeat::KEY_TOKENS, "50"), (crate::skull_repeat::KEY_SHOPS, shops)];
        if child {
            o.push((crate::child_wallet::LOGIC, "true"));
        }
        o
    }

    #[test]
    fn price_rules_give_the_wallet_rule_of_the_price_and_no_skulltula_rule_without_pricey_purchases() {
        let plain: crate::logic_val::Settings = logic_settings(&[]);
        for (p, want) in [(0, None), (5, None), (200, None), (205, PW1), (300, PW1), (500, PW1), (505, PW2), (600, PW2), (995, PW2)] {
            assert_eq!(price_rules(&plain, p), (want, None), "{p}");
        }
        let child: crate::logic_val::Settings = logic_settings(&[(crate::child_wallet::LOGIC, "true")]);
        for (p, want) in [(0, None), (5, PW1), (200, PW1), (205, PW2), (300, PW2), (500, PW2), (505, PW3), (600, PW3), (995, PW3)] {
            assert_eq!(price_rules(&child, p), (want, None), "{p}");
        }
    }

    #[test]
    fn price_rules_add_the_skulltula_rule_from_the_chosen_wallet_up() {
        let ev: Option<&str> = Some(crate::skull_repeat::shop_rule());
        let adult: crate::logic_val::Settings = logic_settings(&skull_over(false, "1"));
        assert_eq!(price_rules(&adult, 0), (None, None));
        assert_eq!(price_rules(&adult, 200), (None, None));
        assert_eq!(price_rules(&adult, 300), (PW1, ev));
        assert_eq!(price_rules(&adult, 600), (PW2, ev));
        let giant: crate::logic_val::Settings = logic_settings(&skull_over(false, "2"));
        assert_eq!(price_rules(&giant, 300), (PW1, None));
        assert_eq!(price_rules(&giant, 600), (PW2, ev));
        let kid_adult: crate::logic_val::Settings = logic_settings(&skull_over(true, "1"));
        assert_eq!(price_rules(&kid_adult, 0), (None, None));
        assert_eq!(price_rules(&kid_adult, 200), (PW1, None));
        assert_eq!(price_rules(&kid_adult, 300), (PW2, ev));
        let kid_giant: crate::logic_val::Settings = logic_settings(&skull_over(true, "2"));
        assert_eq!(price_rules(&kid_giant, 300), (PW2, None));
        assert_eq!(price_rules(&kid_giant, 600), (PW3, ev));
    }

    #[test]
    fn price_rules_and_the_shop_patch_add_the_skulltula_rule_at_the_same_prices() {
        let ev: &str = crate::skull_repeat::shop_rule();
        let prices: [i32; 9] = [0, 5, 200, 205, 300, 500, 505, 600, 995];
        let mut hits: usize = 0;
        for child in [false, true] {
            for shops in ["1", "2"] {
                let o: Vec<(&str, &str)> = skull_over(child, shops);
                let ls: crate::logic_val::Settings = logic_settings(&o);
                let got: Vec<String> = shelves(&o, &prices);
                for (i, p) in prices.iter().enumerate() {
                    let (_, sk): (Option<&str>, Option<&str>) = price_rules(&ls, *p);
                    assert_eq!(got[i].contains(ev), sk.is_some(), "child {child} shops {shops} price {p}: {}", got[i]);
                    hits += usize::from(sk.is_some());
                }
            }
        }
        assert!(hits > 0);
    }

    fn shelf_text(over: &[(&str, &str)], l: &Layout) -> String {
        let d: Data = Data::load().unwrap();
        let mut s: Spec = spec(&d, over).unwrap();
        patch(&mut s, l).unwrap();
        l.places.iter().map(|p| format!("{}={}\n", p.loc, rule_in(&s, &p.loc))).collect()
    }

    const SHELF_PINS: [u64; 12] = [
        2639465136734657675, 7154147386874123295, 11569011679213629755, 4960427359315339809, 9320633835814819412, 15856033402934195108,
        17357571775555172627, 13631583753108422904, 1106158095226613152, 14708268460164956760, 3088913718139203469, 16686723125075364568,
    ];

    #[test]
    fn every_shop_shelf_rule_keeps_its_text_on_the_home_and_a_deals_4_layout() {
        let h: Layout = home().unwrap();
        let m: Layout = make(&opts(Level::Deals(4)), "shelf pin", crate::shops::layout::Room::any(64)).unwrap();
        let c: (&str, &str) = (crate::child_wallet::LOGIC, "true");
        let overs: [Vec<(&str, &str)>; 6] = [vec![], skull_over(false, "1"), skull_over(false, "2"), vec![c], skull_over(true, "1"), skull_over(true, "2")];
        let mut got: Vec<u64> = Vec::new();
        for l in [&h, &m] {
            for o in &overs {
                let t: String = shelf_text(o, l);
                got.push(Rng::from_text(&t).next_u64());
            }
        }
        let plain: String = shelf_text(&[], &h);
        assert!(plain.contains(BOTTLE) && plain.contains(BOMBS), "{plain}");
        assert_eq!(got, SHELF_PINS.to_vec());
    }
}