use crate::bfevfl::idx;
use std::path::Path as P;

use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Case, Cont, Event, Flow, Kind, Val};
use crate::boss_souls::of_tag;
use crate::error::{Error as E, Res};
use crate::open_world::guard::{flow_mut, query_slot, retarget, text};
use crate::romfs::Romfs;
use crate::staging::Out;

pub const FLOW: &str = "Get_StoneOfWater";
pub const ENTRY: &str = "StoneOfWater_BossAppear";
pub const MET: &str = "Get_StoneOfWater_IsAfter_Step13_01_Exp";
pub const QUERY: &str = "EventQueryIsGameDataBool";
pub const GATE: &str = "OotrrBossSoulDoor";

fn met_switch(f: &Flow) -> Res<(usize, u16)> {
    let at: Vec<usize> = (0..f.events.len()).filter(|&i| matches!(f.events[i].kind, Kind::Switch { .. }) && text(&f.events[i].kind, "GameDataName") == Some(MET)).collect();
    let [i] = at.as_slice() else {
        return Err(E::Msg(format!("boss souls: {FLOW} has {} switches on {MET} and not one, the game files differ", at.len())));
    };
    let Kind::Switch { cases, .. } = &f.events[*i].kind else {
        return Err(E::Format("boss souls: the door switch is not a switch"));
    };
    let plain: u16 = cases.iter().find(|c| c.val == 0).map(|c| c.ev).ok_or_else(|| E::Msg(format!("boss souls: the {MET} switch of {FLOW} has no true case")))?;
    Ok((*i, plain))
}

pub fn gate(b: &mut Bf) -> Res<()> {
    let flag: &str = of_tag("Barinade").ok_or(E::Format("boss souls: no Barinade in the table"))?.flag;
    let f: &mut Flow = flow_mut(b, FLOW)?;
    if f.events.iter().any(|e| e.name == GATE) {
        return Err(E::Msg(format!("boss souls: the boss door of {FLOW} is already gated")));
    }
    if !f.entries.iter().any(|e| e.name == ENTRY) {
        return Err(E::Msg(format!("boss souls: {FLOW} has no entry {ENTRY}, the game files differ")));
    }
    let (i, plain): (usize, u16) = met_switch(f)?;
    let slot: (u16, u16) = query_slot(f, QUERY)?;
    let at: u16 = idx(i)?;
    let g: u16 = idx(f.events.len())?;
    retarget(f, at, g);
    let params: Cont = Cont { items: vec![("GameDataName".to_string(), Val::Str(flag.to_string()))] };
    f.events.push(Event { name: GATE.to_string(), kind: Kind::Switch { actor: slot.0, query: slot.1, cases: vec![Case { val: 0, ev: at }, Case { val: 1, ev: plain }], params: Some(params) } });
    if plain == NONE {
        return Err(E::Format("boss souls: the plain door path is empty"));
    }
    Ok(())
}

pub fn stage(rf: &mut Romfs, more: &mut Vec<Out>, work: &P) -> Res<()> {
    crate::story_skip::stage_late(rf, more, work, FLOW, gate)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet as BS;
    use std::path::PathBuf as PB;

    use super::*;

    fn root() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            None
        }
    }

    fn boss_work(f: &Flow, ev: &BS<u16>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for i in ev {
            if let Kind::Action { actor, .. } = &f.events[*i as usize].kind {
                let a: &str = &f.actors[*actor as usize].name;
                if a == "Enemy_DungeonBoss_Barinade" || text(&f.events[*i as usize].kind, "StepName").is_some() || text(&f.events[*i as usize].kind, "GameDataName") == Some("Barrinade_doorFlag") {
                    out.push(format!("{} {a}", f.events[*i as usize].name));
                }
            }
        }
        out
    }

    #[test]
    fn without_the_soul_barinades_door_opens_as_a_plain_door() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let raw: Vec<u8> = rf.read_zs(&format!("Event/EventFlow/{FLOW}.bfevfl.zs")).unwrap();
        let old: Bf = Bf::parse(&raw).unwrap();
        let mut b: Bf = old.clone();
        gate(&mut b).unwrap();
        assert!(gate(&mut b).is_err(), "a second patch is refused");
        let f: &Flow = b.flows.iter().find(|f| f.name == FLOW).unwrap();
        let o: &Flow = old.flows.iter().find(|f| f.name == FLOW).unwrap();
        let (i, plain): (usize, u16) = met_switch(o).unwrap();
        let g: usize = f.events.iter().position(|e| e.name == GATE).unwrap();
        let Kind::Switch { actor, query, cases, .. } = &f.events[g].kind else { panic!("the gate is not a switch") };
        assert_eq!(f.actors[*actor as usize].queries[*query as usize], QUERY);
        assert_eq!(text(&f.events[g].kind, "GameDataName"), Some(of_tag("Barinade").unwrap().flag));
        assert_eq!(cases, &vec![Case { val: 0, ev: i as u16 }, Case { val: 1, ev: plain }], "true goes on to the game's own door, false to the plain door");
        let main: u16 = f.entries.iter().find(|e| e.name == ENTRY).unwrap().main;
        assert!(f.reach([main]).contains(&(g as u16)));
        let soulless: BS<u16> = f.reach([plain]);
        assert!(boss_work(f, &soulless).is_empty(), "the plain door touches Barinade or the quest: {:?}", boss_work(f, &soulless));
        assert!(!boss_work(f, &f.reach([i as u16])).is_empty(), "the game's own door path still brings Barinade in");
        assert!(crate::dungeon_credit::sound(f).is_empty());
        assert_eq!(f.events.len(), o.events.len() + 1);
        assert!(o.events.iter().zip(f.events.iter()).all(|(x, y)| x.name == y.name));
        let back: Bf = Bf::parse(&b.write().unwrap()).unwrap();
        assert_eq!(back, b);
        println!("gate before event {} ({}); without the soul the door takes event {} ({} events, none touching Barinade or the quest)", i, f.events[i].name, plain, soulless.len());
    }
}
