use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use ootrr_core::error::Res;
use ootrr_core::flow_extra::{MEDIGORON, cows};
use ootrr_core::json::{Json, parse};
use ootrr_core::open_world::skips::BEAN_SALESMAN;
use ootrr_core::pot_slice::data::Kind;
use ootrr_core::scrubs_b::CAT as MENU_CAT;
use ootrr_core::settings::schema;

use crate::need::Logic;

const SALE_CAT: &str = "scrub_sale";
pub const TREE: &str = "Obj_Tree";
pub const RETIRED: &str = "retired";
const CATALOGS: [(&str, &str); 5] = [
    ("locations.json", include_str!("../../data/locations.json")),
    ("pots_catalog.json", include_str!("../../data/pots_catalog.json")),
    ("pots_remake.json", include_str!("../../data/pots_remake.json")),
    ("rocks_catalog.json", include_str!("../../data/rocks_catalog.json")),
    ("free_remake.json", include_str!("../../data/free_remake.json")),
];
const TRACKER: &str = include_str!("../../data/tracker_targets.json");
const SCRUBS: &str = include_str!("../../data/scrubs_b.json");
const COWS: &str = include_str!("../../data/cow_clones.json");
const EVENTS: &str = include_str!("../../data/event_chests.json");
const SHOPS: &str = include_str!("../../data/shops.json");
const FLOW: &str = include_str!("../../data/flow_locations.json");
const SLICE: &str = include_str!("../../data/slice.json");
const FILTERS: [(&str, &str, &[&str]); 15] = [
    ("chests", "shuffle_chests", &["chest", "trap_chest"]),
    ("pots", "shuffle_pots", &["pot", "flying_pot"]),
    ("crates", "shuffle_crates", &["crate"]),
    ("beehives", "shuffle_beehives", &["beehive"]),
    ("rocks", "shuffle_rocks", &["rock"]),
    ("grass", "shuffle_grass", &["grass"]),
    ("scrubs", "shuffle_scrubs", &["scrub"]),
    ("freestanding", "shuffle_freestanding_items", &["freestanding", "heart", "heart_piece", "rupee", "pickup"]),
    ("cows", "shuffle_cows", &[]),
    ("cows_other", "shuffle_cows_other", &[]),
    ("scrubs_a", "shuffle_scrubs_a", &[]),
    ("merchants", "shuffle_merchants", &[]),
    ("scrubs_b", "shuffle_scrubs_b", &[]),
    ("skulltulas", "shuffle_skulltulas", &["gs", "skulltula"]),
    ("shops", "shuffle_shops", &["shop"]),
];

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub file: &'static str,
    pub name: String,
    pub vanilla: String,
    pub kind: String,
    pub hashes: Vec<String>,
    pub files: Vec<String>,
    pub map: String,
    pub keepers: Vec<String>,
    pub unmatched: bool,
    pub note: String,
    pub ootr: String,
    pub filters: Vec<&'static str>,
}

#[derive(Clone, Debug)]
pub struct Filter {
    pub id: &'static str,
    pub setting: &'static str,
    pub label: String,
    pub why: String,
}

pub struct Names {
    pub entries: Vec<Entry>,
    pub filters: Vec<Filter>,
    pub logic: Logic,
    pub golds: BM<String, String>,
    by_hash: BM<String, Vec<usize>>,
}

pub struct Scope {
    rels: BS<String>,
    bases: BS<String>,
}

#[derive(Default)]
pub struct Marks {
    pub filters: Vec<&'static str>,
    pub rows: Vec<usize>,
}

