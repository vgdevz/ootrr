use std::collections::{HashMap as Map, HashSet as Set};

use crate::body::{Ground, MOVES, UNKNOWN, VOID, YES};
use crate::mat::{V3, add, cross, dot, len, mul, sub};
use crate::pit::Pit;
use crate::shape::{Tri, Tri64};

const CELL: f64 = 8.0;
const ON_EDGE: f64 = 1e-6;
const FLAT: f64 = 0.05;
const SEAM: f64 = 1e-4;
const MOST_CELLS: f64 = 4096.0;
const LOST_MAP: &str = "the collision of this map can't be read";
const LOST_TILE: &str = "the collision of this tile can't be read";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub far: f64,
    pub at: V3,
    pub normal: V3,
    pub flags: u16,
    pub of: u64,
}

#[derive(Default)]
pub struct Solid {
    tris: Vec<Tri>,
    flags: Vec<u16>,
    of: Vec<u64>,
    own: Set<u64>,
    held: Map<u64, Set<u64>>,
    pub open: bool,
    pub lost: Vec<Option<[f64; 4]>>,
    cells: Map<(i32, i32), Vec<u32>>,
    wide: Vec<u32>,
    pits: Vec<Pit>,
}

pub struct Tube {
    pub at: V3,
    pub radius: f64,
    pub height: f64,
    pub step: f64,
    pub rise: f64,
    pub level: f64,
    pub skip: u64,
    pub free: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub side: f64,
    pub up: f64,
    pub of: u64,
}

pub fn stops(flags: u16) -> bool {
    flags & (YES | UNKNOWN) != 0
}

pub fn unit(v: V3) -> V3 {
    let n: f64 = len(v);
    if n > 1e-12 { mul(v, 1.0 / n) } else { [0.0; 3] }
}

fn cell(v: f64) -> i32 {
    (v / CELL).floor() as i32
}

fn wide(t: &Tri) -> Tri64 {
    t.map(|p| p.map(|x| x as f64))
}

fn normal(t: &Tri64) -> V3 {
    unit(cross(sub(t[1], t[0]), sub(t[2], t[0])))
}

