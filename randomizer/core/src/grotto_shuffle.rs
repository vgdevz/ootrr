use std::collections::{BTreeMap as BM, BTreeSet as BS};

use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Case, Cont, Event, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::entr::logic::{have, keeps, keys_fit, reach as reach_goal, Have};
use crate::error::{Error as E, Res};
use crate::logic_json::Json as Lj;
use crate::rng::Rng;
use crate::romfs::Romfs;
use crate::rules::Rule;
use crate::settings::Settings;
use crate::slice::edit::Edited;
use crate::staging::Out;
use crate::start_state::{query_slot, slot};
use crate::world::{ExitId, LocId, Placement, RegionId, World};

pub const SETTING: &str = "grotto_shuffle";
pub const NUM: u16 = 222;
pub const KEY: &str = "Grotto ";
pub const LOGIC_KEY: &str = "grotto_shuffle_logic";
pub const NO_AP: &str = "Grotto Shuffle does not work with multiworld yet. Turn it off to make a multiworld slot.";

pub const LANDING: &str = "HidingHole_HoleEntrance";
const FALL_IN: &str = "HidingHole_FieldEntranceGo";
const ON_LEAF: &str = "HidingHole_FieldExitGo";
const OUT_TOP: &str = "HidingHole_HoleExit";
const OUT_GO: &str = "HidingHole_HoleExitGo";
pub const SURFACE: [&str; 3] = [OUT_TOP, OUT_GO, "HidingHole_HoseMovePos"];
pub const LEAF: &str = "Obj_Plant_MagicBeanLeaf_A_02";
pub const ENTRY_EVENT: &str = "HidingHole_Entry_01";
const EXIT_PREFIX: &str = "HidingHole_Exit_0";
const WARP: &str = "EventPlayerWarpToStarterLinkAnchor";
pub const FLOW: &str = "GimmickFlow_Common";
pub const GUARD: &str = "WellAreaEvent_M1194";
const IN_GROTTO: &str = "HidingHole_IsInPlayer";
pub const TRIP: &str = "OOTRR_GrottoTrip";
const CURRENT: &str = "Sequence_CurrentBanc";
pub const FALL: &str = "Event60";
const PREFIX: &str = "OOTRRGrotto";
const NEAR: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ages {
    Both,
    Child,
}

#[derive(Clone, Copy, Debug)]
pub struct Grotto {
    pub name: &'static str,
    pub folder: &'static str,
    pub at: [f32; 2],
    pub ages: Ages,
}

const fn g(name: &'static str, folder: &'static str, x: f32, z: f32, ages: Ages) -> Grotto {
    Grotto { name, folder, at: [x, z], ages }
}

pub const KAK_REDEAD_STORMS: &str = "HF Storms Grotto Near Kakariko";

pub const GROTTOS: [Grotto; 32] = [
    g("KF Storms Grotto", "KokiriForest", -51.9, -62.8, Ages::Both),
    g("LW Near Shortcuts Grotto", "LostWood", 27.8, -28.3, Ages::Both),
    g("Deku Theater", "LostWood", 3.8, -47.5, Ages::Both),
    g("LW Scrubs Grotto", "LostWood", 20.5, -75.7, Ages::Both),
    g("SFM Wolfos Grotto", "SacredForestMeadow", -1.6, 51.2, Ages::Both),
    g("SFM Fairy Grotto", "SacredForestMeadow", -4.2, 1.9, Ages::Both),
    g("SFM Storms Grotto", "SacredForestMeadow", 1.3, -85.5, Ages::Both),
    g("HF Inside Fence Grotto", "HyruleField", 39.9, 26.6, Ages::Both),
    g("HF Tektike Grotto", "HyruleField", -98.0, 17.1, Ages::Both),
    g("HF Open Grotto", "HyruleField", -13.2, 169.5, Ages::Both),
    g(KAK_REDEAD_STORMS, "HyruleField", 163.3, 27.4, Ages::Both),
    g("HF Cow Grotto", "HyruleField", -258.3, 137.9, Ages::Both),
    g("HF Grotto South of LLR Tower", "HyruleField", 39.9, 342.3, Ages::Both),
    g("HF South Gossip Stone Grotto", "HyruleField", -156.1, 338.4, Ages::Both),
    g("HF Grotto Near Zora River", "HyruleField", 179.8, 190.5, Ages::Both),
    g("LH Grotto", "HyruleField", -204.7, 455.5, Ages::Both),
    g("Kak Redead Grotto", "KakarikoVillage", -20.0, 66.0, Ages::Both),
    g("Kak Open Grotto", "KakarikoVillage", -26.8, 12.4, Ages::Both),
    g("DMT Storms Grotto", "DeathMountainTrail", -1.6, -26.1, Ages::Both),
    g("DMT Cow Grotto", "DeathMountainTrail", -13.4, -6.8, Ages::Both),
    g("GC Grotto", "GoronCity", -42.2, 29.3, Ages::Both),
    g("DMC Upper Grotto", "DeathMountainCrater", -17.4, 52.6, Ages::Both),
    g("DMC Hammer Grotto", "DeathMountainCrater", -50.8, -0.2, Ages::Both),
    g("ZR Open Grotto", "ZoraRiver", -15.7, 14.8, Ages::Both),
    g("ZR Storms Grotto", "ZoraRiver", -78.1, -16.8, Ages::Both),
    g("ZR Fairy Grotto", "ZoraRiver", 5.2, -16.3, Ages::Both),
    g("ZD Storms Grotto", "ZoraDomain", 17.0, -18.3, Ages::Both),
    g("Colossus Grotto", "DesertColossus", -115.5, -26.7, Ages::Both),
    g("GV Octorok Grotto", "GerudoValley", 11.5, 36.5, Ages::Both),
    g("GV Storms Grotto", "GerudoValley", -45.3, -29.0, Ages::Both),
    g("HC Storms Grotto", "HyruleCastle", 35.9, -106.2, Ages::Child),
    g(crate::scrubs_b::logic::GROTTO, "HyruleField", -36.4, 290.7, Ages::Child),
];

const ALTERNATIVE: [(&str, &str); 2] = [("KakarikoVillage_Adult", "Sequence_IsAlternative_KakarikoAdult"), ("ZoraDomain_Adult", "Sequence_IsAlternative_ZoraDomainAdult")];

