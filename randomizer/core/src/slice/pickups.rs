use std::collections::BTreeMap as BM;

use crate::byml::{Byml, Node};
use crate::catalog::{Loc, Via};
use crate::error::{Error as E, Res};
use crate::logic_items::ItemId;
use crate::pickup_pack::default_name;
use crate::pickup_persist::Extra;
use crate::placement::hash_of;
use crate::settings::Settings;
use crate::slice::data::Data;
use crate::slice::edit::Target;
use crate::slice::key_spots as ks;
use crate::slice::support::Plan;
use crate::world::{LocId, World};

pub const SETTING: &str = "shuffle_freestanding_items";

pub const HELD: [(&str, bool); 2] = [
    ("HF Paradox Chest", false),
    ("GV Ledge Chest", false),
];

pub const PIECES_NOTE: &str = "Freestanding heart pieces and Ruto's Letter are shuffled. Heart pieces on the ground swap their actor for another world pickup, and two heart piece chests join the chest pool. Rupees and recovery hearts on the ground keep their items. Rupees, heart pieces, the two shields, the other world pickups the game ships except the Gold Skulltula Token and Fire Arrows, and every item with a built pickup pack can lie on the ground.";

pub const NOTE: &str = "Freestanding items are shuffled. Heart pieces, rupees and recovery hearts on the ground swap their actor for another world pickup, and two heart piece chests join the chest pool. Rupees, recovery hearts, heart pieces, the two shields, the other world pickups the game ships except the Gold Skulltula Token and Fire Arrows, and every item with a built pickup pack can lie on the ground.";

pub const WORLD_ONLY: [&str; 1] = ["Recovery Heart"];

const ACTORS: [(&str, &str); 6] = [
    ("Piece of Heart", "Obj_Heart_Piece"),
    ("Recovery Heart", "Obj_Heart"),
    ("Rupee (1)", "Obj_Rupee_Green"),
    ("Rupees (5)", "Obj_Rupee_Blue"),
    ("Rupees (20)", "Obj_Rupee_Red"),
    ("Rupees (50)", "Obj_Rupee_Purple"),
];

pub const NOT_ON_GROUND: [&str; 2] = ["Obj_Token_Gold", "Obj_Arrow_Fire"];

pub fn world_actor(item: &str) -> Option<&'static str> {
    ACTORS.iter().find(|a| a.0 == item).map(|a| a.1)
}

pub fn ground_actor(item: &str) -> Option<&'static str> {
    world_actor(item).or_else(|| crate::pot_slice::pickup::of(item).filter(|a| !NOT_ON_GROUND.contains(a)))
}

/// Freestanding small keys that join the pool when small keys roam (keysanity: any dungeon,
/// anywhere, overworld, regional). Own dungeon keeps them, as the new saved row
/// (NEW_ROWS) is not yet checked in the game. The key credits the dungeon of its scene, so the spot takes its own key back
/// jar event (ShadowTemple_Gimmick, entry LargeJar_Key) binds the key actor by name and plays
pub const KEY_SPOTS: [&str; 2] = ["Bottom of the Well Freestanding Key", "Shadow Temple Bombable Skull Freestanding Key"];

pub const JAR_SPOT: &str = "Shadow Temple Bombable Skull Freestanding Key";
pub const JAR_FLOW: &str = "ShadowTemple_Gimmick";

pub fn jar_patch(b: &mut crate::bfevfl::Bf) -> Res<()> {
    use crate::bfevfl::{Cont, Kind, Val};
    let f = b.flows.iter_mut().find(|f| f.name == JAR_FLOW).ok_or(E::Format("jar key: ShadowTemple_Gimmick has no flow of its name"))?;
    let hits: Vec<usize> = (0..f.events.len()).filter(|&i| f.events[i].name == "Event116").collect();
    let [pop] = hits.as_slice() else {
        return Err(E::Msg(format!("jar key: expected one Event116 in {JAR_FLOW}, found {}", hits.len())));
    };
    let pop: usize = *pop;
    let pops: bool = f.events[pop].kind.params().and_then(|c| c.get("ASName")) == Some(&Val::Str("Act_Pop".to_string()));
    if !pops {
        return Err(E::Format("jar key: Event116 no longer pops the key"));
    }
    let (a, act): (u16, u16) = crate::dungeon_credit::action_slot(f, "EventSystemActor", "EventWait")?;
    let params: Cont = Cont { items: vec![("IsWaitEnd".to_string(), Val::Bool(1)), ("Frames".to_string(), Val::Int(1))] };
    f.events[pop].kind = Kind::Action { next: crate::bfevfl::flow::NONE, actor: a, act, params: Some(params) };
    Ok(())
}

