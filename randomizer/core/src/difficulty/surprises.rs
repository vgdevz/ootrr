use std::collections::HashMap as Map;

use super::extras::{files, gyaml, own_body, raw, room, tally, EXT, ROOM, SKIP_DIR};
use crate::byml::{Byml, Node};
use crate::error::{Error, Res};
use crate::pickup_pack::sizes;
use crate::placement::hash_of;
use crate::qol::Have;
use crate::rng::Rng;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};
use crate::staging::{Out, BANC_DICT};
use crate::zs;

pub const SALT: &str = "fake-pots";
pub const ONE_IN: u64 = 10;
pub const CHANCE: i32 = 25;
pub const NAMED: u32 = 126134492;
pub const POT_TABLE: &str = "DropTable_ResourceSupply_00";
pub const FOLIAGE_TABLE: &str = "DropTable_Foliage_00";
pub const TABLE_DIR: &str = "Drop/DropSubTable/";
pub const TABLE_EXT: &str = ".game__drop__DropSubTable.bgyml";
pub const FOLIAGE_PACK: &str = "Pack/FoliageDropParam.pack.zs";
pub const POT_PACKS: &str = "Obj_Pot_";
pub const GRASS_PACKS: &str = "Obj_Plant_Grass_A_01";
pub const BUG_GRASS: &str = "Land_kokiri_Plant_A_02_DropFixed_03";
pub const GRASS_HOLDERS: [&str; 1] = ["Obj_Plant_Grass_A_03"];
pub const BUG: &str = "Animal_Insect";
pub const DREAM: &str = "_Dream";
pub const POE: &str = "Enemy_Poe";
pub const SKULLTULA: &str = "Enemy_Skullwalltula";
pub const LITTLE_HANDS: &str = crate::custom_enemies::floormaster_mini::CLASS;
pub const CHANCE_VAR: &str = "OOTRR_SURPRISE_CHANCE";
pub const POT_SURPRISES: [&str; 2] = [POE, LITTLE_HANDS];
pub const GRASS_SURPRISES: [&str; 2] = [SKULLTULA, LITTLE_HANDS];
pub const OWN: u32 = 2;
pub const ACTOR_EXT: &str = ".engine__actor__ActorParam.bgyml";
pub const LIST_DIR: &str = "Drop/DropTable/";
pub const LIST_EXT: &str = ".game__drop__DropTable.bgyml";
pub const PARAM_DIR: &str = "Component/DropParam/";
pub const PARAM_EXT: &str = ".game__component__DropParam.bgyml";
pub const SHARED_PARAM: &str = "Drop_ResourceSupply_00";
pub const SUBS: &str = "SubTableList";
pub const LISTS: &str = "DropTableResourceList";

pub struct Kind {
    pub own: &'static str,
    pub actor: &'static str,
    pub first_pack: &'static str,
    pub actors: &'static [&'static str],
}

pub const POT: Kind = Kind { own: "OotrrPotSurprise", actor: "Obj_Pot_A_01", first_pack: "Pack/Actor/Obj_Pot_A_01.pack.zs", actors: &POT_SURPRISES };
pub const GRASS: Kind = Kind { own: "OotrrGrassSurprise", actor: "Obj_Plant_Grass_A_01", first_pack: "Pack/Actor/Obj_Plant_Grass_A_01.pack.zs", actors: &GRASS_SURPRISES };
pub const NO_TABLE: &str = "None";
pub const DROP_TABLE_KEY: &str = "Drop__DropTable";
pub const DROP_ACTOR_KEY: &str = "Drop__DropActor";
pub const SHOPS: [&str; 6] = ["Shop", "Bazaar", "Shooting", "Bowling", "Mask", "Treasure"];
pub const PLAIN_POT: &str = "Enemy_FlyingPot";
pub const POTS: [(&str, &str); 8] = [
    ("Obj_Pot_A_01", PLAIN_POT),
    ("Obj_Pot_A_02", PLAIN_POT),
    ("Obj_Pot_A_03", PLAIN_POT),
    ("Obj_Pot_A_04", "Enemy_FlyingPot_IceCavern"),
    ("Obj_Pot_A_05", "Enemy_FlyingPot_SpiritTemple"),
    ("Obj_Pot_A_06", PLAIN_POT),
    ("Obj_Pot_A_07", "Enemy_FlyingPot_ShadowTemple"),
    ("Obj_Pot_A_08", PLAIN_POT),
];
pub const POT_KEYS: [&str; 8] = ["Dynamic", "Gyaml", "Hash", "IsPhysicsStable", "Phive", "Rotate", "SRTHash", "Translate"];
pub const RESETTER: &str = "SupplyItemResetSystemActor";
pub const GROUPS: [&str; 2] = ["FarDeleteGroups", "SimultaneousGroups"];
pub const NOTE: &str = "About 25 times in 100, cutting grass or breaking an ordinary pot lets out an enemy instead of the usual drop: a Poe or a small crawling hand from a pot, a Skulltula or a small hand from grass. A pot the game placed empty stays empty, and a pot that holds an item (a shuffled one, a key, a rupee) always gives its item and never an enemy. About 1 in 10 plain pots are flying pots in disguise (never pots that hold a key, a fairy, an item or a set drop, nor any in the first room of a dungeon). Experimental, untested in the game.";

pub fn share(i: usize, n: usize) -> i32 {
    let over: Option<i32> = std::env::var(CHANCE_VAR).ok().and_then(|v| v.parse::<i32>().ok()).filter(|v| (1..=20).contains(v));
    let n: i32 = n.max(1) as i32;
    over.unwrap_or(CHANCE / n + i32::from((i as i32) < CHANCE % n))
}

pub fn named(actor: &str, c: i32) -> Node {
    Node::Map(vec![
        ("BadLuckValueRate".to_string(), Node::F32(1.0)),
        ("DropActorName".to_string(), Node::Str(format!("Work/Actor/{actor}.engine__actor__ActorParam.gyml"))),
        ("DropCreateCount".to_string(), Node::U32(1)),
        ("DropProbability".to_string(), Node::I32(c)),
        ("IsReplace".to_string(), Node::Bool(true)),
        ("MostDepletedResource".to_string(), Node::Arr(Vec::new())),
        ("Type".to_string(), Node::U32(NAMED)),
    ])
}

fn odds(n: &Node) -> i32 {
    match n.get("DropProbability") {
        Some(Node::I32(v)) => *v,
        _ => 0,
    }
}

pub fn surprise(raw: &[u8], actor: &str, c: i32) -> Res<Option<Vec<u8>>> {
    let mut y: Byml = Byml::parse(raw)?;
    let Some(items) = y.root.get_mut("Items").and_then(|x| x.as_arr_mut()) else {
        return Ok(None);
    };
    let want: String = format!("Work/Actor/{actor}.engine__actor__ActorParam.gyml");
    if items.iter().any(|i| i.get("DropActorName").and_then(|x| x.as_str()) == Some(want.as_str())) {
        return Ok(None);
    }
    let total: i32 = items.iter().map(odds).sum();
    if total >= 100 {
        let mut best: Option<usize> = None;
        for (i, it) in items.iter().enumerate() {
            if odds(it) >= c.max(2) && best.is_none_or(|b| odds(it) > odds(&items[b])) {
                best = Some(i);
            }
        }
        if let Some(b) = best {
            let v: i32 = odds(&items[b]) - c;
            items[b].set("DropProbability", Node::I32(v));
        }
    }
    items.insert(0, named(actor, c));
    Ok(Some(y.write()?))
}

