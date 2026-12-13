#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap as Map, BTreeSet as Set};

    use crate::difficulty::enemy_bound::{self as eb, Verdict as Vd};
    use crate::enemy_rando::data as ed;
    use crate::enemy_rando::plan::Pick as Pk;
    use crate::enemy_souls::souls::SOULS as SL;
    use crate::logic_items::ItemId as II;
    use crate::rules::{eval, Age, Ctx, Reach as Rc};
    use crate::search::{explore, Search};
    use crate::settings::{Settings as S, Value as V};
    use crate::slice::data::Data as D;
    use crate::slice::enemy_rules::{added, souled, terms_mode_for, watched, Term};
    use crate::slice::generate::{generate_data as gd, seed_data as sd, world_for as wf, GenOpts as GO, Generated as Gn};
    use crate::slice::support::{plan as pl, Plan as PL};
    use crate::world::{LocId as LI, Placement as PM, World as WO};

    const SEEDS: usize = 50;
    const PRESET_SEEDS: usize = 3;
    const SAMPLE: usize = 3;
    const MODES: [&str; 7] = ["off", "very_easy", "easy", "shuffle", "hard", "very_hard", "random"];

    #[derive(Default)]
    struct Tally {
        tried: usize,
        failed: usize,
        refused: usize,
        replayed: usize,
        skipped: usize,
        souls: usize,
        listed: usize,
        sampled: usize,
        gates: usize,
        open_with: usize,
        shut_without: usize,
        bad: Vec<String>,
        errors: Vec<String>,
    }

    fn slow() -> bool {
        std::env::var("OOTRR_TESTS").is_ok_and(|v| v == "all")
    }

    fn souls_on(base: &S, mode: &str, bosses: bool) -> S {
        let mut s: S = base.clone();
        s.set(crate::enemy_souls::SETTING, V::Bool(true)).unwrap();
        s.set(crate::difficulty::RANDOMIZER, V::s(mode)).unwrap();
        if bosses {
            crate::boss_souls::set(&mut s, crate::boss_souls::Mode::All).unwrap();
        }
        if s.text(crate::qol::NAVI).is_ok_and(|v| v == "off") {
            s.set(crate::qol::NAVI, V::s("dungeons")).unwrap();
        }
        s
    }

    fn soul_item(soul: &str) -> String {
        format!("{} Soul", soul.replace('_', " "))
    }

    fn gate_souls(d: &ed::Data, rows: &[eb::Row], gate: &str) -> Set<String> {
        let g: &ed::Gate = d.gate(gate).unwrap();
        watched(d, g)
            .iter()
            .filter_map(|id| rows.iter().find(|r| r.id == *id))
            .filter_map(|r| match &r.verdict {
                Vd::Bound(s) => Some(soul_item(s)),
                Vd::Unbound(_) => None,
            })
            .collect()
    }

    fn way_open(w: &WO, s: &Search, a: &str, b: &str) -> bool {
        let (Some(ra), Some(rb)) = (w.region(a), w.region(b)) else {
            return false;
        };
        w.exits.iter().filter(|x| x.from == ra && x.to == rb).any(|x| {
            Age::BOTH.iter().any(|age| {
                let c: Ctx = Ctx { cnt: &s.cnt, age: Some(*age), tod: 0, region: ra, q: Some(s as &dyn Rc) };
                s.region_reached(ra, Some(*age)) && (x.rule.always || (!x.rule.never && eval(&x.rule.node, &c)))
            })
        })
    }

    fn spots_open(w: &WO, s: &Search, t: &Term) -> Vec<bool> {
        let mut out: Vec<bool> = t.locations.iter().map(|l| w.loc(l).is_some_and(|i| s.loc_access(i))).collect();
        out.extend(t.exits.iter().map(|(a, b)| way_open(w, s, a, b)));
        out
    }

    fn traced(g: &ed::Gate) -> bool {
        g.is_gate && g.opens.as_ref().is_some_and(|o| !(o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty()))
    }

    fn homes(w: &WO, p: &PM) -> Map<II, LI> {
        let mut out: Map<II, LI> = Map::new();
        for l in 0..w.locs.len() {
            if let Some(i) = p.get(l) {
                out.entry(i).or_insert(l);
            }
        }
        out
    }

    fn cleared(p: &PM, l: LI) -> PM {
        let mut q: PM = p.clone();
        q.item[l] = None;
        q
    }

    fn trace(d: &D, ps: &PL, seed: &str, g: &Gn, k: usize, t: &mut Tally) {
        let e: &ed::Data = ed::data().unwrap();
        let own: Option<D> = sd(d, ps, None).unwrap();
        let dd: &D = own.as_ref().unwrap_or(d);
        let (mut w, picks): (WO, Vec<Pk>) = wf(dd, ps, None, seed, &[]).unwrap();
        crate::slice::starts::add(dd, ps, &mut w, seed).unwrap();
        let mut pm: PM = crate::slice::fill::vanilla_place(&w, dd).unwrap();
        for (loc, item) in &g.seed_file.placements {
            match (w.loc(loc), w.item(item)) {
                (Some(l), Some(i)) => pm.put(l, i),
                _ => t.bad.push(format!("{seed}: the replay world does not know {loc} or {item}")),
            }
        }
        let placed: usize = g.seed_file.placements.values().filter(|i| crate::enemy_souls::is_item(i)).count();
        if placed != SL.len() {
            t.bad.push(format!("{seed}: {placed} souls placed instead of {}", SL.len()));
        }
        if !g.report.contains(&format!("{} low rupees of the pool became the {} enemy souls", SL.len(), SL.len())) {
            t.bad.push(format!("{seed}: the build report does not say {} souls", SL.len()));
        }
        if !explore(&w, &pm, &[]).won() {
            t.bad.push(format!("{seed}: the generator wins but the replay with the kill rules does not"));
            return;
        }
        t.replayed += 1;
        let at: Map<II, LI> = homes(&w, &pm);
        for b in &SL {
            let Some(i) = w.item(b.item) else {
                t.bad.push(format!("{seed}: {} is not a logic item", b.item));
                continue;
            };
            let Some(l) = at.get(&i).copied() else {
                t.bad.push(format!("{seed}: {} is not placed", b.item));
                continue;
            };
            if !explore(&w, &cleared(&pm, l), &[]).loc_access(l) {
                t.bad.push(format!("{seed}: {} lies at {}, which is out of reach without that soul", b.item, w.locs[l].name));
            }
            t.souls += 1;
        }
        let on_path: Set<LI> = g.spheres.iter().flatten().filter_map(|(loc, _)| w.loc(loc)).collect();
        let mut keep: PM = pm.clone();
        for l in 0..w.locs.len() {
            if !on_path.contains(&l) {
                keep.item[l] = None;
            }
        }
        if !explore(&w, &keep, &[]).won() {
            t.bad.push(format!("{seed}: the items of the playthrough alone do not win the seed"));
        } else {
            for (loc, item) in g.spheres.iter().flatten() {
                if !crate::enemy_souls::is_item(item) {
                    continue;
                }
                let Some(l) = w.loc(loc) else {
                    continue;
                };
                if explore(&w, &cleared(&keep, l), &[]).won() {
                    t.bad.push(format!("{seed}: the playthrough lists {item} at {loc} but its items win without it"));
                }
                t.listed += 1;
            }
        }
        let rows: Vec<eb::Row> = eb::bound(e, true, &picks, &added(e, &picks));
        for r in &rows {
            if let Vd::Bound(s) = &r.verdict {
                if !crate::enemy_souls::is_item(&soul_item(s)) {
                    t.bad.push(format!("{seed}: {} is bound to {s}, which is no soul", r.id));
                }
            }
        }
        let active_gates: Vec<u8> = ps.difficulty.gate_list().into_iter().map(|g| g.id).collect();
        let ts: Vec<Term> = terms_mode_for(&picks, Some(&active_gates), e, crate::enemy_souls::Mode::Enemies).unwrap();
        let held: std::collections::HashMap<String, String> = souled(e, &picks);
        for gt in e.gates.values() {
            if gt.source == ed::Source::Extra && !active_gates.iter().any(|id| gt.id == format!("extra/gate_{id:02}")) {
                continue;
            }
            let hit: Vec<&String> = watched(e, gt).iter().filter_map(|x| held.get(x)).collect();
            if hit.is_empty() || !gt.is_gate {
                continue;
            }
            if !traced(gt) {
                t.bad.push(format!("{seed}: the untraced gate {} watches a soul-bound enemy", gt.id));
                continue;
            }
            match ts.iter().find(|x| x.gate == gt.id) {
                Some(x) => {
                    for h in hit {
                        if !x.term.split(" and ").any(|y| y == h) {
                            t.bad.push(format!("{seed}: the term of {} lacks {h}", gt.id));
                        }
                    }
                }
                None => t.bad.push(format!("{seed}: the traced gate {} watches a soul-bound enemy but has no term", gt.id)),
            }
            t.gates += 1;
        }
        let vp: PM = crate::slice::fill::vanilla_place(&w, dd).unwrap();
        let every: Vec<II> = SL.iter().map(|b| w.item(b.item).unwrap()).collect();
        let wanted: Set<String> = ts.iter().flat_map(|x| gate_souls(e, &rows, &x.gate)).collect();
        let wanted: Vec<String> = wanted.into_iter().collect();
        if wanted.is_empty() {
            return;
        }
        let full: Search = explore(&w, &vp, &every);
        for j in 0..SAMPLE.min(wanted.len()) {
            let s: &String = &wanted[(k * 7 + j * 11) % wanted.len()];
            let one: II = w.item(s).unwrap();
            let less: Vec<II> = every.iter().copied().filter(|i| *i != one).collect();
            let without: Search = explore(&w, &vp, &less);
            for x in ts.iter().filter(|x| gate_souls(e, &rows, &x.gate).contains(s)) {
                for (a, b) in spots_open(&w, &full, x).into_iter().zip(spots_open(&w, &without, x)) {
                    t.open_with += a as usize;
                    if b {
                        t.bad.push(format!("{seed}: {} has a spot in reach without {s}", x.gate));
                    } else {
                        t.shut_without += 1;
                    }
                }
            }
            t.sampled += 1;
        }
    }

    fn one(d: &D, s: &S, seed: &str, k: usize, t: &mut Tally) {
        let ps: PL = pl(s).unwrap();
        t.tried += 1;
        let o: GO = GO { spoiler: true, ..GO::default() };
        let g: Gn = match gd(d, s, seed, &o) {
            Ok(g) => g,
            Err(e) if e.to_string().contains(crate::enemy_souls::pool::SHORT) => {
                t.refused += 1;
                return;
            }
            Err(e) => {
                t.failed += 1;
                t.errors.push(format!("{seed}: {e}"));
                return;
            }
        };
        if !g.seed_file.entrances.is_empty() || ps.shops.on() {
            t.skipped += 1;
            return;
        }
        trace(d, &ps, seed, &g, k, t);
    }

    fn show(name: &str, t: &Tally) {
        let rate: f64 = if t.tried == 0 { 0.0 } else { 100.0 * t.failed as f64 / t.tried as f64 };
        println!(
            "{name}: {} seeds, {} generation failures ({rate:.1} %), {} refused for a short pool, {} not replayed, {} replayed and beatable, {} soul spots traced, {} soul playthrough entries checked required, {} gate checks, {} soul samples, {} gate spots open with the soul and {} shut without it",
            t.tried, t.failed, t.refused, t.skipped, t.replayed, t.souls, t.listed, t.gates, t.sampled, t.open_with, t.shut_without
        );
        for e in &t.errors {
            println!("{name} failure: {e}");
        }
    }

    fn mode_run(k: usize) {
        if !slow() {
            eprintln!("skipped: slow seed sweep, set OOTRR_TESTS=all");
            return;
        }
        let d: D = D::load().unwrap();
        let s: S = souls_on(&S::default(), MODES[k], false);
        let mut t: Tally = Tally::default();
        for i in 0..SEEDS {
            one(&d, &s, &format!("soul-sweep-{}-{i}", MODES[k]), i, &mut t);
        }
        show(MODES[k], &t);
        for b in &t.bad {
            println!("{} BAD {b}", MODES[k]);
        }
        assert!(t.bad.is_empty(), "{} {:#?}", MODES[k], t.bad);
        assert_eq!(t.failed, 0, "{}: {} of {} seeds failed to generate: {:#?}", MODES[k], t.failed, t.tried, t.errors);
        assert_eq!(t.refused, 0, "{}: the default settings must not refuse a short pool", MODES[k]);
        assert!(t.replayed * 2 >= t.tried && t.souls >= t.replayed * SL.len() && t.listed > 0, "{}: too few seeds traced", MODES[k]);
        assert!(t.sampled > 0 && t.open_with > 0 && t.shut_without > 0, "{}: no gate sample ran", MODES[k]);
    }

    fn preset_run(k: usize) {
        if !slow() {
            eprintln!("skipped: slow seed sweep, set OOTRR_TESTS=all");
            return;
        }
        let d: D = D::load().unwrap();
        let all: Vec<crate::settings::presets::Preset> = crate::settings::presets::builtin().unwrap();
        assert_eq!(all.len(), 7, "add a part for the new built-in preset");
        let p: &crate::settings::presets::Preset = &all[k];
        let base: S = p.apply(&S::default()).unwrap();
        let mut t: Tally = Tally::default();
        let mut refused_preset: usize = 0;
        for bosses in [false, true] {
            let s: S = souls_on(&base, "random", bosses);
            if let Err(e) = pl(&s) {
                println!("{} bosses {bosses}: the settings are refused, {e}", p.id);
                refused_preset += 1;
                continue;
            }
            for i in 0..PRESET_SEEDS {
                one(&d, &s, &format!("soul-preset-{}-{bosses}-{i}", p.id), i, &mut t);
            }
        }
        show(&p.id, &t);
        for b in &t.bad {
            println!("{} BAD {b}", p.id);
        }
        assert!(t.bad.is_empty(), "{} {:#?}", p.id, t.bad);
        assert!(t.failed * 20 < t.tried.max(1), "{}: {} of {} seeds failed to generate: {:#?}", p.id, t.failed, t.tried, t.errors);
        assert!(t.tried + refused_preset > 0 && (t.replayed + t.skipped + t.refused > 0 || refused_preset == 2), "{}: nothing ran", p.id);
    }

    parts!(
        mode_run,
        enemy_souls_sweep_mode_off = 0,
        enemy_souls_sweep_mode_very_easy = 1,
        enemy_souls_sweep_mode_easy = 2,
        enemy_souls_sweep_mode_shuffle = 3,
        enemy_souls_sweep_mode_hard = 4,
        enemy_souls_sweep_mode_very_hard = 5,
        enemy_souls_sweep_mode_random = 6,
    );

    parts!(
        preset_run,
        enemy_souls_sweep_preset_0 = 0,
        enemy_souls_sweep_preset_1 = 1,
        enemy_souls_sweep_preset_2 = 2,
        enemy_souls_sweep_preset_3 = 3,
        enemy_souls_sweep_preset_4 = 4,
        enemy_souls_sweep_preset_5 = 5,
        enemy_souls_sweep_preset_6 = 6,
    );
}
