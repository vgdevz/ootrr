use std::collections::{BTreeSet as Set, HashMap as Map};

use crate::enemy_rando::data::{Data as Ed, Gate as Eg, Scope as Sc, Source as Sr};
use crate::enemy_rando::plan::Pick as Pk;
use crate::error::{Error as E, Res};
use crate::logic_json::Json;
use crate::world::Spec;

pub const SPOTS: &[&str] = &["locations", "events"];
pub const EXITS: &str = "exits";
pub const ARROW: &str = " -> ";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Term {
    pub gate: String,
    pub term: String,
    pub locations: Vec<String>,
    pub exits: Vec<(String, String)>,
}

fn and(rule: &mut Json, term: &str, what: &str) -> Res<()> {
    let Json::Str(old) = rule else {
        return Err(E::Msg(format!("enemy rules: the rule of {what} is not text")));
    };
    *old = format!("({}) and ({term})", old.trim());
    Ok(())
}

fn put(files: &mut [Json], from: Option<&str>, name: &str, term: &str) -> Res<usize> {
    let mut n: usize = 0;
    for f in files.iter_mut() {
        let Json::Arr(regions) = f else {
            continue;
        };
        for reg in regions.iter_mut() {
            let Json::Obj(fields) = reg else {
                continue;
            };
            let here: bool = from.is_none_or(|x| fields.iter().any(|(k, v)| k == "region_name" && v.as_str() == Some(x)));
            if !here {
                continue;
            }
            for (k, v) in fields.iter_mut() {
                let wanted: bool = if from.is_some() { k == EXITS } else { SPOTS.contains(&k.as_str()) };
                let Json::Obj(rows) = v else {
                    continue;
                };
                if !wanted {
                    continue;
                }
                for (row, rule) in rows.iter_mut() {
                    if row == name {
                        and(rule, term, name)?;
                        n += 1;
                    }
                }
            }
        }
    }
    Ok(n)
}

pub fn apply(files: &mut [Json], terms: &[Term]) -> Res<usize> {
    let mut done: usize = 0;
    for t in terms {
        for l in &t.locations {
            match put(files, None, l, &t.term)? {
                1 => done += 1,
                n => return Err(E::Msg(format!("enemy rules: {l} matched {n} logic locations instead of one"))),
            }
        }
        for (a, b) in &t.exits {
            match put(files, Some(a), b, &t.term)? {
                1 => done += 1,
                n => return Err(E::Msg(format!("enemy rules: the exit {a} -> {b} matched {n} times instead of once"))),
            }
        }
    }
    Ok(done)
}

fn way(s: &str, id: &str) -> Res<(String, String)> {
    s.split_once(ARROW).map(|(a, b)| (a.to_string(), b.to_string())).ok_or_else(|| E::Msg(format!("enemy rules: {id}: the way {s} is not written as region -> region")))
}

fn term_of(d: &Ed, g: &Eg, by: &Map<&str, &str>) -> Res<Option<String>> {
    let mut hs: Set<String> = Set::new();
    for w in &g.watches {
        let Some(p) = d.placement(&w.placement) else {
            continue;
        };
        let picked: Option<&str> = by.get(w.placement.as_str()).copied();
        if picked.is_none() && (p.source != Sr::Vanilla || p.scope != Sc::Enemy) {
            continue;
        }
        let kind: &str = picked.unwrap_or(p.kind.as_str());
        match d.kind(kind).and_then(|k| k.can_kill.as_ref()) {
            Some(h) => {
                hs.insert(h.clone());
            }
            None if picked.is_some() => return Err(E::Msg(format!("enemy rules: {kind} was picked for {} in the room {} but has no kill helper to ask of the logic", p.id, g.id))),
            None => {}
        }
    }
    Ok(if hs.is_empty() { None } else { Some(hs.into_iter().collect::<Vec<String>>().join(" and ")) })
}

