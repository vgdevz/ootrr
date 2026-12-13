use crate::tex::fit::{GOOD, Px, Vec4, gap, line, whole};

pub fn wide(v: u16) -> [u8; 3] {
    let (r, g, b): (u32, u32, u32) = ((v >> 11) as u32, ((v >> 5) & 63) as u32, (v & 31) as u32);
    [((r * 255 + 15) / 31) as u8, ((g * 255 + 31) / 63) as u8, ((b * 255 + 15) / 31) as u8]
}

pub fn narrow(c: [u8; 3]) -> u16 {
    let r: u16 = ((c[0] as u32 * 31 + 127) / 255) as u16;
    let g: u16 = ((c[1] as u32 * 63 + 127) / 255) as u16;
    let b: u16 = ((c[2] as u32 * 31 + 127) / 255) as u16;
    (r << 11) | (g << 5) | b
}

fn mix(a: [u8; 3], b: [u8; 3], wa: u32, wb: u32) -> [u8; 4] {
    let n: u32 = wa + wb;
    let f = |i: usize| ((a[i] as u32 * wa + b[i] as u32 * wb + n / 2) / n) as u8;
    [f(0), f(1), f(2), 255]
}

fn palette(c0: u16, c1: u16, four: bool) -> [Px; 4] {
    let (a, z): ([u8; 3], [u8; 3]) = (wide(c0), wide(c1));
    if four || c0 > c1 { [mix(a, z, 1, 0), mix(a, z, 0, 1), mix(a, z, 2, 1), mix(a, z, 1, 2)] } else { [mix(a, z, 1, 0), mix(a, z, 0, 1), mix(a, z, 1, 1), [0, 0, 0, 0]] }
}

fn colours(b: &[u8], four: bool, out: &mut [[u8; 4]; 16]) {
    let c0: u16 = u16::from_le_bytes([b[0], b[1]]);
    let c1: u16 = u16::from_le_bytes([b[2], b[3]]);
    let pal: [Px; 4] = palette(c0, c1, four);
    let idx: u32 = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
    for (i, o) in out.iter_mut().enumerate() {
        *o = pal[((idx >> (2 * i)) & 3) as usize];
    }
}

fn alphas(b: &[u8], out: &mut [[u8; 4]; 16]) {
    let (a0, a1): (u32, u32) = (b[0] as u32, b[1] as u32);
    let mut pal: [u32; 8] = [a0, a1, 0, 0, 0, 0, 0, 255];
    if a0 > a1 {
        for i in 1..7u32 {
            pal[i as usize + 1] = ((7 - i) * a0 + i * a1 + 3) / 7;
        }
    } else {
        for i in 1..5u32 {
            pal[i as usize + 1] = ((5 - i) * a0 + i * a1 + 2) / 5;
        }
    }
    let mut bits: u64 = 0;
    for i in 0..6 {
        bits |= (b[2 + i] as u64) << (8 * i);
    }
    for (i, o) in out.iter_mut().enumerate() {
        o[3] = pal[((bits >> (3 * i)) & 7) as usize] as u8;
    }
}

pub fn decode_bc1(b: &[u8], out: &mut [[u8; 4]; 16]) -> bool {
    if b.len() < 8 {
        return false;
    }
    colours(b, false, out);
    true
}

pub fn decode_bc4(b: &[u8], out: &mut [[u8; 4]; 16]) -> bool {
    if b.len() < 8 {
        return false;
    }
    alphas(b, out);
    for o in out.iter_mut() {
        *o = [o[3], o[3], o[3], 255];
    }
    true
}

pub fn decode_bc3(b: &[u8], out: &mut [[u8; 4]; 16]) -> bool {
    if b.len() < 16 {
        return false;
    }
    colours(&b[8..16], true, out);
    alphas(b, out);
    true
}

