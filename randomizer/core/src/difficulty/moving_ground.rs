use std::collections::BTreeMap as Tree;

use crate::difficulty::ground::{height, inside};
use crate::error::{Error as E, Res};
use crate::json::Json as J;

pub const GROW: f32 = 1.0;
pub const FLOOR_UP: f32 = 0.5;
pub const FLOOR_DOWN: f32 = 1.0;
pub const ON_FLOOR: &str = "the floor under it moves or is switched";
pub const IN_BOX: &str = "it is inside, or within 1 m of, something whose collision moves";

pub type Tri = [[f32; 3]; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bx {
    pub lo: [f32; 3],
    pub hi: [f32; 3],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Movers {
    pub floors: Vec<Tri>,
    pub boxes: Vec<Bx>,
    pub owners: Vec<(u64, String)>,
}

impl Bx {
    pub fn holds(&self, p: [f32; 3], grow: f32) -> bool {
        (0..3).all(|i| p[i] >= self.lo[i] - grow && p[i] <= self.hi[i] + grow)
    }

    pub fn take(&mut self, p: [f32; 3]) {
        for i in 0..3 {
            self.lo[i] = self.lo[i].min(p[i]);
            self.hi[i] = self.hi[i].max(p[i]);
        }
    }
}

fn under(t: &Tri, x: f32, z: f32) -> bool {
    let lo: [f32; 2] = [t.iter().map(|v| v[0]).fold(f32::MAX, f32::min), t.iter().map(|v| v[2]).fold(f32::MAX, f32::min)];
    let hi: [f32; 2] = [t.iter().map(|v| v[0]).fold(f32::MIN, f32::max), t.iter().map(|v| v[2]).fold(f32::MIN, f32::max)];
    x >= lo[0] && x <= hi[0] && z >= lo[1] && z <= hi[1] && inside(&t[..], x, z)
}

pub fn moving_surface(m: &Movers, at: [f32; 3], floor: f32) -> Option<&'static str> {
    let band = |y: f32| y >= floor - FLOOR_DOWN && y <= floor + FLOOR_UP;
    if m.floors.iter().any(|t| under(t, at[0], at[2]) && band(height(&t[..], at[0], at[2]))) {
        return Some(ON_FLOOR);
    }
    if m.boxes.iter().any(|b| b.holds(at, GROW)) {
        return Some(IN_BOX);
    }
    None
}

fn r3(x: f32) -> J {
    J::Num((x as f64 * 1000.0).round() / 1000.0)
}

fn nums(j: &J, n: usize, what: &str) -> Res<Vec<f32>> {
    let a: &[J] = j.as_arr().filter(|a| a.len() == n).ok_or_else(|| E::Msg(format!("moving surfaces: a {what} is not a list of {n} numbers")))?;
    a.iter().map(|v| v.as_f64().map(|x| x as f32).ok_or_else(|| E::Msg(format!("moving surfaces: a {what} holds something that is not a number")))).collect()
}

impl Movers {
    pub fn to_json(&self) -> J {
        let floors: Vec<J> = self.floors.iter().map(|t| J::Arr(t.iter().flatten().map(|v| r3(*v)).collect())).collect();
        let boxes: Vec<J> = self.boxes.iter().map(|b| J::Arr(b.lo.iter().chain(b.hi.iter()).map(|v| r3(*v)).collect())).collect();
        let owners: Vec<J> = self.owners.iter().map(|(h, a)| J::obj().with("hash", J::Str(h.to_string())).with("actor", J::Str(a.clone()))).collect();
        J::obj().with("floors", J::Arr(floors)).with("boxes", J::Arr(boxes)).with("owners", J::Arr(owners))
    }

    pub fn from_json(j: &J) -> Res<Movers> {
        let list = |k: &str| -> Res<&[J]> { j.get(k).and_then(J::as_arr).ok_or_else(|| E::Msg(format!("moving surfaces: no list {k}"))) };
        let mut m: Movers = Movers::default();
        for f in list("floors")? {
            let v: Vec<f32> = nums(f, 9, "floor")?;
            m.floors.push([[v[0], v[1], v[2]], [v[3], v[4], v[5]], [v[6], v[7], v[8]]]);
        }
        for b in list("boxes")? {
            let v: Vec<f32> = nums(b, 6, "box")?;
            m.boxes.push(Bx { lo: [v[0], v[1], v[2]], hi: [v[3], v[4], v[5]] });
        }
        for o in j.get("owners").and_then(J::as_arr).unwrap_or(&[]) {
            let h: u64 = o.get("hash").and_then(J::as_str).and_then(|s| s.parse::<u64>().ok()).ok_or_else(|| E::Msg("moving surfaces: an owner has no hash".to_string()))?;
            m.owners.push((h, o.get("actor").and_then(J::as_str).unwrap_or("").to_string()));
        }
        if !m.owners.is_empty() && m.owners.len() != m.boxes.len() {
            return Err(E::Msg(format!("moving surfaces: {} owners for {} boxes", m.owners.len(), m.boxes.len())));
        }
        Ok(m)
    }
}

pub fn read_all(j: &J) -> Res<Tree<String, Movers>> {
    let maps: &[(String, J)] = j.get("maps").and_then(J::as_obj).ok_or_else(|| E::Format("moving surfaces: no object maps"))?;
    maps.iter().map(|(k, v)| Movers::from_json(v).map(|m| (k.clone(), m))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lift() -> Movers {
        let floor: Vec<Tri> = vec![[[0.0, 5.0, 0.0], [10.0, 5.0, 0.0], [0.0, 5.0, 10.0]], [[10.0, 5.0, 0.0], [10.0, 5.0, 10.0], [0.0, 5.0, 10.0]]];
        Movers { floors: floor, ..Movers::default() }
    }

    fn jabu() -> Movers {
        Movers { boxes: vec![Bx { lo: [100.0, -5.0, 100.0], hi: [140.0, 20.0, 160.0] }], owners: vec![(u64::MAX - 7, "Obj_Jabu".to_string())], ..Movers::default() }
    }

    #[test]
    fn moving_surface_a_spot_on_a_moving_floor_is_refused() {
        let m: Movers = lift();
        assert_eq!(moving_surface(&m, [3.0, 5.0, 4.0], 5.0), Some(ON_FLOOR));
        assert_eq!(moving_surface(&m, [3.0, 8.0, 4.0], 5.0), Some(ON_FLOOR), "a flier over the lift, its floor the lift");
        assert_eq!(moving_surface(&m, [3.0, 1.0, 4.0], 1.0), None, "a spot on a still floor under the lift");
        assert_eq!(moving_surface(&m, [13.0, 5.0, 4.0], 5.0), None, "beside the lift");
    }

    #[test]
    fn moving_surface_a_spot_inside_the_grown_box_is_refused() {
        let m: Movers = jabu();
        assert_eq!(moving_surface(&m, [120.0, 0.0, 130.0], 0.0), Some(IN_BOX));
        assert_eq!(moving_surface(&m, [99.2, 0.0, 130.0], 0.0), Some(IN_BOX), "0.8 m outside the box, inside the grown one");
        assert_eq!(moving_surface(&m, [120.0, 20.9, 130.0], 20.9), Some(IN_BOX), "on top of it");
        assert!(IN_BOX.contains(&format!("within {GROW} m")), "the text names the grown margin");
    }

    #[test]
    fn moving_surface_a_spot_1_5_m_outside_the_box_is_kept() {
        let m: Movers = jabu();
        for p in [[98.5, 0.0, 130.0], [141.5, 0.0, 130.0], [120.0, 0.0, 161.5], [120.0, 21.5, 130.0], [120.0, -6.5, 130.0]] {
            assert_eq!(moving_surface(&m, p, p[1]), None, "{p:?}");
        }
    }

    #[test]
    fn moving_surface_data_reads_back_what_it_wrote_and_refuses_a_bad_row() {
        let m: Movers = Movers { floors: lift().floors, ..jabu() };
        let all: J = J::obj().with("maps", J::obj().with("ZoraFountain_Adult", m.to_json()));
        let back: Tree<String, Movers> = read_all(&crate::json::parse(&all.to_string()).unwrap()).unwrap();
        assert_eq!(back.get("ZoraFountain_Adult"), Some(&m));
        let bad: J = J::obj().with("floors", J::Arr(vec![J::Arr(vec![J::Num(1.0)])])).with("boxes", J::Arr(Vec::new()));
        assert!(Movers::from_json(&bad).is_err());
        let mut odd: J = m.to_json();
        odd.put("owners", J::Arr(Vec::new()));
        assert_eq!(Movers::from_json(&odd).unwrap().owners, Vec::new(), "a file from before owners were written still reads");
        odd.put("owners", J::Arr(vec![J::obj().with("hash", J::Str("1".into())), J::obj().with("hash", J::Str("2".into()))]));
        assert!(Movers::from_json(&odd).is_err());
        assert!(read_all(&J::obj()).is_err());
    }
}
