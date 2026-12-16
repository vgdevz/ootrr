use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::{Path as P, PathBuf as PB};
use std::sync::{Mutex, OnceLock};

use ootrr_core::json::{self, Json};
use ootrr_web::body;
use ootrr_web::error::{Fail, Hr};

use crate::gates;
use crate::records::{self as rs, Kind};

pub const FILE: &str = "data/silver_rupee_rooms.json";
const KIND: Kind = Kind { noun: "silver room", plural: "silver rooms", keyed: true, custom: "", fresh: "" };
const SPOTS_COUNT: usize = 5;
const MIN_SECONDS: f64 = 10.0;
const MAX_SECONDS: f64 = 300.0;
const LOCKS: [&str; 2] = ["LockMinusZ", "LockPlusZ"];
const TOP_KEYS: [&str; 14] = [
    "id",
    "map",
    "room",
    "label",
    "target",
    "spots",
    "timed",
    "seconds",
    "switch",
    "counter",
    "needs_unshuffled_entrances",
    "shuffle",
    "enabled",
    "notes",
];
const GATE_TARGET_KEYS: [&str; 4] = ["kind", "gate_id", "shutter_hash", "lock"];
const CHEST_TARGET_KEYS: [&str; 2] = ["kind", "chest_hash"];
const SWITCH_KEYS: [&str; 2] = ["pos", "yaw"];
const COUNTER_KEYS: [&str; 2] = ["pos", "scale"];

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Gate {
        gate_id: String,
        shutter_hash: Option<u64>,
        lock: Option<String>,
    },
    Chest {
        chest_hash: u64,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Switch {
    pub pos: [f64; 3],
    pub yaw: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Counter {
    pub pos: [f64; 3],
    pub scale: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Room {
    pub id: i64,
    pub map: String,
    pub room: Option<i64>,
    pub label: String,
    pub target: Target,
    pub spots: Vec<[f64; 3]>,
    pub timed: bool,
    pub seconds: f64,
    pub switch: Option<Switch>,
    pub counter: Option<Counter>,
    pub counter_null: bool,
    pub needs_unshuffled_entrances: Option<bool>,
    pub shuffle: bool,
    pub enabled: bool,
    pub notes: Vec<(String, String)>,
}

pub struct Entry {
    pub key: String,
    pub room: Room,
    pub wire: Json,
    pub at: usize,
    pub end: usize,
}

pub struct Doc {
    pub text: String,
    pub nl: &'static str,
    pub open: usize,
    pub close: usize,
    pub exists: bool,
    pub items: Vec<Entry>,
}

pub fn path(modkit: &P) -> PB {
    modkit.join(FILE)
}

fn bad_file(m: &str) -> Fail {
    Fail::new(422, &format!("{} file is invalid: {m}", KIND.plural))
}

#[derive(Default)]
struct IdWater {
    max_id: i64,
    retired: BS<i64>,
}

static ID_WATER: OnceLock<Mutex<BM<PB, IdWater>>> = OnceLock::new();

fn water_map() -> &'static Mutex<BM<PB, IdWater>> {
    ID_WATER.get_or_init(|| Mutex::new(BM::new()))
}

fn water_key(p: &P) -> PB {
    match (p.parent(), p.file_name()) {
        (Some(dir), Some(name)) => fs::canonicalize(dir).map(|d| d.join(name)).unwrap_or_else(|_| p.to_path_buf()),
        _ => fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()),
    }
}

fn doc_max_id(d: &Doc) -> i64 {
    d.items.iter().map(|x| x.room.id).max().unwrap_or(0)
}

fn note_doc(p: &P, d: &Doc) {
    let key: PB = water_key(p);
    let mut map: std::sync::MutexGuard<'_, BM<PB, IdWater>> = water_map().lock().unwrap_or_else(|e| e.into_inner());
    let entry: &mut IdWater = map.entry(key).or_default();
    let cur_max: i64 = doc_max_id(d);
    if cur_max > entry.max_id {
        entry.max_id = cur_max;
    }
    for x in &d.items {
        entry.retired.remove(&x.room.id);
    }
}

fn retire_id(p: &P, id: i64) {
    let key: PB = water_key(p);
    let mut map: std::sync::MutexGuard<'_, BM<PB, IdWater>> = water_map().lock().unwrap_or_else(|e| e.into_inner());
    let entry: &mut IdWater = map.entry(key).or_default();
    if id > entry.max_id {
        entry.max_id = id;
    }
    entry.retired.insert(id);
}

fn is_retired(p: &P, id: i64) -> bool {
    let key: PB = water_key(p);
    let map: std::sync::MutexGuard<'_, BM<PB, IdWater>> = water_map().lock().unwrap_or_else(|e| e.into_inner());
    map.get(&key).is_some_and(|w| w.retired.contains(&id))
}

fn next_id_at(p: &P, d: &Doc) -> i64 {
    let key: PB = water_key(p);
    let doc_max: i64 = doc_max_id(d);
    let map: std::sync::MutexGuard<'_, BM<PB, IdWater>> = water_map().lock().unwrap_or_else(|e| e.into_inner());
    let seen_max: i64 = map.get(&key).map_or(0, |w| w.max_id);
    doc_max.max(seen_max) + 1
}

fn check_cross(key: &str, r: &Room, d: &Doc, gates_path: &P) -> Hr<Vec<String>> {
    let mut errs: Vec<String> = Vec::new();
    for other in d.items.iter().filter(|x| x.key != key) {
        if other.room.id == r.id {
            errs.push(format!("id {} is already used by '{}'", r.id, other.key));
        }
        if other.room.label.trim() == r.label.trim() {
            errs.push(format!("label '{}' is already used by '{}'", r.label, other.key));
        }
    }
    if let Target::Gate { gate_id, shutter_hash, .. } = &r.target
        && let Some(gate_maps) = load_gate_maps(gates_path)?
    {
        match gate_maps.get(gate_id) {
            None => {
                if shutter_hash.is_none() {
                    errs.push(format!("gate_id '{gate_id}' is not in {} and no shutter_hash is set", gates::FILE));
                }
            }
            Some(rec) if !gates::matches_map(gate_id, rec, &r.map) => {
                let owner: String = gates::map_mismatch_owner(gate_id, rec, &r.map);
                errs.push(format!("gate_id '{gate_id}' belongs to map '{owner}', not '{}'", r.map));
            }
            _ => {}
        }
    }
    Ok(errs)
}

fn is_ident_seg(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub fn valid_key(k: &str) -> bool {
    match k.split_once('/') {
        Some((m, slug)) => !slug.contains('/') && is_ident_seg(m) && is_ident_seg(slug),
        None => false,
    }
}

fn scan_string_end(b: &[u8], at: usize) -> Option<usize> {
    rs::string_end(b, at)
}

fn quote_hash_ints(raw: &str) -> Result<String, String> {
    let b: &[u8] = raw.as_bytes();
    let mut out: String = String::with_capacity(raw.len() + 16);
    let mut stack: Vec<bool> = Vec::new();
    let mut pending_target: bool = false;
    let mut i: usize = 0;
    while i < b.len() {
        if b[i] == b'"' {
            let end: usize = scan_string_end(b, i).ok_or_else(|| "unclosed string".to_string())?;
            let tok: &str = &raw[i..end];
            out.push_str(tok);
            i = end;
            let in_target: bool = stack.len() == 2 && stack.last().copied() == Some(true);
            let ws1: usize = rs::skip(b, i);
            if ws1 < b.len() && b[ws1] == b':' {
                out.push_str(&raw[i..ws1 + 1]);
                i = ws1 + 1;
                pending_target = stack.len() == 1 && tok == "\"target\"";
                if in_target && (tok == "\"chest_hash\"" || tok == "\"shutter_hash\"") {
                    let ws2: usize = rs::skip(b, i);
                    out.push_str(&raw[i..ws2]);
                    i = ws2;
                    if i < b.len() && b[i] == b'"' {
                        return Err(format!("{} on disk must be an integer, not a string", &tok[1..tok.len() - 1]));
                    }
                    if i < b.len() && b[i].is_ascii_digit() {
                        let mut d_end: usize = i;
                        while d_end < b.len() && b[d_end].is_ascii_digit() {
                            d_end += 1;
                        }
                        let is_int_lit: bool = (d_end - i == 1 || b[i] != b'0')
                            && !matches!(b.get(d_end), Some(b'.' | b'e' | b'E'));
                        if is_int_lit {
                            out.push('"');
                            out.push_str(&raw[i..d_end]);
                            out.push('"');
                            i = d_end;
                            continue;
                        }
                    }
                }
            } else {
                pending_target = false;
            }
            continue;
        }
        match b[i] {
            b' ' | b'\t' | b'\r' | b'\n' => {}
            b'{' => {
                let is_tgt: bool = pending_target && stack.len() == 1;
                pending_target = false;
                stack.push(is_tgt);
            }
            b'[' => {
                pending_target = false;
                stack.push(false);
            }
            b'}' | b']' => {
                pending_target = false;
                let _ = stack.pop();
            }
            _ => {
                pending_target = false;
            }
        }
        let ch_len: usize = raw[i..].chars().next().map(char::len_utf8).unwrap_or(1);
        out.push_str(&raw[i..i + ch_len]);
        i += ch_len;
    }
    Ok(out)
}

fn vec3_from(v: Option<&Json>, label: &str, errs: &mut Vec<String>) -> Option<[f64; 3]> {
    let Some(val) = v else {
        errs.push(format!("{label} is missing"));
        return None;
    };
    let Some(arr) = val.as_arr() else {
        errs.push(format!("{label} must be a list of 3 numbers"));
        return None;
    };
    if arr.len() != 3 {
        errs.push(format!("{label} must have 3 numbers"));
        return None;
    }
    let mut out: [f64; 3] = [0.0; 3];
    for (idx, item) in arr.iter().enumerate() {
        match item.as_f64() {
            Some(n) if n.is_finite() => out[idx] = if n == 0.0 { 0.0 } else { n },
            _ => {
                errs.push(format!("{label}[{idx}] must be a finite number"));
                return None;
            }
        }
    }
    Some(out)
}

fn check_allowed(m: &[(String, Json)], allowed: &[&str], at: &str, errs: &mut Vec<String>) {
    for (k, _) in m {
        if !allowed.contains(&k.as_str()) {
            errs.push(format!("{at}: unknown field '{k}'"));
        }
    }
}

fn parse_u64_str(v: Option<&Json>, at: &str, errs: &mut Vec<String>) -> Option<u64> {
    let Some(val) = v else {
        errs.push(format!("{at} is missing"));
        return None;
    };
    let Some(s) = val.as_str() else {
        errs.push(format!("{at} must be a decimal integer string"));
        return None;
    };
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        errs.push(format!("{at} must contain digits only"));
        return None;
    }
    match s.parse::<u64>() {
        Ok(n) => Some(n),
        Err(_) => {
            errs.push(format!("{at} overflows u64"));
            None
        }
    }
}

fn room_from_json(key: &str, j: &Json) -> Result<Room, Vec<String>> {
    let mut errs: Vec<String> = Vec::new();
    if !valid_key(key) {
        errs.push(format!("key '{key}' must match <map>/<name>"));
    }
    let Some(obj) = j.as_obj() else {
        errs.push(format!("{key}: room must be a JSON object"));
        return Err(errs);
    };
    check_allowed(obj, &TOP_KEYS, key, &mut errs);

    let id: i64 = match j.get("id") {
        Some(Json::Int(n)) if *n >= 1 => *n,
        Some(_) => {
            errs.push(format!("{key}: id must be an integer >= 1"));
            0
        }
        None => {
            errs.push(format!("{key}: id is missing"));
            0
        }
    };

    let map: String = match j.get("map").and_then(Json::as_str) {
        Some(s) if !s.is_empty() => s.to_string(),
        Some(_) => {
            errs.push(format!("{key}: map must not be empty"));
            String::new()
        }
        None => {
            errs.push(format!("{key}: map must be a non-empty string"));
            String::new()
        }
    };
    if !map.is_empty() && valid_key(key) && key.split_once('/').map(|(m, _)| m) != Some(map.as_str()) {
        errs.push(format!("{key}: key map prefix does not match map '{map}'"));
    }

    let room: Option<i64> = match j.get("room") {
        Some(Json::Null) => None,
        Some(Json::Int(n)) if *n >= 0 => Some(*n),
        Some(_) => {
            errs.push(format!("{key}: room must be null or a non-negative integer"));
            None
        }
        None => {
            errs.push(format!("{key}: room is missing"));
            None
        }
    };

    let label: String = match j.get("label").and_then(Json::as_str) {
        Some(s) if !s.trim().is_empty() => s.to_string(),
        _ => {
            errs.push(format!("{key}: label must be a non-empty string"));
            String::new()
        }
    };

    let target: Target = match j.get("target") {
        Some(t) => match t.as_obj() {
            Some(tm) => match t.get("kind").and_then(Json::as_str) {
                Some("gate") => {
                    check_allowed(tm, &GATE_TARGET_KEYS, &format!("{key}.target"), &mut errs);
                    let gate_id: String = match t.get("gate_id").and_then(Json::as_str) {
                        Some(s) if !s.is_empty() => s.to_string(),
                        _ => {
                            errs.push(format!("{key}.target.gate_id must be a non-empty string"));
                            String::new()
                        }
                    };
                    let shutter_hash: Option<u64> = match t.get("shutter_hash") {
                        None => None,
                        Some(v) => parse_u64_str(Some(v), &format!("{key}.target.shutter_hash"), &mut errs),
                    };
                    let lock: Option<String> = match t.get("lock") {
                        None => None,
                        Some(v) => match v.as_str() {
                            Some(s) if LOCKS.contains(&s) => Some(s.to_string()),
                            _ => {
                                errs.push(format!("{key}.target.lock must be LockMinusZ or LockPlusZ"));
                                None
                            }
                        },
                    };
                    if t.get("shutter_hash").is_some() != t.get("lock").is_some() {
                        errs.push(format!("{key}.target: shutter_hash and lock must both be set or both be omitted"));
                    }
                    Target::Gate { gate_id, shutter_hash, lock }
                }
                Some("chest") => {
                    check_allowed(tm, &CHEST_TARGET_KEYS, &format!("{key}.target"), &mut errs);
                    let chest_hash: u64 = parse_u64_str(t.get("chest_hash"), &format!("{key}.target.chest_hash"), &mut errs).unwrap_or(0);
                    Target::Chest { chest_hash }
                }
                _ => {
                    errs.push(format!("{key}.target.kind must be 'gate' or 'chest'"));
                    Target::Chest { chest_hash: 0 }
                }
            },
            None => {
                errs.push(format!("{key}.target must be an object"));
                Target::Chest { chest_hash: 0 }
            }
        },
        None => {
            errs.push(format!("{key}: target is missing"));
            Target::Chest { chest_hash: 0 }
        }
    };

    let mut spots: Vec<[f64; 3]> = Vec::new();
    match j.get("spots").and_then(Json::as_arr) {
        Some(list) => {
            if list.len() != SPOTS_COUNT {
                errs.push(format!("{key}: spots must have exactly {SPOTS_COUNT} entries (got {})", list.len()));
            }
            for (i, item) in list.iter().enumerate() {
                if let Some(p) = vec3_from(Some(item), &format!("{key}.spots[{i}]"), &mut errs) {
                    spots.push(p);
                }
            }
        }
        None => errs.push(format!("{key}: spots must be a list")),
    }

    let timed: bool = match j.get("timed") {
        Some(Json::Bool(b)) => *b,
        _ => {
            errs.push(format!("{key}: timed must be a boolean"));
            false
        }
    };

    let seconds: f64 = match j.get("seconds").and_then(Json::as_f64) {
        Some(n) if n.is_finite() && (MIN_SECONDS..=MAX_SECONDS).contains(&n) => n,
        Some(n) if n.is_finite() => {
            errs.push(format!("{key}: seconds must be in {MIN_SECONDS}..={MAX_SECONDS}"));
            n
        }
        _ => {
            errs.push(format!("{key}: seconds must be a finite number"));
            0.0
        }
    };

    let switch: Option<Switch> = match j.get("switch") {
        Some(Json::Null) => None,
        Some(sw) => match sw.as_obj() {
            Some(sm) => {
                check_allowed(sm, &SWITCH_KEYS, &format!("{key}.switch"), &mut errs);
                let pos: [f64; 3] = vec3_from(sw.get("pos"), &format!("{key}.switch.pos"), &mut errs).unwrap_or([0.0; 3]);
                let yaw: f64 = match sw.get("yaw").and_then(Json::as_f64) {
                    Some(n) if n.is_finite() => if n == 0.0 { 0.0 } else { n },
                    _ => {
                        errs.push(format!("{key}.switch.yaw must be a finite number"));
                        0.0
                    }
                };
                Some(Switch { pos, yaw })
            }
            None => {
                errs.push(format!("{key}.switch must be null or an object"));
                None
            }
        },
        None => {
            errs.push(format!("{key}: switch is missing"));
            None
        }
    };

    let (counter, counter_null): (Option<Counter>, bool) = match j.get("counter") {
        None => (None, false),
        Some(Json::Null) => (None, true),
        Some(ct) => match ct.as_obj() {
            Some(cm) => {
                check_allowed(cm, &COUNTER_KEYS, &format!("{key}.counter"), &mut errs);
                let pos: [f64; 3] = vec3_from(ct.get("pos"), &format!("{key}.counter.pos"), &mut errs).unwrap_or([0.0; 3]);
                let scale: f64 = match ct.get("scale").and_then(Json::as_f64) {
                    Some(n) if n.is_finite() && n > 0.0 => n,
                    _ => {
                        errs.push(format!("{key}.counter.scale must be > 0"));
                        1.0
                    }
                };
                (Some(Counter { pos, scale }), false)
            }
            None => {
                errs.push(format!("{key}.counter must be null or an object"));
                (None, false)
            }
        },
    };

    let needs_unshuffled_entrances: Option<bool> = match j.get("needs_unshuffled_entrances") {
        None => None,
        Some(Json::Bool(b)) => Some(*b),
        Some(_) => {
            errs.push(format!("{key}: needs_unshuffled_entrances must be a boolean"));
            None
        }
    };

    let shuffle: bool = match j.get("shuffle") {
        Some(Json::Bool(b)) => *b,
        _ => {
            errs.push(format!("{key}: shuffle must be a boolean"));
            false
        }
    };

    let enabled: bool = match j.get("enabled") {
        Some(Json::Bool(b)) => *b,
        _ => {
            errs.push(format!("{key}: enabled must be a boolean"));
            false
        }
    };

    let mut notes: Vec<(String, String)> = Vec::new();
    match j.get("notes").and_then(Json::as_obj) {
        Some(nm) => {
            for (nk, nv) in nm {
                match nv.as_str() {
                    Some(s) => notes.push((nk.clone(), s.to_string())),
                    None => errs.push(format!("{key}.notes.{nk} must be a string")),
                }
            }
        }
        None => errs.push(format!("{key}: notes must be an object")),
    }

    if !errs.is_empty() {
        return Err(errs);
    }

    Ok(Room {
        id,
        map,
        room,
        label,
        target,
        spots,
        timed,
        seconds,
        switch,
        counter,
        counter_null,
        needs_unshuffled_entrances,
        shuffle,
        enabled,
        notes,
    })
}

fn vec3_json(v: [f64; 3]) -> Json {
    Json::Arr(v.iter().map(|n| Json::Num(if *n == 0.0 { 0.0 } else { *n })).collect())
}

pub fn to_wire(r: &Room) -> Json {
    let target: Json = match &r.target {
        Target::Gate { gate_id, shutter_hash, lock } => {
            let mut o: Json = Json::obj().with("kind", "gate".into()).with("gate_id", gate_id.as_str().into());
            if let Some(h) = shutter_hash {
                o.put("shutter_hash", h.to_string().as_str().into());
            }
            if let Some(l) = lock {
                o.put("lock", l.as_str().into());
            }
            o
        }
        Target::Chest { chest_hash } => Json::obj()
            .with("kind", "chest".into())
            .with("chest_hash", chest_hash.to_string().as_str().into()),
    };
    let switch_j: Json = match &r.switch {
        Some(s) => Json::obj().with("pos", vec3_json(s.pos)).with("yaw", Json::Num(s.yaw)),
        None => Json::Null,
    };
    let mut out: Json = Json::obj()
        .with("id", Json::Int(r.id))
        .with("map", r.map.as_str().into())
        .with("room", r.room.map_or(Json::Null, Json::Int))
        .with("label", r.label.as_str().into())
        .with("target", target)
        .with("spots", Json::Arr(r.spots.iter().map(|s| vec3_json(*s)).collect()))
        .with("timed", r.timed.into())
        .with("seconds", Json::Num(r.seconds))
        .with("switch", switch_j);
    if let Some(ct) = &r.counter {
        out.put("counter", Json::obj().with("pos", vec3_json(ct.pos)).with("scale", Json::Num(ct.scale)));
    } else if r.counter_null {
        out.put("counter", Json::Null);
    }
    if let Some(nu) = r.needs_unshuffled_entrances {
        out.put("needs_unshuffled_entrances", nu.into());
    }
    out.put("shuffle", r.shuffle.into());
    out.put("enabled", r.enabled.into());
    let notes: Json = Json::Obj(r.notes.iter().map(|(k, v)| (k.clone(), v.as_str().into())).collect());
    out.put("notes", notes);
    out
}

fn push_json_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn push_vec3(v: [f64; 3], out: &mut String) {
    out.push('[');
    for (i, n) in v.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&rs::num(if *n == 0.0 { 0.0 } else { *n }));
    }
    out.push(']');
}

