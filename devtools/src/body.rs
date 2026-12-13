use std::collections::HashMap as Map;

use ootrr_core::byml::Node;
use ootrr_core::error::{Error, Res};

use crate::actors::Actors;
use crate::bin::{floats, i64_at, rel64, slice, u16_at, u32_at};
use crate::files::Files;
use crate::maps::{num, vec3};
use crate::mat::{M3, V3, add, by, det, euler, quat, stretch, times};
use crate::shape::{self, COMPOUND, CONVEX, MESH, Mesh, Tri, Tri64};
use crate::tag::Tag;

const MOVING: u32 = 2;
const LINK_LAYERS: [u32; 3] = [MOVING, 6, 7];
const PLAYER_BIT: u32 = 1 << 3;
const BODY_BIT: u32 = 1;
const CLIMB_BIT: u32 = 0x20;
const CLIMB_ONLY: u32 = BODY_BIT | CLIMB_BIT;
const PLACE_ERROR: f64 = 0.05;
const TABLE0: usize = 0xcab0;
const FRAME_COUNTS: usize = 0xc000;
const FRAMES: usize = 0xc020;
const FRAME: usize = 40;
const GROUPS: usize = 64;
const NO_FRAME: u32 = 0xffff;
const DEPTH: usize = 8;
pub const NO: u16 = 0;
pub const YES: u16 = 1;
pub const UNKNOWN: u16 = 2;
pub const MOVES: u16 = 4;
pub const TERRAIN: u16 = 8;
pub const CLIMB: u16 = 16;
pub const HIDDEN: u16 = 32;
pub const VOID: u16 = 64;
const VOID_TAG: u64 = 1 << 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub actor: String,
    pub at: V3,
    pub rotate: V3,
    pub scale: V3,
}

pub type Places = Map<u64, Place>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ground {
    pub tris: Vec<Tri>,
    pub flags: Vec<u16>,
    pub undecoded: Vec<String>,
    pub of: Vec<(usize, u64)>,
    pub mats: Vec<Option<[u32; 2]>>,
}

pub fn add_places(doc: &Node, out: &mut Places) {
    for a in doc.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
        let Some(Node::U64(h)) = a.get("Hash") else {
            continue;
        };
        let actor: String = a.get("Gyaml").and_then(Node::as_str).unwrap_or("").to_string();
        let scale: V3 = match a.get("Scale") {
            Some(n) if num(n).is_some() => [num(n).unwrap_or(1.0); 3],
            n => vec3(n).unwrap_or([1.0; 3]),
        };
        out.insert(*h, Place { actor, at: vec3(a.get("Translate")).unwrap_or([0.0; 3]), rotate: vec3(a.get("Rotate")).unwrap_or([0.0; 3]), scale });
    }
}

struct Tables<'a> {
    b: &'a [u8],
    off: [usize; 7],
    size: [usize; 7],
}

fn tables(b: &[u8]) -> Res<Tables<'_>> {
    let mut t: Tables = Tables { b, off: [0; 7], size: [0; 7] };
    for i in 0..7 {
        t.off[i] = u32_at(b, 0x0c + 4 * i)? as usize;
        t.size[i] = u32_at(b, 0x28c + 4 * i)? as usize;
    }
    Ok(t)
}

