use std::collections::BTreeSet as Set;
use std::fs;
use std::path::Path as P;

use ootrr_core::byml::Node;
use ootrr_core::enemy_rando::crowd::{self as ec, MAX_KINDS as MK};
use ootrr_core::enemy_rando::data::{self as ed, Kind};
use ootrr_core::difficulty::extras;
use ootrr_core::difficulty::horde::room_near;
use ootrr_core::difficulty::one_spot::{r3, spot_for};
use ootrr_core::error::Res;
use ootrr_core::json::Json;
use ootrr_web::body;
use ootrr_web::error::{Fail, Hr};

use crate::attach::{self, Put, Rule};
use crate::land::Land;
use crate::library::Library;

const FAR: f64 = 1.0e6;

pub struct Click {
    pub variant: String,
    pub kind: String,
    pub at: [f64; 3],
    pub normal: Option<[f64; 3]>,
    pub turn: Option<f64>,
}

fn three(list: Option<&[Json]>, why: &str) -> Hr<[f64; 3]> {
    let list: &[Json] = list.filter(|l| l.len() == 3).ok_or_else(|| Fail::bad(why))?;
    let mut at: [f64; 3] = [0.0; 3];
    for (i, v) in list.iter().enumerate() {
        at[i] = v.as_f64().filter(|x| x.is_finite() && x.abs() < FAR).ok_or_else(|| Fail::bad(why))?;
    }
    Ok(at)
}

pub fn parse(j: &Json) -> Hr<Click> {
    let variant: &str = body::text(j, "map")?;
    let kind: &str = body::text(j, "kind")?;
    let at: [f64; 3] = three(j.get("pos").and_then(Json::as_arr), "field pos must be a list of three numbers")?;
    let normal: Option<[f64; 3]> = match j.get("normal") {
        None | Some(Json::Null) => None,
        Some(v) => {
            let why: &str = "field normal must be a list of three numbers, not all near 0";
            let n: [f64; 3] = three(v.as_arr(), why)?;
            let len: f64 = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if len < 0.1 {
                return Err(Fail::bad(why));
            }
            Some(n.map(|x| x / len))
        }
    };
    let turn: Option<f64> = match j.get("rot_y") {
        None | Some(Json::Null) => None,
        Some(v) => Some(v.as_f64().filter(|x| x.is_finite() && x.abs() <= 7.0).map(|x| x.sin().atan2(x.cos())).ok_or_else(|| Fail::bad("field rot_y must be an angle in radians, between -7 and 7"))?),
    };
    Ok(Click { variant: variant.to_string(), kind: kind.to_string(), at, normal, turn })
}

pub fn aim(r: Rule, p: Put, turn: Option<f64>) -> Put {
    match (r, turn) {
        (Rule::Wall, _) | (_, None) => p,
        (_, Some(t)) => Put { rot_y: t, ..p },
    }
}

pub fn base_of(variant: &str) -> &str {
    let cut: Option<usize> = ["_Adult", "_Child"].iter().filter_map(|s| variant.find(s)).min();
    &variant[..cut.unwrap_or(variant.len())]
}

pub fn age_of(variant: &str) -> &'static str {
    match crate::library::age(variant) {
        "" => "both",
        a => a,
    }
}

pub fn placeable(modkit: &P, kind: &str) -> Hr<()> {
    let text: String = fs::read_to_string(modkit.join("data").join("enemy_kinds.json")).map_err(|e| Fail::new(422, &format!("the kinds file can't be read: {e}")))?;
    let all: Json = ootrr_core::json::parse(&text)?;
    match all.get(kind) {
        None => Err(Fail::bad(&format!("{kind} is not a kind in the kinds file"))),
        Some(r) if r.get("can_be_placed").and_then(Json::as_bool) == Some(true) => Ok(()),
        Some(_) => Err(Fail::bad(&format!("{kind} is not marked placeable in the kinds file"))),
    }
}

fn sides(age: &str) -> &'static [&'static str] {
    match age {
        "child" => &["child"],
        "adult" => &["adult"],
        _ => &["child", "adult"],
    }
}

pub fn crowd(rows: &[Json], base: &str, age: &str, kind: &str) -> Hr<()> {
    for side in sides(age) {
        let mut seen: Set<&str> = Set::new();
        for r in rows {
            let a: &str = r.get("age").and_then(Json::as_str).unwrap_or("both");
            if a == *side || a == "both" {
                if let Some(k) = r.get("kind").and_then(Json::as_str) {
                    seen.extend(ec::loads(k));
                }
            }
        }
        if !ec::admits(&seen, kind) {
            return Err(Fail::new(
                409,
                &format!("{kind} is refused: {base} ({side}) already holds {} kinds, counting the kinds some enemies make, and a map and age may hold at most {MK}", seen.len()),
            ));
        }
    }
    Ok(())
}

