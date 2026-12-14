use std::path::{Path as P, PathBuf as PB};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use ootrr_core::error::Res;
use ootrr_core::json::Json;
use ootrr_core::slice::data::Data;
use ootrr_web::body;
use ootrr_web::error::{Fail, Hr};
use ootrr_web::req::Req;

use crate::attach;
use crate::files::Files;
use crate::fills::Fills;
use crate::gs;
use crate::gs_map::{self, Index as GsIndex};
use crate::library::{COMMIT, Library};
use crate::live::Live;
use crate::mods;
use crate::names::Names;
use crate::page;
use crate::place;
use crate::mat::V3;
use crate::seeds;
use crate::spots;
use crate::warp::{self, Finder, Row, Warps};
use crate::words::Words;

pub const HOSTS: [&str; 2] = ["127.0.0.1", "localhost"];
const MAX_TILES: usize = 64;

pub struct Answer {
    pub status: u16,
    pub kind: &'static str,
    pub body: Vec<u8>,
    pub open: bool,
}

struct Shown {
    name: String,
    game: Option<PB>,
    lib: Library,
    flags: Option<crate::flags::FlagIndex>,
}

#[derive(Default, Clone)]
struct OpenPaths {
    game: String,
    update: String,
    mods: Vec<String>,
}

pub struct Api {
    names: Mutex<Option<Arc<Names>>>,
    data: OnceLock<Data>,
    words: OnceLock<Words>,
    shown: Mutex<Option<Shown>>,
    live: OnceLock<Mutex<Live>>,
    why: Mutex<String>,
    desktop: bool,
    look: bool,
    tools: Option<PB>,
    modkit: Mutex<Option<PB>>,
    data_dir: Mutex<Option<PB>>,
    paths: Mutex<OpenPaths>,
    warps: Warps,
    finder: Finder,
    placing: Mutex<()>,
    recoloring: Mutex<()>,
    export_to: Option<PB>,
    exporting: AtomicBool,
    fills: Fills,
    gs_data: Mutex<Option<PB>>,
    gs_index: Mutex<Option<Arc<GsIndex>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn once<T>(c: &OnceLock<T>, load: impl FnOnce() -> Res<T>) -> Res<&T> {
    if let Some(v) = c.get() {
        return Ok(v);
    }
    let v: T = load()?;
    Ok(c.get_or_init(|| v))
}

impl Answer {
    fn bytes(kind: &'static str, body: Vec<u8>) -> Answer {
        Answer { status: 200, kind, body, open: false }
    }

    fn json(j: &Json) -> Answer {
        Answer::bytes("application/json", j.to_string().into_bytes())
    }

    pub fn fail(f: &Fail) -> Answer {
        Answer { status: f.status, ..Answer::json(&Json::obj().with("error", f.msg.as_str().into())) }
    }
}

fn own_origin(r: &Req) -> String {
    format!("http://{}", r.head("host").unwrap_or(""))
}

fn probing(r: &Req) -> bool {
    r.param("probe") == Some("1") && r.head("origin").is_none_or(|o| o == own_origin(r))
}

fn texts(j: &Json, k: &str) -> Vec<String> {
    j.get(k).and_then(Json::as_arr).unwrap_or(&[]).iter().filter_map(Json::as_str).map(str::to_string).collect()
}

fn refs(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

impl Api {
    pub fn new(desktop: bool, look: bool) -> Api {
        Api { names: Mutex::new(None), data: OnceLock::new(), words: OnceLock::new(), shown: Mutex::new(None), live: OnceLock::new(), why: Mutex::new(String::new()), desktop, look, tools: None, modkit: Mutex::new(None), data_dir: Mutex::new(None), paths: Mutex::new(OpenPaths::default()), warps: Warps::default(), finder: Finder::default(), placing: Mutex::new(()), recoloring: Mutex::new(()), export_to: None, exporting: AtomicBool::new(false), fills: Fills::new(), gs_data: Mutex::new(None), gs_index: Mutex::new(None) }
    }

    pub fn with_gs_data(self, gs_data: Option<PB>) -> Api {
        *lock(&self.gs_data) = gs_data.filter(|p| p.is_dir());
        self
    }

    fn current_gs_data(&self) -> Option<PB> {
        lock(&self.gs_data).clone()
    }

    fn gs_paths(&self) -> Hr<gs::Paths> {
        let gd: Option<PB> = self.current_gs_data();
        let dd: Option<PB> = self.current_data_dir();
        let mk: Option<PB> = self.current_modkit();
        gs::find(&gs::dirs(gd.as_deref(), dd.as_deref(), mk.as_deref()))
    }

    fn gs_index(&self) -> Option<Arc<GsIndex>> {
        let mut g: MutexGuard<Option<Shown>> = lock(&self.shown);
        if let Some(i) = lock(&self.gs_index).as_ref() {
            return Some(Arc::clone(i));
        }
        let s: &mut Shown = g.as_mut()?;
        let a: Arc<GsIndex> = Arc::new(gs_map::scan(&mut s.lib));
        *lock(&self.gs_index) = Some(Arc::clone(&a));
        Some(a)
    }

    fn gs_need_index(&self) -> Hr<Arc<GsIndex>> {
        self.gs_index().ok_or_else(|| Fail::new(409, "no game folder is open, so the Gold Skulltulas of the maps are not known"))
    }

    fn gs_state(&self) -> Hr<Json> {
        let p: gs::Paths = self.gs_paths()?;
        let l: gs::Loaded = gs::load(&p)?;
        let idx: Option<Arc<GsIndex>> = self.gs_index();
        let why: &str = if idx.is_none() { "no game folder is open, so the maps, vanilla spots and rooms are not known" } else { "" };
        Ok(gs_map::state(idx.as_deref(), &l, &p, why))
    }

    fn gs_map(&self, name: &str) -> Hr<Json> {
        let p: gs::Paths = self.gs_paths()?;
        let l: gs::Loaded = gs::load(&p)?;
        let idx: Arc<GsIndex> = self.gs_need_index()?;
        self.with(|s| gs_map::map_view(&mut s.lib, &idx, &l, name))
    }

    fn gs_check(&self, j: &Json) -> Hr<Json> {
        let map: &str = body::text(j, "map")?;
        let hash: &str = body::text(j, "hash")?;
        let spot: &Json = j.get("spot").ok_or_else(|| Fail::bad("spot is missing"))?;
        let needs: Option<Vec<String>> = j.get("needs").and_then(Json::as_arr).map(|a| a.iter().filter_map(Json::as_str).map(str::to_string).collect());
        let p: gs::Paths = self.gs_paths()?;
        let l: gs::Loaded = gs::load(&p)?;
        let idx: Arc<GsIndex> = self.gs_need_index()?;
        let a: gs_map::Ask = gs_map::Ask { map, hash, spot, needs };
        self.with(|s| gs_map::check(&mut s.lib, &idx, &l, &a))
    }

    fn gs_commit(&self, p: &gs::Paths, cur: &gs::Loaded, doc: &Json) -> Hr<Json> {
        let mut errs: Vec<String> = gs::check_doc(doc, &cur.classes);
        let clean: Json = gs::clean(doc);
        let idx: Option<Arc<GsIndex>> = self.gs_index();
        let said: gs::Said = match &idx {
            Some(i) => gs::doc_warnings(&clean, &cur.classes, &|h| gs_map::vanilla_of(i, h)),
            None => gs::doc_warnings(&clean, &cur.classes, &|_| None),
        };
        errs.extend(said.errors);
        if !errs.is_empty() {
            return Err(Fail::new(422, &format!("{} is not saved: {}", gs::POSITIONS, errs.join(", "))));
        }
        let mut warnings: Vec<String> = said.warnings;
        if let Some(i) = &idx {
            warnings.extend(self.with(|s| gs_map::game_warnings(&mut s.lib, i, &clean))?);
        }
        let v: String = gs::write(&p.positions, &clean)?;
        Ok(Json::obj()
            .with("ok", true.into())
            .with("saved_path", Json::Str(gs::shown(&p.positions)))
            .with("version", v.as_str().into())
            .with("warnings", Json::strs(warnings.iter().map(String::as_str)))
            .with("positions", clean))
    }

    fn gs_save(&self, j: &Json) -> Hr<Json> {
        let p: gs::Paths = self.gs_paths()?;
        let _g: MutexGuard<()> = lock(&self.placing);
        let cur: gs::Loaded = gs::load(&p)?;
        gs::fresh(&cur, j)?;
        let entries: Json = j.get("entries").filter(|e| e.as_arr().is_some()).cloned().ok_or_else(|| Fail::bad("entries must be a list"))?;
        let skipped: Json = j.get("skipped").or_else(|| cur.doc.get("skipped")).cloned().unwrap_or(Json::Arr(Vec::new()));
        let note: Json = j.get("note").or_else(|| cur.doc.get("note")).cloned().unwrap_or_else(|| gs::NOTE.into());
        let doc: Json = Json::obj().with("format", Json::Int(1)).with("note", note).with("entries", entries).with("skipped", skipped);
        self.gs_commit(&p, &cur, &doc)
    }

    fn gs_entry(&self, j: &Json) -> Hr<Json> {
        let e: &Json = j.get("entry").ok_or_else(|| Fail::bad("entry is missing"))?;
        let p: gs::Paths = self.gs_paths()?;
        let _g: MutexGuard<()> = lock(&self.placing);
        let cur: gs::Loaded = gs::load(&p)?;
        gs::fresh(&cur, j)?;
        let doc: Json = gs::upsert(&gs::clean(&cur.doc), e);
        self.gs_commit(&p, &cur, &doc)
    }

    fn gs_delete(&self, r: &Req) -> Hr<Answer> {
        if r.head("origin") != Some(own_origin(r).as_str()) {
            return Err(Fail::deny("Gold Skulltula edits are accepted from this program's own page only"));
        }
        let hash: &str = r.param("hash").ok_or_else(|| Fail::bad("hash is missing"))?;
        let p: gs::Paths = self.gs_paths()?;
        let _g: MutexGuard<()> = lock(&self.placing);
        let cur: gs::Loaded = gs::load(&p)?;
        gs::fresh_str(&cur, r.param("version"))?;
        let doc: Json = gs::remove(&gs::clean(&cur.doc), hash).ok_or_else(|| Fail::new(404, &format!("{} has no entry with hash {hash}", gs::POSITIONS)))?;
        Ok(Answer::json(&self.gs_commit(&p, &cur, &doc)?))
    }

    fn silver_file(&self) -> Hr<PB> {
        let mk: PB = self.current_modkit().ok_or_else(|| Fail::new(409, "this program was started without --modkit, so it has no silver rooms file"))?;
        Ok(crate::silver_rooms::path(&mk))
    }

    fn silver_post(&self, j: &Json) -> Hr<Answer> {
        let f: PB = self.silver_file()?;
        let gf: PB = self.gates_file()?;
        let _g: MutexGuard<()> = lock(&self.placing);
        let mut shown: MutexGuard<Option<Shown>> = lock(&self.shown);
        let lib_opt: Option<&mut crate::library::Library> = shown.as_mut().map(|s| &mut s.lib);
        let (status, body): (u16, Json) = crate::silver_rooms::post(&f, &gf, j, lib_opt)?;
        Ok(Answer { status, ..Answer::json(&body) })
    }

    fn silver_gates(&self, map: &str) -> Hr<Json> {
        let Some(mk) = self.current_modkit() else {
            return Ok(Json::obj());
        };
        let gf: PB = crate::gates::path(&mk);
        if !gf.is_file() {
            return Ok(Json::obj());
        }
        let listed: Json = {
            let _g: MutexGuard<()> = lock(&self.placing);
            crate::gates::list(&gf, None)?
        };
        let mut out: Vec<(String, Json)> = Vec::new();
        for (k, v) in listed.get("gates").and_then(Json::as_obj).unwrap_or(&[]) {
            if crate::gates::matches_map(k, v, map) {
                out.push((k.clone(), v.clone()));
            }
        }
        Ok(Json::Obj(out))
    }

    fn silver_targets(&self, map: &str) -> Hr<Json> {
        if !warp::plain_name(map) {
            return Err(Fail::bad("that is not a map name"));
        }
        let gates: Json = self.silver_gates(map)?;
        let chests: Result<Vec<Json>, Fail> = self.with(|s| {
            let files: Vec<String> = gs_map::files_of(&s.lib, map)?;
            let site: gs_map::Site = gs_map::site(&mut s.lib, &files)?;
            let mut out: Vec<Json> = Vec::new();
            for t in &site.things {
                if !t.gyaml.starts_with("Obj_TBox") {
                    continue;
                }
                let pos: Json = Json::Arr(
                    t.pos
                        .iter()
                        .map(|x| {
                            let r: f64 = (x * 1000.0).round() / 1000.0;
                            Json::Num(if r == 0.0 { 0.0 } else { r })
                        })
                        .collect(),
                );
                let room: Json = t.room.map_or(Json::Null, |v| Json::Int(v as i64));
                out.push(
                    Json::obj()
                        .with("hash", t.hash.to_string().as_str().into())
                        .with("gyaml", t.gyaml.as_str().into())
                        .with("pos", pos)
                        .with("room", room),
                );
            }
            Ok(out)
        });
        match chests {
            Ok(list) => Ok(Json::obj()
                .with("map", map.into())
                .with("gates", gates)
                .with("chests", Json::Arr(list))
                .with("game_open", true.into())),
            Err(f) if f.status == 409 => Ok(Json::obj()
                .with("map", map.into())
                .with("gates", gates)
                .with("chests", Json::Arr(Vec::new()))
                .with("game_open", false.into())
                .with("why", f.msg.as_str().into())),
            Err(f) => Err(f),
        }
    }

    fn silver_game(&self, j: &Json) -> Hr<Json> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let tools: &P = self.tools.as_deref().ok_or_else(|| no(warp::NEEDS_TOOLS))?;
        if !warp::ls4ctl_of(tools).is_file() {
            return Err(no("silver editing needs tools/game/ls4ctl.py"));
        }
        let op: crate::silver_live::Op = crate::silver_live::parse(j)?;
        let (row, here): (Row, String) = self.game_ctl(false)?;
        crate::silver_live::validate(&op, Some(&here))?;
        let target: String = warp::target(&row);
        let argv: Vec<String> = crate::silver_live::argv(crate::silver_live::python_bin(), tools, &target, &op);
        let text: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
        let sink: Arc<Mutex<String>> = Arc::clone(&text);
        let got: Result<Option<i32>, String> = warp::run(
            &argv,
            std::time::Duration::from_secs(5),
            Arc::new(move |l: &str| lock(&sink).push_str(&format!("{l}\n"))),
        );
        let out: String = lock(&text).clone();
        match got {
            Ok(Some(0)) => crate::silver_live::reply(&out).map_err(|e| Fail::new(502, &e)),
            Ok(Some(code)) => {
                let msg: String = match crate::silver_live::last_line(&out) {
                    Some(l) => format!("silver command failed (code {code}): {l}"),
                    None => format!("silver command failed (code {code})"),
                };
                Err(Fail::new(502, &msg))
            }
            Ok(None) => Err(Fail::new(504, "the silver tool did not finish within 5 s")),
            Err(e) => Err(Fail::new(500, &e)),
        }
    }

    fn recolor_game(&self, j: &Json) -> Hr<Json> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let tools: &P = self.tools.as_deref().ok_or_else(|| no(warp::NEEDS_TOOLS))?;
        if !warp::ls4ctl_of(tools).is_file() {
            return Err(no("actor recolor needs tools/game/ls4ctl.py"));
        }
        let op: crate::recolor::Op = crate::recolor::parse(j)?;
        let (row, _): (Row, String) = self.game_ctl(false)?;
        let Ok(_guard) = self.recoloring.try_lock() else {
            return Err(no("a recolor command is already running"));
        };
        let target: String = warp::target(&row);
        crate::recolor::execute(tools, &target, &op)
    }

