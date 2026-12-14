use std::collections::BTreeSet as BS;

use ootrr_core::byml::{Byml, Node};
use ootrr_core::difficulty::{extras, horde};
use ootrr_core::error::Res;
use ootrr_core::json::Json;

use crate::gs::{self, Class, Loaded, Paths, Said};
use crate::land::Land;
use crate::library::Library;
use crate::maps::{self, Def};
use crate::solid::Hit;

pub const SKULL: &str = "Enemy_Skulltula_Gold";
pub const NOCTURNAL: &str = "Enemy_Skulltula_Gold_Nocturnal";
pub const BOX: &str = "Obj_BrokenBox_A_";
pub const TREE: &str = "Obj_Tree_";
pub const NEAR: f64 = 4.0;
pub const GROUND_HIGH: f64 = 2.0;
pub const RANGED_LOW: f64 = 3.5;
pub const FLOOR_SLACK: f64 = 0.25;
pub const ON_FLOOR: f64 = 1.5;
pub const COUNTED: [&str; 3] = ["movable", "stay", "gimmick"];
const KINDS: [&str; 2] = ["Static", "Dynamic"];

#[derive(Clone, Debug)]
pub struct Skull {
    pub hash: u64,
    pub file: String,
    pub map: String,
    pub pos: [f64; 3],
    pub rot: [f64; 3],
    pub room: Option<i32>,
    pub nocturnal: bool,
}

#[derive(Default)]
pub struct Index {
    pub skulls: Vec<Skull>,
    pub notes: Vec<String>,
}

pub struct Thing {
    pub hash: u64,
    pub gyaml: String,
    pub pos: [f64; 3],
    pub rot: [f64; 3],
    pub room: Option<i32>,
}

pub struct Group {
    pub logic: String,
    pub refs: Vec<u64>,
}

#[derive(Default)]
pub struct Site {
    pub things: Vec<Thing>,
    pub groups: Vec<Group>,
}

fn hash_of(a: &Node) -> Option<u64> {
    match a.get("Hash")? {
        Node::U64(h) => Some(*h),
        Node::I64(h) => Some(*h as u64),
        Node::U32(h) => Some(*h as u64),
        _ => None,
    }
}

fn gyaml(a: &Node) -> &str {
    a.get("Gyaml").and_then(Node::as_str).unwrap_or("")
}

fn three(a: &Node, k: &str) -> [f64; 3] {
    maps::vec3(a.get(k)).unwrap_or([0.0; 3])
}

fn nocturnal(a: &Node) -> bool {
    a.get("Dynamic").and_then(|d| d.get(NOCTURNAL)) == Some(&Node::Bool(true))
}

fn nums(v: [f64; 3]) -> Json {
    Json::Arr(v.iter().map(|x| Json::Num((x * 1000.0).round() / 1000.0)).collect())
}

fn room_json(r: Option<i32>) -> Json {
    r.map_or(Json::Null, |v| Json::Int(v as i64))
}

fn doc(lib: &mut Library, rel: &str) -> Res<Option<Node>> {
    match lib.fs.read_opt(rel)? {
        Some(b) => {
            let raw: Vec<u8> = if rel.ends_with(".zs") { lib.fs.unpack(&b)? } else { b };
            Ok(Some(Byml::view(&raw)?))
        }
        None => Ok(None),
    }
}

pub fn scan(lib: &mut Library) -> Index {
    let mut defs: Vec<Def> = lib.defs.clone();
    defs.sort_by_key(|d| d.variant);
    let mut seen: BS<String> = BS::new();
    let mut out: Index = Index::default();
    for d in defs {
        for k in KINDS {
            let rel: String = d.banc_rel(k);
            if !seen.insert(rel.clone()) {
                continue;
            }
            let n: Node = match doc(lib, &rel) {
                Ok(Some(n)) => n,
                Ok(None) => continue,
                Err(e) => {
                    out.notes.push(format!("{rel} can't be read: {e}"));
                    continue;
                }
            };
            for a in n.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
                if gyaml(a) != SKULL {
                    continue;
                }
                let Some(h) = hash_of(a) else {
                    continue;
                };
                out.skulls.push(Skull { hash: h, file: rel.clone(), map: d.base.clone(), pos: three(a, "Translate"), rot: three(a, "Rotate"), room: extras::room(a), nocturnal: nocturnal(a) });
            }
        }
    }
    out
}

