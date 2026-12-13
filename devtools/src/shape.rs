use std::f64::consts::PI;

use ootrr_core::error::{Error, Res};

use crate::bin::{f32_at, floats, i32_at, rel32, slice, u16_at, u32_at};
use crate::mat::{V3, add, cross, dot, least, len, mul, sub};
use crate::tag::Tag;

pub const MESH: &str = "hknpMeshShape";
pub const COMPOUND: &str = "hknpCompoundShape";
pub const CAPSULE: &str = "hknpCapsuleShape";
pub const SPHERE: &str = "hknpSphereShape";
pub const CONVEX: [&str; 5] = ["hknpConvexShape", "hknpBoxShape", "hknpCylinderShape", CAPSULE, SPHERE];
const FLOATS: i32 = 0x7fff_ffff;
pub const FAR: f32 = 100_000.0;
const ROUND: f64 = 0.05;
const MAX_SIDES: usize = 512;
const LAYOUT: [(&str, &str, usize); 16] = [
    (COMPOUND, "instances", 56),
    ("hknpShapeInstance", "translation", 16),
    ("hknpShapeInstance", "scale", 32),
    ("hknpShapeInstance", "shapeTag", 44),
    ("hknpShapeInstance", "shape", 48),
    ("hknpConvexShape", "hull", 56),
    ("hknpConvexShape", "convexRadius", 104),
    (MESH, "vertexConversionUtil", 64),
    (MESH, "shapeTagTable", 96),
    (MESH, "geometrySections", 136),
    ("hknpMeshShape::GeometrySection", "primitives", 8),
    ("hknpMeshShape::GeometrySection", "vertexBuffer", 16),
    ("hknpMeshShape::GeometrySection", "sectionOffset", 32),
    ("hknpConvexHull", "planes", 8),
    ("hknpConvexHull", "faces", 16),
    ("hknpConvexHull", "indices", 24),
];

pub type Tri = [[f32; 3]; 3];
pub type Tri64 = [V3; 3];

pub fn check(t: &Tag) -> Res<()> {
    for (class, field, want) in LAYOUT {
        if let Some(got) = t.member(class, field)
            && got != want
        {
            return Err(Error::Msg(format!("{class}.{field} is at {got}, not {want}: the collision format is not the one this reader knows")));
        }
    }
    Ok(())
}

pub struct Mesh {
    pub tris: Vec<Tri>,
    pub mats: Vec<u16>,
}

fn verts(b: &[u8], s: usize, scale: V3, out: &mut Vec<[f32; 3]>) -> Res<()> {
    out.clear();
    let (o, n): (usize, usize) = rel32(b, s + 16)?;
    let base: [i32; 3] = [i32_at(b, s + 32)?, i32_at(b, s + 36)?, i32_at(b, s + 40)?];
    if base == [FLOATS; 3] {
        for c in slice(b, o, n / 12 * 12)?.chunks_exact(12) {
            out.push([0, 4, 8].map(|i| f32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]])));
        }
    } else {
        for c in slice(b, o, n / 6 * 6)?.chunks_exact(6) {
            let mut v: [f32; 3] = [0.0; 3];
            for i in 0..3 {
                let x: f64 = (u16::from_le_bytes([c[2 * i], c[2 * i + 1]]) as i64 + base[i] as i64) as f64 / scale[i];
                v[i] = x as f32;
                if v[i] as f64 != x {
                    return Err(Error::Format("a mesh section's vertices are not exact: this reader would move them"));
                }
            }
            out.push(v);
        }
    }
    if out.iter().flatten().any(|x| !x.is_finite() || x.abs() >= FAR) {
        return Err(Error::Format("a mesh section has a vertex too far out to be one"));
    }
    Ok(())
}

pub fn mesh(b: &[u8], o: usize) -> Res<Mesh> {
    let scale: V3 = floats(b, o + 64)?;
    let (so, sn): (usize, usize) = rel32(b, o + 136)?;
    let (to, tn): (usize, usize) = rel32(b, o + 96)?;
    let mut table: Vec<(u32, u16)> = Vec::new();
    for i in 0..tn {
        table.push((u32_at(b, to + 8 * i)?, u16_at(b, to + 8 * i + 4)?));
    }
    let mut total: usize = 0;
    for j in 0..sn {
        let (po, pn): (usize, usize) = rel32(b, so + 64 * j + 8)?;
        total += slice(b, po, 4 * pn)?.chunks_exact(4).map(|p| if p[2] != p[3] { 2 } else { 1 }).sum::<usize>();
    }
    let mut out: Mesh = Mesh { tris: Vec::with_capacity(total), mats: Vec::with_capacity(total) };
    let mut v: Vec<[f32; 3]> = Vec::new();
    for j in 0..sn {
        let s: usize = so + 64 * j;
        verts(b, s, scale, &mut v)?;
        let (po, pn): (usize, usize) = rel32(b, s + 8)?;
        let prims: &[u8] = slice(b, po, 4 * pn)?;
        if prims.iter().any(|i| *i as usize >= v.len()) {
            return Err(Error::Format("a mesh primitive points past its vertices"));
        }
        for second in [false, true] {
            for (i, p) in prims.chunks_exact(4).enumerate() {
                if second && p[2] == p[3] {
                    continue;
                }
                let k: u32 = ((j as u32) << 9) + 2 * i as u32;
                let at: usize = table.partition_point(|t| t.0 <= k);
                let mat: u16 = at.checked_sub(1).map(|i| table[i].1).ok_or(Error::Format("a mesh primitive has no material entry"))?;
                let c: [u8; 3] = if second { [p[0], p[2], p[3]] } else { [p[0], p[1], p[2]] };
                out.tris.push(c.map(|i| v[i as usize]));
                out.mats.push(mat);
            }
        }
    }
    Ok(out)
}