fn text(j: &Json, k: &str) -> String {
    match j.get(k) {
        Some(Json::Str(s)) => s.clone(),
        Some(Json::Int(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn rows<'a>(j: &'a Json, k: &str) -> &'a [Json] {
    j.get(k).and_then(Json::as_arr).unwrap_or(&[])
}

fn texts(j: &Json, k: &str) -> Vec<String> {
    rows(j, k).iter().filter_map(Json::as_str).map(str::to_string).collect()
}

fn once(v: Vec<String>) -> Vec<String> {
    let mut seen: BS<String> = BS::new();
    v.into_iter().filter(|s| !s.is_empty() && seen.insert(s.clone())).collect()
}

fn places(v: &[Json]) -> (Vec<String>, Vec<String>) {
    (v.iter().map(|x| text(x, "hash")).collect(), v.iter().flat_map(|x| texts(x, "files")).collect())
}

fn spots(v: &[Json]) -> (Vec<String>, Vec<String>) {
    (v.iter().map(|x| text(x, "hash")).collect(), v.iter().map(|x| text(x, "file")).collect())
}

fn entry(mut e: Entry) -> Entry {
    e.hashes = once(e.hashes);
    e.files = once(e.files);
    e
}

fn catalog(file: &'static str, d: &Json) -> Vec<Entry> {
    let retired: Vec<String> = texts(d, "retire");
    let mut out: Vec<Entry> = Vec::new();
    for r in rows(d, "locations") {
        let (hashes, files): (Vec<String>, Vec<String>) = places(rows(r, "refs"));
        let name: String = text(r, "name");
        let note: String = if retired.contains(&name) { RETIRED.to_string() } else { String::new() };
        out.push(entry(Entry { file, name, vanilla: text(r, "vanilla"), kind: text(r, "kind"), hashes, files, note, ..Entry::default() }));
    }
    for r in rows(d, "unmatched_remake") {
        let (hashes, files): (Vec<String>, Vec<String>) = places(rows(r, "refs"));
        let name: String = format!("(no logic location) {}", text(r, "folder"));
        out.push(entry(Entry { file, name, vanilla: text(r, "item"), kind: text(r, "kind"), hashes, files, unmatched: true, ..Entry::default() }));
    }
    out
}

fn tracker(d: &Json) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for t in rows(d, "targets") {
        let id: String = text(t, "id");
        let mut h: Vec<String> = id.split_once(':').map(|x| x.1).filter(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())).map(str::to_string).into_iter().collect();
        h.extend(texts(t, "keys").into_iter().chain(texts(t, "keys2")).chain([text(t, "anchor")]));
        let hashes: Vec<String> = once(h);
        let how: String = text(t, "how");
        let note: String = if hashes.is_empty() { format!("no actor given: named by {} only", if how.is_empty() { "nothing" } else { &how }) } else { String::new() };
        out.push(entry(Entry { file: "tracker_targets.json", name: text(t, "name"), ootr: text(t, "ootr"), kind: text(t, "kind"), hashes, map: text(t, "map"), note, ..Entry::default() }));
    }
    out
}

fn others() -> Res<Vec<Entry>> {
    let mut out: Vec<Entry> = Vec::new();
    for s in rows(&parse(SCRUBS)?, "scrubs") {
        let (hashes, files): (Vec<String>, Vec<String>) = spots(rows(s, "placements"));
        let at: String = text(s, "location");
        let note: &str = if !at.is_empty() && !text(s, "flag").is_empty() { "" } else { "undecided: no location or no flag yet, so it can't join the pool" };
        let name: String = if at.is_empty() { format!("Menu scrub {}", text(s, "key")) } else { at };
        out.push(entry(Entry { file: "scrubs_b.json", name, kind: "scrub".to_string(), hashes, files, note: note.to_string(), ..Entry::default() }));
    }
    for c in rows(&parse(COWS)?, "clones") {
        let (hashes, files): (Vec<String>, Vec<String>) = spots(rows(c, "spots"));
        out.push(entry(Entry { file: "cow_clones.json", name: text(c, "location"), kind: "cow".to_string(), hashes, files, ..Entry::default() }));
    }
    for c in rows(&parse(EVENTS)?, "chests") {
        let at: String = text(c, "location");
        let name: String = if at.is_empty() { text(c, "gyaml") } else { at };
        let (hashes, files): (Vec<String>, Vec<String>) = (vec![text(c, "hash")], texts(c, "files"));
        out.push(entry(Entry { file: "event_chests.json", name, vanilla: text(c, "vanilla"), kind: "chest".to_string(), hashes, files, ..Entry::default() }));
    }
    for s in rows(&parse(SHOPS)?, "shops") {
        out.push(entry(Entry { file: "shops.json", name: text(s, "shop"), kind: "shop".to_string(), files: texts(s, "bancs"), keepers: texts(s, "keepers"), ..Entry::default() }));
    }
    Ok(out)
}

fn gated(cat: &str) -> Res<BS<String>> {
    Ok(rows(&parse(FLOW)?, "locations").iter().filter(|x| text(x, "support") == "gated" && text(x, "cat") == cat).map(|x| text(x, "name")).collect())
}

fn filters() -> Vec<Filter> {
    let all: &[ootrr_core::settings::Setting] = &schema().settings;
    let at = |id: &str| all.iter().position(|s| s.id == id).unwrap_or(usize::MAX);
    let mut out: Vec<Filter> = FILTERS
        .iter()
        .map(|(id, setting, _)| Filter { id, setting, label: all.iter().find(|s| s.id == *setting).map(|s| s.label.clone()).unwrap_or_else(|| id.to_string()), why: format!("setting {setting}") })
        .collect();
    out.sort_by_key(|f| at(f.setting));
    out.push(Filter { id: "trees", setting: "", label: "Trees".to_string(), why: format!("By actor name ({TREE}*): the settings have no tree setting and no data file names a tree") });
    out.push(Filter { id: "named", setting: "", label: "OOTRR's own names".to_string(), why: "Every actor that a data file or the tracker targets names".to_string() });
    out
}

