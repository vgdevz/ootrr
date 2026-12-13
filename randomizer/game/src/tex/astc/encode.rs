//! ASTC encoding: one block that decodes as close as it can to a set of wanted texels.
//!
//! Moving a block's endpoints alone goes wrong when the colour map treats the endpoints and
//! the texels between them differently: an endpoint often lies well past any colour the block
//! shows, so it can fall outside the part being painted while every texel is inside it. The
//! blocks here are fitted to the recoloured texels instead.

use super::recolor::{Quant, Tables, fit, pack};
use super::{COLOR_LEVELS, Ends, Kind, MAX_TEXELS, Pair, blend, block_mode, decode_block, endpoints, infill, ise_bits, level, partition, rd, unq_weight};
use crate::tex::fit::{GOOD, Px, Vec4, along, dot, gap, line, refit, sub, whole};

/// The error per texel past which other partitions are tried.
const ROUGH: u32 = 27;
/// How many weight grids are tried in full, per endpoint mode.
const TRIES: usize = 2;
/// How many two colour partitions are tried.
const SEEDS: usize = 4;
/// How much worse than the best block so far a weight grid may look and still be tried.
const SLACK: f32 = 1.2;
const SEED_COUNT: u32 = 1024;
const ROUNDS: usize = 2;
const SOLVES: usize = 2;
const MASK: usize = MAX_TEXELS.div_ceil(64);

type Mask = [u64; MASK];

struct Grid {
    xw: usize,
    yw: usize,
    /// The grid points each texel reads, and how much of each.
    taps: Vec<[(u8, f32); 4]>,
    /// The share of the weight rounding noise left in a texel after the grid is spread.
    noise: f32,
}

struct Choice {
    mode: u32,
    grid: usize,
    lv: u32,
    bits: u32,
}

struct Weights {
    lv: u32,
    /// The stored value closest to each weight from 0 to 64, and what it unpacks to.
    near: Vec<(Pair, u32)>,
}

/// What encoding needs to know about one block size.
pub struct Shape {
    bw: usize,
    bh: usize,
    grids: Vec<Grid>,
    choices: Vec<Choice>,
    weights: Vec<Weights>,
    splits: Vec<(u32, Mask)>,
}

fn grid(xw: usize, yw: usize, bw: usize, bh: usize) -> Grid {
    // Every grid point in turn set to 64 gives the share each texel reads from it.
    let mut taps: Vec<[(u8, f32); 4]> = vec![[(0, 0.0); 4]; bw * bh];
    let mut used: Vec<usize> = vec![0; bw * bh];
    let mut out: [u32; MAX_TEXELS] = [0; MAX_TEXELS];
    for p in 0..xw * yw {
        let one: Vec<u32> = (0..xw * yw).map(|i| if i == p { 64 } else { 0 }).collect();
        infill(&one, 0, 1, xw, yw, bw, bh, &mut out);
        for i in 0..bw * bh {
            if out[i] > 0 && used[i] < 4 {
                taps[i][used[i]] = (p as u8, out[i] as f32 / 64.0);
                used[i] += 1;
            }
        }
    }
    let noise: f32 = taps.iter().flatten().map(|t| t.1 * t.1).sum::<f32>() / (bw * bh) as f32;
    Grid { xw, yw, taps, noise }
}

fn weights(lv: u32) -> Weights {
    let (b, k): (u32, Kind) = level(lv);
    let digits: u32 = match k {
        Kind::Bits => 1,
        Kind::Trit => 3,
        Kind::Quint => 5,
    };
    let all: Vec<(Pair, u32)> = (0..digits).flat_map(|d| (0..1u32 << b).map(move |m| ((d, m), unq_weight(d, m, lv)))).collect();
    let near: Vec<(Pair, u32)> = (0..=64u32).filter_map(|want| all.iter().copied().min_by_key(|v| v.1.abs_diff(want))).collect();
    Weights { lv, near }
}

