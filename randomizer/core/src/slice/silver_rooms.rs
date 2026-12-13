use std::collections::BTreeSet as BS;
use std::path::Path as P;

use crate::ainb::Ainb;
use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::romfs::Romfs;
use crate::settings::seed::SeedFile;
use crate::difficulty::ambush::{actor, fresh};
use crate::slice::silver::{is_item, room, spot, Room, TOKEN};
use crate::staging::Out;

pub const SETTER: &str = "TriggerGameDataSetBoolTrue";
pub const FLAG_IN: &str = "GameDataNameBool";
pub const DRIVE: &str = "IsDrive";
pub const COUNTER: &str = "Obj_silverRupeeCounter";
pub const COUNTER_EL: &str = "ActorLogicRupeeCounter";
pub const REQUEST: &str = "ActorLogicEventRequestActor";
pub const TRIGGER: &str = "EventRequestTrigger";
pub const REFERENCE: &str = "Reference";
pub const SHUTTER: &str = "DungeonSwitchShutterWithLockSet_3b94.logic.module";
pub const READ: &str = "HoldGameDataGetBoolSimple";
pub const NOT: &str = "OperateOR";
pub const VANISH: &str = "Vanish";
pub const BARS: &str = "InvalidLattice";
pub const STAND_INS: usize = 5;
pub const DEPTH: f32 = 40.0;
const BOOL: usize = 1;
const FALSE_OUT: i16 = 0;

#[derive(Debug, PartialEq, Eq)]
pub enum Hold {
    Game,
    Lock(&'static str, &'static str, &'static [&'static str]),
    Gate(&'static str),
}

pub static HOLDS: [(&str, Hold); 5] = [
    ("Forest", Hold::Game),
    ("Light", Hold::Game),
    ("IceBlock", Hold::Gate("IceCavern_Room06_Unlocked")),
    ("Well", Hold::Lock("Logic/BottomOfTheWell_Level_Room_10_Prefab_cb30.logic.module.ainb", "LockMinusZ", &[])),
    ("GtgSlopes", Hold::Lock("Logic/GerudoTrainingGround_Level_Room_02_Prefab_e14a.logic.module.ainb", "LockMinusZ", &["GerudoTrainingGround_Room02_Passed_SideB"])),
];

pub fn hold(r: &Room) -> Res<&'static Hold> {
    HOLDS.iter().find(|h| h.0 == r.tag).map(|h| &h.1).ok_or_else(|| E::Msg(format!("silver: {} has no rule for what holds its door", r.tag)))
}

pub fn link_bool(a: &mut Ainb, i: usize, name: &str, src: usize, out: i16) -> Res<()> {
    let g: usize = a.find_in(i, BOOL, name).ok_or_else(|| E::Msg(format!("silver: element {i} has no {name} input")))?;
    let x: crate::ainb::Input = a.input(BOOL, g).ok_or(E::Format("silver: input out of range"))?;
    if x.src != -1 {
        return Err(E::Msg(format!("silver: {name} of element {i} is already linked")));
    }
    let from: i16 = i16::try_from(src).map_err(|_| E::Format("silver: element index out of range"))?;
    let o: usize = g * 16;
    let rec: &mut [u8] = a.ins[BOOL].get_mut(o..o + 16).ok_or(E::Format("silver: input out of range"))?;
    rec[4..6].copy_from_slice(&from.to_le_bytes());
    rec[6..8].copy_from_slice(&out.to_le_bytes());
    rec[8..12].copy_from_slice(&0u32.to_le_bytes());
    let b: u32 = a.pool.add(name);
    let n: usize = a.params[i].group(0).len();
    a.params[i].add_plug(0, n, crate::ainb::Plug { a: src as u32, b, extra: Vec::new() })
}

pub fn out_word(a: &Ainb, src: usize, out: i16) -> Option<u32> {
    let p: &crate::ainb::Param = a.params.get(src)?;
    let at: u32 = u32::try_from(out).ok()?;
    if at >= p.ioe[BOOL][3] {
        return None;
    }
    let o: usize = (p.ioe[BOOL][2] + at) as usize * 4;
    let w: &[u8] = a.outs[BOOL].get(o..o + 4)?;
    Some(u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
}

pub fn is_read(a: &Ainb, src: usize, out: i16) -> bool {
    out_word(a, src, out).is_some_and(|w| w & crate::ainb::build::LINKED != 0)
}

pub fn mark_read(a: &mut Ainb, src: usize, out: i16) -> Res<()> {
    let w: u32 = out_word(a, src, out).ok_or_else(|| E::Msg(format!("silver: element {src} has no bool output {out}")))?;
    let o: usize = (a.params[src].ioe[BOOL][2] as usize + out as usize) * 4;
    let r: &mut [u8] = a.outs[BOOL].get_mut(o..o + 4).ok_or(E::Format("silver: output out of range"))?;
    r.copy_from_slice(&(w | crate::ainb::build::LINKED).to_le_bytes());
    Ok(())
}

pub fn unread_links(a: &Ainb) -> Vec<(usize, String)> {
    let mut v: Vec<(usize, String)> = Vec::new();
    for i in 0..a.els.len() {
        for g in a.input_ids(i, BOOL) {
            let Some(x) = a.input(BOOL, g) else { continue };
            if x.src >= 0 && !is_read(a, x.src as usize, x.plug) {
                v.push((i, a.s(x.name).to_string()));
            }
        }
    }
    v
}

pub fn reads(a: &Ainb, flag: &str) -> Vec<usize> {
    a.find_els(READ).into_iter().filter(|&i| a.in_str(i, FLAG_IN) == Some(flag)).collect()
}

pub fn or_reads(a: &Ainb, i: usize) -> Option<Vec<String>> {
    let x: crate::ainb::Input = a.input(BOOL, a.find_in(i, BOOL, "BoolMulti")?)?;
    let from: Vec<usize> = if x.src >= 0 {
        vec![x.src as usize]
    } else if x.src <= -100 && x.plug > 0 {
        let at: usize = (-100 - i32::from(x.src)) as usize;
        (at..at + x.plug as usize).map(|j| crate::door_open::multi_entry(a, j).map(|e| e.0 as usize)).collect::<Option<Vec<usize>>>()?
    } else {
        return None;
    };
    let mut v: Vec<String> = from.into_iter().map(|e| if e < a.els.len() && a.el_name(e) == READ { a.in_str(e, FLAG_IN).map(str::to_string) } else { None }).collect::<Option<Vec<String>>>()?;
    v.sort();
    Some(v)
}

pub fn bars(r: &Room) -> Res<Option<(&'static str, String)>> {
    Ok(match hold(r)? {
        Hold::Game => Some((r.logic, format!("{BARS}PlusZ"))),
        Hold::Lock(m, input, _) => Some((*m, input.replacen("Lock", BARS, 1))),
        Hold::Gate(..) => None,
    })
}

pub fn show_bars(a: &mut Ainb, r: &Room, input: &str) -> Res<()> {
    crate::ainb::bars::show(a, SHUTTER, input).map_err(|e| match e {
        E::Format(crate::ainb::bars::ERR_SHUTTER) => E::Msg(format!("silver: the lock module of {} should hold one shutter set", r.tag)),
        E::Format(crate::ainb::bars::ERR_INPUT) => E::Msg(format!("silver: the shutter of {} has no {input} input", r.tag)),
        E::Format(crate::ainb::bars::ERR_NOT_HIDDEN) => E::Msg(format!("silver: the shutter of {} should hide its bars with a constant {input}", r.tag)),
        other => other,
    })
}

pub fn lock_reads(r: &Room) -> Res<Vec<String>> {
    let mut v: Vec<String> = vec![r.cut[0].to_string()];
    if let Hold::Lock(_, _, also) = hold(r)? {
        v.extend(also.iter().map(|f| f.to_string()));
    }
    v.sort();
    Ok(v)
}

pub fn negation(a: &Ainb, want: &[String]) -> Option<usize> {
    let hits: Vec<usize> = a.find_els(NOT).into_iter().filter(|&i| or_reads(a, i).as_deref() == Some(want)).collect();
    match hits[..] {
        [i] => Some(i),
        _ => None,
    }
}

pub fn lock(a: &mut Ainb, r: &Room, input: &str) -> Res<()> {
    let [door] = a.find_els(SHUTTER)[..] else {
        return Err(E::Msg(format!("silver: the lock module of {} should hold one shutter set", r.tag)));
    };
    let want: Vec<String> = lock_reads(r)?;
    let not: usize = negation(a, &want).ok_or_else(|| E::Msg(format!("silver: the lock module of {} has no one NOT of {want:?} to lock its door with", r.tag)))?;
    link_bool(a, door, input, not, FALSE_OUT)?;
    mark_read(a, not, FALSE_OUT)
}

pub fn vanish(a: &mut Ainb, r: &Room, flag: &str) -> Res<()> {
    let [c] = a.find_els(COUNTER_EL)[..] else {
        return Err(E::Msg(format!("silver: {} should hold one counter", r.logic)));
    };
    let [read] = reads(a, flag)[..] else {
        return Err(E::Msg(format!("silver: {} should read {flag} once", r.logic)));
    };
    let g: usize = a.find_in(c, BOOL, VANISH).ok_or_else(|| E::Msg(format!("silver: the counter in {} has no {VANISH} input", r.logic)))?;
    let x: crate::ainb::Input = a.input(BOOL, g).ok_or(E::Format("silver: input out of range"))?;
    if x.src < 0 || x.src as usize == read {
        return Err(E::Msg(format!("silver: the counter's {VANISH} in {} is not linked as expected", r.logic)));
    }
    crate::open_world::skips::relink_bool(a, c, VANISH, read, 0)?;
    mark_read(a, read, 0)
}

pub fn setters(a: &Ainb, flag: &str) -> Vec<usize> {
    a.find_els(SETTER)
        .into_iter()
        .filter(|&i| a.in_str(i, FLAG_IN) == Some(flag))
        .filter(|&i| a.find_in(i, BOOL, DRIVE).and_then(|g| a.input(BOOL, g)).is_some_and(|x| x.src != -1))
        .collect()
}

pub fn requests(a: &Ainb) -> Vec<usize> {
    a.find_els(REQUEST)
        .into_iter()
        .filter(|&i| a.find_in(i, BOOL, TRIGGER).and_then(|g| a.input(BOOL, g)).is_some_and(|x| x.src >= 0 && a.el_name(x.src as usize) == COUNTER_EL))
        .collect()
}

pub fn cut(a: &mut Ainb, r: &Room) -> Res<usize> {
    let mut n: usize = 0;
    for f in r.cut {
        let hits: Vec<usize> = setters(a, f);
        let [i] = hits.as_slice() else {
            return Err(E::Msg(format!("silver: {} should set {f} from one linked trigger, found {}", r.logic, hits.len())));
        };
        if !a.force_bool(*i, DRIVE, false)? {
            return Err(E::Msg(format!("silver: the trigger of {f} in {} was not linked", r.logic)));
        }
        n += 1;
    }
    let asks: Vec<usize> = requests(a);
    if asks.len() != usize::from(r.request) {
        return Err(E::Msg(format!("silver: {} should hold {} event request(s) started by its counter, found {}", r.logic, usize::from(r.request), asks.len())));
    }
    for i in asks {
        if !a.force_bool(i, TRIGGER, false)? {
            return Err(E::Msg(format!("silver: the unlock request in {} was not linked", r.logic)));
        }
        n += 1;
    }
    Ok(n)
}

pub fn modules(r: &Room) -> Res<Vec<&'static str>> {
    let mut v: Vec<&'static str> = vec![r.logic];
    if let Hold::Lock(m, _, _) = hold(r)? {
        if *m != r.logic {
            v.push(m);
        }
    }
    Ok(v)
}

