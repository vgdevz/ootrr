use std::collections::{BTreeMap as BM, BTreeSet as BS, HashMap as HM};
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use ootrr_core::byml::{Byml, Node};
use ootrr_core::difficulty::extras;
use ootrr_core::error::Res;
use ootrr_core::json::{self as js, Json};
use ootrr_core::logic_json::{Json as Lj, parse as parse_logic};
use ootrr_core::pot_slice::data::Kind;
use ootrr_core::slice::world_files;
use ootrr_core::spots::overrides;

use crate::gs::{self, Area, Class, Count, Loaded, Paths, Said};
use crate::horde;
use crate::land::Land;
use crate::library::{self, Library};
use crate::logic_win;
use crate::maps::{self, Def};
use crate::solid::Hit;

const CAT_LOCS: &str = include_str!("../../data/locations.json");
const CAT_POTS: &str = include_str!("../../data/pots_catalog.json");
const CAT_POTS_REMAKE: &str = include_str!("../../data/pots_remake.json");
const CAT_FREE_REMAKE: &str = include_str!("../../data/free_remake.json");
const CAT_ROCKS: &str = include_str!("../../data/rocks_catalog.json");

pub const SKULL: &str = "Enemy_Skulltula_Gold";
pub const NOCTURNAL: &str = "Enemy_Skulltula_Gold_Nocturnal";
pub const BOX: &str = "Obj_BrokenBox_A_";
pub const TREE: &str = "Obj_Tree_";
pub const NEAR: f64 = 4.0;
pub const GROUND_HIGH: f64 = 2.0;
pub const RANGED_LOW: f64 = 3.5;
pub const FLOOR_SLACK: f64 = 0.25;
pub const ON_FLOOR: f64 = 1.5;
pub const WALL_STEP: f64 = 0.6;
pub const WALL_DROP: f64 = 0.15;
pub const RANGED: [&str; 6] = ["Boomerang", "Hookshot", "Longshot", "can_use_projectile", "Bow", "Slingshot"];
const KINDS: [&str; 2] = ["Static", "Dynamic"];

#[derive(Clone, Debug)]
pub struct Skull {
    pub hash: u64,
    pub file: String,
    pub map: String,
    pub pos: [f64; 3],
    pub rot: [f64; 3],
    pub room: Option<i32>,
    pub nocturnal: bool,
}

#[derive(Default)]
pub struct Index {
    pub skulls: Vec<Skull>,
    pub notes: Vec<String>,
}

pub struct Thing {
    pub hash: u64,
    pub gyaml: String,
    pub file: String,
    pub pos: [f64; 3],
    pub rot: [f64; 3],
    pub room: Option<i32>,
}

pub struct Group {
    pub logic: String,
    pub refs: Vec<u64>,
}

#[derive(Default)]
pub struct Site {
    pub things: Vec<Thing>,
    pub groups: Vec<Group>,
}

fn hash_of(a: &Node) -> Option<u64> {
    match a.get("Hash")? {
        Node::U64(h) => Some(*h),
        Node::I64(h) => Some(*h as u64),
        Node::U32(h) => Some(*h as u64),
        _ => None,
    }
}

fn gyaml(a: &Node) -> &str {
    a.get("Gyaml").and_then(Node::as_str).unwrap_or("")
}

fn three(a: &Node, k: &str) -> [f64; 3] {
    maps::vec3(a.get(k)).unwrap_or([0.0; 3])
}

fn nocturnal(a: &Node) -> bool {
    a.get("Dynamic").and_then(|d| d.get(NOCTURNAL)) == Some(&Node::Bool(true))
}

fn nums(v: [f64; 3]) -> Json {
    Json::Arr(v.iter().map(|x| Json::Num((x * 1000.0).round() / 1000.0)).collect())
}

fn room_json(r: Option<i32>) -> Json {
    r.map_or(Json::Null, |v| Json::Int(v as i64))
}

fn int(n: usize) -> Json {
    Json::Int(n as i64)
}

fn doc(lib: &mut Library, rel: &str) -> Res<Option<Node>> {
    match lib.fs.read_opt(rel)? {
        Some(b) => {
            let raw: Vec<u8> = if rel.ends_with(".zs") { lib.fs.unpack(&b)? } else { b };
            Ok(Some(Byml::view(&raw)?))
        }
        None => Ok(None),
    }
}

pub fn scan(lib: &mut Library) -> Index {
    let mut defs: Vec<Def> = lib.defs.clone();
    defs.sort_by_key(|d| d.variant);
    let mut seen: BS<String> = BS::new();
    let mut out: Index = Index::default();
    for d in defs {
        for k in KINDS {
            let rel: String = d.banc_rel(k);
            if !seen.insert(rel.clone()) {
                continue;
            }
            let n: Node = match doc(lib, &rel) {
                Ok(Some(n)) => n,
                Ok(None) => continue,
                Err(e) => {
                    out.notes.push(format!("{rel} can't be read: {e}"));
                    continue;
                }
            };
            for a in n.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
                if gyaml(a) != SKULL {
                    continue;
                }
                let Some(h) = hash_of(a) else {
                    continue;
                };
                out.skulls.push(Skull { hash: h, file: rel.clone(), map: d.base.clone(), pos: three(a, "Translate"), rot: three(a, "Rotate"), room: extras::room(a), nocturnal: nocturnal(a) });
            }
        }
    }
    out
}

pub fn files_of(lib: &Library, map: &str) -> Res<Vec<String>> {
    let d: Def = lib.def(map)?;
    Ok(KINDS.iter().map(|k| d.banc_rel(k)).collect())
}

fn siblings(file: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![file.to_string()];
    for (a, b) in [("_Static.", "_Dynamic."), ("_Dynamic.", "_Static.")] {
        if file.contains(a) {
            out.push(file.replace(a, b));
        }
    }
    out
}

pub fn site(lib: &mut Library, files: &[String]) -> Res<Site> {
    let mut s: Site = Site::default();
    for f in files {
        let Some(n) = doc(lib, f)? else {
            continue;
        };
        for a in n.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
            if let Some(h) = hash_of(a) {
                s.things.push(Thing { hash: h, gyaml: gyaml(a).to_string(), file: f.clone(), pos: three(a, "Translate"), rot: three(a, "Rotate"), room: extras::room(a) });
            }
        }
        for g in n.get("AiGroups").and_then(Node::as_arr).unwrap_or(&[]) {
            let refs: Vec<u64> = g
                .get("References")
                .and_then(Node::as_arr)
                .unwrap_or(&[])
                .iter()
                .filter_map(|r| match r.get("Reference") {
                    Some(Node::U64(h)) => Some(*h),
                    Some(Node::I64(h)) => Some(*h as u64),
                    _ => None,
                })
                .collect();
            let logic: String = g.get("Logic").and_then(Node::as_str).unwrap_or("").rsplit('/').next().unwrap_or("").to_string();
            s.groups.push(Group { logic, refs });
        }
    }
    Ok(s)
}

fn rooms(s: &Site) -> Vec<([f32; 3], i32)> {
    s.things.iter().filter_map(|t| Some((t.pos.map(|v| v as f32), t.room?))).collect()
}

pub fn room_at(s: &Site, p: [f64; 3]) -> Option<i32> {
    horde::room_near(&rooms(s), p.map(|v| v as f32))
}

fn container_kind(g: &str) -> Option<&'static str> {
    if g.starts_with(BOX) {
        Some("crate")
    } else if g.starts_with(TREE) {
        Some("tree")
    } else {
        None
    }
}

fn pool_of(d: &Json) -> Vec<Json> {
    d.get("pool").and_then(Json::as_arr).unwrap_or(&[]).to_vec()
}

fn id_of(s: &Json) -> &str {
    s.get("id").and_then(Json::as_str).unwrap_or("")
}

fn attached_by(pool: &[Json], target: u64) -> Vec<String> {
    let t: String = target.to_string();
    pool.iter().filter(|s| s.get("attach_hash").and_then(Json::as_str) == Some(t.as_str())).map(|s| id_of(s).to_string()).collect()
}

