use std::f64::consts::TAU;

use ootrr_core::difficulty::ground::Ground as Nav;

use crate::body::{HIDDEN, MOVES, UNKNOWN, VOID, YES};
use crate::mat::{V3, add, dot};
use crate::solid::{Hit, Solid, Touch, Tube, stops};

pub const STEP: f64 = 0.35;
pub const REACH: f64 = 24.0;
pub const LEAST_WIDE: f64 = 0.3;
pub const LEAST_TALL: f64 = 1.0;
pub const LAYER: f64 = 0.3;
pub(crate) const RING: usize = 8;
const RAYS: usize = 16;
const NAV_OFF: f32 = 1.5;
const BACK_SHARE: usize = 2;
const SKY: f64 = 1e5;
const FAR_WALL: f64 = 200.0;
const CHEST_HIGH: f64 = 1.0;
const SWITCHED: &str = "the ground moves or is switched";
const UNDER_FLOOR: &str = "a solid floor lies over it with nothing between";
const IN_SOLID: &str = "more than half of the rays out of it meet the back of a solid face";
const IN_BODY: &str = "it is inside a moving, invisible or not-known-to-stop-Link body";
const HEAD: &str = "no head room";
const WALL: &str = "a wall or ceiling is within the radius";

#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub radius: f64,
    pub height: f64,
    pub slope: f64,
    pub moving: bool,
    pub skip: u64,
    pub free: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub up: f64,
    pub down: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub at: V3,
    pub slope: f64,
    pub nav: Option<bool>,
    pub patch: f64,
    pub part: Option<u32>,
    pub of: u64,
    pub moves: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub of: u64,
    pub far: f64,
}

pub const LINK: Body = Body { radius: 0.5, height: 2.0, slope: 30.0, moving: false, skip: 0, free: 0 };

pub fn slope_of(n: V3) -> f64 {
    n[1].clamp(-1.0, 1.0).acos().to_degrees()
}

fn unfit(h: &Hit, b: &Body) -> Option<&'static str> {
    if h.flags & VOID != 0 {
        Some("the ground is marked as a void")
    } else if h.flags & HIDDEN != 0 {
        Some("the ground is an invisible wall")
    } else if h.flags & UNKNOWN != 0 {
        Some("the ground isn't known to stop Link")
    } else if h.flags & MOVES != 0 && !b.moving {
        Some(SWITCHED)
    } else if slope_of(h.normal) > b.slope {
        Some("the ground is too steep")
    } else {
        None
    }
}

pub fn ground(s: &Solid, p: V3, span: Span, skip: u64, free: u64) -> Option<Hit> {
    let mut all: Vec<Hit> = s.floors(p[0], p[2]);
    all.retain(|h| !s.gone(h.of, skip, free));
    let mut best: Hit = all.iter().filter(|h| h.at[1] <= p[1] + span.up && h.at[1] >= p[1] - span.down).min_by(|a, b| (a.at[1] - p[1]).abs().total_cmp(&(b.at[1] - p[1]).abs())).copied()?;
    for h in &all {
        if h.at[1] > best.at[1] && h.at[1] - best.at[1] <= LAYER {
            best = *h;
        }
    }
    Some(best)
}

pub fn around(k: usize, n: usize) -> V3 {
    let (s, c): (f64, f64) = (k as f64 / n as f64 * TAU).sin_cos();
    [s, 0.0, c]
}

fn rise(b: &Body) -> f64 {
    b.radius * b.slope.to_radians().tan()
}

fn edge(s: &Solid, p: V3, b: &Body) -> bool {
    let reach: f64 = STEP + rise(b);
    (0..RING).any(|k| {
        let q: V3 = add(p, crate::mat::mul(around(k, RING), b.radius));
        match ground(s, q, Span { up: reach, down: reach }, b.skip, b.free) {
            Some(h) => h.flags & VOID != 0 || (h.flags & MOVES != 0 && !b.moving),
            None => true,
        }
    })
}

fn chest(p: V3, b: &Body) -> V3 {
    add(p, [0.0, b.height.clamp(STEP, CHEST_HIGH), 0.0])
}

