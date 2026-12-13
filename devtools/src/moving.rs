use std::time::{Duration, Instant};

use ootrr_mem::place::Place;

const NEAR: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct Moving {
    pid: Option<u32>,
    map: String,
    pos: Option<[f32; 3]>,
    changed: Option<Instant>,
    sure: bool,
}

impl Moving {
    pub fn see(&mut self, now: Instant, pid: Option<u32>, p: Option<&Place>) -> bool {
        let Some(p): Option<&Place> = p else {
            *self = Moving::default();
            return false;
        };
        if self.pid != pid || self.map != p.map {
            *self = Moving { pid, map: p.map.clone(), pos: p.pos, ..Moving::default() };
            return false;
        }
        if self.pos != p.pos {
            if self.pos.is_some() && p.pos.is_some() {
                self.sure |= self.changed.is_some_and(|t| now.saturating_duration_since(t) <= NEAR);
                self.changed = Some(now);
            }
            self.pos = p.pos;
        }
        self.sure && p.pos.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(map: &str, x: f32) -> Place {
        Place { map: map.into(), child: None, pos: Some([x, 0.0, 0.0]), yaw: None }
    }

    fn run(steps: &[(u64, Option<u32>, &str, f32)]) -> Vec<bool> {
        let t: Instant = Instant::now();
        let mut m: Moving = Moving::default();
        steps.iter().map(|(s, pid, map, x)| m.see(t + Duration::from_secs(*s), *pid, Some(&at(map, *x)))).collect()
    }

    #[test]
    fn a_place_that_never_changes_is_not_sure() {
        assert_eq!(run(&[(0, Some(1), "A", 5.0), (1, Some(1), "A", 5.0), (2, Some(1), "A", 5.0)]), [false; 3]);
    }

    #[test]
    fn one_jump_is_not_enough_but_walking_is() {
        assert_eq!(run(&[(0, Some(1), "A", 1.0), (1, Some(1), "A", 2.0), (9, Some(1), "A", 3.0)]), [false; 3]);
        assert_eq!(run(&[(0, Some(1), "A", 1.0), (1, Some(1), "A", 2.0), (2, Some(1), "A", 3.0), (60, Some(1), "A", 3.0)]), [false, false, true, true]);
    }

    #[test]
    fn another_map_or_game_starts_again() {
        let walk: [(u64, Option<u32>, &str, f32); 3] = [(0, Some(1), "A", 1.0), (1, Some(1), "A", 2.0), (2, Some(1), "A", 3.0)];
        assert_eq!(run(&[&walk[..], &[(3, Some(1), "B", 3.0)]].concat()), [false, false, true, false]);
        assert_eq!(run(&[&walk[..], &[(3, Some(2), "A", 3.0)]].concat()), [false, false, true, false]);
    }

    #[test]
    fn no_place_is_not_sure() {
        let t: Instant = Instant::now();
        let mut m: Moving = Moving::default();
        let none: Place = Place { pos: None, ..at("A", 0.0) };
        assert!(!m.see(t, None, Some(&at("A", 1.0))));
        assert!(!m.see(t, None, Some(&at("A", 2.0))));
        assert!(m.see(t, None, Some(&at("A", 3.0))));
        assert!(!m.see(t, None, Some(&none)));
    }
}
