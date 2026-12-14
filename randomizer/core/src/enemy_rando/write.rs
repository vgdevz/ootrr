use std::collections::{BTreeMap as Tree, HashMap as Map};

use crate::byml::{Byml as By, Node as Nd};
use crate::difficulty::ambush::{self as am, vec3 as v3};
use crate::difficulty::encounters as enc;
use crate::difficulty::ground::{self, Ground as Gr};
use crate::enemy_rando::data::{self as ed, Age, Source as Src};
use crate::custom_enemies::{self as cp, anubis as anf, leevers as lv, mad_scrub as msf, moblin_spear as rl, tektites as tk};
use crate::enemy_rando::plan::{self as plan, Add as Ad, Pick as Pk};
use crate::enemy_rando::swap_why::Why as W;
use crate::difficulty::extras::{boss_rooms, files, fresh, gyaml as gy, own_body as obody, pos, raw, room, tally as tal, tied, EXT, KEYS, OWN, ROOM, SKIP_DIR, TIED};
use crate::enemy_rando::swap_ceiling::{self as sc, Wrote as Wr};
use crate::enemy_rando::swap_plando::Entry as En;
use crate::difficulty::{horde as hd, wake as wk};
use crate::error::{Error as E, Res};
use crate::placement::hash_of as hof;
use crate::qol::Have as Hv;
use crate::rng::Rng;
use crate::romfs::Romfs as Rf;
use crate::staging::{Out as Ot, BANC_DICT};
use crate::zs as zp;

pub const BANC: &str = "Banc/";
pub const BARE: &[&str] = &["Enemy_Gohma_Larva"];
pub const LEEVER: &str = lv::SMALL_CLASS;
pub const EXTRA_KEYS: &[&str] = &["Presence", "IsPhysicsStable"];
pub const MAX_BANC_ACTORS: usize = 4_600;

pub fn spawn_slots(kind: &str) -> usize {
    match crate::custom_enemies::origin(kind) {
        "Enemy_DeadHand" => 5,
        "Enemy_Peahat" | "Enemy_Peahat_AircraftCarrier" | "Enemy_Bari" | "Enemy_Leever_Big" | "Enemy_Floormaster" | "Enemy_Floormaster_Truth" => 4,
        "Enemy_Scrub_Mad" | "Enemy_Poe_Big" | "Enemy_Octorok" | "Enemy_Beamos" | "Enemy_Beamos_For_High_Place" | "Enemy_Anubis" | "Enemy_Moblin_Club" | "Enemy_Poe_Hyrule" | "Enemy_Bubble_Green" => 2,
        _ => 1,
    }
}
pub const PLACE_KEYS: &[&str] = &["BottomOfTheWell", "CustomPerceptionRange", "SpJumpOut", "ApperMinHeightLimit", "Territory"];
pub const LINK_KEYS: &[&str] = &["Links", "Rails", "Name", "Presence"];
pub const LINKED: &str = "copied from an enemy that has links to other actors, without those links";
pub const NOTE: &str = "Enemy randomizer: one plan per seed changes the kind of the enemies that can change, each only where its kind fits. The item logic asks for what kills the new kinds in every room whose door or chest waits on them. Experimental.";

pub const MOUNT_FLAT: f32 = 0.5;
pub const CEILING_DROP: f32 = 1.5;
pub const WALL_OUT: f32 = 1.5;
pub const FLOOR_BAND: f32 = 1.0;
pub const PERCH_DROP: f32 = 6.0;

type Shapes = Map<String, (Vec<(String, Nd)>, bool)>;
pub type Done = (Vec<(Ot, Vec<Wr>)>, Vec<String>, Vec<(String, Fate)>, Vec<String>);

#[derive(Clone, Debug)]
pub struct Written {
    pub outs: Vec<Ot>,
    pub leevers: bool,
    pub linked: Vec<String>,
    pub fates: Vec<(String, Fate)>,
    pub points: Vec<String>,
}

pub struct Scan {
    pub seen: Map<u64, u32>,
    pub every: Vec<Nd>,
}

pub fn pack(g: &str) -> String {
    format!("Pack/Actor/{g}.pack.zs")
}

pub fn origin(g: &str) -> String {
    let base: Option<&str> = ed::data().ok().and_then(|d| d.kind(g)).filter(|k| k.source == Src::Custom).and_then(|k| k.base.as_deref());
    base.unwrap_or_else(|| cp::origin(g)).to_string()
}

pub fn params(a: &Nd) -> Option<Vec<(String, Nd)>> {
    match a.get("Dynamic") {
        None => Some(Vec::new()),
        Some(Nd::Map(d)) => Some(d.iter().filter(|e| !hd::DROP_KEYS.iter().any(|x| e.0.contains(x)) && !PLACE_KEYS.iter().any(|x| e.0.contains(x))).cloned().collect()),
        Some(_) => None,
    }
}

pub fn extra_keys(a: &Nd) -> usize {
    match a {
        Nd::Map(m) => m.iter().filter(|e| !hd::TEMPLATE_KEYS.contains(&e.0.as_str())).count(),
        _ => usize::MAX,
    }
}

pub fn shape(a: &Nd) -> Option<Vec<(String, Nd)>> {
    let Nd::Map(m) = a else {
        return None;
    };
    if !m.iter().all(|e| hd::TEMPLATE_KEYS.contains(&e.0.as_str())) {
        return None;
    }
    match a.get("Dynamic") {
        None => Some(Vec::new()),
        Some(Nd::Map(d)) => Some(d.iter().filter(|e| !hd::DROP_KEYS.iter().any(|x| e.0.contains(x))).cloned().collect()),
        Some(_) => None,
    }
}

pub fn free(a: &Nd, seen: &Map<u64, u32>) -> bool {
    let (Nd::Map(m), Some(h)) = (a, hof(a)) else {
        return false;
    };
    m.iter().all(|e| KEYS.contains(&e.0.as_str()) || EXTRA_KEYS.contains(&e.0.as_str())) && obody(a, h) && !tied(a) && seen.get(&h) == Some(&OWN) && pos(a).is_some()
}

pub fn loose(s: Vec<(String, Nd)>) -> Vec<(String, Nd)> {
    s.into_iter().filter(|e| !PLACE_KEYS.iter().any(|x| e.0.contains(x))).collect()
}

pub fn donor_for<'a>(every: &'a [Nd], seen: &Map<u64, u32>, g: &str) -> Option<(Vec<(String, Nd)>, Option<&'a Nd>)> {
    if let Some(s) = cp::shape(g) {
        return Some((s, None));
    }
    if BARE.contains(&g) {
        return Some((Vec::new(), None));
    }
    let o: String = origin(g);
    let mut first: Option<((u8, usize), &Nd, Vec<(String, Nd)>)> = None;
    for a in every.iter().filter(|a| gy(a) == o) {
        let Some(s) = shape(a) else {
            continue;
        };
        let rank: (u8, usize) = (if free(a, seen) { 0 } else { 1 }, s.len());
        if first.as_ref().is_none_or(|b| rank < b.0) {
            first = Some((rank, a, s));
        }
    }
    if let Some((_, a, s)) = first {
        return Some((loose(s), Some(a)));
    }
    let mut best: Option<((u8, usize, usize), &Nd, Vec<(String, Nd)>)> = None;
    for a in every.iter().filter(|a| gy(a) == o) {
        let Some(s) = params(a) else {
            continue;
        };
        let rank: (u8, usize, usize) = (if free(a, seen) { 0 } else { 1 }, extra_keys(a), s.len());
        if best.as_ref().is_none_or(|b| rank < b.0) {
            best = Some((rank, a, s));
        }
    }
    best.map(|b| (b.2, Some(b.1)))
}

pub fn shape_for(every: &[Nd], seen: &Map<u64, u32>, g: &str) -> Option<Vec<(String, Nd)>> {
    donor_for(every, seen, g).map(|x| x.0)
}

pub fn linked(a: &Nd) -> bool {
    LINK_KEYS.iter().any(|k| match a.get(k) {
        None => false,
        Some(Nd::Arr(v)) => !v.is_empty(),
        Some(_) => true,
    })
}

pub fn carry(a: &Nd, n: &mut Nd) {
    let kept: Vec<(String, Nd)> = match a.get("Dynamic") {
        Some(Nd::Map(old)) => old.iter().filter(|e| TIED.iter().any(|t| e.0.contains(t))).cloned().collect(),
        _ => Vec::new(),
    };
    if kept.is_empty() {
        return;
    }
    let mut d: Vec<(String, Nd)> = match n.get("Dynamic") {
        Some(Nd::Map(d)) => d.iter().filter(|e| !kept.iter().any(|k| k.0 == e.0)).cloned().collect(),
        _ => Vec::new(),
    };
    d.extend(kept);
    d.sort_by(|x, y| x.0.cmp(&y.0));
    n.set("Dynamic", Nd::Map(d));
}

pub fn woken(a: &mut Nd) {
    let mut d: Vec<(String, Nd)> = match a.get("Dynamic") {
        Some(Nd::Map(d)) => d.iter().filter(|e| e.0 != wk::KEY).cloned().collect(),
        _ => Vec::new(),
    };
    d.push((wk::KEY.to_string(), Nd::Bool(true)));
    d.sort_by(|x, y| x.0.cmp(&y.0));
    a.set("Dynamic", Nd::Map(d));
}

pub fn swapped(a: &Nd, g: &str, shape: &[(String, Nd)]) -> Nd {
    let mut n: Nd = a.clone();
    n.set("Gyaml", Nd::Str(g.to_string()));
    let mut d: Vec<(String, Nd)> = shape.iter().filter(|e| e.0 != ROOM).cloned().collect();
    if let Some(r) = room(a) {
        d.push((ROOM.to_string(), Nd::I32(r)));
        d.sort_by(|x, y| x.0.cmp(&y.0));
    }
    if d.is_empty() {
        n.remove("Dynamic");
    } else {
        n.set("Dynamic", Nd::Map(d));
    }
    n
}

pub fn raise(a: &Nd, n: &mut Nd, g: &str) {
    let (Some(h), Some(p)) = (hof(a), pos(n)) else {
        return;
    };
    let Some(y) = ed::data().ok().and_then(|d| d.ground_y(g, h, f64::from(p[1]))) else {
        return;
    };
    n.set("Translate", Nd::Arr(vec![Nd::F32(p[0]), Nd::F32(y as f32), Nd::F32(p[2])]));
}

