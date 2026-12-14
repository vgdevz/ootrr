use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::Path as P;

use ootrr_core::byml::Node;
use ootrr_core::error::Res;
use ootrr_core::json::{self, Json};

use crate::diff::{KINDS, hash_of};
use crate::editor::CATALOG_FILES;
use crate::library::Library;
use crate::maps::{Def, vec3};
use crate::names::Names;

pub const DEFAULT_TOL: f64 = 0.5;

const EMBEDDED: [(&str, &str); 5] = [
    ("locations.json", include_str!("../../data/locations.json")),
    ("pots_catalog.json", include_str!("../../data/pots_catalog.json")),
    ("pots_remake.json", include_str!("../../data/pots_remake.json")),
    ("free_remake.json", include_str!("../../data/free_remake.json")),
    ("rocks_catalog.json", include_str!("../../data/rocks_catalog.json")),
];

pub fn allows_multi_ref(file: &str) -> bool {
    matches!(file, "locations.json" | "pots_catalog.json")
}

pub fn is_location_gyaml(g: &str) -> bool {
    g.starts_with("Obj_Pot_")
        || g.starts_with("TBox_")
        || g.starts_with("Obj_Heart")
        || g.starts_with("Obj_Rupee")
        || g.starts_with("Enemy_Skulltula_Gold")
        || g.starts_with("Obj_BrokenBox_")
        || g.starts_with("Obj_LiftRock_")
        || g.starts_with("Obj_Plant_Grass_")
        || g.starts_with("Animal_Cow")
        || g.starts_with("Obj_Kokiri_Beehive")
        || g.starts_with("Enemy_FlyingPot_")
}

#[derive(Clone, Debug)]
pub struct CatalogRef {
    pub hash: String,
    pub files: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct CatalogHit {
    pub file: &'static str,
    pub idx: usize,
    pub name: String,
    pub area: String,
    pub kind: String,
    pub folder: String,
    pub age: String,
    pub conf: String,
    pub grade: String,
    pub refs: Vec<CatalogRef>,
    pub multi_ref_ok: bool,
    pub retired: bool,
}

impl CatalogHit {
    pub fn to_json(&self) -> Json {
        let refs: Vec<Json> = self
            .refs
            .iter()
            .map(|r| Json::obj().with("hash", r.hash.as_str().into()).with("files", Json::strs(r.files.iter().map(String::as_str))))
            .collect();
        let hashes: Vec<Json> = self.refs.iter().map(|r| r.hash.as_str().into()).collect();
        Json::obj()
            .with("file", self.file.into())
            .with("idx", Json::Int(self.idx as i64))
            .with("name", self.name.as_str().into())
            .with("area", self.area.as_str().into())
            .with("kind", self.kind.as_str().into())
            .with("folder", self.folder.as_str().into())
            .with("age", self.age.as_str().into())
            .with("conf", self.conf.as_str().into())
            .with("grade", self.grade.as_str().into())
            .with("hashes", Json::Arr(hashes))
            .with("refs", Json::Arr(refs))
            .with("multi_ref_ok", self.multi_ref_ok.into())
            .with("can_retire", crate::editor::can_retire_row(self.file, &self.kind).into())
            .with("retired", self.retired.into())
    }
}

pub struct CatalogIndex {
    pub rows: Vec<CatalogHit>,
    pub by_hash: BM<String, Vec<usize>>,
    pub by_folder: BM<String, Vec<usize>>,
}

fn load_cat_text(data_dir: Option<&P>, fname: &str) -> Res<String> {
    match data_dir.map(|d| d.join(fname)).filter(|p| p.is_file()) {
        Some(p) => Ok(fs::read_to_string(&p)?),
        None => Ok(EMBEDDED.iter().find(|(n, _)| *n == fname).map(|(_, s)| (*s).to_string()).unwrap_or_default()),
    }
}

fn load_retire_names(data_dir: Option<&P>, fname: &str) -> BS<String> {
    let Ok(text) = load_cat_text(data_dir, fname) else {
        return BS::new();
    };
    let Ok(doc) = json::parse(&text) else {
        return BS::new();
    };
    doc.get("retire")
        .and_then(Json::as_arr)
        .unwrap_or(&[])
        .iter()
        .filter_map(Json::as_str)
        .map(str::to_string)
        .collect()
}

impl CatalogIndex {
    pub fn load(data_dir: Option<&P>) -> Res<CatalogIndex> {
        let mut rows: Vec<CatalogHit> = Vec::new();
        let mut by_hash: BM<String, Vec<usize>> = BM::new();
        let mut by_folder: BM<String, Vec<usize>> = BM::new();
        let pots_retire: BS<String> = load_retire_names(data_dir, "pots_catalog.json");
        let rocks_retire: BS<String> = load_retire_names(data_dir, "rocks_catalog.json");

        for fname in CATALOG_FILES {
            let text: String = load_cat_text(data_dir, fname)?;
            if text.is_empty() {
                continue;
            }
            let Ok(doc) = json::parse(&text) else {
                continue;
            };
            let s = |j: &Json, k: &str| j.get(k).and_then(Json::as_str).unwrap_or("").to_string();
            for (idx, loc) in doc.get("locations").and_then(Json::as_arr).unwrap_or(&[]).iter().enumerate() {
                let mut refs: Vec<CatalogRef> = Vec::new();
                for r in loc.get("refs").and_then(Json::as_arr).unwrap_or(&[]) {
                    let h: String = s(r, "hash");
                    if h.is_empty() {
                        continue;
                    }
                    let files: Vec<String> = r
                        .get("files")
                        .and_then(Json::as_arr)
                        .unwrap_or(&[])
                        .iter()
                        .filter_map(Json::as_str)
                        .map(str::to_string)
                        .collect();
                    refs.push(CatalogRef { hash: h, files });
                }
                let row_i: usize = rows.len();
                let folder: String = s(loc, "folder");
                let name: String = s(loc, "name");
                let kind: String = s(loc, "kind");
                let is_retired: bool = match fname {
                    "rocks_catalog.json" => rocks_retire.contains(&name),
                    "locations.json" if ootrr_core::pot_slice::data::Kind::of(&kind).is_some() => pots_retire.contains(&name),
                    _ => false,
                };
                for r in &refs {
                    let list: &mut Vec<usize> = by_hash.entry(r.hash.clone()).or_default();
                    if list.last() != Some(&row_i) {
                        list.push(row_i);
                    }
                }
                if !folder.is_empty() {
                    by_folder.entry(folder.clone()).or_default().push(row_i);
                }
                rows.push(CatalogHit {
                    file: fname,
                    idx,
                    name,
                    area: s(loc, "area"),
                    kind,
                    folder,
                    age: s(loc, "age"),
                    conf: s(loc, "conf"),
                    grade: s(loc, "grade"),
                    refs,
                    multi_ref_ok: allows_multi_ref(fname),
                    retired: is_retired,
                });
            }
        }
        Ok(CatalogIndex { rows, by_hash, by_folder })
    }

