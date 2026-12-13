use std::path::{Path as P, PathBuf as PB};

use crate::args::Args;
use crate::help::{self, ALWAYS, Cmd};
use crate::mat::V3;
use crate::rules::{Body, LEAST_TALL, LEAST_WIDE, LINK};

pub const ENV: &str = "OOTRR_ROMFS";
pub const MOST: usize = 500;
pub const RAY: f64 = 200.0;
const WIDEST: f64 = 200.0;
const STEEPEST: f64 = 80.0;
const FARTHEST: f64 = 50.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opts {
    pub cmd: &'static str,
    pub words: Vec<String>,
    pub game: Option<PB>,
    pub update: Option<PB>,
    pub mods: Vec<PB>,
    pub text: bool,
    pub count: Option<usize>,
    pub limit: Option<usize>,
    pub map: Option<String>,
    pub seed: Option<String>,
    pub seed_file: Option<PB>,
    pub cut: Option<PB>,
    pub file: Option<PB>,
    pub recipe: Option<PB>,
    pub base: Option<PB>,
    pub out: Option<PB>,
    pub placements: Option<PB>,
    pub gates: bool,
    pub fireballs: bool,
    pub target: Option<usize>,
    pub all: bool,
    pub who: Option<String>,
    pub near: Option<String>,
    pub from: Option<V3>,
    pub to: Option<V3>,
    pub dir: Option<V3>,
    pub length: Option<f64>,
    pub radius: Option<f64>,
    pub height: Option<f64>,
    pub slope: Option<f64>,
    pub within: Option<f64>,
    pub apart: Option<f64>,
    pub low: Option<f64>,
    pub high: Option<f64>,
    pub reach: Option<f64>,
    pub drop: Option<f64>,
    pub moving: bool,
    pub any_floor: bool,
    pub any_side: bool,
    pub blind: bool,
    pub open: bool,
}

pub fn is_command(v: &[String]) -> bool {
    let Some(c) = v.first().and_then(|w| help::cmd(w)) else {
        return false;
    };
    let viewer: bool = P::new(c.name).exists() && Args::parse(v.iter().cloned()).is_ok();
    !viewer
}

pub fn point(t: &str) -> Option<V3> {
    let v: Vec<f64> = t.split(',').map(|x| x.trim().parse::<f64>().ok().filter(|x| x.is_finite())).collect::<Option<Vec<f64>>>()?;
    v.try_into().ok()
}

fn number(o: &str, t: &str) -> Result<f64, String> {
    t.parse::<f64>().ok().filter(|x| x.is_finite() && *x >= 0.0).ok_or_else(|| format!("{o} takes a number of 0 or more, not {t}"))
}

fn most(o: &str, t: &str, top: f64) -> Result<f64, String> {
    number(o, t).and_then(|x| if x <= top { Ok(x) } else { Err(format!("{o} takes a number up to {top}, not {t}")) })
}

fn between(o: &str, t: &str, low: f64, top: f64) -> Result<f64, String> {
    most(o, t, top).and_then(|x| if x >= low { Ok(x) } else { Err(format!("{o} takes a number of {low} or more, not {t}")) })
}

fn some(o: &str, t: &str) -> Result<usize, String> {
    t.parse::<usize>().ok().filter(|n| (1..=MOST).contains(n)).ok_or_else(|| format!("{o} takes a whole number from 1 to {MOST}, not {t}"))
}

impl Opts {
    pub fn parse(v: &[String]) -> Result<Opts, String> {
        let name: &str = v.first().map(String::as_str).unwrap_or("");
        let c: &Cmd = help::cmd(name).ok_or_else(|| format!("{name} is no command"))?;
        let mut o: Opts = Opts { cmd: c.name, ..Opts::default() };
        let mut rest: std::iter::Peekable<std::slice::Iter<String>> = v[1..].iter().peekable();
        while let Some(x) = rest.next() {
            if !x.starts_with("--") {
                o.words.push(x.clone());
                continue;
            }
            if !c.opts.contains(&x.as_str()) && !ALWAYS.contains(&x.as_str()) {
                return Err(format!("{name} has no option {x}"));
            }
            match x.as_str() {
                "--text" => o.text = true,
                "--moving" => o.moving = true,
                "--any-floor" => o.any_floor = true,
                "--any-side" => o.any_side = true,
                "--blind" => o.blind = true,
                "--open" => o.open = true,
                "--all" => o.all = true,
                "--gates" => o.gates = true,
                "--fireballs" => o.fireballs = true,
                _ => {
                    let t: &String = rest.next_if(|n| !n.starts_with("--")).ok_or_else(|| format!("{x} takes a value"))?;
                    o.value(x, t)?;
                }
            }
        }
        let (least, most): (usize, usize) = if o.file.is_some() { (0, 0) } else { c.words };
        if o.words.len() < least || o.words.len() > most {
            return Err(if o.file.is_some() { format!("usage: {name} --file <points.json>, and no place of its own") } else { format!("usage: {name} {}", c.shape) });
        }
        Ok(o)
    }