pub fn files_of(lib: &Library, map: &str) -> Res<Vec<String>> {
    let d: Def = lib.def(map)?;
    Ok(KINDS.iter().map(|k| d.banc_rel(k)).collect())
}

fn siblings(file: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![file.to_string()];
    for (a, b) in [("_Static.", "_Dynamic."), ("_Dynamic.", "_Static.")] {
        if file.contains(a) {
            out.push(file.replace(a, b));
        }
    }
    out
}

pub fn site(lib: &mut Library, files: &[String]) -> Res<Site> {
    let mut s: Site = Site::default();
    for f in files {
        let Some(n) = doc(lib, f)? else {
            continue;
        };
        for a in n.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
            if let Some(h) = hash_of(a) {
                s.things.push(Thing { hash: h, gyaml: gyaml(a).to_string(), pos: three(a, "Translate"), rot: three(a, "Rotate"), room: extras::room(a) });
            }
        }
        for g in n.get("AiGroups").and_then(Node::as_arr).unwrap_or(&[]) {
            let refs: Vec<u64> = g.get("References").and_then(Node::as_arr).unwrap_or(&[]).iter().filter_map(|r| match r.get("Reference") {
                Some(Node::U64(h)) => Some(*h),
                Some(Node::I64(h)) => Some(*h as u64),
                _ => None,
            }).collect();
            let logic: String = g.get("Logic").and_then(Node::as_str).unwrap_or("").rsplit('/').next().unwrap_or("").to_string();
            s.groups.push(Group { logic, refs });
        }
    }
    Ok(s)
}

fn rooms(s: &Site) -> Vec<([f32; 3], i32)> {
    s.things.iter().filter_map(|t| Some((t.pos.map(|v| v as f32), t.room?))).collect()
}

pub fn room_at(s: &Site, p: [f64; 3]) -> Option<i32> {
    horde::room_near(&rooms(s), p.map(|v| v as f32))
}

fn container_kind(g: &str) -> Option<&'static str> {
    if g.starts_with(BOX) {
        Some("crate")
    } else if g.starts_with(TREE) {
        Some("tree")
    } else {
        None
    }
}

fn attached_by(entries: &[Json], target: u64) -> Vec<String> {
    let t: String = target.to_string();
    entries
        .iter()
        .filter(|e| e.get("spots").and_then(Json::as_arr).unwrap_or(&[]).iter().any(|s| s.get("attach_hash").and_then(Json::as_str) == Some(t.as_str())))
        .filter_map(|e| e.get("hash").and_then(Json::as_str).map(str::to_string))
        .collect()
}

pub fn claimed_for(s: &Site, entries: &[Json], target: u64, gs_hash: u64) -> Vec<String> {
    let mut out: Vec<String> = s.groups.iter().filter(|g| g.refs.contains(&target) && !g.refs.contains(&gs_hash)).map(|g| format!("AiGroup {}", g.logic)).collect();
    out.extend(attached_by(entries, target).into_iter().filter(|h| *h != gs_hash.to_string()).map(|h| format!("the saved spots of GS {h}")));
    out
}

fn entries_of(l: &Loaded) -> Vec<Json> {
    gs::clean(&l.doc).get("entries").and_then(Json::as_arr).unwrap_or(&[]).to_vec()
}

fn entry_for<'a>(entries: &'a [Json], hash: &str) -> Option<&'a Json> {
    entries.iter().find(|e| e.get("hash").and_then(Json::as_str) == Some(hash))
}

pub fn decoy(file: &str) -> bool {
    horde::map_of(file).is_some_and(|m| horde::wanted(&m))
}

fn skull_json(k: &Skull) -> Json {
    Json::obj()
        .with("hash", k.hash.to_string().as_str().into())
        .with("file", k.file.as_str().into())
        .with("map_name", k.map.as_str().into())
        .with("pos", nums(k.pos))
        .with("rot", nums(k.rot))
        .with("room", room_json(k.room))
        .with("nocturnal", k.nocturnal.into())
}

