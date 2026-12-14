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
    let placed: bool = rec.and_then(|r| r.get("can_be_placed")).and_then(Json::as_bool).unwrap_or(false);
    let in_rando_pool: bool = if let Some(b) = rec.and_then(|r| r.get("in_rando_pool")).and_then(Json::as_bool) {
        b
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
            || placed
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
            } else if placed || (rec.is_none() && is_custom) {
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

fn placement_status(rec: Option<&Json>, in_goal: bool) -> &'static str {
    if !in_goal {
        return "out of scope";
    }
    let Some(r) = rec else {
        return "in scope, not yet";
    };
    let swapped: bool = r.get("can_be_swapped").and_then(Json::as_bool).unwrap_or(false);
    let reason: &str = r.get("cannot_be_swapped_reason").and_then(Json::as_str).unwrap_or("");
    if swapped {
        "swapped"
    } else if reason.starts_with("needs fixing:") {
        "needs fixing"
    } else {
        "in scope, not yet"
    }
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
    let scope: &str = scope_of(rec, gy);
    let reason: &str = rec.and_then(|r| r.get("cannot_be_swapped_reason")).and_then(Json::as_str).unwrap_or("");
    if let Some(r) = rec {
        scope == "enemy" && (r.get("can_be_swapped").and_then(Json::as_bool) == Some(true) || reason == "untested" || reason.starts_with("needs fixing: "))
    } else {
        scope == "enemy" && !not_goal.contains(gy)
    }
}

pub fn summary(lib: &mut Library, modkit: Option<&P>) -> Res<Json> {
    let active_mod: Option<usize> = if lib.mods.is_empty() { None } else { Some(0) };
    let mut modkit_kinds: Option<Json> = None;
    let mut modkit_placements: HM<String, Json> = HM::new();
    let mut modkit_gates: HM<String, Json> = HM::new();
    let mut not_goal: BS<String> = BS::new();
    let mut standing_kinds: BS<String> = BS::new();
    let mut has_modkit: bool = false;

    if let Some(mk) = modkit {
        let data_d = mk.join("data");
        modkit_kinds = read_json_file(&data_d.join("enemy_kinds.json"));
        not_goal = self::not_goal(&data_d);
        if let Some(Json::Arr(pl)) = read_json_file(&data_d.join("enemy_placements.json")) {
            for row in pl {
                if row.get("scope").and_then(Json::as_str) == Some("enemy")
                    && let Some(k) = row.get("kind").and_then(Json::as_str)
                {
                    standing_kinds.insert(k.to_string());
                }
                if let Some(h) = row.get("hash").and_then(Json::as_str) {
                    modkit_placements.insert(h.to_lowercase(), row);
                }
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
                let stem: &str = logic.rsplit('/').next().unwrap_or(logic).trim_end_matches(".ain").trim_end_matches(".ainb");
                if !foes.is_empty() || stem.contains("Gate") || stem.contains("Defeat") {
                    let foe_str: String = foes.iter().map(|(k, v)| if *v > 1 { format!("{k} x{v}") } else { k.clone() }).collect::<Vec<_>>().join(", ");
                    let gate_id: String = format!("{}/{stem}", d.area);
                    let mk_g: Option<&Json> = modkit_gates.get(&gate_id).or_else(|| modkit_gates.get(&format!("{}/{stem}", d.base)));
                    let is_gate: bool = mk_g.and_then(|r| r.get("is_gate")).and_then(Json::as_bool).unwrap_or(stem.contains("Gate") || stem.contains("Defeat"));
                    let swaps: Option<bool> = mk_g.and_then(|r| r.get("guards_can_be_swapped")).and_then(Json::as_bool);
                    let g_reason: &str = mk_g.and_then(|r| r.get("guards_cannot_be_swapped_reason")).and_then(Json::as_str).unwrap_or("");
                    let gate_in_goal: bool = is_gate
                        && d.base != "DreamWorld"
                        && !g_reason.contains("dream_world")
                        && !g_reason.contains("gold_skulltula")
                        && !g_reason.contains("boss");
                    let gate_status: &str = if !gate_in_goal {
                        "out of scope"
                    } else if swaps == Some(true) {
                        "swapped"
                    } else if g_reason.starts_with("needs fixing: ") {
                        "needs fixing"
                    } else {
                        "in scope, not yet"
                    };
                    aigroups.push(
                        Json::obj()
                            .with("key", gkey.as_str().into())
                            .with("map", d.base.as_str().into())
                            .with("area", d.area.as_str().into())
                            .with("logic", stem.into())
                            .with("refs", Json::Int(refs_n))
                            .with("enemies", foe_str.into())
                            .with("enemy_count", Json::Int(foes.values().sum()))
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
                        .with("in_goal", in_goal.into())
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
        let mut kills_obj = Json::obj();
        for w in ["sword", "bomb", "boomerang", "stick", "slingshot", "hammer", "dins_fire", "hookshot", "shield", "bow", "fire_arrow"] {
            let field = format!("dies_by_{w}");
            let v = match mk_rec.and_then(|r| r.get(&field)) {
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

    let sources: Json = Json::obj()
        .with("romfs", true.into())
        .with("mod", lib.mods.first().map(|m| Json::from(m.name.as_str())).unwrap_or(Json::Null))
        .with("modkit", has_modkit.into());
    Ok(Json::obj()
        .with("sources", sources)
        .with("kinds", Json::Arr(kinds_out))
        .with("placements", Json::Arr(placements))
        .with("groups", Json::Arr(aigroups)))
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
        let fixed: Json = Json::obj().with("can_be_placed", false.into()).with("cannot_be_placed_reason", "needs fixing: despawns".into());
        assert_eq!(kind_classification(Some(&fixed), "Enemy_Foo", false, true, true, 1, &empty), (true, true, "needs_work"));
        let broken: Json = Json::obj().with("can_be_placed", false.into()).with("cannot_be_placed_reason", "handson-7 FAIL".into());
        assert_eq!(kind_classification(Some(&broken), "Enemy_Foo", true, true, false, 0, &empty), (true, true, "broken"));
        let ready: Json = Json::obj().with("can_be_placed", true.into());
        assert_eq!(kind_classification(Some(&ready), "Enemy_Foo", true, true, false, 0, &empty), (true, true, "ready"));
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
}
