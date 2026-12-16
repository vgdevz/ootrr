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
use crate::gs_map::{self, Index as GsIndex, RegionCatalog};
use crate::library::{COMMIT, Library};
use crate::live::Live;
use crate::logic_win;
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
const SIZES_MARKS: [&str; 4] = ["enemy_sizes.json", "enemy_kinds.json", "enemy_placements.json", "gates.json"];

fn same_dir(a: &P, b: &P) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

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
    longshot_mod: Option<PB>,
    data_dir: Mutex<Option<PB>>,
    paths: Mutex<OpenPaths>,
    warps: Warps,
    finder: Finder,
    control_pid: Mutex<Option<u32>>,
    placing: Mutex<()>,
    recoloring: Mutex<()>,
    editing: Mutex<()>,
    export_to: Option<PB>,
    exporting: AtomicBool,
    fills: Fills,
    gs_index: Mutex<Option<Arc<GsIndex>>>,
    gs_regions: Mutex<Option<Arc<RegionCatalog>>>,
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

fn is_longshot_get(path: &str) -> bool {
    matches!(
        path,
        "/api/warp"
            | "/api/placements"
            | "/api/gates"
            | "/api/gates/zone-check"
            | "/api/gates/zone-new"
            | "/api/enemies/placements"
            | "/api/enemies/gates"
            | "/api/enemies/goal"
            | "/api/enemies/kinds"
            | "/api/enemies/fills"
            | "/api/enemies/fill"
            | "/api/silver-rooms"
            | "/api/silver/targets"
            | "/api/gs/state"
            | "/api/gs/map"
    )
}

fn is_longshot_post(path: &str) -> bool {
    matches!(
        path,
        "/api/warp"
            | "/api/teleport"
            | "/api/game/spawn"
            | "/api/spawn"
            | "/api/live/control"
            | "/api/silver/game"
            | "/api/recolor/game"
            | "/api/editor/game"
            | "/api/placements/edit"
            | "/api/gates/edit"
            | "/api/enemies/reshuffle"
            | "/api/enemies/place"
            | "/api/enemies/copy-age"
            | "/api/enemies/room"
            | "/api/enemies/export"
            | "/api/silver-rooms"
            | "/api/gs/save"
            | "/api/gs/check-spot"
    )
}

impl Api {
    pub fn new(desktop: bool, look: bool) -> Api {
        Api { names: Mutex::new(None), data: OnceLock::new(), words: OnceLock::new(), shown: Mutex::new(None), live: OnceLock::new(), why: Mutex::new(String::new()), desktop, look, tools: None, longshot_mod: None, data_dir: Mutex::new(None), paths: Mutex::new(OpenPaths::default()), warps: Warps::default(), finder: Finder::default(), control_pid: Mutex::new(None), placing: Mutex::new(()), recoloring: Mutex::new(()), editing: Mutex::new(()), export_to: None, exporting: AtomicBool::new(false), fills: Fills::new(), gs_index: Mutex::new(None), gs_regions: Mutex::new(None) }
    }

    pub fn with_longshot_mod(mut self, dir: Option<PB>) -> Api {
        let dir: Option<PB> = dir.filter(|p| p.is_dir());
        self.tools = dir.as_deref().filter(|t| warp::tools_ok(t)).map(P::to_path_buf);
        self.longshot_mod = dir;
        self
    }

    fn longshot_mod_on(&self) -> bool {
        self.longshot_mod.is_some()
    }

    fn require_longshot_mod(&self) -> Hr<&P> {
        self.longshot_mod.as_deref().ok_or_else(|| Fail::new(404, "requires --longshot-mod"))
    }

    fn gs_paths(&self) -> Hr<gs::Paths> {
        let dd: Option<PB> = self.current_data_dir();
        gs::find(&gs::dirs(dd.as_deref(), self.longshot_mod.as_deref()))
    }

    fn gs_index(&self) -> Option<Arc<GsIndex>> {
        if let Some(i) = lock(&self.gs_index).as_ref() {
            return Some(Arc::clone(i));
        }
        let got: GsIndex = self.with(|s| Ok(gs_map::scan(&mut s.lib))).ok()?;
        let a: Arc<GsIndex> = Arc::new(got);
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

    fn gs_regions(&self) -> Hr<Arc<RegionCatalog>> {
        let mut g: MutexGuard<Option<Arc<RegionCatalog>>> = lock(&self.gs_regions);
        if let Some(c) = g.as_ref() {
            return Ok(Arc::clone(c));
        }
        let loaded: Arc<RegionCatalog> = Arc::new(RegionCatalog::load(
            self.world_dir().as_deref(),
            self.remake_dir().as_deref(),
            self.tables_data_dir().as_deref(),
        )?);
        *g = Some(Arc::clone(&loaded));
        Ok(loaded)
    }

    fn gs_map(&self, name: &str) -> Hr<Json> {
        let p: gs::Paths = self.gs_paths()?;
        let l: gs::Loaded = gs::load(&p)?;
        let idx: Arc<GsIndex> = self.gs_need_index()?;
        let cat: Arc<RegionCatalog> = self.gs_regions()?;
        self.with(|s| gs_map::map_view(&mut s.lib, &idx, &l, name, &cat))
    }

    fn gs_check(&self, j: &Json) -> Hr<Json> {
        let map: &str = body::text(j, "map")?;
        let spot: &Json = j.get("spot").filter(|s| s.as_obj().is_some()).ok_or_else(|| Fail::bad("spot must be an object"))?;
        let p: gs::Paths = self.gs_paths()?;
        let l: gs::Loaded = gs::load(&p)?;
        let idx: Arc<GsIndex> = self.gs_need_index()?;
        let cat: Arc<RegionCatalog> = self.gs_regions()?;
        let rule: Option<String> = match j.get("rule").and_then(Json::as_str) {
            Some(r) => Some(r.to_string()),
            None => spot.get("id").and_then(Json::as_str).and_then(|id| logic_win::pool_rule(self.world_dir().as_deref(), id)),
        };
        let a: gs_map::Ask = gs_map::Ask { map, spot, rule, catalog: &cat };
        self.with(|s| gs_map::check(&mut s.lib, &idx, &l, &a))
    }

    fn world_dir(&self) -> Option<PB> {
        self.remake_dir().and_then(|d| logic_win::world_dir(&[d]))
    }

    fn enemy_repo_root(&self) -> Option<PB> {
        if let Some(mk) = self.longshot_mod.as_deref() {
            let mk_data: PB = mk.join("data");
            if mk_data.join("enemy_placements.json").is_file() || mk_data.join("gates.json").is_file() {
                return Some(mk.to_path_buf());
            }
        }
        if let Some(dd) = self.current_data_dir()
            && (dd.join("enemy_placements.json").is_file() || dd.join("gates.json").is_file())
        {
            return dd.parent().map(P::to_path_buf);
        }
        if let Some(mk) = self.longshot_mod.as_deref()
            && let Ok(t) = crate::export::default_target(mk)
            && t.join("data").join("enemy_placements.json").is_file()
        {
            return Some(t);
        }
        self.remake_dir().and_then(|d| d.parent().map(P::to_path_buf))
    }

    fn require_enemy_repo_root(&self) -> Hr<PB> {
        self.require_longshot_mod()?;
        self.enemy_repo_root().ok_or_else(|| Fail::new(404, "no enemy data folder found"))
    }

    fn tables_data_dir(&self) -> Option<PB> {
        if let Some(mk) = self.longshot_mod.as_deref() {
            let mk_data: PB = mk.join("data");
            if mk_data.join("enemy_placements.json").is_file() || mk_data.join("gates.json").is_file() {
                return Some(mk_data);
            }
        }
        if let Some(dd) = self.current_data_dir()
            && (dd.join("enemy_placements.json").is_file()
                || dd.join("enemy_kinds.json").is_file()
                || dd.join("gates.json").is_file())
        {
            return Some(dd);
        }
        self.longshot_mod.as_deref()?;
        self.enemy_repo_root().map(|r| r.join("data"))
    }

    fn goal_rules_dir(&self) -> Option<PB> {
        self.longshot_mod.as_ref().map(|m| m.join("data"))
    }

    fn remake_dir(&self) -> Option<PB> {
        let ov: Option<PB> = self.current_data_dir();
        crate::editor::data_dir(ov.as_deref())
    }

    fn sizes_dir(&self) -> Option<PB> {
        let mk_data: Option<PB> = self.longshot_mod.as_deref().map(|m| m.join("data"));
        let own = |d: &PB| mk_data.as_deref().is_none_or(|m| !same_dir(m, d));
        let holds = |d: &PB| SIZES_MARKS.iter().any(|f| d.join(f).is_file());
        if let Some(dd) = self.current_data_dir()
            && own(&dd)
            && holds(&dd)
        {
            return Some(dd);
        }
        if let Some(mk) = self.longshot_mod.as_deref()
            && let Ok(t) = crate::export::default_target(mk)
        {
            let d: PB = t.join("data");
            if own(&d) && holds(&d) {
                return Some(d);
            }
        }
        self.remake_dir().filter(own)
    }

    fn difficulty_dir(&self) -> Option<(PB, bool, &'static str)> {
        if let Some(mk) = self.longshot_mod.as_deref()
            && mk.join("data").join("enemy_placements.json").is_file()
        {
            return Some((mk.join("data"), true, "modkit"));
        }
        if let Some(dd) = self.current_data_dir()
            && dd.join("enemy_placements.json").is_file()
        {
            return Some((dd, false, "data_dir"));
        }
        if let Some(mk) = self.longshot_mod.as_deref()
            && let Ok(t) = crate::export::default_target(mk)
            && t.join("data").join("enemy_placements.json").is_file()
        {
            return Some((t.join("data"), false, "repo"));
        }
        self.remake_dir().map(|d| (d, false, "data_dir"))
    }

    fn gs_commit(&self, p: &gs::Paths, cur: &gs::Loaded, doc: &Json) -> Hr<Json> {
        let errs: Vec<String> = gs::check_doc(doc, &cur.classes);
        if !errs.is_empty() {
            return Err(Fail::new(422, &format!("{} is not saved: {}", gs::POSITIONS, errs.join("; "))));
        }
        let clean: Json = gs::clean(doc, &cur.classes);
        let idx: Option<Arc<GsIndex>> = self.gs_index();
        let wr: Option<Arc<RegionCatalog>> = if self.world_dir().is_some() || self.current_data_dir().is_none() {
            Some(self.gs_regions()?)
        } else {
            None
        };
        let mut warnings: Vec<String> = gs::doc_warnings_with(&clean, &cur.classes, wr.as_ref().map(|c| &c.world_set));
        if let Some(i) = &idx {
            warnings.extend(self.with(|s| gs_map::game_warnings(&mut s.lib, i, &cur.classes, &clean))?);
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
        let doc: Json = gs::from_body(j, &cur.doc)?;
        self.gs_commit(&p, &cur, &doc)
    }

    fn silver_file(&self) -> Hr<PB> {
        Ok(crate::silver_rooms::path(self.require_longshot_mod()?))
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
        let Some(rk) = self.enemy_repo_root() else {
            return Ok(Json::obj());
        };
        let gf: PB = crate::gates::path(&rk);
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

    fn editor_live(&self, j: &Json) -> Hr<Json> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let tools: &P = self.tools.as_deref().ok_or_else(|| no(warp::NEEDS_TOOLS))?;
        if !warp::ls4ctl_of(tools).is_file() {
            return Err(no("editor mode needs tools/game/ls4ctl.py"));
        }
        let op: crate::editor_live::Op = crate::editor_live::parse(j)?;
        let (row, here): (Row, String) = self.game_ctl(false)?;
        crate::editor_live::validate(&op, Some(&here))?;
        let _guard: MutexGuard<()> = lock(&self.editing);
        let target: String = warp::target(&row);
        crate::editor_live::run(tools, &target, &op)
    }

    pub fn with_export_to(mut self, to: Option<PB>) -> Api {
        self.export_to = to;
        self
    }

    fn export(&self, j: &Json) -> Hr<Json> {
        let check_only: bool = j.get("check").and_then(Json::as_bool).unwrap_or(false);
        let mk: Option<&P> = self.longshot_mod.as_deref();
        let p: crate::export::Plan = crate::export::plan(mk, self.export_to.as_deref(), check_only)?;
        if self.exporting.swap(true, Ordering::SeqCst) {
            return Err(Fail::new(409, "an export is already running, wait for it to end"));
        }
        let out: Json = crate::export::run(&p);
        self.exporting.store(false, Ordering::SeqCst);
        Ok(out)
    }

    fn placements_file(&self) -> Hr<PB> {
        Ok(crate::placements::path(&self.require_enemy_repo_root()?))
    }

    fn place(&self, j: &Json) -> Hr<Json> {
        let f: PB = self.placements_file()?;
        let rk: PB = self.require_enemy_repo_root()?;
        let c: place::Click = place::parse(j)?;
        place::placeable(&rk, &c.kind)?;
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
        let mk: &P = self.require_longshot_mod()?;
        let listed: Json = crate::placements::list(&f, None)?;
        let rows: &[Json] = listed.get("placements").and_then(Json::as_arr).unwrap_or(&[]);
        let not_goal: std::collections::BTreeSet<String> = crate::tables::not_goal(&mk.join("data"));
        let n: usize = self.with(|s| Ok(crate::reshuffle::goal(&mut s.lib, variant, rows, &not_goal)?.len()))?;
        Ok(Json::obj().with("map", variant.into()).with("in_goal", Json::Int(n as i64)).with("target", Json::Int((crate::reshuffle::TIMES * n) as i64)))
    }

    fn reshuffle(&self, j: &Json) -> Hr<Json> {
        let f: PB = self.placements_file()?;
        let mk: &P = self.require_longshot_mod()?;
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
        let rk: PB = self.require_enemy_repo_root()?;
        let _g: MutexGuard<()> = lock(&self.placing);
        let base: &str = place::base_of(body::text(j, "map")?);
        let doc: Json = crate::placements::list(&f, Some(base))?;
        let rows: &[Json] = doc.get("placements").and_then(Json::as_arr).unwrap_or(&[]);
        let p: crate::copy_age::Plan = crate::copy_age::plan(rows, j)?;
        place::placeable(&rk, &p.kind)?;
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
        Ok(crate::gates::path(&self.require_enemy_repo_root()?))
    }

    pub fn with_data_dir(self, data_dir: Option<PB>) -> Api {
        *lock(&self.data_dir) = data_dir.map(|p| normalize_data_dir(&p)).filter(|p| p.is_dir());
        self.invalidate_names();
        self
    }

    fn current_data_dir(&self) -> Option<PB> {
        lock(&self.data_dir).clone()
    }

    fn found(&self, pid: Option<u32>) -> Option<Result<Row, String>> {
        let cp: Option<u32> = {
            let mut g: MutexGuard<Option<u32>> = lock(&self.control_pid);
            match (*g, pid) {
                (Some(c), Some(p)) if c == p => Some(c),
                _ => {
                    *g = None;
                    None
                }
            }
        };
        let (tools, pid): (&P, u32) = (self.tools.as_deref()?, pid?);
        let rows: Result<Vec<Row>, String> = self.finder.rows_for(tools, pid)?;
        Some(rows.and_then(|r| warp::pick_for(&r, pid, &warp::manifest_of, &warp::takeover_of, cp)))
    }

    fn set_control(&self, j: &Json) -> Hr<Json> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let pid: Option<u32> = match j.get("pid") {
            None | Some(Json::Null) => None,
            Some(Json::Int(n)) => Some(u32::try_from(*n).ok().filter(|v| *v > 0).ok_or_else(|| Fail::bad("pid must be a positive integer"))?),
            Some(_) => return Err(Fail::bad("pid must be an integer or null")),
        };
        *lock(&self.control_pid) = pid;
        Ok(Json::obj().with("ok", true.into()).with("pid", pid.map(|p| Json::Int(i64::from(p))).unwrap_or(Json::Null)))
    }

    fn select_live(&self, j: &Json) -> Hr<Json> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let pid: Option<u32> = match j.get("pid") {
            None | Some(Json::Null) => None,
            Some(Json::Int(n)) => Some(u32::try_from(*n).ok().filter(|v| *v > 0).ok_or_else(|| Fail::bad("pid must be a positive integer"))?),
            Some(_) => return Err(Fail::bad("pid must be an integer or null")),
        };
        self.live()?.set_target_pid(pid);
        {
            let mut cp: MutexGuard<Option<u32>> = lock(&self.control_pid);
            if *cp != pid {
                *cp = None;
            }
        }
        Ok(Json::obj().with("ok", true.into()).with("target_pid", pid.map(|p| Json::Int(i64::from(p))).unwrap_or(Json::Null)))
    }

