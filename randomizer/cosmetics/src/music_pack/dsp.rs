//! DSP-ADPCM, the codec of every BGM stream: coefficient search, encoder and decoder,
//! after the public DSPCorrelateCoefs / DSPEncodeFrame algorithm.
type V = [f64; 3];

fn inner(out: &mut V, p: &[i16; 28]) {
    for i in 0..=2 {
        out[i] = 0.0;
        for x in 0..14 {
            out[i] -= p[14 + x - i] as f64 * p[14 + x] as f64;
        }
    }
}

fn outer(m: &mut [V; 3], p: &[i16; 28]) {
    for x in 1..=2 {
        for y in 1..=2 {
            m[x][y] = 0.0;
            for z in 0..14 {
                m[x][y] += p[14 + z - x] as f64 * p[14 + z - y] as f64;
            }
        }
    }
}

fn analyze(m: &mut [V; 3], idx: &mut [usize; 3]) -> bool {
    let mut rec = [0.0f64; 3];
    for x in 1..=2 {
        let v = m[x][1].abs().max(m[x][2].abs());
        if v < f64::EPSILON {
            return true;
        }
        rec[x] = 1.0 / v;
    }
    let mut maxi = 0usize;
    for i in 1..=2 {
        for x in 1..i {
            let mut t = m[x][i];
            for y in 1..x {
                t -= m[x][y] * m[y][i];
            }
            m[x][i] = t;
        }
        let mut val = 0.0;
        for x in i..=2 {
            let mut t = m[x][i];
            for y in 1..i {
                t -= m[x][y] * m[y][i];
            }
            m[x][i] = t;
            let t = t.abs() * rec[x];
            if t >= val {
                val = t;
                maxi = x;
            }
        }
        if maxi != i {
            for y in 1..=2 {
                let t = m[maxi][y];
                m[maxi][y] = m[i][y];
                m[i][y] = t;
            }
            rec[maxi] = rec[i];
        }
        idx[i] = maxi;
        if m[i][i] == 0.0 {
            return true;
        }
        if i != 2 {
            let t = 1.0 / m[i][i];
            for x in i + 1..=2 {
                m[x][i] *= t;
            }
        }
    }
    let (mut mn, mut mx) = (1.0e10f64, 0.0f64);
    for i in 1..=2 {
        let t = m[i][i].abs();
        mn = mn.min(t);
        mx = mx.max(t);
    }
    mn / mx < 1.0e-10
}

fn bidir(m: &[V; 3], idx: &[usize; 3], v: &mut V) {
    let mut x = 0usize;
    for i in 1..=2 {
        let index = idx[i];
        let mut t = v[index];
        v[index] = v[i];
        if x != 0 {
            for y in x..i {
                t -= v[y] * m[i][y];
            }
        } else if t != 0.0 {
            x = i;
        }
        v[i] = t;
    }
    for i in (1..=2).rev() {
        let mut t = v[i];
        for y in i + 1..=2 {
            t -= v[y] * m[i][y];
        }
        v[i] = t / m[i][i];
    }
    v[0] = 1.0;
}

fn quad(v: &mut V) -> bool {
    let v2 = v[2];
    let t = 1.0 - v2 * v2;
    if t == 0.0 {
        return true;
    }
    let v0 = (v[0] - v2 * v2) / t;
    let v1 = (v[1] - v[1] * v2) / t;
    v[0] = v0;
    v[1] = v1;
    v1.abs() > 1.0
}

fn finish(inp: &mut V, out: &mut V) {
    for z in 1..=2 {
        if inp[z] >= 1.0 {
            inp[z] = 0.9999999999;
        } else if inp[z] <= -1.0 {
            inp[z] = -0.9999999999;
        }
    }
    out[0] = 1.0;
    out[1] = inp[2] * inp[1] + inp[1];
    out[2] = inp[2];
}

fn matrix_filter(src: &V, dst: &mut V) {
    let mut m = [[0.0f64; 3]; 3];
    m[2][0] = 1.0;
    for i in 1..=2 {
        m[2][i] = -src[i];
    }
    for i in (1..=2).rev() {
        let val = 1.0 - m[i][i] * m[i][i];
        for y in 1..=i {
            m[i - 1][y] = (m[i][i] * m[i][y] + m[i][y]) / val;
        }
    }
    dst[0] = 1.0;
    for i in 1..=2 {
        dst[i] = 0.0;
        for y in 1..=i {
            dst[i] += m[i][y] * dst[i - y];
        }
    }
}

