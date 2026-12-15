use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use ootrr_core::error::{Error, Res};
use ootrr_core::flow_extra::potion;
use ootrr_core::json::Json;
use ootrr_core::logic_items::escape;
use ootrr_core::logic_json::{Json as Lj, parse};
use ootrr_core::logic_val::Settings;
use ootrr_core::pot_slice::data::Kind;
use ootrr_core::pot_slice::rocks;
use ootrr_core::rule_ast::parse_rule;
use ootrr_core::settings::schema;
use ootrr_core::slice::world_files;
use ootrr_core::spots::overrides;

use crate::age;
use crate::told;
use crate::words::{Helper, Words, one_line};

const SHIMS: &str = include_str!("../../data/logic/shims.json");
const HELPERS: &str = include_str!("../../data/logic/LogicHelpers.json");
const SETTINGS: &str = include_str!("../../data/logic/settings.json");
const ITEMS: &str = include_str!("../../data/items.json");
const SKULLS: &str = include_str!("../../data/skull_names.json");
const POTS: &str = include_str!("../../data/pots_remake.json");
const FREE: &str = include_str!("../../data/free_remake.json");
const FILES: &str = include_str!("../../randomizer/core/src/slice/world_files.rs");
const LAYERS: [(&str, &str, &str, &str); 3] = [
    ("rocks_catalog.json", rocks::CATALOG_JSON, "Rocks or grass shuffled (Small Rocks or Grass is not off)", "settings shuffle_rocks, shuffle_grass"),
    ("pots_remake.json", POTS, "Pots or crates shuffled (Pots or Crates is not off)", "settings shuffle_pots, shuffle_crates"),
    ("free_remake.json", FREE, "Freestanding items shuffled to Dungeons, Overworld or All", "setting shuffle_freestanding_items"),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub area: String,
    pub scene: String,
    pub rule: String,
    pub src: String,
    pub when: String,
    pub note: String,
    pub layer: &'static str,
}

#[derive(Default)]
pub struct Logic {
    by_name: BM<String, Vec<Path>>,
    words: Words,
}

fn text(j: &Lj, k: &str) -> String {
    j.get(k).and_then(Lj::as_str).unwrap_or("").to_string()
}

fn rows<'a>(j: &'a Lj, k: &str) -> &'a [Lj] {
    j.get(k).and_then(Lj::as_arr).unwrap_or(&[])
}

fn obj<'a>(j: &'a Lj, k: &str) -> &'a [(String, Lj)] {
    j.get(k).and_then(Lj::as_obj).unwrap_or(&[])
}

pub fn world_names() -> Vec<&'static str> {
    FILES.lines().filter_map(|l| l.trim().strip_prefix("include_str!(\"")?.split("/data/").nth(1)?.strip_suffix("\"),")).collect()
}

pub fn words() -> Res<Words> {
    let shims: Lj = parse(SHIMS)?;
    let own: Lj = parse(HELPERS)?;
    let mut w: Words = Words { settings: Settings::from_json(&parse(SETTINGS)?)?.vars, ..Words::default() };
    for (k, v) in obj(&shims, "helpers").iter().chain(own.as_obj().unwrap_or(&[])) {
        let raw: &str = v.as_str().ok_or_else(|| Error::Msg(format!("helper {k} must be a string")))?;
        let (name, rest): (&str, &str) = k.split_once('(').unwrap_or((k, ""));
        let params: Vec<String> = rest.trim_end_matches([')', ' ']).split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect();
        w.helpers.insert(name.trim().to_string(), Helper { params, raw: raw.to_string(), body: parse_rule(raw)? });
    }
    for (k, v) in obj(&shims, "groups") {
        w.groups.insert(k.clone(), v.as_arr().unwrap_or(&[]).iter().filter_map(Lj::as_str).map(str::to_string).collect());
    }
    for i in rows(&parse(ITEMS)?, "items") {
        let n: String = text(i, "name");
        w.items.insert(escape(&n), n);
    }
    for s in &schema().settings {
        w.labels.insert(s.id.clone(), s.label.clone());
    }
    Ok(w)
}

fn rule_text(v: &Lj) -> String {
    match v {
        Lj::Str(s) => one_line(s),
        Lj::Bool(true) => "True".to_string(),
        Lj::Bool(false) => "False".to_string(),
        _ => String::new(),
    }
}

impl Logic {
    #[cfg(test)]
    pub fn load() -> Res<Logic> {
        Self::load_from(None)
    }

