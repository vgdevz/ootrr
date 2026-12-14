use std::collections::{BTreeMap as Tree, BTreeSet as Set, HashMap as Map};

use crate::enemy_rando::crowd::{self as cw, Crowd as Cr, Near as Nr};
use crate::enemy_rando::data::{self as ed, Age, Data, Kind, Placement, Scope, Source, RANK_MIN};
use crate::custom_enemies::moblin_spear as rl;
use crate::enemy_rando::write::clings as cl;
use crate::enemy_rando::swap_mix::{self as mx, Mix, RANKS};
use crate::enemy_rando::swap_plando::Entry;
use crate::error::{Error as E, Res};
use crate::rng::Rng;

pub const PASSES: usize = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    pub id: String,
    pub map: String,
    pub hash: u64,
    pub from: String,
    pub to: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Keep {
    NotSwappable,
    GateNotTraced,
    GateGuardsOff,
    NotPlaceable,
    NoKindFits,
    DrewOwnKind,
    Cap,
    NoTrade,
    Crowd,
}

impl Keep {
    pub fn name(self) -> &'static str {
        match self {
            Keep::NotSwappable => "can_be_swapped false",
            Keep::GateNotTraced => "gate not traced",
            Keep::GateGuardsOff => "gate guards_can_be_swapped false",
            Keep::NotPlaceable => "shuffle: its kind has can_be_placed false",
            Keep::NoKindFits => "no kind fits",
            Keep::DrewOwnKind => "drew_its_own_kind",
            Keep::Cap => "max_per_room",
            Keep::NoTrade => "shuffle: no spot to trade with",
            Keep::Crowd => "max_kinds_per_map",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub picks: Vec<Pick>,
    pub kept: Vec<(String, Keep)>,
    pub warn: Vec<String>,
}

pub struct Fits<'a> {
    pub at: Vec<Vec<&'a Kind>>,
    pub near: Nr<'a>,
    pub placed: usize,
}

type Room<'a> = (&'a str, Option<i64>);

pub fn present(d: &Data) -> impl Iterator<Item = (usize, &Placement)> + '_ {
    d.placements.iter().enumerate().filter(|(_, p)| p.source == Source::Vanilla && p.scope == Scope::Enemy)
}

pub fn termed(d: &Data) -> Set<&str> {
    d.gates.values().filter(|g| g.is_gate && g.guards_can_be_swapped && g.opens.is_some()).flat_map(|g| g.watches.iter().map(|w| w.placement.as_str())).collect()
}

pub fn gate_refusal(d: &Data, k: &Kind, p: &Placement) -> Option<String> {
    if k.can_kill.is_some() {
        return None;
    }
    let g: &str = d.gates.iter().find(|x| x.1.is_gate && x.1.guards_can_be_swapped && x.1.opens.is_some() && x.1.watches.iter().any(|w| w.placement == p.id))?.0.as_str();
    Some(format!("{} has no kill helper, so the item logic cannot be asked what kills it at {}, which the door of {g} waits on", k.id, p.id))
}

pub fn fits_of(d: &Data) -> Fits<'_> {
    let pool: Vec<&Kind> = d.placeable();
    let mut at: Vec<Vec<&Kind>> = vec![Vec::new(); d.placements.len()];
    for (i, p) in present(d) {
        at[i] = pool.iter().copied().filter(|k| gate_refusal(d, k, p).is_none() && ed::fit_why(k, p.spot.as_ref(), 1.0).is_ok() && holds(d, k, p) && rails(k, p)).collect();
    }
    let (ps, kept, placed): (Vec<&Placement>, Vec<bool>, usize) = layout(d, present(d).map(|x| x.1).collect(), standing(d).collect());
    Fits { at, near: Nr::of(ps, &kept), placed }
}

pub fn fixed(d: &Data) -> Set<&str> {
    let mut s: Set<&str> = d.gates.iter().filter(|x| x.0.starts_with("extra/gate_") && !x.1.guards_can_be_swapped).flat_map(|x| x.1.watches.iter().map(|w| w.placement.as_str())).collect();
    s.extend(standing(d).filter(|p| !p.can_be_swapped).map(|p| p.id.as_str()));
    s
}

fn layout<'a>(d: &'a Data, first: Vec<&'a Placement>, rest: Vec<&'a Placement>) -> (Vec<&'a Placement>, Vec<bool>, usize) {
    let fx: Set<&str> = fixed(d);
    let gk: Map<&str, Keep> = gate_keeps(d);
    let (stay, free): (Vec<&Placement>, Vec<&Placement>) = rest.into_iter().partition(|p| fx.contains(p.id.as_str()));
    let (guard, free): (Vec<&Placement>, Vec<&Placement>) = free.into_iter().partition(|p| p.gate.is_some());
    let placed: usize = first.len() + stay.len() + guard.len();
    let mut res: Vec<bool> = first.iter().map(|p| !p.can_be_swapped || gk.contains_key(p.id.as_str())).collect();
    res.extend(stay.iter().map(|_| true));
    res.extend(guard.iter().map(|_| false));
    res.resize(placed + free.len(), false);
    (first.into_iter().chain(stay).chain(guard).chain(free).collect(), res, placed)
}

pub fn standing(d: &Data) -> impl Iterator<Item = &Placement> + '_ {
    d.placements.iter().filter(|p| p.source == Source::Extra && p.gate.is_some()).chain(always(d))
}

fn always(d: &Data) -> impl Iterator<Item = &Placement> + '_ {
    d.placements.iter().filter(|p| p.source == Source::Extra && p.scope == Scope::Enemy && p.setting.as_deref() == Some("more_enemies") && p.always)
}

fn weigh(w: &[u32; RANKS], ks: &[&Kind]) -> Vec<u64> {
    ks.iter().map(|k| w[(k.rank.unwrap_or(mx::NO_RANK) - RANK_MIN) as usize] as u64).collect()
}

fn calm<'a>(c: &Cr<'a, '_>, v: usize, w: &[u32; RANKS], ok: &[&'a Kind], own: &str, rng: &mut Rng) -> Option<&'a Kind> {
    let here: Set<&str> = c.here(v);
    let mut alt: Vec<&'a Kind> = ok.iter().copied().filter(|k| k.id != own && here.contains(k.id.as_str()) && c.fits(v, &k.id)).collect();
    if alt.iter().any(|k| c.native(v, &k.id)) {
        alt.retain(|k| c.native(v, &k.id));
    }
    let ws: Vec<u64> = weigh(w, &alt);
    let total: u64 = ws.iter().sum();
    if total == 0 {
        return None;
    }
    Some(alt[mx::at(&ws, rng.below(total))])
}

pub fn rails(k: &Kind, p: &Placement) -> bool {
    !rl::walks(k) || p.spot.as_ref().is_some_and(rl::room_for)
}

pub fn holds(d: &Data, k: &Kind, p: &Placement) -> bool {
    if !cl(k) {
        return true;
    }
    let own: bool = d.kind(&p.kind).is_some_and(|f| cl(f) && f.anchors.iter().all(|a| k.anchors.contains(a)));
    let near: bool = p.spot.as_ref().and_then(|s| s.nearest_open).is_some_and(|o| o.distance <= ed::REGION + ed::SLACK && k.anchors.contains(&o.anchor));
    own || near
}

pub fn gate_keeps(d: &Data) -> Map<&str, Keep> {
    let mut m: Map<&str, Keep> = Map::new();
    for g in d.gates.values().filter(|g| g.is_gate) {
        let why: Option<Keep> = if g.opens.is_none() {
            Some(Keep::GateNotTraced)
        } else if !g.guards_can_be_swapped {
            Some(Keep::GateGuardsOff)
        } else {
            None
        };
        let Some(k) = why else {
            continue;
        };
        for w in &g.watches {
            let e: &mut Keep = m.entry(w.placement.as_str()).or_insert(k);
            *e = (*e).min(k);
        }
    }
    m
}

pub fn plan(seed: &str, mix: Mix, d: &Data, forced: &[Entry]) -> Res<Vec<Pick>> {
    Ok(planned(seed, mix, d, &fits_of(d), forced)?.picks)
}

fn cap(d: &Data, kind: &str) -> u32 {
    d.kind(kind).and_then(|k| k.max_per_room).unwrap_or(u32::MAX)
}

fn room(p: &Placement) -> Room<'_> {
    (p.map.as_str(), p.room)
}

pub const PER_MAP: &[(&str, u32)] = &[];

fn per_map(kind: &str) -> u32 {
    PER_MAP.iter().find(|x| x.0 == kind).map_or(u32::MAX, |x| x.1)
}

fn labels(p: &Placement) -> Vec<String> {
    cw::sides(p.age).iter().map(|s| cw::label(&p.map, *s)).collect()
}

struct Maps {
    n: Map<(String, String), u32>,
}

