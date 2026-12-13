use std::path::Path as P;

use ootrr_core::json::Json;

use crate::audit::{self, Collected};
use crate::audit_facts::{self as facts, YES};
use crate::cli::{Ask, No, Said, Shelf, said, said_code};
use crate::cut::{self, Piece, Sheet};
use crate::land::Land;
use crate::mat::{V3, add, mul};
use crate::names::Names;
use crate::opts::Opts;
use crate::rules::{Place, Span};
use crate::seek::{self, Play, Scene, Stand};
use crate::solid::Solid;
use crate::spots;
use crate::target::{self, Target, checks, vec};

const FACE: f64 = 2.0;
const CAMERA: &str = "orbit";
const DISTANCE: f64 = 6.0;
const YAW: f64 = 0.6;
const PITCH: f64 = -0.7;
const CHOICES: usize = 40;

pub fn encode(t: &str) -> String {
    let mut out: String = String::new();
    for b in t.bytes() {
        match b {
            b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'*' | b'-' | b'.' | b'_' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out += &format!("%{b:02X}"),
        }
    }
    out
}

fn short(v: f64) -> String {
    let r: f64 = (v * 1000.0).round() / 1000.0 + 0.0;
    r.to_string()
}

pub fn link(map: &str, check: &str, at: V3) -> String {
    let cam: Vec<String> = [at[0], at[1], at[2], DISTANCE, YAW, PITCH].iter().map(|v| short(*v)).collect();
    format!("#map={}&cam={CAMERA},{}&check={}", encode(map), cam.join(","), encode(check))
}

pub fn face_point(at: V3, facing: V3) -> V3 {
    add(at, mul(facing, FACE))
}

pub fn warp(got: &Result<Stand, String>) -> Json {
    match got {
        Ok(s) => spots::place_json(&s.place, s.facing)
            .with("found", true.into())
            .with("face_point", vec(face_point(s.place.at, s.facing)))
            .with("from_target", Json::Num(crate::ask::round(s.dist)))
            .with("sees_it", s.clear.into())
            .with("walked", false.into()),
        Err(e) => Json::obj().with("found", false.into()).with("at", Json::Null).with("reasons", Json::strs([e.as_str()])).with("walked", false.into()),
    }
}

fn answer(r: &Json, k: &str) -> Option<bool> {
    r.get(k).and_then(|f| f.get("answer")).and_then(Json::as_str).map(|a| a == YES)
}

fn point(j: &Json) -> Option<V3> {
    let v: Vec<f64> = j.as_arr()?.iter().filter_map(Json::as_f64).collect();
    v.try_into().ok()
}

pub fn floor_of(r: &Json) -> Option<f64> {
    if answer(r, "floor") != Some(true) {
        return None;
    }
    r.get("floor")?.get("y")?.as_f64()
}

pub fn nearest_of(r: &Json) -> Option<V3> {
    if answer(r, "nearest") != Some(true) {
        return None;
    }
    point(r.get("nearest")?.get("at")?)
}

pub fn pieces_of(s: &Solid) -> Vec<Piece> {
    (0..s.len()).map(|i| s.tri(i)).map(|(tri, normal, flags)| Piece { tri, normal, flags }).collect()
}

fn mesh_of(l: &Land) -> Option<Vec<Vec<V3>>> {
    let n: &ootrr_core::difficulty::ground::Ground = l.nav.as_ref()?;
    Some(n.faces.iter().map(|f| f.pts.iter().map(|p| p.map(f64::from)).collect()).collect())
}

fn sheet(l: &Land, t: &Target, r: &Json, map: &str, check: &str, got: &Result<Stand, String>, why: Option<&str>) -> Sheet {
    let mut notes: Vec<String> = l.notes.clone();
    notes.extend(l.wall_lines());
    notes.dedup();
    Sheet {
        title: format!("{check} on {map}: {} {}", t.actor, t.hash),
        actor: t.at,
        facing: t.forward(),
        floor: floor_of(r),
        warp: got.as_ref().ok().map(|s| (s.place.at, face_point(s.place.at, s.facing))),
        nearest: nearest_of(r),
        pieces: pieces_of(&l.solid),
        mesh: mesh_of(l),
        not_read: facts::unread(&l.solid, t.at).or(why).map(str::to_string),
        notes,
    }
}