fn push_nl_indent(out: &mut String, nl: &str, spaces: usize) {
    out.push_str(nl);
    for _ in 0..spaces {
        out.push(' ');
    }
}

pub fn format_entry(key: &str, r: &Room, nl: &str) -> String {
    let mut out: String = String::new();
    out.push_str("  ");
    push_json_str(key, &mut out);
    out.push_str(": {");

    let mut fields: Vec<String> = Vec::new();

    let mut push_field = |k: &str, val: String| {
        let mut s: String = String::from("    ");
        push_json_str(k, &mut s);
        s.push_str(": ");
        s.push_str(&val);
        fields.push(s);
    };

    push_field("id", r.id.to_string());

    let mut map_s: String = String::new();
    push_json_str(&r.map, &mut map_s);
    push_field("map", map_s);

    push_field("room", r.room.map_or_else(|| "null".to_string(), |v| v.to_string()));

    let mut lbl_s: String = String::new();
    push_json_str(&r.label, &mut lbl_s);
    push_field("label", lbl_s);

    let mut t_out: String = String::from("{");
    match &r.target {
        Target::Gate { gate_id, shutter_hash, lock } => {
            push_nl_indent(&mut t_out, nl, 6);
            t_out.push_str("\"kind\": \"gate\"");
            t_out.push(',');
            push_nl_indent(&mut t_out, nl, 6);
            t_out.push_str("\"gate_id\": ");
            push_json_str(gate_id, &mut t_out);
            if let Some(h) = shutter_hash {
                t_out.push(',');
                push_nl_indent(&mut t_out, nl, 6);
                t_out.push_str("\"shutter_hash\": ");
                t_out.push_str(&h.to_string());
            }
            if let Some(l) = lock {
                t_out.push(',');
                push_nl_indent(&mut t_out, nl, 6);
                t_out.push_str("\"lock\": ");
                push_json_str(l, &mut t_out);
            }
        }
        Target::Chest { chest_hash } => {
            push_nl_indent(&mut t_out, nl, 6);
            t_out.push_str("\"kind\": \"chest\"");
            t_out.push(',');
            push_nl_indent(&mut t_out, nl, 6);
            t_out.push_str("\"chest_hash\": ");
            t_out.push_str(&chest_hash.to_string());
        }
    }
    push_nl_indent(&mut t_out, nl, 4);
    t_out.push('}');
    push_field("target", t_out);

    let mut sp_out: String = String::from("[");
    for (i, spot) in r.spots.iter().enumerate() {
        if i > 0 {
            sp_out.push(',');
        }
        push_nl_indent(&mut sp_out, nl, 6);
        push_vec3(*spot, &mut sp_out);
    }
    push_nl_indent(&mut sp_out, nl, 4);
    sp_out.push(']');
    push_field("spots", sp_out);

    push_field("timed", if r.timed { "true" } else { "false" }.to_string());
    push_field("seconds", rs::num(r.seconds));

    let sw_s: String = match &r.switch {
        None => "null".to_string(),
        Some(sw) => {
            let mut s: String = String::from("{");
            push_nl_indent(&mut s, nl, 6);
            s.push_str("\"pos\": ");
            push_vec3(sw.pos, &mut s);
            s.push(',');
            push_nl_indent(&mut s, nl, 6);
            s.push_str("\"yaw\": ");
            s.push_str(&rs::num(sw.yaw));
            push_nl_indent(&mut s, nl, 4);
            s.push('}');
            s
        }
    };
    push_field("switch", sw_s);

    if let Some(ct) = &r.counter {
        let mut s: String = String::from("{");
        push_nl_indent(&mut s, nl, 6);
        s.push_str("\"pos\": ");
        push_vec3(ct.pos, &mut s);
        s.push(',');
        push_nl_indent(&mut s, nl, 6);
        s.push_str("\"scale\": ");
        s.push_str(&rs::num(ct.scale));
        push_nl_indent(&mut s, nl, 4);
        s.push('}');
        push_field("counter", s);
    } else if r.counter_null {
        push_field("counter", "null".to_string());
    }

    if let Some(nu) = r.needs_unshuffled_entrances {
        push_field("needs_unshuffled_entrances", if nu { "true" } else { "false" }.to_string());
    }

    push_field("shuffle", if r.shuffle { "true" } else { "false" }.to_string());
    push_field("enabled", if r.enabled { "true" } else { "false" }.to_string());

    let notes_s: String = if r.notes.is_empty() {
        "{}".to_string()
    } else {
        let mut s: String = String::from("{");
        for (i, (nk, nv)) in r.notes.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            push_nl_indent(&mut s, nl, 6);
            push_json_str(nk, &mut s);
            s.push_str(": ");
            push_json_str(nv, &mut s);
        }
        push_nl_indent(&mut s, nl, 4);
        s.push('}');
        s
    };
    push_field("notes", notes_s);

    out.push_str(nl);
    out.push_str(&fields.join(&format!(",{nl}")));
    push_nl_indent(&mut out, nl, 2);
    out.push('}');
    out
}

