use std::collections::HashMap as Map;

use super::floormaster_mini::{file, rename, repoint, stem};
use crate::ainb::{audit, retitle, Ainb};
use crate::byml::{Byml, Node as Nd};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::difficulty::ambush::vec3 as v3;
use crate::enemy_rando::data::{offered, Anchor, Kind, Spot};
use crate::difficulty::extras::{fresh, pos};
use crate::difficulty::ground::Ground as Gr;
use crate::error::{Error as E, Res};
use crate::modpack::Pack;
use crate::rng::Rng;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::Entry;
use crate::staging::Out;

pub const BASE_KIND: &str = "Enemy_Moblin";
pub const CLASS: &str = "Enemy_C_MoblinSpear";
pub const KIND: &str = CLASS;
pub const RUSH: &str = "AI/Moblin.action.RushAttack.module.ainb";
pub const RUSH_NEW: &str = "AI/MoblinSpearC.action.RushAttack.module.ainb";
pub const ACTION_ROOT: &str = "AI/Enemy_Moblin.action.root.ainb";
pub const ACTION_ROOT_NEW: &str = "AI/Enemy_C_MoblinSpear.action.root.ainb";
pub const BSA: &str = "Component/BSAParam/Enemy_Moblin.game__component__BSAParam.bgyml";
pub const BSA_NEW: &str = "Component/BSAParam/Enemy_C_MoblinSpear.game__component__BSAParam.bgyml";
const BSA_REF: &str = "BSARef";

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE_KIND)
}
pub const CMP: &str = "QueryMathLessOrEqualF32";
pub const MUL: &str = "QueryMathMulF32";
pub const BASE: &str = "F32Base";
pub const F32_IN: usize = 2;
pub const STOP_DIST: f32 = 2.5;
pub const CLEAR: f64 = 6.0;
pub const MIN: f32 = 6.0;
pub const MAX: f32 = 16.0;
pub const STEP: f32 = 0.5;
pub const MARGIN: f32 = 1.0;
pub const BAND: f32 = 0.5;
pub const SNAP: f32 = 1.0;
pub const SIDE: f32 = 1.0;
pub const WALL: f32 = 1.0;
pub const TURNS: [f32; 8] = [0.0, 0.25, -0.25, 0.5, -0.5, 0.75, -0.75, 1.0];
pub const NAME: &str = "Guide";
pub const SALT: &str = "enemy-rail";

#[derive(Clone, Debug, PartialEq)]
pub struct Lane {
    pub yaw: f32,
    pub pts: Vec<[f32; 3]>,
}

pub fn walks(k: &Kind) -> bool {
    k.id == KIND || k.id == BASE_KIND || k.base.as_deref() == Some(BASE_KIND)
}

pub fn room_for(s: &Spot) -> bool {
    s.has_voids == Some(false) && offered(s).iter().any(|o| o.anchor == Anchor::Floor && o.space.clear_radius.is_some_and(|c| c >= CLEAR))
}

pub fn yaw_of(a: &Nd) -> f32 {
    v3(a, "Rotate").map_or(0.0, |r| r[1])
}

fn reach(g: &Gr, at: [f32; 3], yaw: f32) -> Vec<[f32; 3]> {
    let (sx, sz): (f32, f32) = yaw.sin_cos();
    let mut out: Vec<[f32; 3]> = vec![at];
    let mut y: f32 = at[1];
    let mut k: usize = 1;
    while k as f32 * STEP <= MAX + MARGIN {
        let d: f32 = k as f32 * STEP;
        let (x, z): (f32, f32) = (at[0] + sx * d, at[2] + sz * d);
        let Some((fy, _)) = g.floor_near(x, y, z, BAND, BAND) else {
            break;
        };
        if [-SIDE, SIDE].iter().any(|s| g.floor_near(x + sz * s, fy, z - sx * s, BAND, BAND).is_none()) || g.clear([x, fy, z]) < WALL {
            break;
        }
        y = fy;
        out.push([x, fy, z]);
        k += 1;
    }
    out
}

