use crate::error::{Error, Res};
use crate::fres::bin::{put16, put32, u16_at, u32_at};
use crate::fres::half;
use crate::fres::merge::bounds;
use crate::fres::model::{self, Attr, Mesh, Model, Shape, Vtx};
use crate::fres::space::{dir, invert, pack10, point, Mat};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vert {
    pub at: [f64; 3],
    pub up: [f64; 3],
    pub uv: [f64; 2],
    /// The direction the texture's U grows along the surface, and the sign that turns the
    /// normal and it into the other texture direction. None picks any direction along the
    /// surface, which only suits a flat normal map.
    pub side: Option<([f64; 3], f64)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Geo {
    pub verts: Vec<Vert>,
    pub tris: Vec<[usize; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    pub verts: usize,
    pub tris: usize,
}

impl Geo {
    pub fn fits(&self, r: Room) -> bool {
        self.verts.len() <= r.verts && self.tris.len() <= r.tris
    }

    pub fn faced(mut self) -> Geo {
        for t in self.tris.iter_mut() {
            let [a, b, c]: [[f64; 3]; 3] = t.map(|i| self.verts[i].at);
            let (u, v): ([f64; 3], [f64; 3]) = ([0, 1, 2].map(|k| b[k] - a[k]), [0, 1, 2].map(|k| c[k] - a[k]));
            let n: [f64; 3] = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let up: [f64; 3] = [0, 1, 2].map(|k| t.iter().map(|i| self.verts[*i].up[k]).sum());
            if n[0] * up[0] + n[1] * up[1] + n[2] * up[2] < 0.0 {
                t.swap(1, 2);
            }
        }
        self
    }
}

fn bad(m: &str) -> Error {
    Error::Msg(format!("fres fill: {m}"))
}

struct Plan<'a> {
    shape: &'a Shape,
    vtx: &'a Vtx,
    p: Attr,
    n: Attr,
    t: Option<Attr>,
    u: Attr,
    i: Attr,
    spans: Vec<(usize, usize)>,
}

fn plan<'a>(b: &[u8], m: &'a Model, shape: &str) -> Res<Plan<'a>> {
    let s: &Shape = m.shapes.iter().find(|s| s.name == shape).ok_or_else(|| bad(&format!("the model has no shape {shape}")))?;
    let v: &Vtx = m.vtx.get(s.vbi as usize).ok_or_else(|| bad("the shape names a missing buffer"))?;
    if m.shapes.iter().filter(|x| x.vbi == s.vbi).count() != 1 {
        return Err(bad("the shape shares its vertices with another shape"));
    }
    let need = |n: &str, f: u32| Model::attr(v, n).filter(|a| a.format == f).ok_or_else(|| bad(&format!("the shape has no {n} of the known layout")));
    let (p, n, u, i): (Attr, Attr, Attr, Attr) = (need("_p0", 0x1505)?, need("_n0", 0x0e02)?, need("_u0", 0x1201)?, need("_i0", 0x0203)?);
    if v.skin != 1 || s.meshes.iter().any(|x| x.format != 1) {
        return Err(bad("the shape is not rigid with short indices"));
    }
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for x in &s.meshes {
        let end: usize = s.meshes.iter().map(|o| o.first).filter(|f| *f > x.first).min().unwrap_or(v.count);
        for j in 0..x.count {
            if u16_at(b, m.gpu + x.offset + 2 * j)? as usize + x.first >= end {
                return Err(bad("a level of detail reads the vertices of another one"));
            }
        }
        spans.push((x.first, end));
    }
    Ok(Plan { shape: s, vtx: v, p, n, t: Model::attr(v, "_t0").filter(|a| a.format == 0x0e02), u, i, spans })
}

pub fn rooms(b: &[u8], shape: &str) -> Res<Vec<Room>> {
    let m: Model = model::read(b)?;
    let p: Plan = plan(b, &m, shape)?;
    Ok(p.shape.meshes.iter().zip(&p.spans).map(|(x, s)| Room { verts: s.1 - s.0, tris: x.count / 3 }).collect())
}

fn side(up: [f64; 3]) -> [f64; 3] {
    let z: [f64; 3] = if up[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] };
    let c: [f64; 3] = [up[1] * z[2] - up[2] * z[1], up[2] * z[0] - up[0] * z[2], up[0] * z[1] - up[1] * z[0]];
    let l: f64 = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt().max(1e-9);
    c.map(|x| x / l)
}

