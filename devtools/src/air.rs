use std::collections::{BTreeMap as BM, HashSet as Set};

use ootrr_core::byml::Node;
use ootrr_core::error::{Error, Res};
use ootrr_core::sarc::{self, Entry};

use crate::actors::{Actors, pack_of, preset_wall, says_air_wall, stops_link, text, uses_shape};
use crate::body::{Ground, HIDDEN, MOVES, Place, Places, YES};
use crate::files::Files;
use crate::maps::num;
use crate::mat::{M3, V3, add, by, cross, dot, euler, sub};
use crate::shape::Tri;

const PLAIN: [&str; 5] = ["Box", "Sphere", "Capsule", "Cylinder", "Polytope"];
const MOST: f64 = 100_000.0;
const FACES: [[usize; 4]; 6] = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];

pub const OTHER_BODIES: &str = "bodies a pack makes that the collision file lacks, other than the air walls boxed from their packs (a body on the object layer, one that follows a bone or comes from a mesh with no box): not read";

pub type Span = [V3; 2];

pub struct Wall {
    pub hash: u64,
    pub actor: String,
    pub tris: Vec<Tri>,
}

#[derive(Default)]
pub struct Walls {
    pub rows: Vec<Wall>,
    pub unread: BM<String, String>,
}

fn v3(n: Option<&Node>, other: f64) -> V3 {
    match n {
        Some(Node::Map(m)) => ["X", "Y", "Z"].map(|k| m.iter().find(|e| e.0 == k).and_then(|e| num(&e.1)).unwrap_or(other)),
        Some(Node::Arr(a)) if a.len() == 3 => [0, 1, 2].map(|i| num(&a[i]).unwrap_or(other)),
        Some(n) => num(n).map_or([other; 3], |v| [v; 3]),
        None => [other; 3],
    }
}

fn spread(lo: V3, hi: V3) -> Vec<V3> {
    (0..8).map(|i| [if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }]).collect()
}

fn auto(n: Option<&Node>) -> Vec<V3> {
    match n {
        Some(a) if a.get("Min").is_some() && a.get("Max").is_some() => spread(v3(a.get("Min"), 0.0), v3(a.get("Max"), 0.0)),
        _ => Vec::new(),
    }
}

fn own(kind: &str, s: &Node) -> Res<Vec<V3>> {
    let missing = |k: &str| Error::Msg(format!("a {kind} shape without {k}"));
    if kind == "Box" {
        let mid: V3 = v3(s.get("Center"), 0.0);
        let half: V3 = v3(Some(s.get("HalfExtents").ok_or_else(|| missing("HalfExtents"))?), 0.0).map(f64::abs);
        let round: f64 = s.get("ConvexRadius").and_then(num).unwrap_or(0.0).abs();
        return Ok(spread([0, 1, 2].map(|i| mid[i] - half[i] - round), [0, 1, 2].map(|i| mid[i] + half[i] + round)));
    }
    if kind == "Polytope" {
        let v: Vec<V3> = s.get("Vertices").and_then(Node::as_arr).ok_or_else(|| missing("Vertices"))?.iter().map(|p| v3(Some(p), 0.0)).collect();
        if v.is_empty() {
            return Err(Error::Msg("a polytope with no vertex".into()));
        }
        return Ok(v);
    }
    let r: f64 = s.get("Radius").and_then(num).ok_or_else(|| missing("Radius"))?.abs();
    let ends: Vec<V3> = if kind == "Sphere" { vec![v3(s.get("Center"), 0.0)] } else { vec![v3(s.get("CenterA"), 0.0), v3(s.get("CenterB"), 0.0)] };
    let mut wide: V3 = [r; 3];
    if kind == "Cylinder" {
        let axis: V3 = sub(ends[1], ends[0]);
        let long: f64 = dot(axis, axis).sqrt();
        if long > 1e-6 {
            wide = axis.map(|a| r * (1.0 - (a / long).powi(2)).clamp(0.0, 1.0).sqrt());
        }
    }
    Ok(ends.iter().flat_map(|p| spread([0, 1, 2].map(|i| p[i] - wide[i]), [0, 1, 2].map(|i| p[i] + wide[i]))).collect())
}

