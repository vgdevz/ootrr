use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::{Path as P, PathBuf as PB};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex as Mx, MutexGuard as MG};

use ootrr_core::error::{Error, Res};
use ootrr_core::json::{self, Json};
use ootrr_core::pot_slice::data::Kind;
use ootrr_web::error::{Fail, Hr};

static WRITE_LOCK: Mx<()> = Mx::new(());
static SEQ: AtomicU64 = AtomicU64::new(0);

fn write_lock() -> MG<'static, ()> {
    WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn can_retire_row(fname: &str, kind: &str) -> bool {
    fname == "rocks_catalog.json" || (fname == "locations.json" && Kind::of(kind).is_some())
}

fn read_retire_set(dir: &P, fname: &str) -> BS<String> {
    let p: PB = dir.join(fname);
    let Ok(text) = fs::read_to_string(&p) else {
        return BS::new();
    };
    let Ok(doc) = json::parse(&text) else {
        return BS::new();
    };
    doc.get("retire")
        .and_then(Json::as_arr)
        .unwrap_or(&[])
        .iter()
        .filter_map(Json::as_str)
        .map(str::to_string)
        .collect()
}

pub const CATALOG_FILES: [&str; 5] = [
    "locations.json",
    "pots_catalog.json",
    "pots_remake.json",
    "free_remake.json",
    "rocks_catalog.json",
];

pub const DATA_ENV: &str = "OOTRR_DATA_DIR";

#[cfg(test)]
fn manifest_data_dir() -> Option<PB> {
    let manifest_parent: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("..").join("data");
    manifest_parent.is_dir().then_some(manifest_parent)
}

#[cfg(not(test))]
fn manifest_data_dir() -> Option<PB> {
    None
}

