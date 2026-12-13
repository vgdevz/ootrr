pub mod ainb_edit;
pub mod cucco_reset;
pub mod darunia;
pub mod fortress;
pub mod gerudo;
pub mod guard;
pub mod kak_gate;
pub mod kokiri;
pub mod kokiri_gifts;
pub mod quest_order;
pub mod ruto_bottle;
pub mod rolling_goron;
pub mod skips;
pub mod trade;
pub mod trade_shuffle;
pub mod valley;
pub mod zelda;
pub mod zora_tunic;

use std::fs;
use std::path::PathBuf as PB;

use crate::bfevfl::Bf;
use crate::error::{Error, Res};
use crate::qol::{edit_plain, edit_zs, Have};
use crate::romfs::Romfs;
use crate::settings::Settings;
use crate::staging::Out;
use guard::Run;

pub const ZORA: &str = "zora_fountain";
pub const WATERFALL: &str = "sleeping_waterfall";
pub const JABU: &str = "jabu_open";
pub const DOOR: &str = "open_door_of_time";
pub const TIME: &str = "time_always_passes";
pub const BEDS: &str = "early_beds";
pub const EPONA: &str = "skip_epona_race";
pub const MASKS: &str = "skip_mask_quest";
pub const BEANS: &str = "plant_beans";
pub const BRIDGE: &str = "gerudo_bridge_open";
pub const FORTRESS: &str = "gerudo_fortress";
pub const FOREST: &str = "open_forest";

pub const FOUNTAIN: &str = "Logic/ZoraFountain_Child_Prefab_41c4.logic.module.ainb";
pub const WATER_FILE: &str = "Event/EventFlow/Get_StoneOfWater.bfevfl.zs";
pub const WATER_FLOW: &str = "Get_StoneOfWater";
pub const ARRIVE_FILE: &str = "Event/EventFlow/Dm_SY_BancChangeArrive.bfevfl.zs";
pub const ARRIVE_FLOW: &str = "Dm_SY_BancChangeArrive";
pub const BED_FILE: &str = "Event/EventFlow/LinkSleepInBed.bfevfl.zs";
pub const BED_FLOW: &str = "LinkSleepInBed";

pub const WATER: &str = "Get_StoneOfWater";
pub const MOVED_EXP: &str = "Get_StoneOfWater_IsAfter_Step06_Exp";
pub const BACK_STEPS: [&str; 9] = ["Ready", "Step01", "Step02", "Step03", "Step03_Impa", "Step04", "Step05", "Step05_01", "Step06"];
pub const MEET_ZELDA: &str = "HavePlayedEvent.HyruleCastle_Goto_HyruleCastle_MeetZelda";
pub const BED_SWITCHES: [&str; 3] = ["Event92", "Event187", "Event168"];

pub const ZORA_PREFIX: &str = "OOTRROpenZora";

pub type Job = ((&'static str, &'static str), (&'static str, &'static str), Option<&'static str>);

/// The Door of Time is not here: open_door_of_time is the story-state door of
/// crate::door_open (Plan::door), which also handles the pedestal and Sheik.
pub const LOGIC_JOBS: [(&str, Job); 1] = [
    (FOUNTAIN, ((WATER, "Step08"), (WATER, "Step06"), Some("Logic_Create"))),
];

pub const ZORA_NOTE: &str = "King Zora starts moved aside, so Zora's Fountain needs no Ruto's Letter, and the item pool holds an empty Bottle in its place. Any event that would move the Zora quest back to before King Zora moved (the diving game, getting or reading the letter, the arrival scenes) now leaves the quest where it is.";
pub const JABU_NOTE: &str = "Jabu Jabu opens his mouth without a fish once King Zora has moved.";
pub const BEDS_NOTE: &str = "Beds let you sleep until morning or night before you meet Zelda.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fortress {
    #[default]
    Normal,
    Fast,
    Open,
}

