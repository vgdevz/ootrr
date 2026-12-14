use std::collections::{BTreeMap as BM, BTreeSet as BS, HashMap as HM};
use std::fs;

use ootrr_core::bfevfl::{Bf, Cont, Flow, Kind, Val, flow::NONE};
use ootrr_core::byml::Node;
use ootrr_core::error::{Error, Res};
use ootrr_core::json::Json;

use crate::library::Library;

fn val_to_json(v: &Val) -> Json {
    match v {
        Val::Arg(s) | Val::Str(s) => Json::from(s.as_str()),
        Val::Int(n) => Json::Int(*n as i64),
        Val::Bool(b) => Json::Bool(*b != 0),
        Val::Float(f) => {
            let r: f64 = ((*f as f64) * 10000.0).round() / 10000.0;
            if r.is_finite() { Json::Num(r) } else { Json::Null }
        }
        Val::Ints(xs) => Json::Arr(xs.iter().map(|n| Json::Int(*n as i64)).collect()),
        Val::Bools(xs) => Json::Arr(xs.iter().map(|b| Json::Bool(*b != 0)).collect()),
        Val::Floats(xs) => Json::Arr(
            xs.iter()
                .map(|f| {
                    let r: f64 = ((*f as f64) * 10000.0).round() / 10000.0;
                    if r.is_finite() { Json::Num(r) } else { Json::Null }
                })
                .collect(),
        ),
        Val::Strs(xs) => Json::Arr(xs.iter().map(|s| Json::from(s.as_str())).collect()),
        Val::Actor(a, b) => Json::from(if b.is_empty() { a.clone() } else { format!("{a}({b})") }),
        Val::Key(a, b) => Json::from(if b.is_empty() { a.clone() } else { format!("{a}:{b}") }),
    }
}

fn cont_to_params(c: Option<&Cont>) -> Json {
    let mut obj: Json = Json::obj();
    if let Some(cont) = c {
        for (k, v) in &cont.items {
            obj.put(k, val_to_json(v));
        }
    }
    obj
}

fn extract_flag_param(c: Option<&Cont>) -> Option<String> {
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

pub fn list_eventflows(lib: &Library) -> Vec<(String, Option<usize>)> {
    let mut found: BM<String, Option<usize>> = BM::new();
    if let Ok(files) = lib.fs.list("Event/EventFlow") {
        for f in files {
            if let Some(stem) = f.strip_prefix("Event/EventFlow/").and_then(|s| s.strip_suffix(".bfevfl.zs")) {
                found.insert(stem.to_string(), None);
            }
        }
    }
    for (mi, m) in lib.mods.iter().enumerate() {
        let dir = m.root.join("Event").join("EventFlow");
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let nm: String = e.file_name().to_string_lossy().into_owned();
            if let Some(stem) = nm.strip_suffix(".bfevfl.zs") {
                found.insert(stem.to_string(), Some(mi));
            }
        }
    }
    found.into_iter().collect()
}

fn file_stem(raw: &str) -> &str {
    let name: &str = raw.rsplit('/').next().unwrap_or(raw);
    name.split('.').next().unwrap_or("")
}

fn pick_event_setting(fc: Option<&str>, tl: Option<&str>, entry: Option<&str>) -> Option<(String, String)> {
    if let Some(f) = fc {
        let stem: &str = file_stem(f);
        if !stem.is_empty() && stem != "DefaultParentEvent" {
            return Some((stem.to_string(), entry.unwrap_or("").to_string()));
        }
    }
    if let Some(t) = tl {
        let stem: &str = file_stem(t);
        if !stem.is_empty() {
            return Some((stem.to_string(), String::new()));
        }
    }
    None
}

