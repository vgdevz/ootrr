use std::collections::{BTreeSet as BS, HashMap as Map};

use crate::enemy_rando::data::{Data as Ed, Placement as Pl, Scope as Sc, Source as Sr};
use crate::enemy_rando::plan::Pick as Pk;
use crate::enemy_insanity::pick::passes;
use crate::error::{Error as E, Res};
use crate::logic_json::Json as Lj;
use crate::pot_slice::rocks::{put, Spot};
use crate::slice::enemy_rules::per_placement_term_with;
use crate::world::Spec;

pub(crate) fn members<'a>(d: &'a Ed, p: &'a Pl) -> Vec<&'a Pl> {
    let found: Vec<&Pl> = match p.hash {
        Some(h) => d.at_hash(h).into_iter().filter(|m| m.source == Sr::Vanilla && m.scope == Sc::Enemy).collect(),
        None => Vec::new(),
    };
    passing(d, p, found)
}

pub(crate) fn kept<'a>(d: &Ed, found: Vec<&'a Pl>) -> Vec<&'a Pl> {
    found.into_iter().filter(|m| passes(d, m)).collect()
}

fn passing<'a>(d: &Ed, p: &'a Pl, found: Vec<&'a Pl>) -> Vec<&'a Pl> {
    let mut out: Vec<&Pl> = kept(d, found);
    if out.is_empty() {
        out.push(p);
    }
    out
}

pub fn rule_of(d: &Ed, ms: &[&Pl], by: &Map<&str, &str>) -> Res<String> {
    rule_of_with(d, ms, by, &Map::new())
}

pub fn rule_of_with(d: &Ed, ms: &[&Pl], by: &Map<&str, &str>, held: &Map<String, String>) -> Res<String> {
    let mut terms: BS<String> = BS::new();
    for m in ms {
        terms.insert(per_placement_term_with(d, m, by, held)?);
    }
    Ok(match terms.len() {
        1 => terms.into_iter().collect::<Vec<String>>().remove(0),
        _ => terms.into_iter().map(|t| format!("({t})")).collect::<Vec<String>>().join(" or "),
    })
}

pub fn spots(d: &Ed, counted: &[&Pl], picks: &[Pk]) -> Res<Vec<Spot>> {
    spots_mode(d, counted, picks, crate::enemy_souls::Mode::Off)
}

pub fn spots_mode(d: &Ed, counted: &[&Pl], picks: &[Pk], mode: crate::enemy_souls::Mode) -> Res<Vec<Spot>> {
    let by: Map<&str, &str> = picks.iter().map(|k| (k.id.as_str(), k.to.as_str())).collect();
    let held: Map<String, String> = if mode.on() { crate::slice::enemy_rules::souled_mode(d, picks, mode) } else { Map::new() };
    let mut seen: BS<&str> = BS::new();
    let mut out: Vec<Spot> = Vec::with_capacity(counted.len());
    for p in counted {
        let name: &str = p.drop.as_deref().ok_or_else(|| E::Msg(format!("enemy items: {} is counted but has no drop.location", p.id)))?;
        let region: &str = p.region.as_deref().ok_or_else(|| E::Msg(format!("enemy items: {} is counted but has no region", p.id)))?;
        if !seen.insert(name) {
            return Err(E::Msg(format!("enemy items: the location name {name} is used by more than one placement")));
        }
        out.push(Spot { name: name.to_string(), region: region.to_string(), rule: rule_of_with(d, &members(d, p), &by, &held)? });
    }
    Ok(out)
}

pub fn apply_with(files: &mut [Lj], spots: &[Spot]) -> Res<usize> {
    for s in spots {
        match put(files, s)? {
            1 => {}
            n => return Err(E::Msg(format!("enemy items: {} found {n} regions named {} instead of one", s.name, s.region))),
        }
    }
    Ok(spots.len())
}

pub fn patch(s: &mut Spec, d: &Ed, counted: &[&Pl], picks: &[Pk]) -> Res<Vec<Spot>> {
    patch_mode(s, d, counted, picks, crate::enemy_souls::Mode::Off)
}