    pub fn load_from(dir: Option<&P>) -> Res<Logic> {
        let mut lg: Logic = Logic { by_name: BM::new(), words: words()? };
        let names: Vec<&str> = world_names();
        let texts: Vec<&str> = world_files::all();
        if names.len() != texts.len() {
            return Err(Error::Msg(format!("{} logic world files are named and {} are read", names.len(), texts.len())));
        }
        for (name, t) in names.into_iter().zip(texts) {
            let owned: Option<String> = match dir {
                Some(d) => {
                    let p: PB = d.join(name);
                    if p.is_file() { Some(fs::read_to_string(&p)?) } else { None }
                }
                None => None,
            };
            let src: &str = owned.as_deref().unwrap_or(t);
            for r in parse(src)?.as_arr().unwrap_or(&[]) {
                for (n, rule) in obj(r, "locations") {
                    let p: Path = Path { area: text(r, "region_name"), scene: text(r, "scene"), rule: rule_text(rule), src: format!("data/{name}"), layer: "world", ..Path::default() };
                    lg.add(n, p);
                }
            }
        }
        lg.skulls()?;
        lg.spots(dir)?;
        lg.overrides()?;
        Ok(lg)
    }

    fn add(&mut self, n: &str, p: Path) {
        self.by_name.entry(n.to_string()).or_default().push(p);
    }

    fn skulls(&mut self) -> Res<()> {
        for r in rows(&parse(SKULLS)?, "rules") {
            let n: String = text(r, "name");
            let Some(base) = self.by_name.get(&n).and_then(|p| p.first()).cloned() else {
                continue;
            };
            let when: String = "While Gold Skulltulas are shuffled (the setting shuffle_skulltulas is not off) this rule replaces the one before it".to_string();
            self.add(&n, Path { rule: one_line(&text(r, "rule")), src: "data/skull_names.json".to_string(), when, note: text(r, "why"), layer: "skulls", ..base });
        }
        Ok(())
    }

    fn spots(&mut self, dir: Option<&P>) -> Res<()> {
        for (file, t, when, ids) in LAYERS {
            let owned: Option<String> = match dir {
                Some(d) => {
                    let p: PB = d.join(file);
                    if p.is_file() { Some(fs::read_to_string(&p)?) } else { None }
                }
                None => None,
            };
            let d: Lj = parse(owned.as_deref().unwrap_or(t))?;
            let rock: bool = file == "rocks_catalog.json";
            let gone: Vec<&str> = if rock { rows(&d, "retire").iter().filter_map(Lj::as_str).collect() } else { Vec::new() };
            for r in rows(&d, "locations") {
                let (n, kind): (String, String) = (text(r, "name"), text(r, "kind"));
                if gone.contains(&n.as_str()) {
                    continue;
                }
                let (rule, note): (String, &str) = if rock {
                    let k: Kind = match Kind::of(&kind) {
                        Some(k @ (Kind::Rock | Kind::Grass)) => k,
                        _ => continue,
                    };
                    (rocks::rule_of(k, &text(r, "age")), "the rule is made from the kind and age of the actor (rocks.rs rule_of)")
                } else {
                    (text(r, "rule"), "")
                };
                let p: Path = Path {
                    area: text(r, "region"),
                    scene: String::new(),
                    rule: one_line(&rule),
                    src: format!("data/{file}"),
                    when: format!("A check only while: {when} ({ids})"),
                    note: note.to_string(),
                    layer: "spots",
                };
                self.add(&n, p);
            }
        }
        for n in potion::LOCS {
            let p: Path = Path {
                area: potion::REGION.to_string(),
                rule: one_line(potion::RULE),
                src: "randomizer/core/src/flow_extra/potion.rs".to_string(),
                when: format!("A check only while the setting {} is on", potion::SETTING),
                layer: "spots",
                ..Path::default()
            };
            self.add(n, p);
        }
        Ok(())
    }

    fn overrides(&mut self) -> Res<()> {
        for o in rows(&parse(overrides::JSON)?, "overrides") {
            let Some(p) = self.by_name.get_mut(&text(o, "name")).and_then(|p| p.first_mut()) else {
                continue;
            };
            let (region, rule): (String, String) = (text(o, "region"), text(o, "rule"));
            if !region.is_empty() {
                p.area = region;
                p.scene.clear();
            }
            if !rule.is_empty() {
                p.rule = one_line(&rule);
            }
            let gap: &str = if p.note.is_empty() { "" } else { " " };
            p.note.push_str(&format!("{gap}Changed by spot_overrides.json: {}", text(o, "reason")));
            p.src.push_str(" + data/logic/spot_overrides.json");
        }
        Ok(())
    }

