use std::collections::BTreeMap as BM;

use ootrr_core::json::Json;
use ootrr_core::rng::Rng;

use crate::air::OTHER_BODIES;
use crate::ask::{every, round};
use crate::audit::{Mapped, load, maps_with};
use crate::boxes;
use crate::cli::{Ask, No, Said, Shelf, choice, said};
use crate::land::Land;
use crate::library::Library;
use crate::mat::{V3, len, sub};
use crate::opts::{MOST, Opts};
use crate::rules::{Body, LEAST_TALL, LEAST_WIDE, LINK, Place, Span, judge, open_way};
use crate::seek::{self, Areas, Blocker, Disc, Ease, FRONT, Landing, OFF, OUTSIDE, Play, Scene, Sort, Stand};
use crate::solid::unit;
use crate::target::{self, Target, checks, hang, vec, yaw};

const MOST_FILE: u64 = 1 << 20;
const SPIDER: &str = "Enemy_Skullwalltula";
const PASSED: [&str; 8] = ["ground", "slope", "head room", "clearance", "edge", "void", "inside", "other actors"];
const DROP_PASSED: &str = "drop: the first floor within the drop is the one Link lands on, and nothing is in the way down";
const WALL_PASSED: [&str; 12] = [
    "wall: stops Link, is seen and doesn't move",
    "wall: upright and flat over the radius",
    "wall: other actors",
    "wall: its height above Link's floor",
    "link: ground",
    "link: slope",
    "link: head room",
    "link: clearance",
    "link: edge",
    "link: void",
    "link: inside",
    "link: other actors",
];
const MOVING_WALL: &str = "wall: stops Link and is seen";
pub const WATER: &str = "unsure: water, which is not read: a place in water, or over it, passes every rule";
pub const LEFT_OUT: &str = "doors, boulders and moving or switched collision were left out (--open), so nothing was checked against them";
const NOT_CHECKED: [&str; 9] = [
    "walked in the game",
    WATER,
    OTHER_BODIES,
    "what the game makes while it runs",
    "lava, quicksand and other ground that hurts or drags",
    "void: only what the collision file marks as void on placed collision and what a dark pit (Obj_Abyss_*) covers is read, not a pit made by a pack's Abyss shape preset, an area that voids, or the terrain's own tag",
    "parts of a map's collision that were not read (the notes name them)",
    "an actor with collision of its own crowds nobody, even when none of it stops Link or it lies on another tile",
    "whether Link can walk there from where he arrives",
];
const SIZED: &str = "the size of other actors: only an enemy has one, from the farthest corner of its box in the game's table and its placement's scale, and a box turned out of level is not covered";
const POINTED: &str = "the size of other actors: every actor, an enemy too, counts by its point only";
const RING: &str = "a hole between the eight points of the ring at the radius, or inside that ring: the radius is over 1";
const NO_TURN: &str = "the turn about the wall's normal, which way its head points";

fn not_checked(sized: bool, radius: f64, lines: &[String]) -> Vec<String> {
    let mut all: Vec<String> = NOT_CHECKED.iter().map(|n| n.to_string()).collect();
    all.push((if sized { SIZED } else { POINTED }).to_string());
    if radius > 1.0 {
        all.push(RING.to_string());
    }
    all.extend(lines.iter().cloned());
    all
}

fn wall_passed(moving: bool) -> [&'static str; 12] {
    let mut all: [&'static str; 12] = WALL_PASSED;
    if moving {
        all[0] = MOVING_WALL;
    }
    all
}

const WITHIN: f64 = 20.0;
const LOW: f64 = 2.0;
const HIGH: f64 = 6.0;
const TRIES: usize = 4000;
const PER: usize = 400;
const SOON: Span = Span { up: 1.5, down: 1.5 };

struct Size {
    name: String,
    wide: f64,
    tall: f64,
    deep: f64,
}

fn size(s: &mut Shelf, who: &str) -> Ask<Size> {
    pick(&s.lib.boxes()?, who)
}

fn table(j: &Json) -> BM<String, Vec<f64>> {
    let sets: Vec<&Json> = j.get("game").into_iter().chain(j.get("mods").and_then(Json::as_arr).unwrap_or(&[])).collect();
    let mut all: BM<String, Vec<f64>> = BM::new();
    for (n, c) in sets.iter().filter_map(|j| j.as_obj()).flatten() {
        let v: Vec<f64> = c.as_arr().unwrap_or(&[]).iter().filter_map(Json::as_arr).flatten().filter_map(Json::as_f64).collect();
        if v.len() == 6 {
            all.insert(n.clone(), v);
        }
    }
    all
}

pub fn reach(j: &Json, all: &mut [Target]) {
    let sizes: BM<String, Vec<f64>> = table(j);
    for t in all.iter_mut() {
        if let Some(v) = sizes.get(&t.actor) {
            t.reach = v[0].abs().max(v[3].abs()).hypot(v[2].abs().max(v[5].abs())) * t.grow.max(1.0);
        }
    }
}

fn pick(j: &Json, who: &str) -> Ask<Size> {
    let all: BM<String, Vec<f64>> = table(j);
    let t: String = who.to_lowercase();
    let full: String = format!("{}{t}", boxes::ENEMY.to_lowercase());
    let Some((name, v)) = all.iter().find(|(n, _)| n.to_lowercase() == t || n.to_lowercase() == full) else {
        let some: Vec<Json> = all.keys().filter(|n| n.to_lowercase().contains(&t)).map(|n| n.as_str().into()).collect();
        return Err(No { msg: format!("{who} is no enemy whose size the game's table holds"), choices: some });
    };
    let top = |i: usize| v[i].abs().max(v[i + 3].abs());
    Ok(Size { name: name.clone(), wide: top(0).max(top(2)).max(LEAST_WIDE), tall: v[4].max(v[4] - v[1]).max(LEAST_TALL), deep: top(0).max(top(1)).max(top(2)).max(LEAST_WIDE) })
}

fn body(s: &mut Shelf, o: &Opts) -> Ask<(Body, String)> {
    let Some(who) = &o.who else {
        return Ok((o.link(), "Link".to_string()));
    };
    let z: Size = size(s, who)?;
    Ok((o.body(Body { radius: z.wide, height: z.tall, ..LINK }), z.name))
}

fn body_json(b: &Body, who: &str) -> Json {
    Json::obj().with("who", who.into()).with("radius", Json::Num(round(b.radius))).with("height", Json::Num(round(b.height))).with("slope", Json::Num(b.slope))
}

fn nav(p: &Place) -> Json {
    p.nav.map(Json::from).unwrap_or(Json::Null)
}

pub fn place_json(p: &Place, f: V3) -> Json {
    let mut j: Json = Json::obj().with("at", vec(p.at)).with("facing", vec(f)).with("yaw", Json::Num(yaw(f))).with("slope", Json::Num(round(p.slope))).with("navmesh", nav(p)).with("patch", Json::Num(p.patch.round()));
    if p.of != 0 {
        j.put("on", p.of.to_string().into());
    }
    if p.moves {
        j.put("moves", true.into());
    }
    j
}

pub fn stand_json(s: &Stand, t: &Target) -> Json {
    place_json(&s.place, s.facing).with("from_target", Json::Num(s.dist)).with("sees_it", s.clear.into()).with("target", t.json())
}

fn refused(t: &Target, why: &str) -> Json {
    t.json().with("why", why.into())
}

fn told(j: Json, sc: &Scene, b: &Body, p: V3, span: Span, why: &str) -> Json {
    let by: Option<Blocker> = seek::blocker(sc, b, p, span, why, b.skip);
    let mut j: Json = j.with("why", seek::told(why, &by).into());
    if let Some(b) = by {
        let hash: Json = if b.of == 0 { Json::Null } else { b.of.to_string().into() };
        j.put("blocker", Json::obj().with("hash", hash).with("actor", b.actor.as_str().into()).with("distance", Json::Num(round(b.far))));
    }
    j
}

fn head(map: &str, passed: &[&str], not: Vec<String>) -> Json {
    Json::obj().with("map", map.into()).with("walked", false.into()).with("passed", Json::strs(passed.iter().copied())).with("not_checked", Json::strs(not.iter().map(String::as_str)))
}

fn note_list(s: &Shelf, land: &Land) -> Vec<String> {
    let mut all: Vec<String> = land.notes.clone();
    if !s.lib.mods.is_empty() {
        all.push("the collision is the game's own: the mods change only the actors".to_string());
    }
    if land.solid.open {
        all.push(LEFT_OUT.to_string());
    }
    all.dedup();
    all
}

fn notes(s: &Shelf, land: &Land) -> Json {
    Json::strs(note_list(s, land).iter().map(String::as_str))
}

fn stand(sc: &Scene, b: &Body, t: &Target, o: &Opts, from: Option<V3>) -> Result<Stand, String> {
    if t.faced() && !o.any_side { seek::front(sc, b, t, &FRONT) } else { seek::beside(sc, b, t, from, Ease { blind: o.blind, any_floor: o.any_floor }) }
}

fn scene<'a>(land: &'a Land, things: &'a [Target]) -> Scene<'a> {
    Scene { solid: &land.solid, nav: land.nav.as_ref(), things, play: None }
}

fn within<'a>(land: &'a Land, things: &'a [Target], p: &'a Play) -> Scene<'a> {
    Scene { play: Some(p), ..scene(land, things) }
}

fn land(s: &mut Shelf, o: &Opts, map: &str) -> Ask<Land> {
    let mut l: Land = crate::audit::land_for(&mut s.lib, &s.names, map)?;
    l.solid.open = o.open;
    Ok(l)
}

fn map_for(s: &mut Shelf, text: &str) -> Ask<(String, String)> {
    let named: Vec<(String, Vec<usize>)> = checks(&s.names, text);
    let mut on: Vec<(String, String)> = Vec::new();
    let book: BM<String, Mapped> = if named.is_empty() { BM::new() } else { load(&mut s.lib, &s.names, &[], &mut Vec::new()).book };
    for (name, _) in &named {
        on.extend(maps_with(&book, name).into_iter().map(|m| (m, name.clone())));
    }
    if on.is_empty() {
        let (hit, _): (Vec<(String, Target)>, Vec<String>) = every(s, &|all| target::find(all, text).rows);
        return match &hit[..] {
            [] => Err(No::from(format!("nothing on any map is called {text}: see the command find"))),
            [(m, t)] => Ok((m.clone(), t.hash.to_string())),
            _ => Err(No { msg: format!("{text} could be {} things: name the map with --map, or one by its hash", hit.len()), choices: hit.iter().take(40).map(|(m, t)| choice(m, t)).collect() }),
        };
    }
    match &on[..] {
        [one] => Ok(one.clone()),
        _ => {
            let msg: String = format!("{text} could be {} checks on {} maps: name the map with --map", named.len(), on.len());
            Err(No { msg, choices: on.iter().take(40).map(|(m, n)| Json::obj().with("map", m.as_str().into()).with("check", n.as_str().into())).collect() })
        }
    }
}

