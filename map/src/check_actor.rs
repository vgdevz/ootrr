use std::collections::{BTreeMap as BM, BTreeSet as BS};

use ootrr_core::byml::{Byml, Node};
use ootrr_core::error::{Error as E, Res};
use ootrr_core::json::Json;
use ootrr_core::pickup_pack::rows::{self, ACTOR_INFO, GAME_ACTOR_INFO};
use ootrr_core::pickup_pack::tag::{Table, TAG};
use ootrr_core::sarc::{self, Entry};

use crate::cli::{Ask, No, Said, Shelf, said_code};
use crate::library::Library;
use crate::opts::Opts;

const MODEL_SZ: usize = 0x78;
const MAX_ITEMS: usize = 4096;

#[derive(Clone, Debug, Default)]
pub struct ModelSummary {
    pub file: String,
    pub bones: Vec<String>,
    pub materials: Vec<String>,
    pub shapes: Vec<String>,
}

fn u16_at(b: &[u8], o: usize) -> Option<usize> {
    let s: &[u8] = b.get(o..o.checked_add(2)?)?;
    Some(u16::from_le_bytes([s[0], s[1]]) as usize)
}

fn u32_at(b: &[u8], o: usize) -> Option<usize> {
    let s: &[u8] = b.get(o..o.checked_add(4)?)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize)
}

fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    let s: &[u8] = b.get(o..o.checked_add(8)?)?;
    Some(u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
}

fn ptr_at(b: &[u8], o: usize) -> Option<usize> {
    usize::try_from(u64_at(b, o)?).ok().filter(|p| *p != 0 && *p < b.len())
}

fn res_str(b: &[u8], o: usize) -> Option<String> {
    let n: usize = u16_at(b, o)?;
    let s: &[u8] = b.get(o + 2..o + 2 + n)?;
    Some(String::from_utf8_lossy(s).into_owned())
}

fn dict_names(b: &[u8], dict: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let Some(n) = u32_at(b, dict + 4) else {
        return out;
    };
    for i in 0..n.min(MAX_ITEMS) {
        if let Some(p) = ptr_at(b, dict + 0x20 + 16 * i)
            && let Some(s) = res_str(b, p)
        {
            out.push(s);
        }
    }
    out
}

pub fn parse_bfres_model(b: &[u8], file: &str) -> Res<ModelSummary> {
    if b.len() < 0xe0 || &b[..4] != b"FRES" {
        return Err(E::Format("check-actor: model is not a valid BFRES"));
    }
    let mut out: ModelSummary = ModelSummary { file: file.to_string(), ..ModelSummary::default() };
    let models: usize = u16_at(b, 0xdc).unwrap_or(0);
    if models == 0 {
        return Ok(out);
    }
    let Some(arr) = ptr_at(b, 0x28) else {
        return Ok(out);
    };
    for i in 0..models.min(MAX_ITEMS) {
        let m: usize = arr + i * MODEL_SZ;
        if b.get(m..m + 4) != Some(b"FMDL".as_slice()) {
            continue;
        }
        if let Some(skl) = ptr_at(b, m + 0x18)
            && b.get(skl..skl + 4) == Some(b"FSKL".as_slice())
            && let Some(dict) = ptr_at(b, skl + 0x08)
        {
            out.bones.extend(dict_names(b, dict));
        }
        if let Some(dict) = ptr_at(b, m + 0x30) {
            out.shapes.extend(dict_names(b, dict));
        }
        if let Some(dict) = ptr_at(b, m + 0x40) {
            out.materials.extend(dict_names(b, dict));
        }
    }
    Ok(out)
}

pub fn parse_bfres_anims(b: &[u8]) -> Vec<String> {
    if b.len() < 0xe0 || &b[..4] != b"FRES" {
        return Vec::new();
    }
    match ptr_at(b, 0x60) {
        Some(dict) => dict_names(b, dict),
        None => Vec::new(),
    }
}