pub fn patch_mode(s: &mut Spec, d: &Ed, counted: &[&Pl], picks: &[Pk], mode: crate::enemy_souls::Mode) -> Res<Vec<Spot>> {
    let sp: Vec<Spot> = spots_mode(d, counted, picks, mode)?;
    apply_with(&mut s.regions, &sp)?;
    Ok(sp)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::BTreeMap as BM;

    use crate::enemy_rando::data::{data, Age, Death};
    use crate::enemy_rando::plan::{fits_for, planned, Fits, Plan};
    use crate::enemy_rando::swap_mix::Mix;
    use crate::enemy_insanity::pick::add;
    use crate::slice::data::Data as SliceData;
    use crate::slice::enemy_rules::per_placement_term;
    use crate::slice::logic::{spec, world, world_from};
    use crate::slice::support::Mode;
    use crate::world::World;

    const KILLS: [(&str, &str); 1] = [(crate::enemy_rando::kill_gen::KEY, crate::enemy_rando::kill_gen::ON)];

    pub(crate) fn proven() -> Ed {
        let mut d: Ed = data().unwrap().clone();
        for k in d.kinds.values_mut() {
            k.holds_item = Some(true);
            k.dies = Some(Death::Once);
        }
        let mut n: usize = 0;
        for p in d.placements.iter_mut().filter(|p| p.source == Sr::Vanilla && p.scope == Sc::Enemy) {
            if p.region.is_some() {
                p.item_spot = Some([0.0, 0.0, 0.0]);
                n += 1;
                p.drop = Some(format!("Test Enemy {n}"));
            }
        }
        d
    }

    fn counted<'a>(d: &'a Ed, w: &World) -> Vec<&'a Pl> {
        let mut left: BM<String, usize> = BM::new();
        add(d, w, Mode::All, &mut left).1
    }

    pub(crate) fn built(d: &Ed, seed: &str) -> (World, Vec<Pk>, Vec<String>) {
        let sd: SliceData = SliceData::load().unwrap();
        let w: World = world(&sd).unwrap();
        let f: Fits = fits_for(d, true);
        let plan: Plan = planned(seed, Mix::PureRandom, d, &f, &[]).unwrap();
        let c: Vec<&Pl> = counted(d, &w);
        let mut sp: crate::world::Spec = spec(&sd, &KILLS).unwrap();
        patch(&mut sp, d, &c, &plan.picks).unwrap();
        let names: Vec<String> = c.iter().map(|p| p.drop.clone().unwrap()).collect();
        (world_from(sp).unwrap(), plan.picks, names)
    }

    fn lj(t: &str) -> Lj {
        crate::logic_json::parse(t).unwrap()
    }

    #[test]
    fn a_location_must_land_in_exactly_one_region() {
        let mut f: Vec<Lj> = vec![lj("[{\"region_name\":\"R\",\"locations\":{\"A\":\"True\"}},{\"region_name\":\"S\"}]")];
        let a: Spot = Spot { name: "R Enemy 1".to_string(), region: "R".to_string(), rule: "is_child and can_kill_x".to_string() };
        let b: Spot = Spot { name: "S Enemy 1".to_string(), region: "S".to_string(), rule: "can_kill_y".to_string() };
        assert_eq!(apply_with(&mut f, &[a, b]).unwrap(), 2);
        assert_eq!(f[0], lj("[{\"region_name\":\"R\",\"locations\":{\"A\":\"True\",\"R Enemy 1\":\"is_child and can_kill_x\"}},{\"region_name\":\"S\",\"locations\":{\"S Enemy 1\":\"can_kill_y\"}}]"));
        let none: Spot = Spot { name: "X".to_string(), region: "Nowhere".to_string(), rule: "True".to_string() };
        assert!(apply_with(&mut f, &[none]).unwrap_err().to_string().contains("found 0 regions"));
        let mut twice: Vec<Lj> = vec![lj("[{\"region_name\":\"R\"},{\"region_name\":\"R\"}]")];
        let again: Spot = Spot { name: "Y".to_string(), region: "R".to_string(), rule: "True".to_string() };
        assert!(apply_with(&mut twice, &[again]).unwrap_err().to_string().contains("found 2 regions"));
    }

    #[test]
    fn a_counted_placement_without_a_name_a_region_or_a_kill_rule_is_an_error() {
        let d: Ed = proven();
        let p: &Pl = d.placements.iter().find(|p| p.drop.is_some() && p.region.is_some()).unwrap();
        assert!(spots(&d, &[p], &[]).is_ok());
        let mut a: Pl = p.clone();
        a.drop = None;
        assert!(spots(&d, &[&a], &[]).unwrap_err().to_string().contains("no drop.location"));
        let mut b: Pl = p.clone();
        b.region = None;
        assert!(spots(&d, &[&b], &[]).unwrap_err().to_string().contains("no region"));
        assert!(spots(&d, &[p, p], &[]).unwrap_err().to_string().contains("more than one"));
        let bare: &str = d.kinds.values().find(|k| k.can_kill.is_none()).map(|k| k.id.as_str()).unwrap();
        let pick: Pk = Pk { id: p.id.clone(), map: p.map.clone(), hash: p.hash.unwrap_or(0), from: p.kind.clone(), to: bare.to_string() };
        assert!(spots(&d, &[p], &[pick]).unwrap_err().to_string().contains("no kill helper"));
    }

    #[test]
    fn a_pair_is_one_location_with_a_term_for_each_age() {
        let e: Ed = proven();
        let mut child: Pl = e.placements.iter().find(|p| p.drop.is_some() && p.region.is_some()).unwrap().clone();
        let mut adult: Pl = child.clone();
        adult.id = format!("{}/twin", child.id);
        child.age = Age::Child;
        adult.age = Age::Adult;
        let other: &str = e.kinds.values().find(|k| k.can_kill.is_some() && k.can_kill != e.kinds[&child.kind].can_kill).map(|k| k.id.as_str()).unwrap();
        let by: Map<&str, &str> = [(adult.id.as_str(), other)].into_iter().collect();
        let k1: String = e.kinds[&child.kind].can_kill.clone().unwrap();
        let k2: String = e.kinds[other].can_kill.clone().unwrap();
        let want: BS<String> = [format!("(is_child and {k1})"), format!("(is_adult and {k2})")].into_iter().collect();
        let got: String = rule_of(&e, &[&child, &adult], &by).unwrap();
        assert_eq!(got.split(" or ").map(|s| s.to_string()).collect::<BS<String>>(), want);
        assert_eq!(rule_of(&e, &[&child, &child], &by).unwrap(), format!("is_child and {k1}"));
        assert_eq!(members(&e, &child).len(), 1);
    }

    #[test]
    fn the_term_is_the_age_the_kill_helper_of_the_final_kind_and_the_requires() {
        let d: Ed = proven();
        let p: &Pl = d.placements.iter().find(|p| p.drop.is_some() && p.can_be_swapped).unwrap();
        let k: String = d.kinds[&p.kind].can_kill.clone().unwrap();
        let by: Map<&str, &str> = Map::new();
        for (age, want) in [(Age::Child, format!("is_child and {k}")), (Age::Adult, format!("is_adult and {k}")), (Age::Both, k.clone())] {
            let mut q: Pl = p.clone();
            q.age = age;
            assert_eq!(per_placement_term(&d, &q, &by).unwrap(), want);
            q.requires = Some("can_use(Iron_Boots)".to_string());
            assert_eq!(per_placement_term(&d, &q, &by).unwrap(), format!("{want} and (can_use(Iron_Boots))"));
        }
        let other: &str = d.kinds.values().find(|x| x.can_kill.is_some() && x.can_kill.as_deref() != Some(&k)).map(|x| x.id.as_str()).unwrap();
        let by: Map<&str, &str> = [(p.id.as_str(), other)].into_iter().collect();
        assert!(per_placement_term(&d, p, &by).unwrap().contains(d.kinds[other].can_kill.as_deref().unwrap()));
    }

    #[test]
    fn at_pure_random_each_counted_location_names_the_picked_kinds_kill_helper() {
        let sd: SliceData = SliceData::load().unwrap();
        let w: World = world(&sd).unwrap();
        let d: Ed = proven();
        let f: Fits = fits_for(&d, true);
        let mut checked: usize = 0;
        let mut changed: usize = 0;
        for s in 0..4 {
            let plan: Plan = planned(&format!("insane-{s}"), Mix::PureRandom, &d, &f, &[]).unwrap();
            let by: Map<&str, &str> = plan.picks.iter().map(|k| (k.id.as_str(), k.to.as_str())).collect();
            let c: Vec<&Pl> = counted(&d, &w);
            let sp: Vec<Spot> = spots(&d, &c, &plan.picks).unwrap();
            assert_eq!(sp.len(), c.len());
            for (p, x) in c.iter().zip(&sp) {
                let kind: &str = by.get(p.id.as_str()).copied().unwrap_or(p.kind.as_str());
                assert!(x.rule.contains(d.kinds[kind].can_kill.as_deref().unwrap()), "{} {} {}", p.id, kind, x.rule);
                checked += 1;
                changed += usize::from(kind != p.kind);
            }
            let mut sp2: crate::world::Spec = spec(&SliceData::load().unwrap(), &KILLS).unwrap();
            patch(&mut sp2, &d, &c, &plan.picks).unwrap();
            let w2: World = world_from(sp2).unwrap();
            assert!(sp.iter().all(|x| w2.loc(&x.name).is_some()), "every counted location is in the built world");
        }
        println!("{checked} counted locations checked over 4 seeds, {changed} of them with a kind other than the vanilla one (fixture: every kind proven, names and spots filled; real rows have neither yet)");
        assert!(checked > 100 && changed > 0);
    }

    #[test]
    fn a_kill_helper_holds_the_soul_of_its_family_unless_the_kind_has_none() {
        let d: &Ed = data().unwrap();
        let fams: BM<String, Vec<&crate::enemy_rando::data::Kind>> = crate::enemy_rando::kill_gen::families(d).unwrap();
        let (mut with, mut without): (usize, usize) = (0, 0);
        for k in d.kinds.values().filter(|k| k.can_kill.is_some() && !k.soul_exempt) {
            let f: &String = k.can_kill.as_ref().unwrap();
            let text: String = crate::enemy_rando::kill_gen::rule(f, &fams[f]).unwrap();
            let p: Pl = Pl { drop: Some("n".to_string()), requires: None, age: Age::Both, kind: k.id.clone(), ..d.placements.iter().find(|p| p.source == Sr::Vanilla).unwrap().clone() };
            let t: String = per_placement_term(d, &p, &Map::new()).unwrap();
            assert_eq!(t, *f);
            match &k.soul {
                Some(s) => {
                    assert!(text.starts_with(&format!("has_soul({s}) and (")), "{} {text}", k.id);
                    with += 1;
                }
                None => {
                    assert!(!text.contains("has_soul"), "{} {text}", k.id);
                    without += 1;
                }
            }
        }
        println!("{with} kinds whose helper asks for the family soul, {without} whose helper has none (has_soul is True with Enemy Souls off; the exempt flag is the enemy-souls branch's)");
        assert!(with > 0);
    }

    #[test]
    fn a_pair_rule_uses_only_the_members_that_pass_the_count_rule() {
        let e: Ed = proven();
        let base: Pl = e.placements.iter().find(|p| p.source == Sr::Vanilla && p.scope == Sc::Enemy && p.can_be_swapped && p.drop.is_some() && p.region.is_some() && p.hash.is_some() && p.room.is_none()).unwrap().clone();
        let k1: String = e.kinds[&base.kind].can_kill.clone().unwrap();
        let mut child: Pl = Pl { age: Age::Child, ..base.clone() };
        child.id = format!("{}/c", base.id);
        let mut adult: Pl = Pl { age: Age::Adult, ..base.clone() };
        adult.id = format!("{}/a", base.id);
        adult.item_spot = None;
        let all: Vec<&Pl> = vec![&child, &adult];
        assert!(passes(&e, &child) && !passes(&e, &adult));
        let both: String = rule_of(&e, &all, &Map::new()).unwrap();
        assert!(both.contains("is_adult"), "{both}");
        let kept: Vec<&Pl> = passing(&e, &child, all);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].id, child.id);
        assert_eq!(rule_of(&e, &kept, &Map::new()).unwrap(), format!("is_child and {k1}"));
        let alone: Vec<&Pl> = passing(&e, &adult, vec![&adult]);
        assert_eq!(alone.len(), 1);
    }

    #[test]
    fn world_for_with_insanity_and_pure_random_takes_the_same_picks_as_the_logic_side() {
        use crate::settings::{Settings as St, Value as V};
        let sd: SliceData = SliceData::load().unwrap();
        let mut st: St = St::default();
        st.set(crate::difficulty::RANDOMIZER, V::s("random")).unwrap();
        st.set(crate::enemy_insanity::plan::SETTING, V::s("all")).unwrap();
        let p: crate::slice::support::Plan = crate::slice::support::plan(&st).unwrap();
        assert_eq!(p.difficulty.insanity, Mode::All);
        assert_eq!(p.difficulty.mix, Mix::PureRandom);
        let mut total: usize = 0;
        for s in 0..3 {
            let seed: String = format!("world-for-{s}");
            let (_, got): (World, Vec<Pk>) = crate::slice::generate::world_for(&sd, &p, None, &seed, &[]).unwrap();
            let mut want: Vec<Pk> = crate::difficulty::picks(&p.difficulty, &seed, &[]).unwrap();
            let gate: Vec<Pk> = crate::difficulty::gate_picks(&p.difficulty, &seed, &want).unwrap();
            want.extend(gate);
            assert_eq!(got, want, "{seed}");
            total += got.len();
        }
        println!("world_for at insanity all and pure random: {total} picks over 3 seeds, equal to difficulty::picks");
        assert!(total > 0);
        let off: crate::slice::support::Plan = crate::slice::support::plan(&St::default()).unwrap();
        let (w, n): (World, Vec<Pk>) = crate::slice::generate::world_for(&sd, &off, None, "world-for-off", &[]).unwrap();
        let plain: String = format!("{:?}", crate::slice::logic::world_with(&sd, &off.logic()).unwrap().locs);
        assert!(n.is_empty() && format!("{:?}", w.locs) == plain);
    }

    #[test]
    fn with_insanity_off_nothing_is_injected_and_the_world_files_are_unchanged() {
        let sd: SliceData = SliceData::load().unwrap();
        let mut s: crate::world::Spec = spec(&sd, &KILLS).unwrap();
        let before: Vec<Lj> = s.regions.clone();
        assert!(patch(&mut s, data().unwrap(), &[], &[]).unwrap().is_empty());
        assert_eq!(s.regions, before);
        let w: World = world(&sd).unwrap();
        let mut left: BM<String, usize> = BM::new();
        assert!(add(data().unwrap(), &w, Mode::Off, &mut left).1.is_empty());
        let off: Fits = fits_for(data().unwrap(), false);
        let plain: Fits = crate::enemy_rando::plan::fits_of(data().unwrap());
        assert!(off.must.is_empty());
        assert_eq!(off.at.iter().map(|a| a.iter().map(|k| k.id.as_str()).collect::<Vec<&str>>()).collect::<Vec<Vec<&str>>>(), plain.at.iter().map(|a| a.iter().map(|k| k.id.as_str()).collect::<Vec<&str>>()).collect::<Vec<Vec<&str>>>());
        for s in 0..3 {
            let a: Plan = planned(&format!("off-{s}"), Mix::PureRandom, data().unwrap(), &off, &[]).unwrap();
            let b: Plan = planned(&format!("off-{s}"), Mix::PureRandom, data().unwrap(), &plain, &[]).unwrap();
            assert_eq!(a.picks, b.picks);
        }
        assert_eq!(crate::difficulty::Opts::default().insanity, Mode::Off);
    }

    #[test]
    fn regional_enemy_souls_requires_the_region_soul_on_bound_insanity_spots_and_stays_beatable() {
        use crate::difficulty::enemy_bound::{bound_mode, Verdict as Vd};
        use crate::enemy_souls::Mode as SM;
        use crate::enemy_souls::souls::{of_suffix, region_token};
        use crate::settings::{Settings as St, Value as V};
        use crate::slice::generate::{generate_data, seed_data, world_for, GenOpts, Generated};
        let d: Ed = proven();
        let sd: SliceData = SliceData::load().unwrap();
        let w: World = world(&sd).unwrap();
        let f: Fits = fits_for(&d, true);
        let plan: Plan = planned("reg-souls-insanity", Mix::PureRandom, &d, &f, &[]).unwrap();
        let c: Vec<&Pl> = counted(&d, &w);
        let sp: Vec<Spot> = spots_mode(&d, &c, &plan.picks, SM::Regional).unwrap();
        let by_id: Map<String, Vd> = bound_mode(&d, SM::Regional, &plan.picks, &[]).into_iter().map(|r| (r.id, r.verdict)).collect();
        let (mut bound, mut exempt): (usize, usize) = (0, 0);
        for (p, x) in c.iter().zip(&sp) {
            let mem: Vec<&Pl> = members(&d, p);
            let want: Vec<String> = mem.iter().filter_map(|m| match by_id.get(&m.id) {
                Some(Vd::Bound(s)) => of_suffix(s).map(region_token),
                _ => None,
            }).collect();
            if want.is_empty() {
                assert!(!x.rule.contains("_Soul"), "{} {}", p.id, x.rule);
                exempt += 1;
            } else {
                for tok in want {
                    assert!(x.rule.contains(tok.as_str()), "{} {} {}", p.id, tok, x.rule);
                }
                bound += 1;
            }
        }
        assert!(bound > 100 && exempt > 0, "bound={bound} exempt={exempt}");
        let mut st: St = St::default();
        st.set(crate::enemy_insanity::plan::SETTING, V::s("all")).unwrap();
        st.set(crate::difficulty::RANDOMIZER, V::s("random")).unwrap();
        st.set(crate::enemy_souls::SETTING, V::Bool(true)).unwrap();
        st.set(crate::enemy_souls::MODE_SETTING, V::s(crate::enemy_souls::MODE_REGIONAL)).unwrap();
        st.set(crate::qol::NAVI, V::s("dungeons")).unwrap();
        let g: Generated = generate_data(&sd, &st, "reg-souls-beat", &GenOpts::default()).unwrap();
        let gp: crate::slice::support::Plan = crate::slice::support::plan(&st).unwrap();
        let own: Option<SliceData> = seed_data(&sd, &gp, None).unwrap();
        let dd: &SliceData = own.as_ref().unwrap_or(&sd);
        let (mut gw, gpicks): (World, Vec<Pk>) = world_for(dd, &gp, None, "reg-souls-beat", &[]).unwrap();
        let ed: &Ed = data().unwrap();
        let mut left: BM<String, usize> = BM::new();
        let real_c: Vec<&Pl> = add(ed, &gw, Mode::All, &mut left).1;
        let real_sp: Vec<Spot> = spots_mode(ed, &real_c, &gpicks, SM::Regional).unwrap();
        let real_bound: Map<String, Vd> = bound_mode(ed, SM::Regional, &gpicks, &[]).into_iter().map(|r| (r.id, r.verdict)).collect();
        for (p, x) in real_c.iter().zip(&real_sp) {
            for m in members(ed, p) {
                if let Some(Vd::Bound(s)) = real_bound.get(&m.id) {
                    let tok: String = of_suffix(s).map(region_token).unwrap();
                    assert!(x.rule.contains(&tok), "{} {} {}", p.id, tok, x.rule);
                }
            }
        }
        crate::slice::starts::add(dd, &gp, &mut gw, "reg-souls-beat").unwrap();
        let mut pl: crate::world::Placement = crate::slice::fill::vanilla_place(&gw, dd).unwrap();
        for (loc, item) in &g.seed_file.placements {
            pl.put(gw.loc(loc).unwrap(), gw.item(item).unwrap());
        }
        assert!(crate::search::explore(&gw, &pl, &[]).won());
    }
}
