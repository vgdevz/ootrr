use std::collections::{BTreeMap as Tree, HashMap as Map, HashSet as Set};
use std::fs;
use std::path::Path as P;

use crate::horde;

use ootrr_core::byml::{Byml, Node as Nd};
use ootrr_core::difficulty::ambush::vec3 as v3;
use ootrr_core::enemy_rando::data::{self as ed, Anchor, Kind, Origin};
use ootrr_core::enemy_rando::plan::MAX_EXTRAS_PER_ROOM as ROOM_CAP;
use ootrr_core::difficulty::extras::{gyaml, pos, room};
use ootrr_core::difficulty::ground::{self, Ground};
use ootrr_core::difficulty::horde::map_of;
use ootrr_core::difficulty::moving_ground::{self as mg, Movers as Mv};
use ootrr_core::error::{Error as E, Res};
use ootrr_core::json::{self, Json as J};
use ootrr_core::json::Limits as Lim;

const MOVERS_LIMIT: Lim = Lim { depth: 64, bytes: 1 << 30 };
use ootrr_core::placement::hash_of;
use ootrr_core::rng::Rng;
use ootrr_core::romfs::Romfs;
use ootrr_core::staging::Out;

const WANT: usize = 7000;
const KEEP_AWAY: f64 = 6.0;
const STEPS: [i64; 6] = [900, 1000, 1200, 1500, 2000, 3000];
const POOL_SEED: &str = "extra-pool-v1";

fn anchor_of(o: &J) -> &str {
    o.get("anchor").and_then(J::as_str).unwrap_or("")
}

fn is_water_spot(spot: &J) -> bool {
    let near: bool = spot.get("water_near").and_then(J::as_bool) == Some(true);
    let deep: bool = spot.get("water_depth").and_then(J::as_f64).is_some_and(|d| d > 0.0);
    let wet_offer: bool = spot
        .get("offers")
        .and_then(J::as_arr)
        .is_some_and(|a| a.iter().any(|o| matches!(anchor_of(o), "water_surface" | "underwater")));
    near || deep || wet_offer
}

fn water_spot(mut spot: J) -> J {
    if !is_water_spot(&spot) {
        return spot;
    }
    let offers: Vec<J> = spot.get("offers").and_then(J::as_arr).map(|a| a.to_vec()).unwrap_or_default();
    let mut air: Vec<J> = offers.iter().filter(|o| anchor_of(o) == "air").cloned().collect();
    if air.is_empty() {
        let first: Option<&J> = offers.first();
        let clear: J = first.and_then(|o| o.get("clear_radius")).cloned().unwrap_or(J::Num(0.25));
        let head: J = first.and_then(|o| o.get("headroom")).cloned().unwrap_or(J::Num(0.5));
        air.push(J::obj().with("anchor", J::Str("air".to_string())).with("clear_radius", clear).with("headroom", head));
    }
    air.extend(offers.iter().filter(|o| anchor_of(o) == "ceiling").cloned());
    spot.put("offers", J::Arr(air));
    spot
}

fn water_rows(text: &str) -> Res<(String, usize)> {
    let mut j: J = json::parse(text)?;
    let J::Arr(rows) = &mut j else {
        return Err(E::Format("gen-extra-enemies: the file is not a list"));
    };
    let mut n: usize = 0;
    for r in rows.iter_mut() {
        if r.get("origin").and_then(J::as_str) != Some("generated") {
            continue;
        }
        let spot: J = r.get("spot").cloned().ok_or(E::Format("gen-extra-enemies: a generated row has no spot"))?;
        let new: J = water_spot(spot.clone());
        if new != spot {
            r.put("spot", new);
            n += 1;
        }
    }
    Ok((format!("{}\n", j.pretty()), n))
}

fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

fn anchor_name(a: Anchor) -> &'static str {
    ed::ANCHORS.iter().find(|x| x.1 == a).map_or("floor", |x| x.0)
}