    pub fn names(&self) -> impl Iterator<Item = &String> {
        self.by_name.keys()
    }

    pub fn area(&self, n: &str) -> Option<&str> {
        Some(&self.by_name.get(n)?.first()?.area)
    }

    pub fn only(&self, n: &str) -> Option<&'static str> {
        let p: &[Path] = self.by_name.get(n)?;
        let can = |a: &'static str| p.iter().any(|x| age::can(&self.words, &x.rule, a));
        match (can("child"), can("adult")) {
            (true, false) => Some("child"),
            (false, true) => Some("adult"),
            _ => None,
        }
    }

    pub fn told(&self, n: &str) -> BS<String> {
        self.by_name.get(n).map(Vec::as_slice).unwrap_or(&[]).iter().flat_map(|p| told::events(&self.words, &p.rule)).collect()
    }

    pub fn known<'a>(&self, names: &[&'a str]) -> Option<&'a str> {
        names.iter().copied().find(|n| !n.is_empty() && self.by_name.contains_key(*n))
    }

    pub fn paths(&self, n: &str) -> Vec<Json> {
        let mut out: Vec<Json> = Vec::new();
        for p in self.by_name.get(n).map(Vec::as_slice).unwrap_or(&[]) {
            let j: Json = Json::obj()
                .with("area", p.area.as_str().into())
                .with("scene", p.scene.as_str().into())
                .with("rule", p.rule.as_str().into())
                .with("src", p.src.as_str().into())
                .with("when", p.when.as_str().into())
                .with("note", p.note.as_str().into())
                .with("layer", p.layer.into());
            out.push(self.words.explain(&p.rule).add_to(j));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_world_file_has_its_name() {
        let n: Vec<&str> = world_names();
        assert_eq!(n.len(), world_files::all().len());
        assert_eq!(n[0], "logic/World/Overworld/Spawns and Warps.json");
        for (name, t) in n.iter().zip(world_files::all()) {
            let stem: &str = name.rsplit('/').next().unwrap().strip_suffix(".json").unwrap();
            assert!(parse(t).is_ok(), "{stem}");
        }
    }

    #[test]
    fn every_rule_of_the_logic_is_put_in_words() {
        let l: Logic = Logic::load().unwrap();
        assert!(l.names().count() > 1000);
        let mut odd: Vec<String> = Vec::new();
        for n in l.names() {
            for p in l.paths(n) {
                let u: &[Json] = p.get("unexplained").and_then(Json::as_arr).unwrap();
                assert!(u.iter().all(|x| !x.as_str().unwrap().starts_with("the rule can't")), "{n}");
                if !u.is_empty() {
                    odd.push(n.clone());
                }
            }
        }
        assert!(odd.len() < 10, "{odd:?}");
    }

    #[test]
    fn a_location_of_two_regions_has_two_paths() {
        let l: Logic = Logic::load().unwrap();
        assert!(l.names().any(|n| l.paths(n).len() > 1));
        assert_eq!(l.known(&["", "no such place", "Deku Tree Map Chest"]), Some("Deku Tree Map Chest"));
        assert_eq!(l.paths("no such place").len(), 0);
    }

    #[test]
    fn load_from_reads_override_world_file() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-need-override-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("logic/World/Overworld")).unwrap();
        fs::write(
            dir.join("logic/World/Overworld/Kokiri Forest.json"),
            "[{\"region_name\":\"Kokiri Forest\",\"scene\":\"Kokiri Forest\",\"locations\":{\"KF Custom Runtime Loc\":\"can_use(Hookshot)\"}}]\n",
        )
        .unwrap();
        let l: Logic = Logic::load_from(Some(&dir)).unwrap();
        assert_eq!(l.known(&["KF Custom Runtime Loc"]), Some("KF Custom Runtime Loc"));
        let paths: Vec<Json> = l.paths("KF Custom Runtime Loc");
        assert_eq!(paths.len(), 1);
        assert_eq!(paths[0].get("rule").and_then(Json::as_str), Some("can_use(Hookshot)"));
        let _ = fs::remove_dir_all(&dir);
    }
}