fn corners(param: &Node) -> Res<Vec<V3>> {
    if let Some(b) = param.get("TrackingBoneName").and_then(Node::as_str).filter(|b| !b.is_empty()) {
        return Err(Error::Msg(format!("its shape follows the bone {b}")));
    }
    let on = |k: &str| param.get(k).is_some_and(|v| !matches!(v, Node::Bool(false)));
    if on("InstancingCompound") || on("UseInstancingCompound") {
        return Err(Error::Msg("its shape is an instancing compound".into()));
    }
    let mut out: Vec<V3> = auto(param.get("AutoCalc"));
    let whole: bool = !out.is_empty();
    let mut count: usize = 0;
    let Node::Map(entries) = param else {
        return Err(Error::Msg("a shape file is not a table".into()));
    };
    for (kind, v) in entries {
        let Some(list) = v.as_arr().filter(|l| kind != "AutoCalc" && !l.is_empty()) else {
            continue;
        };
        count += list.len();
        if !PLAIN.contains(&kind.as_str()) {
            if !whole {
                return Err(Error::Msg(format!("a {kind} shape and no AutoCalc box")));
            }
            continue;
        }
        for s in list {
            out.extend(auto(s.get("AutoCalc")));
            let p: Vec<V3> = match own(kind, s) {
                Ok(p) => p,
                Err(_) if whole => continue,
                Err(e) => return Err(e),
            };
            let shift: V3 = v3(s.get("OffsetTranslation"), 0.0);
            if v3(s.get("OffsetRotation"), 0.0).iter().any(|a| *a != 0.0) {
                let mid: V3 = if s.get("Center").is_some() { v3(s.get("Center"), 0.0) } else { [0, 1, 2].map(|i| (p.iter().map(|q| q[i]).fold(f64::MAX, f64::min) + p.iter().map(|q| q[i]).fold(f64::MIN, f64::max)) / 2.0) };
                let far: f64 = p.iter().map(|q| dot(sub(*q, mid), sub(*q, mid)).sqrt()).fold(0.0, f64::max);
                let r: f64 = dot(shift, shift).sqrt() + dot(mid, mid).sqrt() + far;
                out.extend(spread([-r; 3], [r; 3]));
            } else {
                out.extend(p.into_iter().map(|q| add(q, shift)));
            }
        }
    }
    if count == 0 {
        return Err(Error::Msg("a shape file with no shape".into()));
    }
    if out.iter().flatten().any(|v| !v.is_finite() || v.abs() > MOST) {
        return Err(Error::Msg("a shape has a number that is no place".into()));
    }
    Ok(out)
}

fn hull(p: &[V3]) -> Span {
    let to = |f: fn(f64, f64) -> f64, init: f64| [0, 1, 2].map(|i| p.iter().map(|q| q[i]).fold(init, f));
    [to(f64::min, f64::MAX), to(f64::max, f64::MIN)]
}

