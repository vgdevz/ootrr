use std::collections::{BTreeMap as BM, BTreeSet as BS};

use ootrr_core::json::Json;

use crate::audit::{Mapped, load, maps_with};
use crate::body::{CLIMB, HIDDEN, MOVES, UNKNOWN, VOID, YES};
use crate::cli::{Ask, No, Said, Shelf, choice, said};
use crate::diff::TAGS;
use crate::land::Land;
use crate::mat::V3;
use crate::opts::Opts;
use crate::rules::slope_of;
use crate::solid::{Hit, stops};
use crate::spots::{LEFT_OUT, WATER};
use crate::target::{self, Target, checks, vec};

const ROWS: usize = 100;
const REACH: f64 = 5.0;
const FLOOR: f64 = 0.3;

fn text(j: &Json, k: &str) -> String {
    j.get(k).and_then(Json::as_str).unwrap_or("").to_string()
}

fn list<'a>(j: &'a Json, k: &str) -> &'a [Json] {
    j.get(k).and_then(Json::as_arr).unwrap_or(&[])
}

fn has(j: &Json, k: &str, t: &str) -> bool {
    list(j, k).iter().any(|x| x.as_str() == Some(t))
}

fn int(n: usize) -> Json {
    Json::Int(n as i64)
}

pub fn maps(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    let t: String = o.tail(0).to_lowercase();
    let all: Json = s.lib.list(&s.names);
    let keep: [&str; 5] = ["name", "area", "age", "tiles", "variant"];
    let rows: Vec<Json> = list(&all, "maps")
        .iter()
        .filter(|m| text(m, "name").to_lowercase().contains(&t) || text(m, "area").to_lowercase().contains(&t))
        .map(|m| keep.iter().fold(Json::obj(), |j, k| j.with(k, m.get(k).cloned().unwrap_or(Json::Null))))
        .collect();
    let found: bool = !rows.is_empty();
    said(Json::obj().with("maps", Json::Arr(rows)).with("notes", Json::Arr(list(&all, "notes").to_vec())), found)
}

pub fn every(s: &mut Shelf, is: &dyn Fn(&[Target]) -> Vec<usize>) -> (Vec<(String, Target)>, Vec<String>) {
    let maps: Vec<String> = s.lib.defs.iter().filter(|d| !d.variant).map(|d| d.base.clone()).collect();
    let mut out: Vec<(String, Target)> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    for m in maps {
        match s.things(&m) {
            Ok(all) => out.extend(is(&all).into_iter().map(|i| (m.clone(), all[i].clone()))),
            Err(n) => notes.push(format!("{m} can't be read: {}", n.msg)),
        }
    }
    (out, notes)
}

pub fn find(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    let t: String = o.tail(0);
    let most: usize = o.count.unwrap_or(ROWS);
    let named: Vec<(String, Vec<usize>)> = checks(&s.names, &t);
    let mut rows: Vec<Json> = Vec::new();
    let book: BM<String, Mapped> = if named.is_empty() { BM::new() } else { load(&mut s.lib, &s.names, &[], &mut Vec::new()).book };
    for (name, ids) in named.iter().take(most) {
        let hashes: BS<&str> = ids.iter().flat_map(|i| &s.names.entries[*i].hashes).map(String::as_str).collect();
        let kinds: BS<&str> = ids.iter().map(|i| s.names.entries[*i].kind.as_str()).collect();
        rows.push(Json::obj().with("check", name.as_str().into()).with("kinds", Json::strs(kinds)).with("hashes", Json::strs(hashes)).with("maps", Json::strs(maps_with(&book, name).iter().map(String::as_str))));
    }
    let mut out: Json = Json::obj().with("text", t.as_str().into()).with("checks", Json::Arr(rows)).with("of", int(named.len()));
    if !named.is_empty() {
        return said(out, true);
    }
    let (hit, notes): (Vec<(String, Target)>, Vec<String>) = every(s, &|all| target::find(all, &t).rows);
    let mut count: BM<&str, usize> = BM::new();
    for (m, _) in &hit {
        *count.entry(m).or_default() += 1;
    }
    let on: Vec<Json> = count.iter().map(|(m, n)| Json::obj().with("map", (*m).into()).with("actors", int(*n))).collect();
    out.put("of", int(hit.len()));
    out.put("maps", Json::Arr(on));
    out.put("actors", Json::Arr(hit.iter().take(most).map(|(m, t)| choice(m, t)).collect()));
    out.put("notes", Json::strs(notes.iter().map(String::as_str)));
    said(out, !hit.is_empty())
}

