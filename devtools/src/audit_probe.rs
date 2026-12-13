use std::collections::BTreeMap as BM;

use ootrr_core::json::Json;

use crate::audit::{Mapped, mapped};
use crate::audit_facts::{self as facts, NO, YES};
use crate::cli::Shelf;
use crate::land::Land;
use crate::library::Open;
use crate::mat::{V3, add, dot, mul};
use crate::opts::Opts;
use crate::rules::{Body, LINK, around, buried_beyond};
use crate::seek::Scene;
use crate::solid::Hit;
use crate::target::Target;

const MAPS: [&str; 6] = ["KokiriForest_Child", "KakarikoVillage_Adult", "ForestTemple", "GerudoTrainingGround", "SpiritTemple", "DeathMountainCrater_Adult"];
const WALL: [f64; 2] = [0.3, 1.0];
const BELOW: [f64; 2] = [1.0, 3.0];
const SIDES: usize = 16;
const SEARCH: f64 = 6.0;
const LABELS: [&str; 5] = ["real spot", "0.3 into the wall", "1.0 into the wall", "1.0 below the floor", "3.0 below the floor"];

fn standing(t: &Target) -> bool {
    t.kinds.iter().any(|k| !k.contains("flying") && ["chest", "pot", "crate", "freestanding"].iter().any(|w| k.contains(w)))
}

fn answer(j: &Json) -> &str {
    j.get("answer").and_then(Json::as_str).unwrap_or("")
}

