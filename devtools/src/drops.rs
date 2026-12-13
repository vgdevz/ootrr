use std::collections::{BTreeMap as BM, BTreeSet as BS, HashMap as HM};
use std::fs;
use std::path::Path as P;

use ootrr_core::byml::{Byml, Node};
use ootrr_core::difficulty::drops as diff_drops;
use ootrr_core::error::Res;
use ootrr_core::json::{self, Json};
use ootrr_core::pot_slice::pickup::PICKUPS;
use ootrr_core::sarc::{self, Entry as SarcEntry};
use ootrr_core::slice::data::{ITEMS_JSON, VANILLA_JSON};

use crate::diff::{KINDS, hash_of};
use crate::editor::CATALOG_FILES;
use crate::files::Files;
use crate::library::Library;
use crate::maps::Def;
use crate::names::Names;

const SHARED_PACK: &str = "Pack/ResidentCommon.pack.zs";
const RUPEE_TYPE: u32 = 995674644;
const MAGIC_TYPE: u32 = 832898412;

const EMBEDDED_CATS: [(&str, &str); 5] = [
    ("locations.json", include_str!("../../data/locations.json")),
    ("pots_catalog.json", include_str!("../../data/pots_catalog.json")),
    ("pots_remake.json", include_str!("../../data/pots_remake.json")),
    ("free_remake.json", include_str!("../../data/free_remake.json")),
    ("rocks_catalog.json", include_str!("../../data/rocks_catalog.json")),
];

pub struct ItemLookup {
    pub actor_to_items: BM<String, Vec<String>>,
    pub item_to_actors: BM<String, Vec<String>>,
    pub all_items: BS<String>,
}

impl ItemLookup {
    pub fn load(data_dir: Option<&P>) -> ItemLookup {
        let mut actor_to_items: BM<String, Vec<String>> = BM::new();
        let mut item_to_actors: BM<String, Vec<String>> = BM::new();
        let mut all_items: BS<String> = BS::new();

        let mut add = |item: &str, actor: &str| {
            if !item.is_empty() {
                all_items.insert(item.to_string());
            }
            if item.is_empty() || actor.is_empty() {
                return;
            }
            let v1: &mut Vec<String> = actor_to_items.entry(actor.to_string()).or_default();
            if !v1.iter().any(|x| x == item) {
                v1.push(item.to_string());
            }
            let v2: &mut Vec<String> = item_to_actors.entry(item.to_string()).or_default();
            if !v2.iter().any(|x| x == actor) {
                v2.push(actor.to_string());
            }
        };

        let items_text: String = data_dir
            .map(|d| d.join("items.json"))
            .filter(|p| p.is_file())
            .and_then(|p| fs::read_to_string(p).ok())
            .unwrap_or_else(|| ITEMS_JSON.to_string());

        if let Ok(doc) = json::parse(&items_text) {
            for it in doc.get("items").and_then(Json::as_arr).unwrap_or(&[]) {
                let name: &str = it.get("name").and_then(Json::as_str).unwrap_or("");
                if name.is_empty() {
                    continue;
                }
                add(name, "");
                if let Some(a) = it.get("actor").and_then(Json::as_str) {
                    add(name, a);
                }
                for w in it.get("world").and_then(Json::as_arr).unwrap_or(&[]) {
                    if let Some(a) = w.as_str() {
                        add(name, a);
                    }
                }
                for t in it.get("tiers").and_then(Json::as_arr).unwrap_or(&[]) {
                    if let Some(a) = t.as_str() {
                        add(name, a);
                    }
                }
            }
        }

        for (name, actor) in PICKUPS {
            add(name, actor);
        }
        add("Gold Skulltula Token", "Enemy_Skulltula_Gold");
        add("Milk", "Animal_Cow");
        add("Milk", "Animal_Cow_LinkHouse");
        add("Business Scrub Seed", "Item_ScrubBusinessSeed");

        ItemLookup { actor_to_items, item_to_actors, all_items }
    }

    pub fn names_for_actor(&self, actor: &str) -> Vec<String> {
        if let Some(v) = self.actor_to_items.get(actor) {
            return v.clone();
        }
        if actor.starts_with("Animal_Cow") {
            return vec!["Milk".to_string()];
        }
        Vec::new()
    }

