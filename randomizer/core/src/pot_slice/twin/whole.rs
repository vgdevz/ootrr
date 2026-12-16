//! A built seed, read back: every shuffled breakable is either a gold twin beside the untouched
//! actor of the game, with the item as a pickup the twin reveals, or holds its item itself with
//! a permanent row.

use std::collections::{BTreeMap as BM, BTreeSet as BS, HashMap as HM};
use std::fs;
use std::path::PathBuf as PB;

use super::{flag_of, kind_of, logic, look, pack, pick_hash, place, seat, twin_hash, Kind};
use crate::ainb::Ainb;
use crate::byml::{Byml, Node};
use crate::catalog::Loc;
use crate::chest_slot::LIST;
use crate::modpack::Host;
use crate::pickup_pack::pack_of;
use crate::pickup_pack::rows::{self, ACTOR_INFO, GAME_ACTOR_INFO};
use crate::placement::hash_of;
use crate::pot_slice::scan::resets;
use crate::romfs::Romfs;
use crate::rsizetable::{Rst, TABLE_PATH};
use crate::settings::{Settings, Value};
use crate::slice::data::Data;
use crate::slice::generate::{generate_data, GenOpts, Generated};
use crate::song_models::tex_file;

struct Mod {
    rf: Romfs,
    base: PB,
    load: PB,
}

impl Mod {
    fn own(&self, path: &str) -> bool {
        self.base.join(path).is_file()
    }

    fn read(&mut self, path: &str) -> Vec<u8> {
        if self.own(path) {
            let z: Vec<u8> = fs::read(self.base.join(path)).unwrap();
            return self.rf.zs.decompress(&z).unwrap();
        }
        self.rf.read_zs(path).unwrap()
    }
}

impl Drop for Mod {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.load);
    }
}

fn real() -> Option<PB> {
    let p: PB = ootrr_game::test_romfs::path();
    if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
        eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
        return None;
    }
    Some(p)
}

fn settings() -> Settings {
    let mut s: Settings = Settings::default();
    for k in ["shuffle_pots", "shuffle_crates", "shuffle_rocks", "shuffle_grass"] {
        s.set(k, Value::s("all")).unwrap();
    }
    s.set("shuffle_beehives", Value::Bool(true)).unwrap();
    // Tokens land in breakables too.
    s.set("shuffle_skulltulas", Value::s(crate::slice::skulls::ALL)).unwrap();
    s
}

fn actor<'a>(y: &'a Byml, h: u64) -> Option<&'a Node> {
    y.root.get("Actors").and_then(|a| a.as_arr()).and_then(|a| a.iter().find(|x| hash_of(x) == Some(h)))
}

fn group_of(y: &Byml, h: u64) -> Option<(String, String)> {
    for g in y.root.get(place::GROUPS).and_then(|a| a.as_arr()).unwrap_or(&[]) {
        for r in g.get("References").and_then(|a| a.as_arr()).unwrap_or(&[]) {
            if r.get("Reference") == Some(&Node::U64(h)) {
                return Some((g.get("Logic")?.as_str()?.to_string(), r.get("Id")?.as_str()?.to_string()));
            }
        }
    }
    None
}

fn graph_of(module: &str) -> String {
    let n: &str = module.rsplit('/').next().unwrap().strip_suffix(".logic.module.ain").unwrap();
    format!("Logic/{n}.logic.module.ainb")
}

