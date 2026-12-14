use std::path::Path as P;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration as Dur;

use ootrr_core::json::{self, Json};
use ootrr_web::body;
use ootrr_web::error::{Fail, Hr};

use crate::warp;

pub const MAX_NEARBY: usize = 50;
pub const MAX_KEY_LEN: usize = 32;
pub const MAX_MAT_LEN: usize = 64;
pub const MAX_PARAM_LEN: usize = 64;
const PYTHON: &str = "python";

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Nearby,
    Spawn {
        kind: String,
        dist: Option<f64>,
    },
    Get {
        key: String,
    },
    Diff {
        key: String,
    },
    Reset {
        key: String,
    },
    Freeze {
        key: String,
        on: bool,
    },
    Set {
        key: String,
        material: Option<String>,
        param: String,
        value: Vec<f64>,
    },
    Noon,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn python_bin() -> &'static str {
    PYTHON
}

pub fn valid_key(s: &str) -> bool {
    if s == "target" {
        return true;
    }
    if s.is_empty() || s.len() > MAX_KEY_LEN {
        return false;
    }
    let Some((a, b)): Option<(&str, &str)> = s.split_once('.') else {
        return false;
    };
    !a.is_empty() && !b.is_empty() && a.bytes().all(|c| c.is_ascii_digit()) && b.bytes().all(|c| c.is_ascii_digit())
}

pub fn valid_material(s: &str) -> bool {
    if s == "*" {
        return true;
    }
    if s.is_empty() || s.len() > MAX_MAT_LEN {
        return false;
    }
    let stem: &str = s.strip_suffix('*').unwrap_or(s);
    !stem.is_empty() && stem.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

pub fn valid_param(s: &str) -> bool {
    !s.is_empty() && s.len() <= MAX_PARAM_LEN && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn parse_num_val(v: &Json, label: &str) -> Hr<f64> {
    let n: f64 = v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| Fail::bad(&format!("{label} must be finite numbers")))?;
    Ok(if n == 0.0 { 0.0 } else { n })
}

fn parse_value(j: &Json, param: &str) -> Hr<Vec<f64>> {
    let raw: &Json = j.get("value").ok_or_else(|| Fail::bad("value is missing"))?;
    let vals: Vec<f64> = if let Some(n) = raw.as_f64() {
        if !n.is_finite() {
            return Err(Fail::bad("value must be finite"));
        }
        vec![if n == 0.0 { 0.0 } else { n }]
    } else if let Some(a) = raw.as_arr() {
        if a.is_empty() || a.len() > 4 {
            return Err(Fail::bad("value must have 1 to 4 numbers"));
        }
        let mut out: Vec<f64> = Vec::with_capacity(a.len());
        for (i, item) in a.iter().enumerate() {
            out.push(parse_num_val(item, &format!("value[{i}]"))?);
        }
        out
    } else if let Some(s) = raw.as_str() {
        let parts: Vec<&str> = s.split(',').map(str::trim).collect();
        if parts.is_empty() || parts.len() > 4 || parts.iter().any(|p| p.is_empty()) {
            return Err(Fail::bad("value must have 1 to 4 comma-separated numbers"));
        }
        let mut out: Vec<f64> = Vec::with_capacity(parts.len());
        for part in parts {
            let n: f64 = part.parse::<f64>().ok().filter(|x| x.is_finite()).ok_or_else(|| Fail::bad("value must contain finite numbers"))?;
            out.push(if n == 0.0 { 0.0 } else { n });
        }
        out
    } else {
        return Err(Fail::bad("value must be a number, array of numbers, or comma-separated string"));
    };
    if param == "scale" {
        if vals.len() != 1 && vals.len() != 3 {
            return Err(Fail::bad("scale must have 1 or 3 numbers"));
        }
        for v in &vals {
            if *v < 0.05 || *v > 20.0 {
                return Err(Fail::bad("scale must be between 0.05 and 20.0"));
            }
        }
    }
    if param == "extra_color" && vals.len() != 3 && vals.len() != 4 {
        return Err(Fail::bad("extra_color must have 3 or 4 numbers"));
    }
    if vals.is_empty() {
        return Err(Fail::bad("value cannot be empty"));
    }
    Ok(vals)
}

fn parse_key(j: &Json) -> Hr<String> {
    let raw: &str = body::text(j, "key")?;
    let trimmed: &str = raw.trim();
    if !valid_key(trimmed) {
        return Err(Fail::bad("key must be 'target' or digits.digits"));
    }
    Ok(trimmed.to_string())
}

pub fn parse(j: &Json) -> Hr<Op> {
    let op: &str = body::text(j, "op")?;
    match op {
        "nearby" => Ok(Op::Nearby),
        "noon" => Ok(Op::Noon),
        "spawn" => {
            let kind: &str = body::text(j, "kind")?.trim();
            if !warp::plain_name(kind) {
                return Err(Fail::bad("kind is not a plain actor name"));
            }
            let dist: Option<f64> = match j.get("dist") {
                None | Some(Json::Null) => None,
                Some(v) => {
                    let d: f64 = v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| Fail::bad("dist must be a finite number"))?;
                    if !(1.0..=20.0).contains(&d) {
                        return Err(Fail::bad("dist must be between 1 and 20"));
                    }
                    Some(d)
                }
            };
            Ok(Op::Spawn { kind: kind.to_string(), dist })
        }
        "get" => Ok(Op::Get { key: parse_key(j)? }),
        "diff" => Ok(Op::Diff { key: parse_key(j)? }),
        "reset" => Ok(Op::Reset { key: parse_key(j)? }),
        "freeze" => {
            let key: String = parse_key(j)?;
            let on: bool = j.get("on").and_then(Json::as_bool).ok_or_else(|| Fail::bad("on must be a boolean"))?;
            Ok(Op::Freeze { key, on })
        }
        "set" => {
            let key: String = parse_key(j)?;
            let material: Option<String> = match body::opt_text(j, "material")? {
                None => None,
                Some(raw) => {
                    let t: &str = raw.trim();
                    if t.is_empty() {
                        None
                    } else if !valid_material(t) {
                        return Err(Fail::bad("material must be '*', name, or name*"));
                    } else {
                        Some(t.to_string())
                    }
                }
            };
            let param: &str = body::text(j, "param")?.trim();
            if !valid_param(param) {
                return Err(Fail::bad("param must be 1 to 64 alphanumeric or underscore chars"));
            }
            let value: Vec<f64> = parse_value(j, param)?;
            Ok(Op::Set { key, material, param: param.to_string(), value })
        }
        _ => Err(Fail::bad("op must be nearby, spawn, get, diff, reset, freeze, set, or noon")),
    }
}

