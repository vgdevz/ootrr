use crate::error::{Error, Res};
use crate::logic_items::ItemId;
use crate::search::explore;
use crate::world::{LocId, Placement, World};
use crate::rng::Rng;
use crate::settings::{Settings, Value};
use crate::start_state::Ops;

pub const SETTING: &str = "starting_age";
pub const NOTE: &str = "You start as an adult in the Temple of Time with the Master Sword. Rauru's reward is given when a new game starts.";
pub const NO_SWORD_NOTE: &str = "You start as an adult in the Temple of Time. The Master Sword is shuffled, so you have no sword until you find it. Rauru's reward is given when a new game starts.";
const SWORD: &str = "Weapon_Sword_Master";
const INTRO: [&str; 2] = ["HavePlayedEvent.Dm_Kokiri_0000", "HavePlayedEvent.Dm_Kokiri_0030"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Age {
    Child,
    Adult,
    Unsettled,
}

pub fn read(s: &Settings, bad: &mut Vec<String>) -> Age {
    match s.text(SETTING) {
        Ok("child") => Age::Child,
        Ok("adult") => Age::Adult,
        Ok("random") => Age::Unsettled,
        Ok(v) => {
            bad.push(format!("{SETTING} is {v}, which is not a known choice"));
            Age::Child
        }
        Err(e) => {
            bad.push(e.to_string());
            Age::Child
        }
    }
}

pub const DOOR_NOTE: &str = "You start as an adult, so the Door of Time needs only the Song of Time.";

pub fn adjust(age: Age, door: &mut crate::door_gate::Opts, stones_shuffled: bool) -> bool {
    if age != Age::Adult || door.open || door.only {
        return false;
    }
    if door.need == crate::door_gate::Need::Stones && stones_shuffled {
        door.song = true;
        return false;
    }
    door.only = true;
    door.song = true;
    true
}

pub const SARIA: &str = "LW Gift from Saria";
pub const SONG_NOTE: &str = "You start with the Song of Time. It is not shuffled, and an adult needs it to open the Door of Time.";
pub const OCARINA_NOTE: &str = "You start with an Ocarina. It is not shuffled, and an adult needs it to open the Door of Time.";

pub fn needs_door(age: Age, door: &crate::door_gate::Opts) -> bool {
    age == Age::Adult && !door.open
}

pub fn gifts(age: Age, door: &crate::door_gate::Opts, song_shuffled: bool, ocarina_shuffled: bool, kit: &mut crate::start_items::give::Kit) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    if !needs_door(age, door) {
        return out;
    }
    for (shuffled, id, logic, note) in [(song_shuffled, "song_of_time", "Song of Time", SONG_NOTE), (ocarina_shuffled, "ocarina", "Ocarina", OCARINA_NOTE)] {
        if shuffled || kit.take.iter().any(|t| t.logic == logic) {
            continue;
        }
        if id == "ocarina" {
            crate::start_items::give::add(kit, id);
        } else {
            crate::start_items::give::add_song(kit, id);
        }
        out.push(note);
    }
    out
}

pub const PEDESTAL: &str = "Master Sword Pedestal";
pub const STUCK: &str = "an adult start cannot open the Door of Time with these settings. Set Door of Time to Open. Please report the settings string.";
pub const STRANDED: &str = "these fixed placements leave an adult start unable to open the Door of Time. Move the Song of Time or the Ocarina to a spot an adult can reach.";
pub const STUCK_STONES: &str = "an adult start cannot open the Door of Time with these settings, even holding the Spiritual Stones and the Song of Time. Set Door of Time to Open. Please report the settings string.";
pub const STRANDED_STONES: &str = "these fixed placements leave an adult start unable to open the Door of Time. Move the Spiritual Stones, the Song of Time and the Ocarina to spots an adult can reach.";
pub const UNFILLED_STONES: &str = "no fill of this seed let an adult start reach the three Spiritual Stones, the Song of Time and the Ocarina. Try another seed text.";

fn stones(door: &crate::door_gate::Opts) -> bool {
    door.need == crate::door_gate::Need::Stones && !door.only
}

pub fn stuck(door: &crate::door_gate::Opts) -> &'static str {
    if stones(door) { STUCK_STONES } else { STUCK }
}

pub fn stranded(door: &crate::door_gate::Opts, fixed: bool) -> &'static str {
    match (stones(door), fixed) {
        (true, true) => STRANDED_STONES,
        (true, false) => UNFILLED_STONES,
        (false, _) => STRANDED,
    }
}

fn pedestal(w: &World) -> Res<LocId> {
    w.loc(PEDESTAL).ok_or_else(|| Error::Msg(format!("the logic world has no {PEDESTAL}")))
}

pub fn crosses(w: &World, base: &Placement, free: &[LocId]) -> Res<bool> {
    let ped: LocId = pedestal(w)?;
    let mut place: Placement = base.clone();
    let mut extra: Vec<ItemId> = Vec::new();
    for l in free.iter().copied().filter(|l| *l != ped) {
        if let Some(i) = place.get(l) {
            extra.push(i);
        }
        place.item[l] = None;
    }
    place.item[ped] = None;
    Ok(explore(w, &place, &extra).loc_access(ped))
}

