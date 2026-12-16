//! Rainbow Bridge: "Dungeon rewards". The bridge to Ganon's Castle appears once the player holds
//! `bridge_rewards` Stones and Medallions together.
//!
//! The bridge's logic module in the castle field creates its trigger areas while
//! Defeat_Ganon_IsAfter_Ready_Exp holds (the Light Arrows scene set the Defeat_Ganon quest to
//! Step01). Walking in plays GanonCastle_Adult_Field_Rainbow, which builds the bridge and sets the
//! quest to Step02, and the bridge stays once that event has played. That formula is read by event
//! flows too, so the module's read is pointed at Defeat_Ganon_IsAfter_Step03_Exp, which nothing in
//! the game reads, and that formula is rewritten to the reward count (crate::medal_gate builds
//! "at least n of 9") and the event not played yet.
//!
//! The bridge can now come before the Light Arrows scene, whose Defeat_Ganon Step01 write would then
//! move the quest back from Step02. That write is skipped when the quest is already past Ready.

use crate::ainb::Ainb;
use crate::bfevfl::{Bf, Case, Cont, Event, Flow, Kind, Val};
use crate::error::{Error, Res};
use crate::medal_gate::Goal;
use crate::romfs::Romfs;
use crate::settings::Settings;
use crate::staging::Out;
use crate::start_defaults::Edit;

pub const SETTING: &str = "bridge";
pub const REWARDS: &str = "bridge_rewards";
pub const MEDALLIONS: &str = "bridge_medallions";
pub const VALUE: &str = "dungeons";
pub const MEDALLIONS_VALUE: &str = "medallions";
pub const OPEN: &str = "open";
pub const MODULE: &str = "Logic/GanonCastle_Level_Field_00_Prefab_14ba.logic.module.ainb";
pub const READY_EXP: &str = "Defeat_Ganon_IsAfter_Ready_Exp";
pub const BRIDGE_EXP: &str = "Defeat_Ganon_IsAfter_Step03_Exp";
pub const PLAYED: &str = "HavePlayedEvent.GanonCastle_Adult_Field_Rainbow";
pub const NOTE: &str = "The Rainbow Bridge to Ganon's Castle appears once you hold the set number of Stones and Medallions together, with or without the Light Arrows Cutscene. The bridge's logic module reads a rewritten computed flag (Defeat_Ganon_IsAfter_Step03_Exp) in place of the quest step, and the Light Arrows scene no longer moves the Defeat_Ganon quest back once the bridge is built. Experimental and untested in the game.";
pub const OPEN_NOTE: &str = "The Rainbow Bridge to Ganon's Castle needs nothing. It appears when you walk up to it as an adult. Experimental and untested in the game.";
const READ_EXP: &str = "HoldGameDataGetBoolExpSimple";
const EXP_IN: &str = "GameDataNameBoolExp";
const STR: usize = 3;
const LACS_FLOW: &str = "AllSage";
/// AllSage's last write after the Light Arrows scene: Defeat_Ganon to Step01.
const STEP01: (&str, &str) = ("Event11", "ChallengeSystemActor.EventExecuteProgressChallengeStep");

pub fn read(s: &Settings, bad: &mut Vec<String>) -> Option<Goal> {
    let (key, top, make): (&str, i64, fn(u8) -> Goal) = match s.text(SETTING) {
        Ok("vanilla") => return None,
        Ok(OPEN) => return Some(Goal::Rewards(0)),
        Ok(VALUE) => (REWARDS, 9, Goal::Rewards),
        Ok(MEDALLIONS_VALUE) => (MEDALLIONS, 6, Goal::Medallions),
        Ok(crate::triforce::BRIDGE_VALUE) => (crate::triforce::BRIDGE_COUNT, crate::triforce::MAX_SETTING, Goal::TriforceBridge),
        Ok(v) => {
            bad.push(format!("{SETTING} is {v}, which this build cannot apply yet (only vanilla, open, medallions, dungeons and triforce work)"));
            return None;
        }
        Err(e) => {
            bad.push(e.to_string());
            return None;
        }
    };
    match s.int(key) {
        Ok(n) if (0..=top).contains(&n) => Some(make(n as u8)),
        Ok(n) => {
            bad.push(format!("{key} is {n}, which is not between 0 and {top}"));
            None
        }
        Err(e) => {
            bad.push(e.to_string());
            None
        }
    }
}

