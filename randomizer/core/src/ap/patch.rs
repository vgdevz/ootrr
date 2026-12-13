use std::collections::{BTreeMap as BM, BTreeSet as BS};

use crate::error::{Error as E, Res};
use crate::json::Json;
use crate::logic_items::ItemId;
use crate::search::{explore, Search};
use crate::settings::seed::SeedFile;
use crate::settings::Settings;
use crate::slice::data::Data;
use crate::slice::generate::{prepare, Prep};
use crate::world::{LocId, Placement, World};

use super::item::{Foreign, LABEL};
use super::mailbox::Record;

pub const FORMAT: &str = "ootrr-ap-patch";
pub const VERSION: i64 = 1;
pub const EXT: &str = "apootrr";
pub const MAX_TEXT: usize = 512;
/// The longest settings string. It holds the name of every excluded location, and there can be
/// 500 of them, so it can be far longer than a name.
pub const MAX_SETTINGS: usize = 1 << 17;
pub const MAX_ROWS: usize = 200_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Remote {
    pub key: String,
    pub item: String,
    pub player: String,
    pub location: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Patch {
    /// The app version that made the room. Empty in older patches.
    pub app: String,
    pub preset: String,
    pub settings: String,
    pub seed: String,
    pub seed_name: String,
    pub slot: String,
    pub seed_key: String,
    pub placements: BM<String, String>,
    pub foreign: BM<String, Foreign>,
    pub remote: Vec<Remote>,
    pub start: Vec<(String, String)>,
    /// Spare records, for items the server sends itself.
    pub extra: Vec<(String, String)>,
    pub location_ids: BM<String, i64>,
}

fn bad(m: &str) -> E {
    E::Msg(format!("archipelago patch: {m}"))
}

fn raw<'a>(j: &'a Json, k: &str) -> Res<&'a str> {
    j.get(k).and_then(|v| v.as_str()).ok_or_else(|| bad(&format!("{k} is missing or not text")))
}

fn text_to(j: &Json, k: &str, max: usize) -> Res<String> {
    let s: &str = raw(j, k)?;
    if s.is_empty() {
        return Err(bad(&format!("{k} is empty")));
    }
    if s.len() > max {
        return Err(bad(&format!("{k} is {} characters long, and the most is {max}", s.len())));
    }
    if s.chars().any(|c| c.is_control()) {
        return Err(bad(&format!("{k} holds control characters")));
    }
    Ok(s.to_string())
}

fn text(j: &Json, k: &str) -> Res<String> {
    text_to(j, k, MAX_TEXT)
}

/// A name from any game, which is only shown: whatever it holds, it must not stop the build.
fn shown(j: &Json, k: &str) -> Res<String> {
    let clean: String = raw(j, k)?.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let clean: &str = clean.trim();
    if clean.is_empty() {
        return Ok("?".to_string());
    }
    let mut end: usize = clean.len().min(MAX_TEXT);
    while !clean.is_char_boundary(end) {
        end -= 1;
    }
    Ok(clean[..end].to_string())
}

fn obj<'a>(j: &'a Json, k: &str) -> Res<&'a [(String, Json)]> {
    let o: &[(String, Json)] = j.get(k).and_then(|v| v.as_obj()).ok_or_else(|| bad(&format!("{k} is missing or not an object")))?;
    if o.len() > MAX_ROWS {
        return Err(bad(&format!("{k} has too many entries")));
    }
    Ok(o)
}

fn arr<'a>(j: &'a Json, k: &str) -> Res<&'a [Json]> {
    let a: &[Json] = j.get(k).and_then(|v| v.as_arr()).ok_or_else(|| bad(&format!("{k} is missing or not a list")))?;
    if a.len() > MAX_ROWS {
        return Err(bad(&format!("{k} has too many entries")));
    }
    Ok(a)
}

fn key_ok(k: &str) -> Res<()> {
    if k.len() != 12 || !k.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()) {
        return Err(bad(&format!("the key {k:?} is not 12 lowercase hex digits")));
    }
    Ok(())
}

