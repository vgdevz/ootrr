use std::fs;
use std::path::{Path as P, PathBuf as PB};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ootrr_core::error::Res;
use ootrr_core::items::load;
use ootrr_core::items::model::Table;
use ootrr_core::json::Json;
use ootrr_mem::place::Place;
use ootrr_mem::reader::Reader;
use ootrr_web::live::peek_of;
use ootrr_web::tracker::grid;
use ootrr_web::tracker::peek::Peek;
use ootrr_web::tracker::rules::Rule;
use ootrr_web::tracker::seed;
use ootrr_web::tracker::state::{S, Track};
use ootrr_web::tracker::targets::{self, Target};
use ootrr_web::watch::{self, Out, Watcher};

use crate::moving::Moving;
use crate::seeds::{Chosen, MAX_SEED, of_text, plainly, text_of};

const UP: usize = 4;
const SAVES: [&str; 3] = ["user", "save", "LongshotLauncher-data"];
const LOOK: Duration = Duration::from_secs(5);
const DEPTH: usize = 5;
const MAX_DIRS: usize = 4000;
const SKIP: [&str; 2] = ["romfs", "exefs"];
const ENDS: [&str; 2] = ["ootrr", "apootrr"];

#[derive(Clone, Debug, PartialEq)]
struct Found {
    at: PB,
    time: u64,
    size: u64,
}

pub struct Live {
    reader: Reader,
    looked: Option<Instant>,
    exe: Option<PB>,
    seed: Option<Found>,
    chosen: Option<Chosen>,
    watch: Option<Watcher>,
    root: Option<PB>,
    save: Option<(String, u64, Peek)>,
    track: Track,
    table: Table,
    polls: u64,
    moving: Moving,
}

fn nums(v: Option<[f32; 3]>) -> Json {
    match v {
        Some(v) => Json::Arr(v.iter().map(|x| Json::Num(*x as f64)).collect()),
        None => Json::Null,
    }
}

fn secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn mods_dirs(exe: &P) -> Vec<PB> {
    exe.ancestors().skip(1).take(UP).map(|d| d.join("mods")).filter(|d| d.is_dir()).collect()
}

fn save_dirs(exe: &P, data: Option<&P>, home: Option<&P>) -> Vec<PB> {
    let mut out: Vec<PB> = exe.ancestors().skip(1).take(UP).flat_map(|d| SAVES.map(|s| d.join(s))).collect();
    out.extend(data.map(|d| d.join("Longshot").join("save")));
    out.extend(home.map(|h| h.join("Games").join("Longshot").join("user").join("save")));
    out
}

fn saves_of(exe: &P) -> Option<PB> {
    let at = |k: &str| std::env::var_os(k).map(PB::from);
    let (data, home): (Option<PB>, Option<PB>) = (at("APPDATA"), at("USERPROFILE"));
    save_dirs(exe, data.as_deref(), home.as_deref()).iter().find_map(|d| watch::resolve(d).ok())
}

fn newest_of(mods: &[PB]) -> Option<Found> {
    mods.iter().filter_map(|m| newest_seed(m)).max_by(|a, b| (a.time, &a.at).cmp(&(b.time, &b.at)))
}

fn seed_text(f: &Found) -> Option<String> {
    if f.size > MAX_SEED {
        return None;
    }
    text_of(&fs::read(&f.at).ok()?).ok()
}

fn newest_seed(mods: &P) -> Option<Found> {
    let mut todo: Vec<(PB, usize)> = vec![(mods.to_path_buf(), 0)];
    let mut best: Option<Found> = None;
    let mut seen: usize = 0;
    while let Some((d, depth)) = todo.pop() {
        seen += 1;
        if seen > MAX_DIRS {
            break;
        }
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let p: PB = e.path();
            if p.is_dir() {
                let name: String = e.file_name().to_string_lossy().to_lowercase();
                if depth < DEPTH && !name.starts_with('_') && !SKIP.contains(&name.as_str()) {
                    todo.push((p, depth + 1));
                }
                continue;
            }
            let Ok(m) = e.metadata() else {
                continue;
            };
            if p.extension().and_then(|x| x.to_str()).is_some_and(|x| ENDS.iter().any(|n| x.eq_ignore_ascii_case(n))) {
                let f: Found = Found { at: p, time: m.modified().map(secs).unwrap_or(0), size: m.len() };
                if best.as_ref().is_none_or(|b| (f.time, &f.at) > (b.time, &b.at)) {
                    best = Some(f);
                }
            }
        }
    }
    best
}

