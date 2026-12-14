use std::collections::{BTreeMap as Tree, HashMap as Map};
use std::sync::OnceLock as Once;

use crate::enemy_rando::data::{self as ed, Data, RANK_MAX, RANK_MIN};
use crate::error::{Error as E, Res};
use crate::json::{self as js, Json as J};
use crate::rng::Rng;

pub const OLD: (u16, &str) = (760, "enemy_mix");
pub const WEIGHTS: &str = include_str!("../../../../data/enemy_mode_weights.json");
pub const WEIGHTS_FILE: &str = "data/enemy_mode_weights.json";
pub const NO_RANK: u8 = 5;
pub const RANKS: usize = RANK_MAX as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, PartialOrd, Ord)]
pub enum Mix {
    Vanilla,
    Shuffle,
    #[default]
    PureRandom,
    Easier,
    Harder,
    Nightmare,
}

pub const OFF: &str = "off";
pub const MIXES: &[(&str, Mix)] = &[("random", Mix::PureRandom), ("shuffle", Mix::Shuffle), ("even", Mix::PureRandom), ("easier", Mix::Easier), ("harder", Mix::Harder), ("nightmare", Mix::Nightmare)];
pub const MODES: &[Mix] = &[Mix::Vanilla, Mix::Shuffle, Mix::PureRandom, Mix::Easier, Mix::Harder, Mix::Nightmare];

impl Mix {
    pub fn from_setting(v: &str) -> Mix {
        MIXES.iter().find(|m| m.0 == v).map(|m| m.1).unwrap_or_default()
    }

    pub fn name(self) -> &'static str {
        match self {
            Mix::Vanilla => OFF,
            _ => MIXES.iter().find(|m| m.1 == self).map(|m| m.0).unwrap_or("random"),
        }
    }

    pub fn ranked(self) -> bool {
        matches!(self, Mix::Easier | Mix::Harder | Mix::Nightmare)
    }

    pub fn on(self) -> bool {
        self != Mix::Vanilla
    }
}

pub const EVERY: &str = "every";
pub const OLD_SCOPES: &[&str] = &["ground", "any", "logic", "all", EVERY];

pub fn of(v: &str) -> Option<Mix> {
    if v == EVERY {
        return Some(Mix::PureRandom);
    }
    MIXES.iter().find(|m| m.0 == v).map(|m| m.1)
}

pub fn read(v: &str) -> Mix {
    if OLD_SCOPES.contains(&v) {
        return Mix::PureRandom;
    }
    of(v).unwrap_or(Mix::Vanilla)
}

pub fn legacy(k: &str, x: crate::settings::Value) -> crate::settings::Value {
    match x {
        crate::settings::Value::Bool(b) if k == crate::difficulty::RANDOMIZER => crate::settings::Value::s(if b { "ground" } else { "off" }),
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
        Mix::Easier | Mix::Harder | Mix::Nightmare => "each new kind is drawn with a weight by its difficulty rank",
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
        let m: Mix = MIXES.iter().find(|m| m.0 == name && m.1.ranked()).map(|m| m.1).ok_or_else(|| bad(&format!("{name} is not easier, harder or nightmare")))?;
        let mut row: [u32; RANKS] = [0; RANKS];
        for (r, x) in row.iter_mut().enumerate() {
            let key: String = (r + RANK_MIN as usize).to_string();
            let n: i64 = v.get(&key).and_then(J::as_i64).ok_or_else(|| bad(&format!("{name}: rank {key} is missing or not a whole number")))?;
            *x = u32::try_from(n).map_err(|_| bad(&format!("{name}: rank {key} is below 0")))?;
        }
        w.insert(m, row);
    }
    if let Some(m) = MIXES.iter().find(|m| m.1.ranked() && !w.contains_key(&m.1)) {
        return Err(bad(&format!("{} is missing", m.0)));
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

pub struct Spot<'a> {
    pub hash: u64,
    pub from: &'a str,
    pub cands: Vec<&'a str>,
}

impl Spot<'_> {
    fn takes(&self, g: &str) -> bool {
        g == self.from || self.cands.contains(&g)
    }
}