fn round(a: V3, c: V3, r: f64, scale: f64) -> Res<Vec<Tri64>> {
    if !(r > 0.0 && scale > 0.0 && (r * scale).is_finite()) {
        return Err(Error::Msg(format!("a capsule or sphere has radius {r} at scale {scale}")));
    }
    let sides: usize = 12.max(4 * (PI / (ROUND / (r * scale)).sqrt().atan() / 4.0).ceil() as usize);
    if sides > MAX_SIDES {
        return Err(Error::Msg(format!("a capsule or sphere of radius {:.0} needs {sides} sides", r * scale)));
    }
    let step: f64 = 2.0 * PI / sides as f64;
    let out: f64 = r / (step / 2.0).cos().powi(2);
    let d: V3 = sub(c, a);
    let ln: f64 = len(d);
    let flat: bool = ln <= 1e-6;
    let mid: V3 = mul(add(a, c), 0.5);
    let (a, c): (V3, V3) = if flat { (mid, mid) } else { (a, c) };
    let w: V3 = if flat { [0.0, 1.0, 0.0] } else { mul(d, 1.0 / ln) };
    let e: V3 = cross(w, if w[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] });
    let e: V3 = mul(e, 1.0 / len(e));
    let f: V3 = cross(w, e);
    let q: i64 = (sides / 4) as i64;
    let first: i64 = if flat { 1 } else { 0 };
    let levels: Vec<(V3, i64)> = (1 - q..1).map(|k| (a, k)).chain((first..q).map(|k| (c, k))).collect();
    let ring = |p: V3, k: i64| -> Vec<V3> {
        let (s, n): (f64, f64) = (k as f64 * step).sin_cos();
        (0..sides)
            .map(|t| {
                let (y, x): (f64, f64) = (t as f64 * step).sin_cos();
                let dir: V3 = add(mul(add(mul(e, x), mul(f, y)), n), mul(w, s));
                add(p, mul(dir, out))
            })
            .collect()
    };
    let rings: Vec<Vec<V3>> = levels.iter().map(|(p, k)| ring(*p, *k)).collect();
    let nx = |t: usize| (t + 1) % sides;
    let (lo, hi): (&Vec<V3>, &Vec<V3>) = (&rings[0], &rings[rings.len() - 1]);
    let (south, north): (V3, V3) = (sub(a, mul(w, out)), add(c, mul(w, out)));
    let mut tris: Vec<Tri64> = (0..sides).map(|t| [south, lo[nx(t)], lo[t]]).collect();
    for pair in rings.windows(2) {
        tris.extend((0..sides).map(|t| [pair[0][t], pair[0][nx(t)], pair[1][nx(t)]]));
    }
    for pair in rings.windows(2) {
        tris.extend((0..sides).map(|t| [pair[0][t], pair[1][nx(t)], pair[1][t]]));
    }
    tris.extend((0..sides).map(|t| [hi[t], hi[nx(t)], north]));
    Ok(tris)
}