pub fn actors(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    let map: String = s.map(&o.words[0])?;
    let all: Vec<Target> = s.things(&map)?;
    let t: String = o.tail(1);
    let (rows, how): (Vec<usize>, &str) = if t.is_empty() {
        ((0..all.len()).collect(), "all")
    } else {
        s.rows(&all, &map, &t).map(|f| (f.rows, f.how)).unwrap_or_else(|_| (Vec::new(), ""))
    };
    let most: usize = if o.all { rows.len() } else { o.count.unwrap_or(ROWS) };
    let out: Json = Json::obj()
        .with("map", map.as_str().into())
        .with("by", how.into())
        .with("of", int(rows.len()))
        .with("actors", Json::Arr(rows.iter().take(most).map(|i| all[*i].json()).collect()));
    said(out, !rows.is_empty())
}

pub fn made_of(h: &Hit) -> Vec<&'static str> {
    [(YES, "stops Link"), (UNKNOWN, "not known to stop Link"), (MOVES, "moves or is switched"), (HIDDEN, "invisible"), (CLIMB, "climbed"), (VOID, "void")].iter().filter(|f| h.flags & f.0 != 0).map(|f| f.1).collect()
}

pub fn floor(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    let map: String = s.map(&o.words[0])?;
    let p: V3 = o.at()?;
    let reach: f64 = o.reach.unwrap_or(REACH);
    let mut land: Land = crate::audit::land_for(&mut s.lib, &s.names, &map)?;
    land.solid.open = o.open;
    land.near(&mut s.lib, p[0], p[2]);
    let rows: Vec<Json> = land
        .solid
        .line(p[0], p[2])
        .iter()
        .filter(|h| stops(h.flags) && (h.at[1] - p[1]).abs() <= reach)
        .map(|h| {
            let side: &str = if h.normal[1] > FLOOR {
                "floor"
            } else if h.normal[1] < -FLOOR {
                "ceiling"
            } else {
                "wall"
            };
            Json::obj()
                .with("y", Json::Num(round(h.at[1])))
                .with("above", Json::Num(round(h.at[1] - p[1])))
                .with("side", side.into())
                .with("slope", Json::Num(round(slope_of(h.normal))))
                .with("is", Json::strs(made_of(h)))
                .with("of", h.of.to_string().into())
        })
        .collect();
    let found: bool = !rows.is_empty();
    let mut out: Json = Json::obj().with("map", map.as_str().into()).with("at", vec(p)).with("reach", Json::Num(reach)).with("floors", Json::Arr(rows));
    if let Some(why) = land.solid.gap(p[0], p[2], 0.0) {
        out.put("why", why.into());
    }
    let left: Option<&str> = o.open.then_some(LEFT_OUT);
    let walls: Vec<String> = land.wall_lines();
    said(out.with("notes", Json::strs(land.notes.iter().map(String::as_str).chain(left).chain(walls.iter().map(String::as_str)).chain([WATER]))), found)
}

pub fn round(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0 + 0.0
}

fn tally(rows: &[Json]) -> Json {
    let own = |r: &&Json| list(r, "by").is_empty();
    let gate = |r: &Json| r.get("gate").and_then(Json::as_obj).is_some_and(|g| !g.is_empty());
    let n = |t: &str| rows.iter().filter(own).filter(|r| has(r, "tags", t) || t == "gate" && gate(r)).count();
    TAGS.iter().fold(Json::obj(), |j, t| j.with(t, int(n(t))))
}

