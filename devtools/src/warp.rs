use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path as P, PathBuf as PB};
use std::process::{Command as Cmd, Stdio};
use std::sync::atomic::{AtomicUsize as Count, Ordering as Seq};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration as Dur, Instant as Inst, SystemTime, UNIX_EPOCH};

use ootrr_core::json::{self, Json};

use crate::mat::V3;

pub const NEEDS_TOOLS: &str = "warp needs the playtest tools folder";
const GOTO: [&str; 3] = ["tools", "panel", "goto.py"];
const ATTACH: [&str; 3] = ["tools", "game", "attach.py"];
const LS4CTL: [&str; 3] = ["tools", "game", "ls4ctl.py"];
const PYTHON: &str = "python";
const LIMIT: Dur = Dur::from_secs(240);
const LOOK_LIMIT: Dur = Dur::from_secs(30);
const STALE: Dur = Dur::from_secs(15);
const KEPT: usize = 8;
const LINE: usize = 300;

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub pid: u32,
    pub server_pid: Option<u32>,
    pub pipe: String,
    pub run: String,
    pub owner: String,
    pub user: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Running,
    Done(Option<i32>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub id: u64,
    pub map: String,
    pub at: V3,
    pub teleport: bool,
    pub spawn_kind: String,
    pub state: State,
    pub line: String,
}

#[derive(Default)]
struct Book {
    next: u64,
    jobs: Vec<Job>,
}

#[derive(Clone, Default)]
pub struct Warps {
    book: Arc<Mutex<Book>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn family(map: &str) -> &str {
    map.strip_suffix("_Child").or_else(|| map.strip_suffix("_Adult")).unwrap_or(map)
}

fn age(map: &str) -> Option<&'static str> {
    if map.ends_with("_Child") {
        Some("child")
    } else if map.ends_with("_Adult") {
        Some("adult")
    } else {
        None
    }
}

