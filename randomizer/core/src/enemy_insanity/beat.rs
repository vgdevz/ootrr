use std::collections::BTreeMap as BM;
use std::time::{Duration as Dur, Instant as Now};

use crate::enemy_rando::data::data;
use crate::enemy_insanity::check::is_check;
use crate::settings::{Settings, Value};
use crate::slice::data::Data;
use crate::slice::generate::{generate_data, seed_data, world_for, GenOpts, Generated};
use crate::slice::support::{plan, Plan};
use crate::world::{Placement, World};

fn settings(mix: &str, extras: bool, insanity: bool) -> Settings {
    let mut s: Settings = Settings::default();
    s.set(crate::enemy_insanity::plan::SETTING, Value::s(if insanity { "all" } else { "off" })).unwrap();
    s.set(crate::difficulty::RANDOMIZER, Value::s(mix)).unwrap();
    if extras {
        for k in ["shuffle_pots", "shuffle_crates", "shuffle_grass"] {
            s.set(k, Value::s("all")).unwrap();
        }
    }
    s
}

fn checks(g: &Generated) -> usize {
    g.seed_file.placements.keys().filter(|l| is_check(l)).count()
}

fn won(d: &Data, s: &Settings, seed: &str, g: &Generated) -> (bool, usize) {
    let p: Plan = plan(s).unwrap();
    let own: Option<Data> = seed_data(d, &p, None).unwrap();
    let dd: &Data = own.as_ref().unwrap_or(d);
    let (mut w, _): (World, Vec<crate::enemy_rando::plan::Pick>) = world_for(dd, &p, None, seed, &[]).unwrap();
    crate::slice::starts::add(dd, &p, &mut w, seed).unwrap();
    let mut pl: Placement = crate::slice::fill::vanilla_place(&w, dd).unwrap();
    for (loc, item) in &g.seed_file.placements {
        pl.put(w.loc(loc).unwrap_or_else(|| panic!("{loc} is not in the rebuilt world")), w.item(item).unwrap());
    }
    let needed: usize = g.seed_file.placements.iter().filter(|(l, i)| is_check(l) && w.items.adv[w.item(i).unwrap()]).count();
    (crate::search::explore(&w, &pl, &[]).won(), needed)
}

const SEEDS: usize = 20;

fn beatable(mix: &str, extras: bool) {
    let d: Data = Data::load().unwrap();
    let s: Settings = settings(mix, extras, true);
    let (mut placed, mut least, mut prog): (usize, usize, usize) = (0, usize::MAX, 0);
    for n in 0..SEEDS {
        let seed: String = format!("beat {mix} {extras} {n}");
        let g: Generated = generate_data(&d, &s, &seed, &GenOpts::default()).unwrap_or_else(|e| panic!("{seed}: {e}"));
        let c: usize = checks(&g);
        assert!(c > 0, "{seed}: no enemy check was placed");
        let (ok, needed): (bool, usize) = won(&d, &s, &seed, &g);
        assert!(ok, "{seed} is not beatable in the rebuilt world");
        placed += c;
        least = least.min(c);
        prog += needed;
    }
    eprintln!("enemy insanity all, enemy randomizer {mix}, pots crates and grass {}: {SEEDS} seeds beatable, {placed} enemy checks placed, at least {least} in a seed, {prog} of them hold a progression item", if extras { "all" } else { "off" });
    assert!(prog > 0, "no enemy check holds a progression item, so the kill rules never decide the win");
}

parts!(
    beatable_run,
    twenty_seeds_at_all_with_the_enemy_randomizer_off_are_beatable = 0,
    twenty_seeds_at_all_with_the_enemy_randomizer_on_pure_random_are_beatable = 1,
    twenty_seeds_at_all_with_pots_crates_and_grass_at_all_are_beatable = 2,
    twenty_seeds_at_all_with_pure_random_and_pots_crates_and_grass_at_all_are_beatable = 3,
);

fn beatable_run(k: usize) {
    beatable(["off", "random"][k % 2], k >= 2);
}

#[test]
fn the_shipped_data_gives_enemy_checks() {
    let shipped: usize = data().unwrap().kinds.values().filter(|k| k.holds_item == Some(true)).count();
    let d: Data = Data::load().unwrap();
    let g: Generated = generate_data(&d, &settings("off", false, true), "shipped", &GenOpts::default()).unwrap();
    eprintln!("enemy insanity: {shipped} shipped kinds hold an item, {} enemy checks in one seed", checks(&g));
    assert!(shipped > 50 && checks(&g) > 0);
}

#[test]
fn seeds_with_enemy_checks_are_pinned() {
    let d: Data = Data::load().unwrap();
    let cases: [(&str, bool); 4] = [("off", false), ("random", false), ("off", true), ("random", true)];
    let mut got: BM<String, String> = BM::new();
    for (mix, extras) in cases {
        for seed in ["pin a", "pin b"] {
            let g: Generated = generate_data(&d, &settings(mix, extras, true), seed, &GenOpts::default()).unwrap();
            assert!(checks(&g) > 0, "{mix} {extras} {seed}");
            let mut f: crate::settings::seed::SeedFile = g.seed_file.clone();
            f.settings_string = "pinned".to_string();
            got.insert(format!("{mix} {} {seed} checks {}", if extras { "extras" } else { "plain" }, checks(&g)), f.checksum());
        }
    }
    crate::slice::pins::verify("enemy_insanity", &got);
}

fn spent(s: &Settings, d: &Data, n: usize) -> Dur {
    let t: Now = Now::now();
    generate_data(d, s, &format!("timing {n}"), &GenOpts::default()).unwrap();
    t.elapsed()
}

#[test]
fn generation_at_all_is_timed_against_pots_crates_and_grass_alone() {
    let d: Data = Data::load().unwrap();
    let on: Settings = settings("off", true, true);
    let off: Settings = settings("off", true, false);
    spent(&off, &d, 9);
    let (mut a, mut b): (Dur, Dur) = (Dur::ZERO, Dur::ZERO);
    for n in 0..5 {
        a += (0..3).map(|_| spent(&off, &d, n)).min().unwrap();
        b += (0..3).map(|_| spent(&on, &d, n)).min().unwrap();
    }
    let ratio: f64 = b.as_secs_f64() / a.as_secs_f64();
    eprintln!("enemy insanity timing: 5 seeds, best of 3 each, alternating: pots crates and grass at all {a:?}, with enemy items at all as well {b:?}, ratio {ratio:.2} (spec 12.4 release limit 2.0, debug bound 3.0)");
    assert!(ratio <= 3.0, "ratio {ratio:.2}");
}