    fn value(&mut self, x: &str, t: &str) -> Result<(), String> {
        match x {
            "--game" => self.game = Some(PB::from(t)),
            "--update" => self.update = Some(PB::from(t)),
            "--mod" => self.mods.push(PB::from(t)),
            "--count" => self.count = Some(some(x, t)?),
            "--limit" => self.limit = Some(some(x, t)?),
            "--map" => self.map = Some(t.to_string()),
            "--seed" => self.seed = Some(t.to_string()),
            "--seed-file" => self.seed_file = Some(PB::from(t)),
            "--cut" => self.cut = Some(PB::from(t)),
            "--file" => self.file = Some(PB::from(t)),
            "--recipe" => self.recipe = Some(PB::from(t)),
            "--base" => self.base = Some(PB::from(t)),
            "--out" => self.out = Some(PB::from(t)),
            "--placements" => self.placements = Some(PB::from(t)),
            "--target" => self.target = Some(t.parse::<usize>().ok().filter(|n| *n <= crate::reshuffle::MOST).ok_or_else(|| format!("{x} takes a whole number from 0 to {}, not {t}", crate::reshuffle::MOST))?),
            "--for" => self.who = Some(t.to_string()),
            "--near" => self.near = Some(t.to_string()),
            "--from" => self.from = Some(point(t).ok_or_else(|| format!("{x} takes x,y,z with no spaces, not {t}"))?),
            "--to" => self.to = Some(point(t).ok_or_else(|| format!("{x} takes x,y,z with no spaces, not {t}"))?),
            "--dir" => self.dir = Some(point(t).ok_or_else(|| format!("{x} takes x,y,z with no spaces, not {t}"))?),
            "--length" => self.length = Some(between(x, t, 0.1, RAY)?),
            "--radius" => self.radius = Some(between(x, t, LEAST_WIDE, FARTHEST)?),
            "--height" => self.height = Some(between(x, t, LEAST_TALL, FARTHEST)?),
            "--slope" => self.slope = Some(most(x, t, STEEPEST)?),
            "--within" => self.within = Some(most(x, t, WIDEST)?),
            "--apart" => self.apart = Some(most(x, t, FARTHEST)?),
            "--low" => self.low = Some(most(x, t, FARTHEST)?),
            "--high" => self.high = Some(most(x, t, FARTHEST)?),
            "--reach" => self.reach = Some(most(x, t, FARTHEST)?),
            "--drop" => self.drop = Some(most(x, t, FARTHEST)?),
            _ => return Err(format!("{x} is no option")),
        }
        Ok(())
    }

    pub fn home(&self) -> Result<PB, String> {
        let env = || std::env::var(ENV).ok().filter(|t| !t.is_empty()).map(PB::from);
        self.game.clone().or_else(env).ok_or_else(|| format!("no game: give --game <folder> or set {ENV}"))
    }

    pub fn tail(&self, from: usize) -> String {
        self.words[from.min(self.words.len())..].join(" ")
    }

    pub fn at(&self) -> Result<V3, String> {
        let v: Vec<f64> = self.words[1..].iter().map(|w| w.parse::<f64>().ok().filter(|x| x.is_finite()).ok_or_else(|| format!("{w} is no number"))).collect::<Result<Vec<f64>, String>>()?;
        v.try_into().map_err(|_| "a place is three numbers".to_string())
    }

    pub fn body(&self, base: Body) -> Body {
        Body { radius: self.radius.unwrap_or(base.radius), height: self.height.unwrap_or(base.height), slope: self.slope.unwrap_or(base.slope), moving: self.moving, skip: 0, free: 0 }
    }