impl Actors {
    fn wall_shapes(&mut self, fs: &mut Files, actor: &str, pack: &[Entry]) -> Res<Vec<V3>> {
        let top: Node = self.file(fs, pack, &format!("Actor/{actor}.engine__actor__ActorParam.bgyml"), 0)?;
        let Some(comp) = top.get("Components") else {
            return Ok(Vec::new());
        };
        let logic: &str = text(comp, "ActorLogicNodeRef").and_then(|l| l.rsplit('/').next()).unwrap_or("");
        let named: bool = says_air_wall(actor) || says_air_wall(logic);
        let Some(physics) = text(comp, "PhysicsRef") else {
            return Ok(Vec::new());
        };
        let physics: Node = self.file(fs, pack, physics, 0)?;
        let Some(set) = text(&physics, "ControllerSetPath") else {
            return Ok(Vec::new());
        };
        let set: Node = self.file(fs, pack, set, 0)?;
        let of = |k: &str| set.get(k).and_then(Node::as_arr).unwrap_or(&[]);
        let mut units: Vec<(String, String)> = Vec::new();
        let mut follows: Vec<String> = Vec::new();
        for e in of("ControllerEntityNamePathAry") {
            let c: Node = self.file(fs, pack, text(e, "FilePath").ok_or(Error::Format("a controller has no file"))?, 0)?;
            for u in c.get("RigidBodyControllerUnitAry").and_then(Node::as_arr).unwrap_or(&[]) {
                if let (Some(n), Some(s)) = (text(u, "Name"), text(u, "ShapeName")) {
                    units.push((n.to_string(), s.to_string()));
                    if u.get("TrackingBoneName").and_then(Node::as_str).is_some_and(|b| !b.is_empty()) {
                        follows.push(n.to_string());
                    }
                }
            }
        }
        let mut wanted: Vec<String> = Vec::new();
        for e in of("RigidBodyEntityNamePathAry") {
            let body: Node = self.file(fs, pack, text(e, "FilePath").ok_or(Error::Format("a body has no file"))?, 0)?;
            let mut mine: Vec<(String, String)> = Vec::new();
            for s in of("ShapeNamePathAry") {
                if let (Some(n), Some(p)) = (text(s, "Name"), text(s, "FilePath")) {
                    if uses_shape(&body, e, &units, n) {
                        mine.push((n.to_string(), p.to_string()));
                    }
                }
            }
            let mut wall: bool = named || text(&body, "SubLayerEntity") == Some("AirWall");
            for (_, p) in &mine {
                if !wall {
                    wall = preset_wall(&self.file(fs, pack, p, 0)?);
                }
            }
            if wall && stops_link(&body) {
                if let Some(n) = text(e, "Name").filter(|n| follows.iter().any(|f| f == n)) {
                    return Err(Error::Msg(format!("its body {n} follows a bone")));
                }
                wanted.extend(mine.into_iter().map(|m| m.1));
            }
        }
        wanted.dedup();
        let mut out: Vec<V3> = Vec::new();
        for p in wanted.iter().collect::<Set<&String>>() {
            out.extend(corners(&self.file(fs, pack, p, 0)?)?);
        }
        Ok(out)
    }

    pub fn air_box(&mut self, fs: &mut Files, actor: &str) -> Result<Option<Span>, String> {
        if let Some(b) = self.boxes.get(actor) {
            return b.clone();
        }
        let got: Result<Option<Span>, String> = match fs.read_opt(&pack_of(actor)) {
            Err(e) => Err(format!("its pack can't be read: {e}")),
            Ok(None) => Ok(None),
            Ok(Some(raw)) => fs
                .unpack(&raw)
                .and_then(|b| sarc::parse(&b))
                .and_then(|pack| self.wall_shapes(fs, actor, &pack))
                .map(|p| if p.is_empty() { None } else { Some(hull(&p)) })
                .map_err(|e| e.to_string()),
        };
        self.boxes.insert(actor.to_string(), got.clone());
        got
    }
}

fn frame(p: &Place) -> (M3, V3) {
    (euler(p.rotate), p.at)
}

fn solid(span: &Span, p: &Place) -> Vec<V3> {
    let ends: [[f64; 2]; 3] = [0, 1, 2].map(|i| {
        let s: f64 = p.scale[i];
        let (a, b): (f64, f64) = (span[0][i], span[1][i]);
        let one: f64 = if s < 0.0 { -1.0 } else { 1.0 };
        let mut v: Vec<f64> = vec![a * s, b * s];
        if s.abs() < 1.0 {
            v.extend([a * one, b * one]);
        }
        [v.iter().copied().fold(f64::MAX, f64::min), v.iter().copied().fold(f64::MIN, f64::max)]
    });
    let (turn, at): (M3, V3) = frame(p);
    spread([ends[0][0], ends[1][0], ends[2][0]], [ends[0][1], ends[1][1], ends[2][1]]).into_iter().map(|c| add(by(&turn, c), at)).collect()
}

fn faces(c: &[V3]) -> Vec<Tri> {
    let mid: V3 = [0, 1, 2].map(|i| c.iter().map(|q| q[i]).sum::<f64>() / 8.0);
    let mut out: Vec<Tri> = Vec::new();
    for f in FACES {
        let q: [V3; 4] = f.map(|i| c[i]);
        let n: V3 = cross(sub(q[1], q[0]), sub(q[2], q[0]));
        let out_of: f64 = dot(n, sub(q[0], mid));
        let order: [usize; 4] = if out_of >= 0.0 { [0, 1, 2, 3] } else { [0, 3, 2, 1] };
        let at = |i: usize| q[order[i]].map(|v| v as f32);
        out.push([at(0), at(1), at(2)]);
        out.push([at(0), at(2), at(3)]);
    }
    out
}

