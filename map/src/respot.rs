use ootrr_core::json::Json;
use ootrr_web::body;
use ootrr_web::error::{Fail, Hr};

use crate::origin::same;
use crate::place;

#[derive(Debug, PartialEq)]
pub struct Ask {
    pub variants: Vec<String>,
    pub kind: String,
    pub at: [f64; 3],
}

fn three(v: &Json) -> Option<[f64; 3]> {
    let a: &[Json] = v.as_arr().filter(|a| a.len() == 3)?;
    Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
}

fn guesses(base: &str, age: &str) -> Vec<String> {
    match age {
        "child" => vec![format!("{base}_Child"), base.to_string()],
        "adult" => vec![format!("{base}_Adult"), base.to_string()],
        _ => vec![base.to_string()],
    }
}

pub fn ask(cur: Option<&Json>, j: &Json) -> Hr<Option<Ask>> {
    if j.get("op").and_then(Json::as_str) != Some("update") {
        return Ok(None);
    }
    let (Some(c), Some(rec)) = (cur, j.get("record")) else {
        return Ok(None);
    };
    let Some(pos) = rec.get("pos") else {
        return Ok(None);
    };
    let unset: bool = j.get("unset").and_then(Json::as_arr).is_some_and(|a| a.iter().any(|u| u.as_str() == Some("spot")));
    if rec.get("spot").is_some() || unset || same(Some(pos), c.get("pos")) {
        return Ok(None);
    }
    let at: [f64; 3] = three(pos).ok_or_else(|| Fail::bad("field pos must be a list of three numbers"))?;
    let kind: &str = rec.get("kind").or_else(|| c.get("kind")).and_then(Json::as_str).ok_or_else(|| Fail::bad("this enemy has no kind, so its spot can't be measured"))?;
    let base: &str = c.get("map").and_then(Json::as_str).ok_or_else(|| Fail::bad("this enemy has no map, so its spot can't be measured"))?;
    let age: &str = rec.get("age").or_else(|| c.get("age")).and_then(Json::as_str).unwrap_or("both");
    let variants: Vec<String> = match body::opt_text(j, "variant")? {
        Some(v) if place::base_of(v) == base => vec![v.to_string()],
        Some(v) => return Err(Fail::bad(&format!("variant {v} is not a map of {base}"))),
        None => guesses(base, age),
    };
    Ok(Some(Ask { variants, kind: kind.to_string(), at }))
}

pub fn with_spot(j: &Json, spot: Json) -> Json {
    let mut rec: Json = j.get("record").cloned().unwrap_or_else(Json::obj);
    rec.put("spot", spot);
    let mut o: Json = j.clone();
    o.put("record", rec);
    o
}

#[cfg(test)]
mod tests {
    use ootrr_core::json;

    use super::*;

    fn cur() -> Json {
        json::parse(r#"{"id":"a","map":"KokiriForest","age":"child","kind":"Enemy_Keese","origin":"hand","pos":[1,2,3],"spot":{"x":1}}"#).unwrap()
    }

    fn q(body: &str) -> Hr<Option<Ask>> {
        ask(Some(&cur()), &json::parse(body).unwrap())
    }

    #[test]
    fn a_move_asks_for_the_spot_at_the_new_place_on_the_viewed_map() {
        let a: Ask = q(r#"{"op":"update","id":"a","variant":"KokiriForest_Child","record":{"pos":[4,5.5,6],"room":2}}"#).unwrap().unwrap();
        assert_eq!(a, Ask { variants: vec!["KokiriForest_Child".to_string()], kind: "Enemy_Keese".to_string(), at: [4.0, 5.5, 6.0] });
        let g: Ask = q(r#"{"op":"update","id":"a","record":{"pos":[4,5,6]}}"#).unwrap().unwrap();
        assert_eq!(g.variants, ["KokiriForest_Child", "KokiriForest"]);
        let k: Ask = q(r#"{"op":"update","id":"a","record":{"pos":[4,5,6],"kind":"Enemy_Wolfos","age":"adult"}}"#).unwrap().unwrap();
        assert_eq!((k.kind.as_str(), k.variants[0].as_str()), ("Enemy_Wolfos", "KokiriForest_Adult"));
    }

    #[test]
    fn nothing_is_measured_when_the_place_stays_or_the_caller_gives_or_drops_the_spot() {
        for b in [
            r#"{"op":"update","id":"a","record":{"rot_y":1.5}}"#,
            r#"{"op":"update","id":"a","record":{"pos":[1,2,3.0]}}"#,
            r#"{"op":"update","id":"a","record":{"pos":[4,5,6],"spot":{"x":2}}}"#,
            r#"{"op":"update","id":"a","record":{"pos":[4,5,6]},"unset":["spot"]}"#,
            r#"{"op":"add","record":{"pos":[4,5,6]}}"#,
            r#"{"op":"delete","id":"a"}"#,
        ] {
            assert_eq!(q(b).unwrap(), None, "{b}");
        }
        assert_eq!(ask(None, &json::parse(r#"{"op":"update","id":"a","record":{"pos":[4,5,6]}}"#).unwrap()).unwrap(), None);
    }

    #[test]
    fn a_bad_place_or_a_map_of_another_base_is_refused() {
        for b in [r#"{"op":"update","id":"a","record":{"pos":[4,5]}}"#, r#"{"op":"update","id":"a","record":{"pos":[4,5,"x"]}}"#, r#"{"op":"update","id":"a","variant":"HyruleField_Child","record":{"pos":[4,5,6]}}"#] {
            assert_eq!(q(b).err().map(|f| f.status), Some(400), "{b}");
        }
    }

    #[test]
    fn the_spot_goes_into_the_record_and_nothing_else_changes() {
        let j: Json = json::parse(r#"{"op":"update","id":"a","version":"v","rev":"r","record":{"pos":[4,5,6],"room":2}}"#).unwrap();
        let o: Json = with_spot(&j, Json::obj().with("offers_from", "point".into()));
        let want: Json = json::parse(r#"{"op":"update","id":"a","version":"v","rev":"r","record":{"pos":[4,5,6],"room":2,"spot":{"offers_from":"point"}}}"#).unwrap();
        assert_eq!(o, want);
    }
}
