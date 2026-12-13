use std::collections::{BTreeMap as BM, BTreeSet as BS};

use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Case, Cont, Event, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::entr::layout::Layout;
use crate::entr::logic::{have, keeps, keys_fit, reach as reach_goal, Have};
use crate::entr::pools::find;
use crate::error::{Error as E, Res};
use crate::rng::Rng;
use crate::romfs::Romfs;
use crate::rules::{Node as Rn, Rule};
use crate::settings::Settings;
use crate::slice::edit::Edited;
use crate::staging::Out;
use crate::start_state::{query_slot, slot};
use crate::world::{ExitId, LocId, Placement, RegionId, World};
use crate::logic_items::ItemId;

pub mod arena;

pub const SETTING: &str = "boss_shuffle";
pub const NUM: u16 = 217;
pub const OFF: &str = "off";
pub const AGE: &str = "age_restricted";
pub const FULL: &str = "full";
pub const KEY: &str = "Boss Door ";
pub const FROM: &str = "OOTRR_BossFrom";
pub const PREFIX: &str = "OOTRRBossShuffle";
pub const FLOW: &str = "Common_Dungeon_OpenShutterMove";
pub const ENTRIES: [&str; 2] = ["UnlockMoveToBoss", "PlaceHand_and_OpenBoss"];
const CURRENT: &str = "Sequence_CurrentBanc";
const BOSS_EVENT: &str = "Common_Dungeon_OpenShutterMoveToPlusZ_Boss";
const BOSS_CHAIN: &str = "Common_Dungeon_OpenDoorChainLockMoveToPlusZ_Boss";
const PLAIN_EVENT: &str = "Common_Dungeon_OpenShutterMoveToPlusZ";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Age,
    Full,
}

pub fn read(s: &Settings) -> Res<Mode> {
    match s.text(SETTING).unwrap_or(OFF) {
        OFF => Ok(Mode::Off),
        AGE => Ok(Mode::Age),
        FULL => Ok(Mode::Full),
        v => Err(E::Msg(format!("{SETTING} has no choice {v}"))),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub pos: [f32; 3],
    pub yaw: f32,
}

const fn at(x: f32, y: f32, z: f32, yaw: f32) -> Spot {
    Spot { pos: [x, y, z], yaw }
}

#[derive(Clone, Copy, Debug)]
pub struct Boss {
    pub dungeon: &'static str,
    pub map: &'static str,
    pub name: &'static str,
    pub room: &'static str,
    pub before: &'static [&'static str],
    pub child: bool,
    pub land: Spot,
    pub out: Spot,
    pub back: bool,
    pub gate_inside: bool,
}

