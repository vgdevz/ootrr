use crate::bfevfl::idx;
use crate::bfevfl::{Bf, Case, Cont, Event, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::error::{Error, Res};
use crate::romfs::Romfs;
use crate::staging::Out;
use crate::start_state::{query_slot, slot};
use crate::story_skip::SceneGive;

pub mod item;

pub const SETTING: &str = "shuffle_master_sword";
pub const NUM: u16 = 213;
pub const LOC: &str = "ToT Master Sword";
pub const ITEM: &str = "Master Sword";
pub const SWORD: &str = "Weapon_Sword_Master";
pub const GOT: &str = "IsGet.Weapon_Sword_Master";
pub const ONCE: &str = "HavePlayedEvent.Dm_StaffCredit_0022";
pub const DRAW_ENTRY: &str = "DoorOfTime_Draw";
pub const TO_ADULT: &str = "Market_Child_Field_ChildToAdult";
pub const SWAP: &str = "ReplaceEquipmentForEraChange";
pub const ARRIVALS: [&str; 2] = ["Dm_TimeTemple_0085", "Dm_TimeTemple_0088"];
pub const GRANTS: [&str; 3] = ["AllSage", "Dm_SY_BancChangeArrive", "Dm_TimeTemple_0070"];
pub const FIELD_FLOW: &str = "Dm_FinalBattle_0010";
pub const FIELD_ENTRY: &str = "PlayerAddPouchAndEquip";
pub const DELETE: &str = "FinalBattleField_ShouldDeleteMasterSword";
pub const GANON_FLOW: &str = "Defeat_Ganon";
pub const DIE_ENTRY: &str = "InsideGanonCastle_Dungeon_BossDie_2";
pub const EQUIP: &str = "PlayerStatus.EquipWeapon";
pub const PEDESTAL_MAP: &str = "Banc/Market/Market_Child_Dynamic.bcett.byml.zs";
pub const PEDESTAL_SWORD: u64 = 17782082896185345906;
pub const PEDESTAL_ACTOR: &str = "Land_HrlCity_MasterSword";
const PREFIX: &str = "OOTRRMasterSword";
const NONE: u16 = 0xFFFF;
const DATA: &str = "GameDataActor";
const POUCH: &str = "PouchSystemActor";
const ADD: &str = "PouchSystemActor.EventTriggerAddOrRemovePouchContent";

pub const NOTE: &str = "Master Sword Shuffle: the Master Sword is in the item pool. The first child draw of the pedestal gives the item placed on ToT Master Sword once and no sword, and every draw still sends Link through time. Adult Link holds no sword after the age change unless the Master Sword is in his pouch. In the Ganon fight the sword stuck in the ground is gone and nothing hands it over, and Ganon's final blow only plays when Link has found the Master Sword. The logic counts an adult as armed with the Master Sword or the Biggoron Sword, and with the Megaton Hammer, Bombs, Bow or Din's Fire only where the rules name them. Untested in game.";

pub fn is(name: &str) -> bool {
    name == LOC
}

fn item(k: &str, v: Val) -> (String, Val) {
    (k.to_string(), v)
}

fn flow_mut<'a>(b: &'a mut Bf, name: &str) -> Res<&'a mut Flow> {
    b.flows.iter_mut().find(|f| f.name == name).ok_or_else(|| Error::Msg(format!("master sword: no flow {name}")))
}

fn guard(f: &Flow) -> Res<()> {
    if f.events.iter().any(|e| e.name.starts_with(PREFIX)) {
        return Err(Error::Msg(format!("master sword: {} was already patched", f.name)));
    }
    Ok(())
}

fn entry_of(f: &Flow, name: &str) -> Res<usize> {
    f.entries.iter().position(|e| e.name == name).ok_or_else(|| Error::Msg(format!("master sword: {} has no entry {name}, the game files differ", f.name)))
}

