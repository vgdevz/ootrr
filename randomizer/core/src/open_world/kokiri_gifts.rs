//! The two Kokiri chores that pay a Blue Rupee. Their Kokiri keep the new-game behaviour until
//! their check is collected, and nothing else moves them.
//!
//! Kokiri 005 weeds Saria's yard and thanks Link once the three yard weeds are cut (the logic module
//! KokiriForest_Common_Level_All_01_b11a holds `KokiriForest_Npc_Kokiri_005_Child_Talk_01` true
//! while all three are gone). Kokiri 008 trains by the practice rocks and pays once all eight are
//! broken (KokiriForest_Common_Level_All_01_6aaf, `..._LiftRock_AllBroken`). Neither module reads
//! the story, but the game only offers the reward from the talk the NPC has before the Deku Tree
//! (the `GameStarted` branch of its Talk entry), and their schedules move them on with the Forest
//! Stone and castle quests.
//!
//! Each chore Kokiri now has two states keyed only on the chore's paid flag (a saved flag the
//! reward part sets itself, right after the hand over of "KF Kokiri Weeding Reward" or "KF Kokiri
//! Rock Lifting Reward"):
//! - not paid: the new-game state. The Talk and Near entries skip their Forest Stone and castle
//!   switches and run the game's pre-Deku branch (which offers the reward once the chore is done),
//!   and the schedule keeps only its pre-Deku conditions and default.
//! - paid: the state just after the Deku Tree. The Talk and Near entries run the game's Forest
//!   Stone branch, their castle story switches read the castle story as not reached (the same pins
//!   as the Open Forest), and the schedule's last condition, on the paid flag, takes the first
//!   post-Deku schedule.
//!
//! The Deku Tree, the Open Forest, the castle story and later quests change neither state. Both
//! flows are the child NPCs', so an adult never gets either reward.