pub fn claimed_for(s: &Site, pool: &[Json], target: u64, own: &str) -> Vec<String> {
    let mut out: Vec<String> = s.groups.iter().filter(|g| g.refs.contains(&target)).map(|g| format!("AiGroup {}", g.logic)).collect();
    out.extend(attached_by(pool, target).into_iter().filter(|id| id != own).map(|id| format!("pool spot {id}")));
    out
}

pub fn decoy(file: &str) -> bool {
    horde::map_of(file).is_some_and(|m| horde::wanted(&m))
}

fn skull_json(k: &Skull) -> Json {
    Json::obj()
        .with("hash", k.hash.to_string().as_str().into())
        .with("file", k.file.as_str().into())
        .with("map_name", k.map.as_str().into())
        .with("pos", nums(k.pos))
        .with("rot", nums(k.rot))
        .with("room", room_json(k.room))
        .with("nocturnal", k.nocturnal.into())
}

fn skull_of<'a>(idx: &'a Index, hash: &str) -> Option<&'a Skull> {
    idx.skulls.iter().find(|s| s.hash.to_string() == hash)
}

fn soil(c: &Class) -> bool {
    c.gimmick.as_deref() == Some(gs::SOIL)
}

pub fn area_files(idx: &Index, cls: &[Class]) -> BM<String, BS<String>> {
    let mut out: BM<String, BS<String>> = BM::new();
    for c in cls {
        if let Some(k) = skull_of(idx, &c.hash) {
            out.entry(c.area.clone()).or_default().extend(siblings(&k.file));
        }
    }
    out
}

pub fn area_maps(idx: &Index, cls: &[Class]) -> BM<String, Vec<String>> {
    let mut out: BM<String, Vec<String>> = BM::new();
    for c in cls {
        if let Some(k) = skull_of(idx, &c.hash) {
            let maps: &mut Vec<String> = out.entry(c.area.clone()).or_default();
            if !maps.contains(&k.map) {
                maps.push(k.map.clone());
            }
        }
    }
    out
}

fn area_json(a: &Area, c: &Count, maps: &[String], files: Option<&BS<String>>) -> Json {
    Json::obj()
        .with("area", a.area.as_str().into())
        .with("quota", int(a.quota))
        .with("vanilla_count", int(a.quota))
        .with("excluded_count", int(c.excluded))
        .with("custom_count", int(c.custom))
        .with("pool_count", int(c.pool()))
        .with("regions", Json::strs(a.regions.iter().map(String::as_str)))
        .with("maps", Json::strs(maps.iter().map(String::as_str)))
        .with("files", Json::strs(files.map(|f| f.iter().map(String::as_str).collect::<Vec<&str>>()).unwrap_or_default()))
}

pub fn state(idx: Option<&Index>, l: &Loaded, p: &Paths, why: &str) -> Json {
    let known: Vec<Area> = gs::areas(&l.classes);
    let counts: Vec<Count> = gs::counts(&l.doc, &known);
    let out: BS<String> = gs::excluded(&l.doc);
    let maps: BM<String, Vec<String>> = idx.map(|i| area_maps(i, &l.classes)).unwrap_or_default();
    let files: BM<String, BS<String>> = idx.map(|i| area_files(i, &l.classes)).unwrap_or_default();
    let areas: Vec<Json> = known.iter().zip(&counts).map(|(a, c)| area_json(a, c, maps.get(&a.area).map(Vec::as_slice).unwrap_or(&[]), files.get(&a.area))).collect();
    let mut rows: Vec<Json> = Vec::new();
    for c in &l.classes {
        let mut r: Json = c.row.clone();
        r.put("area", c.area.as_str().into());
        match idx.and_then(|i| skull_of(i, &c.hash)) {
            Some(k) => {
                r.put("file", k.file.as_str().into());
                r.put("map_name", k.map.as_str().into());
                r.put("pos", nums(k.pos));
                r.put("rot", nums(k.rot));
                r.put("room", room_json(k.room));
                r.put("nocturnal", k.nocturnal.into());
                r.put("decoy", decoy(&k.file).into());
            }
            None => {
                r.put("file", Json::Null);
                r.put("map_name", Json::Null);
                r.put("pos", Json::Null);
                r.put("room", Json::Null);
            }
        }
        r.put("excluded", out.contains(&c.hash).into());
        r.put("soil_fallback", soil(c).into());
        rows.push(r);
    }
    let custom: usize = pool_of(&l.doc).len();
    let excluded: usize = l.classes.iter().filter(|c| out.contains(&c.hash)).count();
    let mut notes: Vec<String> = idx.map(|i| i.notes.clone()).unwrap_or_default();
    if l.migrated {
        notes.push(format!("{} is format 1: it was read as a format 2 pool of {custom} custom spots, and Save writes it as format 2", gs::POSITIONS));
    }
    if !why.is_empty() {
        notes.push(why.to_string());
    }
    Json::obj()
        .with("areas", Json::Arr(areas))
        .with("classes", Json::Arr(rows))
        .with("positions", l.doc.clone())
        .with("version", l.version.as_str().into())
        .with("migrated", l.migrated.into())
        .with("paths", Json::obj().with("positions_path", Json::Str(gs::shown(&p.positions))).with("classes_path", Json::Str(gs::shown(&p.classes))))
        .with("counts", Json::obj().with("vanilla", int(l.classes.len())).with("custom", int(custom)).with("excluded", int(excluded)).with("pool", int(l.classes.len() - excluded + custom)).with("areas", int(known.len())))
        .with("game", idx.is_some().into())
        .with("notes", Json::strs(notes.iter().map(String::as_str)))
}