fn flagged(sc: &Scene, t: &Target) -> Option<usize> {
    let all: Vec<(&'static str, Json)> = facts::collision(sc, t);
    let is = |k: &str, a: &str| all.iter().any(|(n, j)| *n == k && answer(j) == a);
    if is("floor", facts::NOT_READ) {
        return None;
    }
    if is("buried", YES) || is("walled_in", YES) || is("outside", YES) || is("floor", NO) || is("floor_above", YES) {
        return Some(0);
    }
    Some(if is("buried", facts::NOT_READ) { 1 } else { 2 })
}

fn line(name: &str, e: &[usize; 4]) -> String {
    let tried: usize = e[0] + e[1] + e[2];
    format!("TABLE   {name:<22} tried {tried:>4} flagged {:>4} ({:>5.1}%) undecided {:>4} missed {:>4} ({:>5.1}%) not testable {:>4}", e[0], 100.0 * e[0] as f64 / tried.max(1) as f64, e[1], e[2], 100.0 * e[2] as f64 / tried.max(1) as f64, e[3])
}

fn wall_of(sc: &Scene, t: &Target) -> Option<(V3, f64, f64)> {
    let from: V3 = add(t.at, [0.0, 0.5, 0.0]);
    let skip: Vec<u64> = sc.solid.skips(t.hash, 0);
    let mut best: Option<(V3, f64, f64)> = None;
    for k in 0..SIDES {
        let d: V3 = around(k, SIDES);
        let Some(h): Option<Hit> = sc.solid.ray(from, d, SEARCH, &skip) else {
            continue;
        };
        if h.normal[1].abs() > 0.5 || dot(h.normal, d) >= 0.0 {
            continue;
        }
        let behind: V3 = add(h.at, mul(d, 0.001));
        let thick: f64 = sc.solid.ray(behind, d, 40.0, &skip).filter(|b| dot(b.normal, d) > 0.0).map(|b| b.far).unwrap_or(0.0);
        if best.is_none_or(|b| h.far < b.1) {
            best = Some((d, h.far, thick));
        }
    }
    best
}

fn floor_y(sc: &Scene, t: &Target) -> Option<f64> {
    sc.solid.floors(t.at[0], t.at[2]).into_iter().filter(|h| !sc.solid.mine(h.of, t.hash) && h.at[1] <= t.at[1] + 0.5).map(|h| h.at[1]).fold(None, |a: Option<f64>, y| Some(a.map_or(y, |a| a.max(y))))
}

fn why(sc: &Scene, t: &Target, things: &[Target]) -> String {
    let b: Body = Body { skip: t.hash, ..LINK };
    let old: bool = buried_beyond(sc.solid, t.at, &b, 0.0, &[]).is_some();
    let tw: Vec<String> = facts::twins(things, t).iter().map(|h| things.iter().find(|q| q.hash == *h).map(|q| format!("{}@{:.2}", q.actor, crate::mat::len(crate::mat::sub(q.at, t.at)))).unwrap_or_default()).collect();
    let from: V3 = add(t.at, [0.0, 1.0, 0.0]);
    let mut near: Vec<String> = Vec::new();
    for k in 0..16 {
        let d: V3 = around(k, 16);
        if let Some(h) = sc.solid.ray(from, d, 24.0, &[t.hash]) {
            if h.far < 0.55 && dot(h.normal, d) > 0.0 {
                let who: String = things.iter().find(|q| q.hash == h.of).map(|q| format!("{}@{:.2}", q.actor, crate::mat::len(crate::mat::sub(q.at, t.at)))).unwrap_or(if h.of == 0 { "map".to_string() } else { "unknown".to_string() });
                near.push(format!("{:.2}:{who}", h.far));
            }
        }
    }
    format!("old_rule {old} twins {tw:?} near_back {near:?}")
}

fn moved(t: &Target, at: V3) -> Target {
    Target { at, ..t.clone() }
}

#[test]
#[ignore]
fn gridless_maps_and_how_much_of_them_stands_on_a_floor() {
    let o: Opts = Opts::parse(&["audit".to_string(), "--all".to_string()]).unwrap();
    let mut s: Shelf = Shelf::open(&o).ok().unwrap();
    let Shelf { lib, names } = &mut s;
    let bases: Vec<String> = lib.defs.iter().map(|d| d.base.clone()).collect();
    for map in bases {
        let open: Open = lib.map(&map).ok().unwrap();
        if !matches!(open.grid, Ok(None)) {
            continue;
        }
        let bytes: Vec<u8> = lib.fs.read_zs(&open.def.body_rel(None)).ok().unwrap();
        let old: bool = crate::body::World { places: &open.places, origin: None, fs: &mut lib.fs, actors: &mut lib.actors }.read(&bytes).is_ok();
        let new: bool = crate::body::World { places: &open.places, origin: Some([0.0; 3]), fs: &mut lib.fs, actors: &mut lib.actors }.read(&bytes).is_ok();
        let m: Mapped = mapped(lib, names, &map).ok().unwrap();
        let mut land: Land = Land::of(lib, &map).ok().unwrap();
        land.guess = true;
        land.all(lib);
        let count = |f: &dyn Fn(&Target) -> bool| {
            let list: Vec<&Target> = m.placed.iter().map(|p| &p.target).filter(|t| f(t)).collect();
            (list.iter().filter(|t| facts::grounded(&land.solid, t)).count(), list.len())
        };
        let (c, cn): (usize, usize) = count(&|t| standing(t));
        let (e, en): (usize, usize) = count(&|t| t.actor.starts_with(crate::boxes::ENEMY));
        println!("GRIDLESS {map} | read before {old} now {new} | checks {c}/{cn} | enemies {e}/{en} | share {:.1}% | solid triangles {}", 100.0 * (c + e) as f64 / ((cn + en).max(1)) as f64, land.solid.len());
    }
}

#[test]
#[ignore]
fn who_stands_by_the_compass_chest() {
    let o: Opts = Opts::parse(&["audit".to_string(), "--all".to_string()]).unwrap();
    let mut s: Shelf = Shelf::open(&o).ok().unwrap();
    let Shelf { lib, names } = &mut s;
    let m: Mapped = mapped(lib, names, "FireTemple").ok().unwrap();
    let things: Vec<Target> = m.placed.iter().map(|p| p.target.clone()).collect();
    let mut land: Land = Land::of(lib, "FireTemple").ok().unwrap();
    land.guess = true;
    land.all(lib);
    let sc: Scene = Scene { solid: &land.solid, nav: land.nav.as_ref(), things: &things, play: None };
    for t in things.iter().filter(|t| t.checks.iter().any(|c| c.contains("Compass Chest"))) {
        for q in things.iter().filter(|q| crate::mat::len(crate::mat::sub(q.at, t.at)) < 0.6) {
            println!("NEAR {} {} {} {:.3}", t.actor, t.hash, q.actor, crate::mat::len(crate::mat::sub(q.at, t.at)));
        }
        println!("NEAR why {}", why(&sc, t, &things));
        for (k, j) in facts::collision(&sc, t) {
            println!("NEAR {k} {j}");
        }
    }
}

#[test]
#[ignore]
fn moved_checks_are_still_found() {
    let o: Opts = Opts::parse(&["audit".to_string(), "--all".to_string()]).unwrap();
    let mut s: Shelf = Shelf::open(&o).ok().unwrap();
    let Shelf { lib, names } = &mut s;
    let mut total: BM<usize, [usize; 4]> = BM::new();
    let mut missed: Vec<String> = Vec::new();
    for map in MAPS {
        let m: Mapped = mapped(lib, names, map).ok().unwrap();
        let mut land: Land = Land::of(lib, map).ok().unwrap();
        land.guess = true;
        land.all(lib);
        let things: Vec<Target> = m.placed.iter().map(|p| p.target.clone()).collect();
        let sc: Scene = Scene { solid: &land.solid, nav: land.nav.as_ref(), things: &things, play: None };
        let mut seen: BM<usize, [usize; 4]> = BM::new();
        for t in m.labeled.iter().map(|i| &m.placed[*i].target).filter(|t| standing(t)) {
            if flagged(&sc, t).is_none() {
                continue;
            }
            let mut tries: Vec<(usize, Option<Target>)> = vec![(0, Some(t.clone()))];
            let wall: Option<(V3, f64, f64)> = wall_of(&sc, t);
            for (n, d) in WALL.iter().enumerate() {
                tries.push((1 + n, wall.filter(|w| w.2 > d + 0.05).map(|w| moved(t, add(t.at, mul(w.0, w.1 + d))))));
            }
            let fy: Option<f64> = floor_y(&sc, t);
            for (n, d) in BELOW.iter().enumerate() {
                tries.push((3 + n, fy.map(|y| moved(t, [t.at[0], y - d, t.at[2]]))));
            }
            for (v, m2) in tries {
                let e: &mut [usize; 4] = seen.entry(v).or_default();
                let got: Option<usize> = m2.as_ref().and_then(|x| flagged(&sc, x));
                match got {
                    Some(k) => {
                        e[k] += 1;
                        if (k == 2 && v > 0) || (k != 2 && v == 0) {
                            missed.push(format!("{map} | {} | {} | {} | {}", t.actor, t.checks.first().cloned().unwrap_or_default(), LABELS[v], why(&sc, m2.as_ref().unwrap_or(t), &things)));
                        }
                    }
                    None => e[3] += 1,
                }
            }
        }
        println!("TABLE {map}");
        for (v, e) in &seen {
            println!("{}", line(LABELS[*v], e));
            let t: &mut [usize; 4] = total.entry(*v).or_default();
            for i in 0..4 {
                t[i] += e[i];
            }
        }
    }
    println!("TABLE all six");
    for (v, e) in &total {
        println!("{}", line(LABELS[*v], e));
    }
    for l in &missed {
        println!("MISSED {l}");
    }
}
