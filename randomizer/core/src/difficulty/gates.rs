use std::collections::HashMap as Map;
use std::sync::OnceLock as Once;

use crate::ainb::build::{Spec, QUERY};
use crate::ainb::{audit, Ainb};
use crate::byml::{Byml, Node};
use crate::custom_enemies::pack::{rows, tags};
use crate::enemy_rando::data as ed;
use crate::enemy_rando::write::Put as Pt;
use crate::enemy_souls::souls::FLAG_PREFIX as FP;
use crate::difficulty::encounters::{dead_hand_nodes, knight_node, HAND, KNIGHT};
use crate::difficulty::wake;
use crate::difficulty::ambush::{actor, euler, floats, fresh, link, list, text, vec3};
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::gerudo_card::{bool_node, multi_node};
use crate::murmur::murmur3_32;
use crate::pickup_pack::rows::{ACTOR_INFO, GAME_ACTOR_INFO};
use crate::pickup_pack::tag::{Table, TAG};
use crate::placement::hash_of;
use crate::qol::Have;
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::{Out, BANC_DICT};
use crate::zs;

pub const PREFIX: &str = "Gimmick_EnemyGate_";
pub const GRAPH: &str = "Logic/Gimmick_AllDay_Skulltula_115c.logic.module.ainb";
pub const NODE: &str = "ActorLogicSimpleActor";
pub const COUNTER_NODE: &str = "ActorLogicEnemyCounter";
pub const NAME: &str = "InstanceName";
pub const CREATE: &str = "Logic_Create";
pub const DELETE: &str = "Logic_Delete";
pub const RESPAWN: &str = "RespawnTrigger";
pub const FINISH: &str = "Finish";
pub const INT: usize = 0;
pub const BOOL: usize = 1;
pub const STR: usize = 3;
pub const SEED: &str = "ootrr enemy gates";
pub const BARRIER: &str = "Obj_EnemyCounter_A_08";
pub const SOUL_BARRIER: &str = "Obj_EnemyCounter_Soul";
pub const BARRIER_PACK: &str = "Pack/Actor/Obj_EnemyCounter_A_08.pack.zs";
pub const SOUL_PACK: &str = "Pack/Actor/Obj_EnemyCounter_Soul.pack.zs";
pub const SOUL_AI: &str = "AI/Obj_EnemyCounter_Soul.root.ainb";
const COUNTER_AI: &str = "AI/Obj_EnemyCounter_A_01.root.ainb";
const COUNTER_AI_INFO: &str = "AI/AIInfo/Obj_EnemyCounter_A_01.engine__actor__AIInfo.bgyml";
pub const SOUL_AI_INFO: &str = "AI/AIInfo/Obj_EnemyCounter_Soul.engine__actor__AIInfo.bgyml";
#[cfg(test)]
const SOUL_PARAM: &str = "Actor/Obj_EnemyCounter_Soul.engine__actor__ActorParam.bgyml";
const AI_INFO_REF: &str = "AIInfoRef";
const ROOT_AI_REF: &str = "RootAIRef";
const SOUL_ROOT_REF: &str = "Work/AI/Root/Obj_EnemyCounter_Soul.root.ain";
const SOUL_AI_TITLE: &str = "Obj_EnemyCounter_Soul.root";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoulBarrier {
    pub base: &'static str,
    pub name: &'static str,
    pub base_pack: &'static str,
    pub soul_pack: &'static str,
}

pub const SOUL_BARRIERS: &[SoulBarrier] = &[
    SoulBarrier { base: BARRIER, name: SOUL_BARRIER, base_pack: BARRIER_PACK, soul_pack: SOUL_PACK },
    SoulBarrier { base: "Obj_EnemyCounter_A_06", name: "Obj_EnemyCounter_Soul_06", base_pack: "Pack/Actor/Obj_EnemyCounter_A_06.pack.zs", soul_pack: "Pack/Actor/Obj_EnemyCounter_Soul_06.pack.zs" },
    SoulBarrier { base: "Obj_EnemyCounter_A_01", name: "Obj_EnemyCounter_Soul_01", base_pack: "Pack/Actor/Obj_EnemyCounter_A_01.pack.zs", soul_pack: "Pack/Actor/Obj_EnemyCounter_Soul_01.pack.zs" },
];

pub fn soul_barrier_of(base: &str) -> Option<&'static SoulBarrier> {
    SOUL_BARRIERS.iter().find(|v| v.base == base)
}
pub const WIDTH: f32 = 4.0;
pub const MARGIN: f32 = 1.5;
pub const REACH: f32 = 8.0;
pub const RADIUS: f32 = 10.0;
pub const HEIGHT: f32 = 8.0;
pub const AREA: &str = "Area";
pub const AREA_NODE: &str = "ActorLogicAreaActor";
pub const HIT_NODE: &str = "HoldActorObserverBySensorHitInfo";
pub const AND_NODE: &str = "OperateANDFixInputTrue";
pub const SWORD_AND: &str = crate::gerudo_card::AND;
pub const SWORD: &str = "IsGet.Weapon_Sword_Kokiri";
pub const POINTER: &str = "const void";
pub const IGNORE: [&str; 9] = [
    "Enemy_Scrub_Mad_Leaf",
    "Enemy_Scrub_Deku_Leaf",
    "Enemy_Scrub_Business",
    "Enemy_Scrub_Business_Leaf",
    "Enemy_Scrub_ForestStage",
    "Enemy_Scrub_ForestStage_Leaf",
    "Enemy_Scrub_ForestStage_Elder",
    "Enemy_Scrub_ForestStage_Elder_Leaf",
    "Enemy_Skulltula_Gold",
];
pub const SHARED: [&str; 2] = ["FarDeleteGroups", "SimultaneousGroups"];
pub const ZORA_GUARD: &str = "Enemy_Lizalfos";
pub const WOODS_GUARD: &str = "Enemy_Wolfos";
pub const SKELETON_GUARD: &str = "Enemy_Stalfos";
pub const SCRUB_GUARD: &str = "Enemy_Scrub_Mad";
pub const DODONGO_GUARD: &str = "Enemy_Dodongo";
pub const POE_GUARD: &str = "Enemy_Poe";
pub const LIKELIKE_GUARD: &str = "Enemy_LikeLike";
pub const GIANT: f32 = 2.5;
pub const LEEVER_GUARD: &str = "Enemy_C_Leever";
pub const LEEVER_GIANT: &str = "Enemy_C_LeeverGiant";
pub const KEESE_GUARD: &str = "Enemy_Keese";
pub const DARKLINK_GUARD: &str = crate::custom_enemies::darklink::CLASS;
pub const BARRIER_HALF: f32 = 1.0;
pub const INSET: f32 = 2.5 + BARRIER_HALF;
pub const LEAST: f32 = 2.0;
pub const SMALLEST: f32 = 0.5;
pub const MARKET_GUARD: &str = HAND;
pub const FIELD_GUARD: &str = KNIGHT;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gate {
    pub id: u8,
    pub name: &'static str,
    pub map: &'static str,
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub spot: [f32; 3],
    pub more: &'static [[f32; 3]],
    pub also: &'static [([f32; 3], [f32; 3])],
    pub sink: f32,
    pub radius: f32,
    pub new_kind: &'static str,
    pub more_kind: &'static str,
    pub loose: &'static [[f32; 3]],
    pub scale: f32,
    pub closed_forest_only: bool,
    pub held: bool,
    pub zone: Option<([f32; 3], [f32; 3], f32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shuffle {
    Off,
    Dungeons,
    Wide,
}

impl Shuffle {
    pub fn from_setting(v: &str) -> Shuffle {
        match v {
            "off" => Shuffle::Off,
            "dungeons" => Shuffle::Dungeons,
            _ => Shuffle::Wide,
        }
    }
}

pub const BEYOND_DUNGEON_DOOR: [u8; 12] = [1, 2, 6, 14, 15, 16, 17, 18, 19, 20, 21, 22];

fn leak(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

fn f3(p: [f64; 3]) -> [f32; 3] {
    [p[0] as f32, p[1] as f32, p[2] as f32]
}

fn traced(g: &ed::Gate) -> bool {
    g.is_gate && g.opens.as_ref().is_some_and(|o| !(o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty()))
}

fn build(d: &ed::Data) -> Res<Vec<Gate>> {
    let mut out: Vec<Gate> = Vec::new();
    for (id, dg) in d.gates.iter() {
        let Some(b) = &dg.barrier else {
            continue;
        };
        let w: String = format!("{} {id}", ed::GATES_FILE);
        let n: u8 = id.strip_prefix("extra/gate_").and_then(|s| s.parse().ok()).ok_or_else(|| E::Msg(format!("{w}: a gate with a barrier is named extra/gate_NN")))?;
        let mut spots: Vec<[f32; 3]> = Vec::new();
        while let Some(p) = d.placement(&format!("extra/gate/{n:02}/{}", spots.len())) {
            spots.push(f3(p.pos));
        }
        let own: Option<[f32; 3]> = if b.held || b.guard_kind.is_none() { b.spot } else { None };
        let (spot, more): (&[f32; 3], &[[f32; 3]]) = match (spots.split_first(), own.as_ref()) {
            (Some((s, m)), _) => (s, m),
            (None, Some(s)) => (s, &[]),
            (None, None) => return Err(E::Msg(format!("{w}: no placement extra/gate/{n:02}/0 for the first guard"))),
        };
        let Some(((a, b0), rest)) = b.walls.split_first() else {
            return Err(E::Msg(format!("{w}: barrier walls is empty")));
        };
        out.push(Gate {
            id: n,
            name: leak(&b.name),
            map: leak(&b.map),
            a: f3(*a),
            b: f3(*b0),
            spot: *spot,
            more: Box::leak(more.to_vec().into_boxed_slice()),
            also: Box::leak(rest.iter().map(|(x, y)| (f3(*x), f3(*y))).collect::<Vec<([f32; 3], [f32; 3])>>().into_boxed_slice()),
            sink: b.sink as f32,
            radius: b.radius as f32,
            new_kind: leak(b.guard_kind.as_deref().unwrap_or("")),
            more_kind: leak(b.more_kind.as_deref().unwrap_or("")),
            loose: Box::leak(b.loose.iter().map(|p| f3(*p)).collect::<Vec<[f32; 3]>>().into_boxed_slice()),
            scale: b.scale as f32,
            closed_forest_only: b.closed_forest_only,
            held: b.held || !traced(dg),
            zone: b.zone.as_ref().map(|z| (f3(z.center), [z.half[0] as f32, z.height as f32, z.half[1] as f32], z.yaw as f32)),
        });
    }
    Ok(out)
}

pub fn table() -> Res<&'static [Gate]> {
    static T: Once<Result<&'static [Gate], String>> = Once::new();
    match T.get_or_init(|| ed::data().and_then(build).map(|v| &*Box::leak(v.into_boxed_slice())).map_err(|e| e.to_string())) {
        Ok(v) => Ok(v),
        Err(e) => Err(E::Msg(e.clone())),
    }
}

pub fn all() -> &'static [Gate] {
    table().unwrap_or(&[])
}

pub fn dir_of(g: &Gate) -> &'static str {
    g.map.split('_').next().unwrap_or(g.map)
}

pub fn file(g: &Gate, kind: &str) -> String {
    format!("Banc/{}/{}_{kind}.bcett.byml.zs", dir_of(g), g.map)
}

pub fn makes(g: &Gate) -> bool {
    !g.new_kind.is_empty()
}

pub fn bare(id: &str) -> bool {
    id.strip_prefix("extra/gate/").and_then(|r| r.split('/').next()).and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| all().iter().any(|g| g.id == n && !makes(g)))
}

pub fn turn(g: &Gate) -> f32 {
    turn_from(g, g.spot)
}

pub fn turn_from(g: &Gate, at: [f32; 3]) -> f32 {
    let m: [f32; 3] = mid(g);
    (m[0] - at[0]).atan2(m[2] - at[2])
}

pub fn mid(g: &Gate) -> [f32; 3] {
    [(g.a[0] + g.b[0]) / 2.0, g.a[1].min(g.b[1]), (g.a[2] + g.b[2]) / 2.0]
}

pub fn span(g: &Gate) -> f32 {
    (g.b[0] - g.a[0]).hypot(g.b[2] - g.a[2])
}

pub fn yaw(g: &Gate) -> f32 {
    wall_yaw(g.a, g.b, g.spot)
}

pub fn faces_guards(g: &Gate) -> bool {
    let m: [f32; 3] = mid(g);
    let y: f32 = yaw(g);
    (g.spot[0] - m[0]) * y.sin() + (g.spot[2] - m[2]) * y.cos() > 0.0
}

pub fn walls(g: &Gate) -> Vec<([f32; 3], [f32; 3])> {
    std::iter::once((g.a, g.b)).chain(g.also.iter().copied()).collect()
}

pub fn wall_yaw(a: [f32; 3], b: [f32; 3], spot: [f32; 3]) -> f32 {
    let t: f32 = (-(b[2] - a[2])).atan2(b[0] - a[0]);
    let m: [f32; 3] = [(a[0] + b[0]) / 2.0, 0.0, (a[2] + b[2]) / 2.0];
    let toward: f32 = (spot[0] - m[0]) * t.sin() + (spot[2] - m[2]) * t.cos();
    if toward < 0.0 {
        t + std::f32::consts::PI
    } else {
        t
    }
}

pub fn wall_count(a: [f32; 3], b: [f32; 3]) -> usize {
    (((b[0] - a[0]).hypot(b[2] - a[2]) + 2.0 * MARGIN) / WIDTH).ceil() as usize
}

pub fn wall_pieces(a: [f32; 3], b: [f32; 3], sink: f32) -> Vec<[f32; 3]> {
    let m: [f32; 3] = [(a[0] + b[0]) / 2.0, a[1].min(b[1]) - sink, (a[2] + b[2]) / 2.0];
    let len: f32 = (b[0] - a[0]).hypot(b[2] - a[2]);
    let d: [f32; 2] = [(b[0] - a[0]) / len, (b[2] - a[2]) / len];
    let n: usize = wall_count(a, b);
    (0..n)
        .map(|i| {
            let off: f32 = (i as f32 - (n as f32 - 1.0) / 2.0) * WIDTH;
            [m[0] + d[0] * off, m[1], m[2] + d[1] * off]
        })
        .collect()
}