pub fn data_dir(override_dir: Option<&P>) -> Option<PB> {
    if let Some(d) = override_dir
        && d.is_dir()
    {
        return Some(d.to_path_buf());
    }
    if let Some(v) = std::env::var_os(DATA_ENV).filter(|x| !x.is_empty()) {
        let d: PB = PB::from(v);
        if d.is_dir() {
            return Some(d);
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let d: PB = cwd.join("data");
        if d.is_dir() {
            return Some(d);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for up in exe.ancestors().skip(1).take(4) {
            let d: PB = up.join("data");
            if d.is_dir() {
                return Some(d);
            }
        }
    }
    manifest_data_dir()
}

fn is_verified(row: &Json) -> bool {
    if row.get("verified").and_then(Json::as_bool) == Some(true) {
        return true;
    }
    if row.get("grade").and_then(Json::as_str) == Some("confirmed") {
        return true;
    }
    for e in row.get("ev").and_then(Json::as_arr).unwrap_or(&[]) {
        if let Some(s) = e.as_str()
            && (s == "verified" || s.ends_with(":verified") || s == "n64:conf" || s == "pos")
        {
            return true;
        }
    }
    false
}

fn status_of(row: &Json, verified: bool) -> &'static str {
    if verified {
        return "verified";
    }
    let conf: &str = row.get("conf").and_then(Json::as_str).unwrap_or("");
    let grade: &str = row.get("grade").and_then(Json::as_str).unwrap_or("");
    let has_pool: bool = conf == "pool"
        || row.get("ev").and_then(Json::as_arr).unwrap_or(&[]).iter().any(|e| e.as_str() == Some("pool"));
    if has_pool {
        return "pooled";
    }
    if grade == "guess" {
        return "guess";
    }
    if grade == "likely" {
        return "likely";
    }
    if conf == "item" {
        return "item";
    }
    if conf == "forced" {
        return "forced";
    }
    "unverified"
}

pub fn catalog(override_dir: Option<&P>) -> Res<Json> {
    let dir: PB = data_dir(override_dir).ok_or_else(|| Error::Msg("ootrr data/ folder not found".into()))?;
    let mut rows: Vec<Json> = Vec::new();
    let mut files_read: Vec<String> = Vec::new();

    let pots_retire: BS<String> = read_retire_set(&dir, "pots_catalog.json");
    let rocks_retire: BS<String> = read_retire_set(&dir, "rocks_catalog.json");

    for fname in CATALOG_FILES {
        let p: PB = dir.join(fname);
        let Ok(text) = fs::read_to_string(&p) else {
            continue;
        };
        let Ok(doc) = json::parse(&text) else {
            continue;
        };
        files_read.push(fname.to_string());
        for (idx, loc) in doc.get("locations").and_then(Json::as_arr).unwrap_or(&[]).iter().enumerate() {
            let mut hashes: Vec<Json> = Vec::new();
            for r in loc.get("refs").and_then(Json::as_arr).unwrap_or(&[]) {
                if let Some(h) = r.get("hash").and_then(Json::as_str) {
                    hashes.push(h.into());
                }
            }
            let verified: bool = is_verified(loc);
            let s = |k: &str| loc.get(k).and_then(Json::as_str).unwrap_or("");
            let name: &str = s("name");
            let kind: &str = s("kind");
            let can_retire: bool = can_retire_row(fname, kind);
            let retired: bool = match fname {
                "rocks_catalog.json" => rocks_retire.contains(name),
                "locations.json" if Kind::of(kind).is_some() => pots_retire.contains(name),
                _ => false,
            };
            let status: &str = if retired { "retired" } else { status_of(loc, verified) };
            let ev: Vec<Json> = loc
                .get("ev")
                .and_then(Json::as_arr)
                .unwrap_or(&[])
                .iter()
                .filter_map(Json::as_str)
                .map(|s| s.into())
                .collect();
            rows.push(
                Json::obj()
                    .with("file", fname.into())
                    .with("idx", Json::Int(idx as i64))
                    .with("name", name.into())
                    .with("area", s("area").into())
                    .with("kind", kind.into())
                    .with("vanilla", s("vanilla").into())
                    .with("item", s("item").into())
                    .with("conf", s("conf").into())
                    .with("grade", s("grade").into())
                    .with("folder", s("folder").into())
                    .with("age", s("age").into())
                    .with("region", s("region").into())
                    .with("rule", s("rule").into())
                    .with("ev", Json::Arr(ev))
                    .with("hashes", Json::Arr(hashes))
                    .with("verified", verified.into())
                    .with("can_retire", can_retire.into())
                    .with("retired", retired.into())
                    .with("status", status.into()),
            );
        }
    }

    Ok(Json::obj()
        .with("data_dir", dir.to_string_lossy().as_ref().into())
        .with("files", Json::strs(files_read.iter().map(String::as_str)))
        .with("rows", Json::Arr(rows)))
}

fn format_pretty(j: &Json, indent: usize, out: &mut String) {
    let pad = |n: usize| " ".repeat(n);
    match j {
        Json::Obj(entries) => {
            if entries.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{\n");
            for (i, (k, v)) in entries.iter().enumerate() {
                out.push_str(&pad(indent + 1));
                out.push_str(&Json::from(k.as_str()).to_string());
                out.push_str(": ");
                if k == "locations"
                    && let Json::Arr(items) = v
                {
                    out.push_str("[\n");
                    for (j_i, item) in items.iter().enumerate() {
                        out.push_str(&pad(indent + 2));
                        out.push_str(&item.to_string());
                        if j_i + 1 < items.len() {
                            out.push(',');
                        }
                        out.push('\n');
                    }
                    out.push_str(&pad(indent + 1));
                    out.push(']');
                } else {
                    out.push_str(&v.to_string());
                }
                if i + 1 < entries.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&pad(indent));
            out.push('}');
        }
        _ => out.push_str(&j.to_string()),
    }
}

fn format_catalog(fname: &str, doc: &Json, out: &mut String) {
    if matches!(fname, "locations.json" | "pots_catalog.json" | "rocks_catalog.json")
        && let Json::Obj(entries) = doc
    {
        out.push_str("{\n");
        for (i, (k, v)) in entries.iter().enumerate() {
            out.push_str(&Json::from(k.as_str()).to_string());
            out.push_str(": ");
            if matches!(k.as_str(), "locations" | "unmatched_oot" | "unmatched_remake")
                && let Json::Arr(items) = v
            {
                out.push_str("[\n");
                for (j_i, item) in items.iter().enumerate() {
                    out.push_str(&item.to_string());
                    if j_i + 1 < items.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                out.push(']');
            } else {
                out.push_str(&v.to_string());
            }
            if i + 1 < entries.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push('}');
        return;
    }
    format_pretty(doc, 0, out);
}

fn format_catalog_string(fname: &str, doc: &Json) -> String {
    let mut out: String = String::new();
    format_catalog(fname, doc, &mut out);
    out.push('\n');
    out
}

fn commit_files_with<F>(writes: &[(PB, String)], mut rename_fn: F) -> Res<()>
where
    F: FnMut(&P, &P) -> std::io::Result<()>,
{
    if writes.is_empty() {
        return Ok(());
    }
    let mut staged: Vec<(PB, PB, Option<Vec<u8>>)> = Vec::with_capacity(writes.len());
    for (target, content) in writes {
        let backup: Option<Vec<u8>> = match fs::read(target) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                for (_, tmp, _) in &staged {
                    let _ = fs::remove_file(tmp);
                }
                return Err(e.into());
            }
        };
        let seq: u64 = SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp: PB = target.with_extension(format!("json.{}.{seq}.tmp", std::process::id()));
        if let Err(e) = fs::write(&tmp, content.as_bytes()) {
            for (_, prev_tmp, _) in &staged {
                let _ = fs::remove_file(prev_tmp);
            }
            return Err(e.into());
        }
        staged.push((target.clone(), tmp, backup));
    }

    let mut committed: Vec<usize> = Vec::new();
    for (i, (target, tmp, _)) in staged.iter().enumerate() {
        if let Err(e) = rename_fn(tmp, target) {
            let mut rb_errs: Vec<String> = Vec::new();
            for item in &staged[i..] {
                let _ = fs::remove_file(&item.1);
            }
            for &j in committed.iter().rev() {
                let prev_target: &PB = &staged[j].0;
                let rb: std::io::Result<()> = match &staged[j].2 {
                    Some(bytes) => {
                        let seq: u64 = SEQ.fetch_add(1, Ordering::Relaxed);
                        let rb_tmp: PB = prev_target.with_extension(format!("json.{}.{seq}.rb", std::process::id()));
                        fs::write(&rb_tmp, bytes).and_then(|()| fs::rename(&rb_tmp, prev_target))
                    }
                    None => fs::remove_file(prev_target),
                };
                if let Err(re) = rb {
                    rb_errs.push(format!("{}: {re}", prev_target.display()));
                }
            }
            if !rb_errs.is_empty() {
                return Err(Error::Msg(format!(
                    "rename failed for {} ({e}); rollback failed for: {}",
                    target.display(),
                    rb_errs.join(", ")
                )));
            }
            return Err(Error::Msg(format!("rename failed for {} ({e}); rolled back previous files", target.display())));
        }
        committed.push(i);
    }
    Ok(())
}

fn commit_files(writes: &[(PB, String)]) -> Res<()> {
    commit_files_with(writes, |src, dst| fs::rename(src, dst))
}

fn write_catalog_doc(p: &P, fname: &str, doc: &Json) -> Res<()> {
    let out: String = format_catalog_string(fname, doc);
    commit_files(&[(p.to_path_buf(), out)])
}

fn prune_unmatched_in_doc(doc: &mut Json, claimed_name: Option<&str>, claimed_hashes: &BS<String>) -> bool {
    let Json::Obj(top) = doc else {
        return false;
    };
    let mut changed: bool = false;
    if let Some(nm) = claimed_name.filter(|s| !s.is_empty())
        && let Some((_, Json::Arr(unm_oot))) = top.iter_mut().find(|(k, _)| k == "unmatched_oot")
    {
        let before: usize = unm_oot.len();
        unm_oot.retain(|entry| entry.get("name").and_then(Json::as_str) != Some(nm));
        if unm_oot.len() != before {
            changed = true;
        }
    }
    if !claimed_hashes.is_empty()
        && let Some((_, Json::Arr(unm_rem))) = top.iter_mut().find(|(k, _)| k == "unmatched_remake")
    {
        let mut keep: Vec<Json> = Vec::with_capacity(unm_rem.len());
        for mut entry in unm_rem.drain(..) {
            let mut drop_entry: bool = false;
            if let Json::Obj(fields) = &mut entry
                && let Some((_, Json::Arr(refs))) = fields.iter_mut().find(|(k, _)| k == "refs")
            {
                let before: usize = refs.len();
                refs.retain(|r| r.get("hash").and_then(Json::as_str).is_none_or(|h| !claimed_hashes.contains(h)));
                if refs.len() != before {
                    changed = true;
                }
                if refs.is_empty() {
                    drop_entry = true;
                }
            }
            if !drop_entry {
                keep.push(entry);
            }
        }
        *unm_rem = keep;
    }
    changed
}

fn prepare_pruned_writes(
    dir: &P,
    fname: &str,
    mut doc: Json,
    claimed_name: Option<&str>,
    claimed_hashes: &BS<String>,
) -> Res<Vec<(PB, String)>> {
    if fname == "locations.json" {
        prune_unmatched_in_doc(&mut doc, claimed_name, claimed_hashes);
        return Ok(vec![(dir.join(fname), format_catalog_string(fname, &doc))]);
    }
    let mut writes: Vec<(PB, String)> = vec![(dir.join(fname), format_catalog_string(fname, &doc))];
    let loc_p: PB = dir.join("locations.json");
    if loc_p.is_file() {
        let loc_text: String = fs::read_to_string(&loc_p)?;
        let mut loc_doc: Json = json::parse(&loc_text)?;
        if prune_unmatched_in_doc(&mut loc_doc, claimed_name, claimed_hashes) {
            writes.push((loc_p, format_catalog_string("locations.json", &loc_doc)));
        }
    }
    Ok(writes)
}

fn rename_area_with<F>(data_dir: &P, from_area: &str, to_area: &str, rename_fn: F) -> Hr<Json>
where
    F: FnMut(&P, &P) -> std::io::Result<()>,
{
    let _guard: MG<'static, ()> = write_lock();
    let from: &str = from_area.trim();
    let to: &str = to_area.trim();
    if from.is_empty() || to.is_empty() {
        return Err(Fail::bad("from and to area names must be non-empty"));
    }
    if from == to {
        return Err(Fail::bad("from and to area names must be distinct"));
    }
    if !data_dir.is_dir() {
        return Err(Fail::new(404, "ootrr data/ folder not found"));
    }

    let mut writes: Vec<(PB, String)> = Vec::new();
    let mut file_counts: Vec<(&str, i64)> = Vec::new();
    let mut total: i64 = 0;

    for fname in CATALOG_FILES {
        let p: PB = data_dir.join(fname);
        if !p.is_file() {
            continue;
        }
        let text: String = fs::read_to_string(&p).map_err(|e| Fail::new(500, &e.to_string()))?;
        let mut doc: Json = json::parse(&text).map_err(|e| Fail::new(500, &e.to_string()))?;
        let mut count: i64 = 0;
        if let Json::Obj(top) = &mut doc
            && let Some((_, Json::Arr(locs))) = top.iter_mut().find(|(k, _)| k == "locations")
        {
            for loc in locs.iter_mut() {
                if loc.get("area").and_then(Json::as_str) == Some(from) {
                    loc.put("area", to.into());
                    count += 1;
                }
            }
        }
        if count > 0 {
            writes.push((p, format_catalog_string(fname, &doc)));
            file_counts.push((fname, count));
            total += count;
        }
    }

    commit_files_with(&writes, rename_fn).map_err(|e| Fail::new(500, &e.to_string()))?;

    let files_j: Vec<Json> = file_counts
        .into_iter()
        .map(|(f, c)| Json::obj().with("file", f.into()).with("count", Json::Int(c)))
        .collect();
    Ok(Json::obj()
        .with("ok", true.into())
        .with("from", from.into())
        .with("to", to.into())
        .with("updated", Json::Int(total))
        .with("files", Json::Arr(files_j)))
}

pub fn rename_area(data_dir: &P, from_area: &str, to_area: &str) -> Hr<Json> {
    rename_area_with(data_dir, from_area, to_area, |src, dst| fs::rename(src, dst))
}

pub fn associate_refs(override_dir: Option<&P>, body: &Json) -> Res<Json> {
    let _guard: MG<'static, ()> = write_lock();
    let dir: PB = data_dir(override_dir).ok_or_else(|| Error::Msg("ootrr data/ folder not found".into()))?;
    let fname: &str = body.get("file").and_then(Json::as_str).ok_or_else(|| Error::Msg("missing catalog file".into()))?;
    if !CATALOG_FILES.contains(&fname) {
        return Err(Error::Msg(format!("refused to edit {fname}: not a catalog file")));
    }
    let idx: usize = body
        .get("idx")
        .and_then(Json::as_i64)
        .and_then(|i| usize::try_from(i).ok())
        .ok_or_else(|| Error::Msg("missing valid row idx".into()))?;

    let add_refs: &[Json] = body
        .get("add_refs")
        .and_then(Json::as_arr)
        .filter(|a| !a.is_empty())
        .ok_or_else(|| Error::Msg("add_refs must be a non-empty array".into()))?;

    let mut parsed_adds: Vec<(String, Vec<String>)> = Vec::with_capacity(add_refs.len());
    for r in add_refs {
        let h: &str = r.get("hash").and_then(Json::as_str).ok_or_else(|| Error::Msg("ref missing hash".into()))?;
        if h.parse::<u64>().is_err() {
            return Err(Error::Msg(format!("invalid actor hash '{h}'")));
        }
        let files: Vec<String> = r
            .get("files")
            .and_then(Json::as_arr)
            .unwrap_or(&[])
            .iter()
            .filter_map(Json::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        if files.is_empty() {
            return Err(Error::Msg(format!("ref for hash {h} must include at least one Banc file")));
        }
        parsed_adds.push((h.to_string(), files));
    }

    let p: PB = dir.join(fname);
    let text: String = fs::read_to_string(&p)?;
    let mut doc: Json = json::parse(&text)?;
    let Some(Json::Obj(top)) = Some(&mut doc) else {
        return Err(Error::Msg(format!("{fname}: top-level JSON is not an object")));
    };
    let Some((_, Json::Arr(locs))) = top.iter_mut().find(|(k, _)| k == "locations") else {
        return Err(Error::Msg(format!("{fname}: missing locations array")));
    };
    if idx >= locs.len() {
        return Err(Error::Msg(format!("{fname}: row idx {idx} out of range")));
    }

    if let Some(removals) = body.get("remove_from").and_then(Json::as_arr) {
        for rm in removals {
            let Some(other_idx) = rm.get("idx").and_then(Json::as_i64).and_then(|i| usize::try_from(i).ok()) else {
                continue;
            };
            let Some(rm_hash) = rm.get("hash").and_then(Json::as_str) else {
                continue;
            };
            if other_idx == idx || other_idx >= locs.len() {
                continue;
            }
            if let Json::Obj(entries) = &mut locs[other_idx]
                && let Some((_, Json::Arr(refs))) = entries.iter_mut().find(|(k, _)| k == "refs")
            {
                refs.retain(|r| r.get("hash").and_then(Json::as_str) != Some(rm_hash));
            }
        }
    }

    let row: &mut Json = &mut locs[idx];
    let mut merged_refs: Vec<Json> = row.get("refs").and_then(Json::as_arr).unwrap_or(&[]).to_vec();
    for (h, files) in parsed_adds {
        if let Some(existing) = merged_refs.iter_mut().find(|r| r.get("hash").and_then(Json::as_str) == Some(h.as_str())) {
            let mut cur_files: Vec<String> = existing
                .get("files")
                .and_then(Json::as_arr)
                .unwrap_or(&[])
                .iter()
                .filter_map(Json::as_str)
                .map(str::to_string)
                .collect();
            for f in files {
                if !cur_files.iter().any(|x| x == &f) {
                    cur_files.push(f);
                }
            }
            existing.put("files", Json::strs(cur_files.iter().map(String::as_str)));
        } else {
            merged_refs.push(
                Json::obj()
                    .with("hash", h.as_str().into())
                    .with("files", Json::strs(files.iter().map(String::as_str))),
            );
        }
    }

    if !crate::cross::allows_multi_ref(fname) && merged_refs.len() > 1 {
        return Err(Error::Msg(format!(
            "{fname} requires 1 actor hash per row in ootrr, associate in locations.json or pots_catalog.json instead"
        )));
    }
    if matches!(fname, "pots_remake.json" | "rocks_catalog.json")
        && merged_refs.iter().any(|r| r.get("files").and_then(Json::as_arr).map_or(true, |f| f.len() != 1))
    {
        return Err(Error::Msg(format!("{fname} requires exactly 1 Banc file per ref in ootrr")));
    }

    let name: String = row.get("name").and_then(Json::as_str).unwrap_or("").to_string();
    row.put("refs", Json::Arr(merged_refs.clone()));
    if let Some(age) = body.get("age").and_then(Json::as_str).filter(|s| !s.is_empty()) {
        row.put("age", age.into());
    }

    let claimed_hashes: BS<String> = merged_refs
        .iter()
        .filter_map(|r| r.get("hash").and_then(Json::as_str))
        .map(str::to_string)
        .collect();
    let writes: Vec<(PB, String)> = prepare_pruned_writes(&dir, fname, doc, Some(name.as_str()), &claimed_hashes)?;
    commit_files(&writes)?;

    Ok(Json::obj()
        .with("file", fname.into())
        .with("idx", Json::Int(idx as i64))
        .with("name", name.as_str().into())
        .with("refs", Json::Arr(merged_refs)))
}

pub fn create_location(override_dir: Option<&P>, body: &Json) -> Res<Json> {
    let _guard: MG<'static, ()> = write_lock();
    let dir: PB = data_dir(override_dir).ok_or_else(|| Error::Msg("ootrr data/ folder not found".into()))?;
    let fname: &str = body.get("file").and_then(Json::as_str).ok_or_else(|| Error::Msg("missing catalog file".into()))?;
    if !CATALOG_FILES.contains(&fname) {
        return Err(Error::Msg(format!("refused to edit {fname}: not a catalog file")));
    }
    let name: &str = body
        .get("name")
        .and_then(Json::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::Msg("location name is required".into()))?;
    let area: &str = body.get("area").and_then(Json::as_str).map(str::trim).unwrap_or("");
    let folder: &str = body.get("folder").and_then(Json::as_str).map(str::trim).unwrap_or("");
    let kind: &str = body
        .get("kind")
        .and_then(Json::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::Msg("location kind is required".into()))?;
    let vanilla: &str = body.get("vanilla").and_then(Json::as_str).map(str::trim).unwrap_or("");
    let item: &str = body.get("item").and_then(Json::as_str).map(str::trim).unwrap_or("");
    let conf: &str = body.get("conf").and_then(Json::as_str).filter(|s| !s.is_empty()).unwrap_or("forced");
    if !matches!(conf, "item" | "forced" | "pool") {
        return Err(Error::Msg(format!("invalid conf '{conf}': expected item, forced, or pool")));
    }
    let via: &str = body.get("via").and_then(Json::as_str).filter(|s| !s.is_empty()).unwrap_or("drop");
    if !matches!(via, "drop" | "actor") {
        return Err(Error::Msg(format!("invalid via '{via}': expected drop or actor")));
    }
    let age: &str = body.get("age").and_then(Json::as_str).filter(|s| !s.is_empty()).unwrap_or("both");
    let region: &str = body.get("region").and_then(Json::as_str).map(str::trim).unwrap_or("");
    let rule: &str = body.get("rule").and_then(Json::as_str).map(str::trim).unwrap_or("");
    let grade: &str = body.get("grade").and_then(Json::as_str).map(str::trim).unwrap_or("");

    let raw_refs: &[Json] = body
        .get("refs")
        .and_then(Json::as_arr)
        .filter(|a| !a.is_empty())
        .ok_or_else(|| Error::Msg("refs must be a non-empty array".into()))?;
    let mut new_refs: Vec<Json> = Vec::with_capacity(raw_refs.len());
    for r in raw_refs {
        let h: &str = r.get("hash").and_then(Json::as_str).ok_or_else(|| Error::Msg("ref missing hash".into()))?;
        if h.parse::<u64>().is_err() {
            return Err(Error::Msg(format!("invalid actor hash '{h}'")));
        }
        let files: Vec<String> = r
            .get("files")
            .and_then(Json::as_arr)
            .unwrap_or(&[])
            .iter()
            .filter_map(Json::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        if files.is_empty() {
            return Err(Error::Msg(format!("ref for hash {h} must include at least one Banc file")));
        }
        new_refs.push(Json::obj().with("hash", h.into()).with("files", Json::strs(files.iter().map(String::as_str))));
    }
    if !crate::cross::allows_multi_ref(fname) && new_refs.len() > 1 {
        return Err(Error::Msg(format!(
            "{fname} requires 1 actor hash per row in ootrr, create multi-hash entries in locations.json or pots_catalog.json instead"
        )));
    }
    match fname {
        "pots_catalog.json" => {
            if Kind::of(kind).is_none() {
                return Err(Error::Msg(format!("pots_catalog.json does not support kind '{kind}' in ootrr")));
            }
        }
        "pots_remake.json" => {
            if !matches!(Kind::of(kind), Some(Kind::Pot | Kind::Crate | Kind::Flying)) {
                return Err(Error::Msg(format!("pots_remake.json requires kind pot, crate, or flying_pot (got '{kind}')")));
            }
            if new_refs.iter().any(|r| r.get("files").and_then(Json::as_arr).map_or(true, |f| f.len() != 1)) {
                return Err(Error::Msg("pots_remake.json requires exactly 1 Banc file per ref".into()));
            }
            if region.is_empty() || rule.is_empty() {
                return Err(Error::Msg("pots_remake.json requires non-empty region and rule".into()));
            }
        }
        "free_remake.json" => {
            if kind != "freestanding" || via != "actor" {
                return Err(Error::Msg("free_remake.json requires kind 'freestanding' and via 'actor'".into()));
            }
            if region.is_empty() || rule.is_empty() {
                return Err(Error::Msg("free_remake.json requires non-empty region and rule".into()));
            }
        }
        "rocks_catalog.json" => {
            if !Kind::of(kind).is_some_and(Kind::wild) {
                return Err(Error::Msg(format!("rocks_catalog.json requires kind rock or grass (got '{kind}')")));
            }
            if new_refs.iter().any(|r| r.get("files").and_then(Json::as_arr).map_or(true, |f| f.len() != 1)) {
                return Err(Error::Msg("rocks_catalog.json requires exactly 1 Banc file per ref".into()));
            }
            if region.is_empty() {
                return Err(Error::Msg("rocks_catalog.json requires non-empty region".into()));
            }
        }
        _ => {}
    }

    let p: PB = dir.join(fname);
    let text: String = fs::read_to_string(&p)?;
    let mut doc: Json = json::parse(&text)?;
    let Some(Json::Obj(top)) = Some(&mut doc) else {
        return Err(Error::Msg(format!("{fname}: top-level JSON is not an object")));
    };
    let Some((_, Json::Arr(locs))) = top.iter_mut().find(|(k, _)| k == "locations") else {
        return Err(Error::Msg(format!("{fname}: missing locations array")));
    };
    if locs.iter().any(|l| l.get("name").and_then(Json::as_str) == Some(name)) {
        return Err(Error::Msg(format!("{fname} already contains a location named '{name}'")));
    }

    if let Some(removals) = body.get("remove_from").and_then(Json::as_arr) {
        for rm in removals {
            let Some(other_idx) = rm.get("idx").and_then(Json::as_i64).and_then(|i| usize::try_from(i).ok()) else {
                continue;
            };
            let Some(rm_hash) = rm.get("hash").and_then(Json::as_str) else {
                continue;
            };
            if other_idx >= locs.len() {
                continue;
            }
            if let Json::Obj(entries) = &mut locs[other_idx]
                && let Some((_, Json::Arr(refs))) = entries.iter_mut().find(|(k, _)| k == "refs")
            {
                refs.retain(|r| r.get("hash").and_then(Json::as_str) != Some(rm_hash));
            }
        }
    }

    let mut ev: Vec<String> = body
        .get("ev")
        .and_then(Json::as_arr)
        .unwrap_or(&[])
        .iter()
        .filter_map(Json::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if matches!(fname, "pots_remake.json" | "free_remake.json") {
        if !ev.iter().any(|x| x == "remake") {
            ev.insert(0, "remake".into());
        }
    } else if ev.is_empty() {
        ev.push("new".into());
    }

    let mut row: Json = Json::obj()
        .with("name", name.into())
        .with("area", area.into())
        .with("kind", kind.into())
        .with("vanilla", vanilla.into())
        .with("item", item.into())
        .with("conf", conf.into())
        .with("folder", folder.into())
        .with("via", via.into())
        .with("age", age.into());
    if !region.is_empty() {
        row.put("region", region.into());
    }
    if !rule.is_empty() {
        row.put("rule", rule.into());
    }
    row.put("refs", Json::Arr(new_refs.clone()));
    row.put("ev", Json::strs(ev.iter().map(String::as_str)));
    if !grade.is_empty() {
        row.put("grade", grade.into());
    }

    let new_idx: usize = locs.len();
    locs.push(row);
    let claimed_hashes: BS<String> = new_refs
        .iter()
        .filter_map(|r| r.get("hash").and_then(Json::as_str))
        .map(str::to_string)
        .collect();
    let writes: Vec<(PB, String)> = prepare_pruned_writes(&dir, fname, doc, Some(name), &claimed_hashes)?;
    commit_files(&writes)?;

    Ok(Json::obj()
        .with("file", fname.into())
        .with("idx", Json::Int(new_idx as i64))
        .with("name", name.into())
        .with("refs", Json::Arr(new_refs)))
}

pub fn set_retired(override_dir: Option<&P>, body: &Json) -> Res<Json> {
    let _guard: MG<'static, ()> = write_lock();
    let dir: PB = data_dir(override_dir).ok_or_else(|| Error::Msg("ootrr data/ folder not found".into()))?;
    let fname: &str = body.get("file").and_then(Json::as_str).ok_or_else(|| Error::Msg("missing catalog file".into()))?;
    if !CATALOG_FILES.contains(&fname) {
        return Err(Error::Msg(format!("refused to edit {fname}: not a catalog file")));
    }
    let retired: bool = body
        .get("retired")
        .and_then(Json::as_bool)
        .ok_or_else(|| Error::Msg("missing boolean 'retired' field".into()))?;

    let (target_file, target_name): (&str, String) = match fname {
        "rocks_catalog.json" => {
            let p: PB = dir.join(fname);
            let text: String = fs::read_to_string(&p)?;
            let doc: Json = json::parse(&text)?;
            let name: String = if let Some(n) = body.get("name").and_then(Json::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                n.to_string()
            } else if let Some(idx) = body.get("idx").and_then(Json::as_i64).and_then(|i| usize::try_from(i).ok()) {
                doc.get("locations")
                    .and_then(Json::as_arr)
                    .and_then(|a| a.get(idx))
                    .and_then(|r| r.get("name"))
                    .and_then(Json::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| Error::Msg(format!("{fname}: row idx {idx} has no name")))?
                    .to_string()
            } else {
                return Err(Error::Msg("missing location name or idx".into()));
            };
            ("rocks_catalog.json", name)
        }
        "locations.json" => {
            let p: PB = dir.join(fname);
            let text: String = fs::read_to_string(&p)?;
            let doc: Json = json::parse(&text)?;
            let locs: &[Json] = doc.get("locations").and_then(Json::as_arr).unwrap_or(&[]);
            let row: Option<&Json> = if let Some(idx) = body.get("idx").and_then(Json::as_i64).and_then(|i| usize::try_from(i).ok()) {
                locs.get(idx)
            } else if let Some(n) = body.get("name").and_then(Json::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                locs.iter().find(|r| r.get("name").and_then(Json::as_str) == Some(n))
            } else {
                return Err(Error::Msg("missing location name or idx".into()));
            };
            let Some(loc) = row else {
                return Err(Error::Msg("locations.json: matching location row not found".into()));
            };
            let kind: &str = loc.get("kind").and_then(Json::as_str).unwrap_or("");
            if Kind::of(kind).is_none() {
                return Err(Error::Msg(format!(
                    "ootrr cannot retire locations.json rows of kind '{kind}', only pot, crate, beehive, flying_pot, rock, or grass rows are retired via pots_catalog.json"
                )));
            }
            let name: String = loc
                .get("name")
                .and_then(Json::as_str)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| Error::Msg("locations.json: row has no name".into()))?
                .to_string();
            ("pots_catalog.json", name)
        }
        _ => {
            return Err(Error::Msg(format!(
                "ootrr does not support retiring rows in {fname}, only rocks_catalog.json rows and pot/crate/beehive rows in locations.json can be retired"
            )));
        }
    };

    let tp: PB = dir.join(target_file);
    let text: String = fs::read_to_string(&tp)?;
    let mut doc: Json = json::parse(&text)?;
    let Some(Json::Obj(top)) = Some(&mut doc) else {
        return Err(Error::Msg(format!("{target_file}: top-level JSON is not an object")));
    };

    let mut list: Vec<String> = top
        .iter()
        .find(|(k, _)| k == "retire")
        .and_then(|(_, v)| v.as_arr())
        .unwrap_or(&[])
        .iter()
        .filter_map(Json::as_str)
        .map(str::to_string)
        .collect();

    if retired {
        if !list.iter().any(|x| x == &target_name) {
            list.push(target_name.clone());
        }
    } else {
        list.retain(|x| x != &target_name);
    }

    let retire_json: Json = Json::strs(list.iter().map(String::as_str));
    if let Some((_, val)) = top.iter_mut().find(|(k, _)| k == "retire") {
        *val = retire_json;
    } else if let Some(loc_pos) = top.iter().position(|(k, _)| k == "locations") {
        top.insert(loc_pos, ("retire".to_string(), retire_json));
    } else {
        top.push(("retire".to_string(), retire_json));
    }

    write_catalog_doc(&tp, target_file, &doc)?;

    Ok(Json::obj()
        .with("file", target_file.into())
        .with("source_file", fname.into())
        .with("name", target_name.as_str().into())
        .with("retired", retired.into())
        .with("retire_count", Json::Int(list.len() as i64)))
}

fn format_vanilla_json(doc: &Json, out: &mut String) {
    if let Json::Obj(entries) = doc {
        out.push_str("{\n");
        for (i, (k, v)) in entries.iter().enumerate() {
            out.push_str(&Json::from(k.as_str()).to_string());
            out.push_str(": ");
            if k == "locations"
                && let Json::Obj(locs) = v
            {
                out.push_str("{\n");
                for (j_i, (lk, lv)) in locs.iter().enumerate() {
                    out.push_str(&Json::from(lk.as_str()).to_string());
                    out.push(':');
                    out.push_str(&lv.to_string());
                    if j_i + 1 < locs.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                out.push('}');
            } else {
                out.push_str(&v.to_string());
            }
            if i + 1 < entries.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push('}');
        return;
    }
    format_pretty(doc, 0, out);
}

fn format_targets_json(doc: &Json, out: &mut String) {
    if let Json::Obj(entries) = doc {
        out.push_str("{\n");
        for (i, (k, v)) in entries.iter().enumerate() {
            out.push_str(&Json::from(k.as_str()).to_string());
            out.push_str(": ");
            if k == "targets"
                && let Json::Arr(items) = v
            {
                out.push_str("[\n");
                for (j_i, item) in items.iter().enumerate() {
                    out.push_str(&item.to_string());
                    if j_i + 1 < items.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                out.push(']');
            } else {
                out.push_str(&v.to_string());
            }
            if i + 1 < entries.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push('}');
        return;
    }
    format_pretty(doc, 0, out);
}

fn collect_world_json_files(dir: &P, out: &mut Vec<PB>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PB> = rd.filter_map(|e| e.ok().map(|x| x.path())).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect_world_json_files(&p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("json") {
            out.push(p);
        }
    }
}

fn rel_slash(base: &P, p: &P) -> String {
    let rel: &P = p.strip_prefix(base).unwrap_or(p);
    rel.to_string_lossy().replace('\\', "/")
}

fn prepare_cascade_writes(
    dir: &P,
    renames: &[(String, String)],
    cascade: bool,
    cascade_world: bool,
    writes: &mut Vec<(PB, String)>,
    touched: &mut Vec<String>,
) -> Res<()> {
    if !cascade || renames.is_empty() {
        return Ok(());
    }
    let rename_map: BM<&str, &str> = renames.iter().map(|(o, n)| (o.as_str(), n.as_str())).collect();

    let tt_p: PB = dir.join("tracker_targets.json");
    if tt_p.is_file() {
        let text: String = fs::read_to_string(&tt_p)?;
        let mut doc: Json = json::parse(&text)?;
        let mut changed: bool = false;
        if let Json::Obj(top) = &mut doc
            && let Some((_, Json::Arr(targets))) = top.iter_mut().find(|(k, _)| k == "targets")
        {
            for t in targets.iter_mut() {
                if let Some(cur) = t.get("ootr").and_then(Json::as_str)
                    && let Some(&next) = rename_map.get(cur)
                {
                    t.put("ootr", next.into());
                    changed = true;
                }
            }
        }
        if changed {
            let mut out: String = String::new();
            format_targets_json(&doc, &mut out);
            out.push('\n');
            writes.push((tt_p, out));
            touched.push("tracker_targets.json".to_string());
        }
    }

    let rv_p: PB = dir.join("remake_vanilla.json");
    if rv_p.is_file() {
        let text: String = fs::read_to_string(&rv_p)?;
        let mut doc: Json = json::parse(&text)?;
        let mut changed: bool = false;
        if let Json::Obj(top) = &mut doc
            && let Some((_, Json::Obj(locs))) = top.iter_mut().find(|(k, _)| k == "locations")
        {
            for (k, _) in locs.iter_mut() {
                if let Some(&next) = rename_map.get(k.as_str()) {
                    *k = next.to_string();
                    changed = true;
                }
            }
        }
        if changed {
            let mut out: String = String::new();
            format_vanilla_json(&doc, &mut out);
            out.push('\n');
            writes.push((rv_p, out));
            touched.push("remake_vanilla.json".to_string());
        }
    }

    if cascade_world {
        let world_dir: PB = dir.join("logic").join("World");
        let mut world_files: Vec<PB> = Vec::new();
        collect_world_json_files(&world_dir, &mut world_files);
        for wf in world_files {
            let Ok(mut text) = fs::read_to_string(&wf) else {
                continue;
            };
            let mut changed: bool = false;
            for (old_n, new_n) in renames {
                let q_old: String = Json::from(old_n.as_str()).to_string();
                if text.contains(&q_old) {
                    let q_new: String = Json::from(new_n.as_str()).to_string();
                    text = text.replace(&q_old, &q_new);
                    changed = true;
                }
            }
            if changed {
                let rel: String = rel_slash(dir, &wf);
                writes.push((wf, text));
                touched.push(rel);
            }
        }
    }
    Ok(())
}

fn scan_dangling_refs(dir: &P, renames: &[(String, String)]) -> Vec<Json> {
    let old_names: BS<&str> = renames
        .iter()
        .filter(|(o, n)| !o.is_empty() && o != n)
        .map(|(o, _)| o.as_str())
        .collect();
    if old_names.is_empty() {
        return Vec::new();
    }
    let mut hits: BM<String, i64> = BM::new();

    for rel in ["logic/vanilla.json", "remake_vanilla.json"] {
        let p: PB = dir.join(rel);
        if let Ok(text) = fs::read_to_string(&p)
            && let Ok(doc) = json::parse(&text)
            && let Some(Json::Obj(locs)) = doc.get("locations")
        {
            let count: i64 = locs.iter().filter(|(k, _)| old_names.contains(k.as_str())).count() as i64;
            if count > 0 {
                hits.insert(rel.to_string(), count);
            }
        }
    }

    let tt_p: PB = dir.join("tracker_targets.json");
    if let Ok(text) = fs::read_to_string(&tt_p)
        && let Ok(doc) = json::parse(&text)
        && let Some(targets) = doc.get("targets").and_then(Json::as_arr)
    {
        let count: i64 = targets
            .iter()
            .filter(|t| t.get("ootr").and_then(Json::as_str).is_some_and(|s| old_names.contains(s)))
            .count() as i64;
        if count > 0 {
            hits.insert("tracker_targets.json".to_string(), count);
        }
    }

    let world_dir: PB = dir.join("logic").join("World");
    let mut world_files: Vec<PB> = Vec::new();
    collect_world_json_files(&world_dir, &mut world_files);
    let quoted: Vec<String> = old_names.iter().map(|&n| Json::from(n).to_string()).collect();
    for wf in world_files {
        let Ok(text) = fs::read_to_string(&wf) else {
            continue;
        };
        let mut count: i64 = 0;
        for q in &quoted {
            count += text.matches(q.as_str()).count() as i64;
        }
        if count > 0 {
            hits.insert(rel_slash(dir, &wf), count);
        }
    }

    hits.into_iter()
        .map(|(file, count)| Json::obj().with("file", file.as_str().into()).with("count", Json::Int(count)))
        .collect()
}

pub fn update_vanilla(override_dir: Option<&P>, body: &Json) -> Res<Json> {
    let _guard: MG<'static, ()> = write_lock();
    let dir: PB = data_dir(override_dir).ok_or_else(|| Error::Msg("ootrr data/ folder not found".into()))?;
    let cascade: bool = body.get("cascade").and_then(Json::as_bool).unwrap_or(false);
    let cascade_world: bool = body.get("cascade_world").and_then(Json::as_bool).unwrap_or(false);
    let mut prepared_cat: Option<(PB, String, Json)> = None;
    let mut prepared_vanilla: Option<(PB, String)> = None;
    let mut renames: Vec<(String, String)> = Vec::new();

    if let Some(cat) = body.get("catalog")
        && let Some(fname) = cat.get("file").and_then(Json::as_str)
    {
        if !CATALOG_FILES.contains(&fname) {
            return Err(Error::Msg(format!("refused to edit {fname}: not a catalog file")));
        }
        let idx: usize = cat
            .get("idx")
            .and_then(Json::as_i64)
            .and_then(|i| usize::try_from(i).ok())
            .ok_or_else(|| Error::Msg("catalog update missing valid idx".into()))?;
        let p: PB = dir.join(fname);
        let text: String = fs::read_to_string(&p)?;
        let mut doc: Json = json::parse(&text)?;
        let Some(Json::Obj(top)) = Some(&mut doc) else {
            return Err(Error::Msg(format!("{fname}: top-level JSON is not an object")));
        };
        let Some((_, Json::Arr(locs))) = top.iter_mut().find(|(k, _)| k == "locations") else {
            return Err(Error::Msg(format!("{fname}: missing locations array")));
        };
        if idx >= locs.len() {
            return Err(Error::Msg(format!("{fname}: row idx {idx} out of range")));
        }
        if let Some(nm) = cat.get("name").and_then(Json::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            let old_name: String = locs[idx].get("name").and_then(Json::as_str).unwrap_or("").to_string();
            check_rename(&dir, fname, locs, idx, nm)?;
            if !old_name.is_empty() && old_name != nm {
                renames.push((old_name, nm.to_string()));
            }
            locs[idx].put("name", nm.into());
        }
        let row: &mut Json = &mut locs[idx];
        if let Some(v) = cat.get("vanilla").and_then(Json::as_str) {
            row.put("vanilla", v.trim().into());
        }
        if let Some(it) = cat.get("item").and_then(Json::as_str) {
            row.put("item", it.trim().into());
        }
        prepared_cat = Some((p, fname.to_string(), doc));
    }

    if let Some(vj) = body.get("vanilla_json")
        && let Some(name) = vj.get("name").and_then(Json::as_str).map(str::trim).filter(|s| !s.is_empty())
        && let Some(val) = vj.get("vanilla").and_then(Json::as_str).map(str::trim).filter(|s| !s.is_empty())
    {
        let vp: PB = dir.join("logic").join("vanilla.json");
        let text: String = fs::read_to_string(&vp)?;
        let mut doc: Json = json::parse(&text)?;
        let Some(Json::Obj(top)) = Some(&mut doc) else {
            return Err(Error::Msg("logic/vanilla.json: top-level JSON is not an object".into()));
        };
        let Some((_, locs_val)) = top.iter_mut().find(|(k, _)| k == "locations") else {
            return Err(Error::Msg("logic/vanilla.json: missing locations object".into()));
        };
        locs_val.put(name, val.into());
        let mut out: String = String::new();
        format_vanilla_json(&doc, &mut out);
        out.push('\n');
        prepared_vanilla = Some((vp, out));
    }

    if prepared_cat.is_none() && prepared_vanilla.is_none() {
        return Err(Error::Msg("nothing to update: provide catalog or vanilla_json".into()));
    }

    let mut writes: Vec<(PB, String)> = Vec::new();
    let mut touched: Vec<String> = Vec::new();
    if let Some((p, fname, doc)) = prepared_cat {
        writes.push((p, format_catalog_string(&fname, &doc)));
        touched.push(fname);
    }
    if let Some((vp, out)) = prepared_vanilla {
        writes.push((vp, out));
        touched.push("logic/vanilla.json".to_string());
    }
    prepare_cascade_writes(&dir, &renames, cascade, cascade_world, &mut writes, &mut touched)?;
    commit_files(&writes)?;
    let dangling: Vec<Json> = scan_dangling_refs(&dir, &renames);

    Ok(Json::obj()
        .with("files", Json::strs(touched.iter().map(String::as_str)))
        .with("dangling_refs", Json::Arr(dangling)))
}

fn check_rename(dir: &P, fname: &str, locs: &[Json], idx: usize, new_name: &str) -> Res<()> {
    let old_name: &str = locs.get(idx).and_then(|r| r.get("name")).and_then(Json::as_str).unwrap_or("");
    if old_name == new_name {
        return Ok(());
    }
    if matches!(fname, "pots_remake.json" | "free_remake.json") {
        return Err(Error::Msg(format!("refused to rename row in {fname}: Archipelago requires fixed names")));
    }
    if locs.iter().enumerate().any(|(i, r)| i != idx && r.get("name").and_then(Json::as_str) == Some(new_name)) {
        return Err(Error::Msg(format!("{fname} already has a location named '{new_name}'")));
    }
    let retired: BS<String> = match fname {
        "rocks_catalog.json" => read_retire_set(dir, "rocks_catalog.json"),
        "locations.json" => read_retire_set(dir, "pots_catalog.json"),
        _ => BS::new(),
    };
    if retired.contains(old_name) {
        return Err(Error::Msg(format!("refused to rename retired row '{old_name}' in {fname}: unretire it first")));
    }
    Ok(())
}

pub fn apply_edits(override_dir: Option<&P>, body: &Json) -> Res<Json> {
    let _guard: MG<'static, ()> = write_lock();
    let dir: PB = data_dir(override_dir).ok_or_else(|| Error::Msg("ootrr data/ folder not found".into()))?;
    let edits: &[Json] = body.get("edits").and_then(Json::as_arr).ok_or_else(|| Error::Msg("edits array is missing".into()))?;
    if edits.is_empty() {
        return Ok(Json::obj()
            .with("updated", Json::Int(0))
            .with("files", Json::Arr(Vec::new()))
            .with("dangling_refs", Json::Arr(Vec::new())));
    }
    let cascade: bool = body.get("cascade").and_then(Json::as_bool).unwrap_or(false);
    let cascade_world: bool = body.get("cascade_world").and_then(Json::as_bool).unwrap_or(false);

    let mut by_file: BM<String, Vec<&Json>> = BM::new();
    for e in edits {
        let fname: &str = e.get("file").and_then(Json::as_str).ok_or_else(|| Error::Msg("edit missing file".into()))?;
        if !CATALOG_FILES.contains(&fname) {
            return Err(Error::Msg(format!("refused to edit {fname}: not a catalog file")));
        }
        by_file.entry(fname.to_string()).or_default().push(e);
    }

    let mut updated: i64 = 0;
    let mut touched: Vec<String> = Vec::new();
    let mut writes: Vec<(PB, String)> = Vec::new();
    let mut renames: Vec<(String, String)> = Vec::new();
    for (fname, list) in by_file {
        let p: PB = dir.join(&fname);
        let text: String = fs::read_to_string(&p)?;
        let mut doc: Json = json::parse(&text)?;
        let Some(Json::Obj(top)) = Some(&mut doc) else {
            continue;
        };
        let Some((_, Json::Arr(locs))) = top.iter_mut().find(|(k, _)| k == "locations") else {
            continue;
        };
        let mut changed_here: bool = false;
        for e in list {
            let Some(idx) = e.get("idx").and_then(Json::as_i64).and_then(|i| usize::try_from(i).ok()) else {
                continue;
            };
            if idx >= locs.len() {
                continue;
            }
            if let Some(nm) = e.get("name").and_then(Json::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                let old_name: String = locs[idx].get("name").and_then(Json::as_str).unwrap_or("").to_string();
                check_rename(&dir, &fname, locs, idx, nm)?;
                if !old_name.is_empty() && old_name != nm {
                    renames.push((old_name, nm.to_string()));
                }
            }
            let row: &mut Json = &mut locs[idx];
            for field in ["name", "area", "kind", "conf", "grade", "region", "rule", "vanilla", "item"] {
                if let Some(v) = e.get(field).and_then(Json::as_str) {
                    if !v.is_empty() || matches!(field, "grade" | "region" | "rule" | "item") {
                        if v.is_empty() && field != "item" {
                            if let Json::Obj(m) = row {
                                m.retain(|(k, _)| k != field);
                            }
                        } else {
                            row.put(field, v.into());
                        }
                        changed_here = true;
                    }
                }
            }
            if let Some(ver) = e.get("verified").and_then(Json::as_bool) {
                let mut ev: Vec<String> = row
                    .get("ev")
                    .and_then(Json::as_arr)
                    .unwrap_or(&[])
                    .iter()
                    .filter_map(Json::as_str)
                    .map(str::to_string)
                    .collect();
                if ver {
                    if !ev.iter().any(|x| x == "verified") {
                        ev.push("verified".into());
                    }
                    row.put("grade", "confirmed".into());
                } else {
                    ev.retain(|x| x != "verified");
                    if row.get("grade").and_then(Json::as_str) == Some("confirmed")
                        && let Json::Obj(m) = row
                    {
                        m.retain(|(k, _)| k != "grade");
                    }
                }
                row.put("ev", Json::strs(ev.iter().map(String::as_str)));
                changed_here = true;
            }
            updated += 1;
        }
        if changed_here {
            writes.push((p, format_catalog_string(&fname, &doc)));
            touched.push(fname);
        }
    }

    prepare_cascade_writes(&dir, &renames, cascade, cascade_world, &mut writes, &mut touched)?;
    commit_files(&writes)?;
    let dangling: Vec<Json> = scan_dangling_refs(&dir, &renames);

    Ok(Json::obj()
        .with("updated", Json::Int(updated))
        .with("files", Json::strs(touched.iter().map(String::as_str)))
        .with("dangling_refs", Json::Arr(dangling)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verification_status_matches_catalog_conventions() {
        let v: Json = Json::obj().with("conf", "item".into()).with("ev", Json::strs(["item", "n64:conf"]));
        assert!(is_verified(&v));
        assert_eq!(status_of(&v, true), "verified");

        let p: Json = Json::obj().with("conf", "pool".into()).with("ev", Json::strs(["pool"]));
        assert!(!is_verified(&p));
        assert_eq!(status_of(&p, false), "pooled");

        let g: Json = Json::obj().with("conf", "forced".into()).with("grade", "likely".into());
        assert!(!is_verified(&g));
        assert_eq!(status_of(&g, false), "likely");
    }

    #[test]
    fn associate_refs_adds_and_moves_hashes_atomically() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-editor-assoc-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("locations.json"),
            "{\"format\":1,\"locations\":[\n{\"name\":\"Pot 1\",\"area\":\"Kokiri Forest\",\"kind\":\"pot\",\"age\":\"adult\",\"refs\":[{\"hash\":\"100\",\"files\":[\"Banc/KokiriForest/KokiriForest_Adult_Dynamic.bcett.byml.zs\"]}]}\n,{\"name\":\"Pot 2\",\"area\":\"Kokiri Forest\",\"kind\":\"pot\",\"age\":\"both\",\"refs\":[{\"hash\":\"200\",\"files\":[\"Banc/KokiriForest/KokiriForest_Child_Dynamic.bcett.byml.zs\"]}]}\n]}\n",
        )
        .unwrap();

        let req: Json = json::parse(
            r#"{"file":"locations.json","idx":0,"add_refs":[{"hash":"200","files":["Banc/KokiriForest/KokiriForest_Child_Dynamic.bcett.byml.zs"]}],"remove_from":[{"idx":1,"hash":"200"}],"age":"both"}"#,
        )
        .unwrap();
        let res: Json = associate_refs(Some(&dir), &req).unwrap();
        assert_eq!(res.get("refs").and_then(Json::as_arr).unwrap().len(), 2);

        let saved: Json = json::parse(&fs::read_to_string(dir.join("locations.json")).unwrap()).unwrap();
        let locs: &[Json] = saved.get("locations").and_then(Json::as_arr).unwrap();
        assert_eq!(locs[0].get("age").and_then(Json::as_str), Some("both"));
        assert_eq!(locs[0].get("refs").and_then(Json::as_arr).unwrap().len(), 2);
        assert_eq!(locs[1].get("refs").and_then(Json::as_arr).unwrap().len(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn associate_refs_rejects_multi_ref_in_single_ref_catalog() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-editor-single-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("pots_remake.json"),
            "{\"format\":1,\"locations\":[{\"name\":\"Remake Pot\",\"refs\":[{\"hash\":\"100\",\"files\":[\"a.zs\"]}]}]}\n",
        )
        .unwrap();
        let req: Json = json::parse(
            r#"{"file":"pots_remake.json","idx":0,"add_refs":[{"hash":"200","files":["b.zs"]}]}"#,
        )
        .unwrap();
        assert!(associate_refs(Some(&dir), &req).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_location_and_retire_round_trip() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-editor-create-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("locations.json"),
            "{\"format\":1,\"locations\":[\n{\"name\":\"Existing Pot\",\"area\":\"Kokiri Forest\",\"kind\":\"pot\",\"vanilla\":\"Rupee (1)\",\"item\":\"Obj_Rupee_Green\",\"conf\":\"forced\",\"folder\":\"KokiriForest\",\"via\":\"drop\",\"age\":\"both\",\"refs\":[{\"hash\":\"100\",\"files\":[\"a.zs\"]}],\"ev\":[\"item\"]},\n{\"name\":\"Existing Chest\",\"area\":\"Kokiri Forest\",\"kind\":\"chest\",\"vanilla\":\"Rupee (1)\",\"item\":\"Obj_Rupee_Green\",\"conf\":\"forced\",\"folder\":\"KokiriForest\",\"via\":\"drop\",\"age\":\"both\",\"refs\":[{\"hash\":\"105\",\"files\":[\"a.zs\"]}],\"ev\":[\"item\"]}\n]}\n",
        )
        .unwrap();
        fs::write(dir.join("pots_catalog.json"), "{\"format\":1,\"retire\":[],\"locations\":[]}\n").unwrap();
        fs::write(dir.join("pots_remake.json"), "{\"format\":1,\"locations\":[]}\n").unwrap();

        let dup: Json = json::parse(
            r#"{"file":"locations.json","name":"Existing Pot","area":"Kokiri Forest","kind":"pot","folder":"KokiriForest","refs":[{"hash":"200","files":["b.zs"]}]}"#,
        )
        .unwrap();
        assert!(create_location(Some(&dir), &dup).is_err());

        let bad_remake: Json = json::parse(
            r#"{"file":"pots_remake.json","name":"Bad Remake","area":"Kokiri Forest","kind":"chest","folder":"KokiriForest","refs":[{"hash":"202","files":["b.zs"]}]}"#,
        )
        .unwrap();
        assert!(create_location(Some(&dir), &bad_remake).is_err());

        let good_remake: Json = json::parse(
            r#"{"file":"pots_remake.json","name":"Good Remake Pot","area":"Kokiri Forest","kind":"pot","folder":"KokiriForest","region":"Kokiri Forest","rule":"True","refs":[{"hash":"203","files":["b.zs"]}]}"#,
        )
        .unwrap();
        assert!(create_location(Some(&dir), &good_remake).is_ok());

        let req: Json = json::parse(
            r#"{"file":"locations.json","name":"Brand New Pot","area":"Kokiri Forest","kind":"pot","vanilla":"Rupee (1)","item":"Obj_Rupee_Green","folder":"KokiriForest","age":"both","refs":[{"hash":"200","files":["b.zs"]},{"hash":"201","files":["c.zs"]}]}"#,
        )
        .unwrap();
        let created: Json = create_location(Some(&dir), &req).unwrap();
        assert_eq!(created.get("idx").and_then(Json::as_i64), Some(2));
        assert_eq!(created.get("name").and_then(Json::as_str), Some("Brand New Pot"));

        let bad_ret_chest: Json = json::parse(r#"{"file":"locations.json","name":"Existing Chest","retired":true}"#).unwrap();
        assert!(set_retired(Some(&dir), &bad_ret_chest).is_err());
        let bad_ret_remake: Json = json::parse(r#"{"file":"pots_remake.json","name":"Good Remake Pot","retired":true}"#).unwrap();
        assert!(set_retired(Some(&dir), &bad_ret_remake).is_err());

        let ret_on: Json = json::parse(r#"{"file":"locations.json","name":"Brand New Pot","retired":true}"#).unwrap();
        let r1: Json = set_retired(Some(&dir), &ret_on).unwrap();
        assert_eq!(r1.get("file").and_then(Json::as_str), Some("pots_catalog.json"));
        assert_eq!(r1.get("retired").and_then(Json::as_bool), Some(true));
        assert_eq!(r1.get("retire_count").and_then(Json::as_i64), Some(1));

        let cat: Json = catalog(Some(&dir)).unwrap();
        let rows: &[Json] = cat.get("rows").and_then(Json::as_arr).unwrap();
        let found: &Json = rows.iter().find(|r| r.get("name").and_then(Json::as_str) == Some("Brand New Pot")).unwrap();
        assert_eq!(found.get("retired").and_then(Json::as_bool), Some(true));
        assert_eq!(found.get("can_retire").and_then(Json::as_bool), Some(true));
        assert_eq!(found.get("status").and_then(Json::as_str), Some("retired"));

        let ret_off: Json = json::parse(r#"{"file":"locations.json","name":"Brand New Pot","retired":false}"#).unwrap();
        let r2: Json = set_retired(Some(&dir), &ret_off).unwrap();
        assert_eq!(r2.get("retired").and_then(Json::as_bool), Some(false));
        assert_eq!(r2.get("retire_count").and_then(Json::as_i64), Some(0));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn update_vanilla_writes_catalog_and_vanilla_json() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-editor-vanilla-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("logic")).unwrap();
        fs::write(
            dir.join("locations.json"),
            "{\"format\":1,\"locations\":[\n{\"name\":\"KF Pot 1\",\"area\":\"Kokiri Forest\",\"kind\":\"pot\",\"vanilla\":\"Rupee (1)\",\"item\":\"Obj_Rupee_Green\",\"refs\":[{\"hash\":\"100\",\"files\":[\"a.zs\"]}]}\n]}\n",
        )
        .unwrap();
        fs::write(
            dir.join("logic/vanilla.json"),
            "{\n  \"locations\": {\n    \"KF Pot 1\": \"Rupee (1)\"\n  }\n}\n",
        )
        .unwrap();

        let req: Json = json::parse(
            r#"{"catalog":{"file":"locations.json","idx":0,"vanilla":"Rupee (5)","item":"Obj_Rupee_Blue"},"vanilla_json":{"name":"KF Pot 1","vanilla":"Rupee (5)"}}"#,
        )
        .unwrap();
        let res: Json = update_vanilla(Some(&dir), &req).unwrap();
        let files: Vec<&str> = res.get("files").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).collect();
        assert!(files.contains(&"locations.json") && files.contains(&"logic/vanilla.json"));

        let saved_cat: Json = json::parse(&fs::read_to_string(dir.join("locations.json")).unwrap()).unwrap();
        let row: &Json = &saved_cat.get("locations").and_then(Json::as_arr).unwrap()[0];
        assert_eq!(row.get("vanilla").and_then(Json::as_str), Some("Rupee (5)"));
        assert_eq!(row.get("item").and_then(Json::as_str), Some("Obj_Rupee_Blue"));

        let saved_v: Json = json::parse(&fs::read_to_string(dir.join("logic/vanilla.json")).unwrap()).unwrap();
        assert_eq!(saved_v.get("locations").and_then(|l| l.get("KF Pot 1")).and_then(Json::as_str), Some("Rupee (5)"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_guards_against_duplicates_remake_and_retired() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-editor-rename-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("locations.json"),
            "{\"format\":1,\"locations\":[\n{\"name\":\"Pot A\",\"area\":\"Kokiri Forest\",\"kind\":\"pot\",\"refs\":[{\"hash\":\"100\",\"files\":[\"a.zs\"]}]},\n{\"name\":\"Pot B\",\"area\":\"Kokiri Forest\",\"kind\":\"pot\",\"refs\":[{\"hash\":\"101\",\"files\":[\"a.zs\"]}]}\n]}\n",
        )
        .unwrap();
        fs::write(dir.join("pots_catalog.json"), "{\"format\":1,\"retire\":[\"Pot B\"],\"locations\":[]}\n").unwrap();
        fs::write(
            dir.join("pots_remake.json"),
            "{\"format\":1,\"locations\":[{\"name\":\"Remake Pot 1\",\"area\":\"Kokiri Forest\",\"kind\":\"pot\",\"region\":\"KF\",\"rule\":\"True\",\"refs\":[{\"hash\":\"200\",\"files\":[\"a.zs\"]}]}]}\n",
        )
        .unwrap();

        let dup: Json = json::parse(r#"{"edits":[{"file":"locations.json","idx":0,"name":"Pot B"}]}"#).unwrap();
        assert!(apply_edits(Some(&dir), &dup).is_err());

        let ret: Json = json::parse(r#"{"edits":[{"file":"locations.json","idx":1,"name":"Pot C"}]}"#).unwrap();
        assert!(apply_edits(Some(&dir), &ret).is_err());

        let rem: Json = json::parse(r#"{"edits":[{"file":"pots_remake.json","idx":0,"name":"Remake Pot Renamed"}]}"#).unwrap();
        assert!(apply_edits(Some(&dir), &rem).is_err());

        let dup_v: Json = json::parse(r#"{"catalog":{"file":"locations.json","idx":0,"name":"Pot B"}}"#).unwrap();
        assert!(update_vanilla(Some(&dir), &dup_v).is_err());

        let ok_ed: Json = json::parse(r#"{"edits":[{"file":"locations.json","idx":0,"name":"Pot A2"}]}"#).unwrap();
        assert!(apply_edits(Some(&dir), &ok_ed).is_ok());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_area_updates_all_catalogs_and_rolls_back_on_failure() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-editor-area-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let locs_orig: &str = "{\"format\":1,\"locations\":[\n{\"name\":\"Zoras River Chest\",\"area\":\"Zoras River\",\"kind\":\"chest\",\"refs\":[]}\n]}\n";
        let pots_orig: &str = "{\"format\":1,\"retire\":[],\"locations\":[\n{\"name\":\"Zoras River Pot 1\",\"area\":\"Zoras River\",\"kind\":\"pot\",\"refs\":[]},\n{\"name\":\"Other Pot\",\"area\":\"Kokiri Forest\",\"kind\":\"pot\",\"refs\":[]}\n]}\n";
        let rem_orig: &str = "{\"format\":1,\"locations\":[\n{\"name\":\"Remake ZR Pot\",\"area\":\"Zoras River\",\"kind\":\"pot\",\"refs\":[]}\n]}\n";
        fs::write(dir.join("locations.json"), locs_orig).unwrap();
        fs::write(dir.join("pots_catalog.json"), pots_orig).unwrap();
        fs::write(dir.join("pots_remake.json"), rem_orig).unwrap();

        assert!(rename_area(&dir, "", "Zora's River").is_err());
        assert!(rename_area(&dir, "Zoras River", "Zoras River").is_err());

        let mut calls: usize = 0;
        let fail_res: Hr<Json> = rename_area_with(&dir, "Zoras River", "Zora's River", |src, dst| {
            calls += 1;
            if calls == 2 {
                Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "simulated fail"))
            } else {
                fs::rename(src, dst)
            }
        });
        assert!(fail_res.is_err());
        assert_eq!(fs::read_to_string(dir.join("locations.json")).unwrap(), locs_orig);
        assert_eq!(fs::read_to_string(dir.join("pots_catalog.json")).unwrap(), pots_orig);
        assert_eq!(fs::read_to_string(dir.join("pots_remake.json")).unwrap(), rem_orig);

        let ok: Json = rename_area(&dir, "Zoras River", "Zora's River").unwrap();
        assert_eq!(ok.get("ok").and_then(Json::as_bool), Some(true));
        assert_eq!(ok.get("updated").and_then(Json::as_i64), Some(3));
        assert_eq!(ok.get("files").and_then(Json::as_arr).unwrap().len(), 3);

        let saved_rem: Json = json::parse(&fs::read_to_string(dir.join("pots_remake.json")).unwrap()).unwrap();
        let rem_row: &Json = &saved_rem.get("locations").and_then(Json::as_arr).unwrap()[0];
        assert_eq!(rem_row.get("area").and_then(Json::as_str), Some("Zora's River"));
        assert_eq!(rem_row.get("name").and_then(Json::as_str), Some("Remake ZR Pot"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_location_and_associate_refs_prune_unmatched_arrays() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-editor-prune-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("locations.json"),
            concat!(
                "{\"format\":1,\"locations\":[],\n",
                "\"unmatched_oot\":[\n",
                "{\"name\":\"New Pot 1\",\"area\":\"Kokiri Forest\",\"kind\":\"pot\"},\n",
                "{\"name\":\"Keep Unmatched\",\"area\":\"Kokiri Forest\",\"kind\":\"pot\"}\n",
                "],\n",
                "\"unmatched_remake\":[\n",
                "{\"folder\":\"KokiriForest\",\"kind\":\"pot\",\"refs\":[{\"hash\":\"501\",\"files\":[\"a.zs\"]}]},\n",
                "{\"folder\":\"KokiriForest\",\"kind\":\"pot\",\"refs\":[{\"hash\":\"502\",\"files\":[\"a.zs\"]},{\"hash\":\"503\",\"files\":[\"b.zs\"]}]}\n",
                "]}\n"
            ),
        )
        .unwrap();
        fs::write(dir.join("pots_catalog.json"), "{\"format\":1,\"retire\":[],\"locations\":[]}\n").unwrap();

        let create_req: Json = json::parse(
            r#"{"file":"pots_catalog.json","name":"New Pot 1","area":"Kokiri Forest","kind":"pot","folder":"KokiriForest","refs":[{"hash":"501","files":["a.zs"]}]}"#,
        )
        .unwrap();
        create_location(Some(&dir), &create_req).unwrap();

        let after_create: Json = json::parse(&fs::read_to_string(dir.join("locations.json")).unwrap()).unwrap();
        let uo: &[Json] = after_create.get("unmatched_oot").and_then(Json::as_arr).unwrap();
        assert_eq!(uo.len(), 1);
        assert_eq!(uo[0].get("name").and_then(Json::as_str), Some("Keep Unmatched"));
        let ur: &[Json] = after_create.get("unmatched_remake").and_then(Json::as_arr).unwrap();
        assert_eq!(ur.len(), 1);
        assert_eq!(ur[0].get("refs").and_then(Json::as_arr).unwrap().len(), 2);

        let assoc_req: Json = json::parse(
            r#"{"file":"pots_catalog.json","idx":0,"add_refs":[{"hash":"502","files":["a.zs"]}]}"#,
        )
        .unwrap();
        associate_refs(Some(&dir), &assoc_req).unwrap();

        let after_assoc1: Json = json::parse(&fs::read_to_string(dir.join("locations.json")).unwrap()).unwrap();
        let ur1: &[Json] = after_assoc1.get("unmatched_remake").and_then(Json::as_arr).unwrap();
        assert_eq!(ur1.len(), 1);
        assert_eq!(ur1[0].get("refs").and_then(Json::as_arr).unwrap().len(), 1);

        let assoc_req2: Json = json::parse(
            r#"{"file":"pots_catalog.json","idx":0,"add_refs":[{"hash":"503","files":["b.zs"]}]}"#,
        )
        .unwrap();
        associate_refs(Some(&dir), &assoc_req2).unwrap();

        let after_assoc2: Json = json::parse(&fs::read_to_string(dir.join("locations.json")).unwrap()).unwrap();
        let ur2: &[Json] = after_assoc2.get("unmatched_remake").and_then(Json::as_arr).unwrap();
        assert_eq!(ur2.len(), 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dangling_refs_detected_and_cascaded_while_ap_locked_refused() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-editor-dangling-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("logic").join("World").join("Overworld")).unwrap();
        fs::write(
            dir.join("locations.json"),
            "{\"format\":1,\"locations\":[\n{\"name\":\"Old Spot\",\"area\":\"Kokiri Forest\",\"kind\":\"chest\",\"refs\":[{\"hash\":\"100\",\"files\":[\"a.zs\"]}]},\n{\"name\":\"Old Spot 2\",\"area\":\"Kokiri Forest\",\"kind\":\"chest\",\"refs\":[{\"hash\":\"101\",\"files\":[\"a.zs\"]}]}\n]}\n",
        )
        .unwrap();
        fs::write(
            dir.join("free_remake.json"),
            "{\"format\":1,\"locations\":[{\"name\":\"AP Locked Free\",\"area\":\"Kokiri Forest\",\"kind\":\"freestanding\",\"via\":\"actor\",\"region\":\"KF\",\"rule\":\"True\",\"refs\":[{\"hash\":\"300\",\"files\":[\"a.zs\"]}]}]}\n",
        )
        .unwrap();
        fs::write(
            dir.join("logic/vanilla.json"),
            "{\"format\":1,\"locations\":{\"Old Spot\":\"Rupee (1)\",\"Old Spot 2\":\"Rupee (5)\"}}\n",
        )
        .unwrap();
        fs::write(
            dir.join("remake_vanilla.json"),
            "{\"format\":1,\"locations\":{\"Old Spot\":\"Rupees (5)\",\"Old Spot 2\":\"Rupees (20)\"}}\n",
        )
        .unwrap();
        fs::write(
            dir.join("tracker_targets.json"),
            "{\"format\":1,\"targets\":[{\"id\":\"chest:100\",\"ootr\":\"Old Spot\"},{\"id\":\"chest:101\",\"ootr\":\"Old Spot 2\"}]}\n",
        )
        .unwrap();
        fs::write(
            dir.join("logic/World/Overworld/Kokiri Forest.json"),
            "[{\"region_name\":\"Kokiri Forest\",\"locations\":{\"Old Spot\":\"True\",\"Old Spot 2\":\"True\"}}]\n",
        )
        .unwrap();

        let ap_err: Json = json::parse(r#"{"edits":[{"file":"free_remake.json","idx":0,"name":"Renamed Free"}]}"#).unwrap();
        assert!(apply_edits(Some(&dir), &ap_err).is_err());

        let rename_only: Json = json::parse(r#"{"edits":[{"file":"locations.json","idx":0,"name":"New Spot"}]}"#).unwrap();
        let res1: Json = apply_edits(Some(&dir), &rename_only).unwrap();
        let d1: Vec<(&str, i64)> = res1
            .get("dangling_refs")
            .and_then(Json::as_arr)
            .unwrap()
            .iter()
            .map(|x| (x.get("file").and_then(Json::as_str).unwrap(), x.get("count").and_then(Json::as_i64).unwrap()))
            .collect();
        assert!(d1.contains(&("logic/vanilla.json", 1)), "{d1:?}");
        assert!(d1.contains(&("remake_vanilla.json", 1)), "{d1:?}");
        assert!(d1.contains(&("tracker_targets.json", 1)), "{d1:?}");
        assert!(d1.contains(&("logic/World/Overworld/Kokiri Forest.json", 1)), "{d1:?}");

        let cascade_req: Json = json::parse(r#"{"edits":[{"file":"locations.json","idx":1,"name":"New Spot 2"}],"cascade":true}"#).unwrap();
        let res2: Json = apply_edits(Some(&dir), &cascade_req).unwrap();
        let d2: Vec<&str> = res2
            .get("dangling_refs")
            .and_then(Json::as_arr)
            .unwrap()
            .iter()
            .filter_map(|x| x.get("file").and_then(Json::as_str))
            .collect();
        assert!(!d2.contains(&"tracker_targets.json"), "{d2:?}");
        assert!(!d2.contains(&"remake_vanilla.json"), "{d2:?}");
        assert!(d2.contains(&"logic/World/Overworld/Kokiri Forest.json"), "{d2:?}");

        let tt: Json = json::parse(&fs::read_to_string(dir.join("tracker_targets.json")).unwrap()).unwrap();
        assert_eq!(tt.get("targets").and_then(Json::as_arr).unwrap()[1].get("ootr").and_then(Json::as_str), Some("New Spot 2"));
        let rv: Json = json::parse(&fs::read_to_string(dir.join("remake_vanilla.json")).unwrap()).unwrap();
        assert_eq!(rv.get("locations").and_then(|l| l.get("New Spot 2")).and_then(Json::as_str), Some("Rupees (20)"));

        let _ = fs::remove_dir_all(&dir);
    }
}