pub fn plain_name(map: &str) -> bool {
    !map.is_empty() && map.len() <= 80 && map.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub fn goto_of(tools: &P) -> PB {
    GOTO.iter().fold(tools.to_path_buf(), |p, s| p.join(s))
}

pub fn attach_of(tools: &P) -> PB {
    ATTACH.iter().fold(tools.to_path_buf(), |p, s| p.join(s))
}

pub fn ls4ctl_of(tools: &P) -> PB {
    LS4CTL.iter().fold(tools.to_path_buf(), |p, s| p.join(s))
}

pub fn target_flag(target: &str) -> &'static str {
    if target.starts_with(r"\\.\pipe\") { "--sock" } else { "--run" }
}

pub fn spawn_command(python: &str, tools: &P, run: &str, kind: &str, at: Option<V3>) -> Vec<String> {
    let mut v: Vec<String> = vec![
        python.to_string(),
        "-I".to_string(),
        ls4ctl_of(tools).to_string_lossy().into_owned(),
        target_flag(run).to_string(),
        run.to_string(),
        "spawn".to_string(),
        kind.to_string(),
    ];
    if let Some(p) = at {
        v.push("--at".to_string());
        v.extend(p.iter().map(|n| format!("{n:.2}")));
    }
    v
}

pub fn meaning_spawn(code: Option<i32>) -> String {
    match code {
        Some(0) => "spawned: the game took the spawn command".to_string(),
        Some(n) => format!("the spawn tool refused or failed (code {n})"),
        None => "the spawn tool didn't finish, or couldn't be started".to_string(),
    }
}

pub fn tools_ok(tools: &P) -> bool {
    goto_of(tools).is_file() && attach_of(tools).is_file()
}

pub fn warp_command(python: &str, tools: &P, run: &str, map: &str, at: V3) -> Vec<String> {
    let mut v: Vec<String> = vec![python.to_string(), "-I".to_string(), goto_of(tools).to_string_lossy().into_owned(), run.to_string(), map.to_string()];
    v.extend(at.iter().map(|n| format!("{n:.2}")));
    if let Some(a) = age(map) {
        v.push("--age".to_string());
        v.push(a.to_string());
    }
    v
}

const TELEPORT_PY: &str = r##"import sys
sys.path.insert(0, sys.argv[1])
import goto
run, name = sys.argv[2], sys.argv[3]
def wait():
    return goto.ready.wait_run(run, 60.0, say=lambda m: print(m, flush=True))
ok, msg = wait()
if not ok:
    print("not interactable: " + msg, flush=True)
    sys.exit(6 if msg == goto.STALLED else 3 if "answering" in msg else 5)
if len(sys.argv) > 4:
    ok, msg = goto.switch_age(lambda: goto.status(run), lambda *c: goto.ctl(run, *c), sys.argv[4], wait, say=lambda m: print(m, flush=True))
    if not ok:
        print(msg, flush=True)
        sys.exit(6 if msg == goto.STALLED else 3 if "answering" in msg else 5)
text = goto.ctl(run, "teleport", name)
print((text.splitlines() or ["sent"])[-1][:200], flush=True)
low = text.lower()
sys.exit(1 if any(w in low for w in ("error", "refused", "unknown", "not answering", "usage:", "not_found", "not found")) else 0)
"##;

pub fn teleport_command(python: &str, tools: &P, run: &str, map: &str) -> Vec<String> {
    let panel: PB = goto_of(tools).parent().map(P::to_path_buf).unwrap_or_default();
    let mut v: Vec<String> = vec![python.to_string(), "-I".to_string(), "-c".to_string(), TELEPORT_PY.to_string(), panel.to_string_lossy().into_owned(), run.to_string(), map.to_string()];
    if let Some(a) = age(map) {
        v.push(a.to_string());
    }
    v
}

pub fn meaning_teleport(code: Option<i32>) -> String {
    match code {
        Some(0) => "sent: the game took the teleport (whether Link arrived wasn't checked)".to_string(),
        Some(1) => "the game refused the teleport or didn't understand it".to_string(),
        Some(3) => "the game isn't answering".to_string(),
        Some(5) => "the game wasn't ready (a menu, a text box or a scene was up)".to_string(),
        Some(6) => "the game logic stalled".to_string(),
        Some(n) => format!("the teleport tool ended with code {n}, which it doesn't use"),
        None => "the teleport tool didn't finish, or couldn't be started".to_string(),
    }
}

pub fn meaning(code: Option<i32>) -> String {
    match code {
        Some(0) => "arrived: Link was seen at the spot".to_string(),
        Some(1) => "Link never reached the map".to_string(),
        Some(2) => "Link is in the map but not at the spot".to_string(),
        Some(3) => "the game isn't answering".to_string(),
        Some(4) => "the load hung".to_string(),
        Some(5) => "the game never became ready (a menu, a text box or a scene was up)".to_string(),
        Some(6) => "the game logic stalled".to_string(),
        Some(7) => "arrived, but Link couldn't be turned".to_string(),
        Some(n) => format!("the warp tool ended with code {n}, which it doesn't use"),
        None => "the warp tool didn't finish, or couldn't be started".to_string(),
    }
}

fn last(line: &str) -> String {
    line.trim().chars().take(LINE).collect()
}

pub fn rows(text: &str) -> Result<Vec<Row>, String> {
    let j: Json = json::parse(text).map_err(|e| format!("the game list isn't JSON: {e}"))?;
    let all: &[Json] = j.as_arr().ok_or("the game list isn't a list")?;
    let s = |r: &Json, k: &str| r.get(k).and_then(Json::as_str).unwrap_or("").to_string();
    Ok(all.iter().filter_map(|r| Some(Row { pid: u32::try_from(r.get("pid")?.as_i64()?).ok()?, server_pid: r.get("server_pid").and_then(Json::as_i64).and_then(|v| u32::try_from(v).ok()), pipe: s(r, "pipe"), run: s(r, "run"), owner: s(r, "owner"), user: s(r, "user") })).collect())
}

fn tail(p: &str) -> &str {
    p.rsplit(['\\', '/']).next().unwrap_or(p)
}

pub fn manifest_of(run: &str) -> Option<Json> {
    json::parse(&fs::read_to_string(P::new(run).join("manifest.json")).ok()?).ok()
}

const TAKEOVER_LIMIT_S: f64 = 600.0;

pub fn takeover_at(run: &str, now_s: f64) -> bool {
    if run.is_empty() || !now_s.is_finite() {
        return false;
    }
    let p: &P = P::new(run);
    let mut dirs: Vec<PB> = Vec::new();
    dirs.push(p.to_path_buf());
    if let Some(up) = p.parent() {
        dirs.push(up.to_path_buf());
        if let Some(sess) = up.parent() {
            dirs.push(sess.to_path_buf());
        }
    }
    for dir in dirs {
        let path: PB = dir.join("notes").join("takeover.json");
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(j) = json::parse(&raw) else {
            continue;
        };
        let active: bool = j.get("active").and_then(Json::as_bool) == Some(true);
        let ended: bool = !matches!(j.get("ended_t"), None | Some(Json::Null));
        let started: Option<f64> = j.get("started_t").and_then(Json::as_f64);
        if active && !ended && started.is_some_and(|t| t > 0.0 && now_s < t + TAKEOVER_LIMIT_S) {
            return true;
        }
    }
    false
}

pub fn takeover_of(run: &str) -> bool {
    let now_s: f64 = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    takeover_at(run, now_s)
}

const HANDS_ON: &str = "the user's hands-on game";
const OWN: [&str; 4] = ["USER-GAME marker", "not in a session folder under tmp", "not under the playtest folder", "no folder: the user's game"];
const UNSURE: &str = "cannot tell";

pub fn users(why: &str) -> bool {
    !why.contains(UNSURE) && (why.starts_with(HANDS_ON) || OWN.iter().any(|s| why.contains(s)))
}

pub fn target(row: &Row) -> String {
    if !row.run.is_empty() {
        row.run.clone()
    } else if row.pipe.starts_with(r"\\.\pipe\") {
        row.pipe.clone()
    } else {
        format!(r"\\.\pipe\{}", tail(&row.pipe))
    }
}

#[cfg(test)]
pub fn pick(rows: &[Row], pid: u32, manifest: &dyn Fn(&str) -> Option<Json>) -> Result<Row, String> {
    pick_for(rows, pid, manifest, &takeover_of, None)
}

pub fn pick_for(rows: &[Row], pid: u32, manifest: &dyn Fn(&str) -> Option<Json>, takeover: &dyn Fn(&str) -> bool, control_pid: Option<u32>) -> Result<Row, String> {
    let r: &Row = rows.iter().find(|r| r.pid == pid).ok_or("no control pipe was found for this game: it was started without HOS_CONTROL")?;
    let allowed: bool = users(&r.user) || takeover(&r.run) || control_pid == Some(r.pid);
    if !allowed {
        return Err("this game isn't known to be the user's own (and has no active takeover), so DevTools won't control it automatically".to_string());
    }
    if r.run.is_empty() {
        if r.pipe.is_empty() {
            return Err("the playtest tools hold no run folder for this game, so goto can't reach it".to_string());
        }
        return Ok(r.clone());
    }
    let m: Json = manifest(&r.run).ok_or("the run folder of this game has no readable manifest")?;
    let mpid: Option<i64> = m.get("pid").and_then(Json::as_i64);
    let pid_ok: bool = mpid == Some(i64::from(r.pid)) || r.server_pid.is_some_and(|sp| mpid == Some(i64::from(sp)));
    let same: bool = pid_ok && m.get("socket").and_then(Json::as_str).is_some_and(|s| tail(s) == tail(&r.pipe));
    if !same {
        return Err("the run folder's manifest doesn't name this game's pid and pipe".to_string());
    }
    Ok(r.clone())
}

pub fn why_not(tools: bool, pid: Option<u32>, busy: bool, found: Option<&Result<Row, String>>) -> Option<String> {
    if !tools {
        return Some(NEEDS_TOOLS.to_string());
    }
    if pid.is_none() {
        return Some("no running game is connected".to_string());
    }
    if busy {
        return Some("a warp is already running".to_string());
    }
    match found {
        None => Some("still looking for the game's control pipe".to_string()),
        Some(Err(e)) => Some(e.clone()),
        Some(Ok(_)) => None,
    }
}

impl Warps {
    pub fn busy(&self) -> bool {
        lock(&self.book).jobs.iter().any(|j| j.state == State::Running)
    }

    pub fn begin(&self, map: &str, at: V3) -> Result<u64, String> {
        self.begin_as(map, at, false, "")
    }

    pub fn begin_teleport(&self, map: &str) -> Result<u64, String> {
        self.begin_as(map, [0.0; 3], true, "")
    }

    pub fn begin_spawn(&self, map: &str, at: V3, kind: &str) -> Result<u64, String> {
        self.begin_as(map, at, false, kind)
    }

    fn begin_as(&self, map: &str, at: V3, teleport: bool, spawn_kind: &str) -> Result<u64, String> {
        let mut b: MutexGuard<Book> = lock(&self.book);
        if b.jobs.iter().any(|j| j.state == State::Running) {
            return Err("a warp is already running".to_string());
        }
        b.next += 1;
        let id: u64 = b.next;
        b.jobs.push(Job {
            id,
            map: map.to_string(),
            at,
            teleport,
            spawn_kind: spawn_kind.to_string(),
            state: State::Running,
            line: String::new(),
        });
        if b.jobs.len() > KEPT {
            b.jobs.remove(0);
        }
        Ok(id)
    }

    fn edit(&self, id: u64, f: impl FnOnce(&mut Job)) {
        if let Some(j) = lock(&self.book).jobs.iter_mut().find(|j| j.id == id) {
            f(j);
        }
    }

    pub fn note(&self, id: u64, line: &str) {
        self.edit(id, |j| j.line = last(line));
    }

    pub fn finish(&self, id: u64, code: Option<i32>) {
        self.edit(id, |j| j.state = State::Done(code));
    }

    pub fn json(&self, id: u64) -> Option<Json> {
        let b: MutexGuard<Book> = lock(&self.book);
        let j: &Job = b.jobs.iter().find(|j| j.id == id)?;
        let (state, code): (&str, Option<i32>) = match j.state {
            State::Running => ("running", None),
            State::Done(c) => ("done", c),
        };
        let said: String = match (&j.state, j.teleport, !j.spawn_kind.is_empty()) {
            (State::Running, _, _) => String::new(),
            (_, _, true) => meaning_spawn(code),
            (_, true, false) => meaning_teleport(code),
            (_, false, false) => meaning(code),
        };
        let mut out: Json = Json::obj()
            .with("id", Json::Int(j.id as i64))
            .with("state", state.into())
            .with("ok", (j.state == State::Done(Some(0))).into())
            .with("code", code.map(|c| Json::Int(i64::from(c))).unwrap_or(Json::Null))
            .with("meaning", said.into())
            .with("line", j.line.as_str().into())
            .with("teleport", j.teleport.into())
            .with("map", j.map.as_str().into())
            .with("at", Json::Arr(j.at.iter().map(|v| Json::Num(*v)).collect()));
        if !j.spawn_kind.is_empty() {
            out = out.with("spawn", j.spawn_kind.as_str().into());
        }
        Some(out)
    }

    pub fn start(&self, id: u64, argv: Vec<String>) {
        let me: Warps = self.clone();
        thread::spawn(move || {
            let on: Warps = me.clone();
            let code: Option<i32> = run(&argv, LIMIT, Arc::new(move |l: &str| on.note(id, l))).unwrap_or(None);
            me.finish(id, code);
        });
    }
}

fn pump<R: Read + Send + 'static>(r: R, each: Arc<dyn Fn(&str) + Send + Sync>) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        for l in BufReader::new(r).lines().map_while(Result::ok) {
            if !l.trim().is_empty() {
                each(&l);
            }
        }
    })
}