pub fn load(text: String, exists: bool) -> Hr<Doc> {
    let b: &[u8] = text.as_bytes();
    let nl: &'static str = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let open: usize = rs::skip(b, 0);
    if b.get(open) != Some(&b'{') {
        return Err(bad_file("top level is not a JSON object"));
    }
    let close_end: usize = rs::close_of(b, open).ok_or_else(|| bad_file("unclosed top-level object"))?;
    let close: usize = close_end - 1;
    if rs::skip(b, close_end) != b.len() {
        return Err(bad_file("trailing data after top-level object"));
    }

    let mut items: Vec<Entry> = Vec::new();
    let mut keys: BS<String> = BS::new();
    let mut i: usize = rs::skip(b, open + 1);
    while i < close {
        if b[i] != b'"' {
            return Err(bad_file("expected object key"));
        }
        let ke: usize = rs::string_end(b, i).ok_or_else(|| bad_file("unclosed key"))?;
        let key: String = json::parse(&text[i..ke])
            .map_err(|e| bad_file(&e.to_string()))?
            .as_str()
            .ok_or_else(|| bad_file("key must be a string"))?
            .to_string();
        if !keys.insert(key.clone()) {
            return Err(bad_file(&format!("duplicate key {key}")));
        }
        let col: usize = rs::skip(b, ke);
        if b.get(col) != Some(&b':') {
            return Err(bad_file("missing colon after key"));
        }
        let vs: usize = rs::skip(b, col + 1);
        if b.get(vs) != Some(&b'{') {
            return Err(bad_file(&format!("room {key} must be an object")));
        }
        let ve: usize = rs::close_of(b, vs).ok_or_else(|| bad_file(&format!("unclosed room {key}")))?;
        let at: usize = text[..i].rfind('\n').map_or(i, |p| {
            let line_start: usize = p + 1;
            if text[line_start..i].bytes().all(|c| c == b' ' || c == b'\t') { line_start } else { i }
        });
        let raw_obj: &str = &text[vs..ve];
        let quoted: String = quote_hash_ints(raw_obj).map_err(|e| bad_file(&format!("room {key}: {e}")))?;
        let parsed: Json = json::parse(&quoted).map_err(|e| bad_file(&format!("room {key}: {e}")))?;
        let room: Room = room_from_json(&key, &parsed).map_err(|es| bad_file(&es.join("; ")))?;
        let wire: Json = to_wire(&room);
        items.push(Entry { key, room, wire, at, end: ve });
        i = rs::skip(b, ve);
        if i < close {
            if b[i] != b',' {
                return Err(bad_file("missing comma between rooms"));
            }
            i = rs::skip(b, i + 1);
            if i == close {
                return Err(bad_file("trailing comma at end of object"));
            }
        }
    }
    Ok(Doc { text, nl, open, close, exists, items })
}

