use ootrr_core::error::{Error, Res};

use crate::bin::{f32_at, i64_at, slice, u16_at, u32_at};
use crate::mat::V3;

const HEAD: usize = 0xe0;
const MODELS: usize = 0x28;
const MODEL_COUNT: usize = 0xdc;
const POOL: usize = 0xb0;
const MODEL: usize = 0x78;
const SHAPE: usize = 0x60;
const BONE: usize = 0x58;
const TRIANGLES: u32 = 3;
const MOST: usize = 1 << 22;
const STILL: f64 = 1e-4;

pub type Tri = [V3; 3];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub tris: Vec<Tri>,
    pub lo: V3,
    pub hi: V3,
}

fn bad(why: String) -> Error {
    Error::Msg(format!("model: {why}"))
}

fn q(b: &[u8], o: usize) -> Res<usize> {
    usize::try_from(i64_at(b, o)?).map_err(|_| bad(format!("a pointer at {o:#x} is not one")))
}

fn magic(b: &[u8], o: usize, m: &[u8; 4]) -> Res<()> {
    if slice(b, o, 4)? != m {
        return Err(bad(format!("no {} at {o:#x}", String::from_utf8_lossy(m))));
    }
    Ok(())
}

fn half(h: u16) -> f64 {
    let sign: f64 = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let e: i32 = ((h >> 10) & 0x1f) as i32;
    let m: f64 = (h & 0x3ff) as f64;
    sign * match e {
        0 => m * 2f64.powi(-24),
        31 => f64::INFINITY,
        _ => (1.0 + m / 1024.0) * 2f64.powi(e - 15),
    }
}

fn still(b: &[u8], bone: usize) -> Res<bool> {
    let flags: u32 = u32_at(b, bone + 0x2c)?;
    let v: Vec<f64> = (0..10).map(|i| f32_at(b, bone + 0x30 + 4 * i).map(|x| x as f64)).collect::<Res<Vec<f64>>>()?;
    let euler: bool = flags & 0x7000 == 0x1000;
    let turn: bool = if euler { v[3..6].iter().all(|x| x.abs() < STILL) } else { v[3..6].iter().all(|x| x.abs() < STILL) && (v[6] - 1.0).abs() < STILL };
    Ok(v[0..3].iter().all(|x| (x - 1.0).abs() < STILL) && turn && v[7..10].iter().all(|x| x.abs() < STILL))
}

fn points(b: &[u8], pool: usize, vtx: usize, name: &str) -> Res<Vec<V3>> {
    let attrs: usize = q(b, vtx + 0x08)?;
    let count: usize = u32_at(b, vtx + 0x50)? as usize;
    let bufs: usize = b.get(vtx + 0x4d).copied().ok_or_else(|| bad("cut short".into()))? as usize;
    let mut found: Option<(u16, usize, usize)> = None;
    for k in 0..b.get(vtx + 0x4c).copied().unwrap_or(0) as usize {
        let a: usize = attrs + 16 * k;
        let n: usize = q(b, a)?;
        let len: usize = u16_at(b, n)? as usize;
        if slice(b, n + 2, len)? == b"_p0" {
            found = Some((u16_at(b, a + 8)?, u16_at(b, a + 0x0c)? as usize, u16_at(b, a + 0x0e)? as usize));
        }
    }
    let (fmt, off, buf): (u16, usize, usize) = found.ok_or_else(|| bad(format!("{name} has no positions")))?;
    if buf >= bufs || count > MOST {
        return Err(bad(format!("{name}: positions in buffer {buf} of {bufs}, {count} vertices")));
    }
    let (sizes, strides): (usize, usize) = (q(b, vtx + 0x30)?, q(b, vtx + 0x38)?);
    let mut at: usize = pool + u32_at(b, vtx + 0x48)? as usize;
    for k in 0..buf {
        at = (at + u32_at(b, sizes + 16 * k)? as usize + 7) & !7;
    }
    let stride: usize = u32_at(b, strides + 16 * buf)? as usize;
    let (n, size): (usize, usize) = match fmt {
        0x1805 => (3, 4),
        0x1905 => (4, 4),
        0x1505 => (4, 2),
        _ => return Err(bad(format!("{name}: positions in format {fmt:#06x}, which is not read"))),
    };
    if off + n * size > stride {
        return Err(bad(format!("{name}: positions do not fit a vertex of {stride} bytes")));
    }
    let need: usize = count.checked_mul(stride).and_then(|n| at.checked_add(n)).ok_or_else(|| bad(format!("{name}: vertex buffer size overflows")))?;
    if need > b.len() {
        return Err(bad(format!("{name}: vertex buffer runs past the end")));
    }
    let mut out: Vec<V3> = Vec::with_capacity(count);
    for i in 0..count {
        let o: usize = at + i * stride + off;
        let p: V3 = if size == 4 {
            [f32_at(b, o)? as f64, f32_at(b, o + 4)? as f64, f32_at(b, o + 8)? as f64]
        } else {
            [half(u16_at(b, o)?), half(u16_at(b, o + 2)?), half(u16_at(b, o + 4)?)]
        };
        out.push(p);
    }
    Ok(out)
}