pub fn lacking(places: &Places, held: &dyn Fn(u64) -> bool, area: Option<[f64; 4]>, fs: &mut Files, actors: &mut Actors) -> Walls {
    let mut out: Walls = Walls::default();
    let mut all: Vec<(&u64, &Place)> = places.iter().filter(|p| !held(*p.0)).collect();
    all.sort_by_key(|p| *p.0);
    for (hash, p) in all {
        let inside: bool = area.is_none_or(|a| p.at[0] >= a[0] && p.at[0] < a[2] && p.at[2] >= a[1] && p.at[2] < a[3]);
        if !inside {
            continue;
        }
        match actors.air_box(fs, &p.actor) {
            Ok(Some(span)) => out.rows.push(Wall { hash: *hash, actor: p.actor.clone(), tris: faces(&solid(&span, p)) }),
            Ok(None) => {}
            Err(why) => {
                out.unread.entry(p.actor.clone()).or_insert(why);
            }
        }
    }
    out
}

impl Wall {
    pub fn holds(&self, p: V3) -> bool {
        self.tris.iter().all(|t| {
            let a: V3 = t[0].map(f64::from);
            dot(cross(sub(t[1].map(f64::from), a), sub(t[2].map(f64::from), a)), sub(p, a)) <= 0.0
        })
    }
}