fn read_layer(lib: &mut Library, rel: &str, mi: Option<usize>) -> Res<Option<Vec<u8>>> {
    if let Some(i) = mi
        && let Some(m) = lib.mods.get(i)
        && let Some(b) = m.read(rel)?
    {
        return Ok(Some(b));
    }
    lib.fs.read_opt(rel)
}

pub(crate) fn read_dec(lib: &mut Library, rel: &str, mi: Option<usize>) -> Res<Option<Vec<u8>>> {
    let Some(z) = read_layer(lib, rel, mi)? else {
        return Ok(None);
    };
    if rel.ends_with(".zs") {
        Ok(Some(lib.fs.unpack(&z)?))
    } else {
        Ok(Some(z))
    }
}

fn norm_ref(s: &str) -> Option<String> {
    let rest: &str = s.strip_prefix('?').or_else(|| s.strip_prefix("Work/"))?;
    if rest.is_empty() {
        return None;
    }
    if let Some(stem) = rest.strip_suffix(".gyml") {
        Some(format!("{stem}.bgyml"))
    } else {
        Some(rest.to_string())
    }
}

fn resolve_actor_components(pack: &BM<String, Vec<u8>>, kind: &str, errors: &mut Vec<String>) -> BM<String, String> {
    let mut comps: BM<String, String> = BM::new();
    let mut chain: Vec<String> = Vec::new();
    let mut cur: Option<String> = Some(format!("Actor/{kind}.engine__actor__ActorParam.bgyml"));
    let mut seen: BS<String> = BS::new();
    while let Some(path) = cur {
        if !seen.insert(path.clone()) {
            errors.push(format!("cycle in ActorParam $parent chain at {path}"));
            break;
        }
        let Some(raw) = pack.get(&path) else {
            errors.push(format!("missing ActorParam file {path} in pack"));
            break;
        };
        chain.push(path.clone());
        let Ok(y) = Byml::parse(raw) else {
            errors.push(format!("failed to parse {path} as BYML"));
            break;
        };
        cur = y.root.get("$parent").and_then(Node::as_str).and_then(norm_ref);
    }
    for path in chain.into_iter().rev() {
        if let Some(raw) = pack.get(&path)
            && let Ok(y) = Byml::parse(raw)
            && let Some(Node::Map(m)) = y.root.get("Components")
        {
            for (k, v) in m {
                if let Some(s) = v.as_str() {
                    comps.insert(k.clone(), s.to_string());
                }
            }
        }
    }
    comps
}

fn collect_bone_refs(n: &Node, file: &str, out: &mut Vec<(String, String, String)>) {
    match n {
        Node::Map(m) => {
            for (k, v) in m {
                let bone_key: bool = k.contains("BoneName") || k.ends_with("Bone") || k == "BindBone" || k == "BaseBone" || k == "TrackBoneName";
                if bone_key {
                    match v {
                        Node::Str(s) if !s.is_empty() && s != "None" && !s.contains('/') && !s.contains('.') => {
                            out.push((file.to_string(), k.clone(), s.clone()));
                        }
                        Node::Arr(a) => {
                            for x in a {
                                if let Some(s) = x.as_str()
                                    && !s.is_empty()
                                    && s != "None"
                                    && !s.contains('/')
                                    && !s.contains('.')
                                {
                                    out.push((file.to_string(), k.clone(), s.to_string()));
                                }
                            }
                        }
                        _ => {}
                    }
                } else {
                    collect_bone_refs(v, file, out);
                }
            }
        }
        Node::Arr(a) => {
            for x in a {
                collect_bone_refs(x, file, out);
            }
        }
        _ => {}
    }
}

