use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::{Path as P, PathBuf as PB};
use std::sync::MutexGuard as MG;

use ootrr_core::error::{Error, Res};
use ootrr_core::json::Json;
use ootrr_core::logic_json::{Json as Lj, parse as parse_lj};
use ootrr_core::rule_ast::parse_rule;

use crate::editor::{data_dir, write_lock};
use crate::need::world_names;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    pub file: String,
    pub region: String,
    pub rule: String,
}

pub struct PendingWrite {
    writes: Vec<(PB, String)>,
    result: Json,
}

impl PendingWrite {
    pub fn commit(self) -> Res<Json> {
        for (p, text) in self.writes {
            fs::write(&p, text)?;
        }
        Ok(self.result)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum TokKind {
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Colon,
    Comma,
    Str(String),
    Other,
}

#[derive(Clone, Debug)]
struct Tok {
    kind: TokKind,
    start: usize,
    end: usize,
}

#[derive(Clone, Debug)]
struct LocEntry {
    key: String,
    key_start: usize,
    key_end: usize,
    val_start: usize,
    val_end: usize,
    comma_pos: Option<usize>,
}

#[derive(Clone, Debug)]
struct LocBlock {
    key_start: usize,
    open_brace: usize,
    close_brace: usize,
    entries: Vec<LocEntry>,
}

#[derive(Clone, Debug)]
struct RegionSpan {
    region_name: String,
    obj_end: usize,
    locs: Option<LocBlock>,
    exits_key_start: Option<usize>,
    last_field_end: usize,
    last_field_has_comma: bool,
}

fn lex(src: &str) -> Res<Vec<Tok>> {
    let bytes: &[u8] = src.as_bytes();
    let len: usize = bytes.len();
    let mut i: usize = 0;
    let mut out: Vec<Tok> = Vec::new();
    while i < len {
        let b: u8 = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'#' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let start: usize = i;
        match b {
            b'{' => {
                i += 1;
                out.push(Tok { kind: TokKind::LBrace, start, end: i });
            }
            b'}' => {
                i += 1;
                out.push(Tok { kind: TokKind::RBrace, start, end: i });
            }
            b'[' => {
                i += 1;
                out.push(Tok { kind: TokKind::LBracket, start, end: i });
            }
            b']' => {
                i += 1;
                out.push(Tok { kind: TokKind::RBracket, start, end: i });
            }
            b':' => {
                i += 1;
                out.push(Tok { kind: TokKind::Colon, start, end: i });
            }
            b',' => {
                i += 1;
                out.push(Tok { kind: TokKind::Comma, start, end: i });
            }
            b'"' => {
                i += 1;
                let mut val: String = String::new();
                let mut closed: bool = false;
                while i < len {
                    let c: u8 = bytes[i];
                    if c == b'"' {
                        i += 1;
                        closed = true;
                        break;
                    }
                    if c == b'\\' {
                        i += 1;
                        if i >= len {
                            return Err(Error::Msg("unterminated escape in world logic file".into()));
                        }
                        let esc: u8 = bytes[i];
                        i += 1;
                        match esc {
                            b'"' => val.push('"'),
                            b'\\' => val.push('\\'),
                            b'/' => val.push('/'),
                            b'n' => val.push('\n'),
                            b'r' => val.push('\r'),
                            b't' => val.push('\t'),
                            b'b' => val.push('\x08'),
                            b'f' => val.push('\x0C'),
                            b'u' => {
                                if i + 4 > len {
                                    return Err(Error::Msg("short unicode escape in world logic file".into()));
                                }
                                let hex: &str = &src[i..i + 4];
                                let code: u32 = u32::from_str_radix(hex, 16)
                                    .map_err(|_| Error::Msg(format!("bad unicode escape \\u{hex}")))?;
                                if let Some(ch) = char::from_u32(code) {
                                    val.push(ch);
                                }
                                i += 4;
                            }
                            other => {
                                val.push('\\');
                                val.push(other as char);
                            }
                        }
                    } else {
                        let rest: &str = &src[i..];
                        let ch: char = rest.chars().next().ok_or_else(|| Error::Msg("unexpected eof".into()))?;
                        val.push(ch);
                        i += ch.len_utf8();
                    }
                }
                if !closed {
                    return Err(Error::Msg("unterminated string in world logic file".into()));
                }
                out.push(Tok { kind: TokKind::Str(val), start, end: i });
            }
            _ => {
                while i < len {
                    let c: u8 = bytes[i];
                    if c.is_ascii_whitespace() || matches!(c, b'{' | b'}' | b'[' | b']' | b':' | b',' | b'"' | b'#') {
                        break;
                    }
                    i += 1;
                }
                out.push(Tok { kind: TokKind::Other, start, end: i });
            }
        }
    }
    Ok(out)
}

fn skip_value(toks: &[Tok], mut idx: usize) -> Res<usize> {
    if idx >= toks.len() {
        return Err(Error::Msg("unexpected end of world logic file".into()));
    }
    match toks[idx].kind {
        TokKind::LBrace => {
            idx += 1;
            let mut depth: usize = 1;
            while idx < toks.len() && depth > 0 {
                match toks[idx].kind {
                    TokKind::LBrace => depth += 1,
                    TokKind::RBrace => depth -= 1,
                    _ => {}
                }
                idx += 1;
            }
            if depth != 0 {
                return Err(Error::Msg("unclosed object in world logic file".into()));
            }
            Ok(idx)
        }
        TokKind::LBracket => {
            idx += 1;
            let mut depth: usize = 1;
            while idx < toks.len() && depth > 0 {
                match toks[idx].kind {
                    TokKind::LBracket => depth += 1,
                    TokKind::RBracket => depth -= 1,
                    _ => {}
                }
                idx += 1;
            }
            if depth != 0 {
                return Err(Error::Msg("unclosed array in world logic file".into()));
            }
            Ok(idx)
        }
        TokKind::Str(_) | TokKind::Other => Ok(idx + 1),
        _ => Err(Error::Msg("unexpected token in world logic file".into())),
    }
}

fn parse_loc_block(toks: &[Tok], key_start: usize, mut idx: usize) -> Res<(LocBlock, usize)> {
    let open_brace: usize = toks[idx].start;
    idx += 1;
    let mut entries: Vec<LocEntry> = Vec::new();
    while idx < toks.len() {
        if matches!(toks[idx].kind, TokKind::RBrace) {
            let close_brace: usize = toks[idx].start;
            return Ok((LocBlock { key_start, open_brace, close_brace, entries }, idx + 1));
        }
        let (key, k_start, k_end): (String, usize, usize) = match &toks[idx].kind {
            TokKind::Str(s) => (s.clone(), toks[idx].start, toks[idx].end),
            _ => return Err(Error::Msg("expected location name string".into())),
        };
        idx += 1;
        if idx >= toks.len() || !matches!(toks[idx].kind, TokKind::Colon) {
            return Err(Error::Msg("expected ':' after location name".into()));
        }
        idx += 1;
        if idx >= toks.len() {
            return Err(Error::Msg("expected rule value after ':'".into()));
        }
        let (v_start, v_end): (usize, usize) = match &toks[idx].kind {
            TokKind::Str(_) => (toks[idx].start, toks[idx].end),
            _ => return Err(Error::Msg(format!("rule for '{key}' is not a string"))),
        };
        idx += 1;
        let comma_pos: Option<usize> = if idx < toks.len() && matches!(toks[idx].kind, TokKind::Comma) {
            let p: usize = toks[idx].start;
            idx += 1;
            Some(p)
        } else {
            None
        };
        entries.push(LocEntry {
            key,
            key_start: k_start,
            key_end: k_end,
            val_start: v_start,
            val_end: v_end,
            comma_pos,
        });
    }
    Err(Error::Msg("unclosed locations object in world logic file".into()))
}

fn scan_regions(src: &str) -> Res<Vec<RegionSpan>> {
    let toks: Vec<Tok> = lex(src)?;
    let mut idx: usize = 0;
    if idx >= toks.len() || !matches!(toks[idx].kind, TokKind::LBracket) {
        return Err(Error::Msg("world logic file must start with '['".into()));
    }
    idx += 1;
    let mut regions: Vec<RegionSpan> = Vec::new();
    while idx < toks.len() {
        if matches!(toks[idx].kind, TokKind::RBracket) {
            break;
        }
        if !matches!(toks[idx].kind, TokKind::LBrace) {
            return Err(Error::Msg("expected region object in world logic file".into()));
        }
        idx += 1;
        let mut region_name: String = String::new();
        let mut locs: Option<LocBlock> = None;
        let mut exits_key_start: Option<usize> = None;
        let mut last_field_end: usize = 0;
        let mut last_field_has_comma: bool = false;
        while idx < toks.len() {
            if matches!(toks[idx].kind, TokKind::RBrace) {
                let obj_end: usize = toks[idx].end;
                idx += 1;
                regions.push(RegionSpan {
                    region_name,
                    obj_end,
                    locs,
                    exits_key_start,
                    last_field_end,
                    last_field_has_comma,
                });
                break;
            }
            let (k, k_start): (String, usize) = match &toks[idx].kind {
                TokKind::Str(s) => (s.clone(), toks[idx].start),
                _ => return Err(Error::Msg("expected field name in region object".into())),
            };
            idx += 1;
            if idx >= toks.len() || !matches!(toks[idx].kind, TokKind::Colon) {
                return Err(Error::Msg(format!("expected ':' after field '{k}'")));
            }
            idx += 1;
            if idx >= toks.len() {
                return Err(Error::Msg(format!("missing value for field '{k}'")));
            }
            let next_idx: usize = if k == "locations" && matches!(toks[idx].kind, TokKind::LBrace) {
                let (blk, ni): (LocBlock, usize) = parse_loc_block(&toks, k_start, idx)?;
                locs = Some(blk);
                ni
            } else {
                if k == "region_name"
                    && let TokKind::Str(s) = &toks[idx].kind
                {
                    region_name = s.clone();
                } else if k == "exits" {
                    exits_key_start = Some(k_start);
                }
                skip_value(&toks, idx)?
            };
            last_field_end = toks[next_idx - 1].end;
            idx = next_idx;
            if idx < toks.len() && matches!(toks[idx].kind, TokKind::Comma) {
                last_field_has_comma = true;
                idx += 1;
            } else {
                last_field_has_comma = false;
            }
        }
        if idx < toks.len() && matches!(toks[idx].kind, TokKind::Comma) {
            idx += 1;
        }
    }
    Ok(regions)
}

fn encode_str(s: &str) -> String {
    let mut out: String = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\r' => {}
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn line_start(src: &str, pos: usize) -> usize {
    src[..pos].rfind('\n').map_or(0, |n| n + 1)
}

fn line_indent(src: &str, pos: usize) -> String {
    let ls: usize = line_start(src, pos);
    src[ls..pos].chars().take_while(|c| *c == ' ' || *c == '\t').collect()
}

fn line_end_incl_nl(src: &str, pos: usize) -> usize {
    match src[pos..].find('\n') {
        Some(rel) => pos + rel + 1,
        None => src.len(),
    }
}

fn line_ending(src: &str) -> &'static str {
    if src.contains("\r\n") { "\r\n" } else { "\n" }
}

fn replace_entry_val(src: &str, entry: &LocEntry, new_rule: &str) -> String {
    let mut out: String = String::with_capacity(src.len() + new_rule.len());
    out.push_str(&src[..entry.val_start]);
    out.push_str(&encode_str(new_rule));
    out.push_str(&src[entry.val_end..]);
    out
}

fn replace_entry_key(src: &str, entry: &LocEntry, new_name: &str) -> String {
    let mut out: String = String::with_capacity(src.len() + new_name.len());
    out.push_str(&src[..entry.key_start]);
    out.push_str(&encode_str(new_name));
    out.push_str(&src[entry.key_end..]);
    out
}

fn remove_entry(src: &str, blk: &LocBlock, idx: usize) -> String {
    let entry: &LocEntry = &blk.entries[idx];
    let ls: usize = line_start(src, entry.key_start);
    let only_ws_before: bool = src[ls..entry.key_start].chars().all(|c| c == ' ' || c == '\t');
    let after_val: usize = entry.comma_pos.map_or(entry.val_end, |c| c + 1);
    let le: usize = line_end_incl_nl(src, after_val);
    let after_trim: &str = src[after_val..le].trim();
    let close_on_same_line: bool = blk.close_brace < le;

    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    if only_ws_before && !close_on_same_line && (after_trim.is_empty() || after_trim.starts_with('#')) {
        edits.push((ls, le, String::new()));
    } else if let Some(cp) = entry.comma_pos {
        let mut end: usize = cp + 1;
        while end < src.len() && matches!(src.as_bytes()[end], b' ' | b'\t') {
            end += 1;
        }
        edits.push((entry.key_start, end, String::new()));
    } else {
        edits.push((entry.key_start, entry.val_end, String::new()));
    }

    if entry.comma_pos.is_none() && idx > 0 {
        if let Some(prev_cp) = blk.entries[idx - 1].comma_pos {
            edits.push((prev_cp, prev_cp + 1, String::new()));
        }
    }

    edits.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: String = src.to_string();
    for (s, e, rep) in edits {
        out.replace_range(s..e, &rep);
    }
    out
}

fn insert_entry(src: &str, reg: &RegionSpan, name: &str, rule: &str) -> String {
    let nl: &str = line_ending(src);
    let enc_k: String = encode_str(name);
    let enc_v: String = encode_str(rule);

    if let Some(blk) = &reg.locs {
        if let Some(last) = blk.entries.last() {
            let ind: String = line_indent(src, last.key_start);
            let ind_use: &str = if ind.is_empty() { "            " } else { &ind };
            let after_last: usize = last.comma_pos.map_or(last.val_end, |c| c + 1);
            let le: usize = line_end_incl_nl(src, after_last);
            let close_same_line: bool = blk.close_brace < le;
            let mut out: String = src.to_string();
            if close_same_line {
                let ins: String = if last.comma_pos.is_some() {
                    format!(" {enc_k}: {enc_v}")
                } else {
                    format!(", {enc_k}: {enc_v}")
                };
                out.insert_str(last.val_end, &ins);
            } else {
                let new_line: String = format!("{ind_use}{enc_k}: {enc_v}{nl}");
                out.insert_str(le, &new_line);
                if last.comma_pos.is_none() {
                    out.insert(last.val_end, ',');
                }
            }
            return out;
        }
        let field_ind: String = line_indent(src, blk.key_start);
        let f_ind: &str = if field_ind.is_empty() { "        " } else { &field_ind };
        let e_ind: String = format!("{f_ind}    ");
        let rep: String = format!("{nl}{e_ind}{enc_k}: {enc_v}{nl}{f_ind}");
        let mut out: String = src.to_string();
        out.replace_range(blk.open_brace + 1..blk.close_brace, &rep);
        return out;
    }

    if let Some(ex_start) = reg.exits_key_start {
        let ls: usize = line_start(src, ex_start);
        let field_ind: String = line_indent(src, ex_start);
        let f_ind: &str = if field_ind.is_empty() { "        " } else { &field_ind };
        let e_ind: String = format!("{f_ind}    ");
        let block: String = format!("{f_ind}\"locations\": {{{nl}{e_ind}{enc_k}: {enc_v}{nl}{f_ind}}},{nl}");
        let mut out: String = src.to_string();
        out.insert_str(ls, &block);
        return out;
    }

    let close_pos: usize = reg.obj_end - 1;
    let close_ls: usize = line_start(src, close_pos);
    let obj_ind: String = line_indent(src, close_pos);
    let f_ind: String = format!("{obj_ind}    ");
    let e_ind: String = format!("{f_ind}    ");
    let block: String = format!("{f_ind}\"locations\": {{{nl}{e_ind}{enc_k}: {enc_v}{nl}{f_ind}}}{nl}");
    let mut out: String = src.to_string();
    out.insert_str(close_ls, &block);
    if reg.last_field_end > 0 && !reg.last_field_has_comma {
        out.insert(reg.last_field_end, ',');
    }
    out
}

fn extract_map(src: &str) -> Res<BM<(String, String), String>> {
    let parsed: Lj = parse_lj(src)?;
    let mut out: BM<(String, String), String> = BM::new();
    for reg in parsed.as_arr().unwrap_or(&[]) {
        let rname: &str = reg.get("region_name").and_then(Lj::as_str).unwrap_or("");
        if let Some(locs) = reg.get("locations").and_then(Lj::as_obj) {
            for (k, v) in locs {
                let rv: &str = v.as_str().unwrap_or("");
                out.insert((rname.to_string(), k.clone()), rv.to_string());
            }
        }
    }
    Ok(out)
}

fn verify_edit(before: &str, after: &str, allowed: &BS<(String, String)>) -> Res<()> {
    let m_before: BM<(String, String), String> = extract_map(before)?;
    let m_after: BM<(String, String), String> = extract_map(after)?;
    for (k, v) in &m_before {
        if !allowed.contains(k) && m_after.get(k) != Some(v) {
            return Err(Error::Msg(format!("unexpected change to world logic entry '{}' in '{}'", k.1, k.0)));
        }
    }
    for (k, v) in &m_after {
        if !allowed.contains(k) && m_before.get(k) != Some(v) {
            return Err(Error::Msg(format!("unexpected addition to world logic entry '{}' in '{}'", k.1, k.0)));
        }
    }
    Ok(())
}

fn discover_files(dir: &P) -> Vec<&'static str> {
    world_names().into_iter().filter(|rel| dir.join(rel).is_file()).collect()
}

pub fn all_locations(dir: &P) -> BM<String, Placed> {
    let mut out: BM<String, Placed> = BM::new();
    for rel in discover_files(dir) {
        let Ok(text) = fs::read_to_string(dir.join(rel)) else {
            continue;
        };
        let Ok(parsed) = parse_lj(&text) else {
            continue;
        };
        for reg in parsed.as_arr().unwrap_or(&[]) {
            let rname: &str = reg.get("region_name").and_then(Lj::as_str).unwrap_or("");
            if let Some(locs) = reg.get("locations").and_then(Lj::as_obj) {
                for (k, v) in locs {
                    if !out.contains_key(k) {
                        out.insert(
                            k.clone(),
                            Placed {
                                file: rel.to_string(),
                                region: rname.to_string(),
                                rule: v.as_str().unwrap_or("").to_string(),
                            },
                        );
                    }
                }
            }
        }
    }
    out
}

pub fn regions(override_dir: Option<&P>) -> Res<Json> {
    let dir: PB = data_dir(override_dir).ok_or_else(|| Error::Msg("ootrr data/ folder not found".into()))?;
    let mut list: Vec<Json> = Vec::new();
    for rel in discover_files(&dir) {
        let text: String = fs::read_to_string(dir.join(rel))?;
        let parsed: Lj = parse_lj(&text)?;
        for reg in parsed.as_arr().unwrap_or(&[]) {
            let rname: &str = reg.get("region_name").and_then(Lj::as_str).unwrap_or("");
            if rname.is_empty() {
                continue;
            }
            let scene: &str = reg.get("scene").and_then(Lj::as_str).unwrap_or("");
            list.push(
                Json::obj()
                    .with("file", rel.into())
                    .with("region", rname.into())
                    .with("scene", scene.into()),
            );
        }
    }
    Ok(Json::obj().with("regions", Json::Arr(list)))
}

pub fn find(override_dir: Option<&P>, name: &str) -> Res<Json> {
    let dir: PB = data_dir(override_dir).ok_or_else(|| Error::Msg("ootrr data/ folder not found".into()))?;
    let trimmed: &str = name.trim();
    if trimmed.is_empty() {
        return Ok(Json::obj().with("found", false.into()));
    }
    let map: BM<String, Placed> = all_locations(&dir);
    match map.get(trimmed) {
        Some(p) => Ok(Json::obj()
            .with("found", true.into())
            .with("file", p.file.as_str().into())
            .with("region", p.region.as_str().into())
            .with("rule", p.rule.as_str().into())),
        None => Ok(Json::obj().with("found", false.into())),
    }
}

pub fn prepare_set_rule(dir: &P, body: &Json) -> Res<PendingWrite> {
    let name: &str = body
        .get("name")
        .and_then(Json::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::Msg("location name is required".into()))?;
    let remove: bool = body.get("remove").and_then(Json::as_bool).unwrap_or(false);
    let rule: &str = body.get("rule").and_then(Json::as_str).map(str::trim).unwrap_or("");
    let target_file: &str = body.get("file").and_then(Json::as_str).map(str::trim).unwrap_or("");
    let target_region: &str = body.get("region").and_then(Json::as_str).map(str::trim).unwrap_or("");

    let files: Vec<&'static str> = discover_files(dir);
    let mut originals: BM<String, String> = BM::new();
    let mut working: BM<String, String> = BM::new();
    let mut allowed: BM<String, BS<(String, String)>> = BM::new();

    if remove {
        let mut removed_any: bool = false;
        for rel in &files {
            let orig: String = fs::read_to_string(dir.join(rel))?;
            let spans: Vec<RegionSpan> = scan_regions(&orig)?;
            let mut cur: String = orig.clone();
            let mut changed: bool = false;
            loop {
                let cur_spans: Vec<RegionSpan> = scan_regions(&cur)?;
                let mut hit: Option<(usize, usize, String)> = None;
                for (ri, r) in cur_spans.iter().enumerate() {
                    if let Some(blk) = &r.locs {
                        if let Some(ei) = blk.entries.iter().position(|e| e.key == name) {
                            hit = Some((ri, ei, r.region_name.clone()));
                            break;
                        }
                    }
                }
                let Some((ri, ei, rname)) = hit else {
                    break;
                };
                let blk: &LocBlock = cur_spans[ri].locs.as_ref().unwrap();
                cur = remove_entry(&cur, blk, ei);
                allowed.entry((*rel).to_string()).or_default().insert((rname, name.to_string()));
                changed = true;
                removed_any = true;
            }
            if changed {
                let _ = spans;
                originals.insert((*rel).to_string(), orig);
                working.insert((*rel).to_string(), cur);
            }
        }
        let mut writes: Vec<(PB, String)> = Vec::new();
        let mut touched: Vec<String> = Vec::new();
        for (rel, after) in working {
            let before: &str = originals.get(&rel).map(String::as_str).unwrap_or("");
            let allow: &BS<(String, String)> = allowed.get(&rel).unwrap();
            verify_edit(before, &after, allow)?;
            writes.push((dir.join(&rel), after));
            touched.push(rel);
        }
        return Ok(PendingWrite {
            writes,
            result: Json::obj()
                .with("removed", removed_any.into())
                .with("name", name.into())
                .with("files", Json::strs(touched.iter().map(String::as_str))),
        });
    }

    if rule.is_empty() {
        return Err(Error::Msg("logic rule is required (or pass remove: true)".into()));
    }
    parse_rule(rule).map_err(|e| Error::Msg(format!("invalid logic rule: {e}")))?;

    if target_region.is_empty() {
        return Err(Error::Msg("logic region is required".into()));
    }

    let resolved_file: String = if !target_file.is_empty() {
        if !files.contains(&target_file) {
            return Err(Error::Msg(format!("unknown world logic file '{target_file}'")));
        }
        target_file.to_string()
    } else {
        let mut found_file: Option<String> = None;
        for rel in &files {
            let text: String = fs::read_to_string(dir.join(rel))?;
            let spans: Vec<RegionSpan> = scan_regions(&text)?;
            if spans.iter().any(|r| r.region_name == target_region) {
                found_file = Some((*rel).to_string());
                break;
            }
        }
        found_file.ok_or_else(|| Error::Msg(format!("unknown logic region '{target_region}'")))?
    };

    let target_orig: String = fs::read_to_string(dir.join(&resolved_file))?;
    let target_spans: Vec<RegionSpan> = scan_regions(&target_orig)?;
    if !target_spans.iter().any(|r| r.region_name == target_region) {
        return Err(Error::Msg(format!("region '{target_region}' not found in '{resolved_file}'")));
    }

    for rel in &files {
        let orig: String = if *rel == resolved_file {
            target_orig.clone()
        } else {
            fs::read_to_string(dir.join(rel))?
        };
        let mut cur: String = orig.clone();
        let mut changed: bool = false;
        loop {
            let cur_spans: Vec<RegionSpan> = scan_regions(&cur)?;
            let mut hit: Option<(usize, usize, String)> = None;
            for (ri, r) in cur_spans.iter().enumerate() {
                if *rel == resolved_file && r.region_name == target_region {
                    continue;
                }
                if let Some(blk) = &r.locs {
                    if let Some(ei) = blk.entries.iter().position(|e| e.key == name) {
                        hit = Some((ri, ei, r.region_name.clone()));
                        break;
                    }
                }
            }
            let Some((ri, ei, rname)) = hit else {
                break;
            };
            let blk: &LocBlock = cur_spans[ri].locs.as_ref().unwrap();
            cur = remove_entry(&cur, blk, ei);
            allowed.entry((*rel).to_string()).or_default().insert((rname, name.to_string()));
            changed = true;
        }
        if changed {
            originals.insert((*rel).to_string(), orig);
            working.insert((*rel).to_string(), cur);
        }
    }

    let base_target: String = working.remove(&resolved_file).unwrap_or_else(|| target_orig.clone());
    originals.entry(resolved_file.clone()).or_insert(target_orig);
    let spans_now: Vec<RegionSpan> = scan_regions(&base_target)?;
    let reg: &RegionSpan = spans_now
        .iter()
        .find(|r| r.region_name == target_region)
        .ok_or_else(|| Error::Msg(format!("region '{target_region}' not found in '{resolved_file}'")))?;
    let updated_target: String = if let Some(blk) = &reg.locs
        && let Some(entry) = blk.entries.iter().find(|e| e.key == name)
    {
        replace_entry_val(&base_target, entry, rule)
    } else {
        insert_entry(&base_target, reg, name, rule)
    };
    allowed
        .entry(resolved_file.clone())
        .or_default()
        .insert((target_region.to_string(), name.to_string()));
    working.insert(resolved_file.clone(), updated_target);

    let mut writes: Vec<(PB, String)> = Vec::new();
    let mut touched: Vec<String> = Vec::new();
    for (rel, after) in working {
        let before: &str = originals.get(&rel).map(String::as_str).unwrap_or("");
        let allow: &BS<(String, String)> = allowed.get(&rel).unwrap();
        verify_edit(before, &after, allow)?;
        writes.push((dir.join(&rel), after));
        touched.push(rel);
    }

    Ok(PendingWrite {
        writes,
        result: Json::obj()
            .with("file", resolved_file.as_str().into())
            .with("region", target_region.into())
            .with("name", name.into())
            .with("rule", rule.into())
            .with("files", Json::strs(touched.iter().map(String::as_str))),
    })
}

pub fn set_rule(override_dir: Option<&P>, body: &Json) -> Res<Json> {
    let _guard: MG<'static, ()> = write_lock();
    let dir: PB = data_dir(override_dir).ok_or_else(|| Error::Msg("ootrr data/ folder not found".into()))?;
    prepare_set_rule(&dir, body)?.commit()
}

pub fn rename_unlocked(dir: &P, old: &str, new: &str) -> Res<bool> {
    if old == new || old.is_empty() || new.is_empty() {
        return Ok(false);
    }
    let files: Vec<&'static str> = discover_files(dir);
    let mut writes: Vec<(PB, String)> = Vec::new();
    for rel in &files {
        let orig: String = fs::read_to_string(dir.join(rel))?;
        let spans: Vec<RegionSpan> = scan_regions(&orig)?;
        for r in &spans {
            if let Some(blk) = &r.locs {
                if blk.entries.iter().any(|e| e.key == new) {
                    return Err(Error::Msg(format!("world logic already contains '{new}' in '{rel}'")));
                }
            }
        }
    }
    for rel in &files {
        let orig: String = fs::read_to_string(dir.join(rel))?;
        let mut cur: String = orig.clone();
        let mut allow: BS<(String, String)> = BS::new();
        let mut changed: bool = false;
        loop {
            let spans: Vec<RegionSpan> = scan_regions(&cur)?;
            let mut hit: Option<(usize, usize, String)> = None;
            for (ri, r) in spans.iter().enumerate() {
                if let Some(blk) = &r.locs {
                    if let Some(ei) = blk.entries.iter().position(|e| e.key == old) {
                        hit = Some((ri, ei, r.region_name.clone()));
                        break;
                    }
                }
            }
            let Some((ri, ei, rname)) = hit else {
                break;
            };
            let entry: &LocEntry = &spans[ri].locs.as_ref().unwrap().entries[ei];
            cur = replace_entry_key(&cur, entry, new);
            allow.insert((rname.clone(), old.to_string()));
            allow.insert((rname, new.to_string()));
            changed = true;
        }
        if changed {
            verify_edit(&orig, &cur, &allow)?;
            writes.push((dir.join(rel), cur));
        }
    }
    let any: bool = !writes.is_empty();
    for (p, text) in writes {
        fs::write(&p, text)?;
    }
    Ok(any)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ootrr_core::json;

    const SAMPLE_KF: &str = "[\n    # Header comment to keep\n    {\n        \"region_name\": \"Kokiri Forest\",\n        \"scene\": \"Kokiri Forest\",\n        \"locations\": {\n            # Inline comment\n            \"KF Existing 1\": \"is_child\",\n            \"KF Multiline\": \"\n                is_adult and\n                can_use(Hookshot)\"\n        },\n        \"exits\": {\n            \"KF Links House\": \"True\"\n        }\n    },\n    {\n        \"region_name\": \"KF Empty Locs\",\n        \"scene\": \"Kokiri Forest\",\n        \"exits\": {\n            \"Kokiri Forest\": \"True\"\n        }\n    }\n]\n";

    const SAMPLE_LW: &str = "[\n    {\n        \"region_name\": \"Lost Woods\",\n        \"scene\": \"Lost Woods\",\n        \"locations\": {\n            \"LW Existing\": \"True\"\n        }\n    }\n]\n";

    fn setup(tag: &str) -> PB {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-wlogic-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("logic/World/Overworld")).unwrap();
        fs::write(dir.join("logic/World/Overworld/Kokiri Forest.json"), SAMPLE_KF).unwrap();
        fs::write(dir.join("logic/World/Overworld/Lost Woods.json"), SAMPLE_LW).unwrap();
        dir
    }

