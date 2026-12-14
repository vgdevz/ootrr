use std::path::Path as P;

use ootrr_core::json::{self, Json};
use ootrr_web::body;
use ootrr_web::error::{Fail, Hr};

use crate::placements;

const ORIGINS: [&str; 4] = ["vanilla", "special", "hand", "generated"];
const FIXED: [&str; 9] = ["pos", "rot_y", "kind", "origin", "always", "behavior", "gate", "age", "room"];
const NAME_MAX: usize = 48;

pub fn same(a: Option<&Json>, b: Option<&Json>) -> bool {
    let nums = |j: Option<&Json>| -> Option<Vec<f64>> {
        match j? {
            Json::Arr(v) => v.iter().map(Json::as_f64).collect(),
            o => o.as_f64().map(|x| vec![x]),
        }
    };
    match (nums(a), nums(b)) {
        (Some(x), Some(y)) => x.len() == y.len() && x.iter().zip(&y).all(|(p, q)| (p - q).abs() < 1e-9),
        _ => a == b,
    }
}

pub fn name_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= NAME_MAX && s.starts_with(|c: char| c.is_ascii_lowercase()) && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn origin_of(r: &Json) -> Hr<Option<&str>> {
    match r.get("origin") {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Str(s)) if ORIGINS.contains(&s.as_str()) => Ok(Some(s.as_str())),
        Some(_) => Err(Fail::bad(&format!("origin must be one of {}", ORIGINS.join(", ")))),
    }
}

fn behavior_ok(r: &Json) -> Hr<()> {
    match r.get("behavior") {
        None => Ok(()),
        Some(Json::Str(s)) if name_ok(s) => Ok(()),
        Some(_) => Err(Fail::bad("behavior must be a name of lower case letters, digits and underscores, starting with a letter")),
    }
}

fn added(r: &Json) -> Hr<()> {
    if origin_of(r)? == Some("vanilla") {
        return Err(Fail::deny("a vanilla enemy is the game's own: our tools never add one"));
    }
    behavior_ok(r)?;
    if origin_of(r)? == Some("special") && r.get("always").and_then(Json::as_bool) == Some(false) {
        return Err(Fail::bad("a special enemy always appears: always cannot be false"));
    }
    Ok(())
}

pub fn rule(cur: Option<&Json>, j: &Json) -> Hr<Json> {
    let op: &str = body::text(j, "op")?;
    match op {
        "add" => {
            match j.get("raw") {
                Some(Json::Str(s)) => added(&json::parse(s).map_err(|e| Fail::bad(&format!("raw is not a record: {e}")))?)?,
                _ => {
                    if let Some(r) = j.get("record") {
                        added(r)?;
                    }
                }
            }
            Ok(j.clone())
        }
        "delete" => match cur {
            Some(c) if origin_of(c)? == Some("vanilla") => Err(Fail::deny("a vanilla enemy is the game's own: it is shown here and never deleted")),
            _ => Ok(j.clone()),
        },
        "update" => {
            let Some(c) = cur else {
                return Ok(j.clone());
            };
            let set: Json = match j.get("record") {
                Some(r @ Json::Obj(_)) => r.clone(),
                _ => Json::obj(),
            };
            let mut unset: Vec<String> = match j.get("unset") {
                Some(Json::Arr(a)) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
                _ => Vec::new(),
            };
            let was: Option<&str> = origin_of(c)?;
            if was == Some("vanilla") {
                let touched: Option<&str> = FIXED.iter().copied().find(|f| set.get(f).is_some_and(|v| !same(Some(v), c.get(f))) || unset.iter().any(|u| u == f && c.get(f).is_some()));
                return match touched {
                    Some(f) => Err(Fail::deny(&format!("a vanilla enemy is the game's own: it is shown here and never moved, turned or changed ({f})"))),
                    None => Ok(j.clone()),
                };
            }
            behavior_ok(&set)?;
            let asked: Option<&str> = origin_of(&set)?;
            if asked == Some("vanilla") {
                return Err(Fail::deny("an enemy cannot be made vanilla"));
            }
            let moved: bool = ["pos", "rot_y"].iter().any(|f| set.get(f).is_some_and(|v| !same(Some(v), c.get(f))));
            let mut now: &str = asked.or(was).unwrap_or("hand");
            if now == "generated" && moved && asked.is_none() {
                now = "hand";
            }
            let mut out: Json = set.clone();
            if now != was.unwrap_or("hand") || asked.is_some() {
                out.put("origin", now.into());
            }
            if now == "special" {
                if set.get("always").and_then(Json::as_bool) == Some(false) {
                    return Err(Fail::bad("a special enemy always appears: always cannot be false"));
                }
                if c.get("always").and_then(Json::as_bool) != Some(true) || set.get("always").is_some() {
                    out.put("always", Json::Bool(true));
                }
                unset.retain(|u| u != "always");
            } else {
                if set.get("behavior").is_some() {
                    return Err(Fail::bad("only a special enemy carries a behaviour"));
                }
                if c.get("behavior").is_some() && !unset.iter().any(|u| u == "behavior") {
                    unset.push("behavior".to_string());
                }
            }
            let mut o: Json = j.clone();
            o.put("record", out);
            if unset.is_empty() {
                if let Json::Obj(m) = &mut o {
                    m.retain(|(k, _)| k != "unset");
                }
            } else {
                o.put("unset", Json::strs(unset.iter().map(String::as_str)));
            }
            Ok(o)
        }
        _ => Ok(j.clone()),
    }
}

