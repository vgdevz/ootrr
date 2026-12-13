use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::f64::consts::{FRAC_PI_2, TAU};

use ootrr_core::difficulty::ground::Ground as Nav;
use ootrr_core::rng::Rng;

use crate::body::{HIDDEN, MOVES, VOID, YES};
use crate::mat::{V3, add, cross, dot, len, mul, sub};
use crate::rules::{Body, LAYER, LINK, Place, REACH, SHAFT, STEP, Span, around, block, ground, judge, shaft, slope_of};
use crate::shape::Tri64;
use crate::solid::{Hit, Solid, unit};
use crate::target::Target;

pub const FRONT: [f64; 5] = [1.5, 1.25, 1.75, 1.0, 2.0];
const AROUND: [f64; 7] = [1.5, 2.0, 1.0, 2.5, 3.0, 4.0, 6.0];
const SIDES: usize = 16;
const SOLID_STARTS: [&str; 3] = ["Obj_", "Npc_", "Enemy_"];
const HOLLOW: [&str; 9] = ["Fragment", "Area", "Counter", "Detect", "Forbid", "WaterPlane", "Invisible", "AirWall", "Gimmick"];
const DEPTH: f64 = 0.7;
const NIGH: f64 = 0.45;
const TOUCH: f64 = 0.5;
const ELBOW: f64 = 0.6;
const EYES: f64 = 1.0;
const SHORT: f64 = 0.1;
const LEVEL: Span = Span { up: 1.0, down: 1.0 };
const UNDER: Span = Span { up: 1.5, down: 8.0 };
const WALL_LEAN: f64 = 15.0;
const WALL_BUMP: f64 = 0.35;
const WALL_TURN: f64 = 25.0;
const WALL_STAND: f64 = 1.0;
const GRAIN: u64 = 1 << 30;
const PATCH_MIN: f64 = 50.0;
const PASSES: usize = 20;
const TWO_OPT_MOST: usize = 1500;
const CLOSE: f64 = 40.0;
const ANCHORS: [&str; 8] = ["Obj_TBox", "Npc_", "Enemy_", "Obj_Pot", "Obj_SignBoard", "Obj_GossipStone", "Obj_LiftRock", "Obj_Door"];
const CROWD: &str = "another actor stands there";
const BETWEEN: &str = "something is between it and Link";
pub const OFF: &str = "off the walk mesh";
pub const OUTSIDE: &str = "no chest, pot, person or enemy of the map stands on that ground";

pub struct Scene<'a> {
    pub solid: &'a Solid,
    pub nav: Option<&'a Nav>,
    pub things: &'a [Target],
    pub play: Option<&'a Play>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stand {
    pub place: Place,
    pub facing: V3,
    pub dist: f64,
    pub between: Option<Blocker>,
    pub clear: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wall {
    pub at: V3,
    pub normal: V3,
    pub up: f64,
    pub of: u64,
    pub moves: bool,
    pub stand: Place,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ease {
    pub blind: bool,
    pub any_floor: bool,
}

pub struct Sort {
    pub radius: f64,
    pub low: f64,
    pub high: f64,
    pub depth: f64,
    pub moving: bool,
}

pub struct Disc {
    pub at: V3,
    pub within: f64,
}

pub fn share(rng: &mut Rng) -> f64 {
    rng.below(GRAIN) as f64 / GRAIN as f64
}

#[derive(Clone, Debug, PartialEq)]
pub struct Blocker {
    pub of: u64,
    pub actor: String,
    pub far: f64,
}

impl Blocker {
    fn name(&self) -> String {
        match (self.of, self.actor.as_str()) {
            (0, "") => "the map's own ground or wall".to_string(),
            (h, "") => format!("the actor {h}"),
            (h, a) => format!("{a} {h}"),
        }
    }
}

pub fn named(things: &[Target], of: u64, far: f64) -> Blocker {
    let actor: String = things.iter().find(|t| of != 0 && t.hash == of).map(|t| t.actor.clone()).unwrap_or_default();
    Blocker { of, actor, far }
}

pub fn blocker(sc: &Scene, b: &Body, p: V3, span: Span, why: &str, skip: u64) -> Option<Blocker> {
    if why != CROWD {
        return block(sc.solid, b, p, span, why).map(|x| named(sc.things, x.of, x.far));
    }
    let at: V3 = ground(sc.solid, p, span, b.skip, b.free)?.at;
    crowd(sc, b, at, skip).map(|t| Blocker { of: t.hash, actor: t.actor.clone(), far: (t.at[0] - at[0]).hypot(t.at[2] - at[2]) })
}

pub fn told(why: &str, by: &Option<Blocker>) -> String {
    by.as_ref().map(|b| format!("{why} ({}, {:.2} away)", b.name(), b.far)).unwrap_or_else(|| why.to_string())
}

pub fn crowded(sc: &Scene, b: &Body, at: V3, skip: u64) -> bool {
    crowd(sc, b, at, skip).is_some()
}

fn crowd<'a>(sc: &Scene<'a>, b: &Body, at: V3, skip: u64) -> Option<&'a Target> {
    let side = |t: &Target| (t.at[0] - at[0]).hypot(t.at[2] - at[2]);
    let there = |t: &&Target| {
        t.hash != skip
            && !sc.solid.has(t.hash)
            && !HOLLOW.iter().any(|h| t.actor.contains(h))
            && SOLID_STARTS.iter().any(|s| t.actor.starts_with(s))
            && side(t) < b.radius + ELBOW + t.reach
            && t.at[1] > at[1] - 1.0
            && t.at[1] < at[1] + b.height
    };
    sc.things.iter().filter(there).min_by(|a, b| side(a).total_cmp(&side(b)))
}

fn level(v: V3) -> V3 {
    unit([v[0], 0.0, v[2]])
}

fn between(s: &Solid, at: V3, t: &Target, part: &[u64]) -> Option<Hit> {
    let eye: V3 = add(at, [0.0, EYES, 0.0]);
    let to: V3 = sub(add(t.at, [0.0, 0.5, 0.0]), eye);
    let own: Vec<u64> = s.skips(t.hash, 0);
    let part: Vec<u64> = part.iter().copied().chain(own.iter().copied()).collect();
    let look = |short: f64, skip: &[u64]| s.ray(eye, unit(to), (len(to) - short).max(0.0), skip);
    look(DEPTH, &own).or_else(|| look(NIGH, &part))
}

fn part_of(things: &[Target], t: &Target) -> Vec<u64> {
    things.iter().filter(|x| far(x.at, t.at) <= TOUCH).map(|x| x.hash).chain([t.hash]).filter(|h| *h != 0).collect()
}

fn stand_at(sc: &Scene, b: &Body, t: &Target, dir: V3, dist: f64, span: Span) -> Result<Stand, &'static str> {
    let p: V3 = add(t.at, mul(dir, dist));
    let place: Place = judge(sc.solid, sc.nav, b, p, span)?;
    if crowded(sc, b, place.at, t.hash) {
        return Err(CROWD);
    }
    let hit: Option<Hit> = between(sc.solid, place.at, t, &part_of(sc.things, t));
    Ok(Stand { facing: mul(dir, -1.0), dist, between: hit.map(|h| named(sc.things, h.of, h.far)), clear: hit.is_none(), place })
}

pub const STANDS: [f64; 7] = [1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 6.0];

pub fn stands(sc: &Scene, b: &Body, t: &Target) -> (Option<Stand>, Option<Stand>) {
    let mut first: Option<Stand> = None;
    for d in STANDS {
        for k in 0..SIDES {
            if let Ok(s) = stand_at(sc, b, t, around(k, SIDES), d, UNDER) {
                first = first.or(Some(s.clone()));
                if s.clear {
                    return (first, Some(s));
                }
            }
        }
    }
    (first, None)
}

pub fn front(sc: &Scene, b: &Body, t: &Target, dists: &[f64]) -> Result<Stand, String> {
    let b: &Body = &Body { free: t.hash, ..b.clone() };
    let dir: V3 = level(t.forward());
    if len(dir) < 0.5 {
        return Err("it faces straight up or down".to_string());
    }
    let mut why: Vec<String> = Vec::new();
    for d in dists {
        match stand_at(sc, b, t, dir, *d, LEVEL) {
            Ok(s) if s.clear => return Ok(s),
            Ok(s) => why.push(format!("{d} in front: {}", told(BETWEEN, &s.between))),
            Err(e) => why.push(format!("{d} in front: {}", told(e, &blocker(sc, b, add(t.at, mul(dir, *d)), LEVEL, e, t.hash)))),
        }
    }
    Err(why.join(", "))
}

