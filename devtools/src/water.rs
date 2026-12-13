use std::collections::BTreeMap as BM;
use std::sync::Arc;

use ootrr_core::error::Res;
use ootrr_core::json::Json;

use crate::body::Place;
use crate::check_actor::{model_file, read_dec};
use crate::cli::{Ask, No, Said, Shelf, said};
use crate::library::Library;
use crate::mat::{M3, V3, add, by, cross, euler, len, sub};
use crate::mesh::{self, Sheet, Tri};
use crate::opts::Opts;
use crate::target::vec;

pub const KIND: &str = "WaterPlane";
const EFFECT: &str = "EftLoc_";
pub const LAYER: &str = "water layer";
pub const NAME: &str = "name";
const LEVEL: f64 = 0.5;
const FLAT: f64 = 0.05;
const SLACK: f64 = 1e-9;
const SAMPLE_FLAT: f64 = 0.98;
const SAMPLE_STEP: f64 = 4.0;
const SAMPLE_CAP: usize = 160;
const SKIP_WATER: &str = "QuickSand";

pub const NOTES: [&str; 5] = [
    "water: the surfaces are the model meshes of the placed actors with a body on the game's Water collision layer, or whose name holds WaterPlane (EftLoc_ effect markers left out), at their placed height",
    "the game's Water layer also holds the Gerudo quicksand (Obj_Gerudo_QuickSand_*) and Lake Hylia's dried-up river bed: they are answered as water",
    "water that rises or falls (the Water Temple's levels, Lake Hylia before and after it, switched pools) is judged at the height every placed copy has: each copy counts",
    "a floor or ceiling between the place and the surface is not looked for: depth is the surface's height over the place",
    "under_water: a surface is above the place, or with none above, the highest surface below is given with its depth below 0",
];

pub fn is_water(actor: &str) -> bool {
    actor.contains(KIND) && !actor.starts_with(EFFECT)
}

pub struct Water {
    pub hash: u64,
    pub place: Place,
    pub model: String,
    pub sheet: Arc<Sheet>,
    pub tris: Vec<Tri>,
    pub lo: [f64; 2],
    pub hi: [f64; 2],
    pub by: &'static str,
}

#[derive(Default)]
pub struct Pool {
    pub map: String,
    pub rows: Vec<Water>,
    pub unread: BM<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub row: usize,
    pub surface: f64,
}

fn load(lib: &mut Library, actor: &str) -> Res<Result<(String, Arc<Sheet>), String>> {
    let path: String = match model_file(lib, actor, None)? {
        Ok(p) => p,
        Err(why) => return Ok(Err(why)),
    };
    let Some(b) = read_dec(lib, &path, None)? else {
        return Ok(Err(format!("no model file {path}")));
    };
    Ok(mesh::sheet(&b).map(|s| (path.clone(), Arc::new(s))).map_err(|e| format!("{path}: {e}")))
}

pub fn sheet_of(lib: &mut Library, actor: &str) -> Result<(String, Arc<Sheet>), String> {
    if let Some(s) = lib.actors.sheets.get(actor) {
        return s.clone();
    }
    let got: Result<(String, Arc<Sheet>), String> = load(lib, actor).unwrap_or_else(|e| Err(e.to_string()));
    lib.actors.sheets.insert(actor.to_string(), got.clone());
    got
}

pub fn flat(s: &Sheet) -> bool {
    s.hi[1] - s.lo[1] <= FLAT
}

pub fn world(p: &Place, s: &Sheet) -> Vec<Tri> {
    let turn: M3 = euler(p.rotate);
    let put = |v: V3| add(by(&turn, [v[0] * p.scale[0], v[1] * p.scale[1], v[2] * p.scale[2]]), p.at);
    s.tris
        .iter()
        .map(|t| t.map(put))
        .filter(|t| {
            let n: V3 = cross(sub(t[1], t[0]), sub(t[2], t[0]));
            let l: f64 = len(n);
            l > SLACK && n[1].abs() / l >= LEVEL
        })
        .collect()
}

