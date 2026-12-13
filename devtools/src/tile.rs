use ootrr_core::json::Json;

use crate::body::{Ground, VOID};
use crate::shape::Tri;
use crate::surf::Labels;

const CELL: f32 = 62.5;
pub const MAGIC: &[u8; 4] = b"MVT1";

fn nums(v: impl IntoIterator<Item = f64>) -> Json {
    Json::Arr(v.into_iter().map(Json::Num).collect())
}

fn head(j: &Json, pad: bool) -> Vec<u8> {
    let mut t: Vec<u8> = j.to_string().into_bytes();
    while pad && (8 + t.len()) % 8 != 0 {
        t.push(b' ');
    }
    let mut out: Vec<u8> = MAGIC.to_vec();
    out.extend_from_slice(&(t.len() as u32).to_le_bytes());
    out.extend_from_slice(&t);
    out
}

fn cell(t: &Tri) -> (i32, i32) {
    let mid = |a: usize| ((t[0][a] + t[1][a] + t[2][a]) / 3.0 / CELL).floor() as i32;
    (mid(0), mid(2))
}

fn milli(v: f32) -> f64 {
    (v as f64 * 1000.0).round() / 1000.0
}

fn span(tris: &[Tri], order: &[u32]) -> ([f32; 3], [f32; 3]) {
    let mut lo: [f32; 3] = [f32::MAX; 3];
    let mut hi: [f32; 3] = [f32::MIN; 3];
    for p in order.iter().flat_map(|k| &tris[*k as usize]) {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    (lo, hi)
}

fn surfs(l: &Labels) -> Json {
    let one = |v: &Option<String>| v.as_deref().map_or(Json::Null, Json::from);
    Json::Arr(l.rows.iter().map(|r| Json::Arr(r.iter().map(one).collect())).collect())
}

pub fn pack(g: &Ground, l: &Labels) -> Vec<u8> {
    let n: usize = g.tris.len();
    if n == 0 {
        let j: Json = Json::obj()
            .with("tris", Json::Int(0))
            .with("verts", Json::Int(0))
            .with("lo", nums([0.0; 3]))
            .with("step", nums([1.0; 3]))
            .with("chunks", Json::Arr(Vec::new()));
        return head(&j, false);
    }
    let keys: Vec<(i32, i32)> = g.tris.iter().map(cell).collect();
    let mut order: Vec<u32> = (0..n as u32).collect();
    order.sort_by_key(|i| keys[*i as usize]);
    let (lo, hi): ([f32; 3], [f32; 3]) = span(&g.tris, &order);
    let lo: [f64; 3] = lo.map(|v| v as f64);
    let step: [f64; 3] = [0, 1, 2].map(|i| (hi[i] as f64 - lo[i]).max(1e-3) / 65535.0);
    let mut at: Vec<(u64, u32)> = Vec::with_capacity(3 * n);
    for k in &order {
        for p in &g.tris[*k as usize] {
            let q: [u64; 3] = [0, 1, 2].map(|i| ((p[i] as f64 - lo[i]) / step[i]).round_ties_even() as u64);
            at.push((q[0] | q[1] << 16 | q[2] << 32 | ((g.flags[*k as usize] & !VOID) as u64) << 48, at.len() as u32));
        }
    }
    at.sort_unstable();
    let mut verts: Vec<u64> = Vec::new();
    let mut idx: Vec<u32> = vec![0; 3 * n];
    for (v, i) in at {
        if verts.last() != Some(&v) {
            verts.push(v);
        }
        idx[i as usize] = verts.len() as u32 - 1;
    }
    let mut chunks: Vec<Json> = Vec::new();
    let mut a: usize = 0;
    for run in order.chunk_by(|x, y| keys[*x as usize] == keys[*y as usize]) {
        let (cl, ch): ([f32; 3], [f32; 3]) = span(&g.tris, run);
        let mut c: Vec<Json> = vec![Json::Int(3 * a as i64), Json::Int(3 * run.len() as i64)];
        c.extend(cl.into_iter().chain(ch).map(|v| Json::Num(milli(v))));
        chunks.push(Json::Arr(c));
        a += run.len();
    }
    let with: bool = l.of.len() == n;
    let mut j: Json = Json::obj()
        .with("tris", Json::Int(n as i64))
        .with("verts", Json::Int(verts.len() as i64))
        .with("lo", nums(lo))
        .with("step", nums(step))
        .with("chunks", Json::Arr(chunks));
    if with {
        j.put("surfs", surfs(l));
    }
    if let Some(e) = &l.note {
        j.put("surfnote", e.as_str().into());
    }
    let mut out: Vec<u8> = head(&j, true);
    out.reserve_exact(8 * verts.len() + 4 * idx.len() + 2 * n);
    for v in verts {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for i in idx {
        out.extend_from_slice(&i.to_le_bytes());
    }
    if with {
        for k in &order {
            out.extend_from_slice(&l.of[*k as usize].to_le_bytes());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ootrr_core::json::parse;

    fn parts(b: &[u8]) -> (Json, &[u8]) {
        assert_eq!(&b[..4], MAGIC);
        let n: usize = u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as usize;
        (parse(std::str::from_utf8(&b[8..8 + n]).unwrap()).unwrap(), &b[8 + n..])
    }

    #[test]
    fn shared_corners_are_stored_once_and_runs_follow_the_cells() {
        let a: Tri = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 0.0, 10.0]];
        let b: Tri = [[10.0, 0.0, 0.0], [10.0, 0.0, 10.0], [0.0, 0.0, 10.0]];
        let far: Tri = [[-100.0, 5.0, 0.0], [-90.0, 5.0, 0.0], [-100.0, 5.0, 9.0]];
        let g: Ground = Ground { tris: vec![a, far, b], flags: vec![1, 5, 1 | VOID], ..Ground::default() };
        let out: Vec<u8> = pack(&g, &Labels::default());
        let (h, rest): (Json, &[u8]) = parts(&out);
        assert!(h.get("surfs").is_none());
        assert_eq!(h.get("tris").and_then(Json::as_i64), Some(3));
        assert_eq!(h.get("verts").and_then(Json::as_i64), Some(7));
        assert_eq!(rest.len(), 7 * 8 + 9 * 4);
        assert_eq!((out.len() - rest.len()) % 8, 0);
        let c: &[Json] = h.get("chunks").and_then(Json::as_arr).unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].as_arr().unwrap()[1].as_i64(), Some(3));
        assert_eq!(c[1].as_arr().unwrap()[0].as_i64(), Some(3));
        assert_eq!(c[1].as_arr().unwrap()[1].as_i64(), Some(6));
    }

    #[test]
    fn no_triangles_is_a_head_and_nothing_else() {
        let out: Vec<u8> = pack(&Ground::default(), &Labels::default());
        let (h, rest): (Json, &[u8]) = parts(&out);
        assert_eq!(h.get("tris").and_then(Json::as_i64), Some(0));
        assert!(rest.is_empty());
    }

    #[test]
    fn surface_rows_follow_the_packed_order_of_the_triangles() {
        let a: Tri = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 0.0, 10.0]];
        let far: Tri = [[-100.0, 5.0, 0.0], [-90.0, 5.0, 0.0], [-100.0, 5.0, 9.0]];
        let g: Ground = Ground { tris: vec![a, far], flags: vec![1, 1], ..Ground::default() };
        let s = |m: &str| Some(m.to_string());
        let l: Labels = Labels { rows: vec![[s("Stone"), None], [s("Wood"), s("Obj_Lift")]], of: vec![0, 1], note: Some("x".into()) };
        let out: Vec<u8> = pack(&g, &l);
        let (h, rest): (Json, &[u8]) = parts(&out);
        let rows: &[Json] = h.get("surfs").and_then(Json::as_arr).unwrap();
        assert_eq!(rows[1].as_arr().unwrap()[1].as_str(), Some("Obj_Lift"));
        assert!(matches!(rows[0].as_arr().unwrap()[1], Json::Null));
        assert_eq!(h.get("surfnote").and_then(Json::as_str), Some("x"));
        let v: usize = h.get("verts").and_then(Json::as_i64).unwrap() as usize;
        let tail: &[u8] = &rest[8 * v + 4 * 6..];
        assert_eq!(tail, &[1, 0, 0, 0]);
    }
}
