use std::collections::BTreeMap as BM;

use crate::error::{Error as E, Res};
use crate::shelf::{Job, What};
use crate::shops::data::{table, Shop, Slot, Table};
use crate::progressive::FAMILIES;
use crate::shops::layout::Layout;
use crate::shops::rules::{class, Class};
use crate::slice::data::Data;

pub fn job(t: &Table, s: &Slot, what: What) -> Res<Job> {
    let sh: &Shop = t.shop(&s.shop).ok_or_else(|| E::Msg(format!("{} has no shop", s.name)))?;
    Ok(Job { label: s.name.clone(), shop: s.shop.clone(), slot: s.slot, keepers: sh.keepers.clone(), bancs: sh.bancs.clone(), counters: s.counters.clone(), what, tiered: None })
}

pub fn deal(d: &Data, item: &str, tier: Option<&str>, price: i32) -> Res<What> {
    let t: &Table = table()?;
    if let Some(p) = crate::dungeon_packs::of(d, item) {
        return Ok(What::Deal { item: p.name(), price, model: None });
    }
    if item == crate::triforce::ITEM {
        return Ok(What::Deal { item: crate::triforce_look::PACK.to_string(), price, model: None });
    }
    // Sold as its pickup, which never goes to the pouch: a second copy is never "full".
    if let Some(p) = d.item(item).and_then(crate::ap::pickup::pick_of_item) {
        return Ok(What::Deal { item: p.pack, price, model: None });
    }
    let c: Class = class(d, item).ok_or_else(|| E::Msg(format!("{item} cannot be sold on a shelf by this build")))?;
    let actor = || d.item(item).and_then(|i| i.actor.clone()).ok_or_else(|| E::Msg(format!("{item} has no remake actor")));
    Ok(match c {
        Class::Stack => {
            let a: String = t.stack.iter().find(|(i, _)| i == item).map(|(_, a)| a.clone()).ok_or_else(|| E::Msg(format!("{item} has no shelf bundle")))?;
            What::Once { actor: a, price }
        }
        Class::Upgrade => {
            let a: &str = tier.ok_or_else(|| E::Msg(format!("{item} is an upgrade, the tier order names no tier for its shelf")))?;
            tier_deal(t, a, price)
        }
        Class::Song => What::Deal { item: actor()?, price, model: t.song_models.first().cloned() },
        Class::Unique | Class::Heart => What::Deal { item: actor()?, price, model: None },
    })
}

pub fn tier_deal(t: &Table, tier: &str, price: i32) -> What {
    What::Deal { item: tier.to_string(), price, model: donor(t, tier) }
}

pub fn donor(t: &Table, actor: &str) -> Option<String> {
    t.donors.iter().find(|(a, _)| a == actor).map(|(_, m)| m.clone())
}

/// The upgrade family a shelf deal of `item` sells tier by tier (shelf::hook), if it is one.
pub fn tiered_family(d: &Data, item: &str) -> Option<&'static str> {
    (class(d, item) == Some(Class::Upgrade)).then(|| d.family(item)).flatten()
}

/// One job per shelf slot of the seed's layout.
pub fn of(d: &Data, l: &Layout, views: &BM<String, String>) -> Res<Vec<Job>> {
    let t: &Table = table()?;
    let mut out: Vec<Job> = Vec::new();
    for s in &t.slots {
        let p = l.get(&s.name).ok_or_else(|| E::Msg(format!("the shop layout has no entry for {}", s.name)))?;
        let tiered: Option<&'static str> = if p.deal { tiered_family(d, &p.item) } else { None };
        let what: What = match (p.deal, tiered) {
            (true, Some(f)) => deal(d, &p.item, Some(shown(f, &s.name, views)?), p.price)?,
            (true, None) => deal(d, &p.item, None, p.price)?,
            (false, _) => What::Goods { actor: p.actor.clone(), price: p.price },
        };
        let mut j: Job = job(t, s, what)?;
        j.tiered = tiered;
        out.push(j);
    }
    Ok(out)
}