fn cut(p: &[V3], y: f64, keep_above: bool) -> Vec<V3> {
    let s: f64 = if keep_above { 1.0 } else { -1.0 };
    let mut out: Vec<V3> = Vec::new();
    for (i, a) in p.iter().enumerate() {
        let b: &V3 = &p[(i + 1) % p.len()];
        let (da, db): (f64, f64) = (s * (a[1] - y), s * (b[1] - y));
        if da >= 0.0 {
            out.push(*a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            out.push(add(*a, mul(sub(*b, *a), da / (da - db))));
        }
    }
    out
}

fn to_edge(x: f64, z: f64, a: &V3, b: &V3) -> f64 {
    let (dx, dz): (f64, f64) = (b[0] - a[0], b[2] - a[2]);
    let n: f64 = dx * dx + dz * dz;
    let t: f64 = if n > 0.0 { (((x - a[0]) * dx + (z - a[2]) * dz) / n).clamp(0.0, 1.0) } else { 0.0 };
    (x - a[0] - t * dx).hypot(z - a[2] - t * dz)
}

fn to_flat(x: f64, z: f64, p: &[V3]) -> f64 {
    let mut inside: bool = false;
    let mut best: f64 = f64::MAX;
    for (i, a) in p.iter().enumerate() {
        let b: &V3 = &p[(i + 1) % p.len()];
        best = best.min(to_edge(x, z, a, b));
        if (a[2] > z) != (b[2] > z) && x < a[0] + (z - a[2]) / (b[2] - a[2]) * (b[0] - a[0]) {
            inside = !inside;
        }
    }
    if inside { 0.0 } else { best }
}

impl Solid {
    pub fn add(&mut self, g: &Ground) {
        let mut runs: std::iter::Peekable<std::slice::Iter<(usize, u64)>> = g.of.iter().peekable();
        let mut of: u64 = 0;
        for (i, t) in g.tris.iter().enumerate() {
            while let Some(r) = runs.next_if(|r| r.0 <= i) {
                of = r.1;
            }
            self.put(*t, g.flags[i], of);
        }
    }

    pub fn hold(&mut self, boxed: u64, target: u64) {
        self.held.entry(boxed).or_default().insert(target);
    }

    fn held_by(&self, of: u64, target: u64) -> bool {
        target != 0 && self.held.get(&of).is_some_and(|s| s.contains(&target))
    }

    pub fn mine(&self, of: u64, skip: u64) -> bool {
        skip != 0 && (of == skip || self.held_by(of, skip))
    }

    pub fn gone(&self, of: u64, skip: u64, free: u64) -> bool {
        self.mine(of, skip) || self.held_by(of, free)
    }

    pub fn skips(&self, skip: u64, free: u64) -> Vec<u64> {
        let mut out: Vec<u64> = if skip != 0 { vec![skip] } else { Vec::new() };
        out.extend(self.held.iter().filter(|(b, _)| self.held_by(**b, skip) || self.held_by(**b, free)).map(|(b, _)| *b));
        out
    }

    pub fn add_pit(&mut self, p: Pit) {
        self.pits.push(p);
    }

    fn marked(&self, at: V3, flags: u16) -> u16 {
        if self.pits.iter().any(|p| p.holds(at)) { flags | VOID } else { flags }
    }

    pub fn put(&mut self, t: Tri, flags: u16, of: u64) {
        if self.open && flags & MOVES != 0 {
            return;
        }
        let k: u32 = self.tris.len() as u32;
        let axis = |a: usize| (t.iter().map(|p| p[a] as f64).fold(f64::MAX, f64::min), t.iter().map(|p| p[a] as f64).fold(f64::MIN, f64::max));
        let ((x0, x1), (z0, z1)): ((f64, f64), (f64, f64)) = (axis(0), axis(2));
        let wide: bool = ((x1 - x0) / CELL + 1.0) * ((z1 - z0) / CELL + 1.0) > MOST_CELLS;
        if wide {
            self.wide.push(k);
        } else {
            for x in cell(x0)..=cell(x1) {
                for z in cell(z0)..=cell(z1) {
                    self.cells.entry((x, z)).or_default().push(k);
                }
            }
        }
        self.tris.push(t);
        self.flags.push(flags);
        self.of.push(of);
        self.own.insert(of);
    }

    pub fn gap(&self, x: f64, z: f64, reach: f64) -> Option<&'static str> {
        self.lost.iter().find_map(|l| match l {
            None => Some(LOST_MAP),
            Some([a, b, c, d]) => (x >= a - reach && z >= b - reach && x <= c + reach && z <= d + reach).then_some(LOST_TILE),
        })
    }

    pub fn any_gap(&self) -> Option<&'static str> {
        self.lost.first().map(|l| if l.is_some() { LOST_TILE } else { LOST_MAP })
    }

    pub fn has(&self, of: u64) -> bool {
        self.own.contains(&of)
    }

    pub fn len(&self) -> usize {
        self.tris.len()
    }

    pub fn tri(&self, i: usize) -> (Tri64, V3, u16) {
        let t: Tri64 = wide(&self.tris[i]);
        (t, normal(&t), self.flags[i])
    }

    pub fn owner(&self, i: usize) -> u64 {
        self.of[i]
    }

    fn within(&self, x0: f64, z0: f64, x1: f64, z1: f64) -> Vec<u32> {
        let mut out: Vec<u32> = self.wide.clone();
        for x in cell(x0)..=cell(x1) {
            for z in cell(z0)..=cell(z1) {
                out.extend(self.cells.get(&(x, z)).into_iter().flatten());
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    pub fn line(&self, x: f64, z: f64) -> Vec<Hit> {
        let mut out: Vec<Hit> = Vec::new();
        for i in self.cells.get(&(cell(x), cell(z))).into_iter().flatten().chain(&self.wide) {
            let k: usize = *i as usize;
            let t: Tri64 = wide(&self.tris[k]);
            let [a, b, c]: Tri64 = t;
            let d: f64 = (b[2] - c[2]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[2] - c[2]);
            if d.abs() <= 1e-12 {
                continue;
            }
            let u: f64 = ((b[2] - c[2]) * (x - c[0]) + (c[0] - b[0]) * (z - c[2])) / d;
            let v: f64 = ((c[2] - a[2]) * (x - c[0]) + (a[0] - c[0]) * (z - c[2])) / d;
            if u >= -ON_EDGE && v >= -ON_EDGE && u + v <= 1.0 + ON_EDGE {
                let y: f64 = u * a[1] + v * b[1] + (1.0 - u - v) * c[1];
                out.push(Hit { far: y, at: [x, y, z], normal: normal(&t), flags: self.marked([x, y, z], self.flags[k]), of: self.of[k] });
            }
        }
        out.sort_by(|a, b| a.far.total_cmp(&b.far));
        out
    }

    pub fn floors(&self, x: f64, z: f64) -> Vec<Hit> {
        self.line(x, z).into_iter().filter(|h| stops(h.flags) && h.normal[1] > FLAT).collect()
    }

    fn cross_at(&self, k: usize, from: V3, dir: V3, max: f64) -> Option<Hit> {
        let t: Tri64 = wide(&self.tris[k]);
        let (e, f): (V3, V3) = (sub(t[1], t[0]), sub(t[2], t[0]));
        let p: V3 = cross(dir, f);
        let d: f64 = dot(e, p);
        if d.abs() < 1e-12 {
            return None;
        }
        let s: V3 = sub(from, t[0]);
        let u: f64 = dot(s, p) / d;
        let q: V3 = cross(s, e);
        let v: f64 = dot(dir, q) / d;
        let far: f64 = dot(f, q) / d;
        if u < -ON_EDGE || v < -ON_EDGE || u + v > 1.0 + ON_EDGE || far < 0.0 || far > max {
            return None;
        }
        let at: V3 = add(from, mul(dir, far));
        Some(Hit { far, at, normal: normal(&t), flags: self.marked(at, self.flags[k]), of: self.of[k] })
    }

    fn along(&self, from: V3, dir: V3, max: f64) -> impl Iterator<Item = usize> {
        let to: V3 = add(from, mul(dir, max));
        self.within(from[0].min(to[0]), from[2].min(to[2]), from[0].max(to[0]), from[2].max(to[2])).into_iter().map(|i| i as usize)
    }

    pub fn ray(&self, from: V3, dir: V3, max: f64, skip: &[u64]) -> Option<Hit> {
        let mut best: Option<Hit> = None;
        for k in self.along(from, dir, max) {
            if !stops(self.flags[k]) || skip.contains(&self.of[k]) {
                continue;
            }
            if let Some(h) = self.cross_at(k, from, dir, max).filter(|h| best.is_none_or(|b| h.far < b.far)) {
                best = Some(h);
            }
        }
        best
    }

    pub fn out_of(&self, of: u64, from: V3, dir: V3, max: f64) -> bool {
        let mut all: Vec<Hit> = self.along(from, dir, max).filter(|k| self.of[*k] == of && stops(self.flags[*k])).filter_map(|k| self.cross_at(k, from, dir, max)).collect();
        all.sort_by(|a, b| a.far.total_cmp(&b.far));
        all.dedup_by(|b, a| b.far - a.far < SEAM && (dot(a.normal, dir) > 0.0) == (dot(b.normal, dir) > 0.0));
        let back = |h: &Hit| dot(h.normal, dir) > 0.0;
        let depth: i32 = all.iter().map(|h| if back(h) { 1 } else { -1 }).sum();
        all.first().is_some_and(back) || depth > 0
    }

    fn touch(&self, k: usize, t: &Tube) -> Option<Touch> {
        let [x, y, z]: V3 = t.at;
        let top: f64 = y + t.height;
        if !stops(self.flags[k]) || self.gone(self.of[k], t.skip, t.free) {
            return None;
        }
        let w: Tri64 = wide(&self.tris[k]);
        let walked: bool = normal(&w)[1] >= t.level;
        let low: f64 = y + t.step + if walked { t.rise } else { 0.0 };
        if low >= top || w.iter().all(|p| p[1] < low) || w.iter().all(|p| p[1] > top) {
            return None;
        }
        let p: Vec<V3> = cut(&cut(&w, low, true), top, false);
        let side: f64 = to_flat(x, z, &p);
        let up: f64 = p.iter().map(|v| v[1] - y).fold(f64::MAX, f64::min);
        (!p.is_empty() && side < t.radius).then_some(Touch { side, up, of: self.of[k] })
    }

    pub fn touches(&self, t: &Tube) -> Vec<Touch> {
        let [x, _, z]: V3 = t.at;
        self.within(x - t.radius, z - t.radius, x + t.radius, z + t.radius).into_iter().filter_map(|i| self.touch(i as usize, t)).collect()
    }

    pub fn blocked(&self, t: &Tube) -> bool {
        let [x, _, z]: V3 = t.at;
        self.within(x - t.radius, z - t.radius, x + t.radius, z + t.radius).into_iter().any(|i| self.touch(i as usize, t).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(p: [[f32; 3]; 4], flags: u16) -> Solid {
        let mut s: Solid = Solid::default();
        s.put([p[0], p[1], p[2]], flags, 1);
        s.put([p[0], p[2], p[3]], flags, 1);
        s
    }

    fn wall(flags: u16) -> Solid {
        quad([[5.0, 0.0, -20.0], [5.0, 0.0, 20.0], [5.0, 10.0, 20.0], [5.0, 10.0, -20.0]], flags)
    }

    fn tube(at: V3, radius: f64) -> Tube {
        Tube { at, radius, height: 2.0, step: 0.35, rise: 0.0, level: 0.8, skip: 0, free: 0 }
    }

    #[test]
    fn a_ray_stops_at_the_nearest_thing_that_stops_link() {
        let mut s: Solid = wall(YES);
        s.put([[3.0, 0.0, -20.0], [3.0, 0.0, 20.0], [3.0, 10.0, 0.0]], 0, 2);
        let h: Hit = s.ray([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], 24.0, &[]).unwrap();
        assert!((h.far - 5.0).abs() < 1e-9 && h.of == 1);
        assert!(s.ray([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], 4.0, &[]).is_none());
        assert!(s.ray([0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], 24.0, &[]).is_none());
        assert!(s.ray([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], 24.0, &[4, 1]).is_none());
    }

    #[test]
    fn a_triangle_of_any_width_is_found_by_every_search_and_fills_no_cells() {
        for half in [300.0f32, 40000.0, 1e30] {
            let mut s: Solid = quad([[-half, 1.0, -half], [-half, 1.0, half], [half, 1.0, half], [half, 1.0, -half]], YES);
            assert!(s.cells.is_empty(), "{half}");
            s.put([[5.0, -half, -half], [5.0, -half, half], [5.0, half, 0.0]], YES, 2);
            if half > 1e6 {
                continue;
            }
            assert_eq!((s.floors(1.5, 0.5).len(), s.line(1.5, 0.5).len()), (1, 1));
            assert_eq!(s.ray([0.0, 9.0, 0.0], [1.0, 0.0, 0.0], 24.0, &[]).map(|h| h.of), Some(2));
            assert!(s.blocked(&tube([4.8, 9.0, 0.0], 0.5)) && s.touches(&tube([4.8, 9.0, 0.0], 0.5)).len() == 1);
            assert!(!s.blocked(&tube([4.0, 9.0, 0.0], 0.5)));
        }
        let s: Solid = quad([[-9.0, 1.0, -9.0], [-9.0, 1.0, 9.0], [9.0, 1.0, 9.0], [9.0, 1.0, -9.0]], YES);
        assert!(s.wide.is_empty() && !s.cells.is_empty());
    }

    #[test]
    fn what_moves_can_be_left_out() {
        for (open, flags, there) in [(false, YES | MOVES, true), (true, YES | MOVES, false), (true, YES, true)] {
            let mut s: Solid = Solid { open, ..Solid::default() };
            s.put([[-9.0, 1.0, -9.0], [0.0, 1.0, 9.0], [9.0, 1.0, -9.0]], flags, 2);
            assert_eq!(s.floors(0.0, 0.0).len(), usize::from(there));
        }
    }

    #[test]
    fn a_wall_blocks_by_its_distance_and_height() {
        let s: Solid = wall(YES);
        assert!(s.blocked(&tube([4.6, 0.0, 0.0], 0.5)));
        assert!(!s.blocked(&tube([4.4, 0.0, 0.0], 0.5)));
        assert!(!s.blocked(&tube([4.9, 11.0, 0.0], 0.5)));
        assert!(!s.blocked(&tube([4.9, -2.5, 0.0], 0.5)));
        assert!(!s.blocked(&Tube { skip: 1, ..tube([4.9, 0.0, 0.0], 0.5) }));
        assert!(!wall(0).blocked(&tube([4.9, 0.0, 0.0], 0.5)));
    }

    #[test]
    fn what_touches_is_told_with_its_distance_and_owner() {
        let got: Vec<Touch> = wall(YES).touches(&tube([4.6, 0.0, 0.0], 0.5));
        assert!(!got.is_empty() && got.iter().all(|t| t.of == 1 && (t.side - 0.4).abs() < 1e-9 && (t.up - 0.35).abs() < 1e-9), "{got:?}");
        assert!(wall(YES).touches(&tube([4.4, 0.0, 0.0], 0.5)).is_empty());
    }

    #[test]
    fn what_was_not_read_is_a_gap_where_it_lies() {
        let mut s: Solid = Solid::default();
        assert!(s.gap(0.0, 0.0, 9.0).is_none() && s.any_gap().is_none());
        s.lost.push(Some([0.0, 10.0, 5.0, 15.0]));
        assert_eq!(s.any_gap(), Some(LOST_TILE));
        for (x, z, r, there) in [(1.0, 11.0, 0.0, true), (-0.5, 11.0, 0.4, false), (-0.5, 11.0, 0.6, true), (5.5, 11.0, 0.4, false), (1.0, 9.5, 0.4, false), (1.0, 15.5, 0.4, false), (5.5, 15.5, 0.6, true)] {
            assert_eq!(s.gap(x, z, r), there.then_some(LOST_TILE), "{x} {z} {r}");
        }
        s.lost = vec![None];
        assert_eq!((s.gap(900.0, 0.0, 0.0), s.any_gap()), (Some(LOST_MAP), Some(LOST_MAP)));
    }

    #[test]
    fn a_flat_roof_blocks_a_tube_that_is_wholly_under_its_middle() {
        let s: Solid = quad([[-9.0, 1.5, -9.0], [9.0, 1.5, -9.0], [9.0, 1.5, 9.0], [-9.0, 1.5, 9.0]], YES);
        assert!(s.blocked(&tube([0.0, 0.0, 0.0], 0.5)));
        assert!(!s.blocked(&Tube { height: 1.4, ..tube([0.0, 0.0, 0.0], 0.5) }));
    }

    #[test]
    fn a_line_finds_every_height_lowest_first() {
        let mut s: Solid = quad([[-9.0, 3.0, -9.0], [-9.0, 3.0, 9.0], [9.0, 3.0, 9.0], [9.0, 3.0, -9.0]], YES);
        s.put([[-9.0, 1.0, -9.0], [9.0, 1.0, -9.0], [0.0, 1.0, 9.0]], YES, 2);
        let l: Vec<Hit> = s.line(0.0, 0.5);
        assert_eq!(l.iter().map(|h| (h.at[1] * 1e6).round()).collect::<Vec<f64>>(), [1e6, 3e6]);
        assert!(l[0].normal[1] < 0.0 && l[1].normal[1] > 0.0);
        assert_eq!(s.floors(0.0, 0.5).len(), 1);
    }
}