pub const BOSSES: [Boss; 8] = [
    Boss {
        dungeon: "Deku Tree",
        map: "InsideTheDekuTree",
        name: "Queen Gohma",
        room: "Queen Gohma Boss Room",
        before: &["Deku Tree Before Boss"],
        child: true,
        land: at(-29.0, 52.98, 50.59, 0.0),
        out: at(-29.0, 53.0, 43.6, 180.0),
        back: true,
        gate_inside: false,
    },
    Boss {
        dungeon: "Dodongos Cavern",
        map: "DodongoCavern",
        name: "King Dodongo",
        room: "King Dodongo Boss Room",
        before: &["Dodongos Cavern Before Boss"],
        child: true,
        land: at(14.31, 92.41, -77.93, 90.0),
        out: at(7.3, 92.4, -77.94, -90.0),
        back: true,
        gate_inside: false,
    },
    Boss {
        dungeon: "Jabu Jabus Belly",
        map: "InsideJabuJabuBelly",
        name: "Barinade",
        room: "Barinade Boss Room",
        before: &["Jabu Jabus Belly Before Boss"],
        child: true,
        land: at(41.83, 99.31, -68.91, 159.6),
        out: at(39.39, 99.56, -62.34, -20.4),
        back: true,
        gate_inside: true,
    },
    Boss {
        dungeon: "Forest Temple",
        map: "ForestTemple",
        name: "Phantom Ganon",
        room: "Phantom Ganon Boss Room",
        before: &["Forest Temple Before Boss"],
        child: false,
        land: at(-0.04, 59.53, -44.86, 180.0),
        out: at(-0.04, 59.53, -37.86, 0.0),
        back: false,
        gate_inside: false,
    },
    Boss {
        dungeon: "Fire Temple",
        map: "FireTemple",
        name: "Volvagia",
        room: "Volvagia Boss Room",
        before: &["Fire Temple Before Boss", "Fire Temple Near Boss"],
        child: false,
        land: at(-43.02, 104.56, 0.0, -90.0),
        out: at(-36.0, 105.0, 0.0, 90.0),
        back: false,
        gate_inside: false,
    },
    Boss {
        dungeon: "Water Temple",
        map: "WaterTemple",
        name: "Morpha",
        room: "Morpha Boss Room",
        before: &["Water Temple Before Boss"],
        child: false,
        land: at(-4.5, 131.36, -75.18, 180.0),
        out: at(-4.5, 131.36, -68.18, 0.0),
        back: false,
        gate_inside: false,
    },
    Boss {
        dungeon: "Shadow Temple",
        map: "ShadowTemple",
        name: "Bongo Bongo",
        room: "Bongo Bongo Boss Room",
        before: &["Shadow Temple Before Boss"],
        child: false,
        land: at(-138.51, 42.01, 21.05, 0.0),
        out: at(-138.51, 42.0, 16.05, 180.0),
        back: false,
        gate_inside: false,
    },
    Boss {
        dungeon: "Spirit Temple",
        map: "SpiritTemple",
        name: "Twinrova",
        room: "Twinrova Boss Room",
        before: &["Spirit Temple Before Boss"],
        child: false,
        land: at(0.0, 135.0, -123.3, 180.0),
        out: at(0.0, 135.0, -116.3, 0.0),
        back: false,
        gate_inside: false,
    },
];
pub const DOOR_EDITS: [(&str, &str, u64, &str, &str, &str); 9] = [
    ("Deku Tree", "Banc/InsideTheDekuTree/InsideTheDekuTree_Static.bcett.byml.zs", 2271429267365535837, "ShutterEvent", "", BOSS_EVENT),
    ("Dodongos Cavern", "Banc/DodongoCavern/DodongoCavern_Static.bcett.byml.zs", 16871561526373450485, "ShutterEvent", "", BOSS_EVENT),
    ("Jabu Jabus Belly", "Banc/InsideJabuJabuBelly/InsideJabuJabuBelly_Static.bcett.byml.zs", 16960089353963703273, "NomralEvent", "Common_Dungeon_OpenShutterMoveToPlusZ_JabuJabu", BOSS_EVENT),
    ("Jabu Jabus Belly", "Banc/InsideJabuJabuBelly/InsideJabuJabuBelly_Static.bcett.byml.zs", 16960089353963703273, "ShutterEvent", "Common_Dungeon_OpenShutterWithLockMoveToPlusZ_JabuJabu", BOSS_EVENT),
    ("Spirit Temple", "Banc/SpiritTemple/SpiritTemple_Static.bcett.byml.zs", 8544696912463075599, "NomralEvent", "", BOSS_EVENT),
    ("Spirit Temple", "Banc/SpiritTemple/SpiritTemple_Static.bcett.byml.zs", 8544696912463075599, "ShutterEvent", PLAIN_EVENT, BOSS_EVENT),
    ("Spirit Temple", "Banc/SpiritTemple/SpiritTemple_Static.bcett.byml.zs", 8544696912463075599, "OpenChainShutterEvent", "Common_Dungeon_OpenDoorChainLockMoveToPlusZ", BOSS_CHAIN),
    ("Spirit Temple", "Banc/SpiritTemple/SpiritTemple_Static.bcett.byml.zs", 16853997340662105473, "NomralEvent", BOSS_EVENT, PLAIN_EVENT),
    ("Spirit Temple", "Banc/SpiritTemple/SpiritTemple_Static.bcett.byml.zs", 16853997340662105473, "ShutterEvent", BOSS_EVENT, PLAIN_EVENT),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pairing {
    pub to: [usize; 8],
}

impl Pairing {
    pub fn vanilla() -> Pairing {
        Pairing { to: [0, 1, 2, 3, 4, 5, 6, 7] }
    }

    pub fn moved(&self) -> bool {
        self.to.iter().enumerate().any(|(i, t)| i != *t)
    }

    pub fn from(&self, b: usize) -> usize {
        self.to.iter().position(|t| *t == b).unwrap_or(b)
    }

    pub fn check(&self) -> Res<()> {
        let set: BS<usize> = self.to.iter().copied().collect();
        if set.len() != 8 || set.iter().any(|x| *x >= 8) {
            return Err(E::Format("the boss door pairing does not use every boss exactly once"));
        }
        Ok(())
    }

    pub fn to_map(&self) -> BM<String, String> {
        self.to.iter().enumerate().map(|(i, t)| (format!("{KEY}{}", BOSSES[i].dungeon), BOSSES[*t].dungeon.to_string())).collect()
    }

    pub fn from_map(m: &BM<String, String>) -> Res<Option<Pairing>> {
        let mut to: [Option<usize>; 8] = [None; 8];
        let mut any: bool = false;
        for (k, v) in m {
            let Some(door) = k.strip_prefix(KEY) else { continue };
            any = true;
            let i: usize = index(door).ok_or_else(|| E::Msg(format!("seed file: {door} has no boss door this build knows")))?;
            let t: usize = index(v).ok_or_else(|| E::Msg(format!("seed file: {v} has no boss this build knows")))?;
            to[i] = Some(t);
        }
        if !any {
            return Ok(None);
        }
        let p: Pairing = Pairing { to: std::array::from_fn(|i| to[i].unwrap_or(i)) };
        p.check()?;
        Ok(Some(p))
    }
}

pub fn index(dungeon: &str) -> Option<usize> {
    BOSSES.iter().position(|b| b.dungeon.eq_ignore_ascii_case(dungeon))
}

pub fn note(p: &Pairing) -> String {
    let rows: Vec<String> = (0..8).filter(|i| p.to[*i] != *i).map(|i| format!("{} -> {}", BOSSES[i].dungeon, BOSSES[p.to[i]].name)).collect();
    format!("Boss Shuffle: the boss doors lead to other bosses ({}). Each blue warp, and Return with Navi in a boss room, take Link back to the dungeon whose door he came through.", rows.join(", "))
}

#[derive(Clone, Debug)]
struct Orig {
    exit: ExitId,
    to: RegionId,
    rule: Rule,
}

#[derive(Clone, Debug)]
pub struct Wires {
    door: Vec<Vec<Orig>>,
    back: Vec<Option<Orig>>,
    room: Vec<RegionId>,
    before: Vec<RegionId>,
    warp: Vec<Orig>,
    land: Vec<RegionId>,
    /// The event that the dungeon of each boss door is done, held by the blue warp of the boss
    /// behind that door (the game ends the door's dungeon there, crate::entr::blue_warp).
    cleared: Vec<LocId>,
    warp_room: Vec<RegionId>,
    /// The Lake Hylia way into the Water Temple and the Iron Boots: when Morpha is not behind the
    /// Water Temple's boss door, that way also needs the boots (WATER_ENTRY).
    water: Option<(Orig, ItemId)>,
}

/// The exit whose rule tightens to the Iron Boots route when Morpha has moved.
pub const WATER_ENTRY: &str = "Lake Hylia -> Water Temple Lobby";

/// The logic event that the dungeon behind a boss door is done.
pub fn cleared(dungeon: &str) -> String {
    format!("{dungeon} Cleared")
}

fn move_loc(w: &mut World, l: LocId, to: RegionId) {
    let from: RegionId = w.locs[l].region;
    if from == to {
        return;
    }
    w.regions[from].locations.retain(|x| *x != l);
    w.regions[to].locations.push(l);
    w.locs[l].region = to;
}

fn orig(w: &World, e: ExitId) -> Orig {
    Orig { exit: e, to: w.exits[e].to, rule: w.exits[e].rule.clone() }
}

fn put(w: &mut World, o: &Orig) {
    w.exits[o.exit].to = o.to;
    w.exits[o.exit].rule = o.rule.clone();
}

pub fn wires(w: &World) -> Res<Wires> {
    let ex: crate::entr::logic::Wires = crate::entr::logic::wires(w)?;
    let region = |n: &str| w.region(n).ok_or_else(|| E::Msg(format!("boss shuffle: the logic has no region {n}")));
    let mut out: Wires = Wires { door: Vec::new(), back: Vec::new(), room: Vec::new(), before: Vec::new(), warp: Vec::new(), land: ex.land.clone(), cleared: Vec::new(), warp_room: Vec::new(), water: None };
    for b in BOSSES {
        let room: RegionId = region(b.room)?;
        let mut doors: Vec<Orig> = Vec::new();
        for n in b.before {
            let r: RegionId = region(n)?;
            doors.extend(w.regions[r].exits.iter().filter(|e| w.exits[**e].to == room).map(|e| orig(w, *e)));
        }
        if doors.is_empty() {
            return Err(E::Msg(format!("boss shuffle: no exit leads into {}", b.room)));
        }
        let back: Option<Orig> = w.regions[room].exits.iter().copied().find(|e| !w.regions[w.exits[*e].to].name.contains("Blue Warp")).map(|e| orig(w, e));
        out.door.push(doors);
        out.back.push(back);
        out.room.push(room);
        out.before.push(region(b.before[0])?);
    }
    for b in BOSSES {
        let d: usize = find(b.dungeon).ok_or(E::Format("boss shuffle: a boss dungeon is not in the entrance pool"))?;
        let e: ExitId = ex.warp.iter().find(|(x, _)| *x == d).map(|x| x.1).ok_or_else(|| E::Msg(format!("boss shuffle: {} has no blue warp exit", b.name)))?;
        out.warp.push(orig(w, e));
        let room: RegionId = w.exits[e].from;
        let want: String = format!("{} from {}", cleared(b.dungeon), w.regions[room].name);
        let l: LocId = w.locs.iter().position(|l| l.name == want && l.event.is_some()).ok_or_else(|| E::Msg(format!("boss shuffle: the logic has no event {want}")))?;
        out.cleared.push(l);
        out.warp_room.push(room);
    }
    let entry: Option<ExitId> = w.exits.iter().position(|e| e.name == WATER_ENTRY);
    let boots: Option<ItemId> = w.item("Iron_Boots").or_else(|| w.item("Iron Boots"));
    out.water = entry.zip(boots).map(|(e, b)| (orig(w, e), b));
    Ok(out)
}

fn and(a: &Rule, b: &Rule) -> Rule {
    if a.always {
        return b.clone();
    }
    if b.always {
        return a.clone();
    }
    Rule::new(Rn::And(vec![a.node.clone(), b.node.clone()]))
}

pub fn wire(w: &mut World, x: &Wires, p: &Pairing, l: Option<&Layout>) -> Res<()> {
    for o in x.door.iter().flatten().chain(x.back.iter().flatten()).chain(x.warp.iter()) {
        put(w, o);
    }
    let yes: Rule = Rule::truth(true);
    for (i, doors) in x.door.iter().enumerate() {
        let t: usize = p.to[i];
        if t == i {
            continue;
        }
        let inner: Rule = if BOSSES[t].gate_inside { x.door[t][0].rule.clone() } else { yes.clone() };
        for o in doors {
            let own: Rule = if BOSSES[i].gate_inside { yes.clone() } else { o.rule.clone() };
            w.exits[o.exit].to = x.room[t];
            w.exits[o.exit].rule = and(&own, &inner);
        }
    }
    if let Some((o, boots)) = &x.water {
        w.exits[o.exit].rule = o.rule.clone();
        let water: usize = BOSSES.iter().position(|b| b.dungeon == "Water Temple").ok_or(E::Format("boss shuffle: the Water Temple is not a boss dungeon"))?;
        if p.to[water] != water {
            w.exits[o.exit].rule = and(&o.rule, &Rule::new(Rn::Has(*boots, 1)));
        }
    }
    for (d, l) in x.cleared.iter().enumerate() {
        move_loc(w, *l, x.warp_room[p.to[d]]);
    }
    for b in 0..BOSSES.len() {
        let src: usize = p.from(b);
        if src == b {
            continue;
        }
        if let Some(o) = &x.back[b] {
            w.exits[o.exit].to = x.before[src];
            w.exits[o.exit].rule = Rule::truth(BOSSES[b].back);
        }
        let d: usize = find(BOSSES[src].dungeon).ok_or(E::Format("boss shuffle: a boss dungeon is not in the entrance pool"))?;
        w.exits[x.warp[b].exit].to = x.land[l.map_or(d, |l| l.spot_of(d))];
    }
    Ok(())
}

fn roll(r: &mut Rng, m: Mode) -> Pairing {
    let groups: Vec<Vec<usize>> = match m {
        Mode::Age => vec![(0..8).filter(|i| BOSSES[*i].child).collect(), (0..8).filter(|i| !BOSSES[*i].child).collect()],
        _ => vec![(0..8).collect()],
    };
    let mut to: [usize; 8] = [0; 8];
    for g in groups {
        let mut left: Vec<usize> = g.clone();
        for i in g {
            let k: usize = r.below(left.len() as u64) as usize;
            to[i] = left.swap_remove(k);
        }
    }
    Pairing { to }
}

pub const TRIES: u32 = 300;

pub fn choose(s: &Settings, w: &mut World, seed: &str, pool: &Placement, free: &[LocId], l: Option<&Layout>) -> Res<Option<Pairing>> {
    let m: Mode = read(s)?;
    if m == Mode::Off {
        return Ok(None);
    }
    let x: Wires = wires(w)?;
    let h: Have = have(w, pool, free);
    let (won, base): (bool, Vec<bool>) = reach_goal(w, &h);
    if !won {
        return Err(E::Format("boss shuffle: the logic cannot reach the goal even before the boss doors move"));
    }
    let mut r: Rng = Rng::from_text(&format!("{seed}/bosses"));
    for _ in 0..TRIES {
        let p: Pairing = roll(&mut r, m);
        if !p.moved() {
            continue;
        }
        wire(w, &x, &p, l)?;
        let (ok, got): (bool, Vec<bool>) = reach_goal(w, &h);
        if ok && keeps(&base, &got) && keys_fit(w, &h) {
            return Ok(Some(p));
        }
    }
    wire(w, &x, &Pairing::vanilla(), l)?;
    Err(E::Msg(format!("boss shuffle: no boss door pairing kept the seed beatable in {TRIES} tries, try another seed text")))
}

pub fn restore(w: &mut World, m: &BM<String, String>) -> Res<()> {
    let Some(p) = Pairing::from_map(m)? else { return Ok(()) };
    let l: Option<Layout> = if m.keys().any(|k| crate::entr::gate_key(k)) { Some(Layout::from_map(m)?) } else { None };
    let x: Wires = wires(w)?;
    wire(w, &x, &p, l.as_ref())
}

pub fn rows(p: &Pairing) -> Vec<(String, String)> {
    BOSSES.iter().enumerate().map(|(i, b)| (b.dungeon.to_string(), BOSSES[p.to[i]].name.to_string())).collect()
}

pub fn spoiler(p: &Pairing) -> String {
    let mut t: String = String::from("Boss doors\n");
    for (door, boss) in rows(p) {
        t.push_str(&format!("  {door} -> {boss}\n"));
    }
    t.push('\n');
    t
}

fn idx(n: usize) -> Res<u16> {
    u16::try_from(n).ok().filter(|v| *v != NONE).ok_or(E::Format("boss shuffle: the flow has too many events"))
}

fn push(f: &mut Flow, kind: Kind) -> Res<u16> {
    let i: u16 = idx(f.events.len())?;
    f.events.push(Event { name: format!("{PREFIX}{i}"), kind });
    Ok(i)
}

fn cont(items: Vec<(&str, Val)>) -> Cont {
    Cont { items: items.into_iter().map(|(k, v)| (k.to_string(), v)).collect() }
}

fn change(map: &str, s: &Spot) -> Cont {
    cont(vec![
        ("IsWaitEnd", Val::Bool(1)),
        ("IsStartOnEvent", Val::Bool(0)),
        ("NextBanc", Val::Str(map.to_string())),
        ("NextStartPos", Val::Str(String::new())),
        ("FadePattern", Val::Int(1)),
        ("BootEventName", Val::Str(String::new())),
        ("EventStarterName", Val::Str(String::new())),
        ("IsItemWarp", Val::Bool(0)),
        ("NextPosition", Val::Floats(s.pos.to_vec())),
        ("NextStartRot", Val::Floats(vec![0.0, s.yaw.to_radians(), 0.0])),
    ])
}

fn int(v: i32) -> Cont {
    cont(vec![("GameDataName", Val::Str(FROM.to_string())), ("Index", Val::Int(-1)), ("Value", Val::Int(v))])
}

struct Slots {
    is_map: (u16, u16),
    is_int: (u16, u16),
    set_int: (u16, u16),
    leave: (u16, u16),
    go: (u16, u16),
}

fn slots(f: &mut Flow) -> Res<Slots> {
    Ok(Slots {
        is_map: query_slot(f, "GameDataActor", "EventQueryIsGameDataString64")?,
        is_int: query_slot(f, "GameDataActor", "EventQueryIsGameDataInt")?,
        set_int: slot(f, "GameDataActor", "EventTriggerSetGameDataInt")?,
        leave: slot(f, "GameSystemActor", "EventTriggerLeaveGameSafetySection")?,
        go: slot(f, "GameSystemActor", "EventReserveBancChange")?,
    })
}

fn trip(f: &mut Flow, k: &Slots, v: i32, map: &str, s: &Spot) -> Res<u16> {
    let go: u16 = push(f, Kind::Action { next: NONE, actor: k.go.0, act: k.go.1, params: Some(change(map, s)) })?;
    let leave: u16 = push(f, Kind::Action { next: go, actor: k.leave.0, act: k.leave.1, params: None })?;
    push(f, Kind::Action { next: leave, actor: k.set_int.0, act: k.set_int.1, params: Some(int(v)) })
}

fn two(yes: u16, no: u16) -> Vec<Case> {
    [Case { val: 0, ev: yes }, Case { val: 1, ev: no }].into_iter().filter(|c| c.ev != NONE).collect()
}

fn is_map(f: &mut Flow, k: &Slots, map: &str, yes: u16, no: u16) -> Res<u16> {
    let c: Cont = cont(vec![("Index", Val::Int(-1)), ("GameDataName", Val::Str(CURRENT.to_string())), ("Value", Val::Str(map.to_string()))]);
    push(f, Kind::Switch { actor: k.is_map.0, query: k.is_map.1, cases: two(yes, no), params: Some(c) })
}

fn is_from(f: &mut Flow, k: &Slots, v: i32, yes: u16, no: u16) -> Res<u16> {
    let cases: Vec<Case> = [Case { val: 0, ev: no }, Case { val: 1, ev: yes }, Case { val: 2, ev: no }].into_iter().filter(|c| c.ev != NONE).collect();
    push(f, Kind::Switch { actor: k.is_int.0, query: k.is_int.1, cases, params: Some(int(v)) })
}

fn act_name(f: &Flow, i: u16) -> Option<(&str, &str)> {
    match &f.events.get(usize::from(i))?.kind {
        Kind::Action { actor, act, .. } => {
            let a = f.actors.get(usize::from(*actor))?;
            Some((a.name.as_str(), a.actions.get(usize::from(*act))?.as_str()))
        }
        _ => None,
    }
}

const OPEN: (&str, &str) = ("DoorShutter_EventStarter", "EventDoorOpen");

fn branch_opens(f: &Flow, mut i: u16) -> bool {
    let mut seen: BS<u16> = BS::new();
    while i != NONE && seen.insert(i) {
        if act_name(f, i) == Some(OPEN) {
            return true;
        }
        i = match f.events.get(usize::from(i)).map(|e| &e.kind) {
            Some(Kind::Action { next, .. } | Kind::Sub { next, .. }) => *next,
            _ => NONE,
        };
    }
    false
}

pub fn cut(f: &Flow, entry: &str) -> Res<u16> {
    let main: u16 = f.entries.iter().find(|e| e.name == entry).map(|e| e.main).ok_or_else(|| E::Msg(format!("boss shuffle: {FLOW} has no entry {entry}, the game files differ")))?;
    let mut seen: BS<u16> = BS::new();
    let mut opened: bool = false;
    let mut i: u16 = main;
    while i != NONE {
        if !seen.insert(i) {
            return Err(E::Msg(format!("boss shuffle: the main thread of {entry} loops")));
        }
        let kind: &Kind = &f.events.get(usize::from(i)).ok_or(E::Format("boss shuffle: an event index is out of range"))?.kind;
        match act_name(f, i) {
            Some(OPEN) => opened = true,
            Some((_, "EventWait")) if opened => return Ok(i),
            _ => {}
        }
        i = match kind {
            Kind::Action { next, .. } | Kind::Sub { next, .. } | Kind::Join { next } => *next,
            Kind::Fork { join, forks } => {
                opened |= forks.iter().any(|b| branch_opens(f, *b));
                *join
            }
            _ => return Err(E::Msg(format!("boss shuffle: the main thread of {entry} branches, the game files differ"))),
        };
    }
    Err(E::Msg(format!("boss shuffle: {entry} has no wait after the door opens, the game files differ")))
}

pub fn patch_doors(b: &mut Bf, p: &Pairing) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == FLOW).ok_or(E::Format("boss shuffle: the boss door flow is missing"))?;
    if f.events.iter().any(|e| e.name.starts_with(PREFIX)) {
        return Err(E::Format("boss shuffle: the boss door flow already carries the shuffle"));
    }
    let cuts: Vec<u16> = ENTRIES.iter().map(|e| cut(f, e)).collect::<Res<_>>()?;
    let k: Slots = slots(f)?;
    for c in cuts {
        let Kind::Action { next: rest, .. } = f.events[usize::from(c)].kind else {
            return Err(E::Format("boss shuffle: the wait after the door opens is not an action"));
        };
        let mut head: u16 = rest;
        for d in (0..8).rev() {
            let t: usize = p.to[d];
            if t == d {
                continue;
            }
            let on: u16 = trip(f, &k, d as i32 + 1, BOSSES[t].map, &BOSSES[t].land)?;
            let here: u16 = if BOSSES[d].back {
                let src: usize = p.from(d);
                let home: u16 = trip(f, &k, 0, BOSSES[src].map, &BOSSES[src].out)?;
                is_from(f, &k, src as i32 + 1, home, on)?
            } else {
                on
            };
            head = is_map(f, &k, BOSSES[d].map, here, head)?;
        }
        if let Kind::Action { next, .. } = &mut f.events[usize::from(c)].kind {
            *next = head;
        }
    }
    Ok(())
}

