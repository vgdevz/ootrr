use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::PathBuf as PB;

use super::actor::PROJECT;
use super::look::{attached, model, model_file, tex};
use super::{held_of, held_ring_of, item_of, painted, ring_of, Colors};
use crate::bfevfl::{Bf, Kind as Ev, Val};
use crate::byml::{Byml, Node};
use crate::dungeon_credit::DROP;
use crate::dungeon_packs::Kind;
use crate::modpack::Host;
use crate::pickup_pack::closure::{actor_file, chain, norm};
use crate::pickup_pack::pack_of;
use crate::pickup_pack::rows::{self, ACTOR_INFO, GAME_ACTOR_INFO, POUCH_INFO};
use crate::placement::{banc_files, hash_of};
use crate::romfs::Romfs;
use crate::rsizetable::{Rst, TABLE_PATH};
use crate::sarc::{self, Entry};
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

    fn table(&mut self, path: &str) -> Byml {
        Byml::parse(&self.read(path)).unwrap()
    }

    fn stock(&mut self, path: &str) -> Byml {
        Byml::parse(&self.rf.read_zs(path).unwrap()).unwrap()
    }
}

impl Drop for Mod {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.load);
    }
}

fn text<'a>(n: &'a Node, k: &str) -> &'a str {
    n.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

fn wide(small: &str, boss: &str) -> Settings {
    let mut s: Settings = Settings::default();
    for (k, v) in [
        ("shuffle_smallkeys", small),
        ("shuffle_bosskeys", boss),
        ("shuffle_ganon_bosskey", boss),
        ("shuffle_chests", "all"),
        ("shuffle_freestanding_items", "all"),
        ("shuffle_pots", "all"),
        ("shuffle_crates", "all"),
        ("shuffle_skulltulas", "all"),
        ("shuffle_rewards", "supported"),
        ("shuffle_songs", "anywhere"),
        (crate::shops::plan::SETTING, "deals_4"),
        (crate::shops::plan::PRICES, "affordable"),
    ] {
        s.set(k, Value::s(v)).unwrap();
    }
    for k in ["shuffle_boss_hearts", "shuffle_scrubs_a", "shuffle_scrubs_b", "shuffle_cows"] {
        s.set(k, Value::Bool(true)).unwrap();
    }
    s
}

fn real() -> Option<PB> {
    let p: PB = ootrr_game::test_romfs::path();
    if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
        eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
        return None;
    }
    Some(p)
}

