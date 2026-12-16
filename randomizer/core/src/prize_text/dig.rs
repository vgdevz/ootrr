use std::collections::BTreeMap as BM;

use crate::bfevfl::{Actor, Bf, Case, Cont, Event, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::romfs::Romfs;
use crate::sarc;
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::slice::key_spots::Pick;
use crate::staging::Out;

use super::ammo::{self, Bags};
use super::plan;

pub const TOUR: &str = "Graveyard Dampe Gravedigging Tour";
pub const FLOWS: [&str; 2] = ["Npc_Hylia_Dampe_001", "Npc_Hylia_Dampe_001.110"];
pub const PACK: &str = "Pack/Actor/Npc_Hylia_Dampe_001.pack.zs";
pub const HOLDER: &str = "Component/ActorHolderParam/Npc_Hylia_Dampe_001.game__component__ActorHolderParam.bgyml";
pub const SLOTS: &str = "ActorHoldSettings";
pub const SLOT: &str = "HeartPiece";
pub const VANILLA: &str = "Obj_Heart_Piece_Digging_Hole";
pub const SHOWN: &str = "Obj_DampeDigPrize";
pub const HEART: &str = "Obj_Heart_Piece";
const NAME: &str = "Npc_Hylia_Dampe_001";
const DEMO: &str = "Event291";
const RISE: &str = "Event82";
const ADVENT: &str = "EventMiniGameDiggingHoleAdventActor";
const EVENT: &str = "OOTRR_DigShow";
const PRESS: &str = "--press";

#[derive(Clone, Debug, PartialEq)]
pub enum Show {
    Heart,
    Shipped(&'static str),
    Built(Pick),
    Nothing(String),
}

impl Show {
    pub fn actor(&self) -> Option<&str> {
        match self {
            Show::Shipped(a) => Some(a),
            Show::Built(_) => Some(SHOWN),
            _ => None,
        }
    }
}

pub fn actor_path(actor: &str) -> String {
    format!("Work/Actor/{actor}.engine__actor__ActorParam.gyml")
}

fn tier(d: &Data, item: &str, fixed: Option<&str>) -> Option<String> {
    if let Some(t) = fixed {
        return Some(t.to_string());
    }
    if crate::slice::key_spots::top_only(d, item) {
        return None;
    }
    d.item(item).and_then(|i| i.tiers.first().cloned())
}

fn shipped(d: &Data, item: &str) -> Option<&'static str> {
    if let Some(a) = crate::pot_slice::pickup::of(item) {
        return Some(a);
    }
    let rupee: &str = d.item(item)?.actor.as_deref()?.strip_prefix("TBox_Rupee_")?;
    crate::pot_slice::pickup::PICKUPS.iter().map(|(_, a)| *a).find(|a| a.strip_prefix("Obj_Rupee_") == Some(rupee))
}

pub fn show(d: &Data, item: &str, fixed: Option<&str>) -> Show {
    if d.item(item).is_none() {
        return Show::Nothing(format!("{item} is not an item this build knows"));
    }
    if crate::ap::item::foreign_actor(d, item).is_some() {
        return Show::Nothing(format!("{item} belongs to another world, and the pickup it has elsewhere is not written for this spot"));
    }
    match shipped(d, item) {
        Some(HEART) => return Show::Heart,
        Some(a) => return Show::Shipped(a),
        None => {}
    }
    let t: Option<String> = tier(d, item, fixed);
    let mut p: Pick = match crate::slice::key_spots::resolve(d, item, t.as_deref()) {
        Ok(p) => p,
        Err(e) => return Show::Nothing(e.to_string()),
    };
    if !p.args.iter().any(|a| a == PRESS) {
        p.args.push(PRESS.to_string());
    }
    match p.spec() {
        Ok(_) => Show::Built(p),
        Err(e) => Show::Nothing(e.to_string()),
    }
}

pub fn on(seed: &SeedFile) -> Res<bool> {
    Ok(crate::slice::support::plan(&seed.settings()?.settings)?.rewards.prize_text)
}

pub fn reveal(seed: &SeedFile) -> Res<bool> {
    let r: crate::flow_extra::Rewards = crate::slice::support::plan(&seed.settings()?.settings)?.rewards;
    Ok(r.prize_text && r.prize_reveal)
}

pub fn shown(d: &Data, seed: &SeedFile, fixed: &BM<String, String>) -> Option<(String, Show)> {
    let item: &str = plan::actual(seed, TOUR)?;
    let s: Show = show(d, item, fixed.get(TOUR).map(String::as_str));
    (s != Show::Heart).then(|| (item.to_string(), s))
}

pub fn wanted(d: &Data, seed: &SeedFile, fixed: &BM<String, String>) -> Res<Option<Pick>> {
    if !on(seed)? {
        return Ok(None);
    }
    Ok(match shown(d, seed, fixed) {
        Some((_, Show::Built(p))) => Some(p),
        _ => None,
    })
}

pub fn holder(raw: &[u8], actor: &str) -> Res<Vec<u8>> {
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let e: &mut sarc::Entry = es.iter_mut().find(|e| e.name == HOLDER).ok_or_else(|| E::Msg(format!("dig prize: Dampé's pack has no {HOLDER}")))?;
    let mut y: Byml = Byml::parse(&e.data)?;
    let slot: &mut Node = y.root.get_mut(SLOTS).and_then(|s| s.get_mut(SLOT)).ok_or(E::Format("dig prize: Dampé's actor holder has no HeartPiece slot"))?;
    if slot.get("Actor").and_then(|v| v.as_str()) != Some(actor_path(VANILLA).as_str()) {
        return Err(E::Format("dig prize: Dampé's HeartPiece slot no longer holds the digging hole Piece of Heart"));
    }
    slot.set("Actor", Node::Str(actor_path(actor)));
    e.data = y.write()?;
    sarc::write(&es)
}

fn named(f: &Flow, name: &str) -> Res<usize> {
    let hits: Vec<usize> = (0..f.events.len()).filter(|&i| f.events[i].name == name).collect();
    match hits.as_slice() {
        [i] => Ok(*i),
        _ => Err(E::Msg(format!("dig prize: expected one {name} in {NAME}, found {}", hits.len()))),
    }
}

fn rises(f: &Flow, i: usize) -> Option<u16> {
    match &f.events[i].kind {
        Kind::Action { next, actor, act, params } => {
            let a: &Actor = f.actors.get(*actor as usize)?;
            let ok: bool = a.name == NAME && a.actions.get(*act as usize).is_some_and(|x| x == ADVENT) && params.as_ref().and_then(|c| c.get("ActorName")) == Some(&Val::Str(HEART.to_string()));
            ok.then_some(*next)
        }
        _ => None,
    }
}

fn push(f: &mut Flow, kind: Kind) -> Res<u16> {
    let i: u16 = u16::try_from(f.events.len()).map_err(|_| E::Format("dig prize: the flow is full"))?;
    f.events.push(Event { name: format!("{EVENT}{i}"), kind });
    Ok(i)
}

pub fn patch(b: &mut Bf, show: &Show, bags: Option<Bags>) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == NAME).ok_or(E::Format("dig prize: the Dampé flow file has no Npc_Hylia_Dampe_001 flow"))?;
    if f.events.iter().any(|e| e.name.starts_with(EVENT)) {
        return Err(E::Format("dig prize: the flow is already patched"));
    }
    let demo: usize = named(f, DEMO)?;
    let rise: usize = named(f, RISE)?;
    let after: u16 = rises(f, rise).ok_or(E::Format("dig prize: Event82 no longer raises the Piece of Heart from the hole"))?;
    let to: u16 = crate::bfevfl::idx16(rise)?;
    match &f.events[demo].kind {
        Kind::Sub { next, entry, .. } if *next == to && entry == "DiggingHoleTour_Demo" => {}
        _ => return Err(E::Format("dig prize: Event291 no longer leads into Event82 after the dig scene")),
    }
    let start: u16 = match (show, bags) {
        (Show::Heart, _) => return Ok(()),
        (Show::Nothing(_), _) => after,
        (_, None) => return Ok(()),
        (_, Some(bs)) => {
            let ask: (u16, u16) = crate::progressive::ensure_query(f)?;
            let mut other: u16 = after;
            for bag in bs.iter().rev() {
                let c: Cont = Cont { items: vec![("ActorName".to_string(), Val::Str((*bag).to_string()))] };
                let cases: Vec<Case> = vec![Case { val: 0, ev: to }, Case { val: 1, ev: other }];
                other = push(f, Kind::Switch { actor: ask.0, query: ask.1, cases, params: Some(c) })?;
            }
            other
        }
    };
    if let Kind::Sub { next, .. } = &mut f.events[demo].kind {
        *next = start;
    }
    Ok(())
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &std::path::Path, d: &Data, seed: &SeedFile, fixed: &BM<String, String>) -> Res<()> {
    let Some((item, s)) = shown(d, seed, fixed) else {
        return Ok(());
    };
    if let Some(a) = s.actor() {
        let a: String = a.to_string();
        crate::story_skip::stage_late_file(rf, late, work, PACK, |raw: &[u8]| holder(raw, &a))?;
    }
    let bags: Option<Bags> = ammo::bags(d, &item, crate::bombchu_bag::of(seed));
    if matches!(s, Show::Nothing(_)) || bags.is_some() {
        for flow in FLOWS {
            crate::story_skip::stage_late(rf, late, work, flow, |b| patch(b, &s, bags))?;
        }
    }
    Ok(())
}

