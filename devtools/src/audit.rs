use std::collections::{BTreeMap as BM, BTreeSet as BS};

use ootrr_core::difficulty::ground::Ground as Nav;
use ootrr_core::error::Res;
use ootrr_core::flow_sim::db::Db;
use ootrr_core::json::{Json, parse};
use ootrr_core::spoiler::shown;

use crate::ask::round;
use crate::audit_facts::{self as facts, FACTS, Mesh, NO, NOT_READ, YES};
use crate::body::World;
use crate::boxes;
use crate::cli::{Ask, No, Said, Shelf, said_code};
use crate::land::Land;
use crate::library::{Library, Open, age};
use crate::maps::Def;
use crate::mat::{V3, len, sub};
use crate::names::{Entry, Names, RETIRED};
use crate::opts::Opts;
use crate::search::label_of;
use crate::seeds::{self, Chosen};
use crate::seek::Scene;
use crate::solid::Solid;
use crate::target::{self, Placed, Target, vec};
use crate::version_flag as vf;
use crate::versions::{Check, Groups, Seen, checks, groups, near, only_some};

const ENTRANCES: &str = include_str!("../../data/entrances.json");
pub const ONE_VERSION: &str = "only_in_one_version";
pub const NO_FLAG_IN_RULE: &str = "rule_names_no_version_flag";
pub const PAIR_OF: &str = "pair_of ";
pub const NOT_READ_VERSION: &str = "version_not_read:";
pub const START: &str = "StartPos";
const START_KIND: &str = "start";
const SAME: f64 = 0.15;
const SUPPORTED: f64 = 0.7;
const GAP: f64 = 0.2;
const OFF: f32 = 3.0;
const TRACKER: &str = "tracker_targets.json";
pub const TWO_NAMES: &str = "two names of one actor";
pub const SAME_ACTOR: &str = "the same actor";
pub const CLOSE: &str = "within 0.15 on the same map";
pub const ACROSS: &str = "the same actor name within 0.5 in another version";
const GIVING: [&str; 2] = ["HeartPieceAnchor", "DestinationAnchor"];
const STANDING: [&str; 4] = ["chest", "pot", "crate", "freestanding"];
const NEVER: [&str; 5] = [
    "water: a floor under a map's water counts as a floor",
    "moving or switched things: a floor that moves is not_read, the rest are named and never followed",
    "maps of several floors: only the floor under the place is read",
    "bodies the collision file lacks: on the object layer, following a bone, mesh bodies with no box, held walls beyond their copy, an area's void, the terrain's void tag",
    "reach by swimming, climbing, the hookshot or riding",
];

pub struct Mapped {
    pub placed: Vec<Placed>,
    pub seen: Seen,
    pub labels: BM<u64, BS<String>>,
    pub labeled: Vec<usize>,
    pub sources: BM<(u64, String), (bool, bool)>,
}

pub struct Ctx<'a> {
    pub names: &'a Names,
    pub checks: BM<String, Check>,
    pub groups: Groups,
    pub book: BM<String, Mapped>,
    pub items: Option<BM<String, String>>,
    pub versions: BM<String, Json>,
}

pub struct Geo {
    pub facts: Vec<(&'static str, Json)>,
    pub patch: Json,
    pub id: Option<u32>,
}

pub struct Ent {
    name: String,
    hash: String,
    patch: Option<u32>,
}

fn real(e: &Entry) -> bool {
    !e.unmatched && e.note != RETIRED
}

fn labelled(names: &Names, p: &Placed) -> BM<String, BS<String>> {
    let mut out: BM<String, BS<String>> = BM::new();
    for e in p.rows.iter().map(|k| &names.entries[*k]).filter(|e| real(e)) {
        let l: String = label_of(e, &names.logic);
        if l.is_empty() {
            continue;
        }
        let k: &mut BS<String> = out.entry(l).or_default();
        if !e.kind.is_empty() {
            k.insert(e.kind.clone());
        }
    }
    out
}

pub fn mapped(lib: &mut Library, names: &Names, map: &str) -> Res<Mapped> {
    Ok(index(names, map, target::placed(lib, names, map)?))
}

pub fn index(names: &Names, map: &str, placed: Vec<Placed>) -> Mapped {
    let flat: Vec<(u64, &str, V3)> = placed.iter().map(|p| (p.target.hash, p.target.actor.as_str(), p.target.at)).collect();
    let seen: Seen = Seen::of(map, &flat);
    let mut labels: BM<u64, BS<String>> = BM::new();
    let mut labeled: Vec<usize> = Vec::new();
    let mut sources: BM<(u64, String), (bool, bool)> = BM::new();
    for (i, p) in placed.iter().enumerate() {
        let l: BM<String, BS<String>> = labelled(names, p);
        if !l.is_empty() {
            labeled.push(i);
            labels.entry(p.target.hash).or_default().extend(l.into_keys());
        }
        for e in p.rows.iter().map(|k| &names.entries[*k]).filter(|e| real(e)) {
            let k: &mut (bool, bool) = sources.entry((p.target.hash, label_of(e, &names.logic))).or_default();
            if e.file == TRACKER {
                k.0 = true;
            } else {
                k.1 = true;
            }
        }
    }
    Mapped { placed, seen, labels, labeled, sources }
}

fn two_names(m: &Mapped, hash: u64, a: &str, b: &str) -> bool {
    let src = |l: &str| m.sources.get(&(hash, l.to_string())).copied().unwrap_or_default();
    let (x, y): ((bool, bool), (bool, bool)) = (src(a), src(b));
    (x.0 && !x.1 && y.1 && !y.0) || (y.0 && !y.1 && x.1 && !x.0)
}

fn entrances() -> Res<BM<String, String>> {
    let j: Json = parse(ENTRANCES)?;
    let text = |e: &Json, k: &str| e.get(k).and_then(Json::as_str).unwrap_or("").to_string();
    Ok(j.get("entrances").and_then(Json::as_arr).unwrap_or(&[]).iter().map(|e| (text(e, "hash"), text(e, "name"))).collect())
}

fn dist(a: V3, b: V3) -> f64 {
    len(sub(a, b))
}

fn pair(with: Option<&str>, how: &str, map: &str, hash: &str, actor: &str, d: f64) -> Json {
    Json::obj().with("with", with.map(Json::from).unwrap_or(Json::Null)).with("how", how.into()).with("map", map.into()).with("hash", hash.into()).with("actor", actor.into()).with("distance", Json::Num(round(d)))
}

fn mates<'a>(c: &'a Ctx, map: &str) -> Vec<&'a String> {
    c.groups.values().find(|v| v.iter().any(|x| x == map)).map(|v| v.iter().collect()).unwrap_or_default()
}

pub fn same_spot(c: &Ctx, map: &str, m: &Mapped, t: &Target, label: &str) -> Vec<Json> {
    let hash: String = t.hash.to_string();
    let mut out: Vec<Json> = Vec::new();
    for l in m.labels.get(&t.hash).into_iter().flatten().filter(|l| l.as_str() != label) {
        out.push(pair(Some(l), if two_names(m, t.hash, label, l) { TWO_NAMES } else { SAME_ACTOR }, map, &hash, &t.actor, 0.0));
    }
    for q in m.labeled.iter().map(|i| &m.placed[*i].target).filter(|q| q.hash != t.hash && dist(t.at, q.at) <= SAME) {
        for l in m.labels.get(&q.hash).into_iter().flatten().filter(|l| l.as_str() != label) {
            out.push(pair(Some(l), CLOSE, map, &q.hash.to_string(), &q.actor, dist(t.at, q.at)));
        }
    }
    for g in mates(c, map).into_iter().filter(|g| g.as_str() != map) {
        let Some(o) = c.book.get(g.as_str()) else {
            continue;
        };
        for (h, n, p) in o.seen.at.iter().filter(|a| *a.0 != hash && a.1 == t.actor && near(&t.at, &a.2)) {
            let l: Vec<&String> = h.parse::<u64>().ok().and_then(|k| o.labels.get(&k)).into_iter().flatten().filter(|l| l.as_str() != label).collect();
            let d: f64 = dist(t.at, *p);
            out.extend(l.into_iter().map(|l| pair(Some(l), ACROSS, g, h, n, d)));
        }
    }
    out
}

pub fn exists(c: &Ctx, map: &str, t: &Target, label: &str) -> Json {
    let hash: String = t.hash.to_string();
    let held = |k: &String| c.book.get(k).is_some_and(|m| m.seen.hashes.contains_key(&hash));
    let check: Option<&Check> = c.checks.get(label);
    let has = |k: &String| c.book.get(k).is_some_and(|m| check.is_some_and(|x| x.on(&m.seen)));
    let group: Vec<&String> = mates(c, map);
    let by = |f: &dyn Fn(&String) -> bool, want: bool| Json::strs(c.book.keys().filter(|k| f(k) == want).map(String::as_str));
    let missing = |f: &dyn Fn(&String) -> bool| Json::strs(group.iter().filter(|g| c.book.contains_key(g.as_str()) && !f(g)).map(|g| g.as_str()));
    Json::obj()
        .with("maps", by(&held, true))
        .with("versions", Json::strs(group.iter().map(|g| g.as_str())))
        .with("versions_without_the_actor", missing(&held))
        .with("check_maps", by(&has, true))
        .with("versions_without_the_check", missing(&has))
        .with("age", age(map).into())
        .with("check_age", c.names.logic.only(label).unwrap_or("").into())
}

