use std::collections::{BTreeMap as Tree, BTreeSet as Set, HashMap as Map};

use crate::enemy_rando::data::{self as ed, Age, Data, Kind, Placement, Scope, Source, RANK_MIN};
use crate::custom_enemies::moblin_spear as rl;
use crate::enemy_insanity::pick::counts;
use crate::difficulty::size_data::SizeTable;
use crate::difficulty::size_place as sp;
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
}

impl Keep {
    pub fn name(self) -> &'static str {
        match self {
            Keep::NotSwappable => "can_be_swapped false",
            Keep::GateNotTraced => "gate not traced",
            Keep::GateGuardsOff => "gate guards_can_be_swapped false",
            Keep::NotPlaceable => "shuffle: its kind has can_be_randomly_placed false",
            Keep::NoKindFits => "no kind fits",
            Keep::DrewOwnKind => "drew_its_own_kind",
            Keep::Cap => "max_per_room",
            Keep::NoTrade => "shuffle: no spot to trade with",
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
    pub must: Set<&'a str>,
    pub filtered: bool,
}

type Room<'a> = (&'a str, Option<i64>);

pub fn present(d: &Data) -> impl Iterator<Item = (usize, &Placement)> + '_ {
    d.placements.iter().enumerate().filter(|(_, p)| p.source == Source::Vanilla && p.scope == Scope::Enemy)
}

pub fn termed(d: &Data) -> Set<&str> {
    d.gates.values().filter(|g| g.qualifies()).flat_map(|g| g.watches.iter().map(|w| w.placement.as_str())).collect()
}

pub fn gate_refusal(d: &Data, k: &Kind, p: &Placement) -> Option<String> {
    if k.can_kill.is_some() {
        return None;
    }
    let g: &str = d.gates.iter().find(|x| x.1.qualifies() && x.1.watches.iter().any(|w| w.placement == p.id))?.0.as_str();
    Some(format!("{} has no kill helper, so the item logic cannot be asked what kills it at {}, which the door of {g} waits on", k.id, p.id))
}

pub fn eligible_kinds<'a>(d: &'a Data, souls: Option<&[String]>) -> Vec<&'a Kind> {
    match souls {
        None => d.placeable(),
        Some(allowed) => d.placeable().into_iter().filter(|k| allowed.iter().any(|a| a.eq_ignore_ascii_case(k.filter_key()))).collect(),
    }
}

pub fn fits_of_with<'a>(d: &'a Data, minibosses_anywhere: bool, souls: Option<&[String]>) -> Fits<'a> {
    fits_of_sized(d, minibosses_anywhere, souls, None)
}

fn space_fits(k: &Kind, p: &Placement, sizes: Option<&SizeTable>) -> bool {
    match sizes {
        None => ed::fit_why(k, p.spot.as_ref(), 1.0).is_ok(),
        Some(t) => sp::any_fits(k, p.spot.as_ref(), t),
    }
}

pub fn fits_of_sized<'a>(d: &'a Data, minibosses_anywhere: bool, souls: Option<&[String]>, sizes: Option<&SizeTable>) -> Fits<'a> {
    let pool: Vec<&Kind> = eligible_kinds(d, souls);
    let watched: Set<&str> = termed(d);
    let mut at: Vec<Vec<&Kind>> = vec![Vec::new(); d.placements.len()];
    for (i, p) in present(d) {
        let gated: bool = watched.contains(p.id.as_str());
        let spot_mb: bool = d.kind(&p.kind).is_some_and(Kind::is_miniboss);
        at[i] = pool
            .iter()
            .copied()
            .filter(|k| (minibosses_anywhere || k.is_miniboss() == spot_mb) && gate_refusal(d, k, p).is_none() && age_fits(k, p, gated) && space_fits(k, p, sizes) && holds(d, k, p) && rails(k, p))
            .collect();
    }
    Fits { at, must: Set::new(), filtered: souls.is_some() }
}

pub fn fits_of_souls<'a>(d: &'a Data, souls: Option<&[String]>) -> Fits<'a> {
    fits_of_with(d, true, souls)
}

pub fn fits_of(d: &Data) -> Fits<'_> {
    fits_of_with(d, true, None)
}

pub fn fits_for(d: &Data, insanity: bool) -> Fits<'_> {
    fits_for_with(d, true, None, insanity)
}

pub fn fits_for_with<'a>(d: &'a Data, minibosses_anywhere: bool, souls: Option<&[String]>, insanity: bool) -> Fits<'a> {
    holding(d, fits_of_with(d, minibosses_anywhere, souls), insanity)
}

pub fn holding<'a>(d: &'a Data, mut f: Fits<'a>, insanity: bool) -> Fits<'a> {
    if !insanity {
        return f;
    }
    f.must = crate::enemy_insanity::pick::held(d);
    for (i, p) in present(d) {
        if f.must.contains(p.id.as_str()) {
            f.at[i].retain(|k| counts(k));
        }
    }
    f
}

fn always(d: &Data) -> impl Iterator<Item = &Placement> + '_ {
    d.placements.iter().filter(|p| p.source == Source::Extra && p.scope == Scope::Enemy && p.setting.as_deref() == Some("more_enemies") && p.always)
}

fn weigh(w: &[u32; RANKS], ks: &[&Kind]) -> Vec<u64> {
    ks.iter().map(|k| w[(k.rank.unwrap_or(mx::NO_RANK) - RANK_MIN) as usize] as u64).collect()
}

fn adult_ok(k: &Kind) -> bool {
    let w: ed::Dies = k.dies_by;
    let single: bool = [w.sword, w.bomb, w.hammer, w.dins_fire, w.hookshot, w.shield, w.bow, w.fire_arrows].contains(&Some(true));
    let combo: bool = k.dies_by_combo.iter().any(|c| c.iter().all(|x| matches!(*x, "sword" | "bomb" | "hammer" | "dins_fire" | "hookshot" | "shield" | "bow" | "fire_arrows")));
    single || combo
}

fn child_ok(k: &Kind) -> bool {
    let w: ed::Dies = k.dies_by;
    let single: bool = [w.sword, w.bomb, w.boomerang, w.slingshot, w.dins_fire, w.shield].contains(&Some(true));
    let combo: bool = k.dies_by_combo.iter().any(|c| c.iter().all(|x| matches!(*x, "sword" | "bomb" | "boomerang" | "slingshot" | "dins_fire" | "shield")));
    single || combo
}

pub fn age_fits(k: &Kind, p: &Placement, gated: bool) -> bool {
    if gated {
        return adult_ok(k) && child_ok(k);
    }
    match p.age {
        Age::Child => child_ok(k),
        Age::Adult => adult_ok(k),
        Age::Both => adult_ok(k) && child_ok(k),
    }
}

pub fn rails(k: &Kind, p: &Placement) -> bool {
    !rl::walks(k) || p.spot.as_ref().is_some_and(rl::room_for)
}

fn open_for(k: &Kind, p: &Placement) -> bool {
    p.spot.as_ref().and_then(|s| s.nearest_open).is_some_and(|o| o.distance <= ed::REGION + ed::SLACK && k.anchors.contains(&o.anchor))
}

fn wall_spot(d: &Data, p: &Placement) -> bool {
    d.kind(&p.kind).is_some_and(|f| !f.anchors.contains(&ed::Anchor::Floor) && (f.anchors.contains(&ed::Anchor::Wall) || p.spot.as_ref().is_some_and(|s| s.offers.iter().any(|o| o.anchor == ed::Anchor::Wall))))
}