fn level(b: &mut [u8], m: &Model, p: &Plan, x: &Mesh, span: (usize, usize), g: &Geo, pos: &mut [[f64; 3]]) -> Res<()> {
    let v: &Vtx = p.vtx;
    if g.verts.is_empty() || g.verts.len() > span.1 - span.0 || g.tris.len() > x.count / 3 {
        return Err(bad(&format!("{} vertices and {} triangles do not fit a level of {} and {}", g.verts.len(), g.tris.len(), span.1 - span.0, x.count / 3)));
    }
    if g.tris.iter().flatten().any(|i| *i >= g.verts.len()) {
        return Err(bad("a triangle names a missing vertex"));
    }
    let q0: usize = m.gpu + v.offset + v.stride * span.0;
    let bone: usize = *m.rigid.get(*b.get(q0 + p.i.offset).ok_or_else(|| bad("the buffer leaves the file"))? as usize).ok_or_else(|| bad("a vertex names a missing bone"))?;
    let back: Mat = invert(&m.bones[bone].world).ok_or_else(|| bad("the bone cannot be inverted"))?;
    for k in 0..span.1 - span.0 {
        let w: &Vert = g.verts.get(k).unwrap_or(&g.verts[0]);
        let q: usize = m.gpu + v.offset + v.stride * (span.0 + k);
        let local: [f64; 3] = point(&back, w.at);
        for (c, x) in local.iter().enumerate() {
            put16(b, q + p.p.offset + 2 * c, half::from_f32(*x as f32))?;
        }
        pos[span.0 + k] = [0, 1, 2].map(|c| half::to_f32(half::from_f32(local[c] as f32)) as f64);
        let up: [f64; 3] = dir(&back, w.up);
        let old: u32 = u32_at(b, q + p.n.offset)?;
        put32(b, q + p.n.offset, pack10(up, old))?;
        if let Some(t) = &p.t {
            let old: u32 = u32_at(b, q + t.offset)?;
            let word: u32 = match w.side {
                Some((s, sign)) => pack10(dir(&back, s), if sign < 0.0 { 0xc000_0000 } else { 0x4000_0000 }),
                None => pack10(side(up), old),
            };
            put32(b, q + t.offset, word)?;
        }
        for c in 0..2 {
            put16(b, q + p.u.offset + 2 * c, (w.uv[c].clamp(0.0, 1.0) * 65535.0).round() as u16)?;
        }
    }
    for j in 0..x.count {
        let i: usize = g.tris.get(j / 3).map_or(0, |t| t[j % 3]);
        put16(b, m.gpu + x.offset + 2 * j, i as u16)?;
    }
    Ok(())
}