pub fn event_setting_map(lib: &mut Library) -> HM<String, (String, String)> {
    let mut out: HM<String, (String, String)> = HM::new();
    let files: Vec<String> = lib.fs.list("RSDB").unwrap_or_default();
    let Some(rel) = files.into_iter().find(|f| f.starts_with("RSDB/EventSetting.Product.") && f.ends_with(".rstbl.byml.zs")) else {
        return out;
    };
    let Ok(doc) = lib.fs.view(&rel) else {
        return out;
    };
    let rows: &[Node] = doc.as_arr().unwrap_or(&[]);
    for row in rows {
        let Some(id) = row.get("__RowId").and_then(Node::as_str) else {
            continue;
        };
        let fc: Option<&str> = row.get("FlowchartFileName").and_then(Node::as_str);
        let tl: Option<&str> = row.get("TimelineFileName").and_then(Node::as_str);
        let entry: Option<&str> = row.get("EntryPointName").and_then(Node::as_str);
        if let Some((stem, ep)) = pick_event_setting(fc, tl, entry) {
            out.insert(id.to_string(), (stem, ep));
        }
    }
    out
}

fn read_bfevfl_bytes(lib: &mut Library, stem: &str, mod_idx: Option<usize>) -> Res<(Vec<u8>, bool)> {
    let rel: String = format!("Event/EventFlow/{stem}.bfevfl.zs");
    if let Some(mi) = mod_idx
        && let Some(m) = lib.mods.get(mi).cloned()
        && let Some(raw) = m.read(&rel)?
    {
        let unpacked: Vec<u8> = lib.fs.unpack(&raw)?;
        return Ok((unpacked, true));
    }
    let raw: Vec<u8> = lib.fs.read(&rel)?;
    let unpacked: Vec<u8> = lib.fs.unpack(&raw)?;
    Ok((unpacked, false))
}

fn actor_name(flow: &Flow, idx: u16) -> String {
    flow.actors.get(idx as usize).map_or_else(|| format!("Actor#{idx}"), |a| a.name.clone())
}

fn pin_list(pins: &[String]) -> Json {
    let mut seen: BS<&str> = BS::new();
    let mut out: Vec<Json> = Vec::new();
    for p in pins {
        if seen.insert(p.as_str()) {
            out.push(Json::obj().with("name", p.as_str().into()));
        }
    }
    Json::Arr(out)
}

