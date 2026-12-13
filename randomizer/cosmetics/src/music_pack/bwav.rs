//! WAV in, BWAV out: the game's stream format (DSP-ADPCM, 48 kHz) and the header-only copy
//! its sound bank keeps of each stream.

use super::dsp;
use crate::error::{Error as E, Res};

pub const RATE: u32 = 48000;
const HEAD: usize = 0x10;
const CHANNEL: usize = 0x4C;
const ALIGN: usize = 0x40;

pub fn le16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

pub fn le32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn put16(b: &mut [u8], o: usize, v: u16) {
    b[o..o + 2].copy_from_slice(&v.to_le_bytes());
}

fn put32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

fn align(v: usize) -> usize {
    v.div_ceil(ALIGN) * ALIGN
}

/// A decoded WAV: rate, channels as -1..1 floats, and the `smpl` loop (start, end inclusive).
pub struct Wav {
    pub rate: u32,
    pub ch: Vec<Vec<f32>>,
    pub lp: Option<(u64, u64)>,
}

pub fn read_wav(b: &[u8]) -> Res<Wav> {
    if b.len() < 12 || &b[..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err(E::Format("not a WAV file"));
    }
    let (mut fmt, mut data, mut lp): (Option<&[u8]>, Option<&[u8]>, Option<(u64, u64)>) = (None, None, None);
    let mut p: usize = 12;
    while p + 8 <= b.len() {
        let id: &[u8] = &b[p..p + 4];
        let n: usize = le32(b, p + 4) as usize;
        let body: &[u8] = &b[p + 8..(p + 8 + n).min(b.len())];
        match id {
            b"fmt " if body.len() >= 16 => fmt = Some(body),
            b"data" => data = Some(body),
            b"smpl" if body.len() >= 60 && le32(body, 28) > 0 => lp = Some((le32(body, 44) as u64, le32(body, 48) as u64)),
            _ => {}
        }
        p += 8 + n + (n & 1);
    }
    let fmt: &[u8] = fmt.ok_or(E::Format("the WAV file has no format chunk"))?;
    let data: &[u8] = data.ok_or(E::Format("the WAV file has no sound data"))?;
    let mut tag: u16 = le16(fmt, 0);
    let nch: usize = le16(fmt, 2) as usize;
    let rate: u32 = le32(fmt, 4);
    let bits: u16 = le16(fmt, 14);
    if tag == 0xFFFE && fmt.len() >= 26 {
        tag = le16(fmt, 24);
    }
    if nch == 0 || rate < 8000 || rate > 384_000 {
        return Err(E::Format("the WAV file has no channels or an odd sample rate"));
    }
    let bps: usize = bits as usize / 8;
    if !matches!((tag, bits), (1, 8) | (1, 16) | (1, 24) | (1, 32) | (3, 32)) {
        return Err(E::Format("the WAV file is not 8, 16, 24 or 32-bit PCM or 32-bit float"));
    }
    let frames: usize = data.len() / (bps * nch);
    let mut ch: Vec<Vec<f32>> = vec![Vec::with_capacity(frames); nch];
    for f in 0..frames {
        for (c, out) in ch.iter_mut().enumerate() {
            let o: usize = (f * nch + c) * bps;
            let s: &[u8] = &data[o..o + bps];
            out.push(match (tag, bits) {
                (1, 16) => i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0,
                (1, 24) => (i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f32 / 8_388_608.0,
                (1, 32) => i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0,
                (1, _) => (s[0] as f32 - 128.0) / 128.0,
                _ => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
            });
        }
    }
    Ok(Wav { rate, ch, lp })
}

/// Windowed-sinc resampler (Blackman, 32 taps each side) with a low-pass at the lower Nyquist.
pub fn resample(x: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to {
        return x.to_vec();
    }
    const HALF: i64 = 32;
    const MOST_PHASES: u64 = 4096;
    let ratio: f64 = to as f64 / from as f64;
    let n: usize = ((x.len() as f64) * ratio).round() as usize;
    let cut: f64 = ratio.min(1.0) * 0.97;
    let pi: f64 = std::f64::consts::PI;
    // Output sample i sits at input time i * from / to. Its fraction past the input sample
    // before it repeats every `to / gcd` outputs, so the windowed-sinc weights for each
    // fraction are made once (a rate pair with a longer cycle uses 4096 fractions).
    let (from64, to64): (u64, u64) = (from as u64, to as u64);
    let g: u64 = gcd(from64, to64);
    let cycle: u64 = to64 / g;
    let phases: u64 = cycle.min(MOST_PHASES);
    let taps: usize = (2 * HALF) as usize;
    let mut table: Vec<f64> = vec![0.0; phases as usize * taps];
    for ph in 0..phases {
        let frac: f64 = ph as f64 / phases as f64;
        let row: &mut [f64] = &mut table[ph as usize * taps..][..taps];
        let mut wsum: f64 = 0.0;
        for (j, k) in ((-HALF + 1)..=HALF).enumerate() {
            let d: f64 = frac - k as f64;
            let wpos: f64 = (d / HALF as f64 + 1.0) / 2.0;
            let w: f64 = if (0.0..=1.0).contains(&wpos) {
                let sinc: f64 = if d.abs() < 1e-9 { 1.0 } else { (pi * d * cut).sin() / (pi * d * cut) };
                sinc * (0.42 - 0.5 * (2.0 * pi * wpos).cos() + 0.08 * (4.0 * pi * wpos).cos())
            } else {
                0.0
            };
            row[j] = w;
            wsum += w;
        }
        let wsum: f64 = wsum.max(1e-9);
        row.iter_mut().for_each(|w| *w /= wsum);
    }
    let mut out: Vec<f32> = Vec::with_capacity(n);
    for i in 0..n as u64 {
        let at: u64 = i * from64;
        let c: i64 = (at / to64) as i64;
        let ph: usize = if phases == cycle { ((at % to64) / g) as usize } else { ((at % to64) * phases / to64) as usize };
        let row: &[f64] = &table[ph * taps..][..taps];
        let first: i64 = c - HALF + 1;
        let mut acc: f64 = 0.0;
        if first >= 0 && (first as usize + taps) <= x.len() {
            let xs: &[f32] = &x[first as usize..first as usize + taps];
            for (v, w) in xs.iter().zip(row) {
                acc += *v as f64 * w;
            }
        } else {
            for (j, w) in row.iter().enumerate() {
                let k: i64 = first + j as i64;
                if k >= 0 && (k as usize) < x.len() {
                    acc += x[k as usize] as f64 * w;
                }
            }
        }
        out.push(acc as f32);
    }
    out
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Builds a stream: DSP-ADPCM at 48 kHz, looping from `lp.0` to `lp.1` (exclusive), or once.
pub fn build(chs: &[Vec<i16>], lp: Option<(u32, u32)>) -> Vec<u8> {
    let nch: usize = chs.len();
    let ns: usize = chs[0].len();
    let hlen: usize = HEAD + CHANNEL * nch;
    let mut enc: Vec<([i16; 16], Vec<u8>, (u16, i16, i16))> = Vec::new();
    for c in chs {
        let co: [i16; 16] = dsp::coefs(c);
        let data: Vec<u8> = dsp::encode(c, &co);
        let ctx: (u16, i16, i16) = match lp {
            Some((s, _)) => {
                let s: usize = s as usize;
                let dec: Vec<i16> = dsp::decode(&data, ns, &co);
                (data[(s / 14) * 8] as u16, if s >= 1 { dec[s - 1] } else { 0 }, if s >= 2 { dec[s - 2] } else { 0 })
            }
            None => (data[0] as u16, 0, 0),
        };
        enc.push((co, data, ctx));
    }
    let mut offs: Vec<usize> = Vec::new();
    let mut at: usize = align(hlen);
    for (i, e) in enc.iter().enumerate() {
        offs.push(at);
        at += e.1.len();
        if i + 1 < enc.len() {
            at = align(at);
        }
    }
    let mut f: Vec<u8> = vec![0; at];
    f[..4].copy_from_slice(b"BWAV");
    put16(&mut f, 4, 0xFEFF);
    put16(&mut f, 6, 1);
    put16(&mut f, 0xE, nch as u16);
    let mut all: Vec<u8> = Vec::new();
    let (le, ls): (u32, u32) = match lp {
        Some((s, e)) => (e, s),
        None => (u32::MAX, 0),
    };
    for (i, (co, data, ctx)) in enc.iter().enumerate() {
        let o: usize = HEAD + CHANNEL * i;
        put16(&mut f, o, 1);
        put16(&mut f, o + 2, i as u16);
        put32(&mut f, o + 4, RATE);
        put32(&mut f, o + 8, ns as u32);
        put32(&mut f, o + 0xC, ns as u32);
        for (k, v) in co.iter().enumerate() {
            put16(&mut f, o + 0x10 + 2 * k, *v as u16);
        }
        put32(&mut f, o + 0x30, offs[i] as u32);
        put32(&mut f, o + 0x34, offs[i] as u32);
        put32(&mut f, o + 0x38, 1);
        put32(&mut f, o + 0x3C, le);
        put32(&mut f, o + 0x40, ls);
        put16(&mut f, o + 0x44, ctx.0);
        put16(&mut f, o + 0x46, ctx.1 as u16);
        put16(&mut f, o + 0x48, ctx.2 as u16);
        f[offs[i]..offs[i] + data.len()].copy_from_slice(data);
        all.extend_from_slice(data);
    }
    put32(&mut f, 8, crate::rsizetable::crc32(&all));
    f
}

/// Whether `f` is a stereo BWAV stream with its whole header in the file.
pub fn valid(f: &[u8]) -> bool {
    f.len() >= HEAD + 2 * CHANNEL && f.starts_with(b"BWAV") && le16(f, 0xE) == 2
}

/// The header-only copy the sound bank keeps of a stream: no prefetch samples.
pub fn twin(f: &[u8]) -> Vec<u8> {
    let nch: usize = le16(f, 0xE) as usize;
    let hlen: usize = HEAD + CHANNEL * nch;
    let mut h: Vec<u8> = f[..hlen].to_vec();
    for i in 0..nch {
        let o: usize = HEAD + CHANNEL * i;
        put32(&mut h, o + 0xC, 0);
        put32(&mut h, o + 0x34, align(hlen) as u32);
    }
    h
}

/// How long a stream plays, in seconds, from its header (the first channel's samples and rate).
pub fn seconds(head: &[u8]) -> Option<f64> {
    if head.len() < HEAD + 0xC || !head.starts_with(b"BWAV") {
        return None;
    }
    let rate: u32 = le32(head, HEAD + 4);
    (rate > 0).then(|| le32(head, HEAD + 8) as f64 / rate as f64)
}

pub fn loops(f: &[u8]) -> bool {
    le32(f, HEAD + 0x3C) != u32::MAX
}

/// Decodes every channel of a stream.
pub fn decode(b: &[u8]) -> Vec<Vec<i16>> {
    let nch: usize = le16(b, 0xE) as usize;
    (0..nch)
        .map(|i| {
            let o: usize = HEAD + CHANNEL * i;
            let ns: usize = le32(b, o + 8) as usize;
            let mut co: [i16; 16] = [0; 16];
            for (k, v) in co.iter_mut().enumerate() {
                *v = le16(b, o + 0x10 + 2 * k) as i16;
            }
            dsp::decode(&b[le32(b, o + 0x30) as usize..], ns, &co)
        })
        .collect()
}

/// Peak and RMS of decoded channels, on a -1..1 scale.
pub fn level(chs: &[Vec<i16>]) -> (f32, f32) {
    let (mut pk, mut s, mut n): (f64, f64, usize) = (0.0, 0.0, 0);
    for c in chs {
        for &x in c {
            let v: f64 = x as f64 / 32768.0;
            pk = pk.max(v.abs());
            s += v * v;
            n += 1;
        }
    }
    (pk as f32, (s / n.max(1) as f64).sqrt() as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The resampler before its weights were made once per fraction: three trig calls per tap.
    fn resample_slow(x: &[f32], from: u32, to: u32) -> Vec<f32> {
        let ratio: f64 = to as f64 / from as f64;
        let n: usize = ((x.len() as f64) * ratio).round() as usize;
        let cut: f64 = ratio.min(1.0) * 0.97;
        let half: i64 = 32;
        let pi: f64 = std::f64::consts::PI;
        (0..n)
            .map(|i| {
                let t: f64 = i as f64 / ratio;
                let c: i64 = t.floor() as i64;
                let (mut acc, mut wsum): (f64, f64) = (0.0, 0.0);
                for k in (c - half + 1)..=(c + half) {
                    let d: f64 = t - k as f64;
                    let wpos: f64 = (d / half as f64 + 1.0) / 2.0;
                    if !(0.0..=1.0).contains(&wpos) {
                        continue;
                    }
                    let sinc: f64 = if d.abs() < 1e-9 { 1.0 } else { (pi * d * cut).sin() / (pi * d * cut) };
                    let w: f64 = sinc * (0.42 - 0.5 * (2.0 * pi * wpos).cos() + 0.08 * (4.0 * pi * wpos).cos());
                    wsum += w;
                    if k >= 0 && (k as usize) < x.len() {
                        acc += x[k as usize] as f64 * w;
                    }
                }
                (acc / wsum.max(1e-9)) as f32
            })
            .collect()
    }

    #[test]
    fn the_fast_resampler_gives_what_the_slow_one_gave() {
        let x: Vec<f32> = (0..3000).map(|i| ((i as f32 * 0.031).sin() * 0.6 + (i as f32 * 0.37).sin() * 0.2) * if i % 97 == 0 { -1.0 } else { 1.0 }).collect();
        for (from, to, tol) in [(32000, 48000, 1e-5), (44100, 48000, 1e-5), (22050, 48000, 1e-5), (96000, 48000, 1e-5), (47999, 48000, 2e-3)] {
            let (a, b): (Vec<f32>, Vec<f32>) = (resample(&x, from, to), resample_slow(&x, from, to));
            assert_eq!(a.len(), b.len(), "{from}");
            let worst: f32 = a.iter().zip(&b).map(|(p, q)| (p - q).abs()).fold(0.0, f32::max);
            assert!(worst < tol, "{from} -> {to}: {worst}");
        }
    }

    fn tone(n: usize) -> Vec<Vec<i16>> {
        let l: Vec<i16> = (0..n).map(|i| ((i as f64 * 0.031).sin() * 9000.0 + (i as f64 * 0.0071).sin() * 4000.0) as i16).collect();
        let r: Vec<i16> = l.iter().map(|x| x / 2).collect();
        vec![l, r]
    }

    #[test]
    fn a_built_stream_decodes_close_to_its_input_and_its_crc_and_loop_context_are_right() {
        let pcm: Vec<Vec<i16>> = tone(48000);
        let f: Vec<u8> = build(&pcm, Some((1000, 48000)));
        assert!(valid(&f) && loops(&f));
        let back: Vec<Vec<i16>> = decode(&f);
        let (mut sig, mut err): (f64, f64) = (0.0, 0.0);
        for (a, b) in pcm.iter().zip(&back) {
            for (x, y) in a.iter().zip(b) {
                sig += (*x as f64).powi(2);
                err += (*x as f64 - *y as f64).powi(2);
            }
        }
        assert!(10.0 * (sig / err.max(1.0)).log10() > 30.0);
        let offs: Vec<usize> = (0..2).map(|i| le32(&f, HEAD + CHANNEL * i + 0x30) as usize).collect();
        let len: usize = f.len() - offs[1];
        let all: Vec<u8> = offs.iter().flat_map(|o| f[*o..*o + len].to_vec()).collect();
        assert_eq!(crate::rsizetable::crc32(&all), le32(&f, 8));
        for (i, ch) in back.iter().enumerate() {
            let o: usize = HEAD + CHANNEL * i;
            assert_eq!(le16(&f, o + 0x44), f[offs[i] + (1000 / 14) * 8] as u16);
            assert_eq!(le16(&f, o + 0x46) as i16, ch[999]);
            assert_eq!(le16(&f, o + 0x48) as i16, ch[998]);
        }
        let t: Vec<u8> = twin(&f);
        assert_eq!(t.len(), HEAD + 2 * CHANNEL);
        assert_eq!(le32(&t, HEAD + 0xC), 0);
        assert_eq!(le32(&t, HEAD + 0x34), 0xC0);
    }

    #[test]
    fn a_wav_reads_its_samples_and_loop() {
        let mut w: Vec<u8> = Vec::new();
        let data: Vec<u8> = [1000i16, -1000, 2000, -2000].iter().flat_map(|x| x.to_le_bytes()).collect();
        let mut smpl: Vec<u8> = vec![0; 36];
        smpl[28..32].copy_from_slice(&1u32.to_le_bytes());
        smpl.extend_from_slice(&[0u8; 24]);
        smpl[44..48].copy_from_slice(&1u32.to_le_bytes());
        smpl[48..52].copy_from_slice(&1u32.to_le_bytes());
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&((4 + 24 + 8 + data.len() + 8 + smpl.len()) as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        for v in [1u16, 2] {
            w.extend_from_slice(&v.to_le_bytes());
        }
        w.extend_from_slice(&44100u32.to_le_bytes());
        w.extend_from_slice(&(44100u32 * 4).to_le_bytes());
        for v in [4u16, 16] {
            w.extend_from_slice(&v.to_le_bytes());
        }
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);
        w.extend_from_slice(b"smpl");
        w.extend_from_slice(&(smpl.len() as u32).to_le_bytes());
        w.extend_from_slice(&smpl);
        let r: Wav = read_wav(&w).unwrap();
        assert_eq!((r.rate, r.ch.len(), r.ch[0].len(), r.lp), (44100, 2, 2, Some((1, 1))));
        assert!((r.ch[1][1] + 2000.0 / 32768.0).abs() < 1e-6);
        assert!(read_wav(b"RIFF\0\0\0\0WAVE").is_err());
    }
}