    pub fn actors_for_item(&self, item: &str) -> Vec<String> {
        self.item_to_actors.get(item).cloned().unwrap_or_default()
    }

    pub fn matches(&self, actor: &str, vanilla: &str) -> bool {
        if actor.is_empty() || vanilla.is_empty() {
            return false;
        }
        if actor.eq_ignore_ascii_case(vanilla) {
            return true;
        }
        if self.names_for_actor(actor).iter().any(|n| n.eq_ignore_ascii_case(vanilla)) {
            return true;
        }
        if self.actors_for_item(vanilla).iter().any(|a| a.eq_ignore_ascii_case(actor)) {
            return true;
        }
        if let Some((base, _)) = vanilla.split_once(" (")
            && matches!(base, "Small Key" | "Boss Key" | "Map" | "Compass")
            && self.actors_for_item(base).iter().any(|a| a.eq_ignore_ascii_case(actor))
        {
            return true;
        }
        false
    }

    pub fn choices_json(&self, extra_vanilla: &BM<String, String>) -> Vec<Json> {
        let mut names: BS<String> = self.all_items.clone();
        for v in extra_vanilla.values() {
            if !v.is_empty() {
                names.insert(v.clone());
            }
        }
        names
            .into_iter()
            .map(|n| {
                let actors: Vec<String> = self.actors_for_item(&n);
                Json::obj()
                    .with("name", n.as_str().into())
                    .with("actors", Json::strs(actors.iter().map(String::as_str)))
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TableDrop {
    Single(String),
    Multi(Vec<String>),
    Empty,
    Unknown,
}

fn type_to_actor(t: u32) -> Option<&'static str> {
    match t {
        diff_drops::HEART => Some("Obj_Heart"),
        diff_drops::BOMB => Some("Obj_Bomb"),
        diff_drops::ARROWS => Some("Obj_ArrowBundle_Medium"),
        diff_drops::SHOTS => Some("Obj_DekuSeed"),
        diff_drops::NUT => Some("Obj_DekuNut"),
        diff_drops::STICK => Some("Obj_DekuStick"),
        diff_drops::CHUS => Some("Obj_Bombchu"),
        RUPEE_TYPE => Some("Obj_Rupee_Green"),
        MAGIC_TYPE => Some("Obj_MagicJar_Small"),
        _ => None,
    }
}

fn parse_drop_subtable(raw: &[u8]) -> TableDrop {
    let Ok(y) = Byml::view(raw) else {
        return TableDrop::Unknown;
    };
    let Some(items) = y.get("Items").and_then(Node::as_arr) else {
        return TableDrop::Unknown;
    };
    if items.is_empty() {
        return TableDrop::Empty;
    }
    let mut drops: BS<String> = BS::new();
    let mut has_dynamic: bool = false;
    let mut total_prob: i32 = 0;
    for it in items {
        let prob: i32 = match it.get("DropProbability") {
            Some(Node::I32(v)) => *v,
            Some(Node::U32(v)) => *v as i32,
            Some(Node::F32(v)) => *v as i32,
            _ => 100,
        };
        if prob <= 0 {
            continue;
        }
        total_prob += prob;
        let actor_raw: &str = it.get("DropActorName").and_then(Node::as_str).unwrap_or("");
        let actor: &str = actor_raw.rsplit('/').next().unwrap_or("").split('.').next().unwrap_or("");
        if !actor.is_empty() {
            drops.insert(actor.to_string());
            continue;
        }
        let t: u32 = match it.get("Type") {
            Some(Node::U32(v)) => *v,
            Some(Node::I32(v)) => *v as u32,
            _ => 0,
        };
        if t == diff_drops::NEEDED {
            has_dynamic = true;
        } else if let Some(a) = type_to_actor(t) {
            drops.insert(a.to_string());
        } else {
            has_dynamic = true;
        }
    }
    if has_dynamic {
        let mut all: Vec<String> = drops.into_iter().collect();
        all.push("(dynamic/depleted)".into());
        return TableDrop::Multi(all);
    }
    if total_prob < 100 && !drops.is_empty() {
        let mut all: Vec<String> = drops.into_iter().collect();
        all.push("(nothing)".into());
        return TableDrop::Multi(all);
    }
    let mut it: std::collections::btree_set::IntoIter<String> = drops.into_iter();
    match (it.next(), it.next()) {
        (None, _) => TableDrop::Empty,
        (Some(first), None) => TableDrop::Single(first),
        (Some(first), Some(second)) => {
            let mut all: Vec<String> = vec![first, second];
            all.extend(it);
            TableDrop::Multi(all)
        }
    }
}

pub struct TableCache {
    shared: Option<Vec<SarcEntry>>,
    foliage: Option<Vec<SarcEntry>>,
    packs: HM<String, Option<Vec<SarcEntry>>>,
    resolved: HM<(String, String), TableDrop>,
}

impl TableCache {
    pub fn new() -> Self {
        TableCache {
            shared: None,
            foliage: None,
            packs: HM::new(),
            resolved: HM::new(),
        }
    }

    fn load_pack(fs: &mut Files, path: &str) -> Option<Vec<SarcEntry>> {
        let bytes: Vec<u8> = fs.read_zs(path).ok()?;
        sarc::parse(&bytes).ok()
    }

    pub fn resolve(&mut self, fs: &mut Files, gyaml: &str, table: &str) -> TableDrop {
        if table.is_empty() || table == "None" {
            return TableDrop::Empty;
        }
        let key: (String, String) = (gyaml.to_string(), table.to_string());
        if let Some(hit) = self.resolved.get(&key) {
            return hit.clone();
        }
        let rel: String = format!("{}{table}{}", diff_drops::DIR, diff_drops::TABLE_EXT);
        let mut found: Option<TableDrop> = None;

        if !gyaml.is_empty() {
            let p_path: String = format!("Pack/Actor/{gyaml}.pack.zs");
            let pack: &mut Option<Vec<SarcEntry>> = self.packs.entry(gyaml.to_string()).or_insert_with(|| Self::load_pack(fs, &p_path));
            if let Some(entries) = pack.as_deref()
                && let Some(e) = sarc::get(entries, &rel)
            {
                found = Some(parse_drop_subtable(&e.data));
            }
        }
        if found.is_none() {
            if self.shared.is_none() {
                self.shared = Self::load_pack(fs, SHARED_PACK);
            }
            if let Some(entries) = self.shared.as_deref()
                && let Some(e) = sarc::get(entries, &rel)
            {
                found = Some(parse_drop_subtable(&e.data));
            }
        }
        if found.is_none() {
            if self.foliage.is_none() {
                self.foliage = Self::load_pack(fs, diff_drops::FOLIAGE);
            }
            if let Some(entries) = self.foliage.as_deref()
                && let Some(e) = sarc::get(entries, &rel)
            {
                found = Some(parse_drop_subtable(&e.data));
            }
        }
        let res: TableDrop = found.unwrap_or(TableDrop::Unknown);
        self.resolved.insert(key, res.clone());
        res
    }
}

pub fn load_vanilla_map(data_dir: Option<&P>) -> BM<String, String> {
    let text: String = data_dir
        .map(|d| d.join("logic").join("vanilla.json"))
        .filter(|p| p.is_file())
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_else(|| VANILLA_JSON.to_string());
    let mut out: BM<String, String> = BM::new();
    if let Ok(doc) = json::parse(&text)
        && let Some(Json::Obj(locs)) = doc.get("locations")
    {
        for (k, v) in locs {
            if let Some(s) = v.as_str() {
                out.insert(k.clone(), s.to_string());
            }
        }
    }
    out
}

#[derive(Clone)]
struct PlacedDrop {
    map: String,
    file: String,
    hash: String,
    gyaml: String,
    drop_actor: String,
    drop_table: String,
    drop_sub: String,
}

fn resolve_actor_drop(
    fs: &mut Files,
    cache: &mut TableCache,
    p: &PlacedDrop,
    via_actor: bool,
) -> (Option<String>, &'static str, Vec<String>) {
    if !p.drop_actor.is_empty() {
        return (Some(p.drop_actor.clone()), "Drop__DropActor", vec![p.drop_actor.clone()]);
    }
    if via_actor && !p.gyaml.is_empty() {
        return (Some(p.gyaml.clone()), "actor", vec![p.gyaml.clone()]);
    }
    if !p.drop_table.is_empty() && p.drop_table != "None" {
        match cache.resolve(fs, &p.gyaml, &p.drop_table) {
            TableDrop::Single(a) => return (Some(a.clone()), "Drop__DropTable", vec![a]),
            TableDrop::Multi(list) => return (None, "Drop__DropTable (multi)", list),
            TableDrop::Empty => return (None, "Drop__DropTable (empty)", Vec::new()),
            TableDrop::Unknown => return (None, "Drop__DropTable (unreadable)", Vec::new()),
        }
    }
    if !p.drop_sub.is_empty() {
        return (Some(p.drop_sub.clone()), "Drop__DropActor_Substitute", vec![p.drop_sub.clone()]);
    }
    (None, "none", Vec::new())
}

fn is_via_actor(gyaml: &str) -> bool {
    gyaml.starts_with("Obj_Heart")
        || gyaml.starts_with("Obj_Rupee")
        || gyaml.starts_with("Enemy_Skulltula_Gold")
        || gyaml.starts_with("Animal_Cow")
        || gyaml.starts_with("Item_")
}

pub fn drop_info(
    fs: &mut Files,
    cache: &mut TableCache,
    lookup: &ItemLookup,
    gyaml: &str,
    drop_actor: &str,
    drop_table: &str,
    drop_sub: &str,
) -> Json {
    let p: PlacedDrop = PlacedDrop {
        map: String::new(),
        file: String::new(),
        hash: String::new(),
        gyaml: gyaml.to_string(),
        drop_actor: drop_actor.to_string(),
        drop_table: drop_table.to_string(),
        drop_sub: drop_sub.to_string(),
    };
    let via_actor: bool = is_via_actor(gyaml);
    let (single_actor, source, possible): (Option<String>, &'static str, Vec<String>) = resolve_actor_drop(fs, cache, &p, via_actor);
    let resolved_names: Vec<String> = single_actor.as_deref().map(|a| lookup.names_for_actor(a)).unwrap_or_default();
    Json::obj()
        .with("single_drop", single_actor.is_some().into())
        .with("base_drop_actor", single_actor.as_deref().unwrap_or("").into())
        .with("base_drop_names", Json::strs(resolved_names.iter().map(String::as_str)))
        .with("drop_source", source.into())
        .with("drop_table", drop_table.into())
        .with("possible_drops", Json::strs(possible.iter().map(String::as_str)))
}

pub fn actor_drop(lib: &mut Library, names: &Names, data_dir: Option<&P>, map_name: &str, hash: &str) -> Res<Json> {
    let def: Def = lib.def(map_name)?;
    let lookup: ItemLookup = ItemLookup::load(data_dir);
    let vanilla_map: BM<String, String> = load_vanilla_map(data_dir);
    let mut cache: TableCache = TableCache::new();

    let mut found: Option<PlacedDrop> = None;
    for kind in KINDS {
        let rel: String = def.banc_rel(kind);
        let Ok(doc) = lib.fs.view(&rel) else { continue };
        for a in doc.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
            if hash_of(a).map(|h| h.to_string()).as_deref() != Some(hash) {
                continue;
            }
            let dynm: Option<&Node> = a.get("Dynamic");
            let dtext = |k: &str| dynm.and_then(|d| d.get(k)).and_then(Node::as_str).unwrap_or("").to_string();
            found = Some(PlacedDrop {
                map: def.base.clone(),
                file: rel.clone(),
                hash: hash.to_string(),
                gyaml: a.get("Gyaml").and_then(Node::as_str).unwrap_or("").to_string(),
                drop_actor: dtext("Drop__DropActor"),
                drop_table: dtext("Drop__DropTable"),
                drop_sub: dtext("Drop__DropActor_Substitute"),
            });
            break;
        }
        if found.is_some() {
            break;
        }
    }

    let Some(p) = found else {
        return Ok(Json::obj().with("found", false.into()));
    };

    let via_actor: bool = is_via_actor(&p.gyaml);
    let (single_actor, source, possible): (Option<String>, &'static str, Vec<String>) = resolve_actor_drop(&mut lib.fs, &mut cache, &p, via_actor);
    let resolved_names: Vec<String> = single_actor.as_deref().map(|a| lookup.names_for_actor(a)).unwrap_or_default();

    let mut loc_vanillas: Vec<Json> = Vec::new();
    let mut seen_names: BS<String> = BS::new();
    for &i in names.of_hash(hash) {
        let e: &crate::names::Entry = &names.entries[i];
        if e.unmatched {
            continue;
        }
        let lab: &str = e.label(&names.logic);
        let name: &str = if !lab.is_empty() { lab } else { &e.name };
        if name.is_empty() || !seen_names.insert(name.to_string()) {
            continue;
        }
        let v_json: &str = vanilla_map.get(name).map(String::as_str).unwrap_or("");
        let matches: bool = single_actor.as_deref().is_some_and(|a| lookup.matches(a, v_json));
        loc_vanillas.push(
            Json::obj()
                .with("name", name.into())
                .with("vanilla_json", v_json.into())
                .with("catalog_vanilla", e.vanilla.as_str().into())
                .with("matches", matches.into()),
        );
    }

    Ok(Json::obj()
        .with("found", true.into())
        .with("map", p.map.as_str().into())
        .with("file", p.file.as_str().into())
        .with("hash", p.hash.as_str().into())
        .with("gyaml", p.gyaml.as_str().into())
        .with("single_drop", single_actor.is_some().into())
        .with("base_drop_actor", single_actor.as_deref().unwrap_or("").into())
        .with("base_drop_names", Json::strs(resolved_names.iter().map(String::as_str)))
        .with("drop_source", source.into())
        .with("drop_table", p.drop_table.as_str().into())
        .with("possible_drops", Json::strs(possible.iter().map(String::as_str)))
        .with("locations", Json::Arr(loc_vanillas)))
}

pub fn audit(lib: &mut Library, names: &Names, data_dir: Option<&P>) -> Res<Json> {
    let lookup: ItemLookup = ItemLookup::load(data_dir);
    let vanilla_map: BM<String, String> = load_vanilla_map(data_dir);
    let mut cache: TableCache = TableCache::new();

    let defs: Vec<Def> = lib.defs.iter().filter(|d| !d.variant).cloned().collect();
    let mut by_hash: HM<String, Vec<PlacedDrop>> = HM::new();
    let mut unread: Vec<String> = Vec::new();
    for d in &defs {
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
                let Some(h) = hash_of(a) else { continue };
                let dynm: Option<&Node> = a.get("Dynamic");
                let dtext = |k: &str| dynm.and_then(|d| d.get(k)).and_then(Node::as_str).unwrap_or("").to_string();
                let hs: String = h.to_string();
                by_hash.entry(hs.clone()).or_default().push(PlacedDrop {
                    map: d.base.clone(),
                    file: rel.clone(),
                    hash: hs,
                    gyaml: a.get("Gyaml").and_then(Node::as_str).unwrap_or("").to_string(),
                    drop_actor: dtext("Drop__DropActor"),
                    drop_table: dtext("Drop__DropTable"),
                    drop_sub: dtext("Drop__DropActor_Substitute"),
                });
            }
        }
    }

    let mut mismatches: Vec<Json> = Vec::new();
    let mut catalog_locations: Vec<Json> = Vec::new();
    let mut matched_names: BS<String> = BS::new();
    let mut catalog_names_all: BS<String> = BS::new();

    let pots_text: String = data_dir
        .map(|d| d.join("pots_catalog.json"))
        .filter(|p| p.is_file())
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_else(|| EMBEDDED_CATS[1].1.to_string());
    let mut pots_override: BS<String> = BS::new();
    let mut pots_retire: BS<String> = BS::new();
    if let Ok(pdoc) = json::parse(&pots_text) {
        for loc in pdoc.get("locations").and_then(Json::as_arr).unwrap_or(&[]) {
            if let Some(n) = loc.get("name").and_then(Json::as_str) {
                pots_override.insert(n.to_string());
            }
        }
        for r in pdoc.get("retire").and_then(Json::as_arr).unwrap_or(&[]) {
            if let Some(n) = r.as_str() {
                pots_override.insert(n.to_string());
                pots_retire.insert(n.to_string());
            }
        }
    }

    for fname in CATALOG_FILES {
        let text: String = match data_dir.map(|d| d.join(fname)).filter(|p| p.is_file()) {
            Some(p) => fs::read_to_string(&p)?,
            None => EMBEDDED_CATS.iter().find(|(n, _)| *n == fname).map(|(_, s)| (*s).to_string()).unwrap_or_default(),
        };
        let Ok(doc) = json::parse(&text) else { continue };
        let rocks_retire: BS<String> = if fname == "rocks_catalog.json" {
            doc.get("retire")
                .and_then(Json::as_arr)
                .unwrap_or(&[])
                .iter()
                .filter_map(Json::as_str)
                .map(str::to_string)
                .collect()
        } else {
            BS::new()
        };

        for (idx, loc) in doc.get("locations").and_then(Json::as_arr).unwrap_or(&[]).iter().enumerate() {
            let s = |k: &str| loc.get(k).and_then(Json::as_str).unwrap_or("");
            let name: &str = s("name");
            if name.is_empty() {
                continue;
            }
            let kind: &str = s("kind");
            if fname == "locations.json"
                && ootrr_core::pot_slice::data::Kind::of(kind).is_some()
                && pots_override.contains(name)
            {
                continue;
            }
            let is_retired: bool = match fname {
                "rocks_catalog.json" => rocks_retire.contains(name),
                "locations.json" if ootrr_core::pot_slice::data::Kind::of(kind).is_some() => pots_retire.contains(name),
                _ => false,
            };
            let area: &str = s("area");
            let folder: &str = s("folder");
            let cat_vanilla: &str = s("vanilla");
            let cat_item: &str = s("item");
            let via_actor: bool = s("via") == "actor";

            let hashes: Vec<String> = loc
                .get("refs")
                .and_then(Json::as_arr)
                .unwrap_or(&[])
                .iter()
                .filter_map(|r| r.get("hash").and_then(Json::as_str))
                .map(str::to_string)
                .collect();

            catalog_names_all.insert(name.to_string());
            let mut placed_list: Vec<&PlacedDrop> = Vec::new();
            for h in &hashes {
                if let Some(list) = by_hash.get(h) {
                    placed_list.extend(list.iter());
                }
            }
            if !placed_list.is_empty() && !is_retired {
                matched_names.insert(name.to_string());
            }

            catalog_locations.push(
                Json::obj()
                    .with("file", fname.into())
                    .with("idx", Json::Int(idx as i64))
                    .with("name", name.into())
                    .with("area", area.into())
                    .with("folder", folder.into())
                    .with("kind", kind.into())
                    .with("vanilla", cat_vanilla.into())
                    .with("item", cat_item.into())
                    .with("retired", is_retired.into())
                    .with("hashes", Json::strs(hashes.iter().map(String::as_str))),
            );

            if is_retired || placed_list.is_empty() {
                continue;
            }
            let Some(vanilla_json) = vanilla_map.get(name) else {
                continue;
            };

            let mut actor_rows: Vec<Json> = Vec::new();
            let mut has_single_mismatch: bool = false;
            let mut seen_mh: BS<(String, String)> = BS::new();
            for p in placed_list {
                if !seen_mh.insert((p.map.clone(), p.hash.clone())) {
                    continue;
                }
                let (single_opt, source, _): (Option<String>, &'static str, Vec<String>) = resolve_actor_drop(&mut lib.fs, &mut cache, p, via_actor);
                let Some(drop_actor) = single_opt else {
                    continue;
                };
                if !lookup.matches(&drop_actor, vanilla_json) {
                    has_single_mismatch = true;
                    let drop_names: Vec<String> = lookup.names_for_actor(&drop_actor);
                    actor_rows.push(
                        Json::obj()
                            .with("map", p.map.as_str().into())
                            .with("file", p.file.as_str().into())
                            .with("hash", p.hash.as_str().into())
                            .with("gyaml", p.gyaml.as_str().into())
                            .with("base_drop_actor", drop_actor.as_str().into())
                            .with("base_drop_names", Json::strs(drop_names.iter().map(String::as_str)))
                            .with("drop_source", source.into())
                            .with("drop_table", p.drop_table.as_str().into()),
                    );
                }
            }
            if has_single_mismatch {
                mismatches.push(
                    Json::obj()
                        .with("file", fname.into())
                        .with("idx", Json::Int(idx as i64))
                        .with("name", name.into())
                        .with("area", area.into())
                        .with("kind", kind.into())
                        .with("vanilla_json", vanilla_json.as_str().into())
                        .with("catalog_vanilla", cat_vanilla.into())
                        .with("catalog_item", cat_item.into())
                        .with("actors", Json::Arr(actor_rows)),
                );
            }
        }
    }

    for e in &names.entries {
        if !e.unmatched && e.file != "tracker_targets.json" && e.note != crate::names::RETIRED {
            let lab: &str = e.label(&names.logic);
            if !lab.is_empty() && (!e.hashes.is_empty() || !e.keepers.is_empty()) {
                matched_names.insert(lab.to_string());
            }
        }
    }

    let mut unmatched_vanilla: Vec<Json> = Vec::new();
    for (loc_name, v_item) in &vanilla_map {
        if matched_names.contains(loc_name) {
            continue;
        }
        let area: &str = names.logic.area(loc_name).unwrap_or("");
        let expected_actors: Vec<String> = lookup.actors_for_item(v_item);
        let reason: &str = if catalog_names_all.contains(loc_name) {
            "in catalog (no placed actor or retired)"
        } else {
            "not matched to a catalog actor"
        };
        unmatched_vanilla.push(
            Json::obj()
                .with("name", loc_name.as_str().into())
                .with("vanilla", v_item.as_str().into())
                .with("area", area.into())
                .with("expected_actors", Json::strs(expected_actors.iter().map(String::as_str)))
                .with("reason", reason.into()),
        );
    }

    Ok(Json::obj()
        .with("mismatches", Json::Arr(mismatches))
        .with("unmatched_vanilla", Json::Arr(unmatched_vanilla))
        .with("item_choices", Json::Arr(lookup.choices_json(&vanilla_map)))
        .with("catalog_locations", Json::Arr(catalog_locations))
        .with("unread", Json::strs(unread.iter().map(String::as_str))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ootrr_core::zs::compress_raw;
    use std::path::PathBuf as PB;

    struct TempDir(PB);
    impl TempDir {
        fn new(name: &str) -> Self {
            let p: PB = std::env::temp_dir().join(format!("ootrr-drops-{}-{name}", std::process::id()));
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

    fn write_banc(root: &P, area: &str, base: &str, kind: &str, actors: Vec<Node>) {
        let dir: PB = root.join("Banc").join(area);
        fs::create_dir_all(&dir).unwrap();
        let b: Byml = Byml { root: Node::Map(vec![("Actors".into(), Node::Arr(actors))]), version: 7, big: false };
        let bytes: Vec<u8> = compress_raw(&b.write().unwrap(), None).unwrap();
        fs::write(dir.join(format!("{base}_{kind}.bcett.byml.zs")), bytes).unwrap();
    }

    #[test]
    fn item_lookup_matches_actors_and_vanilla_names() {
        let lk: ItemLookup = ItemLookup::load(None);
        assert!(lk.matches("Obj_Rupee_Green", "Rupee (1)"));
        assert!(lk.matches("TBox_Rupee_Blue", "Rupees (5)"));
        assert!(!lk.matches("TBox_Rupee_Blue", "Recovery Heart"));
        assert!(lk.matches("Item_Dungeon_SmallKey", "Small Key (Forest Temple)"));
    }

    #[test]
    fn partial_probability_single_drop_is_not_deterministic() {
        let partial: Byml = Byml {
            root: Node::Map(vec![(
                "Items".into(),
                Node::Arr(vec![Node::Map(vec![
                    ("DropActorName".into(), Node::Str("Work/Actor/Obj_Heart.engine__actor__ActorParam.gyml".into())),
                    ("DropProbability".into(), Node::I32(25)),
                ])]),
            )]),
            version: 7,
            big: false,
        };
        let sure: Byml = Byml {
            root: Node::Map(vec![(
                "Items".into(),
                Node::Arr(vec![Node::Map(vec![
                    ("DropActorName".into(), Node::Str("Work/Actor/Obj_Heart.engine__actor__ActorParam.gyml".into())),
                    ("DropProbability".into(), Node::I32(100)),
                ])]),
            )]),
            version: 7,
            big: false,
        };
        assert_eq!(
            parse_drop_subtable(&partial.write().unwrap()),
            TableDrop::Multi(vec!["Obj_Heart".into(), "(nothing)".into()])
        );
        assert_eq!(parse_drop_subtable(&sure.write().unwrap()), TableDrop::Single("Obj_Heart".into()));
    }

    #[test]
    fn audit_detects_single_drop_mismatch_and_unmatched_vanilla() {
        let game: TempDir = TempDir::new("game");
        let data: TempDir = TempDir::new("data");
        fs::create_dir_all(data.0.join("logic")).unwrap();

        let pot_actor: Node = Node::Map(vec![
            ("Gyaml".into(), Node::Str("Obj_Pot_A_01".into())),
            ("Hash".into(), Node::U64(555)),
            ("Dynamic".into(), Node::Map(vec![("Drop__DropActor".into(), Node::Str("Obj_Rupee_Blue".into()))])),
        ]);
        write_banc(&game.0, "KokiriForest", "KokiriForest_Child", "Dynamic", vec![pot_actor]);
        write_banc(&game.0, "KokiriForest", "KokiriForest_Child", "Static", vec![]);

        fs::write(
            data.0.join("locations.json"),
            r#"{"format":1,"locations":[{"name":"Test Pot A","area":"Kokiri Forest","kind":"chest","vanilla":"Recovery Heart","item":"Obj_Heart","conf":"forced","folder":"KokiriForest","via":"drop","age":"child","refs":[{"hash":"555","files":["Banc/KokiriForest/KokiriForest_Child_Dynamic.bcett.byml.zs"]}],"ev":["item"]}]}"#,
        )
        .unwrap();
        fs::write(
            data.0.join("logic/vanilla.json"),
            r#"{"format":1,"locations":{"Test Pot A":"Recovery Heart","Unmatched Test Spot":"Rupees (20)"}}"#,
        )
        .unwrap();

        let mut lib: Library = Library {
            fs: crate::files::tests::folder(&game.0),
            defs: vec![Def {
                base: "KokiriForest_Child".into(),
                area: "KokiriForest".into(),
                body: "KokiriForest_Child".into(),
                tiles: BS::new(),
                variant: false,
            }],
            mods: Vec::new(),
            actors: crate::actors::Actors::default(),
        };
        let names: Names = Names::load_from(Some(&data.0)).unwrap();
        let res: Json = audit(&mut lib, &names, Some(&data.0)).unwrap();

        let mm: &[Json] = res.get("mismatches").and_then(Json::as_arr).unwrap();
        assert_eq!(mm.len(), 1);
        assert_eq!(mm[0].get("name").and_then(Json::as_str), Some("Test Pot A"));
        assert_eq!(mm[0].get("vanilla_json").and_then(Json::as_str), Some("Recovery Heart"));

        let unm: &[Json] = res.get("unmatched_vanilla").and_then(Json::as_arr).unwrap();
        assert!(unm.iter().any(|u| u.get("name").and_then(Json::as_str) == Some("Unmatched Test Spot")));
    }

    #[test]
    fn magic_type_maps_to_small_magic_jar() {
        assert_eq!(type_to_actor(MAGIC_TYPE), Some("Obj_MagicJar_Small"));
        let sub: Byml = Byml {
            root: Node::Map(vec![(
                "Items".into(),
                Node::Arr(vec![Node::Map(vec![
                    ("Type".into(), Node::U32(MAGIC_TYPE)),
                    ("DropProbability".into(), Node::I32(100)),
                ])]),
            )]),
            version: 7,
            big: false,
        };
        assert_eq!(parse_drop_subtable(&sub.write().unwrap()), TableDrop::Single("Obj_MagicJar_Small".into()));

        let Some(root): Option<std::ffi::OsString> = std::env::var_os("OOTRR_ROMFS").filter(|r| !r.is_empty()) else {
            return;
        };
        let mut fs: Files = Files::open(&PB::from(root), None).unwrap();
        let mut cache: TableCache = TableCache::new();
        let res: TableDrop = cache.resolve(&mut fs, "Obj_Pot_A_01", "DropTable_ResourceSupply_00");
        match res {
            TableDrop::Single(a) => assert_eq!(a, "Obj_MagicJar_Small"),
            TableDrop::Multi(list) => {
                assert!(list.iter().any(|x| x == "Obj_MagicJar_Small"), "got {list:?}");
                assert!(!list.iter().any(|x| x == "Obj_MagicJar_Large"), "got {list:?}");
            }
            other => panic!("unexpected DropTable_ResourceSupply_00 result: {other:?}"),
        }
    }
}