fn water(hash: u64, place: &Place, model: String, sheet: Arc<Sheet>, by: &'static str) -> Water {
    let tris: Vec<Tri> = world(place, &sheet);
    let lo: [f64; 2] = [0, 2].map(|k| tris.iter().flatten().map(|p| p[k]).fold(f64::MAX, f64::min));
    let hi: [f64; 2] = [0, 2].map(|k| tris.iter().flatten().map(|p| p[k]).fold(f64::MIN, f64::max));
    Water { hash, place: place.clone(), model, sheet, tris, lo, hi, by }
}

fn found_by(lib: &mut Library, actor: &str) -> Result<Option<&'static str>, String> {
    match (lib.actors.water(&mut lib.fs, actor), is_water(actor)) {
        (Ok(true), _) => Ok(Some(LAYER)),
        (_, true) => Ok(Some(NAME)),
        (Ok(false), false) => Ok(None),
        (Err(why), false) => Err(format!("whether it holds water can't be told: {why}")),
    }
}

pub fn pool(lib: &mut Library, map: &str) -> Res<Pool> {
    let open: crate::library::Open = lib.map(map)?;
    let mut all: Vec<(&u64, &Place)> = open.places.iter().collect();
    all.sort_by_key(|p| *p.0);
    let mut out: Pool = Pool { map: map.to_string(), ..Pool::default() };
    for (hash, p) in all {
        let by: &'static str = match found_by(lib, &p.actor) {
            Ok(Some(by)) => by,
            Ok(None) => continue,
            Err(why) => {
                out.unread.entry(p.actor.clone()).or_insert(why);
                continue;
            }
        };
        match sheet_of(lib, &p.actor) {
            Ok((model, sheet)) => out.rows.push(water(*hash, p, model, sheet, by)),
            Err(why) => {
                out.unread.entry(p.actor.clone()).or_insert(why);
            }
        }
    }
    Ok(out)
}