/// Ground spots whose actor keeps no saved row of its own (Ruto's Letter checks the letter,
/// the key its room flag). When another pickup stands there the build adds a permanent row for
/// the hash (pot_slice::rows::stage_new), or that pickup would come back on every load.
pub const NEW_ROWS: [&str; 4] = ["LH Ruto's Letter", "Bottom of the Well Freestanding Key", "Graveyard Dampe Race Freestanding PoH", "Shadow Temple Bombable Skull Freestanding Key"];

pub const ALWAYS: [&str; 1] = ["LH Ruto's Letter"];

pub fn is_key_spot(l: &Loc) -> bool {
    l.via == Via::Actor && l.kind == "key" && KEY_SPOTS.contains(&l.name.as_str())
}

pub fn needs_row(name: &str) -> bool {
    NEW_ROWS.contains(&name)
}

pub fn is_world(l: &Loc) -> bool {
    l.via == Via::Actor && (matches!(l.kind.as_str(), "heart" | "freestanding") || is_key_spot(l))
}

/// A spot whose actor is swapped for the placed item's ground pickup: the freestanding spots,
/// and the boss hearts, whose item appears where the heart container would once the boss falls.
pub fn on_ground(l: &Loc) -> bool {
    is_world(l) || l.kind == "bossheart"
}

pub fn held(name: &str) -> Option<bool> {
    HELD.iter().find(|h| h.0 == name).map(|h| h.1)
}

pub fn is_held(name: &str) -> bool {
    held(name).is_some()
}

pub fn listed(d: &Data, name: &str) -> bool {
    is_held(name) || d.cat.by_name(name).is_some_and(is_world)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Free {
    Off,
    Pieces,
    Dungeons,
    Overworld,
    All,
}

impl Free {
    pub fn on(self) -> bool {
        self != Free::Off
    }

    pub fn note(self) -> Option<&'static str> {
        match self {
            Free::Off => None,
            Free::Pieces => Some(PIECES_NOTE),
            Free::Dungeons | Free::Overworld | Free::All => Some(NOTE),
        }
    }

    pub fn remake(self) -> bool {
        matches!(self, Free::Dungeons | Free::Overworld | Free::All)
    }

    fn covers(self, l: &Loc, dungeon: bool) -> bool {
        let piece: bool = l.kind == "heart" || is_held(&l.name) || ALWAYS.contains(&l.name.as_str());
        match self {
            Free::Off => false,
            Free::Pieces => piece,
            Free::Dungeons => piece || dungeon,
            Free::Overworld => piece || !dungeon,
            Free::All => true,
        }
    }
}

pub fn is_note(n: &str) -> bool {
    n == NOTE || n == PIECES_NOTE
}

pub fn mode(s: &Settings, bad: &mut Vec<String>) -> Free {
    match s.text(SETTING) {
        Ok("off") | Ok("pieces") => Free::Pieces,
        Ok("dungeons") => Free::Dungeons,
        Ok("overworld") => Free::Overworld,
        Ok("all") => Free::All,
        Ok(v) => {
            bad.push(format!("{SETTING} is {v}, which is not a known choice"));
            Free::Off
        }
        Err(e) => {
            bad.push(e.to_string());
            Free::Off
        }
    }
}

