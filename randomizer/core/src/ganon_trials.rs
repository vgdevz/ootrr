use std::path::Path as P;

use crate::bfevfl::{Bf, Kind, Val};
use crate::error::{Error, Res};
use crate::romfs::Romfs;
use crate::rng::Rng;
use crate::settings::{Settings, Value};
use crate::staging::Out;
use crate::start_defaults::Edit;

pub const SKIP: &str = "skip_ganon_trials";
pub const COUNT: &str = "trials";
pub const RANDOM: &str = "trials_random";
pub const RANDOM_NUM: u16 = 218;
pub const UNSETTLED: &str = "this seed file still says Random for Ganon's Trials. Generate the seed again before building.";
pub const NO_AP: &str = "archipelago: Random Ganon's Trials is not supported yet, pick Skip or a set number for an Archipelago world";
pub const NAMES: [&str; 6] = ["Forest", "Fire", "Water", "Shadow", "Spirit", "Light"];
pub const LOGIC: [&str; 7] = ["0", "1", "2", "3", "4", "5", "6"];

pub const REMOVED: &str = "InsideGanonCastle_Dungeon_BarrierRemove_";
pub const PLAYED: &str = "HavePlayedEvent.InsideGanonCastle_Dungeon_BarrierRemove_";
pub const LEFT: &str = "InsideGanonCastle_Dungeon_Barrier_Count";
pub const GUIDE: &str = "InsideGanonCastle_Dungeon_SeeBarrierGuide";
pub const ALL_CLEAR: [&str; 3] = [
    "InsideGanonCastle_IsAllBarrierClear",
    "HavePlayedEvent.InsideGanonCastle_Dungeon_BarrierRemove_All",
    "HavePlayedEvent.Dm_InsideGanonCastle_0090",
];

pub const FLOW_FILE: &str = "Event/EventFlow/Defeat_Ganon.bfevfl.zs";
pub const FLOW: &str = "Defeat_Ganon";
pub const LAST_CHECK: &str = "Event606";
pub const BELOW: u32 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trials {
    pub required: usize,
}

pub struct Settled {
    pub settings: Settings,
    pub picked: Option<usize>,
}

pub fn unsettled(s: &Settings) -> bool {
    s.flag(RANDOM).unwrap_or(false)
}

pub fn random_note(n: usize) -> String {
    format!("Ganon's Trials: Random picked {n} of 6.")
}

pub fn settle(s: &Settings, seed: &str) -> Res<Option<Settled>> {
    if !unsettled(s) {
        return Ok(None);
    }
    let mut out: Settings = s.clone();
    out.set(RANDOM, Value::Bool(false))?;
    if s.flag(SKIP)? {
        return Ok(Some(Settled { settings: out, picked: None }));
    }
    let n: usize = Rng::from_text(&format!("{seed}/ganon trials")).below(7) as usize;
    out.set(COUNT, Value::Int(n as i64))?;
    Ok(Some(Settled { settings: out, picked: Some(n) }))
}

impl Default for Trials {
    fn default() -> Self {
        Trials { required: 6 }
    }
}

pub fn read(s: &Settings, bad: &mut Vec<String>) -> Trials {
    let skip: bool = s.flag(SKIP).unwrap_or_else(|e| {
        bad.push(e.to_string());
        false
    });
    let n: i64 = if skip {
        0
    } else {
        s.int(COUNT).unwrap_or_else(|e| {
            bad.push(e.to_string());
            6
        })
    };
    Trials { required: n.clamp(0, 6) as usize }
}

impl Trials {
    pub fn some(&self) -> bool {
        self.required > 0 && self.required < 6
    }

    pub fn logic(&self) -> Vec<(&'static str, &'static str)> {
        if self.required == 6 {
            return Vec::new();
        }
        vec![(COUNT, LOGIC[self.required])]
    }