pub fn height(t: &Tri, x: f64, z: f64) -> Option<f64> {
    let (a, b, c): (V3, V3, V3) = (t[0], t[1], t[2]);
    let d: f64 = (b[0] - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (b[2] - a[2]);
    if d.abs() < SLACK {
        return None;
    }
    let u: f64 = ((x - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (z - a[2])) / d;
    let v: f64 = ((b[0] - a[0]) * (z - a[2]) - (x - a[0]) * (b[2] - a[2])) / d;
    let e: f64 = 1e-7;
    if u < -e || v < -e || u + v > 1.0 + e {
        return None;
    }
    Some(a[1] + u * (b[1] - a[1]) + v * (c[1] - a[1]))
}

impl Pool {
    pub fn surfaces(&self, x: f64, z: f64) -> Vec<Hit> {
        let mut out: Vec<Hit> = Vec::new();
        for (row, w) in self.rows.iter().enumerate() {
            if x < w.lo[0] || x > w.hi[0] || z < w.lo[1] || z > w.hi[1] {
                continue;
            }
            if let Some(surface) = w.tris.iter().filter_map(|t| height(t, x, z)).reduce(f64::max) {
                out.push(Hit { row, surface });
            }
        }
        out
    }

    pub fn at(&self, p: V3) -> Option<(Hit, bool)> {
        let all: Vec<Hit> = self.surfaces(p[0], p[2]);
        let above: Option<Hit> = all.iter().copied().filter(|h| h.surface > p[1]).reduce(|a, b| if b.surface < a.surface { b } else { a });
        match above {
            Some(h) => Some((h, true)),
            None => all.into_iter().reduce(|a, b| if b.surface > a.surface { b } else { a }).map(|h| (h, false)),
        }
    }

    pub fn under_water(&self, p: V3) -> bool {
        self.at(p).is_some_and(|(_, u)| u)
    }

    pub fn surface_samples(&self) -> Vec<[f32; 3]> {
        let mut out: Vec<[f32; 3]> = Vec::new();
        for w in &self.rows {
            if w.place.actor.contains(SKIP_WATER) || w.tris.is_empty() {
                continue;
            }
            let flat_tris: Vec<&Tri> = w
                .tris
                .iter()
                .filter(|t| {
                    let n: V3 = cross(sub(t[1], t[0]), sub(t[2], t[0]));
                    let l: f64 = len(n);
                    l > SLACK && n[1].abs() / l >= SAMPLE_FLAT
                })
                .collect();
            if flat_tris.is_empty() {
                continue;
            }
            let span_x: f64 = (w.hi[0] - w.lo[0]).max(0.0);
            let span_z: f64 = (w.hi[1] - w.lo[1]).max(0.0);
            let step: f64 = SAMPLE_STEP.max(((span_x * span_z).max(1.0) / SAMPLE_CAP as f64).sqrt());
            let mut x: f64 = w.lo[0] + step * 0.5;
            while x <= w.hi[0] {
                let mut z: f64 = w.lo[1] + step * 0.5;
                while z <= w.hi[1] {
                    if let Some(y) = flat_tris.iter().filter_map(|t| height(t, x, z)).reduce(f64::max) {
                        out.push([x as f32, y as f32, z as f32]);
                    }
                    z += step;
                }
                x += step;
            }
        }
        if out.len() > SAMPLE_CAP {
            let n: usize = out.len();
            out = (0..SAMPLE_CAP).map(|i| out[i * n / SAMPLE_CAP]).collect();
        }
        out
    }

    pub fn answer(&self, p: V3) -> Json {
        let r3 = |x: f64| (x * 1000.0).round() / 1000.0 + 0.0;
        let j: Json = Json::obj().with("map", self.map.as_str().into()).with("at", vec(p));
        match self.at(p) {
            None => j.with("under_water", false.into()).with("surface_y", Json::Null).with("depth", Json::Null).with("actor", Json::Null),
            Some((h, under)) => {
                let w: &Water = &self.rows[h.row];
                let actor: Json = Json::obj().with("hash", w.hash.to_string().into()).with("name", w.place.actor.as_str().into()).with("model", w.model.as_str().into()).with("at", vec(w.place.at));
                j.with("under_water", under.into()).with("surface_y", Json::Num(r3(h.surface))).with("depth", Json::Num(r3(h.surface - p[1]))).with("actor", actor)
            }
        }
    }

    pub fn list(&self) -> Json {
        self.list_mode(false)
    }

    pub fn list_mode(&self, with_mesh: bool) -> Json {
        let rows: Vec<Json> = self
            .rows
            .iter()
            .map(|w| {
                let (lo, hi): (Json, Json) = if w.tris.is_empty() {
                    (Json::Null, Json::Null)
                } else {
                    let ys: (f64, f64) = w.tris.iter().flatten().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p[1]), a.1.max(p[1])));
                    (vec([w.lo[0], ys.0, w.lo[1]]), vec([w.hi[0], ys.1, w.hi[1]]))
                };
                Json::obj()
                    .with("hash", w.hash.to_string().into())
                    .with("actor", w.place.actor.as_str().into())
                    .with("model", w.model.as_str().into())
                    .with("by", w.by.into())
                    .with("at", vec(w.place.at))
                    .with("rotate", vec(w.place.rotate))
                    .with("scale", vec(w.place.scale))
                    .with("flat", flat(&w.sheet).into())
                    .with("triangles", Json::Int(w.tris.len() as i64))
                    .with("lo", lo)
                    .with("hi", hi)
            })
            .collect();
        let unread: Vec<Json> = self.unread.iter().map(|(a, why)| Json::obj().with("actor", a.as_str().into()).with("why", why.as_str().into())).collect();
        let mut out: Json = Json::obj().with("map", self.map.as_str().into()).with("waters", Json::Arr(rows)).with("unread", Json::Arr(unread));
        if with_mesh {
            let mut tris: Vec<Json> = Vec::new();
            for w in &self.rows {
                for t in &w.tris {
                    for pt in t {
                        for &c in pt {
                            tris.push(Json::Num((c * 1000.0).round() / 1000.0));
                        }
                    }
                }
            }
            out = out.with("tris", Json::Arr(tris));
        }
        out
    }

    fn unread_json(&self) -> Json {
        Json::Arr(self.unread.iter().map(|(a, why)| Json::obj().with("map", self.map.as_str().into()).with("actor", a.as_str().into()).with("why", why.as_str().into())).collect())
    }
}