pub fn count(g: &Gate) -> usize {
    walls(g).iter().map(|(a, b)| wall_count(*a, *b)).sum()
}

pub fn pieces(g: &Gate) -> Vec<([f32; 3], f32)> {
    let mut out: Vec<([f32; 3], f32)> = Vec::new();
    for (a, b) in walls(g) {
        let y: f32 = wall_yaw(a, b, g.spot);
        out.extend(wall_pieces(a, b, g.sink).into_iter().map(|p| (p, y)));
    }
    out
}

pub fn wall_side(a: [f32; 3], b: [f32; 3], spot: [f32; 3]) -> ([f32; 2], f32) {
    let len: f32 = (b[0] - a[0]).hypot(b[2] - a[2]);
    let mut n: [f32; 2] = [-(b[2] - a[2]) / len, (b[0] - a[0]) / len];
    let mut d: f32 = n[0] * (spot[0] - a[0]) + n[1] * (spot[2] - a[2]);
    if d < 0.0 {
        n = [-n[0], -n[1]];
        d = -d;
    }
    (n, d)
}

pub fn zone_room(a: [f32; 3], b: [f32; 3], spot: [f32; 3], c: [f32; 2], h: [f32; 2], yaw: f32) -> f32 {
    let (n, _): ([f32; 2], f32) = wall_side(a, b, spot);
    let (s, k): (f32, f32) = yaw.sin_cos();
    let u: f32 = (n[0] * k - n[1] * s).abs();
    let v: f32 = (n[0] * s + n[1] * k).abs();
    n[0] * (c[0] - a[0]) + n[1] * (c[1] - a[2]) - u * h[0] - v * h[1]
}

pub fn is_clear(room: f32) -> bool {
    room >= INSET - 1e-3
}

pub fn clear(g: &Gate, c: [f32; 2], h: [f32; 2]) -> bool {
    walls(g).iter().all(|(a, b)| is_clear(zone_room(*a, *b, g.spot, c, h, 0.0)))
}

pub fn area_box(g: &Gate) -> ([f32; 2], [f32; 2]) {
    let (c, h): ([f32; 2], [f32; 2]) = area_fit(g, LEAST);
    if clear(g, c, h) {
        (c, h)
    } else {
        area_fit(g, SMALLEST)
    }
}

pub fn area_fit(g: &Gate, least: f32) -> ([f32; 2], [f32; 2]) {
    let mut c: [f32; 2] = [g.spot[0], g.spot[2]];
    let mut h: [f32; 2] = [g.radius, g.radius];
    for _ in 0..3 {
        for (a, b) in walls(g) {
            let (n, _): ([f32; 2], f32) = wall_side(a, b, g.spot);
            let (first, second): (usize, usize) = if n[0].abs() >= n[1].abs() { (0, 1) } else { (1, 0) };
            let room: f32 = n[0] * (c[0] - a[0]) + n[1] * (c[1] - a[2]) - INSET;
            if n[first].abs() * h[first] + n[second].abs() * h[second] > room {
                h[first] = ((room - n[second].abs() * h[second]) / n[first].abs()).clamp(least, h[first]);
            }
            if n[first].abs() * h[first] + n[second].abs() * h[second] > room {
                h[second] = ((room - n[first].abs() * h[first]) / n[second].abs().max(1e-3)).clamp(least, h[second]);
            }
            let short: f32 = n[0].abs() * h[0] + n[1].abs() * h[1] - room;
            if short > 0.0 {
                c = [c[0] + n[0] * short, c[1] + n[1] * short];
            }
        }
    }
    (c, h)
}

pub fn area_half(g: &Gate) -> [f32; 2] {
    area_box(g).1
}

pub fn area_at(g: &Gate) -> [f32; 3] {
    if let Some((c, _, _)) = g.zone {
        return c;
    }
    let c: [f32; 2] = area_box(g).0;
    [c[0], g.spot[1] - 1.0, c[1]]
}

pub fn area_size(g: &Gate) -> [f32; 3] {
    if let Some((_, s, _)) = g.zone {
        return s;
    }
    let h: [f32; 2] = area_half(g);
    [h[0], HEIGHT, h[1]]
}

pub fn area_yaw(g: &Gate) -> f32 {
    match g.zone {
        Some((_, _, y)) => y,
        None => 0.0,
    }
}

pub fn approach(g: &Gate, back: f32) -> [f32; 3] {
    let m: [f32; 3] = mid(g);
    let d: f32 = (g.spot[0] - m[0]).hypot(g.spot[2] - m[2]);
    [g.spot[0] + (g.spot[0] - m[0]) / d * back, g.spot[1], g.spot[2] + (g.spot[2] - m[2]) / d * back]
}

pub fn active(g: &Gate, forest_open: bool, mido_gone: bool, entrances: Shuffle) -> bool {
    let shuffle_ok: bool = match entrances {
        Shuffle::Off => true,
        Shuffle::Dungeons => !BEYOND_DUNGEON_DOOR.contains(&g.id),
        Shuffle::Wide => false,
    };
    shuffle_ok && !(g.closed_forest_only && (forest_open || mido_gone))
}

pub fn shuffle_note(entrances: Shuffle) -> Option<String> {
    let off: Vec<String> = all().iter().filter(|g| !g.held &&!active(g, false, false, entrances)).map(|g| format!("{} (gate {})", g.name, g.id)).collect();
    match entrances {
        Shuffle::Off => None,
        Shuffle::Dungeons => Some(format!("Because dungeon entrances are shuffled, these gates are left out, as a dungeon door lies beyond them: {}.", off.join(", "))),
        Shuffle::Wide => Some(format!("Because overworld entrances are shuffled, every gate is left out: {}.", off.join(", "))),
    }
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub fn guarding(kind: &str) -> bool {
    kind.starts_with("Enemy_") && !IGNORE.contains(&kind)
}

fn is_guard(a: &Node, spot: [f32; 3]) -> bool {
    guarding(text(a, "Gyaml")) && vec3(a, "Translate").is_some_and(|t| dist(t, spot) < REACH)
}

fn actors(y: &Byml) -> &[Node] {
    y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[])
}

pub fn near_guards(y: &Byml, spot: [f32; 3]) -> Vec<Node> {
    actors(y).iter().filter(|a| is_guard(a, spot)).cloned().collect()
}

pub fn take(y: &mut Byml, spot: [f32; 3]) -> Res<Vec<Node>> {
    let acts: &mut Vec<Node> = list(y, "Actors")?;
    let found: Vec<Node> = acts.iter().filter(|a| is_guard(a, spot)).cloned().collect();
    let hs: Vec<u64> = found.iter().filter_map(hash_of).collect();
    acts.retain(|a| !hash_of(a).is_some_and(|h| hs.contains(&h)));
    Ok(found)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Trigger,
    Always,
    Never,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub guards: Vec<Node>,
    pub modes: Vec<Mode>,
    pub add: Vec<Node>,
    pub ring: Vec<Node>,
}

pub fn claimed(y: &Byml, h: u64) -> bool {
    let groups: &[Node] = y.root.get("AiGroups").and_then(|a| a.as_arr()).unwrap_or(&[]);
    groups.iter().any(|grp| grp.get("References").and_then(|r| r.as_arr()).unwrap_or(&[]).iter().any(|r| r.get("Reference") == Some(&Node::U64(h))))
}

pub fn resolve(ys: &Byml, yd: &mut Byml, raws: &[&[u8]], g: &Gate) -> Res<Option<Found>> {
    resolve_with(ys, yd, raws, g, &Map::new())
}

pub fn resolve_with(ys: &Byml, yd: &mut Byml, raws: &[&[u8]], g: &Gate, overrides: &Map<String, String>) -> Res<Option<Found>> {
    let mut guards: Vec<Node> = Vec::new();
    let mut modes: Vec<Mode> = Vec::new();
    let mut add: Vec<Node> = Vec::new();
    let mut ring: Vec<Node> = Vec::new();
    if !makes(g) {
        for n in near_guards(ys, g.spot) {
            let owned: bool = hash_of(&n).is_some_and(|h| claimed(ys, h));
            modes.push(if owned { Mode::Never } else { Mode::Always });
            guards.push(n);
        }
        let moved: Vec<Node> = take(yd, g.spot)?;
        add = moved.clone();
        for n in moved {
            modes.push(Mode::Always);
            guards.push(n);
        }
        if guards.is_empty() {
            return Ok(None);
        }
        return Ok(Some(Found { guards, modes, add, ring }));
    }
    let seed: String = format!("{SEED} gate {} guard", g.id);
    let first: &str = overrides.get(&format!("extra/gate/{:02}/0", g.id)).map(|s| s.as_str()).unwrap_or(g.new_kind);
    match first {
        HAND if g.more.is_empty() => {
            let (body, hands): (Node, Vec<Node>) = dead_hand_nodes(g.spot, turn(g), raws, &seed);
            add.push(body.clone());
            add.extend(hands.iter().cloned());
            ring = hands;
            guards.push(body);
            modes.push(Mode::Trigger);
        }
        KNIGHT if g.more.is_empty() => {
            let n: Node = knight_node(g.spot, turn(g), raws, &seed);
            add.push(n.clone());
            guards.push(n);
            modes.push(Mode::Trigger);
        }
        _ => {
            let spots: Vec<[f32; 3]> = std::iter::once(g.spot).chain(g.more.iter().copied()).collect();
            for (j, at) in spots.iter().enumerate() {
                let s: String = if j == 0 { seed.clone() } else { format!("{seed} {j}") };
                let base_k: &str = if j == 0 || g.more_kind.is_empty() { g.new_kind } else { g.more_kind };
                let k: &str = overrides.get(&format!("extra/gate/{:02}/{j}", g.id)).map(|x| x.as_str()).unwrap_or(base_k);
                let mut n: Node = if k == HAND {
                    let (body, hands): (Node, Vec<Node>) = dead_hand_nodes(*at, turn_from(g, *at), raws, &s);
                    add.extend(hands.iter().cloned());
                    ring.extend(hands);
                    body
                } else if k == KNIGHT {
                    knight_node(*at, turn_from(g, *at), raws, &s)
                } else {
                    let h: u64 = fresh(raws, &s);
                    let up: f32 = ed::data()?.lifted_at(k, &format!("extra/gate/{:02}/{j}", g.id), f64::from(at[1])) as f32;
                    actor(k, h, [at[0], up, at[2]], euler(0.0, turn_from(g, *at)))
                };
                if j == 0 && g.scale != 1.0 && k == g.new_kind {
                    n.set("Scale", floats([g.scale; 3]));
                }
                add.push(n.clone());
                guards.push(n);
                modes.push(Mode::Trigger);
            }
            for (j, at) in g.loose.iter().enumerate() {
                let h: u64 = fresh(raws, &format!("{seed} loose {j}"));
                add.push(actor(KEESE_GUARD, h, *at, euler(0.0, turn_from(g, *at))));
            }
        }
    }
    Ok(Some(Found { guards, modes, add, ring }))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub module: String,
    pub graph: String,
    pub guards: Vec<String>,
    pub modes: Vec<Mode>,
    pub hands: Vec<String>,
    pub area: String,
    pub counters: Vec<(usize, String)>,
    pub sword: bool,
    pub soul_flags: Vec<Option<String>>,
}

pub fn id_for(gyaml: &str, seed: &str, taken: &[String]) -> String {
    let mut n: u32 = murmur3_32(seed.as_bytes(), 0) & 0xffff;
    let mut id: String = format!("{gyaml}_{n:04x}");
    while taken.contains(&id) {
        n = (n + 1) & 0xffff;
        id = format!("{gyaml}_{n:04x}");
    }
    id
}

pub fn names(g: &Gate, kinds: &[String], modes: &[Mode], hand_kinds: &[String]) -> Plan {
    let mut taken: Vec<String> = Vec::new();
    let mut guards: Vec<String> = Vec::new();
    for (j, k) in kinds.iter().enumerate() {
        let id: String = id_for(k, &format!("{SEED} gate {} guard {j}", g.id), &taken);
        taken.push(id.clone());
        guards.push(id);
    }
    let mut hands: Vec<String> = Vec::new();
    for (j, k) in hand_kinds.iter().enumerate() {
        let id: String = id_for(k, &format!("{SEED} gate {} hand {j}", g.id), &taken);
        taken.push(id.clone());
        hands.push(id);
    }
    let area: String = id_for(AREA, &format!("{SEED} gate {} area", g.id), &taken);
    taken.push(area.clone());
    let mut counters: Vec<(usize, String)> = Vec::new();
    for j in 0..kinds.len() {
        for i in 0..count(g) {
            let id: String = id_for(BARRIER, &format!("{SEED} gate {} barrier {j} {i}", g.id), &taken);
            taken.push(id.clone());
            counters.push((j, id));
        }
    }
    let tag: u32 = murmur3_32(format!("{SEED} gate {} module", g.id).as_bytes(), 0) & 0xffff;
    let name: String = format!("{PREFIX}{:02}_{tag:04x}", g.id);
    Plan { module: format!("Logic/Module/{PREFIX}{:02}/{name}.logic.module.ain", g.id), graph: format!("Logic/{name}.logic.module.ainb"), guards, modes: modes.to_vec(), hands, area, counters, sword: g.map.ends_with("_Child"), soul_flags: Vec::new() }
}

fn pair(a: u64, b: u64) -> Node {
    Node::Arr(vec![Node::U64(a.min(b)), Node::U64(a.max(b))])
}

pub fn place(y: &mut Byml, raws: &[&[u8]], g: &Gate, found: &Found) -> Res<Plan> {
    place_with(y, raws, g, found, &[])
}

