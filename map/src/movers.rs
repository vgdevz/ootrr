use std::collections::BTreeMap as BM;
use std::fs;

use ootrr_core::difficulty::moving_ground::{self as mg, Bx, Movers};
use ootrr_core::error::{Error, Res};
use ootrr_core::json::{self as jp, Json, Limits as Lim};

use crate::body::{CLIMB, HIDDEN, MOVES, Places, UNKNOWN, YES};
use crate::cli::{Ask, No, Said, Shelf, said};
use crate::land::Land;
use crate::library::Library;
use crate::opts::Opts;
use crate::shape::Tri;
use crate::solid::Solid;

const UP: f64 = 0.05;
const HORDE: &str = "extra/horde/";
const FILE_LIMIT: Lim = Lim { depth: 64, bytes: 256 << 20 };

pub fn moves(flags: u16) -> bool {
    let s: u16 = flags & (YES | UNKNOWN);
    s != 0 && s != UNKNOWN && flags & (HIDDEN | CLIMB) == 0 && flags & MOVES != 0
}

pub fn of_solid(s: &Solid, places: &Places) -> Movers {
    let mut m: Movers = Movers::default();
    let mut boxes: BM<u64, Bx> = BM::new();
    for i in 0..s.len() {
        let (t, n, f): ([[f64; 3]; 3], [f64; 3], u16) = s.tri(i);
        if !moves(f) {
            continue;
        }
        let t32: Tri = t.map(|v| v.map(|x| x as f32));
        if n[1] > UP {
            m.floors.push(t32);
        }
        let of: u64 = s.owner(i);
        if of == 0 {
            continue;
        }
        let b: &mut Bx = boxes.entry(of).or_insert(Bx { lo: t32[0], hi: t32[0] });
        for v in t32 {
            b.take(v);
        }
    }
    m.owners = boxes.keys().map(|h| (*h, places.get(h).map(|p| p.actor.clone()).unwrap_or_default())).collect();
    m.boxes = boxes.into_values().collect();
    m
}

pub fn of_map(lib: &mut Library, variant: &str) -> Res<(Movers, Vec<String>)> {
    let mut land: Land = Land::of(lib, variant)?;
    land.all(lib);
    if let Some(g) = land.solid.any_gap() {
        return Err(Error::Msg(format!("{g} ({})", land.notes.join(". "))));
    }
    Ok((of_solid(&land.solid, &land.open.places), land.notes.clone()))
}

pub fn near(lib: &mut Library, variant: &str, x: f64, z: f64) -> Res<Result<Movers, &'static str>> {
    let mut land: Land = Land::of(lib, variant)?;
    land.near(lib, x, z);
    if let Some(g) = land.solid.gap(x, z, 0.0) {
        return Ok(Err(g));
    }
    Ok(Ok(of_solid(&land.solid, &land.open.places)))
}

pub const NOT_CHECKED: &str = "Moving surfaces are not checked on this map, because its collision can't be read";

pub fn floor_y(at: [f32; 3], spot: Option<&Json>) -> f32 {
    at[1] - spot.and_then(|s| s.get("floor_drop")).and_then(Json::as_f64).unwrap_or(0.0) as f32
}

pub fn warn(lib: &mut Library, variant: &str, at: [f64; 3], spot: &Json) -> Res<Option<String>> {
    let m: Movers = match near(lib, variant, at[0], at[2])? {
        Ok(m) => m,
        Err(g) => return Ok(Some(format!("{NOT_CHECKED} ({g}).")))
    };
    let p: [f32; 3] = at.map(|v| v as f32);
    Ok(mg::moving_surface(&m, p, floor_y(p, Some(spot))).map(|w| format!("Warning: {w}, so the generator would not put an enemy here. A hand-placed one stays.")))
}

fn pos(r: &Json) -> Option<[f32; 3]> {
    let a: &[Json] = r.get("pos").and_then(Json::as_arr).filter(|a| a.len() == 3)?;
    Some([a[0].as_f64()? as f32, a[1].as_f64()? as f32, a[2].as_f64()? as f32])
}

