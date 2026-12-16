use std::collections::{BTreeMap as BM, BTreeSet as BS, HashMap as HM};
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::byml::{Byml, Node};
use crate::chest_slot::LIST;
use crate::enemy_rando::data::data;
use crate::enemy_insanity::check::{is_check, FLAG_HEAD};
use crate::enemy_insanity::give::{members, pick_hash, wired, BASE, LIFT};
use crate::modpack::Host;
use crate::placement::hash_of;
use crate::pot_slice::scan::resets;
use crate::pot_slice::twin::place::{before, PRESENCE};
use crate::romfs::Romfs;
use crate::rsizetable::{Rst, TABLE_PATH};
use crate::settings::{Settings, Value};
use crate::slice::data::Data;
use crate::slice::generate::{generate_data, GenOpts, Generated};

fn real() -> Option<PB> {
    let p: PB = ootrr_game::test_romfs::path();
    if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
        eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
        return None;
    }
    Some(p)
}

fn settings(on: bool) -> Settings {
    let mut s: Settings = Settings::default();
    s.set(crate::enemy_insanity::plan::SETTING, Value::s(if on { "all" } else { "off" })).unwrap();
    s.set("shuffle_pots", Value::s("all")).unwrap();
    s.set(crate::difficulty::MORE, Value::Int(1000)).unwrap();
    s
}

fn every(dir: &P, out: &mut BM<String, Vec<u8>>, base: &P) {
    for e in fs::read_dir(dir).unwrap() {
        let p: PB = e.unwrap().path();
        if p.is_dir() {
            every(&p, out, base);
        } else {
            let k: String = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            out.insert(k, fs::read(&p).unwrap());
        }
    }
}

struct Built {
    g: Generated,
    root: PB,
    load: PB,
}

impl Drop for Built {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.load);
    }
}