pub fn place_with(y: &mut Byml, raws: &[&[u8]], g: &Gate, found: &Found, soul_flags: &[Option<String>]) -> Res<Plan> {
    let kinds: Vec<String> = found.guards.iter().map(|n| text(n, "Gyaml").to_string()).collect();
    let hand_kinds: Vec<String> = found.ring.iter().map(|n| text(n, "Gyaml").to_string()).collect();
    let mut plan: Plan = names(g, &kinds, &found.modes, &hand_kinds);
    plan.soul_flags = soul_flags.to_vec();
    let ghs: Vec<u64> = found.guards.iter().map(|n| hash_of(n).ok_or(E::Format("enemy gates: a guard has no hash"))).collect::<Res<Vec<u64>>>()?;
    let hhs: Vec<u64> = found.ring.iter().map(|n| hash_of(n).ok_or(E::Format("enemy gates: a guard has no hash"))).collect::<Res<Vec<u64>>>()?;
    for n in &found.add {
        let h: u64 = hash_of(n).ok_or(E::Format("enemy gates: a guard has no hash"))?;
        if list(y, "Actors")?.iter().any(|a| hash_of(a) == Some(h)) {
            return Err(E::Msg(format!("enemy gates: the {} is already in the static map of {}", text(n, "Gyaml"), g.map)));
        }
        list(y, "Actors")?.push(n.clone());
    }
    if !found.ring.is_empty() {
        let mut all: Vec<u64> = found.add.iter().filter_map(hash_of).collect();
        all.sort();
        for name in SHARED {
            if y.root.get(name).is_some() {
                list(y, name)?.push(Node::Arr(all.iter().map(|h| Node::U64(*h)).collect()));
            }
        }
    }
    let spots: Vec<([f32; 3], f32)> = pieces(g);
    let mut refs: Vec<Node> = Vec::new();
    for (j, id) in plan.guards.iter().enumerate() {
        refs.push(link(id, ghs[j]));
    }
    for (j, id) in plan.hands.iter().enumerate() {
        refs.push(link(id, hhs[j]));
    }
    let mut used: Vec<u64> = ghs.clone();
    used.extend(hhs.iter().copied());
    let mut area_hash: u64 = fresh(raws, &format!("{SEED} gate {} area hash", g.id));
    while used.contains(&area_hash) {
        area_hash = area_hash.wrapping_add(1);
    }
    used.push(area_hash);
    let mut area: Node = actor(AREA, area_hash, area_at(g), euler(0.0, area_yaw(g)));
    area.set("Scale", floats(area_size(g)));
    list(y, "Actors")?.push(area);
    refs.push(link(&plan.area, area_hash));
    for gh in &ghs {
        for name in SHARED {
            if y.root.get(name).is_some() {
                list(y, name)?.push(pair(*gh, area_hash));
            }
        }
    }
    for (n, (j, id)) in plan.counters.iter().enumerate() {
        let mut h: u64 = fresh(raws, &format!("{SEED} gate {} barrier hash {n}", g.id));
        while used.contains(&h) {
            h = h.wrapping_add(1);
        }
        used.push(h);
        let (at, turned): ([f32; 3], f32) = spots[n % spots.len()];
        let kind: &str = if plan.soul_flags.get(*j).and_then(|f| f.as_deref()).is_some() { SOUL_BARRIER } else { BARRIER };
        let mut c: Node = actor(kind, h, at, euler(0.0, turned));
        let mut l: Node = Node::Map(Vec::new());
        l.set("Dst", Node::U64(ghs[*j]));
        l.set("Gyaml", Node::Str("Reference".to_string()));
        l.set("Name", Node::Str("Reference".to_string()));
        l.set("Src", Node::U64(h));
        c.set("Links", Node::Arr(vec![l]));
        list(y, "Actors")?.push(c);
        refs.push(link(id, h));
        for name in SHARED {
            if y.root.get(name).is_some() {
                list(y, name)?.push(pair(ghs[*j], h));
            }
        }
    }
    let group: u64 = fresh(raws, &format!("{SEED} gate {} group", g.id));
    let mut n: Node = Node::Map(Vec::new());
    n.set("Hash", Node::U64(group));
    n.set("Logic", Node::Str(plan.module.clone()));
    n.set("References", Node::Arr(refs));
    let gs: &mut Vec<Node> = list(y, "AiGroups")?;
    let i: usize = gs.iter().position(|x| hash_of(x).is_some_and(|v| v > group)).unwrap_or(gs.len());
    gs.insert(i, n);
    Ok(plan)
}

fn named(a: &Ainb, id: &str) -> Vec<usize> {
    (0..a.els.len()).filter(|&i| a.prop_str(i, NAME) == Some(id)).collect()
}

fn actor_node(a: &mut Ainb, id: &str, mode: Mode, inside_at: usize, armed: Option<usize>, dead: bool) -> Res<usize> {
    let n: Vec<u8> = a.pool.add(id).to_le_bytes().to_vec();
    let one: Vec<u8> = 1u32.to_le_bytes().to_vec();
    let zero: Vec<u8> = 0u32.to_le_bytes().to_vec();
    let seed: String = format!("{SEED} {id}");
    let mut s: Spec = Spec::node(NODE, &seed).prop(STR, NAME, n);
    s = match mode {
        Mode::Trigger => s.linked(BOOL, CREATE, inside_at, 1),
        Mode::Always => match armed {
            Some(at) => s.linked(BOOL, CREATE, at, 0),
            None => s.idle(BOOL, CREATE, one),
        },
        Mode::Never => s.idle(BOOL, CREATE, zero.clone()),
    };
    s = s.idle(BOOL, DELETE, zero.clone()).idle(BOOL, RESPAWN, zero);
    s = if dead { s.out(BOOL, "Dead") } else { s.spare(BOOL, "Dead") };
    s = s.spare(BOOL, "Logic_Alive");
    s.role = QUERY;
    a.add_node(&s)
}

pub fn wire(a: &mut Ainb, p: &Plan) -> Res<usize> {
    for id in p.guards.iter().chain(p.hands.iter()).chain(std::iter::once(&p.area)).chain(p.counters.iter().map(|(_, c)| c)) {
        if !named(a, id).is_empty() {
            return Err(E::Msg(format!("enemy gates: the graph already has a node named {id}")));
        }
    }
    let zero: Vec<u8> = 0u32.to_le_bytes().to_vec();
    let one: Vec<u8> = 1u32.to_le_bytes().to_vec();
    let area_name: Vec<u8> = a.pool.add(&p.area).to_le_bytes().to_vec();
    let empty: Vec<u8> = a.pool.add("").to_le_bytes().to_vec();
    let player: Vec<u8> = a.pool.add("Player").to_le_bytes().to_vec();
    let seed_a: String = format!("{SEED} {} node", p.area);
    let seed_h: String = format!("{SEED} {} hit", p.area);
    let seed_i: String = format!("{SEED} {} inside", p.area);
    let mut area: Spec = Spec::node(AREA_NODE, &seed_a)
        .prop(STR, "AddLayer", empty)
        .prop(STR, NAME, area_name)
        .prop(STR, "Layer", player.clone())
        .idle(BOOL, CREATE, one.clone())
        .idle(BOOL, DELETE, zero.clone())
        .idle(BOOL, RESPAWN, zero.clone())
        .spare(BOOL, "Dead")
        .spare(BOOL, "Logic_Alive")
        .out_ptr("SensorHitInfo", POINTER);
    area.role = QUERY;
    let area_at: usize = a.add_node(&area)?;
    let mut hit: Spec = Spec::node(HIT_NODE, &seed_h)
        .prop(BOOL, "NoEventPause", zero.clone())
        .idle(INT, "ActorNum", one.clone())
        .idle(BOOL, "IsRecordContactActorLink", zero.clone())
        .idle(BOOL, "SendMessage", zero.clone())
        .constant(STR, "ActorName", player)
        .linked_ptr("SensorHitInfoMulti", POINTER, area_at)
        .out(BOOL, "IsHit")
        .spare(BOOL, "IsNotHit")
        .spare_ptr("ContactActorLinkPtr", POINTER);
    hit.role = QUERY;
    let hit_at: usize = a.add_node(&hit)?;
    let armed: Option<usize> = if p.sword { Some(bool_node(a, SWORD, &format!("{SEED} {} sword", p.area))?) } else { None };
    let mut inside: Spec = Spec::node(AND_NODE, &seed_i)
        .linked(BOOL, "BoolMulti", hit_at, 0)
        .idle(BOOL, "UpdateOnce", zero.clone())
        .spare(BOOL, "False")
        .out(BOOL, "True");
    inside.role = QUERY;
    let held_at: usize = a.add_node(&inside)?;
    let inside_at: usize = match armed {
        Some(sword_at) => multi_node(a, SWORD_AND, &format!("{seed_i} sword"), &[(held_at, 1), (sword_at, 0)])?,
        None => held_at,
    };
    let mut at: Vec<usize> = Vec::new();
    for (j, id) in p.guards.iter().enumerate() {
        at.push(actor_node(a, id, p.modes[j], inside_at, armed, true)?);
    }
    let mut done: Vec<(usize, i16)> = Vec::new();
    for (j, &g_at) in at.iter().enumerate() {
        let fin: (usize, i16) = match p.soul_flags.get(j).and_then(|x| x.as_deref()) {
            Some(sf) => {
                let s_at: usize = bool_node(a, sf, &format!("{SEED} {} soul", p.guards[j]))?;
                let a_at: usize = multi_node(a, SWORD_AND, &format!("{SEED} {} done", p.guards[j]), &[(g_at, 0), (s_at, 0)])?;
                (a_at, 1)
            }
            None => (g_at, 0),
        };
        done.push(fin);
    }
    for id in &p.hands {
        actor_node(a, id, Mode::Trigger, inside_at, armed, false)?;
    }
    for (j, id) in &p.counters {
        let n: Vec<u8> = a.pool.add(id).to_le_bytes().to_vec();
        let seed: String = format!("{SEED} {id}");
        let mut s: Spec = Spec::node(COUNTER_NODE, &seed)
            .prop(STR, NAME, n)
            .constant(INT, "MaxNum", zero.clone())
            .linked(BOOL, FINISH, done[*j].0, done[*j].1)
            .linked(BOOL, CREATE, inside_at, 1)
            .idle(BOOL, DELETE, zero.clone())
            .idle(BOOL, RESPAWN, zero.clone())
            .spare(INT, "EnemyRemain")
            .spare(BOOL, "AllDestroyed")
            .spare(BOOL, "Dead")
            .spare(BOOL, "Logic_Alive");
        s.role = QUERY;
        a.add_node(&s)?;
    }
    let bad: Vec<String> = audit(a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("the gate graph no longer checks out: {}", bad.join(", "))));
    }
    Ok(p.guards.len() + p.hands.len() + p.counters.len() + 3)
}

fn source(rf: &mut Romfs, have: Have, p: &str) -> Res<Vec<u8>> {
    match have(p) {
        Some(b) => Ok(b),
        None => rf.read(p),
    }
}

struct Loaded {
    map: &'static str,
    path_s: String,
    path_d: String,
    dict_s: u32,
    dict_d: u32,
    raw_s: Vec<u8>,
    raw_d: Vec<u8>,
    ys: Byml,
    yd: Byml,
    moved: bool,
}

fn load(rf: &mut Romfs, have: Have, g: &Gate) -> Res<Loaded> {
    let (ps, pd): (String, String) = (file(g, "Static"), file(g, "Dynamic"));
    let zs_s: Vec<u8> = source(rf, have, &ps)?;
    let zs_d: Vec<u8> = source(rf, have, &pd)?;
    let raw_s: Vec<u8> = rf.zs.decompress(&zs_s)?;
    let raw_d: Vec<u8> = rf.zs.decompress(&zs_d)?;
    Ok(Loaded { map: g.map, path_s: ps, path_d: pd, dict_s: dict_id(&zs_s).unwrap_or(BANC_DICT), dict_d: dict_id(&zs_d).unwrap_or(BANC_DICT), ys: Byml::parse(&raw_s)?, yd: Byml::parse(&raw_d)?, raw_s, raw_d, moved: false })
}

pub fn stage(rf: &mut Romfs, have: Have, gates: &[Gate]) -> Res<Vec<Out>> {
    stage_with_kinds(rf, have, gates, &Map::new())
}

pub fn stage_with_kinds(rf: &mut Romfs, have: Have, gates: &[Gate], overrides: &Map<String, String>) -> Res<Vec<Out>> {
    Ok(stage_with_puts(rf, have, gates, overrides)?.0)
}

pub fn stage_with_puts(rf: &mut Romfs, have: Have, gates: &[Gate], overrides: &Map<String, String>) -> Res<(Vec<Out>, Vec<Pt>)> {
    stage_with_souls(rf, have, gates, overrides, false)
}

fn guard_souls(d: &ed::Data, g: &Gate, found: &Found, mode: crate::enemy_souls::Mode, overrides: &Map<String, String>) -> Vec<Option<String>> {
    let gid: String = format!("extra/gate_{:02}", g.id);
    let traced: bool = d.gates.get(&gid).is_some_and(|x| x.is_gate && x.opens.as_ref().is_some_and(|o| !(o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty())));
    if !traced {
        return Vec::new();
    }
    found
        .guards
        .iter()
        .map(|n| {
            let over: Option<&str> = if makes(g) { None } else { hash_of(n).and_then(|h| overrides.get(&format!("{h:016x}"))).map(String::as_str) };
            let k: &str = over.unwrap_or_else(|| text(n, "Gyaml"));
            let s: &String = d.kind(k).filter(|x| !x.soul_exempt).and_then(|x| x.soul.as_ref())?;
            if mode.regional() {
                crate::enemy_souls::souls::region_for_map(g.map).map(|b| b.flag.to_string())
            } else {
                Some(format!("{FP}{s}"))
            }
        })
        .collect()
}

