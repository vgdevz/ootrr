use std::collections::BTreeMap as BM;

use crate::bfevfl::Bf;
use crate::error::{Error as E, Res};
use crate::flow_extra::data::{Extra, Spec};
use crate::flow_extra::op::{apply, How, Op};
use crate::flow_locations::{edit_bytes as plain, set_param, Change, Req};

fn by_file(specs: &[Spec]) -> BM<String, Vec<Op>> {
    let mut out: BM<String, Vec<Op>> = BM::new();
    for s in specs {
        for o in &s.ops {
            out.entry(o.file.clone()).or_default().push(o.clone());
        }
    }
    out
}

pub fn always_ops() -> Res<BM<String, Vec<Op>>> {
    Ok(by_file(&Extra::load()?.always))
}

pub fn cut_ops() -> Res<BM<String, Vec<Op>>> {
    Ok(by_file(&Extra::load()?.cuts))
}

pub fn ops_with(changes: &[Change], cuts: bool, bag: crate::bombchu_bag::Bag) -> Res<BM<String, Vec<Op>>> {
    let mut out: BM<String, Vec<Op>> = if cuts { cut_ops()? } else { BM::new() };
    for (f, os) in ops_for(changes)? {
        out.entry(f).or_default().extend(os.into_iter().map(|o| o.with_bag(bag)));
    }
    Ok(out)
}

pub fn ops_for(changes: &[Change]) -> Res<BM<String, Vec<Op>>> {
    let x: Extra = Extra::load()?;
    let mut seen: Vec<&str> = Vec::new();
    let mut out: BM<String, Vec<Op>> = always_ops()?;
    for c in changes {
        if seen.contains(&c.location.as_str()) {
            continue;
        }
        seen.push(&c.location);
        let Some(s) = x.by_name(&c.location) else {
            continue;
        };
        for o in &s.ops {
            let b: Op = o.bind(&c.new);
            let list: &mut Vec<Op> = out.entry(o.file.clone()).or_default();
            if !list.contains(&b) {
                list.push(b);
            }
        }
    }
    Ok(out)
}

pub fn wrapped_ops(wrapped: &BM<String, &'static str>) -> Res<BM<String, Vec<Op>>> {
    let x: Extra = Extra::load()?;
    let mut out: BM<String, Vec<Op>> = BM::new();
    for (loc, family) in wrapped {
        let Some(s) = x.by_name(loc) else {
            continue;
        };
        let first: &str = crate::progressive::tiers(family)?.first().copied().ok_or(E::Format("flow extra: a progressive family has no tiers"))?;
        for o in s.ops.iter().filter(|o| !matches!(o.how, How::Once(_))) {
            let b: Op = o.bind(first);
            let list: &mut Vec<Op> = out.entry(o.file.clone()).or_default();
            if !list.contains(&b) {
                list.push(b);
            }
        }
    }
    Ok(out)
}

pub fn ops_of(location: &str, item: &str) -> Res<Vec<Op>> {
    let x: Extra = Extra::load()?;
    let s: Option<&Spec> = x.by_name(location);
    Ok(s.map(|s| s.ops.iter().map(|o| o.bind(item)).collect()).unwrap_or_default())
}

pub fn edit_flow(raw: &[u8], rs: &[Req], os: &[Op]) -> Res<Bf> {
    let mut b: Bf = Bf::parse(raw)?;
    for r in rs {
        set_param(&mut b, r)?;
    }
    for o in os {
        apply(&mut b, o).map_err(|e| E::Msg(format!("{} edit on {}: {e}", o.kind(), o.file)))?;
    }
    Ok(b)
}

