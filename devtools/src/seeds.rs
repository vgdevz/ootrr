use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use ootrr_core::ap::build::PATCH_FILE;
use ootrr_core::ap::container;
use ootrr_core::ap::patch::Patch;
use ootrr_core::chest_size::{Ctx, at, major};
use ootrr_core::error::{Error, Res};
use ootrr_core::json::Json;
use ootrr_core::logic_items::ItemId;
use ootrr_core::race::{self, RaceFile};
use ootrr_core::search::{Search, explore};
use ootrr_core::settings::presets::{self, Preset};
use ootrr_core::settings::seed::SeedFile;
use ootrr_core::settings::{Loaded, Settings};
use ootrr_core::slice::data::{Data, SEP};
use ootrr_core::slice::generate::{Prep, prepare};
use ootrr_core::spoiler::{shown, unshown};
use ootrr_core::world::{LocId, Placement};

pub const SEED: &str = "Seed.ootrr";
pub const MAX_SEED: u64 = 16 << 20;
const ANY: &str = "map viewer";

pub struct Chosen {
    pub settings: Settings,
    pub seed: Option<String>,
    pub items: BM<String, String>,
    pub race: bool,
    pub warnings: Vec<String>,
}

pub fn plain(n: &str) -> &str {
    n.split(SEP).next().unwrap_or(n)
}

pub fn plainly(c: &Chosen) -> Res<Json> {
    let mut items: Json = Json::obj();
    for (k, v) in &c.items {
        items.put(k, v.as_str().into());
    }
    let out: Json = Json::obj().with("settings_string", c.settings.encode()?.into()).with("race", c.race.into());
    Ok(if c.race { out } else { out.with("seed", c.seed.as_deref().map(Json::from).unwrap_or(Json::Null)).with("items", items) })
}

pub fn text_of(raw: &[u8]) -> Res<String> {
    let b: Vec<u8> = if raw.starts_with(b"PK") { container::entry(raw, PATCH_FILE)? } else { raw.to_vec() };
    String::from_utf8(b).map_err(|_| Error::Format("the seed file is not text"))
}

fn of_patch(p: Patch) -> Res<Chosen> {
    let l: Loaded = Settings::decode(&p.settings)?;
    if race::reserved(&p.seed) {
        return Ok(Chosen { settings: l.settings, seed: Some(p.seed), items: BM::new(), race: true, warnings: l.warnings });
    }
    let items: BM<String, String> = p.placements.into_iter().map(|(k, v)| (k, p.foreign.get(&v).map(|f| format!("{}'s {}", f.player, f.item)).unwrap_or(v))).collect();
    Ok(Chosen { settings: l.settings, seed: Some(p.seed), items, race: false, warnings: l.warnings })
}

pub fn of_text(text: &str) -> Res<Chosen> {
    if let Ok(p) = Patch::parse(text) {
        return of_patch(p);
    }
    if race::is_race_text(text) {
        let rf: RaceFile = RaceFile::parse(text)?;
        let l: Loaded = Settings::decode(&rf.settings_string)?;
        return Ok(Chosen { settings: l.settings, seed: Some(rf.seed), items: BM::new(), race: true, warnings: l.warnings });
    }
    let sf: SeedFile = SeedFile::parse(text)?;
    let l: Loaded = sf.settings()?;
    let hidden: bool = race::is_race(&sf);
    let items: BM<String, String> = if hidden { BM::new() } else { sf.placements };
    Ok(Chosen { settings: l.settings, seed: Some(sf.seed), items, race: hidden, warnings: l.warnings })
}

pub fn chosen(j: &Json) -> Res<Chosen> {
    let text = |k: &str| j.get(k).and_then(Json::as_str).filter(|s| !s.trim().is_empty());
    if let Some(t) = text("seed_text") {
        return of_text(t);
    }
    if let Some(t) = text("settings_string") {
        let l: Loaded = Settings::decode(t.trim())?;
        let race: bool = j.get("race").and_then(Json::as_bool).unwrap_or(false);
        let seed: Option<String> = text("seed").map(str::to_string);
        let race: bool = race || seed.as_deref().is_some_and(race::reserved);
        let mut items: BM<String, String> = BM::new();
        if let (false, Some(Json::Obj(o))) = (race, j.get("items")) {
            items.extend(o.iter().filter_map(|(k, v)| Some((k.to_string(), v.as_str()?.to_string()))));
        }
        return Ok(Chosen { settings: l.settings, seed, items, race, warnings: l.warnings });
    }
    let base: Settings = Settings::default();
    let settings: Settings = match text("preset") {
        Some(id) => {
            let all: Vec<Preset> = presets::builtin()?;
            all.iter().find(|p| p.id == id).ok_or_else(|| Error::Msg(format!("no preset {id}")))?.apply(&base)?
        }
        None => base,
    };
    Ok(Chosen { settings, seed: None, items: BM::new(), race: false, warnings: Vec::new() })
}