fn buried(s: &Solid, p: V3, b: &Body) -> bool {
    buried_why(s, p, b).is_some()
}

pub fn buried_why(s: &Solid, p: V3, b: &Body) -> Option<&'static str> {
    buried_beyond(s, p, b, 0.0, &[])
}

#[derive(Clone, Debug, PartialEq)]
pub enum Burial {
    In(&'static str),
    Free,
    Unsure(&'static str),
}

pub const SET_IN: &str = "it may be set into what holds it: a wall face lies less than 0.55 behind its centre, or another actor stands at its spot, and a check set into that and one buried in it look alike";

pub fn buried_by(s: &Solid, p: V3, b: &Body, near: f64, twins: &[u64], at_spot: &[u64]) -> Burial {
    if buried_beyond(s, p, b, 0.0, &[]).is_none() || buried_beyond(s, p, b, 0.0, twins).is_none() {
        return Burial::Free;
    }
    let all: Vec<u64> = twins.iter().chain(at_spot).copied().collect();
    match buried_beyond(s, p, b, near, &all) {
        Some(why) => Burial::In(why),
        None => Burial::Unsure(SET_IN),
    }
}

pub fn buried_beyond(s: &Solid, p: V3, b: &Body, near: f64, twins: &[u64]) -> Option<&'static str> {
    let mut mine: Vec<u64> = twins.to_vec();
    mine.extend(s.skips(b.skip, b.free));
    let skip: &[u64] = &mine;
    let over: Option<Hit> = s.line(p[0], p[2]).into_iter().find(|h| !skip.contains(&h.of) && h.at[1] > p[1] + STEP && h.flags & YES != 0 && h.flags & HIDDEN == 0 && h.normal[1].abs() > 0.05);
    if over.is_some_and(|h| h.normal[1] > 0.0 && h.flags & MOVES == 0) {
        return Some(UNDER_FLOOR);
    }
    let from: V3 = chest(p, b);
    let back: usize = (0..RAYS)
        .filter(|k| {
            let d: V3 = around(*k, RAYS);
            s.ray(from, d, REACH, skip).is_some_and(|h| h.far >= near && h.flags & (HIDDEN | MOVES) == 0 && dot(h.normal, d) > 0.0)
        })
        .count();
    if back * BACK_SHARE > RAYS {
        return Some(IN_SOLID);
    }
    shut_in(s, p, b, skip).then_some(IN_BODY)
}

fn shut_in(s: &Solid, p: V3, b: &Body, skip: &[u64]) -> bool {
    let mut all: Vec<u64> = s.line(p[0], p[2]).iter().filter(|h| h.at[1] > p[1] + STEP && stops(h.flags) && h.flags & (MOVES | HIDDEN | UNKNOWN) != 0 && !skip.contains(&h.of)).map(|h| h.of).collect();
    all.sort_unstable();
    all.dedup();
    let from: V3 = chest(p, b);
    all.into_iter().any(|of| s.out_of(of, add(p, [0.0, STEP, 0.0]), [0.0, 1.0, 0.0], SKY) && (0..RAYS).filter(|k| s.out_of(of, from, around(*k, RAYS), FAR_WALL)).count() * BACK_SHARE > RAYS)
}

fn tube(b: &Body, at: V3) -> Tube {
    let level: f64 = b.slope.to_radians().cos() - 1e-6;
    Tube { at, radius: b.radius, height: b.height, step: STEP, rise: rise(b), level, skip: b.skip, free: b.free }
}

fn thin(b: &Body, at: V3) -> Tube {
    Tube { radius: 0.05, rise: 0.0, ..tube(b, at) }
}

pub const SHAFT: &str = "something is in the way of the drop";

pub fn shaft(s: &Solid, b: &Body, at: V3, dropped: f64) -> bool {
    s.blocked(&Tube { height: b.height + dropped, ..tube(b, at) })
}

pub fn block(s: &Solid, b: &Body, p: V3, span: Span, why: &str) -> Option<Block> {
    let h: Hit = ground(s, p, span, b.skip, b.free)?;
    let least = |all: Vec<Touch>, far: &dyn Fn(&Touch) -> f64| all.iter().map(|t| Block { of: t.of, far: far(t) }).min_by(|a, b| a.far.total_cmp(&b.far));
    match why {
        SWITCHED => Some(Block { of: h.of, far: (h.at[1] - p[1]).abs() }),
        HEAD => least(s.touches(&thin(b, h.at)), &|t| t.up),
        WALL => least(s.touches(&tube(b, h.at)), &|t| t.side),
        _ => None,
    }
}

pub fn judge(s: &Solid, nav: Option<&Nav>, b: &Body, p: V3, span: Span) -> Result<Place, &'static str> {
    if let Some(why) = s.gap(p[0], p[2], b.radius) {
        return Err(why);
    }
    let h: Hit = ground(s, p, span, b.skip, b.free).ok_or("no ground there")?;
    if let Some(why) = unfit(&h, b) {
        return Err(why);
    }
    let at: V3 = h.at;
    if s.blocked(&thin(b, at)) {
        return Err(HEAD);
    }
    if s.blocked(&tube(b, at)) {
        return Err(WALL);
    }
    if edge(s, at, b) {
        return Err("an edge is within the radius");
    }
    if buried(s, at, b) {
        return Err("inside or under something solid");
    }
    let f: [f32; 3] = at.map(|v| v as f32);
    let on: Option<(f32, u32)> = nav.and_then(|n| n.floor_near(f[0], f[1], f[2], NAV_OFF, NAV_OFF));
    let patch: f64 = match (nav, on) {
        (Some(n), Some(x)) => n.patch_of(x.1) as f64,
        _ => 0.0,
    };
    let part: Option<u32> = nav.zip(on).and_then(|(n, x)| n.faces.get(x.1 as usize)).map(|f| f.patch);
    Ok(Place { at, slope: slope_of(h.normal), nav: nav.map(|_| on.is_some()), patch, part, of: h.of, moves: h.flags & MOVES != 0 })
}