fn text(r: &Json, k: &str) -> String {
    r.get(k).and_then(Json::as_str).unwrap_or("").to_string()
}

fn no_actor(label: &str) -> Json {
    Json::obj().with("check", label.into()).with("walked", false.into()).with("entries", Json::Arr(Vec::new())).with("notes", Json::strs(["no map file holds an actor of this check: a build may make it"]))
}

fn written(p: &P, sh: &Sheet, map: &str, hash: Option<&str>, read: bool) -> Ask<Json> {
    let d: cut::Drawn = cut::draw(sh);
    cut::write(p, &d.svg).map_err(No::from)?;
    let mut j: Json = Json::obj().with("file", p.display().to_string().as_str().into()).with("map", map.into());
    if let Some(h) = hash {
        j.put("hash", h.into());
    }
    j.put("triangles_in_window", Json::Int(d.found as i64));
    j.put("triangles_drawn", Json::Int(d.drawn as i64));
    j.put("bytes", Json::Int(d.svg.len() as i64));
    j.put("collision_read", read.into());
    Ok(j)
}

const SIDE_FACING: V3 = [0.0, 0.0, 1.0];

pub fn round(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    if o.open {
        return Err(No::from("cut takes no --open: it draws all of the collision".to_string()));
    }
    let Some(file) = &o.cut else {
        return Err(No::from("cut needs --cut <file.svg>".to_string()));
    };
    cut::refuse(file).map_err(No::from)?;
    let map: String = s.map(&o.words[0])?;
    let p: V3 = o.at()?;
    let all: Vec<Target> = s.things(&map)?;
    let mut land: Land = audit::land_for(&mut s.lib, &s.names, &map)?;
    land.near(&mut s.lib, p[0], p[2]);
    let why: Option<&str> = facts::unread(&land.solid, p);
    let play: Play = Play::of(land.nav.as_ref(), &all);
    let scene: Scene = Scene { solid: &land.solid, nav: land.nav.as_ref(), things: &all, play: Some(&play) };
    let here: Option<Place> = seek::fits(&scene, &o.link(), p, !o.any_floor).ok();
    let mut notes: Vec<String> = land.notes.clone();
    notes.extend(land.wall_lines());
    notes.dedup();
    let sh: Sheet = Sheet {
        title: format!("{} {} {} on {map}", short(p[0]), short(p[1]), short(p[2])),
        actor: p,
        facing: SIDE_FACING,
        floor: crate::rules::ground(&land.solid, p, Span { up: 1.5, down: 1.5 }, 0, 0).map(|h| h.at[1]),
        warp: Some((p, face_point(p, SIDE_FACING))),
        nearest: here.map(|h| h.at),
        pieces: pieces_of(&land.solid),
        mesh: mesh_of(&land),
        not_read: why.map(str::to_string),
        notes: notes.clone(),
    };
    let j: Json = written(file, &sh, &map, None, why.is_none())?;
    said(Json::obj().with("map", map.as_str().into()).with("at", vec(p)).with("cut", j).with("notes", Json::strs(notes.iter().map(String::as_str))), true)
}

