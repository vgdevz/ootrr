use std::collections::{BTreeMap as Tree, HashMap as Map};

use crate::ainb::build::{Spec as Sp, QUERY};
use crate::ainb::{audit, retitle, Ainb as Ai, Input as Inp};
use crate::byml::{Byml as By, Node as Nd};
use crate::difficulty::ambush::{self as am, vec3 as v3};
use crate::difficulty::encounters as enc;
use crate::difficulty::ground::{self, Ground as Gr};
use crate::enemy_rando::data::{self as ed, Age, Source as Src};
use crate::enemy_rando::door_locks as dl;
use crate::custom_enemies::{self as cp, anubis as anf, beamos as bm, flare_dancer as fdf, leevers as lv, mad_scrub as msf, middle_boss_lizalfos as mlf, moblin_spear as rl, tektites as tk};
use crate::enemy_rando::plan::{self as plan, Add as Ad, Pick as Pk};
use crate::enemy_rando::swap_why::Why as W;
use crate::difficulty::extras::{boss_rooms, files, fresh, gyaml as gy, own_body as obody, pos, raw, room, tally as tal, tied, EXT, KEYS, OWN, ROOM, SKIP_DIR, TIED};
use crate::enemy_rando::swap_ceiling::{self as sc, Wrote as Wr};
use crate::enemy_rando::swap_miniboss as smb;
use crate::enemy_rando::swap_plando::Entry as En;
use crate::difficulty::{horde as hd, wake as wk};
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::murmur::murmur3_32 as m32;
use crate::placement::hash_of as hof;
use crate::qol::Have as Hv;
use crate::rng::Rng;
use crate::romfs::Romfs as Rf;
use crate::staging::{Out as Ot, BANC_DICT};
use crate::zs as zp;

pub const BANC: &str = "Banc/";
pub const BARE: &[&str] = &[
    "Enemy_Gohma_Larva",
    "Enemy_Guay",
    "Enemy_Guay_Flock",
    "Enemy_Guay_Boss",
    "Enemy_C_GuayFlock",
    "Enemy_C_GuayBoss",
    "Enemy_C_BigOcto",
    "Enemy_C_FlareDancer",
    "Enemy_C_MiddleBossLizalfos",
    "Enemy_MiddleBoss_FlareDancer_FireBody",
    "Enemy_Stalchild",
    "Enemy_Stalchild_Big",
    "Enemy_C_Stalchild",
    "Enemy_C_StalchildBig",
    "Enemy_C_FloormasterMini",
    "Enemy_C_PoeFlat",
    "Enemy_C_PoeSharp",
    "Enemy_C_PoeBig",
];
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
pub const PLACE_KEYS: &[&str] = &["BottomOfTheWell", "CustomPerceptionRange", "SpJumpOut", "ApperMinHeightLimit", "Territory", "IsCreateOnSurface"];
pub const LINK_KEYS: &[&str] = &["Links", "Rails", "Name", "Presence"];
pub const LINKED: &str = "copied from an enemy that has links to other actors, without those links";
pub const NOTE: &str = "Enemy randomizer: one plan per seed changes the kind of the enemies that can change, each only where its kind fits. The item logic asks for what kills the new kinds in every room whose door or chest waits on them. Experimental.";

pub const MOUNT_FLAT: f32 = 0.5;
pub const CEILING_DROP: f32 = 1.5;
pub const WALL_OUT: f32 = 1.5;
pub const WALL_SLOPE: f32 = 25.0;
pub const WALL_RING: f32 = 0.5;
pub const WALL_CLEAR: f32 = 0.5;
pub const WALL_ROOF: f32 = 2.0;
pub const FLOOR_BAND: f32 = 1.0;
pub const PERCH_DROP: f32 = 6.0;
pub const DROWN_KINDS: [&str; 28] = [
    "Enemy_Wolfos",
    "Enemy_Wolfos_White",
    "Enemy_Stalfos",
    "Enemy_Stalfos_AlwaysRespawn",
    "Enemy_Stalfos_ForChild",
    "Enemy_Stalfos_Weak",
    "Enemy_Lizalfos",
    "Enemy_Dinolfos",
    "Enemy_DeadHand",
    "Enemy_DeadHand_Hand",
    "Enemy_Bari",
    "Enemy_Freezard",
    "Enemy_Freezard_Fixed",
    "Enemy_MiddleBoss_DarkLink",
    "Enemy_MiddleBoss_GerudoThief",
    "Enemy_MiddleBoss_GerudoThief_02",
    "Enemy_MiddleBoss_GerudoThief_03",
    "Enemy_MiddleBoss_GerudoThief_04",
    "Enemy_IronKnuckle_Black",
    "Enemy_IronKnuckle_Silver",
    "Enemy_IronKnuckle_White",
    "Enemy_MiddleBoss_Lizalfos",
    "Enemy_Moblin",
    "Enemy_Poe_Hyrule",
    "Enemy_Poe_SistersBase",
    "Enemy_Poe_Amy",
    "Enemy_Poe_Beth",
    "Enemy_Poe_Joelle",
];
const INT_DIR: &str = "BSA/InterruptSeqParam/";
const INT_EXT: &str = ".game__bsa__InterruptSeqParam.bgyml";
const INT_KEY: &str = "InterruptSeqParam";
const DROWN_KEY: &str = "IsDrownWhenInWater";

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

pub fn set_dyn_bool(a: &mut Nd, key: &str) {
    let mut d: Vec<(String, Nd)> = match a.get("Dynamic") {
        Some(Nd::Map(d)) => d.iter().filter(|e| e.0 != key).cloned().collect(),
        _ => Vec::new(),
    };
    d.push((key.to_string(), Nd::Bool(true)));
    d.sort_by(|x, y| x.0.cmp(&y.0));
    a.set("Dynamic", Nd::Map(d));
}

pub fn woken(a: &mut Nd) {
    set_dyn_bool(a, wk::KEY);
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

pub fn wall_floor(g: &Gr, px: f32, y: f32, pz: f32, up: f32, down: f32, to: &ed::Kind) -> Option<f32> {
    let (fy, fi): (f32, u32) = g.floor_near(px, y, pz, up, down)?;
    let p: [f32; 3] = [px, fy, pz];
    if g.faces[fi as usize].slope > WALL_SLOPE {
        return None;
    }
    if !g.steep(p, WALL_RING).is_some_and(|s| s <= WALL_SLOPE) {
        return None;
    }
    if g.clear(p) < WALL_CLEAR {
        return None;
    }
    let tall: f32 = to.body.map_or(WALL_ROOF, |b| (b.height + b.rise) as f32).max(WALL_ROOF);
    if g.roof(p, tall) {
        return None;
    }
    Some(fy)
}

fn wall_to_floor(n: &mut Nd, at: [f32; 3], yaw: f32, lift: f32, to: &ed::Kind, wants: Option<ed::Open>, g: Option<&Gr>) -> Fate {
    let (x, z): (f32, f32) = (at[0] + yaw.sin() * WALL_OUT, at[2] + yaw.cos() * WALL_OUT);
    if let Some(fy) = g.and_then(|gr| wall_floor(gr, x, at[1], z, FLOOR_BAND, PERCH_DROP, to)) {
        set_rot(n, [0.0, yaw, 0.0]);
        set_pos(n, [x, fy + lift, z]);
        return Fate::Pushed;
    }
    if let Some(o) = wants.filter(|o| o.anchor == ed::Anchor::Floor) {
        let (ox, oy, oz): (f32, f32, f32) = (o.pos[0] as f32, o.pos[1] as f32, o.pos[2] as f32);
        let fy: f32 = g.and_then(|gr| gr.floor_near(ox, oy, oz, FLOOR_BAND, FLOOR_BAND)).map_or(oy, |(y, _)| y);
        set_rot(n, [0.0, yaw, 0.0]);
        set_pos(n, [ox, fy + lift, oz]);
        return Fate::Opened;
    }
    Fate::Stayed
}

pub fn mounted(a: &Nd, n: &mut Nd, from: &ed::Kind, to: &ed::Kind, tilts: bool, spot: Option<&ed::Spot>, g: Option<&Gr>) -> Fate {
    let (Some(at), Some(q)) = (pos(a), pos(n)) else {
        return Fate::Kept;
    };
    let on_floor: bool = from.anchors.contains(&ed::Anchor::Floor);
    let raw_mount: Option<Mount> = mount_of(a);
    let held: Option<Mount> = if on_floor { None } else { raw_mount };
    let cling: bool = clings(to);
    let wants: Option<ed::Open> = spot.and_then(|s| s.nearest_open).filter(|o| o.distance <= ed::REGION + ed::SLACK && to.anchors.contains(&o.anchor));
    let lift: f32 = to.ground_lift.unwrap_or(0.0) as f32;
    let from_there: bool = from.anchors.iter().any(|x| to.anchors.contains(x));
    let keep_tilt: bool = if on_floor {
        origin(&from.id) == origin(&to.id)
    } else {
        tilts && !to.anchors.contains(&ed::Anchor::Floor)
    };
    if !cling && !keep_tilt {
        if let Some(m) = raw_mount {
            return match m {
                Mount::Wall(yaw) => {
                    if on_floor {
                        set_rot(n, [0.0, yaw, 0.0]);
                        return Fate::Upright;
                    }
                    if !to.anchors.contains(&ed::Anchor::Floor) {
                        set_rot(n, [0.0, yaw, 0.0]);
                        let (x, z): (f32, f32) = (at[0] + yaw.sin() * WALL_OUT, at[2] + yaw.cos() * WALL_OUT);
                        if g.and_then(|g| g.floor_near(x, at[1], z, FLOOR_BAND, PERCH_DROP)).is_some() {
                            set_pos(n, [x, q[1], z]);
                            return Fate::Pushed;
                        }
                        return Fate::Upright;
                    }
                    wall_to_floor(n, at, yaw, lift, to, wants, g)
                }
                Mount::Ceiling(yaw) => {
                    set_rot(n, [0.0, yaw, 0.0]);
                    if !on_floor {
                        set_pos(n, [q[0], at[1] - lift.max(CEILING_DROP), q[2]]);
                    }
                    Fate::Upright
                }
            };
        }
    }
    match held {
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
    if let Some(sc) = to.scale {
        if sc.min == sc.max && (sc.min - 1.0).abs() > 1e-6 {
            n.set("Scale", am::floats([sc.min as f32; 3]));
        }
    }
    let fate: Fate = mounted(a, &mut n, from, to, tilts.get(&p.to).copied().unwrap_or(false), d.placement(&p.id).and_then(|x| x.spot.as_ref()), g);
    Ok((n, fate))
}

fn kind<'a>(d: &'a ed::Data, id: &str, g: &str) -> Res<&'a ed::Kind> {
    d.kind(g).ok_or_else(|| E::Msg(format!("enemy write: {id}: the enemy data has no kind {g}")))
}