pub fn pool_actor(d: &Data, name: &str) -> Option<String> {
    let l: &Loc = d.cat.by_name(name)?;
    if !is_world(l) {
        return None;
    }
    d.vanilla_of(name).and_then(|v| d.item(v)).and_then(|i| i.actor.clone())
}

pub fn swap_gyaml(y: &mut Byml, hash: u64, old: &str, new: &str) -> usize {
    let Some(list) = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()) else {
        return 0;
    };
    let mut n: usize = 0;
    for a in list.iter_mut() {
        if hash_of(a) != Some(hash) || a.get("Gyaml").and_then(|v| v.as_str()) != Some(old) {
            continue;
        }
        a.set("Gyaml", Node::Str(new.to_string()));
        n += 1;
    }
    n
}

pub fn pack_actor(d: &Data, extra: &Extra, item: &str, tier: Option<&str>) -> Option<String> {
    let i: &crate::slice::data::Item = d.item(item)?;
    // The piece has no game actor (data/items.json): its pickup is the mod-made pack, as
    // crate::slice::key_spots::resolve picks it for the seed's pack list.
    if item == crate::triforce::ITEM {
        let name: String = crate::triforce_look::PACK.to_string();
        return extra.has(&name).then_some(name);
    }
    if let Some(p) = crate::dungeon_packs::of_item(i) {
        return extra.has(&p.name()).then(|| p.name());
    }
    let content: &str = match tier {
        Some(t) => t,
        None if i.tiers.is_empty() => i.actor.as_deref()?,
        None => return None,
    };
    let name: String = ks::dungeon_pick(d, item).or_else(|| ks::pick(content)).map(|p| p.pack).unwrap_or_else(|| default_name(content));
    extra.has(&name).then_some(name)
}

pub fn targets(d: &Data, l: &Loc, item: &str) -> Res<Vec<Target>> {
    targets_with(d, l, item, &Extra::default(), None)
}

pub fn targets_with(d: &Data, l: &Loc, item: &str, extra: &Extra, tier: Option<&str>) -> Res<Vec<Target>> {
    let vanilla: &str = d.vanilla_of(&l.name).ok_or_else(|| E::Msg(format!("{} has no vanilla item", l.name)))?;
    if crate::dungeon_packs::stays(d, &l.name, item) {
        return Ok(Vec::new());
    }
    let new: String = match ground_actor(item).or_else(|| ks::shield(item)) {
        Some(a) => a.to_string(),
        None => pack_actor(d, extra, item, tier).ok_or_else(|| E::Msg(format!("{item} has no world pickup and cannot be placed at {}", l.name)))?,
    };
    let mut out: Vec<Target> = Vec::new();
    for r in &l.refs {
        out.push(Target {
            name: l.name.clone(),
            hash: r.hash,
            files: r.files.clone(),
            old_item: vanilla.to_string(),
            new_item: item.to_string(),
            old_actor: l.item.clone(),
            new_actor: new.to_string(),
            ev: None,
            family: None,
            key: None,
            heart_chest: false,
        });
    }
    Ok(out)
}

fn key_of(w: &World, name: &str) -> Option<(usize, String)> {
    let l: LocId = w.loc(name)?;
    Some((w.locs[l].region, format!("{:?}", w.locs[l].rule.node)))
}

fn pool_ready(d: &Data, w: &World, l: &Loc) -> bool {
    let Some(pool) = l.pool.as_deref() else {
        return true;
    };
    let members: Vec<&Loc> = d.cat.locs.iter().filter(|x| x.pool.as_deref() == Some(pool)).collect();
    let first: Option<(usize, String)> = key_of(w, &l.name);
    first.is_some() && members.iter().all(|m| key_of(w, &m.name) == first)
}

fn count(left: &mut BM<String, usize>, why: &str) {
    *left.entry(why.to_string()).or_insert(0) += 1;
}