pub fn edit_bytes(raw: &[u8], rs: &[Req], os: &[Op]) -> Res<Vec<u8>> {
    if os.is_empty() {
        return plain(raw, rs);
    }
    let b: Bf = edit_flow(raw, rs, os)?;
    let out: Vec<u8> = b.write_checked()?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bfevfl::flow::NONE;
    use crate::bfevfl::{Flow, Kind};
    use crate::qol::skip::SHIELD_TALK;
    use crate::romfs::Romfs;
    use crate::settings::{Settings, Value};
    use crate::slice::generate::{generate_data, GenOpts, Generated};
    use std::collections::BTreeSet as BS;
    use std::path::{Path as P, PathBuf as PB};

    struct Cut {
        file: &'static str,
        start: usize,
        grant: usize,
        gone: &'static [usize],
    }

    const CUTS: [Cut; 5] = [
        Cut { file: "SimpleShop.bfevfl", start: 71, grant: 63, gone: &[69, 74, 114, 75, 76, 73] },
        Cut { file: "MiniGame_Diving.bfevfl", start: 14, grant: 316, gone: &[33] },
        Cut { file: "Goto_HyruleCastle.bfevfl", start: 149, grant: 149, gone: &[13] },
        Cut { file: "Npc_Hylia_049_Adult.bfevfl", start: 223, grant: 223, gone: &[85] },
        Cut { file: "Minigame_FindOutCucco.bfevfl", start: 262, grant: 262, gone: &[24, 25] },
    ];

    fn ch(loc: &str, file: &str, new: &str) -> Change {
        Change {
            location: loc.to_string(),
            file: file.to_string(),
            index: 0,
            event: "E".to_string(),
            param: "ActorName".to_string(),
            role: "grant".to_string(),
            old: "Old".to_string(),
            new: new.to_string(),
        }
    }

    #[test]
    fn ops_follow_the_changed_locations_and_bind_the_item() {
        let by: BM<String, Vec<Op>> = ops_for(&[ch("GC Medigoron", "Npc_Goron_Medigoron_Adult.bfevfl", "Item_Longshot"), ch("Volvagia", "X.bfevfl", "Item_A")]).unwrap();
        assert_eq!(
            by.keys().cloned().collect::<Vec<String>>(),
            vec![
                "Dm_FairyFountain_Din.bfevfl".to_string(),
                "Dm_SY_Get.bfevfl".to_string(),
                "Npc_Gerudo_006.bfevfl".to_string(),
                "Npc_Goron_Medigoron_Adult.bfevfl".to_string(),
                "Npc_Kaepora_DeathMountainTrail.bfevfl".to_string(),
                "SimpleShop.bfevfl".to_string(),
                "TriForcePoint.bfevfl".to_string()
            ]
        );
        let txt: String = format!("{by:?}");
        assert!(txt.contains("Item_Longshot") && !txt.contains("$item"));
        let always: BM<String, Vec<Op>> = ops_for(&[]).unwrap();
        assert_eq!(always, always_ops().unwrap());
        assert_eq!(
            always.keys().cloned().collect::<Vec<String>>(),
            vec!["Dm_FairyFountain_Din.bfevfl".to_string(), "Dm_SY_Get.bfevfl".to_string(), "Npc_Gerudo_006.bfevfl".to_string(), "Npc_Kaepora_DeathMountainTrail.bfevfl".to_string(), "TriForcePoint.bfevfl".to_string()]
        );
        assert!(always.values().flatten().all(|o| matches!(o.how, crate::flow_extra::op::How::Retarget { .. } | crate::flow_extra::op::How::Backfill(_) | crate::flow_extra::op::How::Next { .. })));
        assert!(ops_of("Volvagia", "Item_A").unwrap().is_empty());
        assert_eq!(ops_of("DMT Biggoron", "Item_A").unwrap().len(), 3);
    }

    fn dump() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Event/EventFlow").is_dir() {
            Some(p)
        } else {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            None
        }
    }

    fn next_of(f: &Flow, i: usize) -> Vec<usize> {
        let to = |v: &u16| -> Vec<usize> { if *v == NONE { Vec::new() } else { vec![usize::from(*v)] } };
        match &f.events[i].kind {
            Kind::Action { next, .. } | Kind::Join { next } | Kind::Sub { next, .. } => to(next),
            Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => cases.iter().flat_map(|c| to(&c.ev)).collect(),
            Kind::Fork { join, forks } => forks.iter().chain([join]).flat_map(to).collect(),
            Kind::Label { .. } => Vec::new(),
        }
    }

    fn reach(f: &Flow, start: usize) -> (BS<usize>, BS<usize>) {
        let mut seen: BS<usize> = BS::new();
        let mut ends: BS<usize> = BS::new();
        let mut todo: Vec<usize> = vec![start];
        while let Some(i) = todo.pop() {
            if !seen.insert(i) {
                continue;
            }
            let next: Vec<usize> = next_of(f, i);
            if next.is_empty() {
                ends.insert(i);
            }
            todo.extend(next);
        }
        (seen, ends)
    }

    fn built(root: &P, skip: &str, rewards: &str, plando: &[&str], name: &str) -> PB {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: Settings = Settings::default();
        s.set("shuffle_rewards", Value::s(rewards)).unwrap();
        s.set(crate::qol::SKIP, Value::s(skip)).unwrap();
        let o: GenOpts = GenOpts { plando: plando.iter().map(|x| crate::slice::plando::parse(x).unwrap()).collect(), ..GenOpts::default() };
        let g: Generated = generate_data(&d, &s.finish().unwrap(), "cut scenes", &o).unwrap();
        let load: PB = std::env::temp_dir().join("ootrr_cut_mods");
        crate::slice::edit::build(&g.seed_file, root, &load, name).unwrap().root.join("romfs")
    }

    fn at(out: &P, r: &str) -> PB {
        r.split('/').fold(out.to_path_buf(), |a, s| a.join(s))
    }

    fn game(rf: &mut Romfs, f: &str) -> Bf {
        Bf::parse(&rf.read_zs(&format!("Event/EventFlow/{f}.zs")).unwrap()).unwrap()
    }

    fn of_mod(rf: &mut Romfs, out: &P, f: &str) -> Bf {
        let p: PB = at(out, &format!("Event/EventFlow/{f}.zs"));
        if !p.is_file() {
            return game(rf, f);
        }
        let z: Vec<u8> = std::fs::read(p).unwrap();
        Bf::parse(&rf.zs.decompress(&z).unwrap()).unwrap()
    }

    fn shield_marked(out: &P) -> bool {
        let raw: Vec<u8> = std::fs::read(at(out, crate::ainb::start::MODULE)).unwrap();
        raw.windows(SHIELD_TALK.len()).any(|w| w == SHIELD_TALK.as_bytes())
    }

    #[test]
    fn the_cuts_are_added_only_when_asked_for() {
        let cuts: BM<String, Vec<Op>> = cut_ops().unwrap();
        let mut want: Vec<&str> = CUTS.iter().map(|c| c.file).collect();
        want.sort();
        assert_eq!(cuts.keys().map(|k| k.as_str()).collect::<Vec<&str>>(), want);
        assert_eq!(cuts.values().map(|v| v.len()).sum::<usize>(), 5);
        assert_eq!(ops_with(&[], false, crate::bombchu_bag::Bag::One).unwrap(), ops_for(&[]).unwrap());
        assert_eq!(ops_for(&[]).unwrap(), always_ops().unwrap());
        let on: BM<String, Vec<Op>> = ops_with(&[], true, crate::bombchu_bag::Bag::One).unwrap();
        for c in CUTS.iter() {
            assert!(on[c.file].contains(&cuts[c.file][0]), "{}", c.file);
            assert!(always_ops().unwrap().get(c.file).is_none_or(|v| !v.contains(&cuts[c.file][0])), "{}", c.file);
        }
    }

    #[test]
    fn every_cut_flow_skips_only_its_scene_and_still_reaches_the_vanilla_endings() {
        let Some(p) = dump() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let ops: BM<String, Vec<Op>> = cut_ops().unwrap();
        for c in CUTS.iter() {
            let raw: Vec<u8> = rf.read_zs(&format!("Event/EventFlow/{}.zs", c.file)).unwrap();
            let was: Bf = Bf::parse(&raw).unwrap();
            assert_eq!(was.write().unwrap(), raw, "{}: the game's file rewrites byte for byte", c.file);
            let now: Bf = edit_flow(&raw, &[], &ops[c.file]).unwrap();
            assert_eq!(Bf::parse(&now.write().unwrap()).unwrap(), now, "{}", c.file);
            assert_eq!(now.flows.len(), was.flows.len());
            let (a, b): (&Flow, &Flow) = (&was.flows[0], &now.flows[0]);
            assert_eq!(a.events.len(), b.events.len(), "{}: no event added", c.file);
            assert_eq!(a.entries, b.entries, "{}: entries unchanged", c.file);
            assert_eq!(a.actors, b.actors, "{}: actors unchanged", c.file);
            let changed: Vec<usize> = (0..a.events.len()).filter(|i| a.events[*i] != b.events[*i]).collect();
            assert_eq!(changed, vec![c.start], "{}", c.file);
            let (before, before_ends): (BS<usize>, BS<usize>) = reach(a, c.start);
            let (after, after_ends): (BS<usize>, BS<usize>) = reach(b, c.start);
            for g in c.gone {
                assert!(before.contains(g), "{}: event {g} was not reachable in the game's flow", c.file);
                assert!(!after.contains(g), "{}: event {g} is still reachable", c.file);
            }
            assert!(after.is_subset(&before), "{}: the edit made new events reachable", c.file);
            assert!(!after_ends.is_empty() && after_ends.is_subset(&before_ends), "{}: ends {after_ends:?} of {before_ends:?}", c.file);
            assert!(b.entries.iter().any(|e| e.main != NONE && reach(b, usize::from(e.main)).0.contains(&c.grant)), "{}: grant event {} stays reachable", c.file, c.grant);
        }
    }

    #[test]
    fn off_and_story_builds_leave_all_six_scenes_and_all_locks_cuts_them() {
        let Some(root) = dump() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let off: PB = built(&root, "off", "off", &[], "OOTRR Cuts Off Test");
        assert!(!shield_marked(&off));
        for (skip, cut) in [("off", false), ("story", false), ("all", true)] {
            let out: PB = if skip == "off" { off.clone() } else { built(&root, skip, "off", &[], &format!("OOTRR Cuts {skip} Test")) };
            for c in CUTS.iter() {
                let was: Bf = game(&mut rf, c.file);
                let base: Bf = of_mod(&mut rf, &off, c.file);
                let now: Bf = of_mod(&mut rf, &out, c.file);
                let (a, b): (&Flow, &Flow) = (&base.flows[0], &now.flows[0]);
                assert_eq!(was.flows[0].events[c.start], a.events[c.start], "{}: event {} is the game's own with off", c.file, c.start);
                assert_eq!(a.events.len(), b.events.len(), "{skip} {}", c.file);
                let changed: Vec<usize> = (0..a.events.len()).filter(|i| a.events[*i] != b.events[*i]).collect();
                assert_eq!(changed, if cut { vec![c.start] } else { Vec::new() }, "{skip} {}", c.file);
                let after: BS<usize> = reach(b, c.start).0;
                for g in c.gone {
                    assert_eq!(after.contains(g), !cut, "{skip} {}: event {g}", c.file);
                }
            }
            assert_eq!(shield_marked(&out), cut, "{skip}");
        }
    }

    #[test]
    fn the_cuts_hold_under_shuffled_gifts_that_add_their_own_events() {
        let Some(root) = dump() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let plando: [&str; 1] = ["HC Malon Egg=Bow"];
        let kept: PB = built(&root, "story", "supported", &plando, "OOTRR Cuts Shuffled Story Test");
        let cut: PB = built(&root, "all", "supported", &plando, "OOTRR Cuts Shuffled All Test");
        for c in CUTS.iter() {
            let was: Bf = of_mod(&mut rf, &kept, c.file);
            let now: Bf = of_mod(&mut rf, &cut, c.file);
            let before: BS<usize> = reach(&was.flows[0], c.start).0;
            let after: BS<usize> = reach(&now.flows[0], c.start).0;
            for g in c.gone {
                assert!(before.contains(g), "{}: event {g} without the cuts", c.file);
                assert!(!after.contains(g), "{}: event {g} with the cuts", c.file);
            }
            let last: usize = c.gone[c.gone.len() - 1];
            for then in next_of(&was.flows[0], last) {
                assert!(after.contains(&then), "{}: event {then} followed the cut scene and no longer follows the gift", c.file);
            }
        }
        let egg: Bf = of_mod(&mut rf, &kept, "Goto_HyruleCastle.bfevfl");
        assert!(next_of(&egg.flows[0], 149) != vec![13], "the Bow adds its starting bag between the gift and the talk");
    }
}