fn build_flow_record(bf: &Bf, stem: &str, focus_entry: Option<&str>, from_mod: bool) -> Json {
    let mut nodes: Vec<Json> = Vec::new();
    let mut wires: Vec<Json> = Vec::new();
    let mut gd_reads: BM<String, Vec<String>> = BM::new();
    let mut gd_writes: BM<String, Vec<String>> = BM::new();
    let mut entries_list: Vec<Json> = Vec::new();

    if let Some(flow) = bf.flows.first() {
        let mut node_ins: HM<String, Vec<String>> = HM::new();
        let mut node_outs: HM<String, Vec<String>> = HM::new();

        for (ei, entry) in flow.entries.iter().enumerate() {
            let nid: String = format!("entry:{ei}");
            entries_list.push(Json::from(entry.name.as_str()));
            let mut params: Json = Json::obj().with("entry", entry.name.as_str().into());
            if focus_entry == Some(entry.name.as_str()) {
                params.put("focused", true.into());
            }
            if !entry.vars.is_empty() {
                let vs: Vec<Json> = entry.vars.iter().map(|v| Json::from(v.name.as_str())).collect();
                params.put("vars", Json::Arr(vs));
            }
            let mut outs: Vec<String> = Vec::new();
            if entry.main != NONE && (entry.main as usize) < flow.events.len() {
                let dst: String = format!("ev:{}", entry.main);
                outs.push("Start".into());
                node_ins.entry(dst.clone()).or_default().push("Exec".into());
                wires.push(
                    Json::obj()
                        .with("from", Json::Arr(vec![nid.as_str().into(), "Start".into()]))
                        .with("to", Json::Arr(vec![dst.into(), "Exec".into()]))
                        .with("kind", "exec".into()),
                );
            }
            nodes.push(
                Json::obj()
                    .with("id", nid.as_str().into())
                    .with("cls", "EntryPoint".into())
                    .with("short", entry.name.as_str().into())
                    .with("module", Json::Null)
                    .with("params", params)
                    .with("ins", Json::Arr(Vec::new()))
                    .with("outs", pin_list(&outs)),
            );
        }

        let mut ev_nodes: Vec<(String, String, String, Json)> = Vec::with_capacity(flow.events.len());
        for (i, ev) in flow.events.iter().enumerate() {
            let nid: String = format!("ev:{i}");
            let (cls, short, mut params): (String, String, Json) = match &ev.kind {
                Kind::Action { next, actor, act, params } => {
                    let an: String = actor_name(flow, *actor);
                    let act_name: String = flow
                        .actors
                        .get(*actor as usize)
                        .and_then(|a| a.actions.get(*act as usize))
                        .cloned()
                        .unwrap_or_else(|| format!("Action#{act}"));
                    let mut p: Json = cont_to_params(params.as_ref());
                    p.put("actor", an.as_str().into());
                    p.put("action", act_name.as_str().into());
                    if let Some(fl) = extract_flag_param(params.as_ref()) {
                        if act_name.contains("Set") || act_name.contains("Flag") || act_name.contains("Add") {
                            gd_writes.entry(fl).or_default().push(nid.clone());
                        } else {
                            gd_reads.entry(fl).or_default().push(nid.clone());
                        }
                    }
                    if *next != NONE && (*next as usize) < flow.events.len() {
                        let dst: String = format!("ev:{next}");
                        node_outs.entry(nid.clone()).or_default().push("Next".into());
                        node_ins.entry(dst.clone()).or_default().push("Exec".into());
                        wires.push(
                            Json::obj()
                                .with("from", Json::Arr(vec![nid.as_str().into(), "Next".into()]))
                                .with("to", Json::Arr(vec![dst.into(), "Exec".into()]))
                                .with("kind", "exec".into()),
                        );
                    }
                    (format!("{an}.{act_name}"), act_name, p)
                }
                Kind::Switch { actor, query, cases, params } => {
                    let an: String = actor_name(flow, *actor);
                    let qname: String = flow
                        .actors
                        .get(*actor as usize)
                        .and_then(|a| a.queries.get(*query as usize))
                        .cloned()
                        .unwrap_or_else(|| format!("Query#{query}"));
                    let mut p: Json = cont_to_params(params.as_ref());
                    p.put("actor", an.as_str().into());
                    p.put("query", qname.as_str().into());
                    if let Some(fl) = extract_flag_param(params.as_ref()) {
                        gd_reads.entry(fl).or_default().push(nid.clone());
                    }
                    for c in cases {
                        if c.ev != NONE && (c.ev as usize) < flow.events.len() {
                            let lbl: String = format!("case {}", c.val);
                            let dst: String = format!("ev:{}", c.ev);
                            node_outs.entry(nid.clone()).or_default().push(lbl.clone());
                            node_ins.entry(dst.clone()).or_default().push("Exec".into());
                            wires.push(
                                Json::obj()
                                    .with("from", Json::Arr(vec![nid.as_str().into(), lbl.as_str().into()]))
                                    .with("to", Json::Arr(vec![dst.into(), "Exec".into()]))
                                    .with("kind", "exec".into())
                                    .with("name", lbl.into()),
                            );
                        }
                    }
                    (format!("{an}?{qname}"), qname, p)
                }
                Kind::Fork { join, forks } => {
                    let mut p: Json = Json::obj();
                    if *join != NONE {
                        p.put("join", format!("ev:{join}").into());
                    }
                    for (fi, f) in forks.iter().enumerate() {
                        if *f != NONE && (*f as usize) < flow.events.len() {
                            let lbl: String = format!("Branch {}", fi + 1);
                            let dst: String = format!("ev:{f}");
                            node_outs.entry(nid.clone()).or_default().push(lbl.clone());
                            node_ins.entry(dst.clone()).or_default().push("Exec".into());
                            wires.push(
                                Json::obj()
                                    .with("from", Json::Arr(vec![nid.as_str().into(), lbl.into()]))
                                    .with("to", Json::Arr(vec![dst.into(), "Exec".into()]))
                                    .with("kind", "exec".into()),
                            );
                        }
                    }
                    ("Fork".into(), "Fork".into(), p)
                }
                Kind::Join { next } => {
                    if *next != NONE && (*next as usize) < flow.events.len() {
                        let dst: String = format!("ev:{next}");
                        node_outs.entry(nid.clone()).or_default().push("Next".into());
                        node_ins.entry(dst.clone()).or_default().push("Exec".into());
                        wires.push(
                            Json::obj()
                                .with("from", Json::Arr(vec![nid.as_str().into(), "Next".into()]))
                                .with("to", Json::Arr(vec![dst.into(), "Exec".into()]))
                                .with("kind", "exec".into()),
                        );
                    }
                    ("Join".into(), "Join".into(), Json::obj())
                }
                Kind::Sub { next, params, flow: sf, entry } => {
                    let mut p: Json = cont_to_params(params.as_ref());
                    let target_flow: String = if sf.is_empty() { stem.to_string() } else { sf.clone() };
                    p.put("flow", target_flow.as_str().into());
                    p.put("entry", entry.as_str().into());
                    if *next != NONE && (*next as usize) < flow.events.len() {
                        let dst: String = format!("ev:{next}");
                        node_outs.entry(nid.clone()).or_default().push("Next".into());
                        node_ins.entry(dst.clone()).or_default().push("Exec".into());
                        wires.push(
                            Json::obj()
                                .with("from", Json::Arr(vec![nid.as_str().into(), "Next".into()]))
                                .with("to", Json::Arr(vec![dst.into(), "Exec".into()]))
                                .with("kind", "exec".into()),
                        );
                    }
                    ("SubFlow".into(), format!("{target_flow}:{entry}"), p)
                }
                Kind::SubSwitch { cases, params, flow: sf, entry } => {
                    let mut p: Json = cont_to_params(params.as_ref());
                    let target_flow: String = if sf.is_empty() { stem.to_string() } else { sf.clone() };
                    p.put("flow", target_flow.as_str().into());
                    p.put("entry", entry.as_str().into());
                    for c in cases {
                        if c.ev != NONE && (c.ev as usize) < flow.events.len() {
                            let lbl: String = format!("case {}", c.val);
                            let dst: String = format!("ev:{}", c.ev);
                            node_outs.entry(nid.clone()).or_default().push(lbl.clone());
                            node_ins.entry(dst.clone()).or_default().push("Exec".into());
                            wires.push(
                                Json::obj()
                                    .with("from", Json::Arr(vec![nid.as_str().into(), lbl.as_str().into()]))
                                    .with("to", Json::Arr(vec![dst.into(), "Exec".into()]))
                                    .with("kind", "exec".into())
                                    .with("name", lbl.into()),
                            );
                        }
                    }
                    ("SubFlowSwitch".into(), format!("{target_flow}:{entry}"), p)
                }
                Kind::Label { hash } => ("Label".into(), format!("0x{hash:08x}"), Json::obj().with("hash", format!("0x{hash:08x}").into())),
            };
            if !ev.name.is_empty() {
                params.put("event_id", ev.name.as_str().into());
            }
            ev_nodes.push((nid, cls, short, params));
        }

        for (nid, cls, short, params) in ev_nodes {
            let ins: Json = pin_list(node_ins.get(&nid).map_or(&[], Vec::as_slice));
            let outs: Json = pin_list(node_outs.get(&nid).map_or(&[], Vec::as_slice));
            nodes.push(
                Json::obj()
                    .with("id", nid.as_str().into())
                    .with("cls", cls.as_str().into())
                    .with("short", short.as_str().into())
                    .with("module", Json::Null)
                    .with("params", params)
                    .with("ins", ins)
                    .with("outs", outs),
            );
        }
    } else {
        for (ti, tl) in bf.tls.iter().enumerate() {
            let nid: String = format!("tl:{ti}");
            let params: Json = Json::obj()
                .with("duration", Json::Int(tl.dur as i64))
                .with("actors", Json::Int(tl.actors.len() as i64))
                .with("clips", Json::Int(tl.clips.len() as i64))
                .with("triggers", Json::Int(tl.trigs.len() as i64));
            nodes.push(
                Json::obj()
                    .with("id", nid.as_str().into())
                    .with("cls", "EventTimeline".into())
                    .with("short", tl.name.as_str().into())
                    .with("module", Json::Null)
                    .with("params", params)
                    .with("ins", Json::Arr(Vec::new()))
                    .with("outs", Json::Arr(Vec::new())),
            );
        }
    }

    let mut gd: Json = Json::obj();
    let flags: BS<&String> = gd_reads.keys().chain(gd_writes.keys()).collect();
    for fl in flags {
        let r: Vec<Json> = gd_reads.get(fl).map_or(&[][..], Vec::as_slice).iter().map(|s| s.as_str().into()).collect();
        let w: Vec<Json> = gd_writes.get(fl).map_or(&[][..], Vec::as_slice).iter().map(|s| s.as_str().into()).collect();
        gd.put(fl, Json::obj().with("reads", Json::Arr(r)).with("writes", Json::Arr(w)));
    }

    let key: String = format!("evflow:{stem}");
    Json::obj()
        .with("key", key.into())
        .with("type", "evflow".into())
        .with("file", stem.into())
        .with("title", stem.into())
        .with("source", if from_mod { "mod" } else { "game" }.into())
        .with("entries", Json::Arr(entries_list))
        .with("nodes", Json::Arr(nodes))
        .with("frames", Json::Arr(Vec::new()))
        .with("wires", Json::Arr(wires))
        .with("gamedata", gd)
}