fn item(c: &Ctx, p: &Placed, label: &str) -> Option<Json> {
    let items: &BM<String, String> = c.items.as_ref()?;
    let own: Vec<&str> = p.rows.iter().map(|k| &c.names.entries[*k]).filter(|e| real(e) && label_of(e, &c.names.logic) == label).flat_map(|e| [e.name.as_str(), e.ootr.as_str()]).collect();
    let got: Option<&String> = [label].into_iter().chain(own).find_map(|n| items.get(n));
    Some(got.map(|s| Json::from(s.as_str())).unwrap_or(Json::Null))
}

fn rules(c: &Ctx, label: &str) -> Json {
    let all: BS<String> = c.names.logic.paths(label).iter().filter_map(|p| p.get("rule").and_then(Json::as_str)).filter(|r| !r.is_empty()).map(str::to_string).collect();
    Json::strs(all.iter().map(String::as_str))
}

fn kind_of(k: &BS<String>) -> Json {
    k.iter().map(String::as_str).collect::<Vec<&str>>().join("/").into()
}

pub fn geo(sc: &Scene, t: &Target) -> Geo {
    let mut list: Vec<(&'static str, Json)> = facts::collision(sc, t);
    let Mesh { fact, patch, id } = facts::mesh(sc.nav, t.at);
    list.push(("on_mesh", fact));
    Geo { facts: list, patch, id }
}

pub fn risk(c: &Ctx, map: &str, label: &str, rule: &Json, pairs: &[Json]) -> Vec<String> {
    let all: Vec<&String> = mates(c, map);
    let here: Vec<&Seen> = all.iter().filter_map(|g| c.book.get(g.as_str())).map(|m| &m.seen).collect();
    let one: bool = all.len() > 1 && here.len() == all.len() && c.checks.get(label).is_some_and(|k| only_some(k, &here));
    let mut out: BS<String> = BS::new();
    out.extend(all.iter().filter(|g| !c.book.contains_key(g.as_str())).map(|g| format!("{NOT_READ_VERSION}{g}")));
    if one {
        out.insert(ONE_VERSION.to_string());
        let flag: Option<&str> = c.versions.get(map).and_then(|v| v.get("name")).and_then(Json::as_str);
        let named: bool = flag.is_some_and(|f| rule.as_arr().unwrap_or(&[]).iter().filter_map(Json::as_str).any(|r| r.contains(f)));
        if flag.is_some() && !named {
            out.insert(NO_FLAG_IN_RULE.to_string());
        }
    }
    let how = |p: &Json| p.get("how").and_then(Json::as_str).unwrap_or("").to_string();
    out.extend(pairs.iter().filter(|p| how(p) != TWO_NAMES).filter_map(|p| Some(format!("{PAIR_OF}{} ({})", p.get("with").and_then(Json::as_str)?, how(p)))));
    out.into_iter().collect()
}

fn entrances_on(ents: &[Ent], id: Option<u32>) -> Json {
    let on: Vec<Json> = ents.iter().filter(|e| e.patch.is_some() && e.patch == id).map(|e| Json::obj().with("name", e.name.as_str().into()).with("hash", e.hash.as_str().into())).collect();
    let off: usize = ents.iter().filter(|e| e.patch.is_none()).count();
    let (answer, why): (&str, &str) = if !on.is_empty() {
        (YES, "an entrance actor of this map lies on the same walk-mesh patch")
    } else if id.is_none() {
        (NOT_READ, "this place has no walk-mesh patch")
    } else if off > 0 {
        (NOT_READ, "some entrance actors of this map have no walk-mesh face within 1.5 of them, so their patch is not known")
    } else {
        (NO, "every entrance actor of this map lies on another patch")
    };
    facts::fact(answer, why).with("found", Json::Arr(on)).with("not_on_mesh", Json::Int(off as i64))
}

pub fn row(c: &Ctx, map: &str, m: &Mapped, p: &Placed, label: &str, kinds: &BS<String>, g: &Geo, ents: &[Ent]) -> Json {
    let t: &Target = &p.target;
    let rule: Json = rules(c, label);
    let mut j: Json = Json::obj()
        .with("check", label.into())
        .with("kind", kind_of(kinds))
        .with("map", map.into())
        .with("hash", t.hash.to_string().into())
        .with("actor", t.actor.as_str().into())
        .with("at", vec(t.at))
        .with("from", p.from.as_str().into())
        .with("rule", rule.clone())
        .with("stands", unstood(&t.actor, kinds).is_none().into())
        .with("stands_why", unstood(&t.actor, kinds).map(Json::from).unwrap_or(Json::Null));
    if let Some(i) = item(c, p, label) {
        j.put("item", i);
    }
    for (k, f) in &g.facts {
        j.put(k, f.clone());
    }
    let entrances: Json = entrances_on(ents, g.id);
    let moves: bool = g.facts.iter().any(|(k, f)| *k == "floor" && f.get("is").and_then(Json::as_arr).is_some_and(|a| a.iter().any(|x| x.as_str().is_some_and(|x| x.contains("moves")))));
    let notes: Vec<&str> = if moves { vec!["its floor moves or is switched"] } else { Vec::new() };
    let there: Json = exists(c, map, t, label);
    let pairs: Vec<Json> = same_spot(c, map, m, t, label);
    let risks: Vec<String> = risk(c, map, label, &rule, &pairs);
    if let Some(v) = c.versions.get(map) {
        j.put("version_flag", v.clone());
    }
    j.with("patch", g.patch.clone())
        .with("entrances_on_patch", entrances)
        .with("risk", Json::strs(risks.iter().map(String::as_str)))
        .with("same_spot", Json::Arr(pairs))
        .with("maps", there.get("maps").cloned().unwrap_or(Json::Null))
        .with("exists", there)
        .with("notes", Json::strs(notes))
}

pub fn rows_of(c: &Ctx, map: &str, m: &Mapped, geo: &dyn Fn(&Target) -> Geo, ents: &[Ent], only: Option<&str>) -> Vec<Json> {
    let mut out: Vec<Json> = Vec::new();
    for p in m.labeled.iter().map(|i| &m.placed[*i]) {
        let names: BM<String, BS<String>> = labelled(c.names, p).into_iter().filter(|(l, _)| only.is_none_or(|o| o == l)).collect();
        if names.is_empty() {
            continue;
        }
        let g: Geo = geo(&p.target);
        for (label, kinds) in names {
            out.push(row(c, map, m, p, &label, &kinds, &g, ents));
        }
    }
    if only.is_none_or(|o| o == START) {
        let kinds: BS<String> = BS::from([START_KIND.to_string()]);
        for p in m.placed.iter().filter(|p| p.target.actor == START && !m.labels.contains_key(&p.target.hash)) {
            out.push(row(c, map, m, p, START, &kinds, &geo(&p.target), ents));
        }
    }
    out
}

fn unplaced(c: &Ctx, seen: &BS<String>) -> Vec<Json> {
    let mut out: Vec<Json> = Vec::new();
    for (label, k) in c.checks.iter().filter(|(l, k)| !seen.contains(*l) && (!k.hashes.is_empty() || !k.keepers.is_empty())) {
        let hash: Json = k.hashes.iter().next().map(|h| Json::from(h.as_str())).unwrap_or(Json::Null);
        out.push(
            Json::obj()
                .with("check", label.as_str().into())
                .with("kind", kind_of(&k.kinds))
                .with("map", Json::Null)
                .with("hash", hash)
                .with("hashes", Json::strs(k.hashes.iter().map(String::as_str)))
                .with("maps", Json::Arr(Vec::new()))
                .with("rule", rules(c, label))
                .with("notes", Json::strs(["no map file holds the actor: a build may make it, give --mod to see its own"])),
        );
    }
    out
}

fn no_actor(c: &Ctx, seen: &BS<String>) -> Vec<Json> {
    c.checks.iter().filter(|(l, k)| !seen.contains(*l) && k.hashes.is_empty() && k.keepers.is_empty()).map(|(l, k)| Json::obj().with("check", l.as_str().into()).with("kind", kind_of(&k.kinds)).with("rule", rules(c, l)).with("why", "no actor is known for this check: the catalog gives no hash and the files name no keeper".into())).collect()
}

fn answer(j: &Json, k: &str) -> String {
    j.get(k).and_then(|f| f.get("answer")).and_then(Json::as_str).unwrap_or("").to_string()
}

pub fn unstood(actor: &str, kinds: &BS<String>) -> Option<&'static str> {
    let kind = |k: &str| kinds.contains(k);
    if kind("skulltula") || kind("gs") || actor.starts_with("Enemy_Skulltula") {
        Some("a Skulltula hangs on a wall or a ceiling, not on a floor")
    } else if kind("beehive") || actor.contains("Beehive") {
        Some("a beehive hangs in a tree, not on a floor")
    } else if kind("shop") {
        Some("a shop keeper stands where the shop puts him: the check is his shelf, not a spot on a floor")
    } else if kind("cow") || actor.starts_with("Animal_Cow") {
        Some("a cow walks about: its placed spot is not where she is met")
    } else if (actor.ends_with("Anchor") && !GIVING.contains(&actor)) || actor.starts_with("EventRequestActor") {
        Some("a marker with no body to stand on a floor")
    } else {
        None
    }
}

fn stands(r: &Json) -> bool {
    r.get("stands").and_then(Json::as_bool) != Some(false)
}

fn tally(rows: &[&Json]) -> Json {
    let mut f: Json = Json::obj();
    for k in FACTS {
        let n = |a: &str| Json::Int(rows.iter().filter(|r| answer(r, k) == a).count() as i64);
        f.put(k, Json::obj().with(YES, n(YES)).with(NO, n(NO)).with(NOT_READ, n(NOT_READ)));
    }
    f
}