fn rooms_of(lib: &mut Library, land: &Land) -> Res<Vec<([f32; 3], i32)>> {
    let mut rooms: Vec<([f32; 3], i32)> = Vec::new();
    for kind in ["Dynamic", "Static"] {
        let doc: Node = lib.fs.view(&land.open.def.banc_rel(kind))?;
        for a in doc.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
            if let (Some(q), Some(r)) = (extras::pos(a), extras::room(a)) {
                rooms.push((q, r));
            }
        }
    }
    Ok(rooms)
}

pub fn measure(lib: &mut Library, variant: &str, k: &Kind, at: [f64; 3]) -> Res<(Option<Json>, Option<i32>)> {
    let land: Land = Land::of(lib, variant)?;
    let p: [f32; 3] = [at[0] as f32, at[1] as f32, at[2] as f32];
    let spot: Option<Json> = spot_for(k, p, land.nav.as_ref());
    let rooms: Vec<([f32; 3], i32)> = rooms_of(lib, &land)?;
    Ok((spot, room_near(&rooms, p)))
}

pub fn settle(lib: &mut Library, k: &Kind, c: &Click, r: Rule) -> Res<(Result<Put, String>, Option<Json>, Option<i32>)> {
    let up: Option<Result<[f64; 3], String>> = if attach::casts_up(r, c.normal) {
        let mut land: Land = Land::of(lib, &c.variant)?;
        land.near(lib, c.at[0], c.at[2]);
        Some(attach::roof(&land.solid, c.at, attach::headroom(k)))
    } else {
        None
    };
    match attach::put(r, c.at, c.normal, up) {
        Ok(p) => {
            let (spot, room): (Option<Json>, Option<i32>) = measure(lib, &c.variant, k, p.at)?;
            Ok((Ok(p), spot, room))
        }
        Err(e) => Ok((Err(e), None, None)),
    }
}

pub fn rooms_at(lib: &mut Library, variant: &str, at: &[[f64; 3]]) -> Res<Vec<Option<i32>>> {
    let land: Land = Land::of(lib, variant)?;
    let rooms: Vec<([f32; 3], i32)> = rooms_of(lib, &land)?;
    Ok(at.iter().map(|a| room_near(&rooms, [a[0] as f32, a[1] as f32, a[2] as f32])).collect())
}

pub fn parse_room(j: &Json) -> Hr<(String, Vec<[f64; 3]>)> {
    let variant: &str = body::text(j, "map")?;
    let list: &[Json] = j.get("points").and_then(Json::as_arr).ok_or_else(|| Fail::bad("field points must be a list of positions"))?;
    if list.is_empty() || list.len() > 2000 {
        return Err(Fail::bad("field points must hold 1 to 2000 positions"));
    }
    let mut out: Vec<[f64; 3]> = Vec::new();
    for p in list {
        let c: &[Json] = p.as_arr().filter(|c| c.len() == 3).ok_or_else(|| Fail::bad("each point must be a list of three numbers"))?;
        let mut at: [f64; 3] = [0.0; 3];
        for (i, v) in c.iter().enumerate() {
            at[i] = v.as_f64().filter(|x| x.is_finite() && x.abs() < FAR).ok_or_else(|| Fail::bad("each point must be a list of three numbers"))?;
        }
        out.push(at);
    }
    Ok((variant.to_string(), out))
}

pub fn too_tight(k: &Kind) -> Fail {
    let need = |v: Option<f64>| v.map_or("any".to_string(), |x| format!("{x}"));
    let (c, h): (Option<f64>, Option<f64>) = k.needs.map_or((None, None), |n| (n.clear_radius, n.headroom));
    Fail::new(409, &format!("{} needs clear ground of radius {} and headroom {} (the generator's one-point rule), and this spot has less", k.id, need(c), need(h)))
}

pub fn record(c: &Click, p: &Put, base: &str, age: &str, spot: Json, room: Option<i32>) -> Json {
    Json::obj()
        .with("hash", Json::Null)
        .with("source", "extra".into())
        .with("origin", "hand".into())
        .with("setting", "more_enemies".into())
        .with("shuffle", Json::Bool(true))
        .with("map", base.into())
        .with("room", room.map_or(Json::Null, |r| Json::Int(r as i64)))
        .with("age", age.into())
        .with("kind", c.kind.as_str().into())
        .with("scale", Json::Null)
        .with("scope", "enemy".into())
        .with("pos", Json::Arr(p.at.iter().map(|v| Json::Num(r3(*v))).collect()))
        .with("rot_y", Json::Num(r3(p.rot_y)))
        .with("spot", spot)
        .with("drop", Json::obj().with("location", Json::Null))
        .with("can_be_swapped", Json::Bool(true))
        .with("always", Json::Bool(false))
}

