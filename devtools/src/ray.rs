use std::collections::BTreeMap as BM;

use ootrr_core::json::Json;

use crate::air::OTHER_BODIES;
use crate::ask::{made_of, round};
use crate::body::MOVES;
use crate::cli::{Ask, No, Said, Shelf, said};
use crate::land::Land;
use crate::mat::{V3, add, len, mul, sub};
use crate::opts::{MOST, Opts, RAY};
use crate::rules::slope_of;
use crate::solid::{Hit, Solid, unit};
use crate::spots::LEFT_OUT;
use crate::target::vec;

const MOST_FILE: u64 = 1 << 20;

const LENGTH: f64 = 50.0;
const STEP: f64 = 100.0;
const LEVEL: f64 = 0.3;
const PASSED: [&str; 2] = [
    "hit: the first triangle that stops Link on the line, and none nearer",
    "hit: between the start and the end of the line",
];
const NOT_CHECKED: [&str; 8] = [
    "collision the game doesn't read as stopping Link (sensors, areas and no-hit layers): the line passes through it",
    "water: the line passes through it",
    OTHER_BODIES,
    "other actors: people, enemies, pots and anything with no collision of its own on the tile",
    "moving or switched collision is taken where the files put it, not where it moves to",
    "the width of what flies or looks: the line has none, an arrow and Link's reach do",
    "what the game makes while it runs",
    "parts of a map's collision that were not read (the notes name them)",
];

struct Line {
    from: V3,
    dir: V3,
    length: f64,
}

fn line_from(from: V3, to: Option<V3>, dir: Option<V3>, length_opt: Option<f64>) -> Ask<Line> {
    let (dir, length): (V3, f64) = match (to, dir) {
        (Some(_), Some(_)) => return Err(No::from("give --to or --dir, not both".to_string())),
        (None, None) => return Err(No::from("give --to <x,y,z>, or --dir <x,y,z> with --length".to_string())),
        (Some(to), None) => {
            if length_opt.is_some() {
                return Err(No::from("--length goes with --dir. --to ends the line where it says".to_string()));
            }
            let d: V3 = sub(to, from);
            (unit(d), len(d))
        }
        (None, Some(d)) => {
            let l: f64 = length_opt.unwrap_or(LENGTH);
            if !l.is_finite() || l < 0.1 || l > RAY {
                return Err(No::from(format!("length must be from 0.1 to {RAY}, not {l}")));
            }
            (unit(d), l)
        }
    };
    if len(dir) < 0.5 || length <= 0.0 {
        return Err(No::from("the line has no length or no direction".to_string()));
    }
    if length > RAY {
        return Err(No::from(format!("the line is {} long: at most {RAY}", round(length))));
    }
    Ok(Line { from, dir, length })
}

fn line(o: &Opts, from: V3) -> Ask<Line> {
    line_from(from, o.to, o.dir, o.length)
}

fn parse_v3(e: &Json, key: &str, n: usize) -> Ask<Option<V3>> {
    let Some(v) = e.get(key) else {
        return Ok(None);
    };
    if matches!(v, Json::Null) {
        return Ok(None);
    }
    if let Some(a) = v.as_arr() {
        let nums: Vec<f64> = a.iter().filter_map(Json::as_f64).filter(|x| x.is_finite()).collect();
        if nums.len() == 3 && a.len() == 3 {
            return Ok(Some([nums[0], nums[1], nums[2]]));
        }
    }
    if let Some(t) = v.as_str() {
        let nums: Vec<f64> = t.split(',').filter_map(|p| p.trim().parse::<f64>().ok().filter(|x| x.is_finite())).collect();
        if nums.len() == 3 {
            return Ok(Some([nums[0], nums[1], nums[2]]));
        }
    }
    Err(No::from(format!("ray {n} of the file has bad {key}")))
}

fn parse_len(e: &Json, n: usize) -> Ask<Option<f64>> {
    let Some(v) = e.get("length") else {
        return Ok(None);
    };
    if matches!(v, Json::Null) {
        return Ok(None);
    }
    let Some(l) = v.as_f64().filter(|x| x.is_finite()) else {
        return Err(No::from(format!("ray {n} of the file has bad length")));
    };
    Ok(Some(l))
}

