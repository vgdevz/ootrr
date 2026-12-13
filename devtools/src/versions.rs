use std::collections::{BTreeMap as BM, BTreeSet as BS};

use ootrr_core::byml::Node;
use ootrr_core::error::{Error, Res};
use ootrr_core::json::Json;

use crate::diff::{Docs, KINDS, hash_of};
use crate::library::{Library, age};
use crate::maps::{Def, vec3 as v3};
use crate::mods::Mod;
use crate::names::{Entry, RETIRED};
use crate::need::Logic;
use crate::search::{label_of, map_of};

const PEOPLE: [&str; 1] = ["gift"];
pub const SPOT: f64 = 0.5;

#[derive(Default)]
pub struct Check {
    pub hashes: BS<String>,
    pub keepers: BS<String>,
    pub files: BS<String>,
    pub kinds: BS<String>,
}

pub struct Seen {
    pub map: String,
    pub hashes: BM<String, String>,
    pub names: BM<String, usize>,
    pub at: Vec<(String, String, [f64; 3])>,
}

impl Seen {
    pub fn of(map: &str, all: &[(u64, &str, [f64; 3])]) -> Seen {
        let mut s: Seen = Seen { map: map.to_string(), hashes: BM::new(), names: BM::new(), at: Vec::new() };
        for (h, n, p) in all {
            s.hashes.insert(h.to_string(), n.to_string());
            *s.names.entry(n.to_string()).or_default() += 1;
            s.at.push((h.to_string(), n.to_string(), *p));
        }
        s
    }
}

struct Row {
    twin: Vec<String>,
    same: Vec<(String, String)>,
    other: BS<String>,
    told: BS<String>,
    has: Vec<String>,
    not: Vec<String>,
    name: String,
}

pub type Groups = BM<(String, &'static str), Vec<String>>;

pub fn groups(defs: &[Def]) -> Groups {
    let mut out: Groups = BM::new();
    for d in defs.iter().filter(|d| !age(&d.base).is_empty()) {
        out.entry((d.area.clone(), age(&d.base))).or_default().push(d.base.clone());
    }
    out.retain(|_, m| m.len() > 1);
    out
}

pub fn checks(entries: &[Entry], logic: &Logic) -> BM<String, Check> {
    let mut out: BM<String, Check> = BM::new();
    for e in entries.iter().filter(|e| !e.unmatched && e.note != RETIRED) {
        let c: &mut Check = out.entry(label_of(e, logic)).or_default();
        c.hashes.extend(e.hashes.iter().cloned());
        c.keepers.extend(e.keepers.iter().cloned());
        c.files.extend(e.files.iter().map(|r| map_of(r).to_string()));
        c.kinds.insert(e.kind.clone());
    }
    for n in logic.names() {
        out.entry(n.clone()).or_default();
    }
    out
}

impl Check {
    pub fn on(&self, s: &Seen) -> bool {
        self.hashes.iter().any(|h| s.hashes.contains_key(h)) || (self.files.contains(&s.map) && self.keepers.iter().any(|k| s.names.contains_key(k)))
    }

    fn twin(&self, has: &Seen, not: &Seen) -> bool {
        self.kinds.iter().any(|k| PEOPLE.contains(&k.as_str())) && self.hashes.iter().filter_map(|h| has.hashes.get(h)).any(|n| !n.is_empty() && has.names.get(n) == Some(&1) && not.names.contains_key(n))
    }
}

pub fn only_some(c: &Check, here: &[&Seen]) -> bool {
    let at: Vec<bool> = here.iter().map(|s| c.on(s)).collect();
    at.iter().any(|x| *x) && !at.iter().all(|x| *x)
}

pub fn near(a: &[f64; 3], b: &[f64; 3]) -> bool {
    a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f64>().sqrt() <= SPOT
}

impl Check {
    fn same(&self, has: &Seen, not: &Seen, all: &BM<String, Check>, me: &str) -> BS<String> {
        let mut out: BS<String> = BS::new();
        for (_, n, p) in has.at.iter().filter(|a| self.hashes.contains(&a.0)) {
            for (g, _, _) in not.at.iter().filter(|b| b.1 == *n && near(p, &b.2)) {
                let own: Vec<String> = all.iter().filter(|(k, c)| k.as_str() != me && c.hashes.contains(g)).map(|(k, _)| k.clone()).collect();
                out.extend(if own.is_empty() { vec![String::new()] } else { own });
            }
        }
        out
    }
}

fn read(lib: &mut Library, d: &Def, m: Option<&Mod>) -> Res<Seen> {
    let mut s: Seen = Seen { map: d.base.clone(), hashes: BM::new(), names: BM::new(), at: Vec::new() };
    let own: Docs = match m {
        Some(m) => m.docs(d, &mut lib.fs)?,
        None => [None, None],
    };
    for (k, o) in KINDS.into_iter().zip(own) {
        let doc: Node = match o {
            Some(n) => n,
            None => lib.fs.view(&d.banc_rel(k))?,
        };
        for a in doc.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
            let name: &str = a.get("Gyaml").and_then(Node::as_str).unwrap_or("");
            s.hashes.extend(hash_of(a).map(|h| (h.to_string(), name.to_string())));
            *s.names.entry(name.to_string()).or_default() += 1;
            if let (Some(h), Some(p)) = (hash_of(a), v3(a.get("Translate"))) {
                s.at.push((h.to_string(), name.to_string(), p));
            }
        }
    }
    Ok(s)
}

