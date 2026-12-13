use std::collections::{BTreeMap as BM, BTreeSet as BS, HashMap as HM};
use std::fs;

use ootrr_core::bfevfl::{Actor, Bf, Clip, Cont, Flow, Kind, Shot, Timeline, Trig, Val, flow::NONE};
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
        let dir: std::path::PathBuf = m.root.join("Event").join("EventFlow");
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

struct FlowGraph {
    nodes: Vec<Json>,
    wires: Vec<Json>,
    gd_reads: BM<String, Vec<String>>,
    gd_writes: BM<String, Vec<String>>,
}

fn frame_num(f: f32) -> Json {
    let r: f64 = ((f as f64) * 10000.0).round() / 10000.0;
    if !r.is_finite() {
        Json::Null
    } else if r.fract() == 0.0 && (-9.2e18..=9.2e18).contains(&r) {
        Json::Int(r as i64)
    } else {
        Json::Num(r)
    }
}

fn frame_label(f: f32) -> String {
    match frame_num(f) {
        Json::Int(n) => n.to_string(),
        Json::Num(v) => v.to_string(),
        _ => "?".to_string(),
    }
}

fn track_action_flag(c: Option<&Cont>, act_name: &str, nid: &str, g: &mut FlowGraph) {
    if let Some(fl) = extract_flag_param(c) {
        if act_name.contains("Set") || act_name.contains("Flag") || act_name.contains("Add") {
            g.gd_writes.entry(fl).or_default().push(nid.to_string());
        } else {
            g.gd_reads.entry(fl).or_default().push(nid.to_string());
        }
    }
}

fn merge_cont_params(dst: &mut Json, c: Option<&Cont>, skip: &[&str]) {
    if let Some(cont) = c {
        for (k, v) in &cont.items {
            if !skip.contains(&k.as_str()) {
                dst.put(k, val_to_json(v));
            }
        }
    }
}

fn resolve_tl_action(tl: &Timeline, actor_idx: u16, act_idx: u16, fallback: &str) -> (String, String, String, String) {
    let actor_opt: Option<&Actor> = tl.actors.get(actor_idx as usize);
    let act_opt: Option<&String> = actor_opt.and_then(|a| a.actions.get(act_idx as usize));
    match (actor_opt, act_opt) {
        (Some(a), Some(act)) => (format!("{}.{}", a.name, act), act.clone(), a.name.clone(), act.clone()),
        (Some(a), None) => (fallback.to_string(), a.name.clone(), a.name.clone(), format!("Action#{act_idx}")),
        (None, _) => (
            fallback.to_string(),
            fallback.to_string(),
            format!("Actor#{actor_idx}"),
            format!("Action#{act_idx}"),
        ),
    }
}

fn trig_kind_tag(k: u8) -> String {
    match k {
        1 => "start".to_string(),
        2 => "end".to_string(),
        other => format!("kind{other}"),
    }
}

fn trig_frame(tl: &Timeline, t: &Trig) -> f32 {
    let Some(c): Option<&Clip> = tl.clips.get(t.clip as usize) else {
        return 0.0;
    };
    match t.kind {
        2 => c.start + c.dur,
        _ => c.start,
    }
}