const MOVES: [(&str, &str); 32] = [
    ("HF Storms Grotto Near Kakariko Redead Chest", KAK_REDEAD_STORMS),
    ("SFM Wolfos Grotto Chest", "SFM Wolfos Grotto"),
    ("SFM Time Block Grotto Chest", "SFM Storms Grotto"),
    ("Kak Bombable Grotto Beehive 1", "Kak Redead Grotto"),
    ("Kak Bombable Grotto Beehive 2", "Kak Redead Grotto"),
    ("Kak Bombable Grotto Beehive 3", "Kak Redead Grotto"),
    ("Kak Bombable Grotto Beehive 4", "Kak Redead Grotto"),
    ("Kak Bombable Grotto Beehive 5", "Kak Redead Grotto"),
    ("Kak Bombable Grotto Beehive 6", "Kak Redead Grotto"),
    ("Kak Bombable Grotto Beehive 7", "Kak Redead Grotto"),
    ("HF Child Zora River Waterfall Blue Rupee", "HF Grotto Near Zora River"),
    ("HF Child Zora River Waterfall Green Rupee 1", "HF Grotto Near Zora River"),
    ("HF Child Zora River Waterfall Green Rupee 2", "HF Grotto Near Zora River"),
    ("HF Child Zora River Waterfall Green Rupee 3", "HF Grotto Near Zora River"),
    ("HF Child Zora River Waterfall Green Rupee 4", "HF Grotto Near Zora River"),
    ("HF Child Zora River Waterfall Green Rupee 5", "HF Grotto Near Zora River"),
    ("HF Child Zora River Waterfall Green Rupee 6", "HF Grotto Near Zora River"),
    ("HF Child Zora River Waterfall Green Rupee 7", "HF Grotto Near Zora River"),
    ("HF Child Zora River Waterfall Green Rupee 8", "HF Grotto Near Zora River"),
    ("LLR Talons House Pot 1", "HF Cow Grotto"),
    ("LLR Front Pot 4", crate::scrubs_b::logic::GROTTO),
    ("LLR Rain Shed Pot 1", crate::scrubs_b::logic::GROTTO),
    ("LLR Rain Shed Pot 2", crate::scrubs_b::logic::GROTTO),
    ("LLR Rain Shed Pot 3", crate::scrubs_b::logic::GROTTO),
    ("SFM Adult Grass 1", "SFM Fairy Grotto"),
    ("SFM Adult Grass 6", "SFM Fairy Grotto"),
    ("SFM Child Grass 1", "SFM Fairy Grotto"),
    ("SFM Child Grass 6", "SFM Fairy Grotto"),
    ("Zora River Adult Remake Pot 1", "ZR Storms Grotto"),
    ("Zora River Adult Remake Pot 2", "ZR Storms Grotto"),
    ("Zora River Adult Remake Pot 3", "ZR Storms Grotto"),
    ("Zora River Adult Remake Pot 4", "ZR Storms Grotto"),
];

const MORE_MOVES: [(&str, &str); 4] = [
    ("Zora River Child Remake Pot 1", "ZR Storms Grotto"),
    ("Zora River Child Remake Pot 2", "ZR Storms Grotto"),
    ("Zora River Child Remake Pot 3", "ZR Storms Grotto"),
    ("Zora River Child Remake Pot 4", "ZR Storms Grotto"),
];

pub fn read(s: &Settings) -> bool {
    s.flag(SETTING).unwrap_or(false)
}

pub fn wanted(over: &[(&str, &str)]) -> bool {
    over.iter().any(|(k, v)| *k == LOGIC_KEY && *v == "true")
}

fn region_name(r: &Lj) -> Option<&str> {
    match r {
        Lj::Obj(fields) => fields.iter().find(|(k, _)| k == "region_name").and_then(|(_, v)| v.as_str()),
        _ => None,
    }
}

fn has_region(files: &[Lj], name: &str) -> bool {
    files.iter().any(|f| matches!(f, Lj::Arr(rs) if rs.iter().any(|r| region_name(r) == Some(name))))
}

fn region_mut<'a>(files: &'a mut [Lj], name: &str) -> Option<&'a mut Vec<(String, Lj)>> {
    for f in files.iter_mut() {
        let Lj::Arr(rs) = f else { continue };
        for r in rs.iter_mut() {
            if region_name(r) == Some(name) {
                if let Lj::Obj(fields) = r {
                    return Some(fields);
                }
            }
        }
    }
    None
}

fn table<'a>(fields: &'a mut Vec<(String, Lj)>, key: &str) -> &'a mut Vec<(String, Lj)> {
    if !fields.iter().any(|(k, _)| k == key) {
        fields.push((key.to_string(), Lj::Obj(Vec::new())));
    }
    match fields.iter_mut().find(|(k, _)| k == key) {
        Some((_, Lj::Obj(v))) => v,
        _ => unreachable!(),
    }
}

fn add_grotto(files: &mut [Lj], name: &str, from: &str, rule: &str) -> Res<()> {
    if has_region(files, name) {
        return Ok(());
    }
    let first: &mut Lj = files.iter_mut().find(|f| matches!(f, Lj::Arr(rs) if rs.iter().any(|r| region_name(r) == Some(from)))).ok_or_else(|| E::Msg(format!("grotto shuffle: the logic has no region {from}")))?;
    if let Lj::Arr(rs) = first {
        rs.push(Lj::Obj(vec![
            ("region_name".to_string(), Lj::Str(name.to_string())),
            ("scene".to_string(), Lj::Str(name.to_string())),
            ("exits".to_string(), Lj::Obj(vec![(from.to_string(), Lj::Str("True".to_string()))])),
        ]));
    }
    let parent: &mut Vec<(String, Lj)> = region_mut(files, from).ok_or_else(|| E::Msg(format!("grotto shuffle: the logic has no region {from}")))?;
    table(parent, "exits").push((name.to_string(), Lj::Str(rule.to_string())));
    Ok(())
}

fn take(files: &mut [Lj], loc: &str) -> Vec<String> {
    let mut rules: Vec<String> = Vec::new();
    for f in files.iter_mut() {
        let Lj::Arr(rs) = f else { continue };
        for r in rs.iter_mut() {
            let Lj::Obj(fields) = r else { continue };
            let Some((_, Lj::Obj(locs))) = fields.iter_mut().find(|(k, _)| k == "locations") else { continue };
            while let Some(i) = locs.iter().position(|(k, _)| k == loc) {
                let (_, v) = locs.remove(i);
                rules.push(v.as_str().unwrap_or("True").to_string());
            }
        }
    }
    rules
}

