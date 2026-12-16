use crate::bfevfl::idx;
use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::path::Path as P;

use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Flow, Kind, Val};
use crate::error::{Error as E, Res};
use crate::romfs::Romfs;
use crate::staging::Out;

pub const GIVE_FLOW: &str = "Dm_SY_GetInEvent";
pub const CHEST_FLOW: &str = "Dm_SY_TreasureboxSmall";
pub const PREFIX: &str = "OOTRRReveal";
const NEAR: &str = "EventQueryIsDistanceBetweenActorsClose";
const NAVI: (&str, &str) = ("Npc_Navi", "EventNaviTreasureboxSmall");
const HOLD: (&str, &str) = ("Player_Event", "EventPlayerPlayASForFlowchart");
const HOLD_AS: &str = "DemoGet";
const WAIT: &str = "EventWait";
const CAMERA: (&str, &str) = ("Dm_SY_Get", "Dm_SY_Get_Camera");
const DISPLAY: &str = "Pack_ItemDisplay";

pub fn files() -> [String; 2] {
    [format!("Event/EventFlow/{GIVE_FLOW}.bfevfl.zs"), format!("Event/EventFlow/{CHEST_FLOW}.bfevfl.zs")]
}

fn flow_mut<'a>(b: &'a mut Bf, name: &str) -> Res<&'a mut Flow> {
    b.flows.iter_mut().find(|f| f.name == name).ok_or_else(|| E::Msg(format!("item reveal: {name} has no flow of that name, the game files differ")))
}

fn action(f: &Flow, i: usize) -> Option<(&str, &str)> {
    let Kind::Action { actor, act, .. } = &f.events.get(i)?.kind else { return None };
    let a = f.actors.get(usize::from(*actor))?;
    Some((a.name.as_str(), a.actions.get(usize::from(*act))?.as_str()))
}

fn query(f: &Flow, i: usize) -> Option<&str> {
    let Kind::Switch { actor, query, .. } = &f.events.get(i)?.kind else { return None };
    f.actors.get(usize::from(*actor))?.queries.get(usize::from(*query)).map(|s| s.as_str())
}

fn text<'a>(f: &'a Flow, i: usize, k: &str) -> Option<&'a str> {
    match f.events.get(i)?.kind.params()?.get(k)? {
        Val::Str(s) => Some(s.as_str()),
        _ => None,
    }
}

pub fn scaled(x: i32) -> i32 {
    ((x as f32) * super::FACTOR).round().max(1.0) as i32
}

pub fn navi_stays(f: &mut Flow) -> usize {
    let mut n: usize = 0;
    for i in 0..f.events.len() {
        if query(f, i) != Some(NEAR) {
            continue;
        }
        let Kind::Switch { cases, .. } = &f.events[i].kind else { continue };
        let fly: Vec<usize> = (0..cases.len()).filter(|&j| action(f, usize::from(cases[j].ev)) == Some(NAVI)).collect();
        let stay: Option<u16> = cases.iter().map(|c| c.ev).find(|&e| e != NONE && action(f, usize::from(e)) != Some(NAVI));
        let Some(stay) = stay else { continue };
        if fly.is_empty() {
            continue;
        }
        if let Kind::Switch { cases, .. } = &mut f.events[i].kind {
            for j in fly {
                cases[j].ev = stay;
            }
        }
        n += 1;
    }
    n
}

pub fn shorter_holds(f: &mut Flow) -> usize {
    let mut waits: BS<usize> = BS::new();
    for i in 0..f.events.len() {
        if action(f, i) != Some(HOLD) || !text(f, i, "ASCommand").is_some_and(|s| s.starts_with(HOLD_AS)) {
            continue;
        }
        let Kind::Action { next, .. } = &f.events[i].kind else { continue };
        let w: usize = usize::from(*next);
        if action(f, w).map(|a| a.1) == Some(WAIT) {
            waits.insert(w);
        }
    }
    let mut n: usize = 0;
    for w in waits {
        let Kind::Action { params: Some(c), .. } = &mut f.events[w].kind else { continue };
        for (k, v) in c.items.iter_mut() {
            if let (true, Val::Int(x)) = (k == "Frames", v) {
                if *x >= super::MIN {
                    *x = scaled(*x);
                    n += 1;
                }
            }
        }
    }
    n
}

fn shows_item(f: &Flow, i: usize) -> bool {
    matches!(f.events.get(i).map(|e| &e.kind), Some(Kind::Sub { flow, entry, .. }) if flow.is_empty() && entry.ends_with(DISPLAY))
}

pub fn camera_aside(f: &mut Flow) -> Res<usize> {
    let mut sites: Vec<(u16, u16)> = Vec::new();
    for i in 0..f.events.len() {
        let Kind::Sub { next, flow, entry, .. } = &f.events[i].kind else { continue };
        if (flow.as_str(), entry.as_str()) != CAMERA || action(f, usize::from(*next)).map(|a| a.1) != Some(WAIT) {
            continue;
        }
        let w: u16 = *next;
        let Kind::Action { next: d, .. } = &f.events[usize::from(w)].kind else { continue };
        if shows_item(f, usize::from(*d)) {
            sites.push((idx(i)?, w));
        }
    }
    for (c, w) in &sites {
        let j: u16 = f.push_as(PREFIX, Kind::Join { next: NONE })?;
        let k: u16 = f.push_as(PREFIX, Kind::Fork { join: j, forks: vec![*c, *w] })?;
        let m: BM<u16, u16> = BM::from([(*c, k)]);
        for (x, e) in f.events.iter_mut().enumerate() {
            if x != usize::from(k) {
                e.kind = crate::qol::chest_anim::remap(&e.kind, &m);
            }
        }
        for e in f.entries.iter_mut().filter(|e| e.main == *c) {
            e.main = k;
        }
        if let Kind::Sub { next, .. } = &mut f.events[usize::from(*c)].kind {
            *next = NONE;
        }
    }
    Ok(sites.len())
}