pub fn stand_in(land: &Land, o: &Opts, all: &[Target], t: &Target) -> Result<Stand, String> {
    let play: Play = Play::of(land.nav.as_ref(), all);
    stand(&within(land, all, &play), &o.link(), t, o, None)
}

pub fn stand_of(lib: &mut Library, names: &crate::names::Names, o: &Opts, map: &str, all: &[Target], t: &Target) -> Ask<(Result<Stand, String>, Land)> {
    let mut land: Land = crate::audit::land_for(lib, names, map)?;
    land.solid.open = o.open;
    land.check_points(all);
    land.near(lib, t.at[0], t.at[2]);
    let play: Play = Play::of(land.nav.as_ref(), all);
    let mut got: Result<Stand, String> = stand(&within(&land, all, &play), &o.link(), t, o, None);
    if let Err(e) = &got
        && !o.open
    {
        let mut free: Land = Land::of(lib, map)?;
        free.guess = land.guess;
        free.solid.open = true;
        free.keep = true;
        free.check_points(all);
        free.near(lib, t.at[0], t.at[2]);
        if stand(&within(&free, all, &play), &o.link(), t, o, None).is_ok() {
            got = Err(format!("{e}; it fits once what moves or is switched is out of the way (--open)"));
        }
    }
    Ok((got, land))
}

pub fn near(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    let text: String = o.tail(0);
    let (map, name): (String, String) = match &o.map {
        Some(m) => (s.map(m)?, text),
        None => map_for(s, &text)?,
    };
    let all: Vec<Target> = s.things(&map)?;
    let t: &Target = &all[s.one(&all, &map, &name)?];
    let (got, land): (Result<Stand, String>, Land) = stand_of(&mut s.lib, &s.names, o, &map, &all, t)?;
    let found: bool = got.is_ok();
    let (yes, no): (Vec<Json>, Vec<Json>) = match got {
        Ok(p) => (vec![stand_json(&p, t)], Vec::new()),
        Err(e) => (Vec::new(), vec![refused(t, &e)]),
    };
    said(head(&map, &PASSED, not_checked(false, o.link().radius, &land.wall_lines_of(Some(t.hash)))).with("body", body_json(&o.link(), "Link")).with("places", Json::Arr(yes)).with("refused", Json::Arr(no)).with("notes", notes(s, &land)), found)
}

fn route(from: Option<V3>, at: &[V3]) -> Vec<usize> {
    let start: Vec<V3> = from.into_iter().collect();
    let pts: Vec<V3> = start.iter().chain(at).copied().collect();
    seek::order(&pts).into_iter().filter(|k| *k >= start.len()).map(|k| k - start.len()).collect()
}

pub fn tour(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    let map: String = s.map(&o.words[0])?;
    let all: Vec<Target> = s.things(&map)?;
    let text: String = o.tail(1);
    let found: target::Found = s.rows(&all, &map, &text)?;
    let order: Vec<usize> = route(o.from, &found.rows.iter().map(|i| all[*i].at).collect::<Vec<V3>>()).into_iter().map(|k| found.rows[k]).collect();
    let mut land: Land = land(s, o, &map)?;
    land.check_points(&all);
    let play: Play = Play::of(land.nav.as_ref(), &all);
    let mut last: Option<V3> = o.from;
    let (mut yes, mut no): (Vec<Json>, Vec<Json>) = (Vec::new(), Vec::new());
    let (mut far, mut lost): (f64, usize) = (0.0, 0);
    for t in order.iter().map(|i| &all[*i]) {
        land.near(&mut s.lib, t.at[0], t.at[2]);
        match stand(&within(&land, &all, &play), &o.link(), t, o, last) {
            Ok(p) => {
                far += last.map(|l| len(sub(l, p.place.at))).unwrap_or(0.0);
                last = Some(p.place.at);
                yes.push(stand_json(&p, t).with("stop", Json::Int(yes.len() as i64 + 1)));
            }
            Err(e) => {
                lost += 1;
                no.push(refused(t, &e));
            }
        }
    }
    let ok: bool = !yes.is_empty();
    let sums: Json = Json::obj().with("targets", Json::Int(order.len() as i64)).with("stops", Json::Int(yes.len() as i64)).with("refused", Json::Int(lost as i64)).with("length", Json::Num(round(far)));
    said(head(&map, &PASSED, not_checked(false, o.link().radius, &land.wall_lines())).with("by", found.how.into()).with("body", body_json(&o.link(), "Link")).with("short", (yes.len() < order.len()).into()).with("sums", sums).with("places", Json::Arr(yes)).with("refused", Json::Arr(no)).with("notes", notes(s, &land)), ok)
}

fn seed(o: &Opts) -> String {
    o.seed.clone().unwrap_or_else(|| {
        let t: u128 = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        ((t ^ std::process::id() as u128) % 1_000_000_000).to_string()
    })
}

enum From {
    Mesh(Play),
    Round(Disc),
    Floors(Areas),
}

fn source(s: &mut Shelf, o: &Opts, map: &str, all: &[Target], land: &mut Land, slope: f64) -> Ask<From> {
    if let Some(t) = &o.near {
        let at: V3 = s.round(all, map, t)?;
        land.near(&mut s.lib, at[0], at[2]);
        return Ok(From::Round(Disc { at, within: o.within.unwrap_or(WITHIN) }));
    }
    if land.nav.is_some() && !o.any_floor {
        return Ok(From::Mesh(Play::of(land.nav.as_ref(), all)));
    }
    land.all(&mut s.lib);
    Ok(From::Floors(Areas::of(&land.solid, slope)))
}

fn draw(f: &From, land: &Land, rng: &mut Rng) -> Option<V3> {
    match f {
        From::Mesh(p) => p.draw(land.nav.as_ref()?, rng),
        From::Round(d) => seek::draw_in(d, &land.solid, rng),
        From::Floors(a) => a.draw(&land.solid, rng),
    }
}

fn gap(f: &From, land: &Land) -> Option<&'static str> {
    match f {
        From::Round(d) => land.solid.gap(d.at[0], d.at[2], 0.0),
        _ => land.solid.any_gap(),
    }
}

struct Bag {
    places: Vec<Json>,
    at: Vec<V3>,
    why: BM<&'static str, usize>,
    tries: usize,
    want: usize,
}

struct Fit {
    at: V3,
    json: Json,
}

fn gather(s: &mut Shelf, o: &Opts, land: &mut Land, f: &From, apart: f64, rng: &mut Rng, one: &dyn Fn(&Land, V3, &mut Rng) -> Result<Fit, &'static str>) -> Bag {
    let want: usize = o.count.unwrap_or(1);
    let mut b: Bag = Bag { places: Vec::new(), at: Vec::new(), why: BM::new(), tries: 0, want };
    while b.places.len() < want && b.tries < TRIES + PER * want {
        b.tries += 1;
        let got: Result<Fit, &'static str> = match draw(f, land, rng) {
            None => {
                if matches!(f, From::Mesh(_)) {
                    land.all(&mut s.lib);
                }
                Err(gap(f, land).unwrap_or("nothing drawn there"))
            }
            Some(p) => {
                land.near(&mut s.lib, p[0], p[2]);
                one(land, p, rng)
            }
        };
        match got {
            Ok(x) if b.at.iter().all(|q| len(sub(*q, x.at)) >= apart) => {
                b.at.push(x.at);
                b.places.push(x.json);
            }
            Ok(_) => *b.why.entry("too close to another of the places").or_default() += 1,
            Err(e) => *b.why.entry(e).or_default() += 1,
        }
    }
    b
}

fn bag_json(j: Json, b: Bag, seed: &str) -> (Json, bool) {
    let mut why: Vec<(&str, usize)> = b.why.into_iter().collect();
    why.sort_by_key(|w| std::cmp::Reverse(w.1));
    let rejected: Json = why.into_iter().fold(Json::obj(), |j, (k, n)| j.with(k, Json::Int(n as i64)));
    let found: bool = !b.places.is_empty();
    let short: bool = b.places.len() < b.want;
    (j.with("seed", seed.into()).with("tries", Json::Int(b.tries as i64)).with("short", short.into()).with("places", Json::Arr(b.places)).with("rejected", rejected), found)
}

pub fn place(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    let map: String = s.map(&o.words[0])?;
    let (b, who): (Body, String) = body(s, o)?;
    let all: Vec<Target> = s.sized(&map)?;
    let mut land: Land = land(s, o, &map)?;
    let from: From = source(s, o, &map, &all, &mut land, b.slope)?;
    let key: String = seed(o);
    let mut rng: Rng = Rng::from_text(&key);
    let play: Play = Play::of(land.nav.as_ref(), &all);
    let one = |land: &Land, p: V3, _: &mut Rng| {
        let got: Place = seek::fits(&within(land, &all, &play), &b, p, !o.any_floor)?;
        let f: V3 = open_way(&land.solid, got.at);
        Ok(Fit { at: got.at, json: place_json(&got, f) })
    };
    let bag: Bag = gather(s, o, &mut land, &from, o.apart.unwrap_or(2.0 * b.radius + 1.0), &mut rng, &one);
    let (j, found): (Json, bool) = bag_json(head(&map, &PASSED, not_checked(true, b.radius, &land.wall_lines())).with("body", body_json(&b, &who)), bag, &key);
    said(j.with("notes", notes(s, &land)), found)
}

fn hung(sc: &Scene, w: &Sort, play: Option<&Play>, from: V3, dir: V3) -> Result<seek::Wall, &'static str> {
    let got: seek::Wall = seek::wall(sc, w, from, dir)?;
    if play.is_some() && got.stand.nav == Some(false) {
        return Err(OFF);
    }
    if play.is_some_and(|p| !p.holds(&got.stand)) {
        return Err(OUTSIDE);
    }
    if seek::crowded(sc, &Body { radius: w.radius, height: w.radius, ..LINK }, got.at, 0) {
        return Err("another actor is there");
    }
    if seek::crowded(sc, &LINK, got.stand.at, 0) {
        return Err("another actor stands where Link would");
    }
    Ok(got)
}