pub fn run(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    if o.open {
        return Err(No::from("show takes no --open: it gives the rows audit gives, and the warp place near gives".to_string()));
    }
    if let Some(p) = &o.cut {
        cut::refuse(p).map_err(No::from)?;
    }
    let want: String = o.tail(0);
    let named: Vec<(String, Vec<usize>)> = checks(&s.names, &want);
    let (label, _): (String, Vec<usize>) = match &named[..] {
        [] => {
            let low: String = want.trim().to_lowercase();
            return match s.names.logic.names().find(|n| n.to_lowercase() == low) {
                Some(n) => said(no_actor(n), false),
                None => Err(No::from(format!("nothing is a check called {want}: see the command find"))),
            };
        }
        [one] => one.clone(),
        _ => {
            let msg: String = format!("{want} could be {} checks: name one", named.len());
            return Err(No { msg, choices: named.iter().take(CHOICES).map(|n| Json::obj().with("check", n.0.as_str().into())).collect() });
        }
    };
    let loaded: audit::Loaded = audit::load(&mut s.lib, &s.names, &[], &mut Vec::new());
    let mut maps: Vec<String> = audit::maps_with(&loaded.book, &label);
    if let Some(m) = &o.map {
        let m: String = s.map(m)?;
        if !maps.contains(&m) {
            let msg: String = format!("{label} is not on {m}");
            return Err(No { msg, choices: maps.iter().map(|x| Json::from(x.as_str())).collect() });
        }
        maps = vec![m];
    }
    if maps.is_empty() {
        return said(no_actor(&label), false);
    }
    let Shelf { lib, names } = s;
    let names: &Names = names;
    let Collected { c, rows, maps: read, .. } = audit::collect_from(lib, names, loaded, maps.clone(), &None, Some(&label), &mut Vec::new())?;
    let mut entries: Vec<Json> = Vec::new();
    let mut first: Option<Json> = None;
    let mut drawn: usize = 0;
    let mut cut_json: Json = Json::Null;
    let mut gone: Option<String> = None;
    for map in &maps {
        let here: Vec<&Json> = rows.iter().filter(|r| text(r, "map") == *map).collect();
        let all: Vec<Target> = target::targets(lib, names, map)?;
        let mut actors: Vec<Json> = Vec::new();
        let read_it: Result<(Land, Option<String>), String> = match c.book.get(map) {
            Some(m) => audit::land_of(lib, map, m),
            None => Err("the actors of the map were not read".to_string()),
        };
        for r in &here {
            let hash: String = text(r, "hash");
            let Some(t) = all.iter().find(|t| t.hash.to_string() == hash) else {
                continue;
            };
            let got: Result<Stand, String> = match &read_it {
                Ok((land, None)) => spots::stand_in(land, o, &all, t),
                Ok((_, Some(why))) | Err(why) => Err(why.clone()),
            };
            let (land, why): (Option<&Land>, Option<&str>) = match &read_it {
                Ok((l, w)) => (Some(l), w.as_deref()),
                Err(e) => (None, Some(e.as_str())),
            };
            if gone.is_none() {
                gone = lost(map, c.book.contains_key(map), land.is_some(), why);
            }
            actors.push(Json::obj().with("hash", hash.as_str().into()).with("actor", t.actor.as_str().into()).with("at", vec(t.at)).with("link", link(map, &label, t.at).into()).with("warp", warp(&got)));
            drawn += 1;
            if let Some(p) = &o.cut
                && first.is_none()
                && let Some(land) = land
            {
                cut_json = written(p, &sheet(land, t, r, map, &label, &got, why), map, Some(&hash), why.is_none() && land_read(land, t))?;
                first = Some(cut_json.clone());
            }
        }
        let info: Option<&Json> = read.iter().find(|m| text(m, "map") == *map);
        entries.push(
            Json::obj()
                .with("map", map.as_str().into())
                .with("read", info.and_then(|m| m.get("read")).cloned().unwrap_or(Json::Null))
                .with("why", info.map(|m| text(m, "why")).unwrap_or_default().as_str().into())
                .with("rows", Json::Arr(here.iter().map(|r| (*r).clone()).collect()))
                .with("actors", Json::Arr(actors)),
        );
    }
    if o.cut.is_some() && first.is_some() && drawn > 1 {
        cut_json.put("other_actors_not_drawn", Json::Int(drawn as i64 - 1));
    }
    let any: bool = rows.iter().any(|r| text(r, "check") == label);
    let mut j: Json = Json::obj().with("check", label.as_str().into()).with("walked", false.into()).with("entries", Json::Arr(entries));
    if o.cut.is_some() {
        j.put("cut", if first.is_some() { cut_json } else { none_drawn(gone) });
    }
    if !any {
        return said(j, false);
    }
    let code: u8 = if audit::unread_rows(&rows) { 3 } else { 0 };
    said_code(j, code)
}