    pub fn link(&self) -> Body {
        self.body(LINK)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(t: &str) -> Vec<String> {
        t.split_whitespace().map(str::to_string).collect()
    }

    fn parse(t: &str) -> Result<Opts, String> {
        Opts::parse(&words(t))
    }

    #[test]
    fn words_and_options_come_in_any_order_and_a_minus_is_a_number() {
        let o: Opts = parse("place M --count 3 --near -1,2.5,-3 --seed -4 --mod a --mod b --moving").unwrap();
        assert_eq!((o.cmd, o.words, o.count, o.seed), ("place", vec!["M".to_string()], Some(3), Some("-4".to_string())));
        assert_eq!(o.near.as_deref().and_then(point), Some([-1.0, 2.5, -3.0]));
        assert!(o.moving && o.mods.len() == 2);
        assert_eq!(parse("floor M -1 2 -3.5 --reach 9").unwrap().at(), Ok([-1.0, 2.0, -3.5]));
        assert_eq!(parse("near --map M KF Chest Two").unwrap().tail(0), "KF Chest Two");
    }

    #[test]
    fn what_a_command_does_not_take_is_refused_with_why() {
        for (t, why) in [
            ("what", "no command"),
            ("place", "usage: place"),
            ("place A B", "usage: place"),
            ("place M --reach 3", "no option --reach"),
            ("place M --count 0", "whole number"),
            ("place M --count 501", "whole number"),
            ("place M --count", "takes a value"),
            ("place M --seed --moving", "takes a value"),
            ("place M --radius nan", "a number"),
            ("place M --radius -1", "a number"),
            ("place M --within 201", "up to 200"),
            ("place M --slope 81", "up to 80"),
            ("tour M trees --from 1,2", "x,y,z"),
        ] {
            assert!(parse(t).unwrap_err().contains(why), "{t}");
        }
        assert!(parse("floor M 1 x 3").unwrap().at().is_err());
    }

    #[test]
    fn a_file_stands_in_for_the_place_of_spot_and_for_nothing_else() {
        let o: Opts = parse("spot --file points.json --drop 3 --moving").unwrap();
        assert_eq!((o.file.as_deref().map(|f| f.to_string_lossy().to_string()), o.words.len(), o.drop, o.moving), (Some("points.json".to_string()), 0, Some(3.0), true));
        assert!(parse("spot M 1 2 3 --file p.json").unwrap_err().contains("usage: spot --file"));
        assert!(parse("spot M --file p.json").unwrap_err().contains("usage: spot --file"));
        assert!(parse("spot M 1 2 3").unwrap().file.is_none());
        assert!(parse("spot --file").unwrap_err().contains("takes a value"));
        assert!(parse("spot").unwrap_err().contains("usage: spot <map>"));
        assert!(parse("place M --file p.json").unwrap_err().contains("no option --file"));
    }

    #[test]
    fn every_number_option_has_a_top_and_a_body_s_have_a_least() {
        for c in &help::CMDS {
            let words: String = vec!["1"; c.words.0].join(" ");
            for (o, top, least) in [("--radius", 50.0, 0.3), ("--height", 50.0, 1.0), ("--apart", 50.0, 0.0), ("--low", 50.0, 0.0), ("--high", 50.0, 0.0), ("--reach", 50.0, 0.0), ("--drop", 50.0, 0.0), ("--slope", 80.0, 0.0), ("--within", 200.0, 0.0)] {
                let of = |n: f64| parse(&format!("{} {words} {o} {n}", c.name));
                if !c.opts.contains(&o) {
                    continue;
                }
                assert!(of(top).is_ok() && of(least).is_ok(), "{} {o}", c.name);
                for n in [top + 0.1, 1e6, 1e300] {
                    assert!(of(n).unwrap_err().contains(&format!("up to {top}")), "{} {o} {n}", c.name);
                }
                if least > 0.0 {
                    assert!([0.0, 0.2].iter().all(|n| of(*n).unwrap_err().contains(&format!("{least} or more"))), "{} {o}", c.name);
                }
            }
        }
    }

    #[test]
    fn the_tiles_loaded_round_a_centre_cover_the_widest_disc() {
        assert!(WIDEST <= crate::maps::TILE);
    }

    #[test]
    fn only_a_command_word_takes_the_command_path() {
        for (t, yes) in [("maps", true), ("place M", true), ("near --map M x", true), ("", false), ("some/game --no-browser", false), ("--stdio", false), ("--port 5", false), ("Maps", false)] {
            assert_eq!(is_command(&words(t)), yes, "{t}");
        }
    }
}