fn spot_for(k: &Kind, at: [f32; 3], g: Option<&Ground>) -> Option<J> {
    let clear: f64 = g.map_or(1.5, |m| m.clear(at) as f64).max(0.25);
    let head: f64 = g
        .and_then(|m| {
            m.floors(at[0], at[2])
                .into_iter()
                .filter(|(y, _)| *y > at[1] + 0.5)
                .map(|(y, _)| (y - at[1]) as f64)
                .reduce(f64::min)
        })
        .unwrap_or(12.0)
        .max(0.5);
    if let Some(n) = k.needs {
        if n.clear_radius.is_some_and(|r| clear + 1e-4 < r) || n.headroom.is_some_and(|h| head + 1e-4 < h) {
            return None;
        }
    }
    let drop: f64 = g
        .and_then(|m| m.floor_near(at[0], at[1], at[2], 0.5, 30.0).map(|(y, _)| (at[1] - y).max(0.0) as f64))
        .unwrap_or(0.0);
    let mut offers: Vec<J> = Vec::new();
    for a in &k.anchors {
        offers.push(
            J::obj()
                .with("anchor", J::Str(anchor_name(*a).to_string()))
                .with("clear_radius", J::Num(r3(clear)))
                .with("headroom", J::Num(r3(head))),
        );
    }
    if offers.is_empty() {
        offers.push(
            J::obj()
                .with("anchor", J::Str("floor".to_string()))
                .with("clear_radius", J::Num(r3(clear)))
                .with("headroom", J::Num(r3(head))),
        );
    }
    Some(
        J::obj()
            .with("offers", J::Arr(offers))
            .with("floor_drop", J::Num(r3(drop)))
            .with("water_depth", J::Null)
            .with("nearest_open", J::Null)
            .with("has_voids", J::Bool(false))
            .with("offers_from", J::Str("point".to_string()))
            .with("water_near", J::Bool(false)),
    )
}

fn age_of(stem: &str) -> &'static str {
    if stem.ends_with("_Child") {
        "child"
    } else if stem.ends_with("_Adult") || stem.ends_with("_Adult_Alternative") {
        "adult"
    } else {
        "both"
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub map: String,
    pub room: Option<i64>,
    pub pos: [f64; 3],
}

#[derive(Clone, Debug)]
struct Cand {
    stem: String,
    at: Spot,
    age: &'static str,
    kind: String,
    yaw: f64,
    spot: J,
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    let d: f64 = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    d < KEEP_AWAY
}

fn pick(cands: Vec<Cand>, fixed: &[Spot], want: usize) -> Vec<Cand> {
    let mut used: Map<(String, i64), usize> = Map::new();
    for f in fixed {
        if let Some(r) = f.room {
            *used.entry((f.map.clone(), r)).or_insert(0) += 1;
        }
    }
    let mut by_map: Map<&str, Vec<[f64; 3]>> = Map::new();
    for f in fixed {
        by_map.entry(f.map.as_str()).or_default().push(f.pos);
    }
    let free: Vec<usize> = (0..cands.len())
        .filter(|i| !by_map.get(cands[*i].at.map.as_str()).is_some_and(|v| v.iter().any(|p| near(*p, cands[*i].at.pos))))
        .collect();
    let mut order: Vec<usize> = free;
    let mut rng: Rng = Rng::from_text(&format!("{POOL_SEED}|pick"));
    rng.shuffle(&mut order);
    let mut keep: Vec<usize> = Vec::new();
    for i in order {
        if keep.len() >= want {
            break;
        }
        if let Some(r) = cands[i].at.room {
            let n: &mut usize = used.entry((cands[i].at.map.clone(), r)).or_insert(0);
            if *n >= ROOM_CAP {
                continue;
            }
            *n += 1;
        }
        keep.push(i);
    }
    keep.sort_unstable();
    keep.into_iter().map(|i| cands[i].clone()).collect()
}

fn row(id: String, c: &Cand, stamp: &str) -> J {
    let at: [f64; 3] = c.at.pos;
    J::obj()
        .with("id", J::Str(id))
        .with("hash", J::Null)
        .with("source", J::Str("extra".to_string()))
        .with("origin", J::Str("generated".to_string()))
        .with("setting", J::Str("more_enemies".to_string()))
        .with("shuffle", J::Bool(true))
        .with("map", J::Str(c.at.map.clone()))
        .with("room", c.at.room.map_or(J::Null, J::Int))
        .with("age", J::Str(c.age.to_string()))
        .with("kind", J::Str(c.kind.clone()))
        .with("scale", J::Null)
        .with("scope", J::Str("enemy".to_string()))
        .with("pos", J::Arr(vec![J::Num(r3(at[0])), J::Num(r3(at[1])), J::Num(r3(at[2]))]))
        .with("rot_y", J::Num(r3(c.yaw)))
        .with("spot", c.spot.clone())
        .with("drop", J::obj().with("location", J::Null))
        .with("can_be_swapped", J::Bool(true))
        .with("always", J::Bool(false))
        .with("generated", J::Str(stamp.to_string()))
}

