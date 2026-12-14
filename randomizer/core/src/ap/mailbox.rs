use std::collections::BTreeSet as BS;

use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Case, Cont, Entry, Event, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::dungeon_credit::{action_slot, set_bool};
use crate::error::{Error, Res};
use crate::flow_extra::analyzed::{Need, KIDS, SUBS};
use crate::slice::data::Data;

use super::markers::{HOLDER, SET};

pub const GIVE_FILE: &str = crate::difficulty::dupes::GIVE_FILE;
pub const GIVE_FLOW: &str = crate::difficulty::dupes::GIVE_FLOW;
pub const GIVE_ENTRY: &str = "GetInEvent_NotTurn_NotNpc";
pub const WINDOW_FLOW: &str = "GetPouchContent";
pub const WINDOW_ENTRY: &str = "DisplayGetByActorName";
pub const FLOWCHART: &str = "Work/Event/EventFlow/Dm_SY_GetInEvent.evfc";
pub const SETTING_TEMPLATE: &str = "CrumblingGanonCastle_Arrive";
pub const ANALYZED_TEMPLATE: &str = "NaviLockOnHint";
/// The longest actor name a record hands out. The game's own Dm_SY_GetInEvent passes
/// Item_FairyBless_DefenseDouble (29 characters) as ActorName at the Great Fairy of Courage, and
/// seeds give Item_DekuStickBundle_Small and Item_Melody_ShadowNocturne (26) through
/// GetInEvent_NotTurn_NotNpc, so names of that length are known to work. Actors the mod adds
/// keep the shorter limit of [`crate::ap::item::MAX_ACTOR`].
pub const MAX_ACTOR: usize = 29;
pub const PENDING: &str = "OOTRR.AP.Pending";
/// On from the start of an item get until its item is added. See [`add_one`].
pub const BUSY: &str = "OOTRR.AP.Busy";
/// The pouch add of every item get, in [`WINDOW_FLOW`]. An autosave can follow it.
pub const POUCH_ADD: (usize, &str) = (0, "Event0");
/// The rupee actors and what they are worth.
pub const RUPEES: [(&str, i32); 5] = [("TBox_Rupee_Green", 1), ("TBox_Rupee_Blue", 5), ("TBox_Rupee_Red", 20), ("TBox_Rupee_Purple", 50), ("TBox_Rupee_Gold", 200)];
pub const DISPATCH: &str = "OOTRR_AP_Dispatch";
const ASK_BOOL: &str = "EventQueryIsGameDataBool";
const YES: u32 = 0;
const NO: u32 = 1;
pub const LOCAL_KINDS: [&str; 10] = ["SmallKey", "BossKey", "GanonBossKey", "Map", "Compass", "HideoutSmallKey", "SmallKeyRing", "HideoutSmallKeyRing", "TCGSmallKey", "TCGSmallKeyRing"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Style {
    Get(String),
    Tiers(String, String),
    Window(String),
    /// Rupees, added with no item get, so a long queue stays short.
    Rupees(i32),
    Dungeon(String, crate::gift_keys::Item, &'static str),
}

/// A dungeon item the mailbox can hand over: shown with the get window, then credited to its
/// dungeon the way a credited chest does (crate::gift_keys::credit).
pub fn dungeon_item(d: &Data, item: &str) -> Option<(String, crate::gift_keys::Item, &'static str)> {
    let i = d.item(item)?;
    let k: crate::gift_keys::Item = crate::gift_keys::Item::of(&i.kind)?;
    let dg: &'static str = i.dungeon.as_deref().and_then(crate::dungeon_grant::struct_of)?;
    let actor: String = i.actor.clone()?;
    actor_ok(&actor).ok()?;
    Some((actor, k, dg))
}

/// A boss soul from another world: shown with the get window of its chest content
/// (crate::boss_souls::tbox, what a chest holding the soul shows), then its saved flag is set
/// (crate::gift_keys::credit). The build makes that content for every soul the mailbox can hand
/// over (crate::slice::data::extra_dungeon_items).
pub fn soul(item: &str) -> Option<(String, crate::gift_keys::Item, &'static str)> {
    let b: &crate::boss_souls::Boss = crate::boss_souls::of_item(item)?;
    let actor: String = crate::boss_souls::tbox::name(b.tag);
    actor_ok(&actor).ok()?;
    Some((actor, crate::gift_keys::Item::Soul(b.tag), b.tag))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub key: String,
    pub item: String,
    pub style: Style,
}

fn key_ok(key: &str) -> Res<()> {
    if key.len() != 12 || !key.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()) {
        return Err(Error::Msg(format!("mailbox: record key {key:?} is not 12 lowercase hex digits")));
    }
    Ok(())
}

fn actor_ok(actor: &str) -> Res<()> {
    if actor.is_empty() || actor.len() > MAX_ACTOR || !actor.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
        return Err(Error::Msg(format!("mailbox: {actor:?} is not a usable actor name (letters, digits and _, at most {MAX_ACTOR} characters: the longest the game's own item get passes)")));
    }
    Ok(())
}

