//! Story scenes inside the dungeons, skipped by starting each dungeon past them. Always on.
//!
//! A new game starts with the state each scene leaves in its dungeon, and the event that played the
//! scene keeps only its quest step. That step is asked for only while the quest is not past it, so
//! a dungeon reached out of order never moves its quest back.
//!
//! - Forest Temple: the main hall starts without its raised elevator, as the Poe sisters' scene
//!   (Dm_ForestTemple_0010) leaves it. The hall's torches burn while the quest is before Step06, so
//!   the door asks for that step before it opens. The Poe fights, their paintings and the elevator
//!   they bring back are untouched.
//! - Fire Temple: Darunia (present until Dm_FireTemple_0010 has played) is gone, the smoke of his
//!   scene is off and the boss door is chained, which his scene does. The door to his room keeps
//!   his quest step.
//! - Water Temple: Ruto (present until Npc_Zora_Ruto_Adult_FastTouch) and the area that starts her
//!   scenes (until Dm_WaterTemple_0015 has played) are gone. The songs that move the water ask for
//!   her quest step: no check needs it sooner.
//! - Spirit Temple: the Silver Gauntlets chest opens like any other. Child Nabooru never appears,
//!   and neither does the area that starts her meeting. The game closes the crawl tunnel while the
//!   quest is exactly at Step05 (from the Requiem until her meeting moves it on), so the tunnel is
//!   always open instead. Navi's talk there about the witches is marked as heard.
//!   The owl's goodbye in the child Temple of Time starts, on foot or from a warp song, only
//!   once the scene after the chest has played. Nothing else reads that flag, so it is never
//!   set. The goodbye must not be marked as played instead: its own flags send away the owls of
//!   the Death Mountain Trail and Lake Hylia, and the Hyrule Field owl who opens the dream world.
//! - Ganon's Castle: the main room's door no longer plays Rauru's speech about the barriers. The
//!   Rainbow Bridge scene outside is untouched.

use crate::bfevfl::idx;
use std::path::Path;

use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Event, Flow, Kind};
use crate::error::{Error, Res};
use crate::open_world::guard::{flow_mut, step_of, text};
use crate::open_world::quest_order::{ask, exp_after, EXP_QUERY};
use crate::romfs::Romfs;
use crate::staging::Out;
use crate::start_defaults::Edit;
use crate::story_skip::{cut_scene, stage_late, step};

pub const NOTE: &str = "Story scenes inside the dungeons are skipped, and each dungeon starts in the state its scene leaves. Forest Temple: the Poe sisters have taken the flames and the elevator is down. Fire Temple: Darunia has left and the boss door is chained. Water Temple: Ruto has left. Spirit Temple: Nabooru is gone, the crawl tunnel is always open, nothing plays after the Silver Gauntlets chest, and the owl's goodbye in the Temple of Time is skipped, so the other owls stay. Ganon's Castle: Rauru's speech in the main room is skipped. The Poe fights, keys and puzzles are unchanged.";

/// Set when a new game starts.
pub const ON: [&str; 8] = [
    "ForestTemple_Elevator_BeforeDm0010",
    "HavePlayedEvent.Dm_ForestTemple_0010",
    "HavePlayedEvent.Dm_FireTemple_0010",
    "FireTemple_Room02_CreateChain",
    "HavePlayedEvent.Dm_WaterTemple_0010",
    "HavePlayedEvent.Dm_WaterTemple_0015",
    "Npc_Zora_Ruto_Adult_FastTouch",
    "HavePlayedEvent.SageOfSpirit_Navi_CrawlTunnel",
];
/// The smoke in front of the Fire Temple's boss door, until Darunia's door turns it off.
pub const SMOKE: &str = "Dm_FireTemple_0000_EffectFlag";
/// Child Nabooru in the Spirit Temple, and the area and event of her meeting.
pub const NABOORU: &str = "SageOfSpirit_Nabooru_On";
/// The crawl tunnel in the Spirit Temple.
pub const TUNNEL: &str = "SageOfSpirit_CrawlAnchor_On";

const AND_OP: i32 = 3;
const OR_OP: i32 = 4;
const NOT_OP: i32 = 5;

/// A formula that is the same whatever the save holds: a flag joined with its own negation.
fn fixed(name: &str, join: i32) -> Edit {
    let x: String = crate::always::ANY_FLAG.to_string();
    Edit::Exp(name.to_string(), vec![(0, x.clone()), (0, x), (NOT_OP, String::new()), (join, String::new())])
}

