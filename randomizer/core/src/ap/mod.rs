use std::path::Path as P;

use crate::ainb::Ainb;
use crate::bfevfl::Bf;
use crate::byml::Byml;
use crate::error::{Error, Res};
use crate::flow_extra::analyzed::{Need, Reach};
use crate::flow_locations::dict_id;
use crate::flow_sim::load::Disk;
use crate::progressive::{ANALYZED_TABLE, SETTING_TABLE};
use crate::romfs::Romfs;
use crate::staging::{edit_staged, rewrite, Out};
use crate::zs;

pub mod build;
pub mod checks;
pub mod container;
pub mod export;
pub mod item;
pub mod mailbox;
pub mod markers;
pub mod medal;
pub mod pack;
pub mod patch;
pub mod pickup;
pub mod saved;
pub mod watch;
pub mod world;

use mailbox::Record;

/// The file of [`mailbox::WINDOW_FLOW`], which holds the pouch add of every item get.
pub const WINDOW_FILE: &str = "Event/EventFlow/GetPouchContent.bfevfl.zs";

pub fn edit_zs(rf: &mut Romfs, outs: &mut Vec<Out>, path: &str, f: impl FnOnce(&[u8]) -> Res<Vec<u8>>) -> Res<()> {
    match outs.iter().position(|o| o.path == path) {
        Some(i) => {
            let id: Option<u32> = dict_id(&outs[i].z);
            let raw: Vec<u8> = rf.zs.decompress(&outs[i].z)?;
            let out: Vec<u8> = f(&raw)?;
            outs[i].new = out.len();
            outs[i].z = zs::compress_raw(&out, id)?;
        }
        None => outs.push(rewrite(rf, path, f)?),
    }
    Ok(())
}

fn flow_edit(raw: &[u8], what: &str, f: impl FnOnce(&mut Bf) -> Res<()>) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    f(&mut b)?;
    let out: Vec<u8> = b.write()?;
    if Bf::parse(&out)? != b {
        return Err(Error::Msg(format!("{what}: the patched flow does not parse back to the edited model")));
    }
    Ok(out)
}

fn table_edit(raw: &[u8], f: impl FnOnce(&mut Byml) -> Res<()>) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    f(&mut y)?;
    y.write()
}

pub fn give_need(rf: &Romfs) -> Res<Need> {
    let mut src: Disk = Disk::new(rf.again()?, None, Vec::new());
    let mut r: Reach = Reach::new(&mut src);
    r.need(mailbox::GIVE_FLOW, mailbox::GIVE_ENTRY)
}

