//! Checks that the mod itself marks as done, for the Archipelago client.
//!
//! An NPC, song or scene check has no flag of its own that stays true to the place once items are
//! shuffled: its get flag (HavePlayedGetEvent) belongs to the item. So the build adds a saved flag
//! for each one and sets it when the check gives its item.
//!
//! The flag is set right before the give. An item get can ask for an autosave while it runs, so a
//! flag set after it could be missing from that save: the NPC would have given its item, and
//! another player would never get theirs.

use crate::bfevfl::idx16;
use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::path::Path as P;

use crate::bfevfl::{Bf, Flow, Kind, Val};
use crate::dungeon_credit::{action_slot, set_bool, HOLDER, SET};
use crate::error::{Error as E, Res};
use crate::romfs::Romfs;
use crate::slice::data::Data;
use crate::staging::Out;

use super::export::Detect;

pub const PREFIX: &str = "OOTRR.Check.";
const FLOWS: &str = "Event/EventFlow";
const EXT: &str = ".bfevfl.zs";

/// Checks whose give event cannot stand for "the item was given":
/// - the frogs' songs and the bug game start the performance or the game itself,
/// - Medigoron and the crater scrub start a sale, which the player can turn down.
pub const NOT_A_GIVE: [&str; 8] = [
    "ZR Frogs Zeldas Lullaby",
    "ZR Frogs Eponas Song",
    "ZR Frogs Sarias Song",
    "ZR Frogs Suns Song",
    "ZR Frogs Song of Time",
    "ZR Frogs Bug Game",
    "GC Medigoron",
    "DMC Deku Scrub",
];

pub fn flag(loc: &str) -> String {
    format!("{PREFIX}{}", &crate::settings::digest::sha256_hex(loc.as_bytes())[..12])
}

/// The flow files (without extension) and events that give the item of a flow location.
fn gives(l: &crate::flow_locations::Loc) -> impl Iterator<Item = (&str, &str)> {
    l.edits
        .iter()
        .filter(|e| e.role == "grant")
        .flat_map(|e| std::iter::once(&e.file).chain(e.also.iter()).map(move |f| (f.trim_end_matches(".bfevfl"), e.event.as_str())))
}

/// True when the build can mark this check as done.
pub fn markable(d: &Data, name: &str) -> bool {
    let Some(l) = d.flow.by_name(name) else { return false };
    if NOT_A_GIVE.contains(&name) {
        return false;
    }
    if gives(l).next().is_none() {
        // The sun and the spinning pot give their item from a flow the build adds.
        return crate::flow_extra::scripted(name);
    }
    // The Gerudo Valley and Fortress cows share one event, which cannot tell them apart.
    let mine: BS<(&str, &str)> = gives(l).collect();
    !d.flow.locs.iter().any(|o| o.name != name && gives(o).any(|g| mine.contains(&g)))
}

/// The flag of each of `names` that only a mark can show, by location.
pub fn wanted<'a>(d: &Data, names: impl Iterator<Item = &'a str>) -> Res<BM<String, String>> {
    let det: Detect = Detect::load()?;
    let shared: BS<String> = det.shared(d)?;
    let mut out: BM<String, String> = BM::new();
    for n in names {
        if det.needs_mark(d, &shared, n)? {
            out.insert(n.to_string(), flag(n));
        }
    }
    Ok(out)
}

/// The flags of `marks` whose checks the plan skips: a new game gives their items, so the scenes
/// that would set them never play (crate::slice::edit::skipped_locations). Without them, another
/// player's item there was never sent.
pub fn given(p: &crate::slice::support::Plan, marks: &BM<String, String>) -> Vec<String> {
    crate::slice::edit::skipped_locations(p).into_iter().filter_map(|l| marks.get(l).cloned()).collect()
}

/// Sets `flag` right before the event named `event`, on every way into it.
fn mark(b: &mut Bf, event: &str, flag: &str) -> Res<bool> {
    for f in b.flows.iter_mut() {
        let Some(at) = f.events.iter().position(|e| e.name == event) else { continue };
        let (a, set): (u16, u16) = action_slot(f, HOLDER, SET)?;
        crate::debug_names::before(f, at, Kind::Action { next: idx16(at)?, actor: a, act: set, params: Some(set_bool(flag.to_string())) })?;
        return Ok(true);
    }
    Ok(false)
}

/// The flags of `want` that a flow sets on a way its entries reach.
fn set_by(f: &Flow, want: &BS<&str>, out: &mut BS<String>) -> Res<()> {
    for (i, e) in f.events.iter().enumerate() {
        let Kind::Action { params: Some(c), .. } = &e.kind else { continue };
        let Some(Val::Str(n)) = c.get("GameDataName") else { continue };
        if want.contains(n.as_str()) && !out.contains(n) && super::markers::reached(f, idx16(i)?) {
            out.insert(n.clone());
        }
    }
    Ok(())
}