pub fn format_csv(vals: &[f64]) -> String {
    vals.iter().map(|v| format!("{v}")).collect::<Vec<String>>().join(",")
}

pub fn timeout_for(op: &Op) -> Dur {
    match op {
        Op::Spawn { .. } => Dur::from_secs(15),
        Op::Nearby | Op::Get { .. } | Op::Diff { .. } | Op::Reset { .. } => Dur::from_secs(8),
        Op::Freeze { .. } | Op::Set { .. } | Op::Noon => Dur::from_secs(5),
    }
}

pub fn build_argv(python: &str, tools: &P, target: &str, extra: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![
        python.to_string(),
        "-I".to_string(),
        warp::ls4ctl_of(tools).to_string_lossy().into_owned(),
        warp::target_flag(target).to_string(),
        target.to_string(),
        "--json".to_string(),
    ];
    out.extend(extra.iter().cloned());
    out
}

pub fn op_args(op: &Op) -> Vec<String> {
    match op {
        Op::Nearby => vec!["actors".to_string(), "--prefix".to_string(), "Enemy_".to_string(), "--limit".to_string(), "1024".to_string()],
        Op::Spawn { kind, dist } => {
            let mut v: Vec<String> = vec!["spawn".to_string(), kind.clone()];
            if let Some(d) = dist {
                v.push("--dist".to_string());
                v.push(format!("{d:.2}"));
            }
            v
        }
        Op::Get { key } => vec!["recolor".to_string(), "get".to_string(), key.clone()],
        Op::Diff { key } => vec!["recolor".to_string(), "diff".to_string(), key.clone()],
        Op::Reset { key } => vec!["recolor".to_string(), "reset".to_string(), key.clone()],
        Op::Freeze { key, on } => vec!["recolor".to_string(), "freeze".to_string(), key.clone(), if *on { "on" } else { "off" }.to_string()],
        Op::Set { key, material, param, value } => {
            let mut v: Vec<String> = vec!["recolor".to_string(), "set".to_string(), key.clone()];
            if let Some(m) = material {
                v.push("--material".to_string());
                v.push(m.clone());
            }
            v.push("--param".to_string());
            v.push(param.clone());
            v.push(format!("--value={}", format_csv(value)));
            v
        }
        Op::Noon => vec!["time".to_string(), "12".to_string()],
    }
}

#[cfg(test)]
pub fn argv_for_op(python: &str, tools: &P, target: &str, op: &Op) -> Vec<String> {
    build_argv(python, tools, target, &op_args(op))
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
        Some(l) => Err(format!("recolor command gave no JSON (last line: {l})")),
        None => Err("recolor command gave no output".to_string()),
    }
}