fn action(f: &Flow, i: usize) -> Option<String> {
    let Kind::Action { actor, act, .. } = &f.events[i].kind else {
        return None;
    };
    let a = f.actors.get(*actor as usize)?;
    Some(format!("{}.{}", a.name, a.actions.get(*act as usize)?))
}

fn text<'a>(e: &'a Event, k: &str) -> Option<&'a str> {
    match e.kind.params()?.get(k)? {
        Val::Str(s) => Some(s.as_str()),
        _ => None,
    }
}

fn ask_bool(f: &mut Flow, name: &str, yes: u16, no: u16) -> Res<u16> {
    let (a, q): (u16, u16) = query_slot(f, DATA, "EventQueryIsGameDataBool")?;
    let cases: Vec<Case> = [(0, yes), (1, no)].into_iter().filter(|c| c.1 != NONE).map(|(val, ev)| Case { val, ev }).collect();
    f.push_as(PREFIX, Kind::Switch { actor: a, query: q, cases, params: Some(Cont { items: vec![item("GameDataName", Val::Str(name.to_string())), item("Index", Val::Int(-1))] }) })
}

fn set_true(f: &mut Flow, name: &str, next: u16) -> Res<u16> {
    let (a, x): (u16, u16) = slot(f, DATA, "EventTriggerSetGameDataBool")?;
    f.push_as(PREFIX, Kind::Action { next, actor: a, act: x, params: Some(Cont { items: vec![item("Index", Val::Int(-1)), item("GameDataName", Val::Str(name.to_string())), item("Value", Val::Bool(1))] }) })
}

pub fn patch_draw(b: &mut Bf, g: &SceneGive) -> Res<()> {
    let f: &mut Flow = flow_mut(b, crate::story_skip::DOOR_FLOW)?;
    guard(f)?;
    let adds: Vec<usize> = (0..f.events.len()).filter(|&i| action(f, i).as_deref() == Some(ADD) && text(&f.events[i], "Actor") == Some(SWORD)).collect();
    if adds.is_empty() {
        return Err(Error::Format("master sword: the draw no longer adds the Master Sword, the game files differ"));
    }
    let (wa, wx): (u16, u16) = slot(f, "EventSystemActor", "EventWait")?;
    for i in adds {
        let Kind::Action { next, .. } = f.events[i].kind else { unreachable!() };
        f.events[i].kind = Kind::Action { next, actor: wa, act: wx, params: Some(Cont { items: vec![item("Frames", Val::Int(1)), item("IsWaitEnd", Val::Bool(1))] }) };
    }
    let e: usize = entry_of(f, DRAW_ENTRY)?;
    let old: u16 = f.entries[e].main;
    let give: u16 = crate::story_skip::give_item(f, &format!("{PREFIX}Give"), g, old, &[DRAW_ENTRY])?;
    let mark: u16 = set_true(f, ONCE, give)?;
    let ask: u16 = ask_bool(f, ONCE, old, mark)?;
    f.entries[e].main = ask;
    Ok(())
}

