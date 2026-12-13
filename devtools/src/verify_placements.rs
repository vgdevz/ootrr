use std::collections::BTreeMap as BM;
use std::fs;
use std::path::Path as P;

use ootrr_core::difficulty::{fireballs, gates};
use ootrr_core::enemy_rando::data as ed;
use ootrr_core::error::Res;
use ootrr_core::json::{self as jp, Json, Limits as Lim};

use crate::body::VOID;
use crate::cli::{Ask, No, Said, Shelf, said};
use crate::land::Land;
use crate::library::Library;
use crate::mat::V3;
use crate::movers::checked_line;
use crate::opts::Opts;
use crate::rules::{Span, ground};
use crate::solid::{Hit, Solid};
use crate::target::vec;

const FILE_LIMIT: Lim = Lim { depth: 64, bytes: 256 << 20 };
const FLOOR_SPAN: Span = Span { up: 1.5, down: 2.5 };
const DEFAULT_HEIGHT: f64 = 1.2;
const CEIL_LIFT: f64 = 0.25;
const CEIL_MARGIN: f64 = 0.15;

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: String,
    pub source: &'static str,
    pub map: String,
    pub pos: V3,
    pub kind: String,
    pub floor: bool,
    pub height: f64,
}

#[derive(Clone, Debug)]
pub struct Failure {
    pub entry: Entry,
    pub reason: &'static str,
}

pub struct Report {
    pub checked: usize,
    pub failed: usize,
    pub maps_checked: usize,
    pub maps_not_checked: Vec<String>,
    pub failures: Vec<Failure>,
    pub notes: Vec<String>,
}

pub fn check_point(solid: &Solid, pos: V3, floor: bool, height: f64) -> Option<&'static str> {
    if !floor {
        return None;
    }
    let Some(h) = ground(solid, pos, FLOOR_SPAN, 0, 0) else {
        return Some("no floor");
    };
    if h.flags & VOID != 0 {
        return Some("void floor");
    }
    if height > CEIL_LIFT + CEIL_MARGIN {
        let origin: V3 = [pos[0], h.at[1] + CEIL_LIFT, pos[2]];
        let reach: f64 = height - CEIL_LIFT;
        if let Some(c) = solid.ray(origin, [0.0, 1.0, 0.0], reach, &[]) {
            let _: Hit = c;
            if c.far < reach - CEIL_MARGIN {
                return Some("low ceiling");
            }
        }
    }
    None
}

fn variants_for(lib: &Library, map: &str, age: &str) -> Vec<String> {
    if lib.def(map).is_ok() {
        return vec![map.to_string()];
    }
    let child: String = format!("{map}_Child");
    let adult: String = format!("{map}_Adult");
    match age {
        "child" if lib.def(&child).is_ok() => vec![child],
        "adult" if lib.def(&adult).is_ok() => vec![adult],
        _ => {
            let mut out: Vec<String> = Vec::new();
            if lib.def(&child).is_ok() {
                out.push(child);
            }
            if lib.def(&adult).is_ok() {
                out.push(adult);
            }
            if out.is_empty() {
                out.push(map.to_string());
            }
            out
        }
    }
}

fn json_pos(r: &Json) -> Option<V3> {
    let a: &[Json] = r.get("pos").and_then(Json::as_arr).filter(|a| a.len() == 3)?;
    Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
}

fn kind_floor_and_height(d: &ed::Data, kind: &str) -> (bool, f64) {
    let Some(k) = d.kind(kind) else {
        return (true, DEFAULT_HEIGHT);
    };
    let water: bool = k.anchors.iter().any(|a| matches!(a, ed::Anchor::WaterSurface | ed::Anchor::Underwater));
    let floor: bool = k.anchors.contains(&ed::Anchor::Floor) && !water;
    let h: f64 = k.body.map_or(DEFAULT_HEIGHT, |b| b.height.max(DEFAULT_HEIGHT));
    (floor, h)
}