impl Walls {
    pub fn ground(&self) -> Ground {
        let mut g: Ground = Ground::default();
        for w in &self.rows {
            g.of.push((g.tris.len(), w.hash));
            for t in &w.tris {
                g.tris.push(*t);
                g.flags.push(YES | HIDDEN | MOVES);
            }
        }
        g
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::land::Land;
    use crate::library::Library;
    use crate::mat::mul;
    use crate::rules::made::floor;
    use crate::rules::{LINK, Span as Reach, judge};
    use crate::shape::Tri64;
    use crate::solid::Solid;

    fn xyz(v: V3) -> Node {
        Node::Map(["X", "Y", "Z"].iter().zip(v).map(|(k, v)| (k.to_string(), Node::F32(v as f32))).collect())
    }

    fn table(v: Vec<(&str, Node)>) -> Node {
        Node::Map(v.into_iter().map(|(k, n)| (k.to_string(), n)).collect())
    }

    fn put(actor: &str, at: V3, rotate: V3, scale: V3) -> Place {
        Place { actor: actor.into(), at, rotate, scale }
    }

    fn ones(span: Span, p: &Place) -> Vec<V3> {
        solid(&span, p)
    }

    #[test]
    fn a_box_shape_is_its_corners_with_the_offset_and_the_wider_radius() {
        let b: Node = table(vec![("Center", xyz([0.0, 1.0, 0.0])), ("ConvexRadius", Node::F32(0.5)), ("HalfExtents", xyz([1.0, 2.0, 3.0])), ("OffsetTranslation", xyz([10.0, 0.0, 0.0]))]);
        let got: Span = hull(&corners(&table(vec![("Box", Node::Arr(vec![b]))])).unwrap());
        assert_eq!(got, [[8.5, -1.5, -3.5], [11.5, 3.5, 3.5]]);
    }

    #[test]
    fn a_sphere_a_capsule_and_a_cylinder_reach_as_far_as_their_own_numbers() {
        let ball: Node = table(vec![("Center", xyz([1.0, 0.0, 0.0])), ("Radius", Node::F32(2.0))]);
        assert_eq!(hull(&corners(&table(vec![("Sphere", Node::Arr(vec![ball]))])).unwrap()), [[-1.0, -2.0, -2.0], [3.0, 2.0, 2.0]]);
        let ends = |a: V3, b: V3| table(vec![("CenterA", xyz(a)), ("CenterB", xyz(b)), ("Radius", Node::F32(1.0))]);
        assert_eq!(hull(&corners(&table(vec![("Capsule", Node::Arr(vec![ends([0.0; 3], [0.0, 4.0, 0.0])]))])).unwrap()), [[-1.0, -1.0, -1.0], [1.0, 5.0, 1.0]]);
        assert_eq!(hull(&corners(&table(vec![("Cylinder", Node::Arr(vec![ends([0.0; 3], [0.0, 4.0, 0.0])]))])).unwrap()), [[-1.0, 0.0, -1.0], [1.0, 4.0, 1.0]]);
    }

    #[test]
    fn a_shape_whose_extent_is_not_known_is_refused_and_a_file_box_answers_for_it() {
        let mesh: Node = Node::Arr(vec![table(vec![("Anything", Node::I32(1))])]);
        let why = |n: Node| corners(&n).unwrap_err().to_string();
        assert!(why(table(vec![("Mesh", mesh.clone())])).contains("Mesh shape and no AutoCalc box"));
        assert!(why(table(vec![("TrackingBoneName", Node::Str("Hand".into()))])).contains("follows the bone Hand"));
        assert!(why(table(vec![("InstancingCompound", Node::Bool(true))])).contains("instancing compound"));
        assert!(why(table(vec![("Box", Node::Arr(Vec::new()))])).contains("no shape"));
        assert!(why(table(vec![("Box", Node::Arr(vec![table(vec![("Center", xyz([0.0; 3]))])]))])).contains("HalfExtents"));
        let auto: Node = table(vec![("Min", xyz([-1.0, 0.0, -2.0])), ("Max", xyz([1.0, 3.0, 2.0]))]);
        let got: Span = hull(&corners(&table(vec![("AutoCalc", auto), ("Mesh", mesh)])).unwrap());
        assert_eq!(got, [[-1.0, 0.0, -2.0], [1.0, 3.0, 2.0]]);
        let far: Node = table(vec![("Center", xyz([1e6, 0.0, 0.0])), ("Radius", Node::F32(1.0))]);
        assert!(why(table(vec![("Sphere", Node::Arr(vec![far]))])).contains("no place"));
    }

    #[test]
    fn a_turned_shape_gets_a_cube_that_holds_it_however_it_is_turned() {
        let b: Node = table(vec![("HalfExtents", xyz([1.0, 1.0, 1.0])), ("OffsetRotation", xyz([0.0, 0.7, 0.0])), ("OffsetTranslation", xyz([2.0, 0.0, 0.0]))]);
        let got: Span = hull(&corners(&table(vec![("Box", Node::Arr(vec![b]))])).unwrap());
        let r: f64 = 2.0 + 0.0 + 3f64.sqrt();
        assert!(got[1][0] >= r - 1e-9 && got[0][0] <= -r + 1e-9, "{got:?}");
    }

    #[test]
    fn a_box_in_the_world_is_scaled_turned_and_set_at_the_placement() {
        let span: Span = [[-1.0, 0.0, -3.0], [1.0, 2.0, 3.0]];
        let q: Vec<V3> = ones(span, &put("A", [10.0, 5.0, 0.0], [0.0, std::f64::consts::FRAC_PI_2, 0.0], [2.0, 1.0, 1.0]));
        let h: Span = hull(&q);
        assert!((h[0][0] - 7.0).abs() < 1e-9 && (h[1][0] - 13.0).abs() < 1e-9, "{h:?}");
        assert!((h[0][2] + 2.0).abs() < 1e-9 && (h[1][2] - 2.0).abs() < 1e-9, "{h:?}");
        assert!((h[0][1] - 5.0).abs() < 1e-9 && (h[1][1] - 7.0).abs() < 1e-9, "{h:?}");
    }

    #[test]
    fn a_scale_below_one_is_taken_both_scaled_and_as_written() {
        let span: Span = [[-1.0, 0.0, -1.0], [1.0, 1.0, 1.0]];
        let h: Span = hull(&ones(span, &put("A", [0.0; 3], [0.0; 3], [0.25, 1.0, -0.5])));
        assert_eq!(h, [[-1.0, 0.0, -1.0], [1.0, 1.0, 1.0]]);
        let h: Span = hull(&ones(span, &put("A", [0.0; 3], [0.0; 3], [3.0, 2.0, 1.0])));
        assert_eq!(h, [[-3.0, 0.0, -1.0], [3.0, 2.0, 1.0]]);
    }

    #[test]
    fn every_face_of_a_box_looks_outward_also_with_a_negative_scale() {
        let span: Span = [[-1.0, 0.0, -2.0], [1.0, 2.0, 2.0]];
        for scale in [[1.0; 3], [-1.0, 1.0, 1.0], [1.0, -2.0, 3.0]] {
            let p: Place = put("A", [3.0, 1.0, -4.0], [0.3, 0.9, -0.4], scale);
            let c: Vec<V3> = solid(&span, &p);
            let mid: V3 = [0, 1, 2].map(|i| c.iter().map(|q| q[i]).sum::<f64>() / 8.0);
            let tris: Vec<Tri> = faces(&c);
            assert_eq!(tris.len(), 12);
            for t in tris {
                let w: [V3; 3] = t.map(|v| v.map(|x| x as f64));
                let n: V3 = cross(sub(w[1], w[0]), sub(w[2], w[0]));
                assert!(dot(n, sub(w[0], mid)) > 0.0, "{scale:?}");
            }
        }
    }

    #[test]
    fn a_box_holds_a_point_inside_it_and_on_its_face_but_not_beside_it() {
        let span: Span = [[-1.0, 0.0, -2.0], [1.0, 2.0, 2.0]];
        for scale in [[1.0; 3], [-1.0, 1.0, 1.0], [1.0, -2.0, 3.0]] {
            let p: Place = put("A", [3.0, 1.0, -4.0], [0.3, 0.9, -0.4], scale);
            let w: Wall = Wall { hash: 1, actor: "A".into(), tris: faces(&solid(&span, &p)) };
            let c: Vec<V3> = solid(&span, &p);
            let mid: V3 = [0, 1, 2].map(|i| c.iter().map(|q| q[i]).sum::<f64>() / 8.0);
            assert!(w.holds(mid), "{scale:?}");
            assert!(w.holds(add(mid, mul(sub(c[0], mid), 0.9))), "{scale:?}");
            assert!(!w.holds(add(mid, mul(sub(c[0], mid), 1.1))), "{scale:?}");
            assert!(!w.holds(add(mid, [0.0, 50.0, 0.0])), "{scale:?}");
        }
    }

    #[test]
    fn only_what_the_file_lacks_inside_the_tile_is_boxed_and_the_rest_is_listed() {
        let mut actors: Actors = Actors::default();
        let cube: Span = [[-1.0; 3], [1.0; 3]];
        actors.boxes.insert("Wall".into(), Ok(Some(cube)));
        actors.boxes.insert("Plain".into(), Ok(None));
        actors.boxes.insert("Odd".into(), Err("its shape follows the bone Hand".into()));
        let mut places: Places = Places::new();
        for (h, a, x) in [(1, "Wall", 5.0), (2, "Wall", 6.0), (3, "Wall", 500.0), (4, "Plain", 5.0), (5, "Odd", 7.0), (6, "Odd", 900.0), (7, "Wall", -5.0)] {
            places.insert(h, put(a, [x, 0.0, 0.0], [0.0; 3], [1.0; 3]));
        }
        let held = |h: u64| h == 2;
        let mut fs: Files = crate::files::tests::folder(&std::env::temp_dir());
        let got: Walls = lacking(&places, &held, Some([0.0, -10.0, 100.0, 10.0]), &mut fs, &mut actors);
        assert_eq!(got.rows.iter().map(|w| w.hash).collect::<Vec<u64>>(), [1]);
        assert_eq!(got.unread.keys().collect::<Vec<&String>>(), ["Odd"]);
        let all: Walls = lacking(&places, &held, None, &mut fs, &mut actors);
        assert_eq!(all.rows.iter().map(|w| w.hash).collect::<Vec<u64>>(), [1, 3, 7]);
        let g: Ground = all.ground();
        assert_eq!((g.tris.len(), g.flags.len()), (36, 36));
        assert!(g.flags.iter().all(|f| *f == YES | HIDDEN | MOVES));
        assert_eq!(g.of, vec![(0, 1), (12, 3), (24, 7)]);
    }

    #[test]
    fn a_box_from_a_pack_stops_a_place_in_it_and_beside_it_but_not_with_open() {
        let mut actors: Actors = Actors::default();
        actors.boxes.insert("Wall".into(), Ok(Some([[-1.0, 0.0, -0.5], [1.0, 3.0, 0.5]])));
        let mut places: Places = Places::new();
        places.insert(9, put("Wall", [0.0, 0.0, 0.0], [0.0; 3], [1.0; 3]));
        let mut fs: Files = crate::files::tests::folder(&std::env::temp_dir());
        let walls: Walls = lacking(&places, &|_| false, None, &mut fs, &mut actors);
        let near: Reach = Reach { up: 1.0, down: 1.0 };
        let mut s: Solid = Solid::default();
        floor(&mut s, 20.0, 0.0, YES);
        assert!(judge(&s, None, &LINK, [0.0, 0.0, 5.0], near).is_ok());
        s.add(&walls.ground());
        assert!(judge(&s, None, &LINK, [0.0, 0.0, 5.0], near).is_ok());
        assert!(judge(&s, None, &LINK, [0.0, 0.0, 0.0], near).is_err());
        assert!(judge(&s, None, &LINK, [0.0, 0.0, 0.8], near).is_err());
        assert_eq!(judge(&s, None, &LINK, [0.0, 3.0, 0.0], Reach { up: 0.2, down: 0.2 }).unwrap_err(), "the ground is an invisible wall");
        let mut open: Solid = Solid::default();
        open.open = true;
        floor(&mut open, 20.0, 0.0, YES);
        open.add(&walls.ground());
        assert!(judge(&open, None, &LINK, [0.0, 0.0, 0.0], near).is_ok());
    }

    fn lib() -> Option<Library> {
        let root: String = std::env::var("OOTRR_ROMFS").ok()?;
        Library::open(crate::files::Files::folder(std::path::Path::new(&root)).unwrap(), Vec::new()).ok()
    }

    #[test]
    fn the_game_s_lacking_walls_are_door_walls_pushes_and_ice_pillars_and_none_is_unread() {
        let Some(mut lib): Option<Library> = lib() else {
            return;
        };
        let mut seen: BM<String, usize> = BM::new();
        for m in ["InsideTheDekuTree", "ForestTemple", "KokiriForest_Child", "IceCavern", "BottomOfTheWell", "ShadowTemple", "GerudoTrainingGround", "InsideJabuJabuBelly"] {
            let started: std::time::Instant = std::time::Instant::now();
            let mut land: Land = Land::of(&mut lib, m).unwrap();
            land.all(&mut lib);
            println!("{m}: boxed {:?}, unboxed {:?}, {:.1}s", land.boxed, land.unboxed, started.elapsed().as_secs_f64());
            assert!(land.unboxed.is_empty(), "{m}: {:?}", land.unboxed);
            assert!(land.wall_lines().len() <= 1);
            for (a, n) in &land.boxed {
                assert!(a.starts_with("PushAirWall_") || a.starts_with("Obj_BrokenIcePillar_"), "{m}: {a}");
                *seen.entry(a.clone()).or_default() += n;
            }
        }
        println!("{seen:?}");
        for a in ["PushAirWall_DoorFront", "PushAirWall_Box", "PushAirWall_Cone", "PushAirWall_Slope", "Obj_BrokenIcePillar_A_01"] {
            assert!(seen.contains_key(a), "{a}");
        }
    }

    #[test]
    fn the_deku_tree_s_eight_door_walls_are_boxed_from_their_pack() {
        let Some(mut lib): Option<Library> = lib() else {
            return;
        };
        let mut land: Land = Land::of(&mut lib, "InsideTheDekuTree").unwrap();
        land.all(&mut lib);
        println!("boxed {:?} unboxed {:?}", land.boxed, land.unboxed);
        assert_eq!(land.boxed.get("PushAirWall_DoorFront"), Some(&8));
        assert!(land.unboxed.is_empty(), "{:?}", land.unboxed);
        let hash: u64 = 0x3b7304bddef4b2cb;
        assert!(land.solid.has(hash));
        let tris: Vec<(Tri64, V3, u16)> = (0..land.solid.len()).map(|i| land.solid.tri(i)).filter(|_| true).collect();
        let mut lo: V3 = [f64::MAX; 3];
        let mut hi: V3 = [f64::MIN; 3];
        for i in 0..land.solid.len() {
            if land.solid.owner(i) == hash {
                for v in tris[i].0 {
                    for k in 0..3 {
                        lo[k] = lo[k].min(v[k]);
                        hi[k] = hi[k].max(v[k]);
                    }
                }
            }
        }
        for (got, want) in lo.iter().chain(&hi).zip([-14.01, 119.29, -0.75, -10.16, 122.29, 0.75]) {
            assert!((got - want).abs() < 0.02, "{lo:?} {hi:?}");
        }
        println!("{lo:?} {hi:?}");
    }
}