pub fn stage_with_souls(rf: &mut Romfs, have: Have, gates: &[Gate], overrides: &Map<String, String>, souls: bool) -> Res<(Vec<Out>, Vec<Pt>)> {
    let mode: crate::enemy_souls::Mode = if souls { crate::enemy_souls::Mode::Enemies } else { crate::enemy_souls::Mode::Off };
    stage_with_mode(rf, have, gates, overrides, mode)
}

pub fn stage_with_mode(rf: &mut Romfs, have: Have, gates: &[Gate], overrides: &Map<String, String>, mode: crate::enemy_souls::Mode) -> Res<(Vec<Out>, Vec<Pt>)> {
    let ed_data: Option<&ed::Data> = if mode.on() { Some(ed::data()?) } else { None };
    let mut maps: Vec<Loaded> = Vec::new();
    let mut plans: Vec<Plan> = Vec::new();
    let mut puts: Vec<Pt> = Vec::new();
    for g in gates {
        let at: usize = match maps.iter().position(|m| m.map == g.map) {
            Some(i) => i,
            None => {
                maps.push(load(rf, have, g)?);
                maps.len() - 1
            }
        };
        let m: &mut Loaded = &mut maps[at];
        let mut yd: Byml = m.yd.clone();
        let raws: [&[u8]; 2] = [&m.raw_s, &m.raw_d];
        let Some(found) = resolve_with(&m.ys, &mut yd, &raws, g, overrides)? else {
            continue;
        };
        if found.add.iter().any(|n| actors(&m.yd).iter().any(|a| hash_of(a) == hash_of(n))) {
            m.moved = true;
        }
        m.yd = yd;
        if makes(g) {
            for (j, n) in found.guards.iter().enumerate() {
                let h: u64 = hash_of(n).ok_or(E::Format("enemy gates: a guard has no hash"))?;
                let mut hs: Vec<u64> = vec![h];
                if j == 0 {
                    for r in &found.ring {
                        hs.push(hash_of(r).ok_or(E::Format("enemy gates: a guard ring actor has no hash"))?);
                    }
                }
                puts.push(Pt { id: format!("extra/gate/{:02}/{j}", g.id), file: m.path_s.clone(), hashes: hs });
            }
        }
        let soul_flags: Vec<Option<String>> = match ed_data {
            Some(d) => guard_souls(d, g, &found, mode, overrides),
            None => Vec::new(),
        };
        plans.push(place_with(&mut m.ys, &raws, g, &found, &soul_flags)?);
    }
    let mut outs: Vec<Out> = Vec::new();
    for m in &maps {
        let bs: Vec<u8> = m.ys.write()?;
        outs.push(Out { path: m.path_s.clone(), old: m.raw_s.len(), new: bs.len(), z: zs::compress_raw(&bs, Some(m.dict_s))? });
        if m.moved {
            let bd: Vec<u8> = m.yd.write()?;
            outs.push(Out { path: m.path_d.clone(), old: m.raw_d.len(), new: bd.len(), z: zs::compress_raw(&bd, Some(m.dict_d))? });
        }
    }
    if plans.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let was: Vec<u8> = source(rf, have, GRAPH)?;
    for p in &plans {
        let mut a: Ainb = Ainb::parse(&was)?;
        wire(&mut a, p)?;
        let g: Vec<u8> = a.write()?;
        outs.push(Out { path: p.graph.clone(), old: 0, new: g.len(), z: g });
    }
    if (gates.iter().any(|x| x.new_kind == KNIGHT) || overrides.values().any(|k| k == KNIGHT)) && have(wake::PACK).is_none() {
        outs.extend(wake::stage(rf, have)?);
    }
    if ed_data.is_some() && plans.iter().any(|p| p.soul_flags.iter().any(|f| f.is_some())) {
        outs.extend(stage_barrier_soul_pack(rf, have)?);
    }
    Ok((outs, puts))
}

pub fn pack_peer(path: &str) -> Option<String> {
    SOUL_BARRIERS.iter().find(|v| v.soul_pack == path).map(|v| v.base_pack.to_string())
}

pub(crate) fn read_zs(rf: &mut Romfs, have: Have, p: &str) -> Res<(Vec<u8>, Option<u32>)> {
    let z: Vec<u8> = source(rf, have, p)?;
    let dict: Option<u32> = zs::dict_of(&z);
    Ok((rf.zs.decompress(&z)?, dict))
}

fn soul_actor_param_for(base: &str) -> Res<Vec<u8>> {
    let parent: String = format!("Work/Actor/{base}.engine__actor__ActorParam.gyml");
    let inner: Node = Node::Map(vec![(AI_INFO_REF.to_string(), Node::Str(format!("?{SOUL_AI_INFO}")))]);
    Byml { root: Node::Map(vec![("$parent".to_string(), Node::Str(parent)), ("Components".to_string(), inner)]), version: 7, big: false }.write()
}

fn soul_ai_info() -> Res<Vec<u8>> {
    Byml { root: Node::Map(vec![(ROOT_AI_REF.to_string(), Node::Str(SOUL_ROOT_REF.to_string()))]), version: 7, big: false }.write()
}

fn patch_barrier_ai(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let dels: Vec<usize> = a.find_els("OneShotGenericDeleteThisActor");
    let sels: Vec<usize> = dels
        .into_iter()
        .filter_map(|d| a.parent_of(d).ok().map(|(p, _)| p))
        .filter(|&p| a.el_type(p) == 7)
        .collect();
    if sels.len() != 1 {
        return Err(E::Msg(format!("enemy gates: {BARRIER} has {} enter delete selectors instead of 1", sels.len())));
    }
    let sel: usize = sels[0];
    if !a.force_bool(sel, "Input", true)? {
        return Err(E::Format("enemy gates: could not force barrier enter guard to true"));
    }
    let title: u32 = a.pool.add(SOUL_AI_TITLE);
    a.hdr[8..12].copy_from_slice(&title.to_le_bytes());
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("enemy gates: {SOUL_BARRIER} AI failed audit: {}", bad.join(", "))));
    }
    a.write()
}

pub fn stage_soul_barriers(rf: &mut Romfs, have: Have, bases: &[&str]) -> Res<Vec<Out>> {
    let mut outs: Vec<Out> = Vec::new();
    let mut cloned: Vec<(&'static str, &'static str, usize, usize)> = Vec::new();
    for v in SOUL_BARRIERS.iter().filter(|v| bases.contains(&v.base)) {
        if have(v.soul_pack).is_some() {
            continue;
        }
        if rf.has(v.soul_pack)? {
            return Err(E::Msg(format!("enemy gates: the game already ships {}", v.name)));
        }
        let (raw, dict): (Vec<u8>, Option<u32>) = read_zs(rf, have, v.base_pack)?;
        let mut es: Vec<Entry> = sarc::parse(&raw)?;
        let param: String = format!("Actor/{}.engine__actor__ActorParam.bgyml", v.name);
        if es.iter().any(|e| e.name == SOUL_AI || e.name == SOUL_AI_INFO || e.name == param) {
            return Err(E::Msg(format!("enemy gates: {} pack already holds {} files", v.base, v.name)));
        }
        let ai_raw: Vec<u8> = es.iter().find(|e| e.name == COUNTER_AI).ok_or_else(|| E::Msg(format!("enemy gates: {} lacks {COUNTER_AI}", v.base)))?.data.clone();
        if !es.iter().any(|e| e.name == COUNTER_AI_INFO) {
            return Err(E::Msg(format!("enemy gates: {} lacks {COUNTER_AI_INFO}", v.base)));
        }
        es.retain(|e| e.name != COUNTER_AI && e.name != COUNTER_AI_INFO);
        es.push(Entry { name: SOUL_AI.to_string(), data: patch_barrier_ai(&ai_raw)? });
        es.push(Entry { name: SOUL_AI_INFO.to_string(), data: soul_ai_info()? });
        es.push(Entry { name: param, data: soul_actor_param_for(v.base)? });
        let new_raw: Vec<u8> = sarc::write(&es)?;
        outs.push(Out { path: v.soul_pack.to_string(), old: 0, new: new_raw.len(), z: zs::compress_raw(&new_raw, dict)? });
        cloned.push((v.base, v.name, raw.len(), new_raw.len()));
    }
    if !cloned.is_empty() {
        outs.extend(clone_many_actor_rsdb(rf, have, &cloned)?);
    }
    Ok(outs)
}

fn stage_barrier_soul_pack(rf: &mut Romfs, have: Have) -> Res<Vec<Out>> {
    stage_soul_barriers(rf, have, &[BARRIER])
}

pub(crate) fn clone_many_actor_rsdb(rf: &mut Romfs, have: Have, items: &[(&str, &str, usize, usize)]) -> Res<Vec<Out>> {
    let (iraw, idict): (Vec<u8>, Option<u32>) = read_zs(rf, have, ACTOR_INFO)?;
    let (graw, gdict): (Vec<u8>, Option<u32>) = read_zs(rf, have, GAME_ACTOR_INFO)?;
    let (traw, tdict): (Vec<u8>, Option<u32>) = read_zs(rf, have, TAG)?;
    let mut info: Byml = Byml::parse(&iraw)?;
    let mut game: Byml = Byml::parse(&graw)?;
    let mut tag: Table = Table::parse(&traw)?;
    let mut tagged: bool = false;
    for &(base, name, old_pack, new_pack) in items {
        rows(&mut info, &mut game, base, name, old_pack, new_pack)?;
        if !tag.tags_of(base).is_empty() {
            tags(&mut tag, base, name)?;
            tagged = true;
        }
    }
    let iout: Vec<u8> = info.write()?;
    let gout: Vec<u8> = game.write()?;
    let mut outs: Vec<Out> = vec![
        Out { path: ACTOR_INFO.to_string(), old: iraw.len(), new: iout.len(), z: zs::compress_raw(&iout, idict)? },
        Out { path: GAME_ACTOR_INFO.to_string(), old: graw.len(), new: gout.len(), z: zs::compress_raw(&gout, gdict)? },
    ];
    if tagged {
        let tout: Vec<u8> = tag.write()?;
        outs.push(Out { path: TAG.to_string(), old: traw.len(), new: tout.len(), z: zs::compress_raw(&tout, tdict)? });
    }
    Ok(outs)
}