/// The flags of `marks` that the flows of the mod in `work` set.
pub fn staged(rf: &mut Romfs, work: &P, marks: &BM<String, String>) -> Res<BS<String>> {
    let want: BS<&str> = marks.values().map(|s| s.as_str()).collect();
    let mut out: BS<String> = BS::new();
    let dir = FLOWS.split('/').fold(work.to_path_buf(), |a, s| a.join(s));
    if want.is_empty() || !dir.is_dir() {
        return Ok(out);
    }
    for e in std::fs::read_dir(&dir)? {
        let p = e?.path();
        if !p.file_name().and_then(|s| s.to_str()).is_some_and(|s| s.ends_with(EXT)) {
            continue;
        }
        let b: Bf = Bf::parse(&rf.zs.decompress(&std::fs::read(&p)?)?)?;
        for f in &b.flows {
            set_by(f, &want, &mut out)?;
        }
    }
    Ok(out)
}

/// Marks the checks that no dropped scene marks already (crate::story_skip::SceneGive::mark),
/// on top of the flows in `work`.
pub fn stage(rf: &mut Romfs, d: &Data, work: &P, tail: &mut Vec<Out>, marks: &BM<String, String>) -> Res<()> {
    let have: BS<String> = staged(rf, work, marks)?;
    let mut by_file: BM<String, Vec<(String, String)>> = BM::new();
    for (loc, flag) in marks.iter().filter(|(_, f)| !have.contains(*f)) {
        let Some(l) = d.flow.by_name(loc) else { continue };
        for (file, event) in gives(l) {
            by_file.entry(file.to_string()).or_default().push((event.to_string(), flag.clone()));
        }
    }
    for (stem, hooks) in &by_file {
        let path: String = format!("{FLOWS}/{stem}{EXT}");
        let local: bool = tail.iter().any(|o| o.path == path) || path.split('/').fold(work.to_path_buf(), |a, s| a.join(s)).is_file();
        // A cow's own flow exists only when the build split that cow from the others.
        if !local && !rf.has(&path)? {
            continue;
        }
        crate::story_skip::stage_late(rf, tail, work, stem, |b| {
            for (event, flag) in hooks {
                mark(b, event, flag)?;
            }
            Ok(())
        })?;
    }
    Ok(())
}

