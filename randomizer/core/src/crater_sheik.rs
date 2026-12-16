use crate::bfevfl::idx;
use std::path::Path as P;

use crate::ainb::Ainb;
use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Event, Flow, Kind};
use crate::error::{Error, Res};
use crate::open_world::guard::flow_mut;
use crate::open_world::quest_order::{ask, exp_after, EXP_QUERY};
use crate::romfs::Romfs;
use crate::staging::Out;

pub const MODULE: &str = "Logic/DeathMountainCrater_Adult_Prefab_e63c.logic.module.ainb";
pub const CHALLENGE: &str = "Work/Challenge/SageOfFire.game__challenge__Challenge.gyml";
pub const QUEST: &str = "SageOfFire";
pub const STEP: &str = "EnterTemple";
pub const MET: &str = "MeetSheik";
pub const FLOW: &str = "SageOfFire";
pub const ENTRY: &str = "SageOfFire_MelodyGetFire";
pub const PREFIX: &str = "OOTRRCraterSheik";

const BOOL: usize = 1;
const AND: &str = "OperateAND";
const SET_STEP: &str = "TriggerChallengeSetStep";

fn is_step(a: &Ainb, e: usize) -> bool {
    e < a.els.len() && a.el_name(e) == crate::door_open::STEP_CHECK && a.in_str(e, "ChallengeName") == Some(CHALLENGE) && a.in_str(e, "ChallengeStepName") == Some(STEP)
}

pub fn patch_module(a: &mut Ainb) -> Res<()> {
    let mut gates: Vec<(usize, usize)> = Vec::new();
    for and in a.find_els(AND) {
        let Some(g) = a.find_in(and, BOOL, "BoolMulti") else { continue };
        let Some(m) = a.input(BOOL, g) else { continue };
        if m.src > -100 || m.plug != 2 {
            continue;
        }
        let start: usize = (-100 - i32::from(m.src)) as usize;
        let entries: Vec<(u16, u16)> = (start..start + 2).filter_map(|j| crate::door_open::multi_entry(a, j)).collect();
        if entries.len() != 2 {
            return Err(Error::Format("crater sheik: the multi link table is too short"));
        }
        let steps: Vec<usize> = (0..2).filter(|&k| is_step(a, entries[k].0 as usize)).collect();
        if let [k] = steps.as_slice() {
            gates.push((start + k, start + 1 - k));
        }
    }
    let [(step, other)] = gates.as_slice() else {
        return Err(Error::Format("crater sheik: no single area gate reads the EnterTemple step, the module is not the unpatched one"));
    };
    let from: [u8; 4] = a.multi[8 * other..8 * other + 4].try_into().map_err(|_| Error::Format("crater sheik: bad multi entry"))?;
    a.multi[8 * step..8 * step + 4].copy_from_slice(&from);
    let sets: Vec<usize> = a.find_els(SET_STEP).into_iter().filter(|&i| a.in_str(i, "ChallengeName") == Some(CHALLENGE) && a.in_str(i, "StepName") == Some(STEP)).collect();
    let [set] = sets.as_slice() else {
        return Err(Error::Format("crater sheik: the module does not hold one EnterTemple step write"));
    };
    if !a.force_bool(*set, "IsDrive", false)? {
        return Err(Error::Format("crater sheik: the step write was already cut"));
    }
    Ok(())
}

pub fn patch_flow(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = flow_mut(b, FLOW)?;
    if f.events.iter().any(|e| e.name.starts_with(PREFIX)) {
        return Err(Error::Format("crater sheik: the Fire Sage flow is already edited"));
    }
    let e: usize = f.entries.iter().position(|e| e.name == ENTRY).ok_or(Error::Format("crater sheik: the Fire Sage flow has no crater lesson"))?;
    let main: u16 = f.entries[e].main;
    if main == NONE {
        return Err(Error::Format("crater sheik: the crater lesson is empty"));
    }
    let mut set: Kind = crate::story_skip::step(f, QUEST, STEP)?;
    if let Kind::Action { next, .. } = &mut set {
        *next = main;
    }
    let at: u16 = idx(f.events.len())?;
    f.events.push(Event { name: format!("{PREFIX}Step"), kind: set });
    let check: u16 = ask(f, EXP_QUERY, &exp_after(QUEST, MET), main, at, format!("{PREFIX}Past"))?;
    f.entries[e].main = check;
    Ok(())
}

pub fn stage_module(rf: &mut Romfs, more: &mut Vec<Out>) -> Res<()> {
    more.push(crate::medal_gate::module(rf, MODULE, patch_module)?);
    Ok(())
}

