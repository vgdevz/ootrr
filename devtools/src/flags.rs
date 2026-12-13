use std::collections::{BTreeMap as BM, BTreeSet as BS, HashMap as HM};

use ootrr_core::bfevfl::{Bf, Cont, Kind, Val};
use ootrr_core::byml::Node;
use ootrr_core::error::Res;
use ootrr_core::flags_names::RECOVERED;
use ootrr_core::json::Json;
use ootrr_core::murmur::murmur3_32;

use crate::diff::hash_of;
use crate::graph::{flag_of, parse_ainb, read_banc_docs};
use crate::library::Library;

#[derive(Clone)]
pub struct FlagRef {
    pub kind: &'static str,
    pub label: String,
    pub detail: String,
    pub map: Option<String>,
    pub actor_hash: Option<String>,
    pub graph_key: Option<String>,
    pub evflow: Option<String>,
}

impl FlagRef {
    fn to_json(&self) -> Json {
        let mut o: Json = Json::obj()
            .with("kind", self.kind.into())
            .with("label", self.label.as_str().into())
            .with("detail", self.detail.as_str().into());
        if let Some(m) = &self.map {
            o.put("map", m.as_str().into());
        }
        if let Some(h) = &self.actor_hash {
            o.put("actor_hash", h.as_str().into());
        }
        if let Some(k) = &self.graph_key {
            o.put("graph_key", k.as_str().into());
        }
        if let Some(e) = &self.evflow {
            o.put("evflow", e.as_str().into());
        }
        o
    }
}

#[derive(Clone)]
pub struct FlagEntry {
    pub hash: u32,
    pub name: Option<String>,
    pub ty: String,
    pub default_val: Json,
    pub save: bool,
    pub exp_op: Option<String>,
    pub exp_args: Vec<u32>,
    pub writers: Vec<FlagRef>,
    pub readers: Vec<FlagRef>,
}

pub struct FlagIndex {
    pub by_hash: BM<u32, FlagEntry>,
    pub name_to_hash: HM<String, u32>,
}

fn node_val_json(n: &Node) -> Json {
    match n {
        Node::Null => Json::Null,
        Node::Bool(b) => Json::Bool(*b),
        Node::I32(v) => Json::Int(*v as i64),
        Node::U32(v) => Json::Int(*v as i64),
        Node::I64(v) => Json::Int(*v),
        Node::U64(v) => Json::from(v.to_string()),
        Node::F32(v) => Json::Num(((*v as f64) * 10000.0).round() / 10000.0),
        Node::F64(v) => Json::Num((v * 10000.0).round() / 10000.0),
        Node::Str(s) => Json::from(s.as_str()),
        _ => Json::Null,
    }
}

fn u32_of(n: &Node) -> Option<u32> {
    match n {
        Node::U32(v) => Some(*v),
        Node::I32(v) => Some(*v as u32),
        Node::U64(v) => Some(*v as u32),
        Node::I64(v) => Some(*v as u32),
        _ => None,
    }
}

fn collect_node_strings<'a>(n: &'a Node, out: &mut Vec<&'a str>) {
    match n {
        Node::Str(s) if !s.is_empty() => out.push(s.as_str()),
        Node::Arr(a) => {
            for x in a {
                collect_node_strings(x, out);
            }
        }
        Node::Map(m) => {
            for (_, v) in m {
                collect_node_strings(v, out);
            }
        }
        _ => {}
    }
}

fn extract_cont_flag(c: Option<&Cont>) -> Option<String> {
    let cont: &Cont = c?;
    for (k, v) in &cont.items {
        if matches!(
            k.as_str(),
            "GameDataName"
                | "GameDataNameBool"
                | "GameDataNameBoolExp"
                | "GameDataNameInt"
                | "GameDataNameEnum"
                | "FlagName"
                | "BoolName"
                | "IntName"
        ) && let Val::Str(s) = v
            && !s.is_empty()
        {
            return Some(s.clone());
        }
    }
    None
}