pub fn patch_era(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = flow_mut(b, TO_ADULT)?;
    guard(f)?;
    let swaps: Vec<usize> = (0..f.events.len()).filter(|&i| matches!(&f.events[i].kind, Kind::Sub { entry, .. } if entry == SWAP)).collect();
    let [at] = swaps.as_slice() else {
        return Err(Error::Msg(format!("master sword: expected one {SWAP} call in {TO_ADULT}, found {}", swaps.len())));
    };
    let at: usize = *at;
    let Kind::Sub { next: old, .. } = f.events[at].kind else { unreachable!() };
    let (da, dq): (u16, u16) = query_slot(f, DATA, "EventQueryIsGameDataString64")?;
    let (sa, sx): (u16, u16) = slot(f, DATA, "EventTriggerSetGameDataString64")?;
    let (pa, pq): (u16, u16) = query_slot(f, POUCH, "EventQueryIsExistInPouch")?;
    let bare: u16 = f.push_as(PREFIX, Kind::Action { next: old, actor: sa, act: sx, params: Some(Cont { items: vec![item("GameDataName", Val::Str(EQUIP.to_string())), item("Value", Val::Str(String::new())), item("Index", Val::Int(-1))] }) })?;
    let owned: u16 = f.push_as(PREFIX, Kind::Switch { actor: pa, query: pq, cases: vec![Case { val: 0, ev: old }, Case { val: 1, ev: bare }], params: Some(Cont { items: vec![item("Actor", Val::Str(SWORD.to_string())), item("Num", Val::Int(1))] }) })?;
    let held: u16 = f.push_as(PREFIX, Kind::Switch { actor: da, query: dq, cases: vec![Case { val: 0, ev: owned }, Case { val: 1, ev: old }], params: Some(Cont { items: vec![item("GameDataName", Val::Str(EQUIP.to_string())), item("Value", Val::Str(SWORD.to_string())), item("Index", Val::Int(-1))] }) })?;
    // The swap's weapon copy is a queued write: read in the same frame, the check saw the child's
    // weapon and left an unfound Master Sword in the adult's hand. Wait a frame first, as the Song
    // of Time swap does (sot_swap::weapon).
    let (wa, wx): (u16, u16) = slot(f, "EventSystemActor", "EventWait")?;
    let wait: u16 = f.push_as(PREFIX, Kind::Action { next: held, actor: wa, act: wx, params: Some(Cont { items: vec![item("Frames", Val::Int(1)), item("IsWaitEnd", Val::Bool(1))] }) })?;
    if let Kind::Sub { next, .. } = &mut f.events[at].kind {
        *next = wait;
    }
    Ok(())
}

fn knock_away(f: &mut Flow, then: u16) -> Res<u16> {
    let (da, dx): (u16, u16) = slot(f, DATA, "EventTriggerSetGameDataBool")?;
    let clear: u16 = f.push_as(PREFIX, Kind::Action { next: then, actor: da, act: dx, params: Some(Cont { items: vec![item("Index", Val::Int(-1)), item("GameDataName", Val::Str(GOT.to_string())), item("Value", Val::Bool(0))] }) })?;
    let (ra, rx): (u16, u16) = slot(f, POUCH, "EventTriggerRemoveWeaponKeepSheath")?;
    let take: u16 = f.push_as(PREFIX, Kind::Action { next: clear, actor: ra, act: rx, params: Some(Cont { items: vec![item("Actor", Val::Str(SWORD.to_string()))] }) })?;
    let (aa, ax): (u16, u16) = slot(f, POUCH, "EventTriggerAddOrRemovePouchContent")?;
    let hand: u16 = f.push_as(
        PREFIX,
        Kind::Action {
            next: take,
            actor: aa,
            act: ax,
            params: Some(Cont {
                items: vec![
                    item("Actor", Val::Str(SWORD.to_string())),
                    item("Num", Val::Int(1)),
                    item("IsEquipDIrect", Val::Bool(1)),
                    item("IsGetEvent", Val::Bool(0)),
                    item("IsSetMessageTargetActorName", Val::Bool(0)),
                ],
            }),
        },
    )?;
    ask_bool(f, GOT, then, hand)
}

fn repoint(k: &mut Kind, from: u16, to: u16) {
    match k {
        Kind::Action { next, .. } | Kind::Sub { next, .. } | Kind::Join { next } if *next == from => *next = to,
        Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => {
            for c in cases.iter_mut().filter(|c| c.ev == from) {
                c.ev = to;
            }
        }
        Kind::Fork { forks, .. } => {
            for x in forks.iter_mut().filter(|x| **x == from) {
                *x = to;
            }
        }
        _ => {}
    }
}