pub fn state(idx: Option<&Index>, l: &Loaded, p: &Paths, why: &str) -> Json {
    let entries: Vec<Json> = entries_of(l);
    let skipped: BS<String> = gs::clean(&l.doc).get("skipped").and_then(Json::as_arr).unwrap_or(&[]).iter().filter_map(|s| s.get("name").and_then(Json::as_str)).map(str::to_string).collect();
    let mut rows: Vec<Json> = Vec::new();
    let (mut placed, mut total): (usize, usize) = (0, 0);
    for c in &l.classes {
        let mut r: Json = c.row.clone();
        let k: Option<&Skull> = idx.and_then(|i| i.skulls.iter().find(|s| s.hash.to_string() == c.hash));
        match k {
            Some(k) => {
                r.put("file", k.file.as_str().into());
                r.put("map_name", k.map.as_str().into());
                r.put("pos", nums(k.pos));
                r.put("rot", nums(k.rot));
                r.put("room", room_json(k.room));
                r.put("nocturnal", k.nocturnal.into());
                r.put("decoy", decoy(&k.file).into());
            }
            None => {
                let file: Json = entry_for(&entries, &c.hash).and_then(|e| e.get("file")).cloned().unwrap_or(Json::Null);
                r.put("file", file);
                r.put("map_name", Json::Null);
                r.put("pos", Json::Null);
                r.put("room", Json::Null);
            }
        }
        let n: usize = entry_for(&entries, &c.hash).and_then(|e| e.get("spots")).and_then(Json::as_arr).map_or(0, <[Json]>::len);
        r.put("spot_count", Json::Int(n as i64));
        r.put("skipped", skipped.contains(&c.name).into());
        if COUNTED.contains(&c.status.as_str()) {
            total += 1;
            if n > 0 {
                placed += 1;
            }
        }
        rows.push(r);
    }
    let mut notes: Vec<String> = idx.map(|i| i.notes.clone()).unwrap_or_default();
    if !why.is_empty() {
        notes.push(why.to_string());
    }
    Json::obj()
        .with("classes", Json::Arr(rows))
        .with("positions", gs::clean(&l.doc))
        .with("version", l.version.as_str().into())
        .with("paths", Json::obj().with("positions_path", Json::Str(gs::shown(&p.positions))).with("classes_path", Json::Str(gs::shown(&p.classes))))
        .with("counts", Json::obj().with("placed", Json::Int(placed as i64)).with("total", Json::Int(total as i64)).with("all", Json::Int(l.classes.len() as i64)))
        .with("game", idx.is_some().into())
        .with("notes", Json::strs(notes.iter().map(String::as_str)))
}

pub fn map_view(lib: &mut Library, idx: &Index, l: &Loaded, map: &str) -> Res<Json> {
    let files: Vec<String> = files_of(lib, map)?;
    let s: Site = site(lib, &files)?;
    let entries: Vec<Json> = entries_of(l);
    let mut skulls: Vec<Json> = Vec::new();
    for k in idx.skulls.iter().filter(|k| files.contains(&k.file)) {
        let h: String = k.hash.to_string();
        let c: Option<&Class> = gs::class_of(&l.classes, &h);
        skulls.push(
            skull_json(k)
                .with("name", c.map_or("", |c| c.name.as_str()).into())
                .with("class", c.map_or(Json::Null, |c| c.row.clone()))
                .with("entry", entry_for(&entries, &h).cloned().unwrap_or(Json::Null)),
        );
    }
    let mut boxes: Vec<Json> = Vec::new();
    for t in &s.things {
        let Some(kind) = container_kind(&t.gyaml) else {
            continue;
        };
        let groups: Vec<Json> = s
            .groups
            .iter()
            .filter(|g| g.refs.contains(&t.hash))
            .map(|g| {
                let gs_in: Vec<String> = g.refs.iter().filter(|r| s.things.iter().any(|x| x.hash == **r && x.gyaml == SKULL)).map(|r| r.to_string()).collect();
                Json::obj().with("logic", g.logic.as_str().into()).with("gs", Json::strs(gs_in.iter().map(String::as_str)))
            })
            .collect();
        let by: Vec<String> = attached_by(&entries, t.hash);
        let claimed: bool = !groups.is_empty() || !by.is_empty();
        boxes.push(
            Json::obj()
                .with("hash", t.hash.to_string().as_str().into())
                .with("kind", kind.into())
                .with("gyaml", t.gyaml.as_str().into())
                .with("pos", nums(t.pos))
                .with("rot", nums(t.rot))
                .with("room", room_json(t.room))
                .with("claimed", claimed.into())
                .with("groups", Json::Arr(groups))
                .with("entries", Json::strs(by.iter().map(String::as_str))),
        );
    }
    let d: bool = files.first().is_some_and(|f| decoy(f));
    Ok(Json::obj()
        .with("map", map.into())
        .with("files", Json::strs(files.iter().map(String::as_str)))
        .with("decoy", d.into())
        .with("peaceful", (!d).into())
        .with("skulltulas", Json::Arr(skulls))
        .with("containers", Json::Arr(boxes)))
}