fn wall_json(w: &seek::Wall) -> Json {
    let back: V3 = unit([-w.normal[0], 0.0, -w.normal[2]]);
    let mut j: Json = Json::obj()
        .with("at", vec(w.at))
        .with("facing", vec(w.normal))
        .with("yaw", Json::Num(yaw(w.normal)))
        .with("rotate", vec(hang(w.normal)))
        .with("above_floor", Json::Num(round(w.up)))
        .with("on", w.of.to_string().into());
    if w.moves {
        j.put("moves", true.into());
    }
    j.with("link", place_json(&w.stand, back))
}

pub fn wall(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    let map: String = s.map(&o.words[0])?;
    let z: Size = size(s, o.who.as_deref().unwrap_or(SPIDER))?;
    let w: Sort = Sort { radius: o.radius.unwrap_or(z.deep), low: o.low.unwrap_or(LOW), high: o.high.unwrap_or(HIGH), depth: z.deep, moving: o.moving };
    if w.high < w.low {
        return Err(No::from(format!("--high ({}) is below --low ({})", w.high, w.low)));
    }
    let all: Vec<Target> = s.sized(&map)?;
    let mut land: Land = land(s, o, &map)?;
    let from: From = source(s, o, &map, &all, &mut land, LINK.slope)?;
    let key: String = seed(o);
    let mut rng: Rng = Rng::from_text(&key);
    let play: Play = Play::of(land.nav.as_ref(), &all);
    let one = |land: &Land, p: V3, rng: &mut Rng| {
        let up: f64 = w.low + seek::share(rng) * (w.high - w.low);
        let dir: V3 = seek::away(rng.below(16) as usize);
        let sc: Scene = scene(land, &all);
        let got: seek::Wall = hung(&sc, &w, (!o.any_floor).then_some(&play), [p[0], p[1] + up, p[2]], dir)?;
        Ok(Fit { at: got.at, json: wall_json(&got) })
    };
    let bag: Bag = gather(s, o, &mut land, &from, o.apart.unwrap_or(2.0 * w.radius + 1.0), &mut rng, &one);
    let size: Json = Json::obj().with("who", z.name.as_str().into()).with("radius", Json::Num(round(w.radius))).with("low", Json::Num(w.low)).with("high", Json::Num(w.high));
    let mut not: Vec<String> = not_checked(true, w.radius, &land.wall_lines());
    not.push(NO_TURN.to_string());
    let (j, found): (Json, bool) = bag_json(head(&map, &wall_passed(w.moving), not).with("body", size), bag, &key);
    said(j.with("notes", notes(s, &land)), found)
}

fn spot_passed(o: &Opts) -> Vec<&'static str> {
    let mut passed: Vec<&str> = PASSED.to_vec();
    if o.drop.is_some_and(|d| d > 0.0) {
        passed.push(DROP_PASSED);
    }
    passed
}

fn spot_one(lib: &mut Library, o: &Opts, land: &mut Land, all: &[Target], b: &Body, p: V3) -> Result<Json, Json> {
    land.near(lib, p[0], p[2]);
    let play: Play = Play::of(land.nav.as_ref(), all);
    let got: Result<Landing, (&'static str, V3)> = seek::lands(&within(land, all, &play), b, p, !o.any_floor, o.drop.unwrap_or(0.0));
    match got {
        Ok(g) => {
            let mut j: Json = place_json(&g.place, open_way(&land.solid, g.place.at));
            if o.drop.is_some() {
                j.put("dropped", Json::Num(round(g.dropped)));
            }
            Ok(j)
        }
        Err((e, q)) => {
            let mut j: Json = Json::obj().with("at", vec(p));
            if o.drop.is_some() && q != p {
                j.put("dropped_to", vec(q));
            }
            Err(told(j, &scene(land, all), b, q, SOON, e))
        }
    }
}

fn split(got: Result<Json, Json>) -> (bool, Vec<Json>, Vec<Json>) {
    match got {
        Ok(j) => (true, vec![j], Vec::new()),
        Err(j) => (false, Vec::new(), vec![j]),
    }
}

pub const NO_FLOOR: &str = "no floor under this point";
const NO_GROUND: &str = "no ground there";
const FLOOR_DROP: f64 = 3.0;

pub fn floor_under(lib: &mut Library, names: &crate::names::Names, map: &str, p: V3) -> Result<V3, String> {
    let said = |e: ootrr_core::error::Error| e.to_string();
    let mut all: Vec<Target> = target::targets(lib, names, map).map_err(said)?;
    let boxes: Json = lib.boxes().map_err(said)?;
    reach(&boxes, &mut all);
    let mut land: Land = crate::audit::land_for(lib, names, map).map_err(said)?;
    land.near(lib, p[0], p[2]);
    let play: Play = Play::of(land.nav.as_ref(), &all);
    // A warp may go to any ground Link can stand on, not only to ground a chest, pot, person or enemy uses (rule 7 of `spot`).
    match seek::lands(&within(&land, &all, &play), &Opts::default().link(), p, false, FLOOR_DROP) {
        Ok(g) => Ok(g.place.at),
        Err((e, _)) if e == NO_GROUND => Err(NO_FLOOR.to_string()),
        Err((e, _)) => Err(format!("Link can't stand there: {e}")),
    }
}

pub fn refusals(lib: &mut Library, names: &crate::names::Names, map: &str, pts: &[V3]) -> ootrr_core::error::Res<BM<&'static str, usize>> {
    let mut all: Vec<Target> = target::targets(lib, names, map)?;
    let boxes: Json = lib.boxes()?;
    reach(&boxes, &mut all);
    let mut land: Land = crate::audit::land_for(lib, names, map)?;
    let b: Body = Opts::default().link();
    let mut out: BM<&'static str, usize> = BM::new();
    for p in pts {
        land.near(lib, p[0], p[2]);
        let play: Play = Play::of(land.nav.as_ref(), &all);
        if let Err((e, _)) = seek::lands(&within(&land, &all, &play), &b, *p, true, 0.0) {
            *out.entry(e).or_insert(0) += 1;
        }
    }
    Ok(out)
}

pub fn spot(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    if o.file.is_some() {
        return spots(s, o);
    }
    let map: String = s.map(&o.words[0])?;
    let p: V3 = o.at()?;
    let (b, who): (Body, String) = body(s, o)?;
    let all: Vec<Target> = s.sized(&map)?;
    let mut land: Land = land(s, o, &map)?;
    let (found, yes, no): (bool, Vec<Json>, Vec<Json>) = split(spot_one(&mut s.lib, o, &mut land, &all, &b, p));
    let mut j: Json = head(&map, &spot_passed(o), not_checked(true, b.radius, &land.wall_lines()));
    if let Some(d) = o.drop {
        j.put("drop", Json::Num(d));
    }
    said(j.with("body", body_json(&b, &who)).with("places", Json::Arr(yes)).with("refused", Json::Arr(no)).with("notes", notes(s, &land)), found)
}

pub fn points(s: &Shelf, o: &Opts) -> Ask<Vec<(String, V3)>> {
    let path: &std::path::Path = o.file.as_deref().ok_or_else(|| No::from("no file".to_string()))?;
    let big: bool = std::fs::metadata(path).map(|m| m.len() > MOST_FILE).unwrap_or(false);
    if big {
        return Err(No::from(format!("the file of points is over {MOST_FILE} bytes")));
    }
    let raw: String = std::fs::read_to_string(path).map_err(|e| No::from(format!("the file of points can't be read: {e}")))?;
    let j: Json = ootrr_core::json::parse(&raw).map_err(|e| No::from(format!("the file of points is not JSON: {e}")))?;
    let list: &[Json] = j.as_arr().ok_or_else(|| No::from("the file of points must be a list of {map, x, y, z}".to_string()))?;
    if list.is_empty() || list.len() > MOST {
        return Err(No::from(format!("the file of points must hold 1 to {MOST} points, not {}", list.len())));
    }
    let mut out: Vec<(String, V3)> = Vec::new();
    for (i, e) in list.iter().enumerate() {
        let n: usize = i + 1;
        let text: &str = e.get("map").and_then(Json::as_str).ok_or_else(|| No::from(format!("point {n} of the file has no map")))?;
        let map: String = s.map(text).map_err(|m| No { msg: format!("point {n} of the file: {}", m.msg), choices: m.choices })?;
        let mut at: V3 = [0.0; 3];
        for (k, key) in ["x", "y", "z"].iter().enumerate() {
            at[k] = e.get(key).and_then(Json::as_f64).filter(|x| x.is_finite()).ok_or_else(|| No::from(format!("point {n} of the file has no number {key}")))?;
        }
        out.push((map, at));
    }
    Ok(out)
}

fn spots(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    let list: Vec<(String, V3)> = points(s, o)?;
    let (b, who): (Body, String) = body(s, o)?;
    let mut by: BM<String, Vec<usize>> = BM::new();
    for (i, (map, _)) in list.iter().enumerate() {
        by.entry(map.clone()).or_default().push(i);
    }
    let mut answers: Vec<Option<Json>> = vec![None; list.len()];
    let mut said_so: Vec<String> = Vec::new();
    let mut walls: Vec<String> = Vec::new();
    for (map, rows) in &by {
        let all: Vec<Target> = s.sized(map)?;
        let mut land: Land = land(s, o, map)?;
        for i in rows {
            let p: V3 = list[*i].1;
            let (found, yes, no): (bool, Vec<Json>, Vec<Json>) = split(spot_one(&mut s.lib, o, &mut land, &all, &b, p));
            answers[*i] = Some(Json::obj().with("map", map.as_str().into()).with("at", vec(p)).with("fits", found.into()).with("places", Json::Arr(yes)).with("refused", Json::Arr(no)));
        }
        for n in land.wall_lines().into_iter().map(|n| format!("{map}: {n}")) {
            if !walls.contains(&n) {
                walls.push(n);
            }
        }
        for n in note_list(s, &land) {
            if !said_so.contains(&n) {
                said_so.push(n);
            }
        }
    }
    let answers: Vec<Json> = answers.into_iter().flatten().collect();
    let fit: usize = answers.iter().filter(|a| a.get("fits").and_then(Json::as_bool) == Some(true)).count();
    let sums: Json = Json::obj().with("points", Json::Int(answers.len() as i64)).with("fit", Json::Int(fit as i64)).with("refused", Json::Int((answers.len() - fit) as i64));
    let mut j: Json = Json::obj().with("walked", false.into()).with("passed", Json::strs(spot_passed(o))).with("not_checked", Json::strs(not_checked(true, b.radius, &walls).iter().map(String::as_str))).with("body", body_json(&b, &who));
    if let Some(d) = o.drop {
        j.put("drop", Json::Num(d));
    }
    said(j.with("sums", sums).with("answers", Json::Arr(answers)).with("notes", Json::strs(said_so.iter().map(String::as_str))), fit > 0)
}