fn variant(r: &Json) -> Option<&str> {
    r.get("id").and_then(Json::as_str)?.strip_prefix(HORDE)?.rsplit_once('/').map(|x| x.0)
}

pub fn count(lib: &mut Library, rows: &[Json]) -> Json {
    let mut by: BM<&str, Vec<&Json>> = BM::new();
    for r in rows.iter().filter(|r| r.get("origin").and_then(Json::as_str) == Some("generated")) {
        by.entry(variant(r).unwrap_or("")).or_default().push(r);
    }
    let mut out: Vec<Json> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let (mut all, mut bad): (usize, usize) = (0, 0);
    let mut checked: Vec<&str> = Vec::new();
    let mut unchecked: Vec<String> = Vec::new();
    for (v, rs) in &by {
        all += rs.len();
        if v.is_empty() {
            notes.push(format!("{} generated rows have no {HORDE}<map>/ id, so their map variant is not known and they were not checked", rs.len()));
            unchecked.push("(no map in the id)".to_string());
            continue;
        }
        let (m, lost): (Movers, Vec<String>) = match of_map(lib, v) {
            Ok(x) => x,
            Err(e) => {
                notes.push(format!("{v}: not checked, its collision can't be read: {e}"));
                unchecked.push(format!("{v} ({} rows)", rs.len()));
                continue;
            }
        };
        checked.push(v);
        notes.extend(lost.into_iter().map(|n| format!("{v}: {n}")));
        let (mut floor, mut inside): (usize, usize) = (0, 0);
        for r in rs {
            let Some(p) = pos(r) else {
                notes.push(format!("{v}: a row has no pos, so it was not checked"));
                continue;
            };
            match mg::moving_surface(&m, p, floor_y(p, r.get("spot"))) {
                Some(mg::ON_FLOOR) => floor += 1,
                Some(_) => inside += 1,
                None => {}
            }
        }
        bad += floor + inside;
        if floor + inside > 0 {
            let age: &str = match crate::library::age(v) {
                "" => "both",
                a => a,
            };
            out.push(Json::obj().with("map", (*v).into()).with("age", age.into()).with("generated", Json::Int(rs.len() as i64)).with("breaking", Json::Int((floor + inside) as i64)).with("on_moving_floor", Json::Int(floor as i64)).with("inside_moving_box", Json::Int(inside as i64)));
        }
    }
    let line: String = checked_line(&format!("{bad} of {all} generated rows break the moving-surface rule"), checked.len(), &unchecked);
    Json::obj()
        .with("generated", Json::Int(all as i64))
        .with("breaking", Json::Int(bad as i64))
        .with("maps_checked", Json::Int(checked.len() as i64))
        .with("maps_not_checked", Json::strs(unchecked.iter().map(String::as_str)))
        .with("line", line.as_str().into())
        .with("maps", Json::Arr(out))
        .with("notes", Json::strs(notes.iter().map(String::as_str)))
}

pub fn checked_line(what: &str, n: usize, unchecked: &[String]) -> String {
    let maps: &str = if n == 1 { "map" } else { "maps" };
    if unchecked.is_empty() {
        format!("{what} on the {n} {maps} checked")
    } else {
        format!("{what} on the {n} {maps} checked. Not checked, the collision can't be read: {}", unchecked.join(", "))
    }
}