pub fn from_placements(lib: &Library, path: &P) -> Res<Vec<Entry>> {
    let raw: String = fs::read_to_string(path)?;
    let j: Json = jp::parse_with(&raw, &FILE_LIMIT)?;
    let rows: &[Json] = j.as_arr().ok_or_else(|| ootrr_core::error::Error::Msg(format!("{} is not a JSON array", path.display())))?;
    let d: &ed::Data = ed::data()?;
    let mut out: Vec<Entry> = Vec::new();
    for r in rows {
        if r.get("source").and_then(Json::as_str) != Some("extra") {
            continue;
        }
        let Some(id) = r.get("id").and_then(Json::as_str) else {
            continue;
        };
        let Some(map) = r.get("map").and_then(Json::as_str) else {
            continue;
        };
        let Some(pos) = json_pos(r) else {
            continue;
        };
        let kind: &str = r.get("kind").and_then(Json::as_str).unwrap_or("");
        let age: &str = r.get("age").and_then(Json::as_str).unwrap_or("both");
        let (floor, height): (bool, f64) = kind_floor_and_height(d, kind);
        for v in variants_for(lib, map, age) {
            out.push(Entry {
                id: id.to_string(),
                source: "placement",
                map: v,
                pos,
                kind: kind.to_string(),
                floor,
                height,
            });
        }
    }
    Ok(out)
}

pub fn from_gates() -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for g in gates::all() {
        let m: [f32; 3] = gates::mid(g);
        out.push(Entry {
            id: format!("gate/{}/wall", g.id),
            source: "gate_wall",
            map: g.map.to_string(),
            pos: [f64::from(m[0]), f64::from(m[1]), f64::from(m[2])],
            kind: gates::BARRIER.to_string(),
            floor: true,
            height: DEFAULT_HEIGHT,
        });
        out.push(Entry {
            id: format!("gate/{}/guard/0", g.id),
            source: "gate_guard",
            map: g.map.to_string(),
            pos: [f64::from(g.spot[0]), f64::from(g.spot[1]), f64::from(g.spot[2])],
            kind: g.new_kind.to_string(),
            floor: true,
            height: DEFAULT_HEIGHT,
        });
        for (i, p) in g.more.iter().enumerate() {
            out.push(Entry {
                id: format!("gate/{}/guard/{}", g.id, i + 1),
                source: "gate_guard",
                map: g.map.to_string(),
                pos: [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])],
                kind: g.more_kind.to_string(),
                floor: true,
                height: DEFAULT_HEIGHT,
            });
        }
    }
    out
}

pub fn from_fireballs() -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for s in &fireballs::SPOTS {
        for map in s.maps {
            for (i, a) in s.anchors.iter().enumerate() {
                out.push(Entry {
                    id: format!("fireball/{}/anchor/{i}", s.name),
                    source: "fireball_anchor",
                    map: (*map).to_string(),
                    pos: [f64::from(a[0]), f64::from(a[1]), f64::from(a[2])],
                    kind: fireballs::ANCHOR.to_string(),
                    floor: true,
                    height: 1.0,
                });
            }
            if let Some(sl) = s.slug {
                out.push(Entry {
                    id: format!("fireball/{}/slug", s.name),
                    source: "fireball_slug",
                    map: (*map).to_string(),
                    pos: [f64::from(sl[0]), f64::from(sl[1]), f64::from(sl[2])],
                    kind: fireballs::SLUG.to_string(),
                    floor: true,
                    height: 1.0,
                });
            }
        }
    }
    out
}

pub fn verify(lib: &mut Library, entries: &[Entry]) -> Report {
    let mut by: BM<&str, Vec<&Entry>> = BM::new();
    for e in entries {
        by.entry(e.map.as_str()).or_default().push(e);
    }
    let mut checked: usize = 0;
    let mut maps_checked: usize = 0;
    let mut maps_not_checked: Vec<String> = Vec::new();
    let mut failures: Vec<Failure> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    for (map, list) in &by {
        let mut land: Land = match Land::of(lib, map) {
            Ok(l) => l,
            Err(e) => {
                notes.push(format!("{map}: collision could not be loaded: {e}"));
                maps_not_checked.push(format!("{map} ({} entries)", list.len()));
                continue;
            }
        };
        land.all(lib);
        if let Some(g) = land.solid.any_gap() {
            notes.push(format!("{map}: partial collision gap: {g}"));
        }
        maps_checked += 1;
        for e in list {
            checked += 1;
            if let Some(reason) = check_point(&land.solid, e.pos, e.floor, e.height) {
                failures.push(Failure { entry: (*e).clone(), reason });
            }
        }
    }
    let failed: usize = failures.len();
    Report { checked, failed, maps_checked, maps_not_checked, failures, notes }
}

