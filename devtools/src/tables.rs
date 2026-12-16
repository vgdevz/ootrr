use std::collections::{BTreeMap as BM, BTreeSet as BS, HashMap as HM};
use std::fs;
use std::path::Path as P;

use ootrr_core::byml::{Byml, Node};
use ootrr_core::error::Res;
use ootrr_core::json::Json;

use crate::diff::{KINDS, hash_of};
use crate::library::Library;
use crate::maps::{Def, vec3};

fn read_json_file(p: &P) -> Option<Json> {
    let text: String = fs::read_to_string(p).ok()?;
    ootrr_core::json::parse(&text).ok()
}

fn is_excluded_goal_reason(reason: &str) -> bool {
    reason.starts_with("replaced by custom copy")
        || reason.starts_with("out of scope:")
        || reason.starts_with("always-respawning")
}

fn kind_classification(
    rec: Option<&Json>,
    k: &str,
    is_custom: bool,
    has_modkit: bool,
    standing: bool,
    count: i64,
    not_goal: &BS<String>,
) -> (bool, bool, &'static str) {
    let reason: &str = rec.and_then(|r| r.get("cannot_be_placed_reason")).and_then(Json::as_str).unwrap_or("");
    let ktype: &str = rec.and_then(|r| r.get("type")).and_then(Json::as_str).unwrap_or("");
    let hand: bool = rec.and_then(|r| r.get("can_be_hand_placed")).and_then(Json::as_bool).unwrap_or(false);
    let random: bool = rec.and_then(|r| r.get("can_be_randomly_placed")).and_then(Json::as_bool).unwrap_or(false);
    let in_rando_pool: bool = if let Some(b) = rec.and_then(|r| r.get("in_rando_pool")).and_then(Json::as_bool) {
        b
    } else if hand && !random {
        false
    } else if k.contains("_Dictionary") || not_goal.contains(k) || is_excluded_goal_reason(reason) {
        false
    } else if has_modkit {
        standing || is_custom
    } else {
        ktype != "boss" && !k.contains("Skulltula_Gold") && !k.contains("Boss_") && (is_custom || count > 0)
    };
    let spawnable: bool = if let Some(b) = rec.and_then(|r| r.get("spawnable")).and_then(Json::as_bool) {
        b
    } else {
        in_rando_pool
            || hand
            || (matches!(ktype, "mimic" | "boss") && !k.contains("_Dictionary") && !is_excluded_goal_reason(reason))
    };
    let status: &'static str = match rec.and_then(|r| r.get("status")).and_then(Json::as_str) {
        Some("ready") => "ready",
        Some("needs_work") => "needs_work",
        Some("broken") => "broken",
        Some("out_of_scope") => "out_of_scope",
        _ => {
            if !spawnable {
                "out_of_scope"
            } else if hand || (rec.is_none() && is_custom) {
                "ready"
            } else if reason.contains("FAIL") || reason.contains("broken") {
                "broken"
            } else {
                "needs_work"
            }
        }
    };
    (spawnable, in_rando_pool, status)
}

fn room_logic_status_of(rec: Option<&Json>, in_goal: bool) -> &'static str {
    if let Some(s) = rec.and_then(|r| r.get("room_logic_status")).and_then(Json::as_str) {
        match s {
            "ok" => return "ok",
            "untested" => return "untested",
            "blocked" => return "blocked",
            "out_of_scope" => return "out_of_scope",
            _ => {}
        }
    }
    if !in_goal {
        return "out_of_scope";
    }
    let Some(r) = rec else {
        return "untested";
    };
    let swapped: bool = r.get("can_be_swapped").and_then(Json::as_bool).unwrap_or(false);
    let reason: &str = r.get("cannot_be_swapped_reason").and_then(Json::as_str).unwrap_or("");
    if swapped {
        "ok"
    } else if reason.starts_with("needs fixing:") || reason.contains("FAIL") {
        "blocked"
    } else {
        "untested"
    }
}

fn spot_geometry_status_of(rec: Option<&Json>) -> &'static str {
    match rec.and_then(|r| r.get("spot_geometry_status")).and_then(Json::as_str) {
        Some("verified") => "verified",
        Some("needs_fix") => "needs_fix",
        _ => "auto_captured",
    }
}

fn placement_status(rec: Option<&Json>, in_goal: bool) -> &'static str {
    if !in_goal {
        return "out of scope";
    }
    match room_logic_status_of(rec, in_goal) {
        "ok" => "swapped",
        "blocked" => "needs fixing",
        _ => "in scope, not yet",
    }
}