impl Fortress {
    pub fn value(self) -> Option<&'static str> {
        match self {
            Self::Normal => None,
            Self::Fast => Some("fast"),
            Self::Open => Some("open"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Opts {
    pub fortress: Fortress,
    pub zora: bool,
    pub waterfall: bool,
    pub jabu: bool,
    pub time: bool,
    pub beds: bool,
    pub epona: bool,
    pub masks: bool,
    pub beans: bool,
    pub bridge: bool,
    pub navi: Option<&'static str>,
}

impl Opts {
    pub fn any(&self) -> bool {
        self.fortress != Fortress::Normal
            || self.zora
            || self.waterfall
            || self.jabu
            || self.time
            || self.beds
            || self.epona
            || self.masks
            || self.beans
            || self.bridge
            || self.navi.is_some()
    }

    pub fn edits_files(&self) -> bool {
        self.fortress != Fortress::Normal
            || self.zora
            || self.jabu
            || self.beds
            || self.epona
            || self.beans
    }

    pub fn logic(&self) -> Vec<(&'static str, &'static str)> {
        let mut out: Vec<(&'static str, &'static str)> = Vec::new();
        if self.zora {
            out.push((ZORA, "open"));
        }
        if self.waterfall {
            out.push((WATERFALL, "open"));
        }
        if self.jabu {
            out.push((JABU, "1"));
        }
        if !self.time {
            out.push((TIME, "0"));
        }
        if self.masks {
            out.push(("complete_mask_quest", "1"));
        }
        if self.beans {
            out.push((BEANS, "1"));
        }
        if self.bridge {
            out.push((BRIDGE, "1"));
        }
        if self.epona {
            out.push((EPONA, "1"));
        }
        if let Some(v) = self.fortress.value() {
            out.push((FORTRESS, v));
        }
        out
    }

    pub fn defaults(&self) -> Vec<(&'static str, &'static str)> {
        let mut out: Vec<(&'static str, &'static str)> = Vec::new();
        if let Some(v) = self.fortress.value() {
            out.push((FORTRESS, v));
        }
        if self.zora {
            out.push((ZORA, "open"));
        }
        if self.waterfall {
            out.push((WATERFALL, "open"));
        }
        if self.jabu {
            out.push((JABU, "true"));
        }
        if self.time {
            out.push((TIME, "true"));
        }
        if self.masks {
            out.push((MASKS, "true"));
        }
        if self.beans {
            out.push((BEANS, "true"));
        }
        if let Some(v) = self.navi {
            out.push((FOREST, v));
        }
        out
    }

    pub fn notes(&self) -> Res<Vec<String>> {
        let mut out: Vec<String> = Vec::new();
        if self.zora {
            out.push(ZORA_NOTE.to_string());
        }
        if self.jabu {
            out.push(JABU_NOTE.to_string());
        }
        for (s, v) in self.defaults() {
            out.push(crate::start_defaults::presets::note(s, v)?);
        }
        if self.beds {
            out.push(BEDS_NOTE.to_string());
        }
        if self.epona {
            out.push(skips::EPONA_NOTE.to_string());
        }
        if self.bridge {
            out.push(skips::BRIDGE_NOTE.to_string());
        }
        Ok(out)
    }
}

pub fn read(s: &Settings, bad: &mut Vec<String>) -> Opts {
    let zora: bool = match s.text(ZORA) {
        Ok("closed") => false,
        Ok("open") => true,
        Ok(v) => {
            bad.push(format!("{ZORA} is {v}, which this build cannot apply yet (only closed and open work)"));
            false
        }
        Err(e) => {
            bad.push(e.to_string());
            false
        }
    };
    let waterfall: bool = match s.text(WATERFALL) {
        Ok("closed") => false,
        Ok("open") => true,
        Ok(v) => {
            bad.push(format!("{WATERFALL} is {v}, which is not a known choice"));
            false
        }
        Err(e) => {
            bad.push(e.to_string());
            false
        }
    };
    let mut flag = |id: &str| -> bool {
        s.flag(id).unwrap_or_else(|e| {
            bad.push(e.to_string());
            false
        })
    };
    let jabu: bool = flag(JABU);
    // The world clock always runs (user rule 2026-11-26): the setting is kept only so old strings
    // still read, and is ignored.
    let _ = flag(TIME);
    let time: bool = true;
    let beds: bool = flag(BEDS);
    let epona: bool = flag(EPONA);
    let masks: bool = flag(MASKS);
    let beans: bool = flag(BEANS);
    let bridge: bool = flag(BRIDGE);
    let fortress: Fortress = match s.text(FORTRESS) {
        Ok("normal") => Fortress::Normal,
        Ok("fast") => Fortress::Fast,
        Ok("open") => Fortress::Open,
        Ok(v) => {
            bad.push(format!(
                "{FORTRESS} is {v}, which this build cannot apply yet (only normal, fast and open work)"
            ));
            Fortress::Normal
        }
        Err(e) => {
            bad.push(e.to_string());
            Fortress::Normal
        }
    };
    let navi: Option<&'static str> = match s.text(FOREST) {
        Ok("open") => Some("open"),
        _ => None,
    };
    Opts {
        fortress,
        zora,
        waterfall,
        jabu,
        time,
        beds,
        epona,
        masks,
        beans,
        bridge,
        navi,
    }
}

fn flow_edit(raw: &[u8], f: impl FnOnce(&mut Bf) -> Res<()>) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    f(&mut b)?;
    let out: Vec<u8> = b.write()?;
    if Bf::parse(&out)? != b {
        return Err(Error::Format("open world: the edited flow does not parse back"));
    }
    Ok(out)
}

fn logic_out(rf: &Romfs, have: Have, file: &str) -> Res<Out> {
    let job: Job = LOGIC_JOBS.iter().find(|(f, _)| *f == file).map(|(_, j)| *j).ok_or(Error::Format("open world: unknown logic module"))?;
    edit_plain(rf, have, file, |raw| ainb_edit::edit(raw, &[job]))
}

pub fn zora_guard(rf: &mut Romfs, have: Have) -> Res<Vec<Out>> {
    Ok(vec![
        edit_zs(rf, have, WATER_FILE, |raw| flow_edit(raw, |b| guard::guard_steps(b, WATER_FLOW, WATER, &BACK_STEPS, MOVED_EXP, Run::WhenFalse, ZORA_PREFIX).map(|_| ())))?,
        edit_zs(rf, have, ARRIVE_FILE, |raw| flow_edit(raw, |b| guard::guard_steps(b, ARRIVE_FLOW, WATER, &BACK_STEPS, MOVED_EXP, Run::WhenFalse, ZORA_PREFIX).map(|_| ())))?,
    ])
}

pub fn stage_last(rf: &mut Romfs, late: &mut Vec<Out>, work: &std::path::Path) -> Res<()> {
    crate::story_skip::stage_late_file(rf, late, work, WATER_FILE, |raw| flow_edit(raw, |b| guard::guard_steps(b, WATER_FLOW, WATER, &BACK_STEPS, MOVED_EXP, Run::WhenFalse, ZORA_PREFIX).map(|_| ())))?;
    crate::story_skip::stage_late_file(rf, late, work, ARRIVE_FILE, |raw| flow_edit(raw, |b| guard::guard_steps(b, ARRIVE_FLOW, WATER, &BACK_STEPS, MOVED_EXP, Run::WhenFalse, ZORA_PREFIX).map(|_| ())))?;
    darunia::stage_late(rf, late, work)?;
    trade::stage_late(rf, late, work)?;
    cucco_reset::stage_late(rf, late, work)?;
    zora_tunic::stage_late(rf, late, work)?;
    zelda::stage_late(rf, late, work)?;
    quest_order::stage_late(rf, late, work)
}

pub fn stage(rf: &mut Romfs, o: &Opts, have: Have) -> Res<Vec<Out>> {
    let mut outs: Vec<Out> = Vec::new();
    if o.jabu {
        outs.push(logic_out(rf, have, FOUNTAIN)?);
    }
    if o.beds {
        outs.push(edit_zs(rf, have, BED_FILE, |raw| flow_edit(raw, |b| guard::pin(b, BED_FLOW, &BED_SWITCHES, MEET_ZELDA, 0).map(|_| ())))?);
    }
    if o.epona {
        outs.push(edit_zs(rf, have, skips::EPONA_FILE, skips::epona_bytes)?);
    }
    if o.beans {
        outs.push(edit_zs(rf, have, skips::BEAN_FILE, skips::bean_bytes)?);
    }
    if o.fortress == Fortress::Open {
        outs.push(edit_zs(rf, have, gerudo::GUARD_FILE, |raw| {
            flow_edit(raw, |b| gerudo::patch_open_guard(b).map(|_| ()))
        })?);
    }
    Ok(outs)
}

pub fn worked(rf: &mut Romfs, pk: &crate::modpack::Pack, o: &Opts) -> Res<Vec<Out>> {
    let root: PB = pk.work.join("romfs");
    let have = |p: &str| -> Option<Vec<u8>> { fs::read(p.split('/').fold(root.clone(), |a, s| a.join(s))).ok() };
    let mut outs: Vec<Out> = if o.edits_files() { stage(rf, o, &have)? } else { Vec::new() };
    outs.extend(crate::gerudo_card::stage(rf, &have)?);
    fortress::stage(rf, &mut outs, &have)?;
    valley::stage(rf, &mut outs, &have, o.bridge)?;
    kak_gate::stage(rf, &mut outs, &have)?;
    rolling_goron::stage(rf, &mut outs, &have)?;
    outs.push(crate::malon_song::stage(rf, &have)?);
    Ok(outs)
}

/// Writes the event that makes and registers Epona (skips::OWN_EVENT): its new flow file with its
/// size, and its rows in the event tables. Runs after the late files, which also edit those tables,
/// and before the analyzed events pass, which lists it as a child of the Ocarina event.
pub fn write_epona_event(rf: &mut Romfs, pk: &crate::modpack::Pack, rst: &mut Option<crate::rsizetable::Rst>) -> Res<usize> {
    let root: PB = pk.work.join("romfs");
    let have = |p: &str| -> Option<Vec<u8>> { fs::read(p.split('/').fold(root.clone(), |a, s| a.join(s))).ok() };
    let song: Vec<u8> = rf.read_zs(skips::EPONA_FILE)?;
    let raw: Vec<u8> = skips::own_bytes(&song)?;
    let z: Vec<u8> = crate::zs::compress_raw(&raw, crate::flow_locations::dict_id(&rf.read(skips::EPONA_FILE)?))?;
    pk.write_romfs(skips::OWN_FILE, &z)?;
    if rst.is_none() {
        *rst = Some(crate::rsizetable::load(rf)?);
    }
    let t: &mut crate::rsizetable::Rst = rst.as_mut().ok_or(Error::Format("open world: no size table"))?;
    let size: u32 = crate::pickup_pack::sizes::file_size(t, &[(skips::EPONA_FILE.to_string(), song.len())], skips::OWN_FILE, raw.len())?;
    t.set_size(skips::OWN_FILE, size)?;
    let mut n: usize = 1;
    for (table, analyzed) in [(crate::progressive::SETTING_TABLE, false), (crate::progressive::ANALYZED_TABLE, true)] {
        let o: Out = edit_zs(rf, &have, table, |raw: &[u8]| {
            let mut y: crate::byml::Byml = crate::byml::Byml::parse(raw)?;
            skips::own_row(&mut y, analyzed)?;
            y.write()
        })?;
        pk.write_romfs(&o.path, &o.z)?;
        crate::staging::grow_out(rf, t, &o)?;
        n += 1;
    }
    Ok(n)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gates {
    pub forest: crate::slice::support::Forest,
    pub door: bool,
    /// The Kakariko gate starts open (the guard's flag only, see zelda::GATE_ONLY).
    pub kakariko: bool,
    /// Skip Zelda Meeting: the castle story state of crate::start_state::kakariko. Opens the gate too.
    pub zelda: bool,
    /// The Weird Egg joins the shuffle (never with `zelda`, which takes it out of the game).
    pub egg: bool,
}

impl Gates {
    pub fn read(s: &Settings, bad: &mut Vec<String>) -> Gates {
        use crate::slice::support::Forest;
        let forest: Forest = match s.text("open_forest") {
            Ok("closed") => Forest::Closed,
            Ok("open") => Forest::Open,
            Ok(v) => {
                bad.push(format!("open_forest is {v}, which is not a known choice"));
                Forest::Closed
            }
            Err(e) => {
                bad.push(e.to_string());
                Forest::Closed
            }
        };
        let door: bool = crate::slice::support::toggle(s, "open_door_of_time", bad) || s.text(crate::door_gate::SETTING).is_ok_and(|v| v == crate::door_gate::OPEN);
        let zelda: bool = crate::slice::support::toggle(s, zelda::SKIP, bad);
        let gate: bool = match s.text("open_kakariko") {
            Ok("open") => true,
            Ok("closed") => false,
            Ok(v) => {
                bad.push(format!("open_kakariko is {v}, which this build cannot apply yet (only open and closed work)"));
                false
            }
            Err(e) => {
                bad.push(e.to_string());
                false
            }
        };
        // Skipping the meeting opens the gate as the letter would have.
        let kakariko: bool = gate || zelda;
        let egg: bool = !zelda && crate::slice::support::toggle(s, zelda::EGG, bad);
        Gates { forest, door, kakariko, zelda, egg }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::bfevfl::{Flow, Kind};
    use crate::settings::Value;

    fn opts(pairs: &[(&str, Value)]) -> (Opts, Vec<String>) {
        let mut s: Settings = Settings::default();
        for (k, v) in pairs {
            s.set(k, v.clone()).unwrap();
        }
        let mut bad: Vec<String> = Vec::new();
        (read(&s, &mut bad), bad)
    }

    #[test]
    fn only_the_clock_and_the_epona_race_skip_are_on_by_default() {
        let (o, bad) = opts(&[]);
        assert!(bad.is_empty());
        assert_eq!(o, Opts { time: true, epona: true, ..Opts::default() });
        assert!(o.edits_files());
        assert_eq!(o.logic(), vec![(EPONA, "1")]);
        assert_eq!(o.defaults(), vec![(TIME, "true")]);
        // The clock is always on: a string that says off still reads it as on.
        let (off, _) = opts(&[(TIME, Value::Bool(false)), (EPONA, Value::Bool(false))]);
        assert_eq!(off, Opts { time: true, ..Opts::default() });
        assert!(off.defaults() == vec![(TIME, "true")] && off.logic().is_empty());
    }

    #[test]
    fn navi_follows_an_open_forest() {
        let (open, bad) = opts(&[(FOREST, Value::s("open"))]);
        assert!(bad.is_empty());
        assert_eq!(open.navi, Some("open"));
        assert_eq!(open.defaults(), vec![(TIME, "true"), (FOREST, "open")]);
        assert_eq!(open.logic(), vec![(EPONA, "1")]);
        assert!(open.notes().unwrap().iter().any(|n| n.contains("Navi's monster lesson")));
        let (shut, _) = opts(&[(FOREST, Value::s("closed"))]);
        assert_eq!(shut.navi, None);
    }

    #[test]
    fn each_setting_becomes_its_logic_value_its_new_game_defaults_and_a_note() {
        let (o, bad) = opts(&[(ZORA, Value::s("open")), (JABU, Value::Bool(true)), (DOOR, Value::Bool(true)), (BEDS, Value::Bool(true)), (EPONA, Value::Bool(false))]);
        assert!(bad.is_empty());
        assert_eq!(o, Opts { zora: true, jabu: true, time: true, beds: true, ..Opts::default() });
        assert_eq!(o.logic(), vec![(ZORA, "open"), (JABU, "1")]);
        assert_eq!(o.defaults(), vec![(ZORA, "open"), (JABU, "true"), (TIME, "true")]);
        let n: Vec<String> = o.notes().unwrap();
        assert_eq!(n.len(), 6);
        for t in ["King Zora starts moved", "Jabu Jabu opens", "Beds let you sleep"] {
            assert!(n.iter().any(|x| x.contains(t)), "{t}");
        }
        let (b, _) = opts(&[(BEDS, Value::Bool(true)), (TIME, Value::Bool(false))]);
        assert!(b.beds && b.time, "the clock is always on, so the beds follow their own setting");
        let (_, bad) = opts(&[(ZORA, Value::s("adult"))]);
        assert!(bad.iter().any(|x| x.contains("zora_fountain is adult")));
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

    fn flow_of<'a>(b: &'a Bf, n: &str) -> &'a Flow {
        b.flows.iter().find(|f| f.name == n).unwrap()
    }

    fn steps(f: &Flow, challenge: &str) -> Vec<String> {
        f.events.iter().filter_map(|e| guard::step_of(f, e, challenge).map(|s| s.to_string())).collect()
    }

    fn guarded(f: &Flow, prefix: &str) -> Vec<(String, Vec<(u32, String)>)> {
        f.events
            .iter()
            .filter(|e| e.name.starts_with(prefix))
            .map(|e| {
                let Kind::Switch { cases, .. } = &e.kind else { panic!() };
                (guard::text(&e.kind, "GameDataName").unwrap().to_string(), cases.iter().map(|c| (c.val, f.events[c.ev as usize].name.clone())).collect())
            })
            .collect()
    }

    #[test]
    fn only_the_guarded_flows_can_take_the_zora_quest_back_before_jabu_opens() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut flows: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for f in rf.list("Event/EventFlow").unwrap() {
            let raw: Vec<u8> = rf.read_zs(&f).unwrap();
            if !raw.windows(WATER.len()).any(|w| w == WATER.as_bytes()) {
                continue;
            }
            let b: Bf = Bf::parse(&raw).unwrap();
            for fl in &b.flows {
                if steps(fl, WATER).iter().any(|s| BACK_STEPS.contains(&s.as_str())) {
                    flows.insert(fl.name.clone());
                }
            }
        }
        assert_eq!(flows.into_iter().collect::<Vec<String>>(), vec![ARRIVE_FLOW.to_string(), WATER_FLOW.to_string()]);
        let quest: String = ainb_edit::path(WATER);
        for f in rf.list("Logic").unwrap() {
            let raw: Vec<u8> = rf.read(&f).unwrap();
            if !raw.windows(WATER.len()).any(|w| w == WATER.as_bytes()) {
                continue;
            }
            let a: crate::ainb::Ainb = crate::ainb::Ainb::parse(&raw).unwrap();
            for i in 0..a.params.len() {
                let back: bool = a.in_str(i, ainb_edit::CHALLENGE) == Some(quest.as_str()) && a.in_str(i, "StepName").is_some_and(|s| BACK_STEPS.contains(&s));
                assert!(!back, "{f} element {i} sets an early Zora quest step");
            }
        }
        let arrive: Bf = Bf::parse(&rf.read_zs(ARRIVE_FILE).unwrap()).unwrap();
        let early: Vec<String> = steps(flow_of(&arrive, ARRIVE_FLOW), WATER);
        assert_eq!(early, vec!["Step03".to_string(), "Step03_Impa".to_string()], "the first Zora's Domain arrival asks for Step03");
        let mut guarded_arrive: Bf = arrive.clone();
        guard::guard_steps(&mut guarded_arrive, ARRIVE_FLOW, WATER, &BACK_STEPS, MOVED_EXP, Run::WhenFalse, ZORA_PREFIX).unwrap();
        assert_eq!(guarded(flow_of(&guarded_arrive, ARRIVE_FLOW), ZORA_PREFIX).len(), early.len());
    }

    #[test]
    fn the_staged_files_parse_and_hold_exactly_the_planned_edits() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let all: Opts = Opts { zora: true, jabu: true, time: true, beds: true, ..Opts::default() };
        let mut outs: Vec<Out> = zora_guard(&mut rf, &|_: &str| None).unwrap();
        outs.extend(stage(&mut rf, &all, &|_: &str| None).unwrap());
        let paths: Vec<&str> = outs.iter().map(|o| o.path.as_str()).collect();
        assert_eq!(paths, vec![WATER_FILE, ARRIVE_FILE, FOUNTAIN, BED_FILE]);
        let mut flows: Vec<(String, Bf)> = Vec::new();
        for o in outs.iter().filter(|o| o.path.ends_with(".zs")) {
            flows.push((o.path.clone(), Bf::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap()));
        }
        let bf = |p: &str| -> Bf { flows.iter().find(|(k, _)| k == p).unwrap().1.clone() };
        let water: Bf = bf(WATER_FILE);
        let w: &Flow = flow_of(&water, WATER_FLOW);
        let g: Vec<(String, Vec<(u32, String)>)> = guarded(w, ZORA_PREFIX);
        assert_eq!(g.len(), 9);
        assert!(g.iter().all(|(exp, cs)| exp == MOVED_EXP && cs.iter().any(|(v, _)| *v == 1)));
        let orig: Bf = Bf::parse(&rf.read_zs(WATER_FILE).unwrap()).unwrap();
        assert_eq!(steps(flow_of(&orig, WATER_FLOW), WATER), steps(w, WATER));
        let arrive: Bf = bf(ARRIVE_FILE);
        assert_eq!(guarded(flow_of(&arrive, ARRIVE_FLOW), ZORA_PREFIX).len(), 2);
        let bed: Bf = bf(BED_FILE);
        let f: &Flow = flow_of(&bed, BED_FLOW);
        for n in BED_SWITCHES {
            let Kind::Switch { cases, .. } = &f.events.iter().find(|e| e.name == n).unwrap().kind else { panic!() };
            assert!(cases.iter().all(|c| c.ev == cases[0].ev), "{n}");
        }
        for o in &outs {
            if o.path.ends_with(".ainb") {
                assert_eq!(o.z.len(), o.new);
                assert_eq!(rf.read(&o.path).unwrap().len(), o.old);
            }
        }
    }