fn reorients(a: &Nd, p: &Pk, tilts: &Map<String, bool>) -> Res<bool> {
    let d: &ed::Data = ed::data()?;
    let (from, to): (&ed::Kind, &ed::Kind) = (kind(d, &p.id, &p.from)?, kind(d, &p.id, &p.to)?);
    let keep_tilt: bool = tilts.get(&p.to).copied().unwrap_or(false) && !to.anchors.contains(&ed::Anchor::Floor);
    Ok(!from.anchors.contains(&ed::Anchor::Floor) && mount_of(a).is_some() && !clings(to) && !keep_tilt)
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

fn ref_link(src: u64, dst: u64) -> Nd {
    let mut l: Nd = Nd::Map(Vec::new());
    l.set("Dst", Nd::U64(dst));
    l.set("Gyaml", Nd::Str("Reference".to_string()));
    l.set("Name", Nd::Str("Reference".to_string()));
    l.set("Src", Nd::U64(src));
    l
}

fn push_group(root: &mut Nd, k: &str, bh: u64, group: &[u64]) {
    let entry: Nd = Nd::Arr(group.iter().map(|h| Nd::U64(*h)).collect());
    if let Some(v) = root.get_mut(k).and_then(|a| a.as_arr_mut()) {
        if let Some(existing) = v.iter_mut().find_map(|e| e.as_arr_mut().filter(|a| a.contains(&Nd::U64(bh)))) {
            let mut hashes: Vec<u64> = existing.iter().filter_map(|n| if let Nd::U64(x) = n { Some(*x) } else { None }).collect();
            hashes.extend_from_slice(group);
            hashes.sort();
            hashes.dedup();
            *existing = hashes.into_iter().map(Nd::U64).collect();
            return;
        }
        v.push(entry);
    } else {
        root.set(k, Nd::Arr(vec![entry]));
    }
}

fn set_dyn_entry(d: &mut Vec<(String, Nd)>, k: &str, v: Nd) {
    if let Some(e) = d.iter_mut().find(|e| e.0 == k) {
        e.1 = v;
    } else {
        d.push((k.to_string(), v));
    }
}

fn dead_hand_body(body: &mut Nd, rm: Option<i32>) {
    let mut d: Vec<(String, Nd)> = match body.get("Dynamic") {
        Some(Nd::Map(m)) => m.clone(),
        _ => Vec::new(),
    };
    set_dyn_entry(&mut d, "DeadHand_HoldActorCancelSleepFrame", Nd::F32(1800.0));
    set_dyn_entry(&mut d, "DeadHand_IsManageHandNumByLife", Nd::Bool(true));
    set_dyn_entry(&mut d, "DeadHand_RangeOfAppearArea", Nd::F32(enc::APPEAR));
    if let Some(r) = rm {
        set_dyn_entry(&mut d, ROOM, Nd::I32(r));
    }
    d.sort_by(|x, y| x.0.cmp(&y.0));
    body.set("Dynamic", Nd::Map(d));
    body.set("Name", Nd::Str("DeadHand".to_string()));
}

fn dead_hand_attach(body: &mut Nd, bh: u64, at: [f32; 3], yaw: f32, rm: Option<i32>, seen: &mut Map<u64, u32>, rng: &mut Rng) -> (Vec<Nd>, Vec<u64>) {
    dead_hand_body(body, rm);
    let pres: Option<Nd> = body.get("Presence").cloned();
    let ring: am::Frame = am::Frame { at, yaw };
    let spots: [([f32; 3], f32, (&str, Nd)); 4] = [
        ([0.0, 0.0, -enc::RING], 0.0, ("DeadHandHand_IsEnableAppearDelay", Nd::Bool(false))),
        ([0.0, 0.0, enc::RING], std::f32::consts::PI, ("DeadHandHand_AppearOrderNum", Nd::I32(2))),
        ([-enc::RING, 0.0, 0.0], std::f32::consts::FRAC_PI_2, ("DeadHandHand_AppearOrderNum", Nd::I32(3))),
        ([enc::RING, 0.0, 0.0], -std::f32::consts::FRAC_PI_2, ("DeadHandHand_AppearOrderNum", Nd::I32(3))),
    ];
    let mut hands: Vec<Nd> = Vec::new();
    let mut ids: Vec<u64> = Vec::new();
    for (off, face, (k, v)) in spots {
        let hh: u64 = fresh(seen, rng);
        let mut h: Nd = am::actor(enc::FINGERS, hh, ring.point(off), am::euler(0.0, ring.turn(face)));
        let mut hd: Vec<(String, Nd)> = vec![(k.to_string(), v)];
        if let Some(r) = rm {
            hd.push((ROOM.to_string(), Nd::I32(r)));
        }
        hd.sort_by(|x, y| x.0.cmp(&y.0));
        h.set("Dynamic", Nd::Map(hd));
        if let Some(pr) = &pres {
            h.set("Presence", pr.clone());
        }
        hands.push(h);
        ids.push(hh);
    }
    let mut links: Vec<Nd> = match body.get("Links") {
        Some(Nd::Arr(v)) => v.clone(),
        _ => Vec::new(),
    };
    links.extend(ids.iter().map(|i| ref_link(bh, *i)));
    body.set("Links", Nd::Arr(links));
    let mut group: Vec<u64> = Vec::with_capacity(5);
    group.push(bh);
    group.extend(ids);
    group.sort();
    (hands, group)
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
        let mut dead_hands: Map<String, Vec<(Nd, u64, [f32; 3], f32, Option<i32>, String)>> = Map::new();
        for f in fs {
            let (b, id): (Vec<u8>, Option<u32>) = raw(rf, have, f)?;
            let mut y: By = By::parse(&b)?;
            let is_static: bool = f.ends_with(&format!("_Static{EXT}"));
            let Some(acts) = y.root.get_mut("Actors").and_then(|l| l.as_arr_mut()) else {
                continue;
            };
            let mut sw: Vec<Wr> = Vec::new();
            let mut stayed: bool = false;
            let mut extra_actors: Vec<Nd> = Vec::new();
            let mut extra_groups: Vec<(u64, Vec<u64>)> = Vec::new();
            let mut drop_hashes: Vec<u64> = Vec::new();
            let mut swapped_knuckles: Vec<[f32; 3]> = Vec::new();
            let mut swapped_hands: Vec<u64> = Vec::new();
            let mut slots: usize = acts.len();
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
                if !pointed && fate == Fate::Stayed && matches!(mount_of(a), Some(Mount::Wall(_))) {
                    let d: &ed::Data = ed::data()?;
                    let (from, kind_to): (&ed::Kind, &ed::Kind) = (kind(d, &p.id, &p.from)?, kind(d, &p.id, &p.to)?);
                    if !from.anchors.contains(&ed::Anchor::Floor) && !clings(kind_to) && kind_to.anchors.contains(&ed::Anchor::Floor) {
                        notes.push(format!("Enemy randomizer: {map} {:016x}: {}: kept {} on wall mount (no valid floor for {})", p.hash, p.id, p.from, p.to));
                        fates.push((p.id.clone(), fate));
                        done.push(p.id.as_str());
                        continue;
                    }
                }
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
                if origin(&p.to) == enc::HAND && p.from != enc::HAND {
                    let mut at: [f32; 3] = pos(&n).unwrap_or([0.0; 3]);
                    if !pointed && matches!(fate, Fate::Kept | Fate::Stayed) {
                        if let Some(drop) = ed::data()?.placement(&p.id).and_then(|pl| pl.spot.as_ref()).and_then(|sp| sp.floor_drop).filter(|&v| v > 0.0) {
                            at[1] -= drop as f32;
                            set_pos(&mut n, at);
                        }
                    }
                    let yaw: f32 = v3(&n, "Rotate").map_or(0.0, |r| r[1]);
                    let rm: Option<i32> = room(a);
                    if is_static {
                        if slots.saturating_add(4) <= MAX_BANC_ACTORS {
                            slots += 4;
                            let mut rng: Rng = Rng::from_text(&format!("{}|{}", enc::SEED, p.id));
                            let (hands, group): (Vec<Nd>, Vec<u64>) = dead_hand_attach(&mut n, p.hash, at, yaw, rm, &mut seen, &mut rng);
                            extra_actors.extend(hands);
                            extra_groups.push((p.hash, group));
                        } else {
                            dead_hand_body(&mut n, rm);
                        }
                    } else {
                        let into: String = rl::static_of(f, EXT);
                        if into != *f && list.contains(&into) {
                            dead_hands.entry(into).or_default().push((n.clone(), p.hash, at, yaw, rm, p.id.clone()));
                            drop_hashes.push(p.hash);
                        }
                    }
                }
                let orig_pos: Option<[f32; 3]> = if p.from.starts_with("Enemy_IronKnuckle_") && p.from != p.to { pos(a) } else { None };
                let hand_dsts: Vec<u64> = if p.from == enc::HAND && origin(&p.to) != enc::HAND { dead_hand_refs(a, p.hash) } else { Vec::new() };
                *a = n;
                if let Some(kp) = orig_pos {
                    swapped_knuckles.push(kp);
                }
                swapped_hands.extend(hand_dsts);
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
            if !swapped_knuckles.is_empty() {
                let hide: Nd = never_present();
                for a in acts.iter_mut() {
                    let is_chair: bool = a.get("Gyaml").and_then(|v| v.as_str()).is_some_and(|g| g.contains("IronKnuckle_Chair"));
                    if !is_chair {
                        continue;
                    }
                    if let Some(cp) = pos(a) {
                        if swapped_knuckles.iter().any(|kp| {
                            let dx: f32 = cp[0] - kp[0];
                            let dy: f32 = cp[1] - kp[1];
                            let dz: f32 = cp[2] - kp[2];
                            dx * dx + dy * dy + dz * dz < 4.0
                        }) {
                            a.set("Presence", hide.clone());
                        }
                    }
                }
            }
            if !swapped_hands.is_empty() {
                let hide: Nd = never_present();
                for a in acts.iter_mut() {
                    if gy(a) == enc::FINGERS && hof(a).is_some_and(|h| swapped_hands.contains(&h)) {
                        a.set("Presence", hide.clone());
                    }
                }
            }
            if !drop_hashes.is_empty() {
                acts.retain(|a| hof(a).is_none_or(|h| !drop_hashes.contains(&h)));
            }
            let mut handed: bool = false;
            if let Some(queued) = dead_hands.remove(f.as_str()) {
                for (mut body, bh, at, yaw, rm, pid) in queued {
                    if slots.saturating_add(5) <= MAX_BANC_ACTORS {
                        slots += 5;
                        let mut rng: Rng = Rng::from_text(&format!("{}|{pid}", enc::SEED));
                        let (hands, group): (Vec<Nd>, Vec<u64>) = dead_hand_attach(&mut body, bh, at, yaw, rm, &mut seen, &mut rng);
                        extra_actors.push(body);
                        extra_actors.extend(hands);
                        extra_groups.push((bh, group));
                        handed = true;
                    } else if slots.saturating_add(1) <= MAX_BANC_ACTORS {
                        slots += 1;
                        dead_hand_body(&mut body, rm);
                        extra_actors.push(body);
                        handed = true;
                    }
                }
            }
            if !extra_actors.is_empty() {
                acts.extend(extra_actors);
            }
            for (bh, group) in &extra_groups {
                for g in enc::GROUPS {
                    push_group(&mut y.root, g, *bh, group);
                }
            }
            let railed: bool = match rails.remove(f.as_str()) {
                Some(v) => {
                    rl::add(&mut y.root, v);
                    true
                }
                None => false,
            };
            if !sw.is_empty() || stayed || railed || handed {
                let new: Vec<u8> = y.write()?;
                all.push((Ot { path: f.to_string(), old: b.len(), new: new.len(), z: zp::compress_raw(&new, Some(id.unwrap_or(BANC_DICT)))? }, sw));
            }
        }
        if let Some(f) = rails.keys().next() {
            return Err(E::Msg(format!("enemy write: a rail for {f} was never written")));
        }
        if let Some(f) = dead_hands.keys().next() {
            return Err(E::Msg(format!("enemy write: a dead hand for {f} was never written")));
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

fn dead_hand_input_src(a: &Ai, el: usize, name: &str) -> Option<(usize, i16)> {
    let idx: usize = a.find_in(el, 1, name)?;
    let inp: Inp = a.input(1, idx)?;
    if inp.src >= 0 {
        let src: usize = inp.src as usize;
        a.query_pos(src)?;
        Some((src, inp.plug))
    } else {
        None
    }
}

fn dead_hand_actor_node(a: &mut Ai, id: &str, create: Option<(usize, i16)>, delete: Option<(usize, i16)>, respawn: Option<(usize, i16)>) -> Res<usize> {
    let nm: Vec<u8> = a.pool.add(id).to_le_bytes().to_vec();
    let one: Vec<u8> = 1u32.to_le_bytes().to_vec();
    let zero: Vec<u8> = 0u32.to_le_bytes().to_vec();
    let seed: String = format!("{} {id}", enc::SEED);
    let mut s: Sp = Sp::node("ActorLogicSimpleActor", &seed).prop(3, "InstanceName", nm);
    s = match create {
        Some((src, plug)) => s.linked(1, "Logic_Create", src, plug),
        None => s.idle(1, "Logic_Create", one),
    };
    s = match delete {
        Some((src, plug)) => s.linked(1, "Logic_Delete", src, plug),
        None => s.idle(1, "Logic_Delete", zero.clone()),
    };
    s = match respawn {
        Some((src, plug)) => s.linked(1, "RespawnTrigger", src, plug),
        None => s.idle(1, "RespawnTrigger", zero),
    };
    s = s.spare(1, "Dead").spare(1, "Logic_Alive");
    s.role = QUERY;
    let el: usize = a.add_node(&s)?;
    if create.is_some() {
        a.set_bool_default(el, "Logic_Create", true)?;
    }
    Ok(el)
}

fn dead_hand_refs(body: &Nd, bh: u64) -> Vec<u64> {
    let Some(links) = body.get("Links").and_then(|l| l.as_arr()) else {
        return Vec::new();
    };
    let mut out: Vec<u64> = Vec::new();
    for l in links {
        if l.get("Gyaml").and_then(|v| v.as_str()) == Some("Reference")
            && l.get("Src") == Some(&Nd::U64(bh))
            && let Some(Nd::U64(dst)) = l.get("Dst")
        {
            out.push(*dst);
        }
    }
    out
}

fn dead_hand_links(acts: &[Nd], bh: u64) -> Vec<u64> {
    let Some(body) = acts.iter().find(|a| hof(a) == Some(bh) && origin(gy(a)) == enc::HAND) else {
        return Vec::new();
    };
    dead_hand_refs(body, bh)
        .into_iter()
        .filter(|dst| acts.iter().any(|a| hof(a) == Some(*dst) && gy(a) == enc::FINGERS))
        .collect()
}

fn never_present() -> Nd {
    Nd::Map(vec![
        ("FlagName".to_string(), Nd::Str(crate::always::NAME.to_string())),
        ("IsCheckLazy".to_string(), Nd::Bool(false)),
        ("IsNegation".to_string(), Nd::Bool(true)),
    ])
}

fn wire_dead_hand_aigroups(rf: &mut Rf, have: Hv, picks: &[Pk], outs: &mut Vec<Ot>) -> Res<()> {
    let bodies: Vec<u64> = picks.iter().filter(|p| origin(&p.to) == enc::HAND && p.from != enc::HAND).map(|p| p.hash).collect();
    if bodies.is_empty() {
        return Ok(());
    }
    let static_suffix: String = format!("_Static{EXT}");
    let static_idxs: Vec<usize> = outs.iter().enumerate().filter(|(_, o)| o.path.starts_with(BANC) && o.path.ends_with(&static_suffix)).map(|(i, _)| i).collect();
    let mut new_graphs: Vec<Ot> = Vec::new();
    for oi in static_idxs {
        let path: String = outs[oi].path.clone();
        let id: u32 = dict_id(&outs[oi].z).unwrap_or(BANC_DICT);
        let raw_b: Vec<u8> = rf.zs.decompress(&outs[oi].z)?;
        let mut y: By = By::parse(&raw_b)?;
        let hands_by_body: Map<u64, Vec<u64>> = {
            let acts: &[Nd] = y.root.get("Actors").and_then(|v| v.as_arr()).unwrap_or(&[]);
            bodies.iter().filter_map(|&bh| {
                let hs: Vec<u64> = dead_hand_links(acts, bh);
                (!hs.is_empty()).then_some((bh, hs))
            }).collect()
        };
        if hands_by_body.is_empty() {
            continue;
        }
        let Some(groups) = y.root.get_mut("AiGroups").and_then(|v| v.as_arr_mut()) else {
            continue;
        };
        let mut changed: bool = false;
        for ag in groups.iter_mut() {
            let Some(ag_hash) = hof(ag) else {
                continue;
            };
            let Some(logic) = ag.get("Logic").and_then(|v| v.as_str()).map(str::to_string) else {
                continue;
            };
            let Some(stem) = logic.rsplit('/').next() else {
                continue;
            };
            let matches: Vec<(u64, String, Vec<u64>)> = ag
                .get("References")
                .and_then(|v| v.as_arr())
                .unwrap_or(&[])
                .iter()
                .filter_map(|r| {
                    let Nd::U64(h) = r.get("Reference")? else {
                        return None;
                    };
                    let hs: &Vec<u64> = hands_by_body.get(h)?;
                    let rid: String = r.get("Id").and_then(|v| v.as_str())?.to_string();
                    Some((*h, rid, hs.clone()))
                })
                .collect();
            if matches.is_empty() {
                continue;
            }
            let src_path: String = format!("Logic/{stem}b");
            let src_raw: Vec<u8> = if let Some(o) = outs.iter().find(|o| o.path == src_path) {
                o.z.clone()
            } else if let Some(b) = have(&src_path) {
                b
            } else if let Some(b) = rf.read_opt(&src_path)? {
                b
            } else {
                continue;
            };
            let mut a: Ai = Ai::parse(&src_raw)?;
            let mut added_refs: Vec<Nd> = Vec::new();
            for (bh, body_id, hs) in &matches {
                let Some(body_el) = (0..a.els.len()).find(|&i| a.prop_str(i, "InstanceName") == Some(body_id.as_str())) else {
                    continue;
                };
                let create: Option<(usize, i16)> = dead_hand_input_src(&a, body_el, "Logic_Create");
                let delete: Option<(usize, i16)> = dead_hand_input_src(&a, body_el, "Logic_Delete");
                let respawn: Option<(usize, i16)> = dead_hand_input_src(&a, body_el, "RespawnTrigger");
                if create.is_none() && delete.is_none() && respawn.is_none() {
                    continue;
                }
                for (idx, &hh) in hs.iter().enumerate() {
                    let hid: String = format!("Enemy_DeadHand_Hand_{:08x}_{idx}", *bh as u32);
                    dead_hand_actor_node(&mut a, &hid, create, delete, respawn)?;
                    added_refs.push(am::link(&hid, hh));
                }
            }
            if added_refs.is_empty() {
                continue;
            }
            let tag: u32 = m32(format!("ootrr deadhand {path} {ag_hash:016x}").as_bytes(), 0);
            let mod_name: String = format!("Ootrr_DeadHand_{tag:08x}");
            let new_logic: String = format!("Logic/Module/{mod_name}/{mod_name}.logic.module.ain");
            let new_ainb: String = format!("Logic/{mod_name}.logic.module.ainb");
            retitle(&mut a, &format!("{mod_name}.logic.module"));
            let bad: Vec<String> = audit(&a);
            if !bad.is_empty() {
                return Err(E::Msg(format!("enemy write: {new_ainb}: {}", bad.join("; "))));
            }
            let written: Vec<u8> = a.write()?;
            let new_len: usize = written.len();
            new_graphs.push(Ot { path: new_ainb, old: 0, new: new_len, z: written });
            ag.set("Logic", Nd::Str(new_logic));
            if let Some(refs) = ag.get_mut("References").and_then(|v| v.as_arr_mut()) {
                refs.extend(added_refs);
            }
            changed = true;
        }
        if changed {
            let next_raw: Vec<u8> = y.write()?;
            let old_len: usize = outs[oi].old;
            outs[oi] = Ot { path, old: old_len, new: next_raw.len(), z: zp::compress_raw(&next_raw, Some(id))? };
        }
    }
    outs.extend(new_graphs);
    Ok(())
}

pub fn write_forced(rf: &mut Rf, have: Hv, picks: &[Pk], forced: &[En]) -> Res<Written> {
    let (mut all, linked, fates, points): Done = staged_with(rf, have, picks, forced)?;
    msf::attach(rf, picks, &mut all)?;
    let mut outs: Vec<Ot> = sc::fix(rf, have, all)?;
    outs.extend(smb::fix(rf, have, picks)?);
    let _: usize = dl::apply(rf, have, picks, &mut outs)?;
    wire_dead_hand_aigroups(rf, have, picks, &mut outs)?;
    let woke: bool = picks.iter().any(|p| p.to == hd::wake_kind());
    if woke && !outs.iter().any(|o| o.path == wk::PACK) && !wk::done(rf, have)? {
        outs.extend(wk::stage(rf, have)?);
    }
    anf::attach_banc_forced(rf, picks, forced, &mut outs)?;
    fdf::attach_banc_forced(rf, picks, forced, &mut outs)?;
    mlf::attach_banc_forced(rf, picks, forced, &mut outs)?;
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Put {
    pub id: String,
    pub file: String,
    pub hashes: Vec<u64>,
}

fn needs_wake(kind: &str) -> bool {
    kind == hd::wake_kind() || cp::base_of(kind) == Some(hd::wake_kind()) || cp::knuckles::base_of(kind).is_some()
}

pub fn write_extras(rf: &mut Rf, have: Hv, adds: &[Ad]) -> Res<Vec<Ot>> {
    Ok(write_extras_put(rf, have, adds)?.0)
}

pub fn write_extras_with_notes(rf: &mut Rf, have: Hv, adds: &[Ad], notes: &mut Vec<String>) -> Res<(Vec<Ot>, usize)> {
    let (outs, _, placed): (Vec<Ot>, Vec<Put>, usize) = write_extras_put_with_notes(rf, have, adds, notes)?;
    Ok((outs, placed))
}

pub fn write_extras_put(rf: &mut Rf, have: Hv, adds: &[Ad]) -> Res<(Vec<Ot>, Vec<Put>)> {
    let mut notes: Vec<String> = Vec::new();
    let (outs, puts, _): (Vec<Ot>, Vec<Put>, usize) = write_extras_put_with_notes(rf, have, adds, &mut notes)?;
    Ok((outs, puts))
}

pub fn write_extras_put_with_notes(rf: &mut Rf, have: Hv, adds: &[Ad], notes: &mut Vec<String>) -> Res<(Vec<Ot>, Vec<Put>, usize)> {
    let mut puts: Vec<Put> = Vec::new();
    if adds.is_empty() {
        return Ok((Vec::new(), puts, 0));
    }
    let mut outs: Vec<Ot> = Vec::new();
    let has_ambush: bool = adds.iter().any(|a| a.behavior.as_deref() == Some("zora_ambush"));
    if has_ambush {
        outs.extend(am::stage(rf, have)?);
    }
    let live: Vec<&Ad> = adds.iter().filter(|a| a.behavior.as_deref() != Some("zora_ambush")).collect();
    if live.is_empty() {
        return Ok((outs, puts, adds.len()));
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
    let mut total_skipped: usize = 0;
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
            let mut skipped: usize = 0;
            for a in here {
                let beh: Option<&str> = a.behavior.as_deref();
                let cost: usize = spawn_slots(&a.kind) + usize::from(beh == Some("mad_scrub_leaf") && a.kind != msf::KIND);
                if slots.saturating_add(cost) > MAX_BANC_ACTORS {
                    skipped += 1;
                    continue;
                }
                slots += cost;
                let at: [f32; 3] = [a.pos[0] as f32, a.pos[1] as f32, a.pos[2] as f32];
                let yaw: f32 = a.rot_y as f32;
                if origin(&a.kind) == enc::HAND {
                    let bh: u64 = fresh(&mut seen, &mut rng);
                    let rm: Option<i32> = a.room.map(|r| r as i32);
                    let mut body: Nd = am::actor(&a.kind, bh, at, [0.0; 3]);
                    body.set("Dynamic", Nd::Map(vec![("Drop__DropTable".to_string(), Nd::Str("None".to_string()))]));
                    let (hands, group): (Vec<Nd>, Vec<u64>) = dead_hand_attach(&mut body, bh, at, yaw, rm, &mut seen, &mut rng);
                    let acts: &mut Vec<Nd> = am::list(&mut y, "Actors")?;
                    acts.push(body);
                    acts.extend(hands);
                    for g in enc::GROUPS {
                        push_group(&mut y.root, g, bh, &group);
                    }
                    puts.push(Put { id: a.id.clone(), file: f.to_string(), hashes: group });
                    continue;
                }
                let h: u64 = fresh(&mut seen, &mut rng);
                let mut n: Nd = am::actor(&a.kind, h, at, am::euler(0.0, yaw));
                let mut dyn_m: Vec<(String, Nd)> = sh.get(&a.kind).cloned().unwrap_or_default().into_iter().filter(|e| e.0 != ROOM).collect();
                if let Some(rm) = a.room {
                    dyn_m.push((ROOM.to_string(), Nd::I32(rm as i32)));
                }
                if needs_wake(&a.kind) && !dyn_m.iter().any(|e| e.0 == wk::KEY) {
                    dyn_m.push((wk::KEY.to_string(), Nd::Bool(true)));
                }
                if !dyn_m.is_empty() {
                    dyn_m.sort_by(|x, y| x.0.cmp(&y.0));
                    n.set("Dynamic", Nd::Map(dyn_m));
                }
                let k_scale: Option<f64> = ed::data().ok().and_then(|d| d.kind(&a.kind)).and_then(|k| k.scale).filter(|s| s.min == s.max && (s.min - 1.0).abs() > 1e-6).map(|s| s.min);
                if let Some(sc) = a.scale.or(k_scale) {
                    n.set("Scale", am::floats([sc as f32; 3]));
                }
                if beh == Some("temple_beamos") {
                    n.set("Presence", presence(enc::FIRST_ADULT));
                    set_dyn_bool(&mut n, bm::STATUE_KEY);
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
                puts.push(Put { id: a.id.clone(), file: f.to_string(), hashes: vec![h] });
                if beh == Some("mad_scrub_leaf") || a.kind == msf::KIND {
                    let lh: u64 = fresh(&mut seen, &mut rng);
                    let sc: Option<[f32; 3]> = a.scale.map(|v| [v as f32; 3]);
                    am::list(&mut y, "Actors")?.push(msf::leaf_node(h, lh, at, am::euler(0.0, yaw), sc));
                }
            }
            if skipped > 0 {
                total_skipped += skipped;
                let word: &str = if skipped == 1 { "extra" } else { "extras" };
                notes.push(format!("More enemies: {skipped} {word} skipped in {stem} due to the actor limit."));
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
    let woke: bool = live.iter().any(|a| needs_wake(&a.kind));
    if woke && !outs.iter().any(|o| o.path == wk::PACK) && !wk::done(rf, have)? {
        outs.extend(wk::stage(rf, have)?);
    }
    anf::attach_banc_extras(rf, &live, &mut outs)?;
    fdf::attach_banc_extras(rf, &live, &mut outs)?;
    mlf::attach_banc_extras(rf, &live, &mut outs)?;
    Ok((outs, puts, adds.len().saturating_sub(total_skipped)))
}

pub fn drown_packs() -> Vec<String> {
    DROWN_KINDS.iter().map(|k| pack(k)).collect()
}

pub fn clear_drown_bgyml(raw: &[u8]) -> Res<Option<Vec<u8>>> {
    let mut y: By = By::parse(raw)?;
    let Some(sec) = y.root.get_mut(INT_KEY) else {
        return Ok(None);
    };
    if sec.get(DROWN_KEY) != Some(&Nd::Bool(true)) {
        return Ok(None);
    }
    sec.set(DROWN_KEY, Nd::Bool(false));
    let out: Vec<u8> = y.write()?;
    if out.len() != raw.len() {
        return Err(E::Format("enemy write: InterruptSeqParam changed byte length"));
    }
    if By::parse(&out)?.root != y.root {
        return Err(E::Format("enemy write: InterruptSeqParam did not read back"));
    }
    Ok(Some(out))
}

pub fn clear_drown_pack(raw_pack: &[u8]) -> Res<Option<Vec<u8>>> {
    let mut es: Vec<crate::sarc::Entry> = crate::sarc::parse(raw_pack)?;
    let mut hit: bool = false;
    for e in &mut es {
        if e.name.starts_with(INT_DIR) && e.name.ends_with(INT_EXT) {
            if let Some(next) = clear_drown_bgyml(&e.data)? {
                e.data = next;
                hit = true;
            }
        }
    }
    if !hit {
        return Ok(None);
    }
    Ok(Some(crate::sarc::write(&es)?))
}

pub fn stage_drown(rf: &mut Rf, have: Hv) -> Res<Vec<Ot>> {
    let mut outs: Vec<Ot> = Vec::new();
    for path in drown_packs() {
        let (b, id): (Vec<u8>, Option<u32>) = raw(rf, have, &path)?;
        let Some(next) = clear_drown_pack(&b)? else {
            continue;
        };
        outs.push(Ot { path, old: b.len(), new: next.len(), z: zp::compress_raw(&next, id)? });
    }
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
                    let hidden_chair: bool = gy(a).contains("IronKnuckle_Chair") && a.get("Presence") == Some(&never_present());
                    if !was.contains(a) && !mine && !hidden_chair && gy(a) != "Area" && gy(a) != enc::LEAF && gy(a) != anf::ANCHOR && gy(a) != enc::FINGERS {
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
        assert!(
            w.outs.iter().all(|o| {
                o.path.ends_with(EXT)
                    || o.path == "Logic/ForestTemple_Level_Room_06_Prefab_61dc.logic.module.ainb"
                    || o.path == "Logic/BottomOfTheWell_Level_Room_03Prefab_c5fb.logic.module.ainb"
            }),
            "no pack or unexpected graph without a Wallmaster or a knight: {:?}",
            w.outs.iter().map(|o| o.path.as_str()).collect::<Vec<&str>>()
        );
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
        assert_eq!(mounted(&side, &mut n, kee, stal, false, None, None), Fate::Stayed);
        assert_eq!((rot(&n), pos(&n)), (rot(&side), pos(&side)));
        let quad = |lo_x: f32, hi_x: f32, lo_z: f32, hi_z: f32, y_lo: f32, y_hi: f32| ground::Mesh {
            verts: vec![[lo_x, y_lo, lo_z], [hi_x, y_lo, lo_z], [hi_x, y_hi, hi_z], [lo_x, y_hi, hi_z]],
            faces: vec![vec![0, 1, 2, 3]],
            open: vec![vec![true; 4]],
            next: vec![vec![-1; 4]],
        };
        let flat_g: Gr = Gr::build(&[quad(5.0, 15.0, 25.0, 35.0, 3.5, 3.5)]);
        let mut pushed_n: Nd = generic(&side, "Enemy_Stalfos", &[]);
        assert_eq!(mounted(&side, &mut pushed_n, kee, stal, false, None, Some(&flat_g)), Fate::Pushed);
        let rp: Vec<f32> = rot(&pushed_n).unwrap();
        assert!(rp[0] == 0.0 && rp[2] == 0.0 && (rp[1].abs() - std::f32::consts::PI).abs() < 1e-4, "{rp:?}");
        let ap: [f32; 3] = at(&pushed_n);
        assert!((ap[0] - 10.0).abs() < 1e-4 && (ap[1] - (3.5 + stal.ground_lift.unwrap_or(0.0) as f32)).abs() < 1e-4 && (ap[2] - (30.0 - WALL_OUT)).abs() < 1e-4, "{ap:?}");
        let near_only: Gr = Gr::build(&[quad(9.0, 15.0, 30.5, 36.5, 4.0, 4.0)]);
        let near_spot: ed::Spot = ed::Spot {
            offers: Vec::new(),
            floor_drop: None,
            water_depth: None,
            nearest_open: Some(ed::Open { pos: [12.0, 4.0, 32.0], anchor: ed::Anchor::Floor, distance: 3.0, space: ed::Space { clear_radius: Some(1.5), headroom: Some(3.0) } }),
            has_voids: None,
            offers_from: "region".to_string(),
            water_near: None,
        };
        let mut opened_n: Nd = generic(&side, "Enemy_Stalfos", &[]);
        assert_eq!(mounted(&side, &mut opened_n, kee, stal, false, Some(&near_spot), Some(&near_only)), Fate::Opened);
        let ao: [f32; 3] = at(&opened_n);
        assert!((ao[0] - 12.0).abs() < 1e-4 && (ao[1] - (4.0 + stal.ground_lift.unwrap_or(0.0) as f32)).abs() < 1e-4 && (ao[2] - 32.0).abs() < 1e-4, "{ao:?}");
        let steep_g: Gr = Gr::build(&[quad(5.0, 15.0, 25.0, 35.0, 0.0, 8.0)]);
        let mut steep_n: Nd = generic(&side, "Enemy_Stalfos", &[]);
        assert_eq!(mounted(&side, &mut steep_n, kee, stal, false, None, Some(&steep_g)), Fate::Stayed);
        let narrow_g: Gr = Gr::build(&[quad(9.7, 10.3, 25.0, 35.0, 3.5, 3.5)]);
        let mut narrow_n: Nd = generic(&side, "Enemy_Stalfos", &[]);
        assert_eq!(mounted(&side, &mut narrow_n, kee, stal, false, None, Some(&narrow_g)), Fate::Stayed);
        let roof_g: Gr = Gr::build(&[quad(5.0, 15.0, 25.0, 35.0, 3.5, 3.5), quad(5.0, 15.0, 25.0, 35.0, 6.5, 6.5)]);
        let mut roof_n: Nd = generic(&side, "Enemy_Stalfos", &[]);
        assert_eq!(mounted(&side, &mut roof_n, kee, stal, false, None, Some(&roof_g)), Fate::Stayed);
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
        let (mut tilted_n, mut upright, mut pushed, mut opened, mut stayed, mut plain, mut ceil): (usize, usize, usize, usize, usize, usize, usize) = (0, 0, 0, 0, 0, 0, 0);
        let mut by_kind: Tree<String, (usize, usize)> = Tree::new();
        for p in &picks {
            let all: &Vec<Nd> = maps.entry(p.map.clone()).or_insert_with(|| actors_of(&mut rf, &p.map));
            let old: Nd = all.iter().find(|a| hof(a) == Some(p.hash)).unwrap().clone();
            let fate: Fate = w.fates.iter().find(|f| f.0 == p.id).unwrap().1;
            let hits: Vec<Nd> = found(&mut rf, &w.outs, p);
            let new: Nd = match hits.into_iter().next() {
                Some(n) => n,
                None => {
                    assert_eq!(fate, Fate::Stayed, "{}", p.id);
                    old.clone()
                }
            };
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
            let (a, b): ([f32; 3], [f32; 3]) = (at(&old), at(&new));
            match m {
                Mount::Wall(_) => {
                    if fate == Fate::Stayed {
                        stayed += 1;
                        assert_eq!(new, old, "{}", p.id);
                        continue;
                    }
                    let r: Vec<f32> = rot(&new).unwrap();
                    assert!(r[0] == 0.0 && r[2] == 0.0 && r[1].is_finite(), "{}: {r:?}", p.id);
                    assert!(up_of([r[0], r[1], r[2]])[1] > 0.999, "{}: {r:?}", p.id);
                    if fate == Fate::Pushed {
                        let stem: String = w.outs.iter().filter(|o| o.path.ends_with(EXT) && in_file(&p.id, &o.path)).find_map(|o| hd::map_of(&o.path).filter(|_| o.path.starts_with(&format!("{BANC}{}/", p.map)))).unwrap();
                        let g: Gr = ground::load(&mut rf, &stem).unwrap().unwrap();
                        pushed += 1;
                        assert!(wall_floor(&g, b[0], a[1], b[2], FLOOR_BAND, PERCH_DROP, d.kind(to).unwrap()).is_some(), "{}: invalid wall floor under {b:?}", p.id);
                        assert!(((b[0] - a[0]).hypot(b[2] - a[2]) - WALL_OUT).abs() < 1e-3, "{}: {a:?} -> {b:?}", p.id);
                    } else {
                        assert_eq!(fate, Fate::Opened, "{}", p.id);
                        opened += 1;
                        let o: ed::Open = d.placement(&p.id).and_then(|x| x.spot.as_ref()).and_then(|s| s.nearest_open).unwrap();
                        assert_eq!(o.anchor, ed::Anchor::Floor, "{}", p.id);
                        assert!((b[0] - o.pos[0] as f32).abs() < 1e-3 && (b[2] - o.pos[2] as f32).abs() < 1e-3, "{}: did not land on nearest_open {b:?}", p.id);
                    }
                }
                Mount::Ceiling(_) => {
                    let r: Vec<f32> = rot(&new).unwrap();
                    assert!(r[0] == 0.0 && r[2] == 0.0 && r[1].is_finite(), "{}: {r:?}", p.id);
                    assert!(up_of([r[0], r[1], r[2]])[1] > 0.999, "{}: {r:?}", p.id);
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
        println!("{} places of kinds with no floor anchor, {tilted_n} mounted ({pushed} pushed out onto floor, {opened} opened to nearest floor, {stayed} un-groundable walls kept, {upright} upright in place of which {ceil} ceiling), {plain} not mounted, per kind (places, mounted): {by_kind:?}", picks.len());
        assert!(tilted_n > 0 && pushed > 0 && upright == ceil);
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
        let mut adds: Vec<Ad> = plan::extras("seed", Mix::Vanilla, 900, d).unwrap();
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
        assert_eq!(spawn_slots("Enemy_C_BeamosLongRange"), 2);
        assert_eq!(spawn_slots("Enemy_Wolfos"), 1);
    }

    #[test]
    fn tilted_floor_actor_is_uprighted_without_wall_or_ceiling_shift() {
        let d: &ed::Data = ed::data().unwrap();
        let tail: &ed::Kind = d.kind("Enemy_Tailpasaran").unwrap();
        let egg: &ed::Kind = d.kind("Enemy_Gohma_Egg").unwrap();
        let stal: &ed::Kind = d.kind("Enemy_Stalfos").unwrap();
        assert!(tail.anchors.contains(&ed::Anchor::Floor));
        assert!(egg.anchors.contains(&ed::Anchor::Floor));
        let pitched: Nd = Nd::Map(vec![
            ("Gyaml".to_string(), Nd::Str("Enemy_Tailpasaran".to_string())),
            ("Hash".to_string(), Nd::U64(42)),
            ("Rotate".to_string(), Nd::Arr(vec![Nd::F32(-std::f32::consts::FRAC_PI_2), Nd::F32(0.0), Nd::F32(0.0)])),
            ("Translate".to_string(), Nd::Arr(vec![Nd::F32(10.0), Nd::F32(5.0), Nd::F32(30.0)])),
        ]);
        let Some(Mount::Wall(yaw)) = mount_of(&pitched) else {
            panic!("expected wall mount for -PI/2 pitched actor");
        };
        let mut n: Nd = generic(&pitched, "Enemy_Stalfos", &[]);
        assert_eq!(mounted(&pitched, &mut n, tail, stal, false, None, None), Fate::Upright);
        let r: Vec<f32> = rot(&n).unwrap();
        assert_eq!(r[0], 0.0);
        assert_eq!(r[2], 0.0);
        assert!((r[1] - yaw).abs() < 1e-4, "{r:?} vs {yaw}");
        assert_eq!(at(&n), [10.0, 5.0, 30.0]);
        let inverted: Nd = Nd::Map(vec![
            ("Gyaml".to_string(), Nd::Str("Enemy_Gohma_Egg".to_string())),
            ("Hash".to_string(), Nd::U64(43)),
            ("Rotate".to_string(), Nd::Arr(vec![Nd::F32(std::f32::consts::PI), Nd::F32(0.5), Nd::F32(0.0)])),
            ("Translate".to_string(), Nd::Arr(vec![Nd::F32(1.0), Nd::F32(2.0), Nd::F32(3.0)])),
        ]);
        assert!(matches!(mount_of(&inverted), Some(Mount::Ceiling(_))));
        let mut m: Nd = generic(&inverted, "Enemy_Stalfos", &[]);
        assert_eq!(mounted(&inverted, &mut m, egg, stal, false, None, None), Fate::Upright);
        assert_eq!(rot(&m).map(|x| (x[0], x[2])), Some((0.0, 0.0)));
        assert_eq!(at(&m), [1.0, 2.0, 3.0]);
        let kee: &ed::Kind = d.kind("Enemy_Keese").unwrap();
        let fke: &ed::Kind = d.kind("Enemy_Keese_Fire").unwrap();
        let mut egg_to_tail: Nd = generic(&inverted, "Enemy_Tailpasaran", &[]);
        assert_eq!(mounted(&inverted, &mut egg_to_tail, egg, tail, true, None, None), Fate::Upright);
        assert_eq!(rot(&egg_to_tail).map(|x| (x[0], x[2])), Some((0.0, 0.0)));
        assert_eq!(at(&egg_to_tail), [1.0, 2.0, 3.0]);
        let mut tail_to_egg: Nd = generic(&pitched, "Enemy_Gohma_Egg", &[]);
        assert_eq!(mounted(&pitched, &mut tail_to_egg, tail, egg, true, None, None), Fate::Upright);
        assert_eq!(rot(&tail_to_egg).map(|x| (x[0], x[2])), Some((0.0, 0.0)));
        assert_eq!(at(&tail_to_egg), [10.0, 5.0, 30.0]);
        let mut tail_to_kee: Nd = generic(&pitched, "Enemy_Keese", &[]);
        assert_eq!(mounted(&pitched, &mut tail_to_kee, tail, kee, true, None, None), Fate::Upright);
        assert_eq!(rot(&tail_to_kee).map(|x| (x[0], x[2])), Some((0.0, 0.0)));
        assert_eq!(at(&tail_to_kee), [10.0, 5.0, 30.0]);
        let mut tail_same: Nd = generic(&pitched, "Enemy_Tailpasaran", &[]);
        assert_eq!(mounted(&pitched, &mut tail_same, tail, tail, true, None, None), Fate::Kept);
        assert_eq!(rot(&tail_same), rot(&pitched));
        let side: Nd = keese([-std::f32::consts::FRAC_PI_2, 0.0, std::f32::consts::PI]);
        let mut wall_to_tail: Nd = generic(&side, "Enemy_Tailpasaran", &[]);
        assert_eq!(mounted(&side, &mut wall_to_tail, kee, tail, true, None, None), Fate::Stayed);
        assert_eq!(rot(&wall_to_tail), rot(&side));
        let mut wall_to_egg: Nd = generic(&side, "Enemy_Gohma_Egg", &[]);
        assert_eq!(mounted(&side, &mut wall_to_egg, kee, egg, true, None, None), Fate::Stayed);
        assert_eq!(rot(&wall_to_egg), rot(&side));
        let mut wall_to_fke: Nd = generic(&side, "Enemy_Keese_Fire", &[]);
        assert_eq!(mounted(&side, &mut wall_to_fke, kee, fke, true, None, None), Fate::Kept);
        assert_eq!(rot(&wall_to_fke), rot(&side));
        let tilts_map: Map<String, bool> = Map::from([
            ("Enemy_Tailpasaran".to_string(), true),
            ("Enemy_Gohma_Egg".to_string(), true),
            ("Enemy_Keese_Fire".to_string(), true),
        ]);
        let pk_tail: Pk = Pk { id: "t1".to_string(), map: "M".to_string(), hash: 9, from: "Enemy_Keese".to_string(), to: "Enemy_Tailpasaran".to_string() };
        let pk_egg: Pk = Pk { id: "t2".to_string(), map: "M".to_string(), hash: 9, from: "Enemy_Keese".to_string(), to: "Enemy_Gohma_Egg".to_string() };
        let pk_fke: Pk = Pk { id: "t3".to_string(), map: "M".to_string(), hash: 9, from: "Enemy_Keese".to_string(), to: "Enemy_Keese_Fire".to_string() };
        assert!(reorients(&side, &pk_tail, &tilts_map).unwrap());
        assert!(reorients(&side, &pk_egg, &tilts_map).unwrap());
        assert!(!reorients(&side, &pk_fke, &tilts_map).unwrap());
    }

    #[test]
    fn dead_hand_attach_preserves_hash_room_carry_and_builds_four_linked_hands() {
        let bh: u64 = 0x1111_2222_3333_4444;
        let pres: Nd = presence("Test_Flag");
        let mut body: Nd = Nd::Map(vec![
            ("Dynamic".to_string(), Nd::Map(vec![(ROOM.to_string(), Nd::I32(7)), ("Drop__DropTable".to_string(), Nd::Str("Keep".to_string()))])),
            ("Gyaml".to_string(), Nd::Str(enc::HAND.to_string())),
            ("Hash".to_string(), Nd::U64(bh)),
            ("Presence".to_string(), pres.clone()),
            ("Translate".to_string(), Nd::Arr(vec![Nd::F32(5.0), Nd::F32(1.0), Nd::F32(-2.0)])),
        ]);
        let mut seen: Map<u64, u32> = Map::from([(bh, 1)]);
        let mut rng: Rng = Rng::from_text("dead-hand-unit-test");
        let (hands, group): (Vec<Nd>, Vec<u64>) = dead_hand_attach(&mut body, bh, [5.0, 1.0, -2.0], 0.0, Some(7), &mut seen, &mut rng);
        assert_eq!(hof(&body), Some(bh));
        assert_eq!(body.get("Name").and_then(|v| v.as_str()), Some("DeadHand"));
        assert_eq!(room(&body), Some(7));
        let bd: &Nd = body.get("Dynamic").unwrap();
        assert_eq!(bd.get("Drop__DropTable").and_then(|v| v.as_str()), Some("Keep"));
        assert_eq!(bd.get("DeadHand_HoldActorCancelSleepFrame"), Some(&Nd::F32(1800.0)));
        assert_eq!(bd.get("DeadHand_IsManageHandNumByLife"), Some(&Nd::Bool(true)));
        assert_eq!(bd.get("DeadHand_RangeOfAppearArea"), Some(&Nd::F32(enc::APPEAR)));
        assert_eq!(hands.len(), 4);
        let links: &[Nd] = body.get("Links").and_then(|l| l.as_arr()).unwrap();
        assert_eq!(links.len(), 4);
        let mut hand_ids: Vec<u64> = Vec::new();
        for (i, h) in hands.iter().enumerate() {
            assert_eq!(gy(h), enc::FINGERS);
            assert_eq!(room(h), Some(7));
            assert_eq!(h.get("Presence"), Some(&pres));
            let hh: u64 = hof(h).unwrap();
            assert_ne!(hh, bh);
            hand_ids.push(hh);
            assert_eq!(links[i].get("Gyaml").and_then(|v| v.as_str()), Some("Reference"));
            assert_eq!(links[i].get("Src"), Some(&Nd::U64(bh)));
            assert_eq!(links[i].get("Dst"), Some(&Nd::U64(hh)));
        }
        assert_eq!(hands[0].get("Dynamic").and_then(|d| d.get("DeadHandHand_IsEnableAppearDelay")), Some(&Nd::Bool(false)));
        assert_eq!(hands[1].get("Dynamic").and_then(|d| d.get("DeadHandHand_AppearOrderNum")), Some(&Nd::I32(2)));
        assert_eq!(hands[2].get("Dynamic").and_then(|d| d.get("DeadHandHand_AppearOrderNum")), Some(&Nd::I32(3)));
        assert_eq!(hands[3].get("Dynamic").and_then(|d| d.get("DeadHandHand_AppearOrderNum")), Some(&Nd::I32(3)));
        let mut expected: Vec<u64> = vec![bh];
        expected.extend(&hand_ids);
        expected.sort();
        assert_eq!(group, expected);
    }

    #[test]
    fn push_group_merges_dead_hand_into_existing_static_groups() {
        let bh: u64 = 0x2222_0000_0000_0001;
        let partner: u64 = 0x2222_0000_0000_0099;
        let other_a: u64 = 0x9999_0000_0000_0001;
        let other_b: u64 = 0x9999_0000_0000_0002;
        let mut body: Nd = Nd::Map(vec![
            ("Gyaml".to_string(), Nd::Str(enc::HAND.to_string())),
            ("Hash".to_string(), Nd::U64(bh)),
            ("Translate".to_string(), Nd::Arr(vec![Nd::F32(0.0), Nd::F32(0.0), Nd::F32(0.0)])),
        ]);
        let mut seen: Map<u64, u32> = Map::from([(bh, 1), (partner, 1), (other_a, 1), (other_b, 1)]);
        let mut rng: Rng = Rng::from_text("dead-hand-merge-test");
        let (hands, group): (Vec<Nd>, Vec<u64>) = dead_hand_attach(&mut body, bh, [0.0, 0.0, 0.0], 0.0, Some(3), &mut seen, &mut rng);
        let hand_ids: Vec<u64> = hands.iter().filter_map(hof).collect();
        assert_eq!(hand_ids.len(), 4);
        let mut root: Nd = Nd::Map(Vec::new());
        for g in enc::GROUPS {
            root.set(
                g,
                Nd::Arr(vec![
                    Nd::Arr(vec![Nd::U64(other_a), Nd::U64(other_b)]),
                    Nd::Arr(vec![Nd::U64(bh), Nd::U64(partner)]),
                ]),
            );
            push_group(&mut root, g, bh, &group);
        }
        let mut want: Vec<u64> = vec![bh, partner];
        want.extend(&hand_ids);
        want.sort();
        let want_nd: Vec<Nd> = want.iter().map(|h| Nd::U64(*h)).collect();
        for g in enc::GROUPS {
            let list: &[Nd] = root.get(g).and_then(|v| v.as_arr()).unwrap();
            assert_eq!(list.len(), 2, "{g} should merge instead of appending a second group");
            let matches: Vec<&[Nd]> = list.iter().filter_map(|e| e.as_arr()).filter(|a| a.contains(&Nd::U64(bh))).collect();
            assert_eq!(matches.len(), 1, "{g} must contain bh in exactly one group");
            assert_eq!(matches[0], want_nd.as_slice(), "{g} merged group must contain partner, bh, and all 4 hands sorted");
            assert_eq!(list[0], Nd::Arr(vec![Nd::U64(other_a), Nd::U64(other_b)]));
        }
        let fresh_bh: u64 = 0x3333_0000_0000_0001;
        let fresh_group: Vec<u64> = vec![fresh_bh, 0x3333_0000_0000_0002, 0x3333_0000_0000_0003, 0x3333_0000_0000_0004, 0x3333_0000_0000_0005];
        for g in enc::GROUPS {
            push_group(&mut root, g, fresh_bh, &fresh_group);
            let list: &[Nd] = root.get(g).and_then(|v| v.as_arr()).unwrap();
            assert_eq!(list.len(), 3, "{g} should append a new group when bh is absent");
        }
    }

    #[test]
    fn swapping_a_dungeon_enemy_to_dead_hand_attaches_four_hands_and_leaves_ai_groups_untouched() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let pl: &ed::Placement = d
            .placements
            .iter()
            .find(|p| p.scope == ed::Scope::Enemy && p.source == Src::Vanilla && p.can_be_swapped && p.room.is_some() && p.kind != enc::HAND && !p.id.contains('/'))
            .unwrap();
        let pick: Pk = pick_of(&pl.id, enc::HAND);
        let (all, _, _, _): Done = staged_with(&mut rf, &none, std::slice::from_ref(&pick), &[]).unwrap();
        let out: &Ot = all.iter().map(|x| &x.0).find(|o| o.path.ends_with(&format!("_Static{EXT}"))).expect("static map output");
        let old: By = rf.read_byml(&out.path).unwrap();
        let new: By = By::parse(&rf.zs.decompress(&out.z).unwrap()).unwrap();
        let acts: &[Nd] = new.root.get("Actors").and_then(|l| l.as_arr()).unwrap();
        let body: &Nd = acts.iter().find(|a| hof(a) == Some(pick.hash)).unwrap();
        assert_eq!(gy(body), enc::HAND);
        assert_eq!(hof(body), Some(pick.hash));
        assert_eq!(body.get("Name").and_then(|v| v.as_str()), Some("DeadHand"));
        assert_eq!(room(body), pl.room.map(|r| r as i32));
        let links: Vec<&Nd> = body.get("Links").and_then(|l| l.as_arr()).unwrap().iter().filter(|l| l.get("Gyaml").and_then(|v| v.as_str()) == Some("Reference") && l.get("Src") == Some(&Nd::U64(pick.hash))).collect();
        assert_eq!(links.len(), 4);
        let mut group: Vec<u64> = vec![pick.hash];
        for l in &links {
            let Some(Nd::U64(hh)) = l.get("Dst") else {
                panic!("missing Dst u64 on Reference link");
            };
            let h: &Nd = acts.iter().find(|a| hof(a) == Some(*hh)).expect("hand actor in _Static");
            assert_eq!(gy(h), enc::FINGERS);
            assert_eq!(room(h), pl.room.map(|r| r as i32));
            group.push(*hh);
        }
        group.sort();
        let want_group: Nd = Nd::Arr(group.iter().map(|h| Nd::U64(*h)).collect());
        for g in enc::GROUPS {
            let list: &[Nd] = new.root.get(g).and_then(|v| v.as_arr()).unwrap();
            assert!(list.contains(&want_group), "{g} missing sorted 5-hash Dead Hand group");
        }
        assert_eq!(old.root.get("AiGroups"), new.root.get("AiGroups"));
    }

    #[test]
    fn swapping_an_aigroup_gated_enemy_to_dead_hand_wires_all_four_hands_into_a_cloned_logic_module() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let pl: &ed::Placement = d
            .placements
            .iter()
            .find(|p| p.hash == Some(0x57aa_2b57_6f61_d495))
            .expect("HyruleField_Adult Poe_Hyrule spot 57aa2b576f61d495");
        let pick: Pk = pick_of(&pl.id, enc::HAND);
        let w: Written = write_forced(&mut rf, &none, std::slice::from_ref(&pick), &[]).unwrap();
        let banc_out: &Ot = w.outs.iter().find(|o| o.path == format!("{BANC}HyruleField/HyruleField_Adult_Static{EXT}")).expect("HyruleField_Adult_Static output");
        let y: By = By::parse(&rf.zs.decompress(&banc_out.z).unwrap()).unwrap();
        let acts: &[Nd] = y.root.get("Actors").and_then(|l| l.as_arr()).unwrap();
        let hand_ids: Vec<u64> = dead_hand_links(acts, pick.hash);
        assert_eq!(hand_ids.len(), 4);
        let groups: &[Nd] = y.root.get("AiGroups").and_then(|v| v.as_arr()).unwrap();
        let ag: &Nd = groups
            .iter()
            .find(|g| g.get("References").and_then(|r| r.as_arr()).is_some_and(|r| r.iter().any(|x| x.get("Reference") == Some(&Nd::U64(pick.hash)))))
            .expect("AiGroup referencing DeadHand body");
        let logic: &str = ag.get("Logic").and_then(|v| v.as_str()).unwrap();
        assert!(logic.contains("Ootrr_DeadHand_"), "expected cloned logic module, got {logic}");
        let refs: &[Nd] = ag.get("References").and_then(|v| v.as_arr()).unwrap();
        for hh in &hand_ids {
            assert!(refs.iter().any(|r| r.get("Reference") == Some(&Nd::U64(*hh))), "AiGroup missing hand {hh:016x}");
        }
        let stem: &str = logic.rsplit('/').next().unwrap();
        let graph_path: String = format!("Logic/{stem}b");
        let graph_out: &Ot = w.outs.iter().find(|o| o.path == graph_path).expect("cloned DeadHand logic ainb");
        let a: Ai = Ai::parse(&graph_out.z).unwrap();
        assert!(audit(&a).is_empty(), "cloned logic module audit failed: {:?}", audit(&a));
        let body_el: usize = (0..a.els.len()).find(|&i| a.prop_str(i, "InstanceName") == Some("Enemy_Poe_Hyrule_4e45")).expect("body element");
        let body_create: Option<(usize, i16)> = dead_hand_input_src(&a, body_el, "Logic_Create");
        let body_respawn: Option<(usize, i16)> = dead_hand_input_src(&a, body_el, "RespawnTrigger");
        assert!(body_create.is_some(), "body Logic_Create should be linked");
        assert!(body_respawn.is_some(), "body RespawnTrigger should be linked");
        let body_actor: &Nd = acts.iter().find(|x| hof(x) == Some(pick.hash)).unwrap();
        let body_y: f32 = pos(body_actor).unwrap()[1];
        assert!(body_y < 134.0, "body should be grounded from airborne Poe spot, got y={body_y}");
        for (idx, &hh) in hand_ids.iter().enumerate() {
            let h_actor: &Nd = acts.iter().find(|x| hof(x) == Some(hh)).unwrap();
            let hy: f32 = pos(h_actor).unwrap()[1];
            assert!((hy - body_y).abs() < 1e-3, "hand {idx} should match grounded body y={body_y}, got {hy}");
            let hid: String = format!("Enemy_DeadHand_Hand_{:08x}_{idx}", pick.hash as u32);
            let hel: usize = (0..a.els.len()).find(|&i| a.prop_str(i, "InstanceName") == Some(hid.as_str())).expect("hand element");
            assert_eq!(a.el_name(hel), "ActorLogicSimpleActor");
            assert_eq!(dead_hand_input_src(&a, hel, "Logic_Create"), body_create);
            assert_eq!(dead_hand_input_src(&a, hel, "RespawnTrigger"), body_respawn);
            let cidx: usize = a.find_in(hel, 1, "Logic_Create").unwrap();
            assert_eq!(a.input(1, cidx).unwrap().val, 1u32.to_le_bytes().to_vec());
        }
    }

    #[test]
    fn swapping_a_mounted_spot_to_dead_hand_does_not_double_drop_below_floor() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let mut wall_checked: usize = 0;
        let mut ceil_checked: usize = 0;
        let mut maps: Map<String, Vec<Nd>> = Map::new();
        for pl in d.placements.iter().filter(|p| {
            p.scope == ed::Scope::Enemy
                && p.source == Src::Vanilla
                && p.can_be_swapped
                && !p.id.contains('/')
                && p.kind != enc::HAND
                && p.spot.as_ref().and_then(|s| s.floor_drop).is_some_and(|v| v > 0.5)
                && d.kind(&p.kind).is_some_and(|k| !k.anchors.contains(&ed::Anchor::Floor))
        }) {
            if wall_checked > 0 && ceil_checked > 0 {
                break;
            }
            let Some(h) = pl.hash else {
                continue;
            };
            let all: &Vec<Nd> = maps.entry(pl.map.clone()).or_insert_with(|| actors_of(&mut rf, &pl.map));
            let Some(old) = all.iter().find(|a| hof(a) == Some(h)).cloned() else {
                continue;
            };
            let Some(m) = mount_of(&old) else {
                continue;
            };
            match m {
                Mount::Wall(_) if wall_checked > 0 => continue,
                Mount::Ceiling(_) if ceil_checked > 0 => continue,
                _ => {}
            }
            let pick: Pk = pick_of(&pl.id, enc::HAND);
            let w: Written = write(&mut rf, &none, std::slice::from_ref(&pick)).unwrap();
            let fate: Fate = w.fates.iter().find(|f| f.0 == pick.id).unwrap().1;
            if matches!(m, Mount::Wall(_)) && fate != Fate::Pushed {
                continue;
            }
            let new: Nd = written_of(&mut rf, &w, &pick);
            let a: [f32; 3] = at(&old);
            let b: [f32; 3] = at(&new);
            let lift: f32 = d.kind(enc::HAND).unwrap().ground_lift.unwrap_or(0.0) as f32;
            match m {
                Mount::Wall(_) => {
                    if fate != Fate::Pushed {
                        continue;
                    }
                    let stem: String = w.outs.iter().filter(|o| o.path.ends_with(EXT) && in_file(&pick.id, &o.path)).find_map(|o| hd::map_of(&o.path).filter(|_| o.path.starts_with(&format!("{BANC}{}/", pick.map)))).unwrap();
                    let g: Gr = ground::load(&mut rf, &stem).unwrap().unwrap();
                    let (fy, _): (f32, u32) = g.floor_near(b[0], a[1], b[2], FLOOR_BAND, PERCH_DROP).unwrap();
                    assert!((b[1] - (fy + lift)).abs() < 1e-3, "{}: expected floor y={}, got y={}", pick.id, fy + lift, b[1]);
                    wall_checked += 1;
                }
                Mount::Ceiling(_) => {
                    assert_eq!(fate, Fate::Upright, "{}", pick.id);
                    let want_y: f32 = a[1] - lift.max(CEILING_DROP);
                    assert!((b[1] - want_y).abs() < 1e-3, "{}: expected ceiling-dropped y={want_y}, got y={}", pick.id, b[1]);
                    ceil_checked += 1;
                }
            }
        }
        assert!(wall_checked > 0 || ceil_checked > 0, "expected at least one mounted spot with floor_drop > 0.5");
    }

    #[test]
    fn wall_mounted_spots_never_embed_floor_enemies_in_walls() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let all_places: Vec<&ed::Placement> = d
            .placements
            .iter()
            .filter(|p| p.scope == ed::Scope::Enemy && p.source == Src::Vanilla && p.can_be_swapped && !p.id.contains('/') && d.kind(&p.kind).is_some_and(|k| !k.anchors.contains(&ed::Anchor::Floor)))
            .collect();
        let mut maps: Map<String, Vec<Nd>> = Map::new();
        let mut walls: Vec<&ed::Placement> = Vec::new();
        for p in &all_places {
            let Some(h) = p.hash else {
                continue;
            };
            let acts: &Vec<Nd> = maps.entry(p.map.clone()).or_insert_with(|| actors_of(&mut rf, &p.map));
            if acts.iter().any(|a| hof(a) == Some(h) && matches!(mount_of(a), Some(Mount::Wall(_)))) {
                walls.push(*p);
            }
        }
        assert!(walls.iter().any(|p| p.id == "6cb11fd96af0346f"), "pinned DesertColossus grotto spot must be a Mount::Wall");
        assert!(walls.len() >= 50, "expected all swappable Mount::Wall spots, got {}", walls.len());
        let fits: plan::Fits = plan::fits_of(d);
        for mix in [Mix::PureRandom, Mix::Shuffle, Mix::Hard, Mix::VeryHard] {
            for s in 0..4 {
                let plan: plan::Plan = plan::planned(&format!("wall-reg-{mix:?}-{s}"), mix, d, &fits, &[]).unwrap();
                for pk in &plan.picks {
                    if let Some(pl) = walls.iter().find(|w| w.id == pk.id) {
                        let to: &ed::Kind = d.kind(&pk.to).unwrap();
                        if pl.map == "DesertColossus" || pl.id == "6cb11fd96af0346f" {
                            assert!(!to.anchors.contains(&ed::Anchor::Floor) || clings(to), "{} got floor enemy {} in {:?}", pl.id, pk.to, mix);
                        }
                    }
                }
                let w: Written = write(&mut rf, &none, &plan.picks).unwrap();
                for pk in plan.picks.iter().filter(|pk| walls.iter().any(|w| w.id == pk.id)) {
                    let fate: Fate = w.fates.iter().find(|f| f.0 == pk.id).unwrap().1;
                    let new: Nd = match found(&mut rf, &w.outs, pk).into_iter().next() {
                        Some(n) => n,
                        None => {
                            assert_eq!(fate, Fate::Stayed, "{}", pk.id);
                            maps.get(&pk.map).unwrap().iter().find(|a| hof(a) == Some(pk.hash)).unwrap().clone()
                        }
                    };
                    let to: &ed::Kind = d.kind(&pk.to).unwrap();
                    if to.anchors.contains(&ed::Anchor::Floor) && !clings(to) {
                        assert!(matches!(fate, Fate::Pushed | Fate::Opened), "{} had unexpected fate {fate:?}", pk.id);
                        assert_eq!(gy(&new), pk.to, "{} did not write {}", pk.id, pk.to);
                    }
                }
            }
        }
        let forced_picks: Vec<Pk> = walls.iter().map(|p| pick_of(&p.id, "Enemy_Stalfos")).collect();
        let fw: Written = write(&mut rf, &none, &forced_picks).unwrap();
        let stal: &ed::Kind = d.kind("Enemy_Stalfos").unwrap();
        let (mut moved_count, mut kept_count): (usize, usize) = (0, 0);
        for p in &forced_picks {
            let old: &Nd = maps.get(&p.map).unwrap().iter().find(|a| hof(a) == Some(p.hash)).unwrap();
            let fate: Fate = fw.fates.iter().find(|f| f.0 == p.id).unwrap().1;
            let new: Nd = match found(&mut rf, &fw.outs, p).into_iter().next() {
                Some(n) => n,
                None => {
                    assert_eq!(fate, Fate::Stayed, "{}", p.id);
                    old.clone()
                }
            };
            if p.map == "DesertColossus" || p.id == "6cb11fd96af0346f" {
                assert_eq!(fate, Fate::Stayed, "DesertColossus grotto spot {} should never stay in wall", p.id);
                assert_eq!(gy(&new), p.from, "{} should remain vanilla {} instead of embedded Stalfos", p.id, p.from);
            }
            if gy(&new) == "Enemy_Stalfos" {
                assert!(matches!(fate, Fate::Pushed | Fate::Opened), "{} -> {fate:?}", p.id);
                let (a, b): ([f32; 3], [f32; 3]) = (at(old), at(&new));
                if fate == Fate::Pushed {
                    let stem: String = fw.outs.iter().filter(|o| o.path.ends_with(EXT) && in_file(&p.id, &o.path)).find_map(|o| hd::map_of(&o.path).filter(|_| o.path.starts_with(&format!("{BANC}{}/", p.map)))).unwrap();
                    let g: Gr = ground::load(&mut rf, &stem).unwrap().unwrap();
                    assert!(wall_floor(&g, b[0], a[1], b[2], FLOOR_BAND, PERCH_DROP, stal).is_some(), "{} placed Stalfos on invalid wall ground {:?}", p.id, b);
                } else {
                    let o: ed::Open = d.placement(&p.id).and_then(|x| x.spot.as_ref()).and_then(|s| s.nearest_open).unwrap();
                    assert_eq!(o.anchor, ed::Anchor::Floor, "{}", p.id);
                    assert!((b[0] - o.pos[0] as f32).abs() < 1e-3 && (b[2] - o.pos[2] as f32).abs() < 1e-3, "{} did not land on nearest_open {:?}", p.id, b);
                }
                assert!((a[0] - b[0]).hypot(a[2] - b[2]) >= WALL_OUT - 1e-3, "{} did not leave wall: {a:?} -> {b:?}", p.id);
                moved_count += 1;
            } else {
                assert_eq!((fate, gy(&new)), (Fate::Stayed, p.from.as_str()), "{}", p.id);
                kept_count += 1;
            }
        }
        assert!(moved_count > 0 && kept_count > 0);
    }

    #[test]
    fn drown_patch_covers_every_sibling_pack_holding_patched_param() {
        let Some(mut rf) = game() else {
            return;
        };
        let outs: Vec<Ot> = stage_drown(&mut rf, &none).unwrap();
        let patched_packs: Map<String, Vec<u8>> = outs.iter().map(|o| (o.path.clone(), rf.zs.decompress(&o.z).unwrap())).collect();
        let mut patched_inner: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for o in &outs {
            let van_raw: Vec<u8> = rf.read_zs(&o.path).unwrap();
            let van_es: Vec<crate::sarc::Entry> = crate::sarc::parse(&van_raw).unwrap();
            for e in &van_es {
                if e.name.starts_with(INT_DIR) && e.name.ends_with(INT_EXT) {
                    let y: By = By::parse(&e.data).unwrap();
                    if y.root.get(INT_KEY).and_then(|s| s.get(DROWN_KEY)) == Some(&Nd::Bool(true)) {
                        patched_inner.insert(e.name.clone());
                    }
                }
            }
        }
        assert!(!patched_inner.is_empty());
        let listed: std::collections::BTreeSet<String> = drown_packs().into_iter().collect();
        let mut missing: Vec<String> = Vec::new();
        let mut still_true: Vec<String> = Vec::new();
        for rel in rf.list("Pack/Actor").unwrap() {
            let Some(file) = rel.strip_prefix("Pack/Actor/") else {
                continue;
            };
            if !file.starts_with("Enemy_") || !file.ends_with(".pack.zs") {
                continue;
            }
            let raw_pack: Vec<u8> = rf.read_zs(&rel).unwrap();
            let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&raw_pack).unwrap();
            for e in &es {
                if !patched_inner.contains(&e.name) {
                    continue;
                }
                if !listed.contains(&rel) {
                    missing.push(format!("{rel} holds {}", e.name));
                    continue;
                }
                let Some(pb) = patched_packs.get(&rel) else {
                    missing.push(format!("{rel} was not staged by stage_drown"));
                    continue;
                };
                let pes: Vec<crate::sarc::Entry> = crate::sarc::parse(pb).unwrap();
                let pe: &crate::sarc::Entry = pes.iter().find(|x| x.name == e.name).unwrap();
                let py: By = By::parse(&pe.data).unwrap();
                if py.root.get(INT_KEY).and_then(|s| s.get(DROWN_KEY)) != Some(&Nd::Bool(false)) {
                    still_true.push(format!("{rel}: {}", e.name));
                }
            }
        }
        assert!(missing.is_empty(), "sibling packs missing from DROWN_KINDS: {missing:#?}");
        assert!(still_true.is_empty(), "sibling packs left IsDrownWhenInWater != false: {still_true:#?}");
    }

    #[test]
    fn planned_wall_swaps_never_stay_unswapped() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let fits: plan::Fits = plan::fits_of(d);
        let mut maps: Map<String, Vec<Nd>> = Map::new();
        let mut wall_ids: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        let mut bad_pairs: Vec<String> = Vec::new();
        let mut grounds: Map<String, Option<Gr>> = Map::new();
        let all_fs: Vec<String> = files(&mut rf).unwrap();
        for (i, p) in d.placements.iter().enumerate() {
            if p.scope != ed::Scope::Enemy || p.source != Src::Vanilla || !p.can_be_swapped || p.id.contains('/') {
                continue;
            }
            let Some(h) = p.hash else {
                continue;
            };
            let Some(from) = d.kind(&p.kind) else {
                continue;
            };
            if from.anchors.contains(&ed::Anchor::Floor) {
                continue;
            }
            let acts: &Vec<Nd> = maps.entry(p.map.clone()).or_insert_with(|| actors_of(&mut rf, &p.map));
            let Some(a) = acts.iter().find(|a| hof(a) == Some(h) && matches!(mount_of(a), Some(Mount::Wall(_)))) else {
                continue;
            };
            wall_ids.insert(p.id.clone());
            let stem: Option<String> = all_fs.iter().find(|f| f.starts_with(&format!("{BANC}{}/", p.map)) && f.ends_with(EXT) && in_file(&p.id, f)).and_then(|f| hd::map_of(f));
            if let Some(st) = &stem {
                if !grounds.contains_key(st) {
                    grounds.insert(st.clone(), ground::load(&mut rf, st).unwrap());
                }
            }
            let g: Option<&Gr> = stem.as_ref().and_then(|st| grounds.get(st)).and_then(|g| g.as_ref());
            for to in &fits.at[i] {
                if to.id == p.kind || !to.anchors.contains(&ed::Anchor::Floor) || clings(to) {
                    continue;
                }
                let mut n: Nd = a.clone();
                let fate: Fate = mounted(a, &mut n, from, to, false, p.spot.as_ref(), g);
                if fate == Fate::Stayed {
                    bad_pairs.push(format!("{} ({} {} -> {}, open={:?})", p.id, p.map, p.kind, to.id, p.spot.as_ref().and_then(|s| s.nearest_open)));
                }
            }
        }
        assert!(wall_ids.len() >= 50, "expected all swappable Mount::Wall spots, got {}", wall_ids.len());
        assert!(bad_pairs.is_empty(), "plan approved floor kinds that write::mounted left Fate::Stayed ({} pairs): {:#?}", bad_pairs.len(), &bad_pairs[..bad_pairs.len().min(20)]);
        let mixes: [Mix; 6] = [Mix::VeryEasy, Mix::Easy, Mix::Shuffle, Mix::Hard, Mix::VeryHard, Mix::PureRandom];
        for mix in mixes {
            for s in 0..3 {
                let seed: String = if mix == Mix::PureRandom { format!("census-{s}") } else { format!("wall-mix-{mix:?}-{s}") };
                let pl: plan::Plan = plan::planned(&seed, mix, d, &fits, &[]).unwrap();
                let w: Written = write(&mut rf, &none, &pl.picks).unwrap();
                for pk in pl.picks.iter().filter(|pk| wall_ids.contains(&pk.id)) {
                    let fate: Fate = w.fates.iter().find(|f| f.0 == pk.id).unwrap().1;
                    assert_ne!(fate, Fate::Stayed, "{seed} {mix:?} {} ({} -> {}): wall swap stayed unswapped", pk.id, pk.from, pk.to);
                }
            }
        }
    }

    #[test]
    fn swapping_an_iron_knuckle_removes_its_chair_prop() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let pl: &ed::Placement = d.placements.iter().find(|p| p.hash == Some(0x6e0f_7c7c_3a15_93c4)).expect("Spirit rm 11 Iron Knuckle");
        let pick: Pk = Pk {
            id: pl.id.clone(),
            hash: 0x6e0f_7c7c_3a15_93c4,
            map: pl.map.clone(),
            from: pl.kind.clone(),
            to: "Enemy_Keese".to_string(),
        };
        let none = |_: &str| None;
        let w: Written = write(&mut rf, &none, &[pick]).unwrap();
        let out: &Ot = w.outs.iter().find(|o| o.path.contains("SpiritTemple_Static")).expect("SpiritTemple_Static edited");
        let y: By = By::parse(&rf.zs.decompress(&out.z).unwrap()).unwrap();
        let acts: &[Nd] = y.root.get("Actors").and_then(|v| v.as_arr()).unwrap();
        let rm11_chair: &Nd = acts.iter().find(|a| hof(a) == Some(0x20d7_093a_8a20_876a)).expect("room 11 chair actor kept so Presence disables baked collision");
        assert_eq!(rm11_chair.get("Presence"), Some(&never_present()), "room 11 chair should have never-present Presence");
        let rm24_chair: &Nd = acts.iter().find(|a| hof(a) == Some(0x5f10_0070_42b3_b31f)).expect("unswapped room 24 chair should remain");
        assert!(rm24_chair.get("Presence").is_none(), "unswapped room 24 chair should have no Presence");
        let keese: &Nd = acts.iter().find(|a| hof(a) == Some(0x6e0f_7c7c_3a15_93c4)).expect("swapped Keese present");
        let has_surface: bool = matches!(keese.get("Dynamic"), Some(Nd::Map(m)) if m.iter().any(|(k, _)| k == "IsCreateOnSurface"));
        assert!(!has_surface, "swapped Keese should not inherit IsCreateOnSurface");
    }

    #[test]
    fn swapping_a_dead_hand_hides_its_linked_hands_and_preserves_unswapped() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let pl: &ed::Placement = d.placements.iter().find(|p| p.hash == Some(0x5bcb_cf1c_c0d5_6a13)).expect("Shadow rm 4 Dead Hand");
        let hand_hashes: [u64; 6] = [
            0x0804_b245_9cc2_5fd9,
            0x3917_ee82_8d1c_3f45,
            0x435e_9e95_0cbb_2c5d,
            0x24da_d098_801c_a2cb,
            0x3c4a_91dd_cb66_579a,
            0x4d9d_48a7_207f_dd11,
        ];
        let none = |_: &str| None;
        let swapped: Pk = Pk {
            id: pl.id.clone(),
            hash: 0x5bcb_cf1c_c0d5_6a13,
            map: pl.map.clone(),
            from: pl.kind.clone(),
            to: "Enemy_Wolfos".to_string(),
        };
        let w: Written = write(&mut rf, &none, &[swapped]).unwrap();
        let out: &Ot = w.outs.iter().find(|o| o.path.contains("ShadowTemple_Static")).expect("ShadowTemple_Static edited");
        let y: By = By::parse(&rf.zs.decompress(&out.z).unwrap()).unwrap();
        let acts: &[Nd] = y.root.get("Actors").and_then(|v| v.as_arr()).unwrap();
        for hh in hand_hashes {
            let hand: &Nd = acts.iter().find(|a| hof(a) == Some(hh)).expect("linked hand actor kept");
            assert_eq!(hand.get("Presence"), Some(&never_present()), "hand {hh:016x} should have never-present Presence");
        }
        let anchor: &Nd = acts.iter().find(|a| hof(a) == Some(0xbe2f_08ea_078e_23fe)).expect("linked DestinationAnchor kept");
        assert!(anchor.get("Presence").is_none(), "DestinationAnchor should not get never-present Presence");
        let stayed: Pk = Pk {
            id: pl.id.clone(),
            hash: 0x5bcb_cf1c_c0d5_6a13,
            map: pl.map.clone(),
            from: pl.kind.clone(),
            to: pl.kind.clone(),
        };
        let w_stay: Written = write(&mut rf, &none, &[stayed]).unwrap();
        let out_stay: &Ot = w_stay.outs.iter().find(|o| o.path.contains("ShadowTemple_Static")).expect("ShadowTemple_Static written for stay pick");
        let y_stay: By = By::parse(&rf.zs.decompress(&out_stay.z).unwrap()).unwrap();
        let acts_stay: &[Nd] = y_stay.root.get("Actors").and_then(|v| v.as_arr()).unwrap();
        for hh in hand_hashes {
            let hand: &Nd = acts_stay.iter().find(|a| hof(a) == Some(hh)).expect("unswapped linked hand kept");
            assert!(hand.get("Presence").is_none(), "unswapped hand {hh:016x} should stay untouched");
        }
    }

    #[test]
    fn temple_beamos_carry_statue_param_and_randomized_long_range_do_not() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let fits: plan::Fits = plan::fits_of(d);
        let temple_ids: std::collections::BTreeSet<&str> = d
            .placements
            .iter()
            .filter(|p| p.behavior.as_deref() == Some("temple_beamos"))
            .map(|p| p.id.as_str())
            .collect();
        assert_eq!(temple_ids.len(), 10);
        let extra: Vec<Ad> = plan::extras("temple-beamos-test", Mix::Shuffle, 100, d).unwrap();
        let mut picks: Vec<Pk> = Vec::new();
        if let Some((_, spot)) = d.placements.iter().enumerate().find(|(idx, p)| {
            p.source == Src::Vanilla
                && p.scope == ed::Scope::Enemy
                && p.can_be_swapped
                && p.behavior.is_none()
                && p.hash.is_some()
                && fits.at[*idx].iter().any(|k| k.id == bm::CLASS)
        }) {
            picks.push(Pk {
                id: spot.id.clone(),
                map: spot.map.clone(),
                hash: spot.hash.unwrap(),
                from: spot.kind.clone(),
                to: bm::CLASS.to_string(),
            });
        }
        assert_eq!(picks.len(), 1);
        let none = |_: &str| None;
        let ex_outs: Vec<Ot> = write_extras(&mut rf, &none, &extra).unwrap();
        let mo: &Ot = ex_outs.iter().find(|o| o.path == "Banc/Market/Market_Adult_Static.bcett.byml.zs").unwrap();
        let my: By = By::parse(&rf.zs.decompress(&mo.z).unwrap()).unwrap();
        let Nd::Arr(actors) = my.root.get("Actors").unwrap() else { panic!() };
        let statues: Vec<&Nd> = actors.iter().filter(|a| a.get("Gyaml").and_then(|v| v.as_str()) == Some(bm::CLASS)).collect();
        assert_eq!(statues.len(), 10);
        for st in statues {
            let has_statue: bool = st.get("Dynamic").and_then(|d| d.get(bm::STATUE_KEY)) == Some(&Nd::Bool(true));
            assert!(has_statue, "temple beamos missing {}", bm::STATUE_KEY);
        }
        let w: Written = write(&mut rf, &none, &picks).unwrap();
        if let Some(pk) = picks.first() {
            let b_path: String = format!("{BANC}{}/", pk.map);
            let matching_outs: Vec<&Ot> = w.outs.iter().filter(|o| o.path.starts_with(&b_path)).collect();
            let mut checked: usize = 0;
            for bo in matching_outs {
                let by: By = By::parse(&rf.zs.decompress(&bo.z).unwrap()).unwrap();
                if let Some(Nd::Arr(bs)) = by.root.get("Actors") {
                    for ba in bs.iter().filter(|a| a.get("Gyaml").and_then(|v| v.as_str()) == Some(bm::CLASS)) {
                        assert_eq!(ba.get("Dynamic").and_then(|d| d.get(bm::STATUE_KEY)), None);
                        checked += 1;
                    }
                }
            }
            assert!(checked >= 1);
        }
    }

    #[test]
    fn needs_wake_matches_vanilla_and_custom_knuckle_clones() {
        assert!(needs_wake(hd::wake_kind()));
        assert!(needs_wake("Enemy_C_KnuckleSilver"));
        assert!(needs_wake("Enemy_C_KnuckleBlack"));
        assert!(needs_wake("Enemy_C_KnuckleWhite"));
        assert!(!needs_wake("Enemy_Stalfos"));
        assert!(!needs_wake("Enemy_C_BeamosLongRange"));
    }

    #[test]
    fn write_extras_with_notes_reports_actor_cap_skips_and_stages_wake_for_custom_knuckle() {
        let Some(mut rf) = game() else {
            return;
        };
        let knuckle: Ad = Ad {
            id: "test/custom_knuckle".to_string(),
            map: "HyruleField".to_string(),
            age: Age::Adult,
            room: None,
            kind: "Enemy_C_KnuckleSilver".to_string(),
            pos: [134.0, 157.7, 168.5],
            rot_y: 0.0,
            scale: None,
            behavior: None,
        };
        let mut wake_notes: Vec<String> = Vec::new();
        let (wake_outs, wake_placed): (Vec<Ot>, usize) = write_extras_with_notes(&mut rf, &none, &[knuckle], &mut wake_notes).unwrap();
        assert_eq!(wake_placed, 1);
        assert!(wake_notes.is_empty(), "{wake_notes:?}");
        for p in wk::PACKS {
            assert!(wake_outs.iter().any(|o| o.path == p), "missing wake pack {p}");
        }
        let target: &str = "Banc/DeathMountainTrail/DeathMountainTrail_Child_Static.bcett.byml.zs";
        let (raw_b, id): (Vec<u8>, Option<u32>) = raw(&mut rf, &none, target).unwrap();
        let mut y: By = By::parse(&raw_b).unwrap();
        let acts: &mut Vec<Nd> = am::list(&mut y, "Actors").unwrap();
        let mut next_h: u64 = 0x9000_0000_0000_0001;
        while acts.len() < MAX_BANC_ACTORS - 2 {
            acts.push(am::actor("Enemy_Keese", next_h, [0.0; 3], [0.0; 3]));
            next_h += 1;
        }
        let filled_z: Vec<u8> = zp::compress_raw(&y.write().unwrap(), Some(id.unwrap_or(BANC_DICT))).unwrap();
        let filled_have = |p: &str| -> Option<Vec<u8>> { if p == target { Some(filled_z.clone()) } else { None } };
        let keese: Ad = Ad {
            id: "test/cap_keese".to_string(),
            map: "DeathMountainTrail".to_string(),
            age: Age::Child,
            room: None,
            kind: "Enemy_Keese".to_string(),
            pos: [0.0, 0.0, 0.0],
            rot_y: 0.0,
            scale: None,
            behavior: None,
        };
        let dead_hand: Ad = Ad {
            id: "test/cap_dead_hand".to_string(),
            map: "DeathMountainTrail".to_string(),
            age: Age::Child,
            room: None,
            kind: enc::HAND.to_string(),
            pos: [-5.0, 58.17, -38.5],
            rot_y: 0.0,
            scale: None,
            behavior: Some("dead_hand_hands".to_string()),
        };
        let scrub: Ad = Ad {
            id: "test/cap_scrub".to_string(),
            map: "DeathMountainTrail".to_string(),
            age: Age::Child,
            room: None,
            kind: "Enemy_Scrub_Mad".to_string(),
            pos: [1.0, 0.0, 1.0],
            rot_y: 0.0,
            scale: None,
            behavior: Some("mad_scrub_leaf".to_string()),
        };
        let mut notes_one: Vec<String> = Vec::new();
        let (_, placed_one): (Vec<Ot>, usize) = write_extras_with_notes(&mut rf, &filled_have, &[keese.clone(), dead_hand.clone()], &mut notes_one).unwrap();
        assert_eq!(placed_one, 1);
        assert_eq!(notes_one, vec!["More enemies: 1 extra skipped in DeathMountainTrail_Child due to the actor limit.".to_string()]);
        let mut notes_two: Vec<String> = Vec::new();
        let (outs_two, placed_two): (Vec<Ot>, usize) = write_extras_with_notes(&mut rf, &filled_have, &[keese.clone(), dead_hand.clone(), scrub.clone()], &mut notes_two).unwrap();
        assert_eq!(placed_two, 1);
        assert_eq!(notes_two, vec!["More enemies: 2 extras skipped in DeathMountainTrail_Child due to the actor limit.".to_string()]);
        assert!(!notes_two[0].contains(';') && !notes_two[0].contains('\u{2014}'));
        let outs_plain: Vec<Ot> = write_extras(&mut rf, &filled_have, &[keese, dead_hand, scrub]).unwrap();
        assert_eq!(outs_plain.len(), outs_two.len());
    }
}
