use std::collections::{BTreeMap as BM, HashMap as HM, HashSet as HS};
use std::fs;
use std::io::ErrorKind as IK;
use std::path::{Path as P, PathBuf as PB};
use std::sync::atomic::{AtomicU64, Ordering};

use ootrr_core::error::{Error, Res};
use ootrr_core::json::{self, Json, Limits as JL};
use ootrr_web::error::{Fail, Hr};

use crate::gs;
use crate::records::{close_of, record_text, skip, string_end};

const BIG: JL = JL { depth: 64, bytes: 1 << 30 };
const MODES: [&str; 4] = ["very_easy", "easy", "hard", "very_hard"];
const DEFAULT_WEIGHTS: [[u64; 10]; 4] = [
    [33, 33, 27, 17, 9, 3, 2, 3, 2, 1],
    [25, 28, 16, 10, 9, 3, 3, 4, 1, 1],
    [11, 13, 6, 4, 9, 9, 10, 10, 8, 6],
    [5, 6, 3, 3, 10, 18, 27, 33, 33, 31],
];
const DEFAULT_RANK: u8 = 5;
const RANK_MIN: u8 = 1;
const RANK_MAX: u8 = 10;
const WEIGHTS_FILE: &str = "enemy_mode_weights.json";
const KINDS_FILE: &str = "enemy_kinds.json";
const PLACEMENTS_FILE: &str = "enemy_placements.json";
const GOAL_RULES_FILE: &str = "goal-rules.json";
static SEQ: AtomicU64 = AtomicU64::new(0);

struct TopRec {
    id: String,
    at: usize,
    end: usize,
}

struct ObjField {
    key: String,
    key_at: usize,
    val_start: usize,
    val_end: usize,
    comma: Option<usize>,
}

struct Splice {
    start: usize,
    end: usize,
    text: String,
}

fn read_json(p: &P) -> Res<Json> {
    let text: String = fs::read_to_string(p)?;
    json::parse_with(&text, &BIG)
}