impl Patch {
    pub fn parse(t: &str) -> Res<Patch> {
        let j: Json = crate::json::parse(t)?;
        if j.get("format").and_then(|v| v.as_str()) != Some(FORMAT) {
            return Err(bad("this is not an OOTRR Archipelago patch"));
        }
        let v: i64 = j.get("version").and_then(|v| v.as_i64()).unwrap_or(0);
        if v != VERSION {
            return Err(bad(&format!("version {v} is not supported, this build reads version {VERSION}")));
        }
        if j.get("game").and_then(|v| v.as_str()) != Some(super::export::GAME) {
            return Err(bad("the patch is for another game"));
        }
        let mut placements: BM<String, String> = BM::new();
        for (k, v) in obj(&j, "placements")? {
            let item: &str = v.as_str().ok_or_else(|| bad(&format!("the placement of {k} is not text")))?;
            if k.len() > MAX_TEXT || item.is_empty() || item.len() > MAX_TEXT || item.chars().any(|c| c.is_control()) {
                return Err(bad(&format!("the placement of {k} is not usable")));
            }
            placements.insert(k.clone(), item.to_string());
        }
        let mut foreign: BM<String, Foreign> = BM::new();
        for (k, v) in obj(&j, "foreign")? {
            let label: &str = placements.get(k).ok_or_else(|| bad(&format!("{k} holds another player's item but has no placement")))?;
            if !label.starts_with(LABEL) {
                return Err(bad(&format!("the placement of {k} does not name another player's item")));
            }
            foreign.insert(
                k.clone(),
                Foreign { label: label.to_string(), item: shown(v, "item")?, player: shown(v, "player")?, progression: v.get("progression").and_then(|x| x.as_bool()).unwrap_or(false) },
            );
        }
        for (k, v) in &placements {
            if v.starts_with(LABEL) && !foreign.contains_key(k) {
                return Err(bad(&format!("{k} names another player's item that the patch does not describe")));
            }
        }
        let mut remote: Vec<Remote> = Vec::new();
        let mut keys: BS<String> = BS::new();
        for r in arr(&j, "remote")? {
            let key: String = text(r, "key")?;
            key_ok(&key)?;
            if !keys.insert(key.clone()) {
                return Err(bad(&format!("the key {key} is used twice")));
            }
            remote.push(Remote { key, item: text(r, "item")?, player: shown(r, "player")?, location: shown(r, "location")? });
        }
        let mut start: Vec<(String, String)> = Vec::new();
        for r in arr(&j, "start")? {
            let key: String = text(r, "key")?;
            key_ok(&key)?;
            if !keys.insert(key.clone()) {
                return Err(bad(&format!("the key {key} is used twice")));
            }
            start.push((key, text(r, "item")?));
        }
        let mut extra: Vec<(String, String)> = Vec::new();
        if j.get("extra").is_some() {
            for r in arr(&j, "extra")? {
                let key: String = text(r, "key")?;
                key_ok(&key)?;
                if !keys.insert(key.clone()) {
                    return Err(bad(&format!("the key {key} is used twice")));
                }
                extra.push((key, text(r, "item")?));
            }
        }
        let app: String = match j.get("app").and_then(|v| v.as_str()) {
            Some("") | None => String::new(),
            Some(_) => text(&j, "app")?,
        };
        let mut location_ids: BM<String, i64> = BM::new();
        for (k, v) in obj(&j, "location_ids")? {
            location_ids.insert(k.clone(), v.as_i64().ok_or_else(|| bad(&format!("the id of {k} is not a number")))?);
        }
        let seed_key: String = text(&j, "seed_key")?;
        key_ok(&seed_key)?;
        Ok(Patch {
            app,
            extra,
            preset: text(&j, "preset")?,
            settings: text_to(&j, "settings", MAX_SETTINGS)?,
            seed: text(&j, "seed")?,
            seed_name: text(&j, "seed_name")?,
            slot: shown(&j, "slot")?,
            seed_key,
            placements,
            foreign,
            remote,
            start,
            location_ids,
        })
    }