pub fn map_list(lib: &mut Library, map: &str, with_mesh: bool) -> Res<Json> {
    let pool: Pool = pool(lib, map)?;
    Ok(pool.list_mode(with_mesh).with("notes", Json::strs(NOTES)))
}

pub fn one(lib: &mut Library, map: &str, p: V3) -> Res<Json> {
    let pool: Pool = pool(lib, map)?;
    let mut j: Json = pool.answer(p);
    j.put("unread", pool.unread_json());
    j.put("notes", Json::strs(NOTES));
    Ok(j)
}

pub fn many(lib: &mut Library, list: &[(String, V3)]) -> Res<Json> {
    let mut by_map: BM<&str, Vec<usize>> = BM::new();
    for (i, (m, _)) in list.iter().enumerate() {
        by_map.entry(m.as_str()).or_default().push(i);
    }
    let mut answers: Vec<Json> = vec![Json::Null; list.len()];
    let mut unread: Vec<Json> = Vec::new();
    for (m, rows) in by_map {
        let pool: Pool = pool(lib, m)?;
        for i in rows {
            answers[i] = pool.answer(list[i].1);
        }
        if let Json::Arr(u) = pool.unread_json() {
            unread.extend(u);
        }
    }
    let under: usize = answers.iter().filter(|a| a.get("under_water").and_then(Json::as_bool) == Some(true)).count();
    let sums: Json = Json::obj().with("points", Json::Int(answers.len() as i64)).with("under_water", Json::Int(under as i64));
    Ok(Json::obj().with("sums", sums).with("answers", Json::Arr(answers)).with("unread", Json::Arr(unread)).with("notes", Json::strs(NOTES)))
}

pub fn parse(j: &Json) -> Result<Vec<(String, V3)>, String> {
    let list: &[Json] = j.get("points").and_then(Json::as_arr).ok_or("the body must hold points: a list of {map, x, y, z}")?;
    if list.is_empty() || list.len() > crate::opts::MOST {
        return Err(format!("points must hold 1 to {} points, not {}", crate::opts::MOST, list.len()));
    }
    let mut out: Vec<(String, V3)> = Vec::new();
    for (i, e) in list.iter().enumerate() {
        let n: usize = i + 1;
        let map: &str = e.get("map").and_then(Json::as_str).ok_or_else(|| format!("point {n} has no map"))?;
        let mut at: V3 = [0.0; 3];
        for (k, key) in ["x", "y", "z"].iter().enumerate() {
            at[k] = e.get(key).and_then(Json::as_f64).filter(|x| x.is_finite()).ok_or_else(|| format!("point {n} has no number {key}"))?;
        }
        out.push((map.to_string(), at));
    }
    Ok(out)
}

