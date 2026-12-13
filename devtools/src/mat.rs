use ootrr_core::error::{Error, Res};

pub type V3 = [f64; 3];
pub type M3 = [[f64; 3]; 3];

pub const ONE: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn mul(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}

pub fn by(m: &M3, v: V3) -> V3 {
    [dot(m[0], v), dot(m[1], v), dot(m[2], v)]
}

pub fn times(a: &M3, b: &M3) -> M3 {
    let mut out: M3 = [[0.0; 3]; 3];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    out
}

pub fn det(m: &M3) -> f64 {
    dot(m[0], cross(m[1], m[2]))
}

pub fn quat(q: [f64; 4]) -> Res<M3> {
    let n: f64 = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    if !(n > 0.5 && n < 2.0) {
        return Err(Error::Msg(format!("an instance has a bad rotation {q:?}")));
    }
    let [x, y, z, w]: [f64; 4] = q.map(|v| v / n);
    Ok([
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ])
}

pub fn euler(r: V3) -> M3 {
    let [cx, cy, cz]: V3 = r.map(f64::cos);
    let [sx, sy, sz]: V3 = r.map(f64::sin);
    let rx: M3 = [[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]];
    let ry: M3 = [[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]];
    let rz: M3 = [[cz, -sz, 0.0], [sz, cz, 0.0], [0.0, 0.0, 1.0]];
    times(&times(&rz, &ry), &rx)
}

struct Svd {
    u: Vec<V3>,
    s: V3,
    v: M3,
}

fn svd(rows: &[V3]) -> Svd {
    let mut u: Vec<V3> = rows.to_vec();
    let mut v: M3 = ONE;
    for _ in 0..60 {
        let mut off: f64 = 0.0;
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            let (mut a, mut b, mut c): (f64, f64, f64) = (0.0, 0.0, 0.0);
            for r in &u {
                a += r[p] * r[p];
                b += r[q] * r[q];
                c += r[p] * r[q];
            }
            if c == 0.0 || c.abs() <= 1e-16 * (a * b).sqrt() {
                continue;
            }
            off = off.max(c.abs() / (a * b).sqrt());
            let z: f64 = (b - a) / (2.0 * c);
            let t: f64 = z.signum() / (z.abs() + (1.0 + z * z).sqrt());
            let cs: f64 = 1.0 / (1.0 + t * t).sqrt();
            let sn: f64 = cs * t;
            for r in u.iter_mut().chain(v.iter_mut()) {
                let (x, y): (f64, f64) = (r[p], r[q]);
                r[p] = cs * x - sn * y;
                r[q] = sn * x + cs * y;
            }
        }
        if off < 1e-15 {
            break;
        }
    }
    let mut s: V3 = [0.0; 3];
    for (j, x) in s.iter_mut().enumerate() {
        *x = u.iter().map(|r| r[j] * r[j]).sum::<f64>().sqrt();
    }
    Svd { u, s, v }
}

pub fn stretch(m: &M3) -> f64 {
    svd(m).s.into_iter().fold(0.0, f64::max)
}

pub fn least(rows: &[V3], rhs: &[f64]) -> V3 {
    let d: Svd = svd(rows);
    let top: f64 = d.s.into_iter().fold(0.0, f64::max);
    let low: f64 = top * f64::EPSILON * rows.len().max(3) as f64;
    let mut out: V3 = [0.0; 3];
    for j in 0..3 {
        if d.s[j] <= low {
            continue;
        }
        let k: f64 = d.u.iter().zip(rhs).map(|(r, b)| r[j] * b).sum::<f64>() / (d.s[j] * d.s[j]);
        for (i, x) in out.iter_mut().enumerate() {
            *x += d.v[i][j] * k;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: V3, b: V3) -> bool {
        len(sub(a, b)) < 1e-9
    }

    #[test]
    fn a_quarter_turn_is_the_same_by_both_forms() {
        let h: f64 = std::f64::consts::FRAC_PI_2;
        let k: f64 = 0.5f64.sqrt();
        for (q, e) in [([k, 0.0, 0.0, k], [h, 0.0, 0.0]), ([0.0, k, 0.0, k], [0.0, h, 0.0]), ([0.0, 0.0, k, k], [0.0, 0.0, h])] {
            let (a, b): (M3, M3) = (quat(q).unwrap(), euler(e));
            for i in 0..3 {
                assert!(near(a[i], b[i]), "{a:?} {b:?}");
            }
        }
        assert!(quat([0.0; 4]).is_err());
        assert!(quat([f64::NAN, 0.0, 0.0, 1.0]).is_err());
    }

    #[test]
    fn three_planes_meet_at_their_corner() {
        let rows: [V3; 3] = [[1.0, 0.0, 0.0], [0.6, 0.8, 0.0], [0.0, 0.6, 0.8]];
        let x: V3 = [3.0, -2.0, 5.0];
        let rhs: Vec<f64> = rows.iter().map(|r| dot(*r, x)).collect();
        assert!(near(least(&rows, &rhs), x));
    }

    #[test]
    fn fewer_planes_give_the_shortest_answer() {
        assert!(near(least(&[[0.0, 1.0, 0.0]], &[2.0]), [0.0, 2.0, 0.0]));
        assert!(near(least(&[[0.0, 1.0, 0.0], [0.0, 1.0, 0.0]], &[2.0, 4.0]), [0.0, 3.0, 0.0]));
    }

    #[test]
    fn the_most_a_matrix_stretches() {
        let m: M3 = times(&euler([0.3, 0.7, -1.1]), &[[2.0, 0.0, 0.0], [0.0, 0.5, 0.0], [0.0, 0.0, -7.0]]);
        assert!((stretch(&m) - 7.0).abs() < 1e-12);
    }
}