pub fn prepare(files: &mut [Lj]) -> Res<()> {
    add_grotto(files, KAK_REDEAD_STORMS, "Hyrule Field", "can_open_storm_grotto")?;
    add_grotto(files, crate::scrubs_b::logic::GROTTO, crate::scrubs_b::logic::FIELD, crate::scrubs_b::logic::HOLE)?;
    for (loc, to) in MOVES.iter().chain(MORE_MOVES.iter()) {
        let rules: Vec<String> = take(files, loc);
        if rules.is_empty() {
            continue;
        }
        let rule: String = if rules.len() == 1 { rules[0].clone() } else { rules.iter().map(|r| format!("({r})")).collect::<Vec<_>>().join(" or ") };
        let fields: &mut Vec<(String, Lj)> = region_mut(files, to).ok_or_else(|| E::Msg(format!("grotto shuffle: the logic has no region {to}")))?;
        table(fields, "locations").push((loc.to_string(), Lj::Str(rule)));
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pairing {
    pub to: Vec<usize>,
}

impl Pairing {
    pub fn vanilla() -> Pairing {
        Pairing { to: (0..GROTTOS.len()).collect() }
    }

    pub fn moved(&self) -> bool {
        self.to.iter().enumerate().any(|(i, t)| i != *t)
    }

    pub fn from(&self, t: usize) -> usize {
        self.to.iter().position(|x| *x == t).unwrap_or(t)
    }

    pub fn to_map(&self) -> BM<String, String> {
        self.to.iter().enumerate().map(|(i, t)| (format!("{KEY}{}", GROTTOS[i].name), GROTTOS[*t].name.to_string())).collect()
    }

    pub fn from_map(m: &BM<String, String>) -> Res<Option<Pairing>> {
        let mut to: Vec<Option<usize>> = vec![None; GROTTOS.len()];
        let mut any: bool = false;
        for (k, v) in m {
            let Some(h) = k.strip_prefix(KEY) else { continue };
            any = true;
            let i: usize = index(h).ok_or_else(|| E::Msg(format!("seed file: {h} is not a grotto this build knows")))?;
            let t: usize = index(v).ok_or_else(|| E::Msg(format!("seed file: {v} is not a grotto this build knows")))?;
            to[i] = Some(t);
        }
        if !any {
            return Ok(None);
        }
        let p: Pairing = Pairing { to: to.iter().enumerate().map(|(i, t)| t.unwrap_or(i)).collect() };
        let set: BS<usize> = p.to.iter().copied().collect();
        if set.len() != GROTTOS.len() || p.to.iter().enumerate().any(|(i, t)| GROTTOS[i].ages != GROTTOS[*t].ages) {
            return Err(E::Format("seed file: the grotto pairing does not use every grotto once within its age"));
        }
        Ok(Some(p))
    }
}

pub fn index(name: &str) -> Option<usize> {
    GROTTOS.iter().position(|g| g.name.eq_ignore_ascii_case(name))
}

pub fn is_key(k: &str) -> bool {
    k.starts_with(KEY)
}

pub fn rows(p: &Pairing) -> Vec<(String, String)> {
    GROTTOS.iter().enumerate().map(|(i, g)| (g.name.to_string(), GROTTOS[p.to[i]].name.to_string())).collect()
}

pub fn spoiler(p: &Pairing) -> String {
    let mut t: String = String::from("Grottos\n");
    for (hole, room) in rows(p) {
        t.push_str(&format!("  {hole} -> {room}\n"));
    }
    t.push('\n');
    t
}

pub fn note(p: &Pairing) -> String {
    let n: usize = p.to.iter().enumerate().filter(|(i, t)| i != *t).count();
    format!("Grotto Shuffle: {n} grotto holes lead into other grottos. Leaving a grotto takes Link back up through the hole he came in by.")
}

#[derive(Clone, Debug)]
struct Orig {
    exit: ExitId,
    to: RegionId,
    rule: Rule,
}

fn orig(w: &World, e: ExitId) -> Orig {
    Orig { exit: e, to: w.exits[e].to, rule: w.exits[e].rule.clone() }
}

#[derive(Clone, Debug)]
pub struct Wires {
    into: Vec<Vec<Orig>>,
    back: Vec<Vec<Orig>>,
    room: Vec<RegionId>,
}

pub fn wires(w: &World) -> Res<Wires> {
    let rooms: Vec<RegionId> = GROTTOS.iter().map(|g| w.region(g.name).ok_or_else(|| E::Msg(format!("grotto shuffle: the logic has no region {}", g.name)))).collect::<Res<_>>()?;
    let set: BS<RegionId> = rooms.iter().copied().collect();
    let mut into: Vec<Vec<Orig>> = Vec::new();
    let mut back: Vec<Vec<Orig>> = Vec::new();
    for (i, r) in rooms.iter().enumerate() {
        let ins: Vec<Orig> = (0..w.exits.len()).filter(|e| w.exits[*e].to == *r && !set.contains(&w.exits[*e].from)).map(|e| orig(w, e)).collect();
        if ins.is_empty() {
            return Err(E::Msg(format!("grotto shuffle: nothing in the logic leads into {}", GROTTOS[i].name)));
        }
        let outs: Vec<Orig> = w.regions[*r].exits.iter().copied().filter(|e| !set.contains(&w.exits[*e].to)).map(|e| orig(w, e)).collect();
        if outs.is_empty() {
            return Err(E::Msg(format!("grotto shuffle: {} has no way out in the logic", GROTTOS[i].name)));
        }
        into.push(ins);
        back.push(outs);
    }
    Ok(Wires { into, back, room: rooms })
}

pub fn wire(w: &mut World, x: &Wires, p: &Pairing) {
    for o in x.into.iter().flatten().chain(x.back.iter().flatten()) {
        w.exits[o.exit].to = o.to;
        w.exits[o.exit].rule = o.rule.clone();
    }
    for (i, ins) in x.into.iter().enumerate() {
        let t: usize = p.to[i];
        if t == i {
            continue;
        }
        for o in ins {
            w.exits[o.exit].to = x.room[t];
        }
        let home: RegionId = x.back[i][0].to;
        for o in &x.back[t] {
            w.exits[o.exit].to = home;
        }
    }
}

fn roll(r: &mut Rng) -> Pairing {
    let mut to: Vec<usize> = (0..GROTTOS.len()).collect();
    for ages in [Ages::Both, Ages::Child] {
        let group: Vec<usize> = (0..GROTTOS.len()).filter(|i| GROTTOS[*i].ages == ages).collect();
        let mut left: Vec<usize> = group.clone();
        for i in group {
            let k: usize = r.below(left.len() as u64) as usize;
            to[i] = left.swap_remove(k);
        }
    }
    Pairing { to }
}

pub const TRIES: u32 = 300;

pub fn choose(s: &Settings, w: &mut World, seed: &str, pool: &Placement, free: &[LocId]) -> Res<Option<Pairing>> {
    if !read(s) {
        return Ok(None);
    }
    let x: Wires = wires(w)?;
    let h: Have = have(w, pool, free);
    let (won, base): (bool, Vec<bool>) = reach_goal(w, &h);
    if !won {
        return Err(E::Format("grotto shuffle: the logic cannot reach the goal even before the grottos move"));
    }
    let mut r: Rng = Rng::from_text(&format!("{seed}/grottos"));
    for _ in 0..TRIES {
        let p: Pairing = roll(&mut r);
        if !p.moved() {
            continue;
        }
        wire(w, &x, &p);
        let (ok, got): (bool, Vec<bool>) = reach_goal(w, &h);
        if ok && keeps(&base, &got) && keys_fit(w, &h) {
            return Ok(Some(p));
        }
    }
    wire(w, &x, &Pairing::vanilla());
    Err(E::Msg(format!("grotto shuffle: no grotto pairing kept the seed beatable in {TRIES} tries, try another seed text")))
}

pub fn restore(w: &mut World, m: &BM<String, String>) -> Res<()> {
    let Some(p) = Pairing::from_map(m)? else { return Ok(()) };
    let x: Wires = wires(w)?;
    wire(w, &x, &p);
    Ok(())
}

fn hash(a: &Node) -> Option<u64> {
    match a.get("Hash") {
        Some(Node::U64(h)) => Some(*h),
        _ => None,
    }
}

fn names(y: &Byml) -> BM<u64, String> {
    let mut m: BM<u64, String> = BM::new();
    for a in y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[]) {
        let n: Option<&str> = a.get("Name").and_then(|n| n.as_str()).or_else(|| a.get("Gyaml").and_then(|n| n.as_str()));
        if let (Some(h), Some(n)) = (hash(a), n) {
            m.insert(h, n.to_string());
        }
    }
    m
}

fn actor<'a>(y: &'a Byml, h: u64) -> Res<&'a Node> {
    y.root.get("Actors").and_then(|a| a.as_arr()).and_then(|v| v.iter().find(|a| hash(a) == Some(h))).ok_or_else(|| E::Msg(format!("grotto shuffle: actor {h} is not in the map")))
}