    fn live_games(&self) -> Hr<Json> {
        if !(self.desktop && self.look) {
            return Ok(Json::obj().with("live", false.into()).with("games", Json::Arr(Vec::new())));
        }
        let (target_pid, attached_pid): (Option<u32>, Option<u32>) = {
            let l: MutexGuard<'_, Live> = self.live()?;
            (l.target_pid(), l.attached_pid())
        };
        let mut by_pid: std::collections::BTreeMap<u32, (String, bool, String)> = std::collections::BTreeMap::new();
        for pid in ootrr_mem::game::list_pids() {
            by_pid.insert(pid, (String::new(), false, String::new()));
        }
        if let Some(tools) = self.tools.as_deref() {
            if let Some(Ok(rows)) = self.finder.all_rows(tools) {
                for row in rows {
                    let tk: bool = warp::takeover_of(&row.run);
                    by_pid.insert(row.pid, (row.user, tk, row.pipe));
                }
            }
        }
        let games: Vec<Json> = by_pid
            .into_iter()
            .map(|(pid, (user, tk, pipe))| {
                Json::obj()
                    .with("pid", Json::Int(i64::from(pid)))
                    .with("user", user.as_str().into())
                    .with("takeover", tk.into())
                    .with("pipe", pipe.as_str().into())
            })
            .collect();
        Ok(Json::obj()
            .with("target_pid", target_pid.map(|p| Json::Int(i64::from(p))).unwrap_or(Json::Null))
            .with("attached_pid", attached_pid.map(|p| Json::Int(i64::from(p))).unwrap_or(Json::Null))
            .with("games", Json::Arr(games)))
    }

    fn live_state(&self, probe: bool) -> Res<Json> {
        let mut j: Json = self.live()?.state();
        self.add_warp(&mut j, probe);
        Ok(j)
    }

    fn add_warp(&self, j: &mut Json, probe: bool) {
        if self.longshot_mod_on() && probe && j.get("live").and_then(Json::as_bool) == Some(true) {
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
        let at: Option<V3> = spawn_at(j)?;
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
        *lock(&self.gs_regions) = None;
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
        let dd_set: Option<PB> = self.current_data_dir();
        let dd_res: String = crate::editor::data_dir(dd_set.as_deref()).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        Json::obj()
            .with("commit", COMMIT.into())
            .with("version", env!("CARGO_PKG_VERSION").into())
            .with("desktop", self.desktop.into())
            .with("live", (self.desktop && self.look).into())
            .with("longshot_mod", self.longshot_mod_on().into())
            .with("open", g.is_some().into())
            .with("game", g.as_ref().map(|s| Json::from(s.name.as_str())).unwrap_or(Json::Null))
            .with("game_path", paths.game.as_str().into())
            .with("update_path", paths.update.as_str().into())
            .with("mod_paths", Json::strs(paths.mods.iter().map(String::as_str)))
            .with("data_dir", dd_set.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default().as_str().into())
            .with("resolved_data_dir", dd_res.as_str().into())
            .with("why", lock(&self.why).as_str().into())
    }

    fn get(&self, r: &Req) -> Hr<Answer> {
        if is_longshot_get(&r.path) {
            self.require_longshot_mod()?;
        }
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
            p if matches!(p, "/api/live" | "/api/live/seed" | "/api/live/save") && !self.look => Answer { open: true, ..Answer::json(&Json::obj().with("live", false.into()).with("why", "this program was told not to look for a running game".into())) },
            "/api/live" if self.desktop => Answer { open: true, ..Answer::json(&self.live_state(probing(r))?) },
            "/api/live/games" => Answer::json(&self.live_games()?),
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
                let flags: &crate::flags::FlagIndex = match s.flags.as_ref() {
                    Some(f) => f,
                    None => s.flags.insert(crate::flags::FlagIndex::build(&mut s.lib)?),
                };
                Ok(flags.summary_json())
            })?),
            "/api/flags/detail" => {
                let q: &str = p("q")?;
                let res: Option<Json> = self.with(|s| {
                    let flags: &crate::flags::FlagIndex = match s.flags.as_ref() {
                        Some(f) => f,
                        None => s.flags.insert(crate::flags::FlagIndex::build(&mut s.lib)?),
                    };
                    Ok(flags.detail_json(q))
                })?;
                Answer::json(&res.ok_or_else(|| Fail::new(404, "no flag matches that name or hash"))?)
            }
            "/api/tables/summary" => {
                let data_d: Option<PB> = self.tables_data_dir();
                let goal_d: Option<PB> = self.goal_rules_dir();
                Answer::json(&self.with(|s| crate::tables::summary_with_goal(&mut s.lib, data_d.as_deref(), goal_d.as_deref()))?)
            }
            "/api/enemies/placements" => {
                let rk: PB = self.require_enemy_repo_root()?;
                Answer::json(&crate::enemies::placements(Some(&rk), p("map")?)?)
            }
            "/api/enemies/gates" => {
                let rk: PB = self.require_enemy_repo_root()?;
                Answer::json(&crate::enemies::gates(Some(&rk), p("map")?)?)
            }
            "/api/enemies/goal" => Answer::json(&self.goal(p("map")?)?),
            "/api/enemies/kinds" => {
                let rk: PB = self.require_enemy_repo_root()?;
                Answer::json(&crate::enemies::kinds_with_local(Some(&rk), self.longshot_mod.as_deref())?)
            }
            "/api/enemies/difficulty" => {
                let diff: Option<(PB, bool, &'static str)> = self.difficulty_dir();
                let goal_d: Option<PB> = self.goal_rules_dir();
                let (dir, can_export, src): (Option<&P>, bool, &str) = match diff.as_ref() {
                    Some((p, exp, src)) => (Some(p.as_path()), *exp, *src),
                    None => (None, false, "data_dir"),
                };
                Answer::json(&crate::difficulty::load_dir_with_goal(dir, goal_d.as_deref(), can_export, src)?)
            }
            "/api/enemies/sizes" => {
                let dir: Option<PB> = self.sizes_dir();
                Answer::json(&crate::sizes::load(dir.as_deref())?)
            }
            "/api/enemies/fills" => {
                let mk: &P = self.require_longshot_mod()?;
                Answer::json(&self.fills.summary(Some(mk))?)
            }
            "/api/enemies/fill" => {
                let mk: &P = self.require_longshot_mod()?;
                Answer::json(&self.fills.map_rows(Some(mk), p("index")?, p("map")?)?)
            }
            "/api/editor/catalog" => {
                let ov: Option<PB> = self.current_data_dir();
                Answer::json(&crate::editor::catalog(ov.as_deref())?)
            }
            "/api/logic/regions" => {
                let ov: Option<PB> = self.current_data_dir();
                Answer::json(&crate::logic_win::regions_list(ov.as_deref())?)
            }
            "/api/logic/location" => {
                let ov: Option<PB> = self.current_data_dir();
                Answer::json(&crate::logic_win::find_location(ov.as_deref(), p("name")?)?)
            }
            "/api/editor/uncovered" => {
                let map: &str = p("map")?;
                if map.trim().is_empty() || !warp::plain_name(map) {
                    return Err(Fail::bad("invalid map name"));
                }
                let include_scenery: bool = r.param("include_scenery").is_some_and(|v| v == "1" || v == "true");
                let ov: Option<PB> = self.current_data_dir();
                let dd: Option<PB> = crate::editor::data_dir(ov.as_deref());
                let reg_cat: Option<Arc<RegionCatalog>> = self.gs_regions().ok();
                Answer::json(&self.with(|s| {
                    let names: Arc<Names> = self.names()?;
                    crate::cross::uncovered_for_map(&mut s.lib, &names, dd.as_deref(), reg_cat.as_deref(), map, include_scenery)
                })?)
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
                let rk: PB = self.require_enemy_repo_root()?;
                let c: [f32; 2] = crate::zone::nums(p("center")?, "center")?;
                let h: [f32; 2] = crate::zone::nums(p("half")?, "half")?;
                let y: [f32; 1] = crate::zone::nums(p("yaw")?, "yaw")?;
                Answer::json(&crate::zone::check(&rk, p("id")?, c, h, y[0])?)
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
            "/api/logic-win/target" => {
                let (w, m): (Option<PB>, Option<PB>) = (self.world_dir(), self.remake_dir());
                Answer::json(&logic_win::target(w.as_deref(), m.as_deref(), p("kind")?, p("id")?, r.param("region"))?)
            }
            "/api/logic-win/pool" => Answer::json(&logic_win::pool(self.world_dir().as_deref())?),
            "/api/score-weights" => Answer::json(&crate::scores::load(self.remake_dir().as_deref())?),
            "/api/status" => Answer::json(&Json::obj().with("mode", "devtools".into()).with("services", Json::Arr(Vec::new()))),
            path if path.starts_with("/api/") => return Err(Fail::new(404, "no such endpoint")),
            path => {
                let (kind, b): (&'static str, Vec<u8>) = page::get(path).ok_or_else(|| Fail::new(404, "no such page"))?;
                Answer::bytes(kind, b)
            }
        })
    }

    fn post(&self, r: &Req) -> Hr<Answer> {
        if is_longshot_post(&r.path) {
            self.require_longshot_mod()?;
        }
        if (r.path == "/api/warp"
            || r.path == "/api/teleport"
            || r.path == "/api/game/spawn"
            || r.path == "/api/spawn"
            || r.path == "/api/live/control"
            || r.path == "/api/live/select"
            || r.path == "/api/silver/game"
            || r.path == "/api/recolor/game"
            || r.path == "/api/editor/game")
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
                let data_opt: Option<&str> = body::opt_text(&j, "data_dir")?;
                if data_opt.is_some() && r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("settings updates are accepted from this program's own page only"));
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
                if let Some(dd) = data_opt {
                    let t: &str = dd.trim();
                    *lock(&self.data_dir) = (!t.is_empty()).then(|| normalize_data_dir(P::new(t)));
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
                if let Some(dd) = body::opt_text(&j, "data_dir")? {
                    let t: &str = dd.trim();
                    if !t.is_empty() {
                        let v: Json = validate_path_field("data_dir", t, "", "");
                        if v.get("ok").and_then(Json::as_bool) != Some(true) {
                            return Err(Fail::bad(v.get("error").and_then(Json::as_str).unwrap_or("invalid ootrr_data_dir")));
                        }
                    }
                    *lock(&self.data_dir) = (!t.is_empty()).then(|| normalize_data_dir(P::new(t)));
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
            "/api/editor/rename-area" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("logic edits are accepted from this program's own page only"));
                }
                let from_area: &str = body::text(&j, "from")?;
                let to_area: &str = body::text(&j, "to")?;
                let ov: Option<PB> = self.current_data_dir();
                let dd: PB = crate::editor::data_dir(ov.as_deref()).ok_or_else(|| Fail::new(404, "ootrr data/ folder not found"))?;
                let res: Json = crate::editor::rename_area(&dd, from_area, to_area)?;
                self.invalidate_names();
                Answer::json(&res)
            }
            "/api/logic/location" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("logic edits are accepted from this program's own page only"));
                }
                let ov: Option<PB> = self.current_data_dir();
                let res: Json = crate::logic_win::set_location(ov.as_deref(), &j)?;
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
            "/api/enemies/difficulty" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("difficulty edits are accepted from this program's own page only"));
                }
                let diff: Option<(PB, bool, &'static str)> = self.difficulty_dir();
                let _g: MutexGuard<()> = lock(&self.placing);
                Answer::json(&crate::difficulty::save_dir(diff.as_ref().map(|(p, _, _)| p.as_path()), &j)?)
            }
            "/api/enemies/sizes" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("enemy size edits are accepted from this program's own page only"));
                }
                let dir: Option<PB> = self.sizes_dir();
                let _g: MutexGuard<()> = lock(&self.placing);
                Answer::json(&crate::sizes::save(dir.as_deref(), &j)?)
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
            "/api/editor/game" => Answer::json(&self.editor_live(&j)?),
            "/api/live/control" => Answer::json(&self.set_control(&j)?),
            "/api/live/select" => Answer::json(&self.select_live(&j)?),
            "/api/gs/save" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("Gold Skulltula edits are accepted from this program's own page only"));
                }
                Answer::json(&self.gs_save(&j)?)
            }
            "/api/gs/check-spot" => Answer::json(&self.gs_check(&j)?),
            "/api/logic-win/save" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("logic edits are accepted from this program's own page only"));
                }
                let (w, m): (Option<PB>, Option<PB>) = (self.world_dir(), self.remake_dir());
                let res: Json = logic_win::save(w.as_deref(), m.as_deref(), &j)?;
                self.invalidate_names();
                Answer::json(&res)
            }
            "/api/score-weights" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("score weight edits are accepted from this program's own page only"));
                }
                let res: Json = crate::scores::save(self.remake_dir().as_deref(), &j)?;
                Answer::json(&res)
            }
            _ => return Err(Fail::new(404, "no such endpoint")),
        })
    }

    pub fn answer(&self, r: &Req) -> Answer {
        let host: &str = r.head("host").unwrap_or("");
        let name: &str = host.rsplit_once(':').map(|h| h.0).unwrap_or(host);
        let live: bool = matches!(r.path.as_str(), "/api/live" | "/api/live/seed" | "/api/live/save");
        let out: Hr<Answer> = if !HOSTS.contains(&name) {
            Err(Fail::deny("open this by 127.0.0.1"))
        } else if r.head("origin").is_some_and(|o| o != format!("http://{host}")) && !live {
            Err(Fail::deny("another site asked for this"))
        } else {
            match r.method.as_str() {
                "GET" => self.get(r),
                "POST" if !live => self.post(r),
                "OPTIONS" if live => Ok(Answer { status: 204, open: true, ..Answer::bytes("text/plain", Vec::new()) }),
                _ => Err(Fail::new(405, "this endpoint does not take that method")),
            }
        };
        out.unwrap_or_else(|f| Answer { open: live && f.status != 403, ..Answer::fail(&f) })
    }
}