impl Shape {
    pub fn new(bw: usize, bh: usize) -> Shape {
        let mut s: Shape = Shape { bw, bh, grids: Vec::new(), choices: Vec::new(), weights: Vec::new(), splits: Vec::new() };
        let texels: usize = bw * bh;
        if bw < 2 || bh < 2 || texels > MAX_TEXELS {
            return s;
        }
        for mode in (0..2048u32).filter(|m| m & 0x1ff != 0x1fc) {
            let Some((xw, yw, dual, lv)) = block_mode(mode) else {
                continue;
            };
            let bits: u32 = ise_bits((xw * yw) as u32, lv);
            if dual || xw > bw || yw > bh || xw * yw > 64 || !(24..=96).contains(&bits) {
                continue;
            }
            let at: usize = s.grids.iter().position(|g| (g.xw, g.yw) == (xw, yw)).unwrap_or_else(|| {
                s.grids.push(grid(xw, yw, bw, bh));
                s.grids.len() - 1
            });
            if s.choices.iter().any(|c| (c.grid, c.lv) == (at, lv)) {
                continue;
            }
            if !s.weights.iter().any(|w| w.lv == lv) {
                s.weights.push(weights(lv));
            }
            s.choices.push(Choice { mode, grid: at, lv, bits });
        }
        let mut seen: std::collections::BTreeSet<Mask> = std::collections::BTreeSet::new();
        for seed in 0..SEED_COUNT {
            let mut m: Mask = [0; MASK];
            let mut n: usize = 0;
            // The first texel counts as side 0, so a partition and its mirror are one.
            let first: usize = partition(seed, 0, 0, 2, texels < 31);
            for i in 0..texels {
                if partition(seed, (i % bw) as u32, (i / bw) as u32, 2, texels < 31) != first {
                    m[i / 64] |= 1u64 << (i % 64);
                    n += 1;
                }
            }
            if n > 0 && seen.insert(m) {
                s.splits.push((seed, m));
            }
        }
        s
    }

    /// The side of every texel in one partition.
    fn sides(&self, parts: usize, seed: u32, side: &mut [u8; MAX_TEXELS]) {
        let texels: usize = self.bw * self.bh;
        for (i, s) in side.iter_mut().enumerate().take(texels) {
            *s = if parts > 1 { partition(seed, (i % self.bw) as u32, (i / self.bw) as u32, parts as u32, texels < 31) as u8 } else { 0 };
        }
    }
}

/// A block of one flat colour.
pub fn solid(c: Px) -> [u8; 16] {
    let mut x: u128 = 0xdfc | 0xffff_ffff_ffff_f000u128;
    for (i, v) in c.iter().enumerate() {
        x |= (*v as u128 * 257) << (64 + 16 * i);
    }
    x.to_le_bytes()
}

/// Where each texel sits between the ends of its side, and how much that place matters.
/// Gives the error left when every texel takes exactly its place.
fn places(px: &[Vec4], side: &[u8], ends: &[(Vec4, Vec4); 4], t: &mut [f32], imp: &mut [f32]) -> f32 {
    let mut left: f32 = 0.0;
    for (i, p) in px.iter().enumerate() {
        let (a, b): &(Vec4, Vec4) = &ends[side[i] as usize];
        let d: Vec4 = sub(b, a);
        let n: f32 = dot(&d, &d);
        let from: Vec4 = sub(p, a);
        imp[i] = n;
        t[i] = if n > 0.0 { (dot(&from, &d) / n).clamp(0.0, 1.0) } else { 0.0 };
        let off: Vec4 = along(&from, &d, -t[i]);
        left += dot(&off, &off);
    }
    left
}