fn filters_of(e: &Entry, sale: &BS<String>, menu: &BS<String>) -> Vec<&'static str> {
    if e.unmatched {
        return Vec::new();
    }
    let mut ids: Vec<&'static str> = FILTERS.iter().filter(|f| f.2.contains(&e.kind.as_str())).map(|f| f.0).collect();
    let names: [&str; 2] = [&e.name, &e.ootr];
    let is = |list: &[&str]| names.iter().any(|n| list.contains(n));
    if is(&cows::LOCS) {
        ids.push("cows");
    }
    if is(&cows::OTHER) {
        ids.push("cows_other");
    }
    if e.kind == "scrub" {
        if names.iter().any(|n| sale.contains(*n)) {
            ids.push("scrubs_a");
        }
        if e.file == "scrubs_b.json" || names.iter().any(|n| menu.contains(*n)) {
            ids.push("scrubs_b");
        }
    }
    if is(&[MEDIGORON, BEAN_SALESMAN]) {
        ids.push("merchants");
    }
    if e.kind == "shop" && !ids.contains(&"shops") {
        ids.push("shops");
    }
    ids.push("named");
    ids
}

impl Scope {
    pub fn new(rels: impl IntoIterator<Item = String>, bases: impl IntoIterator<Item = String>) -> Scope {
        Scope { rels: rels.into_iter().map(|r| r.to_lowercase()).collect(), bases: bases.into_iter().collect() }
    }

    pub fn holds(&self, e: &Entry) -> bool {
        e.files.iter().any(|f| self.rels.contains(&f.to_lowercase())) || (e.files.is_empty() && !e.map.is_empty() && self.bases.contains(&e.map))
    }
}

impl Entry {
    pub fn label<'a>(&'a self, logic: &Logic) -> &'a str {
        if let Some(n) = self.known(logic) {
            return n;
        }
        if !self.ootr.is_empty() {
            return &self.ootr;
        }
        if self.unmatched || self.file == "tracker_targets.json" { "" } else { &self.name }
    }

    pub fn known<'a>(&'a self, logic: &Logic) -> Option<&'a str> {
        if self.unmatched { None } else { logic.known(&[&self.name, &self.ootr]) }
    }

    pub fn lost(&self) -> bool {
        self.hashes.is_empty() && self.files.is_empty() && self.map.is_empty() && self.keepers.is_empty() && !self.unmatched
    }

    pub fn json(&self, i: usize, logic: &Logic) -> Json {
        let known: &str = self.known(logic).unwrap_or("");
        Json::obj()
            .with("i", Json::Int(i as i64))
            .with("f", self.file.into())
            .with("n", self.name.as_str().into())
            .with("o", self.ootr.as_str().into())
            .with("v", self.vanilla.as_str().into())
            .with("k", self.kind.as_str().into())
            .with("t", self.note.as_str().into())
            .with("u", self.unmatched.into())
            .with("s", Json::strs(self.filters.iter().copied().filter(|f| *f != "named")))
            .with("lk", known.into())
            .with("l", Json::Arr(logic.paths(known)))
            .with("lab", self.label(logic).into())
    }
}

impl Names {
    pub fn load() -> Res<Names> {
        Self::load_from(None)
    }

    pub fn load_from(dir: Option<&P>) -> Res<Names> {
        let read_cat = |file: &str, fallback: &str| -> Res<String> {
            if let Some(d) = dir {
                let p: PB = d.join(file);
                if p.is_file() {
                    return Ok(fs::read_to_string(&p)?);
                }
            }
            Ok(fallback.to_string())
        };
        let mut entries: Vec<Entry> = Vec::new();
        let mut golds: BM<String, String> = BM::new();
        let pots_text: String = read_cat(CATALOGS[1].0, CATALOGS[1].1)?;
        let pots: Json = parse(&pots_text)?;
        let mut gone: BS<String> = rows(&pots, "locations").iter().map(|r| text(r, "name")).collect();
        gone.extend(texts(&pots, "retire"));
        for (file, t) in CATALOGS {
            let text_src: String = read_cat(file, t)?;
            let d: Json = parse(&text_src)?;
            let mut got: Vec<Entry> = catalog(file, &d);
            if file == "locations.json" {
                golds.extend(got.iter().filter(|e| !e.unmatched && e.kind == "gs").flat_map(|e| e.hashes.iter().map(|h| (h.clone(), e.name.clone()))));
                got.retain(|e| e.unmatched || Kind::of(&e.kind).is_none() || !gone.contains(&e.name));
            }
            entries.extend(got);
        }
        entries.extend(tracker(&parse(TRACKER)?));
        entries.extend(others()?);
        let have: BS<String> = entries.iter().map(|e| e.name.clone()).collect();
        for c in rows(&parse(SLICE)?, "chests") {
            let name: String = text(c, "name");
            if !have.contains(&name) {
                entries.push(Entry { file: "slice.json", name, kind: "chest".to_string(), ..Entry::default() });
            }
        }
        let (sale, menu): (BS<String>, BS<String>) = (gated(SALE_CAT)?, gated(MENU_CAT)?);
        let mut by_hash: BM<String, Vec<usize>> = BM::new();
        for (i, e) in entries.iter_mut().enumerate() {
            e.filters = filters_of(e, &sale, &menu);
            for h in &e.hashes {
                by_hash.entry(h.clone()).or_default().push(i);
            }
        }
        Ok(Names { entries, filters: filters(), logic: Logic::load_from(dir)?, golds, by_hash })
    }