fn ray_list(s: &Shelf, o: &Opts) -> Ask<Vec<(String, Line)>> {
    let path: &std::path::Path = o.file.as_deref().ok_or_else(|| No::from("no file".to_string()))?;
    let big: bool = std::fs::metadata(path).map(|m| m.len() > MOST_FILE).unwrap_or(false);
    if big {
        return Err(No::from(format!("the file of rays is over {MOST_FILE} bytes")));
    }
    let raw: String = std::fs::read_to_string(path).map_err(|e| No::from(format!("the file of rays can't be read: {e}")))?;
    let j: Json = ootrr_core::json::parse(&raw).map_err(|e| No::from(format!("the file of rays is not JSON: {e}")))?;
    let list: &[Json] = j.as_arr().ok_or_else(|| No::from("the file of rays must be a list of {map, x, y, z, ...}".to_string()))?;
    if list.is_empty() || list.len() > MOST {
        return Err(No::from(format!("the file of rays must hold 1 to {MOST} rays, not {}", list.len())));
    }
    let mut out: Vec<(String, Line)> = Vec::new();
    for (i, e) in list.iter().enumerate() {
        let n: usize = i + 1;
        let text: &str = e.get("map").and_then(Json::as_str).ok_or_else(|| No::from(format!("ray {n} of the file has no map")))?;
        let map: String = s.map(text).map_err(|m| No { msg: format!("ray {n} of the file: {}", m.msg), choices: m.choices })?;
        let mut from: V3 = [0.0; 3];
        for (k, key) in ["x", "y", "z"].iter().enumerate() {
            from[k] = e.get(key).and_then(Json::as_f64).filter(|x| x.is_finite()).ok_or_else(|| No::from(format!("ray {n} of the file has no number {key}")))?;
        }
        let to: Option<V3> = parse_v3(e, "to", n)?.or(o.to);
        let dir: Option<V3> = parse_v3(e, "dir", n)?.or(o.dir);
        let length_opt: Option<f64> = parse_len(e, n)?.or(o.length);
        let l: Line = line_from(from, to, dir, length_opt).map_err(|m| No::from(format!("ray {n} of the file: {}", m.msg)))?;
        out.push((map, l));
    }
    Ok(out)
}

fn at(l: &Line, far: f64) -> V3 {
    add(l.from, mul(l.dir, far))
}

fn side(n: V3) -> &'static str {
    if n[1] > LEVEL {
        "floor"
    } else if n[1] < -LEVEL {
        "ceiling"
    } else {
        "wall"
    }
}

fn hit_json(h: &Hit, dir: V3) -> Json {
    let of: Json = if h.of == 0 { Json::Null } else { h.of.to_string().into() };
    let mut j: Json = Json::obj()
        .with("far", Json::Num(round(h.far)))
        .with("at", vec(h.at))
        .with("normal", vec(h.normal))
        .with("side", side(h.normal).into())
        .with("slope", Json::Num(round(slope_of(h.normal))))
        .with("is", Json::strs(made_of(h)))
        .with("of", of)
        .with("back", (crate::mat::dot(h.normal, dir) > 0.0).into());
    if h.flags & MOVES != 0 {
        j.put("moves", true.into());
    }
    j
}

fn lost(r: [f64; 4], a: V3, b: V3) -> bool {
    let (mut lo, mut hi): (f64, f64) = (0.0, 1.0);
    for (k, (min, max)) in [(0, (r[0], r[2])), (2, (r[1], r[3]))] {
        let d: f64 = b[k] - a[k];
        if d.abs() < 1e-12 {
            if a[k] < min || a[k] > max {
                return false;
            }
            continue;
        }
        let (t0, t1): (f64, f64) = ((min - a[k]) / d, (max - a[k]) / d);
        lo = lo.max(t0.min(t1));
        hi = hi.min(t0.max(t1));
    }
    lo <= hi
}

fn crossed(solid: &Solid, a: V3, b: V3) -> bool {
    solid.lost.iter().any(|r| r.is_none_or(|r| lost(r, a, b)))
}