pub fn placements_goal_summary(rows: &[Json]) -> Json {
    let mut goal_total: i64 = 0;
    let mut can_swap: i64 = 0;
    let mut rl_ok: i64 = 0;
    let mut rl_untested: i64 = 0;
    let mut rl_blocked: i64 = 0;
    let mut sg_verified: i64 = 0;
    let mut sg_auto: i64 = 0;
    let mut sg_needs_fix: i64 = 0;
    let mut both_done: i64 = 0;
    let mut out_total: i64 = 0;
    let mut out_vanilla_exc: i64 = 0;
    let mut out_extra: i64 = 0;
    let mut out_non_enemy: i64 = 0;
    let empty: BS<String> = BS::new();

    for r in rows {
        let kind: &str = r.get("kind").and_then(Json::as_str).unwrap_or("");
        let ig: bool = in_goal(Some(r), kind, &empty);
        if ig {
            goal_total += 1;
            let swapped: bool = r.get("can_be_swapped").and_then(Json::as_bool).unwrap_or(false);
            let rl: &str = room_logic_status_of(Some(r), true);
            let sg: &str = spot_geometry_status_of(Some(r));
            if swapped || rl == "ok" {
                can_swap += 1;
            }
            match rl {
                "ok" => rl_ok += 1,
                "blocked" => rl_blocked += 1,
                _ => rl_untested += 1,
            }
            match sg {
                "verified" => sg_verified += 1,
                "needs_fix" => sg_needs_fix += 1,
                _ => sg_auto += 1,
            }
            if rl == "ok" && sg == "verified" {
                both_done += 1;
            }
        } else {
            out_total += 1;
            let src: &str = r.get("source").and_then(Json::as_str).unwrap_or("vanilla");
            let scope: &str = scope_of(Some(r), kind);
            if src == "vanilla" && scope == "enemy" {
                out_vanilla_exc += 1;
            }
            if src == "extra" {
                out_extra += 1;
            }
            if scope != "enemy" {
                out_non_enemy += 1;
            }
        }
    }

    let pct: f64 = if goal_total > 0 {
        ((can_swap as f64) * 1000.0 / (goal_total as f64)).round() / 10.0
    } else {
        0.0
    };
    Json::obj()
        .with("goal_total", Json::Int(goal_total))
        .with("can_be_swapped", Json::Int(can_swap))
        .with("remaining", Json::Int(goal_total - can_swap))
        .with("pct", Json::Num(pct))
        .with(
            "room_logic",
            Json::obj()
                .with("ok", Json::Int(rl_ok))
                .with("untested", Json::Int(rl_untested))
                .with("blocked", Json::Int(rl_blocked)),
        )
        .with(
            "spot_geometry",
            Json::obj()
                .with("verified", Json::Int(sg_verified))
                .with("auto_captured", Json::Int(sg_auto))
                .with("needs_fix", Json::Int(sg_needs_fix)),
        )
        .with("both_ok_and_verified", Json::Int(both_done))
        .with(
            "out_of_goal",
            Json::obj()
                .with("total", Json::Int(out_total))
                .with("vanilla_enemy_exceptions", Json::Int(out_vanilla_exc))
                .with("extra", Json::Int(out_extra))
                .with("non_enemy_scope", Json::Int(out_non_enemy)),
        )
}

fn gate_eval<'a>(mk_g: Option<&'a Json>, map: &str, default_is_gate: bool) -> (bool, &'static str, &'a str) {
    let is_gate: bool = mk_g.and_then(|r| r.get("is_gate")).and_then(Json::as_bool).unwrap_or(default_is_gate);
    let swaps: Option<bool> = mk_g.and_then(|r| r.get("guards_can_be_swapped")).and_then(Json::as_bool);
    let swap_reason: &str = mk_g.and_then(|r| r.get("guards_cannot_be_swapped_reason")).and_then(Json::as_str).unwrap_or("");
    let not_gate_reason: &str = mk_g.and_then(|r| r.get("not_a_gate_reason")).and_then(Json::as_str).unwrap_or("");
    let in_goal: bool = is_gate
        && map != "DreamWorld"
        && !map.starts_with("DreamWorld_")
        && !swap_reason.contains("dream_world")
        && !swap_reason.contains("gold_skulltula")
        && !swap_reason.contains("boss");
    let status: &'static str = if !in_goal {
        "out of scope"
    } else if swaps == Some(true) {
        "swapped"
    } else if swap_reason.starts_with("needs fixing: ") {
        "needs fixing"
    } else {
        "in scope, not yet"
    };
    let reason: &str = if !is_gate && !not_gate_reason.is_empty() {
        not_gate_reason
    } else {
        swap_reason
    };
    (in_goal, status, reason)
}

pub fn not_goal(data: &P) -> BS<String> {
    let mut out: BS<String> = BS::new();
    if let Some(gr) = read_json_file(&data.join("goal-rules.json"))
        && let Some(Json::Obj(ng)) = gr.get("not_goal")
    {
        for (k, _) in ng {
            out.insert(k.clone());
        }
    }
    out
}

pub fn scope_of<'a>(rec: Option<&'a Json>, gy: &str) -> &'a str {
    rec.and_then(|r| r.get("scope")).and_then(Json::as_str).unwrap_or_else(|| {
        if gy.contains("Skulltula_Gold") { "gold_skulltula" } else if gy.contains("Boss_") { "boss" } else { "enemy" }
    })
}

pub fn in_goal(rec: Option<&Json>, gy: &str, not_goal: &BS<String>) -> bool {
    if let Some(b) = rec.and_then(|r| r.get("in_goal")).and_then(Json::as_bool) {
        return b;
    }
    let scope: &str = scope_of(rec, gy);
    let reason: &str = rec.and_then(|r| r.get("cannot_be_swapped_reason")).and_then(Json::as_str).unwrap_or("");
    if let Some(r) = rec {
        scope == "enemy"
            && (r.get("can_be_swapped").and_then(Json::as_bool) == Some(true)
                || reason.starts_with("untested")
                || reason.starts_with("needs fixing:")
                || reason.starts_with("not ready")
                || reason.starts_with("live FAIL")
                || reason.starts_with("needs live"))
    } else {
        scope == "enemy" && !not_goal.contains(gy)
    }
}

#[cfg(test)]
pub fn summary(lib: &mut Library, data_dir: Option<&P>) -> Res<Json> {
    summary_with_goal(lib, data_dir, data_dir)
}

