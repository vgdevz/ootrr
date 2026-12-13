use std::fs::OpenOptions as OO;
use std::io::Write as W;
use std::path::Path as P;

use crate::body::{HIDDEN, MOVES};
use crate::mat::{V3, add, dot, len, mul, sub};
use crate::rules::LINK;
use crate::shape::Tri64;
use crate::solid::unit;

pub const MOST: usize = 1_000_000;
pub const AROUND: f64 = 8.0;
pub const BELOW: f64 = 3.0;
pub const ABOVE: f64 = 4.0;
const SCALE: f64 = 30.0;
const MARGIN: f64 = 20.0;
const TOP: f64 = 60.0;
const SIDE: f64 = 530.0;
const FLAT: f64 = 1e-6;
const FLOOR_NY: f64 = 0.5;
const UNDER: f64 = 0.05;
const MESH_MOST: usize = 1500;
const TEXT_MOST: usize = 300;
const BAR: f64 = 2.0;
const WIDE: f64 = 2.0 * AROUND * SCALE;
const HIGH: f64 = (BELOW + ABOVE) * SCALE;
const NO_FACING: &str = "it faces straight up or down, so the side cut is taken along +z";

pub struct Piece {
    pub tri: Tri64,
    pub normal: V3,
    pub flags: u16,
}

pub struct Sheet {
    pub title: String,
    pub actor: V3,
    pub facing: V3,
    pub floor: Option<f64>,
    pub warp: Option<(V3, V3)>,
    pub nearest: Option<V3>,
    pub pieces: Vec<Piece>,
    pub mesh: Option<Vec<Vec<V3>>>,
    pub not_read: Option<String>,
    pub notes: Vec<String>,
}

pub struct Drawn {
    pub svg: String,
    pub found: usize,
    pub drawn: usize,
}

pub fn esc(t: &str) -> String {
    let mut out: String = String::with_capacity(t.len());
    for c in t.chars().take(TEXT_MOST) {
        let k: u32 = c as u32;
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\t' | '\n' | '\r' => out.push(' '),
            _ if k < 0x20 || (0x7f..=0x9f).contains(&k) || k == 0xFFFE || k == 0xFFFF => {}
            _ => out.push(c),
        }
    }
    out
}

fn n(v: f64) -> String {
    if !v.is_finite() {
        return "0".to_string();
    }
    let s: String = format!("{v:.1}");
    match s.as_str() {
        "-0.0" | "0.0" => "0".to_string(),
        _ => s.strip_suffix(".0").map(str::to_string).unwrap_or(s),
    }
}

fn spot(v: V3) -> String {
    format!("{}, {}, {}", n(v[0]), n(v[1]), n(v[2]))
}

pub fn refuse(path: &P) -> Result<(), String> {
    let shown: String = path.display().to_string();
    if path.file_name().is_none() || !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
        return Err(format!("--cut takes a file name that ends in .svg, not {shown}"));
    }
    if path.symlink_metadata().is_ok() {
        return Err(format!("{shown} exists: --cut never overwrites a file"));
    }
    let dir: &P = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => P::new("."),
    };
    if !dir.is_dir() {
        return Err(format!("the folder of {shown} doesn't exist: --cut makes none"));
    }
    let full: std::path::PathBuf = dir.canonicalize().map_err(|e| format!("the folder of {shown} can't be read: {e}"))?;
    if let Some(g) = full.ancestors().find(|a| a.join(".git").exists()) {
        return Err(format!("{shown} is inside a git work tree ({}): the drawing holds collision outlines, which are game data", g.display()));
    }
    Ok(())
}

pub fn write(path: &P, svg: &str) -> Result<(), String> {
    refuse(path)?;
    let mut f: std::fs::File = OO::new().write(true).create_new(true).open(path).map_err(|e| format!("{} can't be created: {e}", path.display()))?;
    f.write_all(svg.as_bytes()).map_err(|e| format!("{} can't be written: {e}", path.display()))
}

fn horizontal(f: V3) -> (V3, bool) {
    let d: V3 = unit([f[0], 0.0, f[2]]);
    if len(d) < 0.5 { ([0.0, 0.0, 1.0], false) } else { (d, true) }
}