pub struct Deal {
    pub mix: Mix,
    data: Option<&'static Data>,
    row: [u32; RANKS],
    pub placed: Map<String, u32>,
    pub dealt: Map<u64, String>,
}

impl Deal {
    pub fn new(mix: Mix) -> Res<Deal> {
        let _: &Weights = weights()?;
        let row: [u32; RANKS] = if mix.ranked() { weights()?.get(&mix).copied().ok_or_else(|| bad(&format!("{} is missing", mix.name())))? } else { [1; RANKS] };
        Ok(Deal { mix, data: Some(ed::data()?), row, placed: Map::new(), dealt: Map::new() })
    }

    pub fn plain() -> Deal {
        Deal { mix: Mix::PureRandom, data: None, row: [1; RANKS], placed: Map::new(), dealt: Map::new() }
    }

    pub fn shuffle(&mut self, spots: &[Spot], rng: &mut Rng) {
        self.dealt.clear();
        let mut cur: Vec<&str> = spots.iter().map(|s| s.from).collect();
        for _ in 0..2 {
            for i in 0..spots.len() {
                let mates: Vec<usize> = (0..spots.len()).filter(|j| *j != i && cur[*j] != cur[i] && spots[i].takes(cur[*j]) && spots[*j].takes(cur[i])).collect();
                if mates.is_empty() {
                    continue;
                }
                let j: usize = mates[rng.below(mates.len() as u64) as usize];
                cur.swap(i, j);
            }
        }
        for (s, k) in spots.iter().zip(cur) {
            self.dealt.insert(s.hash, k.to_string());
        }
    }

    pub fn bagged(&self, g: &str) -> bool {
        self.data.is_none_or(|d| d.can_be_placed(g))
    }

    pub fn rank(&self, g: &str) -> u8 {
        self.data.and_then(|d| d.rank(g)).unwrap_or(NO_RANK)
    }

    pub fn weight(&self, g: &str) -> u32 {
        self.row[(self.rank(g) - RANK_MIN) as usize]
    }

    pub fn pick(&mut self, names: &[&str], hash: u64, rng: &mut Rng) -> Option<usize> {
        let i: Option<usize> = match self.mix {
            Mix::Vanilla => None,
            Mix::PureRandom => (!names.is_empty()).then(|| rng.below(names.len() as u64) as usize),
            Mix::Shuffle => self.dealt.get(&hash).and_then(|k| names.iter().position(|n| n == k)),
            _ => self.ranked(names, rng),
        };
        if let Some(i) = i {
            *self.placed.entry(names[i].to_string()).or_insert(0) += 1;
        }
        i
    }

    fn ranked(&self, names: &[&str], rng: &mut Rng) -> Option<usize> {
        if names.is_empty() {
            return None;
        }
        let w: Vec<u64> = names.iter().map(|n| self.weight(n) as u64).collect();
        let total: u64 = w.iter().sum();
        if total == 0 {
            let top: u8 = names.iter().map(|n| self.rank(n)).max()?;
            return names.iter().position(|n| self.rank(n) == top);
        }
        Some(at(&w, rng.below(total)))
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

    const LINKED: &[&str] = &["Enemy_IronKnuckle_Silver", "Enemy_IronKnuckle_Black"];

    fn fixture() -> Vec<Spot<'static>> {
        let walk: Vec<&str> = vec!["Enemy_Keese", "Enemy_Stalfos", "Enemy_Wolfos", "Enemy_LikeLike", "Enemy_Dodongo", "Enemy_Floormaster", "Enemy_Moblin", "Enemy_IronKnuckle_Silver", "Enemy_Lizalfos", "Enemy_Biri"];
        let fly: Vec<&str> = vec!["Enemy_Keese", "Enemy_Keese_Fire", "Enemy_Poe", "Enemy_Biri", "Enemy_Bubble_Green", "Enemy_Moblin_Club"];
        let mut v: Vec<Spot> = Vec::new();
        for i in 0..60 {
            let (from, base): (&str, &Vec<&str>) = if i % 3 == 0 { (fly[i % fly.len()], &fly) } else { (walk[i % walk.len()], &walk) };
            let cands: Vec<&str> = base.iter().copied().filter(|c| *c != from).collect();
            v.push(Spot { hash: i as u64, from, cands });
        }
        v
    }