impl Live {
    pub fn new() -> Res<Live> {
        Ok(Live { reader: Reader::new(), looked: None, exe: None, seed: None, chosen: None, watch: None, root: None, save: None, track: Track::new(targets::all()?), table: load::load()?, polls: 0, moving: Moving::default() })
    }

    pub fn target_pid(&self) -> Option<u32> {
        self.reader.target_pid()
    }

    pub fn set_target_pid(&mut self, pid: Option<u32>) {
        if self.reader.target_pid() == pid {
            return;
        }
        self.reader.set_target_pid(pid);
        self.looked = None;
        self.exe = None;
        self.seed = None;
        self.chosen = None;
        self.watch = None;
        self.root = None;
        self.save = None;
        self.polls = 0;
        self.moving = Moving::default();
        self.track = Track::new(targets::all().unwrap_or(&[]));
    }

    pub fn attached_pid(&self) -> Option<u32> {
        self.reader.attached()
    }

    fn target_json(&self) -> Json {
        self.reader.target_pid().map(|p| Json::Int(i64::from(p))).unwrap_or(Json::Null)
    }

    fn look(&mut self, now: Instant, exe: Option<PB>, saves: &dyn Fn(&P) -> Option<PB>) {
        let moved: bool = exe != self.exe;
        if !moved && self.looked.is_some_and(|t| now.saturating_duration_since(t) < LOOK) {
            return;
        }
        self.looked = Some(now);
        if moved {
            self.exe = exe;
            self.watch = None;
            self.root = None;
            self.save = None;
        }
        let root: Option<PB> = self.exe.as_deref().and_then(saves);
        if root != self.root {
            self.watch = root.clone().map(|r| Watcher::new(r, None));
            self.root = root;
            self.save = None;
        }
        let found: Option<Found> = self.exe.as_deref().and_then(|e| newest_of(&mods_dirs(e)));
        if found != self.seed {
            self.chosen = found.as_ref().and_then(seed_text).and_then(|t| of_text(&t).ok());
            self.seed = found;
            let ts: &[Target] = targets::all().unwrap_or(&[]);
            let over: Vec<Option<Rule>> = self.chosen.as_ref().map(|c| seed::rules(ts, &c.items, &self.table)).unwrap_or_default();
            self.track = Track::new(ts);
            self.track.rewire(ts, &over);
        }
    }

    fn saves(&mut self, now: Instant) {
        if let Some(Out::Read { slot, peek, at }) = self.watch.as_mut().and_then(|w| w.tick(now)) {
            self.save = Some((slot, at.map(secs).unwrap_or(0), *peek));
        }
    }