pub fn sums(rows: &[Json], c: &Ctx, all: bool, lost: usize, read: usize) -> Json {
    let (on, off): (Vec<&Json>, Vec<&Json>) = rows.iter().partition(|r| stands(r));
    let f: Json = Json::obj().with("stands", tally(&on)).with("does_not_stand", tally(&off));
    let no_map: usize = rows.iter().filter(|r| r.get("maps").and_then(Json::as_arr).is_some_and(|m| m.is_empty())).count();
    let no_actor: usize = c.checks.values().filter(|k| k.hashes.is_empty() && k.keepers.is_empty()).count();
    let mut out: Json = Json::obj().with("rows", Json::Int(rows.len() as i64)).with("rows_that_stand", Json::Int(on.len() as i64)).with("rows_that_do_not_stand", Json::Int(off.len() as i64)).with("facts", f).with("maps_read", Json::Int(read as i64)).with("maps_not_read", Json::Int(lost as i64));
    if all {
        out.put("checks", Json::Int(c.checks.len() as i64));
        out.put("checks_with_no_actor", Json::Int(no_actor as i64));
        out.put("checks_in_no_map", Json::Int(no_map as i64));
    }
    out
}

fn version_unread(r: &Json) -> bool {
    let risk: bool = r.get("risk").and_then(Json::as_arr).is_some_and(|a| a.iter().filter_map(Json::as_str).any(|x| x.starts_with(NOT_READ_VERSION)));
    risk || r.get("version_flag").and_then(|f| f.get("formula")).and_then(Json::as_str) == Some(NOT_READ)
}

pub fn unread_rows(rows: &[Json]) -> bool {
    rows.iter().filter(|r| stands(r)).any(|r| FACTS.iter().any(|k| answer(r, k) == NOT_READ) || version_unread(r))
}

fn order(a: &Json, b: &Json) -> std::cmp::Ordering {
    let key = |j: &Json| (j.get("map").and_then(Json::as_str).is_none(), j.get("map").and_then(Json::as_str).unwrap_or("").to_string(), j.get("check").and_then(Json::as_str).unwrap_or("").to_string(), j.get("hash").and_then(Json::as_str).and_then(|h| h.parse::<u64>().ok()).unwrap_or(0));
    key(a).cmp(&key(b))
}

fn seed(o: &Opts) -> Ask<Option<Chosen>> {
    let Some(p) = &o.seed_file else {
        return Ok(None);
    };
    let big: bool = std::fs::metadata(p).map(|m| m.len() > seeds::MAX_SEED).unwrap_or(false);
    if big {
        return Err(No::from("the seed file is too big".to_string()));
    }
    let raw: Vec<u8> = std::fs::read(p).map_err(|e| No::from(format!("the seed file can't be read: {e}")))?;
    Ok(Some(seeds::of_text(&seeds::text_of(&raw)?)?))
}

fn items(c: &Option<Chosen>) -> Option<BM<String, String>> {
    Some(c.as_ref()?.items.iter().map(|(k, v)| (seeds::plain(k).to_string(), shown(v).to_string())).collect())
}

fn ents_of(m: &Mapped, nav: Option<&ootrr_core::difficulty::ground::Ground>, all: &BM<String, String>) -> Vec<Ent> {
    m.placed
        .iter()
        .filter_map(|p| {
            let name: &String = all.get(&p.target.hash.to_string())?;
            let at: [f32; 3] = p.target.at.map(|v| v as f32);
            let patch: Option<u32> = nav.and_then(|n| n.floor_near(at[0], at[1], at[2], 1.5, 1.5).map(|f| n.faces[f.1 as usize].patch));
            Some(Ent { name: name.clone(), hash: p.target.hash.to_string(), patch })
        })
        .collect()
}

fn floor_standing(t: &Target) -> bool {
    t.kinds.iter().any(|k| !k.contains("flying") && STANDING.iter().any(|w| k.contains(w))) || t.actor.starts_with(boxes::ENEMY)
}

fn needs_guess(lib: &mut Library, land: &Land) -> bool {
    let open: &Open = &land.open;
    if !matches!(open.grid, Ok(None)) {
        return false;
    }
    let Ok(body) = lib.fs.read_zs(&open.def.body_rel(None)) else {
        return false;
    };
    (World { places: &open.places, origin: None, fs: &mut lib.fs, actors: &mut lib.actors }).read(&body).is_err()
}

struct Support {
    on: usize,
    off: usize,
    of: usize,
    ok: bool,
}

fn support(lib: &mut Library, land: &Land, m: &Mapped, least: f64, gap: f64) -> Support {
    let list: Vec<&Target> = m.placed.iter().map(|p| &p.target).filter(|t| floor_standing(t)).collect();
    let on: usize = list.iter().filter(|t| facts::grounded(&land.solid, t)).count();
    let mut moved: Solid = Solid::default();
    if let Ok(mut g) = land.open.ground(None, &mut lib.fs, &mut lib.actors, true) {
        for t in g.tris.iter_mut() {
            for v in t.iter_mut() {
                v[0] += OFF;
                v[2] += OFF;
            }
        }
        moved.add(&g);
    }
    let off: usize = list.iter().filter(|t| facts::grounded(&moved, t)).count();
    let n: f64 = list.len().max(1) as f64;
    let ok: bool = !list.is_empty() && on as f64 / n >= least && (on as f64 - off as f64) / n >= gap;
    Support { on, off, of: list.len(), ok }
}

pub fn guessed(lib: &mut Library, land: &Land, m: &Mapped) -> Option<String> {
    if !needs_guess(lib, land) {
        return None;
    }
    let s: Support = support(lib, land, m, SUPPORTED, GAP);
    (!s.ok).then(|| format!("the map has a terrain mesh and no tile grid, so its origin is a guess, and the guess is not supported here: {} of {} floor-standing checks and enemies have a floor within 0.3 below (under {}%, or not {} points more than with the terrain {OFF} m off: {} of {})", s.on, s.of, SUPPORTED * 100.0, GAP * 100.0, s.off, s.of))
}

pub fn land_for(lib: &mut Library, names: &Names, map: &str) -> Res<Land> {
    land_at(lib, names, map, SUPPORTED, GAP)
}

pub fn land_at(lib: &mut Library, names: &Names, map: &str, least: f64, gap: f64) -> Res<Land> {
    let mut probe: Land = Land::of(lib, map)?;
    if !needs_guess(lib, &probe) {
        return Ok(probe);
    }
    let Ok(m) = mapped(lib, names, map) else {
        return Ok(probe);
    };
    probe.guess = true;
    probe.check_points(m.placed.iter().map(|p| &p.target));
    probe.all(lib);
    let s: Support = support(lib, &probe, &m, least, gap);
    let mut land: Land = Land::of(lib, map)?;
    if s.ok {
        land.guess = true;
        land.notes.push(format!("terrain origin guessed at 0 0 0, supported by {} of {} floor-standing places; {OFF} m off: {} of {}", s.on, s.of, s.off, s.of));
    } else {
        land.notes.push(format!("the map has a terrain mesh and no tile grid, and the origin guess of 0 0 0 is not supported here: {} of {} floor-standing places have a floor within 0.3 below, and {} of {} with the terrain {OFF} m off (it needs {}% and {} points more)", s.on, s.of, s.off, s.of, least * 100.0, gap * 100.0));
    }
    Ok(land)
}

pub fn viewer_guess(lib: &mut Library, names: &Names, map: &str) -> Res<Option<String>> {
    if !matches!(lib.map(map)?.grid, Ok(None)) {
        return Ok(None);
    }
    let land: Land = land_for(lib, names, map)?;
    Ok(if land.guess { land.notes.last().cloned() } else { None })
}

pub fn land_of(lib: &mut Library, map: &str, m: &Mapped) -> Result<(Land, Option<String>), String> {
    let mut l: Land = Land::of(lib, map).map_err(|e| e.to_string())?;
    l.guess = true;
    l.check_points(m.placed.iter().map(|p| &p.target));
    l.all(lib);
    let why: Option<String> = guessed(lib, &l, m);
    if why.is_none() && needs_guess(lib, &l) {
        let s: Support = support(lib, &l, m, SUPPORTED, GAP);
        l.notes.push(format!("terrain origin guessed at 0 0 0, supported by {} of {} floor-standing places; {OFF} m off: {} of {}", s.on, s.of, s.off, s.of));
    }
    Ok((l, why))
}

pub fn run(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    timed(s, o, &mut Vec::new())
}