fn build_tl_node(tl_nid: &str, tl: &Timeline, outs: &[String], g: &mut FlowGraph) -> Json {
    let mut p: Json = cont_to_params(tl.params.as_ref());
    if let Some(fl) = extract_flag_param(tl.params.as_ref()) {
        g.gd_reads.entry(fl).or_default().push(tl_nid.to_string());
    }
    p.put("duration", frame_num(tl.dur));
    p.put("actors", Json::Int(tl.actors.len() as i64));
    p.put("clips", Json::Int(tl.clips.len() as i64));
    p.put("triggers", Json::Int(tl.trigs.len() as i64));
    p.put("shots", Json::Int(tl.shots.len() as i64));
    p.put("subs", Json::Int(tl.subs.len() as i64));
    if !tl.subs.is_empty() {
        p.put("sub_names", Json::strs(tl.subs.iter().map(String::as_str)));
    }
    p.put("cuts", Json::Int(tl.cuts.len() as i64));
    if !tl.cuts.is_empty() {
        let mut order: Vec<usize> = (0..tl.cuts.len()).collect();
        order.sort_by(|&a, &b| tl.cuts[a].start.total_cmp(&tl.cuts[b].start).then_with(|| a.cmp(&b)));
        let names: Vec<Json> = order
            .iter()
            .filter_map(|&i| tl.cuts.get(i))
            .map(|c| {
                if let Some(fl) = extract_flag_param(c.params.as_ref()) {
                    g.gd_reads.entry(fl).or_default().push(tl_nid.to_string());
                }
                Json::from(format!("{}@{}", c.name, frame_label(c.start)))
            })
            .collect();
        p.put("cut_names", Json::Arr(names));
    }
    Json::obj()
        .with("id", tl_nid.into())
        .with("cls", "EventTimeline".into())
        .with("short", tl.name.as_str().into())
        .with("module", Json::Null)
        .with("params", p)
        .with("ins", Json::Arr(Vec::new()))
        .with("outs", pin_list(outs))
}

fn emit_tl_clip(
    ti: usize,
    ci: usize,
    tl: &Timeline,
    tl_nid: &str,
    clip_outs: &HM<usize, Vec<String>>,
    exec_ins: &Json,
    g: &mut FlowGraph,
) {
    let Some(c): Option<&Clip> = tl.clips.get(ci) else {
        return;
    };
    let nid: String = format!("tl:{ti}:clip:{ci}");
    let (cls, short, actor_nm, action_nm): (String, String, String, String) =
        resolve_tl_action(tl, c.actor, c.act, "TimelineClip");
    let start_s: String = frame_label(c.start);
    let end_val: f32 = c.start + c.dur;
    let end_s: String = frame_label(end_val);
    let mut p: Json = Json::obj()
        .with("actor", actor_nm.as_str().into())
        .with("action", action_nm.as_str().into())
        .with("start", frame_num(c.start))
        .with("dur", frame_num(c.dur))
        .with("end", frame_num(end_val))
        .with("flags", Json::Int(c.flags as i64));
    merge_cont_params(&mut p, c.params.as_ref(), &["actor", "action", "start", "dur", "end", "flags"]);
    track_action_flag(c.params.as_ref(), &action_nm, &nid, g);
    let outs: Json = pin_list(clip_outs.get(&ci).map_or(&[], Vec::as_slice));
    g.nodes.push(
        Json::obj()
            .with("id", nid.as_str().into())
            .with("cls", cls.as_str().into())
            .with("short", short.as_str().into())
            .with("module", Json::Null)
            .with("params", p)
            .with("ins", exec_ins.clone())
            .with("outs", outs),
    );
    let pin: String = format!("clip {ci} @{start_s}");
    g.wires.push(
        Json::obj()
            .with("from", Json::Arr(vec![tl_nid.into(), pin.into()]))
            .with("to", Json::Arr(vec![nid.into(), "Exec".into()]))
            .with("kind", "exec".into())
            .with("name", format!("f{start_s}..{end_s} {cls}").into()),
    );
}

