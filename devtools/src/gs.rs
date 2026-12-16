use std::collections::BTreeSet as BS;
use std::fs;
use std::path::{Component as Pc, Path as P, PathBuf as PB};

use ootrr_core::error::Res;
use ootrr_core::json::{self as js, Json};
use ootrr_web::error::{Fail, Hr};

pub const POSITIONS: &str = "gs_positions.json";
pub const CLASSES: &str = "gs_classes.json";
pub const FORMAT: i64 = 2;
pub const NOTE: &str = "Gold Skulltula per-region pool, read by difficulty::gs_move and ootrr-devtools.";
pub const SOIL: &str = "soil-and-bugs";
pub const SURFACES: [&str; 2] = ["wall", "ground"];
pub const CONTAINERS: [&str; 2] = ["crate", "tree"];
pub const OBSTACLES: [(&str, &str); 4] = [("boulder", "Obj_BrokenRock_A_01"), ("hammer_rock", "Obj_BrokenRock_A_02"), ("rock", "Obj_LiftRock_A_01"), ("silver", "Obj_LiftRock_B_01")];
pub const LITERAL: [&str; 2] = ["Obj_", "Land_"];
pub const LOCKS: [(&str, &str, &[&str]); 2] = [("boulder", "bombable block", &["can_blast_or_smash", "Bombs", "Bombchus", "has_explosives", "Megaton_Hammer"]), ("hammer_rock", "hammer rock", &["can_blast_or_smash", "Megaton_Hammer"])];
pub const LOCK_REACH: f64 = 1.4;
pub const APPROACH_GAP: f64 = 3.0;
pub const SAME_SPOT: f64 = 0.5;
pub const ROOM_BAND: f64 = 6.0;
pub const POOL_KEYS: [&str; 14] = ["id", "area", "label", "file", "region", "to", "surface", "facing", "rotate", "container", "attach_hash", "obstacles", "room", "nocturnal"];
const LEGACY_POOL_KEYS: [&str; 1] = ["needs"];
const TOP_KEYS: [&str; 4] = ["format", "note", "pool", "excluded_vanilla"];
const BODY_KEYS: [&str; 5] = ["version", "format", "note", "pool", "excluded_vanilla"];
const LEGACY_SPOT_KEYS: [&str; 7] = ["to", "surface", "facing", "rotate", "container", "attach_hash", "obstacles"];
const OBSTACLE_KEYS: [&str; 3] = ["kind", "at", "facing"];
const EXCLUDED_KEYS: [&str; 2] = ["hash", "name"];

#[derive(Clone, Debug, PartialEq)]
pub struct Paths {
    pub positions: PB,
    pub classes: PB,
}