fn build(root: &PB, d: &Data, s: &Settings, seed: &str, at: &[(&str, &str)]) -> (Mod, Generated) {
    let plando: Vec<crate::slice::plando::Entry> = at.iter().map(|(l, i)| crate::slice::plando::parse(&format!("{l}={i}")).unwrap()).collect();
    let g: Generated = generate_data(d, s, seed, &GenOpts { plando, ..GenOpts::default() }).unwrap();
    let tag: String = seed.replace(' ', "_");
    let load: PB = std::env::temp_dir().join(format!("ootrr_key_colors_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&load);
    let b = crate::slice::edit::build_for(&g.seed_file, root, &load, &tag, Host::Hookshot).unwrap();
    (Mod { rf: Romfs::open(root).unwrap(), base: b.root.join("romfs"), load }, g)
}

fn plain(kind: Kind, item: &str) -> bool {
    item == kind.vanilla()
}

fn maps(m: &mut Mod, d: &Data, g: &Generated, seen: &mut BM<String, usize>) {
    let names: BS<String> = (Colors { small: true, boss: true, rings: 0 }).painted().into_iter().filter_map(|(p, _)| item_of(p)).collect();
    let spots: BM<u64, (&str, &str)> = g
        .seed_file
        .placements
        .iter()
        .filter_map(|(l, i)| d.cat.by_name(l).map(|c| (c, l, i)))
        .flat_map(|(c, l, i)| c.refs.iter().map(move |r| (r.hash, (l.as_str(), i.as_str()))))
        .collect();
    for f in banc_files(&m.rf).unwrap() {
        let y: Byml = m.table(&f);
        for a in y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[]) {
            assert_ne!(text(a, "Gyaml"), "Obj_Dungeon_SmallKey", "{f} {:?}", hash_of(a));
            let Some(x) = a.get("Dynamic") else { continue };
            let drop: &str = text(x, DROP);
            assert!(![Kind::Small, Kind::Boss].iter().any(|k| plain(*k, drop)), "{f} {:?} holds a plain {drop}", hash_of(a));
            if !names.contains(drop) {
                continue;
            }
            *seen.entry(drop.to_string()).or_insert(0) += 1;
            if let Some((loc, item)) = hash_of(a).and_then(|h| spots.get(&h)) {
                let want: Option<String> = crate::dungeon_packs::of(d, item).and_then(item_of);
                assert_eq!(want.as_deref(), Some(drop), "{loc} holds {item}");
            }
        }
    }
}

fn actors(m: &mut Mod) -> BM<String, String> {
    let projects: BM<&str, Kind> = [Kind::Small, Kind::Boss].into_iter().map(|k| (model(k), k)).collect();
    let (stock, y): (Byml, Byml) = (m.stock(ACTOR_INFO), m.table(ACTOR_INFO));
    let mut out: BM<String, String> = BM::new();
    for r in y.root.as_arr().unwrap() {
        let (id, fmdb): (&str, &str) = (rows::id(r).unwrap(), text(r, "FmdbName"));
        if rows::find(&stock, id).is_some() || !projects.contains_key(fmdb) {
            continue;
        }
        assert_ne!(text(r, PROJECT), fmdb, "{id} shows a plain key");
        out.insert(id.to_string(), text(r, PROJECT).to_string());
    }
    out
}

fn packs(m: &mut Mod, shown: &BM<String, String>) {
    let rst: Rst = Rst::parse(&m.read(TABLE_PATH)).unwrap();
    let others: Vec<Byml> = [GAME_ACTOR_INFO, POUCH_INFO].iter().map(|t| m.table(t)).collect();
    let mut infos: BM<String, Vec<u8>> = BM::new();
    for (name, project) in shown {
        assert!(others.iter().all(|y| rows::find(y, name).is_some()), "{name}");
        let es: Vec<Entry> = sarc::parse(&m.read(&pack_of(name))).unwrap();
        assert!(rst.get(&pack_of(name)).is_some(), "{name}");
        for e in &es {
            assert!(rst.get(&e.name).is_some_and(|n| n as usize >= e.data.len()), "{name} {}", e.name);
        }
        let p = crate::pickup_pack::build::pool_of(&[es]).unwrap();
        let file: String = chain(&p, name).unwrap().comps.get("ModelInfoRef").and_then(|r| norm(r)).unwrap();
        assert_eq!(p.byml(&file).unwrap().root.get(PROJECT).and_then(|v| v.as_str()), Some(project.as_str()), "{name}");
        let bytes: Vec<u8> = p.get(&file).unwrap().to_vec();
        assert_eq!(infos.entry(file).or_insert_with(|| bytes.clone()), &bytes, "{name} changes a file other packs share");
        assert!(p.get(&actor_file(name)).is_some());
    }
}

fn models(m: &mut Mod, c: Colors) {
    let rst: Rst = Rst::parse(&m.read(TABLE_PATH)).unwrap();
    for kind in [Kind::Small, Kind::Boss] {
        for (p, _) in painted(kind) {
            let (project, fmdb): (String, &str) = (item_of(p).unwrap(), model(kind));
            let mut files: Vec<(String, String)> = vec![
                (model_file(&project, fmdb), model_file(fmdb, fmdb)),
                (tex_file(&tex(p).unwrap()), tex_file(super::look::source_tex(kind))),
            ];
            if kind == Kind::Small {
                files.push((attached(&project), attached(fmdb)));
            }
            for (f, peer) in files {
                assert_eq!(m.own(&f), c.on(kind), "{f}");
                if c.on(kind) {
                    assert_eq!(rst.get(&f), rst.get(&peer), "{f}");
                    assert!(rst.get(&f).is_some(), "{f}");
                }
            }
        }
    }
}

fn flows(m: &mut Mod, known: &BM<String, String>, seen: &mut BM<String, usize>) {
    let dir: PB = m.base.join("Event/EventFlow");
    let names: Vec<String> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    let helds: BS<String> = painted(Kind::Small).into_iter().filter_map(|(p, _)| held_of(p)).collect();
    for n in names {
        let b: Bf = Bf::parse(&m.read(&format!("Event/EventFlow/{n}"))).unwrap();
        for f in &b.flows {
            for e in &f.events {
                let Ev::Sub { flow, entry, params: Some(c), .. } = &e.kind else { continue };
                for (k, v) in &c.items {
                    let Val::Str(v) = v else { continue };
                    if k != "ActorName" {
                        continue;
                    }
                    let window: bool = flow == "GetPouchContent" && entry == "DisplayGetByActorName";
                    assert!(window || ![Kind::Small, Kind::Boss].iter().any(|x| plain(*x, v)), "{n} {} hands {v} to {flow}:{entry}", e.name);
                    if v.starts_with(super::HELD) {
                        assert!(helds.contains(v) && entry.starts_with(crate::item_window::KEY_PREFIX), "{n} {} {v} {entry}", e.name);
                    }
                    if v.starts_with(super::HELD) || v.starts_with(super::ITEM_BOSS) || v.starts_with(super::ITEM_SMALL) {
                        assert!(known.contains_key(v), "{n} {} gives {v}, which has no actor", e.name);
                        *seen.entry(format!("flow {v}")).or_insert(0) += 1;
                    }
                }
            }
        }
    }
}

fn audit(m: &mut Mod, d: &Data, g: &Generated) {
    let c: Colors = Colors { small: true, boss: true, rings: 0 };
    let mut seen: BM<String, usize> = BM::new();
    maps(m, d, g, &mut seen);
    let shown: BM<String, String> = actors(m);
    packs(m, &shown);
    models(m, c);
    flows(m, &shown, &mut seen);
    let pouch: Byml = m.table(POUCH_INFO);
    for (p, _) in c.painted() {
        let deal: Option<&Node> = rows::find(&pouch, &item_of(p).unwrap()).unwrap().get(rows::DEAL);
        assert_eq!(deal.and_then(|v| v.as_str()), Some(rows::QUIET_DEAL), "{}", p.name());
    }
    let mut classes: BM<&str, usize> = BM::new();
    for (loc, item) in &g.seed_file.placements {
        let Some(p) = crate::dungeon_packs::of(d, item).filter(|p| super::of(*p).is_some()) else { continue };
        let (class, want): (&str, Option<String>) = match crate::dungeon_packs::spot(d, loc) {
            Some(_) => ("pickup", Some(p.name())),
            None if crate::slice::skulls::is_skull(d, loc) => ("skull", Some(crate::slice::key_spots::dungeon_pick(d, item).unwrap().hang())),
            None if d.flow.by_name(loc).is_some() => ("event", item_of(p)),
            None => ("chest", item_of(p)),
        };
        *classes.entry(class).or_insert(0) += 1;
        assert_eq!(want.as_ref().and_then(|w| shown.get(w)), item_of(p).as_ref(), "{loc} ({class}) holds {item}, shown as {want:?}");
    }
    assert!(classes.len() >= 3 && seen.len() >= 3, "{classes:?} {seen:?}");
}

pub(crate) fn rings(root: &std::path::Path, base: &std::path::Path, d: &Data, placements: &BM<String, String>, tint: bool) {
    use crate::dungeon_packs::Pack;
    let mut m: Mod = Mod { rf: Romfs::open(root).unwrap(), base: base.to_path_buf(), load: PB::new() };
    let rst: Rst = Rst::parse(&m.read(TABLE_PATH)).unwrap();
    let y: Byml = m.table(ACTOR_INFO);
    let others: Vec<Byml> = [GAME_ACTOR_INFO, POUCH_INFO].iter().map(|t| m.table(t)).collect();
    let project = |name: &str| rows::find(&y, name).map(|r| text(r, PROJECT).to_string());
    let mut drops: BM<u64, String> = BM::new();
    for f in banc_files(&m.rf).unwrap() {
        for a in m.table(&f).root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[]) {
            if let (Some(h), Some(x)) = (hash_of(a), a.get("Dynamic")) {
                drops.insert(h, text(x, DROP).to_string());
            }
        }
    }
    let flows: Vec<Vec<u8>> = fs::read_dir(m.base.join("Event/EventFlow")).unwrap().map(|e| fs::read(e.unwrap().path()).unwrap()).map(|z| m.rf.zs.decompress(&z).unwrap()).collect();
    let said = |n: &str| flows.iter().any(|b| b.windows(n.len()).any(|w| w == n.as_bytes()));
    let mut ringed: BS<&'static str> = BS::new();
    let mut classes: BM<&str, usize> = BM::new();
    for (loc, item) in placements {
        let Some(r) = crate::key_rings::of_item(item) else { continue };
        let p: Pack = Pack { kind: Kind::Small, dungeon: r.data };
        let (ring, held): (String, String) = (ring_of(p).unwrap(), held_ring_of(p).unwrap());
        let key: String = crate::key_rings::key_name(r.logic);
        ringed.insert(r.data);
        let class: &str = if crate::dungeon_packs::spot(d, loc).is_some() {
            assert_eq!(project(&p.name()).as_deref(), Some(ring.as_str()), "{loc}");
            "pickup"
        } else if crate::slice::skulls::is_skull(d, loc) {
            let kit: String = crate::slice::key_spots::dungeon_pick(d, &key).unwrap().hang();
            assert_eq!(project(&kit).as_deref(), Some(ring.as_str()), "{loc} {kit}");
            "skull"
        } else if d.flow.by_name(loc).is_some() {
            assert!(said(&ring) || said(&held), "{loc}: no event hands out {ring}");
            "event"
        } else {
            let seen: Vec<&String> = d.cat.by_name(loc).unwrap().refs.iter().filter_map(|x| drops.get(&x.hash)).collect();
            assert!(!seen.is_empty() && seen.iter().all(|s| **s == ring), "{loc} shows {seen:?}");
            "chest"
        };
        *classes.entry(class).or_insert(0) += 1;
    }
    assert!(!ringed.is_empty() && classes.contains_key("chest"), "{classes:?}");
    let key_file: String = model_file(model(Kind::Small), model(Kind::Small));
    let key: Vec<u8> = m.rf.read_zs(&key_file).unwrap();
    for (p, _) in painted(Kind::Small) {
        let (ring, held): (String, String) = (ring_of(p).unwrap(), held_ring_of(p).unwrap());
        let on: bool = ringed.contains(p.dungeon);
        for n in [&ring, &held] {
            assert_eq!(rows::find(&y, n).is_some(), on, "{n}");
            assert_eq!(m.own(&pack_of(n)), on, "{n}");
            assert!(others.iter().all(|t| rows::find(t, n).is_some() == on), "{n}");
        }
        for n in [item_of(p).unwrap(), held_of(p).unwrap()] {
            assert_eq!(rows::find(&y, &n).is_some(), tint && !on, "{n}");
        }
        let file: String = model_file(&ring, model(Kind::Small));
        assert_eq!((m.own(&file), m.own(&attached(&ring))), (on, on), "{file}");
        assert_eq!(m.own(&tex_file(&tex(p).unwrap())), tint, "{}", p.name());
        if !on {
            continue;
        }
        let b: Vec<u8> = m.read(&file);
        let shapes: crate::fres::model::Model = crate::fres::model::read(&b).unwrap();
        assert_eq!((shapes.ns, shapes.nm), (if tint { super::ring::SPARE } else { super::ring::KEYS } + 1, 1), "{file}");
        let named = |t: &str| b.windows(t.len()).any(|w| w == t.as_bytes());
        assert_eq!((named(super::look::SMALL_TEX), named(&tex(p).unwrap())), (!tint, tint), "{file}");
        let (own, peer): (u64, u64) = (rst.get(&file).unwrap() as u64, rst.get(&key_file).unwrap() as u64);
        assert!(own >= peer + (b.len() - key.len()) as u64 + super::ring::SPARE as u64 * (peer - key.len() as u64), "{file} {own} {peer}");
        assert_eq!(rst.get(&attached(&ring)), rst.get(&attached(model(Kind::Small))), "{ring}");
        let r: &Node = rows::find(&y, &ring).unwrap();
        let stock: &Node = rows::find(&y, Kind::Small.vanilla()).unwrap();
        assert_ne!(r.get("ModelAabbMax"), stock.get("ModelAabbMax"), "{ring}");
    }
}

