use std::collections::BTreeMap as BM;

use crate::fres::fill::{Geo, Vert};
use crate::tex::image::Img;

const TEX_MID: f64 = 0.5;
const TEX_SPAN: f64 = 0.2;

pub fn torus(c: [f64; 3], big: f64, small: f64, segs: usize, sides: usize) -> Geo {
    let tau: f64 = std::f64::consts::TAU;
    let mut g: Geo = Geo::default();
    for i in 0..segs {
        let (sa, ca): (f64, f64) = (tau * i as f64 / segs as f64).sin_cos();
        for j in 0..sides {
            let (st, ct): (f64, f64) = (tau * j as f64 / sides as f64).sin_cos();
            let up: [f64; 3] = [ca * ct, sa * ct, st];
            let at: [f64; 3] = [c[0] + ca * big + up[0] * small, c[1] + sa * big + up[1] * small, c[2] + up[2] * small];
            g.verts.push(Vert { at, up, uv: [TEX_MID + TEX_SPAN * ca * (1.0 + 0.3 * ct), TEX_MID + TEX_SPAN * sa * (1.0 + 0.3 * ct)], side: None });
        }
    }
    let at = |i: usize, j: usize| (i % segs) * sides + j % sides;
    for i in 0..segs {
        for j in 0..sides {
            g.tris.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            g.tris.push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    g.faced()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    pub w: usize,
    pub v: Vec<f32>,
}

impl Mask {
    pub fn of(img: &Img, channel: usize) -> Option<Mask> {
        let on = |x: usize, y: usize| img.at(x, y)[channel] >= 128;
        let (mut x0, mut y0, mut x1, mut y1): (usize, usize, usize, usize) = (usize::MAX, usize::MAX, 0, 0);
        for y in 0..img.h {
            for x in 0..img.w {
                if on(x, y) {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
                }
            }
        }
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let w: usize = (x1 - x0).max(y1 - y0);
        let (ox, oy): (isize, isize) = ((x0 + x1) as isize / 2 - w as isize / 2, (y0 + y1) as isize / 2 - w as isize / 2);
        let mut v: Vec<f32> = Vec::with_capacity(w * w);
        for y in 0..w as isize {
            for x in 0..w as isize {
                let (sx, sy): (isize, isize) = (ox + x, oy + y);
                let inside: bool = sx >= 0 && sy >= 0 && (sx as usize) < img.w && (sy as usize) < img.h;
                v.push(if inside { img.at(sx as usize, sy as usize)[channel] as f32 / 255.0 } else { 0.0 });
            }
        }
        Some(Mask { w, v })
    }

    fn node(&self, n: usize, i: usize, j: usize) -> f64 {
        if i == 0 || j == 0 || i == n || j == n {
            return 0.0;
        }
        let cell: f64 = self.w as f64 / (n - 2) as f64;
        let (cx, cy): (f64, f64) = ((i as f64 - 1.0) * cell, (j as f64 - 1.0) * cell);
        let r: f64 = (cell / 2.0).max(0.5);
        let (x0, x1): (usize, usize) = ((cx - r).floor().max(0.0) as usize, ((cx + r).ceil() as usize).min(self.w));
        let (y0, y1): (usize, usize) = ((cy - r).floor().max(0.0) as usize, ((cy + r).ceil() as usize).min(self.w));
        if x1 <= x0 || y1 <= y0 {
            return 0.0;
        }
        let mut sum: f64 = 0.0;
        for y in y0..y1 {
            for x in x0..x1 {
                sum += self.v[y * self.w + x] as f64;
            }
        }
        sum / ((x1 - x0) * (y1 - y0)) as f64
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Spot {
    Node(usize, usize),
    Across(usize, usize),
    Down(usize, usize),
}

pub fn plate(m: &Mask, n: usize, c: [f64; 3], half: f64, front: bool) -> Geo {
    let n: usize = n.max(3);
    let vals: Vec<f64> = (0..=n).flat_map(|j| (0..=n).map(move |i| (i, j))).map(|(i, j)| m.node(n, i, j)).collect();
    let val = |i: usize, j: usize| vals[j * (n + 1) + i];
    let up: [f64; 3] = [0.0, 0.0, if front { 1.0 } else { -1.0 }];
    let place = |x: f64, y: f64| {
        let (u, v): (f64, f64) = (x / n as f64, y / n as f64);
        Vert { at: [c[0] + half * (2.0 * u - 1.0), c[1] + half * (1.0 - 2.0 * v), c[2]], up, uv: [TEX_MID + TEX_SPAN * (2.0 * u - 1.0), TEX_MID + TEX_SPAN * (2.0 * v - 1.0)], side: None }
    };
    let cut = |a: f64, b: f64| ((0.5 - a) / (b - a)).clamp(0.0, 1.0);
    let mut g: Geo = Geo::default();
    let mut seen: BM<Spot, usize> = BM::new();
    let mut put = |g: &mut Geo, s: Spot| -> usize {
        *seen.entry(s).or_insert_with(|| {
            let v: Vert = match s {
                Spot::Node(i, j) => place(i as f64, j as f64),
                Spot::Across(i, j) => place(i as f64 + cut(val(i, j), val(i + 1, j)), j as f64),
                Spot::Down(i, j) => place(i as f64, j as f64 + cut(val(i, j), val(i, j + 1))),
            };
            g.verts.push(v);
            g.verts.len() - 1
        })
    };
    for j in 0..n {
        for i in 0..n {
            let corners: [(usize, usize); 4] = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let edges: [Spot; 4] = [Spot::Across(i, j), Spot::Down(i + 1, j), Spot::Across(i, j + 1), Spot::Down(i, j)];
            let inside: [bool; 4] = corners.map(|(x, y)| val(x, y) >= 0.5);
            let mut poly: Vec<usize> = Vec::new();
            for k in 0..4 {
                if inside[k] {
                    poly.push(put(&mut g, Spot::Node(corners[k].0, corners[k].1)));
                }
                if inside[k] != inside[(k + 1) % 4] {
                    poly.push(put(&mut g, edges[k]));
                }
            }
            for k in 1..poly.len().saturating_sub(1) {
                if poly[0] != poly[k] && poly[k] != poly[k + 1] && poly[0] != poly[k + 1] {
                    g.tris.push([poly[0], poly[k], poly[k + 1]]);
                }
            }
        }
    }
    g.faced()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(g: &Geo) -> f64 {
        g.tris
            .iter()
            .map(|t| {
                let [a, b, c]: [[f64; 3]; 3] = t.map(|i| g.verts[i].at);
                ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0
            })
            .sum()
    }

    fn disc(w: usize, r: f64) -> Img {
        let mut im: Img = Img::new(w, w);
        for y in 0..w {
            for x in 0..w {
                let d: f64 = ((x as f64 + 0.5 - w as f64 / 2.0).powi(2) + (y as f64 + 0.5 - w as f64 / 2.0).powi(2)).sqrt();
                im.put(x, y, if d < r { [255, 255, 255, 255] } else { [0, 0, 0, 255] });
            }
        }
        im
    }

    #[test]
    fn a_torus_is_closed_and_faces_out() {
        let g: Geo = torus([1.0, 2.0, 3.0], 0.5, 0.1, 12, 6);
        assert_eq!((g.verts.len(), g.tris.len()), (72, 144));
        let mut edges: BM<(usize, usize), usize> = BM::new();
        for t in &g.tris {
            for k in 0..3 {
                *edges.entry((t[k].min(t[(k + 1) % 3]), t[k].max(t[(k + 1) % 3]))).or_insert(0) += 1;
            }
        }
        assert!(edges.values().all(|n| *n == 2));
        for v in &g.verts {
            let d: f64 = ((v.at[0] - 1.0).powi(2) + (v.at[1] - 2.0).powi(2)).sqrt();
            assert!(d > 0.39 && d < 0.61 && (v.at[2] - 3.0).abs() < 0.101, "{v:?}");
            assert!(v.uv.iter().all(|u| (0.0..=1.0).contains(u)));
        }
    }

    #[test]
    fn a_mask_is_cropped_to_its_shape_and_a_plate_covers_it() {
        let m: Mask = Mask::of(&disc(128, 40.0), 0).unwrap();
        assert!(m.w >= 79 && m.w <= 81, "{}", m.w);
        assert!(Mask::of(&Img::new(8, 8), 0).is_none());
        let want: f64 = std::f64::consts::PI * 0.25;
        let mut last: f64 = 1.0;
        for n in [10, 20, 40] {
            let g: Geo = plate(&m, n, [0.0; 3], 0.5 * n as f64 / (n - 2) as f64, true);
            let err: f64 = (area(&g) - want).abs() / want;
            assert!(err < last && err < 0.12, "{n}: {err}");
            last = err;
            let reach: f64 = 0.51 + 0.5 / (n - 2) as f64;
            assert!(g.verts.iter().all(|v| v.at[2] == 0.0 && v.up == [0.0, 0.0, 1.0] && v.at[0].abs() < reach && v.at[1].abs() < reach));
            for t in &g.tris {
                let [a, b, c]: [[f64; 3]; 3] = t.map(|i| g.verts[i].at);
                assert!((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]) >= 0.0);
            }
        }
        let back: Geo = plate(&m, 20, [0.0; 3], 0.5, false);
        let front: Geo = plate(&m, 20, [0.0; 3], 0.5, true);
        assert_eq!(back.tris.len(), front.tris.len());
        assert!(back.verts.iter().all(|v| v.up == [0.0, 0.0, -1.0]));
        assert_ne!(back.tris, front.tris);
    }
}