fn emit_tl_shot(ti: usize, si: usize, tl: &Timeline, tl_nid: &str, exec_ins: &Json, g: &mut FlowGraph) {
    let Some(s): Option<&Shot> = tl.shots.get(si) else {
        return;
    };
    let nid: String = format!("tl:{ti}:shot:{si}");
    let (cls, short, actor_nm, action_nm): (String, String, String, String) =
        resolve_tl_action(tl, s.actor, s.act, "TimelineShot");
    let time_s: String = frame_label(s.time);
    let mut p: Json = Json::obj()
        .with("actor", actor_nm.as_str().into())
        .with("action", action_nm.as_str().into())
        .with("time", frame_num(s.time));
    merge_cont_params(&mut p, s.params.as_ref(), &["actor", "action", "time"]);
    track_action_flag(s.params.as_ref(), &action_nm, &nid, g);
    g.nodes.push(
        Json::obj()
            .with("id", nid.as_str().into())
            .with("cls", cls.as_str().into())
            .with("short", short.as_str().into())
            .with("module", Json::Null)
            .with("params", p)
            .with("ins", exec_ins.clone())
            .with("outs", Json::Arr(Vec::new())),
    );
    let pin: String = format!("shot {si} @{time_s}");
    g.wires.push(
        Json::obj()
            .with("from", Json::Arr(vec![tl_nid.into(), pin.into()]))
            .with("to", Json::Arr(vec![nid.into(), "Exec".into()]))
            .with("kind", "exec".into())
            .with("name", format!("f{time_s} {cls}").into()),
    );
}

fn emit_tl_trig(ti: usize, ri: usize, tl: &Timeline, exec_ins: &Json, g: &mut FlowGraph) {
    let Some(tr): Option<&Trig> = tl.trigs.get(ri) else {
        return;
    };
    let ci: usize = tr.clip as usize;
    let nid: String = format!("tl:{ti}:trig:{ri}");
    let clip_nid: String = format!("tl:{ti}:clip:{ci}");
    let tf: f32 = trig_frame(tl, tr);
    let tf_s: String = frame_label(tf);
    let tag: String = trig_kind_tag(tr.kind);
    let out_pin: String = format!("{tag} @{tf_s}");
    let p: Json = Json::obj()
        .with("clip", Json::Int(tr.clip as i64))
        .with("kind", Json::Int(tr.kind as i64))
        .with("pad", Json::Int(tr.pad as i64))
        .with("frame", frame_num(tf))
        .with("event", tag.as_str().into());
    let short: String = format!("@{tf_s} {tag} clip {ci}");
    g.nodes.push(
        Json::obj()
            .with("id", nid.as_str().into())
            .with("cls", "Trigger".into())
            .with("short", short.as_str().into())
            .with("module", Json::Null)
            .with("params", p)
            .with("ins", exec_ins.clone())
            .with("outs", Json::Arr(Vec::new())),
    );
    g.wires.push(
        Json::obj()
            .with("from", Json::Arr(vec![clip_nid.into(), out_pin.into()]))
            .with("to", Json::Arr(vec![nid.into(), "Exec".into()]))
            .with("kind", "exec".into())
            .with("name", format!("trig {ri} ({tag} @{tf_s})").into()),
    );
}

fn append_timeline_graph(ti: usize, tl: &Timeline, g: &mut FlowGraph) {
    let tl_nid: String = format!("tl:{ti}");
    let mut trig_order: Vec<usize> = (0..tl.trigs.len())
        .filter(|&ri| tl.trigs[ri].clip != u16::MAX && (tl.trigs[ri].clip as usize) < tl.clips.len())
        .collect();
    trig_order.sort_by(|&a, &b| {
        trig_frame(tl, &tl.trigs[a])
            .total_cmp(&trig_frame(tl, &tl.trigs[b]))
            .then_with(|| a.cmp(&b))
    });

    let mut clip_outs: HM<usize, Vec<String>> = HM::new();
    for &ri in &trig_order {
        let tr: &Trig = &tl.trigs[ri];
        let tf_s: String = frame_label(trig_frame(tl, tr));
        let tag: String = trig_kind_tag(tr.kind);
        clip_outs.entry(tr.clip as usize).or_default().push(format!("{tag} @{tf_s}"));
    }

    let mut entries: Vec<(f32, u8, usize)> = Vec::with_capacity(tl.clips.len() + tl.shots.len());
    for (ci, c) in tl.clips.iter().enumerate() {
        entries.push((c.start, 0, ci));
    }
    for (si, s) in tl.shots.iter().enumerate() {
        entries.push((s.time, 1, si));
    }
    entries.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2)));

    let mut tl_outs: Vec<String> = Vec::with_capacity(entries.len());
    for &(f, k, idx) in &entries {
        let lbl: String = frame_label(f);
        let prefix: &str = if k == 0 { "clip" } else { "shot" };
        tl_outs.push(format!("{prefix} {idx} @{lbl}"));
    }

    let tl_node: Json = build_tl_node(&tl_nid, tl, &tl_outs, g);
    g.nodes.push(tl_node);
    let exec_ins: Json = pin_list(&["Exec".to_string()]);
    for &(_, k, idx) in &entries {
        if k == 0 {
            emit_tl_clip(ti, idx, tl, &tl_nid, &clip_outs, &exec_ins, g);
        } else {
            emit_tl_shot(ti, idx, tl, &tl_nid, &exec_ins, g);
        }
    }
    for &ri in &trig_order {
        emit_tl_trig(ti, ri, tl, &exec_ins, g);
    }
}

