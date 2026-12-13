use std::path::Path as P;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration as Dur;

use ootrr_core::json::{self, Json};
use ootrr_web::body;
use ootrr_web::error::{Fail, Hr};

use crate::mat::V3;
use crate::warp;

pub const MAX_SPOTS: usize = 64;
pub const MAX_COMPANIONS: usize = 8;
const MAX_ID_LEN: usize = 128;
const PYTHON: &str = "python";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderMode {
    Bbox,
    Static,
    Actor,
}

impl RenderMode {
    pub fn as_str(self) -> &'static str {
        match self {
            RenderMode::Bbox => "bbox",
            RenderMode::Static => "static",
            RenderMode::Actor => "actor",
        }
    }

    pub fn parse(s: &str) -> Hr<RenderMode> {
        match s {
            "bbox" => Ok(RenderMode::Bbox),
            "static" => Ok(RenderMode::Static),
            "actor" => Ok(RenderMode::Actor),
            _ => Err(Fail::bad("mode must be bbox, static, or actor")),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Companion {
    pub actor: String,
    pub pos: V3,
    pub rot: V3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub id: Option<String>,
    pub kind: String,
    pub actor: String,
    pub pos: V3,
    pub rot: V3,
    pub scale: Option<V3>,
    pub companions: Vec<Companion>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    On {
        mode: RenderMode,
    },
    Off,
    Clear,
    Status,
    Events {
        since: u64,
    },
    Set {
        mode: RenderMode,
        spots: Vec<Spot>,
        map: Option<String>,
        reset_events: bool,
    },
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn clean_num(n: f64) -> f64 {
    if n == 0.0 { 0.0 } else { n }
}

fn finite_num(v: &Json, label: &str) -> Hr<f64> {
    let n: f64 = v
        .as_f64()
        .filter(|x| x.is_finite())
        .ok_or_else(|| Fail::bad(&format!("{label} must be a finite number")))?;
    Ok(clean_num(n))
}

fn parse_v3(v: &Json, label: &str) -> Hr<V3> {
    let a: &[Json] = v.as_arr().ok_or_else(|| Fail::bad(&format!("{label} must be [x, y, z]")))?;
    if a.len() != 3 {
        return Err(Fail::bad(&format!("{label} must be [x, y, z]")));
    }
    Ok([
        finite_num(&a[0], &format!("{label}[0]"))?,
        finite_num(&a[1], &format!("{label}[1]"))?,
        finite_num(&a[2], &format!("{label}[2]"))?,
    ])
}

fn parse_opt_v3(v: Option<&Json>, label: &str, default: V3) -> Hr<V3> {
    match v {
        None | Some(Json::Null) => Ok(default),
        Some(raw) => parse_v3(raw, label),
    }
}

fn parse_mode(j: &Json) -> Hr<RenderMode> {
    match j.get("mode") {
        None | Some(Json::Null) => Ok(RenderMode::Bbox),
        Some(Json::Str(s)) => RenderMode::parse(s),
        Some(_) => Err(Fail::bad("mode must be bbox, static, or actor")),
    }
}

fn parse_since(j: &Json) -> Hr<u64> {
    match j.get("since") {
        None | Some(Json::Null) => Ok(0),
        Some(Json::Int(n)) if *n >= 0 => Ok(*n as u64),
        Some(_) => Err(Fail::bad("since must be a non-negative integer")),
    }
}

fn parse_reset_events(j: &Json) -> Hr<bool> {
    let raw: Option<&Json> = match (j.get("reset_events"), j.get("resetEvents")) {
        (Some(a), Some(b)) if a != b => return Err(Fail::bad("reset_events and resetEvents disagree")),
        (Some(a), _) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    match raw {
        None | Some(Json::Null) => Ok(false),
        Some(Json::Bool(b)) => Ok(*b),
        Some(_) => Err(Fail::bad("reset_events must be a boolean")),
    }
}

fn parse_companion(v: &Json, label: &str) -> Hr<Companion> {
    if v.as_obj().is_none() {
        return Err(Fail::bad(&format!("{label} must be an object")));
    }
    let actor: String = body::text(v, "actor")?.to_string();
    let pos_v: &Json = v.get("pos").ok_or_else(|| Fail::bad(&format!("{label}.pos is missing")))?;
    let pos: V3 = parse_v3(pos_v, &format!("{label}.pos"))?;
    let rot: V3 = parse_opt_v3(v.get("rot"), &format!("{label}.rot"), [0.0, 0.0, 0.0])?;
    Ok(Companion { actor, pos, rot })
}

fn parse_spot(v: &Json, i: usize) -> Hr<Spot> {
    let label: String = format!("spots[{i}]");
    if v.as_obj().is_none() {
        return Err(Fail::bad(&format!("{label} must be an object")));
    }
    let id: Option<String> = body::opt_text(v, "id")?.map(str::to_string);
    let kind: String = body::text(v, "kind")?.to_string();
    let actor: String = body::text(v, "actor")?.to_string();
    let pos_v: &Json = v.get("pos").ok_or_else(|| Fail::bad(&format!("{label}.pos is missing")))?;
    let pos: V3 = parse_v3(pos_v, &format!("{label}.pos"))?;
    let rot: V3 = parse_opt_v3(v.get("rot"), &format!("{label}.rot"), [0.0, 0.0, 0.0])?;
    let scale: Option<V3> = match v.get("scale") {
        None | Some(Json::Null) => None,
        Some(raw) => Some(parse_v3(raw, &format!("{label}.scale"))?),
    };
    let companions: Vec<Companion> = match v.get("companions") {
        None | Some(Json::Null) => Vec::new(),
        Some(raw) => {
            let a: &[Json] = raw.as_arr().ok_or_else(|| Fail::bad(&format!("{label}.companions must be a list")))?;
            if a.len() > MAX_COMPANIONS {
                return Err(Fail::bad(&format!("{label} has more than {MAX_COMPANIONS} companions")));
            }
            let mut out: Vec<Companion> = Vec::with_capacity(a.len());
            for (ci, item) in a.iter().enumerate() {
                out.push(parse_companion(item, &format!("{label}.companions[{ci}]"))?);
            }
            out
        }
    };
    Ok(Spot { id, kind, actor, pos, rot, scale, companions })
}

pub fn parse(j: &Json) -> Hr<Op> {
    let kind: &str = body::text(j, "op")?;
    let op: Op = match kind {
        "on" => Op::On { mode: parse_mode(j)? },
        "off" => Op::Off,
        "clear" => Op::Clear,
        "status" => Op::Status,
        "events" => Op::Events { since: parse_since(j)? },
        "set" => {
            let mode: RenderMode = parse_mode(j)?;
            let spots: Vec<Spot> = match j.get("spots") {
                None => Vec::new(),
                Some(raw) => {
                    let a: &[Json] = raw.as_arr().ok_or_else(|| Fail::bad("spots must be a list of spot objects"))?;
                    if a.len() > MAX_SPOTS {
                        return Err(Fail::bad(&format!("at most {MAX_SPOTS} spots are allowed")));
                    }
                    let mut out: Vec<Spot> = Vec::with_capacity(a.len());
                    for (i, item) in a.iter().enumerate() {
                        out.push(parse_spot(item, i)?);
                    }
                    out
                }
            };
            let map: Option<String> = body::opt_text(j, "map")?.map(str::to_string);
            let reset_events: bool = parse_reset_events(j)?;
            Op::Set { mode, spots, map, reset_events }
        }
        _ => return Err(Fail::bad("op must be on, off, clear, status, events, or set")),
    };
    validate(&op, None)?;
    Ok(op)
}

fn all_finite(v: V3) -> bool {
    v.iter().all(|n| n.is_finite())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_ID_LEN && !id.chars().any(char::is_control)
}

pub fn validate(op: &Op, here: Option<&str>) -> Hr<()> {
    let Op::Set { spots, map, .. } = op else {
        return Ok(());
    };
    if spots.len() > MAX_SPOTS {
        return Err(Fail::bad(&format!("at most {MAX_SPOTS} spots are allowed")));
    }
    for (i, s) in spots.iter().enumerate() {
        if let Some(id) = &s.id
            && !valid_id(id)
        {
            return Err(Fail::bad(&format!("spots[{i}].id is invalid")));
        }
        if !warp::plain_name(&s.kind) {
            return Err(Fail::bad(&format!("spots[{i}].kind is not a plain name")));
        }
        if !warp::plain_name(&s.actor) {
            return Err(Fail::bad(&format!("spots[{i}].actor is not a plain actor name")));
        }
        if !all_finite(s.pos) || !all_finite(s.rot) {
            return Err(Fail::bad(&format!("spots[{i}] pos and rot must be finite numbers")));
        }
        if let Some(sc) = s.scale
            && !all_finite(sc)
        {
            return Err(Fail::bad(&format!("spots[{i}].scale must be finite numbers")));
        }
        if s.companions.len() > MAX_COMPANIONS {
            return Err(Fail::bad(&format!("spots[{i}] has more than {MAX_COMPANIONS} companions")));
        }
        for (ci, c) in s.companions.iter().enumerate() {
            if !warp::plain_name(&c.actor) {
                return Err(Fail::bad(&format!("spots[{i}].companions[{ci}].actor is not a plain actor name")));
            }
            if !all_finite(c.pos) || !all_finite(c.rot) {
                return Err(Fail::bad(&format!("spots[{i}].companions[{ci}] pos and rot must be finite numbers")));
            }
        }
    }
    match map {
        Some(m) => {
            if !warp::plain_name(m) {
                return Err(Fail::bad("that is not a map name"));
            }
            if let Some(h) = here
                && warp::family(h) != warp::family(m)
            {
                let msg: String = if h.is_empty() {
                    format!("the game has no active map yet, load into {m} first")
                } else {
                    format!("the game is in {h}; editor mode works inside the game's own map, and this is {m}")
                };
                return Err(Fail::new(409, &msg));
            }
        }
        None if !spots.is_empty() => {
            return Err(Fail::bad("map is required when setting spots"));
        }
        None => {}
    }
    Ok(())
}

fn v3_json(v: V3) -> Json {
    Json::Arr(v.iter().map(|n| Json::Num(clean_num(*n))).collect())
}

fn companion_json(c: &Companion) -> Json {
    Json::obj()
        .with("actor", c.actor.as_str().into())
        .with("pos", v3_json(c.pos))
        .with("rot", v3_json(c.rot))
}

fn spot_json(s: &Spot) -> Json {
    let mut out: Json = Json::obj();
    if let Some(id) = &s.id {
        out.put("id", id.as_str().into());
    }
    out.put("kind", s.kind.as_str().into());
    out.put("actor", s.actor.as_str().into());
    out.put("pos", v3_json(s.pos));
    out.put("rot", v3_json(s.rot));
    if let Some(sc) = s.scale {
        out.put("scale", v3_json(sc));
    }
    if !s.companions.is_empty() {
        out.put("companions", Json::Arr(s.companions.iter().map(companion_json).collect()));
    }
    out
}

pub fn payload(op: &Op) -> Json {
    match op {
        Op::On { mode } => Json::obj().with("op", "on".into()).with("mode", mode.as_str().into()),
        Op::Off => Json::obj().with("op", "off".into()),
        Op::Clear => Json::obj().with("op", "clear".into()),
        Op::Status => Json::obj().with("op", "status".into()),
        Op::Events { since } => Json::obj().with("op", "events".into()).with("since", Json::Int(*since as i64)),
        Op::Set { mode, spots, map, reset_events } => {
            let mut out: Json = Json::obj()
                .with("op", "set".into())
                .with("mode", mode.as_str().into())
                .with("spots", Json::Arr(spots.iter().map(spot_json).collect()));
            if let Some(m) = map {
                out.put("map", m.as_str().into());
            }
            if *reset_events {
                out.put("resetEvents", true.into());
            }
            out
        }
    }
}

pub fn python_bin() -> &'static str {
    PYTHON
}

pub fn timeout_for(op: &Op) -> Dur {
    match op {
        Op::Set { mode: RenderMode::Actor, .. } => Dur::from_secs(15),
        _ => Dur::from_secs(5),
    }
}

pub fn argv(python: &str, tools: &P, target: &str, op: &Op) -> Vec<String> {
    vec![
        python.to_string(),
        "-I".to_string(),
        warp::ls4ctl_of(tools).to_string_lossy().into_owned(),
        warp::target_flag(target).to_string(),
        target.to_string(),
        "--json".to_string(),
        "editor_mode".to_string(),
        "--json".to_string(),
        payload(op).to_string(),
    ]
}

pub fn last_line(lines: &str) -> Option<&str> {
    lines.lines().rev().map(str::trim).find(|l| !l.is_empty())
}

pub fn reply(lines: &str) -> Result<Json, String> {
    let mut last: Option<&str> = None;
    for raw in lines.lines().rev() {
        let t: &str = raw.trim();
        if t.is_empty() {
            continue;
        }
        if last.is_none() {
            last = Some(t);
        }
        if let Ok(j) = json::parse(t) {
            return Ok(j);
        }
    }
    match last {
        Some(l) => Err(format!("editor_mode command gave no JSON (last line: {l})")),
        None => Err("editor_mode command gave no output".to_string()),
    }
}

pub fn run(tools: &P, target: &str, op: &Op) -> Hr<Json> {
    if !warp::ls4ctl_of(tools).is_file() {
        return Err(Fail::new(409, "editor mode needs tools/game/ls4ctl.py"));
    }
    let cmd: Vec<String> = argv(python_bin(), tools, target, op);
    let text: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
    let sink: Arc<Mutex<String>> = Arc::clone(&text);
    let lim: Dur = timeout_for(op);
    let got: Result<Option<i32>, String> = warp::run(
        &cmd,
        lim,
        Arc::new(move |l: &str| lock(&sink).push_str(&format!("{l}\n"))),
    );
    let out: String = lock(&text).clone();
    match got {
        Ok(Some(0)) => reply(&out).map_err(|e| Fail::new(502, &e)),
        Ok(Some(code)) => {
            let msg: String = match last_line(&out) {
                Some(l) => format!("editor_mode command failed (code {code}): {l}"),
                None => format!("editor_mode command failed (code {code})"),
            };
            Err(Fail::new(502, &msg))
        }
        Ok(None) => Err(Fail::new(504, &format!("the editor_mode tool did not finish within {} s", lim.as_secs()))),
        Err(e) => Err(Fail::new(500, &e)),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;

    #[test]
    fn parse_payload_and_argv_cover_all_modes_ops_and_companions() {
        let t: PB = PB::from("tools-root");
        for (raw, mode) in [("bbox", RenderMode::Bbox), ("static", RenderMode::Static), ("actor", RenderMode::Actor)] {
            let on_j: Json = json::parse(&format!(r#"{{"op":"on","mode":"{raw}"}}"#)).unwrap();
            let op: Op = parse(&on_j).unwrap();
            assert_eq!(op, Op::On { mode });
            let p: Json = payload(&op);
            assert_eq!(p.get("op").and_then(Json::as_str), Some("on"));
            assert_eq!(p.get("mode").and_then(Json::as_str), Some(raw));
            let a: Vec<String> = argv("python", &t, "run-1", &op);
            assert_eq!(&a[..2], ["python", "-I"]);
            assert!(P::new(&a[2]).ends_with("ls4ctl.py"));
            assert_eq!(&a[3..8], ["--run", "run-1", "--json", "editor_mode", "--json"]);
            assert_eq!(json::parse(&a[8]).unwrap(), p);
        }

        assert_eq!(parse(&json::parse(r#"{"op":"on"}"#).unwrap()).unwrap(), Op::On { mode: RenderMode::Bbox });
        assert_eq!(parse(&json::parse(r#"{"op":"off"}"#).unwrap()).unwrap(), Op::Off);
        assert_eq!(parse(&json::parse(r#"{"op":"clear"}"#).unwrap()).unwrap(), Op::Clear);
        assert_eq!(parse(&json::parse(r#"{"op":"status"}"#).unwrap()).unwrap(), Op::Status);
        assert_eq!(parse(&json::parse(r#"{"op":"events","since":9}"#).unwrap()).unwrap(), Op::Events { since: 9 });
        assert_eq!(payload(&Op::Events { since: 9 }).get("since"), Some(&Json::Int(9)));

        let set_raw: &str = r#"{
            "op": "set",
            "mode": "actor",
            "map": "KokiriForest_Child",
            "reset_events": true,
            "spots": [
                {
                    "id": "kf-gs-1",
                    "kind": "gs",
                    "actor": "Enemy_Skulltula_Gold",
                    "pos": [1.5, 2.0, -3.5],
                    "rot": [0, 90, 0],
                    "scale": [1, 1, 1],
                    "companions": [
                        {"actor": "Obj_BrokenBox_A_01", "pos": [1.5, 1.5, -3.5], "rot": [0, 0, 0]},
                        {"actor": "Obj_Tree_A_01", "pos": [4.0, 0.0, -2.0]}
                    ]
                }
            ]
        }"#;
        let set_op: Op = parse(&json::parse(set_raw).unwrap()).unwrap();
        let set_p: Json = payload(&set_op);
        assert_eq!(set_p.get("op").and_then(Json::as_str), Some("set"));
        assert_eq!(set_p.get("mode").and_then(Json::as_str), Some("actor"));
        assert_eq!(set_p.get("map").and_then(Json::as_str), Some("KokiriForest_Child"));
        assert_eq!(set_p.get("resetEvents").and_then(Json::as_bool), Some(true));
        let spots: &[Json] = set_p.get("spots").and_then(Json::as_arr).unwrap();
        assert_eq!(spots.len(), 1);
        assert_eq!(spots[0].get("id").and_then(Json::as_str), Some("kf-gs-1"));
        assert_eq!(spots[0].get("kind").and_then(Json::as_str), Some("gs"));
        assert_eq!(spots[0].get("actor").and_then(Json::as_str), Some("Enemy_Skulltula_Gold"));
        let comps: &[Json] = spots[0].get("companions").and_then(Json::as_arr).unwrap();
        assert_eq!(comps.len(), 2);
        assert_eq!(comps[0].get("actor").and_then(Json::as_str), Some("Obj_BrokenBox_A_01"));
        assert_eq!(comps[1].get("actor").and_then(Json::as_str), Some("Obj_Tree_A_01"));
    }

    #[test]
    fn validate_enforces_limits_finite_numbers_names_and_map_family() {
        let cross: Op = Op::Set {
            mode: RenderMode::Static,
            spots: Vec::new(),
            map: Some("ForestTemple".to_string()),
            reset_events: false,
        };
        let err: Fail = validate(&cross, Some("KokiriForest_Child")).unwrap_err();
        assert_eq!(err.status, 409);
        assert!(err.msg.contains("KokiriForest_Child") && err.msg.contains("ForestTemple"));

        let empty_here: Fail = validate(&cross, Some("")).unwrap_err();
        assert_eq!(empty_here.status, 409);

        let same_family: Op = Op::Set {
            mode: RenderMode::Bbox,
            spots: Vec::new(),
            map: Some("KokiriForest_Adult".to_string()),
            reset_events: false,
        };
        assert!(validate(&same_family, Some("KokiriForest_Child")).is_ok());

        let base_spot: Spot = Spot {
            id: None,
            kind: "gs".to_string(),
            actor: "Enemy_Skulltula_Gold".to_string(),
            pos: [0.0, 1.0, 2.0],
            rot: [0.0, 0.0, 0.0],
            scale: None,
            companions: Vec::new(),
        };
        let too_many_spots: Op = Op::Set {
            mode: RenderMode::Bbox,
            spots: vec![base_spot.clone(); MAX_SPOTS + 1],
            map: None,
            reset_events: false,
        };
        assert_eq!(validate(&too_many_spots, None).unwrap_err().status, 400);

        let comp: Companion = Companion {
            actor: "Obj_BrokenRock_A_01".to_string(),
            pos: [0.0, 0.0, 0.0],
            rot: [0.0, 0.0, 0.0],
        };
        let mut over_comp: Spot = base_spot.clone();
        over_comp.companions = vec![comp; MAX_COMPANIONS + 1];
        let too_many_comps: Op = Op::Set {
            mode: RenderMode::Static,
            spots: vec![over_comp],
            map: None,
            reset_events: false,
        };
        assert_eq!(validate(&too_many_comps, None).unwrap_err().status, 400);

        let mut nan_spot: Spot = base_spot.clone();
        nan_spot.pos = [f64::NAN, 0.0, 0.0];
        let nan_op: Op = Op::Set { mode: RenderMode::Bbox, spots: vec![nan_spot], map: None, reset_events: false };
        assert_eq!(validate(&nan_op, None).unwrap_err().status, 400);

        let mut inf_rot: Spot = base_spot.clone();
        inf_rot.rot = [0.0, f64::INFINITY, 0.0];
        let inf_op: Op = Op::Set { mode: RenderMode::Bbox, spots: vec![inf_rot], map: None, reset_events: false };
        assert_eq!(validate(&inf_op, None).unwrap_err().status, 400);

        let no_map_op: Op = Op::Set {
            mode: RenderMode::Bbox,
            spots: vec![base_spot.clone()],
            map: None,
            reset_events: false,
        };
        let no_map_err: Fail = validate(&no_map_op, None).unwrap_err();
        assert_eq!(no_map_err.status, 400);
        assert!(no_map_err.msg.contains("map is required"));

        for bad in [
            r#"{}"#,
            r#"{"op":"bogus"}"#,
            r#"{"op":"on","mode":"wireframe"}"#,
            r#"{"op":"on","mode":1}"#,
            r#"{"op":"events","since":-1}"#,
            r#"{"op":"events","since":"3"}"#,
            r#"{"op":"set","mode":"bad","spots":[]}"#,
            r#"{"op":"set","spots":null}"#,
            r#"{"op":"set","spots":[1]}"#,
            r#"{"op":"set","spots":[{"kind":"gs","actor":"Enemy_Skulltula_Gold","pos":[1,2]}]}"#,
            r#"{"op":"set","spots":[{"kind":"bad name","actor":"Enemy_Skulltula_Gold","pos":[1,2,3]}]}"#,
            r#"{"op":"set","spots":[{"kind":"gs","actor":"../evil","pos":[1,2,3]}]}"#,
            r#"{"op":"set","spots":[{"kind":"gs","actor":"Enemy_Skulltula_Gold","pos":[1,2,3],"rot":[1,2]}]}"#,
            r#"{"op":"set","spots":[{"kind":"gs","actor":"Enemy_Skulltula_Gold","pos":[1,2,3],"scale":[1,"2",3]}]}"#,
            r#"{"op":"set","spots":[{"kind":"gs","actor":"Enemy_Skulltula_Gold","pos":[1,2,3],"companions":"bad"}]}"#,
            r#"{"op":"set","spots":[{"kind":"gs","actor":"Enemy_Skulltula_Gold","pos":[1,2,3],"companions":[{"actor":"bad/actor","pos":[0,0,0]}]}]}"#,
            r#"{"op":"set","map":"../escape","spots":[]}"#,
            r#"{"op":"set","reset_events":"yes","spots":[]}"#,
        ] {
            assert_eq!(parse(&json::parse(bad).unwrap()).unwrap_err().status, 400, "{bad}");
        }
    }

    #[test]
    fn run_returns_409_when_ls4ctl_is_missing_and_reply_parses_last_json() {
        let missing: PB = std::env::temp_dir().join(format!("ootrr-edlive-missing-{}", std::process::id()));
        let err: Fail = run(&missing, "run-1", &Op::Status).unwrap_err();
        assert_eq!(err.status, 409);

        let j: Json = reply("connecting...\n{\"ok\":true,\"mode\":\"actor\"}\n").unwrap();
        assert_eq!(j.get("mode").and_then(Json::as_str), Some("actor"));
        assert!(reply("   \n").is_err());
        assert!(reply("ls4ctl: error\n").unwrap_err().contains("ls4ctl: error"));
    }
}