fn crossing(poly: &[V3], a: V3, d: V3) -> Vec<[(f64, f64); 2]> {
    let side: V3 = [-d[2], 0.0, d[0]];
    let at = |p: V3| (dot(sub(p, a), d), p[1] - a[1]);
    let s: Vec<f64> = poly.iter().map(|p| dot(sub(*p, a), side)).collect();
    if s.iter().all(|x| x.abs() < FLAT) {
        return (0..poly.len()).map(|i| [at(poly[i]), at(poly[(i + 1) % poly.len()])]).collect();
    }
    let mut pts: Vec<(f64, f64)> = Vec::new();
    for i in 0..poly.len() {
        let j: usize = (i + 1) % poly.len();
        if s[i].abs() < FLAT {
            pts.push(at(poly[i]));
        } else if s[j].abs() >= FLAT && s[i] * s[j] < 0.0 {
            let t: f64 = s[i] / (s[i] - s[j]);
            pts.push(at(add(poly[i], mul(sub(poly[j], poly[i]), t))));
        }
    }
    let first: Option<&(f64, f64)> = pts.iter().min_by(|x, y| x.0.total_cmp(&y.0));
    let last: Option<&(f64, f64)> = pts.iter().max_by(|x, y| x.0.total_cmp(&y.0));
    match (first, last) {
        (Some(x), Some(y)) if pts.len() >= 2 => vec![[*x, *y]],
        _ => Vec::new(),
    }
}

fn height_at(t: &Tri64, x: f64, z: f64) -> Option<f64> {
    let det: f64 = (t[1][2] - t[2][2]) * (t[0][0] - t[2][0]) + (t[2][0] - t[1][0]) * (t[0][2] - t[2][2]);
    if det.abs() < 1e-12 {
        return None;
    }
    let a: f64 = ((t[1][2] - t[2][2]) * (x - t[2][0]) + (t[2][0] - t[1][0]) * (z - t[2][2])) / det;
    let b: f64 = ((t[2][2] - t[0][2]) * (x - t[2][0]) + (t[0][0] - t[2][0]) * (z - t[2][2])) / det;
    let c: f64 = 1.0 - a - b;
    let e: f64 = -1e-9;
    (a >= e && b >= e && c >= e).then(|| a * t[0][1] + b * t[1][1] + c * t[2][1])
}

fn meets(poly: &[V3], a: V3) -> bool {
    let top = |k: usize| poly.iter().map(|p| p[k]).fold(f64::MIN, f64::max);
    let low = |k: usize| poly.iter().map(|p| p[k]).fold(f64::MAX, f64::min);
    low(0) <= a[0] + AROUND && top(0) >= a[0] - AROUND && low(2) <= a[2] + AROUND && top(2) >= a[2] - AROUND && low(1) <= a[1] + ABOVE && top(1) >= a[1] - BELOW
}

fn centre(poly: &[V3]) -> V3 {
    mul(poly.iter().fold([0.0; 3], |s, p| add(s, *p)), 1.0 / poly.len().max(1) as f64)
}

fn style(flags: u16) -> usize {
    usize::from(flags & MOVES != 0) + 2 * usize::from(flags & HIDDEN != 0)
}

const STYLES: [&str; 4] = ["", " m", " h", " mh"];

struct Groups {
    paths: [[String; 4]; 2],
}

impl Groups {
    fn new() -> Groups {
        Groups { paths: Default::default() }
    }

    fn out(&self, extra: &str) -> String {
        let mut s: String = String::new();
        for (k, kind) in ["f", "w"].iter().enumerate() {
            for (i, d) in self.paths[k].iter().enumerate().filter(|(_, d)| !d.is_empty()) {
                let more: &str = if k == 0 { extra } else { "" };
                s += &format!("<path class=\"{kind}{more}{}\" d=\"{d}\"/>", STYLES[i]);
            }
        }
        s
    }
}

