use std::io::Write as W;
use std::process::ExitCode;

use ootrr_core::error::Error;
use ootrr_core::json::Json;

use crate::audit;
use crate::files::Files;
use crate::help;
use crate::library::Library;
use crate::mat::V3;
use crate::mods;
use crate::names::Names;
use crate::opts::Opts;
use crate::target::{self, Found, Target};
use crate::{ask, ray, show, spots};

const CHOICES: usize = 40;

pub struct No {
    pub msg: String,
    pub choices: Vec<Json>,
}

pub type Ask<T> = Result<T, No>;

pub struct Shelf {
    pub lib: Library,
    pub names: Names,
}

pub struct Said {
    pub json: Json,
    pub found: bool,
    pub code: Option<u8>,
}

impl From<Error> for No {
    fn from(e: Error) -> No {
        No { msg: e.to_string(), choices: Vec::new() }
    }
}

impl From<String> for No {
    fn from(msg: String) -> No {
        No { msg, choices: Vec::new() }
    }
}

pub fn said(json: Json, found: bool) -> Ask<Said> {
    Ok(Said { json, found, code: None })
}

pub fn said_code(json: Json, code: u8) -> Ask<Said> {
    Ok(Said { json, found: code == 0, code: Some(code) })
}

pub fn choice(map: &str, t: &Target) -> Json {
    Json::obj().with("map", map.into()).with("hash", t.hash.to_string().into()).with("actor", t.actor.as_str().into()).with("checks", Json::strs(t.checks.iter().map(String::as_str))).with("at", target::vec(t.at))
}

impl Shelf {
    pub fn open(o: &Opts) -> Ask<Shelf> {
        let lib: Library = Library::open(Files::open(&o.home()?, o.update.as_deref())?, mods::all(&o.mods)?)?;
        Ok(Shelf { lib, names: Names::load()? })
    }

    pub fn map(&self, text: &str) -> Ask<String> {
        target::map_name(&self.lib, text).map_err(|(msg, all)| No { msg, choices: all.into_iter().map(Json::from).collect() })
    }

    pub fn things(&mut self, map: &str) -> Ask<Vec<Target>> {
        Ok(target::targets(&mut self.lib, &self.names, map)?)
    }

    pub fn sized(&mut self, map: &str) -> Ask<Vec<Target>> {
        let mut all: Vec<Target> = self.things(map)?;
        let j: Json = self.lib.boxes()?;
        spots::reach(&j, &mut all);
        Ok(all)
    }

    pub fn rows(&self, all: &[Target], map: &str, text: &str) -> Ask<Found> {
        let f: Found = target::find(all, text);
        if !f.rows.is_empty() {
            return Ok(f);
        }
        let labels: Vec<String> = target::checks(&self.names, text).into_iter().map(|c| c.0).collect();
        let rows: Vec<usize> = (0..all.len()).filter(|i| all[*i].checks.iter().any(|c| labels.contains(c))).collect();
        if rows.is_empty() {
            return Err(No::from(format!("nothing on {map} is called {text}: see the commands actors and find")));
        }
        Ok(Found { rows, how: "another name of a check" })
    }

    pub fn one(&self, all: &[Target], map: &str, text: &str) -> Ask<usize> {
        let f: Found = self.rows(all, map, text)?;
        if let Some(i) = target::one(all, &f) {
            return Ok(i);
        }
        let msg: String = format!("{text} could be {} things on {map} (by {}): name one by its hash", f.rows.len(), f.how);
        Err(No { msg, choices: f.rows.iter().take(CHOICES).map(|i| choice(map, &all[*i])).collect() })
    }

    pub fn round(&self, all: &[Target], map: &str, text: &str) -> Ask<V3> {
        match crate::opts::point(text) {
            Some(p) => Ok(p),
            None => match target::shared(all, &self.rows(all, map, text)?) {
                Some(at) => Ok(at),
                None => Ok(all[self.one(all, map, text)?].at),
            },
        }
    }
}

