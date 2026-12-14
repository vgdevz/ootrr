use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::{Path as P, PathBuf as PB};
use std::sync::{Mutex as Mx, MutexGuard as MG};

use ootrr_core::error::{Error, Res};
use ootrr_core::json::{self, Json};
use ootrr_core::pot_slice::data::Kind;
use ootrr_core::rule_ast::parse_rule;

use crate::drops::ItemLookup;
use crate::logic_edit::{self, LocHit, LogicIndex, WorldEdits};

pub fn uses_world_logic(fname: &str) -> bool {
    matches!(fname, "locations.json" | "pots_catalog.json")
}

fn read_vanilla_map(dir: &P) -> BM<String, String> {
    let p: PB = dir.join("logic").join("vanilla.json");
    let Ok(text) = fs::read_to_string(&p) else {
        return BM::new();
    };
    let Ok(doc) = json::parse(&text) else {
        return BM::new();
    };
    let mut out: BM<String, String> = BM::new();
    if let Some(Json::Obj(locs)) = doc.get("locations") {
        for (k, v) in locs {
            if let Some(s) = v.as_str() {
                out.insert(k.clone(), s.to_string());
            }
        }
    }
    out
}

struct VanillaEdits {
    path: PB,
    doc: Option<Json>,
    dirty: bool,
}

impl VanillaEdits {
    fn load(dir: &P) -> Res<VanillaEdits> {
        let path: PB = dir.join("logic").join("vanilla.json");
        if !path.is_file() {
            return Ok(VanillaEdits { path, doc: None, dirty: false });
        }
        let text: String = fs::read_to_string(&path)?;
        let doc: Json = json::parse(&text)?;
        Ok(VanillaEdits { path, doc: Some(doc), dirty: false })
    }

    fn is_loaded(&self) -> bool {
        self.doc.is_some()
    }

    fn locs_mut(&mut self) -> Res<Option<&mut Vec<(String, Json)>>> {
        let Some(doc) = self.doc.as_mut() else {
            return Ok(None);
        };
        let Json::Obj(top) = doc else {
            return Err(Error::Msg("logic/vanilla.json: top-level JSON is not an object".into()));
        };
        let Some((_, Json::Obj(locs))) = top.iter_mut().find(|(k, _)| k == "locations") else {
            return Err(Error::Msg("logic/vanilla.json: missing locations object".into()));
        };
        Ok(Some(locs))
    }

    fn set_item(&mut self, name: &str, vanilla: &str) -> Res<bool> {
        let v: &str = vanilla.trim();
        if name.is_empty() || v.is_empty() {
            return Ok(false);
        }
        let Some(locs) = self.locs_mut()? else {
            return Ok(false);
        };
        if let Some((_, cur)) = locs.iter_mut().find(|(k, _)| k == name) {
            if cur.as_str() == Some(v) {
                return Ok(false);
            }
            *cur = v.into();
        } else {
            locs.push((name.to_string(), v.into()));
        }
        self.dirty = true;
        Ok(true)
    }