impl Tables<'_> {
    fn row<const N: usize>(&self, t: usize, i: usize) -> Res<[u32; N]> {
        if (i + 1) * 4 * N > self.size[t] {
            return Err(Error::Msg(format!("collision: row {i} of table {t} is past its end")));
        }
        let mut out: [u32; N] = [0; N];
        for (k, v) in out.iter_mut().enumerate() {
            *v = u32_at(self.b, self.off[t] + (i * N + k) * 4)?;
        }
        Ok(out)
    }

    fn rows(&self, t: usize, width: usize) -> usize {
        self.size[t] / width
    }

    fn solid(&self, rec: &[u32; 5]) -> Res<Vec<u16>> {
        let n: usize = self.rows(6, 16);
        let s: usize = (rec[3] as usize).min(n);
        let e: usize = (rec[3] as usize).saturating_add(rec[4] as usize).min(n);
        (s..e).map(|i| self.row::<4>(6, i).map(link_solid)).collect()
    }

    fn voids(&self, rec: &[u32; 5]) -> Res<Vec<bool>> {
        let n: usize = self.rows(6, 16);
        if self.size[5] % 16 != 0 || self.rows(5, 16) != n {
            return Ok(Vec::new());
        }
        let s: usize = (rec[3] as usize).min(n);
        let e: usize = (rec[3] as usize).saturating_add(rec[4] as usize).min(n);
        (s..e).map(|i| self.row::<4>(5, i).map(is_void)).collect()
    }

    fn mats(&self, rec: &[u32; 5]) -> Res<Vec<[u32; 2]>> {
        let n: usize = self.rows(6, 16);
        if self.size[5] % 16 != 0 || self.rows(5, 16) != n {
            return Ok(Vec::new());
        }
        let s: usize = (rec[3] as usize).min(n);
        let e: usize = (rec[3] as usize).saturating_add(rec[4] as usize).min(n);
        (s..e).map(|i| self.row::<4>(5, i).map(|r| [r[0], r[1]])).collect()
    }

    fn frame(&self, link: &[u32; 8]) -> Res<(M3, V3)> {
        let g: usize = link[6] as usize;
        let hash: u64 = (link[3] as u64) << 32 | link[2] as u64;
        let bad = |why: &str| Error::Msg(format!("placement {hash:#018x}: the frame of group {g} cannot be read, {why}"));
        let counts: [usize; 3] = [self.rows(1, 32), self.rows(4, 20), self.rows(6, 16)];
        let mut same: bool = self.size[0] == TABLE0;
        for (i, n) in counts.iter().enumerate() {
            same = same && u32_at(self.b, self.off[0] + FRAME_COUNTS + 16 + 4 * i)? as usize == *n;
        }
        if !same {
            return Err(bad("the first table is not the shape this reader knows"));
        }
        if g >= GROUPS {
            return Err(bad("the table has no room for it"));
        }
        let o: usize = self.off[0] + FRAMES + FRAME * g;
        let v: [f64; 6] = floats(self.b, o)?;
        let id: u32 = u32_at(self.b, o + 24)?;
        if id == NO_FRAME || id & 0xffff != link[5] || v.iter().any(|x| !x.is_finite()) {
            return Err(bad("its record is not the one its link row names"));
        }
        Ok((euler([v[3], v[4], v[5]]), [v[0], v[1], v[2]]))
    }
}

fn link_solid(f: [u32; 4]) -> u16 {
    if f[0] == 0 {
        YES
    } else if f[0] & PLAYER_BIT == 0 || f[2] & BODY_BIT == 0 {
        NO
    } else if f[2] & !CLIMB_ONLY == 0 {
        if f[2] & CLIMB_BIT != 0 { UNKNOWN | CLIMB } else { UNKNOWN }
    } else {
        YES
    }
}

fn is_void(r: [u32; 4]) -> bool {
    ((r[3] as u64) << 32 | r[2] as u64) & VOID_TAG != 0
}

fn instance(b: &[u8], e: usize) -> Res<(M3, V3)> {
    let mut m: M3 = quat(floats(b, e)?)?;
    let s: V3 = floats(b, e + 32)?;
    for r in m.iter_mut() {
        for (v, k) in r.iter_mut().zip(s) {
            *v *= k;
        }
    }
    Ok((m, floats(b, e + 16)?))
}

fn shape_at(b: &[u8], e: usize) -> Res<usize> {
    usize::try_from((e as i64 + 48).wrapping_add(i64_at(b, e + 48)?)).map_err(|_| Error::Format("an instance's shape is before the file"))
}

struct Put<'a> {
    b: &'a [u8],
    kinds: &'a Map<usize, &'a str>,
    solid: &'a [u16],
    voids: &'a [bool],
    mats: &'a [[u32; 2]],
    marks: u16,
}