fn trace(solid: &Solid, l: &Line) -> Json {
    let hit: Option<Hit> = solid.ray(l.from, l.dir, l.length, &[]);
    let stop: f64 = hit.map_or(l.length, |h| h.far);
    let unread: bool = crossed(solid, l.from, at(l, stop));
    let mut j: Json = Json::obj().with("from", vec(l.from)).with("to", vec(at(l, l.length))).with("dir", vec(l.dir)).with("length", Json::Num(round(l.length)));
    j.put("hit", hit.map_or(Json::Null, |h| hit_json(&h, l.dir)));
    if hit.is_none() {
        j.put("why", (if unread { "nothing that stops Link was read on the line, and it crosses collision that can't be read" } else { "nothing on the line stops Link" }).into());
    }
    j.with("unread", unread.into())
}

fn rays(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    let list: Vec<(String, Line)> = ray_list(s, o)?;
    let mut by: BM<String, Vec<usize>> = BM::new();
    for (i, (map, _)) in list.iter().enumerate() {
        by.entry(map.clone()).or_default().push(i);
    }
    let mut answers: Vec<Option<Json>> = vec![None; list.len()];
    let mut notes: Vec<String> = Vec::new();
    let mut walls: Vec<String> = Vec::new();
    let mut hits: usize = 0;
    for (map, rows) in &by {
        let mut land: Land = crate::audit::land_for(&mut s.lib, &s.names, map)?;
        land.solid.open = o.open;
        let mut any_unread_hit: bool = false;
        for &i in rows {
            let l: &Line = &list[i].1;
            let steps: usize = ((l.length / STEP).ceil() as usize).max(1);
            for k in 0..=steps {
                let p: V3 = at(l, l.length * k as f64 / steps as f64);
                land.near(&mut s.lib, p[0], p[2]);
            }
            let found: Json = trace(&land.solid, l);
            let hit: bool = found.get("hit").is_some_and(|h| !matches!(h, Json::Null));
            if hit {
                hits += 1;
                if found.get("unread").and_then(Json::as_bool) == Some(true) {
                    any_unread_hit = true;
                }
            }
            let mut ans: Json = Json::obj().with("map", map.as_str().into());
            for (k, v) in found.as_obj().unwrap_or(&[]) {
                ans.put(k, v.clone());
            }
            answers[i] = Some(ans);
        }
        for n in land.wall_lines().into_iter().map(|n| format!("{map}: {n}")) {
            if !walls.contains(&n) {
                walls.push(n);
            }
        }
        for n in &land.notes {
            if !notes.contains(n) {
                notes.push(n.clone());
            }
        }
        if any_unread_hit {
            let note: String = format!("{map}: a line crosses collision that can't be read before its hit");
            if !notes.contains(&note) {
                notes.push(note);
            }
        }
    }
    if o.open {
        let note: String = LEFT_OUT.to_string();
        if !notes.contains(&note) {
            notes.push(note);
        }
    }
    let answers: Vec<Json> = answers.into_iter().flatten().collect();
    let sums: Json = Json::obj()
        .with("rays", Json::Int(answers.len() as i64))
        .with("hits", Json::Int(hits as i64))
        .with("misses", Json::Int((answers.len() - hits) as i64));
    let j: Json = Json::obj()
        .with("walked", false.into())
        .with("passed", Json::strs(PASSED))
        .with("not_checked", Json::strs(NOT_CHECKED.iter().copied().chain(walls.iter().map(String::as_str))))
        .with("sums", sums)
        .with("answers", Json::Arr(answers))
        .with("notes", Json::strs(notes.iter().map(String::as_str)));
    said(j, hits > 0)
}

