use std::collections::BTreeSet as BS;
use std::fmt;

use crate::enemy_rando::data::{self as ed, Data as Ed, Gate as Eg, Placement as Pl, Scope as Sc, Source as Src};
use crate::enemy_rando::plan as plan;
use crate::enemy_rando::swap_why::Why as W;
use crate::error::{Error as E, Res};
use crate::settings::seed;

pub const MAX: usize = 200;
pub const SECTION: &str = "[enemies]";
pub const ITEMS: &str = "[items]";
pub const FLAG: &str = "--plando-enemy";
pub const PREFIX: &str = "Enemy_";
pub const SUGGEST: usize = 5;
pub const POINT: &str = "the point is checked at build, against the walk mesh and the placements of its room";
pub const SHAPE: &str ="hash=Kind, Map:hash=Kind, or either followed by @ x, y, z or @ x, y, z, yaw";

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub map: Option<String>,
    pub hash: u64,
    pub kind: String,
    pub at: Option<[f32; 3]>,
    pub yaw: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fixed {
    pub entry: Entry,
    pub from: String,
    pub warns: Vec<String>,
}

impl fmt::Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(m) = &self.map {
            write!(f, "{m}:")?;
        }
        write!(f, "{:016x}={}", self.hash, self.kind)?;
        if let Some(p) = self.at {
            write!(f, " @ {}, {}, {}", p[0], p[1], p[2])?;
        }
        if let Some(y) = self.yaw {
            write!(f, ", {y}")?;
        }
        Ok(())
    }
}

impl Entry {
    pub fn map(&self) -> &str {
        self.map.as_deref().unwrap_or("")
    }

    pub fn radians(&self) -> Option<f32> {
        self.yaw.map(|d| d.to_radians())
    }

    pub fn moves(&self) -> bool {
        self.at.is_some() || self.yaw.is_some()
    }
}

pub fn parse(s: &str) -> Res<Entry> {
    let bad = || E::Msg(format!("enemy plando entry {s:?} must look like {SHAPE}"));
    let (l, r): (&str, &str) = s.split_once('=').ok_or_else(bad)?;
    let (map, h): (Option<String>, &str) = match l.trim().rsplit_once(':') {
        Some((m, h)) => (Some(m.trim().to_string()), h.trim()),
        None => (None, l.trim()),
    };
    if map.as_deref() == Some("") {
        return Err(bad());
    }
    let hex: &str = h.strip_prefix("0x").unwrap_or(h);
    let hash: u64 = u64::from_str_radix(hex, 16).map_err(|_| bad())?;
    if let Some(k) = ed::data()?.keep(hash) {
        return Err(E::Msg(format!("enemy plando: {hash:016x} stays as it is and takes no plando: {k}")));
    }
    let (k, at): (&str, Option<&str>) = match r.split_once('@') {
        Some((k, a)) => (k.trim(), Some(a.trim())),
        None => (r.trim(), None),
    };
    if k.is_empty() || k.contains(char::is_whitespace) {
        return Err(bad());
    }
    let nums: Vec<f32> = match at {
        Some(a) => a.split(',').map(|x| x.trim().parse::<f32>().ok().filter(|v| v.is_finite()).ok_or_else(bad)).collect::<Res<Vec<f32>>>()?,
        None => Vec::new(),
    };
    let (at, yaw): (Option<[f32; 3]>, Option<f32>) = match nums.as_slice() {
        [] if at.is_none() => (None, None),
        [x, y, z] => (Some([*x, *y, *z]), None),
        [x, y, z, w] => (Some([*x, *y, *z]), Some(*w)),
        _ => return Err(bad()),
    };
    Ok(Entry { map, hash, kind: k.to_string(), at, yaw })
}

pub fn parse_all(lines: &[String]) -> Res<Vec<Entry>> {
    lines.iter().map(|l| parse(l)).collect()
}

