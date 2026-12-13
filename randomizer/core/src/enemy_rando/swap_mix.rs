use std::collections::BTreeMap as Tree;
use std::sync::OnceLock as Once;

use crate::enemy_rando::data::{RANK_MAX, RANK_MIN};
use crate::error::{Error as E, Res};
use crate::json::{self as js, Json as J};

pub const OLD: (u16, &str) = (760, "enemy_mix");
pub const WEIGHTS: &str = include_str!("../../../../data/enemy_mode_weights.json");
pub const WEIGHTS_FILE: &str = "data/enemy_mode_weights.json";
pub const NO_RANK: u8 = 5;
pub const RANKS: usize = RANK_MAX as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, PartialOrd, Ord)]
pub enum Mix {
    Vanilla,
    VeryEasy,
    Easy,
    Shuffle,
    Hard,
    VeryHard,
    #[default]
    PureRandom,
}

pub const OFF: &str = "off";
pub const MIXES: &[(&str, Mix)] = &[("random", Mix::PureRandom), ("shuffle", Mix::Shuffle), ("even", Mix::PureRandom), ("easy", Mix::Easy), ("hard", Mix::Hard), ("very_hard", Mix::VeryHard)];
pub const MODES: &[Mix] = &[Mix::Vanilla, Mix::VeryEasy, Mix::Easy, Mix::Shuffle, Mix::Hard, Mix::VeryHard, Mix::PureRandom];

impl Mix {
    pub fn from_setting(v: &str) -> Mix {
        of(v).unwrap_or_default()
    }

    pub fn name(self) -> &'static str {
        match self {
            Mix::Vanilla => OFF,
            Mix::VeryEasy => "very_easy",
            Mix::Easy => "easy",
            Mix::Shuffle => "shuffle",
            Mix::Hard => "hard",
            Mix::VeryHard => "very_hard",
            Mix::PureRandom => "random",
        }
    }

    pub fn ranked(self) -> bool {
        matches!(self, Mix::VeryEasy | Mix::Easy | Mix::Hard | Mix::VeryHard)
    }

    pub fn on(self) -> bool {
        self != Mix::Vanilla
    }
}

pub const EVERY: &str = "every";
pub const OLD_SCOPES: &[&str] = &["ground", "any", "logic", "all", EVERY];

pub fn of(v: &str) -> Option<Mix> {
    match v {
        "very_easy" => Some(Mix::VeryEasy),
        "easy" | "easier" => Some(Mix::Easy),
        "shuffle" => Some(Mix::Shuffle),
        "hard" | "harder" => Some(Mix::Hard),
        "very_hard" | "nightmare" => Some(Mix::VeryHard),
        "random" | "even" | EVERY => Some(Mix::PureRandom),
        _ => None,
    }
}

pub fn read(v: &str) -> Mix {
    if OLD_SCOPES.contains(&v) {
        return Mix::PureRandom;
    }
    of(v).unwrap_or(Mix::Vanilla)
}

pub fn legacy(k: &str, x: crate::settings::Value) -> crate::settings::Value {
    if k != crate::difficulty::RANDOMIZER {
        return x;
    }
    match x {
        crate::settings::Value::Bool(b) => crate::settings::Value::s(if b { "ground" } else { "off" }),
        crate::settings::Value::Str(ref s) => match s.as_str() {
            "easier" => crate::settings::Value::s("easy"),
            "harder" => crate::settings::Value::s("hard"),
            "nightmare" => crate::settings::Value::s("very_hard"),
            _ => x,
        },
        x => x,
    }
}

pub fn old_index(i: u64) -> Option<Mix> {
    usize::try_from(i).ok().and_then(|i| MIXES.get(i)).map(|m| m.1)
}

pub fn merge_old(v: &mut crate::settings::Vals, old: Option<Mix>, warn: &mut Vec<String>) {
    let k: &str = crate::difficulty::RANDOMIZER;
    let every: bool = v.get(k) == Some(&crate::settings::Value::s(EVERY));
    if every {
        v.insert(k.to_string(), crate::settings::Value::s(old.unwrap_or_default().name()));
    } else if old.is_some() {
        warn.push(format!("setting number {} ({}) was removed, its value is ignored", OLD.0, OLD.1));
    }
}