fn ends(b: &[u8], f: &dyn Fn([u8; 3]) -> [u8; 3]) -> Option<(u16, u16, u16, u16)> {
    let c0: u16 = u16::from_le_bytes([b[0], b[1]]);
    let c1: u16 = u16::from_le_bytes([b[2], b[3]]);
    let n0: u16 = narrow(f(wide(c0)));
    let n1: u16 = narrow(f(wide(c1)));
    ((n0, n1) != (c0, c1)).then_some((c0, c1, n0, n1))
}

fn store(b: &mut [u8], c0: u16, c1: u16, idx: u32) {
    b[0..2].copy_from_slice(&c0.to_le_bytes());
    b[2..4].copy_from_slice(&c1.to_le_bytes());
    b[4..8].copy_from_slice(&idx.to_le_bytes());
}

pub fn recolor_bc1(b: &mut [u8], f: &dyn Fn([u8; 3]) -> [u8; 3]) -> bool {
    if b.len() < 8 {
        return false;
    }
    let Some((c0, c1, n0, n1)) = ends(b, f) else {
        return false;
    };
    let idx: u32 = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
    if c0 > c1 {
        if n0 > n1 {
            store(b, n0, n1, idx);
        } else if n0 < n1 {
            store(b, n1, n0, idx ^ 0x5555_5555);
        } else {
            store(b, n0, n1, 0);
        }
    } else if n0 <= n1 {
        store(b, n0, n1, idx);
    } else {
        store(b, n1, n0, idx ^ (!(idx >> 1) & 0x5555_5555));
    }
    true
}

pub fn recolor_bc3(b: &mut [u8], f: &dyn Fn([u8; 3]) -> [u8; 3]) -> bool {
    if b.len() < 16 {
        return false;
    }
    let Some((_, _, n0, n1)) = ends(&b[8..16], f) else {
        return false;
    };
    b[8..10].copy_from_slice(&n0.to_le_bytes());
    b[10..12].copy_from_slice(&n1.to_le_bytes());
    true
}

/// Sweeps of the endpoint search, each trying every endpoint channel one step either way.
const SWEEPS: usize = 8;

/// The colours of one block being fitted to texels.
struct Fit<'a> {
    want: &'a [Px; 16],
    /// A BC3 colour block, which always has four colours.
    four: bool,
    /// Some texel is see-through, which only the three colour form can hold.
    clear: bool,
}

#[derive(Clone, Copy)]
struct Found {
    err: u32,
    c0: u16,
    c1: u16,
    idx: u32,
}

impl Fit<'_> {
    /// The best indices for two endpoints, put in the order the block's form needs.
    fn place(&self, a: u16, b: u16) -> Found {
        let up: bool = self.clear && !self.four;
        let (c0, c1): (u16, u16) = if (a > b) == up { (b, a) } else { (a, b) };
        let pal: [Px; 4] = palette(c0, c1, self.four);
        let colours: usize = if self.four || c0 > c1 { 4 } else { 3 };
        let mut out: Found = Found { err: 0, c0, c1, idx: 0 };
        for (i, w) in self.want.iter().enumerate() {
            if up && w[3] == 0 {
                out.idx |= 3 << (2 * i);
                continue;
            }
            let (mut near, mut pick): (u32, u32) = (u32::MAX, 0);
            for (k, p) in pal.iter().enumerate().take(colours) {
                let d: u32 = (0..3).map(|c| (p[c] as i32 - w[c] as i32).pow(2) as u32).sum();
                if d < near {
                    (near, pick) = (d, k as u32);
                }
            }
            out.err += near;
            out.idx |= pick << (2 * i);
        }
        out
    }

    /// Walks both endpoints to a place where no single step of a channel helps.
    fn walk(&self, a: u16, b: u16) -> Found {
        const STEPS: [(u16, u16); 3] = [(11, 31), (5, 63), (0, 31)];
        let moved = |v: u16, (at, top): (u16, u16), by: i32| -> Option<u16> {
            let now: i32 = ((v >> at) & top) as i32 + by;
            (0..=top as i32).contains(&now).then(|| (v & !(top << at)) | ((now as u16) << at))
        };
        let mut best: Found = self.place(a, b);
        for _ in 0..SWEEPS {
            let before: u32 = best.err;
            for ch in STEPS {
                for (x, y) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)] {
                    if let (Some(a), Some(b)) = (moved(best.c0, ch, x), moved(best.c1, ch, y)) {
                        let f: Found = self.place(a, b);
                        if f.err < best.err {
                            best = f;
                        }
                    }
                }
            }
            if best.err == before || best.err == 0 {
                break;
            }
        }
        best
    }
}