fn actor_mut(y: &mut Byml, h: u64) -> Res<&mut Node> {
    y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).and_then(|v| v.iter_mut().find(|a| hash(a) == Some(h))).ok_or_else(|| E::Msg(format!("grotto shuffle: actor {h} is not in the map")))
}

fn links(y: &Byml, h: u64) -> Res<Vec<u64>> {
    Ok(actor(y, h)?
        .get("Links")
        .and_then(|l| l.as_arr())
        .unwrap_or(&[])
        .iter()
        .filter_map(|l| match l.get("Dst") {
            Some(Node::U64(d)) => Some(*d),
            _ => None,
        })
        .collect())
}

fn named(y: &Byml, n: &BM<u64, String>, h: u64, name: &str) -> Res<u64> {
    let hits: Vec<u64> = links(y, h)?.into_iter().filter(|d| n.get(d).map(String::as_str) == Some(name)).collect();
    match hits.as_slice() {
        [d] => Ok(*d),
        _ => Err(E::Msg(format!("grotto shuffle: actor {h} links {} anchors named {name}", hits.len()))),
    }
}

fn leaf(y: &Byml, n: &BM<u64, String>, h: u64) -> Res<Option<u64>> {
    Ok(links(y, h)?.into_iter().find(|d| n.get(d).map(String::as_str) == Some(LEAF)))
}

fn link_list(y: &mut Byml, h: u64) -> Res<&mut Vec<Node>> {
    actor_mut(y, h)?.get_mut("Links").and_then(|l| l.as_arr_mut()).ok_or_else(|| E::Msg(format!("grotto shuffle: actor {h} has no links")))
}

fn relink(y: &mut Byml, h: u64, from: u64, to: u64) -> Res<()> {
    let ls: &mut Vec<Node> = link_list(y, h)?;
    let l: &mut Node = ls.iter_mut().find(|l| matches!(l.get("Dst"), Some(Node::U64(d)) if *d == from)).ok_or_else(|| E::Msg(format!("grotto shuffle: actor {h} has no link to {from}")))?;
    l.set("Dst", Node::U64(to));
    Ok(())
}

fn set_leaf(y: &mut Byml, h: u64, old: Option<u64>, new: Option<u64>) -> Res<()> {
    if old == new {
        return Ok(());
    }
    let ls: &mut Vec<Node> = link_list(y, h)?;
    let at: Option<usize> = old.and_then(|o| ls.iter().position(|l| matches!(l.get("Dst"), Some(Node::U64(d)) if *d == o)));
    match (at, new) {
        (Some(i), Some(to)) => {
            ls[i].set("Dst", Node::U64(to));
        }
        (Some(i), None) => {
            ls.remove(i);
        }
        (None, Some(to)) => {
            let mut l: Node = ls.first().cloned().ok_or(E::Format("grotto shuffle: a hole has no link to copy"))?;
            l.set("Dst", Node::U64(to));
            ls.push(l);
        }
        (None, None) => {}
    }
    Ok(())
}

fn floats(a: &Node, key: &str) -> Option<[f32; 3]> {
    let t = a.get(key)?.as_arr()?;
    let f = |n: &Node| match n {
        Node::F32(v) => Some(*v),
        Node::F64(v) => Some(*v as f32),
        _ => None,
    };
    Some([f(t.first()?)?, f(t.get(1)?)?, f(t.get(2)?)?])
}