    fn edit_item(&mut self, old_name: &str, new_name: &str, new_vanilla: Option<&str>) -> Res<bool> {
        let Some(locs) = self.locs_mut()? else {
            return Ok(false);
        };
        let nv: Option<&str> = new_vanilla.map(str::trim).filter(|s| !s.is_empty());
        let old_pos: Option<usize> = locs.iter().position(|(k, _)| k == old_name);
        let new_pos: Option<usize> = locs.iter().position(|(k, _)| k == new_name);

        if old_name != new_name {
            match (old_pos, new_pos) {
                (Some(oi), None) => {
                    locs[oi].0 = new_name.to_string();
                    if let Some(v) = nv {
                        locs[oi].1 = v.into();
                    }
                    self.dirty = true;
                    return Ok(true);
                }
                (Some(_), Some(_)) => {
                    return Err(Error::Msg(format!(
                        "cannot rename '{old_name}' to '{new_name}' in logic/vanilla.json: '{new_name}' already exists"
                    )));
                }
                (None, Some(ni)) => {
                    if let Some(v) = nv
                        && locs[ni].1.as_str() != Some(v)
                    {
                        locs[ni].1 = v.into();
                        self.dirty = true;
                        return Ok(true);
                    }
                    return Ok(false);
                }
                (None, None) => {
                    if let Some(v) = nv {
                        locs.push((new_name.to_string(), v.into()));
                        self.dirty = true;
                        return Ok(true);
                    }
                    return Ok(false);
                }
            }
        }

        if let Some(v) = nv {
            if let Some(oi) = old_pos {
                if locs[oi].1.as_str() != Some(v) {
                    locs[oi].1 = v.into();
                    self.dirty = true;
                    return Ok(true);
                }
            } else {
                locs.push((new_name.to_string(), v.into()));
                self.dirty = true;
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn write_if_dirty(&self) -> Res<Option<String>> {
        if !self.dirty {
            return Ok(None);
        }
        let Some(doc) = self.doc.as_ref() else {
            return Ok(None);
        };
        let mut out: String = String::new();
        format_vanilla_json(doc, &mut out);
        out.push('\n');
        logic_edit::write_atomic(&self.path, &out)?;
        Ok(Some("logic/vanilla.json".to_string()))
    }
}

static WRITE_LOCK: Mx<()> = Mx::new(());

pub(crate) fn write_lock() -> MG<'static, ()> {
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
    let manifest_parent: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("..").join("data");
    if manifest_parent.is_dir() {
        return Some(manifest_parent);
    }
    if let Ok(cwd) = std::env::current_dir() {
        let d: PB = cwd.join("data");
        if d.is_dir() {
            return Some(d);
        }
    }
    None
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
    let world_locs: BM<String, crate::world_logic::Placed> = crate::world_logic::all_locations(&dir);
    let logic_idx: LogicIndex = LogicIndex::load(&dir).unwrap_or_default();
    let vanilla_map: BM<String, String> = read_vanilla_map(&dir);
    let item_lookup: ItemLookup = ItemLookup::load(Some(&dir));

    for fname in CATALOG_FILES {
        let p: PB = dir.join(fname);
        let Ok(text) = fs::read_to_string(&p) else {
            continue;
        };
        let Ok(doc) = json::parse(&text) else {
            continue;
        };
        files_read.push(fname.to_string());
        let is_world: bool = uses_world_logic(fname);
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
            let wl: Option<&crate::world_logic::Placed> = world_locs.get(name);
            let hit: Option<&LocHit> = if is_world { logic_idx.by_location.get(name).and_then(|v| v.first()) } else { None };
            let eff_region: &str = if !s("region").is_empty() {
                s("region")
            } else {
                hit.map(|h| h.region.as_str()).unwrap_or("")
            };
            let eff_rule: &str = if !s("rule").is_empty() {
                s("rule")
            } else {
                hit.map(|h| h.rule.as_str()).unwrap_or("")
            };
            let logic_file: &str = hit.map(|h| h.file.as_str()).unwrap_or_else(|| wl.map_or("", |p| p.file.as_str()));
            let vanilla_json: &str = if is_world { vanilla_map.get(name).map(String::as_str).unwrap_or("") } else { "" };
            rows.push(
                Json::obj()
                    .with("file", fname.into())
                    .with("idx", Json::Int(idx as i64))
                    .with("name", name.into())
                    .with("area", s("area").into())
                    .with("kind", kind.into())
                    .with("vanilla", s("vanilla").into())
                    .with("vanilla_json", vanilla_json.into())
                    .with("item", s("item").into())
                    .with("via", s("via").into())
                    .with("conf", s("conf").into())
                    .with("grade", s("grade").into())
                    .with("folder", s("folder").into())
                    .with("age", s("age").into())
                    .with("region", eff_region.into())
                    .with("rule", eff_rule.into())
                    .with("logic_file", logic_file.into())
                    .with("logic_linked", is_world.into())
                    .with("logic_region", wl.map_or("", |p| p.region.as_str()).into())
                    .with("logic_rule", wl.map_or("", |p| p.rule.as_str()).into())
                    .with("ev", Json::Arr(ev))
                    .with("hashes", Json::Arr(hashes))
                    .with("verified", verified.into())
                    .with("can_retire", can_retire.into())
                    .with("retired", retired.into())
                    .with("status", status.into()),
            );
        }
    }

    let regions: Vec<Json> = logic_idx
        .regions
        .iter()
        .map(|r| {
            Json::obj()
                .with("name", r.name.as_str().into())
                .with("file", r.file.as_str().into())
                .with("scene", r.scene.as_str().into())
                .with("dungeon", r.dungeon.as_str().into())
        })
        .collect();
    let vanilla_items: Vec<Json> = item_lookup.all_items.iter().map(|s| s.as_str().into()).collect();

    Ok(Json::obj()
        .with("data_dir", dir.to_string_lossy().as_ref().into())
        .with("files", Json::strs(files_read.iter().map(String::as_str)))
        .with("regions", Json::Arr(regions))
        .with("vanilla_items", Json::Arr(vanilla_items))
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

fn write_catalog_doc(p: &P, fname: &str, doc: &Json) -> Res<()> {
    let mut out: String = String::new();
    format_catalog(fname, doc, &mut out);
    out.push('\n');
    let tmp: PB = p.with_extension(format!("json.{}.tmp", std::process::id()));
    fs::write(&tmp, out.as_bytes())?;
    fs::rename(&tmp, p)?;
    Ok(())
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

    write_catalog_doc(&p, fname, &doc)?;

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

    let is_world: bool = uses_world_logic(fname);
    let sync_logic: bool = is_world && body.get("sync_logic").and_then(Json::as_bool).unwrap_or(true);
    let sync_vanilla: bool = is_world && body.get("sync_vanilla").and_then(Json::as_bool).unwrap_or(true);
    let mut world_edits: WorldEdits = WorldEdits::load(&dir)?;
    let mut vanilla_edits: VanillaEdits = VanillaEdits::load(&dir)?;

    if !is_world {
        if !rule.is_empty() {
            parse_rule(rule).map_err(|e| Error::Msg(format!("invalid logic rule '{rule}': {e}")))?;
        }
        if !region.is_empty() && !world_edits.is_empty() && world_edits.find_region_file(region)?.is_none() {
            return Err(Error::Msg(format!("logic region '{region}' not found in data/logic/World")));
        }
    }

    let has_explicit_logic: bool = fname == "locations.json"
        && body
            .get("logic")
            .and_then(|lg| lg.get("rule"))
            .and_then(Json::as_str)
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());

    let resolved_region: Option<String> = if is_world && sync_logic && !has_explicit_logic && !world_edits.is_empty() {
        let target: String = if !region.is_empty() {
            region.to_string()
        } else {
            world_edits
                .default_region_for_area(area, folder)?
                .ok_or_else(|| Error::Msg(format!("could not determine default logic region for area '{area}'; specify a region")))?
        };
        world_edits.add_location(name, &target, rule)?;
        Some(target)
    } else {
        None
    };

    if is_world && sync_vanilla && !vanilla.is_empty() && vanilla_edits.is_loaded() {
        vanilla_edits.set_item(name, vanilla)?;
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
    if !is_world && !region.is_empty() {
        row.put("region", region.into());
    }
    if !is_world && !rule.is_empty() {
        row.put("rule", rule.into());
    }
    row.put("refs", Json::Arr(new_refs.clone()));
    row.put("ev", Json::strs(ev.iter().map(String::as_str)));
    if !grade.is_empty() {
        row.put("grade", grade.into());
    }

    let pending_logic: Option<crate::world_logic::PendingWrite> = if fname == "locations.json"
        && let Some(lg) = body.get("logic")
        && let Some(r_str) = lg.get("rule").and_then(Json::as_str).map(str::trim).filter(|s| !s.is_empty())
    {
        let mut req: Json = Json::obj()
            .with("name", name.into())
            .with("rule", r_str.into());
        if let Some(f) = lg.get("file").and_then(Json::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            req.put("file", f.into());
        }
        if let Some(reg) = lg.get("region").and_then(Json::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            req.put("region", reg.into());
        }
        Some(crate::world_logic::prepare_set_rule(&dir, &req)?)
    } else {
        None
    };

    let new_idx: usize = locs.len();
    locs.push(row);
    write_catalog_doc(&p, fname, &doc)?;
    let logic_res: Option<Json> = match pending_logic {
        Some(pw) => Some(pw.commit()?),
        None => None,
    };

    let mut touched: Vec<String> = vec![fname.to_string()];
    if let Some(ref lr) = logic_res
        && let Some(f) = lr.get("file").and_then(Json::as_str)
    {
        touched.push(f.to_string());
    }
    for w in world_edits.prepared() {
        logic_edit::write_atomic(&w.path, &w.text)?;
        touched.push(w.rel);
    }
    if let Some(vf) = vanilla_edits.write_if_dirty()? {
        touched.push(vf);
    }

    let mut out: Json = Json::obj()
        .with("file", fname.into())
        .with("files", Json::strs(touched.iter().map(String::as_str)))
        .with("idx", Json::Int(new_idx as i64))
        .with("name", name.into())
        .with("refs", Json::Arr(new_refs));
    if let Some(lr) = logic_res {
        out.put("logic", lr);
    }
    if let Some(reg) = resolved_region {
        out.put("region", reg.into());
    }
    Ok(out)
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

pub fn update_vanilla(override_dir: Option<&P>, body: &Json) -> Res<Json> {
    let _guard: MG<'static, ()> = write_lock();
    let dir: PB = data_dir(override_dir).ok_or_else(|| Error::Msg("ootrr data/ folder not found".into()))?;
    let mut prepared_cat: Option<(PB, String, Json)> = None;
    let mut prepared_vanilla: Option<(PB, String)> = None;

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
        if let Some(nm) = cat.get("name").and_then(Json::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            check_rename(&dir, &fname, locs, idx, nm)?;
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

    let mut touched: Vec<String> = Vec::new();
    if let Some((p, fname, doc)) = prepared_cat {
        write_catalog_doc(&p, &fname, &doc)?;
        touched.push(fname);
    }
    if let Some((vp, out)) = prepared_vanilla {
        let tmp: PB = vp.with_extension(format!("json.{}.tmp", std::process::id()));
        fs::write(&tmp, out.as_bytes())?;
        fs::rename(&tmp, &vp)?;
        touched.push("logic/vanilla.json".to_string());
    }

    Ok(Json::obj().with("files", Json::strs(touched.iter().map(String::as_str))))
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

fn check_kind_for_file(fname: &str, kind: &str) -> Res<()> {
    let ok: bool = match fname {
        "pots_catalog.json" => Kind::of(kind).is_some(),
        "pots_remake.json" => matches!(Kind::of(kind), Some(Kind::Pot | Kind::Crate | Kind::Flying)),
        "free_remake.json" => kind == "freestanding",
        "rocks_catalog.json" => Kind::of(kind).is_some_and(Kind::wild),
        _ => true,
    };
    if ok {
        Ok(())
    } else {
        Err(Error::Msg(format!("{fname} does not support kind '{kind}'")))
    }
}

pub fn apply_edits(override_dir: Option<&P>, body: &Json) -> Res<Json> {
    let _guard: MG<'static, ()> = write_lock();
    let dir: PB = data_dir(override_dir).ok_or_else(|| Error::Msg("ootrr data/ folder not found".into()))?;
    let edits: &[Json] = body.get("edits").and_then(Json::as_arr).ok_or_else(|| Error::Msg("edits array is missing".into()))?;
    if edits.is_empty() {
        return Ok(Json::obj().with("updated", Json::Int(0)).with("files", Json::Arr(Vec::new())));
    }

    let mut by_file: BM<String, Vec<&Json>> = BM::new();
    for e in edits {
        let fname: &str = e.get("file").and_then(Json::as_str).ok_or_else(|| Error::Msg("edit missing file".into()))?;
        if !CATALOG_FILES.contains(&fname) {
            return Err(Error::Msg(format!("refused to edit {fname}: not a catalog file")));
        }
        by_file.entry(fname.to_string()).or_default().push(e);
    }

    let mut world_edits: WorldEdits = WorldEdits::load(&dir)?;
    let mut vanilla_edits: VanillaEdits = VanillaEdits::load(&dir)?;
    let top_sync_logic: Option<bool> = body.get("sync_logic").and_then(Json::as_bool);
    let top_sync_vanilla: Option<bool> = body.get("sync_vanilla").and_then(Json::as_bool);

    let mut updated: i64 = 0;
    let mut prepared_cats: Vec<(PB, String, Json)> = Vec::new();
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
        let is_world: bool = uses_world_logic(&fname);
        let mut changed_here: bool = false;
        let mut renames: Vec<(String, String)> = Vec::new();
        for e in list {
            let Some(idx) = e.get("idx").and_then(Json::as_i64).and_then(|i| usize::try_from(i).ok()) else {
                continue;
            };
            if idx >= locs.len() {
                continue;
            }
            let old_name: String = locs[idx].get("name").and_then(Json::as_str).unwrap_or("").to_string();
            let req_name: Option<&str> = e.get("name").and_then(Json::as_str).map(str::trim).filter(|s| !s.is_empty());
            if let Some(nm) = req_name {
                check_rename(&dir, &fname, locs, idx, nm)?;
                let old_nm: &str = locs[idx].get("name").and_then(Json::as_str).unwrap_or("");
                if fname == "locations.json" && !old_nm.is_empty() && old_nm != nm {
                    renames.push((old_nm.to_string(), nm.to_string()));
                }
            }
            if let Some(k) = e.get("kind").and_then(Json::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                let cur: &str = locs[idx].get("kind").and_then(Json::as_str).unwrap_or("");
                if k != cur {
                    check_kind_for_file(&fname, k)?;
                }
            }
            let new_name: String = req_name.map(str::to_string).unwrap_or_else(|| old_name.clone());
            let sync_logic: bool = is_world && e.get("sync_logic").and_then(Json::as_bool).or(top_sync_logic).unwrap_or(true);
            let sync_vanilla: bool = is_world && e.get("sync_vanilla").and_then(Json::as_bool).or(top_sync_vanilla).unwrap_or(true);
            let req_region: Option<&str> = e.get("region").and_then(Json::as_str).map(str::trim);
            let req_rule: Option<&str> = e.get("rule").and_then(Json::as_str).map(str::trim);
            let req_vanilla: Option<&str> = e.get("vanilla").and_then(Json::as_str).map(str::trim);

            if !is_world {
                if let Some(r) = req_rule
                    && !r.is_empty()
                {
                    parse_rule(r).map_err(|err| Error::Msg(format!("invalid logic rule '{r}': {err}")))?;
                }
                if let Some(reg) = req_region
                    && !reg.is_empty()
                    && !world_edits.is_empty()
                    && world_edits.find_region_file(reg)?.is_none()
                {
                    return Err(Error::Msg(format!("logic region '{reg}' not found in data/logic/World")));
                }
            }

            let is_remake: bool = matches!(fname.as_str(), "pots_remake.json" | "free_remake.json");
            let fields: &[&str] = if is_world {
                &["name", "area", "kind", "conf", "grade", "vanilla", "item"]
            } else {
                &["name", "area", "kind", "conf", "grade", "region", "rule", "vanilla", "item"]
            };

            let row: &mut Json = &mut locs[idx];
            if let Some(v) = e.get("via").and_then(Json::as_str).filter(|s| !s.is_empty()) {
                if !matches!(v, "drop" | "actor") {
                    return Err(Error::Msg(format!("invalid via '{v}': expected drop or actor")));
                }
                if row.get("via").and_then(Json::as_str) != Some(v) {
                    if is_remake {
                        return Err(Error::Msg(format!("refused to change via in {fname}")));
                    }
                    row.put("via", v.into());
                    changed_here = true;
                }
            }
            if let Some(v) = e.get("age").and_then(Json::as_str).filter(|s| !s.is_empty()) {
                if !matches!(v, "both" | "adult,child" | "child" | "adult") {
                    return Err(Error::Msg(format!("invalid age '{v}'")));
                }
                if row.get("age").and_then(Json::as_str) != Some(v) {
                    row.put("age", v.into());
                    changed_here = true;
                }
            }
            for field in fields {
                if let Some(v) = e.get(field).and_then(Json::as_str) {
                    if !v.is_empty() || matches!(*field, "grade" | "region" | "rule" | "item") {
                        if v.is_empty() && *field != "item" {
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

            if sync_logic && !world_edits.is_empty() && (old_name != new_name || req_region.is_some() || req_rule.is_some()) {
                world_edits.edit_location(&old_name, &new_name, req_region, req_rule)?;
            }
            if sync_vanilla && vanilla_edits.is_loaded() && (old_name != new_name || req_vanilla.is_some()) {
                vanilla_edits.edit_item(&old_name, &new_name, req_vanilla)?;
            }

            updated += 1;
        }
        if changed_here {
            prepared_cats.push((p, fname, doc));
        }
    }

    let mut touched: Vec<String> = Vec::new();
    for (p, fname, doc) in prepared_cats {
        write_catalog_doc(&p, &fname, &doc)?;
        touched.push(fname);
    }
    for w in world_edits.prepared() {
        logic_edit::write_atomic(&w.path, &w.text)?;
        touched.push(w.rel);
    }
    if let Some(vf) = vanilla_edits.write_if_dirty()? {
        touched.push(vf);
    }

    Ok(Json::obj()
        .with("updated", Json::Int(updated))
        .with("files", Json::strs(touched.iter().map(String::as_str))))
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
    fn apply_edits_writes_via_age_and_validates() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-editor-viaage-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("locations.json"),
            "{\"format\":1,\"locations\":[\n{\"name\":\"Pot A\",\"area\":\"Kokiri Forest\",\"kind\":\"pot\",\"via\":\"drop\",\"age\":\"both\",\"refs\":[{\"hash\":\"100\",\"files\":[\"a.zs\"]}]}\n]}\n",
        )
        .unwrap();
        fs::write(
            dir.join("pots_remake.json"),
            "{\"format\":1,\"locations\":[{\"name\":\"Remake Pot 1\",\"area\":\"Kokiri Forest\",\"kind\":\"pot\",\"via\":\"drop\",\"region\":\"KF\",\"rule\":\"True\",\"refs\":[{\"hash\":\"200\",\"files\":[\"a.zs\"]}]}]}\n",
        )
        .unwrap();

        let bad_via: Json = json::parse(r#"{"edits":[{"file":"locations.json","idx":0,"via":"nope"}]}"#).unwrap();
        assert!(apply_edits(Some(&dir), &bad_via).is_err());
        let bad_age: Json = json::parse(r#"{"edits":[{"file":"locations.json","idx":0,"age":"elder"}]}"#).unwrap();
        assert!(apply_edits(Some(&dir), &bad_age).is_err());
        let remake_via: Json = json::parse(r#"{"edits":[{"file":"pots_remake.json","idx":0,"via":"actor"}]}"#).unwrap();
        assert!(apply_edits(Some(&dir), &remake_via).is_err());
        let remake_kind: Json = json::parse(r#"{"edits":[{"file":"pots_remake.json","idx":0,"kind":"chest"}]}"#).unwrap();
        assert!(apply_edits(Some(&dir), &remake_kind).is_err());
        let same_kind: Json = json::parse(r#"{"edits":[{"file":"pots_remake.json","idx":0,"kind":"pot","via":"drop"}]}"#).unwrap();
        assert!(apply_edits(Some(&dir), &same_kind).is_ok());

        let good: Json = json::parse(
            r#"{"edits":[{"file":"locations.json","idx":0,"via":"actor","age":"adult","vanilla":"Rupee (5)","item":"Obj_Rupee_Blue"}]}"#,
        )
        .unwrap();
        let res: Json = apply_edits(Some(&dir), &good).unwrap();
        assert_eq!(res.get("updated").and_then(Json::as_i64), Some(1));
        let saved: Json = json::parse(&fs::read_to_string(dir.join("locations.json")).unwrap()).unwrap();
        let row: &Json = &saved.get("locations").and_then(Json::as_arr).unwrap()[0];
        assert_eq!(row.get("via").and_then(Json::as_str), Some("actor"));
        assert_eq!(row.get("age").and_then(Json::as_str), Some("adult"));
        assert_eq!(row.get("vanilla").and_then(Json::as_str), Some("Rupee (5)"));
        assert_eq!(row.get("item").and_then(Json::as_str), Some("Obj_Rupee_Blue"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_location_with_world_logic_and_rename_sync() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-editor-wlogic-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("logic/World/Overworld")).unwrap();
        let loc_init: &str = "{\"format\":1,\"locations\":[\n{\"name\":\"KF Existing\",\"area\":\"Kokiri Forest\",\"kind\":\"chest\",\"refs\":[{\"hash\":\"10\",\"files\":[\"a.zs\"]}]}\n]}\n";
        fs::write(dir.join("locations.json"), loc_init).unwrap();
        fs::write(
            dir.join("logic/World/Overworld/Kokiri Forest.json"),
            "[\n    {\n        \"region_name\": \"Kokiri Forest\",\n        \"scene\": \"Kokiri Forest\",\n        \"locations\": {\n            \"KF Existing\": \"True\"\n        }\n    }\n]\n",
        )
        .unwrap();

        let bad: Json = json::parse(
            r#"{"file":"locations.json","name":"KF Bad Rule","area":"Kokiri Forest","kind":"chest","folder":"KokiriForest","refs":[{"hash":"20","files":["a.zs"]}],"logic":{"file":"logic/World/Overworld/Kokiri Forest.json","region":"Kokiri Forest","rule":"can_use(Bow and"}}"#,
        )
        .unwrap();
        assert!(create_location(Some(&dir), &bad).is_err());
        assert_eq!(fs::read_to_string(dir.join("locations.json")).unwrap(), loc_init);

        let good: Json = json::parse(
            r#"{"file":"locations.json","name":"KF New Check","area":"Kokiri Forest","kind":"chest","folder":"KokiriForest","refs":[{"hash":"20","files":["a.zs"]}],"logic":{"file":"logic/World/Overworld/Kokiri Forest.json","region":"Kokiri Forest","rule":"can_use(Bow) or can_use(Hookshot)"}}"#,
        )
        .unwrap();
        let created: Json = create_location(Some(&dir), &good).unwrap();
        assert_eq!(created.get("idx").and_then(Json::as_i64), Some(1));
        let found: Json = crate::world_logic::find(Some(&dir), "KF New Check").unwrap();
        assert_eq!(found.get("rule").and_then(Json::as_str), Some("can_use(Bow) or can_use(Hookshot)"));

        let cat: Json = catalog(Some(&dir)).unwrap();
        let rows: &[Json] = cat.get("rows").and_then(Json::as_arr).unwrap();
        let r: &Json = rows.iter().find(|x| x.get("name").and_then(Json::as_str) == Some("KF New Check")).unwrap();
        assert_eq!(r.get("logic_region").and_then(Json::as_str), Some("Kokiri Forest"));
        assert_eq!(r.get("logic_rule").and_then(Json::as_str), Some("can_use(Bow) or can_use(Hookshot)"));

        let ren: Json = json::parse(r#"{"edits":[{"file":"locations.json","idx":1,"name":"KF Renamed Check"}]}"#).unwrap();
        assert!(apply_edits(Some(&dir), &ren).is_ok());
        let found2: Json = crate::world_logic::find(Some(&dir), "KF Renamed Check").unwrap();
        assert_eq!(found2.get("found").and_then(Json::as_bool), Some(true));
        assert_eq!(found2.get("rule").and_then(Json::as_str), Some("can_use(Bow) or can_use(Hookshot)"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_location_updates_catalog_logic_and_vanilla_with_default_region() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-editor-create-sync-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("logic/World/Overworld")).unwrap();
        fs::write(dir.join("locations.json"), "{\"format\":1,\"locations\":[]}\n").unwrap();
        fs::write(
            dir.join("logic/World/Overworld/Gerudo Fortress.json"),
            "# GF comment\n[\n    {\n        \"region_name\": \"Gerudo Fortress\",\n        \"scene\": \"Gerudo Fortress\",\n        \"locations\": {\n            \"GF Crate 1\": \"can_break_crate\"\n        }\n    }\n]\n",
        )
        .unwrap();
        fs::write(
            dir.join("logic/vanilla.json"),
            "{\n\"format\": 1,\n\"locations\": {\n\"GF Crate 1\":\"Rupee (1)\"\n}\n}\n",
        )
        .unwrap();

        let req: Json = json::parse(
            r#"{"file":"locations.json","name":"GF New Pot","area":"Gerudo Fortress","kind":"pot","vanilla":"Rupees (5)","item":"Obj_Rupee_Blue","folder":"GerudoFortress","age":"both","rule":"is_adult","refs":[{"hash":"500","files":["a.zs"]}]}"#,
        )
        .unwrap();
        let res: Json = create_location(Some(&dir), &req).unwrap();
        assert_eq!(res.get("region").and_then(Json::as_str), Some("Gerudo Fortress"));
        let files: Vec<&str> = res.get("files").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).collect();
        assert!(files.contains(&"locations.json"));
        assert!(files.contains(&"logic/World/Overworld/Gerudo Fortress.json"));
        assert!(files.contains(&"logic/vanilla.json"));

        let saved_cat: Json = json::parse(&fs::read_to_string(dir.join("locations.json")).unwrap()).unwrap();
        let row: &Json = &saved_cat.get("locations").and_then(Json::as_arr).unwrap()[0];
        assert!(row.get("region").is_none());
        assert!(row.get("rule").is_none());

        let saved_logic: String = fs::read_to_string(dir.join("logic/World/Overworld/Gerudo Fortress.json")).unwrap();
        assert!(saved_logic.contains("# GF comment"));
        assert!(saved_logic.contains("\"GF New Pot\": \"is_adult\""));

        let saved_v: Json = json::parse(&fs::read_to_string(dir.join("logic/vanilla.json")).unwrap()).unwrap();
        assert_eq!(saved_v.get("locations").and_then(|l| l.get("GF New Pot")).and_then(Json::as_str), Some("Rupees (5)"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_remake_location_stays_inline_only() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-editor-remake-inline-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("logic/World/Overworld")).unwrap();
        fs::write(dir.join("pots_remake.json"), "{\"format\":1,\"locations\":[]}\n").unwrap();
        let logic_orig: &str = "[\n    {\n        \"region_name\": \"Kokiri Forest\",\n        \"locations\": {\n            \"KF Pot 1\": \"True\"\n        }\n    }\n]\n";
        let vanilla_orig: &str = "{\n\"format\": 1,\n\"locations\": {\n\"KF Pot 1\":\"Rupee (1)\"\n}\n}\n";
        fs::write(dir.join("logic/World/Overworld/Kokiri Forest.json"), logic_orig).unwrap();
        fs::write(dir.join("logic/vanilla.json"), vanilla_orig).unwrap();

        let req: Json = json::parse(
            r#"{"file":"pots_remake.json","name":"KF Remake Pot 1","area":"Kokiri Forest","kind":"pot","vanilla":"Rupee (1)","folder":"KokiriForest","region":"Kokiri Forest","rule":"True","refs":[{"hash":"600","files":["a.zs"]}]}"#,
        )
        .unwrap();
        let res: Json = create_location(Some(&dir), &req).unwrap();
        let files: Vec<&str> = res.get("files").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).collect();
        assert_eq!(files, vec!["pots_remake.json"]);
        assert_eq!(fs::read_to_string(dir.join("logic/World/Overworld/Kokiri Forest.json")).unwrap(), logic_orig);
        assert_eq!(fs::read_to_string(dir.join("logic/vanilla.json")).unwrap(), vanilla_orig);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_edits_syncs_rename_region_rule_vanilla_and_batch_rename() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-editor-edit-sync-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("logic/World/Overworld")).unwrap();
        fs::write(
            dir.join("locations.json"),
            "{\"format\":1,\"locations\":[\n{\"name\":\"GF Pot 1\",\"area\":\"Gerudo Fortress\",\"kind\":\"pot\",\"vanilla\":\"Rupee (1)\",\"item\":\"Obj_Rupee_Green\",\"refs\":[{\"hash\":\"100\",\"files\":[\"a.zs\"]}]},\n{\"name\":\"GF Pot 2\",\"area\":\"Gerudo Fortress\",\"kind\":\"pot\",\"vanilla\":\"Recovery Heart\",\"item\":\"\",\"refs\":[{\"hash\":\"101\",\"files\":[\"a.zs\"]}]}\n]}\n",
        )
        .unwrap();
        fs::write(
            dir.join("logic/World/Overworld/Gerudo Fortress.json"),
            "[\n    {\n        \"region_name\": \"Gerudo Fortress\",\n        \"locations\": {\n            \"GF Pot 1\": \"True\",\n            \"GF Pot 2\": \"is_adult\"\n        }\n    }\n]\n",
        )
        .unwrap();
        fs::write(
            dir.join("logic/World/Overworld/Kokiri Forest.json"),
            "[\n    {\n        \"region_name\": \"Kokiri Forest\",\n        \"locations\": {\n            \"KF Pot 1\": \"True\"\n        }\n    }\n]\n",
        )
        .unwrap();
        fs::write(
            dir.join("logic/vanilla.json"),
            "{\n\"format\": 1,\n\"locations\": {\n\"GF Pot 1\":\"Rupee (1)\",\n\"GF Pot 2\":\"Recovery Heart\"\n}\n}\n",
        )
        .unwrap();

        let ver_only: Json = json::parse(r#"{"edits":[{"file":"locations.json","idx":0,"verified":true}]}"#).unwrap();
        let ver_res: Json = apply_edits(Some(&dir), &ver_only).unwrap();
        let ver_files: Vec<&str> = ver_res.get("files").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).collect();
        assert_eq!(ver_files, vec!["locations.json"]);

        let batch: Json = json::parse(
            r#"{"edits":[{"file":"locations.json","idx":0,"name":"GF Courtyard Pot 1","vanilla":"Rupees (5)","region":"Kokiri Forest","rule":"is_child"},{"file":"locations.json","idx":1,"name":"GF Courtyard Pot 2"}]}"#,
        )
        .unwrap();
        let res: Json = apply_edits(Some(&dir), &batch).unwrap();
        let files: Vec<&str> = res.get("files").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).collect();
        assert!(files.contains(&"locations.json"));
        assert!(files.contains(&"logic/World/Overworld/Gerudo Fortress.json"));
        assert!(files.contains(&"logic/World/Overworld/Kokiri Forest.json"));
        assert!(files.contains(&"logic/vanilla.json"));

        let gf: String = fs::read_to_string(dir.join("logic/World/Overworld/Gerudo Fortress.json")).unwrap();
        let kf: String = fs::read_to_string(dir.join("logic/World/Overworld/Kokiri Forest.json")).unwrap();
        assert!(!gf.contains("\"GF Pot 1\""));
        assert!(gf.contains("\"GF Courtyard Pot 2\": \"is_adult\""));
        assert!(kf.contains("\"GF Courtyard Pot 1\": \"is_child\""));

        let saved_v: Json = json::parse(&fs::read_to_string(dir.join("logic/vanilla.json")).unwrap()).unwrap();
        let vlocs: &Json = saved_v.get("locations").unwrap();
        assert!(vlocs.get("GF Pot 1").is_none());
        assert!(vlocs.get("GF Pot 2").is_none());
        assert_eq!(vlocs.get("GF Courtyard Pot 1").and_then(Json::as_str), Some("Rupees (5)"));
        assert_eq!(vlocs.get("GF Courtyard Pot 2").and_then(Json::as_str), Some("Recovery Heart"));

        let _ = fs::remove_dir_all(&dir);
    }
}