pub fn note(d: &Data, seed: &SeedFile, fixed: &BM<String, String>) -> Option<String> {
    let (item, s): (String, Show) = shown(d, seed, fixed)?;
    let no_bag: &str = if ammo::bags(d, &item, crate::bombchu_bag::of(seed)).is_some() { ", and nothing while Link has no bag for it (he gets rupees then)" } else { "" };
    Some(match s {
        Show::Shipped(a) => format!("Dampé's digging tour: {item} ({a}) rises from the hole at the big win{no_bag}."),
        Show::Built(_) => format!("Dampé's digging tour: {item} rises from the hole at the big win as {SHOWN}, a pickup pack of this mod{no_bag}."),
        Show::Nothing(why) => format!("Dampé's digging tour: nothing rises from the hole at the big win, because {item} has no pickup model the hole can show ({why})."),
        Show::Heart => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn romfs() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Romfs::open(&p).ok()
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    #[test]
    fn setting_off_wants_no_pack_and_on_builds_for_key_items_or_skips_foreign() {
        let mut d: Data = Data::load().unwrap();
        let mut st: crate::settings::Settings = crate::settings::Settings::default();
        let place: BM<String, String> = [(TOUR.to_string(), "Boomerang".to_string())].into_iter().collect();
        assert_eq!(wanted(&d, &SeedFile::new("off", &st, "g", place.clone()).unwrap(), &BM::new()).unwrap(), None);
        st.set(crate::prize_text::SETTING, crate::settings::Value::Bool(true)).unwrap();
        assert!(wanted(&d, &SeedFile::new("on", &st, "g", place).unwrap(), &BM::new()).unwrap().is_some());
        let heart: SeedFile = SeedFile::new("heart", &st, "g", [(TOUR.to_string(), "Piece of Heart".to_string())].into_iter().collect()).unwrap();
        assert_eq!(shown(&d, &heart, &BM::new()), None);
        let f: crate::ap::item::Foreign = crate::ap::item::Foreign { label: "Hammer (dig test)".to_string(), item: "Hammer".to_string(), player: "dig test".to_string(), progression: true };
        crate::ap::item::register(&mut d, &[f]).unwrap();
        assert!(matches!(show(&d, "Hammer (dig test)", None), Show::Nothing(_)));
    }

    #[test]
    fn holder_and_ammo_gate_patch_cleanly_on_romfs() {
        let Some(mut rf) = romfs() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let raw: Vec<u8> = rf.read_zs(PACK).unwrap();
        let out: Vec<u8> = holder(&raw, SHOWN).unwrap();
        assert!(holder(&out, "Obj_Bomb").is_err());
        let bags: Bags = ammo::bags(&d, "Bombs (10)", crate::bombchu_bag::Bag::One).unwrap();
        let s: Show = show(&d, "Bombs (10)", None);
        for f in FLOWS {
            let mut b: Bf = Bf::parse(&rf.read_zs(&format!("Event/EventFlow/{f}.bfevfl.zs")).unwrap()).unwrap();
            patch(&mut b, &s, Some(bags)).unwrap();
            assert!(patch(&mut b, &s, Some(bags)).is_err());
            assert_eq!(Bf::parse(&b.write().unwrap()).unwrap(), b);
        }
    }
}