    pub fn here(&self, s: &Scope) -> Vec<usize> {
        (0..self.entries.len()).filter(|i| s.holds(&self.entries[*i])).collect()
    }

    pub fn of_hash(&self, h: &str) -> &[usize] {
        self.by_hash.get(h).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn marks(&self, hash: &str, actor: &str, here: &[usize]) -> Marks {
        let mut m: Marks = Marks { rows: self.of_hash(hash).to_vec(), filters: Vec::new() };
        for k in here {
            if self.entries[*k].keepers.iter().any(|n| n == actor) && !m.rows.contains(k) {
                m.rows.push(*k);
            }
        }
        for f in m.rows.iter().flat_map(|k| &self.entries[*k].filters) {
            if !m.filters.contains(f) {
                m.filters.push(f);
            }
        }
        if actor.starts_with(TREE) {
            m.filters.push("trees");
        }
        m
    }

    pub fn lost(&self) -> Vec<&Entry> {
        self.entries.iter().filter(|e| e.lost()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_filter_is_a_setting_of_the_page() {
        for (_, s, _) in FILTERS {
            assert!(schema().settings.iter().any(|x| x.id == s), "{s}");
        }
        let f: Vec<Filter> = filters();
        assert_eq!(f.len(), FILTERS.len() + 2);
        assert_eq!(f[f.len() - 1].id, "named");
    }

    #[test]
    fn data_rows_keep_their_hashes_kinds_and_filters() {
        let n: Names = Names::load().unwrap();
        assert!(n.entries.len() > 2900, "{}", n.entries.len());
        assert_eq!(n.golds.len(), 96);
        let e: &Entry = n.entries.iter().find(|e| e.name == "KF Midos Top Left Chest" && e.file == "locations.json").unwrap();
        assert_eq!(e.filters, ["chests", "named"]);
        assert!(n.of_hash(&e.hashes[0]).iter().any(|k| n.entries[*k].name == e.name));
        for f in FILTERS {
            assert!(n.entries.iter().any(|e| e.filters.contains(&f.0)), "{}", f.0);
        }
    }

    #[test]
    fn a_row_the_pots_replace_is_not_read_twice() {
        let n: Names = Names::load().unwrap();
        let pots: BS<&str> = n.entries.iter().filter(|e| e.file == "pots_catalog.json" && !e.unmatched).map(|e| e.name.as_str()).collect();
        assert!(!pots.is_empty());
        assert!(!n.entries.iter().any(|e| e.file == "locations.json" && Kind::of(&e.kind).is_some() && pots.contains(e.name.as_str())));
    }

    #[test]
    fn a_map_holds_the_rows_of_its_files_or_its_name() {
        let s: Scope = Scope::new(["Banc/A/B_Static.bcett.byml.zs".to_string()], ["B".to_string()]);
        let e: Entry = Entry { files: vec!["banc/a/b_static.BCETT.byml.zs".to_string()], map: "C".to_string(), ..Entry::default() };
        assert!(s.holds(&e));
        assert!(s.holds(&Entry { map: "B".to_string(), ..Entry::default() }));
        assert!(!s.holds(&Entry { map: "B".to_string(), files: vec!["x".to_string()], ..Entry::default() }));
        assert!(!s.holds(&Entry::default()));
    }

    #[test]
    fn shopkeepers_are_told_by_name_on_their_own_maps() {
        let n: Names = Names::load().unwrap();
        let k: usize = n.entries.iter().position(|e| !e.keepers.is_empty()).unwrap();
        let who: &str = &n.entries[k].keepers[0];
        assert_eq!(n.marks("", who, &[k]).rows, [k]);
        assert!(n.marks("", who, &[]).rows.is_empty());
        assert_eq!(n.marks("", "Obj_Tree_A", &[]).filters, ["trees"]);
    }
}