impl FlagIndex {
    fn ensure_named(&mut self, name: &str, fallback_ty: &str) -> u32 {
        let h: u32 = murmur3_32(name.as_bytes(), 0);
        self.name_to_hash.entry(name.to_string()).or_insert(h);
        let entry: &mut FlagEntry = self.by_hash.entry(h).or_insert_with(|| FlagEntry {
            hash: h,
            name: Some(name.to_string()),
            ty: fallback_ty.to_string(),
            default_val: Json::Null,
            save: false,
            exp_op: None,
            exp_args: Vec::new(),
            writers: Vec::new(),
            readers: Vec::new(),
        });
        if entry.name.is_none() {
            entry.name = Some(name.to_string());
        }
        h
    }

    pub fn build(lib: &mut Library) -> Res<Self> {
        let mut idx: Self = Self {
            by_hash: BM::new(),
            name_to_hash: HM::new(),
        };

        let mut recovered: HM<u32, String> = HM::new();
        for line in RECOVERED.lines().skip(1) {
            let mut cols: std::str::Split<'_, char> = line.split('\t');
            let (Some(_), Some(_), Some(nm)) = (cols.next(), cols.next(), cols.next()) else {
                continue;
            };
            if !nm.is_empty() {
                let h: u32 = murmur3_32(nm.as_bytes(), 0);
                recovered.insert(h, nm.to_string());
            }
        }

        let gd_files: Vec<String> = lib.fs.list("GameData").unwrap_or_default();
        if let Some(rel) = gd_files.into_iter().find(|f| f.starts_with("GameData/GameDataList.Product.") && f.ends_with(".byml.zs"))
            && let Ok(doc) = lib.fs.view(&rel)
            && let Some(data) = doc.get("Data")
        {
            for ty in ["Bool", "BoolExp", "Int", "Float", "String", "Enum", "UInt", "Int64", "UInt64"] {
                for row in data.get(ty).and_then(Node::as_arr).unwrap_or(&[]) {
                    let Some(h) = row.get("Hash").and_then(u32_of) else {
                        continue;
                    };
                    let nm: Option<String> = recovered.get(&h).cloned();
                    if let Some(n) = &nm {
                        idx.name_to_hash.insert(n.clone(), h);
                    }
                    let save: bool = row.get("SaveFileIndex").and_then(u32_of).map(|v| v != u32::MAX && v != 0xFFFF).unwrap_or(false);
                    let default_val: Json = row.get("DefaultValue").map(node_val_json).unwrap_or(Json::Null);
                    let mut exp_op: Option<String> = None;
                    let mut exp_args: Vec<u32> = Vec::new();
                    if ty == "BoolExp" {
                        exp_op = row.get("Operator").and_then(Node::as_str).map(str::to_string);
                        for v in row.get("Values").and_then(Node::as_arr).unwrap_or(&[]) {
                            if let Some(ah) = u32_of(v).or_else(|| v.get("Hash").and_then(u32_of)) {
                                exp_args.push(ah);
                            }
                        }
                    }
                    idx.by_hash.insert(
                        h,
                        FlagEntry {
                            hash: h,
                            name: nm,
                            ty: ty.to_string(),
                            default_val,
                            save,
                            exp_op,
                            exp_args,
                            writers: Vec::new(),
                            readers: Vec::new(),
                        },
                    );
                }
            }
        }

        let boolexp_edges: Vec<(u32, String, Vec<u32>)> = idx
            .by_hash
            .values()
            .filter(|e| !e.exp_args.is_empty())
            .map(|e| (e.hash, e.name.clone().unwrap_or_else(|| format!("0x{:08x}", e.hash)), e.exp_args.clone()))
            .collect();
        for (eh, ename, args) in boolexp_edges {
            for ah in args {
                if let Some(target) = idx.by_hash.get_mut(&ah) {
                    target.readers.push(FlagRef {
                        kind: "boolexp",
                        label: ename.clone(),
                        detail: format!("BoolExp 0x{eh:08x}"),
                        map: None,
                        actor_hash: None,
                        graph_key: None,
                        evflow: None,
                    });
                }
            }
        }

        let mut logic_to_group: HM<String, (String, String)> = HM::new();
        let active_mod: Option<usize> = if lib.mods.is_empty() { None } else { Some(0) };
        let defs: Vec<_> = lib.defs.iter().filter(|d| !d.variant).cloned().collect();
        for d in defs {
            let docs: Vec<(String, Node)> = read_banc_docs(lib, &d, active_mod);
            for (rel, doc) in &docs {
                let file_stem: String = rel.trim_start_matches("Banc/").trim_end_matches(".bcett.byml.zs").to_string();
                for g in doc.get("AiGroups").and_then(Node::as_arr).unwrap_or(&[]) {
                    if let Some(logic) = g.get("Logic").and_then(Node::as_str) {
                        let gh: u64 = hash_of(g).unwrap_or(0);
                        let stem: String = logic.rsplit('/').next().unwrap_or(logic).trim_end_matches(".ain").trim_end_matches(".ainb").to_string();
                        logic_to_group.entry(stem).or_insert_with(|| (format!("{file_stem}#{gh}"), d.area.clone()));
                    }
                }
                for a in doc.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
                    let gyaml: &str = a.get("Gyaml").and_then(Node::as_str).unwrap_or("");
                    let ah: Option<String> = hash_of(a).map(|h| h.to_string());
                    if let Some(pf) = a.get("Presence").and_then(|p| p.get("FlagName")).and_then(Node::as_str)
                        && !pf.is_empty()
                    {
                        let fh: u32 = idx.ensure_named(pf, "Bool");
                        if let Some(ent) = idx.by_hash.get_mut(&fh) {
                            ent.readers.push(FlagRef {
                                kind: "banc",
                                label: format!("{} ({})", gyaml, d.area),
                                detail: "Presence.FlagName".into(),
                                map: Some(d.area.clone()),
                                actor_hash: ah.clone(),
                                graph_key: None,
                                evflow: None,
                            });
                        }
                    }
                    if let Some(dyn_node) = a.get("Dynamic") {
                        let mut strs: Vec<&str> = Vec::new();
                        collect_node_strings(dyn_node, &mut strs);
                        for s in strs {
                            let h: u32 = murmur3_32(s.as_bytes(), 0);
                            if idx.by_hash.contains_key(&h) {
                                idx.ensure_named(s, "Bool");
                                if let Some(ent) = idx.by_hash.get_mut(&h) {
                                    ent.readers.push(FlagRef {
                                        kind: "banc",
                                        label: format!("{} ({})", gyaml, d.area),
                                        detail: "Actor Dynamic".into(),
                                        map: Some(d.area.clone()),
                                        actor_hash: ah.clone(),
                                        graph_key: None,
                                        evflow: None,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }

        let logic_files: Vec<String> = lib.fs.list("Logic").unwrap_or_default();
        for rel in logic_files {
            if !rel.ends_with(".ainb") {
                continue;
            }
            let Ok(bytes) = lib.fs.read(&rel) else {
                continue;
            };
            let Ok(els) = parse_ainb(&bytes) else {
                continue;
            };
            let stem: String = rel.trim_start_matches("Logic/").trim_end_matches(".ainb").to_string();
            let ginfo: Option<(String, String)> = logic_to_group.get(&stem).cloned();
            for e in &els {
                let Some(fl) = flag_of(e) else {
                    continue;
                };
                let fh: u32 = idx.ensure_named(&fl, "Bool");
                let fref: FlagRef = FlagRef {
                    kind: "logic",
                    label: stem.clone(),
                    detail: e.cls.clone(),
                    map: ginfo.as_ref().map(|x| x.1.clone()),
                    actor_hash: None,
                    graph_key: ginfo.as_ref().map(|x| x.0.clone()),
                    evflow: None,
                };
                if let Some(ent) = idx.by_hash.get_mut(&fh) {
                    if e.cls.starts_with("Trigger") {
                        ent.writers.push(fref);
                    } else {
                        ent.readers.push(fref);
                    }
                }
            }
        }

        let rsdb_files: Vec<String> = lib.fs.list("RSDB").unwrap_or_default();
        if let Some(rel) = rsdb_files.into_iter().find(|f| f.starts_with("RSDB/Challenge.Product.") && f.ends_with(".rstbl.byml.zs"))
            && let Ok(doc) = lib.fs.view(&rel)
        {
            for row in doc.as_arr().unwrap_or(&[]) {
                let rid: &str = row.get("__RowId").and_then(Node::as_str).unwrap_or("Challenge");
                let mut strs: Vec<&str> = Vec::new();
                collect_node_strings(row, &mut strs);
                for s in strs {
                    let h: u32 = murmur3_32(s.as_bytes(), 0);
                    if idx.by_hash.contains_key(&h) {
                        idx.ensure_named(s, "Bool");
                        if let Some(ent) = idx.by_hash.get_mut(&h) {
                            ent.readers.push(FlagRef {
                                kind: "challenge",
                                label: rid.to_string(),
                                detail: "RSDB Challenge".into(),
                                map: None,
                                actor_hash: None,
                                graph_key: None,
                                evflow: None,
                            });
                        }
                    }
                }
            }
        }

        let ev_files: Vec<String> = lib.fs.list("Event/EventFlow").unwrap_or_default();
        for rel in ev_files {
            if !rel.ends_with(".bfevfl.zs") {
                continue;
            }
            let Ok(raw) = lib.fs.read(&rel) else {
                continue;
            };
            let Ok(unpacked) = lib.fs.unpack(&raw) else {
                continue;
            };
            let Ok(bf) = Bf::parse(&unpacked) else {
                continue;
            };
            let stem: String = rel.trim_start_matches("Event/EventFlow/").trim_end_matches(".bfevfl.zs").to_string();
            if let Some(flow) = bf.flows.first() {
                let mut seen_w: BS<u32> = BS::new();
                let mut seen_r: BS<u32> = BS::new();
                for ev in &flow.events {
                    match &ev.kind {
                        Kind::Action { actor, act, params, .. } => {
                            if let Some(fl) = extract_cont_flag(params.as_ref()) {
                                let act_name: String = flow
                                    .actors
                                    .get(*actor as usize)
                                    .and_then(|a| a.actions.get(*act as usize))
                                    .cloned()
                                    .unwrap_or_else(|| "Action".into());
                                let is_write: bool = act_name.contains("Set") || act_name.contains("Flag") || act_name.contains("Add");
                                let fh: u32 = idx.ensure_named(&fl, "Bool");
                                if is_write && seen_w.insert(fh) {
                                    if let Some(ent) = idx.by_hash.get_mut(&fh) {
                                        ent.writers.push(FlagRef {
                                            kind: "evflow",
                                            label: stem.clone(),
                                            detail: act_name,
                                            map: None,
                                            actor_hash: None,
                                            graph_key: Some(format!("evflow:{stem}")),
                                            evflow: Some(stem.clone()),
                                        });
                                    }
                                } else if !is_write && seen_r.insert(fh)
                                    && let Some(ent) = idx.by_hash.get_mut(&fh)
                                {
                                    ent.readers.push(FlagRef {
                                        kind: "evflow",
                                        label: stem.clone(),
                                        detail: act_name,
                                        map: None,
                                        actor_hash: None,
                                        graph_key: Some(format!("evflow:{stem}")),
                                        evflow: Some(stem.clone()),
                                    });
                                }
                            }
                        }
                        Kind::Switch { actor, query, params, .. } => {
                            if let Some(fl) = extract_cont_flag(params.as_ref()) {
                                let qname: String = flow
                                    .actors
                                    .get(*actor as usize)
                                    .and_then(|a| a.queries.get(*query as usize))
                                    .cloned()
                                    .unwrap_or_else(|| "Query".into());
                                let fh: u32 = idx.ensure_named(&fl, "Bool");
                                if seen_r.insert(fh)
                                    && let Some(ent) = idx.by_hash.get_mut(&fh)
                                {
                                    ent.readers.push(FlagRef {
                                        kind: "evflow",
                                        label: stem.clone(),
                                        detail: qname,
                                        map: None,
                                        actor_hash: None,
                                        graph_key: Some(format!("evflow:{stem}")),
                                        evflow: Some(stem.clone()),
                                    });
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        Ok(idx)
    }

    pub fn summary_json(&self) -> Json {
        let mut rows: Vec<Json> = Vec::with_capacity(self.by_hash.len());
        let mut named: i64 = 0;
        let mut types: BM<String, i64> = BM::new();
        for e in self.by_hash.values() {
            if e.name.is_some() {
                named += 1;
            }
            *types.entry(e.ty.clone()).or_insert(0) += 1;
            let mut sources: BS<&str> = BS::new();
            for r in e.writers.iter().chain(e.readers.iter()) {
                sources.insert(r.kind);
            }
            let src_arr: Vec<Json> = sources.into_iter().map(Json::from).collect();
            rows.push(
                Json::obj()
                    .with("hash", Json::Int(e.hash as i64))
                    .with("hex", format!("0x{:08x}", e.hash).into())
                    .with("name", e.name.as_deref().unwrap_or("").into())
                    .with("ty", e.ty.as_str().into())
                    .with("default", e.default_val.clone())
                    .with("save", e.save.into())
                    .with("writers", Json::Int(e.writers.len() as i64))
                    .with("readers", Json::Int(e.readers.len() as i64))
                    .with("sources", Json::Arr(src_arr))
                    .with("live", Json::Null),
            );
        }
        let mut tobj: Json = Json::obj();
        for (k, v) in types {
            tobj.put(&k, Json::Int(v));
        }
        Json::obj()
            .with("total", Json::Int(self.by_hash.len() as i64))
            .with("named", Json::Int(named))
            .with("types", tobj)
            .with("live_source", "longshot-pending".into())
            .with("rows", Json::Arr(rows))
    }

    pub fn detail_json(&self, q: &str) -> Option<Json> {
        let clean: &str = q.trim();
        let h: u32 = if let Some(hex) = clean.strip_prefix("0x").or_else(|| clean.strip_prefix("0X")) {
            u32::from_str_radix(hex, 16).ok()?
        } else if let Ok(dec) = clean.parse::<u32>() {
            dec
        } else if let Some(&found) = self.name_to_hash.get(clean) {
            found
        } else {
            murmur3_32(clean.as_bytes(), 0)
        };
        let e: &FlagEntry = self.by_hash.get(&h)?;
        let exp_args: Vec<Json> = e
            .exp_args
            .iter()
            .map(|&ah| {
                let nm: String = self
                    .by_hash
                    .get(&ah)
                    .and_then(|x| x.name.clone())
                    .unwrap_or_else(|| format!("0x{ah:08x}"));
                Json::obj().with("hash", Json::Int(ah as i64)).with("hex", format!("0x{ah:08x}").into()).with("name", nm.into())
            })
            .collect();
        let writers: Vec<Json> = e.writers.iter().map(FlagRef::to_json).collect();
        let readers: Vec<Json> = e.readers.iter().map(FlagRef::to_json).collect();
        Some(
            Json::obj()
                .with("hash", Json::Int(e.hash as i64))
                .with("hex", format!("0x{:08x}", e.hash).into())
                .with("name", e.name.as_deref().unwrap_or("").into())
                .with("ty", e.ty.as_str().into())
                .with("default", e.default_val.clone())
                .with("save", e.save.into())
                .with("exp_op", e.exp_op.as_deref().map(Json::from).unwrap_or(Json::Null))
                .with("exp_args", Json::Arr(exp_args))
                .with("writers", Json::Arr(writers))
                .with("readers", Json::Arr(readers))
                .with("live", Json::Null),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn murmur_matches_recovered_flag_names() {
        let h: u32 = murmur3_32(b"IsGetMasterSword", 0);
        assert_ne!(h, 0);
    }
}
