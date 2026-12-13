//! Writing a whole new picture into a game texture: every mip level, in the texture's own format
//! and layout, so the file keeps its size and header.
//!
//! Pictures are float channels on the 0 to 255 scale. Mip levels are made by area averaging,
//! colour maps in linear light. A mask marks the texels a picture really has (art sheets leave
//! the space between their islands empty); those are grown outwards before the mips are made,
//! so the far mip levels do not darken the islands' edges.

use crate::error::{Error, Res};
use crate::tex::astc::encode::{self, Shape};
use crate::tex::astc::recolor::Tables;
use crate::tex::bcn;
use crate::tex::bntx::{self, Tex};
use crate::tex::fit::Px;
use crate::tex::surface::{self, Kind};
use crate::tex::swizzle;

const GOB_ROWS: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Pic {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 4]>,
}

impl Pic {
    pub fn new(w: usize, h: usize) -> Pic {
        Pic { w, h, px: vec![[0.0; 4]; w * h] }
    }

    pub fn at(&self, x: usize, y: usize) -> [f32; 4] {
        self.px[y * self.w + x]
    }

    /// The texel at (x, y), held to the picture's edge.
    fn near(&self, x: usize, y: usize) -> [f32; 4] {
        self.at(x.min(self.w - 1), y.min(self.h - 1))
    }
}

fn bad(m: String) -> Error {
    Error::Msg(format!("texture write: {m}"))
}

pub fn to_linear(v: f32) -> f32 {
    let c: f32 = (v / 255.0).clamp(0.0, 1.0);
    255.0 * if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

pub fn to_srgb(v: f32) -> f32 {
    let c: f32 = (v / 255.0).clamp(0.0, 1.0);
    255.0 * if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// `p` at `w` by `h`, each new texel the average of the old ones it covers, counting only the
/// texels `have` marks. The second result marks the new texels that covered any of them.
pub fn shrink(p: &Pic, have: Option<&[bool]>, w: usize, h: usize) -> (Pic, Vec<bool>) {
    let (sx, sy): (f64, f64) = (p.w as f64 / w as f64, p.h as f64 / h as f64);
    let mut out: Pic = Pic::new(w, h);
    let mut got: Vec<bool> = vec![false; w * h];
    let span = |i: usize, s: f64, n: usize| -> (usize, usize, f64, f64) {
        let (a, b): (f64, f64) = (i as f64 * s, (i + 1) as f64 * s);
        (a.floor() as usize, (b.ceil() as usize).min(n), a, b)
    };
    for y in 0..h {
        let (y0, y1, ya, yb): (usize, usize, f64, f64) = span(y, sy, p.h);
        for x in 0..w {
            let (x0, x1, xa, xb): (usize, usize, f64, f64) = span(x, sx, p.w);
            let mut sum: [f64; 4] = [0.0; 4];
            let mut wt: f64 = 0.0;
            for v in y0..y1 {
                let fy: f64 = (yb.min(v as f64 + 1.0) - ya.max(v as f64)).max(0.0);
                for u in x0..x1 {
                    if have.is_some_and(|m| !m[v * p.w + u]) {
                        continue;
                    }
                    let f: f64 = fy * (xb.min(u as f64 + 1.0) - xa.max(u as f64)).max(0.0);
                    let c: [f32; 4] = p.at(u, v);
                    for k in 0..4 {
                        sum[k] += f * c[k] as f64;
                    }
                    wt += f;
                }
            }
            if wt > 0.0 {
                out.px[y * w + x] = sum.map(|s| (s / wt) as f32);
                got[y * w + x] = true;
            }
        }
    }
    (out, got)
}

/// Gives every texel `have` does not mark the average of its marked neighbours, ring by ring,
/// until all are marked. A picture with nothing marked is left as it is.
pub fn grow(p: &mut Pic, have: &mut [bool]) {
    if !have.iter().any(|h| *h) {
        return;
    }
    while have.iter().any(|h| !*h) {
        let was: Vec<bool> = have.to_vec();
        for y in 0..p.h {
            for x in 0..p.w {
                if was[y * p.w + x] {
                    continue;
                }
                let mut sum: [f32; 4] = [0.0; 4];
                let mut n: f32 = 0.0;
                for (dx, dy) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)] {
                    let (u, v): (i64, i64) = (x as i64 + dx, y as i64 + dy);
                    if u < 0 || v < 0 || u >= p.w as i64 || v >= p.h as i64 || !was[v as usize * p.w + u as usize] {
                        continue;
                    }
                    let c: [f32; 4] = p.at(u as usize, v as usize);
                    for k in 0..4 {
                        sum[k] += c[k];
                    }
                    n += 1.0;
                }
                if n > 0.0 {
                    p.px[y * p.w + x] = sum.map(|s| s / n);
                    have[y * p.w + x] = true;
                }
            }
        }
    }
}