    pub fn records(&self, d: &Data) -> Res<Vec<Record>> {
        let mut out: Vec<Record> = Vec::with_capacity(self.remote.len() + self.start.len());
        for r in &self.remote {
            out.push(Record::of(d, &r.key, &r.item).map_err(|e| bad(&format!("{} from {} at {}: {e}", r.item, r.player, r.location)))?);
        }
        for (k, item) in &self.start {
            out.push(Record::of(d, k, item).map_err(|e| bad(&format!("the starting item {item}: {e}")))?);
        }
        // A spare record is never needed to beat the world, so one this build cannot make is left out.
        out.extend(self.extra.iter().filter_map(|(k, item)| Record::of(d, k, item).ok()));
        Ok(out)
    }

    /// Says which app version to use, when the patch and this one differ.
    pub fn version_hint(&self) -> String {
        let here: &str = super::export::APP;
        if self.app.is_empty() {
            return format!("This app is {here}. Use the app version that made the room");
        }
        if self.app == here {
            return format!("This app and the room both say {here}. Use the exact copy of the app that made the room. If this is that copy, report it with your settings string");
        }
        format!("The room was made with OOTRR {}, and this app is {here}. Build it with OOTRR {}", self.app, self.app)
    }

    pub fn foreign_list(&self) -> Vec<Foreign> {
        let mut seen: BS<String> = BS::new();
        self.foreign.values().filter(|f| seen.insert(f.label.clone())).cloned().collect()
    }
}

pub struct Checked {
    pub seed: SeedFile,
    pub settings: Settings,
    pub won: bool,
    pub notes: Vec<String>,
}

fn held(w: &World, names: &[&str]) -> Res<Vec<ItemId>> {
    names.iter().map(|n| w.item(n).ok_or_else(|| bad(&format!("{n} is not an item of this world")))).collect()
}

/// Ice Traps in place of some of this slot's own junk, as the generator puts them
/// (crate::frost::sprinkle), from the settings and the seed. A spot that holds another player's
/// item never gets one. The room's logic and the other players never see a trap: the junk it
/// replaces stays this slot's own, and its check is sent as before.
fn traps(d: &Data, s: &Settings, p: &Patch, excluded: &[String], seed: &mut SeedFile) -> usize {
    let theirs: Vec<(String, String)> = seed.placements.iter().filter(|(l, _)| p.foreign.contains_key(*l)).map(|(l, i)| (l.clone(), i.clone())).collect();
    seed.placements.retain(|l, _| !p.foreign.contains_key(l));
    let n: usize = crate::frost::sprinkle(d, s, &p.seed, seed, excluded);
    seed.placements.extend(theirs);
    n
}

