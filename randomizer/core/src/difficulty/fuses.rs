use std::collections::BTreeSet as Set;

use crate::ainb::build::Spec;
use crate::ainb::{audit, root, Ainb, Plug};
use crate::difficulty::hook::{self, flag, PARALLEL};
use crate::difficulty::regen::{IDLE, TIMER};
use crate::error::{Error, Res};
use crate::qol::{edit_zs, Have};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::zs;

pub const BOMB_PACK: &str = "Pack/Actor/Item_Bomb.pack.zs";
pub const BOMB_GRAPH: &str = "AI/Item_Bomb.root.ainb";
pub const FLOWER_GRAPH: &str = "AI/Obj_BombFlower_Fruit.root.ainb";
pub const BOMB_COPIES: [&str; 4] = ["Pack/Actor/Npc_Hylia_ImperialSoldier_Bomb.pack.zs", "Pack/Actor/Obj_BombFlower_A_01.pack.zs", "Pack/Actor/Obj_BombFlower_A_04.pack.zs", "Pack/Actor/Obj_BombFlower_Fruit_For_Break_Obj_DeathMtTrail_BrokenRock_A_01.pack.zs"];
pub const CHU_PACK: &str = "Pack/Actor/Item_Bombchu.pack.zs";
pub const CHU_GRAPH: &str = "AI/Item_Bombchu_Remake.root.ainb";
pub const STICK_PACK: &str = "Pack/Actor/Weapon_DekuStick.pack.zs";
pub const STICK_GRAPH: &str = "AI/Weapon_DekuStick.root.ainb";
pub const DEATH: &str = "OneShotDeathRequestDeath";
pub const SET_FRAME: &str = "ExecuteASSetAndSetFrame";
pub const AS_PLAY: &str = "ExecuteASPlay";
pub const BLINK_CMD: &str = "Bomb_Blink";
pub const CHU_PARTIAL: &str = "Material";
pub const STICK_TERROR: &str = "ExecutePerceptionAdvancedEmitTerror";
pub const CHU_ROOT: &str = "ExecuteBombchuScheduler";
pub const DEATH_REASON: i32 = 10;
pub const FPS: f32 = 60.0;
pub const FLOOR: f32 = 60.0;
pub const WARN_FRAMES: f32 = 60.0;
pub const BOMB_FRAMES: f32 = 240.0;
pub const BOMB_WARN_FRAME: f32 = BOMB_FRAMES - WARN_FRAMES;
pub const CHU_FLOOR: f32 = 210.0;
pub const CHU_FRAMES: f32 = 315.0;
pub const CHU_PLAY_RATE: f32 = CHU_FLOOR / CHU_FRAMES;
pub const CHU_WARN_FRAME: f32 = CHU_FLOOR - WARN_FRAMES * CHU_PLAY_RATE;
pub const STICK_FLOOR: f32 = 600.0;
pub const STICK_FRAMES: f32 = 1440.0;
pub const HEAP_EXTRA: i32 = 0x1000;
pub const LABEL: &str = "random fuses";
pub const NOTE: &str = "Each bomb, bomb flower, Bombchu and Deku Stick you light gets its own random fuse. Bombs and bomb flowers blow up after 1 to 4 seconds instead of 4, Bombchus after 3.5 to 5.25 seconds (never shorter than normal, so the Bombchu Bowling alley stays playable), and lit Deku Sticks burn for 10 to 24 seconds before going out. Bombs, bomb flowers and Bombchus jump to their rapid-pulse warning about a second before exploding.";

pub fn packs() -> [(&'static str, &'static str); 3] {
    [(BOMB_PACK, BOMB_GRAPH), (CHU_PACK, CHU_GRAPH), (STICK_PACK, STICK_GRAPH)]
}