fn yaw(rot: [f32; 3]) -> f32 {
    let flipped = |v: f32| (v.abs() - std::f32::consts::PI).abs() < 0.01;
    if flipped(rot[0]) && flipped(rot[2]) {
        std::f32::consts::PI - rot[1]
    } else {
        rot[1]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub pos: [f32; 3],
    pub yaw: f32,
}

#[derive(Clone, Debug)]
pub struct Site {
    pub grotto: usize,
    pub variant: String,
    pub file: String,
    pub entry: u64,
    pub exit: u64,
    pub exit_event: String,
    pub landing: Spot,
    pub surface: Spot,
}

impl Site {
    fn child(&self) -> bool {
        self.variant.contains("_Child") || (!self.variant.contains("_Adult") && GROTTOS[self.grotto].ages == Ages::Child)
    }

    fn alternative(&self) -> bool {
        self.variant.ends_with("_Alternative")
    }
}

fn event_of(a: &Node) -> &str {
    a.get("Dynamic").and_then(|d| d.get("RequestEventName")).and_then(|s| s.as_str()).unwrap_or("")
}

fn anchor_spot(y: &Byml, h: u64) -> Res<Spot> {
    let a: &Node = actor(y, h)?;
    let pos: [f32; 3] = floats(a, "Translate").ok_or(E::Format("grotto shuffle: an anchor has no position"))?;
    let rot: [f32; 3] = floats(a, "Rotate").unwrap_or([0.0; 3]);
    Ok(Spot { pos, yaw: yaw(rot) })
}

fn find_hole(y: &Byml, n: &BM<u64, String>, at: [f32; 2], events: impl Fn(&str) -> bool, anchor: &str) -> Res<Option<u64>> {
    let actors: &[Node] = y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[]);
    for a in actors.iter().filter(|a| events(event_of(a))) {
        let Some(h) = hash(a) else { continue };
        let Ok(d) = named(y, n, h, anchor) else { continue };
        let p: [f32; 3] = anchor_spot(y, d)?.pos;
        if (p[0] - at[0]).abs() < 1.5 && (p[2] - at[1]).abs() < 1.5 {
            return Ok(Some(h));
        }
    }
    Ok(None)
}

fn sites_in(y: &Byml, file: &str, variant: &str) -> Res<Vec<Site>> {
    let n: BM<u64, String> = names(y);
    let mut out: Vec<Site> = Vec::new();
    for (i, gr) in GROTTOS.iter().enumerate() {
        if !file.starts_with(&format!("Banc/{}/", gr.folder)) {
            continue;
        }
        let entry: Option<u64> = find_hole(y, &n, gr.at, |e| e == ENTRY_EVENT, LANDING)?;
        let exit: Option<u64> = find_hole(y, &n, gr.at, |e| e.starts_with(EXIT_PREFIX), ON_LEAF)?;
        let (entry, exit): (u64, u64) = match (entry, exit) {
            (Some(a), Some(b)) => (a, b),
            (None, None) => continue,
            _ => return Err(E::Msg(format!("grotto shuffle: {} in {file} has a hole without its plant or a plant without its hole", gr.name))),
        };
        let landing: Spot = anchor_spot(y, named(y, &n, entry, LANDING)?)?;
        let surface: Spot = anchor_spot(y, named(y, &n, exit, OUT_GO)?)?;
        out.push(Site { grotto: i, variant: variant.to_string(), file: file.to_string(), entry, exit, exit_event: event_of(actor(y, exit)?).to_string(), landing, surface });
    }
    Ok(out)
}

fn statics(rf: &Romfs) -> Res<Vec<(String, String)>> {
    let folders: BS<&str> = GROTTOS.iter().map(|g| g.folder).collect();
    let mut out: Vec<(String, String)> = Vec::new();
    for f in folders {
        for p in rf.list(&format!("Banc/{f}"))? {
            let p: String = p.replace('\\', "/");
            let Some(name) = p.rsplit('/').next() else { continue };
            let Some(variant) = name.strip_suffix("_Static.bcett.byml.zs") else { continue };
            out.push((format!("Banc/{f}/{name}"), variant.to_string()));
        }
    }
    Ok(out)
}

pub fn sites(rf: &mut Romfs) -> Res<Vec<Site>> {
    let mut out: Vec<Site> = Vec::new();
    for (file, variant) in statics(rf)? {
        let y: Byml = Byml::parse(&rf.read_zs(&file)?)?;
        out.extend(sites_in(&y, &file, &variant)?);
    }
    for (i, gr) in GROTTOS.iter().enumerate() {
        if !out.iter().any(|s| s.grotto == i) {
            return Err(E::Msg(format!("grotto shuffle: {} has no hole in the game files", gr.name)));
        }
    }
    Ok(out)
}

#[derive(Clone, Debug)]
pub struct Dest {
    pub map: String,
    pub alt: Option<(String, String)>,
    pub spot: Spot,
}

#[derive(Clone, Debug)]
pub struct Trip {
    pub id: i32,
    pub event: String,
    pub map: String,
    pub marker: String,
    pub enter: bool,
    pub to: Dest,
}

fn dest(sites: &[Site], grotto: usize, child: bool, landing: bool) -> Res<Dest> {
    let pick = |alt: bool| sites.iter().find(|s| s.grotto == grotto && s.child() == child && s.alternative() == alt);
    let main: &Site = pick(false).ok_or_else(|| E::Msg(format!("grotto shuffle: {} has no {} map", GROTTOS[grotto].name, if child { "child" } else { "adult" })))?;
    let alt: Option<(String, String)> = pick(true).and_then(|a| ALTERNATIVE.iter().find(|(m, _)| *m == main.variant).map(|(_, flag)| (flag.to_string(), a.variant.clone())));
    let spot: Spot = if landing { ahead(main.landing, STEP) } else { main.surface };
    Ok(Dest { map: main.variant.clone(), alt, spot })
}

/// How far in front of the grotto's plant Link lands after a hole on another map.
const STEP: f32 = 2.5;

/// The spot `d` ahead of `s` along its facing, so Link lands off the plant and walks on facing
/// the way the grotto's own landing faces.
fn ahead(s: Spot, d: f32) -> Spot {
    Spot { pos: [s.pos[0] + d * s.yaw.sin(), s.pos[1], s.pos[2] + d * s.yaw.cos()], yaw: s.yaw }
}

fn marker_in(i: usize) -> String {
    format!("{PREFIX}In{i}")
}