fn read_opt_json(p: &P) -> Res<Option<Json>> {
    match fs::read_to_string(p) {
        Ok(text) => json::parse_with(&text, &BIG).map(Some),
        Err(e) if e.kind() == IK::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn parse_weights_json(j: &Json) -> Hr<[[u64; 10]; 4]> {
    let entries: &[(String, Json)] = j.as_obj().ok_or_else(|| Fail::bad("weights must be an object"))?;
    for (k, _) in entries {
        if !MODES.contains(&k.as_str()) {
            return Err(Fail::bad(&format!("unknown difficulty mode: {k}")));
        }
    }
    let mut out: [[u64; 10]; 4] = [[0; 10]; 4];
    for (mi, mode) in MODES.iter().enumerate() {
        let row_j: &Json = j.get(mode).ok_or_else(|| Fail::bad(&format!("missing difficulty mode: {mode}")))?;
        let row_entries: &[(String, Json)] = row_j.as_obj().ok_or_else(|| Fail::bad(&format!("mode {mode} weights must be an object")))?;
        for (rk, _) in row_entries {
            let ok_rk: bool = matches!(rk.as_str(), "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "10");
            if !ok_rk {
                return Err(Fail::bad(&format!("unknown rank key {rk} in mode {mode}")));
            }
        }
        let mut total: u128 = 0;
        for (ri, slot) in out[mi].iter_mut().enumerate() {
            let rkey: String = (ri + 1).to_string();
            let val: &Json = row_j.get(&rkey).ok_or_else(|| Fail::bad(&format!("missing rank {rkey} in mode {mode}")))?;
            let n: i64 = val.as_i64().ok_or_else(|| Fail::bad(&format!("mode {mode} rank {rkey} must be an integer")))?;
            let w: u64 = u64::try_from(n).map_err(|_| Fail::bad(&format!("mode {mode} rank {rkey} must be non-negative")))?;
            *slot = w;
            total += u128::from(w);
        }
        if total == 0 {
            return Err(Fail::bad(&format!("mode {mode} weights must sum to more than 0")));
        }
    }
    Ok(out)
}

fn weights_to_json(w: &[[u64; 10]; 4]) -> Json {
    let mut out: Json = Json::obj();
    for (mi, mode) in MODES.iter().enumerate() {
        let mut row: Json = Json::obj();
        for ri in 0..10 {
            row.put(&(ri + 1).to_string(), Json::Int(w[mi][ri] as i64));
        }
        out.put(mode, row);
    }
    out
}

fn format_weights_file(w: &[[u64; 10]; 4]) -> String {
    let mut lines: Vec<String> = Vec::with_capacity(4);
    for (mi, mode) in MODES.iter().enumerate() {
        let cols: Vec<String> = (0..10).map(|ri| format!("\"{}\": {}", ri + 1, w[mi][ri])).collect();
        lines.push(format!(" \"{mode}\": {{{}}}", cols.join(", ")));
    }
    format!("{{\n{}\n}}\n", lines.join(",\n"))
}

fn kind_rank(rec: &Json) -> u8 {
    rec.get("rank")
        .and_then(Json::as_i64)
        .and_then(|n| u8::try_from(n).ok())
        .filter(|n| (RANK_MIN..=RANK_MAX).contains(n))
        .unwrap_or(DEFAULT_RANK)
}

fn eval_rule(cond: &Json, row: &Json) -> bool {
    if let Some(arr) = cond.get("all").and_then(Json::as_arr) {
        return arr.iter().all(|c| eval_rule(c, row));
    }
    if let Some(arr) = cond.get("any").and_then(Json::as_arr) {
        return arr.iter().any(|c| eval_rule(c, row));
    }
    if let Some(inner) = cond.get("not") {
        return !eval_rule(inner, row);
    }
    if cond.get("always").and_then(Json::as_bool) == Some(true) {
        return true;
    }
    let Some(field) = cond.get("field").and_then(Json::as_str) else {
        return false;
    };
    let val: Option<&Json> = row.get(field);
    if let Some(eq) = cond.get("eq") {
        return val == Some(eq);
    }
    if let Some(ne) = cond.get("ne") {
        return val != Some(ne);
    }
    if let Some(pref) = cond.get("starts_with").and_then(Json::as_str) {
        return val.and_then(Json::as_str).is_some_and(|s| s.starts_with(pref));
    }
    if let Some(sub) = cond.get("contains").and_then(Json::as_str) {
        return val.and_then(Json::as_str).is_some_and(|s| s.contains(sub));
    }
    if let Some(list) = cond.get("in").and_then(Json::as_arr) {
        return val.is_some_and(|v| list.contains(v));
    }
    if let Some(b) = cond.get("is_bool").and_then(Json::as_bool) {
        return val.is_some_and(|v| matches!(v, Json::Bool(_))) == b;
    }
    if let Some(b) = cond.get("truthy").and_then(Json::as_bool) {
        let is_t: bool = match val {
            None | Some(Json::Null) | Some(Json::Bool(false)) => false,
            Some(Json::Str(s)) => !s.is_empty(),
            Some(Json::Arr(a)) => !a.is_empty(),
            Some(Json::Obj(m)) => !m.is_empty(),
            Some(Json::Int(n)) => *n != 0,
            Some(Json::Num(f)) => *f != 0.0,
            Some(Json::Bool(true)) => true,
        };
        return is_t == b;
    }
    false
}

fn placement_in_goal(row: &Json, goal_rules: Option<&Json>) -> bool {
    if row.get("source").and_then(Json::as_str) != Some("vanilla") {
        return false;
    }
    if let Some(gr) = goal_rules
        && let Some(pl) = gr.get("tables").and_then(|t| t.get("placements"))
        && let Some(rules) = pl.get("goal_rules").and_then(Json::as_arr)
    {
        for rule in rules {
            if let Some(cond) = rule.get("if")
                && eval_rule(cond, row)
            {
                return rule.get("goal").and_then(Json::as_bool).unwrap_or(false);
            }
        }
        return pl.get("goal_default").and_then(|d| d.get("goal")).and_then(Json::as_bool).unwrap_or(false);
    }
    if row.get("scope").and_then(Json::as_str) != Some("enemy") {
        return false;
    }
    let prefix: &str = goal_rules.and_then(|gr| gr.get("fixing_prefix")).and_then(Json::as_str).unwrap_or("needs fixing:");
    let swapped: bool = row.get("can_be_swapped").and_then(Json::as_bool) == Some(true);
    let reason: &str = row.get("cannot_be_swapped_reason").and_then(Json::as_str).unwrap_or("");
    swapped || reason == "untested" || reason.starts_with(prefix)
}

fn pool_stats(
    placements: &[Json],
    all_ranks: &HM<String, u8>,
    kinds_at_rank: &[i64; 10],
    goal_rules: Option<&Json>,
    swappable_only: bool,
) -> Json {
    let mut spots: i64 = 0;
    let mut total: i64 = 0;
    let mut vanilla_spots: [i64; 10] = [0; 10];
    let mut by_kind: BM<String, i64> = BM::new();
    for p in placements {
        if p.get("source").and_then(Json::as_str) != Some("vanilla") {
            continue;
        }
        let include: bool = if swappable_only {
            p.get("scope").and_then(Json::as_str) == Some("enemy") && p.get("can_be_swapped").and_then(Json::as_bool) == Some(true)
        } else {
            placement_in_goal(p, goal_rules)
        };
        if !include {
            continue;
        }
        let kind: &str = p.get("kind").and_then(Json::as_str).unwrap_or("");
        let rank: u8 = all_ranks.get(kind).copied().unwrap_or(DEFAULT_RANK);
        let idx: usize = (rank - 1) as usize;
        spots += 1;
        total += i64::from(rank);
        vanilla_spots[idx] += 1;
        *by_kind.entry(kind.to_string()).or_insert(0) += 1;
    }
    let r6_10: i64 = vanilla_spots[5..].iter().sum();
    let mean: f64 = if spots > 0 { total as f64 / spots as f64 } else { 0.0 };
    let mut by_kind_j: Json = Json::obj();
    for (k, n) in by_kind {
        by_kind_j.put(&k, Json::Int(n));
    }
    Json::obj()
        .with("spots", Json::Int(spots))
        .with("mean", Json::Num(mean))
        .with("total", Json::Int(total))
        .with("r6_10", Json::Int(r6_10))
        .with("vanilla_spots", Json::Arr(vanilla_spots.into_iter().map(Json::Int).collect()))
        .with("kinds_at_rank", Json::Arr(kinds_at_rank.iter().copied().map(Json::Int).collect()))
        .with("by_kind", by_kind_j)
}

fn excluded_counts(placements: &[Json], goal_rules: Option<&Json>) -> Json {
    let mut boss: i64 = 0;
    let mut dream_world: i64 = 0;
    let mut gold_skulltula: i64 = 0;
    let mut scrub: i64 = 0;
    let mut named_exception: i64 = 0;
    for p in placements {
        if p.get("source").and_then(Json::as_str) != Some("vanilla") {
            continue;
        }
        match p.get("scope").and_then(Json::as_str) {
            Some("boss") => boss += 1,
            Some("dream_world") => dream_world += 1,
            Some("gold_skulltula") => gold_skulltula += 1,
            Some("scrub") => scrub += 1,
            Some("enemy") if !placement_in_goal(p, goal_rules) => named_exception += 1,
            _ => {}
        }
    }
    Json::obj()
        .with("boss", Json::Int(boss))
        .with("dream_world", Json::Int(dream_world))
        .with("gold_skulltula", Json::Int(gold_skulltula))
        .with("scrub", Json::Int(scrub))
        .with("named_exception", Json::Int(named_exception))
}

#[cfg(test)]
pub fn load(modkit: Option<&P>) -> Res<Json> {
    let data: Option<PB> = modkit.map(|mk| mk.join("data"));
    load_dir(data.as_deref(), true, "modkit")
}

#[cfg(test)]
pub fn load_dir(data_dir: Option<&P>, can_export: bool, data_source: &str) -> Res<Json> {
    load_dir_with_goal(data_dir, data_dir, can_export, data_source)
}

pub fn load_dir_with_goal(data_dir: Option<&P>, goal_dir: Option<&P>, can_export: bool, data_source: &str) -> Res<Json> {
    let data: &P = data_dir.ok_or(Error::Format("no data folder is open for enemy difficulty"))?;
    let (weights, weights_from_file, weights_error): ([[u64; 10]; 4], bool, Option<String>) =
        match read_opt_json(&data.join(WEIGHTS_FILE)) {
            Ok(Some(j)) => match parse_weights_json(&j) {
                Ok(w) => (w, true, None),
                Err(f) => (DEFAULT_WEIGHTS, false, Some(format!("{WEIGHTS_FILE}: {}", f.msg))),
            },
            Ok(None) => (DEFAULT_WEIGHTS, false, None),
            Err(e) => (DEFAULT_WEIGHTS, false, Some(format!("{WEIGHTS_FILE}: {e}"))),
        };
    let kinds_j: Json = read_json(&data.join(KINDS_FILE))?;
    let kind_rows: &[(String, Json)] = kinds_j.as_obj().ok_or(Error::Format("enemy_kinds.json is not an object"))?;
    let places_j: Json = read_json(&data.join(PLACEMENTS_FILE))?;
    let placements: &[Json] = places_j.as_arr().ok_or(Error::Format("enemy_placements.json is not a list"))?;
    let goal_rules: Option<Json> = match read_opt_json(&data.join(GOAL_RULES_FILE))? {
        Some(j) => Some(j),
        None => match goal_dir {
            Some(gd) => read_opt_json(&gd.join(GOAL_RULES_FILE))?,
            None => None,
        },
    };

    let mut all_ranks: HM<String, u8> = HM::new();
    let mut all_kind_ranks: Json = Json::obj();
    let mut kinds_at_rank: [i64; 10] = [0; 10];
    let mut kind_items: Vec<(u8, String, String, Json)> = Vec::new();
    for (id, r) in kind_rows {
        let rank: u8 = kind_rank(r);
        all_ranks.insert(id.clone(), rank);
        all_kind_ranks.put(id, Json::Int(i64::from(rank)));
        let placeable: bool = r
            .get("can_be_randomly_placed")
            .or_else(|| r.get("can_be_placed"))
            .and_then(Json::as_bool)
            == Some(true);
        if !placeable {
            continue;
        }
        kinds_at_rank[(rank - 1) as usize] += 1;
        let name: String = r.get("name").and_then(Json::as_str).map(str::to_string).unwrap_or_else(|| id.clone());
        let anchors: Json = r.get("anchors").filter(|v| v.as_arr().is_some()).cloned().unwrap_or_else(|| Json::Arr(Vec::new()));
        let cap: Json = r.get("max_per_room").filter(|v| !matches!(v, Json::Null)).or_else(|| r.get("max_placed")).cloned().unwrap_or(Json::Null);
        let source: &str = r.get("source").and_then(Json::as_str).unwrap_or("vanilla");
        let item: Json = Json::obj()
            .with("id", id.as_str().into())
            .with("name", name.as_str().into())
            .with("rank", Json::Int(i64::from(rank)))
            .with("anchors", anchors)
            .with("cap", cap)
            .with("source", source.into());
        kind_items.push((rank, name, id.clone(), item));
    }
    kind_items.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2)));
    let kinds_arr: Vec<Json> = kind_items.into_iter().map(|x| x.3).collect();

    let vanilla: Json = Json::obj()
        .with("in_goal", pool_stats(placements, &all_ranks, &kinds_at_rank, goal_rules.as_ref(), false))
        .with("swappable", pool_stats(placements, &all_ranks, &kinds_at_rank, goal_rules.as_ref(), true))
        .with("excluded", excluded_counts(placements, goal_rules.as_ref()));

    Ok(Json::obj()
        .with("weights", weights_to_json(&weights))
        .with("defaults", weights_to_json(&DEFAULT_WEIGHTS))
        .with("weights_from_file", Json::Bool(weights_from_file))
        .with("weights_error", weights_error.map_or(Json::Null, Json::from))
        .with("can_export", Json::Bool(can_export))
        .with("data_source", data_source.into())
        .with("kinds", Json::Arr(kinds_arr))
        .with("all_kind_ranks", all_kind_ranks)
        .with("vanilla", vanilla))
}