pub fn run(argv: &[String], limit: Dur, each: Arc<dyn Fn(&str) + Send + Sync>) -> Result<Option<i32>, String> {
    let (first, rest): (&String, &[String]) = argv.split_first().ok_or("no command")?;
    let mut c: std::process::Child = Cmd::new(first).args(rest).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("couldn't start {first}: {e}"))?;
    let readers: Vec<thread::JoinHandle<()>> = c.stdout.take().map(|o| pump(o, Arc::clone(&each))).into_iter().chain(c.stderr.take().map(|o| pump(o, Arc::clone(&each)))).collect();
    let end: Inst = Inst::now() + limit;
    let code: Option<i32> = loop {
        match c.try_wait() {
            Ok(Some(s)) => break s.code(),
            Ok(None) if Inst::now() < end => thread::sleep(Dur::from_millis(200)),
            _ => {
                let _ = c.kill();
                let _ = c.wait();
                break None;
            }
        }
    };
    for r in readers {
        let _ = r.join();
    }
    Ok(code)
}

struct Cache {
    pid: Option<u32>,
    at: Option<Inst>,
    out: Option<Result<Vec<Row>, String>>,
    looking: bool,
}

#[derive(Clone)]
pub struct Finder {
    cache: Arc<Mutex<Cache>>,
    asked: Arc<Count>,
}