fn unused(sc: &Scene, p: &Place) -> Option<&'static str> {
    if p.nav == Some(false) {
        return Some(OFF);
    }
    sc.play.filter(|x| !x.holds(p)).map(|_| OUTSIDE)
}

pub fn beside(sc: &Scene, b: &Body, t: &Target, from: Option<V3>, ease: Ease) -> Result<Stand, String> {
    let b: &Body = &Body { free: t.hash, ..b.clone() };
    let start: V3 = level(from.map(|f| sub(f, t.at)).unwrap_or_else(|| t.forward()));
    let turn: f64 = start[0].atan2(start[2]);
    let mut why: BM<(&'static str, u64), (usize, Option<Blocker>)> = BM::new();
    let mut dim: Option<Stand> = None;
    let mut off: Option<Stand> = None;
    for d in AROUND {
        for k in 0..SIDES {
            let half: f64 = k.div_ceil(2) as f64 * if k % 2 == 0 { 1.0 } else { -1.0 };
            let a: f64 = turn + half * TAU / SIDES as f64;
            let dir: V3 = [a.sin(), 0.0, a.cos()];
            let (e, by): (&'static str, Option<Blocker>) = match stand_at(sc, b, t, dir, d, UNDER) {
                Ok(s) => match (unused(sc, &s.place), s.clear) {
                    (None, true) => return Ok(s),
                    (Some(e), true) => {
                        off = off.or(Some(s).filter(|_| ease.any_floor));
                        (e, None)
                    }
                    (e, false) => {
                        let by: Option<Blocker> = s.between.clone();
                        dim = dim.or(Some(s).filter(|_| ease.blind && (ease.any_floor || e.is_none())));
                        (BETWEEN, by)
                    }
                },
                Err(e) => (e, blocker(sc, b, add(t.at, mul(dir, d)), UNDER, e, t.hash)),
            };
            let row: &mut (usize, Option<Blocker>) = why.entry((e, by.as_ref().map(|b| b.of).unwrap_or(0))).or_default();
            row.0 += 1;
            if row.1.as_ref().is_none_or(|o| by.as_ref().is_some_and(|b| b.far < o.far)) {
                row.1 = by;
            }
        }
    }
    off.or(dim).ok_or_else(|| why.iter().map(|((w, _), (n, by))| format!("{} ({n} of {} spots tried)", told(w, by), SIDES * AROUND.len())).collect::<Vec<String>>().join(", "))
}

fn face(flags: u16, moving: bool) -> Result<(), &'static str> {
    if flags & YES == 0 || flags & (HIDDEN | VOID) != 0 {
        return Err("the wall is invisible or isn't known to stop Link");
    }
    if flags & MOVES != 0 && !moving {
        return Err("the wall moves or is switched");
    }
    Ok(())
}

pub fn wall(sc: &Scene, w: &Sort, from: V3, dir: V3) -> Result<Wall, &'static str> {
    if let Some(why) = sc.solid.gap(from[0], from[2], 0.0) {
        return Err(why);
    }
    let h: Hit = sc.solid.ray(from, dir, REACH, &[]).ok_or("no wall in that direction")?;
    face(h.flags, w.moving)?;
    if dot(h.normal, dir) >= 0.0 {
        return Err("the wall is seen from its back");
    }
    if (slope_of(h.normal) - 90.0).abs() > WALL_LEAN {
        return Err("the wall leans too far");
    }
    let n: V3 = h.normal;
    let side: V3 = unit(cross([0.0, 1.0, 0.0], n));
    let up: V3 = cross(n, side);
    let off: f64 = w.depth.max(WALL_STAND);
    let mut moves: bool = h.flags & MOVES != 0;
    for k in 0..=8 {
        let a: f64 = k as f64 * FRAC_PI_2 / 2.0;
        let r: f64 = if k == 8 { 0.0 } else { w.radius };
        let p: V3 = add(add(h.at, mul(side, r * a.cos())), mul(up, r * a.sin()));
        let Some(x) = sc.solid.ray(add(p, mul(n, off)), mul(n, -1.0), off + WALL_BUMP, &[]) else {
            return Err("the wall ends within the radius");
        };
        face(x.flags, w.moving)?;
        if x.far < off - WALL_BUMP {
            return Err("something stands before the wall or the wall isn't flat");
        }
        if dot(x.normal, n) < WALL_TURN.to_radians().cos() {
            return Err("the wall isn't flat within the radius");
        }
        moves |= x.flags & MOVES != 0;
    }
    let foot: V3 = add(h.at, mul(level(n), WALL_STAND));
    let stand: Place = judge(sc.solid, sc.nav, &Body { moving: w.moving, ..LINK }, foot, Span { up: -w.low.max(0.0), down: w.high })?;
    let high: f64 = h.at[1] - stand.at[1];
    if high < w.low {
        return Err("not at the height asked for");
    }
    let under: Option<f64> = sc.solid.floors(foot[0], foot[2]).iter().map(|f| f.at[1]).filter(|y| *y <= h.at[1]).max_by(f64::total_cmp);
    if under.is_none_or(|y| (y - stand.at[1]).abs() > LAYER) {
        return Err("another floor is nearer below it");
    }
    let eye: V3 = add(stand.at, [0.0, EYES, 0.0]);
    let to: V3 = sub(h.at, eye);
    if sc.solid.ray(eye, unit(to), (len(to) - SHORT).max(0.0), &[]).is_some() {
        return Err("Link doesn't see it from the place before it");
    }
    Ok(Wall { at: h.at, normal: n, up: high, of: h.of, moves, stand })
}

pub fn wall_by(s: &Solid, at: V3, skip: u64) -> Option<Hit> {
    let own: Vec<u64> = s.skips(skip, 0);
    (0..SIDES * 2)
        .filter_map(|k| {
            let d: V3 = around(k, SIDES * 2);
            s.ray(add(at, d), mul(d, -1.0), 1.0 + WALL_STAND, &own).filter(|h| dot(h.normal, d) > 0.5)
        })
        .min_by(|a, b| far(a.at, at).total_cmp(&far(b.at, at)))
}

pub struct Play {
    held: BS<u32>,
    anchors: Vec<V3>,
    sums: Vec<(f64, usize)>,
}

impl Play {
    pub fn of(nav: Option<&Nav>, things: &[Target]) -> Play {
        let anchors: Vec<V3> = things.iter().filter(|t| ANCHORS.iter().any(|a| t.actor.starts_with(a))).map(|t| t.at).collect();
        let Some(n) = nav else {
            return Play { held: BS::new(), anchors, sums: Vec::new() };
        };
        let under = |p: &V3| n.floor_near(p[0] as f32, p[1] as f32, p[2] as f32, UNDER.up as f32, UNDER.up as f32);
        let held: BS<u32> = anchors.iter().filter_map(under).filter_map(|x| n.faces.get(x.1 as usize)).map(|f| f.patch).collect();
        let mut sums: Vec<(f64, usize)> = Vec::new();
        let mut all: f64 = 0.0;
        for (i, f) in n.faces.iter().enumerate() {
            if f.pts.len() >= 3 && held.contains(&f.patch) && n.patch_of(i as u32) as f64 >= PATCH_MIN {
                all += f.area as f64;
                sums.push((all, i));
            }
        }
        Play { held, anchors, sums }
    }

    pub fn holds(&self, p: &Place) -> bool {
        match (p.nav, p.part) {
            (_, Some(k)) => self.held.contains(&k),
            (Some(_), None) => false,
            (None, None) => self.anchors.iter().any(|a| far(*a, p.at) <= CLOSE),
        }
    }

    pub fn draw(&self, nav: &Nav, rng: &mut Rng) -> Option<V3> {
        let at: f64 = share(rng) * self.sums.last()?.0;
        let k: usize = self.sums.partition_point(|x| x.0 < at).min(self.sums.len() - 1);
        Some(nav.point_in(self.sums[k].1, rng).map(|x| x as f64))
    }
}