    #[test]
    fn replace_keeps_comments_and_multiline_rules() {
        let dir: PB = setup("replace");
        let req: Json = json::parse(
            r#"{"file":"logic/World/Overworld/Kokiri Forest.json","region":"Kokiri Forest","name":"KF Existing 1","rule":"can_use(Bow) or can_use(Hookshot)"}"#,
        )
        .unwrap();
        set_rule(Some(&dir), &req).unwrap();
        let after: String = fs::read_to_string(dir.join("logic/World/Overworld/Kokiri Forest.json")).unwrap();
        assert!(after.contains("# Header comment to keep"));
        assert!(after.contains("# Inline comment"));
        assert!(after.contains("is_adult and\n                can_use(Hookshot)"));
        assert!(after.contains("\"KF Existing 1\": \"can_use(Bow) or can_use(Hookshot)\","));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn insert_move_remove_and_create_locations_block() {
        let dir: PB = setup("ops");

        let ins1: Json = json::parse(
            r#"{"file":"logic/World/Overworld/Kokiri Forest.json","region":"Kokiri Forest","name":"KF New Check","rule":"is_adult"}"#,
        )
        .unwrap();
        set_rule(Some(&dir), &ins1).unwrap();
        let found1: Json = find(Some(&dir), "KF New Check").unwrap();
        assert_eq!(found1.get("region").and_then(Json::as_str), Some("Kokiri Forest"));
        assert_eq!(found1.get("rule").and_then(Json::as_str), Some("is_adult"));

        let ins2: Json = json::parse(
            r#"{"file":"logic/World/Overworld/Kokiri Forest.json","region":"KF Empty Locs","name":"KF New Check","rule":"can_use(Hookshot)"}"#,
        )
        .unwrap();
        set_rule(Some(&dir), &ins2).unwrap();
        let kf_text: String = fs::read_to_string(dir.join("logic/World/Overworld/Kokiri Forest.json")).unwrap();
        assert!(parse_lj(&kf_text).is_ok());
        let found2: Json = find(Some(&dir), "KF New Check").unwrap();
        assert_eq!(found2.get("region").and_then(Json::as_str), Some("KF Empty Locs"));

        let mv: Json = json::parse(
            r#"{"file":"logic/World/Overworld/Lost Woods.json","region":"Lost Woods","name":"KF New Check","rule":"True"}"#,
        )
        .unwrap();
        set_rule(Some(&dir), &mv).unwrap();
        let found3: Json = find(Some(&dir), "KF New Check").unwrap();
        assert_eq!(found3.get("file").and_then(Json::as_str), Some("logic/World/Overworld/Lost Woods.json"));
        assert_eq!(found3.get("region").and_then(Json::as_str), Some("Lost Woods"));

        let rm: Json = json::parse(r#"{"name":"KF New Check","remove":true}"#).unwrap();
        let res_rm: Json = set_rule(Some(&dir), &rm).unwrap();
        assert_eq!(res_rm.get("removed").and_then(Json::as_bool), Some(true));
        let found4: Json = find(Some(&dir), "KF New Check").unwrap();
        assert_eq!(found4.get("found").and_then(Json::as_bool), Some(false));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_rule_and_unknown_region_leave_files_untouched() {
        let dir: PB = setup("invalid");
        let bad_rule: Json = json::parse(
            r#"{"file":"logic/World/Overworld/Kokiri Forest.json","region":"Kokiri Forest","name":"KF Bad","rule":"can_use(Bow and"}"#,
        )
        .unwrap();
        assert!(set_rule(Some(&dir), &bad_rule).is_err());

        let bad_reg: Json = json::parse(
            r#"{"file":"logic/World/Overworld/Kokiri Forest.json","region":"No Such Region","name":"KF Bad","rule":"True"}"#,
        )
        .unwrap();
        assert!(set_rule(Some(&dir), &bad_reg).is_err());

        let after: String = fs::read_to_string(dir.join("logic/World/Overworld/Kokiri Forest.json")).unwrap();
        assert_eq!(after, SAMPLE_KF);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_updates_key_and_refuses_duplicates() {
        let dir: PB = setup("rename");
        assert!(rename_unlocked(&dir, "KF Existing 1", "KF Multiline").is_err());
        assert!(rename_unlocked(&dir, "KF Existing 1", "KF Renamed 1").unwrap());
        let f_old: Json = find(Some(&dir), "KF Existing 1").unwrap();
        let f_new: Json = find(Some(&dir), "KF Renamed 1").unwrap();
        assert_eq!(f_old.get("found").and_then(Json::as_bool), Some(false));
        assert_eq!(f_new.get("found").and_then(Json::as_bool), Some(true));
        assert_eq!(f_new.get("rule").and_then(Json::as_str), Some("is_child"));
        let _ = fs::remove_dir_all(&dir);
    }
}