pub fn cli(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    if o.placements.is_none() && !o.gates && !o.fireballs {
        return Err(No::from("verify-placements needs at least one of --placements <file>, --gates, or --fireballs".to_string()));
    }
    let mut entries: Vec<Entry> = Vec::new();
    if let Some(p) = &o.placements {
        entries.extend(from_placements(&s.lib, p)?);
    }
    if o.gates {
        entries.extend(from_gates());
    }
    if o.fireballs {
        entries.extend(from_fireballs());
    }
    if let Some(m) = &o.map {
        let want: String = s.map(m)?;
        entries.retain(|e| e.map == want);
    }
    let rep: Report = verify(&mut s.lib, &entries);
    let line: String = checked_line(&format!("{} of {} placements failed Phive collision check", rep.failed, rep.checked), rep.maps_checked, &rep.maps_not_checked);
    let rows: Vec<Json> = rep
        .failures
        .iter()
        .map(|f| {
            Json::obj()
                .with("id", f.entry.id.as_str().into())
                .with("source", f.entry.source.into())
                .with("map", f.entry.map.as_str().into())
                .with("pos", vec(f.entry.pos))
                .with("kind", f.entry.kind.as_str().into())
                .with("reason", f.reason.into())
        })
        .collect();
    let j: Json = Json::obj()
        .with("checked", Json::Int(rep.checked as i64))
        .with("failed", Json::Int(rep.failed as i64))
        .with("maps_checked", Json::Int(rep.maps_checked as i64))
        .with("maps_not_checked", Json::strs(rep.maps_not_checked.iter().map(String::as_str)))
        .with("line", line.as_str().into())
        .with("failures", Json::Arr(rows))
        .with("notes", Json::strs(rep.notes.iter().map(String::as_str)));
    said(j, rep.failed == 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::Files;

    fn lib() -> Option<Library> {
        let p: std::path::PathBuf = std::env::var(crate::opts::ENV).ok().map(std::path::PathBuf::from)?;
        Some(Library::open(Files::open(&p, None).unwrap(), Vec::new()).unwrap())
    }

    #[test]
    fn known_bad_old_fireball_spots_fail_no_floor() {
        let Some(mut l) = lib() else {
            return;
        };
        let bad: Vec<Entry> = vec![
            Entry {
                id: "old-fireball-1".to_string(),
                source: "fireball_anchor",
                map: "HyruleField_Child".to_string(),
                pos: [300.0, 160.8, -110.0],
                kind: fireballs::ANCHOR.to_string(),
                floor: true,
                height: 1.0,
            },
            Entry {
                id: "old-fireball-2".to_string(),
                source: "fireball_anchor",
                map: "HyruleField_Child".to_string(),
                pos: [310.0, 160.0, 200.0],
                kind: fireballs::ANCHOR.to_string(),
                floor: true,
                height: 1.0,
            },
        ];
        let rep: Report = verify(&mut l, &bad);
        assert_eq!(rep.checked, 2);
        assert_eq!(rep.failed, 2);
        assert!(rep.failures.iter().all(|f| f.reason == "no floor"), "{:?}", rep.failures);
    }

    #[test]
    fn current_fireball_spots_pass_phive_collision() {
        let Some(mut l) = lib() else {
            return;
        };
        let rep: Report = verify(&mut l, &from_fireballs());
        assert!(rep.checked > 0);
        assert_eq!(rep.failed, 0, "fireball failures: {:?}", rep.failures);
    }
}