pub fn cli(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    if o.file.is_some() {
        let list: Vec<(String, V3)> = crate::spots::points(s, o)?;
        let j: Json = many(&mut s.lib, &list)?;
        let under: bool = j.get("sums").and_then(|x| x.get("under_water")).and_then(Json::as_i64).is_some_and(|n| n > 0);
        return said(j, under);
    }
    let map: String = s.map(&o.words[0])?;
    match o.words.len() {
        1 => {
            let pool: Pool = pool(&mut s.lib, &map)?;
            let found: bool = !pool.rows.is_empty();
            said(pool.list().with("notes", Json::strs(NOTES)), found)
        }
        4 => {
            let j: Json = one(&mut s.lib, &map, o.at()?)?;
            let under: bool = j.get("under_water").and_then(Json::as_bool) == Some(true);
            said(j, under)
        }
        _ => Err(No::from("usage: water <map> [<x> <y> <z>]".to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tri(y: [f64; 3]) -> Tri {
        [[0.0, y[0], 0.0], [10.0, y[1], 0.0], [0.0, y[2], 10.0]]
    }

    fn put(at: V3, rotate: V3, scale: V3) -> Place {
        Place { actor: "Obj_WaterPlane_A_01".into(), at, rotate, scale }
    }

    fn pool_of(rows: Vec<(Place, Sheet)>) -> Pool {
        let rows: Vec<Water> = rows.into_iter().enumerate().map(|(i, (p, s))| water(i as u64, &p, "M".into(), Arc::new(s), NAME)).collect();
        Pool { map: "M".into(), rows, unread: BM::new() }
    }

    fn sq(y: f64) -> Sheet {
        let t: Vec<Tri> = vec![[[-1.0, y, -1.0], [1.0, y, -1.0], [1.0, y, 1.0]], [[-1.0, y, -1.0], [1.0, y, 1.0], [-1.0, y, 1.0]]];
        Sheet { tris: t, lo: [-1.0, y, -1.0], hi: [1.0, y, 1.0] }
    }

    #[test]
    fn a_triangle_s_height_is_read_inside_it_and_nowhere_else() {
        let t: Tri = tri([0.0, 10.0, 20.0]);
        assert_eq!(height(&t, 0.0, 0.0), Some(0.0));
        assert!((height(&t, 5.0, 0.0).unwrap() - 5.0).abs() < 1e-9);
        assert!((height(&t, 2.0, 3.0).unwrap() - 8.0).abs() < 1e-9);
        assert_eq!(height(&t, 6.0, 6.0), None);
        assert_eq!(height(&t, -0.1, 1.0), None);
        assert_eq!(height(&[[0.0; 3], [0.0, 5.0, 0.0], [1.0, 0.0, 0.0]], 0.5, 0.0), None);
    }

    #[test]
    fn a_placed_sheet_is_scaled_turned_and_moved_and_its_walls_left_out() {
        let mut s: Sheet = sq(0.0);
        s.tris.push([[1.0, 0.0, -1.0], [1.0, -5.0, -1.0], [1.0, 0.0, 1.0]]);
        let w: Vec<Tri> = world(&put([100.0, 7.0, -50.0], [0.0, std::f64::consts::FRAC_PI_2, 0.0], [10.0, 1.0, 2.0]), &s);
        assert_eq!(w.len(), 2);
        let xs: Vec<f64> = w.iter().flatten().map(|p| p[0]).collect();
        let zs: Vec<f64> = w.iter().flatten().map(|p| p[2]).collect();
        let span = |v: &[f64]| v.iter().copied().fold(f64::MIN, f64::max) - v.iter().copied().fold(f64::MAX, f64::min);
        assert!((span(&xs) - 4.0).abs() < 1e-9 && (span(&zs) - 20.0).abs() < 1e-9, "{w:?}");
        assert!(w.iter().flatten().all(|p| (p[1] - 7.0).abs() < 1e-9));
    }

    #[test]
    fn a_place_under_two_surfaces_is_under_the_nearer_and_one_over_them_is_over_the_highest() {
        let p: Pool = pool_of(vec![(put([0.0, 10.0, 0.0], [0.0; 3], [5.0, 1.0, 5.0]), sq(0.0)), (put([0.0, 20.0, 0.0], [0.0; 3], [5.0, 1.0, 5.0]), sq(0.0)), (put([100.0, 0.0, 0.0], [0.0; 3], [1.0; 3]), sq(0.0))]);
        let got = |q: V3| p.at(q).map(|(h, u)| (h.row, h.surface, u));
        assert_eq!(got([1.0, 5.0, 1.0]), Some((0, 10.0, true)));
        assert_eq!(got([1.0, 15.0, 1.0]), Some((1, 20.0, true)));
        assert_eq!(got([1.0, 25.0, 1.0]), Some((1, 20.0, false)));
        assert_eq!(got([1.0, 10.0, 1.0]), Some((1, 20.0, true)));
        assert_eq!(got([6.0, 5.0, 1.0]), None);
        assert_eq!(got([100.5, -3.0, 0.5]), Some((2, 0.0, true)));
        let a: Json = p.answer([1.0, 7.5, 1.0]);
        assert_eq!((a.get("under_water").and_then(Json::as_bool), a.get("depth").and_then(Json::as_f64), a.get("surface_y").and_then(Json::as_f64)), (Some(true), Some(2.5), Some(10.0)), "{a}");
        let dry: Json = p.answer([50.0, 0.0, 0.0]);
        assert!(dry.get("under_water").and_then(Json::as_bool) == Some(false) && dry.get("actor") == Some(&Json::Null) && dry.get("depth") == Some(&Json::Null), "{dry}");
    }

    #[test]
    fn only_water_planes_count_as_water_and_effect_markers_do_not() {
        for (a, yes) in [("Obj_WaterPlane_A_01", true), ("Land_ZoraRiver_WaterPlaneFlowing_A_01", true), ("Obj_LakeHrl_WaterPlane_A_05", true), ("EftLoc_Kakariko_WaterPlane_A_05", false), ("Obj_Pot_A", false)] {
            assert_eq!(is_water(a), yes, "{a}");
        }
    }

    #[test]
    fn a_body_of_points_is_read_and_what_is_wrong_named() {
        let ok: Json = ootrr_core::json::parse(r#"{"points": [{"map": "A", "x": 1, "y": 2, "z": -3.5}]}"#).unwrap();
        assert_eq!(parse(&ok).unwrap(), vec![("A".to_string(), [1.0, 2.0, -3.5])]);
        for (t, why) in [(r#"{}"#, "must hold points"), (r#"{"points": []}"#, "1 to 500"), (r#"{"points": [{"x": 1}]}"#, "point 1 has no map"), (r#"{"points": [{"map": "A", "x": 1, "y": "a", "z": 1}]}"#, "no number y")] {
            let j: Json = ootrr_core::json::parse(t).unwrap();
            assert!(parse(&j).unwrap_err().contains(why), "{t}");
        }
    }

    #[test]
    fn list_with_mesh_emits_flat_triangle_coords() {
        let p: Pool = pool_of(vec![(put([0.0, 10.0, 0.0], [0.0; 3], [2.0, 1.0, 2.0]), sq(0.0))]);
        let plain: Json = p.list_mode(false);
        assert!(plain.get("tris").is_none());
        assert_eq!(plain.get("waters").and_then(Json::as_arr).map(<[_]>::len), Some(1));
        let meshed: Json = p.list_mode(true);
        assert_eq!(meshed.get("tris").and_then(Json::as_arr).map(<[_]>::len), Some(18));
    }

    fn lib() -> Option<Library> {
        let root: String = std::env::var("OOTRR_ROMFS").ok().filter(|r| !r.is_empty())?;
        Library::open(crate::files::Files::folder(std::path::Path::new(&root)).ok()?, Vec::new()).ok()
    }

    fn ask(lib: &mut Library, map: &str, p: V3) -> (bool, f64, String) {
        let pool: Pool = pool(lib, map).unwrap();
        let j: Json = pool.answer(p);
        println!("{map} {p:?}: {j}");
        let name: String = j.get("actor").and_then(|a| a.get("name")).and_then(Json::as_str).unwrap_or("").to_string();
        (j.get("under_water").and_then(Json::as_bool).unwrap(), j.get("depth").and_then(Json::as_f64).unwrap_or(f64::NAN), name)
    }

    #[test]
    fn an_octorok_of_zoras_river_swims_under_the_river_s_surface() {
        let Some(mut lib): Option<Library> = lib() else {
            return;
        };
        for (map, at) in [("ZoraRiver_Child", [46.75, 104.624, -15.0]), ("ZoraRiver_Child", [-40.75, 96.489, 0.0])] {
            let (under, depth, name): (bool, f64, String) = ask(&mut lib, map, at);
            assert!(under && (0.0..3.0).contains(&depth) && name.starts_with("Land_RiverRail_ZoraRiver"), "{map} {at:?}: {depth} {name}");
        }
    }

    #[test]
    fn the_lake_hylia_bottle_lies_deep_under_the_lake_and_its_octoroks_under_its_surface() {
        let Some(mut lib): Option<Library> = lib() else {
            return;
        };
        let (under, depth, name): (bool, f64, String) = ask(&mut lib, "HyruleField_Child", [-151.622, 124.968, 461.039]);
        assert!(under && (3.0..20.0).contains(&depth) && name.starts_with("Obj_LakeHrl_WaterPlane"), "{depth} {name}");
        for at in [[-206.182, 129.0, 482.663], [-306.213, 129.42, 485.98], [-206.999, 129.0, 419.673]] {
            let (under, depth, name): (bool, f64, String) = ask(&mut lib, "HyruleField_Child", at);
            assert!(under && (0.0..5.0).contains(&depth), "{at:?}: {depth} {name}");
        }
    }

    #[test]
    fn dry_hyrule_field_ground_is_not_under_water() {
        let Some(mut lib): Option<Library> = lib() else {
            return;
        };
        for at in [[0.0, 140.0, 0.0], [-60.0, 135.0, 250.0], [100.0, 140.0, 300.0]] {
            let (under, _, name): (bool, f64, String) = ask(&mut lib, "HyruleField_Child", at);
            assert!(!under, "{at:?}: {name}");
        }
    }

    #[test]
    fn every_water_actor_of_every_map_is_read_or_named_with_why() {
        let Some(mut lib): Option<Library> = lib() else {
            return;
        };
        let maps: Vec<String> = lib.defs.iter().map(|d| d.base.clone()).collect();
        let mut kinds: BM<String, (String, usize, bool, f64, usize, &'static str)> = BM::new();
        let mut unread: BM<String, String> = BM::new();
        let (mut placed, mut read): (usize, usize) = (0, 0);
        for m in &maps {
            let Ok(p) = pool(&mut lib, m) else {
                continue;
            };
            placed += p.rows.len() + p.unread.len();
            read += p.rows.len();
            for w in &p.rows {
                let e: &mut (String, usize, bool, f64, usize, &'static str) = kinds.entry(w.place.actor.clone()).or_insert((w.model.clone(), w.sheet.tris.len(), flat(&w.sheet), w.sheet.hi[1] - w.sheet.lo[1], 0, w.by));
                e.4 += 1;
            }
            unread.extend(p.unread.clone());
        }
        for (k, (m, t, f, dy, n, by)) in &kinds {
            println!("kind {k}: by {by}, model {m}, {t} triangles, flat {f}, y spread {dy:.3}, placed {n}");
        }
        for (k, why) in &unread {
            println!("unread {k}: {why}");
        }
        let not_flat: usize = kinds.values().filter(|v| !v.2).count();
        let by_name: usize = kinds.values().filter(|v| v.5 == NAME).count();
        println!("{placed} water actors placed, {read} read; {} kinds read ({by_name} by name only), {not_flat} of them not flat; {} kinds unread", kinds.len(), unread.len());
        assert!(read > 300 && kinds.len() > 60, "{read} {}", kinds.len());
    }
}