fn timer(a: &mut Ainb, tag: &str, floor: f32, top: f32, finish: usize) -> Res<usize> {
    let wait: usize = a.add_node(&Spec::node(IDLE, &format!("{tag} idle")))?;
    a.add_node(
        &Spec::node(TIMER, &format!("{tag} fuse"))
            .prop(1, "IsCountUpdateOnReset", flag(false))
            .prop(1, "IsLoop", flag(false))
            .prop(1, "NoChangeWhenChildIsBusy", flag(false))
            .prop(1, "SelectChildOnEnterOnly", flag(false))
            .prop(2, "CountFrames", floor.to_le_bytes().to_vec())
            .prop(2, "RandomAddCountFrames", (top - floor).to_le_bytes().to_vec())
            .spare(2, "CurrentFrame")
            .spare(2, "FinishFrame")
            .kid(wait, "NotFinish")
            .kid(finish, "Finish"),
    )
}

fn death(a: &mut Ainb, tag: &str) -> Res<usize> {
    a.add_node(&Spec::node(DEATH, &format!("{tag} death")).prop(1, "ExecuteEveryFrame", flag(false)).constant(0, "DeathReson", DEATH_REASON.to_le_bytes().to_vec()))
}

fn blink_jump(a: &mut Ainb, tag: &str, floor: f32, top: f32, warn_frame: f32, partial: &str) -> Res<usize> {
    let cmd_off: u32 = a.pool.add(BLINK_CMD);
    let part_off: u32 = a.pool.add(partial);
    let set: usize = a.add_node(
        &Spec::node(SET_FRAME, &format!("{tag} blink"))
            .constant(2, "SetFrame", warn_frame.to_le_bytes().to_vec())
            .constant(3, "ASCommand", cmd_off.to_le_bytes().to_vec())
            .constant(3, "Partial", part_off.to_le_bytes().to_vec()),
    )?;
    let done: usize = a.add_node(&Spec::node(IDLE, &format!("{tag} done")))?;
    let pulse: usize = a.add_node(
        &Spec::node(TIMER, &format!("{tag} pulse"))
            .prop(1, "IsCountUpdateOnReset", flag(false))
            .prop(1, "IsLoop", flag(false))
            .prop(1, "NoChangeWhenChildIsBusy", flag(false))
            .prop(1, "SelectChildOnEnterOnly", flag(false))
            .prop(2, "CountFrames", 1.0f32.to_le_bytes().to_vec())
            .prop(2, "RandomAddCountFrames", 0.0f32.to_le_bytes().to_vec())
            .spare(2, "CurrentFrame")
            .spare(2, "FinishFrame")
            .kid(set, "NotFinish")
            .kid(done, "Finish"),
    )?;
    let wait_floor: f32 = (floor - WARN_FRAMES).max(0.0);
    let wait_top: f32 = (top - WARN_FRAMES).max(wait_floor);
    timer(a, tag, wait_floor, wait_top, pulse)
}

fn sole(a: &Ainb, name: &str, what: &str) -> Res<usize> {
    let v: Vec<usize> = a.find_els(name);
    match v.as_slice() {
        [one] => Ok(*one),
        _ => Err(Error::Msg(format!("{LABEL}: the {what} graph has {} {name} nodes, not one", v.len()))),
    }
}

fn into_parallel(a: &mut Ainb, parent: usize, top: usize) -> Res<()> {
    let at: usize = a.params[parent].pl[2][0] as usize;
    let name: u32 = a.pool.add("");
    a.params[parent].add_plug(2, at, Plug { a: top as u32, b: name, extra: Vec::new() })
}

fn parallel_above(a: &Ainb, node: usize, up: usize, what: &str) -> Res<usize> {
    let mut at: usize = node;
    for _ in 0..up {
        at = a.parent_of(at).map_err(|_| Error::Msg(format!("{LABEL}: a {what} node has no single parent")))?.0;
    }
    if a.el_type(at) != PARALLEL {
        return Err(Error::Msg(format!("{LABEL}: the {what} graph no longer has the expected parallel")));
    }
    Ok(at)
}