pub fn summary_with_goal(lib: &mut Library, data_dir: Option<&P>, goal_dir: Option<&P>) -> Res<Json> {
    let active_mod: Option<usize> = if lib.mods.is_empty() { None } else { Some(0) };
    let mut modkit_kinds: Option<Json> = None;
    let mut modkit_placements: HM<String, Json> = HM::new();
    let mut modkit_all_placements: Vec<Json> = Vec::new();
    let mut gate_placements: HM<String, BS<String>> = HM::new();
    let mut modkit_gates: BM<String, Json> = BM::new();
    let mut not_goal: BS<String> = BS::new();
    let mut standing_kinds: BS<String> = BS::new();
    let mut has_modkit: bool = false;

    if let Some(gd) = goal_dir {
        not_goal = self::not_goal(gd);
    }
    if let Some(data_d) = data_dir {
        modkit_kinds = read_json_file(&data_d.join("enemy_kinds.json"));
        if not_goal.is_empty() {
            not_goal = self::not_goal(data_d);
        }
        if let Some(Json::Arr(pl)) = read_json_file(&data_d.join("enemy_placements.json")) {
            for row in pl {
                if row.get("scope").and_then(Json::as_str) == Some("enemy")
                    && let Some(k) = row.get("kind").and_then(Json::as_str)
                {
                    standing_kinds.insert(k.to_string());
                }
                if let Some(gid) = row.get("gate").and_then(Json::as_str).filter(|s| !s.is_empty())
                    && let Some(pid) = row
                        .get("id")
                        .and_then(Json::as_str)
                        .filter(|s| !s.is_empty())
                        .or_else(|| row.get("hash").and_then(Json::as_str).filter(|s| !s.is_empty()))
                {
                    gate_placements.entry(gid.to_string()).or_default().insert(pid.to_string());
                }
                if let Some(h) = row.get("hash").and_then(Json::as_str) {
                    modkit_placements.insert(h.to_lowercase(), row.clone());
                }
                modkit_all_placements.push(row);
            }
        }
        if let Some(Json::Obj(gt)) = read_json_file(&data_d.join("gates.json")) {
            for (k, v) in gt {
                modkit_gates.insert(k, v);
            }
        }
        has_modkit = modkit_kinds.is_some() || !modkit_placements.is_empty() || !modkit_gates.is_empty();
    }

    let mut kind_counts: BM<String, i64> = BM::new();
    let mut kind_maps: BM<String, Vec<String>> = BM::new();
    let mut placements: Vec<Json> = Vec::new();
    let mut aigroups: Vec<Json> = Vec::new();
    let mut matched_group_keys: HM<String, String> = HM::new();

    let defs: Vec<Def> = lib.defs.iter().filter(|d| !d.variant).cloned().collect();
    for d in defs {
        let mut docs: Vec<(String, Node)> = Vec::new();
        for k in KINDS {
            let rel: String = d.banc_rel(k);
            let modded: Option<Node> = active_mod
                .and_then(|mi| lib.mods.get(mi).cloned())
                .and_then(|m| m.read(&rel).ok().flatten())
                .and_then(|b| lib.fs.unpack(&b).ok())
                .and_then(|u| Byml::view(&u).ok());
            if let Some(n) = modded {
                docs.push((rel, n));
            } else if let Ok(n) = lib.fs.view(&rel) {
                docs.push((rel, n));
            }
        }

        let mut actor_groups: HM<u64, Vec<String>> = HM::new();
        let mut actor_kind: HM<u64, String> = HM::new();
        for (_, doc) in &docs {
            for a in doc.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
                if let (Some(h), Some(gy)) = (hash_of(a), a.get("Gyaml").and_then(Node::as_str)) {
                    actor_kind.insert(h, gy.to_string());
                }
            }
        }

        for (rel, doc) in &docs {
            let file_stem: String = rel.trim_start_matches("Banc/").trim_end_matches(".bcett.byml.zs").to_string();
            for g in doc.get("AiGroups").and_then(Node::as_arr).unwrap_or(&[]) {
                let Some(logic) = g.get("Logic").and_then(Node::as_str) else {
                    continue;
                };
                let gh: u64 = hash_of(g).unwrap_or(0);
                let gkey: String = format!("{file_stem}#{gh}");
                let mut foes: BM<String, i64> = BM::new();
                let mut refs_n: i64 = 0;
                for r in g.get("References").and_then(Node::as_arr).unwrap_or(&[]) {
                    let rh: Option<u64> = match r.get("Reference") {
                        Some(Node::U64(h)) => Some(*h),
                        Some(Node::I64(h)) => Some(*h as u64),
                        _ => None,
                    };
                    if let Some(h) = rh {
                        refs_n += 1;
                        actor_groups.entry(h).or_default().push(gkey.clone());
                        if let Some(gy) = actor_kind.get(&h)
                            && gy.starts_with("Enemy_")
                        {
                            *foes.entry(gy.clone()).or_insert(0) += 1;
                        }
                    }
                }
                let raw_stem: &str = logic.rsplit('/').next().unwrap_or(logic);
                let stem: &str = raw_stem.strip_suffix(".ainb").or_else(|| raw_stem.strip_suffix(".ain")).unwrap_or(raw_stem);
                let mod_stem: &str = stem.strip_suffix(".logic.root").or_else(|| stem.strip_suffix(".logic.module")).unwrap_or(stem);
                let area_key: String = format!("{}/{mod_stem}", d.area);
                let base_key: String = format!("{}/{mod_stem}", d.base);
                let matched_key: Option<&str> = if modkit_gates.contains_key(&area_key) {
                    Some(area_key.as_str())
                } else if modkit_gates.contains_key(&base_key) {
                    Some(base_key.as_str())
                } else {
                    None
                };
                if let Some(gk) = matched_key {
                    matched_group_keys.entry(gk.to_string()).or_insert_with(|| gkey.clone());
                }
                if !foes.is_empty() || stem.contains("Gate") || stem.contains("Defeat") {
                    let foe_str: String = foes.iter().map(|(k, v)| if *v > 1 { format!("{k} x{v}") } else { k.clone() }).collect::<Vec<_>>().join(", ");
                    let mk_g: Option<&Json> = matched_key.and_then(|k| modkit_gates.get(k));
                    let (gate_in_goal, gate_status, _): (bool, &str, &str) = gate_eval(mk_g, &d.base, stem.contains("Gate") || stem.contains("Defeat"));
                    let has_enemies: bool = !foes.is_empty();
                    aigroups.push(
                        Json::obj()
                            .with("key", gkey.as_str().into())
                            .with("map", d.base.as_str().into())
                            .with("area", d.area.as_str().into())
                            .with("logic", stem.into())
                            .with("refs", Json::Int(refs_n))
                            .with("enemies", foe_str.into())
                            .with("enemy_count", Json::Int(foes.values().sum()))
                            .with("in_gates", Json::Bool(mk_g.is_some()))
                            .with("has_enemies", Json::Bool(has_enemies))
                            .with("in_goal", gate_in_goal.into())
                            .with("status", gate_status.into()),
                    );
                }
            }
        }

        for (rel, doc) in &docs {
            let file_kind: &str = if rel.ends_with("_Static.bcett.byml.zs") { "Static" } else { "Dynamic" };
            for a in doc.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
                let Some(gy) = a.get("Gyaml").and_then(Node::as_str) else {
                    continue;
                };
                if !gy.starts_with("Enemy_") {
                    continue;
                }
                let h: u64 = hash_of(a).unwrap_or(0);
                let hex_h: String = format!("{h:016x}");
                *kind_counts.entry(gy.to_string()).or_insert(0) += 1;
                let km: &mut Vec<String> = kind_maps.entry(gy.to_string()).or_default();
                if !km.contains(&d.base) {
                    km.push(d.base.clone());
                }
                let pos: [f64; 3] = vec3(a.get("Translate")).unwrap_or([0.0; 3]);
                let gkeys: Vec<Json> = actor_groups.get(&h).map_or(&[][..], Vec::as_slice).iter().map(|s| s.as_str().into()).collect();
                let mk_p: Option<&Json> = modkit_placements.get(&hex_h);
                let scope: &str = scope_of(mk_p, gy);
                let reason: &str = mk_p.and_then(|r| r.get("cannot_be_swapped_reason")).and_then(Json::as_str).unwrap_or("");
                let in_goal: bool = in_goal(mk_p, gy, &not_goal);
                let can_be_swapped: bool = mk_p.and_then(|r| r.get("can_be_swapped")).and_then(Json::as_bool).unwrap_or(false);
                let rl_status: &str = room_logic_status_of(mk_p, in_goal);
                let sg_status: &str = spot_geometry_status_of(mk_p);
                let source: &str = mk_p.and_then(|r| r.get("source")).and_then(Json::as_str).unwrap_or("vanilla");
                let status: &str = placement_status(mk_p, in_goal);
                placements.push(
                    Json::obj()
                        .with("hash", h.to_string().into())
                        .with("hex", hex_h.as_str().into())
                        .with("kind", gy.into())
                        .with("map", d.base.as_str().into())
                        .with("area", d.area.as_str().into())
                        .with("file", file_kind.into())
                        .with("scope", scope.into())
                        .with("source", source.into())
                        .with("in_goal", in_goal.into())
                        .with("can_be_swapped", can_be_swapped.into())
                        .with("room_logic_status", rl_status.into())
                        .with("spot_geometry_status", sg_status.into())
                        .with("status", status.into())
                        .with("reason", reason.into())
                        .with("pos", Json::Arr(pos.iter().map(|v| Json::Num((v * 100.0).round() / 100.0)).collect()))
                        .with("groups", Json::Arr(gkeys)),
                );
            }
        }
    }

    let mut kinds_out: Vec<Json> = Vec::new();
    let mut all_kinds: BM<String, bool> = BM::new();
    for k in kind_counts.keys() {
        all_kinds.insert(k.clone(), false);
    }
    if let Some(Json::Obj(mk)) = &modkit_kinds {
        for (k, v) in mk {
            let custom: bool = v.get("source").and_then(Json::as_str) == Some("custom");
            all_kinds.entry(k.clone()).or_insert(custom);
        }
    }
    if let Ok(files) = lib.fs.list("Pack/Actor") {
        for f in files {
            if let Some(stem) = f.strip_prefix("Pack/Actor/").and_then(|s| s.strip_suffix(".pack.zs"))
                && stem.starts_with("Enemy_")
            {
                all_kinds.entry(stem.to_string()).or_insert(false);
            }
        }
    }
    for m in &lib.mods {
        for e in fs::read_dir(m.root.join("Pack").join("Actor")).into_iter().flatten().flatten() {
            let nm: String = e.file_name().to_string_lossy().into_owned();
            if let Some(stem) = nm.strip_suffix(".pack.zs")
                && stem.starts_with("Enemy_")
            {
                let custom: bool = lib.fs.read_opt(&format!("Pack/Actor/{stem}.pack.zs")).ok().flatten().is_none();
                all_kinds.insert(stem.to_string(), custom);
            }
        }
    }

    for (k, custom) in all_kinds {
        let mk_rec: Option<&Json> = modkit_kinds.as_ref().and_then(|j| j.get(&k));
        let is_custom: bool = custom || mk_rec.and_then(|r| r.get("source")).and_then(Json::as_str) == Some("custom");
        let name: String = mk_rec.and_then(|r| r.get("name")).and_then(Json::as_str).map(str::to_string).unwrap_or_else(|| k.trim_start_matches("Enemy_").replace('_', " "));
        let family: &str = mk_rec.and_then(|r| r.get("family")).and_then(Json::as_str).unwrap_or("");
        let base: &str = mk_rec.and_then(|r| r.get("base")).and_then(Json::as_str).unwrap_or("");
        let rank: i64 = mk_rec.and_then(|r| r.get("rank")).and_then(Json::as_i64).unwrap_or(0);
        let movement: &str = mk_rec.and_then(|r| r.get("movement")).and_then(Json::as_str).unwrap_or("");
        let reason: &str = mk_rec.and_then(|r| r.get("cannot_be_placed_reason")).and_then(Json::as_str).unwrap_or("");
        let count: i64 = *kind_counts.get(&k).unwrap_or(&0);
        let (spawnable, in_rando_pool, status): (bool, bool, &'static str) =
            kind_classification(mk_rec, &k, is_custom, has_modkit, standing_kinds.contains(&k), count, &not_goal);
        let in_goal: bool = in_rando_pool;
        let can_kill: &str = mk_rec.and_then(|r| r.get("can_kill")).and_then(Json::as_str).unwrap_or("");
        let pairs: String = mk_rec
            .and_then(|r| r.get("dies_by_combo"))
            .and_then(Json::as_arr)
            .map(|combos| {
                combos
                    .iter()
                    .filter_map(Json::as_arr)
                    .map(|pair| pair.iter().filter_map(Json::as_str).collect::<Vec<_>>().join(" + "))
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let mut kills_obj: Json = Json::obj();
        for w in ["sword", "bomb", "boomerang", "stick", "slingshot", "hammer", "dins_fire", "hookshot", "shield", "bow", "fire_arrow"] {
            let field: String = format!("dies_by_{w}");
            let v: Json = match mk_rec.and_then(|r| r.get(&field)) {
                Some(Json::Bool(b)) => Json::Bool(*b),
                _ => Json::Null,
            };
            kills_obj = kills_obj.with(w, v);
        }
        let maps: &[String] = kind_maps.get(&k).map_or(&[][..], Vec::as_slice);
        kinds_out.push(
            Json::obj()
                .with("kind", k.as_str().into())
                .with("name", name.into())
                .with("can_kill", can_kill.into())
                .with("pairs", pairs.into())
                .with("kills", kills_obj)
                .with("custom", is_custom.into())
                .with("base", base.into())
                .with("family", family.into())
                .with("rank", Json::Int(rank))
                .with("movement", movement.into())
                .with("spawnable", spawnable.into())
                .with("in_rando_pool", in_rando_pool.into())
                .with("in_goal", in_goal.into())
                .with("status", status.into())
                .with("reason", reason.into())
                .with("placements", Json::Int(count))
                .with("maps", Json::Int(maps.len() as i64)),
        );
    }

    let mut gates_out: Vec<Json> = Vec::with_capacity(modkit_gates.len());
    for (id, rec) in &modkit_gates {
        let custom: bool = id.starts_with("extra/");
        let barrier: Option<&Json> = rec.get("barrier");
        let name: &str = barrier.and_then(|b| b.get("name")).and_then(Json::as_str).unwrap_or("");
        let rec_map: &str = rec.get("map").and_then(Json::as_str).unwrap_or("");
        let barrier_map: Option<&str> = barrier.and_then(|b| b.get("map")).and_then(Json::as_str).filter(|s| !s.is_empty());
        let prefix: Option<&str> = if !custom { id.split_once('/').map(|(p, _)| p).filter(|s| !s.is_empty()) } else { None };
        let map: &str = barrier_map.or(prefix).unwrap_or(rec_map);
        let held: bool = barrier.and_then(|b| b.get("held")).and_then(Json::as_bool).unwrap_or(false);
        let walls: usize = barrier.and_then(|b| b.get("walls")).and_then(Json::as_arr).map_or(0, |w| w.len());
        let has_zone: bool = barrier.and_then(|b| b.get("zone")).is_some_and(|z| !matches!(z, Json::Null));
        let mut guard_ids: BS<&str> = BS::new();
        if let Some(pls) = gate_placements.get(id.as_str()) {
            for p in pls {
                guard_ids.insert(p.as_str());
            }
        }
        for w in rec.get("watches").and_then(Json::as_arr).unwrap_or(&[]) {
            if let Some(p) = w.get("placement").and_then(Json::as_str).filter(|s| !s.is_empty()) {
                guard_ids.insert(p);
            }
        }
        let guards: usize = guard_ids.len();
        let eval_map: &str = if rec_map.is_empty() { map } else { rec_map };
        let (in_goal, status, reason): (bool, &str, &str) = gate_eval(Some(rec), eval_map, true);
        let graph_key: Option<&str> = matched_group_keys.get(id.as_str()).map(String::as_str);
        let gate_sources: Json = match graph_key {
            Some(_) => Json::strs(["gates.json", "romfs"]),
            None => Json::strs(["gates.json"]),
        };
        let graph_key_json: Json = graph_key.map_or(Json::Null, Json::from);
        gates_out.push(
            Json::obj()
                .with("id", id.as_str().into())
                .with("name", name.into())
                .with("map", map.into())
                .with("custom", Json::Bool(custom))
                .with("held", Json::Bool(held))
                .with("walls", Json::Int(walls as i64))
                .with("has_zone", Json::Bool(has_zone))
                .with("guards", Json::Int(guards as i64))
                .with("in_goal", Json::Bool(in_goal))
                .with("status", status.into())
                .with("reason", reason.into())
                .with("sources", gate_sources)
                .with("graph_key", graph_key_json),
        );
    }

    let goal_rows: &[Json] = if !modkit_all_placements.is_empty() {
        &modkit_all_placements
    } else {
        &placements
    };
    let placements_goal: Json = placements_goal_summary(goal_rows);
    let sources: Json = Json::obj()
        .with("romfs", true.into())
        .with("mod", lib.mods.first().map(|m| Json::from(m.name.as_str())).unwrap_or(Json::Null))
        .with("modkit", has_modkit.into());
    Ok(Json::obj()
        .with("sources", sources)
        .with("placements_goal", placements_goal)
        .with("kinds", Json::Arr(kinds_out))
        .with("placements", Json::Arr(placements))
        .with("groups", Json::Arr(aigroups))
        .with("gates", Json::Arr(gates_out)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_json_file_returns_none() {
        assert!(read_json_file(P::new("no-such-file-12345.json")).is_none());
    }

    #[test]
    fn kind_and_placement_status_follow_goal_rules() {
        let empty: BS<String> = BS::new();
        assert_eq!(kind_classification(None, "Enemy_Foo", false, true, false, 0, &empty), (false, false, "out_of_scope"));
        let fixed: Json = Json::obj().with("can_be_randomly_placed", false.into()).with("can_be_hand_placed", false.into()).with("cannot_be_placed_reason", "needs fixing: despawns".into());
        assert_eq!(kind_classification(Some(&fixed), "Enemy_Foo", false, true, true, 1, &empty), (true, true, "needs_work"));
        let broken: Json = Json::obj().with("can_be_randomly_placed", false.into()).with("can_be_hand_placed", false.into()).with("cannot_be_placed_reason", "handson-7 FAIL".into());
        assert_eq!(kind_classification(Some(&broken), "Enemy_Foo", true, true, false, 0, &empty), (true, true, "broken"));
        let ready: Json = Json::obj().with("can_be_randomly_placed", true.into()).with("can_be_hand_placed", true.into());
        assert_eq!(kind_classification(Some(&ready), "Enemy_Foo", true, true, false, 0, &empty), (true, true, "ready"));
        let hand_only: Json = Json::obj().with("can_be_randomly_placed", false.into()).with("can_be_hand_placed", true.into());
        assert_eq!(kind_classification(Some(&hand_only), "Enemy_C_Showcase", true, true, false, 0, &empty), (true, false, "ready"));
        let explicit: Json = Json::obj()
            .with("spawnable", true.into())
            .with("in_rando_pool", false.into())
            .with("status", "ready".into());
        assert_eq!(kind_classification(Some(&explicit), "Enemy_Mimic", false, true, false, 0, &empty), (true, false, "ready"));
        let ok: Json = Json::obj().with("can_be_swapped", true.into());
        assert_eq!(placement_status(Some(&ok), true), "swapped");
    }

    #[test]
    fn excluded_goal_reasons_are_filtered() {
        assert!(is_excluded_goal_reason("replaced by custom copy Enemy_C_Keese"));
        assert!(is_excluded_goal_reason("out of scope: boss"));
        assert!(is_excluded_goal_reason("always-respawning hazard"));
        assert!(!is_excluded_goal_reason("needs fixing: despawns"));
        assert!(!is_excluded_goal_reason(""));
    }

    #[test]
    fn gate_eval_shares_scope_and_status_rules() {
        let swapped: Json = Json::obj().with("is_gate", true.into()).with("guards_can_be_swapped", true.into());
        assert_eq!(gate_eval(Some(&swapped), "HyruleField", false), (true, "swapped", ""));

        let fixing: Json = Json::obj()
            .with("is_gate", true.into())
            .with("guards_can_be_swapped", false.into())
            .with("guards_cannot_be_swapped_reason", "needs fixing: held".into());
        assert_eq!(gate_eval(Some(&fixing), "LostWood", false), (true, "needs fixing", "needs fixing: held"));

        let not_gate: Json = Json::obj()
            .with("is_gate", false.into())
            .with("not_a_gate_reason", "not a gate: test".into())
            .with("guards_can_be_swapped", true.into());
        assert_eq!(gate_eval(Some(&not_gate), "BottomOfTheWell", true), (false, "out of scope", "not a gate: test"));

        let dream: Json = Json::obj().with("is_gate", true.into()).with("guards_can_be_swapped", true.into());
        assert_eq!(gate_eval(Some(&dream), "DreamWorld", true), (false, "out of scope", ""));
        assert_eq!(gate_eval(None, "KokiriForest", true), (true, "in scope, not yet", ""));
        assert_eq!(gate_eval(None, "KokiriForest", false), (false, "out of scope", ""));
    }

    #[test]
    fn summary_splits_gates_and_groups_and_deduplicates_guards() {
        use std::path::PathBuf as PB;
        use ootrr_core::zs::compress_raw;
        use crate::actors::Actors;

        let root: PB = std::env::temp_dir().join(format!("ootrr-devtools-tables-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let game: PB = root.join("game");
        let data_d: PB = root.join("data");
        fs::create_dir_all(&data_d).unwrap();

        let write_banc = |area: &str, body: &str, actors: Vec<Node>, groups: Vec<Node>| {
            let doc: Byml = Byml {
                root: Node::Map(vec![
                    ("Actors".into(), Node::Arr(actors)),
                    ("AiGroups".into(), Node::Arr(groups)),
                ]),
                version: 7,
                big: false,
            };
            let rel: PB = game.join(format!("Banc/{area}/{body}_Static.bcett.byml.zs"));
            fs::create_dir_all(rel.parent().unwrap()).unwrap();
            fs::write(rel, compress_raw(&doc.write().unwrap(), None).unwrap()).unwrap();
        };

        let actor = |h: u64, gy: &str| {
            Node::Map(vec![
                ("Gyaml".into(), Node::Str(gy.to_string())),
                ("Hash".into(), Node::U64(h)),
                ("Translate".into(), Node::Arr(vec![Node::F32(1.0), Node::F32(2.0), Node::F32(3.0)])),
            ])
        };
        let group = |h: u64, logic: &str, refs: &[u64]| {
            let rs: Vec<Node> = refs.iter().map(|r| Node::Map(vec![("Reference".into(), Node::U64(*r))])).collect();
            Node::Map(vec![
                ("Hash".into(), Node::U64(h)),
                ("Logic".into(), Node::Str(logic.to_string())),
                ("References".into(), Node::Arr(rs)),
            ])
        };

        write_banc(
            "BottomOfTheWell",
            "BottomOfTheWell",
            vec![actor(101, "Enemy_DeadHand")],
            vec![
                group(1, "Logic/Root/Dungeon/BottomOfTheWell/BottomOfTheWell_Level_Room_06_Prefab_9f8c.logic.root.ain", &[101]),
                group(2, "Logic/Module/Room/Custom_Gate_Room.logic.module.ainb", &[]),
            ],
        );
        write_banc(
            "DeathMountainCrater",
            "DeathMountainCrater_Adult",
            vec![actor(201, "Enemy_Dinolfos")],
            vec![group(3, "Logic/Module/Hole/HidingHole_Level_Hole_25_Prefab_784f.logic.module.ain", &[201])],
        );

        let gates_json: &str = r#"{
            "BottomOfTheWell/BottomOfTheWell_Level_Room_06_Prefab_9f8c": {
                "map": "BottomOfTheWell",
                "is_gate": true,
                "guards_can_be_swapped": true,
                "watches": [{"placement": "101"}, {"placement": "102"}]
            },
            "DeathMountainCrater_Adult/HidingHole_Level_Hole_25_Prefab_784f": {
                "map": "DeathMountainCrater",
                "is_gate": false,
                "not_a_gate_reason": "not a gate: test",
                "guards_can_be_swapped": true,
                "watches": [{"placement": "201"}]
            },
            "extra/gate_05": {
                "map": "ZoraRiver",
                "is_gate": true,
                "guards_can_be_swapped": true,
                "watches": [{"placement": "extra/gate/05/0"}, {"placement": "extra/gate/05/1"}],
                "barrier": {
                    "name": "River barrier",
                    "map": "ZoraRiver_Child",
                    "held": false,
                    "walls": [[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]], [[2.0, 0.0, 0.0], [3.0, 0.0, 0.0]]],
                    "zone": {"center": [0.0, 0.0, 0.0], "half": [1.0, 1.0], "height": 4.0, "yaw": 0.0}
                }
            },
            "extra/gate_07": {
                "map": "LostWood",
                "is_gate": true,
                "guards_can_be_swapped": false,
                "guards_cannot_be_swapped_reason": "needs fixing: held",
                "watches": [{"placement": "extra/gate/07/0"}],
                "barrier": {
                    "name": "Held barrier",
                    "map": "",
                    "held": true,
                    "walls": [[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]]],
                    "zone": null
                }
            }
        }"#;
        fs::write(data_d.join("gates.json"), gates_json).unwrap();

        let placements_json: &str = r#"[
            {"id": "extra/gate/05/0", "hash": null, "scope": "enemy", "kind": "Enemy_Tektite_Blue", "gate": "extra/gate_05"},
            {"id": "extra/gate/05/2", "hash": null, "scope": "enemy", "kind": "Enemy_Tektite_Blue", "gate": "extra/gate_05"},
            {"id": "extra/gate/07/0", "hash": null, "scope": "enemy", "kind": "Enemy_Wolfos", "gate": "extra/gate_07"}
        ]"#;
        fs::write(data_d.join("enemy_placements.json"), placements_json).unwrap();

        let defs: Vec<Def> = vec![
            Def { base: "BottomOfTheWell".into(), area: "BottomOfTheWell".into(), body: "BottomOfTheWell".into(), tiles: BS::new(), variant: false },
            Def { base: "DeathMountainCrater_Adult".into(), area: "DeathMountainCrater".into(), body: "DeathMountainCrater_Adult".into(), tiles: BS::new(), variant: false },
        ];
        let mut lib: Library = Library { fs: crate::files::tests::folder(&game), defs, mods: Vec::new(), actors: Actors::default() };
        let res: Json = summary(&mut lib, Some(&data_d)).unwrap();

        let groups: &[Json] = res.get("groups").and_then(Json::as_arr).unwrap();
        assert_eq!(groups.len(), 3);
        let by_key = |k: &str| -> &Json {
            groups.iter().find(|r| r.get("key").and_then(Json::as_str) == Some(k)).unwrap()
        };
        let botw_grp: &Json = by_key("BottomOfTheWell/BottomOfTheWell_Static#1");
        assert_eq!(botw_grp.get("in_gates"), Some(&Json::Bool(true)));
        assert_eq!(botw_grp.get("has_enemies"), Some(&Json::Bool(true)));
        assert_eq!(botw_grp.get("in_goal"), Some(&Json::Bool(true)));
        assert_eq!(botw_grp.get("status").and_then(Json::as_str), Some("swapped"));
        assert_eq!(botw_grp.get("logic").and_then(Json::as_str), Some("BottomOfTheWell_Level_Room_06_Prefab_9f8c.logic.root"));

        let custom_grp: &Json = by_key("BottomOfTheWell/BottomOfTheWell_Static#2");
        assert_eq!(custom_grp.get("in_gates"), Some(&Json::Bool(false)));
        assert_eq!(custom_grp.get("has_enemies"), Some(&Json::Bool(false)));
        assert_eq!(custom_grp.get("in_goal"), Some(&Json::Bool(true)));
        assert_eq!(custom_grp.get("status").and_then(Json::as_str), Some("in scope, not yet"));

        let dmc_grp: &Json = by_key("DeathMountainCrater/DeathMountainCrater_Adult_Static#3");
        assert_eq!(dmc_grp.get("in_gates"), Some(&Json::Bool(true)));
        assert_eq!(dmc_grp.get("has_enemies"), Some(&Json::Bool(true)));
        assert_eq!(dmc_grp.get("in_goal"), Some(&Json::Bool(false)));
        assert_eq!(dmc_grp.get("status").and_then(Json::as_str), Some("out of scope"));

        let gates: &[Json] = res.get("gates").and_then(Json::as_arr).unwrap();
        assert_eq!(gates.len(), 4);
        let gate_of = |id: &str| -> &Json {
            gates.iter().find(|r| r.get("id").and_then(Json::as_str) == Some(id)).unwrap()
        };

        let g_botw: &Json = gate_of("BottomOfTheWell/BottomOfTheWell_Level_Room_06_Prefab_9f8c");
        assert_eq!(g_botw.get("custom"), Some(&Json::Bool(false)));
        assert_eq!(g_botw.get("name").and_then(Json::as_str), Some(""));
        assert_eq!(g_botw.get("map").and_then(Json::as_str), Some("BottomOfTheWell"));
        assert_eq!(g_botw.get("held"), Some(&Json::Bool(false)));
        assert_eq!(g_botw.get("walls").and_then(Json::as_i64), Some(0));
        assert_eq!(g_botw.get("has_zone"), Some(&Json::Bool(false)));
        assert_eq!(g_botw.get("guards").and_then(Json::as_i64), Some(2));
        assert_eq!(g_botw.get("in_goal"), Some(&Json::Bool(true)));
        assert_eq!(g_botw.get("status").and_then(Json::as_str), Some("swapped"));
        assert_eq!(g_botw.get("reason").and_then(Json::as_str), Some(""));
        assert_eq!(g_botw.get("sources"), Some(&Json::strs(["gates.json", "romfs"])));
        assert_eq!(g_botw.get("graph_key").and_then(Json::as_str), Some("BottomOfTheWell/BottomOfTheWell_Static#1"));

        let g_dmc: &Json = gate_of("DeathMountainCrater_Adult/HidingHole_Level_Hole_25_Prefab_784f");
        assert_eq!(g_dmc.get("map").and_then(Json::as_str), Some("DeathMountainCrater_Adult"));
        assert_eq!(g_dmc.get("in_goal"), Some(&Json::Bool(false)));
        assert_eq!(g_dmc.get("status").and_then(Json::as_str), Some("out of scope"));
        assert_eq!(g_dmc.get("reason").and_then(Json::as_str), Some("not a gate: test"));
        assert_eq!(g_dmc.get("sources"), Some(&Json::strs(["gates.json", "romfs"])));
        assert_eq!(g_dmc.get("graph_key").and_then(Json::as_str), Some("DeathMountainCrater/DeathMountainCrater_Adult_Static#3"));

        let g_ex5: &Json = gate_of("extra/gate_05");
        assert_eq!(g_ex5.get("custom"), Some(&Json::Bool(true)));
        assert_eq!(g_ex5.get("name").and_then(Json::as_str), Some("River barrier"));
        assert_eq!(g_ex5.get("map").and_then(Json::as_str), Some("ZoraRiver_Child"));
        assert_eq!(g_ex5.get("held"), Some(&Json::Bool(false)));
        assert_eq!(g_ex5.get("walls").and_then(Json::as_i64), Some(2));
        assert_eq!(g_ex5.get("has_zone"), Some(&Json::Bool(true)));
        assert_eq!(g_ex5.get("guards").and_then(Json::as_i64), Some(3));
        assert_eq!(g_ex5.get("sources"), Some(&Json::strs(["gates.json"])));
        assert_eq!(g_ex5.get("graph_key"), Some(&Json::Null));

        let g_ex7: &Json = gate_of("extra/gate_07");
        assert_eq!(g_ex7.get("custom"), Some(&Json::Bool(true)));
        assert_eq!(g_ex7.get("map").and_then(Json::as_str), Some("LostWood"));
        assert_eq!(g_ex7.get("held"), Some(&Json::Bool(true)));
        assert_eq!(g_ex7.get("walls").and_then(Json::as_i64), Some(1));
        assert_eq!(g_ex7.get("has_zone"), Some(&Json::Bool(false)));
        assert_eq!(g_ex7.get("guards").and_then(Json::as_i64), Some(1));
        assert_eq!(g_ex7.get("in_goal"), Some(&Json::Bool(true)));
        assert_eq!(g_ex7.get("status").and_then(Json::as_str), Some("needs fixing"));
        assert_eq!(g_ex7.get("reason").and_then(Json::as_str), Some("needs fixing: held"));
        assert_eq!(g_ex7.get("sources"), Some(&Json::strs(["gates.json"])));
        assert_eq!(g_ex7.get("graph_key"), Some(&Json::Null));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn placements_goal_summary_matches_canonical_counts() {
        let rows: Vec<Json> = vec![
            Json::obj()
                .with("kind", "Enemy_Keese".into())
                .with("source", "vanilla".into())
                .with("scope", "enemy".into())
                .with("in_goal", true.into())
                .with("can_be_swapped", true.into())
                .with("room_logic_status", "ok".into())
                .with("spot_geometry_status", "verified".into()),
            Json::obj()
                .with("kind", "Enemy_Stalfos".into())
                .with("source", "vanilla".into())
                .with("scope", "enemy".into())
                .with("in_goal", true.into())
                .with("can_be_swapped", true.into())
                .with("room_logic_status", "ok".into())
                .with("spot_geometry_status", "auto_captured".into()),
            Json::obj()
                .with("kind", "Enemy_Anubis".into())
                .with("source", "vanilla".into())
                .with("scope", "enemy".into())
                .with("in_goal", true.into())
                .with("can_be_swapped", false.into())
                .with("room_logic_status", "untested".into())
                .with("spot_geometry_status", "needs_fix".into()),
            Json::obj()
                .with("kind", "Enemy_Moblin".into())
                .with("source", "vanilla".into())
                .with("scope", "enemy".into())
                .with("in_goal", true.into())
                .with("can_be_swapped", false.into())
                .with("room_logic_status", "blocked".into())
                .with("spot_geometry_status", "auto_captured".into()),
            Json::obj()
                .with("kind", "Enemy_Keese".into())
                .with("source", "vanilla".into())
                .with("scope", "enemy".into())
                .with("in_goal", false.into())
                .with("can_be_swapped", false.into())
                .with("room_logic_status", "out_of_scope".into())
                .with("spot_geometry_status", "auto_captured".into()),
            Json::obj()
                .with("kind", "Enemy_Wolfos".into())
                .with("source", "extra".into())
                .with("scope", "enemy".into())
                .with("in_goal", false.into())
                .with("can_be_swapped", true.into())
                .with("room_logic_status", "out_of_scope".into())
                .with("spot_geometry_status", "verified".into()),
            Json::obj()
                .with("kind", "Enemy_Skulltula_Gold".into())
                .with("source", "vanilla".into())
                .with("scope", "gold_skulltula".into())
                .with("in_goal", false.into())
                .with("can_be_swapped", false.into())
                .with("room_logic_status", "out_of_scope".into())
                .with("spot_geometry_status", "auto_captured".into()),
        ];

        let g: Json = placements_goal_summary(&rows);
        assert_eq!(g.get("goal_total").and_then(Json::as_i64), Some(4));
        assert_eq!(g.get("can_be_swapped").and_then(Json::as_i64), Some(2));
        assert_eq!(g.get("remaining").and_then(Json::as_i64), Some(2));
        assert_eq!(g.get("pct").and_then(Json::as_f64), Some(50.0));
        assert_eq!(g.get("both_ok_and_verified").and_then(Json::as_i64), Some(1));
        let rl: &Json = g.get("room_logic").unwrap();
        assert_eq!(rl.get("ok").and_then(Json::as_i64), Some(2));
        assert_eq!(rl.get("untested").and_then(Json::as_i64), Some(1));
        assert_eq!(rl.get("blocked").and_then(Json::as_i64), Some(1));
        let sg: &Json = g.get("spot_geometry").unwrap();
        assert_eq!(sg.get("verified").and_then(Json::as_i64), Some(1));
        assert_eq!(sg.get("auto_captured").and_then(Json::as_i64), Some(2));
        assert_eq!(sg.get("needs_fix").and_then(Json::as_i64), Some(1));
        let oo: &Json = g.get("out_of_goal").unwrap();
        assert_eq!(oo.get("total").and_then(Json::as_i64), Some(3));
        assert_eq!(oo.get("vanilla_enemy_exceptions").and_then(Json::as_i64), Some(1));
        assert_eq!(oo.get("extra").and_then(Json::as_i64), Some(1));
        assert_eq!(oo.get("non_enemy_scope").and_then(Json::as_i64), Some(1));
    }
}
