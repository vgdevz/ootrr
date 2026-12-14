use std::collections::{BTreeMap as Tree, HashMap as Map};
use std::sync::OnceLock as Once;

use crate::enemy_rando::swap_why::Why as W;
use crate::error::{Error as E, Res};
use crate::json::{self as js, Json as J};

pub const KINDS: &str = include_str!("../../../../data/enemy_kinds.json");
pub const PLACEMENTS: &str = include_str!(concat!(env!("OUT_DIR"), "/enemy_placements.min.json"));
pub const GATES: &str = include_str!("../../../../data/gates.json");
pub const KINDS_FILE: &str = "data/enemy_kinds.json";
pub const PLACEMENTS_FILE: &str = "data/enemy_placements.json";
pub const GATES_FILE: &str = "data/gates.json";
pub const RANK_MIN: u8 = 1;
pub const RANK_MAX: u8 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Floor,
    Ceiling,
    Wall,
    Air,
    WaterSurface,
    Underwater,
    Sand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Movement {
    Walks,
    Hops,
    Flies,
    Swims,
    Hangs,
    Burrows,
    Fixed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Vanilla,
    Special,
    Hand,
    Generated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Vanilla,
    Custom,
    Extra,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Age {
    Child,
    Adult,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Enemy,
    Boss,
    Scrub,
    GoldSkulltula,
    DreamWorld,
}

pub const ANCHORS: &[(&str, Anchor)] = &[
    ("floor", Anchor::Floor),
    ("ceiling", Anchor::Ceiling),
    ("wall", Anchor::Wall),
    ("air", Anchor::Air),
    ("water_surface", Anchor::WaterSurface),
    ("underwater", Anchor::Underwater),
    ("sand", Anchor::Sand),
];
pub const MOVES: &[(&str, Movement)] = &[
    ("walks", Movement::Walks),
    ("hops", Movement::Hops),
    ("flies", Movement::Flies),
    ("swims", Movement::Swims),
    ("hangs", Movement::Hangs),
    ("burrows", Movement::Burrows),
    ("fixed", Movement::Fixed),
];
pub const KIND_SOURCES: &[(&str, Source)] = &[("vanilla", Source::Vanilla), ("custom", Source::Custom)];
pub const PLACE_ORIGINS: &[(&str, Origin)] = &[("vanilla", Origin::Vanilla), ("special", Origin::Special), ("hand", Origin::Hand), ("generated", Origin::Generated)];
pub const PLACE_SOURCES: &[(&str, Source)] =&[("vanilla", Source::Vanilla), ("extra", Source::Extra)];
pub const AGES: &[(&str, Age)] = &[("child", Age::Child), ("adult", Age::Adult), ("both", Age::Both)];
pub const SCOPES: &[(&str, Scope)] = &[
    ("enemy", Scope::Enemy),
    ("boss", Scope::Boss),
    ("scrub", Scope::Scrub),
    ("gold_skulltula", Scope::GoldSkulltula),
    ("dream_world", Scope::DreamWorld),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Space {
    pub clear_radius: Option<f64>,
    pub headroom: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub radius: f64,
    pub height: f64,
    pub rise: f64,
}

pub const SLACK: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizes {
    pub min: f64,
    pub max: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dies {
    pub sword: Option<bool>,
    pub bomb: Option<bool>,
    pub boomerang: Option<bool>,
    pub stick: Option<bool>,
    pub slingshot: Option<bool>,
    pub hammer: Option<bool>,
    pub dins_fire: Option<bool>,
    pub hookshot: Option<bool>,
    pub shield: Option<bool>,
    pub bow: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kind {
    pub id: String,
    pub name: String,
    pub rank: Option<u8>,
    pub source: Source,
    pub base: Option<String>,
    pub family: String,
    pub soul: Option<String>,
    pub can_kill: Option<String>,
    pub dies_by: Dies,
    pub dies_by_combo: Vec<[&'static str; 2]>,
    pub movement: Option<Movement>,
    pub anchors: Vec<Anchor>,
    pub body: Option<Body>,
    pub scale: Option<Sizes>,
    pub needs: Option<Space>,
    pub enters_voids: Option<bool>,
    pub enters_voids_note: Option<String>,
    pub enters_water: Option<bool>,
    pub enters_water_note: Option<String>,
    pub spawns_alone: Option<bool>,
    pub companions: Vec<String>,
    pub max_per_room: Option<u32>,
    pub drops: Option<String>,
    pub outputs: Option<Vec<String>>,
    pub can_be_placed: bool,
    pub cannot_be_placed_reason: Option<String>,
    pub links_not_needed: Option<String>,
    pub ground_lift: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Offer {
    pub anchor: Anchor,
    pub space: Space,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Open {
    pub pos: [f64; 3],
    pub anchor: Anchor,
    pub distance: f64,
    pub space: Space,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub offers: Vec<Offer>,
    pub floor_drop: Option<f64>,
    pub water_depth: Option<f64>,
    pub nearest_open: Option<Open>,
    pub has_voids: Option<bool>,
    pub offers_from: String,
    pub water_near: Option<bool>,
}

pub const REGION: f64 = 3.0;
pub const AIR_DROP: f64 = 0.6;
pub const OFFERS_FROM: &[&str] = &["region", "region, water from the kind", "point"];

#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub id: String,
    pub hash: Option<u64>,
    pub source: Source,
    pub origin: Origin,
    pub gate: Option<String>,
    pub setting: Option<String>,
    pub shuffle: bool,
    pub map: String,
    pub room: Option<i64>,
    pub age: Age,
    pub kind: String,
    pub scale: Option<f64>,
    pub scope: Scope,
    pub pos: [f64; 3],
    pub rot_y: f64,
    pub spot: Option<Spot>,
    pub drop: Option<String>,
    pub can_be_swapped: bool,
    pub cannot_be_swapped_reason: Option<String>,
    pub always: bool,
    pub behavior: Option<String>,
    pub generated: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opens {
    pub locations: Vec<String>,
    pub exits: Vec<String>,
    pub entries: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Watch {
    pub placement: String,
    pub reads: Vec<String>,
    pub counted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub center: [f64; 3],
    pub half: [f64; 2],
    pub height: f64,
    pub yaw: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Barrier {
    pub name: String,
    pub map: String,
    pub walls: Vec<([f64; 3], [f64; 3])>,
    pub sink: f64,
    pub radius: f64,
    pub guard_kind: Option<String>,
    pub more_kind: Option<String>,
    pub loose: Vec<[f64; 3]>,
    pub scale: f64,
    pub closed_forest_only: bool,
    pub held: bool,
    pub zone: Option<Zone>,
    pub spot: Option<[f32; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gate {
    pub id: String,
    pub barrier: Option<Barrier>,
    pub source: Source,
    pub setting: Option<String>,
    pub map: String,
    pub room: Option<i64>,
    pub module: Option<String>,
    pub timed: bool,
    pub opens: Option<Opens>,
    pub watches: Vec<Watch>,
    pub requires: Option<String>,
    pub is_gate: bool,
    pub not_a_gate_reason: Option<String>,
    pub guards_can_be_swapped: bool,
    pub guards_cannot_be_swapped_reason: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Data {
    pub kinds: Tree<String, Kind>,
    pub placements: Vec<Placement>,
    pub gates: Tree<String, Gate>,
    ids: Map<String, usize>,
    keeps: Map<u64, usize>,
    hashes: Map<u64, Vec<usize>>,
}

fn bad(w: &str, f: &str, what: &str) -> E {
    E::Msg(format!("enemy data: {w}: field {f} {what}"))
}

fn field<'a>(j: &'a J, w: &str, f: &str) -> Res<&'a J> {
    j.get(f).ok_or_else(|| bad(w, f, "is missing"))
}

fn maybe<T>(j: &J, w: &str, f: &str, p: impl Fn(&J) -> Option<T>, want: &str) -> Res<Option<T>> {
    let v: &J = field(j, w, f)?;
    if matches!(v, J::Null) {
        return Ok(None);
    }
    p(v).map(Some).ok_or_else(|| bad(w, f, &format!("is not {want}")))
}

fn must<T>(j: &J, w: &str, f: &str, p: impl Fn(&J) -> Option<T>, want: &str) -> Res<T> {
    maybe(j, w, f, p, want)?.ok_or_else(|| bad(w, f, &format!("is null, wanted {want}")))
}

fn text(v: &J) -> Option<String> {
    v.as_str().map(|s| s.to_string())
}

fn num(v: &J) -> Option<f64> {
    v.as_f64()
}

fn or_null<T>(v: &J, p: impl Fn(&J) -> Option<T>) -> Option<Option<T>> {
    if matches!(v, J::Null) { Some(None) } else { p(v).map(Some) }
}

fn texts(v: &J) -> Option<Vec<String>> {
    v.as_arr()?.iter().map(text).collect()
}

fn word<T: Copy>(t: &'static [(&'static str, T)]) -> impl Fn(&J) -> Option<T> {
    move |v: &J| -> Option<T> {
        let s: &str = v.as_str()?;
        t.iter().find(|(n, _)| *n == s).map(|(_, x)| *x)
    }
}

fn vec3(v: &J) -> Option<[f64; 3]> {
    match v.as_arr()? {
        [x, y, z] => Some([x.as_f64()?, y.as_f64()?, z.as_f64()?]),
        _ => None,
    }
}

fn space(v: &J) -> Option<Space> {
    Some(Space { clear_radius: or_null(v.get("clear_radius")?, num)?, headroom: or_null(v.get("headroom")?, num)? })
}

fn offer(v: &J) -> Option<Offer> {
    Some(Offer { anchor: word(ANCHORS)(v.get("anchor")?)?, space: space(v)? })
}

fn open(v: &J) -> Option<Open> {
    Some(Open { pos: vec3(v.get("pos")?)?, anchor: word(ANCHORS)(v.get("anchor")?)?, distance: v.get("distance")?.as_f64()?, space: space(v)? })
}

fn spot(v: &J) -> Option<Spot> {
    let offers: Vec<Offer> = v.get("offers")?.as_arr()?.iter().map(offer).collect::<Option<Vec<Offer>>>()?;
    let from: String = text(v.get("offers_from")?).filter(|s| OFFERS_FROM.contains(&s.as_str()))?;
    Some(Spot { offers, floor_drop: or_null(v.get("floor_drop")?, num)?, water_depth: or_null(v.get("water_depth")?, num)?, nearest_open: or_null(v.get("nearest_open")?, open)?, has_voids: or_null(v.get("has_voids")?, J::as_bool)?, offers_from: from, water_near: or_null(v.get("water_near")?, J::as_bool)? })
}

fn watch(v: &J) -> Option<Watch> {
    Some(Watch { placement: text(v.get("placement")?)?, reads: texts(v.get("reads")?)?, counted: v.get("counted")?.as_bool()? })
}

fn reason(j: &J, w: &str, can: &str, why: &str, ok: bool) -> Res<Option<String>> {
    let given: Option<String> = match j.get(why) {
        None => None,
        Some(v) => or_null(v, text).ok_or_else(|| bad(w, why, "is not text"))?,
    };
    let given: Option<String> = given.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    if !ok && given.is_none() {
        return Err(bad(w, why, &format!("is missing, and {can} is false")));
    }
    Ok(given)
}

fn entries<'a>(j: &'a J, file: &str) -> Res<&'a [(String, J)]> {
    j.as_obj().ok_or_else(|| E::Msg(format!("enemy data: {file}: the top level is not an object")))
}

fn parsed(t: &str, file: &str) -> Res<J> {
    js::parse(t).map_err(|e| E::Msg(format!("enemy data: {file}: {e}")))
}

fn dies(j: &J, w: &str) -> Res<Dies> {
    let f = |n: &str| maybe(j, w, n, J::as_bool, "true, false or null");
    Ok(Dies {
        sword: f("dies_by_sword")?,
        bomb: f("dies_by_bomb")?,
        boomerang: f("dies_by_boomerang")?,
        stick: f("dies_by_stick")?,
        slingshot: f("dies_by_slingshot")?,
        hammer: f("dies_by_hammer")?,
        dins_fire: f("dies_by_dins_fire")?,
        hookshot: f("dies_by_hookshot")?,
        shield: f("dies_by_shield")?,
        bow: f("dies_by_bow")?,
    })
}

fn weapon(v: &J) -> Option<&'static str> {
    let s: &str = v.as_str()?;
    crate::enemy_rando::kill_gen::WEAPONS.iter().find(|w| w.0 == s).map(|w| w.0)
}

fn combos(v: &J) -> Option<Vec<[&'static str; 2]>> {
    v.as_arr()?
        .iter()
        .map(|p| {
            let n: Vec<&'static str> = p.as_arr()?.iter().map(weapon).collect::<Option<Vec<&'static str>>>()?;
            (n.len() == 2 && n[0] != n[1]).then(|| [n[0], n[1]])
        })
        .collect()
}

fn kind(id: &str, j: &J) -> Res<Kind> {
    let w: String = format!("{KINDS_FILE} {id}");
    let w: &str = &w;
    let can: bool = must(j, w, "can_be_placed", J::as_bool, "true or false")?;
    let why: Option<String> = reason(j, w, "can_be_placed", "cannot_be_placed_reason", can)?;
    let voids: Option<bool> = maybe(j, w, "enters_voids", J::as_bool, "true, false or null")?;
    let seen: Option<String> = reason(j, w, "enters_voids", "enters_voids_note", true)?;
    if voids.is_some() && seen.is_none() {
        return Err(bad(w, "enters_voids_note", "is missing, and enters_voids is not null"));
    }
    let water: Option<bool> = if j.get("enters_water").is_some() { maybe(j, w, "enters_water", J::as_bool, "true, false or null")? } else { None };
    let wet: Option<String> = reason(j, w, "enters_water", "enters_water_note", true)?;
    if water.is_some() && wet.is_none() {
        return Err(bad(w, "enters_water_note", "is missing, and enters_water is not null"));
    }
    let k: Kind = Kind {
        id: id.to_string(),
        name: must(j, w, "name", text, "text")?,
        rank: rank(j, w)?,
        source: must(j, w, "source", word(KIND_SOURCES), "vanilla or custom")?,
        base: maybe(j, w, "base", text, "text")?,
        family: must(j, w, "family", text, "text")?,
        soul: maybe(j, w, "soul", text, "text")?,
        can_kill: maybe(j, w, "can_kill", text, "text")?,
        dies_by: dies(j, w)?,
        dies_by_combo: if j.get("dies_by_combo").is_some() { must(j, w, "dies_by_combo", combos, "a list of pairs of two different weapon names")? } else { Vec::new() },
        movement: maybe(j, w, "movement", word(MOVES), "a movement")?,
        anchors: must(j, w, "anchors", |v: &J| v.as_arr()?.iter().map(word(ANCHORS)).collect(), "a list of anchors")?,
        body: maybe(j, w, "body", |v: &J| Some(Body { radius: v.get("radius")?.as_f64()?, height: v.get("height")?.as_f64()?, rise: v.get("rise").map_or(Some(0.0), J::as_f64)? }), "an object with radius, height and an optional rise")?,
        scale: maybe(j, w, "scale", |v: &J| Some(Sizes { min: v.get("min")?.as_f64()?, max: v.get("max")?.as_f64()? }), "an object with min and max")?,
        needs: maybe(j, w, "needs", space, "an object with clear_radius and headroom")?,
        enters_voids: voids,
        enters_voids_note: seen,
        enters_water: water,
        enters_water_note: wet,
        spawns_alone: maybe(j, w, "spawns_alone", J::as_bool, "true or false")?,
        companions: must(j, w, "companions", texts, "a list of text")?,
        max_per_room: maybe(j, w, "max_per_room", |v: &J| v.as_i64().and_then(|n| u32::try_from(n).ok()), "a whole number")?,
        drops: maybe(j, w, "drops", text, "text")?,
        outputs: maybe(j, w, "outputs", texts, "a list of text")?,
        can_be_placed: can,
        cannot_be_placed_reason: why,
        links_not_needed: if j.get("links_not_needed").is_some() { Some(must(j, w, "links_not_needed", |v: &J| text(v).filter(|s| !s.is_empty()), "text saying why")?) } else { None },
        ground_lift: if j.get("ground_lift").is_some() { Some(must(j, w, "ground_lift", |v: &J| v.as_f64().filter(|n| *n > 0.0), "a number above 0")?) } else { None },
    };
    above_body(&k, w)?;
    Ok(k)
}

fn above_body(k: &Kind, w: &str) -> Res<()> {
    let (Some(b), Some(n)) = (k.body.as_ref(), k.needs.as_ref()) else {
        return Ok(());
    };
    if n.clear_radius.is_some_and(|c| c + SLACK < b.radius) {
        return Err(bad(w, "needs", &format!("has a clear_radius below the body's radius {}", b.radius)));
    }
    let tall: f64 = b.height + b.rise;
    if n.headroom.is_some_and(|h| h + SLACK < tall) {
        return Err(bad(w, "needs", &format!("has a headroom below the body's height and rise {tall:.3}")));
    }
    Ok(())
}

fn placement(i: usize, j: &J) -> Res<Placement> {
    let id: String = must(j, &format!("{PLACEMENTS_FILE} entry {i}"), "id", text, "text")?;
    let w: String = format!("{PLACEMENTS_FILE} {id}");
    let w: &str = &w;
    let can: bool = must(j, w, "can_be_swapped", J::as_bool, "true or false")?;
    let why: Option<String> = reason(j, w, "can_be_swapped", "cannot_be_swapped_reason", can)?;
    Ok(Placement {
        hash: maybe(j, w, "hash", |v: &J| u64::from_str_radix(v.as_str()?, 16).ok(), "a hex hash")?,
        source: must(j, w, "source", word(PLACE_SOURCES), "vanilla or extra")?,
        origin: must(j, w, "origin", word(PLACE_ORIGINS), "vanilla, special, hand or generated")?,
        gate: if j.get("gate").is_some() { maybe(j, w, "gate", text, "text")? } else { None },
        setting: maybe(j, w, "setting", text, "text")?,
        shuffle: must(j, w, "shuffle", J::as_bool, "true or false")?,
        map: must(j, w, "map", text, "text")?,
        room: maybe(j, w, "room", J::as_i64, "a whole number")?,
        age: must(j, w, "age", word(AGES), "child, adult or both")?,
        kind: must(j, w, "kind", text, "text")?,
        scale: maybe(j, w, "scale", num, "a number")?,
        scope: must(j, w, "scope", word(SCOPES), "a scope")?,
        pos: must(j, w, "pos", vec3, "three numbers")?,
        rot_y: must(j, w, "rot_y", num, "a number")?,
        spot: maybe(j, w, "spot", spot, "a spot (offers, floor_drop, water_depth, nearest_open)")?,
        drop: must(j, w, "drop", |v: &J| or_null(v.get("location")?, text), "an object with location")?,
        can_be_swapped: can,
        cannot_be_swapped_reason: why,
        always: if j.get("always").is_some() { must(j, w, "always", J::as_bool, "true or false")? } else { false },
        behavior: if j.get("behavior").is_some() { maybe(j, w, "behavior", text, "text")? } else { None },
        generated: if j.get("generated").is_some() { maybe(j, w, "generated", text, "text")? } else { None },
        id,
    })
}

fn wall(v: &J) -> Option<([f64; 3], [f64; 3])> {
    match v.as_arr()? {
        [a, b] => Some((vec3(a)?, vec3(b)?)),
        _ => None,
    }
}

fn zone(v: &J) -> Option<Zone> {
    let half: [f64; 2] = match v.get("half")?.as_arr()? {
        [x, z] => [x.as_f64()?, z.as_f64()?],
        _ => return None,
    };
    Some(Zone { center: vec3(v.get("center")?)?, half, height: num(v.get("height")?)?, yaw: num(v.get("yaw")?)? })
}

fn barrier(j: &J, w: &str) -> Res<Barrier> {
    Ok(Barrier {
        name: must(j, w, "name", text, "text")?,
        map: must(j, w, "map", text, "text")?,
        walls: must(j, w, "walls", |v: &J| v.as_arr()?.iter().map(wall).collect(), "a list of [a, b] wall ends")?,
        sink: must(j, w, "sink", num, "a number")?,
        radius: must(j, w, "radius", num, "a number")?,
        guard_kind: maybe(j, w, "guard_kind", text, "text")?,
        more_kind: maybe(j, w, "more_kind", text, "text")?,
        loose: must(j, w, "loose", |v: &J| v.as_arr()?.iter().map(vec3).collect(), "a list of points")?,
        scale: must(j, w, "scale", num, "a number")?,
        closed_forest_only: must(j, w, "closed_forest_only", J::as_bool, "true or false")?,
        held: must(j, w, "held", J::as_bool, "true or false")?,
        zone: if j.get("zone").is_some() { maybe(j, w, "zone", zone, "an object with center, half, height and yaw")? } else { None },
        spot: if j.get("spot").is_some() { maybe(j, w, "spot", |v: &J| vec3(v).map(|p: [f64; 3]| [p[0] as f32, p[1] as f32, p[2] as f32]), "three numbers")? } else { None },
    })
}

fn gate(id: &str, j: &J) -> Res<Gate> {
    let w: String = format!("{GATES_FILE} {id}");
    let w: &str = &w;
    let can: bool = must(j, w, "guards_can_be_swapped", J::as_bool, "true or false")?;
    let why: Option<String> = reason(j, w, "guards_can_be_swapped", "guards_cannot_be_swapped_reason", can)?;
    let is: bool = must(j, w, "is_gate", J::as_bool, "true or false")?;
    let not: Option<String> = reason(j, w, "is_gate", "not_a_gate_reason", is)?;
    let barrier: Option<Barrier> = match j.get("barrier") {
        Some(b) => Some(barrier(b, &format!("{w} barrier"))?),
        None => None,
    };
    let source: Source = if j.get("source").is_some() { must(j, w, "source", word(PLACE_SOURCES), "vanilla or extra")? } else { Source::Vanilla };
    if source == Source::Extra && barrier.is_none() {
        return Err(bad(w, "barrier", &format!("is missing: the added gate {id} needs its barrier (name, map, walls, sink, radius, loose, scale, closed_forest_only, held)")));
    }
    Ok(Gate {
        id: id.to_string(),
        barrier,
        source,
        setting: if j.get("setting").is_some() { maybe(j, w, "setting", text, "text")? } else { None },
        map: must(j, w, "map", text, "text")?,
        room: maybe(j, w, "room", J::as_i64, "a whole number")?,
        module: maybe(j, w, "module", text, "text")?,
        timed: must(j, w, "timed", J::as_bool, "true or false")?,
        opens: maybe(j, w, "opens", |v: &J| Some(Opens { locations: texts(v.get("locations")?)?, exits: texts(v.get("exits")?)?, entries: texts(v.get("entries")?)? }), "null (not traced) or an object with locations, exits and entries")?,
        watches: must(j, w, "watches", |v: &J| v.as_arr()?.iter().map(watch).collect(), "a list of watched placements")?,
        requires: maybe(j, w, "requires", text, "text")?,
        is_gate: is,
        not_a_gate_reason: not,
        guards_can_be_swapped: can,
        guards_cannot_be_swapped_reason: why,
    })
}

fn rank(j: &J, w: &str) -> Res<Option<u8>> {
    let Some(v) = j.get("rank") else {
        return Ok(None);
    };
    let want: String = format!("a whole number from {RANK_MIN} to {RANK_MAX}");
    v.as_i64().and_then(|n| u8::try_from(n).ok()).filter(|n| (RANK_MIN..=RANK_MAX).contains(n)).map(Some).ok_or_else(|| bad(w, "rank", &format!("is not {want}")))
}

fn at_least(a: Option<f64>, b: Option<f64>, scale: f64) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a >= b * scale)
}

pub fn offered(s: &Spot) -> Vec<Offer> {
    let near: Option<Offer> = s.nearest_open.filter(|o| o.distance <= REGION + SLACK).map(|o| Offer { anchor: o.anchor, space: o.space });
    s.offers.iter().copied().chain(near).collect()
}

pub fn lands(m: Option<Movement>) -> bool {
    matches!(m, Some(Movement::Flies | Movement::Walks | Movement::Hops | Movement::Hangs | Movement::Swims))
}

pub fn wet(s: &Spot) -> bool {
    s.offers.iter().any(|o| matches!(o.anchor, Anchor::WaterSurface | Anchor::Underwater))
}

pub fn aloft(s: &Spot) -> bool {
    s.floor_drop.is_some_and(|d| d > AIR_DROP) && !wet(s)
}

pub fn why_at(anchors: &[Anchor], needs: Option<&Space>, voids: Option<bool>, water: Option<bool>, moves: Option<Movement>, s: Option<&Spot>, scale: f64) -> Result<(), W> {
    let Some(n) = needs else {
        return Err(W::FitNoSize);
    };
    let Some(s) = s else {
        return Err(W::FitUnmeasured);
    };
    let on: Vec<Offer> = offered(s).into_iter().filter(|o| anchors.contains(&o.anchor)).collect();
    let wide: Vec<&Offer> = on.iter().filter(|o| at_least(o.space.clear_radius, n.clear_radius, scale)).collect();
    if on.is_empty() {
        Err(if anchors == [Anchor::Ceiling] { W::FitRoof } else { W::FitMedium })
    } else if wide.is_empty() {
        Err(W::FitWide)
    } else if !wide.iter().any(|o| at_least(o.space.headroom, n.headroom, scale)) {
        Err(W::FitTall)
    } else if aloft(s) && !lands(moves) {
        Err(W::FitAir)
    } else if voids == Some(true) && s.has_voids == Some(true) {
        Err(W::FitVoid)
    } else if water == Some(true) && s.water_near == Some(true) {
        Err(W::FitWater)
    } else {
        Ok(())
    }
}

pub fn fit_why(k: &Kind, s: Option<&Spot>, scale: f64) -> Result<(), W> {
    why_at(&k.anchors, k.needs.as_ref(), k.enters_voids, k.enters_water, k.movement, s, scale)
}

pub fn fits_at(k: &Kind, s: Option<&Spot>, scale: f64) -> bool {
    fit_why(k, s, scale).is_ok()
}

pub fn fits(k: &Kind, p: &Placement) -> bool {
    fits_at(k, p.spot.as_ref(), 1.0)
}

pub const NEEDS_FIXING: &str = "needs fixing: ";

pub fn data() -> Res<&'static Data> {
    static D: Once<Result<Data, String>> = Once::new();
    match D.get_or_init(|| Data::parse(KINDS, PLACEMENTS, GATES).map_err(|e| e.to_string())) {
        Ok(d) => Ok(d),
        Err(e) => Err(E::Msg(e.clone())),
    }
}

impl Data {
    pub fn parse(kinds: &str, placements: &str, gates: &str) -> Res<Data> {
        let mut d: Data = Data::default();
        let kj: J = parsed(kinds, KINDS_FILE)?;
        for (id, j) in entries(&kj, KINDS_FILE)? {
            d.kinds.insert(id.clone(), kind(id, j)?);
        }
        let pj: J = parsed(placements, PLACEMENTS_FILE)?;
        let list: &[J] = pj.as_arr().ok_or_else(|| E::Msg(format!("enemy data: {PLACEMENTS_FILE}: the top level is not a list")))?;
        for (i, j) in list.iter().enumerate() {
            let p: Placement = placement(i, j)?;
            if !d.kinds.contains_key(&p.kind) {
                return Err(bad(&format!("{PLACEMENTS_FILE} {}", p.id), "kind", &format!("{} is not in {KINDS_FILE}", p.kind)));
            }
            if d.ids.insert(p.id.clone(), d.placements.len()).is_some() {
                return Err(bad(&format!("{PLACEMENTS_FILE} {}", p.id), "id", "occurs twice"));
            }
            if !p.can_be_swapped && p.source == Source::Vanilla {
                let h: u64 = p.hash.ok_or_else(|| bad(&format!("{PLACEMENTS_FILE} {}", p.id), "can_be_swapped", "is false on a placement with no hash"))?;
                d.keeps.entry(h).or_insert(d.placements.len());
            }
            if let Some(h) = p.hash {
                d.hashes.entry(h).or_default().push(d.placements.len());
            }
            d.placements.push(p);
        }
        let gj: J = parsed(gates, GATES_FILE)?;
        for (id, j) in entries(&gj, GATES_FILE)? {
            let g: Gate = gate(id, j)?;
            if let Some(m) = g.watches.iter().find(|m| !d.ids.contains_key(&m.placement)) {
                return Err(bad(&format!("{GATES_FILE} {id}"), "watches", &format!("names {}, not in {PLACEMENTS_FILE}", m.placement)));
            }
            d.gates.insert(id.clone(), g);
        }
        Ok(d)
    }

    pub fn kind(&self, id: &str) -> Option<&Kind> {
        self.kinds.get(id)
    }

    pub fn placement(&self, id: &str) -> Option<&Placement> {
        self.ids.get(id).map(|i| &self.placements[*i])
    }

    pub fn by_hash(&self, h: u64) -> Option<&Placement> {
        self.hashes.get(&h).and_then(|v| v.first()).map(|i| &self.placements[*i])
    }

    pub fn at_hash(&self, h: u64) -> Vec<&Placement> {
        self.hashes.get(&h).map(|v| v.iter().map(|i| &self.placements[*i]).filter(|p| p.scope != Scope::DreamWorld).collect()).unwrap_or_default()
    }

    pub fn keep(&self, h: u64) -> Option<&str> {
        self.keeps.get(&h).and_then(|i| self.placements[*i].cannot_be_swapped_reason.as_deref())
    }

    pub fn kept(&self) -> Vec<&Placement> {
        self.placements.iter().filter(|p| !p.can_be_swapped).collect()
    }

    pub fn gate(&self, id: &str) -> Option<&Gate> {
        self.gates.get(id)
    }

    pub fn is_gate(&self, gate: &str) -> bool {
        self.gate(gate).is_none_or(|g| g.is_gate)
    }

    pub fn guards_can_be_swapped(&self, gate: &str) -> bool {
        self.gate(gate).is_some_and(|g| g.guards_can_be_swapped)
    }

    pub fn fits(&self, kind: &str, placement: &str) -> bool {
        self.kind(kind).zip(self.placement(placement)).is_some_and(|(k, p)| fits(k, p))
    }

    pub fn can_be_placed(&self, kind: &str) -> bool {
        self.kind(kind).is_some_and(|k| k.can_be_placed)
    }

    pub fn links_not_needed(&self, kind: &str) -> bool {
        self.kind(kind).is_some_and(|k| k.links_not_needed.is_some())
    }

    pub fn placeable(&self) -> Vec<&Kind> {
        self.kinds.values().filter(|k| k.can_be_placed).collect()
    }

    pub fn rank(&self, kind: &str) -> Option<u8> {
        self.kinds.get(kind).and_then(|k| k.rank)
    }

    pub fn ground_y(&self, kind: &str, h: u64, y: f64) -> Option<f64> {
        let drop: f64 = self.by_hash(h)?.spot.as_ref()?.floor_drop?;
        self.lifted(kind, drop, y)
    }

    pub fn lifted(&self, kind: &str, drop: f64, y: f64) -> Option<f64> {
        let rise: f64 = self.kind(kind)?.ground_lift?;
        let up: f64 = y - drop + rise;
        (up > y + SLACK).then_some(up)
    }

    pub fn lifted_at(&self, kind: &str, id: &str, y: f64) -> f64 {
        self.placement(id).and_then(|p| p.spot.as_ref()).and_then(|s| s.floor_drop).and_then(|d| self.lifted(kind, d, y)).unwrap_or(y)
    }

    pub fn self_misfits(&self) -> Vec<&Placement> {
        self.placements
            .iter()
            .filter(|p| p.scope == Scope::Enemy)
            .filter(|p| self.kind(&p.kind).is_some_and(|k| !fits_at(k, p.spot.as_ref(), p.scale.unwrap_or(1.0))))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const KIND: &str = r#"{"name": "K", "source": "vanilla", "base": null, "family": "K", "soul": null, "can_kill": null, "dies_by_sword": null, "dies_by_bomb": null, "dies_by_boomerang": null, "dies_by_stick": null, "dies_by_slingshot": null, "dies_by_hammer": null, "dies_by_dins_fire": null, "dies_by_hookshot": null, "dies_by_shield": null, "dies_by_bow": null, "movement": "walks", "anchors": ["floor"], "body": null, "scale": null, "needs": {"clear_radius": 1.0, "headroom": 2.0}, "enters_voids": null, "spawns_alone": true, "companions": [], "max_per_room": null, "drops": null, "outputs": null, "can_be_placed": CAN}"#;

    #[test]
    fn an_added_gate_without_a_barrier_is_refused_by_name() {
        let t: &str = r#"{"source": "extra", "map": "M", "room": null, "module": null, "opens": null, "requires": null, "timed": false, "watches": [], "guards_can_be_swapped": true, "is_gate": true}"#;
        let j: J = parsed(t, "t").unwrap();
        let e: String = gate("extra/gate_99", &j).unwrap_err().to_string();
        assert!(e.contains("extra/gate_99") && e.contains("barrier"), "{e}");
        let v: J = parsed(&t.replace("extra", "vanilla"), "t").unwrap();
        assert!(gate("X/y", &v).unwrap().barrier.is_none());
    }

    fn one_kind(can: &str) -> String {
        format!("{{\"Enemy_K\": {}}}", KIND.replace("CAN", can))
    }

    fn spot_of(anchor: Anchor, c: Option<f64>, h: Option<f64>, near: Option<Open>) -> Spot {
        Spot { offers: vec![Offer { anchor, space: Space { clear_radius: c, headroom: h } }], floor_drop: None, water_depth: None, nearest_open: near, has_voids: None, offers_from: "region".to_string(), water_near: None }
    }

    #[test]
    fn every_data_file_loads_and_ids_are_found() {
        let d: &Data = data().unwrap();
        let ranked: usize = d.kinds.values().filter(|k| k.rank.is_some()).count();
        println!("kinds {} placements {} gates {} ranks {ranked}", d.kinds.len(), d.placements.len(), d.gates.len());
        assert_eq!((d.kinds.len(), d.placements.len(), d.gates.len()), (355, 5171, 123));
        assert_eq!(ranked, 145);
        let split: Vec<&Placement> = d.placements.iter().filter(|p| p.source == Source::Vanilla && p.id.contains('/')).collect();
        for p in &split {
            assert_eq!(d.placement(&p.id).map(|x| &x.id), Some(&p.id));
            assert_eq!(p.hash.map(|h| format!("{h:x}")), p.id.split('/').next().map(|s| s.trim_start_matches('0').to_string()));
        }
        let first: &Placement = &d.placements[0];
        assert_eq!(d.placement(&first.id), Some(first));
        assert_eq!(d.kind("Enemy_Keese").map(|k| k.name.as_str()), Some(d.kinds["Enemy_Keese"].name.as_str()));
        assert!(d.kind("Enemy_Nobody").is_none() && d.placement("nobody").is_none());
        assert!(d.gates.values().all(|g| g.watches.iter().all(|w| d.placement(&w.placement).is_some())));
    }

    #[test]
    fn ten_seeds_place_no_stopped_kind_and_no_ground_kind_on_a_generated_water_row() {
        use crate::enemy_rando::plan as pl;
        use crate::enemy_rando::swap_mix::Mix;
        let d: &Data = data().unwrap();
        let stopped: [&str; 4] = ["Enemy_Moblin_Club", "Enemy_Bubble_Blue", "Enemy_Bubble_Green_Big", "Enemy_Leever_Fixed"];
        let mut stopped_rows: usize = 0;
        let mut water_seen: usize = 0;
        let mut water_swapped: usize = 0;
        let mut ground_on_water: usize = 0;
        for i in 0..10 {
            for mix in [Mix::PureRandom, Mix::Shuffle, Mix::Easier, Mix::Harder, Mix::Nightmare] {
                let seed: String = format!("erA{i}");
                let picks: Vec<pl::Pick> = pl::plan(&seed, mix, d, &[]).unwrap();
                stopped_rows += picks.iter().filter(|p| stopped.contains(&p.to.as_str()) && p.to != p.from).count();
                let adds: Vec<pl::Add> = pl::extras(&seed, mix, 900, d, &picks, &[]).unwrap();
                for a in &adds {
                    if stopped.contains(&a.kind.as_str()) {
                        stopped_rows += 1;
                    }
                    let p: &Placement = d.placement(&a.id).unwrap();
                    let water: bool = p.origin == Origin::Generated
                        && p.spot.as_ref().is_some_and(|s| {
                            s.offers.iter().any(|o| matches!(o.anchor, Anchor::WaterSurface | Anchor::Underwater))
                                && !s.offers.iter().any(|o| matches!(o.anchor, Anchor::Floor | Anchor::Wall | Anchor::Sand))
                        });
                    if water {
                        water_seen += 1;
                        if a.kind != p.kind {
                            water_swapped += 1;
                        }
                        let k: &Kind = d.kind(&a.kind).unwrap();
                        if !k.anchors.iter().any(|x| matches!(x, Anchor::Air | Anchor::Ceiling | Anchor::WaterSurface | Anchor::Underwater)) {
                            ground_on_water += 1;
                        }
                    }
                }
            }
        }
        println!("stopped kinds placed {stopped_rows}, generated water rows seen {water_seen}, swapped {water_swapped}, ground kinds on water {ground_on_water}");
        assert!(water_seen > 0);
        assert_eq!((stopped_rows, ground_on_water), (0, 0));
    }

    #[test]
    fn the_fit_rule_gives_the_checkers_self_fit_count() {
        let d: &Data = data().unwrap();
        let scoped: usize = d.placements.iter().filter(|p| p.scope == Scope::Enemy).count();
        let misfits: Vec<&Placement> = d.self_misfits();
        for p in &misfits {
            println!("MISFIT {} {} ({} room {:?})", p.id, p.kind, p.map, p.room);
        }
        let open: Vec<&Placement> = d.placements.iter().filter(|p| p.scope == Scope::Enemy && p.can_be_swapped).collect();
        for k in d.placeable() {
            println!("FITS {} at {} of {} swappable spots", k.id, open.iter().filter(|p| fits(k, p)).count(), open.len());
        }
        let water: [&str; 5] = ["KokiriForest", "WaterTemple", "ZoraDomain", "ZoraFountain", "ZoraRiver"];
        let by_water: usize = misfits.iter().filter(|p| p.origin == Origin::Generated && water.contains(&p.map.as_str())).count();
        assert_eq!((scoped, misfits.len(), misfits.len() - by_water), (5171, 7, 7));
        let fit: &Placement = d.placements.iter().find(|p| p.scope == Scope::Enemy && !misfits.contains(p)).unwrap();
        assert!(d.fits(&fit.kind, &fit.id));
        assert!(!d.fits(&misfits[0].kind, &misfits[0].id));
        assert!(!d.fits("Enemy_Nobody", &fit.id) && !d.fits(&fit.kind, "nobody"));
    }

    #[test]
    fn a_spot_fits_at_the_needs_and_not_below_and_never_on_an_unknown() {
        let d: Data = Data::parse(&one_kind("true"), "[]", "{}").unwrap();
        let k: &Kind = d.kind("Enemy_K").unwrap();
        assert!(fits_at(k, Some(&spot_of(Anchor::Floor, Some(1.0), Some(2.0), None)), 1.0));
        assert!(!fits_at(k, Some(&spot_of(Anchor::Floor, Some(0.99), Some(2.0), None)), 1.0));
        assert!(!fits_at(k, Some(&spot_of(Anchor::Floor, Some(1.0), Some(2.0), None)), 1.5));
        assert!(!fits_at(k, Some(&spot_of(Anchor::Floor, None, Some(9.0), None)), 1.0));
        assert!(!fits_at(k, Some(&spot_of(Anchor::Air, Some(9.0), Some(9.0), None)), 1.0));
        assert!(!fits_at(k, None, 1.0));
        let near: Open = Open { pos: [0.0; 3], anchor: Anchor::Floor, distance: 2.0, space: Space { clear_radius: Some(3.0), headroom: Some(3.0) } };
        assert!(fits_at(k, Some(&spot_of(Anchor::Air, Some(9.0), Some(9.0), Some(near))), 1.0));
        let far: Open = Open { distance: REGION + 0.5, ..near };
        assert!(!fits_at(k, Some(&spot_of(Anchor::Air, Some(9.0), Some(9.0), Some(far))), 1.0), "a floor more than 3 m away is not the spot's");
        let blind: Kind = Kind { needs: None, ..k.clone() };
        assert!(!fits_at(&blind, Some(&spot_of(Anchor::Floor, Some(9.0), Some(9.0), None)), 1.0));
    }

    #[test]
    fn a_kind_needing_less_room_than_its_measured_body_is_refused() {
        let with = |body: &str| -> Res<Data> { Data::parse(&one_kind("true").replace(r#""body": null"#, &format!(r#""body": {body}"#)), "[]", "{}") };
        assert!(with(r#"{"radius": 1.0, "height": 2.0}"#).is_ok());
        assert!(with(r#"{"radius": 1.0, "height": 1.5, "rise": 0.5}"#).is_ok());
        let e: String = with(r#"{"radius": 1.2, "height": 2.0}"#).unwrap_err().to_string();
        assert!(e.contains(KINDS_FILE) && e.contains("Enemy_K") && e.contains("field needs has a clear_radius below the body's radius 1.2"), "{e}");
        let e: String = with(r#"{"radius": 1.0, "height": 1.5, "rise": 0.6}"#).unwrap_err().to_string();
        assert!(e.contains("field needs has a headroom below the body's height and rise 2.100"), "{e}");
        let d: &Data = data().unwrap();
        let measured: Vec<&Kind> = d.kinds.values().filter(|k| k.body.is_some() && k.needs.is_some()).collect();
        println!("{} kinds with a measured body and needs, none below the body", measured.len());
        assert!(measured.len() > 100);
        let k: &Kind = d.kind("Enemy_C_KnuckleSilver").unwrap();
        assert_eq!(k.needs, Some(Space { clear_radius: Some(1.0), headroom: Some(2.763) }));
        let s: &Kind = d.kind("Enemy_Stalfos").unwrap();
        assert_eq!((s.body.map(|b| b.rise), s.needs.and_then(|n| n.headroom)), (Some(2.0), Some(4.13)));
    }

    #[test]
    fn a_peahat_needs_three_times_its_height_and_an_octorok_stands_only_on_water() {
        let d: &Data = data().unwrap();
        let peahats: Vec<&Kind> = d.kinds.values().filter(|k| k.family == "Peahat" && k.body.is_some()).collect();
        assert!(peahats.len() >= 3);
        for k in &peahats {
            let b: Body = k.body.unwrap();
            assert!((b.rise - 2.0 * b.height).abs() < SLACK && k.needs.and_then(|n| n.headroom).is_some_and(|h| h + SLACK >= 3.0 * b.height), "{}", k.id);
        }
        assert_eq!(d.kind("Enemy_Octorok").unwrap().anchors, [Anchor::WaterSurface]);
    }

    #[test]
    fn whether_a_kind_enters_voids_is_known_only_where_seen_and_says_where() {
        let d: &Data = data().unwrap();
        let known: Vec<(&str, Option<bool>)> = d.kinds.values().filter(|k| k.enters_voids.is_some()).map(|k| (k.id.as_str(), k.enters_voids)).collect();
        assert_eq!(known, [("Enemy_C_DarkLink", Some(true)), ("Enemy_C_TektiteRed", Some(true)), ("Enemy_MiddleBoss_DarkLink", Some(true)), ("Enemy_Stalfos", Some(false)), ("Enemy_Tektite_Red", Some(true))]);
        for k in d.kinds.values() {
            assert_eq!(k.enters_voids.is_some(), k.enters_voids_note.as_deref().is_some_and(|n| n.contains("seen")), "{}", k.id);
            if let Some(b) = k.base.as_deref().and_then(|b| d.kind(b)).filter(|b| b.enters_voids.is_some()) {
                assert_eq!(k.enters_voids, b.enters_voids, "{} takes {}'s", k.id, b.id);
            }
        }
        let with = |v: &str| -> Res<Data> { Data::parse(&one_kind("true").replace(r#""enters_voids": null"#, v), "[]", "{}") };
        assert_eq!(with(r#""enters_voids": true, "enters_voids_note": "seen""#).unwrap().kind("Enemy_K").unwrap().enters_voids, Some(true));
        let e: String = with(r#""enters_voids": false"#).unwrap_err().to_string();
        assert!(e.contains(KINDS_FILE) && e.contains("field enters_voids_note is missing, and enters_voids is not null"), "{e}");
        let e: String = with(r#""enters_voids": "yes""#).unwrap_err().to_string();
        assert!(e.contains("field enters_voids is not true, false or null"), "{e}");
        let e: String = with("\"x\": null").unwrap_err().to_string();
        assert!(e.contains("field enters_voids is missing"), "{e}");
    }

    #[test]
    fn a_kind_entering_water_is_refused_near_water_and_one_entering_voids_is_not() {
        let mut s: Spot = spot_of(Anchor::Floor, Some(2.0), Some(3.0), None);
        s.water_near = Some(true);
        let with = |v: &str| -> Kind { Data::parse(&one_kind("true").replace(r#""enters_voids": null"#, v), "[]", "{}").unwrap().kind("Enemy_K").unwrap().clone() };
        let wet: Kind = with(r#""enters_voids": null, "enters_water": true, "enters_water_note": "seen stuck""#);
        let dry: Kind = with(r#""enters_voids": true, "enters_voids_note": "seen""#);
        let plain: Kind = with(r#""enters_voids": null"#);
        assert_eq!(fit_why(&wet, Some(&s), 1.0), Err(W::FitWater));
        assert_eq!(fit_why(&dry, Some(&s), 1.0), Ok(()));
        assert_eq!(fit_why(&plain, Some(&s), 1.0), Ok(()));
        s.water_near = Some(false);
        assert_eq!(fit_why(&wet, Some(&s), 1.0), Ok(()));
        s.has_voids = Some(true);
        assert_eq!(fit_why(&dry, Some(&s), 1.0), Err(W::FitVoid));
        assert_eq!(fit_why(&wet, Some(&s), 1.0), Ok(()));
        let e: String = Data::parse(&one_kind("true").replace(r#""enters_voids": null"#, r#""enters_voids": null, "enters_water": true"#), "[]", "{}").unwrap_err().to_string();
        assert!(e.contains("field enters_water_note is missing, and enters_water is not null"), "{e}");
    }

    #[test]
    fn links_not_needed_is_optional_text_saying_why_and_an_empty_or_null_one_is_refused() {
        let with = |v: &str| -> Res<Data> { Data::parse(&one_kind("true").replace(r#""enters_voids": null"#, &format!(r#""enters_voids": null, {v}"#)), "[]", "{}") };
        assert!(!Data::parse(&one_kind("true"), "[]", "{}").unwrap().links_not_needed("Enemy_K"));
        assert!(with(r#""links_not_needed": "only its own room reads them""#).unwrap().links_not_needed("Enemy_K"));
        for bad in [r#""links_not_needed": """#, r#""links_not_needed": null"#, r#""links_not_needed": true"#] {
            let e: String = with(bad).unwrap_err().to_string();
            assert!(e.contains(KINDS_FILE) && e.contains("field links_not_needed"), "{bad}: {e}");
        }
    }

    #[test]
    fn only_the_kinds_seen_standing_are_placeable_and_every_other_kind_says_why() {
        let d: &Data = data().unwrap();
        let names: Vec<&str> = d.placeable().iter().map(|k| k.id.as_str()).collect();
        println!("PLACEABLE {} of {} kinds", names.len(), d.kinds.len());
        assert!(!names.is_empty() && !d.can_be_placed("Enemy_Nobody"));
        for k in d.kinds.values() {
            assert_eq!(k.can_be_placed, k.cannot_be_placed_reason.is_none(), "{}", k.id);
            let held: bool = ["IronKnuckle", "Scrub", "Skulltula_Gold", "Enemy_DungeonBoss"].iter().any(|x| k.id.contains(x)) && crate::custom_enemies::knuckles::base_of(&k.id).is_none() && k.id != crate::custom_enemies::mad_scrub::KIND;
            assert!(!(held && k.can_be_placed), "{}", k.id);
            if k.can_be_placed {
                assert!(!k.anchors.is_empty() && k.needs.is_some(), "{}", k.id);
            }
        }
        for m in ["Enemy_C_DarkLink", "Enemy_Octorok", "Enemy_ReDead", "Enemy_C_TektiteRed"] {
            assert!(d.can_be_placed(m), "{m}");
        }
        assert!(!d.can_be_placed("Enemy_MiddleBoss_DarkLink") && !d.placeable().iter().any(|k| k.id == "Enemy_MiddleBoss_DarkLink"));
        for m in ["Enemy_MiddleBoss_BigOcto", "Enemy_MiddleBoss_Poe_Meg", "Enemy_MiddleBoss_FlareDancer", "Enemy_MiddleBoss_Lizalfos", "Enemy_DeadHand_Hand", "Enemy_Bubble_Blue"] {
            let w: Option<&str> = d.kind(m).and_then(|k| k.cannot_be_placed_reason.as_deref());
            assert!(!d.can_be_placed(m) && w.is_some_and(|r| r.starts_with(NEEDS_FIXING)), "{m}: {w:?}");
        }
        assert!(!d.can_be_placed("Enemy_MiddleBoss_IronKnuckle_Nabooru"));
    }

    #[test]
    fn the_wallmaster_is_held_out_until_its_spawn_is_understood() {
        let d: &Data = data().unwrap();
        let w: &Kind = d.kind("Enemy_Wallmaster").unwrap();
        assert!(!w.can_be_placed && !d.placeable().iter().any(|k| k.id == "Enemy_Wallmaster"));
        assert!(d.kind("Enemy_C_Wallmaster").is_some());
    }

    fn logic_keys(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
        let mut es: Vec<std::path::PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
        es.sort();
        for p in es {
            if p.is_dir() {
                logic_keys(&p, out);
                continue;
            }
            let t: String = std::fs::read_to_string(&p).unwrap();
            let f: String = p.file_name().unwrap().to_string_lossy().to_string();
            let mut block: bool = false;
            for l in t.lines() {
                let s: &str = l.trim();
                if s.starts_with("\"locations\"") || s.starts_with("\"events\"") {
                    block = true;
                    continue;
                }
                if s.starts_with('}') {
                    block = false;
                    continue;
                }
                if block && s.starts_with('"') {
                    out.push((s[1..].split('"').next().unwrap_or("").to_string(), f.clone()));
                }
            }
        }
    }

    #[test]
    fn the_logic_names_only_known_enemy_sources() {
        let d: &Data = data().unwrap();
        let dir: std::path::PathBuf = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/logic/World");
        let mut keys: Vec<(String, String)> = Vec::new();
        logic_keys(&dir, &mut keys);
        assert!(keys.len() > 1000, "{}", keys.len());
        let bases: Vec<String> = d.kinds.values().map(|k| k.name.split(" (").next().unwrap_or("").to_string()).filter(|n| !n.is_empty()).collect();
        let mut found: Vec<(String, String, String)> = Vec::new();
        for (k, f) in &keys {
            let mut best: Option<&String> = None;
            for b in &bases {
                if k.starts_with(&format!("{b} ")) && best.is_none_or(|x| x.len() < b.len()) {
                    best = Some(b);
                }
            }
            if let Some(b) = best {
                found.push((k.clone(), f.clone(), b.clone()));
            }
        }
        found.sort();
        found.dedup();
        let names: Vec<String> = found.iter().map(|x| format!("{}|{}", x.0, x.1)).collect();
        assert_eq!(names, vec!["Big Poe Kill|Hyrule Field.json", "Deku Baba Nuts|Deku Tree.json", "Deku Baba Nuts|Forest Temple.json", "Deku Baba Nuts|Kokiri Forest.json", "Deku Baba Sticks|Deku Tree.json", "Deku Baba Sticks|Forest Temple.json", "Deku Baba Sticks|Kokiri Forest.json", "Ganon Trial Clear|Ganons Castle.json", "Ganondorf Hint|Bosses.json"]);
        for base in found.iter().map(|x| x.2.clone()).collect::<std::collections::BTreeSet<String>>() {
            let files: std::collections::BTreeSet<&String> = found.iter().filter(|x| x.2 == base).map(|x| &x.1).collect();
            let ids: Vec<&String> = d.kinds.iter().filter(|(_, k)| k.name.split(" (").next() == Some(base.as_str())).map(|(i, _)| i).collect();
            if ids.iter().all(|id| !d.placements.iter().any(|p| p.kind == **id)) {
                continue;
            }
            let held: std::collections::BTreeSet<&String> = d.placements.iter().filter(|p| ids.contains(&&p.kind) && !p.can_be_swapped && p.cannot_be_swapped_reason.as_deref().is_some_and(|r| !r.is_empty())).map(|p| &p.map).collect();
            assert!(held.len() >= files.len(), "{base}: {} logic files name it, {} maps hold a placement of it out of the swap: {held:?}", files.len(), held.len());
        }
    }

    #[test]
    fn ranks_join_by_kind_id_and_a_kind_without_one_has_none() {
        let d: &Data = data().unwrap();
        assert_eq!(d.rank("Enemy_Amos"), Some(4));
        let bare: &Kind = d.kinds.values().find(|k| k.rank.is_none()).unwrap();
        assert_eq!(d.rank(&bare.id), None);
        assert_eq!(d.rank("Enemy_Nobody"), None);
        assert!(d.kinds.values().filter_map(|k| k.rank).all(|r| (RANK_MIN..=RANK_MAX).contains(&r)));
    }

    #[test]
    fn a_bad_file_is_an_error_naming_the_file_and_the_field() {
        let no_can: String = format!("{{\"Enemy_K\": {}}}", KIND.replace(", \"can_be_placed\": CAN", ""));
        let e: String = Data::parse(&no_can, "[]", "{}").unwrap_err().to_string();
        assert!(e.contains(KINDS_FILE) && e.contains("Enemy_K") && e.contains("field can_be_placed is missing"), "{e}");
        let e: String = Data::parse(&one_kind("false"), "[]", "{}").unwrap_err().to_string();
        assert!(e.contains("field cannot_be_placed_reason is missing, and can_be_placed is false"), "{e}");
        let e: String = Data::parse(&one_kind("\"yes\""), "[]", "{}").unwrap_err().to_string();
        assert!(e.contains("field can_be_placed is not"), "{e}");
        let ok: String = one_kind("true");
        let ranked: String = one_kind("true").replace(r#""name": "K", "#, r#""name": "K", "rank": RANK, "#);
        assert_eq!(Data::parse(&ranked.replace("RANK", "10"), "[]", "{}").unwrap().rank("Enemy_K"), Some(10));
        assert_eq!(Data::parse(&ok, "[]", "{}").unwrap().rank("Enemy_K"), None);
        for r in ["11", "0", "2.5", "\"4\"", "null"] {
            let e: String = Data::parse(&ranked.replace("RANK", r), "[]", "{}").unwrap_err().to_string();
            assert!(e.contains(KINDS_FILE) && e.contains("Enemy_K") && e.contains("field rank is not a whole number from 1 to 10"), "{r}: {e}");
        }
        let e: String = Data::parse(&ok, r#"[{"id": "a", "can_be_swapped": true}]"#, "{}").unwrap_err().to_string();
        assert!(e.contains(PLACEMENTS_FILE) && e.contains(" a: field hash is missing"), "{e}");
        let e: String = Data::parse(&ok, "[", "{}").unwrap_err().to_string();
        assert!(e.contains(PLACEMENTS_FILE), "{e}");
        let e: String = Data::parse(&ok, "[]", r#"{"M/1": {"map": "M", "is_gate": true, "not_a_gate_reason": null, "guards_can_be_swapped": true}}"#).unwrap_err().to_string();
        assert!(e.contains(GATES_FILE) && e.contains("field room is missing"), "{e}");
    }

    const GATE: &str = r#"{"M/1": {"map": "M", "room": null, "module": null, "timed": false, "opens": OPENS, "watches": [], "requires": null, "is_gate": true, "not_a_gate_reason": null, "guards_can_be_swapped": true, "guards_cannot_be_swapped_reason": null}}"#;

    #[test]
    fn a_gate_opens_null_when_not_traced_and_an_empty_object_when_it_guards_nothing() {
        let ok: String = one_kind("true");
        let with = |o: &str| -> Res<Data> { Data::parse(&ok, "[]", &GATE.replace("OPENS", o)) };
        assert_eq!(with("null").unwrap().gate("M/1").unwrap().opens, None);
        let none: Opens = Opens { locations: Vec::new(), exits: Vec::new(), entries: Vec::new() };
        assert_eq!(with(r#"{"locations": [], "exits": [], "entries": []}"#).unwrap().gate("M/1").unwrap().opens, Some(none));
        for bad in [r#""unknown""#, r#"{"locations": []}"#] {
            let e: String = with(bad).unwrap_err().to_string();
            assert!(e.contains(GATES_FILE) && e.contains("field opens is not null (not traced)"), "{bad}: {e}");
        }
        let e: String = Data::parse(&ok, "[]", &GATE.replace("\"opens\": OPENS, ", "")).unwrap_err().to_string();
        assert!(e.contains("field opens is missing"), "{e}");
        let schema: J = parsed(include_str!("../../../../data/schemas/gates.schema.json"), "schema").unwrap();
        let o: &J = schema.get("$defs").and_then(|x| x.get("gate")).and_then(|x| x.get("properties")).and_then(|x| x.get("opens")).unwrap();
        assert_eq!(texts(o.get("type").unwrap()).unwrap(), ["object", "null"]);
        assert_eq!(texts(o.get("required").unwrap()).unwrap(), ["locations", "exits", "entries"]);
        let d: &Data = data().unwrap();
        let untraced: usize = d.gates.values().filter(|g| g.opens.is_none()).count();
        let nothing: usize = d.gates.values().filter(|g| g.opens.as_ref().is_some_and(|o| o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty())).count();
        println!("GATES {} in the data: {untraced} not traced, {nothing} traced as guarding nothing", d.gates.len());
    }

    const PLACE: &str = r#"[{"id": "1", "hash": "1", "source": "vanilla", "origin": "vanilla", "setting": null, "shuffle": true, "map": "M", "room": null, "age": "both", "kind": "Enemy_K", "scale": null, "scope": "enemy", "pos": [0, 0, 0], "rot_y": 0, "spot": null, "drop": {"location": null}KEEP}]"#;
    #[test]
    fn the_origin_and_the_gate_of_every_placement_agree_with_its_source_and_setting() {
        let d: &Data = data().unwrap();
        for p in &d.placements {
            assert_eq!(p.origin == Origin::Vanilla, p.source == Source::Vanilla, "{}", p.id);
            assert_eq!(p.gate.is_some(), p.setting.as_deref() == Some(crate::difficulty::GATES), "{}", p.id);
            if let Some(g) = &p.gate {
                assert!(d.gates.contains_key(g), "{} names the unknown gate {g}", p.id);
                assert_eq!(p.origin, Origin::Hand, "{}", p.id);
                assert!(p.id.starts_with(&format!("extra/gate/{}/", &g["extra/gate_".len()..])), "{}", p.id);
            }
        }
        assert_eq!(d.placements.iter().filter(|p| p.gate.is_some()).count(), 34);
        assert_eq!(crate::enemy_rando::plan::standing(d).filter(|p| p.gate.is_some()).count(), 34);
    }

    fn kept_by(keep: &str) -> Res<Data> {
        Data::parse(&one_kind("true"), &PLACE.replace("KEEP", keep), "{}")
    }

    #[test]
    fn the_embedded_placements_are_the_repo_file_with_the_whitespace_taken_out() {
        let file: &str = include_str!("../../../../data/enemy_placements.json");
        let a: J = parsed(file, PLACEMENTS_FILE).unwrap();
        let b: J = parsed(PLACEMENTS, PLACEMENTS_FILE).unwrap();
        assert!(a == b);
        println!("EMBED placements: file {} bytes, embedded {} bytes", file.len(), PLACEMENTS.len());
        let bare: usize = file.bytes().filter(|b| *b != b'\r').count();
        assert!(PLACEMENTS.len() <= bare);
        assert!(!PLACEMENTS.contains('\n'));
    }

    #[test]
    fn a_placement_that_cannot_be_swapped_needs_a_reason_and_is_found_by_its_hash() {
        let d: Data = kept_by(r#", "can_be_swapped": false, "cannot_be_swapped_reason": "W""#).unwrap();
        assert_eq!(d.keep(1), Some("W"));
        assert!(d.keep(2).is_none() && kept_by(r#", "can_be_swapped": true"#).unwrap().keep(1).is_none());
        for bad in [r#", "can_be_swapped": false"#, r#", "can_be_swapped": false, "cannot_be_swapped_reason": " ""#, r#", "can_be_swapped": "no""#, ""] {
            let e: String = kept_by(bad).unwrap_err().to_string();
            assert!(e.contains(PLACEMENTS_FILE) && e.contains("field can_be_swapped") || e.contains("field cannot_be_swapped_reason"), "{bad}: {e}");
        }
        let schema: J = parsed(include_str!("../../../../data/schemas/enemy_placements.schema.json"), "schema").unwrap();
        let p: &J = schema.get("$defs").and_then(|x| x.get("placement")).unwrap();
        assert!(p.get("properties").and_then(|x| x.get("keep")).is_none());
        assert!(texts(p.get("required").unwrap()).unwrap().iter().any(|f| f == "can_be_swapped"));
    }

    #[test]
    fn the_placements_that_cannot_be_swapped_load_with_their_reasons() {
        let d: &Data = data().unwrap();
        let kept: Vec<&Placement> = d.kept();
        let mut by: Tree<&str, usize> = Tree::new();
        for p in &kept {
            if let Some(h) = p.hash {
                assert!(d.keep(h).is_some(), "{}", p.id);
            } else {
                assert_eq!(p.source, Source::Extra, "{}", p.id);
            }
            *by.entry(p.cannot_be_swapped_reason.as_deref().unwrap()).or_insert(0) += 1;
        }
        let ordinary: usize = d.placements.iter().filter(|p| p.scope == Scope::Enemy && p.can_be_swapped).count();
        println!("CANNOT BE SWAPPED {} placements: {by:?}, {ordinary} ordinary ones can be", kept.len());
        assert!(d.placements.iter().all(|p| p.can_be_swapped == p.cannot_be_swapped_reason.is_none()));
    }

    #[test]
    fn every_placeable_kind_gives_the_two_reads_a_safe_kill_room_node_takes() {
        let d: &Data = data().unwrap();
        let bag: Vec<&Kind> = d.placeable();
        for k in &bag {
            let o: &[String] = k.outputs.as_deref().unwrap_or(&[]);
            for r in ["Dead", "Logic_Alive"] {
                assert!(o.iter().any(|x| x == r), "{} lacks {r}: {o:?}", k.id);
            }
        }
        println!("{} placeable kinds give Dead and Logic_Alive", bag.len());
        assert!(!bag.is_empty());
    }

    #[test]
    fn every_kind_carries_the_ten_dies_by_fields_as_true_false_or_null() {
        const WAYS: [&str; 10] = ["sword", "bomb", "boomerang", "stick", "slingshot", "hammer", "dins_fire", "hookshot", "shield", "bow"];
        let raw: J = parsed(KINDS, KINDS_FILE).unwrap();
        let all: &[(String, J)] = entries(&raw, KINDS_FILE).unwrap();
        assert_eq!(all.len(), 355);
        for (id, k) in all {
            for w in WAYS {
                let v: &J = k.get(&format!("dies_by_{w}")).unwrap_or_else(|| panic!("{id} lacks dies_by_{w}"));
                assert!(matches!(v, J::Null) || v.as_bool().is_some(), "{id} dies_by_{w} is not true, false or null");
            }
            let extra: usize = k.as_obj().unwrap().iter().filter(|(n, _)| n.starts_with("dies_by_") && n.as_str() != "dies_by_combo").count();
            assert_eq!(extra, WAYS.len(), "{id} has a dies_by field outside the ten");
        }
        let d: &Data = data().unwrap();
        let keese: Dies = d.kinds["Enemy_Keese"].dies_by;
        assert_eq!((keese.bomb, keese.sword), (Some(false), Some(true)));
        let known: usize = d.kinds.values().filter(|k| k.dies_by.sword.is_some()).count();
        println!("{known} kinds know whether a sword kills them");
        assert!(known > 0);
        assert_eq!(d.kinds["Enemy_MiddleBoss_Poe_Meg"].dies_by_combo, vec![["slingshot", "sword"], ["boomerang", "sword"]]);
        assert!(d.kinds["Enemy_Wolfos"].dies_by_combo.is_empty());
        assert!(combos(&js::parse("[[\"sword\", \"nuts\"]]").unwrap()).is_none() && combos(&js::parse("[[\"sword\", \"sword\"]]").unwrap()).is_none());
    }

    fn is_type(v: &J, t: &str) -> bool {
        match (t, v) {
            ("object", J::Obj(_)) | ("array", J::Arr(_)) | ("string", J::Str(_)) | ("boolean", J::Bool(_)) | ("null", J::Null) => true,
            ("number", J::Int(_) | J::Num(_)) => true,
            ("integer", J::Int(_)) => true,
            _ => false,
        }
    }

    fn val_num(v: &J) -> Option<f64> {
        match v {
            J::Int(n) => Some(*n as f64),
            J::Num(n) => Some(*n),
            _ => None,
        }
    }

    fn validate_schema(v: &J, s: &J, root: &J, at: &str, out: &mut Vec<String>) {
        if let Some(r) = s.get("$ref").and_then(J::as_str) {
            let mut t: &J = root;
            for part in r.trim_start_matches("#/").split('/') {
                t = t.get(part).unwrap_or_else(|| panic!("bad $ref {r}"));
            }
            validate_schema(v, t, root, at, out);
        }
        if let Some(ts) = s.get("type") {
            let ok: bool = match ts {
                J::Str(t) => is_type(v, t),
                J::Arr(xs) => xs.iter().filter_map(J::as_str).any(|t| is_type(v, t)),
                _ => false,
            };
            if !ok {
                out.push(format!("{at}: wrong type"));
                return;
            }
        }
        if let Some(J::Arr(es)) = s.get("enum")
            && !es.contains(v)
        {
            out.push(format!("{at}: not in enum"));
        }
        if let Some(c) = s.get("const")
            && v != c
        {
            out.push(format!("{at}: does not match const"));
        }
        if let J::Str(st) = v
            && let Some(n) = s.get("minLength").and_then(J::as_i64)
            && (st.chars().count() as i64) < n
        {
            out.push(format!("{at}: shorter than minLength {n}"));
        }
        if let Some(n) = val_num(v) {
            if let Some(m) = s.get("minimum").and_then(val_num)
                && n < m
            {
                out.push(format!("{at}: {n} < minimum {m}"));
            }
            if let Some(m) = s.get("maximum").and_then(val_num)
                && n > m
            {
                out.push(format!("{at}: {n} > maximum {m}"));
            }
            if let Some(m) = s.get("exclusiveMinimum").and_then(val_num)
                && n <= m
            {
                out.push(format!("{at}: {n} <= exclusiveMinimum {m}"));
            }
        }
        if let J::Arr(xs) = v {
            if let Some(m) = s.get("minItems").and_then(J::as_i64)
                && (xs.len() as i64) < m
            {
                out.push(format!("{at}: len {} < minItems {m}", xs.len()));
            }
            if let Some(m) = s.get("maxItems").and_then(J::as_i64)
                && (xs.len() as i64) > m
            {
                out.push(format!("{at}: len {} > maxItems {m}", xs.len()));
            }
            if s.get("uniqueItems").and_then(J::as_bool) == Some(true) {
                for i in 0..xs.len() {
                    if xs[i + 1..].contains(&xs[i]) {
                        out.push(format!("{at}: duplicate item at {i}"));
                    }
                }
            }
            if let Some(it) = s.get("items") {
                for (i, x) in xs.iter().enumerate() {
                    validate_schema(x, it, root, &format!("{at}/{i}"), out);
                }
            }
        }
        if let J::Obj(fs) = v {
            if let Some(J::Arr(req)) = s.get("required") {
                for r in req.iter().filter_map(J::as_str) {
                    if v.get(r).is_none() {
                        out.push(format!("{at}: missing required field {r}"));
                    }
                }
            }
            let props: Option<&J> = s.get("properties");
            let extra: Option<&J> = s.get("additionalProperties");
            for (k, x) in fs {
                if let Some(p) = props.and_then(|ps| ps.get(k)) {
                    validate_schema(x, p, root, &format!("{at}/{k}"), out);
                } else if matches!(extra, Some(J::Bool(false))) {
                    out.push(format!("{at}: unexpected field {k}"));
                } else if let Some(es) = extra.filter(|e| matches!(e, J::Obj(_))) {
                    validate_schema(x, es, root, &format!("{at}/{k}"), out);
                }
            }
        }
        if let Some(J::Arr(subs)) = s.get("allOf") {
            for sub in subs {
                validate_schema(v, sub, root, at, out);
            }
        }
        if let Some(cond) = s.get("if") {
            let mut probe: Vec<String> = Vec::new();
            validate_schema(v, cond, root, at, &mut probe);
            if probe.is_empty()
                && let Some(then) = s.get("then")
            {
                validate_schema(v, then, root, at, out);
            }
        }
    }

    #[test]
    fn all_data_files_with_schemas_match_their_json_schemas() {
        let root: std::path::PathBuf = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let dir: std::path::PathBuf = root.join("schemas");
        let mut schemas: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with(".schema.json")))
            .collect();
        schemas.sort();
        assert!(!schemas.is_empty(), "no schema files in {}", dir.display());
        let mut checked: usize = 0;
        for sp in schemas {
            let fname: &str = sp.file_name().unwrap().to_str().unwrap();
            let stem: &str = fname.strip_suffix(".schema.json").unwrap();
            let schema_raw: String = std::fs::read_to_string(&sp).unwrap();
            let schema: J = parsed(&schema_raw, fname).unwrap();
            let dp: std::path::PathBuf = root.join(format!("{stem}.json"));
            let sub: std::path::PathBuf = root.join(stem);
            let mut targets: Vec<std::path::PathBuf> = Vec::new();
            if dp.exists() {
                targets.push(dp);
            } else if sub.is_dir() {
                let mut xs: Vec<std::path::PathBuf> = std::fs::read_dir(&sub)
                    .unwrap()
                    .map(|e| e.unwrap().path())
                    .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("json"))
                    .collect();
                xs.sort();
                targets.extend(xs);
            }
            for tp in targets {
                let label: String = tp.strip_prefix(&root).unwrap_or(&tp).to_string_lossy().to_string();
                let raw: String = std::fs::read_to_string(&tp).unwrap();
                let doc: J = parsed(&raw, &label).unwrap();
                let mut errs: Vec<String> = Vec::new();
                validate_schema(&doc, &schema, &schema, &label, &mut errs);
                assert!(errs.is_empty(), "{label}: {} schema errors, first 20: {:#?}", errs.len(), &errs[..errs.len().min(20)]);
                checked += 1;
            }
        }
        assert!(checked >= 17, "expected at least 17 schema-checked data files, got {checked}");
    }
}