fn render(s: &Sheet, pieces: &[usize], mesh: &[usize], found: usize, meshed: usize) -> String {
    let a: V3 = s.actor;
    let (d, level): (V3, bool) = horizontal(s.facing);
    let cx: f64 = MARGIN + WIDE / 2.0;
    let cy: f64 = TOP + WIDE / 2.0;
    let sy: f64 = TOP;
    let top = |p: V3| (cx + (p[0] - a[0]) * SCALE, cy + (p[2] - a[2]) * SCALE);
    let side = |u: f64, y: f64| (SIDE + (u + AROUND) * SCALE, sy + (ABOVE - (y - a[1])) * SCALE);
    let on = |p: V3| side(dot(sub(p, a), d), p[1]);
    let mut above: Groups = Groups::new();
    let mut across: Groups = Groups::new();
    let mut under: String = String::new();
    for i in pieces {
        let p: &Piece = &s.pieces[*i];
        let kind: usize = usize::from(p.normal[1].abs() < FLOOR_NY || p.normal[1] < 0.0);
        let poly: String = p.tri.iter().enumerate().map(|(k, v)| {
            let (x, y): (f64, f64) = top(*v);
            format!("{}{} {}", if k == 0 { "M" } else { "L" }, n(x), n(y))
        }).collect::<String>() + "Z";
        above.paths[kind][style(p.flags)] += &poly;
        if kind == 0 && s.floor.is_some_and(|f| height_at(&p.tri, a[0], a[2]).is_some_and(|y| (y - f).abs() <= UNDER)) {
            under += &poly;
        }
        for [(u0, y0), (u1, y1)] in crossing(&p.tri, a, d) {
            let (x0, q0): (f64, f64) = side(u0, y0 + a[1]);
            let (x1, q1): (f64, f64) = side(u1, y1 + a[1]);
            across.paths[kind][style(p.flags)] += &format!("M{} {}L{} {}", n(x0), n(q0), n(x1), n(q1));
        }
    }
    let mut net: String = String::new();
    let mut cut: String = String::new();
    if let Some(m) = &s.mesh {
        for i in mesh {
            let poly: &Vec<V3> = &m[*i];
            net += &poly.iter().enumerate().map(|(k, v)| {
                let (x, y): (f64, f64) = top(*v);
                format!("{}{} {}", if k == 0 { "M" } else { "L" }, n(x), n(y))
            }).collect::<String>();
            net += "Z";
            for [(u0, y0), (u1, y1)] in crossing(poly, a, d) {
                let (x0, q0): (f64, f64) = side(u0, y0 + a[1]);
                let (x1, q1): (f64, f64) = side(u1, y1 + a[1]);
                cut += &format!("M{} {}L{} {}", n(x0), n(q0), n(x1), n(q1));
            }
        }
    }
    let mut o: String = String::new();
    let w: f64 = SIDE + WIDE + MARGIN;
    let h: f64 = TOP + WIDE + 230.0;
    o += &format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">", n(w), n(h), n(w), n(h));
    o += "<title>";
    o += &esc(&s.title);
    o += "</title><style>text{font:12px sans-serif;fill:#222}.t1{font:bold 14px sans-serif}.warn{fill:#b00020}path,line,rect,circle,polygon{fill:none;stroke-width:1}.f{stroke:#2a6fb0}.w{stroke:#c96a00}.n{stroke:#2b9a4b;stroke-width:.7}.m{stroke-dasharray:6 3}.h{stroke-dasharray:1.5 3}.mh{stroke-dasharray:6 3 1.5 3}.fill{fill:#2a6fb0;fill-opacity:.1}.under{fill:#2a6fb0;fill-opacity:.45;stroke:#2a6fb0}.a{stroke:#d00000;fill:#d00000}.fl{stroke:#2a6fb0;stroke-width:2.5}.wp{stroke:#c000c0;fill:#c000c0;fill-opacity:.25;stroke-width:2}.nr{stroke:#6a2bb0;stroke-width:2}.box{stroke:#888}.bg{fill:#fff;stroke:none}.sc{stroke:#222;stroke-width:2}</style>";
    o += &format!("<defs><clipPath id=\"c1\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath><clipPath id=\"c2\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath></defs>", n(MARGIN), n(TOP), n(WIDE), n(WIDE), n(SIDE), n(sy), n(WIDE), n(HIGH));
    o += &format!("<rect class=\"bg\" width=\"{}\" height=\"{}\"/>", n(w), n(h));
    o += &format!("<text class=\"t1\" x=\"{}\" y=\"24\">{}</text>", n(MARGIN), esc(&s.title));
    o += &format!("<text x=\"{}\" y=\"44\">from above: x to the right, z down the page, side cut: along its facing{}</text>", n(MARGIN), if level { "" } else { ", which is straight up or down" });
    o += &format!("<text x=\"{}\" y=\"{}\">from above</text><text x=\"{}\" y=\"{}\">side cut along the facing, to the right</text>", n(MARGIN), n(TOP - 6.0), n(SIDE), n(sy - 6.0));
    o += &format!("<rect class=\"box\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/><rect class=\"box\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/>", n(MARGIN), n(TOP), n(WIDE), n(WIDE), n(SIDE), n(sy), n(WIDE), n(HIGH));
    o += "<g clip-path=\"url(#c1)\">";
    if !net.is_empty() {
        o += &format!("<path class=\"n\" d=\"{net}\"/>");
    }
    o += &above.out(" fill");
    if !under.is_empty() {
        o += &format!("<path class=\"under\" d=\"{under}\"/>");
    }
    let (ax, ay): (f64, f64) = top(a);
    let tip: V3 = add(a, mul(d, BAR));
    let (tx, ty): (f64, f64) = top(tip);
    o += &format!("<line class=\"a\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/><circle class=\"a\" cx=\"{}\" cy=\"{}\" r=\"5\"/><text x=\"{}\" y=\"{}\">actor</text>", n(ax), n(ay), n(tx), n(ty), n(ax), n(ay), n(ax + 8.0), n(ay - 8.0));
    if let Some((at, face)) = s.warp {
        let (wx, wy): (f64, f64) = top(at);
        let (fx, fy): (f64, f64) = top(face);
        o += &format!("<line class=\"wp\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/><circle class=\"wp\" cx=\"{}\" cy=\"{}\" r=\"{}\"/><text x=\"{}\" y=\"{}\">warp</text>", n(wx), n(wy), n(fx), n(fy), n(wx), n(wy), n(0.5 * SCALE), n(wx + 8.0), n(wy - 8.0));
    }
    if let Some(p) = s.nearest {
        let (px, py): (f64, f64) = top(p);
        o += &format!("<rect class=\"nr\" x=\"{}\" y=\"{}\" width=\"10\" height=\"10\"/><text x=\"{}\" y=\"{}\">nearest</text>", n(px - 5.0), n(py - 5.0), n(px + 8.0), n(py + 18.0));
    }
    o += "</g><g clip-path=\"url(#c2)\">";
    if !cut.is_empty() {
        o += &format!("<path class=\"n\" d=\"{cut}\"/>");
    }
    o += &across.out("");
    if let Some(f) = s.floor {
        let (x0, y0): (f64, f64) = side(-0.6, f);
        let (x1, _): (f64, f64) = side(0.6, f);
        o += &format!("<line class=\"fl\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/><text x=\"{}\" y=\"{}\">floor</text>", n(x0), n(y0), n(x1), n(y0), n(x1 + 4.0), n(y0 + 12.0));
    }
    let (ux, uy): (f64, f64) = side(0.0, a[1]);
    let (vx, vy): (f64, f64) = side(BAR, a[1]);
    o += &format!("<line class=\"a\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/><circle class=\"a\" cx=\"{}\" cy=\"{}\" r=\"5\"/><text x=\"{}\" y=\"{}\">actor</text>", n(ux), n(uy), n(vx), n(vy), n(ux), n(uy), n(ux + 8.0), n(uy - 8.0));
    if let Some((at, _)) = s.warp {
        let (wx, wy): (f64, f64) = on(at);
        o += &format!("<rect class=\"wp\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/><text x=\"{}\" y=\"{}\">warp (Link, {} tall)</text>", n(wx - 0.5 * SCALE), n(wy - LINK.height * SCALE), n(LINK.radius * 2.0 * SCALE), n(LINK.height * SCALE), n(wx + 0.5 * SCALE + 4.0), n(wy - LINK.height * SCALE + 12.0), n(LINK.height));
    }
    if let Some(p) = s.nearest {
        let (px, py): (f64, f64) = on(p);
        o += &format!("<rect class=\"nr\" x=\"{}\" y=\"{}\" width=\"10\" height=\"10\"/><text x=\"{}\" y=\"{}\">nearest</text>", n(px - 5.0), n(py - 5.0), n(px + 8.0), n(py + 18.0));
    }
    o += "</g>";
    let bar: f64 = BAR * SCALE;
    let low: f64 = TOP + WIDE - 14.0;
    o += &format!("<line class=\"sc\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/><text x=\"{}\" y=\"{}\">{} units</text>", n(MARGIN + 10.0), n(low), n(MARGIN + 10.0 + bar), n(low), n(MARGIN + 10.0), n(low - 6.0), n(BAR));
    let low2: f64 = sy + HIGH - 14.0;
    o += &format!("<line class=\"sc\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/><text x=\"{}\" y=\"{}\">{} units</text>", n(SIDE + 10.0), n(low2), n(SIDE + 10.0 + bar), n(low2), n(SIDE + 10.0), n(low2 - 6.0), n(BAR));
    if let Some(why) = &s.not_read {
        for (x, y) in [(MARGIN + 10.0, TOP + 24.0), (SIDE + 10.0, sy + 24.0)] {
            o += &format!("<text class=\"warn\" x=\"{}\" y=\"{}\">collision not read: {}</text>", n(x), n(y), esc(why));
        }
    }
    let mut lines: Vec<(String, bool)> = Vec::new();
    lines.push((format!("actor at {}, facing {}", spot(a), spot(s.facing)), false));
    lines.push((s.floor.map(|f| format!("its floor: y {}", n(f))).unwrap_or_else(|| "its floor: none read".to_string()), false));
    lines.push((match s.warp {
        Some((at, face)) => format!("warp place: {}, looking at {}", spot(at), spot(face)),
        None => "warp place: none, see the answer's reasons".to_string(),
    }, false));
    lines.push((s.nearest.map(|p| format!("nearest place Link can stand: {}", spot(p))).unwrap_or_else(|| "nearest place Link can stand: none read".to_string()), false));
    let some: String = if pieces.len() < found { format!("collision: {found} triangles in the window, the nearest {} drawn to keep the file under 1 MB", pieces.len()) } else { format!("collision: {found} triangles in the window, all drawn") };
    lines.push((if s.not_read.is_some() { "collision: not read".to_string() } else { some }, s.not_read.is_some()));
    lines.push((match &s.mesh {
        Some(_) if mesh.len() < meshed => format!("walk mesh: {meshed} faces in the window, the nearest {} drawn", mesh.len()),
        Some(_) => format!("walk mesh: {meshed} faces in the window, all drawn"),
        None => "walk mesh: not read".to_string(),
    }, s.mesh.is_none()));
    if !level {
        lines.push((NO_FACING.to_string(), false));
    }
    lines.extend(s.notes.iter().take(4).map(|t| (t.clone(), false)));
    let base: f64 = sy + HIGH + 30.0;
    for (i, (t, warn)) in lines.iter().enumerate() {
        o += &format!("<text{} x=\"{}\" y=\"{}\">{}</text>", if *warn { " class=\"warn\"" } else { "" }, n(SIDE), n(base + 16.0 * i as f64), esc(t));
    }
    let key: f64 = TOP + WIDE + 30.0;
    let legend: [(&str, &str, &str); 9] = [
        ("f", "", "floor: a surface Link can stand on"),
        ("w", "", "wall or ceiling"),
        ("f", " m", "moves or is switched (dashed)"),
        ("f", " h", "hidden: no model, collision only (dotted)"),
        ("f", " mh", "moves and hidden (dash and dot)"),
        ("n", "", "walk mesh"),
        ("a", "", "actor and its facing"),
        ("wp", "", "warp place, and the point it looks at"),
        ("nr", "", "nearest place Link can stand"),
    ];
    for (i, (c, more, t)) in legend.iter().enumerate() {
        let y: f64 = key + 18.0 * i as f64;
        o += &format!("<line class=\"{c}{more}\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/><text x=\"{}\" y=\"{}\">{}</text>", n(MARGIN), n(y - 4.0), n(MARGIN + 40.0), n(y - 4.0), n(MARGIN + 50.0), n(y), esc(t));
    }
    o += "</svg>";
    o
}