pub fn kinds(d: &Ed) -> Vec<String> {
    let mut v: BS<String> = d.placeable().iter().map(|k| k.id.clone()).collect();
    v.extend(d.placements.iter().filter(|p| p.scope == Sc::Enemy && p.source == Src::Vanilla).map(|p| p.kind.clone()));
    v.extend(d.kinds.values().filter(|k| k.source == Src::Custom).map(|k| k.id.clone()));
    v.extend(crate::enemy_rando::write::BARE.iter().map(|s| s.to_string()));
    v.into_iter().collect()
}

pub fn kind_of(list: &[String], want: &str) -> Res<String> {
    let low: String = want.to_lowercase();
    let full: String = format!("{}{low}", PREFIX.to_lowercase());
    if let Some(k) = list.iter().find(|k| k.as_str() == want).or_else(|| list.iter().find(|k| k.to_lowercase() == low || k.to_lowercase() == full)) {
        return Ok(k.clone());
    }
    let bare: &str = low.strip_prefix(&PREFIX.to_lowercase()).unwrap_or(&low);
    let hits: Vec<&str> = list.iter().filter(|k| k.to_lowercase().contains(bare)).take(SUGGEST).map(|k| k.as_str()).collect();
    if hits.is_empty() {
        Err(E::Msg(format!("enemy plando: {want:?} is not a kind the enemy randomizer can place ({} kinds can be placed)", list.len())))
    } else {
        Err(E::Msg(format!("enemy plando: {want:?} is not a kind the enemy randomizer can place, did you mean {}?", hits.join(" or "))))
    }
}

pub fn hits<'a>(d: &'a Ed, e: &Entry) -> Vec<&'a Pl> {
    let mut v: Vec<&Pl> = d.at_hash(e.hash).into_iter().filter(|p| plan::names(e, p)).collect();
    v.sort_by(|a, b| a.id.cmp(&b.id));
    v
}

pub fn gates_of<'a>(d: &'a Ed, p: &Pl) -> Vec<&'a Eg> {
    d.gates.values().filter(|g| g.is_gate && g.watches.iter().any(|w| w.placement == p.id)).collect()
}

fn warn(e: &Entry, p: &Pl, w: W) -> String {
    format!("enemy plando: {} {:016x} ({} -> {}) is forced past {}: {}", e.map(), e.hash, p.kind, e.kind, w.key(), w.text())
}

fn logic(e: &Entry, p: &Pl, why: &str) -> String {
    format!("enemy plando: {} {:016x} ({} -> {}) is not in logic: {why}", e.map(), e.hash, p.kind, e.kind)
}

fn point(e: &Entry, p: &Pl) -> String {
    format!("enemy plando: {} {:016x} ({} -> {}): {POINT}", e.map(), e.hash, p.kind, e.kind)
}

pub fn checks(d: &Ed, e: &Entry, p: &Pl) -> Vec<String> {
    let Some(k) = d.kind(&e.kind) else {
        return Vec::new();
    };
    let mut ws: Vec<W> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    if !p.can_be_swapped {
        ws.push(W::Keep);
    }
    if e.kind == p.kind {
        ws.push(W::SameKind);
    }
    if !k.can_be_hand_placed {
        out.push(format!("enemy plando: {} {:016x} ({} -> {}) cannot be hand-placed: {}", e.map(), e.hash, p.kind, e.kind, k.cannot_be_placed_reason.as_deref().unwrap_or("the enemy data says it cannot be placed")));
    }
    if e.at.is_some() {
        out.push(point(e, p));
    } else if let Err(w) = ed::fit_why(k, p.spot.as_ref(), 1.0) {
        ws.push(w);
    } else if !plan::holds(d, k, p) {
        ws.push(W::Percher);
    } else if !plan::rails(k, p) {
        ws.push(W::FitRail);
    }
    for g in gates_of(d, p) {
        if !g.guards_can_be_swapped {
            ws.push(W::GateGuards);
        }
        if g.opens.is_none() || !g.guards_can_be_swapped {
            out.push(logic(e, p, &format!("the door of {} waits on this enemy and the enemy data does not trace what it opens or does not let its guards change, so the item logic is not changed for it", g.id)));
        }
    }
    let mut seen: BS<W> = BS::new();
    let mut lines: Vec<String> = ws.into_iter().filter(|w| seen.insert(*w)).map(|w| warn(e, p, w)).collect();
    lines.extend(out);
    lines
}