    pub fn edits(&self) -> Vec<Edit> {
        let mut out: Vec<Edit> = Vec::new();
        if self.required == 6 {
            return out;
        }
        out.push(Edit::Int(LEFT.to_string(), self.required as i32));
        if self.required > 0 {
            return out;
        }
        for t in NAMES {
            out.push(Edit::Bool(format!("{REMOVED}{t}"), true));
            out.push(Edit::Bool(format!("{PLAYED}{t}"), true));
        }
        out.push(Edit::Bool(GUIDE.to_string(), true));
        out.extend(ALL_CLEAR.iter().map(|f| Edit::Bool(f.to_string(), true)));
        out
    }

    pub fn note(&self) -> Option<String> {
        match self.required {
            6 => None,
            0 => Some("Ganon's Trials are skipped: the barrier in Ganon's Castle starts dispelled and the tower is open.".to_string()),
            1 => Some("Ganon's Trials: clearing any one of the six trials dispels the barrier.".to_string()),
            n => Some(format!("Ganon's Trials: clearing any {n} of the six trials dispels the barrier.")),
        }
    }

    pub fn stage(&self, rf: &mut Romfs, more: &mut Vec<Out>, work: &P) -> Res<()> {
        if !self.some() {
            return Ok(());
        }
        more.push(crate::staging::with_staged(work, |have| crate::qol::edit_zs(rf, have, FLOW_FILE, flow_bytes))?);
        Ok(())
    }
}

pub fn patch_flow(b: &mut Bf) -> Res<()> {
    let f = b.flows.iter_mut().find(|f| f.name == FLOW).ok_or(Error::Format("ganon trials: Defeat_Ganon has no Defeat_Ganon flow"))?;
    let e = f.events.iter_mut().find(|e| e.name == LAST_CHECK).ok_or(Error::Format("ganon trials: Defeat_Ganon has no barrier count check"))?;
    match &mut e.kind {
        Kind::Switch { cases, params: Some(p), .. }
            if p.items.iter().any(|(k, v)| k == "GameDataName" && *v == Val::Str(LEFT.to_string()))
                && cases.len() == 2
                && cases.iter().any(|c| c.val == BELOW) =>
        {
            cases.retain(|c| c.val != BELOW);
            Ok(())
        }
        _ => Err(Error::Format("ganon trials: Event606 is not the barrier count check, the game files differ")),
    }
}

