use std::collections::BTreeMap as BM;
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use ootrr_core::error::{Error as E, Res};
use ootrr_core::json::Json;
use ootrr_core::logic_json;
use ootrr_core::rule_ast::parse_rule;

use crate::words::one_line;

#[derive(Clone, Debug)]
pub struct RegionRef {
    pub name: String,
    pub file: String,
    pub scene: String,
    pub dungeon: String,
}

#[derive(Clone, Debug)]
pub struct LocHit {
    pub file: String,
    pub region: String,
    pub rule: String,
}

#[derive(Clone, Debug)]
pub struct PreparedWrite {
    pub path: PB,
    pub rel: String,
    pub text: String,
}

#[derive(Clone, Debug)]
struct LocSpan {
    name: String,
    rule: String,
    key_start: usize,
    key_end: usize,
    val_start: usize,
    val_end: usize,
}

#[derive(Clone, Debug)]
struct RegionSpan {
    name: String,
    scene: String,
    dungeon: String,
    obj_start: usize,
    locs_key_start: Option<usize>,
    locs_open: Option<usize>,
    locs_close: Option<usize>,
    insert_before_key: Option<usize>,
    last_prop_val_end: Option<usize>,
    entries: Vec<LocSpan>,
}

#[derive(Default)]
pub struct LogicIndex {
    pub regions: Vec<RegionRef>,
    pub by_location: BM<String, Vec<LocHit>>,
}

#[derive(Clone, Debug)]
pub struct WorldEdits {
    files: BM<String, (PB, String)>,
    dirty: BM<String, bool>,
}

fn norm_key(s: &str) -> String {
    let mut out: String = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        }
    }
    out
}

fn file_stem(rel: &str) -> &str {
    let base: &str = rel.rsplit('/').next().unwrap_or(rel);
    base.strip_suffix(".json").unwrap_or(base)
}