pub fn generic(a: &Nd, g: &str, shape: &[(String, Nd)]) -> Nd {
    let mut n: Nd = swapped(a, g, shape);
    carry(a, &mut n);
    raise(a, &mut n, g);
    if g == hd::wake_kind() {
        woken(&mut n);
    }
    n
}

fn gap(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[2] - b[2]).hypot(a[1] - b[1])
}

pub fn room_near(van: &[Nd], h: Option<u64>, p: [f32; 3]) -> Option<i32> {
    van.iter().filter(|x| hof(x) != h).filter_map(|x| Some((room(x)?, gap(pos(x)?, p)))).min_by(|x, y| x.1.total_cmp(&y.1)).map(|x| x.0)
}

pub fn moved(n: &mut Nd, e: &En) {
    if let Some(p) = e.at {
        n.set("Translate", Nd::Arr(p.iter().map(|v| Nd::F32(*v)).collect()));
    }
    if let Some(r) = e.radians() {
        n.set("Rotate", Nd::Arr(vec![Nd::F32(0.0), Nd::F32(r), Nd::F32(0.0)]));
    }
}

fn donor_file(f: &str) -> bool {
    f.ends_with(EXT) && f.starts_with(BANC) && !f.starts_with(SKIP_DIR) && hd::map_of(f).is_some_and(|m| !hd::SKIP_PREFIX.iter().any(|p| m.starts_with(p)))
}

pub fn scan(rf: &mut Rf, have: Hv, kinds: &[&str]) -> Res<Scan> {
    let want: Vec<String> = kinds.iter().map(|g| origin(g)).collect();
    let mut seen: Map<u64, u32> = Map::new();
    let mut every: Vec<Nd> = Vec::new();
    for f in files(rf)? {
        let y: By = By::parse(&raw(rf, have, &f)?.0)?;
        tal(&y.root, &mut seen);
        if !donor_file(&f) {
            continue;
        }
        let v: By = if have(&f).is_some() { rf.read_byml(&f)? } else { y };
        every.extend(v.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]).iter().filter(|a| want.iter().any(|w| w == gy(a))).cloned());
    }
    Ok(Scan { seen, every })
}

fn shapes(rf: &Rf, s: &Scan, picks: &[Pk]) -> Res<Shapes> {
    let mut m: Shapes = Map::new();
    for p in picks {
        if m.contains_key(&p.to) {
            continue;
        }
        let o: String = origin(&p.to);
        if !rf.has(&pack(&o))? {
            return Err(E::Msg(format!("enemy write: {}: {} cannot be placed, the game files have no {}", p.id, p.to, pack(&o))));
        }
        let (sh, d): (Vec<(String, Nd)>, Option<&Nd>) = donor_for(&s.every, &s.seen, &p.to).ok_or_else(|| E::Msg(format!("enemy write: {}: {} cannot be placed, no placement of {o} in the game files has parameters to copy", p.id, p.to)))?;
        m.insert(p.to.clone(), (sh, d.is_some_and(linked)));
    }
    Ok(m)
}

fn in_file(id: &str, f: &str) -> bool {
    match id.split_once('/') {
        None => true,
        Some((_, stem)) => f.rsplit('/').next().and_then(|n| n.strip_suffix(EXT)) == Some(stem),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mount {
    Wall(f32),
    Ceiling(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    Kept,
    Upright,
    Pushed,
    Opened,
    Stayed,
}

pub fn up_of(r: [f32; 3]) -> [f32; 3] {
    let (sx, cx): (f32, f32) = r[0].sin_cos();
    let (sy, cy): (f32, f32) = r[1].sin_cos();
    let (sz, cz): (f32, f32) = r[2].sin_cos();
    [sx * sy * cz - cx * sz, sx * sy * sz + cx * cz, sx * cy]
}

pub fn mount_of(a: &Nd) -> Option<Mount> {
    let r: [f32; 3] = v3(a, "Rotate")?;
    let u: [f32; 3] = up_of(r);
    let (sx, cx): (f32, f32) = r[0].sin_cos();
    let (sy, cy): (f32, f32) = r[1].sin_cos();
    let (sz, cz): (f32, f32) = r[2].sin_cos();
    if u[1] < -MOUNT_FLAT {
        Some(Mount::Ceiling((cx * sy * cz + sx * sz).atan2(cx * cy)))
    } else if u[1] > MOUNT_FLAT {
        None
    } else {
        Some(Mount::Wall(u[0].atan2(u[2])))
    }
}

pub fn clings(k: &ed::Kind) -> bool {
    !k.anchors.contains(&ed::Anchor::Floor) && k.anchors.iter().any(|x| matches!(x, ed::Anchor::Wall | ed::Anchor::Ceiling))
}

pub fn tilted(s: &Scan, to: &str) -> bool {
    let o: String = origin(to);
    s.every.iter().any(|a| gy(a) == o && mount_of(a).is_some())
}

fn set_rot(n: &mut Nd, r: [f32; 3]) {
    n.set("Rotate", Nd::Arr(r.iter().map(|v| Nd::F32(*v)).collect()));
}

fn set_pos(n: &mut Nd, p: [f32; 3]) {
    n.set("Translate", Nd::Arr(p.iter().map(|v| Nd::F32(*v)).collect()));
}

pub fn mounted(a: &Nd, n: &mut Nd, from: &ed::Kind, to: &ed::Kind, tilts: bool, spot: Option<&ed::Spot>, g: Option<&Gr>) -> Fate {
    let (Some(at), Some(q)) = (pos(a), pos(n)) else {
        return Fate::Kept;
    };
    let held: Option<Mount> = if from.anchors.contains(&ed::Anchor::Floor) { None } else { mount_of(a) };
    let cling: bool = clings(to);
    let wants: Option<ed::Open> = spot.and_then(|s| s.nearest_open).filter(|o| o.distance <= ed::REGION + ed::SLACK && to.anchors.contains(&o.anchor));
    let lift: f32 = to.ground_lift.unwrap_or(0.0) as f32;
    let from_there: bool = from.anchors.iter().any(|x| to.anchors.contains(x));
    match held {
        Some(m) if !cling && !tilts => match m {
            Mount::Wall(yaw) => {
                set_rot(n, [0.0, yaw, 0.0]);
                let (x, z): (f32, f32) = (at[0] + yaw.sin() * WALL_OUT, at[2] + yaw.cos() * WALL_OUT);
                let Some((fy, _)) = g.and_then(|g| g.floor_near(x, at[1], z, FLOOR_BAND, PERCH_DROP)) else {
                    return Fate::Upright;
                };
                let y: f32 = if to.anchors.contains(&ed::Anchor::Floor) { fy + lift } else { q[1] };
                set_pos(n, [x, y, z]);
                Fate::Pushed
            }
            Mount::Ceiling(yaw) => {
                set_rot(n, [0.0, yaw, 0.0]);
                set_pos(n, [q[0], at[1] - lift.max(CEILING_DROP), q[2]]);
                Fate::Upright
            }
        },
        Some(m) if cling && !tilts => {
            let same: bool = to.anchors.contains(&match m {
                Mount::Wall(_) => ed::Anchor::Wall,
                Mount::Ceiling(_) => ed::Anchor::Ceiling,
            });
            if same {
                return Fate::Kept;
            }
            open(a, n, at, wants)
        }
        None if cling && !from_there => open(a, n, at, wants),
        _ => Fate::Kept,
    }
}

fn open(a: &Nd, n: &mut Nd, at: [f32; 3], wants: Option<ed::Open>) -> Fate {
    let Some(o) = wants else {
        return Fate::Stayed;
    };
    let p: [f32; 3] = [o.pos[0] as f32, o.pos[1] as f32, o.pos[2] as f32];
    set_pos(n, p);
    if o.anchor == ed::Anchor::Wall {
        let (dx, dz): (f32, f32) = (at[0] - p[0], at[2] - p[2]);
        let yaw: f32 = if dx.hypot(dz) < 1e-3 { v3(a, "Rotate").map_or(0.0, |r| r[1]) } else { dx.atan2(dz) };
        set_rot(n, [std::f32::consts::FRAC_PI_2, yaw, 0.0]);
    }
    Fate::Opened
}

fn built(a: &Nd, p: &Pk, sh: &Shapes, tilts: &Map<String, bool>, g: Option<&Gr>) -> Res<(Nd, Fate)> {
    let was: &str = tk::plain(gy(a));
    if was != p.from {
        return Err(E::Msg(format!("enemy write: {}: the map file has {was} here and the plan says {}", p.id, p.from)));
    }
    let (s, _): &(Vec<(String, Nd)>, bool) = sh.get(&p.to).ok_or_else(|| E::Msg(format!("enemy write: {}: no parameters for {}", p.id, p.to)))?;
    let d: &ed::Data = ed::data()?;
    let (from, to): (&ed::Kind, &ed::Kind) = (kind(d, &p.id, &p.from)?, kind(d, &p.id, &p.to)?);
    if p.from == p.to {
        return Ok((a.clone(), Fate::Kept));
    }
    let mut n: Nd = generic(a, &p.to, s);
    let fate: Fate = mounted(a, &mut n, from, to, tilts.get(&p.to).copied().unwrap_or(false), d.placement(&p.id).and_then(|x| x.spot.as_ref()), g);
    Ok((n, fate))
}

fn kind<'a>(d: &'a ed::Data, id: &str, g: &str) -> Res<&'a ed::Kind> {
    d.kind(g).ok_or_else(|| E::Msg(format!("enemy write: {id}: the enemy data has no kind {g}")))
}

fn reorients(a: &Nd, p: &Pk, tilts: &Map<String, bool>) -> Res<bool> {
    let d: &ed::Data = ed::data()?;
    let (from, to): (&ed::Kind, &ed::Kind) = (kind(d, &p.id, &p.from)?, kind(d, &p.id, &p.to)?);
    Ok(!from.anchors.contains(&ed::Anchor::Floor) && mount_of(a).is_some() && !clings(to) && !tilts.get(&p.to).copied().unwrap_or(false))
}

pub fn forced_for<'a>(forced: &'a [En], p: &Pk) -> Option<&'a En> {
    let pl: &ed::Placement = ed::data().ok()?.placement(&p.id)?;
    forced.iter().find(|e| e.hash == p.hash && plan::names(e, pl))
}