pub fn patch_give(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = flow_mut(b, GIVE_FLOW)?;
    if navi_stays(f) == 0 {
        return Err(E::Format("item reveal: the gift flow no longer sends Navi to Link, the game files differ"));
    }
    if shorter_holds(f) == 0 {
        return Err(E::Format("item reveal: the gift flow no longer waits after Link raises his hands, the game files differ"));
    }
    Ok(())
}

pub fn patch_chest(b: &mut Bf) -> Res<()> {
    if camera_aside(flow_mut(b, CHEST_FLOW)?)? == 0 {
        return Err(E::Format("item reveal: the chest flow no longer moves the camera before the item, the game files differ"));
    }
    Ok(())
}

pub fn stage_chest(rf: &mut Romfs, work: &P) -> Res<Out> {
    let p: String = format!("Event/EventFlow/{CHEST_FLOW}.bfevfl.zs");
    crate::staging::with_staged(work, |staged| {
        crate::qol::edit_zs(rf, staged, &p, |raw| {
            let mut b: Bf = Bf::parse(raw)?;
            patch_chest(&mut b)?;
            b.write()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rf() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {}", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    fn read(rf: &mut Romfs, name: &str) -> Bf {
        Bf::parse(&rf.read_zs(&format!("Event/EventFlow/{name}.bfevfl.zs")).unwrap()).unwrap()
    }

    fn reach(f: &Flow, from: u16, skip: &dyn Fn(usize) -> bool) -> BS<usize> {
        let mut seen: BS<usize> = BS::new();
        let mut todo: Vec<u16> = vec![from];
        while let Some(i) = todo.pop() {
            let i: usize = usize::from(i);
            if i >= f.events.len() || skip(i) || !seen.insert(i) {
                continue;
            }
            todo.extend(f.events[i].kind.nexts());
        }
        seen
    }

    fn entry(f: &Flow, name: &str) -> u16 {
        f.entries.iter().find(|e| e.name == name).unwrap().main
    }

    #[test]
    fn the_real_gift_shows_the_item_without_waiting_for_navi() {
        let Some(mut rf) = rf() else { return };
        let mut b: Bf = read(&mut rf, GIVE_FLOW);
        patch_give(&mut b).unwrap();
        let f: &Flow = &b.flows[0];
        let navi: BS<usize> = reach(f, entry(f, "Navi_GetBig_GetInEvent"), &|_| false);
        assert!(navi.iter().all(|&i| action(f, i) != Some(NAVI)));
        assert!(navi.iter().any(|&i| action(f, i) == Some(("Npc_Navi", "EventTriggerChangeEmotion"))));
        let anim: BS<usize> = reach(f, entry(f, "GetInEvent_Animation"), &|_| false);
        let held: Vec<i32> = anim
            .iter()
            .filter(|&&i| action(f, i).map(|a| a.1) == Some(WAIT))
            .filter_map(|&i| match f.events[i].kind.params().and_then(|c| c.get("Frames")) {
                Some(Val::Int(x)) => Some(*x),
                _ => None,
            })
            .collect();
        assert!(!held.is_empty());
        assert!(held.iter().all(|&x| x == scaled(40)), "{held:?}");
        Bf::parse(&b.write().unwrap()).unwrap();
    }

    #[test]
    fn the_real_chest_shows_the_item_while_the_camera_moves() {
        let Some(mut rf) = rf() else { return };
        let mut b: Bf = read(&mut rf, CHEST_FLOW);
        let before: usize = b.flows[0].events.len();
        patch_chest(&mut b).unwrap();
        let f: &Flow = &b.flows[0];
        assert_eq!(f.events.len(), before + 4);
        for name in ["Success", "Success_", "Open"] {
            let cams: Vec<usize> = (0..f.events.len()).filter(|&i| matches!(&f.events[i].kind, Kind::Sub { flow, entry, .. } if (flow.as_str(), entry.as_str()) == CAMERA)).collect();
            let all: BS<usize> = reach(f, entry(f, name), &|_| false);
            let past_camera: BS<usize> = reach(f, entry(f, name), &|i| cams.contains(&i));
            let shows: Vec<usize> = all.iter().copied().filter(|&i| shows_item(f, i)).collect();
            assert!(shows.iter().all(|i| past_camera.contains(i)), "{name}");
        }
        for e in &f.entries {
            assert!(e.subs.iter().all(|&s| matches!(f.events[usize::from(s)].kind, Kind::Sub { .. } | Kind::SubSwitch { .. })), "{}", e.name);
        }
        Bf::parse(&b.write().unwrap()).unwrap();
    }

    #[test]
    fn the_real_chest_copies_take_the_change_too() {
        let Some(mut rf) = rf() else { return };
        let outs: Vec<crate::staging::Out> = crate::qol::chest_anim::stage(&mut rf, &|_: &str| None).unwrap();
        let mut b: Bf = Bf::parse(&rf.zs.decompress(&outs[0].z).unwrap()).unwrap();
        let plain: usize = {
            let mut v: Bf = read(&mut rf, CHEST_FLOW);
            camera_aside(&mut v.flows[0]).unwrap()
        };
        let n: usize = camera_aside(flow_mut(&mut b, CHEST_FLOW).unwrap()).unwrap();
        assert!(n > plain, "{n} {plain}");
    }
}