    fn plan_of(pairs: &[(&str, Value)]) -> crate::slice::support::Plan {
        let mut s: Settings = Settings::default();
        s.set(TIME, Value::Bool(false)).unwrap();
        s.set("shuffle_smallkeys", Value::s("vanilla")).unwrap();
        for (k, v) in pairs {
            s.set(k, v.clone()).unwrap();
        }
        crate::slice::support::plan(&s).unwrap()
    }

    #[derive(Clone, Copy)]
    enum At<'a> {
        Region(&'a str),
        Loc(&'a str),
    }

    fn reach(pairs: &[(&str, Value)], gone: &dyn Fn(&str) -> bool, at: At) -> bool {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let w: crate::world::World = crate::slice::logic::world_with(&d, &plan_of(pairs).logic()).unwrap();
        let mut p: crate::world::Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
        let junk: crate::logic_items::ItemId = w.item("Rupees (5)").unwrap();
        for l in w.real.clone() {
            if p.get(l).is_some_and(|i| gone(&w.items.names[i])) {
                p.put(l, junk);
            }
        }
        let s: crate::search::Search = crate::search::explore(&w, &p, &[]);
        match at {
            At::Region(n) => s.region_reached(w.region(n).unwrap(), None),
            At::Loc(n) => s.loc_access(w.loc(n).unwrap()),
        }
    }

    #[test]
    fn an_open_fountain_needs_no_letter_and_the_letter_still_counts_as_a_second_bottle_only() {
        let no_letter = |n: &str| n == "Rutos Letter";
        assert!(!reach(&[], &no_letter, At::Region("ZD Behind King Zora")));
        assert!(reach(&[(ZORA, Value::s("open"))], &no_letter, At::Region("ZD Behind King Zora")));
        assert!(reach(&[], &|_| false, At::Region("ZD Behind King Zora")));
        assert!(!reach(&[(ZORA, Value::s("open"))], &|_| false, At::Region("Deliver Rutos Letter Region")));
        assert!(reach(&[], &|_| false, At::Region("Deliver Rutos Letter Region")));
    }

    #[test]
    fn an_open_jabu_needs_no_fish_but_still_needs_the_way_past_king_zora() {
        let dry = |n: &str| n.starts_with("Bottle") || n == "Rutos Letter" || n == "Fish" || n == "Buy Fish";
        let jabu: &str = "Jabu Jabus Belly Beginning";
        assert!(!reach(&[(ZORA, Value::s("open"))], &dry, At::Region(jabu)));
        assert!(reach(&[(ZORA, Value::s("open")), (JABU, Value::Bool(true))], &dry, At::Region(jabu)));
        assert!(!reach(&[(JABU, Value::Bool(true))], &dry, At::Region(jabu)));
        assert!(reach(&[], &|_| false, At::Region(jabu)));
    }

    #[test]
    fn an_open_door_needs_no_ocarina_and_the_ocarina_checks_keep_their_story_rule() {
        let quiet = |n: &str| n == "Ocarina" || n == "Song of Time";
        assert!(!reach(&[], &quiet, At::Loc("Master Sword Pedestal")));
        assert!(reach(&[(DOOR, Value::Bool(true))], &quiet, At::Loc("Master Sword Pedestal")));
        let story = |n: &str| n == "Zeldas Letter" || n == "Weird Egg";
        assert!(!reach(&[(DOOR, Value::Bool(true)), (crate::door_gate::ESCAPE, Value::s(crate::door_gate::VANILLA))], &story, At::Loc("HF Ocarina of Time Item")));
        assert!(reach(&[(DOOR, Value::Bool(true)), (crate::door_gate::ESCAPE, Value::s(crate::door_gate::MOAT_CHOICE))], &story, At::Loc("HF Ocarina of Time Item")));
    }

    #[test]
    fn the_bowling_alley_follows_the_bombchu_bowling_setting() {
        use crate::bombchu_open::SETTING as BOWL;
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let prizes: [&str; 2] = ["Market Bombchu Bowling First Prize", "Market Bombchu Bowling Second Prize"];
        // Every Bomb Bag and the Bombchu Bag are junk, so a bag counts only when handed over below.
        let with = |bag: &str, bowl: &str, give: &[&str]| -> bool {
            let w: crate::world::World = crate::slice::logic::world_with(&d, &plan_of(&[(crate::bombchu_bag::SETTING, Value::s(bag)), (BOWL, Value::s(bowl))]).logic()).unwrap();
            let mut p: crate::world::Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
            let bags: [crate::logic_items::ItemId; 2] = [w.item("Bomb Bag").unwrap(), w.item(crate::bombchu_bag::ITEM).unwrap()];
            let junk: crate::logic_items::ItemId = w.item("Rupees (5)").unwrap();
            for l in w.real.clone() {
                if p.get(l).is_some_and(|i| bags.contains(&i)) {
                    p.put(l, junk);
                }
            }
            let items: Vec<crate::logic_items::ItemId> = give.iter().map(|x| w.item(x).unwrap()).collect();
            let s: crate::search::Search = crate::search::explore(&w, &p, &items);
            let open: Vec<bool> = prizes.iter().map(|l| s.loc_access(w.loc(l).unwrap())).collect();
            assert!(open.iter().all(|x| *x == open[0]), "{bag} {bowl} {give:?}");
            open[0]
        };
        const KD: &str = "Dodongos Cavern Cleared";
        for bag in ["off", "one"] {
            assert!(!with(bag, "vanilla", &[]), "vanilla waits for Dodongo's Cavern");
            assert!(with(bag, "vanilla", &[KD]));
        }
        assert!(!with("off", "bomb_bag", &[KD]), "a Bomb Bag alley ignores the cavern");
        assert!(with("off", "bomb_bag", &["Bomb Bag"]));
        assert!(!with("one", "bomb_bag", &[KD, "Bomb Bag"]), "with a Bombchu Bag in the seed the alley waits for it");
        assert!(with("one", "bomb_bag", &[crate::bombchu_bag::ITEM]));
        assert!(Settings::default().set(BOWL, Value::s("bombchu_bag")).is_err(), "the separate Bombchu Bag choice is gone");
        for (bag, bowl) in [("off", "vanilla"), ("off", "bomb_bag"), ("one", "vanilla"), ("one", "bomb_bag")] {
            for l in prizes {
                assert!(reach(&[(crate::bombchu_bag::SETTING, Value::s(bag)), (BOWL, Value::s(bowl))], &|_| false, At::Loc(l)), "{bag} {bowl} {l}");
            }
            let w: crate::world::World = crate::slice::logic::world_with(&d, &plan_of(&[(crate::bombchu_bag::SETTING, Value::s(bag)), (BOWL, Value::s(bowl))]).logic()).unwrap();
            let p: crate::world::Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
            assert!(crate::search::explore(&w, &p, &[]).won(), "{bag} {bowl}");
        }
        let src: &str = crate::slice::world_files::overworld_text();
        for l in ["First Prize", "Second Prize", "Bombchus", "Bomb"] {
            let line: &str = src.lines().find(|x| x.contains(&format!("\"Market Bombchu Bowling {l}\":"))).unwrap();
            assert!(!line.contains("'Defeat King Dodongo'"), "{l}: the door holds the gate");
            assert_eq!(line.contains("Bombs"), l == "Bomb", "{l}");
        }
    }

    #[test]
    fn the_ocarina_of_time_cutscene_needs_an_ocarina_in_hand_and_vanilla_seeds_still_win() {
        let no_ocarina = |n: &str| n == "Ocarina";
        for l in ["HF Ocarina of Time Item", "Song from Ocarina of Time"] {
            assert!(reach(&[], &|_| false, At::Loc(l)), "{l}");
            assert!(!reach(&[], &no_ocarina, At::Loc(l)), "{l}");
        }
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let w: crate::world::World = crate::slice::logic::world_with(&d, &plan_of(&[]).logic()).unwrap();
        let p: crate::world::Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
        assert!(crate::search::explore(&w, &p, &[]).won());
    }

    #[test]
    fn a_running_clock_gives_night_before_zelda_and_the_old_rule_stays_without_it() {
        // The clock always runs now, so night comes before Zelda whatever the setting says.
        let no_egg = |n: &str| n == "Weird Egg";
        let tour: &str = "Graveyard Dampe Gravedigging Tour";
        assert!(reach(&[], &no_egg, At::Loc(tour)));
        assert!(reach(&[(TIME, Value::Bool(true))], &no_egg, At::Loc(tour)));
        assert!(reach(&[], &|_| false, At::Loc(tour)));
    }

    #[test]
    fn the_quest_skips_read_their_settings_and_become_logic_defaults_and_notes() {
        let (o, bad) = opts(&[(EPONA, Value::Bool(true)), (MASKS, Value::Bool(true)), (BEANS, Value::Bool(true)), (BRIDGE, Value::Bool(true)), (TIME, Value::Bool(false))]);
        assert!(bad.is_empty());
        assert_eq!(o, Opts { epona: true, masks: true, beans: true, bridge: true, time: true, ..Opts::default() });
        assert!(o.edits_files());
        assert_eq!(o.logic(), vec![("complete_mask_quest", "1"), (BEANS, "1"), (BRIDGE, "1"), (EPONA, "1")]);
        assert_eq!(o.defaults(), vec![(TIME, "true"), (MASKS, "true"), (BEANS, "true")]);
        let n: Vec<String> = o.notes().unwrap();
        for t in ["Epona's Song is enough to own Epona", "Happy Mask Shop quest starts complete", "bean patch starts planted", "Gerudo Valley bridge is repaired"] {
            assert!(n.iter().any(|x| x.contains(t)), "{t}");
        }
        let (state_only, _) = opts(&[(MASKS, Value::Bool(true)), (EPONA, Value::Bool(false))]);
        assert!(!state_only.edits_files());
        let (race, _) = opts(&[(EPONA, Value::Bool(true))]);
        assert!(race.edits_files() && !race.defaults().iter().any(|(k, _)| *k == EPONA));
    }

    #[test]
    fn a_repaired_bridge_lets_adult_cross_without_epona_or_a_hookshot() {
        let walk = |n: &str| n == "Eponas Song" || n == "Progressive Hookshot";
        assert!(!reach(&[], &walk, At::Region("GV Fortress Side")));
        assert!(reach(&[(BRIDGE, Value::Bool(true))], &walk, At::Region("GV Fortress Side")));
        assert!(!reach(&[(BRIDGE, Value::Bool(true))], &walk, At::Loc("Hideout Gerudo Membership Card")));
    }

    #[test]
    fn planted_beans_need_no_bean_and_the_mask_skip_needs_no_mask_sales() {
        let no_bean = |n: &str| n == "Magic Bean" || n == "Buy Magic Bean";
        assert!(!reach(&[], &no_bean, At::Loc("Colossus Freestanding PoH")));
        assert!(reach(&[(BEANS, Value::Bool(true))], &no_bean, At::Loc("Colossus Freestanding PoH")));
        assert!(!reach(&[], &no_bean, At::Loc("DMT Freestanding PoH")));
        assert!(reach(&[(BEANS, Value::Bool(true))], &no_bean, At::Loc("DMT Freestanding PoH")));
        let no_mask = |n: &str| n == "Keaton Mask";
        assert!(!reach(&[], &no_mask, At::Loc("Market Mask Shop Item 1")));
        assert!(reach(&[(MASKS, Value::Bool(true))], &no_mask, At::Loc("Market Mask Shop Item 1")));
    }

    #[test]
    fn the_bean_salesman_holds_a_shuffled_pouch_item_and_no_bean_is_placed() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut off: Settings = Settings::default();
        off.set(TIME, Value::Bool(false)).unwrap();
        let g = crate::slice::generate::generate_data(&d, &off, "beans off", &crate::slice::GenOpts::default()).unwrap();
        assert!(!g.seed_file.placements.contains_key(skips::BEAN_SALESMAN));
        let mut s: Settings = off.clone();
        s.set(BEANS, Value::Bool(true)).unwrap();
        let g = crate::slice::generate::generate_data(&d, &s, "beans planted, merchant not shuffled", &crate::slice::GenOpts::default()).unwrap();
        assert!(!g.seed_file.placements.contains_key(skips::BEAN_SALESMAN));
        s.set(crate::flow_extra::MERCHANTS_SETTING, Value::s("beans")).unwrap();
        for k in 0..3 {
            let g = crate::slice::generate::generate_data(&d, &s, &format!("beans {k}"), &crate::slice::GenOpts::default()).unwrap();
            let it: &str = &g.seed_file.placements[skips::BEAN_SALESMAN];
            assert!(d.item(it).is_some_and(|i| i.actor.is_some()), "{it}");
            assert!(g.seed_file.placements.values().all(|v| !skips::BEAN_ITEMS.contains(&v.as_str())), "seed {k}");
        }
    }