/// The grid values that spread back closest to the wanted weights, and the error left.
/// More rounds bring the values closer; ranking the grids needs none.
fn solve(g: &Grid, t: &[f32], imp: &[f32], rounds: usize, out: &mut [f32; 64]) -> f32 {
    const FLOOR: f32 = 1e-3;
    let n: usize = g.xw * g.yw;
    let mut den: [f32; 64] = [0.0; 64];
    let mut num: [f32; 64] = [0.0; 64];
    for (i, taps) in g.taps.iter().enumerate() {
        let w: f32 = imp[i] + FLOOR;
        for (p, s) in taps {
            num[*p as usize & 63] += w * s * t[i];
            den[*p as usize & 63] += w * s;
        }
    }
    for k in 0..n {
        out[k] = if den[k] > 0.0 { num[k] / den[k] } else { 0.0 };
    }
    for round in 0.. {
        let mut step: [f32; 64] = [0.0; 64];
        let mut left: f32 = 0.0;
        for (i, taps) in g.taps.iter().enumerate() {
            let got: f32 = taps.iter().map(|(p, s)| out[*p as usize & 63] * s).sum();
            let off: f32 = t[i] - got;
            left += imp[i] * off * off;
            let w: f32 = (imp[i] + FLOOR) * off;
            for (p, s) in taps {
                step[*p as usize & 63] += w * s;
            }
        }
        if round == rounds {
            return left;
        }
        for k in 0..n {
            if den[k] > 0.0 {
                out[k] = (out[k] + step[k] / den[k]).clamp(0.0, 1.0);
            }
        }
    }
    0.0
}

/// The stored values closest to two wanted ends.
fn stored(cem: u32, q: &Quant, aim: &Ends) -> [usize; 8] {
    let n: usize = 2 * ((cem >> 2) as usize + 1);
    let (a, b): (&[i32; 4], &[i32; 4]) = (&aim.0, &aim.1);
    if matches!(cem, 8 | 12) {
        // Each value stands alone while the second end is the brighter one, so rounding each
        // is already the closest. The other way round the block would mean something else.
        let idx: [usize; 8] = std::array::from_fn(|i| q.pick(if i % 2 == 0 { a[i / 2] } else { b[i / 2] }));
        let sum = |odd: usize| -> i32 { (0..3).map(|c| q.value(idx[2 * c + odd]).0).sum() };
        if sum(1) >= sum(0) {
            return idx;
        }
    }
    fit(cem, q, &[0; 8][..n], aim, false).1
}

struct Best {
    err: u32,
    block: [u8; 16],
}

/// One way to cut the block into sides.
struct Cut<'a> {
    parts: usize,
    seed: u32,
    side: &'a [u8],
}

struct Job<'a> {
    shape: &'a Shape,
    tb: &'a Tables,
    srgb: bool,
    want: &'a [Px],
    px: &'a [Vec4],
}