pub fn eventflow_graph(lib: &mut Library, raw_name: &str, mod_idx: Option<usize>) -> Res<Json> {
    let clean: &str = raw_name.trim_start_matches("evflow:").trim_end_matches(".bfevfl.zs").trim_end_matches(".bfevfl");
    let (stem, focus_entry): (String, Option<String>) = if read_bfevfl_bytes(lib, clean, mod_idx).is_ok() {
        (clean.to_string(), None)
    } else {
        let es: HM<String, (String, String)> = event_setting_map(lib);
        if let Some((f, e)) = es.get(clean) {
            (f.clone(), if e.is_empty() { None } else { Some(e.clone()) })
        } else {
            return Err(Error::Msg(format!("no EventFlow named {clean}")));
        }
    };
    let (bytes, from_mod): (Vec<u8>, bool) = read_bfevfl_bytes(lib, &stem, mod_idx)?;
    let bf: Bf = Bf::parse(&bytes)?;
    Ok(build_flow_record(&bf, &stem, focus_entry.as_deref(), from_mod))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_flag_param_picks_gamedata_string() {
        let c: Cont = Cont {
            items: vec![
                ("Other".into(), Val::Int(1)),
                ("GameDataName".into(), Val::Str("IsGetMasterSword".into())),
            ],
        };
        assert_eq!(extract_flag_param(Some(&c)).as_deref(), Some("IsGetMasterSword"));
    }

    #[test]
    fn file_stem_strips_directories_and_first_extension() {
        assert_eq!(file_stem("Work/Event/EventFlow/GatheringTokenGold.evfc"), "GatheringTokenGold");
        assert_eq!(file_stem("Work/Event/EventFlow/Dm_FinalBattle_0000.evtm"), "Dm_FinalBattle_0000");
        assert_eq!(file_stem("Simple.bfevfl.zs"), "Simple");
        assert_eq!(file_stem("NoExt"), "NoExt");
        assert_eq!(file_stem(""), "");
    }

    #[test]
    fn pick_event_setting_prefers_real_flowchart_then_timeline_and_skips_default_parent() {
        assert_eq!(
            pick_event_setting(Some("Work/Event/EventFlow/AllSage.evfc"), None, Some("Navi_GuideSheik_UnderWell")),
            Some(("AllSage".to_string(), "Navi_GuideSheik_UnderWell".to_string()))
        );
        assert_eq!(
            pick_event_setting(Some("Work/Event/EventFlow/Dm_HrlField_0020.evfc"), Some("Work/Event/EventFlow/Dummy.evtm"), Some("Enter")),
            Some(("Dm_HrlField_0020".to_string(), "Enter".to_string()))
        );
        assert_eq!(
            pick_event_setting(Some("Work/Event/EventFlow/DefaultParentEvent.evfc"), Some("Work/Event/EventFlow/Dm_FinalBattle_0000.evtm"), Some("IgnoreMe")),
            Some(("Dm_FinalBattle_0000".to_string(), String::new()))
        );
        assert_eq!(
            pick_event_setting(None, Some("Work/Event/EventFlow/Dm_Test.evtm"), Some("Entry")),
            Some(("Dm_Test".to_string(), String::new()))
        );
        assert_eq!(
            pick_event_setting(Some("Work/Event/EventFlow/DefaultParentEvent.evfc"), None, Some("Entry")),
            None
        );
        assert_eq!(pick_event_setting(None, None, Some("Entry")), None);
    }

    #[test]
    fn event_setting_map_and_graph_resolve_flowchart_and_timeline_ids_from_romfs() {
        let Some(root): Option<String> = std::env::var("OOTRR_ROMFS").ok().filter(|r| !r.is_empty()) else {
            return;
        };
        let mut lib: Library = Library::open(crate::files::Files::folder(std::path::Path::new(&root)).unwrap(), Vec::new()).unwrap();
        let es: HM<String, (String, String)> = event_setting_map(&mut lib);
        assert_eq!(es.len(), 2352);
        assert_eq!(
            es.get("NaviGuide_TokenGold_Over10"),
            Some(&("GatheringTokenGold".to_string(), "NaviGuide_TokenGold_Over10".to_string()))
        );
        assert_eq!(
            es.get("Navi_GuideSheik_UnderWell"),
            Some(&("AllSage".to_string(), "Navi_GuideSheik_UnderWell".to_string()))
        );
        assert_eq!(
            es.get("Dm_FinalBattle_0002"),
            Some(&("Dm_FinalBattle_0000".to_string(), String::new()))
        );

        let gold: Json = eventflow_graph(&mut lib, "NaviGuide_TokenGold_Over10", None).unwrap();
        assert_eq!(gold.get("file").and_then(Json::as_str), Some("GatheringTokenGold"));
        let gold_nodes: &[Json] = gold.get("nodes").and_then(Json::as_arr).unwrap();
        assert!(gold_nodes.iter().any(|n| {
            let p: Option<&Json> = n.get("params");
            p.and_then(|o| o.get("entry")).and_then(Json::as_str) == Some("NaviGuide_TokenGold_Over10")
                && p.and_then(|o| o.get("focused")).and_then(Json::as_bool) == Some(true)
        }));

        let sheik: Json = eventflow_graph(&mut lib, "Navi_GuideSheik_UnderWell", None).unwrap();
        assert_eq!(sheik.get("file").and_then(Json::as_str), Some("AllSage"));
        let sheik_nodes: &[Json] = sheik.get("nodes").and_then(Json::as_arr).unwrap();
        assert!(sheik_nodes.iter().any(|n| {
            let p: Option<&Json> = n.get("params");
            p.and_then(|o| o.get("entry")).and_then(Json::as_str) == Some("Navi_GuideSheik_UnderWell")
                && p.and_then(|o| o.get("focused")).and_then(Json::as_bool) == Some(true)
        }));

        let tl: Json = eventflow_graph(&mut lib, "Dm_FinalBattle_0000", None).unwrap();
        assert_eq!(tl.get("file").and_then(Json::as_str), Some("Dm_FinalBattle_0000"));
        let tl_nodes: &[Json] = tl.get("nodes").and_then(Json::as_arr).unwrap();
        assert!(!tl_nodes.is_empty());
        assert!(tl_nodes.iter().all(|n| {
            n.get("cls").and_then(Json::as_str) == Some("EventTimeline")
                && n.get("params").and_then(|p| p.get("focused")).is_none()
        }));
    }
}