fn lost(map: &str, actors: bool, land: bool, why: Option<&str>) -> Option<String> {
    match (actors, land) {
        (false, _) => Some(format!("the actors of {map} were not read")),
        (true, false) => why.map(|w| format!("the collision could not be read: {map}: {w}")),
        (true, true) => None,
    }
}

fn none_drawn(gone: Option<String>) -> Json {
    let why: String = gone.unwrap_or_else(|| "no actor of the check was found to draw".to_string());
    Json::obj().with("file", Json::Null).with("why", why.as_str().into())
}

fn land_read(l: &Land, t: &Target) -> bool {
    facts::unread(&l.solid, t.at).is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit_facts::{NO, NOT_READ, fact};
    use crate::body::HIDDEN;
    use crate::rules::Place;

    fn stand(at: V3, facing: V3) -> Stand {
        Stand { place: Place { at, slope: 0.0, nav: Some(true), patch: 3.0, part: None, of: 0, moves: false }, facing, dist: 2.0, between: None, clear: true }
    }

    #[test]
    fn a_name_is_encoded_the_way_the_page_s_url_parameters_are() {
        assert_eq!(encode("KF Midos Bottom Left Chest"), "KF+Midos+Bottom+Left+Chest");
        assert_eq!(encode("a&b=c#d%e"), "a%26b%3Dc%23d%25e");
        assert_eq!(encode("x-1.5_y*z~"), "x-1.5_y*z%7E");
        assert_eq!(encode("\u{e9}"), "%C3%A9");
    }

    #[test]
    fn the_link_has_the_map_the_camera_on_the_actor_and_the_check_in_the_page_s_order_of_numbers() {
        assert_eq!(link("KokiriForest_Child", "KF Midos Bottom Left Chest", [-1.5, 10.0, 2.0004]), "#map=KokiriForest_Child&cam=orbit,-1.5,10,2,6,0.6,-0.7&check=KF+Midos+Bottom+Left+Chest");
        let l: String = link("M", "a&b", [0.0, -0.0, 1.0]);
        assert_eq!(l, "#map=M&cam=orbit,0,0,1,6,0.6,-0.7&check=a%26b");
    }

    #[test]
    fn the_face_point_is_two_along_the_facing_and_a_warp_without_a_place_gives_its_reasons() {
        assert_eq!(face_point([1.0, 2.0, 3.0], [0.0, 0.0, -1.0]), [1.0, 2.0, 1.0]);
        assert_eq!(face_point([1.0, 2.0, 3.0], [1.0, 0.0, 0.0]), [3.0, 2.0, 3.0]);
        let w: Json = warp(&Ok(stand([1.0, 2.0, 3.0], [0.0, 0.0, -1.0])));
        let at = |j: &Json, k: &str| point(j.get(k).unwrap()).unwrap();
        assert_eq!((at(&w, "at"), at(&w, "facing"), at(&w, "face_point")), ([1.0, 2.0, 3.0], [0.0, 0.0, -1.0], [1.0, 2.0, 1.0]));
        assert_eq!((w.get("found").and_then(Json::as_bool), w.get("sees_it").and_then(Json::as_bool)), (Some(true), Some(true)));
        assert_eq!(w.get("yaw").and_then(Json::as_f64), Some(180.0));
        let no: Json = warp(&Err("1 in front: a wall".to_string()));
        assert_eq!((no.get("found").and_then(Json::as_bool), no.get("at")), (Some(false), Some(&Json::Null)));
        assert_eq!(no.get("reasons").and_then(Json::as_arr).map(|a| a.len()), Some(1));
        assert!(no.get("face_point").is_none());
    }

    #[test]
    fn a_cut_with_nothing_drawn_gives_the_reason_the_collision_was_not_read() {
        let why = |g: Option<&str>| none_drawn(g.map(str::to_string)).get("why").and_then(Json::as_str).unwrap_or("").to_string();
        assert_eq!(why(None), "no actor of the check was found to draw");
        assert_eq!(why(lost("M", true, false, Some("the collision of this map can't be read")).as_deref()), "the collision could not be read: M: the collision of this map can't be read");
        assert_eq!(why(lost("M", false, false, Some("the actors of the map were not read")).as_deref()), "the actors of M were not read");
        assert_eq!(lost("M", true, true, Some("a tile")), None);
        assert!(none_drawn(None).get("file").is_some_and(|f| matches!(f, Json::Null)));
    }

    #[test]
    fn a_warp_place_says_it_was_never_walked_found_or_not() {
        for w in [warp(&Ok(stand([1.0, 2.0, 3.0], [0.0, 0.0, -1.0]))), warp(&Err("x".to_string()))] {
            assert_eq!(w.get("walked").and_then(Json::as_bool), Some(false));
        }
    }

    #[test]
    fn the_floor_and_the_nearest_place_are_read_from_a_row_only_when_the_row_says_yes() {
        let row: Json = Json::obj().with("floor", fact(YES, "x").with("y", Json::Num(1.5))).with("nearest", fact(YES, "x").with("at", vec([1.0, 2.0, 3.0])));
        assert_eq!((floor_of(&row), nearest_of(&row)), (Some(1.5), Some([1.0, 2.0, 3.0])));
        for a in [NO, NOT_READ] {
            let r: Json = Json::obj().with("floor", fact(a, "x").with("y", Json::Num(1.5))).with("nearest", fact(a, "x").with("at", vec([1.0, 2.0, 3.0])));
            assert_eq!((floor_of(&r), nearest_of(&r)), (None, None), "{a}");
        }
        assert_eq!((floor_of(&Json::obj()), nearest_of(&Json::obj())), (None, None));
    }

    #[test]
    fn the_triangles_of_a_solid_keep_their_flags_for_the_drawing() {
        let mut s: Solid = Solid::default();
        s.put([[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]], HIDDEN, 7);
        s.put([[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], 0, 8);
        let p: Vec<Piece> = pieces_of(&s);
        assert_eq!((p.len(), p[0].flags, p[1].flags), (2, HIDDEN, 0));
        assert!(p[0].normal[1].abs() > 0.99 && p[1].normal[1].abs() < 0.01);
    }

    fn opts(t: &str) -> Opts {
        Opts::parse(&t.split_whitespace().map(str::to_string).collect::<Vec<String>>()).unwrap()
    }

    fn said_for(t: &str) -> Option<(Said, Opts)> {
        std::env::var(crate::opts::ENV).ok()?;
        let o: Opts = opts(t);
        let mut s: Shelf = Shelf::open(&o).ok().unwrap();
        let said: Said = run(&mut s, &o).ok().unwrap();
        Some((said, o))
    }

    fn refusal(t: &str) -> Option<No> {
        std::env::var(crate::opts::ENV).ok()?;
        let o: Opts = opts(t);
        let mut s: Shelf = Shelf::open(&o).ok().unwrap();
        run(&mut s, &o).err()
    }

    fn entries(s: &Said) -> &[Json] {
        s.json.get("entries").and_then(Json::as_arr).unwrap()
    }

    fn well_formed(svg: &str) {
        let mut stack: Vec<String> = Vec::new();
        let mut rest: &str = svg;
        while let Some(i) = rest.find('<') {
            let end: usize = rest[i..].find('>').unwrap() + i;
            let tag: &str = &rest[i + 1..end];
            rest = &rest[end + 1..];
            if tag.starts_with('/') {
                assert_eq!(stack.pop().as_deref(), Some(&tag[1..]), "{tag}");
            } else if !tag.ends_with('/') {
                stack.push(tag.split_whitespace().next().unwrap().to_string());
            }
        }
        assert!(stack.is_empty(), "{stack:?}");
        for (i, _) in svg.match_indices('&') {
            assert!(["&amp;", "&lt;", "&gt;", "&quot;", "&#39;"].iter().any(|k| svg[i..].starts_with(k)), "{}", &svg[i..i + 12]);
        }
    }

    fn round_for(t: &str) -> Option<Ask<Said>> {
        std::env::var(crate::opts::ENV).ok()?;
        let o: Opts = opts(t);
        let mut s: Shelf = Shelf::open(&o).ok().unwrap();
        Some(round(&mut s, &o))
    }

    #[test]
    fn a_cut_round_a_place_draws_the_collision_there_and_says_what_it_read() {
        let Some(d) = cut::scratch("cut-place") else {
            return;
        };
        let f: std::path::PathBuf = d.join("at.svg");
        let po: Opts = opts("place KokiriForest_Child --seed 3 --count 1");
        let Ok(mut s) = Shelf::open(&po) else {
            return;
        };
        let at: V3 = point(spots::place(&mut s, &po).ok().unwrap().json.get("places").and_then(Json::as_arr).unwrap()[0].get("at").unwrap()).unwrap();
        let t: String = format!("cut KokiriForest_Child {} {} {} --cut {}", at[0], at[1], at[2], f.display());
        let j: Json = round(&mut s, &opts(&t)).ok().unwrap().json;
        let c: &Json = j.get("cut").unwrap();
        assert_eq!(c.get("file").and_then(Json::as_str), Some(f.display().to_string().as_str()));
        assert!(c.get("hash").is_none() && c.get("triangles_in_window").and_then(Json::as_i64).is_some_and(|n| n > 0), "{c}");
        assert_eq!(c.get("collision_read").and_then(Json::as_bool), Some(true));
        let svg: String = std::fs::read_to_string(&f).unwrap();
        well_formed(&svg);
        assert!(svg.contains(">actor<") && svg.contains(">nearest<"));
        assert_eq!(c.get("bytes").and_then(Json::as_i64), Some(svg.len() as i64));
        let again: No = round(&mut s, &opts(&t)).err().unwrap();
        assert!(again.msg.contains("exists"), "{}", again.msg);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_cut_round_a_door_wall_draws_its_box_as_hidden_and_moving_and_carries_the_air_walls_line() {
        let Some(d) = cut::scratch("cut-door") else {
            return;
        };
        let f: std::path::PathBuf = d.join("door.svg");
        let Some(j) = round_for(&format!("cut InsideTheDekuTree -12.0 119.3 0.0 --cut {}", f.display())).and_then(Result::ok).map(|s| s.json) else {
            return;
        };
        let notes: Vec<&str> = j.get("notes").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).collect();
        assert!(notes.iter().any(|n| n.starts_with("air walls: ") && n.contains("boxed from their packs") && n.contains("PushAirWall_DoorFront")), "{notes:?}");
        let svg: String = std::fs::read_to_string(&f).unwrap();
        well_formed(&svg);
        assert!(svg.contains(" mh\""), "the box is not drawn dash-dotted");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_cut_needs_its_file_takes_no_open_and_a_place_off_the_map_is_drawn_unread_or_empty() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let Some(d) = cut::scratch("cut-bad") else {
            return;
        };
        let want = |t: &str| round_for(t).unwrap().err().unwrap().msg;
        assert!(want("cut KokiriForest_Child 0 0 0").contains("--cut <file.svg>"));
        assert!(want(&format!("cut KokiriForest_Child 0 0 0 --open --cut {}", d.join("o.svg").display())).contains("--open"));
        assert!(want(&format!("cut KokiriForest_Child 0 0 0 --cut {}", d.join("nofolder").join("a.svg").display())).contains("doesn't exist"));
        assert!(want(&format!("cut KokiriForest_Child 0 zero 0 --cut {}", d.join("n.svg").display())).contains("no number"));
        let f: std::path::PathBuf = d.join("far.svg");
        let j: Json = round_for(&format!("cut KokiriForest_Child 9000 0 9000 --cut {}", f.display())).unwrap().ok().unwrap().json;
        assert_eq!(j.get("cut").and_then(|c| c.get("triangles_in_window")).and_then(Json::as_i64), Some(0));
        assert!(f.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn mido_s_bottom_left_chest_gives_its_row_its_link_and_a_warp_place_in_front_and_writes_a_cut() {
        let Some(d) = cut::scratch("show-chest") else {
            return;
        };
        let f: std::path::PathBuf = d.join("chest.svg");
        let Some((s, _)) = said_for(&format!("show KF Midos Bottom Left Chest --map KokiriForest_Child --cut {}", f.display())) else {
            return;
        };
        let e: &Json = &entries(&s)[0];
        let rows: &[Json] = e.get("rows").and_then(Json::as_arr).unwrap();
        assert_eq!((s.json.get("walked").and_then(Json::as_bool), rows.len()), (Some(false), 1));
        let r: &Json = &rows[0];
        let a: &Json = &e.get("actors").and_then(Json::as_arr).unwrap()[0];
        assert_eq!(text(r, "hash"), text(a, "hash"));
        assert_eq!(a.get("at"), r.get("at"));
        let link: String = text(a, "link");
        assert!(link.starts_with("#map=KokiriForest_Child&cam=orbit,") && link.ends_with("&check=KF+Midos+Bottom+Left+Chest"), "{link}");
        println!("{}", s.json);
        let w: &Json = a.get("warp").unwrap();
        if w.get("found").and_then(Json::as_bool) == Some(true) {
            let (at, fc, fp): (V3, V3, V3) = (point(w.get("at").unwrap()).unwrap(), point(w.get("facing").unwrap()).unwrap(), point(w.get("face_point").unwrap()).unwrap());
            for k in 0..3 {
                assert!((fp[k] - (at[k] + fc[k] * 2.0)).abs() < 0.002);
            }
        } else {
            assert!(!w.get("reasons").and_then(Json::as_arr).unwrap().is_empty());
        }
        let svg: String = std::fs::read_to_string(&f).unwrap();
        well_formed(&svg);
        assert!(svg.contains("KF Midos Bottom Left Chest") && !svg.contains("<script"));
        assert_eq!(s.json.get("cut").and_then(|c| c.get("collision_read")).and_then(Json::as_bool), Some(true));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn what_show_gives_for_a_check_is_the_row_audit_gives_for_it() {
        let Some((s, _)) = said_for("show KF Midos Bottom Left Chest --map KokiriForest_Child") else {
            return;
        };
        let o: Opts = opts("audit KokiriForest_Child");
        let mut sh: Shelf = Shelf::open(&o).ok().unwrap();
        let a: Said = audit::run(&mut sh, &o).ok().unwrap();
        let mine: &Json = &entries(&s)[0].get("rows").and_then(Json::as_arr).unwrap()[0];
        let theirs: &Json = a.json.get("rows").and_then(Json::as_arr).unwrap().iter().find(|r| text(r, "check") == "KF Midos Bottom Left Chest").unwrap();
        assert_eq!(mine.to_string(), theirs.to_string());
    }

    #[test]
    fn a_kakariko_pot_gives_its_rows_with_the_pair_and_one_entry_per_map() {
        let Some((s, _)) = said_for("show Kak Guard Tower Pot") else {
            return;
        };
        println!("{}", s.json);
        let all: &[Json] = entries(&s);
        assert!(!all.is_empty());
        let mut seen: Vec<String> = all.iter().map(|e| text(e, "map")).collect();
        seen.dedup();
        assert_eq!(seen.len(), all.len());
        for e in all {
            let rows: &[Json] = e.get("rows").and_then(Json::as_arr).unwrap();
            assert!(!rows.is_empty() && rows.iter().all(|r| text(r, "check") == "Kak Guard Tower Pot" && text(r, "map") == text(e, "map")));
            assert_eq!(rows.len(), e.get("actors").and_then(Json::as_arr).unwrap().len());
        }
    }

    #[test]
    fn a_pot_that_is_on_three_maps_is_shown_on_all_three_and_each_map_can_be_asked_for() {
        let Some((s, _)) = said_for("show Kak Near Impas House Pot 1") else {
            return;
        };
        let got: Vec<String> = entries(&s).iter().map(|e| text(e, "map")).collect();
        assert!(got.len() >= 3, "{got:?}");
        assert!(got.iter().any(|m| m == "KakarikoVillage_Child") && got.iter().any(|m| m.ends_with("Adult")) && got.iter().any(|m| m.ends_with("Adult_Alternative")), "{got:?}");
        let Some((one, _)) = said_for("show Kak Near Impas House Pot 1 --map KakarikoVillage_Adult") else {
            return;
        };
        assert_eq!(entries(&one).len(), 1);
    }

    #[test]
    fn a_logic_name_with_no_actor_is_answered_with_exit_1_and_not_refused() {
        let Some((s, _)) = said_for("show KF Shop Left Side Top Left") else {
            return;
        };
        assert!(!s.found);
        assert!(entries(&s).is_empty());
        assert_eq!(text(&s.json, "check"), "KF Shop Left Side Top Left");
    }

    #[test]
    fn on_a_map_with_no_grid_show_reads_the_collision_where_the_audit_row_says_floor_yes() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let Some(d) = cut::scratch("show-gridless") else {
            return;
        };
        let o: Opts = opts("audit WaterTemple");
        let Ok(mut sh) = Shelf::open(&o) else {
            let _ = std::fs::remove_dir_all(&d);
            return;
        };
        let a: Said = audit::run(&mut sh, &o).ok().unwrap();
        let rows: &[Json] = a.json.get("rows").and_then(Json::as_arr).unwrap();
        let r: &Json = rows.iter().find(|r| answer(r, "floor") == Some(true) && rows.iter().filter(|x| text(x, "check") == text(r, "check")).count() == 1).unwrap();
        let f: std::path::PathBuf = d.join("thief.svg");
        let Some((s, _)) = said_for(&format!("show {} --map WaterTemple --cut {}", text(r, "check"), f.display())) else {
            return;
        };
        assert_eq!(s.json.get("cut").and_then(|c| c.get("collision_read")).and_then(Json::as_bool), Some(true), "{}", s.json);
        let svg: String = std::fs::read_to_string(&f).unwrap();
        assert!(!svg.contains("collision not read"));
        for w in entries(&s)[0].get("actors").and_then(Json::as_arr).unwrap().iter().filter_map(|a| a.get("warp")) {
            let why: String = w.get("reasons").and_then(Json::as_arr).map(|a| a.iter().filter_map(Json::as_str).collect::<Vec<&str>>().join(" ")).unwrap_or_default();
            assert!(!why.contains("origin is a guess") && !why.contains("can't be opened"), "{why}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_fire_temple_chest_is_read_by_the_supported_origin_guess_and_the_cut_is_drawn() {
        let Some(d) = cut::scratch("show-fire") else {
            return;
        };
        let f: std::path::PathBuf = d.join("fire.svg");
        let Some((s, _)) = said_for(&format!("show Fire Temple Boss Key Chest --cut {}", f.display())) else {
            return;
        };
        let svg: String = std::fs::read_to_string(&f).unwrap();
        well_formed(&svg);
        assert!(!svg.contains("collision not read") && !svg.contains("collision: not read"));
        assert_eq!(s.json.get("cut").and_then(|c| c.get("collision_read")).and_then(Json::as_bool), Some(true));
        assert!(entries(&s)[0].get("rows").and_then(Json::as_arr).unwrap().iter().all(|r| answer(r, "floor") == Some(true)), "{}", s.json);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn an_unknown_or_ambiguous_check_and_a_bad_cut_are_refused_with_choices_before_any_work() {
        let Some(n) = refusal("show No Such Check Anywhere") else {
            return;
        };
        assert!(n.msg.contains("nothing is a check"));
        let m: No = refusal("show Pot").unwrap();
        assert!(m.msg.contains("could be") && m.choices.len() > 1);
        let n2: No = refusal("show KF Midos Bottom Left Chest --map HyruleField_Child").unwrap();
        assert!(n2.msg.contains("is not on") && !n2.choices.is_empty());
        let Some(d) = cut::scratch("show-bad") else {
            return;
        };
        std::fs::write(d.join("have.svg"), "x").unwrap();
        for (t, why) in [(format!("show KF Midos Bottom Left Chest --cut {}", d.join("have.svg").display()), "exists"), (format!("show KF Midos Bottom Left Chest --cut {}", d.join("no").join("a.svg").display()), "doesn't exist")] {
            assert!(refusal(&t).unwrap().msg.contains(why), "{t}");
        }
        assert_eq!(std::fs::read_to_string(d.join("have.svg")).unwrap(), "x");
        assert!(refusal("show KF Midos Bottom Left Chest --open").unwrap().msg.contains("--open"));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