/// Improves a colour block meant to show `want` until it is good enough or no step helps.
fn refine(b: &mut [u8], want: &[Px; 16], four: bool) {
    let mut now: [Px; 16] = [[0; 4]; 16];
    colours(b, four, &mut now);
    let fit: Fit = Fit { want, four, clear: want.iter().any(|w| w[3] == 0) };
    let up: bool = fit.clear && !four;
    let err: u32 = now.iter().zip(want).filter(|x| !up || x.1[3] > 0).map(|(p, w)| gap(&[[p[0], p[1], p[2], 0]], &[[w[0], w[1], w[2], 0]])).sum();
    let lost: bool = !four && now.iter().zip(want).any(|(p, w)| p[3] != w[3]);
    if err <= GOOD * 16 && !lost {
        return;
    }
    let mut best: Found = fit.walk(u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]]));
    let px: [Vec4; 16] = want.map(|w| [w[0] as f32, w[1] as f32, w[2] as f32, 0.0]);
    let side: [u8; 16] = want.map(|w| (up && w[3] == 0) as u8);
    if let Some((lo, hi)) = line(&px, &side, 0, false) {
        let end = |v: &Vec4| {
            let [r, g, b, _]: [i32; 4] = whole(v);
            narrow([r as u8, g as u8, b as u8])
        };
        let f: Found = fit.walk(end(&lo), end(&hi));
        if f.err < best.err {
            best = f;
        }
    }
    if best.err < err || lost {
        store(b, best.c0, best.c1, best.idx);
    }
}

/// Recolours one BC1 block so its texels, not just its endpoints, show the new colours.
/// `want` holds them; see-through texels stay see-through.
pub fn encode_bc1(b: &mut [u8], want: &[Px; 16], f: &dyn Fn([u8; 3]) -> [u8; 3]) {
    if b.len() >= 8 {
        recolor_bc1(b, f);
        refine(&mut b[..8], want, false);
    }
}

/// The same for the colour half of a BC3 block. Its alpha half is left alone.
pub fn encode_bc3(b: &mut [u8], want: &[Px; 16], f: &dyn Fn([u8; 3]) -> [u8; 3]) {
    if b.len() >= 16 {
        recolor_bc3(b, f);
        refine(&mut b[8..16], want, true);
    }
}