pub fn edits() -> Vec<Edit> {
    let mut out: Vec<Edit> = ON.iter().map(|f| Edit::Bool((*f).to_string(), true)).collect();
    out.push(Edit::Bool(SMOKE.to_string(), false));
    out.push(fixed(NABOORU, AND_OP));
    out.push(fixed(TUNNEL, OR_OP));
    out
}

pub const PREFIX: &str = "OOTRRScene";

pub const FOREST: &str = "ForestTemple_OpenDoor_Room01To02";
pub const FIRE: &str = "SageOfFire";
pub const WATER: &str = "SageOfWater";
pub const SPIRIT: &str = "SageOfSpirit";
pub const CASTLE: &str = "Defeat_Ganon";

type Patch = fn(&mut Bf) -> Res<()>;
pub const FLOWS: [(&str, Patch); 5] = [(FOREST, forest), (FIRE, fire), (WATER, water), (SPIRIT, spirit), (CASTLE, castle)];

/// The door's two sub calls (what comes before the move, and the move) and its played check.
const FOREST_DOOR: [(&str, &str); 2] = [("Event1", "PreMoveCommon"), ("Event0", "MoveTo_NoEndCamera")];
const FOREST_PLAYED: (&str, &str) = ("Event2", "Dm_ForestTemple_0010");
/// Darunia's door: the move, the played check after it and the quest step after his scenes.
const FIRE_DOOR: (&str, &str) = ("Event191", "MoveToPlusZ");
const FIRE_PLAYED: (&str, &str) = ("Event201", "HavePlayedEvent.Dm_FireTemple_0010");
const FIRE_STEP: (&str, &str) = ("Event32", "GetBossKey");
/// The last event of each song that moves the water.
pub const WATER_SONGS: [(&str, &str); 3] = [("Event22", "Dm_WaterTemple_0020"), ("Event24", "Dm_WaterTemple_0021"), ("Event31", "Dm_WaterTemple_0022")];
/// The scene after the Silver Gauntlets chest, the flow's two writes after it (what is between
/// places Link, Navi and the camera) and its quest step (after one line of Navi's).
const SPIRIT_SCENE: (&str, &str) = ("Event1", "Dm_DesertColossus_0030");
const SPIRIT_WRITES: [(&str, &str); 2] = [("Event190", "HavePlayedEvent.NaviTips_Gauntlet_01"), ("Event322", "HavePlayedEvent.NaviTips_Gauntlet_03")];
const SPIRIT_STEP: (&str, &str) = ("Event21", "Step07");
/// The main room's door plays the speech, and so does an older area event no map starts.
pub const SPEECH: &str = "Dm_InsideGanonCastle_0003";
pub const SPEECH_PLAYS: [&str; 2] = ["Event676", "Event105"];

fn differ(f: &Flow, what: &str) -> Error {
    Error::Msg(format!("dungeon scenes: {} has no {what}, the game files differ", f.name))
}

fn fresh(f: &Flow) -> Res<()> {
    if f.events.iter().any(|e| e.name.starts_with(PREFIX)) {
        return Err(Error::Msg(format!("dungeon scenes: {} is already edited", f.name)));
    }
    Ok(())
}

/// The event `name`, checked to hold the string `value` for `key`.
fn holding(f: &Flow, name: &str, key: &str, value: &str) -> Res<usize> {
    let i: Option<usize> = f.events.iter().position(|e| e.name == name && text(&e.kind, key) == Some(value));
    i.ok_or_else(|| differ(f, &format!("{name} with {value}")))
}

/// The sub call `name`, checked to call `entry`.
fn sub(f: &Flow, name: &str, entry: &str) -> Res<usize> {
    let i: Option<usize> = f.events.iter().position(|e| e.name == name && matches!(&e.kind, Kind::Sub { entry: x, .. } if x == entry));
    i.ok_or_else(|| differ(f, &format!("{name} calling {entry}")))
}

/// The event `name`, checked to ask for `step` of `quest`.
fn request(f: &Flow, name: &str, quest: &str, step: &str) -> Res<usize> {
    let i: Option<usize> = f.events.iter().position(|e| e.name == name && step_of(f, e, quest) == Some(step));
    i.ok_or_else(|| differ(f, &format!("{name} asking for {step}")))
}

