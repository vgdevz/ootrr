use std::collections::BTreeSet as BS;
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::byml::{Byml, Node};
use crate::error::{Error, Res};
use crate::modpack::rel;
use crate::placement::{banc_files, hash_of};
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::staging::MARGIN;
use crate::zs::{self, dict_of};

pub const DIR: &str = "Drop/DropSubTable/";
pub const FOLIAGE: &str = "Pack/FoliageDropParam.pack.zs";
pub const LIMITED_AMMO: &str = "limited_ammo";

pub const HEART: u32 = 1872319531;
pub const SHOTS: u32 = 1113099761;
pub const BOMB: u32 = 3237216321;
pub const NUT: u32 = 2211636230;
pub const STICK: u32 = 4192551701;
pub const NEEDED: u32 = 2121460961;
pub const ARROWS: u32 = 798871343;
pub const CHUS: u32 = 2565786591;
pub const AMMO: [u32; 6] = [SHOTS, BOMB, NUT, STICK, ARROWS, CHUS];

pub const BOSS_TABLES: [&str; 5] = ["DropTable_Enemy_RangedWeapon_01", "DropTable_Enemy_RangedWeapon_02", "DropTable_ResourceSupply_FinalBattle", "DropTable_ResourceSupply_Gohma", "Enemy_DungeonBoss_BongoBongo_00"];
pub const BOSS_TABLE_PREFIXES: [&str; 2] = ["Drop_ResourceSupply_BeforeBoss", "DropTable_Ganon_Remedies_"];
pub const PUZZLE_TABLES: [&str; 5] = ["DropTable_RangeWeapon_01", "DropTable_RangeWeapon_02", "DropTable_Obj_Bomb", "DropTable_Obj_DekuStick", "DropTable_Obj_DekuNut"];
pub const TABLE_EXT: &str = ".game__drop__DropSubTable.bgyml";

