use ootrr_core::difficulty::ground::{Ground as Nav, height, inside};
use ootrr_core::json::Json;

use crate::ask::{made_of, round};
use crate::body::{HIDDEN, MOVES, VOID, YES as STOPS};
use crate::mat::{V3, add, dot, len, mul, sub};
use crate::rules::{Body, Burial, LINK, buried_by};
use crate::seek::{STANDS, Scene, Stand, stands};
use crate::solid::{Hit, Solid, stops};
use crate::target::{Target, vec};

pub const YES: &str = "yes";
pub const NO: &str = "no";
pub const NOT_READ: &str = "not_read";
pub const FACTS: [&str; 7] = ["floor", "floor_above", "buried", "outside", "walled_in", "on_mesh", "nearest"];
const COLLISION: [&str; 6] = ["floor", "floor_above", "buried", "outside", "walled_in", "nearest"];
const LEVEL: f64 = 0.5;
const DEEPEST: f64 = 2.0;
const WALKABLE: f64 = 0.85;
const ABOVE_LEAST: f64 = 0.5;
const ABOVE_MOST: f64 = 4.0;
const ON_MESH: f32 = 1.5;
const NEAR_FLOOR: f64 = 0.3;
const OWN: f64 = 0.55;
const TWIN: f64 = 0.3;
const NO_TRIANGLES: &str = "no triangle of this map's collision was read";
const NO_MESH: &str = "no walk mesh of this map was read";

pub struct Mesh {
    pub fact: Json,
    pub patch: Json,
    pub id: Option<u32>,
}

pub fn fact(answer: &str, why: &str) -> Json {
    Json::obj().with("answer", answer.into()).with("why", why.into())
}

fn num(x: f64) -> Json {
    Json::Num(round(x))
}

fn owner(of: u64) -> Json {
    if of == 0 { Json::Null } else { of.to_string().into() }
}

pub fn lost(why: &str) -> Vec<(&'static str, Json)> {
    COLLISION.iter().map(|k| (*k, fact(NOT_READ, why))).collect()
}

pub fn unread(s: &Solid, p: V3) -> Option<&'static str> {
    s.gap(p[0], p[2], 0.0).or_else(|| (s.len() == 0).then_some(NO_TRIANGLES))
}

fn floor(s: &Solid, t: &Target) -> Json {
    let p: V3 = t.at;
    let all: Vec<Hit> = s.floors(p[0], p[2]).into_iter().filter(|h| !s.mine(h.of, t.hash) && h.flags & VOID == 0).collect();
    if let Some(h) = all.iter().filter(|h| h.at[1] <= p[1] + LEVEL).max_by(|a, b| a.at[1].total_cmp(&b.at[1])) {
        let gap: f64 = p[1] - h.at[1];
        let with = |f: Json| f.with("gap", num(gap)).with("y", num(h.at[1])).with("of", owner(h.of)).with("is", Json::strs(made_of(h)));
        if gap > DEEPEST {
            return with(fact(NO, &format!("the first floor under it is {} below: too far down to have been stood on", round(gap))));
        }
        if h.flags & HIDDEN != 0 {
            return with(fact(NOT_READ, "the first floor under it is invisible"));
        }
        if h.flags & MOVES != 0 {
            return with(fact(NOT_READ, "the first floor under it moves or is switched"));
        }
        if h.flags & STOPS == 0 {
            return with(fact(NOT_READ, "the first floor under it isn't known to stop Link"));
        }
        return with(fact(YES, "a floor lies at or below it"));
    }
    let why: String = match all.iter().min_by(|a, b| a.at[1].total_cmp(&b.at[1])) {
        Some(h) => format!("no floor at or below it, the next one is {} above", round(h.at[1] - p[1])),
        None => "no floor above or below it".to_string(),
    };
    fact(NO, &why).with("gap", Json::Null)
}