/// Behind every boss door, once it opens, a fight Link left unfinished is undone
/// (arena::undo_fight): each boss in its own room by its quest, and each boss in `moved` by its
/// arena flags. Navi's trip lets Link leave a fight before the kill, which left the boss gone for
/// good. The undo cannot run on the trip itself: clearing the flags while Link stands in the
/// arena brings back the trigger that starts the fight, which then fires under him before the map
/// changes. At the door, outside the room, a fight still marked as underway is always one left.
pub fn patch_door_undo(b: &mut Bf, moved: &[usize]) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == FLOW).ok_or(E::Format("boss shuffle: the boss door flow is missing"))?;
    crate::qol::navi_return::system_actor(f, "ChallengeSystemActor")?;
    let cuts: Vec<u16> = ENTRIES.iter().map(|e| cut(f, e)).collect::<Res<_>>()?;
    for c in cuts {
        let Kind::Action { next: rest, .. } = f.events[usize::from(c)].kind else {
            return Err(E::Format("boss shuffle: the wait after the door opens is not an action"));
        };
        let mut head: u16 = rest;
        for d in (0..8).rev() {
            head = arena::undo_fight(f, d, false, head)?;
        }
        for d in moved.iter().rev() {
            head = arena::undo_fight(f, *d, true, head)?;
        }
        if let Kind::Action { next, .. } = &mut f.events[usize::from(c)].kind {
            *next = head;
        }
    }
    Ok(())
}