    pub fn for_hash(&self, h: &str) -> Vec<Json> {
        self.by_hash
            .get(h)
            .into_iter()
            .flatten()
            .map(|&i| self.rows[i].to_json())
            .collect()
    }

    pub fn for_folder_multi(&self, folder: &str) -> Vec<Json> {
        self.by_folder
            .get(folder)
            .into_iter()
            .flatten()
            .filter(|&&i| self.rows[i].multi_ref_ok)
            .map(|&i| self.rows[i].to_json())
            .collect()
    }
}

#[derive(Clone, Debug)]
pub struct BancActor {
    pub map: String,
    pub area: String,
    pub file: String,
    pub hash: String,
    pub gyaml: String,
    pub pos: [f64; 3],
    pub drop: String,
}

fn ootrr_names_for_hash(names: &Names, hash: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: BS<String> = BS::new();
    for &i in names.of_hash(hash) {
        let e: &crate::names::Entry = &names.entries[i];
        if e.unmatched {
            continue;
        }
        let lab: &str = e.label(&names.logic);
        let picked: &str = if !lab.is_empty() {
            lab
        } else if !e.ootr.is_empty() {
            &e.ootr
        } else {
            &e.name
        };
        if !picked.is_empty() && seen.insert(picked.to_string()) {
            out.push(picked.to_string());
        }
    }
    out
}

impl BancActor {
    fn to_json(&self, cat: &CatalogIndex, names: &Names) -> Json {
        let ootrr: Vec<String> = ootrr_names_for_hash(names, &self.hash);
        Json::obj()
            .with("map", self.map.as_str().into())
            .with("area", self.area.as_str().into())
            .with("file", self.file.as_str().into())
            .with("hash", self.hash.as_str().into())
            .with("gyaml", self.gyaml.as_str().into())
            .with("pos", pos_json(self.pos))
            .with("drop", self.drop.as_str().into())
            .with("ootrr_names", Json::strs(ootrr.iter().map(String::as_str)))
            .with("catalog", Json::Arr(cat.for_hash(&self.hash)))
    }
}

fn round4(v: f64) -> f64 {
    (v * 10000.0).round_ties_even() / 10000.0
}

fn pos_json(p: [f64; 3]) -> Json {
    Json::Arr(p.into_iter().map(|v| Json::Num(round4(v))).collect())
}

pub fn dist(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f64>().sqrt()
}

fn read_area_actors(lib: &mut Library, area: &str) -> (Vec<BancActor>, Vec<String>) {
    let defs: Vec<Def> = lib.defs.iter().filter(|d| !d.variant && d.area == area).cloned().collect();
    let mut actors: Vec<BancActor> = Vec::new();
    let mut unread: Vec<String> = Vec::new();
    for d in defs {
        for kind in KINDS {
            let rel: String = d.banc_rel(kind);
            let doc: Node = match lib.fs.view(&rel) {
                Ok(v) => v,
                Err(e) => {
                    unread.push(format!("{rel}: {e}"));
                    continue;
                }
            };
            for a in doc.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
                let Some(h) = hash_of(a) else {
                    continue;
                };
                let gyaml: &str = a.get("Gyaml").and_then(Node::as_str).unwrap_or("");
                if gyaml.is_empty() {
                    continue;
                }
                let Some(pos) = vec3(a.get("Translate")) else {
                    continue;
                };
                let drop: &str = a
                    .get("Dynamic")
                    .and_then(|d| d.get("Drop__DropActor"))
                    .and_then(Node::as_str)
                    .unwrap_or("");
                actors.push(BancActor {
                    map: d.base.clone(),
                    area: d.area.clone(),
                    file: rel.clone(),
                    hash: h.to_string(),
                    gyaml: gyaml.to_string(),
                    pos,
                    drop: drop.to_string(),
                });
            }
        }
    }
    (actors, unread)
}