pub fn read(p: &P) -> Hr<Doc> {
    match fs::read_to_string(p) {
        Ok(text) => load(text, true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => load("{}".to_string(), false),
        Err(e) => Err(Fail::new(422, &format!("{} can't be read: {e}", p.display()))),
    }
}

fn rev_of(wire: &Json) -> String {
    rs::rev(wire)
}

fn version_of(d: &Doc) -> String {
    if d.exists { rs::hash(d.text.as_bytes()) } else { String::new() }
}

pub fn list(p: &P, map: Option<&str>) -> Hr<Json> {
    let d: Doc = read(p)?;
    note_doc(p, &d);
    let mut rooms: Vec<(String, Json)> = Vec::new();
    let mut revs: Json = Json::obj();
    for x in d.items.iter().filter(|x| map.is_none_or(|m| x.room.map == m)) {
        revs.put(&x.key, rev_of(&x.wire).into());
        rooms.push((x.key.clone(), x.wire.clone()));
    }
    Ok(Json::obj()
        .with("version", version_of(&d).as_str().into())
        .with("silver_rooms", Json::Obj(rooms))
        .with("revs", revs)
        .with("next_id", Json::Int(next_id_at(p, &d))))
}

fn load_gate_maps(gates_path: &P) -> Hr<Option<BM<String, Json>>> {
    let text: String = match fs::read_to_string(gates_path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Fail::new(500, &format!("gates file {} cannot be read: {e}", gates_path.display()))),
    };
    let parsed: Json = json::parse(&text).map_err(|e| Fail::new(500, &format!("gates file invalid JSON: {e}")))?;
    let mut out: BM<String, Json> = BM::new();
    if let Some(m) = parsed.as_obj() {
        for (k, v) in m {
            if v.get("map").and_then(Json::as_str).is_some() {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    Ok(Some(out))
}

fn map_actor_check(lib: &mut crate::library::Library, room: &Room) -> Hr<Vec<String>> {
    if lib.def(&room.map).is_err() {
        return Ok(vec![format!("map '{}' does not exist in open game", room.map)]);
    }
    let files: Vec<String> = crate::gs_map::files_of(lib, &room.map)?;
    let site: crate::gs_map::Site = crate::gs_map::site(lib, &files)?;
    let mut errs: Vec<String> = Vec::new();
    match &room.target {
        Target::Chest { chest_hash } => {
            match site.things.iter().find(|t| t.hash == *chest_hash) {
                None => errs.push(format!("chest_hash {chest_hash} is not an actor in {}", room.map)),
                Some(t) if !t.gyaml.starts_with("Obj_TBox") => errs.push(format!("chest_hash {chest_hash} is {}, expected Obj_TBox*", t.gyaml)),
                _ => {}
            }
        }
        Target::Gate { shutter_hash: Some(sh), .. } => {
            if !site.things.iter().any(|t| t.hash == *sh) {
                errs.push(format!("shutter_hash {sh} is not an actor in {}", room.map));
            }
        }
        _ => {}
    }
    Ok(errs)
}

fn spliced_replace(d: &Doc, at: usize, new_entry: &str) -> String {
    let n: usize = d.text.len();
    format!("{}{}{}", &d.text[..d.items[at].at], new_entry, &d.text[d.items[at].end..n])
}

fn spliced_add(d: &Doc, new_entry: &str) -> String {
    let n: usize = d.text.len();
    if !d.exists {
        return format!("{{{nl}{new_entry}{nl}}}{nl}", nl = d.nl);
    }
    match d.items.last() {
        Some(l) => format!("{},{nl}{}{}", &d.text[..l.end], new_entry, &d.text[l.end..n], nl = d.nl),
        None => format!("{}{nl}{}{nl}{}", &d.text[..d.open + 1], new_entry, &d.text[d.close..n], nl = d.nl),
    }
}

fn spliced_remove(d: &Doc, at: usize) -> String {
    let n: usize = d.text.len();
    let (a, b): (usize, usize) = match (d.items.len(), at) {
        (1, _) => (d.open + 1, d.close),
        (_, 0) => (d.items[0].at, d.items[1].at),
        _ => (d.items[at - 1].end, d.items[at].end),
    };
    format!("{}{}", &d.text[..a], &d.text[b..n])
}

fn merge_wire(cur: &Json, patch: &[(String, Json)], unset: &[&str]) -> Json {
    let mut next: Json = cur.clone();
    for (k, v) in patch {
        let coerced: Json = rs::like(cur.get(k), v);
        next.put(k, coerced);
    }
    if let Json::Obj(m) = &mut next {
        m.retain(|(f, _)| !unset.contains(&f.as_str()));
    }
    next
}

pub fn post(p: &P, gates_path: &P, j: &Json, lib: Option<&mut crate::library::Library>) -> Result<(u16, Json), Fail> {
    let op: &str = body::text(j, "op")?;
    let mut room_errs: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    if matches!(op, "create" | "add" | "update") {
        let d: Doc = read(p)?;
        note_doc(p, &d);
        let key: &str = body::text(j, "key")?;
        let rec_opt: Option<&[(String, Json)]> = match j.get("record") {
            Some(Json::Obj(m)) => Some(m.as_slice()),
            Some(_) => {
                room_errs.push("record must be an object".to_string());
                None
            }
            None if op == "update" => Some(&[]),
            None => {
                room_errs.push("record must be an object".to_string());
                None
            }
        };
        let unset_opt: Option<Vec<&str>> = if op == "update" {
            match j.get("unset") {
                None => Some(Vec::new()),
                Some(Json::Arr(a)) => {
                    let mut list: Vec<&str> = Vec::with_capacity(a.len());
                    let mut ok: bool = true;
                    for item in a {
                        match item.as_str() {
                            Some(s) => list.push(s),
                            None => {
                                room_errs.push("unset must be a list of field names".to_string());
                                ok = false;
                                break;
                            }
                        }
                    }
                    ok.then_some(list)
                }
                Some(_) => {
                    room_errs.push("unset must be a list of field names".to_string());
                    None
                }
            }
        } else {
            Some(Vec::new())
        };
        if let (Some(rec), Some(unset)) = (rec_opt, unset_opt) {
            let cur_opt: Option<&Entry> = if op == "update" { d.items.iter().find(|x| x.key == key) } else { None };
            let mut blocked_imm: bool = false;
            if let Some(c) = cur_opt {
                if rec.iter().any(|(f, v)| f == "id" && v.as_i64() != Some(c.room.id)) || unset.contains(&"id") {
                    room_errs.push("an update cannot change or remove id".to_string());
                    blocked_imm = true;
                }
                if rec.iter().any(|(f, v)| f == "map" && v.as_str() != Some(c.room.map.as_str())) || unset.contains(&"map") {
                    room_errs.push("an update cannot change or remove map".to_string());
                    blocked_imm = true;
                }
            }
            let wire: Option<Json> = if op == "update" {
                cur_opt.filter(|_| !blocked_imm).map(|cur| merge_wire(&cur.wire, rec, &unset))
            } else {
                let mut w: Json = Json::Obj(rec.to_vec());
                if w.get("id").is_none() {
                    w.put("id", Json::Int(next_id_at(p, &d)));
                }
                Some(w)
            };
            if let Some(w) = wire {
                match room_from_json(key, &w) {
                    Err(e) => room_errs.extend(e),
                    Ok(room) => {
                        if matches!(op, "create" | "add") && is_retired(p, room.id) {
                            room_errs.push(format!("id {} was retired after deletion and cannot be reused", room.id));
                        }
                        room_errs.extend(check_cross(key, &room, &d, gates_path)?);
                        if room_errs.is_empty() {
                            match lib {
                                Some(l) => room_errs.extend(map_actor_check(l, &room)?),
                                None => warnings.push("no game folder is open, so map and actor hashes were not checked".to_string()),
                            }
                        }
                    }
                }
            }
        }
    }
    if !room_errs.is_empty() {
        return Ok((
            400,
            Json::obj()
                .with("error", room_errs.join(", ").as_str().into())
                .with("errors", Json::strs(room_errs.iter().map(String::as_str))),
        ));
    }
    let mut out: Json = edit(p, gates_path, j)?;
    if !warnings.is_empty() {
        out.put("warnings", Json::strs(warnings.iter().map(String::as_str)));
    }
    Ok((200, out))
}

pub fn edit(p: &P, gates_path: &P, j: &Json) -> Hr<Json> {
    let op: &str = body::text(j, "op")?;
    let version: &str = body::text(j, "version")?;
    let given: Option<&str> = body::opt_text(j, "rev")?;
    let _g: std::sync::MutexGuard<'static, ()> = crate::data_lock::hold();
    let d: Doc = read(p)?;
    note_doc(p, &d);
    let stale: bool = version != version_of(&d);
    let key: &str = body::text(j, "key")?;
    let pos: Option<usize> = d.items.iter().position(|x| x.key == key);
    let gone = || {
        if stale {
            Fail::new(409, &format!("silver room {key} was deleted on disk since you read it; reload the {}", KIND.plural))
        } else {
            Fail::new(404, &format!("no silver room has key {key}"))
        }
    };

    let mut gone_at: Option<(usize, String)> = None;
    let mut retired_id: Option<i64> = None;
    let (out_text, saved_room): (String, Option<Room>) = match op {
        "create" | "add" => {
            if pos.is_some() {
                let why: &str = if stale { "was added on disk since you read it" } else { "exists already" };
                return Err(Fail::new(409, &format!("silver room {key} {why}")));
            }
            let rec: &Json = j.get("record").filter(|r| matches!(r, Json::Obj(_))).ok_or_else(|| Fail::bad("record must be an object"))?;
            let mut input: Json = rec.clone();
            if input.get("id").is_none() {
                input.put("id", Json::Int(next_id_at(p, &d)));
            }
            let room: Room = room_from_json(key, &input).map_err(|es| Fail::bad(&es.join(", ")))?;
            if is_retired(p, room.id) {
                return Err(Fail::bad(&format!("id {} was retired after deletion and cannot be reused", room.id)));
            }
            let xerrs: Vec<String> = check_cross(key, &room, &d, gates_path)?;
            if !xerrs.is_empty() {
                return Err(Fail::bad(&xerrs.join(", ")));
            }
            let rendered: String = format_entry(key, &room, d.nl);
            (spliced_add(&d, &rendered), Some(room))
        }
        "update" => {
            let at: usize = pos.ok_or_else(gone)?;
            let cur: &Entry = &d.items[at];
            rs::stale_check(&KIND, key, &cur.wire, stale, given)?;
            let patch: &[(String, Json)] = match j.get("record") {
                None => &[],
                Some(Json::Obj(m)) => m,
                Some(_) => return Err(Fail::bad("record must be an object")),
            };
            let unset: Vec<&str> = match j.get("unset") {
                None => Vec::new(),
                Some(Json::Arr(a)) => a
                    .iter()
                    .map(|x| x.as_str().ok_or_else(|| Fail::bad("unset must be a list of field names")))
                    .collect::<Hr<Vec<&str>>>()?,
                Some(_) => return Err(Fail::bad("unset must be a list of field names")),
            };
            if patch.iter().any(|(f, v)| f == "id" && v.as_i64() != Some(cur.room.id)) || unset.contains(&"id") {
                return Err(Fail::bad("an update cannot change or remove id"));
            }
            if patch.iter().any(|(f, v)| f == "map" && v.as_str() != Some(cur.room.map.as_str())) || unset.contains(&"map") {
                return Err(Fail::bad("an update cannot change or remove map"));
            }
            let merged: Json = merge_wire(&cur.wire, patch, &unset);
            let room: Room = room_from_json(key, &merged).map_err(|es| Fail::bad(&es.join(", ")))?;
            let xerrs: Vec<String> = check_cross(key, &room, &d, gates_path)?;
            if !xerrs.is_empty() {
                return Err(Fail::bad(&xerrs.join(", ")));
            }
            let out: String = if room == cur.room {
                d.text.clone()
            } else {
                spliced_replace(&d, at, &format_entry(key, &room, d.nl))
            };
            (out, Some(room))
        }
        "delete" => {
            let at: usize = pos.ok_or_else(gone)?;
            let cur: &Entry = &d.items[at];
            rs::stale_check(&KIND, key, &cur.wire, stale, given)?;
            let raw_text: String = format_entry(key, &cur.room, "\n");
            retired_id = Some(cur.room.id);
            gone_at = Some((at, raw_text));
            (spliced_remove(&d, at), None)
        }
        _ => return Err(Fail::bad("op must be create, update or delete")),
    };

    let changed: bool = !d.exists || out_text != d.text;
    if changed {
        let check: Doc = load(out_text.clone(), true).map_err(|f| Fail::new(500, &format!("refused to save: the edit would break the file ({})", f.msg)))?;
        let want: usize = match op {
            "delete" => d.items.len() - 1,
            "create" | "add" => d.items.len() + 1,
            _ => d.items.len(),
        };
        if check.items.len() != want {
            return Err(Fail::new(500, "refused to save: the edit would change the number of rooms wrongly"));
        }
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        rs::save(p, &KIND, &out_text)?;
    }

    if let Some(rid) = retired_id {
        retire_id(p, rid);
    }

    let after: Doc = if changed { read(p)? } else { d };
    note_doc(p, &after);
    let found: Option<&Entry> = after.items.iter().find(|x| x.key == key);
    let rec_match: bool = match (found, &saved_room) {
        (Some(f), Some(s)) => &f.room == s,
        (None, None) => true,
        _ => false,
    };
    if !rec_match {
        return Err(Fail::new(500, &format!("silver room {key} reads back different from what was saved")));
    }

    let wire: Json = found.map_or(Json::Null, |x| x.wire.clone());
    let r: Json = found.map_or(Json::Null, |x| rev_of(&x.wire).into());
    let mut res: Json = Json::obj()
        .with("op", op.into())
        .with("key", key.into())
        .with("record", wire)
        .with("rev", r)
        .with("version", version_of(&after).as_str().into())
        .with("next_id", Json::Int(next_id_at(p, &after)))
        .with("changed", changed.into())
        .with("reapplied", (stale && changed).into());
    if let Some((at, t)) = gone_at {
        res.put("index", Json::Int(at as i64));
        res.put("text", t.as_str().into());
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static DIR_SEQ: AtomicU64 = AtomicU64::new(0);

    const SAMPLE_A: &str = "  \"BottomOfTheWell/beamos_door\": {\n    \"id\": 1,\n    \"map\": \"BottomOfTheWell\",\n    \"room\": 2,\n    \"label\": \"Beamos Pit\",\n    \"target\": {\n      \"kind\": \"gate\",\n      \"gate_id\": \"BottomOfTheWell/Door_Beamos\",\n      \"shutter_hash\": 1234567890123456789,\n      \"lock\": \"LockMinusZ\"\n    },\n    \"spots\": [\n      [1.0, 2.0, 3.0],\n      [4.0, 5.0, 6.0],\n      [7.0, 8.0, 9.0],\n      [10.0, 11.0, 12.0],\n      [13.0, 14.0, 15.0]\n    ],\n    \"timed\": false,\n    \"seconds\": 45.0,\n    \"switch\": null,\n    \"counter\": null,\n    \"shuffle\": true,\n    \"enabled\": true,\n    \"notes\": {}\n  }";
    const SAMPLE_B: &str = "  \"KokiriForest_Child/sword_chest\": {\n    \"id\": 2,\n    \"map\": \"KokiriForest_Child\",\n    \"room\": null,\n    \"label\": \"Kokiri Sword Chest\",\n    \"target\": {\n      \"kind\": \"chest\",\n      \"chest_hash\": 16757992849254467386\n    },\n    \"spots\": [\n      [-87.39, 119.87, 16.41],\n      [-60.11, 118.49, 25.03],\n      [-76.29, 120.73, 39.21],\n      [-68.38, 124.21, 13.79],\n      [-48.43, 122.43, 21.84]\n    ],\n    \"timed\": true,\n    \"seconds\": 60.0,\n    \"switch\": {\n      \"pos\": [-81.0, 119.87, 19.0],\n      \"yaw\": 90.0\n    },\n    \"needs_unshuffled_entrances\": true,\n    \"shuffle\": true,\n    \"enabled\": true,\n    \"notes\": {\n      \"flag\": \"SilverRupee.2\"\n    }\n  }";

    fn doc_text(entries: &[&str], nl: &str) -> String {
        if entries.is_empty() {
            return format!("{{}}{nl}");
        }
        format!("{{{nl}{}{nl}}}{nl}", entries.join(&format!(",{nl}")))
    }

    fn tmp_dir(tag: &str, text: Option<&str>, gates_json: &str) -> PB {
        let seq: u64 = DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let d: PB = std::env::temp_dir().join(format!("ootrr-silver-{tag}-{}-{seq}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("data")).unwrap();
        if let Some(t) = text {
            fs::write(path(&d), t).unwrap();
        }
        fs::write(gates::path(&d), gates_json).unwrap();
        d
    }

    fn ask(d: &P, body: &str) -> Hr<Json> {
        edit(&path(d), &gates::path(d), &json::parse(body).unwrap())
    }

    #[test]
    fn a_room_round_trips_byte_identically_with_lf_and_crlf_and_keeps_u64_hashes() {
        for nl in ["\n", "\r\n"] {
            let src: String = doc_text(&[SAMPLE_A, SAMPLE_B], nl).replace("\n", nl).replace("\r\r\n", "\r\n");
            let loaded: Doc = load(src.clone(), true).unwrap();
            assert_eq!(loaded.items.len(), 2);
            assert_eq!(format_entry(&loaded.items[0].key, &loaded.items[0].room, nl), SAMPLE_A.replace("\n", nl));
            assert_eq!(format_entry(&loaded.items[1].key, &loaded.items[1].room, nl), SAMPLE_B.replace("\n", nl));
            assert_eq!(
                loaded.items[1].wire.get("target").and_then(|t| t.get("chest_hash")).and_then(Json::as_str),
                Some("16757992849254467386")
            );
        }
    }

    #[test]
    fn list_filters_by_map_returns_string_hashes_revs_and_next_id() {
        let d: PB = tmp_dir("list", Some(&doc_text(&[SAMPLE_A, SAMPLE_B], "\n")), "{}");
        let all: Json = list(&path(&d), None).unwrap();
        assert_eq!(all.get("next_id").and_then(Json::as_i64), Some(3));
        assert_eq!(all.get("silver_rooms").and_then(Json::as_obj).map(<[(String, Json)]>::len), Some(2));
        let ch: &str = all
            .get("silver_rooms")
            .and_then(|s| s.get("KokiriForest_Child/sword_chest"))
            .and_then(|r| r.get("target"))
            .and_then(|t| t.get("chest_hash"))
            .and_then(Json::as_str)
            .unwrap();
        assert_eq!(ch, "16757992849254467386");
        let filtered: Json = list(&path(&d), Some("BottomOfTheWell")).unwrap();
        assert_eq!(filtered.get("silver_rooms").and_then(Json::as_obj).map(<[(String, Json)]>::len), Some(1));
        assert_eq!(filtered.get("version"), all.get("version"));
        assert_eq!(filtered.get("next_id").and_then(Json::as_i64), Some(3));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn create_update_and_delete_preserve_other_rooms_and_u64_precision() {
        let gates_json: &str = r#"{"extra/gate_01":{"map":"ForestTemple"}}"#;
        let d: PB = tmp_dir("crud", None, gates_json);
        let empty: Json = list(&path(&d), None).unwrap();
        assert_eq!(empty.get("version").and_then(Json::as_str), Some(""));
        assert_eq!(empty.get("next_id").and_then(Json::as_i64), Some(1));

        let create_body: &str = r#"{
            "op":"create",
            "version":"",
            "key":"ForestTemple/main_hall",
            "record":{
                "map":"ForestTemple",
                "room":1,
                "label":"Forest Hall",
                "target":{"kind":"gate","gate_id":"extra/gate_01"},
                "spots":[[1,2,3],[4,5,6],[7,8,9],[10,11,12],[13,14,15]],
                "timed":true,
                "seconds":30,
                "switch":{"pos":[0,0,0],"yaw":180},
                "shuffle":true,
                "enabled":false,
                "notes":{"why":"test"}
            }
        }"#;
        let created: Json = ask(&d, create_body).unwrap();
        assert_eq!(created.get("changed").and_then(Json::as_bool), Some(true));
        assert_eq!(created.get("next_id").and_then(Json::as_i64), Some(2));
        let v1: &str = created.get("version").and_then(Json::as_str).unwrap();
        let rev1: &str = created.get("rev").and_then(Json::as_str).unwrap();

        let noop: Json = ask(&d, &format!(r#"{{"op":"update","key":"ForestTemple/main_hall","version":"{v1}","rev":"{rev1}","record":{{"seconds":30}}}}"#)).unwrap();
        assert_eq!(noop.get("changed").and_then(Json::as_bool), Some(false));

        let upd: Json = ask(&d, &format!(r#"{{"op":"update","key":"ForestTemple/main_hall","version":"{v1}","rev":"{rev1}","record":{{"seconds":60,"enabled":true}}}}"#)).unwrap();
        assert_eq!(upd.get("changed").and_then(Json::as_bool), Some(true));
        let v2: &str = upd.get("version").and_then(Json::as_str).unwrap();
        let rev2: &str = upd.get("rev").and_then(Json::as_str).unwrap();

        let err_id: Fail = ask(&d, &format!(r#"{{"op":"update","key":"ForestTemple/main_hall","version":"{v2}","rev":"{rev2}","record":{{"id":99}}}}"#)).unwrap_err();
        assert_eq!(err_id.status, 400);

        let err_stale: Fail = ask(&d, &format!(r#"{{"op":"update","key":"ForestTemple/main_hall","version":"{v1}","rev":"{rev1}","record":{{"seconds":90}}}}"#)).unwrap_err();
        assert_eq!(err_stale.status, 409);

        let del: Json = ask(&d, &format!(r#"{{"op":"delete","key":"ForestTemple/main_hall","version":"{v2}","rev":"{rev2}"}}"#)).unwrap();
        assert_eq!(del.get("changed").and_then(Json::as_bool), Some(true));
        assert_eq!(fs::read_to_string(path(&d)).unwrap(), "{}\n");
        fs::remove_dir_all(&d).unwrap();

        let d2: PB = tmp_dir("multi-del", Some(&doc_text(&[SAMPLE_A, SAMPLE_B], "\n")), gates_json);
        let l0: Json = list(&path(&d2), None).unwrap();
        let mv1: &str = l0.get("version").and_then(Json::as_str).unwrap();
        let mr_a: &str = l0.get("revs").and_then(|r| r.get("BottomOfTheWell/beamos_door")).and_then(Json::as_str).unwrap();
        let mr_b: &str = l0.get("revs").and_then(|r| r.get("KokiriForest_Child/sword_chest")).and_then(Json::as_str).unwrap();
        let m_upd: Json = ask(&d2, &format!(r#"{{"op":"update","key":"BottomOfTheWell/beamos_door","version":"{mv1}","rev":"{mr_a}","record":{{"seconds":55}}}}"#)).unwrap();
        let mv2: &str = m_upd.get("version").and_then(Json::as_str).unwrap();
        let mr_a2: &str = m_upd.get("rev").and_then(Json::as_str).unwrap();
        let reapplied: Json = ask(&d2, &format!(r#"{{"op":"update","key":"KokiriForest_Child/sword_chest","version":"{mv1}","rev":"{mr_b}","record":{{"seconds":75}}}}"#)).unwrap();
        assert_eq!(reapplied.get("reapplied").and_then(Json::as_bool), Some(true));
        let mv3: &str = reapplied.get("version").and_then(Json::as_str).unwrap();
        let del_first: Json = ask(&d2, &format!(r#"{{"op":"delete","key":"BottomOfTheWell/beamos_door","version":"{mv3}","rev":"{mr_a2}"}}"#)).unwrap();
        assert_eq!(del_first.get("changed").and_then(Json::as_bool), Some(true));
        let after_txt: String = fs::read_to_string(path(&d2)).unwrap();
        assert!(!after_txt.contains("BottomOfTheWell/beamos_door") && after_txt.contains("KokiriForest_Child/sword_chest"));
        assert!(!mv2.is_empty());
        fs::remove_dir_all(&d2).unwrap();
    }

    #[test]
    fn validation_rejects_bad_spots_seconds_gates_hashes_and_duplicates() {
        let gates_json: &str = r#"{"extra/gate_ok":{"map":"KokiriForest_Child"},"KokiriForest_Child/hole_ok":{"map":"KokiriForest"},"KokiriForest_Adult/hole_bad":{"map":"KokiriForest"},"extra/gate_other":{"map":"LostWoods"}}"#;
        let d: PB = tmp_dir("val", Some(&doc_text(&[SAMPLE_B], "\n")), gates_json);
        let ver: String = list(&path(&d), None).unwrap().get("version").and_then(Json::as_str).unwrap().to_string();

        let overworld_ok: Json = ask(&d, &format!(r#"{{"op":"create","version":"{ver}","key":"KokiriForest_Child/hole_room","record":{{"map":"KokiriForest_Child","room":null,"label":"Hole Room","target":{{"kind":"gate","gate_id":"KokiriForest_Child/hole_ok"}},"spots":[[1,2,3],[4,5,6],[7,8,9],[10,11,12],[13,14,15]],"timed":false,"seconds":30,"switch":null,"shuffle":true,"enabled":true,"notes":{{}}}}}}"#)).unwrap();
        let ver: String = overworld_ok.get("version").and_then(Json::as_str).unwrap().to_string();

        let cases: [&str; 10] = [
            r#"{"map":"KokiriForest_Child","room":0,"label":"A","target":{"kind":"chest","chest_hash":"18446744073709551615"},"spots":[[1,2,3],[4,5,6],[7,8,9],[10,11,12]],"timed":false,"seconds":30,"switch":null,"shuffle":true,"enabled":true,"notes":{}}"#,
            r#"{"map":"KokiriForest_Child","room":0,"label":"B","target":{"kind":"chest","chest_hash":"99"},"spots":[[1,2,3],[4,5,6],[7,8,9],[10,11,12],[13,14,15]],"timed":true,"seconds":5,"switch":null,"shuffle":true,"enabled":true,"notes":{}}"#,
            r#"{"map":"KokiriForest_Child","room":0,"label":"C","target":{"kind":"gate","gate_id":"extra/gate_other"},"spots":[[1,2,3],[4,5,6],[7,8,9],[10,11,12],[13,14,15]],"timed":false,"seconds":30,"switch":null,"shuffle":true,"enabled":true,"notes":{}}"#,
            r#"{"map":"KokiriForest_Child","room":0,"label":"D","target":{"kind":"gate","gate_id":"extra/missing"},"spots":[[1,2,3],[4,5,6],[7,8,9],[10,11,12],[13,14,15]],"timed":false,"seconds":30,"switch":null,"shuffle":true,"enabled":true,"notes":{}}"#,
            r#"{"map":"KokiriForest_Child","room":0,"label":"E","target":{"kind":"chest","chest_hash":123},"spots":[[1,2,3],[4,5,6],[7,8,9],[10,11,12],[13,14,15]],"timed":false,"seconds":30,"switch":null,"shuffle":true,"enabled":true,"notes":{}}"#,
            r#"{"map":"KokiriForest_Child","room":0,"label":"Kokiri Sword Chest","target":{"kind":"chest","chest_hash":"99"},"spots":[[1,2,3],[4,5,6],[7,8,9],[10,11,12],[13,14,15]],"timed":false,"seconds":30,"switch":null,"shuffle":true,"enabled":true,"notes":{}}"#,
            r#"{"map":"KokiriForest_Child","room":0,"label":"Adult Gate","target":{"kind":"gate","gate_id":"KokiriForest_Adult/hole_bad"},"spots":[[1,2,3],[4,5,6],[7,8,9],[10,11,12],[13,14,15]],"timed":false,"seconds":30,"switch":null,"shuffle":true,"enabled":true,"notes":{}}"#,
            r#"{"map":"KokiriForest_Child","room":0,"label":"Half Shutter","target":{"kind":"gate","gate_id":"extra/gate_ok","shutter_hash":"123"},"spots":[[1,2,3],[4,5,6],[7,8,9],[10,11,12],[13,14,15]],"timed":false,"seconds":30,"switch":null,"shuffle":true,"enabled":true,"notes":{}}"#,
            r#"{"map":"KokiriForest_Child","room":0,"label":"Half Lock","target":{"kind":"gate","gate_id":"extra/gate_ok","lock":"LockMinusZ"},"spots":[[1,2,3],[4,5,6],[7,8,9],[10,11,12],[13,14,15]],"timed":false,"seconds":30,"switch":null,"shuffle":true,"enabled":true,"notes":{}}"#,
            r#"{"map":"KokiriForest_Child","room":0,"label":"  Kokiri Sword Chest  ","target":{"kind":"chest","chest_hash":"99"},"spots":[[1,2,3],[4,5,6],[7,8,9],[10,11,12],[13,14,15]],"timed":false,"seconds":30,"switch":null,"shuffle":true,"enabled":true,"notes":{}}"#,
        ];
        for (i, rec) in cases.iter().enumerate() {
            let body: String = format!(r#"{{"op":"create","version":"{ver}","key":"KokiriForest_Child/test_{i}","record":{rec}}}"#);
            let f: Fail = ask(&d, &body).unwrap_err();
            assert_eq!(f.status, 400, "case {i}: {}", f.msg);
            if i == 6 {
                assert!(f.msg.contains("belongs to map 'KokiriForest_Adult', not 'KokiriForest_Child'"), "{}", f.msg);
            }
            if i == 7 || i == 8 {
                assert!(f.msg.contains("shutter_hash and lock must both be set or both be omitted"), "{}", f.msg);
            }
            if i == 9 {
                assert!(f.msg.contains("already used"), "{}", f.msg);
            }
        }
        let half_disk: String = doc_text(&[&SAMPLE_A.replace("\"lock\": \"LockMinusZ\"", "").replace(",\n      \n", "\n")], "\n");
        let half_err: Fail = load(half_disk, true).err().unwrap();
        assert_eq!(half_err.status, 422);
        assert!(half_err.msg.contains("shutter_hash and lock must both be set or both be omitted"), "{}", half_err.msg);

        let spaced: Json = ask(&d, &format!(r#"{{"op":"create","version":"{ver}","key":"KokiriForest_Child/spaced_room","record":{{"map":"KokiriForest_Child","room":0,"label":"  Spaced Room  ","target":{{"kind":"gate","gate_id":"extra/gate_ok"}},"spots":[[1,2,3],[4,5,6],[7,8,9],[10,11,12],[13,14,15]],"timed":false,"seconds":30,"switch":null,"shuffle":true,"enabled":true,"notes":{{}}}}}}"#)).unwrap();
        let ver: String = spaced.get("version").and_then(Json::as_str).unwrap().to_string();
        let rev_sp: String = spaced.get("rev").and_then(Json::as_str).unwrap().to_string();
        let dup_trim: Fail = ask(&d, &format!(r#"{{"op":"create","version":"{ver}","key":"KokiriForest_Child/dup_trim","record":{{"map":"KokiriForest_Child","room":0,"label":"Spaced Room","target":{{"kind":"gate","gate_id":"extra/gate_ok"}},"spots":[[1,2,3],[4,5,6],[7,8,9],[10,11,12],[13,14,15]],"timed":false,"seconds":30,"switch":null,"shuffle":true,"enabled":true,"notes":{{}}}}}}"#)).unwrap_err();
        assert_eq!(dup_trim.status, 400);
        assert!(dup_trim.msg.contains("already used"), "{}", dup_trim.msg);
        let self_upd: Json = ask(&d, &format!(r#"{{"op":"update","version":"{ver}","rev":"{rev_sp}","key":"KokiriForest_Child/spaced_room","record":{{"seconds":45}}}}"#)).unwrap();
        assert_eq!(self_upd.get("changed").and_then(Json::as_bool), Some(true));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn http_api_enforces_modkit_origin_ctype_and_round_trips_structured_errors() {
        let rq = |method: &str, path: &str, own: bool, ctype: &str, body: &str| {
            let mut heads: Vec<(String, String)> = vec![("host".into(), "127.0.0.1:47840".into())];
            if !ctype.is_empty() {
                heads.push(("content-type".into(), ctype.into()));
            }
            if own {
                heads.push(("origin".into(), "http://127.0.0.1:47840".into()));
            }
            ootrr_web::req::Req { method: method.into(), path: path.into(), query: Vec::new(), heads, body: body.as_bytes().to_vec() }
        };
        let ask_http = |a: &crate::api::Api, r: ootrr_web::req::Req| -> (u16, Json) {
            let ans: crate::api::Answer = a.answer(&r);
            (ans.status, json::parse(&String::from_utf8(ans.body).unwrap()).unwrap())
        };

        let no_mk: crate::api::Api = crate::api::Api::new(false, false);
        assert_eq!(ask_http(&no_mk, rq("GET", "/api/silver-rooms", false, "", "")).0, 404);

        let d: PB = tmp_dir("http", Some(&doc_text(&[SAMPLE_B], "\n")), r#"{"extra/g":{"map":"ForestTemple"}}"#);
        let api: crate::api::Api = crate::api::Api::new(false, false).with_longshot_mod(Some(d.clone()));
        assert_eq!(ask_http(&api, rq("POST", "/api/silver-rooms", true, "text/plain", "{}")).0, 415);
        assert_eq!(ask_http(&api, rq("POST", "/api/silver-rooms", false, "application/json", "{}")).0, 403);

        let (st, got): (u16, Json) = ask_http(&api, rq("GET", "/api/silver-rooms", false, "", ""));
        assert_eq!(st, 200, "{got}");
        let ver: &str = got.get("version").and_then(Json::as_str).unwrap();

        let bad_body: String = format!(r#"{{"op":"create","version":"{ver}","key":"ForestTemple/bad","record":{{"map":"ForestTemple","room":0,"label":"Bad","target":{{"kind":"gate","gate_id":"extra/g"}},"spots":[[1,2,3]],"timed":true,"seconds":5,"switch":null,"shuffle":true,"enabled":true,"notes":{{}}}}}}"#);
        let (st_b, err_j): (u16, Json) = ask_http(&api, rq("POST", "/api/silver-rooms", true, "application/json", &bad_body));
        assert_eq!(st_b, 400, "{err_j}");
        assert!(err_j.get("errors").and_then(Json::as_arr).is_some_and(|e| e.len() >= 2), "{err_j}");

        let ok_body: String = format!(r#"{{"op":"create","version":"{ver}","key":"ForestTemple/ok","record":{{"map":"ForestTemple","room":1,"label":"OK Room","target":{{"kind":"gate","gate_id":"extra/g"}},"spots":[[1,2,3],[4,5,6],[7,8,9],[10,11,12],[13,14,15]],"timed":true,"seconds":40,"switch":null,"shuffle":true,"enabled":true,"notes":{{}}}}}}"#);
        let (st_ok, ok_j): (u16, Json) = ask_http(&api, rq("POST", "/api/silver-rooms", true, "application/json", &ok_body));
        assert_eq!(st_ok, 200, "{ok_j}");
        assert!(ok_j.get("warnings").and_then(Json::as_arr).is_some_and(|w| !w.is_empty()), "{ok_j}");
        let v_after: &str = ok_j.get("version").and_then(Json::as_str).unwrap();
        let rev_after: &str = ok_j.get("rev").and_then(Json::as_str).unwrap();

        let bad_id_body: String = format!(r#"{{"op":"update","key":"ForestTemple/ok","version":"{v_after}","rev":"{rev_after}","record":{{"id":999}}}}"#);
        let (st_id, id_j): (u16, Json) = ask_http(&api, rq("POST", "/api/silver-rooms", true, "application/json", &bad_id_body));
        assert_eq!(st_id, 400, "{id_j}");
        assert!(id_j.get("errors").and_then(Json::as_arr).is_some_and(|e| !e.is_empty()), "{id_j}");

        let bad_map_body: String = format!(r#"{{"op":"update","key":"ForestTemple/ok","version":"{v_after}","rev":"{rev_after}","unset":["map"]}}"#);
        let (st_map, map_j): (u16, Json) = ask_http(&api, rq("POST", "/api/silver-rooms", true, "application/json", &bad_map_body));
        assert_eq!(st_map, 400, "{map_j}");
        assert!(map_j.get("errors").and_then(Json::as_arr).is_some_and(|e| !e.is_empty()), "{map_j}");

        let bad_rec_body: String = format!(r#"{{"op":"create","key":"ForestTemple/badrec","version":"{v_after}","record":123}}"#);
        let (st_rec, rec_j): (u16, Json) = ask_http(&api, rq("POST", "/api/silver-rooms", true, "application/json", &bad_rec_body));
        assert_eq!(st_rec, 400, "{rec_j}");
        assert!(rec_j.get("errors").and_then(Json::as_arr).is_some_and(|e| !e.is_empty()), "{rec_j}");

        let bad_unset_body: String = format!(r#"{{"op":"update","key":"ForestTemple/ok","version":"{v_after}","rev":"{rev_after}","unset":[123]}}"#);
        let (st_un, un_j): (u16, Json) = ask_http(&api, rq("POST", "/api/silver-rooms", true, "application/json", &bad_unset_body));
        assert_eq!(st_un, 400, "{un_j}");
        assert!(un_j.get("errors").and_then(Json::as_arr).is_some_and(|e| !e.is_empty()), "{un_j}");

        let note_key_body: String = format!(r#"{{"op":"update","key":"ForestTemple/ok","version":"{v_after}","rev":"{rev_after}","record":{{"notes":{{"chest_hash":"hello"}}}}}}"#);
        let (st_nk, nk_j): (u16, Json) = ask_http(&api, rq("POST", "/api/silver-rooms", true, "application/json", &note_key_body));
        assert_eq!(st_nk, 200, "{nk_j}");
        let (st_list_nk, list_nk_j): (u16, Json) = ask_http(&api, rq("GET", "/api/silver-rooms", false, "", ""));
        assert_eq!(st_list_nk, 200, "{list_nk_j}");
        let v_del: &str = nk_j.get("version").and_then(Json::as_str).unwrap();
        let rev_del: &str = nk_j.get("rev").and_then(Json::as_str).unwrap();

        let del_body: String = format!(r#"{{"op":"delete","key":"ForestTemple/ok","version":"{v_del}","rev":"{rev_del}"}}"#);
        let (st_del, del_j): (u16, Json) = ask_http(&api, rq("POST", "/api/silver-rooms", true, "application/json", &del_body));
        assert_eq!(st_del, 200, "{del_j}");
        assert_eq!(del_j.get("next_id").and_then(Json::as_i64), Some(4));

        let reuse_body: String = format!(r#"{{"op":"create","version":"{}","key":"ForestTemple/reuse","record":{{"id":3,"map":"ForestTemple","room":1,"label":"Reuse","target":{{"kind":"gate","gate_id":"extra/g"}},"spots":[[1,2,3],[4,5,6],[7,8,9],[10,11,12],[13,14,15]],"timed":false,"seconds":30,"switch":null,"shuffle":true,"enabled":true,"notes":{{}}}}}}"#, del_j.get("version").and_then(Json::as_str).unwrap());
        let (st_ru, ru_j): (u16, Json) = ask_http(&api, rq("POST", "/api/silver-rooms", true, "application/json", &reuse_body));
        assert_eq!(st_ru, 400, "{ru_j}");
        assert!(ru_j.get("errors").and_then(Json::as_arr).is_some_and(|e| !e.is_empty()), "{ru_j}");

        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_room_edit_waits_for_the_data_lock() {
        let d: PB = tmp_dir("lock", None, "{}");
        let e: PB = d.clone();
        let f: Fail = crate::data_lock::waits(move || ask(&e, r#"{"op":"delete","version":"x","key":"M/none"}"#)).unwrap_err();
        assert_eq!(f.status, 409, "{}", f.msg);
        fs::remove_dir_all(&d).unwrap();
    }
}