fn homes(p: &Prep) -> BM<&str, &str> {
    p.w.locs.iter().filter_map(|l| Some((plain(&l.name), p.w.regions[l.region].dungeon.as_deref()?))).collect()
}

fn spot(d: &Data, homes: &BM<&str, &str>, k: &str) -> String {
    d.cat.by_name(plain(k)).map(at).or_else(|| homes.get(plain(k)).map(|a| format!("{}|{a}", plain(k)))).unwrap_or_else(|| plain(k).to_string())
}

pub fn presets_json() -> Res<Json> {
    Ok(Json::Arr(presets::builtin()?.iter().map(|p| Json::obj().with("id", p.id.as_str().into()).with("name", p.name.as_str().into()).with("tip", p.tip.as_str().into())).collect()))
}

pub fn of_folder(romfs: &P) -> Option<String> {
    let top: &P = romfs.parent()?;
    let at: PB = top.join(SEED);
    if let Some(t) = small(&at) {
        return Some(t);
    }
    let mut found: Vec<PB> = fs::read_dir(top).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ootrr"))).collect();
    found.sort();
    small(found.first()?)
}

pub fn of_mod(romfs: &P) -> Res<Json> {
    let j: Json = match of_folder(romfs) {
        Some(t) => plainly(&of_text(&t)?)?,
        None => Json::Null,
    };
    Ok(Json::obj().with("seed", j))
}

fn small(p: &P) -> Option<String> {
    if fs::metadata(p).ok()?.len() > MAX_SEED {
        return None;
    }
    fs::read_to_string(p).ok()
}

impl Chosen {
    fn prep(&self, d: &Data) -> Res<Prep> {
        prepare(d, &self.settings, self.seed.as_deref().unwrap_or(ANY), &[])
    }

    pub fn json(&self, d: &Data) -> Res<Json> {
        let p: Prep = self.prep(d)?;
        let free: BS<&str> = p.pk.free.iter().map(|l| plain(&p.w.locs[*l].name)).collect();
        let mut items: Json = Json::obj();
        for (k, v) in &self.items {
            items.put(plain(k), shown(v).into());
        }
        let mut pool: BM<&str, u32> = BM::new();
        for i in p.pk.free.iter().filter_map(|l| p.base.get(*l)) {
            *pool.entry(shown(&p.w.items.names[i])).or_default() += 1;
        }
        let pool: Vec<Json> = pool.iter().map(|(k, n)| Json::Arr(vec![(*k).into(), Json::Int(*n as i64)])).collect();
        let ctx: Ctx = Ctx { chus: p.p.chus, owned: p.p.start.owned.clone() };
        let homes: BM<&str, &str> = homes(&p);
        let big = |k: &str, v: &str| d.item(unshown(v)).or_else(|| d.item(v)).is_some_and(|i| major(i, &spot(d, &homes, k), &ctx));
        let majors: BS<&str> = self.items.iter().filter(|(k, v)| big(k, v)).map(|(k, _)| plain(k)).collect();
        Ok(Json::obj()
            .with("settings_string", self.settings.encode()?.into())
            .with("major", Json::strs(majors))
            .with("seed", self.seed.as_deref().map(Json::from).unwrap_or(Json::Null))
            .with("race", self.race.into())
            .with("checks", Json::strs(free))
            .with("items", items)
            .with("pool", Json::Arr(pool))
            .with("warnings", Json::strs(self.warnings.iter().map(String::as_str))))
    }

    pub fn deps(&self, d: &Data, w: &crate::words::Words, node_ref: &str) -> Res<Json> {
        if self.race {
            return Err(Error::Msg(crate::deps::RACE.to_string()));
        }
        let p: Prep = self.prep(d)?;
        Ok(crate::deps::json(&crate::deps::expand(&p, w, self, node_ref)?))
    }

