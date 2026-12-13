use std::collections::BTreeMap as BM;
use std::f64::consts::PI;

use ootrr_core::json::Json;

use crate::body::{HIDDEN, MOVES};
use crate::cli::Shelf;
use crate::land::Land;
use crate::mat::{V3, add, cross, dot, len, mul, sub};
use crate::opts::Opts;
use crate::rules::around;
use crate::solid::{Hit, Solid, stops, unit};
use crate::spots;

const BODIES: [&str; 5] = ["", "Enemy_Stalfos", "Enemy_Keese", "Enemy_Leever", "Enemy_Dodongo"];
const MAPS: &str = "OOTRR_ORACLE_MAPS";
const COUNT: &str = "OOTRR_ORACLE_COUNT";
const CLOSE: f64 = 0.2;

#[derive(Default)]
struct Bad {
    places: usize,
    inside: Vec<String>,
    wall: Vec<String>,
    unseen: Vec<String>,
}

fn opts(t: &str) -> Opts {
    Opts::parse(&t.split_whitespace().map(str::to_string).collect::<Vec<String>>()).unwrap()
}

fn xyz(j: &Json, k: &str) -> V3 {
    let v: Vec<f64> = j.get(k).and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_f64).collect();
    v.try_into().unwrap()
}

fn turns(s: &Solid, of: &BM<u64, Vec<usize>>, p: V3) -> Vec<(u64, f64)> {
    let around = |i: &usize| {
        let t: [V3; 3] = s.tri(*i).0.map(|q| sub(q, p));
        let [a, b, c]: [f64; 3] = t.map(len);
        2.0 * dot(t[0], cross(t[1], t[2])).atan2(a * b * c + dot(t[0], t[1]) * c + dot(t[1], t[2]) * a + dot(t[2], t[0]) * b)
    };
    of.iter().map(|(h, all)| (*h, all.iter().map(around).sum::<f64>() / (4.0 * PI))).collect()
}

fn shells(s: &Solid) -> BM<u64, Vec<usize>> {
    let mut of: BM<u64, Vec<usize>> = BM::new();
    for i in 0..s.len() {
        let f: u16 = s.tri(i).2;
        if stops(f) && f & (MOVES | HIDDEN) != 0 {
            of.entry(s.owner(i)).or_default().push(i);
        }
    }
    of
}

fn beside_wall(s: &Solid, p: V3) -> Option<Hit> {
    [0.4, 0.6, 0.8].iter().flat_map(|y| (0..32).map(move |k| (*y, k))).find_map(|(y, k)| s.ray(add(p, [0.0, y, 0.0]), around(k, 32), CLOSE - 0.01, &[]))
}

fn look(map: &str, who: &str, count: usize, bad: &mut Bad) {
    let t: String = format!("place {map} --seed 5 --count {count} --apart 0{}", if who.is_empty() { String::new() } else { format!(" --for {who}") });
    let o: Opts = opts(&t);
    let mut s: Shelf = Shelf::open(&o).ok().unwrap();
    let Ok(got) = spots::place(&mut s, &o) else {
        println!("{t}: not answered");
        return;
    };
    let mut l: Land = Land::of(&mut s.lib, map).unwrap();
    l.all(&mut s.lib);
    let of: BM<u64, Vec<usize>> = shells(&l.solid);
    for p in got.json.get("places").and_then(Json::as_arr).unwrap() {
        let at: V3 = xyz(p, "at");
        bad.places += 1;
        bad.inside.extend(turns(&l.solid, &of, add(at, [0.0, 0.5, 0.0])).iter().filter(|x| x.1 > 0.5).map(|x| format!("{map} {who} {at:?} in {}", x.0)));
        bad.wall.extend(beside_wall(&l.solid, at).map(|h| format!("{map} {who} {at:?} at {} of {}", h.far, h.of)));
    }
    println!("{t}: {} places, inside {}, wall {}", bad.places, bad.inside.len(), bad.wall.len());
}

fn walls(map: &str, count: usize, bad: &mut Bad) {
    let o: Opts = opts(&format!("wall {map} --seed 2 --count {count}"));
    let mut s: Shelf = Shelf::open(&o).ok().unwrap();
    let Ok(got) = spots::wall(&mut s, &o) else {
        println!("wall {map}: not answered");
        return;
    };
    let mut l: Land = Land::of(&mut s.lib, map).unwrap();
    l.all(&mut s.lib);
    let all: &[Json] = got.json.get("places").and_then(Json::as_arr).unwrap();
    for w in all {
        let (at, n, link): (V3, V3, V3) = (xyz(w, "at"), xyz(w, "facing"), xyz(w.get("link").unwrap(), "at"));
        let eye: V3 = add(link, [0.0, 1.0, 0.0]);
        let to: V3 = sub(add(at, mul(n, CLOSE)), eye);
        if l.solid.ray(eye, unit(to), len(to) - 0.05, &[]).is_some() {
            bad.unseen.push(format!("{map} {at:?} from {link:?}"));
        }
        let floors: Vec<Hit> = l.solid.floors(at[0] + n[0], at[2] + n[2]);
        if floors.iter().any(|h| h.at[1] < at[1] && h.at[1] > link[1] + 0.4) {
            bad.unseen.push(format!("{map} {at:?} above another floor than {link:?}"));
        }
    }
    println!("wall {map}: {} places, unseen or above another floor {}", all.len(), bad.unseen.len());
}

#[test]
#[ignore]
fn random_places_are_outside_bodies_off_walls_and_seen() {
    let maps: String = std::env::var(MAPS).unwrap();
    let count: usize = std::env::var(COUNT).ok().and_then(|c| c.parse().ok()).unwrap_or(300);
    let mut bad: Bad = Bad::default();
    for map in maps.split(',') {
        for who in BODIES {
            look(map, who, count, &mut bad);
        }
        walls(map, count.min(150), &mut bad);
    }
    for l in bad.inside.iter().chain(&bad.wall).chain(&bad.unseen) {
        println!("BAD {l}");
    }
    println!("{} places: inside {}, wall within {CLOSE} {}, unseen {}", bad.places, bad.inside.len(), bad.wall.len(), bad.unseen.len());
    assert!(bad.places > 0 && bad.inside.is_empty() && bad.wall.is_empty() && bad.unseen.is_empty());
}

#[test]
fn a_low_enemy_s_places_are_off_the_walls() {
    if std::env::var(crate::opts::ENV).is_err() {
        return;
    }
    let mut bad: Bad = Bad::default();
    look("GerudoTrainingGround", "Enemy_Keese", 300, &mut bad);
    assert!(bad.places == 300 && bad.wall.is_empty() && bad.inside.is_empty(), "{:?} {:?}", bad.wall, bad.inside);
}

#[test]
fn the_turns_tell_inside_from_outside() {
    let mut s: Solid = Solid::default();
    crate::rules::made::block(&mut s, [-2.0, 0.0, -2.0], [2.0, 4.0, 2.0], crate::body::YES | MOVES, 7);
    let of: BM<u64, Vec<usize>> = shells(&s);
    assert!((turns(&s, &of, [0.3, 1.0, 0.2])[0].1 - 1.0).abs() < 1e-9 && turns(&s, &of, [3.0, 1.0, 0.0])[0].1.abs() < 1e-9);
    assert!(beside_wall(&s, [2.1, 0.0, 0.0]).is_some() && beside_wall(&s, [2.3, 0.0, 0.0]).is_none());
}