impl Job<'_> {
    /// Tries the weight grids that look best for one cut of the block, in endpoint mode `cem`.
    fn cut(&self, cut: &Cut, cem: u32, best: &mut Best) {
        let texels: usize = self.px.len();
        let nvals: u32 = 2 * ((cem >> 2) + 1) * cut.parts as u32;
        let start: u32 = if cut.parts == 1 { 17 } else { 29 };
        if nvals > 18 {
            return;
        }
        let mut ends: [(Vec4, Vec4); 4] = [([0.0; 4], [0.0; 4]); 4];
        for (i, e) in ends.iter_mut().enumerate().take(cut.parts) {
            *e = line(self.px, cut.side, i as u8, matches!(cem, 6 | 10)).unwrap_or(*e);
        }
        let (mut t, mut imp): ([f32; MAX_TEXELS], [f32; MAX_TEXELS]) = ([0.0; MAX_TEXELS], [0.0; MAX_TEXELS]);
        let off: f32 = places(self.px, cut.side, &ends, &mut t[..texels], &mut imp[..texels]);
        // Nothing on these lines can beat the block already found.
        if off >= best.err as f32 {
            return;
        }
        let total: f32 = imp[..texels].iter().sum();
        let mut scratch: [f32; 64] = [0.0; 64];
        let left: Vec<f32> = self.shape.grids.iter().map(|g| solve(g, &t[..texels], &imp[..texels], 0, &mut scratch)).collect();
        let channels: f32 = if matches!(cem, 6 | 8) { 3.0 } else { 4.0 };
        let mut ranked: Vec<(f32, &Choice, u32)> = Vec::with_capacity(self.shape.choices.len());
        for c in &self.shape.choices {
            let Some(room) = (128 - c.bits).checked_sub(start) else {
                continue;
            };
            let Some(clv) = COLOR_LEVELS.iter().copied().find(|l| ise_bits(nvals, *l) <= room) else {
                continue;
            };
            // Rounding to steps of `s` leaves s * s / 12 on average; a texel mixes two ends,
            // which keeps about two thirds of their rounding.
            let (cs, ws): (f32, f32) = (255.0 / (clv - 1) as f32, 1.0 / (c.lv - 1) as f32);
            let score: f32 = off + left[c.grid] + total * self.shape.grids[c.grid].noise * ws * ws / 12.0 + texels as f32 * channels * cs * cs / 18.0;
            ranked.push((score, c, clv));
        }
        ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (score, c, clv) in ranked.iter().take(TRIES) {
            // The score is an estimate, so a block that looks a little worse still gets its try.
            if *score > best.err as f32 * SLACK {
                return;
            }
            if let Some(q) = self.tb.of(*clv) {
                self.choice(cut, cem, c, (*clv, q), ends, best);
            }
        }
    }

    /// Fits weights and ends in turn for one weight grid, and keeps the block if it wins.
    fn choice(&self, cut: &Cut, cem: u32, c: &Choice, (clv, q): (u32, &Quant), mut ends: [(Vec4, Vec4); 4], best: &mut Best) {
        let texels: usize = self.px.len();
        let g: &Grid = &self.shape.grids[c.grid];
        let Some(ws) = self.shape.weights.iter().find(|w| w.lv == c.lv) else {
            return;
        };
        let n: usize = 2 * ((cem >> 2) as usize + 1);
        let points: usize = g.xw * g.yw;
        let (mut t, mut imp): ([f32; MAX_TEXELS], [f32; MAX_TEXELS]) = ([0.0; MAX_TEXELS], [0.0; MAX_TEXELS]);
        let mut gv: [f32; 64] = [0.0; 64];
        for _ in 0..ROUNDS {
            places(self.px, cut.side, &ends, &mut t[..texels], &mut imp[..texels]);
            solve(g, &t[..texels], &imp[..texels], SOLVES, &mut gv);
            let mut pairs: [Pair; 64] = [(0, 0); 64];
            let mut vals: [u32; 64] = [0; 64];
            for k in 0..points {
                (pairs[k], vals[k]) = ws.near[(gv[k] * 64.0 + 0.5) as usize];
            }
            let mut w: [u32; MAX_TEXELS] = [0; MAX_TEXELS];
            infill(&vals[..points], 0, 1, g.xw, g.yw, self.shape.bw, self.shape.bh, &mut w);
            let mut cp: [Pair; 18] = [(0, 0); 18];
            let mut got: [Ends; 4] = [([0; 4], [0; 4]); 4];
            for p in 0..cut.parts {
                ends[p] = refit(self.px, cut.side, p as u8, &w[..texels], &ends[p]);
                let aim: Ends = (whole(&ends[p].0), whole(&ends[p].1));
                let idx: [usize; 8] = stored(cem, q, &aim);
                let mut v: [i32; 8] = [0; 8];
                for j in 0..n {
                    (v[j], cp[p * n + j]) = q.value(idx[j]);
                }
                let Some(e) = endpoints(cem, &v[..n]) else {
                    return;
                };
                got[p] = e;
                ends[p] = (e.0.map(|x| x as f32), e.1.map(|x| x as f32));
            }
            let mut err: u32 = 0;
            for i in 0..texels {
                let e: &Ends = &got[cut.side[i] as usize];
                for ch in 0..4 {
                    let v: u8 = blend(e.0[ch], e.1[ch], w[i], self.srgb && ch < 3);
                    err += (v as i32 - self.want[i][ch] as i32).pow(2) as u32;
                }
                if err >= best.err {
                    break;
                }
            }
            if err >= best.err {
                continue;
            }
            let (Some(cb), Some(wb)) = (pack(&cp[..n * cut.parts], clv), pack(&pairs[..points], c.lv)) else {
                return;
            };
            let head: u128 = if cut.parts == 1 {
                ((cem as u128) << 13) | (cb << 17)
            } else {
                ((cut.parts as u128 - 1) << 11) | ((cut.seed as u128) << 13) | ((cem as u128) << 25) | (cb << 29)
            };
            *best = Best { err, block: (c.mode as u128 | head | wb.reverse_bits()).to_le_bytes() };
        }
    }

    /// The two colour partitions that cut the texels most like their two main colours do.
    fn seeds(&self) -> Vec<u32> {
        let texels: usize = self.px.len();
        let Some((a, b)) = line(self.px, &[0; MAX_TEXELS][..texels], 0, false) else {
            return Vec::new();
        };
        let mut mids: [Vec4; 2] = [a, b];
        let mut m: Mask = [0; MASK];
        for _ in 0..3 {
            m = [0; MASK];
            let mut sum: [Vec4; 2] = [[0.0; 4]; 2];
            let mut n: [f32; 2] = [0.0; 2];
            for (i, p) in self.px.iter().enumerate() {
                let (da, db): (Vec4, Vec4) = (sub(p, &mids[0]), sub(p, &mids[1]));
                let k: usize = (dot(&db, &db) < dot(&da, &da)) as usize;
                m[i / 64] |= (k as u64) << (i % 64);
                sum[k] = along(&sum[k], p, 1.0);
                n[k] += 1.0;
            }
            for k in 0..2 {
                if n[k] > 0.0 {
                    mids[k] = sum[k].map(|v| v / n[k]);
                }
            }
        }
        let off = |s: &Mask| -> u32 {
            let d: u32 = (0..MASK).map(|i| (m[i] ^ s[i]).count_ones()).sum();
            d.min(texels as u32 - d)
        };
        let mut near: Vec<(u32, u32)> = self.shape.splits.iter().map(|(seed, s)| (off(s), *seed)).collect();
        near.sort_unstable();
        near.into_iter().take(SEEDS).map(|x| x.1).collect()
    }
}