pub fn select(d: &Data, w: &World, p: &Plan, free: &mut Vec<LocId>, left: &mut BM<String, usize>, flow: &mut usize) {
    if !p.world.on() {
        return;
    }
    let mut names: Vec<&Loc> = d.cat.locs.iter().filter(|l| is_world(l) || is_held(&l.name)).collect();
    names.sort_by(|a, b| a.name.cmp(&b.name));
    for l in names {
        *flow += 1;
        let Some(x) = w.loc(&l.name) else {
            count(left, "location is not in the logic world");
            continue;
        };
        let dungeon: bool = w.regions[w.locs[x].region].dungeon.is_some();
        if is_key_spot(l) {
            if !p.keys_roam() {
                count(left, "small keys do not roam");
            } else {
                free.push(x);
            }
        } else if !p.world.covers(l, dungeon) {
            count(left, "freestanding item shuffle does not cover its kind");
        } else if held(&l.name) == Some(true) && !d.event_ok(&l.name) {
            count(left, "chest runs a story event that can grant its own item");
        } else if !pool_ready(d, w, l) {
            count(left, "match is a guess inside a pool");
        } else {
            free.push(x);
        }
    }
}

pub fn at(d: &Data, name: &str, item: &str) -> Option<bool> {
    if d.cat.by_name(name).is_some_and(is_world) {
        // The spot's own item needs no swap, even one with no ground pickup (the key, the letter).
        if d.vanilla_of(name) == Some(item) {
            return Some(true);
        }
        let known: bool = ground_actor(item).is_some() || ks::shield(item).is_some() || ks::placeable(d, item, ks::Spot::Free);
        return Some(known);
    }
    None
}