pub fn note(s: &Settings) -> &'static str {
    match s.text(SETTING) {
        Ok(OPEN) => OPEN_NOTE,
        _ => NOTE,
    }
}

pub fn logic(g: Goal) -> [(&'static str, &'static str); 2] {
    let key: &str = match g {
        Goal::Rewards(_) => REWARDS,
        Goal::Medallions(_) => MEDALLIONS,
        Goal::TriforceBridge(_) | Goal::TriforceLacs(_) => crate::triforce::BRIDGE_COUNT,
    };
    [(SETTING, g.kind()), (key, g.count())]
}

pub fn terms(g: Goal) -> Vec<(i32, String)> {
    g.terms(PLAYED)
}

pub fn exp(g: Goal) -> Edit {
    Edit::Exp(BRIDGE_EXP.to_string(), terms(g))
}

/// The bridge module reads BRIDGE_EXP where it read the quest step formula.
pub fn patch_module(a: &mut Ainb) -> Res<()> {
    let hits: Vec<usize> = a.find_els(READ_EXP).into_iter().filter(|&i| a.in_str(i, EXP_IN) == Some(READY_EXP)).collect();
    let [i] = hits.as_slice() else {
        return Err(Error::Msg(format!("rainbow bridge: expected one read of {READY_EXP} in the bridge module, found {}", hits.len())));
    };
    let g: usize = a.find_in(*i, STR, EXP_IN).ok_or(Error::Format("rainbow bridge: the read has no flag input"))?;
    let o: u32 = a.pool.add(BRIDGE_EXP);
    a.set_in_val(STR, g, &o.to_le_bytes())
}

pub fn stage(rf: &mut Romfs, more: &mut Vec<Out>) -> Res<()> {
    more.push(crate::medal_gate::module(rf, MODULE, patch_module)?);
    Ok(())
}