pub fn count(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    let map: String = s.map(&o.words[0])?;
    let m: Json = s.lib.page(&map, &s.names)?;
    let rows: &[Json] = list(&m, "rows");
    let absent: &[Json] = m.get("named").map(|n| list(n, "absent")).unwrap_or(&[]);
    let filters: Vec<Json> = s
        .names
        .filters
        .iter()
        .map(|f| {
            let marked: usize = rows.iter().filter(|r| r.get("m").is_none() && has(r, "nf", f.id)).count();
            let lost: usize = absent.iter().filter(|a| has(a, "f", f.id)).count();
            Json::obj().with("id", f.id.into()).with("label", f.label.as_str().into()).with("actors", int(marked)).with("not_placed", int(lost))
        })
        .collect();
    let of = |k: &str| m.get(k).cloned().unwrap_or(Json::Null);
    let out: Json = Json::obj()
        .with("map", map.as_str().into())
        .with("game", of("game"))
        .with("kinds", tally(rows))
        .with("mods", of("totals"))
        .with("filters", Json::Arr(filters))
        .with("logic", m.get("named").and_then(|n| n.get("logic")).cloned().unwrap_or(Json::Null))
        .with("notes", of("notes"));
    said(out, true)
}

pub fn datacount(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    let maps: Vec<String> = s.lib.defs.iter().map(|d| d.base.clone()).take(o.limit.unwrap_or(usize::MAX)).collect();
    let mut marks: BM<&'static str, BS<String>> = s.names.filters.iter().map(|f| (f.id, BS::new())).collect();
    let mut found: BS<usize> = BS::new();
    let mut notes: Vec<String> = Vec::new();
    for m in &maps {
        let page: Json = match s.lib.page(m, &s.names) {
            Ok(p) => p,
            Err(e) => {
                notes.push(format!("{m} can't be read: {e}"));
                continue;
            }
        };
        let src: &[Json] = page.get("named").map(|n| list(n, "src")).unwrap_or(&[]);
        for (j, r) in list(&page, "rows").iter().enumerate() {
            for f in list(r, "nf").iter().filter_map(Json::as_str).filter(|_| r.get("m").is_none()) {
                if let Some(x) = marks.get_mut(f) {
                    let h: String = text(r, "h");
                    x.insert(if h.is_empty() { format!("{m}#{j}") } else { h });
                }
            }
            found.extend(list(r, "dn").iter().filter_map(Json::as_i64).filter_map(|d| src.get(d as usize)).filter_map(|e| e.get("i")).filter_map(Json::as_i64).map(|i| i as usize));
        }
    }
    let mut out: Vec<Json> = Vec::new();
    for f in &s.names.filters {
        let rows: Vec<usize> = (0..s.names.entries.len()).filter(|i| s.names.entries[*i].filters.contains(&f.id)).collect();
        let lost: Vec<usize> = rows.iter().copied().filter(|i| !found.contains(i)).collect();
        let bare: usize = lost.iter().filter(|i| s.names.entries[**i].hashes.is_empty() && s.names.entries[**i].keepers.is_empty()).count();
        out.push(
            Json::obj()
                .with("id", f.id.into())
                .with("label", f.label.as_str().into())
                .with("actors", int(marks.get(f.id).map(BS::len).unwrap_or(0)))
                .with("rows", int(rows.len()))
                .with("placed", int(rows.len() - lost.len()))
                .with("no_hash", int(bare))
                .with("hash_on_no_map", int(lost.len() - bare)),
        );
    }
    if maps.is_empty() {
        return Err(No::from("no map was read".to_string()));
    }
    said(Json::obj().with("maps", int(maps.len())).with("filters", Json::Arr(out)).with("notes", Json::strs(notes.iter().map(String::as_str))), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_gives_a_pot_on_three_maps_all_three() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let o: Opts = Opts::parse(&["find".to_string(), "Kak Near Impas House Pot 1".to_string()]).unwrap();
        let mut s: Shelf = Shelf::open(&o).ok().unwrap();
        let said: Said = find(&mut s, &o).ok().unwrap();
        let first: &Json = &list(&said.json, "checks")[0];
        let got: Vec<&str> = list(first, "maps").iter().filter_map(Json::as_str).collect();
        println!("{got:?}");
        assert!(got.contains(&"KakarikoVillage_Child") && got.iter().any(|m| m.ends_with("Adult")) && got.iter().any(|m| m.ends_with("Adult_Alternative")), "{got:?}");
    }

    #[test]
    fn the_sides_of_what_is_above_and_below_are_told() {
        let h = |flags: u16| Hit { far: 0.0, at: [0.0; 3], normal: [0.0, 1.0, 0.0], flags, of: 0 };
        assert_eq!(made_of(&h(YES | VOID)), ["stops Link", "void"]);
        assert_eq!(made_of(&h(UNKNOWN | MOVES | HIDDEN | CLIMB)), ["not known to stop Link", "moves or is switched", "invisible", "climbed"]);
    }

    #[test]
    fn rows_a_mod_changes_are_counted_once_and_a_gate_by_its_mark() {
        let row = |tag: &str| Json::obj().with("tags", Json::strs([tag])).with("by", Json::Arr(Vec::new()));
        let rows: Vec<Json> = vec![row("base"), row("enemy"), row("enemy").with("by", Json::Arr(vec![Json::Int(0)])), row("base").with("gate", Json::obj().with("0", Json::Int(1)))];
        let t: Json = tally(&rows);
        assert_eq!(["base", "enemy", "gate", "gold"].map(|k| t.get(k).and_then(Json::as_i64)), [Some(2), Some(1), Some(1), Some(0)]);
    }

    fn actors_json(args: &[&str]) -> Json {
        let v: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let o: Opts = Opts::parse(&v).unwrap();
        let mut s: Shelf = Shelf::open(&o).ok().unwrap();
        actors(&mut s, &o).ok().unwrap().json
    }

    #[test]
    fn actors_accepts_all_option() {
        let words = |t: &str| t.split_whitespace().map(str::to_string).collect::<Vec<String>>();
        let a: Opts = Opts::parse(&words("actors HyruleField_Child --all")).unwrap();
        assert!(a.all && a.words == ["HyruleField_Child"]);
        let b: Opts = Opts::parse(&words("actors HyruleField_Child --count 500")).unwrap();
        assert_eq!(b.count, Some(crate::opts::MOST));
    }

    #[test]
    fn actors_all_returns_every_actor_without_cap() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let capped: Json = actors_json(&["actors", "HyruleField_Child"]);
        let total: i64 = capped.get("of").and_then(Json::as_i64).unwrap();
        assert!(total > crate::opts::MOST as i64, "{total}");
        assert_eq!(list(&capped, "actors").len(), ROWS);
        let all: Json = actors_json(&["actors", "HyruleField_Child", "--all"]);
        assert_eq!(list(&all, "actors").len() as i64, total);
        assert!(list(&all, "actors").len() > crate::opts::MOST);
    }

    #[test]
    fn actors_resolves_banc_actor_hashes_and_check_hashes() {
        if std::env::var(crate::opts::ENV).is_err() {
            return;
        }
        let chest: Json = actors_json(&["actors", "KokiriForest_Child", "10831981390482426294"]);
        assert_eq!(chest.get("by").and_then(Json::as_str), Some("hash"));
        assert_eq!(list(&chest, "actors").len(), 1);
        assert_eq!(text(&list(&chest, "actors")[0], "hash"), "10831981390482426294");
        let hex: String = format!("0x{:x}", 10831981390482426294u64);
        let by_hex: Json = actors_json(&["actors", "KokiriForest_Child", &hex]);
        assert_eq!(text(&list(&by_hex, "actors")[0], "hash"), "10831981390482426294");
        let cross: Json = actors_json(&["actors", "KokiriForest_Child", "12317452644253046635"]);
        assert_eq!(cross.get("by").and_then(Json::as_str), Some("another name of a check"));
        assert_eq!(list(&cross, "actors").len(), 1);
        assert_eq!(text(&list(&cross, "actors")[0], "hash"), "9778104484775444655");
        let gs: Json = actors_json(&["actors", "BottomOfTheWell", "12165938013608963604"]);
        assert_eq!(list(&gs, "actors").len(), 1);
        assert_eq!(text(&list(&gs, "actors")[0], "hash"), "12165938013608963606");
    }
}