pub fn accepts(d: &Data, w: &World, it: ItemId, l: LocId) -> Option<bool> {
    let name: &str = &w.locs[l].name;
    let item: &str = &w.items.names[it];
    if let Some(ok) = at(d, name, item) {
        return Some(ok);
    }
    if WORLD_ONLY.contains(&item) {
        return Some(false);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Value;
    use crate::slice::generate::{generate_data, GenOpts, Generated};
    use crate::slice::logic::world;
    use crate::slice::support::plan;

    fn on(v: &str) -> Settings {
        let mut s: Settings = Settings::default();
        s.set(SETTING, Value::s(v)).unwrap();
        s
    }

    fn actor(g: &str, h: u64) -> Node {
        Node::Map(vec![("Gyaml".to_string(), Node::Str(g.to_string())), ("Hash".to_string(), Node::U64(h))])
    }

    #[test]
    fn only_the_named_actor_with_the_expected_name_is_swapped() {
        let mut y: Byml = Byml {
            root: Node::Map(vec![("Actors".to_string(), Node::Arr(vec![actor("Obj_Heart_Piece", 1), actor("Obj_Heart_Piece", 2), actor("Obj_TBox_A_02", 3)]))]),
            version: 2,
            big: false,
        };
        assert_eq!(swap_gyaml(&mut y, 1, "Obj_Heart_Piece", "Obj_Rupee_Blue"), 1);
        assert_eq!(swap_gyaml(&mut y, 3, "Obj_Heart_Piece", "Obj_Rupee_Blue"), 0);
        assert_eq!(swap_gyaml(&mut y, 9, "Obj_Heart_Piece", "Obj_Rupee_Blue"), 0);
        let a: &[Node] = y.root.get("Actors").unwrap().as_arr().unwrap();
        assert_eq!(a[0].get("Gyaml").and_then(|v| v.as_str()), Some("Obj_Rupee_Blue"));
        assert_eq!(a[1].get("Gyaml").and_then(|v| v.as_str()), Some("Obj_Heart_Piece"));
        assert_eq!(a[2].get("Gyaml").and_then(|v| v.as_str()), Some("Obj_TBox_A_02"));
    }

    #[test]
    fn the_world_table_only_names_known_items_and_pickups_that_ship() {
        let d: Data = Data::load().unwrap();
        for (item, a) in ACTORS.iter() {
            assert!(d.item(item).is_some(), "{item}");
            assert!(a.starts_with("Obj_"), "{a}");
        }
        assert_eq!(world_actor("Rupees (5)"), Some("Obj_Rupee_Blue"));
        assert_eq!(world_actor("Bomb Bag"), None);
        assert_eq!(world_actor("Piece of Heart (Out of Logic)"), None);
        assert_eq!(ground_actor("Rupees (200)"), Some("Obj_Rupee_Gold"));
        assert_eq!(ground_actor("Heart Container"), Some("Obj_Heart_Container"));
        assert_eq!(ground_actor("Bombs (5)"), Some("Obj_Bomb"));
        assert_eq!(ground_actor("Gold Skulltula Token"), None);
        assert_eq!(ground_actor("Fire Arrows"), None);
        assert_eq!(ground_actor("Rupees (5)"), Some("Obj_Rupee_Blue"));
    }

    #[test]
    fn every_ground_actor_stays_collected_once_taken() {
        let root: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", root.display());
            return;
        }
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&root).unwrap();
        let all: Vec<&str> = crate::pot_slice::pickup::PICKUPS.iter().filter_map(|(i, _)| ground_actor(i)).collect();
        assert!(all.len() > 20);
        crate::pickup_persist::check_swaps(&mut rf, &all).unwrap();
        for a in NOT_ON_GROUND {
            assert!(crate::pickup_persist::check_swaps(&mut rf, &[a]).is_err() || a == "Obj_Arrow_Fire", "{a}");
        }
    }

    #[test]
    fn every_world_location_is_in_the_logic_with_a_pickup_for_its_vanilla_item() {
        let d: Data = Data::load().unwrap();
        let w: World = crate::slice::logic::world_with(&d, &crate::spots::FULL).unwrap();
        let mut n: usize = 0;
        for l in d.cat.locs.iter().filter(|l| is_world(l)) {
            n += 1;
            assert!(w.loc(&l.name).is_some(), "{}", l.name);
            let v: &str = d.vanilla_of(&l.name).unwrap();
            assert!(ground_actor(v).is_some() || needs_row(&l.name), "{} holds {v}", l.name);
            assert!(!l.refs.is_empty() && l.refs.iter().all(|r| !r.files.is_empty()), "{}", l.name);
        }
        assert_eq!(n, 14 + 7 + 8 + 1 + 111 + NEW_ROWS.len());
        for (name, _) in HELD {
            let l: &Loc = d.cat.by_name(name).unwrap();
            assert_eq!((l.kind.as_str(), l.via), ("chest", Via::Drop), "{name}");
            assert!(w.loc(name).is_some(), "{name}");
        }
    }

    #[test]
    fn a_swapped_location_lists_every_hash_of_its_spot() {
        let d: Data = Data::load().unwrap();
        let kf: &Loc = d.cat.by_name("KF Sarias House Recovery Heart 1").unwrap();
        let t: Vec<Target> = targets(&d, kf, "Rupees (50)").unwrap();
        assert_eq!(t.len(), 2);
        assert!(t.iter().all(|x| x.old_actor == "Obj_Heart" && x.new_actor == "Obj_Rupee_Purple"));
        assert!(targets(&d, kf, "Recovery Heart").unwrap().is_empty());
        assert!(targets(&d, kf, "Bomb Bag").is_err());
        let gv: &Loc = d.cat.by_name("GV Waterfall Freestanding PoH").unwrap();
        assert!(targets(&d, gv, "Piece of Heart").unwrap().is_empty());
        assert_eq!(pool_actor(&d, "GV Waterfall Freestanding PoH").as_deref(), Some("Obj_Heart_Piece"));
        assert_eq!(pool_actor(&d, "Dampe Race"), None);
    }

    #[test]
    fn off_shuffles_only_the_pieces_of_heart() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        let p: Plan = plan(&Settings::default()).unwrap();
        assert_eq!(p.world, Free::Pieces);
        let mut free: Vec<LocId> = Vec::new();
        let mut left: BM<String, usize> = BM::new();
        let mut flow: usize = 0;
        select(&d, &w, &p, &mut free, &mut left, &mut flow);
        assert!(!free.is_empty());
        for l in &free {
            let n: &str = &w.locs[*l].name;
            assert!(is_held(n) || ALWAYS.contains(&n) || d.cat.by_name(n).is_some_and(|c| c.kind == "heart"), "{n}");
        }
        assert!(!p.notes.iter().any(|n| n == NOTE));
    }

    #[test]
    fn the_setting_opens_the_checks_by_area_and_pool() {
        let d: Data = Data::load().unwrap();
        let w: World = crate::slice::logic::world_with(&d, &crate::spots::FULL).unwrap();
        let count_of = |v: &str| {
            let p: Plan = plan(&on(v)).unwrap();
            let mut free: Vec<LocId> = Vec::new();
            let mut left: BM<String, usize> = BM::new();
            let mut flow: usize = 0;
            select(&d, &w, &p, &mut free, &mut left, &mut flow);
            (free.len(), flow)
        };
        let (all, seen): (usize, usize) = count_of("all");
        assert_eq!(seen, 33 + 111 + 3);
        assert_eq!(all, 33 + 111 + 1);
        let (pieces, _): (usize, usize) = count_of("pieces");
        assert_eq!(pieces, 17 + ALWAYS.len());
        let p: Plan = plan(&on("pieces")).unwrap();
        let mut free: Vec<LocId> = Vec::new();
        let mut left: BM<String, usize> = BM::new();
        let mut flow: usize = 0;
        select(&d, &w, &p, &mut free, &mut left, &mut flow);
        for l in &free {
            let name: &str = &w.locs[*l].name;
            assert!(is_held(name) || ALWAYS.contains(&name) || d.vanilla_of(name).is_some_and(|v| v.starts_with("Piece of Heart")), "{name}");
        }
    }

    #[test]
    fn world_locations_only_take_shipped_pickups_and_recovery_hearts_move() {
        let d: Data = Data::load().unwrap();
        let s: Settings = on("all");
        let p: Plan = plan(&s).unwrap();
        let w: World = crate::slice::logic::world_with(&d, &p.logic()).unwrap();
        let mut hearts: usize = 0;
        for n in 0..5 {
            let g: Generated = generate_data(&d, &s, &format!("world {n}"), &GenOpts::default()).unwrap();
            for (loc, item) in &g.seed_file.placements {
                let l: LocId = w.loc(loc).unwrap();
                assert!(crate::slice::generate::allowed(&d, &w, &p, w.item(item).unwrap(), l), "{item} at {loc}");
                let world_loc: bool = d.cat.by_name(loc).is_some_and(is_world);
                if world_loc {
                    let ok: bool = ground_actor(item).is_some() || ks::shield(item).is_some() || ks::placeable(&d, item, ks::Spot::Free);
                    assert!(ok, "{loc} holds {item}");
                }
                // A recovery heart may go to any shuffled location now (a chest drops Obj_Heart,
                // an NPC grant names it); allowed above covers where.
                if item == "Recovery Heart" {
                    hearts += 1;
                }
            }
            assert!(g.seed_file.placements.keys().any(|k| d.cat.by_name(k).is_some_and(is_world)));
        }
        assert!(hearts > 0);
    }

    #[test]
    fn the_default_seed_only_moves_the_pieces_of_heart_on_the_ground() {
        let d: Data = Data::load().unwrap();
        for n in 0..3 {
            let g: Generated = generate_data(&d, &Settings::default(), &format!("plain {n}"), &GenOpts::default()).unwrap();
            for k in g.seed_file.placements.keys() {
                if d.cat.by_name(k).is_some_and(is_world) {
                    assert!(is_held(k) || ALWAYS.contains(&k.as_str()) || d.cat.by_name(k).is_some_and(|c| c.kind == "heart"), "{k}");
                }
            }
        }
    }

    #[test]
    fn the_file_editor_swaps_world_actors_and_still_sets_chest_drops() {
        use crate::slice::edit::edit_file;
        let chest: Node = Node::Map(vec![
            ("Dynamic".to_string(), Node::Map(vec![("Drop__DropActor".to_string(), Node::Str("Obj_Heart_Piece".to_string()))])),
            ("Gyaml".to_string(), Node::Str("Obj_TBox_A_02".to_string())),
            ("Hash".to_string(), Node::U64(2)),
        ]);
        let y: Byml = Byml { root: Node::Map(vec![("Actors".to_string(), Node::Arr(vec![actor("Obj_Heart_Piece", 1), chest]))]), version: 7, big: false };
        let raw: Vec<u8> = y.write().unwrap();
        let mk = |h: u64, old: &str, new: &str| Target {
            name: "L".to_string(),
            hash: h,
            files: vec!["Banc/Area/a.bcett.byml.zs".to_string()],
            old_item: "Piece of Heart".to_string(),
            new_item: "Rupee (1)".to_string(),
            old_actor: old.to_string(),
            new_actor: new.to_string(),
            ev: None,
            family: None,
            key: None,
            heart_chest: false,
        };
        let ts: Vec<Target> = vec![mk(1, "Obj_Heart_Piece", "Obj_Rupee_Green"), mk(2, "Obj_Heart_Piece", "TBox_Rupee_Green")];
        let e: crate::slice::edit::Edited = edit_file("Banc/Area/a.bcett.byml.zs", &raw, &ts).unwrap().unwrap();
        assert_eq!(e.hits.len(), 2);
        let back: Byml = Byml::parse(&e.bytes).unwrap();
        let a: &[Node] = back.root.get("Actors").unwrap().as_arr().unwrap();
        assert_eq!(a[0].get("Gyaml").and_then(|v| v.as_str()), Some("Obj_Rupee_Green"));
        assert_eq!(a[1].get("Gyaml").and_then(|v| v.as_str()), Some("Obj_TBox_A_02"));
        assert_eq!(a[1].get("Dynamic").and_then(|d| d.get("Drop__DropActor")).and_then(|v| v.as_str()), Some("TBox_Rupee_Green"));
    }

    #[test]
    fn the_two_heart_chests_join_the_pool_and_the_note_follows_it() {
        let d: Data = Data::load().unwrap();
        for n in 0..4 {
            let g: Generated = generate_data(&d, &on("all"), &format!("unsure {n}"), &GenOpts::default()).unwrap();
            for name in ["HF Paradox Chest", "GV Ledge Chest"] {
                assert!(g.seed_file.placements.contains_key(name), "{name}");
            }
            assert!(g.report.contains(NOTE));
        }
    }

    fn keysanity() -> Settings {
        let mut s: Settings = Settings::default();
        s.set("shuffle_smallkeys", Value::s("keysanity")).unwrap();
        s
    }

    #[test]
    fn the_well_key_spot_joins_only_when_small_keys_roam() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        let key: &str = KEY_SPOTS[0];
        let freed = |s: &Settings| {
            let p: Plan = plan(s).unwrap();
            let mut free: Vec<LocId> = Vec::new();
            let mut left: BM<String, usize> = BM::new();
            let mut flow: usize = 0;
            select(&d, &w, &p, &mut free, &mut left, &mut flow);
            free.iter().any(|l| w.locs[*l].name == key)
        };
        assert!(!freed(&Settings::default()));
        assert!(freed(&keysanity()));
        assert!(!d.cat.by_name("Hideout 1 Torch Jail Gerudo Key").is_some_and(is_world));
        assert!(d.cat.by_name(JAR_SPOT).is_some_and(|l| is_world(l) && is_key_spot(l)));
        assert!(d.cat.by_name(key).is_some_and(|l| is_world(l) && is_key_spot(l) && on_ground(l)));
    }

    #[test]
    fn the_well_key_spot_takes_its_own_key_a_ground_pickup_or_another_key_as_its_own_pickup() {
        let d: Data = Data::load().unwrap();
        let key: &str = KEY_SPOTS[0];
        assert_eq!(at(&d, key, "Small Key (Bottom of the Well)"), Some(true));
        assert_eq!(at(&d, key, "Small Key (Forest Temple)"), Some(true));
        let forest: Option<String> = crate::dungeon_packs::of(&d, "Small Key (Forest Temple)").map(|p| p.name());
        let well: Option<String> = crate::dungeon_packs::of(&d, "Small Key (Bottom of the Well)").map(|p| p.name());
        assert!(forest.is_some() && well.is_some() && forest != well, "{forest:?} {well:?}");
        assert_eq!(at(&d, key, "Rupees (20)"), Some(true));
        assert_eq!(at(&d, "LH Ruto's Letter", "Rutos Letter"), Some(true));
        assert_eq!(at(&d, "LH Ruto's Letter", "Rupees (50)"), Some(true));
        assert_eq!(pool_actor(&d, key).as_deref(), Some("Item_Dungeon_SmallKey"));
        assert_eq!(pool_actor(&d, "LH Ruto's Letter").as_deref(), Some("Item_Bottle_Letter"));
        let l: &Loc = d.cat.by_name(key).unwrap();
        let t: Vec<Target> = targets(&d, l, "Rupees (20)").unwrap();
        assert_eq!((t.len(), t[0].old_actor.as_str(), t[0].new_actor.as_str()), (1, "Obj_Dungeon_SmallKey", "Obj_Rupee_Red"));
        let mut extra: Extra = Extra::default();
        extra.packs.insert("Obj_SmallKey_BottomOfTheWell".to_string(), Vec::new());
        let home: Vec<Target> = targets_with(&d, l, "Small Key (Bottom of the Well)", &extra, None).unwrap();
        assert_eq!((home.len(), home[0].old_actor.as_str(), home[0].new_actor.as_str()), (1, "Obj_Dungeon_SmallKey", "Obj_SmallKey_BottomOfTheWell"));
        let seed: crate::settings::seed::SeedFile = crate::settings::seed::SeedFile::new("s", &keysanity(), "g", BM::from([(key.to_string(), "Small Key (Bottom of the Well)".to_string())])).unwrap();
        assert!(crate::dungeon_packs::credits(&d, &seed).contains_key("Obj_SmallKey_BottomOfTheWell"));
        assert!(crate::slice::seed_packs::need(&d, &seed, &BM::new()).unwrap().contains_key("Obj_SmallKey_BottomOfTheWell"));
    }

    #[test]
    fn keysanity_seeds_move_the_well_key_and_the_letter_and_stay_valid() {
        let d: Data = Data::load().unwrap();
        let mut s: Settings = keysanity();
        s.set(SETTING, Value::s("all")).unwrap();
        let p: Plan = plan(&s).unwrap();
        let w: World = crate::slice::logic::world_with(&d, &p.logic()).unwrap();
        let mut moved: [bool; 2] = [false; 2];
        for n in 0..6 {
            let g: Generated = generate_data(&d, &s, &format!("well key {n}"), &GenOpts::default()).unwrap();
            for (i, name) in [KEY_SPOTS[0], "LH Ruto's Letter"].iter().enumerate() {
                let it: &str = &g.seed_file.placements[*name];
                assert!(crate::slice::generate::allowed(&d, &w, &p, w.item(it).unwrap(), w.loc(name).unwrap()), "{it} at {name}");
                moved[i] |= d.vanilla_of(name) != Some(it);
            }
        }
        assert_eq!(moved, [true, true]);
    }

    #[test]
    fn heart_pieces_only_leaves_rupees_and_recovery_hearts_alone() {
        let d: Data = Data::load().unwrap();
        for n in 0..4 {
            let g: Generated = generate_data(&d, &on("pieces"), &format!("pieces {n}"), &GenOpts::default()).unwrap();
            for (loc, item) in &g.seed_file.placements {
                if let Some(l) = d.cat.by_name(loc).filter(|l| is_world(l) && !ALWAYS.contains(&l.name.as_str())) {
                    assert_eq!(l.kind, "heart", "{loc} holds {item}");
                }
                assert_ne!(item, "Recovery Heart", "{loc}");
            }
            assert!(g.report.contains(PIECES_NOTE) && !g.report.contains(NOTE));
        }
    }
}
