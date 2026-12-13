use crate::ainb::build::Spec;
use crate::ainb::graft::{root as graph_root, SEQUENTIAL};
use crate::ainb::{audit, Ainb, Plug};
use crate::byml::{Byml, Node};
use crate::difficulty::backup::{feed, mark, IDLE, LIFT, MAKE, MAT33, MAT34, PLACE, SPLIT, WAKE};
use crate::difficulty::hook::{both, flag, PARALLEL};
use crate::difficulty::spawn::OVER;
use crate::error::{Error as E, Res};

use super::floormaster_mini as fm;

pub const BASE: &str = "Enemy_DungeonBoss_Volvagia";
pub const CLASS: &str = "Enemy_C_Volvagia";
pub const HOLDER_KEY: &str = "ActorHolderRef";
pub const HOLDER_OWN: &str = "Component/ActorHolderParam/Enemy_DungeonBoss_Volvagia.game__component__ActorHolderParam.bgyml";
pub const HOLDER_CLONE: &str = "Component/ActorHolderParam/Enemy_C_Volvagia.game__component__ActorHolderParam.bgyml";
pub const BSA_KEY: &str = "BSARef";
pub const BSA_OWN: &str = "Component/BSAParam/Enemy_DungeonBoss_Volvagia.game__component__BSAParam.bgyml";
pub const BSA_CLONE: &str = "Component/BSAParam/Enemy_C_Volvagia.game__component__BSAParam.bgyml";
pub const ACTION_ROOT_OWN: &str = "AI/Enemy_DungeonBoss_Volvagia.action.root.ainb";
pub const ACTION_ROOT_CLONE: &str = "AI/Enemy_C_Volvagia.action.root.ainb";
pub const ACTION_MAIN_OWN_WORK: &str = "Work/AI/Root/Enemy/Enemy_DungeonBoss_Volvagia.action.root.ain";
pub const ACTION_MAIN_CLONE_WORK: &str = "Work/AI/Root/Enemy/Enemy_C_Volvagia.action.root.ain";
pub const DIE_OWN: &str = "AI/Enemy_DungeonBoss_Volvagia.action.interruptdie.module.ainb";
pub const DIE_CLONE: &str = "AI/Enemy_C_Volvagia.action.interruptdie.module.ainb";
pub const HELD: &str = "ActorHoldSettings";
pub const SIGN_KEY: &str = "AppearSign";
pub const RUPEE_KEY: &str = "RupeePurple";
pub const RUPEE: &str = "Obj_Rupee_Purple";
pub const RUPEE_VALUE: i32 = 50;
pub const UP_DROP: &str = "IsForceUpDrop";
pub const RECREATE: &str = "IsAutoRecreate";
pub const FAR_KEEP: u32 = 2_296_867_427;
pub const WITH_HOLDER: u32 = 3_707_532_803;
pub const HEAP_ROOM: i32 = 0x10000;
pub const RISE: f32 = 1.5;
pub const DISCONNECT: &str = "OneShotActorHolderDisconnectActorLink";
pub const AS_STOP: &str = "Common.ExecuteStopAndPlayAS.module";
pub const DIVE: &str = "Dive";
pub const DIE_AS: &str = "Die";
pub const DIVE_FRAMES: f32 = 60.0;
pub const COUNTER: &str = "ExecuteGenericCounter";
pub const VISIBLE: &str = "OneShotGameModelControllerSetVisible";
pub const SIGNAL: &str = "ExecuteDeathSignalDeathProcedure";
pub const SEED: &str = "ootrr volvagia roams die";
pub const ADDED_FLEE: usize = 5;
pub const ADDED_SPAWN: usize = 8;
pub const ADDED: usize = ADDED_FLEE + ADDED_SPAWN;