fn collect_file_refs(n: &Node, out: &mut Vec<String>) {
    match n {
        Node::Str(s) => {
            if let Some(p) = norm_ref(s)
                && (p.ends_with(".bgyml") || p.ends_with(".ainb") || p.ends_with(".asb"))
            {
                out.push(p);
            }
        }
        Node::Map(m) => {
            for (_, v) in m {
                collect_file_refs(v, out);
            }
        }
        Node::Arr(a) => {
            for x in a {
                collect_file_refs(x, out);
            }
        }
        _ => {}
    }
}

fn merge_byml_chain(pack: &BM<String, Vec<u8>>, start: &str) -> BM<String, Node> {
    let mut chain: Vec<String> = Vec::new();
    let mut cur: Option<String> = Some(start.to_string());
    let mut seen: BS<String> = BS::new();
    while let Some(path) = cur {
        if !seen.insert(path.clone()) {
            break;
        }
        let Some(raw) = pack.get(&path) else {
            break;
        };
        chain.push(path.clone());
        let Ok(y) = Byml::parse(raw) else {
            break;
        };
        cur = y.root.get("$parent").and_then(Node::as_str).and_then(norm_ref);
    }
    let mut out: BM<String, Node> = BM::new();
    for path in chain.into_iter().rev() {
        if let Some(raw) = pack.get(&path)
            && let Ok(y) = Byml::parse(raw)
            && let Node::Map(m) = y.root
        {
            for (k, v) in m {
                out.insert(k, v);
            }
        }
    }
    out
}