fn bad_kinds_file(msg: &str) -> Fail {
    Fail::new(422, &format!("{KINDS_FILE}: {msg}"))
}

fn scan_top_objects(text: &str) -> Hr<Vec<TopRec>> {
    let b: &[u8] = text.as_bytes();
    let start: usize = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let open: usize = skip(b, start);
    if b.get(open) != Some(&b'{') {
        return Err(bad_kinds_file("top level is not an object"));
    }
    let mut out: Vec<TopRec> = Vec::new();
    let mut seen: HS<String> = HS::new();
    let mut i: usize = skip(b, open + 1);
    let close: usize = loop {
        if out.is_empty() && b.get(i) == Some(&b'}') {
            break i;
        }
        if b.get(i) != Some(&b'"') {
            return Err(bad_kinds_file(&format!("byte {i} starts no key")));
        }
        let ke: usize = string_end(b, i).ok_or_else(|| bad_kinds_file(&format!("unterminated key at byte {i}")))?;
        let kj: Json = json::parse_with(text.get(i..ke).unwrap_or(""), &BIG).map_err(|e| bad_kinds_file(&e.to_string()))?;
        let id: String = kj.as_str().ok_or_else(|| bad_kinds_file("key is not a string"))?.to_string();
        if !seen.insert(id.clone()) {
            return Err(bad_kinds_file(&format!("duplicate key {id}")));
        }
        i = skip(b, ke);
        if b.get(i) != Some(&b':') {
            return Err(bad_kinds_file(&format!("expected : after key at byte {i}")));
        }
        i = skip(b, i + 1);
        if b.get(i) != Some(&b'{') {
            return Err(bad_kinds_file(&format!("kind {id} is not an object")));
        }
        let end: usize = close_of(b, i).ok_or_else(|| bad_kinds_file(&format!("kind {id} object never ends")))?;
        out.push(TopRec { id, at: i, end });
        i = skip(b, end);
        match b.get(i) {
            Some(b',') => i = skip(b, i + 1),
            Some(b'}') => break i,
            _ => return Err(bad_kinds_file(&format!("byte {i} is neither , nor }}"))),
        }
    };
    if skip(b, close + 1) != b.len() {
        return Err(bad_kinds_file("trailing data after closing }"));
    }
    Ok(out)
}