fn point_notes(a: &Nd, p: &Pk, e: &En, to: &ed::Kind, van: &[Nd], g: Option<&Gr>) -> Vec<String> {
    let Some(at) = e.at else {
        return Vec::new();
    };
    let head: String = format!("Enemy plando: {} {:016x} ({} -> {})", e.map(), e.hash, p.from, p.to);
    let mut ws: Vec<W> = Vec::new();
    if let Some(r) = room(a)
        && room_near(van, hof(a), at) != Some(r)
    {
        ws.push(W::PointRoom);
    }
    if to.anchors.contains(&ed::Anchor::Floor) {
        match g {
            None => ws.push(W::PointUnchecked),
            Some(g) => {
                if g.floor_near(at[0], at[1], at[2], FLOOR_BAND, FLOOR_BAND).is_none() {
                    ws.push(W::NoFloor);
                }
            }
        }
    }
    ws.into_iter().map(|w| format!("{head} is forced past {}: {}", w.key(), w.text())).collect()
}

pub fn staged_with(rf: &mut Rf, have: Hv, picks: &[Pk], forced: &[En]) -> Res<Done> {
    if let Some(e) = forced.iter().find(|e| e.moves() && !picks.iter().any(|p| forced_for(std::slice::from_ref(*e), p).is_some())) {
        return Err(E::Msg(format!("enemy write: the forced entry {e} has a point or a facing but no pick: its kind is the kind already there, so nothing would be written")));
    }
    if picks.is_empty() {
        return Ok((Vec::new(), Vec::new(), Vec::new(), Vec::new()));
    }
    let mut ids: Vec<&str> = picks.iter().map(|p| p.id.as_str()).collect();
    ids.sort();
    if let Some(w) = ids.windows(2).find(|w| w[0] == w[1]) {
        return Err(E::Msg(format!("enemy write: two picks for the placement {}", w[0])));
    }
    if let Some(p) = picks.iter().find(|p| p.hash == 0) {
        return Err(E::Msg(format!("enemy write: {}: the placement has no hash", p.id)));
    }
    let kinds: Vec<&str> = picks.iter().map(|p| p.to.as_str()).collect();
    let s: Scan = scan(rf, have, &kinds)?;
    let sh: Shapes = shapes(rf, &s, picks)?;
    let mut by: Tree<&str, Vec<&Pk>> = Tree::new();
    for p in picks {
        by.entry(p.map.as_str()).or_default().push(p);
    }
    let list: Vec<String> = files(rf)?;
    let mut all: Vec<(Ot, Vec<Wr>)> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let mut fates: Vec<(String, Fate)> = Vec::new();
    let mut grounds: Map<String, Option<Gr>> = Map::new();
    let mut vans: Map<String, Vec<Nd>> = Map::new();
    let mut points: Vec<String> = Vec::new();
    let tilts: Map<String, bool> = picks.iter().map(|p| (p.to.clone(), tilted(&s, &p.to))).collect();
    let mut seen: Map<u64, u32> = s.seen;
    for (map, ps) in by {
        let dir: String = format!("{BANC}{map}/");
        let mut fs: Vec<&String> = list.iter().filter(|f| f.starts_with(&dir) && f.ends_with(EXT)).collect();
        if fs.is_empty() {
            return Err(E::Msg(format!("enemy write: the game files have no map files under {dir}")));
        }
        let mut done: Vec<&str> = Vec::new();
        let all_fs: Vec<&String> = fs.clone();
        fs.sort_by_key(|f| f.ends_with(&format!("_Static{EXT}")));
        let mut rails: Map<String, Vec<Nd>> = Map::new();
        for f in fs {
            let (b, id): (Vec<u8>, Option<u32>) = raw(rf, have, f)?;
            let mut y: By = By::parse(&b)?;
            let Some(acts) = y.root.get_mut("Actors").and_then(|l| l.as_arr_mut()) else {
                continue;
            };
            let mut sw: Vec<Wr> = Vec::new();
            let mut stayed: bool = false;
            for a in acts.iter_mut() {
                let Some(h) = hof(a) else {
                    continue;
                };
                let Some(p) = ps.iter().find(|p| p.hash == h && in_file(&p.id, f)) else {
                    continue;
                };
                let stem: Option<String> = hd::map_of(f);
                let to: Option<&En> = forced_for(forced, p);
                let pointed: bool = to.is_some_and(|e| e.at.is_some());
                let walks: bool = p.from != p.to && rl::walks(kind(ed::data()?, &p.id, &p.to)?);
                if let Some(st) = &stem {
                    if !grounds.contains_key(st) && (pointed || walks || reorients(a, p, &tilts)?) {
                        grounds.insert(st.clone(), ground::load(rf, st)?);
                    }
                }
                let g: Option<&Gr> = stem.as_ref().and_then(|st| grounds.get(st)).and_then(|g| g.as_ref());
                let (mut n, fate): (Nd, Fate) = built(a, p, &sh, &tilts, g)?;
                if let Some(e) = to {
                    moved(&mut n, e);
                    if pointed {
                        let st: &str = stem.as_deref().unwrap_or(map);
                        if !vans.contains_key(st) {
                            vans.insert(st.to_string(), vanilla_of(rf, &all_fs, st)?);
                        }
                        let k: &ed::Kind = kind(ed::data()?, &p.id, &p.to)?;
                        points.extend(point_notes(a, p, e, k, vans.get(st).map_or(&[], |v| v.as_slice()), g));
                    }
                }
                if walks {
                    let l: rl::Lane = g.and_then(|g| rl::lane_of(g, &n)).ok_or_else(|| E::Msg(format!("enemy write: {}: no floor for a {} m rail of the {} near {:?}", p.id, rl::MIN, p.to, pos(&n))))?;
                    let mut rng: Rng = Rng::from_text(&format!("{}|{}", rl::SALT, p.id));
                    let (rh, rail): (u64, Nd) = rl::build(&l, &mut seen, &mut rng);
                    rl::attach(&mut n, rh, l.yaw);
                    let into: String = rl::static_of(f, EXT);
                    if !list.contains(&into) {
                        return Err(E::Msg(format!("enemy write: {}: the game files have no {into} to hold the rail", p.id)));
                    }
                    if into != *f {
                        notes.push(format!("Enemy randomizer: {map} {:016x}: {}: its rail and the enemy are kept in separate map files", p.hash, p.to));
                    }
                    rails.entry(into).or_default().push(rail);
                }
                *a = n;
                fates.push((p.id.clone(), fate));
                done.push(p.id.as_str());
                if p.from == p.to {
                    stayed = true;
                    continue;
                }
                sw.push(Wr { file: f.to_string(), pick: (*p).clone() });
                if !walks && sh.get(&p.to).is_some_and(|x| x.1) {
                    notes.push(format!("Enemy randomizer: {map} {:016x}: {} -> {}: {LINKED}", p.hash, p.from, p.to));
                }
            }
            let railed: bool = match rails.remove(f.as_str()) {
                Some(v) => {
                    rl::add(&mut y.root, v);
                    true
                }
                None => false,
            };
            if !sw.is_empty() || stayed || railed {
                let new: Vec<u8> = y.write()?;
                all.push((Ot { path: f.to_string(), old: b.len(), new: new.len(), z: zp::compress_raw(&new, Some(id.unwrap_or(BANC_DICT)))? }, sw));
            }
        }
        if let Some(f) = rails.keys().next() {
            return Err(E::Msg(format!("enemy write: a rail for {f} was never written")));
        }
        if let Some(p) = ps.iter().find(|p| done.iter().filter(|d| **d == p.id.as_str()).count() != 1) {
            return Err(E::Msg(format!("enemy write: {}: the placement is not in the staged map files of {map} once", p.id)));
        }
    }
    Ok((all, notes, fates, points))
}

fn vanilla_of(rf: &mut Rf, fs: &[&String], stem: &str) -> Res<Vec<Nd>> {
    let mut v: Vec<Nd> = Vec::new();
    for f in fs.iter().filter(|f| hd::map_of(f).as_deref() == Some(stem)) {
        v.extend(rf.read_byml(f)?.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]).iter().cloned());
    }
    Ok(v)
}

pub fn write(rf: &mut Rf, have: Hv, picks: &[Pk]) -> Res<Written> {
    write_forced(rf, have, picks, &[])
}

pub fn write_forced(rf: &mut Rf, have: Hv, picks: &[Pk], forced: &[En]) -> Res<Written> {
    let (mut all, linked, fates, points): Done = staged_with(rf, have, picks, forced)?;
    msf::attach(rf, picks, &mut all)?;
    let mut outs: Vec<Ot> = sc::fix(rf, have, all)?;
    let woke: bool = picks.iter().any(|p| p.to == hd::wake_kind());
    if woke && !outs.iter().any(|o| o.path == wk::PACK) && !wk::done(rf, have)? {
        outs.extend(wk::stage(rf, have)?);
    }
    anf::attach_banc_forced(rf, picks, forced, &mut outs)?;
    Ok(Written { outs, leevers: picks.iter().any(|p| lv::is_custom(&p.to)), linked, fates, points })
}

fn age_ok(age: Age, file: &str) -> bool {
    let stem: String = hd::map_of(file).unwrap_or_default();
    match age {
        Age::Child => stem.ends_with("_Child"),
        Age::Adult => stem.ends_with("_Adult") || stem.ends_with("_Adult_Alternative"),
        Age::Both => true,
    }
}

fn presence(flag: &str) -> Nd {
    Nd::Map(vec![
        ("FlagName".to_string(), Nd::Str(flag.to_string())),
        ("IsCheckLazy".to_string(), Nd::Bool(false)),
        ("IsNegation".to_string(), Nd::Bool(false)),
    ])
}

