use ootrr_core::enemy_rando::data::{Anchor, Kind, Movement};
use ootrr_core::enemy_rando::write::MOUNT_FLAT;
use ootrr_web::error::{Fail, Hr};

use crate::mat::V3;
use crate::solid::{Hit, Solid};

pub const FLY_UP: f64 = 3.0;
const SKY: V3 = [0.0, 1.0, 0.0];
pub const WATER_UP: f64 = 1.0;
pub const CEILING_REACH: f64 = 60.0;
const LIFT: f64 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    Floor,
    Wall,
    Ceiling,
    Flier,
    Water,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Put {
    pub at: V3,
    pub rot_y: f64,
}

pub fn clings_to_wall(k: &Kind) -> bool {
    k.anchors.contains(&Anchor::Wall)
}

pub fn wall_only(k: &Kind) -> bool {
    !k.anchors.is_empty() && k.anchors.iter().all(|a| *a == Anchor::Wall)
}

pub fn ceiling_only(k: &Kind) -> bool {
    !k.anchors.is_empty() && k.anchors.iter().all(|a| *a == Anchor::Ceiling)
}

pub fn flier(k: &Kind) -> bool {
    k.movement == Some(Movement::Flies) || k.anchors.contains(&Anchor::Air)
}

pub fn water(k: &Kind) -> bool {
    k.anchors.iter().any(|a| matches!(a, Anchor::WaterSurface | Anchor::Underwater))
}

pub fn on_wall(n: Option<V3>) -> bool {
    n.is_some_and(|v| v[1].abs() <= MOUNT_FLAT as f64 && v[0].hypot(v[2]) > 1e-6)
}

pub fn on_ceiling(n: Option<V3>) -> bool {
    n.is_some_and(|v| v[1] < -(MOUNT_FLAT as f64))
}

pub fn rule(k: &Kind, n: Option<V3>) -> Hr<Rule> {
    if clings_to_wall(k) && on_wall(n) {
        return Ok(Rule::Wall);
    }
    if wall_only(k) {
        return Err(Fail::new(409, &format!("{} clings to walls only: click a wall (the clicked face must be steeper than 60 degrees)", k.id)));
    }
    if ceiling_only(k) {
        return Ok(Rule::Ceiling);
    }
    if water(k) {
        return Ok(Rule::Water);
    }
    if flier(k) {
        return Ok(Rule::Flier);
    }
    Ok(Rule::Floor)
}

pub fn casts_up(r: Rule, n: Option<V3>) -> bool {
    r == Rule::Ceiling && !on_ceiling(n)
}

pub fn yaw_out(n: V3) -> f64 {
    n[0].atan2(n[2])
}

pub fn headroom(k: &Kind) -> f64 {
    k.needs.and_then(|n| n.headroom).unwrap_or(0.0)
}

pub fn roof(s: &Solid, at: V3, need: f64) -> Result<V3, String> {
    if let Some(why) = s.gap(at[0], at[2], 0.0) {
        return Err(format!("no ceiling can be looked for above that click: {why}"));
    }
    let mut y: f64 = at[1] + LIFT;
    while let Some(h) = s.ray([at[0], y, at[2]], [0.0, 1.0, 0.0], at[1] + CEILING_REACH - y, &[]) {
        if h.normal[1] < 0.0 {
            let up: f64 = h.at[1] - at[1];
            if up + 1e-6 < need {
                return Err(format!("the ceiling above that click is only {:.2} units up, and this kind needs {need} units of headroom", up));
            }
            return Ok(h.at);
        }
        y = h.at[1] + LIFT;
    }
    Err(format!("there is no ceiling within {CEILING_REACH} units above that click, and this kind hangs from a ceiling only"))
}

pub fn put(r: Rule, at: V3, n: Option<V3>, up: Option<Result<V3, String>>) -> Result<Put, String> {
    let lift = |d: f64| Put { at: [at[0], at[1] + d, at[2]], rot_y: 0.0 };
    match r {
        Rule::Floor => Ok(lift(0.0)),
        Rule::Flier => Ok(lift(FLY_UP)),
        Rule::Water => Ok(lift(WATER_UP)),
        Rule::Wall => match n {
            Some(v) if on_wall(n) => Ok(Put { at, rot_y: yaw_out(v) }),
            _ => Err("a wall kind needs a click on a wall".to_string()),
        },
        Rule::Ceiling if !casts_up(r, n) => Ok(lift(0.0)),
        Rule::Ceiling => up.unwrap_or_else(|| Err("the ceiling above the click was not looked for".to_string())).map(|c| Put { at: c, rot_y: 0.0 }),
    }
}