    fn found(&mut self, p: &Peek) -> Vec<&'static str> {
        self.polls += 1;
        self.track.apply(p, self.polls);
        let ts: &'static [Target] = targets::all().unwrap_or(&[]);
        ts.iter().zip(&self.track.marks).filter(|x| x.1.s == S::Found).map(|x| x.0.ootr.as_deref().unwrap_or(&x.0.id)).collect()
    }

    fn seed_sig(&self) -> Json {
        match &self.seed {
            Some(f) => format!("{}:{}:{}", f.at.file_name().unwrap_or_default().to_string_lossy(), f.time, f.size).into(),
            None => Json::Null,
        }
    }

    fn told(&self, place: Place, pid: Option<u32>, moving: bool) -> Json {
        let Place { map, child, pos, yaw } = place;
        Json::obj()
            .with("live", true.into())
            .with("pid", pid.map(|p| Json::Int(p as i64)).unwrap_or(Json::Null))
            .with("target_pid", self.target_json())
            .with("map", map.into())
            .with("child", child.map(Json::Bool).unwrap_or(Json::Null))
            .with("pos", nums(pos))
            .with("yaw", yaw.map(|y| Json::Num(y as f64)).unwrap_or(Json::Null))
            .with("moving", moving.into())
            .with("seed", self.seed_sig())
            .with("save", self.save.as_ref().map(|s| Json::from(format!("{}:{}", s.0, s.1))).unwrap_or(Json::Null))
    }

    fn answer(&mut self, now: Instant, pid: Option<u32>, place: Res<Place>) -> Res<Json> {
        let moving: bool = self.moving.see(now, pid, place.as_ref().ok());
        Ok(self.told(place?, pid, moving))
    }

    pub fn state(&mut self) -> Json {
        let now: Instant = Instant::now();
        let place: Res<Place> = self.reader.place(now);
        if place.is_ok() {
            let exe: Option<PB> = self.reader.exe();
            self.look(now, exe, &saves_of);
            self.saves(now);
        }
        let pid: Option<u32> = self.reader.attached();
        let out: Json = match self.answer(now, pid, place) {
            Ok(j) => j,
            Err(e) => return Json::obj().with("live", false.into()).with("target_pid", self.target_json()).with("why", e.to_string().into()),
        };
        match self.reader.poll(now) {
            Ok(s) => {
                let p: Peek = peek_of(&s);
                let items: Json = grid::state_json(&grid::read(&p));
                let found: Json = Json::strs(self.found(&p));
                out.with("items", items).with("found", found)
            }
            Err(e) => out.with("why", e.to_string().into()),
        }
    }

    pub fn seed(&self) -> Json {
        match self.chosen.as_ref().and_then(|c| plainly(c).ok()) {
            Some(j) => j.with("sig", self.seed_sig()),
            None => Json::obj().with("sig", self.seed_sig()).with("why", "the running game's mods hold no seed file this version can read".into()),
        }
    }

    pub fn save(&self) -> Json {
        match &self.save {
            Some((slot, at, p)) => Json::obj().with("slot", slot.as_str().into()).with("at", Json::Int(*at as i64)).with("items", grid::state_json(&grid::read(p))),
            None => Json::obj().with("why", "no save of the running game was found".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ootrr_core::error::Error as E;

    #[test]
    fn the_newest_seed_outside_the_mod_s_files_is_found() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-live-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        for (f, ago) in [("A/Seed.ootrr", 100), ("B/Seed.apootrr", 50), ("C/romfs/Seed.ootrr", 1), ("D/notes.txt", 2), ("_off/Seed.ootrr", 3)] {
            let p: PB = d.join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, "x").unwrap();
            fs::File::options().write(true).open(&p).unwrap().set_modified(SystemTime::now() - Duration::from_secs(ago)).unwrap();
        }
        assert_eq!(newest_seed(&d).unwrap().at, d.join("B").join("Seed.apootrr"));
        assert_eq!(newest_seed(&d.join("none")), None);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn saves_and_mods_are_looked_for_beside_the_game_first() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-near-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("game").join("mods")).unwrap();
        fs::create_dir_all(d.join("game").join("bin")).unwrap();
        let exe: PB = d.join("game").join("bin").join("longshot.exe");
        assert!(mods_dirs(&exe).contains(&d.join("game").join("mods")));
        let s: Vec<PB> = save_dirs(&exe, Some(&d.join("data")), None);
        assert_eq!(s[0], d.join("game").join("bin").join("user"));
        assert_eq!(s.last(), Some(&d.join("data").join("Longshot").join("save")));
        fs::remove_dir_all(&d).unwrap();
    }

    fn dir(n: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_save_folder_that_appears_later_is_found_after_a_while() {
        let d: PB = dir("later");
        let (exe, saves): (PB, PB) = (d.join("longshot.exe"), d.join("save"));
        let find = |_: &P| saves.is_dir().then(|| saves.clone());
        let mut l: Live = Live::new().unwrap();
        let t: Instant = Instant::now();
        l.look(t, Some(exe.clone()), &find);
        assert!(l.watch.is_none());
        fs::create_dir_all(&saves).unwrap();
        l.look(t + LOOK / 2, Some(exe.clone()), &find);
        assert!(l.watch.is_none());
        l.look(t + LOOK, Some(exe), &find);
        assert!(l.watch.is_some());
        assert_eq!(l.root.as_ref(), Some(&saves));
        l.look(t + LOOK, None, &find);
        assert!(l.watch.is_none() && l.root.is_none());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_running_game_s_race_seed_is_told_without_its_items() {
        use ootrr_core::settings::Settings;
        use ootrr_core::settings::seed::SeedFile;
        use ootrr_core::slice::data::Data;
        use std::collections::BTreeMap as BM;
        let d: PB = dir("race");
        let exe: PB = d.join("longshot.exe");
        let data: Data = Data::load().unwrap();
        let mut sf: SeedFile = SeedFile::new("s", &Settings::default(), &data.scan.game, BM::from([("KF Midos Top Left Chest".to_string(), "Progressive Bow".to_string())])).unwrap();
        let of = |sf: &SeedFile| {
            fs::create_dir_all(d.join("mods").join("A")).unwrap();
            fs::write(d.join("mods").join("A").join("Seed.ootrr"), sf.to_text()).unwrap();
            let mut l: Live = Live::new().unwrap();
            l.look(Instant::now(), Some(exe.clone()), &|_| None);
            l.seed()
        };
        let j: Json = of(&sf);
        assert!(j.get("items").and_then(|i| i.get("KF Midos Top Left Chest")).is_some());
        sf.seed = ootrr_core::race::rolled("s");
        let j: Json = of(&sf);
        assert_eq!(j.get("race").and_then(Json::as_bool), Some(true));
        assert!(j.get("items").is_none() && j.get("seed").is_none());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_answer_names_the_game_it_read() {
        let p = || Place { map: "A".into(), child: None, pos: Some([1.0, 2.0, 3.0]), yaw: Some(0.5) };
        let l: Live = Live::new().unwrap();
        let j: Json = l.told(p(), Some(77), true);
        assert_eq!(j.get("pid").and_then(Json::as_i64), Some(77));
        assert!(matches!(j.get("yaw"), Some(Json::Num(y)) if *y == 0.5));
        assert_eq!(j.get("moving").and_then(Json::as_bool), Some(true));
        let j: Json = l.told(p(), None, false);
        assert!(matches!(j.get("pid"), Some(Json::Null)));
        assert_eq!(j.get("moving").and_then(Json::as_bool), Some(false));
    }

    #[test]
    fn a_place_that_can_t_be_read_starts_the_watch_again() {
        let mut l: Live = Live::new().unwrap();
        let t: Instant = Instant::now();
        let moving = |l: &mut Live, s: u64, x: f32| {
            let p: Place = Place { map: "A".into(), child: None, pos: Some([x, 0.0, 0.0]), yaw: None };
            l.answer(t + Duration::from_secs(s), Some(7), Ok(p)).unwrap().get("moving").and_then(Json::as_bool).unwrap()
        };
        assert_eq!([moving(&mut l, 0, 1.0), moving(&mut l, 1, 2.0), moving(&mut l, 2, 3.0)], [false, false, true]);
        assert!(l.answer(t + Duration::from_secs(3), Some(7), Err(E::Msg("no map loaded yet".into()))).is_err());
        assert!(!moving(&mut l, 4, 3.0));
        assert_eq!([moving(&mut l, 5, 4.0), moving(&mut l, 6, 5.0)], [false, true]);
    }

    #[test]
    fn without_a_game_there_is_no_seed_and_no_save() {
        let l: Live = Live::new().unwrap();
        assert!(l.seed().get("why").is_some());
        assert!(l.save().get("why").is_some());
    }

    #[test]
    fn target_pid_is_stored_and_reported_in_told() {
        let p: Place = Place { map: "A".into(), child: None, pos: Some([1.0, 2.0, 3.0]), yaw: None };
        let mut l: Live = Live::new().unwrap();
        assert_eq!(l.target_pid(), None);
        assert!(matches!(l.told(p.clone(), Some(77), false).get("target_pid"), Some(Json::Null)));
        l.set_target_pid(Some(4242));
        assert_eq!(l.target_pid(), Some(4242));
        assert_eq!(l.told(p, Some(4242), false).get("target_pid").and_then(Json::as_i64), Some(4242));
    }

    #[test]
    fn switching_target_pid_resets_per_process_caches_and_tracker() {
        let mut l: Live = Live::new().unwrap();
        l.looked = Some(Instant::now());
        l.exe = Some(PB::from("game/longshot.exe"));
        l.seed = Some(Found { at: PB::from("game/mods/Seed.ootrr"), time: 10, size: 20 });
        l.polls = 7;
        assert!(!l.track.marks.is_empty());
        l.track.marks[0].s = S::Found;

        l.set_target_pid(None);
        assert_eq!(l.polls, 7);
        assert!(l.exe.is_some() && l.seed.is_some());
        assert_eq!(l.track.marks[0].s, S::Found);

        l.set_target_pid(Some(9001));
        assert_eq!(l.target_pid(), Some(9001));
        assert!(l.looked.is_none());
        assert!(l.exe.is_none());
        assert!(l.seed.is_none());
        assert!(l.chosen.is_none());
        assert!(l.watch.is_none());
        assert!(l.root.is_none());
        assert!(l.save.is_none());
        assert_eq!(l.polls, 0);
        assert!(l.track.marks.iter().all(|m| m.s != S::Found));
    }
}
