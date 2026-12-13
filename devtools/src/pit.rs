use std::collections::BTreeMap as BM;

use ootrr_core::byml::Node;
use ootrr_core::error::{Error, Res};

use crate::actors::Actors;
use crate::air::Span;
use crate::body::{Place, Places};
use crate::boxes;
use crate::files::Files;
use crate::mat::{M3, V3, add, by, euler};

pub const ABYSS: &str = "Obj_Abyss_";
const LEVEL: f64 = 1e-3;
const SLACK: f64 = 1e-9;

pub const UNREAD: &str = "dark pits: the game's actor table gave no box for the pits listed, so nothing of them was marked as void";

#[derive(Clone, Debug, PartialEq)]
pub struct Pit {
    pub hash: u64,
    pub actor: String,
    pub ring: [[f64; 2]; 4],
    pub top: f64,
}

#[derive(Default)]
pub struct Pits {
    pub rows: Vec<Pit>,
    pub unread: BM<String, String>,
}

fn corners(span: &Span, p: &Place) -> Vec<V3> {
    let turn: M3 = euler(p.rotate);
    (0..8)
        .map(|i| {
            let c: V3 = [0, 1, 2].map(|k| (if i >> k & 1 == 0 { span[0][k] } else { span[1][k] }) * p.scale[k]);
            add(by(&turn, c), p.at)
        })
        .collect()
}

pub fn pit(span: &Span, hash: u64, p: &Place) -> Pit {
    let c: Vec<V3> = corners(span, p);
    let top: f64 = c.iter().map(|v| v[1]).fold(f64::MIN, f64::max);
    let ring: [[f64; 2]; 4] = if p.rotate[0].abs() < LEVEL && p.rotate[2].abs() < LEVEL {
        [0, 1, 5, 4].map(|i| [c[i][0], c[i][2]])
    } else {
        let lo = |k: usize| c.iter().map(|v| v[k]).fold(f64::MAX, f64::min);
        let hi = |k: usize| c.iter().map(|v| v[k]).fold(f64::MIN, f64::max);
        [[lo(0), lo(2)], [hi(0), lo(2)], [hi(0), hi(2)], [lo(0), hi(2)]]
    };
    Pit { hash, actor: p.actor.clone(), ring, top }
}

impl Pit {
    pub fn holds(&self, p: V3) -> bool {
        if p[1] > self.top {
            return false;
        }
        let side: [f64; 4] = [0, 1, 2, 3].map(|i| {
            let (a, b): ([f64; 2], [f64; 2]) = (self.ring[i], self.ring[(i + 1) % 4]);
            ((b[0] - a[0]) * (p[2] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) / (b[0] - a[0]).hypot(b[1] - a[1]).max(SLACK)
        });
        side.iter().all(|s| *s >= -SLACK) || side.iter().all(|s| *s <= SLACK)
    }
}

impl Actors {
    fn pit_boxes(&mut self, fs: &mut Files) -> &Result<BM<String, Span>, String> {
        self.pit_rows.get_or_insert_with(|| {
            let load = |fs: &mut Files| -> Res<BM<String, Span>> {
                let rel: String = boxes::table(fs)?;
                let table: Node = fs.view(&rel)?;
                let rows: &[Node] = table.as_arr().ok_or(Error::Format("the game's actor table is not a list"))?;
                Ok(rows.iter().filter_map(|r| Some((r.get("__RowId").and_then(Node::as_str).filter(|n| n.starts_with(ABYSS))?.to_string(), boxes::corners(r)?))).collect())
            };
            load(fs).map_err(|e| e.to_string())
        })
    }