use crate::bfevfl::{Bf, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::error::{Error, Res};
use crate::romfs::Romfs;
use crate::staging::Out;

use super::guard;
use super::kokiri::{CONDS, DONE, FLAG, REVERSE};
use super::quest_order::{ask, BOOL_QUERY};

pub const WEEDING_LOC: &str = "KF Kokiri Weeding Reward";
pub const ROCKS_LOC: &str = "KF Kokiri Rock Lifting Reward";

/// One story switch of an entry that the paid flag takes over.
#[derive(Clone, Copy, Debug)]
pub struct Gate {
    pub entry: &'static str,
    /// The first story switch (Forest Stone or castle story) of the entry; everything that led to
    /// it now asks the paid flag first.
    pub at: &'static str,
    /// The game's Forest Stone switch that `pre` and `post` hang from (checked on the game files).
    pub stone: &'static str,
    /// The game's pre-Deku branch (Forest Stone not done): taken while the chore is not paid.
    pub pre: &'static str,
    /// The game's Forest Stone branch: taken once the chore is paid.
    pub post: &'static str,
}

/// A chore whose Kokiri waits in the new-game state until the reward is collected.
#[derive(Clone, Copy, Debug)]
pub struct Chore {
    pub loc: &'static str,
    pub flow: &'static str,
    pub gates: [Gate; 2],
    pub done: &'static str,
    pub paid: &'static str,
    /// The reward entry, whose hand over is the location's edit: (entry, event index, event name).
    pub reward: (&'static str, usize, &'static str),
    pub prefix: &'static str,
}

pub const GOTO: &str = "Goto_HyruleCastle_IsCompleted_Exp";
pub const STONE: &str = "Get_StoneOfForest_IsCompleted_Exp";
pub const TALK: &str = "Talk";
pub const NEAR: &str = "Near";

pub const CHORES: [Chore; 2] = [
    Chore {
        loc: WEEDING_LOC,
        flow: "Npc_Kokiri_005_Child",
        gates: [
            Gate { entry: TALK, at: "Event10", stone: "Event11", pre: "Event18", post: "Event19" },
            Gate { entry: NEAR, at: "Event48", stone: "Event49", pre: "Event23", post: "Event54" },
        ],
        done: "KokiriForest_Npc_Kokiri_005_Child_Talk_01",
        paid: "HaveTalked_Special.Npc_Kokiri_005_Child_Talk_Event35",
        reward: ("WeedingCompleted", 122, "Event92"),
        prefix: "OOTRRChoreWeeds",
    },
    Chore {
        loc: ROCKS_LOC,
        flow: "Npc_Kokiri_008_Child",
        gates: [
            Gate { entry: TALK, at: "Event8", stone: "Event15", pre: "Event239", post: "Event240" },
            Gate { entry: NEAR, at: "Event36", stone: "Event36", pre: "Event155", post: "Event106" },
        ],
        done: "KokiriForest_Npc_Kokiri_008_Child_LiftRock_AllBroken",
        paid: "KokiriForest_Npc_Kokiri_008_Child_AlreadyPaid",
        reward: ("LiftRock_AllBroken_Talk", 218, "Event224"),
        prefix: "OOTRRChoreRocks",
    },
];

pub const NOTE: &str = "The Kokiri of the weeding and rock lifting chores stay as they are at a new game, before the Deku Tree, until their reward is collected, whatever the Deku Tree, the Open Forest or later quests do. After the reward they act as just after the Deku Tree.";

fn named(f: &Flow, name: &str) -> Res<usize> {
    let hits: Vec<usize> = (0..f.events.len()).filter(|&i| f.events[i].name == name).collect();
    match hits.as_slice() {
        [i] => Ok(*i),
        _ => Err(Error::Msg(format!("kokiri chores: expected one {name} in {}, found {}, the game files differ", f.name, hits.len()))),
    }
}

fn flag_of(k: &Kind) -> Option<&str> {
    match k.params()?.get("GameDataName")? {
        Val::Str(s) => Some(s.as_str()),
        _ => None,
    }
}

/// Puts the paid flag in front of both gates of the chore's flow, then reads its castle story as
/// not reached and its Forest Stone as done (the Open Forest pins). Returns how many references
/// now lead to the paid questions.
pub fn hook(b: &mut Bf, c: &Chore) -> Res<usize> {
    let f: &mut Flow = guard::flow_mut(b, c.flow)?;
    if f.events.iter().any(|e| e.name.starts_with(c.prefix)) {
        return Err(Error::Msg(format!("kokiri chores: {} already waits on its reward", c.flow)));
    }
    if f.events.get(c.reward.1).map(|e| e.name.as_str()) != Some(c.reward.2) {
        return Err(Error::Msg(format!("kokiri chores: {} event {} is not {}, the game files differ", c.flow, c.reward.1, c.reward.2)));
    }
    let mut n: usize = 0;
    for (k, g) in c.gates.iter().enumerate() {
        if !f.entries.iter().any(|e| e.name == g.entry) {
            return Err(Error::Msg(format!("kokiri chores: {} has no {} entry, the game files differ", c.flow, g.entry)));
        }
        let at: usize = named(f, g.at)?;
        if !matches!(&f.events[at].kind, Kind::Switch { .. }) || !flag_of(&f.events[at].kind).is_some_and(|x| x == GOTO || x == STONE) {
            return Err(Error::Msg(format!("kokiri chores: {} {} is no longer a story switch, the game files differ", c.flow, g.at)));
        }
        let (pre, post): (u16, u16) = (crate::bfevfl::idx(named(f, g.pre)?)?, crate::bfevfl::idx(named(f, g.post)?)?);
        let q: u16 = ask(f, BOOL_QUERY, c.paid, post, pre, format!("{}{k}Paid", c.prefix))?;
        let led: usize = guard::retarget(f, crate::bfevfl::idx(at)?, q);
        if led == 0 {
            return Err(Error::Msg(format!("kokiri chores: nothing leads to {} {}, the game files differ", c.flow, g.at)));
        }
        n += led;
    }
    super::kokiri::pin_flow(b, c.flow)?;
    Ok(n)
}

/// The chore Kokiri's schedule: its pre-Deku conditions and default, then the first post-Deku
/// condition keyed on the paid flag (the last matching condition wins, so it overrides them all
/// once the reward is collected). Built from the game's schedule.
pub fn schedule(raw: &[u8], c: &Chore) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let list: Vec<Node> = y.root.get(CONDS).and_then(|l| l.as_arr()).map(|l| l.to_vec()).ok_or_else(|| Error::Msg(format!("kokiri chores: {}'s schedule has no conditions, the game files differ", c.flow)))?;
    let post: usize = list
        .iter()
        .position(|n| n.get(REVERSE) != Some(&Node::Bool(true)) && n.get(FLAG).and_then(|f| f.as_str()).is_some_and(|f| DONE.contains(&f)))
        .ok_or_else(|| Error::Msg(format!("kokiri chores: {}'s schedule has no post-Deku condition, the game files differ or the edit already ran", c.flow)))?;
    let mut out: Vec<Node> = list[..post].to_vec();
    let mut paid: Node = list[post].clone();
    paid.set(FLAG, Node::Str(c.paid.to_string()));
    paid.remove(REVERSE);
    out.push(paid);
    y.root.set(CONDS, Node::Arr(out));
    y.write()
}