impl Default for Finder {
    fn default() -> Finder {
        Finder { cache: Arc::new(Mutex::new(Cache { pid: None, at: None, out: None, looking: false })), asked: Arc::new(Count::new(0)) }
    }
}

impl Finder {
    #[cfg(test)]
    pub fn asked(&self) -> usize {
        self.asked.load(Seq::SeqCst)
    }

    fn refresh(&self, tools: &P, c: &mut Cache) {
        if !c.looking && c.at.is_none_or(|t| t.elapsed() >= STALE) {
            c.looking = true;
            let (cache, py): (Arc<Mutex<Cache>>, Vec<String>) = (Arc::clone(&self.cache), vec![PYTHON.to_string(), "-I".to_string(), attach_of(tools).to_string_lossy().into_owned(), "list".to_string(), "--json".to_string()]);
            thread::spawn(move || {
                let text: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
                let sink: Arc<Mutex<String>> = Arc::clone(&text);
                let got: Result<Option<i32>, String> = run(&py, LOOK_LIMIT, Arc::new(move |l: &str| lock(&sink).push_str(&format!("{l}\n"))));
                let out: Result<Vec<Row>, String> = match got {
                    Ok(Some(0)) => rows(&lock(&text)),
                    Ok(_) => Err("the playtest tools' game list didn't finish".to_string()),
                    Err(e) => Err(e),
                };
                let mut c: MutexGuard<Cache> = lock(&cache);
                c.out = Some(out);
                c.at = Some(Inst::now());
                c.looking = false;
            });
        }
    }

