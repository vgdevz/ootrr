use ootrr_core::enemy_rando::data::Kind;
use ootrr_core::difficulty::ground::Ground as Nav;
use ootrr_core::error::Res;
use ootrr_core::json::Json;
use ootrr_web::body;
use ootrr_web::error::{Fail, Hr};

use crate::attach::{self, Put};
use crate::land::Land;
use crate::library::Library;
use crate::place::{self, Click};

pub const REACH: f32 = 2.0;
const TURN: f64 = 360.0;
const DEGREES: f64 = 6.5;

pub struct Plan {
    pub from: String,
    pub to: String,
    pub base: String,
    pub age: &'static str,
    pub kind: String,
    pub at: [f64; 3],
    pub rot: f64,
    pub scale: Json,
}

pub fn other_variant(v: &str) -> Option<String> {
    if let Some(i) = v.find("_Child") {
        Some(format!("{}_Adult{}", &v[..i], &v[i + 6..]))
    } else {
        v.find("_Adult").map(|i| format!("{}_Child{}", &v[..i], &v[i + 6..]))
    }
}

pub fn radians(origin: &str, rot: f64) -> f64 {
    let r: f64 = if origin == "vanilla" || rot.abs() > DEGREES { (rot % TURN).to_radians() } else { rot };
    let mut v: f64 = r % (2.0 * std::f64::consts::PI);
    if v > std::f64::consts::PI {
        v -= 2.0 * std::f64::consts::PI;
    }
    if v <= -std::f64::consts::PI {
        v += 2.0 * std::f64::consts::PI;
    }
    (v * 1000.0).round() / 1000.0
}

pub fn plan(rows: &[Json], j: &Json) -> Hr<Plan> {
    let from: &str = body::text(j, "map")?;
    let id: &str = body::text(j, "id")?;
    let to: String = other_variant(from).ok_or_else(|| Fail::new(404, &format!("{from} has no other age: it is one map for both ages")))?;
    let r: &Json = rows.iter().find(|r| r.get("id").and_then(Json::as_str) == Some(id)).ok_or_else(|| Fail::new(404, &format!("no placement has id {id}")))?;
    let base: &str = place::base_of(from);
    let age: &str = place::age_of(&to);
    let own: &str = r.get("age").and_then(Json::as_str).unwrap_or("both");
    if r.get("map").and_then(Json::as_str) != Some(base) {
        return Err(Fail::bad(&format!("placement {id} is not on {base}")));
    }
    if own == "both" {
        return Err(Fail::new(409, "this enemy is already there in both ages"));
    }
    if own != place::age_of(from) {
        return Err(Fail::new(409, &format!("this enemy belongs to the {own} map, not to {from}")));
    }
    let list: &[Json] = r.get("pos").and_then(Json::as_arr).filter(|l| l.len() == 3).ok_or_else(|| Fail::bad("the placement has no position"))?;
    let mut at: [f64; 3] = [0.0; 3];
    for (i, v) in list.iter().enumerate() {
        at[i] = v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| Fail::bad("the placement has no position"))?;
    }
    let origin: &str = r.get("origin").and_then(Json::as_str).unwrap_or("");
    Ok(Plan {
        from: from.to_string(),
        to,
        base: base.to_string(),
        age,
        kind: body::text(r, "kind")?.to_string(),
        at,
        rot: radians(origin, r.get("rot_y").and_then(Json::as_f64).unwrap_or(0.0)),
        scale: r.get("scale").cloned().unwrap_or(Json::Null),
    })
}

pub fn settle(lib: &mut Library, p: &Plan, k: &Kind) -> Res<Result<Put, String>> {
    let mut land: Land = Land::of(lib, &p.to)?;
    if attach::needs_solid(k) {
        land.near(lib, p.at[0], p.at[2]);
    }
    let nav: Option<&Nav> = land.nav.as_ref();
    let floor = |a: [f64; 3], up: f64, down: f64| nav.and_then(|n| n.floor_near(a[0] as f32, a[1] as f32, a[2] as f32, up as f32, down as f32)).map(|f| f.0 as f64);
    Ok(attach::again(k, &land.solid, p.at, p.rot, REACH as f64, &floor))
}

pub fn no_variant(p: &Plan) -> Fail {
    Fail::new(404, &format!("{} has no {} variant", p.base, p.age))
}

pub fn refused(p: &Plan, why: &str) -> Fail {
    Fail::new(409, &format!("{} can't go on {}: {why}", p.kind, p.to))
}

