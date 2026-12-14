use std::path::Path as P;

use ootrr_core::json::{self, Json};
use ootrr_web::body;
use ootrr_web::error::{Fail, Hr};

use crate::mat::V3;
use crate::warp;

pub const MAX_SPOTS: usize = 5;
const PYTHON: &str = "python";

#[derive(Clone, Debug, PartialEq)]
pub struct SwitchPos {
    pub pos: V3,
    pub yaw: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    On,
    Off,
    Clear,
    Status,
    Events {
        since: u64,
    },
    Set {
        spots: Option<Vec<V3>>,
        switch: Option<Option<SwitchPos>>,
        map: Option<String>,
        reset_events: bool,
        simulate: Option<String>,
    },
}

fn clean_num(n: f64) -> f64 {
    if n == 0.0 { 0.0 } else { n }
}

fn finite_num(v: &Json, label: &str) -> Hr<f64> {
    let n: f64 = v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| Fail::bad(&format!("{label} must be a finite number")))?;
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

fn parse_switch(v: &Json) -> Hr<Option<SwitchPos>> {
    if matches!(v, Json::Null) {
        return Ok(None);
    }
    if v.as_arr().is_some() {
        let pos: V3 = parse_v3(v, "switch")?;
        return Ok(Some(SwitchPos { pos, yaw: 0.0 }));
    }
    if v.as_obj().is_some() {
        let pv: &Json = v.get("pos").ok_or_else(|| Fail::bad("switch.pos is missing"))?;
        let pos: V3 = parse_v3(pv, "switch.pos")?;
        let yaw: f64 = match v.get("yaw") {
            None | Some(Json::Null) => 0.0,
            Some(y) => finite_num(y, "switch.yaw")?,
        };
        return Ok(Some(SwitchPos { pos, yaw }));
    }
    Err(Fail::bad("switch must be null, [x, y, z], or {\"pos\": [x, y, z], \"yaw\": number}"))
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

fn parse_simulate(j: &Json) -> Hr<Option<String>> {
    match body::opt_text(j, "simulate")? {
        None => Ok(None),
        Some("L") => Ok(Some("L".to_string())),
        Some("R") => Ok(Some("R".to_string())),
        Some(_) => Err(Fail::bad("simulate must be \"L\" or \"R\"")),
    }
}

pub fn parse(j: &Json) -> Hr<Op> {
    let kind: &str = body::text(j, "op")?;
    let op: Op = match kind {
        "on" => Op::On,
        "off" => Op::Off,
        "clear" => Op::Clear,
        "status" => Op::Status,
        "events" => Op::Events { since: parse_since(j)? },
        "set" => {
            let spots: Option<Vec<V3>> = match j.get("spots") {
                None => None,
                Some(v) => {
                    let a: &[Json] = v.as_arr().ok_or_else(|| Fail::bad("spots must be a list of at most 5 [x, y, z] coordinates"))?;
                    if a.len() > MAX_SPOTS {
                        return Err(Fail::bad(&format!("at most {MAX_SPOTS} spots are allowed")));
                    }
                    let mut out: Vec<V3> = Vec::with_capacity(a.len());
                    for (i, item) in a.iter().enumerate() {
                        out.push(parse_v3(item, &format!("spots[{i}]"))?);
                    }
                    Some(out)
                }
            };
            let switch: Option<Option<SwitchPos>> = match j.get("switch") {
                None => None,
                Some(v) => Some(parse_switch(v)?),
            };
            let map: Option<String> = body::opt_text(j, "map")?.map(str::to_string);
            let reset_events: bool = parse_reset_events(j)?;
            let simulate: Option<String> = parse_simulate(j)?;
            Op::Set { spots, switch, map, reset_events, simulate }
        }
        _ => return Err(Fail::bad("op must be on, off, clear, status, events, or set")),
    };
    validate(&op, None)?;
    Ok(op)
}

fn all_finite(v: V3) -> bool {
    v.iter().all(|n| n.is_finite())
}

pub fn validate(op: &Op, here: Option<&str>) -> Hr<()> {
    let Op::Set { spots, switch, map, simulate, .. } = op else {
        return Ok(());
    };
    if let Some(list) = spots {
        if list.len() > MAX_SPOTS {
            return Err(Fail::bad(&format!("at most {MAX_SPOTS} spots are allowed")));
        }
        for (i, p) in list.iter().enumerate() {
            if !all_finite(*p) {
                return Err(Fail::bad(&format!("spots[{i}] must be finite numbers")));
            }
        }
    }
    if let Some(Some(sw)) = switch
        && (!all_finite(sw.pos) || !sw.yaw.is_finite())
    {
        return Err(Fail::bad("switch pos and yaw must be finite numbers"));
    }
    if let Some(m) = map {
        if !warp::plain_name(m) {
            return Err(Fail::bad("that is not a map name"));
        }
        if let Some(h) = here
            && warp::family(h) != warp::family(m)
        {
            let msg: String = if h.is_empty() {
                format!("the game has no active map yet; load into {m} first")
            } else {
                format!("the game is in {h}; silver editing works inside the game's own map, and this is {m}")
            };
            return Err(Fail::new(409, &msg));
        }
    }
    if let Some(sim) = simulate
        && sim != "L"
        && sim != "R"
    {
        return Err(Fail::bad("simulate must be \"L\" or \"R\""));
    }
    Ok(())
}

fn v3_json(v: V3) -> Json {
    Json::Arr(v.iter().map(|n| Json::Num(clean_num(*n))).collect())
}

pub fn set_payload(
    spots: Option<&[V3]>,
    switch: Option<&Option<SwitchPos>>,
    map: Option<&str>,
    reset_events: bool,
    simulate: Option<&str>,
) -> Json {
    let mut out: Json = Json::obj();
    if let Some(list) = spots {
        out.put("spots", Json::Arr(list.iter().map(|p| v3_json(*p)).collect()));
    }
    if let Some(sw) = switch {
        let v: Json = match sw {
            None => Json::Null,
            Some(s) => Json::obj().with("pos", v3_json(s.pos)).with("yaw", Json::Num(clean_num(s.yaw))),
        };
        out.put("switch", v);
    }
    if let Some(m) = map {
        out.put("map", m.into());
    }
    if reset_events {
        out.put("resetEvents", true.into());
    }
    if let Some(sim) = simulate {
        out.put("simulate", sim.into());
    }
    out
}

pub fn python_bin() -> &'static str {
    PYTHON
}