fn texts<'a>(v: impl IntoIterator<Item = &'a String>) -> Json {
    Json::strs(v.into_iter().map(String::as_str))
}

const LATER: &str = "_Alternative";

pub fn all(lib: &mut Library, pick: Option<usize>, entries: &[Entry], logic: &Logic) -> Res<Json> {
    let m: Option<Mod> = match pick {
        Some(i) => Some(lib.mods.get(i).cloned().ok_or_else(|| Error::Msg(format!("no mod has the number {i}")))?),
        None => None,
    };
    let defs: Vec<Def> = lib.defs.iter().filter(|d| !d.variant).cloned().collect();
    let (mut seen, mut unread): (Vec<Seen>, BM<String, String>) = (Vec::new(), BM::new());
    for d in &defs {
        match read(lib, d, m.as_ref()) {
            Ok(s) => seen.push(s),
            Err(e) => {
                unread.insert(d.base.clone(), e.to_string());
            }
        }
    }
    let checks: BM<String, Check> = checks(entries, logic);
    let none: usize = checks.values().filter(|c| !seen.iter().any(|s| c.on(s))).count();
    let (mut rows, mut odd, mut sets): (Vec<Row>, Vec<Json>, Vec<Json>) = (Vec::new(), Vec::new(), Vec::new());
    for ((area, age), maps) in groups(&defs) {
        let whole: bool = !maps.iter().any(|n| unread.contains_key(n));
        sets.push(Json::obj().with("area", area.as_str().into()).with("age", age.into()).with("maps", texts(&maps)).with("read", whole.into()));
        if !whole {
            continue;
        }
        for (n, c) in &checks {
            let here: Vec<&Seen> = seen.iter().filter(|s| maps.contains(&s.map)).collect();
            let at: BM<&String, bool> = here.iter().map(|s| (&s.map, c.on(s))).collect();
            if !at.values().any(|x| *x) {
                odd.extend(c.files.iter().filter(|f| !c.hashes.is_empty() && maps.contains(f)).map(|f| (n, f, true)).map(apart));
                continue;
            }
            odd.extend(at.iter().filter(|(k, on)| !c.files.is_empty() && **on != c.files.contains(**k)).map(|(k, on)| apart((n, k, !on))));
            if !only_some(c, &here) {
                continue;
            }
            let side = |on: bool| at.iter().filter(|x| *x.1 == on).map(|x| x.0.to_string()).collect::<Vec<String>>();
            let other: BS<String> = seen.iter().filter(|s| !maps.contains(&s.map) && c.on(s)).map(|s| s.map.clone()).collect();
            let twin: Vec<String> = here.iter().filter(|s| !c.on(s) && here.iter().any(|h| c.on(h) && c.twin(h, s))).map(|s| s.map.clone()).collect();
            let same: BS<(String, String)> = here.iter().filter(|s| !c.on(s)).flat_map(|s| here.iter().filter(|h| c.on(h)).flat_map(|h| c.same(h, s, &checks, n)).map(|x| (s.map.clone(), x)).collect::<Vec<(String, String)>>()).collect();
            rows.push(Row { twin, same: same.into_iter().collect(), other, told: logic.told(n), has: side(true), not: side(false), name: n.clone() });
        }
    }
    let early = |r: &Row| !r.has.iter().any(|m| m.ends_with(LATER));
    rows.sort_by(|a, b| (!a.told.is_empty(), !a.twin.is_empty(), !a.other.is_empty(), early(a), &a.has, &a.name).cmp(&(!b.told.is_empty(), !b.twin.is_empty(), !b.other.is_empty(), early(b), &b.has, &b.name)));
    let out: Vec<Json> = rows
        .iter()
        .map(|r| {
            Json::obj()
                .with("n", r.name.as_str().into())
                .with("area", logic.area(&r.name).unwrap_or("").into())
                .with("k", texts(&checks[&r.name].kinds))
                .with("has", texts(&r.has))
                .with("not", texts(&r.not))
                .with("other", texts(&r.other))
                .with("twin", texts(&r.twin))
                .with("same", Json::Arr(r.same.iter().map(|(m, n)| Json::obj().with("map", m.as_str().into()).with("n", n.as_str().into())).collect()))
                .with("told", texts(&r.told))
                .with("l", Json::Arr(logic.paths(&r.name)))
        })
        .collect();
    let lost: Vec<String> = unread.iter().map(|(k, e)| format!("{k}: {e}")).collect();
    Ok(Json::obj()
        .with("rows", Json::Arr(out))
        .with("groups", Json::Arr(sets))
        .with("odd", Json::Arr(odd))
        .with("none", Json::Int(none as i64))
        .with("checks", Json::Int(checks.len() as i64))
        .with("unread", texts(&lost)))
}