fn past_wait(f: &Flow, at: u16) -> u16 {
    let Some(e) = f.events.get(at as usize) else { return at };
    let Kind::Switch { actor, query, cases, .. } = &e.kind else { return at };
    let asks: bool = f.actors.get(*actor as usize).is_some_and(|a| a.name == "Player_Event" && a.queries.get(*query as usize).map(|q| q.as_str()) == Some("EventQueryPlayerIsEquipWeapon"));
    if !asks || text(e, "ArmorName") != Some(SWORD) {
        return at;
    }
    let Some(held) = cases.iter().find(|c| c.val == 0).map(|c| c.ev) else { return at };
    match (&f.events.get(held as usize).map(|x| &x.kind), action(f, held as usize).as_deref()) {
        (Some(Kind::Action { next, .. }), Some("PouchSystemActor.EventTriggerRemoveWeaponKeepSheath")) => *next,
        _ => held,
    }
}

fn asks_held(f: &Flow, at: u16) -> bool {
    let Some(e) = f.events.get(at as usize) else { return false };
    let Kind::Switch { actor, query, .. } = &e.kind else { return false };
    let Some(a) = f.actors.get(*actor as usize) else { return false };
    a.name == "Player_Event" && a.queries.get(*query as usize).map(|q| q.as_str()) == Some("EventQueryPlayerIsEquipWeapon") && text(e, "ArmorName") == Some(SWORD)
}

fn give_span(f: &Flow, at: u16, after: u16) -> Res<(u16, u16)> {
    for (i, e) in f.events.iter().enumerate() {
        let Kind::Fork { join, forks } = &e.kind else { continue };
        if !forks.contains(&at) || !forks.iter().any(|&b| asks_held(f, b)) {
            continue;
        }
        if forks.iter().any(|&b| b != at && !asks_held(f, b)) {
            return Err(Error::Msg(format!("master sword: {} does something else while it hands Link the Master Sword, the game files differ", f.name)));
        }
        let Some(Kind::Join { next }) = f.events.get(*join as usize).map(|x| &x.kind) else {
            return Err(Error::Msg(format!("master sword: {} has a fork with no join, the game files differ", f.name)));
        };
        return Ok((idx(i)?, *next));
    }
    Ok((at, after))
}

fn guard_grants(f: &mut Flow) -> Res<usize> {
    let gives: Vec<usize> = (0..f.events.len())
        .filter(|&i| {
            matches!(action(f, i).as_deref(), Some("Player_Event.EventTriggerPlayerRequestCreateDynamicEquipmentNoRelationPouch" | "Player_Event.EventTriggerEquipmentUserRequestCreateStaticEquipment"))
                && text(&f.events[i], "EquipmentActorName") == Some(SWORD)
        })
        .collect();
    for &i in &gives {
        let at: u16 = idx(i)?;
        let Kind::Action { next: after, .. } = f.events[i].kind else { unreachable!() };
        let after: u16 = past_wait(f, after);
        let (at, after): (u16, u16) = give_span(f, at, after)?;
        let ask: u16 = ask_bool(f, GOT, at, after)?;
        let last: usize = f.events.len() - 1;
        for j in 0..last {
            repoint(&mut f.events[j].kind, at, ask);
        }
        for e in f.entries.iter_mut().filter(|e| e.main == at) {
            e.main = ask;
        }
    }
    Ok(gives.len())
}

pub fn patch_grants(b: &mut Bf, name: &str) -> Res<()> {
    let f: &mut Flow = flow_mut(b, name)?;
    guard(f)?;
    guard_grants(f)?;
    Ok(())
}

pub fn patch_scene(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = b.flows.first_mut().ok_or(Error::Format("master sword: the arrival scene has no flow"))?;
    guard(f)?;
    if guard_grants(f)? == 0 {
        return Err(Error::Msg(format!("master sword: {} no longer hands Link the Master Sword, the game files differ", f.name)));
    }
    let tails: Vec<usize> = (0..f.events.len())
        .filter(|&i| action(f, i).as_deref() == Some("Player_Event.EventTriggerPlayerSetTimerInvalidDoAction") && matches!(f.events[i].kind, Kind::Action { next: NONE, .. }))
        .collect();
    if tails.is_empty() {
        return Err(Error::Msg(format!("master sword: {} no longer ends by giving Link back control, the game files differ", f.name)));
    }
    let end: u16 = knock_away(f, NONE)?;
    for i in tails {
        if let Kind::Action { next, .. } = &mut f.events[i].kind {
            *next = end;
        }
    }
    Ok(())
}