pub fn kind_of(id: &str) -> Hr<&'static Kind> {
    ed::data()?.kind(id).ok_or_else(|| Fail::bad(&format!("{id} is not a kind this build knows")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: &str, age: &str) -> Json {
        Json::obj().with("kind", kind.into()).with("age", age.into())
    }

    fn many(n: usize, age: &str) -> Vec<Json> {
        (0..n).map(|i| row(&format!("K{i}"), age)).collect()
    }

    #[test]
    fn a_click_is_read_and_a_bad_one_refused() {
        let ok: Json = ootrr_core::json::parse(r#"{"map":"KokiriForest_Child","kind":"Enemy_Keese","pos":[1,2.5,-3]}"#).unwrap();
        let c: Click = parse(&ok).unwrap();
        assert_eq!((c.variant.as_str(), c.at), ("KokiriForest_Child", [1.0, 2.5, -3.0]));
        for b in [r#"{"map":"M","kind":"K","pos":[1,2]}"#, r#"{"map":"M","kind":"K","pos":[1,2,"x"]}"#, r#"{"map":"M","kind":"K","pos":[1,2,1e9]}"#, r#"{"map":"M","pos":[1,2,3]}"#] {
            assert_eq!(parse(&ootrr_core::json::parse(b).unwrap()).err().map(|f| f.status), Some(400), "{b}");
        }
    }

    #[test]
    fn a_room_question_is_read_and_a_bad_one_refused() {
        let ok: Json = ootrr_core::json::parse(r#"{"map":"KokiriForest_Child","points":[[1,2.5,-3],[0,0,0]]}"#).unwrap();
        let (v, p): (String, Vec<[f64; 3]>) = parse_room(&ok).unwrap();
        assert_eq!((v.as_str(), p), ("KokiriForest_Child", vec![[1.0, 2.5, -3.0], [0.0, 0.0, 0.0]]));
        for b in [r#"{"map":"M","points":[]}"#, r#"{"map":"M"}"#, r#"{"map":"M","points":[[1,2]]}"#, r#"{"map":"M","points":[[1,2,1e9]]}"#, r#"{"points":[[1,2,3]]}"#] {
            assert_eq!(parse_room(&ootrr_core::json::parse(b).unwrap()).err().map(|f| f.status), Some(400), "{b}");
        }
    }

    #[test]
    fn the_base_and_age_come_from_the_variant() {
        for (v, b, a) in [("KokiriForest_Child", "KokiriForest", "child"), ("HyruleField_Adult_Alternative", "HyruleField", "adult"), ("BottomOfTheWell", "BottomOfTheWell", "both")] {
            assert_eq!((base_of(v), age_of(v)), (b, a));
        }
    }

    #[test]
    fn the_kind_limit_is_the_randomizers_and_counts_the_age_and_both() {
        let mut rows: Vec<Json> = many(MK, "child");
        assert!(crowd(&rows, "M", "child", "New").is_err());
        assert!(crowd(&rows, "M", "child", "K3").is_ok());
        assert!(crowd(&rows, "M", "adult", "New").is_ok());
        assert!(crowd(&rows, "M", "both", "New").is_err());
        rows.push(row("Z", "both"));
        assert!(crowd(&rows, "M", "adult", "New").is_ok());
        assert!(crowd(&rows, "M", "child", "Z").is_ok());
        let e: Fail = crowd(&rows, "M", "child", "New").unwrap_err();
        assert!(
            e.status == 409
                && e.msg.contains(&format!("at most {MK}"))
                && e.msg.contains(&format!("{} kinds", MK + 1))
                && e.msg.contains("M (child)"),
            "{}",
            e.msg
        );
        let mut over: Vec<Json> = many(MK + 2, "adult");
        over.push(row("Enemy_Keese", "adult"));
        assert!(crowd(&over, "M", "adult", "Enemy_Keese").is_ok());
        assert!(crowd(&over, "M", "adult", "New").is_err());
        let fifteen: Vec<Json> = many(MK - 1, "adult");
        assert!(crowd(&fifteen, "M", "adult", "New").is_ok());
        assert!(crowd(&fifteen, "M", "adult", "Enemy_Gohma_Egg").is_err());
    }

    #[test]
    fn the_record_has_the_fields_the_generator_writes_and_a_hand_origin() {
        let c: Click = Click { variant: "KokiriForest_Child".into(), kind: "Enemy_Keese".into(), at: [9.0, 9.0, 9.0], normal: None, turn: None };
        let spot: Json = spot_for(kind_of("Enemy_Keese").unwrap(), [1.0, 2.0, -3.25], None).unwrap();
        let p: Put = Put { at: [1.00049, 2.0, -3.25], rot_y: 0.0 };
        let r: Json = record(&c, &p, "KokiriForest", "child", spot, Some(3));
        let keys: Vec<&str> = match &r {
            Json::Obj(m) => m.iter().map(|e| e.0.as_str()).collect(),
            _ => Vec::new(),
        };
        assert_eq!(
            keys,
            ["hash", "source", "origin", "setting", "shuffle", "map", "room", "age", "kind", "scale", "scope", "pos", "rot_y", "spot", "drop", "can_be_swapped", "always"]
        );
        assert_eq!(r.get("origin").and_then(Json::as_str), Some("hand"));
        assert_eq!(r.get("always"), Some(&Json::Bool(false)));
        assert_eq!(r.get("rot_y"), Some(&Json::Num(0.0)));
        assert_eq!(r.get("room"), Some(&Json::Int(3)));
        assert_eq!(r.get("pos"), Some(&Json::Arr(vec![Json::Num(1.0), Json::Num(2.0), Json::Num(-3.25)])));
        assert_eq!(record(&c, &p, "M", "child", Json::Null, None).get("room"), Some(&Json::Null));
        let turned: Put = Put { at: [0.0; 3], rot_y: -1.234_56 };
        assert_eq!(record(&c, &turned, "M", "child", Json::Null, None).get("rot_y"), Some(&Json::Num(-1.235)));
    }

    #[test]
    fn a_drag_turns_every_kind_but_a_wall_kind_and_a_bad_angle_is_refused() {
        let p: Put = Put { at: [1.0, 2.0, 3.0], rot_y: 0.5 };
        for r in [Rule::Floor, Rule::Flier, Rule::Water, Rule::Ceiling] {
            assert_eq!(aim(r, p, Some(-1.25)).rot_y, -1.25);
            assert_eq!(aim(r, p, None), p);
        }
        assert_eq!(aim(Rule::Wall, p, Some(-1.25)), p);
        let mk = |t: &str| parse(&ootrr_core::json::parse(&format!(r#"{{"map":"M","kind":"K","pos":[1,2,3]{t}}}"#)).unwrap());
        assert_eq!(mk("").unwrap().turn, None);
        assert_eq!(mk(r#","rot_y":null"#).unwrap().turn, None);
        assert!((mk(r#","rot_y":4.0"#).unwrap().turn.unwrap() - (4.0 - std::f64::consts::TAU)).abs() < 1e-9);
        for b in [r#","rot_y":"x""#, r#","rot_y":9"#] {
            assert_eq!(mk(b).err().map(|f| f.status), Some(400), "{b}");
        }
    }

    #[test]
    fn a_click_normal_is_optional_made_one_long_and_a_bad_one_refused() {
        let none: Json = ootrr_core::json::parse(r#"{"map":"M","kind":"K","pos":[1,2,3]}"#).unwrap();
        assert_eq!(parse(&none).unwrap().normal, None);
        let null: Json = ootrr_core::json::parse(r#"{"map":"M","kind":"K","pos":[1,2,3],"normal":null}"#).unwrap();
        assert_eq!(parse(&null).unwrap().normal, None);
        let n: Json = ootrr_core::json::parse(r#"{"map":"M","kind":"K","pos":[1,2,3],"normal":[0,0,-2]}"#).unwrap();
        assert_eq!(parse(&n).unwrap().normal, Some([0.0, 0.0, -1.0]));
        for b in [r#"{"map":"M","kind":"K","pos":[1,2,3],"normal":[0,0]}"#, r#"{"map":"M","kind":"K","pos":[1,2,3],"normal":[0,0,0.01]}"#, r#"{"map":"M","kind":"K","pos":[1,2,3],"normal":"up"}"#] {
            assert_eq!(parse(&ootrr_core::json::parse(b).unwrap()).err().map(|f| f.status), Some(400), "{b}");
        }
    }

    #[test]
    fn only_a_kind_marked_placeable_is_taken() {
        let d: std::path::PathBuf = std::env::temp_dir().join(format!("em05_{}", std::process::id()));
        fs::create_dir_all(d.join("data")).unwrap();
        fs::write(d.join("data").join("enemy_kinds.json"), r#"{"A":{"can_be_placed":true},"B":{"can_be_placed":false}}"#).unwrap();
        assert!(placeable(&d, "A").is_ok());
        assert!(placeable(&d, "B").is_err() && placeable(&d, "C").is_err());
        fs::remove_dir_all(&d).unwrap();
    }
}