pub fn write_extras(rf: &mut Rf, have: Hv, adds: &[Ad]) -> Res<Vec<Ot>> {
    if adds.is_empty() {
        return Ok(Vec::new());
    }
    let mut outs: Vec<Ot> = Vec::new();
    let has_ambush: bool = adds.iter().any(|a| a.behavior.as_deref() == Some("zora_ambush"));
    if has_ambush {
        outs.extend(am::stage(rf, have)?);
    }
    let live: Vec<&Ad> = adds.iter().filter(|a| a.behavior.as_deref() != Some("zora_ambush")).collect();
    if live.is_empty() {
        return Ok(outs);
    }
    let kinds: Vec<&str> = live.iter().map(|a| a.kind.as_str()).collect();
    let s: Scan = scan(rf, have, &kinds)?;
    let mut sh: Map<String, Vec<(String, Nd)>> = Map::new();
    for a in &live {
        if sh.contains_key(&a.kind) {
            continue;
        }
        if let Some(d) = shape_for(&s.every, &s.seen, &a.kind) {
            sh.insert(a.kind.clone(), d);
        }
    }
    let mut seen: Map<u64, u32> = s.seen;
    let mut by: Tree<&str, Vec<&Ad>> = Tree::new();
    for a in &live {
        by.entry(a.map.as_str()).or_default().push(a);
    }
    let all_files: Vec<String> = files(rf)?;
    let mut rng: Rng = Rng::from_text("enemy-write-extras");
    let mut grounds: Map<String, Option<Gr>> = Map::new();
    for (map, xs) in by {
        let dir: String = format!("{BANC}{map}/");
        let statics: Vec<&String> = all_files.iter().filter(|f| f.starts_with(&dir) && f.ends_with(&format!("_Static{EXT}"))).collect();
        for f in statics {
            let stem: String = hd::map_of(f).unwrap_or_else(|| map.to_string());
            if !hd::wanted(&stem) || !xs.iter().any(|a| age_ok(a.age, f)) {
                continue;
            }
            let cur_have = |p: &str| -> Option<Vec<u8>> { outs.iter().find(|x| x.path == p).map(|x| x.z.clone()).or_else(|| have(p)) };
            let (b, id): (Vec<u8>, Option<u32>) = raw(rf, &cur_have, f)?;
            let mut y: By = By::parse(&b)?;
            let banned: Vec<Option<i32>> = boss_rooms(&y);
            let here: Vec<&Ad> = xs.iter().copied().filter(|a| age_ok(a.age, f) && !banned.contains(&a.room.map(|r| r as i32))).collect();
            if here.is_empty() {
                continue;
            }
            let mut added_rails: Vec<Nd> = Vec::new();
            let mut slots: usize = y.root.get("Actors").and_then(|l| l.as_arr()).map_or(0, |a| a.len());
            for a in here {
                let beh: Option<&str> = a.behavior.as_deref();
                let cost: usize = spawn_slots(&a.kind) + usize::from(beh == Some("mad_scrub_leaf") && a.kind != msf::KIND);
                if slots.saturating_add(cost) > MAX_BANC_ACTORS {
                    continue;
                }
                slots += cost;
                let at: [f32; 3] = [a.pos[0] as f32, a.pos[1] as f32, a.pos[2] as f32];
                let yaw: f32 = a.rot_y as f32;
                if beh == Some("dead_hand_hands") {
                    let seed: String = format!("{} {stem} {}", enc::SEED, a.id);
                    let (body, hands): (Nd, Vec<Nd>) = enc::dead_hand_nodes(at, yaw, &[&b], &seed);
                    let mut group: Vec<u64> = hands.iter().filter_map(hof).collect();
                    group.extend(hof(&body));
                    group.sort();
                    let acts: &mut Vec<Nd> = am::list(&mut y, "Actors")?;
                    acts.push(body);
                    acts.extend(hands);
                    for g in enc::GROUPS {
                        am::list(&mut y, g)?.push(Nd::Arr(group.iter().map(|h| Nd::U64(*h)).collect()));
                    }
                    continue;
                }
                let h: u64 = fresh(&mut seen, &mut rng);
                let mut n: Nd = am::actor(&a.kind, h, at, am::euler(0.0, yaw));
                let mut dyn_m: Vec<(String, Nd)> = sh.get(&a.kind).cloned().unwrap_or_default().into_iter().filter(|e| e.0 != ROOM).collect();
                if let Some(rm) = a.room {
                    dyn_m.push((ROOM.to_string(), Nd::I32(rm as i32)));
                }
                if a.kind == hd::wake_kind() && !dyn_m.iter().any(|e| e.0 == wk::KEY) {
                    dyn_m.push((wk::KEY.to_string(), Nd::Bool(true)));
                }
                if !dyn_m.is_empty() {
                    dyn_m.sort_by(|x, y| x.0.cmp(&y.0));
                    n.set("Dynamic", Nd::Map(dyn_m));
                }
                if let Some(sc) = a.scale {
                    n.set("Scale", am::floats([sc as f32; 3]));
                }
                if beh == Some("temple_beamos") {
                    n.set("Presence", presence(enc::FIRST_ADULT));
                }
                if beh == Some("lake_octorok") && stem == enc::ADULT {
                    n.set("Presence", presence(enc::LAKE_FULL));
                }
                if a.kind == rl::KIND {
                    if !grounds.contains_key(&stem) {
                        grounds.insert(stem.clone(), ground::load(rf, &stem)?);
                    }
                    if let Some(l) = grounds.get(&stem).and_then(|g| g.as_ref()).and_then(|g| rl::lane(g, at, yaw)) {
                        let (rh, rn): (u64, Nd) = rl::build(&l, &mut seen, &mut rng);
                        rl::attach(&mut n, rh, l.yaw);
                        added_rails.push(rn);
                    }
                }
                am::list(&mut y, "Actors")?.push(n);
                if beh == Some("mad_scrub_leaf") || a.kind == msf::KIND {
                    let lh: u64 = fresh(&mut seen, &mut rng);
                    let sc: Option<[f32; 3]> = a.scale.map(|v| [v as f32; 3]);
                    am::list(&mut y, "Actors")?.push(msf::leaf_node(h, lh, at, am::euler(0.0, yaw), sc));
                }
            }
            if !added_rails.is_empty() {
                rl::add(&mut y.root, added_rails);
            }
            let new: Vec<u8> = y.write()?;
            let out: Ot = Ot { path: f.to_string(), old: b.len(), new: new.len(), z: zp::compress_raw(&new, Some(id.unwrap_or(BANC_DICT)))? };
            if let Some(slot) = outs.iter_mut().find(|x| x.path == out.path) {
                *slot = out;
            } else {
                outs.push(out);
            }
        }
    }
    let woke: bool = live.iter().any(|a| a.kind == hd::wake_kind());
    if woke && !outs.iter().any(|o| o.path == wk::PACK) && !wk::done(rf, have)? {
        outs.extend(wk::stage(rf, have)?);
    }
    anf::attach_banc_extras(rf, &live, &mut outs)?;
    Ok(outs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemy_rando::plan as plan;
    use crate::enemy_rando::swap_mix::Mix;
    use crate::enemy_rando::swap_plando::parse as pe;

    fn game() -> Option<Rf> {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            eprintln!("OOTRR_ROMFS is not set: this game-file test is skipped");
            return None;
        };
        Some(Rf::open(std::path::Path::new(&root)).unwrap())
    }

    fn none(_: &str) -> Option<Vec<u8>> {
        None
    }

    fn rot(a: &Nd) -> Option<Vec<f32>> {
        a.get("Rotate").and_then(|r| r.as_arr()).map(|r| r.iter().filter_map(|x| if let Nd::F32(f) = x { Some(*f) } else { None }).collect())
    }

    fn vanilla(rf: &mut Rf, p: &Pk) -> Nd {
        for f in files(rf).unwrap().iter().filter(|f| f.starts_with(&format!("{BANC}{}/", p.map)) && f.ends_with(EXT) && in_file(&p.id, f)) {
            let y: By = rf.read_byml(f).unwrap();
            if let Some(a) = y.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]).iter().find(|a| hof(a) == Some(p.hash)) {
                return a.clone();
            }
        }
        panic!("{} is not in the game files", p.id);
    }

    fn found(rf: &mut Rf, outs: &[Ot], p: &Pk) -> Vec<Nd> {
        let mut v: Vec<Nd> = Vec::new();
        for o in outs.iter().filter(|o| o.path.ends_with(EXT) && o.path.starts_with(&format!("{BANC}{}/", p.map)) && in_file(&p.id, &o.path)) {
            let y: By = By::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            v.extend(y.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]).iter().filter(|a| hof(a) == Some(p.hash)).cloned());
        }
        v
    }

    fn pick_of(id: &str, to: &str) -> Pk {
        let p: &ed::Placement = ed::data().unwrap().placement(id).unwrap();
        Pk { id: p.id.clone(), map: p.map.clone(), hash: p.hash.unwrap(), from: p.kind.clone(), to: to.to_string() }
    }

    #[test]
    fn every_placeable_kind_has_a_writable_donor_in_the_game_files() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let kinds: Vec<&str> = d.placeable().iter().map(|k| k.id.as_str()).collect();
        let s: Scan = scan(&mut rf, &none, &kinds).unwrap();
        let mut rows: Vec<String> = vec!["| Kind | Origin | Donors | Linked donor | Shape keys |".to_string(), "|---|---|---|---|---|".to_string()];
        let mut bad: Vec<String> = Vec::new();
        for g in &kinds {
            let o: String = origin(g);
            let n: usize = s.every.iter().filter(|a| gy(a) == o).count();
            let has: bool = rf.has(&pack(&o)).unwrap();
            let got: Option<(Vec<(String, Nd)>, Option<&Nd>)> = donor_for(&s.every, &s.seen, g);
            if !has || got.is_none() {
                bad.push(format!("{g}: pack {has}, donor {}", got.is_some()));
            }
            let (keys, ln): (Vec<String>, bool) = got.map(|x| (x.0.into_iter().map(|e| e.0).collect(), x.1.is_some_and(linked))).unwrap_or_default();
            rows.push(format!("| {g} | {o} | {n} | {ln} | {} |", keys.join(" ")));
        }
        println!("{} placeable kinds, {} without a pack or a donor\n{}", kinds.len(), bad.len(), rows.join("\n"));
        assert!(bad.is_empty(), "{bad:?}");
        assert!(!kinds.is_empty());
        let sh: Shapes = shapes(&rf, &s, &kinds.iter().map(|g| Pk { id: "x".to_string(), map: "M".to_string(), hash: 1, from: "Enemy_Keese".to_string(), to: g.to_string() }).collect::<Vec<Pk>>()).unwrap();
        assert_eq!(sh.len(), kinds.len());
    }

    #[test]
    fn a_pick_with_no_pack_or_no_donor_fails_the_build_and_is_never_skipped() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let p: &ed::Placement = d.placements.iter().find(|p| p.scope == ed::Scope::Enemy && p.source == Src::Vanilla && p.kind == "Enemy_Keese").unwrap();
        let mut pick: Pk = pick_of(&p.id, "Enemy_Stalfos");
        pick.to = "Enemy_Not_A_Kind".to_string();
        let e: String = format!("{}", write(&mut rf, &none, std::slice::from_ref(&pick)).unwrap_err());
        println!("{e}");
        assert!(e.contains("Enemy_Not_A_Kind") && e.contains("cannot be placed"), "{e}");
        let mut again: Pk = pick_of(&p.id, "Enemy_Stalfos");
        again.hash = 0x1234;
        let e: String = format!("{}", write(&mut rf, &none, &[again.clone()]).unwrap_err());
        println!("{e}");
        assert!(e.contains("not in the staged map files"), "{e}");
        let mut wrong: Pk = pick_of(&p.id, "Enemy_Stalfos");
        wrong.from = "Enemy_Poe".to_string();
        let e: String = format!("{}", write(&mut rf, &none, &[wrong]).unwrap_err());
        println!("{e}");
        assert!(e.contains("the plan says"), "{e}");
        let dup: Pk = pick_of(&p.id, "Enemy_Stalfos");
        assert!(write(&mut rf, &none, &[dup.clone(), dup]).is_err());
        let empty: Scan = Scan { seen: Map::new(), every: Vec::new() };
        assert!(rf.has(&pack(&origin("Enemy_Stalfos"))).unwrap());
        let e: String = format!("{}", shapes(&rf, &empty, &[pick_of(&p.id, "Enemy_Stalfos")]).unwrap_err());
        println!("{e}");
        assert!(e.contains("Enemy_Stalfos") && e.contains("no placement of") && e.contains("to copy"), "{e}");
        let bare: Shapes = shapes(&rf, &empty, &[pick_of(&p.id, "Enemy_Gohma_Larva")]).unwrap();
        assert_eq!(bare.get("Enemy_Gohma_Larva"), Some(&(Vec::new(), false)));
        assert!(write(&mut rf, &none, &[]).unwrap().outs.is_empty());
    }

    #[test]
    fn every_pick_of_three_seeds_is_in_the_staged_maps_once() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        for i in 0..3 {
            let picks: Vec<Pk> = plan::plan(&format!("census-{i}"), Mix::PureRandom, d, &[]).unwrap();
            let w: Written = write(&mut rf, &none, &picks).unwrap();
            let maps: std::collections::BTreeSet<&str> = picks.iter().map(|p| p.map.as_str()).collect();
            println!("census-{i}: {} picks in {} maps, {} files written, leevers {}, linked donors {}", picks.len(), maps.len(), w.outs.iter().filter(|o| o.path.ends_with(EXT)).count(), w.leevers, w.linked.len());
            let n = |f: Fate| w.fates.iter().filter(|x| x.1 == f).count();
            println!("census-{i}: {} re-oriented upright ({} of them pushed out onto floor), {} moved to the nearest open point, {} mounting-kind picks left at the old point for want of an open point, {} kept", n(Fate::Upright) + n(Fate::Pushed), n(Fate::Pushed), n(Fate::Opened), n(Fate::Stayed), n(Fate::Kept));
            assert_eq!(w.fates.len(), picks.len());
            assert!(picks.len() > 100, "{}", picks.len());
            let mut bad: Vec<String> = Vec::new();
            for p in &picks {
                let v: Vec<Nd> = found(&mut rf, &w.outs, p);
                if v.len() != 1 || gy(&v[0]) != p.to || hof(&v[0]) != Some(p.hash) {
                    bad.push(format!("{}: {} actors, first {:?}", p.id, v.len(), v.first().map(gy)));
                }
            }
            assert!(bad.is_empty(), "{} of {}: {:#?}", bad.len(), picks.len(), &bad[..bad.len().min(10)]);
            assert_eq!(w.leevers, picks.iter().any(|p| lv::is_custom(&p.to)));
            let mut stray: Vec<String> = Vec::new();
            for o in w.outs.iter().filter(|o| o.path.ends_with(EXT)) {
                let new: By = By::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
                let old: By = rf.read_byml(&o.path).unwrap();
                let was: &[Nd] = old.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]);
                for a in new.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]) {
                    let h: Option<u64> = hof(a);
                    let mine: bool = picks.iter().any(|p| Some(p.hash) == h && p.map == o.path.split('/').nth(1).unwrap_or(""));
                    if !was.contains(a) && !mine && gy(a) != "Area" && gy(a) != enc::LEAF {
                        stray.push(format!("{}: {:?} {}", o.path, h, gy(a)));
                    }
                }
            }
            assert!(stray.is_empty(), "{stray:#?}");
            let again: Written = write(&mut rf, &none, &picks).unwrap();
            assert_eq!(again.outs.len(), w.outs.len());
            assert!(again.outs.iter().zip(w.outs.iter()).all(|(a, b)| a.path == b.path && a.z == b.z), "the same picks write the same files");
        }
    }

    #[test]
    fn moved_sets_the_point_and_the_yaw_in_radians_and_nothing_else() {
        let a: Nd = Nd::Map(vec![("Gyaml".to_string(), Nd::Str("Enemy_Keese".to_string())), ("Rotate".to_string(), Nd::Arr(vec![Nd::F32(1.0), Nd::F32(2.0), Nd::F32(3.0)])), ("Translate".to_string(), Nd::Arr(vec![Nd::F32(1.0), Nd::F32(2.0), Nd::F32(3.0)]))]);
        let mut n: Nd = a.clone();
        moved(&mut n, &pe("M:1=Enemy_Keese").unwrap());
        assert_eq!(n, a);
        moved(&mut n, &pe("M:1=Enemy_Keese @ 4, 5, 6, 90").unwrap());
        assert_eq!(pos(&n), Some([4.0, 5.0, 6.0]));
        assert_eq!(rot(&n), Some(vec![0.0, 90f32.to_radians(), 0.0]));
    }

    #[test]
    fn a_forced_enemy_stands_at_its_at_and_yaw() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let from: &ed::Placement = d.placements.iter().find(|p| p.scope == ed::Scope::Enemy && p.source == Src::Vanilla && p.kind == "Enemy_Keese" && p.can_be_swapped && !p.id.contains('/') && d.at_hash(p.hash.unwrap()).len() == 1).unwrap();
        let old: [f32; 3] = [from.pos[0] as f32, from.pos[1] as f32, from.pos[2] as f32];
        let goal: [f32; 3] = [old[0] + 2.0, old[1] + 0.25, old[2] - 3.0];
        let mk = |at: Option<[f32; 3]>, yaw: Option<f32>| En { map: Some(from.map.clone()), hash: from.hash.unwrap(), kind: "Enemy_Stalfos".to_string(), at, yaw };
        let both: En = mk(Some(goal), Some(90.0));
        let picks: Vec<Pk> = plan::plan("forced", Mix::Vanilla, d, std::slice::from_ref(&both)).unwrap();
        assert_eq!(picks.len(), 1);
        let w: Written = write_forced(&mut rf, &none, &picks, std::slice::from_ref(&both)).unwrap();
        let n: Nd = written_of(&mut rf, &w, &picks[0]);
        assert_eq!(gy(&n), "Enemy_Stalfos");
        assert_eq!(at(&n), goal);
        assert_eq!(rot(&n), Some(vec![0.0, 90f32.to_radians(), 0.0]));
        println!("point notes: {:?}", w.points);
        let only_at: En = mk(Some(goal), None);
        let w: Written = write_forced(&mut rf, &none, &picks, std::slice::from_ref(&only_at)).unwrap();
        let m: Nd = written_of(&mut rf, &w, &picks[0]);
        assert_eq!(at(&m), goal);
        let plain: Written = write(&mut rf, &none, &picks).unwrap();
        let p: Nd = written_of(&mut rf, &plain, &picks[0]);
        assert_ne!(at(&p), goal, "without the entry the enemy stays at the old spot");
        assert!(plain.points.is_empty());
        let spin: En = mk(None, Some(180.0));
        let w: Written = write_forced(&mut rf, &none, &picks, std::slice::from_ref(&spin)).unwrap();
        let s: Nd = written_of(&mut rf, &w, &picks[0]);
        assert_eq!((at(&s), rot(&s)), (at(&p), Some(vec![0.0, 180f32.to_radians(), 0.0])));
        let same: En = En { kind: "Enemy_Keese".to_string(), ..both };
        let e: String = format!("{}", write_forced(&mut rf, &none, &[], std::slice::from_ref(&same)).unwrap_err());
        assert!(e.contains("no pick") && e.contains("already there"), "{e}");
        let kept: Vec<Pk> = plan::plan("forced", Mix::Vanilla, d, std::slice::from_ref(&same)).unwrap();
        assert_eq!((kept.len(), kept[0].from.as_str(), kept[0].to.as_str()), (1, "Enemy_Keese", "Enemy_Keese"));
        let w: Written = write_forced(&mut rf, &none, &kept, std::slice::from_ref(&same)).unwrap();
        let k: Nd = written_of(&mut rf, &w, &kept[0]);
        let v: Nd = vanilla(&mut rf, &kept[0]);
        assert_eq!(at(&k), goal);
        assert_eq!(rot(&k), Some(vec![0.0, 90f32.to_radians(), 0.0]));
        let (mut was, mut now): (Nd, Nd) = (v, k);
        for x in [&mut was, &mut now] {
            x.set("Translate", Nd::Arr(Vec::new()));
            x.set("Rotate", Nd::Arr(Vec::new()));
        }
        assert_eq!(was, now, "a same-kind entry changes the point and the facing and nothing else");
    }

    fn donor(h: u64) -> Nd {
        let p: &ed::Placement = ed::data().unwrap().by_hash(h).unwrap();
        let at: Vec<Nd> = p.pos.iter().map(|v| Nd::F32(*v as f32)).collect();
        Nd::Map(vec![("Gyaml".to_string(), Nd::Str(p.kind.clone())), ("Hash".to_string(), Nd::U64(h)), ("Translate".to_string(), Nd::Arr(at))])
    }

    #[test]
    fn a_kind_seen_sunk_at_a_ground_spot_stands_its_ground_lift_above_the_floor_and_is_never_lowered() {
        let rows: [(u64, &str, f32); 4] = [(0x296b_ca07_20ab_2c6f, "Enemy_Biri", 1.0), (0xd9dd_527f_edcf_e892, "Enemy_Tailpasaran", 0.3), (0x9e5c_61dc_d64f_5e7c, "Enemy_Biri", 0.0), (0x296b_ca07_20ab_2c6f, "Enemy_Stalfos", 0.0)];
        for (h, g, up) in rows {
            let a: Nd = donor(h);
            let n: Nd = generic(&a, g, &[]);
            let (was, now): ([f32; 3], [f32; 3]) = (pos(&a).unwrap(), pos(&n).unwrap());
            println!("{h:016x} {} -> {g}: y {} -> {}", gy(&a), was[1], now[1]);
            assert_eq!((now[0], now[2]), (was[0], was[2]));
            assert!(now[1] >= was[1] + up - 1e-3, "{h:x} {g}: {} -> {}", was[1], now[1]);
            if up == 0.0 {
                assert_eq!(now[1], was[1], "{h:x} {g}");
            }
        }
    }

    #[test]
    fn a_kind_takes_its_own_donor_parameters_and_keeps_the_spot() {
        let a: Nd = Nd::Map(vec![("Dynamic".to_string(), Nd::Map(vec![(ROOM.to_string(), Nd::I32(4))])), ("Gyaml".to_string(), Nd::Str("Enemy_Keese".to_string())), ("Hash".to_string(), Nd::U64(3)), ("Translate".to_string(), Nd::Arr(vec![Nd::F32(1.0), Nd::F32(2.0), Nd::F32(3.0)]))]);
        let donor: Nd = Nd::Map(vec![("Dynamic".to_string(), Nd::Map(vec![("Own".to_string(), Nd::I32(1))])), ("Gyaml".to_string(), Nd::Str("Enemy_Moblin".to_string())), ("Hash".to_string(), Nd::U64(5))]);
        let s: Vec<(String, Nd)> = shape_for(&[donor.clone()], &Map::new(), "Enemy_Moblin").unwrap();
        let n: Nd = generic(&a, "Enemy_Moblin", &s);
        assert_eq!(gy(&n), "Enemy_Moblin");
        assert_eq!((hof(&n), pos(&n)), (Some(3), Some([1.0, 2.0, 3.0])));
        assert_eq!(n.get("Dynamic").and_then(|d| d.get("Own")), Some(&Nd::I32(1)));
        assert_eq!(room(&n), Some(4));
        assert!(shape_for(&[], &Map::new(), "Enemy_Moblin").is_none());
        let mut linked: Nd = donor.clone();
        linked.set("Links", Nd::Arr(Vec::new()));
        linked.set("Dynamic", Nd::Map(vec![("Drop__DropActor".to_string(), Nd::I32(2)), ("Own".to_string(), Nd::I32(7)), ("Territory".to_string(), Nd::I32(3))]));
        assert_eq!(shape_for(&[linked.clone()], &Map::new(), "Enemy_Moblin"), Some(vec![("Own".to_string(), Nd::I32(7))]));
        assert_eq!(shape_for(&[linked, donor], &Map::new(), "Enemy_Moblin"), Some(vec![("Own".to_string(), Nd::I32(1))]));
    }

    #[test]
    fn the_old_kinds_tied_keys_stay_with_the_placement() {
        let a: Nd = Nd::Map(vec![("Dynamic".to_string(), Nd::Map(vec![("Drop__DropTable".to_string(), Nd::Str("T".to_string())), ("Event".to_string(), Nd::I32(1)), ("Old".to_string(), Nd::I32(5))])), ("Gyaml".to_string(), Nd::Str("Enemy_Keese".to_string())), ("Hash".to_string(), Nd::U64(3))]);
        let n: Nd = generic(&a, "Enemy_Moblin", &[("Own".to_string(), Nd::I32(1))]);
        let d: Vec<&str> = match n.get("Dynamic") {
            Some(Nd::Map(d)) => d.iter().map(|e| e.0.as_str()).collect(),
            _ => Vec::new(),
        };
        assert_eq!(d, vec!["Drop__DropTable", "Event", "Own"]);
        let k: Nd = generic(&a, hd::wake_kind(), &[]);
        assert_eq!(k.get("Dynamic").and_then(|d| d.get(wk::KEY)), Some(&Nd::Bool(true)));
    }

    #[test]
    fn a_donor_with_links_rails_a_name_or_presence_is_marked_linked() {
        let plain: Nd = Nd::Map(vec![("Dynamic".to_string(), Nd::Map(vec![("Own".to_string(), Nd::I32(1))])), ("Gyaml".to_string(), Nd::Str("Enemy_Moblin".to_string())), ("Hash".to_string(), Nd::U64(5))]);
        assert!(!linked(&plain));
        let mut empty: Nd = plain.clone();
        empty.set("Links", Nd::Arr(Vec::new()));
        assert!(!linked(&empty));
        for k in LINK_KEYS {
            let mut x: Nd = plain.clone();
            x.set(k, if *k == "Name" { Nd::Str("n".to_string()) } else { Nd::Arr(vec![Nd::I32(1)]) });
            assert!(linked(&x), "{k}");
            let (_, d): (Vec<(String, Nd)>, Option<&Nd>) = donor_for(std::slice::from_ref(&x), &Map::new(), "Enemy_Moblin").unwrap();
            assert!(d.is_some_and(linked), "{k}");
            let both: Vec<Nd> = vec![x.clone(), plain.clone()];
            let (_, d): (Vec<(String, Nd)>, Option<&Nd>) = donor_for(&both, &Map::new(), "Enemy_Moblin").unwrap();
            assert!(!d.is_some_and(linked), "{k}: an unlinked placement is copied first");
        }
    }

    #[test]
    fn four_picks_come_out_as_the_named_kind_and_nothing_else_changes_and_only_a_wall_mount_moves() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let wall: &ed::Placement = d
            .placements
            .iter()
            .find(|p| p.scope == ed::Scope::Enemy && p.source == Src::Vanilla && p.kind == "Enemy_Keese" && p.can_be_swapped && d.kind("Enemy_Skullwalltula").is_some_and(|k| ed::fits(k, p)))
            .expect("a Keese place a Skullwalltula fits");
        let picks: Vec<Pk> = vec![
            pick_of("2f912e65996ce773", "Enemy_Keese"),
            pick_of("174b4ee636f68a3b", "Enemy_Wolfos"),
            pick_of("16bf797c856ddcc9", "Enemy_Stalfos"),
            pick_of(&wall.id, "Enemy_Skullwalltula"),
        ];
        let w: Written = write(&mut rf, &none, &picks).unwrap();
        println!("{} files, linked: {:#?}", w.outs.len(), w.linked);
        for p in &picks {
            let v: Vec<Nd> = found(&mut rf, &w.outs, p);
            assert_eq!(v.len(), 1, "{}", p.id);
            assert_eq!(gy(&v[0]), p.to, "{}", p.id);
            let old: Nd = vanilla(&mut rf, p);
            let (a, b): ([f32; 3], [f32; 3]) = (pos(&old).unwrap(), pos(&v[0]).unwrap());
            let out: f32 = (a[0] - b[0]).hypot(a[2] - b[2]);
            if w.fates.iter().any(|f| f.0 == p.id && f.1 == Fate::Pushed) {
                assert!((out - WALL_OUT).abs() < 1e-3, "{}: {a:?} -> {b:?}", p.id);
            } else {
                assert!(out == 0.0, "{}: {a:?} -> {b:?}", p.id);
            }
        }
        let mut changed: Vec<u64> = Vec::new();
        for o in w.outs.iter().filter(|o| o.path.ends_with(EXT)) {
            let old: By = rf.read_byml(&o.path).unwrap();
            let new: By = By::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let (b, a): (&[Nd], &[Nd]) = (old.root.get("Actors").unwrap().as_arr().unwrap(), new.root.get("Actors").unwrap().as_arr().unwrap());
            assert_eq!(b.len(), a.len(), "{}", o.path);
            changed.extend(b.iter().zip(a.iter()).filter(|(x, y)| x != y).filter_map(|(x, _)| hof(x)));
        }
        changed.sort();
        let mut want: Vec<u64> = picks.iter().filter(|p| p.from != p.to).map(|p| p.hash).collect();
        want.sort();
        let same: Vec<u64> = picks.iter().filter(|p| p.from == p.to).map(|p| p.hash).collect();
        assert!(changed.iter().all(|h| want.contains(h) || same.contains(h)), "{changed:?}");
        assert!(want.iter().all(|h| changed.contains(h)), "{changed:?} {want:?}");
        assert!(w.outs.iter().all(|o| o.path.ends_with(EXT)), "no pack or graph without a Wallmaster or a knight");
    }

    #[test]
    fn a_silver_knuckle_pick_wakes_and_stages_the_wake_pack_once_and_a_leever_gate_sets_the_flag() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let from: &ed::Placement = d.placements.iter().find(|p| p.scope == ed::Scope::Enemy && p.source == Src::Vanilla && p.kind == "Enemy_Keese" && p.can_be_swapped).unwrap();
        let w: Written = write(&mut rf, &none, &[pick_of(&from.id, hd::wake_kind())]).unwrap();
        assert!(!w.leevers);
        assert_eq!(w.outs.iter().filter(|o| o.path == wk::PACK).count(), 1);
        let n: Vec<Nd> = found(&mut rf, &w.outs, &pick_of(&from.id, hd::wake_kind()));
        assert_eq!(n[0].get("Dynamic").and_then(|x| x.get(wk::KEY)), Some(&Nd::Bool(true)));
        let l: Written = write(&mut rf, &none, &[pick_of(&from.id, LEEVER)]).unwrap();
        assert!(l.leevers);
        assert!(l.outs.iter().all(|o| o.path != wk::PACK));
    }

    fn actors_of(rf: &mut Rf, map: &str) -> Vec<Nd> {
        let mut v: Vec<Nd> = Vec::new();
        for f in files(rf).unwrap().iter().filter(|f| f.starts_with(&format!("{BANC}{map}/")) && f.ends_with(EXT)) {
            let y: By = rf.read_byml(f).unwrap();
            v.extend(y.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]).iter().cloned());
        }
        v
    }

    fn written_of(rf: &mut Rf, w: &Written, p: &Pk) -> Nd {
        let v: Vec<Nd> = found(rf, &w.outs, p);
        assert_eq!(v.len(), 1, "{}", p.id);
        v[0].clone()
    }

    fn at(a: &Nd) -> [f32; 3] {
        pos(a).unwrap()
    }

    fn keese(rot: [f32; 3]) -> Nd {
        let r: Vec<Nd> = rot.iter().map(|v| Nd::F32(*v)).collect();
        Nd::Map(vec![("Gyaml".to_string(), Nd::Str("Enemy_Keese".to_string())), ("Hash".to_string(), Nd::U64(9)), ("Rotate".to_string(), Nd::Arr(r)), ("Translate".to_string(), Nd::Arr(vec![Nd::F32(10.0), Nd::F32(5.0), Nd::F32(30.0)]))])
    }

    #[test]
    fn a_mounted_place_keeps_its_mount_for_a_kind_that_clings_and_drops_it_for_one_that_does_not() {
        let d: &ed::Data = ed::data().unwrap();
        let (kee, stal, wall): (&ed::Kind, &ed::Kind, &ed::Kind) = (d.kind("Enemy_Keese").unwrap(), d.kind("Enemy_Stalfos").unwrap(), d.kind("Enemy_Skullwalltula").unwrap());
        assert!(!clings(kee) && !clings(stal) && clings(wall));
        let side: Nd = keese([-std::f32::consts::FRAC_PI_2, 0.0, std::f32::consts::PI]);
        assert!(matches!(mount_of(&side), Some(Mount::Wall(_))));
        let mut n: Nd = generic(&side, "Enemy_Stalfos", &[]);
        assert_eq!(mounted(&side, &mut n, kee, stal, false, None, None), Fate::Upright);
        let r: Vec<f32> = rot(&n).unwrap();
        assert!(r[0] == 0.0 && r[2] == 0.0 && (r[1].abs() - std::f32::consts::PI).abs() < 1e-4, "{r:?}");
        assert_eq!(at(&n), at(&side));
        let mut w: Nd = generic(&side, "Enemy_Skullwalltula", &[]);
        assert_eq!(mounted(&side, &mut w, kee, wall, false, None, None), Fate::Kept);
        assert_eq!((rot(&w), pos(&w)), (rot(&side), pos(&side)));
        let top: Nd = keese([std::f32::consts::PI, 0.0, 0.0]);
        assert!(matches!(mount_of(&top), Some(Mount::Ceiling(_))));
        let mut c: Nd = generic(&top, "Enemy_Stalfos", &[]);
        assert_eq!(mounted(&top, &mut c, kee, stal, false, None, None), Fate::Upright);
        assert_eq!(rot(&c).map(|r| (r[0], r[2])), Some((0.0, 0.0)));
        assert!((at(&c)[1] - (5.0 - CEILING_DROP.max(stal.ground_lift.unwrap_or(0.0) as f32))).abs() < 1e-4, "{:?}", at(&c));
        let flat: Nd = keese([0.0, 1.0, 0.0]);
        let mut f: Nd = generic(&flat, "Enemy_Stalfos", &[]);
        assert_eq!(mounted(&flat, &mut f, kee, stal, false, None, None), Fate::Kept);
        assert_eq!((rot(&f), pos(&f)), (rot(&flat), pos(&flat)));
        let mut s: Nd = generic(&flat, "Enemy_Skullwalltula", &[]);
        assert_eq!(mounted(&flat, &mut s, kee, wall, false, None, None), Fate::Stayed);
    }

    #[test]
    fn a_floor_kind_replacing_a_wall_keese_is_written_upright() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let places: Vec<&ed::Placement> = d
            .placements
            .iter()
            .filter(|p| p.scope == ed::Scope::Enemy && p.source == Src::Vanilla && p.can_be_swapped && !p.id.contains('/') && d.kind(&p.kind).is_some_and(|k| !k.anchors.contains(&ed::Anchor::Floor)))
            .collect();
        let to: &str = "Enemy_Stalfos";
        assert!(!d.kind(to).unwrap().anchors.iter().any(|x| matches!(x, ed::Anchor::Wall | ed::Anchor::Ceiling)));
        let picks: Vec<Pk> = places.iter().map(|p| pick_of(&p.id, to)).collect();
        let w: Written = write(&mut rf, &none, &picks).unwrap();
        let mut maps: Map<String, Vec<Nd>> = Map::new();
        let (mut tilted_n, mut upright, mut pushed, mut plain, mut ceil): (usize, usize, usize, usize, usize) = (0, 0, 0, 0, 0);
        let mut by_kind: Tree<String, (usize, usize)> = Tree::new();
        for p in &picks {
            let all: &Vec<Nd> = maps.entry(p.map.clone()).or_insert_with(|| actors_of(&mut rf, &p.map));
            let old: Nd = all.iter().find(|a| hof(a) == Some(p.hash)).unwrap().clone();
            let new: Nd = written_of(&mut rf, &w, p);
            let fate: Fate = w.fates.iter().find(|f| f.0 == p.id).unwrap().1;
            let e: &mut (usize, usize) = by_kind.entry(p.from.clone()).or_default();
            e.0 += 1;
            let Some(m) = mount_of(&old) else {
                plain += 1;
                assert_eq!(fate, Fate::Kept, "{}", p.id);
                assert_eq!(rot(&new), rot(&old), "{}", p.id);
                continue;
            };
            e.1 += 1;
            tilted_n += 1;
            let r: Vec<f32> = rot(&new).unwrap();
            assert!(r[0] == 0.0 && r[2] == 0.0 && r[1].is_finite(), "{}: {r:?}", p.id);
            assert!(up_of([r[0], r[1], r[2]])[1] > 0.999, "{}: {r:?}", p.id);
            let (a, b): ([f32; 3], [f32; 3]) = (at(&old), at(&new));
            match m {
                Mount::Wall(_) => {
                    if fate == Fate::Pushed {
                        pushed += 1;
                        let stem: String = w.outs.iter().filter(|o| o.path.ends_with(EXT) && in_file(&p.id, &o.path)).find_map(|o| hd::map_of(&o.path).filter(|_| o.path.starts_with(&format!("{BANC}{}/", p.map)))).unwrap();
                        let g: Gr = ground::load(&mut rf, &stem).unwrap().unwrap();
                        assert!(g.floor_near(b[0], a[1], b[2], FLOOR_BAND, PERCH_DROP).is_some(), "{}: no floor under {b:?}", p.id);
                        assert!(((b[0] - a[0]).hypot(b[2] - a[2]) - WALL_OUT).abs() < 1e-3, "{}: {a:?} -> {b:?}", p.id);
                    } else {
                        assert_eq!(fate, Fate::Upright, "{}", p.id);
                        assert_eq!((a[0], a[2]), (b[0], b[2]), "{}", p.id);
                    }
                }
                Mount::Ceiling(_) => {
                    ceil += 1;
                    assert_eq!(fate, Fate::Upright, "{}", p.id);
                    assert_eq!((a[0], a[2]), (b[0], b[2]), "{}", p.id);
                    assert!((b[1] - (a[1] - CEILING_DROP.max(d.kind(to).unwrap().ground_lift.unwrap_or(0.0) as f32))).abs() < 1e-3, "{}: {a:?} -> {b:?}", p.id);
                }
            }
            if fate == Fate::Upright {
                upright += 1;
            }
        }
        println!("{} places of kinds with no floor anchor, {tilted_n} mounted ({pushed} pushed out onto floor, {upright} upright in place of which {ceil} ceiling), {plain} not mounted, per kind (places, mounted): {by_kind:?}", picks.len());
        assert!(tilted_n > 0 && pushed > 0);
    }

    #[test]
    fn a_ceiling_kind_replacing_a_floor_enemy_hangs_at_the_nearest_open_point() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let (stal, sku, wall): (&ed::Kind, &ed::Kind, &ed::Kind) = (d.kind("Enemy_Stalfos").unwrap(), d.kind("Enemy_Skulltula").unwrap(), d.kind("Enemy_Skullwalltula").unwrap());
        let sp = |anchor: ed::Anchor, distance: f64| ed::Spot {
            offers: Vec::new(),
            floor_drop: None,
            water_depth: None,
            nearest_open: Some(ed::Open { pos: [1.0, 2.0, 3.0], anchor, distance, space: ed::Space { clear_radius: None, headroom: None } }),
            has_voids: None,
            offers_from: "region".to_string(),
            water_near: None,
        };
        let floor: Nd = keese([0.0, 0.5, 0.0]);
        let mut s: Nd = generic(&floor, "Enemy_Skulltula", &[]);
        assert_eq!(mounted(&floor, &mut s, stal, sku, false, Some(&sp(ed::Anchor::Ceiling, 2.0)), None), Fate::Opened);
        assert_eq!((at(&s), rot(&s)), ([1.0, 2.0, 3.0], rot(&floor)));
        for (anchor, distance) in [(ed::Anchor::Floor, 2.0), (ed::Anchor::Ceiling, 3.5)] {
            let mut t: Nd = generic(&floor, "Enemy_Skulltula", &[]);
            assert_eq!(mounted(&floor, &mut t, stal, sku, false, Some(&sp(anchor, distance)), None), Fate::Stayed);
            assert_eq!(at(&t), at(&floor));
        }
        let mut w: Nd = generic(&floor, "Enemy_Skullwalltula", &[]);
        assert_eq!(mounted(&floor, &mut w, stal, wall, false, Some(&sp(ed::Anchor::Wall, 2.5)), None), Fate::Opened);
        let Some(Mount::Wall(yaw)) = mount_of(&w) else {
            panic!("not written as a wall mount: {:?}", rot(&w));
        };
        assert_eq!(at(&w), [1.0, 2.0, 3.0]);
        assert!((yaw - (10.0f32 - 1.0).atan2(30.0 - 3.0)).abs() < 1e-3, "{yaw}");
        let mut r: Nd = generic(&floor, "Enemy_Skulltula", &[]);
        assert_eq!(mounted(&floor, &mut r, sku, sku, false, Some(&sp(ed::Anchor::Ceiling, 1.0)), None), Fate::Kept);
        assert_eq!(at(&r), at(&floor));
        let places: Vec<&ed::Placement> = d.placements.iter().filter(|p| p.scope == ed::Scope::Enemy && p.source == Src::Vanilla && p.can_be_swapped && !p.id.contains('/') && d.kind(&p.kind).is_some_and(|k| k.anchors.contains(&ed::Anchor::Floor))).collect();
        let (mut opened, mut stayed): (usize, usize) = (0, 0);
        for to in ["Enemy_Skulltula", "Enemy_Skullwalltula"] {
            let k: &ed::Kind = d.kind(to).unwrap();
            let picks: Vec<Pk> = places.iter().map(|p| pick_of(&p.id, to)).collect();
            let w: Written = write(&mut rf, &none, &picks).unwrap();
            let mut maps: Map<String, Vec<Nd>> = Map::new();
            for (p, pl) in picks.iter().zip(places.iter()) {
                let near: Option<ed::Open> = pl.spot.as_ref().and_then(|s| s.nearest_open).filter(|o| o.distance <= ed::REGION + ed::SLACK && k.anchors.contains(&o.anchor));
                let new: Nd = written_of(&mut rf, &w, p);
                let all: &Vec<Nd> = maps.entry(p.map.clone()).or_insert_with(|| actors_of(&mut rf, &p.map));
                let old: &Nd = all.iter().find(|a| hof(a) == Some(p.hash)).unwrap();
                let fate: Fate = w.fates.iter().find(|f| f.0 == p.id).unwrap().1;
                let shares: bool = d.kind(&p.from).unwrap().anchors.iter().any(|x| k.anchors.contains(x));
                match near {
                    _ if shares => assert_eq!((fate, at(&new)), (Fate::Kept, at(old)), "{}", p.id),
                    Some(o) => {
                        opened += 1;
                        assert_eq!((fate, at(&new)), (Fate::Opened, [o.pos[0] as f32, o.pos[1] as f32, o.pos[2] as f32]), "{}", p.id);
                    }
                    None => {
                        stayed += 1;
                        assert_eq!(fate, Fate::Stayed, "{}", p.id);
                        assert_eq!((at(&new)[0], at(&new)[2]), (at(old)[0], at(old)[2]), "{}", p.id);
                    }
                }
            }
        }
        println!("{} floor places, each tried as a Skulltula and as a Skullwalltula: {opened} written at a nearest open point, {stayed} stay where they are (no open point of that anchor in the data)", places.len());
    }

    #[test]
    fn a_forced_point_notes_its_room_and_floor() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let mut found: Option<(String, u64, String, Vec<Nd>, Option<Gr>)> = None;
        for pl in d.placements.iter().filter(|p| p.scope == ed::Scope::Enemy && p.source == Src::Vanilla && p.can_be_swapped && p.kind == "Enemy_Stalfos" && !p.id.contains('/')) {
            let Some(h) = pl.hash else {
                continue;
            };
            let v: Vec<Nd> = actors_of(&mut rf, &pl.map);
            if !v.iter().any(|x| hof(x) == Some(h) && room(x).is_some()) {
                continue;
            }
            let Some(g) = ground::load(&mut rf, &pl.map).unwrap() else {
                continue;
            };
            let ok: bool = staged_with(&mut rf, &none, &[pick_of(&pl.id, "Enemy_Stalfos")], &[pe(&format!("{}:{h:016x}=Enemy_Stalfos @ 0, -1000, 0", pl.map)).unwrap()]).is_ok();
            if ok {
                found = Some((pl.map.clone(), h, pl.id.clone(), v, Some(g)));
                break;
            }
        }
        let (map, hash, id, van, gr): (String, u64, String, Vec<Nd>, Option<Gr>) = found.expect("no changeable Stalfos placement with a room and a ground");
        let pick: Pk = pick_of(&id, "Enemy_Stalfos");
        let a: Nd = van.iter().find(|x| hof(x) == Some(hash)).cloned().unwrap();
        println!("{map} {hash:016x} room {:?}", room(&a));
        let stal: &ed::Kind = d.kind("Enemy_Stalfos").unwrap();
        assert!(stal.anchors.contains(&ed::Anchor::Floor));
        let flew: &ed::Kind = d.kind("Enemy_Keese").unwrap();
        assert!(!flew.anchors.contains(&ed::Anchor::Floor));
        let far: En = pe(&format!("{map}:{hash:016x}=Enemy_Stalfos @ 0, -1000, 0")).unwrap();
        let own: En = En { at: pos(&a), ..far.clone() };
        let keys = |l: Vec<String>| -> Vec<bool> { [W::PointRoom, W::NoFloor, W::PointUnchecked].iter().map(|w| l.iter().any(|x| x.contains(&format!("forced past {}:", w.key())))).collect() };
        assert_eq!(keys(point_notes(&a, &pick, &far, stal, &van, gr.as_ref())), [true, true, false]);
        assert_eq!(keys(point_notes(&a, &pick, &far, stal, &van, None)), [true, false, true]);
        assert_eq!(keys(point_notes(&a, &pick, &far, flew, &van, gr.as_ref())), [true, false, false]);
        assert_eq!(keys(point_notes(&a, &pick, &own, stal, &van, gr.as_ref())), [false, false, false]);
        let mut loose: En = far.clone();
        loose.at = None;
        assert!(point_notes(&a, &pick, &loose, stal, &van, gr.as_ref()).is_empty());
        let (_, _, _, points): Done = staged_with(&mut rf, &none, std::slice::from_ref(&pick), std::slice::from_ref(&far)).unwrap();
        println!("{points:#?}");
        assert_eq!(keys(points), [true, true, false]);
    }

    fn foe(g: &str, h: u64, rm: Option<i32>) -> Nd {
        let mut a: Nd = am::actor(g, h, [0.0; 3], [0.0; 3]);
        if let Some(r) = rm {
            a.set("Dynamic", Nd::Map(vec![(ROOM.to_string(), Nd::I32(r))]));
        }
        a
    }

    #[test]
    fn a_boss_room_is_the_room_of_each_boss_or_miniboss() {
        let y: By = By { root: Nd::Map(vec![("Actors".to_string(), Nd::Arr(vec![foe("Enemy_MiddleBoss_Test", 9, Some(4)), foe("Enemy_DungeonBoss_Test", 8, None), foe("Enemy_Keese", 1, Some(5))]))]), version: 7, big: false };
        assert_eq!(boss_rooms(&y), vec![Some(4), None]);
    }

    #[test]
    fn more_enemies_extras_skip_towns_and_boss_rooms() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let all: Vec<String> = files(&rf).unwrap();
        let mut bosses: Tree<String, Vec<Option<i32>>> = Tree::new();
        for f in all.iter().filter(|f| f.starts_with(BANC) && f.ends_with(EXT)) {
            if let Some(m) = hd::map_of(f) {
                bosses.entry(m).or_default().extend(boss_rooms(&rf.read_byml(f).unwrap()));
            }
        }
        let mut town: Tree<String, usize> = Tree::new();
        let mut boss: usize = 0;
        for p in d.placements.iter().filter(|p| p.source == Src::Extra && p.scope == ed::Scope::Enemy && p.setting.as_deref() == Some("more_enemies") && p.behavior.as_deref() != Some("zora_ambush")) {
            let dir: String = format!("{BANC}{}/", p.map);
            for f in all.iter().filter(|f| f.starts_with(&dir) && f.ends_with(&format!("_Static{EXT}")) && age_ok(p.age, f)) {
                let stem: String = hd::map_of(f).unwrap();
                if !hd::wanted(&stem) {
                    *town.entry(stem).or_insert(0) += 1;
                } else if bosses.get(&stem).is_some_and(|b| b.contains(&p.room.map(|r| r as i32))) {
                    boss += 1;
                }
            }
        }
        println!("extra placements a town or boss map would get without the guard: {town:?}; in a boss room: {boss}");
        let mut adds: Vec<Ad> = plan::extras("seed", Mix::Vanilla, 900, d, &[], &[]).unwrap();
        adds.retain(|a| a.behavior.as_deref() != Some("zora_ambush"));
        let outs: Vec<Ot> = write_extras(&mut rf, &none, &adds).unwrap();
        let mut checked: usize = 0;
        for o in outs.iter().filter(|o| o.path.starts_with(BANC) && o.path.ends_with(EXT)) {
            let stem: String = hd::map_of(&o.path).unwrap();
            assert!(hd::wanted(&stem), "{stem} is a town or boss map and got extras");
            let was: Vec<u64> = rf.read_byml(&o.path).unwrap().root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]).iter().filter_map(hof).collect();
            let now: By = By::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let banned: &[Option<i32>] = bosses.get(&stem).map(|v| v.as_slice()).unwrap_or(&[]);
            for a in now.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]).iter().filter(|a| hof(a).is_some_and(|h| !was.contains(&h)) && gy(a).starts_with("Enemy_")) {
                assert!(!banned.contains(&room(a)), "{stem} boss room {:?} got a {}", room(a), gy(a));
                checked += 1;
            }
        }
        println!("{checked} added enemies checked outside towns and boss rooms");
        assert!(checked > 0);
    }

    #[test]
    fn spawn_slots_and_banc_actor_cap_leave_safe_buffer_below_5000() {
        assert!(MAX_BANC_ACTORS <= 4_600);
        assert_eq!(spawn_slots("Enemy_DeadHand"), 5);
        assert_eq!(spawn_slots("Enemy_Peahat_AircraftCarrier"), 4);
        assert_eq!(spawn_slots("Enemy_Scrub_Mad"), 2);
        assert_eq!(spawn_slots("Enemy_C_Beamos"), 2);
        assert_eq!(spawn_slots("Enemy_Wolfos"), 1);
    }
}