pub fn arrives(w: &World, place: &Placement) -> Res<bool> {
    let ped: LocId = pedestal(w)?;
    Ok(explore(w, place, &[]).loc_access(ped))
}

pub fn holds(w: &World, base: &Placement, free: &[LocId], fixed: &[(LocId, ItemId)]) -> Res<bool> {
    let ped: LocId = pedestal(w)?;
    let mut place: Placement = base.clone();
    let mut pool: Vec<ItemId> = Vec::new();
    for l in free.iter().copied() {
        if let Some(i) = place.get(l).filter(|_| l != ped) {
            pool.push(i);
        }
        place.item[l] = None;
    }
    for (l, i) in fixed {
        let Some(at) = pool.iter().position(|x| x == i) else {
            return Ok(true);
        };
        pool.swap_remove(at);
        place.put(*l, *i);
    }
    place.item[ped] = None;
    Ok(explore(w, &place, &pool).loc_access(ped))
}

pub fn settle(s: &Settings, seed: &str) -> Res<Settings> {
    let mut out: Settings = s.clone();
    if s.text(SETTING)? == "random" {
        let n: u64 = Rng::from_text(&format!("{seed}/starting age")).below(2);
        out.set(SETTING, Value::s(if n == 0 { "child" } else { "adult" }))?;
    }
    Ok(out)
}

pub const FOREST_NOTE: &str = "You start as an adult, so Kokiri Forest is open.";

pub fn open_forest(s: &Settings) -> Res<Option<Settings>> {
    if s.text(SETTING)? != "adult" || s.text(crate::open_world::FOREST)? == "open" {
        return Ok(None);
    }
    let mut out: Settings = s.clone();
    out.set(crate::open_world::FOREST, Value::s("open"))?;
    Ok(Some(out))
}