fn candidates(rf: &mut Romfs, d: &ed::Data, extra: i64, movers: Option<&Tree<String, Mv>>, unknown: &mut Set<String>) -> Res<(Vec<Cand>, usize)> {
    let none = |_: &str| -> Option<Vec<u8>> { None };
    let mut of = |m: &str| -> Res<Option<Mv>> {
        let Some(all) = movers else {
            return Ok(None);
        };
        let got: Option<Mv> = all.get(m).cloned();
        if got.is_none() {
            unknown.insert(m.to_string());
        }
        Ok(got)
    };
    let (outs, refused): (Vec<Out>, usize) = horde::stage_with(rf, &none, POOL_SEED, extra, true, &mut of)?;
    let mut found: Vec<Cand> = Vec::new();
    let mut grounds: Tree<String, Option<Ground>> = Tree::new();
    for o in &outs {
        if !o.path.starts_with("Banc/") || !o.path.ends_with(".bcett.byml.zs") {
            continue;
        }
        let dir: &str = o.path.split('/').nth(1).unwrap_or("");
        let stem: String = map_of(&o.path).unwrap_or_else(|| dir.to_string());
        if !grounds.contains_key(&stem) {
            let loaded: Option<Ground> = ground::load(rf, &stem)?;
            grounds.insert(stem.clone(), loaded);
        }
        let g: Option<&Ground> = grounds.get(&stem).and_then(|x| x.as_ref());
        let van_raw: Vec<u8> = rf.zs.decompress(&rf.read(&o.path)?)?;
        let van: Byml = Byml::parse(&van_raw)?;
        let old: Set<u64> = van.root.get("Actors").and_then(Nd::as_arr).unwrap_or(&[]).iter().filter_map(hash_of).collect();
        let new_raw: Vec<u8> = rf.zs.decompress(&o.z)?;
        let cur: Byml = Byml::parse(&new_raw)?;
        for a in cur.root.get("Actors").and_then(Nd::as_arr).unwrap_or(&[]) {
            let Some(h) = hash_of(a) else {
                continue;
            };
            if old.contains(&h) {
                continue;
            }
            let kind: &str = gyaml(a);
            let Some(k) = d.kind(kind) else {
                continue;
            };
            let Some(at) = pos(a) else {
                continue;
            };
            let Some(spot) = spot_for(k, at, g) else {
                continue;
            };
            found.push(Cand {
                stem: stem.clone(),
                at: Spot { map: dir.to_string(), room: room(a).map(i64::from), pos: [at[0] as f64, at[1] as f64, at[2] as f64] },
                age: age_of(&stem),
                kind: kind.to_string(),
                yaw: v3(a, "Rotate").map_or(0.0, |r| r[1] as f64),
                spot: water_spot(spot),
            });
        }
    }
    Ok((found, refused))
}

fn fixed_from(text: &str) -> Res<Vec<Spot>> {
    let j: J = json::parse(text)?;
    let rows: &[J] = j.as_arr().ok_or(E::Format("gen-extra-enemies: the base file is not a list"))?;
    let mut out: Vec<Spot> = Vec::new();
    for r in rows {
        if !matches!(r.get("origin").and_then(J::as_str), Some("special") | Some("hand")) {
            continue;
        }
        let p: &[J] = r.get("pos").and_then(J::as_arr).ok_or(E::Format("gen-extra-enemies: a row has no pos"))?;
        let c: Vec<f64> = p.iter().filter_map(J::as_f64).collect();
        if c.len() != 3 {
            return Err(E::Format("gen-extra-enemies: a pos is not three numbers"));
        }
        out.push(Spot {
            map: r.get("map").and_then(J::as_str).ok_or(E::Format("gen-extra-enemies: a row has no map"))?.to_string(),
            room: r.get("room").and_then(J::as_i64),
            pos: [c[0], c[1], c[2]],
        });
    }
    Ok(out)
}