    pub fn rows_for(&self, tools: &P, pid: u32) -> Option<Result<Vec<Row>, String>> {
        self.asked.fetch_add(1, Seq::SeqCst);
        let mut c: MutexGuard<Cache> = lock(&self.cache);
        if c.pid != Some(pid) {
            c.pid = Some(pid);
            c.out = None;
            c.at = None;
        }
        self.refresh(tools, &mut c);
        c.out.clone()
    }

    pub fn all_rows(&self, tools: &P) -> Option<Result<Vec<Row>, String>> {
        self.asked.fetch_add(1, Seq::SeqCst);
        let mut c: MutexGuard<Cache> = lock(&self.cache);
        self.refresh(tools, &mut c);
        c.out.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"[{"pid":10,"pipe":"\\\\.\\pipe\\longshot-control-aa","run":"R1","owner":"","user":"the user's hands-on game (h)"},{"pid":11,"pipe":"\\\\.\\pipe\\longshot-control-bb","run":"R2","owner":"boss-souls","user":""},{"pid":12,"pipe":"p","run":"","owner":"","user":"cannot tell (X): treated as the user's"},{"pid":13,"pipe":"q","run":"","owner":"","user":"no folder: the user's game"},{"nopid":1}]"#;

    fn manifest(pid: i64, sock: &str) -> Option<Json> {
        Some(Json::obj().with("pid", Json::Int(pid)).with("socket", sock.into()))
    }

    #[test]
    fn the_command_gives_goto_the_run_the_map_the_units_and_the_age_of_a_child_or_adult_map() {
        let t: PB = PB::from("tools-root");
        let a: Vec<String> = warp_command("python", &t, "run-1", "KokiriForest_Child", [1.5, -2.0, 300.256]);
        assert_eq!(&a[..2], ["python", "-I"]);
        assert!(P::new(&a[2]).ends_with("goto.py") && P::new(&a[2]).starts_with("tools-root"), "{a:?}");
        assert_eq!(&a[3..], ["run-1", "KokiriForest_Child", "1.50", "-2.00", "300.26", "--age", "child"]);
        let b: Vec<String> = warp_command("python", &t, "r", "HyruleField_Adult", [0.0, 0.0, 0.0]);
        assert_eq!(&b[b.len() - 2..], ["--age", "adult"]);
        let c: Vec<String> = warp_command("python", &t, "r", "GanonsTower", [0.0, 0.0, 0.0]);
        assert_eq!(c.len(), 8);
        assert!(!c.iter().chain(&a).chain(&b).any(|x| x == "--face" || x == "--spot"));
    }

    #[test]
    fn the_teleport_command_names_the_run_and_the_map_with_no_position_and_the_age_of_a_child_or_adult_map() {
        let t: PB = PB::from("tools-root");
        let a: Vec<String> = teleport_command("python", &t, "run-1", "KokiriForest_Child");
        assert_eq!(&a[..3], ["python", "-I", "-c"]);
        assert!(a[3].contains("\"teleport\", name"), "{}", a[3]);
        assert!(P::new(&a[4]).starts_with("tools-root") && P::new(&a[4]).ends_with("panel"), "{a:?}");
        assert_eq!(&a[5..], ["run-1", "KokiriForest_Child", "child"]);
        let b: Vec<String> = teleport_command("python", &t, "r", "HyruleField_Adult");
        assert_eq!(&b[5..], ["r", "HyruleField_Adult", "adult"]);
        let c: Vec<String> = teleport_command("python", &t, "r", "GanonsTower");
        assert_eq!(&c[5..], ["r", "GanonsTower"]);
        assert!(!a.iter().chain(&b).chain(&c).skip(4).any(|x| x.parse::<f64>().is_ok() || x == "--face" || x == "--spot"));
    }

    #[test]
    fn a_teleport_is_told_in_its_own_words_and_never_says_arrived() {
        for c in [Some(0), Some(1), Some(3), Some(5), Some(6), Some(7), None] {
            assert!(!meaning_teleport(c).starts_with("arrived"), "{c:?}");
        }
        assert!(meaning_teleport(Some(0)).starts_with("sent") && meaning_teleport(Some(0)).contains("wasn't checked"));
        assert!(meaning_teleport(Some(1)).contains("refused"));
        assert!(meaning_teleport(Some(7)).contains('7'));
    }

    #[test]
    fn a_teleport_takes_the_same_single_slot_as_a_warp_and_is_marked_in_its_answer() {
        let w: Warps = Warps::default();
        let id: u64 = w.begin_teleport("A_Child").unwrap();
        assert!(w.busy());
        assert_eq!(w.begin("B", [0.0; 3]), Err("a warp is already running".to_string()));
        assert_eq!(w.begin_teleport("B"), Err("a warp is already running".to_string()));
        let j: Json = w.json(id).unwrap();
        assert_eq!((j.get("teleport").and_then(Json::as_bool), j.get("meaning").and_then(Json::as_str)), (Some(true), Some("")));
        w.finish(id, Some(0));
        assert!(!w.busy());
        let j: Json = w.json(id).unwrap();
        assert!(j.get("meaning").and_then(Json::as_str).is_some_and(|m| m.starts_with("sent")));
        let id2: u64 = w.begin("B", [0.0; 3]).unwrap();
        w.finish(id2, Some(0));
        assert_eq!(w.json(id2).unwrap().get("teleport").and_then(Json::as_bool), Some(false));
    }

    #[test]
    fn a_child_and_an_adult_map_are_one_family_and_a_name_stays_plain() {
        assert_eq!(family("KokiriForest_Child"), "KokiriForest");
        assert_eq!(family("KokiriForest_Adult"), "KokiriForest");
        assert_eq!(family("GanonsTower"), "GanonsTower");
        assert!(plain_name("A_b1") && !plain_name("") && !plain_name("--age") && !plain_name("a b") && !plain_name(&"a".repeat(81)));
    }

    #[test]
    fn every_exit_code_of_goto_has_words_and_only_zero_says_arrived() {
        for c in 1..=6 {
            assert!(!meaning(Some(c)).starts_with("arrived"), "{c}");
        }
        assert!(meaning(Some(0)).starts_with("arrived"));
        assert!(meaning(None).contains("didn't finish"));
        assert!(meaning(Some(99)).contains("99"));
    }

    #[test]
    fn a_second_warp_is_refused_while_one_runs_and_a_finished_one_is_told_in_words() {
        let w: Warps = Warps::default();
        assert!(!w.busy());
        let id: u64 = w.begin("A", [1.0, 2.0, 3.0]).unwrap();
        assert!(w.busy());
        assert_eq!(w.begin("B", [0.0; 3]), Err("a warp is already running".to_string()));
        w.note(id, "  goto: waiting  ");
        let j: Json = w.json(id).unwrap();
        assert_eq!(j.get("state").and_then(Json::as_str), Some("running"));
        assert_eq!(j.get("line").and_then(Json::as_str), Some("goto: waiting"));
        w.finish(id, Some(2));
        assert!(!w.busy());
        let j: Json = w.json(id).unwrap();
        assert_eq!((j.get("state").and_then(Json::as_str), j.get("ok").and_then(Json::as_bool), j.get("code").and_then(Json::as_i64)), (Some("done"), Some(false), Some(2)));
        assert!(j.get("meaning").and_then(Json::as_str).is_some_and(|m| m.contains("not at the spot")));
        assert!(w.begin("B", [0.0; 3]).is_ok());
        assert!(w.json(999).is_none());
    }

    #[test]
    fn only_the_last_jobs_are_kept() {
        let w: Warps = Warps::default();
        for i in 0..KEPT + 2 {
            let id: u64 = w.begin("A", [0.0; 3]).unwrap();
            assert_eq!(id, i as u64 + 1);
            w.finish(id, Some(0));
        }
        assert!(w.json(1).is_none() && w.json(KEPT as u64 + 2).is_some());
    }

    #[test]
    fn the_game_list_is_read_and_a_row_without_a_pid_is_dropped() {
        let r: Vec<Row> = rows(LIST).unwrap();
        assert_eq!(r.iter().map(|r| r.pid).collect::<Vec<u32>>(), [10, 11, 12, 13]);
        assert!(rows("{").is_err() && rows("{}").is_err());
    }

    #[test]
    fn the_pipe_is_found_only_for_the_connected_game_and_only_when_whose_it_is_is_known() {
        let r: Vec<Row> = rows(LIST).unwrap();
        let ok = |s: &str| manifest(10, s);
        let got: Row = pick(&r, 10, &|_| ok("\\\\.\\pipe\\longshot-control-aa")).unwrap();
        assert_eq!(got.run, "R1");
        let no = |pid: u32| pick(&r, pid, &|_| ok("x")).unwrap_err();
        assert!(no(99).contains("no control pipe"));
        assert!(no(11).contains("isn't known to be the user's own"));
        assert!(no(12).contains("isn't known to be the user's own"));
        assert_eq!(pick(&r, 13, &|_| ok("x")).unwrap().pipe, "q");
        assert!(pick(&[Row { pid: 14, server_pid: None, pipe: String::new(), run: String::new(), owner: String::new(), user: "no folder: the user's game".into() }], 14, &|_| None).unwrap_err().contains("no run folder"));
        assert!(pick(&r, 10, &|_| None).unwrap_err().contains("no readable manifest"));
        assert!(pick(&r, 10, &|_| ok("longshot-control-zz")).unwrap_err().contains("doesn't name"));
        assert!(pick(&r, 10, &|_| manifest(77, "longshot-control-aa")).unwrap_err().contains("doesn't name"));
        let v4: Row = Row { pid: 10, server_pid: Some(77), pipe: "\\\\.\\pipe\\longshot-control-aa".into(), run: "R1".into(), owner: String::new(), user: "the user's hands-on game (h)".into() };
        assert_eq!(pick(&[v4], 10, &|_| manifest(77, "longshot-control-aa")).unwrap().pid, 10);
        let bad_v4: Row = Row { pid: 10, server_pid: Some(78), pipe: "\\\\.\\pipe\\longshot-control-aa".into(), run: "R1".into(), owner: String::new(), user: "the user's hands-on game (h)".into() };
        assert!(pick(&[bad_v4], 10, &|_| manifest(77, "longshot-control-aa")).unwrap_err().contains("doesn't name"));
    }

    #[test]
    fn active_takeover_and_explicit_control_pid_unlock_test_sessions() {
        let r: Vec<Row> = rows(LIST).unwrap();
        let ok = |_: &str| manifest(11, "\\\\.\\pipe\\longshot-control-bb");
        assert!(pick_for(&r, 11, &ok, &|_| true, None).is_ok());
        assert!(pick_for(&r, 11, &ok, &|_| false, Some(11)).is_ok());
        assert!(pick_for(&r, 11, &ok, &|_| false, Some(99)).is_err());

        let base: PB = std::env::temp_dir().join(format!("ootrr-devtools-takeover-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let run_dir: PB = base.join("runs").join("r1");
        let notes_dir: PB = base.join("notes");
        fs::create_dir_all(&run_dir).unwrap();
        fs::create_dir_all(&notes_dir).unwrap();
        let run_str: String = run_dir.to_string_lossy().into_owned();
        let tk: PB = notes_dir.join("takeover.json");
        fs::write(&tk, r#"{"active":true,"started_t":1000.0,"ended_t":null}"#).unwrap();
        assert!(takeover_at(&run_str, 1599.0));
        assert!(!takeover_at(&run_str, 1600.0));
        fs::write(&tk, r#"{"active":false,"started_t":1000.0,"ended_t":null}"#).unwrap();
        assert!(!takeover_at(&run_str, 1200.0));
        fs::write(&tk, r#"{"active":true,"started_t":1000.0,"ended_t":1200.0}"#).unwrap();
        assert!(!takeover_at(&run_str, 1200.0));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn only_the_exact_words_governor_gives_the_user_s_game_count_and_everything_else_is_refused() {
        for (t, yes) in [
            ("the user's hands-on game (handson-1)", true),
            ("USER-GAME marker in folder-x: the user's game", true),
            ("not in a session folder under tmp: the user's own game", true),
            ("not under the playtest folder: the user's own game", true),
            ("no folder: the user's game", true),
            ("", false),
            ("cannot tell (OSError): treated as the user's", false),
            ("relative folder 'x': cannot tell whose it is, treated as the user's", false),
            ("the user's hands-on game (a): cannot tell", false),
            ("a test game", false),
            ("treated as the user's", false),
            ("my the user's hands-on game", false),
        ] {
            assert_eq!(users(t), yes, "{t}");
        }
    }

    #[test]
    fn the_reasons_come_in_order_and_a_found_game_is_the_only_yes() {
        let ok: Result<Row, String> = Ok(Row { pid: 1, server_pid: None, pipe: String::new(), run: String::new(), owner: String::new(), user: String::new() });
        assert_eq!(why_not(false, Some(1), false, Some(&ok)).as_deref(), Some(NEEDS_TOOLS));
        assert!(why_not(true, None, false, Some(&ok)).unwrap().contains("no running game"));
        assert!(why_not(true, Some(1), true, Some(&ok)).unwrap().contains("already running"));
        assert!(why_not(true, Some(1), false, None).unwrap().contains("still looking"));
        assert_eq!(why_not(true, Some(1), false, Some(&Err("no pipe".into()))).as_deref(), Some("no pipe"));
        assert_eq!(why_not(true, Some(1), false, Some(&ok)), None);
    }

    #[test]
    fn a_folder_holds_the_tools_only_when_goto_and_attach_are_there() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-warp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("tools").join("panel")).unwrap();
        fs::create_dir_all(d.join("tools").join("game")).unwrap();
        assert!(!tools_ok(&d));
        fs::write(goto_of(&d), "x").unwrap();
        assert!(!tools_ok(&d));
        fs::write(attach_of(&d), "x").unwrap();
        assert!(tools_ok(&d));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_command_that_can_not_start_has_no_exit_code() {
        let none: Arc<dyn Fn(&str) + Send + Sync> = Arc::new(|_: &str| {});
        assert!(run(&["ootrr-devtools-no-such-program".to_string()], Dur::from_secs(1), none).is_err());
    }

    #[test]
    fn spawn_command_formats_kind_and_optional_at() {
        let tools: PB = PB::from("T");
        let plain: Vec<String> = spawn_command("python", &tools, "run1", "Enemy_Amos", None);
        assert_eq!(plain[0], "python");
        assert_eq!(plain[1], "-I");
        assert!(plain[2].ends_with("ls4ctl.py"));
        assert_eq!(&plain[3..], &["--run", "run1", "spawn", "Enemy_Amos"]);
        let at: Vec<String> = spawn_command("python", &tools, "run1", "Enemy_Amos", Some([1.5, 2.0, -3.25]));
        assert_eq!(&at[3..], &["--run", "run1", "spawn", "Enemy_Amos", "--at", "1.50", "2.00", "-3.25"]);
        let sock: Vec<String> = spawn_command("python", &tools, r"\\.\pipe\longshot-control-aa", "Enemy_Amos", None);
        assert_eq!(&sock[3..], &["--sock", r"\\.\pipe\longshot-control-aa", "spawn", "Enemy_Amos"]);
        let w: Warps = Warps::default();
        let id: u64 = w.begin_spawn("HyruleField_Adult", [1.0, 2.0, 3.0], "Enemy_Amos").unwrap();
        w.finish(id, Some(0));
        let j: Json = w.json(id).unwrap();
        assert_eq!(j.get("spawn").and_then(Json::as_str), Some("Enemy_Amos"));
        assert_eq!(j.get("ok").and_then(Json::as_bool), Some(true));
    }
}