impl Put<'_> {
    fn place(&self, t: Tri64, m: &M3, at: V3, flip: bool) -> Tri {
        let p: Tri64 = t.map(|v| add(by(m, v), at));
        let q: Tri64 = if flip { [p[2], p[1], p[0]] } else { p };
        q.map(|v| v.map(|x| x as f32))
    }

    fn shape(&self, o: usize, m: &M3, at: V3, depth: usize, out: &mut Ground) -> Res<()> {
        if depth > DEPTH {
            return Err(Error::Format("compounds nested deeper than 8"));
        }
        let kind: &str = self.kinds.get(&o).copied().unwrap_or("");
        let flip: bool = det(m) < 0.0;
        if kind == COMPOUND {
            let (io, n): (usize, usize) = rel64(self.b, o + 56)?;
            for j in 0..n {
                let e: usize = io + 64 * j;
                let (m2, t2): (M3, V3) = instance(self.b, e)?;
                self.shape(shape_at(self.b, e)?, &times(m, &m2), add(by(m, t2), at), depth + 1, out)?;
            }
        } else if kind == MESH {
            let d: Mesh = shape::mesh(self.b, o)?;
            for (t, k) in d.tris.iter().zip(&d.mats) {
                let s: u16 = *self.solid.get(*k as usize).ok_or_else(|| Error::Msg(format!("a mesh uses material {k} of {}", self.solid.len())))?;
                out.tris.push(self.place(t.map(|v| v.map(|x| x as f64)), m, at, flip));
                let v: u16 = if self.voids.get(*k as usize) == Some(&true) { VOID } else { 0 };
                out.flags.push(s | self.marks | v);
                out.mats.push(self.mats.get(*k as usize).copied());
            }
        } else if CONVEX.contains(&kind) {
            let s: u16 = self.solid.iter().copied().max().unwrap_or(NO) | if self.voids.contains(&true) { VOID } else { 0 };
            let one: Option<[u32; 2]> = self.mats.first().copied().filter(|f| self.mats.iter().all(|x| x == f));
            for t in shape::convex(self.b, o, kind, stretch(m))? {
                out.tris.push(self.place(t, m, at, flip));
                out.flags.push(s | self.marks);
                out.mats.push(one);
            }
        } else {
            out.undecoded.push(format!("shape kind {kind}"));
        }
        Ok(())
    }
}

fn starts(b: &[u8]) -> Vec<usize> {
    b.windows(4).enumerate().filter(|w| w.0 >= 4 && w.1 == b"TAG0").map(|w| w.0 - 4).collect()
}

pub struct World<'a> {
    pub places: &'a Places,
    pub origin: Option<V3>,
    pub fs: &'a mut Files,
    pub actors: &'a mut Actors,
}

