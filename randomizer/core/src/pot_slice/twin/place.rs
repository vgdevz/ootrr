//! The scene edit of a twin: a copy of the breakable under the twin's class and hash, the pickup
//! it reveals, presence conditions on all three, and the logic group that names the new actors.

use std::collections::BTreeSet as BS;

use super::Kind;
use crate::byml::{Byml, Node};
use crate::difficulty::ambush::{actor, link, vec3, GROUPS as SHARED};
use crate::error::{Error as E, Res};
use crate::placement::hash_of;

pub const RESET: &str = "SupplyItemResetSystemActor";
pub const PRESENCE: &str = "Presence";
pub const GROUPS: &str = "AiGroups";
pub const LINKS: &str = "Links";
pub const ROOM: &str = "DefaultDungeonRoomIndex";
/// How a placed pickup moves. Every pickup of the game is placed "soft fixed" (1), so it stays in
/// the air where it stands. With the plain motion (0) its body falls, as a dropped one does. The
/// pickup itself, how it is taken and what its get event does stay those of any placed pickup.
pub const MOTION: &str = "PlacementMotion_MotionType";
pub const PLAIN: i32 = 0;
/// Pickups whose body cannot fall: a fairy flies, the others have a fixed body.
pub const FIXED: [&str; 5] = ["Obj_Fairy", "Obj_Heart_Piece", "Obj_Heart_Container", "Obj_Arrow_Fire", "Obj_Token_Gold"];

/// A presence condition. A lazy one is not followed at once while the scene is loaded: the game
/// uses it for shop shelves, people and water levels that must not change before the player.
pub fn presence(flag: &str, negate: bool, lazy: bool) -> Node {
    Node::Map(vec![("FlagName".to_string(), Node::Str(flag.to_string())), ("IsCheckLazy".to_string(), Node::Bool(lazy)), ("IsNegation".to_string(), Node::Bool(negate))])
}

/// On the twin and its pickup: they go as soon as the item is taken.
pub fn before(flag: &str) -> Node {
    presence(flag, true, false)
}

/// On the actor of the game: it must not appear on the spot where the item was just taken.
pub fn after(flag: &str) -> Node {
    presence(flag, false, true)
}

fn actors(y: &Byml) -> &[Node] {
    y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[])
}

fn gyaml(a: &Node) -> &str {
    a.get("Gyaml").and_then(|v| v.as_str()).unwrap_or("")
}

fn links(a: &Node) -> &[Node] {
    a.get(LINKS).and_then(|l| l.as_arr()).unwrap_or(&[])
}

pub fn claimed(y: &Byml, h: u64) -> bool {
    let groups: &[Node] = y.root.get(GROUPS).and_then(|a| a.as_arr()).unwrap_or(&[]);
    groups.iter().any(|g| g.get("References").and_then(|r| r.as_arr()).unwrap_or(&[]).iter().any(|r| r.get("Reference") == Some(&Node::U64(h))))
}

/// The logic group that steers an actor, the graph it runs and the actor's id in that graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claim {
    pub group: u64,
    pub module: String,
    pub id: String,
}

/// The claim on the actor `h`, if exactly one group steers it, directly in its own graph.
pub fn claim(y: &Byml, h: u64) -> Option<Claim> {
    let mut out: Vec<Claim> = Vec::new();
    for g in y.root.get(GROUPS).and_then(|a| a.as_arr()).unwrap_or(&[]) {
        for r in g.get("References").and_then(|r| r.as_arr()).unwrap_or(&[]) {
            if r.get("Reference") != Some(&Node::U64(h)) {
                continue;
            }
            let id: &str = r.get("Id")?.as_str()?;
            if r.get("Path").and_then(|v| v.as_str()) != Some(id) {
                return None;
            }
            out.push(Claim { group: hash_of(g)?, module: g.get("Logic")?.as_str()?.to_string(), id: id.to_string() });
        }
    }
    if out.len() == 1 { out.pop() } else { None }
}

/// The link by which the crate that hides a Gold Skulltula shares the refill row of the plain
/// crate that the scene logic creates once that skulltula is dead (`Gimmick_BoxBroken_Skulltula`).
/// It reads only the plain crate's own row, so a twin beside that crate changes nothing for it.
pub const SYNC: &str = "RespawnFlagSyncLink";