/// The mip levels for a texture of `w` by `h` with `levels` levels: the picture shrunk to each.
/// With `srgb` the averaging happens in linear light.
pub fn chain(p: &Pic, have: Option<&[bool]>, w: usize, h: usize, levels: usize, srgb: bool) -> Vec<Pic> {
    let lin: Pic = if srgb { Pic { w: p.w, h: p.h, px: p.px.iter().map(|c| [to_linear(c[0]), to_linear(c[1]), to_linear(c[2]), c[3]]).collect() } } else { p.clone() };
    let (mut top, mut got): (Pic, Vec<bool>) = shrink(&lin, have, w, h);
    grow(&mut top, &mut got);
    let mut out: Vec<Pic> = vec![top];
    for l in 1..levels {
        let (lw, lh): (usize, usize) = ((w >> l).max(1), (h >> l).max(1));
        out.push(shrink(&out[0], None, lw, lh).0);
    }
    if srgb {
        for m in out.iter_mut() {
            for c in m.px.iter_mut() {
                *c = [to_srgb(c[0]), to_srgb(c[1]), to_srgb(c[2]), c[3]];
            }
        }
    }
    out
}

/// One mip level of a texture: where it starts in the file, its size and its GOB height.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Level {
    pub off: usize,
    pub w: usize,
    pub h: usize,
    pub gobs: usize,
}

fn u16_at(b: &[u8], o: usize) -> Res<usize> {
    b.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]]) as usize).ok_or_else(|| bad("the file ends inside a field".to_string()))
}

fn ptr_at(b: &[u8], o: usize) -> Res<usize> {
    let s: &[u8] = b.get(o..o + 8).ok_or_else(|| bad("the file ends inside a pointer".to_string()))?;
    usize::try_from(u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]])).ok().filter(|p| *p < b.len()).ok_or_else(|| bad("a pointer leaves the file".to_string()))
}

/// The cell size and bytes of a block of the format, for the formats written here.
pub fn cell(fmt: u32) -> Option<(usize, usize, usize)> {
    if surface::grey(fmt) {
        return Some((4, 4, 8));
    }
    match surface::kind(fmt) {
        Some(Kind::Astc(w, h)) => Some((w, h, 16)),
        _ => None,
    }
}