    #[test]
    fn every_combination_generates_beatable_seeds_and_the_plan_says_what_it_does() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let combos: [&[(&str, Value)]; 6] = [
            &[(EPONA, Value::Bool(true)), (MASKS, Value::Bool(true)), (BEANS, Value::Bool(true)), (BRIDGE, Value::Bool(true)), ("open_forest", Value::s("open")), ("open_kakariko", Value::s("open"))],
            &[(DOOR, Value::Bool(true))],
            &[(ZORA, Value::s("open")), (JABU, Value::Bool(true))],
            &[(JABU, Value::Bool(true)), (TIME, Value::Bool(true)), (BEDS, Value::Bool(true))],
            &[(ZORA, Value::s("open")), (JABU, Value::Bool(true)), (DOOR, Value::Bool(true)), (TIME, Value::Bool(true)), ("open_forest", Value::s("open")), ("open_kakariko", Value::s("open"))],
            &[(DOOR, Value::Bool(true)), (TIME, Value::Bool(true)), ("shuffle_skulltulas", Value::s("all")), ("shuffle_dungeon_rewards", Value::s("anywhere"))],
        ];
        for (n, c) in combos.iter().enumerate() {
            let mut s: Settings = Settings::default();
            s.set(TIME, Value::Bool(false)).unwrap();
            for (k, v) in c.iter() {
                s.set(k, v.clone()).unwrap();
            }
            let p: crate::slice::support::Plan = crate::slice::support::plan(&s).unwrap();
            let w: crate::world::World = crate::slice::logic::world_with(&d, &p.logic()).unwrap();
            for k in 0..2 {
                let g = crate::slice::generate::generate_data(&d, &s, &format!("open {n} {k}"), &crate::slice::GenOpts::default()).unwrap();
                let back: Settings = g.seed_file.settings().unwrap().settings;
                assert_eq!(crate::slice::support::plan(&back).unwrap().open, p.open, "{n}");
                let mut pl: crate::world::Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
                for (l, i) in &g.seed_file.placements {
                    pl.put(w.loc(l).unwrap(), w.item(i).unwrap());
                }
                assert!(crate::search::explore(&w, &pl, &[]).won(), "combo {n} seed {k}");
                for t in p.open.notes().unwrap() {
                    assert!(g.report.contains(&t), "{n}");
                }
            }
        }
    }

    #[test]
    fn a_built_seed_carries_every_edit_and_each_grown_file_grows_its_own_size_table_entry() {
        let Some(root) = real() else {
            return;
        };
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: Settings = Settings::default();
        for (k, v) in [(ZORA, Value::s("open")), (JABU, Value::Bool(true)), (DOOR, Value::Bool(true)), (BEDS, Value::Bool(true)), ("open_forest", Value::s("open")), ("open_kakariko", Value::s("open")), ("shuffle_pots", Value::s("all"))] {
            s.set(k, v).unwrap();
        }
        let g = crate::slice::generate::generate_data(&d, &s, "open built", &crate::slice::GenOpts::default()).unwrap();
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/open_world_mods");
        let b: crate::slice::edit::Built = crate::slice::edit::build(&g.seed_file, &root, &load, "open built").unwrap();
        let out: PB = b.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let van: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        let modt: crate::rsizetable::Rst = crate::rsizetable::Rst::parse(&rf.zs.decompress(&fs::read(out.join(crate::rsizetable::TABLE_PATH)).unwrap()).unwrap()).unwrap();
        let files: [&str; 9] = [crate::door_open::MODULE, crate::door_open::SWORD_MODULE, FOUNTAIN, crate::door_fix::FLOW_FILE, WATER_FILE, ARRIVE_FILE, BED_FILE, crate::chest_slot::LIST, crate::intro_skip::FILE];
        let mut grown: Vec<&str> = Vec::new();
        for f in files {
            let disk: Vec<u8> = fs::read(f.split('/').fold(out.clone(), |a, x| a.join(x))).unwrap_or_else(|_| panic!("{f} missing"));
            let (old, new): (usize, usize) = if f.ends_with(".zs") { (rf.read_zs(f).unwrap().len(), rf.zs.decompress(&disk).unwrap().len()) } else { (rf.read(f).unwrap().len(), disk.len()) };
            let (a, z): (u32, u32) = (van.get(f).unwrap_or_else(|| panic!("{f} has no size entry")), modt.get(f).unwrap());
            if new > old {
                grown.push(f);
                assert!(z as u64 >= a as u64 + crate::rsizetable::align(new as u64) - crate::rsizetable::align(old as u64), "{f} {a} {z} {old} {new}");
            } else {
                assert!(z >= a, "{f}");
            }
        }
        assert!(grown.len() >= 3, "{grown:?}");
        let list: crate::byml::Byml = crate::byml::Byml::parse(&rf.zs.decompress(&fs::read(out.join(crate::chest_slot::LIST)).unwrap()).unwrap()).unwrap();
        let rows: &crate::byml::Node = list.root.get("Data").unwrap();
        let bool_of = |n: &str| rows.get("Bool").unwrap().as_arr().unwrap().iter().find(|r| r.get("Hash") == Some(&crate::byml::Node::U32(crate::start_defaults::key(n)))).and_then(|r| r.get("DefaultValue")).cloned();
        for n in ["GaveFishToJabJab", "JabJabOpenedMouth", "HyruleField_ArriveEntrance", "HavePlayedEvent.Dm_HrlField_0020", "HavePlayedEvent.Dm_Zora_0010", "Npc_Hylia_Soldier_003_GateOpen"] {
            assert_eq!(bool_of(n), Some(crate::byml::Node::Bool(true)), "{n}");
        }
        let step: Option<crate::byml::Node> = rows.get("Enum").unwrap().as_arr().unwrap().iter().find(|r| r.get("Hash") == Some(&crate::byml::Node::U32(crate::start_defaults::key("Step_Get_StoneOfWater")))).and_then(|r| r.get("DefaultValue")).cloned();
        assert_eq!(step, Some(crate::byml::Node::U32(crate::start_defaults::key("Step07"))));
        assert!(rows.get(crate::pots::TABLE).is_some());
    }

    #[test]
    fn a_built_seed_with_the_quest_skips_carries_their_files_flags_and_the_salesman_item() {
        let Some(root) = real() else {
            return;
        };
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: Settings = Settings::default();
        for k in [EPONA, MASKS, BEANS, BRIDGE] {
            s.set(k, Value::Bool(true)).unwrap();
        }
        s.set(crate::flow_extra::MERCHANTS_SETTING, Value::s("beans")).unwrap();
        let g = crate::slice::generate::generate_data(&d, &s, "skips built", &crate::slice::GenOpts::default()).unwrap();
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/quest_skip_mods");
        let b: crate::slice::edit::Built = crate::slice::edit::build(&g.seed_file, &root, &load, "skips built").unwrap();
        let out: PB = b.root.join("romfs");
        let at = |f: &str| f.split('/').fold(out.clone(), |a, x| a.join(x));
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let race: Bf = Bf::parse(&rf.zs.decompress(&fs::read(at(skips::EPONA_FILE)).unwrap()).unwrap()).unwrap();
        assert!(skips::epona_bytes(&race.write().unwrap()).is_err());
        assert!(at(skips::OWN_FILE).is_file(), "the Epona event flow is written");
        assert_eq!(s.text(ZORA).unwrap(), "closed");
        let water: Bf = Bf::parse(&rf.zs.decompress(&fs::read(at(WATER_FILE)).unwrap()).unwrap()).unwrap();
        assert_eq!(guarded(flow_of(&water, WATER_FLOW), ZORA_PREFIX).len(), 9, "King Zora stays moved with the fountain closed too");
        let arrive: Bf = Bf::parse(&rf.zs.decompress(&fs::read(at(ARRIVE_FILE)).unwrap()).unwrap()).unwrap();
        assert_eq!(guarded(flow_of(&arrive, ARRIVE_FLOW), ZORA_PREFIX).len(), 2);
        let fire: Bf = Bf::parse(&rf.zs.decompress(&fs::read(at(darunia::FIRE_FILE)).unwrap()).unwrap()).unwrap();
        for (_, _, prefix) in darunia::LATE {
            assert!(!guarded(flow_of(&fire, darunia::FIRE_FLOW), prefix).is_empty(), "the Darunia fix survives the story skips ({prefix})");
        }
        assert!(crate::story_skip::patch_darunia_song(&mut fire.clone()).is_err(), "the story skip's Darunia edit is there too");
        let beans: Bf = Bf::parse(&rf.zs.decompress(&fs::read(at(skips::BEAN_FILE)).unwrap()).unwrap()).unwrap();
        assert!(skips::bean_bytes(&beans.write().unwrap()).is_err());
        let bridge: crate::ainb::Ainb = crate::ainb::Ainb::parse(&fs::read(at(skips::BRIDGE_MODULE)).unwrap()).unwrap();
        assert!(skips::bridge_gate(&bridge).is_err());
        let shop: Bf = Bf::parse(&rf.zs.decompress(&fs::read(at("Event/EventFlow/SimpleShop.bfevfl.zs")).unwrap()).unwrap()).unwrap();
        let give: &crate::bfevfl::Event = &shop.flows[0].events[63];
        assert_eq!(give.name, "Event182");
        let placed: &str = &g.seed_file.placements[skips::BEAN_SALESMAN];
        let got: Option<&crate::bfevfl::Val> = give.kind.params().and_then(|c| c.get("ReveiveItem"));
        assert!(!matches!(got, Some(crate::bfevfl::Val::Str(x)) if x == "Item_MagicBean"), "{placed} {got:?}");
        let list: crate::byml::Byml = crate::byml::Byml::parse(&rf.zs.decompress(&fs::read(at(crate::chest_slot::LIST)).unwrap()).unwrap()).unwrap();
        let rows: &crate::byml::Node = list.root.get("Data").unwrap();
        let def = |t: &str, n: &str| rows.get(t).unwrap().as_arr().unwrap().iter().find(|r| r.get("Hash") == Some(&crate::byml::Node::U32(crate::start_defaults::key(n)))).and_then(|r| r.get("DefaultValue")).cloned();
        assert_eq!(def("Enum", "Step_SubEvent_MaskSalesman"), Some(crate::byml::Node::U32(crate::start_defaults::key("Complete"))));
        assert_eq!(def("Bool", "IsPlantedMagicBean_SmallFarm.14429198438059673734"), Some(crate::byml::Node::Bool(true)));
        assert_eq!(def("Int", "Get_MagicBeans"), Some(crate::byml::Node::I32(9)));
        let exp: Option<crate::byml::Node> = rows.get("BoolExp").unwrap().as_arr().unwrap().iter().find(|r| r.get("Hash") == Some(&crate::byml::Node::U32(crate::start_defaults::key("Get_Epona_IsCompleted_Exp")))).and_then(|r| r.get("Values")).cloned();
        assert_eq!(exp.unwrap().as_arr().unwrap().len(), 2, "the Epona formula stays the game's own");
    }

    pub(crate) const NIGHTLY_DEFAULT: &str = "OOTRR1-EYAQCJYBAEZQCAKOAEBGSAIAQ4AQCAH2AEAQB35B";
    const WATERFALL_NOTE_WORDS: &str = "waterfall in front of Zora's Domain starts open";

    fn dry_river(n: &str) -> bool {
        n == "Zeldas Lullaby" || n == "Progressive Scale" || n == "Iron Boots"
    }

    fn reach_dry(waterfall: &str, at: At) -> bool {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let pairs: [(&str, Value); 2] = [(WATERFALL, Value::s(waterfall)), (DOOR, Value::Bool(true))];
        let w: crate::world::World = crate::slice::logic::world_with(&d, &plan_of(&pairs).logic()).unwrap();
        let mut p: crate::world::Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
        let junk: crate::logic_items::ItemId = w.item("Rupees (5)").unwrap();
        for l in w.real.clone() {
            if p.get(l).is_some_and(|i| dry_river(&w.items.names[i])) {
                p.put(l, junk);
            }
        }
        let bag: crate::logic_items::ItemId = w.item("Bomb Bag").unwrap();
        let s: crate::search::Search = crate::search::explore(&w, &p, &[bag]);
        assert!(s.region_reached(w.region("Zora River").unwrap(), None), "Zora River itself must be reachable for {waterfall}");
        match at {
            At::Region(n) => s.region_reached(w.region(n).unwrap(), None),
            At::Loc(n) => s.loc_access(w.loc(n).unwrap()),
        }
    }

    #[test]
    fn a_closed_waterfall_is_the_default_and_changes_no_plan_output() {
        let s: Settings = Settings::default();
        assert_eq!(s.text(WATERFALL).unwrap(), "closed");
        let (o, bad) = opts(&[]);
        assert!(bad.is_empty(), "{bad:?}");
        assert!(!o.waterfall);
        assert_eq!(o, Opts { time: true, epona: true, ..Opts::default() });
        assert!(o.any());
        assert!(o.edits_files());
        assert_eq!(o.logic(), vec![(EPONA, "1")]);
        assert_eq!(o.defaults(), vec![(TIME, "true")]);
        assert_eq!(o.notes().unwrap(), vec![crate::start_defaults::presets::note(TIME, "true").unwrap(), skips::EPONA_NOTE.to_string()]);
        let (shut, bad) = opts(&[(WATERFALL, Value::s("closed"))]);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(shut, o);
        let (bare, _) = opts(&[(EPONA, Value::Bool(false))]);
        assert!(!bare.edits_files());
        assert!(bare.logic().is_empty());
    }

    #[test]
    fn an_open_waterfall_reads_into_opts_and_edits_no_file() {
        let (o, bad) = opts(&[(WATERFALL, Value::s("open")), (EPONA, Value::Bool(false))]);
        assert!(bad.is_empty(), "{bad:?}");
        assert!(o.waterfall);
        assert_eq!(o, Opts { waterfall: true, time: true, ..Opts::default() });
        assert!(o.any());
        assert!(!o.edits_files());
        let (bare, _) = opts(&[(EPONA, Value::Bool(false))]);
        assert!(!bare.edits_files());
        assert_eq!(o.edits_files(), bare.edits_files());
    }

    #[test]
    fn an_open_waterfall_becomes_its_logic_value_its_new_game_default_and_a_note_right_after_the_fountain() {
        let (alone, bad) = opts(&[(WATERFALL, Value::s("open")), (EPONA, Value::Bool(false))]);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(alone.logic(), vec![(WATERFALL, "open")]);
        assert_eq!(alone.defaults(), vec![(WATERFALL, "open"), (TIME, "true")]);
        let n: Vec<String> = alone.notes().unwrap();
        assert!(n.iter().any(|x| x.contains(WATERFALL_NOTE_WORDS)), "{n:?}");
        assert_eq!(n.iter().filter(|x| x.contains(WATERFALL_NOTE_WORDS)).count(), 1);
        let (both, bad) = opts(&[(ZORA, Value::s("open")), (WATERFALL, Value::s("open")), (JABU, Value::Bool(true)), (EPONA, Value::Bool(false))]);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(both.logic(), vec![(ZORA, "open"), (WATERFALL, "open"), (JABU, "1")]);
        assert_eq!(both.defaults(), vec![(ZORA, "open"), (WATERFALL, "open"), (JABU, "true"), (TIME, "true")]);
        let (shut, _) = opts(&[(ZORA, Value::s("open")), (EPONA, Value::Bool(false))]);
        assert!(!shut.notes().unwrap().iter().any(|x| x.contains(WATERFALL_NOTE_WORDS)));
        assert!(!shut.logic().iter().any(|(k, _)| *k == WATERFALL));
        assert!(!shut.defaults().iter().any(|(k, _)| *k == WATERFALL));
    }

    #[test]
    fn the_waterfall_setting_is_a_numbered_choice_with_plain_tips() {
        let d: &crate::settings::Setting = crate::settings::schema().get(WATERFALL).unwrap();
        assert_eq!(WATERFALL, "sleeping_waterfall");
        assert_eq!(d.num, 215);
        assert_eq!(d.kind, crate::settings::Kind::Choice);
        assert_eq!(d.group, "world");
        assert_eq!(d.label, "Sleeping Waterfall");
        assert_eq!(d.default, Value::s("closed"));
        let ids: Vec<&str> = d.choices.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["closed", "open"]);
        assert_eq!(d.tip, "Whether the waterfall in front of Zora's Domain starts open.");
        assert!(!d.tip.to_lowercase().contains("ntested"), "{}", d.tip);
        let (o, bad) = opts(&[(WATERFALL, Value::s("open")), (EPONA, Value::Bool(false))]);
        assert!(bad.is_empty(), "{bad:?}");
        let n: Vec<String> = o.notes().unwrap();
        let w: Vec<&String> = n.iter().filter(|x| x.contains(WATERFALL_NOTE_WORDS)).collect();
        assert_eq!(w.len(), 1, "{n:?}");
        assert!(!w[0].to_lowercase().contains("untested"), "{}", w[0]);
        let tips: Vec<&str> = std::iter::once(d.tip.as_str()).chain(d.choices.iter().map(|c| c.tip.as_str())).collect();
        for t in tips {
            assert!(!t.is_empty());
            assert!(!t.contains(';') && !t.contains('\u{2014}'), "{t}");
        }
    }

    #[test]
    fn the_waterfall_round_trips_in_the_settings_string_and_the_default_string_is_the_nightly_one() {
        assert_eq!(Settings::default().encode().unwrap(), NIGHTLY_DEFAULT);
        for v in ["open", "closed"] {
            let mut s: Settings = Settings::default();
            s.set(WATERFALL, Value::s(v)).unwrap();
            let t: String = s.encode().unwrap();
            let l: crate::settings::Loaded = Settings::decode(&t).unwrap();
            assert!(l.warnings.is_empty(), "{v}");
            assert_eq!(l.settings.text(WATERFALL).unwrap(), v);
            assert_eq!(l.settings, s, "{v}");
            assert_eq!(l.settings.encode().unwrap(), t, "{v}");
            assert_eq!(t == NIGHTLY_DEFAULT, v == "closed", "{v} {t}");
        }
        for t in [NIGHTLY_DEFAULT, "OOTRR1-BEAQGGABAUOACZBEAMBAABWEOQ", "OOTRR1-XZLA", "OOTRR1-EYAQD32I", "OOTRR1-BAAQFSMI"] {
            let l: crate::settings::Loaded = Settings::decode(t).unwrap();
            assert!(l.warnings.is_empty(), "{t}");
            assert_eq!(l.settings.text(WATERFALL).unwrap(), "closed", "{t}");
            assert_eq!(l.settings.encode().unwrap(), t);
        }
        let frozen: Settings = Settings::decode("OOTRR1-BEAQGGABAUOACZBEAMBAABWEOQ").unwrap().settings;
        assert_eq!(frozen.text("bridge").unwrap(), "tokens");
        assert_eq!(frozen.text("shuffle_pots").unwrap(), "all");
        assert_eq!(Settings::decode(NIGHTLY_DEFAULT).unwrap().settings, Settings::default());
    }

    #[test]
    fn a_closed_waterfall_keeps_zoras_domain_behind_the_lullaby_and_vanilla_seeds_still_win() {
        assert!(!reach_dry("closed", At::Region("ZR Behind Waterfall")));
        assert!(!reach_dry("closed", At::Region("Zoras Domain")));
        assert!(!reach_dry("closed", At::Loc("ZD Chest")));
        assert!(!reach_dry("closed", At::Loc("ZD GS Frozen Waterfall")));
        assert!(reach(&[], &|_| false, At::Region("Zoras Domain")));
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let w: crate::world::World = crate::slice::logic::world_with(&d, &plan_of(&[]).logic()).unwrap();
        let p: crate::world::Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
        assert!(crate::search::explore(&w, &p, &[]).won());
    }

    #[test]
    fn an_open_waterfall_lets_both_ages_into_zoras_domain_without_lullaby_scale_or_iron_boots() {
        assert!(reach_dry("open", At::Region("ZR Behind Waterfall")));
        assert!(reach_dry("open", At::Region("Zoras Domain")));
        assert!(reach_dry("open", At::Loc("ZD Chest")));
        assert!(reach_dry("open", At::Loc("ZD GS Frozen Waterfall")));
    }

    #[test]
    fn an_open_waterfall_does_not_move_king_zora() {
        let no_letter = |n: &str| n == "Rutos Letter";
        let open: [(&str, Value); 2] = [(WATERFALL, Value::s("open")), (ZORA, Value::s("closed"))];
        assert!(!reach(&open, &no_letter, At::Region("ZD Behind King Zora")));
        assert!(reach(&open, &|_| false, At::Region("ZD Behind King Zora")));
        let both: [(&str, Value); 2] = [(WATERFALL, Value::s("open")), (ZORA, Value::s("open"))];
        assert!(reach(&both, &no_letter, At::Region("ZD Behind King Zora")));
    }

    #[test]
    fn an_open_waterfall_generates_beatable_seeds_that_read_back_the_same_opts_and_report_the_note() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: Settings = Settings::default();
        s.set(TIME, Value::Bool(false)).unwrap();
        s.set(WATERFALL, Value::s("open")).unwrap();
        let p: crate::slice::support::Plan = crate::slice::support::plan(&s).unwrap();
        assert!(p.open.waterfall);
        assert!(p.logic().iter().any(|(k, v)| *k == WATERFALL && *v == "open"));
        let w: crate::world::World = crate::slice::logic::world_with(&d, &p.logic()).unwrap();
        for k in 0..2 {
            let g: crate::slice::generate::Generated = crate::slice::generate::generate_data(&d, &s, &format!("waterfall {k}"), &crate::slice::GenOpts::default()).unwrap();
            let back: Settings = g.seed_file.settings().unwrap().settings;
            assert_eq!(back.text(WATERFALL).unwrap(), "open");
            assert_eq!(crate::slice::support::plan(&back).unwrap().open, p.open, "seed {k}");
            let mut pl: crate::world::Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
            for (l, i) in &g.seed_file.placements {
                pl.put(w.loc(l).unwrap(), w.item(i).unwrap());
            }
            assert!(crate::search::explore(&w, &pl, &[]).won(), "seed {k}");
            assert!(g.report.contains(WATERFALL_NOTE_WORDS), "seed {k}");
        }
    }

    #[test]
    fn an_open_waterfall_keeps_the_item_pool() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        for songs in ["off", "own"] {
            let mut s: Settings = Settings::default();
            s.set(TIME, Value::Bool(false)).unwrap();
            s.set("shuffle_songs", Value::s(songs)).unwrap();
            let mut on: Settings = s.clone();
            on.set(WATERFALL, Value::s("open")).unwrap();
            let a: crate::slice::generate::Generated = crate::slice::generate::generate_data(&d, &s, "waterfall pool", &crate::slice::GenOpts::default()).unwrap();
            let b: crate::slice::generate::Generated = crate::slice::generate::generate_data(&d, &on, "waterfall pool", &crate::slice::GenOpts::default()).unwrap();
            let mut pa: Vec<String> = a.seed_file.placements.values().cloned().collect();
            let mut pb: Vec<String> = b.seed_file.placements.values().cloned().collect();
            pa.sort();
            pb.sort();
            assert_eq!(pa, pb, "{songs}");
            assert_eq!(pb.iter().any(|i| i == "Zeldas Lullaby"), songs == "own", "{songs}");
            assert!(!a.report.contains(WATERFALL_NOTE_WORDS), "{songs}");
        }
    }

    #[test]
    fn a_built_open_waterfall_seed_starts_with_the_waterfall_split_and_a_closed_one_keeps_the_game_value() {
        let Some(root) = real() else {
            return;
        };
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/waterfall_mods");
        for (v, want) in [("open", true), ("closed", false)] {
            let mut s: Settings = Settings::default();
            s.set(WATERFALL, Value::s(v)).unwrap();
            let name: String = format!("waterfall {v}");
            let g: crate::slice::generate::Generated = crate::slice::generate::generate_data(&d, &s, &name, &crate::slice::GenOpts::default()).unwrap();
            let b: crate::slice::edit::Built = crate::slice::edit::build(&g.seed_file, &root, &load, &name).unwrap();
            let list_path: PB = crate::chest_slot::LIST.split('/').fold(b.root.join("romfs"), |a, x| a.join(x));
            let list: crate::byml::Byml = crate::byml::Byml::parse(&rf.zs.decompress(&fs::read(list_path).unwrap()).unwrap()).unwrap();
            let rows: &crate::byml::Node = list.root.get("Data").unwrap();
            let row: Option<crate::byml::Node> = rows.get("Bool").unwrap().as_arr().unwrap().iter().find(|r| r.get("Hash") == Some(&crate::byml::Node::U32(crate::start_defaults::key("Zorariver_TheWaterfallsplits")))).and_then(|r| r.get("DefaultValue")).cloned();
            assert_eq!(row, Some(crate::byml::Node::Bool(want)), "{v}");
        }
    }

}