pub fn module_bytes(raw: &[u8], r: &Room, path: &str) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if path == r.logic {
        cut(&mut a, r)?;
        if let Hold::Gate(flag) = hold(r)? {
            vanish(&mut a, r, flag)?;
        }
    }
    if let Hold::Lock(m, input, _) = hold(r)? {
        if *m == path {
            lock(&mut a, r, input)?;
        }
    }
    if let Some((m, input)) = bars(r)? {
        if m == path {
            show_bars(&mut a, r, &input)?;
        }
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || !crate::ainb::audit(&back).is_empty() {
        return Err(E::Msg(format!("silver: the edited {path} does not read back")));
    }
    if unread_links(&back).len() > unread_links(&Ainb::parse(raw)?).len() {
        return Err(E::Msg(format!("silver: the edited {path} links an input to an output the game's files never leave unmarked")));
    }
    Ok(out)
}

pub fn room_bytes(raw: &[u8], r: &Room) -> Res<Vec<u8>> {
    module_bytes(raw, r, r.logic)
}

pub fn sets(r: &Room) -> Vec<BS<u64>> {
    (0..r.spots[0].1.len()).map(|k| r.spots.iter().filter_map(|s| s.1.get(k).copied()).collect()).collect()
}

fn gyaml(n: &Node) -> &str {
    n.get("Gyaml").and_then(|v| v.as_str()).unwrap_or("")
}

pub fn linked(n: &Node) -> Option<BS<u64>> {
    n.get("Links")?
        .as_arr()?
        .iter()
        .map(|l| match (l.get("Dst"), l.get("Name").and_then(|x| x.as_str())) {
            (Some(Node::U64(d)), Some(REFERENCE)) => Some(*d),
            _ => None,
        })
        .collect()
}

pub fn counters(y: &Byml, r: &Room) -> Vec<usize> {
    let want: Vec<BS<u64>> = sets(r);
    let none: Vec<Node> = Vec::new();
    y.root
        .get("Actors")
        .and_then(|a| a.as_arr())
        .unwrap_or(&none)
        .iter()
        .enumerate()
        .filter(|(_, a)| gyaml(a).starts_with(COUNTER) && linked(a).is_some_and(|t| want.contains(&t)))
        .map(|(i, _)| i)
        .collect()
}

pub fn unlink(y: &mut Byml, r: &Room) -> Res<usize> {
    let hits: Vec<usize> = counters(y, r);
    let want: usize = sets(r).len();
    if hits.len() != want {
        return Err(E::Msg(format!("silver: {} should have {want} counter(s) linked to its spots in {}, found {}", r.tag, r.files[0], hits.len())));
    }
    let gate: bool = matches!(hold(r)?, Hold::Gate(_));
    for i in &hits {
        if gate {
            stand_ins(y, *i, r)?;
            continue;
        }
        let a: &mut Node = actors_of(y)?.get_mut(*i).ok_or(E::Format("silver: the counter vanished"))?;
        if !a.remove("Links") {
            return Err(E::Format("silver: the counter had no links to remove"));
        }
    }
    Ok(hits.len())
}

fn actors_of(y: &mut Byml) -> Res<&mut Vec<Node>> {
    y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).ok_or(E::Format("silver: the room's map has no actor list"))
}

fn stand_ins(y: &mut Byml, at: usize, r: &Room) -> Res<()> {
    let raw: Vec<u8> = y.write()?;
    let list: &mut Vec<Node> = actors_of(y)?;
    let c: Node = list.get(at).cloned().ok_or(E::Format("silver: the counter vanished"))?;
    let own: u64 = crate::placement::hash_of(&c).ok_or(E::Format("silver: the counter has no hash"))?;
    let room: Node = c.get("Dynamic").cloned().ok_or(E::Format("silver: the counter is in no room"))?;
    let p: Vec<f32> = c.get("Translate").and_then(|v| v.as_arr()).map(|v| v.iter().filter_map(|x| if let Node::F32(f) = x { Some(*f) } else { None }).collect()).unwrap_or_default();
    let [x, h, z] = p.as_slice() else {
        return Err(E::Format("silver: the counter has no position"));
    };
    let one: Node = c.get("Links").and_then(|l| l.as_arr()).and_then(|l| l.first()).cloned().ok_or(E::Format("silver: the counter has no links"))?;
    let mut made: Vec<u64> = Vec::new();
    let mut links: Vec<Node> = Vec::new();
    for k in 0..STAND_INS {
        let new: u64 = fresh(&[&raw], &format!("silver gate {} {own} {k}", r.tag));
        let mut a: Node = actor(TOKEN, new, [*x + k as f32 - 2.0, *h - DEPTH, *z], [0.0; 3]);
        a.remove("Rotate");
        a.set("Dynamic", room.clone());
        list.push(a);
        let mut l: Node = one.clone();
        if !l.set("Dst", Node::U64(new)) {
            return Err(E::Format("silver: a counter link is not a map"));
        }
        links.push(l);
        made.push(new);
    }
    let a: &mut Node = list.get_mut(at).ok_or(E::Format("silver: the counter vanished"))?;
    a.set("Links", Node::Arr(links));
    for key in crate::difficulty::ambush::GROUPS {
        let groups: &mut Vec<Node> = y.root.get_mut(key).and_then(|g| g.as_arr_mut()).ok_or_else(|| E::Msg(format!("silver: the room's map has no {key} list")))?;
        let mine: &mut Vec<Node> = groups
            .iter_mut()
            .filter_map(|g| g.as_arr_mut())
            .find(|g| g.contains(&Node::U64(own)))
            .ok_or_else(|| E::Msg(format!("silver: the gate counter is in none of the {key}")))?;
        mine.extend(made.iter().map(|m| Node::U64(*m)));
        mine.sort_by_key(|n| if let Node::U64(v) = n { *v } else { 0 });
    }
    Ok(())
}

pub fn map_bytes(raw: &[u8], r: &Room) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    unlink(&mut y, r)?;
    let out: Vec<u8> = y.write()?;
    if Byml::parse(&out)?.root != y.root {
        return Err(E::Msg(format!("silver: the edited map of {} does not read back", r.tag)));
    }
    Ok(out)
}

pub fn swapped(seed: &SeedFile) -> BS<&'static str> {
    seed.placements.iter().filter(|(_, i)| !is_item(i)).filter_map(|(l, _)| spot(l).map(|(r, _)| r.tag)).collect()
}