/// Stages both chores as late files, on top of the location edits and the Open Forest edits (the
/// schedule is rebuilt from the game's own, so the Open Forest's post-Deku version is replaced).
pub fn stage_late(rf: &mut Romfs, late: &mut Vec<Out>, work: &std::path::Path) -> Res<()> {
    for c in &CHORES {
        let path: String = super::kokiri::schedule_path(c.flow);
        let game: Vec<u8> = rf.read(&path)?;
        super::kokiri::stage_plain(rf, late, work, &path, |_| schedule(&game, c))?;
        crate::story_skip::stage_late(rf, late, work, c.flow, |b| hook(b, c).map(|_| ()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bfevfl::flow::NONE;
    use std::collections::BTreeMap as BM;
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

    fn load(rf: &mut Romfs, c: &Chore) -> Bf {
        Bf::parse(&rf.read_zs(&format!("Event/EventFlow/{}.bfevfl.zs", c.flow)).unwrap()).unwrap()
    }

    /// Every event the entry can reach (local sub calls followed), with the bool switches on the
    /// named flags taking their given case and every other switch taking all of its cases.
    fn reach(f: &Flow, entry: &str, flags: &BM<&str, bool>) -> Vec<bool> {
        let mut seen: Vec<bool> = vec![false; f.events.len()];
        let mut todo: Vec<u16> = vec![f.entries.iter().find(|e| e.name == entry).unwrap().main];
        while let Some(at) = todo.pop() {
            if at == NONE || seen[at as usize] {
                continue;
            }
            seen[at as usize] = true;
            let k: &Kind = &f.events[at as usize].kind;
            match k {
                Kind::Action { next, .. } | Kind::Join { next } => todo.push(*next),
                Kind::Sub { next, flow, entry, .. } => {
                    todo.push(*next);
                    if flow.is_empty() {
                        todo.push(f.entries.iter().find(|e| e.name == *entry).unwrap().main);
                    }
                }
                Kind::Switch { cases, .. } => match flag_of(k).and_then(|n| flags.get(n)) {
                    Some(v) => todo.extend(cases.iter().filter(|c| c.val == if *v { 0 } else { 1 }).map(|c| c.ev)),
                    None => todo.extend(cases.iter().map(|c| c.ev)),
                },
                Kind::SubSwitch { cases, flow, entry, .. } => {
                    todo.extend(cases.iter().map(|c| c.ev));
                    if flow.is_empty() {
                        todo.push(f.entries.iter().find(|e| e.name == *entry).unwrap().main);
                    }
                }
                Kind::Fork { join, forks } => {
                    todo.push(*join);
                    todo.extend(forks.iter().copied());
                }
                Kind::Label { .. } => {}
            }
        }
        seen
    }

    fn state(c: &Chore, stone: bool, goto: bool, done: bool, paid: bool) -> BM<&'static str, bool> {
        [(STONE, stone), (GOTO, goto), ("Get_StoneOfForest_IsAfter_DefeatBoss_Exp", stone), (c.done, done), (c.paid, paid)].into_iter().collect()
    }

    fn ev(f: &Flow, name: &str) -> usize {
        named(f, name).unwrap()
    }

    #[test]
    fn the_gates_hang_from_the_games_forest_stone_switches() {
        let Some(root) = real() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        for c in &CHORES {
            let b: Bf = load(&mut rf, c);
            let f: &Flow = b.flows.iter().find(|f| f.name == c.flow).unwrap();
            for g in &c.gates {
                let Kind::Switch { cases, params, .. } = &f.events[ev(f, g.stone)].kind else { panic!("{} {}", c.flow, g.stone) };
                assert_eq!(params.as_ref().and_then(|p| p.get("GameDataName")), Some(&Val::Str(STONE.to_string())), "{} {}", c.flow, g.stone);
                let to = |v: u32| cases.iter().find(|x| x.val == v).map(|x| x.ev as usize);
                assert_eq!(to(0), Some(ev(f, g.post)), "{} {}", c.flow, g.stone);
                assert_eq!(to(1), Some(ev(f, g.pre)), "{} {}", c.flow, g.stone);
                assert!(f.entries.iter().any(|e| e.name == g.entry));
            }
            // The game only offers the reward before the Deku Tree.
            assert!(reach(f, TALK, &state(c, false, false, true, false))[c.reward.1], "{}", c.flow);
            assert!(!reach(f, TALK, &state(c, true, false, true, false))[c.reward.1], "{}", c.flow);
        }
    }

    #[test]
    fn the_kokiri_wait_in_the_new_game_state_until_paid_whatever_the_story() {
        let Some(root) = real() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        for c in &CHORES {
            for open_forest in [false, true] {
                let mut b: Bf = load(&mut rf, c);
                if open_forest {
                    crate::open_world::kokiri::pin_flow(&mut b, c.flow).unwrap();
                }
                assert!(hook(&mut b, c).unwrap() >= 2, "{}", c.flow);
                assert!(hook(&mut b, c).is_err(), "{} took the hook twice", c.flow);
                let back: Bf = Bf::parse(&b.write().unwrap()).unwrap();
                assert_eq!(back, b);
                let f: &Flow = back.flows.iter().find(|f| f.name == c.flow).unwrap();
                for (stone, goto) in [(false, false), (true, false), (true, true), (false, true)] {
                    for g in &c.gates {
                        let unpaid: Vec<bool> = reach(f, g.entry, &state(c, stone, goto, true, false));
                        let paid: Vec<bool> = reach(f, g.entry, &state(c, stone, goto, true, true));
                        assert!(unpaid[ev(f, g.pre)] && !unpaid[ev(f, g.post)], "{} {} stone {stone} castle {goto}", c.flow, g.entry);
                        assert!(paid[ev(f, g.post)] && !paid[ev(f, g.pre)], "{} {} stone {stone} castle {goto}", c.flow, g.entry);
                    }
                    assert!(reach(f, TALK, &state(c, stone, goto, true, false))[c.reward.1], "{} stone {stone} castle {goto}", c.flow);
                    assert!(!reach(f, TALK, &state(c, stone, goto, true, true))[c.reward.1], "{} pays twice", c.flow);
                    assert!(!reach(f, TALK, &state(c, stone, goto, false, false))[c.reward.1], "{} pays for an unfinished chore", c.flow);
                    // Paid, the talk never reaches the castle story's lines.
                    let k: usize = ev(f, c.gates[0].at);
                    let Kind::Switch { cases, .. } = &f.events[k].kind else { panic!() };
                    assert!(cases.windows(2).all(|w| w[0].ev == w[1].ev), "{} castle switch not pinned", c.flow);
                }
            }
        }
    }

    #[test]
    fn the_reward_parts_set_the_paid_flag() {
        let Some(root) = real() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        for c in &CHORES {
            let b: Bf = load(&mut rf, c);
            let f: &Flow = b.flows.iter().find(|f| f.name == c.flow).unwrap();
            let main: u16 = f.entries.iter().find(|e| e.name == c.reward.0).unwrap().main;
            let mut seen: Vec<bool> = vec![false; f.events.len()];
            let mut todo: Vec<u16> = vec![main];
            let mut sets: bool = false;
            while let Some(at) = todo.pop() {
                if at == NONE || seen[at as usize] {
                    continue;
                }
                seen[at as usize] = true;
                let k: &Kind = &f.events[at as usize].kind;
                if matches!(k, Kind::Action { .. }) && flag_of(k) == Some(c.paid) && k.params().and_then(|p| p.get("Value")).is_some_and(|v| matches!(v, Val::Bool(x) if *x != 0)) {
                    sets = true;
                }
                match k {
                    Kind::Action { next, .. } | Kind::Join { next } => todo.push(*next),
                    Kind::Sub { next, flow, entry, .. } => {
                        todo.push(*next);
                        if flow.is_empty() {
                            todo.push(f.entries.iter().find(|e| e.name == *entry).unwrap().main);
                        }
                    }
                    Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => todo.extend(cases.iter().map(|c| c.ev)),
                    Kind::Fork { join, forks } => {
                        todo.push(*join);
                        todo.extend(forks.iter().copied());
                    }
                    Kind::Label { .. } => {}
                }
            }
            assert!(sets, "{} never sets {}", c.flow, c.paid);
            assert!(seen[c.reward.1], "{} reward entry does not reach the hand over", c.flow);
        }
    }

    #[test]
    fn the_schedules_keep_the_new_game_state_until_paid() {
        let Some(root) = real() else { return };
        let rf: Romfs = Romfs::open(&root).unwrap();
        let flags = |y: &Byml| -> Vec<String> { y.root.get(CONDS).unwrap().as_arr().unwrap().iter().map(|n| n.get(FLAG).and_then(|f| f.as_str()).unwrap_or("").to_string()).collect() };
        for c in &CHORES {
            let raw: Vec<u8> = rf.read(&crate::open_world::kokiri::schedule_path(c.flow)).unwrap();
            let old: Byml = Byml::parse(&raw).unwrap();
            let out: Vec<u8> = schedule(&raw, c).unwrap();
            assert!(out.len() <= raw.len(), "{} grew", c.flow);
            let y: Byml = Byml::parse(&out).unwrap();
            let was: Vec<String> = flags(&old);
            let p: usize = was.iter().position(|f| DONE.contains(&f.as_str())).unwrap();
            let now: Vec<String> = flags(&y);
            assert_eq!(&now[..p], &was[..p], "{}", c.flow);
            assert_eq!(now.len(), p + 1, "{}", c.flow);
            assert_eq!(now[p], c.paid, "{}", c.flow);
            let list: &[Node] = y.root.get(CONDS).unwrap().as_arr().unwrap();
            let olds: &[Node] = old.root.get(CONDS).unwrap().as_arr().unwrap();
            assert_eq!(list[p].get("ActionSchedule"), olds[p].get("ActionSchedule"), "{}", c.flow);
            assert_eq!(list[p].get("EventEntry"), olds[p].get("EventEntry"), "{}", c.flow);
            assert_eq!(y.root.get("DefaultSchedule"), old.root.get("DefaultSchedule"), "{}", c.flow);
            assert!(!now.iter().any(|f| DONE.contains(&f.as_str()) || f == GOTO), "{}: {now:?}", c.flow);
            // The Open Forest's post-Deku version no longer reads like the game's: the chore
            // schedule is always built from the game file.
            assert!(schedule(&out, c).is_err());
        }
    }
}