fn floor_above(s: &Solid, t: &Target) -> Json {
    let p: V3 = t.at;
    let hit: Option<Hit> = s.line(p[0], p[2]).into_iter().find(|h| h.of != t.hash && stops(h.flags) && h.flags & (HIDDEN | VOID) == 0 && h.normal[1] > WALKABLE && h.at[1] >= p[1] + ABOVE_LEAST && h.at[1] <= p[1] + ABOVE_MOST);
    match hit {
        Some(h) => fact(YES, "a walkable face lies 0.5 to 4 above it: look at it, it may be the floor of a storey above, or a roof it is under").with("height", num(h.at[1] - p[1])).with("y", num(h.at[1])).with("of", owner(h.of)),
        None => fact(NO, "no walkable face lies 0.5 to 4 above it").with("height", Json::Null),
    }
}

pub fn grounded(s: &Solid, t: &Target) -> bool {
    let p: V3 = t.at;
    s.floors(p[0], p[2]).iter().any(|h| h.of != t.hash && h.flags & (HIDDEN | VOID) == 0 && h.at[1] <= p[1] + LEVEL && h.at[1] >= p[1] - NEAR_FLOOR)
}

fn guard(a: &str) -> bool {
    a.starts_with("DropKeepAwayArea")
}

fn chest_of(a: &str) -> bool {
    a.starts_with("Obj_TBox")
}

pub fn twins(things: &[Target], t: &Target) -> Vec<u64> {
    things.iter().filter(|q| q.hash != t.hash && len(sub(q.at, t.at)) <= TWIN && (guard(&q.actor) || chest_of(&q.actor) && chest_of(&t.actor))).map(|q| q.hash).collect()
}

pub fn at_spot(things: &[Target], t: &Target) -> Vec<u64> {
    things.iter().filter(|q| q.hash != t.hash && len(sub(q.at, t.at)) <= TWIN).map(|q| q.hash).collect()
}

fn buried(s: &Solid, t: &Target, twins: &[u64], at_spot: &[u64]) -> Json {
    let b: Body = Body { skip: t.hash, ..LINK };
    match buried_by(s, t.at, &b, OWN, twins, at_spot) {
        Burial::In(why) => fact(YES, why),
        Burial::Unsure(why) => fact(NOT_READ, why),
        Burial::Free => fact(NO, "it is in no solid, moving, invisible or not-known body (its own collision and that of a chest's twin or a guard area at its spot are left out)"),
    }
}

fn outside(s: &Solid, t: &Target) -> Json {
    if s.line(t.at[0], t.at[2]).is_empty() { fact(YES, "no triangle of the map's collision lies above or below it") } else { fact(NO, "the map's collision lies above or below it") }
}

fn place(s: &Stand, t: &Target) -> Json {
    let by: Json = match &s.between {
        Some(b) => Json::obj().with("hash", owner(b.of)).with("actor", b.actor.as_str().into()).with("distance", num(b.far)),
        None => Json::Null,
    };
    let on: Json = s.place.nav.map(Json::from).unwrap_or(Json::Null);
    fact(YES, "the nearest place Link can stand, with no walk-mesh rule").with("at", vec(s.place.at)).with("distance", num(len(sub(s.place.at, t.at)))).with("height_difference", num(s.place.at[1] - t.at[1])).with("clear", s.clear.into()).with("on_mesh", on).with("between", by)
}