impl Maps {
    fn of(d: &Data, picks: &[Pick], gate: &[Pick]) -> Maps {
        let to: Map<&str, &str> = picks.iter().chain(gate).map(|k| (k.id.as_str(), k.to.as_str())).collect();
        let mut m: Maps = Maps { n: Map::new() };
        for p in present(d).map(|x| x.1).chain(standing(d)) {
            m.add(p, to.get(p.id.as_str()).copied().unwrap_or(p.kind.as_str()), true);
        }
        m
    }

    fn add(&mut self, p: &Placement, kind: &str, up: bool) {
        if per_map(kind) == u32::MAX {
            return;
        }
        for l in labels(p) {
            let c: &mut u32 = self.n.entry((l, kind.to_string())).or_insert(0);
            *c = if up { *c + 1 } else { c.saturating_sub(1) };
        }
    }

    fn has_room(&self, p: &Placement, kind: &str) -> bool {
        let cap: u32 = per_map(kind);
        cap == u32::MAX || labels(p).into_iter().all(|l| self.n.get(&(l, kind.to_string())).copied().unwrap_or(0) < cap)
    }

    fn put(&mut self, p: &Placement, from: &str, to: &str) {
        self.add(p, from, false);
        self.add(p, to, true);
    }
}

struct Rooms<'a> {
    n: Tree<Room<'a>, Tree<&'a str, u32>>,
}