    fn run(mix: Mix, seed: u64) -> Vec<(&'static str, &'static str)> {
        let mut d: Deal = Deal::new(mix).unwrap();
        let spots: Vec<Spot> = fixture().into_iter().map(|s| Spot { cands: s.cands.into_iter().filter(|c| d.bagged(c)).collect(), ..s }).collect();
        if mix == Mix::Shuffle {
            d.shuffle(&spots, &mut Rng::from_text(&format!("mix|{seed}")));
        }
        let mut out: Vec<(&str, &str)> = Vec::new();
        for s in &spots {
            let mut rng: Rng = Rng::from_text(&format!("mix|{seed}|{}", s.hash));
            let to: &str = match d.pick(&s.cands, s.hash, &mut rng) {
                Some(j) => s.cands[j],
                None => s.from,
            };
            out.push((s.from, to));
        }
        out
    }

    fn counts(r: &[(&str, &str)], side: usize) -> Tree<String, u32> {
        let mut m: Tree<String, u32> = Tree::new();
        for p in r {
            *m.entry(if side == 0 { p.0 } else { p.1 }.to_string()).or_insert(0) += 1;
        }
        m
    }

    fn mean_rank(mix: Mix) -> f64 {
        let d: Deal = Deal::new(Mix::PureRandom).unwrap();
        let mut sum: u64 = 0;
        let mut n: u64 = 0;
        for s in 0..200 {
            for (f, t) in run(mix, s) {
                if f != t {
                    sum += d.rank(t) as u64;
                    n += 1;
                }
            }
        }
        sum as f64 / n as f64
    }

    #[test]
    fn a_plain_deal_filters_nothing_and_a_real_one_keeps_the_linked_kinds_out() {
        let p: Deal = Deal::plain();
        let d: Deal = Deal::new(Mix::PureRandom).unwrap();
        for l in LINKED {
            assert!(p.bagged(l) && !d.bagged(l), "{l}");
        }
        assert!(d.bagged("Enemy_Keese") && p.mix == Mix::PureRandom);
    }