fn answer(o: &Opts) -> Ask<Said> {
    if o.cmd == "save-build" {
        return crate::save_build::cli(o);
    }
    let mut s: Shelf = Shelf::open(o)?;
    match o.cmd {
        "maps" => ask::maps(&mut s, o),
        "find" => ask::find(&mut s, o),
        "actors" => ask::actors(&mut s, o),
        "floor" => ask::floor(&mut s, o),
        "count" => ask::count(&mut s, o),
        "datacount" => ask::datacount(&mut s, o),
        "movers" => crate::movers::cli(&mut s, o),
        "reshuffle" => crate::reshuffle::cli(&mut s, o),
        "near" => spots::near(&mut s, o),
        "place" => spots::place(&mut s, o),
        "wall" => spots::wall(&mut s, o),
        "tour" => spots::tour(&mut s, o),
        "spot" => spots::spot(&mut s, o),
        "judge" => spots::all(&mut s, o),
        "audit" => audit::run(&mut s, o),
        "show" => show::run(&mut s, o),
        "cut" => show::round(&mut s, o),
        "ray" => ray::ray(&mut s, o),
        "check-actor" => crate::check_actor::cli(&mut s, o),
        "water" => crate::water::cli(&mut s, o),
        "verify-placements" => crate::verify_placements::cli(&mut s, o),
        c => Err(No::from(format!("{c} is no command"))),
    }
}

fn value(j: &Json) -> String {
    match j {
        Json::Str(s) => s.clone(),
        Json::Arr(v) => v.iter().map(value).collect::<Vec<String>>().join(if v.iter().all(|x| matches!(x, Json::Num(_) | Json::Int(_))) { " " } else { ", " }),
        Json::Obj(v) => v.iter().filter(|e| !empty(&e.1)).map(|e| format!("{} {}", e.0, value(&e.1))).collect::<Vec<String>>().join("  "),
        o => o.to_string(),
    }
}

fn empty(j: &Json) -> bool {
    match j {
        Json::Null => true,
        Json::Str(s) => s.is_empty(),
        Json::Arr(v) => v.is_empty(),
        Json::Obj(v) => v.is_empty(),
        _ => false,
    }
}

pub fn plain(j: &Json) -> String {
    let mut out: String = String::new();
    for (k, v) in j.as_obj().unwrap_or(&[]).iter().filter(|e| !empty(&e.1)) {
        match v {
            Json::Arr(a) if a.iter().any(|x| matches!(x, Json::Obj(_))) => {
                out += &format!("{k}:\n");
                for x in a {
                    out += &format!("  {}\n", value(x));
                }
            }
            _ => out += &format!("{k}: {}\n", value(v)),
        }
    }
    out
}

fn out(t: &str) {
    let _ = std::io::stdout().write_all(t.as_bytes());
}

fn show(j: &Json, text: bool) {
    if text { out(&plain(j)) } else { out(&format!("{j}\n")) }
}

fn refuse(cmd: &str, n: No) -> ExitCode {
    eprintln!("{}", n.msg);
    out(&format!("{}\n", Json::obj().with("command", cmd.into()).with("error", n.msg.as_str().into()).with("choices", Json::Arr(n.choices))));
    ExitCode::from(2)
}