/// Points event `i` at `to`. `from` is where the game's own event leads, when that is known.
fn lead(f: &mut Flow, i: usize, from: Option<u16>, to: u16) -> Res<()> {
    let name: String = f.events[i].name.clone();
    match &mut f.events[i].kind {
        Kind::Action { next, .. } | Kind::Sub { next, .. } if from.is_none_or(|x| x == *next) => {
            *next = to;
            Ok(())
        }
        _ => Err(Error::Msg(format!("dungeon scenes: {name} of {} leads elsewhere, the game files differ", f.name))),
    }
}

/// Asks whether `quest` is past `done`: goes to `then` if it is and to the request `want` if not.
fn unless_past(f: &mut Flow, quest: &str, done: &str, want: u16, then: u16) -> Res<u16> {
    let label: String = format!("{PREFIX}{}", f.events.len());
    ask(f, EXP_QUERY, &exp_after(quest, done), then, want, label)
}

fn add_step(f: &mut Flow, quest: &str, name: &str, then: u16) -> Res<u16> {
    let kind: Kind = step(f, quest, name)?;
    let at: usize = f.events.len();
    f.events.push(Event { name: format!("{PREFIX}{at}"), kind });
    lead(f, at, None, then)?;
    idx(at)
}

/// The main hall's door asks for Step06 before it opens, so the torches are out when Link sees
/// them. The played flag set at new game takes the door past the scene.
pub fn forest(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = flow_mut(b, FOREST)?;
    fresh(f)?;
    let [pre, door] = FOREST_DOOR;
    let pre: usize = sub(f, pre.0, pre.1)?;
    let door: u16 = idx(sub(f, door.0, door.1)?)?;
    holding(f, FOREST_PLAYED.0, "EventName", FOREST_PLAYED.1)?;
    let want: u16 = add_step(f, "SageOfForest", "Step06", door)?;
    let check: u16 = unless_past(f, "SageOfForest", "Step05", want, door)?;
    lead(f, pre, Some(door), check)
}

/// Darunia's door keeps his quest step. The check it made was whether his scene had played, which
/// is true from the start now.
pub fn fire(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = flow_mut(b, FIRE)?;
    fresh(f)?;
    let door: usize = sub(f, FIRE_DOOR.0, FIRE_DOOR.1)?;
    let played: u16 = idx(holding(f, FIRE_PLAYED.0, "GameDataName", FIRE_PLAYED.1)?)?;
    let want: u16 = idx(request(f, FIRE_STEP.0, "SageOfFire", FIRE_STEP.1)?)?;
    let check: u16 = unless_past(f, "SageOfFire", "MeetDarunia", want, NONE)?;
    lead(f, door, Some(played), check)
}

/// A song that moves the water asks for the step of Ruto's scene.
pub fn water(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = flow_mut(b, WATER)?;
    fresh(f)?;
    let mut songs: Vec<usize> = Vec::new();
    for (name, scene) in WATER_SONGS {
        songs.push(holding(f, name, "EventName", scene)?);
    }
    let want: u16 = add_step(f, "SageOfWater", "Step07", NONE)?;
    let check: u16 = unless_past(f, "SageOfWater", "Step06", want, NONE)?;
    for i in songs {
        lead(f, i, Some(NONE), check)?;
    }
    Ok(())
}

/// After the chest opens: the flow's own writes and the quest step. The scene and its played flag
/// (which starts the owl's goodbye), Link's move to the other hand of the colossus, the camera and
/// Navi's line are dropped. The scene's event becomes the first write, so the chest's own event
/// (crate::special) still leads to it.
pub fn spirit(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = flow_mut(b, SPIRIT)?;
    fresh(f)?;
    let [first, last] = SPIRIT_WRITES;
    let first: usize = holding(f, first.0, "GameDataName", first.1)?;
    let last: usize = holding(f, last.0, "GameDataName", last.1)?;
    let want: u16 = idx(request(f, SPIRIT_STEP.0, "SageOfSpirit", SPIRIT_STEP.1)?)?;
    lead(f, first, Some(idx(last)?), idx(last)?)?;
    let scene: usize = holding(f, SPIRIT_SCENE.0, "EventName", SPIRIT_SCENE.1)?;
    let write: Kind = f.events[first].kind.clone();
    f.events[scene] = Event { name: format!("{PREFIX}{scene}"), kind: write };
    let check: u16 = unless_past(f, "SageOfSpirit", "Step06", want, NONE)?;
    lead(f, last, None, check)
}