    pub fn with_export_to(mut self, to: Option<PB>) -> Api {
        self.export_to = to;
        self
    }

    fn export(&self, j: &Json) -> Hr<Json> {
        let check_only: bool = j.get("check").and_then(Json::as_bool).unwrap_or(false);
        let mk: Option<PB> = self.current_modkit();
        let p: crate::export::Plan = crate::export::plan(mk.as_deref(), self.export_to.as_deref(), check_only)?;
        if self.exporting.swap(true, Ordering::SeqCst) {
            return Err(Fail::new(409, "an export is already running; wait for it to end"));
        }
        let out: Json = crate::export::run(&p);
        self.exporting.store(false, Ordering::SeqCst);
        Ok(out)
    }

    fn placements_file(&self) -> Hr<PB> {
        let mk: PB = self.current_modkit().ok_or_else(|| Fail::new(409, "this program was started without --modkit, so it has no placements file"))?;
        Ok(crate::placements::path(&mk))
    }

    fn place(&self, j: &Json) -> Hr<Json> {
        let f: PB = self.placements_file()?;
        let mk: PB = self.current_modkit().ok_or_else(|| Fail::new(409, "this program was started without --modkit"))?;
        let c: place::Click = place::parse(j)?;
        place::placeable(&mk, &c.kind)?;
        let kind: &ootrr_core::enemy_rando::data::Kind = place::kind_of(&c.kind)?;
        let (base, age): (&str, &str) = (place::base_of(&c.variant), place::age_of(&c.variant));
        let _g: MutexGuard<()> = lock(&self.placing);
        let doc: Json = crate::placements::list(&f, Some(base))?;
        let rows: &[Json] = doc.get("placements").and_then(Json::as_arr).unwrap_or(&[]);
        place::crowd(rows, base, age, &c.kind)?;
        let rule: attach::Rule = attach::rule(kind, c.normal)?;
        let (put, spot, room): (Result<attach::Put, String>, Option<Json>, Option<i32>) = self.with(|s| {
            s.lib.def(&c.variant)?;
            place::settle(&mut s.lib, kind, &c, rule)
        })?;
        let put: attach::Put = place::aim(rule, put.map_err(|m| Fail::new(409, &format!("{} is refused: {m}", c.kind)))?, c.turn);
        let spot: Json = spot.ok_or_else(|| place::too_tight(kind))?;
        let warning: Option<String> = self.with(|s| crate::movers::warn(&mut s.lib, &c.variant, put.at, &spot))?;
        let ver: &str = doc.get("version").and_then(Json::as_str).unwrap_or("");
        let add: Json = Json::obj().with("op", "add".into()).with("version", ver.into()).with("record", place::record(&c, &put, base, age, spot, room));
        let done: Json = crate::placements::edit(&f, &add)?;
        Ok(match warning {
            Some(w) => done.with("warning", w.as_str().into()),
            None => done,
        })
    }

    fn goal(&self, variant: &str) -> Hr<Json> {
        let f: PB = self.placements_file()?;
        let mk: PB = self.current_modkit().ok_or_else(|| Fail::new(409, "this program was started without --modkit"))?;
        let listed: Json = crate::placements::list(&f, None)?;
        let rows: &[Json] = listed.get("placements").and_then(Json::as_arr).unwrap_or(&[]);
        let not_goal: std::collections::BTreeSet<String> = crate::tables::not_goal(&mk.join("data"));
        let n: usize = self.with(|s| Ok(crate::reshuffle::goal(&mut s.lib, variant, rows, &not_goal)?.len()))?;
        Ok(Json::obj().with("map", variant.into()).with("in_goal", Json::Int(n as i64)).with("target", Json::Int((crate::reshuffle::TIMES * n) as i64)))
    }

    fn reshuffle(&self, j: &Json) -> Hr<Json> {
        let f: PB = self.placements_file()?;
        let mk: PB = self.current_modkit().ok_or_else(|| Fail::new(409, "this program was started without --modkit"))?;
        let variant: String = body::text(j, "map")?.to_string();
        let target: Option<usize> = match j.get("target") {
            None | Some(Json::Null) => None,
            Some(v) => Some(v.as_f64().filter(|x| *x >= 0.0 && x.fract() == 0.0 && *x <= crate::reshuffle::MOST as f64).ok_or_else(|| Fail::bad(&format!("target must be a whole number from 0 to {}", crate::reshuffle::MOST)))? as usize),
        };
        let names: Arc<Names> = self.names()?;
        let listed: Json = crate::placements::list(&f, None)?;
        let job: crate::reshuffle::Job = crate::reshuffle::Job { variant, target, seed: crate::reshuffle::seed(), stamp: crate::reshuffle::today() };
        let out: crate::reshuffle::Out = self.with(|s| {
            s.lib.def(&job.variant)?;
            let game: &P = s.game.as_deref().ok_or_else(|| ootrr_core::error::Error::Msg("a reshuffle reads the game from one folder or package, and this program was opened with an update as well".into()))?;
            let mut rf: ootrr_core::romfs::Romfs = ootrr_core::romfs::Romfs::open(game)?;
            crate::reshuffle::plan(&mut s.lib, &names, &mut rf, &mk.join("data"), &listed, &job)
        })?;
        Ok(out.summary.with("batch", out.batch))
    }

    fn copy_age(&self, j: &Json) -> Hr<Json> {
        let f: PB = self.placements_file()?;
        let mk: PB = self.current_modkit().ok_or_else(|| Fail::new(409, "this program was started without --modkit"))?;
        let _g: MutexGuard<()> = lock(&self.placing);
        let base: &str = place::base_of(body::text(j, "map")?);
        let doc: Json = crate::placements::list(&f, Some(base))?;
        let rows: &[Json] = doc.get("placements").and_then(Json::as_arr).unwrap_or(&[]);
        let p: crate::copy_age::Plan = crate::copy_age::plan(rows, j)?;
        place::placeable(&mk, &p.kind)?;
        let kind: &ootrr_core::enemy_rando::data::Kind = place::kind_of(&p.kind)?;
        place::crowd(rows, &p.base, p.age, &p.kind)?;
        if !self.with(|s| Ok(s.lib.def(&p.to).is_ok()))? {
            return Err(crate::copy_age::no_variant(&p));
        }
        let put: Result<attach::Put, String> = self.with(|s| crate::copy_age::settle(&mut s.lib, &p, kind))?;
        let put: attach::Put = put.map_err(|m| crate::copy_age::refused(&p, &m))?;
        let (spot, room): (Option<Json>, Option<i32>) = self.with(|s| place::measure(&mut s.lib, &p.to, kind, put.at))?;
        let spot: Json = spot.ok_or_else(|| place::too_tight(kind))?;
        Ok(crate::copy_age::finish(&p, &put, spot, room))
    }

    fn respot(&self, cur: Option<&Json>, j: Json) -> Hr<Json> {
        let Some(a) = crate::respot::ask(cur, &j)? else {
            return Ok(j);
        };
        let kind: &ootrr_core::enemy_rando::data::Kind = place::kind_of(&a.kind)?;
        let v: Option<String> = self.with(|s| Ok(a.variants.iter().find(|v| s.lib.def(v).is_ok()).cloned()))?;
        let v: String = v.ok_or_else(|| Fail::new(409, &format!("no map named {} is in this game folder, so the moved enemy's spot can't be measured", a.variants.join(" or "))))?;
        let (spot, _): (Option<Json>, Option<i32>) = self.with(|s| place::measure(&mut s.lib, &v, kind, a.at))?;
        let spot: Json = spot.ok_or_else(|| place::too_tight(kind))?;
        Ok(crate::respot::with_spot(&j, spot))
    }

    fn gates_file(&self) -> Hr<PB> {
        let mk: PB = self.current_modkit().ok_or_else(|| Fail::new(409, "this program was started without --modkit, so it has no gates file"))?;
        Ok(crate::gates::path(&mk))
    }

    pub fn with_tools(mut self, tools: Option<PB>) -> Api {
        self.tools = tools.filter(|t| warp::tools_ok(t));
        self
    }

    pub fn with_modkit(self, modkit: Option<PB>) -> Api {
        *lock(&self.modkit) = modkit.filter(|p| p.is_dir());
        self
    }

    pub fn with_data_dir(self, data_dir: Option<PB>) -> Api {
        *lock(&self.data_dir) = data_dir.filter(|p| p.is_dir());
        self
    }

    fn current_modkit(&self) -> Option<PB> {
        lock(&self.modkit).clone()
    }

    fn current_data_dir(&self) -> Option<PB> {
        lock(&self.data_dir).clone()
    }

    fn found(&self, pid: Option<u32>) -> Option<Result<Row, String>> {
        let (tools, pid): (&P, u32) = (self.tools.as_deref()?, pid?);
        let rows: Result<Vec<Row>, String> = self.finder.rows_for(tools, pid)?;
        Some(rows.and_then(|r| warp::pick(&r, pid, &warp::manifest_of)))
    }

    fn live_state(&self, probe: bool) -> Res<Json> {
        let mut j: Json = self.live()?.state();
        self.add_warp(&mut j, probe);
        Ok(j)
    }

    fn add_warp(&self, j: &mut Json, probe: bool) {
        if probe && j.get("live").and_then(Json::as_bool) == Some(true) {
            let pid: Option<u32> = j.get("pid").and_then(Json::as_i64).and_then(|p| u32::try_from(p).ok());
            let why: Option<String> = warp::why_not(self.tools.is_some(), pid, self.warps.busy(), self.found(pid).as_ref());
            j.put("warp", Json::obj().with("ok", why.is_none().into()).with("why", why.unwrap_or_default().into()));
        }
    }