pub fn unhelped(d: &Ed, e: &Entry, p: &Pl) -> Option<String> {
    let k: &ed::Kind = d.kind(&e.kind)?;
    if k.can_kill.is_some() {
        return None;
    }
    let g: &Eg = gates_of(d, p).into_iter().find(|g| g.opens.is_some() && g.guards_can_be_swapped)?;
    Some(format!("enemy plando: {} {:016x} ({} -> {}): the door of {} waits on this enemy and the enemy data has no kill helper for {}, so the item logic cannot be asked what kills it", e.map(), e.hash, p.kind, e.kind, g.id, e.kind))
}

pub fn resolve(entries: &[Entry]) -> Res<Vec<Fixed>> {
    if entries.is_empty() {
        return Ok(Vec::new());
    }
    if entries.len() > MAX {
        return Err(E::Msg(format!("enemy plando: at most {MAX} entries are allowed")));
    }
    let d: &Ed = ed::data()?;
    let list: Vec<String> = kinds(d);
    let mut out: Vec<Fixed> = Vec::with_capacity(entries.len());
    let mut used: BS<String> = BS::new();
    for e in entries {
        let found: Vec<&Pl> = hits(d, e);
        let Some(first) = found.first() else {
            return Err(E::Msg(match &e.map {
                Some(m) => format!("enemy plando: {m} has no enemy placement with the hash {:016x}", e.hash),
                None => format!("enemy plando: no enemy placement in the game has the hash {:016x}", e.hash),
            }));
        };
        let maps: BS<&str> = found.iter().map(|p| p.map.as_str()).collect();
        if maps.len() > 1 {
            return Err(E::Msg(format!("enemy plando: the hash {:016x} is in {} maps ({}), write it as Map:{:016x}", e.hash, maps.len(), maps.iter().copied().collect::<Vec<&str>>().join(", "), e.hash)));
        }
        let kind: String = kind_of(&list, &e.kind)?;
        if let Some(p) = found.iter().find(|p| !used.insert(p.id.clone())) {
            return Err(E::Msg(format!("enemy plando: {} {:016x} is given more than once", p.map, e.hash)));
        }
        let entry: Entry = Entry { map: Some(e.map.clone().unwrap_or_else(|| first.map.clone())), hash: e.hash, kind, at: e.at, yaw: e.yaw };
        if !seed::ident_ok(&entry.to_string()) {
            return Err(E::Msg(format!("enemy plando: the entry {entry} is longer than {} bytes once written to the seed file", seed::MAX_ID_BYTES)));
        }
        let mut warns: Vec<String> = Vec::new();
        for p in &found {
            if let Some(m) = unhelped(d, &entry, p) {
                return Err(E::Msg(m));
            }
            for w in checks(d, &entry, p) {
                if !warns.contains(&w) {
                    warns.push(w);
                }
            }
        }
        out.push(Fixed { entry, from: first.kind.clone(), warns });
    }
    Ok(out)
}

pub fn report(fixed: &[Fixed]) -> Vec<String> {
    if fixed.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<String> = vec![format!("Enemy plando: {} enemy placements were fixed by hand.", fixed.len())];
    out.extend(fixed.iter().flat_map(|f| f.warns.iter().cloned()));
    out
}