pub fn check(d: &Data, p: &Patch) -> Res<Checked> {
    crate::open_world::trade_shuffle::refuse_old(&p.settings)?;
    let loaded = Settings::decode(&p.settings)?;
    // A random starting age is rolled from the seed, as the room's export rolled it.
    let s: Settings = crate::start_age::settle(&loaded.settings, &p.seed)?;
    if crate::ganon_trials::unsettled(&s) {
        return Err(E::Msg(crate::ganon_trials::NO_AP.to_string()));
    }
    let Prep { w, vanilla, pk, gates, bosses, spawn, lay, p: plan, .. } = prepare(d, &s, &p.seed, &[])?;
    let free: BS<&str> = pk.free.iter().map(|l| w.locs[*l].name.as_str()).collect();
    let given: BS<&str> = p.placements.keys().map(|k| k.as_str()).collect();
    if free != given {
        let extra: Vec<&&str> = given.difference(&free).take(5).collect();
        let missing: Vec<&&str> = free.difference(&given).take(5).collect();
        return Err(bad(&format!(
            "the patch does not match this build's shuffled locations for its settings (not shuffled here: {extra:?}, missing from the patch: {missing:?}). {}",
            p.version_hint()
        )));
    }
    let mut place: Placement = Placement::new(w.locs.len());
    for l in w.real.iter().filter(|l| !pk.free.contains(l)) {
        if let Some(i) = vanilla.get(*l) {
            place.put(*l, i);
        }
    }
    let mut own: BM<String, String> = BM::new();
    for (loc, item) in &p.placements {
        let l: LocId = w.loc(loc).ok_or_else(|| bad(&format!("{loc} is not a location of this world")))?;
        if p.foreign.contains_key(loc) {
            own.insert(loc.clone(), item.clone());
            continue;
        }
        let i: ItemId = w.item(item).ok_or_else(|| bad(&format!("{item} at {loc} is not an item of this world")))?;
        place.put(l, i);
        own.insert(loc.clone(), item.clone());
    }
    crate::progression_places::verify(d, &w, &plan, &pk.free, &place)?;
    let mut arriving: Vec<&str> = p.remote.iter().map(|r| r.item.as_str()).collect();
    arriving.extend(p.start.iter().map(|(_, i)| i.as_str()));
    let extra: Vec<ItemId> = held(&w, &arriving)?;
    let sr: Search = explore(&w, &place, &extra);
    let won: bool = sr.won();
    let mut notes: Vec<String> = Vec::new();
    if !won {
        notes.push(format!("OOTRR's own search cannot beat this world even with every item from the other worlds, so this app's logic is not the room's. {}", p.version_hint()));
    }
    let mut seed: SeedFile = SeedFile::new(&p.seed, &s, &d.scan.game, own)?;
    if let Some(mut l) = lay {
        crate::shops::layout::fill_deals(&mut l, &seed.placements)?;
        seed.shops = crate::shops::seed::entries(&l);
    }
    crate::wallet_prices::check(d, &seed, &crate::wallet_prices::priced(d, &plan, &p.seed))?;
    // Rolled from the settings and the seed, as the room's export did.
    if let Some(l) = gates {
        seed.entrances = l.to_map();
    }
    if let Some(b) = bosses {
        seed.entrances.extend(b.to_map());
    }
    if let Some(r) = spawn {
        seed.spawns = r.to_map();
    }
    traps(d, &s, p, &plan.excluded, &mut seed);
    Ok(Checked { seed, settings: s, won, notes })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: &str = r#"{"format":"ootrr-ap-patch","version":1,"game":"OOTRR","preset":"default","settings":"x","seed":"archipelago","seed_name":"1","player":1,"slot":"Link","seed_key":"0123456789ab",
        "placements":{"KF Midos Top Left Chest":"AP: 0123456789ab","KF Midos Top Right Chest":"Slingshot"},
        "foreign":{"KF Midos Top Left Chest":{"item":"Key","player":"Quester","game":"APQuest","progression":true}},
        "remote":[{"key":"aaaaaaaaaaaa","item":"Boomerang","player":"Quester","location":"Top Left Chest"}],
        "start":[{"key":"bbbbbbbbbbbb","item":"Deku Shield"}],"location_ids":{"KF Midos Top Left Chest":12}}"#;

    #[test]
    fn a_patch_reads_back_its_parts_and_refuses_bad_ones() {
        let p: Patch = Patch::parse(SMALL).unwrap();
        assert_eq!(p.foreign["KF Midos Top Left Chest"].label, "AP: 0123456789ab");
        assert!(p.foreign["KF Midos Top Left Chest"].progression);
        assert_eq!(p.remote[0].key, "aaaaaaaaaaaa");
        assert_eq!(p.start, vec![("bbbbbbbbbbbb".to_string(), "Deku Shield".to_string())]);
        let d: Data = Data::load().unwrap();
        let r: Vec<Record> = p.records(&d).unwrap();
        assert_eq!(r.len(), 2);
        assert!(p.app.is_empty() && p.extra.is_empty(), "an older patch has neither");
        let new: String = SMALL.replace("\"start\":", "\"app\":\"0.1.0\",\"extra\":[{\"key\":\"cccccccccccc\",\"item\":\"Bow\"},{\"key\":\"dddddddddddd\",\"item\":\"Gone Item\"}],\"start\":");
        let n: Patch = Patch::parse(&new).unwrap();
        assert!(n.version_hint().ends_with("Build it with OOTRR 0.1.0"), "{}", n.version_hint());
        let keys: Vec<String> = n.records(&d).unwrap().into_iter().map(|r| r.key).collect();
        assert_eq!(keys, ["aaaaaaaaaaaa", "bbbbbbbbbbbb", "cccccccccccc"], "a spare this build cannot make is left out");
        assert!(Patch::parse(&new.replace("cccccccccccc", "aaaaaaaaaaaa")).is_err());
        assert!(Patch::parse(&SMALL.replace("ootrr-ap-patch", "other")).is_err());
        assert!(Patch::parse(&SMALL.replace("\"version\":1", "\"version\":9")).is_err());
        assert!(Patch::parse(&SMALL.replace("bbbbbbbbbbbb", "aaaaaaaaaaaa")).is_err());
        assert!(Patch::parse(&SMALL.replace("\"Slingshot\"", "\"AP: Slingshot (X)\"")).is_err());
    }

    fn solo(s: &Settings, g: &crate::slice::generate::Generated) -> Patch {
        Patch {
            app: String::new(),
            extra: Vec::new(),
            preset: "custom".to_string(),
            settings: s.encode().unwrap(),
            seed: super::super::export::SEED.to_string(),
            seed_name: "1".to_string(),
            slot: "Link".to_string(),
            seed_key: "0123456789ab".to_string(),
            placements: g.seed_file.placements.clone(),
            foreign: BM::new(),
            remote: Vec::new(),
            start: Vec::new(),
            location_ids: BM::new(),
        }
    }

    fn shop_settings(level: &str) -> Settings {
        let mut s: Settings = Settings::default();
        s.set("shuffle_shops", crate::settings::model::Value::s(level)).unwrap();
        s
    }

    #[test]
    fn a_shopsanity_slot_gets_the_generators_shop_table_and_passes_the_shop_check() {
        use crate::slice::generate::{generate_data, GenOpts};
        let d: Data = Data::load().unwrap();
        for level in ["deals_1", "shuffle"] {
            let s: Settings = shop_settings(level);
            let g = generate_data(&d, &s, super::super::export::SEED, &GenOpts::default()).unwrap();
            assert_eq!(g.seed_file.shops.len(), 64, "{level}");
            let c: Checked = check(&d, &solo(&s, &g)).unwrap();
            assert_eq!(c.seed.shops, g.seed_file.shops, "{level}");
            let o = crate::slice::support::plan(&s).unwrap().shops;
            crate::shops::seed::check(&o, &c.seed).unwrap();
        }
    }

    #[test]
    fn a_placement_that_breaks_places_progression_items_can_appear_is_refused() {
        use crate::slice::generate::{generate_data, GenOpts};
        let d: Data = Data::load().unwrap();
        let mut s: Settings = Settings::default();
        s.set("shuffle_songs", crate::settings::model::Value::s("anywhere")).unwrap();
        let ticked: Vec<String> = crate::progression_places::BOXES.iter().map(|b| b.0.to_string()).filter(|b| b != "songs").collect();
        s.set(crate::progression_places::SETTING, crate::settings::model::Value::Set(ticked)).unwrap();
        let g: crate::slice::generate::Generated = generate_data(&d, &s, super::super::export::SEED, &GenOpts::default()).unwrap();
        let mut good: Patch = solo(&s, &g);
        let plan: crate::slice::support::Plan = crate::slice::support::plan(&s).unwrap();
        let bad_locs: Vec<String> = good
            .placements
            .iter()
            .filter(|(l, i)| crate::progression_places::refuses(&d, &plan, l, i))
            .map(|(l, _)| l.clone())
            .collect();
        let junk_locs: Vec<String> = good
            .placements
            .iter()
            .filter(|(l, i)| !plan.places.is_off(&d, l) && d.item(i).is_some_and(|x| !x.adv))
            .map(|(l, _)| l.clone())
            .collect();
        for (a, b) in bad_locs.into_iter().zip(junk_locs) {
            let ia: String = good.placements[&a].clone();
            let ib: String = good.placements[&b].clone();
            good.placements.insert(a, ib);
            good.placements.insert(b, ia);
        }
        check(&d, &good).unwrap();
        let spot: &str = "Song from Royal Familys Tomb";
        let item: &str = "Bomb Bag";
        let from: String = good.placements.iter().find(|(_, i)| i.as_str() == item).map(|(l, _)| l.clone()).unwrap();
        assert_ne!(from, spot);
        let mut bad: Patch = good.clone();
        let old: String = bad.placements[spot].clone();
        bad.placements.insert(spot.to_string(), item.to_string());
        bad.placements.insert(from, old);
        let e: String = check(&d, &bad).err().unwrap().to_string();
        assert!(e.contains("is not ticked in Key Item Locations"), "{e}");
    }

    /// A settings string holds the name of every excluded location. One with 681 characters was
    /// refused, so the player could not build their mod.
    #[test]
    fn a_settings_string_with_the_most_excluded_locations_fits() {
        let mut s: Settings = Settings::default();
        let one = crate::settings::schema().get("disabled_locations").unwrap();
        let names: Vec<String> = (0..one.max_items).map(|i| format!("{i:03} {}", "x".repeat(76))).collect();
        s.set("disabled_locations", crate::settings::model::Value::Set(names)).unwrap();
        let text: String = s.encode().unwrap();
        assert!(text.len() > 10 * MAX_TEXT && text.len() <= MAX_SETTINGS, "{}", text.len());
        let t: String = SMALL.replace("\"settings\":\"x\"", &format!("\"settings\":\"{text}\""));
        assert_eq!(Settings::decode(&Patch::parse(&t).unwrap().settings).unwrap().settings, s);
        let long: String = SMALL.replace("\"settings\":\"x\"", &format!("\"settings\":\"{}\"", "x".repeat(MAX_SETTINGS + 1)));
        assert!(Patch::parse(&long).unwrap_err().to_string().contains("the most is"));
    }

    #[test]
    fn names_from_other_games_never_stop_a_build() {
        let t: String = SMALL
            .replace("\"item\":\"Key\"", "\"item\":\" Big\\tKey\\n\"")
            .replace("\"location\":\"Top Left Chest\"", &format!("\"location\":\"{}\"", "é".repeat(MAX_TEXT)))
            .replace("\"player\":\"Quester\",\"game\"", "\"player\":\"\",\"game\"");
        let p: Patch = Patch::parse(&t).unwrap();
        let f: &Foreign = &p.foreign["KF Midos Top Left Chest"];
        assert_eq!((f.item.as_str(), f.player.as_str()), ("Big Key", "?"));
        assert_eq!(p.remote[0].location.len(), MAX_TEXT);
    }

    /// The room's export and the mod's build roll the same entrances from the settings and seed.
    #[test]
    fn dungeon_entrances_are_the_ones_the_room_was_made_with() {
        use crate::slice::generate::{generate_data, GenOpts};
        let d: Data = Data::load().unwrap();
        let mut s: Settings = Settings::default();
        s.set("shuffle_entrances", crate::settings::model::Value::s("dungeons")).unwrap();
        let g = generate_data(&d, &s, super::super::export::SEED, &GenOpts::default()).unwrap();
        assert!(!g.seed_file.entrances.is_empty());
        let c: Checked = check(&d, &solo(&s, &g)).unwrap();
        assert!(c.won);
        assert_eq!(c.seed.entrances, g.seed_file.entrances);
        // The room's logic goes through the moved doors.
        let b: Json = super::super::export::export(&d, &s, "custom").unwrap();
        let w: &Json = b.get("world").unwrap();
        let at = |list: &str, i: i64| w.get(list).unwrap().as_arr().unwrap()[i as usize].get("name").unwrap().as_str().unwrap().to_string();
        let l: crate::entr::Layout = crate::entr::Layout::from_map(&g.seed_file.entrances).unwrap();
        let mut own: World = crate::slice::logic::world_with(&d, &crate::slice::support::plan(&s).unwrap().logic()).unwrap();
        crate::entr::logic::apply(&mut own, &l).unwrap();
        for (x, e) in own.exits.iter().zip(w.get("exits").unwrap().as_arr().unwrap()) {
            assert_eq!(own.regions[x.to].name, at("regions", e.get("to").unwrap().as_i64().unwrap()), "{}", x.name);
        }
    }

    #[test]
    fn a_patch_whose_settings_still_say_random_trials_is_refused() {
        use crate::slice::generate::{generate_data, GenOpts};
        let d: Data = Data::load().unwrap();
        let mut s: Settings = Settings::default();
        s.set(crate::ganon_trials::RANDOM, crate::settings::Value::Bool(true)).unwrap();
        let g: crate::slice::generate::Generated = generate_data(&d, &s, super::super::export::SEED, &GenOpts::default()).unwrap();
        let settled: Settings = g.seed_file.settings().unwrap().settings;
        assert!(!crate::ganon_trials::unsettled(&settled));
        let e: String = check(&d, &solo(&s, &g)).err().unwrap().to_string();
        assert_eq!(e, crate::ganon_trials::NO_AP);
        let c: Checked = check(&d, &solo(&settled, &g)).unwrap();
        assert_eq!(c.seed.placements, g.seed_file.placements);
    }

    #[test]
    fn a_default_slot_has_no_shop_table() {
        use crate::slice::generate::{generate_data, GenOpts};
        let d: Data = Data::load().unwrap();
        let s: Settings = Settings::default();
        let g = generate_data(&d, &s, super::super::export::SEED, &GenOpts::default()).unwrap();
        assert!(check(&d, &solo(&s, &g)).unwrap().seed.shops.is_empty());
    }

    #[test]
    fn a_slot_with_every_place_priced_by_wallet_passes_the_patch_check_and_the_wallet_check() {
        use crate::slice::generate::{generate_data, GenOpts};
        let d: Data = Data::load().unwrap();
        let s: Settings = crate::wallet_prices::tests::all_wallet(crate::wallet_prices::DEFAULT.w);
        let g = generate_data(&d, &s, super::super::export::SEED, &GenOpts::default()).unwrap();
        let c: Checked = check(&d, &solo(&s, &g)).unwrap();
        assert!(c.won);
        let pr: Vec<(String, i32)> = crate::wallet_prices::priced(&d, &crate::slice::support::plan(&s).unwrap(), super::super::export::SEED);
        assert!(pr.iter().any(|(n, _)| n == "DMC Deku Scrub"), "{pr:?}");
        crate::wallet_prices::check(&d, &c.seed, &pr).unwrap();
        let mut gone: SeedFile = c.seed.clone();
        gone.placements.remove("DMC Deku Scrub");
        assert!(crate::wallet_prices::check(&d, &gone, &pr).is_err());
    }

    /// Starting age, the rolled start, the child wallet and Boss Shuffle were refused or lost by an
    /// Archipelago slot. The build rolls the same age, start, entrances and boss rooms as the
    /// room's export, from the settings and the seed.
    #[test]
    fn newer_settings_check_and_roll_what_the_generator_rolled() {
        use crate::settings::model::Value;
        use crate::slice::generate::{generate_data, GenOpts};
        let d: Data = Data::load().unwrap();
        let with = |pairs: &[(&str, &str)]| -> Settings {
            let mut s: Settings = Settings::default();
            for (k, v) in pairs {
                let val: Value = match *v {
                    "true" => Value::Bool(true),
                    x => Value::s(x),
                };
                s.set(k, val).unwrap();
            }
            s.finish().unwrap()
        };
        let open: (&str, &str) = (crate::door_gate::SETTING, crate::door_gate::OPEN);
        let cases: Vec<(&str, Settings)> = vec![
            ("adult", with(&[(crate::start_age::SETTING, "adult"), open])),
            ("random age", with(&[(crate::start_age::SETTING, "random"), open])),
            ("child wallet", with(&[(crate::child_wallet::SETTING, "true")])),
            ("boss shuffle", with(&[(crate::boss_shuffle::SETTING, crate::boss_shuffle::AGE)])),
            ("random start", with(&[(crate::spawn::SETTING, "true"), ("navi_return", "everywhere"), (crate::open_world::FOREST, "open")])),
        ];
        for (what, s) in cases {
            let g = generate_data(&d, &s, super::super::export::SEED, &GenOpts::default()).unwrap_or_else(|e| panic!("{what}: {e}"));
            let c: Checked = check(&d, &solo(&s, &g)).unwrap_or_else(|e| panic!("{what}: {e}"));
            assert!(c.won, "{what}");
            assert_eq!(c.seed.entrances, g.seed_file.entrances, "{what}");
            assert_eq!(c.seed.spawns, g.seed_file.spawns, "{what}");
            let age = |s: &Settings| s.text(crate::start_age::SETTING).unwrap().to_string();
            assert_eq!(age(&c.settings), age(&g.seed_file.settings().unwrap().settings), "{what}");
            super::super::export::export(&d, &s, "custom").unwrap_or_else(|e| panic!("{what}: {e}"));
        }
    }

    /// Ice Traps never showed up in an Archipelago slot: only the generator put them in.
    #[test]
    fn ice_traps_replace_only_the_slots_own_junk() {
        use crate::slice::generate::{generate_data, GenOpts};
        let d: Data = Data::load().unwrap();
        let mut s: Settings = Settings::default();
        s.set(crate::frost::SETTING, crate::settings::model::Value::Bool(true)).unwrap();
        let s: Settings = s.finish().unwrap();
        let g = generate_data(&d, &s, super::super::export::SEED, &GenOpts::default()).unwrap();
        assert!(!g.seed_file.placements.values().any(|i| i == crate::frost::TRAP));
        let mut p: Patch = solo(&s, &g);
        // Every junk spot but one holds another player's item.
        let junk: Vec<String> = p.placements.iter().filter(|(_, i)| crate::slice::place_rules::junk(&d, i)).map(|(l, _)| l.clone()).collect();
        let mut foreign: BM<String, Foreign> = BM::new();
        for l in junk.iter().skip(crate::frost::DEFAULT as usize) {
            foreign.insert(l.clone(), Foreign { label: "AP: 0123456789ab".to_string(), item: "Key".to_string(), player: "Quester".to_string(), progression: false });
        }
        p.foreign = foreign;
        let c: Checked = check(&d, &p).unwrap();
        let cold: Vec<&String> = c.seed.placements.iter().filter(|(_, i)| *i == crate::frost::TRAP).map(|(l, _)| l).collect();
        assert!(!cold.is_empty());
        assert!(cold.iter().all(|l| !p.foreign.contains_key(*l)), "{cold:?}");
        for l in p.foreign.keys() {
            assert_eq!(c.seed.placements.get(l), p.placements.get(l), "{l}");
        }
        let off: Checked = check(&d, &solo(&Settings::default(), &generate_data(&d, &Settings::default(), super::super::export::SEED, &GenOpts::default()).unwrap())).unwrap();
        assert!(!off.seed.placements.values().any(|i| i == crate::frost::TRAP));
    }
}