pub(crate) fn clone_actor_rsdb(rf: &mut Romfs, have: Have, base: &str, name: &str, old_pack: usize, new_pack: usize) -> Res<Vec<Out>> {
    clone_many_actor_rsdb(rf, have, &[(base, name, old_pack, new_pack)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::difficulty::encounters::RING;

    fn gs() -> &'static [Gate] {
        table().unwrap()
    }

    const G: Gate = Gate { id: 9, name: "t", map: "T_Child", a: [0.0, 5.0, 0.0], b: [6.0, 6.0, 0.0], spot: [3.0, 5.0, 10.0], more: &[], also: &[], sink: 0.0, radius: RADIUS, new_kind: "Enemy_New", more_kind: "", loose: &[], scale: 1.0, closed_forest_only: false, held: false, zone: None };

    #[test]
    fn a_gate_from_the_editor_parses_and_is_held_out() {
        let g99: &str = r#""extra/gate_99": {"source": "extra", "setting": "enemy_gates", "map": "SacredForestMeadow", "room": null, "module": null, "timed": false, "opens": null, "watches": [], "requires": null, "is_gate": true, "not_a_gate_reason": null, "guards_can_be_swapped": false, "guards_cannot_be_swapped_reason": "new gate, no guard yet", "barrier": {"name": "t19", "map": "SacredForestMeadow_Child", "walls": [[[-8.13, 114.46, -82.57], [-5.03, 114.47, -82.57]]], "sink": 0.0, "radius": 10.0, "guard_kind": null, "more_kind": null, "loose": [], "scale": 1.0, "closed_forest_only": false, "held": true, "zone": {"center": [-6.4, 103.81, -53.4], "half": [10.0, 10.0], "height": 8.0, "yaw": 0.0}, "spot": [-6.5, 114.5, -70.0]}}"#;
        let base: &str = ed::GATES.trim_end().strip_suffix('}').unwrap().trim_end();
        let text: String = format!("{base},\n{g99}\n}}");
        let d: ed::Data = ed::Data::parse(ed::KINDS, ed::PLACEMENTS, &text).unwrap();
        let b: &ed::Barrier = d.gates["extra/gate_99"].barrier.as_ref().unwrap();
        assert_eq!(b.spot, Some([-6.5, 114.5, -70.0]));
        assert!(b.held && b.guard_kind.is_none());
        let real: ed::Data = ed::Data::parse(ed::KINDS, ed::PLACEMENTS, ed::GATES).unwrap();
        assert!(real.gates.values().all(|g| g.barrier.as_ref().is_none_or(|b| b.spot.is_none() || b.guard_kind.is_none())));
        let built: Vec<Gate> = build(&d).unwrap();
        let old: Vec<Gate> = build(&real).unwrap();
        assert_eq!((old.len(), built.len()), (21, 22));
        let n: &Gate = built.iter().find(|g| g.id == 99).unwrap();
        assert!(n.held && !makes(n) && n.spot == [-6.5, 114.5, -70.0]);
        assert_eq!(area_yaw(n), 0.0);
        assert!(built.iter().filter(|g| g.id != 99).zip(old.iter()).all(|(x, y)| x.id == y.id && x.spot == y.spot && x.held == y.held));
    }

    #[test]
    fn a_gate_whose_logic_entry_is_not_traced_is_never_built() {
        let d: &ed::Data = ed::data().unwrap();
        let o: crate::difficulty::Opts = crate::difficulty::Opts { gates: true, ..Default::default() };
        let gl: Vec<Gate> = o.gate_list();
        assert!(o.gates() && !gl.is_empty());
        let ids: Vec<u8> = gl.iter().map(|g| g.id).collect();
        let picks: Vec<crate::enemy_rando::plan::Pick> = crate::difficulty::gate_picks(&o, "untraced", &[]).unwrap();
        let ts: Vec<crate::slice::enemy_rules::Term> = crate::slice::enemy_rules::terms_with(&picks, &ids, d).unwrap();
        for g in &gl {
            let gid: String = format!("extra/gate_{:02}", g.id);
            assert!(traced(&d.gates[&gid]), "{gid} is built but its opens is not traced");
            assert!(ts.iter().any(|t| t.gate == gid && !t.term.is_empty() && !(t.locations.is_empty() && t.exits.is_empty())), "{gid} is built but adds nothing to the logic");
        }
        for g in gs() {
            let dg: &ed::Gate = &d.gates[&format!("extra/gate_{:02}", g.id)];
            assert_eq!(g.held, dg.barrier.as_ref().unwrap().held || !traced(dg), "gate {}", g.id);
            assert!(!g.held || !ids.contains(&g.id), "gate {}", g.id);
        }
        let none: &str = "null";
        let empty: &str = r#"{"locations": [], "exits": [], "entries": []}"#;
        let named: &str = r#"{"locations": ["Somewhere"], "exits": [], "entries": []}"#;
        let base: &str = ed::GATES.trim_end().strip_suffix('}').unwrap().trim_end();
        for (opens, is_gate, held) in [(none, true, true), (empty, true, true), (named, false, true), (named, true, false)] {
            let why: &str = if is_gate { "null" } else { r#""test""# };
            let g97: String = format!(r#""extra/gate_97": {{"source": "extra", "setting": "enemy_gates", "map": "SacredForestMeadow", "room": null, "module": null, "timed": false, "opens": {opens}, "watches": [], "requires": null, "is_gate": {is_gate}, "not_a_gate_reason": {why}, "guards_can_be_swapped": false, "guards_cannot_be_swapped_reason": "test gate", "barrier": {{"name": "t97", "map": "SacredForestMeadow_Child", "walls": [[[-8.13, 114.46, -82.57], [-5.03, 114.47, -82.57]]], "sink": 0.0, "radius": 10.0, "guard_kind": null, "more_kind": null, "loose": [], "scale": 1.0, "closed_forest_only": false, "held": false, "zone": null, "spot": [-6.5, 114.5, -70.0]}}}}"#);
            let t: ed::Data = ed::Data::parse(ed::KINDS, ed::PLACEMENTS, &format!("{base},\n{g97}\n}}")).unwrap();
            let built: Vec<Gate> = build(&t).unwrap();
            assert_eq!(built.iter().find(|g| g.id == 97).unwrap().held, held, "opens {opens}, is_gate {is_gate}");
        }
    }

    #[test]
    fn the_trigger_area_uses_the_zone_yaw_when_set_and_stays_level_at_zero() {
        assert_eq!(area_yaw(&G), 0.0);
        let f: Found = found_two();
        let mut y_none: Byml = map(vec![actor("Other", 1, [0.0; 3], [0.0; 3])], true);
        place(&mut y_none, &[], &G, &f).unwrap();
        let mut y_zero: Byml = map(vec![actor("Other", 1, [0.0; 3], [0.0; 3])], true);
        let z0: Gate = Gate { zone: Some((area_at(&G), area_size(&G), 0.0)), ..G };
        place(&mut y_zero, &[], &z0, &f).unwrap();
        let a_none: &Node = actors(&y_none).iter().find(|a| text(a, "Gyaml") == AREA).unwrap();
        let a_zero: &Node = actors(&y_zero).iter().find(|a| text(a, "Gyaml") == AREA).unwrap();
        assert_eq!(vec3(a_none, "Rotate"), Some([0.0, 0.0, 0.0]));
        assert_eq!(a_none, a_zero);

        let g98: &str = r#""extra/gate_98": {"source": "extra", "setting": "enemy_gates", "map": "SacredForestMeadow", "room": null, "module": null, "timed": false, "opens": null, "watches": [], "requires": null, "is_gate": true, "not_a_gate_reason": null, "guards_can_be_swapped": false, "guards_cannot_be_swapped_reason": "test gate", "barrier": {"name": "t98", "map": "SacredForestMeadow_Child", "walls": [[[-8.13, 114.46, -82.57], [-5.03, 114.47, -82.57]]], "sink": 0.0, "radius": 10.0, "guard_kind": null, "more_kind": null, "loose": [], "scale": 1.0, "closed_forest_only": false, "held": true, "zone": {"center": [-6.4, 103.81, -53.4], "half": [10.0, 10.0], "height": 8.0, "yaw": 0.75}, "spot": [-6.5, 114.5, -70.0]}}"#;
        let base: &str = ed::GATES.trim_end().strip_suffix('}').unwrap().trim_end();
        let src: String = format!("{base},\n{g98}\n}}");
        let d: ed::Data = ed::Data::parse(ed::KINDS, ed::PLACEMENTS, &src).unwrap();
        let built: Vec<Gate> = build(&d).unwrap();
        let g: &Gate = built.iter().find(|x| x.id == 98).unwrap();
        assert_eq!(area_yaw(g), 0.75);
        let mut y_rot: Byml = map(vec![actor("Other", 1, [0.0; 3], [0.0; 3])], true);
        place(&mut y_rot, &[], g, &f).unwrap();
        let a_rot: &Node = actors(&y_rot).iter().find(|a| text(a, "Gyaml") == AREA).unwrap();
        assert_eq!(vec3(a_rot, "Rotate"), Some([0.0, 0.75, 0.0]));

        let wide: Gate = Gate { zone: Some((area_at(&G), area_size(&G), 2.0)), ..G };
        assert_eq!(area_yaw(&wide), 2.0);
        let mut y_wide: Byml = map(vec![actor("Other", 1, [0.0; 3], [0.0; 3])], true);
        place(&mut y_wide, &[], &wide, &f).unwrap();
        let a_wide: &Node = actors(&y_wide).iter().find(|a| text(a, "Gyaml") == AREA).unwrap();
        assert_eq!(vec3(a_wide, "Rotate"), Some(euler(0.0, 2.0)));
    }

    fn foe(kind: &str, h: u64, at: [f32; 3], flag: bool) -> Node {
        let mut a: Node = actor(kind, h, at, [0.0; 3]);
        if flag {
            a.set("Presence", Node::Map(vec![("FlagName".to_string(), Node::Str("F".to_string()))]));
        }
        a
    }

    fn map(acts: Vec<Node>, groups: bool) -> Byml {
        let mut root: Node = Node::Map(Vec::new());
        root.set("Actors", Node::Arr(acts));
        if groups {
            root.set("AiGroups", Node::Arr(vec![Node::Map(vec![("Hash".to_string(), Node::U64(u64::MAX))])]));
            root.set("FarDeleteGroups", Node::Arr(Vec::new()));
            root.set("SimultaneousGroups", Node::Arr(Vec::new()));
        }
        Byml { root, version: 7, big: false }
    }

    fn found_two() -> Found {
        let a: Node = foe("Enemy_X", 10, [3.0, 5.0, 9.0], false);
        let b: Node = foe("Enemy_X", 11, [4.0, 5.0, 9.0], false);
        Found { guards: vec![a, b], modes: vec![Mode::Trigger, Mode::Never], add: Vec::new(), ring: Vec::new() }
    }

    #[test]
    fn the_barrier_pieces_cover_every_wall_and_a_margin_on_each_side() {
        for g in gs().iter() {
            let mut total: usize = 0;
            for (a, b) in walls(g) {
                let ps: Vec<[f32; 3]> = wall_pieces(a, b, g.sink);
                let len: f32 = (b[0] - a[0]).hypot(b[2] - a[2]);
                assert_eq!(ps.len(), wall_count(a, b));
                total += ps.len();
                let d: [f32; 2] = [(b[0] - a[0]) / len, (b[2] - a[2]) / len];
                let along = |p: [f32; 3]| (p[0] - a[0]) * d[0] + (p[2] - a[2]) * d[1];
                let lo: f32 = ps.iter().map(|p| along(*p)).fold(f32::MAX, f32::min) - WIDTH / 2.0;
                let hi: f32 = ps.iter().map(|p| along(*p)).fold(f32::MIN, f32::max) + WIDTH / 2.0;
                assert!(lo <= -MARGIN + 1e-3 && hi >= len + MARGIN - 1e-3, "gate {}", g.id);
                assert!(ps.windows(2).all(|w| (dist(w[0], w[1]) - WIDTH).abs() < 1e-3));
                assert!(ps.iter().all(|p| (p[1] - (a[1].min(b[1]) - g.sink)).abs() < 1e-4));
            }
            assert_eq!(pieces(g).len(), total);
            assert_eq!(count(g), total);
        }
        assert_eq!(gs().iter().map(count).collect::<Vec<usize>>(), vec![2, 3, 2, 2, 3, 3, 2, 4, 3, 3, 6, 4, 2, 2, 2, 2, 14, 4, 4, 4, 3]);
    }

    #[test]
    fn the_field_barrier_sits_half_a_unit_lower_and_the_rest_do_not_move() {
        for g in gs().iter() {
            assert_eq!(g.sink, if g.id == 13 { 0.5 } else { 0.0 }, "gate {}", g.id);
        }
        let g: &Gate = gs().iter().find(|g| g.id == 13).unwrap();
        assert!(pieces(g).iter().all(|(p, _)| (p[1] - 135.03).abs() < 1e-3));
    }

    #[test]
    fn the_trigger_box_lies_wholly_on_the_guard_side_of_every_wall() {
        for g in gs().iter() {
            let h: [f32; 2] = area_half(g);
            let ctr: [f32; 2] = area_box(g).0;
            assert!(h[0] >= SMALLEST && h[1] >= SMALLEST && h[0] <= g.radius && h[1] <= g.radius, "gate {}", g.id);
            for (a, b) in walls(g) {
                let (n, d): ([f32; 2], f32) = wall_side(a, b, g.spot);
                assert!(d > 0.0, "gate {}", g.id);
                for sx in [-1.0f32, 1.0] {
                    for sz in [-1.0f32, 1.0] {
                        let c: [f32; 2] = [ctr[0] + sx * h[0], ctr[1] + sz * h[1]];
                        let side: f32 = n[0] * (c[0] - a[0]) + n[1] * (c[1] - a[2]);
                        assert!(side >= 2.5 + BARRIER_HALF - 1e-3, "gate {} corner {sx} {sz}", g.id);
                    }
                }
            }
        }
        let far: Gate = Gate { a: [0.0, 5.0, 0.0], b: [6.0, 5.0, 0.0], spot: [3.0, 5.0, 4.0], ..G };
        assert!(area_half(&far)[1] <= 3.0 + 1e-3);
        assert_eq!(area_half(&G), [RADIUS, 6.5]);
    }

    #[test]
    fn a_zone_s_room_is_its_nearest_corner_turned_as_the_game_turns_the_barrier_pieces() {
        for g in gs().iter() {
            let (c, h): ([f32; 2], [f32; 2]) = area_box(g);
            for (a, b) in walls(g) {
                let (n, _): ([f32; 2], f32) = wall_side(a, b, g.spot);
                let old: f32 = n[0] * (c[0] - a[0]) + n[1] * (c[1] - a[2]) - n[0].abs() * h[0] - n[1].abs() * h[1];
                assert_eq!(zone_room(a, b, g.spot, c, h, 0.0).to_bits(), old.to_bits(), "gate {}", g.id);
            }
        }
        let (a, b, spot): ([f32; 3], [f32; 3], [f32; 3]) = ([0.0, 5.0, 0.0], [6.0, 5.0, 3.0], [-1.0, 5.0, 9.0]);
        let (n, _): ([f32; 2], f32) = wall_side(a, b, spot);
        for yaw in [0.0f32, 0.3, -0.7, 1.2, 2.9, -2.2] {
            let (s, k): (f32, f32) = yaw.sin_cos();
            let (c, h): ([f32; 2], [f32; 2]) = ([1.0, 8.0], [3.0, 1.5]);
            let mut least: f32 = f32::MAX;
            for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let p: [f32; 2] = [c[0] + x * h[0] * k + z * h[1] * s, c[1] - x * h[0] * s + z * h[1] * k];
                least = least.min(n[0] * (p[0] - a[0]) + n[1] * (p[1] - a[2]));
            }
            assert!((zone_room(a, b, spot, c, h, yaw) - least).abs() < 1e-4, "yaw {yaw}");
        }
        let t: f32 = wall_yaw(a, b, spot);
        let m: [f32; 2] = [(a[0] + b[0]) / 2.0, (a[2] + b[2]) / 2.0];
        let half: [f32; 2] = [(b[0] - a[0]).hypot(b[2] - a[2]) / 2.0, 0.0];
        assert!(zone_room(a, b, spot, m, half, t).abs() < 1e-4);
        assert!(zone_room(a, b, spot, m, half, -t) < -1.0);
        assert!(zone_room(a, b, spot, [m[0] - n[0] * 5.0, m[1] - n[1] * 5.0], [1.0, 1.0], 0.0) < 0.0);
        assert!(is_clear(INSET) && !is_clear(INSET - 0.01));
    }

    #[test]
    fn the_room_gate_shuts_both_doors_on_one_guard_and_the_gerudo_gate_has_two_skeletons() {
        let room: &Gate = gs().iter().find(|g| g.id == 9).unwrap();
        assert_eq!(room.also.len(), 1);
        assert_eq!(room.new_kind, SKELETON_GUARD);
        assert!(room.more.is_empty());
        assert!(gs().iter().all(|g| g.id != 10));
        let ys: Byml = map(Vec::new(), true);
        let mut yd: Byml = map(Vec::new(), false);
        let f: Found = resolve(&ys, &mut yd, &[], room).unwrap().unwrap();
        assert_eq!(f.guards.len(), 1);
        let plan: Plan = names(room, &[SKELETON_GUARD.to_string()], &f.modes, &[]);
        assert_eq!(plan.counters.len(), count(room));
        let valley: &Gate = gs().iter().find(|g| g.id == 12).unwrap();
        assert_eq!(valley.new_kind, SKELETON_GUARD);
        let two: Found = resolve(&ys, &mut yd, &[], valley).unwrap().unwrap();
        assert_eq!(two.guards.len(), 2);
        assert!((dist(valley.spot, valley.more[0]) - 3.0).abs() < 0.1);
    }

    #[test]
    fn the_scrub_and_dodongo_gates_make_their_own_guard_and_leave_the_vanilla_ones_alone() {
        for id in [1u8, 2] {
            let g: &Gate = gs().iter().find(|g| g.id == id).unwrap();
            assert!(makes(g));
            let ys: Byml = map(vec![foe(g.new_kind, 1, g.spot, false)], true);
            let mut yd: Byml = map(vec![foe(g.new_kind, 2, g.spot, false)], false);
            let f: Found = resolve(&ys, &mut yd, &[], g).unwrap().unwrap();
            assert_eq!(f.modes, vec![Mode::Trigger]);
            assert_eq!(actors(&yd).len(), 1);
            assert!(f.guards.iter().all(|n| hash_of(n) != Some(1) && hash_of(n) != Some(2)));
        }
        assert_eq!(gs().iter().filter(|g| !makes(g)).map(|g| g.id).collect::<Vec<u8>>(), vec![6]);
        assert_eq!(gs()[0].new_kind, SCRUB_GUARD);
        assert_eq!(gs()[1].new_kind, DODONGO_GUARD);
    }

    #[test]
    fn the_barrier_runs_along_the_marked_wall() {
        let g: &Gate = &gs()[0];
        assert!(yaw(g).abs() < 1e-3);
        let (s, c): (f32, f32) = yaw(&G).sin_cos();
        assert!((c - 1.0).abs() < 1e-3 && s.abs() < 1e-3);
        let turned: Gate = Gate { a: [0.0, 0.0, 0.0], b: [0.0, 0.0, 4.0], ..G };
        let (s, c): (f32, f32) = yaw(&turned).sin_cos();
        assert!(c.abs() < 1e-3 && (s - 1.0).abs() < 1e-3);
    }

    #[test]
    fn the_gates_follow_the_forest_and_entrance_settings() {
        assert!(gs().iter().all(|g| active(g, false, false, Shuffle::Off)));
        assert!(gs().iter().all(|g| !active(g, false, false, Shuffle::Wide)));
        let kept: Vec<u8> = gs().iter().filter(|g| active(g, false, false, Shuffle::Dungeons)).map(|g| g.id).collect();
        assert_eq!(kept, vec![3, 4, 5, 7, 9, 11, 12, 13, 23]);
        assert!(gs().iter().filter(|g| (14..23).contains(&g.id)).all(|g| active(g, false, false, Shuffle::Off) && !active(g, false, false, Shuffle::Dungeons)));
        let closed: Vec<u8> = gs().iter().filter(|g| g.closed_forest_only).map(|g| g.id).collect();
        assert_eq!(closed, vec![6]);
        assert_eq!(gs().iter().filter(|g| active(g, true, false, Shuffle::Off)).count(), gs().len() - 1);
        assert_eq!(gs().iter().filter(|g| active(g, false, true, Shuffle::Off)).count(), gs().len() - 1);
        assert_eq!(Shuffle::from_setting("off"), Shuffle::Off);
        assert_eq!(Shuffle::from_setting("dungeons"), Shuffle::Dungeons);
        assert_eq!(Shuffle::from_setting("everything"), Shuffle::Wide);
        assert_eq!(Shuffle::from_setting("nonsense"), Shuffle::Wide);
        assert!(shuffle_note(Shuffle::Off).is_none());
        let n: String = shuffle_note(Shuffle::Dungeons).unwrap();
        assert!(n.contains("gate 6") && n.contains("gate 1)") && n.contains("gate 2)") && !n.contains("gate 9"), "{n}");
        assert!(shuffle_note(Shuffle::Wide).unwrap().contains("gate 9"));
    }

    fn side(a: [f32; 3], b: [f32; 3], p: [f64; 3]) -> bool {
        let dx: f64 = (b[0] - a[0]) as f64;
        let dz: f64 = (b[2] - a[2]) as f64;
        dx * (p[2] - a[2] as f64) - dz * (p[0] - a[0] as f64) > 0.0
    }

    #[test]
    fn a_gate_is_left_out_exactly_when_a_dungeon_door_lies_beyond_its_wall() {
        let j: crate::json::Json = crate::json::parse(crate::entr::data::CATALOG).unwrap();
        let mut beyond: Vec<u8> = Vec::new();
        for e in j.get("entrances").and_then(|v| v.as_arr()).unwrap() {
            if e.get("cat").and_then(|v| v.as_str()) != Some("dungeon") {
                continue;
            }
            let map: &str = e.get("map").and_then(|v| v.as_str()).unwrap();
            let pos: Vec<f64> = e.get("pos").and_then(|v| v.as_arr()).unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
            let p: [f64; 3] = [pos[0], pos[1], pos[2]];
            for g in gs().iter().filter(|g| g.map == map) {
                let guard: [f64; 3] = [g.spot[0] as f64, g.spot[1] as f64, g.spot[2] as f64];
                let mut walls: Vec<([f32; 3], [f32; 3])> = vec![(g.a, g.b)];
                walls.extend_from_slice(g.also);
                if walls.iter().any(|(a, b)| side(*a, *b, p) != side(*a, *b, guard)) {
                    beyond.push(g.id);
                }
            }
        }
        beyond.sort();
        beyond.dedup();
        assert_eq!(beyond, BEYOND_DUNGEON_DOOR.to_vec());
    }

    #[test]
    fn the_barrier_faces_the_guard_side_whatever_order_the_ends_were_marked_in() {
        for g in gs().iter() {
            assert!(faces_guards(g), "gate {}", g.id);
            let flipped: Gate = Gate { a: g.b, b: g.a, ..*g };
            assert!(faces_guards(&flipped), "gate {} flipped", g.id);
        }
    }

    #[test]
    fn the_trigger_area_is_a_box_round_the_guard_spot_and_the_arrival_point_is_outside_it() {
        for g in gs().iter() {
            let c: [f32; 3] = area_at(g);
            let s: [f32; 3] = area_size(g);
            assert!(c[0] - s[0] / 2.0 < g.spot[0] && g.spot[0] < c[0] + s[0] / 2.0, "gate {}", g.id);
            assert!(c[1] < g.spot[1] && g.spot[1] < c[1] + s[1], "gate {}", g.id);
            let m: [f32; 3] = mid(g);
            let far: [f32; 3] = approach(g, 13.0);
            assert!(dist([far[0], 0.0, far[2]], [m[0], 0.0, m[2]]) > dist([g.spot[0], 0.0, g.spot[2]], [m[0], 0.0, m[2]]), "gate {}", g.id);
            assert!(dist([far[0], 0.0, far[2]], [g.spot[0], 0.0, g.spot[2]]) > g.radius, "gate {}", g.id);
        }
    }

    #[test]
    fn guards_are_the_enemies_near_the_spot_flagged_ones_included_and_the_harmless_scrubs_left_out() {
        let acts: Vec<Node> = vec![
            foe("Enemy_X", 1, [3.0, 5.0, 12.0], false),
            foe("Enemy_X", 2, [3.0, 5.0, 30.0], false),
            foe("Enemy_X", 3, [3.0, 5.0, 11.0], true),
            foe("Enemy_Scrub_Mad_Leaf", 4, [3.0, 5.0, 10.0], false),
            foe("Enemy_Scrub_Business", 6, [3.0, 5.0, 10.0], false),
            foe("Rock", 5, [3.0, 5.0, 10.0], false),
        ];
        let y: Byml = map(acts, true);
        let got: Vec<u64> = near_guards(&y, G.spot).iter().filter_map(hash_of).collect();
        assert_eq!(got, vec![1, 3]);
    }

    #[test]
    fn guards_in_the_dynamic_map_move_to_the_static_one() {
        let ys: Byml = map(vec![foe("Enemy_X", 1, [3.0, 5.0, 12.0], false)], true);
        let mut yd: Byml = map(vec![foe("Enemy_X", 2, [3.0, 5.0, 8.0], false), foe("Enemy_X", 3, [60.0, 5.0, 8.0], false)], false);
        let old: Gate = Gate { new_kind: "", ..G };
        let f: Found = resolve(&ys, &mut yd, &[], &old).unwrap().unwrap();
        assert_eq!(f.modes, vec![Mode::Always, Mode::Always]);
        assert_eq!(f.guards.iter().filter_map(hash_of).collect::<Vec<u64>>(), vec![1, 2]);
        assert_eq!(f.add.iter().filter_map(hash_of).collect::<Vec<u64>>(), vec![2]);
        assert_eq!(actors(&yd).iter().filter_map(hash_of).collect::<Vec<u64>>(), vec![3]);
    }

    #[test]
    fn a_new_guard_is_added_where_none_stands_and_only_if_the_gate_names_a_kind() {
        let ys: Byml = map(vec![foe("Enemy_X", 1, [40.0, 5.0, 12.0], false)], true);
        let mut yd: Byml = map(Vec::new(), false);
        let f: Found = resolve(&ys, &mut yd, &[], &G).unwrap().unwrap();
        assert_eq!(f.guards.len(), 1);
        assert_eq!(f.modes, vec![Mode::Trigger]);
        assert_eq!(f.add, f.guards);
        assert_eq!(text(&f.guards[0], "Gyaml"), "Enemy_New");
        assert_eq!(vec3(&f.guards[0], "Translate"), Some(G.spot));
        let none: Gate = Gate { new_kind: "", ..G };
        assert_eq!(resolve(&ys, &mut yd, &[], &none).unwrap(), None);
    }

    #[test]
    fn an_existing_guard_that_a_vanilla_group_owns_is_never_created_a_second_time() {
        let mut ys: Byml = map(vec![foe("Enemy_X", 1, [3.0, 5.0, 12.0], false), foe("Enemy_X", 2, [4.0, 5.0, 12.0], false)], true);
        let mut r: Node = Node::Map(Vec::new());
        r.set("Reference", Node::U64(2));
        let mut grp: Node = Node::Map(Vec::new());
        grp.set("Hash", Node::U64(5));
        grp.set("References", Node::Arr(vec![r]));
        ys.root.get_mut("AiGroups").unwrap().as_arr_mut().unwrap().push(grp);
        let mut yd: Byml = map(Vec::new(), false);
        let old: Gate = Gate { new_kind: "", ..G };
        let f: Found = resolve(&ys, &mut yd, &[], &old).unwrap().unwrap();
        assert_eq!(f.guards.iter().filter_map(hash_of).collect::<Vec<u64>>(), vec![1, 2]);
        assert_eq!(f.modes, vec![Mode::Always, Mode::Never]);
        assert!(f.add.is_empty());
    }

    #[test]
    fn a_gate_that_makes_its_guards_makes_every_marked_one_and_leaves_vanilla_enemies_alone() {
        let ys: Byml = map(vec![foe("Enemy_Other", 1, [3.0, 5.0, 9.0], false)], true);
        let mut yd: Byml = map(Vec::new(), false);
        let two: Gate = Gate { more: &[[8.0, 5.0, 14.0]], ..G };
        let f: Found = resolve(&ys, &mut yd, &[], &two).unwrap().unwrap();
        assert_eq!(f.guards.len(), 2);
        assert_eq!(f.modes, vec![Mode::Trigger, Mode::Trigger]);
        assert_eq!(vec3(&f.guards[0], "Translate"), Some(two.spot));
        assert_eq!(vec3(&f.guards[1], "Translate"), Some([8.0, 5.0, 14.0]));
        assert!(f.guards.iter().all(|n| text(n, "Gyaml") == "Enemy_New"));
        assert_ne!(hash_of(&f.guards[0]), hash_of(&f.guards[1]));
        assert_eq!(f.add.len(), 2);
        let gate5: &Gate = gs().iter().find(|g| g.id == 5).unwrap();
        assert_eq!(gate5.more.len(), 1);
    }

    #[test]
    fn each_guard_gets_its_own_stack_of_barrier_pieces_and_one_graph_group() {
        let mut y: Byml = map(vec![actor("Other", 1, [0.0; 3], [0.0; 3])], true);
        let f: Found = found_two();
        let plan: Plan = place(&mut y, &[], &G, &f).unwrap();
        assert_eq!(plan, names(&G, &["Enemy_X".to_string(), "Enemy_X".to_string()], &f.modes, &[]));
        assert!(plan.module.starts_with("Logic/Module/Gimmick_EnemyGate_09/") && plan.graph.starts_with("Logic/Gimmick_EnemyGate_09_"));
        assert_eq!(plan.guards.len(), 2);
        assert_eq!(plan.counters.len(), 2 * count(&G));
        let acts: &[Node] = actors(&y);
        let bars: Vec<&Node> = acts.iter().filter(|a| text(a, "Gyaml") == BARRIER).collect();
        assert_eq!(bars.len(), plan.counters.len());
        assert_eq!(acts.len(), 2 + bars.len());
        let areas: Vec<&Node> = acts.iter().filter(|a| text(a, "Gyaml") == AREA).collect();
        assert_eq!(areas.len(), 1);
        assert_eq!(vec3(areas[0], "Translate"), Some(area_at(&G)));
        assert_eq!(vec3(areas[0], "Scale"), Some(area_size(&G)));
        assert_eq!(vec3(areas[0], "Rotate"), Some([0.0, 0.0, 0.0]));
        for (b, (j, _)) in bars.iter().zip(plan.counters.iter()) {
            let l: &Node = &b.get("Links").unwrap().as_arr().unwrap()[0];
            assert_eq!(l.get("Src"), b.get("Hash"));
            assert_eq!(l.get("Dst"), f.guards[*j].get("Hash"));
            assert_eq!(text(l, "Name"), "Reference");
            assert!(b.get("Presence").is_none());
        }
        let ps: Vec<([f32; 3], f32)> = pieces(&G);
        for (n, b) in bars.iter().enumerate() {
            assert_eq!(vec3(b, "Translate"), Some(ps[n % ps.len()].0));
        }
        let mut hs: Vec<u64> = acts.iter().filter_map(hash_of).collect();
        hs.extend(f.guards.iter().filter_map(hash_of));
        let all: usize = hs.len();
        hs.sort();
        hs.dedup();
        assert_eq!(hs.len(), all);
        let gs: &[Node] = y.root.get("AiGroups").unwrap().as_arr().unwrap();
        assert_eq!(gs.len(), 2);
        assert!(gs.windows(2).all(|w| hash_of(&w[0]) < hash_of(&w[1])));
        let g: &Node = gs.iter().find(|g| text(g, "Logic") == plan.module).unwrap();
        let rs: &[Node] = g.get("References").unwrap().as_arr().unwrap();
        let ids: Vec<String> = rs.iter().map(|r| text(r, "Id").to_string()).collect();
        let want: Vec<String> = plan.guards.iter().cloned().chain(std::iter::once(plan.area.clone())).chain(plan.counters.iter().map(|(_, c)| c.clone())).collect();
        assert_eq!(ids, want);
        for name in SHARED {
            assert_eq!(y.root.get(name).unwrap().as_arr().unwrap().len(), plan.counters.len() + plan.guards.len());
        }
        let back: Byml = Byml::parse(&y.write().unwrap()).unwrap();
        assert_eq!(back.root, y.root);
    }

    #[test]
    fn a_new_guard_is_appended_once_and_one_already_in_the_map_is_refused() {
        let mut y: Byml = map(vec![actor("Other", 1, [0.0; 3], [0.0; 3])], true);
        let n: Node = foe("Enemy_New", 77, G.spot, false);
        let f: Found = Found { guards: vec![n.clone()], modes: vec![Mode::Trigger], add: vec![n], ring: Vec::new() };
        place(&mut y, &[], &G, &f).unwrap();
        assert_eq!(actors(&y).iter().filter(|a| text(a, "Gyaml") == "Enemy_New").count(), 1);
        assert!(place(&mut y, &[], &Gate { id: 8, ..G }, &f).is_err());
    }

    #[test]
    fn names_stay_distinct_and_stable() {
        let a: String = id_for("Enemy_X", "s", &[]);
        assert_eq!(a, id_for("Enemy_X", "s", &[]));
        assert_ne!(a, id_for("Enemy_X", "s", &[a.clone()]));
        assert!(a.starts_with("Enemy_X_") && a.len() == "Enemy_X_".len() + 4);
        let p: Plan = names(&G, &["Enemy_X".to_string()], &[Mode::Trigger], &["Hand_X".to_string()]);
        let mut all: Vec<String> = p.guards.clone();
        all.extend(p.counters.iter().map(|(_, c)| c.clone()));
        all.push(p.area.clone());
        all.extend(p.hands.iter().cloned());
        let n: usize = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n);
    }

    fn dump() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn out_map(outs: &[Out], rf: &mut Romfs, path: &str) -> Byml {
        let o: &Out = outs.iter().find(|o| o.path == path).unwrap();
        Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap()
    }

    #[test]
    fn the_game_files_take_every_gate_and_the_graph_grows_to_match() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let outs: Vec<Out> = stage(&mut rf, &none, gs()).unwrap();
        let mut maps: Vec<&str> = gs().iter().map(|g| g.map).collect();
        maps.dedup();
        for map in maps {
            let mine: Vec<&Gate> = gs().iter().filter(|g| g.map == map).collect();
            let path: String = file(mine[0], "Static");
            let was: Byml = rf.read_byml(&path).unwrap();
            let now: Byml = out_map(&outs, &mut rf, &path);
            let count_of = |y: &Byml, k: &str| actors(y).iter().filter(|a| text(a, "Gyaml") == k).count();
            let old_groups: Vec<Option<u64>> = was.root.get("AiGroups").unwrap().as_arr().unwrap().iter().map(hash_of).collect();
            let gs: &[Node] = now.root.get("AiGroups").unwrap().as_arr().unwrap();
            assert!(gs.windows(2).all(|w| hash_of(&w[0]) < hash_of(&w[1])), "{map}");
            let added: Vec<&Node> = gs.iter().filter(|x| text(x, "Logic").starts_with("Logic/Module/Gimmick_EnemyGate_") && !old_groups.contains(&hash_of(x))).collect();
            assert_eq!(added.len(), mine.len(), "{map}");
            let mut bars: usize = 0;
            for grp in added {
                let ids: Vec<&str> = grp.get("References").unwrap().as_arr().unwrap().iter().map(|r| text(r, "Id")).collect();
                assert_eq!(ids.iter().filter(|i| i.starts_with("Area_")).count(), 1, "{map}");
                let guards: usize = ids.iter().filter(|i| i.starts_with("Enemy_")).count();
                let counters: usize = ids.iter().filter(|i| i.starts_with(BARRIER)).count();
                assert!(guards >= 1 && counters >= 1, "{map}");
                bars += counters;
            }
            assert_eq!(count_of(&now, BARRIER), count_of(&was, BARRIER) + bars, "{map}");
            assert_eq!(count_of(&now, AREA), count_of(&was, AREA) + mine.len(), "{map}");
            assert_eq!(&actors(&now)[..actors(&was).len()], actors(&was), "{map}: old actors untouched");
            let hs: Vec<u64> = actors(&now).iter().filter_map(hash_of).collect();
            let mut u: Vec<u64> = hs.clone();
            u.sort();
            u.dedup();
            assert_eq!(u.len(), hs.len(), "{map}");
            let back: Byml = Byml::parse(&now.write().unwrap()).unwrap();
            assert_eq!(back.root, now.root, "{map}");
        }
        assert!(outs.iter().any(|o| o.path == wake::PACK));
        let raw: Vec<u8> = rf.read(GRAPH).unwrap();
        let old: Ainb = Ainb::parse(&raw).unwrap();
        let graphs: Vec<&Out> = outs.iter().filter(|o| o.path.starts_with("Logic/Gimmick_EnemyGate_")).collect();
        assert_eq!(graphs.len(), gs().len());
        assert!(graphs.iter().all(|o| o.old == 0));
        assert!(!outs.iter().any(|o| o.path == GRAPH), "the shared vanilla graph is left alone");
        let mut paths: Vec<&str> = graphs.iter().map(|o| o.path.as_str()).collect();
        paths.sort();
        paths.dedup();
        assert_eq!(paths.len(), gs().len());
        for o in graphs {
            let a: Ainb = Ainb::parse(&o.z).unwrap();
            assert!(a.els.len() > old.els.len());
            assert!(audit(&a).is_empty());
            let and_create = |i: usize| -> bool {
                let c: crate::ainb::Input = a.input(BOOL, a.find_in(i, BOOL, CREATE).unwrap()).unwrap();
                c.src >= 0 && c.plug == 1 && (a.el_name(c.src as usize) == AND_NODE || a.el_name(c.src as usize) == SWORD_AND)
            };
            let counters: Vec<usize> = (0..a.els.len()).filter(|&i| a.prop_str(i, NAME).is_some_and(|n| n.starts_with(BARRIER))).collect();
            assert!(!counters.is_empty());
            for i in counters {
                let x: crate::ainb::Input = a.input(BOOL, a.find_in(i, BOOL, FINISH).unwrap()).unwrap();
                assert_eq!(x.plug, 0);
                assert!(a.prop_str(x.src as usize, NAME).is_some_and(|n| n.starts_with("Enemy_")));
                assert!(and_create(i));
            }
            let id: u8 = o.path["Logic/Gimmick_EnemyGate_".len()..][..2].parse().unwrap();
            let gate: &Gate = gs().iter().find(|g| g.id == id).unwrap();
            let swords: usize = (0..a.els.len()).filter(|&i| a.el_name(i) == SWORD_AND).count();
            assert_eq!(swords > 0, gate.map.ends_with("_Child"), "gate {id}: a child gate waits for the Kokiri Sword, an adult one does not");
            let foes: Vec<usize> = (0..a.els.len()).filter(|&i| a.el_name(i) == NODE && a.prop_str(i, NAME).is_some_and(|n| n.starts_with("Enemy_"))).collect();
            assert!(!foes.is_empty());
            for i in foes {
                let c: crate::ainb::Input = a.input(BOOL, a.find_in(i, BOOL, CREATE).unwrap()).unwrap();
                if makes(gate) {
                    assert!(and_create(i), "gate {id}: a new guard is created by the trigger that raises the barrier");
                } else if gate.map.ends_with("_Child") {
                    assert!(c.src >= 0 && !and_create(i), "gate {id}: an existing guard is created by the sword flag alone");
                } else {
                    assert!(c.src < 0, "gate {id}: an existing guard is not created by the trigger");
                }
            }
        }
        let mut table: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        for o in outs.iter().filter(|o| o.path.starts_with("Logic/Gimmick_EnemyGate_")) {
            assert!(table.get(&o.path).is_none());
            assert_eq!(crate::staging::grow_out(&mut rf, &mut table, o).unwrap(), 1);
            assert!(table.get(&o.path).is_some_and(|n| n as usize > o.new), "{}", o.path);
        }
        let again: Vec<Out> = stage(&mut rf, &none, gs()).unwrap();
        assert!(outs.iter().zip(again.iter()).all(|(x, y)| x.path == y.path && x.z == y.z));
    }

    #[test]
    fn the_barrier_class_and_the_guard_kind_exist_in_the_game() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        assert!(rf.read("Pack/Actor/Obj_EnemyCounter_A_08.pack.zs").is_ok());
        assert!(rf.read(&format!("Pack/Actor/{ZORA_GUARD}.pack.zs")).is_ok());
        for k in gs().iter().flat_map(|g| [g.new_kind, g.more_kind]).filter(|k| !k.is_empty() && *k != LEEVER_GUARD && *k != LEEVER_GIANT) {
            let o: &str = crate::custom_enemies::origin(k);
            assert!(rf.read(&format!("Pack/Actor/{o}.pack.zs")).is_ok(), "{k}");
        }
        let meadow: Byml = rf.read_byml(&file(&gs()[0], "Static")).unwrap();
        assert_eq!(actors(&meadow).iter().filter(|a| text(a, "Gyaml") == BARRIER).count(), 1);
    }

    #[test]
    fn a_dead_hand_gate_keeps_every_hand_well_inside_the_trigger_area() {
        for g in gs().iter().filter(|g| g.new_kind == HAND) {
            assert!(g.radius - RING >= 6.0, "gate {}", g.id);
        }
    }

    #[test]
    fn the_special_guards_are_always_new_and_come_with_their_pieces() {
        let ys: Byml = map(vec![foe("Enemy_ReDead", 1, [3.0, 5.0, 12.0], false)], true);
        let mut yd: Byml = map(Vec::new(), false);
        let hand: Gate = Gate { new_kind: HAND, ..G };
        let f: Found = resolve(&ys, &mut yd, &[], &hand).unwrap().unwrap();
        assert_eq!(f.guards.len(), 1);
        assert_eq!(text(&f.guards[0], "Gyaml"), HAND);
        assert_eq!(f.ring.len(), 4);
        assert_eq!(f.add.len(), 5);
        let knight: Gate = Gate { new_kind: KNIGHT, ..G };
        let k: Found = resolve(&ys, &mut yd, &[], &knight).unwrap().unwrap();
        assert_eq!(text(&k.guards[0], "Gyaml"), KNIGHT);
        assert!(k.guards[0].get("Dynamic").unwrap().get(wake::KEY).is_some());
        let mut y: Byml = map(Vec::new(), true);
        let plan: Plan = place(&mut y, &[], &hand, &f).unwrap();
        assert_eq!(plan.hands.len(), 4);
        assert_eq!(y.root.get("SimultaneousGroups").unwrap().as_arr().unwrap().len(), 1 + count(&G) + 1);
    }

    #[test]
    fn the_twentieth_of_november_gates_make_the_marked_guards_for_the_ages_asked() {
        let want: [(u8, &str, &str, usize); 9] = [
            (14, "DeathMountainCrater_Adult", DODONGO_GUARD, 1),
            (15, "DeathMountainTrail_Child", DODONGO_GUARD, 1),
            (16, "DeathMountainTrail_Adult", DODONGO_GUARD, 4),
            (17, "Graveyard_Child", POE_GUARD, 3),
            (18, "Graveyard_Adult", POE_GUARD, 3),
            (19, "HyruleField_Child", ZORA_GUARD, 3),
            (20, "HyruleField_Child", SKELETON_GUARD, 3),
            (21, "HyruleField_Child", LIKELIKE_GUARD, 1),
            (22, "HyruleField_Adult", LIKELIKE_GUARD, 1),
        ];
        let ys: Byml = map(Vec::new(), true);
        let mut yd: Byml = map(Vec::new(), false);
        for (id, m, kind, n) in want {
            let g: &Gate = gs().iter().find(|g| g.id == id).unwrap();
            assert_eq!(g.map, m, "gate {id}");
            assert!(!g.closed_forest_only, "gate {id}");
            assert_eq!(g.held, !traced(&ed::data().unwrap().gates[&format!("extra/gate_{id:02}")]), "gate {id}");
            let f: Found = resolve(&ys, &mut yd, &[], g).unwrap().unwrap();
            assert_eq!(f.guards.len(), n, "gate {id}");
            assert_eq!(text(&f.guards[0], "Gyaml"), kind, "gate {id}");
            let rest: &str = if g.more_kind.is_empty() { kind } else { g.more_kind };
            assert!(f.guards[1..].iter().all(|x| text(x, "Gyaml") == rest), "gate {id}");
            assert!(f.modes.iter().all(|x| *x == Mode::Trigger), "gate {id}");
            assert_eq!(f.add.len(), n + g.loose.len(), "gate {id}");
            assert_eq!(g.loose.len(), if id >= 21 { 4 } else { 0 }, "gate {id}");
            assert!(f.guards[0].get("Scale").is_none(), "gate {id}");
            assert!(f.guards[1..].iter().all(|x| x.get("Scale").is_none()), "gate {id}");
        }
        assert!(gs().iter().all(|g| g.scale == 1.0 && g.more_kind.is_empty()));
        for (c, a) in [(15u8, 16u8), (17, 18), (21, 22)] {
            let x: &Gate = gs().iter().find(|g| g.id == c).unwrap();
            let y: &Gate = gs().iter().find(|g| g.id == a).unwrap();
            assert!(x.map.ends_with("_Child") && y.map.ends_with("_Adult"));
            assert!(dist(x.a, y.a) < 0.5 && dist(x.b, y.b) < 0.5 && dist(x.spot, y.spot) < 1.0, "gates {c} and {a}");
            assert_eq!(x.name, y.name);
        }
    }

    #[test]
    fn the_ganon_castle_gate_puts_dark_link_in_the_first_round_room_and_the_lake_and_ranch_gates_use_their_new_kinds() {
        let g: &Gate = gs().iter().find(|g| g.id == 23).unwrap();
        assert_eq!(g.map, "InsideGanonCastle");
        assert_eq!(g.new_kind, DARKLINK_GUARD);
        assert!(g.more.is_empty() && g.also.is_empty() && !g.closed_forest_only);
        assert!(file(g, "Static").ends_with("InsideGanonCastle/InsideGanonCastle_Static.bcett.byml.zs"));
        assert!(faces_guards(g));
        assert!(clear(g, [area_box(g).0[0], area_box(g).0[1]], area_box(g).1));
        let ys: Byml = map(Vec::new(), true);
        let mut yd: Byml = map(Vec::new(), false);
        let f: Found = resolve(&ys, &mut yd, &[], g).unwrap().unwrap();
        assert_eq!(f.guards.len(), 1);
        assert_eq!(text(&f.guards[0], "Gyaml"), "Enemy_C_DarkLink");
        let ranch: &Gate = gs().iter().find(|g| g.id == 20).unwrap();
        assert_eq!((ranch.new_kind, ranch.more.len()), (SKELETON_GUARD, 2));
        for id in [21u8, 22] {
            let lake: &Gate = gs().iter().find(|g| g.id == id).unwrap();
            assert_eq!((lake.new_kind, lake.more.len(), lake.loose.len()), (LIKELIKE_GUARD, 0, 4));
        }
        assert_eq!(gs().iter().find(|g| g.id == 9).unwrap().new_kind, SKELETON_GUARD);
    }

    #[test]
    fn the_ganon_castle_gate_guard_is_the_dark_link_copy_the_enemy_data_places() {
        let d: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        let g: &Gate = gs().iter().find(|g| g.id == 23).unwrap();
        let p: &crate::enemy_rando::data::Placement = d.placement("extra/gate/23/0").unwrap();
        assert_eq!(p.kind, g.new_kind);
        assert!(d.can_be_hand_placed(g.new_kind));
        assert_eq!(g.new_kind, crate::custom_enemies::darklink::CLASS);
    }

    #[test]
    fn every_gate_guard_stands_on_the_navmesh_floor_with_clearance() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut bad: Vec<String> = Vec::new();
        for g in gs().iter().filter(|g| makes(g)) {
            let Some(ground) = crate::difficulty::ground::load(&mut rf, g.map).unwrap() else {
                continue;
            };
            for (j, p) in std::iter::once(g.spot).chain(g.more.iter().copied()).enumerate() {
                let kind: &str = if j == 0 || g.more_kind.is_empty() { g.new_kind } else { g.more_kind };
                let flies: bool = kind == KEESE_GUARD || kind == POE_GUARD;
                let (up, down): (f32, f32) = if flies { (1.0, 10.0) } else { (0.6, 0.6) };
                match ground.floor_near(p[0], p[1], p[2], up, down) {
                    None => bad.push(format!("gate {} {:?} {kind}: no navmesh floor, floors here {:?}", g.id, p, ground.floors(p[0], p[2]).iter().map(|f| f.0).collect::<Vec<f32>>())),
                    Some((_, face)) => {
                        let c: f32 = ground.clear(p);
                        if !flies && c < 1.0 {
                            bad.push(format!("gate {} {:?} {kind}: {c:.2} from a wall (face {face})", g.id, p));
                        }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    const NEAR: f32 = 12.0;
    const DROP: f32 = 3.6;
    const JUMP: f32 = 4.1;
    const STEP: f32 = 0.8;
    const CELL: f32 = 0.5;
    const REACH: f32 = 140.0;
    const CLOSED: [u8; 1] = [14];
    const WEST_ROCKS: (f32, f32) = (-19.9, -33.0);

    fn seg_dist(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
        let d: [f32; 2] = [b[0] - a[0], b[1] - a[1]];
        let l: f32 = (d[0] * d[0] + d[1] * d[1]).max(1e-9);
        let t: f32 = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0.0, 1.0);
        (p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1])
    }

    fn blocked(x: f32, y: f32, z: f32, g: &Gate) -> bool {
        (matches!(g.id, 15 | 16) && x < WEST_ROCKS.0 && z > WEST_ROCKS.1)
            || walls(g).into_iter().any(|(a, b)| {
                let len: f32 = (b[0] - a[0]).hypot(b[2] - a[2]);
                let d: [f32; 2] = [(b[0] - a[0]) / len, (b[2] - a[2]) / len];
                let (p, q): ([f32; 2], [f32; 2]) = ([a[0] - d[0] * MARGIN, a[2] - d[1] * MARGIN], [b[0] + d[0] * MARGIN, b[2] + d[1] * MARGIN]);
                (y - a[1].min(b[1])).abs() < 3.5 && seg_dist([x, z], p, q) < BARRIER_HALF
            })
    }

    fn lower(ground: &crate::difficulty::ground::Ground, x: f32, z: f32, from: f32, down: f32) -> Option<f32> {
        ground.floors(x, z).into_iter().map(|f| f.0).filter(|y| *y <= from && *y >= from - down).fold(None, |m: Option<f32>, y| Some(m.map_or(y, |m| m.max(y))))
    }

    fn leaks(rf: &mut Romfs, g: &Gate) -> Option<Vec<[f32; 3]>> {
        let ground = crate::difficulty::ground::load(rf, g.map).unwrap()?;
        if ground.tiles {
            return None;
        }
        let start: (f32, u32) = ground.floor_near(g.spot[0], g.spot[1], g.spot[2], 0.6, 0.6)?;
        let c: [f32; 3] = mid(g);
        let key = |x: f32, z: f32, y: f32| ((x / CELL).round() as i32, (z / CELL).round() as i32, (y * 2.0).round() as i32);
        let mut seen: std::collections::BTreeSet<(i32, i32, i32)> = std::collections::BTreeSet::new();
        let mut todo: Vec<[f32; 3]> = vec![[g.spot[0], start.0, g.spot[2]]];
        seen.insert(key(g.spot[0], g.spot[2], start.0));
        let mut out: Vec<[f32; 3]> = Vec::new();
        while let Some(p) = todo.pop() {
            for (dx, dz) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                let mut found: Option<(f32, f32, f32)> = None;
                for k in 1..=(JUMP * 2.0 / dx.hypot(dz)) as usize {
                    let (x, z): (f32, f32) = (p[0] + dx * CELL * k as f32, p[2] + dz * CELL * k as f32);
                    if blocked(x, p[1], z, g) {
                        break;
                    }
                    let hit: Option<f32> = if k == 1 { lower(&ground, x, z, p[1] + STEP, DROP + STEP) } else { lower(&ground, x, z, p[1] - 0.3, DROP) };
                    if let Some(y) = hit {
                        found = Some((x, y, z));
                        break;
                    }
                    if k == 1 && ground.floors(x, z).iter().any(|f| f.0 > p[1] + STEP && f.0 < p[1] + 8.0) {
                        break;
                    }
                }
                let Some((x, y, z)) = found else {
                    continue;
                };
                if (x - c[0]).hypot(z - c[2]) > REACH || blocked(x, y, z, g) || !seen.insert(key(x, z, y)) {
                    continue;
                }
                todo.push([x, y, z]);
                for (a, b) in walls(g) {
                    let (n, _): ([f32; 2], f32) = wall_side(a, b, g.spot);
                    let side: f32 = n[0] * (x - a[0]) + n[1] * (z - a[2]);
                    if side < -2.0 && (y - a[1].min(b[1])).abs() < 6.0 && seg_dist([x, z], [a[0], a[2]], [b[0], b[2]]) < NEAR {
                        out.push([x, y, z]);
                    }
                }
            }
        }
        Some(out)
    }

    #[test]
    fn the_barrier_cuts_the_floor_so_a_walker_on_the_guard_side_cannot_reach_the_far_side() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut bad: Vec<String> = Vec::new();
        let mut checked: Vec<u8> = Vec::new();
        for g in gs().iter().filter(|g| makes(g)) {
            let Some(l) = leaks(&mut rf, g) else {
                continue;
            };
            checked.push(g.id);
            if !l.is_empty() && CLOSED.contains(&g.id) {
                bad.push(format!("gate {}: {} floor points past the wall are reachable, first at {:?}", g.id, l.len(), l[0]));
            }
        }
        assert!(CLOSED.iter().all(|id| checked.contains(id)), "{checked:?}");
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn the_trail_guards_and_walls_keep_well_clear_of_the_goron_city_loading_zone() {
        let zone: [f32; 3] = [-1.65, 120.17, -26.12];
        for g in gs().iter().filter(|g| matches!(g.id, 15 | 16)) {
            for p in std::iter::once(g.spot).chain(g.more.iter().copied()) {
                assert!(dist(p, zone) >= 8.0, "gate {} guard {:?}", g.id, p);
            }
            for (a, b) in walls(g) {
                let reach: f32 = MARGIN + BARRIER_HALF;
                let d: f32 = seg_dist([zone[0], zone[2]], [a[0], a[2]], [b[0], b[2]]);
                assert!(d - reach >= 8.0, "gate {} wall {d}", g.id);
            }
        }
    }

    #[test]
    fn enemy_gate_barriers_require_the_guard_soul_flag_when_enemy_souls_is_on() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let g20: Gate = *gs().iter().find(|g| g.id == 20).unwrap();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let (off, _): (Vec<Out>, Vec<Pt>) = stage_with_souls(&mut rf, &none, &[g20], &Map::new(), false).unwrap();
        let (on, _): (Vec<Out>, Vec<Pt>) = stage_with_souls(&mut rf, &none, &[g20], &Map::new(), true).unwrap();
        let g_off: &Out = off.iter().find(|o| o.path.ends_with(".logic.module.ainb")).unwrap();
        let g_on: &Out = on.iter().find(|o| o.path.ends_with(".logic.module.ainb")).unwrap();
        let a_off: Ainb = Ainb::parse(&g_off.z).unwrap();
        let a_on: Ainb = Ainb::parse(&g_on.z).unwrap();
        assert!(audit(&a_on).is_empty(), "{:?}", audit(&a_on));
        let raw_off: String = String::from_utf8_lossy(&g_off.z).into_owned();
        let raw_on: String = String::from_utf8_lossy(&g_on.z).into_owned();
        assert!(!raw_off.contains("Ootrr_EnemySoul_Stalfos"));
        assert!(raw_on.contains("Ootrr_EnemySoul_Stalfos"));
        assert_eq!(a_on.els.len(), a_off.els.len() + 6);
        assert!(!off.iter().any(|o| o.path == BARRIER_PACK || o.path == SOUL_PACK));
        assert!(!on.iter().any(|o| o.path == BARRIER_PACK));
        let soul_pack: &Out = on.iter().find(|o| o.path == SOUL_PACK).unwrap();
        let soul_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&soul_pack.z).unwrap()).unwrap();
        assert!(soul_es.iter().any(|e| e.name == SOUL_AI));
        assert!(soul_es.iter().any(|e| e.name == SOUL_AI_INFO));
        assert!(soul_es.iter().any(|e| e.name == SOUL_PARAM));
        assert!(!soul_es.iter().any(|e| e.name == COUNTER_AI || e.name == COUNTER_AI_INFO));
        let soul_ai: Ainb = Ainb::parse(&sarc::get(&soul_es, SOUL_AI).unwrap().data).unwrap();
        assert!(audit(&soul_ai).is_empty(), "{:?}", audit(&soul_ai));
        assert_eq!(soul_ai.pool.get(u32::from_le_bytes(soul_ai.hdr[8..12].try_into().unwrap())), Some(SOUL_AI_TITLE));
        let map_on: &Out = on.iter().find(|o| o.path == file(&g20, "Static")).unwrap();
        let map_byml: Byml = Byml::parse(&rf.zs.decompress(&map_on.z).unwrap()).unwrap();
        assert!(actors(&map_byml).iter().any(|n| text(n, "Gyaml") == SOUL_BARRIER));
        assert!(!actors(&map_byml).iter().any(|n| text(n, "Gyaml") == BARRIER));
        let info_out: &Out = on.iter().find(|o| o.path == ACTOR_INFO).unwrap();
        let game_out: &Out = on.iter().find(|o| o.path == GAME_ACTOR_INFO).unwrap();
        let tag_out: &Out = on.iter().find(|o| o.path == TAG).unwrap();
        let info_y: Byml = Byml::parse(&rf.zs.decompress(&info_out.z).unwrap()).unwrap();
        let game_y: Byml = Byml::parse(&rf.zs.decompress(&game_out.z).unwrap()).unwrap();
        let tag_t: Table = Table::parse(&rf.zs.decompress(&tag_out.z).unwrap()).unwrap();
        assert!(crate::pickup_pack::rows::find(&info_y, SOUL_BARRIER).is_some());
        assert!(crate::pickup_pack::rows::find(&game_y, SOUL_BARRIER).is_some());
        assert!(!tag_t.tags_of(SOUL_BARRIER).is_empty());
        let mut rst: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        for o in &on {
            crate::staging::grow_out(&mut rf, &mut rst, o).unwrap();
        }
        assert!(rst.get(SOUL_PACK).is_some());
        assert!(rst.get(SOUL_AI).is_some());
        assert!(rst.get(SOUL_AI_INFO).is_some());
        assert!(rst.get(SOUL_PARAM).is_some());
    }
}