pub fn ray(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    if o.file.is_some() {
        return rays(s, o);
    }
    let map: String = s.map(&o.words[0])?;
    let l: Line = line(o, o.at()?)?;
    let mut land: Land = crate::audit::land_for(&mut s.lib, &s.names, &map)?;
    land.solid.open = o.open;
    let steps: usize = ((l.length / STEP).ceil() as usize).max(1);
    for i in 0..=steps {
        let p: V3 = at(&l, l.length * i as f64 / steps as f64);
        land.near(&mut s.lib, p[0], p[2]);
    }
    let found: Json = trace(&land.solid, &l);
    let hit: bool = found.get("hit").is_some_and(|h| !matches!(h, Json::Null));
    let mut notes: Vec<String> = land.notes.clone();
    if found.get("unread").and_then(Json::as_bool) == Some(true) && hit {
        notes.push("the line crosses collision that can't be read before this hit".to_string());
    }
    if land.solid.open {
        notes.push(LEFT_OUT.to_string());
    }
    notes.dedup();
    let j: Json = Json::obj().with("map", map.as_str().into()).with("walked", false.into()).with("passed", Json::strs(PASSED)).with("not_checked", Json::strs(NOT_CHECKED.iter().copied().chain(land.wall_lines().iter().map(String::as_str))));
    let mut out: Json = j;
    for (k, v) in found.as_obj().unwrap_or(&[]) {
        out.put(k, v.clone());
    }
    said(out.with("notes", Json::strs(notes.iter().map(String::as_str))), hit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{UNKNOWN, YES};
    use crate::rules::made::{cube, floor, roof};

    fn from(p: V3, d: V3, length: f64) -> Line {
        Line { from: p, dir: unit(d), length }
    }

    fn hit_of(j: &Json) -> Option<&Json> {
        j.get("hit").filter(|h| !matches!(h, Json::Null))
    }

    fn num(h: &Json, k: &str) -> f64 {
        h.get(k).and_then(Json::as_f64).unwrap()
    }

    fn xyz(h: &Json, k: &str) -> V3 {
        let v: Vec<f64> = h.get(k).and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_f64).collect();
        v.try_into().unwrap()
    }

    fn holds_rays(solid: &Solid, l: &Line, j: &Json) -> bool {
        let Some(h) = hit_of(j) else {
            return solid.ray(l.from, l.dir, l.length, &[]).is_none();
        };
        let far: f64 = num(h, "far");
        let p: V3 = at(l, far);
        let on: bool = (0..3).all(|k| (xyz(h, "at")[k] - p[k]).abs() < 2e-3) && far >= 0.0 && far <= l.length + 1e-3;
        let first: bool = far < 2e-3 || solid.ray(l.from, l.dir, far - 2e-3, &[]).is_none();
        on && first
    }

    #[test]
    fn a_ray_down_hits_a_floor_and_says_floor() {
        let mut s: Solid = Solid::default();
        floor(&mut s, 20.0, 0.0, YES);
        let l: Line = from([1.0, 4.0, 2.0], [0.0, -1.0, 0.0], 10.0);
        let j: Json = trace(&s, &l);
        let h: &Json = hit_of(&j).unwrap();
        assert!((num(h, "far") - 4.0).abs() < 1e-6 && xyz(h, "at") == [1.0, 0.0, 2.0]);
        assert_eq!((h.get("side").and_then(Json::as_str), h.get("back").and_then(Json::as_bool)), (Some("floor"), Some(false)));
        assert!(num(h, "slope") < 0.01 && h.get("of").is_some_and(|o| matches!(o, Json::Null)));
        assert!(h.get("is").and_then(Json::as_arr).is_some_and(|a| a.iter().any(|x| x.as_str() == Some("stops Link"))));
        assert!(holds_rays(&s, &l, &j));
    }

    #[test]
    fn a_ray_up_hits_a_ceiling_and_a_ray_across_a_wall() {
        let mut s: Solid = Solid::default();
        floor(&mut s, 20.0, 0.0, YES);
        roof(&mut s, 20.0, 6.0);
        cube(&mut s, [5.0, 0.0, -20.0], [6.0, 10.0, 20.0], 7);
        let up: Line = from([0.0, 1.0, 0.0], [0.0, 1.0, 0.0], 50.0);
        let ju: Json = trace(&s, &up);
        let h: &Json = hit_of(&ju).unwrap();
        assert_eq!((h.get("side").and_then(Json::as_str), num(h, "far")), (Some("ceiling"), 5.0));
        let across: Line = from([0.0, 2.0, 0.0], [1.0, 0.0, 0.0], 50.0);
        let jw: Json = trace(&s, &across);
        let w: &Json = hit_of(&jw).unwrap();
        assert_eq!((w.get("side").and_then(Json::as_str), num(w, "far"), w.get("of").and_then(Json::as_str)), (Some("wall"), 5.0, Some("7")));
        assert_eq!(xyz(w, "normal"), [-1.0, 0.0, 0.0]);
        assert!(holds_rays(&s, &up, &ju) && holds_rays(&s, &across, &jw));
    }

    #[test]
    fn a_ray_that_ends_short_or_leaves_the_map_misses_and_says_why() {
        let mut s: Solid = Solid::default();
        cube(&mut s, [5.0, 0.0, -20.0], [6.0, 10.0, 20.0], 7);
        for (p, d, n) in [([0.0, 2.0, 0.0], [1.0, 0.0, 0.0], 4.9), ([0.0, 2.0, 0.0], [-1.0, 0.0, 0.0], 50.0), ([0.0, 20.0, 0.0], [1.0, 0.0, 0.0], 50.0)] {
            let l: Line = from(p, d, n);
            let j: Json = trace(&s, &l);
            assert!(hit_of(&j).is_none(), "{p:?} {d:?}");
            assert_eq!((j.get("why").and_then(Json::as_str), j.get("unread").and_then(Json::as_bool)), (Some("nothing on the line stops Link"), Some(false)));
            assert!(holds_rays(&s, &l, &j));
        }
    }

    #[test]
    fn a_ray_from_inside_a_body_hits_its_back_from_the_first_side() {
        let mut s: Solid = Solid::default();
        cube(&mut s, [-2.0, 0.0, -2.0], [2.0, 4.0, 2.0], 9);
        let l: Line = from([0.0, 2.0, 0.0], [1.0, 0.0, 0.0], 50.0);
        let j: Json = trace(&s, &l);
        let h: &Json = hit_of(&j).unwrap();
        assert_eq!((num(h, "far"), h.get("back").and_then(Json::as_bool), h.get("of").and_then(Json::as_str)), (2.0, Some(true), Some("9")));
        let out: Line = from([5.0, 2.0, 0.0], [-1.0, 0.0, 0.0], 50.0);
        let o: Json = trace(&s, &out);
        assert_eq!((num(hit_of(&o).unwrap(), "far"), hit_of(&o).unwrap().get("back").and_then(Json::as_bool)), (3.0, Some(false)));
        assert!(holds_rays(&s, &l, &j) && holds_rays(&s, &out, &o));
    }

    #[test]
    fn a_ray_passes_what_does_not_stop_link_and_names_what_moves() {
        let mut s: Solid = Solid::default();
        floor(&mut s, 20.0, 0.0, 0);
        floor(&mut s, 20.0, -3.0, YES | MOVES);
        let l: Line = from([0.0, 4.0, 0.0], [0.0, -1.0, 0.0], 20.0);
        let j: Json = trace(&s, &l);
        let h: &Json = hit_of(&j).unwrap();
        assert_eq!((num(h, "far"), h.get("moves").and_then(Json::as_bool)), (7.0, Some(true)));
        let mut open: Solid = Solid::default();
        open.open = true;
        floor(&mut open, 20.0, -3.0, YES | MOVES);
        assert!(hit_of(&trace(&open, &l)).is_none());
        let mut unknown: Solid = Solid::default();
        floor(&mut unknown, 20.0, 0.0, UNKNOWN);
        assert!(hit_of(&trace(&unknown, &l)).is_some());
    }

    #[test]
    fn a_ray_over_a_tile_that_was_not_read_says_so() {
        let mut s: Solid = Solid::default();
        floor(&mut s, 20.0, 0.0, YES);
        s.lost.push(Some([30.0, -5.0, 60.0, 5.0]));
        let across: Line = from([25.0, 4.0, 0.0], [1.0, 0.0, 0.0], 50.0);
        let j: Json = trace(&s, &across);
        assert!(hit_of(&j).is_none() && j.get("unread").and_then(Json::as_bool) == Some(true));
        let beside: Line = from([25.0, 4.0, 9.0], [1.0, 0.0, 0.0], 50.0);
        assert_eq!(trace(&s, &beside).get("unread").and_then(Json::as_bool), Some(false));
        let before: Line = from([0.0, 4.0, 0.0], [0.0, -1.0, 0.0], 50.0);
        assert!(hit_of(&trace(&s, &before)).is_some() && trace(&s, &before).get("unread").and_then(Json::as_bool) == Some(false));
        s.lost = vec![None];
        assert_eq!(trace(&s, &before).get("unread").and_then(Json::as_bool), Some(true));
    }

    #[test]
    fn a_ray_is_given_by_a_second_point_or_a_direction_and_a_length_and_never_both() {
        let words = |t: &str| t.split_whitespace().map(str::to_string).collect::<Vec<String>>();
        let line_of = |t: &str| line(&Opts::parse(&words(t)).unwrap(), [1.0, 2.0, 3.0]);
        let to: Line = line_of("ray M 1 2 3 --to 1,2,-1").unwrap_or_else(|n| panic!("{}", n.msg));
        assert_eq!((to.dir, to.length), ([0.0, 0.0, -1.0], 4.0));
        let dir: Line = line_of("ray M 1 2 3 --dir 0,5,0 --length 7").unwrap_or_else(|n| panic!("{}", n.msg));
        assert_eq!((dir.dir, dir.length), ([0.0, 1.0, 0.0], 7.0));
        assert_eq!(line_of("ray M 1 2 3 --dir 0,5,0").unwrap_or_else(|n| panic!("{}", n.msg)).length, LENGTH);
        for (t, why) in [
            ("ray M 1 2 3", "give --to"),
            ("ray M 1 2 3 --to 1,2,-1 --dir 0,1,0", "not both"),
            ("ray M 1 2 3 --to 1,2,-1 --length 3", "--length goes with --dir"),
            ("ray M 1 2 3 --to 1,2,3", "no length"),
            ("ray M 1 2 3 --dir 0,0,0", "no length"),
            ("ray M 1 2 3 --to 1,2,300", "at most"),
        ] {
            assert!(line_of(t).err().is_some_and(|n| n.msg.contains(why)), "{t}");
        }
        assert!(Opts::parse(&words("ray M 1 2 3 --length 201")).unwrap_err().contains("up to"));
        assert!(Opts::parse(&words("ray M 1 2 3 --length 0")).unwrap_err().contains("or more"));
        assert!(Opts::parse(&words("spot M 1 2 3 --to 1,2,3")).unwrap_err().contains("no option --to"));
    }

    fn asked(line: &str) -> (Json, bool) {
        let v: Vec<String> = line.split_whitespace().map(str::to_string).collect();
        let o: Opts = Opts::parse(&v).unwrap();
        let mut s: Shelf = Shelf::open(&o).unwrap_or_else(|n| panic!("{}", n.msg));
        let said: Said = ray(&mut s, &o).unwrap_or_else(|n| panic!("{line}: {}", n.msg));
        (said.json, said.found)
    }

    fn rechecked(line: &str) -> Option<Json> {
        let v: Vec<String> = line.split_whitespace().map(str::to_string).collect();
        let o: Opts = Opts::parse(&v).unwrap();
        let (j, found): (Json, bool) = asked(line);
        let passed: Vec<&str> = j.get("passed").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).collect();
        let not: Vec<&str> = j.get("not_checked").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).collect();
        assert_eq!(passed, PASSED.to_vec(), "{line}");
        assert_eq!(not[..NOT_CHECKED.len()].to_vec(), NOT_CHECKED.to_vec(), "{line}");
        assert!(not[NOT_CHECKED.len()..].iter().all(|n| n.starts_with("air walls: ")), "{line}");
        let mut s: Shelf = Shelf::open(&o).unwrap_or_else(|n| panic!("{}", n.msg));
        let map: String = j.get("map").and_then(Json::as_str).unwrap().to_string();
        let l: Line = self::line(&o, o.at().unwrap()).unwrap_or_else(|n| panic!("{}", n.msg));
        let mut land: Land = Land::of(&mut s.lib, &map).unwrap_or_else(|n| panic!("{n}"));
        land.solid.open = o.open;
        for i in 0..=((l.length / 25.0).ceil() as usize) {
            let p: V3 = at(&l, (l.length).min(i as f64 * 25.0));
            land.near(&mut s.lib, p[0], p[2]);
        }
        assert!(holds_rays(&land.solid, &l, &j), "{line}: {j}");
        assert_eq!(found, hit_of(&j).is_some(), "{line}");
        hit_of(&j).cloned()
    }

    #[test]
    fn a_ray_on_the_game_s_maps_passes_every_rule_it_says_it_passed_and_agrees_with_floor() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let (mut hits, mut misses, mut floors): (usize, usize, usize) = (0, 0, 0);
        for map in ["KokiriForest_Child", "KakarikoVillage_Child", "ForestTemple"] {
            let (j, _): (Json, bool) = {
                let v: Vec<String> = format!("place {map} --seed 4 --count 6").split_whitespace().map(str::to_string).collect();
                let o: Opts = Opts::parse(&v).unwrap();
                let mut s: Shelf = Shelf::open(&o).unwrap_or_else(|n| panic!("{}", n.msg));
                let said: Said = crate::spots::place(&mut s, &o).unwrap_or_else(|n| panic!("{}", n.msg));
                (said.json, said.found)
            };
            for p in j.get("places").and_then(Json::as_arr).unwrap() {
                let [x, y, z]: V3 = xyz(p, "at");
                let down: Json = rechecked(&format!("ray {map} {x} {} {z} --dir 0,-1,0 --length 6", y + 1.0)).unwrap_or_else(|| panic!("{map} {x} {y} {z}: no floor under"));
                println!("{map} {x} {y} {z}: down {} {}", num(&down, "far"), down.get("side").and_then(Json::as_str).unwrap());
                assert!((xyz(&down, "at")[1] - y).abs() < 0.05, "{down}");
                floors += 1;
                for (dx, dz) in [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0), (0.7, 0.7)] {
                    let h: Option<Json> = rechecked(&format!("ray {map} {x} {} {z} --dir {dx},0.1,{dz} --length 40", y + 1.0));
                    if h.is_some() { hits += 1 } else { misses += 1 }
                }
                let (to, _): (Json, bool) = asked(&format!("ray {map} {x} {} {z} --to {},{},{}", y + 1.0, x + 6.0, y + 1.5, z - 4.0));
                assert_eq!(num(&to, "length"), round(((6.0f64).powi(2) + 0.25 + 16.0).sqrt()));
                rechecked(&format!("ray {map} {x} {} {z} --to {},{},{}", y + 1.0, x + 6.0, y + 1.5, z - 4.0));
            }
        }
        println!("down {floors}, across {hits} hits and {misses} misses");
        assert!(floors >= 15 && hits > 10);
    }

    #[test]
    fn a_ray_through_a_door_leaves_it_out_with_open_and_says_so() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let line: &str = "ray SpiritTemple 7.344 159.418 -46.295 --dir 0,-1,0 --length 20";
        let (whole, _): (Json, bool) = asked(line);
        let (open, _): (Json, bool) = asked(&format!("{line} --open"));
        let notes = |j: &Json| j.get("notes").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).any(|n| n == LEFT_OUT);
        assert!(!notes(&whole) && notes(&open));
        rechecked(line);
        rechecked(&format!("{line} --open"));
    }

    #[test]
    fn a_gridless_map_whose_guess_is_not_clearly_better_than_a_shifted_one_is_refused_with_a_note() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let o: Opts = Opts::parse(&["ray".to_string(), "FireTemple".to_string(), "0".to_string(), "0".to_string(), "0".to_string()]).unwrap();
        let mut s: Shelf = Shelf::open(&o).unwrap_or_else(|n| panic!("{}", n.msg));
        let mut land: Land = crate::audit::land_at(&mut s.lib, &s.names, "FireTemple", 0.7, 0.5).unwrap();
        assert!(!land.guess);
        assert!(land.notes.iter().any(|n| n.contains("origin guess of 0 0 0 is not supported")), "{:?}", land.notes);
        land.all(&mut s.lib);
        assert_eq!(land.solid.len(), 0);
        assert!(land.notes.iter().any(|n| n.contains("can't be read")), "{:?}", land.notes);
    }

    #[test]
    fn a_ray_down_from_a_placed_enemy_of_a_gridless_map_hits_a_floor_and_says_the_origin_is_guessed() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let o: Opts = Opts::parse(&["ray".to_string(), "FireTemple".to_string(), "0".to_string(), "0".to_string(), "0".to_string()]).unwrap();
        let mut s: Shelf = Shelf::open(&o).unwrap_or_else(|n| panic!("{}", n.msg));
        let m: crate::audit::Mapped = crate::audit::mapped(&mut s.lib, &s.names, "FireTemple").unwrap();
        let mut land: Land = crate::audit::land_for(&mut s.lib, &s.names, "FireTemple").unwrap();
        assert!(land.guess && land.notes.iter().any(|n| n.starts_with("terrain origin guessed at 0 0 0, supported by ")), "{:?}", land.notes);
        land.all(&mut s.lib);
        let enemies: Vec<V3> = m.placed.iter().map(|p| &p.target).filter(|t| t.actor.starts_with(crate::boxes::ENEMY)).take(20).map(|t| t.at).collect();
        assert!(!enemies.is_empty());
        let hits: usize = enemies.iter().filter(|e| land.solid.ray([e[0], e[1] + 1.0, e[2]], [0.0, -1.0, 0.0], 6.0, &[]).is_some_and(|h| hit_json(&h, [0.0, -1.0, 0.0]).get("side").and_then(Json::as_str) == Some("floor"))).count();
        println!("{hits} of {} enemy rays hit a floor", enemies.len());
        assert!(hits * 5 >= enemies.len() * 4, "{hits} of {}", enemies.len());
        let e: V3 = enemies[0];
        let (j, _): (Json, bool) = asked(&format!("ray FireTemple {} {} {} --dir 0,-1,0 --length 6", e[0], e[1] + 1.0, e[2]));
        assert!(j.get("unread").and_then(Json::as_bool) != Some(true), "{j:?}");
        let notes: Vec<&str> = j.get("notes").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).collect();
        assert!(notes.iter().any(|n| n.starts_with("terrain origin guessed at 0 0 0, supported by ") && n.contains("m off: ")), "{notes:?}");
    }

    #[test]
    fn ray_file_opts_parse_and_entry_vectors_parse() {
        let o: Opts = Opts::parse(&["ray".to_string(), "--file".to_string(), "rays.json".to_string()]).unwrap();
        assert_eq!(o.file.as_deref(), Some(std::path::Path::new("rays.json")));
        assert!(o.words.is_empty());
        let bad: Result<Opts, String> = Opts::parse(&["ray".to_string(), "HyruleField".to_string(), "--file".to_string(), "rays.json".to_string()]);
        assert!(bad.is_err());
        let e: Json = ootrr_core::json::parse(r#"{"dir":[0,-1,0],"to":"1,2,3","length":4.5}"#).unwrap();
        assert_eq!(parse_v3(&e, "dir", 1).unwrap_or_else(|n| panic!("{}", n.msg)), Some([0.0, -1.0, 0.0]));
        assert_eq!(parse_v3(&e, "to", 1).unwrap_or_else(|n| panic!("{}", n.msg)), Some([1.0, 2.0, 3.0]));
        assert_eq!(parse_len(&e, 1).unwrap_or_else(|n| panic!("{}", n.msg)), Some(4.5));
        let l: Line = line_from([1.0, 2.0, 3.0], None, Some([0.0, -1.0, 0.0]), Some(4.5)).unwrap_or_else(|n| panic!("{}", n.msg));
        assert_eq!((l.from, l.dir, l.length), ([1.0, 2.0, 3.0], [0.0, -1.0, 0.0], 4.5));
    }

    #[test]
    fn ray_file_batch_matches_single_ray_on_real_map() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let (single, _): (Json, bool) = asked("ray KokiriForest_Child 0 5 0 --dir 0,-1,0 --length 20");
        let tmp: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr_devtools_ray_batch_{}.json", std::process::id()));
        let body: String = r#"[{"map":"KokiriForest_Child","x":0,"y":5,"z":0,"dir":[0,-1,0],"length":20},{"map":"KokiriForest_Child","x":0,"y":5,"z":0,"dir":"0,1,0","length":2}]"#.to_string();
        std::fs::write(&tmp, body).unwrap();
        let path_str: String = tmp.to_string_lossy().to_string();
        let o: Opts = Opts::parse(&["ray".to_string(), "--file".to_string(), path_str]).unwrap();
        let mut s: Shelf = Shelf::open(&o).unwrap_or_else(|n| panic!("{}", n.msg));
        let got: Said = ray(&mut s, &o).unwrap_or_else(|n| panic!("{}", n.msg));
        let _ = std::fs::remove_file(&tmp);
        let answers: &[Json] = got.json.get("answers").and_then(Json::as_arr).unwrap();
        assert_eq!(answers.len(), 2);
        assert_eq!(answers[0].get("hit"), single.get("hit"));
        assert_eq!(got.json.get("sums").and_then(|x| x.get("rays")).and_then(Json::as_i64), Some(2));
    }
}