#[test]
fn every_key_in_a_keysanity_mod_wears_its_dungeon_s_colour() {
    let Some(root) = real() else { return };
    let d: Data = Data::load().unwrap();
    let (mut m, g): (Mod, Generated) = build(&root, &d, &wide("keysanity", "keysanity"), "key colours 2", &[]);
    audit(&mut m, &d, &g);
    let shelves: usize = m.table(ACTOR_INFO).root.as_arr().unwrap().iter().filter(|r| rows::id(r).is_some_and(|i| i.starts_with("Shop_OOTRR_")) && text(r, PROJECT).starts_with(super::ITEM_SMALL)).count();
    assert!(shelves > 0, "no shop sells a key in this seed, pick another one");
}

#[test]
fn the_freestanding_keys_at_home_are_coloured_too() {
    let Some(root) = real() else { return };
    let d: Data = Data::load().unwrap();
    let homes: [(&str, &str); 2] = [("Bottom of the Well Freestanding Key", "Small Key (Bottom of the Well)"), ("Shadow Temple Bombable Skull Freestanding Key", "Small Key (Shadow Temple)")];
    let (mut m, g): (Mod, Generated) = build(&root, &d, &wide("keysanity", "keysanity"), "home spots 2", &homes);
    audit(&mut m, &d, &g);
    for (_, item) in homes {
        let n: String = crate::dungeon_packs::of(&d, item).unwrap().name();
        for flow in ["Dm_SY_Get", "Dm_SY_Get_WithoutPlayer"] {
            let raw: Vec<u8> = m.read(&format!("Event/EventFlow/{flow}.bfevfl.zs"));
            assert!(raw.windows(n.len()).any(|w| w == n.as_bytes()), "{flow} does not credit {n}");
        }
    }
}