fn pair_relation(cat: &CatalogIndex, h1: &str, h2: &str) -> &'static str {
    let r1: &[usize] = cat.by_hash.get(h1).map(Vec::as_slice).unwrap_or(&[]);
    let r2: &[usize] = cat.by_hash.get(h2).map(Vec::as_slice).unwrap_or(&[]);
    if r1.iter().any(|i| r2.contains(i)) {
        return "linked";
    }
    if !r1.is_empty() && !r2.is_empty() {
        return "split";
    }
    if !r1.is_empty() || !r2.is_empty() {
        return "partial";
    }
    "unmapped"
}

fn group_status(cat: &CatalogIndex, hashes: &BS<String>) -> &'static str {
    let mut row_hits: BM<usize, usize> = BM::new();
    let mut covered: usize = 0;
    for h in hashes {
        if let Some(list) = cat.by_hash.get(h)
            && !list.is_empty()
        {
            covered += 1;
            for &i in list {
                *row_hits.entry(i).or_default() += 1;
            }
        }
    }
    if hashes.len() > 1 && row_hits.values().any(|&c| c >= hashes.len()) {
        return "linked";
    }
    if covered >= 2 {
        return "split";
    }
    if covered == 1 {
        return "partial";
    }
    "unmapped"
}

pub fn actor_matches(lib: &mut Library, names: &Names, data_dir: Option<&P>, map_name: &str, hash: &str, tol: f64) -> Res<Json> {
    let def: Def = lib.def(map_name)?;
    let source_map: String = def.body.clone();
    let cat: CatalogIndex = CatalogIndex::load(data_dir)?;
    let (actors, unread): (Vec<BancActor>, Vec<String>) = read_area_actors(lib, &def.area);

    let sources: Vec<&BancActor> = actors.iter().filter(|a| a.map == source_map && a.hash == hash).collect();
    let Some(src) = sources.first().copied() else {
        return Ok(Json::obj()
            .with("source", Json::Null)
            .with("matches", Json::Arr(Vec::new()))
            .with("same_hash_maps", Json::Arr(Vec::new()))
            .with("area_catalog", Json::Arr(cat.for_folder_multi(&def.area)))
            .with("unread", Json::strs(unread.iter().map(String::as_str))));
    };

    let mut same_hash_maps: BS<String> = BS::new();
    let mut matches: Vec<(f64, &BancActor)> = Vec::new();
    for b in &actors {
        if b.map == source_map {
            continue;
        }
        if b.hash == src.hash {
            same_hash_maps.insert(b.map.clone());
            continue;
        }
        if b.gyaml != src.gyaml {
            continue;
        }
        let d: f64 = dist(&src.pos, &b.pos);
        if d <= tol {
            matches.push((d, b));
        }
    }
    matches.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.map.cmp(&b.1.map)));

    let mut match_jsons: Vec<Json> = Vec::with_capacity(matches.len());
    for (d, m) in &matches {
        let mut mj: Json = m.to_json(&cat, names);
        mj.put("dist", Json::Num(round4(*d)));
        mj.put("relation", pair_relation(&cat, &src.hash, &m.hash).into());
        match_jsons.push(mj);
    }

    Ok(Json::obj()
        .with("source", src.to_json(&cat, names))
        .with("matches", Json::Arr(match_jsons))
        .with("same_hash_maps", Json::strs(same_hash_maps.iter().map(String::as_str)))
        .with("area_catalog", Json::Arr(cat.for_folder_multi(&def.area)))
        .with("unread", Json::strs(unread.iter().map(String::as_str))))
}