pub fn batch(p: &P, j: &Json) -> Hr<Json> {
    let all: Json = placements::list(p, None)?;
    let rows: &[Json] = all.get("placements").and_then(Json::as_arr).unwrap_or(&[]);
    let by: std::collections::HashMap<&str, &Json> = rows.iter().filter_map(|r| Some((r.get("id").and_then(Json::as_str)?, r))).collect();
    for (n, o) in j.get("ops").and_then(Json::as_arr).unwrap_or(&[]).iter().enumerate() {
        let cur: Option<&Json> = match body::text(o, "op")? {
            "add" => None,
            _ => o.get("id").and_then(Json::as_str).and_then(|id| by.get(id).copied()),
        };
        rule(cur, o).map_err(|f| Fail::new(f.status, &format!("edit {} of the batch: {}", n + 1, f.msg)))?;
    }
    Ok(j.clone())
}

pub fn current(p: &P, j: &Json) -> Hr<Option<Json>> {
    let id: Option<&str> = if j.get("op").and_then(Json::as_str) == Some("add") { None } else { j.get("id").and_then(Json::as_str) };
    Ok(match id {
        None => None,
        Some(id) => {
            let all: Json = placements::list(p, None)?;
            all.get("placements").and_then(Json::as_arr).and_then(|a| a.iter().find(|r| r.get("id").and_then(Json::as_str) == Some(id)).cloned())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(s: &str) -> Json {
        json::parse(s).unwrap()
    }

    fn msg(r: Hr<Json>) -> String {
        r.err().map(|f| format!("{} {}", f.status, f.msg)).unwrap_or_default()
    }

    fn row(origin: &str) -> Json {
        rec(&format!(r#"{{"id":"a","origin":"{origin}","pos":[1,2,3],"rot_y":0.5,"kind":"Enemy_Keese","generated":"g-1","always":false}}"#))
    }

    #[test]
    fn a_vanilla_enemy_is_never_moved_turned_or_deleted_and_may_still_be_measured() {
        let v: Json = row("vanilla");
        for body in [
            r#"{"op":"update","id":"a","record":{"pos":[9,2,3]}}"#,
            r#"{"op":"update","id":"a","record":{"rot_y":1.5}}"#,
            r#"{"op":"update","id":"a","record":{"origin":"hand"}}"#,
            r#"{"op":"update","id":"a","unset":["gate","rot_y"]}"#,
            r#"{"op":"delete","id":"a"}"#,
        ] {
            assert!(msg(rule(Some(&v), &rec(body))).starts_with("403 "), "{body}");
        }
        for body in [r#"{"op":"update","id":"a","record":{"pos":[1,2,3.0]}}"#, r#"{"op":"update","id":"a","record":{"spot":{"x":1}}}"#] {
            assert!(rule(Some(&v), &rec(body)).is_ok(), "{body}");
        }
        assert!(msg(rule(None, &rec(r#"{"op":"add","record":{"origin":"vanilla","kind":"K"}}"#))).starts_with("403 "));
        assert!(msg(rule(None, &rec(r#"{"op":"add","raw":"{\"origin\":\"vanilla\"}"}"#))).starts_with("403 "));
    }

    #[test]
    fn moving_or_turning_a_generated_enemy_makes_it_hand_in_the_same_write() {
        let g: Json = row("generated");
        for body in [r#"{"op":"update","id":"a","record":{"pos":[4,2,3]}}"#, r#"{"op":"update","id":"a","record":{"rot_y":2.0}}"#] {
            let o: Json = rule(Some(&g), &rec(body)).unwrap();
            assert_eq!(o.get("record").and_then(|r| r.get("origin")).and_then(Json::as_str), Some("hand"), "{body}");
            assert!(o.get("unset").is_none(), "{body}");
        }
        let undo: Json = rule(Some(&row("hand")), &rec(r#"{"op":"update","id":"a","record":{"pos":[4,2,3],"origin":"generated"}}"#)).unwrap();
        assert_eq!(undo.get("record").and_then(|r| r.get("origin")).and_then(Json::as_str), Some("generated"));
        let same_spot: Json = rule(Some(&g), &rec(r#"{"op":"update","id":"a","record":{"pos":[1,2,3]}}"#)).unwrap();
        assert!(same_spot.get("record").and_then(|r| r.get("origin")).is_none());
        let h: Json = rule(Some(&row("hand")), &rec(r#"{"op":"update","id":"a","record":{"pos":[4,2,3]}}"#)).unwrap();
        assert!(h.get("record").and_then(|r| r.get("origin")).is_none());
    }

    #[test]
    fn always_appears_turns_hand_into_special_and_back_and_a_behaviour_goes_with_it() {
        let o: Json = rule(Some(&row("hand")), &rec(r#"{"op":"update","id":"a","record":{"origin":"special"}}"#)).unwrap();
        let r: &Json = o.get("record").unwrap();
        assert_eq!((r.get("origin").and_then(Json::as_str), r.get("always").and_then(Json::as_bool)), (Some("special"), Some(true)));
        let mut s: Json = row("special");
        s.put("behavior", "zora_ambush".into());
        s.put("always", Json::Bool(true));
        let o: Json = rule(Some(&s), &rec(r#"{"op":"update","id":"a","record":{"origin":"hand","always":false}}"#)).unwrap();
        assert_eq!(o.get("unset"), Some(&Json::strs(["behavior"])));
        assert_eq!(o.get("record").and_then(|r| r.get("origin")).and_then(Json::as_str), Some("hand"));
        let g: Json = rule(Some(&row("generated")), &rec(r#"{"op":"update","id":"a","record":{"origin":"special"}}"#)).unwrap();
        assert!(g.get("unset").is_none());
        assert_eq!(g.get("record").and_then(|r| r.get("origin")).and_then(Json::as_str), Some("special"));
    }

    #[test]
    fn a_behaviour_is_a_plain_name_on_a_special_enemy_only() {
        let mut s: Json = row("special");
        s.put("always", Json::Bool(true));
        assert!(rule(Some(&s), &rec(r#"{"op":"update","id":"a","record":{"behavior":"new_thing"}}"#)).is_ok());
        for bad in ["", "Big", "a b", "1x", "x-y"] {
            let b: String = format!(r#"{{"op":"update","id":"a","record":{{"behavior":"{bad}"}}}}"#);
            assert!(msg(rule(Some(&s), &rec(&b))).starts_with("400 "), "{bad}");
        }
        assert!(msg(rule(Some(&row("hand")), &rec(r#"{"op":"update","id":"a","record":{"behavior":"x"}}"#))).starts_with("400 "));
        assert!(msg(rule(Some(&s), &rec(r#"{"op":"update","id":"a","record":{"always":false}}"#))).starts_with("400 "));
    }

    #[test]
    fn special_enemies_can_be_added_and_deleted() {
        assert!(rule(None, &rec(r#"{"op":"add","record":{"origin":"special","always":true,"behavior":"zora_ambush"}}"#)).is_ok());
        assert!(rule(Some(&row("special")), &rec(r#"{"op":"delete","id":"a"}"#)).is_ok());
        assert!(rule(Some(&row("hand")), &rec(r#"{"op":"delete","id":"a"}"#)).is_ok());
        assert!(rule(Some(&row("generated")), &rec(r#"{"op":"delete","id":"a"}"#)).is_ok());
    }
}