/// Stages the markers, the mailbox for `recs` and the saved flags, `marks` (crate::ap::checks) with
/// them. The flags in `given` are some of `marks`: the checks whose items a new game gives
/// (crate::ap::checks::given), set together with the seed flag. Each of the chests `chests` that
/// the build put on a spare flag gets a flag the client can read (saved::name_chest_flags).
#[allow(clippy::too_many_arguments)]
pub fn stage(rf: &mut Romfs, outs: &mut Vec<Out>, work: &P, seed: &str, recs: &[Record], marks: &[String], given: &[String], bag: crate::bombchu_bag::Bag, chests: &[u64]) -> Res<()> {
    let seed_flag: String = markers::seed_flag(seed);
    let goal_flag: String = markers::goal_flag(seed);
    let mut names: Vec<String> = vec![seed_flag.clone(), goal_flag.clone()];
    names.extend(mailbox::flags(recs));
    names.extend(marks.iter().cloned());
    edit_staged(rf, outs, work, crate::chest_slot::LIST, true, |raw| {
        table_edit(raw, |y| {
            saved::name_chest_flags(y, chests)?;
            saved::add_bools(y, &names).map(|_| ())
        })
    })?;
    // The seed flag goes in last, so it is set first and a save that has it can be linked.
    for (h, flag) in given.iter().map(|g| (markers::SEED, g)).chain([(markers::SEED, &seed_flag), (markers::GOAL, &goal_flag)]) {
        edit_staged(rf, outs, work, h.file, true, |raw| flow_edit(raw, "markers", |b| markers::patch(b, h, flag).map(|_| ())))?;
    }
    if recs.is_empty() {
        return Ok(());
    }
    let need: Need = give_need(rf)?;
    edit_staged(rf, outs, work, mailbox::GIVE_FILE, true, |raw| flow_edit(raw, "mailbox", |b| mailbox::add_entries(b, recs, bag).map(|_| ())))?;
    edit_staged(rf, outs, work, WINDOW_FILE, true, |raw| flow_edit(raw, "mailbox", mailbox::patch_window))?;
    edit_staged(rf, outs, work, SETTING_TABLE, true, |raw| table_edit(raw, |y| mailbox::add_settings(y, recs).map(|_| ())))?;
    edit_staged(rf, outs, work, ANALYZED_TABLE, true, |raw| table_edit(raw, |y| mailbox::add_analyzed(y, recs, &need).map(|_| ())))?;
    edit_staged(rf, outs, work, watch::MAIN, false, |raw| {
        let mut a: Ainb = Ainb::parse(raw)?;
        watch::add_dispatch(&mut a)?;
        let bad: Vec<String> = crate::ainb::audit(&a);
        if !bad.is_empty() {
            return Err(Error::Msg(format!("watchers: the edited MainUpdate fails its audit: {}", bad.join("; "))));
        }
        a.write()
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bfevfl::{Flow, Kind, Val};
    use crate::byml::Node;

    #[test]
    fn one_record_touches_every_file_and_each_reads_back_whole() {
        let p = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return;
        }
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let mut outs: Vec<Out> = Vec::new();
        let r: Record = Record::new("00000000a11e", "Item_Arrow_Fire").unwrap();
        stage(&mut rf, &mut outs, P::new("nowhere-on-purpose"), "testseed", std::slice::from_ref(&r), &[checks::flag("HC Malon Egg"), checks::flag("Song from Impa")], &[checks::flag("Song from Impa")], crate::bombchu_bag::Bag::One, &[]).unwrap();
        let paths: Vec<&str> = outs.iter().map(|o| o.path.as_str()).collect();
        for want in [crate::chest_slot::LIST, markers::SEED.file, markers::GOAL.file, mailbox::GIVE_FILE, WINDOW_FILE, SETTING_TABLE, ANALYZED_TABLE, watch::MAIN] {
            assert!(paths.contains(&want), "{want} missing from {paths:?}");
        }
        let mut get = |path: &str| -> Vec<u8> {
            let o: &Out = outs.iter().find(|o| o.path == path).unwrap();
            if path.ends_with(".zs") { rf.zs.decompress(&o.z).unwrap() } else { o.z.clone() }
        };
        let list: Byml = Byml::parse(&get(crate::chest_slot::LIST)).unwrap();
        let l = crate::flags::FlagList::from_byml(&list).unwrap();
        for f in [r.recv(), r.got(), r.open(), mailbox::BUSY.to_string(), checks::flag("HC Malon Egg"), checks::flag("Song from Impa"), markers::seed_flag("testseed"), markers::goal_flag("testseed")] {
            assert!(l.by_hash(saved::hash(&f) as u64).is_some(), "{f}");
        }
        // A new game sets the flag of a check it gives on every way into it, like the seed flag.
        let b: Bf = Bf::parse(&get(markers::SEED.file)).unwrap();
        let f: &Flow = b.flows.iter().find(|f| f.name == markers::SEED.flow).unwrap();
        assert!(!f.entries.is_empty());
        for e in &f.entries {
            let mut set: Vec<String> = Vec::new();
            let mut at: u16 = e.main;
            while let Some(Kind::Action { next, params: Some(c), .. }) = f.events.get(at as usize).filter(|e| e.name.starts_with(markers::PREFIX)).map(|e| &e.kind) {
                if let Some(Val::Str(n)) = c.get("GameDataName") {
                    set.push(n.clone());
                }
                at = *next;
            }
            assert_eq!(set, [markers::seed_flag("testseed"), checks::flag("Song from Impa")], "{}", e.name);
        }
        let b: Bf = Bf::parse(&get(mailbox::GIVE_FILE)).unwrap();
        let f: &Flow = b.flows.iter().find(|f| f.name == mailbox::GIVE_FLOW).unwrap();
        let e = f.entries.iter().find(|e| e.name == r.event()).unwrap();
        // Open, Busy and Got come first, then the give.
        let mut at: u16 = e.main;
        for want in [r.open(), mailbox::BUSY.to_string(), r.got()] {
            let Kind::Action { next, params, .. } = &f.events[at as usize].kind else { panic!("{want} is not set before the give") };
            assert_eq!(params.as_ref().unwrap().get("GameDataName"), Some(&Val::Str(want)));
            at = *next;
        }
        let Kind::Sub { next, params, flow, entry } = &f.events[at as usize].kind else { panic!("the give does not follow") };
        assert_eq!((flow.as_str(), entry.as_str()), ("", mailbox::GIVE_ENTRY));
        assert_eq!(params.as_ref().unwrap().get("ActorName"), Some(&Val::Str("Item_Arrow_Fire".to_string())));
        let Kind::Action { params: got, .. } = &f.events[*next as usize].kind else { panic!("no Got action after the give") };
        assert_eq!(got.as_ref().unwrap().get("GameDataName"), Some(&Val::Str(r.got())));
        let s: Byml = Byml::parse(&get(SETTING_TABLE)).unwrap();
        let row: &Node = s.root.as_arr().unwrap().iter().find(|x| x.get("__RowId").and_then(|v| v.as_str()) == Some(mailbox::DISPATCH)).unwrap();
        assert_eq!(row.get("FlowchartFileName").and_then(|v| v.as_str()), Some(mailbox::FLOWCHART));
        let an: Byml = Byml::parse(&get(ANALYZED_TABLE)).unwrap();
        let row: &Node = an.root.as_arr().unwrap().iter().find(|x| x.get("__RowId").and_then(|v| v.as_str()) == Some(mailbox::DISPATCH)).unwrap();
        let subs: Vec<&str> = row.get("SubFlowList").unwrap().as_arr().unwrap().iter().filter_map(|x| x.as_str()).collect();
        assert!(subs.contains(&"Dm_SY_Get") || subs.contains(&"GetPouchContent"), "{subs:?}");
        let a: Ainb = Ainb::parse(&get(watch::MAIN)).unwrap();
        assert!(crate::ainb::audit(&a).is_empty());
    }
}