/// After the Light Arrows scene, the Defeat_Ganon Step01 write runs only while the quest is not
/// past Ready (the bridge not built yet).
pub fn patch_lacs_step(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == LACS_FLOW).ok_or(Error::Format("rainbow bridge: AllSage has no AllSage flow"))?;
    let i: usize = f.events.iter().position(|e| e.name == STEP01.0).ok_or(Error::Format("rainbow bridge: AllSage has no Defeat_Ganon Step01 write"))?;
    let ok: bool = matches!(&f.events[i].kind, Kind::Action { actor, act, params, .. }
        if f.actors.get(*actor as usize).is_some_and(|a| format!("{}.{}", a.name, a.actions.get(*act as usize).cloned().unwrap_or_default()) == STEP01.1)
            && params.as_ref().is_some_and(|p| p.items.iter().any(|(k, v)| k == "ChallengeName" && *v == Val::Str("Defeat_Ganon".to_string()))));
    if !ok {
        return Err(Error::Format("rainbow bridge: AllSage's Event11 is not the Defeat_Ganon step write, the game files differ"));
    }
    let preds: Vec<usize> = (0..f.events.len())
        .filter(|&j| matches!(&f.events[j].kind, Kind::Action { next, .. } | Kind::Sub { next, .. } | Kind::Join { next } if *next as usize == i))
        .collect();
    if preds.is_empty() {
        return Err(Error::Format("rainbow bridge: nothing leads to the Defeat_Ganon step write"));
    }
    let (a, _): (u16, u16) = crate::dungeon_credit::action_slot(f, "GameDataActor", "EventTriggerSetGameDataBool")?;
    let q: u16 = {
        let actor = &mut f.actors[a as usize];
        let j: usize = match actor.queries.iter().position(|x| x == "EventQueryIsGameDataBoolExp") {
            Some(j) => j,
            None => {
                actor.queries.push("EventQueryIsGameDataBoolExp".to_string());
                actor.queries.len() - 1
            }
        };
        crate::bfevfl::idx16(j)?
    };
    let at: u16 = crate::bfevfl::idx16(f.events.len())?;
    f.events.push(Event {
        name: "OOTRRBridgeStep".to_string(),
        kind: Kind::Switch {
            actor: a,
            query: q,
            cases: vec![Case { val: 1, ev: crate::bfevfl::idx16(i)? }],
            params: Some(Cont { items: vec![("GameDataName".to_string(), Val::Str(READY_EXP.to_string()))] }),
        },
    });
    for j in preds {
        if let Kind::Action { next, .. } | Kind::Sub { next, .. } | Kind::Join { next } = &mut f.events[j].kind {
            *next = at;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::medal_gate::REWARD_ITEMS;
    use crate::settings::Value;
    use crate::slice::data::Data;
    use crate::slice::support::{plan, Plan};
    use crate::world::{Placement, World};
    use crate::rules::Age;
    use std::path::PathBuf as PB;

    fn with(pairs: &[(&str, Value)]) -> Settings {
        let mut s: Settings = Settings::default();
        for (k, v) in pairs {
            s.set(k, v.clone()).unwrap();
        }
        s
    }

    fn open() -> Settings {
        with(&[(SETTING, Value::s(OPEN))])
    }

    fn zero() -> Settings {
        with(&[(SETTING, Value::s(VALUE)), (REWARDS, Value::Int(0))])
    }

    #[test]
    fn always_open_reads_as_zero_dungeon_rewards_whatever_the_reward_count() {
        assert_eq!(OPEN, "open");
        for n in 0..=9 {
            let s: Settings = with(&[(SETTING, Value::s(OPEN)), (REWARDS, Value::Int(n))]);
            let mut bad: Vec<String> = Vec::new();
            assert_eq!(read(&s, &mut bad), Some(Goal::Rewards(0)), "{n}");
            assert!(bad.is_empty(), "{n}: {bad:?}");
        }
    }

    #[test]
    fn the_vanilla_bridge_still_reads_as_no_goal() {
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(read(&Settings::default(), &mut bad), None);
        assert!(bad.is_empty(), "{bad:?}");
        let p: Plan = plan(&Settings::default()).unwrap();
        assert_eq!(p.rainbow, None);
        assert!(!p.notes.iter().any(|n| n == NOTE || n == OPEN_NOTE));
    }

    #[test]
    fn the_greyed_bridge_values_are_refused_and_the_refusal_names_open_as_working() {
        for v in ["stones", "tokens", "hearts", "random"] {
            let mut bad: Vec<String> = Vec::new();
            assert_eq!(read(&with(&[(SETTING, Value::s(v))]), &mut bad), None, "{v}");
            assert_eq!(bad.len(), 1, "{v}: {bad:?}");
            assert!(bad[0].contains(&format!("{SETTING} is {v}")), "{v}: {}", bad[0]);
            assert!(bad[0].contains("cannot apply yet"), "{v}: {}", bad[0]);
            assert!(bad[0].contains(OPEN), "{v}: {}", bad[0]);
        }
    }

    #[test]
    fn always_open_terms_are_only_the_scene_not_played() {
        let mut bad: Vec<String> = Vec::new();
        let g: Goal = read(&open(), &mut bad).unwrap();
        let t: Vec<(i32, String)> = terms(g);
        assert_eq!(t, terms(Goal::Rewards(0)));
        assert_eq!(t.len(), 2);
        assert_eq!(t[0], (0, PLAYED.to_string()));
        assert!(t[1].1.is_empty() && t[1].0 != 0);
        assert!(!t.iter().any(|(_, f)| REWARD_ITEMS.contains(&f.as_str())));
    }

    #[test]
    fn the_note_follows_the_setting_value_not_the_count() {
        assert_ne!(OPEN_NOTE, NOTE);
        assert_eq!(note(&open()), OPEN_NOTE);
        assert_eq!(note(&zero()), NOTE);
        assert_eq!(note(&with(&[(SETTING, Value::s(VALUE)), (REWARDS, Value::Int(3))])), NOTE);
        assert_eq!(note(&with(&[(SETTING, Value::s(MEDALLIONS_VALUE)), (MEDALLIONS, Value::Int(0))])), NOTE);
    }

    fn ledge(s: &Settings) -> bool {
        let d: Data = Data::load().unwrap();
        let w: World = crate::slice::logic::world_with(&d, &plan(s).unwrap().logic()).unwrap();
        let mut p: Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
        let junk: crate::logic_items::ItemId = w.item("Rupees (5)").unwrap();
        let names: [&str; 7] = ["Forest Medallion", "Fire Medallion", "Water Medallion", "Shadow Medallion", "Spirit Medallion", "Light Medallion", "Light Arrows"];
        let mut n: usize = 0;
        for l in w.real.clone() {
            if p.get(l).is_some_and(|i| names.contains(&w.items.names[i].as_str())) {
                p.put(l, junk);
                n += 1;
            }
        }
        assert!(n >= names.len(), "{n} replaced");
        crate::search::explore(&w, &p, &[]).region_reached(w.region("Ganons Castle Ledge").unwrap(), Some(Age::Adult))
    }

    #[test]
    fn with_the_bridge_always_open_an_adult_reaches_the_castle_ledge_with_no_medallion_or_light_arrows() {
        assert!(ledge(&open()));
        assert!(!ledge(&Settings::default()));
    }

    fn real() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    const FILES: [&str; 3] = [MODULE, crate::chest_slot::LIST, crate::story_skip::ARROWS_FILE];

    fn built(root: &PB, s: &Settings, dir: &str) -> Vec<Option<Vec<u8>>> {
        let d: Data = Data::load().unwrap();
        let g: crate::slice::generate::Generated = crate::slice::generate::generate_data(&d, s, "open bridge build", &crate::slice::generate::GenOpts::default()).unwrap();
        let load: PB = std::env::temp_dir().join(dir);
        let _ = std::fs::remove_dir_all(&load);
        let r: Res<crate::slice::edit::Built> = crate::slice::edit::build_for(&g.seed_file, root, &load, "m", crate::modpack::Host::Eden);
        let b: crate::slice::edit::Built = r.unwrap();
        let rom: PB = b.root.join("romfs");
        let out: Vec<Option<Vec<u8>>> = FILES.iter().map(|f| std::fs::read(f.split('/').fold(rom.clone(), |a, x| a.join(x))).ok()).collect();
        let _ = std::fs::remove_dir_all(&load);
        out
    }

    #[test]
    fn always_open_builds_the_same_bridge_module_formula_and_allsage_flow_as_zero_dungeon_rewards() {
        let Some(root) = real() else {
            return;
        };
        let o: Vec<Option<Vec<u8>>> = built(&root, &open(), "ootrr-rb-o");
        let z: Vec<Option<Vec<u8>>> = built(&root, &zero(), "ootrr-rb-z");
        let v: Vec<Option<Vec<u8>>> = built(&root, &Settings::default(), "ootrr-rb-v");
        for (i, f) in FILES.iter().enumerate() {
            assert!(o[i].is_some(), "{f} not written with the bridge open");
            assert!(o[i] == z[i], "{f} differs between open and zero dungeon rewards");
        }
        assert!(v[0] == o[0], "the bridge module differs between the vanilla and the open bridge");
        assert!(v[1].is_some() && v[1] != o[1], "the flag list of the vanilla bridge is the open bridge's");
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut same = |z: &Option<Vec<u8>>, e: Edit| -> bool {
            let mut y: crate::byml::Byml = crate::byml::Byml::parse(&rf.zs.decompress(z.as_ref().unwrap()).unwrap()).unwrap();
            !crate::start_defaults::apply_one(&mut y, &e).unwrap()
        };
        assert!(same(&v[1], crate::boss_kills::bridge()), "the vanilla bridge formula is not the two boss kills");
        assert!(!same(&o[1], crate::boss_kills::bridge()));
        assert!(same(&o[1], exp(Goal::Rewards(0))), "the open bridge formula is not zero rewards");
        assert!(!same(&v[1], exp(Goal::Rewards(0))));
        let a: Ainb = Ainb::parse(o[0].as_ref().unwrap()).unwrap();
        let reads: Vec<usize> = a.find_els(READ_EXP);
        assert_eq!(reads.iter().filter(|&&i| a.in_str(i, EXP_IN) == Some(BRIDGE_EXP)).count(), 1);
        assert_eq!(reads.iter().filter(|&&i| a.in_str(i, EXP_IN) == Some(READY_EXP)).count(), 0);
    }
}