pub fn argv(python: &str, tools: &P, run: &str, op: &Op) -> Vec<String> {
    let mut out: Vec<String> = vec![
        python.to_string(),
        "-I".to_string(),
        warp::ls4ctl_of(tools).to_string_lossy().into_owned(),
        warp::target_flag(run).to_string(),
        run.to_string(),
        "--json".to_string(),
        "silver".to_string(),
    ];
    match op {
        Op::On => out.push("on".to_string()),
        Op::Off => out.push("off".to_string()),
        Op::Clear => out.push("clear".to_string()),
        Op::Status => out.push("status".to_string()),
        Op::Events { since } => {
            out.push("events".to_string());
            out.push("--since".to_string());
            out.push(since.to_string());
        }
        Op::Set { spots, switch, map, reset_events, simulate } => {
            out.push("set".to_string());
            let body: Json = set_payload(
                spots.as_deref(),
                switch.as_ref(),
                map.as_deref(),
                *reset_events,
                simulate.as_deref(),
            );
            out.push(body.to_string());
        }
    }
    out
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
        Some(l) => Err(format!("silver command gave no JSON (last line: {l})")),
        None => Err("silver command gave no output".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;

    #[test]
    fn argv_formats_every_op_with_ls4ctl_and_json() {
        let t: PB = PB::from("tools-root");
        let a_on: Vec<String> = argv("python", &t, "run-1", &Op::On);
        assert_eq!(&a_on[..2], ["python", "-I"]);
        assert!(P::new(&a_on[2]).starts_with("tools-root") && P::new(&a_on[2]).ends_with("ls4ctl.py"), "{a_on:?}");
        assert_eq!(&a_on[3..], ["--run", "run-1", "--json", "silver", "on"]);
        let a_sock: Vec<String> = argv("python", &t, r"\\.\pipe\longshot-control-11", &Op::On);
        assert_eq!(&a_sock[3..], ["--sock", r"\\.\pipe\longshot-control-11", "--json", "silver", "on"]);
        assert_eq!(&argv("python", &t, "r", &Op::Off)[7..], ["off"]);
        assert_eq!(&argv("python", &t, "r", &Op::Clear)[7..], ["clear"]);
        assert_eq!(&argv("python", &t, "r", &Op::Status)[7..], ["status"]);
        assert_eq!(&argv("python", &t, "r", &Op::Events { since: 17 })[7..], ["events", "--since", "17"]);

        let set_op: Op = Op::Set {
            spots: Some(vec![[1.5, -2.0, 3.25]]),
            switch: Some(Some(SwitchPos { pos: [4.0, 5.0, 6.0], yaw: 90.0 })),
            map: Some("ForestTemple".to_string()),
            reset_events: true,
            simulate: Some("L".to_string()),
        };
        let a_set: Vec<String> = argv("python", &t, "r", &set_op);
        assert_eq!(&a_set[7..8], ["set"]);
        let payload: Json = json::parse(&a_set[8]).unwrap();
        assert_eq!(payload.get("spots").and_then(Json::as_arr).map(<[Json]>::len), Some(1));
        assert_eq!(payload.get("switch").and_then(|s| s.get("yaw")).and_then(Json::as_f64), Some(90.0));
        assert_eq!(payload.get("map").and_then(Json::as_str), Some("ForestTemple"));
        assert_eq!(payload.get("resetEvents").and_then(Json::as_bool), Some(true));
        assert_eq!(payload.get("simulate").and_then(Json::as_str), Some("L"));
        assert!(payload.get("reset_events").is_none());

        let clr_sw: Op = Op::Set {
            spots: Some(Vec::new()),
            switch: Some(None),
            map: None,
            reset_events: false,
            simulate: Some("R".to_string()),
        };
        let a_clr: Vec<String> = argv("python", &t, "r", &clr_sw);
        let p_clr: Json = json::parse(&a_clr[8]).unwrap();
        assert_eq!(p_clr.get("spots").and_then(Json::as_arr).map(<[Json]>::len), Some(0));
        assert_eq!(p_clr.get("switch"), Some(&Json::Null));
        assert!(p_clr.get("map").is_none());
        assert!(p_clr.get("resetEvents").is_none());
        assert_eq!(p_clr.get("simulate").and_then(Json::as_str), Some("R"));
    }

    #[test]
    fn parse_and_validate_enforce_spots_finite_map_name_and_family() {
        let six_json: Json = json::parse(r#"{"op":"set","spots":[[0,0,0],[1,0,0],[2,0,0],[3,0,0],[4,0,0],[5,0,0]]}"#).unwrap();
        assert_eq!(parse(&six_json).unwrap_err().status, 400);

        let six_op: Op = Op::Set {
            spots: Some(vec![[0.0; 3]; 6]),
            switch: None,
            map: None,
            reset_events: false,
            simulate: None,
        };
        assert_eq!(validate(&six_op, None).unwrap_err().status, 400);

        let nan_spot: Op = Op::Set {
            spots: Some(vec![[f64::NAN, 0.0, 0.0]]),
            switch: None,
            map: None,
            reset_events: false,
            simulate: None,
        };
        assert_eq!(validate(&nan_spot, None).unwrap_err().status, 400);

        let inf_yaw: Op = Op::Set {
            spots: None,
            switch: Some(Some(SwitchPos { pos: [0.0; 3], yaw: f64::INFINITY })),
            map: None,
            reset_events: false,
            simulate: None,
        };
        assert_eq!(validate(&inf_yaw, None).unwrap_err().status, 400);

        for bad_map in ["", "--age", "A b", "A/B", &"x".repeat(81)] {
            let body: Json = Json::obj().with("op", "set".into()).with("map", bad_map.into());
            assert_eq!(parse(&body).unwrap_err().status, 400, "{bad_map}");
            let op: Op = Op::Set {
                spots: None,
                switch: None,
                map: Some(bad_map.to_string()),
                reset_events: false,
                simulate: None,
            };
            assert_eq!(validate(&op, Some("KokiriForest_Child")).unwrap_err().status, 400, "{bad_map}");
        }

        let cross: Op = Op::Set {
            spots: None,
            switch: None,
            map: Some("ForestTemple".to_string()),
            reset_events: false,
            simulate: None,
        };
        let err: Fail = validate(&cross, Some("KokiriForest_Child")).unwrap_err();
        assert_eq!(err.status, 409);
        assert!(err.msg.contains("KokiriForest_Child") && err.msg.contains("ForestTemple"));

        let same_family: Op = Op::Set {
            spots: None,
            switch: None,
            map: Some("KokiriForest_Adult".to_string()),
            reset_events: false,
            simulate: None,
        };
        assert!(validate(&same_family, Some("KokiriForest_Child")).is_ok());

        for bad in [
            r#"{}"#,
            r#"{"op":"fly"}"#,
            r#"{"op":"events","since":-1}"#,
            r#"{"op":"events","since":"3"}"#,
            r#"{"op":"set","spots":null}"#,
            r#"{"op":"set","spots":[[1,2]]}"#,
            r#"{"op":"set","spots":[[1,"2",3]]}"#,
            r#"{"op":"set","switch":{"yaw":0}}"#,
            r#"{"op":"set","switch":{"pos":[1,2,3],"yaw":"bad"}}"#,
            r#"{"op":"set","reset_events":"yes"}"#,
            r#"{"op":"set","simulate":"X"}"#,
        ] {
            assert_eq!(parse(&json::parse(bad).unwrap()).unwrap_err().status, 400, "{bad}");
        }

        let parsed: Op = parse(&json::parse(r#"{"op":"set","spots":[[1,2,3]],"switch":[4,5,6],"map":"KokiriForest_Child","reset_events":true,"simulate":"R"}"#).unwrap()).unwrap();
        assert_eq!(
            parsed,
            Op::Set {
                spots: Some(vec![[1.0, 2.0, 3.0]]),
                switch: Some(Some(SwitchPos { pos: [4.0, 5.0, 6.0], yaw: 0.0 })),
                map: Some("KokiriForest_Child".to_string()),
                reset_events: true,
                simulate: Some("R".to_string()),
            }
        );
    }

    #[test]
    fn reply_returns_last_json_line_or_mentions_last_non_empty_line() {
        let j: Json = reply("connecting...\n{\"enabled\":true,\"spots\":[]}\n\n").unwrap();
        assert_eq!(j.get("enabled").and_then(Json::as_bool), Some(true));

        let last_j: Json = reply("{\"seq\":1}\n{\"seq\":2}\n").unwrap();
        assert_eq!(last_j.get("seq").and_then(Json::as_i64), Some(2));

        let err: String = reply("warning line\nls4ctl: silver on: no game\n   \n").unwrap_err();
        assert!(err.contains("ls4ctl: silver on: no game"), "{err}");

        assert!(reply("   \n\t\n").is_err());
    }
}