    fn game(&self) -> Hr<(Row, String)> {
        self.game_ctl(true)
    }

    fn game_ctl(&self, check_busy: bool) -> Hr<(Row, String)> {
        let no = |m: &str| Fail::new(409, m);
        let state: Json = self.live()?.state();
        if state.get("live").and_then(Json::as_bool) != Some(true) {
            return Err(no("no running game is connected"));
        }
        let pid: Option<u32> = state.get("pid").and_then(Json::as_i64).and_then(|p| u32::try_from(p).ok());
        let here: &str = state.get("map").and_then(Json::as_str).unwrap_or("");
        let found: Option<Result<Row, String>> = self.found(pid);
        if let Some(why) = warp::why_not(true, pid, check_busy && self.warps.busy(), found.as_ref()) {
            return Err(no(&why));
        }
        let Some(Ok(row)) = found else {
            return Err(no("no control pipe was found for this game"));
        };
        Ok((row, here.to_string()))
    }

    fn teleport(&self, j: &Json) -> Hr<Json> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let tools: &P = self.tools.as_deref().ok_or_else(|| no(warp::NEEDS_TOOLS))?;
        let map: &str = body::text(j, "map")?;
        if !warp::plain_name(map) {
            return Err(Fail::bad("that is not a map name"));
        }
        let (row, _): (Row, String) = self.game()?;
        let known: bool = self.with(|s| Ok(s.lib.defs.iter().any(|d| d.base == map)))?;
        if !known {
            return Err(no(&format!("{map} is no map of the open game")));
        }
        let id: u64 = self.warps.begin_teleport(map).map_err(|m| no(&m))?;
        self.warps.start(id, warp::teleport_command("python", tools, &warp::target(&row), map));
        Ok(Json::obj().with("id", Json::Int(id as i64)))
    }

    fn warp(&self, j: &Json) -> Hr<Json> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let tools: &P = self.tools.as_deref().ok_or_else(|| no(warp::NEEDS_TOOLS))?;
        let map: &str = body::text(j, "map")?;
        let num = |k: &str| j.get(k).and_then(Json::as_f64).filter(|v| v.is_finite()).ok_or_else(|| Fail::bad(&format!("{k} must be a number")));
        let at: V3 = [num("x")?, num("y")?, num("z")?];
        if !warp::plain_name(map) {
            return Err(Fail::bad("that is not a map name"));
        }
        let (row, here): (Row, String) = self.game_ctl(false)?;
        if warp::family(&here) != warp::family(map) {
            return Err(no(&format!("the game is in {here}; a warp works inside the game's own map, and this is {map}")));
        }
        let floor: Result<V3, String> = self.with(|s| {
            if !s.lib.defs.iter().any(|d| d.base == map) {
                return Ok(Err(format!("{map} is no map of the open game")));
            }
            let n: Arc<Names> = self.names()?;
            Ok(spots::floor_under(&mut s.lib, &n, map, at))
        })?;
        let floor: V3 = floor.map_err(|m| no(&m))?;
        let id: u64 = self.warps.begin(map, floor).map_err(|m| no(&m))?;
        self.warps.start(id, warp::warp_command("python", tools, &warp::target(&row), map, floor));
        Ok(Json::obj().with("id", Json::Int(id as i64)).with("at", Json::Arr(floor.iter().map(|v| Json::Num(*v)).collect())))
    }

    fn spawn(&self, j: &Json) -> Hr<Json> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let tools: &P = self.tools.as_deref().ok_or_else(|| no(warp::NEEDS_TOOLS))?;
        if !warp::ls4ctl_of(tools).is_file() {
            return Err(no("spawn needs tools/game/ls4ctl.py"));
        }
        let kind: &str = body::text(j, "kind")?;
        if !warp::plain_name(kind) {
            return Err(Fail::bad("that is not an actor kind name"));
        }
        let at: Option<V3> = if let Some(arr) = j.get("pos").and_then(Json::as_arr) {
            if arr.len() != 3 {
                return Err(Fail::bad("pos must be [x, y, z]"));
            }
            let mut v: V3 = [0.0; 3];
            for (i, item) in arr.iter().enumerate() {
                v[i] = item.as_f64().filter(|n| n.is_finite()).ok_or_else(|| Fail::bad("pos must be finite numbers"))?;
            }
            Some(v)
        } else if j.get("x").is_some() || j.get("y").is_some() || j.get("z").is_some() {
            let num = |k: &str| j.get(k).and_then(Json::as_f64).filter(|v| v.is_finite()).ok_or_else(|| Fail::bad(&format!("{k} must be a number")));
            Some([num("x")?, num("y")?, num("z")?])
        } else {
            None
        };
        let (row, here): (Row, String) = self.game_ctl(false)?;
        let id: u64 = self.warps.begin_spawn(&here, at.unwrap_or([0.0; 3]), kind).map_err(|m| no(&m))?;
        self.warps.start(id, warp::spawn_command("python", tools, &warp::target(&row), kind, at));
        Ok(Json::obj().with("id", Json::Int(id as i64)).with("kind", kind.into()))
    }

    fn names(&self) -> Res<Arc<Names>> {
        let mut g: MutexGuard<Option<Arc<Names>>> = lock(&self.names);
        if let Some(n) = g.as_ref() {
            return Ok(Arc::clone(n));
        }
        let ov: Option<PB> = self.current_data_dir();
        let dir: Option<PB> = crate::editor::data_dir(ov.as_deref());
        let loaded: Arc<Names> = Arc::new(Names::load_from(dir.as_deref())?);
        *g = Some(Arc::clone(&loaded));
        Ok(loaded)
    }

    fn invalidate_names(&self) {
        *lock(&self.names) = None;
    }

    fn data(&self) -> Res<&Data> {
        once(&self.data, Data::load)
    }

    fn words(&self) -> Res<&Words> {
        once(&self.words, crate::need::words)
    }

    fn live(&self) -> Res<MutexGuard<'_, Live>> {
        Ok(lock(once(&self.live, || Ok(Mutex::new(Live::new()?)))?))
    }

    pub fn open(&self, game: &P, update: Option<&P>, folders: &[PB]) -> Res<usize> {
        let mut slot: MutexGuard<Option<Shown>> = lock(&self.shown);
        let found: Vec<mods::Mod> = mods::all(folders)?;
        let lib: Library = Library::open(Files::open(game, update)?, found)?;
        let name: String = game.file_name().and_then(|n| n.to_str()).unwrap_or("game").to_string();
        let n: usize = lib.defs.len();
        *slot = Some(Shown { name, game: update.is_none().then(|| game.to_path_buf()), lib, flags: None });
        *lock(&self.gs_index) = None;
        *lock(&self.paths) = OpenPaths {
            game: game.to_string_lossy().into_owned(),
            update: update.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
            mods: folders.iter().map(|p| p.to_string_lossy().into_owned()).collect(),
        };
        Ok(n)
    }

    pub fn note(&self, why: &str) {
        *lock(&self.why) = why.to_string();
    }

    fn with<T>(&self, f: impl FnOnce(&mut Shown) -> Res<T>) -> Hr<T> {
        let mut g: MutexGuard<Option<Shown>> = lock(&self.shown);
        let s: &mut Shown = g.as_mut().ok_or_else(|| Fail::new(409, "no game folder is open"))?;
        Ok(f(s)?)
    }

    fn info(&self) -> Json {
        let g: MutexGuard<Option<Shown>> = lock(&self.shown);
        let paths: OpenPaths = lock(&self.paths).clone();
        let mk: String = self.current_modkit().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let dd_set: Option<PB> = self.current_data_dir();
        let dd_res: String = crate::editor::data_dir(dd_set.as_deref()).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        Json::obj()
            .with("commit", COMMIT.into())
            .with("version", env!("CARGO_PKG_VERSION").into())
            .with("desktop", self.desktop.into())
            .with("live", (self.desktop && self.look).into())
            .with("open", g.is_some().into())
            .with("game", g.as_ref().map(|s| Json::from(s.name.as_str())).unwrap_or(Json::Null))
            .with("game_path", paths.game.as_str().into())
            .with("update_path", paths.update.as_str().into())
            .with("mod_paths", Json::strs(paths.mods.iter().map(String::as_str)))
            .with("modkit_path", mk.as_str().into())
            .with("data_dir", dd_set.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default().as_str().into())
            .with("resolved_data_dir", dd_res.as_str().into())
            .with("why", lock(&self.why).as_str().into())
    }

    fn get(&self, r: &Req) -> Hr<Answer> {
        let p = |k: &str| r.param(k).ok_or_else(|| Fail::bad(&format!("{k} is missing")));
        Ok(match r.path.as_str() {
            "/api/info" => Answer::json(&self.info()),
            "/api/maps" => Answer::json(&self.with(|s| Ok(s.lib.list(&*self.names()?)))?),
            "/api/map" => {
                let n: &str = p("name")?;
                Answer::json(&self.with(|s| {
                    let names: Arc<Names> = self.names()?;
                    let mut page: Json = s.lib.page(n, &names)?;
                    if let Some(note) = crate::audit::viewer_guess(&mut s.lib, &names, n).ok().flatten() {
                        if let Json::Obj(v) = &mut page {
                            if let Some(e) = v.iter_mut().find(|e| e.0 == "notes") {
                                if let Json::Arr(a) = &mut e.1 {
                                    a.push(note.as_str().into());
                                }
                            }
                        }
                    }
                    Ok(page)
                })?)
            }
            "/api/tiles" => {
                let (n, ids): (&str, &str) = (p("map")?, p("ids")?);
                let ids: Vec<&str> = ids.split(',').collect();
                if ids.len() > MAX_TILES {
                    return Err(Fail::bad(&format!("more than {MAX_TILES} tiles in one request")));
                }
                Answer::bytes("application/octet-stream", self.with(|s| s.lib.tiles(n, &ids, &*self.names()?))?)
            }
            "/api/search" => Answer::json(&crate::search::all(&*self.names()?)),
            "/api/mismatch" => Answer::json(&self.with(|s| crate::search::mismatch(&mut s.lib, &*self.names()?))?),
            "/api/versions" => {
                let pick: Option<usize> = match r.param("mod") {
                    Some(t) => Some(t.parse().map_err(|_| Fail::bad("mod is not a number"))?),
                    None => None,
                };
                Answer::json(&self.with(|s| {
                    let n: Arc<Names> = self.names()?;
                    crate::versions::all(&mut s.lib, pick, &n.entries, &n.logic)
                })?)
            }
            "/api/check" => Answer::json(&crate::search::card(&*self.names()?, p("name")?)),
            "/api/boxes" => Answer::json(&self.with(|s| s.lib.boxes())?),
            "/api/presets" => Answer::json(&seeds::presets_json()?),
            p if p.starts_with("/api/live") && !self.look => Answer { open: true, ..Answer::json(&Json::obj().with("live", false.into()).with("why", "this program was told not to look for a running game".into())) },
            "/api/live" if self.desktop => Answer { open: true, ..Answer::json(&self.live_state(probing(r))?) },
            "/api/warp" => {
                let id: u64 = p("id")?.parse().map_err(|_| Fail::bad("id is not a number"))?;
                Answer::json(&self.warps.json(id).ok_or_else(|| Fail::new(404, "no warp has that id (only the last few are kept)"))?)
            }
            "/api/live/seed" if self.desktop => Answer { open: true, ..Answer::json(&self.live()?.seed()) },
            "/api/live/save" if self.desktop => Answer { open: true, ..Answer::json(&self.live()?.save()) },
            "/api/mod-seed" => {
                let i: usize = p("mod")?.parse().map_err(|_| Fail::bad("mod is not a number"))?;
                Answer::json(&self.with(|s| match s.lib.mods.get(i) {
                    Some(m) => seeds::of_mod(&m.root),
                    None => Ok(Json::obj().with("seed", Json::Null)),
                })?)
            }
            "/api/graph/index" | "/data/logic-graphs/index.json" => Answer::json(&self.with(|s| crate::graph::index(&mut s.lib))?),
            "/api/graph/kinds" | "/data/logic-graphs/kinds.json" => Answer::json(&self.with(|s| crate::graph::kinds(&mut s.lib))?),
            "/api/graph/gates" | "/data/logic-graphs/gates.json" => Answer::json(&Json::obj().with("gates", Json::obj()).with("maps", Json::obj())),
            "/api/graph/map" => {
                let name: &str = p("name")?;
                let mi: Option<usize> = match r.param("mod") {
                    Some("none") | Some("") => None,
                    Some(t) => Some(t.parse().map_err(|_| Fail::bad("mod is not a number"))?),
                    None => self.with(|s| Ok(if s.lib.mods.is_empty() { None } else { Some(0) }))?,
                };
                Answer::json(&self.with(|s| crate::graph::map_graphs(&mut s.lib, name, mi))?)
            }
            "/api/graph/ai" => {
                let kind: &str = p("kind")?;
                let mi: Option<usize> = match r.param("mod") {
                    Some("none") | Some("") => None,
                    Some(t) => Some(t.parse().map_err(|_| Fail::bad("mod is not a number"))?),
                    None => self.with(|s| Ok(s.lib.mods.iter().enumerate().rev().find(|(_, m)| m.read(&format!("Pack/Actor/{kind}.pack.zs")).ok().flatten().is_some()).map(|(i, _)| i)))?,
                };
                Answer::json(&self.with(|s| crate::graph::ai_graphs(&mut s.lib, kind, mi))?)
            }
            "/api/graph/pack" => {
                let kind: &str = p("kind")?;
                Answer::json(&self.with(|s| crate::graph::pack_one(&mut s.lib, kind))?)
            }
            "/api/graph/check-actor" => {
                let kind: &str = p("kind")?;
                let mi: Option<usize> = match r.param("mod") {
                    Some("none") | Some("") => None,
                    Some(t) => Some(t.parse().map_err(|_| Fail::bad("mod is not a number"))?),
                    None => self.with(|s| Ok(s.lib.mods.iter().enumerate().rev().find(|(_, m)| m.read(&format!("Pack/Actor/{kind}.pack.zs")).ok().flatten().is_some()).map(|(i, _)| i)))?,
                };
                Answer::json(&self.with(|s| crate::check_actor::check(&mut s.lib, kind, mi))?)
            }
            "/api/graph/ainb" => {
                let rel: &str = p("path")?;
                let mi: Option<usize> = match r.param("mod") {
                    Some("none") | Some("") => None,
                    Some(t) => Some(t.parse().map_err(|_| Fail::bad("mod is not a number"))?),
                    None => self.with(|s| Ok(if s.lib.mods.is_empty() { None } else { Some(0) }))?,
                };
                Answer::json(&self.with(|s| crate::graph::standalone_ainb(&mut s.lib, rel, mi))?)
            }
            "/api/graph/eventflow" => {
                let name: &str = p("name")?;
                let mi: Option<usize> = match r.param("mod") {
                    Some("none") | Some("") => None,
                    Some(t) => Some(t.parse().map_err(|_| Fail::bad("mod is not a number"))?),
                    None => self.with(|s| Ok(if s.lib.mods.is_empty() { None } else { Some(0) }))?,
                };
                Answer::json(&self.with(|s| crate::eventflow::eventflow_graph(&mut s.lib, name, mi))?)
            }
            "/api/flags/summary" => Answer::json(&self.with(|s| {
                if s.flags.is_none() {
                    s.flags = Some(crate::flags::FlagIndex::build(&mut s.lib)?);
                }
                Ok(s.flags.as_ref().unwrap().summary_json())
            })?),
            "/api/flags/detail" => {
                let q: &str = p("q")?;
                let res: Option<Json> = self.with(|s| {
                    if s.flags.is_none() {
                        s.flags = Some(crate::flags::FlagIndex::build(&mut s.lib)?);
                    }
                    Ok(s.flags.as_ref().unwrap().detail_json(q))
                })?;
                Answer::json(&res.ok_or_else(|| Fail::new(404, "no flag matches that name or hash"))?)
            }
            "/api/tables/summary" => {
                let mk: Option<PB> = self.current_modkit();
                Answer::json(&self.with(|s| crate::tables::summary(&mut s.lib, mk.as_deref()))?)
            }
            "/api/enemies/placements" => {
                let mk: Option<PB> = self.current_modkit();
                Answer::json(&crate::enemies::placements(mk.as_deref(), p("map")?)?)
            }
            "/api/enemies/gates" => {
                let mk: Option<PB> = self.current_modkit();
                Answer::json(&crate::enemies::gates(mk.as_deref(), p("map")?)?)
            }
            "/api/enemies/goal" => Answer::json(&self.goal(p("map")?)?),
            "/api/enemies/kinds" => {
                let mk: Option<PB> = self.current_modkit();
                Answer::json(&crate::enemies::kinds(mk.as_deref())?)
            }
            "/api/enemies/fills" => {
                let mk: Option<PB> = self.current_modkit();
                Answer::json(&self.fills.summary(mk.as_deref())?)
            }
            "/api/enemies/fill" => {
                let mk: Option<PB> = self.current_modkit();
                Answer::json(&self.fills.map_rows(mk.as_deref(), p("index")?, p("map")?)?)
            }
            "/api/editor/catalog" => {
                let ov: Option<PB> = self.current_data_dir();
                Answer::json(&crate::editor::catalog(ov.as_deref())?)
            }
            "/api/logic/regions" => {
                let ov: Option<PB> = self.current_data_dir();
                Answer::json(&crate::world_logic::regions(ov.as_deref())?)
            }
            "/api/logic/location" => {
                let ov: Option<PB> = self.current_data_dir();
                Answer::json(&crate::world_logic::find(ov.as_deref(), p("name")?)?)
            }
            "/api/cross/actor" => {
                let map: &str = p("map")?;
                let hash: &str = p("hash")?;
                let tol: f64 = match r.param("tol") {
                    Some(t) => t.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0).ok_or_else(|| Fail::bad("tol must be a non-negative number"))?,
                    None => crate::cross::DEFAULT_TOL,
                };
                let ov: Option<PB> = self.current_data_dir();
                let dd: Option<PB> = crate::editor::data_dir(ov.as_deref());
                Answer::json(&self.with(|s| {
                    let names: Arc<Names> = self.names()?;
                    crate::cross::actor_matches(&mut s.lib, &names, dd.as_deref(), map, hash, tol)
                })?)
            }
            "/api/cross/list" => {
                let area: Option<&str> = r.param("area").filter(|s| !s.is_empty());
                let tol: f64 = match r.param("tol") {
                    Some(t) => t.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0).ok_or_else(|| Fail::bad("tol must be a non-negative number"))?,
                    None => crate::cross::DEFAULT_TOL,
                };
                let locations_only: bool = r.param("scope") != Some("all");
                let ov: Option<PB> = self.current_data_dir();
                let dd: Option<PB> = crate::editor::data_dir(ov.as_deref());
                Answer::json(&self.with(|s| {
                    let names: Arc<Names> = self.names()?;
                    crate::cross::list_matches(&mut s.lib, &names, dd.as_deref(), area, tol, locations_only)
                })?)
            }
            "/api/drops/actor" => {
                let map: &str = p("map")?;
                let hash: &str = p("hash")?;
                let ov: Option<PB> = self.current_data_dir();
                let dd: Option<PB> = crate::editor::data_dir(ov.as_deref());
                Answer::json(&self.with(|s| {
                    let names: Arc<Names> = self.names()?;
                    crate::drops::actor_drop(&mut s.lib, &names, dd.as_deref(), map, hash)
                })?)
            }
            "/api/drops/audit" => {
                let ov: Option<PB> = self.current_data_dir();
                let dd: Option<PB> = crate::editor::data_dir(ov.as_deref());
                Answer::json(&self.with(|s| {
                    let names: Arc<Names> = self.names()?;
                    crate::drops::audit(&mut s.lib, &names, dd.as_deref())
                })?)
            }
            "/api/placements" => {
                let f: PB = self.placements_file()?;
                let _g: MutexGuard<()> = lock(&self.placing);
                Answer::json(&crate::placements::list(&f, r.param("map"))?)
            }
            "/api/gates" => {
                let f: PB = self.gates_file()?;
                let _g: MutexGuard<()> = lock(&self.placing);
                Answer::json(&crate::gates::list(&f, r.param("map"))?)
            }
            "/api/silver-rooms" => {
                let f: PB = self.silver_file()?;
                let _g: MutexGuard<()> = lock(&self.placing);
                Answer::json(&crate::silver_rooms::list(&f, r.param("map"))?)
            }
            "/api/silver/targets" => Answer::json(&self.silver_targets(p("map")?)?),
            "/api/gates/zone-check" => {
                let mk: PB = self.current_modkit().ok_or_else(|| Fail::new(409, "this program was started without --modkit, so it has no gates file"))?;
                let c: [f32; 2] = crate::zone::nums(p("center")?, "center")?;
                let h: [f32; 2] = crate::zone::nums(p("half")?, "half")?;
                let y: [f32; 1] = crate::zone::nums(p("yaw")?, "yaw")?;
                Answer::json(&crate::zone::check(&mk, p("id")?, c, h, y[0])?)
            }
            "/api/gates/zone-new" => {
                let a: [f32; 3] = crate::zone::nums(p("a")?, "a")?;
                let b: [f32; 3] = crate::zone::nums(p("b")?, "b")?;
                let s: [f32; 3] = crate::zone::nums(p("spot")?, "spot")?;
                Answer::json(&crate::zone::fresh(a, b, s)?)
            }
            path if path.starts_with("/data/logic-graphs/ai/") && path.ends_with(".json") => {
                let kind: &str = path.trim_start_matches("/data/logic-graphs/ai/").trim_end_matches(".json");
                let mi: Option<usize> = self.with(|s| Ok(s.lib.mods.iter().enumerate().rev().find(|(_, m)| m.read(&format!("Pack/Actor/{kind}.pack.zs")).ok().flatten().is_some()).map(|(i, _)| i)))?;
                Answer::json(&self.with(|s| crate::graph::ai_graphs(&mut s.lib, kind, mi))?)
            }
            path if path.starts_with("/data/logic-graphs/") && path.ends_with(".json") => {
                let map_name: &str = path.trim_start_matches("/data/logic-graphs/").trim_end_matches(".json");
                let mi: Option<usize> = self.with(|s| Ok(if s.lib.mods.is_empty() { None } else { Some(0) }))?;
                Answer::json(&self.with(|s| crate::graph::map_graphs(&mut s.lib, map_name, mi))?)
            }
            "/api/water" => {
                let map: &str = p("map")?;
                if r.param("x").is_none() && r.param("y").is_none() && r.param("z").is_none() {
                    let with_mesh: bool = r.param("mesh").is_some_and(|v| v == "1" || v == "true");
                    Answer::json(&self.with(|s| crate::water::map_list(&mut s.lib, map, with_mesh))?)
                } else {
                    let mut at: V3 = [0.0; 3];
                    for (k, key) in ["x", "y", "z"].iter().enumerate() {
                        at[k] = p(key)?.parse::<f64>().ok().filter(|x| x.is_finite()).ok_or_else(|| Fail::bad(&format!("{key} is not a number")))?;
                    }
                    Answer::json(&self.with(|s| crate::water::one(&mut s.lib, map, at))?)
                }
            }
            "/api/gs/state" => Answer::json(&self.gs_state()?),
            "/api/gs/map" => Answer::json(&self.gs_map(p("name")?)?),
            "/api/status" => Answer::json(&Json::obj().with("mode", "devtools".into()).with("services", Json::Arr(Vec::new()))),
            path if path.starts_with("/api/") => return Err(Fail::new(404, "no such endpoint")),
            path => {
                let (kind, b): (&'static str, Vec<u8>) = page::get(path).ok_or_else(|| Fail::new(404, "no such page"))?;
                Answer::bytes(kind, b)
            }
        })
    }

    fn post(&self, r: &Req) -> Hr<Answer> {
        if (r.path == "/api/warp"
            || r.path == "/api/teleport"
            || r.path == "/api/game/spawn"
            || r.path == "/api/spawn"
            || r.path == "/api/silver/game"
            || r.path == "/api/recolor/game")
            && r.head("origin") != Some(own_origin(r).as_str())
        {
            return Err(Fail::deny("a game action is sent from this program's own page only"));
        }
        if !r.head("content-type").is_some_and(|t| t.starts_with("application/json")) {
            return Err(Fail::new(415, "a POST must be JSON"));
        }
        let j: Json = body::json(r)?;
        Ok(match r.path.as_str() {
            "/api/open" => {
                let update: Option<PB> = body::opt_text(&j, "update")?.filter(|t| !t.is_empty()).map(PB::from);
                let folders: Vec<PB> = texts(&j, "mods").into_iter().map(PB::from).collect();
                let game_str: &str = body::opt_text(&j, "game")?.unwrap_or_default();
                let modkit_opt: Option<&str> = body::opt_text(&j, "modkit")?;
                let data_opt: Option<&str> = body::opt_text(&j, "data_dir")?;
                if (modkit_opt.is_some() || data_opt.is_some()) && r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("settings updates are accepted from this program's own page only"));
                }
                if let Some(mk) = modkit_opt {
                    let t: &str = mk.trim();
                    let v: Json = validate_path_field("modkit", t, "", "");
                    if !t.is_empty() && v.get("ok").and_then(Json::as_bool) != Some(true) {
                        return Err(Fail::bad(v.get("error").and_then(Json::as_str).unwrap_or("invalid modkit_dir")));
                    }
                }
                if let Some(dd) = data_opt {
                    let t: &str = dd.trim();
                    let v: Json = validate_path_field("data_dir", t, "", "");
                    if !t.is_empty() && v.get("ok").and_then(Json::as_bool) != Some(true) {
                        return Err(Fail::bad(v.get("error").and_then(Json::as_str).unwrap_or("invalid ootrr_data_dir")));
                    }
                }
                let n: usize = if !game_str.trim().is_empty() {
                    let game: PB = PB::from(game_str.trim());
                    self.open(&game, update.as_deref(), &folders)?
                } else {
                    lock(&self.shown).as_ref().map(|s| s.lib.defs.len()).unwrap_or(0)
                };
                if let Some(mk) = modkit_opt {
                    let t: &str = mk.trim();
                    *lock(&self.modkit) = (!t.is_empty()).then(|| PB::from(t));
                }
                if let Some(dd) = data_opt {
                    let t: &str = dd.trim();
                    *lock(&self.data_dir) = (!t.is_empty()).then(|| PB::from(t));
                    self.invalidate_names();
                }
                Answer::json(&Json::obj().with("maps", Json::Int(n as i64)).with("info", self.info()))
            }
            "/api/settings/validate" => {
                let field: &str = body::text(&j, "field")?;
                let value: &str = body::opt_text(&j, "value")?.unwrap_or_default();
                let game_ctx: &str = body::opt_text(&j, "game")?.unwrap_or_default();
                let update_ctx: &str = body::opt_text(&j, "update")?.unwrap_or_default();
                Answer::json(&validate_path_field(field, value.trim(), game_ctx.trim(), update_ctx.trim()))
            }
            "/api/settings/paths" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("settings updates are accepted from this program's own page only"));
                }
                if let Some(mk) = body::opt_text(&j, "modkit")? {
                    let t: &str = mk.trim();
                    if !t.is_empty() {
                        let v: Json = validate_path_field("modkit", t, "", "");
                        if v.get("ok").and_then(Json::as_bool) != Some(true) {
                            return Err(Fail::bad(v.get("error").and_then(Json::as_str).unwrap_or("invalid modkit_dir")));
                        }
                    }
                    *lock(&self.modkit) = (!t.is_empty()).then(|| PB::from(t));
                }
                if let Some(dd) = body::opt_text(&j, "data_dir")? {
                    let t: &str = dd.trim();
                    if !t.is_empty() {
                        let v: Json = validate_path_field("data_dir", t, "", "");
                        if v.get("ok").and_then(Json::as_bool) != Some(true) {
                            return Err(Fail::bad(v.get("error").and_then(Json::as_str).unwrap_or("invalid ootrr_data_dir")));
                        }
                    }
                    *lock(&self.data_dir) = (!t.is_empty()).then(|| PB::from(t));
                    self.invalidate_names();
                }
                Answer::json(&self.info())
            }
            "/api/warp" => Answer::json(&self.warp(&j)?),
            "/api/teleport" => Answer::json(&self.teleport(&j)?),
            "/api/game/spawn" | "/api/spawn" => Answer::json(&self.spawn(&j)?),
            "/api/pick" if self.desktop => Answer::json(&ootrr_web::native_pick::api(false, &j)?),
            "/api/settings" => Answer::json(&seeds::chosen(&j)?.json(self.data()?)?),
            "/api/reach" => {
                let (items, found): (Vec<String>, Vec<String>) = (texts(&j, "items"), texts(&j, "found"));
                Answer::json(&seeds::chosen(&j)?.reach(self.data()?, &refs(&items), &refs(&found))?)
            }
            "/api/deps" => {
                let node: &str = body::text(&j, "ref")?;
                Answer::json(&seeds::chosen(&j)?.deps(self.data()?, self.words()?, node)?)
            }
            "/api/editor/apply" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("logic edits are accepted from this program's own page only"));
                }
                let ov: Option<PB> = self.current_data_dir();
                let res: Json = crate::editor::apply_edits(ov.as_deref(), &j)?;
                self.invalidate_names();
                Answer::json(&res)
            }
            "/api/editor/associate" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("logic edits are accepted from this program's own page only"));
                }
                let ov: Option<PB> = self.current_data_dir();
                let res: Json = crate::editor::associate_refs(ov.as_deref(), &j)?;
                self.invalidate_names();
                Answer::json(&res)
            }
            "/api/editor/create" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("logic edits are accepted from this program's own page only"));
                }
                let ov: Option<PB> = self.current_data_dir();
                let res: Json = crate::editor::create_location(ov.as_deref(), &j)?;
                self.invalidate_names();
                Answer::json(&res)
            }
            "/api/editor/retire" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("logic edits are accepted from this program's own page only"));
                }
                let ov: Option<PB> = self.current_data_dir();
                let res: Json = crate::editor::set_retired(ov.as_deref(), &j)?;
                self.invalidate_names();
                Answer::json(&res)
            }
            "/api/editor/vanilla" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("logic edits are accepted from this program's own page only"));
                }
                let ov: Option<PB> = self.current_data_dir();
                let res: Json = crate::editor::update_vanilla(ov.as_deref(), &j)?;
                self.invalidate_names();
                Answer::json(&res)
            }
            "/api/logic/location" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("logic edits are accepted from this program's own page only"));
                }
                let ov: Option<PB> = self.current_data_dir();
                let res: Json = crate::world_logic::set_rule(ov.as_deref(), &j)?;
                self.invalidate_names();
                Answer::json(&res)
            }
            "/api/placements/edit" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("placement edits are accepted from this program's own page only"));
                }
                let f: PB = self.placements_file()?;
                let _g: MutexGuard<()> = lock(&self.placing);
                if j.get("op").and_then(Json::as_str) == Some("batch") {
                    Answer::json(&crate::placements::edit(&f, &crate::origin::batch(&f, &j)?)?)
                } else {
                    let cur: Option<Json> = crate::origin::current(&f, &j)?;
                    let checked: Json = crate::origin::rule(cur.as_ref(), &j)?;
                    let checked: Json = self.respot(cur.as_ref(), checked)?;
                    Answer::json(&crate::placements::edit(&f, &checked)?)
                }
            }
            "/api/enemies/reshuffle" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("a reshuffle is accepted from this program's own page only"));
                }
                Answer::json(&self.reshuffle(&j)?)
            }
            "/api/enemies/place" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("placing is accepted from this program's own page only"));
                }
                Answer::json(&self.place(&j)?)
            }
            "/api/enemies/copy-age" => Answer::json(&self.copy_age(&j)?),
            "/api/water" => {
                let list: Vec<(String, V3)> = crate::water::parse(&j).map_err(|e| Fail::bad(&e))?;
                Answer::json(&self.with(|s| crate::water::many(&mut s.lib, &list))?)
            }
            "/api/enemies/room" => {
                let (variant, at): (String, Vec<[f64; 3]>) = place::parse_room(&j)?;
                let rooms: Vec<Option<i32>> = self.with(|s| {
                    s.lib.def(&variant)?;
                    place::rooms_at(&mut s.lib, &variant, &at)
                })?;
                Answer::json(&Json::obj().with("rooms", Json::Arr(rooms.into_iter().map(|r| r.map_or(Json::Null, |v| Json::Int(v as i64))).collect())))
            }
            "/api/enemies/export" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("an export is accepted from this program's own page only"));
                }
                Answer::json(&self.export(&j)?)
            }
            "/api/gates/edit" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("gate edits are accepted from this program's own page only"));
                }
                let f: PB = self.gates_file()?;
                let _g: MutexGuard<()> = lock(&self.placing);
                Answer::json(&crate::gates::edit(&f, &j)?)
            }
            "/api/silver-rooms" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("silver room edits are accepted from this program's own page only"));
                }
                self.silver_post(&j)?
            }
            "/api/silver/game" => Answer::json(&self.silver_game(&j)?),
            "/api/recolor/game" => Answer::json(&self.recolor_game(&j)?),
            "/api/gs/save" | "/api/gs/entry" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("Gold Skulltula edits are accepted from this program's own page only"));
                }
                Answer::json(&if r.path == "/api/gs/save" { self.gs_save(&j)? } else { self.gs_entry(&j)? })
            }
            "/api/gs/check-spot" => Answer::json(&self.gs_check(&j)?),
            _ => return Err(Fail::new(404, "no such endpoint")),
        })
    }

    pub fn answer(&self, r: &Req) -> Answer {
        let host: &str = r.head("host").unwrap_or("");
        let name: &str = host.rsplit_once(':').map(|h| h.0).unwrap_or(host);
        let live: bool = r.path.starts_with("/api/live");
        let out: Hr<Answer> = if !HOSTS.contains(&name) {
            Err(Fail::deny("open this by 127.0.0.1"))
        } else if r.head("origin").is_some_and(|o| o != format!("http://{host}")) && !live {
            Err(Fail::deny("another site asked for this"))
        } else {
            match r.method.as_str() {
                "GET" => self.get(r),
                "POST" if !live => self.post(r),
                "DELETE" if r.path == "/api/gs/entry" => self.gs_delete(r),
                "OPTIONS" if live => Ok(Answer { status: 204, open: true, ..Answer::bytes("text/plain", Vec::new()) }),
                _ => Err(Fail::new(405, "this endpoint does not take that method")),
            }
        };
        out.unwrap_or_else(|f| Answer { open: live && f.status != 403, ..Answer::fail(&f) })
    }
}