#[derive(Clone, Debug)]
pub struct Class {
    pub hash: String,
    pub name: String,
    pub area: String,
    pub region: String,
    pub gimmick: Option<String>,
    pub row: Json,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub area: String,
    pub quota: usize,
    pub regions: Vec<String>,
    pub hashes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Count {
    pub area: String,
    pub quota: usize,
    pub excluded: usize,
    pub custom: usize,
}

impl Count {
    pub fn pool(&self) -> usize {
        self.quota.saturating_sub(self.excluded) + self.custom
    }
}

pub struct Loaded {
    pub classes: Vec<Class>,
    pub doc: Json,
    pub version: String,
    pub migrated: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub to: [f64; 3],
    pub facing: Option<f64>,
    pub container: Option<String>,
    pub attach: Option<u64>,
    pub surface: Option<String>,
    pub obstacles: Vec<(String, [f64; 3])>,
    pub room: Option<i64>,
}

#[derive(Default, Debug)]
pub struct Said {
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

#[cfg(test)]
fn manifest_data_dir() -> Option<PB> {
    Some(PB::from(env!("CARGO_MANIFEST_DIR")).join("..").join("data"))
}

#[cfg(not(test))]
fn manifest_data_dir() -> Option<PB> {
    None
}

pub fn dirs(data_dir: Option<&P>, modkit: Option<&P>) -> Vec<PB> {
    let mut out: Vec<PB> = Vec::new();
    if let Some(d) = data_dir {
        out.push(d.to_path_buf());
    }
    if let Some(v) = std::env::var_os(crate::editor::DATA_ENV).filter(|x| !x.is_empty()) {
        out.push(PB::from(v));
    }
    if let Some(m) = modkit {
        out.push(m.join("data"));
    }
    if let Ok(exe) = std::env::current_exe() {
        for up in exe.ancestors().skip(1).take(4) {
            out.push(up.join("data"));
        }
    }
    if let Some(m) = manifest_data_dir() {
        out.push(m);
    }
    if let Ok(c) = std::env::current_dir() {
        out.push(c.join("data"));
    }
    out
}

pub fn tidy(p: &P) -> PB {
    let mut out: PB = PB::new();
    for c in p.components() {
        match c {
            Pc::CurDir => {}
            Pc::ParentDir => match out.components().next_back() {
                Some(Pc::Normal(_)) => {
                    out.pop();
                }
                Some(Pc::RootDir | Pc::Prefix(_)) => {}
                _ => out.push(".."),
            },
            other => out.push(other.as_os_str()),
        }
    }
    out
}

pub fn shown(p: &P) -> String {
    tidy(p).to_string_lossy().replace('\\', "/")
}

pub fn find(dirs: &[PB]) -> Hr<Paths> {
    match dirs.iter().find(|d| d.join(CLASSES).is_file()) {
        Some(d) => {
            let at: PB = tidy(d);
            Ok(Paths { positions: at.join(POSITIONS), classes: at.join(CLASSES) })
        }
        None => {
            let looked: Vec<String> = dirs.iter().map(|d| d.display().to_string()).collect();
            Err(Fail::new(409, &format!("no {CLASSES} was found, so the Gold Skulltula editor has nothing to show (looked in {})", looked.join(", "))))
        }
    }
}

pub fn version(text: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in text.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

pub fn empty() -> Json {
    Json::obj().with("format", Json::Int(FORMAT)).with("note", NOTE.into()).with("pool", Json::Arr(Vec::new())).with("excluded_vanilla", Json::Arr(Vec::new()))
}

fn strs(j: Option<&Json>) -> Vec<String> {
    j.and_then(Json::as_arr).unwrap_or(&[]).iter().filter_map(Json::as_str).map(str::to_string).collect()
}

fn list(d: &Json, k: &str) -> Vec<Json> {
    d.get(k).and_then(Json::as_arr).unwrap_or(&[]).to_vec()
}

pub fn area_of(name: &str) -> String {
    match name.split_once(" GS ") {
        Some((a, _)) => a.trim().to_string(),
        None => name.strip_suffix(" GS").unwrap_or(name).trim().to_string(),
    }
}

pub fn classes(text: &str) -> Res<Vec<Class>> {
    let j: Json = js::parse(text)?;
    let rows: &[Json] = j.get("entries").and_then(Json::as_arr).ok_or(ootrr_core::error::Error::Format("gs_classes.json has no entries list"))?;
    let mut out: Vec<Class> = Vec::new();
    for r in rows {
        let hash: &str = r.get("hash").and_then(Json::as_str).ok_or(ootrr_core::error::Error::Format("a gs_classes.json row has no hash"))?;
        let name: &str = r.get("name").and_then(Json::as_str).ok_or(ootrr_core::error::Error::Format("a gs_classes.json row has no name"))?;
        let region: &str = r.get("region").and_then(Json::as_str).unwrap_or("");
        let gimmick: Option<String> = r.get("gimmick").and_then(Json::as_str).map(str::to_string);
        out.push(Class { hash: hash.to_string(), name: name.to_string(), area: area_of(name), region: region.to_string(), gimmick, row: r.clone() });
    }
    Ok(out)
}

pub fn areas(cls: &[Class]) -> Vec<Area> {
    let mut out: Vec<Area> = Vec::new();
    for c in cls {
        let i: usize = match out.iter().position(|a| a.area == c.area) {
            Some(i) => i,
            None => {
                out.push(Area { area: c.area.clone(), quota: 0, regions: Vec::new(), hashes: Vec::new() });
                out.len() - 1
            }
        };
        let a: &mut Area = &mut out[i];
        a.quota += 1;
        a.hashes.push(c.hash.clone());
        if !c.region.is_empty() && !a.regions.contains(&c.region) {
            a.regions.push(c.region.clone());
        }
    }
    out
}

pub fn excluded(d: &Json) -> BS<String> {
    list(d, "excluded_vanilla").iter().filter_map(|x| x.get("hash").and_then(Json::as_str)).map(str::to_string).collect()
}

pub fn counts(d: &Json, known: &[Area]) -> Vec<Count> {
    let out: BS<String> = excluded(d);
    let pool: Vec<Json> = list(d, "pool");
    known
        .iter()
        .map(|a| Count {
            area: a.area.clone(),
            quota: a.quota,
            excluded: a.hashes.iter().filter(|h| out.contains(*h)).count(),
            custom: pool.iter().filter(|s| s.get("area").and_then(Json::as_str) == Some(a.area.as_str())).count(),
        })
        .collect()
}

pub fn quota_errors(d: &Json, known: &[Area]) -> Vec<String> {
    counts(d, known)
        .iter()
        .filter(|c| c.pool() < c.quota)
        .map(|c| format!("area {}: {} vanilla - {} excluded + {} custom = {} in its pool, below its quota of {} (add custom spots before excluding vanilla ones)", c.area, c.quota, c.excluded, c.custom, c.pool(), c.quota))
        .collect()
}

pub fn load(p: &Paths) -> Hr<Loaded> {
    let ct: String = fs::read_to_string(&p.classes).map_err(|e| Fail::new(422, &format!("{} can't be read: {e}", p.classes.display())))?;
    let classes: Vec<Class> = classes(&ct)?;
    let (raw, version): (Json, String) = match fs::read_to_string(&p.positions) {
        Ok(t) => (js::parse(&t).map_err(|e| Fail::new(422, &format!("{} is not JSON: {e}", p.positions.display())))?, version(&t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (empty(), String::new()),
        Err(e) => return Err(Fail::new(422, &format!("{} can't be read: {e}", p.positions.display()))),
    };
    let migrated: bool = is_legacy(&raw);
    let doc: Json = clean(&raw, &classes);
    Ok(Loaded { classes, doc, version, migrated })
}

pub fn class_of<'a>(cls: &'a [Class], hash: &str) -> Option<&'a Class> {
    cls.iter().find(|c| c.hash == hash)
}

fn spot_clean(s: &Json, keys: &[&str]) -> Json {
    let mut out: Json = Json::obj();
    for k in keys {
        if let Some(v) = s.get(k).filter(|v| !matches!(v, Json::Null)) {
            out.put(k, round(v));
        }
    }
    out
}

fn round(v: &Json) -> Json {
    match v {
        Json::Num(x) => Json::Num((x * 1000.0).round() / 1000.0),
        Json::Arr(a) => Json::Arr(a.iter().map(round).collect()),
        Json::Obj(m) => Json::Obj(m.iter().map(|(k, x)| (k.clone(), round(x))).collect()),
        o => o.clone(),
    }
}

pub fn is_legacy(d: &Json) -> bool {
    d.get("format").and_then(Json::as_i64) == Some(1) || (d.get("entries").is_some() && d.get("pool").is_none())
}

pub fn slug(s: &str) -> String {
    let mut out: String = String::new();
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

pub fn unique_id(base: &str, seen: &BS<String>) -> String {
    let b: String = if base.is_empty() { "gs".to_string() } else { base.to_string() };
    if !seen.contains(&b) {
        return b;
    }
    let mut n: usize = 2;
    loop {
        let c: String = format!("{b}-{n}");
        if !seen.contains(&c) {
            return c;
        }
        n += 1;
    }
}

fn legacy_spots(e: &Json) -> Vec<Json> {
    match e.get("spots").and_then(Json::as_arr) {
        Some(s) => s.to_vec(),
        None if e.get("to").is_some() => vec![e.clone()],
        None => Vec::new(),
    }
}

pub fn migrate(d: &Json, cls: &[Class]) -> Json {
    let mut pool: Vec<Json> = Vec::new();
    let mut seen: BS<String> = BS::new();
    for e in list(d, "entries") {
        let hash: &str = e.get("hash").and_then(Json::as_str).unwrap_or("");
        let c: Option<&Class> = class_of(cls, hash);
        let name: String = e.get("name").and_then(Json::as_str).map(str::to_string).or_else(|| c.map(|c| c.name.clone())).unwrap_or_else(|| hash.to_string());
        let area: String = c.map_or_else(|| area_of(&name), |c| c.area.clone());
        let night: bool = strs(e.get("needs")).iter().any(|n| n == "night");
        for (i, s) in legacy_spots(&e).iter().enumerate() {
            let id: String = unique_id(&format!("{}-alt-{}", slug(&name), i + 1), &seen);
            seen.insert(id.clone());
            let mut p: Json = Json::obj().with("id", id.as_str().into()).with("area", area.as_str().into()).with("label", format!("{name} (alt {})", i + 1).into());
            if let Some(f) = e.get("file") {
                p.put("file", f.clone());
            }
            if let Some(c) = c.filter(|c| !c.region.is_empty()) {
                p.put("region", c.region.as_str().into());
            }
            for k in LEGACY_SPOT_KEYS {
                if let Some(v) = s.get(k).filter(|v| !matches!(v, Json::Null)) {
                    p.put(k, v.clone());
                }
            }
            if night {
                p.put("nocturnal", true.into());
            }
            pool.push(p);
        }
    }
    Json::obj().with("format", Json::Int(FORMAT)).with("note", NOTE.into()).with("pool", Json::Arr(pool)).with("excluded_vanilla", Json::Arr(Vec::new()))
}

pub fn clean(d: &Json, cls: &[Class]) -> Json {
    if is_legacy(d) {
        return clean(&migrate(d, cls), cls);
    }
    let pool: Vec<Json> = list(d, "pool").iter().map(|s| spot_clean(s, &POOL_KEYS)).collect();
    let out: Vec<Json> = list(d, "excluded_vanilla").iter().map(|s| spot_clean(s, &EXCLUDED_KEYS)).collect();
    let note: &str = d.get("note").and_then(Json::as_str).filter(|n| !n.is_empty()).unwrap_or(NOTE);
    Json::obj().with("format", Json::Int(FORMAT)).with("note", note.into()).with("pool", Json::Arr(pool)).with("excluded_vanilla", Json::Arr(out))
}

fn keys(o: &Json, allowed: &[&str], at: &str, errs: &mut Vec<String>) -> bool {
    match o.as_obj() {
        Some(m) => {
            for (k, _) in m {
                if !allowed.contains(&k.as_str()) {
                    errs.push(format!("{at}: unknown field {k}"));
                }
            }
            true
        }
        None => {
            errs.push(format!("{at}: must be an object"));
            false
        }
    }
}

fn text<'a>(v: Option<&'a Json>, at: &str, what: &str, need: bool, errs: &mut Vec<String>) -> Option<&'a str> {
    match v {
        None if !need => None,
        None => {
            errs.push(format!("{at}: {what} is missing"));
            None
        }
        Some(j) => match j.as_str() {
            Some(s) if !s.trim().is_empty() => Some(s),
            _ => {
                errs.push(format!("{at}: {what} must be a non-empty string"));
                None
            }
        },
    }
}

fn number(v: Option<&Json>, at: &str, what: &str, errs: &mut Vec<String>) -> Option<f64> {
    let x: f64 = v?.as_f64().filter(|x| x.is_finite()).or_else(|| {
        errs.push(format!("{at}: {what} must be a number"));
        None
    })?;
    Some(x)
}

fn triple(v: Option<&Json>, at: &str, what: &str, need: bool, errs: &mut Vec<String>) -> Option<[f64; 3]> {
    let Some(j) = v else {
        if need {
            errs.push(format!("{at}: {what} is missing"));
        }
        return None;
    };
    match j.as_arr() {
        Some([x, y, z]) => match (x.as_f64(), y.as_f64(), z.as_f64()) {
            (Some(x), Some(y), Some(z)) if x.is_finite() && y.is_finite() && z.is_finite() => Some([x, y, z]),
            _ => {
                errs.push(format!("{at}: {what} must hold three numbers"));
                None
            }
        },
        _ => {
            errs.push(format!("{at}: {what} must be a list of three numbers"));
            None
        }
    }
}

pub fn banc_file(f: &str) -> bool {
    f.starts_with("Banc/") && f.ends_with(".bcett.byml.zs") && !f.split('/').any(|p| p == ".." || p == "." || p.is_empty())
}

pub fn obstacle_known(kind: &str) -> bool {
    OBSTACLES.iter().any(|o| o.0 == kind) || (LITERAL.iter().any(|p| kind.starts_with(p)) && kind.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

pub fn obstacle_actor(kind: &str) -> &str {
    OBSTACLES.iter().find(|o| o.0 == kind).map(|o| o.1).unwrap_or(kind)
}

fn check_obstacles(v: Option<&Json>, at: &str, errs: &mut Vec<String>) {
    let Some(j) = v else {
        return;
    };
    let Some(list) = j.as_arr() else {
        errs.push(format!("{at}: obstacles must be a list"));
        return;
    };
    for (i, o) in list.iter().enumerate() {
        let here: String = format!("{at} obstacle {}", i + 1);
        if !keys(o, &OBSTACLE_KEYS, &here, errs) {
            continue;
        }
        if let Some(k) = text(o.get("kind"), &here, "kind", true, errs)
            && !obstacle_known(k)
        {
            errs.push(format!("{here}: kind {k} is not one of boulder, hammer_rock, rock, silver or an Obj_ or Land_ actor"));
        }
        triple(o.get("at"), &here, "at", true, errs);
        number(o.get("facing"), &here, "facing", errs);
    }
}

pub fn check_pool_spot(s: &Json, at: &str, known: &[Area], full: bool, errs: &mut Vec<String>) -> Option<String> {
    let allowed: Vec<&str> = POOL_KEYS.iter().chain(LEGACY_POOL_KEYS.iter()).copied().collect();
    if !keys(s, &allowed, at, errs) {
        return None;
    }
    let id: Option<&str> = text(s.get("id"), at, "id", full, errs);
    if let Some(i) = id
        && !i.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        errs.push(format!("{at}: id {i} may hold only letters, digits, - and _"));
    }
    let at: String = match id {
        Some(i) => format!("{at} ({i})"),
        None => at.to_string(),
    };
    if let Some(a) = text(s.get("area"), &at, "area", full, errs)
        && !known.is_empty()
        && !known.iter().any(|k| k.area == a)
    {
        errs.push(format!("{at}: area {a} is not one of the {} Gold Skulltula areas", known.len()));
    }
    text(s.get("label"), &at, "label", full, errs);
    if let Some(f) = text(s.get("file"), &at, "file", full, errs)
        && !banc_file(f)
    {
        errs.push(format!("{at}: file {f} is not a Banc map file"));
    }
    text(s.get("region"), &at, "region", full, errs);
    triple(s.get("to"), &at, "to", true, errs);
    if let Some(v) = text(s.get("surface"), &at, "surface", false, errs)
        && !SURFACES.contains(&v)
    {
        errs.push(format!("{at}: surface {v} is not wall or ground"));
    }
    number(s.get("facing"), &at, "facing", errs);
    triple(s.get("rotate"), &at, "rotate", false, errs);
    if let Some(c) = text(s.get("container"), &at, "container", false, errs)
        && !CONTAINERS.contains(&c)
    {
        errs.push(format!("{at}: container {c} is not crate or tree"));
    }
    if let Some(h) = text(s.get("attach_hash"), &at, "attach_hash", false, errs) {
        if h.parse::<u64>().is_err() {
            errs.push(format!("{at}: attach_hash {h} is not a numeric hash"));
        }
        if !s.get("container").and_then(Json::as_str).is_some_and(|c| CONTAINERS.contains(&c)) {
            errs.push(format!("{at}: attach_hash needs a container"));
        }
    }
    check_obstacles(s.get("obstacles"), &at, errs);
    match s.get("room") {
        None | Some(Json::Null) | Some(Json::Int(_)) => {}
        Some(_) => errs.push(format!("{at}: room must be a whole number")),
    }
    match s.get("nocturnal") {
        None | Some(Json::Null) | Some(Json::Bool(_)) => {}
        Some(_) => errs.push(format!("{at}: nocturnal must be true or false")),
    }
    id.map(str::to_string)
}

pub fn check_doc(d: &Json, cls: &[Class]) -> Vec<String> {
    let mut errs: Vec<String> = Vec::new();
    if !keys(d, &TOP_KEYS, "positions", &mut errs) {
        return errs;
    }
    if d.get("format").and_then(Json::as_i64) != Some(FORMAT) {
        errs.push(format!("positions: format must be {FORMAT}"));
    }
    text(d.get("note"), "positions", "note", true, &mut errs);
    let known: Vec<Area> = areas(cls);
    match d.get("pool").and_then(Json::as_arr) {
        None => errs.push("positions: pool must be a list".to_string()),
        Some(list) => {
            let mut seen: BS<String> = BS::new();
            for (i, s) in list.iter().enumerate() {
                if let Some(id) = check_pool_spot(s, &format!("pool {}", i + 1), &known, true, &mut errs)
                    && !seen.insert(id.clone())
                {
                    errs.push(format!("pool {}: id {id} is used twice", i + 1));
                }
            }
        }
    }
    match d.get("excluded_vanilla").and_then(Json::as_arr) {
        None => errs.push("positions: excluded_vanilla must be a list".to_string()),
        Some(list) => {
            let mut seen: BS<String> = BS::new();
            for (i, x) in list.iter().enumerate() {
                let at: String = format!("excluded_vanilla {}", i + 1);
                if !keys(x, &EXCLUDED_KEYS, &at, &mut errs) {
                    continue;
                }
                let name: Option<&str> = text(x.get("name"), &at, "name", true, &mut errs);
                let Some(h) = text(x.get("hash"), &at, "hash", true, &mut errs) else {
                    continue;
                };
                match class_of(cls, h) {
                    None => errs.push(format!("{at}: hash {h} is not a Gold Skulltula in {CLASSES}")),
                    Some(c) if name.is_some_and(|n| n != c.name) => errs.push(format!("{at}: hash {h} is {} in {CLASSES}", c.name)),
                    Some(_) => {}
                }
                if !seen.insert(h.to_string()) {
                    errs.push(format!("{at}: hash {h} is listed twice"));
                }
            }
        }
    }
    if errs.is_empty() {
        errs.extend(quota_errors(d, &known));
    }
    errs
}

pub fn from_body(j: &Json, cur: &Json) -> Hr<Json> {
    let mut errs: Vec<String> = Vec::new();
    keys(j, &BODY_KEYS, "request", &mut errs);
    if j.get("format").is_some_and(|f| f.as_i64() != Some(FORMAT)) {
        errs.push(format!("request: format must be {FORMAT}"));
    }
    if !errs.is_empty() {
        return Err(Fail::new(422, &format!("{POSITIONS} is not saved: {}", errs.join("; "))));
    }
    let pool: Json = j.get("pool").filter(|e| e.as_arr().is_some()).cloned().ok_or_else(|| Fail::bad("pool must be a list"))?;
    let out: Json = j.get("excluded_vanilla").or_else(|| cur.get("excluded_vanilla")).cloned().unwrap_or(Json::Arr(Vec::new()));
    let note: Json = j.get("note").or_else(|| cur.get("note")).cloned().unwrap_or_else(|| NOTE.into());
    Ok(Json::obj().with("format", Json::Int(FORMAT)).with("note", note).with("pool", pool).with("excluded_vanilla", out))
}

fn three_of(j: Option<&Json>) -> Option<[f64; 3]> {
    let a: &[Json] = j?.as_arr()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}

pub fn spot_of(j: &Json) -> Option<Spot> {
    let to: [f64; 3] = three_of(j.get("to"))?;
    let obstacles: Vec<(String, [f64; 3])> = j.get("obstacles").and_then(Json::as_arr).unwrap_or(&[]).iter().filter_map(|o| Some((o.get("kind")?.as_str()?.to_string(), three_of(o.get("at"))?))).collect();
    Some(Spot {
        to,
        facing: j.get("facing").and_then(Json::as_f64).filter(|f| f.is_finite()),
        container: j.get("container").and_then(Json::as_str).map(str::to_string),
        attach: j.get("attach_hash").and_then(Json::as_str).and_then(|h| h.parse().ok()),
        surface: j.get("surface").and_then(Json::as_str).map(str::to_string),
        obstacles,
        room: j.get("room").and_then(Json::as_i64),
    })
}

pub fn rule_has(rule: &str, words: &[&str]) -> bool {
    words.iter().any(|w| rule.contains(w))
}

pub fn flat(a: [f64; 3], b: [f64; 3]) -> f64 {
    if (a[1] - b[1]).abs() >= ROOM_BAND {
        return f64::MAX;
    }
    (a[0] - b[0]).hypot(a[2] - b[2])
}

pub fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub fn rules(s: &Spot, rule: Option<&str>, out: &mut Said) {
    for (kind, what, opens) in LOCKS {
        let actor: &str = obstacle_actor(kind);
        let here: Vec<&(String, [f64; 3])> = s.obstacles.iter().filter(|o| obstacle_actor(&o.0) == actor).collect();
        if here.is_empty() {
            continue;
        }
        if !here.iter().any(|o| flat(o.1, s.to) <= LOCK_REACH) {
            out.errors.push(format!("its {what} must sit within {LOCK_REACH} m of the spot to lock it"));
        }
        if let Some(r) = rule
            && !rule_has(r, opens)
        {
            out.warnings.push(format!("it has a {what}, but its logic rule ({r}) needs none of {}", opens.join(", ")));
        }
    }
    for o in &s.obstacles {
        let a: &str = obstacle_actor(&o.0);
        let locks: bool = LOCKS.iter().any(|l| obstacle_actor(l.0) == a);
        if !locks && flat(o.1, s.to) < APPROACH_GAP {
            out.errors.push(format!("its {} stands within {APPROACH_GAP} m of the spot", o.0));
        }
    }
    if s.container.is_some() && s.surface.as_deref() == Some("wall") {
        out.warnings.push("a crate or tree stands on the ground, so surface wall is not used".to_string());
    }
    if s.attach.is_some() && !s.obstacles.is_empty() {
        out.warnings.push("an attached crate or tree keeps its own spot, so check the obstacles still lock it".to_string());
    }
}

pub fn spot_name(j: &Json, i: usize) -> String {
    j.get("label").and_then(Json::as_str).or_else(|| j.get("id").and_then(Json::as_str)).map_or_else(|| format!("pool spot {}", i + 1), str::to_string)
}

pub fn doc_warnings_with(d: &Json, cls: &[Class], world_regions: Option<&BS<String>>) -> Vec<String> {
    let known: Vec<Area> = areas(cls);
    let mut out: Vec<String> = Vec::new();
    for (i, sj) in list(d, "pool").iter().enumerate() {
        let name: String = spot_name(sj, i);
        let area: &str = sj.get("area").and_then(Json::as_str).unwrap_or("");
        if let Some(r) = sj.get("region").and_then(Json::as_str) {
            if let Some(wr) = world_regions {
                if !wr.contains(r) {
                    out.push(format!("{name}: region {r} is not a region of World/*.json"));
                }
            } else if let Some(a) = known.iter().find(|a| a.area == area)
                && !a.regions.iter().any(|x| x == r)
            {
                out.push(format!("{name}: region {r} is not one of the regions of area {area} ({})", a.regions.join(", ")));
            }
        }
        let Some(s) = spot_of(sj) else {
            continue;
        };
        let mut said: Said = Said::default();
        rules(&s, None, &mut said);
        out.extend(said.errors.iter().chain(&said.warnings).map(|w| format!("{name}: {w}")));
    }
    out
}

pub fn write(p: &P, d: &Json) -> Res<String> {
    let text: String = format!("{}\n", d.pretty());
    let _g: std::sync::MutexGuard<'static, ()> = crate::data_lock::hold();
    let name: String = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| POSITIONS.to_string());
    let tmp: PB = p.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    fs::write(&tmp, text.as_bytes())?;
    if let Err(e) = fs::rename(&tmp, p) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(version(&text))
}

pub fn fresh(cur: &Loaded, j: &Json) -> Hr<()> {
    match j.get("version").and_then(Json::as_str) {
        Some(v) if v != cur.version => Err(Fail::new(409, &format!("{POSITIONS} changed on disk since it was read: reload the editor and try again"))),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KF_HASH: &str = "17067594426901953848";
    const DC_HASH: &str = "13690401647626643497";

    const CLASS_TEXT: &str = r#"{"format":1,"note":"x","entries":[
        {"name":"KF GS Know It All House","hash":"17067594426901953848","region":"Kokiri Forest","status":"movable","needs":["night"],"strict":["night"],"trickless":null,"tricks":[],"gimmick":null,"sub_area":false,"note":"n"},
        {"name":"KF GS Bean Patch","hash":"9623998892552467148","region":"Kokiri Forest","status":"stay","needs":["soil-and-bugs"],"strict":["soil-and-bugs"],"trickless":null,"tricks":[],"gimmick":"soil-and-bugs","sub_area":false,"note":"n"},
        {"name":"KF GS House of Twins","hash":"5000","region":"KF Outside Deku Tree","status":"movable","needs":["night"],"strict":["night"],"trickless":null,"tricks":[],"gimmick":null,"sub_area":false,"note":"n"},
        {"name":"Dodongos Cavern GS Back Room","hash":"13690401647626643497","region":"Dodongos Cavern Mouth","status":"movable","needs":["bombable"],"strict":["bombable"],"trickless":null,"tricks":[],"gimmick":null,"sub_area":false,"note":"n"},
        {"name":"Colossus GS Hill","hash":"11160993739666517210","region":"Desert Colossus","status":"trick","needs":null,"strict":null,"trickless":["bean+night"],"tricks":["logic_colossus_gs"],"gimmick":null,"sub_area":true,"note":"n"}
    ]}"#;