pub fn run(v: &[String]) -> ExitCode {
    let name: &str = v.first().map(String::as_str).unwrap_or("");
    if name == "help" || v.iter().any(|x| x == "--help") {
        let word: Option<&String> = v.get(1).filter(|w| !w.starts_with("--"));
        let c: Option<&help::Cmd> = if name == "help" { word.and_then(|w| help::cmd(w)) } else { help::cmd(name) };
        if let (true, Some(w), None) = (name == "help", word, c) {
            return refuse("help", No::from(format!("{w} is no command")));
        }
        out(&c.map(help::one).unwrap_or_else(help::all));
        return ExitCode::SUCCESS;
    }
    let o: Opts = match Opts::parse(v) {
        Ok(o) => o,
        Err(e) => return refuse(name, No::from(e)),
    };
    match answer(&o) {
        Ok(s) => {
            let mut j: Json = Json::obj().with("command", o.cmd.into());
            for (k, v) in s.json.as_obj().unwrap_or(&[]) {
                j.put(k, v.clone());
            }
            show(&j, o.text);
            match s.code {
                Some(c) => ExitCode::from(c),
                None if s.found => ExitCode::SUCCESS,
                None => ExitCode::FAILURE,
            }
        }
        Err(n) => refuse(o.cmd, n),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_has_a_line_for_each_thing_and_none_for_what_is_empty() {
        let j: Json = Json::obj().with("map", "M".into()).with("notes", Json::Arr(Vec::new())).with("places", Json::Arr(vec![Json::obj().with("at", target::vec([1.5, 2.5, -3.5])).with("yaw", Json::Num(90.5))]));
        assert_eq!(plain(&j), "map: M\nplaces:\n  at 1.5 2.5 -3.5  yaw 90.5\n");
    }

    #[test]
    fn help_for_what_is_no_command_is_refused() {
        let code = |t: &str| format!("{:?}", run(&t.split_whitespace().map(str::to_string).collect::<Vec<String>>()));
        assert_eq!(code("help nonsense"), format!("{:?}", ExitCode::from(2)));
        for t in ["help", "help place", "place --help", "save-build --help", "help save-build", "help --text", "help --game x", "help --help", "help place --text"] {
            assert_eq!(code(t), format!("{:?}", ExitCode::SUCCESS), "{t}");
        }
    }

    fn game() -> Option<std::path::PathBuf> {
        std::env::var(crate::opts::ENV).ok().map(std::path::PathBuf::from)
    }

    fn go(t: &str) -> Ask<Said> {
        let v: Vec<String> = t.split_whitespace().map(str::to_string).collect();
        answer(&Opts::parse(&v)?)
    }

    fn got(t: &str) -> Json {
        go(t).map(|s| s.json).unwrap_or_else(|n| panic!("{t}: {}", n.msg))
    }

    fn xyz(j: &Json, k: &str) -> V3 {
        let v: Vec<f64> = j.get(k).and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_f64).collect();
        v.try_into().unwrap()
    }

    fn rows<'a>(j: &'a Json, k: &str) -> &'a [Json] {
        j.get(k).and_then(Json::as_arr).unwrap()
    }

    #[test]
    fn a_chest_is_stood_before_and_looked_at() {
        if game().is_none() {
            return;
        }
        for name in ["KF Midos Top Left Chest", "KF Midos Bottom Right Chest"] {
            let j: Json = got(&format!("near {name} --map KokiriForest_Child"));
            let p: &Json = &rows(&j, "places")[0];
            let t: &Json = p.get("target").unwrap();
            let to: V3 = crate::mat::sub(xyz(p, "at"), xyz(t, "at"));
            let f: V3 = xyz(t, "facing");
            let along: f64 = to[0] * f[0] + to[2] * f[2];
            assert!((1.0..=2.0).contains(&along) && (to[0] * f[2] - to[2] * f[0]).abs() < 0.01, "{p}");
            assert!((p.get("yaw").and_then(Json::as_f64).unwrap() - t.get("yaw").and_then(Json::as_f64).unwrap()).abs() > 179.8, "{p}");
            assert_eq!(j.get("walked").and_then(Json::as_bool), Some(false));
        }
    }

    #[test]
    fn a_random_place_is_the_seed_s_own_and_passes_when_it_is_given_back() {
        if game().is_none() {
            return;
        }
        let a: Json = got("place KokiriForest_Child --seed 7 --count 3");
        let b: Json = got("place KokiriForest_Child --seed 7 --count 3");
        let c: Json = got("place KokiriForest_Child --seed 8 --count 3");
        assert_eq!(a.to_string(), b.to_string());
        assert!(a.get("places").unwrap().to_string() != c.get("places").unwrap().to_string());
        let p: &[Json] = rows(&a, "places");
        assert_eq!(p.len(), 3);
        for x in p {
            let [x, y, z]: V3 = xyz(x, "at");
            assert!(go(&format!("spot KokiriForest_Child {x} {y} {z}")).is_ok_and(|s| s.found));
        }
    }

    #[test]
    fn a_spot_above_the_ground_fits_only_with_a_drop_and_the_answer_says_how_far_he_fell() {
        if game().is_none() {
            return;
        }
        let map: &str = "KokiriForest_Child";
        let [x, y, z]: V3 = xyz(&rows(&got(&format!("place {map} --seed 1 --count 1")), "places")[0], "at");
        let line: String = format!("spot {map} {x} {} {z}", y + 2.0);
        let bare: Said = go(&line).unwrap_or_else(|n| panic!("{}", n.msg));
        assert!(!bare.found && bare.json.get("drop").is_none(), "{}", bare.json);
        let rules = |j: &Json| rows(j, "passed").iter().filter_map(Json::as_str).filter(|r| r.starts_with("drop:")).count();
        assert_eq!(rules(&bare.json), 0);
        let short: Said = go(&format!("{line} --drop 1")).unwrap_or_else(|n| panic!("{}", n.msg));
        assert!(!short.found && rules(&short.json) == 1 && short.json.get("drop").and_then(Json::as_f64) == Some(1.0), "{}", short.json);
        assert!(rows(&short.json, "refused")[0].get("dropped_to").is_none());
        let fell: Said = go(&format!("{line} --drop 3")).unwrap_or_else(|n| panic!("{}", n.msg));
        assert!(fell.found && rules(&fell.json) == 1, "{}", fell.json);
        let d: f64 = rows(&fell.json, "places")[0].get("dropped").and_then(Json::as_f64).unwrap();
        assert!((d - 2.0).abs() < 0.3, "{}", fell.json);
        let none: Said = go(&format!("{line} --drop 0")).unwrap_or_else(|n| panic!("{}", n.msg));
        assert!(!none.found && rules(&none.json) == 0 && none.json.get("drop").and_then(Json::as_f64) == Some(0.0), "{}", none.json);
        assert!(go(&format!("{line} --drop 51")).err().is_some_and(|n| n.msg.contains("takes a number")));
        assert!(go(&format!("place {map} --drop 1")).err().is_some_and(|n| n.msg.contains("no option")));
    }

    fn with_file(text: &str, more: &[&str]) -> Ask<Said> {
        let d: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr-devtools-points-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f: std::path::PathBuf = d.join(format!("points-{:?}.json", std::thread::current().id()));
        std::fs::write(&f, text).unwrap();
        let mut v: Vec<String> = vec!["spot".to_string(), "--file".to_string(), f.to_string_lossy().to_string()];
        v.extend(more.iter().map(|w| w.to_string()));
        answer(&Opts::parse(&v)?)
    }

    fn point(map: &str, p: V3) -> String {
        format!("{{\"map\": \"{map}\", \"x\": {}, \"y\": {}, \"z\": {}}}", p[0], p[1], p[2])
    }

    #[test]
    fn a_file_of_points_is_judged_point_by_point_in_one_answer() {
        if game().is_none() {
            return;
        }
        let (m1, m2): (&str, &str) = ("KokiriForest_Child", "KakarikoVillage_Child");
        let at = |m: &str| xyz(&rows(&got(&format!("place {m} --seed 1 --count 1")), "places")[0], "at");
        let (a, b): (V3, V3) = (at(m1), at(m2));
        let up: V3 = [a[0], a[1] + 2.0, a[2]];
        let list: String = format!("[{}, {}, {}]", point(m1, a), point(m2, b), point(m1, up));
        let said: Said = with_file(&list, &[]).unwrap_or_else(|n| panic!("{}", n.msg));
        let j: &Json = &said.json;
        let n = |k: &str| j.get("sums").and_then(|s| s.get(k)).and_then(Json::as_i64).unwrap();
        assert!(said.found && (n("points"), n("fit"), n("refused")) == (3, 2, 1), "{j}");
        let answers: &[Json] = rows(j, "answers");
        let fits: Vec<bool> = answers.iter().map(|x| x.get("fits").and_then(Json::as_bool).unwrap()).collect();
        let maps: Vec<&str> = answers.iter().map(|x| x.get("map").and_then(Json::as_str).unwrap()).collect();
        assert_eq!((fits, maps), (vec![true, true, false], vec![m1, m2, m1]), "{j}");
        assert_eq!(xyz(&answers[2], "at"), up);
        assert!(j.get("map").is_none() && j.get("drop").is_none() && rows(j, "passed").len() == 8, "{j}");
        for (x, (m, p)) in answers.iter().zip([(m1, a), (m2, b), (m1, up)]) {
            let [px, py, pz]: V3 = p;
            let one: Json = got(&format!("spot {m} {px} {py} {pz}"));
            assert_eq!(x.get("places"), one.get("places"), "{m} {p:?}");
            assert_eq!(x.get("refused"), one.get("refused"), "{m} {p:?}");
        }
        let fell: Said = with_file(&list, &["--drop", "3"]).unwrap_or_else(|n| panic!("{}", n.msg));
        assert!(fell.json.get("sums").and_then(|s| s.get("fit")).and_then(Json::as_i64) == Some(3), "{}", fell.json);
        assert_eq!(fell.json.get("drop").and_then(Json::as_f64), Some(3.0));
        assert_eq!(rows(&fell.json, "passed").iter().filter_map(Json::as_str).filter(|r| r.starts_with("drop:")).count(), 1);
        let d: f64 = rows(&rows(&fell.json, "answers")[2], "places")[0].get("dropped").and_then(Json::as_f64).unwrap();
        assert!((d - 2.0).abs() < 0.3, "{}", fell.json);
        let none: Said = with_file(&format!("[{}]", point(m1, up)), &[]).unwrap_or_else(|n| panic!("{}", n.msg));
        assert!(!none.found && none.json.get("sums").and_then(|s| s.get("fit")).and_then(Json::as_i64) == Some(0), "{}", none.json);
    }

    #[test]
    fn water_lists_a_map_s_water_answers_a_place_and_a_file_of_places() {
        if game().is_none() {
            return;
        }
        let list: Said = go("water ZoraRiver_Child").unwrap_or_else(|n| panic!("{}", n.msg));
        assert!(list.found && rows(&list.json, "waters").iter().any(|w| w.get("by").and_then(Json::as_str) == Some(crate::water::LAYER)), "{}", list.json);
        let wet: Said = go("water ZoraRiver_Child -40.75 96.489 0").unwrap_or_else(|n| panic!("{}", n.msg));
        println!("{}", wet.json);
        assert!(wet.found && wet.json.get("depth").and_then(Json::as_f64).is_some_and(|d| d > 0.5), "{}", wet.json);
        assert!(go("water HyruleField_Child 0 140 0").is_ok_and(|s| !s.found));
        assert!(go("water ZoraRiver_Child 1 2").err().is_some_and(|n| n.msg.contains("usage: water")));
        let d: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr-devtools-water-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f: std::path::PathBuf = d.join("points.json");
        std::fs::write(&f, format!("[{}, {}]", point("ZoraRiver_Child", [-40.75, 96.489, 0.0]), point("HyruleField_Child", [0.0, 140.0, 0.0]))).unwrap();
        let v: Vec<String> = vec!["water".to_string(), "--file".to_string(), f.to_string_lossy().to_string()];
        let many: Said = answer(&Opts::parse(&v).unwrap()).unwrap_or_else(|n| panic!("{}", n.msg));
        let under: Vec<Option<bool>> = rows(&many.json, "answers").iter().map(|a| a.get("under_water").and_then(Json::as_bool)).collect();
        assert_eq!(under, vec![Some(true), Some(false)], "{}", many.json);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_file_of_points_that_is_wrong_is_refused_and_names_the_point() {
        if game().is_none() {
            return;
        }
        let ok: String = point("KokiriForest_Child", [0.0, 0.0, 0.0]);
        for (text, why) in [
            ("[]", "1 to 500"),
            ("{}", "must be a list"),
            ("[1", "not JSON"),
            ("[{\"x\": 1}]", "point 1 of the file has no map"),
            (&format!("[{ok}, {{\"map\": \"KokiriForest_Child\", \"x\": 1, \"y\": \"a\", \"z\": 3}}]"), "point 2 of the file has no number y"),
            (&format!("[{ok}, {{\"map\": \"KokiriForest_Child\", \"x\": 1, \"y\": 2}}]"), "point 2 of the file has no number z"),
            ("[{\"map\": \"Nowhere\", \"x\": 1, \"y\": 2, \"z\": 3}]", "point 1 of the file"),
        ] {
            let n: No = with_file(text, &[]).err().unwrap_or_else(|| panic!("{text}"));
            assert!(n.msg.contains(why), "{text}: {}", n.msg);
        }
        let n: No = with_file(&format!("[{ok}]"), &["KokiriForest_Child", "0", "0", "0"]).err().unwrap();
        assert!(n.msg.contains("usage: spot --file"), "{}", n.msg);
        let missing: Vec<String> = ["spot", "--file", "no-such-folder/points.json"].iter().map(|w| w.to_string()).collect();
        assert!(answer(&Opts::parse(&missing).unwrap()).err().is_some_and(|n| n.msg.contains("can't be read")));
        assert!(go("place KokiriForest_Child --file x").err().is_some_and(|n| n.msg.contains("no option")));
        assert!(go("spot").err().is_some_and(|n| n.msg.contains("usage: spot <map>")));
    }

    #[test]
    fn places_round_a_thing_are_round_it() {
        if game().is_none() {
            return;
        }
        let j: Json = got("place KokiriForest_Child --seed 3 --count 4 --near 0,100,0 --within 100");
        for x in rows(&j, "places") {
            let p: V3 = xyz(x, "at");
            assert!(p[0].hypot(p[2]) <= 100.01, "{x}");
        }
    }

    #[test]
    fn every_target_of_a_tour_is_a_stop_or_refused_with_why() {
        if game().is_none() {
            return;
        }
        let j: Json = got("tour KokiriForest_Child chests");
        let n = |k: &str| j.get("sums").and_then(|s| s.get(k)).and_then(Json::as_i64).unwrap();
        assert!(n("targets") > 3 && n("stops") + n("refused") == n("targets"));
        assert_eq!(rows(&j, "places").len() as i64, n("stops"));
        assert!(rows(&j, "refused").iter().all(|r| r.get("why").and_then(Json::as_str).is_some_and(|w| !w.is_empty())));
    }

    #[test]
    fn a_wall_place_s_turn_puts_its_up_on_the_wall_s_normal() {
        if game().is_none() {
            return;
        }
        let j: Json = got("wall ForestTemple --seed 1 --count 3");
        for w in rows(&j, "places") {
            let up: V3 = crate::mat::by(&crate::mat::euler(xyz(w, "rotate")), [0.0, 1.0, 0.0]);
            assert!(crate::mat::len(crate::mat::sub(up, xyz(w, "facing"))) < 0.005, "{w}");
            let link: V3 = xyz(w.get("link").unwrap(), "facing");
            assert!(crate::mat::dot(link, xyz(w, "facing")) < -0.9, "{w}");
        }
        let n: No = go("wall ForestTemple --low 5 --high 4").err().unwrap();
        assert!(n.msg.contains("below --low"), "{}", n.msg);
        assert!(rows(&j, "not_checked").iter().any(|x| x.as_str().is_some_and(|x| x.contains("turn about"))));
        assert!(rows(&j, "not_checked").len() >= 9);
    }

    #[test]
    fn the_options_of_place_and_spot_do_what_they_say() {
        if game().is_none() {
            return;
        }
        let dist = |a: V3, b: V3| crate::mat::len(crate::mat::sub(a, b));
        let map: &str = "KokiriForest_Child";
        let all: Json = got(&format!("place {map} --seed 7 --count 10 --any-floor"));
        let own: Json = got(&format!("place {map} --seed 7 --count 10"));
        let on = |p: &Json| p.get("navmesh").and_then(Json::as_bool);
        assert!(rows(&own, "places").iter().all(|p| on(p) == Some(true)));
        let look = |p: &Json| {
            let [x, y, z]: V3 = xyz(p, "at");
            go(&format!("spot {map} {x} {y} {z}")).unwrap_or_else(|n| panic!("{}", n.msg))
        };
        let (off, s): (&Json, Said) = rows(&all, "places").iter().map(|p| (p, look(p))).find(|(_, s)| !s.found).unwrap();
        let [x, y, z]: V3 = xyz(off, "at");
        assert!(["off the walk mesh", crate::seek::OUTSIDE].iter().any(|w| s.json.to_string().contains(w)), "{}", s.json);
        assert!(go(&format!("spot {map} {x} {y} {z} --any-floor")).is_ok_and(|s| s.found));
        let s: Said = go(&format!("place {map} --seed 1 --near {x},{y},{z} --within 2")).unwrap_or_else(|n| panic!("{}", n.msg));
        assert!(!s.found && s.json.get("tries").and_then(Json::as_i64) == Some(4400), "{}", s.json);
        let at: V3 = xyz(&rows(&own, "places")[0], "at");
        let near: Json = got(&format!("place {map} --seed 1 --near {},{},{} --within 8 --count 3 --apart 2", at[0], at[1], at[2]));
        let got_at: Vec<V3> = rows(&near, "places").iter().map(|p| xyz(p, "at")).collect();
        assert!(!got_at.is_empty() && got_at.iter().all(|p| (p[0] - at[0]).hypot(p[2] - at[2]) <= 8.001), "{near}");
        let apart: Json = got(&format!("place {map} --seed 7 --count 10 --apart 20"));
        let p: Vec<V3> = rows(&apart, "places").iter().map(|p| xyz(p, "at")).collect();
        assert!(p.len() > 1 && (0..p.len()).all(|i| (0..i).all(|j| dist(p[i], p[j]) >= 19.99)), "{p:?}");
    }

    #[test]
    fn a_stop_is_never_blind_or_off_the_walk_mesh_unless_asked() {
        if game().is_none() {
            return;
        }
        let map: &str = "KakarikoVillage_Adult";
        let tour = |t: &str| got(&format!("tour {map} pots --any-side{t}"));
        let off = |j: &Json| rows(j, "places").iter().filter(|p| p.get("navmesh").and_then(Json::as_bool) == Some(false)).count();
        let blind = |j: &Json| rows(j, "places").iter().filter(|p| p.get("sees_it").and_then(Json::as_bool) == Some(false)).count();
        let (own, any): (Json, Json) = (tour(""), tour(" --any-floor"));
        assert_eq!((off(&own), blind(&own), blind(&any)), (0, 0, 0));
        assert!(off(&any) > 0 && rows(&own, "refused").len() > rows(&any, "refused").len(), "{own}");
        let t: &str = "near 5306318520835485827 --map ForestTemple --any-side";
        assert!(go(t).is_ok_and(|s| !s.found));
        assert!(go(&format!("{t} --blind")).is_ok_and(|s| s.found && blind(&s.json) == 1));
    }

    #[test]
    fn the_chests_measured_in_the_game_still_have_a_place() {
        if game().is_none() {
            return;
        }
        let s: Said = go("near 4372363658229299619 --map GerudoTrainingGround").unwrap_or_else(|n| panic!("{}", n.msg));
        assert!(!s.found && s.json.to_string().contains("something is between it and Link (Obj_FireWall_A_01"), "{}", s.json);
        for (map, hash, dist) in [("GerudoTrainingGround", "1883068192328530224", 1.5), ("KokiriForest_Child", "10831981390482426294", 1.5), ("BottomOfTheWell", "8975637636514249074", 1.5), ("IceCavern", "6859289214373847284", 1.25)] {
            let j: Json = got(&format!("near {hash} --map {map}"));
            assert_eq!(rows(&j, "places").first().and_then(|p| p.get("from_target")).and_then(Json::as_f64), Some(dist), "{j}");
        }
        let j: Json = got("near 6859289214373847284 --map IceCavern");
        let said: usize = rows(&j, "not_checked").iter().filter_map(Json::as_str).filter(|n| n.starts_with("air walls: judged without the box round its own point") && n.contains("(Ice Cavern Iron Boots Chest: PushAirWall_Box)")).count();
        assert_eq!(said, 1, "{j}");
        let other: Json = got("near Ice Cavern Compass Chest --map IceCavern");
        let line = |j: &Json| rows(j, "not_checked").iter().filter_map(Json::as_str).filter(|n| n.contains("judged without the box round its own point")).count();
        assert_eq!(line(&other), 0, "{other}");
        assert!(rows(&other, "not_checked").iter().filter_map(Json::as_str).any(|n| n.starts_with("air walls: ") && n.contains("are boxed")), "{other}");
        assert_eq!(line(&got("near Ice Cavern Iron Boots Chest --map IceCavern")), 1);
    }

    #[test]
    fn inside_what_moves_or_is_invisible_nothing_fits() {
        if game().is_none() {
            return;
        }
        for t in [
            "spot ForestTemple -19.016 100.019 -19.078",
            "spot DeathMountainCrater_Adult -13.5 122.395 26.95",
            "spot DeathMountainCrater_Adult 8.5 128.276 38.51",
            "spot DeathMountainCrater_Adult 9.489 128.254 38.806 --for Enemy_Keese",
            "spot ForestTemple 1.093 59.5 -18.576",
            "spot IceCavern -45.235 109.554 24.327",
        ] {
            let s: Said = go(t).unwrap_or_else(|n| panic!("{t}: {}", n.msg));
            assert!(!s.found, "{t}: {}", s.json);
            assert!(s.json.to_string().contains("inside or under something solid"), "{t}: {}", s.json);
        }
        for t in ["spot KokiriForest_Child 0 100 0 --radius 2 --height 0.2", "spot KokiriForest_Child 0 100 0 --radius 1000000"] {
            assert!(go(t).err().is_some_and(|n| n.msg.contains("takes a number")), "{t}");
        }
        for t in ["spot KokiriForest_Child -81.552 115.57 -37.591 --for Enemy_Leever", "spot SpiritTemple 39.867 102.859 -53.563 --for Enemy_Leever", "spot GerudoTrainingGround -55.314 103.999 -90.183 --for Enemy_Keese"] {
            assert!(!go(t).unwrap_or_else(|n| panic!("{t}: {}", n.msg)).found, "{t}");
        }
    }

    #[test]
    fn a_wall_outside_what_the_map_uses_is_given_only_when_asked() {
        if game().is_none() {
            return;
        }
        let used = |t: &str| {
            let j: Json = got(&format!("wall KokiriForest_Child --seed 1 --count 4{t}"));
            let on = |w: &Json| {
                let [x, y, z]: V3 = xyz(w.get("link").unwrap(), "at");
                let s: Said = go(&format!("spot KokiriForest_Child {x} {y} {z}")).unwrap_or_else(|n| panic!("{}", n.msg));
                !["off the walk mesh", crate::seek::OUTSIDE].iter().any(|w| s.json.to_string().contains(w))
            };
            rows(&j, "places").iter().map(on).collect::<Vec<bool>>()
        };
        assert_eq!(used(""), [true; 4]);
        assert!(used(" --any-floor").contains(&false));
    }

    #[test]
    fn a_tour_s_length_is_the_way_from_stop_to_stop() {
        if game().is_none() {
            return;
        }
        let j: Json = got("tour KokiriForest_Child chests");
        let p: Vec<V3> = rows(&j, "places").iter().map(|p| xyz(p, "at")).collect();
        let sum: f64 = p.windows(2).map(|w| crate::mat::len(crate::mat::sub(w[0], w[1]))).sum();
        let told: f64 = j.get("sums").and_then(|s| s.get("length")).and_then(Json::as_f64).unwrap();
        assert!(sum > 1.0 && (sum - told).abs() < 0.1, "{sum} {told}");
    }

    #[test]
    fn a_chest_behind_a_boulder_fits_once_the_boulder_is_gone_and_the_answer_says_so() {
        if game().is_none() {
            return;
        }
        let t: &str = "near DMT Chest --map DeathMountainTrail_Child";
        let shut: Said = go(t).unwrap_or_else(|n| panic!("{}", n.msg));
        assert!(!shut.found && shut.json.to_string().contains("(--open)"), "{}", shut.json);
        assert!(go(&format!("{t} --open")).is_ok_and(|s| s.found));
    }

    #[test]
    fn judge_leaves_out_an_actor_s_own_collision_and_names_what_blocks_it() {
        if game().is_none() {
            return;
        }
        let j: Json = got("judge KokiriForest_Child chests");
        let n = |k: &str| j.get("sums").and_then(|s| s.get(k)).and_then(Json::as_i64).unwrap();
        assert!(n("fit") > 0, "{j}");
        let named = |r: &&Json| r.get("blocker").and_then(|b| b.get("distance")).and_then(Json::as_f64).is_some() && r.get("why").and_then(Json::as_str).is_some_and(|w| w.ends_with("away)"));
        let j: Json = got("judge KokiriForest_Child");
        assert!(rows(&j, "refused").iter().any(|r| named(&r)), "{j}");
    }

    #[test]
    fn a_map_that_can_t_be_read_is_the_reason_of_every_command() {
        if game().is_none() {
            return;
        }
        let map: &str = "FlareDancerStage";
        let why: &str = "the collision of this map can't be read";
        let of = |t: &str| go(t).unwrap_or_else(|n| panic!("{t}: {}", n.msg));
        let floor: Said = of(&format!("floor {map} 0 0 0"));
        if floor.json.get("why").is_none() {
            return;
        }
        for t in ["floor M 0 0 0", "spot M 0 0 0", "place M --seed 1", "place M --seed 1 --any-floor", "place M --seed 1 --near 0,0,0", "wall M --seed 1 --any-floor", "tour M enemies --any-side", "judge M enemies"] {
            let s: Said = of(&t.replace("M ", &format!("{map} ")));
            assert!(s.json.to_string().contains(why), "{t}: {}", s.json);
            assert!(t.starts_with("judge") || !s.found, "{t}");
        }
    }

    #[test]
    fn what_could_be_several_things_is_refused_with_the_choices() {
        if game().is_none() {
            return;
        }
        for (t, some) in [("near Midos", true), ("near Obj_TBox_A_01 --map KokiriForest_Child", true), ("place KokiriForest", true), ("place Nowhere", false), ("place ForestTemple --for Stalfo", true), ("near zzzz --map ForestTemple", false)] {
            let n: No = go(t).err().unwrap_or_else(|| panic!("{t}"));
            assert_eq!(!n.choices.is_empty(), some, "{t}: {}", n.msg);
        }
        assert!(go("place ForestTemple --for Enemy_Stalfos --seed 1").is_ok());
    }
}