pub const DROP_ACTOR: &str = "Drop__DropActor";
pub const HEART_ACTOR: &str = "Obj_Heart";
pub const RUPEE_ACTOR: &str = "Obj_Rupee_Green";
pub const HEART_ACTORS: [&str; 1] = [HEART_ACTOR];
pub const AMMO_ACTORS: [&str; 6] = ["Obj_Arrow", "Obj_Bomb", "Obj_DekuSeed", "Obj_DekuNut", "Obj_DekuStick", "Obj_Bombchu"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cut {
    pub hearts: bool,
    pub ammo: bool,
}

impl Cut {
    pub fn any(&self) -> bool {
        self.hearts || self.ammo
    }
}

pub fn boss_table(path: &str) -> bool {
    let Some(stem) = path.strip_prefix(DIR).and_then(|p| p.strip_suffix(TABLE_EXT)) else {
        return false;
    };
    BOSS_TABLES.contains(&stem) || BOSS_TABLE_PREFIXES.iter().any(|p| stem.starts_with(p))
}

pub fn puzzle_table(path: &str) -> bool {
    let Some(stem) = path.strip_prefix(DIR).and_then(|p| p.strip_suffix(TABLE_EXT)) else {
        return false;
    };
    PUZZLE_TABLES.contains(&stem)
}

pub fn for_table(path: &str, c: Cut) -> Cut {
    if boss_table(path) || puzzle_table(path) { Cut { ammo: false, ..c } } else { c }
}

pub fn typed_ammo(n: &Node) -> bool {
    actor(n).is_empty() && AMMO.contains(&kind(n))
}

fn actor(n: &Node) -> &str {
    let s: &str = n.get("DropActorName").and_then(|x| x.as_str()).unwrap_or("");
    s.rsplit('/').next().unwrap_or("").split('.').next().unwrap_or("")
}

fn kind(n: &Node) -> u32 {
    match n.get("Type") {
        Some(Node::U32(v)) => *v,
        _ => 0,
    }
}

pub fn cut_item(n: &Node, c: Cut) -> bool {
    let a: &str = actor(n);
    let t: u32 = kind(n);
    let heart: bool = if a.is_empty() { t == HEART } else { HEART_ACTORS.contains(&a) };
    let ammo: bool = if a.is_empty() { AMMO.contains(&t) } else { AMMO_ACTORS.iter().any(|p| a.starts_with(p)) };
    (c.hearts && heart) || (c.ammo && ammo)
}

fn trim_needed(n: &mut Node) -> bool {
    if kind(n) != NEEDED {
        return false;
    }
    let Some(list) = n.get_mut("MostDepletedResource").and_then(|x| x.as_arr_mut()) else {
        return false;
    };
    let was: usize = list.len();
    list.retain(|x| !matches!(x, Node::U32(v) if AMMO.contains(v)));
    list.len() != was
}

pub fn edit(raw: &[u8], c: Cut) -> Res<Option<Vec<u8>>> {
    if !c.any() {
        return Ok(None);
    }
    let mut y: Byml = Byml::parse(raw)?;
    let Some(items) = y.root.get_mut("Items").and_then(|x| x.as_arr_mut()) else {
        return Ok(None);
    };
    let mut hit: bool = false;
    let before: usize = items.len();
    if c.ammo {
        items.retain(|it| !typed_ammo(it));
        hit = items.len() != before;
    }
    for it in items.iter_mut() {
        if cut_item(it, c) {
            if !matches!(it.get("DropProbability"), Some(Node::I32(0))) {
                it.set("DropProbability", Node::I32(0));
                hit = true;
            }
        } else if c.ammo && trim_needed(it) {
            hit = true;
        }
    }
    if !hit {
        return Ok(None);
    }
    let out: Vec<u8> = y.write()?;
    if out.len() > raw.len() {
        return Err(Error::Format("difficulty: a drop table grew"));
    }
    Ok(Some(out))
}

pub fn cut_banc_byml(y: &mut Byml, skip: &BS<u64>) -> usize {
    let Some(actors) = y.root.get_mut("Actors").and_then(|x| x.as_arr_mut()) else {
        return 0;
    };
    let mut n: usize = 0;
    for a in actors {
        if let Some(h) = hash_of(a)
            && skip.contains(&h)
        {
            continue;
        }
        let Some(dm) = a.get_mut("Dynamic") else {
            continue;
        };
        if dm.get(DROP_ACTOR).and_then(|x| x.as_str()) == Some(HEART_ACTOR) {
            dm.set(DROP_ACTOR, Node::Str(RUPEE_ACTOR.to_string()));
            n += 1;
        }
    }
    n
}

pub fn cut_banc_hearts(rf: &mut Romfs, work: &P, rst: &mut Option<Rst>, skip: &BS<u64>) -> Res<usize> {
    let mut total: usize = 0;
    for f in banc_files(rf)? {
        let r: PB = rel(&f)?;
        let w: PB = work.join(&r);
        let z: Vec<u8> = if w.is_file() { fs::read(&w)? } else { rf.read(&f)? };
        let dict: Option<u32> = dict_of(&z);
        let old: Vec<u8> = rf.zs.decompress(&z)?;
        let mut y: Byml = Byml::parse(&old)?;
        let hits: usize = cut_banc_byml(&mut y, skip);
        if hits == 0 {
            continue;
        }
        let new: Vec<u8> = y.write()?;
        let nz: Vec<u8> = zs::compress_raw(&new, dict)?;
        if let Some(p) = w.parent() {
            fs::create_dir_all(p)?;
        }
        fs::write(&w, &nz)?;
        if new.len() > old.len() {
            if rst.is_none() {
                *rst = Some(rsizetable::load(rf)?);
            }
            if let Some(t) = rst.as_mut() {
                t.grow(&f, old.len() as u64, new.len() as u64, MARGIN)?;
            }
        }
        total += hits;
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(actor: &str, t: u32, p: i32, needed: &[u32]) -> Node {
        let a: String = if actor.is_empty() { String::new() } else { format!("Work/Actor/{actor}.engine__actor__ActorParam.gyml") };
        Node::Map(vec![
            ("DropActorName".to_string(), Node::Str(a)),
            ("DropProbability".to_string(), Node::I32(p)),
            ("MostDepletedResource".to_string(), Node::Arr(needed.iter().map(|x| Node::U32(*x)).collect())),
            ("Type".to_string(), Node::U32(t)),
        ])
    }

    fn table(items: Vec<Node>) -> Vec<u8> {
        Byml { root: Node::Map(vec![("Items".to_string(), Node::Arr(items))]), version: 7, big: false }.write().unwrap()
    }

    fn odds(raw: &[u8]) -> Vec<i32> {
        let y: Byml = Byml::parse(raw).unwrap();
        y.root.get("Items").unwrap().as_arr().unwrap().iter().map(|i| if let Some(Node::I32(v)) = i.get("DropProbability") { *v } else { -1 }).collect()
    }

    const RUPEE: u32 = 995674644;
    const NAMED: u32 = 126134492;
    const MAGIC: u32 = 832898412;

    #[test]
    fn hearts_and_ammo_are_cut_by_type_and_by_actor() {
        let raw: Vec<u8> = table(vec![
            item("Obj_Rupee_Green", RUPEE, 40, &[]),
            item("", HEART, 10, &[]),
            item("Obj_Heart", NAMED, 10, &[]),
            item("", SHOTS, 10, &[]),
            item("Obj_DekuSeed", NAMED, 10, &[]),
            item("Obj_ArrowBundle_Medium", 798871343, 10, &[]),
            item("", MAGIC, 10, &[]),
        ]);
        assert!(edit(&raw, Cut::default()).unwrap().is_none());
        assert_eq!(odds(&edit(&raw, Cut { hearts: true, ammo: false }).unwrap().unwrap()), vec![40, 0, 0, 10, 10, 10, 10]);
        assert_eq!(odds(&edit(&raw, Cut { hearts: false, ammo: true }).unwrap().unwrap()), vec![40, 10, 10, 0, 0, 10]);
        assert_eq!(odds(&edit(&raw, Cut { hearts: true, ammo: true }).unwrap().unwrap()), vec![40, 0, 0, 0, 0, 10]);
    }

    #[test]
    fn the_most_needed_drop_keeps_only_magic_without_ammo() {
        let raw: Vec<u8> = table(vec![item("", NEEDED, 10, &[MAGIC, SHOTS, NUT, BOMB])]);
        assert!(edit(&raw, Cut { hearts: true, ammo: false }).unwrap().is_none());
        let y: Byml = Byml::parse(&edit(&raw, Cut { hearts: false, ammo: true }).unwrap().unwrap()).unwrap();
        let it: &Node = &y.root.get("Items").unwrap().as_arr().unwrap()[0];
        assert_eq!(it.get("MostDepletedResource"), Some(&Node::Arr(vec![Node::U32(MAGIC)])));
        assert_eq!(it.get("DropProbability"), Some(&Node::I32(10)));
    }

    #[test]
    fn a_table_with_nothing_to_cut_is_left_alone() {
        let raw: Vec<u8> = table(vec![item("Obj_Rupee_Blue", RUPEE, 100, &[]), item("Obj_Spirit_Poe", NAMED, 100, &[]), item("", HEART, 0, &[])]);
        assert!(edit(&raw, Cut { hearts: true, ammo: true }).unwrap().is_none());
    }

    #[test]
    fn boss_and_puzzle_tables_keep_their_ammo_and_every_other_table_loses_it() {
        let dir: &str = "Drop/DropSubTable/";
        let ext: &str = ".game__drop__DropSubTable.bgyml";
        let all: Cut = Cut { hearts: true, ammo: true };
        for t in ["DropTable_Enemy_RangedWeapon_01", "DropTable_Enemy_RangedWeapon_02", "DropTable_ResourceSupply_FinalBattle", "DropTable_ResourceSupply_Gohma", "Enemy_DungeonBoss_BongoBongo_00", "DropTable_Ganon_Remedies_00", "DropTable_Ganon_Remedies_01", "DropTable_Ganon_Remedies_02", "Drop_ResourceSupply_BeforeBoss_NoBomb"] {
            let path: String = format!("{dir}{t}{ext}");
            assert!(boss_table(&path), "{t}");
            assert!(!for_table(&path, all).ammo && for_table(&path, all).hearts, "{t}");
        }
        for t in PUZZLE_TABLES {
            let path: String = format!("{dir}{t}{ext}");
            assert!(puzzle_table(&path) && !boss_table(&path), "{t}");
            assert!(!for_table(&path, all).ammo, "{t}");
        }
        for t in ["DropTable_ResourceSupply_00", "DropTable_Enemy_RangedWeapon_00", "DropTable_Obj_Bomb_01", "DropTable_Enemy_None", "DropTable_LowLevelEnemy_01", "Obj_Tree_None"] {
            let path: String = format!("{dir}{t}{ext}");
            assert!(!boss_table(&path) && !puzzle_table(&path), "{t}");
            assert!(for_table(&path, all).ammo, "{t}");
        }
        assert!(!boss_table("Life/DropTable_Enemy_RangedWeapon_02.bgyml"));
        let raw: Vec<u8> = table(vec![item("Obj_DekuSeed", NAMED, 80, &[]), item("Obj_Heart", NAMED, 20, &[]), item("", SHOTS, 0, &[])]);
        let kept: Cut = for_table(&format!("{dir}DropTable_Enemy_RangedWeapon_02{ext}"), all);
        assert_eq!(odds(&edit(&raw, kept).unwrap().unwrap()), vec![80, 0, 0]);
    }

    #[test]
    fn ordinary_tables_lose_the_ammo_entries_the_low_supply_boost_feeds() {
        let raw: Vec<u8> = table(vec![item("", SHOTS, 0, &[]), item("", NUT, 0, &[]), item("", BOMB, 30, &[]), item("Obj_DekuSeed", NAMED, 10, &[]), item("", MAGIC, 0, &[])]);
        let out: Vec<u8> = edit(&raw, Cut { hearts: false, ammo: true }).unwrap().unwrap();
        assert_eq!(odds(&out), vec![0, 0]);
        assert!(edit(&out, Cut { hearts: false, ammo: true }).unwrap().is_none());
        let boss: Vec<u8> = table(vec![item("", ARROWS, 0, &[]), item("", MAGIC, 0, &[])]);
        assert!(edit(&boss, for_table(&format!("{DIR}DropTable_Ganon_Remedies_02{TABLE_EXT}"), Cut { hearts: false, ammo: true })).unwrap().is_none());
    }

    #[test]
    fn the_game_keeps_ammo_only_in_the_boss_and_puzzle_tables() {
        let Some(p) = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from) else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&p).unwrap();
        let mut packs: BS<String> = rf.list("Pack").unwrap().into_iter().filter(|f| f.ends_with(".pack.zs")).collect();
        packs.extend(rf.list("Pack/Actor").unwrap().into_iter().filter(|f| f.ends_with(".pack.zs")));
        assert!(packs.contains(FOLIAGE), "{packs:?}");
        assert!(packs.iter().any(|f| f.starts_with("Pack/Actor/")), "{packs:?}");
        let ammo_left = |es: &[crate::sarc::Entry], name: &str| -> bool {
            let Some(e) = crate::sarc::get(es, name) else {
                return false;
            };
            let y: Byml = Byml::parse(&e.data).unwrap();
            let Some(items) = y.root.get("Items").and_then(|x| x.as_arr()) else {
                return false;
            };
            items.iter().any(|it| {
                let live: bool = typed_ammo(it) || !matches!(it.get("DropProbability"), Some(Node::I32(0)));
                let listed: bool = kind(it) == NEEDED && it.get("MostDepletedResource").and_then(|x| x.as_arr()).is_some_and(|l| l.iter().any(|v| matches!(v, Node::U32(t) if AMMO.contains(t))));
                (live && cut_item(it, Cut { hearts: false, ammo: true })) || listed
            })
        };
        let mut kept: Vec<String> = Vec::new();
        let mut ordinary: Vec<String> = Vec::new();
        let mut typed: Vec<String> = Vec::new();
        let mut empty_needed: Vec<String> = Vec::new();
        let mut needed_seen: usize = 0;
        for f in &packs {
            let raw: Vec<u8> = rf.zs.decompress(&rf.read(f).unwrap()).unwrap();
            let mut es: Vec<crate::sarc::Entry> = crate::sarc::parse(&raw).unwrap();
            for e in es.iter_mut().filter(|e| e.name.starts_with(DIR) || e.name.ends_with(TABLE_EXT)) {
                if let Some(d) = edit(&e.data, for_table(&e.name, Cut { hearts: false, ammo: true })).unwrap() {
                    e.data = d;
                }
            }
            for e in es.iter().filter(|e| e.name.starts_with(DIR) || e.name.ends_with(TABLE_EXT)) {
                let stem: String = e.name.trim_start_matches(DIR).trim_end_matches(TABLE_EXT).to_string();
                let kept_table: bool = boss_table(&e.name) || puzzle_table(&e.name);
                if ammo_left(&es, &e.name) {
                    if kept_table { kept.push(stem.clone()) } else { ordinary.push(format!("{stem} in {f}")) }
                }
                let y: Byml = Byml::parse(&e.data).unwrap();
                if let Some(items) = y.root.get("Items").and_then(|x| x.as_arr()) {
                    if !kept_table && items.iter().any(typed_ammo) {
                        typed.push(format!("{stem} in {f}"));
                    }
                    for it in items.iter().filter(|it| kind(it) == NEEDED) {
                        if let Some(list) = it.get("MostDepletedResource").and_then(|x| x.as_arr()) {
                            needed_seen += 1;
                            if list.is_empty() {
                                empty_needed.push(format!("{stem} in {f}"));
                            }
                        }
                    }
                }
            }
        }
        assert!(needed_seen > 0);
        assert!(empty_needed.is_empty(), "empty NEEDED list after trim: {empty_needed:?}");
        assert!(ordinary.is_empty(), "ammo still drops from {ordinary:?}");
        assert!(typed.is_empty(), "the low-supply boost would still feed {typed:?}");
        kept.sort();
        kept.dedup();
        for t in ["DropTable_Enemy_RangedWeapon_02", "DropTable_ResourceSupply_FinalBattle", "DropTable_Enemy_RangedWeapon_01", "DropTable_ResourceSupply_Gohma", "Enemy_DungeonBoss_BongoBongo_00", "DropTable_Ganon_Remedies_02", "DropTable_RangeWeapon_01", "DropTable_RangeWeapon_02", "DropTable_Obj_Bomb", "DropTable_Obj_DekuStick", "DropTable_Obj_DekuNut"] {
            assert!(kept.contains(&t.to_string()), "{t} keeps its ammo: {kept:?}");
        }
        for t in ["DropTable_ResourceSupply_00", "DropTable_Enemy_RangedWeapon_00", "DropTable_Enemy_None", "DropTable_LowLevelEnemy_01", "Obj_Tree_None"] {
            assert!(!kept.contains(&t.to_string()), "{t}");
        }
    }

    #[test]
    fn cut_banc_hearts_rewrites_only_unskipped_obj_heart_actors() {
        let mk = |h: u64, drop: Option<&str>| -> Node {
            let mut dyn_map: Vec<(String, Node)> = Vec::new();
            if let Some(d) = drop {
                dyn_map.push((DROP_ACTOR.to_string(), Node::Str(d.to_string())));
            }
            Node::Map(vec![("Hash".to_string(), Node::U64(h)), ("Dynamic".to_string(), Node::Map(dyn_map))])
        };
        let mut y: Byml = Byml {
            root: Node::Map(vec![(
                "Actors".to_string(),
                Node::Arr(vec![
                    mk(111, Some(HEART_ACTOR)),
                    mk(222, Some(HEART_ACTOR)),
                    mk(333, Some("Obj_Heart_Piece")),
                    mk(444, Some("Obj_Rupee_Blue")),
                    mk(555, None),
                ]),
            )]),
            version: 7,
            big: false,
        };
        let skip: BS<u64> = BS::from([222]);
        assert_eq!(cut_banc_byml(&mut y, &skip), 1);
        let actors: &[Node] = y.root.get("Actors").unwrap().as_arr().unwrap();
        let drop_of = |i: usize| -> Option<&str> { actors[i].get("Dynamic").unwrap().get(DROP_ACTOR).and_then(|x| x.as_str()) };
        assert_eq!(drop_of(0), Some(RUPEE_ACTOR));
        assert_eq!(drop_of(1), Some(HEART_ACTOR));
        assert_eq!(drop_of(2), Some("Obj_Heart_Piece"));
        assert_eq!(drop_of(3), Some("Obj_Rupee_Blue"));
        assert_eq!(drop_of(4), None);
        assert_eq!(cut_banc_byml(&mut y, &skip), 0);
    }

    #[test]
    fn the_game_leaves_no_heart_drops_in_any_drop_sub_table() {
        let Some(p) = ootrr_game::test_romfs::env_os().map(PB::from) else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let mut packs: BS<String> = rf.list("Pack").unwrap().into_iter().filter(|f| f.ends_with(".pack.zs")).collect();
        packs.extend(rf.list("Pack/Actor").unwrap().into_iter().filter(|f| f.ends_with(".pack.zs")));
        assert!(packs.contains(FOLIAGE), "{packs:?}");
        assert!(packs.iter().any(|f| f.starts_with("Pack/Actor/")), "{packs:?}");
        let mut tables: usize = 0;
        let mut edited: usize = 0;
        let mut left: Vec<String> = Vec::new();
        for f in &packs {
            let raw: Vec<u8> = rf.zs.decompress(&rf.read(f).unwrap()).unwrap();
            let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&raw).unwrap();
            for e in es.iter().filter(|e| e.name.starts_with(DIR) || e.name.ends_with(TABLE_EXT)) {
                tables += 1;
                let cut: Cut = for_table(&e.name, Cut { hearts: true, ammo: false });
                let bytes: Vec<u8> = match edit(&e.data, cut).unwrap() {
                    Some(d) => {
                        edited += 1;
                        assert!(edit(&d, cut).unwrap().is_none(), "not idempotent: {} in {f}", e.name);
                        d
                    }
                    None => e.data.clone(),
                };
                let y: Byml = Byml::parse(&bytes).unwrap();
                let Some(items) = y.root.get("Items").and_then(|x| x.as_arr()) else {
                    continue;
                };
                for it in items {
                    let live: bool = !matches!(it.get("DropProbability"), Some(Node::I32(0)));
                    let heart_actor: bool = it.get("DropActorName").and_then(|x| x.as_str()).is_some_and(|s| s.contains(HEART_ACTOR));
                    if live && (cut_item(it, Cut { hearts: true, ammo: false }) || heart_actor) {
                        left.push(format!("{} in {f}", e.name));
                    }
                }
            }
        }
        assert!(tables > 0);
        assert!(edited > 0);
        assert!(left.is_empty(), "heart drops remain: {left:?}");
    }

    #[test]
    fn cut_banc_hearts_cuts_all_vanilla_obj_heart_drops_and_spares_skipped_hashes() {
        let Some(p) = ootrr_game::test_romfs::env_os().map(PB::from) else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let scan = |rf: &mut Romfs, work: Option<&P>| -> Vec<(String, u64)> {
            let mut hits: Vec<(String, u64)> = Vec::new();
            for f in banc_files(rf).unwrap() {
                let z: Vec<u8> = match work {
                    Some(dir) => {
                        let w: PB = dir.join(rel(&f).unwrap());
                        if w.is_file() { fs::read(&w).unwrap() } else { rf.read(&f).unwrap() }
                    }
                    None => rf.read(&f).unwrap(),
                };
                let raw: Vec<u8> = rf.zs.decompress(&z).unwrap();
                let y: Byml = Byml::parse(&raw).unwrap();
                if let Some(actors) = y.root.get("Actors").and_then(|x| x.as_arr()) {
                    for a in actors {
                        if a.get("Dynamic").and_then(|d| d.get(DROP_ACTOR)).and_then(|x| x.as_str()) == Some(HEART_ACTOR) {
                            hits.push((f.clone(), hash_of(a).unwrap()));
                        }
                    }
                }
            }
            hits
        };
        let vanilla: Vec<(String, u64)> = scan(&mut rf, None);
        assert_eq!(vanilla.len(), 34, "{vanilla:?}");
        let want_files: BS<&str> = BS::from([
            "Banc/DreamWorld/GerudoThiefStage_Dynamic.bcett.byml.zs",
            "Banc/DreamWorld/GohmaStage_Static.bcett.byml.zs",
            "Banc/DreamWorld/WolfosStage_Static.bcett.byml.zs",
            "Banc/GanonCastle/CrumblingGanonCastle_Dynamic.bcett.byml.zs",
            "Banc/GanonCastle/CrumblingGanonCastle_Static.bcett.byml.zs",
            "Banc/InsideJabuJabuBelly/InsideJabuJabuBelly_Static.bcett.byml.zs",
            "Banc/InsideTheDekuTree/InsideTheDekuTree_Static.bcett.byml.zs",
            "Banc/SpiritTemple/SpiritTemple_Static.bcett.byml.zs",
        ]);
        let got_files: BS<&str> = vanilla.iter().map(|(f, _)| f.as_str()).collect();
        assert_eq!(got_files, want_files);
        let tmp: PB = std::env::temp_dir().join(format!("ootrr-cut-banc-hearts-{}", std::process::id()));
        if tmp.exists() {
            fs::remove_dir_all(&tmp).unwrap();
        }
        let work1: PB = tmp.join("all");
        let mut rst1: Option<Rst> = None;
        let skip1: BS<u64> = BS::new();
        assert_eq!(cut_banc_hearts(&mut rf, &work1, &mut rst1, &skip1).unwrap(), 34);
        assert!(scan(&mut rf, Some(&work1)).is_empty());
        assert!(rst1.is_some());
        for f in &want_files {
            let w: PB = work1.join(rel(f).unwrap());
            assert!(w.is_file(), "missing {f}");
            let old_len: usize = rf.read_zs(f).unwrap().len();
            let new_len: usize = rf.zs.decompress(&fs::read(&w).unwrap()).unwrap().len();
            if new_len > old_len {
                assert!(rst1.as_ref().unwrap().get(f).unwrap() >= new_len as u32 + MARGIN, "{f}");
            }
        }
        assert_eq!(cut_banc_hearts(&mut rf, &work1, &mut rst1, &skip1).unwrap(), 0);
        let work2: PB = tmp.join("skip");
        let spared: u64 = 13226303525664955816;
        let skip2: BS<u64> = BS::from([spared]);
        let mut rst2: Option<Rst> = None;
        assert_eq!(cut_banc_hearts(&mut rf, &work2, &mut rst2, &skip2).unwrap(), 33);
        assert_eq!(scan(&mut rf, Some(&work2)), vec![("Banc/InsideJabuJabuBelly/InsideJabuJabuBelly_Static.bcett.byml.zs".to_string(), spared)]);
        let kf: &str = "Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs";
        let kf_raw: Vec<u8> = rf.read_zs(kf).unwrap();
        let mut kf_y: Byml = Byml::parse(&kf_raw).unwrap();
        let kf_actors: &mut Vec<Node> = kf_y.root.get_mut("Actors").unwrap().as_arr_mut().unwrap();
        let first_dyn: &mut Node = kf_actors.iter_mut().find_map(|a| a.get_mut("Dynamic")).unwrap();
        first_dyn.set(DROP_ACTOR, Node::Str(HEART_ACTOR.to_string()));
        let kf_w: PB = work2.join(rel(kf).unwrap());
        fs::create_dir_all(kf_w.parent().unwrap()).unwrap();
        let kf_dict: Option<u32> = dict_of(&rf.read(kf).unwrap());
        fs::write(&kf_w, zs::compress_raw(&kf_y.write().unwrap(), kf_dict).unwrap()).unwrap();
        assert_eq!(cut_banc_hearts(&mut rf, &work2, &mut rst2, &skip2).unwrap(), 1);
        assert_eq!(scan(&mut rf, Some(&work2)), vec![("Banc/InsideJabuJabuBelly/InsideJabuJabuBelly_Static.bcett.byml.zs".to_string(), spared)]);
        fs::remove_dir_all(&tmp).unwrap();
    }
}