pub fn convex(b: &[u8], o: usize, kind: &str, scale: f64) -> Res<Vec<Tri64>> {
    let h: usize = o + 56;
    let r: f64 = f32_at(b, o + 104)? as f64;
    let (vo, vn): (usize, usize) = rel32(b, h)?;
    let mut v: Vec<V3> = Vec::new();
    for i in 0..vn {
        v.push(floats(b, vo + 12 * i)?);
    }
    if !r.is_finite() || v.iter().flatten().any(|x| !x.is_finite()) {
        return Err(Error::Format("a convex hull has a corner or a radius that is no number"));
    }
    if kind == CAPSULE || kind == SPHERE {
        if v.len() != if kind == SPHERE { 1 } else { 2 } {
            return Err(Error::Msg(format!("a {kind} has {} hull points", v.len())));
        }
        return round(v[0], v[v.len() - 1], r, scale);
    }
    let (po, pn): (usize, usize) = rel32(b, h + 8)?;
    let (fo, nf): (usize, usize) = rel32(b, h + 16)?;
    let (io, ni): (usize, usize) = rel32(b, h + 24)?;
    if pn < nf {
        return Err(Error::Format("a convex hull has fewer planes than faces"));
    }
    let idx: &[u8] = slice(b, io, ni)?;
    let mut faces: Vec<&[u8]> = Vec::new();
    let mut planes: Vec<(V3, f64)> = Vec::new();
    for j in 0..nf {
        let first: usize = u16_at(b, fo + 4 * j)? as usize;
        let n: usize = slice(b, fo + 4 * j + 2, 1)?[0] as usize;
        let fc: &[u8] = idx.get(first..first + n).ok_or(Error::Format("a convex hull's face points past its list of corners"))?;
        if fc.iter().any(|i| *i as usize >= vn) {
            return Err(Error::Format("a convex hull's face points past its corners"));
        }
        faces.push(fc);
        let p: [f64; 4] = floats(b, po + 16 * j)?;
        if p.iter().any(|x| !x.is_finite()) {
            return Err(Error::Format("a convex hull has a plane that is no number"));
        }
        planes.push(([p[0], p[1], p[2]], p[3]));
    }
    if v.iter().any(|x| planes.iter().any(|p| dot(*x, p.0) + p.1 > 0.02)) {
        return Err(Error::Format("a convex hull's planes do not hold its corners"));
    }
    let mut touch: Vec<Vec<usize>> = vec![Vec::new(); vn];
    for (j, fc) in faces.iter().enumerate() {
        for i in *fc {
            touch[*i as usize].push(j);
        }
    }
    for (x, js) in v.iter_mut().zip(&touch).filter(|t| !t.1.is_empty()) {
        let rows: Vec<V3> = js.iter().map(|j| planes[*j].0).collect();
        let rhs: Vec<f64> = js.iter().map(|j| -(planes[*j].1 - r + dot(planes[*j].0, *x))).collect();
        *x = add(*x, least(&rows, &rhs));
    }
    let mut out: Vec<Tri64> = Vec::new();
    for fc in &faces {
        for k in 1..fc.len().saturating_sub(1) {
            out.push([v[fc[0] as usize], v[fc[k] as usize], v[fc[k + 1] as usize]]);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ball_is_never_inside_its_true_surface() {
        let c: V3 = [1.0, 2.0, 3.0];
        for r in [0.2, 1.0, 12.5] {
            for t in round(c, c, r, 1.0).unwrap() {
                let n: V3 = cross(sub(t[1], t[0]), sub(t[2], t[0]));
                let d: f64 = dot(mul(n, 1.0 / len(n)), sub(t[0], c));
                assert!(d >= r - 1e-9, "{d} {r}");
            }
        }
        assert!(round(c, c, 0.0, 1.0).is_err());
        assert!(round(c, c, 1e6, 1.0).is_err());
    }

    fn hull() -> Vec<u8> {
        let mut b: Vec<u8> = vec![0; 256];
        let mut put = |at: usize, v: &[u8]| b[at..at + v.len()].copy_from_slice(v);
        for (k, at, n) in [(56, 112, 3), (64, 160, 1), (72, 176, 1), (80, 192, 3)] {
            put(k, &(at - k as i32).to_le_bytes());
            put(k + 4, &i32::to_le_bytes(n));
        }
        for (i, x) in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0].iter().enumerate() {
            put(112 + 4 * i, &x.to_le_bytes());
        }
        put(164, &1f32.to_le_bytes());
        put(178, &[3]);
        put(192, &[0, 1, 2]);
        b
    }

    #[test]
    fn a_hull_s_face_past_its_list_of_corners_is_an_error() {
        let mut b: Vec<u8> = hull();
        assert_eq!(convex(&b, 0, CONVEX[0], 1.0).unwrap(), [[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]]);
        b[178] = 4;
        assert!(convex(&b, 0, CONVEX[0], 1.0).is_err());
        b[178] = 3;
        b[176] = 1;
        assert!(convex(&b, 0, CONVEX[0], 1.0).is_err());
    }

    #[test]
    fn a_hull_with_a_corner_that_is_no_number_is_an_error() {
        for x in [f32::NAN, f32::NEG_INFINITY] {
            for at in [112, 120, 144, 104, 160, 172] {
                let mut b: Vec<u8> = hull();
                b[at..at + 4].copy_from_slice(&x.to_le_bytes());
                assert!(convex(&b, 0, CONVEX[0], 1.0).is_err(), "{x} at {at}");
            }
        }
    }

    #[test]
    fn a_ball_at_no_number_is_an_error() {
        let mut b: Vec<u8> = hull();
        b[60] = 1;
        b[104..108].copy_from_slice(&1f32.to_le_bytes());
        assert!(convex(&b, 0, SPHERE, 1.0).is_ok());
        b[112..116].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(convex(&b, 0, SPHERE, 1.0).is_err());
    }

    #[test]
    fn a_capsule_reaches_past_both_ends() {
        let t: Vec<Tri64> = round([0.0; 3], [0.0, 10.0, 0.0], 1.0, 1.0).unwrap();
        let ys: Vec<f64> = t.iter().flatten().map(|p| p[1]).collect();
        assert!(ys.iter().cloned().fold(f64::MAX, f64::min) <= -1.0);
        assert!(ys.iter().cloned().fold(f64::MIN, f64::max) >= 11.0);
    }
}