pub fn kind(path: &str) -> Option<&'static Kind> {
    let name: &str = path.strip_prefix("Pack/Actor/")?.strip_suffix(".pack.zs")?;
    if name.starts_with(POT_PACKS) {
        Some(&POT)
    } else if name.starts_with(GRASS_PACKS) || GRASS_HOLDERS.contains(&name) {
        Some(&GRASS)
    } else {
        None
    }
}

pub fn target(path: &str) -> Option<(&'static str, &'static [&'static str])> {
    if path == FOLIAGE_PACK {
        return Some((FOLIAGE_TABLE, &GRASS_SURPRISES));
    }
    let name: &str = path.strip_prefix("Pack/Actor/")?.strip_suffix(".pack.zs")?;
    if name.contains(DREAM) {
        None
    } else if name == BUG_GRASS {
        Some((BUG_GRASS, &GRASS_SURPRISES))
    } else {
        None
    }
}

pub fn work(path: &str) -> String {
    let stem: &str = path.strip_suffix(".bgyml").unwrap_or(path);
    format!("Work/{stem}.gyml")
}

fn swap(raw: &[u8], key: &str, from: &str, to: &str) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let list: &mut Vec<Node> = y.root.get_mut(key).and_then(|x| x.as_arr_mut()).ok_or(Error::Format("surprises: a drop list is missing"))?;
    let at: usize = list.iter().position(|n| n.as_str() == Some(from)).ok_or(Error::Format("surprises: the drop list does not name the shared table"))?;
    list[at] = Node::Str(to.to_string());
    y.write()
}

pub fn names(k: &Kind) -> [String; 6] {
    [
        format!("{TABLE_DIR}{POT_TABLE}{TABLE_EXT}"),
        format!("{LIST_DIR}{POT_TABLE}{LIST_EXT}"),
        format!("{PARAM_DIR}{SHARED_PARAM}{PARAM_EXT}"),
        format!("{TABLE_DIR}{}{TABLE_EXT}", k.own),
        format!("{LIST_DIR}{}{LIST_EXT}", k.own),
        format!("{PARAM_DIR}{}{PARAM_EXT}", k.own),
    ]
}

pub fn kind_files(es: &[Entry], src: &[Entry], k: &Kind) -> Res<Option<Vec<(String, Vec<u8>)>>> {
    let actor: String = format!("Actor/{}{ACTOR_EXT}", k.actor);
    let Some(a) = sarc::get(es, &actor) else {
        return Ok(None);
    };
    let [table, list, param, own_table, own_list, own_param]: [String; 6] = names(k);
    if sarc::get(es, &own_table).is_some() {
        return Ok(None);
    }
    let get = |n: &str| -> Res<&Entry> { sarc::get(src, n).ok_or(Error::Format("surprises: a pack lacks a vanilla drop file")) };
    let shared: String = format!("?{param}");
    let mut y: Byml = Byml::parse(&a.data)?;
    let Some(c) = y.root.get_mut("Components") else {
        return Ok(None);
    };
    if c.get("DropRef").and_then(|x| x.as_str()) != Some(shared.as_str()) {
        return Ok(None);
    }
    c.set("DropRef", Node::Str(format!("?{own_param}")));
    let t: Vec<u8> = with_surprises(&get(&table)?.data, k.actors)?;
    let p: Vec<u8> = swap(&get(&param)?.data, LISTS, &work(&list), &work(&own_list))?;
    let mut out: Vec<(String, Vec<u8>)> = vec![(actor, y.write()?)];
    let more: Vec<(String, Vec<u8>)> = vec![(own_list, swap(&get(&list)?.data, SUBS, &work(&table), &work(&own_table))?), (own_table, t)];
    out.push((own_param, p));
    out.extend(more);
    Ok(Some(out))
}

pub fn with_surprises(raw: &[u8], actors: &[&str]) -> Res<Vec<u8>> {
    let mut t: Vec<u8> = raw.to_vec();
    for (i, e) in actors.iter().enumerate() {
        if let Some(d) = surprise(&t, e, share(i, actors.len()))? {
            t = d;
        }
    }
    Ok(t)
}

pub fn keep_vanilla(es: &mut [Entry], name: &str) -> Res<bool> {
    let actor: String = format!("Actor/{name}{ACTOR_EXT}");
    let Some(e) = es.iter_mut().find(|e| e.name == actor) else {
        return Err(Error::Msg(format!("surprises: {name} has no actor file of its own")));
    };
    let mut y: Byml = Byml::parse(&e.data)?;
    let c: &mut Node = y.root.get_mut("Components").ok_or(Error::Format("surprises: a dream pot has no component list"))?;
    if c.get("DropRef").is_some() {
        return Ok(false);
    }
    c.set("DropRef", Node::Str(format!("?{PARAM_DIR}{SHARED_PARAM}{PARAM_EXT}")));
    e.data = y.write()?;
    Ok(true)
}

pub fn kind_pack(es: &mut Vec<Entry>, src: &[Entry], k: &Kind) -> Res<bool> {
    let Some(files) = kind_files(es, src, k)? else {
        return Ok(false);
    };
    for (n, d) in files {
        sarc::set(es, &n, d);
    }
    Ok(true)
}

pub fn size(rf: &mut Romfs, t: &mut Rst) -> Res<()> {
    for k in [&POT, &GRASS] {
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(k.first_pack)?)?;
        let Some(new) = kind_files(&es, &es, k)? else {
            continue;
        };
        let names: [String; 6] = names(k);
        let peers: Vec<(String, usize)> = names[..3].iter().filter_map(|n| sarc::get(&es, n)).map(|e| (e.name.clone(), e.data.len())).collect();
        for (name, data) in &new[1..] {
            let n: u32 = sizes::file_size(t, &peers, name, data.len())?;
            t.set_size(name, n)?;
        }
    }
    Ok(())
}

pub fn edit_pack(es: &mut [Entry], table: &str, actors: &[&str]) -> Res<bool> {
    let file: String = format!("{TABLE_DIR}{table}{TABLE_EXT}");
    let Some(e) = es.iter_mut().find(|e| e.name == file) else {
        return Ok(false);
    };
    let mut changed: bool = false;
    for (i, actor) in actors.iter().enumerate() {
        if let Some(d) = surprise(&e.data, actor, share(i, actors.len()))? {
            e.data = d;
            changed = true;
        }
    }
    Ok(changed)
}

pub fn drop_packs(rf: &Romfs) -> Res<Vec<String>> {
    let mut out: Vec<String> = rf.list("Pack/Actor")?.into_iter().filter(|p| target(p).is_some() || kind(p).is_some()).collect();
    out.push(FOLIAGE_PACK.to_string());
    out.sort();
    Ok(out)
}

fn source(rf: &mut Romfs, have: Have, k: &Kind) -> Res<Vec<Entry>> {
    let z: Vec<u8> = match have(k.first_pack) {
        Some(b) => b,
        None => rf.read(k.first_pack)?,
    };
    sarc::parse(&rf.zs.decompress(&z)?)
}