    pub fn reach(&self, d: &Data, names: &[&str], found: &[&str]) -> Res<Json> {
        let p: Prep = self.prep(d)?;
        let mut place: Placement = Placement { item: p.base.item.clone() };
        let mut have: Vec<ItemId> = Vec::new();
        for n in names {
            let i: ItemId = p.w.item(unshown(n)).or_else(|| p.w.item(n)).ok_or_else(|| Error::Msg(format!("no item {n}")))?;
            have.push(i);
        }
        if self.race && !found.is_empty() {
            return Err(Error::Msg("a race seed's items are not shown, so what was found can't be counted: choose the items instead".to_string()));
        }
        let found: BS<&str> = found.iter().copied().collect();
        for l in &p.pk.free {
            let n: &str = plain(&p.w.locs[*l].name);
            if found.contains(n) {
                let placed: Option<ItemId> = self.items.get(n).and_then(|i| p.w.item(i));
                have.extend(placed.or_else(|| p.base.get(*l).filter(|_| self.items.is_empty())));
            }
            place.item[*l] = None;
        }
        let s: Search = explore(&p.w, &place, &have);
        let mut can: BS<&str> = BS::new();
        let mut not: BS<&str> = BS::new();
        for l in 0..p.w.locs.len() {
            let l: LocId = l;
            if p.w.locs[l].event.is_some() {
                continue;
            }
            let n: &str = plain(&p.w.locs[l].name);
            if s.loc_access(l) {
                can.insert(n);
            } else {
                not.insert(n);
            }
        }
        not.retain(|n| !can.contains(n));
        Ok(Json::obj().with("reached", Json::strs(can)).with("not", Json::Int(not.len() as i64)).with("items", Json::Int(have.len() as i64)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_apootrr_race_seed_gives_no_items() {
        let p = |seed: &str| Patch {
            app: String::new(),
            preset: String::new(),
            settings: Settings::default().encode().unwrap(),
            seed: seed.to_string(),
            seed_name: String::new(),
            slot: String::new(),
            seed_key: String::new(),
            placements: BM::from([("KF Midos Top Left Chest".to_string(), "Bombs (5)".to_string())]),
            foreign: BM::new(),
            remote: Vec::new(),
            start: Vec::new(),
            extra: Vec::new(),
            location_ids: BM::new(),
        };
        assert_eq!(of_patch(p("plain")).unwrap().items.len(), 1);
        let c: Chosen = of_patch(p("race:1")).unwrap();
        assert!(c.race && c.items.is_empty());
    }

    #[test]
    fn a_seed_file_past_the_size_is_not_read() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-size-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let p: PB = d.join(SEED);
        fs::write(&p, "x").unwrap();
        assert_eq!(small(&p).as_deref(), Some("x"));
        fs::File::options().write(true).open(&p).unwrap().set_len(MAX_SEED + 1).unwrap();
        assert!(small(&p).is_none());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_race_seed_never_gives_its_items() {
        let s: String = Settings::default().encode().unwrap();
        let mut items: Json = Json::obj();
        items.put("KF Midos Top Left Chest", "Bombs (5)".into());
        let ask = |race: bool| Json::obj().with("settings_string", s.as_str().into()).with("seed", "x".into()).with("race", race.into()).with("items", items.clone());
        assert_eq!(chosen(&ask(false)).unwrap().items.len(), 1);
        assert!(chosen(&ask(true)).unwrap().items.is_empty());
        let mut c: Chosen = chosen(&ask(false)).unwrap();
        assert!(plainly(&c).unwrap().get("items").is_some());
        c.race = true;
        let j: Json = plainly(&c).unwrap();
        assert!(j.get("items").is_none() && j.get("seed").is_none());
    }
    use ootrr_core::json::parse;

    fn pick(t: &str) -> Chosen {
        chosen(&parse(t).unwrap()).unwrap()
    }

    fn names(j: &Json, k: &str) -> Vec<String> {
        j.get(k).and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).map(str::to_string).collect()
    }

    #[test]
    fn settings_decide_what_is_a_check() {
        let d: Data = Data::load().unwrap();
        let mut s: Settings = Settings::default();
        s.set("shuffle_skulltulas", ootrr_core::settings::Value::s("all")).unwrap();
        let on: Chosen = pick(&format!("{{\"settings_string\":\"{}\"}}", s.finish().unwrap().encode().unwrap()));
        let off: Vec<String> = names(&pick("{}").json(&d).unwrap(), "checks");
        let on: Vec<String> = names(&on.json(&d).unwrap(), "checks");
        let gold = |v: &[String]| v.iter().filter(|n| n.contains(" GS ")).count();
        assert_eq!(gold(&off), 0);
        assert!(gold(&on) > 50, "{}", gold(&on));
    }

    #[test]
    fn items_open_checks() {
        let d: Data = Data::load().unwrap();
        let c: Chosen = pick("{}");
        let none: Vec<String> = names(&c.reach(&d, &[], &[]).unwrap(), "reached");
        let pool: Json = c.json(&d).unwrap();
        let all: Vec<String> = pool.get("pool").and_then(Json::as_arr).unwrap().iter().flat_map(|p| vec![p.as_arr().unwrap()[0].as_str().unwrap().to_string(); p.as_arr().unwrap()[1].as_i64().unwrap() as usize]).collect();
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        let every: Vec<String> = names(&c.reach(&d, &all, &[]).unwrap(), "reached");
        assert!(!none.is_empty());
        assert!(none.len() + 100 < every.len());
        assert!(none.iter().all(|n| every.contains(n)));
        assert!(c.reach(&d, &["no such item"], &[]).is_err());
    }

    #[test]
    fn a_pot_in_its_own_dungeon_holds_no_major_key() {
        let d: Data = Data::load().unwrap();
        let key: &str = "Small Key (Ganons Castle)";
        let pot: &str = "Shadow Temple Whispering Walls Front Pot 1";
        let mut s: Settings = Settings::default();
        s.set("shuffle_pots", ootrr_core::settings::Value::s("all")).unwrap();
        let mut c: Chosen = pick(&format!("{{\"settings_string\":\"{}\"}}", s.finish().unwrap().encode().unwrap()));
        c.items = BM::from([("Ganons Castle Forest Trial Pot 1".to_string(), key.to_string()), ("GC Medigoron Pot".to_string(), key.to_string())]);
        assert_eq!(names(&c.json(&d).unwrap(), "major"), ["GC Medigoron Pot"]);
        let p: Prep = c.prep(&d).unwrap();
        let h: BM<&str, &str> = homes(&p);
        assert_eq!(spot(&d, &h, pot), format!("{pot}|Shadow Temple"));
        assert_eq!(spot(&d, &h, "GC Medigoron Pot"), "GC Medigoron Pot");
    }

    #[test]
    fn a_mod_folder_s_race_seed_is_told_without_its_items() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-mod-seed-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("romfs")).unwrap();
        let data: Data = Data::load().unwrap();
        let mut sf: SeedFile = SeedFile::new("s", &Settings::default(), &data.scan.game, BM::from([("KF Midos Top Left Chest".to_string(), "Progressive Bow".to_string())])).unwrap();
        let of = |t: &str| {
            fs::write(d.join(SEED), t).unwrap();
            of_mod(&d.join("romfs"))
        };
        assert!(of(&sf.to_text()).unwrap().get("seed").and_then(|s| s.get("items")).is_some());
        sf.seed = race::rolled("s");
        let j: Json = of(&sf.to_text()).unwrap();
        let s: &Json = j.get("seed").unwrap();
        assert_eq!(s.get("race").and_then(Json::as_bool), Some(true));
        assert!(s.get("items").is_none() && s.get("seed").is_none());
        assert!(of("not a seed").is_err());
        fs::remove_file(d.join(SEED)).unwrap();
        assert!(matches!(of_mod(&d.join("romfs")).unwrap().get("seed"), Some(Json::Null)));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_seed_s_items_are_told_and_a_race_s_are_not() {
        let d: Data = Data::load().unwrap();
        let mut sf: SeedFile = SeedFile::new("s", &Settings::default(), &d.scan.game, BM::from([("KF Midos Top Left Chest".to_string(), "Progressive Bow".to_string())])).unwrap();
        let c: Chosen = of_text(&sf.to_text()).unwrap();
        assert_eq!(c.json(&d).unwrap().get("items").unwrap().get("KF Midos Top Left Chest").and_then(Json::as_str), Some(shown("Progressive Bow")));
        assert_eq!(names(&c.json(&d).unwrap(), "major"), ["KF Midos Top Left Chest"]);
        sf.placements.insert("KF Midos Top Right Chest".to_string(), "Bombs (5)".to_string());
        assert_eq!(names(&of_text(&sf.to_text()).unwrap().json(&d).unwrap(), "major"), ["KF Midos Top Left Chest"]);
        sf.seed = race::rolled("s");
        assert!(names(&of_text(&sf.to_text()).unwrap().json(&d).unwrap(), "major").is_empty());
        let c: Chosen = of_text(&sf.to_text()).unwrap();
        assert!(c.race && c.items.is_empty());
        assert!(c.reach(&d, &[], &["KF Midos Top Left Chest"]).is_err());
    }
}