/// The class of the twin this actor can have, or the reason it keeps the old behaviour. An actor
/// with a presence condition or a name stays as it is, and so does one that another actor than
/// the supply reset links to (red ice holds a pot by a link), but for the row sync of `SYNC`. One
/// that a logic group steers can have a twin if its graph can share it (`steer::can`).
pub fn twinable(y: &Byml, hash: u64) -> Result<&'static Kind, &'static str> {
    let mine: Vec<&Node> = actors(y).iter().filter(|a| hash_of(a) == Some(hash)).collect();
    let [a] = mine.as_slice() else {
        return Err("the scene does not hold it exactly once");
    };
    let k: &'static Kind = super::kind_of(gyaml(a)).ok_or("its class has no gold twin")?;
    if a.get(PRESENCE).is_some() || a.get("Name").is_some() {
        return Err("it has a presence condition or a name");
    }
    if claimed(y, hash) && claim(y, hash).is_none() {
        return Err("a logic group steers it in a way a twin cannot share");
    }
    if links(a).iter().any(|l| l.get("Gyaml").and_then(|v| v.as_str()) != Some("Reference")) {
        return Err("it has a link that is not a plain reference");
    }
    if actors(y).iter().filter(|s| gyaml(s) != RESET).any(|s| links(s).iter().any(|l| l.get("Dst") == Some(&Node::U64(hash)) && l.get("Gyaml").and_then(|v| v.as_str()) != Some(SYNC))) {
        return Err("another actor links to it");
    }
    Ok(k)
}

fn list(y: &mut Byml) -> Res<&mut Vec<Node>> {
    y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).ok_or(E::Format("gold twins: the scene has no actor list"))
}

/// Adds the twin of the actor `hash`, with the content of that actor, and gives both their
/// presence condition. Returns the twin's hash.
pub fn split(y: &mut Byml, raw: &[u8], hash: u64, k: &Kind, flag: &str) -> Res<u64> {
    let twin: u64 = super::twin_hash(hash);
    free(y, raw, twin, hash)?;
    let all: &mut Vec<Node> = list(y)?;
    let at: usize = all.iter().position(|a| hash_of(a) == Some(hash)).ok_or_else(|| E::Msg(format!("gold twins: actor {hash} is not in the scene")))?;
    let mut t: Node = all[at].clone();
    t.set("Gyaml", Node::Str(k.name()));
    t.set("Hash", Node::U64(twin));
    t.set("Phive", Node::Map(vec![("Placement".to_string(), Node::Map(vec![("ID".to_string(), Node::U64(twin))]))]));
    if let Some(ls) = t.get_mut(LINKS).and_then(|l| l.as_arr_mut()) {
        for l in ls.iter_mut() {
            l.set("Src", Node::U64(twin));
        }
    }
    t.set(PRESENCE, before(flag));
    all[at].set(PRESENCE, after(flag));
    all.push(t);
    Ok(twin)
}

fn free(y: &Byml, raw: &[u8], new: u64, of: u64) -> Res<()> {
    let bytes: [u8; 8] = new.to_le_bytes();
    if raw.windows(8).any(|w| w == bytes) || actors(y).iter().any(|a| hash_of(a) == Some(new)) {
        return Err(E::Msg(format!("gold twins: the hash {new} made for actor {hash} is already used in the scene", hash = of)));
    }
    Ok(())
}