fn merge_finish(src: &V, dst: &mut V) {
    let mut tmp = [0.0f64; 3];
    let mut val = src[0];
    dst[0] = 1.0;
    for i in 1..=2 {
        let mut v2 = 0.0;
        for y in 1..i {
            v2 += dst[y] * src[i - y];
        }
        dst[i] = if val > 0.0 { -(v2 + src[i]) / val } else { 0.0 };
        tmp[i] = dst[i];
        for y in 1..i {
            dst[y] += dst[i] * dst[i - y];
        }
        val *= 1.0 - dst[i] * dst[i];
    }
    finish(&mut tmp, dst);
}

fn contrast(a: &V, b: &V) -> f64 {
    let val = (b[2] * b[1] + -b[1]) / (1.0 - b[2] * b[2]);
    let v1 = a[0] * a[0] + a[1] * a[1] + a[2] * a[2];
    let v2 = a[0] * a[1] + a[1] * a[2];
    let v3 = a[0] * a[2];
    v1 + 2.0 * val * v2 + 2.0 * (-b[1] * val + -b[2]) * v3
}

fn filter_records(best: &mut [V; 8], exp: usize, recs: &[V]) {
    for _ in 0..2 {
        let mut list = [[0.0f64; 3]; 8];
        let mut cnt = [0usize; 8];
        for r in recs {
            let (mut index, mut value) = (0usize, 1.0e30f64);
            for i in 0..exp {
                let t = contrast(&best[i], r);
                if t < value {
                    value = t;
                    index = i;
                }
            }
            cnt[index] += 1;
            let mut b2 = [0.0; 3];
            matrix_filter(r, &mut b2);
            for i in 0..=2 {
                list[index][i] += b2[i];
            }
        }
        for i in 0..exp {
            if cnt[i] > 0 {
                for y in 0..=2 {
                    list[i][y] /= cnt[i] as f64;
                }
            }
        }
        for i in 0..exp {
            merge_finish(&list[i], &mut best[i]);
        }
    }
}

/// The 8 predictor pairs that suit one channel best.
pub fn coefs(src: &[i16]) -> [i16; 16] {
    let mut hist = [0i16; 28];
    let mut recs: Vec<V> = Vec::new();
    let mut i = 0usize;
    while i < src.len() {
        for z in 0..14 {
            hist[z] = hist[14 + z];
        }
        for z in 0..14 {
            hist[14 + z] = *src.get(i + z).unwrap_or(&0);
        }
        i += 14;
        let mut v1 = [0.0; 3];
        inner(&mut v1, &hist);
        if v1[0].abs() > 10.0 {
            let mut m = [[0.0; 3]; 3];
            outer(&mut m, &hist);
            let mut idx = [0usize; 3];
            if !analyze(&mut m, &mut idx) {
                bidir(&m, &idx, &mut v1);
                if !quad(&mut v1) {
                    let mut r = [0.0; 3];
                    finish(&mut v1, &mut r);
                    recs.push(r);
                }
            }
        }
    }
    let mut best = [[0.0f64; 3]; 8];
    let mut v1 = [1.0, 0.0, 0.0];
    for r in &recs {
        matrix_filter(r, &mut best[0]);
        for y in 1..=2 {
            v1[y] += best[0][y];
        }
    }
    if !recs.is_empty() {
        for y in 1..=2 {
            v1[y] /= recs.len() as f64;
        }
    }
    let v1c = v1;
    merge_finish(&v1c, &mut best[0]);
    let mut exp = 1usize;
    let mut w = 0;
    while w < 3 {
        let v2 = [0.0, -1.0, 0.0];
        for i in 0..exp {
            for y in 0..=2 {
                best[exp + i][y] = 0.01 * v2[y] + best[i][y];
            }
        }
        w += 1;
        exp = 1 << w;
        filter_records(&mut best, exp, &recs);
    }
    let mut out = [0i16; 16];
    for z in 0..8 {
        for k in 0..2 {
            let d = -best[z][k + 1] * 2048.0;
            out[z * 2 + k] = d.round().clamp(-32768.0, 32767.0) as i16;
        }
    }
    out
}

fn clamp16(v: i32) -> i32 {
    v.clamp(-32768, 32767)
}