pub fn patch_endings(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == crate::story_skip::ENDING_FLOW).ok_or(E::Format("boss shuffle: the dungeon ending flow is missing"))?;
    let set: (u16, u16) = slot(f, "GameDataActor", "EventTriggerSetGameDataInt")?;
    for (_, entry) in crate::story_skip::BOSS_WARPS {
        let n: usize = f.entries.iter().position(|e| e.name == entry).ok_or_else(|| E::Msg(format!("boss shuffle: the ending flow has no {entry}")))?;
        let old: u16 = f.entries[n].main;
        let clear: u16 = push(f, Kind::Action { next: old, actor: set.0, act: set.1, params: Some(int(0)) })?;
        f.entries[n].main = clear;
    }
    Ok(())
}

pub const BARINADE: usize = 2;
pub const WATER_STONE: &str = "Get_StoneOfWater";
const WATER_STONE_PATH: &str = "Work/Challenge/Get_StoneOfWater.game__challenge__Challenge.gyml";
pub const BARINADE_MET: &str = "OOTRR_BarinadeMet";
pub const BARINADE_DOWN: &str = "OOTRR_BarinadeDown";
pub const BARINADE_DONE: &str = "OOTRR_BarinadeDone";
pub const OCTO_DOWN: &str = "Get_StoneOfWater_BigOctoDefeat";
pub const WATER_EXPS: [(&str, &str); 4] = [
    ("Get_StoneOfWater_IsAfter_Step13_Exp", BARINADE_MET),
    ("Get_StoneOfWater_IsAfter_Step13_01_Exp", BARINADE_DOWN),
    ("Get_StoneOfWater_IsAfter_Step14_Exp", BARINADE_DONE),
    ("Get_StoneOfWater_IsCompleted_Exp", BARINADE_DONE),
];