pub fn model_file(lib: &mut Library, kind: &str, mi: Option<usize>) -> Res<Result<String, String>> {
    let pack_path: String = format!("Pack/Actor/{kind}.pack.zs");
    let Some(raw) = read_dec(lib, &pack_path, mi)? else {
        return Ok(Err(format!("no pack {pack_path}")));
    };
    let pack: BM<String, Vec<u8>> = sarc::parse(&raw)?.into_iter().map(|e| (e.name, e.data)).collect();
    let mut errors: Vec<String> = Vec::new();
    let comps: BM<String, String> = resolve_actor_components(&pack, kind, &mut errors);
    let Some(mr) = comps.get("ModelInfoRef").and_then(|v| norm_ref(v)) else {
        return Ok(Err(format!("no ModelInfoRef in its components{}", errors.first().map(|e| format!(" ({e})")).unwrap_or_default())));
    };
    let merged: BM<String, Node> = merge_byml_chain(&pack, &mr);
    let text = |k: &str| merged.get(k).and_then(Node::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    match (text("ModelProjectName"), text("FmdbName")) {
        (Some(p), Some(f)) => Ok(Ok(format!("Model/{p}.{f}.bfres.zs"))),
        _ => Ok(Err(format!("{mr} names no ModelProjectName and FmdbName"))),
    }
}

pub fn check(lib: &mut Library, kind: &str, mi: Option<usize>) -> Res<Json> {
    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let pack_path: String = format!("Pack/Actor/{kind}.pack.zs");
    let Some(pack_raw) = read_dec(lib, &pack_path, mi)? else {
        return Err(E::Msg(format!("check-actor: no pack {pack_path}")));
    };
    let entries: Vec<Entry> = sarc::parse(&pack_raw)?;
    let pack: BM<String, Vec<u8>> = entries.into_iter().map(|e| (e.name, e.data)).collect();

    let comps: BM<String, String> = resolve_actor_components(&pack, kind, &mut errors);

    let mut active_files: BS<String> = BS::new();
    let mut queue: Vec<String> = Vec::new();
    for v in comps.values() {
        if let Some(p) = norm_ref(v) {
            if p.ends_with(".aidefn") {
                continue;
            }
            if pack.contains_key(&p) && active_files.insert(p.clone()) {
                queue.push(p);
            }
        }
    }
    while let Some(cur) = queue.pop() {
        if !cur.ends_with(".bgyml") {
            continue;
        }
        let Some(raw) = pack.get(&cur) else {
            continue;
        };
        if let Ok(y) = Byml::parse(raw) {
            let mut refs: Vec<String> = Vec::new();
            collect_file_refs(&y.root, &mut refs);
            for r in refs {
                if pack.contains_key(&r) && active_files.insert(r.clone()) {
                    queue.push(r);
                }
            }
        }
    }

    let mut model_project: String = String::new();
    let mut fmdb_name: String = String::new();
    if let Some(mr) = comps.get("ModelInfoRef").and_then(|v| norm_ref(v)) {
        let merged: BM<String, Node> = merge_byml_chain(&pack, &mr);
        model_project = merged.get("ModelProjectName").and_then(Node::as_str).unwrap_or("").to_string();
        fmdb_name = merged.get("FmdbName").and_then(Node::as_str).unwrap_or("").to_string();
    }

    let mut anim_projects: Vec<String> = Vec::new();
    if let Some(ar) = comps.get("AnimationRef").and_then(|v| norm_ref(v)) {
        let merged: BM<String, Node> = merge_byml_chain(&pack, &ar);
        if let Some(arr) = merged.get("AnimationResources").and_then(Node::as_arr) {
            for item in arr {
                if let Some(s) = item.get("ModelProjectName").and_then(Node::as_str) {
                    anim_projects.push(s.to_string());
                }
            }
        }
    }

    let mut model_summary: ModelSummary = ModelSummary::default();
    if !model_project.is_empty() && !fmdb_name.is_empty() {
        let mpath: String = format!("Model/{model_project}.{fmdb_name}.bfres.zs");
        match read_dec(lib, &mpath, mi)? {
            Some(mb) => match parse_bfres_model(&mb, &mpath) {
                Ok(ms) => model_summary = ms,
                Err(e) => errors.push(format!("{mpath}: {e}")),
            },
            None => errors.push(format!("missing model file {mpath}")),
        }
    } else {
        warnings.push("actor has no ModelProjectName/FmdbName in ModelInfoRef".to_string());
    }

    let mut anim_clips: BM<String, Vec<String>> = BM::new();
    for proj in &anim_projects {
        let apath: String = format!("Model/{proj}.anim.bfres.zs");
        match read_dec(lib, &apath, mi)? {
            Some(ab) => {
                anim_clips.insert(proj.clone(), parse_bfres_anims(&ab));
            }
            None => errors.push(format!("missing animation resource {apath}")),
        }
    }

    let bone_set: BS<String> = model_summary.bones.iter().cloned().collect();
    let mut missing_bones: Vec<Json> = Vec::new();
    for f in &active_files {
        if !f.ends_with(".bgyml") {
            continue;
        }
        let Some(raw) = pack.get(f) else {
            continue;
        };
        let Ok(y) = Byml::parse(raw) else {
            continue;
        };
        if f.contains("ControllerSetParam/") {
            let look_ik: BS<String> = y
                .root
                .get("LookIKControllerNamePathAry")
                .and_then(Node::as_arr)
                .unwrap_or(&[])
                .iter()
                .filter_map(|x| x.get("Name").and_then(Node::as_str).map(str::to_string))
                .collect();
            for item in y.root.get("LookingControllerNamePathAry").and_then(Node::as_arr).unwrap_or(&[]) {
                if let Some(name) = item.get("Name").and_then(Node::as_str)
                    && !name.is_empty()
                    && !look_ik.contains(name)
                {
                    warnings.push(format!("{f}: LookingControllerNamePathAry references '{name}' not present in LookIKControllerNamePathAry"));
                }
            }
        }
        if !bone_set.is_empty() {
            let mut brefs: Vec<(String, String, String)> = Vec::new();
            collect_bone_refs(&y.root, f, &mut brefs);
            for (file, key, bone) in brefs {
                if !bone_set.contains(&bone) {
                    warnings.push(format!("{file} ({key}) references bone '{bone}' missing from FSKL"));
                    missing_bones.push(Json::obj().with("file", file.as_str().into()).with("key", key.as_str().into()).with("bone", bone.as_str().into()));
                }
            }
        }
    }

    if let Some(iraw) = read_dec(lib, ACTOR_INFO, mi)?
        && let Ok(info) = Byml::parse(&iraw)
    {
        match rows::find(&info, kind) {
            None => errors.push(format!("{ACTOR_INFO} has no row for {kind}")),
            Some(row) => {
                let row_proj: &str = row.get("ModelProjectName").and_then(Node::as_str).unwrap_or("");
                let row_fmdb: &str = row.get("FmdbName").and_then(Node::as_str).unwrap_or("");
                if !model_project.is_empty() && row_proj != model_project {
                    errors.push(format!("ActorInfo ModelProjectName '{row_proj}' != ModelInfo '{model_project}'"));
                }
                if !fmdb_name.is_empty() && row_fmdb != fmdb_name {
                    errors.push(format!("ActorInfo FmdbName '{row_fmdb}' != ModelInfo '{fmdb_name}'"));
                }
                let row_anims: Vec<String> = row
                    .get("AnimationResources")
                    .and_then(Node::as_arr)
                    .unwrap_or(&[])
                    .iter()
                    .filter_map(|x| x.get("ModelProjectName").and_then(Node::as_str).map(str::to_string))
                    .collect();
                if row_anims != anim_projects {
                    warnings.push(format!("ActorInfo AnimationResources {row_anims:?} != AnimationParam {anim_projects:?}"));
                }
            }
        }
    }
    if let Some(graw) = read_dec(lib, GAME_ACTOR_INFO, mi)?
        && let Ok(game) = Byml::parse(&graw)
        && rows::find(&game, kind).is_none()
    {
        errors.push(format!("{GAME_ACTOR_INFO} has no row for {kind}"));
    }
    if let Some(traw) = read_dec(lib, TAG, mi)?
        && let Ok(tag) = Table::parse(&traw)
        && tag.find(kind).is_none()
    {
        errors.push(format!("{TAG} has no row for {kind}"));
    }

    let as_ref: String = comps.get("ASRef").cloned().unwrap_or_default();
    let mut anims_obj: Json = Json::obj();
    for (k, v) in &anim_clips {
        anims_obj.put(k, Json::strs(v.iter().map(String::as_str)));
    }
    let mut comps_obj: Json = Json::obj();
    for (k, v) in &comps {
        comps_obj.put(k, v.as_str().into());
    }

    Ok(Json::obj()
        .with("ok", errors.is_empty().into())
        .with("kind", kind.into())
        .with("errors", Json::strs(errors.iter().map(String::as_str)))
        .with("warnings", Json::strs(warnings.iter().map(String::as_str)))
        .with(
            "model",
            Json::obj()
                .with("file", model_summary.file.as_str().into())
                .with("project", model_project.as_str().into())
                .with("fmdb", fmdb_name.as_str().into())
                .with("bones", Json::strs(model_summary.bones.iter().map(String::as_str)))
                .with("materials", Json::strs(model_summary.materials.iter().map(String::as_str)))
                .with("shapes", Json::strs(model_summary.shapes.iter().map(String::as_str))),
        )
        .with("as_ref", as_ref.as_str().into())
        .with("anims", anims_obj)
        .with("missing_bones", Json::Arr(missing_bones))
        .with("active_files", (active_files.len() as i64).into())
        .with("components", comps_obj))
}

pub fn cli(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    let kind: &str = o.words.first().map(String::as_str).ok_or_else(|| No::from("check-actor needs an actor kind".to_string()))?;
    let mi: Option<usize> = s.lib.mods.iter().enumerate().rev().find(|(_, m)| m.read(&format!("Pack/Actor/{kind}.pack.zs")).ok().flatten().is_some()).map(|(i, _)| i);
    let j: Json = check(&mut s.lib, kind, mi)?;
    let ok: bool = j.get("ok").and_then(Json::as_bool).unwrap_or(false);
    said_code(j, if ok { 0 } else { 1 })
}