pub fn fill(b: &mut [u8], shape: &str, lods: &[Geo]) -> Res<()> {
    let m: Model = model::read(b)?;
    let p: Plan = plan(b, &m, shape)?;
    if lods.len() != p.shape.meshes.len() {
        return Err(bad(&format!("the shape has {} levels of detail, {} were given", p.shape.meshes.len(), lods.len())));
    }
    let mut pos: Vec<[f64; 3]> = vec![[0.0; 3]; p.vtx.count];
    for ((x, span), g) in p.shape.meshes.iter().zip(&p.spans).zip(lods) {
        level(b, &m, &p, x, *span, g, &mut pos)?;
    }
    bounds(b, p.shape, m.gpu, &pos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fres::merge::check;
    use crate::fres::solid::torus;

    fn key() -> Option<Vec<u8>> {
        let root: std::path::PathBuf = crate::test_romfs::env_os().map(std::path::PathBuf::from).filter(|p| p.join("Model").is_dir())?;
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&root).unwrap();
        Some(rf.read_zs("Model/Obj_Dungeon_SmallKey.Obj_Dungeon_SmallKey.bfres.zs").unwrap())
    }

    fn read_back(b: &[u8], shape: &str, lod: usize) -> Geo {
        let m: Model = model::read(b).unwrap();
        let s: &Shape = m.shapes.iter().find(|s| s.name == shape).unwrap();
        let v: &Vtx = &m.vtx[s.vbi as usize];
        let x: &Mesh = &s.meshes[lod];
        let world: Mat = m.bones[m.rigid[0]].world;
        let vert = |i: usize| {
            let q: usize = m.gpu + v.offset + v.stride * i;
            let local: [f64; 3] = [0, 1, 2].map(|k| half::to_f32(u16_at(b, q + 2 * k).unwrap()) as f64);
            let w: u32 = u32_at(b, q + 8).unwrap();
            let up: [f64; 3] = dir(&world, [0, 10, 20].map(|s| crate::fres::space::snorm10(w, s)));
            Vert { at: point(&world, local), up, uv: [0, 1].map(|c| u16_at(b, q + 16 + 2 * c).unwrap() as f64 / 65535.0), side: None }
        };
        let tris: Vec<[usize; 3]> = (0..x.count / 3).map(|t| [0, 1, 2].map(|k| u16_at(b, m.gpu + x.offset + 2 * (3 * t + k)).unwrap() as usize)).collect();
        let n: usize = tris.iter().flatten().max().map_or(0, |i| i + 1);
        Geo { verts: (0..n).map(|i| vert(x.first + i)).collect(), tris }
    }

    fn outward(g: &Geo) -> usize {
        g.clone().faced().tris.iter().zip(&g.tris).filter(|(a, b)| a == b).count()
    }

    #[test]
    fn the_key_s_own_triangles_wind_the_way_faced_geometry_does() {
        let Some(b) = key() else { return };
        let m: Model = model::read(&b).unwrap();
        let g: Geo = read_back(&b, &m.shapes[0].name, 0);
        let real: Vec<&[usize; 3]> = g.tris.iter().filter(|t| t[0] != t[1] && t[1] != t[2]).collect();
        assert!(outward(&g) * 100 >= g.tris.len() * 97, "{} of {}", outward(&g), real.len());
    }

    #[test]
    fn a_shape_takes_new_geometry_level_by_level_and_keeps_its_file_layout() {
        let Some(key) = key() else { return };
        let m: Model = model::read(&key).unwrap();
        let name: String = m.shapes[0].name.clone();
        let rs: Vec<Room> = rooms(&key, &name).unwrap();
        assert_eq!(rs.len(), m.shapes[0].meshes.len());
        assert_eq!(rs.iter().map(|r| r.verts).sum::<usize>(), m.vtx[0].count);
        assert_eq!(rs[0], Room { verts: 654, tris: 928 });
        let ring = |r: &Room| [(32, 8), (16, 6), (8, 4), (6, 3)].into_iter().map(|(a, s)| torus([0.0, 0.4, 0.0], 0.2, 0.02, a, s)).find(|g| g.fits(*r)).unwrap();
        let lods: Vec<Geo> = rs.iter().map(ring).collect();
        let mut b: Vec<u8> = key.clone();
        fill(&mut b, &name, &lods).unwrap();
        check(&b).unwrap();
        assert_eq!(b.len(), key.len());
        assert_eq!(model::read(&b).unwrap().shapes[0].meshes.iter().map(|x| (x.offset, x.count, x.first)).collect::<Vec<_>>(), m.shapes[0].meshes.iter().map(|x| (x.offset, x.count, x.first)).collect::<Vec<_>>());
        for (k, want) in lods.iter().enumerate() {
            let got: Geo = read_back(&b, &name, k);
            let live: Vec<[usize; 3]> = got.tris.iter().copied().filter(|t| t != &[0, 0, 0]).collect();
            assert_eq!(live, want.tris.iter().copied().filter(|t| t != &[0, 0, 0]).collect::<Vec<_>>(), "level {k}");
            for (a, w) in got.verts.iter().zip(&want.verts) {
                assert!((0..3).all(|c| (a.at[c] - w.at[c]).abs() < 2e-3 && (a.up[c] - w.up[c]).abs() < 0.02), "level {k} {a:?} {w:?}");
                assert!((0..2).all(|c| (a.uv[c] - w.uv[c]).abs() < 1e-4));
            }
            assert_eq!(outward(want), want.tris.len());
        }
        assert!(fill(&mut b, &name, &lods[1..]).unwrap_err().to_string().contains("levels of detail"));
        let mut big: Vec<Geo> = lods.clone();
        big[8] = lods[0].clone();
        assert!(fill(&mut b, &name, &big).unwrap_err().to_string().contains("do not fit"));
        assert!(fill(&mut b, "Nope", &lods).is_err());
    }
}