impl Record {
    pub fn new(key: &str, actor: &str) -> Res<Record> {
        key_ok(key)?;
        actor_ok(actor)?;
        Ok(Record { key: key.to_string(), item: actor.to_string(), style: Style::Get(actor.to_string()) })
    }

    pub fn of(d: &Data, key: &str, item: &str) -> Res<Record> {
        key_ok(key)?;
        let i = d.item(item).ok_or_else(|| Error::Msg(format!("mailbox: {item} is not an OOTRR item")))?;
        if let Some((actor, k, tag)) = soul(item) {
            return Ok(Record { key: key.to_string(), item: item.to_string(), style: Style::Dungeon(actor, k, tag) });
        }
        if LOCAL_KINDS.contains(&i.kind.as_str()) {
            let (actor, k, dg) = dungeon_item(d, item).ok_or_else(|| Error::Msg(format!("mailbox: {item} is a dungeon item this build cannot hand over from another world")))?;
            return Ok(Record { key: key.to_string(), item: item.to_string(), style: Style::Dungeon(actor, k, dg) });
        }
        let style: Style = match d.family(item) {
            Some(fam) => {
                let first: &str = crate::progressive::tiers(fam)?.first().copied().ok_or_else(|| Error::Msg(format!("mailbox: {fam} has no tiers")))?;
                actor_ok(first)?;
                Style::Tiers(fam.to_string(), first.to_string())
            }
            None => {
                let actor: String = i.actor.clone().ok_or_else(|| Error::Msg(format!("mailbox: {item} has no actor the game can hand out")))?;
                actor_ok(&actor)?;
                if let Some((_, n)) = RUPEES.iter().find(|r| r.0 == actor) {
                    Style::Rupees(*n)
                } else if crate::ocarina_hold::no_anim(&actor) {
                    Style::Window(actor)
                } else {
                    Style::Get(actor)
                }
            }
        };
        Ok(Record { key: key.to_string(), item: item.to_string(), style })
    }

    pub fn windowed(&self) -> bool {
        match &self.style {
            Style::Window(_) | Style::Dungeon(..) => true,
            Style::Tiers(fam, _) => crate::progressive::tiers(fam).is_ok_and(|t| t.iter().any(|a| crate::ocarina_hold::no_anim(a))),
            Style::Get(_) | Style::Rupees(_) => false,
        }
    }

    /// Handed over with no item get. The dispatch gives every one it is asked for at once.
    pub fn quiet(&self) -> bool {
        matches!(self.style, Style::Rupees(_))
    }

    pub fn open(&self) -> String {
        format!("OOTRR.AP.Open.{}", self.key)
    }

    pub fn recv(&self) -> String {
        format!("OOTRR.AP.Recv.{}", self.key)
    }

    pub fn got(&self) -> String {
        format!("OOTRR.AP.Got.{}", self.key)
    }

    pub fn event(&self) -> String {
        format!("OOTRR_AP_{}", self.key)
    }
}

pub fn flags(recs: &[Record]) -> Vec<String> {
    let mut v: Vec<String> = Vec::with_capacity(recs.len() * 3 + 2);
    for r in recs {
        v.extend([r.recv(), r.got()]);
        if !r.quiet() {
            v.push(r.open());
        }
    }
    if !recs.is_empty() {
        v.extend([PENDING.to_string(), BUSY.to_string()]);
    }
    v
}

fn idx(n: usize) -> Res<u16> {
    u16::try_from(n).ok().filter(|&i| i != NONE).ok_or(Error::Format("mailbox: the give flow is full"))
}

fn push(f: &mut Flow, name: String, kind: Kind) -> Res<u16> {
    let i: u16 = idx(f.events.len())?;
    f.events.push(Event { name, kind });
    Ok(i)
}

fn ask(f: &mut Flow, flag: &str, yes: u16, no: u16) -> Res<Kind> {
    let (a, q): (u16, u16) = crate::start_state::query_slot(f, HOLDER, ASK_BOOL)?;
    Ok(Kind::Switch {
        actor: a,
        query: q,
        cases: vec![Case { val: YES, ev: yes }, Case { val: NO, ev: no }],
        params: Some(Cont { items: vec![("GameDataName".to_string(), Val::Str(flag.to_string())), ("Index".to_string(), Val::Int(-1))] }),
    })
}

fn clear_bool(name: String) -> Cont {
    Cont { items: vec![("Index".to_string(), Val::Int(-1)), ("Value".to_string(), Val::Bool(0)), ("GameDataName".to_string(), Val::Str(name))] }
}

fn give_params(actor: &str) -> Cont {
    Cont { items: vec![("ActorName".to_string(), Val::Str(actor.to_string())), ("IsNpcEventStarter".to_string(), Val::Bool(0))] }
}

fn set_to(f: &mut Flow, name: String, flag: String, on: bool, next: u16) -> Res<u16> {
    let (a, set): (u16, u16) = action_slot(f, HOLDER, SET)?;
    let params: Cont = if on { set_bool(flag) } else { clear_bool(flag) };
    push(f, name, Kind::Action { next, actor: a, act: set, params: Some(params) })
}