pub fn floor_under(lib: &mut Library, map: &str, p: [f64; 3]) -> Res<Option<f64>> {
    let mut land: Land = Land::of(lib, map)?;
    land.near(lib, p[0], p[2]);
    let hits: Vec<Hit> = land.solid.floors(p[0], p[2]);
    Ok(hits.iter().map(|h| h.at[1]).filter(|y| *y <= p[1] + FLOOR_SLACK).fold(None, |m: Option<f64>, y| Some(m.map_or(y, |v| v.max(y)))))
}

pub fn height_rules(needs: &[String], container: bool, height: Option<f64>, out: &mut Said) {
    let Some(h) = height else {
        out.warnings.push("no walkable floor was found under this spot".to_string());
        return;
    };
    if container {
        if h > ON_FLOOR {
            out.errors.push(format!("a new crate or tree must stand on a floor, and this spot is {h:.1} m above one"));
        }
        return;
    }
    let ranged: Vec<&str> = needs.iter().map(String::as_str).filter(|n| gs::UNMET.contains(n)).collect();
    if !ranged.is_empty() {
        if h < RANGED_LOW {
            out.warnings.push(format!("it is {h:.1} m above the floor, so {} is not needed to reach it (keep it {RANGED_LOW} m up or more)", ranged.join("/")));
        }
    } else if h > GROUND_HIGH {
        out.warnings.push(format!("it is {h:.1} m above the floor, so it may need a tool its needs ({}) do not list (keep it within {GROUND_HIGH} m)", needs.join("+")));
    }
}