pub fn patch_field(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = flow_mut(b, FIELD_FLOW)?;
    guard(f)?;
    let e: usize = entry_of(f, FIELD_ENTRY)?;
    let old: u16 = f.entries[e].main;
    if action(f, old as usize).as_deref() != Some("GameDataActor.EventTriggerSetGameDataBool") || text(&f.events[old as usize], "GameDataName") != Some(DELETE) {
        return Err(Error::Format("master sword: the Ganon fight's sword hand over no longer starts by deleting the sword in the ground"));
    }
    let gone: u16 = set_true(f, DELETE, NONE)?;
    let ask: u16 = ask_bool(f, GOT, old, gone)?;
    f.entries[e].main = ask;
    Ok(())
}

pub fn patch_ganon(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = flow_mut(b, GANON_FLOW)?;
    guard(f)?;
    let e: usize = entry_of(f, DIE_ENTRY)?;
    let old: u16 = f.entries[e].main;
    let ask: u16 = ask_bool(f, GOT, old, NONE)?;
    f.entries[e].main = ask;
    if guard_grants(f)? == 0 {
        return Err(Error::Format("master sword: Defeat_Ganon no longer hands Link the Master Sword, the game files differ"));
    }
    Ok(())
}

pub fn hide(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let list: &mut Vec<Node> = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).ok_or(Error::Format("master sword: the child Temple of Time map has no actors"))?;
    let sword: &mut Node = list
        .iter_mut()
        .find(|a| crate::placement::hash_of(a) == Some(PEDESTAL_SWORD))
        .ok_or(Error::Format("master sword: the sword in the pedestal is gone from the child Temple of Time map, the game files differ"))?;
    if sword.get("Gyaml").and_then(|g| g.as_str()) != Some(PEDESTAL_ACTOR) {
        return Err(Error::Format("master sword: the sword in the pedestal is another actor now, the game files differ"));
    }
    sword.set(
        "Presence",
        Node::Map(vec![
            ("FlagName".to_string(), Node::Str(crate::always::NAME.to_string())),
            ("IsCheckLazy".to_string(), Node::Bool(false)),
            ("IsNegation".to_string(), Node::Bool(true)),
        ]),
    );
    y.write()
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &std::path::Path, g: &SceneGive) -> Res<()> {
    crate::story_skip::stage_late(rf, late, work, crate::story_skip::DOOR_FLOW, |b| patch_draw(b, g))?;
    crate::story_skip::stage_late(rf, late, work, TO_ADULT, patch_era)?;
    for s in ARRIVALS {
        crate::story_skip::stage_late(rf, late, work, s, patch_scene)?;
    }
    for s in GRANTS {
        crate::story_skip::stage_late(rf, late, work, s, |b| patch_grants(b, s))?;
    }
    crate::story_skip::stage_late(rf, late, work, FIELD_FLOW, patch_field)?;
    crate::story_skip::stage_late(rf, late, work, GANON_FLOW, patch_ganon)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bfevfl::{Actor, Entry};

    const WAIT_SCENES: [&str; 2] = ["Dm_TimeTemple_0070", "Dm_TimeTemple_0088"];

    fn actor(n: &str, acts: &[&str], qs: &[&str]) -> Actor {
        Actor {
            name: n.to_string(),
            sub: String::new(),
            arg: String::new(),
            actions: acts.iter().map(|s| s.to_string()).collect(),
            queries: qs.iter().map(|s| s.to_string()).collect(),
            params: Some(Cont { items: vec![("EventMemberCreateMethod".to_string(), Val::Int(0))] }),
            ep: 0xFFFF,
            cut: 1,
        }
    }

    fn params(k: &str) -> Option<Cont> {
        Some(Cont { items: vec![item(k, Val::Str(SWORD.to_string()))] })
    }

    fn held(cases: Vec<Case>) -> Kind {
        Kind::Switch { actor: 0, query: 0, cases, params: params("ArmorName") }
    }

    fn scene(extra: Option<u16>) -> Flow {
        let kinds: Vec<Kind> = vec![
            held(vec![Case { val: 0, ev: 5 }, Case { val: 1, ev: 1 }]),
            Kind::Fork { join: 4, forks: [2, 3].into_iter().chain(extra).collect() },
            Kind::Action { next: NONE, actor: 0, act: 0, params: params("EquipmentActorName") },
            held(vec![Case { val: 1, ev: 6 }]),
            Kind::Join { next: 5 },
            Kind::Action { next: NONE, actor: 1, act: 0, params: None },
            Kind::Action { next: 3, actor: 1, act: 0, params: None },
            Kind::Action { next: NONE, actor: 1, act: 0, params: None },
        ];
        Flow {
            name: "Scene".to_string(),
            actors: vec![
                actor("Player_Event", &["EventTriggerEquipmentUserRequestCreateStaticEquipment"], &["EventQueryPlayerIsEquipWeapon"]),
                actor("EventSystemActor", &["EventWait"], &[]),
                actor(DATA, &["EventTriggerSetGameDataBool"], &["EventQueryIsGameDataBool"]),
            ],
            events: kinds.into_iter().enumerate().map(|(i, kind)| Event { name: format!("E{i}"), kind }).collect(),
            entries: vec![Entry { name: "Scene".to_string(), subs: Vec::new(), vars: Vec::new(), main: 0, pad: 0 }],
        }
    }

    fn nexts(f: &Flow, i: usize, got: bool) -> Vec<u16> {
        let pick = |cases: &[Case], val: u32| cases.iter().filter(|c| c.val == val).map(|c| c.ev).collect::<Vec<u16>>();
        match &f.events[i].kind {
            Kind::Action { next, .. } | Kind::Sub { next, .. } | Kind::Join { next } => vec![*next],
            Kind::Switch { cases, .. } if text(&f.events[i], "GameDataName") == Some(GOT) => pick(cases, u32::from(!got)),
            Kind::Switch { cases, .. } if asks_held(f, i as u16) => pick(cases, 1),
            Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => cases.iter().map(|c| c.ev).collect(),
            Kind::Fork { join, forks } => forks.iter().copied().chain([*join]).collect(),
            Kind::Label { .. } => Vec::new(),
        }
    }

    fn reach(f: &Flow, from: &[u16], got: bool) -> Vec<usize> {
        let mut seen: Vec<bool> = vec![false; f.events.len()];
        let mut todo: Vec<u16> = from.to_vec();
        while let Some(i) = todo.pop() {
            let i: usize = i as usize;
            if i < seen.len() && !seen[i] {
                seen[i] = true;
                todo.extend(nexts(f, i, got));
            }
        }
        (0..seen.len()).filter(|&i| seen[i]).collect()
    }

    fn stuck_waits(f: &Flow, got: bool) -> usize {
        let mains: Vec<u16> = f.entries.iter().map(|e| e.main).collect();
        reach(f, &mains, got).into_iter().filter(|&i| asks_held(f, i as u16) && reach(f, &nexts(f, i, got), got).contains(&i)).count()
    }

    fn gives(f: &Flow) -> Vec<usize> {
        (0..f.events.len()).filter(|&i| text(&f.events[i], "EquipmentActorName") == Some(SWORD)).collect()
    }

    #[test]
    fn a_scene_never_waits_for_a_sword_that_link_is_not_given() {
        let mut f: Flow = scene(None);
        assert_eq!(stuck_waits(&f, false), 1);
        assert_eq!(guard_grants(&mut f).unwrap(), 1);
        assert_eq!(stuck_waits(&f, false), 0);
        assert_eq!(stuck_waits(&f, true), 1);
        assert!(reach(&f, &[0], false).contains(&5));
        assert!(!reach(&f, &[0], false).contains(&2));
        assert!(reach(&f, &[0], true).contains(&2));
    }

    #[test]
    fn the_note_names_the_biggoron_sword_and_keeps_the_ganon_blow_line() {
        let t: &str = NOTE;
        assert!(t.contains("Biggoron Sword"), "{t}");
        assert!(t.contains("only plays when Link has found the Master Sword"), "{t}");
        assert!(t.ends_with("Untested in game."), "{t}");
    }

    #[test]
    fn a_fork_that_does_more_than_hand_over_the_sword_is_refused() {
        assert!(guard_grants(&mut scene(Some(7))).is_err());
    }

    fn patched(rf: &mut Romfs, name: &str) -> (Flow, Flow) {
        let mut b: Bf = Bf::parse(&rf.read_zs(&format!("Event/EventFlow/{name}.bfevfl.zs")).unwrap()).unwrap();
        let old: Flow = b.flows[0].clone();
        if ARRIVALS.contains(&name) {
            patch_scene(&mut b).unwrap();
        } else {
            patch_grants(&mut b, name).unwrap();
        }
        (old, b.flows.remove(0))
    }

    #[test]
    fn the_era_check_reads_the_weapon_a_frame_after_the_swap() {
        let Some(root) = ootrr_game::test_romfs::env_os() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(std::path::Path::new(&root)).unwrap();
        let mut b: Bf = Bf::parse(&rf.read_zs(&format!("Event/EventFlow/{TO_ADULT}.bfevfl.zs")).unwrap()).unwrap();
        patch_era(&mut b).unwrap();
        let f: &Flow = &b.flows[0];
        let Some(Kind::Sub { next: wait, .. }) = f.events.iter().map(|e| &e.kind).find(|k| matches!(k, Kind::Sub { entry, .. } if entry == SWAP)) else { panic!("no era swap") };
        assert_eq!(action(f, usize::from(*wait)).as_deref(), Some("EventSystemActor.EventWait"));
        assert_eq!(f.events[usize::from(*wait)].kind.params().and_then(|c| c.get("Frames")), Some(&Val::Int(1)));
        let Kind::Action { next: held, .. } = f.events[usize::from(*wait)].kind else { unreachable!() };
        assert_eq!(text(&f.events[usize::from(held)], "GameDataName"), Some(EQUIP));
        assert_eq!(text(&f.events[usize::from(held)], "Value"), Some(SWORD));
        let out: Vec<u8> = b.write().unwrap();
        assert_eq!(Bf::parse(&out).unwrap(), b);
    }

    #[test]
    fn no_time_travel_scene_waits_for_the_sword_without_it() {
        let Some(root) = ootrr_game::test_romfs::env_os() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(std::path::Path::new(&root)).unwrap();
        for name in ARRIVALS.into_iter().chain(GRANTS) {
            let (old, f): (Flow, Flow) = patched(&mut rf, name);
            let waits: usize = usize::from(WAIT_SCENES.contains(&name));
            assert_eq!(stuck_waits(&old, false), waits, "{name}");
            assert_eq!(stuck_waits(&f, false), 0, "{name}");
            assert_eq!(stuck_waits(&f, true), waits, "{name}");
            let mains: Vec<u16> = f.entries.iter().map(|e| e.main).collect();
            let without: Vec<usize> = reach(&f, &mains, false);
            let with: Vec<usize> = reach(&f, &mains, true);
            let all: Vec<usize> = reach(&old, &mains, true);
            assert!(gives(&f).iter().all(|i| !without.contains(i)), "{name}");
            assert!(gives(&f).iter().all(|i| with.contains(i) == all.contains(i)), "{name}");
        }
    }
}