fn guard_step(f: &mut Flow, i: usize, flag: &str) -> Res<()> {
    let next: u16 = match &f.events[i].kind {
        Kind::Action { next, .. } => *next,
        _ => return Err(E::Format("boss shuffle: a Zora quest step write is not an action")),
    };
    let set: (u16, u16) = slot(f, "GameDataActor", "EventTriggerSetGameDataBool")?;
    let ask: (u16, u16) = query_slot(f, "GameDataActor", "EventQueryIsGameDataBool")?;
    let old: Event = f.events[i].clone();
    let write: u16 = push(f, old.kind)?;
    let c: Cont = cont(vec![("GameDataName", Val::Str(flag.to_string())), ("Index", Val::Int(-1)), ("Value", Val::Bool(1))]);
    let mark: u16 = push(f, Kind::Action { next, actor: set.0, act: set.1, params: Some(c) })?;
    let q: Cont = cont(vec![("GameDataName", Val::Str(OCTO_DOWN.to_string())), ("Index", Val::Int(-1))]);
    f.events[i].kind = Kind::Switch { actor: ask.0, query: ask.1, cases: vec![Case { val: 0, ev: write }, Case { val: 1, ev: mark }], params: Some(q) };
    Ok(())
}

fn step_writes(f: &Flow, step: &str) -> Vec<usize> {
    let is_str = |v: Option<&Val>, want: &str| matches!(v, Some(Val::Str(s)) if s == want || s == WATER_STONE_PATH);
    (0..f.events.len())
        .filter(|&i| act_name(f, i as u16) == Some(("ChallengeSystemActor", "EventExecuteProgressChallengeStep")))
        .filter(|&i| f.events[i].kind.params().is_some_and(|p| is_str(p.get("ChallengeName"), WATER_STONE) && is_str(p.get("StepName"), step)))
        .collect()
}