pub fn lane(g: &Gr, at: [f32; 3], yaw: f32) -> Option<Lane> {
    let (fy, _): (f32, u32) = g.floor_near(at[0], at[1], at[2], SNAP, SNAP)?;
    let from: [f32; 3] = [at[0], fy, at[2]];
    for t in TURNS {
        let a: f32 = yaw + t * std::f32::consts::PI;
        let w: Vec<[f32; 3]> = reach(g, from, a);
        let steps: usize = (((w.len() - 1) as f32 * STEP - MARGIN).min(MAX) / STEP).floor().max(0.0) as usize;
        if steps as f32 * STEP < MIN {
            continue;
        }
        let pts: Vec<[f32; 3]> = if steps as f32 * STEP >= 2.0 * MIN { vec![w[0], w[steps / 2], w[steps]] } else { vec![w[0], w[steps]] };
        return Some(Lane { yaw: a, pts });
    }
    None
}

pub fn lane_of(g: &Gr, a: &Nd) -> Option<Lane> {
    lane(g, pos(a)?, yaw_of(a))
}

pub fn length(l: &Lane) -> f32 {
    l.pts.windows(2).map(|w| dist(w[0], w[1])).sum()
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[2] - b[2]).hypot(a[1] - b[1])
}

fn arr(p: [f32; 3]) -> Nd {
    Nd::Arr(p.iter().map(|v| Nd::F32(*v)).collect())
}

fn point(h: u64, p: [f32; 3], prev: Option<f32>, next: Option<f32>) -> Nd {
    let mut m: Vec<(String, Nd)> = vec![("Gyaml".to_string(), Nd::Str(NAME.to_string())), ("Hash".to_string(), Nd::U64(h))];
    if let Some(n) = next {
        m.push(("NextDistance".to_string(), Nd::F32(n)));
    }
    if let Some(n) = prev {
        m.push(("PrevDistance".to_string(), Nd::F32(n)));
    }
    m.push(("Translate".to_string(), arr(p)));
    Nd::Map(m)
}

pub fn build(l: &Lane, seen: &mut Map<u64, u32>, rng: &mut Rng) -> (u64, Nd) {
    let hash: u64 = fresh(seen, rng);
    let legs: Vec<f32> = l.pts.windows(2).map(|w| dist(w[0], w[1])).collect();
    let pts: Vec<Nd> = l
        .pts
        .iter()
        .enumerate()
        .map(|(i, p)| point(fresh(seen, rng), *p, i.checked_sub(1).map(|j| legs[j]), legs.get(i).copied()))
        .collect();
    let rail: Nd = Nd::Map(vec![
        ("Gyaml".to_string(), Nd::Str(NAME.to_string())),
        ("Hash".to_string(), Nd::U64(hash)),
        ("IsClosed".to_string(), Nd::Bool(false)),
        ("Name".to_string(), Nd::Str(NAME.to_string())),
        ("Points".to_string(), Nd::Arr(pts)),
    ]);
    (hash, rail)
}

pub fn attach(a: &mut Nd, rail: u64, yaw: f32) {
    let r: Nd = Nd::Map(vec![("Dst".to_string(), Nd::U64(rail)), ("Gyaml".to_string(), Nd::Str("Reference".to_string())), ("Name".to_string(), Nd::Str("Reference".to_string()))]);
    a.set("Rails", Nd::Arr(vec![r]));
    a.set("Rotate", arr([0.0, yaw, 0.0]));
}

pub fn add(root: &mut Nd, rails: Vec<Nd>) {
    if let Some(Nd::Arr(a)) = root.get_mut("Rails") {
        a.extend(rails);
    } else {
        root.set("Rails", Nd::Arr(rails));
    }
}

pub fn static_of(f: &str, ext: &str) -> String {
    f.strip_suffix(&format!("_Dynamic{ext}")).map_or_else(|| f.to_string(), |s| format!("{s}_Static{ext}"))
}