#[test]
fn a_built_seed_gives_each_free_breakable_a_gold_twin_and_leaves_the_game_s_own_as_it_was() {
    let Some(root) = real() else { return };
    let d: Data = Data::load().unwrap();
    let g: Generated = generate_data(&d, &settings(), "gold twins whole", &GenOpts::default()).unwrap();
    let load: PB = std::env::temp_dir().join(format!("ootrr_gold_twins_{}", std::process::id()));
    let _ = fs::remove_dir_all(&load);
    let b = crate::slice::edit::build_for(&g.seed_file, &root, &load, "gold_twins", Host::Hookshot).unwrap();
    let mut m: Mod = Mod { rf: Romfs::open(&root).unwrap(), base: b.root.join("romfs"), load };
    let placed: Vec<&Loc> = g.seed_file.placements.keys().filter_map(|k| d.pots.get(k)).collect();
    assert!(placed.len() > 500, "{}", placed.len());
    let list: Byml = Byml::parse(&m.read(LIST)).unwrap();
    let stock_rows: HM<u64, i64> = resets(&m.rf.read_byml(LIST).unwrap());
    let now_rows: HM<u64, i64> = resets(&list);
    let bools: BS<u32> = list.root.get("Data").and_then(|x| x.get("Bool")).and_then(|x| x.as_arr()).unwrap().iter().filter_map(|r| match r.get("Hash") {
        Some(Node::U32(h)) => Some(*h),
        _ => None,
    }).collect();
    let rst: Rst = Rst::parse(&m.read(TABLE_PATH)).unwrap();
    let mut files: BM<String, (Byml, Byml)> = BM::new();
    let mut graphs: BM<String, Vec<logic::Member>> = BM::new();
    let (mut twins, mut legacy): (usize, usize) = (0, 0);
    let (mut steered, mut ring): (usize, usize) = (0, 0);
    let mut items: BS<String> = BS::new();
    let (mut mixed, mut ages): (BS<String>, usize) = (BS::new(), 0);
    let mut why: BM<&'static str, usize> = BM::new();
    let mut kinds: BS<&'static str> = BS::new();
    let mut flags: BS<String> = BS::new();
    for l in &placed {
        let flag: String = flag_of(l.refs.iter().map(|r| r.hash)).unwrap();
        let before: (usize, usize) = (twins, legacy);
        if l.refs.len() > 1 {
            ages += 1;
        }
        for r in &l.refs {
            for f in &r.files {
                if !files.contains_key(f) {
                    let now: Byml = Byml::parse(&m.read(f)).unwrap();
                    let was: Byml = m.rf.read_byml(f).unwrap();
                    files.insert(f.clone(), (now, was));
                }
                let (now, was): &(Byml, Byml) = &files[f];
                let t: u64 = twin_hash(r.hash);
                let old: &Node = actor(was, r.hash).unwrap();
                // A copy that keeps the item itself may take the hash of another copy, so the item is given once.
                let Some(own) = actor(now, r.hash) else {
                    assert!(actor(now, t).is_none() && l.refs.iter().any(|o| o.hash != r.hash && actor(now, o.hash).is_some()), "{} ({}) is gone from {f}", l.name, r.hash);
                    legacy += 1;
                    *why.entry("shares the hash of another copy").or_insert(0) += 1;
                    continue;
                };
                let Some(tw) = actor(now, t) else {
                    legacy += 1;
                    *why.entry(place::twinable(was, r.hash).err().unwrap_or("it could have had one")).or_insert(0) += 1;
                    assert_eq!(now_rows.get(&r.hash), Some(&24), "{} keeps the item itself, so its row is permanent", l.name);
                    assert!(own.get(place::PRESENCE).is_none() || old.get(place::PRESENCE).is_some(), "{}", l.name);
                    continue;
                };
                twins += 1;
                flags.insert(flag.clone());
                let k: &'static Kind = kind_of(old.get("Gyaml").and_then(|v| v.as_str()).unwrap()).unwrap();
                kinds.insert(k.from);
                // The actor of the game: only a presence condition was added.
                let mut bare: Node = own.clone();
                assert_eq!(bare.get(place::PRESENCE), Some(&place::after(&flag)), "{}", l.name);
                bare.remove(place::PRESENCE);
                assert_eq!(&bare, old, "{}", l.name);
                // Its refill row as the game has it: 88, or none for a `_Respawn` pot.
                assert_eq!(now_rows.get(&r.hash), stock_rows.get(&r.hash), "{} keeps its refill", l.name);
                assert!(matches!(stock_rows.get(&r.hash), Some(&88) | None), "{} ({})", l.name, r.hash);
                // The twin: the same spot, the gold class, gone once the flag is on.
                assert_eq!(tw.get("Gyaml").and_then(|v| v.as_str()), Some(k.name().as_str()), "{}", l.name);
                assert_eq!(tw.get(place::PRESENCE), Some(&place::before(&flag)), "{}", l.name);
                for same in ["Translate", "Rotate", "Scale", "SRTHash", "IsPhysicsStable"] {
                    assert_eq!(tw.get(same), old.get(same), "{} {same}", l.name);
                }
                assert!(bools.contains(&crate::ap::saved::hash(&flag)), "{flag}");
                assert_eq!((stock_rows.get(&t), stock_rows.get(&pick_hash(r.hash))), (None, None));
                // The twin drops what the actor of the game drops, and nothing saves that it broke.
                assert_eq!(tw.get("Dynamic"), old.get("Dynamic"), "{}", l.name);
                assert_eq!(now_rows.get(&t), None, "{}", l.name);
                if l.name.starts_with("KF ") && l.kind == "rock" {
                    ring += usize::from(place::claimed(was, r.hash));
                }
                // The item is a pickup that only the logic creates, and taking it is saved for good.
                let pk: &Node = actor(now, pick_hash(r.hash)).unwrap_or_else(|| panic!("{} reveals nothing", l.name));
                assert_eq!(pk.get(place::PRESENCE), Some(&place::before(&flag)), "{}", l.name);
                assert!(pk.get("Gyaml").and_then(|v| v.as_str()).is_some_and(|g| !g.is_empty() && kind_of(g).is_none()), "{}", l.name);
                let item: &str = pk.get("Gyaml").and_then(|v| v.as_str()).unwrap();
                items.insert(item.to_string());
                let motion: Option<&Node> = pk.get("Dynamic").and_then(|d| d.get(place::MOTION));
                assert_eq!(motion, (!place::FIXED.contains(&item)).then_some(&Node::I32(place::PLAIN)), "{} {item}", l.name);
                let (a, b): ([f32; 3], [f32; 3]) = (seat(k, crate::difficulty::ambush::vec3(old, "Translate").unwrap()), crate::difficulty::ambush::vec3(pk, "Translate").unwrap());
                assert!(a[0] == b[0] && a[2] == b[2] && b[1] >= a[1] && b[1] < a[1] + 1.5, "{} {a:?} {b:?}", l.name);
                assert_eq!(pk.get("Dynamic").and_then(|d| d.get(place::ROOM)), old.get("Dynamic").and_then(|d| d.get(place::ROOM)), "{}", l.name);
                assert_eq!(now_rows.get(&pick_hash(r.hash)), Some(&24), "{}", l.name);
                let (pm, pid): (String, String) = group_of(now, pick_hash(r.hash)).unwrap_or_else(|| panic!("the pickup of {} is in no logic group", l.name));
                assert_eq!(Some(pm), group_of(now, t).map(|g| g.0));
                // The logic group names the twin, and its graph sets this flag when the twin dies.
                let (module, id): (String, String) = group_of(now, t).unwrap_or_else(|| panic!("{} is in no logic group", l.name));
                // A breakable the scene steers stays in its group, which runs a copy with the twin.
                match place::claim(was, r.hash) {
                    Some(c) => {
                        steered += 1;
                        assert_eq!(group_of(now, r.hash), Some((module.clone(), c.id.clone())), "{}", l.name);
                        assert_ne!(module, c.module);
                    }
                    None => assert!(group_of(now, r.hash).is_none(), "{}", l.name),
                }
                let gp: String = graph_of(&module);
                if !graphs.contains_key(&gp) {
                    assert!(m.own(&gp), "{gp} was not written");
                    assert!(!m.rf.has(&gp).unwrap());
                    assert!(rst.get(&gp).is_some(), "{gp} has no size");
                    let a: Ainb = Ainb::parse(&fs::read(m.base.join(&gp)).unwrap()).unwrap();
                    assert!(crate::ainb::audit(&a).is_empty());
                    graphs.insert(gp.clone(), logic::wired(&a));
                }
                assert!(graphs[&gp].contains(&logic::Member { id: id.clone(), pick: pid.clone(), flag: flag.clone() }), "{} {id} {pid} {flag}", l.name);
                assert!(graphs[&gp].len() <= logic::CHUNK);
            }
        }
        if twins > before.0 && legacy > before.1 {
            mixed.insert(l.name.clone());
        }
    }
    eprintln!("gold twins: {} locations with several copies, {} of them mixed: {:?}", ages, mixed.len(), mixed.iter().take(12).collect::<Vec<_>>());
    eprintln!("gold twins: {twins} twins, {legacy} without one {why:?}, {} flags, {} graphs, kinds {kinds:?}", flags.len(), graphs.len());
    eprintln!("gold twins: {steered} of them are steered by the scene, {ring} rocks of the Kokiri ring");
    assert!(steered >= 20 && ring >= 8, "{steered} {ring}");
    // Every item is a standard pickup; all but the listed ones have a body that can fall.
    let mut still: Vec<String> = Vec::new();
    for a in &items {
        let pool = crate::pickup_pack::build::pool_of(&[crate::sarc::parse(&m.read(&pack_of(a))).unwrap()]).unwrap();
        let c = crate::pickup_pack::closure::chain(&pool, a).unwrap();
        if !crate::pickup_pack::kit::falls(&pool, &c).unwrap() {
            still.push(a.clone());
        }
    }
    eprintln!("gold twins: {} kinds of items, {} cannot fall: {still:?}", items.len(), still.len());
    assert!(still.iter().all(|a| place::FIXED.contains(&a.as_str())), "{still:?}");
    assert!(twins > 400, "{twins}");
    assert!(legacy * 4 < twins, "{legacy} of {} keep the old behaviour", twins + legacy);
    assert!(!why.contains_key("it could have had one"));
    // Every used class ships its pack, its rows, its model and its texture, each with a size.
    let info: Byml = Byml::parse(&m.read(ACTOR_INFO)).unwrap();
    let game: Byml = Byml::parse(&m.read(GAME_ACTOR_INFO)).unwrap();
    for k in super::KINDS.iter().filter(|k| kinds.contains(k.from)) {
        let name: String = k.name();
        for p in [pack_of(&name), look::model_file(&k.gold_project(), k.fmdb), tex_file(k.gold)] {
            assert!(m.own(&p), "{p} was not written");
            assert!(rst.get(&p).is_some(), "{p} has no size");
        }
        assert!(rst.get(&crate::pickup_pack::closure::actor_file(&name)).is_some());
        assert!(rst.get(&pack::info_path(&name)).is_some());
        assert_eq!(rows::find(&info, &name).and_then(|r| r.get(pack::PROJECT)).and_then(|v| v.as_str()), Some(k.gold_project().as_str()));
        assert!(rows::find(&game, &name).is_some_and(|r| r.get(rows::RESPAWN).is_none()), "{name} would save that it broke");
        for d in pack::DEATHS {
            assert!(rst.get(d).is_some(), "{d} has no size");
        }
        if m.rf.has(&look::attached(k.project)).unwrap() {
            assert!(m.own(&look::attached(&k.gold_project())), "{name}");
        }
    }
    assert!(rows::sorted(&info).unwrap() && rows::sorted(&game).unwrap());
    // Each id is unique in its group (a room placed twice repeats the game's ids in two groups),
    // and no hash is held twice.
    for (f, (now, _)) in &files {
        let mut hs: BS<u64> = BS::new();
        for a in now.root.get("Actors").and_then(|a| a.as_arr()).unwrap() {
            assert!(hash_of(a).is_none_or(|h| hs.insert(h)), "{f} holds a hash twice");
        }
        for gr in now.root.get(place::GROUPS).and_then(|a| a.as_arr()).unwrap_or(&[]) {
            if gr.get("Logic").and_then(|v| v.as_str()).is_some_and(|l| l.contains(logic::BASE)) {
                let mut ids: BS<String> = BS::new();
                for r in gr.get("References").and_then(|a| a.as_arr()).unwrap() {
                    assert!(ids.insert(r.get("Id").and_then(|v| v.as_str()).unwrap().to_string()), "{f}");
                }
            }
        }
    }
}