impl<'a> Rooms<'a> {
    fn of(d: &'a Data) -> Rooms<'a> {
        let mut n: Tree<Room<'a>, Tree<&'a str, u32>> = Tree::new();
        for (_, p) in present(d) {
            *n.entry(room(p)).or_default().entry(p.kind.as_str()).or_insert(0) += 1;
        }
        Rooms { n }
    }

    fn room_for(&self, d: &Data, r: Room<'a>, kind: &str) -> bool {
        r.1.is_none() || self.n.get(&r).and_then(|m| m.get(kind)).copied().unwrap_or(0) < cap(d, kind)
    }

    fn put(&mut self, r: Room<'a>, from: &'a str, to: &'a str) {
        let m: &mut Tree<&'a str, u32> = self.n.entry(r).or_default();
        if let Some(c) = m.get_mut(from) {
            *c = c.saturating_sub(1);
        }
        *m.entry(to).or_insert(0) += 1;
    }
}

pub fn names(e: &Entry, p: &Placement) -> bool {
    let Some(m) = e.map.as_deref() else {
        return true;
    };
    if m == p.map {
        return true;
    }
    match (m.strip_suffix("_Child"), m.strip_suffix("_Adult")) {
        (Some(s), _) => s == p.map && p.age != ed::Age::Adult,
        (_, Some(s)) => s == p.map && p.age != ed::Age::Child,
        _ => false,
    }
}

pub fn planned<'a>(seed: &str, mix: Mix, d: &'a Data, f: &Fits<'a>, forced: &'a [Entry]) -> Res<Plan> {
    let mut out: Plan = Plan::default();
    let mut rooms: Rooms<'a> = Rooms::of(d);
    let mut maps: Maps = Maps::of(d, &[], &[]);
    let mut c: Cr<'a, '_> = Cr::new(&f.near, f.placed);
    let mut done: Set<&str> = Set::new();
    let mut set: Vec<(&Entry, usize, usize)> = Vec::new();
    for e in forced {
        let hit: Vec<&Placement> = d.at_hash(e.hash).into_iter().filter(|p| names(e, p)).collect();
        if hit.is_empty() {
            return Err(E::Msg(format!("enemy plan: the forced entry {e} names no placement in {}", ed::PLACEMENTS_FILE)));
        }
        for p in hit {
            if !done.insert(p.id.as_str()) {
                continue;
            }
            if let Some(v) = c.node(&p.id) {
                set.push((e, v, c.kinds(v)));
                c.set(v, Some(e.kind.as_str()));
            }
            rooms.put(room(p), p.kind.as_str(), e.kind.as_str());
            maps.put(p, p.kind.as_str(), e.kind.as_str());
            if p.kind != e.kind || e.moves() {
                out.picks.push(Pick { id: p.id.clone(), map: p.map.clone(), hash: e.hash, from: p.kind.clone(), to: e.kind.clone() });
            }
        }
    }
    for (e, v, was) in set {
        let n: usize = c.kinds(v);
        if n > cw::MAX_KINDS && n > was {
            out.warn.push(format!("Enemy plando: {e} leaves {n} enemy kinds in its map at one age, counting the enemies they make (the cap is {}; more has crashed the game).", cw::MAX_KINDS));
        }
    }
    if mix == Mix::Vanilla {
        return Ok(out);
    }
    let gates: Map<&str, Keep> = gate_keeps(d);
    let mut open: Vec<(usize, &'a Placement)> = Vec::new();
    for (i, p) in present(d).filter(|(_, p)| !done.contains(p.id.as_str())) {
        let why: Option<Keep> = if !p.can_be_swapped {
            Some(Keep::NotSwappable)
        } else if let Some(k) = gates.get(p.id.as_str()) {
            Some(*k)
        } else {
            None
        };
        match why {
            Some(k) => out.kept.push((p.id.clone(), k)),
            None => open.push((i, p)),
        }
    }
    if mix == Mix::Shuffle {
        shuffle(seed, d, f, &open, &mut rooms, &mut maps, &mut c, &mut out);
    } else {
        draw(seed, mix, d, f, &open, &mut rooms, &mut maps, &mut c, &mut out)?;
    }
    Ok(out)
}

fn pick(p: &Placement, to: &str) -> Pick {
    Pick { id: p.id.clone(), map: p.map.clone(), hash: p.hash.unwrap_or(0), from: p.kind.clone(), to: to.to_string() }
}

fn row(mix: Mix) -> Res<[u32; RANKS]> {
    if !mix.ranked() {
        return Ok([1; RANKS]);
    }
    mx::weights()?.get(&mix).copied().ok_or_else(|| E::Msg(format!("enemy plan: {} has no weights in {}", mix.name(), mx::WEIGHTS_FILE)))
}

#[allow(clippy::too_many_arguments)]
fn draw<'a>(seed: &str, mix: Mix, d: &'a Data, f: &Fits<'a>, open: &[(usize, &'a Placement)], rooms: &mut Rooms<'a>, maps: &mut Maps, c: &mut Cr<'a, '_>, out: &mut Plan) -> Res<()> {
    let w: [u32; RANKS] = row(mix)?;
    for &(i, p) in open {
        if f.at[i].is_empty() {
            out.kept.push((p.id.clone(), Keep::NoKindFits));
            continue;
        }
        let ok: Vec<&Kind> = f.at[i].iter().copied().filter(|k| k.id == p.kind || (rooms.room_for(d, room(p), &k.id) && maps.has_room(p, &k.id))).collect();
        let ws: Vec<u64> = weigh(&w, &ok);
        let total: u64 = ws.iter().sum();
        if total == 0 {
            out.kept.push((p.id.clone(), Keep::Cap));
            continue;
        }
        let mut rng: Rng = Rng::from_text(&format!("enemy-plan|{seed}|{}", p.id));
        let mut k: &Kind = ok[mx::at(&ws, rng.below(total))];
        if k.id == p.kind {
            out.kept.push((p.id.clone(), Keep::DrewOwnKind));
            continue;
        }
        let v: Option<usize> = c.node(&p.id);
        if let Some(v) = v {
            if !c.fits(v, &k.id) {
                let Some(x) = calm(c, v, &w, &ok, &p.kind, &mut rng) else {
                    out.kept.push((p.id.clone(), Keep::Crowd));
                    continue;
                };
                k = x;
            }
            c.set(v, Some(k.id.as_str()));
        }
        rooms.put(room(p), p.kind.as_str(), k.id.as_str());
        maps.put(p, p.kind.as_str(), k.id.as_str());
        out.picks.push(pick(p, &k.id));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn shuffle<'a>(seed: &str, d: &'a Data, f: &Fits<'a>, open: &[(usize, &'a Placement)], rooms: &mut Rooms<'a>, maps: &mut Maps, c: &mut Cr<'a, '_>, out: &mut Plan) {
    let mut live: Vec<&'a Placement> = Vec::new();
    let mut fit: Vec<Set<&str>> = Vec::new();
    for &(i, p) in open {
        if !d.can_be_placed(&p.kind) {
            out.kept.push((p.id.clone(), Keep::NotPlaceable));
            continue;
        }
        live.push(p);
        fit.push(f.at[i].iter().map(|k| k.id.as_str()).collect());
    }
    let orig: Vec<&'a str> = live.iter().map(|p| p.kind.as_str()).collect();
    let mut cur: Vec<&'a str> = orig.clone();
    let mut rng: Rng = Rng::from_text(&format!("enemy-plan|{seed}|shuffle"));
    for _ in 0..PASSES {
        let mut order: Vec<usize> = (0..live.len()).filter(|i| cur[*i] == orig[*i]).collect();
        rng.shuffle(&mut order);
        for i in order {
            if cur[i] != orig[i] {
                continue;
            }
            let (ri, a): (Room<'a>, &'a str) = (room(live[i]), cur[i]);
            let mates: Vec<usize> = (0..live.len())
                .filter(|j| {
                    let (rj, b): (Room<'a>, &'a str) = (room(live[*j]), cur[*j]);
                    b != a && b != orig[i] && a != orig[*j] && fit[i].contains(b) && fit[*j].contains(a) && (ri == rj || (rooms.room_for(d, ri, b) && rooms.room_for(d, rj, a))) && (labels(live[i]) == labels(live[*j]) || (maps.has_room(live[i], b) && maps.has_room(live[*j], a)))
                })
                .collect();
            if mates.is_empty() {
                continue;
            }
            let j: usize = mates[rng.below(mates.len() as u64) as usize];
            let (rj, b): (Room<'a>, &'a str) = (room(live[j]), cur[j]);
            if let (Some(vi), Some(vj)) = (c.node(&live[i].id), c.node(&live[j].id)) {
                if !c.fits(vi, b) {
                    continue;
                }
                c.set(vi, Some(b));
                if !c.fits(vj, a) {
                    c.set(vi, Some(a));
                    continue;
                }
                c.set(vj, Some(a));
            }
            rooms.put(ri, a, b);
            rooms.put(rj, b, a);
            maps.put(live[i], a, b);
            maps.put(live[j], b, a);
            cur.swap(i, j);
        }
    }
    for (i, p) in live.iter().enumerate() {
        if cur[i] == orig[i] {
            out.kept.push((p.id.clone(), Keep::NoTrade));
        } else {
            out.picks.push(pick(p, cur[i]));
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Add {
    pub id: String,
    pub map: String,
    pub age: Age,
    pub room: Option<i64>,
    pub kind: String,
    pub pos: [f64; 3],
    pub rot_y: f64,
    pub scale: Option<f64>,
    pub behavior: Option<String>,
}

pub const MAX_EXTRAS_PER_ROOM: usize = 12;

pub fn extras(seed: &str, mix: Mix, extra_pct: i64, d: &Data, picks: &[Pick], gate: &[Pick]) -> Res<Vec<Add>> {
    if extra_pct <= 0 {
        return Ok(Vec::new());
    }
    let always: Vec<&Placement> = always(d).collect();
    let mut pool: Vec<&Placement> = d.placements.iter().filter(|p| p.source == Source::Extra && p.scope == Scope::Enemy && p.setting.as_deref() == Some("more_enemies") && !p.always).collect();
    let mut rng: Rng = Rng::from_text(&format!("enemy-extra|{seed}"));
    rng.shuffle(&mut pool);
    let share: f64 = (extra_pct as f64 / 900.0).clamp(0.0, 1.0);
    let take: usize = ((pool.len() as f64) * share).round() as usize;
    let n_always: usize = always.len();
    let active: Vec<&Placement> = always.into_iter().chain(pool.into_iter().take(take)).collect();
    let bag: Vec<&Kind> = d.placeable();
    let w: [u32; RANKS] = row(mix)?;
    let base: Vec<&Placement> = present(d).map(|x| x.1).collect();
    let from: usize = base.len();
    let mut held: Vec<&Placement> = Vec::new();
    for k in gate {
        if let Some(p) = d.placement(&k.id).filter(|p| p.source != Source::Vanilla && !held.iter().any(|h| h.id == p.id)) {
            held.push(p);
        }
    }
    let (ps, mut kept, placed): (Vec<&Placement>, Vec<bool>, usize) = layout(d, base, held.iter().copied().chain(active.iter().take(n_always).copied()).collect());
    kept.resize(kept.len() + active.len().saturating_sub(n_always), false);
    let g: Nr = Nr::of(ps.into_iter().chain(active.iter().skip(n_always).copied()).collect(), &kept);
    let mut c: Cr = Cr::new(&g, placed);
    for k in picks {
        if let Some(v) = c.node(&k.id).filter(|v| *v < from) {
            c.set(v, Some(k.to.as_str()));
        }
    }
    for k in gate {
        if let Some(v) = c.node(&k.id).filter(|v| *v >= from && held.iter().any(|h| h.id == k.id)) {
            c.set(v, Some(k.to.as_str()));
        }
    }
    let mut maps: Maps = Maps::of(d, picks, gate);
    let mut out: Vec<Add> = Vec::with_capacity(active.len());
    for p in active {
        let mut kind: &str = p.kind.as_str();
        let mut ok: Vec<&Kind> = Vec::new();
        let mut r: Rng = Rng::from_text(&format!("enemy-extra|{seed}|{}", p.id));
        if mix.on() && p.can_be_swapped {
            ok = bag.iter().copied().filter(|k| gate_refusal(d, k, p).is_none() && ed::fit_why(k, p.spot.as_ref(), 1.0).is_ok() && holds(d, k, p) && rails(k, p) && ((p.always && k.id == p.kind) || maps.has_room(p, &k.id))).collect();
            let ws: Vec<u64> = weigh(&w, &ok);
            let total: u64 = ws.iter().sum();
            if total > 0 {
                kind = ok[mx::at(&ws, r.below(total))].id.as_str();
            }
        }
        if !(p.always && kind == p.kind) && !maps.has_room(p, kind) {
            continue;
        }
        if let Some(v) = c.node(&p.id) {
            if !c.fits(v, kind) {
                match calm(&c, v, &w, &ok, "", &mut r) {
                    Some(k) => kind = k.id.as_str(),
                    None if p.always || c.fits(v, &p.kind) => kind = p.kind.as_str(),
                    None => continue,
                }
            }
            if !(p.always && kind == p.kind) && !maps.has_room(p, kind) {
                continue;
            }
            c.set(v, Some(kind));
        }
        maps.put(p, if p.always { p.kind.as_str() } else { "" }, kind);
        out.push(Add { id: p.id.clone(), map: p.map.clone(), age: p.age, room: p.room, kind: kind.to_string(), pos: [p.pos[0], d.lifted_at(kind, &p.id, p.pos[1]), p.pos[2]], rot_y: p.rot_y, scale: p.scale, behavior: p.behavior.clone() });
    }
    Ok(out)
}

pub fn extra_gate_picks(seed: &str, mix: Mix, active_ids: &[u8], d: &Data, base: &[Pick]) -> Res<Vec<Pick>> {
    if active_ids.is_empty() {
        return Ok(Vec::new());
    }
    let bag: Vec<&Kind> = d.placeable();
    let w: [u32; RANKS] = row(mix)?;
    let mut guards: Vec<(&Placement, bool)> = Vec::new();
    for &id in active_ids {
        let gid: String = format!("extra/gate_{id:02}");
        let Some(g) = d.gates.get(&gid) else {
            continue;
        };
        for watch in &g.watches {
            if let Some(p) = d.placement(&watch.placement) {
                guards.push((p, g.guards_can_be_swapped));
            }
        }
    }
    let ps: Vec<&Placement> = present(d).map(|x| x.1).collect();
    let from: usize = ps.len();
    let held: Vec<&Placement> = standing(d).filter(|p| !ps.iter().any(|b| b.id == p.id)).collect();
    let (all, kept, placed): (Vec<&Placement>, Vec<bool>, usize) = layout(d, ps, held);
    let g: Nr = Nr::of(all, &kept);
    let mut c: Cr = Cr::new(&g, placed);
    for k in base {
        if let Some(v) = c.node(&k.id).filter(|v| *v < from) {
            c.set(v, Some(k.to.as_str()));
        }
    }
    let mut maps: Maps = Maps::of(d, base, &[]);
    let mut out: Vec<Pick> = Vec::new();
    for (p, swap) in guards {
        let mut kind: &str = p.kind.as_str();
        if mix.on() && swap && p.can_be_swapped {
            let ok: Vec<&Kind> = bag.iter().copied().filter(|k| k.id != "Enemy_Moblin" && k.can_kill.is_some() && ed::fit_why(k, p.spot.as_ref(), 1.0).is_ok() && holds(d, k, p) && rails(k, p) && (k.id == p.kind || maps.has_room(p, &k.id))).collect();
            let ws: Vec<u64> = weigh(&w, &ok);
            let total: u64 = ws.iter().sum();
            if total > 0 {
                let mut r: Rng = Rng::from_text(&format!("enemy-gate|{seed}|{}", p.id));
                kind = ok[mx::at(&ws, r.below(total))].id.as_str();
                if let Some(v) = c.node(&p.id).filter(|v| *v >= from) {
                    if !c.fits(v, kind) {
                        kind = calm(&c, v, &w, &ok, "", &mut r).map_or(p.kind.as_str(), |k| k.id.as_str());
                    }
                }
            }
        }
        if let Some(v) = c.node(&p.id).filter(|v| *v >= from && mix.on()) {
            c.set(v, Some(kind));
        }
        maps.put(p, p.kind.as_str(), kind);
        out.push(pick(p, kind));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemy_rando::data::Gate;

    const DRAWN: &[Mix] = &[Mix::Shuffle, Mix::PureRandom, Mix::Easier, Mix::Harder, Mix::Nightmare];

    fn data() -> &'static Data {
        ed::data().unwrap()
    }

    fn mean_rank(d: &Data, picks: &[Pick]) -> f64 {
        let sum: u64 = picks.iter().map(|p| d.rank(&p.to).unwrap_or(mx::NO_RANK) as u64).sum();
        sum as f64 / picks.len().max(1) as f64
    }

    fn closed(d: &Data) -> Set<&str> {
        gate_keeps(d).into_keys().collect()
    }

    #[test]
    fn every_pick_is_placeable_and_fits_its_spot() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let mut n: usize = 0;
        for mix in DRAWN {
            for s in 0..5 {
                let plan: Plan = planned(&format!("fit-{s}"), *mix, d, &f, &[]).unwrap();
                let mut by: Tree<Room, Tree<&str, u32>> = Tree::new();
                for (_, p) in present(d) {
                    *by.entry(room(p)).or_default().entry(p.kind.as_str()).or_insert(0) += 1;
                }
                for k in &plan.picks {
                    let p: &Placement = d.placement(&k.id).unwrap();
                    let kind: &Kind = d.kind(&k.to).unwrap();
                    assert!(kind.can_be_placed, "{mix:?} {} -> {}", k.id, k.to);
                    assert!(ed::fit_why(kind, p.spot.as_ref(), 1.0).is_ok(), "{mix:?} {} -> {}", k.id, k.to);
                    assert!(p.can_be_swapped && p.scope == Scope::Enemy && p.source == Source::Vanilla, "{}", k.id);
                    assert_eq!((k.from.as_str(), Some(k.hash), k.map.as_str()), (p.kind.as_str(), p.hash, p.map.as_str()));
                    assert_ne!(k.from, k.to);
                    let m: &mut Tree<&str, u32> = by.entry(room(p)).or_default();
                    *m.get_mut(k.from.as_str()).unwrap() -= 1;
                    *m.entry(k.to.as_str()).or_insert(0) += 1;
                }
                for k in &plan.picks {
                    let p: &Placement = d.placement(&k.id).unwrap();
                    if p.room.is_some() {
                        assert!(by[&room(p)][k.to.as_str()] <= cap(d, &k.to), "{mix:?} {} over max_per_room in {:?}", k.to, room(p));
                    }
                }
                n += plan.picks.len();
            }
        }
        println!("PICKS checked {n}");
        assert!(n > 0);
    }

    #[test]
    fn a_watched_placement_of_a_closed_gate_is_never_picked() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let shut: Set<&str> = closed(d);
        let gated: Vec<&Gate> = d.gates.values().filter(|g| g.is_gate && g.opens.is_some() && g.guards_can_be_swapped).collect();
        let open_watched: Set<&str> = gated.iter().flat_map(|g| g.watches.iter().map(|w| w.placement.as_str())).filter(|p| !shut.contains(p)).collect();
        assert!(!shut.is_empty() && !open_watched.is_empty());
        let mut swapped_guards: usize = 0;
        for mix in DRAWN {
            for s in 0..5 {
                let plan: Plan = planned(&format!("gate-{s}"), *mix, d, &f, &[]).unwrap();
                for k in &plan.picks {
                    assert!(!shut.contains(k.id.as_str()), "{mix:?} picked {} of a closed gate", k.id);
                }
                swapped_guards += plan.picks.iter().filter(|k| open_watched.contains(k.id.as_str())).count();
                let kept: Set<&str> = plan.kept.iter().filter(|k| matches!(k.1, Keep::GateNotTraced | Keep::GateGuardsOff)).map(|k| k.0.as_str()).collect();
                let want: Set<&str> = shut.iter().copied().filter(|id| d.placement(id).is_some_and(|p| p.can_be_swapped && p.scope == Scope::Enemy && p.source == Source::Vanilla)).collect();
                assert_eq!(kept, want, "{mix:?}");
            }
        }
        println!("CLOSED watched {} OPEN watched {} swapped guards {swapped_guards}", shut.len(), open_watched.len());
        assert!(swapped_guards > 0);
        let mut g: Gate = d.gates.values().find(|g| g.is_gate && g.opens.is_some() && g.guards_can_be_swapped && !g.watches.is_empty()).unwrap().clone();
        let mut alt: Data = d.clone();
        alt.gates.clear();
        g.opens = None;
        alt.gates.insert(g.id.clone(), g.clone());
        assert!(g.watches.iter().all(|w| gate_keeps(&alt).get(w.placement.as_str()) == Some(&Keep::GateNotTraced)));
        g.opens = d.gates[&g.id].opens.clone();
        g.guards_can_be_swapped = false;
        alt.gates.insert(g.id.clone(), g.clone());
        assert!(g.watches.iter().all(|w| gate_keeps(&alt).get(w.placement.as_str()) == Some(&Keep::GateGuardsOff)));
        g.is_gate = false;
        alt.gates.insert(g.id.clone(), g.clone());
        assert!(gate_keeps(&alt).is_empty());
    }

    #[test]
    fn every_placeable_kind_has_a_kill_helper() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let held: Set<&str> = termed(d);
        let bare: Vec<&str> = d.placeable().iter().filter(|k| k.can_kill.is_none()).map(|k| k.id.as_str()).collect();
        assert!(bare.is_empty(), "placeable kinds with no kill helper: {bare:?}");
        assert!(!held.is_empty());
        let mut places: usize = 0;
        for (i, p) in present(d).filter(|(_, p)| held.contains(p.id.as_str())) {
            places += 1;
            assert!(f.at[i].iter().all(|k| k.can_kill.is_some()), "{} offers a kind with no helper", p.id);
        }
        let mut drawn: usize = 0;
        for mix in DRAWN {
            for s in 0..5 {
                let plan: Plan = planned(&format!("bare-{s}"), *mix, d, &f, &[]).unwrap();
                for k in plan.picks.iter().filter(|k| held.contains(k.id.as_str())) {
                    drawn += 1;
                    assert!(d.kind(&k.to).unwrap().can_kill.is_some(), "{mix:?} drew {} at {}", k.to, k.id);
                }
            }
        }
        println!("{} placeable kinds with no kill helper {bare:?}, {places} gate-watched places, {drawn} picks at them", bare.len());
        assert!(drawn > 0);
    }

    #[test]
    fn a_kind_with_no_kill_helper_is_refused_at_a_traced_gate_guard_and_only_there() {
        let d: &Data = data();
        let held: Set<&str> = termed(d);
        let mut bare: Kind = d.placeable()[0].clone();
        bare.can_kill = None;
        let (mut at_gate, mut elsewhere): (usize, usize) = (0, 0);
        for p in d.placements.iter().filter(|p| p.scope == Scope::Enemy) {
            let why: Option<String> = gate_refusal(d, &bare, p);
            if held.contains(p.id.as_str()) {
                at_gate += 1;
                assert!(why.as_deref().is_some_and(|w| w.contains("no kill helper") && w.contains(&bare.id)), "{}", p.id);
                assert!(gate_refusal(d, d.placeable()[0], p).is_none() || d.placeable()[0].can_kill.is_none());
            } else {
                elsewhere += 1;
                assert!(why.is_none(), "{}", p.id);
            }
        }
        println!("GATE-REFUSAL {at_gate} traced gate guard placements refuse a kind with no kill helper, {elsewhere} others do not");
        assert!(at_gate > 0 && elsewhere > 0);
    }

    #[test]
    fn a_kind_with_no_floor_anchor_is_drawn_only_where_it_can_hang_or_cling() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let hangers: Vec<&str> = d.placeable().iter().filter(|k| cl(k)).map(|k| k.id.as_str()).collect();
        assert!(hangers.contains(&"Enemy_Skulltula") && hangers.contains(&"Enemy_Skullwalltula") && !hangers.contains(&"Enemy_Keese"));
        let mut cut: usize = 0;
        let mut kept: usize = 0;
        for (i, p) in present(d) {
            for k in d.placeable().into_iter().filter(|k| cl(k)) {
                let fits: bool = f.at[i].iter().any(|x| x.id == k.id);
                if fits {
                    assert!(holds(d, k, p), "{} -> {}", p.id, k.id);
                    kept += 1;
                } else if ed::fit_why(k, p.spot.as_ref(), 1.0).is_ok() && (p.can_be_swapped) {
                    assert!(!holds(d, k, p) || termed(d).contains(p.id.as_str()), "{} -> {}", p.id, k.id);
                    cut += 1;
                }
            }
        }
        let open = |k: &Kind, p: &Placement| -> bool { p.spot.as_ref().and_then(|s| s.nearest_open).is_some_and(|o| o.distance <= ed::REGION + ed::SLACK && k.anchors.contains(&o.anchor)) };
        let sku: &Kind = d.kind("Enemy_Skulltula").unwrap();
        let floor: &Placement = present(d).find(|(_, p)| d.kind(&p.kind).is_some_and(|k| k.anchors.contains(&ed::Anchor::Floor)) && !open(sku, p)).unwrap().1;
        assert!(!holds(d, sku, floor));
        let own: &Placement = present(d).find(|(_, p)| p.kind == "Enemy_Skulltula").unwrap().1;
        assert!(holds(d, sku, own) && holds(d, d.kind("Enemy_Skulltula_Truth").unwrap(), own));
        for mix in DRAWN {
            for s in 0..5 {
                for k in planned(&format!("hang-{s}"), *mix, d, &f, &[]).unwrap().picks.iter().filter(|k| hangers.contains(&k.to.as_str())) {
                    assert!(holds(d, d.kind(&k.to).unwrap(), d.placement(&k.id).unwrap()), "{mix:?} {} -> {}", k.id, k.to);
                }
            }
        }
        println!("{kept} (place, clinging kind) pairs fit, {cut} fit the region but not the point and are cut");
        assert!(cut > 0 && kept > 0);
    }

    #[test]
    fn shuffle_keeps_every_kinds_count() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let mut before: Tree<&str, i64> = Tree::new();
        for (_, p) in present(d) {
            *before.entry(p.kind.as_str()).or_insert(0) += 1;
        }
        for s in 0..20 {
            let plan: Plan = planned(&format!("census-{s}"), Mix::Shuffle, d, &f, &[]).unwrap();
            let mut after: Tree<&str, i64> = before.clone();
            for k in &plan.picks {
                *after.get_mut(k.from.as_str()).unwrap() -= 1;
                *after.entry(k.to.as_str()).or_insert(0) += 1;
            }
            after.retain(|_, v| *v != 0);
            let want: Tree<&str, i64> = before.iter().filter(|(_, v)| **v != 0).map(|(k, v)| (*k, *v)).collect();
            assert_eq!(after, want, "seed {s}");
            assert!(plan.picks.len() > 100, "seed {s}: {}", plan.picks.len());
        }
    }

    #[test]
    fn pure_random_draws_each_fitting_kind_alike() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let shut: Map<&str, Keep> = gate_keeps(d);
        let (i, p): (usize, &Placement) = present(d).filter(|(i, p)| p.can_be_swapped && p.hash.is_some() && !shut.contains_key(p.id.as_str()) && f.at[*i].iter().any(|k| k.id == p.kind)).max_by_key(|(i, _)| f.at[*i].len()).unwrap();
        let kinds: Vec<&str> = f.at[i].iter().map(|k| k.id.as_str()).collect();
        assert!(kinds.contains(&p.kind.as_str()));
        let runs: usize = 2000;
        let mut seen: Tree<&str, u32> = kinds.iter().map(|k| (*k, 0)).collect();
        let mut own: u32 = 0;
        for s in 0..runs {
            let plan: Plan = planned(&format!("chi-{s}"), Mix::PureRandom, d, &f, &[]).unwrap();
            let to: &str = plan.picks.iter().find(|k| k.id == p.id).map_or(p.kind.as_str(), |k| k.to.as_str());
            if to == p.kind {
                own += 1;
                assert!(plan.kept.contains(&(p.id.clone(), Keep::DrewOwnKind)));
            }
            *seen.get_mut(to).unwrap() += 1;
        }
        assert!(own > 0);
        let e: f64 = runs as f64 / kinds.len() as f64;
        let chi: f64 = seen.values().map(|o| (*o as f64 - e).powi(2) / e).sum();
        let df: f64 = (kinds.len() - 1) as f64;
        let z: f64 = 3.09;
        let crit: f64 = df * (1.0 - 2.0 / (9.0 * df) + z * (2.0 / (9.0 * df)).sqrt()).powi(3);
        println!("CHI {} with {} kinds over {runs} seeds: chi-square {chi:.1}, df {df}, p=0.001 limit {crit:.1}, min {} max {}", p.id, kinds.len(), seen.values().min().unwrap(), seen.values().max().unwrap());
        assert!(kinds.len() >= 10 && e >= 5.0, "{}", kinds.len());
        assert!(chi < crit, "{chi} >= {crit}");
    }

    fn over_cap(d: &Data, picks: &[Pick], kind: &str) -> usize {
        let mut n: Tree<Room, i64> = Tree::new();
        let mut start: Tree<Room, i64> = Tree::new();
        for (_, p) in present(d).filter(|(_, p)| p.kind == kind && p.room.is_some()) {
            *start.entry(room(p)).or_insert(0) += 1;
        }
        n.extend(start.iter().map(|(r, c)| (*r, *c)));
        for k in picks {
            let p: &Placement = d.placement(&k.id).unwrap();
            if p.room.is_none() {
                continue;
            }
            if k.from == kind {
                *n.entry(room(p)).or_insert(0) -= 1;
            }
            if k.to == kind {
                *n.entry(room(p)).or_insert(0) += 1;
            }
        }
        n.iter().filter(|(r, c)| **c > (*start.get(*r).unwrap_or(&0)).max(1)).count()
    }

    #[test]
    fn max_per_room_holds_when_a_kind_is_capped_at_one() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let mut vanilla: Tree<&str, usize> = Tree::new();
        for (_, p) in present(d).filter(|(_, p)| p.can_be_swapped && p.room.is_some()) {
            *vanilla.entry(p.kind.as_str()).or_insert(0) += 1;
        }
        let kind: &str = d.placeable().iter().map(|k| k.id.as_str()).max_by_key(|k| (vanilla.get(k).copied().unwrap_or(0), f.at.iter().filter(|a| a.iter().any(|x| x.id == *k)).count())).unwrap();
        let mut alt: Data = d.clone();
        alt.kinds.get_mut(kind).unwrap().max_per_room = Some(1);
        let g: Fits = fits_of(&alt);
        for mix in [Mix::PureRandom, Mix::Shuffle] {
            let (mut free, mut capped): (usize, usize) = (0, 0);
            for s in 0..20 {
                let seed: String = format!("cap-{s}");
                free += over_cap(d, &planned(&seed, mix, d, &f, &[]).unwrap().picks, kind);
                capped += over_cap(&alt, &planned(&seed, mix, &alt, &g, &[]).unwrap().picks, kind);
            }
            println!("CAP {kind} at 1 in {mix:?}: rooms over the cap, uncapped {free}, capped {capped}");
            assert!(free > 0, "{mix:?}: the cap never binds");
            assert_eq!(capped, 0, "{mix:?}");
        }
    }

    #[test]
    fn mean_rank_rises_from_easier_to_nightmare() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let at = |mix: Mix| -> f64 {
            let picks: Vec<Pick> = (0..10).flat_map(|s| planned(&format!("rank-{s}"), mix, d, &f, &[]).unwrap().picks).collect();
            mean_rank(d, &picks)
        };
        let m: Vec<f64> = [Mix::Easier, Mix::PureRandom, Mix::Harder, Mix::Nightmare].iter().map(|x| at(*x)).collect();
        println!("MEAN RANK easier {:.2} random {:.2} harder {:.2} nightmare {:.2}", m[0], m[1], m[2], m[3]);
        assert!(m[0] < m[1] && m[1] < m[2] && m[2] < m[3], "{m:?}");
    }

    #[test]
    fn the_same_seed_gives_the_same_plan() {
        let d: &Data = data();
        for mix in DRAWN {
            let a: Vec<Pick> = plan("same", *mix, d, &[]).unwrap();
            assert_eq!(a, plan("same", *mix, d, &[]).unwrap(), "{mix:?}");
            assert_ne!(a, plan("other", *mix, d, &[]).unwrap(), "{mix:?}");
        }
    }

    #[test]
    fn vanilla_plans_nothing() {
        let d: &Data = data();
        assert!(plan("v", Mix::Vanilla, d, &[]).unwrap().is_empty());
        let p: &Placement = present(d).map(|x| x.1).find(|p| p.hash.is_some_and(|h| d.at_hash(h).len() == 1) && p.kind != "Enemy_Keese").unwrap();
        let e: Entry = Entry { map: Some(p.map.clone()), hash: p.hash.unwrap(), kind: "Enemy_Keese".to_string(), at: None, yaw: None };
        let got: Vec<Pick> = plan("v", Mix::Vanilla, d, std::slice::from_ref(&e)).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].id.as_str(), got[0].to.as_str()), (p.id.as_str(), "Enemy_Keese"));
    }

    #[test]
    fn a_forced_entry_wins_over_the_draw() {
        let d: &Data = data();
        let shut: Set<&str> = closed(d);
        let p: &Placement = present(d).map(|x| x.1).find(|p| shut.contains(p.id.as_str()) && p.hash.is_some_and(|h| d.at_hash(h).len() == 1)).unwrap();
        let e: Entry = Entry { map: Some(p.map.clone()), hash: p.hash.unwrap(), kind: "Enemy_Wolfos".to_string(), at: None, yaw: None };
        for mix in DRAWN {
            let got: Vec<Pick> = plan("forced", *mix, d, std::slice::from_ref(&e)).unwrap();
            let mine: Vec<&Pick> = got.iter().filter(|k| k.id == p.id).collect();
            assert_eq!(mine.len(), usize::from(p.kind != "Enemy_Wolfos"), "{mix:?}");
            assert!(mine.iter().all(|k| k.to == "Enemy_Wolfos"));
        }
        let none: Entry = Entry { map: Some("Nowhere".to_string()), ..e };
        assert!(plan("forced", Mix::PureRandom, d, &[none]).is_err());
    }

    #[test]
    fn census_twenty_seeds() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let present_n: usize = present(d).count();
        let gates: Vec<&Gate> = d.gates.values().collect();
        let traced = |g: &Gate| -> bool { g.opens.as_ref().is_some_and(|o| !(o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty())) };
        let empty = |g: &Gate| -> bool { g.opens.as_ref().is_some_and(|o| o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty()) };
        println!(
            "GATES {}: is_gate false {}, opens null {}, opens empty {} ({} with guards on), opens named {} ({} on, {} off)",
            gates.len(),
            gates.iter().filter(|g| !g.is_gate).count(),
            gates.iter().filter(|g| g.is_gate && g.opens.is_none()).count(),
            gates.iter().filter(|g| g.is_gate && empty(g)).count(),
            gates.iter().filter(|g| g.is_gate && empty(g) && g.guards_can_be_swapped).count(),
            gates.iter().filter(|g| g.is_gate && traced(g)).count(),
            gates.iter().filter(|g| g.is_gate && traced(g) && g.guards_can_be_swapped).count(),
            gates.iter().filter(|g| g.is_gate && traced(g) && !g.guards_can_be_swapped).count()
        );
        let vanilla: Tree<&str, i64> = present(d).fold(Tree::new(), |mut m: Tree<&str, i64>, (_, p)| {
            *m.entry(p.kind.as_str()).or_insert(0) += 1;
            m
        });
        for (why, k) in [("gate not traced", Keep::GateNotTraced), ("gate guards_can_be_swapped false", Keep::GateGuardsOff)] {
            let ids: Vec<&str> = gate_keeps(d).into_iter().filter(|x| x.1 == k).map(|x| x.0).filter(|id| present(d).any(|(_, p)| p.id == *id)).collect();
            let also: usize = ids.iter().filter(|id| d.placement(id).is_some_and(|p| !p.can_be_swapped)).count();
            println!("CENSUS-GATES {why}: {} present placements watched, {also} of them also can_be_swapped false, {} kept for this reason alone", ids.len(), ids.len() - also);
        }
        let mut never: Set<&str> = d.placeable().iter().map(|k| k.id.as_str()).collect();
        let mut out: Tree<String, Tree<String, u32>> = Tree::new();
        for mix in DRAWN {
            let mut counts: Vec<usize> = Vec::new();
            let mut kinds: Vec<usize> = Vec::new();
            let mut ranks: Vec<f64> = Vec::new();
            let mut off: Vec<usize> = Vec::new();
            let mut all_kinds: Set<String> = Set::new();
            let mut kept: Tree<Keep, usize> = Tree::new();
            let per: &mut Tree<String, u32> = out.entry(mix.name().to_string()).or_default();
            for s in 0..20 {
                let plan: Plan = planned(&format!("census-{s}"), *mix, d, &f, &[]).unwrap();
                let seen: Set<&str> = plan.picks.iter().map(|k| k.to.as_str()).collect();
                let mut bal: Tree<&str, i64> = vanilla.clone();
                for k in &plan.picks {
                    *per.entry(k.id.clone()).or_insert(0) += 1;
                    *bal.entry(k.from.as_str()).or_insert(0) -= 1;
                    *bal.entry(k.to.as_str()).or_insert(0) += 1;
                }
                for k in &plan.picks {
                    never.remove(k.to.as_str());
                }
                for (_, w) in &plan.kept {
                    *kept.entry(*w).or_insert(0) += 1;
                }
                all_kinds.extend(seen.iter().map(|k| k.to_string()));
                counts.push(plan.picks.len());
                kinds.push(seen.len());
                ranks.push(mean_rank(d, &plan.picks));
                off.push(bal.iter().filter(|(k, v)| vanilla.get(*k).copied().unwrap_or(0) != **v).count());
                assert_eq!(plan.picks.len() + plan.kept.len(), present_n, "{mix:?} census-{s}");
            }
            let n: f64 = 20.0;
            println!(
                "CENSUS-ROW {}: changed mean {:.1} min {} max {}, distinct kinds mean {:.1} (all seeds {}), mean rank {:.2}, shuffle kinds out of balance mean {:.1}, placements ever changed {}",
                mix.name(),
                counts.iter().sum::<usize>() as f64 / n,
                counts.iter().min().unwrap(),
                counts.iter().max().unwrap(),
                kinds.iter().sum::<usize>() as f64 / n,
                all_kinds.len(),
                ranks.iter().sum::<f64>() / n,
                off.iter().sum::<usize>() as f64 / n,
                per.len()
            );
            let reasons: Vec<String> = kept.iter().map(|(k, v)| format!("{} {:.1}", k.name(), *v as f64 / n)).collect();
            println!("CENSUS-KEPT {}: present {present_n}, kept mean per reason: {}", mix.name(), reasons.join(", "));
            if *mix == Mix::Shuffle {
                assert_eq!(off.iter().sum::<usize>(), 0);
            }
        }
        let unfit: Vec<&str> = never.iter().copied().filter(|k| !present(d).any(|(i, _)| f.at[i].iter().any(|x| x.id == *k))).collect();
        println!("CENSUS-KINDS placeable {}, never drawn in any mode {}: {never:?}; of those fitting no present placement {}: {unfit:?}", d.placeable().len(), never.len(), unfit.len());
        if let Ok(dir) = std::env::var("OOTRR_ENEMY_CENSUS_OUT") {
            let body: Vec<String> = out.iter().map(|(m, p)| format!("  {m:?}: {{{}}}", p.iter().map(|(k, v)| format!("{k:?}: {v}")).collect::<Vec<String>>().join(", "))).collect();
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(std::path::Path::new(&dir).join("after.json"), format!("{{\n{}\n}}\n", body.join(",\n"))).unwrap();
        }
    }

    #[test]
    fn extras_includes_always_spots_and_scales_pool_with_extra_pct() {
        let d: &Data = data();
        assert!(extras("s1", Mix::Vanilla, 0, d, &[], &[]).unwrap().is_empty());
        let low: Vec<Add> = extras("s1", Mix::Vanilla, 100, d, &[], &[]).unwrap();
        let high: Vec<Add> = extras("s1", Mix::Vanilla, 900, d, &[], &[]).unwrap();
        let always_n: usize = d.placements.iter().filter(|p| p.source == Source::Extra && p.setting.as_deref() == Some("more_enemies") && p.always).count();
        assert!(low.len() > always_n && high.len() > low.len());
        assert_eq!(low.iter().take(always_n).count(), always_n);
        assert!(low.iter().all(|a| a.kind == d.placement(&a.id).unwrap().kind));
        for mix in [Mix::PureRandom, Mix::Harder, Mix::Shuffle] {
            for seed in ["s1", "s2", "s3"] {
                for pct in [100, 900] {
                    let van: Vec<Add> = extras(seed, Mix::Vanilla, pct, d, &[], &[]).unwrap();
                    let rand: Vec<Add> = extras(seed, mix, pct, d, &[], &[]).unwrap();
                    let always: Vec<&Add> = rand.iter().filter(|a| d.placement(&a.id).unwrap().always).collect();
                    assert_eq!(always.len(), always_n, "{seed} {mix:?} {pct}: an always extra was dropped");
                    assert!(rand.len() * 10 >= van.len() * 9, "{} {}", rand.len(), van.len());
                    assert!(van.iter().take(always_n).zip(rand.iter().take(always_n)).all(|(a, b)| a.id == b.id));
                }
            }
        }
        let rand: Vec<Add> = extras("s1", Mix::PureRandom, 100, d, &[], &[]).unwrap();
        assert!(rand.iter().any(|a| a.kind != d.placement(&a.id).unwrap().kind));
    }

    type Row<'a> = (&'a str, Age, &'a str);

    fn built<'a>(d: &'a Data, picks: &'a [Pick], adds: &'a [Add], gate: &'a [Pick]) -> Vec<Row<'a>> {
        let to: Map<&str, &str> = picks.iter().map(|k| (k.id.as_str(), k.to.as_str())).collect();
        let mut all: Vec<Row> = present(d).map(|(_, p)| (p.map.as_str(), p.age, to.get(p.id.as_str()).copied().unwrap_or(p.kind.as_str()))).collect();
        all.extend(gate.iter().map(|k| (d.placement(&k.id).unwrap(), k)).filter(|(p, _)| p.source != Source::Vanilla).map(|(p, k)| (p.map.as_str(), p.age, k.to.as_str())));
        all.extend(adds.iter().map(|a| (a.map.as_str(), a.age, a.kind.as_str())));
        all
    }

    fn natives(d: &Data, with_fixed: bool) -> Tree<String, Set<&str>> {
        let mut by: Tree<String, Set<&str>> = Tree::new();
        let fx: Set<&str> = if with_fixed { fixed(d) } else { Set::new() };
        for p in present(d).map(|x| x.1).chain(standing(d).filter(|p| with_fixed && (fx.contains(p.id.as_str()) || p.gate.is_some()))) {
            for s in cw::sides(p.age) {
                by.entry(cw::label(&p.map, *s)).or_default().extend(cw::loads(&p.kind));
            }
        }
        by
    }

    fn natives_with_always(d: &Data) -> Tree<String, Set<&str>> {
        let mut by: Tree<String, Set<&str>> = natives(d, true);
        for p in always(d) {
            for s in cw::sides(p.age) {
                by.entry(cw::label(&p.map, *s)).or_default().extend(cw::loads(&p.kind));
            }
        }
        by
    }

    fn fnv(s: &str) -> String {
        let mut h: u64 = 0xcbf29ce484222325;
        for b in s.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        format!("{h:016x}")
    }

    fn all_gates() -> Vec<u8> {
        (0..40).collect()
    }

    #[test]
    fn no_map_and_age_has_more_than_max_kinds() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let ids: Vec<u8> = all_gates();
        let van: Tree<String, Set<&str>> = natives(d, false);
        let nat: Tree<String, Set<&str>> = natives(d, true);
        let nat_always: Tree<String, Set<&str>> = natives_with_always(d);
        let raised: Vec<String> = nat.iter().filter(|(k, s)| s.len() > cw::MAX_KINDS.max(van.get(*k).map_or(0, |v| v.len()))).map(|(k, s)| format!("{k} {} (vanilla {}): {:?}", s.len(), van.get(k).map_or(0, |v| v.len()), s.difference(van.get(k).unwrap_or(&Set::new())).collect::<Vec<_>>())).collect();
        println!("MAP-KINDS over max(cap, vanilla) by fixed gate guards or always extras alone: {raised:?}");
        let gvan: Vec<Pick> = extra_gate_picks("every1", Mix::Vanilla, &ids, d, &[]).unwrap();
        let always_n: usize = d.placements.iter().filter(|p| p.source == Source::Extra && p.setting.as_deref() == Some("more_enemies") && p.always).count();
        let over_van: Vec<String> = van.iter().filter(|x| x.1.len() > cw::MAX_KINDS).map(|x| format!("{} {}", x.0, x.1.len())).collect();
        println!("MAP-KINDS vanilla (with spawned kinds): HyruleField_Adult {}, ForestTemple_Adult {}, DodongoCavern_Child {}, DodongoCavern_Adult {}; over the cap in vanilla {}: {over_van:?}", van["HyruleField_Adult"].len(), van["ForestTemple_Adult"].len(), van["DodongoCavern_Child"].len(), van.get("DodongoCavern_Adult").map_or(0, |s| s.len()), over_van.len());
        let watch: [&str; 4] = ["HyruleField_Adult", "ForestTemple_Adult", "DodongoCavern_Child", "DodongoCavern_Adult"];
        let mut most: Tree<&str, usize> = watch.iter().map(|w| (*w, 0)).collect();
        let mut full: usize = 0;
        let mut runs: usize = 0;
        let capped: Vec<Mix> = DRAWN.iter().copied().chain([Mix::Vanilla]).collect();
        for seed in ["every1", "crowd-2", "crowd-3"] {
            for mix in &capped {
                for pct in [200, 500, 1000] {
                    let plan: Plan = planned(seed, *mix, d, &f, &[]).unwrap();
                    let gate: Vec<Pick> = extra_gate_picks(seed, *mix, &ids, d, &plan.picks).unwrap();
                    assert_eq!(gate.len(), gvan.len());
                    assert!(gate.iter().zip(gvan.iter()).all(|(a, b)| a.id == b.id && a.from == b.from));
                    let adds: Vec<Add> = extras(seed, *mix, pct, d, &plan.picks, &gate).unwrap();
                    assert_eq!(adds, extras(seed, *mix, pct, d, &plan.picks, &gate).unwrap());
                    assert_eq!(adds.iter().filter(|a| d.placement(&a.id).unwrap().always).count(), always_n, "{seed} {mix:?} {pct}: an always extra was dropped");
                    let rows: Vec<Row> = built(d, &plan.picks, &adds, &gate);
                    let real: Tree<String, usize> = cw::census(rows.iter().copied());
                    let held: Tree<String, usize> = real.clone();
                    let floor: &Tree<String, Set<&str>> = if *mix == Mix::Vanilla { &nat_always } else { &nat };
                    let lim = |k: &str| -> usize { cw::MAX_KINDS.max(floor.get(k).map_or(0, |s| s.len())) };
                    let over: Vec<String> = held.iter().filter(|(k, n)| **n > lim(k)).map(|(k, n)| format!("{k} {n} (cap {})", lim(k))).collect();
                    let crowd: usize = plan.kept.iter().filter(|k| k.1 == Keep::Crowd).count();
                    let all: usize = extras(seed, Mix::Vanilla, pct, d, &[], &[]).unwrap().len();
                    for w in watch {
                        let e: &mut usize = most.get_mut(w).unwrap();
                        *e = (*e).max(real.get(w).copied().unwrap_or(0));
                    }
                    println!("MAP-KINDS {seed} {} {pct}: HyruleField_Adult {}, ForestTemple_Adult {}, DodongoCavern_Child {}, DodongoCavern_Adult {}, max {:?}, picks {}, gate guards {} ({} swapped), kept for the cap {crowd}, extras {} of {all}, over {}", mix.name(), real["HyruleField_Adult"], real["ForestTemple_Adult"], real["DodongoCavern_Child"], real.get("DodongoCavern_Adult").copied().unwrap_or(0), real.iter().max_by_key(|x| *x.1).unwrap(), plan.picks.len(), gate.len(), gate.iter().filter(|k| k.from != k.to).count(), adds.len(), over.len());
                    assert!(over.is_empty(), "{seed} {mix:?} {pct}: over the cap, the map's own kinds held: {over:?}");
                    assert!(real.iter().all(|(k, n)| *n <= held[k]));
                    full += held.iter().filter(|(k, n)| **n == cw::MAX_KINDS && nat.get(*k).map_or(0, |s| s.len()) < cw::MAX_KINDS).count();
                    runs += 1;
                }
            }
        }
        println!("MAP-KINDS {runs} runs, most kinds per map: {most:?}; (map, age) groups filled to the cap by foreign kinds: {full}");
    }

    #[test]
    fn crowded_maps_get_foreign_kinds() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let ids: Vec<u8> = all_gates();
        let van: Tree<String, Set<&str>> = natives(d, false);
        let big: [&str; 5] = ["SpiritTemple", "ForestTemple", "ShadowTemple", "InsideGanonCastle", "HyruleField_Adult"];
        let mut least: Tree<&str, usize> = big.iter().map(|b| (*b, usize::MAX)).collect();
        let mut total: Tree<&str, usize> = Tree::new();
        for seed in ["cap24-a", "cap24-b", "cap24-c"] {
            for pct in [0, 1000] {
                let plan: Plan = planned(seed, Mix::PureRandom, d, &f, &[]).unwrap();
                let gate: Vec<Pick> = extra_gate_picks(seed, Mix::PureRandom, &ids, d, &plan.picks).unwrap();
                let adds: Vec<Add> = extras(seed, Mix::PureRandom, pct, d, &plan.picks, &gate).unwrap();
                let rows: Vec<Row> = built(d, &plan.picks, &adds, &gate);
                let real: Tree<String, usize> = cw::census(rows.iter().copied());
                let mut got: Tree<String, Set<&str>> = Tree::new();
                for (map, age, kind) in &rows {
                    for s in cw::sides(*age) {
                        got.entry(cw::label(map, *s)).or_default().extend(cw::loads(kind));
                    }
                }
                let over: Vec<String> = real
                    .iter()
                    .filter(|(k, n)| {
                        let floor: usize = f.near.names.iter().position(|x| x == *k).map_or(0, |g| f.near.keep[g].len());
                        **n > cw::MAX_KINDS.max(floor).max(van.get(*k).map_or(0, |s| s.len()))
                    })
                    .map(|(k, n)| format!("{k} {n}"))
                    .collect();
                assert!(over.is_empty(), "{seed} {pct}: over 24 expanded packs (or the vanilla count, where vanilla is above 24): {over:?}");
                for b in big {
                    let foreign: usize = got.iter().filter(|(k, _)| k.starts_with(b)).map(|(k, s)| s.difference(van.get(k).unwrap_or(&Set::new())).count()).sum();
                    let packs: Vec<(&String, &usize)> = real.iter().filter(|(k, _)| k.starts_with(b)).collect();
                    println!("CAP24 {seed} {pct} {b}: foreign packs {foreign}, packs {packs:?}");
                    let start: usize = van.iter().filter(|(k, _)| k.starts_with(b)).map(|(_, s)| s.len()).max().unwrap_or(0);
                    assert!(foreign >= 1 || start > cw::MAX_KINDS, "{seed} {pct}: {b} got no foreign kind");
                    let e: &mut usize = least.get_mut(b).unwrap();
                    *e = (*e).min(foreign);
                    *total.entry(b).or_insert(0) += foreign;
                }
            }
        }
        println!("CAP24 fewest foreign packs per map over every run: {least:?}; all runs {total:?}");
        assert!(total.values().all(|n| *n >= 1), "{total:?}");
    }

    #[test]
    fn er_off_plan_and_extras_are_unchanged() {
        let d: &Data = data();
        let p: &Placement = present(d).map(|x| x.1).find(|p| p.hash.is_some_and(|h| d.at_hash(h).len() == 1) && p.kind != "Enemy_Keese").unwrap();
        let e: Entry = Entry { map: Some(p.map.clone()), hash: p.hash.unwrap(), kind: "Enemy_Keese".to_string(), at: None, yaw: None };
        let mut got: Tree<String, String> = Tree::new();
        for pct in [400, 900] {
            let adds: Vec<Add> = extras("every1", Mix::Vanilla, pct, d, &[], &[]).unwrap();
            assert!(adds.iter().all(|a| a.kind == d.placement(&a.id).unwrap().kind));
            got.insert(format!("extras_{pct}"), format!("{} {}", adds.len(), fnv(&format!("{adds:?}"))));
        }
        let picks: Vec<Pick> = plan("every1", Mix::Vanilla, d, std::slice::from_ref(&e)).unwrap();
        got.insert("plando_plan".to_string(), format!("{} {}", picks.len(), fnv(&format!("{picks:?}"))));
        let gate: Vec<Pick> = extra_gate_picks("g1", Mix::Vanilla, &all_gates(), d, &[]).unwrap();
        assert!(gate.iter().all(|k| k.from == k.to));
        got.insert("gate_guards".to_string(), format!("{} {}", gate.len(), fnv(&format!("{gate:?}"))));
        crate::slice::pins::verify("enemy_er_off", &got);
    }

    #[test]
    fn gate_guards_are_never_dropped_and_draw_the_same_each_time() {
        let d: &Data = data();
        let ids: Vec<u8> = all_gates();
        let van: Vec<Pick> = extra_gate_picks("s", Mix::Vanilla, &ids, d, &[]).unwrap();
        let f: Fits = fits_of(d);
        for mix in [Mix::PureRandom, Mix::Harder, Mix::Shuffle, Mix::Easier, Mix::Nightmare] {
            for n in 0..10 {
                let seed: String = format!("gate-limit-{n}");
                let plan: Plan = planned(&seed, mix, d, &f, &[]).unwrap();
                let out: Vec<Pick> = extra_gate_picks(&seed, mix, &ids, d, &plan.picks).unwrap();
                assert_eq!(out, extra_gate_picks(&seed, mix, &ids, d, &plan.picks).unwrap());
                assert_eq!(out.len(), van.len());
                assert!(out.iter().zip(van.iter()).all(|(a, b)| a.id == b.id && a.from == b.from));
                assert!(out.iter().all(|k| k.from == k.to || (k.to != "Enemy_Moblin" && d.kind(&k.to).unwrap().can_kill.is_some())));
            }
        }
    }

    #[test]
    fn extra_gate_picks_covers_active_gates_and_swaps_traced_ones_when_mix_is_on() {
        let d: &Data = data();
        let ids: Vec<u8> = vec![6, 12, 13, 19, 20, 1];
        let van: Vec<Pick> = extra_gate_picks("g1", Mix::Vanilla, &ids, d, &[]).unwrap();
        assert!(!van.is_empty());
        assert!(van.iter().all(|p| p.from == p.to));
        let rnd: Vec<Pick> = extra_gate_picks("g1", Mix::PureRandom, &ids, d, &[]).unwrap();
        assert_eq!(rnd.len(), van.len());
        assert!(rnd.iter().any(|p| p.from != p.to));
        for p in &rnd {
            if p.from != p.to {
                assert_ne!(p.to, "Enemy_Moblin");
                assert!(d.kind(&p.to).unwrap().can_kill.is_some());
            }
        }
        let terms: Vec<crate::slice::enemy_rules::Term> = crate::slice::enemy_rules::terms(&rnd, d).unwrap();
        let traced: usize = ids
            .iter()
            .filter(|id| d.gates.get(&format!("extra/gate_{id:02}")).is_some_and(|g| g.is_gate && g.guards_can_be_swapped && g.opens.as_ref().is_some_and(|o| !(o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty()))))
            .count();
        assert!(traced >= 5, "gates 6, 12, 13, 19 and 20 are traced");
        assert_eq!(terms.len(), traced);
    }

    #[test]
    fn a_peahat_is_never_offered_a_place_under_a_low_ceiling() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let mut low: usize = 0;
        for (i, p) in present(d) {
            let room: f64 = ed::offered(p.spot.as_ref().unwrap()).iter().filter(|o| o.anchor == ed::Anchor::Air).filter_map(|o| o.space.headroom).fold(0.0, f64::max);
            let peahat: bool = f.at[i].iter().any(|k| k.family == "Peahat" && k.body.is_some_and(|b| b.rise > 1.0 && b.height > 1.0));
            if room < 12.0 {
                low += 1;
                assert!(!peahat, "{} has {room} m of room and is offered a Peahat", p.id);
            }
        }
        println!("PEAHAT-FIT places with under 12 m of room: {low}");
        assert!(low > 100);
        for id in ["2aeff97ee0b5388c", "fc29187ae9e8945e", "extra/gate/06/0"] {
            let p: &Placement = d.placement(id).unwrap();
            for k in ["Enemy_Peahat", "Enemy_Peahat_AircraftCarrier"] {
                assert!(ed::fit_why(d.kind(k).unwrap(), p.spot.as_ref(), 1.0).is_err(), "{id} {k}");
            }
        }
    }

    #[test]
    fn a_bari_stands_at_least_its_hover_above_the_floor_wherever_it_is_placed() {
        let d: &Data = data();
        let bari: &Kind = d.kind("Enemy_Bari").unwrap();
        let lift: f64 = bari.ground_lift.unwrap();
        let vanilla_hover: f64 = present(d).filter(|x| x.1.kind == "Enemy_Bari").filter_map(|x| x.1.spot.as_ref()?.floor_drop).fold(f64::MAX, f64::min);
        println!("BARI-FIT lift {lift}, lowest vanilla hover {vanilla_hover}");
        assert!(lift <= vanilla_hover + 1e-9);
        assert!(bari.needs.and_then(|n| n.headroom).unwrap() + 1e-9 >= lift + bari.body.unwrap().height);
        let mut seen: usize = 0;
        let mut sunk: usize = 0;
        for seed in ["every1", "bari-2", "bari-3", "bari-4"] {
            for pct in [500, 900] {
                for a in extras(seed, Mix::PureRandom, pct, d, &[], &[]).unwrap().iter().filter(|a| a.kind == "Enemy_Bari") {
                    let p: &Placement = d.placement(&a.id).unwrap();
                    let floor: f64 = p.pos[1] - p.spot.as_ref().unwrap().floor_drop.unwrap();
                    seen += 1;
                    sunk += usize::from(a.pos[1] + 1e-6 < floor + lift);
                    assert!(a.pos[1] + 1e-6 >= floor + lift || p.spot.as_ref().unwrap().floor_drop.unwrap() >= lift, "{} {a:?}", a.id);
                }
            }
        }
        println!("BARI-FIT extras drawn as a Bari {seen}, below its hover {sunk}");
        assert!(seen > 0);
        assert_eq!(sunk, 0);
        let low: &Placement = present(d).find(|x| x.1.spot.as_ref().is_some_and(|s| s.floor_drop == Some(0.0))).unwrap().1;
        let h: u64 = low.hash.unwrap();
        assert!(d.ground_y("Enemy_Bari", h, low.pos[1]).is_some_and(|y| y >= low.pos[1] + lift - 1e-6));
        let vanilla: &Placement = present(d).find(|x| x.1.kind == "Enemy_Bari").unwrap().1;
        assert_eq!(d.ground_y("Enemy_Bari", vanilla.hash.unwrap(), vanilla.pos[1]), None);
    }

    #[test]
    fn large_dungeon_rooms_receive_more_than_twelve_extras_at_ten_x() {
        let d: &Data = data();
        let adds: Vec<Add> = extras("every1", Mix::Vanilla, 900, d, &[], &[]).unwrap();
        let mut by: Tree<(&str, i64), usize> = Tree::new();
        for a in &adds {
            if let Some(rm) = a.room {
                *by.entry((a.map.as_str(), rm)).or_insert(0) += 1;
            }
        }
        let best: usize = by.values().copied().max().unwrap_or(0);
        println!("MAX-ROOM-EXTRAS at 10x: {best}");
        assert!(best > MAX_EXTRAS_PER_ROOM, "expected a dungeon room with more than {MAX_EXTRAS_PER_ROOM} extras, got {best}");
    }
}