fn collect_world_files(root: &P, dir: &P, out: &mut Vec<(String, PB)>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut items: Vec<PB> = rd.filter_map(|e| e.ok().map(|x| x.path())).collect();
    items.sort();
    for p in items {
        if p.is_dir() {
            collect_world_files(root, &p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("json")
            && let Ok(rel) = p.strip_prefix(root)
        {
            let rel_s: String = rel.to_string_lossy().replace('\\', "/");
            out.push((rel_s, p));
        }
    }
}

pub fn world_files(data_dir: &P) -> Vec<(String, PB)> {
    let world_dir: PB = data_dir.join("logic").join("World");
    let mut out: Vec<(String, PB)> = Vec::new();
    if world_dir.is_dir() {
        collect_world_files(data_dir, &world_dir, &mut out);
    }
    out
}

fn skip_ws_and_comments(b: &[u8], mut i: usize) -> usize {
    while i < b.len() {
        match b[i] {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            b'#' => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            _ => break,
        }
    }
    i
}

fn scan_string(b: &[u8], start: usize) -> Res<(usize, String)> {
    if start >= b.len() || b[start] != b'"' {
        return Err(E::Msg(format!("expected string at byte {start}")));
    }
    let mut i: usize = start + 1;
    let mut raw: String = String::new();
    while i < b.len() {
        let ch: u8 = b[i];
        if ch == b'"' {
            return Ok((i + 1, raw));
        }
        if ch == b'\\' {
            i += 1;
            if i >= b.len() {
                return Err(E::Msg("unterminated string escape".into()));
            }
            match b[i] {
                b'"' => raw.push('"'),
                b'\\' => raw.push('\\'),
                b'/' => raw.push('/'),
                b'n' => raw.push('\n'),
                b'r' => raw.push('\r'),
                b't' => raw.push('\t'),
                b'b' => raw.push('\x08'),
                b'f' => raw.push('\x0c'),
                b'u' => {
                    if i + 4 >= b.len() {
                        return Err(E::Msg("short unicode escape".into()));
                    }
                    let hex: &str = std::str::from_utf8(&b[i + 1..i + 5]).map_err(|_| E::Msg("bad utf8 in escape".into()))?;
                    let code: u32 = u32::from_str_radix(hex, 16).map_err(|_| E::Msg("bad unicode escape".into()))?;
                    if let Some(c) = char::from_u32(code) {
                        raw.push(c);
                    }
                    i += 4;
                }
                other => raw.push(other as char),
            }
            i += 1;
            continue;
        }
        let s: &str = std::str::from_utf8(&b[i..]).map_err(|_| E::Msg("invalid utf8 in logic file".into()))?;
        let Some(c) = s.chars().next() else {
            break;
        };
        raw.push(c);
        i += c.len_utf8();
    }
    Err(E::Msg(format!("unterminated string starting at byte {start}")))
}

fn scan_value_end(b: &[u8], start: usize) -> Res<usize> {
    let i: usize = skip_ws_and_comments(b, start);
    if i >= b.len() {
        return Err(E::Msg("unexpected end of logic file".into()));
    }
    match b[i] {
        b'"' => {
            let (end, _): (usize, String) = scan_string(b, i)?;
            Ok(end)
        }
        b'{' | b'[' => {
            let close: u8 = if b[i] == b'{' { b'}' } else { b']' };
            let open: u8 = b[i];
            let mut depth: usize = 1;
            let mut p: usize = i + 1;
            while p < b.len() && depth > 0 {
                p = skip_ws_and_comments(b, p);
                if p >= b.len() {
                    break;
                }
                if b[p] == b'"' {
                    let (end, _): (usize, String) = scan_string(b, p)?;
                    p = end;
                } else if b[p] == open {
                    depth += 1;
                    p += 1;
                } else if b[p] == close {
                    depth -= 1;
                    p += 1;
                } else {
                    p += 1;
                }
            }
            if depth != 0 {
                return Err(E::Msg(format!("unterminated container at byte {i}")));
            }
            Ok(p)
        }
        _ => {
            let mut p: usize = i;
            while p < b.len() && !matches!(b[p], b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n' | b'#') {
                p += 1;
            }
            Ok(p)
        }
    }
}

fn scan_locations_obj(b: &[u8], open: usize, close: usize) -> Res<Vec<LocSpan>> {
    let mut out: Vec<LocSpan> = Vec::new();
    let mut i: usize = skip_ws_and_comments(b, open + 1);
    while i < close {
        if b[i] == b'}' {
            break;
        }
        if b[i] == b',' {
            i = skip_ws_and_comments(b, i + 1);
            continue;
        }
        let key_start: usize = i;
        let (key_end, name): (usize, String) = scan_string(b, i)?;
        i = skip_ws_and_comments(b, key_end);
        if i >= close || b[i] != b':' {
            return Err(E::Msg(format!("expected ':' after location '{name}'")));
        }
        let val_start: usize = skip_ws_and_comments(b, i + 1);
        let (val_end, rule): (usize, String) = if val_start < close && b[val_start] == b'"' {
            let (e, s): (usize, String) = scan_string(b, val_start)?;
            (e, one_line(&s))
        } else {
            let e: usize = scan_value_end(b, val_start)?;
            let raw: &str = std::str::from_utf8(&b[val_start..e]).unwrap_or("").trim();
            let norm: String = match raw {
                "true" => "True".to_string(),
                "false" => "False".to_string(),
                other => other.to_string(),
            };
            (e, norm)
        };
        out.push(LocSpan { name, rule, key_start, key_end, val_start, val_end });
        i = skip_ws_and_comments(b, val_end);
        if i < close && b[i] == b',' {
            i = skip_ws_and_comments(b, i + 1);
        }
    }
    Ok(out)
}

fn scan_region_obj(b: &[u8], obj_start: usize, obj_end: usize) -> Res<RegionSpan> {
    let mut reg: RegionSpan = RegionSpan {
        name: String::new(),
        scene: String::new(),
        dungeon: String::new(),
        obj_start,
        locs_key_start: None,
        locs_open: None,
        locs_close: None,
        insert_before_key: None,
        last_prop_val_end: None,
        entries: Vec::new(),
    };
    let close_idx: usize = obj_end.saturating_sub(1);
    let mut i: usize = skip_ws_and_comments(b, obj_start + 1);
    while i < close_idx {
        if b[i] == b'}' {
            break;
        }
        if b[i] == b',' {
            i = skip_ws_and_comments(b, i + 1);
            continue;
        }
        let key_start: usize = i;
        let (key_end, key): (usize, String) = scan_string(b, i)?;
        i = skip_ws_and_comments(b, key_end);
        if i >= close_idx || b[i] != b':' {
            return Err(E::Msg(format!("expected ':' after key '{key}'")));
        }
        let val_start: usize = skip_ws_and_comments(b, i + 1);
        let val_end: usize = scan_value_end(b, val_start)?;
        reg.last_prop_val_end = Some(val_end);
        if matches!(key.as_str(), "exits" | "events") && reg.insert_before_key.is_none() {
            reg.insert_before_key = Some(key_start);
        }
        if key == "region_name" && b[val_start] == b'"' {
            let (_, v): (usize, String) = scan_string(b, val_start)?;
            reg.name = v;
        } else if key == "scene" && b[val_start] == b'"' {
            let (_, v): (usize, String) = scan_string(b, val_start)?;
            reg.scene = v;
        } else if key == "dungeon" && b[val_start] == b'"' {
            let (_, v): (usize, String) = scan_string(b, val_start)?;
            reg.dungeon = v;
        } else if key == "locations" && b[val_start] == b'{' {
            reg.locs_key_start = Some(key_start);
            reg.locs_open = Some(val_start);
            reg.locs_close = Some(val_end.saturating_sub(1));
            reg.entries = scan_locations_obj(b, val_start, val_end.saturating_sub(1))?;
        }
        i = skip_ws_and_comments(b, val_end);
        if i < close_idx && b[i] == b',' {
            i = skip_ws_and_comments(b, i + 1);
        }
    }
    Ok(reg)
}

fn scan_world_file(text: &str) -> Res<Vec<RegionSpan>> {
    let b: &[u8] = text.as_bytes();
    let mut i: usize = skip_ws_and_comments(b, 0);
    if i >= b.len() || b[i] != b'[' {
        return Err(E::Msg("world logic file must be a JSON array".into()));
    }
    i = skip_ws_and_comments(b, i + 1);
    let mut out: Vec<RegionSpan> = Vec::new();
    while i < b.len() {
        if b[i] == b']' {
            break;
        }
        if b[i] == b',' {
            i = skip_ws_and_comments(b, i + 1);
            continue;
        }
        if b[i] != b'{' {
            let end: usize = scan_value_end(b, i)?;
            i = skip_ws_and_comments(b, end);
            continue;
        }
        let obj_end: usize = scan_value_end(b, i)?;
        out.push(scan_region_obj(b, i, obj_end)?);
        i = skip_ws_and_comments(b, obj_end);
        if i < b.len() && b[i] == b',' {
            i = skip_ws_and_comments(b, i + 1);
        }
    }
    Ok(out)
}

fn line_indent_at(text: &str, pos: usize) -> String {
    let line_start: usize = text[..pos].rfind('\n').map_or(0, |p| p + 1);
    text[line_start..pos].chars().take_while(|c| *c == ' ' || *c == '\t').collect()
}

fn detect_eol(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

fn json_str(s: &str) -> String {
    Json::from(s).to_string()
}

fn insert_entry_in_region(text: &str, reg: &RegionSpan, name: &str, rule: &str) -> Res<String> {
    let eol: &str = detect_eol(text);
    let k_s: String = json_str(name);
    let v_s: String = json_str(rule);

    if let (Some(open), Some(close)) = (reg.locs_open, reg.locs_close) {
        if let Some(last) = reg.entries.last() {
            let indent: String = line_indent_at(text, last.key_start);
            let mut out: String = String::with_capacity(text.len() + k_s.len() + v_s.len() + 32);
            let line_end: usize = text[last.val_end..].find('\n').map_or(close, |off| last.val_end + off + 1);
            if line_end <= close {
                out.push_str(&text[..last.val_end]);
                out.push(',');
                out.push_str(&text[last.val_end..line_end]);
                out.push_str(&indent);
                out.push_str(&k_s);
                out.push_str(": ");
                out.push_str(&v_s);
                out.push_str(eol);
                out.push_str(&text[line_end..]);
            } else {
                out.push_str(&text[..last.val_end]);
                out.push(',');
                out.push_str(eol);
                out.push_str(&indent);
                out.push_str(&k_s);
                out.push_str(": ");
                out.push_str(&v_s);
                out.push_str(&text[last.val_end..]);
            }
            return Ok(out);
        }
        let key_indent: String = reg.locs_key_start.map_or_else(|| "        ".to_string(), |p| line_indent_at(text, p));
        let entry_indent: String = format!("{key_indent}    ");
        let mut out: String = String::with_capacity(text.len() + k_s.len() + v_s.len() + 48);
        out.push_str(&text[..open + 1]);
        out.push_str(eol);
        out.push_str(&entry_indent);
        out.push_str(&k_s);
        out.push_str(": ");
        out.push_str(&v_s);
        out.push_str(eol);
        out.push_str(&key_indent);
        out.push_str(&text[close..]);
        return Ok(out);
    }

    if let Some(before) = reg.insert_before_key {
        let key_indent: String = line_indent_at(text, before);
        let entry_indent: String = format!("{key_indent}    ");
        let block: String = format!(
            "\"locations\": {{{eol}{entry_indent}{k_s}: {v_s}{eol}{key_indent}}},{eol}{key_indent}"
        );
        let mut out: String = String::with_capacity(text.len() + block.len());
        out.push_str(&text[..before]);
        out.push_str(&block);
        out.push_str(&text[before..]);
        return Ok(out);
    }

    if let Some(last_val) = reg.last_prop_val_end {
        let obj_indent: String = line_indent_at(text, reg.obj_start);
        let key_indent: String = format!("{obj_indent}    ");
        let entry_indent: String = format!("{key_indent}    ");
        let block: String = format!(
            ",{eol}{key_indent}\"locations\": {{{eol}{entry_indent}{k_s}: {v_s}{eol}{key_indent}}}"
        );
        let mut out: String = String::with_capacity(text.len() + block.len());
        out.push_str(&text[..last_val]);
        out.push_str(&block);
        out.push_str(&text[last_val..]);
        return Ok(out);
    }

    Err(E::Msg(format!("could not find insertion point in region '{}'", reg.name)))
}

fn remove_entry_in_region(text: &str, reg: &RegionSpan, idx: usize) -> Res<String> {
    let (Some(open), Some(close)) = (reg.locs_open, reg.locs_close) else {
        return Err(E::Msg(format!("region '{}' has no locations object", reg.name)));
    };
    if reg.entries.len() == 1 {
        let mut out: String = String::with_capacity(text.len());
        out.push_str(&text[..open + 1]);
        out.push_str(&text[close..]);
        return Ok(out);
    }
    let entry: &LocSpan = &reg.entries[idx];
    let b: &[u8] = text.as_bytes();
    let line_start: usize = text[..entry.key_start].rfind('\n').map_or(open + 1, |p| p + 1);
    if idx + 1 < reg.entries.len() {
        let after_val: usize = skip_ws_and_comments(b, entry.val_end);
        let after_comma: usize = if after_val < close && b[after_val] == b',' { after_val + 1 } else { entry.val_end };
        let cut_end: usize = text[after_comma..close].find('\n').map_or(after_comma, |off| after_comma + off + 1);
        let mut out: String = String::with_capacity(text.len());
        out.push_str(&text[..line_start]);
        out.push_str(&text[cut_end..]);
        return Ok(out);
    }
    let prev: &LocSpan = &reg.entries[idx - 1];
    let prev_comma: usize = skip_ws_and_comments(b, prev.val_end);
    let cut_val_end: usize = text[entry.val_end..close].find('\n').map_or(entry.val_end, |off| entry.val_end + off + 1);
    let mut out: String = String::with_capacity(text.len());
    if prev_comma < entry.key_start && b[prev_comma] == b',' {
        out.push_str(&text[..prev_comma]);
        out.push_str(&text[prev_comma + 1..line_start]);
        out.push_str(&text[cut_val_end..]);
    } else {
        out.push_str(&text[..line_start]);
        out.push_str(&text[cut_val_end..]);
    }
    Ok(out)
}

fn validate_world_text(rel: &str, text: &str) -> Res<()> {
    logic_json::parse(text).map_err(|e| E::Msg(format!("{rel}: validation failed after edit: {e}")))?;
    Ok(())
}

impl LogicIndex {
    pub fn load(data_dir: &P) -> Res<LogicIndex> {
        let mut idx: LogicIndex = LogicIndex::default();
        for (rel, p) in world_files(data_dir) {
            let Ok(text) = fs::read_to_string(&p) else {
                continue;
            };
            let Ok(regs) = scan_world_file(&text) else {
                continue;
            };
            for r in regs {
                if r.name.is_empty() {
                    continue;
                }
                for e in &r.entries {
                    idx.by_location.entry(e.name.clone()).or_default().push(LocHit {
                        file: rel.clone(),
                        region: r.name.clone(),
                        rule: e.rule.clone(),
                    });
                }
                idx.regions.push(RegionRef {
                    name: r.name,
                    file: rel.clone(),
                    scene: r.scene,
                    dungeon: r.dungeon,
                });
            }
        }
        Ok(idx)
    }

    pub fn default_region_for_area(&self, area: &str, folder: &str) -> Option<String> {
        let a_norm: String = norm_key(area);
        let f_norm: String = norm_key(folder);
        if !a_norm.is_empty() {
            if let Some(r) = self.regions.iter().find(|r| norm_key(&r.name) == a_norm) {
                return Some(r.name.clone());
            }
            if let Some(r) = self.regions.iter().find(|r| norm_key(file_stem(&r.file)) == a_norm) {
                return Some(r.name.clone());
            }
            if let Some(r) = self.regions.iter().find(|r| norm_key(&r.scene) == a_norm || norm_key(&r.dungeon) == a_norm) {
                return Some(r.name.clone());
            }
        }
        if !f_norm.is_empty() {
            if let Some(r) = self.regions.iter().find(|r| norm_key(file_stem(&r.file)) == f_norm) {
                return Some(r.name.clone());
            }
            if let Some(r) = self.regions.iter().find(|r| norm_key(&r.name) == f_norm) {
                return Some(r.name.clone());
            }
            if let Some(r) = self.regions.iter().find(|r| norm_key(&r.scene) == f_norm || norm_key(&r.dungeon) == f_norm) {
                return Some(r.name.clone());
            }
        }
        None
    }
}

impl WorldEdits {
    pub fn load(data_dir: &P) -> Res<WorldEdits> {
        let mut files: BM<String, (PB, String)> = BM::new();
        for (rel, p) in world_files(data_dir) {
            let text: String = fs::read_to_string(&p)?;
            files.insert(rel, (p, text));
        }
        Ok(WorldEdits { files, dirty: BM::new() })
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub fn find_location(&self, name: &str) -> Res<Vec<(String, String, String)>> {
        let mut hits: Vec<(String, String, String)> = Vec::new();
        for (rel, (_, text)) in &self.files {
            for r in scan_world_file(text)? {
                for e in r.entries {
                    if e.name == name {
                        hits.push((rel.clone(), r.name.clone(), e.rule));
                    }
                }
            }
        }
        Ok(hits)
    }

    pub fn find_region_file(&self, region: &str) -> Res<Option<String>> {
        for (rel, (_, text)) in &self.files {
            for r in scan_world_file(text)? {
                if r.name == region {
                    return Ok(Some(rel.clone()));
                }
            }
        }
        Ok(None)
    }

    pub fn default_region_for_area(&self, area: &str, folder: &str) -> Res<Option<String>> {
        let mut idx: LogicIndex = LogicIndex::default();
        for (rel, (_, text)) in &self.files {
            for r in scan_world_file(text)? {
                if !r.name.is_empty() {
                    idx.regions.push(RegionRef {
                        name: r.name,
                        file: rel.clone(),
                        scene: r.scene,
                        dungeon: r.dungeon,
                    });
                }
            }
        }
        Ok(idx.default_region_for_area(area, folder))
    }

    pub fn add_location(&mut self, name: &str, region: &str, rule: &str) -> Res<Option<String>> {
        let clean_rule: &str = if rule.trim().is_empty() { "True" } else { rule.trim() };
        parse_rule(clean_rule).map_err(|e| E::Msg(format!("invalid logic rule '{clean_rule}': {e}")))?;

        let existing: Vec<(String, String, String)> = self.find_location(name)?;
        if !existing.is_empty() {
            if existing.iter().any(|(_, reg, r)| reg == region && one_line(r) == one_line(clean_rule)) {
                return Ok(None);
            }
            let where_s: String = existing.iter().map(|(f, reg, _)| format!("{reg} ({f})")).collect::<Vec<String>>().join(", ");
            return Err(E::Msg(format!("logic location '{name}' already exists in {where_s}")));
        }

        let rel: String = self
            .find_region_file(region)?
            .ok_or_else(|| E::Msg(format!("logic region '{region}' not found in data/logic/World")))?;
        let (_, text): &(PB, String) = self.files.get(&rel).ok_or_else(|| E::Msg(format!("missing logic file {rel}")))?;
        let regs: Vec<RegionSpan> = scan_world_file(text)?;
        let reg: &RegionSpan = regs.iter().find(|r| r.name == region).ok_or_else(|| E::Msg(format!("region '{region}' vanished")))?;
        let next: String = insert_entry_in_region(text, reg, name, clean_rule)?;
        validate_world_text(&rel, &next)?;
        if let Some((_, cur)) = self.files.get_mut(&rel) {
            *cur = next;
        }
        self.dirty.insert(rel.clone(), true);
        Ok(Some(rel))
    }

    pub fn edit_location(
        &mut self,
        old_name: &str,
        new_name: &str,
        target_region: Option<&str>,
        target_rule: Option<&str>,
    ) -> Res<Vec<String>> {
        if let Some(r) = target_rule
            && !r.trim().is_empty()
        {
            parse_rule(r.trim()).map_err(|e| E::Msg(format!("invalid logic rule '{}': {e}", r.trim())))?;
        }

        let old_hits: Vec<(String, String, String)> = self.find_location(old_name)?;
        if old_name != new_name {
            let new_hits: Vec<(String, String, String)> = self.find_location(new_name)?;
            if !old_hits.is_empty() && !new_hits.is_empty() {
                return Err(E::Msg(format!("cannot rename logic location '{old_name}' to '{new_name}': '{new_name}' already exists")));
            }
            if old_hits.is_empty() && !new_hits.is_empty() {
                return Ok(Vec::new());
            }
        }

        if old_hits.is_empty() {
            let Some(reg) = target_region.map(str::trim).filter(|s| !s.is_empty()) else {
                return Ok(Vec::new());
            };
            let rule_s: &str = target_rule.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("True");
            return Ok(self.add_location(new_name, reg, rule_s)?.into_iter().collect());
        }

        if old_hits.len() > 1 {
            return Err(E::Msg(format!("logic location '{old_name}' appears in multiple regions; edit its World file manually")));
        }

        let (cur_rel, cur_reg, cur_rule): (String, String, String) = old_hits[0].clone();
        let next_reg: String = target_region
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| cur_reg.clone());
        let next_rule: String = target_rule
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| cur_rule.clone());

        let name_changed: bool = old_name != new_name;
        let reg_changed: bool = cur_reg != next_reg;
        let rule_changed: bool = target_rule.map(str::trim).is_some_and(|r| !r.is_empty() && one_line(r) != one_line(&cur_rule));

        if !name_changed && !reg_changed && !rule_changed {
            return Ok(Vec::new());
        }

        let mut touched: Vec<String> = Vec::new();
        if reg_changed {
            let dst_rel: String = self
                .find_region_file(&next_reg)?
                .ok_or_else(|| E::Msg(format!("logic region '{next_reg}' not found in data/logic/World")))?;
            let (_, src_text): &(PB, String) = self.files.get(&cur_rel).ok_or_else(|| E::Msg(format!("missing logic file {cur_rel}")))?;
            let src_regs: Vec<RegionSpan> = scan_world_file(src_text)?;
            let src_reg: &RegionSpan = src_regs.iter().find(|r| r.name == cur_reg).ok_or_else(|| E::Msg(format!("region '{cur_reg}' not found")))?;
            let entry_idx: usize = src_reg
                .entries
                .iter()
                .position(|e| e.name == old_name)
                .ok_or_else(|| E::Msg(format!("location '{old_name}' not found in '{cur_reg}'")))?;
            let stripped: String = remove_entry_in_region(src_text, src_reg, entry_idx)?;
            validate_world_text(&cur_rel, &stripped)?;
            if let Some((_, cur)) = self.files.get_mut(&cur_rel) {
                *cur = stripped;
            }
            self.dirty.insert(cur_rel.clone(), true);
            touched.push(cur_rel.clone());

            let (_, dst_text): &(PB, String) = self.files.get(&dst_rel).ok_or_else(|| E::Msg(format!("missing logic file {dst_rel}")))?;
            let dst_regs: Vec<RegionSpan> = scan_world_file(dst_text)?;
            let dst_reg: &RegionSpan = dst_regs.iter().find(|r| r.name == next_reg).ok_or_else(|| E::Msg(format!("region '{next_reg}' not found")))?;
            let inserted: String = insert_entry_in_region(dst_text, dst_reg, new_name, &next_rule)?;
            validate_world_text(&dst_rel, &inserted)?;
            if let Some((_, cur)) = self.files.get_mut(&dst_rel) {
                *cur = inserted;
            }
            self.dirty.insert(dst_rel.clone(), true);
            if !touched.contains(&dst_rel) {
                touched.push(dst_rel);
            }
            return Ok(touched);
        }

        let (_, cur_text): &(PB, String) = self.files.get(&cur_rel).ok_or_else(|| E::Msg(format!("missing logic file {cur_rel}")))?;
        let regs: Vec<RegionSpan> = scan_world_file(cur_text)?;
        let reg: &RegionSpan = regs.iter().find(|r| r.name == cur_reg).ok_or_else(|| E::Msg(format!("region '{cur_reg}' not found")))?;
        let entry: &LocSpan = reg
            .entries
            .iter()
            .find(|e| e.name == old_name)
            .ok_or_else(|| E::Msg(format!("location '{old_name}' not found in '{cur_reg}'")))?;

        let mut next: String = String::with_capacity(cur_text.len() + 64);
        next.push_str(&cur_text[..entry.key_start]);
        if name_changed {
            next.push_str(&json_str(new_name));
        } else {
            next.push_str(&cur_text[entry.key_start..entry.key_end]);
        }
        next.push_str(&cur_text[entry.key_end..entry.val_start]);
        if rule_changed {
            next.push_str(&json_str(&next_rule));
        } else {
            next.push_str(&cur_text[entry.val_start..entry.val_end]);
        }
        next.push_str(&cur_text[entry.val_end..]);

        validate_world_text(&cur_rel, &next)?;
        if let Some((_, cur)) = self.files.get_mut(&cur_rel) {
            *cur = next;
        }
        self.dirty.insert(cur_rel.clone(), true);
        touched.push(cur_rel);
        Ok(touched)
    }

    pub fn prepared(&self) -> Vec<PreparedWrite> {
        let mut out: Vec<PreparedWrite> = Vec::new();
        for (rel, is_dirty) in &self.dirty {
            if *is_dirty
                && let Some((path, text)) = self.files.get(rel)
            {
                out.push(PreparedWrite { path: path.clone(), rel: rel.clone(), text: text.clone() });
            }
        }
        out
    }
}

pub fn write_atomic(path: &P, text: &str) -> Res<()> {
    let tmp: PB = path.with_extension(format!("json.{}.tmp", std::process::id()));
    fs::write(&tmp, text.as_bytes())?;
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-logic-edit-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("logic").join("World").join("Overworld")).unwrap();
        d
    }

    #[test]
    fn add_location_preserves_comments_and_multiline_rules() {
        let dir: PB = temp_dir("add-comments");
        let sample: &str = "# Top comment\n[\n    {\n        \"region_name\": \"Deku Tree Lobby\",\n        \"dungeon\": \"Deku Tree\",\n        \"locations\": {\n            # Existing comment\n            \"Deku Baba Nuts\": \"\n                adult_attack or\n                child_only(Slingshot)\"\n        },\n        \"exits\": {\n            \"KF Outside Deku Tree\": \"True\"\n        }\n    }\n]\n";
        let f: PB = dir.join("logic/World/Deku Tree.json");
        fs::write(&f, sample).unwrap();

        let mut we: WorldEdits = WorldEdits::load(&dir).unwrap();
        let rel: Option<String> = we.add_location("Deku Tree New Pot", "Deku Tree Lobby", "is_child").unwrap();
        assert_eq!(rel.as_deref(), Some("logic/World/Deku Tree.json"));
        for w in we.prepared() {
            write_atomic(&w.path, &w.text).unwrap();
        }
        let saved: String = fs::read_to_string(&f).unwrap();
        assert!(saved.contains("# Top comment"));
        assert!(saved.contains("# Existing comment"));
        assert!(saved.contains("\"Deku Tree New Pot\": \"is_child\""));
        assert!(logic_json::parse(&saved).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn add_location_creates_locations_block_when_missing() {
        let dir: PB = temp_dir("add-missing-block");
        let sample: &str = "[\n    {\n        \"region_name\": \"Deku Tree Basement Water Room\",\n        \"dungeon\": \"Deku Tree\",\n        \"exits\": {\n            \"Deku Tree Basement Back Room\": \"True\"\n        }\n    }\n]\n";
        let f: PB = dir.join("logic/World/Deku Tree.json");
        fs::write(&f, sample).unwrap();

        let mut we: WorldEdits = WorldEdits::load(&dir).unwrap();
        we.add_location("DT Water Room Pot", "Deku Tree Basement Water Room", "True").unwrap();
        for w in we.prepared() {
            write_atomic(&w.path, &w.text).unwrap();
        }
        let saved: String = fs::read_to_string(&f).unwrap();
        assert!(saved.contains("\"locations\": {"));
        assert!(saved.contains("\"DT Water Room Pot\": \"True\""));
        assert!(logic_json::parse(&saved).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn edit_location_renames_updates_rule_and_moves_region_across_files() {
        let dir: PB = temp_dir("edit-move");
        let f1: PB = dir.join("logic/World/Overworld/Gerudo Fortress.json");
        let f2: PB = dir.join("logic/World/Overworld/Kokiri Forest.json");
        fs::write(
            &f1,
            "[\n    {\n        \"region_name\": \"Gerudo Fortress\",\n        \"scene\": \"Gerudo Fortress\",\n        \"locations\": {\n            \"GF Pot 1\": \"True\",\n            \"GF Pot 2\": \"is_adult\"\n        }\n    }\n]\n",
        )
        .unwrap();
        fs::write(
            &f2,
            "[\n    {\n        \"region_name\": \"Kokiri Forest\",\n        \"scene\": \"Kokiri Forest\",\n        \"locations\": {\n            \"KF Pot 1\": \"True\"\n        }\n    }\n]\n",
        )
        .unwrap();

        let mut we: WorldEdits = WorldEdits::load(&dir).unwrap();
        we.edit_location("GF Pot 2", "GF Pot 2 Renamed", None, Some("is_child")).unwrap();
        we.edit_location("GF Pot 1", "KF Moved Pot", Some("Kokiri Forest"), Some("can_use(Hookshot)")).unwrap();
        for w in we.prepared() {
            write_atomic(&w.path, &w.text).unwrap();
        }

        let s1: String = fs::read_to_string(&f1).unwrap();
        let s2: String = fs::read_to_string(&f2).unwrap();
        assert!(logic_json::parse(&s1).is_ok());
        assert!(logic_json::parse(&s2).is_ok());
        assert!(s1.contains("\"GF Pot 2 Renamed\": \"is_child\""));
        assert!(!s1.contains("\"GF Pot 1\""));
        assert!(s2.contains("\"KF Moved Pot\": \"can_use(Hookshot)\""));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_invalid_rule_and_missing_region() {
        let dir: PB = temp_dir("reject-invalid");
        let f: PB = dir.join("logic/World/Overworld/Gerudo Fortress.json");
        fs::write(
            &f,
            "[\n    {\n        \"region_name\": \"Gerudo Fortress\",\n        \"locations\": {\n            \"GF Pot 1\": \"True\"\n        }\n    }\n]\n",
        )
        .unwrap();

        let mut we: WorldEdits = WorldEdits::load(&dir).unwrap();
        assert!(we.add_location("Bad Rule Pot", "Gerudo Fortress", "is_adult and (").is_err());
        assert!(we.add_location("Missing Reg Pot", "No Such Region", "True").is_err());
        assert!(we.prepared().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn loads_real_repo_world_files_and_resolves_default_regions() {
        let dir: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("..").join("data");
        let idx: LogicIndex = LogicIndex::load(&dir).unwrap();
        assert!(idx.regions.len() > 100);
        assert_eq!(idx.default_region_for_area("Gerudo Fortress", "GerudoFortress").as_deref(), Some("Gerudo Fortress"));
        assert_eq!(idx.default_region_for_area("Kokiri Forest", "KokiriForest").as_deref(), Some("Kokiri Forest"));
        assert_eq!(idx.default_region_for_area("Deku Tree", "DekuTree").as_deref(), Some("Deku Tree Lobby"));
    }

    #[test]
    fn edit_location_rejects_duplicate_names() {
        let dir: PB = temp_dir("duplicate-name");
        let f: PB = dir.join("logic/World/Overworld/Kokiri Forest.json");

        fs::write(
            &f,
            "[\n    {\n        \"region_name\": \"Kokiri Forest\",\n        \"locations\": {\n            \"KF Existing 1\": \"is_child\",\n            \"KF Existing 2\": \"is_adult\"\n        }\n    }\n]\n",
        )
        .unwrap();

        let mut we: WorldEdits = WorldEdits::load(&dir).unwrap();

        assert!(we
            .edit_location("KF Existing 1", "KF Existing 2", None, None)
            .is_err());

        assert!(we.prepared().is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