pub fn terms(picks: &[Pk], d: &Ed) -> Res<Vec<Term>> {
    let by: Map<&str, &str> = picks.iter().map(|p| (p.id.as_str(), p.to.as_str())).collect();
    let mut out: Vec<Term> = Vec::new();
    for g in d.gates.values() {
        let Some(o) = g.opens.as_ref().filter(|_| g.is_gate && g.guards_can_be_swapped) else {
            continue;
        };
        if !g.watches.iter().any(|w| by.contains_key(w.placement.as_str())) || (o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty()) {
            continue;
        }
        let Some(term) = term_of(d, g, &by)? else {
            continue;
        };
        let exits: Vec<(String, String)> = o.exits.iter().chain(o.entries.iter()).map(|x| way(x, &g.id)).collect::<Res<Vec<(String, String)>>>()?;
        out.push(Term { gate: g.id.clone(), term, locations: o.locations.clone(), exits });
    }
    Ok(out)
}

pub fn patch_plan(s: &mut Spec, picks: &[Pk], d: &Ed) -> Res<Vec<Term>> {
    let t: Vec<Term> = terms(picks, d)?;
    apply(&mut s.regions, &t)?;
    Ok(t)
}

pub fn summary(picks: &[Pk], terms: &[Term]) -> String {
    let changed: Vec<&Pk> = picks.iter().filter(|p| p.from != p.to).collect();
    let maps: Set<&str> = changed.iter().map(|p| p.map.as_str()).collect();
    let spots: usize = terms.iter().map(|t| t.locations.len() + t.exits.len()).sum();
    if changed.is_empty() {
        return format!("Enemy gates: {} gates ask the logic for what kills their guards, on {spots} spots.", terms.len());
    }
    format!("Enemy randomizer: {} enemies change kind in {} maps. {} rooms with a door or chest behind their enemies ask the logic for what kills the new kinds, on {spots} spots.", changed.len(), maps.len(), terms.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemy_rando::data as ed;
    use crate::enemy_rando::plan as plan;
    use crate::enemy_rando::swap_mix::Mix as Mx;
    use crate::logic_json::parse;

    const KILLS: [(&str, &str); 1] = [(crate::enemy_rando::kill_gen::KEY, crate::enemy_rando::kill_gen::ON)];
    const JABU: &str = "InsideJabuJabuBelly/InsideJabuJabuBelly_Level_Room_09_Prefab_32ab";
    const ICE: &str = "IceCavern/IceCavern_Level_Room_01_Prefab_38f7";
    const FIRE: &str = "FireTemple/FireTemple_Level_Room_15_Prefab_e334";

    fn files() -> Vec<Json> {
        vec![parse(r#"[{"region_name": "A", "locations": {"Chest": "True", "Pot": "True"}, "events": {"Gate Open": "is_adult"}, "exits": {"B": "Small_Key", "C": "True"}}, {"region_name": "B", "locations": {"Other": "True"}, "exits": {"C": "True"}}]"#).unwrap()]
    }

    fn rule(f: &[Json], region: &str, part: &str, name: &str) -> String {
        f[0].as_arr().unwrap().iter().find(|r| r.get("region_name").and_then(|x| x.as_str()) == Some(region)).unwrap().get(part).unwrap().get(name).unwrap().as_str().unwrap().to_string()
    }

    #[test]
    fn terms_are_anded_onto_locations_events_and_exits_and_nothing_else() {
        let mut f: Vec<Json> = files();
        let t: Term = Term { gate: "g".to_string(), term: "kill_wolfos and kill_redead".to_string(), locations: vec!["Chest".to_string(), "Gate Open".to_string()], exits: vec![("A".to_string(), "B".to_string())] };
        assert_eq!(apply(&mut f, &[t]).unwrap(), 3);
        assert_eq!(rule(&f, "A", "locations", "Chest"), "(True) and (kill_wolfos and kill_redead)");
        assert_eq!(rule(&f, "A", "events", "Gate Open"), "(is_adult) and (kill_wolfos and kill_redead)");
        assert_eq!(rule(&f, "A", "exits", "B"), "(Small_Key) and (kill_wolfos and kill_redead)");
        assert_eq!(rule(&f, "A", "locations", "Pot"), "True");
        assert_eq!(rule(&f, "A", "exits", "C"), "True");
        assert_eq!(rule(&f, "B", "exits", "C"), "True");
    }

    fn all_to(gate: &str, kind: &str) -> Vec<Pk> {
        let d: &ed::Data = ed::data().unwrap();
        d.gate(gate)
            .unwrap()
            .watches
            .iter()
            .filter_map(|w| d.placement(&w.placement))
            .filter(|p| p.source == Sr::Vanilla && p.scope == Sc::Enemy)
            .map(|p| Pk { id: p.id.clone(), map: p.map.clone(), hash: p.hash.unwrap_or(0), from: p.kind.clone(), to: kind.to_string() })
            .collect()
    }

    fn forced(d: &crate::slice::data::Data, over: &[(&str, &str)], gate: &str, kind: &str) -> Res<crate::world::World> {
        let mut with: Vec<(&str, &str)> = over.to_vec();
        with.extend(KILLS);
        let mut s: Spec = crate::slice::logic::spec(d, &with)?;
        patch_plan(&mut s, &all_to(gate, kind), ed::data()?)?;
        crate::slice::logic::world_from(s)
    }

    fn vanilla_without(w: &crate::world::World, d: &crate::slice::data::Data, gone: &[&str]) -> crate::world::Placement {
        let mut p: crate::world::Placement = crate::slice::fill::vanilla_place(w, d).unwrap();
        let g: Vec<crate::logic_items::ItemId> = gone.iter().map(|n| w.item(n).unwrap()).collect();
        let f: crate::logic_items::ItemId = w.item("Rupees (5)").unwrap();
        for l in &w.real {
            if p.get(*l).is_some_and(|i| g.contains(&i)) {
                p.put(*l, f);
            }
        }
        p
    }

    #[test]
    fn every_traced_opens_name_is_found_once_in_the_logic() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let ed: &ed::Data = ed::data().unwrap();
        let mut spots: usize = 0;
        let mut gates: usize = 0;
        let mut bad: Vec<String> = Vec::new();
        for g in ed.gates.values().filter(|g| g.is_gate && g.guards_can_be_swapped && g.opens.is_some()) {
            let o: &ed::Opens = g.opens.as_ref().unwrap();
            let t: Term = Term { gate: g.id.clone(), term: "can_kill_wolfos".to_string(), locations: o.locations.clone(), exits: o.exits.iter().chain(o.entries.iter()).map(|x| way(x, &g.id).unwrap()).collect() };
            let mut s: Spec = crate::slice::logic::spec(&d, &KILLS).unwrap();
            match apply(&mut s.regions, std::slice::from_ref(&t)) {
                Ok(n) => {
                    assert_eq!(n, t.locations.len() + t.exits.len(), "{}", g.id);
                    spots += n;
                    gates += 1;
                    crate::slice::logic::world_from(s).unwrap_or_else(|e| panic!("{}: {e}", g.id));
                }
                Err(e) => bad.push(format!("{}: {e}", g.id)),
            }
        }
        println!("{gates} traced gates, {spots} logic spots found once, {} gates with a name not found exactly once: {bad:#?}", bad.len());
        assert!(bad.is_empty(), "{bad:#?}");
        assert!(gates >= 40 && spots >= 40, "{gates} {spots}");
    }

    #[test]
    fn a_guarded_chest_needs_what_kills_the_new_kind() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let open: &[(&str, &str)] = &[("open_forest", "open")];
        let chest: &str = "Jabu Jabus Belly Boomerang Chest";
        let reach = |w: &crate::world::World, gone: &[&str]| -> bool { crate::search::explore(w, &vanilla_without(w, &d, gone), &[]).loc_access(w.loc(chest).unwrap()) };
        let plain: crate::world::World = crate::slice::logic::world_with(&d, open).unwrap();
        let stalfos: crate::world::World = forced(&d, open, JABU, "Enemy_Stalfos").unwrap();
        let redead: crate::world::World = forced(&d, open, JABU, "Enemy_ReDead").unwrap();
        let unarmed: &[&str] = &["Kokiri Sword", "Dins Fire", "Song of Time"];
        assert!(reach(&plain, unarmed), "the unchanged room needs none of these");
        assert!(!reach(&stalfos, unarmed), "a Stalfos in the room needs the sword");
        assert!(reach(&stalfos, &["Dins Fire", "Song of Time"]), "the sword is enough");
        assert!(reach(&redead, unarmed), "a ReDead also dies by sticks");
        let none: Vec<Term> = terms(&[], ed::data().unwrap()).unwrap();
        assert!(none.is_empty(), "no pick, no term");
    }

    #[test]
    fn a_kind_the_sword_does_not_kill_makes_the_logic_ask_a_child_for_what_does() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let open: &[(&str, &str)] = &[("open_forest", "open"), ("open_door_of_time", "open")];
        let chest: &str = "Jabu Jabus Belly Boomerang Chest";
        let reach = |w: &crate::world::World, gone: &[&str]| -> bool { crate::search::explore(w, &vanilla_without(w, &d, gone), &[]).loc_access(w.loc(chest).unwrap()) };
        let plain: crate::world::World = crate::slice::logic::world_with(&d, open).unwrap();
        assert!(reach(&plain, &["Bomb Bag"]), "the unchanged world reaches the chest without bombs");
        let beamos: crate::world::World = forced(&d, open, JABU, "Enemy_Beamos").unwrap();
        assert!(!reach(&beamos, &["Bomb Bag"]), "the Kokiri Sword alone does not beat it as a child");
        assert!(reach(&beamos, &["Kokiri Sword"]), "bombs are enough");
        let freezard: crate::world::World = forced(&d, open, JABU, "Enemy_Freezard_Fixed").unwrap();
        assert!(reach(&freezard, &["Dins Fire", "Song of Time"]));
    }

    #[test]
    fn a_beamos_in_the_first_ice_cavern_room_makes_the_rest_of_the_cavern_ask_an_adult_for_explosives() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let open: &[(&str, &str)] = &[("open_forest", "open"), ("open_door_of_time", "open")];
        let chest: &str = "Ice Cavern Iron Boots Chest";
        let reach = |w: &crate::world::World, gone: &[&str]| -> bool { crate::search::explore(w, &vanilla_without(w, &d, gone), &[]).loc_access(w.loc(chest).unwrap()) };
        let plain: crate::world::World = crate::slice::logic::world_with(&d, open).unwrap();
        let beamos: crate::world::World = forced(&d, open, ICE, "Enemy_Beamos").unwrap();
        let stalfos: crate::world::World = forced(&d, open, ICE, "Enemy_Stalfos").unwrap();
        assert!(reach(&plain, &["Bomb Bag"]), "with the Door of Time open the unchanged cavern needs no bombs");
        assert!(reach(&stalfos, &["Bomb Bag"]), "an adult beats a Stalfos with the Master Sword");
        assert!(!reach(&beamos, &["Bomb Bag"]), "a Beamos needs explosives even as an adult");
        assert!(reach(&beamos, &[]));
    }

    #[test]
    fn a_gated_way_in_keeps_the_player_out_of_a_room_that_locks() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: Spec = crate::slice::logic::spec(&d, &KILLS).unwrap();
        let before: String = format!("{:?}", s.regions);
        let t: Vec<Term> = patch_plan(&mut s, &all_to(FIRE, "Enemy_Wolfos"), ed::data().unwrap()).unwrap();
        assert_eq!(t.len(), 1);
        let after: String = format!("{:?}", s.regions);
        assert_eq!(after.matches("(can_kill_wolfos)").count(), t[0].locations.len() + t[0].exits.len(), "every chest and the way in");
        assert!(!before.contains("(can_kill_wolfos)"));
        let lower: &Json = s.regions.iter().filter_map(|f| f.as_arr()).flatten().find(|r| r.get("region_name").and_then(|x| x.as_str()) == Some("Fire Temple Lower")).unwrap();
        assert!(lower.get("exits").unwrap().get("Fire Temple Lower Locked Door").unwrap().as_str().unwrap().ends_with("and (can_kill_wolfos)"));
    }

    #[test]
    fn twenty_seeds_put_each_changed_rooms_kill_term_on_every_spot_it_guards() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let ed: &ed::Data = ed::data().unwrap();
        let mut rooms: usize = 0;
        for i in 0..20 {
            let seed: String = format!("terms{i}");
            let picks: Vec<Pk> = plan::plan(&seed, Mx::PureRandom, ed, &[]).unwrap();
            let mut s: Spec = crate::slice::logic::spec(&d, &KILLS).unwrap();
            let ts: Vec<Term> = patch_plan(&mut s, &picks, ed).unwrap();
            let regions: Vec<&Json> = s.regions.iter().filter_map(|f| f.as_arr()).flatten().collect();
            let rule = |part: &[&str], from: Option<&str>, name: &str| -> String {
                regions.iter().filter(|r| from.is_none_or(|x| r.get("region_name").and_then(|v| v.as_str()) == Some(x))).filter_map(|r| part.iter().find_map(|p| r.get(p).and_then(|m| m.get(name)))).next().and_then(|v| v.as_str()).unwrap_or("").to_string()
            };
            for t in &ts {
                rooms += 1;
                for l in &t.locations {
                    assert!(rule(SPOTS, None, l).contains(&format!("({})", t.term)), "{} {l}", t.gate);
                }
                for (a, b) in &t.exits {
                    assert!(rule(&[EXITS], Some(a), b).contains(&format!("({})", t.term)), "{} {a} -> {b}", t.gate);
                }
            }
            crate::slice::logic::world_from(s).unwrap();
        }
        println!("20 seeds: {rooms} changed rooms checked");
        assert!(rooms >= 20);
    }

    #[test]
    fn kill_rules_come_only_with_the_randomizer_or_plando() {
        use crate::settings::{Settings as St, Value as V};
        use crate::slice::generate::world_for;
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let ed: &ed::Data = ed::data().unwrap();
        let off: crate::slice::support::Plan = crate::slice::support::plan(&St::default()).unwrap();
        assert!(!off.logic().contains(&KILLS[0]));
        let mut on: St = St::default();
        on.set(crate::difficulty::RANDOMIZER, V::s("random")).unwrap();
        let p: crate::slice::support::Plan = crate::slice::support::plan(&on).unwrap();
        assert!(p.logic().contains(&KILLS[0]));
        let plain: String = format!("{:?}", crate::slice::logic::world_with(&d, &off.logic()).unwrap().locs);
        let (w0, n0): (crate::world::World, Vec<Pk>) = world_for(&d, &off, None, "kill-1", &[]).unwrap();
        assert!(n0.is_empty() && format!("{:?}", w0.locs) == plain, "the option off builds the plain world");
        let (mut differ, mut picked): (usize, usize) = (0, 0);
        for i in 1..=10 {
            let seed: String = format!("kill-{i}");
            let (w, ps): (crate::world::World, Vec<Pk>) = world_for(&d, &p, None, &seed, &[]).unwrap();
            let t: bool = !terms(&ps, ed).unwrap().is_empty();
            let mut base: crate::world::World = crate::slice::logic::world_with(&d, &p.logic()).unwrap();
            crate::slice::starts::add(&d, &p, &mut base, &seed).unwrap();
            let mut got: crate::world::World = w;
            crate::slice::starts::add(&d, &p, &mut got, &seed).unwrap();
            assert_eq!(format!("{:?}", got.locs) != format!("{:?}", base.locs), t, "{seed}: the world differs from the plain one exactly when the plan carries a term");
            differ += usize::from(t);
            picked += usize::from(!ps.is_empty());
        }
        println!("10 random seeds: {picked} with picks, {differ} with a kill term");
        assert!(picked == 10 && differ > 0);
        let g: &ed::Gate = ed.gates.values().find(|g| g.is_gate && g.guards_can_be_swapped && g.opens.as_ref().is_some_and(|o| !o.locations.is_empty())).unwrap();
        let w: &ed::Placement = g.watches.iter().filter_map(|w| ed.placement(&w.placement)).find(|p| p.source == Sr::Vanilla && p.kind != "Enemy_Wolfos").unwrap();
        let e: crate::enemy_rando::swap_plando::Entry = crate::enemy_rando::swap_plando::Entry { map: Some(w.map.clone()), hash: w.hash.unwrap(), kind: "Enemy_Wolfos".to_string(), at: None, yaw: None };
        let (_, ps): (crate::world::World, Vec<Pk>) = world_for(&d, &off, None, "kill-1", std::slice::from_ref(&e)).unwrap();
        assert!(!ps.is_empty() && !terms(&ps, ed).unwrap().is_empty(), "a plando entry in a gate room adds its rule with the option off");
    }

    #[test]
    fn the_logic_and_the_written_maps_agree_on_three_seeds() {
        use crate::byml::Byml as By;
        use crate::enemy_rando::write::{write as wr, Written as Wn, BANC};
        use crate::difficulty::extras::{gyaml as gy, EXT};
        use crate::placement::hash_of as hof;
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            eprintln!("OOTRR_ROMFS is not set: this game-file test is skipped");
            return;
        };
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(std::path::Path::new(&root)).unwrap();
        let ed: &ed::Data = ed::data().unwrap();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        for i in 0..3 {
            let seed: String = format!("census-{i}");
            let picks: Vec<Pk> = plan::plan(&seed, Mx::PureRandom, ed, &[]).unwrap();
            let ts: Vec<Term> = terms(&picks, ed).unwrap();
            let w: Wn = wr(&mut rf, &none, &picks).unwrap();
            let mut seen: Map<(String, u64), Vec<String>> = Map::new();
            for o in w.outs.iter().filter(|o| o.path.ends_with(EXT) && o.path.starts_with(BANC)) {
                let map: String = o.path.split('/').nth(1).unwrap_or("").to_string();
                let y: By = By::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
                for a in y.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]) {
                    if let Some(h) = hof(a) {
                        seen.entry((map.clone(), h)).or_default().push(gy(a).to_string());
                    }
                }
            }
            let mut checked: usize = 0;
            for t in &ts {
                let g: &ed::Gate = ed.gate(&t.gate).unwrap();
                let mut hs: Set<String> = Set::new();
                for wt in &g.watches {
                    let Some(p) = ed.placement(&wt.placement) else {
                        continue;
                    };
                    let Some(h) = p.hash else {
                        continue;
                    };
                    let kind: String = match seen.get(&(p.map.clone(), h)) {
                        Some(v) if v.len() == 1 => v[0].clone(),
                        Some(v) => v.iter().find(|k| picks.iter().any(|x| x.id == p.id && &x.to == *k)).cloned().unwrap_or_else(|| p.kind.clone()),
                        None => p.kind.clone(),
                    };
                    if p.source != Sr::Vanilla || p.scope != Sc::Enemy {
                        continue;
                    }
                    if let Some(c) = ed.kind(&kind).and_then(|k| k.can_kill.clone()) {
                        hs.insert(c);
                    }
                    checked += 1;
                }
                assert_eq!(hs.into_iter().collect::<Vec<String>>().join(" and "), t.term, "{seed} {}: the logic asks for a kind the written map does not hold", t.gate);
            }
            for p in &picks {
                let got: Option<&Vec<String>> = seen.get(&(p.map.clone(), p.hash));
                assert!(got.is_some_and(|v| v.contains(&p.to)), "{seed} {}: the written map lacks {}", p.id, p.to);
            }
            println!("{seed}: {} picks, {} gate terms, {checked} watched enemies read back from the written maps", picks.len(), ts.len());
            assert!(!ts.is_empty() && checked > 0);
        }
    }

    const SEEDS: usize = 10;

    fn preset_run(k: usize) {
        use crate::slice::generate::{generate_data, GenOpts, Generated};
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let ed: &ed::Data = ed::data().unwrap();
        let all: Vec<crate::settings::presets::Preset> = crate::settings::presets::builtin().unwrap();
        assert_eq!(all.len(), 7, "add a part for the new built-in preset");
        let p: &crate::settings::presets::Preset = &all[k];
        let base: crate::settings::Settings = p.apply(&crate::settings::Settings::default()).unwrap();
        let mut with: crate::settings::Settings = base.clone();
        with.set(crate::difficulty::RANDOMIZER, crate::settings::Value::s("random")).unwrap();
        let plan_s: crate::slice::support::Plan = crate::slice::support::plan(&with).unwrap();
        let (mut differ, mut checked, mut rooms, mut moved, mut lost): (usize, usize, usize, usize, usize) = (0, 0, 0, 0, 0);
        for i in 0..SEEDS {
            let seed: String = format!("gate-{i}");
            let told: GenOpts = GenOpts { spoiler: true, ..GenOpts::default() };
            let g: Generated = generate_data(&d, &with, &seed, &told).unwrap_or_else(|e| panic!("{} {seed}: {e}", p.id));
            assert!(!g.spheres.is_empty(), "{} {seed}: no playthrough", p.id);
            let picks: Vec<Pk> = plan::plan(&seed, Mx::PureRandom, ed, &[]).unwrap();
            rooms += terms(&picks, ed).unwrap().len();
            let won = |patched: bool| -> bool {
                let own: Option<crate::slice::data::Data> = crate::slice::generate::seed_data(&d, &plan_s, None).unwrap();
                let dd: &crate::slice::data::Data = own.as_ref().unwrap_or(&d);
                let mut s: Spec = crate::slice::logic::world_spec(dd, &plan_s.logic(), None, &crate::wallet_prices::priced(dd, &plan_s, &seed)).unwrap();
                if patched {
                    patch_plan(&mut s, &picks, ed).unwrap();
                }
                let mut w: crate::world::World = crate::slice::logic::world_from(s).unwrap();
                crate::slice::starts::add(dd, &plan_s, &mut w, &seed).unwrap();
                let mut pl: crate::world::Placement = crate::slice::fill::vanilla_place(&w, dd).unwrap();
                for (loc, item) in &g.seed_file.placements {
                    pl.put(w.loc(loc).unwrap(), w.item(item).unwrap());
                }
                crate::search::explore(&w, &pl, &[]).won()
            };
            moved += !g.seed_file.entrances.is_empty() as usize;
            if g.seed_file.entrances.is_empty() && !plan_s.shops.on() {
                if won(false) {
                    assert!(won(true), "{} {seed} is beatable in the plain world but not under the kill rules", p.id);
                    checked += 1;
                } else {
                    lost += 1;
                }
            }
            let off: Generated = generate_data(&d, &base, &seed, &told).unwrap();
            differ += (off.seed_file.placements != g.seed_file.placements) as usize;
            assert_ne!(off.seed_file.settings_string, g.seed_file.settings_string);
        }
        assert_eq!(lost, 0, "{}: seeds the generator wins but the replay does not", p.id);
        assert!(checked > 0 || plan_s.shops.on() || moved == SEEDS, "{}: no seed was replayed", p.id);
        println!("{}: {SEEDS} seeds generated with Pure random, {checked} also replayed in a rebuilt world ({moved} skipped for entrances, {lost} not won in the plain world, shops on {}), {rooms} changed rooms, {differ} of {SEEDS} seeds place items differently from the option off", p.id, plan_s.shops.on());
    }

    parts!(preset_run, preset_0_is_beatable_with_the_logic_option = 0, preset_1_is_beatable_with_the_logic_option = 1, preset_2_is_beatable_with_the_logic_option = 2, preset_3_is_beatable_with_the_logic_option = 3, preset_4_is_beatable_with_the_logic_option = 4, preset_5_is_beatable_with_the_logic_option = 5, preset_6_is_beatable_with_the_logic_option = 6);

    #[test]
    fn a_name_that_is_missing_or_double_is_refused() {
        let term = |l: &str, e: (&str, &str)| -> Term { Term { gate: "g".to_string(), term: "kill_wolfos".to_string(), locations: vec![l.to_string()], exits: vec![(e.0.to_string(), e.1.to_string())] } };
        assert!(apply(&mut files(), &[term("Nowhere", ("A", "B"))]).is_err());
        assert!(apply(&mut files(), &[term("Chest", ("B", "A"))]).is_err());
        let mut twice: Vec<Json> = files();
        twice.extend(files());
        assert!(apply(&mut twice, &[term("Chest", ("A", "B"))]).is_err());
        assert!(apply(&mut files(), &[]).unwrap() == 0);
    }
}