fn val_res(field: &str, ok: bool, empty: bool, detail: &str, error: &str) -> Json {
    Json::obj()
        .with("field", field.into())
        .with("ok", ok.into())
        .with("empty", empty.into())
        .with("detail", detail.into())
        .with("error", error.into())
}

pub fn validate_path_field(field: &str, value: &str, game_ctx: &str, update_ctx: &str) -> Json {
    match field {
        "game" => {
            if value.is_empty() {
                return val_res(field, false, true, "", "Game romfs folder or .nup/.nx package is required.");
            }
            let p: &P = P::new(value);
            if !p.exists() {
                return val_res(field, false, false, "", &format!("Path does not exist: {value}"));
            }
            let upd: Option<&P> = (!update_ctx.is_empty()).then(|| P::new(update_ctx));
            match Files::open(p, upd) {
                Ok(_) => val_res(field, true, false, "Valid game source (romfs / package readable).", ""),
                Err(e) => val_res(field, false, false, "", &e.to_string()),
            }
        }
        "update" => {
            if value.is_empty() {
                return val_res(field, true, true, "Optional: not set.", "");
            }
            let p: &P = P::new(value);
            if !p.exists() {
                return val_res(field, false, false, "", &format!("Update path does not exist: {value}"));
            }
            if !game_ctx.is_empty() {
                match ootrr_web::game_input::check(P::new(game_ctx), Some(p)) {
                    ootrr_web::game_input::Found::Ok(_) => val_res(field, true, false, "Valid v1.1.1 update for the selected game.", ""),
                    ootrr_web::game_input::Found::Refused(why) | ootrr_web::game_input::Found::Unknown(why) => {
                        val_res(field, false, false, "", &why)
                    }
                }
            } else if p.is_file() {
                match ootrr_core::container::Archive::open(p) {
                    Ok(_) => val_res(field, true, false, "Valid archive file (select game folder/package to verify v1.1.1 pairing).", ""),
                    Err(e) => val_res(field, false, false, "", &format!("Not a readable .nup/.nx package: {e}")),
                }
            } else if p.join("romfs").is_dir() || p.join("Banc").is_dir() || p.join("Pack").is_dir() {
                val_res(field, true, false, "Update folder looks valid (select game folder/package to verify v1.1.1 pairing).", "")
            } else {
                val_res(field, false, false, "", "Folder does not contain romfs/, Banc/, or Pack/ (select a v1.1.1 update folder or .nup/.nx file).")
            }
        }
        "mods" => {
            if value.is_empty() {
                return val_res(field, true, true, "Optional: no mod overlay selected.", "");
            }
            let parts: Vec<&str> = value.split(';').map(str::trim).filter(|s| !s.is_empty()).collect();
            let mut names: Vec<String> = Vec::new();
            for part in parts {
                match mods::find(P::new(part)) {
                    Ok(m) => names.push(m.name),
                    Err(e) => return val_res(field, false, false, "", &e.to_string()),
                }
            }
            val_res(field, true, false, &format!("Valid mod overlay(s): {}", names.join(", ")), "")
        }
        "modkit" => {
            if value.is_empty() {
                return val_res(field, true, true, "Optional: standalone mode (no Enemy Rando modkit metadata).", "");
            }
            let p: &P = P::new(value);
            if !p.is_dir() {
                return val_res(field, false, false, "", &format!("Modkit folder does not exist or is not a directory: {value}"));
            }
            let data_d: PB = p.join("data");
            if !data_d.is_dir() {
                return val_res(field, false, false, "", "Missing data/ subfolder inside modkit folder (expected data/enemy_kinds.json, enemy_placements.json, gates.json, or goal-rules.json).");
            }
            let expected: [&str; 4] = ["enemy_kinds.json", "enemy_placements.json", "gates.json", "goal-rules.json"];
            let mut found: Vec<&str> = Vec::new();
            for f in expected {
                let fp: PB = data_d.join(f);
                if fp.is_file() {
                    match std::fs::read_to_string(&fp).and_then(|s| ootrr_core::json::parse(&s).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))) {
                        Ok(_) => found.push(f),
                        Err(e) => return val_res(field, false, false, "", &format!("data/{f} is not valid JSON: {e}")),
                    }
                }
            }
            if found.is_empty() {
                return val_res(field, false, false, "", "data/ folder has none of the expected modkit files (enemy_kinds.json, enemy_placements.json, gates.json, goal-rules.json).");
            }
            val_res(field, true, false, &format!("Found {} modkit file(s): {}", found.len(), found.join(", ")), "")
        }
        "data_dir" => {
            if value.is_empty() {
                return match crate::editor::data_dir(None) {
                    Some(d) => val_res(field, true, true, &format!("Using default data/ folder: {}", d.display()), ""),
                    None => val_res(field, true, true, "Optional: no default data/ folder found. Browse to select data/ for Logic Editor writes.", ""),
                };
            }
            let p: &P = P::new(value);
            if !p.is_dir() {
                return val_res(field, false, false, "", &format!("Data folder does not exist or is not a directory: {value}"));
            }
            let mut found: Vec<&str> = Vec::new();
            for f in crate::editor::CATALOG_FILES {
                let fp: PB = p.join(f);
                if fp.is_file() {
                    match std::fs::read_to_string(&fp).and_then(|s| ootrr_core::json::parse(&s).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))) {
                        Ok(_) => found.push(f),
                        Err(e) => return val_res(field, false, false, "", &format!("{f} is not valid JSON: {e}")),
                    }
                }
            }
            if found.is_empty() {
                return val_res(field, false, false, "", "Folder does not contain any OOTRR catalog JSONs (expected locations.json, pots_catalog.json, pots_remake.json, free_remake.json, or rocks_catalog.json).");
            }
            val_res(field, true, false, &format!("Found {}/{} catalog file(s): {}", found.len(), crate::editor::CATALOG_FILES.len(), found.join(", ")), "")
        }
        _ => val_res(field, false, false, "", &format!("Unknown path field '{field}'")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rq(method: &str, path: &str, heads: &[(&str, &str)], body: &str) -> Req {
        let mut h: Vec<(String, String)> = vec![("host".into(), "127.0.0.1:47822".into())];
        for (k, v) in heads {
            h.retain(|x| x.0 != *k);
            h.push((k.to_string(), v.to_string()));
        }
        Req { method: method.into(), path: path.into(), query: Vec::new(), heads: h, body: body.as_bytes().to_vec() }
    }

    #[test]
    fn the_water_query_answers_one_place_by_get_and_many_by_post() {
        let Some(root): Option<std::ffi::OsString> = std::env::var_os(crate::opts::ENV).filter(|r| !r.is_empty()) else {
            return;
        };
        let a: Api = Api::new(false, false);
        a.open(&PB::from(root), None, &[]).unwrap();
        let mut get: Req = rq("GET", "/api/water", &[], "");
        get.query = [("map", "HyruleField_Child"), ("x", "-151.622"), ("y", "124.968"), ("z", "461.039")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let one: Answer = a.answer(&get);
        let j: Json = ootrr_core::json::parse(&String::from_utf8_lossy(&one.body)).unwrap();
        println!("GET {j}");
        assert_eq!((one.status, j.get("under_water").and_then(Json::as_bool)), (200, Some(true)), "{j}");
        get.query[1].1 = "x".into();
        assert_eq!(a.answer(&get).status, 400);
        let body: &str = r#"{"points": [{"map": "HyruleField_Child", "x": -151.622, "y": 124.968, "z": 461.039}, {"map": "HyruleField_Child", "x": 0, "y": 140, "z": 0}, {"map": "ZoraRiver_Child", "x": -40.75, "y": 96.489, "z": 0}]}"#;
        let many: Answer = a.answer(&rq("POST", "/api/water", &[("content-type", "application/json")], body));
        let j: Json = ootrr_core::json::parse(&String::from_utf8_lossy(&many.body)).unwrap();
        println!("POST {j}");
        let under: Vec<Option<bool>> = j.get("answers").and_then(Json::as_arr).unwrap().iter().map(|x| x.get("under_water").and_then(Json::as_bool)).collect();
        assert_eq!((many.status, under), (200, vec![Some(true), Some(false), Some(true)]), "{j}");
        assert_eq!(a.answer(&rq("POST", "/api/water", &[("content-type", "application/json")], r#"{"points": []}"#)).status, 400);
    }

    #[test]
    fn only_this_computer_s_names_are_answered_and_other_sites_get_the_live_part_only() {
        let a: Api = Api::new(false, false);
        let status = |r: Req| a.answer(&r).status;
        assert_eq!(status(rq("GET", "/api/info", &[], "")), 200);
        assert_eq!(status(rq("GET", "/api/info", &[("host", "evil.example:47822")], "")), 403);
        assert_eq!(status(rq("GET", "/api/info", &[("origin", "https://evil.example")], "")), 403);
        assert_eq!(status(rq("GET", "/api/info", &[("origin", "http://127.0.0.1:47822")], "")), 200);
        assert_eq!(status(rq("POST", "/api/settings", &[("content-type", "text/plain")], "{}")), 415);
        assert_eq!(status(rq("GET", "/api/maps", &[], "")), 409);
        assert_eq!(status(rq("GET", "/api/nothing", &[], "")), 404);
        assert_eq!(status(rq("DELETE", "/api/info", &[], "")), 405);
        let o: Answer = a.answer(&rq("OPTIONS", "/api/live", &[("origin", "https://any.example")], ""));
        assert_eq!((o.status, o.open), (204, true));
        assert_eq!(status(rq("OPTIONS", "/api/info", &[("origin", "https://any.example")], "")), 403);
        assert_eq!(status(rq("POST", "/api/live", &[], "{}")), 405);
        assert_eq!(status(rq("GET", "/api/live", &[("origin", "https://any.example")], "")), 200);
    }

    #[test]
    fn the_page_is_told_whether_to_ask_for_a_running_game() {
        for (desktop, look, want) in [(true, true, true), (true, false, false), (false, true, false), (false, false, false)] {
            assert_eq!(Api::new(desktop, look).info().get("live"), Some(&Json::Bool(want)), "{desktop} {look}");
        }
    }

    fn deps(a: &Api, node: &str, race: bool) -> (u16, Json) {
        let s: String = ootrr_core::settings::Settings::default().encode().unwrap();
        let b: String = format!("{{\"ref\":\"{node}\",\"settings_string\":\"{s}\",\"race\":{race}}}");
        let out: Answer = a.answer(&rq("POST", "/api/deps", &[("content-type", "application/json")], &b));
        let j: Json = body::json(&rq("POST", "/", &[("content-type", "application/json")], &String::from_utf8(out.body).unwrap())).unwrap();
        (out.status, j)
    }

    fn labels(j: &Json, out: &mut Vec<String>) {
        if let Some(l) = j.get("label").and_then(Json::as_str).filter(|_| j.get("t").and_then(Json::as_str) == Some("go")) {
            out.push(l.to_string());
        }
        for k in ["items"] {
            for x in j.get(k).and_then(Json::as_arr).unwrap_or(&[]) {
                labels(x, out);
            }
        }
        if let Some(n) = j.get("need") {
            labels(n, out);
        }
    }

    #[test]
    fn the_deps_endpoint_answers_a_check_a_bad_ref_a_race_and_the_two_longshot_holders() {
        let a: Api = Api::new(false, false);
        let (st, j): (u16, Json) = deps(&a, "check:ZD Shop Left Side Bottom Right", false);
        assert_eq!(st, 200);
        for k in ["r", "kind", "label", "also", "note", "need"] {
            assert!(j.get(k).is_some(), "{k}");
        }
        assert_eq!(j.get("kind").and_then(Json::as_str), Some("check"));
        assert_eq!(j.get("need").and_then(|n| n.get("t")).and_then(Json::as_str), Some("all"));
        let (st, j): (u16, Json) = deps(&a, "check:No Such Check", false);
        assert_eq!(st, 422);
        assert!(j.get("error").and_then(Json::as_str).is_some_and(|e| e.contains("No Such Check")), "{j:?}");
        let (st, j): (u16, Json) = deps(&a, "check:ZD Shop Left Side Bottom Right", true);
        assert_eq!(st, 422);
        assert_eq!(j.get("error").and_then(Json::as_str), Some(crate::deps::RACE));
        let (st, j): (u16, Json) = deps(&a, "item:Progressive Hookshot#2", false);
        assert_eq!(st, 200);
        assert_eq!(j.get("need").and_then(|n| n.get("t")).and_then(Json::as_str), Some("of"));
        let mut l: Vec<String> = Vec::new();
        labels(&j, &mut l);
        assert_eq!(l, ["Graveyard Dampe Race Hookshot Chest", "Water Temple Longshot Chest"]);
        let none: Answer = a.answer(&rq("POST", "/api/deps", &[("content-type", "application/json")], "{}"));
        assert_eq!(none.status, 400);
    }

    fn warp_post(a: &Api, body: &str) -> (u16, String) {
        let r: Answer = a.answer(&rq("POST", "/api/warp", &[("content-type", "application/json"), ("origin", "http://127.0.0.1:47822")], body));
        (r.status, String::from_utf8(r.body).unwrap())
    }

    #[test]
    fn a_warp_is_taken_only_from_a_request_that_names_this_program_as_its_origin() {
        let a: Api = Api::new(false, false);
        let post = |heads: &[(&str, &str)]| {
            let mut h: Vec<(&str, &str)> = vec![("content-type", "application/json")];
            h.extend_from_slice(heads);
            let r: Answer = a.answer(&rq("POST", "/api/warp", &h, "{}"));
            (r.status, String::from_utf8(r.body).unwrap())
        };
        assert_eq!(post(&[]).0, 403);
        assert_eq!(post(&[("origin", "https://evil.example")]).0, 403);
        assert_eq!(post(&[("origin", "http://127.0.0.1:1")]).0, 403);
        let (st, t): (u16, String) = post(&[("origin", "http://127.0.0.1:47822")]);
        assert!(st == 409 && t.contains("isn't looking"), "{st} {t}");
    }

    #[test]
    fn the_games_are_listed_only_when_the_page_asks_from_its_own_origin() {
        let probe = |q: &str, o: Option<&str>| {
            let mut r: Req = rq("GET", "/api/live", &o.map(|o| vec![("origin", o)]).unwrap_or_default(), "");
            r.query = if q.is_empty() { Vec::new() } else { vec![("probe".to_string(), q.to_string())] };
            probing(&r)
        };
        assert!(probe("1", None) && probe("1", Some("http://127.0.0.1:47822")));
        assert!(!probe("", None) && !probe("0", None) && !probe("1", Some("https://evil.example")));
        let d: PB = tools_dir("probe");
        let a: Api = Api::new(true, true).with_tools(Some(d.clone()));
        let state = || Json::obj().with("live", true.into()).with("pid", Json::Int(5));
        let mut j: Json = state();
        a.add_warp(&mut j, false);
        assert!(j.get("warp").is_none());
        assert_eq!(a.finder.asked(), 0);
        a.add_warp(&mut j, true);
        assert!(j.get("warp").is_some());
        assert_eq!(a.finder.asked(), 1);
        let mut off: Json = Json::obj().with("live", false.into());
        a.add_warp(&mut off, true);
        assert!(off.get("warp").is_none());
        assert_eq!(a.finder.asked(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    fn tools_dir(n: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-map-api-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for f in [crate::warp::goto_of(&d), crate::warp::attach_of(&d)] {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "x").unwrap();
        }
        d
    }

    #[test]
    fn a_warp_is_refused_with_its_reason_before_anything_is_read_or_run() {
        let (st, t): (u16, String) = warp_post(&Api::new(false, false), "{}");
        assert!(st == 409 && t.contains("isn't looking for a running game"), "{st} {t}");
        let (st, t): (u16, String) = warp_post(&Api::new(true, true), "{\"map\":\"A\",\"x\":1,\"y\":2,\"z\":3}");
        assert!(st == 409 && t.contains("warp needs the playtest tools folder"), "{st} {t}");
        let d: PB = tools_dir("refuse");
        let a: Api = Api::new(true, true).with_tools(Some(d.clone()));
        for (b, why) in [("{\"x\":1,\"y\":2,\"z\":3}", "map"), ("{\"map\":\"A\",\"x\":\"1\",\"y\":2,\"z\":3}", "x must be a number"), ("{\"map\":\"A\",\"x\":1,\"y\":2}", "z must be a number"), ("{\"map\":\"--age\",\"x\":1,\"y\":2,\"z\":3}", "not a map name")] {
            let (st, t): (u16, String) = warp_post(&a, b);
            assert!(st == 400 && t.contains(why), "{b}: {st} {t}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    fn teleport_post(a: &Api, origin: Option<&str>, body: &str) -> (u16, String) {
        let mut h: Vec<(&str, &str)> = vec![("content-type", "application/json")];
        if let Some(o) = origin {
            h.push(("origin", o));
        }
        let r: Answer = a.answer(&rq("POST", "/api/teleport", &h, body));
        (r.status, String::from_utf8(r.body).unwrap())
    }

    #[test]
    fn a_teleport_is_refused_with_its_reason_before_anything_is_run() {
        let own: Option<&str> = Some("http://127.0.0.1:47822");
        assert_eq!(teleport_post(&Api::new(false, false), None, "{}").0, 403);
        assert_eq!(teleport_post(&Api::new(false, false), Some("https://evil.example"), "{}").0, 403);
        let (st, t): (u16, String) = teleport_post(&Api::new(false, false), own, "{}");
        assert!(st == 409 && t.contains("isn't looking for a running game"), "{st} {t}");
        let (st, t): (u16, String) = teleport_post(&Api::new(true, true), own, "{\"map\":\"A\"}");
        assert!(st == 409 && t.contains("warp needs the playtest tools folder"), "{st} {t}");
        let d: PB = tools_dir("teleport");
        let a: Api = Api::new(true, true).with_tools(Some(d.clone()));
        for (b, why) in [("{}", "map"), ("{\"map\":\"--age\"}", "not a map name"), ("{\"map\":\"A b\"}", "not a map name")] {
            let (st, t): (u16, String) = teleport_post(&a, own, b);
            assert!(st == 400 && t.contains(why), "{b}: {st} {t}");
        }
        assert!(!a.warps.busy());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_folder_without_the_tools_leaves_warping_off() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-map-api-none-{}", std::process::id()));
        assert!(Api::new(true, true).with_tools(Some(d)).tools.is_none());
        let e: PB = tools_dir("some");
        assert!(Api::new(true, true).with_tools(Some(e.clone())).tools.is_some());
        std::fs::remove_dir_all(&e).unwrap();
    }

    #[test]
    fn a_warp_nobody_started_is_told_unknown_and_a_bad_id_is_refused() {
        let a: Api = Api::new(false, false);
        let get = |id: &str| {
            let mut r: Req = rq("GET", "/api/warp", &[], "");
            r.query = vec![("id".to_string(), id.to_string())];
            let o: Answer = a.answer(&r);
            (o.status, String::from_utf8(o.body).unwrap())
        };
        let (st, t): (u16, String) = get("41");
        assert!(st == 404 && t.contains("no warp has that id"), "{st} {t}");
        assert_eq!(get("x").0, 400);
        let id: u64 = a.warps.begin("A", [1.0, 2.0, 3.0]).unwrap();
        let (st, t): (u16, String) = get(&id.to_string());
        assert!(st == 200 && t.contains("\"state\":\"running\""), "{st} {t}");
    }

    #[test]
    fn placement_edits_are_taken_only_from_this_program_s_own_page() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-map-api-placements-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("data")).unwrap();
        let f: PB = crate::placements::path(&d);
        let t: &str = "[\n {\n  \"id\": \"a1\",\n  \"map\": \"M\"\n }\n]\n";
        std::fs::write(&f, t).unwrap();
        let post = |a: &Api, heads: &[(&str, &str)], b: &str| {
            let mut h: Vec<(&str, &str)> = vec![("content-type", "application/json")];
            h.extend_from_slice(heads);
            let o: Answer = a.answer(&rq("POST", "/api/placements/edit", &h, b));
            (o.status, String::from_utf8(o.body).unwrap())
        };
        let bare: Api = Api::new(false, false);
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let (st, t2): (u16, String) = post(&bare, &[own], "{}");
        assert!(st == 409 && t2.contains("--modkit"), "{st} {t2}");
        let a: Api = Api::new(false, false).with_modkit(Some(d.clone()));
        let g: Answer = a.answer(&rq("GET", "/api/placements", &[], ""));
        let v: Json = ootrr_core::json::parse(&String::from_utf8(g.body).unwrap()).unwrap();
        let ver: &str = v.get("version").and_then(Json::as_str).unwrap();
        let b: String = format!("{{\"op\":\"update\",\"id\":\"a1\",\"version\":\"{ver}\",\"record\":{{\"room\":2}}}}");
        for h in [vec![], vec![("origin", "https://evil.example")], vec![("origin", "http://127.0.0.1:1")]] {
            assert_eq!(post(&a, &h, &b).0, 403, "{h:?}");
        }
        assert_eq!(std::fs::read_to_string(&f).unwrap(), t);
        let (st, t2): (u16, String) = post(&a, &[own], &b);
        assert!(st == 200 && t2.contains("\"room\":2"), "{st} {t2}");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn gate_edits_are_taken_only_from_this_program_s_own_page() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-map-api-gates-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("data")).unwrap();
        let f: PB = crate::gates::path(&d);
        let t: &str = "{\n \"extra/gate_01\": {\n  \"map\": \"M\"\n }\n}\n";
        std::fs::write(&f, t).unwrap();
        let post = |a: &Api, heads: &[(&str, &str)], b: &str| {
            let mut h: Vec<(&str, &str)> = vec![("content-type", "application/json")];
            h.extend_from_slice(heads);
            let o: Answer = a.answer(&rq("POST", "/api/gates/edit", &h, b));
            (o.status, String::from_utf8(o.body).unwrap())
        };
        let bare: Api = Api::new(false, false);
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let (st, t2): (u16, String) = post(&bare, &[own], "{}");
        assert!(st == 409 && t2.contains("--modkit"), "{st} {t2}");
        assert_eq!(bare.answer(&rq("GET", "/api/gates", &[], "")).status, 409);
        let a: Api = Api::new(false, false).with_modkit(Some(d.clone()));
        let g: Answer = a.answer(&rq("GET", "/api/gates", &[], ""));
        let v: Json = ootrr_core::json::parse(&String::from_utf8(g.body).unwrap()).unwrap();
        let ver: &str = v.get("version").and_then(Json::as_str).unwrap();
        assert!(v.get("gates").and_then(|g| g.get("extra/gate_01")).is_some());
        let b: String = format!("{{\"op\":\"update\",\"id\":\"extra/gate_01\",\"version\":\"{ver}\",\"record\":{{\"room\":2}}}}");
        for h in [vec![], vec![("origin", "https://evil.example")], vec![("origin", "http://127.0.0.1:1")]] {
            assert_eq!(post(&a, &h, &b).0, 403, "{h:?}");
        }
        assert_eq!(std::fs::read_to_string(&f).unwrap(), t);
        let (st, t2): (u16, String) = post(&a, &[own], &b);
        assert!(st == 200 && t2.contains("\"room\":2"), "{st} {t2}");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn an_export_is_taken_from_this_program_s_own_page_and_not_while_another_runs() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-map-api-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (mk, t): (PB, PB) = (d.join("modkit"), d.join("target"));
        std::fs::create_dir_all(mk.join("tools/data")).unwrap();
        std::fs::create_dir_all(t.join("data")).unwrap();
        std::fs::create_dir_all(t.join("tools")).unwrap();
        std::fs::write(mk.join("tools/data/enemy_data.py"), "").unwrap();
        std::fs::write(t.join("tools/check_enemy_data.py"), "").unwrap();
        let post = |a: &Api, heads: &[(&str, &str)]| {
            let mut h: Vec<(&str, &str)> = vec![("content-type", "application/json")];
            h.extend_from_slice(heads);
            let o: Answer = a.answer(&rq("POST", "/api/enemies/export", &h, "{}"));
            (o.status, String::from_utf8(o.body).unwrap())
        };
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let (st, t2): (u16, String) = post(&Api::new(false, false), &[own]);
        assert!(st == 409 && t2.contains("--modkit"), "{st} {t2}");
        let a: Api = Api::new(false, false).with_modkit(Some(mk)).with_export_to(Some(t));
        for h in [vec![], vec![("origin", "https://evil.example")], vec![("origin", "http://127.0.0.1:1")]] {
            assert_eq!(post(&a, &h).0, 403, "{h:?}");
        }
        a.exporting.store(true, Ordering::SeqCst);
        let (st, t2): (u16, String) = post(&a, &[own]);
        assert!(st == 409 && t2.contains("already running"), "{st} {t2}");
        assert!(a.exporting.load(Ordering::SeqCst));
        a.exporting.store(false, Ordering::SeqCst);
        let (st, t2): (u16, String) = post(&a, &[own]);
        assert!(st == 200 && t2.contains("\"export\"") && t2.contains("\"check\""), "{st} {t2}");
        assert!(!a.exporting.load(Ordering::SeqCst));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_folder_that_is_no_game_is_refused() {
        let a: Api = Api::new(false, false);
        let r: Answer = a.answer(&rq("POST", "/api/open", &[("content-type", "application/json")], "{\"game\":\"no/such/folder\"}"));
        assert_eq!(r.status, 422);
        assert_eq!(a.answer(&rq("GET", "/api/maps", &[], "")).status, 409);
    }

    #[test]
    fn cross_and_associate_endpoints_enforce_origin_and_game_state() {
        let a: Api = Api::new(false, false);
        let r_no_origin: Answer = a.answer(&rq("POST", "/api/editor/associate", &[("content-type", "application/json")], "{}"));
        assert_eq!(r_no_origin.status, 403);
        let r_evil: Answer = a.answer(&rq("POST", "/api/editor/associate", &[("content-type", "application/json"), ("origin", "https://evil.example")], "{}"));
        assert_eq!(r_evil.status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/editor/create", &[("content-type", "application/json")], "{}")).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/editor/retire", &[("content-type", "application/json")], "{}")).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/editor/vanilla", &[("content-type", "application/json")], "{}")).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/settings/paths", &[("content-type", "application/json")], "{}")).status, 403);
        let r_list: Answer = a.answer(&rq("GET", "/api/cross/list", &[], ""));
        assert_eq!(r_list.status, 409);
        assert_eq!(a.answer(&rq("GET", "/api/drops/audit", &[], "")).status, 409);
        let mut r_actor_req: Req = rq("GET", "/api/cross/actor", &[], "");
        r_actor_req.query = vec![("map".into(), "KokiriForest_Child".into()), ("hash".into(), "123".into())];
        assert_eq!(a.answer(&r_actor_req).status, 409);
        let mut r_drop_req: Req = rq("GET", "/api/drops/actor", &[], "");
        r_drop_req.query = vec![("map".into(), "KokiriForest_Child".into()), ("hash".into(), "123".into())];
        assert_eq!(a.answer(&r_drop_req).status, 409);
    }

    #[test]
    fn validate_path_fields_checks_modkit_and_data_dir() {
        let base: PB = std::env::temp_dir().join(format!("ootrr-val-paths-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mk: PB = base.join("modkit");
        let dd: PB = base.join("data");
        std::fs::create_dir_all(mk.join("data")).unwrap();
        std::fs::create_dir_all(&dd).unwrap();

        assert_eq!(validate_path_field("modkit", mk.to_str().unwrap(), "", "").get("ok").and_then(Json::as_bool), Some(false));
        std::fs::write(mk.join("data/enemy_kinds.json"), "{}").unwrap();
        assert_eq!(validate_path_field("modkit", mk.to_str().unwrap(), "", "").get("ok").and_then(Json::as_bool), Some(true));

        assert_eq!(validate_path_field("data_dir", dd.to_str().unwrap(), "", "").get("ok").and_then(Json::as_bool), Some(false));
        std::fs::write(dd.join("locations.json"), "{\"format\":1,\"locations\":[]}").unwrap();
        assert_eq!(validate_path_field("data_dir", dd.to_str().unwrap(), "", "").get("ok").and_then(Json::as_bool), Some(true));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn enemy_fills_routes_validate_and_serve_real_data() {
        let bare: Api = Api::new(false, false);
        assert_eq!(bare.answer(&rq("GET", "/api/enemies/fills", &[], "")).status, 409);
        let mut r409: Req = rq("GET", "/api/enemies/fill", &[], "");
        r409.query = vec![("index".into(), "0".into()), ("map".into(), "KokiriForest".into())];
        assert_eq!(bare.answer(&r409).status, 409);

        let d: PB = std::env::temp_dir().join(format!("ootrr-map-api-fills-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let ex: PB = d.join("data").join("enemy_extras");
        std::fs::create_dir_all(&ex).unwrap();
        let tsv: &str = "extra/horde/KokiriForest/0001\tKokiriForest\t\tchild\tEnemy_Keese\t1.0\t2.0\t3.0\t0.0\t0.0\tair,2.0,6.0\n";
        std::fs::write(ex.join("0.tsv.zs"), ootrr_core::zs::compress_raw(tsv.as_bytes(), None).unwrap()).unwrap();

        let a: Api = Api::new(false, false).with_modkit(Some(d.clone()));
        let sum: Answer = a.answer(&rq("GET", "/api/enemies/fills", &[], ""));
        assert_eq!(sum.status, 200);
        let body: Json = ootrr_core::json::parse(&String::from_utf8(sum.body).unwrap()).unwrap();
        assert_eq!(body.get("fills").and_then(Json::as_arr).map(<[_]>::len), Some(1));

        let mut r: Req = rq("GET", "/api/enemies/fill", &[], "");
        r.query = vec![("index".into(), "0".into()), ("map".into(), "KokiriForest_Child".into())];
        let one: Answer = a.answer(&r);
        assert_eq!(one.status, 200);
        let one_j: Json = ootrr_core::json::parse(&String::from_utf8(one.body).unwrap()).unwrap();
        assert_eq!(one_j.get("map").and_then(Json::as_str), Some("KokiriForest"));
        let rows_arr: &[Json] = one_j.get("rows").and_then(Json::as_arr).unwrap();
        assert_eq!(rows_arr.len(), 1);
        assert_eq!(rows_arr[0].get("id").and_then(Json::as_str), Some("fill0:extra/horde/KokiriForest/0001"));
        assert_eq!(rows_arr[0].get("origin").and_then(Json::as_str), Some("fill"));

        let mut bad: Req = rq("GET", "/api/enemies/fill", &[], "");
        bad.query = vec![("index".into(), "99".into()), ("map".into(), "KokiriForest".into())];
        assert_eq!(a.answer(&bad).status, 400);

        let mut missing_param: Req = rq("GET", "/api/enemies/fill", &[], "");
        missing_param.query = vec![("map".into(), "KokiriForest".into())];
        assert_eq!(a.answer(&missing_param).status, 400);

        let mut miss_file: Req = rq("GET", "/api/enemies/fill", &[], "");
        miss_file.query = vec![("index".into(), "9".into()), ("map".into(), "KokiriForest".into())];
        assert_eq!(a.answer(&miss_file).status, 404);

        std::fs::write(ex.join("1.tsv.zs"), b"bad-zstd").unwrap();
        assert_eq!(a.answer(&rq("GET", "/api/enemies/fills", &[], "")).status, 422);
        let mut bad_zs: Req = rq("GET", "/api/enemies/fill", &[], "");
        bad_zs.query = vec![("index".into(), "1".into()), ("map".into(), "KokiriForest".into())];
        assert_eq!(a.answer(&bad_zs).status, 422);

        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn silver_game_enforces_origin_tools_and_input_validation() {
        let post = |a: &Api, heads: &[(&str, &str)], b: &str| {
            let mut h: Vec<(&str, &str)> = vec![("content-type", "application/json")];
            h.extend_from_slice(heads);
            let o: Answer = a.answer(&rq("POST", "/api/silver/game", &h, b));
            (o.status, String::from_utf8(o.body).unwrap())
        };
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        assert_eq!(post(&Api::new(false, false), &[], "{}").0, 403);
        assert_eq!(post(&Api::new(false, false), &[("origin", "https://evil.example")], "{}").0, 403);
        assert_eq!(post(&Api::new(false, false), &[("origin", "http://127.0.0.1:1")], "{}").0, 403);
        let no_ct: Answer = Api::new(false, false).answer(&rq("POST", "/api/silver/game", &[own, ("content-type", "text/plain")], "{}"));
        assert_eq!(no_ct.status, 415);

        let (st, t): (u16, String) = post(&Api::new(false, false), &[own], r#"{"op":"on"}"#);
        assert!(st == 409 && t.contains("isn't looking"), "{st} {t}");
        let (st, t): (u16, String) = post(&Api::new(true, true), &[own], r#"{"op":"on"}"#);
        assert!(st == 409 && t.contains(warp::NEEDS_TOOLS), "{st} {t}");

        let d: PB = tools_dir("silver-game");
        let (st, t): (u16, String) = post(&Api::new(true, true).with_tools(Some(d.clone())), &[own], r#"{"op":"on"}"#);
        assert!(st == 409 && t.contains("ls4ctl.py"), "{st} {t}");

        let ctl: PB = warp::ls4ctl_of(&d);
        std::fs::create_dir_all(ctl.parent().unwrap()).unwrap();
        std::fs::write(&ctl, "x").unwrap();
        let a: Api = Api::new(true, true).with_tools(Some(d.clone()));
        for bad in [
            r#"{}"#,
            r#"{"op":"bad"}"#,
            r#"{"op":"set","spots":[[0,0,0],[1,0,0],[2,0,0],[3,0,0],[4,0,0],[5,0,0]]}"#,
            r#"{"op":"set","map":"--age"}"#,
            r#"{"op":"set","simulate":"X"}"#,
        ] {
            assert_eq!(post(&a, &[own], bad).0, 400, "{bad}");
        }
        let wrong_map: crate::silver_live::Op = crate::silver_live::parse(
            &ootrr_core::json::parse(r#"{"op":"set","map":"WaterTemple"}"#).unwrap(),
        )
        .unwrap();
        let fam_err: Fail = crate::silver_live::validate(&wrong_map, Some("KokiriForest_Child")).unwrap_err();
        assert_eq!(fam_err.status, 409);
        let warp_id: u64 = a.warps.begin("KokiriForest_Child", [0.0, 0.0, 0.0]).unwrap();
        let (st_busy, t_busy): (u16, String) = post(&a, &[own], r#"{"op":"on"}"#);
        assert_eq!(st_busy, 409);
        assert!(!t_busy.contains("a warp is already running"), "{st_busy} {t_busy}");
        a.warps.finish(warp_id, Some(0));
        assert!(!a.warps.busy());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn recolor_game_enforces_origin_tools_and_input_validation() {
        let post = |a: &Api, heads: &[(&str, &str)], b: &str| {
            let mut h: Vec<(&str, &str)> = vec![("content-type", "application/json")];
            h.extend_from_slice(heads);
            let o: Answer = a.answer(&rq("POST", "/api/recolor/game", &h, b));
            (o.status, String::from_utf8(o.body).unwrap())
        };
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        assert_eq!(post(&Api::new(false, false), &[], "{}").0, 403);
        assert_eq!(post(&Api::new(false, false), &[("origin", "https://evil.example")], "{}").0, 403);
        assert_eq!(post(&Api::new(false, false), &[("origin", "http://127.0.0.1:1")], "{}").0, 403);
        let no_ct: Answer = Api::new(false, false).answer(&rq("POST", "/api/recolor/game", &[own, ("content-type", "text/plain")], "{}"));
        assert_eq!(no_ct.status, 415);

        let (st, t): (u16, String) = post(&Api::new(false, false), &[own], r#"{"op":"nearby"}"#);
        assert!(st == 409 && t.contains("isn't looking"), "{st} {t}");
        let (st, t): (u16, String) = post(&Api::new(true, true), &[own], r#"{"op":"nearby"}"#);
        assert!(st == 409 && t.contains(warp::NEEDS_TOOLS), "{st} {t}");

        let d: PB = tools_dir("recolor-game");
        let (st, t): (u16, String) = post(&Api::new(true, true).with_tools(Some(d.clone())), &[own], r#"{"op":"nearby"}"#);
        assert!(st == 409 && t.contains("ls4ctl.py"), "{st} {t}");

        let ctl: PB = warp::ls4ctl_of(&d);
        std::fs::create_dir_all(ctl.parent().unwrap()).unwrap();
        std::fs::write(&ctl, "x").unwrap();
        let a: Api = Api::new(true, true).with_tools(Some(d.clone()));
        for bad in [
            r#"{}"#,
            r#"{"op":"bad"}"#,
            r#"{"op":"get","key":"bad"}"#,
            r#"{"op":"spawn","kind":"--age"}"#,
            r#"{"op":"set","key":"1.2","param":"scale","value":99}"#,
        ] {
            assert_eq!(post(&a, &[own], bad).0, 400, "{bad}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn silver_targets_returns_gates_offline_and_chest_hashes_as_decimal_strings() {
        let bare: Api = Api::new(false, false);
        assert_eq!(bare.answer(&rq("GET", "/api/silver/targets", &[], "")).status, 400);
        let mut bad: Req = rq("GET", "/api/silver/targets", &[], "");
        bad.query = vec![("map".into(), "--age".into())];
        assert_eq!(bare.answer(&bad).status, 400);

        let mut req: Req = rq("GET", "/api/silver/targets", &[], "");
        req.query = vec![("map".into(), "KokiriForest_Child".into())];
        let off: Answer = bare.answer(&req);
        assert_eq!(off.status, 200);
        let off_j: Json = ootrr_core::json::parse(&String::from_utf8(off.body).unwrap()).unwrap();
        assert_eq!(off_j.get("game_open").and_then(Json::as_bool), Some(false));
        assert_eq!(off_j.get("why").and_then(Json::as_str), Some("no game folder is open"));
        assert_eq!(off_j.get("gates").and_then(Json::as_obj).map(<[(String, Json)]>::len), Some(0));
        assert_eq!(off_j.get("chests").and_then(Json::as_arr).map(<[Json]>::len), Some(0));

        let mk: PB = std::env::temp_dir().join(format!("ootrr-map-api-silver-targets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&mk);
        std::fs::create_dir_all(mk.join("data")).unwrap();
        let gates_json: &str = "{\n \"extra/gate_06\": {\n  \"map\": \"KokiriForest\",\n  \"barrier\": {\n   \"map\": \"KokiriForest_Child\"\n  }\n },\n \"extra/gate_adult\": {\n  \"map\": \"KokiriForest\",\n  \"barrier\": {\n   \"map\": \"KokiriForest_Adult\"\n  }\n },\n \"extra/gate_other\": {\n  \"map\": \"WaterTemple\"\n }\n}\n";
        std::fs::write(crate::gates::path(&mk), gates_json).unwrap();
        let with_mk: Api = Api::new(false, false).with_modkit(Some(mk.clone()));
        let got_mk: Answer = with_mk.answer(&req);
        assert_eq!(got_mk.status, 200);
        let mk_j: Json = ootrr_core::json::parse(&String::from_utf8(got_mk.body).unwrap()).unwrap();
        let gs: &Json = mk_j.get("gates").unwrap();
        assert!(gs.get("extra/gate_06").is_some());
        assert!(gs.get("extra/gate_adult").is_none());
        assert!(gs.get("extra/gate_other").is_none());
        assert_eq!(mk_j.get("game_open").and_then(Json::as_bool), Some(false));

        let Some(root): Option<std::ffi::OsString> = std::env::var_os(crate::opts::ENV).filter(|r| !r.is_empty()) else {
            let _ = std::fs::remove_dir_all(&mk);
            return;
        };
        with_mk.open(&PB::from(root), None, &[]).unwrap();
        let live: Answer = with_mk.answer(&req);
        assert_eq!(live.status, 200);
        let live_j: Json = ootrr_core::json::parse(&String::from_utf8(live.body).unwrap()).unwrap();
        assert_eq!(live_j.get("game_open").and_then(Json::as_bool), Some(true));
        let chests: &[Json] = live_j.get("chests").and_then(Json::as_arr).unwrap();
        assert!(!chests.is_empty());
        for c in chests {
            let h: &str = c.get("hash").and_then(Json::as_str).unwrap();
            assert!(!h.is_empty() && h.bytes().all(|b| b.is_ascii_digit()), "{c}");
            assert!(h.parse::<u64>().is_ok(), "{h}");
            assert!(c.get("gyaml").and_then(Json::as_str).is_some_and(|g| g.starts_with("Obj_TBox")), "{c}");
            assert_eq!(c.get("pos").and_then(Json::as_arr).map(<[Json]>::len), Some(3), "{c}");
            assert!(c.get("room").is_some(), "{c}");
        }
        assert!(chests.iter().any(|c| c.get("hash").and_then(Json::as_str) == Some("16757992849254467386")));
        let mut miss: Req = rq("GET", "/api/silver/targets", &[], "");
        miss.query = vec![("map".into(), "NoSuchMap".into())];
        assert_eq!(with_mk.answer(&miss).status, 422);
        let _ = std::fs::remove_dir_all(&mk);
    }
}