pub fn draw_in(d: &Disc, solid: &Solid, rng: &mut Rng) -> Option<V3> {
    let (r, a): (f64, f64) = (d.within * share(rng).sqrt(), share(rng) * TAU);
    let (x, z): (f64, f64) = (d.at[0] + r * a.sin(), d.at[2] + r * a.cos());
    let all: Vec<Hit> = solid.floors(x, z).into_iter().filter(|h| (h.at[1] - d.at[1]).abs() <= d.within).collect();
    let k: usize = rng.below(all.len() as u64) as usize;
    all.get(k).map(|h| h.at)
}

pub struct Areas {
    sums: Vec<(f64, usize)>,
}

impl Areas {
    pub fn of(s: &Solid, slope: f64) -> Areas {
        let least: f64 = slope.to_radians().cos();
        let mut sums: Vec<(f64, usize)> = Vec::new();
        let mut all: f64 = 0.0;
        for i in 0..s.len() {
            let (t, n, f): (Tri64, V3, u16) = s.tri(i);
            if f & YES != 0 && f & (HIDDEN | VOID) == 0 && n[1] >= least {
                all += len(cross(sub(t[1], t[0]), sub(t[2], t[0]))) / 2.0;
                sums.push((all, i));
            }
        }
        Areas { sums }
    }

    pub fn draw(&self, s: &Solid, rng: &mut Rng) -> Option<V3> {
        let at: f64 = share(rng) * self.sums.last()?.0;
        let k: usize = self.sums.partition_point(|x| x.0 < at).min(self.sums.len() - 1);
        let (t, _, _): (Tri64, V3, u16) = s.tri(self.sums[k].1);
        let (mut u, mut v): (f64, f64) = (share(rng), share(rng));
        if u + v > 1.0 {
            (u, v) = (1.0 - u, 1.0 - v);
        }
        Some(add(t[0], add(mul(sub(t[1], t[0]), u), mul(sub(t[2], t[0]), v))))
    }
}

pub fn fits(sc: &Scene, b: &Body, p: V3, must_nav: bool) -> Result<Place, &'static str> {
    let got: Place = judge(sc.solid, sc.nav, b, p, Span { up: 1.5, down: 1.5 })?;
    if must_nav && got.nav == Some(false) {
        return Err(OFF);
    }
    if must_nav && sc.play.is_some_and(|p| !p.holds(&got)) {
        return Err(OUTSIDE);
    }
    if crowded(sc, b, got.at, 0) {
        return Err(CROWD);
    }
    Ok(got)
}

pub const OVER_DROP: &str = "the first floor below is farther down than the drop";

pub struct Landing {
    pub place: Place,
    pub dropped: f64,
}

pub fn lands(sc: &Scene, b: &Body, p: V3, must_nav: bool, drop: f64) -> Result<Landing, (&'static str, V3)> {
    let first: Option<Hit> = if drop > 0.0 { sc.solid.floors(p[0], p[2]).into_iter().filter(|h| !sc.solid.gone(h.of, b.skip, b.free) && h.at[1] <= p[1] + STEP && h.at[1] >= p[1] - drop).max_by(|a, c| a.at[1].total_cmp(&c.at[1])) } else { None };
    let at: V3 = first.map(|h| [p[0], h.at[1], p[2]]).unwrap_or(p);
    let place: Place = fits(sc, b, at, must_nav).map_err(|e| (e, at))?;
    let dropped: f64 = (p[1] - place.at[1]).max(0.0);
    if drop > 0.0 && dropped > drop + 1e-6 {
        return Err((OVER_DROP, at));
    }
    if drop > 0.0 && dropped > 0.0 && shaft(sc.solid, b, place.at, dropped) {
        return Err((SHAFT, at));
    }
    Ok(Landing { place, dropped })
}

pub fn away(dir: usize) -> V3 {
    around(dir, SIDES)
}

fn far(a: V3, b: V3) -> f64 {
    len(sub(a, b))
}

fn passes(n: usize) -> usize {
    if n <= TWO_OPT_MOST { PASSES } else { 0 }
}