fn build_flow_record(bf: &Bf, stem: &str, focus_entry: Option<&str>, from_mod: bool) -> Json {
    let mut g: FlowGraph = FlowGraph {
        nodes: Vec::new(),
        wires: Vec::new(),
        gd_reads: BM::new(),
        gd_writes: BM::new(),
    };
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
                g.wires.push(
                    Json::obj()
                        .with("from", Json::Arr(vec![nid.as_str().into(), "Start".into()]))
                        .with("to", Json::Arr(vec![dst.into(), "Exec".into()]))
                        .with("kind", "exec".into()),
                );
            }
            g.nodes.push(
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
                    track_action_flag(params.as_ref(), &act_name, &nid, &mut g);
                    if *next != NONE && (*next as usize) < flow.events.len() {
                        let dst: String = format!("ev:{next}");
                        node_outs.entry(nid.clone()).or_default().push("Next".into());
                        node_ins.entry(dst.clone()).or_default().push("Exec".into());
                        g.wires.push(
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
                        g.gd_reads.entry(fl).or_default().push(nid.clone());
                    }
                    for c in cases {
                        if c.ev != NONE && (c.ev as usize) < flow.events.len() {
                            let lbl: String = format!("case {}", c.val);
                            let dst: String = format!("ev:{}", c.ev);
                            node_outs.entry(nid.clone()).or_default().push(lbl.clone());
                            node_ins.entry(dst.clone()).or_default().push("Exec".into());
                            g.wires.push(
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
                            g.wires.push(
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
                        g.wires.push(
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
                        g.wires.push(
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
                            g.wires.push(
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
            g.nodes.push(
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
    }
    if !bf.tls.is_empty() {
        for (ti, tl) in bf.tls.iter().enumerate() {
            append_timeline_graph(ti, tl, &mut g);
        }
    }

    let mut gd: Json = Json::obj();
    let flags: BS<&String> = g.gd_reads.keys().chain(g.gd_writes.keys()).collect();
    for fl in flags {
        let r: Vec<Json> = g.gd_reads.get(fl).map_or(&[][..], Vec::as_slice).iter().map(|s| s.as_str().into()).collect();
        let w: Vec<Json> = g.gd_writes.get(fl).map_or(&[][..], Vec::as_slice).iter().map(|s| s.as_str().into()).collect();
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
        .with("nodes", Json::Arr(g.nodes))
        .with("frames", Json::Arr(Vec::new()))
        .with("wires", Json::Arr(g.wires))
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
    use ootrr_core::bfevfl::Cut;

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

    fn test_actor(name: &str, actions: Vec<&str>) -> Actor {
        Actor {
            name: name.to_string(),
            sub: String::new(),
            arg: String::new(),
            actions: actions.into_iter().map(str::to_string).collect(),
            queries: Vec::new(),
            params: None,
            ep: u16::MAX,
            cut: 0,
        }
    }

    fn find_node<'a>(rec: &'a Json, id: &str) -> &'a Json {
        rec.get("nodes")
            .and_then(Json::as_arr)
            .unwrap()
            .iter()
            .find(|n| n.get("id").and_then(Json::as_str) == Some(id))
            .unwrap()
    }

    #[test]
    fn timeline_expands_clips_shots_triggers_and_flags_in_frame_order() {
        let tl: Timeline = Timeline {
            name: "Test_Tl".to_string(),
            dur: 120.0,
            actors: vec![test_actor("Npc_Kaepora", vec!["EventPlayAS", "EventSetFlag"])],
            clips: vec![
                Clip {
                    start: 100.0,
                    dur: 20.0,
                    actor: 0,
                    act: 0,
                    flags: 3,
                    params: Some(Cont {
                        items: vec![
                            ("ASName".into(), Val::Str("Fly".into())),
                            ("GameDataName".into(), Val::Str("IsOwlFlown".into())),
                        ],
                    }),
                },
                Clip {
                    start: 20.0,
                    dur: 10.0,
                    actor: 0,
                    act: 1,
                    flags: 1,
                    params: Some(Cont {
                        items: vec![("GameDataName".into(), Val::Str("IsOwlStarted".into()))],
                    }),
                },
                Clip {
                    start: 20.0,
                    dur: 5.0,
                    actor: 99,
                    act: 0,
                    flags: 0,
                    params: None,
                },
            ],
            shots: vec![Shot {
                time: 50.0,
                actor: 0,
                act: 0,
                params: None,
            }],
            trigs: vec![
                Trig { clip: 0, kind: 1, pad: 0 },
                Trig { clip: 1, kind: 2, pad: 1 },
                Trig { clip: u16::MAX, kind: 1, pad: 0 },
                Trig { clip: 99, kind: 1, pad: 0 },
            ],
            subs: vec!["Sub_A".to_string()],
            cuts: vec![
                Cut { start: 50.0, x4: 0, name: "C2".to_string(), params: None },
                Cut { start: 0.0, x4: 0, name: "C1".to_string(), params: None },
            ],
            params: None,
        };
        let bf: Bf = Bf {
            ver: [0, 4, 0, 0],
            bom: 0xFEFF,
            shift: 3,
            pad: 0,
            name: "Test_Tl".to_string(),
            flows: Vec::new(),
            tls: vec![tl],
        };
        let rec: Json = build_flow_record(&bf, "Test_Tl", None, false);
        let root: &Json = find_node(&rec, "tl:0");
        assert_eq!(root.get("cls").and_then(Json::as_str), Some("EventTimeline"));
        assert_eq!(root.get("short").and_then(Json::as_str), Some("Test_Tl"));
        let rp: &Json = root.get("params").unwrap();
        assert_eq!(rp.get("duration").and_then(Json::as_i64), Some(120));
        assert_eq!(rp.get("actors").and_then(Json::as_i64), Some(1));
        assert_eq!(rp.get("clips").and_then(Json::as_i64), Some(3));
        assert_eq!(rp.get("triggers").and_then(Json::as_i64), Some(4));
        assert_eq!(rp.get("shots").and_then(Json::as_i64), Some(1));
        assert_eq!(rp.get("subs").and_then(Json::as_i64), Some(1));
        assert_eq!(rp.get("cuts").and_then(Json::as_i64), Some(2));
        let cut_names: Vec<&str> = rp
            .get("cut_names")
            .and_then(Json::as_arr)
            .unwrap()
            .iter()
            .filter_map(Json::as_str)
            .collect();
        assert_eq!(cut_names, vec!["C1@0", "C2@50"]);
        let outs: Vec<&str> = root
            .get("outs")
            .and_then(Json::as_arr)
            .unwrap()
            .iter()
            .filter_map(|p| p.get("name").and_then(Json::as_str))
            .collect();
        assert_eq!(outs, vec!["clip 1 @20", "clip 2 @20", "shot 0 @50", "clip 0 @100"]);

        let c0: &Json = find_node(&rec, "tl:0:clip:0");
        assert_eq!(c0.get("cls").and_then(Json::as_str), Some("Npc_Kaepora.EventPlayAS"));
        assert_eq!(c0.get("short").and_then(Json::as_str), Some("EventPlayAS"));
        let c0p: &Json = c0.get("params").unwrap();
        assert_eq!(c0p.get("actor").and_then(Json::as_str), Some("Npc_Kaepora"));
        assert_eq!(c0p.get("action").and_then(Json::as_str), Some("EventPlayAS"));
        assert_eq!(c0p.get("start").and_then(Json::as_i64), Some(100));
        assert_eq!(c0p.get("dur").and_then(Json::as_i64), Some(20));
        assert_eq!(c0p.get("end").and_then(Json::as_i64), Some(120));
        assert_eq!(c0p.get("flags").and_then(Json::as_i64), Some(3));
        assert_eq!(c0p.get("ASName").and_then(Json::as_str), Some("Fly"));

        let c2: &Json = find_node(&rec, "tl:0:clip:2");
        assert_eq!(c2.get("cls").and_then(Json::as_str), Some("TimelineClip"));
        assert_eq!(c2.get("params").and_then(|p| p.get("actor")).and_then(Json::as_str), Some("Actor#99"));
        assert_eq!(c2.get("params").and_then(|p| p.get("action")).and_then(Json::as_str), Some("Action#0"));

        let trig_ids: Vec<&str> = rec
            .get("nodes")
            .and_then(Json::as_arr)
            .unwrap()
            .iter()
            .filter_map(|n| n.get("id").and_then(Json::as_str))
            .filter(|id| id.starts_with("tl:0:trig:"))
            .collect();
        assert_eq!(trig_ids, vec!["tl:0:trig:1", "tl:0:trig:0"]);
        let t1p: &Json = find_node(&rec, "tl:0:trig:1").get("params").unwrap();
        assert_eq!(t1p.get("clip").and_then(Json::as_i64), Some(1));
        assert_eq!(t1p.get("kind").and_then(Json::as_i64), Some(2));
        assert_eq!(t1p.get("pad").and_then(Json::as_i64), Some(1));
        assert_eq!(t1p.get("frame").and_then(Json::as_i64), Some(30));

        let wires: &[Json] = rec.get("wires").and_then(Json::as_arr).unwrap();
        assert!(wires.iter().any(|w| {
            w.get("from").and_then(Json::as_arr).map(|a| a.iter().filter_map(Json::as_str).collect::<Vec<_>>())
                == Some(vec!["tl:0:clip:1", "end @30"])
                && w.get("to").and_then(Json::as_arr).map(|a| a.iter().filter_map(Json::as_str).collect::<Vec<_>>())
                    == Some(vec!["tl:0:trig:1", "Exec"])
        }));

        let gd: &Json = rec.get("gamedata").unwrap();
        assert_eq!(
            gd.get("IsOwlFlown").and_then(|f| f.get("reads")).and_then(Json::as_arr).map(|a| a.len()),
            Some(1)
        );
        assert_eq!(
            gd.get("IsOwlStarted").and_then(|f| f.get("writes")).and_then(Json::as_arr).map(|a| a.len()),
            Some(1)
        );
    }

    #[test]
    fn flow_and_timeline_coexist_when_both_present() {
        let f: Flow = Flow {
            name: "Main".to_string(),
            actors: vec![test_actor("EventSystemActor", vec!["EventWait"])],
            events: vec![ootrr_core::bfevfl::Event {
                name: "Ev0".to_string(),
                kind: Kind::Action { next: NONE, actor: 0, act: 0, params: None },
            }],
            entries: vec![ootrr_core::bfevfl::Entry {
                name: "Start".to_string(),
                subs: Vec::new(),
                vars: Vec::new(),
                main: 0,
                pad: 0,
            }],
        };
        let tl: Timeline = Timeline {
            name: "Tl0".to_string(),
            dur: 30.0,
            actors: vec![test_actor("Npc_Navi", vec!["EventGoOffstageForUser"])],
            clips: vec![Clip { start: 0.0, dur: 30.0, actor: 0, act: 0, flags: 0, params: None }],
            shots: Vec::new(),
            trigs: vec![Trig { clip: 0, kind: 1, pad: 0 }],
            subs: Vec::new(),
            cuts: Vec::new(),
            params: None,
        };
        let bf: Bf = Bf {
            ver: [0, 4, 0, 0],
            bom: 0xFEFF,
            shift: 3,
            pad: 0,
            name: "Mixed".to_string(),
            flows: vec![f],
            tls: vec![tl],
        };
        let rec: Json = build_flow_record(&bf, "Mixed", None, false);
        let ids: Vec<&str> = rec
            .get("nodes")
            .and_then(Json::as_arr)
            .unwrap()
            .iter()
            .filter_map(|n| n.get("id").and_then(Json::as_str))
            .collect();
        assert!(ids.contains(&"entry:0"));
        assert!(ids.contains(&"ev:0"));
        assert!(ids.contains(&"tl:0"));
        assert!(ids.contains(&"tl:0:clip:0"));
        assert!(ids.contains(&"tl:0:trig:0"));
    }

    #[test]
    fn eventflow_graph_expands_dm_deathmttrail_0030_timeline_from_romfs() {
        let Some(root): Option<String> = std::env::var("OOTRR_ROMFS").ok().filter(|r| !r.is_empty()) else {
            return;
        };
        let mut lib: Library = Library::open(crate::files::Files::folder(std::path::Path::new(&root)).unwrap(), Vec::new()).unwrap();
        let rec: Json = eventflow_graph(&mut lib, "Dm_DeathMtTrail_0030", None).unwrap();
        assert_eq!(rec.get("file").and_then(Json::as_str), Some("Dm_DeathMtTrail_0030"));
        let root_node: &Json = find_node(&rec, "tl:0");
        assert_eq!(root_node.get("cls").and_then(Json::as_str), Some("EventTimeline"));
        assert_eq!(root_node.get("short").and_then(Json::as_str), Some("Dm_DeathMtTrail_0030"));
        let rp: &Json = root_node.get("params").unwrap();
        assert_eq!(rp.get("duration").and_then(Json::as_i64), Some(1100));
        assert_eq!(rp.get("actors").and_then(Json::as_i64), Some(12));
        assert_eq!(rp.get("clips").and_then(Json::as_i64), Some(32));
        assert_eq!(rp.get("triggers").and_then(Json::as_i64), Some(64));
        assert_eq!(rp.get("subs").and_then(Json::as_i64), Some(1));
        assert_eq!(rp.get("cuts").and_then(Json::as_i64), Some(1));
        let sub_names: Vec<&str> = rp
            .get("sub_names")
            .and_then(Json::as_arr)
            .unwrap()
            .iter()
            .filter_map(Json::as_str)
            .collect();
        assert_eq!(sub_names, vec!["Dm_DeathMtTrail_0030_Effect"]);
        let cut_names: Vec<&str> = rp
            .get("cut_names")
            .and_then(Json::as_arr)
            .unwrap()
            .iter()
            .filter_map(Json::as_str)
            .collect();
        assert_eq!(cut_names, vec!["cut1@0"]);
        let root_outs: Vec<&str> = root_node
            .get("outs")
            .and_then(Json::as_arr)
            .unwrap()
            .iter()
            .filter_map(|p| p.get("name").and_then(Json::as_str))
            .collect();
        assert_eq!(root_outs.len(), 32);
        assert_eq!(root_outs.first().copied(), Some("clip 0 @0"));
        assert_eq!(root_outs.last().copied(), Some("clip 31 @1018"));
        assert!(root_outs.contains(&"clip 16 @47"));
        assert!(root_outs.contains(&"clip 1 @70"));
        assert!(root_outs.contains(&"clip 6 @1000"));

        let nodes: &[Json] = rec.get("nodes").and_then(Json::as_arr).unwrap();
        let clip_nodes: Vec<&Json> = nodes
            .iter()
            .filter(|n| n.get("id").and_then(Json::as_str).is_some_and(|s| s.starts_with("tl:0:clip:")))
            .collect();
        assert_eq!(clip_nodes.len(), 32);
        let clip_starts: Vec<f64> = clip_nodes
            .iter()
            .map(|n| n.get("params").and_then(|p| p.get("start")).and_then(Json::as_f64).unwrap())
            .collect();
        assert!(clip_starts.windows(2).all(|w| w[0] <= w[1]));

        let c0: &Json = find_node(&rec, "tl:0:clip:0");
        assert_eq!(c0.get("cls").and_then(Json::as_str), Some("TerrainSystemActor.EventTerrainCalcCenter"));
        assert_eq!(c0.get("short").and_then(Json::as_str), Some("EventTerrainCalcCenter"));
        assert_eq!(c0.get("params").and_then(|p| p.get("start")).and_then(Json::as_i64), Some(0));
        assert_eq!(c0.get("params").and_then(|p| p.get("end")).and_then(Json::as_i64), Some(70));

        let c8: &Json = find_node(&rec, "tl:0:clip:8");
        assert_eq!(c8.get("cls").and_then(Json::as_str), Some("Npc_Kaepora.EventPlayASForTimeline"));
        assert_eq!(c8.get("params").and_then(|p| p.get("end")).and_then(Json::as_i64), Some(1100));

        let c6: &Json = find_node(&rec, "tl:0:clip:6");
        assert_eq!(c6.get("cls").and_then(Json::as_str), Some("UISystemActor.EventLoadingFadeOut"));
        assert_eq!(c6.get("params").and_then(|p| p.get("start")).and_then(Json::as_i64), Some(1000));
        assert_eq!(c6.get("params").and_then(|p| p.get("end")).and_then(Json::as_i64), Some(1100));

        let trig_nodes: Vec<&Json> = nodes
            .iter()
            .filter(|n| n.get("id").and_then(Json::as_str).is_some_and(|s| s.starts_with("tl:0:trig:")))
            .collect();
        assert_eq!(trig_nodes.len(), 64);
        let trig_frames: Vec<f64> = trig_nodes
            .iter()
            .map(|n| n.get("params").and_then(|p| p.get("frame")).and_then(Json::as_f64).unwrap())
            .collect();
        assert!(trig_frames.windows(2).all(|w| w[0] <= w[1]));

        let wires: &[Json] = rec.get("wires").and_then(Json::as_arr).unwrap();
        let tl_wires: Vec<&Json> = wires
            .iter()
            .filter(|w| w.get("from").and_then(Json::as_arr).and_then(|a| a.first()).and_then(Json::as_str) == Some("tl:0"))
            .collect();
        assert_eq!(tl_wires.len(), 32);
        let tl_wire_pins: Vec<&str> = tl_wires
            .iter()
            .filter_map(|w| w.get("from").and_then(Json::as_arr).and_then(|a| a.get(1)).and_then(Json::as_str))
            .collect();
        assert_eq!(tl_wire_pins, root_outs);
        let trig_wires: Vec<&Json> = wires
            .iter()
            .filter(|w| {
                w.get("to")
                    .and_then(Json::as_arr)
                    .and_then(|a| a.first())
                    .and_then(Json::as_str)
                    .is_some_and(|s| s.starts_with("tl:0:trig:"))
            })
            .collect();
        assert_eq!(trig_wires.len(), 64);
        assert!(trig_wires.iter().any(|w| {
            w.get("from").and_then(Json::as_arr).map(|a| a.iter().filter_map(Json::as_str).collect::<Vec<_>>())
                == Some(vec!["tl:0:clip:16", "start @47"])
                && w.get("to").and_then(Json::as_arr).map(|a| a.iter().filter_map(Json::as_str).collect::<Vec<_>>())
                    == Some(vec!["tl:0:trig:13", "Exec"])
        }));
    }
}