fn nearest<'a>(s: &'a Site, entries: &[Json], p: [f64; 3], want: Option<&str>, gs_hash: u64) -> Option<(&'a Thing, f64, &'static str, Vec<String>)> {
    s.things
        .iter()
        .filter_map(|t| {
            let k: &'static str = container_kind(&t.gyaml)?;
            if want.is_some_and(|w| w != k) {
                return None;
            }
            let d: f64 = gs::dist(t.pos, p);
            (d <= NEAR).then(|| (t, d, k, claimed_for(s, entries, t.hash, gs_hash)))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

pub struct Ask<'a> {
    pub map: &'a str,
    pub hash: &'a str,
    pub spot: &'a Json,
    pub needs: Option<Vec<String>>,
}

pub fn check(lib: &mut Library, idx: &Index, l: &Loaded, a: &Ask) -> Res<Json> {
    let mut said: Said = Said::default();
    gs::check_spot(a.spot, "spot", &mut said.errors);
    let gs_hash: u64 = a.hash.parse().unwrap_or(0);
    let class: Option<&Class> = gs::class_of(&l.classes, a.hash);
    let needs: Vec<String> = a.needs.clone().or_else(|| class.map(|c| c.needs.clone())).unwrap_or_default();
    match class {
        None => said.errors.push(format!("hash {} is not a Gold Skulltula in {}", a.hash, gs::CLASSES)),
        Some(c) if gs::BLOCKED.contains(&c.status.as_str()) => said.errors.push(format!("{} is a {} class, so it can't be moved yet", c.name, c.status)),
        Some(_) => {}
    }
    let files: Vec<String> = files_of(lib, a.map)?;
    let skull: Option<&Skull> = idx.skulls.iter().find(|k| k.hash == gs_hash);
    match skull {
        None => said.errors.push(format!("no Gold Skulltula with hash {} is on any map of this game", a.hash)),
        Some(k) if !files.contains(&k.file) => said.errors.push(format!("this Gold Skulltula is on {}, not {}", k.map, a.map)),
        Some(_) => {}
    }
    let mut extra: Json = Json::obj();
    let Some(s) = gs::spot_of(a.spot) else {
        return Ok(finish(said, extra));
    };
    gs::rules(&needs, skull.map(|k| k.pos), &s, &mut said);
    let st: Site = site(lib, &files)?;
    let entries: Vec<Json> = entries_of(l);
    if let Some(k) = skull {
        if k.nocturnal != needs.iter().any(|n| n == "night") {
            said.errors.push(if k.nocturnal { "it comes out only at night in the game, so its needs must list night".to_string() } else { "it does not come out only at night, so its needs may not list night".to_string() });
        }
        extra.put("vanilla", nums(k.pos));
        extra.put("vanilla_room", room_json(k.room));
        extra.put("distance", Json::Num((gs::dist(k.pos, s.to) * 100.0).round() / 100.0));
        extra.put("decoy", decoy(&k.file).into());
    }
    let mut at: [f64; 3] = s.to;
    if let Some(ah) = s.attach {
        match st.things.iter().find(|t| t.hash == ah) {
            None => said.errors.push(format!("attach_hash {ah} is no actor of this map")),
            Some(t) => {
                at = t.pos;
                if container_kind(&t.gyaml) != s.container.as_deref() {
                    said.errors.push(format!("attach_hash {ah} is {}, not a {}", t.gyaml, s.container.as_deref().unwrap_or("container")));
                }
                let by: Vec<String> = claimed_for(&st, &entries, ah, gs_hash);
                if !by.is_empty() {
                    said.errors.push(format!("attach_hash {ah} is already taken by {}", by.join(", ")));
                }
            }
        }
    }
    let room: Option<i32> = room_at(&st, at);
    extra.put("room", room_json(room));
    if let Some(want) = skull.and_then(|k| k.room)
        && room != Some(want)
    {
        said.errors.push(format!("it belongs to dungeon room {want}, but this spot is in {}", room.map_or("no room".to_string(), |r| format!("room {r}"))));
    }
    if s.attach.is_none() {
        let h: Option<f64> = floor_under(lib, a.map, s.to)?.map(|f| s.to[1] - f);
        extra.put("height", h.map_or(Json::Null, |v| Json::Num((v * 100.0).round() / 100.0)));
        height_rules(&needs, s.container.is_some(), h, &mut said);
    }
    if let Some((t, d, k, by)) = nearest(&st, &entries, s.to, s.container.as_deref(), gs_hash) {
        let free: bool = by.is_empty();
        if s.container.is_some() && s.attach.is_none() && free {
            said.warnings.push(format!("an existing {k} stands {d:.1} m away: attach to it (hash {}) rather than adding a new one", t.hash));
        }
        extra.put(
            "nearest_container",
            Json::obj()
                .with("hash", t.hash.to_string().as_str().into())
                .with("kind", k.into())
                .with("dist", Json::Num((d * 100.0).round() / 100.0))
                .with("pos", nums(t.pos))
                .with("room", room_json(t.room))
                .with("claimed", (!free).into()),
        );
    }
    Ok(finish(said, extra))
}

fn finish(said: Said, extra: Json) -> Json {
    let mut out: Json = Json::obj().with("ok", said.errors.is_empty().into()).with("warnings", Json::strs(said.warnings.iter().map(String::as_str))).with("errors", Json::strs(said.errors.iter().map(String::as_str)));
    if let Json::Obj(v) = extra {
        for (k, x) in v {
            out.put(&k, x);
        }
    }
    out
}

pub fn game_warnings(lib: &mut Library, idx: &Index, d: &Json) -> Res<Vec<String>> {
    let entries: &[Json] = d.get("entries").and_then(Json::as_arr).unwrap_or(&[]);
    let mut out: Vec<String> = Vec::new();
    for e in entries {
        let hash: &str = e.get("hash").and_then(Json::as_str).unwrap_or("");
        let name: &str = e.get("name").and_then(Json::as_str).unwrap_or(hash);
        let file: &str = e.get("file").and_then(Json::as_str).unwrap_or("");
        let Some(k) = idx.skulls.iter().find(|k| k.hash.to_string() == hash) else {
            out.push(format!("{name}: no Gold Skulltula with this hash is on any map of the open game"));
            continue;
        };
        if k.file != file {
            out.push(format!("{name}: it is in {}, not {file}", k.file));
        }
        let needs: Vec<String> = e.get("needs").and_then(Json::as_arr).unwrap_or(&[]).iter().filter_map(Json::as_str).map(str::to_string).collect();
        if k.nocturnal != needs.iter().any(|n| n == "night") {
            out.push(format!("{name}: its night need does not match the game ({})", if k.nocturnal { "it is nocturnal" } else { "it is not nocturnal" }));
        }
        let st: Site = site(lib, &siblings(&k.file))?;
        for (i, sj) in e.get("spots").and_then(Json::as_arr).unwrap_or(&[]).iter().enumerate() {
            let Some(s) = gs::spot_of(sj) else {
                continue;
            };
            let mut at: [f64; 3] = s.to;
            if let Some(ah) = s.attach {
                match st.things.iter().find(|t| t.hash == ah) {
                    None => out.push(format!("{name} spot {}: attach_hash {ah} is no actor of its map", i + 1)),
                    Some(t) => {
                        at = t.pos;
                        if container_kind(&t.gyaml) != s.container.as_deref() {
                            out.push(format!("{name} spot {}: attach_hash {ah} is {}", i + 1, t.gyaml));
                        }
                        let by: Vec<String> = claimed_for(&st, entries, ah, k.hash);
                        if !by.is_empty() {
                            out.push(format!("{name} spot {}: attach_hash {ah} is already taken by {}", i + 1, by.join(", ")));
                        }
                    }
                }
            }
            if let Some(want) = k.room {
                let got: Option<i32> = room_at(&st, at);
                if got != Some(want) {
                    out.push(format!("{name} spot {}: room {} is not its dungeon room {want}", i + 1, got.map_or("none".to_string(), |r| r.to_string())));
                }
            }
        }
    }
    Ok(out)
}

pub fn vanilla_of(idx: &Index, hash: &str) -> Option<[f64; 3]> {
    idx.skulls.iter().find(|k| k.hash.to_string() == hash).map(|k| k.pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thing(hash: u64, gyaml: &str, pos: [f64; 3], room: Option<i32>) -> Thing {
        Thing { hash, gyaml: gyaml.to_string(), pos, rot: [0.0; 3], room }
    }

    #[test]
    fn a_container_is_claimed_by_another_group_or_another_entry_but_not_its_own() {
        let s: Site = Site { things: vec![thing(1, "Obj_BrokenBox_A_01", [0.0; 3], None), thing(2, SKULL, [0.0; 3], None), thing(3, "Obj_Tree_A_01", [1.0, 0.0, 0.0], None)], groups: vec![Group { logic: "Gimmick_BoxBroken_Skulltula_ed23.logic.module.ain".to_string(), refs: vec![1, 2] }] };
        assert!(claimed_for(&s, &[], 1, 2).is_empty());
        assert_eq!(claimed_for(&s, &[], 1, 9).len(), 1);
        let e: Json = ootrr_core::json::parse(r#"[{"hash":"7","spots":[{"to":[0,0,0],"container":"tree","attach_hash":"3"}]}]"#).unwrap();
        let es: &[Json] = e.as_arr().unwrap();
        assert!(claimed_for(&s, es, 3, 7).is_empty());
        assert!(claimed_for(&s, es, 3, 8)[0].contains("GS 7"));
        let n: Option<(&Thing, f64, &str, Vec<String>)> = nearest(&s, es, [0.5, 0.0, 0.0], Some("tree"), 8);
        assert_eq!(n.map(|x| (x.0.hash, x.2, x.3.len())), Some((3, "tree", 1)));
        assert!(nearest(&s, es, [50.0, 0.0, 0.0], None, 8).is_none());
    }

    #[test]
    fn the_height_rules_follow_the_needs() {
        let run = |n: &[&str], c: bool, h: Option<f64>| {
            let mut o: Said = Said::default();
            height_rules(&n.iter().map(|x| x.to_string()).collect::<Vec<String>>(), c, h, &mut o);
            o
        };
        assert!(run(&["none"], false, Some(1.0)).warnings.is_empty());
        assert!(run(&["none"], false, Some(3.0)).warnings[0].contains("may need a tool"));
        assert!(run(&["hookshot"], false, Some(1.0)).warnings[0].contains("hookshot is not needed"));
        assert!(run(&["hookshot"], false, Some(5.0)).warnings.is_empty());
        assert!(run(&["crate"], true, Some(2.5)).errors[0].contains("stand on a floor"));
        assert!(run(&["none"], false, None).warnings[0].contains("no walkable floor"));
    }

    #[test]
    fn rooms_and_decoys_come_from_the_map() {
        let s: Site = Site { things: vec![thing(1, "X", [0.0, 0.0, 0.0], Some(4)), thing(2, "Y", [100.0, 0.0, 0.0], Some(5))], groups: Vec::new() };
        assert_eq!(room_at(&s, [3.0, 1.0, 0.0]), Some(4));
        assert_eq!(room_at(&s, [96.0, 1.0, 0.0]), Some(5));
        assert!(!decoy("Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs"));
        assert!(decoy("Banc/DodongoCavern/DodongoCavern_Static.bcett.byml.zs"));
        assert_eq!(siblings("Banc/A/A_Static.bcett.byml.zs"), ["Banc/A/A_Static.bcett.byml.zs", "Banc/A/A_Dynamic.bcett.byml.zs"]);
    }
}