pub fn timed(s: &mut Shelf, o: &Opts, times: &mut Vec<(String, f64)>) -> Ask<Said> {
    if o.open {
        return Err(No::from("audit takes no --open: what moves or is switched is a fact it tells".to_string()));
    }
    if o.all == !o.words.is_empty() {
        return Err(No::from("usage: audit <map>, or audit --all".to_string()));
    }
    let one: Option<String> = match o.words.first() {
        Some(w) => Some(s.map(w)?),
        None => None,
    };
    let chosen: Option<Chosen> = seed(o)?;
    let Shelf { lib, names } = s;
    let names: &Names = names;
    let Collected { c, rows: mut all, maps, flags, list } = collect(lib, names, one.map(|m| vec![m]), &chosen, None, times)?;
    let mut gone: Vec<Json> = Vec::new();
    if o.all {
        let seen: BS<String> = all.iter().filter_map(|r| r.get("check").and_then(Json::as_str)).map(str::to_string).collect();
        all.extend(unplaced(&c, &seen));
        gone = no_actor(&c, &seen);
    }
    all.sort_by(order);
    let read: usize = maps.iter().filter(|m| m.get("read").and_then(Json::as_bool) == Some(true)).count();
    let bad: usize = maps.len() - read;
    let code: u8 = if bad > 0 || unread_rows(&all) { 3 } else { 0 };
    let seed_json: Json = match &chosen {
        Some(x) => Json::obj().with("seed", x.seed.as_deref().map(Json::from).unwrap_or(Json::Null)).with("race", x.race.into()).with("items", Json::Int(x.items.len() as i64)),
        None => Json::Null,
    };
    let mut out: Json = Json::obj()
        .with("from", (if o.mods.is_empty() { "game" } else { "game, with the actor files of the mods given" }).into())
        .with("seed", seed_json)
        .with("never_judged", Json::strs(NEVER))
        .with("game_data_list", list)
        .with("version_flags", flags)
        .with("sums", sums(&all, &c, o.all, bad, read))
        .with("maps", Json::Arr(maps))
        .with("rows", Json::Arr(all));
    if o.all {
        out.put("no_actor", Json::Arr(gone));
    }
    said_code(out, code)
}

pub struct Collected<'a> {
    pub c: Ctx<'a>,
    pub rows: Vec<Json>,
    pub maps: Vec<Json>,
    pub flags: Json,
    pub list: Json,
}

pub struct Loaded {
    pub defs: Vec<Def>,
    pub book: BM<String, Mapped>,
    pub lost: BM<String, String>,
}

pub fn load(lib: &mut Library, names: &Names, extra: &[String], times: &mut Vec<(String, f64)>) -> Loaded {
    let defs: Vec<Def> = lib.defs.iter().filter(|d| !d.variant).cloned().collect();
    let began: std::time::Instant = std::time::Instant::now();
    let mut book: BM<String, Mapped> = BM::new();
    let mut lost: BM<String, String> = BM::new();
    for m in defs.iter().map(|d| &d.base).chain(extra) {
        if !book.contains_key(m) && !lost.contains_key(m) {
            match mapped(lib, names, m) {
                Ok(x) => {
                    book.insert(m.clone(), x);
                }
                Err(e) => {
                    lost.insert(m.clone(), e.to_string());
                }
            }
        }
    }
    times.push(("(actors of every map)".to_string(), began.elapsed().as_secs_f64()));
    Loaded { defs, book, lost }
}

pub fn maps_with(book: &BM<String, Mapped>, label: &str) -> Vec<String> {
    book.iter().filter(|(_, m)| m.labels.values().any(|l| l.contains(label))).map(|(k, _)| k.clone()).collect()
}

pub fn collect<'a>(lib: &mut Library, names: &'a Names, one: Option<Vec<String>>, chosen: &Option<Chosen>, only: Option<&str>, times: &mut Vec<(String, f64)>) -> Ask<Collected<'a>> {
    let all: Vec<String> = lib.defs.iter().filter(|d| !d.variant).map(|d| d.base.clone()).collect();
    let want: Vec<String> = one.unwrap_or(all);
    let loaded: Loaded = load(lib, names, &want, times);
    collect_from(lib, names, loaded, want, chosen, only, times)
}