pub fn holds(d: &Data, k: &Kind, p: &Placement) -> bool {
    if cl(k) {
        let own: bool = d.kind(&p.kind).is_some_and(|f| cl(f) && f.anchors.iter().all(|a| k.anchors.contains(a)));
        return own || open_for(k, p);
    }
    if k.anchors.contains(&ed::Anchor::Floor) && wall_spot(d, p) {
        return open_for(k, p);
    }
    true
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
    plan_with(seed, mix, d, forced, true, None)
}

pub fn plan_with(seed: &str, mix: Mix, d: &Data, forced: &[Entry], minibosses_anywhere: bool, souls: Option<&[String]>) -> Res<Vec<Pick>> {
    Ok(planned(seed, mix, d, &fits_of_with(d, minibosses_anywhere, souls), forced)?.picks)
}

fn cap(d: &Data, kind: &str) -> u32 {
    d.kind(kind).and_then(|k| k.max_per_room).unwrap_or(u32::MAX)
}

fn room(p: &Placement) -> Room<'_> {
    (p.map.as_str(), p.room)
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
    let mut done: Set<&str> = Set::new();
    for e in forced {
        let hit: Vec<&Placement> = d.at_hash(e.hash).into_iter().filter(|p| names(e, p)).collect();
        if hit.is_empty() {
            return Err(E::Msg(format!("enemy plan: the forced entry {e} names no placement in {}", ed::PLACEMENTS_FILE)));
        }
        for p in hit {
            if !done.insert(p.id.as_str()) {
                continue;
            }
            if f.must.contains(p.id.as_str()) && !d.kind(&e.kind).is_some_and(counts) {
                return Err(E::Msg(format!("enemy plan: the forced entry {e} puts {} at {}, which holds a shuffled item and needs a kind that is proven to hold one (holds_item) and has a kill rule", e.kind, p.id)));
            }
            rooms.put(room(p), p.kind.as_str(), e.kind.as_str());
            if p.kind != e.kind || e.moves() {
                out.picks.push(Pick { id: p.id.clone(), map: p.map.clone(), hash: e.hash, from: p.kind.clone(), to: e.kind.clone() });
            }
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
        shuffle(seed, d, f, &open, &mut rooms, &mut out);
    } else {
        draw(seed, mix, d, f, &open, &mut rooms, &mut out)?;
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

fn draw<'a>(seed: &str, mix: Mix, d: &'a Data, f: &Fits<'a>, open: &[(usize, &'a Placement)], rooms: &mut Rooms<'a>, out: &mut Plan) -> Res<()> {
    let w: [u32; RANKS] = row(mix)?;
    let mut missed: usize = 0;
    for &(i, p) in open {
        if f.at[i].is_empty() {
            out.kept.push((p.id.clone(), Keep::NoKindFits));
            if f.filtered {
                missed += 1;
            }
            continue;
        }
        let ok: Vec<&Kind> = f.at[i].iter().copied().filter(|k| k.id == p.kind || rooms.room_for(d, room(p), &k.id)).collect();
        let ws: Vec<u64> = weigh(&w, &ok);
        let total: u64 = ws.iter().sum();
        if total == 0 {
            out.kept.push((p.id.clone(), Keep::Cap));
            continue;
        }
        let mut rng: Rng = Rng::from_text(&format!("enemy-plan|{seed}|{}", p.id));
        let k: &Kind = ok[mx::at(&ws, rng.below(total))];
        if k.id == p.kind {
            out.kept.push((p.id.clone(), Keep::DrewOwnKind));
            continue;
        }
        rooms.put(room(p), p.kind.as_str(), k.id.as_str());
        out.picks.push(pick(p, &k.id));
    }
    if missed > 0 {
        out.warn.push(format!("enemy kinds: {missed} placement(s) kept their original kind because no enabled kind fit"));
    }
    Ok(())
}

fn shuffle<'a>(seed: &str, d: &'a Data, f: &Fits<'a>, open: &[(usize, &'a Placement)], rooms: &mut Rooms<'a>, out: &mut Plan) {
    let mut live: Vec<&'a Placement> = Vec::new();
    let mut fit: Vec<Set<&str>> = Vec::new();
    let mut missed: usize = 0;
    for &(i, p) in open {
        if !d.can_be_randomly_placed(&p.kind) {
            out.kept.push((p.id.clone(), Keep::NotPlaceable));
            continue;
        }
        if f.filtered && f.at[i].is_empty() {
            out.kept.push((p.id.clone(), Keep::NoKindFits));
            missed += 1;
            continue;
        }
        live.push(p);
        fit.push(f.at[i].iter().map(|k| k.id.as_str()).collect());
    }
    if missed > 0 {
        out.warn.push(format!("enemy kinds: {missed} placement(s) kept their original kind because no enabled kind fit"));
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
                    b != a && b != orig[i] && a != orig[*j] && fit[i].contains(b) && fit[*j].contains(a) && (ri == rj || (rooms.room_for(d, ri, b) && rooms.room_for(d, rj, a)))
                })
                .collect();
            if mates.is_empty() {
                continue;
            }
            let j: usize = mates[rng.below(mates.len() as u64) as usize];
            let (rj, b): (Room<'a>, &'a str) = (room(live[j]), cur[j]);
            rooms.put(ri, a, b);
            rooms.put(rj, b, a);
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
pub const EXTRA_MINIBOSS_PCT: i64 = 400;
pub const NEAR_RADIUS_SQ: f64 = 80.0 * 80.0;
pub const MAX_NEAR_ENEMIES: usize = 120;

fn extra_kind_remap(kind: &str) -> &str {
    match kind {
        "Enemy_Guay_Fixed" => "Enemy_Guay",
        "Enemy_Wallmaster" => "Enemy_C_Wallmaster",
        _ => kind,
    }
}

fn extra_miniboss_allowed(extra_pct: i64, p: &Placement) -> bool {
    extra_pct >= EXTRA_MINIBOSS_PCT && p.age == Age::Adult && p.map != "InsideTheDekuTree"
}

struct Near<'a> {
    pts: Map<(&'a str, u8), Vec<([f64; 3], usize)>>,
}

fn near_sq(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx: f64 = a[0] - b[0];
    let dy: f64 = a[1] - b[1];
    let dz: f64 = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

impl<'a> Near<'a> {
    fn of(d: &'a Data, always: &[&'a Placement]) -> Near<'a> {
        let mut out: Near<'a> = Near { pts: Map::new() };
        for (_, p) in present(d) {
            out.push(p.map.as_str(), p.age, p.pos);
        }
        for p in always {
            out.push(p.map.as_str(), p.age, p.pos);
        }
        out
    }

    fn allows(&self, map: &'a str, age: Age, pos: [f64; 3]) -> bool {
        ages(age).iter().all(|g| {
            let Some(v) = self.pts.get(&(map, *g)) else {
                return true;
            };
            let mut n: usize = 0;
            for &(q, c) in v {
                if near_sq(q, pos) <= NEAR_RADIUS_SQ {
                    if c >= MAX_NEAR_ENEMIES {
                        return false;
                    }
                    n += 1;
                    if n >= MAX_NEAR_ENEMIES {
                        return false;
                    }
                }
            }
            true
        })
    }

    fn push(&mut self, map: &'a str, age: Age, pos: [f64; 3]) {
        for g in ages(age) {
            let v: &mut Vec<([f64; 3], usize)> = self.pts.entry((map, *g)).or_default();
            let mut n: usize = 1;
            for (q, c) in v.iter_mut() {
                if near_sq(*q, pos) <= NEAR_RADIUS_SQ {
                    *c += 1;
                    n += 1;
                }
            }
            v.push((pos, n));
        }
    }
}

pub fn extra_fill_index(seed: &str) -> usize {
    let mut rng: Rng = Rng::from_text(&format!("enemy-extra-fill|{seed}"));
    rng.below(ed::extra_fill_count() as u64) as usize
}

struct ExtraCaps<'a> {
    n: Tree<(&'a str, Option<i64>, u8), Tree<&'a str, u32>>,
}