/// The story state of an adult start. `home` is where the opening sends him: the Temple of Time
/// (crate::qol::navi_return::HOME_ADULT), or the adult's rolled place (crate::spawn).
pub fn ops(rauru: &[String], shuffled: bool, found: bool, home: (&str, &str)) -> Ops {
    let mut flags: Vec<(String, bool)> = crate::story_skip::DRAW_FLAGS.iter().chain(INTRO.iter()).map(|n| (n.to_string(), true)).collect();
    flags.push(("Sequence_IsChildhood".to_string(), false));
    let mut steps: Vec<(String, String)> = Vec::new();
    for (c, st) in crate::story_skip::DRAW_STEPS {
        steps.push((c.to_string(), "Ready".to_string()));
        steps.push((c.to_string(), st.to_string()));
    }
    let enums: Vec<(String, String)> = crate::story_skip::DRAW_STEPS.iter().map(|(c, st)| (format!("Step_{c}"), st.to_string())).collect();
    let mut items: Vec<String> = if shuffled { Vec::new() } else { vec![SWORD.to_string()] };
    items.extend(rauru.iter().cloned());
    let equip: &str = if !shuffled || found { SWORD } else { "" };
    let (banc, start): (&str, &str) = home;
    Ops {
        steps,
        enums,
        flags,
        items,
        strs: vec![("PlayerStatus.EquipWeapon".to_string(), equip.to_string())],
        warp: Some((banc.to_string(), start.to_string())),
        ..Ops::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::model::Value;
    use crate::settings::Settings;
    use crate::start_state::Ops;

    fn with(age: &str) -> Settings {
        let mut s: Settings = Settings::default();
        s.set(SETTING, Value::s(age)).unwrap();
        s
    }

    fn pair(a: &str, b: &str) -> (String, String) {
        (a.to_string(), b.to_string())
    }

    #[test]
    fn the_setting_id_is_starting_age() {
        assert_eq!(SETTING, "starting_age");
    }

    #[test]
    fn default_settings_read_as_a_child_start_with_no_complaint() {
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(read(&Settings::default(), &mut bad), Age::Child);
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn adult_and_random_read_as_adult_and_unsettled() {
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(read(&with("child"), &mut bad), Age::Child);
        assert_eq!(read(&with("adult"), &mut bad), Age::Adult);
        assert_eq!(read(&with("random"), &mut bad), Age::Unsettled);
        assert!(bad.is_empty(), "{bad:?}");
    }

    fn closed() -> Vec<crate::door_gate::Opts> {
        let mut out: Vec<crate::door_gate::Opts> = Vec::new();
        for need in [crate::door_gate::Need::Vanilla, crate::door_gate::Need::Stones] {
            for song in [true, false] {
                for moat in [false, true] {
                    out.push(crate::door_gate::Opts { need, song, only: false, open: false, moat });
                }
            }
        }
        out
    }

    #[test]
    fn an_adult_start_turns_a_closed_door_into_song_only_and_keeps_its_requirement() {
        for o in closed() {
            let mut d: crate::door_gate::Opts = o;
            let changed: bool = adjust(Age::Adult, &mut d, false);
            assert!(changed, "{o:?}");
            assert_eq!(d, crate::door_gate::Opts { need: o.need, song: true, only: true, open: false, moat: o.moat }, "{o:?}");
        }
    }

    #[test]
    fn a_child_or_unsettled_start_leaves_every_door_alone() {
        let mut all: Vec<crate::door_gate::Opts> = closed();
        all.push(crate::door_gate::Opts { need: crate::door_gate::Need::Vanilla, song: true, only: true, open: false, moat: true });
        all.push(crate::door_gate::Opts { need: crate::door_gate::Need::Vanilla, song: true, only: false, open: true, moat: true });
        for age in [Age::Child, Age::Unsettled] {
            for o in &all {
                let mut d: crate::door_gate::Opts = *o;
                assert!(!adjust(age, &mut d, false), "{age:?} {o:?}");
                assert_eq!(d, *o, "{age:?}");
            }
        }
    }

    #[test]
    fn an_adult_start_leaves_an_open_or_song_only_door_alone() {
        let mut all: Vec<crate::door_gate::Opts> = Vec::new();
        for need in [crate::door_gate::Need::Vanilla, crate::door_gate::Need::Stones] {
            for moat in [false, true] {
                all.push(crate::door_gate::Opts { need, song: true, only: false, open: true, moat });
                all.push(crate::door_gate::Opts { need, song: true, only: true, open: false, moat });
            }
        }
        for o in all {
            let mut d: crate::door_gate::Opts = o;
            assert!(!adjust(Age::Adult, &mut d, false), "{o:?}");
            assert_eq!(d, o);
        }
    }

    #[test]
    fn an_adult_or_random_start_with_any_closed_door_survives_a_settings_string() {
        for age in ["adult", "random"] {
            for door in [crate::door_gate::VANILLA, crate::door_gate::STONES, crate::door_gate::SONG_ONLY] {
                let mut s: Settings = with(age);
                s.set(crate::door_gate::SETTING, Value::s(door)).unwrap();
                let s: Settings = s.finish().unwrap_or_else(|e| panic!("{age} {door}: {e}"));
                assert_eq!(s.text(SETTING).unwrap(), age);
                assert_eq!(s.text(crate::door_gate::SETTING).unwrap(), door);
                let t: String = s.encode().unwrap();
                let l: crate::settings::Loaded = Settings::decode(&t).unwrap();
                assert!(l.warnings.is_empty(), "{age} {door}: {:?}", l.warnings);
                assert_eq!(l.settings, s, "{age} {door}");
            }
        }
    }

    fn kit_of(items: &[&str], songs: &[&str]) -> crate::start_items::give::Kit {
        let mut s: Settings = Settings::default();
        s.set(crate::start_items::give::ITEMS, Value::set(items)).unwrap();
        s.set(crate::start_items::give::SONGS, Value::set(songs)).unwrap();
        let mut bad: Vec<String> = Vec::new();
        let k: crate::start_items::give::Kit = crate::start_items::give::read(&s, &mut bad);
        assert!(bad.is_empty(), "{bad:?}");
        k
    }

    fn doors() -> Vec<crate::door_gate::Opts> {
        let mut out: Vec<crate::door_gate::Opts> = closed();
        for need in [crate::door_gate::Need::Vanilla, crate::door_gate::Need::Stones] {
            for moat in [false, true] {
                out.push(crate::door_gate::Opts { need, song: true, only: true, open: false, moat });
            }
        }
        out
    }

    fn sorted(mut v: Vec<&'static str>) -> Vec<&'static str> {
        v.sort();
        v
    }

    #[test]
    fn gifts_give_nothing_to_a_child_or_unsettled_start_or_behind_an_open_door() {
        let mut cases: Vec<(Age, crate::door_gate::Opts)> = Vec::new();
        for age in [Age::Child, Age::Unsettled] {
            for o in doors() {
                cases.push((age, o));
            }
        }
        for need in [crate::door_gate::Need::Vanilla, crate::door_gate::Need::Stones] {
            for age in [Age::Child, Age::Adult, Age::Unsettled] {
                cases.push((age, crate::door_gate::Opts { need, song: true, only: false, open: true, moat: true }));
            }
        }
        for (age, o) in cases {
            for song in [false, true] {
                for oc in [false, true] {
                    let mut k: crate::start_items::give::Kit = crate::start_items::give::Kit::default();
                    let n: Vec<&'static str> = gifts(age, &o, song, oc, &mut k);
                    assert!(n.is_empty(), "{age:?} {o:?} {song} {oc}: {n:?}");
                    assert_eq!(k, crate::start_items::give::Kit::default(), "{age:?} {o:?} {song} {oc}");
                }
            }
        }
    }

    #[test]
    fn gifts_give_an_adult_behind_a_closed_door_each_unshuffled_door_item() {
        let song: crate::start_items::give::Kit = kit_of(&[], &["song_of_time"]);
        let oc: crate::start_items::give::Kit = kit_of(&["ocarina"], &[]);
        for o in doors() {
            let mut k: crate::start_items::give::Kit = crate::start_items::give::Kit::default();
            let n: Vec<&'static str> = gifts(Age::Adult, &o, false, true, &mut k);
            assert_eq!(n, vec![SONG_NOTE], "{o:?}");
            assert_eq!(k.take, song.take, "{o:?}");
            assert_eq!(k.sets, song.sets, "{o:?}");

            let mut k: crate::start_items::give::Kit = crate::start_items::give::Kit::default();
            let n: Vec<&'static str> = gifts(Age::Adult, &o, true, false, &mut k);
            assert_eq!(n, vec![OCARINA_NOTE], "{o:?}");
            assert_eq!(k.take, oc.take, "{o:?}");
            assert_eq!(k.sets, oc.sets, "{o:?}");

            let mut k: crate::start_items::give::Kit = crate::start_items::give::Kit::default();
            let n: Vec<&'static str> = gifts(Age::Adult, &o, false, false, &mut k);
            assert_eq!(sorted(n), sorted(vec![SONG_NOTE, OCARINA_NOTE]), "{o:?}");
            let l: Vec<(&str, u32)> = k.logic();
            assert_eq!(l.iter().filter(|(x, _)| *x == "Song of Time").count(), 1, "{o:?} {l:?}");
            assert_eq!(l.iter().filter(|(x, _)| *x == "Ocarina").count(), 1, "{o:?} {l:?}");
            assert!(l.contains(&("Song of Time", 1)) && l.contains(&("Ocarina", 1)), "{o:?} {l:?}");
            for s in song.sets.iter().chain(oc.sets.iter()) {
                assert!(k.sets.contains(s), "{o:?} {s:?}");
            }

            let mut k: crate::start_items::give::Kit = crate::start_items::give::Kit::default();
            let n: Vec<&'static str> = gifts(Age::Adult, &o, true, true, &mut k);
            assert!(n.is_empty(), "{o:?} {n:?}");
            assert_eq!(k, crate::start_items::give::Kit::default(), "{o:?}");
        }
    }

    #[test]
    fn gifts_keep_a_chosen_ocarina_of_time_and_a_chosen_song_of_time_as_they_are() {
        let o: crate::door_gate::Opts = crate::door_gate::Opts { need: crate::door_gate::Need::Stones, song: true, only: true, open: false, moat: false };
        let had: crate::start_items::give::Kit = kit_of(&["ocarina_of_time"], &[]);
        assert!(had.logic().contains(&("Ocarina", 2)), "{:?}", had.logic());
        let mut k: crate::start_items::give::Kit = had.clone();
        let n: Vec<&'static str> = gifts(Age::Adult, &o, true, false, &mut k);
        assert!(!n.contains(&OCARINA_NOTE), "{n:?}");
        assert_eq!(k, had);

        let mut k: crate::start_items::give::Kit = had.clone();
        let n: Vec<&'static str> = gifts(Age::Adult, &o, false, false, &mut k);
        assert_eq!(n, vec![SONG_NOTE]);
        assert_eq!(k.logic().iter().filter(|(x, _)| *x == "Ocarina").count(), 1, "{:?}", k.logic());
        assert!(k.logic().contains(&("Ocarina", 2)), "{:?}", k.logic());
        assert!(k.logic().contains(&("Song of Time", 1)), "{:?}", k.logic());

        let sung: crate::start_items::give::Kit = kit_of(&[], &["song_of_time"]);
        let mut k: crate::start_items::give::Kit = sung.clone();
        let n: Vec<&'static str> = gifts(Age::Adult, &o, false, true, &mut k);
        assert!(!n.contains(&SONG_NOTE), "{n:?}");
        assert_eq!(k, sung);

        let mut k: crate::start_items::give::Kit = sung.clone();
        let n: Vec<&'static str> = gifts(Age::Adult, &o, false, false, &mut k);
        assert_eq!(n, vec![OCARINA_NOTE]);
        assert_eq!(k.logic().iter().filter(|(x, _)| *x == "Song of Time").count(), 1, "{:?}", k.logic());
        assert!(k.logic().contains(&("Ocarina", 1)), "{:?}", k.logic());
    }

    fn adult_world(d: &crate::slice::data::Data, door: &str) -> crate::world::World {
        crate::slice::logic::world_with(d, &[("starting_age", "adult"), ("skip_reward_from_rauru", "free"), ("open_door_of_time", door)]).unwrap()
    }

    fn door_items_moved(w: &crate::world::World, d: &crate::slice::data::Data) -> (crate::world::Placement, Vec<crate::world::LocId>) {
        let mut p: crate::world::Placement = crate::slice::fill::vanilla_place(w, d).unwrap();
        let oc: crate::logic_items::ItemId = w.item("Ocarina").unwrap();
        let sot: crate::logic_items::ItemId = w.item("Song of Time").unwrap();
        let junk: crate::logic_items::ItemId = w.item("Rupees (5)").unwrap();
        for l in &w.real {
            if p.get(*l).is_some_and(|i| i == oc || i == sot) {
                p.put(*l, junk);
            }
        }
        let a: crate::world::LocId = w.loc("Deku Tree Map Chest").unwrap();
        let b: crate::world::LocId = w.loc("Deku Tree Compass Chest").unwrap();
        p.put(a, oc);
        p.put(b, sot);
        (p, vec![a, b])
    }

    #[test]
    fn crosses_never_counts_the_pedestals_own_item() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let w: crate::world::World = adult_world(&d, "stones_sot");
        let base: crate::world::Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
        let free: Vec<crate::world::LocId> = w.real.clone();
        assert!(!crosses(&w, &base, &free).unwrap());
    }

    #[test]
    fn crosses_is_true_for_an_adult_behind_an_open_door() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let w: crate::world::World = adult_world(&d, "open");
        let base: crate::world::Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
        assert!(crosses(&w, &base, &[]).unwrap());
    }

    #[test]
    fn crosses_counts_the_door_items_on_free_locations_and_only_those() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let w: crate::world::World = adult_world(&d, "sot");
        let (base, free): (crate::world::Placement, Vec<crate::world::LocId>) = door_items_moved(&w, &d);
        assert!(!crate::search::explore(&w, &base, &[]).loc_access(w.loc(PEDESTAL).unwrap()));
        assert!(crosses(&w, &base, &free).unwrap());
        assert!(!crosses(&w, &base, &[]).unwrap());
    }

    #[test]
    fn arrives_is_the_pedestal_reach_of_a_plain_search() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        for door in ["open", "sot", "stones_sot"] {
            let w: crate::world::World = adult_world(&d, door);
            let ped: crate::world::LocId = w.loc(PEDESTAL).unwrap();
            let van: crate::world::Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
            let (moved, _): (crate::world::Placement, Vec<crate::world::LocId>) = door_items_moved(&w, &d);
            for (tag, p) in [("vanilla", &van), ("moved", &moved)] {
                let want: bool = crate::search::explore(&w, p, &[]).loc_access(ped);
                assert_eq!(arrives(&w, p).unwrap(), want, "{door} {tag}");
            }
        }
        let w: crate::world::World = adult_world(&d, "open");
        assert!(arrives(&w, &crate::slice::fill::vanilla_place(&w, &d).unwrap()).unwrap());
        let w: crate::world::World = adult_world(&d, "sot");
        let (moved, _): (crate::world::Placement, Vec<crate::world::LocId>) = door_items_moved(&w, &d);
        assert!(!arrives(&w, &moved).unwrap());
    }

    #[test]
    fn both_checks_name_the_pedestal_when_the_world_has_none() {
        let mut s: crate::world::Spec = crate::world::Spec::new();
        s.add_item("Ocarina", true, 1);
        s.add_regions(r#"[{"region_name": "Root", "locations": {"Chest": "True"}}]"#).unwrap();
        let w: crate::world::World = crate::world::World::build(&s).unwrap();
        let p: crate::world::Placement = crate::world::Placement::new(w.locs.len());
        let all: Vec<crate::world::LocId> = w.real.clone();
        let e: String = crosses(&w, &p, &all).unwrap_err().to_string();
        assert!(e.contains(PEDESTAL), "{e}");
        let e: String = crosses(&w, &p, &[]).unwrap_err().to_string();
        assert!(e.contains(PEDESTAL), "{e}");
        let e: String = arrives(&w, &p).unwrap_err().to_string();
        assert!(e.contains(PEDESTAL), "{e}");
    }

    #[test]
    fn the_pedestal_and_the_two_errors_read_as_planned() {
        assert_eq!(PEDESTAL, "Master Sword Pedestal");
        assert_eq!(STUCK, "an adult start cannot open the Door of Time with these settings. Set Door of Time to Open. Please report the settings string.");
        assert_eq!(STRANDED, "these fixed placements leave an adult start unable to open the Door of Time. Move the Song of Time or the Ocarina to a spot an adult can reach.");
    }

    #[test]
    fn an_adult_start_keeps_a_classic_door_when_the_stones_are_shuffled() {
        for song in [true, false] {
            for moat in [false, true] {
                let o: crate::door_gate::Opts = crate::door_gate::Opts { need: crate::door_gate::Need::Stones, song, only: false, open: false, moat };
                let mut d: crate::door_gate::Opts = o;
                assert!(!adjust(Age::Adult, &mut d, true), "{o:?}");
                assert_eq!(d, crate::door_gate::Opts { need: crate::door_gate::Need::Stones, song: true, only: false, open: false, moat }, "{o:?}");
            }
        }
    }

    #[test]
    fn an_adult_start_turns_a_classic_door_into_song_only_when_the_stones_are_not_shuffled() {
        for song in [true, false] {
            let o: crate::door_gate::Opts = crate::door_gate::Opts { need: crate::door_gate::Need::Stones, song, only: false, open: false, moat: false };
            let mut d: crate::door_gate::Opts = o;
            assert!(adjust(Age::Adult, &mut d, false), "{o:?}");
            assert_eq!(d, crate::door_gate::Opts { need: crate::door_gate::Need::Stones, song: true, only: true, open: false, moat: false }, "{o:?}");
        }
    }

    #[test]
    fn an_adult_start_turns_a_vanilla_door_into_song_only_even_when_the_stones_are_shuffled() {
        for song in [true, false] {
            for moat in [false, true] {
                let o: crate::door_gate::Opts = crate::door_gate::Opts { need: crate::door_gate::Need::Vanilla, song, only: false, open: false, moat };
                let mut d: crate::door_gate::Opts = o;
                assert!(adjust(Age::Adult, &mut d, true), "{o:?}");
                assert_eq!(d, crate::door_gate::Opts { need: crate::door_gate::Need::Vanilla, song: true, only: true, open: false, moat }, "{o:?}");
            }
        }
    }

    #[test]
    fn a_child_or_unsettled_start_leaves_every_door_alone_when_the_stones_are_shuffled() {
        let mut all: Vec<crate::door_gate::Opts> = closed();
        all.push(crate::door_gate::Opts { need: crate::door_gate::Need::Stones, song: true, only: true, open: false, moat: false });
        all.push(crate::door_gate::Opts { need: crate::door_gate::Need::Stones, song: true, only: false, open: true, moat: true });
        for age in [Age::Child, Age::Unsettled] {
            for o in &all {
                let mut d: crate::door_gate::Opts = *o;
                assert!(!adjust(age, &mut d, true), "{age:?} {o:?}");
                assert_eq!(d, *o, "{age:?}");
            }
        }
    }

    #[test]
    fn the_two_stones_errors_name_the_spiritual_stones() {
        assert!(STUCK_STONES.contains("Spiritual Stones"), "{STUCK_STONES}");
        assert!(STRANDED_STONES.contains("the Spiritual Stones"), "{STRANDED_STONES}");
        assert_ne!(STUCK_STONES, STUCK);
        assert_ne!(STRANDED_STONES, STRANDED);
    }

    fn shapes() -> Vec<(crate::door_gate::Opts, bool)> {
        let mut out: Vec<(crate::door_gate::Opts, bool)> = Vec::new();
        for need in [crate::door_gate::Need::Stones, crate::door_gate::Need::Vanilla] {
            for only in [false, true] {
                for song in [true, false] {
                    for moat in [false, true] {
                        let o: crate::door_gate::Opts = crate::door_gate::Opts { need, song, only, open: false, moat };
                        out.push((o, need == crate::door_gate::Need::Stones && !only));
                    }
                }
            }
        }
        out
    }

    #[test]
    fn stuck_names_the_stones_only_for_a_classic_stones_door() {
        let all: Vec<(crate::door_gate::Opts, bool)> = shapes();
        assert_eq!(all.iter().filter(|(_, s)| *s).count(), 4);
        for (o, s) in all {
            let want: &str = if s { STUCK_STONES } else { STUCK };
            assert_eq!(stuck(&o), want, "{o:?}");
        }
    }

    #[test]
    fn stranded_splits_fixed_and_unfilled_only_for_a_classic_stones_door() {
        for (o, s) in shapes() {
            let want: (&str, &str) = if s { (STRANDED_STONES, UNFILLED_STONES) } else { (STRANDED, STRANDED) };
            assert_eq!((stranded(&o, true), stranded(&o, false)), want, "{o:?}");
        }
    }

    #[test]
    fn the_stones_stuck_error_does_not_say_the_stones_are_out_of_reach() {
        let t: String = STUCK_STONES.to_lowercase();
        assert!(t.contains("adult start cannot open the door of time"), "{STUCK_STONES}");
        assert!(t.contains("set door of time to open"), "{STUCK_STONES}");
        for bad in ["reach", "unreachable", "out of reach", "cannot get", "cannot find"] {
            assert!(!t.contains(bad), "{bad}: {STUCK_STONES}");
        }
    }

    #[test]
    fn the_unfilled_stones_error_names_the_stones_and_suggests_another_seed() {
        assert!(UNFILLED_STONES.contains("Spiritual Stones"), "{UNFILLED_STONES}");
        assert!(UNFILLED_STONES.to_lowercase().contains("another seed"), "{UNFILLED_STONES}");
        let all: [&str; 5] = [STUCK, STRANDED, STUCK_STONES, STRANDED_STONES, UNFILLED_STONES];
        for (i, a) in all.iter().enumerate() {
            for b in all.iter().skip(i + 1) {
                assert_ne!(a, b);
            }
        }
    }


    #[test]
    fn a_fixed_age_settles_to_the_same_settings_for_any_seed() {
        for age in ["child", "adult"] {
            let s: Settings = with(age);
            for seed in ["0", "1", "abc", "63", ""] {
                assert_eq!(settle(&s, seed).unwrap(), s, "{age} {seed}");
            }
        }
    }

    #[test]
    fn a_random_age_settles_to_child_or_adult_and_keeps_every_other_setting() {
        let mut s: Settings = with("random");
        s.set("open_door_of_time", Value::Bool(true)).unwrap();
        for i in 0..16 {
            let seed: String = i.to_string();
            let out: Settings = settle(&s, &seed).unwrap();
            let age: String = out.text(SETTING).unwrap().to_string();
            assert!(age == "child" || age == "adult", "{seed}: {age}");
            let mut back: Settings = out.clone();
            back.set(SETTING, Value::s("random")).unwrap();
            assert_eq!(back, s, "{seed}");
        }
    }

    #[test]
    fn a_random_age_settles_the_same_way_for_the_same_seed() {
        let s: Settings = with("random");
        for seed in ["0", "7", "hello", "ABCDEF123"] {
            let a: Settings = settle(&s, seed).unwrap();
            let b: Settings = settle(&s, seed).unwrap();
            assert_eq!(a.text(SETTING).unwrap(), b.text(SETTING).unwrap(), "{seed}");
            assert_ne!(a.text(SETTING).unwrap(), "random", "{seed}");
        }
    }

    #[test]
    fn a_random_age_picks_both_ages_often_over_sixty_four_seeds() {
        let s: Settings = with("random");
        let mut child: usize = 0;
        let mut adult: usize = 0;
        for i in 0..64 {
            let out: Settings = settle(&s, &i.to_string()).unwrap();
            match out.text(SETTING).unwrap() {
                "child" => child += 1,
                "adult" => adult += 1,
                v => panic!("{i}: {v}"),
            }
        }
        assert!(child >= 16, "child {child} adult {adult}");
        assert!(adult >= 16, "child {child} adult {adult}");
    }

    fn wooded(age: &str, forest: &str) -> Settings {
        let mut s: Settings = with(age);
        s.set("open_forest", Value::s(forest)).unwrap();
        s
    }

    #[test]
    fn open_forest_opens_a_closed_forest_for_an_adult_and_changes_nothing_else() {
        let s: Settings = wooded("adult", "closed");
        let got: Option<Settings> = open_forest(&s).unwrap();
        let want: Settings = wooded("adult", "open");
        assert_eq!(got, Some(want));
    }

    #[test]
    fn open_forest_leaves_an_open_forest_and_every_child_or_random_start_alone() {
        let mut cases: Vec<(&str, &str)> = vec![("adult", "open")];
        for age in ["child", "random"] {
            for forest in ["closed", "open"] {
                cases.push((age, forest));
            }
        }
        for (age, forest) in cases {
            let got: Option<Settings> = open_forest(&wooded(age, forest)).unwrap();
            assert_eq!(got, None, "{age} {forest}");
        }
    }

    #[test]
    fn the_adult_ops_write_the_first_draw_state_sword_medal_and_temple_warp() {
        let o: Ops = ops(&["Item_Medal_Light".to_string()], false, false, crate::qol::navi_return::HOME_ADULT);
        for n in crate::story_skip::DRAW_FLAGS {
            assert!(o.flags.contains(&(n.to_string(), true)), "{n}");
        }
        assert!(o.flags.contains(&("HavePlayedEvent.Dm_Kokiri_0000".to_string(), true)));
        assert!(o.flags.contains(&("HavePlayedEvent.Dm_Kokiri_0030".to_string(), true)));
        assert!(o.flags.contains(&("Sequence_IsChildhood".to_string(), false)));
        assert_eq!(
            o.steps,
            vec![
                pair("SageOfLight", "Ready"),
                pair("SageOfLight", "Complete"),
                pair("AllSage", "Ready"),
                pair("AllSage", "Step01"),
                pair("SageOfForest", "Ready"),
                pair("SageOfForest", "Step01"),
            ]
        );
        assert_eq!(o.enums, vec![pair("Step_SageOfLight", "Complete"), pair("Step_AllSage", "Step01"), pair("Step_SageOfForest", "Step01")]);
        assert_eq!(o.strs, vec![pair("PlayerStatus.EquipWeapon", "Weapon_Sword_Master")]);
        assert_eq!(o.items, vec!["Weapon_Sword_Master".to_string(), "Item_Medal_Light".to_string()]);
        let home: (String, String) = pair(crate::qol::navi_return::HOME_ADULT.0, crate::qol::navi_return::HOME_ADULT.1);
        assert_eq!(home, pair("Market_Adult", "LightPrelude"));
        assert_eq!(o.warp, Some(home));
    }

    #[test]
    fn the_adult_ops_send_a_rolled_start_to_its_place_and_change_nothing_else() {
        let rolled: Ops = ops(&[], false, false, ("KakarikoVillage_Adult", "KakarikoVillage_Entrance"));
        let temple: Ops = ops(&[], false, false, crate::qol::navi_return::HOME_ADULT);
        assert_eq!(rolled.warp, Some(pair("KakarikoVillage_Adult", "KakarikoVillage_Entrance")));
        assert_eq!(Ops { warp: temple.warp.clone(), ..rolled }, temple);
    }

    #[test]
    fn the_adult_ops_keep_the_door_of_time_and_era_change_untouched() {
        let o: Ops = ops(&[], false, false, crate::qol::navi_return::HOME_ADULT);
        assert!(!o.flags.is_empty() && !o.steps.is_empty() && !o.enums.is_empty() && !o.strs.is_empty());
        let bad = |n: &str| n.contains("DoorOfTime") || n.contains("AnotherEra");
        for (n, _) in &o.flags {
            assert!(!bad(n), "{n}");
        }
        for (a, b) in o.steps.iter().chain(o.enums.iter()).chain(o.strs.iter()) {
            assert!(!bad(a) && !bad(b), "{a} {b}");
        }
    }

    #[test]
    fn every_adult_flag_and_enum_is_a_known_game_data_name() {
        let rows: &str = include_str!("../../../data/flags.json");
        let o: Ops = ops(&["Item_Medal_Light".to_string()], false, false, crate::qol::navi_return::HOME_ADULT);
        let names: Vec<&String> = o.flags.iter().map(|(n, _)| n).chain(o.enums.iter().map(|(n, _)| n)).collect();
        assert!(!names.is_empty());
        for n in names {
            assert!(rows.contains(&format!("\"name\":\"{n}\"")), "{n} is not in flags.json");
        }
    }

    fn equip(o: &Ops) -> Vec<String> {
        o.strs.iter().filter(|(k, _)| k == "PlayerStatus.EquipWeapon").map(|(_, v)| v.clone()).collect()
    }

    fn swords(o: &Ops) -> usize {
        o.items.iter().filter(|i| i.as_str() == "Weapon_Sword_Master").count()
    }

    #[test]
    fn the_adult_ops_without_the_sword_shuffle_give_and_equip_the_master_sword_whether_found_or_not() {
        let a: Ops = ops(&[], false, false, crate::qol::navi_return::HOME_ADULT);
        let b: Ops = ops(&[], false, true, crate::qol::navi_return::HOME_ADULT);
        assert_eq!(a, b);
        assert_eq!(a.items, vec!["Weapon_Sword_Master".to_string()]);
        assert_eq!(a.strs, vec![pair("PlayerStatus.EquipWeapon", "Weapon_Sword_Master")]);
    }

    #[test]
    fn the_adult_ops_with_the_sword_shuffled_and_not_found_give_no_sword_and_equip_nothing() {
        let o: Ops = ops(&[], true, false, crate::qol::navi_return::HOME_ADULT);
        let base: Ops = ops(&[], false, false, crate::qol::navi_return::HOME_ADULT);
        assert_eq!(swords(&o), 0, "{:?}", o.items);
        assert_eq!(equip(&o), vec![String::new()]);
        assert_eq!(o.flags, base.flags);
        assert_eq!(o.steps, base.steps);
        assert_eq!(o.enums, base.enums);
        assert_eq!(o.warp, base.warp);
        assert_eq!(o.warp, Some(pair("Market_Adult", "LightPrelude")));
    }

    #[test]
    fn the_adult_ops_with_the_sword_shuffled_and_found_give_no_extra_sword_but_equip_it() {
        let o: Ops = ops(&[], true, true, crate::qol::navi_return::HOME_ADULT);
        assert_eq!(swords(&o), 0, "{:?}", o.items);
        assert_eq!(equip(&o), vec!["Weapon_Sword_Master".to_string()]);
    }

    #[test]
    fn the_adult_ops_with_the_sword_shuffled_keep_rauru_item() {
        let o: Ops = ops(&["Item_Medal_Light".to_string()], true, false, crate::qol::navi_return::HOME_ADULT);
        assert_eq!(o.items, vec!["Item_Medal_Light".to_string()]);
        assert_eq!(equip(&o), vec![String::new()]);
    }

    #[test]
    fn the_quests_the_adult_start_readies_have_no_dependency_in_the_game() {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped the quest table check, no romfs at {}", p.display());
            return;
        }
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&p).unwrap();
        let raw: Vec<u8> = rf.read_zs(crate::start_state::QUEST_TABLE).unwrap();
        let y: crate::byml::Byml = crate::byml::Byml::parse(&raw).unwrap();
        let rows: &[crate::byml::Node] = y.root.as_arr().unwrap();
        let mut deps: Vec<(String, String)> = Vec::new();
        for q in ["SageOfLight", "AllSage", "SageOfForest"] {
            let id: String = format!("Work/Challenge/{q}.game__challenge__Challenge.gyml");
            let row: &crate::byml::Node = rows.iter().find(|r| r.get("__RowId").and_then(|v| v.as_str()) == Some(id.as_str())).unwrap_or_else(|| panic!("no row {id}"));
            let dep: String = match row.get("DependFlagName") {
                None => String::new(),
                Some(crate::byml::Node::Str(s)) => s.clone(),
                Some(v) => panic!("{q} DependFlagName is not text: {v:?}"),
            };
            eprintln!("{q} DependFlagName={dep:?}");
            deps.push(pair(q, &dep));
        }
        assert_eq!(deps, vec![pair("SageOfLight", ""), pair("AllSage", ""), pair("SageOfForest", "")]);
    }
}