/// Improves `first`, a block meant to show `want`, until it is good enough or nothing better
/// is found, and gives `first` back when nothing beats it. `like` is the game's own block,
/// whose partition suits the picture.
pub fn encode(want: &[Px], like: &[u8; 16], first: &[u8; 16], srgb: bool, shape: &Shape, tb: &Tables) -> [u8; 16] {
    let texels: usize = shape.bw * shape.bh;
    let mut best: Best = Best { err: u32::MAX, block: *first };
    if want.len() != texels || shape.choices.is_empty() {
        return best.block;
    }
    let mut now: [Px; MAX_TEXELS] = [[0; 4]; MAX_TEXELS];
    if decode_block(first, shape.bw, shape.bh, srgb, &mut now) {
        best.err = gap(&now[..texels], want);
    }
    let (good, rough): (u32, u32) = (GOOD * texels as u32, ROUGH * texels as u32);
    if best.err <= good {
        return best.block;
    }
    let mut px: [Vec4; MAX_TEXELS] = [[0.0; 4]; MAX_TEXELS];
    let mut sum: [u32; 4] = [0; 4];
    for (p, w) in px.iter_mut().zip(want) {
        *p = w.map(|v| v as f32);
        for c in 0..4 {
            sum[c] += w[c] as u32;
        }
    }
    let flat: Px = sum.map(|v| ((v + texels as u32 / 2) / texels as u32) as u8);
    let err: u32 = want.iter().map(|w| gap(&[*w], &[flat])).sum();
    if err < best.err {
        best = Best { err, block: solid(flat) };
    }
    let job: Job = Job { shape, tb, srgb, want, px: &px[..texels] };
    let cems: [u32; 2] = if want.iter().all(|w| w[3] == 255) { [8, 6] } else { [12, 10] };
    let x: u128 = u128::from_le_bytes(*like);
    let parts: usize = if rd(x, 0, 9) == 0x1fc { 1 } else { rd(x, 11, 2) as usize + 1 };
    let mut side: [u8; MAX_TEXELS] = [0; MAX_TEXELS];
    let own: (usize, u32) = (parts, if parts > 1 { rd(x, 13, 10) } else { 0 });
    let mut tries: Vec<(usize, u32)> = vec![own];
    let mut k: usize = 0;
    while best.err > good && k < tries.len() {
        let (parts, seed): (usize, u32) = tries[k];
        shape.sides(parts, seed, &mut side);
        for cem in cems {
            if best.err > good {
                job.cut(&Cut { parts, seed, side: &side[..texels] }, cem, &mut best);
            }
        }
        if k == 0 && best.err > rough {
            tries.push((1, 0));
            tries.extend(job.seeds().into_iter().map(|s| (2, s)));
            tries.dedup();
        }
        k += 1;
    }
    best.block
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [(usize, usize); 6] = [(4, 4), (5, 4), (8, 5), (8, 6), (10, 8), (12, 12)];

    fn made(want: &[Px], bw: usize, bh: usize) -> f32 {
        let (tb, shape): (Tables, Shape) = (Tables::new(), Shape::new(bw, bh));
        let far: [u8; 16] = solid([0, 0, 0, 0]);
        let b: [u8; 16] = encode(want, &far, &far, true, &shape, &tb);
        let mut out: Vec<Px> = vec![[0; 4]; bw * bh];
        assert!(decode_block(&b, bw, bh, true, &mut out), "{bw}x{bh}");
        (gap(want, &out) as f32 / (bw * bh) as f32).sqrt()
    }

    fn fill(bw: usize, bh: usize, f: &dyn Fn(usize, usize) -> Px) -> Vec<Px> {
        (0..bw * bh).map(|i| f(i % bw, i / bw)).collect()
    }

    #[test]
    fn a_flat_colour_is_exact_at_every_size() {
        for (bw, bh) in SIZES {
            for c in [[32, 64, 30, 255], [1, 2, 3, 255], [250, 7, 130, 90]] {
                assert_eq!(made(&vec![c; bw * bh], bw, bh), 0.0, "{bw}x{bh} {c:?}");
            }
        }
    }

    #[test]
    fn a_slope_of_one_colour_comes_back_close_with_and_without_alpha() {
        for (bw, bh) in SIZES {
            for a in [255u8, 120] {
                let want: Vec<Px> = fill(bw, bh, &|x, y| {
                    let k: usize = (x * 16 + y * 8) * 12 / (bw + bh);
                    [20 + k as u8 / 2, 10 + k as u8 / 4, 60 + k as u8 / 3, a]
                });
                let e: f32 = made(&want, bw, bh);
                assert!(e <= 3.0, "{bw}x{bh} alpha {a}: {e}");
            }
        }
    }

    #[test]
    fn two_unlike_colours_in_one_block_both_come_back() {
        for (bw, bh) in SIZES {
            let want: Vec<Px> = fill(bw, bh, &|x, y| if x < bw / 2 { [200 + y as u8, 30, 20, 255] } else { [10, 90, 160 + y as u8, 255] });
            let e: f32 = made(&want, bw, bh);
            assert!(e <= 12.0, "{bw}x{bh}: {e}");
        }
    }

    #[test]
    fn the_first_block_stays_unless_it_is_beaten() {
        let (tb, shape): (Tables, Shape) = (Tables::new(), Shape::new(8, 6));
        let want: Vec<Px> = vec![[40, 80, 120, 255]; 48];
        let near: [u8; 16] = solid([41, 80, 120, 255]);
        assert_eq!(encode(&want, &near, &near, true, &shape, &tb), near);
        let far: [u8; 16] = solid([140, 80, 120, 255]);
        assert_eq!(encode(&want, &far, &far, true, &shape, &tb), solid([40, 80, 120, 255]));
        assert_eq!(encode(&want[..5], &far, &far, true, &shape, &tb), far, "a wrong texel count changes nothing");
    }

    #[test]
    fn every_grid_tap_adds_up_to_one() {
        for (bw, bh) in SIZES {
            let s: Shape = Shape::new(bw, bh);
            assert!(!s.choices.is_empty() && !s.splits.is_empty());
            for g in &s.grids {
                for t in &g.taps {
                    let sum: f32 = t.iter().map(|x| x.1).sum();
                    assert!((sum - 1.0).abs() < 1e-6, "{bw}x{bh} grid {}x{}: {sum}", g.xw, g.yw);
                }
            }
        }
    }
}
