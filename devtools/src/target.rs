use std::collections::BTreeSet as BS;

use ootrr_core::byml::Node;
use ootrr_core::error::Res;
use ootrr_core::json::Json;

use crate::diff::{Docs, KINDS};
use crate::library::Library;
use crate::maps::{Def, num, vec3};
use crate::mat::{V3, by, euler, sub};
use crate::names::{Entry, Marks, Names, Scope};
use crate::solid::unit;

const FACED: [&str; 5] = ["Obj_TBox", "Npc_", "Signboard", "SignBoard", "Switch"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Target {
    pub hash: u64,
    pub actor: String,
    pub at: V3,
    pub turn: V3,
    pub file: &'static str,
    pub checks: Vec<String>,
    pub kinds: Vec<String>,
    pub reach: f64,
    pub grow: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub rows: Vec<usize>,
    pub how: &'static str,
}

pub fn vec(v: V3) -> Json {
    Json::Arr(v.iter().map(|x| Json::Num((x * 1000.0).round() / 1000.0 + 0.0)).collect())
}

pub fn yaw(f: V3) -> f64 {
    let d: f64 = (f[0].atan2(f[2]).to_degrees() * 10.0).round() / 10.0;
    if d <= -180.0 { 180.0 } else { d + 0.0 }
}

pub fn hang(n: V3) -> V3 {
    [n[1].clamp(-1.0, 1.0).acos(), n[0].atan2(n[2]), 0.0]
}

impl Target {
    pub fn forward(&self) -> V3 {
        by(&euler(self.turn), [0.0, 0.0, 1.0])
    }

    pub fn faced(&self) -> bool {
        !["Shutter", "Pedestal"].iter().any(|n| self.actor.contains(n)) && FACED.iter().any(|f| if f.ends_with('_') { self.actor.starts_with(f) } else { self.actor.contains(f) })
    }

    pub fn json(&self) -> Json {
        let f: V3 = self.forward();
        Json::obj()
            .with("hash", self.hash.to_string().into())
            .with("actor", self.actor.as_str().into())
            .with("checks", Json::strs(self.checks.iter().map(String::as_str)))
            .with("kinds", Json::strs(self.kinds.iter().map(String::as_str)))
            .with("at", vec(self.at))
            .with("facing", vec(f))
            .with("yaw", Json::Num(yaw(f)))
            .with("rotate", vec(self.turn))
            .with("file", self.file.into())
    }
}

pub fn label(e: &Entry, n: &Names) -> String {
    let l: &str = e.label(&n.logic);
    if l.is_empty() { e.name.clone() } else { l.to_string() }
}

fn grow(a: &Node) -> f64 {
    match a.get("Scale") {
        Some(Node::Arr(v)) => {
            let s: Vec<f64> = v.iter().filter_map(num).collect();
            if s.len() == 3 { s[0].abs().max(s[2].abs()) } else { 1.0 }
        }
        Some(n) => num(n).map(f64::abs).unwrap_or(1.0),
        None => 1.0,
    }
}

fn turn(a: &Node) -> V3 {
    let r: Vec<f64> = a.get("Rotate").and_then(Node::as_arr).unwrap_or(&[]).iter().filter_map(num).collect();
    r[..].try_into().unwrap_or([0.0; 3])
}

pub const GAME: &str = "game";

pub struct Placed {
    pub target: Target,
    pub rows: Vec<usize>,
    pub from: String,
}

fn docs(lib: &mut Library, d: &Def) -> Res<(Docs, [String; 2])> {
    let mut out: Docs = [None, None];
    let mut from: [String; 2] = [GAME.to_string(), GAME.to_string()];
    for (o, k) in out.iter_mut().zip(KINDS) {
        *o = Some(lib.fs.view(&d.banc_rel(k))?);
    }
    for m in lib.mods.clone() {
        for ((o, f), new) in out.iter_mut().zip(from.iter_mut()).zip(m.docs(d, &mut lib.fs)?) {
            if new.is_some() {
                *o = new;
                *f = format!("mod {}", m.name);
            }
        }
    }
    Ok((out, from))
}

pub fn targets(lib: &mut Library, names: &Names, map: &str) -> Res<Vec<Target>> {
    Ok(placed(lib, names, map)?.into_iter().map(|p| p.target).collect())
}

pub fn placed(lib: &mut Library, names: &Names, map: &str) -> Res<Vec<Placed>> {
    let d: Def = lib.def(map)?;
    let scope: Scope = Scope::new(KINDS.map(|k| d.banc_rel(k)), [d.base.clone(), d.body.clone()]);
    let here: Vec<usize> = names.here(&scope);
    let mut out: Vec<Placed> = Vec::new();
    let (all, from): (Docs, [String; 2]) = docs(lib, &d)?;
    for ((doc, file), from) in all.iter().zip(KINDS).zip(from) {
        for a in doc.as_ref().and_then(|n| n.get("Actors")).and_then(Node::as_arr).unwrap_or(&[]) {
            let (Some(Node::U64(hash)), Some(at)) = (a.get("Hash"), vec3(a.get("Translate"))) else {
                continue;
            };
            let actor: String = a.get("Gyaml").and_then(Node::as_str).unwrap_or("").to_string();
            let m: Marks = names.marks(&hash.to_string(), &actor, &here);
            let mut checks: Vec<String> = Vec::new();
            let mut kinds: BS<String> = m.filters.iter().filter(|f| **f != "named").map(|f| f.to_string()).collect();
            for e in m.rows.iter().map(|k| &names.entries[*k]) {
                let l: String = label(e, names);
                if !e.unmatched && !l.is_empty() && !checks.contains(&l) {
                    checks.push(l);
                }
                kinds.insert(e.kind.clone());
            }
            kinds.remove("");
            let target: Target = Target { hash: *hash, actor, at, turn: turn(a), file, checks, kinds: kinds.into_iter().collect(), reach: 0.0, grow: grow(a) };
            out.push(Placed { target, rows: m.rows, from: from.clone() });
        }
    }
    Ok(out)
}

pub fn hash(t: &str) -> Option<u64> {
    match t.strip_prefix("0x") {
        Some(h) => u64::from_str_radix(h, 16).ok(),
        None if t.len() >= 6 => t.parse().ok(),
        None => None,
    }
}

fn kind_is(kind: &str, t: &str) -> bool {
    let k: String = kind.to_lowercase();
    k == t || k.strip_suffix('s') == Some(t) || t.strip_suffix('s') == Some(&k) || t.strip_suffix("es") == Some(&k)
}

pub fn find(all: &[Target], text: &str) -> Found {
    let t: String = text.trim().to_lowercase();
    let star: Option<&str> = t.strip_suffix('*');
    let h: Option<u64> = hash(&t);
    let low = |s: &str| s.to_lowercase();
    let levels: [(&'static str, &dyn Fn(&Target) -> bool); 6] = [
        ("hash", &|a| h == Some(a.hash)),
        ("check", &|a| a.checks.iter().any(|c| low(c) == t)),
        ("actor", &|a| low(&a.actor) == t || star.is_some_and(|s| !s.is_empty() && low(&a.actor).starts_with(s))),
        ("kind", &|a| a.kinds.iter().any(|k| kind_is(k, &t)) || (kind_is("enemy", &t) || t == "enemies") && a.actor.starts_with(crate::boxes::ENEMY)),
        ("part of a check's name", &|a| !t.is_empty() && a.checks.iter().any(|c| low(c).contains(&t))),
        ("part of an actor's name", &|a| !t.is_empty() && low(&a.actor).contains(&t)),
    ];
    for (how, is) in levels {
        let rows: Vec<usize> = (0..all.len()).filter(|i| is(&all[*i])).collect();
        if !rows.is_empty() {
            return Found { rows, how };
        }
    }
    Found { rows: Vec::new(), how: "" }
}

pub fn map_name(lib: &Library, text: &str) -> Result<String, (String, Vec<String>)> {
    let t: String = text.to_lowercase();
    if let Some(d) = lib.defs.iter().find(|d| d.base.to_lowercase() == t) {
        return Ok(d.base.clone());
    }
    let part: Vec<String> = lib.defs.iter().map(|d| d.base.clone()).filter(|b| b.to_lowercase().contains(&t)).collect();
    match &part[..] {
        [one] => Ok(one.clone()),
        [] => Err((format!("{text} is no map: see the command maps"), Vec::new())),
        _ => Err((format!("{text} could be {} maps", part.len()), part)),
    }
}

pub fn checks(names: &Names, text: &str) -> Vec<(String, Vec<usize>)> {
    let t: String = text.trim().to_lowercase();
    let h: Option<String> = hash(&t).map(|h| h.to_string());
    let of = |e: &Entry| [label(e, names), e.name.clone(), e.ootr.clone()];
    let is: [&dyn Fn(&Entry) -> bool; 3] = [
        &|e| h.as_ref().is_some_and(|h| e.hashes.contains(h)),
        &|e| of(e).iter().any(|n| n.to_lowercase() == t),
        &|e| of(e).iter().any(|n| n.to_lowercase().contains(&t)),
    ];
    if t.is_empty() {
        return Vec::new();
    }
    for f in is {
        let mut out: Vec<(String, Vec<usize>)> = Vec::new();
        for (i, e) in names.entries.iter().enumerate().filter(|(_, e)| !e.unmatched && f(e)) {
            let l: String = label(e, names);
            match out.iter_mut().find(|o| o.0 == l) {
                Some(o) => o.1.push(i),
                None => out.push((l, vec![i])),
            }
        }
        if !out.is_empty() {
            return out;
        }
    }
    Vec::new()
}

pub fn shared(all: &[Target], f: &Found) -> Option<V3> {
    let at: V3 = all[*f.rows.first()?].at;
    f.rows.iter().all(|i| all[*i].at == at).then_some(at)
}

pub fn one(all: &[Target], f: &Found) -> Option<usize> {
    let first: usize = *f.rows.first()?;
    if !f.rows.iter().all(|i| unit(sub(all[*i].at, all[first].at)) == [0.0; 3]) {
        return None;
    }
    let faced: Vec<usize> = f.rows.iter().copied().filter(|i| all[*i].faced()).collect();
    let pool: &[usize] = if faced.is_empty() { &f.rows } else { &faced };
    let top: usize = pool[0];
    pool.iter().all(|i| sub(all[*i].forward(), all[top].forward()).iter().all(|d| d.abs() < 1e-6)).then_some(top)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(hash: u64, actor: &str, check: &str, kind: &str, x: f64) -> Target {
        let own = |s: &str| if s.is_empty() { Vec::new() } else { vec![s.to_string()] };
        Target { hash, actor: actor.into(), at: [x, 0.0, 0.0], checks: own(check), kinds: own(kind), file: "Static", ..Target::default() }
    }

    fn some() -> Vec<Target> {
        vec![t(1000001, "Obj_TBox_A", "KF Chest", "chest", 0.0), t(1000002, "Obj_TBox_A", "KF Chest Two", "chest", 5.0), t(1000003, "Obj_Tree_A", "", "trees", 9.0), t(1000004, "Obj_Tree_B", "", "trees", 12.0), t(1000005, "Enemy_Keese", "", "", 1.0)]
    }

    #[test]
    fn a_thing_is_found_by_hash_check_actor_and_kind() {
        let a: Vec<Target> = some();
        for (text, how, rows) in [
            ("1000003", "hash", vec![2usize]),
            ("0xF4241", "hash", vec![0]),
            ("kf chest", "check", vec![0]),
            ("Obj_TBox_A", "actor", vec![0, 1]),
            ("obj_tree*", "actor", vec![2, 3]),
            ("tree", "kind", vec![2, 3]),
            ("chests", "kind", vec![0, 1]),
            ("enemies", "kind", vec![4]),
            ("kf ch", "part of a check's name", vec![0, 1]),
            ("keese", "part of an actor's name", vec![4]),
            ("nothing", "", vec![]),
            ("*", "", vec![]),
        ] {
            assert_eq!(find(&a, text), Found { rows, how }, "{text}");
        }
    }

    #[test]
    fn a_centre_is_the_point_two_things_share_whichever_way_they_face() {
        let pots: Vec<Target> = vec![Target { turn: [0.0, 1.0, 0.0], ..t(1, "Obj_Pot_A", "", "", 3.0) }, t(2, "Obj_Pot_A", "", "", 3.0), t(3, "Obj_Pot_A", "", "", 4.0)];
        let f = |rows: Vec<usize>| Found { rows, how: "actor" };
        assert_eq!(shared(&pots, &f(vec![0, 1])), Some([3.0, 0.0, 0.0]));
        assert_eq!(one(&pots, &f(vec![0, 1])), None);
        assert_eq!(shared(&pots, &f(vec![0, 2])), None);
        assert_eq!(shared(&pots, &f(Vec::new())), None);
    }

    #[test]
    fn a_placement_s_scale_is_its_widest_sideways() {
        let n = |v: Vec<Node>| Node::Map(vec![("Scale".to_string(), Node::Arr(v))]);
        assert_eq!(grow(&n(vec![Node::F32(2.0), Node::F32(5.0), Node::F32(-3.0)])), 3.0);
        assert_eq!(grow(&n(vec![Node::F32(2.0)])), 1.0);
        assert_eq!(grow(&Node::Map(vec![("Scale".to_string(), Node::F32(1.5))])), 1.5);
        assert_eq!(grow(&Node::Map(Vec::new())), 1.0);
    }

    #[test]
    fn one_thing_is_told_from_several() {
        let mut a: Vec<Target> = some();
        let pick = |a: &[Target], t: &str| one(a, &find(a, t));
        assert_eq!(pick(&a, "KF Chest Two"), Some(1));
        assert_eq!(pick(&a, "Obj_TBox_A"), None);
        assert_eq!(pick(&a, "nothing"), None);
        a[1].at = a[0].at;
        assert_eq!(pick(&a, "Obj_TBox_A"), Some(0));
        a[1].turn = [0.0, 1.0, 0.0];
        assert_eq!(pick(&a, "Obj_TBox_A"), None);
        let mut b: Vec<Target> = vec![t(1000001, "Obj_Pot_A", "Pot", "pot", 0.0), t(1000002, "Obj_TBox_A", "Pot", "pot", 0.0)];
        b[0].turn = [0.0, 2.0, 0.0];
        assert_eq!(pick(&b, "Pot"), Some(1));
        b.push(t(1000003, "Obj_TBox_A", "Pot", "pot", 0.0));
        b[2].turn = [0.0, 1.0, 0.0];
        assert_eq!(pick(&b, "Pot"), None);
    }

    #[test]
    fn facing_is_a_quarter_turn_from_z_to_x() {
        let mut a: Target = t(1, "Obj_TBox_A", "", "", 0.0);
        assert_eq!(yaw(a.forward()), 0.0);
        a.turn = [0.0, std::f64::consts::FRAC_PI_2, 0.0];
        assert!((a.forward()[0] - 1.0).abs() < 1e-9);
        assert_eq!(yaw(a.forward()), 90.0);
        assert_eq!(yaw([0.0, 0.0, -1.0]), 180.0);
        assert_eq!(yaw([-0.0, 0.0, -1.0]), 180.0);
        assert_eq!(yaw([-1.0, 0.0, 0.0]), -90.0);
        assert!(a.faced() && !t(1, "Obj_Tree_A", "", "", 0.0).faced() && t(1, "Npc_Goron_A", "", "", 0.0).faced());
        for (n, faced) in [("Npc_A", true), ("Obj_Npc_A", false), ("Obj_TBoxPedestal_A", false), ("Obj_Signboard_A", true), ("Obj_SignBoard_A", true), ("Obj_Pot_A", false)] {
            assert_eq!(t(1, n, "", "", 0.0).faced(), faced, "{n}");
        }
        assert!(t(1, "Obj_EyeSwitch_A", "", "", 0.0).faced() && !t(1, "Obj_IceCave_SwitchShutter_A_02", "", "", 0.0).faced());
    }

    #[test]
    fn what_hangs_on_a_wall_is_turned_with_its_up_on_the_normal() {
        for n in [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [0.6, 0.0, -0.8], [-0.9, 0.2, 0.3], [0.5, -0.2, 0.7], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [1e-4, 1.0, -1e-4], [-1e-4, -1.0, 1e-4]] {
            let n: V3 = unit(n);
            let r: V3 = hang(n);
            let up: V3 = by(&euler(r), [0.0, 1.0, 0.0]);
            assert!(sub(up, n).iter().all(|x| x.abs() < 1e-7), "{n:?} {r:?} {up:?}");
            let told: Vec<f64> = vec(r).as_arr().unwrap().iter().filter_map(Json::as_f64).collect();
            let up: V3 = by(&euler(told.try_into().unwrap()), [0.0, 1.0, 0.0]);
            assert!(sub(up, n).iter().all(|x| x.abs() < 1e-3), "{n:?} {up:?}");
        }
    }

    #[test]
    fn a_check_is_found_whatever_its_case_and_by_its_hash() {
        let n: Names = Names::load().unwrap();
        let got: Vec<(String, Vec<usize>)> = checks(&n, "kf midos top left chest");
        assert_eq!(got.len(), 1);
        let h: &str = &n.entries[got[0].1[0]].hashes[0];
        assert_eq!(checks(&n, h)[0].0, got[0].0);
        assert!(checks(&n, "Midos").len() > 3);
        assert!(checks(&n, "no such check").is_empty() && checks(&n, "").is_empty());
    }
}