pub fn draw(s: &Sheet) -> Drawn {
    let a: V3 = s.actor;
    let mut order: Vec<(f64, usize)> = s.pieces.iter().enumerate().filter(|(_, p)| p.tri.iter().flatten().all(|v| v.is_finite()) && meets(&p.tri, a)).map(|(i, p)| (len(sub(centre(&p.tri), a)), i)).collect();
    order.sort_by(|x, y| x.0.total_cmp(&y.0));
    let order: Vec<usize> = order.into_iter().map(|o| o.1).collect();
    let mut net: Vec<(f64, usize)> = s.mesh.iter().flatten().enumerate().filter(|(_, p)| p.iter().flatten().all(|v| v.is_finite()) && meets(p, a)).map(|(i, p)| (len(sub(centre(p), a)), i)).collect();
    net.sort_by(|x, y| x.0.total_cmp(&y.0));
    let meshed: usize = net.len();
    let net: Vec<usize> = net.into_iter().take(MESH_MOST).map(|o| o.1).collect();
    let found: usize = order.len();
    let mut k: usize = found;
    let mut m: usize = net.len();
    loop {
        let svg: String = render(s, &order[..k], &net[..m], found, meshed);
        if svg.len() <= MOST || (k == 0 && m == 0) {
            return Drawn { svg, found, drawn: k };
        }
        let r: f64 = MOST as f64 * 0.9 / svg.len() as f64;
        k = (k as f64 * r) as usize;
        m = (m as f64 * r) as usize;
    }
}