/// Refuses a mod that does not mark a check another player's item is at: it could never be sent.
/// Returns the other checks it does not mark.
pub fn verify(rf: &mut Romfs, d: &Data, work: &P, marks: &BM<String, String>, placed: &BM<String, String>) -> Res<Vec<String>> {
    let have: BS<String> = staged(rf, work, marks)?;
    let missed: Vec<&String> = marks.iter().filter(|(_, f)| !have.contains(*f)).map(|(l, _)| l).collect();
    let lost: Vec<&str> = missed.iter().filter(|l| placed.get(**l).is_some_and(|i| super::item::foreign_actor(d, i).is_some())).map(|l| l.as_str()).collect();
    if !lost.is_empty() {
        return Err(E::Msg(format!("Archipelago: another player's item is at {}, but the mod cannot tell the client when it is found. Report this with your settings string", lost.join(", "))));
    }
    Ok(missed.into_iter().cloned().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_game_keeps_its_own_items_and_leaves_another_player_s_to_them() {
        use crate::ap::item::{register, Foreign, LABEL};
        let mut d: Data = Data::load().unwrap();
        let label: String = format!("{LABEL}0123456789ab");
        register(&mut d, &[Foreign { label: label.clone(), item: "Bow".to_string(), player: "Ami".to_string(), progression: true }]).unwrap();
        let [letter, song] = crate::start_state::KAKARIKO_LOCATIONS;
        let placed: BM<String, String> = [(letter.to_string(), label), (song.to_string(), "Boomerang".to_string())].into();
        let seed = crate::settings::seed::SeedFile::new("x", &crate::settings::Settings::default(), "game", placed).unwrap();
        assert_eq!(crate::slice::edit::skipped_items(&d, &seed, &[letter, song], crate::bombchu_bag::Bag::One).unwrap(), ["Item_Boomerang"]);
    }

    #[test]
    fn a_check_flag_is_a_valid_saved_flag_and_each_check_has_its_own() {
        let d: Data = Data::load().unwrap();
        let mut seen: BS<String> = BS::new();
        for l in &d.flow.locs {
            let f: String = flag(&l.name);
            assert_eq!(f.len(), PREFIX.len() + 12);
            assert!(f.len() <= super::super::saved::MAX_NAME && super::super::export::location_flag(&f));
            assert!(seen.insert(f), "{}", l.name);
        }
    }

    #[test]
    fn sales_games_and_shared_events_are_never_marked() {
        let d: Data = Data::load().unwrap();
        for n in NOT_A_GIVE {
            assert!(d.flow.by_name(n).is_some(), "{n} is not a flow location");
            assert!(!markable(&d, n), "{n}");
        }
        for n in ["GV Cow", "GF Cow", "KF Midos Top Left Chest", "No Such Place"] {
            assert!(!markable(&d, n), "{n}");
        }
        for n in ["HC Malon Egg", "Kak Man on Roof", "LH Sun", "GC Pot Freestanding PoH", "ToT Light Arrows Cutscene", "Sheik in Forest", "Queen Gohma", "Kak 50 Gold Skulltula Reward"] {
            assert!(markable(&d, n), "{n}");
        }
    }

    /// Every give event that is marked must be a plain give: a call that ends with the item, or
    /// the pouch add. A new flow location whose event starts a sale or a game fails here.
    #[test]
    fn every_marked_event_of_the_game_hands_the_item_over() {
        let p = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return;
        }
        let d: Data = Data::load().unwrap();
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let names: Vec<&str> = d.flow.locs.iter().map(|l| l.name.as_str()).collect();
        let mut checked: usize = 0;
        for name in wanted(&d, names.into_iter()).unwrap().into_keys() {
            for (file, event) in gives(d.flow.by_name(&name).unwrap()) {
                let Ok(raw) = rf.read_zs(&format!("{FLOWS}/{file}{EXT}")) else {
                    assert!(file.starts_with("Animal_Cow_"), "{name}: {file} is missing");
                    continue;
                };
                let b: Bf = Bf::parse(&raw).unwrap();
                let (f, e) = b.flows.iter().find_map(|f| f.events.iter().find(|e| e.name == event).map(|e| (f, e))).unwrap_or_else(|| panic!("{name}: no {event} in {file}"));
                let ok: bool = match &e.kind {
                    Kind::Sub { entry, .. } => ["GetInEvent", "GetPouchContentByActorName", "NpcCommon_HandOver_NpcToPlayer", "TakenReward_Common_Event"].iter().any(|x| entry.starts_with(x)),
                    Kind::Action { actor, act, .. } => f.actors[usize::from(*actor)].actions[usize::from(*act)] == "EventTriggerAddOrRemovePouchContent",
                    _ => false,
                };
                assert!(ok, "{name}: {file} {event} is {:?}", e.kind);
                checked += 1;
            }
        }
        assert!(checked >= 80, "{checked}");
    }

    #[test]
    fn a_mark_comes_before_its_give_on_every_way_in() {
        use crate::bfevfl::{Actor, Entry, Event};
        let give = |next: u16| Kind::Sub { next, params: None, flow: "Dm_SY_GetInEvent".to_string(), entry: "GetInEvent".to_string() };
        let actor = Actor { name: "EventSystemActor".to_string(), sub: String::new(), arg: String::new(), actions: vec!["Wait".to_string()], queries: Vec::new(), params: None, ep: 0, cut: 0 };
        let wait = |next: u16| Kind::Action { next, actor: 0, act: 0, params: None };
        let f: Flow = Flow {
            name: "F".to_string(),
            actors: vec![actor],
            events: vec![Event { name: "A".to_string(), kind: wait(1) }, Event { name: "Give".to_string(), kind: give(2) }, Event { name: "End".to_string(), kind: wait(u16::MAX) }],
            entries: vec![
                Entry { name: "Long".to_string(), subs: Vec::new(), vars: Vec::new(), main: 0, pad: 0 },
                Entry { name: "Short".to_string(), subs: Vec::new(), vars: Vec::new(), main: 1, pad: 0 },
            ],
        };
        let mut b: Bf = Bf { ver: [0; 4], bom: 0xfeff, shift: 3, pad: 0, name: "F".to_string(), flows: vec![f], tls: Vec::new() };
        assert!(mark(&mut b, "Give", "OOTRR.Check.x").unwrap());
        assert!(!mark(&mut b, "Nothing", "OOTRR.Check.x").unwrap());
        let f: &Flow = &b.flows[0];
        let at: u16 = f.entries[1].main;
        assert_eq!(at, 3);
        let Kind::Action { next: first, .. } = f.events[0].kind else { panic!() };
        assert_eq!(first, at);
        let Kind::Action { next, .. } = f.events[usize::from(at)].kind else { panic!() };
        assert_eq!(next, 1);
        let mut out: BS<String> = BS::new();
        set_by(f, &BS::from(["OOTRR.Check.x", "OOTRR.Check.y"]), &mut out).unwrap();
        assert_eq!(out, BS::from(["OOTRR.Check.x".to_string()]));
        // A mark on a way nothing reaches does not count.
        let mut cut: Flow = f.clone();
        cut.entries.clear();
        out.clear();
        set_by(&cut, &BS::from(["OOTRR.Check.x"]), &mut out).unwrap();
        assert!(out.is_empty());
    }
}