fn marker_out(i: usize) -> String {
    format!("{PREFIX}Out{i}")
}

fn same_map(sites: &[Site], a: usize, b: usize) -> bool {
    GROTTOS[a].folder == GROTTOS[b].folder && sites.iter().filter(|s| s.grotto == a).all(|s| sites.iter().any(|t| t.grotto == b && t.file == s.file))
}

pub fn trips(sites: &[Site], p: &Pairing) -> Res<Vec<Trip>> {
    let mut out: Vec<Trip> = Vec::new();
    for (i, t) in p.to.iter().copied().enumerate() {
        if t == i || same_map(sites, i, t) {
            continue;
        }
        for s in sites.iter().filter(|s| s.grotto == i) {
            let id: i32 = out.len() as i32 + 1;
            out.push(Trip { id, event: ENTRY_EVENT.to_string(), map: s.variant.clone(), marker: marker_in(i), enter: true, to: dest(sites, t, s.child(), true)? });
        }
        for s in sites.iter().filter(|s| s.grotto == t) {
            let id: i32 = out.len() as i32 + 1;
            out.push(Trip { id, event: s.exit_event.clone(), map: s.variant.clone(), marker: marker_out(t), enter: false, to: dest(sites, i, s.child(), false)? });
        }
    }
    Ok(out)
}

fn new_hash(name: &str) -> u64 {
    (u64::from(crate::murmur::murmur3_32(name.as_bytes(), 0)) << 32) | u64::from(crate::murmur::murmur3_32(name.as_bytes(), 1))
}

pub fn add_marker(y: &mut Byml, h: u64, from: &str, name: &str) -> Res<()> {
    let n: BM<u64, String> = names(y);
    let src: u64 = named(y, &n, h, from)?;
    let new: u64 = new_hash(name);
    let actors: &mut Vec<Node> = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).ok_or(E::Format("grotto shuffle: the map has no actors"))?;
    if actors.iter().any(|a| hash(a) == Some(new)) {
        return Ok(());
    }
    let mut anchor: Node = actors.iter().find(|a| hash(a) == Some(src)).cloned().ok_or(E::Format("grotto shuffle: an anchor is missing"))?;
    anchor.set("Hash", Node::U64(new));
    anchor.set("Name", Node::Str(name.to_string()));
    if let Some(ph) = anchor.get_mut("Phive").and_then(|p| p.get_mut("Placement")) {
        ph.set("ID", Node::U64(new));
    }
    actors.push(anchor);
    let ls: &mut Vec<Node> = link_list(y, h)?;
    let mut l: Node = ls.first().cloned().ok_or(E::Format("grotto shuffle: a hole has no link to copy"))?;
    l.set("Dst", Node::U64(new));
    ls.push(l);
    Ok(())
}

struct Ends {
    landing: u64,
    leaf: Option<u64>,
    surface: [u64; 3],
}

fn ends(y: &Byml, s: &Site) -> Res<Ends> {
    let n: BM<u64, String> = names(y);
    let landing: u64 = named(y, &n, s.entry, LANDING)?;
    let mut surface: [u64; 3] = [0; 3];
    for (i, a) in SURFACE.iter().enumerate() {
        surface[i] = named(y, &n, s.exit, a)?;
    }
    Ok(Ends { landing, leaf: leaf(y, &n, s.exit)?, surface })
}

pub fn edit_map(y: &mut Byml, file: &str, sites: &[Site], p: &Pairing) -> Res<usize> {
    let here: Vec<&Site> = sites.iter().filter(|s| s.file == file).collect();
    let mut old: BM<usize, Ends> = BM::new();
    for s in &here {
        old.insert(s.grotto, ends(y, s)?);
    }
    let mut n: usize = 0;
    for s in &here {
        let i: usize = s.grotto;
        let t: usize = p.to[i];
        if t == i {
            continue;
        }
        if same_map(sites, i, t) {
            let to: &Site = here.iter().find(|x| x.grotto == t).ok_or(E::Format("grotto shuffle: a same-map grotto is missing"))?;
            let (f, d): (&Ends, &Ends) = (&old[&i], &old[&t]);
            let names_now: BM<u64, String> = names(y);
            let now: u64 = named(y, &names_now, s.entry, LANDING)?;
            relink(y, s.entry, now, d.landing)?;
            let had: Option<u64> = leaf(y, &names_now, s.entry)?;
            set_leaf(y, s.entry, had, d.leaf)?;
            for (k, a) in SURFACE.iter().enumerate() {
                let cur: u64 = named(y, &names_now, to.exit, a)?;
                relink(y, to.exit, cur, f.surface[k])?;
            }
            n += 1;
            continue;
        }
        add_marker(y, s.entry, FALL_IN, &marker_in(i))?;
        n += 1;
    }
    for s in &here {
        let t: usize = s.grotto;
        let i: usize = p.from(t);
        if i != t && !same_map(sites, i, t) {
            add_marker(y, s.exit, ON_LEAF, &marker_out(t))?;
            n += 1;
        }
    }
    Ok(n)
}

pub fn apply_maps(rf: &mut Romfs, p: &Pairing, edits: &mut Vec<Edited>) -> Res<usize> {
    let all: Vec<Site> = sites(rf)?;
    let files: BS<String> = all.iter().map(|s| s.file.clone()).collect();
    let mut n: usize = 0;
    for file in files {
        let at: Option<usize> = edits.iter().position(|e| e.file == file);
        let (raw, old): (Vec<u8>, usize) = match at {
            Some(i) => (edits[i].bytes.clone(), edits[i].old_len),
            None => {
                let b: Vec<u8> = rf.read_zs(&file)?;
                let len: usize = b.len();
                (b, len)
            }
        };
        let mut y: Byml = Byml::parse(&raw)?;
        let done: usize = edit_map(&mut y, &file, &all, p)?;
        if done == 0 {
            continue;
        }
        n += done;
        let bytes: Vec<u8> = y.write()?;
        match at {
            Some(i) => edits[i].bytes = bytes,
            None => edits.push(Edited { file: file.clone(), old_len: old, bytes, hits: Vec::new(), used: Vec::new(), hearts: Vec::new(), wraps: Vec::new(), touched: Vec::new() }),
        }
    }
    Ok(n)
}