impl World<'_> {
    fn instance(&mut self, t: &Tables, e: usize, kinds: &Map<usize, &str>, out: &mut Ground) -> Res<()> {
        let rec: [u32; 5] = t.row(4, u16_at(t.b, e + 44)? as usize)?;
        let layer: u32 = rec[1] >> 8 & 0xff;
        if !LINK_LAYERS.contains(&layer) {
            return Ok(());
        }
        let link: [u32; 8] = t.row(1, (rec[2] & 0xffff) as usize)?;
        let hash: u64 = (link[3] as u64) << 32 | link[2] as u64;
        let act: Option<&Place> = self.places.get(&hash);
        if act.is_none() {
            out.undecoded.push(format!("placement {hash:#018x} is not in the map file"));
        }
        let (mut m, mut at): (M3, V3) = instance(t.b, e)?;
        if link[6] != 0 {
            let (r, p0): (M3, V3) = t.frame(&link)?;
            at = add(by(&r, at), p0);
            m = times(&r, &m);
        }
        let excused: bool = layer == MOVING || rec[1] >> 24 == 0;
        let moved: bool = act.is_some_and(|a| (0..3).any(|i| (at[i] - a.at[i]).abs() > PLACE_ERROR));
        if moved && !excused {
            return Err(Error::Msg(format!("{} {hash:#018x}: its collision is not where the map file puts it", act.map(|a| a.actor.as_str()).unwrap_or("?"))));
        }
        let moves: bool = excused || act.map(|a| self.actors.may_move(self.fs, &a.actor)).transpose()?.unwrap_or(false);
        let (solid, voids, mats): (Vec<u16>, Vec<bool>, Vec<[u32; 2]>) = (t.solid(&rec)?, t.voids(&rec)?, t.mats(&rec)?);
        let before: usize = out.tris.len();
        out.of.push((before, hash));
        let hidden: bool = act.map(|a| self.actors.air_wall(self.fs, &a.actor)).transpose()?.unwrap_or(false);
        let marks: u16 = if moves { MOVES } else { 0 } | if hidden { HIDDEN } else { 0 };
        let put: Put = Put { b: t.b, kinds, solid: &solid, voids: &voids, mats: &mats, marks };
        put.shape(shape_at(t.b, e)?, &m, at, 0, out)?;
        if moved && out.tris.len() == before {
            return Err(Error::Msg(format!("{hash:#018x}: it is not where the map file puts it and no shape of it was read")));
        }
        Ok(())
    }

    pub fn read(&mut self, b: &[u8]) -> Res<Ground> {
        if slice(b, 0, 6)? != b"Phive\0" {
            return Err(Error::Format("not a collision file"));
        }
        let t: Tables = tables(b)?;
        let pos: Vec<usize> = starts(b);
        if pos.is_empty() {
            return Err(Error::Format("no tag file in the collision file"));
        }
        let mut out: Ground = Ground::default();
        let mut terrains: usize = 0;
        for (body, p) in pos.iter().enumerate() {
            let tag: Tag = Tag::parse(b, *p)?;
            shape::check(&tag)?;
            let kinds: Map<usize, &str> = tag.shapes();
            let root: usize = tag.items.get(1).ok_or(Error::Format("a tag file with no items"))?.1;
            match kinds.get(&root).copied() {
                Some(MESH) => {
                    terrains += 1;
                    if terrains > 1 {
                        continue;
                    }
                    let at: V3 = self.origin.ok_or(Error::Format("a terrain mesh and no tile grid, so its origin has no source"))?;
                    out.of.push((out.tris.len(), 0));
                    for tri in shape::mesh(b, root)?.tris {
                        out.tris.push(tri.map(|v| [0, 1, 2].map(|i| (v[i] as f64 + at[i]) as f32)));
                        out.flags.push(YES | TERRAIN);
                        out.mats.push(None);
                    }
                }
                Some(COMPOUND) => {
                    let (io, n): (usize, usize) = rel64(b, root + 56)?;
                    for j in 0..n {
                        self.instance(&t, io + 64 * j, &kinds, &mut out)?;
                    }
                }
                k => out.undecoded.push(format!("body {body}: {}", k.unwrap_or("unknown"))),
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_stops_link_is_told_by_the_filter() {
        assert_eq!(link_solid([0, 0, 0, 0]), YES);
        assert_eq!(link_solid([8, 0, 1, 0]), UNKNOWN);
        assert_eq!(link_solid([8, 0, 0x21, 0]), UNKNOWN | CLIMB);
        assert_eq!(link_solid([8, 0, 3, 0]), YES);
        assert_eq!(link_solid([8, 0, 2, 0]), NO);
        assert_eq!(link_solid([4, 0, 3, 0]), NO);
    }

    #[test]
    fn a_void_is_told_by_the_material_s_tag() {
        assert!(is_void([0, 0, 0x10, 0]) && is_void([0, 0, 0x1f, 5]));
        assert!(!is_void([0x10, 0x10, 0xef, 0x10]));
    }

    #[test]
    fn a_file_that_is_not_collision_is_an_error() {
        assert_eq!(starts(b"....TAG0....TAG0"), vec![0, 8]);
        assert!(tables(&[0; 16]).is_err());
    }

    #[test]
    fn placements_without_a_position_are_at_the_origin() {
        let a: Node = Node::Map(vec![("Gyaml".into(), Node::Str("A".into())), ("Hash".into(), Node::U64(7))]);
        let mut p: Places = Places::new();
        add_places(&Node::Map(vec![("Actors".into(), Node::Arr(vec![a]))]), &mut p);
        assert_eq!(p[&7], Place { actor: "A".into(), at: [0.0; 3], rotate: [0.0; 3], scale: [1.0; 3] });
    }
}