fn index(b: &[u8], at: usize, kind: u32, i: usize) -> Res<usize> {
    Ok(match kind {
        0 => *b.get(at + i).ok_or_else(|| bad("an index past the end".into()))? as usize,
        1 => u16_at(b, at + 2 * i)? as usize,
        2 => u32_at(b, at + 4 * i)? as usize,
        k => return Err(bad(format!("index size {k} is not read"))),
    })
}

fn shape(b: &[u8], pool: usize, s: usize, bones: usize, out: &mut Vec<Tri>) -> Res<()> {
    magic(b, s, b"FSHP")?;
    let name: String = {
        let n: usize = q(b, s + 0x08)?;
        String::from_utf8_lossy(slice(b, n + 2, u16_at(b, n)? as usize)?).into_owned()
    };
    let bone: usize = u16_at(b, s + 0x54)? as usize;
    if bones != 0 && !still(b, bones + BONE * bone)? {
        return Err(bad(format!("{name} hangs on a bone that is moved, turned or scaled")));
    }
    let vtx: usize = q(b, s + 0x10)?;
    magic(b, vtx, b"FVTX")?;
    let at: Vec<V3> = points(b, pool, vtx, &name)?;
    if b.get(s + 0x5b).copied().unwrap_or(0) == 0 {
        return Ok(());
    }
    let me: usize = q(b, s + 0x18)?;
    let (off, prim, kind, count, first): (usize, u32, u32, usize, usize) = (u32_at(b, me + 0x20)? as usize, u32_at(b, me + 0x24)?, u32_at(b, me + 0x28)?, u32_at(b, me + 0x2c)? as usize, u32_at(b, me + 0x30)? as usize);
    if prim != TRIANGLES || count % 3 != 0 || count > MOST {
        return Err(bad(format!("{name}: its mesh is not a list of triangles")));
    }
    for t in 0..count / 3 {
        let mut tri: Tri = [[0.0; 3]; 3];
        for (k, c) in tri.iter_mut().enumerate() {
            let i: usize = index(b, pool + off, kind, 3 * t + k)? + first;
            *c = *at.get(i).ok_or_else(|| bad(format!("{name}: index {i} of {} vertices", at.len())))?;
        }
        out.push(tri);
    }
    Ok(())
}

pub fn sheet(b: &[u8]) -> Res<Sheet> {
    if b.len() < HEAD || &b[..4] != b"FRES" {
        return Err(bad("not a BFRES".into()));
    }
    let pool_info: usize = q(b, POOL)?;
    if pool_info == 0 {
        return Err(bad("missing memory pool".into()));
    }
    let pool: usize = u32_at(b, pool_info + 8)? as usize;
    let models: usize = u16_at(b, MODEL_COUNT)? as usize;
    let arr: usize = q(b, MODELS)?;
    let mut tris: Vec<Tri> = Vec::new();
    for m in 0..models {
        let at: usize = arr + m * MODEL;
        magic(b, at, b"FMDL")?;
        let skl: usize = q(b, at + 0x18)?;
        let bones: usize = if skl == 0 { 0 } else { q(b, skl + 0x10)? };
        let shapes: usize = q(b, at + 0x28)?;
        for k in 0..u16_at(b, at + 0x6a)? as usize {
            shape(b, pool, shapes + SHAPE * k, bones, &mut tris)?;
        }
    }
    if tris.is_empty() {
        return Err(bad("no triangles".into()));
    }
    let lo: V3 = [0, 1, 2].map(|k| tris.iter().flatten().map(|p| p[k]).fold(f64::MAX, f64::min));
    let hi: V3 = [0, 1, 2].map(|k| tris.iter().flatten().map(|p| p[k]).fold(f64::MIN, f64::max));
    Ok(Sheet { tris, lo, hi })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_half_float_reads_as_its_value() {
        for (h, v) in [(0x3c00u16, 1.0), (0xc000, -2.0), (0x3800, 0.5), (0x0000, 0.0), (0x5640, 100.0), (0x0001, 2f64.powi(-24))] {
            assert_eq!(half(h), v, "{h:#x}");
        }
    }

    #[test]
    fn what_is_not_a_model_is_refused() {
        assert!(sheet(b"FRES").is_err());
        assert!(sheet(&vec![0u8; 0x200]).is_err());
        let mut b: Vec<u8> = vec![0u8; 0x200];
        b[..4].copy_from_slice(b"FRES");
        assert!(sheet(&b).is_err());
    }
}