pub fn is_unsupported_recolor(out: &str) -> bool {
    let low: String = out.to_ascii_lowercase();
    low.contains("unknown_cmd")
        || low.contains("no command recolor")
        || low.contains("unknown command 'recolor'")
        || low.contains("unknown command \"recolor\"")
        || low.contains("unrecognized arguments: recolor")
        || low.contains("invalid choice: 'recolor'")
        || low.contains("invalid choice: \"recolor\"")
}

pub fn trim_nearby(doc: &Json) -> Json {
    let actors: Vec<Json> = doc
        .get("actors")
        .and_then(Json::as_arr)
        .map(|a| a.iter().take(MAX_NEARBY).cloned().collect())
        .unwrap_or_default();
    let total: usize = doc.get("actors").and_then(Json::as_arr).map_or(0, <[Json]>::len);
    Json::obj()
        .with("ok", true.into())
        .with("actors", Json::Arr(actors))
        .with("total", Json::Int(total as i64))
}

fn call_ctl(tools: &P, target: &str, extra: &[String], timeout: Dur) -> Hr<Json> {
    let argv: Vec<String> = build_argv(python_bin(), tools, target, extra);
    let text: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
    let sink: Arc<Mutex<String>> = Arc::clone(&text);
    let got: Result<Option<i32>, String> = warp::run(
        &argv,
        timeout,
        Arc::new(move |l: &str| lock(&sink).push_str(&format!("{l}\n"))),
    );
    let out: String = lock(&text).clone();
    match got {
        Ok(Some(0)) => reply(&out).map_err(|e| Fail::new(502, &e)),
        Ok(Some(code)) => {
            if is_unsupported_recolor(&out) {
                return Err(Fail::new(
                    501,
                    "the running game's Longshot builder does not support actor recolor (launch with the actor-recolor build)",
                ));
            }
            let msg: String = match last_line(&out) {
                Some(l) => format!("recolor command failed (code {code}): {l}"),
                None => format!("recolor command failed (code {code})"),
            };
            Err(Fail::new(502, &msg))
        }
        Ok(None) => Err(Fail::new(504, "the recolor tool did not finish in time")),
        Err(e) => Err(Fail::new(500, &e)),
    }
}