pub fn note(m: Mix) -> String {
    let how: &str = match m {
        Mix::Vanilla => "every enemy stays as the game ships it",
        Mix::PureRandom => "each new kind is drawn with an equal chance from the kinds that fit",
        Mix::Shuffle => "the game's changeable enemies are dealt back onto spots across the whole game, each only where it fits, the same number of each kind as before, and one with no spot to trade stays where it was",
        Mix::VeryEasy | Mix::Easy | Mix::Hard | Mix::VeryHard => "each new kind is drawn with a weight by its difficulty rank",
    };
    format!("Enemy mix ({}): {how}. Kinds come only from those the randomizer can place, by their difficulty rank.", m.name())
}

pub type Weights = Tree<Mix, [u32; RANKS]>;

fn bad(what: &str) -> E {
    E::Msg(format!("enemy data: {WEIGHTS_FILE}: {what}"))
}

pub fn parse_weights(t: &str) -> Res<Weights> {
    let j: J = js::parse(t).map_err(|e| bad(&e.to_string()))?;
    let top: &[(String, J)] = j.as_obj().ok_or_else(|| bad("the top level is not an object"))?;
    let mut w: Weights = Tree::new();
    for (name, v) in top {
        let m: Mix = MODES.iter().copied().find(|m| m.ranked() && m.name() == name).ok_or_else(|| bad(&format!("{name} is not very_easy, easy, hard or very_hard")))?;
        let mut row: [u32; RANKS] = [0; RANKS];
        for (r, x) in row.iter_mut().enumerate() {
            let key: String = (r + RANK_MIN as usize).to_string();
            let n: i64 = v.get(&key).and_then(J::as_i64).ok_or_else(|| bad(&format!("{name}: rank {key} is missing or not a whole number")))?;
            *x = u32::try_from(n).map_err(|_| bad(&format!("{name}: rank {key} is below 0")))?;
        }
        w.insert(m, row);
    }
    if let Some(m) = MODES.iter().copied().find(|m| m.ranked() && !w.contains_key(m)) {
        return Err(bad(&format!("{} is missing", m.name())));
    }
    Ok(w)
}

pub fn weights() -> Res<&'static Weights> {
    static W: Once<Result<Weights, String>> = Once::new();
    match W.get_or_init(|| parse_weights(WEIGHTS).map_err(|e| e.to_string())) {
        Ok(w) => Ok(w),
        Err(e) => Err(E::Msg(e.clone())),
    }
}

