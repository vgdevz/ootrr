use std::sync::OnceLock as Once;

use super::model::{Cond, Dep, Kind, Schema, Setting, Value};
use super::state::Vals;
use crate::json::{self as js, Json};

const SCORES: &str = include_str!("../../../../data/setting_scores.json");

fn table() -> &'static Json {
    static T: Once<Json> = Once::new();
    T.get_or_init(|| js::parse(SCORES).unwrap_or_else(|_| Json::obj()))
}

pub fn of(id: &str) -> Option<&'static Json> {
    table().get(id)
}

fn holds(d: &Dep, v: &Vals) -> bool {
    match v.get(&d.on) {
        Some(x) => d.cond.holds(x),
        None => matches!(d.cond, Cond::IsNot(_)),
    }
}

fn on(s: &Setting, v: &Vals) -> bool {
    s.deps.iter().all(|d| holds(d, v))
}

fn effective(sch: &Schema, vals: &Vals) -> Vals {
    let mut out: Vals = Vals::new();
    for s in &sch.settings {
        let v: Value = vals.get(&s.id).cloned().unwrap_or_else(|| s.default.clone());
        out.insert(s.id.clone(), v.clone());
        let x: Value = if !on(s, &out) {
            s.off_value().clone()
        } else {
            match (&s.kind, v) {
                (Kind::Number, Value::Int(n)) => {
                    let top: i64 = match s.max_by.as_ref().and_then(|b| out.get(b)) {
                        Some(Value::Int(m)) => s.max.min(*m),
                        _ => s.max,
                    };
                    Value::Int(n.min(top).max(s.min))
                }
                (Kind::Multi | Kind::List, Value::Set(mut xs)) => {
                    xs.sort();
                    xs.dedup();
                    Value::Set(xs)
                }
                (_, v) => v,
            }
        };
        out.insert(s.id.clone(), x);
    }
    out
}

fn num(d: &Json, id: &str) -> i64 {
    d.get(id).and_then(Json::as_i64).unwrap_or(0)
}

fn between(a: &Json, b: &Json, at: i64, id: &str) -> i64 {
    let from: i64 = num(a, id);
    let start: i64 = num(a, "at");
    let span: i64 = (num(b, "at") - start).max(1);
    let n: i64 = (at - start) * (num(b, id) - from);
    from + n.signum() * ((n.abs() + span / 2) / span)
}

fn points(ps: &[Json], v: i64, id: &str) -> i64 {
    match ps.iter().position(|p| v <= num(p, "at")) {
        Some(0) => ps.first().map_or(0, |p| num(p, id)),
        Some(i) => between(&ps[i - 1], &ps[i], v, id),
        None => ps.last().map_or(0, |p| num(p, id)),
    }
}

fn key(v: &Value) -> String {
    match v {
        Value::Bool(b) => b.to_string(),
        Value::Str(s) => s.clone(),
        Value::Int(n) => n.to_string(),
        Value::Set(xs) => xs.join(","),
    }
}

fn score_of(s: &Setting, t: &Json, v: &Value, id: &str) -> i64 {
    match (&s.kind, v) {
        (Kind::Number, Value::Int(n)) => t.as_arr().map_or(0, |ps| points(ps, *n, id)),
        (_, Value::Set(xs)) if t.get("each").is_some() => t.get("each").map_or(0, |e| num(e, id)) * xs.len() as i64,
        _ => t.get(&key(v)).map_or(0, |d| num(d, id)),
    }
}

pub fn totals(vals: &Vals) -> (u8, u8) {
    let sch: &Schema = super::schema();
    let eff: Vals = effective(sch, vals);
    let sum = |id: &str| -> u8 {
        let n: i64 = sch
            .settings
            .iter()
            .filter(|s| on(s, &eff))
            .filter_map(|s| of(&s.id).map(|t| (s, t)))
            .map(|(s, t)| eff.get(&s.id).map_or(0, |v| score_of(s, t, v, id)))
            .sum();
        n.clamp(0, 100) as u8
    };
    (sum("randomness"), sum("difficulty"))
}

#[cfg(test)]
mod tests {
    use super::super::schema;
    use super::*;

    #[test]
    fn default_settings_score_zero() {
        let s: crate::settings::Settings = crate::settings::Settings::default();
        assert_eq!(totals(s.values()), (0, 0));
    }

    #[test]
    fn a_shuffled_preset_scores_above_zero() {
        let s: crate::settings::Settings = crate::settings::Settings::decode("OOTRR1-AIAQCIYBBITACAJHAEASQAICGMAQCTQBAJ2ACAMHAEAQBFABAEB7UAIBACBAMAIBLRCQ").unwrap().settings;
        assert_eq!(totals(s.values()), (4, 14));
    }

    #[test]
    fn number_scores_round_like_the_web_page() {
        let ps: Vec<Json> = js::parse(r#"[{"at":25,"difficulty":-10},{"at":100},{"at":500,"difficulty":9}]"#).unwrap().as_arr().unwrap().to_vec();
        assert_eq!(points(&ps, 500, "difficulty"), 9);
        assert_eq!(points(&ps, 300, "difficulty"), 5);
        assert_eq!(points(&ps, 85, "difficulty"), -2);
        assert_eq!(points(&ps, 10, "difficulty"), -10);
        assert_eq!(points(&ps, 900, "difficulty"), 9);
    }

    fn check_delta(id: &str, d: &Json, extra: &[&str]) {
        let rows: &[(String, Json)] = d.as_obj().unwrap();
        assert!(rows.iter().any(|(k, _)| k == "randomness" || k == "difficulty") || !extra.is_empty(), "{id} has an empty score");
        for (k, v) in rows {
            assert!(k == "randomness" || k == "difficulty" || extra.contains(&k.as_str()), "{id}: {k}");
            assert!(v.as_i64().is_some(), "{id}: {k}");
        }
    }

    #[test]
    fn every_score_names_a_real_setting_and_option() {
        let rows: Vec<(String, Json)> = js::parse(SCORES).unwrap().as_obj().unwrap().to_vec();
        assert!(!rows.is_empty());
        for (id, v) in &rows {
            let s: &Setting = schema().get(id).unwrap_or_else(|| panic!("{id} is not a setting"));
            match s.kind {
                Kind::Number => {
                    let at: Vec<i64> = v.as_arr().unwrap().iter().map(|p| p.get("at").and_then(Json::as_i64).unwrap()).collect();
                    assert!(at.windows(2).all(|w| w[0] < w[1]), "{id}: {at:?}");
                    v.as_arr().unwrap().iter().for_each(|p| check_delta(id, p, &["at"]));
                }
                Kind::Multi | Kind::List => {
                    assert_eq!(v.as_obj().unwrap().len(), 1, "{id}");
                    check_delta(id, v.get("each").unwrap(), &[]);
                }
                Kind::Toggle | Kind::Choice => {
                    for (k, d) in v.as_obj().unwrap() {
                        let known: bool = if s.kind == Kind::Toggle { k == "true" || k == "false" } else { s.choices.iter().any(|c| c.id == *k) };
                        assert!(known, "{id} has no option {k}");
                        check_delta(id, d, &[]);
                    }
                }
            }
        }
    }
}