fn show(f: &mut Flow, name: String, actor: &str, next: u16) -> Res<u16> {
    let p: Cont = Cont { items: vec![("ActorName".to_string(), Val::Str(actor.to_string()))] };
    push(f, name, Kind::Sub { next, params: Some(p), flow: WINDOW_FLOW.to_string(), entry: WINDOW_ENTRY.to_string() })
}

/// The entry that hands over one record.
///
/// A save must hold an item and its Got flag, or neither. For key items the item get asks for an
/// autosave right after its pouch add, long before the get ends. A Got set at the end could be
/// missing from that save, and the item came again from it. So:
///
/// - The entry sets Open (which item it is), Busy and Got before the item get.
/// - The pouch add clears Busy in the same step ([`clear_busy`]).
/// - The end sets Got again and clears Busy and Open.
///
/// A save made before the add holds Got with Busy still on. The client then knows that the get
/// was cut off and which item it was, and offers it again. The window gives add the item and set
/// Got side by side, so they set Got only there.
fn add_one(f: &mut Flow, r: &Record, bag: crate::bombchu_bag::Bag) -> Res<()> {
    let name: String = r.event();
    if f.entries.iter().any(|e| e.name == name) {
        return Err(Error::Msg(format!("mailbox: {GIVE_FLOW} already has an entry {name}")));
    }
    let give_name: String = format!("{name}_Give");
    let closed: u16 = set_to(f, format!("{name}_Closed"), r.open(), false, NONE)?;
    let free: u16 = set_to(f, format!("{name}_Free"), BUSY.to_string(), false, closed)?;
    let got: u16 = set_to(f, format!("{name}_Got"), r.got(), true, free)?;
    let early: bool = !r.windowed();
    let (give, subs): (u16, Vec<u16>) = match &r.style {
        Style::Get(actor) => {
            let give: u16 = push(f, give_name.clone(), Kind::Sub { next: got, params: Some(give_params(actor)), flow: String::new(), entry: GIVE_ENTRY.to_string() })?;
            (give, vec![give])
        }
        Style::Tiers(_, first) if early => {
            let give: u16 = push(f, give_name.clone(), Kind::Sub { next: got, params: Some(give_params(first)), flow: String::new(), entry: GIVE_ENTRY.to_string() })?;
            (give, vec![give])
        }
        Style::Tiers(fam, _) => {
            let mut gives: Vec<u16> = Vec::new();
            let mut subs: Vec<u16> = Vec::new();
            for (i, t) in crate::progressive::tiers(fam)?.iter().enumerate() {
                let window: u16 = show(f, format!("{name}_Show{i}"), t, got)?;
                gives.push(crate::ocarina_hold::after(f, t, window)?);
                subs.push(window);
            }
            let k: Kind = crate::progressive::chain_to(f, fam, &gives)?;
            (push(f, format!("{name}_Tier"), k)?, subs)
        }
        Style::Dungeon(actor, k, dg) => {
            let first: u16 = crate::gift_keys::credit(f, *k, dg, got)?;
            let window: u16 = show(f, format!("{name}_Show"), actor, first)?;
            (window, vec![window])
        }
        Style::Window(actor) => {
            let window: u16 = show(f, format!("{name}_Show"), actor, got)?;
            (crate::ocarina_hold::after(f, actor, window)?, vec![window])
        }
        Style::Rupees(_) => return Err(Error::Msg(format!("mailbox: {} has no item get", r.item))),
    };
    let first: u16 = if early { set_to(f, format!("{name}_Early"), r.got(), true, give)? } else { give };
    let busy: u16 = set_to(f, format!("{name}_Busy"), BUSY.to_string(), true, first)?;
    let main: u16 = set_to(f, format!("{name}_Open"), r.open(), true, busy)?;
    f.entries.push(Entry { name, subs, vars: Vec::new(), main, pad: 0 });
    match &r.style {
        Style::Tiers(fam, _) if early => crate::progressive::wrap_grant(f, usize::from(give), &give_name, "ActorName", fam)?,
        // Ammo without its bag would set up a bag the player never found (crate::progressive).
        Style::Get(_) => {
            crate::progressive::ammo_guard(f, usize::from(give), &give_name, "ActorName", bag)?;
        }
        _ => {}
    }
    Ok(())
}

/// Every pouch add clears Busy: the item get that set it has its item now.
pub fn clear_busy(f: &mut Flow) -> Res<()> {
    let (i, name): (usize, &str) = POUCH_ADD;
    let adds = |e: &Event| -> Option<u16> {
        let Kind::Action { next, actor, act, .. } = &e.kind else { return None };
        let a = f.actors.get(usize::from(*actor))?;
        (e.name == name && a.actions.get(usize::from(*act))? == "EventTriggerAddOrRemovePouchContent").then_some(*next)
    };
    let then: u16 = f.events.get(i).and_then(adds).ok_or_else(|| Error::Msg(format!("mailbox: event {i} of {} is not the pouch add {name}, the game files differ", f.name)))?;
    let off: u16 = set_to(f, "OOTRR_AP_Added".to_string(), BUSY.to_string(), false, then)?;
    if let Kind::Action { next, .. } = &mut f.events[i].kind {
        *next = off;
    }
    Ok(())
}