fn map_areas(idx: &Index, cls: &[Class], files: &[String]) -> Vec<String> {
    let mut tally: Vec<(String, usize)> = Vec::new();
    for k in idx.skulls.iter().filter(|k| files.contains(&k.file)) {
        let Some(c) = gs::class_of(cls, &k.hash.to_string()) else {
            continue;
        };
        match tally.iter_mut().find(|t| t.0 == c.area) {
            Some(t) => t.1 += 1,
            None => tally.push((c.area.clone(), 1)),
        }
    }
    tally.sort_by(|a, b| b.1.cmp(&a.1));
    tally.into_iter().map(|t| t.0).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct CatalogRef {
    pub files: Vec<String>,
    pub region: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnemyFallback {
    pub map: String,
    pub age: String,
    pub pos: [f64; 3],
    pub room: Option<i32>,
    pub region: String,
}

#[derive(Clone, Debug, Default)]
pub struct RegionCatalog {
    pub all_regions: Vec<String>,
    pub world_set: BS<String>,
    pub by_hash: HM<u64, Vec<CatalogRef>>,
    pub enemy_by_hash: HM<u64, String>,
    pub enemy_fallback: Vec<EnemyFallback>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RegionPoint {
    pub region: String,
    pub pos: [f64; 3],
    pub room: Option<i32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Inference {
    pub region: Option<String>,
    pub room_regions: Vec<String>,
    pub kind: &'static str,
}

fn read_cat(dir: Option<&P>, file: &str, fallback: &str) -> Res<Json> {
    let text: String = match dir.map(|d| d.join(file)).filter(|p| p.is_file()) {
        Some(p) => fs::read_to_string(&p)?,
        None => fallback.to_string(),
    };
    js::parse(&text)
}

fn str_set(d: &Json, key: &str) -> BS<String> {
    d.get(key).and_then(Json::as_arr).unwrap_or(&[]).iter().filter_map(Json::as_str).map(str::to_string).collect()
}

fn three_json(v: Option<&Json>) -> Option<[f64; 3]> {
    let [x, y, z] = v?.as_arr()? else {
        return None;
    };
    let (a, b, c): (f64, f64, f64) = (x.as_f64()?, y.as_f64()?, z.as_f64()?);
    (a.is_finite() && b.is_finite() && c.is_finite()).then_some([a, b, c])
}

fn load_world_regions(world_dir: Option<&P>) -> Res<(Vec<String>, BS<String>, HM<String, Vec<String>>)> {
    let mut all: Vec<String> = Vec::new();
    let mut set: BS<String> = BS::new();
    let mut locs: HM<String, Vec<String>> = HM::new();
    if let Some(dir) = world_dir {
        let w: logic_win::World = logic_win::load(dir)?;
        for (reg, _) in w.regions() {
            if set.insert(reg.clone()) {
                all.push(reg);
            }
        }
        for (name, hit) in w.all(logic_win::LOCATIONS) {
            locs.entry(name).or_default().push(hit.region);
        }
        return Ok((all, set, locs));
    }
    for t in world_files::all() {
        for r in parse_logic(t)?.as_arr().unwrap_or(&[]) {
            let Some(reg) = r.get("region_name").and_then(Lj::as_str) else {
                continue;
            };
            if set.insert(reg.to_string()) {
                all.push(reg.to_string());
            }
            for (name, _) in r.get("locations").and_then(Lj::as_obj).unwrap_or(&[]) {
                locs.entry(name.clone()).or_default().push(reg.to_string());
            }
        }
    }
    Ok((all, set, locs))
}

fn load_overrides(world_dir: Option<&P>, remake_dir: Option<&P>) -> Res<HM<String, String>> {
    let mut out: HM<String, String> = HM::new();
    let text: Option<String> = match remake_dir.map(|d| d.join("logic").join("spot_overrides.json")).filter(|p| p.is_file()) {
        Some(p) => Some(fs::read_to_string(&p)?),
        None if world_dir.is_none() => Some(overrides::JSON.to_string()),
        None => None,
    };
    let Some(raw) = text else {
        return Ok(out);
    };
    let d: Json = js::parse(&raw)?;
    for row in d.get("overrides").and_then(Json::as_arr).unwrap_or(&[]) {
        let Some(name) = row.get("name").and_then(Json::as_str).filter(|s| !s.is_empty()) else {
            continue;
        };
        let Some(reg) = row.get("region").and_then(Json::as_str).filter(|s| !s.is_empty()) else {
            continue;
        };
        out.insert(name.to_string(), reg.to_string());
    }
    Ok(out)
}

fn add_catalog(
    doc: &Json,
    fname: &str,
    skip_pots: &BS<String>,
    skip_own: &BS<String>,
    loc_regs: &HM<String, Vec<String>>,
    ov_regs: &HM<String, String>,
    by_hash: &mut HM<u64, Vec<CatalogRef>>,
) {
    for row in doc.get("locations").and_then(Json::as_arr).unwrap_or(&[]) {
        let name: &str = row.get("name").and_then(Json::as_str).unwrap_or("");
        let kind: &str = row.get("kind").and_then(Json::as_str).unwrap_or("");
        if skip_own.contains(name) || (fname == "locations.json" && Kind::of(kind).is_some() && skip_pots.contains(name)) {
            continue;
        }
        let regs: Vec<String> = if let Some(reg) = ov_regs.get(name) {
            vec![reg.clone()]
        } else if let Some(reg) = row.get("region").and_then(Json::as_str).filter(|s| !s.is_empty()) {
            vec![reg.to_string()]
        } else if let Some(list) = loc_regs.get(name) {
            list.clone()
        } else {
            Vec::new()
        };
        if regs.is_empty() {
            continue;
        }
        for rf in row.get("refs").and_then(Json::as_arr).unwrap_or(&[]) {
            let Some(h) = rf.get("hash").and_then(Json::as_str).and_then(|s| s.parse::<u64>().ok()) else {
                continue;
            };
            let files: Vec<String> = rf.get("files").and_then(Json::as_arr).unwrap_or(&[]).iter().filter_map(Json::as_str).map(str::to_string).collect();
            let list: &mut Vec<CatalogRef> = by_hash.entry(h).or_default();
            for reg in &regs {
                list.push(CatalogRef { files: files.clone(), region: reg.clone() });
            }
        }
    }
}

impl RegionCatalog {
    pub fn load(world_dir: Option<&P>, remake_dir: Option<&P>, modkit_data: Option<&P>) -> Res<RegionCatalog> {
        let (all_regions, world_set, loc_regs): (Vec<String>, BS<String>, HM<String, Vec<String>>) = load_world_regions(world_dir)?;
        let ov_regs: HM<String, String> = load_overrides(world_dir, remake_dir)?;
        let pots_doc: Json = read_cat(remake_dir, "pots_catalog.json", CAT_POTS)?;
        let pots_retire: BS<String> = str_set(&pots_doc, "retire");
        let mut pots_gone: BS<String> = pots_retire.clone();
        for row in pots_doc.get("locations").and_then(Json::as_arr).unwrap_or(&[]) {
            if let Some(n) = row.get("name").and_then(Json::as_str) {
                pots_gone.insert(n.to_string());
            }
        }
        let rocks_doc: Json = read_cat(remake_dir, "rocks_catalog.json", CAT_ROCKS)?;
        let rocks_retire: BS<String> = str_set(&rocks_doc, "retire");
        let locs_doc: Json = read_cat(remake_dir, "locations.json", CAT_LOCS)?;
        let pots_remake_doc: Json = read_cat(remake_dir, "pots_remake.json", CAT_POTS_REMAKE)?;
        let free_remake_doc: Json = read_cat(remake_dir, "free_remake.json", CAT_FREE_REMAKE)?;
        let empty: BS<String> = BS::new();
        let mut by_hash: HM<u64, Vec<CatalogRef>> = HM::new();
        add_catalog(&locs_doc, "locations.json", &pots_gone, &empty, &loc_regs, &ov_regs, &mut by_hash);
        add_catalog(&pots_doc, "pots_catalog.json", &empty, &pots_retire, &loc_regs, &ov_regs, &mut by_hash);
        add_catalog(&pots_remake_doc, "pots_remake.json", &empty, &empty, &loc_regs, &ov_regs, &mut by_hash);
        add_catalog(&free_remake_doc, "free_remake.json", &empty, &empty, &loc_regs, &ov_regs, &mut by_hash);
        add_catalog(&rocks_doc, "rocks_catalog.json", &empty, &rocks_retire, &loc_regs, &ov_regs, &mut by_hash);
        let mut enemy_by_hash: HM<u64, String> = HM::new();
        let mut enemy_fallback: Vec<EnemyFallback> = Vec::new();
        let ep_path: Option<PB> = modkit_data
            .map(|d| d.join("enemy_placements.json"))
            .filter(|p| p.is_file())
            .or_else(|| remake_dir.map(|d| d.join("enemy_placements.json")).filter(|p| p.is_file()));
        if let Some(p) = ep_path {
            let text: String = fs::read_to_string(&p)?;
            let doc: Json = js::parse(&text)?;
            for row in doc.as_arr().unwrap_or(&[]) {
                let Some(reg) = row.get("region").and_then(Json::as_str).filter(|s| !s.is_empty()) else {
                    continue;
                };
                let hex: Option<&str> = row.get("hash").and_then(Json::as_str).filter(|s| !s.is_empty());
                if let Some(h) = hex.and_then(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok()) {
                    enemy_by_hash.insert(h, reg.to_string());
                } else if let (Some(pos), Some(map)) = (three_json(row.get("pos")), row.get("map").and_then(Json::as_str)) {
                    let age: String = row.get("age").and_then(Json::as_str).unwrap_or("both").to_string();
                    let room: Option<i32> = row.get("room").and_then(Json::as_i64).and_then(|v| i32::try_from(v).ok());
                    enemy_fallback.push(EnemyFallback { map: map.to_string(), age, pos, room, region: reg.to_string() });
                }
            }
        }
        Ok(RegionCatalog { all_regions, world_set, by_hash, enemy_by_hash, enemy_fallback })
    }

    pub fn points(&self, def: Option<&Def>, idx: &Index, cls: &[Class], map: &str, files: &[String], st: &Site) -> Vec<RegionPoint> {
        let mut out: Vec<RegionPoint> = Vec::new();
        let mut seen_hash: BS<(u64, String)> = BS::new();
        for t in &st.things {
            let room: Option<i32> = t.room.or_else(|| room_at(st, t.pos));
            if let Some(refs) = self.by_hash.get(&t.hash) {
                for cr in refs {
                    if (cr.files.is_empty() || cr.files.iter().any(|f| f.eq_ignore_ascii_case(&t.file))) && seen_hash.insert((t.hash, cr.region.clone())) {
                        out.push(RegionPoint { region: cr.region.clone(), pos: t.pos, room });
                    }
                }
            }
            if let Some(reg) = self.enemy_by_hash.get(&t.hash)
                && seen_hash.insert((t.hash, reg.clone()))
            {
                out.push(RegionPoint { region: reg.clone(), pos: t.pos, room });
            }
        }
        for k in idx.skulls.iter().filter(|k| files.contains(&k.file)) {
            let h: String = k.hash.to_string();
            if let Some(c) = gs::class_of(cls, &h)
                && !c.region.is_empty()
                && seen_hash.insert((k.hash, c.region.clone()))
            {
                let room: Option<i32> = k.room.or_else(|| room_at(st, k.pos));
                out.push(RegionPoint { region: c.region.clone(), pos: k.pos, room });
            }
        }
        if !self.enemy_fallback.is_empty() {
            let map_age: &str = library::age(map);
            let mut seen_pos: BS<(String, [i64; 3], Option<i32>)> = out.iter().map(|p| (p.region.clone(), mm_pos(p.pos), p.room)).collect();
            for ef in &self.enemy_fallback {
                let map_ok: bool = ef.map == map || def.is_some_and(|d| ef.map == d.area && (d.base == d.body || d.base.starts_with(&d.area)));
                let age_ok: bool = map_age.is_empty() || ef.age == "both" || ef.age == map_age;
                if !map_ok || !age_ok {
                    continue;
                }
                let room: Option<i32> = ef.room.or_else(|| room_at(st, ef.pos));
                if seen_pos.insert((ef.region.clone(), mm_pos(ef.pos), room)) {
                    out.push(RegionPoint { region: ef.region.clone(), pos: ef.pos, room });
                }
            }
        }
        out
    }
}

fn mm_pos(p: [f64; 3]) -> [i64; 3] {
    [(p[0] * 1000.0).round() as i64, (p[1] * 1000.0).round() as i64, (p[2] * 1000.0).round() as i64]
}

fn ordered_regions<'a>(regs: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut counts: BM<&'a str, usize> = BM::new();
    for r in regs {
        *counts.entry(r).or_insert(0) += 1;
    }
    let mut ranked: Vec<(&'a str, usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    ranked.into_iter().map(|(r, _)| r.to_string()).collect()
}

pub fn room_regions_json(pts: &[RegionPoint]) -> Json {
    let mut by_room: BM<Option<i32>, Vec<&str>> = BM::new();
    for pt in pts {
        by_room.entry(pt.room).or_default().push(pt.region.as_str());
    }
    let mut out: Json = Json::obj();
    for (rm, list) in by_room {
        let key: String = rm.map_or_else(|| "null".to_string(), |r| r.to_string());
        let ord: Vec<String> = ordered_regions(list.into_iter());
        out.put(&key, Json::strs(ord.iter().map(String::as_str)));
    }
    out
}

pub fn infer_region(pts: &[RegionPoint], room: Option<i32>, at: [f64; 3], area_region: Option<String>) -> Inference {
    let room_regions: Vec<String> = ordered_regions(pts.iter().filter(|p| p.room == room).map(|p| p.region.as_str()));
    if room_regions.len() == 1 {
        return Inference { region: Some(room_regions[0].clone()), room_regions, kind: "unique_room" };
    }
    let nearest = |only_room: bool| -> Option<&RegionPoint> {
        pts.iter()
            .filter(|p| !only_room || p.room == room)
            .min_by(|a, b| gs::dist(a.pos, at).total_cmp(&gs::dist(b.pos, at)).then_with(|| a.region.cmp(&b.region)))
    };
    if room_regions.len() > 1
        && let Some(best) = nearest(true)
    {
        return Inference { region: Some(best.region.clone()), room_regions, kind: "nearest_check" };
    }
    if let Some(best) = nearest(false) {
        return Inference { region: Some(best.region.clone()), room_regions, kind: "nearest_check" };
    }
    Inference { region: area_region, room_regions, kind: "area_fallback" }
}

pub fn map_view(lib: &mut Library, idx: &Index, l: &Loaded, map: &str, cat: &RegionCatalog) -> Res<Json> {
    let def: Def = lib.def(map)?;
    let files: Vec<String> = files_of(lib, map)?;
    let s: Site = site(lib, &files)?;
    let pool: Vec<Json> = pool_of(&l.doc);
    let out: BS<String> = gs::excluded(&l.doc);
    let mut skulls: Vec<Json> = Vec::new();
    for k in idx.skulls.iter().filter(|k| files.contains(&k.file)) {
        let h: String = k.hash.to_string();
        let c: Option<&Class> = gs::class_of(&l.classes, &h);
        skulls.push(
            skull_json(k)
                .with("name", c.map_or("", |c| c.name.as_str()).into())
                .with("area", c.map_or(Json::Null, |c| c.area.as_str().into()))
                .with("region", c.map_or(Json::Null, |c| c.region.as_str().into()))
                .with("excluded", out.contains(&h).into())
                .with("soil_fallback", c.is_some_and(soil).into())
                .with("class", c.map_or(Json::Null, |c| c.row.clone())),
        );
    }
    let mut boxes: Vec<Json> = Vec::new();
    for t in &s.things {
        let Some(kind) = container_kind(&t.gyaml) else {
            continue;
        };
        let groups: Vec<Json> = s
            .groups
            .iter()
            .filter(|g| g.refs.contains(&t.hash))
            .map(|g| {
                let gs_in: Vec<String> = g.refs.iter().filter(|r| s.things.iter().any(|x| x.hash == **r && x.gyaml == SKULL)).map(|r| r.to_string()).collect();
                Json::obj().with("logic", g.logic.as_str().into()).with("gs", Json::strs(gs_in.iter().map(String::as_str)))
            })
            .collect();
        let by: Vec<String> = attached_by(&pool, t.hash);
        boxes.push(
            Json::obj()
                .with("hash", t.hash.to_string().as_str().into())
                .with("kind", kind.into())
                .with("gyaml", t.gyaml.as_str().into())
                .with("file", t.file.as_str().into())
                .with("pos", nums(t.pos))
                .with("rot", nums(t.rot))
                .with("room", room_json(t.room))
                .with("claimed", (!groups.is_empty() || !by.is_empty()).into())
                .with("groups", Json::Arr(groups))
                .with("pool_ids", Json::strs(by.iter().map(String::as_str))),
        );
    }
    let areas: Vec<String> = map_areas(idx, &l.classes, &files);
    let area: Option<&String> = areas.first();
    let regions: Vec<String> = area.and_then(|a| gs::areas(&l.classes).into_iter().find(|x| &x.area == a)).map(|a| a.regions).unwrap_or_default();
    let d: bool = files.first().is_some_and(|f| decoy(f));
    let pts: Vec<RegionPoint> = cat.points(Some(&def), idx, &l.classes, map, &files, &s);
    let room_regions: Json = room_regions_json(&pts);
    let region_points: Vec<Json> = pts.iter().map(|pt| Json::obj().with("region", pt.region.as_str().into()).with("pos", nums(pt.pos)).with("room", room_json(pt.room))).collect();
    Ok(Json::obj()
        .with("map", map.into())
        .with("area", area.map_or(Json::Null, |a| a.as_str().into()))
        .with("areas", Json::strs(areas.iter().map(String::as_str)))
        .with("default_file", files.first().map_or(Json::Null, |f| f.as_str().into()))
        .with("files", Json::strs(files.iter().map(String::as_str)))
        .with("regions", Json::strs(regions.iter().map(String::as_str)))
        .with("room_regions", room_regions)
        .with("all_regions", Json::strs(cat.all_regions.iter().map(String::as_str)))
        .with("region_points", Json::Arr(region_points))
        .with("decoy", d.into())
        .with("peaceful", (!d).into())
        .with("skulltulas", Json::Arr(skulls))
        .with("containers", Json::Arr(boxes)))
}

pub fn wall_foot(p: [f64; 3], facing_deg: f64) -> [f64; 3] {
    let r: f64 = facing_deg.to_radians();
    [p[0] + r.sin() * WALL_STEP, p[1], p[2] + r.cos() * WALL_STEP]
}

pub fn highest(ys: &[f64], top: f64, strict: bool) -> Option<f64> {
    ys.iter().copied().filter(|y| if strict { *y < top } else { *y <= top }).fold(None, |m: Option<f64>, y| Some(m.map_or(y, |v| v.max(y))))
}

fn floors_at(land: &mut Land, lib: &mut Library, x: f64, z: f64) -> Vec<f64> {
    land.near(lib, x, z);
    let hits: Vec<Hit> = land.solid.floors(x, z);
    hits.iter().map(|h| h.at[1]).collect()
}

pub fn floor_under(lib: &mut Library, map: &str, p: [f64; 3], facing_deg: Option<f64>, is_wall: bool) -> Res<Option<f64>> {
    let mut land: Land = Land::of(lib, map)?;
    if is_wall && let Some(f) = facing_deg {
        let q: [f64; 3] = wall_foot(p, f);
        let ys: Vec<f64> = floors_at(&mut land, lib, q[0], q[2]);
        if let Some(y) = highest(&ys, p[1] - WALL_DROP, true) {
            return Ok(Some(y));
        }
    }
    let ys: Vec<f64> = floors_at(&mut land, lib, p[0], p[2]);
    Ok(highest(&ys, p[1] + FLOOR_SLACK, false))
}

pub fn height_rules(rule: Option<&str>, container: bool, height: Option<f64>, out: &mut Said) {
    let Some(h) = height else {
        out.warnings.push("no walkable floor was found under this spot".to_string());
        return;
    };
    if container {
        if h > ON_FLOOR {
            out.errors.push(format!("a new crate or tree must stand on a floor, and this spot is {h:.1} m above one"));
        }
        return;
    }
    let r: &str = rule.unwrap_or("True");
    let ranged: Vec<&str> = RANGED.iter().copied().filter(|w| r.contains(*w)).collect();
    if !ranged.is_empty() {
        if h < RANGED_LOW {
            out.warnings.push(format!("it is {h:.1} m above the floor, so the {} its logic rule needs is not needed to reach it (keep it {RANGED_LOW} m up or more)", ranged.join("/")));
        }
    } else if h > GROUND_HIGH {
        out.warnings.push(format!("it is {h:.1} m above the floor, so it may need a tool its logic rule ({r}) does not list (keep it within {GROUND_HIGH} m, or add Boomerang or Hookshot in Logic)"));
    }
}

fn nearest<'a>(s: &'a Site, pool: &[Json], p: [f64; 3], want: Option<&str>, own: &str) -> Option<(&'a Thing, f64, &'static str, Vec<String>)> {
    s.things
        .iter()
        .filter_map(|t| {
            let k: &'static str = container_kind(&t.gyaml)?;
            if want.is_some_and(|w| w != k) {
                return None;
            }
            let d: f64 = gs::dist(t.pos, p);
            (d <= NEAR).then(|| (t, d, k, claimed_for(s, pool, t.hash, own)))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

pub struct Ask<'a> {
    pub map: &'a str,
    pub spot: &'a Json,
    pub rule: Option<String>,
    pub catalog: &'a RegionCatalog,
}

fn attach_rules(st: &Site, pool: &[Json], s: &gs::Spot, own: &str, out: &mut Vec<String>) -> Option<[f64; 3]> {
    let ah: u64 = s.attach?;
    let Some(t) = st.things.iter().find(|t| t.hash == ah) else {
        out.push(format!("attach_hash {ah} is no actor of this map"));
        return None;
    };
    if container_kind(&t.gyaml) != s.container.as_deref() {
        out.push(format!("attach_hash {ah} is {}, not a {}", t.gyaml, s.container.as_deref().unwrap_or("container")));
    }
    let by: Vec<String> = claimed_for(st, pool, ah, own);
    if !by.is_empty() {
        out.push(format!("attach_hash {ah} is already taken by {}", by.join(", ")));
    }
    Some(t.pos)
}

pub fn check(lib: &mut Library, idx: &Index, l: &Loaded, a: &Ask) -> Res<Json> {
    let mut said: Said = Said::default();
    let known: Vec<Area> = gs::areas(&l.classes);
    gs::check_pool_spot(a.spot, "spot", &known, false, &mut said.errors);
    let own: &str = id_of(a.spot);
    let rule: Option<&str> = a.rule.as_deref();
    let def: Def = lib.def(a.map)?;
    let files: Vec<String> = files_of(lib, a.map)?;
    let mut extra: Json = Json::obj();
    extra.put("rule", rule.map_or(Json::Null, Json::from));
    if let Some(f) = a.spot.get("file").and_then(Json::as_str)
        && !files.iter().any(|x| x == f)
    {
        said.errors.push(format!("its file {f} is not a file of {}", a.map));
    }
    let areas: Vec<String> = map_areas(idx, &l.classes, &files);
    extra.put("map_area", areas.first().map_or(Json::Null, |x| x.as_str().into()));
    let fallback_area: Option<&str> = a.spot.get("area").and_then(Json::as_str).filter(|s| !s.is_empty()).or_else(|| areas.first().map(String::as_str));
    let area_region: Option<String> = fallback_area.and_then(|ar| known.iter().find(|k| k.area == ar)).and_then(|k| k.regions.first().cloned());
    extra.put("inferred_region", area_region.as_deref().map_or(Json::Null, Json::from));
    extra.put("room_regions", Json::Arr(Vec::new()));
    extra.put("inference_kind", "area_fallback".into());
    extra.put("all_regions", Json::strs(a.catalog.all_regions.iter().map(String::as_str)));
    if let Some(ar) = a.spot.get("area").and_then(Json::as_str)
        && !areas.is_empty()
        && !areas.iter().any(|x| x == ar)
    {
        said.warnings.push(format!("this map holds the Gold Skulltulas of {}, not of area {ar}", areas.join(", ")));
    }
    let Some(s) = gs::spot_of(a.spot) else {
        return Ok(finish(said, extra));
    };
    gs::rules(&s, rule, &mut said);
    let on_map: Vec<&Skull> = idx.skulls.iter().filter(|k| files.contains(&k.file)).collect();
    for k in &on_map {
        if gs::dist(k.pos, s.to) < gs::SAME_SPOT {
            let name: &str = gs::class_of(&l.classes, &k.hash.to_string()).map_or("a vanilla Gold Skulltula", |c| c.name.as_str());
            said.warnings.push(format!("it sits on {name}, whose vanilla spot is already in the pool"));
        }
    }
    let st: Site = site(lib, &files)?;
    let pool: Vec<Json> = pool_of(&l.doc);
    let at: [f64; 3] = attach_rules(&st, &pool, &s, own, &mut said.errors).unwrap_or(s.to);
    let room: Option<i32> = room_at(&st, at);
    extra.put("room", room_json(room));
    let pts: Vec<RegionPoint> = a.catalog.points(Some(&def), idx, &l.classes, a.map, &files, &st);
    let inf: Inference = infer_region(&pts, room, at, area_region);
    extra.put("inferred_region", inf.region.as_deref().map_or(Json::Null, Json::from));
    extra.put("room_regions", Json::strs(inf.room_regions.iter().map(String::as_str)));
    extra.put("inference_kind", inf.kind.into());
    if let Some(r) = s.room
        && Some(r) != room.map(i64::from)
    {
        said.warnings.push(format!("it says room {r}, but it stands in {}", room.map_or("no room".to_string(), |v| format!("room {v}"))));
    }
    if room.is_none() && on_map.iter().any(|k| k.room.is_some()) {
        said.warnings.push("this is a dungeon map, and no dungeon room was found at this spot".to_string());
    }
    if s.attach.is_none() {
        let wall: bool = s.container.is_none() && s.surface.as_deref() == Some("wall");
        let h: Option<f64> = floor_under(lib, a.map, s.to, s.facing, wall)?.map(|f| s.to[1] - f);
        extra.put("height", h.map_or(Json::Null, |v| Json::Num((v * 100.0).round() / 100.0)));
        height_rules(rule, s.container.is_some(), h, &mut said);
    }
    if let Some((t, d, k, by)) = nearest(&st, &pool, s.to, s.container.as_deref(), own) {
        let free: bool = by.is_empty();
        if s.container.is_some() && s.attach.is_none() && free {
            said.warnings.push(format!("an existing {k} stands {d:.1} m away: attach to it (hash {}) rather than adding a new one", t.hash));
        }
        extra.put(
            "nearest_container",
            Json::obj()
                .with("hash", t.hash.to_string().as_str().into())
                .with("kind", k.into())
                .with("dist", Json::Num((d * 100.0).round() / 100.0))
                .with("pos", nums(t.pos))
                .with("room", room_json(t.room))
                .with("claimed", (!free).into()),
        );
    }
    Ok(finish(said, extra))
}

fn finish(said: Said, extra: Json) -> Json {
    let mut out: Json = Json::obj().with("ok", said.errors.is_empty().into()).with("warnings", Json::strs(said.warnings.iter().map(String::as_str))).with("errors", Json::strs(said.errors.iter().map(String::as_str)));
    if let Json::Obj(v) = extra {
        for (k, x) in v {
            out.put(&k, x);
        }
    }
    out
}

pub fn game_warnings(lib: &mut Library, idx: &Index, cls: &[Class], d: &Json) -> Res<Vec<String>> {
    let pool: Vec<Json> = pool_of(d);
    let by_area: BM<String, BS<String>> = area_files(idx, cls);
    let mut sites: BM<String, Site> = BM::new();
    let mut out: Vec<String> = Vec::new();
    for (i, sj) in pool.iter().enumerate() {
        let name: String = gs::spot_name(sj, i);
        let file: &str = sj.get("file").and_then(Json::as_str).unwrap_or("");
        let area: &str = sj.get("area").and_then(Json::as_str).unwrap_or("");
        if let Some(fs) = by_area.get(area)
            && !fs.contains(file)
        {
            out.push(format!("{name}: {file} holds no vanilla Gold Skulltula of area {area}"));
        }
        let Some(s) = gs::spot_of(sj) else {
            continue;
        };
        if !sites.contains_key(file) {
            let got: Site = site(lib, &siblings(file))?;
            sites.insert(file.to_string(), got);
        }
        let Some(st) = sites.get(file) else {
            continue;
        };
        let mut errs: Vec<String> = Vec::new();
        let at: [f64; 3] = attach_rules(st, &pool, &s, id_of(sj), &mut errs).unwrap_or(s.to);
        out.extend(errs.into_iter().map(|e| format!("{name}: {e}")));
        if let Some(r) = s.room {
            let got: Option<i32> = room_at(st, at);
            if got.map(i64::from) != Some(r) {
                out.push(format!("{name}: room {r} is not the room it stands in ({})", got.map_or("none".to_string(), |v| v.to_string())));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thing(hash: u64, gyaml: &str, pos: [f64; 3], room: Option<i32>) -> Thing {
        Thing { hash, gyaml: gyaml.to_string(), file: String::new(), pos, rot: [0.0; 3], room }
    }

    fn classes() -> Vec<Class> {
        gs::classes(r#"{"entries":[{"name":"KF GS Know It All House","hash":"2","region":"Kokiri Forest"},{"name":"KF GS Bean Patch","hash":"4","region":"Kokiri Forest","gimmick":"soil-and-bugs"},{"name":"HF GS Cow Grotto","hash":"5","region":"HF Cow Grotto"}]}"#).unwrap()
    }

    fn skull(hash: u64, file: &str, map: &str, room: Option<i32>) -> Skull {
        Skull { hash, file: file.to_string(), map: map.to_string(), pos: [0.0; 3], rot: [0.0; 3], room, nocturnal: false }
    }

    #[test]
    fn a_container_is_claimed_by_any_group_or_another_pool_spot_but_not_its_own() {
        let s: Site = Site { things: vec![thing(1, "Obj_BrokenBox_A_01", [0.0; 3], None), thing(2, SKULL, [0.0; 3], None), thing(3, "Obj_Tree_A_01", [1.0, 0.0, 0.0], None)], groups: vec![Group { logic: "Gimmick_BoxBroken_Skulltula_ed23.logic.module.ain".to_string(), refs: vec![1, 2] }] };
        assert_eq!(claimed_for(&s, &[], 1, ""), ["AiGroup Gimmick_BoxBroken_Skulltula_ed23.logic.module.ain"]);
        assert!(claimed_for(&s, &[], 3, "").is_empty());
        let e: Json = ootrr_core::json::parse(r#"[{"id":"kf-1","to":[0,0,0],"container":"tree","attach_hash":"3"}]"#).unwrap();
        let es: &[Json] = e.as_arr().unwrap();
        assert!(claimed_for(&s, es, 3, "kf-1").is_empty());
        assert_eq!(claimed_for(&s, es, 3, "kf-2"), ["pool spot kf-1"]);
        let n: Option<(&Thing, f64, &str, Vec<String>)> = nearest(&s, es, [0.5, 0.0, 0.0], Some("tree"), "kf-2");
        assert_eq!(n.map(|x| (x.0.hash, x.2, x.3.len())), Some((3, "tree", 1)));
        assert!(nearest(&s, es, [0.5, 0.0, 0.0], Some("tree"), "kf-1").is_some_and(|x| x.3.is_empty()));
        assert!(nearest(&s, es, [50.0, 0.0, 0.0], None, "kf-2").is_none());
    }

    #[test]
    fn free_pool_attach_rules_need_no_vanilla_hash() {
        let s: Site = Site { things: vec![thing(1, "Obj_BrokenBox_A_01", [5.0, 0.0, 0.0], Some(2)), thing(3, "Obj_Tree_A_01", [9.0, 0.0, 0.0], Some(2))], groups: Vec::new() };
        let pool: Json = ootrr_core::json::parse(r#"[{"id":"a","to":[5,0,0],"container":"crate","attach_hash":"1"}]"#).unwrap();
        let ps: &[Json] = pool.as_arr().unwrap();
        let mine: gs::Spot = gs::spot_of(&ps[0]).unwrap();
        let mut errs: Vec<String> = Vec::new();
        assert_eq!(attach_rules(&s, ps, &mine, "a", &mut errs), Some([5.0, 0.0, 0.0]));
        assert!(errs.is_empty(), "{errs:?}");
        assert_eq!(attach_rules(&s, ps, &mine, "b", &mut errs), Some([5.0, 0.0, 0.0]));
        assert!(errs[0].contains("already taken by pool spot a"), "{errs:?}");
        let tree: gs::Spot = gs::spot_of(&ootrr_core::json::parse(r#"{"to":[0,0,0],"container":"crate","attach_hash":"3"}"#).unwrap()).unwrap();
        let mut errs: Vec<String> = Vec::new();
        attach_rules(&s, ps, &tree, "", &mut errs);
        assert!(errs[0].contains("is Obj_Tree_A_01, not a crate"), "{errs:?}");
        let ghost: gs::Spot = gs::spot_of(&ootrr_core::json::parse(r#"{"to":[0,0,0],"container":"tree","attach_hash":"99"}"#).unwrap()).unwrap();
        let mut errs: Vec<String> = Vec::new();
        assert_eq!(attach_rules(&s, ps, &ghost, "", &mut errs), None);
        assert!(errs[0].contains("no actor of this map"), "{errs:?}");
        let plain: gs::Spot = gs::spot_of(&ootrr_core::json::parse(r#"{"to":[0,0,0]}"#).unwrap()).unwrap();
        assert_eq!(attach_rules(&s, ps, &plain, "", &mut Vec::new()), None);
        assert_eq!(room_at(&s, [6.0, 0.0, 0.0]), Some(2));
    }

    #[test]
    fn areas_map_to_their_maps_and_files_and_a_map_to_its_main_area() {
        let c: Vec<Class> = classes();
        let kf: &str = "Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs";
        let hf: &str = "Banc/HyruleField/HyruleField_Dynamic.bcett.byml.zs";
        let idx: Index = Index { skulls: vec![skull(2, kf, "KokiriForest_Child", None), skull(4, kf, "KokiriForest_Child", None), skull(5, hf, "HyruleField", Some(1))], notes: Vec::new() };
        let maps: BM<String, Vec<String>> = area_maps(&idx, &c);
        assert_eq!(maps.get("KF").map(Vec::as_slice), Some(&["KokiriForest_Child".to_string()][..]));
        let files: BM<String, BS<String>> = area_files(&idx, &c);
        assert!(files.get("HF").is_some_and(|f| f.contains("Banc/HyruleField/HyruleField_Static.bcett.byml.zs") && f.contains(hf)));
        let both: Vec<String> = vec![kf.to_string(), hf.to_string()];
        assert_eq!(map_areas(&idx, &c, &both), ["KF", "HF"]);
        assert!(map_areas(&idx, &c, &["Banc/X/X_Static.bcett.byml.zs".to_string()]).is_empty());
        assert!(soil(&c[1]) && !soil(&c[0]));
    }

    #[test]
    fn the_height_rules_follow_the_logic_rule() {
        let run = |r: Option<&str>, c: bool, h: Option<f64>| {
            let mut o: Said = Said::default();
            height_rules(r, c, h, &mut o);
            o
        };
        assert!(run(None, false, Some(1.0)).warnings.is_empty());
        assert!(run(None, false, Some(3.0)).warnings[0].contains("may need a tool its logic rule (True) does not list"));
        assert!(run(Some("can_get_night_gs"), false, Some(3.0)).warnings[0].contains("(can_get_night_gs)"));
        assert!(run(Some("can_use(Hookshot)"), false, Some(1.0)).warnings[0].contains("Hookshot its logic rule needs is not needed"));
        assert!(run(Some("(can_use(Boomerang) or can_use(Hookshot)) and can_get_night_gs"), false, Some(5.0)).warnings.is_empty());
        assert!(run(None, true, Some(2.5)).errors[0].contains("stand on a floor"));
        assert!(run(None, false, None).warnings[0].contains("no walkable floor"));
    }

    #[test]
    fn a_wall_spot_measures_the_floor_a_step_out_from_the_wall() {
        let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9);
        assert!(near(wall_foot([10.0, 5.0, 20.0], 0.0), [10.0, 5.0, 20.6]));
        assert!(near(wall_foot([10.0, 5.0, 20.0], 90.0), [10.6, 5.0, 20.0]));
        assert!(near(wall_foot([10.0, 5.0, 20.0], 180.0), [10.0, 5.0, 19.4]));
        assert!(near(wall_foot([0.0, 0.0, 0.0], 270.0), [-0.6, 0.0, 0.0]));
        let lip: f64 = 5.0;
        let ys: [f64; 3] = [0.0, lip, 9.0];
        assert_eq!(highest(&ys, lip + FLOOR_SLACK, false), Some(lip));
        assert_eq!(highest(&ys, lip - WALL_DROP, true), Some(0.0));
        assert_eq!(highest(&[lip - WALL_DROP], lip - WALL_DROP, true), None);
        assert_eq!(highest(&[lip - WALL_DROP], lip - WALL_DROP, false), Some(lip - WALL_DROP));
        assert_eq!(highest(&[], 1.0, false), None);
    }

    #[test]
    fn rooms_and_decoys_come_from_the_map() {
        let s: Site = Site { things: vec![thing(1, "X", [0.0, 0.0, 0.0], Some(4)), thing(2, "Y", [100.0, 0.0, 0.0], Some(5))], groups: Vec::new() };
        assert_eq!(room_at(&s, [3.0, 1.0, 0.0]), Some(4));
        assert_eq!(room_at(&s, [96.0, 1.0, 0.0]), Some(5));
        assert!(!decoy("Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs"));
        assert!(decoy("Banc/DodongoCavern/DodongoCavern_Static.bcett.byml.zs"));
        assert_eq!(siblings("Banc/A/A_Static.bcett.byml.zs"), ["Banc/A/A_Static.bcett.byml.zs", "Banc/A/A_Dynamic.bcett.byml.zs"]);
    }

    #[test]
    fn region_inference_covers_unique_room_nearest_check_and_fallbacks() {
        let pts: Vec<RegionPoint> = vec![
            RegionPoint { region: "Room Zero".to_string(), pos: [0.0, 0.0, 0.0], room: Some(0) },
            RegionPoint { region: "Room One Low".to_string(), pos: [10.0, 0.0, 0.0], room: Some(1) },
            RegionPoint { region: "Room One High".to_string(), pos: [10.0, 8.0, 0.0], room: Some(1) },
            RegionPoint { region: "Room One Low".to_string(), pos: [12.0, 0.0, 0.0], room: Some(1) },
        ];
        let u: Inference = infer_region(&pts, Some(0), [5.0, 0.0, 0.0], Some("Fallback".to_string()));
        assert_eq!(u.region.as_deref(), Some("Room Zero"));
        assert_eq!(u.kind, "unique_room");
        assert_eq!(u.room_regions, ["Room Zero"]);

        let m: Inference = infer_region(&pts, Some(1), [10.0, 7.5, 0.0], Some("Fallback".to_string()));
        assert_eq!(m.region.as_deref(), Some("Room One High"));
        assert_eq!(m.kind, "nearest_check");
        assert_eq!(m.room_regions, ["Room One Low", "Room One High"]);

        let empty_room: Inference = infer_region(&pts, Some(2), [1.0, 0.0, 0.0], Some("Fallback".to_string()));
        assert_eq!(empty_room.region.as_deref(), Some("Room Zero"));
        assert_eq!(empty_room.kind, "nearest_check");
        assert!(empty_room.room_regions.is_empty());

        let fb: Inference = infer_region(&[], Some(0), [0.0, 0.0, 0.0], Some("Fallback".to_string()));
        assert_eq!(fb.region.as_deref(), Some("Fallback"));
        assert_eq!(fb.kind, "area_fallback");

        let rr: Json = room_regions_json(&pts);
        assert_eq!(rr.get("0").and_then(Json::as_arr).map(|a| a.len()), Some(1));
        assert_eq!(rr.get("1").and_then(Json::as_arr).map(|a| a[0].as_str()), Some(Some("Room One Low")));
    }

    #[test]
    fn region_catalog_builds_points_from_world_catalogs_enemies_and_skulls() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-gs-map-reg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let wd: PB = d.join("logic").join("World");
        let mk: PB = d.join("modkit_data");
        fs::create_dir_all(&wd).unwrap();
        fs::create_dir_all(&mk).unwrap();
        fs::write(
            wd.join("Test.json"),
            r#"[{"region_name":"Test Lobby","locations":{"Test Chest":"True"}},{"region_name":"Test Upper","locations":{}}]"#,
        )
        .unwrap();
        fs::write(
            d.join("locations.json"),
            r#"{"locations":[{"name":"Test Chest","kind":"chest","refs":[{"hash":"101","files":["Banc/Test/Test_Static.bcett.byml.zs"]}]}]}"#,
        )
        .unwrap();
        fs::write(d.join("pots_catalog.json"), r#"{"retire":[],"locations":[]}"#).unwrap();
        fs::write(
            d.join("pots_remake.json"),
            r#"{"locations":[{"name":"Test Pot","kind":"pot","region":"Test Upper","refs":[{"hash":"102","files":["Banc/Test/Test_Static.bcett.byml.zs"]}]}]}"#,
        )
        .unwrap();
        fs::write(d.join("free_remake.json"), r#"{"locations":[]}"#).unwrap();
        fs::write(d.join("rocks_catalog.json"), r#"{"retire":[],"locations":[]}"#).unwrap();
        fs::write(
            mk.join("enemy_placements.json"),
            r#"[{"id":"e1","hash":"0000000000000067","map":"Test","age":"both","pos":[5,0,0],"room":1,"region":"Test Upper"}]"#,
        )
        .unwrap();

        let cat: RegionCatalog = RegionCatalog::load(Some(&wd), Some(&d), Some(&mk)).unwrap();
        assert_eq!(cat.all_regions, ["Test Lobby", "Test Upper"]);
        let st: Site = Site {
            things: vec![
                Thing { hash: 101, gyaml: "TBox".to_string(), file: "Banc/Test/Test_Static.bcett.byml.zs".to_string(), pos: [0.0, 0.0, 0.0], rot: [0.0; 3], room: Some(0) },
                Thing { hash: 102, gyaml: "Obj_Pot".to_string(), file: "Banc/Test/Test_Static.bcett.byml.zs".to_string(), pos: [10.0, 0.0, 0.0], rot: [0.0; 3], room: Some(1) },
                Thing { hash: 103, gyaml: "Enemy_Keese".to_string(), file: "Banc/Test/Test_Static.bcett.byml.zs".to_string(), pos: [12.0, 0.0, 0.0], rot: [0.0; 3], room: Some(1) },
            ],
            groups: Vec::new(),
        };
        let files: Vec<String> = vec!["Banc/Test/Test_Static.bcett.byml.zs".to_string()];
        let idx: Index = Index { skulls: vec![skull(104, &files[0], "Test", Some(0))], notes: Vec::new() };
        let cls: Vec<Class> = gs::classes(r#"{"entries":[{"name":"Test GS Spot","hash":"104","region":"Test Lobby"}]}"#).unwrap();
        let pts: Vec<RegionPoint> = cat.points(None, &idx, &cls, "Test", &files, &st);
        assert_eq!(pts.len(), 4);
        assert_eq!(infer_region(&pts, Some(0), [1.0, 0.0, 0.0], None).kind, "unique_room");
        assert_eq!(infer_region(&pts, Some(1), [11.5, 0.0, 0.0], None).region.as_deref(), Some("Test Upper"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn romfs_maps_resolve_room_and_nearest_check_regions() {
        let Some(root): Option<std::ffi::OsString> = std::env::var_os(crate::opts::ENV).filter(|r| !r.is_empty()) else {
            return;
        };
        let mut lib: Library = Library::open(crate::files::Files::open(&std::path::PathBuf::from(root), None).unwrap(), Vec::new()).unwrap();
        let idx: Index = scan(&mut lib);
        let cat: RegionCatalog = RegionCatalog::load(None, None, None).unwrap();
        assert!(cat.all_regions.len() > 300, "{}", cat.all_regions.len());
        let cls: Vec<Class> = gs::classes(r#"{"entries":[{"name":"Deku Tree GS Basement Back Room","hash":"17501688996789643983","region":"Deku Tree Basement Back Room"},{"name":"KF GS Know It All House","hash":"17067594426901953848","region":"Kokiri Forest"}]}"#).unwrap();
        let loaded: Loaded = Loaded { classes: cls, doc: gs::empty(), version: String::new(), migrated: false };

        let deku: Json = map_view(&mut lib, &idx, &loaded, "InsideTheDekuTree", &cat).unwrap();
        let rr: &Json = deku.get("room_regions").unwrap();
        assert_eq!(rr.get("2").and_then(Json::as_arr).map(|a| a.iter().filter_map(Json::as_str).collect::<Vec<&str>>()), Some(vec!["Deku Tree Slingshot Room"]));
        let r0: Vec<&str> = rr.get("0").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).collect();
        assert!(r0.contains(&"Deku Tree Lobby") && r0.contains(&"Deku Tree Compass Room"), "{r0:?}");
        assert!(deku.get("region_points").and_then(Json::as_arr).is_some_and(|a| !a.is_empty()));
        assert_eq!(deku.get("all_regions").and_then(Json::as_arr).map(<[Json]>::len), Some(cat.all_regions.len()));

        let slingshot_pos: [f64; 3] = deku.get("region_points").and_then(Json::as_arr).unwrap().iter().find(|p| p.get("room").and_then(Json::as_i64) == Some(2)).and_then(|p| p.get("pos")).and_then(Json::as_arr).map(|a| [a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), a[2].as_f64().unwrap()]).unwrap();
        let deku_spot: Json = Json::obj().with("to", Json::Arr(slingshot_pos.iter().map(|x| Json::Num(*x)).collect()));
        let ask_deku: Ask = Ask { map: "InsideTheDekuTree", spot: &deku_spot, rule: None, catalog: &cat };
        let res_deku: Json = check(&mut lib, &idx, &loaded, &ask_deku).unwrap();
        assert_eq!(res_deku.get("inferred_region").and_then(Json::as_str), Some("Deku Tree Slingshot Room"));
        assert_eq!(res_deku.get("inference_kind").and_then(Json::as_str), Some("unique_room"));

        let lobby_pos: [f64; 3] = deku.get("region_points").and_then(Json::as_arr).unwrap().iter().find(|p| p.get("room").and_then(Json::as_i64) == Some(0) && p.get("region").and_then(Json::as_str) == Some("Deku Tree Lobby")).and_then(|p| p.get("pos")).and_then(Json::as_arr).map(|a| [a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), a[2].as_f64().unwrap()]).unwrap();
        let lobby_spot: Json = Json::obj().with("to", Json::Arr(lobby_pos.iter().map(|x| Json::Num(*x)).collect()));
        let ask_lobby: Ask = Ask { map: "InsideTheDekuTree", spot: &lobby_spot, rule: None, catalog: &cat };
        let res_lobby: Json = check(&mut lib, &idx, &loaded, &ask_lobby).unwrap();
        assert_eq!(res_lobby.get("inferred_region").and_then(Json::as_str), Some("Deku Tree Lobby"));
        assert_eq!(res_lobby.get("inference_kind").and_then(Json::as_str), Some("nearest_check"));

        let kf: Json = map_view(&mut lib, &idx, &loaded, "KokiriForest_Child", &cat).unwrap();
        let kf_pts: &[Json] = kf.get("region_points").and_then(Json::as_arr).unwrap();
        let midos_pos: [f64; 3] = kf_pts.iter().find(|p| p.get("region").and_then(Json::as_str) == Some("KF Midos House")).and_then(|p| p.get("pos")).and_then(Json::as_arr).map(|a| [a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), a[2].as_f64().unwrap()]).unwrap();
        let kf_spot: Json = Json::obj().with("to", Json::Arr(midos_pos.iter().map(|x| Json::Num(*x)).collect()));
        let ask_kf: Ask = Ask { map: "KokiriForest_Child", spot: &kf_spot, rule: None, catalog: &cat };
        let res_kf: Json = check(&mut lib, &idx, &loaded, &ask_kf).unwrap();
        assert_eq!(res_kf.get("inferred_region").and_then(Json::as_str), Some("KF Midos House"));
        assert_eq!(res_kf.get("inference_kind").and_then(Json::as_str), Some("nearest_check"));
    }
}
