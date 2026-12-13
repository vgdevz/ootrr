use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Case, Cont, Flow, Kind, Val};
use crate::dungeon_credit::{action_slot, push, query_slot, set_bool, HOLDER, SET};
use crate::ainb::Ainb;
use crate::byml::{Byml, Node};
use crate::error::{Error, Res};
use crate::placement::hash_of;
use crate::romfs::Romfs;
use crate::slice::data::Data;
use crate::slice::place_rules::Spot;
use crate::slice::stages::Ctx;
use crate::staging::Out;

pub const SALESMAN: &str = "Market Treasure Chest Game Salesman";

pub const KEY_ITEM: &str = "Small Key (Treasure Chest Game)";

pub const KEY_KIND: &str = "TCGSmallKey";

pub const RING_KIND: &str = "TCGSmallKeyRing";

pub const KEY_ACTOR: &str = "Obj_MiniGame_SmallKey";

pub const NOTE: &str = "The Treasure Chest Game keys are shuffled. A key can sit in a chest, in a shop, at a scrub or Medigoron, in a pot or on the ground. Each key found opens one more door of the game for good, in order from the entrance. The first paid game gives the salesman's item once. A key found inside the game opens its door the next time you enter. With a keyring, one item opens all six doors. Untested in the game.";

pub const ROOMS: [u64; 10] = [
    1775586642693927992,
    7390716194495618474,
    5350594583391365806,
    12114077686306649660,
    12763522142548402103,
    9591654059707200528,
    6478285350658826847,
    13633455645485504369,
    18239509117326156183,
    15659683110284072977,
];

pub const BARRED: [&str; 7] = ["SmallKey", "BossKey", "GanonBossKey", "Map", "Compass", "HideoutSmallKey", "Song"];

pub fn is_room(name: &str) -> bool {
    name.starts_with("Market Treasure Chest Game Room ")
}

pub fn opens(on: bool, name: &str) -> bool {
    on && (is_room(name) || name == SALESMAN)
}

pub fn active(d: &Data) -> bool {
    ROOMS.iter().all(|h| d.events.strip.contains(h))
}

pub fn with(mut d: Data, on: bool) -> Data {
    if on {
        d.events.strip.extend(ROOMS);
    }
    d
}

fn windowless(name: &str) -> bool {
    crate::start_state::KAKARIKO_LOCATIONS.contains(&name)
}

pub fn once(d: &Data, name: &str) -> bool {
    if crate::slice::copies::copies(d, name) < 2 {
        return true;
    }
    !d.pots.has(name) && d.cat.by_name(name).is_some_and(|l| crate::slice::copies::plan(l).is_some())
}

pub fn rule(s: &Spot) -> Option<bool> {
    if !s.p.tcg_keys {
        return None;
    }
    let i: &crate::slice::data::Item = s.d.item(s.item)?;
    if i.kind == KEY_KIND && (windowless(s.name) || !once(s.d, s.name) || crate::slice::skulls::is_skull(s.d, s.name)) {
        return Some(false);
    }
    if s.name == SALESMAN && (BARRED.contains(&i.kind.as_str()) || !i.tiers.is_empty() || i.actor.is_none()) {
        return Some(false);
    }
    None
}

pub const WINDOW_CASE: u32 = 0x4;

pub const SALESMAN_FLAG: &str = "OOTRR_TCG_Salesman";

pub const GET_FLOW: &str = "GetPouchContent";

pub const WINDOW_ENTRY: &str = "OpenGetWindow_MiniGame_SmallKey";

pub const MARK: &str = "OOTRR_TCG_Credit";

pub const ASK: &str = "EventQueryIsGameDataBool";

pub fn door_flag(n: usize) -> String {
    format!("OOTRR_TCG_Door_{n}")
}

pub fn flags() -> Vec<String> {
    (1..=6).map(door_flag).chain([SALESMAN_FLAG.to_string()]).collect()
}

pub const COUNT: &str = "DungeonInfo.FinalBattleField.SmallKeyNum";

fn set_count(n: usize) -> Cont {
    let v: i32 = i32::try_from(n).unwrap_or(i32::MAX);
    Cont { items: vec![("Index".to_string(), Val::Int(-1)), ("Value".to_string(), Val::Int(v)), ("GameDataName".to_string(), Val::Str(COUNT.to_string()))] }
}

fn ask(name: String) -> Cont {
    Cont { items: vec![("GameDataName".to_string(), Val::Str(name)), ("Index".to_string(), Val::Int(-1))] }
}

pub const PACK_TAG: &str = "Market";

pub fn ringed() -> bool {
    crate::key_rings::amount(PACK_TAG) > 1
}

pub fn doors(f: &mut Flow, end: u16) -> Res<u16> {
    let (sa, si): (u16, u16) = action_slot(f, HOLDER, SET)?;
    let (ia, ii): (u16, u16) = action_slot(f, HOLDER, crate::start_state::SET_INT)?;
    if ringed() {
        let mut next: u16 = push(f, Kind::Action { next: end, actor: ia, act: ii, params: Some(set_count(crate::key_rings::TCG.keys as usize)) })?;
        for n in (1..=6).rev() {
            next = push(f, Kind::Action { next, actor: sa, act: si, params: Some(set_bool(door_flag(n))) })?;
        }
        return Ok(next);
    }
    let (qa, qi): (u16, u16) = query_slot(f, HOLDER, ASK)?;
    let mut next: u16 = end;
    for n in (1..=6).rev() {
        let set: u16 = push(f, Kind::Action { next: end, actor: sa, act: si, params: Some(set_bool(door_flag(n))) })?;
        let count: u16 = push(f, Kind::Action { next: set, actor: ia, act: ii, params: Some(set_count(n)) })?;
        next = push(f, Kind::Switch { actor: qa, query: qi, cases: vec![Case { val: 0, ev: next }, Case { val: 1, ev: count }], params: Some(ask(door_flag(n))) })?;
    }
    Ok(next)
}

pub fn credit_window(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == GET_FLOW).ok_or(Error::Format("tcg keys: GetPouchContent has no flow, the game files differ"))?;
    if f.events.iter().any(|e| e.name == MARK) {
        return Ok(());
    }
    let j: usize = f.entries.iter().position(|e| e.name == WINDOW_ENTRY).ok_or(Error::Format("tcg keys: GetPouchContent has no OpenGetWindow_MiniGame_SmallKey entry, the game files differ"))?;
    let old: u16 = f.entries[j].main;
    let next: u16 = doors(f, old)?;
    f.events[usize::from(next)].name = MARK.to_string();
    f.entries[j].main = next;
    Ok(())
}

pub const GAME_FLOW: &str = "MiniGame_SequentialChoiceTreasure";

pub const PASS_ENTRY: &str = "PassOnKey";

pub const GIFT_SUB: (&str, &str) = ("Dm_SY_GetInEvent", "GetInEvent_NotTurn");

pub const KEEPER: &str = "Npc_Hylia_022_Shop_Child";

pub const HAND_OVER: (&str, &str) = ("NpcCommon", "NpcCommon_HandOver_NpcToPlayer_DisplayGet_NoDisplay");

pub const KEY_COUNT: &str = "MiniGame_SmallKeyNum";

pub fn salesman_actor(d: &Data, seed: &crate::settings::seed::SeedFile) -> Res<String> {
    let item: &String = seed.placements.get(SALESMAN).ok_or(Error::Format("tcg keys: nothing is placed at the Treasure Chest Game Salesman"))?;
    let actor: String = d.item(item).and_then(|i| i.actor.clone()).ok_or_else(|| Error::Msg(format!("tcg keys: {item} at the Treasure Chest Game Salesman has no item actor")))?;
    Ok(crate::slice::flow_pool::dest_form(d, item, SALESMAN, actor))
}

fn gift(actor: &str) -> Cont {
    let s = |k: &str, v: &str| (k.to_string(), Val::Str(v.to_string()));
    Cont {
        items: vec![
            s("ActorName", actor),
            s("ASName", "Wait"),
            ("Target".to_string(), Val::Int(3)),
            s("NpcActorName", KEEPER),
            s("NpcInstanceName", ""),
            ("Npc_EventStarter".to_string(), Val::Actor(KEEPER.to_string(), String::new())),
        ],
    }
}

fn hands_key(k: &Kind) -> bool {
    matches!(k, Kind::Sub { flow, entry, params: Some(c), .. } if (flow.as_str(), entry.as_str()) == HAND_OVER && c.get("ReceiveItem") == Some(&Val::Str(KEY_ACTOR.to_string())))
}

fn counts_key(f: &Flow, k: &Kind) -> bool {
    let Kind::Action { actor, act, params: Some(c), .. } = k else {
        return false;
    };
    let named: bool = f.actors.get(usize::from(*actor)).and_then(|a| a.actions.get(usize::from(*act))).is_some_and(|n| n == "EventTriggerAddOrSubGameDataInt");
    named && c.get("GameDataName") == Some(&Val::Str(KEY_COUNT.to_string()))
}

pub fn salesman_flow(b: &mut Bf, actor: &str) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == GAME_FLOW).ok_or(Error::Format("tcg keys: the Treasure Chest Game flow is missing, the game files differ"))?;
    let j: usize = f.entries.iter().position(|e| e.name == PASS_ENTRY).ok_or(Error::Format("tcg keys: the Treasure Chest Game flow has no PassOnKey entry, the game files differ"))?;
    let at: u16 = f.entries[j].main;
    if !f.events.get(usize::from(at)).is_some_and(|e| hands_key(&e.kind)) {
        return Err(Error::Format("tcg keys: PassOnKey no longer hands over the minigame key, the game files differ"));
    }
    let counts: Vec<usize> = (0..f.events.len()).filter(|&i| counts_key(f, &f.events[i].kind)).collect();
    let [c] = counts.as_slice() else {
        return Err(Error::Msg(format!("tcg keys: the Treasure Chest Game flow raises {KEY_COUNT} in {} places and not one, the game files differ", counts.len())));
    };
    if let Kind::Action { params: Some(p), .. } = &mut f.events[*c].kind {
        for v in p.items.iter_mut().filter(|(k, _)| k == "Value").map(|(_, v)| v) {
            *v = Val::Int(0);
        }
    }
    f.events[usize::from(at)].kind = Kind::Sub { next: NONE, params: Some(gift(actor)), flow: GIFT_SUB.0.to_string(), entry: GIFT_SUB.1.to_string() };
    let (qa, qi): (u16, u16) = query_slot(f, HOLDER, ASK)?;
    let (sa, si): (u16, u16) = action_slot(f, HOLDER, SET)?;
    let set: u16 = push(f, Kind::Action { next: at, actor: sa, act: si, params: Some(set_bool(SALESMAN_FLAG.to_string())) })?;
    let ask_at: u16 = push(f, Kind::Switch { actor: qa, query: qi, cases: vec![Case { val: 0, ev: NONE }, Case { val: 1, ev: set }], params: Some(ask(SALESMAN_FLAG.to_string())) })?;
    f.entries[j].main = ask_at;
    quiet_quit(f, (qa, qi), RETIRE_ENTRY)?;
    quiet_quit(f, (qa, qi), DOOR_ENTRY)?;
    no_second_game(f, (qa, qi))?;
    paid_end(f)
}

pub const START_ENTRY: &str = "StartMinigame";

pub const MAP_FLAG: &str = "UI_MapMenuIsUnvisibleByLsPush";

fn shows_map(k: &Kind) -> bool {
    matches!(k, Kind::Action { next, params: Some(c), .. } if *next == NONE && c.get("GameDataName") == Some(&Val::Str(MAP_FLAG.to_string())) && c.get("Value") == Some(&Val::Bool(0)))
}

fn paid_end(f: &mut Flow) -> Res<()> {
    let j: usize = entry_at(f, START_ENTRY)?;
    entry_at(f, END_ENTRY)?;
    let ends: Vec<usize> = (0..f.events.len()).filter(|&i| shows_map(&f.events[i].kind)).collect();
    let [at] = ends.as_slice() else {
        return Err(Error::Msg(format!("tcg keys: the Treasure Chest Game flow shows the map menu again in {} places and not one, the game files differ", ends.len())));
    };
    let at: usize = *at;
    let end: u16 = push(f, Kind::Sub { next: NONE, params: None, flow: String::new(), entry: END_ENTRY.to_string() })?;
    if let Kind::Action { next, .. } = &mut f.events[at].kind {
        *next = end;
    }
    f.entries[j].subs.push(end);
    Ok(())
}

pub const RETIRE_ENTRY: &str = "RetireCheck";

pub const DOOR_ENTRY: &str = "MiniGame_SequentialChoiceTreasure_GiveupTalk_TryOpenDoor";

pub const READY_ENTRY: &str = "Ready_Npc_Hylia_022_Shop_Child_Talk";

pub const END_ENTRY: &str = "MiniGame_SequentialChoiceTreasure_End";

pub const PLAYING_LINE: &str = "EventFlowMsg/Npc_Hylia_022_Shop_Child:Talk_08";

fn entry_at(f: &Flow, name: &str) -> Res<usize> {
    f.entries.iter().position(|e| e.name == name).ok_or_else(|| Error::Msg(format!("tcg keys: the Treasure Chest Game flow has no {name} entry, the game files differ")))
}

fn flag_switch(f: &mut Flow, q: (u16, u16), set: u16, unset: u16) -> Res<u16> {
    push(f, Kind::Switch { actor: q.0, query: q.1, cases: vec![Case { val: 0, ev: set }, Case { val: 1, ev: unset }], params: Some(ask(SALESMAN_FLAG.to_string())) })
}

fn quiet_quit(f: &mut Flow, q: (u16, u16), name: &str) -> Res<()> {
    let j: usize = entry_at(f, name)?;
    entry_at(f, END_ENTRY)?;
    let old: u16 = f.entries[j].main;
    let end: u16 = push(f, Kind::Sub { next: NONE, params: None, flow: String::new(), entry: END_ENTRY.to_string() })?;
    let at: u16 = flag_switch(f, q, end, old)?;
    f.entries[j].main = at;
    f.entries[j].subs.push(end);
    Ok(())
}

fn says(k: &Kind, line: &str) -> bool {
    matches!(k, Kind::Action { params: Some(c), .. } if c.get("MessageId") == Some(&Val::Str(line.to_string())))
}

fn no_second_game(f: &mut Flow, q: (u16, u16)) -> Res<()> {
    let j: usize = entry_at(f, READY_ENTRY)?;
    let first: usize = usize::from(f.entries[j].main);
    let lines: Vec<usize> = (0..f.events.len()).filter(|&i| says(&f.events[i].kind, PLAYING_LINE)).collect();
    let [line] = lines.as_slice() else {
        return Err(Error::Msg(format!("tcg keys: the Treasure Chest Game flow has {} Talk_08 lines and not one, the game files differ", lines.len())));
    };
    let mut talk: Kind = f.events[*line].kind.clone();
    if let Kind::Action { next, .. } = &mut talk {
        *next = NONE;
    }
    let old: u16 = match f.events.get(first).map(|e| &e.kind) {
        Some(Kind::Sub { next, .. }) => *next,
        _ => return Err(Error::Format("tcg keys: the Salesman's talk no longer starts with a sub call, the game files differ")),
    };
    let said: u16 = push(f, talk)?;
    let at: u16 = flag_switch(f, q, said, old)?;
    if let Kind::Sub { next, .. } = &mut f.events[first].kind {
        *next = at;
    }
    Ok(())
}

pub const MARKET: &str = "Banc/Market/Market_Child_Static.bcett.byml.zs";

pub const DOORS: [u64; 6] = [4799278926046747089, 13755201312194002296, 14754954125603698503, 9457531820645160920, 17457151287149264444, 16880416353209350308];

pub const LOCKS: [u64; 6] = [3628968574393265719, 3344383147140411322, 11279817484529493696, 8477657189060621914, 7350346443285958262, 11172410979487116777];

pub const SHUFFLE_GRAPH: &str = "Logic/MiniGame_SequentialChoiceTreasure_BoxShuffle_84ca.logic.module.ainb";

pub const DOOR_ACTOR: &str = "Obj_HrlCity_Shop_Door_A_01";

pub const LOCK_ACTOR: &str = "Obj_HrlCity_Shop_DoorChainLock_A_01";

pub const SHUFFLE_EL: usize = 3;

pub const SHUFFLE_IN: &str = "F32_B";

fn presence(n: usize) -> Node {
    Node::Map(vec![("FlagName".to_string(), Node::Str(door_flag(n))), ("IsCheckLazy".to_string(), Node::Bool(false)), ("IsNegation".to_string(), Node::Bool(true))])
}

pub fn gate_doors(y: &mut Byml) -> Res<usize> {
    let list: &mut Vec<Node> = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).ok_or(Error::Format("tcg keys: the Market file has no actors, the game files differ"))?;
    let mut n: usize = 0;
    for (i, (door, lock)) in DOORS.iter().zip(LOCKS.iter()).enumerate() {
        for (h, want) in [(*door, DOOR_ACTOR), (*lock, LOCK_ACTOR)] {
            let a: &mut Node = list.iter_mut().find(|a| hash_of(a) == Some(h)).ok_or_else(|| Error::Msg(format!("tcg keys: the Market file has no actor {h}, the game files differ")))?;
            let have: &str = a.get("Gyaml").and_then(|v| v.as_str()).unwrap_or("");
            if have != want {
                return Err(Error::Msg(format!("tcg keys: Market actor {h} is {have} and not {want}, the game files differ")));
            }
            if a.get("Presence").is_some() {
                return Err(Error::Msg(format!("tcg keys: Market actor {h} already has a Presence, the game files differ")));
            }
            a.set("Presence", presence(i + 1));
            n += 1;
        }
    }
    Ok(n)
}

pub fn set_view(y: &mut Byml, hash: u64, actor: &str, item: &str) -> usize {
    if !ROOMS.contains(&hash) {
        return 0;
    }
    let Some(list) = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()) else {
        return 0;
    };
    let view: String = if actor == KEY_ACTOR { KEY_ACTOR.to_string() } else { crate::slice::treasure::view_for(actor, item) };
    let mut n: usize = 0;
    for a in list.iter_mut().filter(|a| hash_of(a) == Some(hash)) {
        let Some(d) = a.get_mut("Dynamic") else {
            continue;
        };
        if d.get(crate::slice::treasure::VIEW).is_none() {
            continue;
        }
        d.set(crate::slice::treasure::VIEW, Node::Str(view.clone()));
        d.set(crate::slice::treasure::REPEAT_OPEN, Node::Bool(false));
        n += 1;
    }
    n
}

pub fn pin_shuffle(a: &mut Ainb) -> Res<()> {
    if a.el_name(SHUFFLE_EL) != "OperateCompareF32" {
        return Err(Error::Format("tcg keys: the room chest shuffle graph has no float compare at element 3, the game files differ"));
    }
    let g: usize = a.find_in(SHUFFLE_EL, 2, SHUFFLE_IN).ok_or(Error::Format("tcg keys: the room chest shuffle compare has no F32_B, the game files differ"))?;
    let v: Vec<u8> = a.input(2, g).map(|x| x.val).unwrap_or_default();
    if v.as_slice() != 0.5f32.to_le_bytes().as_slice() {
        return Err(Error::Format("tcg keys: the room chest shuffle no longer compares with a half, the game files differ"));
    }
    a.set_in_val(2, g, &(-1.0f32).to_le_bytes())
}

fn graph_bytes(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    pin_shuffle(&mut a)?;
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || !crate::ainb::audit(&back).is_empty() {
        return Err(Error::Format("tcg keys: the room chest shuffle graph does not read back"));
    }
    Ok(out)
}

pub fn stage(rf: &mut Romfs, c: &Ctx, outs: &mut Vec<Out>) -> Res<()> {
    if !c.p.tcg_keys {
        return Ok(());
    }
    let actor: String = salesman_actor(c.d, c.seed)?;
    crate::story_skip::stage_late_file(rf, outs, c.work, MARKET, |raw: &[u8]| {
        let mut y: Byml = Byml::parse(raw)?;
        gate_doors(&mut y)?;
        y.write()
    })?;
    crate::story_skip::stage_late(rf, outs, c.work, GAME_FLOW, |b| salesman_flow(b, &actor))?;
    crate::story_skip::stage_late(rf, outs, c.work, GET_FLOW, credit_window)?;
    crate::story_skip::stage_late(rf, outs, c.work, GET_FLOW, one_box)?;
    crate::dungeon_grant::merge(rf, outs, crate::chest_slot::LIST, |raw| {
        let mut y: Byml = Byml::parse(raw)?;
        crate::ap::saved::add_bools(&mut y, &flags())?;
        y.write()
    })?;
    crate::staging::edit_staged(rf, outs, c.work, SHUFFLE_GRAPH, false, graph_bytes)
}

fn one_box(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == GET_FLOW).ok_or(Error::Format("tcg keys: GetPouchContent has no flow, the game files differ"))?;
    crate::short_get::cut(f, "Event19", "Event30")?;
    crate::short_get::cut(f, "Event25", "Event44")
}

pub const KEY_NAME: &str = "Obj_MiniGame_SmallKey_Name";

pub const KEY_GET: &str = "Obj_MiniGame_SmallKey_GetMessage";

pub const PLACE: &str = "Treasure Chest Game";

pub const COUNT_PLACE: &str = "FinalBattleField";

pub fn key_texts(names: &crate::msbt::Msbt, english: bool, count: bool) -> Res<(Vec<crate::msbt::Tok>, Vec<crate::msbt::Tok>)> {
    let plain: Vec<crate::msbt::Tok> = crate::dungeon_text::name(names, &format!("{}_Name", crate::dungeon_packs::Kind::Tcg.vanilla()))?;
    let item: Vec<crate::msbt::Tok> = crate::dungeon_text::ring_item(&plain, crate::key_rings::amount(PACK_TAG), english)?;
    let place: Vec<crate::msbt::Tok> = crate::msbt::from_markup(PLACE)?;
    Ok((crate::dungeon_packs::title(&item, &place)?, crate::dungeon_text::compose_counted(PACK_TAG, count.then_some(COUNT_PLACE), &item, &place, english)?))
}

fn key_text(raw: &[u8], english: bool) -> Res<Vec<u8>> {
    let mut es: Vec<crate::sarc::Entry> = crate::sarc::parse(raw)?;
    let names: &str = crate::dungeon_text::NAMES;
    let e: &crate::sarc::Entry = crate::sarc::get(&es, names).ok_or_else(|| Error::Msg(format!("tcg keys: the language archive has no {names}, the game files differ")))?;
    let mut m: crate::msbt::Msbt = crate::msbt::parse(&e.data)?;
    for l in [KEY_NAME, KEY_GET] {
        if m.find(l).is_none() {
            return Err(Error::Msg(format!("tcg keys: the language archive has no {l}, the game files differ")));
        }
    }
    let (name, get): (Vec<crate::msbt::Tok>, Vec<crate::msbt::Tok>) = key_texts(&m, english, true)?;
    m.put_tokens(KEY_NAME, &name)?;
    m.put_tokens(KEY_GET, &get)?;
    crate::sarc::set(&mut es, names, m.write()?);
    crate::sarc::write(&es)
}

pub fn stage_key_text(rf: &mut Romfs, outs: &mut Vec<Out>) -> Res<()> {
    for l in crate::hints::languages(rf)? {
        let english: bool = crate::dungeon_text::is_english(&l);
        crate::dungeon_grant::merge(rf, outs, &l, |raw: &[u8]| key_text(raw, english))?;
    }
    Ok(())
}