pub fn patch_window(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == WINDOW_FLOW).ok_or(Error::Format("mailbox: GetPouchContent has no flow of that name"))?;
    clear_busy(f)
}

/// Asked for: clears Recv, then runs `give`, or `held` when the save has the item. Else `next`.
fn add_asked(f: &mut Flow, r: &Record, give: u16, held: u16, next: u16) -> Res<u16> {
    let name: String = r.event();
    let k: Kind = ask(f, &r.got(), held, give)?;
    let has: u16 = push(f, format!("{name}_Held"), k)?;
    let clear: u16 = set_to(f, format!("{name}_Clear"), r.recv(), false, has)?;
    let k: Kind = ask(f, &r.recv(), clear, next)?;
    push(f, format!("{name}_Asked"), k)
}

/// The entry the watcher starts. It gives every quiet record it is asked for, then the first of
/// the others.
fn add_dispatch(f: &mut Flow, recs: &[Record]) -> Res<()> {
    if f.entries.iter().any(|e| e.name == DISPATCH) {
        return Err(Error::Msg(format!("mailbox: {GIVE_FLOW} already has an entry {DISPATCH}")));
    }
    let mut first: u16 = NONE;
    let mut calls: Vec<u16> = Vec::with_capacity(recs.len());
    for r in recs.iter().rev().filter(|r| !r.quiet()) {
        let name: String = r.event();
        let call: u16 = push(f, format!("{name}_Call"), Kind::Sub { next: NONE, params: None, flow: String::new(), entry: name })?;
        calls.push(call);
        first = add_asked(f, r, call, NONE, first)?;
    }
    for r in recs.iter().rev() {
        let Style::Rupees(n) = r.style else { continue };
        let name: String = r.event();
        let got: u16 = set_to(f, format!("{name}_Got"), r.got(), true, first)?;
        let (a, x): (u16, u16) = action_slot(f, "PouchSystemActor", "EventTriggerIncreaseRupee")?;
        let c: Cont = Cont { items: vec![("Value".to_string(), Val::Int(n))] };
        let add: u16 = push(f, format!("{name}_Add"), Kind::Action { next: got, actor: a, act: x, params: Some(c) })?;
        first = add_asked(f, r, add, first, first)?;
    }
    calls.reverse();
    f.entries.push(Entry { name: DISPATCH.to_string(), subs: calls, vars: Vec::new(), main: first, pad: 0 });
    Ok(())
}

pub fn add_entries(b: &mut Bf, recs: &[Record], bag: crate::bombchu_bag::Bag) -> Res<usize> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == GIVE_FLOW).ok_or(Error::Format("mailbox: Dm_SY_GetInEvent has no flow of that name"))?;
    if !f.entries.iter().any(|e| e.name == GIVE_ENTRY) {
        return Err(Error::Msg(format!("mailbox: {GIVE_FLOW} has no {GIVE_ENTRY} entry")));
    }
    for r in recs.iter().filter(|r| !r.quiet()) {
        add_one(f, r, bag)?;
    }
    if !recs.is_empty() {
        add_dispatch(f, recs)?;
    }
    Ok(recs.len())
}

fn text<'a>(n: &'a Node, k: &str) -> &'a str {
    n.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

fn template(y: &Byml, id: &str) -> Res<Node> {
    y.root
        .as_arr()
        .ok_or(Error::Format("mailbox: the table root is not a list"))?
        .iter()
        .find(|r| text(r, "__RowId") == id)
        .cloned()
        .ok_or_else(|| Error::Msg(format!("mailbox: the table has no {id} row")))
}

fn insert(y: &mut Byml, r: Node) -> Res<()> {
    let id: String = text(&r, "__RowId").to_string();
    let list: &mut Vec<Node> = y.root.as_arr_mut().ok_or(Error::Format("mailbox: the table root is not a list"))?;
    if list.iter().any(|x| text(x, "__RowId") == id) {
        return Err(Error::Msg(format!("mailbox: the table already has a row {id}")));
    }
    let at: usize = list.partition_point(|x| text(x, "__RowId") < id.as_str());
    list.insert(at, r);
    Ok(())
}

pub fn add_settings(y: &mut Byml, recs: &[Record]) -> Res<usize> {
    if recs.is_empty() {
        return Ok(0);
    }
    let mut n: Node = template(y, SETTING_TEMPLATE)?;
    n.set("__RowId", Node::Str(DISPATCH.to_string()));
    n.set("EntryPointName", Node::Str(DISPATCH.to_string()));
    n.set("FlowchartFileName", Node::Str(FLOWCHART.to_string()));
    insert(y, n)?;
    Ok(1)
}

fn names(s: &BS<String>) -> Node {
    let mut v: Vec<String> = s.iter().cloned().collect();
    v.sort_by_key(|x| x.to_lowercase());
    Node::Arr(v.into_iter().map(Node::Str).collect())
}