fn apart((n, map, named): (&String, &String, bool)) -> Json {
    Json::obj().with("n", n.as_str().into()).with("map", map.as_str().into()).with("named", named.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actors::Actors;
    use crate::files::Files;
    use crate::names::Names;
    use ootrr_core::byml::Byml;
    use ootrr_core::zs::compress_raw;
    use std::path::{Path as P, PathBuf as PB};

    const OLD: &str = "Town_Adult";
    const NEW: &str = "Town_Adult_After";
    const KID: &str = "Town_Child";

    struct Game(PB);

    impl Game {
        fn new(n: &str) -> Game {
            let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-versions-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            Game(d)
        }

        fn put(&self, side: &str, map: &str, actors: &[(&str, u64)]) {
            let at: Vec<(&str, u64, Option<f32>)> = actors.iter().map(|(n, h)| (*n, *h, None)).collect();
            self.lay(side, map, &at);
        }

        fn put_at(&self, side: &str, map: &str, actors: &[(&str, u64, f32)]) {
            let at: Vec<(&str, u64, Option<f32>)> = actors.iter().map(|(n, h, x)| (*n, *h, Some(*x))).collect();
            self.lay(side, map, &at);
        }

        fn lay(&self, side: &str, map: &str, actors: &[(&str, u64, Option<f32>)]) {
            for (k, part) in KINDS.into_iter().zip([actors, &[]]) {
                let list: Vec<Node> = part
                    .iter()
                    .map(|(n, h, x)| {
                        let mut m: Vec<(String, Node)> = vec![("Gyaml".into(), Node::Str(n.to_string())), ("Hash".into(), Node::U64(*h))];
                        if let Some(x) = x {
                            m.push(("Translate".into(), Node::Arr(vec![Node::F32(*x), Node::F32(0.0), Node::F32(0.0)])));
                        }
                        Node::Map(m)
                    })
                    .collect();
                let b: Byml = Byml { root: Node::Map(vec![("Actors".into(), Node::Arr(list))]), version: 7, big: false };
                let at: PB = self.0.join(side).join(format!("Banc/Town/{map}_{k}.bcett.byml.zs"));
                std::fs::create_dir_all(at.parent().unwrap()).unwrap();
                std::fs::write(at, compress_raw(&b.write().unwrap(), None).unwrap()).unwrap();
            }
        }

        fn ask(&self, maps: &[&str], entries: &[Entry], pick: Option<usize>) -> Json {
            let def = |b: &&str| Def { base: b.to_string(), area: "Town".into(), body: b.to_string(), tiles: BS::new(), variant: false };
            let mods: Vec<Mod> = vec![Mod { name: "m".into(), root: self.0.join("mod") }];
            let mut lib: Library = Library { fs: crate::files::tests::folder(&self.0.join("game")), defs: maps.iter().map(def).collect(), mods, actors: Actors::default() };
            all(&mut lib, pick, entries, &Logic::default()).unwrap()
        }
    }

    impl Drop for Game {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn pot(n: &str, refs: &[(u64, &str)]) -> Entry {
        let files: Vec<String> = refs.iter().map(|r| format!("Banc/Town/{}_Static.bcett.byml.zs", r.1)).collect();
        Entry { file: "pots_remake.json", name: n.into(), kind: "pot".into(), hashes: refs.iter().map(|r| r.0.to_string()).collect(), files, ..Entry::default() }
    }

    fn list(j: &Json, k: &str) -> Vec<String> {
        j.get(k).and_then(Json::as_arr).unwrap().iter().map(|m| m.as_str().unwrap().to_string()).collect()
    }

    fn rows(j: &Json) -> BM<String, (Vec<String>, Vec<String>, Vec<String>)> {
        let n = |r: &Json| r.get("n").and_then(Json::as_str).unwrap().to_string();
        j.get("rows").and_then(Json::as_arr).unwrap().iter().map(|r| (n(r), (list(r, "has"), list(r, "not"), list(r, "other")))).collect()
    }

    fn count(j: &Json, k: &str) -> usize {
        j.get(k).and_then(Json::as_arr).unwrap().len()
    }

    fn strs(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_check_in_one_version_only_is_listed() {
        let g: Game = Game::new("one");
        g.put("game", OLD, &[("Obj_Pot", 1), ("Obj_Pot", 2), ("Obj_Pot", 3), ("Obj_Pot", 5)]);
        g.put("game", NEW, &[("Obj_Pot", 2), ("Obj_Pot", 4)]);
        g.put("game", KID, &[("Obj_Pot", 6)]);
        let e: [Entry; 4] = [pot("only", &[(1, OLD)]), pot("both", &[(2, OLD), (2, NEW)]), pot("two hashes", &[(3, OLD), (4, NEW)]), pot("child's too", &[(5, OLD), (6, KID)])];
        let r: BM<String, (Vec<String>, Vec<String>, Vec<String>)> = rows(&g.ask(&[OLD, NEW, KID], &e, None));
        let want = |other: &[&str]| (strs(&[OLD]), strs(&[NEW]), strs(other));
        assert_eq!(r, BM::from([("only".to_string(), want(&[])), ("child's too".to_string(), want(&[KID]))]));
        let names: Vec<String> = g.ask(&[OLD, NEW, KID], &e, None).get("rows").and_then(Json::as_arr).unwrap().iter().map(|r| r.get("n").and_then(Json::as_str).unwrap().to_string()).collect();
        assert_eq!(names, ["only", "child's too"]);
    }

    #[test]
    fn a_map_with_no_other_version_or_no_age_lists_nothing() {
        let g: Game = Game::new("none");
        for (m, h) in [(OLD, 1), (KID, 2), ("Cave", 3), ("Keep", 4)] {
            g.put("game", m, &[("Obj_Pot", h)]);
        }
        let e: [Entry; 4] = [pot("a", &[(1, OLD)]), pot("b", &[(2, KID)]), pot("c", &[(3, "Cave")]), pot("d", &[(4, "Keep")])];
        let j: Json = g.ask(&[OLD, KID, "Cave", "Keep"], &e, None);
        assert_eq!((count(&j, "rows"), count(&j, "groups")), (0, 0));
    }

    #[test]
    fn a_third_version_is_one_more_the_check_is_in_or_not() {
        let g: Game = Game::new("three");
        let last: &str = "Town_Adult_Last";
        g.put("game", OLD, &[("Obj_Pot", 1), ("Obj_Pot", 2)]);
        g.put("game", NEW, &[("Obj_Pot", 1), ("Obj_Pot", 2)]);
        g.put("game", last, &[("Obj_Pot", 2)]);
        let r: BM<String, (Vec<String>, Vec<String>, Vec<String>)> = rows(&g.ask(&[OLD, NEW, last], &[pot("two of three", &[(1, OLD)]), pot("all", &[(2, OLD)])], None));
        assert_eq!(r, BM::from([("two of three".to_string(), (strs(&[OLD, NEW]), strs(&[last]), Vec::new()))]));
    }

    #[test]
    fn the_compared_mod_s_file_replaces_the_game_s() {
        let g: Game = Game::new("mod");
        g.put("game", OLD, &[("Obj_Pot", 1), ("Obj_Pot", 2)]);
        g.put("game", NEW, &[("Obj_Pot", 2)]);
        g.put("mod", NEW, &[("Obj_Pot", 1)]);
        let e: [Entry; 2] = [pot("added", &[(1, OLD), (1, NEW)]), pot("removed", &[(2, OLD), (2, NEW)])];
        let listed = |pick: Option<usize>| rows(&g.ask(&[OLD, NEW], &e, pick)).into_keys().collect::<Vec<String>>();
        assert_eq!(listed(None), ["added"]);
        assert_eq!(listed(Some(0)), ["removed"]);
    }

    #[test]
    fn where_the_data_and_the_files_disagree_is_told() {
        let g: Game = Game::new("odd");
        g.put("game", OLD, &[("Obj_Pot", 1), ("Obj_Pot", 2)]);
        g.put("game", NEW, &[("Obj_Pot", 1)]);
        let j: Json = g.ask(&[OLD, NEW], &[pot("not named", &[(1, OLD)]), pot("named", &[(2, OLD), (2, NEW)]), pot("nowhere", &[(9, NEW)])], None);
        let got: Vec<(String, String, bool)> = j.get("odd").and_then(Json::as_arr).unwrap().iter().map(|o| (o.get("n").and_then(Json::as_str).unwrap().to_string(), o.get("map").and_then(Json::as_str).unwrap().to_string(), o.get("named").and_then(Json::as_bool).unwrap())).collect();
        assert_eq!(got, [("named".to_string(), NEW.to_string(), true), ("not named".to_string(), NEW.to_string(), false), ("nowhere".to_string(), NEW.to_string(), true)]);
        assert_eq!(rows(&j).into_keys().collect::<Vec<String>>(), ["named"]);
        assert_eq!(j.get("none"), Some(&Json::Int(1)));
    }

    #[test]
    fn a_version_that_can_t_be_read_lists_nothing_and_says_so() {
        let g: Game = Game::new("unread");
        g.put("game", OLD, &[("Obj_Pot", 1)]);
        let j: Json = g.ask(&[OLD, NEW], &[pot("a", &[(1, OLD)])], None);
        assert_eq!((count(&j, "rows"), count(&j, "unread")), (0, 1));
        assert_eq!(j.get("groups").and_then(Json::as_arr).unwrap()[0].get("read").and_then(Json::as_bool), Some(false));
        let last: &str = "Town_Adult_Last";
        g.put("game", last, &[]);
        assert_eq!(count(&g.ask(&[OLD, NEW, last], &[pot("a", &[(1, OLD)])], None), "rows"), 0);
    }

    #[test]
    fn a_state_that_shares_its_map_s_files_is_no_version() {
        let g: Game = Game::new("state");
        g.put("game", OLD, &[("Obj_Pot", 1)]);
        let def = |b: &str, variant: bool| Def { base: b.to_string(), area: "Town".into(), body: OLD.into(), tiles: BS::new(), variant };
        let mut lib: Library = Library { fs: crate::files::tests::folder(&g.0.join("game")), defs: vec![def(OLD, false), def(NEW, true)], mods: Vec::new(), actors: Actors::default() };
        assert_eq!(count(&all(&mut lib, None, &[], &Logic::default()).unwrap(), "groups"), 0);
    }

    #[test]
    fn a_retired_row_is_no_check_and_a_keeper_counts_on_his_own_maps() {
        let g: Game = Game::new("kinds");
        g.put("game", OLD, &[("Obj_Pot", 1), ("Npc_Seller", 2)]);
        g.put("game", NEW, &[]);
        let shop: Entry = Entry { hashes: Vec::new(), keepers: vec!["Npc_Seller".into()], kind: "shop".into(), ..pot("Shop", &[(0, OLD)]) };
        let away: Entry = Entry { name: "Far Shop".into(), files: vec!["Banc/X/Y_Static.bcett.byml.zs".into()], ..shop.clone() };
        let gone: Entry = Entry { note: RETIRED.into(), ..pot("gone", &[(1, OLD)]) };
        assert_eq!(rows(&g.ask(&[OLD, NEW], &[shop, away, gone], None)).into_keys().collect::<Vec<String>>(), ["Shop"]);
    }

    #[test]
    fn a_lone_actor_s_namesake_in_the_other_version_is_told() {
        let g: Game = Game::new("twin");
        g.put("game", OLD, &[("Npc_King", 1), ("Obj_Pot", 2), ("Obj_Pot", 3), ("Npc_Cook", 5)]);
        g.put("game", NEW, &[("Npc_King", 4), ("Obj_Pot", 6)]);
        let gift = |n: &str, h: u64| Entry { kind: "gift".into(), ..pot(n, &[(h, OLD)]) };
        let j: Json = g.ask(&[OLD, NEW], &[gift("cook", 5), gift("a king", 1), pot("pot", &[(2, OLD)])], None);
        let got: Vec<(String, Vec<String>)> = j.get("rows").and_then(Json::as_arr).unwrap().iter().map(|r| (r.get("n").and_then(Json::as_str).unwrap().to_string(), list(r, "twin"))).collect();
        assert_eq!(got, [("cook".to_string(), Vec::new()), ("pot".to_string(), Vec::new()), ("a king".to_string(), strs(&[NEW]))]);
    }

    #[test]
    fn only_a_person_or_a_gift_has_a_namesake() {
        let g: Game = Game::new("people");
        g.put("game", OLD, &[("Npc_King", 1), ("Obj_Pot", 2), ("Obj_Grass", 3), ("Obj_Crate", 4), ("Obj_Rock", 5), ("Obj_Chest", 6)]);
        g.put("game", NEW, &[("Npc_King", 11), ("Obj_Pot", 12), ("Obj_Grass", 13), ("Obj_Crate", 14), ("Obj_Rock", 15), ("Obj_Chest", 16)]);
        let one = |n: &str, k: &str, h: u64| Entry { kind: k.into(), ..pot(n, &[(h, OLD)]) };
        let e: [Entry; 6] = [one("king", "gift", 1), one("pot", "pot", 2), one("grass", "grass", 3), one("crate", "crate", 4), one("rock", "rock", 5), one("chest", "chest", 6)];
        let j: Json = g.ask(&[OLD, NEW], &e, None);
        let got: BM<String, Vec<String>> = j.get("rows").and_then(Json::as_arr).unwrap().iter().map(|r| (r.get("n").and_then(Json::as_str).unwrap().to_string(), list(r, "twin"))).collect();
        let want: BM<String, Vec<String>> = ["king", "pot", "grass", "crate", "rock", "chest"].iter().map(|n| (n.to_string(), if *n == "king" { strs(&[NEW]) } else { Vec::new() })).collect();
        assert_eq!(got, want);
    }

    fn same(j: &Json, n: &str) -> Vec<(String, String)> {
        let r: &Json = j.get("rows").and_then(Json::as_arr).unwrap().iter().find(|r| r.get("n").and_then(Json::as_str) == Some(n)).unwrap_or_else(|| panic!("{n}"));
        r.get("same").and_then(Json::as_arr).unwrap().iter().map(|s| (s.get("map").and_then(Json::as_str).unwrap().to_string(), s.get("n").and_then(Json::as_str).unwrap().to_string())).collect()
    }

    #[test]
    fn the_check_at_the_same_spot_of_the_other_version_is_told() {
        let g: Game = Game::new("spot");
        g.put_at("game", OLD, &[("Obj_Pot", 1, 0.0), ("Obj_Pot", 2, 10.0), ("Obj_Grass", 3, 20.0), ("Obj_Pot", 7, 30.0), ("Obj_Pot", 8, 40.0)]);
        g.put_at("game", NEW, &[("Obj_Pot", 4, 0.3), ("Obj_Pot", 5, 10.9), ("Obj_Grass", 6, 20.2), ("Obj_Rock", 9, 30.0), ("Obj_Pot", 10, 40.5)]);
        let e: [Entry; 6] = [
            pot("near", &[(1, OLD)]),
            pot("far", &[(2, OLD)]),
            Entry { kind: "grass".into(), ..pot("grass", &[(3, OLD)]) },
            pot("other name", &[(7, OLD)]),
            pot("edge", &[(8, OLD)]),
            pot("after", &[(4, NEW)]),
        ];
        let j: Json = g.ask(&[OLD, NEW], &e, None);
        assert_eq!(same(&j, "near"), [(NEW.to_string(), "after".to_string())]);
        assert_eq!(same(&j, "far"), []);
        assert_eq!(same(&j, "grass"), [(NEW.to_string(), String::new())]);
        assert_eq!(same(&j, "other name"), []);
        assert_eq!(same(&j, "edge"), [(NEW.to_string(), String::new())]);
        assert_eq!(same(&j, "after"), [(OLD.to_string(), "near".to_string())]);
    }

    #[test]
    fn a_tracker_row_s_one_map_is_not_held_against_the_files() {
        let g: Game = Game::new("home");
        g.put("game", OLD, &[("Npc_King", 1)]);
        g.put("game", NEW, &[("Npc_King", 1)]);
        let e: Entry = Entry { files: Vec::new(), map: OLD.into(), ..pot("king", &[(1, OLD)]) };
        assert_eq!(count(&g.ask(&[OLD, NEW], &[e], None), "odd"), 0);
    }

    #[test]
    fn a_mod_that_is_not_there_is_refused() {
        let g: Game = Game::new("pick");
        g.put("game", OLD, &[]);
        let mut lib: Library = Library { fs: crate::files::tests::folder(&g.0.join("game")), defs: Vec::new(), mods: Vec::new(), actors: Actors::default() };
        assert!(all(&mut lib, Some(0), &[], &Logic::default()).is_err());
        assert!(all(&mut lib, None, &[], &Logic::default()).is_ok());
    }

    fn real() -> Option<(Json, Names)> {
        let root: String = std::env::var("OOTRR_ROMFS").ok()?;
        let n: Names = Names::load().unwrap();
        let mut lib: Library = Library::open(Files::folder(P::new(&root)).unwrap(), Vec::new()).unwrap();
        Some((all(&mut lib, None, &n.entries, &n.logic).unwrap(), n))
    }

    #[test]
    fn kakariko_s_checks_of_one_version_are_listed() {
        let Some((j, _)) = real() else {
            return;
        };
        let r: BM<String, (Vec<String>, Vec<String>, Vec<String>)> = rows(&j);
        let pots = |n: &str, k: usize| (1..=k).map(|i| format!("{n} {i}")).collect::<Vec<String>>();
        for n in ["Kak Outside Impa's House Adult Grass 1".to_string()] {
            let (has, not, other): &(Vec<String>, Vec<String>, Vec<String>) = r.get(&n).unwrap_or_else(|| panic!("{n}"));
            assert_eq!((has.len(), not.len(), other.len()), (1, 1, 0), "{n}");
        }
        for n in ["ZD (Complete Water Temple) Near Diving Minigame Adult Pot 1", "ZD (Complete Water Temple) Near Diving Minigame Adult Pot 2", "ZD (Complete Water Temple) Near Diving Minigame Adult Pot 3", "ZD Near Diving Minigame Pot 1", "ZD Near Diving Minigame Pot 2"].map(String::from) {
            assert_eq!(r[&n], (strs(&["ZoraDomain_Adult_Alternative"]), strs(&["ZoraDomain_Adult"]), strs(&["ZoraDomain_Child"])), "{n}");
        }
        assert!(!r.contains_key("Kak Windmill Roof Chest"));
        for n in ["Kak Guard Tower Pot", "Kak Near Impas House Pot 1", "Kak Near Potion Shop Pot 2"] {
            assert!(!r.contains_key(n), "{n}");
        }
        let order: Vec<&str> = j.get("rows").and_then(Json::as_arr).unwrap().iter().filter_map(|r| r.get("n").and_then(Json::as_str)).collect();
        let at = |n: &str| order.iter().position(|x| *x == n).unwrap();
        assert!(at("Kak Man on Roof") < at("Kak Anju Trade Pocket Cucco"));
        let people: [&str; 6] = ["Kak Anju as Adult", "Kak Man on Roof", "Kak Anju Trade Pocket Cucco", "Kak Granny Buy Blue Potion", "Kak Granny Trade Odd Mushroom", "ZD Trade Prescription"];
        for r in j.get("rows").and_then(Json::as_arr).unwrap() {
            let n: &str = r.get("n").and_then(Json::as_str).unwrap();
            assert_eq!(!list(r, "twin").is_empty(), people.contains(&n), "{n}");
        }
        assert_eq!(same(&j, "Kak Outside Impa's House Adult Grass 1"), [("KakarikoVillage_Adult_Alternative".to_string(), String::new())]);
        let zd: [&str; 5] = ["ZD (Complete Water Temple) Near Diving Minigame Adult Pot 1", "ZD (Complete Water Temple) Near Diving Minigame Adult Pot 2", "ZD (Complete Water Temple) Near Diving Minigame Adult Pot 3", "ZD Near Diving Minigame Pot 1", "ZD Near Diving Minigame Pot 2"];
        for r in j.get("rows").and_then(Json::as_arr).unwrap() {
            let n: &str = r.get("n").and_then(Json::as_str).unwrap();
            if zd.contains(&n) {
                assert!(!list(r, "told").is_empty(), "{n} names the Water Temple in its rule");
            }
        }
        assert_eq!((count(&j, "groups"), count(&j, "unread"), count(&j, "odd")), (2, 0, 0));
    }

    #[test]
    #[ignore]
    fn print_the_list() {
        let Some((j, _)) = real() else {
            return;
        };
        for r in j.get("rows").and_then(Json::as_arr).unwrap() {
            let rule: Vec<&str> = r.get("l").and_then(Json::as_arr).unwrap().iter().filter_map(|p| p.get("rule").and_then(Json::as_str)).collect();
            println!("ROW {} | {} | {} | has {} | not {} | other {} | twin {} | told {} | same {} | {rule:?}", r.get("n").unwrap(), r.get("area").unwrap(), r.get("k").unwrap(), r.get("has").unwrap(), r.get("not").unwrap(), r.get("other").unwrap(), r.get("twin").unwrap(), r.get("told").unwrap(), r.get("same").unwrap());
        }
        for k in ["groups", "odd", "none", "checks", "unread"] {
            println!("{k}: {}", j.get(k).unwrap());
        }
    }
}