pub fn rest(r: Rule, at: V3) -> V3 {
    let d: f64 = match r {
        Rule::Flier => FLY_UP,
        Rule::Water => WATER_UP,
        _ => 0.0,
    };
    [at[0], at[1] - d, at[2]]
}

pub fn needs_solid(k: &Kind) -> bool {
    clings_to_wall(k) || ceiling_only(k)
}

pub fn wall_near(s: &Solid, at: V3, rot_y: f64, reach: f64) -> Result<Put, String> {
    if let Some(why) = s.gap(at[0], at[2], reach) {
        return Err(format!("no wall can be looked for at this spot: {why}"));
    }
    let out: V3 = [rot_y.sin(), 0.0, rot_y.cos()];
    let from: V3 = [at[0] + out[0] * reach, at[1], at[2] + out[2] * reach];
    let none: String = format!("there is no wall within {reach} units of this spot facing the same way");
    let h: Hit = s.ray(from, [-out[0], 0.0, -out[2]], 2.0 * reach, &[]).ok_or_else(|| none.clone())?;
    let n: V3 = if h.normal[0] * out[0] + h.normal[2] * out[2] < 0.0 { h.normal.map(|v| -v) } else { h.normal };
    put(Rule::Wall, h.at, Some(n), None).map_err(|_| none)
}