pub fn add_analyzed(y: &mut Byml, recs: &[Record], need: &Need) -> Res<usize> {
    if recs.is_empty() {
        return Ok(0);
    }
    let mut n: Node = template(y, ANALYZED_TEMPLATE)?;
    let mut flows: BS<String> = need.flows.clone();
    flows.remove("");
    flows.remove(GIVE_FLOW);
    if recs.iter().any(|r| r.windowed()) {
        flows.insert(WINDOW_FLOW.to_string());
    }
    n.set("__RowId", Node::Str(DISPATCH.to_string()));
    n.set(SUBS, names(&flows));
    if !need.kids.is_empty() {
        n.set(KIDS, names(&need.kids));
    }
    insert(y, n)?;
    Ok(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_name_their_flags_and_event_and_refuse_bad_input() {
        let r: Record = Record::new("0123456789ab", "Item_Arrow_Fire").unwrap();
        assert_eq!((r.recv(), r.got(), r.event()), ("OOTRR.AP.Recv.0123456789ab".to_string(), "OOTRR.AP.Got.0123456789ab".to_string(), "OOTRR_AP_0123456789ab".to_string()));
        assert_eq!(flags(std::slice::from_ref(&r)), ["OOTRR.AP.Recv.0123456789ab", "OOTRR.AP.Got.0123456789ab", "OOTRR.AP.Open.0123456789ab", PENDING, BUSY]);
        assert!(Record::new("0123456789AB", "Item_X").is_err());
        assert!(Record::new("0123", "Item_X").is_err());
        assert!(Record::new("0123456789ab", "Item_KeyRing_GerudoTrainingGround").is_err());
        assert!(Record::new("0123456789ab", "Item X").is_err());
    }

    #[test]
    fn items_pick_the_give_their_kind_needs() {
        let d: Data = Data::load().unwrap();
        let k: &str = "00000000a11e";
        assert!(matches!(Record::of(&d, k, "Progressive Hookshot").unwrap().style, Style::Tiers(_, _)));
        assert!(matches!(Record::of(&d, k, "Zeldas Lullaby").unwrap().style, Style::Window(_)));
        assert!(matches!(Record::of(&d, k, "Boomerang").unwrap().style, Style::Get(_)));
        assert!(Record::of(&d, k, "No Such Item").is_err());
    }

    #[test]
    fn dungeon_items_from_another_world_are_credited_to_their_dungeon() {
        use crate::dungeon_grant::Kind as G;
        use crate::gift_keys::Item as I;
        let d: Data = Data::load().unwrap();
        let k: &str = "00000000a11e";
        let style = |n: &str| Record::of(&d, k, n).unwrap().style;
        assert_eq!(style("Small Key (Forest Temple)"), Style::Dungeon("Item_Dungeon_SmallKey".to_string(), I::Small, "ForestTemple"));
        assert_eq!(style("Small Key (Ganons Castle)"), Style::Dungeon("Item_Dungeon_SmallKey".to_string(), I::Small, "InsideGanonCastle"));
        assert_eq!(style("Boss Key (Forest Temple)"), Style::Dungeon("Item_Dungeon_BossKey".to_string(), I::Other(G::Boss), "ForestTemple"));
        assert_eq!(style("Boss Key (Ganons Castle)"), Style::Dungeon("Item_Dungeon_BossKey".to_string(), I::Other(G::Boss), "InsideGanonCastle"));
        assert_eq!(style("Map (Deku Tree)"), Style::Dungeon("Item_Dungeon_Map".to_string(), I::Other(G::Map), "InsideTheDekuTree"));
        assert_eq!(style("Compass (Forest Temple)"), Style::Dungeon("Item_Dungeon_Compass".to_string(), I::Other(G::Compass), "ForestTemple"));
        assert!(Record::of(&d, k, "Small Key (Thieves Hideout)").is_err());
        assert!(Record::of(&d, k, "Small Key Ring (Forest Temple)").is_err());
    }

    /// Boss souls stayed in their own world because no record could hand one over, so a soul was
    /// never found in another world.
    #[test]
    fn a_boss_soul_from_another_world_shows_its_chest_content_and_sets_its_flag() {
        use crate::gift_keys::Item as I;
        let d: Data = Data::load().unwrap();
        let k: &str = "00000000a11e";
        for b in crate::boss_souls::Mode::All.bosses() {
            let r: Record = Record::of(&d, k, b.item).unwrap();
            assert_eq!(r.style, Style::Dungeon(crate::boss_souls::tbox::name(b.tag), I::Soul(b.tag), b.tag), "{}", b.item);
            assert!(r.windowed() && !r.quiet(), "{}", b.item);
            let f: Flow = give_flow(std::slice::from_ref(&r));
            let sets: Vec<String> = f.events.iter().filter_map(|e| match &e.kind {
                Kind::Action { params: Some(c), .. } => match c.get("GameDataName") {
                    Some(Val::Str(n)) => Some(n.clone()),
                    _ => None,
                },
                _ => None,
            }).collect();
            assert!(sets.iter().any(|n| n == b.flag), "{}: {sets:?}", b.item);
        }
    }

    /// Double Defense from another world stopped the whole build: its actor name is 29 characters.
    #[test]
    fn every_item_another_world_can_send_gets_a_record() {
        let d: Data = Data::load().unwrap();
        let k: &str = "00000000a11e";
        assert_eq!(Record::of(&d, k, "Double Defense").unwrap().style, Style::Get("Item_FairyBless_DefenseDouble".to_string()));
        assert_eq!(Record::of(&d, k, "Nocturne of Shadow").unwrap().style, Style::Window("Item_Melody_ShadowNocturne".to_string()));
        assert_eq!(Record::of(&d, k, "Deku Sticks (3)").unwrap().style, Style::Get("Item_DekuStickBundle_Small".to_string()));
        let mut refused: Vec<String> = Vec::new();
        for i in &d.items {
            if LOCAL_KINDS.contains(&i.kind.as_str()) || i.actor.is_none() {
                continue;
            }
            if let Err(e) = Record::of(&d, k, &i.name) {
                refused.push(format!("{}: {e}", i.name));
            }
        }
        assert_eq!(refused, Vec::<String>::new());
    }

    #[test]
    fn a_progressive_ocarina_is_shown_in_the_window_and_never_held_up() {
        use crate::bfevfl::Actor;
        let d: Data = Data::load().unwrap();
        let name: String = d.items.iter().find(|i| d.family(&i.name) == Some("Ocarina")).map(|i| i.name.clone()).unwrap();
        let r: Record = Record::of(&d, "00000000a11e", &name).unwrap();
        assert!(r.windowed());
        assert!(!Record::of(&d, "00000000a11e", "Progressive Hookshot").unwrap().windowed());
        let actor = |n: &str| Actor { name: n.to_string(), sub: String::new(), arg: String::new(), actions: Vec::new(), queries: Vec::new(), params: None, ep: 0, cut: 0 };
        let mut f: Flow = Flow { name: GIVE_FLOW.to_string(), actors: vec![actor("EventSystemActor"), actor(HOLDER)], events: Vec::new(), entries: Vec::new() };
        add_one(&mut f, &r, crate::bombchu_bag::Bag::One).unwrap();
        assert!(!f.events.iter().any(|e| matches!(&e.kind, Kind::Sub { entry, .. } if entry == GIVE_ENTRY)));
        let e: &Entry = f.entries.iter().find(|e| e.name == r.event()).unwrap();
        assert!(f.events.iter().any(|x| x.name.ends_with("_Tier") && matches!(x.kind, Kind::Switch { .. })));
        let shown: Vec<Option<&Val>> = e.subs.iter().map(|s| match &f.events[*s as usize].kind {
            Kind::Sub { params: Some(c), flow, entry, .. } if flow == WINDOW_FLOW && entry == WINDOW_ENTRY => c.get("ActorName"),
            _ => None,
        }).collect();
        let want: Vec<Val> = crate::ocarina_hold::OCARINAS.iter().map(|t| Val::Str(t.to_string())).collect();
        assert_eq!(shown, want.iter().map(Some).collect::<Vec<_>>());
        for t in want {
            let added: bool = f.events.iter().any(|e| matches!(&e.kind, Kind::Action { params: Some(c), .. } if c.get("Actor") == Some(&t)));
            let equipped: bool = f.events.iter().any(|e| matches!(&e.kind, Kind::Action { params: Some(c), .. } if c.get("GameDataName") == Some(&Val::Str(crate::ocarina_hold::EQUIP.to_string())) && c.get("Value") == Some(&t)));
            assert!(added && equipped, "{t:?}");
        }
    }

    fn blank(name: &str, actors: &[(&str, &[&str])]) -> Flow {
        use crate::bfevfl::Actor;
        let actors: Vec<Actor> = actors
            .iter()
            .map(|(n, acts)| Actor { name: n.to_string(), sub: String::new(), arg: String::new(), actions: acts.iter().map(|x| x.to_string()).collect(), queries: Vec::new(), params: None, ep: 0, cut: 0 })
            .collect();
        Flow { name: name.to_string(), actors, events: Vec::new(), entries: Vec::new() }
    }

    fn give_flow(recs: &[Record]) -> Flow {
        let mut f: Flow = blank(GIVE_FLOW, &[("EventSystemActor", &[]), (HOLDER, &[]), ("PouchSystemActor", &[])]);
        for r in recs.iter().filter(|r| !r.quiet()) {
            add_one(&mut f, r, crate::bombchu_bag::Bag::One).unwrap();
        }
        add_dispatch(&mut f, recs).unwrap();
        f
    }

    fn find_entry(f: &Flow, name: &str) -> u16 {
        f.entries.iter().find(|e| e.name == name).unwrap().main
    }

    /// A save the game could hold: the flags that are on, and the items in the pouch.
    #[derive(Default, Clone, Debug)]
    struct Save {
        on: BS<String>,
        pouch: Vec<String>,
        rupees: i64,
    }

    /// Runs flow events from `at` on `s`, keeping a save after every step. `cut` stops the next
    /// item get before its pouch add.
    fn run(f: &Flow, mut at: u16, s: &mut Save, saves: &mut Vec<Save>, cut: bool) -> bool {
        let str_of = |c: &Option<Cont>, k: &str| match c.as_ref().and_then(|c| c.get(k)) {
            Some(Val::Str(x)) => x.clone(),
            _ => String::new(),
        };
        while at != NONE {
            match &f.events[usize::from(at)].kind {
                Kind::Action { next, actor, act, params } => {
                    match f.actors[usize::from(*actor)].actions[usize::from(*act)].as_str() {
                        SET => {
                            let n: String = str_of(params, "GameDataName");
                            match params.as_ref().unwrap().get("Value") {
                                Some(Val::Bool(0)) => s.on.remove(&n),
                                Some(Val::Bool(_)) => s.on.insert(n),
                                x => panic!("{x:?}"),
                            };
                        }
                        "EventTriggerIncreaseRupee" => match params.as_ref().unwrap().get("Value") {
                            Some(Val::Int(n)) => s.rupees += i64::from(*n),
                            x => panic!("{x:?}"),
                        },
                        "EventTriggerAddOrRemovePouchContent" => s.pouch.push(str_of(params, "Actor")),
                        _ => {}
                    }
                    at = *next;
                }
                Kind::Sub { next, params, flow, entry } => {
                    if flow.is_empty() && entry == GIVE_ENTRY {
                        if cut {
                            return false;
                        }
                        // The add and the Busy write are one step (clear_busy), and an autosave
                        // can follow them.
                        s.pouch.push(str_of(params, "ActorName"));
                        s.on.remove(BUSY);
                    } else if flow.is_empty() && !run(f, find_entry(f, entry), s, saves, cut) {
                        return false;
                    }
                    at = *next;
                }
                Kind::Switch { actor, query, cases, params } => {
                    let yes: bool = match f.actors[usize::from(*actor)].queries[usize::from(*query)].as_str() {
                        "EventQueryCheckIsGet" | "EventQueryIsExistInPouch" => s.pouch.contains(&str_of(params, "ActorName")),
                        ASK_BOOL => s.on.contains(&str_of(params, "GameDataName")),
                        x => panic!("{x}"),
                    };
                    at = cases.iter().find(|c| c.val == u32::from(!yes)).unwrap().ev;
                }
                x => panic!("{x:?}"),
            }
            saves.push(s.clone());
        }
        true
    }

    fn rec(n: u8, item: &str) -> Record {
        Record::of(&Data::load().unwrap(), &format!("{n:012x}"), item).unwrap()
    }

    fn ask_for(s: &mut Save, r: &Record) {
        s.on.insert(r.recv());
    }

    /// For key items the item get asks for an autosave right after the pouch add. Got was set
    /// only at the end of the get, so that save had the item without it, and the item came again.
    #[test]
    fn no_save_holds_an_item_without_its_got_flag() {
        for item in ["Boomerang", "Progressive Hookshot"] {
            let r: Record = rec(1, item);
            let f: Flow = give_flow(std::slice::from_ref(&r));
            let mut s: Save = Save::default();
            let mut saves: Vec<Save> = Vec::new();
            ask_for(&mut s, &r);
            assert!(run(&f, find_entry(&f, DISPATCH), &mut s, &mut saves, false));
            assert!(saves.iter().any(|x| x.pouch.len() == 1 && !x.on.contains(BUSY)));
            for x in &saves {
                // What the client makes of a loaded save: Got counts unless Busy says the get was cut off.
                let has: bool = x.on.contains(&r.got()) && !(x.on.contains(BUSY) && x.on.contains(&r.open()));
                assert_eq!(has, !x.pouch.is_empty(), "{item}: {x:?}");
            }
            assert_eq!(s.on, BS::from([r.got()]), "{item}: only Got is left on");
            assert_eq!(s.pouch.len(), 1);
            // Asked for again, it gives nothing.
            ask_for(&mut s, &r);
            assert!(run(&f, find_entry(&f, DISPATCH), &mut s, &mut saves, false));
            assert_eq!((s.pouch.len(), s.on), (1, BS::from([r.got()])));
        }
    }

    #[test]
    fn a_get_that_is_cut_off_leaves_its_item_marked() {
        let (a, b): (Record, Record) = (rec(1, "Boomerang"), rec(2, "Megaton Hammer"));
        let f: Flow = give_flow(&[a.clone(), b.clone()]);
        let mut s: Save = Save::default();
        ask_for(&mut s, &b);
        assert!(!run(&f, find_entry(&f, DISPATCH), &mut s, &mut Vec::new(), true));
        assert!(s.pouch.is_empty());
        assert_eq!(s.on, BS::from([BUSY.to_string(), b.open(), b.got()]));
        // What the client then does (client.py, in_give).
        for x in [b.got(), b.open(), BUSY.to_string()] {
            s.on.remove(&x);
        }
        ask_for(&mut s, &b);
        assert!(run(&f, find_entry(&f, DISPATCH), &mut s, &mut Vec::new(), false));
        assert_eq!((s.pouch.as_slice(), s.on), (["Item_Hammer".to_string()].as_slice(), BS::from([b.got()])));
    }

    /// Bombs from another world gave a player without a Bomb Bag a working one.
    #[test]
    fn ammo_without_its_bag_gives_rupees_and_with_it_gives_ammo() {
        for (item, bag) in [("Bombs (5)", "Item_BombBag_Small"), ("Arrows (10)", "Item_Quiver_Small"), ("Deku Seeds (30)", "Item_BulletBag_Small"), ("Bombchus (10)", crate::bombchu_bag::CHU)] {
            let r: Record = rec(1, item);
            let Style::Get(actor) = r.style.clone() else { panic!("{item}: {:?}", r.style) };
            assert!(crate::progressive::bags_of(&actor, crate::bombchu_bag::Bag::One).is_some(), "{item}");
            let f: Flow = give_flow(std::slice::from_ref(&r));
            for owned in [false, true] {
                let mut s: Save = Save::default();
                if owned {
                    s.pouch.push(bag.to_string());
                }
                ask_for(&mut s, &r);
                assert!(run(&f, find_entry(&f, DISPATCH), &mut s, &mut Vec::new(), false));
                let got: &str = s.pouch.last().unwrap();
                assert_eq!(got, if owned { actor.as_str() } else { crate::progressive::NO_BAG }, "{item}, bag {owned}");
                assert_eq!(s.on, BS::from([r.got()]), "{item}, bag {owned}");
            }
            let e: &Entry = f.entries.iter().find(|e| e.name == r.event()).unwrap();
            assert_eq!(e.subs.len(), 2, "{item}: both gives are loaded ahead");
        }
    }

    #[test]
    fn rupees_are_all_added_at_once_before_one_item_get() {
        let recs: Vec<Record> = vec![rec(1, "Rupee (1)"), rec(2, "Boomerang"), rec(3, "Rupees (200)"), rec(4, "Megaton Hammer"), rec(5, "Rupees (50)")];
        assert_eq!(recs.iter().map(|r| r.quiet()).collect::<Vec<_>>(), [true, false, true, false, true]);
        let f: Flow = give_flow(&recs);
        let mut s: Save = Save::default();
        for r in &recs {
            ask_for(&mut s, r);
        }
        s.on.insert(recs[4].got());
        assert!(run(&f, find_entry(&f, DISPATCH), &mut s, &mut Vec::new(), false));
        assert_eq!(s.rupees, 201, "the one this save has is not added again");
        assert_eq!(s.pouch, ["Item_Boomerang"]);
        assert!(s.on.contains(&recs[3].recv()), "the next item get waits for its own event");
        assert!([0, 2, 4].iter().all(|i| !s.on.contains(&recs[*i].recv()) && s.on.contains(&recs[*i].got())));
        assert!(run(&f, find_entry(&f, DISPATCH), &mut s, &mut Vec::new(), false));
        assert_eq!((s.rupees, s.pouch.len()), (201, 2));
    }

    #[test]
    fn rupee_records_are_worth_what_the_item_says() {
        let d: Data = Data::load().unwrap();
        let mut seen: usize = 0;
        for i in &d.items {
            let Some((_, n)) = RUPEES.iter().find(|r| Some(r.0) == i.actor.as_deref()) else { continue };
            assert!(i.name.ends_with(&format!("({n})")), "{} is not worth {n}", i.name);
            assert_eq!(Record::of(&d, "00000000a11e", &i.name).unwrap().style, Style::Rupees(*n));
            seen += 1;
        }
        assert!(seen >= RUPEES.len());
    }

    #[test]
    fn the_real_pouch_add_clears_busy_before_the_autosave() {
        let p = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return;
        }
        let mut rf = crate::romfs::Romfs::open(&p).unwrap();
        let mut b: Bf = Bf::parse(&rf.read_zs(super::super::WINDOW_FILE).unwrap()).unwrap();
        let before: Flow = b.flows.iter().find(|f| f.name == WINDOW_FLOW).unwrap().clone();
        patch_window(&mut b).unwrap();
        let f: &Flow = b.flows.iter().find(|f| f.name == WINDOW_FLOW).unwrap();
        let next = |f: &Flow, i: usize| match &f.events[i].kind {
            Kind::Action { next, .. } => *next,
            x => panic!("{x:?}"),
        };
        let off: usize = usize::from(next(f, POUCH_ADD.0));
        assert_eq!(off, before.events.len(), "nothing comes between the add and the Busy write");
        assert_eq!(next(f, off), next(&before, POUCH_ADD.0));
        let Kind::Action { params: Some(c), .. } = &f.events[off].kind else { panic!() };
        assert_eq!((c.get("GameDataName"), c.get("Value")), (Some(&Val::Str(BUSY.to_string())), Some(&Val::Bool(0))));
        assert!(clear_busy(&mut blank(WINDOW_FLOW, &[])).is_err());
    }
}