fn stood(sc: &Scene, t: &Target) -> [(&'static str, Json); 2] {
    let b: Body = Body { skip: t.hash, ..LINK };
    let (first, clear): (Option<Stand>, Option<Stand>) = stands(sc, &b, t);
    let radius: Json = num(STANDS[STANDS.len() - 1]);
    let walled: Json = match (&first, &clear) {
        (_, Some(_)) => fact(NO, "Link can stand within the radius with a clear line to it"),
        (Some(_), None) => fact(YES, "Link can stand within the radius, but something is between every such place and it"),
        (None, None) => fact(YES, "no place within the radius where Link can stand"),
    };
    let near: Json = match &first {
        Some(s) => place(s, t),
        None => fact(NO, "no place within the radius where Link can stand"),
    };
    [("walled_in", walled.with("radius", radius.clone())), ("nearest", near.with("radius", radius))]
}

pub fn collision(sc: &Scene, t: &Target) -> Vec<(&'static str, Json)> {
    if let Some(why) = unread(sc.solid, t.at) {
        return lost(why);
    }
    let [walled, near]: [(&'static str, Json); 2] = stood(sc, t);
    vec![("floor", floor(sc.solid, t)), ("floor_above", floor_above(sc.solid, t)), ("buried", buried(sc.solid, t, &twins(sc.things, t), &at_spot(sc.things, t))), ("outside", outside(sc.solid, t)), walled, near]
}

fn to_segment(p: V3, a: V3, b: V3) -> f64 {
    let ab: V3 = sub(b, a);
    let n: f64 = dot(ab, ab);
    let t: f64 = if n > 0.0 { (dot(sub(p, a), ab) / n).clamp(0.0, 1.0) } else { 0.0 };
    len(sub(p, add(a, mul(ab, t))))
}

fn nearest(n: &Nav, p: V3) -> Option<(f64, usize, bool)> {
    let f: [f32; 3] = p.map(|v| v as f32);
    if let Some((y, i)) = n.floor_near(f[0], f[1], f[2], ON_MESH, ON_MESH) {
        return Some((((y - f[1]) as f64).abs(), i as usize, true));
    }
    let mut best: Option<(f64, usize, bool)> = None;
    for (i, face) in n.faces.iter().enumerate().filter(|(_, f)| f.pts.len() >= 3) {
        let at = |k: usize| face.pts[k % face.pts.len()].map(f64::from);
        let d: f64 = if inside(&face.pts, f[0], f[2]) { ((height(&face.pts, f[0], f[2]) - f[1]) as f64).abs() } else { (0..face.pts.len()).map(|k| to_segment(p, at(k), at(k + 1))).fold(f64::MAX, f64::min) };
        if best.is_none_or(|b| d < b.0) {
            best = Some((d, i, false));
        }
    }
    best
}

pub fn mesh(nav: Option<&Nav>, p: V3) -> Mesh {
    let Some(n) = nav else {
        return Mesh { fact: fact(NOT_READ, NO_MESH), patch: Json::Null, id: None };
    };
    let Some((d, i, on)) = nearest(n, p) else {
        return Mesh { fact: fact(NO, "the walk mesh has no face").with("distance", Json::Null), patch: Json::Null, id: None };
    };
    let why: &str = if on { "a face of the walk mesh lies within 1.5 above or below it" } else { "no face of the walk mesh lies within 1.5 above or below it" };
    let face: u32 = n.faces[i].patch;
    let patch: Json = Json::obj().with("id", Json::Int(face as i64)).with("area", num(n.patch_of(i as u32) as f64)).with("of", (if on { "under it" } else { "the nearest face" }).into());
    Mesh { fact: fact(if on { YES } else { NO }, why).with("distance", num(d)), patch, id: Some(face) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{MOVES, UNKNOWN, YES as SOLID};
    use crate::rules::made::{block, cube, floor as flat, quad, roof};
    use ootrr_core::difficulty::ground::Mesh as Plan;

    const ME: u64 = 7;

    fn at(x: f64, y: f64, z: f64) -> Target {
        Target { hash: ME, actor: "Obj_Pot".into(), at: [x, y, z], ..Target::default() }
    }

    fn scene(s: &Solid) -> Scene<'_> {
        Scene { solid: s, nav: None, things: &[], play: None }
    }

    fn answer(j: &Json) -> String {
        j.get("answer").and_then(Json::as_str).unwrap_or("").to_string()
    }

    fn read(s: &Solid, t: &Target) -> Vec<(&'static str, String)> {
        collision(&scene(s), t).into_iter().map(|(k, j)| (k, answer(&j))).collect()
    }

    fn got(v: &[(&'static str, String)], k: &str) -> String {
        v.iter().find(|x| x.0 == k).map(|x| x.1.clone()).unwrap_or_default()
    }

    fn ground() -> Solid {
        let mut s: Solid = Solid::default();
        flat(&mut s, 60.0, 0.0, SOLID);
        s
    }

    fn plan(x: f32, half: f32) -> Plan {
        let verts: Vec<[f32; 3]> = vec![[x - half, 0.0, -half], [x + half, 0.0, -half], [x + half, 0.0, half], [x - half, 0.0, half]];
        Plan { verts, faces: vec![vec![0, 1, 2, 3]], open: vec![vec![true; 4]], next: vec![vec![-1; 4]] }
    }

    #[test]
    fn a_floor_below_gives_its_gap_and_one_above_only_is_no_floor() {
        let s: Solid = ground();
        let j: Json = floor(&s, &at(0.0, 0.2, 0.0));
        assert_eq!((answer(&j), j.get("gap").and_then(Json::as_f64)), ("yes".to_string(), Some(0.2)));
        let j: Json = floor(&s, &at(0.0, -3.0, 0.0));
        assert_eq!((answer(&j), j.get("gap")), ("no".to_string(), Some(&Json::Null)));
        assert!(j.get("why").and_then(Json::as_str).unwrap().contains("3 above"));
        let mut s: Solid = Solid::default();
        flat(&mut s, 60.0, 0.0, SOLID | HIDDEN);
        assert_eq!(answer(&floor(&s, &at(0.0, 0.0, 0.0))), "not_read");
        let mut s: Solid = Solid::default();
        cube(&mut s, [-2.0, -1.0, -2.0], [2.0, 0.0, 2.0], ME);
        assert_eq!(answer(&floor(&s, &at(0.0, 0.0, 0.0))), "no");
        cube(&mut s, [-2.0, -2.0, -2.0], [2.0, -0.1, 2.0], 8);
        assert_eq!(answer(&floor(&s, &at(0.0, 0.0, 0.0))), "yes");
        assert_eq!(answer(&floor(&Solid::default(), &at(0.0, 0.0, 0.0))), "no");
    }

    #[test]
    fn a_floor_that_moves_is_hidden_or_unknown_is_not_read_and_says_why() {
        for (flags, word) in [(SOLID | MOVES, "moves"), (SOLID | HIDDEN, "invisible"), (UNKNOWN, "isn't known")] {
            let mut s: Solid = Solid::default();
            flat(&mut s, 60.0, 0.0, flags);
            let j: Json = floor(&s, &at(0.0, 0.0, 0.0));
            assert_eq!(answer(&j), "not_read", "{flags}");
            assert!(j.get("why").and_then(Json::as_str).unwrap().contains(word), "{flags}");
            assert_eq!(j.get("gap").and_then(Json::as_f64), Some(0.0));
        }
        let mut s: Solid = Solid::default();
        flat(&mut s, 60.0, -9.0, SOLID | MOVES);
        assert_eq!(answer(&floor(&s, &at(0.0, 0.0, 0.0))), "no");
        let mut s: Solid = Solid::default();
        flat(&mut s, 60.0, -9.0, SOLID);
        flat(&mut s, 60.0, 0.0, SOLID | MOVES);
        assert_eq!(answer(&floor(&s, &at(0.0, 0.0, 0.0))), "not_read");
    }

    #[test]
    fn a_floor_deeper_than_two_is_no_with_its_gap_and_one_at_two_is_yes() {
        for (y, want) in [(-1.9, "yes"), (-2.0, "yes"), (-2.1, "no"), (-22.7, "no")] {
            let mut s: Solid = Solid::default();
            flat(&mut s, 60.0, y as f32, SOLID);
            let j: Json = floor(&s, &at(0.0, 0.0, 0.0));
            assert_eq!(answer(&j), want, "{y}");
            assert_eq!(j.get("gap").and_then(Json::as_f64), Some(-y), "{y}");
        }
    }

    #[test]
    fn a_walkable_face_half_to_four_above_is_floor_above_and_only_that_one() {
        let case = |y: f32, flags: u16| {
            let mut s: Solid = ground();
            flat(&mut s, 60.0, y, flags);
            answer(&floor_above(&s, &at(0.0, 0.0, 0.0)))
        };
        assert_eq!(case(3.0, SOLID), "yes");
        assert_eq!(case(1.0, SOLID), "yes");
        assert_eq!(case(0.4, SOLID), "no");
        assert_eq!(case(4.5, SOLID), "no");
        assert_eq!(case(3.0, SOLID | HIDDEN), "no");
        let mut s: Solid = ground();
        roof(&mut s, 60.0, 3.0);
        assert_eq!(answer(&floor_above(&s, &at(0.0, 0.0, 0.0))), "no");
        let mut s: Solid = ground();
        cube(&mut s, [-2.0, 1.0, -2.0], [2.0, 3.0, 2.0], ME);
        assert_eq!(answer(&floor_above(&s, &at(0.0, 0.0, 0.0))), "no");
        let j: Json = {
            let mut s: Solid = ground();
            flat(&mut s, 60.0, 3.0, SOLID);
            floor_above(&s, &at(0.0, 0.0, 0.0))
        };
        assert_eq!(j.get("height").and_then(Json::as_f64), Some(3.0));
    }


    #[test]
    fn buried_in_what_is_solid_moving_hidden_or_unknown_and_not_in_its_own() {
        let mut twin: Solid = ground();
        block(&mut twin, [-2.0, -1.0, -2.0], [2.0, 4.0, 2.0], SOLID | MOVES, 9);
        assert_eq!(answer(&buried(&twin, &at(0.0, 0.0, 0.0), &[9], &[])), "no");
        for f in [SOLID, SOLID | MOVES, SOLID | HIDDEN, UNKNOWN, SOLID | MOVES | HIDDEN] {
            let mut s: Solid = ground();
            block(&mut s, [-2.0, -1.0, -2.0], [2.0, 4.0, 2.0], f, 9);
            let j: Json = buried(&s, &at(0.0, 0.0, 0.0), &[], &[]);
            assert_eq!(answer(&j), "yes", "{f}");
            let mut own: Solid = ground();
            block(&mut own, [-2.0, -1.0, -2.0], [2.0, 4.0, 2.0], f, ME);
            assert_eq!(answer(&buried(&own, &at(0.0, 0.0, 0.0), &[], &[])), "no", "{f}");
            assert_eq!(answer(&buried(&s, &at(6.0, 0.0, 0.0), &[], &[])), "no", "{f}");
        }
        let mut s: Solid = ground();
        block(&mut s, [-2.0, -1.0, -2.0], [2.0, 4.0, 2.0], SOLID | MOVES, 9);
        assert!(buried(&s, &at(0.0, 0.0, 0.0), &[], &[]).get("why").and_then(Json::as_str).unwrap().contains("moving, invisible"));
        let mut s: Solid = ground();
        roof(&mut s, 5.0, 3.0);
        assert_eq!(answer(&buried(&s, &at(0.0, 0.0, 0.0), &[], &[])), "no");
        let mut s: Solid = ground();
        flat(&mut s, 5.0, 0.0, SOLID);
        block(&mut s, [-1.0, 0.5, -1.0], [1.0, 2.0, 1.0], SOLID, 9);
        assert_eq!(answer(&buried(&s, &at(0.0, 0.0, 0.0), &[], &[])), "yes");
    }

    fn thing(hash: u64, actor: &str, x: f64) -> Target {
        Target { hash, actor: actor.into(), at: [x, 0.0, 0.0], ..Target::default() }
    }

    #[test]
    fn only_a_guard_area_or_a_chest_beside_a_chest_is_a_twin_and_anything_close_is_at_the_spot() {
        let all: Vec<Target> = vec![thing(1, "Obj_TBox_A_01", 0.0), thing(2, "DropKeepAwayArea_TBox_A_01", 0.1), thing(3, "Obj_TBox_A_02", 0.2), thing(4, "FldObj_AirWall_Player_Unridable", 0.1), thing(5, "DropKeepAwayArea_TBox_A_01", 1.0), thing(6, "Obj_Pot_A_01", 0.0)];
        assert_eq!(twins(&all, &all[0]), vec![2, 3]);
        assert_eq!(twins(&all, &all[5]), vec![2]);
        assert_eq!(at_spot(&all, &all[0]), vec![2, 3, 4, 6]);
    }

    #[test]
    fn a_check_less_than_half_a_metre_behind_a_wall_face_is_not_read_never_no() {
        let mut s: Solid = ground();
        quad(&mut s, [[-0.15, 0.0, -3.0], [-0.15, 0.0, 3.0], [-0.15, 3.0, 3.0], [-0.15, 3.0, -3.0]], SOLID, 9);
        quad(&mut s, [[0.15, 0.0, -3.0], [0.15, 3.0, -3.0], [0.15, 3.0, 3.0], [0.15, 0.0, 3.0]], SOLID, 9);
        let j: Json = buried(&s, &at(0.0, 0.0, 0.0), &[], &[]);
        assert_eq!(answer(&j), "not_read");
        assert!(j.get("why").and_then(Json::as_str).unwrap().contains("look alike"));
        assert_eq!(answer(&buried(&s, &at(0.0, 0.0, 0.0), &[9], &[])), "no");
        assert_eq!(answer(&buried(&s, &at(0.0, 0.0, 0.0), &[], &[9])), "not_read");
        assert_eq!(answer(&buried(&s, &at(0.0, 0.0, 0.0), &[], &[8])), "not_read");
        let mut thick: Solid = ground();
        block(&mut thick, [-2.0, -1.0, -2.0], [2.0, 4.0, 2.0], SOLID, 9);
        assert_eq!(answer(&buried(&thick, &at(0.0, 0.0, 0.0), &[], &[])), "yes");
        assert_eq!(answer(&buried(&thick, &at(0.0, 0.0, 0.0), &[], &[8])), "yes");
    }

    #[test]
    fn outside_is_no_collision_above_or_below() {
        let s: Solid = ground();
        assert_eq!(answer(&outside(&s, &at(0.0, 0.0, 0.0))), "no");
        assert_eq!(answer(&outside(&s, &at(0.0, 99.0, 0.0))), "no");
        assert_eq!(answer(&outside(&s, &at(70.0, 0.0, 0.0))), "yes");
    }

    #[test]
    fn a_place_to_stand_with_a_line_gives_both_answers_and_its_distance() {
        let s: Solid = ground();
        let v: Vec<Json> = collision(&scene(&s), &at(0.0, 0.0, 0.0)).into_iter().map(|x| x.1).collect();
        assert_eq!((answer(&v[4]), answer(&v[5])), ("no".to_string(), "yes".to_string()));
        assert_eq!(v[4].get("radius").and_then(Json::as_f64), Some(6.0));
        assert_eq!((v[5].get("distance").and_then(Json::as_f64), v[5].get("clear").and_then(Json::as_bool)), (Some(1.0), Some(true)));
        assert_eq!(v[5].get("height_difference").and_then(Json::as_f64), Some(0.0));
        let mut up: Solid = Solid::default();
        flat(&mut up, 60.0, 0.0, SOLID);
        let high: Vec<Json> = collision(&scene(&up), &at(0.0, 2.5, 0.0)).into_iter().map(|x| x.1).collect();
        assert_eq!(answer(&high[0]), "no");
        assert_eq!(high[5].get("height_difference").and_then(Json::as_f64), Some(-2.5));
    }

    #[test]
    fn walled_in_when_every_place_is_behind_a_wall_or_there_is_no_place() {
        let mut s: Solid = ground();
        for (lo, hi) in [([-1.7f32, 0.0, -1.4], [1.7f32, 3.0, -1.2]), ([-1.7, 0.0, 1.2], [1.7, 3.0, 1.4]), ([-1.4, 0.0, -1.4], [-1.2, 3.0, 1.4]), ([1.2, 0.0, -1.4], [1.4, 3.0, 1.4])] {
            cube(&mut s, lo, hi, 9);
        }
        let v: Vec<Json> = collision(&scene(&s), &at(0.0, 0.0, 0.0)).into_iter().map(|x| x.1).collect();
        assert_eq!(answer(&v[4]), "yes", "{}", v[4]);
        assert!(v[4].get("why").and_then(Json::as_str).unwrap().contains("between"));
        assert_eq!((answer(&v[5]), v[5].get("clear").and_then(Json::as_bool)), ("yes".to_string(), Some(false)));
        let mut s: Solid = Solid::default();
        flat(&mut s, 0.3, 0.0, SOLID);
        let v: Vec<Json> = collision(&scene(&s), &at(0.0, 0.0, 0.0)).into_iter().map(|x| x.1).collect();
        assert_eq!((answer(&v[4]), answer(&v[5])), ("yes".to_string(), "no".to_string()));
    }

    #[test]
    fn a_map_whose_collision_was_not_read_is_not_read_and_never_no_floor() {
        let s: Solid = Solid::default();
        let v: Vec<(&'static str, String)> = read(&s, &at(0.0, 0.0, 0.0));
        assert_eq!(v.len(), 6);
        assert!(v.iter().all(|x| x.1 == "not_read"), "{v:?}");
        let mut lostone: Solid = ground();
        lostone.lost.push(Some([-10.0, -10.0, 10.0, 10.0]));
        assert!(read(&lostone, &at(0.0, 0.0, 0.0)).iter().all(|x| x.1 == "not_read"));
        assert_eq!(got(&read(&lostone, &at(30.0, 0.0, 0.0)), "floor"), "yes");
        let mut whole: Solid = ground();
        whole.lost.push(None);
        assert!(read(&whole, &at(30.0, 0.0, 0.0)).iter().all(|x| x.1 == "not_read"));
    }

    #[test]
    fn the_walk_mesh_gives_on_or_the_distance_and_its_patch() {
        let n: Nav = Nav::build(&[plan(0.0, 20.0), plan(100.0, 5.0)]);
        let on: Mesh = mesh(Some(&n), [0.0, 0.2, 0.0]);
        assert_eq!((answer(&on.fact), on.fact.get("distance").and_then(Json::as_f64)), ("yes".to_string(), Some(0.2)));
        let up: Mesh = mesh(Some(&n), [0.0, 3.0, 0.0]);
        assert_eq!((answer(&up.fact), up.fact.get("distance").and_then(Json::as_f64)), ("no".to_string(), Some(3.0)));
        let off: Mesh = mesh(Some(&n), [25.0, 0.0, 0.0]);
        assert_eq!((answer(&off.fact), off.fact.get("distance").and_then(Json::as_f64)), ("no".to_string(), Some(5.0)));
        let far: Mesh = mesh(Some(&n), [100.0, 0.0, 0.0]);
        assert_ne!(on.id, far.id);
        assert_eq!(off.id, on.id);
        assert_eq!(on.patch.get("area").and_then(Json::as_f64), Some(1600.0));
        assert_eq!(off.patch.get("of").and_then(Json::as_str), Some("the nearest face"));
        let none: Mesh = mesh(None, [0.0; 3]);
        assert_eq!((answer(&none.fact), none.id), ("not_read".to_string(), None));
    }
}