pub fn stage_rooms(rf: &mut Romfs, more: &mut Vec<Out>, work: &P, seed: &SeedFile) -> Res<()> {
    for tag in &swapped(seed) {
        let r: &Room = room(tag).ok_or_else(|| E::Msg(format!("{tag} is not a silver rupee room")))?;
        for m in modules(r)? {
            crate::staging::edit_staged(rf, more, work, m, false, |raw: &[u8]| module_bytes(raw, r, m))?;
        }
        for f in r.files {
            crate::staging::edit_staged(rf, more, work, f, true, |raw: &[u8]| map_bytes(raw, r))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap as BM;
    use std::path::PathBuf as PB;

    use super::*;
    use crate::placement::hash_of;
    use crate::settings::{Settings, Value};
    use crate::slice::data::Data;
    use crate::slice::generate::{generate_data, GenOpts, Generated};
    use crate::slice::silver::{ROOMS, SETTING};

    const GROUPS: [&str; 2] = ["Logic/Obj_SilverToken_Group_Prefab_a475.logic.module.ainb", "Logic/Obj_SilverToken_FirstDemoGroup_Prefab_2b57.logic.module.ainb"];
    const STEP: &str = "TriggerDungeonRoomStepClear";
    const AI_PACK: &str = "Pack/AI.Global.Product.111.pack.zs";
    const COUNTER_AI: &str = "AI/Obj_silverRupeeCounter.root.ainb";
    const OPENS: [(&str, &str, &str, &str); 7] = [
        ("Forest", "Logic/InsideGanonCastle_Level_Room_03_Prefab_71a7.logic.module.ainb", SHUTTER, "LockPlusZ"),
        ("Forest", "Logic/InsideGanonCastle_Level_Room_03_Prefab_233d.logic.module.ainb", STEP, DRIVE),
        ("Light", "Logic/InsideGanonCastle_Level_Room_14_Prefab_9b00.logic.module.ainb", SHUTTER, "LockPlusZ"),
        ("IceBlock", "Logic/IceCavern_Level_Room_06_Prefab_c73e.logic.module.ainb", STEP, DRIVE),
        ("Well", "Logic/BottomOfTheWell_Level_Room_10_Prefab_cb30.logic.module.ainb", SHUTTER, "LockPlusZ"),
        ("Well", "Logic/BottomOfTheWell_Level_Room_10_Prefab_fa99.logic.module.ainb", STEP, DRIVE),
        ("GtgSlopes", "Logic/GerudoTrainingGround_Level_Room_02_Prefab_08f2.logic.module.ainb", STEP, DRIVE),
    ];

    fn root() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            None
        }
    }

    fn with(on: bool) -> Settings {
        let mut s: Settings = Settings::default();
        s.set(SETTING, Value::Bool(on)).unwrap();
        s
    }

    fn src_of(a: &Ainb, i: usize, k: usize, name: &str) -> i16 {
        a.input(k, a.find_in(i, k, name).unwrap()).unwrap().src
    }

    fn link(a: &mut Ainb, i: usize, name: &str, src: usize) {
        link_bool(a, i, name, src, 0).unwrap();
    }

    fn is_not(a: &Ainb, i: usize, flag: &str) -> bool {
        a.el_name(i) == NOT && or_reads(a, i) == Some(vec![flag.to_string()])
    }

    fn multi_link(a: &mut Ainb, i: usize, name: &str, from: &[usize]) {
        let at: usize = a.multi.len() / 8;
        for e in from {
            a.multi.extend_from_slice(&(*e as u16).to_le_bytes());
            a.multi.extend_from_slice(&0u16.to_le_bytes());
            a.multi.extend_from_slice(&0u32.to_le_bytes());
        }
        let g: usize = a.find_in(i, BOOL, name).unwrap();
        let src: i16 = -100 - at as i16;
        let o: usize = g * 16;
        a.ins[BOOL][o + 4..o + 6].copy_from_slice(&src.to_le_bytes());
        a.ins[BOOL][o + 6..o + 8].copy_from_slice(&(from.len() as i16).to_le_bytes());
        let b: u32 = a.pool.add(name);
        a.params[i].add_plug(0, 0, crate::ainb::Plug { a: from[0] as u32, b, extra: Vec::new() }).unwrap();
    }

    fn outs(a: &mut Ainb, i: usize, names: &[&str]) {
        let start: u32 = (a.outs[BOOL].len() / 4) as u32;
        for n in names {
            let w: u32 = a.pool.add(n);
            a.outs[BOOL].extend_from_slice(&w.to_le_bytes());
        }
        a.params[i].ioe[BOOL][2] = start;
        a.params[i].ioe[BOOL][3] = names.len() as u32;
    }

    fn tidy_outs(a: &mut Ainb) {
        let mut at: u32 = 0;
        for p in a.params.iter_mut() {
            if p.ioe[BOOL][3] == 0 {
                p.ioe[BOOL][2] = at;
            }
            at = p.ioe[BOOL][2] + p.ioe[BOOL][3];
        }
    }

    fn cut_bytes(raw: &[u8], r: &Room) -> Res<Vec<u8>> {
        let mut a: Ainb = Ainb::parse(raw)?;
        cut(&mut a, r)?;
        a.write()
    }

    fn map_of(rf: &mut Romfs, r: &Room) -> Byml {
        Byml::parse(&rf.read_zs(r.files[0]).unwrap()).unwrap()
    }

    fn room_of(y: &Byml, h: u64) -> Option<i64> {
        let a: &Node = y.root.get("Actors")?.as_arr()?.iter().find(|a| hash_of(a) == Some(h))?;
        match a.get("Dynamic")?.get("DefaultDungeonRoomIndex")? {
            Node::I32(v) => Some(i64::from(*v)),
            Node::U32(v) => Some(i64::from(*v)),
            Node::I64(v) => Some(*v),
            _ => None,
        }
    }

    fn counter_rooms(y: &Byml, r: &Room) -> BS<i64> {
        let actors: &[Node] = y.root.get("Actors").unwrap().as_arr().unwrap();
        counters(y, r).into_iter().filter_map(|i| hash_of(&actors[i])).filter_map(|h| room_of(y, h)).collect()
    }

    fn feeds(a: &Ainb, start: usize, flag: &str) -> bool {
        let mut seen: BS<usize> = BS::new();
        let mut todo: Vec<usize> = vec![start];
        while let Some(i) = todo.pop() {
            if !seen.insert(i) || seen.len() > 64 {
                continue;
            }
            if a.el_name(i) == READ && a.in_str(i, FLAG_IN) == Some(flag) {
                return true;
            }
            for k in 0..a.params[i].pl.len() {
                todo.extend(a.params[i].group(k).iter().map(|p| p.a as usize).filter(|&j| j < a.els.len()));
            }
            for k in 0..6 {
                todo.extend(a.input_ids(i, k).into_iter().filter_map(|g| a.input(k, g)).filter(|x| x.src >= 0).map(|x| x.src as usize));
            }
        }
        false
    }

    #[test]
    fn the_cut_unlinks_the_cut_flags_and_the_counter_request_only() {
        use crate::ainb::tests::{node, synth};
        let f = |v: bool| -> Vec<u8> { u32::from(v).to_le_bytes().to_vec() };
        for r in &ROOMS {
            let mut a: Ainb = synth();
            let src: usize = node(&mut a, COUNTER_EL, 0, &[]);
            let other: usize = node(&mut a, "OperateAND", 0, &[]);
            let mut sets: Vec<usize> = Vec::new();
            for flag in r.cut.iter().chain(r.solved.iter().filter(|x| !r.cut.contains(x))).chain(["SomeOtherRoom_Clear"].iter()) {
                let name: Vec<u8> = a.pool.add(flag).to_le_bytes().to_vec();
                let i: usize = node(&mut a, SETTER, 0, &[(BOOL, DRIVE, f(false)), (3, FLAG_IN, name)]);
                link(&mut a, i, DRIVE, src);
                sets.push(i);
            }
            let unlock: usize = node(&mut a, REQUEST, 0, &[(BOOL, TRIGGER, f(false))]);
            link(&mut a, unlock, TRIGGER, if r.request { src } else { other });
            let appear: usize = node(&mut a, REQUEST, 0, &[(BOOL, TRIGGER, f(false))]);
            link(&mut a, appear, TRIGGER, other);
            let read: Vec<u8> = a.pool.add(r.cut[0]).to_le_bytes().to_vec();
            node(&mut a, READ, 0, &[(3, FLAG_IN, read)]);
            assert!(crate::ainb::audit(&a).is_empty(), "{}", r.tag);
            assert_eq!(requests(&a).len(), usize::from(r.request), "{}", r.tag);
            assert!(r.cut.iter().all(|x| r.solved.contains(x)), "{}", r.tag);
            let raw: Vec<u8> = a.write().unwrap();
            let out: Vec<u8> = cut_bytes(&raw, r).unwrap();
            let b: Ainb = Ainb::parse(&out).unwrap();
            for (j, i) in sets.iter().enumerate() {
                let kept: bool = j >= r.cut.len();
                assert_eq!(src_of(&b, *i, BOOL, DRIVE) != -1, kept, "{} {j}", r.tag);
                assert_eq!(b.params[*i].group(0).len(), kept as usize, "{} {j}", r.tag);
                if !kept {
                    assert_eq!(b.input(BOOL, b.find_in(*i, BOOL, DRIVE).unwrap()).unwrap().val, f(false), "{} {j}", r.tag);
                }
            }
            assert_eq!(src_of(&b, unlock, BOOL, TRIGGER), if r.request { -1 } else { other as i16 }, "{}", r.tag);
            assert_eq!(src_of(&b, appear, BOOL, TRIGGER), other as i16, "{}", r.tag);
            assert!(requests(&b).is_empty(), "{}", r.tag);
            assert_eq!(b.find_els(READ).len(), 1);
            assert!(cut_bytes(&out, r).is_err(), "{} a second cut is refused", r.tag);
        }
        let mut a: Ainb = synth();
        let src: usize = node(&mut a, COUNTER_EL, 0, &[]);
        let name: Vec<u8> = a.pool.add(ROOMS[0].cut[0]).to_le_bytes().to_vec();
        let i: usize = node(&mut a, SETTER, 0, &[(BOOL, DRIVE, f(false)), (3, FLAG_IN, name)]);
        link(&mut a, i, DRIVE, src);
        let unlock: usize = node(&mut a, REQUEST, 0, &[(BOOL, TRIGGER, f(false))]);
        link(&mut a, unlock, TRIGGER, src);
        assert!(!ROOMS[0].request);
        assert!(cut_bytes(&a.write().unwrap(), &ROOMS[0]).is_err(), "a counter request where none is expected is refused");
    }

    #[test]
    fn each_room_module_loses_only_its_cut_flag_triggers_and_its_counter_request() {
        let Some(root) = root() else { return };
        let rf: Romfs = Romfs::open(&root).unwrap();
        for r in &ROOMS {
            let raw: Vec<u8> = rf.read(r.logic).unwrap();
            let a: Ainb = Ainb::parse(&raw).unwrap();
            let before: Vec<usize> = r.cut.iter().map(|f| setters(&a, f)).inspect(|h| assert_eq!(h.len(), 1, "{}", r.tag)).map(|h| h[0]).collect();
            let asks: Vec<usize> = requests(&a);
            assert_eq!(asks.len(), usize::from(r.request), "{}", r.tag);
            let readers: usize = a.find_els(READ).into_iter().filter(|&i| r.solved.contains(&a.in_str(i, FLAG_IN).unwrap_or(""))).count();
            assert!(readers > 0, "{} reads its flag", r.tag);
            let out: Vec<u8> = room_bytes(&raw, r).unwrap();
            let h: &Hold = hold(r).unwrap();
            if *h == Hold::Game {
                assert!(out.len() <= raw.len(), "{}", r.tag);
            }
            let b: Ainb = Ainb::parse(&out).unwrap();
            assert_eq!(a.els.len(), b.els.len(), "{}", r.tag);
            let mut held: usize = 0;
            for i in 0..a.els.len() {
                assert_eq!(a.el_name(i), b.el_name(i), "{} {i}", r.tag);
                for k in 0..6 {
                    for g in a.input_ids(i, k) {
                        let (x, y): (crate::ainb::Input, crate::ainb::Input) = (a.input(k, g).unwrap(), b.input(k, g).unwrap());
                        let set: bool = before.contains(&i) && a.s(x.name) == DRIVE;
                        let ask: bool = asks.contains(&i) && a.s(x.name) == TRIGGER;
                        let to: Option<i16> = match h {
                            Hold::Lock(m, n, _) if *m == r.logic && k == BOOL && a.el_name(i) == SHUTTER && a.s(x.name) == *n => Some(negation(&a, &lock_reads(r).unwrap()).unwrap() as i16),
                            Hold::Gate(f) if k == BOOL && a.el_name(i) == COUNTER_EL && a.s(x.name) == VANISH => Some(reads(&a, f)[0] as i16),
                            _ => None,
                        };
                        let bare: bool = k == BOOL && a.el_name(i) == SHUTTER && bars(r).unwrap().is_some_and(|(m, n)| m == r.logic && a.s(x.name) == n);
                        if bare {
                            assert_eq!((x.val.clone(), y.src, y.val.clone()), (vec![1, 0, 0, 0], -1, vec![0, 0, 0, 0]), "{} {i}", r.tag);
                        } else if let Some(s) = to {
                            assert_ne!(x.src, s, "{} {i}", r.tag);
                            assert_eq!((y.src, y.plug), (s, 0), "{} {i}", r.tag);
                            held += 1;
                        } else if k == BOOL && (set || ask) {
                            assert_eq!((y.src, y.val.clone()), (-1, vec![0, 0, 0, 0]), "{} {i}", r.tag);
                        } else {
                            assert_eq!(x, y, "{} {i} {k} {g}", r.tag);
                        }
                    }
                }
            }
            let want: bool = match h {
                Hold::Game => false,
                Hold::Lock(m, _, _) => *m == r.logic,
                Hold::Gate(..) => true,
            };
            assert_eq!(held, usize::from(want), "{}", r.tag);
            for f in r.solved {
                assert_eq!(setters(&b, f).is_empty(), r.cut.contains(f), "{} {f}", r.tag);
            }
            assert!(requests(&b).is_empty(), "{} no event request is started by a counter", r.tag);
            assert_eq!(b.find_els(READ).into_iter().filter(|&i| r.solved.contains(&b.in_str(i, FLAG_IN).unwrap_or(""))).count(), readers, "{}", r.tag);
            assert!(room_bytes(&out, r).is_err(), "{}", r.tag);
        }
    }

    #[test]
    fn the_shared_group_modules_start_their_unlock_request_from_their_counter() {
        let Some(root) = root() else { return };
        let rf: Romfs = Romfs::open(&root).unwrap();
        for g in GROUPS {
            let a: Ainb = Ainb::parse(&rf.read(g).unwrap()).unwrap();
            assert_eq!(requests(&a).len(), 1, "{g}");
            assert_eq!(a.find_els(COUNTER_EL).len(), 1, "{g}");
        }
        for r in &ROOMS {
            let a: Ainb = Ainb::parse(&rf.read(r.logic).unwrap()).unwrap();
            let shared: usize = GROUPS.iter().map(|g| a.find_els(g.trim_start_matches("Logic/").trim_end_matches(".ainb")).len()).sum();
            assert_eq!(shared > 0, !r.request, "{} gets its counter either from a shared group or from its own module", r.tag);
            assert_eq!(a.find_els(COUNTER_EL).len(), usize::from(r.request), "{}", r.tag);
        }
    }

    #[test]
    fn a_counter_with_no_link_deletes_itself_when_it_is_created() {
        let Some(root) = root() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&rf.read_zs(AI_PACK).unwrap()).unwrap();
        let a: Ainb = Ainb::parse(&crate::sarc::get(&es, COUNTER_AI).unwrap().data).unwrap();
        let [count] = a.find_els("QueryActorGetReferenceLinkDstActorCount")[..] else { panic!("one link count") };
        let [gone] = a.find_els("OneShotGenericDeleteThisActor").into_iter().filter(|&d| (0..a.els.len()).any(|s| a.input_ids(s, 0).iter().any(|g| a.input(0, *g).is_some_and(|x| x.src == count as i16)) && (0..a.params[s].pl.len()).any(|k| a.params[s].group(k).first().is_some_and(|p| p.a as usize == d)))).collect::<Vec<usize>>()[..] else {
            panic!("the selector on the link count deletes the counter on its first case")
        };
        assert_eq!(a.el_name(gone), "OneShotGenericDeleteThisActor");
        assert_eq!(a.find_els("ExecuteRupeeCounterControl").len(), 1);
    }

    #[test]
    fn each_room_map_has_its_counters_linked_to_exactly_its_spots_and_unlinks_only_them() {
        let Some(root) = root() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        for r in &ROOMS {
            for f in r.files {
                let raw: Vec<u8> = rf.read_zs(f).unwrap();
                let y: Byml = Byml::parse(&raw).unwrap();
                let hits: Vec<usize> = counters(&y, r);
                assert_eq!(hits.len(), sets(r).len(), "{} {f}", r.tag);
                assert_eq!(sets(r).iter().map(|s| s.len()).collect::<Vec<usize>>(), vec![5; sets(r).len()], "{}", r.tag);
                let out: Vec<u8> = map_bytes(&raw, r).unwrap();
                let z: Byml = Byml::parse(&out).unwrap();
                let olds: &[Node] = y.root.get("Actors").unwrap().as_arr().unwrap();
                let news: &[Node] = z.root.get("Actors").unwrap().as_arr().unwrap();
                let gate: bool = matches!(hold(r).unwrap(), Hold::Gate(_));
                assert_eq!(olds.len() + if gate { STAND_INS } else { 0 }, news.len(), "{}", r.tag);
                for (i, (a, b)) in olds.iter().zip(news).enumerate() {
                    if hits.contains(&i) {
                        let mut c: Node = a.clone();
                        if gate {
                            assert_eq!(linked(b).unwrap(), news[olds.len()..].iter().map(|n| hash_of(n).unwrap()).collect::<BS<u64>>());
                            c.set("Links", b.get("Links").unwrap().clone());
                        } else {
                            assert!(b.get("Links").is_none(), "{} {i}", r.tag);
                            c.remove("Links");
                        }
                        assert_eq!(&c, b, "{} {i}", r.tag);
                    } else {
                        assert_eq!(a, b, "{} {i}", r.tag);
                    }
                }
                assert_eq!(y.root.get("AiGroups"), z.root.get("AiGroups"), "{}", r.tag);
                assert!(map_bytes(&out, r).is_err(), "{} a second unlink is refused", r.tag);
            }
        }
    }

    #[test]
    fn the_flag_the_fifth_item_sets_is_what_opens_each_room() {
        let Some(root) = root() else { return };
        let rf: Romfs = Romfs::open(&root).unwrap();
        for r in &ROOMS {
            assert!(OPENS.iter().any(|o| o.0 == r.tag), "{}", r.tag);
        }
        for (tag, path, el, input) in OPENS {
            let r: &Room = room(tag).unwrap();
            let flag: &str = r.cut[0];
            let a: Ainb = Ainb::parse(&rf.read(path).unwrap()).unwrap();
            let [i] = a.find_els(el)[..] else { panic!("{tag} {path} has one {el}") };
            let x: crate::ainb::Input = a.input(BOOL, a.find_in(i, BOOL, input).unwrap()).unwrap();
            assert!(x.src >= 0, "{tag} {path} {input} is linked");
            assert!(feeds(&a, x.src as usize, flag), "{tag} {path}: {flag} reaches {el} {input}");
            if el == SHUTTER {
                let or: usize = x.src as usize;
                assert_eq!((a.el_name(or), x.plug), ("OperateOR", 0), "{tag} the lock is the False output of an OR");
                let from: Vec<usize> = (0..a.params[or].pl.len()).flat_map(|k| a.params[or].group(k).iter().map(|p| p.a as usize)).collect();
                assert_eq!(from.len(), 1, "{tag} the OR has one input");
                assert_eq!((a.el_name(from[0]), a.in_str(from[0], FLAG_IN)), (READ, Some(flag)), "{tag} the lock is NOT {flag}");
            }
        }
    }

    #[test]
    fn no_unlock_scene_flow_writes_game_data() {
        let Some(root) = root() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let scenes: [(&str, &[&str]); 4] = [
            ("InsideGanonCastle_CommonGimmick", &["CounterUnlock_Room03", "CounterUnlock_Room14"]),
            ("IceCavern_Gimmick", &["CounterUnlock"]),
            ("BottomOfTheWell_Gimmick", &["CounterUnlock"]),
            ("GerudoTrainingGround_Gimmick", &["GerudoTrainingGround_02_SilverToken_Unlock", "GerudoTrainingGround_02From03_SilverToken_Unlock"]),
        ];
        for (flow, entries) in scenes {
            let b: crate::bfevfl::Bf = crate::bfevfl::Bf::parse(&rf.read_zs(&format!("Event/EventFlow/{flow}.bfevfl.zs")).unwrap()).unwrap();
            let f: &crate::bfevfl::Flow = &b.flows[0];
            for e in entries {
                let st: &crate::bfevfl::Entry = f.entries.iter().find(|x| x.name == *e).unwrap_or_else(|| panic!("{flow} {e}"));
                let mut seen: BS<u16> = BS::new();
                let mut todo: Vec<u16> = std::iter::once(st.main).chain(st.subs.iter().copied()).collect();
                while let Some(i) = todo.pop() {
                    if i == crate::bfevfl::flow::NONE || !seen.insert(i) {
                        continue;
                    }
                    match &f.events[i as usize].kind {
                        crate::bfevfl::Kind::Action { next, actor, .. } => {
                            assert_ne!(f.actors[*actor as usize].name, "GameDataActor", "{flow} {e} event {i}");
                            todo.push(*next);
                        }
                        crate::bfevfl::Kind::Switch { cases, .. } => todo.extend(cases.iter().map(|c| c.ev)),
                        crate::bfevfl::Kind::Sub { next, .. } | crate::bfevfl::Kind::Join { next } => todo.push(*next),
                        crate::bfevfl::Kind::Fork { join, forks } => todo.extend(forks.iter().copied().chain(std::iter::once(*join))),
                        crate::bfevfl::Kind::SubSwitch { cases, .. } => todo.extend(cases.iter().map(|c| c.ev)),
                        crate::bfevfl::Kind::Label { .. } => {}
                    }
                }
            }
        }
    }

    #[test]
    fn the_room_edits_follow_the_swapped_spots_not_the_routed_chests() {
        let mut pl: BM<String, String> = BM::new();
        pl.insert(ROOMS[2].spots[0].0.to_string(), "Rupees (5)".to_string());
        pl.insert(ROOMS[3].spots[4].0.to_string(), "Rupee (1)".to_string());
        pl.insert("Kokiri Forest Mido Top Left Chest".to_string(), ROOMS[0].item.to_string());
        pl.insert("Kokiri Forest Mido Top Right Chest".to_string(), ROOMS[1].item.to_string());
        let seed: SeedFile = SeedFile::new("silver cut", &with(true), "oot", pl).unwrap();
        assert_eq!(swapped(&seed), BS::from([ROOMS[2].tag, ROOMS[3].tag]));
        let Some(root) = root() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let work: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/silver_cut_work");
        let mut more: Vec<Out> = Vec::new();
        stage_rooms(&mut rf, &mut more, &work, &seed).unwrap();
        let paths: BS<&str> = more.iter().map(|o| o.path.as_str()).collect();
        assert_eq!(paths, modules(&ROOMS[2]).unwrap().into_iter().chain(modules(&ROOMS[3]).unwrap()).chain([ROOMS[2].files[0], ROOMS[3].files[0]]).collect::<BS<&str>>());
        assert!(paths.contains("Logic/BottomOfTheWell_Level_Room_10_Prefab_cb30.logic.module.ainb"));
    }

    #[test]
    fn forest_and_light_share_one_map_edit_with_both_counters_unlinked() {
        let Some(root) = root() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut pl: BM<String, String> = BM::new();
        pl.insert(ROOMS[0].spots[0].0.to_string(), "Rupees (5)".to_string());
        pl.insert(ROOMS[1].spots[0].0.to_string(), "Rupees (5)".to_string());
        let seed: SeedFile = SeedFile::new("silver castle", &with(true), "oot", pl).unwrap();
        let work: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/silver_castle_work");
        let mut more: Vec<Out> = Vec::new();
        stage_rooms(&mut rf, &mut more, &work, &seed).unwrap();
        let maps: Vec<&Out> = more.iter().filter(|o| o.path == ROOMS[0].files[0]).collect();
        assert_eq!(maps.len(), 1);
        assert_eq!(ROOMS[0].files, ROOMS[1].files);
        let y: Byml = Byml::parse(&rf.zs.decompress(&maps[0].z).unwrap()).unwrap();
        assert!(counters(&y, &ROOMS[0]).is_empty() && counters(&y, &ROOMS[1]).is_empty());
        let old: Byml = Byml::parse(&rf.read_zs(ROOMS[0].files[0]).unwrap()).unwrap();
        let gone: usize = old.root.get("Actors").unwrap().as_arr().unwrap().iter().zip(y.root.get("Actors").unwrap().as_arr().unwrap()).filter(|(a, b)| a != b).count();
        assert_eq!(gone, 2);
    }

    #[test]
    fn a_built_mod_unlinks_every_room_counter_and_leaves_the_shared_groups_alone() {
        let Some(r) = root() else { return };
        let d: Data = Data::load().unwrap();
        let g: Generated = generate_data(&d, &with(true), "silver rooms build", &GenOpts::default()).unwrap();
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/silver_rooms_mods");
        let _ = std::fs::remove_dir_all(&load);
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &r, &load, "ootrr-silver-rooms", crate::modpack::Host::Longshot).unwrap();
        let romfs: PB = b.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let at = |p: &str| -> PB { p.split('/').fold(romfs.clone(), |a, s| a.join(s)) };
        for g in GROUPS {
            assert!(!at(g).exists(), "{g} is shared and stays vanilla");
        }
        for room in &ROOMS {
            let a: Ainb = Ainb::parse(&std::fs::read(at(room.logic)).unwrap()).unwrap();
            assert!(requests(&a).is_empty(), "{}", room.tag);
            for f in room.files {
                let new: Byml = Byml::parse(&rf.zs.decompress(&std::fs::read(at(f)).unwrap()).unwrap()).unwrap();
                let old: Byml = Byml::parse(&rf.read_zs(f).unwrap()).unwrap();
                assert!(counters(&new, room).is_empty(), "{}", room.tag);
                let none: Vec<Node> = Vec::new();
                let olds: &[Node] = old.root.get("Actors").and_then(|x| x.as_arr()).unwrap_or(&none);
                let news: &[Node] = new.root.get("Actors").and_then(|x| x.as_arr()).unwrap_or(&none);
                for i in counters(&old, room) {
                    let h: Option<u64> = hash_of(&olds[i]);
                    let n: &Node = news.iter().find(|x| hash_of(x) == h).unwrap();
                    let kept: usize = match hold(room).unwrap() {
                        Hold::Gate(..) => 5,
                        _ => 0,
                    };
                    assert_eq!(n.get("Links").and_then(|l| l.as_arr()).map_or(0, |l| l.len()), kept, "{}", room.tag);
                    assert!(gyaml(n).starts_with(COUNTER), "{}", room.tag);
                }
                for (name, hs) in &room.spots {
                    for h in *hs {
                        let n: &Node = news.iter().find(|x| hash_of(x) == Some(*h)).unwrap();
                        assert!(gyaml(n).starts_with("Obj_Rupee_"), "{name}");
                    }
                }
                let swapped_spots: BS<u64> = ROOMS.iter().flat_map(|x| x.spots.iter().flat_map(|s| s.1.iter().copied())).collect();
                for n in news.iter().filter(|x| gyaml(x).starts_with(COUNTER)) {
                    assert!(linked(n).is_none_or(|l| l.is_disjoint(&swapped_spots)), "{f}: a counter still ticks on a plain rupee");
                }
            }
        }
        let t: crate::rsizetable::Rst = crate::rsizetable::Rst::parse(&rf.zs.decompress(&std::fs::read(at(crate::rsizetable::TABLE_PATH)).unwrap()).unwrap()).unwrap();
        for room in &ROOMS {
            let n: u64 = std::fs::read(at(room.logic)).unwrap().len() as u64;
            assert!(t.get(room.logic).is_none_or(|s| u64::from(s) >= n), "{}", room.tag);
        }
        let _ = std::fs::remove_dir_all(&load);
    }

    #[test]
    fn every_room_has_one_hold_rule_and_every_rule_kind_is_used() {
        for r in &ROOMS {
            assert_eq!(HOLDS.iter().filter(|h| h.0 == r.tag).count(), 1, "{}", r.tag);
            if let Hold::Gate(f) = hold(r).unwrap() {
                assert!(r.solved.contains(f), "{} {f}", r.tag);
            }
        }
        assert_eq!(HOLDS.len(), ROOMS.len());
        assert!(HOLDS.iter().any(|h| h.1 == Hold::Game));
        assert!(HOLDS.iter().any(|h| matches!(h.1, Hold::Lock(..))));
        assert!(HOLDS.iter().any(|h| matches!(h.1, Hold::Gate(..))));
    }

    #[test]
    fn the_lock_links_a_free_input_to_not_the_flag_and_refuses_a_linked_one() {
        use crate::ainb::tests::{node, synth};
        let f = |v: bool| -> Vec<u8> { u32::from(v).to_le_bytes().to_vec() };
        let r: &Room = room("GtgSlopes").unwrap();
        let mut a: Ainb = synth();
        let name: Vec<u8> = a.pool.add(r.cut[0]).to_le_bytes().to_vec();
        let read: usize = node(&mut a, READ, 0, &[(3, FLAG_IN, name)]);
        outs(&mut a, read, &["Bool"]);
        let side: Vec<u8> = a.pool.add("GerudoTrainingGround_Room02_Passed_SideB").to_le_bytes().to_vec();
        let rb: usize = node(&mut a, READ, 0, &[(3, FLAG_IN, side)]);
        outs(&mut a, rb, &["Bool"]);
        let other: usize = node(&mut a, NOT, 0, &[(BOOL, "BoolMulti", f(false))]);
        outs(&mut a, other, &["False", "True"]);
        link(&mut a, other, "BoolMulti", read);
        let not: usize = node(&mut a, NOT, 0, &[(BOOL, "BoolMulti", f(false))]);
        outs(&mut a, not, &["False", "True"]);
        multi_link(&mut a, not, "BoolMulti", &[read, rb]);
        let door: usize = node(&mut a, SHUTTER, 0, &[(BOOL, "LockMinusZ", f(false)), (BOOL, "LockPlusZ", f(false))]);
        tidy_outs(&mut a);
        assert!(crate::ainb::audit(&a).is_empty(), "{:?}", crate::ainb::audit(&a));
        let want: Vec<String> = lock_reads(r).unwrap();
        assert_eq!(want, vec![r.cut[0].to_string(), "GerudoTrainingGround_Room02_Passed_SideB".to_string()]);
        assert_eq!(negation(&a, &want), Some(not), "the lock is NOT (the open flag OR entered on side B)");
        assert_eq!(negation(&a, &[r.cut[0].to_string()]), Some(other));
        assert!(!is_read(&a, not, FALSE_OUT));
        lock(&mut a, r, "LockMinusZ").unwrap();
        assert!(is_read(&a, not, FALSE_OUT), "the lock reads an output marked as read, as the game's files always do");
        assert!(!is_read(&a, not, 1) && !is_read(&a, other, FALSE_OUT));
        assert!(crate::ainb::audit(&a).is_empty());
        let x: crate::ainb::Input = a.input(BOOL, a.find_in(door, BOOL, "LockMinusZ").unwrap()).unwrap();
        assert_eq!((x.src, x.plug, x.flags), (not as i16, FALSE_OUT, 0));
        assert_eq!(src_of(&a, door, BOOL, "LockPlusZ"), -1);
        assert_eq!(a.params[door].group(0).len(), 1);
        let back: Ainb = Ainb::parse(&a.write().unwrap()).unwrap();
        assert_eq!(src_of(&back, door, BOOL, "LockMinusZ"), not as i16);
        assert!(lock(&mut a, r, "LockMinusZ").is_err(), "a linked lock is refused");
        assert!(lock(&mut a, r, "LockSideways").is_err());
        let mut plain: Ainb = synth();
        node(&mut plain, SHUTTER, 0, &[(BOOL, "LockMinusZ", f(false))]);
        assert!(lock(&mut plain, r, "LockMinusZ").is_err(), "no NOT of the flag, no lock");
        let mut bare: Ainb = synth();
        let fl: Vec<u8> = bare.pool.add(r.cut[0]).to_le_bytes().to_vec();
        let rd: usize = node(&mut bare, READ, 0, &[(3, FLAG_IN, fl)]);
        let nt: usize = node(&mut bare, NOT, 0, &[(BOOL, "BoolMulti", f(false))]);
        link(&mut bare, nt, "BoolMulti", rd);
        node(&mut bare, SHUTTER, 0, &[(BOOL, "LockMinusZ", f(false))]);
        assert!(lock(&mut bare, r, "LockMinusZ").is_err(), "a NOT with no False output to publish is refused");
    }

    fn pos(n: &Node) -> Option<[f32; 3]> {
        let v: &[Node] = n.get("Translate")?.as_arr()?;
        let f: Vec<f32> = v.iter().filter_map(|x| if let Node::F32(f) = x { Some(*f) } else { None }).collect();
        <[f32; 3]>::try_from(f).ok()
    }

    fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    }

    fn module_path(logic: &str) -> String {
        let name: &str = logic.rsplit('/').next().unwrap_or(logic);
        format!("Logic/{}", if name.ends_with(".ainb") { name.to_string() } else { format!("{name}b") })
    }

    type Bar = (u64, String, String, String, [f32; 3]);

    fn all_bars(y: &Byml) -> Vec<Bar> {
        let none: Vec<Node> = Vec::new();
        let actors: &[Node] = y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&none);
        let mut out: Vec<Bar> = Vec::new();
        for g in y.root.get("AiGroups").and_then(|g| g.as_arr()).unwrap_or(&none) {
            let Some(logic) = g.get("Logic").and_then(|l| l.as_str()) else { continue };
            let refs: &[Node] = g.get("References").and_then(|r| r.as_arr()).unwrap_or(&none);
            let str_of = |x: &Node, k: &str| -> String { x.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string() };
            for x in refs {
                if !str_of(x, "Id").starts_with("ShutterLocator_Lattice") {
                    continue;
                }
                let path: String = str_of(x, "Path");
                let pre: &str = path.split('/').next().unwrap_or("");
                let set: String = refs.iter().find(|s| str_of(s, "Path") == format!("{pre}/AiGroup")).map(|s| str_of(s, "InstanceName")).unwrap_or_default();
                let Some(Node::U64(h)) = x.get("Reference") else { continue };
                let Some(a) = actors.iter().find(|a| hash_of(a) == Some(*h)) else { continue };
                let side: String = str_of(a, "Name").trim_start_matches("SwitchShutter").to_string();
                if let Some(p) = pos(a) {
                    out.push((*h, module_path(logic), set, format!("Lock{side}"), p));
                }
            }
        }
        out
    }

    const OPEN: [(u64, &str); 2] = [(16625183292448018016, "Well basement: left open by the first version"), (6357240931969779658, "GTG slopes room: the way back to room 1")];
    const NEAR: f32 = 4.0;

    fn unheld(rf: &mut Romfs, r: &Room, after: &Byml, edits: &BM<String, Vec<u8>>, open: &[u64]) -> Vec<u64> {
        let y: Byml = map_of(rf, r);
        let actors: &[Node] = y.root.get("Actors").unwrap().as_arr().unwrap();
        let news: &[Node] = after.root.get("Actors").unwrap().as_arr().unwrap();
        let bs: Vec<Bar> = all_bars(&y);
        let mut bad: Vec<u64> = Vec::new();
        for c in counters(&y, r) {
            let h: u64 = hash_of(&actors[c]).unwrap();
            let kept: bool = news.iter().find(|x| hash_of(x) == Some(h)).and_then(linked).is_some_and(|l| !l.is_empty());
            if kept {
                println!("{} counter {h}: kept, it still stands in its doorway", r.tag);
                continue;
            }
            let at: [f32; 3] = pos(&actors[c]).unwrap();
            let near: Option<&Bar> = bs.iter().min_by(|a, b| dist(a.4, at).total_cmp(&dist(b.4, at)));
            let held: bool = match near {
                Some((bar, path, set, input, p)) if dist(*p, at) < NEAR => {
                    let raw: Vec<u8> = edits.get(path).cloned().unwrap_or_else(|| rf.read(path).unwrap());
                    let a: Ainb = Ainb::parse(&raw).unwrap();
                    let [d] = a.find_els(SHUTTER).into_iter().filter(|&i| a.prop_str(i, "InstanceName") == Some(set.as_str())).collect::<Vec<usize>>()[..] else { panic!("{path} holds one shutter set {set}") };
                    let x: crate::ainb::Input = a.input(BOOL, a.find_in(d, BOOL, input).unwrap()).unwrap();
                    let locked: bool = x.src >= 0 && x.plug == FALSE_OUT && a.el_name(x.src as usize) == NOT && or_reads(&a, x.src as usize) == Some(lock_reads(r).unwrap());
                    println!("{} counter {h}: gone, nearest bar {bar} at {:.2}, {path} {set} {input}: {}", r.tag, dist(*p, at), if locked { "NOT the open flag" } else { "free" });
                    locked
                }
                _ => {
                    println!("{} counter {h}: gone, no shutter bar within {NEAR}: nothing holds its doorway", r.tag);
                    false
                }
            };
            if !held && !open.contains(&h) {
                bad.push(h);
            }
        }
        bad
    }

    fn this_version(rf: &mut Romfs, r: &Room) -> (Byml, BM<String, Vec<u8>>) {
        let y: Byml = Byml::parse(&map_bytes(&rf.read_zs(r.files[0]).unwrap(), r).unwrap()).unwrap();
        let mut ed: BM<String, Vec<u8>> = BM::new();
        for m in modules(r).unwrap() {
            ed.insert(m.to_string(), module_bytes(&rf.read(m).unwrap(), r, m).unwrap());
        }
        (y, ed)
    }

    fn first_version(rf: &mut Romfs, r: &Room) -> (Byml, BM<String, Vec<u8>>) {
        let mut y: Byml = map_of(rf, r);
        let hits: Vec<usize> = counters(&y, r);
        let list: &mut Vec<Node> = y.root.get_mut("Actors").unwrap().as_arr_mut().unwrap();
        for i in hits {
            assert!(list[i].remove("Links"));
        }
        let mut ed: BM<String, Vec<u8>> = BM::new();
        ed.insert(r.logic.to_string(), cut_bytes(&rf.read(r.logic).unwrap(), r).unwrap());
        (y, ed)
    }

    #[test]
    fn every_doorway_a_gone_counter_held_is_locked_by_the_open_flag_or_left_open_on_purpose() {
        let Some(root) = root() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let open_first: Vec<u64> = OPEN.iter().map(|o| o.0).collect();
        let open: Vec<u64> = vec![OPEN[1].0];
        let mut now: Vec<u64> = Vec::new();
        let mut first: Vec<u64> = Vec::new();
        let mut first_claimed: Vec<u64> = Vec::new();
        for r in &ROOMS {
            let (y, ed): (Byml, BM<String, Vec<u8>>) = this_version(&mut rf, r);
            now.extend(unheld(&mut rf, r, &y, &ed, &open));
            let (y1, ed1): (Byml, BM<String, Vec<u8>>) = first_version(&mut rf, r);
            first.extend(unheld(&mut rf, r, &y1, &ed1, &open_first));
            first_claimed.extend(unheld(&mut rf, r, &y1, &ed1, &[]));
        }
        println!("unheld doorways: this version {now:?}, first version {first:?}, first version against its own claim (no door left open) {first_claimed:?}");
        assert!(now.is_empty(), "{now:?}");
        let gtg: u64 = 12823581757598790153;
        let ice: u64 = 9589276576518015200;
        assert_eq!(first.iter().copied().collect::<BS<u64>>(), BS::from([gtg, ice]), "the first version left the GTG door onward and the Ice Cavern gate unheld");
        assert_eq!(first_claimed.iter().copied().collect::<BS<u64>>(), BS::from([gtg, ice, OPEN[0].0, OPEN[1].0]), "and the Well basement door, which its doc said stayed shut");
        assert!(!now.contains(&OPEN[0].0));
    }

    #[test]
    fn the_gtg_lock_holds_only_an_entry_from_room_1_without_the_items() {
        let Some(root) = root() else { return };
        let rf: Romfs = Romfs::open(&root).unwrap();
        let r: &Room = room("GtgSlopes").unwrap();
        let Hold::Lock(m, input, _) = hold(r).unwrap() else { panic!("GTG is a lock") };
        let raw: Vec<u8> = rf.read(m).unwrap();
        let a: Ainb = Ainb::parse(&module_bytes(&raw, r, m).unwrap()).unwrap();
        let [d] = a.find_els(SHUTTER)[..] else { panic!("one shutter set") };
        let x: crate::ainb::Input = a.input(BOOL, a.find_in(d, BOOL, input).unwrap()).unwrap();
        let reads_of: Vec<String> = or_reads(&a, x.src as usize).unwrap();
        assert_eq!(reads_of, vec![r.cut[0].to_string(), "GerudoTrainingGround_Room02_Passed_SideB".to_string()]);
        let side_a: Vec<String> = vec![r.cut[0].to_string(), "GerudoTrainingGround_Room02_Passed_SideA".to_string()];
        assert!(a.find_els(NOT).into_iter().any(|i| or_reads(&a, i) == Some(side_a.clone())), "the module also has NOT (flag OR side A), not used");
        let mut locked: Vec<String> = Vec::new();
        for (side, b) in [("room 1 (side A)", false), ("room 3 (side B)", true)] {
            for flag in [false, true] {
                let lock: bool = !(flag || b);
                println!("entered from {side}, open flag {}: door to room 3 from inside {}", u8::from(flag), if lock { "LOCKED" } else { "free" });
                if lock {
                    locked.push(format!("{side} {flag}"));
                }
            }
        }
        assert_eq!(locked, vec!["room 1 (side A) false".to_string()]);
        let back: Ainb = Ainb::parse(&rf.read("Logic/GerudoTrainingGround_Level_Room_01_Prefab_dd8b.logic.module.ainb").unwrap()).unwrap();
        for d in back.find_els(SHUTTER) {
            assert_eq!(src_of(&back, d, BOOL, "LockPlusZ"), -1, "the slopes room side of the door to room 1 has no lock");
        }
    }

    fn live_sources(a: &Ainb, i: usize, seen: &mut BS<usize>, flags: &mut BS<String>) -> Res<()> {
        if !seen.insert(i) || seen.len() > 32 {
            return Ok(());
        }
        let n: &str = a.el_name(i);
        if n == READ {
            flags.insert(a.in_str(i, FLAG_IN).unwrap_or("").to_string());
            return Ok(());
        }
        if !matches!(n, "OperateOR" | "OperateAND" | "OperateInvertBool") {
            return Err(E::Msg(format!("element {i} {n} is not a live read or a plain logic gate")));
        }
        if let Some(g) = a.find_in(i, BOOL, "UpdateOnce") {
            let x: crate::ainb::Input = a.input(BOOL, g).unwrap();
            if x.src != -1 || x.val != vec![0, 0, 0, 0] {
                return Err(E::Msg(format!("element {i} {n} updates once")));
            }
        }
        for g in a.input_ids(i, BOOL) {
            let x: crate::ainb::Input = a.input(BOOL, g).unwrap();
            if a.s(x.name) == "UpdateOnce" {
                continue;
            }
            let from: Vec<usize> = if x.src >= 0 {
                vec![x.src as usize]
            } else if x.src <= -100 {
                let at: usize = (-100 - i32::from(x.src)) as usize;
                (at..at + x.plug as usize).map(|j| crate::door_open::multi_entry(a, j).unwrap().0 as usize).collect()
            } else {
                Vec::new()
            };
            for f in from {
                live_sources(a, f, seen, flags)?;
            }
        }
        Ok(())
    }

    #[test]
    fn each_room_opens_from_a_live_read_of_a_flag_the_fifth_item_sets() {
        let Some(root) = root() else { return };
        let rf: Romfs = Romfs::open(&root).unwrap();
        let doors: [(&str, &str, &str, &str); 5] = [
            ("Forest", "Logic/InsideGanonCastle_Level_Room_03_Prefab_71a7.logic.module.ainb", SHUTTER, "LockPlusZ"),
            ("Light", "Logic/InsideGanonCastle_Level_Room_14_Prefab_9b00.logic.module.ainb", SHUTTER, "LockPlusZ"),
            ("Well", "Logic/BottomOfTheWell_Level_Room_10_Prefab_cb30.logic.module.ainb", SHUTTER, "LockPlusZ"),
            ("GtgSlopes", "Logic/GerudoTrainingGround_Level_Room_02_Prefab_e14a.logic.module.ainb", SHUTTER, "LockMinusZ"),
            ("IceBlock", "Logic/IceCavern_Level_Room_06_Prefab_ef28.logic.module.ainb", COUNTER_EL, VANISH),
        ];
        for (tag, path, el, input) in doors {
            let r: &Room = room(tag).unwrap();
            let raw: Vec<u8> = rf.read(path).unwrap();
            let edited: Vec<u8> = if modules(r).unwrap().contains(&path) { module_bytes(&raw, r, path).unwrap() } else { raw };
            let a: Ainb = Ainb::parse(&edited).unwrap();
            let [i] = a.find_els(el)[..] else { panic!("{tag} one {el}") };
            let x: crate::ainb::Input = a.input(BOOL, a.find_in(i, BOOL, input).unwrap()).unwrap();
            assert!(x.src >= 0, "{tag} {input} is linked");
            let mut seen: BS<usize> = BS::new();
            let mut flags: BS<String> = BS::new();
            live_sources(&a, x.src as usize, &mut seen, &mut flags).unwrap_or_else(|e| panic!("{tag}: {e}"));
            println!("{tag} {input}: every frame from {flags:?}, no latch, nothing saved");
            assert!(flags.iter().any(|f| r.solved.contains(&f.as_str())), "{tag} reads a flag the fifth item sets");
            for f in &flags {
                assert!(r.solved.contains(&f.as_str()) || f.starts_with("GerudoTrainingGround_Room02_Passed_Side"), "{tag} {f}");
            }
        }
    }

    #[test]
    fn every_edited_input_reads_an_output_the_game_publishes() {
        let Some(root) = root() else { return };
        let rf: Romfs = Romfs::open(&root).unwrap();
        let mut game: usize = 0;
        let mut links: usize = 0;
        for p in rf.list("Logic").unwrap().into_iter().filter(|p| p.ends_with(".ainb")) {
            let Ok(a) = Ainb::parse(&rf.read(&p).unwrap()) else { continue };
            links += (0..a.els.len()).map(|i| a.input_ids(i, BOOL).into_iter().filter(|g| a.input(BOOL, *g).is_some_and(|x| x.src >= 0)).count()).sum::<usize>();
            game += unread_links(&a).len();
        }
        println!("game logic modules: {links} linked bool inputs, {game} of them read an output not marked as read");
        assert!(links > 1000);
        assert_eq!(game, 0, "the game marks every output a node links to");
        let mut before: usize = 0;
        for r in &ROOMS {
            for m in modules(r).unwrap() {
                let raw: Vec<u8> = rf.read(m).unwrap();
                let b: Ainb = Ainb::parse(&module_bytes(&raw, r, m).unwrap()).unwrap();
                assert!(unread_links(&b).is_empty(), "{} {m} {:?}", r.tag, unread_links(&b));
                let mut old: Ainb = Ainb::parse(&raw).unwrap();
                if m == r.logic {
                    cut(&mut old, r).unwrap();
                }
                if let Hold::Lock(lm, input, _) = hold(r).unwrap() {
                    if *lm == m {
                        let [door] = old.find_els(SHUTTER)[..] else { panic!("one shutter set") };
                        let not: usize = negation(&old, &lock_reads(r).unwrap()).unwrap();
                        link_bool(&mut old, door, input, not, FALSE_OUT).unwrap();
                    }
                }
                if let Hold::Gate(f) = hold(r).unwrap() {
                    if m == r.logic {
                        let [c] = old.find_els(COUNTER_EL)[..] else { panic!("one counter") };
                        let rd: usize = reads(&old, f)[0];
                        crate::open_world::skips::relink_bool(&mut old, c, VANISH, rd, 0).unwrap();
                    }
                }
                let n: usize = unread_links(&old).len();
                println!("{} {m}: the edit without marking its source output leaves {n} input(s) reading an unpublished output", r.tag);
                before += n;
            }
        }
        println!("without the mark: {before} door lock(s) of 5 rooms read an output the game's files never leave unmarked");
        assert_eq!(before, 1, "the Gerudo Training Ground lock (a guard: not reproduced in the game)");
    }

    #[test]
    fn no_game_counter_links_anything_but_silver_rupees_and_only_counters_count_links() {
        let Some(root) = root() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&rf.read_zs(AI_PACK).unwrap()).unwrap();
        let q: &[u8] = b"QueryActorGetReferenceLinkDstActorCount";
        let users: Vec<&str> = es.iter().filter(|e| e.name.ends_with(".ainb") && e.data.windows(q.len()).any(|w| w == q)).map(|e| e.name.as_str()).collect();
        assert_eq!(users, vec![COUNTER_AI]);
        let a: Ainb = Ainb::parse(&crate::sarc::get(&es, COUNTER_AI).unwrap().data).unwrap();
        let [c] = a.find_els("QueryActorGetReferenceLinkDstActorCount")[..] else { panic!("one count") };
        assert_eq!(a.input(BOOL, a.find_in(c, BOOL, "IsNoCountIfDead").unwrap()).unwrap().val, vec![1, 0, 0, 0]);
        let maps: Vec<String> = rf.list("Banc").unwrap().into_iter().filter(|f| f.ends_with(".bcett.byml.zs")).collect();
        let mut seen: BS<String> = BS::new();
        let mut n: usize = 0;
        for m in &maps {
            let y: Byml = rf.read_byml(m).unwrap();
            let none: Vec<Node> = Vec::new();
            let actors: &[Node] = y.root.get("Actors").and_then(|x| x.as_arr()).unwrap_or(&none);
            for x in actors.iter().filter(|x| gyaml(x).starts_with(COUNTER)) {
                n += 1;
                seen.insert(m.clone());
                for h in linked(x).unwrap_or_default() {
                    let t: Option<&Node> = actors.iter().find(|a| hash_of(a) == Some(h));
                    assert_eq!(t.map(gyaml), Some("Obj_RupeeToken_Silver"), "{m} {:?}", hash_of(x));
                }
            }
        }
        println!("{n} counters in {} maps, every link to a silver rupee", seen.len());
        assert_eq!((n, seen.len()), (17, 6));
        let r: &Room = room("IceBlock").unwrap();
        let y: Byml = map_of(&mut rf, r);
        let actors: &[Node] = y.root.get("Actors").unwrap().as_arr().unwrap();
        let abyss: &Node = actors.iter().find(|x| hash_of(x) == Some(8031034453736472584)).unwrap();
        assert_eq!(gyaml(abyss), "Obj_Abyss_A_01");
        assert!(abyss.get("Links").is_none() && abyss.get("Bakeable").is_none());
        let none: Vec<Node> = Vec::new();
        let gs: &[Node] = y.root.get("AiGroups").and_then(|g| g.as_arr()).unwrap_or(&none);
        assert!(!gs.iter().flat_map(|g| g.get("References").and_then(|x| x.as_arr()).unwrap_or(&none)).any(|x| x.get("Reference") == Some(&Node::U64(8031034453736472584))));
        assert_eq!(room_of(&y, 8031034453736472584), room_of(&y, 9589276576518015200));
        assert_eq!(room_of(&y, 9589276576518015200), Some(8));
        assert_eq!(room_of(&y, 6393263390422659602), None, "the floor piece has no room index");
    }

    #[test]
    fn without_the_fix_every_room_counter_finds_five_live_plain_rupees() {
        let Some(r) = root() else { return };
        let d: Data = Data::load().unwrap();
        let g: Generated = generate_data(&d, &with(true), "silver unfixed count", &GenOpts::default()).unwrap();
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/silver_unfixed_mods");
        let _ = std::fs::remove_dir_all(&load);
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &r, &load, "ootrr-silver-unfixed", crate::modpack::Host::Longshot).unwrap();
        let romfs: PB = b.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut open: usize = 0;
        for room in &ROOMS {
            let f: &str = room.files[0];
            let built: Byml = Byml::parse(&rf.zs.decompress(&std::fs::read(f.split('/').fold(romfs.clone(), |a, s| a.join(s))).unwrap()).unwrap()).unwrap();
            let old: Byml = Byml::parse(&rf.read_zs(f).unwrap()).unwrap();
            let olds: &[Node] = old.root.get("Actors").unwrap().as_arr().unwrap();
            let news: &[Node] = built.root.get("Actors").unwrap().as_arr().unwrap();
            let mut fires: usize = 0;
            for c in counters(&old, room) {
                let links: BS<u64> = linked(&olds[c]).unwrap();
                let plain: usize = links.iter().filter(|h| news.iter().find(|x| hash_of(x) == Some(**h)).is_some_and(|x| gyaml(x).starts_with("Obj_Rupee_") && !gyaml(x).starts_with("Obj_RupeeToken_Silver"))).count();
                println!("{} counter {:?}: with its vanilla links it finds {plain} of {} live plain rupees and no silver rupee", room.tag, hash_of(&olds[c]), links.len());
                assert_eq!(plain, 5, "{}", room.tag);
                fires += usize::from(plain == links.len());
            }
            open += usize::from(fires > 0);
        }
        println!("without the fix: {open} of {} rooms open on arrival with no Silver Rupee item", ROOMS.len());
        assert_eq!(open, 5);
        assert_eq!(ROOMS.len(), 5);
        let _ = std::fs::remove_dir_all(&load);
    }

    #[test]
    fn the_well_basement_side_of_its_shutter_is_locked_by_the_open_flag_and_the_corridor_side_keeps_its_lock() {
        let Some(root) = root() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let r: &Room = room("Well").unwrap();
        let Hold::Lock(m, input, _) = hold(r).unwrap() else { panic!("the Well basement door is a lock") };
        assert_eq!((*m, *input), ("Logic/BottomOfTheWell_Level_Room_10_Prefab_cb30.logic.module.ainb", "LockMinusZ"));
        let raw: Vec<u8> = rf.read(m).unwrap();
        let old: Ainb = Ainb::parse(&raw).unwrap();
        let [d0] = old.find_els(SHUTTER)[..] else { panic!("one shutter set") };
        let src_old: i16 = src_of(&old, d0, BOOL, "LockMinusZ");
        println!("Well LockMinusZ in the game's module: src {src_old}, so locked from the basement side: {}", src_old != -1);
        assert_eq!(src_old, -1);
        assert_eq!(old.input(BOOL, old.find_in(d0, BOOL, "LockMinusZ").unwrap()).unwrap().val, vec![0, 0, 0, 0]);
        let a: Ainb = Ainb::parse(&module_bytes(&raw, r, m).unwrap()).unwrap();
        let [d] = a.find_els(SHUTTER)[..] else { panic!("one shutter set") };
        let minus: i16 = src_of(&a, d, BOOL, "LockMinusZ");
        let plus: i16 = src_of(&a, d, BOOL, "LockPlusZ");
        assert!(minus >= 0 && is_not(&a, minus as usize, r.cut[0]), "LockMinusZ reads NOT the flag");
        assert!(is_not(&a, plus as usize, r.cut[0]), "the corridor side keeps NOT the flag");
        assert_eq!(a.input(BOOL, a.find_in(d, BOOL, "LockMinusZ").unwrap()).unwrap().plug, FALSE_OUT);
        let y: Byml = map_of(&mut rf, r);
        let actors: &[Node] = y.root.get("Actors").unwrap().as_arr().unwrap();
        let door: &Node = actors.iter().find(|x| hash_of(x) == Some(6524865327852541260)).unwrap();
        let near: Vec<(String, Option<i64>)> = linked(door)
            .unwrap()
            .into_iter()
            .filter_map(|h| actors.iter().find(|x| hash_of(x) == Some(h)))
            .filter(|x| gyaml(x) == "Obj_SwitchShutter_A_02")
            .map(|x| (x.get("Name").and_then(|n| n.as_str()).unwrap_or("").to_string(), hash_of(x).and_then(|h| room_of(&y, h))))
            .collect();
        assert!(near.contains(&("SwitchShutterMinusZ".to_string(), Some(9))), "{near:?}");
        assert!(near.contains(&("SwitchShutterPlusZ".to_string(), Some(10))), "{near:?}");
        assert_eq!(counter_rooms(&y, r), BS::from([9]));
    }

    #[test]
    fn the_ice_gate_counter_links_five_hidden_silver_rupees_no_spot_and_vanishes_on_the_open_flag() {
        let Some(root) = root() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let r: &Room = room("IceBlock").unwrap();
        let Hold::Gate(flag) = hold(r).unwrap() else { panic!("the Ice Cavern counter is a gate") };
        let y: Byml = map_of(&mut rf, r);
        let out: Byml = Byml::parse(&map_bytes(&rf.read_zs(r.files[0]).unwrap(), r).unwrap()).unwrap();
        let olds: &[Node] = y.root.get("Actors").unwrap().as_arr().unwrap();
        let news: &[Node] = out.root.get("Actors").unwrap().as_arr().unwrap();
        let [c] = counters(&y, r)[..] else { panic!("one counter") };
        let own: u64 = hash_of(&olds[c]).unwrap();
        let got: BS<u64> = linked(&news[c]).unwrap();
        assert_eq!(got.len(), STAND_INS);
        assert!(got.is_disjoint(&sets(r)[0]), "a rupee on a spot must not tick the gate");
        assert!(got.iter().all(|h| olds.iter().all(|a| hash_of(a) != Some(*h))));
        let y_of = |n: &Node| -> f32 {
            let Some(Node::F32(v)) = n.get("Translate").and_then(|v| v.as_arr()).map(|v| v[1].clone()) else { panic!("a height") };
            v
        };
        let floor: f32 = y_of(&olds[c]);
        for h in &got {
            let x: &Node = news.iter().find(|x| hash_of(x) == Some(*h)).unwrap();
            assert_eq!(gyaml(x), TOKEN, "only the counted kind keeps the counter alive");
            assert_eq!(x.get("Dynamic"), olds[c].get("Dynamic"));
            assert!(y_of(x) <= floor - DEPTH + 0.01, "{h} can be reached");
            for key in crate::difficulty::ambush::GROUPS {
                let groups: &[Node] = out.root.get(key).unwrap().as_arr().unwrap();
                assert!(groups.iter().any(|g| g.as_arr().is_some_and(|g| g.contains(&Node::U64(own)) && g.contains(&Node::U64(*h)))), "{key} {h}");
            }
        }
        let vanilla: Ainb = Ainb::parse(&rf.read(r.logic).unwrap()).unwrap();
        let b: Ainb = Ainb::parse(&room_bytes(&rf.read(r.logic).unwrap(), r).unwrap()).unwrap();
        let [k] = b.find_els(COUNTER_EL)[..] else { panic!("one counter") };
        assert_eq!(Some(src_of(&b, k, BOOL, VANISH) as usize), reads(&b, flag).first().copied());
        assert_ne!(src_of(&vanilla, k, BOOL, VANISH), src_of(&b, k, BOOL, VANISH));
        assert_eq!(src_of(&b, k, BOOL, "Start"), src_of(&vanilla, k, BOOL, "Start"));
        assert!(room_bytes(&b.write().unwrap(), r).is_err(), "a second edit is refused");
    }

    #[test]
    fn every_door_the_fix_locks_shows_its_bars_on_the_locked_side() {
        let Some(root) = root() else { return };
        let rf: Romfs = Romfs::open(&root).unwrap();
        let mut seen: Vec<&str> = Vec::new();
        for r in &ROOMS {
            let Some((m, input)) = bars(r).unwrap() else { continue };
            let raw: Vec<u8> = rf.read(m).unwrap();
            let old: Ainb = Ainb::parse(&raw).unwrap();
            let a: Ainb = Ainb::parse(&module_bytes(&raw, r, m).unwrap()).unwrap();
            let [d] = a.find_els(SHUTTER)[..] else { panic!("one shutter set") };
            let lock: String = input.replacen(BARS, "Lock", 1);
            let val = |x: &Ainb| -> Vec<u8> { x.input(BOOL, x.find_in(d, BOOL, &input).unwrap()).unwrap().val };
            assert_eq!((val(&old), val(&a)), (vec![1, 0, 0, 0], vec![0, 0, 0, 0]), "{}", r.tag);
            assert!(src_of(&a, d, BOOL, &lock) >= 0, "{}: the barred side {lock} is the locked side", r.tag);
            seen.push(r.tag);
        }
        assert_eq!(seen, vec!["Forest", "Light", "Well", "GtgSlopes"]);
    }

    #[test]
    fn a_build_without_the_shuffle_writes_no_room_module_or_map_edit() {
        let Some(r) = root() else { return };
        let d: Data = Data::load().unwrap();
        let g: Generated = generate_data(&d, &with(false), "silver off build", &GenOpts::default()).unwrap();
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/silver_off_mods");
        let _ = std::fs::remove_dir_all(&load);
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &r, &load, "ootrr-silver-off", crate::modpack::Host::Longshot).unwrap();
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        for room in &ROOMS {
            let p: PB = room.logic.split('/').fold(b.root.join("romfs"), |a, s| a.join(s));
            assert!(!p.exists(), "{}", room.tag);
            for f in room.files {
                let p: PB = f.split('/').fold(b.root.join("romfs"), |a, s| a.join(s));
                if p.is_file() {
                    let y: Byml = Byml::parse(&rf.zs.decompress(&std::fs::read(&p).unwrap()).unwrap()).unwrap();
                    assert_eq!(counters(&y, room).len(), sets(room).len(), "{} keeps its counters linked", room.tag);
                }
            }
        }
        let _ = std::fs::remove_dir_all(&load);
    }

    #[test]
    fn show_bars_preserves_silver_error_messages() {
        use crate::ainb::tests::{node, synth};
        let f = |v: bool| -> Vec<u8> { u32::from(v).to_le_bytes().to_vec() };
        let r: &Room = room("Forest").unwrap();
        let mut none: Ainb = synth();
        let e1: String = show_bars(&mut none, r, "InvalidLatticePlusZ").unwrap_err().to_string();
        assert_eq!(e1, format!("silver: the lock module of {} should hold one shutter set", r.tag));
        let mut a: Ainb = synth();
        let door: usize = node(&mut a, SHUTTER, 0, &[(BOOL, "InvalidLatticeMinusZ", f(false)), (BOOL, "InvalidLatticePlusZ", f(true))]);
        let e2: String = show_bars(&mut a, r, "MissingInput").unwrap_err().to_string();
        assert_eq!(e2, format!("silver: the shutter of {} has no MissingInput input", r.tag));
        let e3: String = show_bars(&mut a, r, "InvalidLatticeMinusZ").unwrap_err().to_string();
        assert_eq!(e3, format!("silver: the shutter of {} should hide its bars with a constant InvalidLatticeMinusZ", r.tag));
        show_bars(&mut a, r, "InvalidLatticePlusZ").unwrap();
        assert_eq!(a.input(BOOL, a.find_in(door, BOOL, "InvalidLatticePlusZ").unwrap()).unwrap().val, f(false));
        let e4: String = show_bars(&mut a, r, "InvalidLatticePlusZ").unwrap_err().to_string();
        assert_eq!(e4, format!("silver: the shutter of {} should hide its bars with a constant InvalidLatticePlusZ", r.tag));
    }
}