pub fn finish(p: &Plan, put: &Put, spot: Json, room: Option<i32>) -> Json {
    let c: Click = Click { variant: p.to.clone(), kind: p.kind.clone(), at: put.at, normal: None, turn: None };
    let mut rec: Json = place::record(&c, put, &p.base, p.age, spot, room);
    rec.put("scale", p.scale.clone());
    Json::obj().with("record", rec).with("map", p.to.as_str().into()).with("from", p.from.as_str().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<Json> {
        let t: &str = r#"[{"id":"a","map":"KokiriForest","age":"child","kind":"Enemy_Keese","origin":"vanilla","pos":[1,2,3],"rot_y":90.0,"scale":null},
        {"id":"b","map":"KokiriForest","age":"both","kind":"Enemy_Keese","origin":"hand","pos":[1,2,3],"rot_y":1.0},
        {"id":"c","map":"KokiriForest","age":"adult","kind":"Enemy_Keese","origin":"hand","pos":[1,2,3],"rot_y":-1.5}]"#;
        ootrr_core::json::parse(t).unwrap().as_arr().unwrap().to_vec()
    }

    fn ask(map: &str, id: &str) -> Hr<Plan> {
        plan(&rows(), &ootrr_core::json::parse(&format!(r#"{{"map":"{map}","id":"{id}"}}"#)).unwrap())
    }

    #[test]
    fn the_other_age_swaps_the_suffix_and_keeps_the_rest() {
        assert_eq!(other_variant("KokiriForest_Child").as_deref(), Some("KokiriForest_Adult"));
        assert_eq!(other_variant("HyruleField_Adult_Alternative").as_deref(), Some("HyruleField_Child_Alternative"));
        assert_eq!(other_variant("DodongoCavern"), None);
    }

    #[test]
    fn a_vanilla_facing_in_degrees_becomes_radians_and_a_hand_one_stays() {
        assert_eq!(radians("vanilla", 90.0), 1.571);
        assert_eq!(radians("vanilla", 270.0), -1.571);
        assert_eq!(radians("special", 340.0), -0.349);
        assert_eq!(radians("hand", 1.234), 1.234);
        assert_eq!(radians("generated", -3.0), -3.0);
    }

    #[test]
    fn a_copy_is_planned_for_the_other_age_with_the_same_spot_kind_and_facing() {
        let p: Plan = ask("KokiriForest_Child", "a").unwrap();
        assert_eq!((p.to.as_str(), p.base.as_str(), p.age, p.kind.as_str(), p.at, p.rot), ("KokiriForest_Adult", "KokiriForest", "adult", "Enemy_Keese", [1.0, 2.0, 3.0], 1.571));
        let q: Plan = ask("KokiriForest_Adult", "c").unwrap();
        assert_eq!((q.to.as_str(), q.age, q.rot), ("KokiriForest_Child", "child", -1.5));
    }

    #[test]
    fn the_refusals_say_why() {
        assert_eq!(ask("DodongoCavern", "a").err().map(|f| f.status), Some(404));
        assert_eq!(ask("KokiriForest_Child", "zz").err().map(|f| f.status), Some(404));
        assert_eq!(ask("KokiriForest_Child", "b").err().map(|f| f.status), Some(409));
        assert_eq!(ask("KokiriForest_Adult", "a").err().map(|f| f.status), Some(409));
        assert_eq!(ask("Market_Child", "a").err().map(|f| f.status), Some(400));
    }

    #[test]
    fn a_flier_copied_to_the_other_age_floats_over_that_maps_ground_and_keeps_its_facing() {
        let p: Plan = ask("KokiriForest_Child", "a").unwrap();
        let k: &Kind = place::kind_of(&p.kind).unwrap();
        let s: crate::solid::Solid = crate::solid::Solid::default();
        let ground = |y: f64| move |a: [f64; 3], up: f64, down: f64| (y <= a[1] + up && a[1] - y <= down).then_some(y);
        let old = ground(-1.0);
        assert!(old(p.at, REACH as f64, REACH as f64).is_none(), "the old snap found no floor 3 units under a flier");
        let put: Put = attach::again(k, &s, p.at, p.rot, REACH as f64, &ground(-1.0)).unwrap();
        let r: Json = finish(&p, &put, Json::Null, Some(4));
        let rec: &Json = r.get("record").unwrap();
        assert_eq!(rec.get("pos"), Some(&Json::Arr(vec![Json::Num(1.0), Json::Num(2.0), Json::Num(3.0)])));
        assert_eq!(rec.get("rot_y"), Some(&Json::Num(1.571)));
        assert_eq!((rec.get("age").and_then(Json::as_str), rec.get("room")), (Some("adult"), Some(&Json::Int(4))));
        assert_eq!(r.get("map").and_then(Json::as_str), Some("KokiriForest_Adult"));
        let lower: Put = attach::again(k, &s, p.at, p.rot, REACH as f64, &ground(-2.5)).unwrap();
        assert_eq!(lower.at, [1.0, 0.5, 3.0]);
        let e: String = attach::again(k, &s, p.at, p.rot, REACH as f64, &ground(-9.0)).unwrap_err();
        let f: Fail = refused(&p, &e);
        assert!(f.status == 409 && f.msg.starts_with("Enemy_Keese can't go on KokiriForest_Adult: no ground there"), "{}", f.msg);
    }
}