    #[test]
    fn every_kind_the_code_can_draw_is_in_the_kind_file() {
        let d: &Data = ed::data().unwrap();
        let mut drawn: Vec<&str> = horde::KINDS.iter().map(|k| k.gyaml).collect();
        drawn.sort();
        drawn.dedup();
        let missing: Vec<&&str> = drawn.iter().filter(|g| d.kind(g).is_none()).collect();
        assert!(missing.is_empty(), "{missing:?}");
        println!("DRAWABLE {} BAGGED {}", drawn.len(), drawn.iter().filter(|g| d.can_be_placed(g)).count());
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
        assert_eq!(w[&Mix::Easier], [10, 9, 8, 7, 6, 5, 4, 3, 2, 1]);
        assert_eq!(w[&Mix::Harder], [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
        assert_eq!(w[&Mix::Nightmare], [1, 1, 2, 3, 5, 8, 13, 21, 34, 55]);
        let e: String = parse_weights(r#"{"easier": {"1": 1}}"#).unwrap_err().to_string();
        assert!(e.contains(WEIGHTS_FILE) && e.contains("rank 2"), "{e}");
        let e: String = parse_weights(r#"{"shuffle": {}}"#).unwrap_err().to_string();
        assert!(e.contains("shuffle is not"), "{e}");
        let full: &str = r#"{"1": 1, "2": 1, "3": 1, "4": 1, "5": 1, "6": 1, "7": 1, "8": 1, "9": 1, "10": 1}"#;
        let e: String = parse_weights(&format!(r#"{{"easier": {full}, "harder": {full}}}"#)).unwrap_err().to_string();
        assert!(e.contains("nightmare is missing"), "{e}");
    }

    #[test]
    fn every_mix_draws_only_candidates_and_never_a_kind_outside_the_bag() {
        for (_, mix) in MIXES {
            for seed in 0..200 {
                let spots: Vec<Spot> = fixture();
                for (s, (f, t)) in spots.iter().zip(run(*mix, seed)) {
                    assert_eq!(s.from, f);
                    assert!(t == f || s.cands.contains(&t), "{mix:?} {t}");
                    assert!(t == f || !LINKED.contains(&t), "{mix:?} drew {t}");
                }
            }
        }
    }

    #[test]
    fn shuffle_deals_back_the_same_kinds() {
        for seed in 0..200 {
            let r: Vec<(&str, &str)> = run(Mix::Shuffle, seed);
            let before: Tree<String, u32> = counts(&r, 0);
            let after: Tree<String, u32> = counts(&r, 1);
            let moved: usize = r.iter().filter(|p| p.0 != p.1).count();
            assert_eq!(before, after, "seed {seed}");
            assert!(moved > 0, "seed {seed}");
        }
    }

    #[test]
    fn easier_is_gentler_than_random_and_harder_and_nightmare_are_tougher() {
        let m: Vec<f64> = [Mix::Easier, Mix::PureRandom, Mix::Harder, Mix::Nightmare].iter().map(|x| mean_rank(*x)).collect();
        println!("MEAN RANK easier {:.2} random {:.2} harder {:.2} nightmare {:.2}", m[0], m[1], m[2], m[3]);
        assert!(m[0] < m[1] && m[1] < m[2] && m[2] < m[3], "{m:?}");
    }

    #[test]
    fn a_seed_gives_the_same_draw_twice() {
        for (_, mix) in MIXES {
            assert_eq!(run(*mix, 7), run(*mix, 7), "{mix:?}");
        }
    }

    #[test]
    fn all_zero_weights_take_the_highest_rank_and_no_rank_counts_as_five() {
        let mut d: Deal = Deal { row: [0, 0, 0, 1, 1, 1, 1, 1, 1, 1], ..Deal::new(Mix::Nightmare).unwrap() };
        let mut rng: Rng = Rng::from_text("z");
        let data: &Data = ed::data().unwrap();
        let low: Vec<&str> = (1..=3u8).filter_map(|n| data.kinds.values().find(|k| k.rank == Some(n)).map(|k| k.id.as_str())).collect();
        assert_eq!(low.len(), 3, "{low:?}");
        assert_eq!(d.pick(&low, 1, &mut rng), Some(2));
        assert_eq!(d.rank("Enemy_Nobody"), NO_RANK);
        let n: Deal = Deal::new(Mix::Nightmare).unwrap();
        assert_eq!(n.weight("Enemy_Nobody"), weights().unwrap()[&Mix::Nightmare][(NO_RANK - RANK_MIN) as usize]);
        assert_eq!(d.pick(&[], 1, &mut rng), None);
    }

    #[test]
    fn the_setting_names_every_mix() {
        for (n, m) in MIXES {
            assert_eq!(Mix::from_setting(n), *m);
            assert_eq!(of(n), Some(*m));
            assert_eq!(m.name(), if *n == "even" { "random" } else { *n });
        }
        assert_eq!(Mix::from_setting("nonsense"), Mix::PureRandom);
        assert_eq!(Mix::Vanilla.name(), OFF);
        assert_eq!(of(OFF), None);
        let named: Vec<&str> = MODES.iter().map(|m| m.name()).collect();
        assert_eq!(named, vec!["off", "shuffle", "random", "easier", "harder", "nightmare"]);
        assert_eq!(old_index(2), Some(Mix::PureRandom));
    }
}