/// The mip levels of the one texture in a BNTX file. A level's GOB height halves while the level
/// is no more than half as tall as it, the way the GPU lays out mip chains.
pub fn levels(b: &[u8]) -> Res<(Tex, Vec<Level>)> {
    let ts: Vec<Tex> = bntx::parse(b)?;
    let [t]: [Tex; 1] = ts.try_into().map_err(|_| bad("the file holds more than one texture".to_string()))?;
    let o: usize = ptr_at(b, ptr_at(b, 0x28)?)?;
    if u16_at(b, o + 0x12)? != 0 {
        return Err(bad(format!("{} is not laid out in GOBs", t.name)));
    }
    let (cw, ch, bytes): (usize, usize, usize) = cell(t.fmt).ok_or_else(|| bad(format!("{} has format {:#x}, which is not written", t.name, t.fmt)))?;
    let n: usize = u16_at(b, o + 0x16)?;
    let arr: usize = ptr_at(b, o + 0x70)?;
    let mut out: Vec<Level> = Vec::with_capacity(n);
    for l in 0..n {
        let (w, h): (usize, usize) = ((t.w >> l).max(1), (t.h >> l).max(1));
        let hb: usize = h.div_ceil(ch);
        let mut gobs: usize = t.gobs;
        while gobs > 1 && hb <= gobs * GOB_ROWS / 2 {
            gobs /= 2;
        }
        out.push(Level { off: ptr_at(b, arr + 8 * l)?, w, h, gobs });
    }
    // Each level must fit before the next one, and the last inside the texture's data.
    let end: usize = t.off + t.size;
    for (i, l) in out.iter().enumerate() {
        let wide: usize = (l.w.div_ceil(cw) * bytes).div_ceil(swizzle::BLOCK);
        let next: usize = out.get(i + 1).map_or(end, |x| x.off);
        if l.off < t.off || l.off + swizzle::span(wide, l.h.div_ceil(ch), l.gobs) > next {
            return Err(bad(format!("mip level {i} of {} does not fit where the file puts it", t.name)));
        }
    }
    Ok((t, out))
}

