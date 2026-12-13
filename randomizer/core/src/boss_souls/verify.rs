use std::collections::BTreeSet as BS;
use std::path::Path as P;

use crate::bfevfl::{Bf, Cont, Flow, Kind as Ev, Val};
use crate::boss_souls::chest::placed;
use crate::boss_souls::of_tag;
use crate::error::{Error as E, Res};
use crate::romfs::Romfs;
use crate::settings::seed::SeedFile;

pub const FLOWS: &str = "Event/EventFlow";

fn name_of(c: &Option<Cont>) -> Option<&str> {
    c.as_ref()?.items.iter().find(|(k, _)| k == "GameDataName").and_then(|(_, v)| match v {
        Val::Str(s) => Some(s.as_str()),
        _ => None,
    })
}

pub fn sets(f: &Flow) -> BS<String> {
    f.events
        .iter()
        .filter_map(|e| match &e.kind {
            Ev::Action { actor, act, params, .. } => {
                let a: &crate::bfevfl::Actor = f.actors.get(usize::from(*actor))?;
                (a.actions.get(usize::from(*act))? == crate::dungeon_credit::SET).then(|| name_of(params)).flatten()
            }
            _ => None,
        })
        .filter(|n| n.starts_with("Ootrr_BossSoul_") || n.starts_with(crate::enemy_souls::souls::FLAG_PREFIX))
        .map(|n| n.to_string())
        .collect()
}

pub fn written(game: &P, built: &P) -> Res<BS<String>> {
    let mut rf: Romfs = Romfs::open(game)?;
    let mut out: BS<String> = BS::new();
    let dir: std::path::PathBuf = built.join(FLOWS);
    if !dir.is_dir() {
        return Ok(out);
    }
    for e in std::fs::read_dir(&dir)? {
        let p: std::path::PathBuf = e?.path();
        if !p.to_string_lossy().ends_with(".bfevfl.zs") {
            continue;
        }
        let raw: Vec<u8> = rf.zs.decompress(&std::fs::read(&p)?)?;
        for f in Bf::parse(&raw)?.flows {
            out.extend(sets(&f));
        }
    }
    Ok(out)
}

pub fn missing(seed: &SeedFile, have: &BS<String>) -> Vec<String> {
    placed(seed).iter().filter_map(|t| of_tag(t)).filter(|b| !have.contains(b.flag)).map(|b| b.item.to_string()).collect()
}

pub fn check(seed: &SeedFile, game: &P, root: &P) -> Res<()> {
    if placed(seed).is_empty() {
        return Ok(());
    }
    let have: BS<String> = written(game, &root.join("romfs"))?;
    let gone: Vec<String> = missing(seed, &have);
    if gone.is_empty() {
        return Ok(());
    }
    let at: Vec<String> = gone.iter().map(|i| format!("{i} at {}", seed.placements.iter().find(|(_, x)| *x == i).map(|(l, _)| l.as_str()).unwrap_or("?"))).collect();
    Err(E::Msg(format!("boss souls: {} of the {} placed souls are credited by no flow of the mod, the build would make the seed unwinnable: {}", gone.len(), placed(seed).len(), at.join(", "))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bfevfl::flow::NONE;
    use crate::bfevfl::{Actor, Entry, Event};

    #[test]
    fn a_soul_with_no_setting_event_is_named() {
        let a: Actor = Actor { name: "GameDataActor".to_string(), sub: String::new(), arg: String::new(), actions: vec![crate::dungeon_credit::SET.to_string()], queries: Vec::new(), params: None, ep: 0xFFFF, cut: 1 };
        let set = |n: &str| Event { name: n.to_string(), kind: Ev::Action { next: NONE, actor: 0, act: 0, params: Some(crate::dungeon_credit::set_bool(n.to_string())) } };
        let f: Flow = Flow { name: "X".to_string(), actors: vec![a], events: vec![set("Ootrr_BossSoul_Gohma"), set("Other")], entries: vec![Entry { name: "E".to_string(), subs: Vec::new(), vars: Vec::new(), main: 0, pad: 0 }] };
        let have: BS<String> = sets(&f);
        assert_eq!(have, BS::from(["Ootrr_BossSoul_Gohma".to_string()]));
        let mut seed: SeedFile = SeedFile { seed: String::new(), settings_string: String::new(), game: String::new(), generator: String::new(), placements: Default::default(), shops: Default::default(), entrances: Default::default(), spawns: Default::default(), copies: Default::default(), named: Default::default(), tiers: Default::default(), drops: Default::default(), kits: Default::default(), cold: Default::default(), giver_test: None, enemies: Vec::new() };
        seed.placements.insert("A".to_string(), "Queen Gohma Soul".to_string());
        seed.placements.insert("B".to_string(), "Morpha Soul".to_string());
        assert_eq!(missing(&seed, &have), vec!["Morpha Soul".to_string()]);
        seed.placements.remove("B");
        assert!(missing(&seed, &have).is_empty());
    }
}