fn guard_one(b: &mut Bf, flow: &str, step: &str, flag: &str) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == flow).ok_or_else(|| E::Msg(format!("boss shuffle: the flow {flow} is missing")))?;
    let hits: Vec<usize> = step_writes(f, step);
    if hits.is_empty() {
        return Err(E::Msg(format!("boss shuffle: {flow} never moves the Zora quest to {step}, the game files differ")));
    }
    for i in hits {
        guard_step(f, i, flag)?;
    }
    Ok(())
}

pub fn patch_barinade(b: &mut Bf) -> Res<()> {
    guard_one(b, WATER_STONE, "Step13_01", BARINADE_MET)?;
    guard_one(b, WATER_STONE, "Step14", BARINADE_DOWN)
}

pub fn patch_barinade_ending(b: &mut Bf) -> Res<()> {
    guard_one(b, crate::story_skip::ENDING_FLOW, "Complete", BARINADE_DONE)
}

pub fn add_barinade_flags(y: &mut Byml) -> Res<()> {
    use crate::bool_exp::{row_hash, tok, OP_BOOL, OP_OR};
    crate::ap::saved::add_bools(y, &[BARINADE_MET.to_string(), BARINADE_DOWN.to_string(), BARINADE_DONE.to_string()])?;
    let exps: &mut Vec<Node> = y.root.get_mut("Data").and_then(|d| d.get_mut("BoolExp")).and_then(Node::as_arr_mut).ok_or(E::Format("boss shuffle: the flag list has no BoolExp table"))?;
    for (name, flag) in WATER_EXPS {
        let h: u64 = u64::from(crate::flags::hash_name(name));
        let r: &mut Node = exps.iter_mut().find(|r| row_hash(r) == Some(h)).ok_or_else(|| E::Msg(format!("boss shuffle: the flag list has no {name}")))?;
        let v: &mut Vec<Node> = r.get_mut("Values").and_then(Node::as_arr_mut).ok_or_else(|| E::Msg(format!("boss shuffle: {name} has no formula")))?;
        v.push(tok(OP_BOOL, Some(u64::from(crate::flags::hash_name(flag)))));
        v.push(tok(OP_OR, None));
    }
    Ok(())
}