pub fn execute(tools: &P, target: &str, op: &Op) -> Hr<Json> {
    let limit: Dur = timeout_for(op);
    let args: Vec<String> = op_args(op);
    match op {
        Op::Nearby => {
            let doc: Json = call_ctl(tools, target, &args, limit)?;
            Ok(trim_nearby(&doc))
        }
        Op::Spawn { kind, .. } => {
            let sp: Json = call_ctl(tools, target, &args, limit)?;
            let appeared: bool = sp.get("appeared").and_then(Json::as_bool) == Some(true);
            let key: Option<String> = sp
                .get("actor_id")
                .or_else(|| sp.get("key"))
                .and_then(Json::as_str)
                .filter(|k| !k.is_empty())
                .map(str::to_string);
            let (true, Some(k)) = (appeared, key) else {
                let detail: Json = sp
                    .get("detail")
                    .or_else(|| sp.get("why"))
                    .cloned()
                    .unwrap_or_else(|| "spawn did not appear".into());
                return Ok(Json::obj()
                    .with("ok", false.into())
                    .with("appeared", false.into())
                    .with("spawned", kind.as_str().into())
                    .with("detail", detail));
            };
            let fr_args: Vec<String> = op_args(&Op::Freeze { key: k.clone(), on: true });
            let _: Json = call_ctl(tools, target, &fr_args, Dur::from_secs(5))?;
            let get_args: Vec<String> = op_args(&Op::Get { key: k });
            let mut got: Json = call_ctl(tools, target, &get_args, Dur::from_secs(8))?;
            got.put("appeared", true.into());
            got.put("spawned", kind.as_str().into());
            Ok(got)
        }
        Op::Get { .. } | Op::Diff { .. } | Op::Reset { .. } | Op::Freeze { .. } | Op::Set { .. } | Op::Noon => {
            call_ctl(tools, target, &args, limit)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;

    #[test]
    fn parse_validates_all_ops_and_rejects_bad_inputs() {
        assert_eq!(parse(&json::parse(r#"{"op":"nearby"}"#).unwrap()).unwrap(), Op::Nearby);
        assert_eq!(parse(&json::parse(r#"{"op":"noon"}"#).unwrap()).unwrap(), Op::Noon);
        assert_eq!(
            parse(&json::parse(r#"{"op":"spawn","kind":"Enemy_Beamos","dist":3.5}"#).unwrap()).unwrap(),
            Op::Spawn { kind: "Enemy_Beamos".to_string(), dist: Some(3.5) }
        );
        assert_eq!(
            parse(&json::parse(r#"{"op":"freeze","key":"42.1","on":true}"#).unwrap()).unwrap(),
            Op::Freeze { key: "42.1".to_string(), on: true }
        );
        assert_eq!(
            parse(&json::parse(r#"{"op":"get","key":"target"}"#).unwrap()).unwrap(),
            Op::Get { key: "target".to_string() }
        );
        assert_eq!(
            parse(&json::parse(r#"{"op":"set","key":"10.2","material":"Mt_Body*","param":"p_dir","value":[-0.5,1]}"#).unwrap()).unwrap(),
            Op::Set {
                key: "10.2".to_string(),
                material: Some("Mt_Body*".to_string()),
                param: "p_dir".to_string(),
                value: vec![-0.5, 1.0],
            }
        );
        assert_eq!(
            parse(&json::parse(r#"{"op":"set","key":"10.2","param":"scale","value":1.5}"#).unwrap()).unwrap(),
            Op::Set {
                key: "10.2".to_string(),
                material: None,
                param: "scale".to_string(),
                value: vec![1.5],
            }
        );

        for bad in [
            r#"{}"#,
            r#"{"op":"fly"}"#,
            r#"{"op":"get","key":""}"#,
            r#"{"op":"get","key":"abc"}"#,
            r#"{"op":"get","key":"1."}"#,
            r#"{"op":"get","key":".2"}"#,
            r#"{"op":"spawn","kind":"--bad"}"#,
            r#"{"op":"spawn","kind":"Enemy_Beamos","dist":0.5}"#,
            r#"{"op":"spawn","kind":"Enemy_Beamos","dist":25}"#,
            r#"{"op":"freeze","key":"1.2","on":"yes"}"#,
            r#"{"op":"set","key":"1.2","param":"bad-name","value":1}"#,
            r#"{"op":"set","key":"1.2","material":"*bad","param":"scale","value":1}"#,
            r#"{"op":"set","key":"1.2","param":"scale","value":0.01}"#,
            r#"{"op":"set","key":"1.2","param":"scale","value":25}"#,
            r#"{"op":"set","key":"1.2","param":"scale","value":[1,2]}"#,
            r#"{"op":"set","key":"1.2","param":"extra_color","value":[1,2]}"#,
            r#"{"op":"set","key":"1.2","param":"x","value":[1,2,3,4,5]}"#,
            r#"{"op":"set","key":"1.2","param":"x","value":""}"#,
            r#"{"op":"set","key":"1.2","param":"x","value":"1,bad"}"#,
        ] {
            assert_eq!(parse(&json::parse(bad).unwrap()).unwrap_err().status, 400, "{bad}");
        }
    }

    #[test]
    fn argv_formats_every_op_with_run_or_sock_and_equals_value() {
        let t: PB = PB::from("tools-root");
        let a_run: Vec<String> = argv_for_op("python", &t, "run-1", &Op::Nearby);
        assert_eq!(&a_run[3..], ["--run", "run-1", "--json", "actors", "--prefix", "Enemy_", "--limit", "1024"]);
        let a_run_full: Vec<String> = argv_for_op("python", &t, "run-1", &Op::Noon);
        assert_eq!(&a_run_full[3..], ["--run", "run-1", "--json", "time", "12"]);

        let a_sock: Vec<String> = argv_for_op(
            "python",
            &t,
            r"\\.\pipe\longshot-control-aa",
            &Op::Set {
                key: "42.1".to_string(),
                material: Some("Mt_Body".to_string()),
                param: "p_dir".to_string(),
                value: vec![-0.5, 1.0],
            },
        );
        assert_eq!(
            &a_sock[3..],
            [
                "--sock",
                r"\\.\pipe\longshot-control-aa",
                "--json",
                "recolor",
                "set",
                "42.1",
                "--material",
                "Mt_Body",
                "--param",
                "p_dir",
                "--value=-0.5,1",
            ]
        );
    }

    #[test]
    fn reply_and_trim_nearby_and_unsupported_detection() {
        let j: Json = reply("connecting...\n{\"ok\":true,\"key\":\"1.2\"}\n\n").unwrap();
        assert_eq!(j.get("key").and_then(Json::as_str), Some("1.2"));
        assert!(reply("   \n").is_err());
        assert!(reply("error: failed\n").unwrap_err().contains("error: failed"));
        assert!(is_unsupported_recolor("longshot_ctl: unknown_cmd: no command recolor"));
        assert!(!is_unsupported_recolor("recolor get: actor not found"));

        let many: Vec<Json> = (0..75).map(|i| Json::obj().with("id", format!("{i}.1").into())).collect();
        let trimmed: Json = trim_nearby(&Json::obj().with("actors", Json::Arr(many)));
        assert_eq!(trimmed.get("total").and_then(Json::as_i64), Some(75));
        assert_eq!(trimmed.get("actors").and_then(Json::as_arr).map(<[Json]>::len), Some(MAX_NEARBY));
    }
}