struct Dsu(Vec<usize>);

impl Dsu {
    fn new(n: usize) -> Self {
        Dsu((0..n).collect())
    }
    fn find(&mut self, mut x: usize) -> usize {
        while self.0[x] != x {
            self.0[x] = self.0[self.0[x]];
            x = self.0[x];
        }
        x
    }
    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb): (usize, usize) = (self.find(a), self.find(b));
        if ra != rb {
            self.0[rb] = ra;
        }
    }
}

pub fn list_matches(lib: &mut Library, names: &Names, data_dir: Option<&P>, area_filter: Option<&str>, tol: f64, locations_only: bool) -> Res<Json> {
    let cat: CatalogIndex = CatalogIndex::load(data_dir)?;
    let mut area_counts: BM<String, usize> = BM::new();
    for d in &lib.defs {
        if !d.variant {
            *area_counts.entry(d.area.clone()).or_default() += 1;
        }
    }
    let areas: Vec<String> = area_counts
        .into_iter()
        .filter(|(a, c)| *c >= 2 && area_filter.is_none_or(|f| f == a))
        .map(|(a, _)| a)
        .collect();

    let mut groups_out: Vec<(u8, String, String, Json)> = Vec::new();
    let mut unread_all: Vec<String> = Vec::new();
    let mut all_areas: BS<String> = BS::new();

    for area in areas {
        all_areas.insert(area.clone());
        let (actors, unread): (Vec<BancActor>, Vec<String>) = read_area_actors(lib, &area);
        unread_all.extend(unread);

        let mut by_gyaml: BM<String, Vec<BancActor>> = BM::new();
        for a in actors {
            by_gyaml.entry(a.gyaml.clone()).or_default().push(a);
        }

        for (gyaml, mut list) in by_gyaml {
            let distinct_maps: BS<&str> = list.iter().map(|a| a.map.as_str()).collect();
            if distinct_maps.len() < 2 {
                continue;
            }
            list.sort_by(|a, b| a.pos[0].total_cmp(&b.pos[0]));
            let mut dsu: Dsu = Dsu::new(list.len());
            let mut has_edge: Vec<bool> = vec![false; list.len()];
            for i in 0..list.len() {
                for j in (i + 1)..list.len() {
                    if list[j].pos[0] - list[i].pos[0] > tol {
                        break;
                    }
                    if list[i].map == list[j].map || list[i].hash == list[j].hash {
                        continue;
                    }
                    if dist(&list[i].pos, &list[j].pos) <= tol {
                        dsu.union(i, j);
                        has_edge[i] = true;
                        has_edge[j] = true;
                    }
                }
            }

            let mut comps: BM<usize, Vec<usize>> = BM::new();
            for (i, used) in has_edge.iter().enumerate() {
                if *used {
                    comps.entry(dsu.find(i)).or_default().push(i);
                }
            }

            for (_, idxs) in comps {
                let mut by_mh: BM<(String, String), &BancActor> = BM::new();
                for &i in &idxs {
                    let a: &BancActor = &list[i];
                    by_mh.entry((a.map.clone(), a.hash.clone())).or_insert(a);
                }
                let unique_hashes: BS<String> = by_mh.values().map(|a| a.hash.clone()).collect();
                let unique_maps: BS<&str> = by_mh.values().map(|a| a.map.as_str()).collect();
                if unique_hashes.len() < 2 || unique_maps.len() < 2 {
                    continue;
                }

                let mut cat_ids: BS<usize> = BS::new();
                let mut ootrr_set: BS<String> = BS::new();
                for h in &unique_hashes {
                    if let Some(ids) = cat.by_hash.get(h) {
                        cat_ids.extend(ids.iter().copied());
                    }
                    ootrr_set.extend(ootrr_names_for_hash(names, h));
                }
                let is_loc: bool = !cat_ids.is_empty() || !ootrr_set.is_empty() || is_location_gyaml(&gyaml);
                if locations_only && !is_loc {
                    continue;
                }

                let status: &str = group_status(&cat, &unique_hashes);
                let rank: u8 = match status {
                    "partial" => 0,
                    "split" => 1,
                    "unmapped" => 2,
                    _ => 3,
                };
                let members: Vec<&BancActor> = by_mh.into_values().collect();
                let anchor: [f64; 3] = members[0].pos;
                let max_dist: f64 = members.iter().map(|m| dist(&anchor, &m.pos)).fold(0.0_f64, f64::max);
                let actor_jsons: Vec<Json> = members.iter().map(|m| m.to_json(&cat, names)).collect();
                let cat_jsons: Vec<Json> = cat_ids.iter().map(|&i| cat.rows[i].to_json()).collect();

                let row: Json = Json::obj()
                    .with("area", area.as_str().into())
                    .with("gyaml", gyaml.as_str().into())
                    .with("pos", pos_json(anchor))
                    .with("max_dist", Json::Num(round4(max_dist)))
                    .with("status", status.into())
                    .with("is_location", is_loc.into())
                    .with("ootrr_names", Json::strs(ootrr_set.iter().map(String::as_str)))
                    .with("actors", Json::Arr(actor_jsons))
                    .with("catalog", Json::Arr(cat_jsons))
                    .with("area_catalog", Json::Arr(cat.for_folder_multi(&area)));
                groups_out.push((rank, area.clone(), gyaml.clone(), row));
            }
        }
    }

    groups_out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2)));
    let rows: Vec<Json> = groups_out.into_iter().map(|x| x.3).collect();

    Ok(Json::obj()
        .with("areas", Json::strs(all_areas.iter().map(String::as_str)))
        .with("rows", Json::Arr(rows))
        .with("unread", Json::strs(unread_all.iter().map(String::as_str))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ootrr_core::byml::Byml;
    use ootrr_core::zs::compress_raw;
    use std::path::PathBuf as PB;

    struct TempDir(PB);
    impl TempDir {
        fn new(name: &str) -> Self {
            let p: PB = std::env::temp_dir().join(format!("ootrr-cross-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            TempDir(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write_body(root: &P, area: &str, base: &str) {
        let dir: PB = root.join("Phive").join("StaticCompoundBody").join(area);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("{base}.Nin_Ounce_NVN2.bphsc.zs")), b"").unwrap();
    }

    fn write_banc(root: &P, area: &str, base: &str, kind: &str, actors: &[(&str, u64, [f32; 3], Option<&str>)]) {
        let dir: PB = root.join("Banc").join(area);
        fs::create_dir_all(&dir).unwrap();
        let list: Vec<Node> = actors
            .iter()
            .map(|(gyaml, hash, pos, drop)| {
                let mut m: Vec<(String, Node)> = vec![
                    ("Gyaml".into(), Node::Str((*gyaml).into())),
                    ("Hash".into(), Node::U64(*hash)),
                    ("Translate".into(), Node::Arr(pos.iter().map(|&v| Node::F32(v)).collect())),
                ];
                if let Some(d) = drop {
                    m.push(("Dynamic".into(), Node::Map(vec![("Drop__DropActor".into(), Node::Str((*d).into()))])));
                }
                Node::Map(m)
            })
            .collect();
        let b: Byml = Byml { root: Node::Map(vec![("Actors".into(), Node::Arr(list))]), version: 7, big: false };
        let bytes: Vec<u8> = compress_raw(&b.write().unwrap(), None).unwrap();
        fs::write(dir.join(format!("{base}_{kind}.bcett.byml.zs")), bytes).unwrap();
    }

    #[test]
    fn finds_same_actor_different_hash_at_same_spot_across_sibling_maps() {
        let game: TempDir = TempDir::new("game");
        let data: TempDir = TempDir::new("data");

        write_body(&game.0, "KokiriForest", "KokiriForest_Child");
        write_body(&game.0, "KokiriForest", "KokiriForest_Adult");
        write_banc(
            &game.0,
            "KokiriForest",
            "KokiriForest_Child",
            "Dynamic",
            &[("Obj_Pot_A_01", 101, [10.0, 2.0, 30.0], Some("Obj_Rupee_Green"))],
        );
        write_banc(&game.0, "KokiriForest", "KokiriForest_Child", "Static", &[]);
        write_banc(
            &game.0,
            "KokiriForest",
            "KokiriForest_Adult",
            "Dynamic",
            &[
                ("Obj_Pot_A_01", 202, [10.1, 2.0, 30.0], Some("Obj_Rupee_Green")),
                ("Obj_Pot_A_01", 303, [50.0, 2.0, 30.0], None),
            ],
        );
        write_banc(&game.0, "KokiriForest", "KokiriForest_Adult", "Static", &[]);

        fs::write(
            data.0.join("pots_catalog.json"),
            r#"{"format":1,"retire":[],"locations":[{"name":"KF Know it All House Pot 1","area":"Kokiri Forest","kind":"pot","vanilla":"Rupee (1)","item":"Obj_Rupee_Green","conf":"pool","folder":"KokiriForest","via":"drop","age":"adult","refs":[{"hash":"202","files":["Banc/KokiriForest/KokiriForest_Adult_Dynamic.bcett.byml.zs"]}],"ev":["pool"]}]}"#,
        )
        .unwrap();

        let mut lib: Library = Library {
            fs: crate::files::tests::folder(&game.0),
            defs: vec![
                Def { base: "KokiriForest_Child".into(), area: "KokiriForest".into(), body: "KokiriForest_Child".into(), tiles: BS::new(), variant: false },
                Def { base: "KokiriForest_Adult".into(), area: "KokiriForest".into(), body: "KokiriForest_Adult".into(), tiles: BS::new(), variant: false },
            ],
            mods: Vec::new(),
            actors: crate::actors::Actors::default(),
        };

        let names_before: Names = Names::load_from(Some(&data.0)).unwrap();
        let actor_res: Json = actor_matches(&mut lib, &names_before, Some(&data.0), "KokiriForest_Child", "101", 0.5).unwrap();
        let matches: &[Json] = actor_res.get("matches").and_then(Json::as_arr).unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].get("hash").and_then(Json::as_str), Some("202"));
        assert_eq!(matches[0].get("map").and_then(Json::as_str), Some("KokiriForest_Adult"));
        assert_eq!(matches[0].get("relation").and_then(Json::as_str), Some("partial"));
        assert_eq!(
            matches[0].get("ootrr_names").and_then(Json::as_arr).unwrap()[0].as_str(),
            Some("KF Know it All House Pot 1")
        );

        let list_res: Json = list_matches(&mut lib, &names_before, Some(&data.0), None, 0.5, true).unwrap();
        let rows: &[Json] = list_res.get("rows").and_then(Json::as_arr).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].get("status").and_then(Json::as_str), Some("partial"));
        assert_eq!(rows[0].get("actors").and_then(Json::as_arr).unwrap().len(), 2);
        assert_eq!(
            rows[0].get("ootrr_names").and_then(Json::as_arr).unwrap()[0].as_str(),
            Some("KF Know it All House Pot 1")
        );

        let assoc_req: Json = json::parse(
            r#"{"file":"pots_catalog.json","idx":0,"add_refs":[{"hash":"101","files":["Banc/KokiriForest/KokiriForest_Child_Dynamic.bcett.byml.zs"]}],"age":"adult,child"}"#,
        )
        .unwrap();
        crate::editor::associate_refs(Some(&data.0), &assoc_req).unwrap();

        let reloaded: Names = Names::load_from(Some(&data.0)).unwrap();
        assert!(!reloaded.of_hash("101").is_empty());

        let after_actor: Json = actor_matches(&mut lib, &reloaded, Some(&data.0), "KokiriForest_Child", "101", 0.5).unwrap();
        let after_matches: &[Json] = after_actor.get("matches").and_then(Json::as_arr).unwrap();
        assert_eq!(after_matches[0].get("relation").and_then(Json::as_str), Some("linked"));

        let after_list: Json = list_matches(&mut lib, &reloaded, Some(&data.0), None, 0.5, true).unwrap();
        let after_rows: &[Json] = after_list.get("rows").and_then(Json::as_arr).unwrap();
        assert_eq!(after_rows[0].get("status").and_then(Json::as_str), Some("linked"));
    }
}