pub fn patch_navi(b: &mut Bf, p: &Pairing) -> Res<()> {
    use crate::qol::navi_return as nr;
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == nr::FLOW).ok_or(E::Format("boss shuffle: the NaviHint flow is missing"))?;
    let e: usize = f.entries.iter().position(|e| e.name == nr::ENTRY).ok_or(E::Format("boss shuffle: NaviHint has no NaviHint_Field entry"))?;
    let old: u16 = f.entries[e].main;
    let k: Slots = slots(f)?;
    let talk: (u16, u16) = slot(f, "Npc_Navi", "EventTalk")?;
    let choice: (u16, u16) = query_slot(f, "GameSystemActor", "EventQueryTalkChoice2")?;
    let stay: u16 = (0..f.events.len()).find(|i| nr::is_nothing(f, *i)).map(idx).transpose()?.ok_or(E::Format("boss shuffle: NaviHint has no do-nothing event"))?;
    let mut head: u16 = old;
    for d in (0..8).rev() {
        let t: usize = p.to[d];
        if t == d {
            continue;
        }
        let (_, banc, start) = nr::DUNGEONS.iter().find(|x| x.0 == BOSSES[d].map).copied().ok_or_else(|| E::Msg(format!("boss shuffle: Return with Navi has no start for {}", BOSSES[d].map)))?;
        let go: u16 = push(f, Kind::Action { next: NONE, actor: k.go.0, act: k.go.1, params: Some(nr::warp(banc, start)) })?;
        let leave: u16 = push(f, Kind::Action { next: go, actor: k.leave.0, act: k.leave.1, params: None })?;
        let clear: u16 = push(f, Kind::Action { next: leave, actor: k.set_int.0, act: k.set_int.1, params: Some(int(0)) })?;
        let pick: u16 = push(f, Kind::Switch { actor: choice.0, query: choice.1, cases: vec![Case { val: 0, ev: clear }, Case { val: 1, ev: stay }], params: None })?;
        let ask: u16 = push(f, Kind::Action { next: pick, actor: talk.0, act: talk.1, params: Some(nr::talk(nr::ASK_DUNGEON)) })?;
        let in_room: u16 = is_map(f, &k, BOSSES[t].map, ask, head)?;
        head = is_from(f, &k, d as i32 + 1, in_room, head)?;
    }
    f.entries[e].main = head;
    Ok(())
}

/// Adds the moved arenas' flags and `OOTRR_BossFrom`, the boss door Link came through. The
/// door is kept in the save: loading a game in a moved boss's room must still send Link back
/// to the dungeon he came from, with Navi or the room's way out.
pub fn add_flag(raw: &[u8], p: &Pairing) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    arena::add_rows(&mut y, &arena::moved(p))?;
    crate::ap::saved::add_ints(&mut y, &[FROM.to_string()])?;
    y.write()
}

/// The door event keys of the moved doors (DOOR_EDITS) and the presences of a moved boss's room
/// (arena::patch_map) on top of the map edits so far.
pub fn apply_maps(rf: &mut Romfs, p: &Pairing, edits: &mut Vec<Edited>) -> Res<usize> {
    let moved: BS<&str> = (0..8).filter(|i| p.to[*i] != *i).map(|i| BOSSES[i].dungeon).collect();
    let mut by_file: BM<&str, Vec<(u64, &str, &str, &str)>> = BM::new();
    for (d, file, hash, key, from, to) in DOOR_EDITS {
        if !moved.contains(d) {
            continue;
        }
        by_file.entry(file).or_default().push((hash, key, from, to));
    }
    let rooms: Vec<usize> = arena::moved(p).into_iter().filter(|b| !arena::ARENAS[*b].maps.is_empty()).collect();
    for b in &rooms {
        for m in arena::ARENAS[*b].maps {
            by_file.entry(m).or_default();
        }
    }
    let order: BM<String, Vec<String>> = if rooms.is_empty() { BM::new() } else { arena::orders(rf)? };
    let mut n: usize = 0;
    for (file, list) in by_file {
        let at: Option<usize> = edits.iter().position(|e| e.file == file);
        let (raw, old): (Vec<u8>, usize) = match at {
            Some(i) => (edits[i].bytes.clone(), edits[i].old_len),
            None => {
                let b: Vec<u8> = rf.read_zs(file)?;
                let len: usize = b.len();
                (b, len)
            }
        };
        let mut y: Byml = Byml::parse(&raw)?;
        let actors: &mut Vec<Node> = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).ok_or_else(|| E::Msg(format!("boss shuffle: {file} has no actors")))?;
        for (h, key, from, to) in list.iter().copied() {
            let a: &mut Node = actors.iter_mut().find(|a| crate::placement::hash_of(a) == Some(h)).ok_or_else(|| E::Msg(format!("boss shuffle: door {h} is not in {file}, the game files differ")))?;
            let dy: &mut Node = a.get_mut("Dynamic").ok_or_else(|| E::Msg(format!("boss shuffle: door {h} has no Dynamic map")))?;
            match dy.get(key) {
                None if from.is_empty() => {}
                Some(Node::Str(v)) if v == from => {}
                other => return Err(E::Msg(format!("boss shuffle: door {h} {key} is {other:?}, expected {from}, the game files differ"))),
            }
            dy.set(key, Node::Str(to.to_string()));
            n += 1;
        }
        for b in rooms.iter().filter(|b| arena::ARENAS[**b].maps.contains(&file)) {
            let a: &arena::Arena = &arena::ARENAS[*b];
            let o: &[String] = order.get(a.quest).ok_or_else(|| E::Msg(format!("boss shuffle: no step order for {}", a.quest)))?;
            let k: usize = arena::patch_map(&mut y, a, o)?;
            if k == 0 {
                return Err(E::Msg(format!("boss shuffle: {file} reads nothing of the {} room, the game files differ", a.tag)));
            }
            n += k;
        }
        let bytes: Vec<u8> = y.write()?;
        match at {
            Some(i) => edits[i].bytes = bytes,
            None => edits.push(Edited { file: file.to_string(), old_len: old, bytes, hits: Vec::new(), used: Vec::new(), hearts: Vec::new(), wraps: Vec::new(), touched: Vec::new() }),
        }
    }
    Ok(n)
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &std::path::Path, p: &Pairing, navi: bool) -> Res<()> {
    crate::story_skip::stage_late(rf, late, work, FLOW, |b| patch_doors(b, p))?;
    crate::story_skip::stage_late(rf, late, work, crate::story_skip::ENDING_FLOW, patch_endings)?;
    if navi {
        crate::story_skip::stage_late(rf, late, work, crate::qol::navi_return::FLOW, |b| patch_navi(b, p))?;
    }
    let barinade: bool = p.from(BARINADE) != BARINADE;
    if barinade {
        crate::story_skip::stage_late(rf, late, work, WATER_STONE, patch_barinade)?;
        crate::story_skip::stage_late(rf, late, work, crate::story_skip::ENDING_FLOW, patch_barinade_ending)?;
    }
    arena::stage(rf, late, work, p)?;
    crate::story_skip::stage_late_file(rf, late, work, crate::chest_slot::LIST, |raw| {
        let raw: Vec<u8> = add_flag(raw, p)?;
        let mut y: Byml = Byml::parse(&raw)?;
        if barinade {
            add_barinade_flags(&mut y)?;
        }
        crate::start_defaults::apply(&mut y, &crate::boss_kills::moved_edits(&arena::moved(p)))?;
        y.write()
    })
}