pub fn patch_rush(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let hits: Vec<usize> = a
        .find_els(CMP)
        .into_iter()
        .filter(|&i| {
            a.find_in(i, F32_IN, BASE)
                .and_then(|g| a.input(F32_IN, g))
                .and_then(|x| usize::try_from(x.src).ok())
                .is_some_and(|s| a.el_name(s) == MUL)
        })
        .collect();
    let [cmp] = hits.as_slice() else {
        let done: bool = a.find_els(CMP).into_iter().any(|i| {
            a.find_in(i, F32_IN, BASE)
                .and_then(|g| a.input(F32_IN, g))
                .is_some_and(|x| x.src < 0 && x.val == STOP_DIST.to_le_bytes())
        });
        if done {
            return Ok(raw.to_vec());
        }
        return Err(E::Format("moblin rail: RushAttack does not hold the charge distance check once"));
    };
    a.force_f32(*cmp, BASE, STOP_DIST)?;
    retitle(&mut a, stem(RUSH_NEW));
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("moblin rail: RushAttack: {}", bad.join(", "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out {
        return Err(E::Format("moblin rail: the patched RushAttack does not read back"));
    }
    Ok(out)
}

fn patch_action_root(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let at: Vec<usize> = a.find_els(stem(RUSH));
    if at.is_empty() {
        return Err(E::Format("moblin rail: action.root has no RushAttack module"));
    }
    for i in at {
        rename(&mut a, i, stem(RUSH_NEW));
    }
    repoint(&mut a, file(RUSH), file(RUSH_NEW))?;
    retitle(&mut a, stem(ACTION_ROOT_NEW));
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("moblin rail: action.root: {}", bad.join(", "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params {
        return Err(E::Format("moblin rail: the patched action.root does not read back"));
    }
    Ok(out)
}

fn patch_bsa(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let want: String = format!("Work/AI/Root/Enemy/{}.ain", stem(ACTION_ROOT));
    if y.root.get("ActionSlotMainAin").and_then(Nd::as_str) != Some(want.as_str()) {
        return Err(E::Msg(format!("moblin rail: BSAParam ActionSlotMainAin does not match {want}")));
    }
    y.root.set("ActionSlotMainAin", Nd::Str(format!("Work/AI/Root/Enemy/{}.ain", stem(ACTION_ROOT_NEW))));
    y.write()
}

pub fn build_pack(base: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(E::Msg(format!("moblin rail: the {from} pack already holds files named {class}")));
    }
    let mut es: Vec<Entry> = base.to_vec();
    let rush: &Entry = base.iter().find(|e| e.name == RUSH).ok_or(E::Format("moblin rail: Enemy_Moblin pack has no RushAttack module"))?;
    let act: &Entry = base.iter().find(|e| e.name == ACTION_ROOT).ok_or(E::Format("moblin rail: Enemy_Moblin pack has no action.root"))?;
    let bsa: &Entry = base.iter().find(|e| e.name == BSA).ok_or(E::Format("moblin rail: Enemy_Moblin pack has no BSAParam"))?;
    es.push(Entry { name: RUSH_NEW.to_string(), data: patch_rush(&rush.data)? });
    es.push(Entry { name: ACTION_ROOT_NEW.to_string(), data: patch_action_root(&act.data)? });
    es.push(Entry { name: BSA_NEW.to_string(), data: patch_bsa(&bsa.data)? });
    es.push(Entry { name: pk::actor_file(class), data: pk::actor_param_with(from, &[(BSA_REF, format!("?{BSA_NEW}"))])? });
    Ok(es)
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    let mut m: Made = pk::stage_with(rf, have, rst, &[CLASS], base_of, build_pack)?;
    pk::size_new(rf, have, rst, &mut m, BASE_KIND, CLASS, &[RUSH_NEW, ACTION_ROOT_NEW, BSA_NEW])?;
    Ok(m)
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    pk::write_with(rf, pack, rst, classes, base_of, build_pack)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::byml::Byml as By;
    use crate::enemy_rando::data::{self as ed, Anchor, Placement as Pl, Scope, Source};
    use crate::enemy_rando::plan::{self as plan, Pick as Pk};
    use crate::enemy_rando::write as ew;
    use crate::difficulty::extras::{files, gyaml as gy, EXT};
    use crate::difficulty::ground;
    use crate::difficulty::horde as hd;
    use crate::enemy_rando::swap_mix::Mix;
    use crate::enemy_rando::swap_plando::{checks, Entry as En};
    use crate::enemy_rando::swap_why::Why as W;
    use crate::placement::hash_of as hof;
    use crate::romfs::Romfs as Rf;
    use std::collections::{BTreeMap as Tree, HashSet as Set};

    fn game() -> Option<Rf> {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            eprintln!("OOTRR_ROMFS is not set: this game-file test is skipped");
            return None;
        };
        Some(Rf::open(std::path::Path::new(&root)).unwrap())
    }

    fn floor_clear(p: &Pl) -> f64 {
        p.spot.as_ref().map_or(0.0, |s| ed::offered(s).iter().filter(|o| o.anchor == Anchor::Floor).filter_map(|o| o.space.clear_radius).fold(0.0, f64::max))
    }

    fn flat(y: f32) -> Gr {
        let sq: crate::difficulty::ground::Mesh = ground::Mesh { verts: vec![[-20.0, y, -20.0], [20.0, y, -20.0], [20.0, y, 20.0], [-20.0, y, 20.0]], faces: vec![vec![0, 1, 2, 3]], open: vec![vec![true; 4]], next: vec![vec![-1; 4]] };
        Gr::build(&[sq])
    }

    #[test]
    fn a_lane_runs_along_the_yaw_and_stops_short_of_the_floor_edge() {
        let g: Gr = flat(10.0);
        let l: Lane = lane(&g, [0.0, 10.0, 0.0], 0.0).unwrap();
        assert_eq!(l.yaw, 0.0);
        assert!(l.pts.len() == 3 && l.pts[0] == [0.0, 10.0, 0.0], "{l:?}");
        let len: f32 = length(&l);
        assert!((MIN..=MAX).contains(&len), "{len}");
        assert!(l.pts.iter().all(|p| p[0].abs() < 1e-3 && p[2] >= -1e-3 && p[2] <= 20.0 - MARGIN + 1e-3), "{l:?}");
        let near: Lane = lane(&g, [0.0, 10.0, 16.0], 0.0).unwrap();
        assert_ne!(near.yaw, 0.0, "the floor ends 4 m ahead: the lane turns back");
        assert!(length(&near) >= MIN);
        assert!(lane(&g, [0.0, 10.0, 18.0], 0.0).is_some_and(|l| l.yaw != 0.0));
        assert_eq!(lane(&g, [0.0, 50.0, 0.0], 0.0), None);
        let small: Gr = {
            let sq: ground::Mesh = ground::Mesh { verts: vec![[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 0.0, 4.0], [0.0, 0.0, 4.0]], faces: vec![vec![0, 1, 2, 3]], open: vec![vec![true; 4]], next: vec![vec![-1; 4]] };
            Gr::build(&[sq])
        };
        assert_eq!(lane(&small, [2.0, 0.0, 2.0], 0.0), None, "a floor of 4 m has no 6 m lane");
    }

    #[test]
    fn a_rail_has_the_games_own_shape_and_fresh_hashes() {
        let l: Lane = Lane { yaw: 0.5, pts: vec![[0.0, 1.0, 0.0], [0.0, 1.0, 7.0], [0.0, 1.0, 14.0]] };
        let mut seen: Map<u64, u32> = Map::new();
        let mut rng: Rng = Rng::from_text("t");
        let (h, r): (u64, Nd) = build(&l, &mut seen, &mut rng);
        assert_eq!(r.get("Hash"), Some(&Nd::U64(h)));
        assert_eq!((r.get("Gyaml"), r.get("Name"), r.get("IsClosed")), (Some(&Nd::Str("Guide".to_string())), Some(&Nd::Str("Guide".to_string())), Some(&Nd::Bool(false))));
        let pts: &[Nd] = r.get("Points").and_then(|p| p.as_arr()).unwrap();
        assert_eq!(pts.len(), 3);
        let keys = |i: usize| -> Vec<&str> {
            match &pts[i] {
                Nd::Map(m) => m.iter().map(|e| e.0.as_str()).collect(),
                _ => Vec::new(),
            }
        };
        assert_eq!(keys(0), vec!["Gyaml", "Hash", "NextDistance", "Translate"]);
        assert_eq!(keys(1), vec!["Gyaml", "Hash", "NextDistance", "PrevDistance", "Translate"]);
        assert_eq!(keys(2), vec!["Gyaml", "Hash", "PrevDistance", "Translate"]);
        assert_eq!(pts[0].get("NextDistance"), Some(&Nd::F32(7.0)));
        assert_eq!(pts[2].get("PrevDistance"), Some(&Nd::F32(7.0)));
        let hs: Set<u64> = std::iter::once(h).chain(pts.iter().filter_map(|p| match p.get("Hash") {
            Some(Nd::U64(x)) => Some(*x),
            _ => None,
        })).collect();
        assert_eq!(hs.len(), 4);
        assert!(hs.iter().all(|x| *x > u32::MAX as u64 && seen.contains_key(x)));
        let mut a: Nd = Nd::Map(vec![("Gyaml".to_string(), Nd::Str(KIND.to_string()))]);
        attach(&mut a, h, 0.5);
        assert_eq!(a.get("Rails").and_then(|r| r.as_arr()).map(|r| r.len()), Some(1));
        assert_eq!(a.get("Rails").and_then(|r| r.as_arr()).and_then(|r| r[0].get("Dst")), Some(&Nd::U64(h)));
        assert_eq!(yaw_of(&a), 0.5);
        assert_eq!(static_of("Banc/M/M_Adult_Dynamic.bcett.byml.zs", EXT), "Banc/M/M_Adult_Static.bcett.byml.zs");
        assert_eq!(static_of("Banc/M/M_Adult_Static.bcett.byml.zs", EXT), "Banc/M/M_Adult_Static.bcett.byml.zs");
    }

    #[test]
    fn a_moblin_on_a_tilted_or_flipped_donor_is_written_upright_facing_its_rail() {
        let donors: Vec<[f32; 3]> = vec![[2.6895525, -1.1539509, -2.5632856], [std::f32::consts::PI, -1.168, std::f32::consts::PI], [-std::f32::consts::PI, 0.0, -std::f32::consts::PI], [3.101, 1.401, 3.039], [0.0, 0.7, 0.0]];
        for d in donors {
            let mut a: Nd = Nd::Map(vec![("Gyaml".to_string(), Nd::Str(KIND.to_string())), ("Rotate".to_string(), arr(d))]);
            attach(&mut a, 7, -0.3685527);
            let r: [f32; 3] = v3(&a, "Rotate").unwrap();
            assert_eq!(r, [0.0, -0.3685527, 0.0], "{d:?}");
            assert_eq!(ew::up_of(r), [0.0, 1.0, 0.0], "{d:?}");
        }
    }

    fn none(_: &str) -> Option<Vec<u8>> {
        None
    }

    fn moblin_picks(d: &ed::Data) -> Vec<Pk> {
        let k: &ed::Kind = d.kind(KIND).unwrap();
        d.placements
            .iter()
            .filter(|p| p.scope == Scope::Enemy && p.source == Source::Vanilla && p.can_be_swapped && p.hash.is_some() && ed::fit_why(k, p.spot.as_ref(), 1.0).is_ok() && plan::rails(k, p))
            .map(|p| Pk { id: p.id.clone(), map: p.map.clone(), hash: p.hash.unwrap(), from: p.kind.clone(), to: KIND.to_string() })
            .collect()
    }

    fn actors(y: &By) -> Vec<Nd> {
        y.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]).to_vec()
    }

    fn u(n: Option<&Nd>) -> Option<u64> {
        match n {
            Some(Nd::U64(x)) => Some(*x),
            _ => None,
        }
    }

    #[test]
    fn every_moblin_the_writer_places_has_one_rail_of_its_own_in_the_static_file_and_every_point_on_floor() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let picks: Vec<Pk> = moblin_picks(d);
        assert!(picks.len() > 40, "{}", picks.len());
        let w: ew::Written = ew::write(&mut rf, &none, &picks).unwrap();
        let mut seen: Map<u64, u32> = Map::new();
        for f in files(&rf).unwrap() {
            let y: By = rf.read_byml(&f).unwrap();
            crate::difficulty::extras::tally(&y.root, &mut seen);
        }
        let mut moblins: Vec<(String, Nd)> = Vec::new();
        let mut added: Vec<(String, Nd)> = Vec::new();
        for o in w.outs.iter().filter(|o| o.path.ends_with(EXT)) {
            let new: By = By::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let old: By = rf.read_byml(&o.path).unwrap();
            let had: Set<Option<u64>> = old.root.get("Rails").and_then(|r| r.as_arr()).unwrap_or(&[]).iter().map(|r| u(r.get("Hash"))).collect();
            for r in new.root.get("Rails").and_then(|r| r.as_arr()).unwrap_or(&[]) {
                if !had.contains(&u(r.get("Hash"))) {
                    added.push((o.path.clone(), r.clone()));
                }
            }
            let was: Vec<Nd> = actors(&old);
            for a in actors(&new) {
                if gy(&a) == KIND && !was.contains(&a) {
                    moblins.push((o.path.clone(), a));
                }
            }
        }
        let dynamic: usize = moblins.iter().filter(|m| m.0.contains("_Dynamic")).count();
        println!("{} Moblins written ({} in _Static files, {dynamic} in _Dynamic files), {} rails added", moblins.len(), moblins.len() - dynamic, added.len());
        assert_eq!(moblins.len(), picks.len());
        assert_eq!(added.len(), picks.len());
        assert!(added.iter().all(|r| r.0.contains("_Static")), "a rail outside a _Static file");
        let mut hashes: Vec<u64> = Vec::new();
        let mut grounds: Map<String, Option<Gr>> = Map::new();
        let mut tilted: Vec<String> = Vec::new();
        for (f, a) in &moblins {
            let refs: &[Nd] = a.get("Rails").and_then(|r| r.as_arr()).unwrap();
            assert_eq!(refs.len(), 1, "{f}");
            let dst: u64 = u(refs[0].get("Dst")).unwrap();
            let home: String = static_of(f, EXT);
            let mine: Vec<&(String, Nd)> = added.iter().filter(|r| u(r.1.get("Hash")) == Some(dst)).collect();
            assert_eq!(mine.len(), 1, "{f}: rail {dst:x} is in {} added rails", mine.len());
            assert_eq!(mine[0].0, home, "{f}: the rail is not in the Moblin's own _Static file");
            assert_eq!(moblins.iter().filter(|m| m.1.get("Rails").and_then(|r| r.as_arr()).and_then(|r| u(r[0].get("Dst"))) == Some(dst)).count(), 1, "{dst:x} is read by more than one Moblin");
            let pts: &[Nd] = mine[0].1.get("Points").and_then(|p| p.as_arr()).unwrap();
            assert!((2..=3).contains(&pts.len()));
            hashes.push(dst);
            hashes.extend(pts.iter().filter_map(|p| u(p.get("Hash"))));
            let at: [f32; 3] = pos(a).unwrap();
            let ps: Vec<[f32; 3]> = pts.iter().map(|p| v3(p, "Translate").unwrap()).collect();
            assert!((ps[0][0] - at[0]).abs() < 1e-3 && (ps[0][2] - at[2]).abs() < 1e-3, "{f}: the rail starts at {:?}, the Moblin stands at {at:?}", ps[0]);
            let legs: Vec<f32> = ps.windows(2).map(|w| dist(w[0], w[1])).collect();
            assert!(legs.iter().sum::<f32>() >= MIN - 1e-3, "{f}: {legs:?}");
            let yaw: f32 = yaw_of(a);
            let to: [f32; 3] = [ps[1][0] - ps[0][0], 0.0, ps[1][2] - ps[0][2]];
            let n: f32 = to[0].hypot(to[2]);
            assert!((yaw.sin() * to[0] / n + yaw.cos() * to[2] / n) > 0.999, "{f}: the Moblin does not face the second point");
            let rot: [f32; 3] = v3(a, "Rotate").unwrap();
            if rot[0] != 0.0 || rot[2] != 0.0 {
                tilted.push(format!("{f} {:?}", rot));
            }
            let stem: String = hd::map_of(f).unwrap();
            if !grounds.contains_key(&stem) {
                grounds.insert(stem.clone(), ground::load(&mut rf, &stem).unwrap());
            }
            let g: &Gr = grounds.get(&stem).and_then(|g| g.as_ref()).expect("a map with a walk mesh");
            for p in &ps {
                assert!(g.floor_near(p[0], p[1], p[2], 0.05, 0.05).is_some(), "{f}: a rail point {p:?} is not on floor");
                assert!(g.clear(*p) >= WALL - 1e-3 || *p == ps[0], "{f}: a rail point {p:?} is near a wall");
            }
            let next: Vec<Option<f32>> = pts.iter().map(|p| match p.get("NextDistance") {
                Some(Nd::F32(x)) => Some(*x),
                _ => None,
            }).collect();
            assert_eq!(next.iter().flatten().count(), pts.len() - 1);
            assert!(next.iter().flatten().zip(legs.iter()).all(|(a, b)| (a - b).abs() < 1e-3));
        }
        println!("{} of {} Moblins written with a donor's x or z rotation: {tilted:#?}", tilted.len(), moblins.len());
        assert!(tilted.is_empty(), "{} Moblins are not upright (Rotate x and z must be 0, as in the meadow)", tilted.len());
        let uniq: Set<u64> = hashes.iter().copied().collect();
        assert_eq!(uniq.len(), hashes.len(), "a rail or point hash is used twice");
        assert!(uniq.iter().all(|h| !seen.contains_key(h)), "a new hash was already in the game's map files");
        let again: ew::Written = ew::write(&mut rf, &none, &picks).unwrap();
        assert!(again.outs.iter().zip(w.outs.iter()).all(|(a, b)| a.path == b.path && a.z == b.z) && again.outs.len() == w.outs.len(), "the same picks write the same files");
    }

    #[test]
    fn the_plan_gives_a_moblin_only_where_the_data_says_a_rail_fits() {
        let d: &ed::Data = ed::data().unwrap();
        let k: &ed::Kind = d.kind(KIND).unwrap();
        let club: &ed::Kind = d.kind("Enemy_Moblin_Club").unwrap();
        assert!(walks(k) && !walks(club));
        let (mut open, mut shut): (usize, usize) = (0, 0);
        let fits: plan::Fits = plan::fits_of(d);
        for (i, p) in plan::present(d) {
            let s: &Spot = p.spot.as_ref().unwrap_or_else(|| panic!("{}", p.id));
            let before: bool = ed::fit_why(k, Some(s), 1.0).is_ok() && plan::holds(d, k, p);
            let now: bool = fits.at[i].iter().any(|x| x.id == KIND);
            assert_eq!(now, k.can_be_randomly_placed && before && room_for(s), "{}", p.id);
            assert_eq!(plan::rails(k, p), room_for(s), "{}", p.id);
            assert!(plan::rails(club, p), "{}", p.id);
            if before {
                if room_for(s) {
                    open += 1;
                } else {
                    shut += 1;
                }
            }
        }
        println!("{open} places keep the Moblin, {shut} lose it for want of a rail");
        assert!(open > 40 && shut > 100);
        for i in 0..4 {
            for mix in [Mix::PureRandom, Mix::Shuffle] {
                let picks: Vec<Pk> = plan::plan(&format!("rail-{i}"), mix, d, &[]).unwrap();
                for p in picks.iter().filter(|p| p.to == KIND) {
                    let pl: &Pl = d.placement(&p.id).unwrap();
                    assert!(room_for(pl.spot.as_ref().unwrap()), "{} {mix:?}", p.id);
                }
            }
        }
    }

    #[test]
    fn a_forced_moblin_where_no_rail_fits_is_warned_with_fit_rail_and_the_build_still_allows_it() {
        let d: &ed::Data = ed::data().unwrap();
        let k: &ed::Kind = d.kind(KIND).unwrap();
        let open = |p: &&Pl| p.scope == Scope::Enemy && p.source == Source::Vanilla && p.can_be_swapped && p.kind != KIND && ed::fit_why(k, p.spot.as_ref(), 1.0).is_ok() && plan::holds(d, k, p) && crate::enemy_rando::swap_plando::gates_of(d, p).is_empty();
        let no: &Pl = d.placements.iter().filter(open).find(|p| !plan::rails(k, p)).unwrap();
        let yes: &Pl = d.placements.iter().filter(open).find(|p| plan::rails(k, p)).unwrap();
        let mk = |p: &Pl| En { map: Some(p.map.clone()), hash: p.hash.unwrap(), kind: KIND.to_string(), at: None, yaw: None };
        let w: Vec<String> = checks(d, &mk(no), no);
        assert!(w.iter().any(|l| l.contains(W::FitRail.key())), "{w:?}");
        let w: Vec<String> = checks(d, &mk(yes), yes);
        assert!(!w.iter().any(|l| l.contains(W::FitRail.key())), "{w:?}");
    }

    #[test]
    fn every_place_the_plan_may_give_a_moblin_has_a_lane_of_the_floor_it_stands_on() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &ed::Data = ed::data().unwrap();
        let k: &ed::Kind = d.kind(KIND).unwrap();
        let fits: Tree<u64, Vec<&Pl>> = d.placements.iter().filter(|p| p.scope == Scope::Enemy && p.source == Source::Vanilla && p.can_be_swapped && p.hash.is_some() && p.spot.as_ref().is_some_and(|s| s.has_voids == Some(false)) && ed::why_at(&k.anchors, k.needs.as_ref(), k.enters_voids, k.enters_water, k.movement, p.spot.as_ref(), 1.0).is_ok()).fold(Tree::new(), |mut m, p| {
            m.entry(p.hash.unwrap()).or_default().push(p);
            m
        });
        let wide: Vec<f64> = vec![0.857, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
        let mut rows: Vec<(f64, bool, String)> = Vec::new();
        let mut grounds: Map<String, Option<Gr>> = Map::new();
        for f in files(&rf).unwrap().into_iter().filter(|f| f.ends_with(EXT) && f.starts_with("Banc/") && !f.starts_with("Banc/DreamWorld/")) {
            let y: By = rf.read_byml(&f).unwrap();
            let Some(stem) = hd::map_of(&f) else {
                continue;
            };
            let dir: String = f.split('/').nth(1).unwrap_or("").to_string();
            for a in y.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]) {
                let Some(ps) = hof(a).and_then(|h| fits.get(&h)) else {
                    continue;
                };
                let Some(p) = ps.iter().find(|p| p.map == dir) else {
                    continue;
                };
                if !grounds.contains_key(&stem) {
                    grounds.insert(stem.clone(), ground::load(&mut rf, &stem).unwrap());
                }
                let ok: bool = grounds.get(&stem).and_then(|g| g.as_ref()).is_some_and(|g| lane_of(g, a).is_some());
                rows.push((floor_clear(p), ok, format!("{} {}", p.id, f)));
            }
        }
        for t in &wide {
            let n: usize = rows.iter().filter(|r| r.0 >= *t).count();
            let bad: Vec<&(f64, bool, String)> = rows.iter().filter(|r| r.0 >= *t && !r.1).collect();
            println!("floor clear radius >= {t}: {n} places, {} without a lane", bad.len());
        }
        let bad: Vec<&(f64, bool, String)> = rows.iter().filter(|r| r.0 >= CLEAR && !r.1).collect();
        println!("{bad:#?}");
        assert!(rows.iter().filter(|r| r.0 >= CLEAR).count() > 20);
        assert!(bad.is_empty(), "{} places the plan may give a Moblin have no lane: {bad:#?}", bad.len());
    }

    #[test]
    fn rush_attack_patch_sets_stop_dist_and_audits_clean() {
        let Some(mut rf) = game() else {
            return;
        };
        let mut rst: Rst = crate::rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &|_| None, &rst).unwrap();
        assert!(m.grown.is_empty(), "unexpected grown vanilla files: {:?}", m.grown);
        let staged: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).unwrap();
        let raw: Vec<u8> = rf.zs.decompress(&staged.z).unwrap();
        let es: Vec<Entry> = crate::sarc::parse(&raw).unwrap();
        let orig: Vec<Entry> = crate::sarc::parse(&rf.read_zs(&pk::pack_of(BASE_KIND)).unwrap()).unwrap();
        for b in &orig {
            let got: &Entry = es.iter().find(|e| e.name == b.name).unwrap();
            assert_eq!(got.data, b.data, "{CLASS} mutated vanilla path {}", b.name);
        }
        assert!(es.iter().any(|e| e.name == pk::actor_file(CLASS)));
        let rush: &Entry = es.iter().find(|e| e.name == RUSH_NEW).unwrap();
        let a: Ainb = Ainb::parse(&rush.data).unwrap();
        assert!(audit(&a).is_empty(), "{:?}", audit(&a));
        let stop: Vec<f32> = a
            .find_els(CMP)
            .into_iter()
            .filter_map(|i| a.find_in(i, F32_IN, BASE).and_then(|g| a.input(F32_IN, g)))
            .filter(|x| x.src == -1 && x.val.len() == 4)
            .map(|x| f32::from_le_bytes([x.val[0], x.val[1], x.val[2], x.val[3]]))
            .collect();
        assert!(stop.contains(&STOP_DIST), "expected {STOP_DIST} in {stop:?}");
        for p in [RUSH_NEW, ACTION_ROOT_NEW, BSA_NEW] {
            assert!(m.sizes.iter().any(|(k, _)| k == p), "missing size for {p}");
        }
        assert!(pk::sized(&mut rf, &mut rst, &m).unwrap() >= m.sizes.len());
        for (p, sz) in &m.sizes {
            assert_eq!(rst.get(p), Some(*sz), "missing rsize for {p}");
        }
    }
}