fn build(on: bool, tag: &str) -> Built {
    let root: PB = real().unwrap();
    let d: Data = Data::load().unwrap();
    let g: Generated = generate_data(&d, &settings(on), "enemy items whole", &GenOpts::default()).unwrap();
    let load: PB = std::env::temp_dir().join(format!("ootrr_enemy_items_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&load);
    let b: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &root, &load, "enemy_items", Host::Hookshot).unwrap();
    Built { g, root: b.root.join("romfs"), load }
}

fn files(b: &Built) -> BM<String, Vec<u8>> {
    let mut out: BM<String, Vec<u8>> = BM::new();
    every(&b.root, &mut out, &b.root);
    out
}

fn named() -> usize {
    let d: &crate::enemy_rando::data::Data = data().unwrap();
    if !d.kinds.values().any(|k| k.holds_item == Some(true)) {
        return 0;
    }
    d.placements.iter().filter(|p| p.drop.as_deref().is_some_and(is_check)).count()
}

#[test]
fn a_built_seed_gives_each_enemy_check_a_hidden_pickup_and_builds_the_same_twice() {
    let Some(game) = real() else { return };
    let a: Built = build(true, "a");
    let b: Built = build(true, "b");
    let (fa, fb): (BM<String, Vec<u8>>, BM<String, Vec<u8>>) = (files(&a), files(&b));
    assert_eq!(fa.keys().collect::<Vec<_>>(), fb.keys().collect::<Vec<_>>(), "the same seed writes the same files");
    let differ: Vec<&String> = fa.iter().filter(|(k, v)| fb.get(*k) != Some(*v)).map(|(k, _)| k).collect();
    assert!(differ.is_empty(), "the same seed writes other bytes in {differ:?}");
    let mut rf: Romfs = Romfs::open(&game).unwrap();
    assert!(crate::flow_extra::analyzed::worked(&mut rf, &a.root).unwrap().is_none(), "an edited flow misses a load");
    let checks: Vec<(&String, &String)> = a.g.seed_file.placements.iter().filter(|(l, _)| is_check(l)).collect();
    eprintln!("enemy items whole: {} enemy checks placed, {} data rows named with a kind proven to hold an item, {} files written", checks.len(), named(), fa.len());
    if named() == 0 {
        assert!(checks.is_empty());
        return;
    }
    assert!(!checks.is_empty());
    let read = |rf: &mut Romfs, p: &str| -> Vec<u8> {
        match fa.get(p) {
            Some(z) => rf.zs.decompress(z).unwrap(),
            None => rf.read_zs(p).unwrap(),
        }
    };
    let list: Byml = Byml::parse(&read(&mut rf, LIST)).unwrap();
    let rows: HM<u64, i64> = resets(&list);
    let bools: BS<u32> = list.root.get("Data").and_then(|x| x.get("Bool")).and_then(|x| x.as_arr()).unwrap().iter().filter_map(|r| match r.get("Hash") {
        Some(Node::U32(h)) => Some(*h),
        _ => None,
    }).collect();
    let rst: Rst = Rst::parse(&read(&mut rf, TABLE_PATH)).unwrap();
    let banc: Vec<(&String, Byml)> = fa.iter().filter(|(k, _)| k.starts_with("Banc/") && k.ends_with("_Static.bcett.byml.zs")).map(|(k, z)| (k, Byml::parse(&rf.zs.decompress(z).unwrap()).unwrap())).collect();
    let mut maps: BS<&str> = BS::new();
    let mut graphs: BM<String, Vec<crate::pot_slice::twin::logic::Member>> = BM::new();
    let mut spots: usize = 0;
    for (loc, item) in &checks {
        for p in members(data().unwrap(), loc) {
            let h: u64 = p.hash.unwrap();
            let flag: String = format!("{FLAG_HEAD}{h:016x}");
            let ph: u64 = pick_hash(h);
            let hits: Vec<&(&String, Byml)> = banc.iter().filter(|(_, y)| y.root.get("Actors").and_then(|a| a.as_arr()).unwrap().iter().any(|a| hash_of(a) == Some(ph))).collect();
            assert!(!hits.is_empty(), "{loc} ({item}) has no pickup in any map");
            for (f, y) in hits {
                maps.insert(f.as_str());
                let pk: &Node = y.root.get("Actors").and_then(|a| a.as_arr()).unwrap().iter().find(|a| hash_of(a) == Some(ph)).unwrap();
                assert_eq!(pk.get(PRESENCE), Some(&before(&flag)), "{loc}");
                let at: [f32; 3] = crate::difficulty::ambush::vec3(pk, "Translate").unwrap();
                let s: [f64; 3] = p.item_spot.unwrap();
                assert!((at[0] - s[0] as f32).abs() < 1e-3 && at[1] >= s[1] as f32 + LIFT - 1e-3 && (at[2] - s[2] as f32).abs() < 1e-3, "{loc} {at:?} {s:?}");
                let mut owner: Vec<String> = Vec::new();
                for g in y.root.get("AiGroups").and_then(|a| a.as_arr()).unwrap() {
                    let refs: &[Node] = g.get("References").and_then(|r| r.as_arr()).unwrap();
                    if refs.iter().any(|r| r.get("Reference") == Some(&Node::U64(ph))) {
                        assert!(refs.iter().any(|r| r.get("Reference") == Some(&Node::U64(h))), "{loc}: the pickup's group does not name the enemy");
                        owner.push(g.get("Logic").and_then(|v| v.as_str()).unwrap().to_string());
                    }
                }
                assert_eq!(owner.len(), 1, "{loc}");
                assert!(owner[0].contains(BASE) || p.room.is_some(), "{loc} {}", owner[0]);
                let gp: String = crate::pot_slice::twin::steer::file_of(&owner[0]).unwrap();
                let z: &Vec<u8> = fa.get(&gp).unwrap_or_else(|| panic!("{gp} was not written"));
                assert!(rst.get(&gp).is_some(), "{gp} has no size");
                let ws: &mut Vec<crate::pot_slice::twin::logic::Member> = graphs.entry(gp.clone()).or_insert_with(|| wired(&crate::ainb::Ainb::parse(z).unwrap()));
                assert!(ws.iter().any(|m| m.flag == flag), "{gp} does not set {flag}");
                assert_eq!(rows.get(&ph), Some(&24), "{loc} keeps its pickup row");
                assert!(bools.contains(&crate::ap::saved::hash(&flag)), "{flag}");
                spots += 1;
            }
        }
    }
    eprintln!("enemy items whole: {spots} pickups in {} map files, {} graphs", maps.len(), graphs.len());
    assert!(spots >= checks.len());
}

fn enemy_lines(text: &str) -> Option<(String, usize)> {
    let at: usize = text.lines().position(|l| l.starts_with("Enemies, "))?;
    let head: String = text.lines().nth(at)?.to_string();
    Some((head, text.lines().skip(at + 1).take_while(|l| l.starts_with("  ")).count()))
}

#[test]
fn a_generated_spoiler_has_one_enemies_line_per_placed_enemy_check_and_off_has_none() {
    let d: Data = Data::load().unwrap();
    let o: GenOpts = GenOpts { spoiler: true, ..GenOpts::default() };
    let on: Generated = generate_data(&d, &settings(true), "enemy items spoiler", &o).unwrap();
    let off: Generated = generate_data(&d, &settings(false), "enemy items spoiler", &o).unwrap();
    let placed: usize = on.seed_file.placements.keys().filter(|l| is_check(l)).count();
    let text: String = on.spoiler.clone().unwrap();
    let section: Option<(String, usize)> = enemy_lines(&text);
    eprintln!("enemy items spoiler: {placed} enemy checks placed, section {section:?}, {} spoiler lines", text.lines().count());
    match section {
        Some((head, n)) => {
            assert_eq!(head, format!("Enemies, {placed}"));
            assert_eq!(n, placed);
        }
        None => assert_eq!(placed, 0, "enemy checks are placed but the spoiler has no Enemies section"),
    }
    assert!(!off.seed_file.placements.keys().any(|l| is_check(l)));
    assert!(enemy_lines(&off.spoiler.unwrap()).is_none());
}

#[test]
fn with_the_setting_off_the_build_has_no_enemy_item() {
    if real().is_none() {
        return;
    }
    let b: Built = build(false, "off");
    assert!(!b.g.seed_file.placements.keys().any(|l| is_check(l)));
    let mut rf: Romfs = Romfs::open(&real().unwrap()).unwrap();
    let fs: BM<String, Vec<u8>> = files(&b);
    assert!(!fs.keys().any(|k| k.contains(BASE)));
    let mut seen: usize = 0;
    for (k, z) in fs.iter().filter(|(k, _)| k.starts_with("Banc/")) {
        let raw: Vec<u8> = if k.ends_with(".zs") { rf.zs.decompress(z).unwrap() } else { z.clone() };
        assert!(!raw.windows(FLAG_HEAD.len()).any(|w| w == FLAG_HEAD.as_bytes()), "{k} names an enemy check flag");
        seen += 1;
    }
    let list: Vec<u8> = match fs.get(LIST) {
        Some(z) => rf.zs.decompress(z).unwrap(),
        None => rf.read_zs(LIST).unwrap(),
    };
    let names: Vec<u32> = data().unwrap().placements.iter().filter_map(|p| p.hash).map(|h| crate::ap::saved::hash(&format!("{FLAG_HEAD}{h:016x}"))).collect();
    let y: Byml = Byml::parse(&list).unwrap();
    let bools: BS<u32> = y.root.get("Data").and_then(|x| x.get("Bool")).and_then(|x| x.as_arr()).unwrap().iter().filter_map(|r| match r.get("Hash") {
        Some(Node::U32(h)) => Some(*h),
        _ => None,
    }).collect();
    assert!(!names.iter().any(|n| bools.contains(n)));
    eprintln!("enemy items off: {seen} map files written, none names an enemy check");
}