pub fn open_way(s: &Solid, p: V3) -> V3 {
    let from: V3 = add(p, [0.0, CHEST_HIGH, 0.0]);
    let far = |k: usize| s.ray(from, around(k, RAYS), REACH, &[]).map(|h| h.far).unwrap_or(REACH);
    let best: usize = (0..RAYS).fold((0, -1.0), |b: (usize, f64), k| if far(k) > b.1 { (k, far(k)) } else { b }).0;
    around(best, RAYS)
}

#[cfg(test)]
pub mod made {
    use super::*;
    use crate::shape::Tri;

    pub fn quad(s: &mut Solid, p: [[f32; 3]; 4], flags: u16, of: u64) {
        let t: [Tri; 2] = [[p[0], p[1], p[2]], [p[0], p[2], p[3]]];
        for t in t {
            s.put(t, flags, of);
        }
    }

    pub fn floor(s: &mut Solid, half: f32, y: f32, flags: u16) {
        quad(s, [[-half, y, -half], [-half, y, half], [half, y, half], [half, y, -half]], flags, 0);
    }

    pub fn roof(s: &mut Solid, half: f32, y: f32) {
        quad(s, [[-half, y, -half], [half, y, -half], [half, y, half], [-half, y, half]], YES, 0);
    }

    pub fn cube(s: &mut Solid, lo: [f32; 3], hi: [f32; 3], of: u64) {
        block(s, lo, hi, YES, of);
    }

    pub fn block(s: &mut Solid, lo: [f32; 3], hi: [f32; 3], flags: u16, of: u64) {
        let [a, b, c]: [f32; 3] = lo;
        let [x, y, z]: [f32; 3] = hi;
        quad(s, [[a, y, c], [a, y, z], [x, y, z], [x, y, c]], flags, of);
        quad(s, [[a, b, c], [x, b, c], [x, b, z], [a, b, z]], flags, of);
        quad(s, [[a, b, z], [x, b, z], [x, y, z], [a, y, z]], flags, of);
        quad(s, [[a, b, c], [a, y, c], [x, y, c], [x, b, c]], flags, of);
        quad(s, [[a, b, c], [a, b, z], [a, y, z], [a, y, c]], flags, of);
        quad(s, [[x, b, c], [x, y, c], [x, y, z], [x, b, z]], flags, of);
    }
}