fn xyz(x: f32, y: f32, z: f32) -> Vec<u8> {
    [x, y, z].iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn key(a: &mut Ainb, k: &str) -> Vec<u8> {
    a.pool.add(k).to_le_bytes().to_vec()
}

fn checked(a: &Ainb) -> Res<Vec<u8>> {
    let bad: Vec<String> = audit(a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("volvagia roams: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params || back.ins != a.ins || back.outs != a.outs || back.qids != a.qids {
        return Err(E::Format("volvagia roams: the written graph does not read back"));
    }
    Ok(out)
}

pub fn rupee_entry() -> Node {
    Node::Map(vec![
        ("Actor".to_string(), Node::Str(format!("Work/Actor/{RUPEE}.engine__actor__ActorParam.gyml"))),
        ("AvoidFarDeleteType".to_string(), Node::U32(FAR_KEEP)),
        ("DependencyWithHolder".to_string(), Node::U32(WITH_HOLDER)),
        (RECREATE.to_string(), Node::Bool(false)),
        ("IsEnableSleepDeleteWithHolder".to_string(), Node::Bool(true)),
    ])
}

pub fn holder(base: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    let held: &mut Node = y.root.get_mut(HELD).ok_or(E::Format("volvagia roams: the Volvagia holder has no entries, the game files differ"))?;
    if held.get(SIGN_KEY).is_none() {
        return Err(E::Msg(format!("volvagia roams: the Volvagia holder has no {SIGN_KEY}, the game files differ")));
    }
    if held.get(RUPEE_KEY).is_some() {
        return Err(E::Format("volvagia roams: the Volvagia holder already holds the rupee"));
    }
    if !held.set(RUPEE_KEY, rupee_entry()) {
        return Err(E::Format("volvagia roams: the Volvagia holder map is malformed"));
    }
    let out: Vec<u8> = y.write()?;
    if Byml::parse(&out)?.root.get(HELD).and_then(|h| h.get(RUPEE_KEY)) != Some(&rupee_entry()) {
        return Err(E::Format("volvagia roams: the holder does not read back"));
    }
    Ok(out)
}

pub fn bsa(base: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    if y.root.get(fm::MAIN_KEY).and_then(|v| v.as_str()) != Some(ACTION_MAIN_OWN_WORK) {
        return Err(E::Format("volvagia roams: the BSA parameters do not name Volvagia's action list, the game files differ"));
    }
    if !y.root.set(fm::MAIN_KEY, Node::Str(ACTION_MAIN_CLONE_WORK.to_string())) {
        return Err(E::Format("volvagia roams: the BSA parameters are not a map"));
    }
    let out: Vec<u8> = y.write()?;
    if Byml::parse(&out)?.root.get(fm::MAIN_KEY).and_then(|v| v.as_str()) != Some(ACTION_MAIN_CLONE_WORK) {
        return Err(E::Format("volvagia roams: the BSA parameters do not read back"));
    }
    Ok(out)
}

pub fn action_root(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let old_stem: &str = fm::stem(DIE_OWN);
    let at: Vec<usize> = (0..a.els.len()).filter(|&i| a.el_name(i) == old_stem).collect();
    let [idx] = at.as_slice() else {
        return Err(E::Msg(format!("volvagia roams: the action list does not name {old_stem} exactly once")));
    };
    crate::ainb::retitle(&mut a, fm::stem(ACTION_ROOT_CLONE));
    fm::rename(&mut a, *idx, fm::stem(DIE_CLONE));
    fm::repoint(&mut a, fm::file(DIE_OWN), fm::file(DIE_CLONE))?;
    checked(&a)
}

fn flee_seq(a: &mut Ainb, as_idx: usize) -> Res<usize> {
    let s = |n: &str| -> String { format!("{SEED} flee {n}") };
    let wait: usize = a.add_node(
        &Spec::node(COUNTER, &s("wait"))
            .prop(0, "ResultBeforeFinish", 0i32.to_le_bytes().to_vec())
            .prop(0, "ResultOnFinish", 2i32.to_le_bytes().to_vec())
            .prop(2, "BaseFrameTime", DIVE_FRAMES.to_le_bytes().to_vec())
            .prop(2, "RandomTimeMax", 0.0f32.to_le_bytes().to_vec())
            .spare(2, "ElapsedFrameTime")
            .spare(2, "PercentComplete")
            .spare(2, "RemainingFrameTime"),
    )?;
    let hide: usize = a.add_node(
        &Spec::node(VISIBLE, &s("hide"))
            .prop(1, "ExecuteEveryFrame", flag(false))
            .idle(1, "IsVisible", flag(false)),
    )?;
    let signal: usize = a.add_node(&Spec::node(SIGNAL, &s("signal")))?;
    let done: usize = a.add_node(&Spec::node(IDLE, &s("done")))?;
    a.add_node(
        &Spec::composite(SEQUENTIAL, &s("seq"))
            .prop(0, "BusyPolicy", 2i32.to_le_bytes().to_vec())
            .prop(0, "NumLoop", 0i32.to_le_bytes().to_vec())
            .prop(0, "PlayPolicy", 0i32.to_le_bytes().to_vec())
            .prop(0, "ResultPolicy", 0i32.to_le_bytes().to_vec())
            .prop(1, "IsDelayJudge", flag(false))
            .prop(1, "IsLoop", flag(false))
            .prop(1, "IsUpdateNextInFrame", flag(true))
            .kid(as_idx, "")
            .kid(wait, "")
            .kid(hide, "")
            .kid(signal, "")
            .kid(done, ""),
    )
}

fn spawn_nodes(a: &mut Ainb) -> Res<usize> {
    let s = |n: &str| -> String { format!("{SEED} rupee {n}") };
    let k: Vec<u8> = key(a, RUPEE_KEY);
    let place: usize = a.add_node(&Spec::query(PLACE, &s("place")).out_ptr("Mat34F", MAT34))?;
    let split: usize = a.add_node(&Spec::query(SPLIT, &s("split")).linked_ptr("Matrix34f", MAT34, place).out(4, "Translation").spare_ptr("Rotation", MAT33))?;
    feed(a, place, split, "Mat34F")?;
    let lift: usize = a.add_node(&Spec::query(LIFT, &s("lift")).linked(4, "InputA", split, 0).constant(4, "InputB", xyz(0.0, RISE, 0.0)).out(4, "Result"))?;
    feed(a, split, lift, "Translation")?;
    let make: usize = a.add_node(&Spec::query(MAKE, &s("make")).out_ptr("OverwriteParam", OVER))?;
    let up_key: Vec<u8> = key(a, UP_DROP);
    let up: usize = a.add_node(&mark(&s("up"), up_key, true, make))?;
    feed(a, make, up, "OverwriteParam")?;
    let wake: usize = a.add_node(
        &Spec::node(WAKE, &s("wake"))
            .prop(1, "ExecuteEveryFrame", flag(false))
            .prop(1, "IsForeachActor", flag(false))
            .idle(0, "Index", vec![0; 4])
            .constant(3, "Key", k.clone())
            .linked(4, "Pos", lift, 0)
            .idle(4, "Scale", xyz(1.0, 1.0, 1.0))
            .linked_ptr("OverwriteParam", OVER, up)
            .idle_ptr("Rot", MAT33),
    )?;
    feed(a, lift, wake, "Result")?;
    feed(a, up, wake, "OverwriteParam")?;
    let cut: usize = a.add_node(
        &Spec::node(DISCONNECT, &s("let go"))
            .prop(1, "ExecuteEveryFrame", flag(false))
            .prop(1, "IsForeachActor", flag(false))
            .idle(0, "Index", vec![0; 4])
            .constant(3, "Key", k),
    )?;
    a.add_node(&both(&s("drop"), wake, cut))
}

pub fn die(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    crate::ainb::retitle(&mut a, fm::stem(DIE_CLONE));
    let top: usize = graph_root(&a).ok_or(E::Format("volvagia roams: the Volvagia die module has no root"))?;
    let ours: usize = [DISCONNECT, WAKE, VISIBLE, SIGNAL].iter().map(|n| a.find_els(n).len()).sum();
    if a.el_type(top) != PARALLEL || ours > 0 {
        return Err(E::Format("volvagia roams: the Volvagia die module is not the plain parallel this edit was written for"));
    }
    let as_idx: usize = a.params[top].group(2).first().map(|p| p.a as usize).ok_or(E::Format("volvagia roams: the Volvagia die module has no first child"))?;
    if as_idx >= a.els.len() || a.el_name(as_idx) != AS_STOP || a.prop_str(as_idx, "ASCommand") != Some(DIE_AS) || a.prop_bool(as_idx, "BusyUntilFinish") != Some(true) {
        return Err(E::Format("volvagia roams: the Volvagia die module does not open with the Die animation"));
    }
    a.set_prop_str(as_idx, "ASCommand", DIVE)?;
    a.set_prop_bool(as_idx, "BusyUntilFinish", false)?;
    let seq: usize = flee_seq(&mut a, as_idx)?;
    let empty: u32 = a.pool.add("");
    a.params[top].remove_plug(2, 0)?;
    a.params[top].add_plug(2, 0, Plug { a: seq as u32, b: empty, extra: Vec::new() })?;
    let pair: usize = spawn_nodes(&mut a)?;
    let at: usize = a.params[top].group(2).len();
    a.params[top].add_plug(2, at, Plug { a: pair as u32, b: empty, extra: Vec::new() })?;
    checked(&a)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::ainb::show::show;
    use crate::murmur::murmur3_32;
    use crate::romfs::Romfs;
    use crate::sarc::{self, Entry};

    fn rf() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack/Actor").is_dir() {
            return None;
        }
        Romfs::open(&p).ok()
    }

    fn pack(r: &mut Romfs, name: &str) -> Vec<Entry> {
        sarc::parse(&r.read_zs(&format!("Pack/Actor/{name}.pack.zs")).unwrap()).unwrap()
    }

    fn global_pack(r: &mut Romfs) -> Vec<Entry> {
        sarc::parse(&r.read_zs(crate::difficulty::hook::GLOBAL).unwrap()).unwrap()
    }

    fn graph(es: &[Entry], p: &str) -> Ainb {
        Ainb::parse(&sarc::get(es, p).unwrap().data).unwrap()
    }

    fn kids(a: &Ainb, i: usize) -> Vec<usize> {
        a.params[i].group(2).iter().map(|p| p.a as usize).collect()
    }

    fn el_lines(a: &Ainb, i: usize) -> Vec<String> {
        let all: String = show(a);
        let head: String = format!("element {i} type ");
        let from: usize = if i == 0 && all.contains(&head) {
            all.find(&head).unwrap()
        } else {
            all.find(&format!("\n{head}")).unwrap() + 1
        };
        let body: &str = &all[from..];
        let end: usize = body.find(&format!("\nelement {} type ", i + 1)).unwrap_or(body.len());
        body[..end].lines().skip(1).map(str::to_string).collect()
    }

    fn shape(a: &Ainb, i: usize) -> Vec<String> {
        el_lines(a, i)
            .into_iter()
            .filter(|l| l.contains("prop ") || l.contains(" in ") || l.contains(" out "))
            .map(|l| {
                let lhs: &str = l.split(" = ").next().unwrap();
                let wired: &str = if l.contains(" from ") { " wired" } else { "" };
                let tail: &str = if l.trim_start().starts_with("in ") || l.trim_start().starts_with("out ") {
                    l.rsplit(" flags ").next().unwrap_or("")
                } else {
                    ""
                };
                format!("{}{wired} {tail}", lhs.trim())
            })
            .collect()
    }

    fn values(a: &Ainb, i: usize) -> Vec<String> {
        el_lines(a, i)
            .into_iter()
            .filter(|l| l.contains("prop ") || l.contains(" in ") || l.contains(" out "))
            .map(|l| match (l.find(" from "), l.find(" flags ")) {
                (Some(f), Some(g)) if f < g => format!("{}{}", l[..f].trim(), &l[g..]),
                _ => l.trim().to_string(),
            })
            .collect()
    }

    fn plugs(a: &Ainb, i: usize) -> (Vec<(String, usize)>, Vec<[u8; 2]>) {
        (a.params[i].plugs.iter().map(|g| (a.s(g.b).to_string(), g.extra.len())).collect(), a.params[i].pl.to_vec())
    }

    #[test]
    fn the_constants_and_rupee_entry_fit_the_clone() {
        assert_eq!(CLASS, "Enemy_C_Volvagia");
        assert!(HOLDER_CLONE.contains(CLASS) && BSA_CLONE.contains(CLASS));
        assert!(ACTION_ROOT_CLONE.contains(CLASS) && ACTION_MAIN_CLONE_WORK.contains(CLASS) && DIE_CLONE.contains(CLASS));
        assert!(crate::custom_enemies::volvagia::NOTE.contains(&format!("{RUPEE_VALUE} rupees")));
        let e: Node = rupee_entry();
        assert_eq!(e.get(RECREATE), Some(&Node::Bool(false)));
        assert_eq!(e.get("Actor").and_then(Node::as_str), Some("Work/Actor/Obj_Rupee_Purple.engine__actor__ActorParam.gyml"));
        assert_eq!(e.get("AvoidFarDeleteType"), Some(&Node::U32(FAR_KEEP)));
        assert_eq!(e.get("DependencyWithHolder"), Some(&Node::U32(WITH_HOLDER)));
        assert_eq!(e.get("IsEnableSleepDeleteWithHolder"), Some(&Node::Bool(true)));
    }

    #[test]
    fn the_holder_adds_dampes_purple_rupee_once_and_keeps_the_appear_sign() {
        let Some(mut r) = rf() else { return };
        let v: Vec<Entry> = pack(&mut r, BASE);
        let raw: &[u8] = &sarc::get(&v, HOLDER_OWN).unwrap().data;
        let out: Vec<u8> = holder(raw).unwrap();
        let made: Byml = Byml::parse(&out).unwrap();
        let old: Byml = Byml::parse(raw).unwrap();
        let held: &Node = made.root.get(HELD).unwrap();
        assert_eq!(held.get(SIGN_KEY), old.root.get(HELD).unwrap().get(SIGN_KEY));
        let Node::Map(m) = held else { panic!() };
        assert_eq!(m.len(), 2);
        let d: Vec<Entry> = pack(&mut r, "Npc_Hylia_Dampe_001");
        let dampe: Byml = Byml::parse(&sarc::get(&d, "Component/ActorHolderParam/Npc_Hylia_Dampe_001.game__component__ActorHolderParam.bgyml").unwrap().data).unwrap();
        let mut theirs: Node = dampe.root.get(HELD).unwrap().get(RUPEE_KEY).unwrap().clone();
        assert_eq!(theirs.get(RECREATE), Some(&Node::Bool(true)));
        theirs.set(RECREATE, Node::Bool(false));
        assert_eq!(held.get(RUPEE_KEY), Some(&theirs));
        assert!(r.has(&format!("Pack/Actor/{RUPEE}.pack.zs")).unwrap());
        assert!(holder(&out).is_err());
        assert!(holder(&Byml { root: Node::Map(Vec::new()), version: 7, big: false }.write().unwrap()).is_err());
    }

    #[test]
    fn the_bsa_redirects_action_slot_main_once() {
        let Some(mut r) = rf() else { return };
        let v: Vec<Entry> = pack(&mut r, BASE);
        let raw: &[u8] = &sarc::get(&v, BSA_OWN).unwrap().data;
        let out: Vec<u8> = bsa(raw).unwrap();
        let old: Byml = Byml::parse(raw).unwrap();
        let made: Byml = Byml::parse(&out).unwrap();
        assert_eq!(old.root.get(fm::MAIN_KEY).and_then(Node::as_str), Some(ACTION_MAIN_OWN_WORK));
        assert_eq!(made.root.get(fm::MAIN_KEY).and_then(Node::as_str), Some(ACTION_MAIN_CLONE_WORK));
        let (Node::Map(a), Node::Map(b)) = (&old.root, &made.root) else { panic!() };
        assert_eq!(a.len(), b.len());
        for (k, val) in a {
            if k != fm::MAIN_KEY {
                assert_eq!(made.root.get(k), Some(val), "{k}");
            }
        }
        assert!(bsa(&out).is_err());
    }

    #[test]
    fn the_action_root_renames_and_repoints_interrupt_die_once() {
        let Some(mut r) = rf() else { return };
        let v: Vec<Entry> = pack(&mut r, BASE);
        let raw: &[u8] = &sarc::get(&v, ACTION_ROOT_OWN).unwrap().data;
        let old: Ainb = Ainb::parse(raw).unwrap();
        let out: Vec<u8> = action_root(raw).unwrap();
        let made: Ainb = Ainb::parse(&out).unwrap();
        assert!(audit(&made).is_empty());
        assert_eq!(made.write().unwrap(), out);
        assert_eq!(crate::ainb::title(&made), Some(fm::stem(ACTION_ROOT_CLONE)));
        assert_eq!(made.els.len(), old.els.len());
        assert!(made.find_els(fm::stem(DIE_OWN)).is_empty());
        let hit: Vec<usize> = made.find_els(fm::stem(DIE_CLONE));
        assert_eq!(hit.len(), 1);
        assert_eq!(made.cmd_root("InterruptDie"), Some(hit[0]));
        assert_eq!(made.el_hash(hit[0]), murmur3_32(fm::stem(DIE_CLONE).as_bytes(), 0));
        let old_files: Vec<&str> = fm::files(&old);
        let new_files: Vec<&str> = fm::files(&made);
        assert_eq!(old_files.len(), new_files.len());
        let moved: Vec<(&str, &str)> = old_files.into_iter().zip(new_files).filter(|(x, y)| x != y).collect();
        assert_eq!(moved, vec![(fm::file(DIE_OWN), fm::file(DIE_CLONE))]);
        assert!(action_root(&out).is_err());
    }

    #[test]
    fn the_die_edit_rewires_into_flee_sequence_and_wakes_purple_rupee_once() {
        let Some(mut r) = rf() else { return };
        let v: Vec<Entry> = pack(&mut r, BASE);
        let raw: &[u8] = &sarc::get(&v, DIE_OWN).unwrap().data;
        let old: Ainb = Ainb::parse(raw).unwrap();
        let out: Vec<u8> = die(raw).unwrap();
        let a: Ainb = Ainb::parse(&out).unwrap();
        assert!(audit(&a).is_empty());
        assert_eq!(a.write().unwrap(), out);
        assert_eq!(crate::ainb::title(&a), Some(fm::stem(DIE_CLONE)));
        assert_eq!(a.els.len(), old.els.len() + ADDED);
        let top: usize = graph_root(&a).unwrap();
        assert_eq!(top, graph_root(&old).unwrap());
        let was: Vec<usize> = kids(&old, top);
        let now: Vec<usize> = kids(&a, top);
        assert_eq!(now.len(), was.len() + 1);
        let seq: usize = now[0];
        assert_eq!(a.el_type(seq), SEQUENTIAL);
        assert_eq!(now[1..was.len()], was[1..]);
        let seq_kids: Vec<usize> = kids(&a, seq);
        assert_eq!(seq_kids.len(), 5);
        let as_idx: usize = seq_kids[0];
        assert_eq!(as_idx, was[0]);
        assert_eq!(a.el_name(as_idx), AS_STOP);
        assert_eq!(a.prop_str(as_idx, "ASCommand"), Some(DIVE));
        assert_eq!(a.prop_bool(as_idx, "BusyUntilFinish"), Some(false));
        assert_eq!(a.prop_bool(as_idx, "IsIgnoreSameCommand"), Some(false));
        assert_eq!(a.parent_of(as_idx).unwrap(), (seq, 0));
        assert_eq!(seq_kids[1..].iter().map(|&k| a.el_name(k)).collect::<Vec<_>>(), vec![COUNTER, VISIBLE, SIGNAL, IDLE]);
        let pair: usize = *now.last().unwrap();
        assert_eq!(a.el_type(pair), PARALLEL);
        assert_eq!(kids(&a, pair).iter().map(|&k| a.el_name(k)).collect::<Vec<_>>(), vec![WAKE, DISCONNECT]);
        let w: usize = a.find_els(WAKE)[0];
        let d: usize = a.find_els(DISCONNECT)[0];
        assert_eq!(a.in_str(w, "Key"), Some(RUPEE_KEY));
        assert_eq!(a.in_str(d, "Key"), Some(RUPEE_KEY));
        let txt: String = show(&a);
        assert!(txt.contains(&format!("prop f32 BaseFrameTime = {DIVE_FRAMES}")), "{txt}");
        assert!(txt.contains("in bool IsVisible = false flags 0x1800000"), "{txt}");
        assert!(txt.contains(&format!("in vec3 InputB = (0, {RISE}, 0) flags 0x800000")), "{txt}");
        assert!(txt.contains(&format!("prop str Key = \"{UP_DROP}\"")), "{txt}");
        assert!(die(&out).is_err());
    }

    #[test]
    fn the_added_nodes_match_vanilla_game_schemas() {
        let Some(mut r) = rf() else { return };
        let v: Vec<Entry> = pack(&mut r, BASE);
        let raw: &[u8] = &sarc::get(&v, DIE_OWN).unwrap().data;
        let mine: Ainb = Ainb::parse(&die(raw).unwrap()).unwrap();
        let top: usize = graph_root(&mine).unwrap();
        let seq: usize = kids(&mine, top)[0];
        let seq_kids: Vec<usize> = kids(&mine, seq);
        let dive: Ainb = graph(&v, "AI/DungeonBossVolvagia.action.dive.module.ainb");
        let dive_seq: usize = (0..dive.els.len()).find(|&i| dive.el_type(i) == SEQUENTIAL).unwrap();
        assert_eq!(values(&mine, seq), values(&dive, dive_seq));
        let dive_plugs: (Vec<(String, usize)>, Vec<[u8; 2]>) = plugs(&dive, dive_seq);
        let seq_plugs: (Vec<(String, usize)>, Vec<[u8; 2]>) = plugs(&mine, seq);
        assert_eq!(dive_plugs.0, vec![(String::new(), 0); 4]);
        assert_eq!(seq_plugs.0, vec![(String::new(), 0); 5]);
        assert_eq!(seq_plugs.1.len(), dive_plugs.1.len());
        assert_eq!((dive_plugs.1[2], seq_plugs.1[2]), ([4, 0], [5, 0]));
        assert!(values(&mine, seq_kids[4]).is_empty() && plugs(&mine, seq_kids[4]).0.is_empty());
        let dive_counter: usize = dive.find_els(COUNTER)[0];
        assert_eq!(values(&mine, seq_kids[1]), values(&dive, dive_counter));
        assert_eq!(plugs(&mine, seq_kids[1]), plugs(&dive, dive_counter));
        let appear: Ainb = graph(&v, "AI/DungeonBossVolvagia.action.appear.module.ainb");
        let app_hide: usize = appear.find_els(VISIBLE).into_iter().find(|&i| appear.input(1, appear.find_in(i, 1, "IsVisible").unwrap()).unwrap().val == vec![0; 4]).unwrap();
        assert_eq!(values(&mine, seq_kids[2]), values(&appear, app_hide));
        assert_eq!(plugs(&mine, seq_kids[2]), plugs(&appear, app_hide));
        let glob: Vec<Entry> = global_pack(&mut r);
        let boko: Ainb = graph(&glob, "AI/Bokoblin.action.interruptdie.module.ainb");
        let boko_sig: usize = boko.find_els(SIGNAL)[0];
        assert_eq!(values(&mine, seq_kids[3]), values(&boko, boko_sig));
        assert_eq!(plugs(&mine, seq_kids[3]), plugs(&boko, boko_sig));
        let dampe: Ainb = graph(&pack(&mut r, "Npc_Hylia_Dampe_001"), "AI/Npc_Hylia_Dampe_001.event.root.ainb");
        let tw: usize = dampe.find_els(WAKE).into_iter().find(|&i| dampe.in_str(i, "Key") == Some(RUPEE_KEY)).unwrap();
        let td: usize = dampe.find_els(DISCONNECT).into_iter().find(|&i| dampe.in_str(i, "Key") == Some(RUPEE_KEY)).unwrap();
        let mw: usize = mine.find_els(WAKE)[0];
        let md: usize = mine.find_els(DISCONNECT)[0];
        assert_eq!(shape(&mine, mw), shape(&dampe, tw));
        assert_eq!(values(&mine, md), values(&dampe, td));
        let wv: Vec<String> = values(&mine, mw);
        let tv: Vec<String> = values(&dampe, tw);
        assert_eq!(wv.iter().filter(|l| !l.contains("Pos")).collect::<Vec<_>>(), tv.iter().filter(|l| !l.contains("Pos")).collect::<Vec<_>>());
        for n in [MAKE, crate::difficulty::backup::MARK] {
            let t: usize = dampe.find_els(n)[0];
            let m: usize = mine.find_els(n)[0];
            assert_eq!(shape(&mine, m), shape(&dampe, t), "{n}");
        }
        let tm: usize = dampe.find_els(crate::difficulty::backup::MARK).into_iter().find(|&i| values(&dampe, i).iter().any(|l| l.contains(UP_DROP))).unwrap();
        let mm: usize = mine.find_els(crate::difficulty::backup::MARK)[0];
        assert_eq!(values(&mine, mm), values(&dampe, tm));
        let pair: usize = *kids(&mine, top).last().unwrap();
        let theirs_pair: usize = (0..dampe.els.len()).find(|&i| dampe.el_type(i) == PARALLEL && kids(&dampe, i) == vec![tw, td]).unwrap();
        assert_eq!(values(&mine, pair), values(&dampe, theirs_pair));
    }
}