fn scan_obj_fields(text: &str, at: usize, end: usize) -> Hr<Vec<ObjField>> {
    let b: &[u8] = text.as_bytes();
    let mut out: Vec<ObjField> = Vec::new();
    let mut i: usize = skip(b, at + 1);
    loop {
        if i >= end || b.get(i) == Some(&b'}') {
            break;
        }
        if b.get(i) != Some(&b'"') {
            return Err(bad_kinds_file(&format!("byte {i} starts no field key")));
        }
        let key_at: usize = i;
        let ke: usize = string_end(b, i).ok_or_else(|| bad_kinds_file(&format!("unterminated field key at byte {i}")))?;
        let kj: Json = json::parse_with(text.get(i..ke).unwrap_or(""), &BIG).map_err(|e| bad_kinds_file(&e.to_string()))?;
        let key: String = kj.as_str().ok_or_else(|| bad_kinds_file("field key is not a string"))?.to_string();
        i = skip(b, ke);
        if b.get(i) != Some(&b':') {
            return Err(bad_kinds_file(&format!("expected : at byte {i}")));
        }
        let val_start: usize = skip(b, i + 1);
        let val_end: usize = match b.get(val_start) {
            Some(b'{') | Some(b'[') => close_of(b, val_start).ok_or_else(|| bad_kinds_file(&format!("unterminated value at byte {val_start}")))?,
            Some(b'"') => string_end(b, val_start).ok_or_else(|| bad_kinds_file(&format!("unterminated string at byte {val_start}")))?,
            Some(_) => {
                let mut j: usize = val_start;
                while j < end && !matches!(b[j], b',' | b'}') && !b[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j == val_start {
                    return Err(bad_kinds_file(&format!("missing value at byte {val_start}")));
                }
                j
            }
            None => return Err(bad_kinds_file("unexpected end of object")),
        };
        i = skip(b, val_end);
        let comma: Option<usize> = match b.get(i) {
            Some(b',') => {
                let c: usize = i;
                i = skip(b, i + 1);
                Some(c)
            }
            Some(b'}') => None,
            _ => return Err(bad_kinds_file(&format!("expected , or }} at byte {i}"))),
        };
        out.push(ObjField { key, key_at, val_start, val_end, comma });
    }
    Ok(out)
}

fn line_indent(text: &str, rec_start: usize, pos: usize) -> Option<String> {
    let prefix: &str = text.get(rec_start..pos)?;
    let nl_rel: usize = prefix.rfind('\n')?;
    let line_start: usize = rec_start + nl_rel + 1;
    let slice: &str = text.get(line_start..pos)?;
    slice.chars().all(|c| c == ' ' || c == '\t').then(|| slice.to_string())
}

fn rec_indent(text: &str, at: usize) -> String {
    let line_start: usize = text[..at].rfind('\n').map_or(0, |i| i + 1);
    text[line_start..at].chars().take_while(|c| *c == ' ' || *c == '\t').collect()
}

fn insert_rank_in_record(text: &str, rec: &TopRec, fields: &[ObjField], new_rank: i64, nl: &str) -> Hr<Splice> {
    let slice: &str = text.get(rec.at..rec.end).unwrap_or("");
    if !slice.contains('\n') {
        let parsed: Json = json::parse_with(slice, &BIG).map_err(|e| bad_kinds_file(&e.to_string()))?;
        let Json::Obj(pairs) = parsed else {
            return Err(bad_kinds_file(&format!("kind {} is not an object", rec.id)));
        };
        let mut next: Vec<(String, Json)> = Vec::with_capacity(pairs.len() + 1);
        let mut placed: bool = false;
        for (k, v) in pairs {
            let is_name: bool = k == "name";
            next.push((k, v));
            if is_name {
                next.push(("rank".to_string(), Json::Int(new_rank)));
                placed = true;
            }
        }
        if !placed {
            next.push(("rank".to_string(), Json::Int(new_rank)));
        }
        return Ok(Splice { start: rec.at, end: rec.end, text: record_text(&Json::Obj(next), nl) });
    }
    if fields.is_empty() {
        let ind: String = rec_indent(text, rec.at);
        return Ok(Splice { start: rec.at, end: rec.end, text: format!("{{{nl}{ind} \"rank\": {new_rank}{nl}{ind}}}") });
    }
    let anchor: &ObjField = fields.iter().find(|f| f.key == "name").or_else(|| fields.last()).ok_or_else(|| bad_kinds_file("empty fields"))?;
    let fallback_ind: String = format!("{} ", rec_indent(text, rec.at));
    let field_ind: String = line_indent(text, rec.at, anchor.key_at)
        .or_else(|| fields.iter().find_map(|f| line_indent(text, rec.at, f.key_at)))
        .unwrap_or(fallback_ind);
    match anchor.comma {
        Some(c) => Ok(Splice { start: c + 1, end: c + 1, text: format!("{nl}{field_ind}\"rank\": {new_rank},") }),
        None => Ok(Splice { start: anchor.val_end, end: anchor.val_end, text: format!(",{nl}{field_ind}\"rank\": {new_rank}") }),
    }
}

fn plan_rank_edits(text: &str, ranks: &[(String, i64)]) -> Hr<(Option<String>, Vec<(String, i64)>)> {
    let top: Vec<TopRec> = scan_top_objects(text)?;
    let by_id: HM<&str, &TopRec> = top.iter().map(|r| (r.id.as_str(), r)).collect();
    let nl: &str = if text.as_bytes().windows(2).any(|w| w == b"\r\n") { "\r\n" } else { "\n" };
    let mut splices: Vec<Splice> = Vec::new();
    let mut updated: Vec<(String, i64)> = Vec::new();
    for (id, new_rank) in ranks {
        let rec: &TopRec = by_id.get(id.as_str()).copied().ok_or_else(|| Fail::bad(&format!("unknown enemy kind: {id}")))?;
        let fields: Vec<ObjField> = scan_obj_fields(text, rec.at, rec.end)?;
        if let Some(rf) = fields.iter().find(|f| f.key == "rank") {
            let cur_j: Json = json::parse_with(text.get(rf.val_start..rf.val_end).unwrap_or(""), &BIG).map_err(|e| bad_kinds_file(&e.to_string()))?;
            if cur_j.as_i64() == Some(*new_rank) {
                continue;
            }
            splices.push(Splice { start: rf.val_start, end: rf.val_end, text: new_rank.to_string() });
            updated.push((id.clone(), *new_rank));
        } else {
            splices.push(insert_rank_in_record(text, rec, &fields, *new_rank, nl)?);
            updated.push((id.clone(), *new_rank));
        }
    }
    if splices.is_empty() {
        return Ok((None, Vec::new()));
    }
    splices.sort_by(|a, b| b.start.cmp(&a.start));
    let mut out: String = text.to_string();
    for sp in splices {
        out.replace_range(sp.start..sp.end, &sp.text);
    }
    if !out.ends_with('\n') {
        out.push_str(nl);
    }
    let check: Json = json::parse_with(&out, &BIG).map_err(|e| Fail::new(500, &format!("refused to save {KINDS_FILE}: {e}")))?;
    for (id, want) in &updated {
        if check.get(id).and_then(|r| r.get("rank")).and_then(Json::as_i64) != Some(*want) {
            return Err(Fail::new(500, &format!("refused to save {KINDS_FILE}: {id} rank read back wrong")));
        }
    }
    Ok((Some(out), updated))
}

fn parse_ranks(body: &Json) -> Hr<Vec<(String, i64)>> {
    let Some(v) = body.get("ranks") else {
        return Ok(Vec::new());
    };
    if matches!(v, Json::Null) {
        return Ok(Vec::new());
    }
    let entries: &[(String, Json)] = v.as_obj().ok_or_else(|| Fail::bad("ranks must be an object"))?;
    let mut out: Vec<(String, i64)> = Vec::with_capacity(entries.len());
    let mut seen: HS<String> = HS::with_capacity(entries.len());
    for (k, rv) in entries {
        if !seen.insert(k.clone()) {
            return Err(Fail::bad(&format!("duplicate rank key: {k}")));
        }
        let n: i64 = rv.as_i64().ok_or_else(|| Fail::bad(&format!("rank for {k} must be an integer")))?;
        if !(i64::from(RANK_MIN)..=i64::from(RANK_MAX)).contains(&n) {
            return Err(Fail::bad(&format!("rank for {k} must be from {RANK_MIN} to {RANK_MAX}")));
        }
        out.push((k.clone(), n));
    }
    Ok(out)
}

fn stage_temp(p: &P, text: &str) -> Hr<PB> {
    let name: String = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let seq: u64 = SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp: PB = p.with_file_name(format!(".{name}.{}.{seq}.tmp", std::process::id()));
    fs::write(&tmp, text.as_bytes()).map_err(|e| Fail::new(500, &format!("failed to write {}: {e}", p.display())))?;
    Ok(tmp)
}

fn rename_temp(tmp: &P, p: &P) -> Hr<()> {
    if let Err(e) = fs::rename(tmp, p) {
        let _ = fs::remove_file(tmp);
        return Err(Fail::new(500, &format!("failed to save {}: {e}", p.display())));
    }
    Ok(())
}

#[cfg(test)]
pub fn save(modkit: Option<&P>, body: &Json) -> Hr<Json> {
    save_with(modkit, body, rename_temp)
}

#[cfg(test)]
fn save_with<F: FnMut(&P, &P) -> Hr<()>>(modkit: Option<&P>, body: &Json, rename: F) -> Hr<Json> {
    let data: Option<PB> = modkit.map(|mk| mk.join("data"));
    save_dir_with(data.as_deref(), body, rename)
}

pub fn save_dir(data_dir: Option<&P>, body: &Json) -> Hr<Json> {
    save_dir_with(data_dir, body, rename_temp)
}

fn save_dir_with<F: FnMut(&P, &P) -> Hr<()>>(data_dir: Option<&P>, body: &Json, mut rename: F) -> Hr<Json> {
    let data: &P = data_dir.ok_or_else(|| Fail::new(404, "no data folder is open for enemy difficulty"))?;
    let weights_j: &Json = body.get("weights").ok_or_else(|| Fail::bad("weights is missing"))?;
    let weights: [[u64; 10]; 4] = parse_weights_json(weights_j)?;
    let ranks: Vec<(String, i64)> = parse_ranks(body)?;
    let _g: std::sync::MutexGuard<'static, ()> = crate::data_lock::hold();
    let kinds_path: PB = data.join(KINDS_FILE);
    let (new_kinds, updated): (Option<String>, Vec<(String, i64)>) = if ranks.is_empty() {
        (None, Vec::new())
    } else {
        let kinds_text: String = fs::read_to_string(&kinds_path).map_err(|e| Fail::new(422, &format!("{KINDS_FILE}: {e}")))?;
        plan_rank_edits(&kinds_text, &ranks)?
    };
    if !data.is_dir() {
        fs::create_dir_all(data).map_err(|e| Fail::new(500, &format!("failed to create {}: {e}", data.display())))?;
    }
    let weights_path: PB = data.join(WEIGHTS_FILE);
    let prev_weights: Option<String> = match fs::read_to_string(&weights_path) {
        Ok(s) => Some(s),
        Err(e) if e.kind() == IK::NotFound => None,
        Err(e) => return Err(Fail::new(500, &format!("failed to read {}: {e}", weights_path.display()))),
    };
    let w_tmp: PB = stage_temp(&weights_path, &format_weights_file(&weights))?;
    let k_tmp: Option<PB> = match new_kinds.as_deref() {
        Some(text) => match stage_temp(&kinds_path, text) {
            Ok(t) => Some(t),
            Err(e) => {
                let _ = fs::remove_file(&w_tmp);
                return Err(e);
            }
        },
        None => None,
    };
    if let Err(e) = rename(&w_tmp, &weights_path) {
        if let Some(t) = k_tmp {
            let _ = fs::remove_file(t);
        }
        return Err(e);
    }
    if let Some(t) = k_tmp
        && let Err(e) = rename(&t, &kinds_path)
    {
        let rolled_back: Result<(), String> = match prev_weights {
            Some(prev) => stage_temp(&weights_path, &prev)
                .and_then(|rt| rename(&rt, &weights_path))
                .map_err(|f| f.msg),
            None => fs::remove_file(&weights_path).map_err(|re| re.to_string()),
        };
        if let Err(rb_err) = rolled_back {
            return Err(Fail::new(500, &format!("{WEIGHTS_FILE} was saved but {} failed and rollback failed ({rb_err})", e.msg)));
        }
        return Err(e);
    }
    let mut updated_j: Json = Json::obj();
    for (id, rank) in updated {
        updated_j.put(&id, Json::Int(rank));
    }
    Ok(Json::obj()
        .with("ok", true.into())
        .with("weights_path", gs::shown(&weights_path).into())
        .with("weights", weights_to_json(&weights))
        .with("updated_ranks", updated_j))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_modkit(tag: &str) -> PB {
        let seq: u64 = SEQ.fetch_add(1, Ordering::Relaxed);
        let d: PB = std::env::temp_dir().join(format!("ootrr-diff-{tag}-{}-{seq}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("data")).unwrap();
        d
    }

    fn seed_fixture(mk: &P, kinds_text: &str, placements_text: &str, goal_rules_text: Option<&str>) {
        let d: PB = mk.join("data");
        fs::write(d.join(KINDS_FILE), kinds_text).unwrap();
        fs::write(d.join(PLACEMENTS_FILE), placements_text).unwrap();
        if let Some(gr) = goal_rules_text {
            fs::write(d.join(GOAL_RULES_FILE), gr).unwrap();
        }
    }

    fn real_modkit_dir() -> Option<PB> {
        let manifest: PB = PB::from(env!("CARGO_MANIFEST_DIR"));
        manifest.ancestors().find_map(|a| {
            let mk: PB = a.join("modkit");
            (mk.join("data").join(PLACEMENTS_FILE).is_file() && mk.join("data").join(KINDS_FILE).is_file()).then_some(mk)
        })
    }

    #[test]
    fn load_and_save_require_longshot_mod() {
        let err_load: Error = load(None).unwrap_err();
        assert!(matches!(err_load, Error::Format("no data folder is open for enemy difficulty")), "{err_load}");
        let err_dir_load: Error = load_dir(None, false, "data_dir").unwrap_err();
        assert!(matches!(err_dir_load, Error::Format("no data folder is open for enemy difficulty")), "{err_dir_load}");
        let body: Json = Json::obj().with("weights", weights_to_json(&DEFAULT_WEIGHTS));
        let err_save: Fail = save(None, &body).unwrap_err();
        assert_eq!(err_save.status, 404);
        assert_eq!(err_save.msg, "no data folder is open for enemy difficulty");
        let err_dir_save: Fail = save_dir(None, &body).unwrap_err();
        assert_eq!(err_dir_save.status, 404);
        assert_eq!(err_dir_save.msg, "no data folder is open for enemy difficulty");
    }

    #[test]
    fn load_dir_and_save_dir_work_directly_on_data_dir_without_goal_rules() {
        let seq: u64 = SEQ.fetch_add(1, Ordering::Relaxed);
        let dd: PB = std::env::temp_dir().join(format!("ootrr-diff-datadir-{}-{seq}", std::process::id()));
        let _ = fs::remove_dir_all(&dd);
        fs::create_dir_all(&dd).unwrap();
        let kinds_text: &str = concat!(
            "{\n",
            " \"Enemy_Keese\": {\n",
            "  \"name\": \"Keese\",\n",
            "  \"rank\": 1,\n",
            "  \"source\": \"vanilla\",\n",
            "  \"anchors\": [\"air\"],\n",
            "  \"can_be_placed\": true,\n",
            "  \"notes\": {\"keep\": true}\n",
            " },\n",
            " \"Enemy_Stalfos\": {\n",
            "  \"name\": \"Stalfos\",\n",
            "  \"rank\": 6,\n",
            "  \"source\": \"vanilla\",\n",
            "  \"anchors\": [\"floor\"],\n",
            "  \"can_be_randomly_placed\": true,\n",
            "  \"can_be_hand_placed\": true\n",
            " },\n",
            " \"Enemy_HandOnly\": {\n",
            "  \"name\": \"Hand Only\",\n",
            "  \"rank\": 9,\n",
            "  \"source\": \"custom\",\n",
            "  \"anchors\": [\"floor\"],\n",
            "  \"can_be_randomly_placed\": false,\n",
            "  \"can_be_hand_placed\": true\n",
            " }\n",
            "}\n",
        );
        let places_text: &str = concat!(
            "[\n",
            " {\"id\":\"v1\",\"source\":\"vanilla\",\"scope\":\"enemy\",\"kind\":\"Enemy_Keese\",\"can_be_swapped\":true},\n",
            " {\"id\":\"v2\",\"source\":\"vanilla\",\"scope\":\"enemy\",\"kind\":\"Enemy_Stalfos\",\"can_be_swapped\":false,\"cannot_be_swapped_reason\":\"untested\"},\n",
            " {\"id\":\"v3\",\"source\":\"vanilla\",\"scope\":\"enemy\",\"kind\":\"Enemy_Keese\",\"can_be_swapped\":false,\"cannot_be_swapped_reason\":\"needs fixing: room\"},\n",
            " {\"id\":\"v4\",\"source\":\"vanilla\",\"scope\":\"enemy\",\"kind\":\"Enemy_Keese\",\"can_be_swapped\":false,\"cannot_be_swapped_reason\":\"story fight\"},\n",
            " {\"id\":\"v5\",\"source\":\"vanilla\",\"scope\":\"boss\",\"kind\":\"Enemy_Stalfos\",\"can_be_swapped\":false}\n",
            "]\n",
        );
        fs::write(dd.join(KINDS_FILE), kinds_text).unwrap();
        fs::write(dd.join(PLACEMENTS_FILE), places_text).unwrap();

        let loaded: Json = load_dir(Some(&dd), false, "data_dir").unwrap();
        assert_eq!(loaded.get("can_export"), Some(&Json::Bool(false)));
        assert_eq!(loaded.get("data_source").and_then(Json::as_str), Some("data_dir"));
        assert_eq!(loaded.get("weights_from_file"), Some(&Json::Bool(false)));
        let loaded_kinds: &[Json] = loaded.get("kinds").and_then(Json::as_arr).unwrap();
        assert_eq!(loaded_kinds.len(), 2);
        assert!(loaded_kinds.iter().all(|k| k.get("id").and_then(Json::as_str) != Some("Enemy_HandOnly")));
        let in_goal: &Json = loaded.get("vanilla").and_then(|v| v.get("in_goal")).unwrap();
        assert_eq!(in_goal.get("spots").and_then(Json::as_i64), Some(3));
        assert_eq!(in_goal.get("total").and_then(Json::as_i64), Some(8));
        let swappable: &Json = loaded.get("vanilla").and_then(|v| v.get("swappable")).unwrap();
        assert_eq!(swappable.get("spots").and_then(Json::as_i64), Some(1));
        let excluded: &Json = loaded.get("vanilla").and_then(|v| v.get("excluded")).unwrap();
        assert_eq!(excluded.get("boss").and_then(Json::as_i64), Some(1));
        assert_eq!(excluded.get("named_exception").and_then(Json::as_i64), Some(1));

        let mut w: [[u64; 10]; 4] = DEFAULT_WEIGHTS;
        w[0][0] = 55;
        let body: Json = Json::obj()
            .with("weights", weights_to_json(&w))
            .with("ranks", Json::obj().with("Enemy_Keese", Json::Int(2)).with("Enemy_Stalfos", Json::Int(6)));
        let saved: Json = save_dir(Some(&dd), &body).unwrap();
        assert_eq!(saved.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(saved.get("updated_ranks"), Some(&Json::obj().with("Enemy_Keese", Json::Int(2))));
        assert!(!dd.join("data").exists());
        assert!(dd.join(WEIGHTS_FILE).is_file());

        let reloaded: Json = load_dir(Some(&dd), false, "data_dir").unwrap();
        assert_eq!(reloaded.get("can_export"), Some(&Json::Bool(false)));
        assert_eq!(reloaded.get("data_source").and_then(Json::as_str), Some("data_dir"));
        assert_eq!(reloaded.get("weights_from_file"), Some(&Json::Bool(true)));
        assert_eq!(reloaded.get("weights").and_then(|x| x.get("very_easy")).and_then(|r| r.get("1")).and_then(Json::as_i64), Some(55));
        assert_eq!(reloaded.get("vanilla").and_then(|v| v.get("in_goal")).and_then(|g| g.get("total")).and_then(Json::as_i64), Some(10));
        let kinds_disk: String = fs::read_to_string(dd.join(KINDS_FILE)).unwrap();
        assert!(kinds_disk.contains("\"notes\": {\"keep\": true}"));
        fs::remove_dir_all(&dd).unwrap();
    }

    #[test]
    fn load_falls_back_to_canonical_defaults_and_computes_both_vanilla_pools() {
        let mk: PB = temp_modkit("fixture");
        let kinds_text: &str = concat!(
            "{\n",
            " \"Enemy_Keese\": {\n",
            "  \"name\": \"Keese\",\n",
            "  \"rank\": 1,\n",
            "  \"source\": \"vanilla\",\n",
            "  \"anchors\": [\"air\"],\n",
            "  \"max_per_room\": 20,\n",
            "  \"can_be_placed\": true\n",
            " },\n",
            " \"Enemy_C_DarkLink\": {\n",
            "  \"name\": \"Custom Dark Link\",\n",
            "  \"rank\": 10,\n",
            "  \"source\": \"custom\",\n",
            "  \"anchors\": [\"floor\"],\n",
            "  \"max_placed\": 3,\n",
            "  \"can_be_placed\": true\n",
            " },\n",
            " \"Enemy_ReDead_AlwaysRespawn\": {\n",
            "  \"name\": \"ReDead (Respawn)\",\n",
            "  \"source\": \"vanilla\",\n",
            "  \"anchors\": [\"floor\"],\n",
            "  \"can_be_placed\": false\n",
            " },\n",
            " \"Enemy_Stalfos\": {\n",
            "  \"name\": \"Stalfos\",\n",
            "  \"rank\": 6,\n",
            "  \"source\": \"vanilla\",\n",
            "  \"anchors\": [\"floor\"],\n",
            "  \"can_be_randomly_placed\": true,\n",
            "  \"can_be_hand_placed\": true\n",
            " },\n",
            " \"Enemy_HandOnly\": {\n",
            "  \"name\": \"Hand Only\",\n",
            "  \"rank\": 9,\n",
            "  \"source\": \"custom\",\n",
            "  \"anchors\": [\"floor\"],\n",
            "  \"can_be_randomly_placed\": false,\n",
            "  \"can_be_hand_placed\": true\n",
            " }\n",
            "}\n",
        );
        let placements_text: &str = concat!(
            "[\n",
            " {\"id\":\"v1\",\"source\":\"vanilla\",\"scope\":\"enemy\",\"kind\":\"Enemy_Keese\",\"can_be_swapped\":true},\n",
            " {\"id\":\"v2\",\"source\":\"vanilla\",\"scope\":\"enemy\",\"kind\":\"Enemy_Stalfos\",\"can_be_swapped\":true},\n",
            " {\"id\":\"v3\",\"source\":\"vanilla\",\"scope\":\"enemy\",\"kind\":\"Enemy_ReDead_AlwaysRespawn\",\"can_be_swapped\":false,\"cannot_be_swapped_reason\":\"untested\"},\n",
            " {\"id\":\"v4\",\"source\":\"vanilla\",\"scope\":\"enemy\",\"kind\":\"Enemy_Stalfos\",\"can_be_swapped\":false,\"cannot_be_swapped_reason\":\"needs fixing: room\"},\n",
            " {\"id\":\"v5\",\"source\":\"vanilla\",\"scope\":\"enemy\",\"kind\":\"Enemy_Keese\",\"can_be_swapped\":false,\"cannot_be_swapped_reason\":\"story fight\"},\n",
            " {\"id\":\"v6\",\"source\":\"vanilla\",\"scope\":\"boss\",\"kind\":\"Enemy_Stalfos\",\"can_be_swapped\":false},\n",
            " {\"id\":\"e1\",\"source\":\"extra\",\"scope\":\"enemy\",\"kind\":\"Enemy_Keese\",\"can_be_swapped\":true}\n",
            "]\n",
        );
        let gr_text: String = concat!(
            "{\n",
            " \"fixing_prefix\": \"needs fixing: \",\n",
            " \"tables\": {\n",
            "  \"placements\": {\n",
            "   \"goal_rules\": [\n",
            "    {\n",
            "     \"if\": {\n",
            "      \"all\": [\n",
            "       {\"field\": \"scope\", \"eq\": \"enemy\"},\n",
            "       {\"any\": [\n",
            "        {\"field\": \"can_be_swapped\", \"eq\": true},\n",
            "        {\"field\": \"cannot_be_swapped_reason\", \"eq\": \"untested\"},\n",
            "        {\"field\": \"cannot_be_swapped_reason\", \"starts_with\": \"needs fixing: \"}\n",
            "       ]}\n",
            "      ]\n",
            "     },\n",
            "     \"goal\": true\n",
            "    }\n",
            "   ],\n",
            "   \"goal_default\": {\"goal\": false}\n",
            "  }\n",
            " }\n",
            "}\n",
        )
        .to_string();
        seed_fixture(&mk, kinds_text, placements_text, Some(&gr_text));
        let res: Json = load(Some(&mk)).unwrap();
        assert_eq!(res.get("can_export"), Some(&Json::Bool(true)));
        assert_eq!(res.get("data_source").and_then(Json::as_str), Some("modkit"));
        assert_eq!(res.get("weights_from_file"), Some(&Json::Bool(false)));
        assert_eq!(res.get("weights"), Some(&weights_to_json(&DEFAULT_WEIGHTS)));

        let kinds: &[Json] = res.get("kinds").and_then(Json::as_arr).unwrap();
        assert_eq!(kinds.len(), 3);
        assert_eq!(kinds[0].get("id").and_then(Json::as_str), Some("Enemy_Keese"));
        assert_eq!(kinds[0].get("cap").and_then(Json::as_i64), Some(20));
        assert_eq!(kinds[2].get("id").and_then(Json::as_str), Some("Enemy_C_DarkLink"));
        assert_eq!(kinds[2].get("cap").and_then(Json::as_i64), Some(3));
        assert_eq!(kinds[2].get("source").and_then(Json::as_str), Some("custom"));

        let in_goal: &Json = res.get("vanilla").and_then(|v| v.get("in_goal")).unwrap();
        assert_eq!(in_goal.get("spots").and_then(Json::as_i64), Some(4));
        assert_eq!(in_goal.get("total").and_then(Json::as_i64), Some(18));
        assert_eq!(in_goal.get("mean").and_then(Json::as_f64), Some(4.5));
        assert_eq!(in_goal.get("r6_10").and_then(Json::as_i64), Some(2));
        assert_eq!(in_goal.get("vanilla_spots"), Some(&Json::Arr(vec![1, 0, 0, 0, 1, 2, 0, 0, 0, 0].into_iter().map(Json::Int).collect())));
        assert_eq!(in_goal.get("kinds_at_rank"), Some(&Json::Arr(vec![1, 0, 0, 0, 0, 1, 0, 0, 0, 1].into_iter().map(Json::Int).collect())));
        assert_eq!(in_goal.get("by_kind").and_then(|b| b.get("Enemy_ReDead_AlwaysRespawn")).and_then(Json::as_i64), Some(1));

        let swap: &Json = res.get("vanilla").and_then(|v| v.get("swappable")).unwrap();
        assert_eq!(swap.get("spots").and_then(Json::as_i64), Some(2));
        assert_eq!(swap.get("total").and_then(Json::as_i64), Some(7));
        assert_eq!(swap.get("r6_10").and_then(Json::as_i64), Some(1));

        let excl: &Json = res.get("vanilla").and_then(|v| v.get("excluded")).unwrap();
        assert_eq!(excl.get("boss").and_then(Json::as_i64), Some(1));
        assert_eq!(excl.get("named_exception").and_then(Json::as_i64), Some(1));
        fs::remove_dir_all(&mk).unwrap();
    }

    #[test]
    fn load_matches_real_modkit_baseline_counts_when_present() {
        let Some(mk): Option<PB> = real_modkit_dir() else {
            return;
        };
        let res: Json = load(Some(&mk)).unwrap();
        let loaded_w: &Json = res.get("weights").unwrap();
        assert!(parse_weights_json(loaded_w).is_ok());

        let in_goal: &Json = res.get("vanilla").and_then(|v| v.get("in_goal")).unwrap();
        let spots: i64 = in_goal.get("spots").and_then(Json::as_i64).unwrap();
        let total: i64 = in_goal.get("total").and_then(Json::as_i64).unwrap();
        let mean: f64 = in_goal.get("mean").and_then(Json::as_f64).unwrap();
        let r6_10: i64 = in_goal.get("r6_10").and_then(Json::as_i64).unwrap();
        let vspots: &[Json] = in_goal.get("vanilla_spots").and_then(Json::as_arr).unwrap();
        assert!(spots > 0);
        assert_eq!(vspots.len(), 10);
        assert_eq!(vspots.iter().filter_map(Json::as_i64).sum::<i64>(), spots);
        let ranked_sum: i64 = vspots.iter().enumerate().map(|(i, n)| (i as i64 + 1) * n.as_i64().unwrap()).sum();
        assert_eq!(ranked_sum, total);
        assert!((mean - total as f64 / spots as f64).abs() < 1e-9);
        assert_eq!(vspots[5..].iter().filter_map(Json::as_i64).sum::<i64>(), r6_10);

        let kar: &[Json] = in_goal.get("kinds_at_rank").and_then(Json::as_arr).unwrap();
        let kinds: &[Json] = res.get("kinds").and_then(Json::as_arr).unwrap();
        assert_eq!(kar.len(), 10);
        assert_eq!(kar.iter().filter_map(Json::as_i64).sum::<i64>(), kinds.len() as i64);
        assert!(!kinds.is_empty());

        let swap: &Json = res.get("vanilla").and_then(|v| v.get("swappable")).unwrap();
        let swap_spots: i64 = swap.get("spots").and_then(Json::as_i64).unwrap();
        assert!(swap_spots > 0 && swap_spots <= spots);
    }

    #[test]
    fn load_falls_back_to_defaults_with_weights_error_when_weights_file_is_corrupt() {
        let mk: PB = temp_modkit("corrupt-weights");
        let kinds_text: &str = "{\n \"Enemy_Keese\": {\n  \"name\": \"Keese\",\n  \"rank\": 1,\n  \"can_be_placed\": true\n }\n}\n";
        seed_fixture(&mk, kinds_text, "[]\n", None);
        fs::write(mk.join("data").join(WEIGHTS_FILE), "{not valid json").unwrap();
        let bad_json: Json = load(Some(&mk)).unwrap();
        assert_eq!(bad_json.get("weights"), Some(&weights_to_json(&DEFAULT_WEIGHTS)));
        assert_eq!(bad_json.get("weights_from_file"), Some(&Json::Bool(false)));
        assert!(bad_json.get("weights_error").and_then(Json::as_str).is_some_and(|m| m.contains(WEIGHTS_FILE)));

        fs::write(mk.join("data").join(WEIGHTS_FILE), "{\"very_easy\":{\"1\":1}}\n").unwrap();
        let bad_schema: Json = load(Some(&mk)).unwrap();
        assert_eq!(bad_schema.get("weights"), Some(&weights_to_json(&DEFAULT_WEIGHTS)));
        assert_eq!(bad_schema.get("weights_from_file"), Some(&Json::Bool(false)));
        assert!(bad_schema.get("weights_error").and_then(Json::as_str).is_some_and(|m| m.contains(WEIGHTS_FILE)));
        fs::remove_dir_all(&mk).unwrap();
    }

    #[test]
    fn save_writes_weights_and_updates_changed_ranks_preserving_notes_and_newlines() {
        for nl in ["\n", "\r\n"] {
            let mk: PB = temp_modkit(if nl == "\r\n" { "crlf" } else { "lf" });
            let rec_keep: String = format!(
                " \"Enemy_Keep\": {{{nl}  \"name\": \"Keep\",{nl}  \"rank\": 2,{nl}  \"can_be_placed\": true,{nl}  \"notes\": {{{nl}   \"why\": \"untouched\"{nl}  }}{nl} }}"
            );
            let rec_edit: String = format!(
                " \"Enemy_Edit\": {{{nl}  \"name\": \"Edit\",{nl}  \"rank\": 4,{nl}  \"can_be_placed\": true,{nl}  \"notes\": {{{nl}   \"basis\": \"seen\",{nl}   \"extra\": [1, 2]{nl}  }}{nl} }}"
            );
            let rec_unranked: String = format!(
                " \"Enemy_Unranked\": {{{nl}  \"name\": \"Unranked\",{nl}  \"can_be_placed\": true,{nl}  \"notes\": {{{nl}   \"tag\": \"kept\"{nl}  }}{nl} }}"
            );
            let kinds_text: String = format!("{{{nl}{rec_keep},{nl}{rec_edit},{nl}{rec_unranked}{nl}}}{nl}");
            seed_fixture(&mk, &kinds_text, "[]\n", None);

            let mut w: [[u64; 10]; 4] = DEFAULT_WEIGHTS;
            w[0][0] = 40;
            let body: Json = Json::obj()
                .with("weights", weights_to_json(&w))
                .with(
                    "ranks",
                    Json::obj()
                        .with("Enemy_Keep", Json::Int(2))
                        .with("Enemy_Edit", Json::Int(8))
                        .with("Enemy_Unranked", Json::Int(3)),
                );
            let res: Json = save(Some(&mk), &body).unwrap();
            assert_eq!(res.get("ok"), Some(&Json::Bool(true)));
            assert_eq!(res.get("weights"), Some(&weights_to_json(&w)));
            let upd: &Json = res.get("updated_ranks").unwrap();
            assert!(upd.get("Enemy_Keep").is_none());
            assert_eq!(upd.get("Enemy_Edit").and_then(Json::as_i64), Some(8));
            assert_eq!(upd.get("Enemy_Unranked").and_then(Json::as_i64), Some(3));

            let weights_disk: String = fs::read_to_string(mk.join("data").join(WEIGHTS_FILE)).unwrap();
            assert_eq!(weights_disk, format_weights_file(&w));
            assert!(!weights_disk.contains("\r\n"));
            assert!(weights_disk.ends_with('\n'));
            assert_eq!(weights_disk.lines().count(), 6);

            let kinds_disk: String = fs::read_to_string(mk.join("data").join(KINDS_FILE)).unwrap();
            assert!(kinds_disk.contains(&rec_keep));
            assert!(kinds_disk.contains(&format!("  \"rank\": 8,{nl}  \"can_be_placed\": true,{nl}  \"notes\": {{{nl}   \"basis\": \"seen\",{nl}   \"extra\": [1, 2]{nl}  }}")));
            assert!(kinds_disk.contains(&format!("  \"name\": \"Unranked\",{nl}  \"rank\": 3,{nl}  \"can_be_placed\": true,{nl}  \"notes\": {{{nl}   \"tag\": \"kept\"{nl}  }}")));
            assert!(kinds_disk.ends_with(nl));
            if nl == "\n" {
                assert!(!kinds_disk.contains("\r\n"));
            }
            let parsed_kinds: Json = json::parse(&kinds_disk).unwrap();
            let edit_keys: Vec<&str> = parsed_kinds.get("Enemy_Edit").and_then(Json::as_obj).unwrap().iter().map(|(k, _)| k.as_str()).collect();
            assert_eq!(edit_keys, vec!["name", "rank", "can_be_placed", "notes"]);
            let unranked_keys: Vec<&str> = parsed_kinds.get("Enemy_Unranked").and_then(Json::as_obj).unwrap().iter().map(|(k, _)| k.as_str()).collect();
            assert_eq!(unranked_keys, vec!["name", "rank", "can_be_placed", "notes"]);
            assert!(fs::read_dir(mk.join("data")).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
            fs::remove_dir_all(&mk).unwrap();
        }

        let mk_compact: PB = temp_modkit("compact");
        let compact_kinds: &str = "{\"Enemy_Compact\":{\"name\":\"Compact\",\"can_be_placed\":true,\"notes\":{\"a\":1}}}\n";
        seed_fixture(&mk_compact, compact_kinds, "[]\n", None);
        let body_compact: Json = Json::obj()
            .with("weights", weights_to_json(&DEFAULT_WEIGHTS))
            .with("ranks", Json::obj().with("Enemy_Compact", Json::Int(6)));
        let res_compact: Json = save(Some(&mk_compact), &body_compact).unwrap();
        assert_eq!(res_compact.get("updated_ranks"), Some(&Json::obj().with("Enemy_Compact", Json::Int(6))));
        let compact_disk: String = fs::read_to_string(mk_compact.join("data").join(KINDS_FILE)).unwrap();
        assert!(compact_disk.contains("\n  \"name\": \"Compact\",\n  \"rank\": 6,\n  \"can_be_placed\": true,\n  \"notes\": {\n   \"a\": 1\n  }\n }"));
        let reloaded_compact: Json = load(Some(&mk_compact)).unwrap();
        assert_eq!(reloaded_compact.get("weights_from_file"), Some(&Json::Bool(true)));
        assert_eq!(reloaded_compact.get("kinds").and_then(Json::as_arr).and_then(|a| a[0].get("rank")).and_then(Json::as_i64), Some(6));
        fs::remove_dir_all(&mk_compact).unwrap();
    }

    #[test]
    fn save_rejects_invalid_weights_and_ranks_without_modifying_files() {
        let mk: PB = temp_modkit("invalid");
        let kinds_orig: &str = "{\n \"Enemy_A\": {\n  \"name\": \"A\",\n  \"rank\": 4,\n  \"can_be_placed\": true\n }\n}\n";
        let weights_orig: String = format_weights_file(&DEFAULT_WEIGHTS);
        seed_fixture(&mk, kinds_orig, "[]\n", None);
        fs::write(mk.join("data").join(WEIGHTS_FILE), &weights_orig).unwrap();

        let bad_missing_mode: Json = Json::obj().with("weights", Json::obj().with("very_easy", weights_to_json(&DEFAULT_WEIGHTS).get("very_easy").unwrap().clone()));
        assert_eq!(save(Some(&mk), &bad_missing_mode).unwrap_err().status, 400);

        let mut bad_unknown_mode: Json = weights_to_json(&DEFAULT_WEIGHTS);
        bad_unknown_mode.put("nightmare", bad_unknown_mode.get("very_hard").unwrap().clone());
        assert_eq!(save(Some(&mk), &Json::obj().with("weights", bad_unknown_mode)).unwrap_err().status, 400);

        let mut neg: Json = weights_to_json(&DEFAULT_WEIGHTS);
        let mut neg_row: Json = neg.get("very_easy").unwrap().clone();
        neg_row.put("1", Json::Int(-1));
        neg.put("very_easy", neg_row);
        assert_eq!(save(Some(&mk), &Json::obj().with("weights", neg)).unwrap_err().status, 400);

        let mut zero_row: Json = Json::obj();
        for ri in 1..=10 {
            zero_row.put(&ri.to_string(), Json::Int(0));
        }
        let mut zero_w: Json = weights_to_json(&DEFAULT_WEIGHTS);
        zero_w.put("easy", zero_row);
        assert_eq!(save(Some(&mk), &Json::obj().with("weights", zero_w)).unwrap_err().status, 400);

        let mut float_w: Json = weights_to_json(&DEFAULT_WEIGHTS);
        let mut float_row: Json = float_w.get("hard").unwrap().clone();
        float_row.put("1", Json::Num(1.5));
        float_w.put("hard", float_row);
        assert_eq!(save(Some(&mk), &Json::obj().with("weights", float_w)).unwrap_err().status, 400);

        let mut bad_rk: Json = weights_to_json(&DEFAULT_WEIGHTS);
        let mut bad_rk_row: Json = bad_rk.get("hard").unwrap().clone();
        bad_rk_row.put("11", Json::Int(1));
        bad_rk.put("hard", bad_rk_row);
        assert_eq!(save(Some(&mk), &Json::obj().with("weights", bad_rk)).unwrap_err().status, 400);

        let ok_w: Json = weights_to_json(&DEFAULT_WEIGHTS);
        for bad_ranks in [
            Json::obj().with("Enemy_A", Json::Int(0)),
            Json::obj().with("Enemy_A", Json::Int(11)),
            Json::obj().with("Enemy_A", Json::Num(2.5)),
            Json::obj().with("Enemy_A", Json::Str("5".into())),
            Json::obj().with("Enemy_DoesNotExist", Json::Int(5)),
        ] {
            let body: Json = Json::obj().with("weights", ok_w.clone()).with("ranks", bad_ranks);
            assert_eq!(save(Some(&mk), &body).unwrap_err().status, 400);
        }

        assert_eq!(fs::read_to_string(mk.join("data").join(WEIGHTS_FILE)).unwrap(), weights_orig);
        assert_eq!(fs::read_to_string(mk.join("data").join(KINDS_FILE)).unwrap(), kinds_orig);
        fs::remove_dir_all(&mk).unwrap();
    }

    #[test]
    fn save_rolls_back_weights_if_kinds_rename_fails() {
        let mk: PB = temp_modkit("rollback");
        let kinds_orig: &str = "{\n \"Enemy_A\": {\n  \"name\": \"A\",\n  \"rank\": 4,\n  \"can_be_placed\": true\n }\n}\n";
        let weights_orig: String = format_weights_file(&DEFAULT_WEIGHTS);
        seed_fixture(&mk, kinds_orig, "[]\n", None);
        fs::write(mk.join("data").join(WEIGHTS_FILE), &weights_orig).unwrap();

        let weights_p: PB = mk.join("data").join(WEIGHTS_FILE);
        let kinds_p: PB = mk.join("data").join(KINDS_FILE);
        let mut new_w: [[u64; 10]; 4] = DEFAULT_WEIGHTS;
        new_w[0][0] = 77;
        let body: Json = Json::obj()
            .with("weights", weights_to_json(&new_w))
            .with("ranks", Json::obj().with("Enemy_A", Json::Int(9)));
        let mut kinds_attempts: usize = 0;
        let err: Fail = save_with(Some(&mk), &body, |tmp, dst| {
            if dst == kinds_p {
                kinds_attempts += 1;
                assert_ne!(fs::read_to_string(&weights_p).unwrap(), weights_orig);
                let _ = fs::remove_file(tmp);
                return Err(Fail::new(500, "injected kinds rename failure"));
            }
            rename_temp(tmp, dst)
        })
        .unwrap_err();
        assert_eq!(kinds_attempts, 1);
        assert_eq!(err.status, 500);
        assert_eq!(fs::read_to_string(&weights_p).unwrap(), weights_orig);
        assert_eq!(fs::read_to_string(&kinds_p).unwrap(), kinds_orig);
        fs::remove_dir_all(&mk).unwrap();
    }

    #[test]
    fn a_weights_save_waits_for_the_data_lock() {
        let mk: PB = temp_modkit("lock");
        let dd: PB = mk.join("data");
        let body: Json = Json::obj().with("weights", weights_to_json(&DEFAULT_WEIGHTS));
        let saved: Json = crate::data_lock::waits(move || save_dir(Some(&dd), &body)).unwrap();
        assert_eq!(saved.get("ok"), Some(&Json::Bool(true)));
        assert!(mk.join("data").join(WEIGHTS_FILE).is_file());
        fs::remove_dir_all(&mk).unwrap();
    }
}