#[cfg(test)]
mod tests {
    use super::made::{block as body, cube, floor, quad, roof};
    use super::*;
    use crate::body::CLIMB;
    use ootrr_core::difficulty::ground::Mesh;

    const NEAR: Span = Span { up: 1.0, down: 1.0 };

    fn look(s: &Solid, p: V3) -> Result<Place, &'static str> {
        judge(s, None, &LINK, p, NEAR)
    }

    fn plain() -> Solid {
        let mut s: Solid = Solid::default();
        floor(&mut s, 20.0, 0.0, YES);
        s
    }

    #[test]
    fn open_level_ground_is_a_place() {
        let p: Place = look(&plain(), [1.0, 0.4, 2.0]).unwrap();
        assert_eq!(p.at, [1.0, 0.0, 2.0]);
        assert!(p.slope < 0.01 && p.nav.is_none() && !p.moves);
    }

    #[test]
    fn ground_out_of_reach_or_seen_from_below_is_none() {
        assert_eq!(look(&plain(), [1.0, 1.4, 2.0]), Err("no ground there"));
        assert_eq!(look(&plain(), [1.0, -1.4, 2.0]), Err("no ground there"));
        let mut s: Solid = Solid::default();
        roof(&mut s, 20.0, 0.0);
        assert_eq!(look(&s, [0.0; 3]), Err("no ground there"));
    }

    #[test]
    fn a_steep_slope_is_refused_and_a_gentle_one_is_not() {
        for (deg, ok) in [(20.0f32, true), (29.0, true), (31.0, false), (60.0, false)] {
            let y: f32 = 20.0 * deg.to_radians().tan();
            let mut s: Solid = Solid::default();
            quad(&mut s, [[-20.0, -y, -20.0], [-20.0, -y, 20.0], [20.0, y, 20.0], [20.0, y, -20.0]], YES, 0);
            let got: Result<Place, &str> = look(&s, [0.5, 0.2, 0.5]);
            assert_eq!(got.is_ok(), ok, "{deg} {got:?}");
            if !ok {
                assert_eq!(got, Err("the ground is too steep"));
            }
        }
    }

    #[test]
    fn what_the_ground_is_made_of_counts() {
        for (flags, why) in [
            (YES | MOVES, "the ground moves or is switched"),
            (YES | HIDDEN, "the ground is an invisible wall"),
            (YES | VOID, "the ground is marked as a void"),
            (UNKNOWN, "the ground isn't known to stop Link"),
            (YES | UNKNOWN, "the ground isn't known to stop Link"),
            (UNKNOWN | CLIMB, "the ground isn't known to stop Link"),
            (0, "no ground there"),
        ] {
            let mut s: Solid = Solid::default();
            floor(&mut s, 20.0, 0.0, flags);
            assert_eq!(look(&s, [0.0; 3]), Err(why));
        }
        let mut s: Solid = Solid::default();
        floor(&mut s, 20.0, 0.0, YES | MOVES);
        assert!(judge(&s, None, &Body { moving: true, ..LINK }, [0.0; 3], NEAR).unwrap().moves);
    }

    #[test]
    fn a_low_ceiling_leaves_no_head_room() {
        for (y, ok) in [(1.9, false), (2.1, true)] {
            let mut s: Solid = plain();
            roof(&mut s, 20.0, y);
            assert_eq!(look(&s, [0.0; 3]).is_ok(), ok, "{y}");
        }
        let mut s: Solid = plain();
        roof(&mut s, 20.0, 1.9);
        assert_eq!(look(&s, [0.0; 3]), Err("no head room"));
    }

    #[test]
    fn a_wall_closer_than_the_radius_is_refused() {
        let mut s: Solid = plain();
        cube(&mut s, [2.0, -1.0, -5.0], [4.0, 5.0, 5.0], 3);
        assert_eq!(look(&s, [1.6, 0.0, 0.0]), Err("a wall or ceiling is within the radius"));
        assert!(look(&s, [1.4, 0.0, 0.0]).is_ok());
        assert!(judge(&s, None, &Body { radius: 1.0, ..LINK }, [1.4, 0.0, 0.0], NEAR).is_err());
    }

    #[test]
    fn what_blocks_is_told_with_its_distance() {
        let mut s: Solid = plain();
        cube(&mut s, [2.0, -1.0, -5.0], [4.0, 5.0, 5.0], 3);
        cube(&mut s, [1.0, -1.0, -5.0], [1.1, 5.0, 5.0], 4);
        cube(&mut s, [-9.0, 1.5, -5.0], [-5.0, 1.8, 5.0], 5);
        let told = |p: V3, b: &Body| block(&s, b, p, NEAR, judge(&s, None, b, p, NEAR).unwrap_err()).map(|b| (b.of, (b.far * 1e6).round() / 1e6));
        assert_eq!(told([1.7, 0.0, 0.0], &LINK), Some((3, 0.3)));
        assert_eq!(told([0.8, 0.0, 0.0], &LINK), Some((4, 0.2)));
        assert_eq!(told([1.5, 0.0, 0.0], &LINK), Some((4, 0.4)));
        assert_eq!(told([-7.0, 0.0, 0.0], &LINK), Some((5, 1.5)));
        assert_eq!(told([19.8, 0.0, 0.0], &LINK), None);
        let mut s: Solid = Solid::default();
        quad(&mut s, [[-9.0, 0.5, -9.0], [-9.0, 0.5, 9.0], [9.0, 0.5, 9.0], [9.0, 0.5, -9.0]], YES | MOVES, 6);
        assert_eq!(block(&s, &LINK, [0.0; 3], NEAR, SWITCHED), Some(Block { of: 6, far: 0.5 }));
    }

    #[test]
    fn a_place_whose_collision_was_not_read_says_so_and_nothing_else() {
        let mut s: Solid = plain();
        s.lost.push(Some([5.0, -20.0, 20.0, 20.0]));
        assert!(look(&s, [4.4, 0.0, 0.0]).is_ok());
        for x in [4.6, 10.0, 20.3] {
            assert_eq!(look(&s, [x, 0.0, 0.0]), Err("the collision of this tile can't be read"));
        }
        s.lost = vec![None];
        assert_eq!(look(&s, [0.0; 3]), Err("the collision of this map can't be read"));
    }

    #[test]
    fn a_thing_s_own_collision_is_left_out_when_it_is_asked_for() {
        let mut s: Solid = plain();
        cube(&mut s, [-1.0, -0.5, -1.0], [1.0, 1.0, 1.0], 3);
        assert!(look(&s, [0.0; 3]).is_err());
        let own: Result<Place, &str> = judge(&s, None, &Body { skip: 3, ..LINK }, [0.0; 3], NEAR);
        assert_eq!(own.map(|p| p.at[1]), Ok(0.0));
        let mut s: Solid = plain();
        cube(&mut s, [-1.0, -0.5, -1.0], [1.0, 0.2, 1.0], 3);
        let skip: Body = Body { skip: 3, ..LINK };
        assert_eq!(judge(&s, None, &skip, [0.0; 3], NEAR).map(|p| p.at[1]), Ok(0.0));
        let mut s: Solid = Solid::default();
        floor(&mut s, 2.0, 0.0, YES);
        quad(&mut s, [[2.0, 0.0, -20.0], [2.0, 0.0, 20.0], [20.0, 0.0, 20.0], [20.0, 0.0, -20.0]], YES, 3);
        assert!(look(&s, [1.8, 0.0, 0.0]).is_ok());
        assert_eq!(judge(&s, None, &skip, [1.8, 0.0, 0.0], NEAR), Err("an edge is within the radius"));
    }

    #[test]
    fn of_several_floors_the_nearest_is_stood_on() {
        let mut s: Solid = plain();
        floor(&mut s, 20.0, -0.8, YES);
        assert_eq!(look(&s, [0.0; 3]).unwrap().at[1], 0.0);
    }

    #[test]
    fn a_wide_body_fits_on_a_slope_and_not_below_a_high_ledge() {
        let y: f32 = 20.0 * 29.0f32.to_radians().tan();
        let mut s: Solid = Solid::default();
        quad(&mut s, [[-20.0, -y, -20.0], [-20.0, -y, 20.0], [20.0, y, 20.0], [20.0, y, -20.0]], YES, 0);
        let wide: Result<Place, &str> = judge(&s, None, &Body { radius: 2.0, height: 3.0, ..LINK }, [0.5, 0.2, 0.5], NEAR);
        assert!(wide.is_ok(), "{wide:?}");
        let mut s: Solid = Solid::default();
        floor(&mut s, 2.0, 0.0, YES);
        quad(&mut s, [[2.0, 3.0, -20.0], [2.0, 3.0, 20.0], [20.0, 3.0, 20.0], [20.0, 3.0, -20.0]], YES, 0);
        assert_eq!(look(&s, [1.8, 0.0, 0.0]), Err("an edge is within the radius"));
    }

    #[test]
    fn what_is_overhead_buries_only_when_it_is_still_seen_and_stops_link() {
        for (flags, ok) in [(YES, false), (YES | MOVES, true), (YES | HIDDEN, true), (UNKNOWN, true), (0, true)] {
            let mut s: Solid = plain();
            floor(&mut s, 40.0, 15.0, flags);
            assert_eq!(look(&s, [0.0; 3]).is_ok(), ok, "{flags}");
        }
        let mut s: Solid = plain();
        floor(&mut s, 20.0, 0.32, YES);
        assert_eq!(look(&s, [0.0, -0.1, 0.0]).map(|p| p.at[1]), Ok(0.0));
        let mut s: Solid = plain();
        quad(&mut s, [[0.2, 4.0, -9.0], [-0.2, 14.0, -9.0], [-0.2, 14.0, 9.0], [0.2, 4.0, 9.0]], YES, 0);
        let up: f64 = s.tri(2).1[1];
        assert!(up > 0.0 && up < 0.05, "{up}");
        assert!(look(&s, [0.0; 3]).is_ok());
    }

    #[test]
    fn the_inside_of_a_closed_body_is_refused_whatever_it_is_made_of() {
        for f in [YES, YES | MOVES, YES | HIDDEN, YES | MOVES | HIDDEN, UNKNOWN, YES | UNKNOWN | CLIMB] {
            for half in [2.0f32, 30.0, 70.0] {
                let mut s: Solid = Solid::default();
                floor(&mut s, 100.0, 0.0, YES);
                body(&mut s, [-half, -1.0, -half], [half, 4.0, half], f, 7);
                for p in [[0.0; 3], [0.3, 0.0, 0.7]] {
                    assert_eq!(look(&s, p), Err("inside or under something solid"), "{f} {half}");
                }
                assert!(look(&s, [half as f64 + 1.0, 0.0, 0.0]).is_ok());
                let own: Body = Body { skip: 7, ..LINK };
                assert!(judge(&s, None, &own, [0.0; 3], NEAR).is_ok());
                for height in [-2.0, 0.0] {
                    assert_eq!(judge(&s, None, &Body { height, ..LINK }, [0.0; 3], NEAR), Err("inside or under something solid"));
                }
            }
        }
        let mut s: Solid = plain();
        body(&mut s, [-2.0, -1.0, -2.0], [2.0, 4.0, 2.0], YES | MOVES, 7);
        body(&mut s, [-4.0, 2.5, -4.0], [4.0, 6.0, 4.0], YES | MOVES, 7);
        assert_eq!(look(&s, [0.0; 3]), Err("inside or under something solid"));
    }

    #[test]
    fn a_room_that_moves_and_a_ledge_that_moves_overhead_are_not_bodies_link_is_in() {
        for f in [YES | MOVES, YES | HIDDEN] {
            let mut s: Solid = plain();
            for (lo, hi) in [([-4.0f32, -1.0, -4.0], [4.0f32, 5.0, -3.0]), ([-4.0, -1.0, 3.0], [4.0, 5.0, 4.0]), ([-4.0, -1.0, -3.0], [-3.0, 5.0, 3.0]), ([3.0, -1.0, -3.0], [4.0, 5.0, 3.0]), ([-4.0, 4.0, -4.0], [4.0, 5.0, 4.0])] {
                body(&mut s, lo, hi, f, 7);
            }
            assert!(look(&s, [0.0; 3]).is_ok(), "{f}");
            let mut s: Solid = plain();
            for x in [-9.0f32, 3.0] {
                body(&mut s, [x, -1.0, -9.0], [x + 6.0, 5.0, 9.0], f, 7);
            }
            floor(&mut s, 20.0, 8.0, f);
            assert!(look(&s, [0.0; 3]).is_ok(), "{f}");
            let mut s: Solid = plain();
            for (a, b) in [([-8.0f32, -8.0f32], [-8.0f32, 8.0f32]), ([-8.0, 8.0], [8.0, 8.0]), ([8.0, 8.0], [8.0, -8.0]), ([8.0, -8.0], [-8.0, -8.0])] {
                quad(&mut s, [[b[0], 0.0, b[1]], [b[0], 4.0, b[1]], [a[0], 4.0, a[1]], [a[0], 0.0, a[1]]], f, 7);
            }
            body(&mut s, [-2.0, 6.0, -2.0], [2.0, 8.0, 2.0], f, 7);
            assert!(look(&s, [0.0; 3]).is_ok(), "{f}");
        }
    }

    #[test]
    fn the_backs_of_a_few_walls_or_of_hidden_and_moving_ones_are_not_outside() {
        let turned = |sides: usize, flags: u16| {
            let mut s: Solid = plain();
            for (a, b) in [([-8.0f32, -8.0f32], [-8.0f32, 8.0f32]), ([-8.0, 8.0], [8.0, 8.0]), ([8.0, 8.0], [8.0, -8.0]), ([8.0, -8.0], [-8.0, -8.0])].into_iter().take(sides) {
                quad(&mut s, [[b[0], 0.0, b[1]], [b[0], 9.0, b[1]], [a[0], 9.0, a[1]], [a[0], 0.0, a[1]]], flags, 0);
            }
            look(&s, [0.0; 3]).is_ok()
        };
        assert_eq!([(4, YES), (4, YES | HIDDEN), (4, YES | MOVES), (1, YES), (3, YES)].map(|(n, f)| turned(n, f)), [false, true, true, true, false]);
    }

    #[test]
    fn a_kerb_low_enough_to_step_on_is_no_wall() {
        for (y, ok) in [(0.3, true), (0.6, false)] {
            let mut s: Solid = plain();
            cube(&mut s, [0.3, -1.0, -5.0], [4.0, y, 5.0], 3);
            assert_eq!(look(&s, [0.0; 3]).is_ok(), ok, "{y}");
        }
    }

    #[test]
    fn an_edge_closer_than_the_radius_is_refused() {
        assert_eq!(look(&plain(), [19.7, 0.0, 0.0]), Err("an edge is within the radius"));
        assert!(look(&plain(), [19.4, 0.0, 0.0]).is_ok());
        let mut s: Solid = Solid::default();
        floor(&mut s, 2.0, 0.0, YES);
        floor(&mut s, 20.0, -5.0, YES);
        assert_eq!(look(&s, [1.8, 0.0, 0.0]), Err("an edge is within the radius"));
    }

    #[test]
    fn a_void_or_a_moving_floor_beside_the_place_is_an_edge() {
        for f in [VOID, MOVES] {
            let mut s: Solid = Solid::default();
            floor(&mut s, 2.0, 0.0, YES);
            quad(&mut s, [[2.0, 0.0, -20.0], [2.0, 0.0, 20.0], [20.0, 0.0, 20.0], [20.0, 0.0, -20.0]], YES | f, 0);
            assert_eq!(look(&s, [1.7, 0.0, 0.0]), Err("an edge is within the radius"));
        }
    }

    #[test]
    fn ground_under_the_land_is_refused() {
        let mut s: Solid = plain();
        floor(&mut s, 40.0, 15.0, YES);
        assert_eq!(look(&s, [0.0; 3]), Err("inside or under something solid"));
        let mut s: Solid = plain();
        floor(&mut s, 40.0, 15.0, YES);
        roof(&mut s, 40.0, 14.0);
        assert!(look(&s, [0.0; 3]).is_ok());
    }

    #[test]
    fn the_back_of_a_room_s_walls_is_outside_the_map() {
        let mut s: Solid = plain();
        cube(&mut s, [-8.0, -1.0, -8.0], [8.0, 40.0, 8.0], 3);
        assert_eq!(look(&s, [0.0; 3]), Err("inside or under something solid"));
        let mut room: Solid = plain();
        for (a, b) in [([-8.0f32, -8.0f32], [-8.0f32, 8.0f32]), ([-8.0, 8.0], [8.0, 8.0]), ([8.0, 8.0], [8.0, -8.0]), ([8.0, -8.0], [-8.0, -8.0])] {
            quad(&mut room, [[a[0], 0.0, a[1]], [a[0], 9.0, a[1]], [b[0], 9.0, b[1]], [b[0], 0.0, b[1]]], YES, 0);
        }
        let inner: Result<Place, &str> = look(&room, [0.0; 3]);
        let mut turned: Solid = plain();
        for (a, b) in [([-8.0f32, -8.0f32], [-8.0f32, 8.0f32]), ([-8.0, 8.0], [8.0, 8.0]), ([8.0, 8.0], [8.0, -8.0]), ([8.0, -8.0], [-8.0, -8.0])] {
            quad(&mut turned, [[b[0], 0.0, b[1]], [b[0], 9.0, b[1]], [a[0], 9.0, a[1]], [a[0], 0.0, a[1]]], YES, 0);
        }
        assert!(room.tri(2).1[0] > 0.9 && turned.tri(2).1[0] < -0.9);
        assert!(inner.is_ok(), "{inner:?}");
        assert_eq!(look(&turned, [0.0; 3]), Err("inside or under something solid"));
    }

    fn nav(half: f32) -> Nav {
        let verts: Vec<[f32; 3]> = vec![[-half, 0.0, -half], [half, 0.0, -half], [half, 0.0, half], [-half, 0.0, half]];
        Nav::build(&[Mesh { verts, faces: vec![vec![0, 1, 2, 3]], open: vec![vec![true; 4]], next: vec![vec![-1; 4]] }])
    }

    #[test]
    fn the_walk_mesh_is_told_and_its_patch_measured() {
        let n: Nav = nav(5.0);
        let on: Place = judge(&plain(), Some(&n), &LINK, [0.0; 3], NEAR).unwrap();
        assert_eq!(on.nav, Some(true));
        assert!((on.patch - 100.0).abs() < 0.01);
        assert_eq!(judge(&plain(), Some(&n), &LINK, [9.0, 0.0, 0.0], NEAR).unwrap().nav, Some(false));
        let mut s: Solid = plain();
        floor(&mut s, 20.0, -3.0, YES);
        roof(&mut s, 20.0, -0.2);
        assert_eq!(judge(&s, Some(&n), &LINK, [0.0, -3.0, 0.0], NEAR).unwrap().nav, Some(false));
    }

    #[test]
    fn of_two_layers_the_upper_one_is_stood_on() {
        let mut s: Solid = plain();
        floor(&mut s, 20.0, 0.2, YES);
        assert_eq!(look(&s, [0.0, -0.1, 0.0]).unwrap().at[1], 0.2f32 as f64);
    }

    #[test]
    fn the_open_way_looks_away_from_a_wall() {
        let mut s: Solid = plain();
        cube(&mut s, [2.0, -1.0, -30.0], [4.0, 5.0, 30.0], 3);
        assert!(open_way(&s, [0.0; 3])[0] <= 0.0);
        cube(&mut s, [-30.0, -1.0, 2.0], [4.0, 5.0, 4.0], 3);
        cube(&mut s, [-30.0, -1.0, -4.0], [4.0, 5.0, -2.0], 3);
        assert!(open_way(&s, [0.0; 3])[0] < -0.9);
        assert_eq!(open_way(&s, [0.0; 3]), open_way(&s, [0.0; 3]));
    }
}