#[test]
fn only_the_kind_that_can_leave_its_dungeon_is_coloured() {
    let Some(root) = real() else { return };
    let d: Data = Data::load().unwrap();
    let (mut m, _): (Mod, Generated) = build(&root, &d, &wide("dungeon", "keysanity"), "boss keys only 3", &[]);
    models(&mut m, Colors { small: false, boss: true, rings: 0 });
    let y: Byml = m.table(ACTOR_INFO);
    for (p, _) in (Colors { small: true, boss: true, rings: 0 }).painted() {
        for n in [item_of(p), held_of(p)].into_iter().flatten() {
            let boss: bool = p.kind == Kind::Boss;
            assert_eq!((rows::find(&y, &n).is_some(), m.own(&pack_of(&n))), (boss, boss), "{n}");
        }
    }
    let mut left: BM<String, usize> = BM::new();
    for f in banc_files(&m.rf).unwrap() {
        for a in m.table(&f).root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[]) {
            *left.entry(a.get("Dynamic").map_or("", |x| text(x, DROP)).to_string()).or_insert(0) += 1;
        }
    }
    assert!(left.contains_key(Kind::Small.vanilla()) && !left.contains_key(Kind::Boss.vanilla()));
    assert!(left.keys().any(|k| k.starts_with(super::ITEM_BOSS)) && !left.keys().any(|k| k.starts_with(super::ITEM_SMALL)));
}