    pub fn pit_box(&mut self, fs: &mut Files, actor: &str) -> Result<Span, String> {
        match self.pit_boxes(fs) {
            Err(e) => Err(format!("the actor table can't be read: {e}")),
            Ok(all) => all.get(actor).copied().ok_or_else(|| "its row in the actor table has no box".to_string()),
        }
    }
}

pub fn dark(places: &Places, fs: &mut Files, actors: &mut Actors) -> Pits {
    let mut out: Pits = Pits::default();
    let mut all: Vec<(&u64, &Place)> = places.iter().filter(|p| p.1.actor.starts_with(ABYSS)).collect();
    all.sort_by_key(|p| *p.0);
    for (hash, p) in all {
        match actors.pit_box(fs, &p.actor) {
            Ok(span) => out.rows.push(pit(&span, *hash, p)),
            Err(why) => {
                out.unread.entry(p.actor.clone()).or_insert(why);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{VOID, YES};
    use crate::solid::Solid;
    fn put(actor: &str, at: V3, rotate: V3, scale: V3) -> Place {
        Place { actor: actor.into(), at, rotate, scale }
    }

    #[test]
    fn an_upright_pit_is_its_turned_footprint_and_everything_below_its_top() {
        let span: Span = [[-4.0, -1.0, -1.0], [4.0, 2.0, 1.0]];
        let p: Pit = pit(&span, 1, &put("Obj_Abyss_A_01", [10.0, 5.0, 0.0], [0.0, std::f64::consts::FRAC_PI_2, 0.0], [1.0; 3]));
        assert!((p.top - 7.0).abs() < 1e-9);
        for (at, there) in [([10.0, 7.0, 0.0], true), ([10.0, -500.0, 3.9], true), ([10.0, 5.0, -3.9], true), ([10.9, 5.0, 3.9], true), ([11.1, 5.0, 0.0], false), ([13.0, 5.0, 0.0], false), ([10.0, 7.1, 0.0], false), ([10.0, 0.0, 4.1], false)] {
            assert_eq!(p.holds(at), there, "{at:?}");
        }
        let flipped: Pit = pit(&span, 1, &put("Obj_Abyss_A_01", [0.0; 3], [0.0; 3], [-1.0, 1.0, 1.0]));
        assert!(flipped.holds([3.0, 0.0, 0.5]) && !flipped.holds([5.0, 0.0, 0.5]));
    }

    #[test]
    fn a_tilted_pit_is_the_column_of_its_world_box_under_its_top() {
        let span: Span = [[-2.0, 0.0, -2.0], [2.0, 1.0, 2.0]];
        let p: Pit = pit(&span, 1, &put("Obj_Abyss_A_01", [0.0; 3], [0.0, 0.0, std::f64::consts::FRAC_PI_4], [1.0; 3]));
        assert!(p.top > 2.0);
        assert!(p.holds([0.0, -80.0, 0.0]) && p.holds([1.0, 0.0, 1.9]) && !p.holds([-3.5, 0.0, 0.0]) && !p.holds([0.0, p.top + 0.1, 0.0]));
    }

    #[test]
    fn a_pit_marks_what_is_hit_inside_it_and_not_the_rest_of_a_triangle_that_reaches_out() {
        let span: Span = [[-2.0, 0.0, -2.0], [2.0, 1.0, 2.0]];
        let p: Pit = pit(&span, 1, &put("Obj_Abyss_A_01", [0.0; 3], [0.0; 3], [1.0; 3]));
        let wide = |y: f32| [[-30.0, y, -30.0], [0.0, y, 30.0], [30.0, y, -30.0]];
        for before in [true, false] {
            let mut s: Solid = Solid::default();
            if before {
                s.add_pit(p.clone());
            }
            s.put(wide(-20.0), YES, 1);
            s.put(wide(0.5), YES, 2);
            s.put(wide(3.0), YES, 3);
            if !before {
                s.add_pit(p.clone());
            }
            let at = |x: f64, z: f64| -> Vec<(u64, bool)> { s.floors(x, z).iter().map(|h| (h.of, h.flags & VOID != 0)).collect() };
            assert_eq!(at(0.0, 0.0), [(1, true), (2, true), (3, false)]);
            assert_eq!(at(10.0, 0.0), [(1, false), (2, false), (3, false)]);
            assert_eq!(at(1.9, -1.9).len(), 3);
            let ray: crate::solid::Hit = s.ray([0.0, 10.0, 0.0], [0.0, -1.0, 0.0], 40.0, &[]).unwrap();
            assert!(ray.flags & VOID == 0 && ray.of == 3);
            let down: crate::solid::Hit = s.ray([0.0, 2.0, 0.0], [0.0, -1.0, 0.0], 40.0, &[]).unwrap();
            assert!(down.flags & VOID != 0 && down.of == 2);
        }
    }

    fn lib() -> Option<crate::library::Library> {
        let root: String = std::env::var("OOTRR_ROMFS").ok()?;
        crate::library::Library::open(Files::folder(std::path::Path::new(&root)).unwrap(), Vec::new()).ok()
    }

    #[test]
    fn the_game_s_pits_void_what_is_hit_in_them_and_the_old_readers_pins_are_in_a_pit() {
        let Some(mut lib): Option<crate::library::Library> = lib() else {
            return;
        };
        for (m, count, pin) in [("IceCavern", 4, Some([-43.5, 80.1, -11.2])), ("ShadowTemple", 7, Some([55.49, 70.0, 1.28])), ("GerudoTrainingGround", 3, None)] {
            let mut land: crate::land::Land = crate::land::Land::of(&mut lib, m).unwrap();
            land.all(&mut lib);
            let found: Pits = dark(&land.open.places, &mut lib.fs, &mut lib.actors);
            println!("{m}: {} pits, unread {:?}, notes {:?}", found.rows.len(), found.unread, land.notes);
            assert!(found.unread.is_empty() && !land.notes.iter().any(|n| n.starts_with("dark pits")));
            assert_eq!(found.rows.len(), count, "{m}");
            let (mut floors, mut touched, mut checked, mut void_hits): (usize, usize, usize, usize) = (0, 0, 0, 0);
            for i in 0..land.solid.len() {
                let (t, n, f): (crate::shape::Tri64, V3, u16) = land.solid.tri(i);
                if n[1] <= 0.05 || f & YES == 0 {
                    continue;
                }
                floors += 1;
                let mid: V3 = [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
                let corners: Vec<V3> = vec![mid, t[0], t[1], t[2]];
                touched += usize::from(corners.iter().any(|c| found.rows.iter().any(|p| p.holds(*c))));
                if i % 17 != 0 {
                    continue;
                }
                let hit: Option<crate::solid::Hit> = land.solid.floors(mid[0], mid[2]).into_iter().find(|h| (h.at[1] - mid[1]).abs() < 1e-3 && h.flags & !crate::body::VOID == f & !crate::body::VOID);
                let hit: crate::solid::Hit = hit.unwrap_or_else(|| panic!("{m}: no floor at the middle of triangle {i}"));
                let in_pit: bool = found.rows.iter().any(|p| p.holds(hit.at));
                assert_eq!(hit.flags, if in_pit { f | crate::body::VOID } else { f }, "{m}: triangle {i}");
                checked += 1;
                void_hits += usize::from(in_pit);
            }
            println!("{m}: {floors} floor triangles, {touched} with a corner or the middle in a pit, {checked} sampled floor hits, {void_hits} of them in a pit");
            assert!(touched > 0 && void_hits > 0, "{m}");
            if let Some(p) = pin {
                assert!(found.rows.iter().any(|q| q.holds(p)), "{m}: {p:?}");
                let under: Vec<(f64, u16)> = land.solid.floors(p[0], p[2]).iter().filter(|h| h.at[1] <= p[1]).map(|h| (h.at[1], h.flags)).collect();
                println!("{m}: floors under the pin {under:?}");
                assert!(!under.is_empty() && under.iter().all(|h| h.1 & crate::body::VOID != 0), "{m}: {under:?}");
            }
        }
    }

    #[test]
    fn every_pit_placement_is_read_and_the_ones_without_a_box_are_listed() {
        let mut actors: Actors = Actors::default();
        actors.pit_rows = Some(Ok(BM::from([("Obj_Abyss_A_01".to_string(), [[-1.0; 3], [1.0; 3]])])));
        let mut places: Places = Places::new();
        for (h, a, x) in [(1, "Obj_Abyss_A_01", 5.0), (2, "Obj_Abyss_B_01", 9.0), (3, "Obj_Pot_A", 1.0), (4, "Obj_Abyss_A_01", -5.0)] {
            places.insert(h, put(a, [x, 0.0, 0.0], [0.0; 3], [1.0; 3]));
        }
        let mut fs: Files = crate::files::tests::folder(&std::env::temp_dir());
        let got: Pits = dark(&places, &mut fs, &mut actors);
        assert_eq!(got.rows.iter().map(|p| p.hash).collect::<Vec<u64>>(), [1, 4]);
        assert_eq!(got.unread.keys().collect::<Vec<&String>>(), ["Obj_Abyss_B_01"]);
        actors.pit_rows = Some(Err("gone".into()));
        let lost: Pits = dark(&places, &mut fs, &mut actors);
        assert!(lost.rows.is_empty() && lost.unread.len() == 2 && lost.unread.values().all(|w| w.contains("gone")));
    }
}
