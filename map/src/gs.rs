use std::collections::BTreeSet as BS;
use std::fs;
use std::path::{Component as Pc, Path as P, PathBuf as PB};

use ootrr_core::error::Res;
use ootrr_core::json::{self as js, Json};
use ootrr_web::error::{Fail, Hr};

pub const POSITIONS: &str = "gs_positions.json";
pub const CLASSES: &str = "gs_classes.json";
pub const GS_DATA_ENV: &str = "OOTRR_GS_DATA_DIR";
pub const NOTE: &str = "Gold Skulltula spots, read by gs_move.rs";
pub const NEEDS: [&str; 17] = ["none", "night", "hookshot", "boomerang", "longshot", "ranged", "bombable", "hammer", "soil-and-bugs", "song", "scarecrow", "fire", "bean", "keys", "lens", "tree", "crate"];
pub const SURFACES: [&str; 2] = ["wall", "ground"];
pub const CONTAINERS: [&str; 2] = ["crate", "tree"];
pub const OBSTACLES: [(&str, &str); 4] = [("boulder", "Obj_BrokenRock_A_01"), ("hammer_rock", "Obj_BrokenRock_A_02"), ("rock", "Obj_LiftRock_A_01"), ("silver", "Obj_LiftRock_B_01")];
pub const LITERAL: [&str; 2] = ["Obj_", "Land_"];
pub const STAY: [&str; 7] = ["soil-and-bugs", "song", "scarecrow", "fire", "bean", "keys", "lens"];
pub const UNMET: [&str; 4] = ["hookshot", "boomerang", "longshot", "ranged"];
pub const BLOCKED: [&str; 2] = ["trick", "mixed"];
pub const LOCKS: [(&str, &str, &str); 2] = [("bombable", "boulder", "bombable block"), ("hammer", "hammer_rock", "hammer rock")];
pub const STAY_REACH: f64 = 5.0;
pub const LOCK_REACH: f64 = 1.4;
pub const APPROACH_GAP: f64 = 3.0;
pub const SAME_SPOT: f64 = 0.5;
pub const ROOM_BAND: f64 = 6.0;
const TOP_KEYS: [&str; 4] = ["format", "note", "entries", "skipped"];
const ENTRY_KEYS: [&str; 11] = ["hash", "name", "file", "needs", "spots", "to", "surface", "facing", "rotate", "obstacles", "from"];
const SPOT_KEYS: [&str; 7] = ["to", "surface", "container", "attach_hash", "facing", "rotate", "obstacles"];
const LEGACY_KEYS: [&str; 4] = ["to", "surface", "facing", "rotate"];
const OBSTACLE_KEYS: [&str; 3] = ["kind", "at", "facing"];
const SKIP_KEYS: [&str; 2] = ["name", "hash"];

#[derive(Clone, Debug, PartialEq)]
pub struct Paths {
    pub positions: PB,
    pub classes: PB,
}

#[derive(Clone, Debug)]
pub struct Class {
    pub hash: String,
    pub name: String,
    pub status: String,
    pub needs: Vec<String>,
    pub row: Json,
}

pub struct Loaded {
    pub classes: Vec<Class>,
    pub doc: Json,
    pub version: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub to: [f64; 3],
    pub container: Option<String>,
    pub attach: Option<u64>,
    pub surface: Option<String>,
    pub obstacles: Vec<(String, [f64; 3])>,
}