#[cfg(test)]
pub fn scratch(name: &str) -> Option<std::path::PathBuf> {
    let mut from: Vec<std::path::PathBuf> = vec![std::env::temp_dir()];
    from.extend(std::env::var_os("LOCALAPPDATA").map(|p| std::path::PathBuf::from(p).join("Temp")));
    from.push(std::path::PathBuf::from("/tmp"));
    from.extend(std::env::var_os("HOME").map(std::path::PathBuf::from));
    let base: std::path::PathBuf = from.into_iter().find(|b| b.is_dir() && b.canonicalize().is_ok_and(|c| !c.ancestors().any(|a| a.join(".git").exists())))?;
    let d: std::path::PathBuf = base.join(format!("ootrr-devtools-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf as PB;

    fn flat(y: f64, x: f64, z: f64, w: f64) -> Piece {
        Piece { tri: [[x, y, z], [x + w, y, z], [x, y, z + w]], normal: [0.0, 1.0, 0.0], flags: 0 }
    }

    fn wall(x: f64, z: f64, flags: u16) -> Piece {
        Piece { tri: [[x, 0.0, z], [x, 3.0, z], [x, 0.0, z + 2.0]], normal: [1.0, 0.0, 0.0], flags }
    }

    fn sheet(pieces: Vec<Piece>) -> Sheet {
        Sheet { title: "KF Test Chest on Map".to_string(), actor: [0.0, 0.5, 0.0], facing: [0.0, 0.0, 1.0], floor: Some(0.0), warp: Some(([0.0, 0.0, 2.0], [0.0, 0.0, 0.0])), nearest: Some([1.0, 0.0, 1.0]), pieces, mesh: Some(Vec::new()), not_read: None, notes: Vec::new() }
    }

    #[test]
    fn a_cut_is_refused_for_a_file_that_exists() {
        let Some(d) = scratch("cut-exists") else {
            return;
        };
        let ok: PB = d.join("a.svg");
        assert!(refuse(&ok).is_ok());
        fs::write(&ok, "x").unwrap();
        assert!(refuse(&ok).unwrap_err().contains("exists"));
        assert!(write(&ok, "y").is_err());
        assert_eq!(fs::read_to_string(&ok).unwrap(), "x");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_cut_is_refused_for_a_folder_that_is_missing() {
        let Some(d) = scratch("cut-folder") else {
            return;
        };
        assert!(refuse(&d.join("none").join("a.svg")).unwrap_err().contains("doesn't exist"));
        assert!(write(&d.join("none").join("a.svg"), "y").is_err() && !d.join("none").exists());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_cut_is_refused_for_a_name_that_is_no_svg() {
        let Some(d) = scratch("cut-name") else {
            return;
        };
        assert!(refuse(&d.join("a.txt")).unwrap_err().contains(".svg"));
        assert!(refuse(&d.join("a")).unwrap_err().contains(".svg"));
        assert!(refuse(&d.join("a.SVG")).is_ok());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_cut_is_refused_inside_a_git_work_tree() {
        let Some(d) = scratch("cut-tree") else {
            return;
        };
        let tree: PB = d.join("repo").join("sub");
        fs::create_dir_all(&tree).unwrap();
        assert!(refuse(&tree.join("a.svg")).is_ok());
        fs::create_dir_all(d.join("repo").join(".git")).unwrap();
        assert!(refuse(&tree.join("a.svg")).unwrap_err().contains("git work tree"));
        assert!(write(&tree.join("a.svg"), "y").is_err() && !tree.join("a.svg").exists());
        let linked: PB = d.join("linked");
        fs::create_dir_all(&linked).unwrap();
        fs::write(linked.join(".git"), "gitdir: elsewhere").unwrap();
        assert!(refuse(&linked.join("a.svg")).unwrap_err().contains("git work tree"));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_cut_is_written_once_and_never_over_a_file() {
        let Some(d) = scratch("cut-write") else {
            return;
        };
        let f: PB = d.join("one.svg");
        write(&f, "<svg/>").unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "<svg/>");
        assert!(write(&f, "<svg>2</svg>").is_err());
        assert_eq!(fs::read_to_string(&f).unwrap(), "<svg/>");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn text_is_escaped_and_what_xml_can_not_hold_is_dropped() {
        assert_eq!(esc("a<script>&\"'x"), "a&lt;script&gt;&amp;&quot;&#39;x");
        assert_eq!(esc("a\u{0}b\u{1b}c\td\u{FFFF}"), "abc d");
        assert_eq!(esc(&"x".repeat(TEXT_MOST + 50)).len(), TEXT_MOST);
        let mut s: Sheet = sheet(vec![flat(0.0, -1.0, -1.0, 2.0)]);
        s.title = "<script>alert(1)</script> & \"q\"".to_string();
        s.notes = vec!["</text><script>x</script>".to_string()];
        s.not_read = Some("<b>no</b>".to_string());
        let svg: String = draw(&s).svg;
        assert!(!svg.contains("<script") && !svg.contains("<b>"));
        assert!(svg.contains("&lt;/text&gt;&lt;script&gt;x&lt;/script&gt;") && svg.contains("collision not read: &lt;b&gt;no&lt;/b&gt;"));
        assert!(svg.contains("&lt;script&gt;alert(1)&lt;/script&gt; &amp; &quot;q&quot;"));
    }

    #[test]
    fn a_drawing_has_no_script_and_no_reference_outside_itself() {
        let svg: String = draw(&sheet(vec![flat(0.0, -2.0, -2.0, 4.0), wall(1.0, -1.0, MOVES), wall(2.0, -1.0, HIDDEN), wall(3.0, -1.0, MOVES | HIDDEN)])).svg;
        let body: String = svg.replace("xmlns=\"http://www.w3.org/2000/svg\"", "");
        for bad in ["<script", "href", "http", "onload", "onclick", "<image", "<use", "@import", "javascript"] {
            assert!(!body.to_lowercase().contains(bad), "{bad}");
        }
        for u in body.split("url(").skip(1) {
            assert!(u.starts_with('#'));
        }
        assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>"));
        for c in ["f fill", "f", "w m", "w h", "w mh"] {
            assert!(svg.contains(&format!("class=\"{c}\"")), "{c}");
        }
        assert!(svg.matches("<path class=\"n\"").count() == 0);
    }

    #[test]
    fn a_vertical_cut_gives_the_line_where_a_triangle_crosses_the_plane_and_a_coplanar_one_its_edges() {
        let t: Vec<V3> = vec![[0.0, 0.0, -1.0], [0.0, 0.0, 3.0], [2.0, 0.0, 1.0]];
        let seg: Vec<[(f64, f64); 2]> = crossing(&t, [0.0; 3], [0.0, 0.0, 1.0]);
        assert_eq!(seg.len(), 1);
        let [p, q]: [(f64, f64); 2] = seg[0];
        assert!((p.0 + 1.0).abs() < 1e-9 && (q.0 - 3.0).abs() < 1e-9 && p.1 == 0.0 && q.1 == 0.0, "{seg:?}");
        let up: Vec<V3> = vec![[-1.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 2.0, 1.0]];
        let cut: Vec<[(f64, f64); 2]> = crossing(&up, [0.0; 3], [0.0, 0.0, 1.0]);
        assert_eq!(cut.len(), 1);
        assert!((cut[0][0].0 - 1.0).abs() < 1e-9 && (cut[0][1].0 - 1.0).abs() < 1e-9);
        let own: Vec<V3> = vec![[0.0, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 0.0, 2.0]];
        assert_eq!(crossing(&own, [0.0; 3], [0.0, 0.0, 1.0]).len(), 3);
        assert!(crossing(&[[5.0, 0.0, 0.0], [5.0, 1.0, 0.0], [5.0, 0.0, 1.0]], [0.0; 3], [0.0, 0.0, 1.0]).is_empty());
    }

    #[test]
    fn the_floor_under_the_actor_is_found_by_its_height_there() {
        let t: Tri64 = [[-1.0, 0.0, -1.0], [3.0, 2.0, -1.0], [-1.0, 0.0, 3.0]];
        assert!((height_at(&t, 0.0, 0.0).unwrap() - 0.5).abs() < 1e-9);
        assert!(height_at(&t, 5.0, 5.0).is_none());
        assert!(height_at(&[[0.0; 3]; 3], 0.0, 0.0).is_none());
        let s: Sheet = sheet(vec![flat(0.0, -2.0, -2.0, 6.0), flat(2.0, -2.0, -2.0, 6.0)]);
        assert_eq!(draw(&s).svg.matches("class=\"under\"").count(), 1);
        let mut none: Sheet = sheet(vec![flat(0.0, -2.0, -2.0, 6.0)]);
        none.floor = None;
        assert_eq!(draw(&none).svg.matches("class=\"under\"").count(), 0);
    }

    #[test]
    fn only_what_is_within_eight_of_the_actor_and_between_three_below_and_four_above_is_drawn() {
        let s: Sheet = sheet(vec![flat(0.0, -1.0, -1.0, 2.0), flat(0.0, 20.0, 0.0, 2.0), flat(-3.6, -1.0, -1.0, 2.0), flat(4.6, -1.0, -1.0, 2.0), flat(0.0, 7.5, 7.5, 2.0), flat(0.0, 8.5, 0.0, 2.0)]);
        let d: Drawn = draw(&s);
        assert_eq!((d.found, d.drawn), (2, 2));
    }

    #[test]
    fn a_drawing_over_a_million_bytes_draws_the_nearest_and_says_so() {
        let mut p: Vec<Piece> = Vec::new();
        for i in 0..40_000 {
            let x: f64 = -7.0 + (i % 200) as f64 * 0.07;
            let z: f64 = -7.0 + (i / 200) as f64 * 0.07;
            p.push(flat(0.0, x + (i as f64) * 1e-5, z, 0.05));
        }
        let d: Drawn = draw(&sheet(p));
        assert_eq!(d.found, 40_000);
        assert!(d.drawn < d.found && d.drawn > 1000, "{}", d.drawn);
        assert!(d.svg.len() <= MOST, "{}", d.svg.len());
        assert!(d.svg.contains(&format!("the nearest {} drawn", d.drawn)));
        let small: Drawn = draw(&sheet(vec![flat(0.0, -1.0, -1.0, 2.0)]));
        assert!(small.svg.contains("all drawn") && !small.svg.contains("to keep the file under"));
    }

    #[test]
    fn collision_that_is_not_read_says_so_in_both_drawings_and_the_file_is_still_made() {
        let mut s: Sheet = sheet(Vec::new());
        s.not_read = Some("the collision of this map can't be read".to_string());
        s.mesh = None;
        let svg: String = draw(&s).svg;
        assert_eq!(svg.matches("collision not read: the collision of this map can&#39;t be read").count(), 2);
        assert!(svg.contains("walk mesh: not read") && svg.contains("collision: not read"));
    }

    #[test]
    fn the_warp_place_is_a_link_two_tall_and_the_actor_floor_nearest_and_scale_are_marked() {
        let svg: String = draw(&sheet(vec![flat(0.0, -2.0, -2.0, 4.0)])).svg;
        assert!(svg.contains("height=\"60\"") && svg.contains("warp (Link, 2 tall)"));
        assert!(svg.contains(">2 units<") && svg.contains(">floor<") && svg.contains(">nearest<") && svg.contains(">actor<"));
        for t in ["from above", "side cut", "walk mesh", "moves or is switched", "hidden", "wall or ceiling"] {
            assert!(svg.contains(t), "{t}");
        }
        let mut none: Sheet = sheet(Vec::new());
        none.warp = None;
        assert!(!draw(&none).svg.contains("warp (Link") && draw(&none).svg.contains("warp place: none"));
    }
}