    fn cls() -> Vec<Class> {
        classes(CLASS_TEXT).unwrap()
    }

    const LEGACY: &str = r#"{"format": 1, "note": "Gold Skulltula spots, read by gs_move.rs",
 "entries": [
  {"hash": "13690401647626643497", "name": "Dodongos Cavern GS Back Room", "file": "Banc/DodongoCavern/DodongoCavern_Static.bcett.byml.zs", "to": [-39.26, 95.53, -103.21], "needs": ["bombable"], "obstacles": [{"kind": "boulder", "at": [-39.26, 95.53, -103.21]}], "rotate": [0.0, 1.9042, 0.0], "surface": "ground", "from": "panel mark 3"},
  {"hash": "17067594426901953848", "name": "KF GS Know It All House", "file": "Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs", "needs": ["night"], "spots": [{"to": [-85.66, 116.84, -19.17], "surface": "ground", "facing": 109.1}, {"to": [1, 2, 3], "container": "crate", "attach_hash": "77"}]}
 ],
 "skipped": [{"name": "KF GS Bean Patch"}]}"#;

    const KF_FILE: &str = "Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs";

    fn spot(id: &str, area: &str, extra: &str) -> String {
        format!(r#"{{"id":"{id}","area":"{area}","label":"{id} label","file":"{KF_FILE}","to":[1,2,3]{extra}}}"#)
    }

    fn doc(pool: &str, out: &str) -> Json {
        js::parse(&format!(r#"{{"format":2,"note":"n","pool":[{pool}],"excluded_vanilla":[{out}]}}"#)).unwrap()
    }

    #[test]
    fn areas_come_from_the_names_with_the_vanilla_quota_and_regions() {
        assert_eq!(area_of("KF GS Know It All House"), "KF");
        assert_eq!(area_of("Dodongos Cavern GS Back Room"), "Dodongos Cavern");
        assert_eq!(area_of("Odd Name"), "Odd Name");
        let a: Vec<Area> = areas(&cls());
        let names: Vec<&str> = a.iter().map(|x| x.area.as_str()).collect();
        assert_eq!(names, ["KF", "Dodongos Cavern", "Colossus"]);
        assert_eq!(a[0].quota, 3);
        assert_eq!(a[0].regions, ["Kokiri Forest", "KF Outside Deku Tree"]);
        assert_eq!(a[0].hashes.len(), 3);
        assert_eq!(cls()[1].gimmick.as_deref(), Some(SOIL));
    }

    #[test]
    fn a_valid_format_2_pool_passes() {
        let p: String = [
            spot("kf-a", "KF", r#","region":"Kokiri Forest","surface":"wall","facing":90,"room":3"#),
            spot("kf-b", "KF", r#","region":"Kokiri Forest","container":"crate","attach_hash":"9001","nocturnal":true"#),
            spot("kf-c", "KF", r#","region":"Kokiri Forest","obstacles":[{"kind":"boulder","at":[1,2,3],"facing":0}],"rotate":[0,1,0],"needs":["bombable"]"#),
        ]
        .join(",");
        let d: Json = doc(&p, &format!(r#"{{"hash":"{KF_HASH}","name":"KF GS Know It All House"}}"#));
        assert_eq!(check_doc(&d, &cls()), Vec::<String>::new());
        let once: Json = clean(&d, &cls());
        assert_eq!(check_doc(&once, &cls()), Vec::<String>::new());
        assert_eq!(clean(&once, &cls()), once);
        let pool: &[Json] = once.get("pool").and_then(Json::as_arr).unwrap();
        let first: Vec<&str> = pool[0].as_obj().unwrap().iter().map(|k| k.0.as_str()).collect();
        assert_eq!(first, ["id", "area", "label", "file", "region", "to", "surface", "facing", "room"]);
        assert!(pool.iter().all(|s| s.get("needs").is_none()), "{once}");
        assert!(!once.to_string().contains("needs"));
    }

    #[test]
    fn bad_pool_spots_and_unknown_fields_are_refused() {
        let ok: &str = r#","region":"Kokiri Forest""#;
        let cases: [(String, &str); 17] = [
            (spot("a", "KF", r#","region":"Kokiri Forest","container":"barrel""#), "container barrel"),
            (r#"{"id":"a","area":"KF","label":"l","file":"Banc/A/A_Static.bcett.byml.zs","region":"Kokiri Forest"}"#.to_string(), "to is missing"),
            (spot("a", "KF", r#","region":"Kokiri Forest","colour":"red""#), "unknown field colour"),
            (spot("a", "KF", r#","region":"Kokiri Forest","attach_hash":"5""#), "attach_hash needs a container"),
            (spot("a", "KF", r#","region":"Kokiri Forest","container":null,"attach_hash":"5""#), "attach_hash needs a container"),
            (spot("a", "KF", r#","region":"Kokiri Forest","container":"tree","attach_hash":"abc""#), "not a numeric hash"),
            (spot("a", "KF", r#","region":"Kokiri Forest","surface":"ceiling""#), "surface ceiling"),
            (spot("a", "KF", r#","region":"Kokiri Forest","obstacles":[{"kind":"boulder"}]"#), "at is missing"),
            (spot("a", "Hyrule Moon", ok), "area Hyrule Moon is not one of the 3"),
            (spot("a b", "KF", ok), "may hold only letters"),
            (spot("a", "KF", r#","region":"Kokiri Forest","room":1.5"#), "room must be a whole number"),
            (spot("a", "KF", r#","region":"Kokiri Forest","nocturnal":"yes""#), "nocturnal must be true or false"),
            (spot("a", "KF", ok).replace(r#""label":"a label""#, r#""label":"  ""#), "label must be a non-empty string"),
            (spot("a", "KF", ok).replace(KF_FILE, "Banc/../x.bcett.byml.zs"), "not a Banc map file"),
            (format!("{},{}", spot("a", "KF", ok), spot("a", "KF", ok)), "id a is used twice"),
            (spot("a", "KF", ""), "region is missing"),
            (spot("a", "KF", r#","region":"  ""#), "region must be a non-empty string"),
        ];
        for (p, why) in cases {
            let errs: Vec<String> = check_doc(&doc(&p, ""), &cls());
            assert!(errs.iter().any(|e| e.contains(why)), "{p}: {errs:?}");
        }
        let mut draft_errs: Vec<String> = Vec::new();
        check_pool_spot(&js::parse(&spot("a", "KF", "")).unwrap(), "spot", &areas(&cls()), false, &mut draft_errs);
        assert_eq!(draft_errs, Vec::<String>::new());
        let top: Json = js::parse(r#"{"format":1,"note":"n","pool":[],"excluded_vanilla":[],"entries":[]}"#).unwrap();
        let errs: Vec<String> = check_doc(&top, &cls());
        assert!(errs.iter().any(|e| e.contains("format must be 2")) && errs.iter().any(|e| e.contains("unknown field entries")), "{errs:?}");
        let out: [(&str, &str); 3] = [(r#"{"hash":"1","name":"X"}"#, "not a Gold Skulltula"), (r#"{"hash":"17067594426901953848","name":"Wrong"}"#, "is KF GS Know It All House"), (r#"{"hash":"17067594426901953848"}"#, "name is missing")];
        for (x, why) in out {
            let errs: Vec<String> = check_doc(&doc(&spot("k", "KF", ok), x), &cls());
            assert!(errs.iter().any(|e| e.contains(why)), "{x}: {errs:?}");
        }
    }

    #[test]
    fn an_area_may_not_drop_below_its_vanilla_quota() {
        let kf: String = format!(r#"{{"hash":"{KF_HASH}","name":"KF GS Know It All House"}}"#);
        let dc: String = format!(r#"{{"hash":"{DC_HASH}","name":"Dodongos Cavern GS Back Room"}}"#);
        let ok: &str = r#","region":"Kokiri Forest""#;
        let errs: Vec<String> = check_doc(&doc("", &kf), &cls());
        assert_eq!(errs.len(), 1, "{errs:?}");
        assert!(errs[0].contains("area KF: 3 vanilla - 1 excluded + 0 custom = 2 in its pool, below its quota of 3"), "{errs:?}");
        assert_eq!(check_doc(&doc(&spot("kf-1", "KF", ok), &kf), &cls()), Vec::<String>::new());
        let errs: Vec<String> = check_doc(&doc(&spot("kf-1", "KF", ok), &format!("{kf},{dc}")), &cls());
        assert!(errs.len() == 1 && errs[0].starts_with("area Dodongos Cavern:"), "{errs:?}");
        let c: Vec<Count> = counts(&doc(&spot("kf-1", "KF", ok), &kf), &areas(&cls()));
        assert_eq!((c[0].quota, c[0].excluded, c[0].custom, c[0].pool()), (3, 1, 1, 3));
        let twice: Vec<String> = check_doc(&doc(&spot("kf-1", "KF", ok), &format!("{kf},{kf}")), &cls());
        assert!(twice.iter().any(|e| e.contains("listed twice")), "{twice:?}");
    }

    #[test]
    fn a_format_1_file_is_migrated_into_a_clean_pool() {
        let c: Vec<Class> = cls();
        let raw: Json = js::parse(LEGACY).unwrap();
        assert!(is_legacy(&raw));
        let v: Json = clean(&raw, &c);
        assert!(!is_legacy(&v));
        assert_eq!(check_doc(&v, &c), Vec::<String>::new());
        assert_eq!(v.get("format").and_then(Json::as_i64), Some(2));
        assert_eq!(v.get("note").and_then(Json::as_str), Some(NOTE));
        assert_eq!(v.get("excluded_vanilla").and_then(Json::as_arr).map(<[Json]>::len), Some(0));
        let pool: &[Json] = v.get("pool").and_then(Json::as_arr).unwrap();
        let ids: Vec<&str> = pool.iter().filter_map(|s| s.get("id").and_then(Json::as_str)).collect();
        assert_eq!(ids, ["dodongos-cavern-gs-back-room-alt-1", "kf-gs-know-it-all-house-alt-1", "kf-gs-know-it-all-house-alt-2"]);
        let dc: &Json = &pool[0];
        assert_eq!(dc.get("area").and_then(Json::as_str), Some("Dodongos Cavern"));
        assert_eq!(dc.get("region").and_then(Json::as_str), Some("Dodongos Cavern Mouth"));
        assert_eq!(dc.get("label").and_then(Json::as_str), Some("Dodongos Cavern GS Back Room (alt 1)"));
        assert_eq!(dc.get("rotate").and_then(Json::as_arr).and_then(|r| r[1].as_f64()), Some(1.904));
        assert_eq!(dc.get("obstacles").and_then(Json::as_arr).map(<[Json]>::len), Some(1));
        assert!(dc.get("from").is_none() && dc.get("nocturnal").is_none());
        let kf: &Json = &pool[2];
        assert_eq!(kf.get("attach_hash").and_then(Json::as_str), Some("77"));
        assert_eq!(kf.get("nocturnal").and_then(Json::as_bool), Some(true));
        let keys: Vec<&str> = pool[1].as_obj().unwrap().iter().map(|k| k.0.as_str()).collect();
        assert_eq!(keys, ["id", "area", "label", "file", "region", "to", "surface", "facing", "nocturnal"]);
        assert!(!v.to_string().contains("needs"), "{v}");
        assert_eq!(clean(&v, &c), v);
        assert_eq!(unique_id("a", &BS::from(["a".to_string(), "a-2".to_string()])), "a-3");
        assert_eq!(slug("Dodongo's  Cavern GS!"), "dodongo-s-cavern-gs");
    }

    fn tmp(n: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-gs-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_save_round_trips_and_a_legacy_file_loads_as_format_2() {
        let d: PB = tmp("trip");
        fs::write(d.join(CLASSES), CLASS_TEXT).unwrap();
        let p: Paths = find(&[d.join("nothing"), d.clone()]).unwrap();
        assert_eq!(p.positions, d.join(POSITIONS));
        let first: Loaded = load(&p).unwrap();
        assert_eq!(first.version, "");
        assert!(!first.migrated);
        assert_eq!(first.doc, empty());
        fs::write(&p.positions, LEGACY).unwrap();
        let old: Loaded = load(&p).unwrap();
        assert!(old.migrated);
        assert_eq!(old.doc.get("pool").and_then(Json::as_arr).map(<[Json]>::len), Some(3));
        let src: Json = doc(&spot("kf-1", "KF", r#","to":[1.23456,2,3]"#).replace(r#""to":[1,2,3],"#, ""), "");
        let c: Json = clean(&src, &old.classes);
        let v: String = write(&p.positions, &c).unwrap();
        let back: Loaded = load(&p).unwrap();
        assert!(!back.migrated);
        assert_eq!(back.version, v);
        assert_eq!(back.doc, c);
        let to: &Json = back.doc.get("pool").and_then(Json::as_arr).unwrap()[0].get("to").unwrap();
        assert_eq!(to.as_arr().and_then(|t| t[0].as_f64()), Some(1.235));
        let raw: String = fs::read_to_string(&p.positions).unwrap();
        assert!(raw.starts_with("{\n  \"format\": 2,") && raw.ends_with("}\n"), "{raw}");
        assert!(fresh(&back, &Json::obj().with("version", "0".into())).is_err());
        assert!(fresh(&back, &Json::obj().with("version", v.as_str().into())).is_ok());
        assert!(fs::read_dir(&d).unwrap().all(|f| !f.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_spot_rules_match_the_build() {
        let bare = |obs: Vec<(String, [f64; 3])>| Spot { to: [0.0, 0.0, 0.0], facing: None, container: None, attach: None, surface: None, obstacles: obs, room: None };
        let run = |r: Option<&str>, s: &Spot| {
            let mut o: Said = Said::default();
            rules(s, r, &mut o);
            o
        };
        let near: Vec<(String, [f64; 3])> = vec![("boulder".to_string(), [0.5, 0.0, 0.0])];
        assert!(run(None, &bare(Vec::new())).errors.is_empty());
        let plain: Said = run(None, &bare(near.clone()));
        assert!(plain.errors.is_empty() && plain.warnings.is_empty());
        assert!(run(None, &bare(vec![("boulder".to_string(), [3.0, 0.0, 0.0])])).errors[0].contains("within 1.4"));
        let night: Said = run(Some("can_get_night_gs"), &bare(near.clone()));
        assert!(night.errors.is_empty() && night.warnings[0].contains("needs none of can_blast_or_smash"), "{:?}", night.warnings);
        assert!(run(Some("can_blast_or_smash and can_get_night_gs"), &bare(near.clone())).warnings.is_empty());
        assert!(run(Some("can_use(Megaton_Hammer)"), &bare(vec![("hammer_rock".to_string(), [0.2, 0.0, 0.0])])).warnings.is_empty());
        assert!(run(Some("Bombs"), &bare(vec![("hammer_rock".to_string(), [0.2, 0.0, 0.0])])).warnings[0].contains("hammer rock"));
        assert!(run(None, &bare(vec![("rock".to_string(), [1.0, 0.0, 0.0])])).errors[0].contains("within 3"));
        let s: Spot = spot_of(&js::parse(r#"{"to":[1,2,3],"facing":90,"surface":"wall"}"#).unwrap()).unwrap();
        assert_eq!((s.facing, s.surface.as_deref()), (Some(90.0), Some("wall")));
        let w: Vec<String> = doc_warnings_with(&clean(&js::parse(LEGACY).unwrap(), &cls()), &cls(), None);
        assert_eq!(w, Vec::<String>::new());
        let odd: Vec<String> = doc_warnings_with(&doc(&spot("kf-1", "KF", r#","region":"Lost Woods""#), ""), &cls(), None);
        assert!(odd[0].contains("region Lost Woods is not one of the regions of area KF"), "{odd:?}");
        let wr: BS<String> = BS::from(["Kokiri Forest".to_string(), "KF Midos House".to_string()]);
        assert_eq!(doc_warnings_with(&doc(&spot("kf-1", "KF", r#","region":"KF Midos House""#), ""), &cls(), Some(&wr)), Vec::<String>::new());
        let bad_w: Vec<String> = doc_warnings_with(&doc(&spot("kf-1", "KF", r#","region":"Nowhere""#), ""), &cls(), Some(&wr));
        assert!(bad_w[0].contains("region Nowhere is not a region of World/*.json"), "{bad_w:?}");
    }

    fn rq(method: &str, path: &str, query: &[(&str, &str)], own: bool, body: &str) -> ootrr_web::req::Req {
        let mut heads: Vec<(String, String)> = vec![("host".into(), "127.0.0.1:47840".into()), ("content-type".into(), "application/json".into())];
        if own {
            heads.push(("origin".into(), "http://127.0.0.1:47840".into()));
        }
        ootrr_web::req::Req { method: method.into(), path: path.into(), query: query.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), heads, body: body.as_bytes().to_vec() }
    }

    fn ask(a: &crate::api::Api, r: ootrr_web::req::Req) -> (u16, Json) {
        let o: crate::api::Answer = a.answer(&r);
        let t: String = String::from_utf8(o.body).unwrap();
        (o.status, js::parse(&t).unwrap())
    }

    #[test]
    fn the_state_and_save_routes_read_migrate_check_and_write_the_pool() {
        let d: PB = tmp("http");
        fs::write(d.join(CLASSES), CLASS_TEXT).unwrap();
        fs::write(d.join(POSITIONS), LEGACY).unwrap();
        let a: crate::api::Api = crate::api::Api::new(false, false).with_longshot_mod(Some(d.clone())).with_data_dir(Some(d.clone()));
        let (st, j): (u16, Json) = ask(&a, rq("GET", "/api/gs/state", &[], false, ""));
        assert_eq!(st, 200, "{j}");
        assert_eq!(j.get("classes").and_then(Json::as_arr).map(<[Json]>::len), Some(5));
        assert_eq!(j.get("game").and_then(Json::as_bool), Some(false));
        assert_eq!(j.get("migrated").and_then(Json::as_bool), Some(true));
        assert_eq!(j.get("positions").and_then(|p| p.get("format")).and_then(Json::as_i64), Some(2));
        let areas_j: &[Json] = j.get("areas").and_then(Json::as_arr).unwrap();
        assert_eq!(areas_j.len(), 3);
        assert_eq!(areas_j[0].get("area").and_then(Json::as_str), Some("KF"));
        assert_eq!(areas_j[0].get("quota").and_then(Json::as_i64), Some(3));
        assert_eq!(areas_j[0].get("custom_count").and_then(Json::as_i64), Some(2));
        let counts_j: &Json = j.get("counts").unwrap();
        assert_eq!((counts_j.get("vanilla").and_then(Json::as_i64), counts_j.get("custom").and_then(Json::as_i64), counts_j.get("pool").and_then(Json::as_i64)), (Some(5), Some(3), Some(8)));
        let bean: &Json = &j.get("classes").and_then(Json::as_arr).unwrap()[1];
        assert_eq!(bean.get("soil_fallback").and_then(Json::as_bool), Some(true));
        assert_eq!(bean.get("area").and_then(Json::as_str), Some("KF"));
        let pp: &str = j.get("paths").and_then(|p| p.get("positions_path")).and_then(Json::as_str).unwrap();
        assert_eq!(PB::from(pp), d.join(POSITIONS));
        let ver: String = j.get("version").and_then(Json::as_str).unwrap().to_string();
        let kf_out: String = format!(r#"{{"hash":"{KF_HASH}","name":"KF GS Know It All House"}}"#);
        let body: String = format!(r#"{{"version":"{ver}","pool":[{}],"excluded_vanilla":[{kf_out}]}}"#, spot("kf-1", "KF", r#","region":"Kokiri Forest""#));
        assert_eq!(ask(&a, rq("POST", "/api/gs/save", &[], false, &body)).0, 403);
        let bad: String = format!(r#"{{"pool":[{}]}}"#, spot("kf-1", "KF", r#","oops":1"#));
        let (st, j): (u16, Json) = ask(&a, rq("POST", "/api/gs/save", &[], true, &bad));
        assert!(st == 422 && j.get("error").and_then(Json::as_str).is_some_and(|e| e.contains("unknown field oops")), "{st} {j}");
        let (st, j): (u16, Json) = ask(&a, rq("POST", "/api/gs/save", &[], true, r#"{"pool":[],"entries":[]}"#));
        assert!(st == 422 && j.get("error").and_then(Json::as_str).is_some_and(|e| e.contains("request: unknown field entries")), "{st} {j}");
        let (st, j): (u16, Json) = ask(&a, rq("POST", "/api/gs/save", &[], true, r#"{"format":1,"pool":[]}"#));
        assert!(st == 422 && j.get("error").and_then(Json::as_str).is_some_and(|e| e.contains("format must be 2")), "{st} {j}");
        let short: String = format!(r#"{{"pool":[],"excluded_vanilla":[{kf_out}]}}"#);
        let (st, j): (u16, Json) = ask(&a, rq("POST", "/api/gs/save", &[], true, &short));
        assert!(st == 422 && j.get("error").and_then(Json::as_str).is_some_and(|e| e.contains("below its quota of 3")), "{st} {j}");
        assert_eq!(fs::read_to_string(d.join(POSITIONS)).unwrap(), LEGACY);
        let (st, j): (u16, Json) = ask(&a, rq("POST", "/api/gs/save", &[], true, &body));
        assert_eq!(st, 200, "{j}");
        assert_eq!(j.get("saved_path").and_then(Json::as_str).map(PB::from), Some(d.join(POSITIONS)));
        let saved: Json = js::parse(&fs::read_to_string(d.join(POSITIONS)).unwrap()).unwrap();
        assert_eq!(saved.get("format").and_then(Json::as_i64), Some(2));
        assert!(!saved.to_string().contains("needs"), "{saved}");
        assert_eq!(saved.get("note").and_then(Json::as_str), Some(NOTE));
        assert_eq!(saved.get("pool").and_then(Json::as_arr).map(<[Json]>::len), Some(1));
        assert_eq!(saved.get("excluded_vanilla").and_then(Json::as_arr).map(<[Json]>::len), Some(1));
        assert_eq!(ask(&a, rq("POST", "/api/gs/save", &[], true, &body)).0, 409);
        let (_, j): (u16, Json) = ask(&a, rq("GET", "/api/gs/state", &[], false, ""));
        assert_eq!(j.get("migrated").and_then(Json::as_bool), Some(false));
        let kf: &Json = &j.get("classes").and_then(Json::as_arr).unwrap()[0];
        assert_eq!(kf.get("excluded").and_then(Json::as_bool), Some(true));
        assert_eq!(ask(&a, rq("POST", "/api/gs/entry", &[], true, "{}")).0, 404);
        assert_eq!(ask(&a, rq("DELETE", "/api/gs/entry", &[("hash", KF_HASH)], true, "")).0, 405);
        assert_eq!(ask(&a, rq("GET", "/api/gs/map", &[("name", "KokiriForest_Child")], false, "")).0, 409);
        assert_eq!(ask(&a, rq("POST", "/api/gs/check-spot", &[], false, r#"{"map":"KokiriForest_Child","spot":{"to":[1,2,3]}}"#)).0, 409);
        assert_eq!(ask(&a, rq("DELETE", "/api/info", &[], true, "")).0, 405);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_search_order_prefers_the_data_folder_then_the_longshot_mod_data() {
        let d: PB = tmp("dirs");
        let all: Vec<PB> = dirs(Some(&d.join("data")), Some(&d.join("modkit")));
        assert_eq!(all[0], d.join("data"));
        assert!(all.contains(&d.join("modkit").join("data")));
        assert!(find(&[d.join("a"), d.join("b")]).unwrap_err().msg.contains("no gs_classes.json"));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn shown_paths_collapse_dots_and_use_forward_slashes() {
        let raw: PB = PB::from("/workspace/modkit").join("..").join("wt").join(".").join("ootrr").join("feature-gs-relocate").join("data").join(POSITIONS);
        let s: String = shown(&raw);
        assert_eq!(s, "/workspace/wt/ootrr/feature-gs-relocate/data/gs_positions.json");
        assert!(!s.contains("..") && !s.contains('\\') && !s.contains("/./"), "{s}");
        assert_eq!(tidy(&PB::from("a/../../b")), PB::from("../b"));
        assert_eq!(shown(&PB::from("/x/../..")), "/");
        let d: PB = tmp("tidy");
        let deep: PB = d.join("modkit").join("..").join("data");
        fs::create_dir_all(d.join("modkit")).unwrap();
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join(CLASSES), "{}").unwrap();
        let p: Paths = find(std::slice::from_ref(&deep)).unwrap();
        assert_eq!(p.positions, d.join("data").join(POSITIONS));
        assert!(!shown(&p.classes).contains(".."));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_positions_write_waits_for_the_data_lock() {
        let d: PB = tmp("lock");
        let p: PB = d.join(POSITIONS);
        let q: PB = p.clone();
        let v: String = crate::data_lock::waits(move || write(&q, &empty())).unwrap();
        assert_eq!(v, version(&fs::read_to_string(&p).unwrap()));
        fs::remove_dir_all(&d).unwrap();
    }
}