/// Adds the pickup that the twin of the actor `hash` reveals: `item` at its seat (`twin::seat`)
/// raised by `lift`, in the actor's dungeon room, placed only while the flag is off. The scene logic
/// creates it once the twin is broken. Returns the pickup's hash.
pub fn reveal(y: &mut Byml, raw: &[u8], hash: u64, k: &Kind, flag: &str, item: &str, lift: f32) -> Res<u64> {
    let pick: u64 = super::pick_hash(hash);
    free(y, raw, pick, hash)?;
    let all: &mut Vec<Node> = list(y)?;
    let from: &Node = all.iter().find(|a| hash_of(a) == Some(hash)).ok_or_else(|| E::Msg(format!("gold twins: actor {hash} is not in the scene")))?;
    let base: [f32; 3] = vec3(from, "Translate").ok_or_else(|| E::Msg(format!("gold twins: actor {hash} has no position")))?;
    let at: [f32; 3] = super::seat(k, base);
    let room: Option<Node> = from.get("Dynamic").and_then(|d| d.get(ROOM)).cloned();
    let mut a: Node = actor(item, pick, [at[0], at[1] + lift, at[2]], [0.0; 3]);
    let mut dynamic: Node = Node::Map(Vec::new());
    if let Some(r) = room {
        dynamic.set(ROOM, r);
    }
    if !FIXED.contains(&item) {
        dynamic.set(MOTION, Node::I32(PLAIN));
    }
    if dynamic != Node::Map(Vec::new()) {
        a.set("Dynamic", dynamic);
    }
    a.set(PRESENCE, before(flag));
    all.push(a);
    Ok(pick)
}

/// Adds a logic group that runs `module` over the twins, each named by its id in the graph.
pub fn group(y: &mut Byml, hash: u64, module: &str, members: &[(String, u64)]) -> Res<()> {
    let mut n: Node = Node::Map(Vec::new());
    n.set("Hash", Node::U64(hash));
    n.set("Logic", Node::Str(module.to_string()));
    n.set("References", Node::Arr(members.iter().map(|(id, h)| link(id, *h)).collect()));
    if y.root.get(GROUPS).is_none() {
        y.root.set(GROUPS, Node::Arr(Vec::new()));
    }
    let gs: &mut Vec<Node> = y.root.get_mut(GROUPS).and_then(|a| a.as_arr_mut()).ok_or(E::Format("gold twins: the logic groups of the scene are not a list"))?;
    if gs.iter().any(|g| hash_of(g) == Some(hash)) {
        return Err(E::Msg(format!("gold twins: the scene already has a logic group {hash}")));
    }
    let i: usize = gs.iter().position(|x| hash_of(x).is_some_and(|v| v > hash)).unwrap_or(gs.len());
    gs.insert(i, n);
    Ok(())
}

fn ref_hash(n: &Node) -> Option<u64> {
    match n {
        Node::U64(v) => Some(*v),
        Node::I64(v) => Some(*v as u64),
        _ => None,
    }
}

fn insert_hash(arr: &mut Vec<Node>, h: u64) {
    if arr.iter().any(|n| ref_hash(n) == Some(h)) {
        return;
    }
    let at: usize = arr.iter().position(|n| ref_hash(n).is_some_and(|v| v > h)).unwrap_or(arr.len());
    arr.insert(at, Node::U64(h));
}

fn sync_shared(y: &mut Byml, old: &BS<u64>, add: &[u64]) {
    if old.is_empty() || add.is_empty() {
        return;
    }
    for k in SHARED {
        let Some(lists) = y.root.get_mut(k).and_then(|a| a.as_arr_mut()) else {
            continue;
        };
        for g in lists {
            let Some(arr) = g.as_arr_mut() else {
                continue;
            };
            if arr.iter().filter_map(ref_hash).any(|h| old.contains(&h)) {
                for &h in add {
                    insert_hash(arr, h);
                }
            }
        }
    }
}

/// Makes the logic group `hash`, which runs `from`, run its own copy `to` and name `members` too.
pub fn extend(y: &mut Byml, hash: u64, from: &str, to: &str, members: &[(String, u64)]) -> Res<()> {
    let bad = || E::Msg(format!("gold twins: the logic group {hash} does not run {from}, the game files differ"));
    let gs: &mut Vec<Node> = y.root.get_mut(GROUPS).and_then(|a| a.as_arr_mut()).ok_or_else(bad)?;
    let g: &mut Node = gs.iter_mut().find(|g| hash_of(g) == Some(hash)).ok_or_else(bad)?;
    if g.get("Logic").and_then(|v| v.as_str()) != Some(from) {
        return Err(bad());
    }
    g.set("Logic", Node::Str(to.to_string()));
    let refs: &mut Vec<Node> = g.get_mut("References").and_then(|r| r.as_arr_mut()).ok_or_else(bad)?;
    let old: BS<u64> = refs.iter().filter_map(|r| r.get("Reference").and_then(ref_hash)).collect();
    refs.extend(members.iter().map(|(id, h)| link(id, *h)));
    let add: Vec<u64> = members.iter().map(|(_, h)| *h).collect();
    sync_shared(y, &old, &add);
    Ok(())
}