/// A BC4 block for sixteen single channel values: the eight step ramp from the largest to the
/// smallest value, each texel on its nearest step.
pub fn encode_bc4(want: &[u8; 16]) -> [u8; 8] {
    let (hi, lo): (u8, u8) = (*want.iter().max().unwrap_or(&0), *want.iter().min().unwrap_or(&0));
    let mut b: [u8; 8] = [hi, lo, 0, 0, 0, 0, 0, 0];
    if hi == lo {
        return b;
    }
    let mut pal: [[u8; 4]; 16] = [[0; 4]; 16];
    let mut steps: [u8; 8] = [0; 8];
    for (k, s) in steps.iter_mut().enumerate() {
        let mut probe: [u8; 8] = b;
        let bits: u64 = (0..16).fold(0, |a, i| a | (k as u64) << (3 * i));
        probe[2..].copy_from_slice(&bits.to_le_bytes()[..6]);
        alphas(&probe, &mut pal);
        *s = pal[0][3];
    }
    let mut bits: u64 = 0;
    for (i, v) in want.iter().enumerate() {
        let k: usize = (0..8).min_by_key(|k| (steps[*k] as i32 - *v as i32).abs()).unwrap_or(0);
        bits |= (k as u64) << (3 * i);
    }
    b[2..].copy_from_slice(&bits.to_le_bytes()[..6]);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bc4_block_decodes_close_to_what_it_was_made_from() {
        let want: [u8; 16] = std::array::from_fn(|i| (i * 13 + 20) as u8);
        let b: [u8; 8] = encode_bc4(&want);
        let mut out: [[u8; 4]; 16] = [[0; 4]; 16];
        assert!(decode_bc4(&b, &mut out));
        for (o, w) in out.iter().zip(want) {
            assert!((o[0] as i32 - w as i32).abs() <= 14, "{o:?} {w}");
        }
        assert_eq!(encode_bc4(&[77; 16])[..2], [77, 77]);
        decode_bc4(&encode_bc4(&[77; 16]), &mut out);
        assert!(out.iter().all(|o| o[0] == 77));
    }

    fn block(c0: [u8; 3], c1: [u8; 3], idx: u32) -> [u8; 8] {
        let mut b: [u8; 8] = [0; 8];
        store(&mut b, narrow(c0), narrow(c1), idx);
        b
    }

    fn px(b: &[u8]) -> [[u8; 4]; 16] {
        let mut out: [[u8; 4]; 16] = [[0; 4]; 16];
        assert!(decode_bc1(b, &mut out));
        out
    }

    fn swap(c: [u8; 3]) -> [u8; 3] {
        [c[2], c[0], c[1]]
    }

    fn turned(p: &[[u8; 4]; 16]) -> Vec<[u8; 4]> {
        p.iter().map(|c| if c[3] == 0 { *c } else { [c[2], c[0], c[1], c[3]] }).collect()
    }

    fn close(a: &[[u8; 4]], b: &[[u8; 4]]) -> bool {
        a.iter().zip(b).all(|(p, q)| (0..4).all(|c| (p[c] as i32 - q[c] as i32).abs() <= 5))
    }

    #[test]
    fn five_six_five_round_trips_through_eight_bits() {
        for v in [0u16, 1, 0x1f, 0x7e0, 0xf800, 0xffff, 0x1234, 0xabcd] {
            assert_eq!(narrow(wide(v)), v);
        }
    }

    #[test]
    fn four_colour_blocks_keep_their_texels_when_the_order_flips() {
        let idx: u32 = 0b11_10_01_00_11_01_10_00_00_01_10_11_00_11_10_01;
        for (a, z) in [([248, 16, 8], [8, 200, 16]), ([8, 16, 248], [200, 60, 16]), ([40, 250, 40], [16, 16, 120])] {
            let mut b: [u8; 8] = block(a, z, idx);
            if u16::from_le_bytes([b[0], b[1]]) <= u16::from_le_bytes([b[2], b[3]]) {
                b = block(z, a, idx);
            }
            let want: Vec<[u8; 4]> = turned(&px(&b));
            assert!(recolor_bc1(&mut b, &swap));
            assert!(u16::from_le_bytes([b[0], b[1]]) > u16::from_le_bytes([b[2], b[3]]));
            assert!(close(&px(&b), &want), "{:?}", px(&b));
        }
    }

    #[test]
    fn three_colour_blocks_keep_the_clear_texels_clear() {
        let idx: u32 = 0b11_10_01_00_11_01_10_00_00_01_10_11_00_11_10_01;
        let mut b: [u8; 8] = block([8, 16, 248], [248, 16, 8], idx);
        assert!(u16::from_le_bytes([b[0], b[1]]) <= u16::from_le_bytes([b[2], b[3]]));
        let old: [[u8; 4]; 16] = px(&b);
        assert!(recolor_bc1(&mut b, &swap));
        let new: [[u8; 4]; 16] = px(&b);
        assert!(u16::from_le_bytes([b[0], b[1]]) <= u16::from_le_bytes([b[2], b[3]]));
        assert!(close(&new, &turned(&old)), "{new:?}");
        assert_eq!(new.iter().filter(|p| p[3] == 0).count(), 4);
    }

    #[test]
    fn the_same_colours_leave_the_block_untouched() {
        let mut b: [u8; 8] = block([200, 100, 50], [10, 20, 30], 0x1234_5678);
        let old: [u8; 8] = b;
        assert!(!recolor_bc1(&mut b, &|c| c));
        assert_eq!(b, old);
    }

    #[test]
    fn blocks_whose_endpoints_lie_outside_the_part_still_take_the_new_colour() {
        // The steel of the Hylian Shield: every texel is the mid colour, between an endpoint
        // that is grey enough to be painted and one that is not.
        let map = |c: [u8; 3]| if c[0].abs_diff(c[2]) < 16 { [32, 64, 30] } else { c };
        for idx in [0xffff_ffffu32, 0xaaaa_aaaa, 0xafaf_fafa] {
            let mut b: [u8; 8] = block([190, 160, 130], [150, 158, 150], idx);
            let want: [Px; 16] = px(&b).map(|p| {
                let n: [u8; 3] = map([p[0], p[1], p[2]]);
                [n[0], n[1], n[2], p[3]]
            });
            let mut ends_only: [u8; 8] = b;
            recolor_bc1(&mut ends_only, &map);
            encode_bc1(&mut b, &want, &map);
            assert!(gap(&px(&b), &want) <= gap(&px(&ends_only), &want));
            assert!(close(&px(&b), &want), "{idx:x}: {:?} {want:?}", px(&b));
        }
    }

    #[test]
    fn an_encoded_block_keeps_its_clear_texels_and_a_flat_one_stays_flat() {
        let idx: u32 = 0b11_10_01_00_11_01_10_00_00_01_10_11_00_11_10_01;
        let mut b: [u8; 8] = block([8, 16, 248], [248, 16, 8], idx);
        let old: [Px; 16] = px(&b);
        let want: [Px; 16] = old.map(|p| if p[3] == 0 { p } else { [p[0] / 2, 200, p[2] / 3, 255] });
        encode_bc1(&mut b, &want, &|c| c);
        let new: [Px; 16] = px(&b);
        assert!(old.iter().zip(&new).all(|(o, n)| o[3] == n[3]));
        assert!(close(&new, &want) || gap(&new, &want) < 16 * 600, "{new:?}");
        let mut f: [u8; 8] = block([100, 100, 100], [100, 100, 100], 0);
        encode_bc1(&mut f, &[[33, 71, 29, 255]; 16], &|_| [33, 71, 29]);
        assert!(gap(&px(&f), &[[33, 71, 29, 255]; 16]) <= 16 * 8, "{:?}", px(&f)[0]);
        assert!(px(&f).iter().all(|p| *p == px(&f)[0]));
    }

    #[test]
    fn the_alpha_half_of_a_bc3_block_is_kept() {
        let mut b: [u8; 16] = [0; 16];
        b[..8].copy_from_slice(&[200, 40, 0x53, 0x21, 0x77, 0x9a, 0xbc, 0x0e]);
        b[8..].copy_from_slice(&block([10, 200, 30], [250, 20, 90], 0x0f0f_a5a5));
        let mut old: [[u8; 4]; 16] = [[0; 4]; 16];
        assert!(decode_bc3(&b, &mut old));
        let head: [u8; 8] = [b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]];
        assert!(recolor_bc3(&mut b, &swap));
        assert_eq!(b[..8], head);
        let mut new: [[u8; 4]; 16] = [[0; 4]; 16];
        assert!(decode_bc3(&b, &mut new));
        let want: Vec<[u8; 4]> = old.iter().map(|c| [c[2], c[0], c[1], c[3]]).collect();
        assert!(close(&new, &want), "{new:?}");
        assert!(old.iter().any(|c| c[3] != 255));
    }
}