pub fn spoiler(fixed: &[Fixed]) -> String {
    if fixed.is_empty() {
        return String::new();
    }
    let mut t: String = format!("Enemy plando, {} placed\n", fixed.len());
    for f in fixed {
        let e: &Entry = &f.entry;
        let at: String = match (e.at, e.yaw) {
            (Some(p), Some(y)) => format!(" at {}, {}, {} facing {y} degrees", p[0], p[1], p[2]),
            (Some(p), None) => format!(" at {}, {}, {}", p[0], p[1], p[2]),
            _ => " at its own spot".to_string(),
        };
        t.push_str(&format!("  {} {:016x}: {} -> {}{at}\n", e.map(), e.hash, f.from, e.kind));
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> &'static Ed {
        ed::data().unwrap()
    }

    fn free(kind: &str) -> &'static Pl {
        data().placements.iter().find(|p| p.kind == kind && p.can_be_swapped && p.hash.is_some() && p.scope == Sc::Enemy && p.source == Src::Vanilla && !p.id.contains('/') && data().at_hash(p.hash.unwrap()).len() == 1).unwrap()
    }

    fn entry(p: &Pl, kind: &str) -> Entry {
        Entry { map: Some(p.map.clone()), hash: p.hash.unwrap(), kind: kind.to_string(), at: None, yaw: None }
    }

    #[test]
    fn entries_read_a_hash_a_kind_and_an_optional_map_point_and_facing() {
        let a: Entry = parse(" 0cd202c9be7130c3 = Enemy_Keese ").unwrap();
        assert_eq!(a, Entry { map: None, hash: 0x0cd2_02c9_be71_30c3, kind: "Enemy_Keese".to_string(), at: None, yaw: None });
        let b: Entry = parse("Graveyard_Child:0x174b4ee636f68a3b=Stalfos @ 1.5, -2, 30.25").unwrap();
        assert_eq!(b, Entry { map: Some("Graveyard_Child".to_string()), hash: 0x174b_4ee6_36f6_8a3b, kind: "Stalfos".to_string(), at: Some([1.5, -2.0, 30.25]), yaw: None });
        let c: Entry = parse("1=Enemy_Wolfos@0,0,0,90").unwrap();
        assert_eq!((c.at, c.yaw), (Some([0.0, 0.0, 0.0]), Some(90.0)));
        assert!((c.radians().unwrap() - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!(c.moves() && !a.moves());
        for x in [a, b, c] {
            assert_eq!(parse(&x.to_string()).unwrap(), x, "{x}");
        }
        for bad in ["", "nothing", "=Enemy_Keese", "zz=Enemy_Keese", "1=", "1=Enemy Keese", ":1=Enemy_Keese", "1=Enemy_Keese @", "1=Enemy_Keese @ 1, 2", "1=Enemy_Keese @ 1, 2, 3, 4, 5", "1=Enemy_Keese @ 1, nan, 3", "1=Enemy_Keese @ 1, x, 3"] {
            let e: String = parse(bad).unwrap_err().to_string();
            assert!(e.contains("must look like"), "{bad}: {e}");
        }
    }

    #[test]
    fn kinds_are_found_with_or_without_the_prefix_and_unknown_ones_are_named() {
        let list: Vec<String> = kinds(data());
        println!("enemy plando accepts {} kinds: {}", list.len(), list.join(", "));
        assert!(list.len() >= 61, "{}", list.len());
        for k in ["Enemy_Stalfos", "Enemy_Wallmaster", "Enemy_Keese", "Enemy_Skullwalltula", "Enemy_Octorok", "Enemy_IronKnuckle_Silver", "Enemy_Moblin"] {
            assert!(list.iter().any(|x| x == k), "{k}");
        }
        for k in &list {
            assert!(data().kind(k).is_some(), "{k}");
            assert!(!k.starts_with("Enemy_DungeonBoss"), "{k}");
        }
        for k in ["Enemy_Skulltula_Gold", "Enemy_Scrub_Business_Seed", "Enemy_DungeonBoss_Goma", "Enemy_Amos_Dictionary"] {
            assert!(!list.iter().any(|x| x == k), "{k}");
        }
        for k in data().placeable() {
            assert!(list.contains(&k.id), "{}", k.id);
        }
        assert_eq!(kind_of(&list, "Enemy_Stalfos").unwrap(), "Enemy_Stalfos");
        assert_eq!(kind_of(&list, "stalfos").unwrap(), "Enemy_Stalfos");
        let e: String = kind_of(&list, "Enemy_DungeonBoss_Goma").unwrap_err().to_string();
        assert!(e.contains("Enemy_DungeonBoss_Goma") && e.contains("is not a kind"), "{e}");
        let near: String = kind_of(&list, "Stalf").unwrap_err().to_string();
        assert!(near.contains("did you mean") && near.contains("Enemy_Stalfos"), "{near}");
    }

    #[test]
    fn an_unknown_or_doubled_or_shared_hash_stops_generation_naming_it() {
        let e: String = resolve(&[parse("0123456789abcdef=Enemy_Keese").unwrap()]).unwrap_err().to_string();
        assert!(e.contains("0123456789abcdef") && e.contains("no enemy placement"), "{e}");
        let s: &Pl = free("Enemy_Keese");
        let one: String = format!("{}:{:016x}=Enemy_Wolfos", s.map, s.hash.unwrap());
        let twice: String = resolve(&[parse(&one).unwrap(), parse(&one).unwrap()]).unwrap_err().to_string();
        assert!(twice.contains("more than once"), "{twice}");
        let wrong: String = resolve(&[parse(&format!("NoSuchMap:{:016x}=Enemy_Wolfos", s.hash.unwrap())).unwrap()]).unwrap_err().to_string();
        assert!(wrong.contains("NoSuchMap has no enemy placement"), "{wrong}");
        let kind: String = resolve(&[parse(&format!("{:016x}=Enemy_NoSuchKind", s.hash.unwrap())).unwrap()]).unwrap_err().to_string();
        assert!(kind.contains("Enemy_NoSuchKind"), "{kind}");
        let mut by: std::collections::BTreeMap<u64, BS<&str>> = std::collections::BTreeMap::new();
        for x in data().placements.iter().filter(|p| p.can_be_swapped) {
            if let Some(h) = x.hash {
                by.entry(h).or_default().insert(&x.map);
            }
        }
        if let Some((h, _)) = by.iter().find(|(_, v)| v.len() > 1) {
            let direct: Entry = Entry { map: None, hash: *h, kind: "Enemy_Wolfos".to_string(), at: None, yaw: None };
            let e: String = resolve(&[direct]).unwrap_err().to_string();
            assert!(e.contains("write it as Map:"), "{e}");
        }
        assert!(data().placements.iter().filter(|p| p.can_be_swapped).all(|p| p.hash.is_none_or(|h| data().at_hash(h).len() == 1)));
        let one: &Pl = data().placements.iter().find(|p| p.kind != "Enemy_Keese" && p.can_be_swapped && p.hash.is_some() && p.scope == Sc::Enemy && p.source == Src::Vanilla && !p.id.contains('/') && gates_of(data(), p).is_empty()).unwrap();
        let named: Vec<Fixed> = resolve(&[Entry { map: None, hash: one.hash.unwrap(), kind: "Enemy_Keese".to_string(), at: None, yaw: None }]).unwrap();
        assert_eq!(named[0].entry.map.as_deref(), Some(one.map.as_str()));
    }

    #[test]
    fn a_forced_entry_reports_each_rule_it_skips_and_a_fitting_one_reports_none() {
        let d: &Ed = data();
        let mut bad: usize = 0;
        for p in d.placements.iter().filter(|p| p.can_be_swapped && p.scope == Sc::Enemy && p.source == Src::Vanilla && p.kind != "Enemy_Octorok" && gates_of(d, p).is_empty()) {
            let k: &ed::Kind = d.kind("Enemy_Octorok").unwrap();
            let w: Vec<String> = checks(d, &entry(p, "Enemy_Octorok"), p);
            let misfit: bool = !ed::fits(k, p);
            assert_eq!(w.iter().any(|l| l.contains("is forced past fit_")), misfit, "{}: {w:?}", p.id);
            if misfit {
                bad += 1;
            }
        }
        println!("{bad} places refuse an Octorok");
        assert!(bad > 0);
        let s: &Pl = free("Enemy_Keese");
        let same: Vec<String> = checks(d, &entry(s, "Enemy_Keese"), s);
        assert!(same.iter().any(|l| l.contains(W::SameKind.key())), "{same:?}");
        let mut fitting: usize = 0;
        for p in d.placements.iter().filter(|p| p.can_be_swapped && p.scope == Sc::Enemy && p.source == Src::Vanilla && gates_of(d, p).is_empty()) {
            let Some(to) = d.placeable().into_iter().find(|k| k.id != p.kind && ed::fits(k, p) && plan::holds(d, k, p)) else {
                continue;
            };
            assert_eq!(checks(d, &entry(p, &to.id), p), Vec::<String>::new(), "{} -> {}", p.id, to.id);
            fitting += 1;
        }
        println!("{fitting} Wolfos places take a fitting kind with no warning");
        assert!(fitting > 0);
    }

    #[test]
    fn a_forced_kind_in_a_kill_room_needs_a_kill_helper_or_the_entry_is_refused() {
        let d: &Ed = data();
        let g: &Eg = d.gates.values().find(|g| g.is_gate && g.guards_can_be_swapped && g.opens.is_some() && g.watches.iter().any(|w| d.placement(&w.placement).is_some_and(|p| p.can_be_swapped && p.hash.is_some() && p.kind != "Enemy_Wolfos"))).unwrap();
        let p: &Pl = g.watches.iter().filter_map(|w| d.placement(&w.placement)).find(|p| p.can_be_swapped && p.hash.is_some() && p.kind != "Enemy_Wolfos").unwrap();
        assert!(d.kind("Enemy_Wolfos").unwrap().can_kill.is_some());
        let ok: Vec<Fixed> = resolve(&[entry(p, "Enemy_Wolfos")]).unwrap();
        assert!(!ok[0].warns.iter().any(|l| l.contains("is not in logic")), "{:?}", ok[0].warns);
        let bare: &ed::Kind = d.kinds.values().find(|k| k.can_kill.is_none() && k.can_be_randomly_placed).or_else(|| d.kinds.values().find(|k| k.can_kill.is_none() && kinds(d).contains(&k.id))).unwrap();
        let e: String = resolve(&[entry(p, &bare.id)]).unwrap_err().to_string();
        assert!(e.contains(&g.id) && e.contains("no kill helper") && e.contains(&bare.id), "{e}");
    }

    #[test]
    fn a_forced_kind_at_a_gate_that_is_not_traced_or_has_fixed_guards_says_the_logic_is_not_changed() {
        let d: &Ed = data();
        let g: &Eg = d.gates.values().find(|g| g.is_gate && (g.opens.is_none() || !g.guards_can_be_swapped) && g.watches.iter().any(|w| d.placement(&w.placement).is_some_and(|p| p.can_be_swapped && p.hash.is_some()))).unwrap();
        let p: &Pl = g.watches.iter().filter_map(|w| d.placement(&w.placement)).find(|p| p.can_be_swapped && p.hash.is_some() && p.kind != "Enemy_Wolfos").unwrap();
        let w: Vec<String> = checks(d, &entry(p, "Enemy_Wolfos"), p);
        assert!(w.iter().any(|l| l.contains("is not in logic") && l.contains(&g.id)), "{w:?}");
    }

    #[test]
    fn a_point_leaves_the_fit_of_the_old_spot_unjudged_and_says_it_is_checked_at_build() {
        let d: &Ed = data();
        let k: &ed::Kind = d.kind("Enemy_Octorok").unwrap();
        let p: &Pl = d.placements.iter().find(|p| p.can_be_swapped && p.scope == Sc::Enemy && p.source == Src::Vanilla && p.kind != "Enemy_Octorok" && gates_of(d, p).is_empty() && !ed::fits(k, p)).unwrap();
        let here: Entry = entry(p, "Enemy_Octorok");
        let there: Entry = Entry { at: Some([1.0, 2.0, 3.0]), ..here.clone() };
        let a: Vec<String> = checks(d, &here, p);
        let b: Vec<String> = checks(d, &there, p);
        println!("own spot: {a:?}\nmoved: {b:?}");
        assert!(a.iter().any(|l| l.contains("is forced past fit_")) && !a.iter().any(|l| l.contains(POINT)), "{a:?}");
        assert!(!b.iter().any(|l| l.contains("is forced past fit_")), "{b:?}");
        assert_eq!(b.iter().filter(|l| l.contains(POINT)).count(), 1, "{b:?}");
        let same: Entry = Entry { kind: p.kind.clone(), ..there };
        assert!(checks(d, &same, p).iter().any(|l| l.contains(W::SameKind.key())));
    }

    #[test]
    fn a_kind_the_game_places_no_enemy_of_and_the_bag_refuses_is_refused_at_generate_by_name() {
        let d: &Ed = data();
        let s: &Pl = free("Enemy_Keese");
        let list: Vec<String> = kinds(d);
        let bad: Vec<&str> = d.kinds.keys().map(|k| k.as_str()).filter(|k| !list.iter().any(|x| x == k)).collect();
        println!("{} kinds are refused at generate: {}", bad.len(), bad.join(", "));
        assert!(!bad.is_empty());
        for g in &bad {
            let e: String = resolve(&[parse(&format!("{}:{:016x}={g}", s.map, s.hash.unwrap())).unwrap()]).unwrap_err().to_string();
            assert!(e.contains(g) && e.contains("is not a kind"), "{e}");
        }
        assert!(resolve(&[parse(&format!("{}:{:016x}=Enemy_Wolfos", s.map, s.hash.unwrap())).unwrap()]).is_ok());
        let w: Vec<String> = resolve(&[parse(&format!("{}:{:016x}=Enemy_Wallmaster", s.map, s.hash.unwrap())).unwrap()]).unwrap()[0].warns.clone();
        assert!(w.iter().any(|l| l.contains("hand-placed")), "{w:?}");
    }

    #[test]
    fn an_entry_too_long_for_the_seed_file_stops_generation() {
        let s: &Pl = free("Enemy_Keese");
        let tiny: f32 = 1e-30;
        let e: Entry = Entry { map: Some(s.map.clone()), hash: s.hash.unwrap(), kind: "Enemy_Wolfos".to_string(), at: Some([tiny, tiny, tiny]), yaw: Some(tiny) };
        assert!(e.to_string().len() > seed::MAX_ID_BYTES, "{e}");
        assert_eq!(parse(&e.to_string()).unwrap(), e);
        let err: String = resolve(std::slice::from_ref(&e)).unwrap_err().to_string();
        assert!(err.contains("longer than") && err.contains(&format!("{:016x}", s.hash.unwrap())), "{err}");
        let short: Entry = Entry { at: Some([1.0, 2.0, 3.0]), yaw: None, ..e };
        let ok: Vec<Fixed> = resolve(std::slice::from_ref(&short)).unwrap();
        assert!(seed::ident_ok(&ok[0].entry.to_string()));
    }

    #[test]
    fn no_entries_change_nothing() {
        assert!(resolve(&[]).unwrap().is_empty());
        assert!(report(&[]).is_empty() && spoiler(&[]).is_empty());
    }

    #[test]
    fn a_resolved_entry_names_its_placement_the_report_and_the_spoiler() {
        let s: &Pl = free("Enemy_Keese");
        let e: Entry = Entry { at: Some([1.0, 2.0, 3.0]), yaw: Some(90.0), ..entry(s, "stalfos") };
        let f: Vec<Fixed> = resolve(&[e]).unwrap();
        assert_eq!((f[0].entry.kind.as_str(), f[0].from.as_str()), ("Enemy_Stalfos", "Enemy_Keese"));
        let r: Vec<String> = report(&f);
        assert!(r[0].contains("1 enemy placements were fixed by hand"), "{r:?}");
        assert!(spoiler(&f).contains("Enemy_Keese -> Enemy_Stalfos at 1, 2, 3 facing 90 degrees"));
    }

    #[test]
    fn plando_onto_a_kept_placement_is_refused_with_its_why() {
        let d: &Ed = data();
        for p in d.kept().into_iter().filter(|p| p.hash.is_some()) {
            let h: u64 = p.hash.unwrap();
            let why: &str = p.cannot_be_swapped_reason.as_deref().unwrap();
            for s in [format!("{h:016x}=Enemy_Keese"), format!("{}:{h:x}=Enemy_Keese @ 1, 2, 3", p.map)] {
                let e: String = parse(&s).unwrap_err().to_string();
                assert!(e.contains("takes no plando") && e.contains(why), "{s}: {e}");
            }
        }
        let f: &Pl = d.placements.iter().find(|p| p.can_be_swapped && p.hash.is_some()).unwrap();
        assert!(parse(&format!("{:016x}=Enemy_Keese", f.hash.unwrap())).is_ok());
    }
}