/// The ids the logic group `hash` names.
pub fn ids(y: &Byml, hash: u64) -> Vec<String> {
    let groups: &[Node] = y.root.get(GROUPS).and_then(|a| a.as_arr()).unwrap_or(&[]);
    let refs: &[Node] = groups.iter().find(|g| hash_of(g) == Some(hash)).and_then(|g| g.get("References")).and_then(|r| r.as_arr()).unwrap_or(&[]);
    refs.iter().filter_map(|r| r.get("Id").and_then(|v| v.as_str())).map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pot_slice::twin::{kind_of, twin_hash};

    fn pot(g: &str, h: u64, extra: Vec<(&str, Node)>) -> Node {
        let mut a: Node = Node::Map(vec![
            ("Dynamic".to_string(), Node::Map(vec![("Drop__DropTable".to_string(), Node::Str("DropTable_Obj_Heart".to_string()))])),
            ("Gyaml".to_string(), Node::Str(g.to_string())),
            ("Hash".to_string(), Node::U64(h)),
            ("Phive".to_string(), Node::Map(vec![("Placement".to_string(), Node::Map(vec![("ID".to_string(), Node::U64(h))]))])),
            ("SRTHash".to_string(), Node::U32(9)),
            ("Translate".to_string(), Node::Arr(vec![Node::F32(1.0), Node::F32(2.0), Node::F32(3.0)])),
        ]);
        for (k, v) in extra {
            a.set(k, v);
        }
        a
    }

    fn link_to(src: u64, dst: u64, kind: &str) -> Node {
        Node::Arr(vec![Node::Map(vec![("Dst".to_string(), Node::U64(dst)), ("Gyaml".to_string(), Node::Str(kind.to_string())), ("Name".to_string(), Node::Str(kind.to_string())), ("Src".to_string(), Node::U64(src))])])
    }

    fn file(list: Vec<Node>) -> Byml {
        Byml { root: Node::Map(vec![("Actors".to_string(), Node::Arr(list))]), version: 7, big: false }
    }

    #[test]
    fn only_a_free_breakable_of_a_known_class_gets_a_twin() {
        let reset: Node = pot(RESET, 50, vec![(LINKS, link_to(50, 1, "Reference"))]);
        let ice: Node = pot("Obj_RedIce_A_01", 51, vec![(LINKS, link_to(51, 2, "FrozenInIce"))]);
        let mut y: Byml = file(vec![
            pot("Obj_Pot_A_01", 1, vec![]),
            pot("Obj_Pot_A_04", 2, vec![]),
            pot("Obj_Pot_A_01", 3, vec![(PRESENCE, presence("F", false, false))]),
            pot("Enemy_FlyingPot_IceCavern", 4, vec![]),
            pot("Obj_Plant_Grass_A_01", 5, vec![(LINKS, link_to(5, 60, "Reference"))]),
            pot("Obj_BrokenBox_A_01", 6, vec![(LINKS, link_to(6, 61, "RespawnFlagSyncLink"))]),
            pot("Obj_Pot_A_01", 7, vec![]),
            pot("Obj_Pot_A_01", 8, vec![]),
            pot("Obj_Pot_A_01", 8, vec![]),
            reset,
            ice,
        ]);
        group(&mut y, 900, "Logic/Module/X/X_0001.logic.module.ain", &[("Obj_Pot_A_01_0001".to_string(), 7)]).unwrap();
        assert_eq!(twinable(&y, 1), Ok(kind_of("Obj_Pot_A_01").unwrap()));
        assert!(twinable(&y, 2).unwrap_err().contains("links to it"));
        assert!(twinable(&y, 3).unwrap_err().contains("presence"));
        assert!(twinable(&y, 4).unwrap_err().contains("class"));
        assert_eq!(twinable(&y, 5), Ok(kind_of("Obj_Plant_Grass_A_01").unwrap()));
        assert!(twinable(&y, 6).unwrap_err().contains("plain reference"));
        let c: Claim = claim(&y, 7).unwrap();
        assert_eq!((c.group, c.id.as_str()), (900, "Obj_Pot_A_01_0001"));
        assert_eq!(twinable(&y, 7), Ok(kind_of("Obj_Pot_A_01").unwrap()), "one direct claim can be shared");
        assert_eq!(claim(&y, 1), None);
        assert!(twinable(&y, 8).unwrap_err().contains("exactly once"));
        assert!(twinable(&y, 99).is_err());
    }

    #[test]
    fn the_twin_keeps_the_content_and_links_and_the_actor_of_the_game_waits_lazily() {
        let mut y: Byml = file(vec![pot("Obj_Plant_Grass_A_01", 5, vec![(LINKS, link_to(5, 60, "Reference"))]), pot("Obj_Pot_A_01", 1, vec![])]);
        let before_edit: Byml = y.clone();
        let k: &Kind = kind_of("Obj_Pot_A_01").unwrap();
        let t: u64 = split(&mut y, &[], 1, k, "RandoBrk.x").unwrap();
        assert_eq!(t, twin_hash(1));
        let all: &[Node] = actors(&y);
        assert_eq!(all.len(), 3);
        let mut old: Node = all[1].clone();
        assert_eq!(old.get(PRESENCE), Some(&after("RandoBrk.x")));
        assert_eq!(old.get(PRESENCE).unwrap().get("IsCheckLazy"), Some(&Node::Bool(true)));
        old.remove(PRESENCE);
        assert_eq!(&old, &actors(&before_edit)[1], "the actor of the game only gains its presence");
        let tw: &Node = &all[2];
        assert_eq!((gyaml(tw), hash_of(tw)), ("Obj_Pot_A_01_Gold", Some(t)));
        assert_eq!(tw.get("Phive").and_then(|p| p.get("Placement")).and_then(|p| p.get("ID")), Some(&Node::U64(t)));
        assert_eq!(tw.get(PRESENCE), Some(&before("RandoBrk.x")));
        assert_eq!(tw.get(PRESENCE).unwrap().get("IsCheckLazy"), Some(&Node::Bool(false)));
        for same in ["Dynamic", "Translate", "SRTHash"] {
            assert_eq!(tw.get(same), old.get(same), "{same}");
        }
        assert!(split(&mut y, &[], 1, k, "RandoBrk.x").is_err(), "a second twin would reuse the hash");
        let tg: u64 = split(&mut y, &[], 5, kind_of("Obj_Plant_Grass_A_01").unwrap(), "RandoBrk.y").unwrap();
        let grass: &Node = actors(&y).iter().find(|a| hash_of(a) == Some(tg)).unwrap();
        assert_eq!(grass.get(LINKS), Some(&link_to(tg, 60, "Reference")));
        assert_eq!(links(&actors(&y)[0]), link_to(5, 60, "Reference").as_arr().unwrap());
        let used: Vec<u8> = twin_hash(1).to_le_bytes().to_vec();
        assert!(split(&mut before_edit.clone(), &used, 1, k, "F").is_err());
    }

    #[test]
    fn the_pickup_stands_at_its_seat_in_the_room_of_the_breakable() {
        let mut room: Node = pot("Obj_Pot_A_01", 1, vec![]);
        room.get_mut("Dynamic").unwrap().set(ROOM, Node::I32(4));
        let mut y: Byml = file(vec![room, pot("Obj_Kokiri_Beehive_A_01", 2, vec![])]);
        let k: &Kind = kind_of("Obj_Pot_A_01").unwrap();
        let p: u64 = reveal(&mut y, &[], 1, k, "RandoBrk.x", "Obj_Hammer", 0.25).unwrap();
        assert_eq!(p, crate::pot_slice::twin::pick_hash(1));
        let pick: &Node = actors(&y).last().unwrap();
        assert_eq!((gyaml(pick), hash_of(pick)), ("Obj_Hammer", Some(p)));
        assert_eq!(pick.get(PRESENCE), Some(&before("RandoBrk.x")));
        assert_eq!(vec3(pick, "Translate"), Some([1.0, 2.75, 3.0]));
        assert_eq!(pick.get("Dynamic"), Some(&Node::Map(vec![(ROOM.to_string(), Node::I32(4)), (MOTION.to_string(), Node::I32(PLAIN))])));
        assert_eq!(pick.get("Phive").and_then(|x| x.get("Placement")).and_then(|x| x.get("ID")), Some(&Node::U64(p)));
        assert!(reveal(&mut y, &[], 1, k, "RandoBrk.x", "Obj_Hammer", 0.25).is_err());
        let hive: &Kind = kind_of("Obj_Kokiri_Beehive_A_01").unwrap();
        reveal(&mut y, &[], 2, hive, "RandoBrk.z", "Obj_Hammer", 0.0).unwrap();
        assert_eq!(vec3(actors(&y).last().unwrap(), "Translate"), Some(crate::pot_slice::twin::seat(hive, [1.0, 2.0, 3.0])));
        assert!(Byml::parse(&y.write().unwrap()).is_ok());
    }

    #[test]
    fn a_pickup_that_cannot_fall_keeps_its_own_motion() {
        let mut y: Byml = file(vec![pot("Obj_Pot_A_01", 1, vec![])]);
        reveal(&mut y, &[], 1, kind_of("Obj_Pot_A_01").unwrap(), "RandoBrk.x", "Obj_Heart_Piece", 0.0).unwrap();
        assert_eq!(actors(&y).last().unwrap().get("Dynamic"), None);
    }

    #[test]
    fn every_pickup_of_the_game_falls_once_its_placement_is_not_soft_fixed_or_is_listed() {
        use crate::pickup_pack::{build::pool_of, closure::chain, kit::falls, pack_of};
        let root: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", root.display());
            return;
        }
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&root).unwrap();
        for a in crate::pot_slice::pickup::PICKUPS.iter().map(|p| p.1) {
            let pool = pool_of(&[crate::sarc::parse(&rf.read_zs(&pack_of(a)).unwrap()).unwrap()]).unwrap();
            let c = chain(&pool, a).unwrap();
            assert_eq!(falls(&pool, &c).unwrap(), !FIXED.contains(&a), "{a}");
            if FIXED.contains(&a) {
                continue;
            }
            let motion: &str = c.comps.get("PlacementMotionRef").unwrap();
            let t: Byml = pool.byml(&crate::pickup_pack::closure::norm(motion).unwrap()).unwrap();
            let table: String = t.root.get("BlackboardTableRef").and_then(|v| v.as_str()).and_then(crate::pickup_pack::closure::norm).unwrap();
            let keys: Byml = pool.byml(&table).unwrap();
            let key: &Node = &keys.root.get("BlackboardParamS32Array").unwrap().as_arr().unwrap()[0];
            assert_eq!(key.get("BBKey").and_then(|v| v.as_str()), Some(MOTION), "{a}");
            assert_eq!((key.get("InitVal"), key.get("IsInstanceParam")), (Some(&Node::I32(1)), Some(&Node::Bool(true))), "{a}");
        }
    }

    #[test]
    fn a_steering_group_runs_its_copy_and_names_the_new_actors_too() {
        let mut y: Byml = file(vec![pot("Obj_Pot_A_01", 1, vec![])]);
        group(&mut y, 30, "M", &[("a".to_string(), 1)]).unwrap();
        assert!(extend(&mut y, 30, "Other", "N", &[]).is_err());
        assert!(extend(&mut y, 31, "M", "N", &[]).is_err());
        extend(&mut y, 30, "M", "N", &[("b".to_string(), 2)]).unwrap();
        assert_eq!(ids(&y, 30), ["a", "b"]);
        assert_eq!(claim(&y, 1), Some(Claim { group: 30, module: "N".to_string(), id: "a".to_string() }));
    }

    #[test]
    fn every_beehive_hangs_over_the_floor_its_pickup_stands_on() {
        use crate::pot_slice::twin::{seat, HIVE, HOLE, LIFT};
        let root: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", root.display());
            return;
        }
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&root).unwrap();
        let near = |t: [f32; 3]| ((t[0] - HOLE[0]).powi(2) + (t[2] - HOLE[2]).powi(2)).sqrt();
        let mut hives: usize = 0;
        for v in ["Child", "Adult", "Adult_Alternative"] {
            let y: Byml = rf.read_byml(&format!("Banc/KakarikoVillage/KakarikoVillage_{v}_Dynamic.bcett.byml.zs")).unwrap();
            let at = |p: &dyn Fn(&str) -> bool| -> Vec<[f32; 3]> { actors(&y).iter().filter(|a| p(gyaml(a))).filter_map(|a| vec3(a, "Translate")).collect() };
            let floor: Vec<[f32; 3]> = at(&|g| g.starts_with("Land_Plant_D_")).into_iter().filter(|t| near(*t) < 5.0 && (t[1] - HOLE[1]).abs() < 3.0).collect();
            assert!(floor.len() >= 3 && floor.iter().all(|t| (t[1] - HOLE[1]).abs() < 0.01), "{v} {floor:?}");
            for h in at(&|g| g == HIVE) {
                hives += 1;
                assert!(near(h) < 5.0 && h[1] > HOLE[1] + 3.0, "{v} {h:?} is not in the hole");
                let s: [f32; 3] = seat(super::super::kind_of(HIVE).unwrap(), h);
                assert!(near(s) < 2.5 && s[1] == HOLE[1] + LIFT, "{v} {s:?}");
            }
        }
        assert_eq!(hives, 21);
    }

    #[test]
    fn groups_stay_sorted_by_hash_and_name_each_twin() {
        let mut y: Byml = file(vec![pot("Obj_Pot_A_01", 1, vec![])]);
        group(&mut y, 30, "M2", &[("b".to_string(), 2)]).unwrap();
        group(&mut y, 10, "M1", &[("a".to_string(), 1), ("c".to_string(), 3)]).unwrap();
        assert!(group(&mut y, 10, "M3", &[]).is_err());
        let gs: &[Node] = y.root.get(GROUPS).unwrap().as_arr().unwrap();
        assert_eq!(gs.iter().map(hash_of).collect::<Vec<_>>(), vec![Some(10), Some(30)]);
        assert_eq!(gs[0].get("Logic").and_then(|v| v.as_str()), Some("M1"));
        let refs: &[Node] = gs[0].get("References").unwrap().as_arr().unwrap();
        assert_eq!(refs[1].get("Id").and_then(|v| v.as_str()), Some("c"));
        assert_eq!(refs[1].get("Reference"), Some(&Node::U64(3)));
        assert!(claimed(&y, 3) && !claimed(&y, 4));
        assert!(Byml::parse(&y.write().unwrap()).is_ok());
    }

    #[test]
    fn extending_a_group_keeps_matching_far_delete_and_simultaneous_groups_in_sync() {
        let mut y: Byml = file(vec![pot("Obj_Pot_A_01", 10, vec![]), pot("Obj_Pot_A_01", 99, vec![])]);
        group(&mut y, 30, "M", &[("a".to_string(), 10), ("z".to_string(), 30)]).unwrap();
        for k in SHARED {
            y.root.set(k, Node::Arr(vec![
                Node::Arr(vec![Node::U64(5), Node::U64(30), Node::U64(50)]),
                Node::Arr(vec![Node::U64(99)]),
            ]));
        }
        extend(&mut y, 30, "M", "N", &[("b".to_string(), 20), ("c".to_string(), 5)]).unwrap();
        for k in SHARED {
            let lists: &[Node] = y.root.get(k).unwrap().as_arr().unwrap();
            let got: Vec<u64> = lists[0].as_arr().unwrap().iter().filter_map(ref_hash).collect();
            assert_eq!(got, vec![5, 20, 30, 50], "{k}");
            let untouched: Vec<u64> = lists[1].as_arr().unwrap().iter().filter_map(ref_hash).collect();
            assert_eq!(untouched, vec![99], "{k}");
        }
    }
}