pub fn order(p: &[V3]) -> Vec<usize> {
    let mut left: Vec<usize> = (1..p.len()).collect();
    let mut out: Vec<usize> = if p.is_empty() { Vec::new() } else { vec![0] };
    while let Some(k) = (0..left.len()).min_by(|a, b| far(p[out[out.len() - 1]], p[left[*a]]).total_cmp(&far(p[out[out.len() - 1]], p[left[*b]]))) {
        out.push(left.remove(k));
    }
    for _ in 0..passes(out.len()) {
        let mut better: bool = false;
        for i in 1..out.len() {
            for j in i + 1..out.len() {
                let end = |a: usize, b: usize| far(p[out[a]], p[out[b]]);
                let now: f64 = end(i - 1, i) + if j + 1 < out.len() { end(j, j + 1) } else { 0.0 };
                let new: f64 = end(i - 1, j) + if j + 1 < out.len() { end(i, j + 1) } else { 0.0 };
                if new + 1e-9 < now {
                    out[i..=j].reverse();
                    better = true;
                }
            }
        }
        if !better {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::UNKNOWN;
    use crate::rules::made::{block as body, cube, floor, quad};
    use ootrr_core::difficulty::ground::Mesh;

    fn walk(p: &[V3], order: &[usize]) -> f64 {
        order.windows(2).map(|w| far(p[w[0]], p[w[1]])).sum()
    }

    fn chest(x: f64, z: f64, turn: f64) -> Target {
        Target { hash: 9, actor: "Obj_TBox_A".into(), at: [x, 0.0, z], turn: [0.0, turn, 0.0], ..Target::default() }
    }

    fn plain() -> Solid {
        let mut s: Solid = Solid::default();
        floor(&mut s, 30.0, 0.0, YES);
        s
    }

    fn sc(s: &Solid) -> Scene<'_> {
        Scene { solid: s, nav: None, things: &[], play: None }
    }

    #[test]
    fn link_stands_before_the_chest_and_looks_at_it() {
        let s: Solid = plain();
        let mut t: Target = chest(2.0, 3.0, FRAC_PI_2);
        let got: Stand = front(&sc(&s), &LINK, &t, &FRONT).unwrap();
        assert!(far(got.place.at, [3.5, 0.0, 3.0]) < 1e-9, "{got:?}");
        assert!(far(got.facing, [-1.0, 0.0, 0.0]) < 1e-9 && got.dist == 1.5 && got.clear);
        t.turn = [FRAC_PI_2, 0.0, 0.0];
        assert!(front(&sc(&s), &LINK, &t, &FRONT).is_err());
    }

    #[test]
    fn a_chest_that_faces_a_wall_is_refused_and_one_with_its_back_to_it_is_not() {
        let mut s: Solid = plain();
        cube(&mut s, [3.2, -1.0, -5.0], [5.0, 5.0, 5.0], 3);
        assert!(front(&sc(&s), &LINK, &chest(2.2, 0.0, FRAC_PI_2), &FRONT).unwrap_err().contains("within the radius"));
        assert!(front(&sc(&s), &LINK, &chest(2.2, 0.0, -FRAC_PI_2), &FRONT).is_ok());
    }

    #[test]
    fn a_thin_wall_between_the_chest_and_link_is_refused_but_the_chest_s_own_is_not() {
        for (of, ok) in [(3u64, false), (9, true)] {
            let mut s: Solid = plain();
            cube(&mut s, [0.75, -1.0, -5.0], [0.8, 5.0, 5.0], of);
            assert_eq!(front(&sc(&s), &LINK, &chest(0.0, 0.0, FRAC_PI_2), &[1.5]).is_ok(), ok);
        }
    }

    #[test]
    fn the_thing_the_target_lies_on_or_in_is_not_between() {
        for (at, x, ok) in [(0.3, 0.55, true), (0.9, 0.55, false), (0.3, 0.75, false)] {
            let mut s: Solid = plain();
            cube(&mut s, [x, -1.0, -5.0], [x + 0.05, 5.0, 5.0], 3);
            let other: [Target; 1] = [Target { hash: 3, actor: "Obj_TBoxPedestal_A".into(), at: [at, 0.0, 0.0], ..Target::default() }];
            let scene: Scene = Scene { solid: &s, nav: None, things: &other, play: None };
            assert_eq!(front(&scene, &LINK, &chest(0.0, 0.0, FRAC_PI_2), &[1.5]).is_ok(), ok, "{at} {x}");
        }
        for (x, ok) in [(0.35f32, true), (0.48, false), (0.55, false), (0.6, false)] {
            let mut s: Solid = plain();
            cube(&mut s, [x, -1.0, -5.0], [x + 0.05, 5.0, 5.0], 3);
            assert_eq!(front(&sc(&s), &LINK, &chest(0.0, 0.0, FRAC_PI_2), &FRONT).is_ok(), ok, "{x}");
        }
    }

    #[test]
    fn a_chest_at_the_edge_of_a_drop_is_refused() {
        let mut s: Solid = Solid::default();
        floor(&mut s, 2.0, 0.0, YES);
        assert!(front(&sc(&s), &LINK, &chest(1.5, 0.0, FRAC_PI_2), &FRONT).is_err());
        assert!(front(&sc(&s), &LINK, &chest(1.0, 0.0, -FRAC_PI_2), &FRONT).is_ok());
    }

    #[test]
    fn a_nearer_spot_is_taken_when_the_usual_one_does_not_fit() {
        let mut s: Solid = plain();
        cube(&mut s, [3.8, -1.0, -5.0], [5.0, 5.0, 5.0], 3);
        assert_eq!(front(&sc(&s), &LINK, &chest(2.0, 0.0, FRAC_PI_2), &FRONT).unwrap().dist, 1.25);
    }

    #[test]
    fn a_place_where_another_actor_stands_is_refused() {
        let s: Solid = plain();
        let pot = |n: &str, y: f64| [Target { hash: 5, actor: n.into(), at: [1.5, y, 0.0], ..Target::default() }];
        for (t, ok) in [(pot("Obj_Pot", 0.0), false), (pot("Area_Pot", 0.0), true), (pot("Set_Pot", 0.0), true), (pot("Npc_Pot", 5.0), true), (pot("Npc_Pot", -2.0), true)] {
            let scene: Scene = Scene { solid: &s, nav: None, things: &t, play: None };
            assert_eq!(front(&scene, &LINK, &chest(0.0, 0.0, FRAC_PI_2), &[1.5]).is_ok(), ok);
            assert_eq!(fits(&scene, &LINK, [1.5, 0.0, 0.0], false).is_ok(), ok);
            assert!(!crowded(&scene, &LINK, [1.5, 0.0, 0.0], 5));
        }
    }

    #[test]
    fn a_refusal_names_what_is_in_the_way() {
        let mut s: Solid = plain();
        cube(&mut s, [2.2, -1.0, -9.0], [3.0, 5.0, 9.0], 3);
        cube(&mut s, [-2.0, -1.0, -9.0], [-1.6, 5.0, 9.0], 0);
        let pot = |hash: u64, x: f64| Target { hash, actor: "Obj_Pot_A".into(), at: [x, 0.0, 0.0], ..Target::default() };
        let t: [Target; 3] = [Target { hash: 3, actor: "Obj_Gate".into(), at: [2.5, 0.0, 0.0], ..Target::default() }, pot(4, 0.5), pot(5, 0.2)];
        let scene: Scene = Scene { solid: &s, nav: None, things: &t, play: None };
        let told_at = |p: V3| {
            let why: &str = fits(&scene, &LINK, p, false).unwrap_err();
            told(why, &blocker(&scene, &LINK, p, LEVEL, why, 0))
        };
        assert_eq!(told_at([0.0, 0.3, 0.0]), "another actor stands there (Obj_Pot_A 5, 0.20 away)");
        assert_eq!(told_at([1.85, 0.0, 3.0]), "a wall or ceiling is within the radius (Obj_Gate 3, 0.35 away)");
        assert_eq!(told_at([-1.3, 0.0, 3.0]), "a wall or ceiling is within the radius (the map's own ground or wall, 0.30 away)");
        assert_eq!(told_at([50.0, 0.0, 0.0]), "no ground there");
        let none: [Target; 1] = [Target { hash: 0, ..pot(0, 0.0) }];
        assert!(named(&none, 0, 1.0).actor.is_empty());
        assert!(named(&t, 0, 1.0).actor.is_empty() && named(&t, 77, 1.0).name() == "the actor 77");
    }

    #[test]
    fn before_and_beside_a_thing_the_refusals_name_what_is_in_the_way() {
        let mut s: Solid = plain();
        cube(&mut s, [3.2, -1.0, -5.0], [5.0, 5.0, 5.0], 3);
        let t: [Target; 2] = [Target { hash: 3, actor: "Obj_Gate".into(), ..chest(4.0, 0.0, 0.0) }, Target { hash: 5, actor: "Obj_Pot_A".into(), ..chest(3.2, 0.0, 0.0) }];
        let scene: Scene = Scene { solid: &s, nav: None, things: &t, play: None };
        let why: String = front(&scene, &LINK, &chest(1.4, 0.0, FRAC_PI_2), &[1.0, 1.5]).unwrap_err();
        assert_eq!(why, "1 in front: another actor stands there (Obj_Pot_A 5, 0.80 away), 1.5 in front: a wall or ceiling is within the radius (Obj_Gate 3, 0.30 away)");
        let mut s: Solid = plain();
        cube(&mut s, [-9.0, 1.5, -9.0], [9.0, 1.9, 9.0], 3);
        let scene: Scene = Scene { solid: &s, nav: None, things: &t, play: None };
        assert_eq!(beside(&scene, &LINK, &chest(0.0, 0.0, 0.0), None, Ease::default()).unwrap_err(), "no head room (Obj_Gate 3, 1.50 away) (112 of 112 spots tried)");
        let mut s: Solid = plain();
        cube(&mut s, [0.75, -1.0, -5.0], [0.8, 5.0, 5.0], 3);
        let scene: Scene = Scene { solid: &s, nav: None, things: &t, play: None };
        let why: String = front(&scene, &LINK, &chest(0.0, 0.0, FRAC_PI_2), &[1.5]).unwrap_err();
        assert!(why.starts_with("1.5 in front: something is between it and Link (Obj_Gate 3, 0."), "{why}");
    }

    #[test]
    fn where_the_collision_was_not_read_every_search_says_so() {
        let mut s: Solid = plain();
        s.lost.push(Some([-30.0, -30.0, 30.0, 30.0]));
        let why: &str = "the collision of this tile can't be read";
        assert_eq!(fits(&sc(&s), &LINK, [0.0; 3], false), Err(why));
        assert_eq!(wall(&sc(&s), &SPIDER, [0.0, 3.0, 0.0], [1.0, 0.0, 0.0]), Err(why));
        assert!(front(&sc(&s), &LINK, &chest(0.0, 0.0, 0.0), &[1.5]).unwrap_err().contains(why));
        assert_eq!(beside(&sc(&s), &LINK, &chest(0.0, 0.0, 0.0), None, Ease::default()).unwrap_err(), format!("{why} (112 of 112 spots tried)"));
    }

    #[test]
    fn what_has_no_body_or_whose_own_collision_is_read_crowds_nobody() {
        let mut s: Solid = plain();
        cube(&mut s, [20.0, 0.0, 20.0], [21.0, 1.0, 21.0], 7);
        for (n, hash, ok) in [("Obj_EnemyCounter_A", 5, true), ("Obj_WaterPlaneCircle", 5, true), ("Obj_SwitchShutter_A", 7, true), ("Obj_SwitchShutter_A", 5, false), ("Enemy_Keese", 5, false)] {
            let t: [Target; 1] = [Target { hash, actor: n.into(), at: [1.5, 0.0, 0.0], ..Target::default() }];
            let scene: Scene = Scene { solid: &s, nav: None, things: &t, play: None };
            assert_eq!(fits(&scene, &LINK, [1.5, 0.0, 0.0], false).is_ok(), ok, "{n}");
        }
    }

    #[test]
    fn a_big_enemy_with_no_body_crowds_by_its_size() {
        let s: Solid = plain();
        for (reach, ok) in [(0.0, true), (0.3, true), (2.0, false)] {
            let t: [Target; 1] = [Target { hash: 5, actor: "Enemy_Big".into(), at: [1.5, 0.0, 0.0], reach, ..Target::default() }];
            let scene: Scene = Scene { solid: &s, nav: None, things: &t, play: None };
            assert_eq!(fits(&scene, &LINK, [0.0; 3], false).is_ok(), ok, "{reach}");
        }
    }

    #[test]
    fn a_place_inside_a_body_that_moves_or_is_invisible_is_refused_though_its_owner_crowds_nobody() {
        for f in [YES | MOVES, YES | HIDDEN] {
            let mut s: Solid = plain();
            body(&mut s, [-2.0, -1.0, -2.0], [2.0, 4.0, 2.0], f, 7);
            let t: [Target; 1] = [Target { hash: 7, actor: "Obj_Block".into(), ..Target::default() }];
            let scene: Scene = Scene { solid: &s, nav: None, things: &t, play: None };
            assert_eq!(fits(&scene, &LINK, [0.0; 3], false), Err("inside or under something solid"));
        }
    }

    #[test]
    fn beside_a_thing_up_a_wall_is_the_ground_under_it() {
        let mut s: Solid = plain();
        cube(&mut s, [-5.0, -1.0, -5.0], [0.0, 9.0, 5.0], 3);
        let t: Target = Target { at: [0.0, 4.0, 0.0], ..chest(0.0, 0.0, 0.0) };
        let got: Stand = beside(&sc(&s), &LINK, &t, None, Ease::default()).unwrap();
        assert!(got.place.at[1] == 0.0 && got.place.at[0] > 0.4 && got.clear, "{got:?}");
        let high: Stand = beside(&sc(&s), &LINK, &Target { at: [0.0, 12.0, 0.0], ..t.clone() }, None, Ease::default()).unwrap();
        assert!(high.place.at[1] == 9.0 && high.place.at[0] < -0.4, "{high:?}");
        assert!(beside(&sc(&s), &LINK, &Target { at: [0.0, 18.0, 0.0], ..t }, None, Ease::default()).unwrap_err().contains("no ground there (112 of 112"));
    }

    #[test]
    fn beside_a_thing_starts_on_the_side_asked_for() {
        let s: Solid = plain();
        let got: Stand = beside(&sc(&s), &LINK, &chest(0.0, 0.0, 0.0), Some([0.0, 0.0, -9.0]), Ease::default()).unwrap();
        assert!(got.place.at[2] < -1.4, "{got:?}");
    }

    #[test]
    fn a_thing_with_no_floor_near_is_refused_with_why() {
        let why: String = beside(&sc(&plain()), &LINK, &Target { at: [0.0, 40.0, 0.0], ..chest(0.0, 0.0, 0.0) }, None, Ease::default()).unwrap_err();
        assert!(why.contains("no ground there (112 of 112"), "{why}");
    }

    #[test]
    fn the_terrain_is_between_even_for_a_thing_without_a_hash() {
        let mut s: Solid = plain();
        cube(&mut s, [0.75, -1.0, -5.0], [0.8, 5.0, 5.0], 0);
        assert!(front(&sc(&s), &LINK, &Target { hash: 0, ..chest(0.0, 0.0, FRAC_PI_2) }, &[1.5]).is_err());
    }

    #[test]
    fn before_a_thing_is_at_its_own_height() {
        let t: Target = Target { at: [0.0, 4.0, 0.0], ..chest(0.0, 0.0, 0.0) };
        assert!(front(&sc(&plain()), &LINK, &t, &[1.5]).unwrap_err().contains("no ground there"));
        assert!(beside(&sc(&plain()), &LINK, &t, None, Ease::default()).is_ok());
    }

    #[test]
    fn beside_a_thing_is_before_it_and_at_the_usual_distance() {
        let got: Stand = beside(&sc(&plain()), &LINK, &chest(0.0, 0.0, FRAC_PI_2), None, Ease::default()).unwrap();
        assert!(far(got.place.at, [1.5, 0.0, 0.0]) < 1e-9 && got.dist == 1.5, "{got:?}");
    }

    fn fenced(sides: &[usize]) -> Solid {
        let mut s: Solid = plain();
        let wall: [([f32; 3], [f32; 3]); 4] = [([-0.8, 0.0, 0.75], [0.8, 5.0, 0.8]), ([0.75, 0.0, -0.8], [0.8, 5.0, 0.8]), ([-0.8, 0.0, -0.8], [0.8, 5.0, -0.75]), ([-0.8, 0.0, -0.8], [-0.75, 5.0, 0.8])];
        for k in sides {
            cube(&mut s, wall[*k].0, wall[*k].1, 3);
        }
        s
    }

    #[test]
    fn beside_a_thing_a_clear_place_comes_first_and_one_on_the_walk_mesh_before_one_off_it() {
        let t: Target = chest(0.0, 0.0, 0.0);
        let near: Nav = Nav::build(&[mesh(0.0, 20.0)]);
        let off: Nav = Nav::build(&[mesh(200.0, 20.0)]);
        let left: Nav = Nav::build(&[mesh(-20.0, 19.0)]);
        let look = |sides: &[usize], n: &Nav| {
            let s: Solid = fenced(sides);
            let get = |blind: bool, any_floor: bool| beside(&Scene { solid: &s, nav: Some(n), things: &[], play: None }, &LINK, &t, None, Ease { blind, any_floor }).map(|g| (g.clear, g.place.nav, g.place.at));
            [get(false, false), get(true, false), get(false, true), get(true, true)]
        };
        for g in look(&[0], &near) {
            let (clear, nav, at): (bool, Option<bool>, V3) = g.unwrap();
            assert!(clear && nav == Some(true) && at[2] < 1.0, "{at:?}");
        }
        let [shut, blind, any, both]: [Result<(bool, Option<bool>, V3), String>; 4] = look(&[0, 1, 2, 3], &near);
        for g in [shut, any] {
            assert!(g.unwrap_err().contains("something is between it and Link (the actor 3"));
        }
        assert!([blind, both].iter().all(|g| g.as_ref().is_ok_and(|g| !g.0)));
        for sides in [&[][..], &[0]] {
            let [shut, blind, any, both]: [Result<(bool, Option<bool>, V3), String>; 4] = look(sides, &off);
            assert!([shut, blind].iter().all(|g| g.as_ref().is_err_and(|e| e.contains(OFF))));
            assert!([any, both].iter().all(|g| g.as_ref().is_ok_and(|g| g.0 && g.1 == Some(false))));
        }
        let [shut, blind, any, both]: [Result<(bool, Option<bool>, V3), String>; 4] = look(&[0, 1, 2, 3], &off);
        assert!([shut, blind, any].iter().all(Result::is_err) && both.is_ok_and(|g| !g.0));
        for g in look(&[], &left) {
            let (clear, nav, at): (bool, Option<bool>, V3) = g.unwrap();
            assert!(clear && nav == Some(true) && at[0] < -0.9, "{at:?}");
        }
    }

    #[test]
    fn a_pot_in_a_shut_cell_has_no_place_beside_it() {
        let mut s: Solid = plain();
        for (lo, hi) in [([-1.0f32, -1.0, -1.0], [1.0f32, 9.0, -0.9]), ([-1.0, -1.0, 0.9], [1.0, 9.0, 1.0]), ([-1.0, -1.0, -1.0], [-0.9, 9.0, 1.0]), ([0.9, -1.0, -1.0], [1.0, 9.0, 1.0])] {
            cube(&mut s, lo, hi, 3);
        }
        let t: Target = Target { hash: 9, actor: "Obj_Pot_A".into(), ..Target::default() };
        assert!(beside(&sc(&s), &LINK, &t, None, Ease::default()).is_err());
        assert!(beside(&sc(&s), &LINK, &t, None, Ease { blind: true, any_floor: false }).is_ok_and(|g| !g.clear));
    }

    #[test]
    fn beside_a_thing_is_ground_that_something_of_the_map_stands_on() {
        let n: Nav = Nav::build(&[mesh(-12.0, 8.0), mesh(12.0, 8.0)]);
        let s: Solid = plain();
        let p: Play = Play::of(Some(&n), &[chest(12.0, 0.0, 0.0)]);
        let scene: Scene = Scene { solid: &s, nav: Some(&n), things: &[], play: Some(&p) };
        let tree = |x: f64| Target { actor: "Obj_Tree_A".into(), ..chest(x, 0.0, 0.0) };
        let any: Ease = Ease { blind: false, any_floor: true };
        assert!(beside(&scene, &LINK, &tree(12.0), None, Ease::default()).is_ok());
        assert!(beside(&scene, &LINK, &tree(-12.0), None, Ease::default()).unwrap_err().contains(OUTSIDE));
        assert!(beside(&scene, &LINK, &tree(-12.0), None, any).is_ok());
    }

    #[test]
    fn of_several_distances_the_smallest_is_told() {
        let mut s: Solid = Solid::default();
        quad(&mut s, [[-30.0, -1.5, -30.0], [-30.0, -1.5, 30.0], [30.0, 1.5, 30.0], [30.0, 1.5, -30.0]], YES | crate::body::MOVES, 3);
        let why: String = beside(&sc(&s), &LINK, &chest(0.0, 0.0, FRAC_PI_2), None, Ease::default()).unwrap_err();
        assert_eq!(why, "the ground moves or is switched (the actor 3, 0.00 away) (112 of 112 spots tried)");
    }

    #[test]
    fn a_wall_that_bends_or_has_something_before_its_middle_is_refused() {
        let mut s: Solid = plain();
        quad(&mut s, [[5.0, 0.0, -9.0], [5.0, 0.0, 0.5], [5.0, 9.0, 0.5], [5.0, 9.0, -9.0]], YES, 0);
        quad(&mut s, [[5.0, 0.0, 0.5], [9.9, 0.0, 9.0], [9.9, 9.0, 9.0], [5.0, 9.0, 0.5]], YES, 0);
        assert!(wall(&sc(&s), &SPIDER, [0.0, 3.0, -3.0], [1.0, 0.0, 0.0]).is_ok());
        assert_eq!(wall(&sc(&s), &SPIDER, [0.0, 3.0, 0.0], [1.0, 0.0, 0.0]), Err("the wall isn't flat within the radius"));
        let mut s: Solid = plain();
        cube(&mut s, [5.0, -1.0, -5.0], [8.0, 9.0, 5.0], 3);
        cube(&mut s, [4.05, 2.9, -0.1], [4.15, 3.1, 0.1], 4);
        assert_eq!(wall(&sc(&s), &SPIDER, [4.2, 3.0, 0.0], [1.0, 0.0, 0.0]), Err("something stands before the wall or the wall isn't flat"));
        let mut s: Solid = plain();
        cube(&mut s, [5.0, -1.0, -5.0], [8.0, 9.0, 5.0], 3);
        cube(&mut s, [3.6, 2.9, -0.1], [3.7, 3.1, 0.1], 4);
        assert!(wall(&sc(&s), &SPIDER, [3.9, 3.0, 0.0], [1.0, 0.0, 0.0]).is_ok());
        assert!(wall(&sc(&s), &Sort { depth: 2.0, ..SPIDER }, [3.9, 3.0, 0.0], [1.0, 0.0, 0.0]).is_err());
    }

    #[test]
    fn a_void_is_no_wall_and_what_moves_is_one_only_when_asked() {
        let made = |flags: u16, ground: u16| {
            let mut s: Solid = Solid::default();
            floor(&mut s, 30.0, 0.0, ground);
            quad(&mut s, [[5.0, 0.0, -9.0], [5.0, 0.0, 9.0], [5.0, 9.0, 9.0], [5.0, 9.0, -9.0]], flags, 0);
            s
        };
        let m: u16 = YES | crate::body::MOVES;
        for (s, moving, ok) in [(made(YES | VOID, YES), false, false), (made(m, m), false, false), (made(YES, m), false, false), (made(m, m), true, true)] {
            assert_eq!(wall(&sc(&s), &Sort { moving, ..SPIDER }, [0.0, 3.0, 0.0], [1.0, 0.0, 0.0]).is_ok(), ok);
        }
    }

    #[test]
    fn a_hidden_or_moving_face_flush_in_the_ring_of_a_wall_refuses_it() {
        for (flags, moving, ok) in [(YES, false, true), (YES | HIDDEN, false, false), (YES | MOVES, false, false), (YES | MOVES, true, true), (YES | VOID, false, false), (2, false, false)] {
            let mut s: Solid = plain();
            cube(&mut s, [5.0, -1.0, -5.0], [8.0, 9.0, 5.0], 3);
            quad(&mut s, [[4.99, 2.5, 0.7], [4.99, 2.5, 0.9], [4.99, 3.5, 0.9], [4.99, 3.5, 0.7]], flags, 4);
            assert_eq!(wall(&sc(&s), &Sort { moving, ..SPIDER }, [0.0, 3.0, 0.0], [1.0, 0.0, 0.0]).is_ok(), ok, "{flags} {moving}");
        }
    }

    #[test]
    fn the_height_on_a_wall_is_from_the_floor_below_it() {
        let mut s: Solid = plain();
        cube(&mut s, [5.0, -1.0, -5.0], [8.0, 9.0, 5.0], 3);
        floor(&mut s, 30.0, 0.2, YES);
        assert_eq!(wall(&sc(&s), &Sort { low: 2.9, ..SPIDER }, [0.0, 3.0, 0.0], [1.0, 0.0, 0.0]), Err("not at the height asked for"));
        let mut s: Solid = plain();
        cube(&mut s, [5.0, -1.0, -5.0], [8.0, 9.0, 5.0], 3);
        cube(&mut s, [3.5, 2.3, -1.0], [4.05, 2.5, 1.0], 4);
        assert_eq!(wall(&sc(&s), &Sort { radius: 0.4, low: 2.0, ..SPIDER }, [0.0, 3.0, 0.0], [1.0, 0.0, 0.0]), Err("another floor is nearer below it"));
    }

    #[test]
    fn a_wall_place_above_another_floor_than_link_s_is_refused() {
        let mut s: Solid = plain();
        cube(&mut s, [5.0, -1.0, -20.0], [8.0, 20.0, 20.0], 3);
        let w: Sort = Sort { low: 2.0, ..SPIDER };
        assert!(wall(&sc(&s), &w, [0.0, 5.2, 0.0], [1.0, 0.0, 0.0]).is_ok());
        floor(&mut s, 20.0, 4.0, YES);
        crate::rules::made::roof(&mut s, 20.0, 3.7);
        assert_eq!(wall(&sc(&s), &w, [0.0, 5.2, 0.0], [1.0, 0.0, 0.0]), Err("another floor is nearer below it"));
    }

    #[test]
    fn a_wall_place_that_link_can_t_see_is_refused() {
        let mut s: Solid = plain();
        cube(&mut s, [5.0, -1.0, -20.0], [8.0, 20.0, 20.0], 3);
        crate::rules::made::roof(&mut s, 20.0, 3.7);
        assert_eq!(wall(&sc(&s), &Sort { low: 2.0, ..SPIDER }, [0.0, 5.2, 0.0], [1.0, 0.0, 0.0]), Err("Link doesn't see it from the place before it"));
        let mut s: Solid = plain();
        cube(&mut s, [5.0, -1.0, -20.0], [8.0, 20.0, 20.0], 3);
        cube(&mut s, [4.8, 2.4, -0.1], [5.0, 2.6, 0.1], 4);
        assert!(wall(&sc(&s), &SPIDER, [0.0, 3.5, 0.0], [1.0, 0.0, 0.0]).is_ok());
    }

    #[test]
    fn a_wall_above_another_floor_or_out_of_link_s_sight_on_the_game_s_maps_is_refused() {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            return;
        };
        let fs: crate::files::Files = crate::files::Files::folder(std::path::Path::new(&root)).unwrap();
        let mut lib: crate::library::Library = crate::library::Library::open(fs, Vec::new()).unwrap();
        let mut l: crate::land::Land = crate::land::Land::of(&mut lib, "KakarikoVillage_Adult").unwrap();
        let (at, link): (V3, V3) = ([-46.038, 102.669, 26.019], [-46.107, 97.958, 27.016]);
        l.near(&mut lib, at[0], at[2]);
        let n: V3 = level(sub(link, at));
        let scene: Scene = Scene { solid: &l.solid, nav: l.nav.as_ref(), things: &[], play: None };
        let got: Result<Wall, &str> = wall(&scene, &Sort { radius: 0.841, low: 2.0, high: 6.0, depth: 0.841, moving: false }, add(at, mul(n, 0.9)), mul(n, -1.0));
        assert_eq!(got, Err("another floor is nearer below it"));
    }

    #[test]
    fn a_slope_is_not_the_wall_a_thing_hangs_on() {
        let mut s: Solid = Solid::default();
        quad(&mut s, [[-9.0, -4.0, -9.0], [-9.0, -4.0, 9.0], [9.0, 4.0, 9.0], [9.0, 4.0, -9.0]], YES, 5);
        assert!(wall_by(&s, [0.0, 0.1, 0.0], 0).is_none());
    }

    const SPIDER: Sort = Sort { radius: 0.8, low: 1.0, high: 6.0, depth: 1.0, moving: false };

    #[test]
    fn a_flat_wall_gives_its_point_normal_and_height() {
        let mut s: Solid = plain();
        cube(&mut s, [5.0, -1.0, -5.0], [8.0, 9.0, 5.0], 3);
        let w: Wall = wall(&sc(&s), &SPIDER, [0.0, 3.0, 0.5], [1.0, 0.0, 0.0]).unwrap();
        assert!(far(w.at, [5.0, 3.0, 0.5]) < 1e-9 && far(w.normal, [-1.0, 0.0, 0.0]) < 1e-9);
        assert!((w.up - 3.0).abs() < 1e-9 && w.of == 3 && far(w.stand.at, [4.0, 0.0, 0.5]) < 1e-9);
    }

    #[test]
    fn a_wall_that_ends_leans_moves_hides_or_is_too_low_or_high_is_refused() {
        let mut s: Solid = plain();
        cube(&mut s, [5.0, -1.0, -5.0], [8.0, 9.0, 5.0], 3);
        assert_eq!(wall(&sc(&s), &SPIDER, [0.0, 3.0, 4.5], [1.0, 0.0, 0.0]), Err("the wall ends within the radius"));
        assert_eq!(wall(&sc(&s), &SPIDER, [0.0, 8.5, 0.0], [1.0, 0.0, 0.0]), Err("the wall ends within the radius"));
        assert!(wall(&sc(&s), &Sort { high: 2.0, ..SPIDER }, [0.0, 3.0, 0.0], [1.0, 0.0, 0.0]).is_err());
        assert!(wall(&sc(&s), &Sort { low: 4.0, ..SPIDER }, [0.0, 3.0, 0.0], [1.0, 0.0, 0.0]).is_err());
        assert_eq!(wall(&sc(&s), &SPIDER, [0.0, 3.0, 0.0], [0.0, 0.0, 1.0]), Err("no wall in that direction"));
        for (flags, lean, why) in [
            (YES | MOVES, 0.0, "the wall moves or is switched"),
            (YES | HIDDEN, 0.0, "the wall is invisible or isn't known to stop Link"),
            (2, 0.0, "the wall is invisible or isn't known to stop Link"),
            (YES, 6.0, "the wall leans too far"),
        ] {
            let mut s: Solid = plain();
            quad(&mut s, [[5.0, 0.0, -9.0], [5.0, 0.0, 9.0], [5.0 + lean, 9.0, 9.0], [5.0 + lean, 9.0, -9.0]], flags, 0);
            assert_eq!(wall(&sc(&s), &SPIDER, [0.0, 3.0, 0.0], [1.0, 0.0, 0.0]), Err(why));
        }
        let mut s: Solid = plain();
        quad(&mut s, [[5.0, 0.0, 9.0], [5.0, 0.0, -9.0], [5.0, 9.0, -9.0], [5.0, 9.0, 9.0]], YES, 0);
        assert_eq!(wall(&sc(&s), &SPIDER, [0.0, 3.0, 0.0], [1.0, 0.0, 0.0]), Err("the wall is seen from its back"));
    }

    #[test]
    fn the_wall_a_thing_hangs_on_is_the_nearest() {
        let mut s: Solid = plain();
        cube(&mut s, [5.0, -1.0, -5.0], [8.0, 9.0, 5.0], 3);
        for x in [4.5, 5.0, 5.2] {
            let h: Hit = wall_by(&s, [x, 3.0, 0.0], 0).unwrap();
            assert!(far(h.at, [5.0, 3.0, 0.0]) < 1e-9 && far(h.normal, [-1.0, 0.0, 0.0]) < 1e-9, "{x}");
        }
        assert!(wall_by(&s, [5.0, 3.0, 0.0], 3).is_none() && wall_by(&s, [3.0, 3.0, 0.0], 0).is_none());
    }

    #[test]
    fn a_bump_on_the_wall_or_no_floor_before_it_is_refused() {
        let mut s: Solid = plain();
        cube(&mut s, [5.0, -1.0, -5.0], [8.0, 9.0, 5.0], 3);
        cube(&mut s, [4.5, 3.6, -0.3], [5.0, 4.2, 0.3], 4);
        assert_eq!(wall(&sc(&s), &SPIDER, [0.0, 3.0, 0.0], [1.0, 0.0, 0.0]), Err("something stands before the wall or the wall isn't flat"));
        let mut s: Solid = Solid::default();
        cube(&mut s, [5.0, -1.0, -5.0], [8.0, 9.0, 5.0], 3);
        assert_eq!(wall(&sc(&s), &SPIDER, [0.0, 3.0, 0.0], [1.0, 0.0, 0.0]), Err("no ground there"));
    }

    fn mesh(x: f32, half: f32) -> Mesh {
        let verts: Vec<[f32; 3]> = vec![[x - half, 0.0, -half], [x + half, 0.0, -half], [x + half, 0.0, half], [x - half, 0.0, half]];
        Mesh { verts, faces: vec![vec![0, 1, 2, 3]], open: vec![vec![true; 4]], next: vec![vec![-1; 4]] }
    }

    #[test]
    fn the_same_seed_draws_the_same_places_and_another_does_not() {
        let n: Nav = Nav::build(&[mesh(0.0, 20.0)]);
        let s: Solid = plain();
        let play: Play = Play::of(Some(&n), &[chest(0.0, 0.0, 0.0)]);
        let a: Areas = Areas::of(&s, 30.0);
        let d: Disc = Disc { at: [1.0, 0.0, 1.0], within: 5.0 };
        let draw = |seed: &str| {
            let mut r: Rng = Rng::from_text(seed);
            [play.draw(&n, &mut r), a.draw(&s, &mut r), draw_in(&d, &s, &mut r)]
        };
        assert_eq!(draw("1"), draw("1"));
        assert!(draw("1").iter().all(Option::is_some));
        assert!(draw("1").iter().zip(draw("2")).all(|(x, y)| *x != y));
        assert!((0..50).all(|i| far(draw(&i.to_string())[2].unwrap(), d.at) <= 5.0));
    }

    #[test]
    fn bigger_pieces_of_ground_are_drawn_more_often() {
        let n: Nav = Nav::build(&[mesh(-20.0, 4.0), mesh(20.0, 16.0)]);
        let p: Play = Play::of(Some(&n), &[chest(-20.0, 0.0, 0.0), chest(20.0, 0.0, 0.0)]);
        let mut r: Rng = Rng::from_text("x");
        let small: usize = (0..200).filter(|_| p.draw(&n, &mut r).unwrap()[0] < 0.0).count();
        assert!((2..40).contains(&small), "{small}");
        let mut s: Solid = Solid::default();
        quad(&mut s, [[-9.0, 0.0, 0.0], [-9.0, 0.0, 2.0], [-7.0, 0.0, 2.0], [-7.0, 0.0, 0.0]], YES, 0);
        quad(&mut s, [[1.0, 0.0, 0.0], [1.0, 0.0, 16.0], [17.0, 0.0, 16.0], [17.0, 0.0, 0.0]], YES, 0);
        let a: Areas = Areas::of(&s, 30.0);
        let small: usize = (0..200).filter(|_| a.draw(&s, &mut r).unwrap()[0] < 0.0).count();
        assert!(small < 40, "{small}");
        let inner: usize = (0..400).filter(|_| far(draw_in(&Disc { at: [9.0, 0.0, 8.0], within: 6.0 }, &s, &mut r).unwrap(), [9.0, 0.0, 8.0]) < 3.0).count();
        assert!((60..140).contains(&inner), "{inner}");
    }

    #[test]
    fn only_ground_link_can_stand_on_is_drawn() {
        let mut s: Solid = Solid::default();
        s.put([[0.0, 0.0, 0.0], [0.0, 0.0, 4.0], [4.0, 0.0, 0.0]], YES, 0);
        for (k, flags) in [UNKNOWN, YES | HIDDEN, YES | VOID].into_iter().enumerate() {
            let x: f32 = 20.0 + 10.0 * k as f32;
            s.put([[x, 0.0, 0.0], [x, 0.0, 9.0], [x + 9.0, 0.0, 0.0]], flags, 0);
        }
        s.put([[-9.0, 9.0, 0.0], [-9.0, 9.0, 9.0], [-1.0, 0.0, 0.0]], YES, 0);
        let a: Areas = Areas::of(&s, 30.0);
        let mut r: Rng = Rng::from_text("x");
        for _ in 0..200 {
            let p: V3 = a.draw(&s, &mut r).unwrap();
            assert!(p[0] >= 0.0 && p[2] >= 0.0 && p[0] + p[2] <= 4.0 + 1e-9, "{p:?}");
        }
    }

    #[test]
    fn round_a_thing_only_the_floors_near_its_height_are_drawn() {
        let mut s: Solid = plain();
        floor(&mut s, 30.0, 50.0, YES);
        let mut r: Rng = Rng::from_text("x");
        assert!((0..60).all(|_| draw_in(&Disc { at: [0.0; 3], within: 5.0 }, &s, &mut r).unwrap()[1] == 0.0));
    }

    #[test]
    fn ground_under_a_thing_that_is_far_above_it_is_not_held() {
        let n: Nav = Nav::build(&[mesh(0.0, 20.0)]);
        assert!(Play::of(Some(&n), &[Target { at: [0.0, 20.0, 0.0], ..chest(0.0, 0.0, 0.0) }]).held.is_empty());
        let p: Play = Play::of(Some(&n), &[chest(0.0, 0.0, 0.0)]);
        let off: Place = Place { at: [0.0; 3], slope: 0.0, nav: Some(false), patch: 0.0, part: None, of: 0, moves: false };
        assert!(!p.holds(&off));
    }

    #[test]
    fn a_face_with_fewer_than_three_corners_is_never_drawn() {
        let mut m: Mesh = mesh(0.0, 20.0);
        m.verts.extend([[1.0, 0.0, 1.0], [2.0, 0.0, 1.0]]);
        m.faces.push(vec![4, 5]);
        m.open.push(vec![true; 2]);
        m.next.push(vec![0, -1]);
        let n: Nav = Nav::build(&[m]);
        let p: Play = Play::of(Some(&n), &[chest(0.0, 0.0, 0.0)]);
        let mut r: Rng = Rng::from_text("x");
        assert!(n.faces.iter().any(|f| f.pts.len() < 3));
        assert!(n.faces[1].patch == n.faces[0].patch && p.held.contains(&n.faces[1].patch));
        assert_eq!(p.sums.len(), 1);
        assert!((0..300).all(|_| p.draw(&n, &mut r).is_some()));
    }

    #[test]
    fn a_tiny_piece_of_walk_mesh_is_never_drawn() {
        let n: Nav = Nav::build(&[mesh(0.0, 1.0)]);
        let mut r: Rng = Rng::from_text("x");
        let p: Play = Play::of(Some(&n), &[chest(0.0, 0.0, 0.0)]);
        assert!(!p.held.is_empty() && (0..20).all(|_| p.draw(&n, &mut r).is_none()));
    }

    #[test]
    fn ground_that_nothing_of_the_map_stands_on_is_neither_drawn_nor_passed() {
        let n: Nav = Nav::build(&[mesh(-12.0, 8.0), mesh(12.0, 8.0)]);
        let s: Solid = plain();
        let mut r: Rng = Rng::from_text("x");
        let p: Play = Play::of(Some(&n), &[chest(12.0, 0.0, 0.0), Target { actor: "Obj_Tree_A".into(), ..chest(-12.0, 0.0, 0.0) }]);
        assert!((0..40).all(|_| p.draw(&n, &mut r).is_some_and(|q| q[0] >= 4.0)));
        let scene: Scene = Scene { solid: &s, nav: Some(&n), things: &[], play: Some(&p) };
        assert!(fits(&scene, &LINK, [13.0, 0.0, 3.0], true).is_ok());
        assert_eq!(fits(&scene, &LINK, [-13.0, 0.0, 3.0], true), Err(OUTSIDE));
        assert!(fits(&scene, &LINK, [-13.0, 0.0, 3.0], false).is_ok());
    }

    #[test]
    fn without_a_walk_mesh_a_place_is_close_to_something_of_the_map() {
        let mut s: Solid = Solid::default();
        floor(&mut s, 90.0, 0.0, YES);
        let p: Play = Play::of(None, &[chest(0.0, 0.0, 0.0)]);
        let scene: Scene = Scene { solid: &s, nav: None, things: &[], play: Some(&p) };
        assert!(fits(&scene, &LINK, [39.0, 0.0, 0.0], true).is_ok());
        assert_eq!(fits(&scene, &LINK, [41.0, 0.0, 0.0], true), Err(OUTSIDE));
    }

    #[test]
    fn off_the_walk_mesh_is_refused_only_when_asked() {
        let n: Nav = Nav::build(&[mesh(0.0, 5.0)]);
        let s: Solid = plain();
        let scene: Scene = Scene { solid: &s, nav: Some(&n), things: &[], play: None };
        assert_eq!(fits(&scene, &LINK, [15.0, 0.0, 0.0], true), Err("off the walk mesh"));
        assert!(fits(&scene, &LINK, [15.0, 0.0, 0.0], false).is_ok());
        assert!(fits(&scene, &LINK, [1.0, 0.0, 0.0], true).is_ok());
    }

    #[test]
    fn a_tour_goes_down_the_line_and_visits_each_once() {
        let p: Vec<V3> = [0.0, 50.0, 10.0, 40.0, 20.0, 30.0].map(|x| [x, 0.0, 0.0]).to_vec();
        let o: Vec<usize> = order(&p);
        assert_eq!(o, [0, 2, 4, 5, 3, 1]);
        assert_eq!(walk(&p, &o), 50.0);
        assert_eq!(order(&[]), Vec::<usize>::new());
        let q: Vec<V3> = [[0.0, 0.0], [1.0, 0.0], [2.0, 1.0], [1.0, 2.0], [0.0, 1.0], [2.0, 0.0]].map(|x| [x[0], 0.0, x[1]]).to_vec();
        assert!(walk(&q, &order(&q)) < 5.9);
        let q: Vec<V3> = [[8.0, 0.0], [8.0, 9.0], [3.0, 2.0], [4.0, 0.0], [0.0, 1.0], [0.0, 5.0]].map(|x| [x[0], 0.0, x[1]]).to_vec();
        assert!(walk(&q, &order(&q)) < 22.4);
        let q: Vec<V3> = [[7.0, 8.0], [3.0, 4.0], [0.0, 0.0], [6.0, 8.0], [8.0, 9.0], [4.0, 8.0]].map(|x| [x[0], 0.0, x[1]]).to_vec();
        assert!(walk(&q, &order(&q)) < 14.8);
    }

    #[test]
    fn a_tour_of_more_than_1500_is_not_improved() {
        assert_eq!((passes(2), passes(TWO_OPT_MOST), passes(TWO_OPT_MOST + 1), passes(5000)), (PASSES, PASSES, 0, 0));
        assert_eq!(TWO_OPT_MOST, 1500);
    }

    #[test]
    fn a_tour_of_thousands_is_nearest_first_and_visits_each_once() {
        let p: Vec<V3> = (0..2000).map(|i| [((i * 7919) % 2003) as f64, 0.0, 0.0]).collect();
        let mut o: Vec<usize> = order(&p);
        assert!(walk(&p, &o) <= 2003.0 * 2.0);
        o.sort();
        assert_eq!(o, (0..2000).collect::<Vec<usize>>());
    }
}