fn spawn_at(j: &Json) -> Hr<Option<V3>> {
    if j.get("at").is_some() && j.get("pos").is_some() {
        return Err(Fail::bad("give at or pos, not both"));
    }
    if let Some((k, v)) = ["at", "pos"].iter().find_map(|k| j.get(k).map(|v| (*k, v))) {
        let arr: &[Json] = v.as_arr().filter(|a| a.len() == 3).ok_or_else(|| Fail::bad(&format!("{k} must be [x, y, z]")))?;
        let mut out: V3 = [0.0; 3];
        for (i, item) in arr.iter().enumerate() {
            out[i] = item.as_f64().filter(|n| n.is_finite()).ok_or_else(|| Fail::bad(&format!("{k} must be finite numbers")))?;
        }
        return Ok(Some(out));
    }
    if j.get("x").is_some() || j.get("y").is_some() || j.get("z").is_some() {
        let num = |k: &str| j.get(k).and_then(Json::as_f64).filter(|v| v.is_finite()).ok_or_else(|| Fail::bad(&format!("{k} must be a number")));
        return Ok(Some([num("x")?, num("y")?, num("z")?]));
    }
    Ok(None)
}

fn val_res(field: &str, ok: bool, empty: bool, detail: &str, error: &str) -> Json {
    Json::obj()
        .with("field", field.into())
        .with("ok", ok.into())
        .with("empty", empty.into())
        .with("detail", detail.into())
        .with("error", error.into())
}