pub fn collect_from<'a>(lib: &mut Library, names: &'a Names, loaded: Loaded, want: Vec<String>, chosen: &Option<Chosen>, only: Option<&str>, times: &mut Vec<(String, f64)>) -> Ask<Collected<'a>> {
    let ents: BM<String, String> = entrances()?;
    let Loaded { defs, book, lost } = loaded;
    let grouped: Groups = groups(&defs);
    let (got, list_info): (Res<Db>, Json) = vf::load(&mut lib.fs);
    let list: Option<Db> = got.ok();
    let (versions, flags): (BM<String, Json>, Json) = vf::of_groups(&grouped, &vf::doors()?, list.as_ref());
    let c: Ctx = Ctx { names, checks: checks(&names.entries, &names.logic), groups: grouped, book, items: items(chosen), versions };
    let mut all: Vec<Json> = Vec::new();
    let mut maps: Vec<Json> = Vec::new();
    for map in &want {
        let began: std::time::Instant = std::time::Instant::now();
        let Some(m) = c.book.get(map) else {
            maps.push(Json::obj().with("map", map.as_str().into()).with("read", false.into()).with("why", lost.get(map).map(String::as_str).unwrap_or("").into()));
            continue;
        };
        let land: Result<Land, String> = land_of(lib, map, m).and_then(|(l, why)| why.map_or(Ok(l), Err));
        let things: Vec<Target> = m.placed.iter().map(|p| p.target.clone()).collect();
        let nav: Option<&Nav> = land.as_ref().ok().and_then(|l| l.nav.as_ref());
        let here: Vec<Ent> = ents_of(m, nav, &ents);
        let read = |t: &Target| match &land {
            Ok(l) => geo(&Scene { solid: &l.solid, nav: l.nav.as_ref(), things: &things, play: None }, t),
            Err(why) => Geo { facts: facts::lost(&format!("the map's collision can't be opened: {why}")).into_iter().chain([("on_mesh", facts::fact(NOT_READ, why))]).collect(), patch: Json::Null, id: None },
        };
        let got: Vec<Json> = rows_of(&c, map, m, &read, &here, only);
        let mut notes: Vec<String> = land.as_ref().map(|l| l.wall_lines().into_iter().chain(l.notes.iter().cloned()).collect()).unwrap_or_default();
        notes.dedup();
        let more: usize = notes.len().saturating_sub(10);
        notes.truncate(10);
        maps.push(Json::obj().with("map", map.as_str().into()).with("read", land.is_ok().into()).with("why", land.as_ref().err().map(String::as_str).unwrap_or("").into()).with("rows", Json::Int(got.len() as i64)).with("notes", Json::strs(notes.iter().map(String::as_str))).with("more_notes", Json::Int(more as i64)));
        all.extend(got);
        times.push((map.clone(), began.elapsed().as_secs_f64()));
    }
    Ok(Collected { c, rows: all, maps, flags, list: list_info })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(t: &str) -> Opts {
        Opts::parse(&t.split_whitespace().map(str::to_string).collect::<Vec<String>>()).unwrap()
    }

    #[test]
    fn never_judged_names_what_is_still_never_judged_and_no_longer_says_the_files_lack_walls() {
        let all: String = NEVER.join(" | ");
        assert!(!all.contains("walls the files lack"), "{all}");
        for w in ["object layer", "bone", "mesh bodies with no box", "held walls beyond their copy", "area's void", "terrain's void tag"] {
            assert!(all.contains(w), "{w} missing from {all}");
        }
    }

    fn bad_row(r: &Json) -> bool {
        [("buried", YES), ("walled_in", YES), ("outside", YES), ("floor", NO)].iter().any(|(k, a)| answer(r, k) == *a)
    }

    fn g<'a>(r: &'a Json, k: &str) -> &'a str {
        r.get(k).and_then(Json::as_str).unwrap_or("")
    }

    fn named(names: &mut Names, who: &[&str]) -> Vec<usize> {
        who.iter()
            .map(|w| {
                names.entries.push(Entry { name: w.to_string(), ..Entry::default() });
                names.entries.len() - 1
            })
            .collect()
    }

    fn book(names: &Names, map: &str, list: &[(u64, &str, V3, &[usize])]) -> Mapped {
        let placed: Vec<Placed> = list.iter().map(|(h, a, p, r)| Placed { target: Target { hash: *h, actor: a.to_string(), at: *p, ..Target::default() }, rows: r.to_vec(), from: "game".to_string() }).collect();
        index(names, map, placed)
    }

    fn pairs(c: &Ctx, map: &str, label: &str) -> Vec<(String, String)> {
        let m: &Mapped = &c.book[map];
        let t: &Target = &m.placed.iter().find(|p| p.rows.iter().any(|k| label_of(&c.names.entries[*k], &c.names.logic) == label)).unwrap().target;
        let mut out: Vec<(String, String)> = same_spot(c, map, m, t, label).iter().map(|j| (g(j, "with").to_string(), g(j, "how").to_string())).collect();
        out.sort();
        out
    }

    fn made_up() -> (Names, Vec<usize>) {
        let mut names: Names = Names::load().ok().unwrap();
        let mut e: Vec<usize> = named(&mut names, &["Fake Pot One", "Fake Pot Two", "Fake Pot Three", "Fake Pot Four", "Fake Pot Far", "Fake Ghost", "Fake Data Pot"]);
        names.entries.push(Entry { file: TRACKER, name: "tracker".to_string(), ootr: "Fake Tracker Name".to_string(), ..Entry::default() });
        e.push(names.entries.len() - 1);
        (names, e)
    }

    fn world<'a>(names: &'a Names, e: &[usize], items: Option<BM<String, String>>) -> Ctx<'a> {
        let adult: Mapped = book(names, "Fake_Adult", &[(1, "Obj_Pot", [0.0; 3], &[e[0], e[2]]), (2, "Obj_Pot", [0.1, 0.0, 0.0], &[e[1]]), (3, "Obj_Pot", [0.4, 0.0, 0.0], &[e[4]]), (7, "Obj_Jar", [0.0; 3], &[]), (11, "Obj_Pot", [10.0, 0.0, 0.0], &[e[6], e[7]])]);
        let other: Mapped = book(names, "Fake_Adult_Alternative", &[(9, "Obj_Pot", [0.2, 0.0, 0.0], &[e[3]]), (8, "Obj_Pot", [30.0, 0.0, 0.0], &[]), (10, "Obj_Pot", [0.0, 0.0, -0.45], &[e[0]])]);
        let mut book: BM<String, Mapped> = BM::new();
        book.insert("Fake_Adult".to_string(), adult);
        book.insert("Fake_Adult_Alternative".to_string(), other);
        let mut groups: Groups = Groups::new();
        groups.insert(("Fake".to_string(), "adult"), vec!["Fake_Adult".to_string(), "Fake_Adult_Alternative".to_string()]);
        Ctx { names, checks: checks(&names.entries, &names.logic), groups, book, items, versions: BM::new() }
    }

    #[test]
    fn a_pair_is_the_same_actor_with_two_checks_one_within_a_hair_or_the_same_in_another_version() {
        let (names, e): (Names, Vec<usize>) = made_up();
        let c: Ctx = world(&names, &e, None);
        let how = |h: &str| h.to_string();
        assert_eq!(
            pairs(&c, "Fake_Adult", "Fake Pot One"),
            vec![
                ("Fake Pot Four".to_string(), how("the same actor name within 0.5 in another version")),
                ("Fake Pot Three".to_string(), how("the same actor")),
                ("Fake Pot Two".to_string(), how("within 0.15 on the same map")),
            ]
        );
        assert_eq!(pairs(&c, "Fake_Adult", "Fake Pot Three").len(), 4);
        assert_eq!(pairs(&c, "Fake_Adult", "Fake Pot Far").iter().map(|p| p.0.as_str()).collect::<Vec<&str>>(), vec!["Fake Pot Four"]);
        assert_eq!(pairs(&c, "Fake_Adult_Alternative", "Fake Pot Four").iter().map(|p| p.0.as_str()).collect::<Vec<&str>>(), vec!["Fake Pot Far", "Fake Pot One", "Fake Pot Three", "Fake Pot Two"]);
    }

    #[test]
    fn a_tracker_row_and_a_data_row_on_one_actor_are_two_names_not_a_pair_and_a_check_never_pairs_with_itself() {
        let (names, e): (Names, Vec<usize>) = made_up();
        let c: Ctx = world(&names, &e, None);
        assert_eq!(pairs(&c, "Fake_Adult", "Fake Data Pot"), vec![("Fake Tracker Name".to_string(), TWO_NAMES.to_string())]);
        assert_eq!(pairs(&c, "Fake_Adult", "Fake Tracker Name"), vec![("Fake Data Pot".to_string(), TWO_NAMES.to_string())]);
        assert!(pairs(&c, "Fake_Adult", "Fake Pot One").iter().all(|p| p.0 != "Fake Pot One"));
        assert!(pairs(&c, "Fake_Adult_Alternative", "Fake Pot One").iter().all(|p| p.0 != "Fake Pot One"));
        assert!(pairs(&c, "Fake_Adult", "Fake Pot One").iter().any(|p| p.1 == SAME_ACTOR));
    }

    #[test]
    fn a_row_is_one_check_of_one_actor_and_says_where_else_it_is() {
        let (names, e): (Names, Vec<usize>) = made_up();
        let c: Ctx = world(&names, &e, None);
        let m: &Mapped = &c.book["Fake_Adult"];
        let geo = |_: &Target| Geo { facts: vec![("floor", facts::fact(YES, "x"))], patch: Json::Null, id: None };
        let got: Vec<Json> = rows_of(&c, "Fake_Adult", m, &geo, &[], None);
        let who: Vec<(&str, &str)> = got.iter().map(|r| (g(r, "check"), g(r, "hash"))).collect();
        assert_eq!(who, vec![("Fake Pot One", "1"), ("Fake Pot Three", "1"), ("Fake Pot Two", "2"), ("Fake Pot Far", "3"), ("Fake Data Pot", "11"), ("Fake Tracker Name", "11")]);
        let one: &Json = &got[0];
        assert_eq!(one.get("maps").and_then(Json::as_arr).map(|a| a.len()), Some(1));
        assert!(one.get("item").is_none());
    }

    #[test]
    fn a_start_position_gets_a_row_with_the_same_facts_and_says_where_it_is_wrong() {
        use crate::rules::made::{cube, floor as flat};
        use crate::solid::Solid;
        let (names, e): (Names, Vec<usize>) = made_up();
        let mut c: Ctx = world(&names, &e, None);
        let spots: [(u64, V3); 4] = [(21, [0.0, 0.0, 0.0]), (22, [0.0, -5.0, 10.0]), (23, [0.0, 1.0, 20.0]), (24, [60.0, 0.0, 0.0])];
        let mut list: Vec<(u64, &str, V3, &[usize])> = spots.iter().map(|(h, p)| (*h, "StartPos", *p, &[][..])).collect();
        list.push((25, "Obj_Pot", [0.0, 0.0, 0.0], &e[..1]));
        c.book.insert("Fake_Start".to_string(), book(&names, "Fake_Start", &list));
        let mut s: Solid = Solid::default();
        flat(&mut s, 30.0, 0.0, crate::body::YES);
        cube(&mut s, [-3.0, 0.0, 17.0], [3.0, 3.0, 23.0], 99);
        let things: Vec<Target> = c.book["Fake_Start"].placed.iter().map(|p| p.target.clone()).collect();
        let read = |t: &Target| geo(&Scene { solid: &s, nav: None, things: &things, play: None }, t);
        let got: Vec<Json> = rows_of(&c, "Fake_Start", &c.book["Fake_Start"], &read, &[], None);
        let starts: Vec<&Json> = got.iter().filter(|r| g(r, "check") == START).collect();
        assert_eq!(starts.iter().map(|r| g(r, "hash")).collect::<Vec<&str>>(), ["21", "22", "23", "24"]);
        assert!(starts.iter().all(|r| g(r, "kind") == "start" && g(r, "map") == "Fake_Start" && r.get("stands").and_then(Json::as_bool) == Some(true) && FACTS.iter().all(|k| r.get(k).is_some())));
        let is = |i: usize, k: &str| answer(starts[i], k);
        assert_eq!((is(0, "floor"), is(0, "buried"), is(0, "outside")), (YES.to_string(), NO.to_string(), NO.to_string()));
        assert_eq!(is(1, "floor"), NO);
        assert_eq!(is(2, "buried"), YES);
        assert_eq!(is(3, "outside"), YES);
        assert!(bad_row(starts[1]) && bad_row(starts[2]) && bad_row(starts[3]) && !bad_row(starts[0]));
        assert!(got.iter().any(|r| g(r, "check") == "Fake Pot One"));
        let only: Vec<Json> = rows_of(&c, "Fake_Start", &c.book["Fake_Start"], &read, &[], Some("Fake Pot One"));
        assert!(only.iter().all(|r| g(r, "check") == "Fake Pot One") && !only.is_empty());
        let start_only: Vec<Json> = rows_of(&c, "Fake_Start", &c.book["Fake_Start"], &read, &[], Some(START));
        assert_eq!(start_only.len(), 4);
        assert!(sums(&got, &c, false, 0, 1).get("rows").and_then(Json::as_i64) == Some(got.len() as i64));
    }

    #[test]
    fn on_the_game_every_start_position_of_a_map_has_a_row_and_the_numbers_are_printed() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let o: Opts = opts("audit KokiriForest_Child");
        let mut s: Shelf = Shelf::open(&o).ok().unwrap();
        let said: Said = run(&mut s, &o).ok().unwrap();
        let rows: &[Json] = said.json.get("rows").and_then(Json::as_arr).unwrap();
        let starts: Vec<&Json> = rows.iter().filter(|r| g(r, "check") == START).collect();
        let want: usize = target::targets(&mut s.lib, &s.names, "KokiriForest_Child").unwrap().iter().filter(|t| t.actor == START).count();
        for r in &starts {
            println!("{} at {} floor {} buried {} outside {} walled_in {}", g(r, "hash"), r.get("at").unwrap(), answer(r, "floor"), answer(r, "buried"), answer(r, "outside"), answer(r, "walled_in"));
        }
        println!("{} start positions, {} rows", want, starts.len());
        assert!(want > 0 && starts.len() == want);
    }

    #[test]
    fn the_audit_of_a_map_with_air_walls_says_which_it_boxed() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let o: Opts = opts("audit InsideTheDekuTree");
        let mut s: Shelf = Shelf::open(&o).ok().unwrap();
        let said: Said = run(&mut s, &o).ok().unwrap();
        let maps: &[Json] = said.json.get("maps").and_then(Json::as_arr).unwrap();
        let notes: Vec<&str> = maps.iter().flat_map(|m| m.get("notes").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str)).collect();
        assert!(notes.iter().any(|n| n.starts_with("air walls: ") && n.contains("boxed from their packs") && n.contains("PushAirWall_DoorFront")), "{notes:?}");
    }

    #[test]
    fn the_seed_gives_the_item_of_a_check_and_null_when_it_has_none() {
        let (names, e): (Names, Vec<usize>) = made_up();
        let items: BM<String, String> = [("Fake Pot One".to_string(), "Bombs".to_string())].into_iter().collect();
        let c: Ctx = world(&names, &e, Some(items));
        let m: &Mapped = &c.book["Fake_Adult"];
        let geo = |_: &Target| Geo { facts: Vec::new(), patch: Json::Null, id: None };
        let got: Vec<Json> = rows_of(&c, "Fake_Adult", m, &geo, &[], None);
        let item = |k: &str| got.iter().find(|r| g(r, "check") == k).and_then(|r| r.get("item").cloned());
        assert_eq!(item("Fake Pot One"), Some(Json::from("Bombs")));
        assert_eq!(item("Fake Pot Two"), Some(Json::Null));
        let none: Ctx = world(&names, &e, None);
        assert!(rows_of(&none, "Fake_Adult", &none.book["Fake_Adult"], &geo, &[], None).iter().all(|r| r.get("item").is_none()));
    }

    #[test]
    fn a_check_no_map_holds_gets_a_row_with_no_map_and_is_counted() {
        let (names, e): (Names, Vec<usize>) = made_up();
        let mut c: Ctx = world(&names, &e, None);
        let some = |h: &[&str]| Check { hashes: h.iter().map(|x| x.to_string()).collect(), keepers: BS::new(), files: BS::new(), kinds: BS::new() };
        c.checks = [("Fake Pot One".to_string(), some(&["1"])), ("Fake Ghost".to_string(), some(&["500", "501"])), ("Fake Empty".to_string(), some(&[]))].into_iter().collect();
        let seen: BS<String> = ["Fake Pot One".to_string()].into_iter().collect();
        let got: Vec<Json> = unplaced(&c, &seen);
        assert_eq!(got.len(), 1);
        assert_eq!((g(&got[0], "check"), got[0].get("map"), got[0].get("maps").and_then(Json::as_arr).map(|a| a.len())), ("Fake Ghost", Some(&Json::Null), Some(0)));
        let s: Json = sums(&got, &c, true, 0, 2);
        assert_eq!((s.get("checks").and_then(Json::as_i64), s.get("checks_with_no_actor").and_then(Json::as_i64), s.get("checks_in_no_map").and_then(Json::as_i64)), (Some(3), Some(1), Some(1)));
        assert!(sums(&got, &c, false, 0, 2).get("checks").is_none());
        let gone: Vec<Json> = no_actor(&c, &seen);
        assert_eq!(gone.iter().map(|r| g(r, "check")).collect::<Vec<&str>>(), ["Fake Empty"]);
        assert_eq!(gone.len() as i64, s.get("checks_with_no_actor").and_then(Json::as_i64).unwrap());
        assert!(g(&gone[0], "why").contains("no actor is known"));
    }

    #[test]
    fn rows_sort_by_map_then_check_then_hash_as_a_number_and_rows_with_no_map_come_last() {
        let row = |m: Option<&str>, c: &str, h: &str| Json::obj().with("map", m.map(Json::from).unwrap_or(Json::Null)).with("check", c.into()).with("hash", h.into());
        let mut v: Vec<Json> = vec![row(None, "a", "1"), row(Some("B"), "a", "10"), row(Some("A"), "z", "10"), row(Some("A"), "z", "2"), row(Some("A"), "b", "99")];
        v.sort_by(order);
        let got: Vec<String> = v.iter().map(|r| format!("{}{}{}", r.get("map").and_then(Json::as_str).unwrap_or("-"), g(r, "check"), g(r, "hash"))).collect();
        assert_eq!(got, vec!["Ab99", "Az2", "Az10", "Ba10", "-a1"]);
    }

    #[test]
    fn what_hangs_wanders_or_only_marks_a_gift_does_not_stand_and_its_facts_are_summed_apart() {
        let k = |v: &[&str]| -> BS<String> { v.iter().map(|x| x.to_string()).collect() };
        for (a, kinds) in [("Enemy_Skulltula_Gold", k(&["gs", "skulltula"])), ("Obj_Kokiri_Beehive_A_01", k(&["beehive"])), ("Npc_Goron_011_Shop_Adult", k(&["shop"])), ("Animal_Cow", k(&["cow"])), ("Animal_Cow_LinkHouse", k(&["cow", "gift"])), ("MapIconFacilityAnchor", k(&["gift"])), ("EventRequestActor", k(&["gift"]))] {
            assert!(unstood(a, &kinds).is_some(), "{a}");
        }
        for (a, kinds) in [("HeartPieceAnchor", k(&["heart_piece"])), ("DestinationAnchor", k(&["gift"])), ("Obj_Pot_A_01", k(&["pot"])), ("Obj_TBox_A_01", k(&["chest"])), ("Npc_Hylia_001_Adult", k(&["gift"])), ("Enemy_Scrub_Business", k(&["scrub"])), ("Obj_Heart_Piece", k(&["heart_piece"]))] {
            assert!(unstood(a, &kinds).is_none(), "{a}");
        }
        let (names, e): (Names, Vec<usize>) = made_up();
        let c: Ctx = world(&names, &e, None);
        let row = |on: bool, a: &str| Json::obj().with("stands", on.into()).with("floor", facts::fact(a, "x"));
        let rows: Vec<Json> = vec![row(true, YES), row(true, NO), row(false, NO), row(false, NOT_READ)];
        let s: Json = sums(&rows, &c, false, 0, 1);
        let at = |g: &str, a: &str| s.get("facts").and_then(|f| f.get(g)).and_then(|f| f.get("floor")).and_then(|f| f.get(a)).and_then(Json::as_i64);
        assert_eq!((at("stands", YES), at("stands", NO), at("does_not_stand", NO), at("does_not_stand", NOT_READ)), (Some(1), Some(1), Some(1), Some(1)));
        assert_eq!((s.get("rows_that_stand").and_then(Json::as_i64), s.get("rows_that_do_not_stand").and_then(Json::as_i64)), (Some(2), Some(2)));
        assert!(!unread_rows(&rows[..3]) && !unread_rows(&rows));
        assert!(unread_rows(&[row(true, NOT_READ)]));
    }

    #[test]
    fn an_unread_fact_in_any_row_is_what_makes_the_exit_3() {
        let ok = |a: &str| Json::obj().with("floor", facts::fact(a, "x")).with("on_mesh", facts::fact(YES, "x"));
        assert!(!unread_rows(&[ok(YES), ok(NO)]));
        assert!(unread_rows(&[ok(YES), ok(NOT_READ)]));
        assert!(unread_rows(&[Json::obj().with("on_mesh", facts::fact(NOT_READ, "x"))]));
        assert!(!unread_rows(&[]));
    }

    #[test]
    fn the_maps_a_check_is_on_are_the_maps_of_its_rows_for_every_check() {
        let (names, e): (Names, Vec<usize>) = made_up();
        let c: Ctx = world(&names, &e, None);
        let geo = |_: &Target| Geo { facts: Vec::new(), patch: Json::Null, id: None };
        let mut rows: BM<String, BS<String>> = BM::new();
        for (map, m) in &c.book {
            for r in rows_of(&c, map, m, &geo, &[], None) {
                rows.entry(g(&r, "check").to_string()).or_default().insert(map.clone());
            }
        }
        assert!(rows.len() >= 6);
        for (label, maps) in &rows {
            assert_eq!(maps_with(&c.book, label).into_iter().collect::<BS<String>>(), *maps, "{label}");
        }
        assert_eq!(maps_with(&c.book, "Fake Pot One"), ["Fake_Adult", "Fake_Adult_Alternative"]);
        assert!(maps_with(&c.book, "Fake Ghost").is_empty());
    }

    #[test]
    fn on_the_game_the_maps_of_every_check_are_the_maps_of_its_rows() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let o: Opts = opts("audit --all");
        let mut s: Shelf = Shelf::open(&o).ok().unwrap();
        let Shelf { lib, names } = &mut s;
        let names: &Names = names;
        let l: Loaded = load(lib, names, &[], &mut Vec::new());
        let c: Ctx = Ctx { names, checks: checks(&names.entries, &names.logic), groups: groups(&l.defs), book: l.book, items: None, versions: BM::new() };
        let geo = |_: &Target| Geo { facts: Vec::new(), patch: Json::Null, id: None };
        let mut rows: BM<String, BS<String>> = BM::new();
        for (map, m) in &c.book {
            for r in rows_of(&c, map, m, &geo, &[], None) {
                rows.entry(g(&r, "check").to_string()).or_default().insert(map.clone());
            }
        }
        assert!(rows.len() > 1000, "{}", rows.len());
        let mut wrong: Vec<String> = Vec::new();
        for label in c.checks.keys() {
            let want: BS<String> = rows.get(label).cloned().unwrap_or_default();
            if maps_with(&c.book, label).into_iter().collect::<BS<String>>() != want {
                wrong.push(label.clone());
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn the_entrances_on_a_patch_say_yes_no_or_not_read_and_never_an_empty_list_for_what_was_not_placed() {
        let ent = |p: Option<u32>| Ent { name: "E".to_string(), hash: "1".to_string(), patch: p };
        let at = |e: &[Ent], id: Option<u32>| entrances_on(e, id);
        let a = |j: &Json| answer(&Json::obj().with("x", j.clone()), "x");
        assert_eq!(a(&at(&[ent(Some(1)), ent(None)], Some(1))), YES);
        assert_eq!(a(&at(&[ent(None)], Some(1))), NOT_READ);
        assert_eq!(a(&at(&[ent(Some(2))], Some(1))), NO);
        assert_eq!(a(&at(&[], Some(1))), NO);
        assert_eq!(a(&at(&[ent(Some(1))], None)), NOT_READ);
        let j: Json = at(&[ent(Some(1)), ent(None)], Some(1));
        assert_eq!((j.get("found").and_then(Json::as_arr).map(|f| f.len()), j.get("not_on_mesh").and_then(Json::as_i64)), (Some(1), Some(1)));
    }

    #[test]
    fn on_the_game_a_row_never_says_no_entrance_where_an_entrance_actor_has_no_mesh_under_it() {
        let Some(s) = said_for("audit KakarikoVillage_Adult") else {
            return;
        };
        let got: BS<String> = all_rows(&s).iter().map(|r| answer(r, "entrances_on_patch")).collect();
        assert!(!got.contains(NO), "{got:?}");
        assert!(got.contains(NOT_READ), "{got:?}");
    }

    fn said_for(t: &str) -> Option<Said> {
        std::env::var(crate::opts::ENV).ok()?;
        let o: Opts = opts(t);
        let mut s: Shelf = Shelf::open(&o).ok().unwrap();
        Some(run(&mut s, &o).ok().unwrap())
    }

    fn row_of<'a>(s: &'a Said, check: &str) -> &'a Json {
        s.json.get("rows").and_then(Json::as_arr).unwrap().iter().find(|r| g(r, "check") == check).unwrap()
    }

    fn all_rows(s: &Said) -> &[Json] {
        s.json.get("rows").and_then(Json::as_arr).unwrap()
    }

    #[test]
    fn a_chest_set_into_a_house_wall_is_not_read_as_buried_and_has_a_floor_and_a_clear_line() {
        let Some(s) = said_for("audit KokiriForest_Child") else {
            return;
        };
        assert_eq!(s.code, Some(3));
        for c in ["KF Midos Top Left Chest", "KF Midos Bottom Right Chest"] {
            let r: &Json = row_of(&s, c);
            let near: &Json = r.get("nearest").unwrap();
            assert_eq!((answer(r, "floor"), answer(r, "buried"), answer(r, "outside")), (YES.to_string(), NOT_READ.to_string(), NO.to_string()), "{c}");
            assert!(near.get("distance").and_then(Json::as_f64).is_some_and(|d| d <= 6.0), "{c}");
        }
        let top: &Json = row_of(&s, "KF Midos Top Left Chest");
        assert_eq!((answer(top, "walled_in"), top.get("nearest").and_then(|n| n.get("clear")).and_then(Json::as_bool)), (NO.to_string(), Some(true)));
    }

    #[test]
    fn kakariko_adult_gives_its_nine_pot_pairs_and_the_pots_of_the_other_version() {
        let Some(s) = said_for("audit KakarikoVillage_Adult") else {
            return;
        };
        let mut two: BS<(String, String)> = BS::new();
        let mut other: BS<String> = BS::new();
        for r in all_rows(&s) {
            for p in r.get("same_spot").and_then(Json::as_arr).unwrap() {
                let with: &str = g(p, "with");
                if g(p, "how") == TWO_NAMES && with.contains("Pot") && g(r, "check").contains("Pot") {
                    let mut k: [&str; 2] = [g(r, "check"), with];
                    k.sort();
                    two.insert((k[0].to_string(), k[1].to_string()));
                }
                if g(p, "map") == "KakarikoVillage_Adult_Alternative" && is_pot(g(r, "check")) {
                    other.insert(g(r, "check").to_string());
                }
            }
        }
        assert_eq!(two.len(), 9, "{two:?}");
        assert_eq!(other.len(), 16, "{other:?}");
    }

    #[test]
    fn the_spirit_temple_lobby_remake_pots_come_out_as_three_pairs() {
        let Some(s) = said_for("audit SpiritTemple") else {
            return;
        };
        let mut got: BS<(String, String)> = BS::new();
        // The remake lobby pots are Spirit Temple Lobby Pot 2 to 7 (Pot 1 is the N64 pot).
        let remake = |n: &str| (2..=7).any(|i| n == format!("Spirit Temple Lobby Pot {i}"));
        for r in all_rows(&s).iter().filter(|r| remake(g(r, "check"))) {
            for p in r.get("same_spot").and_then(Json::as_arr).unwrap().iter().filter(|p| g(p, "how") == "within 0.15 on the same map" && remake(g(p, "with"))) {
                let mut k: [&str; 2] = [g(r, "check"), g(p, "with")];
                k.sort();
                got.insert((k[0].to_string(), k[1].to_string()));
            }
        }
        let want: BS<(String, String)> = [(1, 3), (2, 4), (5, 6)].iter().map(|(a, b)| (format!("Spirit Temple Lobby Pot {}", a + 1), format!("Spirit Temple Lobby Pot {}", b + 1))).collect();
        assert_eq!(got, want);
    }

    fn risks(r: &Json) -> Vec<&str> {
        r.get("risk").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).collect()
    }

    #[test]
    fn a_check_of_one_version_is_flagged_and_a_rule_that_names_the_flag_clears_the_second_fact() {
        let (names, e): (Names, Vec<usize>) = made_up();
        let mut c: Ctx = world(&names, &e, None);
        let some = |h: &[&str]| Check { hashes: h.iter().map(|x| x.to_string()).collect(), keepers: BS::new(), files: BS::new(), kinds: BS::new() };
        c.checks = [("Only".to_string(), some(&["1"])), ("Both".to_string(), some(&["1", "9"]))].into_iter().collect();
        let none: Json = Json::Arr(Vec::new());
        let pair: Json = Json::obj().with("with", "Other".into()).with("how", SAME_ACTOR.into());
        let names: Json = Json::obj().with("with", "Another".into()).with("how", TWO_NAMES.into());
        assert_eq!(risk(&c, "Fake_Adult", "Only", &none, &[]), [ONE_VERSION]);
        assert_eq!(risk(&c, "Fake_Adult", "Both", &none, &[]), Vec::<String>::new());
        assert_eq!(risk(&c, "Fake_Adult", "Both", &none, &[pair.clone(), names]), ["pair_of Other (the same actor)"]);
        assert_eq!(risk(&c, "Nowhere", "Only", &none, &[]), Vec::<String>::new());
        c.versions.insert("Fake_Adult".to_string(), Json::obj().with("name", "Flag_X".into()));
        assert_eq!(risk(&c, "Fake_Adult", "Only", &none, &[pair]), [ONE_VERSION, "pair_of Other (the same actor)", NO_FLAG_IN_RULE]);
        assert_eq!(risk(&c, "Fake_Adult", "Only", &Json::strs(["is_adult"]), &[]), [ONE_VERSION, NO_FLAG_IN_RULE]);
        assert_eq!(risk(&c, "Fake_Adult", "Only", &Json::strs(["is_adult and Flag_X"]), &[]), [ONE_VERSION]);
        assert_eq!(risk(&c, "Fake_Adult", "Both", &Json::strs(["is_adult"]), &[]), Vec::<String>::new());
    }

    #[test]
    fn a_version_whose_map_was_not_read_is_named_in_the_risk_and_in_the_exit_code() {
        let (names, e): (Names, Vec<usize>) = made_up();
        let mut c: Ctx = world(&names, &e, None);
        let some = |h: &[&str]| Check { hashes: h.iter().map(|x| x.to_string()).collect(), keepers: BS::new(), files: BS::new(), kinds: BS::new() };
        c.checks = [("Only".to_string(), some(&["1"]))].into_iter().collect();
        let none: Json = Json::Arr(Vec::new());
        assert_eq!(risk(&c, "Fake_Adult", "Only", &none, &[]), [ONE_VERSION]);
        c.book.remove("Fake_Adult_Alternative");
        assert_eq!(risk(&c, "Fake_Adult", "Only", &none, &[]), ["version_not_read:Fake_Adult_Alternative"]);
        let row = |risk: &[&str], formula: &str| Json::obj().with("stands", true.into()).with("risk", Json::strs(risk.iter().copied())).with("version_flag", Json::obj().with("formula", formula.into()));
        assert!(unread_rows(&[row(&["version_not_read:X"], "A")]));
        assert!(unread_rows(&[row(&[], NOT_READ)]));
        assert!(!unread_rows(&[row(&["pair_of X"], "A")]));
    }

    #[test]
    fn kakariko_s_nineteen_pot_rows_and_its_grass_carry_the_risk_facts_and_a_chest_in_midos_house_none() {
        let Some(old) = said_for("audit KakarikoVillage_Adult") else {
            return;
        };
        let Some(new) = said_for("audit KakarikoVillage_Adult_Alternative") else {
            return;
        };
        let v = |r: &Json, k: &str| r.get("version_flag").and_then(|f| f.get(k)).and_then(Json::as_str).unwrap_or("").to_string();
        let mut pots: usize = 0;
        let mut paired: usize = 0;
        for (s, when) in [(&old, "absent"), (&new, "present")] {
            for r in all_rows(s).iter().filter(|r| is_pot(g(r, "check"))) {
                let k: Vec<&str> = risks(r);
                assert!(!k.contains(&ONE_VERSION), "{} {k:?}", g(r, "check"));
                assert_eq!((v(r, "name"), v(r, "when")), ("Sequence_IsAlternative_KakarikoAdult".to_string(), when.to_string()), "{}", g(r, "check"));
                pots += 1;
                paired += usize::from(k.iter().any(|x| x.starts_with(PAIR_OF)));
            }
        }
        assert_eq!((pots, paired), (38, 36));
        let grass: Vec<&str> = risks(row_of(&old, "Kak Outside Impa's House Adult Grass 1"));
        assert!(grass.contains(&ONE_VERSION) && grass.contains(&NO_FLAG_IN_RULE), "{grass:?}");
        assert_eq!(v(row_of(&old, "Kak Outside Impa's House Adult Grass 1"), "formula"), "NOT Sequence_IsChildhood AND SageOfShadow_Kakariko_Burning");
        let zd: Option<Said> = said_for("audit ZoraDomain_Adult_Alternative");
        if let Some(z) = zd {
            let r: &Json = row_of(&z, "ZD (Complete Water Temple) Near Diving Minigame Adult Pot 1");
            assert_eq!((v(r, "name"), v(r, "when"), v(r, "formula")), ("Sequence_IsAlternative_ZoraDomainAdult".to_string(), "present".to_string(), "NOT Sequence_IsChildhood AND SageOfWater_IsCompleted_Exp".to_string()));
        }
        let Some(kf) = said_for("audit KokiriForest_Child") else {
            return;
        };
        for c in ["KF Midos Top Left Chest", "KF Midos Bottom Right Chest"] {
            assert!(risks(row_of(&kf, c)).is_empty(), "{c}");
            assert!(row_of(&kf, c).get("version_flag").is_none());
        }
    }

    fn is_pot(c: &str) -> bool {
        c.ends_with("Pot") || c.contains(" Pot ")
    }

    fn disagree(r: &Json) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (k, bad) in [("floor", NO), ("buried", YES), ("outside", YES), ("walled_in", YES), ("nearest", NO), ("on_mesh", NO)] {
            if answer(r, k) == bad {
                out.push(format!("{k} {bad}"));
            }
        }
        if r.get("nearest").and_then(|n| n.get("clear")).and_then(Json::as_bool) == Some(false) {
            out.push("nearest clear false".to_string());
        }
        out
    }

    fn unread(r: &Json) -> Vec<&'static str> {
        FACTS.iter().copied().filter(|k| answer(r, k) == NOT_READ).collect()
    }

    #[test]
    fn the_known_answers_are_read_and_the_false_alarms_are_printed_and_a_pair_not_flagged_fails() {
        if std::env::var(crate::opts::ENV).is_err() {
            println!("SKIPPED: the known answers need the game files in OOTRR_ROMFS");
            return;
        }
        let known: Json = parse(include_str!("../known.json")).unwrap();
        let list: &[Json] = known.get("entries").and_then(Json::as_arr).unwrap();
        let kind_count = |k: &str| list.iter().filter(|e| g(e, "kind") == k).count();
        assert_eq!((kind_count("pair"), kind_count("stands"), kind_count("flagged")), (24, 5, 5));
        let mut said: BM<String, Said> = BM::new();
        let (mut good, mut alarms, mut flagged, mut caught): (usize, usize, usize, usize) = (0, 0, 0, 0);
        let mut missed: Vec<String> = Vec::new();
        for e in list {
            let (kind, map, check): (&str, &str, &str) = (g(e, "kind"), g(e, "map"), g(e, "check"));
            if !said.contains_key(map) {
                said.insert(map.to_string(), said_for(&format!("audit {map}")).unwrap());
            }
            let hash: &str = g(e, "hash");
            let r: Option<&Json> = all_rows(&said[map]).iter().find(|r| g(r, "check") == check && (hash.is_empty() || g(r, "hash") == hash));
            let Some(r) = r else {
                missed.push(format!("NO ROW {map} {check}"));
                continue;
            };
            let bad: Vec<String> = disagree(r);
            let risk: Vec<&str> = risks(r);
            match kind {
                "stands" => {
                    good += 1;
                    alarms += usize::from(!bad.is_empty());
                    println!("KNOWN stands | {map} | {check} | disagrees {bad:?} | not_read {:?}", unread(r));
                }
                "flagged" => {
                    flagged += 1;
                    caught += usize::from(!bad.is_empty() || !risk.is_empty());
                    println!("KNOWN flagged | {map} | {check} | disagrees {bad:?} | risk {risk:?}");
                }
                _ => {
                    let want: String = format!("{PAIR_OF}{}", g(e, "with"));
                    let ok: bool = risk.iter().any(|x| x.starts_with(&want));
                    println!("KNOWN pair | {map} | {check} | {} | {}", g(e, "with"), if ok { "flagged" } else { "NOT FLAGGED" });
                    if !ok {
                        missed.push(format!("{map} | {check} | {want}"));
                    }
                }
            }
        }
        println!("KNOWN false alarms {alarms} of {good} known-good checks, {:.0} per 100; flagged cases caught {caught} of {flagged}", alarms as f64 * 100.0 / good.max(1) as f64);
        assert!(good >= 5 && flagged >= 5, "{good} {flagged}");
        assert!(missed.is_empty(), "{missed:?}");
    }

    #[test]
    fn the_spirit_temple_lobby_pots_are_pairs_in_the_risk_list() {
        let Some(s) = said_for("audit SpiritTemple") else {
            return;
        };
        for i in 1..=6 {
            let k: Vec<&str> = risks(row_of(&s, &format!("Spirit Temple Lobby Pot {}", i + 1)));
            assert!(k.iter().any(|x| x.starts_with(PAIR_OF) && x.contains("Lobby Pot")), "{i} {k:?}");
        }
    }

    #[test]
    fn a_map_with_a_terrain_mesh_and_no_grid_is_read_only_where_the_origin_guess_is_supported() {
        let Some(s) = said_for("audit FireTemple") else {
            return;
        };
        assert!(all_rows(&s).len() > 50);
        let m: &Json = s.json.get("maps").and_then(Json::as_arr).and_then(|m| m.first()).unwrap();
        assert_eq!(g(m, "why"), "");
        assert!(m.get("notes").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).any(|n| n.starts_with("terrain origin guessed at 0 0 0, supported by ")), "{m:?}");
        let lost: Vec<String> = all_rows(&s).iter().filter(|r| stands(r) && answer(r, "floor") == NOT_READ).map(|r| g(r, "check").to_string()).collect();
        assert!(lost.len() <= 2, "{lost:?}");
        let Some(t) = said_for("audit WaterTemple") else {
            return;
        };
        let odd: Vec<String> = all_rows(&t).iter().filter(|r| stands(r)).flat_map(|r| FACTS.iter().filter(|k| answer(r, k) == NOT_READ).map(|k| format!("{} {k}: {}", g(r, "check"), r.get(k).map(Json::to_string).unwrap_or_default())).collect::<Vec<String>>()).collect();
        assert_eq!(t.code, Some(0), "{odd:?}");
        assert!(all_rows(&t).len() > 40);
        assert!(all_rows(&t).iter().all(|r| answer(r, "floor") != NOT_READ));
    }

    #[test]
    fn a_map_with_no_walk_mesh_is_not_read_and_the_exit_is_3_and_a_wrong_command_is_refused() {
        let Some(s) = said_for("audit BossRushIntervalRoom") else {
            return;
        };
        assert_eq!(s.code, Some(3));
        let why = |r: &Json| r.get("floor").and_then(|f| f.get("why")).and_then(Json::as_str).unwrap_or("").to_string();
        assert!(all_rows(&s).iter().all(|r| answer(r, "on_mesh") == NOT_READ && (answer(r, "floor") != NOT_READ || why(r).contains("first floor under it"))));
        assert!(all_rows(&s).iter().any(|r| answer(r, "floor") == YES));
        for t in ["audit", "audit --all KokiriForest_Child", "audit KokiriForest_Child --open"] {
            let o: Opts = opts(t);
            let mut sh: Shelf = Shelf::open(&o).ok().unwrap();
            assert!(run(&mut sh, &o).is_err(), "{t}");
        }
    }

    #[test]
    #[ignore]
    fn every_map_is_audited_and_the_numbers_are_printed() {
        let o: Opts = opts(&std::env::var("OOTRR_AUDIT_CMD").unwrap_or("audit --all".to_string()));
        let mut s: Shelf = Shelf::open(&o).ok().unwrap();
        let mut times: Vec<(String, f64)> = Vec::new();
        let began: std::time::Instant = std::time::Instant::now();
        let said: Said = timed(&mut s, &o, &mut times).ok().unwrap();
        println!("total {:.1} s, exit {:?}", began.elapsed().as_secs_f64(), said.code);
        for (m, t) in &times {
            println!("TIME {t:.2} {m}");
        }
        let rows: &[Json] = said.json.get("rows").and_then(Json::as_arr).unwrap();
        let chests: Vec<&Json> = rows.iter().filter(|r| g(r, "kind").contains("hest") && answer(r, "floor") != NOT_READ).collect();
        let odd: usize = chests.iter().filter(|r| bad_row(r)).count();
        println!("chests on readable maps {}, bad {}", chests.len(), odd);
        for r in rows.iter().filter(|r| bad_row(r)) {
            println!("BAD {} | {} | {} | {} | buried {} walled_in {} outside {} floor {}", g(r, "map"), g(r, "check"), g(r, "actor"), g(r, "kind"), answer(r, "buried"), answer(r, "walled_in"), answer(r, "outside"), answer(r, "floor"));
        }
        for r in rows.iter().filter(|r| r.get("same_spot").and_then(Json::as_arr).is_some_and(|a| !a.is_empty())) {
            println!("PAIR {} | {} | {}", g(r, "map"), g(r, "check"), r.get("same_spot").map(|x| x.to_string()).unwrap_or_default());
        }
        let gone: usize = said.json.get("no_actor").and_then(Json::as_arr).map(|a| a.len()).unwrap();
        let counted: i64 = said.json.get("sums").and_then(|s| s.get("checks_with_no_actor")).and_then(Json::as_i64).unwrap();
        println!("no_actor {gone}, counted {counted}");
        assert_eq!(gone as i64, counted);
        println!("SUMS {}", said.json.get("sums").map(|x| x.to_string()).unwrap_or_default());
        println!("MAPS {}", said.json.get("maps").map(|x| x.to_string()).unwrap_or_default());
        if let Ok(p) = std::env::var("OOTRR_AUDIT_OUT") {
            std::fs::write(p, said.json.to_string()).unwrap();
        }
    }
}