fn byte(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

/// Writes `mips`, one picture per mip level at that level's size, into the texture of the BNTX
/// file `b`. The texture's data is cleared first, so nothing of the old picture stays, even in
/// the padding. A grey (BC4) texture takes each picture's first channel.
pub fn write(b: &mut [u8], mips: &[Pic]) -> Res<()> {
    let (t, ls): (Tex, Vec<Level>) = levels(b)?;
    if mips.len() != ls.len() {
        return Err(bad(format!("{} has {} mip levels, {} pictures were given", t.name, ls.len(), mips.len())));
    }
    let (cw, ch, bytes): (usize, usize, usize) = cell(t.fmt).ok_or_else(|| bad(format!("{} has an unwritten format", t.name)))?;
    let srgb: bool = t.fmt & 0xff == 6;
    let grey: bool = surface::grey(t.fmt);
    let shape: Option<Shape> = (!grey).then(|| Shape::new(cw, ch));
    let tb: Tables = Tables::new();
    b.get_mut(t.off..t.off + t.size).ok_or_else(|| bad("the texture data leaves the file".to_string()))?.fill(0);
    for (l, p) in ls.iter().zip(mips) {
        if (p.w, p.h) != (l.w, l.h) {
            return Err(bad(format!("a {}x{} picture for a {}x{} mip level", p.w, p.h, l.w, l.h)));
        }
        let (wb, hb): (usize, usize) = (l.w.div_ceil(cw), l.h.div_ceil(ch));
        let per: usize = swizzle::BLOCK / bytes;
        let wide: usize = wb.div_ceil(per);
        for by in 0..hb {
            for bx in 0..wb {
                let texel = |i: usize| p.near(bx * cw + i % cw, by * ch + i / cw);
                let blk: Vec<u8> = if grey {
                    let v: [u8; 16] = std::array::from_fn(|i| byte(texel(i)[0]));
                    bcn::encode_bc4(&v).to_vec()
                } else {
                    let want: Vec<Px> = (0..cw * ch).map(|i| texel(i).map(byte)).collect();
                    let mut sum: [u32; 4] = [0; 4];
                    for w in &want {
                        for k in 0..4 {
                            sum[k] += w[k] as u32;
                        }
                    }
                    let flat: [u8; 16] = encode::solid(sum.map(|s| (s / want.len() as u32) as u8));
                    let s: &Shape = shape.as_ref().ok_or_else(|| bad("no block shape".to_string()))?;
                    encode::encode(&want, &flat, &flat, srgb, s, &tb).to_vec()
                };
                let a: usize = l.off + swizzle::addr(bx / per, by, wide, l.gobs) + (bx % per) * bytes;
                b.get_mut(a..a + bytes).ok_or_else(|| bad("a block leaves the file".to_string()))?.copy_from_slice(&blk);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tex::image::Img;

    fn grad(w: usize, h: usize) -> Pic {
        let mut p: Pic = Pic::new(w, h);
        for y in 0..h {
            for x in 0..w {
                p.px[y * w + x] = [(x * 255 / w) as f32, (y * 255 / h) as f32, 90.0, 255.0];
            }
        }
        p
    }

    #[test]
    fn shrinking_averages_only_the_marked_texels_and_growing_fills_the_rest() {
        let mut p: Pic = Pic::new(4, 2);
        let have: Vec<bool> = vec![true, false, false, false, true, false, false, false];
        p.px[0] = [100.0; 4];
        p.px[4] = [50.0; 4];
        p.px[1] = [255.0; 4];
        let (mut s, mut got): (Pic, Vec<bool>) = shrink(&p, Some(&have), 2, 1);
        assert_eq!((s.px[0], got.clone()), ([75.0; 4], vec![true, false]));
        grow(&mut s, &mut got);
        assert_eq!(s.px[1], [75.0; 4]);
        let (half, _): (Pic, Vec<bool>) = shrink(&grad(9, 9), None, 3, 3);
        assert!((half.at(1, 1)[0] - grad(9, 9).at(4, 4)[0]).abs() < 1.0);
    }

    #[test]
    fn srgb_round_trips() {
        for v in [0.0, 1.0, 54.0, 128.0, 200.0, 255.0] {
            assert!((to_srgb(to_linear(v)) - v).abs() < 0.01, "{v}");
        }
    }

    fn read(b: &[u8], t: &Tex, l: &Level) -> Img {
        let at: Tex = Tex { off: l.off, w: l.w, h: l.h, gobs: l.gobs, ..t.clone() };
        if surface::grey(t.fmt) { surface::mask(b, &at).unwrap() } else { surface::decode(b, &at).unwrap() }
    }

    #[test]
    fn the_real_token_textures_take_a_picture_in_every_level() {
        let Some(root) = crate::test_romfs::env_os().map(std::path::PathBuf::from).filter(|p| p.join("Tex").is_dir()) else { return };
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&root).unwrap();
        for n in ["Alb", "Nrm", "Rgh"] {
            let mut b: Vec<u8> = rf.read_zs(&format!("Tex/Mt_Obj_Token_Gold_{n}.bntx.zs")).unwrap();
            let (t, ls): (Tex, Vec<Level>) = levels(&b).unwrap();
            let srgb: bool = t.fmt & 0xff == 6;
            let mips: Vec<Pic> = chain(&grad(300, 300), None, t.w, t.h, ls.len(), srgb);
            // The game's own second level must look like its first, halved: the level layout is right.
            let own: Img = read(&b, &t, &ls[0]);
            let own1: Img = read(&b, &t, &ls[1]);
            let off: f64 = (0..own1.h).flat_map(|y| (0..own1.w).map(move |x| (x, y))).map(|(x, y)| (own1.at(x, y)[0] as f64 - own.at(2 * x, 2 * y)[0] as f64).abs()).sum::<f64>() / (own1.w * own1.h) as f64;
            assert!(off < 25.0, "{n}: the game's level 1 is {off} away from its level 0");
            write(&mut b, &mips).unwrap();
            assert_eq!(b.len(), rf.read_zs(&format!("Tex/Mt_Obj_Token_Gold_{n}.bntx.zs")).unwrap().len());
            for (k, l) in ls.iter().enumerate().take(4) {
                let im: Img = read(&b, &t, l);
                for (x, y) in [(1, 2), (l.w / 3, l.h / 5), (l.w - 1, l.h - 1), (l.w / 2, l.h / 2)] {
                    let (got, want): ([u8; 4], [f32; 4]) = (im.at(x, y), mips[k].at(x, y));
                    assert!((got[0] as f32 - want[0]).abs() < 14.0, "{n} level {k} ({x},{y}) {got:?} {want:?}");
                    if !surface::grey(t.fmt) {
                        assert!((got[1] as f32 - want[1]).abs() < 14.0, "{n} level {k} ({x},{y}) {got:?} {want:?}");
                    }
                }
            }
        }
    }
}