fn fixed_from_data(d: &ed::Data) -> Vec<Spot> {
    d.placements.iter().filter(|p| matches!(p.origin, Origin::Special | Origin::Hand)).map(|p| Spot { map: p.map.clone(), room: p.room, pos: p.pos }).collect()
}

pub fn run(args: &[String]) -> Res<()> {
    if args.first().map(String::as_str) == Some("--water") {
        if args.len() != 3 {
            return Err(E::Format("usage: ootrr gen-extra-enemies --water <placements.json> <out_json>"));
        }
        let (text, n): (String, usize) = water_rows(&fs::read_to_string(&args[1])?)?;
        fs::write(&args[2], text)?;
        println!("gen-extra-enemies: {n} generated rows near water now offer only air (and ceiling)");
        return Ok(());
    }
    let mut pos_args: Vec<&String> = Vec::new();
    let mut base: Option<&String> = None;
    let mut want: usize = WANT;
    let mut mfile: Option<&String> = None;
    let mut i: usize = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--movers" => {
                i += 1;
                mfile = Some(args.get(i).ok_or(E::Format("--movers needs a moving-surfaces file"))?);
            }
            "--base" => {
                i += 1;
                base = Some(args.get(i).ok_or(E::Format("--base needs a placements file"))?);
            }
            "--rows" => {
                i += 1;
                want = args.get(i).and_then(|s| s.parse().ok()).ok_or(E::Format("--rows needs a number"))?;
            }
            _ => pos_args.push(&args[i]),
        }
        i += 1;
    }
    if pos_args.len() != 3 {
        return Err(E::Format("usage: ootrr gen-extra-enemies <romfs_root> <out_json> <generated-YYYY-MM-DD> [--base <placements.json>] [--rows N] [--movers <moving_surfaces.json>]"));
    }
    let stamp: String = pos_args[2].to_string();
    let movers: Option<Tree<String, Mv>> = match mfile {
        Some(f) => Some(mg::read_all(&json::parse_with(&fs::read_to_string(f)?, &MOVERS_LIMIT)?)?),
        None => None,
    };
    let mut unknown: Set<String> = Set::new();
    let mut refused: usize = 0;
    let mut rf: Romfs = Romfs::open(P::new(pos_args[0]))?;
    let d: &ed::Data = ed::data()?;
    let fixed: Vec<Spot> = match base {
        Some(b) => fixed_from(&fs::read_to_string(b)?)?,
        None => fixed_from_data(d),
    };
    let mut chosen: Vec<Cand> = Vec::new();
    for extra in STEPS {
        let (found, r): (Vec<Cand>, usize) = candidates(&mut rf, d, extra, movers.as_ref(), &mut unknown)?;
        refused += r;
        chosen = pick(found, &fixed, want);
        println!("gen-extra-enemies: extra {extra}: {} placements kept of the pool, wanted {want}", chosen.len());
        if chosen.len() >= want {
            break;
        }
    }
    let mut miss: Vec<String> = unknown.into_iter().collect();
    miss.sort();
    match &movers {
        Some(_) if miss.is_empty() => println!("gen-extra-enemies: {refused} tries refused by the moving-surface rule"),
        Some(_) => println!("gen-extra-enemies: {refused} tries refused by the moving-surface rule (not checked, no entry in the moving-surfaces file: {})", miss.join(", ")),
        None => println!("gen-extra-enemies: moving surfaces not checked: no --movers file given"),
    }
    let mut per_map: Tree<String, usize> = Tree::new();
    let mut rows: Vec<J> = Vec::new();
    for c in &chosen {
        let n: &mut usize = per_map.entry(c.stem.clone()).or_insert(0);
        *n += 1;
        rows.push(row(format!("extra/horde/{}/{:04}", c.stem, *n), c, &stamp));
    }
    let n: usize = rows.len();
    fs::write(pos_args[1], format!("{}\n", J::Arr(rows).pretty()))?;
    println!("gen-extra-enemies: wrote {n} generated horde placements to {}", pos_args[1]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(map: &str, room: Option<i64>, x: f64) -> Cand {
        Cand { stem: map.to_string(), at: Spot { map: map.to_string(), room, pos: [x, 0.0, 0.0] }, age: "both", kind: "Enemy_K".to_string(), yaw: 0.0, spot: J::Null }
    }

    fn fix(map: &str, room: Option<i64>, x: f64) -> Spot {
        Spot { map: map.to_string(), room, pos: [x, 0.0, 0.0] }
    }

    fn counts(chosen: &[Cand], fixed: &[Spot]) -> Map<(String, i64), usize> {
        let mut m: Map<(String, i64), usize> = Map::new();
        for r in chosen.iter().map(|c| &c.at).chain(fixed.iter()) {
            if let Some(n) = r.room {
                *m.entry((r.map.clone(), n)).or_insert(0) += 1;
            }
        }
        m
    }

    #[test]
    fn a_room_never_holds_more_than_the_cap_counting_the_hand_and_special_rows() {
        let fixed: Vec<Spot> = (0..5).map(|i| fix("M", Some(1), 1000.0 + i as f64 * 100.0)).collect();
        let mut cands: Vec<Cand> = (0..40).map(|i| cand("M", Some(1), i as f64 * 10.0)).collect();
        cands.extend((0..40).map(|i| cand("M", Some(2), i as f64 * 10.0)));
        cands.extend((0..40).map(|i| cand("M", None, i as f64 * 10.0)));
        let got: Vec<Cand> = pick(cands, &fixed, 1000);
        let c: Map<(String, i64), usize> = counts(&got, &fixed);
        assert_eq!(c[&("M".to_string(), 1)], ROOM_CAP);
        assert_eq!(c[&("M".to_string(), 2)], ROOM_CAP);
        assert_eq!(got.iter().filter(|x| x.at.room == Some(1)).count(), ROOM_CAP - 5);
        assert_eq!(got.iter().filter(|x| x.at.room.is_none()).count(), 40);
    }

    #[test]
    fn a_full_room_of_fixed_rows_takes_no_new_row() {
        let fixed: Vec<Spot> = (0..ROOM_CAP).map(|i| fix("M", Some(3), 1000.0 + i as f64 * 100.0)).collect();
        let cands: Vec<Cand> = (0..10).map(|i| cand("M", Some(3), i as f64 * 10.0)).collect();
        assert!(pick(cands, &fixed, 100).is_empty());
    }

    #[test]
    fn a_new_row_stands_at_least_six_units_from_every_fixed_row_of_its_map() {
        let fixed: Vec<Spot> = vec![fix("M", None, 0.0)];
        let cands: Vec<Cand> = vec![cand("M", None, 5.9), cand("M", None, 6.0), cand("M", None, -3.0), cand("N", None, 1.0)];
        let got: Vec<Cand> = pick(cands, &fixed, 10);
        let xs: Vec<(String, f64)> = got.iter().map(|c| (c.at.map.clone(), c.at.pos[0])).collect();
        assert_eq!(xs, vec![("M".to_string(), 6.0), ("N".to_string(), 1.0)]);
        for c in &got {
            for f in fixed.iter().filter(|f| f.map == c.at.map) {
                assert!(!near(f.pos, c.at.pos));
            }
        }
    }

    #[test]
    fn the_pick_stops_at_the_wanted_count_and_is_repeatable() {
        let cands: Vec<Cand> = (0..100).map(|i| cand("M", None, i as f64 * 10.0)).collect();
        let a: Vec<Cand> = pick(cands.clone(), &[], 30);
        let b: Vec<Cand> = pick(cands, &[], 30);
        assert_eq!(a.len(), 30);
        assert_eq!(a.iter().map(|c| c.at.pos[0] as i64).collect::<Vec<i64>>(), b.iter().map(|c| c.at.pos[0] as i64).collect::<Vec<i64>>());
        assert!(a.windows(2).all(|w| w[0].at.pos[0] < w[1].at.pos[0]));
    }

    fn spot_of(anchors: &[&str]) -> J {
        let offers: Vec<J> = anchors.iter().map(|a| J::obj().with("anchor", J::Str(a.to_string())).with("clear_radius", J::Num(1.5)).with("headroom", J::Num(3.0))).collect();
        J::obj().with("offers", J::Arr(offers))
    }

    fn anchors(s: &J) -> Vec<String> {
        s.get("offers").and_then(J::as_arr).unwrap_or(&[]).iter().map(|o| anchor_of(o).to_string()).collect()
    }

    #[test]
    fn a_generated_row_near_water_offers_no_floor_wall_sand_or_water_anchor() {
        for set in [&["floor"][..], &["wall"], &["sand"], &["water_surface"], &["underwater"], &["floor", "wall", "ceiling"], &["air", "floor"]] {
            let s: J = spot_of(set).with("water_near", J::Bool(true));
            let got: Vec<String> = anchors(&water_spot(s));
            assert!(!got.is_empty() && got.iter().all(|a| a == "air" || a == "ceiling"), "{set:?} {got:?}");
            assert!(got.iter().any(|a| a == "air"), "{set:?}");
            assert_eq!(got.iter().any(|a| a == "ceiling"), set.contains(&"ceiling"), "{set:?}");
        }
        let deep: J = spot_of(&["floor"]).with("water_depth", J::Num(1.2));
        assert_eq!(anchors(&water_spot(deep)), vec!["air"]);
        let surf: J = spot_of(&["water_surface", "floor"]);
        assert_eq!(anchors(&water_spot(surf)), vec!["air"]);
    }

    #[test]
    fn a_dry_spot_keeps_its_offers() {
        let s: J = spot_of(&["floor", "wall"]).with("water_near", J::Bool(false)).with("water_depth", J::Null);
        assert_eq!(water_spot(s.clone()), s);
    }

    #[test]
    fn the_water_mode_rewrites_only_generated_rows_with_water_signals() {
        let text: &str = r#"[{"origin":"generated","map":"LakeHylia","spot":{"water_near":true,"offers":[{"anchor":"floor","clear_radius":1.0,"headroom":2.0}]}},{"origin":"vanilla","map":"LakeHylia","spot":{"water_near":true,"offers":[{"anchor":"floor","clear_radius":1.0,"headroom":2.0}]}},{"origin":"generated","map":"ZoraRiver","spot":{"water_near":false,"offers":[{"anchor":"floor","clear_radius":1.0,"headroom":2.0}]}},{"origin":"generated","map":"HyruleField","spot":{"water_depth":0.8,"offers":[{"anchor":"floor","clear_radius":1.0,"headroom":2.0}]}}]"#;
        let (out, n): (String, usize) = water_rows(text).unwrap();
        let j: J = json::parse(&out).unwrap();
        let rows: &[J] = j.as_arr().unwrap();
        assert_eq!(n, 2);
        assert_eq!(anchors(rows[0].get("spot").unwrap()), vec!["air"]);
        assert_eq!(anchors(rows[1].get("spot").unwrap()), vec!["floor"]);
        assert_eq!(anchors(rows[2].get("spot").unwrap()), vec!["floor"]);
        assert_eq!(anchors(rows[3].get("spot").unwrap()), vec!["air"]);
        assert_eq!(water_rows(&out).unwrap().1, 0);
    }

    #[test]
    fn a_generated_row_carries_its_origin_and_stamp_and_no_gate() {
        let r: J = row("extra/horde/M/0001".to_string(), &cand("M", Some(1), 0.0), "generated-x");
        assert_eq!(r.get("origin").and_then(J::as_str), Some("generated"));
        assert_eq!(r.get("generated").and_then(J::as_str), Some("generated-x"));
        assert!(r.get("gate").is_none());
    }

    #[test]
    fn the_fixed_rows_are_the_special_and_hand_ones_of_the_base_file() {
        let text: &str = r#"[{"origin":"vanilla","map":"A","room":1,"pos":[0,0,0]},{"origin":"special","map":"B","room":2,"pos":[1,2,3]},{"origin":"hand","map":"C","room":null,"pos":[4,5,6]},{"origin":"generated","map":"D","room":1,"pos":[0,0,0]}]"#;
        let got: Vec<Spot> = fixed_from(text).unwrap();
        assert_eq!(got, vec![Spot { map: "B".to_string(), room: Some(2), pos: [1.0, 2.0, 3.0] }, Spot { map: "C".to_string(), room: None, pos: [4.0, 5.0, 6.0] }]);
    }
}