fn shown<'a>(f: &'static str, loc: &str, views: &'a BM<String, String>) -> Res<&'a str> {
    let t: &[&'static str] = crate::progressive::tiers(f)?;
    match views.get(loc) {
        None => t.first().copied().ok_or_else(|| E::Msg(format!("{f} has no tier"))),
        Some(v) if t.contains(&v.as_str()) => Ok(v.as_str()),
        Some(v) => Err(E::Msg(format!("{loc} shows {v}, which is no tier of {f}"))),
    }
}

pub fn parse(d: &Data, spec: &str) -> Res<Job> {
    let t: &Table = table()?;
    let (loc, rest) = spec.split_once('=').ok_or_else(|| E::Msg(format!("{spec} is not Location=Item@price")))?;
    let (item, price) = rest.rsplit_once('@').ok_or_else(|| E::Msg(format!("{spec} has no @price")))?;
    let price: i32 = price.trim().parse().map_err(|_| E::Msg(format!("{spec} has a price that is not a number")))?;
    if !(0..=999).contains(&price) {
        return Err(E::Msg(format!("{spec} has a price outside 0 to 999")));
    }
    let s: &Slot = t.slot(loc.trim()).ok_or_else(|| E::Msg(format!("{} is not a shelf slot, use a name like KF Shop Right Side Bottom Left", loc.trim())))?;
    let item: &str = crate::spoiler::unshown(item.trim());
    let tier: Option<(&str, &str)> = FAMILIES.iter().find(|(_, ts)| ts.contains(&item)).map(|(f, _)| (*f, item));
    let what: What = match (t.slots.iter().find(|x| x.item == item), tier) {
        (Some(g), _) => What::Goods { actor: g.actor.clone(), price },
        (None, Some((f, _))) if !t.upgrades.iter().any(|u| u == f) => return Err(E::Msg(format!("{item} cannot be sold on a shelf by this build"))),
        (None, Some((_, a))) => tier_deal(t, a, price),
        (None, None) => deal(d, item, None, price)?,
    };
    job(t, s, what)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::shops::layout::{fill_deals, make};
    use crate::shops::plan::{Level, Opts, Prices};
    use std::collections::BTreeMap as BM;

    const WALLET_SHELF: &str = "KF Shop Right Side Top Left";
    const OCARINA_SHELF: &str = "KF Shop Right Side Bottom Right";
    const PLAIN_SHELF: &str = "KF Shop Right Side Bottom Left";

    fn with_deals(deals: &[(&str, &str, i32)]) -> Layout {
        let mut l: Layout = crate::shops::layout::home().unwrap();
        for (loc, item, price) in deals {
            let p: &mut crate::shops::layout::Place = l.places.iter_mut().find(|p| p.loc == *loc).unwrap();
            p.deal = true;
            p.item = item.to_string();
            p.price = *price;
        }
        l
    }

    fn one<'a>(js: &'a [Job], loc: &str) -> &'a Job {
        js.iter().find(|j| j.label == loc).unwrap()
    }

    fn views(pairs: &[(&str, &str)]) -> BM<String, String> {
        pairs.iter().map(|(l, a)| (l.to_string(), a.to_string())).collect()
    }

    #[test]
    fn a_layout_becomes_one_job_per_slot() {
        let d: Data = Data::load().unwrap();
        let mut l: Layout = make(&Opts { level: Level::Deals(1), prices: Prices::Affordable, min: 10, max: 10, kinds: crate::shops::plan::Kinds::default() }, "jobs", crate::shops::layout::Room::any(64)).unwrap();
        let got: BM<String, String> = l.deals().map(|p| (p.loc.clone(), "Hover Boots".to_string())).collect();
        fill_deals(&mut l, &got).unwrap();
        let js: Vec<Job> = of(&d, &l, &BM::new()).unwrap();
        assert_eq!(js.len(), 64);
        let deals: Vec<&Job> = js.iter().filter(|j| matches!(j.what, What::Deal { .. })).collect();
        assert_eq!(deals.len(), 8);
        assert!(deals.iter().all(|j| j.shelf_actor() == "Shop_OOTRR_Item_HoverBoot_10"));
        let kf: &Job = js.iter().find(|j| j.shop == "KF Shop" && j.slot == 6).unwrap();
        assert_eq!(kf.keepers.len(), 3);
        assert_eq!(kf.counters.len(), 3);
    }

    #[test]
    fn hand_written_slots_parse() {
        let d: Data = Data::load().unwrap();
        let j: Job = parse(&d, "KF Shop Right Side Bottom Left=Boomerang@20").unwrap();
        assert_eq!((j.shop.as_str(), j.slot), ("KF Shop", 6));
        assert_eq!(j.what, What::Deal { item: "Item_Boomerang".into(), price: 20, model: None });
        assert_eq!(parse(&d, "Market Bazaar Right Side Bottom Left=Bombs (10)@15").unwrap().what, What::Once { actor: "Shop_BombBundle_02".into(), price: 15 });
        assert_eq!(parse(&d, "GC Shop Left Side Bottom Right=Item_Longshot@90").unwrap().what, What::Deal { item: "Item_Longshot".into(), price: 90, model: None });
        assert_eq!(parse(&d, "GC Shop Left Side Bottom Right=Minuet of Forest@40").unwrap().what, What::Deal { item: "Item_Melody_ForestMinuet".into(), price: 40, model: Some("Dm_Item_Sheik_Harp".into()) });
        assert_eq!(parse(&d, "Kak Bazaar Right Side Bottom Left=Piece of Heart@30").unwrap().what, What::Deal { item: "Obj_Heart_Piece".into(), price: 30, model: None });
        assert_eq!(parse(&d, "GC Shop Left Side Top Left=Buy Heart@5").unwrap().what, What::Goods { actor: "Shop_Heart".into(), price: 5 });
        assert!(parse(&d, "GC Shop Left Side Top Left=Progressive Hookshot@50").is_err());
        // Every upgrade family sells on a shelf now: a hand written tier keeps that tier, while the
        // family's own item names no tier and is refused.
        for bad in ["Bow", "Magic Meter", "Bomb Bag"] {
            assert!(parse(&d, &format!("GC Shop Left Side Bottom Right={bad}@40")).is_err(), "{bad}");
        }
        for tier in ["Item_Quiver_Large", "Item_BulletBag_Medium", "Item_BombBag_Medium", "Item_FairyBless_MP"] {
            let w: What = parse(&d, &format!("GC Shop Left Side Bottom Right={tier}@40")).unwrap().what;
            assert!(matches!(&w, What::Deal { item, price: 40, .. } if item == tier), "{tier} {w:?}");
        }
        assert_eq!(parse(&d, "GC Shop Left Side Bottom Right=Item_Gauntlet_Goron@40").unwrap().what, What::Deal { item: "Item_Gauntlet_Goron".into(), price: 40, model: None });
        assert_eq!(deal(&d, "Progressive Wallet", Some("Item_Wallet_Medium"), 25).unwrap(), What::Deal { item: "Item_Wallet_Medium".into(), price: 25, model: None });
        assert_eq!(deal(&d, "Progressive Strength Upgrade", Some("Item_Gauntlet_Silver"), 25).unwrap(), What::Deal { item: "Item_Gauntlet_Silver".into(), price: 25, model: None });
        assert!(deal(&d, "Progressive Strength Upgrade", None, 25).is_err());
        assert_eq!(parse(&d, "GC Shop Left Side Bottom Right=Small Key (Forest Temple)@50").unwrap().what, What::Deal { item: "Obj_SmallKey_ForestTemple".into(), price: 50, model: None });
        assert_eq!(parse(&d, "GC Shop Left Side Bottom Right=Small Key (Treasure Chest Game)@50").unwrap().what, What::Deal { item: "Obj_TCGKey_Market".into(), price: 50, model: None });
        assert!(parse(&d, "Nowhere=Boomerang@5").is_err());
        assert_eq!(parse(&d, "KF Shop Right Side Bottom Left=Boomerang@0").unwrap().what, What::Deal { item: "Item_Boomerang".into(), price: 0, model: None });
        assert!(parse(&d, "KF Shop Right Side Bottom Left=Boomerang@1000").is_err());
    }

    #[test]
    fn an_upgrade_deal_stands_with_the_tier_its_view_names() {
        let d: Data = Data::load().unwrap();
        let l: Layout = with_deals(&[(WALLET_SHELF, "Progressive Wallet", 55)]);
        let js: Vec<Job> = of(&d, &l, &views(&[(WALLET_SHELF, "Item_Wallet_Large")])).unwrap();
        let j: &Job = one(&js, WALLET_SHELF);
        assert_eq!(j.what, What::Deal { item: "Item_Wallet_Large".into(), price: 55, model: None });
        assert_eq!(j.tiered, Some("Wallet"));
        assert_eq!(j.shelf_actor(), "Shop_OOTRR_Item_Wallet_Large_55");
    }

    #[test]
    fn an_ocarina_deal_viewed_as_the_ocarina_of_time_takes_that_tiers_donor() {
        let d: Data = Data::load().unwrap();
        let l: Layout = with_deals(&[(OCARINA_SHELF, "Ocarina", 40)]);
        let js: Vec<Job> = of(&d, &l, &views(&[(OCARINA_SHELF, "Item_Ocarina_Time")])).unwrap();
        let j: &Job = one(&js, OCARINA_SHELF);
        assert_eq!(j.what, What::Deal { item: "Item_Ocarina_Time".into(), price: 40, model: Some("Obj_Ocarina_Time".into()) });
        assert_eq!(j.tiered, Some("Ocarina"));
    }

    #[test]
    fn an_upgrade_deal_with_no_view_stands_with_the_first_tier_and_stays_tiered() {
        let d: Data = Data::load().unwrap();
        let l: Layout = with_deals(&[(WALLET_SHELF, "Progressive Wallet", 55), (OCARINA_SHELF, "Ocarina", 40)]);
        let js: Vec<Job> = of(&d, &l, &BM::new()).unwrap();
        let w: &Job = one(&js, WALLET_SHELF);
        assert_eq!(w.what, What::Deal { item: "Item_Wallet_Medium".into(), price: 55, model: None });
        assert_eq!(w.tiered, Some("Wallet"));
        let o: &Job = one(&js, OCARINA_SHELF);
        assert_eq!(o.what, What::Deal { item: "Item_Ocarina_Fairy".into(), price: 40, model: Some("Dm_Item_Ocarina_Fairy".into()) });
        assert_eq!(o.tiered, Some("Ocarina"));
    }

    #[test]
    fn a_view_that_is_no_tier_of_the_deals_family_is_an_error_naming_the_location() {
        let d: Data = Data::load().unwrap();
        let l: Layout = with_deals(&[(WALLET_SHELF, "Progressive Wallet", 55)]);
        for bad in ["Item_Ocarina_Time", "Item_Wallet_Small", "Item_Boomerang"] {
            let r: Res<Vec<Job>> = of(&d, &l, &views(&[(WALLET_SHELF, bad)]));
            let e: String = r.as_ref().err().map(|e| e.to_string()).unwrap_or_default();
            assert!(r.is_err() && e.contains(WALLET_SHELF), "{bad}: of returned {} with error {e:?}", if r.is_ok() { "Ok" } else { "Err" });
        }
    }

    #[test]
    fn goods_and_deals_of_no_upgrade_ignore_the_views() {
        let d: Data = Data::load().unwrap();
        let l: Layout = with_deals(&[(PLAIN_SHELF, "Boomerang", 20), (OCARINA_SHELF, "Hover Boots", 30)]);
        let before: Vec<Job> = of(&d, &l, &BM::new()).unwrap();
        let all: BM<String, String> = l.places.iter().map(|p| (p.loc.clone(), "Item_Wallet_Large".to_string())).collect();
        assert_eq!(of(&d, &l, &all).unwrap(), before);
        assert_eq!(one(&before, PLAIN_SHELF).what, What::Deal { item: "Item_Boomerang".into(), price: 20, model: None });
        assert!(before.iter().all(|j| j.tiered.is_none()));
    }
}