pub fn drops(rf: &mut Romfs, have: Have) -> Res<Vec<Out>> {
    let mut outs: Vec<Out> = Vec::new();
    let pots: Vec<Entry> = source(rf, have, &POT)?;
    let grass: Vec<Entry> = source(rf, have, &GRASS)?;
    for f in drop_packs(rf)? {
        let z: Vec<u8> = match have(&f) {
            Some(b) => b,
            None => rf.read(&f)?,
        };
        let id: Option<u32> = zs::dict_of(&z);
        let b: Vec<u8> = rf.zs.decompress(&z)?;
        let mut es: Vec<Entry> = sarc::parse(&b)?;
        let mut changed: bool = false;
        if let Some((table, actors)) = target(&f) {
            changed |= edit_pack(&mut es, table, actors)?;
        }
        if let Some(k) = kind(&f) {
            changed |= kind_pack(&mut es, if k.own == POT.own { &pots } else { &grass }, k)?;
        }
        if let Some(name) = f.strip_prefix("Pack/Actor/").and_then(|n| n.strip_suffix(".pack.zs")).filter(|n| n.contains(DREAM) && kind(&f).is_some()) {
            changed |= keep_vanilla(&mut es, name)?;
        }
        if changed {
            let out: Vec<u8> = sarc::write(&es)?;
            outs.push(Out { path: f, old: b.len(), new: out.len(), z: zs::compress_raw(&out, id)? });
        }
    }
    Ok(outs)
}

pub fn flying(g: &str) -> Option<&'static str> {
    POTS.iter().find(|p| p.0 == g).map(|p| p.1)
}

fn only_room(a: &Node) -> bool {
    match a.get("Dynamic") {
        None => true,
        Some(Node::Map(m)) => m.iter().all(|e| e.0 == ROOM),
        Some(_) => false,
    }
}

pub fn dst(l: &Node) -> Option<u64> {
    match l.get("Dst") {
        Some(Node::U64(x)) => Some(*x),
        Some(Node::I64(x)) => Some(*x as u64),
        _ => None,
    }
}

pub fn groups(root: &Node) -> Map<u64, u32> {
    let mut out: Map<u64, u32> = Map::new();
    for k in GROUPS {
        if let Some(n) = root.get(k) {
            tally(n, &mut out);
        }
    }
    let list: &[Node] = root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]);
    for a in list.iter().filter(|a| gyaml(a) == RESETTER) {
        for h in a.get("Links").and_then(|l| l.as_arr()).unwrap_or(&[]).iter().filter_map(dst) {
            *out.entry(h).or_insert(0) += 1;
        }
    }
    out
}

pub fn fake_ok(a: &Node, seen: &Map<u64, u32>, grouped: &Map<u64, u32>) -> bool {
    let Some(h) = hash_of(a) else {
        return false;
    };
    let Node::Map(m) = a else {
        return false;
    };
    flying(gyaml(a)).is_some()
        && m.iter().all(|e| POT_KEYS.contains(&e.0.as_str()))
        && only_room(a)
        && own_body(a, h)
        && seen.get(&h).copied().unwrap_or(0).saturating_sub(grouped.get(&h).copied().unwrap_or(0)) == OWN
}

pub fn first_room(list: &[Node]) -> Option<i32> {
    list.iter().filter_map(room).min()
}

pub fn fake(y: &mut Byml, rng: &mut Rng, one_in: u64) -> usize {
    let mut seen: Map<u64, u32> = Map::new();
    tally(&y.root, &mut seen);
    let grouped: Map<u64, u32> = groups(&y.root);
    let Some(list) = y.root.get_mut("Actors").and_then(|l| l.as_arr_mut()) else {
        return 0;
    };
    let first: Option<i32> = first_room(list);
    let mut gone: Vec<u64> = Vec::new();
    for a in list.iter_mut() {
        if !fake_ok(a, &seen, &grouped) || (first.is_some() && room(a) == first) {
            continue;
        }
        if rng.below(one_in) != 0 {
            continue;
        }
        let Some(to) = flying(gyaml(a)) else {
            continue;
        };
        a.set("Gyaml", Node::Str(to.to_string()));
        a.remove("IsPhysicsStable");
        gone.extend(hash_of(a));
    }
    for a in list.iter_mut().filter(|a| gyaml(a) == RESETTER) {
        if let Some(links) = a.get_mut("Links").and_then(|l| l.as_arr_mut()) {
            links.retain(|l| !dst(l).is_some_and(|h| gone.contains(&h)));
        }
    }
    gone.len()
}

pub fn unfix(y: &mut Byml) -> usize {
    let Some(list) = y.root.get_mut("Actors").and_then(|l| l.as_arr_mut()) else {
        return 0;
    };
    let mut n: usize = 0;
    for a in list.iter_mut().filter(|a| gyaml(a) == BUG_GRASS) {
        let Some(Node::Map(d)) = a.get_mut("Dynamic") else {
            continue;
        };
        let before: usize = d.len();
        d.retain(|e| !(e.0 == "Drop__DropActor" && e.1.as_str() == Some(BUG)));
        if d.len() < before {
            n += 1;
        }
        if d.is_empty() {
            a.remove("Dynamic");
        }
    }
    n
}

pub fn skipped(f: &str) -> bool {
    f.starts_with(SKIP_DIR) || !f.ends_with(EXT) || SHOPS.iter().any(|s| f.contains(s))
}

pub fn pots(rf: &mut Romfs, have: Have, seed: &str) -> Res<Vec<Out>> {
    let mut outs: Vec<Out> = Vec::new();
    for f in files(rf)? {
        if skipped(&f) {
            continue;
        }
        let (b, id): (Vec<u8>, Option<u32>) = raw(rf, have, &f)?;
        let mut y: Byml = Byml::parse(&b)?;
        let mut rng: Rng = Rng::from_text(&format!("{seed}|{SALT}|{f}"));
        if fake(&mut y, &mut rng, ONE_IN) + unfix(&mut y) == 0 {
            continue;
        }
        let new: Vec<u8> = y.write()?;
        outs.push(Out { path: f, old: b.len(), new: new.len(), z: zs::compress_raw(&new, Some(id.unwrap_or(BANC_DICT)))? });
    }
    Ok(outs)
}