pub fn flow_bytes(raw: &[u8]) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    patch_flow(&mut b)?;
    let out: Vec<u8> = b.write_checked()?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Value;

    fn with(skip: bool, n: i64) -> Trials {
        let mut s: Settings = Settings::default();
        s.set(SKIP, Value::Bool(skip)).unwrap();
        s.set(COUNT, Value::Int(n)).unwrap();
        let mut bad: Vec<String> = Vec::new();
        let t: Trials = read(&s, &mut bad);
        assert!(bad.is_empty(), "{bad:?}");
        t
    }

    #[test]
    fn the_default_needs_all_six_and_changes_nothing() {
        let mut bad: Vec<String> = Vec::new();
        let t: Trials = read(&Settings::default(), &mut bad);
        assert!(bad.is_empty());
        assert_eq!(t, Trials::default());
        assert!(!t.some() && t.logic().is_empty() && t.edits().is_empty() && t.note().is_none());
    }

    #[test]
    fn skip_clears_every_trial_whatever_the_count() {
        let t: Trials = with(true, 4);
        assert_eq!(t.required, 0);
        assert_eq!(t.logic(), vec![(COUNT, "0")]);
        let e: Vec<Edit> = t.edits();
        assert!(e.contains(&Edit::Int(LEFT.to_string(), 0)));
        assert!(e.contains(&Edit::Bool(ALL_CLEAR[0].to_string(), true)));
        assert_eq!(e.len(), 1 + 12 + 1 + 3);
        assert_eq!(with(false, 0), t);
        assert!(!t.some());
    }

    #[test]
    fn a_set_number_only_lowers_the_barrier_count() {
        let t: Trials = with(false, 2);
        assert!(t.some());
        assert_eq!(t.logic(), vec![(COUNT, "2")]);
        assert_eq!(t.edits(), vec![Edit::Int(LEFT.to_string(), 2)]);
        assert!(t.note().unwrap().contains("any 2"));
    }

    fn tower(t: &Trials, gone: &[&str]) -> bool {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let w: crate::world::World = crate::slice::logic::world_with(&d, &t.logic()).unwrap();
        let mut p: crate::world::Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
        let junk: crate::logic_items::ItemId = w.item("Rupees (5)").unwrap();
        for l in w.real.clone() {
            if gone.contains(&w.locs[l].name.as_str()) || p.get(l).is_some_and(|i| gone.contains(&w.items.names[i].as_str())) {
                p.put(l, junk);
            }
        }
        crate::search::explore(&w, &p, &[]).region_reached(w.region("Ganons Castle Tower").unwrap(), None)
    }

    #[test]
    fn the_tower_needs_any_n_trials() {
        assert!(tower(&Trials::default(), &[]));
        assert!(!tower(&Trials::default(), &["Light Arrows"]));
        assert!(tower(&with(true, 6), &["Light Arrows"]));
        let no_gold: &[&str] = &["Ganons Castle Shadow Trial Golden Gauntlets Chest"];
        assert!(!tower(&Trials::default(), no_gold));
        assert!(!tower(&with(false, 5), no_gold));
        assert!(tower(&with(false, 4), no_gold));
        assert!(!tower(&with(false, 1), &["Light Arrows"]));
    }

    #[test]
    fn the_flow_patch_drops_only_the_below_zero_case() {
        let root: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", root.display());
            return;
        }
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read_zs(FLOW_FILE).unwrap();
        let out: Vec<u8> = flow_bytes(&raw).unwrap();
        let b: Bf = Bf::parse(&out).unwrap();
        let f = b.flows.iter().find(|f| f.name == FLOW).unwrap();
        let e = f.events.iter().find(|e| e.name == LAST_CHECK).unwrap();
        let Kind::Switch { cases, .. } = &e.kind else { panic!("not a switch") };
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0].val, 1);
        assert!(flow_bytes(&out).is_err());
    }

    #[test]
    fn the_random_trials_setting_is_an_off_goal_toggle_numbered_218() {
        let sch: &crate::settings::Schema = crate::settings::schema();
        assert_eq!(RANDOM, "trials_random");
        assert_eq!(RANDOM_NUM, 218);
        let s: &crate::settings::Setting = sch.get(RANDOM).unwrap();
        assert_eq!(s.num, 218);
        assert_eq!(s.kind, crate::settings::Kind::Toggle);
        assert_eq!(s.default, Value::Bool(false));
        assert_eq!(s.group, "goal");
        assert_eq!(sch.by_num(218).unwrap().id, RANDOM);
        assert!(!s.tip.contains("ntested"), "{}", s.tip);
        assert_eq!(sch.problems(), Vec::<String>::new());
    }

    #[test]
    fn the_default_settings_string_is_unchanged_and_random_off_encodes_the_same() {
        let d: Settings = Settings::default();
        assert!(!d.flag(RANDOM).unwrap());
        let t: String = d.encode().unwrap();
        assert_eq!(t, crate::open_world::tests::NIGHTLY_DEFAULT);
        let mut s: Settings = Settings::default();
        s.set(RANDOM, Value::Bool(false)).unwrap();
        let s: Settings = s.finish().unwrap();
        assert_eq!(s.encode().unwrap(), t);
    }

    #[test]
    fn random_with_a_set_number_round_trips_through_the_settings_string() {
        let mut s: Settings = Settings::default();
        s.set(SKIP, Value::Bool(false)).unwrap();
        s.set(RANDOM, Value::Bool(true)).unwrap();
        let s: Settings = s.finish().unwrap();
        assert!(s.flag(RANDOM).unwrap());
        let t: String = s.encode().unwrap();
        let l: crate::settings::Loaded = Settings::decode(&t).unwrap();
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        assert_eq!(l.settings, s);
        assert!(l.settings.flag(RANDOM).unwrap());
        assert!(!l.settings.flag(SKIP).unwrap());
        assert_eq!(l.settings.encode().unwrap(), t);
    }

    #[test]
    fn skip_turns_random_off_when_normalized() {
        let mut s: Settings = Settings::default();
        s.set(SKIP, Value::Bool(true)).unwrap();
        s.set(RANDOM, Value::Bool(true)).unwrap();
        let mut n: Settings = s.clone();
        n.normalize();
        assert!(n.flag(SKIP).unwrap());
        assert!(!n.flag(RANDOM).unwrap());
        assert!(!n.is_enabled(RANDOM));
        let f: Settings = s.finish().unwrap();
        assert!(!f.flag(RANDOM).unwrap());
    }

    #[test]
    fn the_random_toggle_depends_only_on_skip_off_and_the_count_only_on_skip_off() {
        let sch: &crate::settings::Schema = crate::settings::schema();
        assert_eq!(sch.problems(), Vec::<String>::new());
        let skip_off: Vec<(&str, crate::settings::Cond)> = vec![(SKIP, crate::settings::Cond::Is(Value::Bool(false)))];
        let r: Vec<(&str, crate::settings::Cond)> = sch.get(RANDOM).unwrap().deps.iter().map(|d| (d.on.as_str(), d.cond.clone())).collect();
        assert_eq!(r, skip_off);
        let c: Vec<(&str, crate::settings::Cond)> = sch.get(COUNT).unwrap().deps.iter().map(|d| (d.on.as_str(), d.cond.clone())).collect();
        assert_eq!(c, skip_off);
    }

    #[test]
    fn random_keeps_the_set_count_when_normalized_and_read_gives_it() {
        let mut s: Settings = Settings::default();
        s.set(SKIP, Value::Bool(false)).unwrap();
        s.set(COUNT, Value::Int(3)).unwrap();
        s.set(RANDOM, Value::Bool(true)).unwrap();
        let s: Settings = s.finish().unwrap();
        assert!(s.flag(RANDOM).unwrap());
        assert_eq!(s.int(COUNT).unwrap(), 3);
        let mut bad: Vec<String> = Vec::new();
        let t: Trials = read(&s, &mut bad);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(t.required, 3);
    }

    #[test]
    fn an_old_string_with_three_trials_decodes_to_three_trials_and_no_random() {
        let t: &str = "OOTRR1-D4AQMJQBAETQCAJTAEAU4AICNEAQBBYBAEAOSAA";
        let l: crate::settings::Loaded = Settings::decode(t).unwrap();
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        let s: Settings = l.settings;
        assert!(!s.flag(SKIP).unwrap());
        assert_eq!(s.int(COUNT).unwrap(), 3);
        assert!(!s.flag(RANDOM).unwrap());
        assert!(s.is_enabled(COUNT));
        assert_eq!(s.encode().unwrap(), t);
    }

    fn random_on() -> Settings {
        let mut s: Settings = Settings::default();
        s.set(SKIP, Value::Bool(false)).unwrap();
        s.set(COUNT, Value::Int(3)).unwrap();
        s.set(RANDOM, Value::Bool(true)).unwrap();
        s.set("shuffle_chests", Value::s("all")).unwrap();
        s.finish().unwrap()
    }

    fn draw(seed: &str) -> usize {
        crate::rng::Rng::from_text(&format!("{seed}/ganon trials")).below(7) as usize
    }

    #[test]
    fn random_off_settles_to_nothing_for_any_seed_text() {
        let d: Settings = Settings::default();
        assert!(!unsettled(&d));
        for t in ["", "a", "trials 3", "trials 6", "race:0123"] {
            assert!(settle(&d, t).unwrap().is_none(), "{t}");
        }
        let mut s: Settings = Settings::default();
        s.set(COUNT, Value::Int(2)).unwrap();
        let s: Settings = s.finish().unwrap();
        assert!(!unsettled(&s));
        assert!(settle(&s, "x").unwrap().is_none());
    }

    #[test]
    fn random_on_is_unsettled_and_settles_to_the_drawn_count_changing_only_the_trials_settings() {
        let s: Settings = random_on();
        assert!(unsettled(&s));
        for (t, n) in [("trials 6", 6usize), ("trials 3", 1usize)] {
            assert_eq!(draw(t), n, "{t}");
            let r: Settled = settle(&s, t).unwrap().unwrap();
            assert_eq!(r.picked, Some(n), "{t}");
            assert!(!r.settings.flag(RANDOM).unwrap(), "{t}");
            assert!(!r.settings.flag(SKIP).unwrap(), "{t}");
            assert_eq!(r.settings.int(COUNT).unwrap(), n as i64, "{t}");
            assert!(!unsettled(&r.settings), "{t}");
            let mut want: Settings = s.clone();
            want.set(RANDOM, Value::Bool(false)).unwrap();
            want.set(COUNT, Value::Int(n as i64)).unwrap();
            assert_eq!(r.settings, want, "{t}");
            assert_eq!(r.settings.text("shuffle_chests").unwrap(), "all", "{t}");
        }
    }

    #[test]
    fn skip_wins_over_an_unnormalized_random_and_picks_nothing() {
        let mut s: Settings = Settings::default();
        s.set(SKIP, Value::Bool(true)).unwrap();
        s.set(RANDOM, Value::Bool(true)).unwrap();
        assert!(unsettled(&s));
        let r: Settled = settle(&s, "trials 3").unwrap().unwrap();
        assert_eq!(r.picked, None);
        assert!(!r.settings.flag(RANDOM).unwrap());
        assert!(r.settings.flag(SKIP).unwrap());
        let mut want: Settings = s.clone();
        want.set(RANDOM, Value::Bool(false)).unwrap();
        assert_eq!(r.settings, want);
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(read(&r.settings, &mut bad).required, 0);
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn the_random_note_names_the_picked_count_of_six() {
        for n in 0..=6usize {
            assert_eq!(random_note(n), format!("Ganon's Trials: Random picked {n} of 6."));
        }
        assert_eq!(random_note(6), "Ganon's Trials: Random picked 6 of 6.");
        assert_eq!(random_note(0), "Ganon's Trials: Random picked 0 of 6.");
    }

    #[test]
    fn the_same_seed_text_settles_the_same_and_seed_texts_0_to_199_cover_0_to_6() {
        let s: Settings = random_on();
        let a: Settled = settle(&s, "same").unwrap().unwrap();
        let b: Settled = settle(&s, "same").unwrap().unwrap();
        assert_eq!(a.picked, b.picked);
        assert_eq!(a.settings, b.settings);
        let mut seen: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
        for i in 0..200 {
            let t: String = i.to_string();
            let r: Settled = settle(&s, &t).unwrap().unwrap();
            let n: usize = r.picked.unwrap();
            assert_eq!(n, draw(&t), "{t}");
            assert_eq!(r.settings.int(COUNT).unwrap(), n as i64, "{t}");
            seen.insert(n);
        }
        assert_eq!(seen.into_iter().collect::<Vec<usize>>(), (0..=6).collect::<Vec<usize>>());
    }

    #[test]
    fn an_unsettled_random_reads_the_held_count_with_no_error() {
        let mut s: Settings = Settings::default();
        s.set(RANDOM, Value::Bool(true)).unwrap();
        let s: Settings = s.finish().unwrap();
        assert!(unsettled(&s));
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(read(&s, &mut bad), Trials { required: 6 });
        assert!(bad.is_empty(), "{bad:?}");
        assert!(crate::slice::support::plan(&s).is_ok());
    }
}