pub fn medigoron(seed: &crate::settings::seed::SeedFile) -> bool {
    seed.placements.get(crate::flow_extra::MEDIGORON).is_some_and(|i| i == KEY_ITEM)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::Json;
    use crate::settings::menu::{control, menu_json, problems, RANDOMIZER};
    use crate::settings::{schema, Loaded, Value};
    use crate::slice::support::{plan, Plan};
    use crate::logic_val::Val;
    use crate::search::explore;
    use crate::settings::seed::SeedFile;
    use crate::slice::fill::vanilla_place;
    use crate::slice::generate::{generate_data, prepare, GenOpts, Generated, Prep};
    use crate::slice::logic::world_with;
    use crate::slice::pick::pick;
    use crate::slice::place_rules::junk;
    use crate::world::{LocId, Placement, World};

    const DEFAULT_STRING: &str = "OOTRR1-EYAQCJYBAEZQCAKOAEBGSAIAQ4AQCAH2AEAQB35B";

    use crate::settings::Settings;
    use crate::slice::treasure::{KEYS, OFF, REWARD, SETTING};

    fn with(b: bool) -> Settings {
        with_value(if b { KEYS } else { OFF })
    }

    fn with_value(v: &str) -> Settings {
        let mut s: Settings = Settings::default();
        let r: crate::error::Res<()> = s.set(SETTING, Value::s(v));
        assert!(r.is_ok(), "setting {SETTING} does not take {v}: {r:?}");
        s
    }

    fn with_also(k: &str, v: &str) -> Settings {
        let mut s: Settings = with(true);
        s.set(k, Value::s(v)).unwrap();
        s
    }

    #[test]
    fn default_settings_leave_the_tcg_keys_off_with_no_logic_pair_and_no_note() {
        let p: Plan = plan(&Settings::default()).unwrap();
        assert!(!p.tcg_keys);
        assert!(!p.treasure);
        assert!(!p.logic().iter().any(|(k, _)| *k == "shuffle_tcgkeys"));
        assert!(!p.notes.iter().any(|n| n == NOTE));
    }

    #[test]
    fn reward_only_shuffles_the_reward_and_leaves_the_keys_off() {
        let p: Plan = plan(&with_value(REWARD)).unwrap();
        assert!(p.treasure);
        assert!(!p.tcg_keys);
        assert!(!p.logic().iter().any(|(k, _)| *k == "shuffle_tcgkeys"));
        assert!(!p.notes.iter().any(|n| n == NOTE));
        assert!(p.notes.iter().any(|n| n == crate::slice::treasure::NOTE));
    }

    #[test]
    fn keys_and_chests_turns_the_tcg_keys_and_the_reward_on_with_the_logic_pair_and_both_notes() {
        let p: Plan = plan(&with(true)).unwrap();
        assert!(p.tcg_keys);
        assert!(p.treasure);
        assert!(p.logic().contains(&("shuffle_tcgkeys", "any")));
        assert!(p.notes.iter().any(|n| n == NOTE));
        assert!(p.notes.iter().any(|n| n == crate::slice::treasure::NOTE));
    }

    #[test]
    fn the_setting_on_builds_a_plan_with_chests_off_chests_in_dungeons_and_npc_rewards_off() {
        for (k, v) in [("shuffle_chests", "off"), ("shuffle_chests", "dungeons"), ("shuffle_rewards", "off")] {
            let s: Settings = with_also(k, v);
            let r: crate::error::Res<Plan> = plan(&s);
            assert!(r.is_ok(), "{k}={v}: {:?}", r.err());
            assert!(r.unwrap().tcg_keys, "{k}={v}");
        }
    }

    #[test]
    fn every_choice_round_trips_through_the_settings_string() {
        let mut seen: Vec<String> = Vec::new();
        for v in [OFF, REWARD, KEYS] {
            let s: Settings = with_value(v);
            let t: String = s.encode().unwrap();
            let l: Loaded = Settings::decode(&t).unwrap();
            assert!(l.warnings.is_empty(), "{v}: {:?}", l.warnings);
            assert_eq!(l.settings.text(SETTING).ok(), Some(v));
            assert_eq!(l.settings, s);
            assert_eq!(l.settings.encode().unwrap(), t);
            assert!(!seen.contains(&t), "{v}");
            seen.push(t);
        }
    }

    #[test]
    fn the_default_settings_string_is_unchanged_and_old_strings_read_the_setting_as_off() {
        assert_eq!(Settings::default().encode().unwrap(), DEFAULT_STRING);
        assert_eq!(with(false).encode().unwrap(), DEFAULT_STRING);
        for t in [DEFAULT_STRING, "OOTRR1-BEAQGGABAUOACZBEAMBAABWEOQ", "OOTRR1-XZLA"] {
            let l: Loaded = Settings::decode(t).unwrap();
            assert!(l.warnings.is_empty(), "{t}");
            assert_eq!(l.settings.text(SETTING).ok(), Some(OFF), "{t}");
            assert_eq!(l.settings.encode().unwrap(), t);
        }
    }

    #[test]
    fn an_old_settings_json_with_the_reward_toggle_reads_as_reward_only_or_off() {
        for (b, want) in [(true, REWARD), (false, OFF)] {
            let j: Json = crate::json::parse(&format!("{{\"{SETTING}\": {b}}}")).unwrap();
            let (v, w) = schema().from_json(&j).unwrap();
            assert!(w.is_empty(), "{b}: {w:?}");
            assert_eq!(v.get(SETTING), Some(&Value::s(want)), "{b}");
        }
    }

    #[test]
    fn the_setting_has_one_place_in_the_menu_on_the_shuffle_page() {
        assert_eq!(problems(schema()), Vec::<String>::new());
        let j: Json = menu_json(schema());
        let mut homes: Vec<String> = Vec::new();
        for p in j.as_arr().unwrap() {
            let h: String = p.get("heading").and_then(|x| x.as_str()).unwrap_or("").to_string();
            for sec in p.get("sections").and_then(|x| x.as_arr()).unwrap() {
                let ids: Vec<Json> = sec.get("ids").and_then(|x| x.as_arr()).map(|a| a.to_vec()).unwrap_or_default();
                let hidden: Vec<Json> = sec.get("hidden").and_then(|x| x.as_arr()).map(|a| a.to_vec()).unwrap_or_default();
                for id in ids.iter().chain(hidden.iter()) {
                    if id.as_str() == Some(SETTING) {
                        homes.push(h.clone());
                    }
                }
            }
        }
        assert_eq!(homes, vec![RANDOMIZER.to_string()]);
        assert_eq!(control(SETTING).map(|c| c.page.id), Some("locations"));
        assert!(!schema().settings.iter().any(|s| s.id == "shuffle_tcg_keys"));
    }

    #[test]
    fn setting_73_is_a_dropdown_of_off_reward_only_and_keys_and_chests_with_plain_tips() {
        let found: Vec<&crate::settings::Setting> = schema().settings.iter().filter(|s| s.num == 73).collect();
        assert_eq!(found.len(), 1);
        let s: &crate::settings::Setting = found[0];
        assert_eq!(s.id, SETTING);
        assert_eq!(s.default, Value::s(OFF));
        let ids: Vec<&str> = s.choices.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec![OFF, REWARD, KEYS]);
        assert!(s.choices[2].tip.ends_with("Untested in game."), "{}", s.choices[2].tip);
        for t in std::iter::once(&s.tip).chain(s.choices.iter().map(|c| &c.tip)) {
            assert!(!t.contains(';'), "{t}");
            assert!(!t.contains('\u{2014}'), "{t}");
        }
    }

    const BANNED: [&str; 7] = ["SmallKey", "BossKey", "GanonBossKey", "Map", "Compass", "HideoutSmallKey", "Song"];

    fn on_with(v: &[(&str, Value)]) -> Settings {
        let mut s: Settings = with(true);
        for (k, x) in v {
            s.set(k, x.clone()).unwrap();
        }
        s.finish().unwrap()
    }

    fn wide() -> Settings {
        on_with(&[
            ("shuffle_chests", Value::s("all")),
            ("shuffle_rewards", Value::s("supported")),
            (crate::shops::plan::SETTING, Value::s("deals_4")),
            (crate::scrubs_a::SETTING, Value::Bool(true)),
            (crate::scrubs_b::SETTING, Value::Bool(true)),
            ("skip_child_zelda", Value::Bool(true)),
            ("open_forest", Value::s("open")),
            (crate::flow_extra::MERCHANTS_SETTING, Value::s("no_beans")),
        ])
    }

    fn market() -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for n in 1..=5 {
            out.push(format!("Market Treasure Chest Game Room {n} Top"));
            out.push(format!("Market Treasure Chest Game Room {n} Bottom"));
        }
        out.push(SALESMAN.to_string());
        out.sort();
        out
    }

    fn free_market(s: &Settings) -> Vec<String> {
        let d: Data = Data::load().unwrap();
        let p: Plan = plan(s).unwrap();
        let w: World = world_with(&d, &p.logic()).unwrap();
        let free: Vec<LocId> = pick(&d, &w, &p).free;
        let mut out: Vec<String> = free
            .iter()
            .map(|l| w.locs[*l].name.clone())
            .filter(|n| n.starts_with("Market Treasure Chest Game") && n != "Market Treasure Chest Game Reward")
            .collect();
        out.sort();
        out
    }

    fn spot_rule(d: &Data, w: &World, p: &Plan, item: &str, loc: &str) -> Option<bool> {
        let s: Spot = Spot { d, w, p, it: w.item(item).unwrap(), l: w.loc(loc).unwrap(), name: loc, item };
        rule(&s)
    }

    fn keys_at(g: &Generated) -> Vec<String> {
        g.seed_file.placements.iter().filter(|(_, i)| i.as_str() == KEY_ITEM).map(|(l, _)| l.clone()).collect()
    }

    #[test]
    fn every_room_hash_belongs_to_one_of_the_ten_room_chests_in_the_catalog() {
        let d: Data = Data::load().unwrap();
        let rows: Vec<&crate::catalog::Loc> = d.cat.locs.iter().filter(|l| is_room(&l.name)).collect();
        assert_eq!(rows.len(), 10, "{:?}", rows.iter().map(|l| &l.name).collect::<Vec<_>>());
        for h in ROOMS {
            assert!(rows.iter().any(|l| l.refs.iter().any(|r| r.hash == h)), "{h} is not a room chest ref");
        }
        let names: Vec<String> = rows.iter().map(|l| l.name.clone()).collect();
        let mut sorted: Vec<String> = names.clone();
        sorted.sort();
        let mut want: Vec<String> = market();
        want.retain(|n| n != SALESMAN);
        assert_eq!(sorted, want);
    }

    #[test]
    fn is_room_and_opens_match_the_room_chests_and_the_salesman_only_when_on() {
        assert!(is_room("Market Treasure Chest Game Room 1 Top"));
        assert!(is_room("Market Treasure Chest Game Room 5 Bottom"));
        assert!(!is_room("Market Treasure Chest Game Reward"));
        assert!(!is_room(SALESMAN));
        assert!(!is_room("KF Kokiri Sword Chest"));
        assert!(opens(true, "Market Treasure Chest Game Room 3 Top"));
        assert!(opens(true, SALESMAN));
        assert!(!opens(true, "Market Treasure Chest Game Reward"));
        assert!(!opens(true, "KF Kokiri Sword Chest"));
        assert!(!opens(false, "Market Treasure Chest Game Room 3 Top"));
        assert!(!opens(false, SALESMAN));
    }

    #[test]
    fn with_strips_the_room_events_when_on_and_changes_nothing_when_off() {
        let base: Data = Data::load().unwrap();
        let on: Data = super::with(Data::load().unwrap(), true);
        for h in ROOMS {
            assert!(on.events.strip.contains(&h), "{h}");
        }
        for h in base.events.strip.iter() {
            assert!(on.events.strip.contains(h), "{h}");
        }
        assert_eq!(on.events.keep, base.events.keep);
        let off: Data = super::with(Data::load().unwrap(), false);
        assert_eq!(off.events.strip, base.events.strip);
        assert_eq!(off.events.keep, base.events.keep);
    }

    #[test]
    fn the_setting_frees_the_room_chests_and_the_salesman_with_chests_and_npc_rewards_off() {
        let s: Settings = on_with(&[("shuffle_chests", Value::s("off")), ("shuffle_rewards", Value::s("off"))]);
        assert_eq!(free_market(&s), market());
    }

    #[test]
    fn the_setting_frees_the_room_chests_and_the_salesman_with_chests_in_dungeons() {
        let s: Settings = on_with(&[("shuffle_chests", Value::s("dungeons"))]);
        assert_eq!(free_market(&s), market());
    }

    #[test]
    fn the_setting_off_leaves_the_room_chests_and_the_salesman_out_of_the_pool() {
        assert!(free_market(&Settings::default()).is_empty());
        assert!(free_market(&with(false)).is_empty());
    }

    #[test]
    fn with_chests_and_npc_rewards_off_all_six_keys_are_placed_at_free_locations() {
        let d: Data = Data::load().unwrap();
        let s: Settings = on_with(&[("shuffle_chests", Value::s("off")), ("shuffle_rewards", Value::s("off"))]);
        let pr: Prep = prepare(&d, &s, "tcg off", &[]).unwrap();
        let free: Vec<String> = pr.pk.free.iter().map(|l| pr.w.locs[*l].name.clone()).collect();
        let g: Generated = generate_data(&d, &s, "tcg off", &GenOpts::default()).unwrap();
        let keys: Vec<String> = keys_at(&g);
        assert_eq!(keys.len(), 6, "{keys:?}");
        for k in &keys {
            assert!(free.contains(k), "{k}");
        }
    }

    #[test]
    fn the_rule_takes_a_key_at_scrubs_and_medigoron_and_still_refuses_it_at_new_game_checks() {
        let d: Data = Data::load().unwrap();
        let p: Plan = plan(&wide()).unwrap();
        let w: World = world_with(&d, &p.logic()).unwrap();
        assert!(d.flow.by_name(SCRUB_A).is_some_and(crate::scrubs_a::is_a));
        assert!(d.flow.by_name(SCRUB_B).is_some_and(crate::scrubs_b::is_b));
        for l in [SCRUB_A, SCRUB_B, crate::flow_extra::MEDIGORON] {
            assert!(w.loc(l).is_some(), "{l} is not in the world");
            assert_eq!(spot_rule(&d, &w, &p, KEY_ITEM, l), None, "{l}");
            assert!(crate::slice::generate::allowed(&d, &w, &p, w.item(KEY_ITEM).unwrap(), w.loc(l).unwrap()), "{l}");
        }
        for l in crate::start_state::KAKARIKO_LOCATIONS {
            assert_eq!(spot_rule(&d, &w, &p, KEY_ITEM, l), Some(false), "{l}");
            assert!(!crate::slice::generate::allowed(&d, &w, &p, w.item(KEY_ITEM).unwrap(), w.loc(l).unwrap()), "{l}");
        }
        assert_eq!(spot_rule(&d, &w, &p, "Rupees (20)", crate::flow_extra::MEDIGORON), None);
        assert_eq!(spot_rule(&d, &w, &p, KEY_ITEM, "KF Kokiri Sword Chest"), None);
        let off: Plan = plan(&Settings::default()).unwrap();
        let w0: World = world_with(&d, &off.logic()).unwrap();
        assert_eq!(spot_rule(&d, &w0, &off, KEY_ITEM, crate::flow_extra::MEDIGORON), None);
    }

    #[test]
    fn the_rule_refuses_dungeon_items_songs_upgrades_and_actorless_items_at_the_salesman() {
        let d: Data = Data::load().unwrap();
        let p: Plan = plan(&wide()).unwrap();
        let w: World = world_with(&d, &p.logic()).unwrap();
        let mut bad: Vec<&str> = Vec::new();
        for k in BANNED {
            let i: &str = d.items.iter().find(|i| i.kind == k && w.item(&i.name).is_some()).map(|i| i.name.as_str()).unwrap_or_else(|| panic!("no item of kind {k}"));
            bad.push(i);
        }
        bad.push(d.items.iter().find(|i| !i.tiers.is_empty() && w.item(&i.name).is_some()).map(|i| i.name.as_str()).unwrap());
        bad.push(d.items.iter().find(|i| i.actor.is_none() && w.item(&i.name).is_some()).map(|i| i.name.as_str()).unwrap());
        for i in &bad {
            assert_eq!(spot_rule(&d, &w, &p, i, SALESMAN), Some(false), "{i}");
        }
        assert_eq!(spot_rule(&d, &w, &p, "Rupees (20)", SALESMAN), None);
        assert_eq!(spot_rule(&d, &w, &p, KEY_ITEM, SALESMAN), None);
    }

    fn wide_seed(n: usize) -> bool {
        let d: Data = Data::load().unwrap();
        let g: Generated = generate_data(&d, &wide(), &format!("tcg wide {n}"), &GenOpts::default()).unwrap();
        let keys: Vec<String> = keys_at(&g);
        assert_eq!(keys.len(), 6, "seed {n}: {keys:?}");
        let mut away: bool = false;
        for k in &keys {
            assert!(!crate::start_state::KAKARIKO_LOCATIONS.contains(&k.as_str()), "seed {n}: key at {k}");
            assert!(once(&d, k), "seed {n}: key at {k} where once is false");
            assert!(!crate::slice::skulls::is_skull(&d, k), "seed {n}: key at Gold Skulltula {k}");
            away |= !d.cat.by_name(k).is_some_and(|l| l.kind == "chest");
        }
        away
    }

    #[test]
    fn with_every_check_on_twenty_seeds_place_six_keys_away_from_new_game_checks_and_unjoined_copies_and_some_away_from_chests() {
        let mut away: usize = 0;
        for n in 0..20 {
            away += usize::from(wide_seed(n));
        }
        println!("seeds with a key away from chests: {away} of 20");
        assert!(away > 0);
    }

    fn salesman_seeds(start: usize) {
        let d: Data = Data::load().unwrap();
        let s: Settings = with(true);
        for n in start..start + 5 {
            let seed: String = format!("tcg salesman {n}");
            let pr: Prep = prepare(&d, &s, &seed, &[]).unwrap();
            assert_eq!(pr.w.settings.get("shuffle_tcgkeys"), Some(&Val::Str("any".to_string())), "seed {n}");
            let g: Generated = generate_data(&d, &s, &seed, &GenOpts::default()).unwrap();
            let it: &String = g.seed_file.placements.get(SALESMAN).unwrap_or_else(|| panic!("seed {n}: the Salesman is not shuffled"));
            let i: &crate::slice::data::Item = d.item(it).unwrap();
            assert!(!BANNED.contains(&i.kind.as_str()), "seed {n}: {it}");
            assert!(i.tiers.is_empty(), "seed {n}: {it}");
            assert!(i.actor.is_some(), "seed {n}: {it}");
            let mut place: Placement = vanilla_place(&pr.w, &d).unwrap();
            for (loc, item) in &g.seed_file.placements {
                place.put(pr.w.loc(loc).unwrap(), pr.w.item(item).unwrap());
            }
            assert!(explore(&pr.w, &place, &[]).won(), "seed {n} is not beatable");
        }
    }

    parts!(salesman_seeds, salesman_and_beatable_seeds_0_to_4 = 0, salesman_and_beatable_seeds_5_to_9 = 5, salesman_and_beatable_seeds_10_to_14 = 10, salesman_and_beatable_seeds_15_to_19 = 15);

    #[test]
    fn a_plando_key_at_the_salesman_is_placed_there() {
        let d: Data = Data::load().unwrap();
        let o: GenOpts = GenOpts { plando: vec![crate::slice::plando::parse(&format!("{SALESMAN}={KEY_ITEM}")).unwrap()], ..GenOpts::default() };
        let g: Generated = generate_data(&d, &with(true), "tcg plando", &o).unwrap();
        assert_eq!(g.seed_file.placements.get(SALESMAN).map(|s| s.as_str()), Some(KEY_ITEM));
        let back: SeedFile = SeedFile::parse(&g.seed_file.to_text()).unwrap();
        assert_eq!(back.placements.get(SALESMAN).map(|s| s.as_str()), Some(KEY_ITEM));
    }

    #[test]
    fn an_excluded_salesman_holds_junk() {
        let d: Data = Data::load().unwrap();
        let s: Settings = on_with(&[("disabled_locations", Value::set(&[SALESMAN]))]);
        for n in 0..4 {
            let g: Generated = generate_data(&d, &s, &format!("tcg excluded {n}"), &GenOpts::default()).unwrap();
            let it: &String = g.seed_file.placements.get(SALESMAN).unwrap_or_else(|| panic!("seed {n}: the Salesman is not shuffled"));
            assert!(junk(&d, it), "seed {n}: {it}");
        }
    }

    use crate::bfevfl::flow::NONE;
    use crate::bfevfl::{Actor, Case, Cont, Entry, Event, Flow, Kind, Val as FVal};
    use crate::flow_sim::db::{Db, Def, Ty};
    use crate::flow_sim::load::Mem;
    use crate::flow_sim::run::{lines, Env, Fin, Mach, Opts, Sim};
    use crate::flow_sim::state::{State, V};
    use crate::romfs::Romfs;
    use std::collections::HashMap;
    use std::path::PathBuf;

    const MINI_NUM: &str = "MiniGame_SmallKeyNum";
    const SWEEP_ENTRY: &str = "OOTRRKeySweep";
    const PICK_QUERY: &str = "EventQueryCheckUIMessageTargetActorName";
    const OLD_MAIN: &str = "Event10";

    fn door(n: usize) -> String {
        format!("OOTRR_TCG_Door_{n}")
    }

    fn real() -> Option<PathBuf> {
        let p: PathBuf = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn game_flow(r: &PathBuf) -> Bf {
        let mut rf: Romfs = Romfs::open(r).unwrap();
        Bf::parse(&rf.read_zs(&format!("Event/EventFlow/{GET_FLOW}.bfevfl.zs")).unwrap()).unwrap()
    }

    fn get_flow(b: &Bf) -> &Flow {
        b.flows.iter().find(|f| f.name == GET_FLOW).unwrap()
    }

    fn entry<'a>(f: &'a Flow, name: &str) -> &'a Entry {
        f.entries.iter().find(|e| e.name == name).unwrap()
    }

    fn hand_actor(n: &str, acts: &[&str], qs: &[&str]) -> Actor {
        Actor {
            name: n.to_string(),
            sub: String::new(),
            arg: String::new(),
            actions: acts.iter().map(|s| s.to_string()).collect(),
            queries: qs.iter().map(|s| s.to_string()).collect(),
            params: None,
            ep: 0xFFFF,
            cut: 1,
        }
    }

    fn bool_switch(name: &str, flag: &str) -> Event {
        Event {
            name: name.to_string(),
            kind: Kind::Switch {
                actor: 0,
                query: 0,
                cases: vec![Case { val: 0, ev: NONE }, Case { val: 1, ev: NONE }],
                params: Some(Cont { items: vec![("GameDataName".to_string(), FVal::Str(flag.to_string()))] }),
            },
        }
    }

    fn hand_with(window: bool) -> Bf {
        let mut entries: Vec<Entry> = vec![Entry { name: "OpenGetWindow_TokenGold".to_string(), subs: Vec::new(), vars: Vec::new(), main: 1, pad: 0 }];
        if window {
            entries.push(Entry { name: WINDOW_ENTRY.to_string(), subs: vec![0], vars: Vec::new(), main: 0, pad: 0 });
        }
        let f: Flow = Flow {
            name: GET_FLOW.to_string(),
            actors: vec![hand_actor("GameDataActor", &["EventTriggerSetGameDataBool"], &["EventQueryIsGameDataBool"])],
            events: vec![bool_switch(OLD_MAIN, "Old_Main"), bool_switch("Event4", "Other_Window")],
            entries,
        };
        Bf { ver: [0, 4, 0, 0], bom: 0xFEFF, shift: 3, pad: 0, name: GET_FLOW.to_string(), flows: vec![f], tls: Vec::new() }
    }

    fn bool_def() -> Def {
        Def { ty: Ty::Bool, dv: V::B(false), vals: Vec::new(), exp: Vec::new() }
    }

    fn add_doors(db: &mut Db) {
        for n in 1..=6 {
            let h: u32 = db.reg(&door(n));
            db.defs.insert(h, bool_def());
        }
    }

    fn hand_sim(b: &Bf) -> Sim {
        let mut db: Db = Db::from_defs(vec![("Old_Main", bool_def()), ("Other_Window", bool_def()), (MINI_NUM, Def { ty: Ty::Int, dv: V::I(0), vals: Vec::new(), exp: Vec::new() })]);
        add_doors(&mut db);
        let mut m: Mem = Mem::default();
        m.flows.insert(GET_FLOW.to_string(), get_flow(b).clone());
        Sim::new(db, Box::new(m), Opts::default())
    }

    fn game_sim(r: &PathBuf, b: &Bf) -> Sim {
        let fl: HashMap<String, Flow> = HashMap::from([(GET_FLOW.to_string(), get_flow(b).clone())]);
        let mut s: Sim = crate::flow_extra::sim::sim(r, fl).unwrap();
        add_doors(&mut s.db);
        s
    }

    fn run_window(s: &mut Sim, at: &str, set: usize, env: Env) -> Vec<Fin> {
        let mut st: State = State::new();
        for n in 1..=6 {
            let h: u32 = s.db.reg(&door(n));
            st.v.insert(h, V::B(n <= set));
        }
        let m: Mach = s.start(GET_FLOW, at, st, env).unwrap();
        s.explore(m)
    }

    fn doors_set(f: &Fin) -> Vec<String> {
        f.m.writes.iter().filter(|(k, _)| k.starts_with("OOTRR_TCG_Door_")).map(|(k, v)| format!("{k}={v}")).collect()
    }

    fn reached(f: &Fin, name: &str) -> usize {
        lines(&f.m.log).iter().filter(|(_, t)| t.starts_with(&format!("{name} "))).count()
    }

    fn calls(f: &Fin, at: &str) -> usize {
        lines(&f.m.log).iter().filter(|(_, t)| t.contains(&format!("call {GET_FLOW}:{at}"))).count()
    }

    fn want_after(set: usize) -> Vec<String> {
        if set < 6 {
            vec![format!("{}=true", door(set + 1))]
        } else {
            Vec::new()
        }
    }

    fn check_credit(s: &mut Sim, old: &str) {
        for set in [0usize, 1, 3, 5, 6] {
            let fins: Vec<Fin> = run_window(s, WINDOW_ENTRY, set, Env::new());
            assert!(!fins.is_empty(), "{set} doors open before");
            for f in &fins {
                assert_eq!(doors_set(f), want_after(set), "{set} doors open before, writes {:?}", f.m.writes);
                assert!(reached(f, old) >= 1, "{set} doors open before: the run never reaches the window's old start {old}");
                assert!(!f.m.writes.contains_key(MINI_NUM), "{set} doors open before: {MINI_NUM} changed");
            }
        }
    }

    fn text(k: &Kind, key: &str) -> Option<String> {
        match k.params().and_then(|c| c.get(key)) {
            Some(FVal::Str(s)) => Some(s.clone()),
            _ => None,
        }
    }

    fn truthy(k: &Kind, key: &str) -> bool {
        matches!(k.params().and_then(|c| c.get(key)), Some(FVal::Bool(x)) if *x != 0) || matches!(k.params().and_then(|c| c.get(key)), Some(FVal::Int(x)) if *x != 0)
    }

    fn check_chain(old: &Bf, new: &Bf) {
        let o: &Flow = get_flow(old);
        let f: &Flow = get_flow(new);
        let oe: &Entry = entry(o, WINDOW_ENTRY);
        let ne: &Entry = entry(f, WINDOW_ENTRY);
        let base: usize = o.events.len();
        assert_eq!(ne.subs, oe.subs);
        assert!(f.events.len() > base);
        assert_eq!(&f.events[..base], &o.events[..], "the flow's own events changed");
        for e in &o.entries {
            if e.name != WINDOW_ENTRY {
                assert_eq!(entry(f, &e.name), e, "{}", e.name);
            }
        }
        assert_eq!(f.events[usize::from(ne.main)].name, MARK);
        let mut at: u16 = ne.main;
        for n in 1..=6 {
            assert!(usize::from(at) >= base, "switch {n} is not a new event");
            let k: &Kind = &f.events[usize::from(at)].kind;
            let Kind::Switch { actor, query, cases, .. } = k else { panic!("step {n} is not a switch: {k:?}") };
            let a: &Actor = &f.actors[usize::from(*actor)];
            assert_eq!(a.name, "GameDataActor");
            assert_eq!(a.queries[usize::from(*query)], "EventQueryIsGameDataBool");
            assert_eq!(text(k, "GameDataName"), Some(door(n)));
            assert_eq!(cases.len(), 2, "switch {n}: {cases:?}");
            let yes: u16 = cases.iter().find(|c| c.val == 0).unwrap().ev;
            let no: u16 = past_ints(f, cases.iter().find(|c| c.val == 1).unwrap().ev);
            let sk: &Kind = &f.events[usize::from(no)].kind;
            let Kind::Action { next, actor, act, .. } = sk else { panic!("false case of switch {n} is not an action: {sk:?}") };
            let sa: &Actor = &f.actors[usize::from(*actor)];
            assert_eq!(sa.name, "GameDataActor");
            assert_eq!(sa.actions[usize::from(*act)], "EventTriggerSetGameDataBool");
            assert_eq!(text(sk, "GameDataName"), Some(door(n)));
            assert!(truthy(sk, "Value"), "set {n} does not set true: {sk:?}");
            assert_eq!(past_ints(f, *next), oe.main, "set {n} does not go on to the old start");
            if n == 6 {
                assert_eq!(yes, oe.main, "the sixth true case does not go to the old start");
            } else {
                at = yes;
            }
        }
    }

    #[test]
    fn door_flag_names_the_six_doors_and_flags_lists_them_then_the_salesman() {
        for n in 1..=6 {
            assert_eq!(door_flag(n), format!("OOTRR_TCG_Door_{n}"));
        }
        let mut want: Vec<String> = (1..=6).map(door).collect();
        want.push("OOTRR_TCG_Salesman".to_string());
        assert_eq!(flags(), want);
        assert_eq!(SALESMAN_FLAG, "OOTRR_TCG_Salesman");
    }

    #[test]
    fn on_a_hand_built_flow_the_key_window_sets_the_next_door_flag_then_runs_as_before() {
        let old: Bf = hand_with(true);
        let mut b: Bf = old.clone();
        credit_window(&mut b).unwrap();
        check_chain(&old, &b);
        let mut s: Sim = hand_sim(&b);
        check_credit(&mut s, OLD_MAIN);
        let fins: Vec<Fin> = run_window(&mut s, "OpenGetWindow_TokenGold", 0, Env::new());
        assert!(!fins.is_empty());
        for f in &fins {
            assert!(doors_set(f).is_empty(), "{:?}", f.m.writes);
        }
    }

    #[test]
    fn on_a_hand_built_flow_a_second_credit_window_adds_nothing() {
        let mut b: Bf = hand_with(true);
        credit_window(&mut b).unwrap();
        let once: Bf = b.clone();
        credit_window(&mut b).unwrap();
        assert_eq!(b, once);
        assert_eq!(get_flow(&b).events.iter().filter(|e| e.name == MARK).count(), 1);
    }

    #[test]
    fn a_flow_without_the_key_window_entry_is_an_error_that_says_the_game_files_differ() {
        let mut b: Bf = hand_with(false);
        let r: Res<()> = credit_window(&mut b);
        let e: String = r.expect_err("credit_window accepted a flow with no key window entry").to_string();
        assert!(e.contains("differ"), "{e}");
    }

    #[test]
    fn on_a_hand_built_flow_the_credited_window_rewrites_byte_for_byte() {
        let mut b: Bf = hand_with(true);
        credit_window(&mut b).unwrap();
        assert!(get_flow(&b).events.iter().any(|e| e.name == MARK));
        let w: Vec<u8> = b.write().unwrap();
        let back: Bf = Bf::parse(&w).unwrap();
        assert_eq!(back, b);
        assert_eq!(back.write().unwrap(), w);
    }

    #[test]
    fn the_game_key_window_starts_at_the_credit_chain_and_every_end_goes_to_its_old_start() {
        let Some(r) = real() else { return };
        let old: Bf = game_flow(&r);
        let mut b: Bf = old.clone();
        credit_window(&mut b).unwrap();
        check_chain(&old, &b);
    }

    #[test]
    fn the_game_key_window_sets_only_the_next_door_flag_and_never_the_key_count() {
        let Some(r) = real() else { return };
        let old: Bf = game_flow(&r);
        let start: u16 = entry(get_flow(&old), WINDOW_ENTRY).main;
        assert_eq!(get_flow(&old).events[usize::from(start)].name, OLD_MAIN);
        let mut b: Bf = old.clone();
        credit_window(&mut b).unwrap();
        let mut s: Sim = game_sim(&r, &b);
        check_credit(&mut s, OLD_MAIN);
    }

    #[test]
    fn a_second_credit_window_on_the_game_flow_adds_nothing() {
        let Some(r) = real() else { return };
        let mut b: Bf = game_flow(&r);
        credit_window(&mut b).unwrap();
        let once: Bf = b.clone();
        credit_window(&mut b).unwrap();
        assert_eq!(b, once);
        assert_eq!(get_flow(&b).events.iter().filter(|e| e.name == MARK).count(), 1);
    }

    #[test]
    fn the_credited_game_flow_rewrites_byte_for_byte() {
        let Some(r) = real() else { return };
        let mut b: Bf = game_flow(&r);
        credit_window(&mut b).unwrap();
        assert!(get_flow(&b).events.iter().any(|e| e.name == MARK));
        let w: Vec<u8> = b.write().unwrap();
        let back: Bf = Bf::parse(&w).unwrap();
        assert_eq!(back, b);
        assert_eq!(back.write().unwrap(), w);
    }

    fn sweep_credit() -> crate::debug_names::KeyCredit {
        crate::debug_names::KeyCredit {
            names: vec!["Obj_SmallKey_ForestTemple_Test".to_string()],
            label: "Small Key (Forest Temple)".to_string(),
            base: crate::dungeon_credit::KEY.to_string(),
            item: crate::gift_keys::Item::Small,
            dungeon: "ForestTemple",
            pack: None,
        }
    }

    fn quest() -> Vec<crate::quest_events::Ev> {
        vec![crate::quest_events::Ev { key: "Lacs", title: "Ganon's Key", after: "x", goal: crate::medal_gate::Goal::Medallions(6) }]
    }

    fn add_both(b: &mut Bf) {
        let _: usize = crate::debug_names::add_key_sweep(b, &[sweep_credit()]).unwrap();
        let _: usize = crate::key_log::add_get_check(b, &quest()).unwrap();
    }

    #[test]
    fn the_credit_the_key_sweep_and_the_get_check_each_run_once_in_either_order() {
        let Some(r) = real() else { return };
        let old: Bf = game_flow(&r);
        let mut plain: Bf = old.clone();
        add_both(&mut plain);
        let mut ps: Sim = game_sim(&r, &plain);
        let pf: Vec<Fin> = run_window(&mut ps, WINDOW_ENTRY, 0, Env::new());
        assert!(!pf.is_empty());
        for f in &pf {
            assert_eq!(calls(f, SWEEP_ENTRY), 1, "without the credit: the key sweep");
            assert_eq!(calls(f, crate::key_log::GET_CHECK), 1, "without the credit: the get check");
        }
        let mut first: Bf = old.clone();
        credit_window(&mut first).unwrap();
        add_both(&mut first);
        let mut last: Bf = old.clone();
        add_both(&mut last);
        credit_window(&mut last).unwrap();
        for (label, b) in [("credit first", &first), ("credit last", &last)] {
            let mut s: Sim = game_sim(&r, b);
            let fins: Vec<Fin> = run_window(&mut s, WINDOW_ENTRY, 0, Env::new());
            assert!(!fins.is_empty(), "{label}");
            for f in &fins {
                assert_eq!(reached(f, MARK), 1, "{label}: the credit chain");
                assert_eq!(calls(f, SWEEP_ENTRY), 1, "{label}: the key sweep");
                assert_eq!(calls(f, crate::key_log::GET_CHECK), 1, "{label}: the get check");
                assert_eq!(doors_set(f), want_after(0), "{label}");
                assert!(reached(f, OLD_MAIN) >= 1, "{label}: the old start");
            }
        }
    }

    #[test]
    fn only_case_four_of_the_window_switch_sets_a_door_flag() {
        let Some(r) = real() else { return };
        let mut b: Bf = game_flow(&r);
        credit_window(&mut b).unwrap();
        let f: &Flow = get_flow(&b);
        let by: &Event = f.events.iter().find(|e| e.name == "Event60").unwrap();
        let Kind::Switch { cases, .. } = &by.kind else { panic!("Event60 is not a switch") };
        let vals: Vec<u32> = cases.iter().map(|c| c.val).collect();
        assert!(vals.contains(&WINDOW_CASE));
        let mut s: Sim = game_sim(&r, &b);
        for v in vals {
            s.opts.answers.insert(PICK_QUERY.to_string(), v);
            let fins: Vec<Fin> = run_window(&mut s, "OpenGetWindow", 0, Env::new());
            assert!(!fins.is_empty(), "case {v:#x}");
            for f in &fins {
                if v == WINDOW_CASE {
                    assert_eq!(doors_set(f), want_after(0), "case {v:#x}");
                } else {
                    assert_eq!(doors_set(f), Vec::<String>::new(), "case {v:#x}");
                }
            }
        }
    }

    use crate::flow_extra::sim::granted;
    use crate::flow_locations::Choice;
    use crate::flow_sim::run::End;
    use std::collections::BTreeSet;

    const GAME_FILE: &str = "Event/EventFlow/MiniGame_SequentialChoiceTreasure.bfevfl.zs";
    const HANDOVER: (&str, &str) = ("NpcCommon", "NpcCommon_HandOver_NpcToPlayer_DisplayGet_NoDisplay");
    const RUPEE: &str = "PlayerStatus.CurrentRupee";
    const HAMMER: &str = "Item_Hammer";
    const HAMMER_ITEM: &str = "Megaton Hammer";
    const OLD_PASS: usize = 207;
    const ADD_KEY: usize = 33;
    const CALLER: usize = 32;
    const UNSUPPORTED: &str = "cannot be placed, its reward event is not supported";

    fn tcg_flow(r: &PathBuf) -> Bf {
        let mut rf: Romfs = Romfs::open(r).unwrap();
        Bf::parse(&rf.read_zs(GAME_FILE).unwrap()).unwrap()
    }

    fn tcg(b: &Bf) -> &Flow {
        b.flows.iter().find(|f| f.name == GAME_FLOW).unwrap()
    }

    fn edited_tcg(r: &PathBuf, actor: &str) -> (Bf, Bf) {
        let old: Bf = tcg_flow(r);
        let mut b: Bf = old.clone();
        salesman_flow(&mut b, actor).unwrap();
        (old, b)
    }

    fn next_of(k: &Kind) -> Vec<u16> {
        match k {
            Kind::Action { next, .. } | Kind::Join { next } | Kind::Sub { next, .. } => vec![*next],
            Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => cases.iter().map(|c| c.ev).collect(),
            Kind::Fork { join, forks } => forks.iter().copied().chain([*join]).collect(),
            Kind::Label { .. } => Vec::new(),
        }
    }

    fn reach_from(f: &Flow, start: u16) -> BTreeSet<u16> {
        let mut seen: BTreeSet<u16> = BTreeSet::new();
        let mut todo: Vec<u16> = vec![start];
        while let Some(at) = todo.pop() {
            if at == NONE || usize::from(at) >= f.events.len() || !seen.insert(at) {
                continue;
            }
            let k: &Kind = &f.events[usize::from(at)].kind;
            todo.extend(next_of(k));
            if let Kind::Sub { flow, entry, .. } | Kind::SubSwitch { flow, entry, .. } = k {
                if flow.is_empty() || flow == GAME_FLOW {
                    if let Some(e) = f.entries.iter().find(|e| &e.name == entry) {
                        todo.push(e.main);
                    }
                }
            }
        }
        seen
    }

    fn sub_of(k: &Kind) -> Option<(&str, &str)> {
        match k {
            Kind::Sub { flow, entry, .. } | Kind::SubSwitch { flow, entry, .. } => Some((flow.as_str(), entry.as_str())),
            _ => None,
        }
    }

    fn param<'a>(k: &'a Kind, key: &str) -> Option<&'a FVal> {
        k.params().and_then(|c| c.get(key))
    }

    fn check_salesman(old: &Bf, new: &Bf, actor: &str) {
        let o: &Flow = tcg(old);
        let f: &Flow = tcg(new);
        let base: usize = o.events.len();
        assert!(f.events.len() >= base);
        let offs: Vec<usize> = map_off(o);
        let [off] = offs.as_slice() else { panic!("the game flow sets {MAP_FLAG} false in {offs:?}") };
        for i in 0..base {
            if i != ADD_KEY && i != OLD_PASS && i != usize::from(entry(o, READY).main) && i != *off {
                assert_eq!(f.events[i], o.events[i], "event {i} changed");
            }
        }
        for e in &o.entries {
            if e.name != PASS_ENTRY && e.name != RETIRE && e.name != GIVEUP && e.name != START {
                assert_eq!(entry(f, &e.name), e, "{}", e.name);
            }
        }
        check_paid_end(old, new);
        assert_eq!(f.events[CALLER], o.events[CALLER]);
        let Kind::Sub { next, flow, entry: en, .. } = &f.events[CALLER].kind else { panic!("event {CALLER} is not the PassOnKey call") };
        assert_eq!((flow.as_str(), en.as_str(), *next), ("", PASS_ENTRY, 34));
        let pe: &Entry = entry(f, PASS_ENTRY);
        let sw: &Kind = &f.events[usize::from(pe.main)].kind;
        let Kind::Switch { actor: qa, query, cases, .. } = sw else { panic!("PassOnKey does not start at a switch: {sw:?}") };
        assert_eq!(f.actors[usize::from(*qa)].name, "GameDataActor");
        assert_eq!(f.actors[usize::from(*qa)].queries[usize::from(*query)], ASK);
        assert_eq!(text(sw, "GameDataName"), Some(SALESMAN_FLAG.to_string()));
        assert_eq!(cases.len(), 2, "{cases:?}");
        let yes: u16 = cases.iter().find(|c| c.val == 0).unwrap().ev;
        let no: u16 = cases.iter().find(|c| c.val == 1).unwrap().ev;
        for at in reach_from(f, yes) {
            let k: &Kind = &f.events[usize::from(at)].kind;
            assert!(!matches!(k, Kind::Action { .. } | Kind::Sub { .. } | Kind::SubSwitch { .. }), "the true case does more than end: {k:?}");
        }
        let set: &Kind = &f.events[usize::from(no)].kind;
        let Kind::Action { next: after, actor: sa, act, .. } = set else { panic!("the false case is not an action: {set:?}") };
        assert_eq!(f.actors[usize::from(*sa)].name, "GameDataActor");
        assert_eq!(f.actors[usize::from(*sa)].actions[usize::from(*act)], "EventTriggerSetGameDataBool");
        assert_eq!(text(set, "GameDataName"), Some(SALESMAN_FLAG.to_string()));
        assert!(truthy(set, "Value"), "{set:?}");
        let call: &Kind = &f.events[usize::from(*after)].kind;
        let Kind::Sub { next: end, flow: cf, entry: ce, .. } = call else { panic!("the flag set is not followed by a sub call: {call:?}") };
        assert_eq!((cf.as_str(), ce.as_str()), GIFT_SUB);
        assert_eq!(*end, NONE, "the gift call does not end the entry");
        assert_eq!(param(call, "ActorName"), Some(&FVal::Str(actor.to_string())));
        assert_eq!(param(call, "ASName"), Some(&FVal::Str("Wait".to_string())));
        assert_eq!(param(call, "Target"), Some(&FVal::Int(3)));
        assert_eq!(param(call, "NpcActorName"), Some(&FVal::Str(KEEPER.to_string())));
        assert_eq!(param(call, "NpcInstanceName"), Some(&FVal::Str(String::new())));
        assert_eq!(param(call, "Npc_EventStarter"), Some(&FVal::Actor(KEEPER.to_string(), String::new())));
        for at in reach_from(f, pe.main) {
            assert_ne!(sub_of(&f.events[usize::from(at)].kind), Some(HANDOVER), "event {at} still hands over");
        }
        let add: &Kind = &f.events[ADD_KEY].kind;
        let Kind::Action { actor: aa, act: ai, .. } = add else { panic!("event {ADD_KEY} is not an action: {add:?}") };
        assert_eq!(f.actors[usize::from(*aa)].actions[usize::from(*ai)], "EventTriggerAddOrSubGameDataInt");
        assert_eq!(text(add, "GameDataName"), Some(MINI_NUM.to_string()));
        assert_eq!(param(add, "Value"), Some(&FVal::Int(0)));
    }

    fn tcg_sim(r: &PathBuf, b: &Bf) -> Sim {
        let fl: HashMap<String, Flow> = HashMap::from([(GAME_FLOW.to_string(), tcg(b).clone())]);
        let mut s: Sim = crate::flow_extra::sim::sim(r, fl).unwrap();
        let h: u32 = s.db.reg(SALESMAN_FLAG);
        s.db.defs.insert(h, bool_def());
        s
    }

    fn play(s: &mut Sim, flag: bool) -> Vec<Fin> {
        let mut st: State = State::new();
        let hr: u32 = s.db.reg(RUPEE);
        st.v.insert(hr, V::I(10));
        let hf: u32 = s.db.reg(SALESMAN_FLAG);
        st.v.insert(hf, V::B(flag));
        let m: Mach = s.start(GAME_FLOW, "StartMinigame", st, Env::new()).unwrap();
        let fins: Vec<Fin> = s.explore(m);
        assert!(!fins.is_empty());
        for f in &fins {
            assert!(!matches!(f.end, End::Loop(_) | End::Fail(_) | End::Limit), "{:?}", f.end);
        }
        fins
    }

    fn keys_left(f: &Fin) -> Option<String> {
        f.m.writes.get(MINI_NUM).cloned()
    }

    fn keyless(f: &Fin) -> bool {
        matches!(keys_left(f).as_deref(), None | Some("0"))
    }

    fn gives(f: &Fin) -> i64 {
        f.m.gr.values().filter(|n| **n > 0).sum()
    }

    fn gift_call() -> String {
        format!("{}:{}", GIFT_SUB.0, GIFT_SUB.1)
    }

    fn calls_of(f: &Fin, what: &str) -> usize {
        lines(&f.m.log).iter().filter(|(_, t)| t.ends_with(&format!(" call {what}"))).count()
    }

    fn handover_call() -> String {
        format!("{}:{}", HANDOVER.0, HANDOVER.1)
    }

    fn pass_flow(first: Kind) -> Bf {
        let f: Flow = Flow {
            name: GAME_FLOW.to_string(),
            actors: vec![hand_actor("GameDataActor", &["EventTriggerSetGameDataBool", "EventTriggerAddOrSubGameDataInt"], &["EventQueryIsGameDataBool"])],
            events: vec![Event { name: "Event67".to_string(), kind: first }],
            entries: vec![Entry { name: PASS_ENTRY.to_string(), subs: vec![0], vars: Vec::new(), main: 0, pad: 0 }],
        };
        Bf { ver: [0, 4, 0, 0], bom: 0xFEFF, shift: 3, pad: 0, name: GAME_FLOW.to_string(), flows: vec![f], tls: Vec::new() }
    }

    fn handover(item: &str) -> Kind {
        Kind::Sub {
            next: NONE,
            params: Some(Cont { items: vec![("ReceiveItem".to_string(), FVal::Str(item.to_string())), ("NpcActorName".to_string(), FVal::Str(KEEPER.to_string()))] }),
            flow: HANDOVER.0.to_string(),
            entry: HANDOVER.1.to_string(),
        }
    }

    fn differs(b: &mut Bf, what: &str) {
        let r: Res<()> = salesman_flow(b, HAMMER);
        let e: String = r.expect_err(&format!("salesman_flow accepted {what}")).to_string();
        assert!(e.contains("differ"), "{what}: {e}");
    }

    fn on_data() -> Data {
        super::with(crate::bombchu_bag::pool::with(crate::slice::treasure::with(Data::load().unwrap(), true), crate::bombchu_bag::Bag::None), true)
    }

    fn plando_seed(item: &str, name: &str) -> SeedFile {
        let d: Data = Data::load().unwrap();
        let o: GenOpts = GenOpts { plando: vec![crate::slice::plando::parse(&format!("{SALESMAN}={item}")).unwrap()], ..GenOpts::default() };
        let g: Generated = generate_data(&d, &with(true), name, &o).unwrap();
        assert_eq!(g.seed_file.placements.get(SALESMAN).map(|s| s.as_str()), Some(item));
        g.seed_file
    }

    fn want_actor(d: &Data, item: &str) -> String {
        let a: String = d.item(item).and_then(|i| i.actor.clone()).unwrap();
        crate::slice::flow_pool::dest_form(d, item, SALESMAN, a)
    }

    fn targets(d: &Data, seed: &SeedFile) -> Res<(Vec<crate::slice::edit::Target>, usize, Vec<Choice>)> {
        crate::slice::chest_targets::targets(d, seed)
    }

    fn short_dir(tag: &str) -> PathBuf {
        let p: PathBuf = std::env::temp_dir().join(format!("otk4{tag}{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    fn mod_file(b: &crate::slice::edit::Built) -> PathBuf {
        b.root.join("romfs").join(GAME_FILE.replace('/', std::path::MAIN_SEPARATOR_STR))
    }

    #[test]
    fn salesman_actor_is_the_dest_form_of_the_placed_item() {
        let d: Data = on_data();
        let s: SeedFile = plando_seed(HAMMER_ITEM, "tk4 actor hammer");
        let a: String = salesman_actor(&d, &s).unwrap();
        assert_eq!(a, want_actor(&d, HAMMER_ITEM));
        assert!(!a.is_empty());
    }

    #[test]
    fn salesman_actor_of_a_shuffled_key_is_the_minigame_key() {
        let d: Data = on_data();
        let s: SeedFile = plando_seed(KEY_ITEM, "tk4 actor key");
        let a: String = salesman_actor(&d, &s).unwrap();
        assert_eq!(a, want_actor(&d, KEY_ITEM));
        assert_eq!(a, KEY_ACTOR);
    }

    #[test]
    fn salesman_actor_is_an_error_with_nothing_at_the_salesman_or_an_actorless_item() {
        let d: Data = on_data();
        let g: Generated = generate_data(&Data::load().unwrap(), &Settings::default(), "tk4 none", &GenOpts::default()).unwrap();
        assert!(!g.seed_file.placements.contains_key(SALESMAN));
        assert!(salesman_actor(&d, &g.seed_file).is_err());
        let bare: &str = d.items.iter().find(|i| i.actor.is_none()).map(|i| i.name.as_str()).unwrap();
        let mut s: SeedFile = plando_seed(HAMMER_ITEM, "tk4 actor bare");
        s.placements.insert(SALESMAN.to_string(), bare.to_string());
        assert!(salesman_actor(&d, &s).is_err(), "{bare}");
    }

    #[test]
    fn salesman_flow_rejects_a_pass_on_key_entry_that_does_not_hand_over_the_minigame_key() {
        differs(&mut pass_flow(handover("Item_Other")), "a hand over of another item");
        differs(
            &mut pass_flow(Kind::Action { next: NONE, actor: 0, act: 0, params: Some(Cont { items: vec![("GameDataName".to_string(), FVal::Str("X".to_string()))] }) }),
            "an action at the start",
        );
        differs(
            &mut pass_flow(Kind::Sub { next: NONE, params: Some(Cont { items: vec![("ReceiveItem".to_string(), FVal::Str(KEY_ACTOR.to_string()))] }), flow: "NpcCommon".to_string(), entry: "NpcCommon_HandOver_Other".to_string() }),
            "another sub",
        );
        let mut none: Bf = pass_flow(handover(KEY_ACTOR));
        none.flows[0].entries[0].name = "SomethingElse".to_string();
        differs(&mut none, "a flow with no PassOnKey entry");
    }

    #[test]
    fn the_game_salesman_flow_gives_the_item_once_behind_the_flag() {
        let Some(r) = real() else { return };
        let (old, b): (Bf, Bf) = edited_tcg(&r, HAMMER);
        let o: &Flow = tcg(&old);
        let Kind::Sub { .. } = &o.events[OLD_PASS].kind else { panic!("the game's event {OLD_PASS} is not a sub") };
        assert_eq!(sub_of(&o.events[OLD_PASS].kind), Some(HANDOVER));
        assert_eq!(text(&o.events[OLD_PASS].kind, "ReceiveItem"), Some(KEY_ACTOR.to_string()));
        assert_eq!(usize::from(entry(o, PASS_ENTRY).main), OLD_PASS);
        assert_eq!(param(&o.events[ADD_KEY].kind, "Value"), Some(&FVal::Int(1)));
        check_salesman(&old, &b, HAMMER);
    }

    #[test]
    fn the_game_salesman_flow_with_the_minigame_key_calls_the_gift_with_the_key() {
        let Some(r) = real() else { return };
        let (old, b): (Bf, Bf) = edited_tcg(&r, KEY_ACTOR);
        check_salesman(&old, &b, KEY_ACTOR);
    }

    #[test]
    fn a_game_flow_whose_pass_on_key_hands_over_another_item_is_an_error() {
        let Some(r) = real() else { return };
        let mut b: Bf = tcg_flow(&r);
        let i: usize = b.flows.iter().position(|f| f.name == GAME_FLOW).unwrap();
        let k: &mut Kind = &mut b.flows[i].events[OLD_PASS].kind;
        let c: &mut Cont = k.params_mut().unwrap();
        let slot: &mut (String, FVal) = c.items.iter_mut().find(|(n, _)| n == "ReceiveItem").unwrap();
        slot.1 = FVal::Str("Item_Other".to_string());
        differs(&mut b, "the game flow with another ReceiveItem");
    }

    #[test]
    fn the_edited_game_salesman_flow_rewrites_byte_for_byte() {
        let Some(r) = real() else { return };
        let (old, b): (Bf, Bf) = edited_tcg(&r, HAMMER);
        assert_ne!(b, old);
        let w: Vec<u8> = b.write().unwrap();
        let back: Bf = Bf::parse(&w).unwrap();
        assert_eq!(back, b);
        assert_eq!(back.write().unwrap(), w);
    }

    #[test]
    fn the_first_paid_game_takes_ten_rupees_and_gives_the_item_once_with_no_key_count() {
        let Some(r) = real() else { return };
        let (_, b): (Bf, Bf) = edited_tcg(&r, HAMMER);
        let mut s: Sim = tcg_sim(&r, &b);
        for f in play(&mut s, false) {
            assert_eq!(f.m.writes.get(RUPEE).map(|x| x.as_str()), Some("0"), "{:?}", f.m.writes);
            assert_eq!(calls_of(&f, &gift_call()), 1, "the gift sub is not called once");
            assert_eq!(granted(&f, HAMMER), 1, "{:?}", f.m.gr);
            assert_eq!(gives(&f), 1, "{:?}", f.m.gr);
            assert_eq!(f.m.writes.get(SALESMAN_FLAG).map(|x| x.as_str()), Some("true"), "{:?}", f.m.writes);
            assert!(keyless(&f), "{MINI_NUM} = {:?}", keys_left(&f));
            assert_eq!(calls_of(&f, &handover_call()), 0);
        }
    }

    #[test]
    fn a_later_paid_game_takes_ten_rupees_and_gives_nothing() {
        let Some(r) = real() else { return };
        let (_, b): (Bf, Bf) = edited_tcg(&r, HAMMER);
        let mut s: Sim = tcg_sim(&r, &b);
        for f in play(&mut s, true) {
            assert_eq!(f.m.writes.get(RUPEE).map(|x| x.as_str()), Some("0"), "{:?}", f.m.writes);
            assert_eq!(calls_of(&f, &gift_call()), 0);
            assert_eq!(calls_of(&f, &handover_call()), 0);
            assert_eq!(gives(&f), 0, "{:?}", f.m.gr);
            assert!(keyless(&f), "{MINI_NUM} = {:?}", keys_left(&f));
        }
    }

    #[test]
    fn a_shuffled_key_at_the_salesman_is_given_by_the_gift_sub_and_adds_no_key_count() {
        let Some(r) = real() else { return };
        let (_, b): (Bf, Bf) = edited_tcg(&r, KEY_ACTOR);
        let mut s: Sim = tcg_sim(&r, &b);
        for f in play(&mut s, false) {
            assert_eq!(f.m.writes.get(RUPEE).map(|x| x.as_str()), Some("0"), "{:?}", f.m.writes);
            assert_eq!(calls_of(&f, &gift_call()), 1, "the gift sub is not called once");
            assert_eq!(calls_of(&f, &handover_call()), 0);
            assert!(keyless(&f), "{MINI_NUM} = {:?}", keys_left(&f));
        }
    }

    #[test]
    fn the_unedited_game_flow_raises_the_key_count_in_the_simulator() {
        let Some(r) = real() else { return };
        let b: Bf = tcg_flow(&r);
        let mut s: Sim = tcg_sim(&r, &b);
        for f in play(&mut s, false) {
            assert_eq!(keys_left(&f).as_deref(), Some("1"), "{:?}", f.m.writes);
            assert_eq!(calls_of(&f, &handover_call()), 1);
            assert_eq!(calls_of(&f, &gift_call()), 0);
        }
    }

    #[test]
    fn with_the_setting_on_targets_accept_the_salesman_with_his_key_or_another_item_and_make_no_flow_choice() {
        let d: Data = on_data();
        for (item, name) in [(KEY_ITEM, "tk4 targets key"), (HAMMER_ITEM, "tk4 targets hammer")] {
            let s: SeedFile = plando_seed(item, name);
            let r: Res<(Vec<crate::slice::edit::Target>, usize, Vec<Choice>)> = targets(&d, &s);
            let (ts, _, cs): (Vec<crate::slice::edit::Target>, usize, Vec<Choice>) = r.unwrap_or_else(|e| panic!("{item}: {e}"));
            assert!(!cs.iter().any(|c| c.location == SALESMAN), "{item}: {:?}", cs.iter().map(|c| &c.location).collect::<Vec<_>>());
            assert!(!ts.iter().any(|t| t.name == SALESMAN), "{item}");
        }
    }

    #[test]
    fn with_the_setting_off_a_placement_at_the_salesman_is_still_unsupported() {
        let d: Data = Data::load().unwrap();
        let g: Generated = generate_data(&d, &Settings::default(), "tk4 off targets", &GenOpts::default()).unwrap();
        let mut s: SeedFile = g.seed_file;
        assert!(!s.placements.contains_key(SALESMAN));
        s.placements.insert(SALESMAN.to_string(), KEY_ITEM.to_string());
        let bagless = || crate::bombchu_bag::pool::with(Data::load().unwrap(), crate::bombchu_bag::Bag::None);
        for dd in [bagless(), super::with(bagless(), false)] {
            let r: Res<(Vec<crate::slice::edit::Target>, usize, Vec<Choice>)> = targets(&dd, &s);
            let e: String = r.err().expect("a placement at the Salesman was accepted with the setting off").to_string();
            assert!(e.contains(UNSUPPORTED), "{e}");
            assert!(e.contains(SALESMAN), "{e}");
        }
    }

    #[test]
    fn with_the_setting_on_a_build_with_an_item_at_the_salesman_succeeds_without_the_generic_grant() {
        let Some(r) = real() else { return };
        let s: SeedFile = plando_seed(HAMMER_ITEM, "tk4 build on");
        let out: PathBuf = short_dir("on");
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&s, &r, &out, "tk4", crate::modpack::Host::Eden).unwrap();
        let p: PathBuf = mod_file(&b);
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let raw: Vec<u8> = if p.is_file() { rf.zs.decompress(&std::fs::read(&p).unwrap()).unwrap() } else { rf.read_zs(GAME_FILE).unwrap() };
        println!("mod writes {GAME_FLOW}: {}", p.is_file());
        let bf: Bf = Bf::parse(&raw).unwrap();
        let f: &Flow = tcg(&bf);
        let want: String = want_actor(&on_data(), HAMMER_ITEM);
        for e in &f.events {
            assert_ne!(text(&e.kind, "ReceiveItem"), Some(want.clone()), "{} hands over the placed item through the generic grant", e.name);
        }
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn with_default_settings_the_build_does_not_write_the_minigame_flow() {
        let Some(r) = real() else { return };
        let g: Generated = generate_data(&Data::load().unwrap(), &Settings::default(), "tk4 build off", &GenOpts::default()).unwrap();
        let out: PathBuf = short_dir("off");
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &r, &out, "tk4", crate::modpack::Host::Eden).unwrap();
        let p: PathBuf = mod_file(&b);
        assert!(b.root.join("romfs").is_dir());
        assert!(!p.is_file(), "{}", p.display());
        let _ = std::fs::remove_dir_all(&out);
    }

    fn rows_of(rf: &mut Romfs, t: &str) -> Vec<crate::byml::Node> {
        let y: crate::byml::Byml = crate::byml::Byml::parse(&rf.read_zs(t).unwrap()).unwrap();
        y.root.as_arr().unwrap().to_vec()
    }

    fn field(n: &crate::byml::Node, k: &str) -> String {
        n.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
    }

    fn list_of(n: &crate::byml::Node, k: &str) -> Vec<String> {
        n.get(k).and_then(|v| v.as_arr()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default()
    }

    #[test]
    fn the_rows_that_reach_the_salesman_load_the_gift_flow() {
        let Some(r) = real() else { return };
        let b: Bf = tcg_flow(&r);
        let f: &Flow = tcg(&b);
        let pass: Vec<String> = f
            .entries
            .iter()
            .filter(|e| reach_from(f, e.main).iter().any(|at| sub_of(&f.events[usize::from(*at)].kind) == Some(("", PASS_ENTRY))))
            .map(|e| e.name.clone())
            .collect();
        println!("entries that reach {PASS_ENTRY}: {pass:?}");
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let set: Vec<crate::byml::Node> = rows_of(&mut rf, crate::progressive::SETTING_TABLE);
        let ana: Vec<crate::byml::Node> = rows_of(&mut rf, crate::progressive::ANALYZED_TABLE);
        let mut found: Vec<(String, String, Vec<String>)> = Vec::new();
        for row in &set {
            let (id, rw): (String, crate::event_chests::resolve::Row) = crate::event_chests::resolve::row_of(row);
            if rw.stem != GAME_FLOW {
                continue;
            }
            let subs: Vec<String> = ana.iter().find(|a| field(a, "__RowId") == id).map(|a| list_of(a, crate::flow_extra::analyzed::SUBS)).unwrap_or_default();
            println!("row {id} entry {} subs {subs:?}", rw.entry);
            found.push((id, rw.entry, subs));
        }
        let starting: Vec<&(String, String, Vec<String>)> = found.iter().filter(|(_, e, _)| pass.contains(e)).collect();
        assert!(!starting.is_empty(), "no row starts an entry that reaches {PASS_ENTRY}: {found:?}");
        for (id, e, subs) in starting {
            assert!(subs.iter().any(|s| s == GIFT_SUB.0), "row {id} (entry {e}) does not load {}: {subs:?}", GIFT_SUB.0);
        }
    }

    use crate::ainb::Ainb;
    use crate::byml::{Byml, Node};
    use crate::placement::hash_of;
    use crate::rsizetable::Rst;
    use crate::slice::edit::Built;
    use std::sync::OnceLock;

    const DOOR_GYAML: &str = "Obj_HrlCity_Shop_Door_A_01";
    const LOCK_GYAML: &str = "Obj_HrlCity_Shop_DoorChainLock_A_01";
    const OTHER: u64 = 4242;
    const ROOM_EVENT: &str = "MiniGame_ChoiceTreasure_Open";
    const ARROWS: &str = "Arrows (10)";
    const RUPEE_1: &str = "Rupee (Treasure Chest Game) (1)";
    const FOREST_KEY: &str = "Small Key (Forest Temple)";
    const AWAY_AREAS: [&str; 4] = ["KF ", "LW ", "HF ", "Kak "];

    fn room_name(i: usize) -> String {
        format!("Market Treasure Chest Game Room {} {}", i / 2 + 1, if i % 2 == 0 { "Top" } else { "Bottom" })
    }

    fn hand_actor_node(gyaml: &str, hash: u64, x: f32) -> Node {
        Node::Map(vec![
            ("Gyaml".to_string(), Node::Str(gyaml.to_string())),
            ("Hash".to_string(), Node::U64(hash)),
            ("Translate".to_string(), Node::Arr(vec![Node::F32(x), Node::F32(0.0), Node::F32(0.0)])),
        ])
    }

    fn hand_market() -> Byml {
        let mut acts: Vec<Node> = Vec::new();
        for n in 0..6 {
            acts.push(hand_actor_node(DOOR_GYAML, DOORS[n], 100.0 - n as f32 * 10.0));
            acts.push(hand_actor_node(LOCK_GYAML, LOCKS[n], 100.0 - n as f32 * 10.0));
        }
        acts.push(hand_actor_node("Obj_Other", OTHER, 0.0));
        let mut chest: Node = hand_actor_node("Obj_HrlCity_Shop_TBox_A_01", ROOMS[0], 5.0);
        chest.set(
            "Dynamic",
            Node::Map(vec![
                ("Drop__DropActor".to_string(), Node::Str(KEY_ACTOR.to_string())),
                (crate::slice::treasure::VIEW.to_string(), Node::Str("Obj_MiniGame_SmallKey_View".to_string())),
                ("GetEventName".to_string(), Node::Str("MiniGame_ChoiceTreasure_OpenHitTreasureBox".to_string())),
                (crate::slice::treasure::REPEAT_OPEN.to_string(), Node::Bool(true)),
            ]),
        );
        acts.push(chest);
        Byml { root: Node::Map(vec![("Actors".to_string(), Node::Arr(acts))]), version: 7, big: false }
    }

    fn actors(y: &Byml) -> &[Node] {
        y.root.get("Actors").and_then(|a| a.as_arr()).unwrap()
    }

    fn actor_of(y: &Byml, h: u64) -> Node {
        actors(y).iter().find(|a| hash_of(a) == Some(h)).cloned().unwrap_or_else(|| panic!("no actor {h}"))
    }

    fn ntext(n: &Node, k: &str) -> String {
        n.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string()
    }

    fn dyn_of(y: &Byml, h: u64) -> Node {
        actor_of(y, h).get("Dynamic").cloned().unwrap_or_else(|| panic!("actor {h} has no Dynamic"))
    }

    fn check_presence(a: &Node, n: usize) {
        let p: &Node = a.get("Presence").unwrap_or_else(|| panic!("door or lock {n} has no Presence: {a:?}"));
        assert_eq!(p.get("FlagName"), Some(&Node::Str(door_flag(n))), "{n}");
        assert_eq!(p.get("IsCheckLazy"), Some(&Node::Bool(false)), "{n}");
        assert_eq!(p.get("IsNegation"), Some(&Node::Bool(true)), "{n}");
        let Node::Map(m) = p else { panic!("Presence of {n} is not a map") };
        assert_eq!(m.len(), 3, "{n}: {m:?}");
    }

    fn without_presence(a: &Node) -> Node {
        let mut c: Node = a.clone();
        c.remove("Presence");
        c
    }

    fn check_gated(old: &Byml, new: &Byml) {
        let o: &[Node] = actors(old);
        let f: &[Node] = actors(new);
        assert_eq!(o.len(), f.len());
        for n in 1..=6 {
            check_presence(&actor_of(new, DOORS[n - 1]), n);
            check_presence(&actor_of(new, LOCKS[n - 1]), n);
        }
        for (a, b) in o.iter().zip(f) {
            let h: u64 = hash_of(a).unwrap_or(0);
            if DOORS.contains(&h) || LOCKS.contains(&h) {
                assert_eq!(without_presence(b), without_presence(a), "{h} changed beyond its Presence");
            } else {
                assert_eq!(b, a, "actor {h} changed");
            }
        }
        let mut back: Byml = new.clone();
        back.root.set("Actors", Node::Arr(o.to_vec()));
        let mut base: Byml = old.clone();
        base.root.set("Actors", Node::Arr(o.to_vec()));
        assert_eq!(back, base, "the file changed outside its actors");
    }

    fn game_market(r: &PathBuf) -> Byml {
        let mut rf: Romfs = Romfs::open(r).unwrap();
        Byml::parse(&rf.read_zs(MARKET).unwrap()).unwrap()
    }

    fn x_of(a: &Node) -> f32 {
        match a.get("Translate").and_then(|t| t.as_arr()).and_then(|t| t.first()) {
            Some(Node::F32(x)) => *x,
            Some(Node::F64(x)) => *x as f32,
            other => panic!("no x: {other:?}"),
        }
    }

    #[test]
    fn gate_doors_on_a_hand_built_market_gates_the_twelve_doors_and_locks_in_order() {
        let old: Byml = hand_market();
        let mut y: Byml = old.clone();
        let n: usize = gate_doors(&mut y).unwrap();
        assert_eq!(n, 12);
        check_gated(&old, &y);
    }

    #[test]
    fn gate_doors_with_a_missing_hash_is_an_error_that_says_the_game_files_differ() {
        for h in [DOORS[0], LOCKS[5]] {
            let mut y: Byml = hand_market();
            let list: &mut Vec<Node> = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).unwrap();
            list.retain(|a| hash_of(a) != Some(h));
            let e: String = gate_doors(&mut y).expect_err(&format!("gate_doors accepted a market without {h}")).to_string();
            assert!(e.contains("differ"), "{h}: {e}");
        }
    }

    #[test]
    fn gate_doors_with_a_wrong_actor_is_an_error_that_says_the_game_files_differ() {
        for (h, bad) in [(DOORS[2], LOCK_GYAML), (LOCKS[3], DOOR_GYAML), (DOORS[5], "Obj_Other")] {
            let mut y: Byml = hand_market();
            let list: &mut Vec<Node> = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).unwrap();
            let a: &mut Node = list.iter_mut().find(|a| hash_of(a) == Some(h)).unwrap();
            a.set("Gyaml", Node::Str(bad.to_string()));
            let e: String = gate_doors(&mut y).expect_err(&format!("gate_doors accepted {h} as {bad}")).to_string();
            assert!(e.contains("differ"), "{h}: {e}");
        }
    }

    #[test]
    fn gate_doors_on_a_door_that_already_has_a_presence_is_an_error_that_says_the_game_files_differ() {
        for h in [DOORS[1], LOCKS[4]] {
            let mut y: Byml = hand_market();
            let list: &mut Vec<Node> = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).unwrap();
            let a: &mut Node = list.iter_mut().find(|a| hash_of(a) == Some(h)).unwrap();
            a.set("Presence", Node::Map(vec![("FlagName".to_string(), Node::Str("Other_Flag".to_string())), ("IsCheckLazy".to_string(), Node::Bool(false)), ("IsNegation".to_string(), Node::Bool(false))]));
            let e: String = gate_doors(&mut y).expect_err(&format!("gate_doors accepted {h} with a Presence of its own")).to_string();
            assert!(e.contains("differ"), "{h}: {e}");
        }
    }

    #[test]
    fn the_setting_on_adds_the_salesman_as_one_more_flow_candidate() {
        let d: Data = Data::load().unwrap();
        let off: Plan = plan(&Settings::default()).unwrap();
        let on: Plan = plan(&with(true)).unwrap();
        let w0: World = world_with(&d, &off.logic()).unwrap();
        let w1: World = world_with(&d, &on.logic()).unwrap();
        let n0: usize = pick(&d, &w0, &off).flow;
        let n1: usize = pick(&d, &w1, &on).flow;
        assert_eq!(n1, n0 + 1, "flow candidates off {n0}, on {n1}");
    }

    #[test]
    fn set_view_on_a_room_chest_sets_the_view_and_turns_off_repeat_open() {
        let mut y: Byml = hand_market();
        assert_eq!(set_view(&mut y, ROOMS[0], "Item_Hammer", ""), 1);
        let d: Node = dyn_of(&y, ROOMS[0]);
        assert_eq!(ntext(&d, crate::slice::treasure::VIEW), crate::slice::treasure::view_of("Item_Hammer"));
        assert_eq!(d.get(crate::slice::treasure::REPEAT_OPEN), Some(&Node::Bool(false)));
        let mut k: Byml = hand_market();
        assert_eq!(set_view(&mut k, ROOMS[0], KEY_ACTOR, ""), 1);
        assert_eq!(ntext(&dyn_of(&k, ROOMS[0]), crate::slice::treasure::VIEW), KEY_ACTOR);
        assert_eq!(dyn_of(&k, ROOMS[0]).get(crate::slice::treasure::REPEAT_OPEN), Some(&Node::Bool(false)));
    }

    #[test]
    fn set_view_outside_the_room_chests_changes_nothing() {
        let old: Byml = hand_market();
        let mut y: Byml = old.clone();
        assert_eq!(set_view(&mut y, crate::slice::treasure::FIRST, "Item_Hammer", ""), 0);
        assert_eq!(set_view(&mut y, OTHER, "Item_Hammer", ""), 0);
        assert_eq!(set_view(&mut y, DOORS[0], "Item_Hammer", ""), 0);
        assert_eq!(y, old);
    }

    #[test]
    fn the_game_market_doors_and_locks_are_the_shop_doors_ordered_from_the_entrance() {
        let Some(r) = real() else { return };
        let y: Byml = game_market(&r);
        for n in 0..6 {
            let door: Node = actor_of(&y, DOORS[n]);
            let lock: Node = actor_of(&y, LOCKS[n]);
            assert_eq!(ntext(&door, "Gyaml"), DOOR_GYAML, "door {}", n + 1);
            assert_eq!(ntext(&lock, "Gyaml"), LOCK_GYAML, "lock {}", n + 1);
            let (dx, lx): (f32, f32) = (x_of(&door), x_of(&lock));
            println!("door {} x {dx} lock x {lx}", n + 1);
            assert!((dx - lx).abs() <= 1.0, "door {} at {dx}, lock at {lx}", n + 1);
        }
        let dx: Vec<f32> = DOORS.iter().map(|h| x_of(&actor_of(&y, *h))).collect();
        assert!(dx.windows(2).all(|w| w[1] < w[0]), "{dx:?}");
        for h in DOORS.iter().chain(LOCKS.iter()) {
            assert!(actor_of(&y, *h).get("Presence").is_none(), "{h} already has a Presence in the game");
        }
        let lx: Vec<f32> = LOCKS.iter().map(|h| x_of(&actor_of(&y, *h))).collect();
        assert!(lx.windows(2).all(|w| w[1] < w[0]), "{lx:?}");
    }

    #[test]
    fn gate_doors_on_the_game_market_gates_the_twelve_and_changes_nothing_else() {
        let Some(r) = real() else { return };
        let old: Byml = game_market(&r);
        let mut y: Byml = old.clone();
        assert_eq!(gate_doors(&mut y).unwrap(), 12);
        check_gated(&old, &y);
        let w: Vec<u8> = y.write().unwrap();
        assert_eq!(Byml::parse(&w).unwrap(), y);
    }

    #[test]
    fn the_game_room_chests_drop_the_catalog_items() {
        let Some(r) = real() else { return };
        let y: Byml = game_market(&r);
        let d: Data = Data::load().unwrap();
        let rows: Vec<&crate::catalog::Loc> = d.cat.locs.iter().filter(|l| is_room(&l.name)).collect();
        assert_eq!(rows.len(), 10);
        for l in rows {
            let h: u64 = l.refs[0].hash;
            assert!(ROOMS.contains(&h), "{}", l.name);
            let dy: Node = dyn_of(&y, h);
            println!("{}: {:?}", l.name, dy);
            assert_eq!(ntext(&dy, "Drop__DropActor"), l.item, "{}", l.name);
        }
    }

    #[test]
    fn set_view_on_the_game_room_chests_sets_one_view_each() {
        let Some(r) = real() else { return };
        for (i, h) in ROOMS.iter().enumerate() {
            let mut y: Byml = game_market(&r);
            assert_eq!(set_view(&mut y, *h, "Item_Hammer", ""), 1, "{}", room_name(i));
            let d: Node = dyn_of(&y, *h);
            assert_eq!(ntext(&d, crate::slice::treasure::VIEW), "Item_Hammer", "{}", room_name(i));
            assert_eq!(d.get(crate::slice::treasure::REPEAT_OPEN), Some(&Node::Bool(false)), "{}", room_name(i));
        }
    }

    fn f32_b(a: &Ainb) -> f32 {
        assert_eq!(a.el_name(3), "OperateCompareF32");
        let g: usize = a.find_in(3, 2, "F32_B").unwrap();
        let v: Vec<u8> = a.input(2, g).unwrap().val;
        f32::from_le_bytes([v[0], v[1], v[2], v[3]])
    }

    #[test]
    fn the_box_shuffle_graph_is_a_loose_file_comparing_with_a_half() {
        let Some(r) = real() else { return };
        let rf: Romfs = Romfs::open(&r).unwrap();
        let loose: bool = rf.has(SHUFFLE_GRAPH).unwrap();
        let packed: bool = rf.has(&format!("{SHUFFLE_GRAPH}.zs")).unwrap();
        println!("{SHUFFLE_GRAPH}: loose {loose}, zs {packed}");
        assert!(loose);
        assert!(!packed);
        let a: Ainb = Ainb::parse(&rf.read(SHUFFLE_GRAPH).unwrap()).unwrap();
        assert_eq!(f32_b(&a), 0.5);
    }

    struct Build {
        seed: SeedFile,
        b: Built,
    }

    fn mod_rel(b: &Built, rel: &str) -> PathBuf {
        rel.split('/').fold(b.root.join("romfs"), |a, s| a.join(s))
    }

    fn mod_raw(rf: &mut Romfs, b: &Built, rel: &str) -> Option<Vec<u8>> {
        let p: PathBuf = mod_rel(b, rel);
        if !p.is_file() {
            return None;
        }
        let z: Vec<u8> = std::fs::read(&p).unwrap();
        Some(if rel.ends_with(".zs") { rf.zs.decompress(&z).unwrap() } else { z })
    }

    fn make(r: &PathBuf, s: &Settings, seed: &str, plando: &[String], tag: &str) -> Build {
        let d: Data = Data::load().unwrap();
        let o: GenOpts = GenOpts { plando: plando.iter().map(|p| crate::slice::plando::parse(p).unwrap()).collect(), ..GenOpts::default() };
        let g: Generated = generate_data(&d, s, seed, &o).unwrap();
        let out: PathBuf = std::env::temp_dir().join(format!("otk5{tag}{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        let b: Built = crate::slice::edit::build_for(&g.seed_file, r, &out, "tk5", crate::modpack::Host::Eden).unwrap();
        Build { seed: g.seed_file, b }
    }

    fn mix_settings() -> Settings {
        on_with(&[("shuffle_smallkeys", Value::s("keysanity"))])
    }

    fn mix_plando() -> Vec<String> {
        vec![
            format!("{}={KEY_ITEM}", room_name(0)),
            format!("{}={RUPEE_1}", room_name(1)),
            format!("{}={FOREST_KEY}", room_name(2)),
            format!("{}={HAMMER_ITEM}", room_name(3)),
            format!("{}={ARROWS}", crate::slice::treasure::LOC),
        ]
    }

    fn mix() -> Option<(PathBuf, &'static Build)> {
        let r: PathBuf = real()?;
        static B: OnceLock<Build> = OnceLock::new();
        let b: &'static Build = B.get_or_init(|| make(&r, &mix_settings(), "tk5 mix", &mix_plando(), "mix"));
        Some((r, b))
    }

    fn away() -> Option<(PathBuf, &'static Build)> {
        let r: PathBuf = real()?;
        static B: OnceLock<Build> = OnceLock::new();
        let b: &'static Build = B.get_or_init(|| {
            let s: Settings = with(true);
            let plando: Vec<String> = away_spots(&s).iter().map(|l| format!("{l}={KEY_ITEM}")).collect();
            make(&r, &s, "tk5 away", &plando, "away")
        });
        Some((r, b))
    }

    fn away_spots(s: &Settings) -> Vec<String> {
        let d: Data = Data::load().unwrap();
        let pr: Prep = prepare(&d, s, "tk5 away", &[]).unwrap();
        let mut out: Vec<String> = pr
            .pk
            .free
            .iter()
            .map(|l| pr.w.locs[*l].name.clone())
            .filter(|n| AWAY_AREAS.iter().any(|a| n.starts_with(a)) && n.ends_with("Chest") && d.cat.by_name(n).is_some_and(|l| l.kind == "chest"))
            .collect();
        out.sort();
        out.truncate(6);
        assert_eq!(out.len(), 6, "{out:?}");
        out
    }

    fn off() -> Option<(PathBuf, &'static Build)> {
        let r: PathBuf = real()?;
        static B: OnceLock<Build> = OnceLock::new();
        let b: &'static Build = B.get_or_init(|| make(&r, &Settings::default(), "a", &[], "off"));
        Some((r, b))
    }

    fn mod_market(r: &PathBuf, b: &Built) -> Byml {
        let mut rf: Romfs = Romfs::open(r).unwrap();
        Byml::parse(&mod_raw(&mut rf, b, MARKET).expect("the mod has no Market file")).unwrap()
    }

    fn mod_flow(r: &PathBuf, b: &Built, rel: &str) -> Bf {
        let mut rf: Romfs = Romfs::open(r).unwrap();
        Bf::parse(&mod_raw(&mut rf, b, rel).unwrap_or_else(|| panic!("the mod has no {rel}"))).unwrap()
    }

    fn line_actor(b: &Built, name: &str) -> String {
        b.chests.iter().find(|c| c.name == name).map(|c| c.new_actor.clone()).unwrap_or_else(|| panic!("the build has no chest line for {name}"))
    }

    fn room_actor(x: &Build, name: &str) -> String {
        let d: Data = Data::load().unwrap();
        let row: &crate::catalog::Loc = d.cat.by_name(name).unwrap();
        let placed: &String = x.seed.placements.get(name).unwrap_or_else(|| panic!("{name} is not placed"));
        let colors: crate::key_colors::Colors = crate::key_colors::Colors::new(&plan(&Settings::decode(&x.seed.settings_string).unwrap().settings).unwrap().keys);
        match x.b.chests.iter().find(|c| c.name == name) {
            Some(c) => crate::key_colors::place::given(&d, &x.seed, colors, name, &c.new_actor).unwrap_or_else(|| c.new_actor.clone()),
            None => {
                assert_eq!(placed, &row.vanilla, "{name} holds {placed} and has no chest line");
                row.item.clone()
            }
        }
    }

    fn check_rooms(r: &PathBuf, x: &Build, pins: &[(usize, &str)]) {
        let y: Byml = mod_market(r, &x.b);
        for (i, h) in ROOMS.iter().enumerate() {
            let name: String = room_name(i);
            let placed: &String = x.seed.placements.get(&name).unwrap_or_else(|| panic!("{name} is not placed"));
            let want: String = room_actor(x, &name);
            let d: Node = dyn_of(&y, *h);
            assert_eq!(ntext(&d, "Drop__DropActor"), want, "{name} holding {placed}");
            assert!(!ntext(&d, "GetEventName").starts_with(ROOM_EVENT), "{name} still starts {}", ntext(&d, "GetEventName"));
            assert_eq!(d.get(crate::slice::treasure::REPEAT_OPEN), Some(&Node::Bool(false)), "{name}");
            let view: String = if want == KEY_ACTOR { KEY_ACTOR.to_string() } else { crate::slice::treasure::view_for(&want, placed) };
            assert_eq!(ntext(&d, crate::slice::treasure::VIEW), view, "{name}");
        }
        for (i, a) in pins {
            assert_eq!(&room_actor(x, &room_name(*i)), a, "{}", room_name(*i));
        }
        for (l, _) in x.seed.placements.iter().filter(|(l, it)| is_room(l) && it.as_str() == KEY_ITEM) {
            assert_eq!(room_actor(x, l), KEY_ACTOR, "{l}");
        }
    }

    fn reaches_entry_call(f: &Flow, from: u16, want: &str) -> bool {
        reach_from(f, from).iter().any(|at| matches!(&f.events[usize::from(*at)].kind, Kind::Sub { entry, .. } | Kind::SubSwitch { entry, .. } if entry == want))
    }

    #[test]
    fn a_mixed_build_puts_the_placed_items_in_the_ten_room_chests_which_open_once() {
        let Some((r, x)) = mix() else { return };
        assert_eq!(x.seed.placements.get(&room_name(0)).map(|s| s.as_str()), Some(KEY_ITEM));
        assert_eq!(x.seed.placements.get(&room_name(1)).map(|s| s.as_str()), Some(RUPEE_1));
        check_rooms(&r, x, &[(0, KEY_ACTOR), (1, "TBox_Rupee_Green"), (3, HAMMER)]);
    }

    #[test]
    fn a_mixed_build_gates_the_doors_in_the_market_file() {
        let Some((r, x)) = mix() else { return };
        let y: Byml = mod_market(&r, &x.b);
        for n in 1..=6 {
            check_presence(&actor_of(&y, DOORS[n - 1]), n);
            check_presence(&actor_of(&y, LOCKS[n - 1]), n);
        }
    }

    #[test]
    fn a_mixed_build_keeps_the_reward_and_bombchu_alley_edits_in_the_market_file() {
        let Some((r, x)) = mix() else { return };
        let y: Byml = mod_market(&r, &x.b);
        let arrows: String = line_actor(&x.b, crate::slice::treasure::LOC);
        let first: Node = dyn_of(&y, crate::slice::treasure::FIRST);
        assert_eq!(ntext(&first, "Drop__DropActor"), arrows);
        assert_eq!(ntext(&first, "GetEventName"), crate::slice::treasure::guard_event(&arrows));
        for h in crate::bombchu_open::MAPS[0].1 {
            let p: Node = actor_of(&y, *h).get("Presence").cloned().unwrap();
            assert_eq!(ntext(&p, "FlagName"), crate::bombchu_open::ALWAYS, "{h}");
        }
    }

    #[test]
    fn a_mixed_build_has_the_salesman_edit_and_the_reward_guard_in_the_minigame_flow() {
        let Some((r, x)) = mix() else { return };
        let bf: Bf = mod_flow(&r, &x.b, GAME_FILE);
        let f: &Flow = tcg(&bf);
        let pe: &Entry = entry(f, PASS_ENTRY);
        let k: &Kind = &f.events[usize::from(pe.main)].kind;
        assert!(matches!(k, Kind::Switch { .. }), "PassOnKey starts at {k:?}");
        assert_eq!(text(k, "GameDataName"), Some(SALESMAN_FLAG.to_string()));
        let arrows: String = line_actor(&x.b, crate::slice::treasure::LOC);
        let guard: String = format!("{}_AmmoGuard_{arrows}", crate::slice::treasure::ENTRY);
        assert!(f.entries.iter().any(|e| e.name == guard), "no {guard}: {:?}", f.entries.iter().map(|e| &e.name).collect::<Vec<_>>());
    }

    #[test]
    fn a_mixed_build_credits_the_key_window_and_short_gets_keep_case_four_on_it() {
        let Some((r, x)) = mix() else { return };
        let bf: Bf = mod_flow(&r, &x.b, crate::ap::WINDOW_FILE);
        let f: &Flow = get_flow(&bf);
        let mark: usize = f.events.iter().position(|e| e.name == MARK).expect("no credit chain in the mod's GetPouchContent");
        let start: u16 = entry(f, WINDOW_ENTRY).main;
        assert!(reach_from(f, start).contains(&(mark as u16)), "the key window entry does not reach {MARK}");
        let by: &Event = f.events.iter().find(|e| e.name == "Event60").unwrap();
        let Kind::Switch { cases, .. } = &by.kind else { panic!("Event60 is not a switch") };
        let c: &Case = cases.iter().find(|c| c.val == WINDOW_CASE).expect("Event60 has no case 0x4");
        assert!(reaches_entry_call(f, c.ev, WINDOW_ENTRY), "case 0x4 no longer leads to {WINDOW_ENTRY}");
    }

    #[test]
    fn a_mixed_build_starts_the_dungeon_key_credit_in_its_room_chest() {
        let Some((r, x)) = mix() else { return };
        assert_eq!(x.seed.placements.get(&room_name(2)).map(|s| s.as_str()), Some(FOREST_KEY));
        let y: Byml = mod_market(&r, &x.b);
        let d: Node = dyn_of(&y, ROOMS[2]);
        assert!(ntext(&d, "GetEventName").starts_with(crate::dungeon_credit::EVENT_PREFIX), "{}", ntext(&d, "GetEventName"));
    }

    #[test]
    fn a_mixed_build_passes_flow_loads() {
        let Some((r, x)) = mix() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let w: Option<(crate::staging::Out, crate::flow_extra::analyzed::Added)> = crate::flow_extra::analyzed::worked(&mut rf, &x.b.root.join("romfs")).unwrap();
        assert!(w.is_none(), "{:?}", w.map(|(_, a)| crate::flow_extra::analyzed::lines(&a)));
    }

    #[test]
    fn a_mixed_build_adds_each_tcg_flag_once_as_a_saved_bool() {
        let Some((r, x)) = mix() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let y: Byml = Byml::parse(&mod_raw(&mut rf, &x.b, crate::chest_slot::LIST).expect("the mod has no game data list")).unwrap();
        let rows: &[Node] = y.root.get("Data").and_then(|d| d.get("Bool")).and_then(|b| b.as_arr()).unwrap();
        for n in flags() {
            let h: u32 = crate::ap::saved::hash(&n);
            let found: Vec<&Node> = rows.iter().filter(|r| r.get("Hash") == Some(&Node::U32(h))).collect();
            assert_eq!(found.len(), 1, "{n}");
            assert_eq!(found[0].get("SaveFileIndex"), Some(&Node::I32(crate::ap::saved::SAVED)), "{n}");
            assert_eq!(found[0].get("DefaultValue"), Some(&Node::Bool(false)), "{n}");
        }
    }

    #[test]
    fn a_mixed_build_grows_the_size_entry_of_every_grown_file() {
        let Some((r, x)) = mix() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let van: Rst = crate::rsizetable::load(&mut rf).unwrap();
        let modt: Rst = Rst::parse(&mod_raw(&mut rf, &x.b, crate::rsizetable::TABLE_PATH).expect("the mod has no size table")).unwrap();
        let mut grown: Vec<&str> = Vec::new();
        for f in [MARKET, GAME_FILE, crate::ap::WINDOW_FILE, crate::chest_slot::LIST, SHUFFLE_GRAPH, USEN] {
            let new: usize = mod_raw(&mut rf, &x.b, f).unwrap_or_else(|| panic!("the mod has no {f}")).len();
            let old: usize = if f.ends_with(".zs") { rf.read_zs(f).unwrap().len() } else { rf.read(f).unwrap().len() };
            let (a, z): (u32, u32) = (van.get(f).unwrap_or_else(|| panic!("{f} has no size entry")), modt.get(f).unwrap_or_else(|| panic!("{f} has no mod size entry")));
            println!("{f}: {old} -> {new}, entry {a} -> {z}");
            if new > old {
                grown.push(f);
                assert!(z as u64 >= new as u64, "{f} {z} {new}");
                assert!(z as u64 >= a as u64 + crate::rsizetable::align(new as u64) - crate::rsizetable::align(old as u64), "{f} {a} {z} {old} {new}");
            } else {
                assert!(z >= a, "{f}");
            }
        }
        assert!(grown.contains(&crate::chest_slot::LIST), "{grown:?}");
    }

    #[test]
    fn a_mixed_build_sets_the_box_shuffle_threshold_and_changes_nothing_else_in_the_graph() {
        let Some((r, x)) = mix() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let got: Vec<u8> = mod_raw(&mut rf, &x.b, SHUFFLE_GRAPH).expect("the mod has no box shuffle graph");
        let a: Ainb = Ainb::parse(&got).unwrap();
        assert_eq!(f32_b(&a), -1.0);
        let mut want: Ainb = Ainb::parse(&rf.read(SHUFFLE_GRAPH).unwrap()).unwrap();
        assert_eq!(f32_b(&want), 0.5);
        let g: usize = want.find_in(3, 2, "F32_B").unwrap();
        want.set_in_val(2, g, &(-1.0f32).to_le_bytes()).unwrap();
        assert_eq!(got, want.write().unwrap());
    }

    #[test]
    fn a_build_with_all_six_keys_away_from_the_market_succeeds_with_the_rooms_edited() {
        let Some((r, x)) = away() else { return };
        let keys: Vec<String> = x.seed.placements.iter().filter(|(_, i)| i.as_str() == KEY_ITEM).map(|(l, _)| l.clone()).collect();
        assert_eq!(keys.len(), 6, "{keys:?}");
        println!("keys at {keys:?}");
        assert!(!x.seed.placements.iter().any(|(l, i)| i == KEY_ITEM && l.starts_with("Market Treasure Chest Game")));
        check_rooms(&r, x, &[]);
        let y: Byml = mod_market(&r, &x.b);
        for n in 1..=6 {
            check_presence(&actor_of(&y, DOORS[n - 1]), n);
        }
    }

    #[test]
    fn a_build_with_the_setting_on_passes_flow_loads() {
        let Some((r, x)) = away() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let w: Option<(crate::staging::Out, crate::flow_extra::analyzed::Added)> = crate::flow_extra::analyzed::worked(&mut rf, &x.b.root.join("romfs")).unwrap();
        assert!(w.is_none(), "{:?}", w.map(|(_, a)| crate::flow_extra::analyzed::lines(&a)));
        let bf: Bf = mod_flow(&r, &x.b, GAME_FILE);
        assert_eq!(text(&tcg(&bf).events[usize::from(entry(tcg(&bf), PASS_ENTRY).main)].kind, "GameDataName"), Some(SALESMAN_FLAG.to_string()));
    }

    fn files_under(p: &std::path::Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(p).unwrap() {
            let q: PathBuf = e.unwrap().path();
            if q.is_dir() {
                files_under(&q, out);
            } else {
                out.push(q);
            }
        }
    }

    #[test]
    fn with_the_setting_off_no_written_file_names_a_tcg_flag() {
        let Some((r, x)) = off() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut all: Vec<PathBuf> = Vec::new();
        files_under(&x.b.root, &mut all);
        assert!(!all.is_empty());
        let needle: &[u8] = b"OOTRR_TCG_";
        for p in &all {
            let z: Vec<u8> = std::fs::read(p).unwrap();
            let raw: Vec<u8> = if p.extension().is_some_and(|e| e == "zs") { rf.zs.decompress(&z).unwrap() } else { z };
            assert!(!raw.windows(needle.len()).any(|w| w == needle), "{} names a tcg flag", p.display());
        }
    }

    #[test]
    fn with_the_setting_off_the_market_doors_and_room_chests_stay_as_in_the_game_and_the_graph_is_not_written() {
        let Some((r, x)) = off() else { return };
        let game: Byml = game_market(&r);
        let y: Byml = mod_market(&r, &x.b);
        for h in DOORS.iter().chain(LOCKS.iter()).chain(ROOMS.iter()) {
            assert_eq!(actor_of(&y, *h), actor_of(&game, *h), "{h}");
        }
        assert!(!mod_rel(&x.b, SHUFFLE_GRAPH).exists());
        assert!(!mod_rel(&x.b, &format!("{SHUFFLE_GRAPH}.zs")).exists());
    }


    const RETIRE: &str = "RetireCheck";
    const READY: &str = "Ready_Npc_Hylia_022_Shop_Child_Talk";
    const END_ENTRY: &str = "MiniGame_SequentialChoiceTreasure_End";
    const BACK: &str = "BackMove_Check";
    const TALK_03: &str = "EventFlowMsg/Npc_Hylia_022_Shop_Child:Talk_03";
    const TALK_08: &str = "EventFlowMsg/Npc_Hylia_022_Shop_Child:Talk_08";
    const TALK_59: &str = "EventFlowMsg/Npc_Hylia_022_Shop_Child:Talk_59";
    const HAS_RUPEE: &str = "EventQueryHasRuppe";

    fn talk(next: u16, actor: u16, id: &str) -> Kind {
        Kind::Action { next, actor, act: 0, params: Some(Cont { items: vec![("MessageId".to_string(), FVal::Str(id.to_string())), ("IsWaitEnd".to_string(), FVal::Bool(1))] }) }
    }

    fn ev(name: &str, kind: Kind) -> Event {
        Event { name: name.to_string(), kind }
    }

    fn ent(name: &str, main: u16, subs: Vec<u16>) -> Entry {
        Entry { name: name.to_string(), subs, vars: Vec::new(), main, pad: 0 }
    }

    const START: &str = "StartMinigame";
    const MAP_FLAG: &str = "UI_MapMenuIsUnvisibleByLsPush";

    fn map_set(next: u16, on: bool) -> Kind {
        Kind::Action {
            next,
            actor: 0,
            act: 0,
            params: Some(Cont { items: vec![("GameDataName".to_string(), FVal::Str(MAP_FLAG.to_string())), ("Value".to_string(), FVal::Bool(u32::from(on))), ("Index".to_string(), FVal::Int(-1))] }),
        }
    }

    fn quit_flow() -> Bf {
        let add: Cont = Cont { items: vec![("GameDataName".to_string(), FVal::Str(MINI_NUM.to_string())), ("Index".to_string(), FVal::Int(-1)), ("Value".to_string(), FVal::Int(1))] };
        let mark: Cont = Cont { items: vec![("GameDataName".to_string(), FVal::Str("Hand_End".to_string())), ("Index".to_string(), FVal::Int(-1)), ("Value".to_string(), FVal::Bool(1))] };
        let f: Flow = Flow {
            name: GAME_FLOW.to_string(),
            actors: vec![
                hand_actor("GameDataActor", &["EventTriggerSetGameDataBool", "EventTriggerAddOrSubGameDataInt"], &["EventQueryIsGameDataBool"]),
                hand_actor("Npc_EventStarter", &["EventTalk"], &[]),
                hand_actor(KEEPER, &["EventTalk"], &[]),
                hand_actor("PouchSystemActor", &[], &[HAS_RUPEE]),
            ],
            events: vec![
                ev("Event67", handover(KEY_ACTOR)),
                ev("Event31", Kind::Action { next: NONE, actor: 0, act: 1, params: Some(add) }),
                ev("Event245", talk(3, 2, TALK_59)),
                ev("Event76", Kind::Sub { next: NONE, params: None, flow: String::new(), entry: END_ENTRY.to_string() }),
                ev("Event20", Kind::Action { next: NONE, actor: 0, act: 0, params: Some(mark) }),
                ev("Event0", Kind::Sub { next: 6, params: None, flow: String::new(), entry: BACK.to_string() }),
                ev("Event14", talk(7, 2, TALK_03)),
                ev("Event24", Kind::Switch { actor: 3, query: 0, cases: vec![Case { val: 0, ev: NONE }, Case { val: 1, ev: NONE }], params: None }),
                ev("Event150", talk(NONE, 1, TALK_08)),
                ev("Event215", Kind::Join { next: NONE }),
                ev("Event242", Kind::Sub { next: 11, params: Some(Cont { items: vec![("FirstGreeting_MesageId".to_string(), FVal::Str(TALK_10.to_string()))] }), flow: GREET.0.to_string(), entry: GREET.1.to_string() }),
                ev("Event129", Kind::Sub { next: NONE, params: None, flow: String::new(), entry: RETIRE.to_string() }),
                ev("Event194", map_set(NONE, false)),
                ev("Event202", map_set(14, true)),
                ev("Event57", Kind::Sub { next: 12, params: None, flow: String::new(), entry: BACK.to_string() }),
            ],
            entries: vec![
                ent(PASS_ENTRY, 0, vec![0]),
                ent(RETIRE, 2, vec![3]),
                ent(END_ENTRY, 4, Vec::new()),
                ent(READY, 5, vec![5]),
                ent(BACK, 9, Vec::new()),
                ent("Playing_Npc_Hylia_022_Shop_Child_Talk", 8, Vec::new()),
                ent(GIVEUP, 10, vec![10, 11]),
                ent(START, 13, vec![14]),
            ],
        };
        Bf { ver: [0, 4, 0, 0], bom: 0xFEFF, shift: 3, pad: 0, name: GAME_FLOW.to_string(), flows: vec![f], tls: Vec::new() }
    }

    fn quit_hand() -> (Bf, Bf) {
        let old: Bf = quit_flow();
        let mut b: Bf = old.clone();
        salesman_flow(&mut b, HAMMER).unwrap();
        (old, b)
    }

    fn talks_08(f: &Flow) -> Vec<usize> {
        (0..f.events.len()).filter(|&i| text(&f.events[i].kind, "MessageId").as_deref() == Some(TALK_08)).collect()
    }

    fn flag_asks(f: &Flow) -> usize {
        f.events.iter().filter(|e| matches!(e.kind, Kind::Switch { .. }) && text(&e.kind, "GameDataName").as_deref() == Some(SALESMAN_FLAG)).count()
    }

    fn end_calls(f: &Flow) -> usize {
        f.events.iter().filter(|e| sub_of(&e.kind) == Some(("", END_ENTRY))).count()
    }

    fn flag_switch(f: &Flow, at: u16, what: &str) -> (u16, u16) {
        let k: &Kind = &f.events[usize::from(at)].kind;
        let Kind::Switch { actor, query, cases, .. } = k else { panic!("{what} is not a switch: {k:?}") };
        assert_eq!(f.actors[usize::from(*actor)].name, "GameDataActor", "{what}");
        assert_eq!(f.actors[usize::from(*actor)].queries[usize::from(*query)], ASK, "{what}");
        assert_eq!(text(k, "GameDataName"), Some(SALESMAN_FLAG.to_string()), "{what}");
        assert_eq!(cases.len(), 2, "{what}: {cases:?}");
        let yes: u16 = cases.iter().find(|c| c.val == 0).unwrap().ev;
        let no: u16 = cases.iter().find(|c| c.val == 1).unwrap().ev;
        (yes, no)
    }

    fn check_retire(old: &Bf, new: &Bf) {
        let o: &Flow = tcg(old);
        let f: &Flow = tcg(new);
        let oe: &Entry = entry(o, RETIRE);
        let ne: &Entry = entry(f, RETIRE);
        let (yes, no): (u16, u16) = flag_switch(f, ne.main, "the start of RetireCheck");
        assert_eq!(no, oe.main, "the unset case of RetireCheck does not go to its old start");
        assert_eq!(text(&o.events[usize::from(oe.main)].kind, "MessageId"), Some(TALK_59.to_string()));
        let k: &Kind = &f.events[usize::from(yes)].kind;
        let Kind::Sub { next, flow, entry: en, .. } = k else { panic!("the set case of RetireCheck is not a sub call: {k:?}") };
        assert_eq!((flow.as_str(), en.as_str(), *next), ("", END_ENTRY, NONE));
        assert!(usize::from(yes) >= o.events.len(), "the End call is not a new event");
        assert_eq!(ne.subs.iter().filter(|&&s| s == yes).count(), 1, "RetireCheck subs {:?}", ne.subs);
        for s in &oe.subs {
            assert!(ne.subs.contains(s), "RetireCheck lost sub {s}");
        }
    }

    fn check_ready(old: &Bf, new: &Bf) {
        let o: &Flow = tcg(old);
        let f: &Flow = tcg(new);
        let oe: &Entry = entry(o, READY);
        let ne: &Entry = entry(f, READY);
        assert_eq!(ne.main, oe.main, "the Ready entry does not start at the same event");
        let ok: &Kind = &o.events[usize::from(oe.main)].kind;
        let nk: &Kind = &f.events[usize::from(ne.main)].kind;
        let Kind::Sub { next: old_next, params: op, flow: of, entry: oen } = ok else { panic!("the game's Ready start is not a sub: {ok:?}") };
        let Kind::Sub { next: sw, params: np, flow: nf, entry: nen } = nk else { panic!("the Ready start is not a sub: {nk:?}") };
        assert_eq!((nf, nen, np), (of, oen, op));
        assert_eq!((nf.as_str(), nen.as_str()), ("", BACK));
        let (yes, no): (u16, u16) = flag_switch(f, *sw, "the event after BackMove_Check");
        assert_eq!(no, *old_next, "the unset case does not go to the old next of the Ready start");
        let olds: Vec<usize> = talks_08(o);
        let [t8] = olds.as_slice() else { panic!("the game flow has {} Talk_08 events", olds.len()) };
        let src: &Kind = &o.events[*t8].kind;
        let Kind::Action { actor: sa, act: si, params: sp, .. } = src else { panic!("{src:?}") };
        assert_eq!(o.actors[usize::from(*sa)].name, "Npc_EventStarter");
        assert_eq!(o.actors[usize::from(*sa)].actions[usize::from(*si)], "EventTalk");
        let k: &Kind = &f.events[usize::from(yes)].kind;
        let Kind::Action { next, actor, act, params } = k else { panic!("the set case is not an action: {k:?}") };
        assert!(usize::from(yes) >= o.events.len(), "the Talk_08 line is not a new event");
        assert_eq!(f.actors[usize::from(*actor)].name, "Npc_EventStarter");
        assert_eq!(f.actors[usize::from(*actor)].actions[usize::from(*act)], "EventTalk");
        assert_eq!(params, sp, "the new line is not a copy of the game's Talk_08");
        assert_eq!(*next, NONE, "the Talk_08 copy does not end the entry");
        assert_eq!(talks_08(f).len(), 2, "Talk_08 is not copied exactly once");
    }

    fn check_quit(old: &Bf, new: &Bf) {
        check_retire(old, new);
        check_ready(old, new);
        assert_eq!(flag_asks(tcg(old)), 0);
        assert_eq!(flag_asks(tcg(new)), 4, "PassOnKey, RetireCheck, Ready and the door talk should each ask the flag once");
        assert_eq!(end_calls(tcg(new)), end_calls(tcg(old)) + 3, "RetireCheck, the door talk and the end of the paid game should each add one End entry call");
    }

    fn quit_sim(b: &Bf) -> Sim {
        let db: Db = Db::from_defs(vec![(SALESMAN_FLAG, bool_def()), ("Hand_End", bool_def()), (MAP_FLAG, bool_def()), (MINI_NUM, Def { ty: Ty::Int, dv: V::I(0), vals: Vec::new(), exp: Vec::new() })]);
        let mut m: Mem = Mem::default();
        m.flows.insert(GAME_FLOW.to_string(), tcg(b).clone());
        m.flows.insert(GREET.0.to_string(), greet_stub());
        Sim::new(db, Box::new(m), Opts::default())
    }

    fn greet_stub() -> Flow {
        Flow { name: GREET.0.to_string(), actors: Vec::new(), events: vec![ev("Event0", Kind::Join { next: NONE })], entries: vec![ent(GREET.1, 0, Vec::new())] }
    }

    fn run_at(s: &mut Sim, at: &str, flag: bool) -> Vec<Fin> {
        let fins: Vec<Fin> = run_loose(s, at, flag);
        for f in &fins {
            assert!(!matches!(f.end, End::Loop(_) | End::Fail(_) | End::Limit), "{at} flag {flag}: {:?}", f.end);
        }
        fins
    }

    fn run_loose(s: &mut Sim, at: &str, flag: bool) -> Vec<Fin> {
        let mut st: State = State::new();
        let h: u32 = s.db.reg(SALESMAN_FLAG);
        st.v.insert(h, V::B(flag));
        let m: Mach = s.start(GAME_FLOW, at, st, Env::new()).unwrap();
        let fins: Vec<Fin> = s.explore(m);
        assert!(!fins.is_empty(), "{at} flag {flag}");
        fins
    }

    fn says(f: &Fin, id: &str) -> usize {
        lines(&f.m.log).iter().filter(|(_, t)| t == &format!("message {id}") || t.starts_with(&format!("message {id} ("))).count()
    }

    fn asks_rupees(f: &Fin) -> bool {
        lines(&f.m.log).iter().any(|(_, t)| t.contains(HAS_RUPEE))
    }

    fn end_call() -> String {
        format!("{GAME_FLOW}:{END_ENTRY}")
    }

    fn check_quit_runs(s: &mut Sim) {
        for f in run_at(s, RETIRE, true) {
            assert!(calls_of(&f, &end_call()) >= 1, "RetireCheck with the flag set never reaches the End entry");
            assert_eq!(says(&f, TALK_59), 0, "RetireCheck with the flag set still asks Talk_59");
        }
        for f in run_at(s, RETIRE, false) {
            assert!(says(&f, TALK_59) >= 1, "RetireCheck with the flag unset does not ask Talk_59");
        }
        for f in run_at(s, READY, true) {
            assert_eq!(says(&f, TALK_08), 1, "Ready with the flag set does not say Talk_08 once");
            assert_eq!(says(&f, TALK_03), 0, "Ready with the flag set still offers Talk_03");
            assert!(!asks_rupees(&f), "Ready with the flag set still asks {HAS_RUPEE}");
        }
        let unset: Vec<Fin> = run_loose(s, READY, false);
        assert!(unset.iter().any(|f| says(f, TALK_03) >= 1 || asks_rupees(f)), "Ready with the flag unset never reaches the pay offer");
        for f in &unset {
            assert_eq!(says(f, TALK_08), 0, "Ready with the flag unset says Talk_08");
        }
    }

    #[test]
    fn on_a_hand_built_flow_retire_check_ends_the_game_quietly_when_the_salesman_flag_is_set() {
        let (old, b): (Bf, Bf) = quit_hand();
        check_retire(&old, &b);
    }

    #[test]
    fn on_a_hand_built_flow_the_salesman_says_talk_08_instead_of_the_pay_offer_when_the_flag_is_set() {
        let (old, b): (Bf, Bf) = quit_hand();
        check_ready(&old, &b);
        check_quit(&old, &b);
    }

    #[test]
    fn on_a_hand_built_flow_the_simulator_skips_the_quit_question_and_the_pay_offer_only_with_the_flag() {
        let (_, b): (Bf, Bf) = quit_hand();
        let mut s: Sim = quit_sim(&b);
        check_quit_runs(&mut s);
    }

    #[test]
    fn the_game_salesman_flow_skips_the_quit_question_and_the_pay_offer_behind_the_flag() {
        let Some(r) = real() else { return };
        let (old, b): (Bf, Bf) = edited_tcg(&r, HAMMER);
        check_quit(&old, &b);
    }

    #[test]
    fn in_the_simulator_the_game_flow_skips_the_quit_question_and_the_pay_offer_only_with_the_flag() {
        let Some(r) = real() else { return };
        let (_, b): (Bf, Bf) = edited_tcg(&r, HAMMER);
        let mut s: Sim = tcg_sim(&r, &b);
        check_quit_runs(&mut s);
    }

    #[test]
    fn in_the_simulator_the_unedited_game_flow_asks_talk_59_and_offers_to_pay() {
        let Some(r) = real() else { return };
        let b: Bf = tcg_flow(&r);
        let mut s: Sim = tcg_sim(&r, &b);
        for f in run_at(&mut s, RETIRE, false) {
            assert!(says(&f, TALK_59) >= 1);
        }
        let fins: Vec<Fin> = run_loose(&mut s, READY, false);
        assert!(fins.iter().any(|f| says(f, TALK_03) >= 1 || asks_rupees(f)));
    }

    const FIELD_KEYS: &str = "DungeonInfo.FinalBattleField.SmallKeyNum";

    fn int_set(f: &Flow, k: &Kind) -> Option<i32> {
        let Kind::Action { actor, act, .. } = k else { return None };
        let a: &Actor = f.actors.get(usize::from(*actor))?;
        if a.name != "GameDataActor" || a.actions.get(usize::from(*act)).map(|s| s.as_str()) != Some("EventTriggerSetGameDataInt") {
            return None;
        }
        if text(k, "GameDataName").as_deref() != Some(FIELD_KEYS) {
            return None;
        }
        match param(k, "Value") {
            Some(FVal::Int(v)) => Some(*v),
            other => panic!("the {FIELD_KEYS} set has no Int value: {other:?}"),
        }
    }

    fn branch_sets(f: &Flow, from: u16, stop: u16) -> Vec<i32> {
        let mut out: Vec<i32> = Vec::new();
        let mut at: u16 = from;
        let mut steps: usize = 0;
        while at != stop {
            assert!(at != NONE && usize::from(at) < f.events.len(), "the door branch ends before the old window start");
            assert!(steps <= f.events.len(), "the door branch loops");
            let k: &Kind = &f.events[usize::from(at)].kind;
            out.extend(int_set(f, k));
            at = match k {
                Kind::Action { next, .. } | Kind::Sub { next, .. } | Kind::Join { next } => *next,
                _ => panic!("the door branch has a {k:?} before the old window start"),
            };
            steps += 1;
        }
        out
    }

    fn check_field_keys(old: &Bf, new: &Bf) {
        let o: &Flow = get_flow(old);
        let f: &Flow = get_flow(new);
        let stop: u16 = entry(o, WINDOW_ENTRY).main;
        let mut at: u16 = entry(f, WINDOW_ENTRY).main;
        for n in 1..=6 {
            let k: &Kind = &f.events[usize::from(at)].kind;
            let Kind::Switch { cases, .. } = k else { panic!("step {n} is not a switch: {k:?}") };
            assert_eq!(text(k, "GameDataName"), Some(door(n)));
            let yes: u16 = cases.iter().find(|c| c.val == 0).unwrap().ev;
            let no: u16 = cases.iter().find(|c| c.val == 1).unwrap().ev;
            let sets: Vec<i32> = branch_sets(f, no, stop);
            assert_eq!(sets, vec![i32::try_from(n).unwrap()], "the branch that sets {} does not set {FIELD_KEYS} to {n} once", door(n));
            at = yes;
        }
        let all: usize = f.events.iter().filter(|e| int_set(f, &e.kind).is_some()).count();
        assert_eq!(all, 6, "the flow sets {FIELD_KEYS} in {all} places and not six");
        assert_eq!(o.events.iter().filter(|e| int_set(o, &e.kind).is_some()).count(), 0);
    }

    fn field_sim(b: &Bf) -> Sim {
        let mut s: Sim = hand_sim(b);
        let h: u32 = s.db.reg(FIELD_KEYS);
        s.db.defs.insert(h, Def { ty: Ty::Int, dv: V::I(0), vals: Vec::new(), exp: Vec::new() });
        s
    }

    fn check_field_runs(s: &mut Sim) {
        let fins: Vec<Fin> = run_window(s, WINDOW_ENTRY, 2, Env::new());
        assert!(!fins.is_empty());
        for f in &fins {
            assert_eq!(f.m.writes.get(FIELD_KEYS).map(|x| x.as_str()), Some("3"), "{:?}", f.m.writes);
        }
        for f in run_window(s, WINDOW_ENTRY, 6, Env::new()) {
            assert_eq!(f.m.writes.get(FIELD_KEYS), None, "all six doors open: {:?}", f.m.writes);
        }
    }

    #[test]
    fn on_a_hand_built_flow_each_door_branch_sets_the_field_key_count_to_its_door_number() {
        let old: Bf = hand_with(true);
        let mut b: Bf = old.clone();
        credit_window(&mut b).unwrap();
        check_field_keys(&old, &b);
    }

    #[test]
    fn on_a_hand_built_flow_with_two_doors_open_the_window_sets_the_field_key_count_to_three() {
        let mut b: Bf = hand_with(true);
        credit_window(&mut b).unwrap();
        let mut s: Sim = field_sim(&b);
        check_field_runs(&mut s);
    }

    #[test]
    fn the_game_key_window_sets_the_field_key_count_to_the_door_number_on_each_branch() {
        let Some(r) = real() else { return };
        let old: Bf = game_flow(&r);
        let mut b: Bf = old.clone();
        credit_window(&mut b).unwrap();
        check_field_keys(&old, &b);
    }

    #[test]
    fn in_the_simulator_the_game_key_window_with_two_doors_open_sets_the_field_key_count_to_three() {
        let Some(r) = real() else { return };
        let mut b: Bf = game_flow(&r);
        credit_window(&mut b).unwrap();
        let mut s: Sim = game_sim(&r, &b);
        check_field_runs(&mut s);
    }

    fn past_ints(f: &Flow, from: u16) -> u16 {
        let mut at: u16 = from;
        while let Some(Kind::Action { next, .. }) = f.events.get(usize::from(at)).map(|e| &e.kind).filter(|k| int_set(f, k).is_some()) {
            at = *next;
        }
        at
    }

    const GIVEUP: &str = "MiniGame_SequentialChoiceTreasure_GiveupTalk_TryOpenDoor";
    const GREET: (&str, &str) = ("InitTalk", "InitTalk_OnEvent_NoCamera");
    const TALK_10: &str = "EventFlowMsg/Npc_Hylia_022_Shop_Child:Talk_10";

    fn greet_call() -> String {
        format!("{}:{}", GREET.0, GREET.1)
    }

    fn check_giveup(old: &Bf, new: &Bf) {
        let o: &Flow = tcg(old);
        let f: &Flow = tcg(new);
        let oe: &Entry = entry(o, GIVEUP);
        let ne: &Entry = entry(f, GIVEUP);
        let ok: &Kind = &o.events[usize::from(oe.main)].kind;
        assert_eq!(sub_of(ok), Some(GREET), "the game's door talk does not start at the greeting: {ok:?}");
        assert_eq!(text(ok, "FirstGreeting_MesageId"), Some(TALK_10.to_string()));
        let (yes, no): (u16, u16) = flag_switch(f, ne.main, "the start of the door talk");
        assert_eq!(no, oe.main, "the unset case of the door talk does not go to its old start");
        assert_eq!(f.events[usize::from(oe.main)], o.events[usize::from(oe.main)], "the greeting event changed");
        let k: &Kind = &f.events[usize::from(yes)].kind;
        let Kind::Sub { next, flow, entry: en, .. } = k else { panic!("the set case of the door talk is not a sub call: {k:?}") };
        assert_eq!((flow.as_str(), en.as_str(), *next), ("", END_ENTRY, NONE));
        assert!(usize::from(yes) >= o.events.len(), "the End call is not a new event");
        assert_eq!(ne.subs.iter().filter(|&&s| s == yes).count(), 1, "door talk subs {:?}", ne.subs);
        for s in &oe.subs {
            assert!(ne.subs.contains(s), "the door talk lost sub {s}");
        }
    }

    fn check_giveup_runs(s: &mut Sim) {
        for f in run_at(s, GIVEUP, true) {
            assert!(calls_of(&f, &end_call()) >= 1, "the door talk with the flag set never reaches the End entry");
            assert_eq!(calls_of(&f, &greet_call()), 0, "the door talk with the flag set still runs the greeting");
            assert_eq!(says(&f, TALK_59), 0, "the door talk with the flag set still asks Talk_59");
        }
        let unset: Vec<Fin> = run_loose(s, GIVEUP, false);
        for f in &unset {
            assert!(calls_of(f, &greet_call()) >= 1, "the door talk with the flag unset does not run the greeting");
        }
    }

    #[test]
    fn on_a_hand_built_flow_the_door_talk_ends_the_game_without_the_greeting_when_the_salesman_flag_is_set() {
        let (old, b): (Bf, Bf) = quit_hand();
        check_giveup(&old, &b);
    }

    #[test]
    fn on_a_hand_built_flow_the_simulator_skips_the_door_greeting_only_with_the_flag() {
        let (_, b): (Bf, Bf) = quit_hand();
        let mut s: Sim = quit_sim(&b);
        check_giveup_runs(&mut s);
    }

    #[test]
    fn the_game_door_talk_ends_the_game_without_the_greeting_behind_the_flag() {
        let Some(r) = real() else { return };
        let (old, b): (Bf, Bf) = edited_tcg(&r, HAMMER);
        check_giveup(&old, &b);
    }

    #[test]
    fn in_the_simulator_the_game_door_talk_skips_the_greeting_only_with_the_flag() {
        let Some(r) = real() else { return };
        let (_, b): (Bf, Bf) = edited_tcg(&r, HAMMER);
        let mut s: Sim = tcg_sim(&r, &b);
        check_giveup_runs(&mut s);
    }

    fn door_walk(f: &Flow, base: usize, from: u16, open: usize) -> (BTreeSet<String>, u16) {
        let mut at: u16 = from;
        let mut out: BTreeSet<String> = BTreeSet::new();
        for _ in 0..256 {
            if usize::from(at) < base {
                return (out, at);
            }
            let k: &Kind = &f.events[usize::from(at)].kind;
            match k {
                Kind::Switch { cases, .. } => {
                    let n: String = text(k, "GameDataName").unwrap();
                    let on: bool = (1..=open).any(|i| door(i) == n);
                    at = cases.iter().find(|c| c.val == if on { 0 } else { 1 }).unwrap().ev;
                }
                Kind::Action { next, .. } => {
                    let n: String = text(k, "GameDataName").unwrap();
                    match k.params().and_then(|c| c.get("Value")) {
                        Some(FVal::Int(v)) => out.insert(format!("{n}={v}")),
                        _ => out.insert(n),
                    };
                    at = *next;
                }
                _ => panic!("unexpected event {k:?}"),
            }
        }
        panic!("the door chain loops")
    }

    fn door_want(open: usize) -> BTreeSet<String> {
        if open >= 6 {
            return BTreeSet::new();
        }
        [door(open + 1), format!("{COUNT}={}", open + 1)].into_iter().collect()
    }

    #[test]
    fn on_a_hand_built_flow_doors_sets_the_next_door_and_the_key_count_and_ends_at_the_given_event() {
        let mut f: Flow = get_flow(&hand_with(true)).clone();
        let base: usize = f.events.len();
        let end: u16 = 1;
        let first: u16 = doors(&mut f, end).unwrap();
        assert!(usize::from(first) >= base, "doors returned an old event {first}");
        for open in 0..=6 {
            let (w, at): (BTreeSet<String>, u16) = door_walk(&f, base, first, open);
            assert_eq!(w, door_want(open), "{open} doors open before");
            assert_eq!(at, end, "{open} doors open before");
        }
    }

    #[test]
    fn on_a_hand_built_flow_doors_leaves_the_old_events_as_they_were() {
        let old: Flow = get_flow(&hand_with(true)).clone();
        let mut f: Flow = old.clone();
        doors(&mut f, 0).unwrap();
        assert_eq!(&f.events[..old.events.len()], &old.events[..]);
        assert_eq!(f.entries, old.entries);
    }

    use crate::dungeon_packs::Pack as DPack;
    use crate::slice::copies;
    use crate::slice::key_spots;

    const PACK_NAME: &str = "Obj_TCGKey_Market";
    const POT: &str = "LH Poe Camp Pot 3";
    const GROUND: &str = "LLR Freestanding PoH";
    const ONE_COPY: &str = "KF Kokiri Sword Chest";
    const JOINED_POT: &str = "ZF Hidden Cave Pot 2";
    const TWIN_POT: &str = "Spirit Temple Lobby Pot 1";
    const JOINED_CHEST: &str = "LW Bridge Bean Chest Above Scrub";
    const TWO_SCRUB: &str = "LW Deku Scrub Near Bridge";
    const TWO_COW: &str = "DMT Cow Grotto Cow";
    const SKULL: &str = "KF GS Know It All House";
    const GET_FILES: [&str; 2] = ["Event/EventFlow/Dm_SY_Get.bfevfl.zs", "Event/EventFlow/Dm_SY_Get_WithoutPlayer.bfevfl.zs"];

    fn holders() -> Settings {
        on_with(&[("shuffle_pots", Value::s("all")), ("shuffle_crates", Value::s("all"))])
    }

    fn gen_with(s: &Settings, seed: &str, lines: &[String], spoiler: bool) -> crate::error::Res<Generated> {
        let d: Data = Data::load().unwrap();
        let o: GenOpts = GenOpts { plando: lines.iter().map(|p| crate::slice::plando::parse(p).unwrap()).collect(), spoiler, ..GenOpts::default() };
        generate_data(&d, s, seed, &o)
    }

    fn key_at(loc: &str) -> String {
        format!("{loc}={KEY_ITEM}")
    }

    fn tcg_pack() -> DPack {
        DPack { kind: crate::dungeon_packs::Kind::Tcg, dungeon: PACK_TAG }
    }

    fn joined(d: &Data, name: &str) -> bool {
        d.pots.get(name).or_else(|| d.cat.by_name(name)).and_then(copies::plan).is_some()
    }

    #[test]
    fn a_key_may_lie_on_the_ground_and_in_a_pot_but_not_at_a_gold_skulltula_and_resolves_to_its_own_pack() {
        let d: Data = Data::load().unwrap();
        assert!(key_spots::placeable(&d, KEY_ITEM, key_spots::Spot::Free));
        assert!(key_spots::placeable(&d, KEY_ITEM, key_spots::Spot::Pot));
        assert!(!key_spots::placeable(&d, KEY_ITEM, key_spots::Spot::Skull));
        let p: key_spots::Pick = key_spots::resolve(&d, KEY_ITEM, None).unwrap();
        assert_eq!(p.pack, PACK_NAME);
        assert_eq!(p.content, "Item_Dungeon_SmallKey");
        assert!(p.args.iter().any(|a| a == "--own"), "{:?}", p.args);
    }

    #[test]
    fn with_pots_and_crates_on_the_pot_rule_takes_a_key_at_a_pot() {
        let d: Data = Data::load().unwrap();
        assert!(d.pots.has(POT));
        assert_eq!(crate::pot_slice::rules::at(&d, POT, KEY_ITEM), Some(true));
    }

    #[test]
    fn the_examples_for_once_have_the_copies_they_stand_for_with_one_copy_pots_and_two_copy_pots() {
        let d: Data = Data::load().unwrap();
        assert_eq!(copies::copies(&d, ONE_COPY), 1);
        assert_eq!(copies::copies(&d, POT), 1);
        assert!(d.pots.has(POT));
        for n in [JOINED_POT, JOINED_CHEST, TWIN_POT, TWO_SCRUB, TWO_COW] {
            assert_eq!(copies::copies(&d, n), 2, "{n}");
        }
        assert!(joined(&d, JOINED_POT));
        assert!(joined(&d, JOINED_CHEST));
        assert!(d.pots.has(JOINED_POT));
        assert!(d.pots.has(TWIN_POT));
        assert!(!joined(&d, TWIN_POT));
        assert!(!joined(&d, TWO_SCRUB));
        assert!(!joined(&d, TWO_COW));
        assert!(!d.pots.has(TWO_SCRUB) && !d.pots.has(TWO_COW));
    }

    #[test]
    fn once_is_true_for_one_copy_a_one_copy_pot_and_a_joined_two_copy_chest_and_false_for_every_two_copy_pot_scrub_or_cow() {
        let d: Data = Data::load().unwrap();
        assert!(once(&d, ONE_COPY));
        assert!(once(&d, GROUND));
        assert!(once(&d, POT));
        assert!(once(&d, JOINED_CHEST));
        assert!(!once(&d, JOINED_POT));
        assert!(!once(&d, TWIN_POT));
        assert!(!once(&d, TWO_SCRUB));
        assert!(!once(&d, TWO_COW));
    }

    fn every_spot() -> Settings {
        on_with(&[
            ("shuffle_chests", Value::s("all")),
            ("shuffle_rewards", Value::s("supported")),
            (crate::shops::plan::SETTING, Value::s("deals_4")),
            (crate::scrubs_a::SETTING, Value::Bool(true)),
            (crate::scrubs_b::SETTING, Value::Bool(true)),
            (crate::slice::skulls::SETTING, Value::s(crate::slice::skulls::ALL)),
            ("shuffle_pots", Value::s("all")),
            ("shuffle_crates", Value::s("all")),
            ("skip_child_zelda", Value::Bool(true)),
            ("open_forest", Value::s("open")),
        ])
    }

    #[test]
    fn the_rule_refuses_a_key_wherever_once_is_false_and_at_every_gold_skulltula() {
        let d: Data = Data::load().unwrap();
        let p: Plan = plan(&every_spot()).unwrap();
        let w: World = world_with(&d, &p.logic()).unwrap();
        let names: Vec<String> = w.locs.iter().map(|l| l.name.clone()).collect();
        let mut not_once: usize = 0;
        let mut skulls: usize = 0;
        for n in &names {
            if !once(&d, n) {
                not_once += 1;
                assert_eq!(spot_rule(&d, &w, &p, KEY_ITEM, n), Some(false), "{n}: once is false");
            }
            if crate::slice::skulls::is_skull(&d, n) {
                skulls += 1;
                assert_eq!(spot_rule(&d, &w, &p, KEY_ITEM, n), Some(false), "{n}: a Gold Skulltula");
            }
        }
        println!("{not_once} spots where once is false, {skulls} Gold Skulltulas");
        assert!(names.iter().any(|n| n == TWO_SCRUB), "{TWO_SCRUB} is not in the world");
        assert!(names.iter().any(|n| n == TWO_COW), "{TWO_COW} is not in the world");
        assert!(not_once >= 2);
        assert!(skulls > 0);
        assert!(names.iter().any(|n| n == SKULL));
        assert!(once(&d, JOINED_CHEST));
        assert_eq!(spot_rule(&d, &w, &p, KEY_ITEM, JOINED_CHEST), None);
    }

    fn holder_seeds(start: usize) {
        let d: Data = Data::load().unwrap();
        let s: Settings = holders();
        let mut away: usize = 0;
        for n in start..start + 5 {
            let g: Generated = gen_with(&s, &format!("tcg holders {n}"), &[], false).unwrap_or_else(|e| panic!("seed {n}: {e}"));
            let back: SeedFile = SeedFile::parse(&g.seed_file.to_text()).unwrap();
            assert_eq!(back.placements, g.seed_file.placements, "seed {n}");
            let keys: Vec<String> = keys_at(&g);
            assert_eq!(keys.len(), 6, "seed {n}: {keys:?}");
            for k in &keys {
                assert!(once(&d, k), "seed {n}: key at {k} where once is false");
                assert!(!crate::slice::skulls::is_skull(&d, k), "seed {n}: key at Gold Skulltula {k}");
                if d.pots.has(k) || d.cat.by_name(k).is_some_and(crate::slice::pickups::on_ground) {
                    away += 1;
                }
            }
        }
        println!("seeds {start} to {}: {away} keys in holders or on the ground", start + 4);
        assert!(away > 0, "seeds {start} to {}: no key in a holder or on the ground", start + 4);
    }

    parts!(holder_seeds, holder_seeds_0_to_4 = 0, holder_seeds_5_to_9 = 5, holder_seeds_10_to_14 = 10, holder_seeds_15_to_19 = 15);

    #[test]
    fn a_plando_key_at_a_two_copy_pot_is_refused_and_at_a_one_copy_pot_is_placed() {
        for p in [JOINED_POT, TWIN_POT] {
            let r: crate::error::Res<Generated> = gen_with(&holders(), "tcg two copy pot", &[key_at(p)], false);
            let e: String = match r {
                Ok(g) => panic!("a key at {p} was not refused: {:?}", g.seed_file.placements.get(p)),
                Err(e) => e.to_string(),
            };
            assert!(e.contains(&format!("cannot be placed at {p}")), "the error does not refuse the key at {p}: {e}");
        }
        let g: Generated = gen_with(&holders(), "tcg one copy pot", &[key_at(POT)], false).unwrap();
        assert_eq!(g.seed_file.placements.get(POT).map(|s| s.as_str()), Some(KEY_ITEM));
    }

    fn pot_and_ground() -> Generated {
        gen_with(&holders(), "tcg pot and ground", &[key_at(POT), key_at(GROUND)], true).unwrap()
    }

    #[test]
    fn a_plando_key_in_a_pot_and_on_the_ground_puts_the_key_pack_in_placed_picked_up_and_credits() {
        let d: Data = Data::load().unwrap();
        let g: Generated = pot_and_ground();
        assert_eq!(g.seed_file.placements.get(POT).map(|s| s.as_str()), Some(KEY_ITEM));
        assert_eq!(g.seed_file.placements.get(GROUND).map(|s| s.as_str()), Some(KEY_ITEM));
        assert!(crate::dungeon_packs::picked_up(&d, &g.seed_file).contains(&tcg_pack()));
        assert!(crate::dungeon_packs::placed(&d, &g.seed_file).contains(&tcg_pack()));
        let c: std::collections::BTreeMap<String, DPack> = crate::dungeon_packs::credits(&d, &g.seed_file);
        assert_eq!(c.get(PACK_NAME), Some(&tcg_pack()));
    }

    #[test]
    fn the_spoiler_lists_a_key_in_a_pot_and_on_the_ground_as_the_key_pack_with_the_lost_item_note() {
        let g: Generated = pot_and_ground();
        let t: String = g.spoiler.expect("no spoiler");
        let at: usize = t.find("Key items at pickup spots").expect("no Key items at pickup spots section");
        let part: &str = &t[at..];
        let entry = |l: &str| -> String { part.lines().find(|x| x.starts_with(&format!("  {l}: "))).unwrap_or_else(|| panic!("{l} is not listed: {part}")).to_string() };
        let pot: String = entry(POT);
        let ground: String = entry(GROUND);
        for line in [&pot, &ground] {
            assert!(line.contains(&format!(" as {PACK_NAME} (")), "{line}");
        }
        assert!(pot.contains("lost if not picked up"), "{pot}");
        assert!(!ground.contains("lost"), "{ground}");
        assert!(part.contains(key_spots::LOST), "{part}");
    }

    #[test]
    fn with_every_key_at_a_chest_placed_holds_no_key_pack() {
        let d: Data = Data::load().unwrap();
        let s: Settings = with(true);
        let lines: Vec<String> = away_spots(&s).iter().map(|l| key_at(l)).collect();
        let g: Generated = gen_with(&s, "tcg all chests", &lines, false).unwrap();
        let keys: Vec<String> = keys_at(&g);
        assert_eq!(keys.len(), 6, "{keys:?}");
        for k in &keys {
            assert!(d.cat.by_name(k).is_some_and(|l| l.kind == "chest"), "{k}");
        }
        assert!(!crate::dungeon_packs::placed(&d, &g.seed_file).contains(&tcg_pack()));
        assert!(!crate::dungeon_packs::picked_up(&d, &g.seed_file).contains(&tcg_pack()));
        assert!(!crate::dungeon_packs::credits(&d, &g.seed_file).contains_key(PACK_NAME));
    }

    #[test]
    fn a_plando_key_at_a_gold_skulltula_is_refused_with_an_error_naming_it_and_the_same_settings_without_it_generate() {
        let s: Settings = on_with(&[(crate::slice::skulls::SETTING, Value::s(crate::slice::skulls::ALL))]);
        let r: crate::error::Res<Generated> = gen_with(&s, "tcg skull", &[key_at(SKULL)], false);
        let e: String = match r {
            Ok(g) => panic!("a key at {SKULL} was not refused: {:?}", g.seed_file.placements.get(SKULL)),
            Err(e) => e.to_string(),
        };
        assert!(e.contains(&format!("cannot be placed at {SKULL}")), "the error does not refuse the key at {SKULL}: {e}");
        let g: Generated = gen_with(&s, "tcg skull", &[], false).unwrap();
        assert_eq!(keys_at(&g).len(), 6);
        assert_ne!(g.seed_file.placements.get(SKULL).map(|x| x.as_str()), Some(KEY_ITEM));
    }

    fn holders_build() -> Option<(PathBuf, &'static Build)> {
        let r: PathBuf = real()?;
        static B: OnceLock<Build> = OnceLock::new();
        let b: &'static Build = B.get_or_init(|| make(&r, &holders(), "tcg pot and ground", &[key_at(POT), key_at(GROUND)], "hold"));
        Some((r, b))
    }

    fn mod_names(r: &PathBuf, b: &Built, needle: &[u8]) -> Vec<String> {
        let mut rf: Romfs = Romfs::open(r).unwrap();
        let mut all: Vec<PathBuf> = Vec::new();
        files_under(&b.root, &mut all);
        let mut out: Vec<String> = Vec::new();
        for p in &all {
            let z: Vec<u8> = std::fs::read(p).unwrap();
            let raw: Vec<u8> = if p.extension().is_some_and(|e| e == "zs") { rf.zs.decompress(&z).unwrap() } else { z };
            if raw.windows(needle.len()).any(|w| w == needle) || p.to_string_lossy().contains(std::str::from_utf8(needle).unwrap()) {
                out.push(p.display().to_string());
            }
        }
        out
    }

    fn asks_pack(k: &Kind) -> bool {
        matches!(k, Kind::Switch { .. }) && text(k, "GameDataName").as_deref() == Some(crate::dungeon_packs::PICKED) && text(k, "Value").as_deref() == Some(PACK_NAME)
    }

    fn past_asks(f: &Flow, from: u16) -> u16 {
        let mut at: u16 = from;
        while let Some(Kind::Switch { cases, .. }) = f.events.get(usize::from(at)).map(|e| &e.kind) {
            if text(&f.events[usize::from(at)].kind, "GameDataName").as_deref() != Some(crate::dungeon_packs::PICKED) {
                break;
            }
            at = cases.iter().find(|c| c.val == 1).unwrap().ev;
        }
        at
    }

    fn is_door_data(n: &str) -> bool {
        n.starts_with("OOTRR_TCG_Door_") || n == COUNT
    }

    fn door_steps(f: &Flow, base: usize, from: u16, open: usize) -> (BTreeSet<String>, u16) {
        let mut at: u16 = from;
        let mut out: BTreeSet<String> = BTreeSet::new();
        for _ in 0..256 {
            let k: &Kind = &f.events[usize::from(at)].kind;
            let n: String = text(k, "GameDataName").unwrap_or_default();
            if usize::from(at) < base || !is_door_data(&n) {
                return (out, at);
            }
            match k {
                Kind::Switch { cases, .. } => {
                    let on: bool = (1..=open).any(|i| door(i) == n);
                    at = cases.iter().find(|c| c.val == if on { 0 } else { 1 }).unwrap().ev;
                }
                Kind::Action { next, .. } => {
                    match k.params().and_then(|c| c.get("Value")) {
                        Some(FVal::Int(v)) => out.insert(format!("{n}={v}")),
                        _ => out.insert(n),
                    };
                    at = *next;
                }
                _ => return (out, at),
            }
        }
        panic!("the door chain loops")
    }

    #[test]
    fn a_build_with_a_key_in_a_pot_and_on_the_ground_hooks_both_get_flows_for_the_key_pack() {
        let Some((r, x)) = holders_build() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        for ((flow, i, _), file) in crate::dungeon_packs::GETS.iter().zip(GET_FILES) {
            let van: Bf = Bf::parse(&rf.read_zs(file).unwrap()).unwrap();
            let vf: &Flow = van.flows.iter().find(|f| f.name == *flow).unwrap();
            let base: usize = vf.events.len();
            let Kind::Action { .. } = vf.events[*i].kind else { panic!("{flow} event {i} is not an action") };
            let bf: Bf = mod_flow(&r, &x.b, file);
            let f: &Flow = bf.flows.iter().find(|f| f.name == *flow).unwrap();
            let asks: Vec<usize> = (0..f.events.len()).filter(|&j| asks_pack(&f.events[j].kind)).collect();
            assert_eq!(asks.len(), 1, "{flow}: switches on {PACK_NAME}: {asks:?}");
            let Kind::Action { next: first, .. } = f.events[*i].kind else { panic!("{flow} event {i} is not an action in the mod") };
            assert!(reach_from(f, first).contains(&(asks[0] as u16)), "{flow}: the pouch add does not reach the {PACK_NAME} switch");
            let Kind::Switch { cases, .. } = &f.events[asks[0]].kind else { panic!() };
            let yes: u16 = cases.iter().find(|c| c.val == 0).unwrap().ev;
            let rest: u16 = past_asks(f, cases.iter().find(|c| c.val == 1).unwrap().ev);
            for open in [0usize, 2, 6] {
                assert_eq!(door_steps(f, base, yes, open), (door_want(open), rest), "{flow} {open} doors open before");
            }
        }
        assert!(mod_rel(&x.b, "Pack/Actor/Obj_TCGKey_Market.pack.zs").is_file(), "the mod has no key pack");
    }

    #[test]
    fn a_build_with_every_key_at_a_chest_writes_no_key_pack_no_text_and_no_get_chain_for_it() {
        let Some((r, x)) = away() else { return };
        let d: Data = Data::load().unwrap();
        assert!(!x.seed.placements.iter().any(|(l, i)| i == KEY_ITEM && !d.cat.by_name(l).is_some_and(|c| c.kind == "chest")));
        let named: Vec<String> = mod_names(&r, &x.b, PACK_NAME.as_bytes());
        assert!(named.is_empty(), "files that name {PACK_NAME}: {named:?}");
        assert!(!mod_rel(&x.b, "Pack/Actor/Obj_TCGKey_Market.pack.zs").exists());
    }

    const SHOP_KEY_SLOT: &str = "KF Shop Right Side Bottom Left";
    const SHOP_FIRE_SLOT: &str = "KF Shop Right Side Top Left";
    const FIRE_KEY: &str = "Small Key (Fire Temple)";
    const FIRE_PACK: &str = "Obj_SmallKey_FireTemple";
    const SHOP_GRANT: (&str, &str) = ("Npc_EventStarter", "EventTriggerGetItemAtShop");

    fn deals() -> Settings {
        on_with(&[(crate::shops::plan::SETTING, Value::s("deals_4")), ("shuffle_smallkeys", Value::s("keysanity"))])
    }

    fn shop_build() -> Option<(PathBuf, &'static Build)> {
        let r: PathBuf = real()?;
        static B: OnceLock<Build> = OnceLock::new();
        let b: &'static Build = B.get_or_init(|| make(&r, &deals(), "tcg shop", &[key_at(SHOP_KEY_SLOT), format!("{SHOP_FIRE_SLOT}={FIRE_KEY}")], "shop"));
        Some((r, b))
    }

    fn is_grant(f: &Flow, k: &Kind) -> bool {
        match k {
            Kind::Action { actor, act, .. } => f.actors.get(usize::from(*actor)).is_some_and(|a| a.name == SHOP_GRANT.0 && a.actions.get(usize::from(*act)).is_some_and(|x| x == SHOP_GRANT.1)),
            _ => false,
        }
    }

    fn sale_asks(f: &Flow, from: u16) -> (Vec<(String, u16)>, u16) {
        let mut at: u16 = from;
        let mut out: Vec<(String, u16)> = Vec::new();
        for _ in 0..64 {
            let k: &Kind = &f.events[usize::from(at)].kind;
            let cases: &Vec<Case> = match k {
                Kind::Switch { cases, .. } if text(k, "GameDataName").as_deref() == Some(crate::dungeon_packs::ON_SALE) => cases,
                _ => return (out, at),
            };
            out.push((text(k, "Value").unwrap(), cases.iter().find(|c| c.val == 0).unwrap().ev));
            at = cases.iter().find(|c| c.val == 1).unwrap().ev;
        }
        panic!("the sale chain loops")
    }

    fn sets_until(f: &Flow, from: u16, end: u16) -> BTreeSet<String> {
        let mut at: u16 = from;
        let mut out: BTreeSet<String> = BTreeSet::new();
        for _ in 0..16 {
            if at == end {
                return out;
            }
            let k: &Kind = &f.events[usize::from(at)].kind;
            let Kind::Action { next, .. } = k else { panic!("event {at} on the way to {end} is not an action: {k:?}") };
            out.insert(text(k, "GameDataName").unwrap());
            at = *next;
        }
        panic!("the credit from {from} never reaches {end}")
    }

    #[test]
    fn a_shop_selling_a_dungeon_key_and_a_tcg_key_credits_both_in_one_chain_after_each_grant_and_rewrites_byte_for_byte() {
        let Some((r, x)) = shop_build() else { return };
        assert_eq!(x.seed.placements.get(SHOP_KEY_SLOT).map(|s| s.as_str()), Some(KEY_ITEM));
        assert_eq!(x.seed.placements.get(SHOP_FIRE_SLOT).map(|s| s.as_str()), Some(FIRE_KEY));
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let raw: Vec<u8> = mod_raw(&mut rf, &x.b, crate::dungeon_packs::SHOP_FLOW).expect("the mod has no DisplayShop");
        let b: Bf = Bf::parse(&raw).unwrap();
        assert!(b.write().unwrap() == raw, "the mod's DisplayShop does not rewrite byte for byte");
        let f: &Flow = &b.flows[0];
        let grants: Vec<usize> = (0..f.events.len()).filter(|&i| is_grant(f, &f.events[i].kind)).collect();
        assert_eq!(grants.len(), crate::dungeon_packs::SHOP_GRANTS, "{grants:?}");
        let fire: BTreeSet<String> = ["DungeonInfo.FireTemple.SmallKeyNum", "DungeonInfo.FireTemple.SmallKeyTotalNum", "DungeonInfo.FireTemple.IsGetSmallKeyOnce"].iter().map(|s| s.to_string()).collect();
        for g in grants {
            let Kind::Action { next: first, .. } = f.events[g].kind else { panic!("grant {g} is not an action") };
            let (asks, then): (Vec<(String, u16)>, u16) = sale_asks(f, first);
            assert_eq!(asks.iter().filter(|a| a.0 == PACK_NAME).count(), 1, "grant {g}: {asks:?}");
            assert_eq!(asks.iter().filter(|a| a.0 == FIRE_PACK).count(), 1, "grant {g}: {asks:?}");
            let tcg_hit: u16 = asks.iter().find(|a| a.0 == PACK_NAME).unwrap().1;
            for open in [0usize, 2, 6] {
                assert_eq!(door_steps(f, 0, tcg_hit, open), (door_want(open), then), "grant {g}: {open} doors open before");
            }
            let fire_hit: u16 = asks.iter().find(|a| a.0 == FIRE_PACK).unwrap().1;
            assert_eq!(sets_until(f, fire_hit, then), fire, "grant {g}");
        }
        let tcg_asks: usize = f.events.iter().filter(|e| matches!(e.kind, Kind::Switch { .. }) && text(&e.kind, "GameDataName").as_deref() == Some(crate::dungeon_packs::ON_SALE) && text(&e.kind, "Value").as_deref() == Some(PACK_NAME)).count();
        assert_eq!(tcg_asks, crate::dungeon_packs::SHOP_GRANTS);
    }

    #[test]
    fn a_key_on_a_kokiri_shop_shelf_builds_a_shelf_actor_from_the_key_pack() {
        let Some((_, x)) = shop_build() else { return };
        assert_eq!(x.seed.placements.get(SHOP_KEY_SLOT).map(|s| s.as_str()), Some(KEY_ITEM));
        assert!(crate::shops::table().unwrap().shop("KF Shop").unwrap().keepers.len() > 1);
        let stem: String = crate::shelf::shelf_name(PACK_NAME, 0);
        let stem: &str = stem.strip_suffix('0').unwrap();
        let shelves: BTreeSet<String> = std::fs::read_dir(mod_rel(&x.b, "Pack/Actor")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).filter(|n| n.starts_with(stem)).collect();
        let sold: Vec<(&String, i64)> = x.seed.placements.iter().filter(|(l, i)| i.as_str() == KEY_ITEM && crate::shops::is_loc(l)).map(|(l, _)| (l, x.seed.shops[l].price)).collect();
        let want: BTreeSet<String> = sold.iter().map(|(_, p)| format!("{}.pack.zs", crate::shelf::shelf_name(PACK_NAME, i32::try_from(*p).unwrap()))).collect();
        assert!(sold.iter().any(|(l, _)| *l == SHOP_KEY_SLOT), "{sold:?}");
        assert_eq!(shelves, want, "keys on shop shelves: {sold:?}");
        assert!(mod_rel(&x.b, "Pack/Actor/Obj_TCGKey_Market.pack.zs").is_file(), "the mod has no key pack");
    }

    fn shop_seeds(start: usize) {
        let s: Settings = on_with(&[(crate::shops::plan::SETTING, Value::s("deals_4"))]);
        let mut sold: usize = 0;
        for n in start..start + 5 {
            let g: Generated = gen_with(&s, &format!("tcg shops {n}"), &[], false).unwrap_or_else(|e| panic!("seed {n}: {e}"));
            let back: SeedFile = SeedFile::parse(&g.seed_file.to_text()).unwrap();
            assert_eq!(back.placements, g.seed_file.placements, "seed {n}");
            let keys: Vec<String> = keys_at(&g);
            assert_eq!(keys.len(), 6, "seed {n}: {keys:?}");
            sold += keys.iter().filter(|k| crate::shops::is_loc(k)).count();
        }
        println!("seeds {start} to {}: {sold} keys sold as shop deals", start + 4);
        assert!(sold > 0, "seeds {start} to {}: no key is a shop deal", start + 4);
    }

    parts!(shop_seeds, shop_seeds_0_to_4 = 0, shop_seeds_5_to_9 = 5, shop_seeds_10_to_14 = 10, shop_seeds_15_to_19 = 15);

    const SCRUB_A: &str = "DMC Deku Scrub";
    const SCRUB_B: &str = "LW Deku Scrub Grotto Rear";
    const CHU: &str = "Bombchus (10)";
    const SHOP_FILE: &str = "Event/EventFlow/SimpleShop.bfevfl.zs";

    fn sellers() -> Settings {
        on_with(&[
            (crate::scrubs_a::SETTING, Value::Bool(true)),
            (crate::scrubs_b::SETTING, Value::Bool(true)),
            ("shuffle_rewards", Value::s("supported")),
            (crate::flow_extra::SETTING, Value::Bool(true)),
            (crate::flow_extra::MERCHANTS_SETTING, Value::s("no_beans")),
        ])
    }

    fn medi_only() -> Settings {
        on_with(&[("shuffle_rewards", Value::s("supported")), (crate::flow_extra::SETTING, Value::Bool(true)), (crate::flow_extra::MERCHANTS_SETTING, Value::s("no_beans"))])
    }

    fn seed_at(s: &Settings, loc: &str, item: &str, seed: &str) -> SeedFile {
        let g: Generated = gen_with(s, seed, &[format!("{loc}={item}")], false).unwrap_or_else(|e| panic!("{item} at {loc}: {e}"));
        assert_eq!(g.seed_file.placements.get(loc).map(|x| x.as_str()), Some(item));
        g.seed_file
    }

    #[test]
    fn the_tip_says_no_key_at_gold_skulltulas_warns_that_a_key_in_a_holder_is_lost_and_ends_untested() {
        let s: &crate::settings::Setting = schema().get(SETTING).unwrap();
        let t: String = s.choices.iter().find(|c| c.id == KEYS).unwrap().tip.clone();
        let low: String = t.to_lowercase();
        assert!(t.ends_with("Untested in game."), "{t}");
        assert!(!t.contains(';'), "{t}");
        assert!(!t.contains('\u{2014}'), "{t}");
        let skull: &str = t.split(". ").find(|x| x.contains("Gold Skulltula")).unwrap_or_else(|| panic!("no sentence on Gold Skulltulas: {t}"));
        assert!(skull.contains("not"), "{skull}");
        for w in ["shop", "pot", "ground"] {
            assert!(!skull.to_lowercase().contains(w), "the Gold Skulltula sentence still refuses {w}: {skull}");
        }
        for w in ["pot", "crate", "rock", "grass", "beehive", "lost", "pick", "save first"] {
            assert!(low.contains(w), "the tip does not say {w}: {t}");
        }
    }

    #[test]
    fn the_note_says_a_key_can_sit_in_a_shop_at_a_scrub_in_a_pot_or_on_the_ground_and_opens_one_door() {
        let low: String = NOTE.to_lowercase();
        for w in ["shop", "scrub", "pot", "ground"] {
            assert!(low.contains(w), "NOTE does not say {w}: {NOTE}");
        }
        assert!(low.split(". ").any(|x| x.contains("key") && x.contains("one") && x.contains("door")), "{NOTE}");
    }

    #[test]
    fn a_plando_key_at_a_one_time_scrub_builds_and_its_sale_names_the_minigame_key() {
        let d: Data = on_data();
        let s: SeedFile = seed_at(&sellers(), SCRUB_A, KEY_ITEM, "tcg scrub a");
        let (_, _, cs): (Vec<crate::slice::edit::Target>, usize, Vec<Choice>) = targets(&d, &s).unwrap();
        let sold: Vec<&Choice> = cs.iter().filter(|c| c.location == SCRUB_A).collect();
        assert_eq!(sold.len(), 1, "{:?}", cs.iter().map(|c| (&c.location, &c.item)).collect::<Vec<_>>());
        assert_eq!(sold[0].item, KEY_ACTOR);
    }

    #[test]
    fn a_plando_key_at_a_menu_scrub_builds_sells_the_minigame_key_and_adds_no_location_credit() {
        let d: Data = on_data();
        let s: SeedFile = seed_at(&sellers(), SCRUB_B, KEY_ITEM, "tcg scrub b");
        let jobs: Vec<crate::scrubs_b::Job> = crate::scrubs_b::jobs(&d, &s).unwrap();
        let mine: Vec<&crate::scrubs_b::Job> = jobs.iter().filter(|j| j.scrub.location == SCRUB_B).collect();
        assert_eq!(mine.len(), 1, "{:?}", jobs.iter().map(|j| &j.scrub.location).collect::<Vec<_>>());
        assert_eq!(mine[0].sale.actor, KEY_ACTOR);
        assert_eq!(crate::gift_keys::credited(d.item(KEY_ITEM).unwrap()), None);
    }

    #[test]
    fn a_plando_key_at_medigoron_builds() {
        let s: SeedFile = seed_at(&medi_only(), crate::flow_extra::MEDIGORON, KEY_ITEM, "tcg medigoron");
        let back: SeedFile = SeedFile::parse(&s.to_text()).unwrap();
        assert_eq!(back.placements.get(crate::flow_extra::MEDIGORON).map(|x| x.as_str()), Some(KEY_ITEM));
    }

    #[test]
    fn medigoron_is_true_only_when_the_key_is_placed_at_medigoron() {
        let key: SeedFile = seed_at(&medi_only(), crate::flow_extra::MEDIGORON, KEY_ITEM, "tcg medigoron key");
        assert!(medigoron(&key));
        let chu: SeedFile = seed_at(&medi_only(), crate::flow_extra::MEDIGORON, CHU, "tcg medigoron chu");
        assert!(!medigoron(&chu));
        let away: SeedFile = (0..20)
            .map(|n| seed_at(&medi_only(), SALESMAN, KEY_ITEM, &format!("tcg medigoron away {n}")))
            .find(|f| f.placements.get(crate::flow_extra::MEDIGORON).map(|x| x.as_str()) != Some(KEY_ITEM))
            .expect("every seed puts a key at Medigoron");
        assert_ne!(away.placements.get(crate::flow_extra::MEDIGORON).map(|x| x.as_str()), Some(KEY_ITEM));
        assert!(!medigoron(&away));
    }

    #[test]
    fn a_build_with_a_key_at_medigoron_sends_every_pouch_room_answer_to_the_sale() {
        let Some(r) = real() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let van: Bf = Bf::parse(&rf.read_zs(SHOP_FILE).unwrap()).unwrap();
        let Kind::Switch { cases: vc, .. } = &van.flows[0].events[crate::ocarina_hold::ROOM.0].kind else { panic!("SimpleShop event 15 is not a switch in the game") };
        let sell: u16 = vc.iter().find(|c| c.val == 0).unwrap().ev;
        assert!(vc.iter().any(|c| c.ev != sell), "the game's pouch room question already sells on every answer");
        let x: Build = make(&r, &medi_only(), "tcg medigoron key", &[format!("{}={KEY_ITEM}", crate::flow_extra::MEDIGORON)], "medi");
        assert_eq!(x.seed.placements.get(crate::flow_extra::MEDIGORON).map(|s| s.as_str()), Some(KEY_ITEM));
        let b: Bf = mod_flow(&r, &x.b, SHOP_FILE);
        let e: &Event = &b.flows[0].events[crate::ocarina_hold::ROOM.0];
        assert_eq!(e.name, crate::ocarina_hold::ROOM.1);
        let Kind::Switch { cases, .. } = &e.kind else { panic!("SimpleShop event 15 is not a switch in the mod") };
        assert_eq!(cases.len(), vc.len());
        for c in cases {
            assert_eq!(c.ev, sell, "case {} does not go to the sale", c.val);
        }
    }

    #[test]
    fn a_build_with_a_bombchu_at_medigoron_keeps_the_pouch_room_question() {
        let Some(r) = real() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let van: Bf = Bf::parse(&rf.read_zs(SHOP_FILE).unwrap()).unwrap();
        let Kind::Switch { cases: vc, .. } = &van.flows[0].events[crate::ocarina_hold::ROOM.0].kind else { panic!("SimpleShop event 15 is not a switch in the game") };
        let want: Vec<(u32, u16)> = vc.iter().map(|c| (c.val, c.ev)).collect();
        let x: Build = make(&r, &medi_only(), "tcg medigoron chu", &[format!("{}={CHU}", crate::flow_extra::MEDIGORON)], "chu");
        assert_eq!(x.seed.placements.get(crate::flow_extra::MEDIGORON).map(|s| s.as_str()), Some(CHU));
        let b: Bf = mod_flow(&r, &x.b, SHOP_FILE);
        let e: &Event = &b.flows[0].events[crate::ocarina_hold::ROOM.0];
        assert_eq!(e.name, crate::ocarina_hold::ROOM.1);
        let Kind::Switch { cases, .. } = &e.kind else { panic!("SimpleShop event 15 is not a switch in the mod") };
        assert_eq!(cases.iter().map(|c| (c.val, c.ev)).collect::<Vec<(u32, u16)>>(), want);
    }

    const FULL_NAME: &str = "Small Key (Treasure Chest Game)";
    const MINI_NAME: &str = "Obj_MiniGame_SmallKey_Name";
    const MINI_GET: &str = "Obj_MiniGame_SmallKey_GetMessage";
    const USEN: &str = "Mals/USen.Product.110.sarc.zs";
    const SCRUB_LABEL: &str = "OOTRR_Scrub_DMCDekuScrub";
    const ENEMY_MSG: &str = "EventFlowMsg/Enemy_Event.msbt";
    const HITS: &str = "Market_MiniGame_ChoiceTreasure_NumOfHit";
    const GET_MSG: &str = "EventFlowMsg/Dm_SY_Get:GetMessage";
    const GET_CAP: &str = "ActorMsg/PouchContent:Obj_MiniGame_SmallKey_GetCaption";
    const SECOND_CAP: &str = "ActorMsg/PouchContent:Obj_MiniGame_SmallKey_SecondGetCaption";

    fn want_texts(van: &[u8], l: &str) -> (String, String) {
        let vm: crate::msbt::Msbt = msbt_in(van, crate::dungeon_text::NAMES);
        let (n, g): (Vec<crate::msbt::Tok>, Vec<crate::msbt::Tok>) = key_texts(&vm, crate::dungeon_text::is_english(l), true).unwrap();
        (crate::msbt::to_markup(&n), crate::msbt::to_markup(&g))
    }

    #[test]
    fn the_key_texts_read_like_a_dungeon_small_key_with_the_treasure_chest_game_as_its_place() {
        let Some(r) = real() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let raw: Vec<u8> = rf.read_zs(USEN).unwrap();
        let names: crate::msbt::Msbt = msbt_in(&raw, crate::dungeon_text::NAMES);
        let places: crate::msbt::Msbt = msbt_in(&raw, crate::dungeon_text::PLACES);
        let (name, get): (Vec<crate::msbt::Tok>, Vec<crate::msbt::Tok>) = key_texts(&names, true, false).unwrap();
        assert_eq!(crate::msbt::to_markup(&name), FULL_NAME);
        let item: Vec<crate::msbt::Tok> = crate::dungeon_text::name(&names, "Item_Dungeon_SmallKey_Name").unwrap();
        let fire: Vec<crate::msbt::Tok> = crate::dungeon_text::name(&places, crate::dungeon_text::place_label("FireTemple")).unwrap();
        let fire_get: String = crate::msbt::to_markup(&crate::dungeon_text::compose("FireTemple", &item, &fire, true, false).unwrap());
        let fire_name: String = crate::msbt::to_markup(&fire);
        assert!(fire_get.contains(&fire_name), "{fire_get}");
        assert_eq!(crate::msbt::to_markup(&get), fire_get.replace(&fire_name, PLACE));
        assert!(crate::msbt::to_markup(&get).starts_with("You got a "), "{}", crate::msbt::to_markup(&get));
        let (_, counted): (Vec<crate::msbt::Tok>, Vec<crate::msbt::Tok>) = key_texts(&names, true, true).unwrap();
        let fire_counted: String = crate::msbt::to_markup(&crate::dungeon_text::compose("FireTemple", &item, &fire, true, true).unwrap());
        let fire_tag: String = crate::dungeon_text::count_tag("FireTemple").unwrap();
        let own_tag: String = crate::dungeon_text::count_tag(COUNT_PLACE).unwrap();
        assert_eq!(crate::msbt::to_markup(&counted), fire_counted.replace(&fire_name, PLACE).replace(&fire_tag, &own_tag));
        assert!(crate::msbt::to_markup(&counted).contains("Small Keys held for that place: "), "{}", crate::msbt::to_markup(&counted));
        assert_eq!(format!("DungeonInfo.{COUNT_PLACE}.SmallKeyNum"), COUNT);
    }

    fn msbt_in(raw: &[u8], name: &str) -> crate::msbt::Msbt {
        let es: Vec<crate::sarc::Entry> = crate::sarc::parse(raw).unwrap();
        crate::msbt::parse(&crate::sarc::get(&es, name).unwrap_or_else(|| panic!("no {name}")).data).unwrap()
    }

    fn markup(m: &crate::msbt::Msbt, lab: &str) -> String {
        crate::msbt::to_markup(&m.text(lab).unwrap_or_else(|e| panic!("{lab}: {e}")))
    }

    fn label_names(m: &crate::msbt::Msbt) -> BTreeSet<String> {
        m.names().iter().map(|(n, _)| n.to_string()).collect()
    }

    #[test]
    fn the_minigame_key_text_names_the_key_and_says_the_one_line_in_every_language_and_changes_nothing_else() {
        let Some(r) = real() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut outs: Vec<crate::staging::Out> = Vec::new();
        stage_key_text(&mut rf, &mut outs).unwrap();
        let ls: Vec<String> = crate::hints::languages(&rf).unwrap();
        assert!(!ls.is_empty());
        let staged: BTreeSet<String> = outs.iter().map(|o| o.path.clone()).collect();
        assert_eq!(staged, ls.iter().cloned().collect::<BTreeSet<String>>());
        assert_eq!(outs.len(), ls.len());
        for l in &ls {
            let o: &crate::staging::Out = outs.iter().find(|o| &o.path == l).unwrap();
            let raw: Vec<u8> = rf.zs.decompress(&o.z).unwrap();
            assert_eq!(o.new, raw.len(), "{l}");
            let van: Vec<u8> = rf.read_zs(l).unwrap();
            let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&raw).unwrap();
            let ves: Vec<crate::sarc::Entry> = crate::sarc::parse(&van).unwrap();
            assert_eq!(crate::sarc::write(&es).unwrap(), raw, "{l}: the archive does not rewrite byte for byte");
            assert_eq!(es.iter().map(|e| e.name.clone()).collect::<BTreeSet<String>>(), ves.iter().map(|e| e.name.clone()).collect::<BTreeSet<String>>(), "{l}");
            for e in ves.iter().filter(|e| e.name != crate::dungeon_text::NAMES) {
                assert_eq!(crate::sarc::get(&es, &e.name).unwrap().data, e.data, "{l}: {} changed", e.name);
            }
            let data: &Vec<u8> = &crate::sarc::get(&es, crate::dungeon_text::NAMES).unwrap().data;
            let m: crate::msbt::Msbt = crate::msbt::parse(data).unwrap();
            assert_eq!(&m.write().unwrap(), data, "{l}: the names file does not rewrite byte for byte");
            let vm: crate::msbt::Msbt = msbt_in(&van, crate::dungeon_text::NAMES);
            let (wn, wg): (String, String) = want_texts(&van, l);
            assert_eq!(markup(&m, MINI_NAME), wn, "{l}");
            assert_eq!(markup(&m, MINI_GET), wg, "{l}");
            if crate::dungeon_text::is_english(l) {
                assert_eq!(wn, FULL_NAME, "{l}");
            }
            assert_eq!(label_names(&m), label_names(&vm), "{l}: labels added or lost");
            for n in label_names(&vm).iter().filter(|n| n.as_str() != MINI_NAME && n.as_str() != MINI_GET) {
                assert_eq!(m.raw(n), vm.raw(n), "{l}: {n} changed");
            }
        }
    }

    fn without_label(rf: &mut Romfs, l: &str, lab: &str) -> crate::staging::Out {
        crate::staging::rewrite(rf, l, |raw: &[u8]| {
            let mut es: Vec<crate::sarc::Entry> = crate::sarc::parse(raw)?;
            let mut m: crate::msbt::Msbt = crate::msbt::parse(&crate::sarc::get(&es, crate::dungeon_text::NAMES).unwrap().data)?;
            for s in m.secs.iter_mut() {
                if let crate::msbt::Sec::Lbl(g) = s {
                    for x in g.iter_mut().flatten().filter(|x| x.name == lab) {
                        x.name = format!("{lab}Gone");
                    }
                }
            }
            assert!(m.raw(lab).is_none(), "{lab} is still there");
            crate::sarc::set(&mut es, crate::dungeon_text::NAMES, m.write()?);
            crate::sarc::write(&es)
        })
        .unwrap()
    }

    #[test]
    fn a_language_archive_without_a_minigame_key_label_is_an_error_that_says_the_game_files_differ() {
        let Some(r) = real() else { return };
        for lab in [MINI_NAME, MINI_GET] {
            let mut rf: Romfs = Romfs::open(&r).unwrap();
            let mut outs: Vec<crate::staging::Out> = vec![without_label(&mut rf, USEN, lab)];
            let e: String = stage_key_text(&mut rf, &mut outs).expect_err(&format!("an archive without {lab} was accepted")).to_string();
            assert!(e.contains("the game files differ"), "{lab}: {e}");
        }
    }

    #[test]
    fn with_the_setting_on_and_no_key_pack_placed_every_language_archive_holds_the_minigame_key_name_and_line() {
        let Some((r, x)) = away() else { return };
        assert!(!mod_rel(&x.b, "Pack/Actor/Obj_TCGKey_Market.pack.zs").exists());
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let ls: Vec<String> = crate::hints::languages(&rf).unwrap();
        assert!(!ls.is_empty());
        for l in &ls {
            let raw: Vec<u8> = mod_raw(&mut rf, &x.b, l).unwrap_or_else(|| panic!("the mod has no {l}"));
            let m: crate::msbt::Msbt = msbt_in(&raw, crate::dungeon_text::NAMES);
            let (wn, wg): (String, String) = want_texts(&rf.read_zs(l).unwrap(), l);
            assert_eq!(markup(&m, MINI_NAME), wn, "{l}");
            assert_eq!(markup(&m, MINI_GET), wg, "{l}");
        }
    }

    #[test]
    fn with_the_setting_off_the_minigame_key_name_and_get_message_stay_as_in_the_game() {
        let Some((r, x)) = off() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let ls: Vec<String> = crate::hints::languages(&rf).unwrap();
        assert!(!ls.is_empty());
        for l in &ls {
            let van: Vec<u8> = rf.read_zs(l).unwrap();
            let raw: Vec<u8> = mod_raw(&mut rf, &x.b, l).unwrap_or_else(|| van.clone());
            let m: crate::msbt::Msbt = msbt_in(&raw, crate::dungeon_text::NAMES);
            let vm: crate::msbt::Msbt = msbt_in(&van, crate::dungeon_text::NAMES);
            assert!(vm.raw(MINI_NAME).is_some() && vm.raw(MINI_GET).is_some(), "{l}");
            assert_eq!(m.raw(MINI_NAME), vm.raw(MINI_NAME), "{l}");
            assert_eq!(m.raw(MINI_GET), vm.raw(MINI_GET), "{l}");
        }
    }

    fn hint_build() -> Option<(PathBuf, &'static Build)> {
        let r: PathBuf = real()?;
        static B: OnceLock<Build> = OnceLock::new();
        let b: &'static Build = B.get_or_init(|| {
            let s: Settings = on_with(&[
                (crate::scrubs_a::SETTING, Value::Bool(true)),
                (crate::scrubs_b::SETTING, Value::Bool(true)),
                ("shuffle_rewards", Value::s("supported")),
                (crate::flow_extra::SETTING, Value::Bool(true)),
                (crate::flow_extra::MERCHANTS_SETTING, Value::s("no_beans")),
                (crate::scrub_prices::HINT, Value::Bool(true)),
            ]);
            make(&r, &s, "tcg scrub hint", &[key_at(SCRUB_A)], "hint")
        });
        Some((r, b))
    }

    #[test]
    fn with_scrub_hint_text_on_a_scrub_selling_the_key_names_it_in_full() {
        let Some((r, x)) = hint_build() else { return };
        assert_eq!(x.seed.placements.get(SCRUB_A).map(|s| s.as_str()), Some(KEY_ITEM));
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let ls: Vec<String> = crate::hints::languages(&rf).unwrap();
        assert!(!ls.is_empty());
        for l in &ls {
            let raw: Vec<u8> = mod_raw(&mut rf, &x.b, l).unwrap_or_else(|| panic!("the mod has no {l}"));
            let m: crate::msbt::Msbt = msbt_in(&raw, ENEMY_MSG);
            let t: String = markup(&m, SCRUB_LABEL);
            let (wn, _): (String, String) = want_texts(&rf.read_zs(l).unwrap(), l);
            assert!(t.contains(&wn), "{l}: {t}");
        }
    }

    fn box_flow(c19: u16, c25: u16) -> Bf {
        let f: Flow = Flow {
            name: GET_FLOW.to_string(),
            actors: vec![hand_actor("SystemTextNPC", &["EventTalk"], &[])],
            events: vec![
                ev("Event19", talk(c19, 0, GET_MSG)),
                ev("Event25", talk(c25, 0, GET_MSG)),
                ev("Event30", talk(NONE, 0, GET_CAP)),
                ev("Event44", talk(NONE, 0, SECOND_CAP)),
            ],
            entries: vec![ent(WINDOW_ENTRY, 0, Vec::new())],
        };
        Bf { ver: [0, 4, 0, 0], bom: 0xFEFF, shift: 3, pad: 0, name: GET_FLOW.to_string(), flows: vec![f], tls: Vec::new() }
    }

    fn next_by_name(f: &Flow, name: &str) -> u16 {
        let e: &Event = f.events.iter().find(|e| e.name == name).unwrap_or_else(|| panic!("no {name}"));
        let Kind::Action { next, .. } = &e.kind else { panic!("{name} is not an action: {:?}", e.kind) };
        *next
    }

    fn at_name(f: &Flow, name: &str) -> u16 {
        u16::try_from(f.events.iter().position(|e| e.name == name).unwrap_or_else(|| panic!("no {name}"))).unwrap()
    }

    fn check_one_box(old: &Bf, new: &Bf) {
        let o: &Flow = get_flow(old);
        let f: &Flow = get_flow(new);
        assert_eq!(next_by_name(o, "Event19"), at_name(o, "Event30"), "the game's Event19 does not lead to Event30");
        assert_eq!(next_by_name(o, "Event25"), at_name(o, "Event44"), "the game's Event25 does not lead to Event44");
        assert_eq!(next_by_name(f, "Event19"), NONE);
        assert_eq!(next_by_name(f, "Event25"), NONE);
        assert_eq!(f.events.len(), o.events.len());
        assert_eq!(f.entries, o.entries);
        assert_eq!(f.actors, o.actors);
        for (i, e) in o.events.iter().enumerate().filter(|(_, e)| e.name != "Event19" && e.name != "Event25") {
            assert_eq!(&f.events[i], e, "event {i} {} changed", e.name);
        }
        for name in ["Event19", "Event25"] {
            let i: usize = usize::from(at_name(o, name));
            let mut want: Event = o.events[i].clone();
            if let Kind::Action { next, .. } = &mut want.kind {
                *next = NONE;
            }
            assert_eq!(f.events[i], want, "{name} changed beyond its next");
        }
    }

    #[test]
    fn on_a_hand_built_flow_one_box_ends_both_minigame_key_get_messages_and_changes_nothing_else() {
        let old: Bf = box_flow(2, 3);
        let mut b: Bf = old.clone();
        one_box(&mut b).unwrap();
        check_one_box(&old, &b);
    }

    #[test]
    fn on_a_hand_built_flow_a_second_one_box_is_a_short_get_error() {
        let mut b: Bf = box_flow(2, 3);
        one_box(&mut b).unwrap();
        let e: String = one_box(&mut b).expect_err("a second one box was accepted").to_string();
        assert!(e.starts_with("short get:"), "{e}");
    }

    #[test]
    fn on_a_hand_built_flow_a_get_message_that_does_not_lead_to_its_caption_is_an_error_that_says_the_game_files_differ() {
        for (c19, c25, what) in [(3u16, 3u16, "Event19 to Event44"), (2, 2, "Event25 to Event30"), (NONE, 3, "Event19 to none")] {
            let mut b: Bf = box_flow(c19, c25);
            let e: String = one_box(&mut b).expect_err(&format!("one box accepted {what}")).to_string();
            assert!(e.contains("the game files differ"), "{what}: {e}");
        }
    }

    fn boxed(r: &PathBuf) -> (Bf, Bf) {
        let mut c: Bf = game_flow(r);
        credit_window(&mut c).unwrap();
        let mut b: Bf = c.clone();
        one_box(&mut b).unwrap();
        (c, b)
    }

    #[test]
    fn the_game_minigame_key_window_ends_after_the_get_message_and_still_starts_at_the_credit_chain() {
        let Some(r) = real() else { return };
        let (c, b): (Bf, Bf) = boxed(&r);
        check_one_box(&c, &b);
        let f: &Flow = get_flow(&b);
        let main: u16 = entry(f, WINDOW_ENTRY).main;
        assert_eq!(f.events[usize::from(main)].name, MARK);
        assert!(reach_from(f, main).contains(&at_name(f, OLD_MAIN)), "the credit chain no longer leads to {OLD_MAIN}");
    }

    #[test]
    fn the_game_one_box_run_twice_is_a_short_get_error() {
        let Some(r) = real() else { return };
        let (_, mut b): (Bf, Bf) = boxed(&r);
        let e: String = one_box(&mut b).expect_err("a second one box was accepted on the game flow").to_string();
        assert!(e.starts_with("short get:"), "{e}");
    }

    fn hit_runs(r: &PathBuf, b: &Bf) -> Vec<Fin> {
        let mut s: Sim = game_sim(r, b);
        let mut all: Vec<Fin> = Vec::new();
        for hits in [0i64, 4] {
            let mut st: State = State::new();
            for n in 1..=6 {
                let h: u32 = s.db.reg(&door(n));
                st.v.insert(h, V::B(false));
            }
            let h: u32 = s.db.reg(HITS);
            st.v.insert(h, V::I(hits));
            let m: Mach = s.start(GET_FLOW, WINDOW_ENTRY, st, Env::new()).unwrap();
            let fins: Vec<Fin> = s.explore(m);
            assert!(!fins.is_empty(), "{HITS} {hits}");
            all.extend(fins);
        }
        all
    }

    fn goes_to(f: &Fin, at: u16) -> bool {
        lines(&f.m.log).iter().any(|(_, t)| t.starts_with(&format!("{OLD_MAIN} ")) && t.ends_with(&format!("-> event {at}")))
    }

    #[test]
    fn in_the_simulator_the_game_minigame_key_window_shows_the_get_message_and_never_the_second_box() {
        let Some(r) = real() else { return };
        let (c, b): (Bf, Bf) = boxed(&r);
        let mut plain: Bf = c.clone();
        crate::short_get::patch(&mut plain, &[WINDOW_CASE]).unwrap();
        let before: Vec<Fin> = hit_runs(&r, &plain);
        assert!(before.iter().any(|f| says(f, GET_CAP) >= 1), "without the cut no run shows {GET_CAP}");
        assert!(before.iter().any(|f| says(f, SECOND_CAP) >= 1), "without the cut no run shows {SECOND_CAP}");
        let mut cut: Bf = b.clone();
        crate::short_get::patch(&mut cut, &[WINDOW_CASE]).unwrap();
        let f: &Flow = get_flow(&cut);
        let (e19, e25): (u16, u16) = (at_name(f, "Event19"), at_name(f, "Event25"));
        let after: Vec<Fin> = hit_runs(&r, &cut);
        assert!(after.iter().any(|x| goes_to(x, e19)), "no run reaches Event19");
        assert!(after.iter().any(|x| goes_to(x, e25)), "no run reaches Event25");
        for x in &after {
            assert_eq!(says(x, GET_MSG), 1, "a run does not show the get message once");
            assert_eq!(says(x, GET_CAP), 0, "a run reaches Event30");
            assert_eq!(says(x, SECOND_CAP), 0, "a run reaches Event44");
        }
    }

    #[test]
    fn a_mixed_build_gives_the_minigame_key_one_box() {
        let Some((r, x)) = mix() else { return };
        let bf: Bf = mod_flow(&r, &x.b, crate::ap::WINDOW_FILE);
        let f: &Flow = get_flow(&bf);
        for (say, cap) in [("Event19", "Event30"), ("Event25", "Event44")] {
            let n: u16 = next_by_name(f, say);
            assert!(!reach_from(f, n).contains(&at_name(f, cap)), "{say} still leads to {cap}");
            assert_ne!(n, at_name(f, cap), "{say} still leads to {cap}");
        }
    }

    #[test]
    fn with_the_setting_off_the_minigame_key_window_keeps_its_second_box() {
        let Some((r, x)) = off() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let raw: Vec<u8> = mod_raw(&mut rf, &x.b, crate::ap::WINDOW_FILE).unwrap_or_else(|| rf.read_zs(crate::ap::WINDOW_FILE).unwrap());
        let bf: Bf = Bf::parse(&raw).unwrap();
        let f: &Flow = get_flow(&bf);
        assert_eq!(next_by_name(f, "Event19"), at_name(f, "Event30"));
        assert_eq!(next_by_name(f, "Event25"), at_name(f, "Event44"));
    }

    fn map_off(f: &Flow) -> Vec<usize> {
        (0..f.events.len())
            .filter(|&i| {
                let k: &Kind = &f.events[i].kind;
                matches!(k, Kind::Action { .. }) && text(k, "GameDataName").as_deref() == Some(MAP_FLAG) && param(k, "Value") == Some(&FVal::Bool(0))
            })
            .collect()
    }

    fn check_paid_end(old: &Bf, new: &Bf) {
        let o: &Flow = tcg(old);
        let f: &Flow = tcg(new);
        let offs: Vec<usize> = map_off(o);
        let [i] = offs.as_slice() else { panic!("the old flow sets {MAP_FLAG} false in {offs:?}") };
        let Kind::Action { next: was, .. } = &o.events[*i].kind else { panic!() };
        assert_eq!(*was, NONE, "the old false set does not end");
        assert_eq!(map_off(f), vec![*i], "the new flow sets {MAP_FLAG} false elsewhere");
        let Kind::Action { next, .. } = &f.events[*i].kind else { panic!("event {i} is no longer an action") };
        let mut want: Event = o.events[*i].clone();
        if let Kind::Action { next: n, .. } = &mut want.kind {
            *n = *next;
        }
        assert_eq!(f.events[*i], want, "event {i} changed beyond its next");
        assert!(usize::from(*next) >= o.events.len() && usize::from(*next) < f.events.len(), "event {i} does not go on to a new event: {next}");
        let k: &Kind = &f.events[usize::from(*next)].kind;
        let Kind::Sub { next: after, flow, entry: en, .. } = k else { panic!("event {i} is not followed by a sub call: {k:?}") };
        assert_eq!((flow.as_str(), en.as_str(), *after), ("", END_ENTRY, NONE));
        let os: &Entry = entry(o, START);
        let ns: &Entry = entry(f, START);
        assert_eq!((&ns.name, ns.main, &ns.vars, ns.pad), (&os.name, os.main, &os.vars, os.pad));
        assert_eq!(ns.subs.iter().filter(|&&s| s == *next).count(), 1, "{START} subs {:?}", ns.subs);
        assert_eq!(ns.subs.iter().copied().filter(|s| s != next).collect::<Vec<u16>>(), os.subs, "{START} lost or changed old subs");
    }

    fn gift_next(f: &Flow) -> u16 {
        let pe: &Entry = entry(f, PASS_ENTRY);
        let Kind::Switch { cases, .. } = &f.events[usize::from(pe.main)].kind else { panic!("PassOnKey does not start at a switch") };
        let no: u16 = cases.iter().find(|c| c.val == 1).unwrap().ev;
        let Kind::Action { next: g, .. } = &f.events[usize::from(no)].kind else { panic!("the false case is not an action") };
        let Kind::Sub { next, flow, entry: en, .. } = &f.events[usize::from(*g)].kind else { panic!("the flag set is not followed by the gift") };
        assert_eq!((flow.as_str(), en.as_str()), GIFT_SUB);
        *next
    }

    #[test]
    fn on_a_hand_built_flow_the_paid_game_ends_through_a_new_end_call_after_the_map_menu_line() {
        let (old, b): (Bf, Bf) = quit_hand();
        check_paid_end(&old, &b);
        assert_eq!(gift_next(tcg(&b)), NONE, "the gift sub no longer ends PassOnKey");
        let mut s: Sim = quit_sim(&b);
        for flag in [false, true] {
            for f in run_at(&mut s, START, flag) {
                assert_eq!(calls_of(&f, &end_call()), 1, "{START} with the flag {flag} does not call End once");
            }
        }
    }

    fn differs_game(b: &mut Bf, what: &str) {
        let e: String = salesman_flow(b, HAMMER).expect_err(&format!("salesman_flow accepted {what}")).to_string();
        assert!(e.contains("the game files differ"), "{what}: {e}");
    }

    #[test]
    fn salesman_flow_rejects_a_flow_with_no_start_minigame_entry_or_two_map_menu_false_sets() {
        let mut none: Bf = quit_flow();
        none.flows[0].entries.iter_mut().find(|e| e.name == START).unwrap().name = "SomethingElse".to_string();
        differs_game(&mut none, "a flow with no StartMinigame entry");
        let mut two: Bf = quit_flow();
        let extra: Event = ev("Event999", map_set(NONE, false));
        two.flows[0].events.push(extra);
        assert_eq!(map_off(&two.flows[0]).len(), 2);
        differs_game(&mut two, "a flow with two false sets");
    }

    fn pos_of(f: &Fin, what: &str) -> Vec<usize> {
        lines(&f.m.log).iter().enumerate().filter(|(_, (_, t))| t.ends_with(&format!(" call {what}"))).map(|(i, _)| i).collect()
    }

    #[test]
    fn the_first_paid_game_gives_the_item_once_and_then_ends_the_game_once() {
        let Some(r) = real() else { return };
        let (_, b): (Bf, Bf) = edited_tcg(&r, HAMMER);
        let mut s: Sim = tcg_sim(&r, &b);
        for f in play(&mut s, false) {
            let gift: Vec<usize> = pos_of(&f, &gift_call());
            let end: Vec<usize> = pos_of(&f, &end_call());
            assert_eq!(gift.len(), 1, "the gift sub is not called once");
            assert_eq!(end.len(), 1, "the End entry is not called once");
            assert!(gift[0] < end[0], "End runs before the gift: gift {gift:?} end {end:?}");
        }
    }

    #[test]
    fn a_later_paid_game_gives_nothing_and_ends_the_game_once() {
        let Some(r) = real() else { return };
        let (_, b): (Bf, Bf) = edited_tcg(&r, HAMMER);
        let mut s: Sim = tcg_sim(&r, &b);
        for f in play(&mut s, true) {
            assert_eq!(calls_of(&f, &gift_call()), 0);
            assert_eq!(calls_of(&f, &end_call()), 1, "the End entry is not called once");
        }
    }

    #[test]
    fn the_game_flow_after_salesman_flow_ends_the_paid_game_through_a_new_end_call() {
        let Some(r) = real() else { return };
        let (old, b): (Bf, Bf) = edited_tcg(&r, HAMMER);
        let offs: Vec<usize> = map_off(tcg(&old));
        assert_eq!(offs, vec![247], "the game's false set is not event 247");
        check_paid_end(&old, &b);
        assert_eq!(gift_next(tcg(&b)), NONE);
    }

    const RING_ITEM: &str = "Small Key Ring (Treasure Chest Game)";

    fn ringed(s: Settings, more: &[(&str, Value)]) -> Settings {
        let mut s: Settings = s;
        let ring: [(&str, Value); 3] = [(crate::key_rings::SMALL, Value::s("keysanity")), (crate::key_rings::MODE, Value::s("selection")), (crate::key_rings::PICK, Value::set(&["treasure_chest_game"]))];
        for (k, v) in ring.iter().chain(more.iter()) {
            s.set(k, v.clone()).unwrap();
        }
        s.finish().unwrap()
    }

    fn ring_wide() -> Settings {
        ringed(wide(), &[(crate::slice::skulls::SETTING, Value::s("all"))])
    }

    fn rings_at(g: &Generated) -> Vec<String> {
        g.seed_file.placements.iter().filter(|(_, i)| i.as_str() == RING_ITEM).map(|(l, _)| l.clone()).collect()
    }

    fn ring_wide_seeds(start: usize) {
        let d: Data = Data::load().unwrap();
        let s: Settings = ring_wide();
        for n in start..start + 5 {
            let g: Generated = generate_data(&d, &s, &format!("tcg ring wide {n}"), &GenOpts::default()).unwrap();
            let at: Vec<String> = rings_at(&g);
            assert_eq!(at.len(), 1, "seed {n}: {at:?}");
            assert_eq!(keys_at(&g), Vec::<String>::new(), "seed {n}");
            for l in &at {
                assert!(!crate::start_state::KAKARIKO_LOCATIONS.contains(&l.as_str()), "seed {n}: ring at {l}");
                assert!(once(&d, l), "seed {n}: ring at {l} where once is false");
                assert!(!crate::slice::skulls::is_skull(&d, l), "seed {n}: ring at Gold Skulltula {l}");
            }
        }
    }

    parts!(
        ring_wide_seeds,
        with_every_check_on_the_ring_is_away_from_new_game_checks_skulltulas_and_unjoined_copies_in_seeds_0_to_4 = 0,
        with_every_check_on_the_ring_is_away_from_new_game_checks_skulltulas_and_unjoined_copies_in_seeds_5_to_9 = 5,
        with_every_check_on_the_ring_is_away_from_new_game_checks_skulltulas_and_unjoined_copies_in_seeds_10_to_14 = 10,
        with_every_check_on_the_ring_is_away_from_new_game_checks_skulltulas_and_unjoined_copies_in_seeds_15_to_19 = 15
    );

    #[test]
    fn the_ring_is_refused_at_a_gold_skulltula_and_treated_as_the_key_at_shop_shelves() {
        let d: Data = Data::load().unwrap();
        let s: Settings = ring_wide();
        let pr: Prep = prepare(&d, &s, "tcg ring allowed", &[]).unwrap();
        let own: &Data = pr.owned.as_ref().unwrap_or(&d);
        let ring: crate::logic_items::ItemId = pr.w.item(RING_ITEM).unwrap();
        let key: crate::logic_items::ItemId = pr.w.item(KEY_ITEM).unwrap();
        let ok = |it: crate::logic_items::ItemId, l: LocId| -> bool { crate::slice::generate::allowed(own, &pr.w, &pr.p, it, l) };
        let g: Generated = generate_data(&d, &s, "tcg ring allowed", &GenOpts::default()).unwrap();
        let shelves: Vec<LocId> = g.seed_file.shops.keys().filter_map(|n| pr.w.loc(n)).collect();
        let open: usize = shelves.iter().filter(|l| ok(key, **l)).count();
        println!("shop shelves: {} in the world, the key is allowed at {open}", shelves.len());
        assert!(open > 0, "{open} of {}", shelves.len());
        for l in &shelves {
            assert_eq!(ok(ring, *l), ok(key, *l), "{}", pr.w.locs[*l].name);
        }
        assert!(!ok(key, pr.w.loc(SKULL).unwrap()));
        assert!(!ok(ring, pr.w.loc(SKULL).unwrap()));
        assert!(ok(ring, pr.w.loc(ONE_COPY).unwrap()));
    }

    #[test]
    fn a_plando_ring_at_the_salesman_is_placed_there() {
        let d: Data = Data::load().unwrap();
        let o: GenOpts = GenOpts { plando: vec![crate::slice::plando::parse(&format!("{SALESMAN}={RING_ITEM}")).unwrap()], ..GenOpts::default() };
        let g: Generated = generate_data(&d, &ringed(with(true), &[]), "tcg ring plando", &o).unwrap_or_else(|e| panic!("the plando ring at the Salesman was refused: {e}"));
        assert_eq!(g.seed_file.placements.get(SALESMAN).map(|s| s.as_str()), Some(RING_ITEM));
        assert_eq!(rings_at(&g), vec![SALESMAN.to_string()]);
        assert_eq!(keys_at(&g), Vec::<String>::new());
        let back: SeedFile = SeedFile::parse(&g.seed_file.to_text()).unwrap();
        assert_eq!(back.placements.get(SALESMAN).map(|s| s.as_str()), Some(RING_ITEM));
    }

    #[test]
    fn the_spoiler_lists_a_ring_in_a_pot_among_the_key_items_at_pickup_spots() {
        let g: Generated = gen_with(&ringed(holders(), &[]), "tcg ring pot", &[format!("{POT}={RING_ITEM}")], true).unwrap_or_else(|e| panic!("the plando ring at {POT} was refused: {e}"));
        assert_eq!(g.seed_file.placements.get(POT).map(|s| s.as_str()), Some(RING_ITEM));
        let t: String = g.spoiler.expect("no spoiler");
        let at: usize = t.find("Key items at pickup spots").expect("no Key items at pickup spots section");
        let part: &str = &t[at..];
        assert!(part.lines().any(|x| x.starts_with(&format!("  {POT}: {RING_ITEM} as "))), "{POT} is not listed: {part}");
    }

    #[test]
    fn the_ring_kind_is_the_kind_of_the_ring_data_item() {
        let d: Data = Data::load().unwrap();
        assert_eq!(RING_KIND, "TCGSmallKeyRing");
        assert_eq!(d.item(RING_ITEM).map(|i| i.kind.as_str()), Some(RING_KIND));
    }

    use crate::key_rings::Scope;

    const FIRE_RING: &str = "Small Key Ring (Fire Temple)";
    const RING_GET: &str = "You got a Small Key Ring for the Treasure Chest Game!";
    const KEY_GET: &str = "You got a Small Key for the Treasure Chest Game!";
    const HELD: &str = "\nSmall Keys held for that place: ";
    const HAND_LEN: usize = 5984;
    const HAND_SUM: u64 = 7278619667466464034;
    const MEDI_KEYS: [&str; 6] = ["Talk_01", "Talk_09", "Talk_02", "Talk_03", "Talk_17", "Talk_18"];

    fn scope_seed(item: &str) -> SeedFile {
        let mut s: SeedFile = SeedFile::new("x", &Settings::default(), "g", Default::default()).unwrap();
        s.placements.insert("A".to_string(), item.to_string());
        s
    }

    fn sum(b: &[u8]) -> u64 {
        b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, x| (h ^ u64::from(*x)).wrapping_mul(0x0100_0000_01b3))
    }

    fn rel(base: usize, end: u16, at: u16) -> String {
        if at == end {
            "end".to_string()
        } else if usize::from(at) >= base {
            format!("new {}", usize::from(at) - base)
        } else {
            format!("old {at}")
        }
    }

    fn shape(f: &Flow, base: usize, end: u16) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (i, e) in f.events.iter().enumerate().skip(base) {
            let name: String = if e.name == format!("Key{i}") { format!("Key new {}", i - base) } else { e.name.clone() };
            let step: String = match &e.kind {
                Kind::Action { next, actor, act, params } => {
                    let a: &Actor = &f.actors[usize::from(*actor)];
                    format!("{} does {} {params:?} then {}", a.name, a.actions[usize::from(*act)], rel(base, end, *next))
                }
                Kind::Switch { actor, query, cases, params } => {
                    let a: &Actor = &f.actors[usize::from(*actor)];
                    let to: Vec<String> = cases.iter().map(|c| format!("{}:{}", c.val, rel(base, end, c.ev))).collect();
                    format!("{} asks {} {params:?} then {to:?}", a.name, a.queries[usize::from(*query)])
                }
                k => format!("{k:?}"),
            };
            out.push(format!("{name}: {step}"));
        }
        out
    }

    fn credited_hand() -> Vec<u8> {
        let mut b: Bf = hand_with(true);
        credit_window(&mut b).unwrap();
        b.write().unwrap()
    }

    fn all_six() -> BTreeSet<String> {
        (1..=6).map(door).chain([format!("{COUNT}=6")]).collect()
    }

    fn asks_door(k: &Kind) -> bool {
        matches!(k, Kind::Switch { .. }) && text(k, "GameDataName").is_some_and(|n| n.starts_with("OOTRR_TCG_Door_"))
    }

    fn door_asks(f: &Flow, base: usize) -> Vec<usize> {
        (base..f.events.len()).filter(|&i| asks_door(&f.events[i].kind)).collect()
    }

    fn check_once(s: &mut Sim, old: &str) {
        let fins: Vec<Fin> = run_window(s, WINDOW_ENTRY, 0, Env::new());
        assert!(!fins.is_empty());
        for f in &fins {
            assert_eq!(doors_set(f), want_after(0), "{:?}", f.m.writes);
            assert_eq!(reached(f, old), 1, "the window's old start {old}");
        }
    }

    fn check_ring_doors(s: &mut Sim, set: usize) -> Vec<Fin> {
        let fins: Vec<Fin> = run_window(s, WINDOW_ENTRY, set, Env::new());
        assert!(!fins.is_empty(), "{set} doors open before");
        for f in &fins {
            for n in 1..=6 {
                let w: Option<&str> = f.m.writes.get(&door(n)).map(|x| x.as_str());
                assert!(w == Some("true") || (w.is_none() && n <= set), "{set} doors open before: {} is not set at the end, writes {:?}", door(n), f.m.writes);
            }
            assert_eq!(f.m.writes.get(FIELD_KEYS).map(|x| x.as_str()), Some("6"), "{set} doors open before: {:?}", f.m.writes);
        }
        fins
    }

    fn check_ring_credit(s: &mut Sim, old: &str, set: usize) {
        for f in &check_ring_doors(s, set) {
            assert_eq!(reached(f, old), 1, "{set} doors open before: the window's old start {old}");
            assert!(!f.m.writes.contains_key(MINI_NUM), "{set} doors open before: {MINI_NUM} changed");
        }
    }

    fn check_ring_chain(old: &Bf, new: &Bf) {
        let o: &Flow = get_flow(old);
        let f: &Flow = get_flow(new);
        let base: usize = o.events.len();
        let oe: &Entry = entry(o, WINDOW_ENTRY);
        let ne: &Entry = entry(f, WINDOW_ENTRY);
        assert_eq!(&f.events[..base], &o.events[..], "the flow's own events changed");
        for e in &o.entries {
            if e.name != WINDOW_ENTRY {
                assert_eq!(entry(f, &e.name), e, "{}", e.name);
            }
        }
        assert_eq!(ne.subs, oe.subs);
        assert!(usize::from(ne.main) >= base, "the window does not start at a new event");
        assert_eq!(f.events[usize::from(ne.main)].name, MARK);
        assert_eq!(f.events.iter().filter(|e| e.name == MARK).count(), 1);
        assert_eq!(door_asks(f, base), Vec::<usize>::new(), "the ring chain asks a door flag");
        let (w, at): (BTreeSet<String>, u16) = door_walk(f, base, ne.main, 0);
        assert!(all_six().is_subset(&w), "the ring chain sets {w:?}");
        assert_eq!(at, oe.main, "the ring chain does not end at the window's old start");
    }

    fn check_same_twice(b: &Bf) {
        let mut again: Bf = b.clone();
        credit_window(&mut again).unwrap();
        assert_eq!(&again, b);
        let w: Vec<u8> = b.write().unwrap();
        let back: Bf = Bf::parse(&w).unwrap();
        assert_eq!(&back, b);
        assert_eq!(back.write().unwrap(), w);
    }

    #[test]
    fn outside_a_ring_scope_the_credited_hand_built_flow_is_byte_for_byte_what_it_was() {
        assert_eq!(crate::key_rings::amount(PACK_TAG), 1);
        let w: Vec<u8> = credited_hand();
        assert_eq!((w.len(), sum(&w)), (HAND_LEN, HAND_SUM));
        {
            let _on: Scope = crate::key_rings::enter(&scope_seed(RING_ITEM));
            assert_eq!(crate::key_rings::amount(PACK_TAG), 6);
        }
        assert_eq!(crate::key_rings::amount(PACK_TAG), 1);
        assert_eq!(credited_hand(), w);
        let mut b: Bf = hand_with(true);
        credit_window(&mut b).unwrap();
        let mut s: Sim = field_sim(&b);
        check_once(&mut s, OLD_MAIN);
    }

    #[test]
    fn outside_a_ring_scope_doors_builds_the_same_chain_on_the_game_flow_as_on_the_hand_built_flow() {
        let Some(r) = real() else { return };
        let mut hand: Flow = get_flow(&hand_with(true)).clone();
        let hb: usize = hand.events.len();
        let hf: u16 = doors(&mut hand, 0).unwrap();
        let old: Bf = game_flow(&r);
        let mut game: Flow = get_flow(&old).clone();
        let gb: usize = game.events.len();
        let end: u16 = entry(&game, WINDOW_ENTRY).main;
        let gf: u16 = doors(&mut game, end).unwrap();
        assert_eq!(shape(&game, gb, end), shape(&hand, hb, 0));
        assert_eq!(rel(gb, end, gf), rel(hb, 0, hf));
        assert_eq!(game.events.len() - gb, 18);
        assert_eq!(&game.events[..gb], &get_flow(&old).events[..]);
        assert_eq!(game.entries, get_flow(&old).entries);
        let mut b: Bf = old.clone();
        credit_window(&mut b).unwrap();
        let mut s: Sim = game_sim(&r, &b);
        check_once(&mut s, OLD_MAIN);
    }

    #[test]
    fn inside_a_scope_with_only_a_fire_temple_ring_doors_builds_the_one_door_chain() {
        let w: Vec<u8> = credited_hand();
        let _on: Scope = crate::key_rings::enter(&scope_seed(FIRE_RING));
        assert_eq!(crate::key_rings::amount("FireTemple"), 8);
        assert_eq!(crate::key_rings::amount(PACK_TAG), 1);
        assert_eq!(credited_hand(), w);
        let mut f: Flow = get_flow(&hand_with(true)).clone();
        let base: usize = f.events.len();
        let first: u16 = doors(&mut f, 1).unwrap();
        for open in 0..=6 {
            let (got, at): (BTreeSet<String>, u16) = door_walk(&f, base, first, open);
            assert_eq!(got, door_want(open), "{open} doors open before");
            assert_eq!(at, 1, "{open} doors open before");
        }
    }

    #[test]
    fn inside_the_ring_scope_on_a_hand_built_flow_the_key_window_with_no_door_open_sets_all_six_and_the_count_to_six_then_runs_once() {
        let _on: Scope = crate::key_rings::enter(&scope_seed(RING_ITEM));
        let mut b: Bf = hand_with(true);
        credit_window(&mut b).unwrap();
        let mut s: Sim = field_sim(&b);
        check_ring_credit(&mut s, OLD_MAIN, 0);
    }

    #[test]
    fn inside_the_ring_scope_on_a_hand_built_flow_the_key_window_with_two_doors_open_sets_all_six_and_the_count_to_six() {
        let _on: Scope = crate::key_rings::enter(&scope_seed(RING_ITEM));
        let mut b: Bf = hand_with(true);
        credit_window(&mut b).unwrap();
        let mut s: Sim = field_sim(&b);
        check_ring_credit(&mut s, OLD_MAIN, 2);
    }

    #[test]
    fn inside_the_ring_scope_the_hand_built_chain_asks_no_door_flag_starts_at_the_mark_and_a_second_credit_adds_nothing() {
        let _on: Scope = crate::key_rings::enter(&scope_seed(RING_ITEM));
        let old: Bf = hand_with(true);
        let mut b: Bf = old.clone();
        credit_window(&mut b).unwrap();
        check_ring_chain(&old, &b);
        check_same_twice(&b);
    }

    #[test]
    fn inside_the_ring_scope_doors_on_a_hand_built_flow_sets_all_six_whatever_is_open_and_ends_at_the_given_event() {
        let _on: Scope = crate::key_rings::enter(&scope_seed(RING_ITEM));
        let old: Flow = get_flow(&hand_with(true)).clone();
        let mut f: Flow = old.clone();
        let base: usize = f.events.len();
        let first: u16 = doors(&mut f, 1).unwrap();
        assert!(usize::from(first) >= base, "doors returned an old event {first}");
        assert_eq!(&f.events[..base], &old.events[..]);
        assert_eq!(f.entries, old.entries);
        for open in 0..=6 {
            let (got, at): (BTreeSet<String>, u16) = door_walk(&f, base, first, open);
            assert!(all_six().is_subset(&got), "{open} doors open before: {got:?}");
            assert_eq!(at, 1, "{open} doors open before");
        }
    }

    #[test]
    fn inside_the_ring_scope_the_game_key_window_with_no_door_open_sets_all_six_and_the_count_to_six_then_runs_once() {
        let Some(r) = real() else { return };
        let _on: Scope = crate::key_rings::enter(&scope_seed(RING_ITEM));
        let mut b: Bf = game_flow(&r);
        credit_window(&mut b).unwrap();
        let mut s: Sim = game_sim(&r, &b);
        check_ring_credit(&mut s, OLD_MAIN, 0);
    }

    #[test]
    fn inside_the_ring_scope_the_game_key_window_with_two_doors_open_sets_all_six_and_the_count_to_six() {
        let Some(r) = real() else { return };
        let _on: Scope = crate::key_rings::enter(&scope_seed(RING_ITEM));
        let mut b: Bf = game_flow(&r);
        credit_window(&mut b).unwrap();
        let mut s: Sim = game_sim(&r, &b);
        check_ring_credit(&mut s, OLD_MAIN, 2);
    }

    #[test]
    fn inside_the_ring_scope_the_game_chain_asks_no_door_flag_starts_at_the_mark_and_rewrites_byte_for_byte() {
        let Some(r) = real() else { return };
        let _on: Scope = crate::key_rings::enter(&scope_seed(RING_ITEM));
        let old: Bf = game_flow(&r);
        let mut b: Bf = old.clone();
        credit_window(&mut b).unwrap();
        check_ring_chain(&old, &b);
        check_same_twice(&b);
    }

    #[test]
    fn ringed_is_true_only_inside_a_scope_that_holds_the_treasure_chest_game_ring() {
        assert!(!super::ringed());
        {
            let _on: Scope = crate::key_rings::enter(&scope_seed(RING_ITEM));
            assert!(super::ringed());
            assert!(!crate::key_rings::active());
            assert_eq!(crate::key_rings::amount("FireTemple"), 1);
        }
        assert!(!super::ringed());
        {
            let _on: Scope = crate::key_rings::enter(&scope_seed(FIRE_RING));
            assert!(!super::ringed());
            assert!(crate::key_rings::active());
        }
        assert!(!super::ringed());
        {
            let _on: Scope = crate::key_rings::enter(&scope_seed(KEY_ITEM));
            assert!(!super::ringed());
        }
    }

    fn plain(s: &str) -> String {
        let mut out: String = String::new();
        let mut deep: usize = 0;
        for c in s.chars() {
            match c {
                '{' => deep += 1,
                '}' => deep = deep.saturating_sub(1),
                _ if deep == 0 => out.push(c),
                _ => {}
            }
        }
        out
    }

    fn texts(names: &crate::msbt::Msbt, english: bool, count: bool) -> (String, String) {
        let (n, g): (Vec<crate::msbt::Tok>, Vec<crate::msbt::Tok>) = key_texts(names, english, count).unwrap();
        (crate::msbt::to_markup(&n), crate::msbt::to_markup(&g))
    }

    #[test]
    fn inside_the_ring_scope_the_english_key_texts_say_small_key_ring_for_the_treasure_chest_game() {
        let Some(r) = real() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let names: crate::msbt::Msbt = msbt_in(&rf.read_zs(USEN).unwrap(), crate::dungeon_text::NAMES);
        let before: [(String, String); 2] = [texts(&names, true, false), texts(&names, true, true)];
        assert_eq!(before[0].0, FULL_NAME);
        assert_eq!(plain(&before[0].1), KEY_GET);
        assert_eq!(plain(&before[1].1), format!("{KEY_GET}{HELD}"));
        {
            let _on: Scope = crate::key_rings::enter(&scope_seed(RING_ITEM));
            let (name, get): (String, String) = texts(&names, true, false);
            assert!(name.contains("Small Key Ring") && name.contains(PLACE), "{name}");
            assert_eq!(plain(&get), RING_GET);
            let (counted_name, counted): (String, String) = texts(&names, true, true);
            assert_eq!(counted_name, name);
            assert_eq!(plain(&counted), format!("{RING_GET}{HELD}"));
            assert!(counted.contains(&crate::dungeon_text::count_tag(COUNT_PLACE).unwrap()), "{counted}");
        }
        assert_eq!([texts(&names, true, false), texts(&names, true, true)], before);
    }

    #[test]
    fn inside_the_ring_scope_the_key_texts_of_other_languages_hold_the_item_name_times_six_and_the_place() {
        let Some(r) = real() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let ls: Vec<String> = crate::hints::languages(&rf).unwrap().into_iter().filter(|l| !crate::dungeon_text::is_english(l)).collect();
        assert!(!ls.is_empty());
        for l in &ls {
            let names: crate::msbt::Msbt = msbt_in(&rf.read_zs(l).unwrap(), crate::dungeon_text::NAMES);
            let item: String = crate::msbt::to_markup(&crate::dungeon_text::name(&names, "Item_Dungeon_SmallKey_Name").unwrap());
            let six: String = format!("{item} x6");
            let before: [(String, String); 2] = [texts(&names, false, false), texts(&names, false, true)];
            for (n, g) in &before {
                assert!(!n.contains(&six) && !g.contains(&six), "{l}: {n} / {g}");
            }
            {
                let _on: Scope = crate::key_rings::enter(&scope_seed(RING_ITEM));
                for count in [false, true] {
                    let (n, g): (String, String) = texts(&names, false, count);
                    assert!(n.contains(&six) && n.contains(PLACE), "{l}: {n}");
                    assert!(g.contains(&six) && g.contains(PLACE), "{l}: {g}");
                }
            }
            assert_eq!([texts(&names, false, false), texts(&names, false, true)], before, "{l}");
        }
    }

    fn ring_room() -> Option<(PathBuf, &'static Build)> {
        let r: PathBuf = real()?;
        static B: OnceLock<Build> = OnceLock::new();
        let b: &'static Build = B.get_or_init(|| make(&r, &ringed(with(true), &[]), "tcg ring room", &[format!("{}={RING_ITEM}", room_name(0))], "rr"));
        Some((r, b))
    }

    fn ring_pot() -> Option<(PathBuf, &'static Build)> {
        let r: PathBuf = real()?;
        static B: OnceLock<Build> = OnceLock::new();
        let b: &'static Build = B.get_or_init(|| make(&r, &ringed(holders(), &[]), "tcg ring pot", &[format!("{POT}={RING_ITEM}")], "rp"));
        Some((r, b))
    }

    fn rewritten(r: &PathBuf, b: &Built, rel: &str) -> Bf {
        let mut rf: Romfs = Romfs::open(r).unwrap();
        let raw: Vec<u8> = mod_raw(&mut rf, b, rel).unwrap_or_else(|| panic!("the mod has no {rel}"));
        let bf: Bf = Bf::parse(&raw).unwrap();
        assert_eq!(bf.write().unwrap(), raw, "{rel} does not rewrite byte for byte");
        bf
    }

    fn no_cancelled_events(r: &PathBuf, b: &Built) {
        let mut rf: Romfs = Romfs::open(r).unwrap();
        let w: Option<(crate::staging::Out, crate::flow_extra::analyzed::Added)> = crate::flow_extra::analyzed::worked(&mut rf, &b.root.join("romfs")).unwrap();
        assert!(w.is_none(), "{:?}", w.map(|(_, a)| crate::flow_extra::analyzed::lines(&a)));
    }

    #[test]
    fn a_build_with_the_ring_at_a_room_chest_credits_all_six_doors_in_the_key_window_and_rewrites_byte_for_byte() {
        let Some((r, x)) = ring_room() else { return };
        assert_eq!(x.seed.placements.get(&room_name(0)).map(|s| s.as_str()), Some(RING_ITEM));
        assert_eq!(keys_at_seed(&x.seed), Vec::<String>::new());
        assert_eq!(crate::key_rings::amount(PACK_TAG), 1);
        let bf: Bf = rewritten(&r, &x.b, crate::ap::WINDOW_FILE);
        let f: &Flow = get_flow(&bf);
        let base: usize = get_flow(&game_flow(&r)).events.len();
        let mark: usize = f.events.iter().position(|e| e.name == MARK).expect("no credit chain in the mod's GetPouchContent");
        assert!(reach_from(f, entry(f, WINDOW_ENTRY).main).contains(&(mark as u16)), "the key window entry does not reach {MARK}");
        assert_eq!(door_asks(f, base), Vec::<usize>::new(), "the mod's key window asks a door flag");
        let mut s: Sim = game_sim(&r, &bf);
        check_ring_doors(&mut s, 0);
        check_ring_doors(&mut s, 2);
        rewritten(&r, &x.b, GAME_FILE);
        no_cancelled_events(&r, &x.b);
    }

    fn keys_at_seed(s: &SeedFile) -> Vec<String> {
        s.placements.iter().filter(|(_, i)| i.as_str() == KEY_ITEM).map(|(l, _)| l.clone()).collect()
    }

    #[test]
    fn a_build_with_the_ring_in_a_pot_credits_all_six_doors_in_both_get_flows_and_rewrites_byte_for_byte() {
        let Some((r, x)) = ring_pot() else { return };
        assert_eq!(x.seed.placements.get(POT).map(|s| s.as_str()), Some(RING_ITEM));
        assert_eq!(keys_at_seed(&x.seed), Vec::<String>::new());
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        for ((flow, i, _), file) in crate::dungeon_packs::GETS.iter().zip(GET_FILES) {
            let van: Bf = Bf::parse(&rf.read_zs(file).unwrap()).unwrap();
            let base: usize = van.flows.iter().find(|f| f.name == *flow).unwrap().events.len();
            let bf: Bf = rewritten(&r, &x.b, file);
            let f: &Flow = bf.flows.iter().find(|f| f.name == *flow).unwrap();
            let asks: Vec<usize> = (0..f.events.len()).filter(|&j| asks_pack(&f.events[j].kind)).collect();
            assert_eq!(asks.len(), 1, "{flow}: switches on {PACK_NAME}: {asks:?}");
            let Kind::Action { next: first, .. } = f.events[*i].kind else { panic!("{flow} event {i} is not an action in the mod") };
            assert!(reach_from(f, first).contains(&(asks[0] as u16)), "{flow}: the pouch add does not reach the {PACK_NAME} switch");
            let Kind::Switch { cases, .. } = &f.events[asks[0]].kind else { panic!() };
            let yes: u16 = cases.iter().find(|c| c.val == 0).unwrap().ev;
            let rest: u16 = past_asks(f, cases.iter().find(|c| c.val == 1).unwrap().ev);
            for open in [0usize, 2, 6] {
                let (got, at): (BTreeSet<String>, u16) = door_steps(f, base, yes, open);
                assert!(all_six().is_subset(&got), "{flow} {open} doors open before: {got:?}");
                assert_eq!(at, rest, "{flow} {open} doors open before");
            }
        }
        assert!(mod_rel(&x.b, "Pack/Actor/Obj_TCGKey_Market.pack.zs").is_file(), "the mod has no key pack");
        let bf: Bf = rewritten(&r, &x.b, crate::ap::WINDOW_FILE);
        let base: usize = get_flow(&game_flow(&r)).events.len();
        assert_eq!(door_asks(get_flow(&bf), base), Vec::<usize>::new(), "the mod's key window asks a door flag");
        no_cancelled_events(&r, &x.b);
    }

    fn medi_ring() -> SeedFile {
        let m: std::collections::BTreeMap<String, String> = [(crate::flow_extra::MEDIGORON.to_string(), RING_ITEM.to_string())].into_iter().collect();
        SeedFile::new("s", &Settings::default(), "g", m).unwrap()
    }

    fn one_line(s: &str) -> String {
        plain(s).split_whitespace().collect::<Vec<&str>>().join(" ")
    }

    #[test]
    fn inside_the_ring_scope_medigoron_with_the_prize_text_shown_names_the_small_key_ring() {
        let d: Data = super::with(Data::load().unwrap(), true);
        let seed: SeedFile = medi_ring();
        let _on: Scope = crate::key_rings::enter(&seed);
        let keyed: SeedFile = crate::key_rings::prepare(&seed);
        assert_eq!(keyed.placements.get(crate::flow_extra::MEDIGORON).map(|s| s.as_str()), Some(KEY_ITEM));
        let eds: Vec<crate::prize_text::plan::Edit> = crate::prize_text::plan::edits(&d, &keyed, false, &crate::npc_hints::Opts::default(), true);
        let medi: Vec<&crate::prize_text::plan::Edit> = eds.iter().filter(|e| e.file == crate::prize_text::data::MEDIGORON).collect();
        for key in MEDI_KEYS {
            let e: &crate::prize_text::plan::Edit = medi.iter().find(|e| e.key == key).unwrap_or_else(|| panic!("no Medigoron line {key}"));
            assert!(e.body.contains(RING_ITEM), "{key}: {}", e.body);
        }
    }

    #[test]
    fn a_build_with_the_ring_at_medigoron_and_the_prize_text_shown_names_the_ring_in_his_lines() {
        let Some(r) = real() else { return };
        let s: Settings = ringed(medi_only(), &[(crate::prize_text::SETTING, Value::Bool(true)), (crate::prize_text::REVEAL, Value::Bool(true))]);
        let x: Build = make(&r, &s, "tcg ring medigoron", &[format!("{}={RING_ITEM}", crate::flow_extra::MEDIGORON)], "rm");
        assert_eq!(x.seed.placements.get(crate::flow_extra::MEDIGORON).map(|s| s.as_str()), Some(RING_ITEM));
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let raw: Vec<u8> = mod_raw(&mut rf, &x.b, USEN).unwrap_or_else(|| panic!("the mod has no {USEN}"));
        let m: crate::msbt::Msbt = msbt_in(&raw, crate::prize_text::data::MEDIGORON);
        for key in MEDI_KEYS {
            let t: String = one_line(&markup(&m, key));
            assert!(t.contains(RING_ITEM), "{key}: {t}");
        }
    }

    const RING_PROJECT: &str = "Item_KeyRing_Market";
    const GIFT: &str = "GC Rolling Goron as Adult";
    const HELD_PLAIN: &str = "Obj_PlainHeldKey";
    const SINGLE_KEY: &str = "Obj_Dungeon_SmallKey";
    const GORON_FILE: &str = "Event/EventFlow/SageOfFire.bfevfl.zs";
    const ROW_KEYS: [&str; 5] = [crate::key_colors::actor::PROJECT, "ModelAabbMin", "ModelAabbMax", crate::pickup_pack::rows::HEAP, crate::bombchu_bag::actor::RENDER_HEAP];
    const PLAIN_PACK: (usize, u64) = (36948, 4952132800839751155);
    const HELD_TWINS: (usize, u64) = (8, 13913168719520291709);

    fn mod_or_game(r: &PathBuf, b: &Built, rel: &str) -> Vec<u8> {
        let mut rf: Romfs = Romfs::open(r).unwrap();
        match mod_raw(&mut rf, b, rel) {
            Some(v) => v,
            None => rf.read_zs(rel).unwrap(),
        }
    }

    fn shown_project(raw: &[u8], actor: &str) -> String {
        let es: Vec<crate::sarc::Entry> = crate::sarc::parse(raw).unwrap();
        let p: crate::pickup_pack::closure::Pool = crate::pickup_pack::build::pool_of(&[es]).unwrap();
        let file: String = crate::pickup_pack::closure::chain(&p, actor).unwrap().comps.get(crate::pickup_pack::actor::MODEL_REF).and_then(|x| crate::pickup_pack::closure::norm(x)).unwrap();
        p.byml(&file).unwrap().root.get(crate::key_colors::actor::PROJECT).and_then(|v| v.as_str()).unwrap_or("").to_string()
    }

    fn actor_row(r: &PathBuf, b: &Built, name: &str) -> Node {
        let y: Byml = Byml::parse(&mod_or_game(r, b, crate::pickup_pack::rows::ACTOR_INFO)).unwrap();
        crate::pickup_pack::rows::find(&y, name).unwrap_or_else(|| panic!("no actor row {name}")).clone()
    }

    fn check_ring_row(got: &Node, plain: &Node, name: &str) {
        let mut want: Node = plain.clone();
        want.set(crate::key_colors::actor::PROJECT, Node::Str(RING_PROJECT.to_string()));
        crate::key_colors::ring::row(&mut want).unwrap();
        for k in ROW_KEYS {
            assert_eq!(got.get(k), want.get(k), "{name} {k}");
        }
        assert_ne!(got.get("ModelAabbMax"), plain.get("ModelAabbMax"), "{name}");
    }

    fn mod_table(r: &PathBuf, b: &Built) -> Rst {
        let mut rf: Romfs = Romfs::open(r).unwrap();
        Rst::parse(&mod_raw(&mut rf, b, crate::rsizetable::TABLE_PATH).expect("the mod has no size table")).unwrap()
    }

    fn check_sized_pack(r: &PathBuf, b: &Built, name: &str) -> Vec<u8> {
        let rel: String = crate::pickup_pack::pack_of(name);
        assert!(mod_rel(b, &rel).is_file(), "the mod has no {rel}");
        let mut rf: Romfs = Romfs::open(r).unwrap();
        let raw: Vec<u8> = mod_raw(&mut rf, b, &rel).unwrap();
        let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&raw).unwrap();
        assert!(crate::sarc::write(&es).unwrap() == raw, "{rel} does not rewrite byte for byte");
        let rst: Rst = mod_table(r, b);
        assert!(rst.get(&rel).is_some_and(|n| n as usize >= raw.len()), "{rel}: {:?} for {} bytes", rst.get(&rel), raw.len());
        let file: String = crate::pickup_pack::closure::actor_file(name);
        let n: usize = crate::sarc::get(&es, &file).unwrap_or_else(|| panic!("{rel} has no {file}")).data.len();
        assert!(rst.get(&file).is_some_and(|x| x as usize >= n), "{file}: {:?} for {n} bytes", rst.get(&file));
        raw
    }

    fn check_ring_files(r: &PathBuf, b: &Built) {
        use crate::key_colors::look::{attached, model_file, SMALL_MATERIAL, SMALL_MODEL, SMALL_TEX};
        use crate::key_colors::ring;
        let (file, anim): (String, String) = (model_file(RING_PROJECT, SMALL_MODEL), attached(RING_PROJECT));
        let key_file: String = model_file(SMALL_MODEL, SMALL_MODEL);
        for f in [&file, &anim] {
            assert!(mod_rel(b, f).is_file(), "the mod has no {f}");
        }
        let mut rf: Romfs = Romfs::open(r).unwrap();
        let got: Vec<u8> = mod_raw(&mut rf, b, &file).unwrap();
        let key: Vec<u8> = rf.read_zs(&key_file).unwrap();
        let m: crate::fres::model::Model = crate::fres::model::read(&got).unwrap();
        assert_eq!((m.ns, m.nm), (ring::KEYS + 1, 1), "{file}");
        assert_eq!(crate::fres::model::mat_name(&got, &m, 0).unwrap(), SMALL_MATERIAL);
        assert!(got.windows(SMALL_TEX.len()).any(|w| w == SMALL_TEX.as_bytes()), "{file} does not name the game's key texture");
        assert!(got == ring::model(&key).unwrap().bytes, "{file} is not the plain keyring model");
        assert!(mod_raw(&mut rf, b, &anim).unwrap() == rf.read_zs(&attached(SMALL_MODEL)).unwrap(), "{anim} is not the key's own file");
        let rst: Rst = mod_table(r, b);
        let own: u64 = u64::from(rst.get(&file).unwrap_or_else(|| panic!("no size table entry for {file}")));
        let peer: u64 = u64::from(rst.get(&key_file).unwrap());
        assert!(own >= peer + (got.len() - key.len()) as u64 + ring::SPARE as u64 * (peer - key.len() as u64), "{file} {own} {peer}");
        assert!(rst.get(&anim).is_some(), "no size table entry for {anim}");
        assert_eq!(rst.get(&anim), rst.get(&attached(SMALL_MODEL)), "{anim}");
    }

    fn rings_in(s: &SeedFile) -> Vec<String> {
        let mut out: Vec<String> = s.placements.values().filter(|i| crate::key_rings::of_item(i).is_some()).cloned().collect();
        out.sort();
        out
    }

    #[test]
    fn a_build_with_the_ring_in_a_pot_shows_the_plain_keyring_on_its_pack_with_a_bigger_row_and_sizes() {
        let Some((r, x)) = ring_pot() else { return };
        let Some((_, plain)) = holders_build() else { return };
        let raw: Vec<u8> = check_sized_pack(&r, &x.b, PACK_NAME);
        assert_eq!(shown_project(&raw, PACK_NAME), RING_PROJECT);
        check_ring_row(&actor_row(&r, &x.b, PACK_NAME), &actor_row(&r, &plain.b, PACK_NAME), PACK_NAME);
        check_ring_files(&r, &x.b);
    }

    #[test]
    fn a_build_with_the_ring_at_a_room_chest_shows_the_plain_keyring_on_the_minigame_key_actor() {
        let Some((r, x)) = ring_room() else { return };
        let Some((_, plain)) = holders_build() else { return };
        let raw: Vec<u8> = check_sized_pack(&r, &x.b, KEY_ACTOR);
        assert_eq!(shown_project(&raw, KEY_ACTOR), RING_PROJECT);
        let file: String = crate::pickup_pack::closure::actor_file(KEY_ACTOR);
        let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&raw).unwrap();
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let game: Vec<crate::sarc::Entry> = crate::sarc::parse(&rf.read_zs(&crate::pickup_pack::pack_of(KEY_ACTOR)).unwrap()).unwrap();
        assert_eq!(es.len(), game.len() + 1);
        for e in game.iter().filter(|e| e.name != file) {
            assert!(crate::sarc::get(&es, &e.name).is_some_and(|n| n.data == e.data), "{} changed", e.name);
        }
        check_ring_row(&actor_row(&r, &x.b, KEY_ACTOR), &actor_row(&r, &plain.b, KEY_ACTOR), KEY_ACTOR);
        check_ring_files(&r, &x.b);
    }

    #[test]
    fn a_build_with_six_single_keys_has_no_keyring_file_and_keeps_its_pack_and_the_minigame_key_actor() {
        let Some((r, x)) = holders_build() else { return };
        assert_eq!(keys_at_seed(&x.seed).len(), 6);
        assert_eq!(rings_in(&x.seed), Vec::<String>::new());
        assert_eq!(mod_names(&r, &x.b, RING_PROJECT.as_bytes()), Vec::<String>::new());
        let raw: Vec<u8> = check_sized_pack(&r, &x.b, PACK_NAME);
        assert_eq!((raw.len(), sum(&raw)), PLAIN_PACK);
        assert_eq!(shown_project(&raw, PACK_NAME), crate::key_colors::look::SMALL_MODEL);
        let rel: String = crate::pickup_pack::pack_of(KEY_ACTOR);
        assert!(!mod_rel(&x.b, &rel).is_file(), "the mod has its own {rel}");
        assert_eq!(mod_names(&r, &x.b, HELD_PLAIN.as_bytes()), Vec::<String>::new());
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let stock: Byml = Byml::parse(&rf.read_zs(crate::pickup_pack::rows::ACTOR_INFO).unwrap()).unwrap();
        assert_eq!(Some(&actor_row(&r, &x.b, KEY_ACTOR)), crate::pickup_pack::rows::find(&stock, KEY_ACTOR));
    }

    #[test]
    fn a_build_with_a_fire_temple_ring_and_no_game_ring_has_no_keyring_market_file() {
        let Some(r) = real() else { return };
        let s: Settings = on_with(&[
            ("shuffle_pots", Value::s("all")),
            (crate::key_rings::SMALL, Value::s("keysanity")),
            (crate::key_rings::MODE, Value::s("selection")),
            (crate::key_rings::PICK, Value::set(&["fire_temple"])),
        ]);
        let x: Build = make(&r, &s, "tcg fire ring only", &[key_at(POT)], "fr");
        assert_eq!(rings_in(&x.seed), vec![FIRE_RING.to_string()]);
        assert_eq!(keys_at_seed(&x.seed).len(), 6);
        assert!(mod_rel(&x.b, &crate::key_colors::look::model_file("Item_KeyRing_Fire", crate::key_colors::look::SMALL_MODEL)).is_file(), "the mod has no Fire Temple keyring model");
        assert!(mod_rel(&x.b, &crate::pickup_pack::pack_of(PACK_NAME)).is_file(), "the mod has no key pack");
        assert_eq!(mod_names(&r, &x.b, RING_PROJECT.as_bytes()), Vec::<String>::new());
        assert_eq!(mod_names(&r, &x.b, HELD_PLAIN.as_bytes()), Vec::<String>::new());
    }

    #[test]
    fn a_keysanity_build_with_every_dungeon_ring_and_the_game_ring_keeps_its_held_twins() {
        let Some(r) = real() else { return };
        let s: Settings = on_with(&[
            ("shuffle_pots", Value::s("all")),
            (crate::key_rings::SMALL, Value::s("keysanity")),
            (crate::key_rings::MODE, Value::s("count")),
            (crate::key_rings::COUNT, Value::Int(8)),
        ]);
        let x: Build = make(&r, &s, "tcg ring count eight", &[], "c8");
        let rings: Vec<String> = rings_in(&x.seed);
        assert_eq!(rings.len(), 8, "{rings:?}");
        assert!(rings.iter().any(|n| n == FIRE_RING) && rings.iter().any(|n| n == RING_ITEM), "{rings:?}");
        let mut names: Vec<String> = std::fs::read_dir(mod_rel(&x.b, "Pack/Actor")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.starts_with(crate::key_colors::HELD) || n.starts_with(crate::key_colors::HELD_RING)).collect();
        names.sort();
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut all: Vec<u8> = Vec::new();
        for n in &names {
            all.extend(n.as_bytes());
            all.extend(mod_raw(&mut rf, &x.b, &format!("Pack/Actor/{n}")).unwrap());
        }
        assert_eq!((names.len(), sum(&all)), HELD_TWINS, "{names:?}");
        no_cancelled_events(&r, &x.b);
        let rel: String = crate::pickup_pack::pack_of(HELD_PLAIN);
        assert!(mod_rel(&x.b, &rel).is_file(), "the mod has no {rel}");
    }

    fn shared_seed() -> SeedFile {
        let s: Settings = on_with(&[
            ("shuffle_pots", Value::s("all")),
            ("shuffle_rewards", Value::s("supported")),
            (crate::key_rings::SMALL, Value::s("dungeon")),
            (crate::key_rings::MODE, Value::s("selection")),
            (crate::key_rings::PICK, Value::set(&["treasure_chest_game"])),
        ]);
        let mut seed: SeedFile = gen_with(&s, "tcg ring shared", &[format!("{POT}={RING_ITEM}")], false).unwrap().seed_file;
        let home: String = seed.placements.iter().find(|(_, i)| i.as_str() == FOREST_KEY).map(|(l, _)| l.clone()).expect("no Forest Temple key in the seed");
        let other: String = seed.placements.get(GIFT).cloned().unwrap_or_else(|| panic!("{GIFT} is not shuffled"));
        seed.placements.insert(GIFT.to_string(), FOREST_KEY.to_string());
        seed.placements.insert(home, other);
        seed
    }

    fn plain_key_build() -> Option<(PathBuf, &'static Built)> {
        let r: PathBuf = real()?;
        static B: OnceLock<Built> = OnceLock::new();
        let b: &'static Built = B.get_or_init(|| {
            let seed: SeedFile = shared_seed();
            assert_eq!(rings_in(&seed), vec![RING_ITEM.to_string()]);
            assert_eq!(seed.placements.get(GIFT).map(|s| s.as_str()), Some(FOREST_KEY));
            crate::slice::edit::build_for(&seed, &r, &short_dir("sh"), "tk5", crate::modpack::Host::Eden).unwrap()
        });
        Some((r, b))
    }

    #[test]
    fn a_build_with_the_ring_and_a_plain_dungeon_key_at_a_character_shows_the_keyring_on_the_minigame_key_actor() {
        let Some((r, b)) = plain_key_build() else { return };
        let Some((_, plain)) = holders_build() else { return };
        let rel: String = crate::pickup_pack::pack_of(KEY_ACTOR);
        assert_eq!(shown_project(&mod_or_game(&r, b, &rel), KEY_ACTOR), RING_PROJECT, "{rel}");
        check_sized_pack(&r, b, KEY_ACTOR);
        check_ring_row(&actor_row(&r, b, KEY_ACTOR), &actor_row(&r, &plain.b, KEY_ACTOR), KEY_ACTOR);
        let raw: Vec<u8> = check_sized_pack(&r, b, PACK_NAME);
        assert_eq!(shown_project(&raw, PACK_NAME), RING_PROJECT);
        check_ring_files(&r, b);
    }

    #[test]
    fn a_build_with_the_ring_and_a_plain_dungeon_key_at_the_goron_holds_that_key_up_as_the_plain_held_key_with_no_cancelled_event() {
        let Some((r, b)) = plain_key_build() else { return };
        let bf: Bf = rewritten(&r, b, GORON_FILE);
        let held: Vec<String> = bf.flows.iter().flat_map(|f| f.events.iter()).filter_map(|e| text(&e.kind, "ActorName")).filter(|a| a == KEY_ACTOR || a == HELD_PLAIN).collect();
        assert_eq!(held, vec![HELD_PLAIN.to_string()], "{GORON_FILE}");
        no_cancelled_events(&r, b);
    }

    #[test]
    fn a_build_with_the_ring_has_a_plain_held_key_pack_that_is_the_game_s_minigame_key_pack_with_only_the_actor_file_renamed() {
        let Some((r, b)) = plain_key_build() else { return };
        let raw: Vec<u8> = check_sized_pack(&r, b, HELD_PLAIN);
        assert_eq!(shown_project(&raw, HELD_PLAIN), SINGLE_KEY);
        let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&raw).unwrap();
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let game: Vec<crate::sarc::Entry> = crate::sarc::parse(&rf.read_zs(&crate::pickup_pack::pack_of(KEY_ACTOR)).unwrap()).unwrap();
        let (old, new): (String, String) = (crate::pickup_pack::closure::actor_file(KEY_ACTOR), crate::pickup_pack::closure::actor_file(HELD_PLAIN));
        assert!(crate::sarc::get(&game, &old).is_some(), "the game's pack has no {old}");
        assert_eq!(es.len(), game.len());
        assert!(crate::sarc::get(&es, &old).is_none(), "the plain pack still has {old}");
        for e in &game {
            let name: &str = if e.name == old { &new } else { &e.name };
            assert!(crate::sarc::get(&es, name).is_some_and(|n| n.data == e.data), "{name} is not the game's {}", e.name);
        }
    }

    #[test]
    fn a_build_with_the_ring_gives_the_plain_held_key_the_game_s_minigame_key_row_in_each_actor_table() {
        let Some((r, b)) = plain_key_build() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut wants: Vec<(&str, Node)> = Vec::new();
        for table in [crate::pickup_pack::rows::ACTOR_INFO, crate::pickup_pack::rows::GAME_ACTOR_INFO, crate::pickup_pack::rows::POUCH_INFO] {
            let stock: Byml = Byml::parse(&rf.read_zs(table).unwrap()).unwrap();
            let mut want: Node = crate::pickup_pack::rows::find(&stock, KEY_ACTOR).unwrap_or_else(|| panic!("the game's {table} has no row {KEY_ACTOR}")).clone();
            want.set(crate::pickup_pack::rows::ROW_ID, Node::Str(HELD_PLAIN.to_string()));
            wants.push((table, want));
        }
        for (table, want) in &wants {
            let y: Byml = Byml::parse(&mod_or_game(&r, b, table)).unwrap();
            assert_eq!(crate::pickup_pack::rows::find(&y, HELD_PLAIN), Some(want), "{table}");
        }
    }

    #[test]
    fn files_writes_the_plain_keyring_model_and_the_key_s_own_animation_file_and_no_texture() {
        use crate::key_colors::look::{attached, model_file, SMALL_MATERIAL, SMALL_MODEL};
        use crate::key_colors::ring;
        let Some(r) = real() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut outs: Vec<Out> = Vec::new();
        crate::key_colors::tcg_ring::files(&mut rf, &mut outs).unwrap();
        let (file, anim): (String, String) = (model_file(crate::key_colors::tcg_ring::PROJECT, SMALL_MODEL), attached(crate::key_colors::tcg_ring::PROJECT));
        let paths: BTreeSet<String> = outs.iter().map(|o| o.path.clone()).collect();
        assert_eq!(paths, [file.clone(), anim.clone()].into_iter().collect::<BTreeSet<String>>());
        assert_eq!(outs.len(), 2);
        let key: Vec<u8> = rf.read_zs(&model_file(SMALL_MODEL, SMALL_MODEL)).unwrap();
        let o: &Out = outs.iter().find(|o| o.path == file).unwrap();
        let got: Vec<u8> = rf.zs.decompress(&o.z).unwrap();
        assert_eq!(got.len(), o.new);
        let m: crate::fres::model::Model = crate::fres::model::read(&got).unwrap();
        assert_eq!((m.ns, m.nm), (ring::KEYS + 1, 1));
        assert_eq!(crate::fres::model::mat_name(&got, &m, 0).unwrap(), SMALL_MATERIAL);
        assert!(got == ring::model(&key).unwrap().bytes, "{file} is not the plain keyring model");
        let a: &Out = outs.iter().find(|o| o.path == anim).unwrap();
        assert!(rf.zs.decompress(&a.z).unwrap() == rf.read_zs(&attached(SMALL_MODEL)).unwrap(), "{anim} is not the key's own file");
        for o in &outs {
            assert!(!rf.has(&o.path).unwrap(), "the game already has {}", o.path);
        }
    }

    #[test]
    fn wear_actor_gives_the_minigame_key_the_keyring_model_and_row_and_changes_nothing_else() {
        let Some(r) = real() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let work: PathBuf = short_dir("wa");
        std::fs::create_dir_all(&work).unwrap();
        let mut outs: Vec<Out> = Vec::new();
        crate::key_colors::tcg_ring::wear_actor(&mut rf, &work, &mut outs).unwrap();
        let _ = std::fs::remove_dir_all(&work);
        let rel: String = crate::pickup_pack::pack_of(KEY_ACTOR);
        let o: &Out = outs.iter().find(|o| o.path == rel).unwrap_or_else(|| panic!("no new {rel}"));
        let raw: Vec<u8> = rf.zs.decompress(&o.z).unwrap();
        assert_eq!(shown_project(&raw, KEY_ACTOR), crate::key_colors::tcg_ring::PROJECT);
        let file: String = crate::pickup_pack::closure::actor_file(KEY_ACTOR);
        let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&raw).unwrap();
        assert!(crate::sarc::write(&es).unwrap() == raw, "{rel} does not rewrite byte for byte");
        let game: Vec<crate::sarc::Entry> = crate::sarc::parse(&rf.read_zs(&rel).unwrap()).unwrap();
        assert_eq!(es.len(), game.len() + 1);
        for e in game.iter().filter(|e| e.name != file) {
            assert!(crate::sarc::get(&es, &e.name).is_some_and(|n| n.data == e.data), "{} changed", e.name);
        }
        let table: &str = crate::pickup_pack::rows::ACTOR_INFO;
        let t: &Out = outs.iter().find(|o| o.path == table).unwrap_or_else(|| panic!("no new {table}"));
        let y: Byml = Byml::parse(&rf.zs.decompress(&t.z).unwrap()).unwrap();
        let stock: Byml = rf.read_byml(table).unwrap();
        let (new, old): (&[Node], &[Node]) = (y.root.as_arr().unwrap(), stock.root.as_arr().unwrap());
        assert_eq!(new.len(), old.len());
        let mut seen: usize = 0;
        for (a, b) in new.iter().zip(old.iter()) {
            if crate::pickup_pack::rows::id(b) == Some(KEY_ACTOR) {
                check_ring_row(a, b, KEY_ACTOR);
                seen += 1;
            } else {
                assert_eq!(a, b);
            }
        }
        assert_eq!(seen, 1);
    }

    const HEARTS: [&str; 4] = ["KF Sarias House Recovery Heart 1", "KF Sarias House Recovery Heart 2", "KF Sarias House Recovery Heart 3", "KF Sarias House Recovery Heart 4"];
    const FIRE_SMALL: &str = "Small Key (Fire Temple)";
    const FIRE_BOSS: &str = "Boss Key (Fire Temple)";
    const HOOKSHOT: &str = "Progressive Hookshot";

    fn fire_pack(kind: crate::dungeon_packs::Kind) -> String {
        crate::dungeon_packs::Pack { kind, dungeon: "FireTemple" }.name()
    }

    fn sarias_keys() -> Option<(PathBuf, &'static Build)> {
        let r: PathBuf = real()?;
        static B: OnceLock<Build> = OnceLock::new();
        let b: &'static Build = B.get_or_init(|| {
            let s: Settings = on_with(&[("shuffle_freestanding_items", Value::s("all")), ("shuffle_smallkeys", Value::s("keysanity")), ("shuffle_bosskeys", Value::s("keysanity"))]);
            let plando: Vec<String> = vec![format!("{}={KEY_ITEM}", HEARTS[0]), format!("{}={FIRE_SMALL}", HEARTS[1]), format!("{}={FIRE_BOSS}", HEARTS[2]), format!("{}={HOOKSHOT}", HEARTS[3])];
            make(&r, &s, "tcg lift keys", &plando, "lk")
        });
        Some((r, b))
    }

    fn spot(y: &Byml, hash: u64) -> (String, [f32; 3]) {
        let a: &Node = y.root.get("Actors").and_then(|a| a.as_arr()).unwrap().iter().find(|a| hash_of(a) == Some(hash)).unwrap_or_else(|| panic!("no actor {hash}"));
        let t: &[Node] = a.get("Translate").and_then(|t| t.as_arr()).unwrap();
        let at = |i: usize| match t[i] {
            Node::F32(v) => v,
            _ => panic!("actor {hash} has no float position"),
        };
        (a.get("Gyaml").and_then(|v| v.as_str()).unwrap().to_string(), [at(0), at(1), at(2)])
    }

    #[test]
    fn a_build_with_the_three_kinds_of_key_at_sarias_house_hearts_raises_each_by_the_boss_key_lift() {
        let Some((r, x)) = sarias_keys() else { return };
        for (l, i) in [(HEARTS[0], KEY_ITEM), (HEARTS[1], FIRE_SMALL), (HEARTS[2], FIRE_BOSS), (HEARTS[3], HOOKSHOT)] {
            assert_eq!(x.seed.placements.get(l).map(|s| s.as_str()), Some(i));
        }
        let d: Data = Data::load().unwrap();
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let packs: [String; 3] = ["Obj_TCGKey_Market".to_string(), fire_pack(crate::dungeon_packs::Kind::Small), fire_pack(crate::dungeon_packs::Kind::Boss)];
        let mut files: BTreeSet<String> = BTreeSet::new();
        let mut refs: Vec<(String, u64)> = Vec::new();
        for h in HEARTS {
            for e in &d.cat.by_name(h).unwrap().refs {
                for f in &e.files {
                    files.insert(f.clone());
                    refs.push((f.clone(), e.hash));
                }
            }
        }
        assert_eq!(files.len(), 2, "{files:?}");
        let joined: std::collections::BTreeMap<(String, u64), u64> = crate::slice::copies::shared(&d, &x.seed.placements);
        for f in &files {
            let raw: Vec<u8> = mod_raw(&mut rf, &x.b, f).unwrap_or_else(|| panic!("the mod has no {f}"));
            let new: Byml = Byml::parse(&raw).unwrap();
            assert!(new.write().unwrap() == raw, "{f} does not rewrite byte for byte");
            let old: Byml = Byml::parse(&rf.read_zs(f).unwrap()).unwrap();
            let mut raised: Vec<(String, f32)> = Vec::new();
            for (_, h) in refs.iter().filter(|(g, _)| g == f) {
                let now: u64 = joined.get(&(f.clone(), *h)).copied().unwrap_or(*h);
                let (name, at): (String, [f32; 3]) = spot(&new, now);
                let (_, was): (String, [f32; 3]) = spot(&old, *h);
                assert_eq!((at[0], at[2]), (was[0], was[2]), "{f}: actor {h} moved sideways");
                raised.push((name, at[1] - was[1]));
            }
            assert_eq!(raised.len(), 4, "{f}: {raised:?}");
            for p in &packs {
                let got: Vec<f32> = raised.iter().filter(|(n, _)| n == p).map(|(_, dy)| *dy).collect();
                assert_eq!(got.len(), 1, "{f}: {p} among {raised:?}");
                assert!((got[0] - 0.210).abs() <= 0.001, "{f}: {p} is raised by {} and not 0.210, all four: {raised:?}", got[0]);
            }
        }
    }
}