pub fn stage_flow(rf: &mut Romfs, late: &mut Vec<Out>, work: &P) -> Res<()> {
    crate::story_skip::stage_late(rf, late, work, FLOW, patch_flow)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow_extra::sim::{broken, run, sim, Scene};
    use crate::flow_sim::run::{Fin, Sim};
    use std::path::PathBuf as PB;

    fn real() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn module(rf: &Romfs) -> Ainb {
        Ainb::parse(&rf.read(MODULE).unwrap()).unwrap()
    }

    fn gate(a: &Ainb) -> Vec<(String, u16)> {
        let and: usize = a.find_els(AND)[0];
        let m = a.input(BOOL, a.find_in(and, BOOL, "BoolMulti").unwrap()).unwrap();
        let start: usize = (-100 - i32::from(m.src)) as usize;
        (start..start + m.plug as usize).map(|j| crate::door_open::multi_entry(a, j).unwrap()).map(|(e, o)| (a.el_name(e as usize).to_string(), o)).collect()
    }

    #[test]
    fn the_area_reads_only_her_scene_and_the_module_writes_no_step() {
        let Some(root) = real() else { return };
        let rf: Romfs = Romfs::open(&root).unwrap();
        let mut a: Ainb = module(&rf);
        assert_eq!(a.find_els(AND).len(), 1);
        assert_eq!(gate(&a), [("InvBool.module".to_string(), 0), (crate::door_open::STEP_CHECK.to_string(), 1)]);
        patch_module(&mut a).unwrap();
        assert_eq!(gate(&a), [("InvBool.module".to_string(), 0), ("InvBool.module".to_string(), 0)]);
        let set: usize = a.find_els(SET_STEP)[0];
        let x = a.input(BOOL, a.find_in(set, BOOL, "IsDrive").unwrap()).unwrap();
        assert_eq!((x.src, x.val[0]), (-1, 0));
        assert!(patch_module(&mut a).is_err(), "a second patch is refused");
        let out: Vec<u8> = a.write().unwrap();
        assert!(crate::ainb::audit(&Ainb::parse(&out).unwrap()).is_empty());
        let staged: Out = crate::medal_gate::module(&mut Romfs::open(&root).unwrap(), MODULE, patch_module).unwrap();
        assert_eq!(staged.z, out);
    }

    fn scene(step: &str) -> Scene {
        Scene { flow: FLOW.to_string(), entry: ENTRY.to_string(), set: vec![("Step_SageOfFire".to_string(), step.to_string())], own: Vec::new() }
    }

    #[test]
    fn her_event_gives_the_check_and_never_moves_the_quest_back() {
        let Some(root) = real() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let t = crate::story_skip::SONG_TRIGGERS.iter().find(|t| t.flow == FLOW).unwrap();
        let writes = crate::story_skip::scene_writes(&mut rf, t.give).unwrap();
        let give = crate::story_skip::SceneGive { actor: "Item_Bottle".to_string(), family: None, key: None, line: None, mark: None, bag: crate::bombchu_bag::Bag::One };
        let mut b: Bf = Bf::parse(&rf.read_zs(&format!("Event/EventFlow/{FLOW}.bfevfl.zs")).unwrap()).unwrap();
        crate::story_skip::patch_song_trigger(&mut b, t, &writes, &[give]).unwrap();
        patch_flow(&mut b).unwrap();
        assert!(patch_flow(&mut b).is_err(), "a second patch is refused");
        assert_eq!(Bf::parse(&b.write().unwrap()).unwrap(), b);
        let mut done: std::collections::HashMap<String, Flow> = Default::default();
        done.insert(FLOW.to_string(), b.flows.remove(0));
        let mut s: Sim = sim(&root, done).unwrap();
        for (at, after) in [("NotReady", STEP), ("EnterCrater", STEP), ("MeetSheik", STEP), ("EnterTemple", STEP), ("GetBossKey", "GetBossKey"), ("DefeatBoss", "DefeatBoss"), ("Complete", "Complete")] {
            let fins: Vec<Fin> = run(&mut s, &scene(at)).unwrap();
            assert!(!fins.is_empty() && broken(&fins) == 0, "at {at}");
            for f in &fins {
                assert_eq!(f.m.writes.get("Step_SageOfFire").map(|s| s.as_str()).unwrap_or(at), after, "at {at}");
                assert!(f.m.gr.get("Item_Bottle").is_some_and(|n| *n > 0), "at {at}: no item, {:?}", f.m.gr);
            }
        }
    }
}