fn idx(n: usize) -> Res<u16> {
    u16::try_from(n).ok().filter(|v| *v != NONE).ok_or(E::Format("grotto shuffle: the flow has too many events"))
}

fn push(f: &mut Flow, kind: Kind) -> Res<u16> {
    let i: u16 = idx(f.events.len())?;
    f.events.push(Event { name: format!("{PREFIX}{i}"), kind });
    Ok(i)
}

fn cont(items: Vec<(&str, Val)>) -> Cont {
    Cont { items: items.into_iter().map(|(k, v)| (k.to_string(), v)).collect() }
}

fn flow_mut(b: &mut Bf) -> Res<&mut Flow> {
    b.flows.iter_mut().find(|f| f.name == FLOW).ok_or(E::Format("grotto shuffle: the grotto flow is missing"))
}

pub fn patch_entry(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = flow_mut(b)?;
    if f.events.iter().any(|e| e.name.starts_with(PREFIX)) {
        return Ok(());
    }
    let i: usize = f.events.iter().position(|e| e.name == FALL).ok_or(E::Format("grotto shuffle: the grotto entry has no landing"))?;
    let set: (u16, u16) = slot(f, "GameDataActor", "EventTriggerSetGameDataBool")?;
    let wait: (u16, u16) = slot(f, "GameSystemActor", "EventWait")?;
    let old: Event = f.events[i].clone();
    let fall: u16 = push(f, old.kind)?;
    let c: Cont = cont(vec![("GameDataName", Val::Str(GUARD.to_string())), ("Index", Val::Int(-1)), ("Value", Val::Bool(1))]);
    let guard: u16 = push(f, Kind::Action { next: fall, actor: set.0, act: set.1, params: Some(c) })?;
    let w: Cont = cont(vec![("IsWaitEnd", Val::Bool(1)), ("Frames", Val::Int(10))]);
    f.events[i].kind = Kind::Action { next: guard, actor: wait.0, act: wait.1, params: Some(w) };
    Ok(())
}

fn walk(f: &Flow, start: u16) -> Vec<u16> {
    let mut seen: BS<u16> = BS::new();
    let mut todo: Vec<u16> = vec![start];
    let mut out: Vec<u16> = Vec::new();
    while let Some(i) = todo.pop() {
        if i == NONE || usize::from(i) >= f.events.len() || !seen.insert(i) {
            continue;
        }
        out.push(i);
        match &f.events[usize::from(i)].kind {
            Kind::Action { next, .. } | Kind::Join { next } | Kind::Sub { next, .. } => todo.push(*next),
            Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => todo.extend(cases.iter().map(|c| c.ev)),
            Kind::Fork { forks, join } => {
                todo.extend(forks.iter().copied());
                todo.push(*join);
            }
            Kind::Label { .. } => {}
        }
    }
    out
}

fn warp_of(f: &Flow, entry: &str, anchor: &str) -> Res<u16> {
    let e = f.entries.iter().find(|e| e.name == entry).ok_or_else(|| E::Msg(format!("grotto shuffle: the flow has no {entry}")))?;
    let hits: Vec<u16> = walk(f, e.main)
        .into_iter()
        .filter(|i| match &f.events[usize::from(*i)].kind {
            Kind::Action { actor, act, params: Some(c), .. } => {
                f.actors.get(usize::from(*actor)).and_then(|a| a.actions.get(usize::from(*act))).map(String::as_str) == Some(WARP)
                    && c.items.iter().any(|(k, v)| k == "InstanceName" && matches!(v, Val::Str(s) if s == anchor))
            }
            _ => false,
        })
        .collect();
    match hits.as_slice() {
        [i] => Ok(*i),
        _ => Err(E::Msg(format!("grotto shuffle: {entry} has {} warps to {anchor}", hits.len()))),
    }
}

fn redirect_before(f: &mut Flow, old: u16, new: u16, below: usize) {
    for e in f.events.iter_mut().take(below) {
        let fix = |x: &mut u16| {
            if *x == old {
                *x = new;
            }
        };
        match &mut e.kind {
            Kind::Action { next, .. } | Kind::Join { next } | Kind::Sub { next, .. } => fix(next),
            Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => cases.iter_mut().for_each(|c| fix(&mut c.ev)),
            Kind::Fork { forks, .. } => forks.iter_mut().for_each(fix),
            Kind::Label { .. } => {}
        }
    }
}

struct Slots {
    is_map: (u16, u16),
    is_bool: (u16, u16),
    is_int: (u16, u16),
    near: (u16, u16),
    set_bool: (u16, u16),
    set_int: (u16, u16),
    leave: (u16, u16),
    go: (u16, u16),
}

fn slots(f: &mut Flow) -> Res<Slots> {
    Ok(Slots {
        is_map: query_slot(f, "GameDataActor", "EventQueryIsGameDataString64")?,
        is_bool: query_slot(f, "GameDataActor", "EventQueryIsGameDataBool")?,
        is_int: query_slot(f, "GameDataActor", "EventQueryIsGameDataInt")?,
        near: query_slot(f, "GameSystemActor", "EventQueryIsDistanceBetweenActorsClose")?,
        set_bool: slot(f, "GameDataActor", "EventTriggerSetGameDataBool")?,
        set_int: slot(f, "GameDataActor", "EventTriggerSetGameDataInt")?,
        leave: slot(f, "GameSystemActor", "EventTriggerLeaveGameSafetySection")?,
        go: slot(f, "GameSystemActor", "EventReserveBancChange")?,
    })
}

fn trip_int(v: i32) -> Cont {
    cont(vec![("GameDataName", Val::Str(TRIP.to_string())), ("Index", Val::Int(-1)), ("Value", Val::Int(v))])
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
        ("NextStartRot", Val::Floats(vec![0.0, s.yaw, 0.0])),
    ])
}