pub fn cli(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    if let Some(f) = &o.placements {
        let text: String = fs::read_to_string(f).map_err(|e| No::from(format!("{} can't be read: {e}", f.display())))?;
        let doc: Json = jp::parse_with(&text, &FILE_LIMIT)?;
        let rows: &[Json] = doc.as_arr().or_else(|| doc.get("placements").and_then(Json::as_arr)).ok_or_else(|| No::from("the file is no list of placements".to_string()))?;
        return said(count(&mut s.lib, rows), true);
    }
    let maps: Vec<String> = match o.words.first() {
        Some(w) => vec![s.map(w)?],
        None => s.lib.defs.iter().map(|d| d.base.clone()).collect(),
    };
    let mut all: Json = Json::obj();
    let mut notes: Vec<String> = Vec::new();
    let mut unchecked: Vec<String> = Vec::new();
    for m in &maps {
        match of_map(&mut s.lib, m) {
            Ok((mv, lost)) => {
                all.put(m, mv.to_json());
                notes.extend(lost.into_iter().map(|n| format!("{m}: {n}")));
            }
            Err(e) => {
                notes.push(format!("{m}: left out, its collision can't be read: {e}"));
                unchecked.push(m.clone());
            }
        }
    }
    let line: String = checked_line("moving floors and boxes written", maps.len() - unchecked.len(), &unchecked);
    said(Json::obj().with("grow", Json::Num(mg::GROW as f64)).with("line", line.as_str().into()).with("maps", all).with("notes", Json::strs(notes.iter().map(String::as_str))), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tri(y: f32, x: f32) -> Tri {
        [[x, y, 0.0], [x, y, 4.0], [x + 4.0, y, 0.0]]
    }

    #[test]
    fn moving_surface_the_class_is_the_viewer_s_moves_or_switches() {
        assert!(moves(YES | MOVES));
        for f in [MOVES, UNKNOWN | MOVES, YES | MOVES | HIDDEN, YES | MOVES | CLIMB, YES] {
            assert!(!moves(f), "{f}");
        }
    }

    #[test]
    fn moving_surface_floors_and_boxes_come_from_moving_collision_only() {
        let mut s: Solid = Solid::default();
        s.put(tri(5.0, 0.0), YES | MOVES, 7);
        s.put([[0.0, 5.0, 0.0], [0.0, 9.0, 0.0], [0.0, 5.0, 4.0]], YES | MOVES, 7);
        s.put(tri(0.0, 20.0), YES, 8);
        s.put(tri(3.0, 40.0), YES | MOVES | HIDDEN, 9);
        let mut places: Places = Places::new();
        places.insert(7, crate::body::Place { actor: "Obj_Lift".to_string(), at: [0.0; 3], rotate: [0.0; 3], scale: [1.0; 3] });
        let m: Movers = of_solid(&s, &places);
        assert_eq!(m.floors.len(), 1);
        assert_eq!(m.boxes, vec![Bx { lo: [0.0, 5.0, 0.0], hi: [4.0, 9.0, 4.0] }]);
        assert_eq!(m.owners, vec![(7, "Obj_Lift".to_string())], "each box names the actor whose collision it is");
        assert_eq!(checked_line("2 of 9 rows break the rule", 33, &["FireTemple (146 rows)".to_string()]), "2 of 9 rows break the rule on the 33 maps checked. Not checked, the collision can't be read: FireTemple (146 rows)");
        assert_eq!(checked_line("x", 1, &[]), "x on the 1 map checked");
        assert_eq!(mg::moving_surface(&m, [1.0, 5.0, 1.0], 5.0), Some(mg::ON_FLOOR));
        assert_eq!(mg::moving_surface(&m, [21.0, 0.0, 1.0], 0.0), None);
        assert_eq!(mg::moving_surface(&m, [41.0, 3.0, 1.0], 3.0), None);
    }

    #[test]
    fn moving_surface_a_generated_row_names_its_map_and_floor() {
        let r: Json = jp::parse(r#"{"id":"extra/horde/ZoraFountain_Adult/0012","pos":[1,7,2],"spot":{"floor_drop":3}}"#).unwrap();
        assert_eq!(variant(&r), Some("ZoraFountain_Adult"));
        assert_eq!(pos(&r), Some([1.0, 7.0, 2.0]));
        assert_eq!(floor_y([1.0, 7.0, 2.0], r.get("spot")), 4.0);
        assert_eq!(variant(&jp::parse(r#"{"id":"extra/hand/abc"}"#).unwrap()), None);
    }
}