pub fn sources(m: &BM<String, String>) -> Res<[usize; 8]> {
    let p: Pairing = Pairing::from_map(m)?.unwrap_or_else(Pairing::vanilla);
    Ok(std::array::from_fn(|b| p.from(b)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slice::data::Data;

    fn region_of(w: &World, x: &Wires, d: usize) -> String {
        w.regions[w.locs[x.cleared[d]].region].name.clone()
    }

    /// A dungeon is done in logic at the blue warp of the boss behind its door, never at its own
    /// boss's warp (the game ends the door's dungeon there, crate::entr::blue_warp), and the
    /// vanilla pairing puts every event back.
    #[test]
    fn a_dungeon_is_cleared_at_the_warp_of_the_boss_behind_its_door() {
        let d: Data = Data::load().unwrap();
        let mut w: World = crate::slice::logic::world(&d).unwrap();
        let x: Wires = wires(&w).unwrap();
        for (b, boss) in BOSSES.iter().enumerate() {
            assert_eq!(w.locs[x.cleared[b]].name, format!("{} from {}", cleared(boss.dungeon), region_of(&w, &x, b)));
            assert!(region_of(&w, &x, b).ends_with("Blue Warp"), "{}", region_of(&w, &x, b));
        }
        let vanilla: Vec<String> = (0..BOSSES.len()).map(|b| region_of(&w, &x, b)).collect();
        let (water, boots): (Orig, ItemId) = x.water.clone().expect("the Water Temple entrance and the Iron Boots");
        let rule = |w: &World| format!("{:?}", w.exits[water.exit].rule.node);
        let plain: String = rule(&w);
        let tight: String = format!("{:?}", and(&water.rule, &Rule::new(Rn::Has(boots, 1))).node);
        let p: Pairing = Pairing { to: [1, 2, 0, 4, 5, 6, 7, 3] };
        for _ in 0..2 {
            wire(&mut w, &x, &p, None).unwrap();
            for door in 0..BOSSES.len() {
                assert_eq!(region_of(&w, &x, door), vanilla[p.to[door]], "{}", BOSSES[door].dungeon);
                let r: RegionId = w.locs[x.cleared[door]].region;
                assert_eq!(w.regions[r].locations.iter().filter(|l| **l == x.cleared[door]).count(), 1);
            }
            assert_eq!(rule(&w), tight, "Morpha moved, the Water Temple needs the Iron Boots");
        }
        for (r, reg) in w.regions.iter().enumerate() {
            for l in &reg.locations {
                assert_eq!(w.locs[*l].region, r, "{}", w.locs[*l].name);
            }
        }
        wire(&mut w, &x, &Pairing::vanilla(), None).unwrap();
        assert_eq!((0..BOSSES.len()).map(|b| region_of(&w, &x, b)).collect::<Vec<String>>(), vanilla);
        assert_eq!(rule(&w), plain, "Morpha home, the Water Temple rule is back");
    }

    #[test]
    fn door_edits_touch_each_door_field_once() {
        let mut seen = std::collections::BTreeSet::new();
        for (_, file, h, key, _, _) in DOOR_EDITS {
            assert!(seen.insert((file, h, key)), "{file}: door {h} {key} is edited twice in DOOR_EDITS");
        }
    }

    /// The world gates that wait on a dungeon ask whether that dungeon is done, not whether its
    /// own boss fell somewhere. Only the vanilla Door of Time, Light Arrows Cutscene and Rainbow
    /// Bridge read boss kills (crate::boss_kills follows a moved boss to its new arena).
    #[test]
    fn world_gates_wait_on_cleared_dungeons_and_not_on_bosses() {
        let helpers: String = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/logic/LogicHelpers.json")).unwrap();
        let goals: [&str; 3] = ["door_of_time_condition == 'vanilla'", "lacs_condition == 'vanilla'", "bridge == 'vanilla'"];
        for boss in ["Queen Gohma", "King Dodongo", "Barinade", "Phantom Ganon", "Bongo Bongo", "Twinrova"] {
            for line in helpers.lines().filter(|l| l.contains(&format!("'Defeat {boss}'"))) {
                assert!(goals.iter().any(|g| line.contains(g)), "{boss}: {line}");
            }
        }
        for dungeon in ["Deku Tree", "Dodongos Cavern"] {
            assert!(helpers.contains(&format!("'{}'", cleared(dungeon))), "{dungeon}");
        }
    }
}