fn normalize_data_dir(p: &P) -> PB {
    let sub: PB = p.join("data");
    if sub.is_dir() {
        sub
    } else {
        p.to_path_buf()
    }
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
        "data_dir" => {
            if value.is_empty() {
                return match crate::editor::data_dir(None) {
                    Some(d) => val_res(field, true, true, &format!("Using default data/ folder: {}", d.display()), ""),
                    None => val_res(field, true, true, "Optional: no default data/ folder found. Browse to select a worktree or data/ folder.", ""),
                };
            }
            let raw: &P = P::new(value);
            if !raw.is_dir() {
                return val_res(field, false, false, "", &format!("Data folder does not exist or is not a directory: {value}"));
            }
            let p: PB = normalize_data_dir(raw);
            let mut found: Vec<&str> = Vec::new();
            let check_files: [&str; 8] = [
                "locations.json",
                "pots_catalog.json",
                "pots_remake.json",
                "free_remake.json",
                "rocks_catalog.json",
                "enemy_placements.json",
                "enemy_kinds.json",
                "gates.json",
            ];
            for f in check_files {
                let fp: PB = p.join(f);
                if fp.is_file() {
                    match std::fs::read_to_string(&fp).and_then(|s| ootrr_core::json::parse(&s).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))) {
                        Ok(_) => found.push(f),
                        Err(e) => return val_res(field, false, false, "", &format!("{f} is not valid JSON: {e}")),
                    }
                }
            }
            if found.is_empty() {
                return val_res(field, false, false, "", "Folder does not contain any OOTRR data JSONs (expected enemy_placements.json, locations.json, etc.).");
            }
            val_res(field, true, false, &format!("Found {} data file(s) in {}: {}", found.len(), p.display(), found.join(", ")), "")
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
        let d: PB = tools_dir("origin");
        let bare: Api = Api::new(false, false);
        assert_eq!(warp_post(&bare, "{}").0, 404);
        let a: Api = Api::new(false, false).with_longshot_mod(Some(d.clone()));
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
        let _ = std::fs::remove_dir_all(&d);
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
        let a: Api = Api::new(true, true).with_longshot_mod(Some(d.clone()));
        let state = || Json::obj().with("live", true.into()).with("pid", Json::Int(5));
        let mut j: Json = state();
        a.add_warp(&mut j, false);
        assert!(j.get("warp").is_none());
        assert_eq!(a.finder.asked(), 0);
        a.add_warp(&mut j, true);
        assert!(j.get("warp").is_some());
        assert_eq!(a.finder.asked(), 1);
        let mut plain: Json = state();
        Api::new(true, true).add_warp(&mut plain, true);
        assert!(plain.get("warp").is_none());
        let mut off: Json = Json::obj().with("live", false.into());
        a.add_warp(&mut off, true);
        assert!(off.get("warp").is_none());
        assert_eq!(a.finder.asked(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    fn tools_dir(n: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for f in [crate::warp::goto_of(&d), crate::warp::attach_of(&d)] {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "x").unwrap();
        }
        d
    }

    #[test]
    fn a_warp_is_refused_with_its_reason_before_anything_is_read_or_run() {
        assert_eq!(warp_post(&Api::new(false, false), "{}").0, 404);
        let empty: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-empty-warp-{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        let (st, t): (u16, String) = warp_post(&Api::new(false, false).with_longshot_mod(Some(empty.clone())), "{}");
        assert!(st == 409 && t.contains("isn't looking for a running game"), "{st} {t}");
        let (st, t): (u16, String) = warp_post(&Api::new(true, true).with_longshot_mod(Some(empty.clone())), "{\"map\":\"A\",\"x\":1,\"y\":2,\"z\":3}");
        assert!(st == 409 && t.contains("warp needs the playtest tools folder"), "{st} {t}");
        let d: PB = tools_dir("refuse");
        let a: Api = Api::new(true, true).with_longshot_mod(Some(d.clone()));
        for (b, why) in [("{\"x\":1,\"y\":2,\"z\":3}", "map"), ("{\"map\":\"A\",\"x\":\"1\",\"y\":2,\"z\":3}", "x must be a number"), ("{\"map\":\"A\",\"x\":1,\"y\":2}", "z must be a number"), ("{\"map\":\"--age\",\"x\":1,\"y\":2,\"z\":3}", "not a map name")] {
            let (st, t): (u16, String) = warp_post(&a, b);
            assert!(st == 400 && t.contains(why), "{b}: {st} {t}");
        }
        let _ = std::fs::remove_dir_all(&empty);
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
        assert_eq!(teleport_post(&Api::new(false, false), own, "{}").0, 404);
        let empty: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-empty-tp-{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        let no_look: Api = Api::new(false, false).with_longshot_mod(Some(empty.clone()));
        assert_eq!(teleport_post(&no_look, None, "{}").0, 403);
        assert_eq!(teleport_post(&no_look, Some("https://evil.example"), "{}").0, 403);
        let (st, t): (u16, String) = teleport_post(&no_look, own, "{}");
        assert!(st == 409 && t.contains("isn't looking for a running game"), "{st} {t}");
        let (st, t): (u16, String) = teleport_post(&Api::new(true, true).with_longshot_mod(Some(empty.clone())), own, "{\"map\":\"A\"}");
        assert!(st == 409 && t.contains("warp needs the playtest tools folder"), "{st} {t}");
        let d: PB = tools_dir("teleport");
        let a: Api = Api::new(true, true).with_longshot_mod(Some(d.clone()));
        for (b, why) in [("{}", "map"), ("{\"map\":\"--age\"}", "not a map name"), ("{\"map\":\"A b\"}", "not a map name")] {
            let (st, t): (u16, String) = teleport_post(&a, own, b);
            assert!(st == 400 && t.contains(why), "{b}: {st} {t}");
        }
        assert!(!a.warps.busy());
        let _ = std::fs::remove_dir_all(&empty);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_folder_without_the_tools_leaves_warping_off() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-none-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let api_none: Api = Api::new(true, true).with_longshot_mod(Some(d.clone()));
        assert!(api_none.longshot_mod_on() && api_none.tools.is_none());
        let e: PB = tools_dir("some");
        let api_some: Api = Api::new(true, true).with_longshot_mod(Some(e.clone()));
        assert!(api_some.longshot_mod_on() && api_some.tools.is_some());
        let _ = std::fs::remove_dir_all(&d);
        std::fs::remove_dir_all(&e).unwrap();
    }

    #[test]
    fn live_control_enforces_origin_stores_pid_and_clears_on_pid_change() {
        let d: PB = tools_dir("ctrl");
        let a: Api = Api::new(true, true).with_longshot_mod(Some(d.clone()));
        let own: &str = "http://127.0.0.1:47822";
        assert_eq!(a.answer(&rq("POST", "/api/live/control", &[("content-type", "application/json")], "{\"pid\":55}")).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/live/control", &[("origin", own), ("content-type", "application/json")], "{\"pid\":0}")).status, 400);
        let res: Answer = a.answer(&rq("POST", "/api/live/control", &[("origin", own), ("content-type", "application/json")], "{\"pid\":55}"));
        assert_eq!(res.status, 200);
        assert_eq!(*lock(&a.control_pid), Some(55));
        let _ = a.found(Some(99));
        assert_eq!(*lock(&a.control_pid), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_warp_nobody_started_is_told_unknown_and_a_bad_id_is_refused() {
        let d: PB = tools_dir("unknown");
        let a: Api = Api::new(false, false).with_longshot_mod(Some(d.clone()));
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
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn placement_edits_are_taken_only_from_this_program_s_own_page() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-placements-{}", std::process::id()));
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
        assert!(st == 404 && t2.contains("--longshot-mod"), "{st} {t2}");
        let a: Api = Api::new(false, false).with_longshot_mod(Some(d.clone()));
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
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-gates-{}", std::process::id()));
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
        assert!(st == 404 && t2.contains("--longshot-mod"), "{st} {t2}");
        assert_eq!(bare.answer(&rq("GET", "/api/gates", &[], "")).status, 404);
        let a: Api = Api::new(false, false).with_longshot_mod(Some(d.clone()));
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
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-export-{}", std::process::id()));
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
        assert!(st == 404 && t2.contains("--longshot-mod"), "{st} {t2}");
        let a: Api = Api::new(false, false).with_longshot_mod(Some(mk)).with_export_to(Some(t));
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
    fn validate_path_fields_checks_data_dir() {
        let base: PB = std::env::temp_dir().join(format!("ootrr-val-paths-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dd: PB = base.join("data");
        std::fs::create_dir_all(&dd).unwrap();

        assert_eq!(validate_path_field("modkit", dd.to_str().unwrap(), "", "").get("ok").and_then(Json::as_bool), Some(false));
        assert_eq!(validate_path_field("data_dir", dd.to_str().unwrap(), "", "").get("ok").and_then(Json::as_bool), Some(false));
        std::fs::write(dd.join("locations.json"), "{\"format\":1,\"locations\":[]}").unwrap();
        assert_eq!(validate_path_field("data_dir", dd.to_str().unwrap(), "", "").get("ok").and_then(Json::as_bool), Some(true));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn enemy_fills_routes_validate_and_serve_real_data() {
        let bare: Api = Api::new(false, false);
        assert_eq!(bare.answer(&rq("GET", "/api/enemies/fills", &[], "")).status, 404);
        let mut r409: Req = rq("GET", "/api/enemies/fill", &[], "");
        r409.query = vec![("index".into(), "0".into()), ("map".into(), "KokiriForest".into())];
        assert_eq!(bare.answer(&r409).status, 404);

        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-fills-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let ex: PB = d.join("data").join("enemy_extras");
        std::fs::create_dir_all(&ex).unwrap();
        let tsv: &str = "extra/horde/KokiriForest/0001\tKokiriForest\t\tchild\tEnemy_Keese\t1.0\t2.0\t3.0\t0.0\t0.0\tair,2.0,6.0\n";
        std::fs::write(ex.join("0.tsv.zs"), ootrr_core::zs::compress_raw(tsv.as_bytes(), None).unwrap()).unwrap();

        let a: Api = Api::new(false, false).with_longshot_mod(Some(d.clone()));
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
        assert_eq!(post(&Api::new(false, false), &[own], r#"{"op":"on"}"#).0, 404);
        let empty: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-empty-sv-{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        let no_look: Api = Api::new(false, false).with_longshot_mod(Some(empty.clone()));
        assert_eq!(post(&no_look, &[], "{}").0, 403);
        assert_eq!(post(&no_look, &[("origin", "https://evil.example")], "{}").0, 403);
        assert_eq!(post(&no_look, &[("origin", "http://127.0.0.1:1")], "{}").0, 403);
        let no_ct: Answer = no_look.answer(&rq("POST", "/api/silver/game", &[own, ("content-type", "text/plain")], "{}"));
        assert_eq!(no_ct.status, 415);

        let (st, t): (u16, String) = post(&no_look, &[own], r#"{"op":"on"}"#);
        assert!(st == 409 && t.contains("isn't looking"), "{st} {t}");
        let (st, t): (u16, String) = post(&Api::new(true, true).with_longshot_mod(Some(empty.clone())), &[own], r#"{"op":"on"}"#);
        assert!(st == 409 && t.contains(warp::NEEDS_TOOLS), "{st} {t}");

        let d: PB = tools_dir("silver-game");
        let (st, t): (u16, String) = post(&Api::new(true, true).with_longshot_mod(Some(d.clone())), &[own], r#"{"op":"on"}"#);
        assert!(st == 409 && t.contains("ls4ctl.py"), "{st} {t}");

        let ctl: PB = warp::ls4ctl_of(&d);
        std::fs::create_dir_all(ctl.parent().unwrap()).unwrap();
        std::fs::write(&ctl, "x").unwrap();
        let a: Api = Api::new(true, true).with_longshot_mod(Some(d.clone()));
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
        let _ = std::fs::remove_dir_all(&empty);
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
        assert_eq!(post(&Api::new(false, false), &[own], r#"{"op":"nearby"}"#).0, 404);
        let empty: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-empty-rc-{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        let no_look: Api = Api::new(false, false).with_longshot_mod(Some(empty.clone()));
        assert_eq!(post(&no_look, &[], "{}").0, 403);
        assert_eq!(post(&no_look, &[("origin", "https://evil.example")], "{}").0, 403);
        assert_eq!(post(&no_look, &[("origin", "http://127.0.0.1:1")], "{}").0, 403);
        let no_ct: Answer = no_look.answer(&rq("POST", "/api/recolor/game", &[own, ("content-type", "text/plain")], "{}"));
        assert_eq!(no_ct.status, 415);

        let (st, t): (u16, String) = post(&no_look, &[own], r#"{"op":"nearby"}"#);
        assert!(st == 409 && t.contains("isn't looking"), "{st} {t}");
        let (st, t): (u16, String) = post(&Api::new(true, true).with_longshot_mod(Some(empty.clone())), &[own], r#"{"op":"nearby"}"#);
        assert!(st == 409 && t.contains(warp::NEEDS_TOOLS), "{st} {t}");

        let d: PB = tools_dir("recolor-game");
        let (st, t): (u16, String) = post(&Api::new(true, true).with_longshot_mod(Some(d.clone())), &[own], r#"{"op":"nearby"}"#);
        assert!(st == 409 && t.contains("ls4ctl.py"), "{st} {t}");

        let ctl: PB = warp::ls4ctl_of(&d);
        std::fs::create_dir_all(ctl.parent().unwrap()).unwrap();
        std::fs::write(&ctl, "x").unwrap();
        let a: Api = Api::new(true, true).with_longshot_mod(Some(d.clone()));
        for bad in [
            r#"{}"#,
            r#"{"op":"bad"}"#,
            r#"{"op":"get","key":"bad"}"#,
            r#"{"op":"spawn","kind":"--age"}"#,
            r#"{"op":"set","key":"1.2","param":"scale","value":99}"#,
        ] {
            assert_eq!(post(&a, &[own], bad).0, 400, "{bad}");
        }
        let _ = std::fs::remove_dir_all(&empty);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn silver_targets_returns_gates_offline_and_chest_hashes_as_decimal_strings() {
        let mk: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-silver-targets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&mk);
        std::fs::create_dir_all(mk.join("data")).unwrap();
        let gates_json: &str = "{\n \"extra/gate_06\": {\n  \"map\": \"KokiriForest\",\n  \"barrier\": {\n   \"map\": \"KokiriForest_Child\"\n  }\n },\n \"extra/gate_adult\": {\n  \"map\": \"KokiriForest\",\n  \"barrier\": {\n   \"map\": \"KokiriForest_Adult\"\n  }\n },\n \"extra/gate_other\": {\n  \"map\": \"WaterTemple\"\n }\n}\n";
        std::fs::write(crate::gates::path(&mk), gates_json).unwrap();
        let bare: Api = Api::new(false, false);
        let mut req: Req = rq("GET", "/api/silver/targets", &[], "");
        req.query = vec![("map".into(), "KokiriForest_Child".into())];
        assert_eq!(bare.answer(&req).status, 404);

        let with_mk: Api = Api::new(false, false).with_longshot_mod(Some(mk.clone()));
        assert_eq!(with_mk.answer(&rq("GET", "/api/silver/targets", &[], "")).status, 400);
        let mut bad: Req = rq("GET", "/api/silver/targets", &[], "");
        bad.query = vec![("map".into(), "--age".into())];
        assert_eq!(with_mk.answer(&bad).status, 400);

        let got_mk: Answer = with_mk.answer(&req);
        assert_eq!(got_mk.status, 200);
        let mk_j: Json = ootrr_core::json::parse(&String::from_utf8(got_mk.body).unwrap()).unwrap();
        let gs: &Json = mk_j.get("gates").unwrap();
        assert!(gs.get("extra/gate_06").is_some());
        assert!(gs.get("extra/gate_adult").is_none());
        assert!(gs.get("extra/gate_other").is_none());
        assert_eq!(mk_j.get("game_open").and_then(Json::as_bool), Some(false));
        assert_eq!(mk_j.get("why").and_then(Json::as_str), Some("no game folder is open"));
        assert_eq!(mk_j.get("chests").and_then(Json::as_arr).map(<[Json]>::len), Some(0));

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

    #[test]
    fn a_spawn_takes_its_spot_as_at_pos_or_x_y_z() {
        let one = |t: &str| spawn_at(&ootrr_core::json::parse(t).unwrap());
        assert_eq!(one(r#"{"kind":"Enemy_Skulltula_Gold","at":[1,2.5,-3]}"#).unwrap(), Some([1.0, 2.5, -3.0]));
        assert_eq!(one(r#"{"kind":"Obj_BrokenBox_A_01","pos":[4,5,6]}"#).unwrap(), Some([4.0, 5.0, 6.0]));
        assert_eq!(one(r#"{"kind":"Obj_Tree_A_01","x":1,"y":2,"z":3}"#).unwrap(), Some([1.0, 2.0, 3.0]));
        assert_eq!(one(r#"{"kind":"Obj_BrokenRock_A_01"}"#).unwrap(), None);
        assert!(one(r#"{"at":[1,2]}"#).unwrap_err().msg.contains("at must be [x, y, z]"));
        assert!(one(r#"{"at":[1,"a",3]}"#).unwrap_err().msg.contains("finite numbers"));
        assert!(one(r#"{"at":[1,2,3],"pos":[1,2,3]}"#).is_err());
        assert!(one(r#"{"x":1}"#).unwrap_err().msg.contains("y must be a number"));
        let d: PB = tools_dir("spawn-spot");
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let bare: Answer = Api::new(false, false).answer(&rq("POST", "/api/game/spawn", &[("content-type", "application/json"), own], r#"{"kind":"Enemy_Skulltula_Gold","at":[1,2,3]}"#));
        assert_eq!(bare.status, 404);
        let enabled: Answer = Api::new(false, false).with_longshot_mod(Some(d.clone())).answer(&rq("POST", "/api/game/spawn", &[("content-type", "application/json"), own], r#"{"kind":"Enemy_Skulltula_Gold","at":[1,2,3]}"#));
        assert_eq!(enabled.status, 409);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn longshot_mod_gate_hides_modkit_and_wip_routes_by_default() {
        let a: Api = Api::new(true, true);
        let info: Json = a.info();
        assert_eq!(info.get("longshot_mod").and_then(Json::as_bool), Some(false));
        assert!(info.get("modkit_path").is_none());
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        for path in [
            "/api/warp",
            "/api/placements",
            "/api/gates",
            "/api/gates/zone-check",
            "/api/gates/zone-new",
            "/api/enemies/placements",
            "/api/enemies/gates",
            "/api/enemies/goal",
            "/api/enemies/kinds",
            "/api/enemies/fills",
            "/api/enemies/fill",
            "/api/silver-rooms",
            "/api/silver/targets",
            "/api/gs/state",
            "/api/gs/map",
        ] {
            assert_eq!(a.answer(&rq("GET", path, &[], "")).status, 404, "{path}");
        }
        for path in [
            "/api/warp",
            "/api/teleport",
            "/api/game/spawn",
            "/api/spawn",
            "/api/silver/game",
            "/api/recolor/game",
            "/api/editor/game",
            "/api/placements/edit",
            "/api/gates/edit",
            "/api/enemies/reshuffle",
            "/api/enemies/place",
            "/api/enemies/copy-age",
            "/api/enemies/room",
            "/api/enemies/export",
            "/api/silver-rooms",
            "/api/gs/save",
            "/api/gs/check-spot",
        ] {
            assert_eq!(a.answer(&rq("POST", path, &[("content-type", "application/json"), own], "{}")).status, 404, "{path}");
        }
        assert_eq!(a.answer(&rq("GET", "/api/live/probe", &[], "")).status, 404);
        assert_ne!(a.answer(&rq("GET", "/api/tables/summary", &[], "")).status, 404);
        assert_ne!(a.answer(&rq("GET", "/api/logic-win/pool", &[], "")).status, 404);
        assert_ne!(a.answer(&rq("GET", "/api/score-weights", &[], "")).status, 404);
        assert_ne!(a.answer(&rq("GET", "/api/enemies/difficulty", &[], "")).status, 404);
        assert_ne!(a.answer(&rq("POST", "/api/enemies/difficulty", &[("content-type", "application/json"), own], "{}")).status, 404);
        let d: PB = tools_dir("tables-no-modkit");
        assert_eq!(a.with_data_dir(Some(d.clone())).tables_data_dir(), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn gs_save_validates_region_container_attach_and_world_warnings() {
        let mk: PB = tools_dir("gs-save-validation");
        std::fs::create_dir_all(mk.join("data")).unwrap();
        std::fs::write(
            mk.join("data").join(gs::CLASSES),
            r#"{"entries":[{"name":"KF GS Know It All House","hash":"17067594426901953848","region":"Kokiri Forest"}]}"#,
        )
        .unwrap();
        let a: Api = Api::new(false, false).with_longshot_mod(Some(mk.clone()));
        let own: [(&str, &str); 2] = [("content-type", "application/json"), ("origin", "http://127.0.0.1:47822")];
        let kf_out: &str = r#"{"hash":"17067594426901953848","name":"KF GS Know It All House"}"#;

        let no_reg: String = format!(r#"{{"pool":[{{"id":"kf-1","area":"KF","label":"L","file":"Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs","to":[1,2,3]}}],"excluded_vanilla":[{kf_out}]}}"#);
        let r1: Answer = a.answer(&rq("POST", "/api/gs/save", &own, &no_reg));
        assert_eq!(r1.status, 422);
        let j1: Json = ootrr_core::json::parse(&String::from_utf8(r1.body).unwrap()).unwrap();
        assert!(j1.get("error").and_then(Json::as_str).is_some_and(|e| e.contains("region is missing")), "{j1}");

        let null_cont: String = format!(r#"{{"pool":[{{"id":"kf-1","area":"KF","label":"L","file":"Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs","region":"Kokiri Forest","to":[1,2,3],"container":null,"attach_hash":"77"}}],"excluded_vanilla":[{kf_out}]}}"#);
        let r2: Answer = a.answer(&rq("POST", "/api/gs/save", &own, &null_cont));
        assert_eq!(r2.status, 422);
        let j2: Json = ootrr_core::json::parse(&String::from_utf8(r2.body).unwrap()).unwrap();
        assert!(j2.get("error").and_then(Json::as_str).is_some_and(|e| e.contains("attach_hash needs a container")), "{j2}");
        assert!(!mk.join("data").join(gs::POSITIONS).exists());

        let world_reg: String = format!(r#"{{"pool":[{{"id":"kf-1","area":"KF","label":"L","file":"Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs","region":"KF Midos House","to":[1,2,3]}}],"excluded_vanilla":[{kf_out}]}}"#);
        let r3: Answer = a.answer(&rq("POST", "/api/gs/save", &own, &world_reg));
        assert_eq!(r3.status, 200);
        let j3: Json = ootrr_core::json::parse(&String::from_utf8(r3.body).unwrap()).unwrap();
        assert_eq!(j3.get("warnings").and_then(Json::as_arr).map(<[Json]>::len), Some(0), "{j3}");

        let _ = std::fs::remove_dir_all(&mk);
    }

    #[test]
    fn gs_map_and_check_spot_expose_room_regions_all_regions_and_inferred_region() {
        let Some(root): Option<std::ffi::OsString> = std::env::var_os(crate::opts::ENV).filter(|r| !r.is_empty()) else {
            return;
        };
        let mk: PB = tools_dir("gs-map-infer");
        std::fs::create_dir_all(mk.join("data")).unwrap();
        std::fs::write(
            mk.join("data").join(gs::CLASSES),
            r#"{"entries":[{"name":"Deku Tree GS Basement Back Room","hash":"17501688996789643983","region":"Deku Tree Basement Back Room"},{"name":"KF GS Know It All House","hash":"17067594426901953848","region":"Kokiri Forest"}]}"#,
        )
        .unwrap();
        let a: Api = Api::new(false, false).with_longshot_mod(Some(mk.clone()));
        a.open(&PB::from(root), None, &[]).unwrap();

        let mut map_req: Req = rq("GET", "/api/gs/map", &[], "");
        map_req.query = vec![("name".into(), "InsideTheDekuTree".into())];
        let map_ans: Answer = a.answer(&map_req);
        assert_eq!(map_ans.status, 200);
        let map_j: Json = ootrr_core::json::parse(&String::from_utf8(map_ans.body).unwrap()).unwrap();
        let rr: &Json = map_j.get("room_regions").unwrap();
        assert_eq!(rr.get("2").and_then(Json::as_arr).map(|v| v.iter().filter_map(Json::as_str).collect::<Vec<&str>>()), Some(vec!["Deku Tree Slingshot Room"]));
        assert!(map_j.get("all_regions").and_then(Json::as_arr).is_some_and(|v| v.len() > 300));
        let pts: &[Json] = map_j.get("region_points").and_then(Json::as_arr).unwrap();
        assert!(!pts.is_empty());
        let sling_pos: &Json = pts.iter().find(|p| p.get("room").and_then(Json::as_i64) == Some(2)).and_then(|p| p.get("pos")).unwrap();

        let own: [(&str, &str); 2] = [("content-type", "application/json"), ("origin", "http://127.0.0.1:47822")];
        let body: String = format!(r#"{{"map":"InsideTheDekuTree","spot":{{"to":{sling_pos}}}}}"#);
        let chk_ans: Answer = a.answer(&rq("POST", "/api/gs/check-spot", &own, &body));
        assert_eq!(chk_ans.status, 200);
        let chk_j: Json = ootrr_core::json::parse(&String::from_utf8(chk_ans.body).unwrap()).unwrap();
        assert_eq!(chk_j.get("inferred_region").and_then(Json::as_str), Some("Deku Tree Slingshot Room"));
        assert_eq!(chk_j.get("inference_kind").and_then(Json::as_str), Some("unique_room"));
        assert_eq!(chk_j.get("room_regions").and_then(Json::as_arr).map(|v| v.iter().filter_map(Json::as_str).collect::<Vec<&str>>()), Some(vec!["Deku Tree Slingshot Room"]));
        assert!(chk_j.get("all_regions").and_then(Json::as_arr).is_some_and(|v| v.len() > 300));

        let _ = std::fs::remove_dir_all(&mk);
    }

    #[test]
    fn enemy_sizes_reports_a_missing_file_then_gates_validates_and_round_trips() {
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let json_ct: (&str, &str) = ("content-type", "application/json");
        let path: &str = "/api/enemies/sizes";
        let dd: PB = tools_dir("enemy-sizes");
        let api: Api = Api::new(false, false).with_data_dir(Some(dd.clone()));
        assert!(!api.longshot_mod_on());

        let missing: Answer = api.answer(&rq("GET", path, &[], ""));
        assert_eq!(missing.status, 200);
        let missing_j: Json = ootrr_core::json::parse(&String::from_utf8(missing.body).unwrap()).unwrap();
        assert_eq!(missing_j.get("found"), Some(&Json::Bool(false)));
        assert_eq!(missing_j.get("path").and_then(Json::as_str), Some(gs::shown(&dd.join("enemy_sizes.json")).as_str()));
        let good: &str = r#"{"kind":"Enemy_Amos","tiers":{"XS":{"scale":0.35},"XL":{"scale":3.333}}}"#;
        assert_eq!(api.answer(&rq("POST", path, &[json_ct, own], good)).status, 404);

        let entry = |actor: &str, scale: &str| format!(r#"{{"actor":"{actor}","scale":{scale},"hp_mult":9.0,"damage_mult":9.0,"speed_mult":9.0,"turn_speed_mult":9.0,"attack_interval_mult":9.0,"sight_mult":9.0,"overrides":{{"color_frame":2,"hp":null,"damage":7,"pins":{{"Speed":1.5}}}}}}"#);
        let sizes: String = format!(
            r#"{{"version":1,"weights":{{"XS":1,"S":2,"M":3,"L":4,"XL":5}},"kinds":{{"Enemy_Amos":{{"XS":{},"S":{},"L":{},"XL":{}}},"Enemy_Keese":{{"L":{},"XL":{}}}}}}}"#,
            entry("Enemy_C_XS_Amos", "0.4"),
            entry("Enemy_C_S_Amos", "0.632"),
            entry("Enemy_C_L_Amos", "1.581"),
            entry("Enemy_C_XL_Amos", "2.5"),
            entry("Enemy_C_L_Keese", "1.581"),
            entry("Enemy_C_XL_Keese", "2.5"),
        );
        std::fs::write(dd.join("enemy_sizes.json"), &sizes).unwrap();
        std::fs::write(dd.join("enemy_kinds.json"), r#"{"Enemy_Amos":{"name":"Armos","body":{"radius":0.85,"height":1.925}},"Enemy_Keese":{"name":"Keese","body":{"radius":0.5,"height":0.4}}}"#).unwrap();

        let get: Answer = api.answer(&rq("GET", path, &[], ""));
        assert_eq!(get.status, 200, "{}", String::from_utf8_lossy(&get.body));
        let loaded: Json = ootrr_core::json::parse(&String::from_utf8(get.body).unwrap()).unwrap();
        assert_eq!(loaded.get("found"), Some(&Json::Bool(true)));
        assert_eq!(loaded.get("weights").and_then(|w| w.get("XL")).and_then(Json::as_i64), Some(5));
        let rows: &[Json] = loaded.get("kinds").and_then(Json::as_arr).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].get("kind").and_then(Json::as_str), Some("Enemy_Amos"));
        assert_eq!(rows[0].get("name").and_then(Json::as_str), Some("Armos"));
        assert_eq!(rows[0].get("body_size").and_then(Json::as_f64), Some(1.925));
        assert_eq!(rows[0].get("hand_tuned"), Some(&Json::Bool(false)));
        assert_eq!(rows[1].get("body_size").and_then(Json::as_f64), Some(1.0));
        assert!(rows[1].get("tiers").and_then(|t| t.get("XS")).is_none());

        assert_eq!(api.answer(&rq("POST", path, &[json_ct], good)).status, 403);
        assert_eq!(api.answer(&rq("POST", path, &[json_ct, ("origin", "https://evil.example")], good)).status, 403);
        assert_eq!(api.answer(&rq("POST", path, &[json_ct, ("origin", "http://127.0.0.1:1")], good)).status, 403);
        assert_eq!(api.answer(&rq("POST", path, &[("content-type", "text/plain"), own], good)).status, 415);
        for bad in [
            r#"{}"#,
            r#"{"kind":"Enemy_Amos","tiers":{}}"#,
            r#"{"kind":"Enemy_Amos","tiers":{"XL":{"scale":20.5}}}"#,
            r#"{"kind":"Enemy_Amos","tiers":{"XS":{"scale":0.01}}}"#,
            r#"{"kind":"Enemy_Amos","tiers":{"XL":{"scale":"big"}}}"#,
            r#"{"kind":"Enemy_Amos","tiers":{"M":{"scale":1.5}}}"#,
        ] {
            assert_eq!(api.answer(&rq("POST", path, &[json_ct, own], bad)).status, 400, "{bad}");
        }
        assert_eq!(api.answer(&rq("POST", path, &[json_ct, own], r#"{"kind":"Enemy_Nope","tiers":{"L":{"scale":1.5}}}"#)).status, 404);
        assert_eq!(std::fs::read_to_string(dd.join("enemy_sizes.json")).unwrap(), sizes);

        let post: Answer = api.answer(&rq("POST", path, &[json_ct, own], good));
        assert_eq!(post.status, 200, "{}", String::from_utf8_lossy(&post.body));
        let saved: Json = ootrr_core::json::parse(&String::from_utf8(post.body).unwrap()).unwrap();
        assert_eq!(saved.get("ok"), Some(&Json::Bool(true)));
        assert!(!dd.join("enemy_sizes.json.tmp").exists());
        let disk: String = std::fs::read_to_string(dd.join("enemy_sizes.json")).unwrap();
        assert!(disk.starts_with("{\n  \"version\": 1,\n  \"weights\": {\n    \"XS\": 1,") && disk.ends_with("}\n"), "{disk}");

        let again: Answer = api.answer(&rq("GET", path, &[], ""));
        let reloaded: Json = ootrr_core::json::parse(&String::from_utf8(again.body).unwrap()).unwrap();
        assert_eq!(reloaded.get("weights"), loaded.get("weights"));
        let amos: &Json = &reloaded.get("kinds").and_then(Json::as_arr).unwrap()[0];
        assert_eq!(saved.get("kind"), Some(amos));
        assert_eq!(amos.get("hand_tuned"), Some(&Json::Bool(true)));
        let tiers: &Json = amos.get("tiers").unwrap();
        let old_tiers: &Json = rows[0].get("tiers").unwrap();
        let want: [(&str, f64, [f64; 6]); 2] = [("XS", 0.35, [0.35, 0.533, 1.604, 1.604, 0.623, 0.73]), ("XL", 3.333, [3.333, 2.059, 0.582, 0.582, 1.719, 1.435])];
        for (t, scale, mults) in want {
            let e: &Json = tiers.get(t).unwrap();
            assert_eq!(e.get("scale").and_then(Json::as_f64), Some(scale));
            for (k, m) in ["hp_mult", "damage_mult", "speed_mult", "turn_speed_mult", "attack_interval_mult", "sight_mult"].iter().zip(mults) {
                assert_eq!(e.get(k).and_then(Json::as_f64), Some(m), "{t} {k}");
            }
            assert_eq!(e.get("hand_tuned"), Some(&Json::Bool(true)));
            assert_eq!(e.get("actor"), old_tiers.get(t).and_then(|o| o.get("actor")));
            assert_eq!(e.get("overrides"), old_tiers.get(t).and_then(|o| o.get("overrides")));
            assert_eq!(e.get("overrides").and_then(|o| o.get("pins")).and_then(|p| p.get("Speed")).and_then(Json::as_f64), Some(1.5));
        }
        assert_eq!(tiers.get("S"), old_tiers.get("S"));
        assert_eq!(tiers.get("L"), old_tiers.get("L"));
        assert_eq!(reloaded.get("kinds").and_then(Json::as_arr).unwrap()[1], rows[1]);
        let _ = std::fs::remove_dir_all(&dd);
    }

    #[test]
    fn enemy_sizes_never_reads_the_modkit_copy() {
        let base: PB = std::env::temp_dir().join(format!("ootrr-enemy-sizes-source-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mk: PB = base.join("modkit");
        let repo: PB = base.join("repos").join("ootrr");
        std::fs::create_dir_all(mk.join("data")).unwrap();
        std::fs::create_dir_all(repo.join("data")).unwrap();
        std::fs::write(mk.join("data").join("enemy-tables-source.json"), r#"{"worktree": "repos/ootrr"}"#).unwrap();
        std::fs::write(mk.join("data").join("enemy_sizes.json"), r#"{"version":1,"weights":{},"kinds":{"Enemy_Stale":{}}}"#).unwrap();
        std::fs::write(repo.join("data").join("enemy_placements.json"), "[]").unwrap();
        let api: Api = Api::new(false, false).with_longshot_mod(Some(mk.clone()));
        let res: Answer = api.answer(&rq("GET", "/api/enemies/sizes", &[], ""));
        assert_eq!(res.status, 200);
        let j: Json = ootrr_core::json::parse(&String::from_utf8(res.body).unwrap()).unwrap();
        assert_eq!(j.get("found"), Some(&Json::Bool(false)));
        assert_eq!(j.get("path").and_then(Json::as_str), Some(gs::shown(&repo.join("data").join("enemy_sizes.json")).as_str()));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn enemy_sizes_skips_the_modkit_copy_when_modkit_data_holds_gates() {
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let json_ct: (&str, &str) = ("content-type", "application/json");
        let path: &str = "/api/enemies/sizes";
        let base: PB = std::env::temp_dir().join(format!("ootrr-enemy-sizes-gates-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mk: PB = base.join("modkit");
        let repo: PB = base.join("repos").join("ootrr");
        std::fs::create_dir_all(mk.join("data")).unwrap();
        std::fs::create_dir_all(repo.join("data")).unwrap();
        let stale: &str = r#"{"version":1,"weights":{},"kinds":{"Enemy_Amos":{},"Enemy_Stale":{}}}"#;
        std::fs::write(mk.join("data").join("enemy-tables-source.json"), r#"{"worktree": "repos/ootrr"}"#).unwrap();
        std::fs::write(mk.join("data").join("gates.json"), "{}").unwrap();
        std::fs::write(mk.join("data").join("enemy_placements.json"), "[]").unwrap();
        std::fs::write(mk.join("data").join("enemy_sizes.json"), stale).unwrap();
        std::fs::write(repo.join("data").join("enemy_placements.json"), "[]").unwrap();
        let repo_file: PB = repo.join("data").join("enemy_sizes.json");
        let repo_shown: String = gs::shown(&repo_file);
        let good: &str = r#"{"kind":"Enemy_Amos","tiers":{"L":{"scale":1.5}}}"#;
        let parsed = |a: Answer| ootrr_core::json::parse(&String::from_utf8(a.body).unwrap()).unwrap();
        let mk_copy = || std::fs::read_to_string(mk.join("data").join("enemy_sizes.json")).unwrap();

        let api: Api = Api::new(false, false).with_longshot_mod(Some(mk.clone()));
        assert_eq!(api.tables_data_dir(), Some(mk.join("data")));
        assert_eq!(api.sizes_dir(), Some(repo.join("data")));
        let missing: Json = parsed(api.answer(&rq("GET", path, &[], "")));
        assert_eq!(missing.get("found"), Some(&Json::Bool(false)));
        assert_eq!(missing.get("path").and_then(Json::as_str), Some(repo_shown.as_str()));
        assert_eq!(api.answer(&rq("POST", path, &[json_ct, own], good)).status, 404);
        assert_eq!(mk_copy(), stale);

        std::fs::write(&repo_file, r#"{"version":1,"weights":{},"kinds":{"Enemy_Amos":{}}}"#).unwrap();
        let got: Json = parsed(api.answer(&rq("GET", path, &[], "")));
        assert_eq!(got.get("found"), Some(&Json::Bool(true)));
        assert_eq!(got.get("path").and_then(Json::as_str), Some(repo_shown.as_str()));
        assert_eq!(got.get("kinds").and_then(Json::as_arr).map(<[Json]>::len), Some(1));
        let post: Answer = api.answer(&rq("POST", path, &[json_ct, own], good));
        assert_eq!(post.status, 200, "{}", String::from_utf8_lossy(&post.body));
        assert_eq!(parsed(post).get("path").and_then(Json::as_str), Some(repo_shown.as_str()));
        assert_eq!(mk_copy(), stale);
        assert!(!mk.join("data").join("enemy_sizes.json.tmp").exists());
        assert!(std::fs::read_to_string(&repo_file).unwrap().contains("\"hand_tuned\": true"));

        let aimed: Api = Api::new(false, false).with_longshot_mod(Some(mk.clone())).with_data_dir(Some(mk.join("data")));
        assert_eq!(aimed.sizes_dir(), Some(repo.join("data")));
        assert_eq!(aimed.answer(&rq("POST", path, &[json_ct, own], good)).status, 200);
        assert_eq!(mk_copy(), stale);

        std::fs::remove_file(mk.join("data").join("enemy-tables-source.json")).unwrap();
        assert!(aimed.sizes_dir().is_none_or(|d| !same_dir(&d, &mk.join("data"))));
        let lone: Answer = aimed.answer(&rq("POST", path, &[json_ct, own], r#"{"kind":"Enemy_Stale","tiers":{"L":{"scale":1.5}}}"#));
        assert_ne!(lone.status, 200);
        assert_eq!(mk_copy(), stale);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn enemies_difficulty_enforces_gates_validates_and_round_trips() {
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let json_ct: (&str, &str) = ("content-type", "application/json");
        let kinds_orig: &str = concat!(
            "{\n",
            " \"Enemy_Amos\": {\n",
            "  \"name\": \"Armos\",\n",
            "  \"rank\": 4,\n",
            "  \"source\": \"vanilla\",\n",
            "  \"anchors\": [\"floor\"],\n",
            "  \"max_per_room\": 20,\n",
            "  \"can_be_placed\": true,\n",
            "  \"notes\": {\n",
            "   \"basis\": \"seen\",\n",
            "   \"local\": {\"hp\": 1}\n",
            "  }\n",
            " },\n",
            " \"Enemy_Keese\": {\n",
            "  \"name\": \"Keese\",\n",
            "  \"rank\": 1,\n",
            "  \"source\": \"vanilla\",\n",
            "  \"anchors\": [\"air\"],\n",
            "  \"max_per_room\": 20,\n",
            "  \"can_be_placed\": true,\n",
            "  \"notes\": {\"keep\": true}\n",
            " }\n",
            "}\n",
        );
        let places_orig: &str = r#"[{"id":"p1","source":"vanilla","scope":"enemy","kind":"Enemy_Amos","can_be_swapped":true},{"id":"p2","source":"vanilla","scope":"enemy","kind":"Enemy_Keese","can_be_swapped":false,"cannot_be_swapped_reason":"untested"}]"#;

        let empty_dd: PB = tools_dir("enemies-difficulty-empty");
        let empty_api: Api = Api::new(false, false).with_data_dir(Some(empty_dd.clone()));
        assert_eq!(empty_api.answer(&rq("GET", "/api/enemies/difficulty", &[], "")).status, 422);
        let _ = std::fs::remove_dir_all(&empty_dd);

        let dd: PB = tools_dir("enemies-difficulty-data");
        std::fs::write(dd.join("enemy_kinds.json"), kinds_orig).unwrap();
        std::fs::write(dd.join("enemy_placements.json"), places_orig).unwrap();
        let data_api: Api = Api::new(false, false).with_data_dir(Some(dd.clone()));
        assert!(!data_api.longshot_mod_on());
        assert_eq!(data_api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct], "{}")).status, 403);
        assert_eq!(data_api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct, ("origin", "https://evil.example")], "{}")).status, 403);
        assert_eq!(data_api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct, ("origin", "http://127.0.0.1:1")], "{}")).status, 403);
        assert_eq!(data_api.answer(&rq("POST", "/api/enemies/difficulty", &[("content-type", "text/plain"), own], "{}")).status, 415);

        let dd_get: Answer = data_api.answer(&rq("GET", "/api/enemies/difficulty", &[], ""));
        assert_eq!(dd_get.status, 200);
        let dd_loaded: Json = ootrr_core::json::parse(&String::from_utf8(dd_get.body).unwrap()).unwrap();
        assert_eq!(dd_loaded.get("can_export"), Some(&Json::Bool(false)));
        assert_eq!(dd_loaded.get("data_source").and_then(Json::as_str), Some("data_dir"));
        let dd_in_goal: &Json = dd_loaded.get("vanilla").and_then(|v| v.get("in_goal")).unwrap();
        assert_eq!(dd_in_goal.get("spots").and_then(Json::as_i64), Some(2));
        assert_eq!(dd_in_goal.get("total").and_then(Json::as_i64), Some(5));
        let mut dd_weights: Json = dd_loaded.get("weights").unwrap().clone();
        let mut dd_ve: Json = dd_weights.get("very_easy").unwrap().clone();
        dd_ve.put("1", Json::Int(39));
        dd_weights.put("very_easy", dd_ve);
        let dd_save_body: String = Json::obj()
            .with("weights", dd_weights)
            .with("ranks", Json::obj().with("Enemy_Amos", Json::Int(6)).with("Enemy_Keese", Json::Int(1)))
            .to_string();
        let dd_post: Answer = data_api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct, own], &dd_save_body));
        assert_eq!(dd_post.status, 200, "{}", String::from_utf8_lossy(&dd_post.body));
        let dd_saved: Json = ootrr_core::json::parse(&String::from_utf8(dd_post.body).unwrap()).unwrap();
        assert_eq!(dd_saved.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(dd_saved.get("updated_ranks"), Some(&Json::obj().with("Enemy_Amos", Json::Int(6))));
        let dd_reloaded_res: Answer = data_api.answer(&rq("GET", "/api/enemies/difficulty", &[], ""));
        assert_eq!(dd_reloaded_res.status, 200);
        let dd_reloaded: Json = ootrr_core::json::parse(&String::from_utf8(dd_reloaded_res.body).unwrap()).unwrap();
        assert_eq!(dd_reloaded.get("can_export"), Some(&Json::Bool(false)));
        assert_eq!(dd_reloaded.get("data_source").and_then(Json::as_str), Some("data_dir"));
        assert_eq!(dd_reloaded.get("weights").and_then(|w| w.get("very_easy")).and_then(|r| r.get("1")).and_then(Json::as_i64), Some(39));
        assert_eq!(dd_reloaded.get("vanilla").and_then(|v| v.get("in_goal")).and_then(|g| g.get("total")).and_then(Json::as_i64), Some(7));
        assert!(!dd.join("data").exists());
        let dd_kinds_disk: String = std::fs::read_to_string(dd.join("enemy_kinds.json")).unwrap();
        assert!(dd_kinds_disk.contains("\"local\": {\"hp\": 1}"));
        assert!(dd_kinds_disk.contains("\"rank\": 6,"));

        let mk: PB = tools_dir("enemies-difficulty");
        std::fs::create_dir_all(mk.join("data")).unwrap();
        std::fs::write(mk.join("data").join("enemy_kinds.json"), kinds_orig).unwrap();
        std::fs::write(mk.join("data").join("enemy_placements.json"), places_orig).unwrap();

        let api: Api = Api::new(false, false).with_longshot_mod(Some(mk.clone())).with_data_dir(Some(dd.clone()));
        assert_eq!(api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct], "{}")).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct, ("origin", "https://evil.example")], "{}")).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct, ("origin", "http://127.0.0.1:1")], "{}")).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/enemies/difficulty", &[("content-type", "text/plain"), own], "{}")).status, 415);

        let get_res: Answer = api.answer(&rq("GET", "/api/enemies/difficulty", &[], ""));
        assert_eq!(get_res.status, 200);
        let loaded: Json = ootrr_core::json::parse(&String::from_utf8(get_res.body).unwrap()).unwrap();
        assert_eq!(loaded.get("can_export"), Some(&Json::Bool(true)));
        assert_eq!(loaded.get("data_source").and_then(Json::as_str), Some("modkit"));
        let in_goal: &Json = loaded.get("vanilla").and_then(|v| v.get("in_goal")).unwrap();
        assert_eq!(in_goal.get("spots").and_then(Json::as_i64), Some(2));
        assert_eq!(in_goal.get("total").and_then(Json::as_i64), Some(5));
        let mut weights: Json = loaded.get("weights").unwrap().clone();

        assert_eq!(api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct, own], "{}")).status, 400);
        let mut bad_rank_w: Json = weights.clone();
        let mut row: Json = bad_rank_w.get("very_easy").unwrap().clone();
        row.put("1", Json::Int(-5));
        bad_rank_w.put("very_easy", row);
        let bad_w_body: String = Json::obj().with("weights", bad_rank_w).to_string();
        assert_eq!(api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct, own], &bad_w_body)).status, 400);

        let bad_r_body: String = Json::obj().with("weights", weights.clone()).with("ranks", Json::obj().with("Enemy_Amos", Json::Int(11))).to_string();
        assert_eq!(api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct, own], &bad_r_body)).status, 400);

        let mut ve: Json = weights.get("very_easy").unwrap().clone();
        ve.put("1", Json::Int(42));
        weights.put("very_easy", ve);
        let save_body: String = Json::obj()
            .with("weights", weights.clone())
            .with("ranks", Json::obj().with("Enemy_Amos", Json::Int(7)).with("Enemy_Keese", Json::Int(1)))
            .to_string();
        let post_res: Answer = api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct, own], &save_body));
        assert_eq!(post_res.status, 200, "{}", String::from_utf8_lossy(&post_res.body));
        let saved: Json = ootrr_core::json::parse(&String::from_utf8(post_res.body).unwrap()).unwrap();
        assert_eq!(saved.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(saved.get("updated_ranks"), Some(&Json::obj().with("Enemy_Amos", Json::Int(7))));

        let reloaded_res: Answer = api.answer(&rq("GET", "/api/enemies/difficulty", &[], ""));
        assert_eq!(reloaded_res.status, 200);
        let reloaded: Json = ootrr_core::json::parse(&String::from_utf8(reloaded_res.body).unwrap()).unwrap();
        assert_eq!(reloaded.get("can_export"), Some(&Json::Bool(true)));
        assert_eq!(reloaded.get("data_source").and_then(Json::as_str), Some("modkit"));
        assert_eq!(reloaded.get("weights").and_then(|w| w.get("very_easy")).and_then(|r| r.get("1")).and_then(Json::as_i64), Some(42));
        assert_eq!(reloaded.get("vanilla").and_then(|v| v.get("in_goal")).and_then(|g| g.get("total")).and_then(Json::as_i64), Some(8));

        let kinds_disk: String = std::fs::read_to_string(mk.join("data").join("enemy_kinds.json")).unwrap();
        assert!(kinds_disk.contains("\"local\": {\"hp\": 1}"));
        assert!(kinds_disk.contains("\"notes\": {\"keep\": true}"));
        assert!(kinds_disk.contains("\"rank\": 7,"));
        let _ = std::fs::remove_dir_all(&dd);
        let _ = std::fs::remove_dir_all(&mk);
    }

    #[test]
    fn score_weights_routes_work_without_longshot_mod_and_enforce_origin_and_validation() {
        if std::env::var_os(crate::scores::WEIGHTS_ENV).filter(|v| !v.is_empty()).is_some() {
            return;
        }
        struct CleanDir(PB);
        impl Drop for CleanDir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let dd: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-scores-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dd);
        std::fs::create_dir_all(&dd).unwrap();
        let _guard: CleanDir = CleanDir(dd.clone());

        let api: Api = Api::new(false, false).with_data_dir(Some(dd.clone()));
        assert!(!api.longshot_mod_on());
        let weights_file: PB = dd.join(crate::scores::WEIGHTS_FILE);
        let expected_path: String = crate::gs::shown(&weights_file);

        let missing_res: Answer = api.answer(&rq("GET", "/api/score-weights", &[], ""));
        assert_eq!(missing_res.status, 200);
        let missing_j: Json = ootrr_core::json::parse(&String::from_utf8(missing_res.body).unwrap()).unwrap();
        assert_eq!(missing_j.get("found"), Some(&Json::Bool(false)));
        assert_eq!(missing_j.get("weights_path").and_then(Json::as_str), Some(expected_path.as_str()));
        assert_eq!(missing_j.get("version"), Some(&Json::Int(1)));
        assert_eq!(missing_j.get("settings_count"), Some(&Json::Int(0)));
        assert!(missing_j.get("catalog").and_then(Json::as_arr).is_some_and(|a| !a.is_empty()));

        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let json_ct: (&str, &str) = ("content-type", "application/json");
        assert_eq!(api.answer(&rq("POST", "/api/score-weights", &[json_ct], "{}")).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/score-weights", &[json_ct, ("origin", "https://evil.example")], "{}")).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/score-weights", &[json_ct, ("origin", "http://127.0.0.1:1")], "{}")).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/score-weights", &[("content-type", "text/plain"), own], "{}")).status, 415);

        for bad in [
            "{bad",
            "[]",
            "{}",
            r#"{"version":2,"settings":{}}"#,
            r#"{"version":1,"settings":{"open_forest":{"category":"bogus","options":{}}}}"#,
            r#"{"version":1,"settings":{"enemy_health":{"category":"heat","knots":[{"value":100,"entropy":0,"heat":0},{"value":100,"entropy":0,"heat":5}]}}}"#,
            r#"{"version":1,"settings":{"no_heart_drops":{"category":"heat","options":{"true":{"entropy":1.5,"heat":3}}}}}"#,
        ] {
            assert_eq!(api.answer(&rq("POST", "/api/score-weights", &[json_ct, own], bad)).status, 400, "{bad}");
        }
        assert!(!weights_file.exists());

        let seeded: &str = "{\n  \"version\": 1,\n  \"settings\": {\n    \"no_heart_drops\": {\n      \"category\": \"heat\",\n      \"options\": {\n        \"false\": {\n          \"entropy\": 0,\n          \"heat\": 0\n        },\n        \"true\": {\n          \"entropy\": 0,\n          \"heat\": 3\n        }\n      }\n    }\n  }\n}\n";
        std::fs::write(&weights_file, seeded).unwrap();
        let found_res: Answer = api.answer(&rq("GET", "/api/score-weights", &[], ""));
        assert_eq!(found_res.status, 200);
        let found_j: Json = ootrr_core::json::parse(&String::from_utf8(found_res.body).unwrap()).unwrap();
        assert_eq!(found_j.get("found"), Some(&Json::Bool(true)));
        assert_eq!(found_j.get("weights_path").and_then(Json::as_str), Some(expected_path.as_str()));
        assert_eq!(found_j.get("error"), Some(&Json::Null));
        assert_eq!(found_j.get("settings_count"), Some(&Json::Int(1)));
        assert_eq!(
            found_j
                .get("weights")
                .and_then(|w| w.get("settings"))
                .and_then(|s| s.get("no_heart_drops"))
                .and_then(|e| e.get("options"))
                .and_then(|o| o.get("true"))
                .and_then(|d| d.get("heat")),
            Some(&Json::Int(3))
        );

        let update_body: &str = r#"{"version":1,"settings":{"no_heart_drops":{"category":"heat","options":{"false":{"entropy":0,"heat":0},"true":{"entropy":0,"heat":7}}},"enemy_health":{"category":"heat","knots":[{"value":100,"entropy":0,"heat":0},{"value":500,"entropy":0,"heat":12}]}}}"#;
        let post_res: Answer = api.answer(&rq("POST", "/api/score-weights", &[json_ct, own], update_body));
        assert_eq!(post_res.status, 200, "{}", String::from_utf8_lossy(&post_res.body));
        let post_j: Json = ootrr_core::json::parse(&String::from_utf8(post_res.body).unwrap()).unwrap();
        assert_eq!(post_j.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(post_j.get("weights_path").and_then(Json::as_str), Some(expected_path.as_str()));
        assert_eq!(post_j.get("settings_count"), Some(&Json::Int(2)));
        assert_eq!(
            post_j.get("summary").and_then(|s| s.get("max_heat")).and_then(|m| m.get("heat")),
            Some(&Json::Int(19))
        );

        assert!(!weights_file.with_extension("json.tmp").exists());
        let disk_text: String = std::fs::read_to_string(&weights_file).unwrap();
        assert!(!disk_text.contains("\r\n"));
        assert!(disk_text.ends_with('\n'));
        let disk_j: Json = ootrr_core::json::parse(&disk_text).unwrap();
        assert_eq!(
            disk_j
                .get("settings")
                .and_then(|s| s.get("no_heart_drops"))
                .and_then(|e| e.get("options"))
                .and_then(|o| o.get("true"))
                .and_then(|d| d.get("heat")),
            Some(&Json::Int(7))
        );

        let reloaded_res: Answer = api.answer(&rq("GET", "/api/score-weights", &[], ""));
        assert_eq!(reloaded_res.status, 200);
        let reloaded_j: Json = ootrr_core::json::parse(&String::from_utf8(reloaded_res.body).unwrap()).unwrap();
        assert_eq!(reloaded_j.get("found"), Some(&Json::Bool(true)));
        assert_eq!(reloaded_j.get("settings_count"), Some(&Json::Int(2)));
        assert_eq!(
            reloaded_j
                .get("weights")
                .and_then(|w| w.get("settings"))
                .and_then(|s| s.get("no_heart_drops"))
                .and_then(|e| e.get("options"))
                .and_then(|o| o.get("true"))
                .and_then(|d| d.get("heat")),
            Some(&Json::Int(7))
        );
    }

    #[test]
    fn live_select_enforces_origin_updates_target_pid_and_resets_control_pid() {
        let a: Api = Api::new(true, true);
        let own: &str = "http://127.0.0.1:47822";
        let ct: (&str, &str) = ("content-type", "application/json");
        assert_eq!(a.answer(&rq("POST", "/api/live/select", &[ct], "{\"pid\":42}")).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/live/select", &[ct, ("origin", "https://evil.example")], "{\"pid\":42}")).status, 403);
        assert_eq!(a.answer(&rq("OPTIONS", "/api/live/select", &[("origin", "https://evil.example")], "")).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/live/select", &[ct, ("origin", own)], "{\"pid\":0}")).status, 400);
        assert_eq!(a.answer(&rq("POST", "/api/live/select", &[ct, ("origin", own)], "{\"pid\":\"bad\"}")).status, 400);

        *lock(&a.control_pid) = Some(55);
        let set_res: Answer = a.answer(&rq("POST", "/api/live/select", &[ct, ("origin", own)], "{\"pid\":99}"));
        assert_eq!((set_res.status, set_res.open), (200, false));
        let set_j: Json = ootrr_core::json::parse(&String::from_utf8(set_res.body).unwrap()).unwrap();
        assert_eq!(set_j.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(set_j.get("target_pid"), Some(&Json::Int(99)));
        assert_eq!(a.live().unwrap().target_pid(), Some(99));
        assert_eq!(*lock(&a.control_pid), None);

        *lock(&a.control_pid) = Some(99);
        let same_res: Answer = a.answer(&rq("POST", "/api/live/select", &[ct, ("origin", own)], "{\"pid\":99}"));
        assert_eq!(same_res.status, 200);
        assert_eq!(*lock(&a.control_pid), Some(99));

        let clr_res: Answer = a.answer(&rq("POST", "/api/live/select", &[ct, ("origin", own)], "{\"pid\":null}"));
        assert_eq!(clr_res.status, 200);
        let clr_j: Json = ootrr_core::json::parse(&String::from_utf8(clr_res.body).unwrap()).unwrap();
        assert_eq!(clr_j.get("target_pid"), Some(&Json::Null));
        assert_eq!(a.live().unwrap().target_pid(), None);
        assert_eq!(*lock(&a.control_pid), None);

        let no_look: Api = Api::new(false, false);
        assert_eq!(no_look.answer(&rq("POST", "/api/live/select", &[ct, ("origin", own)], "{\"pid\":12}")).status, 409);
    }

    #[test]
    fn live_games_enforces_same_origin_and_respects_look_flag() {
        let a: Api = Api::new(true, true);
        let own: &str = "http://127.0.0.1:47822";
        assert_eq!(a.answer(&rq("GET", "/api/live/games", &[("origin", "https://evil.example")], "")).status, 403);
        assert_eq!(a.answer(&rq("OPTIONS", "/api/live/games", &[("origin", "https://evil.example")], "")).status, 403);

        let off: Api = Api::new(false, false);
        let r_off: Answer = off.answer(&rq("GET", "/api/live/games", &[("origin", own)], ""));
        assert_eq!((r_off.status, r_off.open), (200, false));
        let j_off: Json = ootrr_core::json::parse(&String::from_utf8(r_off.body).unwrap()).unwrap();
        assert_eq!(j_off.get("live"), Some(&Json::Bool(false)));
        assert_eq!(j_off.get("games").and_then(Json::as_arr).map(<[Json]>::len), Some(0));

        let r_on: Answer = a.answer(&rq("GET", "/api/live/games", &[("origin", own)], ""));
        assert_eq!((r_on.status, r_on.open), (200, false));
        let j_on: Json = ootrr_core::json::parse(&String::from_utf8(r_on.body).unwrap()).unwrap();
        assert!(j_on.get("games").and_then(Json::as_arr).is_some());
        assert_eq!(j_on.get("target_pid"), Some(&Json::Null));
    }

    #[test]
    fn editor_rename_area_and_uncovered_endpoints_enforce_guards_and_round_trip() {
        let root: PB = std::env::temp_dir().join(format!("ootrr-api-ed-imp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data: PB = root.join("data");
        let game: PB = root.join("game");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(game.join("Pack")).unwrap();
        std::fs::create_dir_all(game.join("Banc").join("TestArea")).unwrap();
        std::fs::create_dir_all(game.join("Phive").join("StaticCompoundBody").join("TestArea")).unwrap();
        std::fs::write(
            game.join("Phive").join("StaticCompoundBody").join("TestArea").join("TestArea_Child.Nin_Ounce_NVN2.bphsc.zs"),
            b"",
        )
        .unwrap();

        let actors: Vec<ootrr_core::byml::Node> = vec![
            ootrr_core::byml::Node::Map(vec![
                ("Gyaml".into(), ootrr_core::byml::Node::Str("Obj_Pot_A_01".into())),
                ("Hash".into(), ootrr_core::byml::Node::U64(9001)),
                (
                    "Translate".into(),
                    ootrr_core::byml::Node::Arr(vec![
                        ootrr_core::byml::Node::F32(1.0),
                        ootrr_core::byml::Node::F32(2.0),
                        ootrr_core::byml::Node::F32(3.0),
                    ]),
                ),
            ]),
            ootrr_core::byml::Node::Map(vec![
                ("Gyaml".into(), ootrr_core::byml::Node::Str("Obj_Plant_Grass_A_04".into())),
                ("Hash".into(), ootrr_core::byml::Node::U64(9002)),
                (
                    "Translate".into(),
                    ootrr_core::byml::Node::Arr(vec![
                        ootrr_core::byml::Node::F32(4.0),
                        ootrr_core::byml::Node::F32(2.0),
                        ootrr_core::byml::Node::F32(3.0),
                    ]),
                ),
            ]),
        ];
        let byml_dyn: ootrr_core::byml::Byml = ootrr_core::byml::Byml {
            root: ootrr_core::byml::Node::Map(vec![("Actors".into(), ootrr_core::byml::Node::Arr(actors))]),
            version: 7,
            big: false,
        };
        let byml_stat: ootrr_core::byml::Byml = ootrr_core::byml::Byml {
            root: ootrr_core::byml::Node::Map(vec![("Actors".into(), ootrr_core::byml::Node::Arr(Vec::new()))]),
            version: 7,
            big: false,
        };
        std::fs::write(
            game.join("Banc").join("TestArea").join("TestArea_Child_Dynamic.bcett.byml.zs"),
            ootrr_core::zs::compress_raw(&byml_dyn.write().unwrap(), None).unwrap(),
        )
        .unwrap();
        std::fs::write(
            game.join("Banc").join("TestArea").join("TestArea_Child_Static.bcett.byml.zs"),
            ootrr_core::zs::compress_raw(&byml_stat.write().unwrap(), None).unwrap(),
        )
        .unwrap();

        std::fs::write(
            data.join("locations.json"),
            "{\"format\":1,\"locations\":[{\"name\":\"ZR Chest\",\"area\":\"Zoras River\",\"kind\":\"chest\",\"refs\":[]}]}\n",
        )
        .unwrap();
        std::fs::write(
            data.join("pots_catalog.json"),
            "{\"format\":1,\"retire\":[],\"locations\":[{\"name\":\"ZR Pot\",\"area\":\"Zoras River\",\"kind\":\"pot\",\"refs\":[]}]}\n",
        )
        .unwrap();

        let api: Api = Api::new(false, false).with_data_dir(Some(data.clone()));
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let ct: (&str, &str) = ("content-type", "application/json");

        assert_eq!(api.answer(&rq("POST", "/api/editor/rename-area", &[ct], r#"{"from":"Zoras River","to":"Zora's River"}"#)).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/editor/rename-area", &[ct, ("origin", "https://evil.example")], r#"{"from":"Zoras River","to":"Zora's River"}"#)).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/editor/rename-area", &[own, ("content-type", "text/plain")], r#"{"from":"Zoras River","to":"Zora's River"}"#)).status, 415);
        assert_eq!(api.answer(&rq("POST", "/api/editor/rename-area", &[own, ct], r#"{"from":"Zoras River","to":"Zoras River"}"#)).status, 400);
        assert_eq!(api.answer(&rq("POST", "/api/editor/rename-area", &[own, ct], r#"{"from":""}"#)).status, 400);

        let ok_rename: Answer = api.answer(&rq("POST", "/api/editor/rename-area", &[own, ct], r#"{"from":"Zoras River","to":"Zora's River"}"#));
        assert_eq!(ok_rename.status, 200);
        let rj: Json = ootrr_core::json::parse(&String::from_utf8(ok_rename.body).unwrap()).unwrap();
        assert_eq!(rj.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(rj.get("updated"), Some(&Json::Int(2)));

        assert_eq!(api.answer(&rq("GET", "/api/editor/uncovered", &[], "")).status, 400);
        let mut bad_map: Req = rq("GET", "/api/editor/uncovered", &[], "");
        bad_map.query = vec![("map".into(), "../bad".into())];
        assert_eq!(api.answer(&bad_map).status, 400);

        let mut no_game: Req = rq("GET", "/api/editor/uncovered", &[], "");
        no_game.query = vec![("map".into(), "TestArea_Child".into())];
        assert_eq!(api.answer(&no_game).status, 409);

        *lock(&api.shown) = Some(Shown {
            name: "test".into(),
            game: Some(game.clone()),
            lib: Library {
                fs: crate::files::tests::folder(&game),
                defs: vec![crate::maps::Def {
                    base: "TestArea_Child".into(),
                    area: "TestArea".into(),
                    body: "TestArea_Child".into(),
                    tiles: std::collections::BTreeSet::new(),
                    variant: false,
                }],
                mods: Vec::new(),
                actors: crate::actors::Actors::default(),
            },
            flags: None,
        });
        let u1: Answer = api.answer(&no_game);
        assert_eq!(u1.status, 200);
        let uj1: Json = ootrr_core::json::parse(&String::from_utf8(u1.body).unwrap()).unwrap();
        let items1: &[Json] = uj1.get("items").and_then(Json::as_arr).unwrap();
        assert_eq!(items1.len(), 1);
        assert_eq!(items1[0].get("hash").and_then(Json::as_str), Some("9001"));

        let mut with_sc: Req = rq("GET", "/api/editor/uncovered", &[], "");
        with_sc.query = vec![("map".into(), "TestArea_Child".into()), ("include_scenery".into(), "1".into())];
        let u2: Answer = api.answer(&with_sc);
        assert_eq!(u2.status, 200);
        let uj2: Json = ootrr_core::json::parse(&String::from_utf8(u2.body).unwrap()).unwrap();
        assert_eq!(uj2.get("items").and_then(Json::as_arr).unwrap().len(), 2);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn editor_game_enforces_origin_tools_and_input_validation() {
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let ct: (&str, &str) = ("content-type", "application/json");
        let d: PB = tools_dir("editor-game-guards");
        let no_mod: Api = Api::new(true, true);
        assert_eq!(no_mod.answer(&rq("POST", "/api/editor/game", &[ct, own], r#"{"op":"status"}"#)).status, 404);

        let a: Api = Api::new(true, true).with_longshot_mod(Some(d.clone()));
        assert_eq!(a.answer(&rq("POST", "/api/editor/game", &[ct], r#"{"op":"status"}"#)).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/editor/game", &[ct, ("origin", "https://evil.example")], r#"{"op":"status"}"#)).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/editor/game", &[("content-type", "text/plain"), own], r#"{"op":"status"}"#)).status, 415);

        let no_look: Api = Api::new(false, false).with_longshot_mod(Some(d.clone()));
        assert_eq!(no_look.answer(&rq("POST", "/api/editor/game", &[ct, own], r#"{"op":"status"}"#)).status, 409);

        let bare_dir: PB = std::env::temp_dir().join(format!("ootrr-editor-bare-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&bare_dir);
        let no_tools: Api = Api::new(true, true).with_longshot_mod(Some(bare_dir.clone()));
        assert_eq!(no_tools.answer(&rq("POST", "/api/editor/game", &[ct, own], r#"{"op":"status"}"#)).status, 409);
        let _ = std::fs::remove_dir_all(&bare_dir);

        let ls4: PB = crate::warp::ls4ctl_of(&d);
        std::fs::create_dir_all(ls4.parent().unwrap()).unwrap();
        std::fs::write(&ls4, "").unwrap();
        assert_eq!(a.answer(&rq("POST", "/api/editor/game", &[ct, own], r#"{"op":"bogus"}"#)).status, 400);
        assert_eq!(a.answer(&rq("POST", "/api/editor/game", &[ct, own], r#"{"op":"on","mode":"invalid"}"#)).status, 400);
        assert_eq!(a.answer(&rq("POST", "/api/editor/game", &[ct, own], r#"{"op":"set","mode":"actor","spots":[{"kind":"gs","actor":"../bad","pos":[1,2,3]}]}"#)).status, 400);

        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn explicit_data_dir_overrides_enemy_source_and_normalizes_worktree_root() {
        let base: PB = std::env::temp_dir().join(format!("ootrr-data-path-override-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mk: PB = base.join("modkit");
        let default_repo: PB = base.join("repos").join("ootrr");
        let wt_repo: PB = base.join("wt_repo");
        std::fs::create_dir_all(mk.join("data")).unwrap();
        std::fs::create_dir_all(default_repo.join("data")).unwrap();
        std::fs::create_dir_all(wt_repo.join("data")).unwrap();
        std::fs::write(default_repo.join("data").join("enemy_placements.json"), "[]").unwrap();
        std::fs::write(wt_repo.join("data").join("enemy_placements.json"), "[]").unwrap();
        std::fs::write(
            mk.join("data").join("enemy-tables-source.json"),
            r#"{"worktree": "repos/ootrr"}"#,
        )
        .unwrap();

        let v_root: Json = validate_path_field("data_dir", wt_repo.to_str().unwrap(), "", "");
        assert_eq!(v_root.get("ok"), Some(&Json::Bool(true)), "{v_root}");

        let api_default: Api = Api::new(false, false).with_longshot_mod(Some(mk.clone()));
        assert_eq!(api_default.tables_data_dir(), Some(default_repo.join("data")));
        assert_eq!(api_default.difficulty_dir(), Some((default_repo.join("data"), false, "repo")));

        let api_override: Api = Api::new(false, false)
            .with_longshot_mod(Some(mk.clone()))
            .with_data_dir(Some(wt_repo.clone()));
        assert_eq!(api_override.tables_data_dir(), Some(wt_repo.join("data")));
        assert_eq!(api_override.enemy_repo_root(), Some(wt_repo.clone()));
        assert_eq!(api_override.difficulty_dir(), Some((wt_repo.join("data"), false, "data_dir")));

        let _ = std::fs::remove_dir_all(&base);
    }

    const POT_A: &str = r#"{"name":"Pot A","area":"Kokiri Forest","kind":"pot","vanilla":"Rupee (1)","item":"Obj_Rupee_Green","refs":[{"hash":"100","files":["a.zs"]}]}"#;
    const POT_B: &str = r#"{"name":"Pot B","area":"Kokiri Forest","kind":"pot","vanilla":"Rupee (1)","item":"Obj_Rupee_Green","refs":[{"hash":"200","files":["b.zs"]}]}"#;
    const POT_NEW: &str = r#"{"name":"Pot New","area":"Kokiri Forest","kind":"pot","vanilla":"Rupee (1)","item":"Obj_Rupee_Green","refs":[{"hash":"300","files":["n.zs"]}]}"#;
    const NO_RETIRED: &str = "{\n \"format\": 1,\n \"retire\": [],\n \"locations\": [\n ]\n}\n";

    fn catalog_text(rows: &[&str]) -> String {
        format!("{{\n \"format\": 1,\n \"locations\": [\n  {}\n ]\n}}\n", rows.join(",\n  "))
    }

    fn page_at(n: &str, pulled: bool) -> (Api, PB, i64) {
        let d: PB = std::env::temp_dir().join(format!("ootrr-api-stale-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("locations.json"), catalog_text(&[POT_A, POT_B])).unwrap();
        std::fs::write(d.join("pots_catalog.json"), NO_RETIRED).unwrap();
        let a: Api = Api::new(false, false).with_data_dir(Some(d.clone()));
        let got: Answer = a.answer(&rq("GET", "/api/editor/catalog", &[], ""));
        let shown: Json = ootrr_core::json::parse(&String::from_utf8(got.body).unwrap()).unwrap();
        let row: &Json = shown.get("rows").and_then(Json::as_arr).unwrap().iter().find(|r| r.get("name").and_then(Json::as_str) == Some("Pot B")).unwrap();
        let i: i64 = row.get("idx").and_then(Json::as_i64).unwrap();
        if pulled {
            std::fs::write(d.join("locations.json"), catalog_text(&[POT_NEW, POT_A, POT_B])).unwrap();
        }
        (a, d, i)
    }

    fn files_of(d: &P) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()).map(|f| (f.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&f).unwrap())).collect();
        out.sort();
        out
    }

    fn edit_post(a: &Api, path: &str, body: &str) -> (u16, String) {
        let r: Answer = a.answer(&rq("POST", path, &[("content-type", "application/json"), ("origin", "http://127.0.0.1:47822")], body));
        (r.status, String::from_utf8(r.body).unwrap())
    }

    fn refused_as_stale(n: &str, path: &str, body: &str) {
        let (a, d, i): (Api, PB, i64) = page_at(n, true);
        let before: Vec<(String, String)> = files_of(&d);
        let (st, t): (u16, String) = edit_post(&a, path, &body.replace("IDX", &i.to_string()));
        let after: Vec<(String, String)> = files_of(&d);
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!((st, after), (409, before), "{t}");
        assert!(t.contains("Pot B") && t.contains("reload"), "{t}");
    }

    fn saved_as_before(n: &str, path: &str, body: &str, file: &str, want: &str) {
        let (a, d, i): (Api, PB, i64) = page_at(n, false);
        let (st, t): (u16, String) = edit_post(&a, path, &body.replace("IDX", &i.to_string()));
        let got: String = std::fs::read_to_string(d.join(file)).unwrap();
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!((st, got.as_str()), (200, want), "{t}");
    }

    #[test]
    fn a_row_edit_made_before_the_rows_moved_on_disk_is_refused_and_changes_nothing() {
        refused_as_stale("apply", "/api/editor/apply", r#"{"edits":[{"file":"locations.json","idx":IDX,"was":"Pot B","area":"Lost Woods"}]}"#);
    }

    #[test]
    fn an_associate_made_before_the_rows_moved_on_disk_is_refused_and_changes_nothing() {
        refused_as_stale("assoc", "/api/editor/associate", r#"{"file":"locations.json","idx":IDX,"was":"Pot B","add_refs":[{"hash":"900","files":["z.zs"]}]}"#);
    }

    #[test]
    fn an_associate_that_takes_a_hash_from_a_row_that_moved_on_disk_is_refused_and_changes_nothing() {
        refused_as_stale("assoc-take", "/api/editor/associate", r#"{"file":"locations.json","idx":0,"was":"Pot New","add_refs":[{"hash":"200","files":["b.zs"]}],"remove_from":[{"idx":IDX,"was":"Pot B","hash":"200"}]}"#);
    }

    #[test]
    fn a_create_that_takes_a_hash_from_a_row_that_moved_on_disk_is_refused_and_changes_nothing() {
        refused_as_stale("create-take", "/api/editor/create", r#"{"file":"locations.json","name":"Pot C","area":"Kokiri Forest","kind":"pot","folder":"KokiriForest","refs":[{"hash":"200","files":["b.zs"]}],"remove_from":[{"idx":IDX,"was":"Pot B","hash":"200"}]}"#);
    }

    #[test]
    fn a_retire_by_index_made_before_the_rows_moved_on_disk_is_refused_and_changes_nothing() {
        refused_as_stale("retire", "/api/editor/retire", r#"{"file":"locations.json","idx":IDX,"was":"Pot B","retired":true}"#);
    }

    #[test]
    fn a_vanilla_edit_made_before_the_rows_moved_on_disk_is_refused_and_changes_nothing() {
        refused_as_stale("vanilla", "/api/editor/vanilla", r#"{"catalog":{"file":"locations.json","idx":IDX,"was":"Pot B","vanilla":"Rupee (5)","item":"Obj_Rupee_Blue"}}"#);
    }

    #[test]
    fn a_row_edit_made_against_the_rows_on_disk_saves_the_bytes_it_always_did() {
        saved_as_before(
            "apply-ok",
            "/api/editor/apply",
            r#"{"edits":[{"file":"locations.json","idx":IDX,"was":"Pot B","area":"Lost Woods"}]}"#,
            "locations.json",
            &catalog_text(&[POT_A, &POT_B.replace("Kokiri Forest", "Lost Woods")]),
        );
        saved_as_before(
            "assoc-ok",
            "/api/editor/associate",
            r#"{"file":"locations.json","idx":IDX,"was":"Pot B","add_refs":[{"hash":"900","files":["z.zs"]}]}"#,
            "locations.json",
            &catalog_text(&[POT_A, &POT_B.replace("]}]}", "]},{\"hash\":\"900\",\"files\":[\"z.zs\"]}]}")]),
        );
        let made: &str = r#"{"name":"Pot C","area":"Kokiri Forest","kind":"pot","vanilla":"","item":"","conf":"forced","folder":"KokiriForest","via":"drop","age":"both","refs":[{"hash":"200","files":["b.zs"]}],"ev":["new"]}"#;
        saved_as_before(
            "create-ok",
            "/api/editor/create",
            r#"{"file":"locations.json","name":"Pot C","area":"Kokiri Forest","kind":"pot","folder":"KokiriForest","refs":[{"hash":"200","files":["b.zs"]}],"remove_from":[{"idx":IDX,"was":"Pot B","hash":"200"}]}"#,
            "locations.json",
            &catalog_text(&[POT_A, &POT_B.replace("[{\"hash\":\"200\",\"files\":[\"b.zs\"]}]", "[]"), made]),
        );
        saved_as_before(
            "retire-ok",
            "/api/editor/retire",
            r#"{"file":"locations.json","idx":IDX,"was":"Pot B","retired":true}"#,
            "pots_catalog.json",
            &NO_RETIRED.replace("[],", "[\"Pot B\"],"),
        );
        saved_as_before(
            "vanilla-ok",
            "/api/editor/vanilla",
            r#"{"catalog":{"file":"locations.json","idx":IDX,"was":"Pot B","vanilla":"Rupee (5)","item":"Obj_Rupee_Blue"}}"#,
            "locations.json",
            &catalog_text(&[POT_A, &POT_B.replace("Rupee (1)", "Rupee (5)").replace("Obj_Rupee_Green", "Obj_Rupee_Blue")]),
        );
    }

    #[test]
    fn logic_location_and_regions_routes_enforce_origin_and_round_trip() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-api-logic-loc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("logic/World/Overworld")).unwrap();
        std::fs::write(
            dir.join("logic/World/Overworld/Kokiri Forest.json"),
            "[\n    {\n        \"region_name\": \"Kokiri Forest\",\n        \"scene\": \"Kokiri Forest\",\n        \"locations\": {\n            \"KF Sword\": \"is_child\"\n        }\n    }\n]\n",
        )
        .unwrap();
        let api: Api = Api::new(false, false).with_data_dir(Some(dir.clone()));
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let ct: (&str, &str) = ("content-type", "application/json");

        let regs: Answer = api.answer(&rq("GET", "/api/logic/regions", &[], ""));
        assert_eq!(regs.status, 200);
        let regs_j: Json = ootrr_core::json::parse(&String::from_utf8(regs.body).unwrap()).unwrap();
        assert_eq!(regs_j.get("regions").and_then(Json::as_arr).map(<[Json]>::len), Some(1));

        let mut get_loc: Req = rq("GET", "/api/logic/location", &[], "");
        get_loc.query = vec![("name".into(), "KF Sword".into())];
        let loc_ans: Answer = api.answer(&get_loc);
        assert_eq!(loc_ans.status, 200);
        let loc_j: Json = ootrr_core::json::parse(&String::from_utf8(loc_ans.body).unwrap()).unwrap();
        assert_eq!(loc_j.get("found").and_then(Json::as_bool), Some(true));
        assert_eq!(loc_j.get("rule").and_then(Json::as_str), Some("is_child"));

        assert_eq!(api.answer(&rq("POST", "/api/logic/location", &[ct], r#"{"name":"KF New","region":"Kokiri Forest","rule":"True"}"#)).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/logic/location", &[ct, ("origin", "https://evil.example")], r#"{"name":"KF New","region":"Kokiri Forest","rule":"True"}"#)).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/logic/location", &[own, ("content-type", "text/plain")], r#"{"name":"KF New","region":"Kokiri Forest","rule":"True"}"#)).status, 415);

        let set_ans: Answer = api.answer(&rq("POST", "/api/logic/location", &[own, ct], r#"{"name":"KF New","region":"Kokiri Forest","rule":"can_use(Hookshot)"}"#));
        assert_eq!(set_ans.status, 200);
        let mut get_new: Req = rq("GET", "/api/logic/location", &[], "");
        get_new.query = vec![("name".into(), "KF New".into())];
        let new_j: Json = ootrr_core::json::parse(&String::from_utf8(api.answer(&get_new).body).unwrap()).unwrap();
        assert_eq!(new_j.get("found").and_then(Json::as_bool), Some(true));
        assert_eq!(new_j.get("rule").and_then(Json::as_str), Some("can_use(Hookshot)"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