pub fn again(k: &Kind, s: &Solid, at: V3, rot_y: f64, reach: f64, floor: &dyn Fn(V3, f64, f64) -> Option<f64>) -> Result<Put, String> {
    if clings_to_wall(k) {
        match wall_near(s, at, rot_y, reach) {
            Ok(p) => return Ok(p),
            Err(e) if wall_only(k) => return Err(e),
            Err(_) => {}
        }
    }
    let r: Rule = rule(k, None).map_err(|f| f.msg)?;
    if r == Rule::Ceiling {
        let g: f64 = floor(at, 0.0, CEILING_REACH).ok_or_else(|| format!("there is no ground within {CEILING_REACH} units under this spot to look up from"))?;
        let c: V3 = roof(s, [at[0], g, at[2]], headroom(k))?;
        if (c[1] - at[1]).abs() > reach {
            return Err(format!("the ceiling there is {:.2} units from this one's height, more than {reach}", c[1] - at[1]));
        }
        return Ok(Put { at: c, rot_y });
    }
    let g: V3 = rest(r, at);
    let y: f64 = floor(g, reach, reach).ok_or_else(|| match at[1] - g[1] {
        d if d > 0.0 => format!("no ground there: no floor within {reach} units of the ground {d} units under this spot"),
        _ => format!("no ground there: no floor within {reach} units of this spot"),
    })?;
    put(r, [g[0], y, g[2]], Some(SKY), None).map(|p| Put { rot_y, ..p })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::YES;
    use ootrr_core::enemy_rando::data as ed;

    fn base() -> Kind {
        ed::data().unwrap().kind("Enemy_Stalfos").unwrap().clone()
    }

    fn made(anchors: &[Anchor], m: Option<Movement>) -> Kind {
        Kind { id: "Test_Kind".into(), anchors: anchors.to_vec(), movement: m, ..base() }
    }

    const UP: V3 = [0.0, 1.0, 0.0];
    const DOWN: V3 = [0.0, -1.0, 0.0];
    const EAST: V3 = [1.0, 0.0, 0.0];

    fn near(a: V3, b: V3) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
    }

    #[test]
    fn a_wall_kind_clicked_on_a_wall_stands_at_the_click_facing_out_of_it() {
        let k: Kind = made(&[Anchor::Wall], Some(Movement::Hangs));
        assert_eq!(rule(&k, Some(EAST)).unwrap(), Rule::Wall);
        let p: Put = put(Rule::Wall, [1.0, 2.0, 3.0], Some(EAST), None).unwrap();
        assert!(near(p.at, [1.0, 2.0, 3.0]));
        assert!((p.rot_y - std::f64::consts::FRAC_PI_2).abs() < 1e-9, "{}", p.rot_y);
        let n: V3 = [0.0, 0.2, -0.98];
        assert!((put(Rule::Wall, [0.0; 3], Some(n), None).unwrap().rot_y.abs() - std::f64::consts::PI).abs() < 1e-9);
        let s: f64 = std::f64::consts::FRAC_1_SQRT_2;
        assert!((yaw_out([-s, 0.0, s]) + std::f64::consts::FRAC_PI_4).abs() < 1e-9);
    }

    #[test]
    fn a_wall_only_kind_clicked_off_a_wall_is_refused_and_a_fly_and_wall_kind_flies() {
        let w: Kind = made(&[Anchor::Wall], Some(Movement::Hangs));
        for n in [None, Some(UP), Some(DOWN), Some([0.0, 0.6, 0.8])] {
            let e: Fail = rule(&w, n).unwrap_err();
            assert!(e.status == 409 && e.msg.contains("click a wall"), "{}", e.msg);
        }
        let fw: Kind = made(&[Anchor::Air, Anchor::Wall], Some(Movement::Flies));
        assert_eq!(rule(&fw, Some(EAST)).unwrap(), Rule::Wall);
        assert_eq!(rule(&fw, Some(UP)).unwrap(), Rule::Flier);
        assert_eq!(rule(&fw, None).unwrap(), Rule::Flier);
        assert!(put(Rule::Wall, [0.0; 3], Some(UP), None).is_err());
    }

    #[test]
    fn a_ceiling_only_kind_goes_up_to_the_ceiling_or_is_refused() {
        let k: Kind = made(&[Anchor::Ceiling], Some(Movement::Hangs));
        assert_eq!(rule(&k, Some(UP)).unwrap(), Rule::Ceiling);
        assert_eq!(rule(&made(&[Anchor::Ceiling, Anchor::Floor], Some(Movement::Hangs)), Some(UP)).unwrap(), Rule::Floor);
        assert!(casts_up(Rule::Ceiling, Some(UP)) && casts_up(Rule::Ceiling, None) && !casts_up(Rule::Ceiling, Some(DOWN)) && !casts_up(Rule::Flier, Some(UP)));
        let mut s: Solid = Solid::default();
        s.put([[-5.0, 7.0, -5.0], [5.0, 7.0, -5.0], [0.0, 7.0, 5.0]], YES, 1);
        s.put([[-5.0, 0.0, -5.0], [0.0, 0.0, 5.0], [5.0, 0.0, -5.0]], YES, 2);
        s.put([[-5.0, 1.0, -5.0], [0.0, 1.0, 5.0], [5.0, 1.0, -5.0]], YES, 3);
        assert!(s.tri(0).1[1] < 0.0 && s.tri(2).1[1] > 0.0);
        let got: Result<V3, String> = roof(&s, [0.0, 0.0, 0.0], 3.1);
        assert!(near(got.clone().unwrap(), [0.0, 7.0, 0.0]), "{got:?}");
        assert!(near(put(Rule::Ceiling, [0.0; 3], Some(UP), Some(got)).unwrap().at, [0.0, 7.0, 0.0]));
        let low: String = roof(&s, [0.0, 0.0, 0.0], 7.5).unwrap_err();
        assert!(low.contains("only 7.00 units up") && low.contains("needs 7.5"), "{low}");
        let none: String = roof(&s, [20.0, 0.0, 20.0], 0.0).unwrap_err();
        assert!(none.contains("no ceiling within 60"), "{none}");
        assert_eq!(put(Rule::Ceiling, [20.0, 0.0, 20.0], Some(UP), Some(Err(none.clone()))).unwrap_err(), none);
        assert!(roof(&s, [0.0, -61.0, 0.0], 0.0).unwrap_err().contains("no ceiling"));
        assert!(roof(&s, [0.0, 7.5, 0.0], 0.0).unwrap_err().contains("no ceiling"));
        assert!(near(put(Rule::Ceiling, [1.0, 7.0, 2.0], Some(DOWN), None).unwrap().at, [1.0, 7.0, 2.0]));
        assert_eq!(Some(headroom(&k)), base().needs.and_then(|n| n.headroom));
        assert_eq!(headroom(&Kind { needs: None, ..k.clone() }), 0.0);
        let mut lost: Solid = Solid::default();
        lost.lost.push(None);
        assert!(roof(&lost, [0.0; 3], 0.0).unwrap_err().contains("can't be read"));
    }

    #[test]
    fn a_flier_is_three_units_above_the_click() {
        for k in [made(&[Anchor::Air], Some(Movement::Flies)), made(&[Anchor::Air], None), made(&[Anchor::Floor], Some(Movement::Flies)), made(&[Anchor::Floor, Anchor::Air], Some(Movement::Hangs))] {
            assert_eq!(rule(&k, Some(UP)).unwrap(), Rule::Flier, "{:?} {:?}", k.anchors, k.movement);
        }
        let p: Put = put(Rule::Flier, [1.0, 2.0, 3.0], Some(UP), None).unwrap();
        assert!(near(p.at, [1.0, 5.0, 3.0]) && p.rot_y == 0.0);
    }

    #[test]
    fn a_water_kind_is_one_unit_above_the_clicked_ground() {
        for k in [made(&[Anchor::WaterSurface], Some(Movement::Swims)), made(&[Anchor::Underwater], None), made(&[Anchor::Underwater], Some(Movement::Flies)), made(&[Anchor::Floor, Anchor::WaterSurface], Some(Movement::Hops))] {
            assert_eq!(rule(&k, Some(UP)).unwrap(), Rule::Water, "{:?} {:?}", k.anchors, k.movement);
        }
        assert!(near(put(Rule::Water, [1.0, 2.0, 3.0], Some(UP), None).unwrap().at, [1.0, 3.0, 3.0]));
    }

    #[test]
    fn a_floor_kind_stays_on_the_click_whatever_it_clicked() {
        for k in [made(&[Anchor::Floor], Some(Movement::Walks)), made(&[Anchor::Floor, Anchor::Sand], Some(Movement::Burrows)), made(&[], None)] {
            for n in [None, Some(UP), Some(EAST)] {
                assert_eq!(rule(&k, n).unwrap(), Rule::Floor);
            }
        }
        assert!(near(put(Rule::Floor, [1.0, 2.0, 3.0], Some(EAST), None).unwrap().at, [1.0, 2.0, 3.0]));
    }

    #[test]
    fn every_placeable_kind_in_the_data_gets_a_rule_from_its_anchors_and_movement() {
        let d: &ed::Data = ed::data().unwrap();
        let mut seen: Vec<(String, Rule)> = Vec::new();
        for k in d.placeable() {
            let r: Rule = rule(k, Some(EAST)).or_else(|_| rule(k, Some(UP))).unwrap();
            let want: Rule = if k.anchors.contains(&Anchor::Wall) {
                Rule::Wall
            } else if ceiling_only(k) {
                Rule::Ceiling
            } else if k.anchors.iter().any(|a| matches!(a, Anchor::WaterSurface | Anchor::Underwater)) {
                Rule::Water
            } else if k.movement == Some(Movement::Flies) || k.anchors.contains(&Anchor::Air) {
                Rule::Flier
            } else {
                Rule::Floor
            };
            assert_eq!(r, want, "{}", k.id);
            seen.push((k.id.clone(), r));
        }
        for r in [Rule::Floor, Rule::Wall, Rule::Ceiling, Rule::Flier, Rule::Water] {
            let n: usize = seen.iter().filter(|s| s.1 == r).count();
            println!("{r:?}: {n} placeable kinds");
            assert!(n > 0, "no placeable kind takes {r:?}");
        }
    }

    fn at_y(y: f64) -> impl Fn(V3, f64, f64) -> Option<f64> {
        move |a: V3, up: f64, down: f64| (y <= a[1] + up && a[1] - y <= down).then_some(y)
    }

    fn room() -> Solid {
        let mut s: Solid = Solid::default();
        s.put([[-5.0, 7.0, -5.0], [5.0, 7.0, -5.0], [0.0, 7.0, 5.0]], YES, 1);
        s.put([[-5.0, -5.0, 2.0], [0.0, 10.0, 2.0], [5.0, -5.0, 2.0]], YES, 2);
        s
    }

    #[test]
    fn a_copy_to_the_other_age_floats_a_flier_and_a_water_kind_over_that_maps_ground() {
        let s: Solid = Solid::default();
        let fl: Kind = made(&[Anchor::Air], Some(Movement::Flies));
        assert!(at_y(0.0)(rest(Rule::Flier, [1.0, 3.0, 2.0]), 2.0, 2.0).is_some() && at_y(0.0)([1.0, 3.0, 2.0], 2.0, 2.0).is_none());
        let p: Put = again(&fl, &s, [1.0, 3.0, 2.0], 0.5, 2.0, &at_y(0.0)).unwrap();
        assert!(near(p.at, [1.0, 3.0, 2.0]) && p.rot_y == 0.5, "{p:?}");
        assert!(near(again(&fl, &s, [1.0, 3.0, 2.0], 0.5, 2.0, &at_y(-1.5)).unwrap().at, [1.0, 1.5, 2.0]));
        let e: String = again(&fl, &s, [1.0, 3.0, 2.0], 0.0, 2.0, &at_y(-5.0)).unwrap_err();
        assert!(e.contains("no ground there") && e.contains("3 units under"), "{e}");
        let wa: Kind = made(&[Anchor::Underwater], None);
        assert!(near(again(&wa, &s, [1.0, 1.0, 2.0], 0.0, 2.0, &at_y(0.5)).unwrap().at, [1.0, 1.5, 2.0]));
        let fk: Kind = made(&[Anchor::Floor], Some(Movement::Walks));
        assert!(near(again(&fk, &s, [1.0, 0.5, 2.0], -1.0, 2.0, &at_y(0.0)).unwrap().at, [1.0, 0.0, 2.0]));
        assert!(again(&fk, &s, [1.0, 0.5, 2.0], -1.0, 2.0, &at_y(-3.0)).unwrap_err().contains("within 2 units of this spot"));
    }

    #[test]
    fn a_copy_of_a_wall_or_ceiling_kind_needs_that_wall_or_ceiling_on_the_other_map() {
        let s: Solid = room();
        let w: Kind = made(&[Anchor::Wall], Some(Movement::Hangs));
        let p: Put = again(&w, &s, [0.0, 1.0, 2.0], 0.0, 2.0, &at_y(0.0)).unwrap();
        assert!(near(p.at, [0.0, 1.0, 2.0]) && p.rot_y.abs() < 1e-9, "{p:?}");
        let q: Put = again(&w, &s, [0.5, 1.0, 1.0], 0.0, 2.0, &at_y(0.0)).unwrap();
        assert!(near(q.at, [0.5, 1.0, 2.0]) && q.rot_y.abs() < 1e-9, "{q:?}");
        let back: Put = again(&w, &s, [0.0, 1.0, 3.0], std::f64::consts::PI, 2.0, &at_y(0.0)).unwrap();
        assert!(near(back.at, [0.0, 1.0, 2.0]) && (back.rot_y.abs() - std::f64::consts::PI).abs() < 1e-9, "{back:?}");
        assert!(again(&w, &s, [0.0, 1.0, 5.0], 0.0, 2.0, &at_y(0.0)).unwrap_err().contains("no wall within 2"));
        assert!(again(&w, &s, [0.0, 1.0, 2.0], std::f64::consts::FRAC_PI_2, 2.0, &at_y(0.0)).is_err());
        let fw: Kind = made(&[Anchor::Air, Anchor::Wall], Some(Movement::Flies));
        assert!(near(again(&fw, &s, [0.0, 3.0, 9.0], 0.0, 2.0, &at_y(0.0)).unwrap().at, [0.0, 3.0, 9.0]));
        let c: Kind = Kind { needs: Some(ed::Space { clear_radius: None, headroom: Some(3.1) }), ..made(&[Anchor::Ceiling], Some(Movement::Hangs)) };
        let up: Put = again(&c, &s, [0.0, 7.0, 0.0], 1.0, 2.0, &at_y(0.0)).unwrap();
        assert!(near(up.at, [0.0, 7.0, 0.0]) && up.rot_y == 1.0, "{up:?}");
        assert!(near(again(&c, &s, [0.0, 8.5, 0.0], 1.0, 2.0, &at_y(0.0)).unwrap().at, [0.0, 7.0, 0.0]));
        assert!(again(&c, &s, [0.0, 9.5, 0.0], 1.0, 2.0, &at_y(0.0)).unwrap_err().contains("more than 2"));
        assert!(again(&c, &s, [0.0, 7.0, 0.0], 1.0, 2.0, &at_y(5.0)).unwrap_err().contains("headroom"));
        assert!(again(&c, &s, [0.0, 7.0, 0.0], 1.0, 2.0, &at_y(-80.0)).unwrap_err().contains("no ground within 60"));
        assert!(again(&c, &s, [20.0, 7.0, 20.0], 1.0, 2.0, &at_y(0.0)).unwrap_err().contains("no ceiling within 60"));
        assert!(needs_solid(&w) && needs_solid(&c) && needs_solid(&fw) && !needs_solid(&made(&[Anchor::Air], Some(Movement::Flies))));
    }
}