fn encode_frame(pcm: &mut [i32; 16], n: usize, co: &[i16; 16], out: &mut [u8; 8]) {
    let mut ins = [[0i32; 16]; 8];
    let mut outs = [[0i32; 14]; 8];
    let mut scale = [0i32; 8];
    let mut acc = [0f64; 8];
    for i in 0..8 {
        let (c1, c2) = (co[i * 2] as i32, co[i * 2 + 1] as i32);
        ins[i][0] = pcm[0];
        ins[i][1] = pcm[1];
        let mut dist: i32 = 0;
        for s in 0..n {
            let v1 = (pcm[s] * c2 + pcm[s + 1] * c1) / 2048;
            ins[i][s + 2] = v1;
            let v3 = clamp16(pcm[s + 2] - v1);
            if v3.abs() > dist.abs() {
                dist = v3;
            }
        }
        scale[i] = 0;
        while scale[i] <= 12 && (dist > 7 || dist < -8) {
            scale[i] += 1;
            dist /= 2;
        }
        scale[i] = if scale[i] <= 1 { -1 } else { scale[i] - 2 };
        loop {
            scale[i] += 1;
            acc[i] = 0.0;
            let mut index: i32 = 0;
            for s in 0..n {
                let v1 = ins[i][s] * c2 + ins[i][s + 1] * c1;
                let v2 = ((pcm[s + 2] << 11) - v1) / 2048;
                let d = v2 as f64 / (1i64 << scale[i]) as f64;
                let mut v3 = if v2 > 0 { (d + 0.4999999) as i32 } else { (d - 0.4999999) as i32 };
                if v3 < -8 {
                    let e = -8 - v3;
                    if index < e {
                        index = e;
                    }
                    v3 = -8;
                } else if v3 > 7 {
                    let e = v3 - 7;
                    if index < e {
                        index = e;
                    }
                    v3 = 7;
                }
                outs[i][s] = v3;
                let v1 = (v1 + ((v3 * (1 << scale[i])) << 11) + 1024) >> 11;
                let v2 = clamp16(v1);
                ins[i][s + 2] = v2;
                let e = (pcm[s + 2] - v2) as f64;
                acc[i] += e * e;
            }
            let mut x = index + 8;
            while x > 256 {
                scale[i] += 1;
                if scale[i] >= 12 {
                    scale[i] = 11;
                }
                x >>= 1;
            }
            if !(scale[i] < 12 && index > 1) {
                break;
            }
        }
    }
    let mut bi = 0;
    for i in 1..8 {
        if acc[i] < acc[bi] {
            bi = i;
        }
    }
    for s in 0..n {
        pcm[s + 2] = ins[bi][s + 2];
    }
    out[0] = (((bi as i32) << 4) & 0x70 | (scale[bi] & 0xF)) as u8;
    for s in n..14 {
        outs[bi][s] = 0;
    }
    for y in 0..7 {
        out[y + 1] = ((outs[bi][y * 2] << 4) | (outs[bi][y * 2 + 1] & 0xF)) as u8;
    }
}

/// Encodes one channel. Output is whole 8-byte frames.
pub fn encode(src: &[i16], co: &[i16; 16]) -> Vec<u8> {
    let frames = src.len().div_ceil(14);
    let mut out = Vec::with_capacity(frames * 8);
    let mut pcm = [0i32; 16];
    for f in 0..frames {
        let n = (src.len() - f * 14).min(14);
        for s in 0..14 {
            pcm[s + 2] = *src.get(f * 14 + s).unwrap_or(&0) as i32;
        }
        let mut fr = [0u8; 8];
        encode_frame(&mut pcm, n, co, &mut fr);
        out.extend_from_slice(&fr);
        pcm[0] = pcm[14];
        pcm[1] = pcm[15];
    }
    out
}

/// Decodes `ns` samples of one channel.
pub fn decode(data: &[u8], ns: usize, co: &[i16; 16]) -> Vec<i16> {
    let mut out = Vec::with_capacity(ns);
    let (mut h1, mut h2) = (0i32, 0i32);
    let mut f = 0;
    while out.len() < ns {
        let ps = data[f * 8];
        let pred = ((ps >> 4) & 7) as usize;
        let sc = 1i32 << (ps & 0xF);
        let (c1, c2) = (co[pred * 2] as i32, co[pred * 2 + 1] as i32);
        for k in 0..14 {
            if out.len() >= ns {
                break;
            }
            let b = data[f * 8 + 1 + k / 2];
            let nib = if k % 2 == 0 { (b >> 4) as i32 } else { (b & 0xF) as i32 };
            let nib = if nib >= 8 { nib - 16 } else { nib };
            let s = clamp16((((nib * sc) << 11) + 1024 + c1 * h1 + c2 * h2) >> 11);
            h2 = h1;
            h1 = s;
            out.push(s as i16);
        }
        f += 1;
    }
    out
}