fn ages(a: Age) -> &'static [u8] {
    match a {
        Age::Child => &[0],
        Age::Adult => &[1],
        Age::Both => &[0, 1],
    }
}

impl<'a> ExtraCaps<'a> {
    fn of(d: &'a Data) -> ExtraCaps<'a> {
        let mut out: ExtraCaps<'a> = ExtraCaps { n: Tree::new() };
        for (_, p) in present(d) {
            out.put(p.map.as_str(), p.room, p.age, p.kind.as_str());
        }
        out
    }

    fn allows(&self, d: &Data, map: &'a str, room: Option<i64>, age: Age, kind: &str) -> bool {
        let c: u32 = cap(d, kind);
        ages(age).iter().all(|g| self.n.get(&(map, room, *g)).and_then(|m| m.get(kind)).copied().unwrap_or(0) < c)
    }

    fn put(&mut self, map: &'a str, room: Option<i64>, age: Age, kind: &'a str) {
        for g in ages(age) {
            *self.n.entry((map, room, *g)).or_default().entry(kind).or_insert(0) += 1;
        }
    }
}

pub fn extras(seed: &str, mix: Mix, extra_pct: i64, d: &Data) -> Res<Vec<Add>> {
    extras_with(seed, mix, extra_pct, d, None)
}

pub fn extras_with(seed: &str, mix: Mix, extra_pct: i64, d: &Data, groups: Option<&[String]>) -> Res<Vec<Add>> {
    if extra_pct <= 0 {
        return Ok(Vec::new());
    }
    let fill: Vec<Placement> = ed::extra_fill(extra_fill_index(seed))?;
    let always: Vec<&Placement> = always(d).collect();
    let mut pool: Vec<&Placement> = d
        .placements
        .iter()
        .filter(|p| p.source == Source::Extra && p.scope == Scope::Enemy && p.setting.as_deref() == Some("more_enemies") && !p.always)
        .chain(fill.iter())
        .collect();
    let mut rng: Rng = Rng::from_text(&format!("enemy-extra|{seed}"));
    rng.shuffle(&mut pool);
    let share: f64 = (extra_pct as f64 / 900.0).clamp(0.0, 1.0);
    let take: usize = ((pool.len() as f64) * share).round() as usize;
    let mut near: Near<'_> = Near::of(d, &always);
    let mut active: Vec<&Placement> = Vec::with_capacity(always.len() + take);
    active.extend(always);
    for p in pool.into_iter().take(take) {
        if near.allows(p.map.as_str(), p.age, p.pos) {
            near.push(p.map.as_str(), p.age, p.pos);
            active.push(p);
        }
    }
    let bag: Vec<&Kind> = eligible_kinds(d, groups);
    let w: [u32; RANKS] = row(mix)?;
    let mut caps: ExtraCaps<'_> = ExtraCaps::of(d);
    if mix.on() {
        for p in &active {
            if !p.can_be_swapped {
                caps.put(p.map.as_str(), p.room, p.age, p.kind.as_str());
            }
        }
    }
    let mut out: Vec<Add> = Vec::with_capacity(active.len());
    for p in active {
        let mut kind: &str = if p.always { p.kind.as_str() } else { extra_kind_remap(p.kind.as_str()) };
        let mb_ok: bool = p.always || extra_miniboss_allowed(extra_pct, p);
        let mut r: Rng = Rng::from_text(&format!("enemy-extra|{seed}|{}", p.id));
        let swappable: bool = mix.on() && p.can_be_swapped;
        if swappable {
            let ok: Vec<&Kind> = bag
                .iter()
                .copied()
                .filter(|k| (mb_ok || !k.is_miniboss()) && gate_refusal(d, k, p).is_none() && age_fits(k, p, false) && ed::fit_why(k, p.spot.as_ref(), 1.0).is_ok() && holds(d, k, p) && rails(k, p) && caps.allows(d, p.map.as_str(), p.room, p.age, &k.id))
                .collect();
            let ws: Vec<u64> = weigh(&w, &ok);
            let total: u64 = ws.iter().sum();
            if total > 0 {
                kind = ok[mx::at(&ws, r.below(total))].id.as_str();
            }
        }
        if !p.always {
            let Some(k) = d.kind(kind) else {
                continue;
            };
            if !k.can_be_randomly_placed || (!mb_ok && k.is_miniboss()) {
                continue;
            }
        }
        if swappable {
            caps.put(p.map.as_str(), p.room, p.age, kind);
        }
        out.push(Add { id: p.id.clone(), map: p.map.clone(), age: p.age, room: p.room, kind: kind.to_string(), pos: [p.pos[0], d.lifted_on(kind, p), p.pos[2]], rot_y: p.rot_y, scale: p.scale, behavior: p.behavior.clone() });
    }
    Ok(out)
}

pub fn extra_gate_picks(seed: &str, mix: Mix, active_ids: &[u8], d: &Data, base: &[Pick]) -> Res<Vec<Pick>> {
    extra_gate_picks_with(seed, mix, active_ids, d, base, None)
}

pub fn extra_gate_picks_with(seed: &str, mix: Mix, active_ids: &[u8], d: &Data, base: &[Pick], groups: Option<&[String]>) -> Res<Vec<Pick>> {
    if active_ids.is_empty() {
        return Ok(Vec::new());
    }
    let bag: Vec<&Kind> = eligible_kinds(d, groups);
    let w: [u32; RANKS] = row(mix)?;
    let by: Map<&str, &Pick> = base.iter().map(|p| (p.id.as_str(), p)).collect();
    let mut guards: Vec<(&Placement, bool)> = Vec::new();
    for &id in active_ids {
        let gid: String = format!("extra/gate_{id:02}");
        let Some(g) = d.gates.get(&gid) else {
            continue;
        };
        for watch in g.watches.iter().filter(|w| !crate::difficulty::gates::bare(&w.placement)) {
            if let Some(p) = d.placement(&watch.placement) {
                guards.push((p, g.guards_can_be_swapped));
            }
        }
    }
    let mut out: Vec<Pick> = Vec::new();
    for (p, swap) in guards {
        if p.source == Source::Vanilla {
            if let Some(k) = by.get(p.id.as_str()) {
                out.push((*k).clone());
            } else {
                out.push(pick(p, p.kind.as_str()));
            }
            continue;
        }
        let mut kind: &str = p.kind.as_str();
        if mix.on() && swap && p.can_be_swapped {
            let ok: Vec<&Kind> = bag.iter().copied().filter(|k| k.can_kill.is_some() && age_fits(k, p, true) && ed::fit_why(k, p.spot.as_ref(), 1.0).is_ok() && holds(d, k, p) && rails(k, p)).collect();
            let ws: Vec<u64> = weigh(&w, &ok);
            let total: u64 = ws.iter().sum();
            if total > 0 {
                let mut r: Rng = Rng::from_text(&format!("enemy-gate|{seed}|{}", p.id));
                kind = ok[mx::at(&ws, r.below(total))].id.as_str();
            }
        }
        out.push(pick(p, kind));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemy_rando::data::Gate;

    const DRAWN: &[Mix] = &[Mix::VeryEasy, Mix::Easy, Mix::Shuffle, Mix::Hard, Mix::VeryHard, Mix::PureRandom];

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
                    assert!(kind.can_be_randomly_placed, "{mix:?} {} -> {}", k.id, k.to);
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
    fn mean_rank_rises_from_very_easy_to_very_hard() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let at = |mix: Mix| -> f64 {
            let picks: Vec<Pick> = (0..10).flat_map(|s| planned(&format!("rank-{s}"), mix, d, &f, &[]).unwrap().picks).collect();
            mean_rank(d, &picks)
        };
        let m: Vec<f64> = [Mix::VeryEasy, Mix::Easy, Mix::Hard, Mix::PureRandom, Mix::VeryHard].iter().map(|x| at(*x)).collect();
        println!("MEAN RANK very_easy {:.2} easy {:.2} hard {:.2} random {:.2} very_hard {:.2}", m[0], m[1], m[2], m[3], m[4]);
        assert!(m[0] < m[1] && m[1] < m[2] && m[2] < m[3] && m[3] < m[4], "{m:?}");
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

    fn fill_map(seed: &str) -> Map<String, Placement> {
        ed::extra_fill(extra_fill_index(seed)).unwrap().into_iter().map(|p| (p.id.clone(), p)).collect()
    }

    fn find_extra<'a>(d: &'a Data, fill: &'a Map<String, Placement>, id: &str) -> &'a Placement {
        d.placement(id).or_else(|| fill.get(id)).unwrap()
    }

    #[test]
    fn extras_includes_always_spots_and_scales_pool_with_extra_pct() {
        let d: &Data = data();
        assert!(extras("s1", Mix::Vanilla, 0, d).unwrap().is_empty());
        let g1: Map<String, Placement> = fill_map("s1");
        let low: Vec<Add> = extras("s1", Mix::Vanilla, 100, d).unwrap();
        let high: Vec<Add> = extras("s1", Mix::Vanilla, 900, d).unwrap();
        let always_n: usize = d.placements.iter().filter(|p| p.source == Source::Extra && p.setting.as_deref() == Some("more_enemies") && p.always).count();
        assert!(low.len() > always_n && high.len() > low.len());
        assert_eq!(low.iter().take(always_n).count(), always_n);
        assert!(low.iter().all(|a| {
            let fp: &Placement = find_extra(d, &g1, &a.id);
            a.kind == if fp.always { fp.kind.as_str() } else { extra_kind_remap(&fp.kind) }
        }));
        for mix in [Mix::PureRandom, Mix::Hard, Mix::Shuffle] {
            for seed in ["s1", "s2", "s3"] {
                let gs: Map<String, Placement> = fill_map(seed);
                for pct in [100, 900] {
                    let van: Vec<Add> = extras(seed, Mix::Vanilla, pct, d).unwrap();
                    let rand: Vec<Add> = extras(seed, mix, pct, d).unwrap();
                    let always: Vec<&Add> = rand.iter().filter(|a| find_extra(d, &gs, &a.id).always).collect();
                    assert_eq!(always.len(), always_n, "{seed} {mix:?} {pct}: an always extra was dropped");
                    assert!(rand.len() * 10 >= van.len() * 9, "{} {}", rand.len(), van.len());
                    assert!(van.iter().take(always_n).zip(rand.iter().take(always_n)).all(|(a, b)| a.id == b.id));
                }
            }
        }
        let rand: Vec<Add> = extras("s1", Mix::PureRandom, 100, d).unwrap();
        assert!(rand.iter().any(|a| a.kind != find_extra(d, &g1, &a.id).kind));
    }

    #[test]
    fn extra_fill_index_varies_across_seeds_and_is_deterministic() {
        let d: &Data = data();
        assert_eq!(extra_fill_index("same-seed"), extra_fill_index("same-seed"));
        let mut seen: Set<usize> = Set::new();
        let mut pair: Option<(String, String)> = None;
        let mut first: Option<(String, usize)> = None;
        for s in 0..200 {
            let seed: String = format!("fill-seed-{s}");
            let idx: usize = extra_fill_index(&seed);
            assert!(idx < ed::extra_fill_count());
            seen.insert(idx);
            match &first {
                None => first = Some((seed, idx)),
                Some((a, ai)) if *ai != idx && pair.is_none() => pair = Some((a.clone(), seed)),
                _ => {}
            }
        }
        assert_eq!(seen.len(), ed::extra_fill_count());
        let (a, b): (String, String) = pair.unwrap();
        let ea: Vec<Add> = extras(&a, Mix::Vanilla, 900, d).unwrap();
        let eb: Vec<Add> = extras(&b, Mix::Vanilla, 900, d).unwrap();
        let pa: Vec<[f64; 3]> = ea.iter().map(|x| x.pos).collect();
        let pb: Vec<[f64; 3]> = eb.iter().map(|x| x.pos).collect();
        assert_ne!(pa, pb);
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
    fn er_off_plan_and_extras_are_unchanged() {
        let d: &Data = data();
        let p: &Placement = present(d).map(|x| x.1).find(|p| p.hash.is_some_and(|h| d.at_hash(h).len() == 1) && p.kind != "Enemy_Keese").unwrap();
        let e: Entry = Entry { map: Some(p.map.clone()), hash: p.hash.unwrap(), kind: "Enemy_Keese".to_string(), at: None, yaw: None };
        let mut got: Tree<String, String> = Tree::new();
        let ge: Map<String, Placement> = fill_map("every1");
        for pct in [400, 900] {
            let adds: Vec<Add> = extras("every1", Mix::Vanilla, pct, d).unwrap();
            assert!(adds.iter().all(|a| {
                let fp: &Placement = find_extra(d, &ge, &a.id);
                a.kind == if fp.always { fp.kind.as_str() } else { extra_kind_remap(&fp.kind) }
            }));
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
        for mix in [Mix::PureRandom, Mix::Hard, Mix::Shuffle, Mix::VeryEasy, Mix::Easy, Mix::VeryHard] {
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
        let base: Vec<Pick> = plan("g1", Mix::PureRandom, d, &[]).unwrap();
        let rnd: Vec<Pick> = extra_gate_picks("g1", Mix::PureRandom, &ids, d, &base).unwrap();
        assert_eq!(rnd.len(), van.len());
        assert!(rnd.iter().all(|p| !p.id.starts_with("extra/gate/06/")));
        assert!(rnd.iter().any(|p| p.from != p.to));
        for p in &rnd {
            if p.from != p.to {
                assert_ne!(p.to, "Enemy_Moblin");
                assert!(d.kind(&p.to).unwrap().can_kill.is_some());
            }
        }
        let terms: Vec<crate::slice::enemy_rules::Term> = crate::slice::enemy_rules::terms_with(&rnd, &ids, d).unwrap();
        let traced: usize = ids
            .iter()
            .filter(|id| d.gates.get(&format!("extra/gate_{id:02}")).is_some_and(|g| g.is_gate && g.guards_can_be_swapped && g.opens.as_ref().is_some_and(|o| !(o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty()))))
            .count();
        assert!(traced >= 5, "gates 6, 12, 13, 19 and 20 are traced");
        let mine: usize = terms.iter().filter(|t| ids.iter().any(|id| t.gate == format!("extra/gate_{id:02}"))).count();
        assert_eq!(mine, traced);
    }

    #[test]
    fn a_peahat_is_never_offered_a_place_under_a_low_ceiling() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let mut low: usize = 0;
        for (i, p) in present(d) {
            let room: f64 = ed::offered(p.spot.as_ref().unwrap()).iter().filter(|o| o.anchor == ed::Anchor::Floor).filter_map(|o| o.space.headroom).fold(0.0, f64::max);
            let peahat: bool = f.at[i].iter().any(|k| k.family == "Peahat" && k.body.is_some_and(|b| b.rise > 1.0 && b.height > 1.0));
            if room < 12.0 {
                low += 1;
                assert!(!peahat, "{} has {room} m of room and is offered a Peahat", p.id);
            }
        }
        println!("PEAHAT-FIT places with under 12 m of room: {low}");
        assert!(low > 100);
        for id in ["2aeff97ee0b5388c", "fc29187ae9e8945e"] {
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
            let gs: Map<String, Placement> = fill_map(seed);
            for pct in [500, 900] {
                for a in extras(seed, Mix::PureRandom, pct, d).unwrap().iter().filter(|a| a.kind == "Enemy_Bari") {
                    let p: &Placement = find_extra(d, &gs, &a.id);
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

    fn insane(skip: &str) -> Data {
        let mut alt: Data = data().clone();
        for k in alt.kinds.values_mut() {
            k.holds_item = Some(k.id != skip);
            k.dies = Some(ed::Death::Once);
        }
        for p in alt.placements.iter_mut().filter(|p| p.source == Source::Vanilla && p.scope == Scope::Enemy && p.region.is_some()) {
            p.item_spot = Some([0.0, 0.0, 0.0]);
        }
        alt
    }

    fn most_drawn(d: &Data) -> String {
        let f: Fits = fits_of(d);
        let mut n: Tree<&str, usize> = Tree::new();
        for (i, p) in present(d).filter(|(_, p)| p.can_be_swapped && p.region.is_some()) {
            for k in f.at[i].iter().filter(|k| k.can_kill.is_some() && k.id != p.kind) {
                *n.entry(k.id.as_str()).or_insert(0) += 1;
            }
        }
        n.into_iter().max_by_key(|x| x.1).map(|x| x.0.to_string()).unwrap()
    }

    #[test]
    fn with_insanity_on_a_counted_placement_draws_only_kinds_that_hold_an_item() {
        let skip: String = most_drawn(&insane(""));
        let d: Data = insane(&skip);
        let must: Set<&str> = crate::enemy_insanity::pick::held(&d);
        assert!(must.len() > 100, "{}", must.len());
        let on: Fits = fits_for(&d, true);
        let off: Fits = fits_for(&d, false);
        assert_eq!(on.must, must);
        assert!(off.must.is_empty());
        for (i, p) in present(&d) {
            if must.contains(p.id.as_str()) {
                assert!(on.at[i].iter().all(|k| counts(k) && k.id != skip), "{}", p.id);
            } else {
                assert_eq!(on.at[i].len(), off.at[i].len(), "{}", p.id);
            }
        }
        let (mut cut_on, mut cut_off): (usize, usize) = (0, 0);
        for mix in [Mix::PureRandom, Mix::Easy, Mix::Hard, Mix::VeryHard, Mix::Shuffle] {
            for s in 0..10 {
                let seed: String = format!("holds-{s}");
                let a: Plan = planned(&seed, mix, &d, &on, &[]).unwrap();
                let b: Plan = planned(&seed, mix, &d, &off, &[]).unwrap();
                cut_on += a.picks.iter().filter(|k| must.contains(k.id.as_str()) && k.to == skip).count();
                cut_off += b.picks.iter().filter(|k| must.contains(k.id.as_str()) && k.to == skip).count();
                assert!(a.picks.iter().filter(|k| must.contains(k.id.as_str())).all(|k| d.kind(&k.to).is_some_and(counts)), "{mix:?} {seed}");
            }
        }
        println!("{skip} is not proven: drawn at a counted placement {cut_on} times with the fit, {cut_off} times without it");
        assert_eq!(cut_on, 0);
        assert!(cut_off > 0);
    }

    #[test]
    fn a_kind_refused_as_vanilla_is_refused_as_drawn() {
        let skip: String = most_drawn(&insane(""));
        let mut d: Data = insane("");
        d.kinds.get_mut(&skip).unwrap().dies = Some(ed::Death::Splits);
        let must: Set<&str> = crate::enemy_insanity::pick::held(&d);
        assert!(must.len() > 100, "{}", must.len());
        assert!(present(&d).filter(|(_, p)| p.kind == skip).all(|(_, p)| !must.contains(p.id.as_str())));
        let on: Fits = fits_for(&d, true);
        let off: Fits = fits_for(&d, false);
        let mut drawn_off: usize = 0;
        for (i, p) in present(&d) {
            if must.contains(p.id.as_str()) {
                assert!(on.at[i].iter().all(|k| k.id != skip), "{}", p.id);
            }
            drawn_off += usize::from(off.at[i].iter().any(|k| k.id == skip));
        }
        println!("{skip} splits: refused as vanilla and as drawn, allowed at {drawn_off} placements with the fit off");
        assert!(drawn_off > 0);
        let p: &Placement = present(&d).map(|x| x.1).find(|p| must.contains(p.id.as_str()) && p.hash.is_some_and(|h| d.at_hash(h).len() == 1)).unwrap();
        let e: Entry = Entry { map: Some(p.map.clone()), hash: p.hash.unwrap(), kind: skip, at: None, yaw: None };
        assert!(planned("forced", Mix::Vanilla, &d, &on, &[e]).unwrap_err().to_string().contains("holds_item"));
    }

    #[test]
    fn extra_gate_guards_are_never_counted_placements() {
        let d: Data = insane("");
        let must: Set<&str> = crate::enemy_insanity::pick::held(&d);
        assert!(must.len() > 100, "{}", must.len());
        let mut watched: usize = 0;
        for (id, g) in d.gates.iter().filter(|x| x.0.starts_with("extra/gate_")) {
            for w in &g.watches {
                if d.placement(&w.placement).is_some_and(|p| p.source == Source::Extra) {
                    watched += 1;
                    assert!(!must.contains(w.placement.as_str()), "{id} watches {}", w.placement);
                }
            }
        }
        println!("{watched} extra-gate watches, none of them a counted placement");
        assert!(watched > 0);
    }

    #[test]
    fn a_seed_that_forces_a_kind_without_holds_item_on_a_counted_placement_cannot_be_generated() {
        let skip: String = most_drawn(&insane(""));
        let d: Data = insane(&skip);
        let must: Set<&str> = crate::enemy_insanity::pick::held(&d);
        let p: &Placement = present(&d).map(|x| x.1).find(|p| must.contains(p.id.as_str()) && p.hash.is_some_and(|h| d.at_hash(h).len() == 1) && p.kind != skip).unwrap();
        let e: Entry = Entry { map: Some(p.map.clone()), hash: p.hash.unwrap(), kind: skip.clone(), at: None, yaw: None };
        let on: Fits = fits_for(&d, true);
        let off: Fits = fits_for(&d, false);
        for mix in [Mix::Vanilla, Mix::PureRandom] {
            let err: String = planned("forced", mix, &d, &on, std::slice::from_ref(&e)).unwrap_err().to_string();
            assert!(err.contains("holds_item"), "{err}");
            assert!(planned("forced", mix, &d, &off, std::slice::from_ref(&e)).is_ok());
        }
        let own: Entry = Entry { kind: p.kind.clone(), ..e.clone() };
        assert!(planned("forced", Mix::PureRandom, &d, &on, &[own]).is_ok());
        let free: &Placement = present(&d).map(|x| x.1).find(|p| !must.contains(p.id.as_str()) && p.hash.is_some_and(|h| d.at_hash(h).len() == 1) && p.kind != skip).unwrap();
        let loose: Entry = Entry { map: Some(free.map.clone()), hash: free.hash.unwrap(), ..e };
        assert!(planned("forced", Mix::Vanilla, &d, &on, &[loose]).is_ok(), "a placement that holds no item may take any kind");
    }

    #[test]
    fn large_dungeon_rooms_receive_more_than_twelve_extras_at_ten_x() {
        let d: &Data = data();
        let adds: Vec<Add> = extras("every1", Mix::Vanilla, 900, d).unwrap();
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

    fn extras_over_cap(d: &Data, adds: &[Add], kind: &str, limit: usize) -> usize {
        let mut n: Tree<(&str, Option<i64>, u8), usize> = Tree::new();
        let mut start: Tree<(&str, Option<i64>, u8), usize> = Tree::new();
        for (_, p) in present(d).filter(|(_, p)| p.kind == kind) {
            for g in ages(p.age) {
                *start.entry((p.map.as_str(), p.room, *g)).or_insert(0) += 1;
            }
        }
        n.extend(start.iter().map(|(k, v)| (*k, *v)));
        for a in adds.iter().filter(|a| a.kind == kind) {
            for g in ages(a.age) {
                *n.entry((a.map.as_str(), a.room, *g)).or_insert(0) += 1;
            }
        }
        n.iter().filter(|(k, c)| **c > (*start.get(*k).unwrap_or(&0)).max(limit)).count()
    }

    #[test]
    fn extras_respects_max_per_room_and_per_map_age_cap() {
        let d: &Data = data();
        let mut counts: Tree<String, usize> = Tree::new();
        for a in extras("cap-probe", Mix::PureRandom, 900, d).unwrap() {
            *counts.entry(a.kind).or_insert(0) += 1;
        }
        let kind: &str = d.placeable().iter().filter(|k| k.source == Source::Custom).map(|k| k.id.as_str()).max_by_key(|k| counts.get(*k).copied().unwrap_or(0)).unwrap();
        let mut alt: Data = d.clone();
        alt.kinds.get_mut(kind).unwrap().max_per_room = Some(1);
        let (mut free, mut capped, mut dark): (usize, usize, usize) = (0, 0, 0);
        let dark_cap: usize = cap(d, "Enemy_C_DarkLink") as usize;
        for s in 0..10 {
            let seed: String = format!("extra-cap-{s}");
            let base: Vec<Add> = extras(&seed, Mix::PureRandom, 900, d).unwrap();
            free += extras_over_cap(d, &base, kind, 1);
            dark += extras_over_cap(d, &base, "Enemy_C_DarkLink", dark_cap);
            capped += extras_over_cap(&alt, &extras(&seed, Mix::PureRandom, 900, &alt).unwrap(), kind, 1);
        }
        assert!(free > 0, "the cap never binds for {kind}");
        assert_eq!(capped, 0, "{kind} exceeded cap of 1 in extras");
        assert_eq!(dark, 0, "Enemy_C_DarkLink exceeded cap of {dark_cap} in extras");
    }

    #[test]
    fn extras_caps_3d_80m_neighborhood_density_at_ten_x() {
        let d: &Data = data();
        let adds: Vec<Add> = extras("every1", Mix::Vanilla, 900, d).unwrap();
        let mut by: Map<(&str, u8), Vec<[f64; 3]>> = Map::new();
        for (_, p) in present(d) {
            for g in ages(p.age) {
                by.entry((p.map.as_str(), *g)).or_default().push(p.pos);
            }
        }
        let mut fire_extras: usize = 0;
        let mut hf_extras: usize = 0;
        let mut igc_extras: usize = 0;
        for a in &adds {
            if a.map == "FireTemple" {
                fire_extras += 1;
            } else if a.map == "HyruleField" {
                hf_extras += 1;
            } else if a.map == "InsideGanonCastle" {
                igc_extras += 1;
            }
            for g in ages(a.age) {
                let pts: &mut Vec<[f64; 3]> = by.entry((a.map.as_str(), *g)).or_default();
                pts.push(a.pos);
            }
        }
        let mut max_near: usize = 0;
        let mut fire_max_near: usize = 0;
        for a in &adds {
            for g in ages(a.age) {
                let pts: &[[f64; 3]] = by.get(&(a.map.as_str(), *g)).map_or(&[], Vec::as_slice);
                let n: usize = pts
                    .iter()
                    .filter(|q| {
                        let dx: f64 = q[0] - a.pos[0];
                        let dy: f64 = q[1] - a.pos[1];
                        let dz: f64 = q[2] - a.pos[2];
                        dx * dx + dy * dy + dz * dz <= NEAR_RADIUS_SQ
                    })
                    .count();
                max_near = max_near.max(n);
                if a.map == "FireTemple" {
                    fire_max_near = fire_max_near.max(n);
                }
            }
        }
        println!("NEAR-80M total_extras={} max_near={} fire_extras={} fire_max_near={} hf_extras={} igc_extras={}", adds.len(), max_near, fire_extras, fire_max_near, hf_extras, igc_extras);
        assert!(fire_max_near <= MAX_NEAR_ENEMIES, "FireTemple exceeded 80m cap: {fire_max_near} > {MAX_NEAR_ENEMIES}");
        assert!(max_near <= MAX_NEAR_ENEMIES, "map exceeded 80m cap: {max_near} > {MAX_NEAR_ENEMIES}");
        assert!(hf_extras > 500, "HyruleField should stay high-density, got {hf_extras}");
        assert!(igc_extras > 40, "InsideGanonCastle should stay high-density, got {igc_extras}");
    }

    #[test]
    fn eligible_kinds_filters_by_soul_and_none_returns_all_placeable() {
        let d: &Data = data();
        let all: Vec<&Kind> = eligible_kinds(d, None);
        assert_eq!(all.len(), d.placeable().len());
        let every: Vec<String> = ed::SOULS.iter().map(|(s, _, _)| s.to_string()).collect();
        assert_eq!(eligible_kinds(d, Some(&every)).len(), all.len());
        let one: Vec<String> = vec!["keese".to_string(), "stalchild".to_string(), "scrub".to_string()];
        let kept: Vec<&Kind> = eligible_kinds(d, Some(&one));
        assert!(!kept.is_empty() && kept.len() < all.len());
        assert!(kept.iter().all(|k| one.iter().any(|s| s.eq_ignore_ascii_case(k.filter_key()))));
        assert!(kept.iter().any(|k| k.filter_key() == "Stalchild"));
        assert!(kept.iter().any(|k| k.filter_key() == "Scrub"));
        let empty: Vec<String> = Vec::new();
        assert!(eligible_kinds(d, Some(&empty)).is_empty());
    }

    #[test]
    fn filtered_plan_extras_and_gates_draw_only_from_enabled_souls_and_warn_on_empty_pool() {
        let d: &Data = data();
        let allow: Vec<String> = vec!["stalfos".to_string(), "wolfos".to_string(), "lizalfos".to_string()];
        let f: Fits = fits_of_souls(d, Some(&allow));
        let p: Plan = planned("grp-1", Mix::PureRandom, d, &f, &[]).unwrap();
        assert!(!p.picks.is_empty());
        assert!(p.picks.iter().all(|k| allow.iter().any(|s| s.eq_ignore_ascii_case(d.kind(&k.to).unwrap().filter_key()))));
        let adds: Vec<Add> = extras_with("grp-1", Mix::PureRandom, 100, d, Some(&allow)).unwrap();
        let g1: Map<String, Placement> = fill_map("grp-1");
        for a in &adds {
            let fp: &Placement = find_extra(d, &g1, &a.id);
            let orig: &str = if fp.always { fp.kind.as_str() } else { extra_kind_remap(fp.kind.as_str()) };
            if a.kind != orig {
                assert!(allow.iter().any(|s| s.eq_ignore_ascii_case(d.kind(&a.kind).unwrap().filter_key())));
            }
        }
        let ids: Vec<u8> = vec![6, 12, 13, 19, 20];
        let gp: Vec<Pick> = extra_gate_picks_with("grp-1", Mix::PureRandom, &ids, d, &p.picks, Some(&allow)).unwrap();
        for k in &gp {
            if k.from != k.to {
                assert!(allow.iter().any(|s| s.eq_ignore_ascii_case(d.kind(&k.to).unwrap().filter_key())));
            }
        }
        let none_allowed: Vec<String> = Vec::new();
        let empty_fits: Fits = fits_of_souls(d, Some(&none_allowed));
        for mix in [Mix::PureRandom, Mix::Shuffle] {
            let ep: Plan = planned("grp-empty", mix, d, &empty_fits, &[]).unwrap();
            assert!(ep.picks.is_empty(), "{mix:?}");
            assert_eq!(ep.warn.len(), 1, "{mix:?} should emit one summary warning on empty pool");
            assert!(ep.warn[0].starts_with("enemy kinds:") && ep.warn[0].contains("placement(s) kept their original kind because no enabled kind fit"), "{mix:?}: {:?}", ep.warn);
        }
    }

    #[test]
    fn default_all_souls_enabled_matches_unrestricted_byte_for_byte() {
        let d: &Data = data();
        let every: Vec<String> = ed::SOULS.iter().map(|(s, _, _)| s.to_string()).collect();
        let f_none: Fits = fits_of_souls(d, None);
        let f_all: Fits = fits_of_souls(d, Some(&every));
        for mix in DRAWN {
            let a: Plan = planned("eq-seed", *mix, d, &f_none, &[]).unwrap();
            let b: Plan = planned("eq-seed", *mix, d, &f_all, &[]).unwrap();
            assert_eq!(a.picks, b.picks, "{mix:?}");
        }
        let ea: Vec<Add> = extras_with("eq-seed", Mix::PureRandom, 100, d, None).unwrap();
        let eb: Vec<Add> = extras_with("eq-seed", Mix::PureRandom, 100, d, Some(&every)).unwrap();
        assert_eq!(ea, eb);
        let ids: Vec<u8> = all_gates();
        let ga: Vec<Pick> = extra_gate_picks_with("eq-seed", Mix::PureRandom, &ids, d, &[], None).unwrap();
        let gb: Vec<Pick> = extra_gate_picks_with("eq-seed", Mix::PureRandom, &ids, d, &[], Some(&every)).unwrap();
        assert_eq!(ga, gb);
    }

    #[test]
    fn wall_clinging_spots_reject_floor_kinds_without_an_open_floor_point() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let stal: &Kind = d.kind("Enemy_Stalfos").unwrap();
        let keese: &Kind = d.kind("Enemy_Keese").unwrap();
        let skwall: &Kind = d.kind("Enemy_Skullwalltula").unwrap();
        let (gi, gp): (usize, &Placement) = present(d).find(|(_, p)| p.id == "6cb11fd96af0346f").unwrap();
        assert_eq!(gp.kind, "Enemy_Skullwalltula");
        assert!(!holds(d, stal, gp));
        assert!(f.at[gi].iter().all(|k| !k.anchors.contains(&ed::Anchor::Floor) || cl(k)), "{:?}", f.at[gi].iter().map(|k| &k.id).collect::<Vec<_>>());
        assert!(holds(d, keese, gp) && holds(d, skwall, gp));
        let floor_kinds: Vec<&Kind> = d.placeable().into_iter().filter(|k| k.anchors.contains(&ed::Anchor::Floor) && !cl(k)).collect();
        assert!(!floor_kinds.is_empty());
        let (mut wall_places, mut open_floor_wall): (usize, usize) = (0, 0);
        for (i, p) in present(d).filter(|(_, p)| p.can_be_swapped && d.kind(&p.kind).is_some_and(|k| cl(k) && k.anchors.contains(&ed::Anchor::Wall))) {
            wall_places += 1;
            let has_open: bool = p.spot.as_ref().and_then(|s| s.nearest_open).is_some_and(|o| o.distance <= ed::REGION + ed::SLACK && o.anchor == ed::Anchor::Floor);
            if has_open {
                open_floor_wall += 1;
            }
            for k in &floor_kinds {
                let ok: bool = holds(d, k, p);
                let want: bool = p.spot.as_ref().and_then(|s| s.nearest_open).is_some_and(|o| o.distance <= ed::REGION + ed::SLACK && k.anchors.contains(&o.anchor));
                assert_eq!(ok, want, "{} -> {}", p.id, k.id);
                if !want {
                    assert!(!f.at[i].iter().any(|x| x.id == k.id), "{} should not fit {}", p.id, k.id);
                }
            }
            assert!(holds(d, keese, p) && holds(d, skwall, p));
        }
        assert!(wall_places > 0 && open_floor_wall > 0 && open_floor_wall < wall_places);
        for mix in DRAWN {
            for s in 0..5 {
                let plan: Plan = planned(&format!("wall-{s}"), *mix, d, &f, &[]).unwrap();
                for pk in &plan.picks {
                    let pl: &Placement = d.placement(&pk.id).unwrap();
                    if pl.map == "DesertColossus" && d.kind(&pk.from).is_some_and(|k| cl(k) && k.anchors.contains(&ed::Anchor::Wall)) {
                        let to: &Kind = d.kind(&pk.to).unwrap();
                        assert!(!to.anchors.contains(&ed::Anchor::Floor) || cl(to), "{mix:?} {} -> {}", pk.id, pk.to);
                    }
                }
            }
        }
    }

    #[test]
    fn minibosses_anywhere_off_separates_vanilla_miniboss_and_ordinary_spots() {
        let d: &Data = data();
        let f: Fits = fits_of_with(d, false, None);
        let named: [(&str, Option<i64>, &str); 5] = [
            ("ForestTemple", Some(17), "Enemy_Stalfos_Weak"),
            ("SpiritTemple", None, "Enemy_IronKnuckle_Silver"),
            ("FireTemple", None, "Enemy_MiddleBoss_FlareDancer"),
            ("BottomOfTheWell", None, "Enemy_DeadHand"),
            ("GerudoTrainingGround", None, "Enemy_Wolfos_White"),
        ];
        for (map, room, kind) in named {
            let mut found: usize = 0;
            for (i, p) in present(d).filter(|(_, p)| p.can_be_swapped && p.map == map && p.kind == kind && (room.is_none() || p.room == room)) {
                found += 1;
                assert!(!f.at[i].is_empty(), "{map} {} has no fitting minibosses", p.id);
                assert!(f.at[i].iter().all(|k| k.is_miniboss()), "{map} {} allowed non-miniboss", p.id);
            }
            assert!(found > 0, "expected swappable vanilla miniboss spot for {map} {kind}");
        }
        let (mut mb_picks, mut ord_picks, mut shuf_mb_picks): (usize, usize, usize) = (0, 0, 0);
        for mix in DRAWN {
            for s in 0..10 {
                let seed: String = format!("mb-off-{s}");
                let plan: Plan = planned(&seed, *mix, d, &f, &[]).unwrap();
                for pk in &plan.picks {
                    let from_mb: bool = d.kind(&pk.from).is_some_and(Kind::is_miniboss);
                    let to_mb: bool = d.kind(&pk.to).is_some_and(Kind::is_miniboss);
                    assert_eq!(from_mb, to_mb, "{mix:?} {seed} {}: {} (mb={from_mb}) -> {} (mb={to_mb})", pk.id, pk.from, pk.to);
                    if from_mb {
                        mb_picks += 1;
                        if *mix == Mix::Shuffle {
                            shuf_mb_picks += 1;
                        }
                    } else {
                        ord_picks += 1;
                    }
                }
            }
        }
        assert!(mb_picks > 0 && ord_picks > 0 && shuf_mb_picks > 0, "mb={mb_picks} ord={ord_picks} shuf_mb={shuf_mb_picks}");
    }

    #[test]
    fn minibosses_anywhere_on_allows_vanilla_crossover() {
        let d: &Data = data();
        let f_default: Fits = fits_of(d);
        let f_on: Fits = fits_of_with(d, true, None);
        assert_eq!(f_default.at.len(), f_on.at.len());
        for (a, b) in f_default.at.iter().zip(f_on.at.iter()) {
            assert_eq!(a.len(), b.len());
        }
        let (mut mb_to_ord, mut ord_to_mb): (usize, usize) = (0, 0);
        for mix in DRAWN {
            for s in 0..10 {
                let picks: Vec<Pick> = plan_with(&format!("mb-on-{s}"), *mix, d, &[], true, None).unwrap();
                for pk in &picks {
                    let from_mb: bool = d.kind(&pk.from).is_some_and(Kind::is_miniboss);
                    let to_mb: bool = d.kind(&pk.to).is_some_and(Kind::is_miniboss);
                    if from_mb && !to_mb {
                        mb_to_ord += 1;
                    } else if !from_mb && to_mb {
                        ord_to_mb += 1;
                    }
                }
            }
        }
        assert!(mb_to_ord > 0 && ord_to_mb > 0, "mb_to_ord={mb_to_ord} ord_to_mb={ord_to_mb}");
    }

    #[test]
    fn extras_and_extra_gate_picks_ignore_minibosses_anywhere() {
        let d: &Data = data();
        let adds: Vec<Add> = extras("mb-extras", Mix::PureRandom, 900, d).unwrap();
        let extra_mb: usize = adds.iter().filter(|a| d.kind(&a.kind).is_some_and(Kind::is_miniboss)).count();
        let extra_ord: usize = adds.iter().filter(|a| d.kind(&a.kind).is_some_and(|k| !k.is_miniboss())).count();
        assert!(extra_mb > 0 && extra_ord > 0, "extra_mb={extra_mb} extra_ord={extra_ord}");
        let ids: Vec<u8> = d
            .gates
            .values()
            .filter(|g| g.source == Source::Extra && g.guards_can_be_swapped)
            .filter_map(|g| g.id.strip_prefix("extra/gate_").and_then(|s| s.parse::<u8>().ok()))
            .collect();
        assert!(!ids.is_empty());
        let base_on: Vec<Pick> = plan_with("mb-gates", Mix::PureRandom, d, &[], true, None).unwrap();
        let base_off: Vec<Pick> = plan_with("mb-gates", Mix::PureRandom, d, &[], false, None).unwrap();
        let gp_on: Vec<Pick> = extra_gate_picks("mb-gates", Mix::PureRandom, &ids, d, &base_on).unwrap();
        let gp_off: Vec<Pick> = extra_gate_picks("mb-gates", Mix::PureRandom, &ids, d, &base_off).unwrap();
        let extra_only = |ps: &[Pick]| -> Vec<(String, String)> {
            ps.iter().filter(|pk| d.placement(&pk.id).is_some_and(|p| p.source == Source::Extra)).map(|pk| (pk.id.clone(), pk.to.clone())).collect()
        };
        let on_extra: Vec<(String, String)> = extra_only(&gp_on);
        let off_extra: Vec<(String, String)> = extra_only(&gp_off);
        assert_eq!(on_extra, off_extra);
        let mut gate_mb: usize = 0;
        for s in 0..10 {
            let gp: Vec<Pick> = extra_gate_picks(&format!("mb-gates-{s}"), Mix::PureRandom, &ids, d, &[]).unwrap();
            gate_mb += gp.iter().filter(|pk| d.placement(&pk.id).is_some_and(|p| p.source == Source::Extra) && d.kind(&pk.to).is_some_and(Kind::is_miniboss)).count();
        }
        assert!(gate_mb > 0, "extra_gate_picks should still draw minibosses on extra guard spots");
    }

    #[test]
    fn minibosses_anywhere_off_combines_with_enemy_groups_filter() {
        let d: &Data = data();
        let allow: Vec<String> = vec!["stalfos".to_string(), "wolfos".to_string(), "iron_knuckle".to_string()];
        let f: Fits = fits_of_with(d, false, Some(&allow));
        let p: Plan = planned("mb-grp-1", Mix::PureRandom, d, &f, &[]).unwrap();
        assert!(!p.picks.is_empty());
        for pk in &p.picks {
            let from_mb: bool = d.kind(&pk.from).is_some_and(Kind::is_miniboss);
            let to: &Kind = d.kind(&pk.to).unwrap();
            assert_eq!(from_mb, to.is_miniboss(), "{} -> {}", pk.from, pk.to);
            assert!(allow.iter().any(|s| s.eq_ignore_ascii_case(to.filter_key())), "{} not in allow", pk.to);
        }
    }

    #[test]
    fn lava_red_bubble_spots_only_draw_air_kinds() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let lava: [&str; 4] = ["FireTemple", "DeathMountainCrater", "GerudoTrainingGround", "InsideGanonCastle"];
        let mut ids: Set<&str> = Set::new();
        for (i, p) in present(d).filter(|(_, p)| p.kind == "Enemy_Bubble_Red" && lava.contains(&p.map.as_str())) {
            let s: &ed::Spot = p.spot.as_ref().expect("lava red bubble spot");
            assert!(!s.offers.is_empty(), "{} has no offers", p.id);
            assert!(s.offers.iter().all(|o| o.anchor == ed::Anchor::Air), "{} has non-air offer", p.id);
            assert!(s.nearest_open.is_none(), "{} has nearest_open", p.id);
            if p.can_be_swapped {
                ids.insert(p.id.as_str());
                assert!(!f.at[i].is_empty(), "{} has no fitting kinds", p.id);
                assert!(f.at[i].iter().all(|k| k.anchors.contains(&ed::Anchor::Air)), "{} fits non-air kind", p.id);
            }
        }
        assert_eq!(ids.len(), 30, "expected 30 swappable lava red bubble spots");
        let mut drawn: usize = 0;
        for mix in DRAWN {
            for s in 0..10 {
                let seed: String = format!("lava-air-{s}");
                let plan: Plan = planned(&seed, *mix, d, &f, &[]).unwrap();
                for pk in &plan.picks {
                    if ids.contains(pk.id.as_str()) {
                        let k: &Kind = d.kind(&pk.to).expect("picked kind");
                        assert!(k.anchors.contains(&ed::Anchor::Air), "{mix:?} {seed} {}: picked non-air {}", pk.id, pk.to);
                        assert_ne!(pk.to, "Enemy_ReDead");
                        drawn += 1;
                    }
                }
            }
        }
        assert!(drawn > 0, "expected picks on lava red bubble spots");
    }

    #[test]
    fn extra_fill_remaps_unplaceable_kinds_and_gates_minibosses_to_5x_non_child() {
        let d: &Data = data();
        let always_ids: Set<&str> = always(d).map(|p| p.id.as_str()).collect();
        let low: Vec<Add> = extras("reg-305-seed", Mix::Vanilla, 200, d).unwrap();
        assert!(!low.is_empty());
        for a in &low {
            if always_ids.contains(a.id.as_str()) {
                continue;
            }
            assert_ne!(a.kind, "Enemy_Guay_Fixed");
            assert_ne!(a.kind, "Enemy_Wallmaster");
            let k: &Kind = d.kind(&a.kind).expect("extra kind");
            assert!(k.can_be_randomly_placed, "unplaceable extra kind {}", a.kind);
            assert!(!k.is_miniboss(), "miniboss {} appeared at 2x ({})", a.kind, a.map);
        }
        let high: Vec<Add> = extras("reg-305-seed", Mix::Vanilla, 500, d).unwrap();
        let mut high_mb: usize = 0;
        for a in &high {
            if always_ids.contains(a.id.as_str()) {
                continue;
            }
            let k: &Kind = d.kind(&a.kind).expect("extra kind");
            assert!(k.can_be_randomly_placed, "unplaceable extra kind {}", a.kind);
            if k.is_miniboss() {
                assert_ne!(a.age, Age::Child, "miniboss {} on Child map {}", a.kind, a.map);
                assert_ne!(a.map, "InsideTheDekuTree", "miniboss {} in Deku Tree", a.kind);
                high_mb += 1;
            }
        }
        assert!(high_mb > 0, "expected adult minibosses at 5x");
    }
}