pub fn all(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    let map: String = s.map(&o.words[0])?;
    let (b, who): (Body, String) = body(s, o)?;
    let all: Vec<Target> = s.things(&map)?;
    let text: String = o.tail(1);
    let rows: Vec<usize> = if text.is_empty() { (0..all.len()).filter(|i| ["Obj_TBox", "Npc_", boxes::ENEMY].iter().any(|k| all[*i].actor.starts_with(k))).collect() } else { s.rows(&all, &map, &text)?.rows };
    let mut land: Land = land(s, o, &map)?;
    land.check_points(&all);
    let mut why: BM<&'static str, usize> = BM::new();
    let mut no: Vec<Json> = Vec::new();
    for t in rows.iter().map(|i| &all[*i]) {
        land.near(&mut s.lib, t.at[0], t.at[2]);
        let own: Body = Body { skip: t.hash, ..b.clone() };
        if let Err(e) = judge(&land.solid, land.nav.as_ref(), &own, t.at, SOON) {
            *why.entry(e).or_default() += 1;
            let w: Json = seek::wall_by(&land.solid, t.at, t.hash).map(|h| Json::obj().with("at", vec(h.at)).with("facing", vec(h.normal)).with("yaw", Json::Num(yaw(h.normal))).with("of", h.of.to_string().into())).unwrap_or(Json::Null);
            no.push(told(t.json(), &scene(&land, &all), &own, t.at, SOON, e).with("wall", w));
        }
    }
    let by: Json = why.into_iter().fold(Json::obj(), |j, (k, n)| j.with(k, Json::Int(n as i64)));
    let sums: Json = Json::obj().with("actors", Json::Int(rows.len() as i64)).with("fit", Json::Int((rows.len() - no.len()) as i64)).with("reasons", by);
    said(Json::obj().with("map", map.as_str().into()).with("body", body_json(&b, &who)).with("sums", sums).with("refused", Json::Arr(no)).with("notes", Json::strs(note_list(s, &land).iter().map(String::as_str).chain(land.wall_lines().iter().map(String::as_str)).chain([WATER]))), !rows.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{HIDDEN, MOVES, VOID, YES};
    use crate::mat::{add, cross, dot, mul};
    use crate::rules::made::{block, cube, floor, quad};
    use crate::solid::{Hit, Solid};
    use ootrr_core::difficulty::ground::{Ground as Nav, Mesh};

    #[test]
    fn a_pot_on_three_maps_gives_all_three_to_the_map_choice() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let o: crate::opts::Opts = crate::opts::Opts::parse(&["find".to_string(), "x".to_string()]).unwrap();
        let mut s: Shelf = Shelf::open(&o).ok().unwrap();
        let n: No = map_for(&mut s, "Kak Near Impas House Pot 1").err().unwrap();
        let got: Vec<String> = n.choices.iter().map(|c| c.get("map").and_then(Json::as_str).unwrap_or("").to_string()).collect();
        println!("{got:?}");
        assert!(got.iter().any(|m| m == "KakarikoVillage_Child") && got.iter().any(|m| m.ends_with("Adult")) && got.iter().any(|m| m.ends_with("Adult_Alternative")), "{got:?}");
    }

    #[test]
    fn a_warp_floor_needs_no_chest_pot_person_or_enemy_on_the_ground() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let o: crate::opts::Opts = crate::opts::Opts::parse(&["find".to_string(), "x".to_string()]).unwrap();
        let mut s: Shelf = Shelf::open(&o).ok().unwrap();
        // The user's point in Hyrule Field: open ground where nothing of the map stands, which `spot` refuses without --any-floor.
        let got: V3 = floor_under(&mut s.lib, &s.names, "HyruleField_Adult", [197.02, 157.79, 116.26]).unwrap();
        println!("{got:?}");
        assert_eq!((got[0], got[2]), (197.02, 116.26));
        assert!((got[1] - 157.794).abs() < 0.05, "{got:?}");
    }

    #[test]
    fn the_floor_under_a_point_is_the_collision_floor_and_the_sky_has_none() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let o: crate::opts::Opts = crate::opts::Opts::parse(&["find".to_string(), "x".to_string()]).unwrap();
        let mut s: Shelf = Shelf::open(&o).ok().unwrap();
        let map: &str = "KokiriForest_Child";
        let all: Vec<Target> = target::targets(&mut s.lib, &s.names, map).ok().unwrap();
        let mut found: usize = 0;
        let from: V3 = all[0].at;
        for k in 0..16 {
            let p: V3 = [from[0] + 3.0 * (k % 4) as f64, from[1] + 1.0, from[2] + 3.0 * (k / 4) as f64];
            match floor_under(&mut s.lib, &s.names, map, p) {
                Ok(f) => {
                    assert_eq!((f[0], f[2]), (p[0], p[2]));
                    assert!(f[1] <= p[1] + 0.5 && f[1] >= p[1] - FLOOR_DROP - 1e-6, "{p:?} {f:?}");
                    found += 1;
                }
                Err(e) => println!("{p:?}: {e}"),
            }
        }
        println!("{found} of 16 points have a floor under them");
        assert!(found > 0);
        let up: V3 = [all[0].at[0], 5000.0, all[0].at[2]];
        assert_eq!(floor_under(&mut s.lib, &s.names, map, up), Err(NO_FLOOR.to_string()));
        assert!(floor_under(&mut s.lib, &s.names, map, [1e7, 0.0, 1e7]).is_err());
    }

    #[test]
    fn an_enemy_s_size_is_the_farthest_its_box_reaches() {
        let own = |a: [f64; 3], b: [f64; 3]| Json::Arr([a, b].map(|v| Json::Arr(v.map(Json::Num).to_vec())).to_vec());
        let j: Json = Json::obj().with("game", Json::obj().with("Enemy_A", own([-1.0, 0.0, -3.0], [2.0, 5.0, 2.0])).with("Enemy_AB", own([-4.0, -7.0, -1.0], [1.0, 2.0, 1.0])));
        for (who, name, wide, tall, deep) in [("A", "Enemy_A", 3.0, 5.0, 5.0), ("enemy_ab", "Enemy_AB", 4.0, 9.0, 7.0)] {
            let z: Size = pick(&j, who).unwrap_or_else(|n| panic!("{}", n.msg));
            assert_eq!((z.name.as_str(), z.wide, z.tall, z.deep), (name, wide, tall, deep));
        }
        let n: No = pick(&j, "enemy_").err().unwrap();
        assert_eq!(n.choices.len(), 2);
        assert!(pick(&j, "C").err().unwrap().choices.is_empty());
    }

    #[test]
    fn an_enemy_s_reach_is_the_farthest_corner_of_its_box_sideways_by_its_scale() {
        let own = |a: [f64; 3], b: [f64; 3]| Json::Arr([a, b].map(|v| Json::Arr(v.map(Json::Num).to_vec())).to_vec());
        let j: Json = Json::obj().with("game", Json::obj().with("Enemy_A", own([-1.0, -9.0, -3.0], [2.0, 5.0, 2.0])));
        let mut all: Vec<Target> = [("Enemy_A", 1.0), ("Enemy_B", 1.0), ("Obj_Pot", 1.0), ("Enemy_A", 2.0), ("Enemy_A", 0.5)].map(|(a, g)| Target { actor: a.into(), grow: g, ..Target::default() }).to_vec();
        reach(&j, &mut all);
        let c: f64 = 2.0f64.hypot(3.0);
        assert_eq!(all.iter().map(|t| t.reach).collect::<Vec<f64>>(), [c, 0.0, 0.0, 2.0 * c, c]);
    }

    #[test]
    fn fewer_places_than_asked_say_short() {
        for (want, short) in [(1, false), (2, true)] {
            let b: Bag = Bag { places: vec![Json::Null], at: Vec::new(), why: BM::new(), tries: 3, want };
            let (j, found): (Json, bool) = bag_json(Json::obj(), b, "1");
            assert!(found && j.get("short").and_then(Json::as_bool) == Some(short), "{want}");
        }
    }

    fn at_a_wall(b: &Body) -> Option<&'static str> {
        let mut s: Solid = Solid::default();
        floor(&mut s, 90.0, 0.0, YES);
        quad(&mut s, [[1.0, -1.0, -9.0], [1.0, -1.0, 9.0], [1.0, 99.0, 9.0], [1.0, 99.0, -9.0]], YES, 0);
        judge(&s, None, b, [0.9, 0.0, 0.0], SOON).err()
    }

    #[test]
    fn a_low_a_flat_and_a_hanging_enemy_s_body_is_stopped_by_a_wall() {
        let own = |a: [f64; 3], b: [f64; 3]| Json::obj().with("game", Json::obj().with("Enemy_A", Json::Arr([a, b].map(|v| Json::Arr(v.map(Json::Num).to_vec())).to_vec())));
        for (lo, hi) in [([-0.5, 0.0, -0.5], [0.5, 0.2, 0.5]), ([-0.5, 0.0, -0.5], [0.5, 0.35, 0.5]), ([-0.5, 0.0, -0.5], [0.5, 0.0, 0.5]), ([-0.7, -2.7, -0.7], [0.7, -0.96, 0.7]), ([-0.05, 0.0, -0.05], [0.05, 2.0, 0.05])] {
            let z: Size = pick(&own(lo, hi), "A").unwrap_or_else(|n| panic!("{}", n.msg));
            assert_eq!(at_a_wall(&Body { radius: z.wide, height: z.tall, ..LINK }), Some("a wall or ceiling is within the radius"), "{hi:?}");
            assert!(z.deep >= LEAST_WIDE);
        }
    }

    #[test]
    fn every_enemy_of_the_game_s_table_is_refused_beside_a_wall() {
        let Ok(root) = std::env::var(crate::opts::ENV) else {
            return;
        };
        let mut s: Shelf = Shelf::open(&Opts { game: Some(root.into()), ..Opts::default() }).unwrap_or_else(|n| panic!("{}", n.msg));
        let j: Json = s.lib.boxes().unwrap();
        let all: Vec<String> = j.get("game").and_then(Json::as_obj).unwrap().iter().map(|e| e.0.clone()).collect();
        for who in &all {
            let z: Size = pick(&j, who).unwrap_or_else(|n| panic!("{}", n.msg));
            assert_eq!(at_a_wall(&Body { radius: z.wide, height: z.tall, ..LINK }), Some("a wall or ceiling is within the radius"), "{who}");
        }
        println!("{} enemies", all.len());
        assert!(all.len() > 200);
    }

    #[test]
    fn a_tour_starts_by_the_place_given() {
        let at: [V3; 3] = [0.0, 10.0, 20.0].map(|x| [x, 0.0, 0.0]);
        assert_eq!(route(None, &at), [0, 1, 2]);
        assert_eq!(route(Some([25.0, 0.0, 0.0]), &at), [2, 1, 0]);
    }

    fn plain() -> Solid {
        let mut s: Solid = Solid::default();
        floor(&mut s, 30.0, 0.0, YES);
        s
    }

    fn bare(s: &Solid) -> Scene<'_> {
        Scene { solid: s, nav: None, things: &[], play: None }
    }

    fn lands(s: &Solid, p: V3, drop: f64) -> Result<(V3, f64), (&'static str, V3)> {
        seek::lands(&bare(s), &LINK, p, true, drop).map(|l| (l.place.at, l.dropped))
    }

    #[test]
    fn a_drop_lands_on_the_first_floor_below_within_the_drop_and_says_how_far_he_fell() {
        let mut s: Solid = plain();
        floor(&mut s, 4.0, 1.0, YES);
        let (hi, out): (V3, V3) = ([0.0, 2.75, 0.0], [10.0, 2.0, 10.0]);
        assert_eq!(lands(&s, out, 0.0), Err(("no ground there", out)));
        assert_eq!(lands(&s, out, 1.9), Err(("no ground there", out)));
        assert_eq!(lands(&s, out, 2.0), Ok(([10.0, 0.0, 10.0], 2.0)));
        assert_eq!(lands(&s, hi, 0.0), Err(("no ground there", hi)));
        assert_eq!(lands(&s, hi, 3.0), Ok(([0.0, 1.0, 0.0], 1.75)));
        assert_eq!(lands(&s, [0.0, 1.0, 0.0], 3.0), Ok(([0.0, 1.0, 0.0], 0.0)));
        assert_eq!(lands(&s, [0.0, 1.0, 0.0], 0.0), Ok(([0.0, 1.0, 0.0], 0.0)));
    }

    #[test]
    fn a_drop_of_nothing_judges_as_plain_spot_and_still_says_the_real_distance_to_the_place() {
        let mut s: Solid = plain();
        floor(&mut s, 4.0, 1.0, YES);
        let p: V3 = [0.0, 2.2, 0.0];
        let (at, dropped): (V3, f64) = lands(&s, p, 0.0).unwrap();
        assert_eq!(at, [0.0, 1.0, 0.0]);
        assert!((dropped - 1.2).abs() < 1e-9, "{dropped}");
        let plain_at: V3 = seek::lands(&bare(&s), &LINK, p, true, 0.0).unwrap().place.at;
        assert_eq!(plain_at, at);
    }

    #[test]
    fn a_drop_is_refused_when_what_it_lands_on_is_refused_or_something_is_in_the_way_down() {
        let mut s: Solid = plain();
        floor(&mut s, 3.0, 1.0, MOVES | YES);
        let moves: Result<(V3, f64), (&str, V3)> = lands(&s, [0.0, 2.5, 0.0], 3.0);
        assert_eq!(moves, Err(("the ground moves or is switched", [0.0, 1.0, 0.0])));
        assert_eq!(lands(&s, [10.0, 2.5, 0.0], 3.0), Ok(([10.0, 0.0, 0.0], 2.5)));
        let mut roofed: Solid = plain();
        crate::rules::made::roof(&mut roofed, 3.0, 2.5);
        assert_eq!(lands(&roofed, [0.0, 3.5, 0.0], 4.0), Err((crate::rules::SHAFT, [0.0, 0.0, 0.0])));
        assert_eq!(lands(&roofed, [10.0, 3.5, 0.0], 4.0), Ok(([10.0, 0.0, 0.0], 3.5)));
        let mut void: Solid = plain();
        floor(&mut void, 3.0, 1.0, YES | VOID);
        assert_eq!(lands(&void, [0.0, 2.5, 0.0], 3.0), Err(("the ground is marked as a void", [0.0, 1.0, 0.0])));
        assert!(lands(&roofed, [0.0, 3.5, 0.0], 0.0).is_err());
    }

    #[test]
    fn a_chest_is_used_from_its_front_unless_any_side_will_do_and_a_pot_from_any() {
        let mut s: Solid = plain();
        cube(&mut s, [-9.0, -1.0, 0.6], [9.0, 5.0, 1.0], 3);
        let t: Target = Target { hash: 9, actor: "Obj_TBox_A".into(), ..Target::default() };
        let pot: Target = Target { actor: "Obj_Pot_A".into(), ..t.clone() };
        let any: Opts = Opts { any_side: true, ..Opts::default() };
        assert!(stand(&bare(&s), &LINK, &t, &Opts::default(), None).is_err());
        assert!(stand(&bare(&s), &LINK, &t, &any, None).is_ok());
        assert!(stand(&bare(&s), &LINK, &pot, &Opts::default(), None).is_ok());
    }

    #[test]
    fn an_air_wall_box_is_left_out_only_for_the_check_whose_point_it_holds() {
        let mut s: Solid = plain();
        block(&mut s, [-3.0, -1.0, -1.0], [12.0, 5.0, 3.0], YES | HIDDEN | MOVES, 50);
        let a: Target = Target { hash: 8, actor: "Obj_TBox_A".into(), at: [10.0, 0.0, 0.0], checks: vec!["A".into()], ..Target::default() };
        let b: Target = Target { hash: 9, actor: "Obj_TBox_A".into(), at: [0.0, 0.0, 0.0], checks: vec!["B".into()], ..Target::default() };
        let things: [Target; 2] = [a.clone(), b.clone()];
        let o: Opts = Opts::default();
        fn scene<'a>(s: &'a Solid, things: &'a [Target]) -> Scene<'a> {
            Scene { solid: s, nav: None, things, play: None }
        }
        assert!(stand(&scene(&s, &things), &LINK, &a, &o, None).is_err());
        assert!(stand(&scene(&s, &things), &LINK, &b, &o, None).is_err());
        s.hold(50, a.hash);
        let got: Result<Stand, String> = stand(&scene(&s, &things), &LINK, &a, &o, None);
        assert!(got.is_ok(), "{got:?}");
        assert!(stand(&scene(&s, &things), &LINK, &b, &o, None).is_err());
        assert!(judge(&s, None, &LINK, [10.0, 0.0, 1.5], Span { up: 1.0, down: 1.0 }).is_err());
        assert!(judge(&s, None, &Body { free: a.hash, ..LINK }, [10.0, 0.0, 1.5], Span { up: 1.0, down: 1.0 }).is_ok());
        assert!(judge(&s, None, &Body { free: b.hash, ..LINK }, [10.0, 0.0, 1.5], Span { up: 1.0, down: 1.0 }).is_err());
    }

    #[test]
    fn a_drop_with_no_floor_in_reach_is_refused_when_the_floor_is_farther_than_the_drop() {
        let s: Solid = plain();
        let p: V3 = [0.0, 1.2, 0.0];
        assert_eq!(lands(&s, p, 1.0), Err((seek::OVER_DROP, p)));
        let got: (V3, f64) = lands(&s, p, 2.0).unwrap();
        assert_eq!(got.0, [0.0, 0.0, 0.0]);
        assert!((got.1 - 1.2).abs() < 1e-9, "{got:?}");
        let near: (V3, f64) = lands(&s, [0.0, 0.8, 0.0], 1.0).unwrap();
        assert!((near.1 - 0.8).abs() < 1e-9, "{near:?}");
        let sc: Scene = bare(&s);
        assert!(!holds_drop(&sc, &LINK, p, [0.0, 0.0, 0.0], 0.0, 1.0));
        assert!(!holds_drop(&sc, &LINK, p, [0.0, 0.0, 0.0], 1.2, 1.0));
        assert!(holds_drop(&sc, &LINK, p, [0.0, 0.0, 0.0], 1.2, 2.0));
    }

    #[test]
    fn a_wall_place_is_on_ground_the_map_uses_and_where_nothing_hangs() {
        let mesh = |x: f32, half: f32| Mesh { verts: vec![[x - half, 0.0, -half], [x + half, 0.0, -half], [x + half, 0.0, half], [x - half, 0.0, half]], faces: vec![vec![0, 1, 2, 3]], open: vec![vec![true; 4]], next: vec![vec![-1; 4]] };
        let mut s: Solid = plain();
        cube(&mut s, [5.0, -1.0, -9.0], [8.0, 9.0, 9.0], 3);
        let w: Sort = Sort { radius: 0.8, low: 1.0, high: 6.0, depth: 1.0, moving: false };
        let chest: Target = Target { hash: 9, actor: "Obj_TBox_A".into(), ..Target::default() };
        let near: Nav = Nav::build(&[mesh(0.0, 20.0)]);
        let off: Nav = Nav::build(&[mesh(-20.0, 9.0)]);
        let (held, none, left): (Play, Play, Play) = (Play::of(Some(&near), std::slice::from_ref(&chest)), Play::of(Some(&near), &[]), Play::of(Some(&off), &[]));
        let look = |n: &Nav, p: Option<&Play>, things: &[Target]| hung(&Scene { solid: &s, nav: Some(n), things, play: None }, &w, p, [0.0, 3.0, 0.0], [1.0, 0.0, 0.0]).map(|w| w.at[0]);
        assert_eq!(look(&near, Some(&held), &[]), Ok(5.0));
        assert_eq!(look(&near, Some(&none), &[]), Err(OUTSIDE));
        assert_eq!(look(&near, None, &[]), Ok(5.0));
        assert_eq!(look(&off, Some(&left), &[]), Err("off the walk mesh"));
        assert_eq!(look(&off, None, &[]), Ok(5.0));
        let there: [Target; 1] = [Target { at: [4.8, 3.0, 0.5], ..chest.clone() }];
        assert_eq!(look(&near, Some(&held), &there), Err("another actor is there"));
        assert_eq!(look(&near, Some(&held), &[Target { at: [4.8, 3.0, 3.0], ..chest.clone() }]), Ok(5.0));
        let pot: [Target; 1] = [Target { hash: 7, actor: "Obj_Pot_A".into(), at: [4.0, 0.0, 0.3], ..Target::default() }];
        assert_eq!(look(&near, Some(&held), &pot), Err("another actor stands where Link would"));
    }

    fn holds(sc: &Scene, b: &Body, at: V3, skip: u64, rule: &str) -> bool {
        match rule {
            "ground" | "slope" | "head room" | "clearance" | "edge" | "inside" => judge(sc.solid, sc.nav, b, at, SOON).is_ok(),
            "void" => {
                let reach: f64 = crate::rules::STEP + b.radius * b.slope.to_radians().tan();
                let voided = |p: V3, span: Span| crate::rules::ground(sc.solid, p, span, skip, b.free).is_some_and(|h| h.flags & VOID != 0);
                !voided(at, SOON) && !(0..crate::rules::RING).any(|k| voided(add(at, mul(crate::rules::around(k, crate::rules::RING), b.radius)), Span { up: reach, down: reach }))
            }
            "other actors" => !seek::crowded(sc, b, at, skip),
            _ => panic!("no check of {rule}"),
        }
    }

    fn holds_drop(sc: &Scene, b: &Body, from: V3, at: V3, dropped: f64, drop: f64) -> bool {
        let floors: Vec<Hit> = sc.solid.floors(at[0], at[2]);
        let none_between: bool = floors.iter().all(|h| sc.solid.gone(h.of, b.skip, b.free) || h.at[1] <= at[1] + 0.01 || h.at[1] > from[1] + crate::rules::STEP);
        let fell: f64 = (from[1] - at[1]).max(0.0);
        let far: bool = dropped <= drop + 1e-6 && (fell - dropped).abs() < 0.02;
        none_between && far && (dropped == 0.0 || !crate::rules::shaft(sc.solid, b, at, dropped))
    }

    struct Hung {
        radius: f64,
        low: f64,
        high: f64,
        moving: bool,
        at: V3,
        normal: V3,
        stand: V3,
    }

    fn ring(sc: &Scene, w: &Hung) -> Vec<Option<Hit>> {
        let n: V3 = unit(w.normal);
        let side: V3 = unit(cross([0.0, 1.0, 0.0], n));
        let up: V3 = cross(n, side);
        (0..=8)
            .map(|k| {
                let a: f64 = k as f64 * std::f64::consts::FRAC_PI_4;
                let r: f64 = if k == 8 { 0.0 } else { w.radius };
                let p: V3 = add(w.at, add(mul(side, r * a.cos()), mul(up, r * a.sin())));
                sc.solid.ray(add(p, n), mul(n, -1.0), 1.35, &[])
            })
            .collect()
    }

    fn holds_on_wall(sc: &Scene, w: &Hung, rule: &str) -> bool {
        let every = |ok: &dyn Fn(&Hit) -> bool| ring(sc, w).iter().all(|h| h.as_ref().is_some_and(ok));
        let seen = |h: &Hit, never: u16| h.flags & YES != 0 && h.flags & never == 0;
        let flat = |h: &Hit| h.far >= 0.65 - 1e-3 && dot(h.normal, unit(w.normal)) >= 25.0f64.to_radians().cos() - 1e-3;
        match rule.split_once(": ") {
            Some(("link", r)) => holds(sc, &Body { moving: w.moving, ..LINK }, w.stand, 0, r),            Some(("wall", "other actors")) => !seek::crowded(sc, &Body { radius: w.radius, height: w.radius, ..LINK }, w.at, 0),
            Some(("wall", "its height above Link's floor")) => (w.low - 1e-6..=w.high + 1e-6).contains(&(w.at[1] - w.stand[1])),
            Some(("wall", "stops Link, is seen and doesn't move")) => every(&|h| seen(h, HIDDEN | VOID | MOVES)),
            Some(("wall", "stops Link and is seen")) => every(&|h| seen(h, HIDDEN | VOID)),
            Some(("wall", "upright and flat over the radius")) => every(&flat) && ring(sc, w)[8].as_ref().is_some_and(|h| (crate::rules::slope_of(h.normal) - 90.0).abs() <= 15.1),
            _ => panic!("no check of {rule}"),
        }
    }

    #[test]
    fn a_moving_wall_is_refused_or_with_moving_marked_and_claimed_as_moving() {
        let still: Sort = Sort { radius: 0.8, low: 1.0, high: 6.0, depth: 1.0, moving: false };
        let any: Sort = Sort { moving: true, ..still };
        let mut whole: Solid = plain();
        block(&mut whole, [5.0, -1.0, -9.0], [8.0, 9.0, 9.0], YES | MOVES, 3);
        let mut edge: Solid = plain();
        cube(&mut edge, [5.0, -1.0, -9.0], [8.0, 9.0, 9.0], 3);
        quad(&mut edge, [[4.99, 2.5, 0.7], [4.99, 2.5, 0.9], [4.99, 3.5, 0.9], [4.99, 3.5, 0.7]], YES | MOVES, 4);
        for s in [&whole, &edge] {
            let look = |w: &Sort| hung(&bare(s), w, None, [0.0, 3.0, 0.0], [1.0, 0.0, 0.0]);
            assert_eq!(look(&still).err(), Some("the wall moves or is switched"));
            let got: seek::Wall = look(&any).unwrap();
            assert_eq!(wall_json(&got).get("moves").and_then(Json::as_bool), Some(true));
            let h: Hung = Hung { radius: any.radius, low: any.low, high: any.high, moving: true, at: got.at, normal: got.normal, stand: got.stand.at };
            assert!(wall_passed(true).iter().all(|r| holds_on_wall(&bare(s), &h, r)));
            assert!(!holds_on_wall(&bare(s), &h, wall_passed(false)[0]));
        }
        let mut fixed: Solid = plain();
        cube(&mut fixed, [5.0, -1.0, -9.0], [8.0, 9.0, 9.0], 3);
        let got: seek::Wall = hung(&bare(&fixed), &any, None, [0.0, 3.0, 0.0], [1.0, 0.0, 0.0]).unwrap();
        assert!(wall_json(&got).get("moves").is_none());
        assert_ne!(wall_passed(false)[0], wall_passed(true)[0]);
        assert!(wall_passed(false)[0].ends_with("doesn't move") && !wall_passed(true)[0].contains("move"));
    }

    #[test]
    fn every_point_a_made_up_answer_prints_passes_every_rule_it_says_it_passed() {
        let mut s: Solid = plain();
        cube(&mut s, [5.0, -1.0, -9.0], [8.0, 9.0, 9.0], 3);
        let mut things: Vec<Target> = Vec::new();
        for (i, x) in [-6.0, -3.0, 0.0, 2.0, 4.0].iter().enumerate() {
            for (k, z) in [-6.0, -2.0, 1.0, 4.0].iter().enumerate() {
                let enemy: bool = (i + k) % 3 == 0;
                let actor: &str = if enemy { "Enemy_Wolfos" } else { "Obj_Pot_A" };
                things.push(Target { hash: 100 + (i * 10 + k) as u64, actor: actor.into(), at: [*x + 0.3 * k as f64, 0.0, *z], reach: if enemy { 1.2 } else { 0.0 }, ..Target::default() });
            }
        }
        let sc: Scene = Scene { solid: &s, nav: None, things: &things, play: None };
        let w: Sort = Sort { radius: 0.8, low: 1.0, high: 6.0, depth: 1.0, moving: false };
        let (mut places, mut walls, mut stands): (usize, usize, usize) = (0, 0, 0);
        for i in 0..40 {
            for k in 0..40 {
                let p: V3 = [-9.0 + 0.35 * i as f64, 0.0, -9.0 + 0.45 * k as f64];
                if let Ok(g) = seek::fits(&sc, &LINK, p, false) {
                    places += 1;
                    assert!(PASSED.iter().all(|r| holds(&sc, &LINK, g.at, 0, r)), "{p:?}");
                }
                if let Ok(g) = hung(&sc, &w, None, [p[0], 3.0, p[2]], [1.0, 0.0, 0.0]) {
                    walls += 1;
                    let h: Hung = Hung { radius: w.radius, low: w.low, high: w.high, moving: w.moving, at: g.at, normal: g.normal, stand: g.stand.at };
                    assert!(WALL_PASSED.iter().all(|r| holds_on_wall(&sc, &h, r)), "{p:?}");
                }
            }
        }
        let flat: Vec<Target> = things.iter().map(|t| Target { reach: 0.0, ..t.clone() }).collect();
        let pointed: Scene = Scene { things: &flat, ..bare(&s) };
        for t in &flat {
            if let Ok(st) = stand(&pointed, &LINK, t, &Opts::default(), None) {
                stands += 1;
                assert!(PASSED.iter().all(|r| holds(&pointed, &LINK, st.place.at, t.hash, r)), "{}", t.hash);
            }
        }
        println!("places {places}, walls {walls}, stands {stands}");
        assert!(places > 100 && walls > 5 && stands > 5);
    }

    #[test]
    fn a_dark_pit_in_the_floor_is_never_a_place_and_every_place_beside_it_passes_the_void_rule() {
        let mut s: Solid = Solid::default();
        for x in -8..8 {
            for z in -8..8 {
                let (x, z): (f32, f32) = (x as f32, z as f32);
                quad(&mut s, [[x, 0.0, z], [x, 0.0, z + 1.0], [x + 1.0, 0.0, z + 1.0], [x + 1.0, 0.0, z]], YES, 0);
            }
        }
        let at: crate::body::Place = crate::body::Place { actor: "Obj_Abyss_A_01".into(), at: [0.0; 3], rotate: [0.0; 3], scale: [1.0; 3] };
        s.add_pit(crate::pit::pit(&[[-3.0, -5.0, -3.0], [3.0, 1.0, 3.0]], 1, &at));
        let sc: Scene = bare(&s);
        assert!(seek::fits(&sc, &LINK, [0.0, 0.0, 0.0], false).is_err());
        assert!(seek::fits(&sc, &LINK, [3.2, 0.0, 0.0], false).is_err());
        assert!(seek::fits(&sc, &LINK, [4.5, 0.0, 0.0], false).is_ok());
        assert!(!holds(&sc, &LINK, [0.0, 0.0, 0.0], 0, "void") && !holds(&sc, &LINK, [3.2, 0.0, 0.0], 0, "void") && holds(&sc, &LINK, [4.5, 0.0, 0.0], 0, "void"));
        let (mut places, mut inside): (usize, usize) = (0, 0);
        for i in 0..60 {
            for k in 0..60 {
                let p: V3 = [-7.0 + 0.23 * i as f64, 0.0, -7.0 + 0.23 * k as f64];
                if let Ok(g) = seek::fits(&sc, &LINK, p, false) {
                    places += 1;
                    inside += usize::from(g.at[0].abs() < 3.0 && g.at[2].abs() < 3.0);
                    assert!(PASSED.iter().all(|r| holds(&sc, &LINK, g.at, 0, r)), "{p:?}");
                }
            }
        }
        println!("places {places}, in the pit {inside}");
        assert!(places > 200 && inside == 0);
    }

    fn xyz(j: &Json, k: &str) -> V3 {
        let v: Vec<f64> = j.get(k).and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_f64).collect();
        v.try_into().unwrap()
    }

    fn num(j: &Json, k: &str) -> f64 {
        j.get("body").and_then(|b| b.get(k)).and_then(Json::as_f64).unwrap()
    }

    fn ask(line: &str) -> (Shelf, Opts, Json) {
        let v: Vec<String> = line.split_whitespace().map(str::to_string).collect();
        let o: Opts = Opts::parse(&v).unwrap();
        let mut s: Shelf = Shelf::open(&o).unwrap_or_else(|n| panic!("{}", n.msg));
        let run: fn(&mut Shelf, &Opts) -> Ask<Said> = match o.cmd {
            "place" => place,
            "wall" => wall,
            "spot" => spot,
            "near" => near,
            "judge" => all,
            "floor" => crate::ask::floor,
            _ => tour,
        };
        let j: Json = run(&mut s, &o).unwrap_or_else(|n| panic!("{line}: {}", n.msg)).json;
        (s, o, j)
    }

    fn rechecked(line: &str) -> (usize, Json) {
        let (mut s, o, j): (Shelf, Opts, Json) = ask(line);
        let map: String = j.get("map").and_then(Json::as_str).unwrap().to_string();
        let pointed: bool = matches!(o.cmd, "near" | "tour");
        let not: Vec<&str> = j.get("not_checked").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).collect();
        assert!(not.contains(&if pointed { POINTED } else { SIZED }), "{line}");
        assert!(not.contains(&WATER), "{line}");
        let things: Vec<Target> = if pointed { s.things(&map) } else { s.sized(&map) }.unwrap_or_else(|n| panic!("{}", n.msg));
        let mut l: Land = land(&mut s, &o, &map).unwrap_or_else(|n| panic!("{}", n.msg));
        let passed: Vec<String> = j.get("passed").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).map(str::to_string).collect();
        let places: &[Json] = j.get("places").and_then(Json::as_arr).unwrap();
        for p in places {
            let at: V3 = xyz(p, "at");
            l.near(&mut s.lib, at[0], at[2]);
            let sc: Scene = scene(&l, &things);
            for r in &passed {
                if r.starts_with("drop:") {
                    let b: Body = Body { radius: num(&j, "radius"), height: num(&j, "height"), slope: num(&j, "slope"), ..LINK };
                    let from: V3 = o.at().unwrap_or_else(|e| panic!("{e}"));
                    let dropped: f64 = p.get("dropped").and_then(Json::as_f64).unwrap_or_else(|| panic!("{line}: no dropped in {p}"));
                    assert!(holds_drop(&sc, &b, from, at, dropped, j.get("drop").and_then(Json::as_f64).unwrap_or(0.0)), "{line}: {r} fails at {p}");
                    continue;
                }
                let ok: bool = match p.get("link") {
                    Some(k) => holds_on_wall(&sc, &Hung { radius: num(&j, "radius"), low: num(&j, "low"), high: num(&j, "high"), moving: o.moving, at, normal: xyz(p, "facing"), stand: xyz(k, "at") }, r),
                    None => {
                        let skip: u64 = p.get("target").and_then(|t| t.get("hash")).and_then(Json::as_str).and_then(|h| h.parse().ok()).unwrap_or(0);
                        holds(&sc, &Body { radius: num(&j, "radius"), height: num(&j, "height"), slope: num(&j, "slope"), ..LINK }, at, skip, r)
                    }
                };
                assert!(ok, "{line}: {r} fails at {p}");
            }
        }
        println!("{line}: {} places rechecked against {} rules", places.len(), passed.len());
        (places.len(), j)
    }

    #[test]
    fn every_point_an_answer_prints_on_the_game_s_maps_passes_every_rule_it_says_it_passed() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let o: Opts = Opts::parse(&["find".to_string(), "x".to_string()]).unwrap();
        let mut s: Shelf = Shelf::open(&o).unwrap_or_else(|n| panic!("{}", n.msg));
        let mut wide: Vec<Target> = s.sized("ForestTemple").unwrap_or_else(|n| panic!("{}", n.msg)).into_iter().filter(|t| t.actor.starts_with(boxes::ENEMY) && (1.0..2.5).contains(&t.reach)).collect();
        wide.sort_by(|a, b| b.reach.total_cmp(&a.reach));
        let mut n: usize = 0;
        let mut by: usize = 0;
        for t in wide.iter().take(6) {
            let (k, _): (usize, Json) = rechecked(&format!("place ForestTemple --near {} --within 4 --count 10 --apart 0 --seed 3", t.hash));
            println!("round {} {} reach {}: {k}", t.actor, t.hash, t.reach);
            by += k;
        }
        assert!(by >= 10, "{by}");
        n += by;
        let flat: Vec<Target> = s.things("ForestTemple").unwrap_or_else(|n| panic!("{}", n.msg));
        let mut l: Land = land(&mut s, &o, "ForestTemple").unwrap_or_else(|n| panic!("{}", n.msg));
        let mut spotted: usize = 0;
        for t in wide.iter().take(6) {
            l.near(&mut s.lib, t.at[0], t.at[2]);
            let play: Play = Play::of(l.nav.as_ref(), &flat);
            let d: f64 = LINK.radius + 0.6 + t.reach / 2.0;
            let by_point: Option<V3> = (0..16).map(|k| k as f64 * std::f64::consts::TAU / 16.0).map(|a| [t.at[0] + d * a.sin(), t.at[1], t.at[2] + d * a.cos()]).find(|p| seek::fits(&within(&l, &flat, &play), &LINK, *p, true).is_ok());
            if let Some([x, y, z]) = by_point {
                let (_, _, j): (Shelf, Opts, Json) = ask(&format!("spot ForestTemple {x} {y} {z}"));
                let why: &str = j.get("refused").and_then(Json::as_arr).and_then(|r| r.first()).and_then(|r| r.get("why")).and_then(Json::as_str).unwrap_or("");
                println!("spot {x} {y} {z} by {} {}: {why}", t.actor, t.hash);
                assert!(why.starts_with("another actor stands there"), "{why}");
                spotted += 1;
            }
        }
        assert!(spotted > 0);
        for line in [
            "wall KakarikoVillage_Child --seed 2 --count 25".to_string(),
            "wall ForestTemple --seed 2 --count 25".to_string(),
            "place ForestTemple --seed 5 --count 30".to_string(),
            "place IceCavern --seed 5 --count 30".to_string(),
            "place ShadowTemple --seed 5 --count 30".to_string(),
            "place GerudoTrainingGround --seed 5 --count 30".to_string(),
            "place DeathMountainCrater_Adult --for Enemy_Keese --seed 5 --count 30".to_string(),
            "near KF Midos Top Left Chest --map KokiriForest_Child".to_string(),
            "tour KokiriForest_Child chests".to_string(),
            "wall SpiritTemple --near 6264353839168097479 --within 6 --count 10 --apart 0.5 --moving --seed 1".to_string(),
        ] {
            let (k, j): (usize, Json) = rechecked(&line);
            n += k;
            if line.starts_with("wall ") {
                let moving: bool = line.contains("--moving");
                let first: Option<&str> = j.get("passed").and_then(Json::as_arr).and_then(|p| p.first()).and_then(Json::as_str);
                assert_eq!(first, Some(wall_passed(moving)[0]), "{line}");
                let marked: usize = j.get("places").and_then(Json::as_arr).unwrap().iter().filter(|p| p.get("moves").is_some()).count();
                assert_eq!(marked > 0, moving, "{line}: {marked}");
            }
            if line.starts_with("place ForestTemple --seed") {
                for p in j.get("places").and_then(Json::as_arr).unwrap().iter().take(5) {
                    let [x, y, z]: V3 = xyz(p, "at");
                    n += rechecked(&format!("spot ForestTemple {x} {y} {z}")).0;
                }
            }
        }
        assert!(n > 100, "{n}");
    }

    #[test]
    fn every_place_a_drop_prints_on_the_game_s_maps_passes_the_drop_rule_it_says_it_passed() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let mut n: usize = 0;
        for map in ["KokiriForest_Child", "KakarikoVillage_Child", "ForestTemple"] {
            let (_, _, j): (Shelf, Opts, Json) = ask(&format!("place {map} --seed 4 --count 6"));
            for p in j.get("places").and_then(Json::as_arr).unwrap() {
                let [x, y, z]: V3 = xyz(p, "at");
                for up in [0.5, 2.0, 6.0] {
                    let (k, a): (usize, Json) = rechecked(&format!("spot {map} {x} {} {z} --drop 8", y + up));
                    let dropped: Option<f64> = a.get("places").and_then(Json::as_arr).and_then(|r| r.first()).and_then(|r| r.get("dropped")).and_then(Json::as_f64);
                    println!("{map} up {up}: {k} {dropped:?}");
                    n += k;
                }
            }
        }
        assert!(n > 10, "{n}");
    }

    #[test]
    fn every_place_a_file_of_points_prints_passes_every_rule_it_says_it_passed() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let mut list: Vec<String> = Vec::new();
        for map in ["KokiriForest_Child", "ForestTemple"] {
            let (_, _, j): (Shelf, Opts, Json) = ask(&format!("place {map} --seed 4 --count 5"));
            for p in j.get("places").and_then(Json::as_arr).unwrap() {
                let [x, y, z]: V3 = xyz(p, "at");
                for up in [0.0, 2.0, 6.0] {
                    list.push(format!("{{\"map\": \"{map}\", \"x\": {x}, \"y\": {}, \"z\": {z}}}", y + up));
                }
            }
        }
        let d: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr-map-points-rules-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f: std::path::PathBuf = d.join("points.json");
        std::fs::write(&f, format!("[{}]", list.join(", "))).unwrap();
        let v: Vec<String> = ["spot", "--file", &f.to_string_lossy(), "--drop", "8"].iter().map(|w| w.to_string()).collect();
        let o: Opts = Opts::parse(&v).unwrap();
        let mut s: Shelf = Shelf::open(&o).unwrap_or_else(|n| panic!("{}", n.msg));
        let j: Json = spot(&mut s, &o).unwrap_or_else(|n| panic!("{}", n.msg)).json;
        let passed: Vec<String> = j.get("passed").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).map(str::to_string).collect();
        assert!(passed.iter().any(|r| r.starts_with("drop:")));
        assert!(j.get("not_checked").and_then(Json::as_arr).unwrap().iter().any(|n| n.as_str() == Some(WATER)));
        let mut lands: BM<String, (Land, Vec<Target>)> = BM::new();
        let (mut n, mut by_drop): (usize, usize) = (0, 0);
        for a in j.get("answers").and_then(Json::as_arr).unwrap() {
            let map: String = a.get("map").and_then(Json::as_str).unwrap().to_string();
            if !lands.contains_key(&map) {
                let l: Land = land(&mut s, &o, &map).unwrap_or_else(|n| panic!("{}", n.msg));
                let things: Vec<Target> = s.sized(&map).unwrap_or_else(|n| panic!("{}", n.msg));
                lands.insert(map.clone(), (l, things));
            }
            let (l, things): &mut (Land, Vec<Target>) = lands.get_mut(&map).unwrap();
            let from: V3 = xyz(a, "at");
            for p in a.get("places").and_then(Json::as_arr).unwrap() {
                let at: V3 = xyz(p, "at");
                l.near(&mut s.lib, at[0], at[2]);
                let sc: Scene = scene(l, things);
                let dropped: f64 = p.get("dropped").and_then(Json::as_f64).unwrap();
                for r in &passed {
                    let ok: bool = if r.starts_with("drop:") { holds_drop(&sc, &LINK, from, at, dropped, 8.0) } else { holds(&sc, &LINK, at, 0, r) };
                    assert!(ok, "{map} {from:?}: {r} fails at {p}");
                }
                n += 1;
                by_drop += usize::from(dropped > 0.0);
            }
        }
        let _ = std::fs::remove_file(&f);
        println!("{n} places rechecked, {by_drop} of them after a fall");
        assert!(n > 15 && by_drop > 3, "{n} {by_drop}");
    }

    #[test]
    fn a_tour_says_short_when_it_leaves_a_stop_out() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let mut seen: [bool; 2] = [false; 2];
        for line in ["tour KokiriForest_Child chests", "tour ForestTemple enemies"] {
            let (_, _, j): (Shelf, Opts, Json) = ask(line);
            let left: bool = !j.get("refused").and_then(Json::as_arr).unwrap().is_empty();
            println!("{line}: left a stop out {left}");
            assert_eq!(j.get("short").and_then(Json::as_bool), Some(left), "{line}");
            seen[usize::from(left)] = true;
        }
        assert_eq!(seen, [true; 2]);
    }

    #[test]
    fn floor_with_open_leaves_out_what_moves_or_is_switched() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let rows = |j: &Json| {
            let all: &[Json] = j.get("floors").and_then(Json::as_arr).unwrap();
            let moving = |f: &&Json| f.get("is").and_then(Json::as_arr).unwrap().iter().any(|x| x.as_str() == Some("moves or is switched"));
            (all.iter().filter(moving).count(), all.len())
        };
        let line: &str = "floor SpiritTemple 7.344 159.418 -46.295 --reach 20";
        let (_, _, whole): (Shelf, Opts, Json) = ask(line);
        let (_, _, open): (Shelf, Opts, Json) = ask(&format!("{line} --open"));
        let ((moving, all), (left, kept)): ((usize, usize), (usize, usize)) = (rows(&whole), rows(&open));
        println!("{line}: {all} rows, {moving} of them moving, {kept} with --open");
        assert!(moving > 0);
        assert_eq!((left, kept), (0, all - moving));
    }

    #[test]
    fn open_says_in_every_answer_that_what_it_left_out_was_not_checked() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        for line in [
            "near KF Midos Top Left Chest --map KokiriForest_Child",
            "tour KokiriForest_Child chests",
            "place KokiriForest_Child --count 1 --seed 1",
            "wall KokiriForest_Child --count 1 --seed 1",
            "spot KokiriForest_Child 0 0 0",
            "judge KokiriForest_Child",
            "floor KokiriForest_Child 0 0 0",
        ] {
            for open in [false, true] {
                let asked: String = format!("{line}{}", if open { " --open" } else { "" });
                let (_, _, j): (Shelf, Opts, Json) = ask(&asked);
                let said: bool = j.get("notes").and_then(Json::as_arr).unwrap().iter().any(|n| n.as_str() == Some(LEFT_OUT));
                assert_eq!(said, open, "{asked}");
                let has = |k: &str| j.get(k).and_then(Json::as_arr).is_some_and(|a| a.iter().any(|n| n.as_str() == Some(WATER)));
                assert!(has("not_checked") || has("notes"), "{asked}");
            }
        }
    }

    #[test]
    fn every_command_that_judges_a_place_says_water_is_unsure() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        for line in [
            "near KF Midos Top Left Chest --map KokiriForest_Child",
            "tour KokiriForest_Child chests",
            "place KokiriForest_Child --count 1 --seed 1",
            "wall KokiriForest_Child --count 1 --seed 1",
            "spot KokiriForest_Child 0 0 0",
        ] {
            let (_, _, j): (Shelf, Opts, Json) = ask(line);
            let not: Vec<&str> = j.get("not_checked").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).collect();
            assert_eq!(not.iter().filter(|n| **n == WATER).count(), 1, "{line}");
        }
        for line in ["judge KokiriForest_Child", "floor KokiriForest_Child 0 0 0"] {
            let (_, _, j): (Shelf, Opts, Json) = ask(line);
            let notes: Vec<&str> = j.get("notes").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).collect();
            assert_eq!(notes.iter().filter(|n| **n == WATER).count(), 1, "{line}");
            assert!(j.get("not_checked").is_none(), "{line}");
        }
        for line in ["near KF Midos Top Left Chest --map KokiriForest_Child --open", "place KokiriForest_Child --count 1 --seed 1 --open"] {
            let (_, _, j): (Shelf, Opts, Json) = ask(line);
            let not: Vec<&str> = j.get("not_checked").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).collect();
            assert!(not.contains(&WATER), "{line}");
        }
    }

    fn boxed_line(j: &Json, k: &str, line: &str) {
        let rows: Vec<&str> = j.get(k).and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).collect();
        let said: Vec<&&str> = rows.iter().filter(|n| n.contains("air walls: ") && n.contains("boxed from their packs")).collect();
        assert_eq!(said.len(), 1, "{line}: {rows:?}");
        assert!(said[0].contains("PushAirWall_"), "{line}: {}", said[0]);
        assert!(rows.contains(&OTHER_BODIES) || k == "notes", "{line}");
    }

    #[test]
    fn every_command_says_which_air_walls_it_boxed_where_the_map_has_them() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let p: &str = "-19.016 100.019 -19.078";
        for line in [
            "place ForestTemple --count 1 --seed 1".to_string(),
            "wall ForestTemple --count 1 --seed 1".to_string(),
            format!("spot ForestTemple {p}"),
            "near 5306318520835485827 --map ForestTemple --any-side".to_string(),
            "tour ForestTemple enemies".to_string(),
        ] {
            let (_, _, j): (Shelf, Opts, Json) = ask(&line);
            boxed_line(&j, "not_checked", &line);
        }
        for line in ["judge ForestTemple".to_string(), format!("floor ForestTemple {p}")] {
            let (_, _, j): (Shelf, Opts, Json) = ask(&line);
            boxed_line(&j, "notes", &line);
        }
        let line: String = format!("ray ForestTemple {p} --dir 1,0,0 --length 10");
        let v: Vec<String> = line.split_whitespace().map(str::to_string).collect();
        let o: Opts = Opts::parse(&v).unwrap();
        let mut s: Shelf = Shelf::open(&o).unwrap_or_else(|n| panic!("{}", n.msg));
        let j: Json = crate::ray::ray(&mut s, &o).unwrap_or_else(|n| panic!("{line}: {}", n.msg)).json;
        boxed_line(&j, "not_checked", &line);
        let d: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr-map-points-walls-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f: std::path::PathBuf = d.join("points.json");
        std::fs::write(&f, "[{\"map\": \"ForestTemple\", \"x\": -19.016, \"y\": 100.019, \"z\": -19.078}, {\"map\": \"InsideTheDekuTree\", \"x\": -12.0, \"y\": 119.3, \"z\": 0.0}]").unwrap();
        let v: Vec<String> = ["spot", "--file", &f.to_string_lossy()].iter().map(|w| w.to_string()).collect();
        let o: Opts = Opts::parse(&v).unwrap();
        let mut s: Shelf = Shelf::open(&o).unwrap_or_else(|n| panic!("{}", n.msg));
        let j: Json = spot(&mut s, &o).unwrap_or_else(|n| panic!("{}", n.msg)).json;
        let rows: Vec<&str> = j.get("not_checked").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).collect();
        for map in ["ForestTemple", "InsideTheDekuTree"] {
            let mine: Vec<&&str> = rows.iter().filter(|n| n.starts_with(&format!("{map}: air walls: ")) && n.contains("boxed from their packs")).collect();
            assert_eq!(mine.len(), 1, "{map}: {rows:?}");
        }
        assert!(rows.iter().filter(|n| n.contains("air walls: ")).all(|n| n.starts_with("ForestTemple: ") || n.starts_with("InsideTheDekuTree: ")), "{rows:?}");
    }
}
