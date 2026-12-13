use crate::error::{Error as E, Res as R};
use crate::logic_items::ItemId as II;
use crate::slice::data::Data as D;
use crate::slice::support::Plan as PL;
use crate::world::{LocId as LI, Placement as PM, World as WO};

pub const SHORT: &str = "enemy souls: each soul takes the place of a junk item of the pool";

pub fn add(d: &D, w: &WO, p: &PL, free: &[LI], base: &mut PM, seed: &str) -> R<Vec<String>> {
    let all: &'static [crate::boss_souls::Boss] = p.enemy_souls_mode.souls();
    let start: Vec<&'static crate::boss_souls::Boss> = crate::enemy_souls::starting_souls_for(seed, p.enemy_souls_mode, p.starting_enemy_souls);
    let want: Vec<&'static crate::boss_souls::Boss> = all.iter().filter(|b| !start.iter().any(|x| x.item == b.item)).collect();
    let n: usize = want.len();
    let spots: Vec<LI> = crate::boss_souls::pool::spots(d, w, free, base);
    if spots.len() < n {
        return Err(E::Msg(format!("{SHORT}: the pool has {} left and the {n} souls need one each. Shuffle chests (all or dungeons), freestanding items, pots or more checks", spots.len())));
    }
    for b in &want {
        let h: usize = crate::boss_souls::pool::homes(d, w, p, free, b);
        if h < n {
            return Err(E::Msg(format!("enemy souls: only {h} shuffled spots can hold {}, shuffle more chests, NPC gifts, freestanding items, shops or Gold Skulltulas", b.item)));
        }
    }
    let mut picked: Vec<(LI, II)> = Vec::with_capacity(n);
    for (b, l) in want.iter().zip(spots) {
        let it: II = w.item(b.item).ok_or_else(|| E::Msg(format!("enemy souls: {} is not a logic item", b.item)))?;
        picked.push((l, it));
    }
    for (l, it) in picked {
        base.put(l, it);
    }
    let mut notes: Vec<String> = Vec::new();
    if n > 0 {
        notes.push(format!("Enemy souls: {n} low rupees of the pool became the {n} enemy souls."));
    }
    if !start.is_empty() {
        let names: Vec<&str> = start.iter().map(|b| b.item).collect();
        notes.push(format!("Starting enemy souls ({}): {}.", start.len(), names.join(", ")));
    }
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap as BM;

    use super::*;
    use crate::enemy_souls::souls::SOULS as SL;
    use crate::settings::presets::{builtin as bi, Preset as Pr};
    use crate::settings::{Settings as S, Value as V};
    use crate::slice::fill::vanilla_place as vp;
    use crate::slice::generate::{generate_data as gd, GenOpts as GO, Generated as Gn};
    use crate::slice::logic::world_with as ww;
    use crate::slice::support::plan as pl;

    fn on(base: &S, bosses: bool) -> S {
        let mut s: S = base.clone();
        s.set(crate::enemy_souls::SETTING, V::Bool(true)).unwrap();
        if bosses {
            crate::boss_souls::set(&mut s, crate::boss_souls::Mode::All).unwrap();
        }
        if s.text(crate::qol::NAVI).is_ok_and(|v| v == "off") {
            s.set(crate::qol::NAVI, V::s("dungeons")).unwrap();
        }
        s
    }

    #[test]
    fn every_enemy_soul_is_placed_exactly_once_in_every_preset_seed_that_is_not_refused() {
        let d: D = D::load().unwrap();
        let ps: Vec<Pr> = bi().unwrap();
        let mut built: usize = 0;
        for p in &ps {
            let base: S = p.apply(&S::default()).unwrap();
            for bosses in [false, true] {
                let s: S = on(&base, bosses);
                if let Err(e) = pl(&s) {
                    eprintln!("{} bosses {bosses}: the preset itself is refused, {e}", p.id);
                    continue;
                }
                for n in 0..2 {
                    let g: Gn = match gd(&d, &s, &format!("enemy souls {} {bosses} {n}", p.id), &GO::default()) {
                        Ok(g) => g,
                        Err(e) if e.to_string().contains(SHORT) => {
                            eprintln!("{} bosses {bosses} seed {n}: refused, {e}", p.id);
                            continue;
                        }
                        Err(e) => panic!("{} bosses {bosses} {n}: {e}", p.id),
                    };
                    let mut at: BM<&str, usize> = BM::new();
                    for it in g.seed_file.placements.values() {
                        if crate::enemy_souls::is_item(it) {
                            *at.entry(it.as_str()).or_default() += 1;
                        }
                    }
                    for b in &SL {
                        assert_eq!(at.get(b.item).copied(), Some(1), "{} bosses {bosses} {n}: {}", p.id, b.item);
                    }
                    assert_eq!(at.len(), SL.len());
                    built += 1;
                }
            }
        }
        eprintln!("{built} preset seeds placed all {} souls once", SL.len());
        assert!(built >= 2 * ps.len(), "{built}");
    }

    #[test]
    fn a_planted_short_pool_is_refused_and_leaves_the_pool_unchanged() {
        let d: D = D::load().unwrap();
        let s: S = on(&S::default(), false);
        let p: crate::slice::support::Plan = pl(&s).unwrap();
        let w: WO = ww(&d, &p.logic()).unwrap();
        let v: PM = vp(&w, &d).unwrap();
        let all: Vec<LI> = crate::boss_souls::pool::spots(&d, &w, &w.real, &v);
        assert!(all.len() >= SL.len(), "{}", all.len());
        let few: Vec<LI> = all.into_iter().take(SL.len() - 1).collect();
        let mut b: PM = v.clone();
        let e: String = add(&d, &w, &p, &few, &mut b, "short").unwrap_err().to_string();
        assert!(e.contains(SHORT) && e.contains("the pool has 38 left and the 39 souls need one each"), "{e}");
        assert!((0..w.locs.len()).all(|l| b.get(l) == v.get(l)));
        let mut none: PM = v.clone();
        assert!(add(&d, &w, &p, &[], &mut none, "short").is_err());
        assert!((0..w.locs.len()).all(|l| none.get(l) == v.get(l)));
    }

    #[test]
    fn with_the_setting_off_default_seeds_and_reports_are_unchanged() {
        let d: D = D::load().unwrap();
        for n in 0..3 {
            let a: Gn = gd(&d, &S::default(), &format!("enemy souls off {n}"), &GO::default()).unwrap();
            let mut s: S = S::default();
            s.set(crate::enemy_souls::SETTING, V::Bool(false)).unwrap();
            let b: Gn = gd(&d, &s, &format!("enemy souls off {n}"), &GO::default()).unwrap();
            assert_eq!(a.seed_file.placements, b.seed_file.placements);
            assert_eq!(a.report, b.report);
            assert!(a.seed_file.placements.values().all(|i| !crate::enemy_souls::is_item(i)));
        }
    }

    #[test]
    fn starting_enemy_souls_leave_the_pool_and_still_generate_beatable_seeds() {
        let d: D = D::load().unwrap();
        let mut s: S = on(&S::default(), false);
        s.set(crate::enemy_souls::START_SETTING, V::Int(10)).unwrap();
        let g: Gn = gd(&d, &s, "start-ten-souls", &GO::default()).unwrap();
        let start: Vec<&'static crate::boss_souls::Boss> = crate::enemy_souls::starting_souls("start-ten-souls", 10);
        let placed: Vec<&String> = g.seed_file.placements.values().filter(|i| crate::enemy_souls::is_item(i)).collect();
        assert_eq!(placed.len(), SL.len() - 10);
        for b in &start {
            assert!(!placed.iter().any(|i| i.as_str() == b.item), "starting soul {} was also placed", b.item);
        }
        assert!(g.report.contains("Starting enemy souls (10):"));
    }

    #[test]
    fn regional_enemy_souls_places_all_32_region_souls_and_supports_starting_souls() {
        let d: D = D::load().unwrap();
        let mut s: S = on(&S::default(), false);
        s.set(crate::enemy_souls::MODE_SETTING, V::s(crate::enemy_souls::MODE_REGIONAL)).unwrap();
        let g: Gn = gd(&d, &s, "regional-souls", &GO::default()).unwrap();
        let placed: Vec<&String> = g.seed_file.placements.values().filter(|i| crate::enemy_souls::is_item(i)).collect();
        assert_eq!(placed.len(), crate::enemy_souls::souls::REGIONS.len());
        for b in &crate::enemy_souls::souls::REGIONS {
            assert_eq!(placed.iter().filter(|i| i.as_str() == b.item).count(), 1, "{}", b.item);
        }
        let mut s2: S = s.clone();
        s2.set(crate::enemy_souls::START_SETTING, V::Int(4)).unwrap();
        let g2: Gn = gd(&d, &s2, "regional-souls-start", &GO::default()).unwrap();
        let placed2: Vec<&String> = g2.seed_file.placements.values().filter(|i| crate::enemy_souls::is_item(i)).collect();
        assert_eq!(placed2.len(), crate::enemy_souls::souls::REGIONS.len() - 4);
        assert!(g2.report.contains("Starting enemy souls (4):"));
    }
}