pub fn stage(rf: &mut Romfs, have: Have, seed: &str) -> Res<Vec<Out>> {
    let mut outs: Vec<Out> = drops(rf, have)?;
    outs.extend(pots(rf, have, seed)?);
    Ok(outs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(actor: &str, t: u32, p: i32) -> Node {
        let a: String = if actor.is_empty() { String::new() } else { format!("Work/Actor/{actor}.engine__actor__ActorParam.gyml") };
        Node::Map(vec![
            ("BadLuckValueRate".to_string(), Node::F32(1.0)),
            ("DropActorName".to_string(), Node::Str(a)),
            ("DropCreateCount".to_string(), Node::U32(1)),
            ("DropProbability".to_string(), Node::I32(p)),
            ("IsReplace".to_string(), Node::Bool(true)),
            ("MostDepletedResource".to_string(), Node::Arr(Vec::new())),
            ("Type".to_string(), Node::U32(t)),
        ])
    }

    fn table(items: Vec<Node>) -> Vec<u8> {
        Byml { root: Node::Map(vec![("Items".to_string(), Node::Arr(items))]), version: 7, big: false }.write().unwrap()
    }

    fn read(raw: &[u8]) -> Vec<(String, i32)> {
        let y: Byml = Byml::parse(raw).unwrap();
        y.root.get("Items").unwrap().as_arr().unwrap().iter().map(|i| (i.get("DropActorName").and_then(|x| x.as_str()).unwrap_or("").to_string(), odds(i))).collect()
    }

    const HEART: u32 = 1872319531;
    const MAGIC: u32 = 832898412;
    const SHOTS: u32 = 1113099761;

    const MOST: i32 = 13;
    const FEW: i32 = 12;

    fn pot_table() -> Vec<u8> {
        table(vec![item("", HEART, 20), item("", MAGIC, 20), item("", SHOTS, 20), item("", 2211636230, 20), item("", 3237216321, 20), item("", 4192551701, 0)])
    }

    fn both(raw: &[u8]) -> Vec<u8> {
        let mut out: Vec<u8> = raw.to_vec();
        for (i, a) in POT_SURPRISES.iter().enumerate() {
            if let Some(d) = surprise(&out, a, share(i, POT_SURPRISES.len())).unwrap() {
                out = d;
            }
        }
        out
    }

    #[test]
    fn two_surprises_share_the_chance_and_the_total_stays_one_hundred() {
        let out: Vec<u8> = both(&pot_table());
        let rows: Vec<(String, i32)> = read(&out);
        assert_eq!(rows.len(), 8);
        assert_eq!(rows.iter().map(|r| r.1).sum::<i32>(), 100);
        assert_eq!((rows[0].1, rows[1].1), (FEW, MOST));
        assert_eq!(rows[0].1 + rows[1].1, CHANCE);
        assert_eq!(both(&out), out, "a second pass changes nothing");
    }

    #[test]
    fn a_full_table_gives_the_enemy_its_share_and_stays_at_one_hundred() {
        let raw: Vec<u8> = pot_table();
        let out: Vec<u8> = surprise(&raw, POE, MOST).unwrap().unwrap();
        let rows: Vec<(String, i32)> = read(&out);
        assert_eq!(rows.len(), 7);
        assert_eq!(rows[0], ("Work/Actor/Enemy_Poe.engine__actor__ActorParam.gyml".to_string(), MOST));
        assert_eq!(rows.iter().map(|r| r.1).sum::<i32>(), 100);
        assert_eq!(rows[1].1, 20 - MOST);
        assert!(surprise(&out, POE, MOST).unwrap().is_none(), "a second pass changes nothing");
        let y: Byml = Byml::parse(&out).unwrap();
        let first: &Node = &y.root.get("Items").unwrap().as_arr().unwrap()[0];
        assert_eq!(first.get("Type"), Some(&Node::U32(NAMED)));
        assert_eq!(first, &named(POE, MOST));
    }

    #[test]
    fn a_table_short_of_one_hundred_only_gains_the_entry() {
        let raw: Vec<u8> = table(vec![item("", HEART, 0), item("", MAGIC, 20), item("", SHOTS, 0)]);
        let rows: Vec<(String, i32)> = read(&surprise(&raw, SKULLTULA, MOST).unwrap().unwrap());
        assert_eq!(rows.iter().map(|r| r.1).collect::<Vec<i32>>(), vec![MOST, 0, 20, 0]);
    }

    #[test]
    fn it_composes_with_the_heart_and_ammo_cuts_in_either_order() {
        let cut: super::super::drops::Cut = super::super::drops::Cut { hearts: true, ammo: true };
        let raw: Vec<u8> = pot_table();
        let a: Vec<u8> = both(&super::super::drops::edit(&raw, cut).unwrap().unwrap());
        let b: Vec<u8> = super::super::drops::edit(&both(&raw), cut).unwrap().unwrap();
        for out in [&a, &b] {
            let rows: Vec<(String, i32)> = read(out);
            assert_eq!((rows[0].1, rows[1].1), (FEW, MOST));
            assert!(rows[0].0.contains(LITTLE_HANDS) && rows[1].0.contains("Enemy_Poe"));
            assert!(surprise(out, POE, MOST).unwrap().is_none() && surprise(out, LITTLE_HANDS, FEW).unwrap().is_none());
            assert_eq!(rows.iter().filter(|r| r.0.is_empty() && r.1 > 0).count(), 1, "only magic is left");
        }
    }

    #[test]
    fn each_source_names_its_own_enemies() {
        assert_eq!(kind("Pack/Actor/Obj_Pot_A_01.pack.zs").map(|k| k.own), Some(POT.own));
        assert_eq!(kind("Pack/Actor/Obj_Pot_A_08_Respawn.pack.zs").map(|k| k.actors), Some(&POT_SURPRISES[..]));
        assert_eq!(kind("Pack/Actor/Obj_Plant_Grass_A_01.pack.zs").map(|k| k.actors), Some(&GRASS_SURPRISES[..]));
        assert!(target("Pack/Actor/Obj_Pot_A_01.pack.zs").is_none() && target("Pack/Actor/Obj_Plant_Grass_A_01.pack.zs").is_none());
        assert_eq!(target(FOLIAGE_PACK), Some((FOLIAGE_TABLE, &GRASS_SURPRISES[..])));
        assert_eq!(target("Pack/Actor/Land_kokiri_Plant_A_02_DropFixed_03.pack.zs"), Some((BUG_GRASS, &GRASS_SURPRISES[..])));
        assert_eq!(kind("Pack/Actor/Obj_Pot_A_03_Dream.pack.zs").map(|k| k.own), Some(POT.own));
        assert_eq!(kind("Pack/Actor/Obj_Plant_Grass_A_03.pack.zs").map(|k| k.own), Some(GRASS.own));
        assert!(target("Pack/Actor/Obj_Pot_A_03_Dream.pack.zs").is_none());
        for p in ["Pack/Actor/Obj_Plant_Grass_A_04.pack.zs", "Pack/Actor/Obj_BrokenBox_A_01.pack.zs", "Pack/Actor/Enemy_Poe.pack.zs", "Pack/Actor/Obj_Pot_A_01.txt"] {
            assert!(target(p).is_none() && kind(p).is_none(), "{p}");
        }
    }

    #[test]
    fn a_kind_gets_its_own_files_and_the_shared_ones_stay_vanilla() {
        let shared: String = format!("?{PARAM_DIR}{SHARED_PARAM}{PARAM_EXT}");
        let actor: Vec<u8> = Byml { root: Node::Map(vec![("Components".to_string(), Node::Map(vec![("DropRef".to_string(), Node::Str(shared))]))]), version: 7, big: false }.write().unwrap();
        let list = |sub: &str| -> Vec<u8> { Byml { root: Node::Map(vec![(SUBS.to_string(), Node::Arr(vec![Node::Str(work(&format!("{TABLE_DIR}{sub}{TABLE_EXT}")))]))]), version: 7, big: false }.write().unwrap() };
        let param: Vec<u8> = Byml { root: Node::Map(vec![(LISTS.to_string(), Node::Arr(vec![Node::Str(work(&format!("{LIST_DIR}{POT_TABLE}{LIST_EXT}"))), Node::Str("other".to_string())]))]), version: 7, big: false }.write().unwrap();
        let n: [String; 6] = names(&POT);
        let mut es: Vec<Entry> = vec![
            Entry { name: format!("Actor/{}{ACTOR_EXT}", POT.actor), data: actor },
            Entry { name: n[0].clone(), data: pot_table() },
            Entry { name: n[1].clone(), data: list(POT_TABLE) },
            Entry { name: n[2].clone(), data: param },
        ];
        let vanilla: Vec<Entry> = es.clone();
        let src: Vec<Entry> = es.clone();
        assert!(kind_pack(&mut es, &src, &POT).unwrap());
        for v in &vanilla[1..] {
            assert_eq!(sarc::get(&es, &v.name).map(|e| &e.data), Some(&v.data), "{} stays vanilla", v.name);
        }
        let rows: Vec<(String, i32)> = read(&sarc::get(&es, &n[3]).unwrap().data);
        assert!(POT_SURPRISES.iter().enumerate().all(|(i, a)| rows.iter().any(|r| r.0.contains(a) && r.1 == share(i, POT_SURPRISES.len()))));
        assert_eq!(rows.iter().map(|r| r.1).sum::<i32>(), 100);
        let l: String = format!("{:?}", Byml::parse(&sarc::get(&es, &n[4]).unwrap().data).unwrap().root);
        assert!(l.contains(&work(&n[3])) && !l.contains(POT_TABLE));
        let p: String = format!("{:?}", Byml::parse(&sarc::get(&es, &n[5]).unwrap().data).unwrap().root);
        assert!(p.contains(&work(&n[4])) && p.contains("other") && !p.contains(POT_TABLE));
        let a: String = format!("{:?}", Byml::parse(&sarc::get(&es, &format!("Actor/{}{ACTOR_EXT}", POT.actor)).unwrap().data).unwrap().root);
        assert!(a.contains(&format!("?{}", n[5])) && !a.contains(SHARED_PARAM));
        assert!(!kind_pack(&mut es, &src, &POT).unwrap(), "a second pass changes nothing");
    }

    #[test]
    fn only_the_named_table_of_a_pack_is_edited() {
        let mut es: Vec<Entry> = vec![
            Entry { name: format!("{TABLE_DIR}{POT_TABLE}{TABLE_EXT}"), data: pot_table() },
            Entry { name: format!("{TABLE_DIR}DropTable_Obj_Heart{TABLE_EXT}"), data: table(vec![item("", HEART, 100)]) },
        ];
        let heart: Vec<u8> = es[1].data.clone();
        assert!(edit_pack(&mut es, POT_TABLE, &POT_SURPRISES).unwrap());
        assert_eq!(es[1].data, heart);
        assert!(!edit_pack(&mut es, POT_TABLE, &POT_SURPRISES).unwrap());
        assert!(!edit_pack(&mut es, FOLIAGE_TABLE, &POT_SURPRISES).unwrap());
    }

    fn actor(g: &str, h: u64, dynamic: Option<Node>, extra: Vec<(&str, Node)>) -> Node {
        let mut m: Vec<(String, Node)> = Vec::new();
        if let Some(d) = dynamic {
            m.push(("Dynamic".to_string(), d));
        }
        m.push(("Gyaml".to_string(), Node::Str(g.to_string())));
        m.push(("Hash".to_string(), Node::U64(h)));
        m.push(("IsPhysicsStable".to_string(), Node::Bool(true)));
        for (k, v) in extra {
            m.push((k.to_string(), v));
        }
        m.push(("Phive".to_string(), Node::Map(vec![("Placement".to_string(), Node::Map(vec![("ID".to_string(), Node::U64(h))]))])));
        m.push(("SRTHash".to_string(), Node::U32(h as u32)));
        m.push(("Translate".to_string(), Node::Arr(vec![Node::F32(1.0), Node::F32(2.0), Node::F32(3.0)])));
        Node::Map(m)
    }

    fn rooms(r: i32) -> Node {
        Node::Map(vec![(ROOM.to_string(), Node::I32(r))])
    }

    fn scene(actors: Vec<Node>, groups: Vec<u64>) -> Byml {
        let g: Node = Node::Arr(vec![Node::Map(vec![("References".to_string(), Node::Arr(groups.into_iter().map(|h| Node::Map(vec![("Reference".to_string(), Node::U64(h))])).collect()))])]);
        Byml { root: Node::Map(vec![("Actors".to_string(), Node::Arr(actors)), ("FarDeleteGroups".to_string(), g)]), version: 7, big: false }
    }

    fn kinds(y: &Byml) -> Vec<String> {
        y.root.get("Actors").unwrap().as_arr().unwrap().iter().map(|a| gyaml(a).to_string()).collect()
    }

    const A: u64 = 0x1_0000_0001;
    const B: u64 = 0x1_0000_0002;
    const C: u64 = 0x1_0000_0003;
    const D: u64 = 0x1_0000_0004;
    const E: u64 = 0x1_0000_0005;
    const F: u64 = 0x1_0000_0006;
    const G: u64 = 0x1_0000_0007;
    const R: u64 = 0x1_0000_0008;

    fn link(d: u64) -> Node {
        Node::Map(vec![("Dst".to_string(), Node::U64(d)), ("Gyaml".to_string(), Node::Str("Reference".to_string())), ("Name".to_string(), Node::Str("Reference".to_string())), ("Src".to_string(), Node::U64(R))])
    }

    fn sample() -> Byml {
        let table: Node = Node::Map(vec![("Drop__DropTable".to_string(), Node::Str("DropTable_Obj_Heart".to_string()))]);
        let item: Node = Node::Map(vec![("Drop__DropActor".to_string(), Node::Str("Item_Dungeon_SmallKey".to_string()))]);
        let reset: Node = Node::Map(vec![("Gyaml".to_string(), Node::Str(RESETTER.to_string())), ("Hash".to_string(), Node::U64(R)), ("Links".to_string(), Node::Arr(vec![link(G), link(F)])), ("Phive".to_string(), Node::Map(vec![("Placement".to_string(), Node::Map(vec![("ID".to_string(), Node::U64(R))]))])), ("SRTHash".to_string(), Node::U32(1))]);
        scene(
            vec![
                actor("Obj_Pot_A_01", A, None, vec![]),
                actor("Obj_Pot_A_04", B, Some(rooms(3)), vec![]),
                actor("Obj_Pot_A_05", C, Some(rooms(0)), vec![]),
                actor("Obj_Pot_A_01", D, Some(item), vec![]),
                actor("Obj_Pot_A_01", E, Some(table), vec![]),
                actor("Obj_Pot_A_08", F, None, vec![("Links", Node::Arr(vec![link(A)]))]),
                actor("Obj_Pot_A_07", G, Some(rooms(2)), vec![]),
                actor("Obj_Gerudo_HorsebackArcheryPot_A_01", 0x1_0000_0009, None, vec![]),
                reset,
            ],
            vec![B, G],
        )
    }

    #[test]
    fn only_plain_pots_are_candidates() {
        let y: Byml = sample();
        let mut seen: Map<u64, u32> = Map::new();
        tally(&y.root, &mut seen);
        let g: Map<u64, u32> = groups(&y.root);
        let list: &[Node] = y.root.get("Actors").unwrap().as_arr().unwrap();
        let ok: Vec<bool> = list.iter().map(|a| fake_ok(a, &seen, &g)).collect();
        assert_eq!(ok, vec![false, true, true, false, false, false, true, false, false]);
        assert_eq!(first_room(list), Some(0));
    }

    #[test]
    fn plain_pots_outside_the_first_room_become_their_matching_flying_pot() {
        let mut y: Byml = sample();
        let mut rng: Rng = Rng::from_text("seed");
        assert_eq!(fake(&mut y, &mut rng, 1), 2);
        assert_eq!(kinds(&y), vec!["Obj_Pot_A_01", "Enemy_FlyingPot_IceCavern", "Obj_Pot_A_05", "Obj_Pot_A_01", "Obj_Pot_A_01", "Obj_Pot_A_08", "Enemy_FlyingPot_ShadowTemple", "Obj_Gerudo_HorsebackArcheryPot_A_01", RESETTER]);
        let list: &[Node] = y.root.get("Actors").unwrap().as_arr().unwrap();
        assert!(list[1].get("IsPhysicsStable").is_none() && list[6].get("IsPhysicsStable").is_none());
        assert_eq!(list[3].get("IsPhysicsStable"), Some(&Node::Bool(true)));
        let links: Vec<u64> = list[8].get("Links").unwrap().as_arr().unwrap().iter().filter_map(dst).collect();
        assert_eq!(links, vec![F], "the reset actor forgets the pot that left");
        assert_eq!(Byml::parse(&y.write().unwrap()).unwrap(), y);
    }

    #[test]
    fn a_pot_with_a_link_of_its_own_or_one_pointing_at_it_is_not_fake() {
        let mut rng: Rng = Rng::from_text("x");
        let mut z: Byml = scene(vec![actor("Obj_Pot_A_03", A, None, vec![]), actor("Obj_Pot_A_03", B, None, vec![("Links", Node::Arr(vec![link(0x9_0000_0000)]))]), actor("Obj_Pot_A_03", C, None, vec![]), actor("Obj_Pot_A_03", D, None, vec![("Links", Node::Arr(vec![link(C)]))])], vec![]);
        assert_eq!(fake(&mut z, &mut rng, 1), 1);
        assert_eq!(kinds(&z), vec![PLAIN_POT, "Obj_Pot_A_03", "Obj_Pot_A_03", "Obj_Pot_A_03"]);
    }

    #[test]
    fn the_dice_are_seeded_and_about_one_in_ten() {
        let make = || -> Byml {
            let acts: Vec<Node> = (0..400u64).map(|i| actor("Obj_Pot_A_01", 0x2_0000_0000 + i, None, vec![])).collect();
            scene(acts, Vec::new())
        };
        let run = |s: &str| -> Vec<String> {
            let mut y: Byml = make();
            let mut rng: Rng = Rng::from_text(s);
            fake(&mut y, &mut rng, ONE_IN);
            kinds(&y)
        };
        let a: Vec<String> = run("one");
        assert_eq!(a, run("one"));
        assert_ne!(a, run("two"));
        let n: usize = a.iter().filter(|k| *k == PLAIN_POT).count();
        assert!((20..=60).contains(&n), "{n} of 400");
        assert_eq!(ONE_IN, 10);
    }

    #[test]
    fn shops_minigames_and_the_dream_world_are_skipped() {
        assert!(skipped("Banc/DreamWorld/X_Static.bcett.byml.zs"));
        assert!(skipped("Banc/Market/Market_Child_Static.bcett.byml.zs.bak"));
        assert!(skipped("Banc/ShootingGallery/ShootingGallery_Static.bcett.byml.zs"));
        assert!(!skipped("Banc/HyruleField/HyruleField_Child_Dynamic.bcett.byml.zs"));
    }

    #[test]
    fn the_bug_grass_loses_its_fixed_insect_key_and_only_that() {
        let bugs: Node = Node::Map(vec![("Drop__DropActor".to_string(), Node::Str(BUG.to_string()))]);
        let kept: Node = Node::Map(vec![("Drop__DropActor".to_string(), Node::Str("Obj_Rupee_Green".to_string()))]);
        let mut y: Byml = scene(vec![actor(BUG_GRASS, 1, Some(bugs.clone()), vec![]), actor(BUG_GRASS, 2, Some(kept.clone()), vec![]), actor("Obj_Pot_A_01", 3, Some(bugs), vec![])], vec![]);
        assert_eq!(unfix(&mut y), 1);
        let list: &[Node] = y.root.get("Actors").unwrap().as_arr().unwrap();
        assert!(list[0].get("Dynamic").is_none());
        assert_eq!(list[1].get("Dynamic"), Some(&kept));
        assert!(list[2].get("Dynamic").is_some());
        assert_eq!(unfix(&mut y), 0);
    }

    #[test]
    fn the_surprise_chance_is_the_one_the_note_states_and_is_shared_out_whole() {
        assert_eq!((share(0, 2), share(1, 2)), (MOST, FEW));
        assert_eq!(MOST + FEW, CHANCE);
        assert_eq!((0..3).map(|i| share(i, 3)).sum::<i32>(), CHANCE);
        assert!(NOTE.contains(&format!("{CHANCE} times in 100")), "{NOTE}");
        let tip: String = crate::settings::schema().get(super::super::MORE).unwrap().tip.clone();
        assert!(tip.contains(&format!("about 1 in {} broken pots", 100 / CHANCE)), "{tip}");
        assert!(tip.split_whitespace().count() <= 52, "{tip}");
    }

    fn holding(g: &str, h: u64, keys: &[(&str, &str)]) -> Node {
        let d: Node = Node::Map(keys.iter().map(|(k, v)| (k.to_string(), Node::Str(v.to_string()))).collect());
        actor(g, h, if keys.is_empty() { None } else { Some(d) }, vec![])
    }

    #[test]
    fn an_empty_pot_and_a_pot_with_an_item_are_left_as_the_game_placed_them() {
        let mut y: Byml = scene(
            vec![
                holding("Obj_Pot_A_01", A, &[(DROP_TABLE_KEY, NO_TABLE)]),
                holding("Obj_Pot_A_01", B, &[(DROP_ACTOR_KEY, "Obj_Rupee_Green")]),
                holding("Obj_Pot_A_01", C, &[(DROP_ACTOR_KEY, "Obj_HoverBoot"), (DROP_TABLE_KEY, NO_TABLE)]),
                holding("Obj_Pot_A_03", D, &[(DROP_TABLE_KEY, "DropTable_Obj_Heart")]),
                holding("Obj_Pot_A_03_Dream", E, &[(DROP_TABLE_KEY, NO_TABLE)]),
                holding("Obj_Pot_A_08", F, &[]),
                holding("Obj_Kakariko_CookingPot_A_01", G, &[(DROP_TABLE_KEY, NO_TABLE)]),
            ],
            vec![],
        );
        let before: Byml = y.clone();
        let mut rng: Rng = Rng::from_text("x");
        fake(&mut y, &mut rng, 1);
        unfix(&mut y);
        let now: &[Node] = y.root.get("Actors").unwrap().as_arr().unwrap();
        let was: &[Node] = before.root.get("Actors").unwrap().as_arr().unwrap();
        for i in [0, 1, 2, 3, 4, 6] {
            assert_eq!(now[i], was[i], "actor {i} is left as it was");
        }
        assert_eq!(gyaml(&now[5]), PLAIN_POT, "a bare pot can still be a flying pot");
    }

    #[test]
    fn a_randomized_pot_item_is_never_removed() {
        use crate::pot_slice::scan::{peek, Peek};
        use crate::pot_slice::targets::Give;
        use crate::settings::{Settings, Value};
        use crate::slice::data::Data;
        use crate::slice::edit::Edited;
        use crate::slice::generate::{generate_data, GenOpts, Generated};
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let d: Data = Data::load().unwrap();
        let mut s: Settings = Settings::default();
        s.set("shuffle_pots", Value::s("all")).unwrap();
        let mut checked: usize = 0;
        for n in 0..2 {
            let g: Generated = generate_data(&d, &s, &format!("surprise pots {n}"), &GenOpts::default()).unwrap();
            let order: crate::slice::tier_order::Verdict = crate::slice::tier_order::fixed_actors(&d, &g.seed_file).unwrap();
            let ts: Vec<Give> = crate::pot_slice::targets::targets_with(&d, &g.seed_file, &order.assign).unwrap();
            assert!(ts.len() > 50, "{} pot items", ts.len());
            let mut edits: Vec<Edited> = Vec::new();
            crate::pot_slice::apply::apply(&mut rf, &d, &ts, &mut edits).unwrap();
            for e in &edits {
                let orig: Byml = Byml::parse(&e.bytes).unwrap();
                let mut y: Byml = orig.clone();
                let mut rng: Rng = Rng::from_text("all of them");
                fake(&mut y, &mut rng, 1);
                unfix(&mut y);
                for t in ts.iter().filter(|t| t.files.contains(&e.file)) {
                    let p: Vec<Peek> = peek(&y, t.hash);
                    let o: Vec<Peek> = peek(&orig, t.hash);
                    assert!(!p.is_empty() && p.len() == o.len(), "{} is still in {}", t.name, e.file);
                    for (x, w) in p.iter().zip(&o) {
                        assert_eq!((&x.drop, &x.table), (&w.drop, &w.table), "{} keeps its item", t.name);
                        assert_eq!(x.gyaml, w.gyaml, "{} is not turned into a flying pot", t.name);
                    }
                    checked += 1;
                }
            }
        }
        assert!(checked > 100, "{checked}");
    }

    fn unwork(w: &str) -> String {
        let s: &str = w.strip_prefix("Work/").unwrap_or(w);
        format!("{}.bgyml", s.strip_suffix(".gyml").unwrap_or(s))
    }

    fn file(es: &[Entry], name: &str) -> Option<Node> {
        sarc::get(es, name).map(|e| Byml::parse(&e.data).unwrap().root)
    }

    fn drop_ref(es: &[Entry], g: &str) -> Option<String> {
        let mut at: String = format!("Actor/{g}{ACTOR_EXT}");
        for _ in 0..8 {
            let a: Node = file(es, &at)?;
            if let Some(r) = a.get("Components").and_then(|c| c.get("DropRef")).and_then(|x| x.as_str()) {
                return Some(r.trim_start_matches('?').to_string());
            }
            at = unwork(a.get("$parent")?.as_str()?);
        }
        None
    }

    fn enemies_of(es: &[Entry], g: &str, table: &str) -> Vec<(String, i32)> {
        let Some(p) = drop_ref(es, g).and_then(|r| file(es, &r)) else {
            return Vec::new();
        };
        let lists: Vec<String> = p.get(LISTS).and_then(|x| x.as_arr()).unwrap_or(&[]).iter().filter_map(|x| x.as_str()).map(unwork).collect();
        let Some(l) = lists.iter().filter_map(|n| file(es, n)).find(|l| l.get("DropTableName").and_then(|x| x.as_str()) == Some(table)) else {
            return Vec::new();
        };
        let subs: Vec<String> = l.get(SUBS).and_then(|x| x.as_arr()).unwrap_or(&[]).iter().filter_map(|x| x.as_str()).map(unwork).collect();
        let mut out: Vec<(String, i32)> = Vec::new();
        for t in subs.iter().filter_map(|n| file(es, n)) {
            for i in t.get("Items").and_then(|x| x.as_arr()).unwrap_or(&[]) {
                if i.get("Type") == Some(&Node::U32(NAMED)) {
                    let n: &str = i.get("DropActorName").and_then(|x| x.as_str()).unwrap_or("");
                    out.push((n.to_string(), odds(i)));
                }
            }
        }
        out
    }

    #[test]
    fn more_enemies_at_200_wires_a_surprise_into_the_pots_and_grass_people_break() {
        use crate::settings::{Settings, Value};
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut s: Settings = Settings::default();
        s.set(super::super::MORE, Value::Int(200)).unwrap();
        let mut bad: Vec<String> = Vec::new();
        let o: super::super::Opts = super::super::read(&s, &mut bad);
        assert!(bad.is_empty() && o.encounters, "{bad:?}");
        let outs: Vec<Out> = super::super::stage(&mut rf, &o, &none, "seed").unwrap();
        let built = |rf: &mut Romfs, p: &str| -> Vec<u8> {
            match outs.iter().find(|x| x.path == p) {
                Some(x) => rf.zs.decompress(&x.z).unwrap(),
                None => rf.read_zs(p).unwrap(),
            }
        };
        let maps: [(&str, usize); 4] = [
            ("Banc/Market/Market_Child_Static.bcett.byml.zs", 5),
            ("Banc/KakarikoVillage/KakarikoVillage_Child_Static.bcett.byml.zs", 6),
            ("Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs", 8),
            ("Banc/InsideTheDekuTree/InsideTheDekuTree_Static.bcett.byml.zs", 10),
        ];
        let mut packs: Map<String, Vec<Entry>> = Map::new();
        for (m, least) in maps {
            let y: Byml = Byml::parse(&built(&mut rf, m)).unwrap();
            let (mut wired, mut held, mut named, mut bare): (usize, usize, usize, usize) = (0, 0, 0, 0);
            for a in y.root.get("Actors").unwrap().as_arr().unwrap() {
                let g: &str = gyaml(a);
                let p: String = format!("Pack/Actor/{g}.pack.zs");
                let Some(k) = kind(&p) else { continue };
                if g.contains(DREAM) || !rf.has(&p).unwrap() {
                    continue;
                }
                let d: Option<&Node> = a.get("Dynamic");
                if GRASS_HOLDERS.contains(&g) {
                    named += 1;
                    continue;
                }
                if d.and_then(|d| d.get(DROP_ACTOR_KEY)).is_some() {
                    held += 1;
                    continue;
                }
                let t: &str = d.and_then(|d| d.get(DROP_TABLE_KEY)).and_then(|x| x.as_str()).unwrap_or("");
                let es: &Vec<Entry> = packs.entry(p.clone()).or_insert_with(|| sarc::parse(&built(&mut rf, &p)).unwrap());
                let got: Vec<(String, i32)> = enemies_of(es, g, t);
                if t.is_empty() {
                    assert_eq!(got.len(), k.actors.len(), "{g} in {m} with table '{t}' gives {got:?}");
                    for (i, e) in k.actors.iter().enumerate() {
                        assert!(got.iter().any(|r| r.0 == format!("Work/Actor/{e}.engine__actor__ActorParam.gyml") && r.1 == share(i, k.actors.len())), "{g} in {m}: {e} missing in {got:?}");
                    }
                    wired += 1;
                } else if t == NO_TABLE {
                    assert!(got.is_empty(), "an empty {g} in {m} gives {got:?}");
                    bare += 1;
                } else {
                    named += 1;
                }
            }
            eprintln!("{m}: {wired} can give a surprise, {held} hold an item, {named} use a set table, {bare} are placed empty and stay empty");
            assert!(wired >= least, "{m}: only {wired} pots or tufts can give a surprise");
        }
        for e in POT_SURPRISES.iter().chain(GRASS_SURPRISES.iter()) {
            let pack: &str = if *e == crate::custom_enemies::floormaster_mini::CLASS { crate::custom_enemies::floormaster_mini::BASE } else { e };
            assert!(rf.has(&format!("Pack/Actor/{pack}.pack.zs")).unwrap(), "{e} has a pack");
        }
    }

    #[test]
    fn every_hand_surprise_is_the_clone_that_cannot_merge() {
        for list in [POT_SURPRISES, GRASS_SURPRISES] {
            assert!(list.contains(&crate::custom_enemies::floormaster_mini::CLASS));
            assert!(!list.contains(&crate::custom_enemies::floormaster_mini::BASE));
        }
    }

    fn game() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
        Romfs::open(&p).ok()
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    #[test]
    fn the_game_tables_gain_the_enemy_and_the_maps_gain_flying_pots() {
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let outs: Vec<Out> = drops(&mut rf, &none).unwrap();
        let packs: Vec<String> = drop_packs(&rf).unwrap();
        assert!(packs.iter().filter(|p| p.contains("Obj_Pot_")).count() >= 10 && packs.contains(&FOLIAGE_PACK.to_string()));
        assert_eq!(outs.len(), packs.len(), "every listed pack carries its table");
        let mut own: Map<&str, Vec<Vec<u8>>> = Map::new();
        for x in &outs {
            assert!(x.new > x.old || kind(&x.path).is_some(), "{} grew", x.path);
            let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
            let old: Vec<Entry> = sarc::parse(&rf.read_zs(&x.path).unwrap()).unwrap();
            let mut changes: usize = es.iter().filter(|e| sarc::get(&old, &e.name).is_none_or(|o| o.data != e.data)).count();
            if let Some((table, actors)) = target(&x.path) {
                let t: &Entry = sarc::get(&es, &format!("{TABLE_DIR}{table}{TABLE_EXT}")).unwrap();
                let rows: Vec<(String, i32)> = read(&t.data);
                assert!(actors.iter().enumerate().all(|(i, a)| rows.iter().any(|r| r.0.contains(a) && r.1 == share(i, actors.len()))));
                assert_eq!(rows.iter().map(|r| r.1).sum::<i32>(), 100, "{}", x.path);
                changes -= 1;
            }
            if let Some(k) = kind(&x.path) {
                let n: [String; 6] = names(k);
                for v in &n[..3] {
                    assert_eq!(sarc::get(&es, v).map(|e| &e.data), sarc::get(&old, v).map(|e| &e.data), "{} {v} stays vanilla", x.path);
                }
                let rows: Vec<(String, i32)> = read(&sarc::get(&es, &n[3]).unwrap().data);
                assert!(k.actors.iter().enumerate().all(|(i, a)| rows.iter().any(|r| r.0.contains(a) && r.1 == share(i, k.actors.len()))));
                assert_eq!(rows.iter().map(|r| r.1).sum::<i32>(), 100, "{}", x.path);
                let a: String = format!("{:?}", Byml::parse(&sarc::get(&es, &format!("Actor/{}{ACTOR_EXT}", k.actor)).unwrap().data).unwrap().root);
                assert!(a.contains(&format!("?{}", n[5])), "{}", x.path);
                let dream: usize = if x.path.contains(DREAM) { 1 } else { 0 };
                let gained: usize = 3;
                assert_eq!(changes, 1 + gained + dream, "{} changes its actor and gains {gained} files (a dream pot also its own actor)", x.path);
                own.entry(k.own).or_default().push([&n[3], &n[4], &n[5]].iter().flat_map(|v| sarc::get(&es, v).unwrap().data.clone()).collect());
            }
        }
        for (k, v) in &own {
            assert!(v.len() >= 2 && v.iter().all(|x| x == &v[0]), "every copy of the {k} files is the same");
        }
        let mut t: Rst = crate::rsizetable::load(&mut rf).unwrap();
        size(&mut rf, &mut t).unwrap();
        for k in [&POT, &GRASS] {
            let n: [String; 6] = names(k);
            assert!(n[3..].iter().all(|v| t.get(v).is_some()), "{} has size entries", k.own);
        }
        let maps: Vec<Out> = pots(&mut rf, &none, "seed").unwrap();
        assert!(maps.len() >= 8, "{} maps carry fake pots", maps.len());
        let again: Vec<Out> = pots(&mut rf, &none, "seed").unwrap();
        assert_eq!(maps.iter().map(|m| (m.path.clone(), m.z.clone())).collect::<Vec<_>>(), again.iter().map(|m| (m.path.clone(), m.z.clone())).collect::<Vec<_>>());
        let mut total: usize = 0;
        let mut empty: usize = 0;
        for m in &maps {
            let y: Byml = Byml::parse(&rf.zs.decompress(&m.z).unwrap()).unwrap();
            let was: Byml = Byml::parse(&rf.zs.decompress(&rf.read(&m.path).unwrap()).unwrap()).unwrap();
            let (a, b): (&[Node], &[Node]) = (y.root.get("Actors").unwrap().as_arr().unwrap(), was.root.get("Actors").unwrap().as_arr().unwrap());
            assert_eq!(a.len(), b.len());
            for (n, o) in a.iter().zip(b) {
                if o.get("Dynamic").and_then(|d| d.get(DROP_ACTOR_KEY)).is_some_and(|x| x.as_str() != Some(BUG)) {
                    assert_eq!(n, o, "a pot that holds an item is never touched in {}", m.path);
                }
                if gyaml(n) != gyaml(o) {
                    total += 1;
                    assert_eq!(flying(gyaml(o)), Some(gyaml(n)));
                    assert_eq!(hash_of(n), hash_of(o));
                    assert!(o.get("Links").is_none());
                } else if o.get("Dynamic").and_then(|d| d.get(DROP_TABLE_KEY)).and_then(|x| x.as_str()) == Some(NO_TABLE) {
                    assert_eq!(n, o, "an actor the game placed with an empty drop is never touched in {}", m.path);
                    empty += 1;
                }
            }
            assert!(!m.path.contains("Shop") && !m.path.starts_with(SKIP_DIR));
        }
        eprintln!("fake pots {total} in {} maps; {empty} actors placed with an empty drop in those maps, none changed", maps.len());
        assert!(total >= 3, "{total} fake pots in all maps");
    }

    #[test]
    fn every_holder_of_the_pot_and_grass_actors_gets_the_same_actor_and_dream_pots_keep_vanilla_drops() {
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let outs: Vec<Out> = drops(&mut rf, &none).unwrap();
        let shared: String = format!("?{PARAM_DIR}{SHARED_PARAM}{PARAM_EXT}");
        for k in [&POT, &GRASS] {
            let actor: String = format!("Actor/{}{ACTOR_EXT}", k.actor);
            let mut first: Option<Vec<u8>> = None;
            let mut held: usize = 0;
            for p in rf.list("Pack").unwrap().into_iter().filter(|p| p.ends_with(".pack.zs")) {
                let raw: Vec<u8> = match outs.iter().find(|x| x.path == p) {
                    Some(x) => rf.zs.decompress(&x.z).unwrap(),
                    None => rf.read_zs(&p).unwrap(),
                };
                let es: Vec<Entry> = sarc::parse(&raw).unwrap();
                let Some(e) = sarc::get(&es, &actor) else { continue };
                held += 1;
                match &first {
                    Some(f) => assert_eq!(f, &e.data, "{actor} in {p}"),
                    None => first = Some(e.data.clone()),
                }
                let name: &str = p.strip_prefix("Pack/Actor/").unwrap().strip_suffix(".pack.zs").unwrap();
                if name.contains(DREAM) {
                    let y: Byml = Byml::parse(&sarc::get(&es, &format!("Actor/{name}{ACTOR_EXT}")).unwrap().data).unwrap();
                    assert_eq!(y.root.get("Components").and_then(|c| c.get("DropRef")).and_then(|v| v.as_str()), Some(shared.as_str()), "{p}");
                }
            }
            assert!(held >= 3, "{actor} {held}");
        }
        let a03: Vec<Entry> = sarc::parse(&rf.zs.decompress(&outs.iter().find(|x| x.path == "Pack/Actor/Obj_Plant_Grass_A_03.pack.zs").unwrap().z).unwrap()).unwrap();
        let was: Vec<Entry> = sarc::parse(&rf.read_zs("Pack/Actor/Obj_Plant_Grass_A_03.pack.zs").unwrap()).unwrap();
        let own: String = format!("Actor/Obj_Plant_Grass_A_03{ACTOR_EXT}");
        assert_eq!(sarc::get(&a03, &own).map(|e| &e.data), sarc::get(&was, &own).map(|e| &e.data), "the bug grass keeps its own drop reference");
    }
}