fn identify(f: &mut Flow, k: &Slots, entry: &str, list: &[&Trip]) -> Res<()> {
    let n: usize = f.entries.iter().position(|e| e.name == entry).ok_or_else(|| E::Msg(format!("grotto shuffle: the flow has no {entry}")))?;
    let rest: u16 = f.entries[n].main;
    let mut next: u16 = push(f, Kind::Action { next: rest, actor: k.set_int.0, act: k.set_int.1, params: Some(trip_int(0)) })?;
    for t in list.iter().rev() {
        let set: u16 = push(f, Kind::Action { next: rest, actor: k.set_int.0, act: k.set_int.1, params: Some(trip_int(t.id)) })?;
        let q: Cont = cont(vec![
            ("ActorNameA", Val::Str("Player_Event".to_string())),
            ("InstanceNameA", Val::Str(String::new())),
            ("IsAnchorActorA", Val::Bool(0)),
            ("ActorNameB", Val::Str("DestinationAnchor".to_string())),
            ("InstanceNameB", Val::Str(t.marker.clone())),
            ("IsAnchorActorB", Val::Bool(1)),
            ("IsTargetPlayingAllEvent", Val::Bool(0)),
            ("CheckDistance", Val::Float(NEAR)),
        ]);
        let near: u16 = push(f, Kind::Switch { actor: k.near.0, query: k.near.1, cases: vec![Case { val: 0, ev: set }, Case { val: 1, ev: next }], params: Some(q) })?;
        let c: Cont = cont(vec![("Index", Val::Int(-1)), ("GameDataName", Val::Str(CURRENT.to_string())), ("Value", Val::Str(t.map.clone()))]);
        next = push(f, Kind::Switch { actor: k.is_map.0, query: k.is_map.1, cases: vec![Case { val: 0, ev: near }, Case { val: 1, ev: next }], params: Some(c) })?;
    }
    f.entries[n].main = next;
    Ok(())
}

fn travel(f: &mut Flow, k: &Slots, t: &Trip) -> Res<u16> {
    let main: u16 = push(f, Kind::Action { next: NONE, actor: k.go.0, act: k.go.1, params: Some(change(&t.to.map, &t.to.spot)) })?;
    let pick: u16 = match &t.to.alt {
        Some((flag, alt)) => {
            let other: u16 = push(f, Kind::Action { next: NONE, actor: k.go.0, act: k.go.1, params: Some(change(alt, &t.to.spot)) })?;
            let c: Cont = cont(vec![("Index", Val::Int(-1)), ("GameDataName", Val::Str(flag.clone()))]);
            push(f, Kind::Switch { actor: k.is_bool.0, query: k.is_bool.1, cases: vec![Case { val: 0, ev: other }, Case { val: 1, ev: main }], params: Some(c) })?
        }
        None => main,
    };
    let leave: u16 = push(f, Kind::Action { next: pick, actor: k.leave.0, act: k.leave.1, params: None })?;
    let g: Cont = cont(vec![("GameDataName", Val::Str(GUARD.to_string())), ("Index", Val::Int(-1)), ("Value", Val::Bool(u32::from(t.enter)))]);
    let guard: u16 = push(f, Kind::Action { next: leave, actor: k.set_bool.0, act: k.set_bool.1, params: Some(g) })?;
    push(f, Kind::Action { next: guard, actor: k.set_int.0, act: k.set_int.1, params: Some(trip_int(0)) })
}

fn divert(f: &mut Flow, k: &Slots, entry: &str, anchor: &str, list: &[&Trip]) -> Res<()> {
    let warp: u16 = warp_of(f, entry, anchor)?;
    let below: usize = f.events.len();
    let mut next: u16 = warp;
    for t in list.iter().rev() {
        let go: u16 = travel(f, k, t)?;
        let cases: Vec<Case> = vec![Case { val: 0, ev: next }, Case { val: 1, ev: go }, Case { val: 2, ev: next }];
        next = push(f, Kind::Switch { actor: k.is_int.0, query: k.is_int.1, cases, params: Some(trip_int(t.id)) })?;
    }
    redirect_before(f, warp, next, below);
    Ok(())
}

pub fn patch_flow(b: &mut Bf, trips: &[Trip]) -> Res<()> {
    patch_entry(b)?;
    if trips.is_empty() {
        return Ok(());
    }
    let f: &mut Flow = flow_mut(b)?;
    let k: Slots = slots(f)?;
    let events: BS<&str> = trips.iter().map(|t| t.event.as_str()).collect();
    for ev in events {
        let list: Vec<&Trip> = trips.iter().filter(|t| t.event == ev).collect();
        let anchor: &str = if ev == ENTRY_EVENT { LANDING } else { OUT_TOP };
        divert(f, &k, ev, anchor, &list)?;
        identify(f, &k, ev, &list)?;
    }
    Ok(())
}

pub fn patch_flags(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let data: &mut Node = y.root.get_mut("Data").ok_or(E::Format("grotto shuffle: the flag list has no data"))?;
    {
        let rows: &mut Vec<Node> = data.get_mut("Bool").and_then(|b| b.as_arr_mut()).ok_or(E::Format("grotto shuffle: the flag list has no Bool table"))?;
        for name in [GUARD, IN_GROTTO] {
            let h: u32 = crate::ap::saved::hash(name);
            let r: &mut Node = rows.iter_mut().find(|r| matches!(r.get("Hash"), Some(Node::U32(x)) if *x == h)).ok_or_else(|| E::Msg(format!("grotto shuffle: the flag list has no {name}")))?;
            let v: Node = match r.get("ResetTypeValue") {
                Some(Node::U32(_)) => Node::U32(crate::ap::saved::RESET_NEW_GAME as u32),
                _ => Node::I32(crate::ap::saved::RESET_NEW_GAME),
            };
            r.set("ResetTypeValue", v);
        }
    }
    let rows: &mut Vec<Node> = data.get_mut("Int").and_then(|b| b.as_arr_mut()).ok_or(E::Format("grotto shuffle: the flag list has no Int table"))?;
    let h: u32 = crate::ap::saved::hash(TRIP);
    if !rows.iter().any(|r| matches!(r.get("Hash"), Some(Node::U32(x)) if *x == h)) {
        rows.push(Node::Map(vec![
            ("DefaultValue".to_string(), Node::I32(0)),
            ("Hash".to_string(), Node::U32(h)),
            ("ResetTypeValue".to_string(), Node::I32(crate::ap::saved::RESET_NEW_GAME)),
            ("SaveFileIndex".to_string(), Node::I32(-1)),
        ]));
    }
    y.write()
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &std::path::Path, p: &Pairing) -> Res<()> {
    let all: Vec<Site> = sites(rf)?;
    let list: Vec<Trip> = trips(&all, p)?;
    crate::story_skip::stage_late(rf, late, work, FLOW, |b| patch_flow(b, &list))?;
    crate::story_skip::stage_late_file(rf, late, work, crate::chest_slot::LIST, patch_flags)
}