#[derive(Default, Debug)]
pub struct Said {
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

pub fn dirs(gs_data: Option<&P>, data_dir: Option<&P>, modkit: Option<&P>) -> Vec<PB> {
    let mut out: Vec<PB> = Vec::new();
    if let Some(d) = gs_data {
        out.push(d.to_path_buf());
    }
    if let Some(v) = std::env::var_os(GS_DATA_ENV).filter(|x| !x.is_empty()) {
        out.push(PB::from(v));
    }
    if let Some(d) = data_dir {
        out.push(d.to_path_buf());
    }
    if let Some(m) = modkit {
        out.push(m.join("data"));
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
    let mut looked: Vec<String> = Vec::new();
    for d in dirs {
        let at: PB = tidy(d);
        if at.join(CLASSES).is_file() {
            return Ok(Paths { positions: at.join(POSITIONS), classes: at.join(CLASSES) });
        }
        looked.push(at.display().to_string());
    }
    Err(Fail::new(409, &format!("no {CLASSES} was found, so the Gold Skulltula editor has nothing to show (looked in {})", looked.join(", "))))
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
    Json::obj().with("format", Json::Int(1)).with("note", NOTE.into()).with("entries", Json::Arr(Vec::new())).with("skipped", Json::Arr(Vec::new()))
}

fn strs(j: Option<&Json>) -> Vec<String> {
    j.and_then(Json::as_arr).unwrap_or(&[]).iter().filter_map(Json::as_str).map(str::to_string).collect()
}

pub fn classes(text: &str) -> Res<Vec<Class>> {
    let j: Json = js::parse(text)?;
    let rows: &[Json] = j.get("entries").and_then(Json::as_arr).ok_or(ootrr_core::error::Error::Format("gs_classes.json has no entries list"))?;
    let mut out: Vec<Class> = Vec::new();
    for r in rows {
        let hash: &str = r.get("hash").and_then(Json::as_str).ok_or(ootrr_core::error::Error::Format("a gs_classes.json row has no hash"))?;
        let name: &str = r.get("name").and_then(Json::as_str).ok_or(ootrr_core::error::Error::Format("a gs_classes.json row has no name"))?;
        let status: &str = r.get("status").and_then(Json::as_str).unwrap_or("");
        out.push(Class { hash: hash.to_string(), name: name.to_string(), status: status.to_string(), needs: strs(r.get("needs")), row: r.clone() });
    }
    Ok(out)
}

pub fn load(p: &Paths) -> Hr<Loaded> {
    let ct: String = fs::read_to_string(&p.classes).map_err(|e| Fail::new(422, &format!("{} can't be read: {e}", p.classes.display())))?;
    let classes: Vec<Class> = classes(&ct)?;
    let (doc, version): (Json, String) = match fs::read_to_string(&p.positions) {
        Ok(t) => (js::parse(&t).map_err(|e| Fail::new(422, &format!("{} is not JSON: {e}", p.positions.display())))?, version(&t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (empty(), String::new()),
        Err(e) => return Err(Fail::new(422, &format!("{} can't be read: {e}", p.positions.display()))),
    };
    Ok(Loaded { classes, doc, version })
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

pub fn normalize(e: &Json) -> Json {
    let mut out: Json = Json::obj();
    for k in ["hash", "name", "file", "needs"] {
        if let Some(v) = e.get(k) {
            out.put(k, v.clone());
        }
    }
    let spots: Vec<Json> = match e.get("spots").and_then(Json::as_arr) {
        Some(s) => s.iter().map(|x| spot_clean(x, &SPOT_KEYS)).collect(),
        None if e.get("to").is_some() => {
            let mut s: Json = spot_clean(e, &LEGACY_KEYS);
            if let Some(o) = e.get("obstacles").filter(|o| o.as_arr().is_some_and(|a| !a.is_empty())) {
                s.put("obstacles", round(o));
            }
            vec![s]
        }
        None => Vec::new(),
    };
    out.put("spots", Json::Arr(spots));
    if let Some(f) = e.get("from") {
        out.put("from", f.clone());
    }
    out
}

pub fn clean(d: &Json) -> Json {
    let entries: Vec<Json> = d.get("entries").and_then(Json::as_arr).unwrap_or(&[]).iter().map(normalize).collect();
    let skipped: Vec<Json> = d.get("skipped").and_then(Json::as_arr).unwrap_or(&[]).iter().map(|s| spot_clean(s, &SKIP_KEYS)).collect();
    let note: &str = d.get("note").and_then(Json::as_str).filter(|n| !n.is_empty()).unwrap_or(NOTE);
    Json::obj().with("format", Json::Int(1)).with("note", note.into()).with("entries", Json::Arr(entries)).with("skipped", Json::Arr(skipped))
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
            Some(s) if !s.is_empty() => Some(s),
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

pub fn obstacle_known(kind: &str) -> bool {
    OBSTACLES.iter().any(|o| o.0 == kind) || (LITERAL.iter().any(|p| kind.starts_with(p)) && kind.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

fn obstacle_actor(kind: &str) -> &str {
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

pub fn check_spot(s: &Json, at: &str, errs: &mut Vec<String>) {
    if !keys(s, &SPOT_KEYS, at, errs) {
        return;
    }
    triple(s.get("to"), at, "to", true, errs);
    if let Some(v) = text(s.get("surface"), at, "surface", false, errs)
        && !SURFACES.contains(&v)
    {
        errs.push(format!("{at}: surface {v} is not wall or ground"));
    }
    let container: Option<&str> = text(s.get("container"), at, "container", false, errs);
    if let Some(c) = container
        && !CONTAINERS.contains(&c)
    {
        errs.push(format!("{at}: container {c} is not crate or tree"));
    }
    if let Some(h) = text(s.get("attach_hash"), at, "attach_hash", false, errs) {
        if h.parse::<u64>().is_err() {
            errs.push(format!("{at}: attach_hash {h} is not a numeric hash"));
        }
        if s.get("container").is_none() {
            errs.push(format!("{at}: attach_hash needs a container"));
        }
    }
    number(s.get("facing"), at, "facing", errs);
    triple(s.get("rotate"), at, "rotate", false, errs);
    check_obstacles(s.get("obstacles"), at, errs);
}

fn check_entry(e: &Json, at: &str, cls: &[Class], errs: &mut Vec<String>) -> Option<String> {
    if !keys(e, &ENTRY_KEYS, at, errs) {
        return None;
    }
    let hash: Option<&str> = text(e.get("hash"), at, "hash", true, errs);
    let name: Option<&str> = text(e.get("name"), at, "name", true, errs);
    let at: String = format!("{at} ({})", name.unwrap_or("no name"));
    if let Some(h) = hash {
        if h.parse::<u64>().is_err() {
            errs.push(format!("{at}: hash {h} is not numeric"));
        }
        match class_of(cls, h) {
            None => errs.push(format!("{at}: hash {h} is not a Gold Skulltula in {CLASSES}")),
            Some(c) => {
                if name.is_some_and(|n| n != c.name) {
                    errs.push(format!("{at}: hash {h} is {} in {CLASSES}", c.name));
                }
                if BLOCKED.contains(&c.status.as_str()) {
                    errs.push(format!("{at}: its class is {}, so its needs are not one set and it can't be moved yet", c.status));
                }
            }
        }
    }
    if let Some(f) = text(e.get("file"), &at, "file", true, errs)
        && !(f.starts_with("Banc/") && f.ends_with(".bcett.byml.zs"))
    {
        errs.push(format!("{at}: file {f} is not a Banc map file"));
    }
    match e.get("needs").and_then(Json::as_arr) {
        None => errs.push(format!("{at}: needs must be a list")),
        Some([]) => errs.push(format!("{at}: needs must list one or more of {}", NEEDS.join(", "))),
        Some(list) => {
            let mut seen: BS<&str> = BS::new();
            for n in list {
                match n.as_str() {
                    Some(v) if NEEDS.contains(&v) => {
                        if !seen.insert(v) {
                            errs.push(format!("{at}: need {v} is listed twice"));
                        }
                    }
                    _ => errs.push(format!("{at}: need {} is not one of {}", n.as_str().map(str::to_string).unwrap_or_else(|| n.to_string()), NEEDS.join(", "))),
                }
            }
            if seen.len() > 1 && seen.contains("none") {
                errs.push(format!("{at}: none must stand alone in needs"));
            }
        }
    }
    match (e.get("spots"), e.get("to")) {
        (Some(s), _) => match s.as_arr() {
            Some([]) => errs.push(format!("{at}: spots must hold one or more spots")),
            Some(list) => {
                for (i, x) in list.iter().enumerate() {
                    check_spot(x, &format!("{at} spot {}", i + 1), errs);
                }
            }
            None => errs.push(format!("{at}: spots must be a list")),
        },
        (None, Some(_)) => {
            triple(e.get("to"), &at, "to", true, errs);
            if let Some(v) = text(e.get("surface"), &at, "surface", false, errs)
                && !SURFACES.contains(&v)
            {
                errs.push(format!("{at}: surface {v} is not wall or ground"));
            }
            number(e.get("facing"), &at, "facing", errs);
            triple(e.get("rotate"), &at, "rotate", false, errs);
            check_obstacles(e.get("obstacles"), &at, errs);
        }
        (None, None) => errs.push(format!("{at}: spots is missing")),
    }
    if e.get("spots").is_some() && e.get("obstacles").is_some() {
        errs.push(format!("{at}: obstacles go inside each spot, not on the entry"));
    }
    if let Some(f) = e.get("from")
        && f.as_str().is_none()
    {
        errs.push(format!("{at}: from must be a string"));
    }
    hash.map(str::to_string)
}

pub fn check_doc(d: &Json, cls: &[Class]) -> Vec<String> {
    let mut errs: Vec<String> = Vec::new();
    if !keys(d, &TOP_KEYS, "positions", &mut errs) {
        return errs;
    }
    if d.get("format").and_then(Json::as_i64) != Some(1) {
        errs.push("positions: format must be 1".to_string());
    }
    text(d.get("note"), "positions", "note", true, &mut errs);
    match d.get("entries").and_then(Json::as_arr) {
        None => errs.push("positions: entries must be a list".to_string()),
        Some(list) => {
            let mut seen: BS<String> = BS::new();
            for (i, e) in list.iter().enumerate() {
                if let Some(h) = check_entry(e, &format!("entry {}", i + 1), cls, &mut errs)
                    && !seen.insert(h.clone())
                {
                    errs.push(format!("entry {}: hash {h} is listed twice", i + 1));
                }
            }
        }
    }
    match d.get("skipped").and_then(Json::as_arr) {
        None => errs.push("positions: skipped must be a list".to_string()),
        Some(list) => {
            for (i, s) in list.iter().enumerate() {
                let at: String = format!("skipped {}", i + 1);
                if keys(s, &SKIP_KEYS, &at, &mut errs) {
                    text(s.get("name"), &at, "name", true, &mut errs);
                    if let Some(h) = s.get("hash")
                        && h.as_str().is_none()
                    {
                        errs.push(format!("{at}: hash must be a string"));
                    }
                }
            }
        }
    }
    errs
}

pub fn spot_of(j: &Json) -> Option<Spot> {
    let t: &[Json] = j.get("to")?.as_arr()?;
    let to: [f64; 3] = [t.first()?.as_f64()?, t.get(1)?.as_f64()?, t.get(2)?.as_f64()?];
    let obstacles: Vec<(String, [f64; 3])> = j
        .get("obstacles")
        .and_then(Json::as_arr)
        .unwrap_or(&[])
        .iter()
        .filter_map(|o| {
            let a: &[Json] = o.get("at")?.as_arr()?;
            Some((o.get("kind")?.as_str()?.to_string(), [a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?]))
        })
        .collect();
    Some(Spot {
        to,
        container: j.get("container").and_then(Json::as_str).map(str::to_string),
        attach: j.get("attach_hash").and_then(Json::as_str).and_then(|h| h.parse().ok()),
        surface: j.get("surface").and_then(Json::as_str).map(str::to_string),
        obstacles,
    })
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

pub fn rules(needs: &[String], vanilla: Option<[f64; 3]>, s: &Spot, out: &mut Said) {
    let has = |n: &str| needs.iter().any(|x| x == n);
    for (class, kind, what) in LOCKS {
        let actor: &str = obstacle_actor(kind);
        let here: Vec<&(String, [f64; 3])> = s.obstacles.iter().filter(|o| obstacle_actor(&o.0) == actor).collect();
        let locked: bool = has(class);
        if locked && here.is_empty() {
            out.errors.push(format!("needs {class}, so the spot needs a {what} (Add {kind}) and has none"));
        } else if !locked && !here.is_empty() {
            out.errors.push(format!("has a {what}, but needs do not list {class}: a new spot may not ask for more than the old one"));
        } else if locked && !here.iter().any(|o| flat(o.1, s.to) <= LOCK_REACH) {
            out.errors.push(format!("its {what} must sit within {LOCK_REACH} m of the spot to lock it"));
        }
    }
    for o in &s.obstacles {
        let a: &str = obstacle_actor(&o.0);
        let locks: bool = LOCKS.iter().any(|l| obstacle_actor(l.1) == a);
        if !locks && flat(o.1, s.to) < APPROACH_GAP {
            out.errors.push(format!("its {} stands within {APPROACH_GAP} m of the spot", o.0));
        }
    }
    if let Some(v) = vanilla {
        let d: f64 = dist(v, s.to);
        if let Some(n) = needs.iter().find(|n| STAY.contains(&n.as_str()))
            && d > STAY_REACH
        {
            out.errors.push(format!("needs {n}, so it must stay within {STAY_REACH} m of its vanilla spot (it is {d:.1} m away)"));
        }
        if d < SAME_SPOT {
            out.warnings.push("this is the vanilla spot, which is always in the pool".to_string());
        }
    }
    if s.container.is_some() && s.surface.as_deref() == Some("wall") {
        out.warnings.push("a crate or tree stands on the ground, so surface wall is not used".to_string());
    }
    if s.attach.is_some() && !s.obstacles.is_empty() {
        out.warnings.push("an attached crate or tree keeps its own spot, so check the obstacles still lock it".to_string());
    }
}

pub fn doc_warnings(d: &Json, cls: &[Class], vanilla: &dyn Fn(&str) -> Option<[f64; 3]>) -> Said {
    let mut out: Said = Said::default();
    for e in d.get("entries").and_then(Json::as_arr).unwrap_or(&[]) {
        let hash: &str = e.get("hash").and_then(Json::as_str).unwrap_or("");
        let name: &str = e.get("name").and_then(Json::as_str).unwrap_or(hash);
        let needs: Vec<String> = strs(e.get("needs"));
        if let Some(c) = class_of(cls, hash)
            && !c.needs.is_empty()
            && c.needs != needs
        {
            out.warnings.push(format!("{name}: needs {} differ from {CLASSES} ({})", needs.join("+"), c.needs.join("+")));
        }
        let v: Option<[f64; 3]> = vanilla(hash);
        for (i, sj) in e.get("spots").and_then(Json::as_arr).unwrap_or(&[]).iter().enumerate() {
            let Some(s) = spot_of(sj) else {
                continue;
            };
            let mut said: Said = Said::default();
            rules(&needs, v, &s, &mut said);
            out.errors.extend(said.errors.iter().map(|w| format!("{name} spot {}: {w}", i + 1)));
            out.warnings.extend(said.warnings.iter().map(|w| format!("{name} spot {}: {w}", i + 1)));
        }
    }
    let skipped: BS<String> = strs_of(d.get("skipped"), "name");
    for e in d.get("entries").and_then(Json::as_arr).unwrap_or(&[]) {
        if let Some(n) = e.get("name").and_then(Json::as_str).filter(|n| skipped.contains(*n)) {
            out.warnings.push(format!("{n} has spots and is marked skipped"));
        }
    }
    out
}

fn strs_of(j: Option<&Json>, k: &str) -> BS<String> {
    j.and_then(Json::as_arr).unwrap_or(&[]).iter().filter_map(|x| x.get(k).and_then(Json::as_str)).map(str::to_string).collect()
}

pub fn write(p: &P, d: &Json) -> Res<String> {
    let text: String = format!("{}\n", d.pretty());
    let name: String = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| POSITIONS.to_string());
    let tmp: PB = p.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    if let Err(e) = fs::write(&tmp, text.as_bytes()).and_then(|_| fs::rename(&tmp, p)) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(version(&text))
}

pub fn fresh_str(cur: &Loaded, given: Option<&str>) -> Hr<()> {
    if cur.version.is_empty() {
        return match given {
            None | Some("") => Ok(()),
            Some(_) => Err(Fail::new(409, &format!("{POSITIONS} changed on disk since it was read: reload the editor and try again"))),
        };
    }
    match given {
        Some(v) if v == cur.version => Ok(()),
        None => Err(Fail::new(409, &format!("{POSITIONS} version is required to save changes: reload the editor and try again"))),
        Some(_) => Err(Fail::new(409, &format!("{POSITIONS} changed on disk since it was read: reload the editor and try again"))),
    }
}

pub fn fresh(cur: &Loaded, j: &Json) -> Hr<()> {
    fresh_str(cur, j.get("version").and_then(Json::as_str))
}

pub fn upsert(d: &Json, e: &Json) -> Json {
    let hash: Option<&str> = e.get("hash").and_then(Json::as_str);
    let mut entries: Vec<Json> = d.get("entries").and_then(Json::as_arr).unwrap_or(&[]).to_vec();
    match entries.iter().position(|x| x.get("hash").and_then(Json::as_str) == hash) {
        Some(i) => entries[i] = e.clone(),
        None => entries.push(e.clone()),
    }
    d.clone().with("entries", Json::Arr(entries))
}

pub fn remove(d: &Json, hash: &str) -> Option<Json> {
    let entries: &[Json] = d.get("entries").and_then(Json::as_arr).unwrap_or(&[]);
    let kept: Vec<Json> = entries.iter().filter(|x| x.get("hash").and_then(Json::as_str) != Some(hash)).cloned().collect();
    if kept.len() == entries.len() {
        return None;
    }
    Some(d.clone().with("entries", Json::Arr(kept)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cls() -> Vec<Class> {
        let t: &str = r#"{"format":1,"note":"x","entries":[
            {"name":"KF GS Know It All House","hash":"17067594426901953848","region":"Kokiri Forest","status":"movable","needs":["night"],"strict":["night"],"trickless":null,"tricks":[],"gimmick":null,"sub_area":false,"note":"n"},
            {"name":"Dodongos Cavern GS Back Room","hash":"13690401647626643497","region":"Dodongos Cavern Mouth","status":"movable","needs":["bombable"],"strict":["bombable"],"trickless":null,"tricks":[],"gimmick":null,"sub_area":false,"note":"n"},
            {"name":"Colossus GS Hill","hash":"11160993739666517210","region":"Desert Colossus","status":"trick","needs":null,"strict":null,"trickless":["bean+night"],"tricks":["logic_colossus_gs"],"gimmick":null,"sub_area":true,"note":"n"},
            {"name":"Colossus GS Bean Patch","hash":"234735562946824289","region":"Desert Colossus","status":"stay","needs":["soil-and-bugs"],"strict":["soil-and-bugs"],"trickless":null,"tricks":[],"gimmick":"soil-and-bugs","sub_area":false,"note":"n"}
        ]}"#;
        classes(t).unwrap()
    }

    const LEGACY: &str = r#"{"format": 1, "note": "Gold Skulltula spots, read by gs_move.rs",
 "entries": [
  {"hash": "13690401647626643497", "name": "Dodongos Cavern GS Back Room", "file": "Banc/DodongoCavern/DodongoCavern_Static.bcett.byml.zs", "to": [-39.26, 95.53, -103.21], "needs": ["bombable"], "obstacles": [{"kind": "boulder", "at": [-39.26, 95.53, -103.21]}], "rotate": [0.0, 1.9042, 0.0], "surface": "ground", "from": "panel mark 3"},
  {"hash": "17067594426901953848", "name": "KF GS Know It All House", "file": "Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs", "to": [-85.66, 116.84, -19.17], "needs": ["night"], "rotate": [0.0, 2.878, 0.0], "surface": "ground", "from": "panel mark 4"}
 ],
 "skipped": []}"#;

    fn doc(entries: &str) -> Json {
        js::parse(&format!(r#"{{"format":1,"note":"n","entries":[{entries}],"skipped":[]}}"#)).unwrap()
    }

    const KF: &str = r#""hash":"17067594426901953848","name":"KF GS Know It All House","file":"Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs","needs":["night"]"#;

    #[test]
    fn a_valid_multi_spot_entry_with_crates_and_trees_passes() {
        let d: Json = doc(&format!(r#"{{{KF},"spots":[{{"to":[1,2,3],"surface":"wall","facing":90}},{{"to":[4,5,6],"container":"crate"}},{{"to":[7,8,9],"container":"tree","attach_hash":"9001"}},{{"to":[1,1,1],"container":"crate","attach_hash":"12","facing":45.5,"rotate":[0,1,0]}}]}}"#));
        assert_eq!(check_doc(&d, &cls()), Vec::<String>::new());
    }

    #[test]
    fn bad_spots_and_unknown_fields_are_refused() {
        let cases: [(&str, &str); 9] = [
            (r#"{"to":[1,2,3],"container":"barrel"}"#, "container barrel"),
            (r#"{"surface":"wall"}"#, "to is missing"),
            (r#"{"to":[1,2,3],"colour":"red"}"#, "unknown field colour"),
            (r#"{"to":[1,2,3],"attach_hash":"5"}"#, "attach_hash needs a container"),
            (r#"{"to":[1,2,3],"container":"tree","attach_hash":"abc"}"#, "not a numeric hash"),
            (r#"{"to":[1,2],"surface":"ground"}"#, "three numbers"),
            (r#"{"to":[1,2,3],"surface":"ceiling"}"#, "surface ceiling"),
            (r#"{"to":[1,2,3],"obstacles":[{"kind":"boulder"}]}"#, "at is missing"),
            (r#"{"to":[1,2,3],"obstacles":[{"kind":"pebble","at":[1,2,3],"size":2}]}"#, "unknown field size"),
        ];
        for (spot, why) in cases {
            let errs: Vec<String> = check_doc(&doc(&format!(r#"{{{KF},"spots":[{spot}]}}"#)), &cls());
            assert!(errs.iter().any(|e| e.contains(why)), "{spot}: {errs:?}");
        }
        let errs: Vec<String> = check_doc(&doc(&format!(r#"{{{KF},"spots":[]}}"#)), &cls());
        assert!(errs.iter().any(|e| e.contains("one or more spots")), "{errs:?}");
        let errs: Vec<String> = check_doc(&doc(&format!(r#"{{{KF},"spots":[{{"to":[1,2,3]}}],"obstacles":[{{"kind":"boulder","at":[1,2,3]}}],"extra":1}}"#)), &cls());
        assert!(errs.iter().any(|e| e.contains("obstacles go inside each spot")), "{errs:?}");
        assert!(errs.iter().any(|e| e.contains("unknown field extra")), "{errs:?}");
        let errs: Vec<String> = check_doc(&doc(&format!(r#"{{{KF}}}"#)), &cls());
        assert!(errs.iter().any(|e| e.contains("spots is missing")), "{errs:?}");
        let top: Json = js::parse(r#"{"format":2,"note":"n","entries":[],"skipped":[],"x":1}"#).unwrap();
        let errs: Vec<String> = check_doc(&top, &cls());
        assert!(errs.iter().any(|e| e.contains("format must be 1")) && errs.iter().any(|e| e.contains("unknown field x")), "{errs:?}");
    }

    #[test]
    fn hashes_names_needs_and_classes_are_checked() {
        let c: Vec<Class> = cls();
        let one = |e: &str| check_doc(&doc(e), &c);
        assert!(one(r#"{"hash":"1","name":"X","file":"Banc/A/A_Static.bcett.byml.zs","needs":["none"],"spots":[{"to":[1,2,3]}]}"#).iter().any(|e| e.contains("not a Gold Skulltula")));
        assert!(one(r#"{"hash":"17067594426901953848","name":"Wrong","file":"Banc/A/A_Static.bcett.byml.zs","needs":["night"],"spots":[{"to":[1,2,3]}]}"#).iter().any(|e| e.contains("is KF GS Know It All House")));
        assert!(one(r#"{"hash":"17067594426901953848","name":"KF GS Know It All House","file":"x.json","needs":["night"],"spots":[{"to":[1,2,3]}]}"#).iter().any(|e| e.contains("not a Banc map file")));
        assert!(one(r#"{"hash":"17067594426901953848","name":"KF GS Know It All House","file":"Banc/A/A_Static.bcett.byml.zs","needs":["none","night"],"spots":[{"to":[1,2,3]}]}"#).iter().any(|e| e.contains("stand alone")));
        assert!(one(r#"{"hash":"17067594426901953848","name":"KF GS Know It All House","file":"Banc/A/A_Static.bcett.byml.zs","needs":["flying"],"spots":[{"to":[1,2,3]}]}"#).iter().any(|e| e.contains("need flying")));
        assert!(one(r#"{"hash":"11160993739666517210","name":"Colossus GS Hill","file":"Banc/A/A_Static.bcett.byml.zs","needs":["night"],"spots":[{"to":[1,2,3]}]}"#).iter().any(|e| e.contains("class is trick")));
        let twice: String = format!(r#"{{{KF},"spots":[{{"to":[1,2,3]}}]}},{{{KF},"spots":[{{"to":[1,2,3]}}]}}"#);
        assert!(one(&twice).iter().any(|e| e.contains("listed twice")));
    }

    #[test]
    fn the_legacy_file_is_valid_and_becomes_clean_spots() {
        let c: Vec<Class> = cls();
        let d: Json = js::parse(LEGACY).unwrap();
        assert_eq!(check_doc(&d, &c), Vec::<String>::new());
        let v: Json = clean(&d);
        assert_eq!(check_doc(&v, &c), Vec::<String>::new());
        let e: &Json = &v.get("entries").and_then(Json::as_arr).unwrap()[0];
        assert!(e.get("to").is_none() && e.get("obstacles").is_none() && e.get("rotate").is_none());
        let s: &Json = &e.get("spots").and_then(Json::as_arr).unwrap()[0];
        assert_eq!(s.get("surface").and_then(Json::as_str), Some("ground"));
        assert_eq!(s.get("obstacles").and_then(Json::as_arr).map(<[Json]>::len), Some(1));
        assert_eq!(s.get("rotate").and_then(Json::as_arr).and_then(|r| r[1].as_f64()), Some(1.904));
        assert_eq!(e.get("from").and_then(Json::as_str), Some("panel mark 3"));
        let keys: Vec<&str> = e.as_obj().unwrap().iter().map(|k| k.0.as_str()).collect();
        assert_eq!(keys, ["hash", "name", "file", "needs", "spots", "from"]);
    }

    fn tmp(n: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-gs-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_save_round_trips_and_keeps_format_note_entries_and_skipped() {
        let d: PB = tmp("trip");
        fs::write(d.join(CLASSES), r#"{"format":1,"entries":[{"name":"KF GS Know It All House","hash":"17067594426901953848","status":"movable","needs":["night"]}]}"#).unwrap();
        let p: Paths = find(&[d.join("nothing"), d.clone()]).unwrap();
        assert_eq!(p.positions, d.join(POSITIONS));
        let first: Loaded = load(&p).unwrap();
        assert_eq!(first.version, "");
        assert_eq!(first.doc.get("format").and_then(Json::as_i64), Some(1));
        let src: Json = js::parse(&format!(r#"{{"format":1,"note":"my note","entries":[{{{KF},"spots":[{{"to":[1.23456,2,3],"surface":"wall","facing":90}}]}}],"skipped":[{{"name":"KF GS Bean Patch","hash":"9623998892552467148"}}]}}"#)).unwrap();
        let c: Json = clean(&src);
        let v: String = write(&p.positions, &c).unwrap();
        let back: Loaded = load(&p).unwrap();
        assert_eq!(back.version, v);
        assert_eq!(back.doc, c);
        assert_eq!(back.doc.get("note").and_then(Json::as_str), Some("my note"));
        assert_eq!(back.doc.get("skipped").and_then(Json::as_arr).map(<[Json]>::len), Some(1));
        let to: &Json = back.doc.get("entries").and_then(Json::as_arr).unwrap()[0].get("spots").and_then(Json::as_arr).unwrap()[0].get("to").unwrap();
        assert_eq!(to.as_arr().and_then(|t| t[0].as_f64()), Some(1.235));
        let raw: String = fs::read_to_string(&p.positions).unwrap();
        assert!(raw.starts_with("{\n  \"format\": 1,") && raw.ends_with("}\n"), "{raw}");
        assert!(fresh(&back, &Json::obj().with("version", "0".into())).is_err());
        assert!(fresh(&back, &Json::obj().with("version", v.as_str().into())).is_ok());
        assert!(fs::read_dir(&d).unwrap().all(|f| !f.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
        let gone: Json = remove(&back.doc, "17067594426901953848").unwrap();
        assert_eq!(gone.get("entries").and_then(Json::as_arr).map(<[Json]>::len), Some(0));
        assert!(remove(&gone, "17067594426901953848").is_none());
        let again: Json = upsert(&gone, &back.doc.get("entries").and_then(Json::as_arr).unwrap()[0]);
        assert_eq!(again, back.doc);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_spot_rules_match_the_build() {
        let none: Vec<String> = vec!["none".to_string()];
        let bomb: Vec<String> = vec!["bombable".to_string()];
        let spot = |obs: Vec<(String, [f64; 3])>| Spot { to: [0.0, 0.0, 0.0], container: None, attach: None, surface: None, obstacles: obs };
        let run = |n: &[String], v: Option<[f64; 3]>, s: &Spot| {
            let mut o: Said = Said::default();
            rules(n, v, s, &mut o);
            o
        };
        assert!(run(&none, None, &spot(Vec::new())).errors.is_empty());
        assert!(run(&bomb, None, &spot(Vec::new())).errors[0].contains("has none"));
        assert!(run(&bomb, None, &spot(vec![("boulder".to_string(), [0.5, 0.0, 0.0])])).errors.is_empty());
        assert!(run(&bomb, None, &spot(vec![("boulder".to_string(), [3.0, 0.0, 0.0])])).errors[0].contains("within 1.4"));
        assert!(run(&none, None, &spot(vec![("boulder".to_string(), [0.5, 0.0, 0.0])])).errors[0].contains("do not list bombable"));
        assert!(run(&none, None, &spot(vec![("rock".to_string(), [1.0, 0.0, 0.0])])).errors[0].contains("within 3"));
        let stay: Vec<String> = vec!["soil-and-bugs".to_string()];
        assert!(run(&stay, Some([4.0, 0.0, 0.0]), &spot(Vec::new())).errors.is_empty());
        assert!(run(&stay, Some([6.0, 0.0, 0.0]), &spot(Vec::new())).errors[0].contains("must stay within 5"));
        assert!(run(&none, Some([0.1, 0.0, 0.0]), &spot(Vec::new())).warnings[0].contains("vanilla spot"));
        let s: Said = doc_warnings(&clean(&js::parse(LEGACY).unwrap()), &cls(), &|_| None);
        assert_eq!(s.errors, Vec::<String>::new());
        assert_eq!(s.warnings, Vec::<String>::new());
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
    fn the_state_and_save_routes_read_check_and_write_the_positions_file() {
        let d: PB = tmp("http");
        let t: String = format!(r#"{{"format":1,"entries":[{{"name":"KF GS Know It All House","hash":"17067594426901953848","status":"movable","needs":["night"]}},{{"name":"Dodongos Cavern GS Back Room","hash":"13690401647626643497","status":"movable","needs":["bombable"]}},{{"name":"Colossus GS Hill","hash":"11160993739666517210","status":"trick","needs":null}}]}}"#);
        fs::write(d.join(CLASSES), t).unwrap();
        fs::write(d.join(POSITIONS), LEGACY).unwrap();
        let a: crate::api::Api = crate::api::Api::new(false, false).with_data_dir(Some(d.clone()));
        let (st, j): (u16, Json) = ask(&a, rq("GET", "/api/gs/state", &[], false, ""));
        assert_eq!(st, 200, "{j}");
        assert_eq!(j.get("classes").and_then(Json::as_arr).map(<[Json]>::len), Some(3));
        assert_eq!(j.get("game").and_then(Json::as_bool), Some(false));
        assert_eq!(j.get("counts").and_then(|c| c.get("placed")).and_then(Json::as_i64), Some(2));
        assert_eq!(j.get("counts").and_then(|c| c.get("total")).and_then(Json::as_i64), Some(2));
        let pp: &str = j.get("paths").and_then(|p| p.get("positions_path")).and_then(Json::as_str).unwrap();
        assert_eq!(PB::from(pp), d.join(POSITIONS));
        let first: &Json = &j.get("positions").and_then(|p| p.get("entries")).and_then(Json::as_arr).unwrap()[0];
        assert_eq!(first.get("spots").and_then(Json::as_arr).map(<[Json]>::len), Some(1));
        let ver: String = j.get("version").and_then(Json::as_str).unwrap().to_string();
        let body: String = format!(r#"{{"version":"{ver}","entries":[{{{KF},"spots":[{{"to":[1,2,3],"surface":"wall","facing":90}},{{"to":[4,5,6],"container":"crate"}}]}}],"skipped":[{{"name":"KF GS Bean Patch"}}]}}"#);
        assert_eq!(ask(&a, rq("POST", "/api/gs/save", &[], false, &body)).0, 403);
        let no_ver: String = format!(r#"{{"entries":[{{{KF},"spots":[{{"to":[1,2,3]}}]}}]}}"#);
        assert_eq!(ask(&a, rq("POST", "/api/gs/save", &[], true, &no_ver)).0, 409);
        let bad: String = format!(r#"{{"version":"{ver}","entries":[{{{KF},"spots":[{{"to":[1,2,3],"oops":1}}]}}]}}"#);
        let (st, j): (u16, Json) = ask(&a, rq("POST", "/api/gs/save", &[], true, &bad));
        assert!(st == 422 && j.get("error").and_then(Json::as_str).is_some_and(|e| e.contains("unknown field oops")), "{st} {j}");
        assert_eq!(fs::read_to_string(d.join(POSITIONS)).unwrap(), LEGACY);
        let blocked: String = format!(r#"{{"version":"{ver}","entries":[{{"hash":"11160993739666517210","name":"Colossus GS Hill","file":"Banc/A/A_Static.bcett.byml.zs","needs":["night"],"spots":[{{"to":[1,2,3]}}]}}]}}"#);
        assert_eq!(ask(&a, rq("POST", "/api/gs/save", &[], true, &blocked)).0, 422);
        let (st, j): (u16, Json) = ask(&a, rq("POST", "/api/gs/save", &[], true, &body));
        assert_eq!(st, 200, "{j}");
        let v2: String = j.get("version").and_then(Json::as_str).unwrap().to_string();
        assert_eq!(j.get("saved_path").and_then(Json::as_str).map(PB::from), Some(d.join(POSITIONS)));
        let saved: Json = js::parse(&fs::read_to_string(d.join(POSITIONS)).unwrap()).unwrap();
        assert_eq!(saved.get("note").and_then(Json::as_str), Some(NOTE));
        assert_eq!(saved.get("entries").and_then(Json::as_arr).map(<[Json]>::len), Some(1));
        assert_eq!(saved.get("skipped").and_then(Json::as_arr).map(<[Json]>::len), Some(1));
        assert_eq!(ask(&a, rq("POST", "/api/gs/save", &[], true, &body)).0, 409);
        let bad_boulder: String = format!(r#"{{"version":"{v2}","entry":{{"hash":"13690401647626643497","name":"Dodongos Cavern GS Back Room","file":"Banc/DodongoCavern/DodongoCavern_Static.bcett.byml.zs","needs":["bombable"],"spots":[{{"to":[0,0,0],"obstacles":[{{"kind":"boulder","at":[5,0,0]}}]}}]}}}}"#);
        let (st_err, j_err): (u16, Json) = ask(&a, rq("POST", "/api/gs/entry", &[], true, &bad_boulder));
        assert!(st_err == 422 && j_err.get("error").and_then(Json::as_str).is_some_and(|s| s.contains("within 1.4")), "{st_err} {j_err}");
        let entry: String = format!(r#"{{"version":"{v2}","entry":{{"hash":"13690401647626643497","name":"Dodongos Cavern GS Back Room","file":"Banc/DodongoCavern/DodongoCavern_Static.bcett.byml.zs","needs":["bombable"],"spots":[{{"to":[0,0,0],"obstacles":[{{"kind":"boulder","at":[0.5,0,0]}}]}}]}}}}"#);
        let (st, j): (u16, Json) = ask(&a, rq("POST", "/api/gs/entry", &[], true, &entry));
        assert_eq!(st, 200, "{j}");
        let v3: String = j.get("version").and_then(Json::as_str).unwrap().to_string();
        assert_eq!(ask(&a, rq("DELETE", "/api/gs/entry", &[("hash", "13690401647626643497")], false, "")).0, 403);
        assert_eq!(ask(&a, rq("DELETE", "/api/gs/entry", &[("hash", "13690401647626643497")], true, "")).0, 409);
        assert_eq!(ask(&a, rq("DELETE", "/api/gs/entry", &[("hash", "13690401647626643497"), ("version", &v2)], true, "")).0, 409);
        assert_eq!(ask(&a, rq("DELETE", "/api/gs/entry", &[("hash", "13690401647626643497"), ("version", &v3)], true, "")).0, 200);
        let v4: String = ask(&a, rq("GET", "/api/gs/state", &[], false, "")).1.get("version").and_then(Json::as_str).unwrap().to_string();
        assert_eq!(ask(&a, rq("DELETE", "/api/gs/entry", &[("hash", "13690401647626643497"), ("version", &v4)], true, "")).0, 404);
        assert_eq!(ask(&a, rq("GET", "/api/gs/map", &[("name", "KokiriForest_Child")], false, "")).0, 409);
        assert_eq!(ask(&a, rq("POST", "/api/gs/check-spot", &[], false, r#"{"map":"KokiriForest_Child","hash":"17067594426901953848","spot":{"to":[1,2,3]}}"#)).0, 409);
        assert_eq!(ask(&a, rq("DELETE", "/api/info", &[], true, "")).0, 405);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_search_order_prefers_gs_data_then_data_dir_then_modkit_data() {
        let d: PB = tmp("dirs");
        let all: Vec<PB> = dirs(Some(&d.join("gs")), Some(&d.join("data")), Some(&d.join("modkit")));
        assert_eq!(all[0], d.join("gs"));
        assert!(all.contains(&d.join("data")));
        assert_eq!(all.last(), Some(&d.join("modkit").join("data")));
        assert!(find(&[d.join("a"), d.join("b")]).unwrap_err().msg.contains("no gs_classes.json"));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn shown_paths_collapse_dots_and_use_forward_slashes() {
        let raw: PB = PB::from("/r/modkit").join("..").join("gs").join(".").join("data").join(POSITIONS);
        let s: String = shown(&raw);
        assert_eq!(s, "/r/gs/data/gs_positions.json");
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
}