pub fn castle(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = flow_mut(b, CASTLE)?;
    fresh(f)?;
    for name in SPEECH_PLAYS {
        cut_scene(f, PREFIX, name, SPEECH)?;
    }
    Ok(())
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &Path) -> Res<()> {
    for (flow, patch) in FLOWS {
        stage_late(rf, late, work, flow, patch)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::byml::{Byml, Node};
    use crate::flow_extra::sim::{broken, run, sim, state, Scene};
    use crate::flow_sim::expr::truth;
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

    fn load(rf: &mut Romfs, flow: &str) -> Bf {
        Bf::parse(&rf.read_zs(&format!("Event/EventFlow/{flow}.bfevfl.zs")).unwrap()).unwrap()
    }

    /// The game's flows, and the same with every edit of this module.
    fn sims(root: &Path) -> (Sim, Sim) {
        let mut rf: Romfs = Romfs::open(root).unwrap();
        let mut done: std::collections::HashMap<String, Flow> = Default::default();
        for (flow, patch) in FLOWS {
            let mut b: Bf = load(&mut rf, flow);
            patch(&mut b).unwrap();
            done.insert(flow.to_string(), b.flows.remove(0));
        }
        (sim(root, Default::default()).unwrap(), sim(root, done).unwrap())
    }

    fn scene(flow: &str, entry: &str, set: &[(&str, &str)]) -> Scene {
        Scene { flow: flow.to_string(), entry: entry.to_string(), set: set.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), own: Vec::new() }
    }

    /// The new game flags of this module with one quest at `step`.
    fn begun<'a>(quest: &'a str, step: &'a str) -> Vec<(&'a str, &'a str)> {
        ON.iter().map(|f| (*f, "true")).chain([(SMOKE, "false"), (quest, step)]).collect()
    }

    fn played(fins: &[Fin]) -> Vec<String> {
        let mut out: Vec<String> = fins.iter().flat_map(|f| f.m.trans.clone()).collect();
        out.sort();
        out.dedup();
        out
    }

    fn wrote(f: &Fin, name: &str) -> Option<String> {
        f.m.writes.get(name).cloned()
    }

    /// Every path of `entry` ends, plays only `scenes` and leaves `quest` at the second step of each
    /// pair when it starts at the first.
    fn moves(s: &mut Sim, flow: &str, entry: &str, quest: &str, scenes: &[&str], steps: &[(&str, &str)]) {
        for (at, after) in steps {
            let fins: Vec<Fin> = run(s, &scene(flow, entry, &begun(quest, at))).unwrap();
            assert!(!fins.is_empty() && broken(&fins) == 0, "{entry} at {at}");
            assert_eq!(played(&fins), scenes, "{entry} at {at}");
            for f in &fins {
                assert_eq!(wrote(f, quest).as_deref().unwrap_or(at), *after, "{entry} at {at}");
            }
        }
    }

    #[test]
    fn every_flow_edit_reads_back_calls_no_new_flow_and_is_refused_twice() {
        let Some(root) = real() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let subs = |b: &Bf| b.flows[0].events.iter().filter(|e| matches!(e.kind, Kind::Sub { .. })).count();
        for (flow, patch) in FLOWS {
            let mut b: Bf = load(&mut rf, flow);
            let before: usize = subs(&b);
            patch(&mut b).unwrap_or_else(|e| panic!("{flow}: {e}"));
            assert_eq!(subs(&b), before, "{flow}");
            assert_eq!(Bf::parse(&b.write().unwrap()).unwrap(), b, "{flow}");
            assert!(patch(&mut b).is_err(), "{flow} took the edit twice");
        }
    }

    #[test]
    fn every_new_game_edit_changes_something_the_game_has() {
        let Some(root) = real() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut y: Byml = rf.read_byml(crate::chest_slot::LIST).unwrap();
        let all: Vec<Edit> = edits();
        assert_eq!(all.len(), ON.len() + 3);
        for e in &all {
            assert!(crate::start_defaults::apply_one(&mut y, e).unwrap(), "{e:?} changes nothing");
            assert!(!crate::start_defaults::apply_one(&mut y, e).unwrap(), "{e:?}");
        }
    }

    #[test]
    fn the_maps_hold_what_the_scenes_remove_by_these_flags() {
        let Some(root) = real() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        for (file, kind, flag, negated) in [
            ("Banc/ForestTemple/ForestTemple_Static.bcett.byml.zs", "Obj_ForestTemple_Elevator_A_01", ON[0], true),
            ("Banc/FireTemple/FireTemple_Dynamic.bcett.byml.zs", "Npc_Goron_Darunia_Adult", ON[2], true),
            ("Banc/FireTemple/FireTemple_Static.bcett.byml.zs", "EftLoc_FireTemple_Door_A_01", SMOKE, false),
            ("Banc/SpiritTemple/SpiritTemple_Static.bcett.byml.zs", "Npc_Gerudo_Nabooru_Child", NABOORU, false),
            ("Banc/SpiritTemple/SpiritTemple_Dynamic.bcett.byml.zs", "CrawlAnchor", TUNNEL, false),
        ] {
            let y: Byml = rf.read_byml(file).unwrap();
            let held: bool = y.root.get("Actors").and_then(|a| a.as_arr()).unwrap().iter().any(|a| {
                let p: Option<&Node> = a.get("Presence");
                a.get("Gyaml").and_then(|g| g.as_str()) == Some(kind)
                    && p.and_then(|p| p.get("FlagName")).and_then(|f| f.as_str()) == Some(flag)
                    && p.and_then(|p| p.get("IsNegation")) == Some(&Node::Bool(negated))
            });
            assert!(held, "{kind} is not held by {flag}");
        }
    }

    /// The game closes the tunnel at exactly Step05, when only Nabooru's meeting moves the quest on:
    /// with her gone and the game's formula, the child could not crawl in.
    #[test]
    fn the_tunnel_stays_open_and_nabooru_away_whatever_the_spirit_step() {
        let Some(root) = real() else { return };
        let mut s: Sim = sim(&root, Default::default()).unwrap();
        let (tunnel, nabooru): (u32, u32) = (crate::start_defaults::key(TUNNEL), crate::start_defaults::key(NABOORU));
        for (step, open, there) in [("Step04", true, false), ("Step05", false, true), ("Step05_01", true, true), ("Step06", true, true), ("Step07", true, false)] {
            let st = state(&mut s, &scene(SPIRIT, "", &[("Sequence_IsChildhood", "true"), ("Step_SageOfSpirit", step)])).unwrap();
            assert_eq!(truth(&s.db, &st, tunnel, 0), Some(open), "the game's tunnel at {step}");
            assert_eq!(truth(&s.db, &st, nabooru, 0), Some(there), "the game's Nabooru at {step}");
        }
        let x: String = crate::always::ANY_FLAG.to_string();
        let terms = |join: i32| vec![(0, x.clone()), (0, x.clone()), (5, String::new()), (join, String::new())];
        let all: Vec<Edit> = edits();
        // Op 5 is not, 4 is or and 3 is and: x or not x, and x and not x.
        assert!(all.contains(&Edit::Exp(TUNNEL.to_string(), terms(4))));
        assert!(all.contains(&Edit::Exp(NABOORU.to_string(), terms(3))));
    }

    #[test]
    fn the_forest_door_asks_for_step06_without_the_poe_sisters_scene() {
        let Some(root) = real() else { return };
        let (mut old, mut new): (Sim, Sim) = sims(&root);
        let a: Vec<Fin> = run(&mut old, &scene(FOREST, "MoveToPlusZ", &[("Step_SageOfForest", "Step05")])).unwrap();
        assert!(played(&a).contains(&FOREST_PLAYED.1.to_string()));
        let steps = [("Ready", "Step06"), ("Step05", "Step06"), ("Step06", "Step06"), ("Step06_1_1", "Step06_1_1"), ("Step09", "Step09"), ("Complete", "Complete")];
        moves(&mut new, FOREST, "MoveToPlusZ", "Step_SageOfForest", &[], &steps);
    }

    #[test]
    fn darunias_door_keeps_his_step_without_his_scenes() {
        let Some(root) = real() else { return };
        let (mut old, mut new): (Sim, Sim) = sims(&root);
        let a: Vec<Fin> = run(&mut old, &scene(FIRE, "FireTemple_DaruniaDemo", &[("Step_SageOfFire", "MeetDarunia")])).unwrap();
        assert_eq!(played(&a), ["Dm_FireTemple_0000", "Dm_FireTemple_0010"]);
        let steps = [("Ready", "GetBossKey"), ("MeetDarunia", "GetBossKey"), ("GetBossKey", "GetBossKey"), ("MeetBoss", "MeetBoss"), ("GoToWarpPoint", "GoToWarpPoint"), ("Complete", "Complete")];
        moves(&mut new, FIRE, "FireTemple_DaruniaDemo", "Step_SageOfFire", &[], &steps);
    }

    #[test]
    fn each_water_song_asks_for_rutos_step_unless_the_quest_is_past_it() {
        let Some(root) = real() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut b: Bf = load(&mut rf, WATER);
        water(&mut b).unwrap();
        let f: &Flow = &b.flows[0];
        for (name, scene) in WATER_SONGS {
            let i: usize = holding(f, name, "EventName", scene).unwrap();
            let Kind::Action { next, .. } = &f.events[i].kind else { panic!("{name}") };
            let check: &Kind = &f.events[*next as usize].kind;
            assert_eq!(text(check, "GameDataName"), Some("SageOfWater_IsAfter_Step06_Exp"), "{name}");
            let Kind::Switch { cases, .. } = check else { panic!("{name} does not lead to a check") };
            // Case 0 is true and case 1 is false: a quest past the step ends there.
            assert!(cases.len() == 1 && cases[0].val == 1, "{name}");
            assert_eq!(step_of(f, &f.events[cases[0].ev as usize], WATER), Some("Step07"), "{name}");
        }
    }

    /// The chest still opens (crate::special gives its item there). The rest is writes.
    #[test]
    fn the_silver_gauntlets_chest_opens_and_no_scene_follows() {
        let Some(root) = real() else { return };
        let (mut old, mut new): (Sim, Sim) = sims(&root);
        let entry: &str = "SageOfSpirit_NaboorIsTakenAway";
        let a: Vec<Fin> = run(&mut old, &scene(SPIRIT, entry, &[("Step_SageOfSpirit", "Step06")])).unwrap();
        assert_eq!(played(&a), [SPIRIT_SCENE.1, crate::special::BASE]);
        let steps = [("Ready", "Step07"), ("Step05", "Step07"), ("Step06", "Step07"), ("Step08_01", "Step08_01"), ("Step10", "Step10"), ("Complete", "Complete")];
        moves(&mut new, SPIRIT, entry, "Step_SageOfSpirit", &[crate::special::BASE], &steps);
        for f in run(&mut new, &scene(SPIRIT, entry, &begun("Step_SageOfSpirit", "Step05"))).unwrap() {
            assert_eq!(wrote(&f, TAKEN), None, "this flag starts the owl's goodbye");
            for (_, flag) in SPIRIT_WRITES {
                assert_eq!(wrote(&f, flag).as_deref(), Some("false"), "{flag}");
            }
        }
    }

    const TAKEN: &str = "HavePlayedEvent.Dm_DesertColossus_0030";
    const GOODBYE: [&str; 2] = ["HavePlayedEvent.Dm_TimeTemple_0086", "HavePlayedEvent.Dm_TimeTemple_0087"];

    /// Both ways to the goodbye need the flag the chest no longer sets.
    #[test]
    fn the_owls_goodbye_needs_the_scene_after_the_chest() {
        let Some(root) = real() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        // On foot: the owl and the three areas that start him are made once the flag is set.
        let a = crate::ainb::Ainb::parse(&rf.read("Logic/Market_Child_Prefab_a927.logic.module.ainb").unwrap()).unwrap();
        let made: Vec<(i16, usize)> = (0..a.els.len())
            .filter_map(|i| a.find_in(i, 1, "Logic_Create").and_then(|g| a.input(1, g)).filter(|x| x.src >= 0).map(|x| (x.src, i)))
            .collect();
        assert_eq!(made.len(), 4);
        for (gate, i) in made {
            let g: usize = a.find_in(gate as usize, 1, "BoolMulti").unwrap();
            let read: i16 = a.input(1, g).unwrap().src;
            assert_eq!(a.in_str(read as usize, "GameDataNameBool"), Some(TAKEN), "element {i}");
        }
        // By warp song: the arrival with the owl is behind the same flag and not yet played.
        let b: Bf = load(&mut rf, "Dm_SY_Ocarina");
        let f: &Flow = &b.flows[0];
        let arrive: Vec<usize> = (0..f.events.len()).filter(|&i| text(&f.events[i].kind, "BootEventName") == Some("SageOfSpirit_OcarinaBackTimeTemple")).collect();
        assert_eq!(arrive.len(), 1);
        let into = |to: usize| -> Vec<(usize, u32)> {
            f.events.iter().enumerate().flat_map(|(i, e)| match &e.kind {
                Kind::Switch { cases, .. } => cases.iter().filter(|c| c.ev as usize == to).map(|c| (i, c.val)).collect::<Vec<_>>(),
                Kind::Action { next, .. } | Kind::Sub { next, .. } | Kind::Join { next } if *next as usize == to => vec![(i, u32::MAX)],
                _ => Vec::new(),
            }).collect()
        };
        let mut at: usize = arrive[0];
        // The song, then the two goodbye scenes not played (case 1), then the flag set (case 0).
        for (flag, case) in [(None, None), (Some(GOODBYE[0]), Some(1)), (Some(GOODBYE[1]), Some(1)), (Some(TAKEN), Some(0))] {
            let from: Vec<(usize, u32)> = into(at);
            assert_eq!(from.len(), 1, "{at}");
            assert_eq!(text(&f.events[from[0].0].kind, "GameDataName"), flag);
            assert!(case.is_none_or(|c| c == from[0].1), "{flag:?}");
            at = from[0].0;
        }
    }

    /// The goodbye's flags take the ride owls off their maps, so nothing here may set them.
    #[test]
    fn the_goodbyes_flags_send_the_other_owls_away_and_are_never_set() {
        for flag in GOODBYE {
            assert!(!ON.contains(&flag) && !crate::story_skip::OWL_FLAGS.contains(&flag), "{flag}");
        }
        assert!(!ON.contains(&TAKEN));
        let Some(root) = real() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        for (file, owl) in [
            ("Banc/DeathMountainTrail/DeathMountainTrail_Child_Static.bcett.byml.zs", crate::qol::owl::OWL),
            ("Banc/HyruleField/HyruleField_Child_Static.bcett.byml.zs", crate::qol::owl::LAKE_OWL),
        ] {
            let y: Byml = rf.read_byml(file).unwrap();
            let actors: &[Node] = y.root.get("Actors").and_then(|a| a.as_arr()).unwrap();
            let gone: bool = actors.iter().filter(|a| a.get("Gyaml").and_then(|g| g.as_str()) == Some(owl)).any(|a| {
                let p: Option<&Node> = a.get("Presence");
                p.and_then(|p| p.get("FlagName")).and_then(|x| x.as_str()) == Some(GOODBYE[0]) && p.and_then(|p| p.get("IsNegation")) == Some(&Node::Bool(true))
            });
            assert!(gone, "{owl}");
        }
        let mut b: Bf = load(&mut rf, SPIRIT);
        let sets = |b: &Bf| b.flows[0].events.iter().filter(|e| GOODBYE.iter().chain(&[TAKEN]).any(|x| text(&e.kind, "GameDataName") == Some(x))).count();
        spirit(&mut b).unwrap();
        assert_eq!(sets(&b), 0);
    }

    #[test]
    fn the_castle_door_skips_the_speech_and_the_rainbow_bridge_keeps_its_scene() {
        let Some(root) = real() else { return };
        let (mut old, mut new): (Sim, Sim) = sims(&root);
        let (quest, seen): (&str, &str) = ("Step_Defeat_Ganon", "HavePlayedEvent.GanonCastle_Dungeon_SeeTowerBarrier");
        let door: &str = "GanonCastle_Adult_Field_SeeTowerBarrier_FromDoor";
        let a: Vec<Fin> = run(&mut old, &scene(CASTLE, door, &[(quest, "Step02")])).unwrap();
        let b: Vec<Fin> = run(&mut new, &scene(CASTLE, door, &begun(quest, "Step02"))).unwrap();
        assert_eq!(played(&a), [SPEECH]);
        moves(&mut new, CASTLE, door, quest, &[], &[("Step02", "Step03")]);
        assert!(a.iter().chain(&b).all(|f| wrote(f, seen).as_deref() == Some("true")));
        let bridge: &str = "GanonCastle_Adult_Field_Rainbow";
        let c: Vec<Fin> = run(&mut old, &scene(CASTLE, bridge, &[(quest, "Step01")])).unwrap();
        let d: Vec<Fin> = run(&mut new, &scene(CASTLE, bridge, &begun(quest, "Step01"))).unwrap();
        assert_eq!(played(&c), ["Dm_InsideGanonCastle_0000"]);
        assert_eq!(played(&d), played(&c));
    }
}