fn checked(a: Ainb, label: &str) -> Res<Vec<u8>> {
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(Error::Msg(format!("{LABEL}: {label}: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params || back.ins != a.ins || back.outs != a.outs || back.qids != a.qids {
        return Err(Error::Msg(format!("{LABEL}: {label}: the written graph does not read back")));
    }
    Ok(out)
}

pub fn bomb(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if !a.find_els(TIMER).is_empty() {
        return Err(Error::Msg(format!("{LABEL}: the bomb graph is already patched")));
    }
    let site: usize = sole(&a, DEATH, "bomb")?;
    let parent: usize = parallel_above(&a, site, 3, "bomb")?;
    let top: usize = blink_jump(&mut a, "ootrr bomb", FLOOR, BOMB_FRAMES, BOMB_WARN_FRAME, "")?;
    into_parallel(&mut a, parent, top)?;
    checked(a, "bomb")
}

pub fn flower(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if !a.find_els(TIMER).is_empty() {
        return Err(Error::Msg(format!("{LABEL}: the bomb flower graph is already patched")));
    }
    let blink: Vec<usize> = a.find_els(AS_PLAY).into_iter().filter(|&i| a.prop_str(i, "ASCommand") == Some(BLINK_CMD)).collect();
    let [site] = blink.as_slice() else {
        return Err(Error::Msg(format!("{LABEL}: the bomb flower graph has {} {BLINK_CMD} nodes, not one", blink.len())));
    };
    let parent: usize = parallel_above(&a, *site, 2, "bomb flower")?;
    let top: usize = blink_jump(&mut a, "ootrr flower", FLOOR, BOMB_FRAMES, BOMB_WARN_FRAME, "")?;
    into_parallel(&mut a, parent, top)?;
    checked(a, "bomb flower")
}

pub fn chu(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if !a.find_els(TIMER).is_empty() {
        return Err(Error::Msg(format!("{LABEL}: the Bombchu graph is already patched")));
    }
    let top_root: usize = root(&a).ok_or_else(|| Error::Msg(format!("{LABEL}: the Bombchu graph has no root")))?;
    if a.el_type(top_root) != PARALLEL || !a.find_els(CHU_ROOT).iter().all(|i| a.parent_of(*i).is_ok_and(|p| p.0 == top_root)) {
        return Err(Error::Msg(format!("{LABEL}: the Bombchu graph no longer starts with a parallel that holds its scheduler")));
    }
    let blinks: Vec<usize> = a.find_els(AS_PLAY).into_iter().filter(|&i| a.prop_str(i, "ASCommand") == Some(BLINK_CMD)).collect();
    if blinks.is_empty() {
        return Err(Error::Msg(format!("{LABEL}: the Bombchu graph has no {BLINK_CMD} play nodes")));
    }
    for i in blinks {
        a.set_prop_f32(i, "PlayRate", CHU_PLAY_RATE)?;
    }
    let top: usize = blink_jump(&mut a, "ootrr chu", CHU_FLOOR, CHU_FRAMES, CHU_WARN_FRAME, CHU_PARTIAL)?;
    into_parallel(&mut a, top_root, top)?;
    checked(a, "Bombchu")
}

pub fn stick(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if !a.find_els(TIMER).is_empty() {
        return Err(Error::Msg(format!("{LABEL}: the Deku Stick graph is already patched")));
    }
    let site: usize = sole(&a, STICK_TERROR, "Deku Stick")?;
    let parent: usize = parallel_above(&a, site, 1, "Deku Stick")?;
    let out: usize = death(&mut a, "ootrr stick")?;
    let top: usize = timer(&mut a, "ootrr stick", STICK_FLOOR, STICK_FRAMES, out)?;
    into_parallel(&mut a, parent, top)?;
    checked(a, "Deku Stick")
}

pub fn edit_pack(raw: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let mut n: usize = 0;
    for e in es.iter_mut() {
        let out: Option<Vec<u8>> = match e.name.as_str() {
            BOMB_GRAPH => Some(bomb(&e.data)?),
            CHU_GRAPH => Some(chu(&e.data)?),
            STICK_GRAPH => Some(stick(&e.data)?),
            _ => None,
        };
        if let Some(d) = out {
            e.data = d;
            n += 1;
        }
    }
    if n != 1 {
        return Err(Error::Msg(format!("{LABEL}: a pack has {n} fuse graphs, not one")));
    }
    sarc::write(&es)
}

pub fn stage(rf: &mut Romfs, have: Have) -> Res<Vec<Out>> {
    let mut outs: Vec<Out> = Vec::new();
    for (pack, _) in packs() {
        let z: Vec<u8> = hook::zipped(rf, have, pack)?;
        let raw: Vec<u8> = rf.zs.decompress(&z)?;
        let out: Vec<u8> = edit_pack(&raw)?;
        outs.push(Out { path: pack.to_string(), old: raw.len(), new: out.len(), z: zs::compress_raw(&out, zs::dict_of(&z))? });
    }
    let bomb: Vec<u8> = sarc::get(&sarc::parse(&rf.zs.decompress(&outs[0].z)?)?, BOMB_GRAPH).map(|e| e.data.clone()).ok_or(Error::Format("random fuses: the bomb pack lost its graph"))?;
    for pack in BOMB_COPIES {
        let z: Vec<u8> = hook::zipped(rf, have, pack)?;
        let raw: Vec<u8> = rf.zs.decompress(&z)?;
        let mut es: Vec<Entry> = sarc::parse(&raw)?;
        if sarc::get(&es, BOMB_GRAPH).is_none() || !sarc::set(&mut es, BOMB_GRAPH, bomb.clone()) {
            return Err(Error::Msg(format!("{LABEL}: {pack} has no copy of the bomb graph, the game files may have changed")));
        }
        if let Some(fe) = sarc::get(&es, FLOWER_GRAPH) {
            let fg: Vec<u8> = flower(&fe.data)?;
            sarc::set(&mut es, FLOWER_GRAPH, fg);
        }
        let out: Vec<u8> = sarc::write(&es)?;
        outs.push(Out { path: pack.to_string(), old: raw.len(), new: out.len(), z: zs::compress_raw(&out, zs::dict_of(&z))? });
    }
    let who: Set<String> = packs().iter().map(|(p, _)| *p).chain(BOMB_COPIES).filter_map(|p| hook::actor_of(p).map(str::to_string)).collect();
    outs.push(edit_zs(rf, have, hook::ACTOR_INFO, |raw| hook::grow_heap(raw, &who, HEAP_EXTRA, LABEL))?);
    Ok(outs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::show::show;

    const VANILLA_CHU_FRAMES: f32 = 210.0;

    fn dump() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn graph_of(rf: &mut Romfs, z: &[u8], name: &str) -> Ainb {
        let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(z).unwrap()).unwrap();
        Ainb::parse(&sarc::get(&es, name).unwrap().data).unwrap()
    }

    #[test]
    fn bombs_run_from_one_second_chus_never_shorter_than_vanilla_and_sticks_keep_ten_seconds() {
        assert_eq!(FLOOR, FPS);
        assert!(BOMB_FRAMES > FLOOR && CHU_FRAMES > CHU_FLOOR && STICK_FRAMES > STICK_FLOOR);
        assert!(STICK_FLOOR >= 10.0 * FPS);
        assert_eq!(CHU_FLOOR / FPS, 3.5);
        assert_eq!(CHU_FLOOR, VANILLA_CHU_FRAMES);
        assert!(CHU_FRAMES <= VANILLA_CHU_FRAMES * 1.5);
        assert_eq!(BOMB_FRAMES / FPS, 4.0);
        assert_eq!(CHU_FRAMES / FPS, 5.25);
        assert_eq!(STICK_FRAMES / FPS, 24.0);
    }

    #[test]
    fn garbage_is_refused() {
        assert!(bomb(b"nope").is_err());
        assert!(flower(b"nope").is_err());
        assert!(chu(b"nope").is_err());
        assert!(stick(b"nope").is_err());
        assert!(edit_pack(b"nope").is_err());
    }

    #[test]
    fn the_game_files_take_a_random_fuse_for_the_bomb_the_bombchu_and_the_stick() {
        let Some(root_dir) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root_dir).unwrap();
        let before: Vec<Ainb> = packs().iter().map(|(p, g)| {
            let z: Vec<u8> = rf.read(p).unwrap();
            graph_of(&mut rf, &z, g)
        }).collect();
        let outs: Vec<Out> = stage(&mut rf, &|_| None).unwrap();
        assert_eq!(outs.len(), 4 + BOMB_COPIES.len());
        let added: [usize; 3] = [5, 5, 3];
        let timers: [usize; 3] = [2, 2, 1];
        let spans: [(f32, f32); 3] = [(0.0, BOMB_FRAMES - FLOOR), (CHU_FLOOR - WARN_FRAMES, CHU_FRAMES - CHU_FLOOR), (STICK_FLOOR, STICK_FRAMES - STICK_FLOOR)];
        for (i, (pack, name)) in packs().iter().enumerate() {
            let o: &Out = outs.iter().find(|o| o.path == *pack).unwrap();
            assert!(o.new > o.old);
            let a: Ainb = graph_of(&mut rf, &o.z, name);
            assert!(audit(&a).is_empty());
            let t: String = show(&a);
            assert!(t.contains(&format!("prop f32 CountFrames = {}", spans[i].0)), "{t}");
            assert!(t.contains(&format!("prop f32 RandomAddCountFrames = {}", spans[i].1)), "{t}");
            assert_eq!(a.find_els(TIMER).len(), timers[i]);
            assert_eq!(a.els.len(), before[i].els.len() + added[i]);
        }
        let bomb_a: Ainb = graph_of(&mut rf, &outs[0].z, BOMB_GRAPH);
        assert_eq!(bomb_a.find_els(SET_FRAME).len(), 2);
        assert!(show(&bomb_a).contains(&format!("in f32 SetFrame = {BOMB_WARN_FRAME}")));
        let chu_a: Ainb = graph_of(&mut rf, &outs[1].z, CHU_GRAPH);
        let r: usize = root(&chu_a).unwrap();
        assert_eq!(chu_a.el_type(r), PARALLEL);
        assert_eq!(chu_a.find_els(CHU_ROOT).len(), 1);
        assert_eq!(chu_a.find_els(SET_FRAME).len(), 1);
        for i in chu_a.find_els(AS_PLAY).into_iter().filter(|&i| chu_a.prop_str(i, "ASCommand") == Some(BLINK_CMD)) {
            assert!((chu_a.prop_f32(i, "PlayRate").unwrap() - CHU_PLAY_RATE).abs() < 1e-5);
        }
        assert_eq!(root(&before[1]), Some(r));
        assert!(show(&graph_of(&mut rf, &outs[2].z, STICK_GRAPH)).contains("DeathReson = 10"));
        let patched: Vec<u8> = bomb(&before_raw(&mut rf)).unwrap();
        assert!(bomb(&patched).is_err());
    }

    #[test]
    fn every_copy_of_the_bomb_graph_is_edited_the_same_and_no_flower_or_soldier_actor_runs_it() {
        let Some(root_dir) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root_dir).unwrap();
        let outs: Vec<Out> = stage(&mut rf, &|_| None).unwrap();
        let mut holders: Vec<String> = Vec::new();
        for p in rf.list("Pack").unwrap().into_iter().filter(|p| p.ends_with(".pack.zs")) {
            for (_, g) in packs() {
                if sarc::get(&sarc::parse(&rf.read_zs(&p).unwrap()).unwrap(), g).is_some() {
                    holders.push(format!("{g} {p}"));
                }
            }
        }
        let mut want: Vec<String> = packs().iter().map(|(p, g)| format!("{g} {p}")).chain(BOMB_COPIES.iter().map(|p| format!("{BOMB_GRAPH} {p}"))).collect();
        want.sort();
        holders.sort();
        assert_eq!(holders, want, "the packs that hold a fuse graph");
        let ours: Vec<u8> = sarc::get(&sarc::parse(&rf.zs.decompress(&outs[0].z).unwrap()).unwrap(), BOMB_GRAPH).unwrap().data.clone();
        let info: &Out = outs.iter().find(|o| o.path == hook::ACTOR_INFO).unwrap();
        let before: crate::byml::Byml = crate::byml::Byml::parse(&rf.read_zs(hook::ACTOR_INFO).unwrap()).unwrap();
        let after: crate::byml::Byml = crate::byml::Byml::parse(&rf.zs.decompress(&info.z).unwrap()).unwrap();
        let heap = |y: &crate::byml::Byml, a: &str| -> Option<i32> {
            match crate::pickup_pack::rows::find(y, a)?.get(crate::pickup_pack::rows::HEAP)? {
                crate::byml::Node::I32(v) => Some(*v),
                crate::byml::Node::U32(v) => i32::try_from(*v).ok(),
                _ => None,
            }
        };
        for p in packs().iter().map(|(p, _)| *p).chain(BOMB_COPIES) {
            let a: &str = hook::actor_of(p).unwrap();
            assert_eq!(heap(&after, a), heap(&before, a).map(|h| h + HEAP_EXTRA), "{a}");
        }
        let root_of = |es: &[Entry], info: &str| -> Option<String> {
            let y: crate::byml::Byml = crate::byml::Byml::parse(&sarc::get(es, info)?.data).ok()?;
            y.root.get("RootAIRef").and_then(|v| v.as_str()).map(|s| s.to_string())
        };
        for p in BOMB_COPIES {
            let o: &Out = outs.iter().find(|o| o.path == p).unwrap();
            let now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let was: Vec<Entry> = sarc::parse(&rf.read_zs(p).unwrap()).unwrap();
            assert_eq!(sarc::get(&now, BOMB_GRAPH).unwrap().data, ours, "{p}");
            let changed: Vec<&str> = now.iter().filter(|e| sarc::get(&was, &e.name).is_none_or(|w| w.data != e.data)).map(|e| e.name.as_str()).collect();
            let mut want_changed: Vec<&str> = vec![BOMB_GRAPH];
            if sarc::get(&was, FLOWER_GRAPH).is_some() {
                want_changed.push(FLOWER_GRAPH);
                let fa: Ainb = Ainb::parse(&sarc::get(&now, FLOWER_GRAPH).unwrap().data).unwrap();
                assert!(audit(&fa).is_empty());
                assert_eq!(fa.find_els(TIMER).len(), 2);
                assert!(show(&fa).contains(&format!("in f32 SetFrame = {BOMB_WARN_FRAME}")));
            }
            want_changed.sort();
            let mut got_changed: Vec<&str> = changed;
            got_changed.sort();
            assert_eq!(got_changed, want_changed, "{p}");
            for a in now.iter().filter(|e| e.name.starts_with("Actor/") && !e.name.starts_with("Actor/Item_Bomb.")) {
                let y: crate::byml::Byml = crate::byml::Byml::parse(&a.data).unwrap();
                let Some(info) = y.root.get("Components").and_then(|c| c.get("AIInfoRef")).and_then(|v| v.as_str()) else { continue };
                let r: Option<String> = root_of(&now, info.trim_start_matches('?'));
                assert!(r.as_deref().is_some_and(|r| !r.contains("/Item_Bomb.root")), "{} in {p} runs {r:?}", a.name);
            }
        }
    }

    fn before_raw(rf: &mut Romfs) -> Vec<u8> {
        let z: Vec<u8> = rf.read(BOMB_PACK).unwrap();
        let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&z).unwrap()).unwrap();
        sarc::get(&es, BOMB_GRAPH).unwrap().data.clone()
    }
}