pub fn at(w: &[u64], mut t: u64) -> usize {
    for (i, x) in w.iter().enumerate() {
        if t < *x {
            return i;
        }
        t -= *x;
    }
    w.len() - 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::difficulty::horde;
    use crate::enemy_rando::data as ed;

    #[test]
    fn every_kind_the_code_can_draw_is_in_the_kind_file() {
        let d: &ed::Data = ed::data().unwrap();
        let mut drawn: Vec<&str> = horde::KINDS.iter().map(|k| k.gyaml).collect();
        drawn.sort();
        drawn.dedup();
        let missing: Vec<&&str> = drawn.iter().filter(|g| d.kind(g).is_none()).collect();
        assert!(missing.is_empty(), "{missing:?}");
        println!("DRAWABLE {} BAGGED {}", drawn.len(), drawn.iter().filter(|g| d.can_be_randomly_placed(g)).count());
    }

    #[test]
    fn no_shipped_mix_has_a_zero_weight() {
        for (m, row) in weights().unwrap() {
            assert!(row.iter().all(|x| *x > 0), "{m:?} {row:?}");
        }
    }

    #[test]
    fn the_shipped_weights_parse_and_a_bad_file_names_what_is_wrong() {
        let w: &Weights = weights().unwrap();
        assert_eq!(w[&Mix::VeryEasy], [33, 33, 27, 17, 9, 3, 2, 3, 2, 1]);
        assert_eq!(w[&Mix::Easy], [25, 28, 16, 10, 9, 3, 3, 4, 1, 1]);
        assert_eq!(w[&Mix::Hard], [11, 13, 6, 4, 9, 9, 10, 10, 8, 6]);
        assert_eq!(w[&Mix::VeryHard], [5, 6, 3, 3, 10, 18, 27, 33, 33, 31]);
        let e: String = parse_weights(r#"{"very_easy": {"1": 1}}"#).unwrap_err().to_string();
        assert!(e.contains(WEIGHTS_FILE) && e.contains("rank 2"), "{e}");
        let e: String = parse_weights(r#"{"shuffle": {}}"#).unwrap_err().to_string();
        assert!(e.contains("shuffle is not"), "{e}");
        let e: String = parse_weights(r#"{"easier": {}}"#).unwrap_err().to_string();
        assert!(e.contains("easier is not"), "{e}");
        let full: &str = r#"{"1": 1, "2": 1, "3": 1, "4": 1, "5": 1, "6": 1, "7": 1, "8": 1, "9": 1, "10": 1}"#;
        let e: String = parse_weights(&format!(r#"{{"very_easy": {full}, "easy": {full}, "hard": {full}}}"#)).unwrap_err().to_string();
        assert!(e.contains("very_hard is missing"), "{e}");
        let e: String = parse_weights(&format!(r#"{{"easy": {full}, "hard": {full}, "very_hard": {full}}}"#)).unwrap_err().to_string();
        assert!(e.contains("very_easy is missing"), "{e}");
    }

    #[test]
    fn the_setting_names_every_mix() {
        for (n, m) in MIXES {
            assert_eq!(Mix::from_setting(n), *m);
            assert_eq!(of(n), Some(*m));
            assert_eq!(m.name(), if *n == "even" { "random" } else { *n });
        }
        assert_eq!(Mix::from_setting("very_easy"), Mix::VeryEasy);
        assert_eq!(of("very_easy"), Some(Mix::VeryEasy));
        assert_eq!(read("very_easy"), Mix::VeryEasy);
        assert_eq!(Mix::VeryEasy.name(), "very_easy");
        assert_eq!(Mix::from_setting("nonsense"), Mix::PureRandom);
        assert_eq!(Mix::Vanilla.name(), OFF);
        assert_eq!(of(OFF), None);
        let named: Vec<&str> = MODES.iter().map(|m| m.name()).collect();
        assert_eq!(named, vec!["off", "very_easy", "easy", "shuffle", "hard", "very_hard", "random"]);
        let ranked: Vec<Mix> = MODES.iter().copied().filter(|m| m.ranked()).collect();
        assert_eq!(ranked, vec![Mix::VeryEasy, Mix::Easy, Mix::Hard, Mix::VeryHard]);
        let old: Vec<Option<Mix>> = (0..=6).map(old_index).collect();
        assert_eq!(old, vec![Some(Mix::PureRandom), Some(Mix::Shuffle), Some(Mix::PureRandom), Some(Mix::Easy), Some(Mix::Hard), Some(Mix::VeryHard), None]);
        for (alias, want, canonical) in [("easier", Mix::Easy, "easy"), ("harder", Mix::Hard, "hard"), ("nightmare", Mix::VeryHard, "very_hard")] {
            assert_eq!(of(alias), Some(want));
            assert_eq!(read(alias), want);
            assert_eq!(Mix::from_setting(alias), want);
            assert_eq!(legacy(crate::difficulty::RANDOMIZER, crate::settings::Value::s(alias)), crate::settings::Value::s(canonical));
            assert_eq!(legacy("other_setting", crate::settings::Value::s(alias)), crate::settings::Value::s(alias));
        }
        for scope in ["ground", "any", "logic", "all", "every", "even"] {
            assert_eq!(read(scope), Mix::PureRandom);
        }
        assert_eq!(legacy(crate::difficulty::RANDOMIZER, crate::settings::Value::Bool(true)), crate::settings::Value::s("ground"));
        assert_eq!(legacy(crate::difficulty::RANDOMIZER, crate::settings::Value::Bool(false)), crate::settings::Value::s("off"));
    }
}
