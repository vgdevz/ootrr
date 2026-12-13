pub mod scrub;
pub mod spots;
pub mod story;

use std::collections::BTreeMap as BM;

use crate::error::{Error as E, Res};
use crate::settings::seed::SeedFile;
use crate::settings::{Settings, Value};
use crate::slice::data::Data;
use crate::slice::plando::Entry;
use crate::slice::support::plan;
use crate::logic_items::ItemId;
use crate::world::{LocId, Placement, World};

pub const FLAG: &str = "--giver-test";
pub const LINE: &str = "Giver test mode";
pub const SWORD: &str = "kokiri_sword";
pub const NOT_BEATABLE: &str = "Giver test mode: this seed is for testing item givers and is not meant to be beatable: the upgrade tier order is not checked";

pub const GIVERS: [(&str, &str); 7] = [
    ("KF Kokiri Sword Chest", "chest"),
    ("KF Midos Top Left Chest", "chest"),
    ("LW Deku Scrub Near Bridge", "scrub sale"),
    ("KF Sarias House Recovery Heart 1", "ground item"),
    ("KF Outside Know it All House Pot 1", "pot"),
    ("KF Shop Right Side Top Left", "shop shelf"),
    ("LW Gift from Saria", "script add"),
];

pub const SHELVES: [(&str, &str); 7] = [
    ("KF Shop Right Side Top Right", "Ocarina"),
    ("KF Shop Right Side Bottom Left", "Minuet of Forest"),
    ("KF Shop Right Side Bottom Right", "Map (Deku Tree)"),
    ("KF Shop Left Side Top Left", "Progressive Hookshot"),
    ("KF Shop Left Side Top Right", "Progressive Strength Upgrade"),
    ("KF Shop Left Side Bottom Left", "Progressive Scale"),
    ("KF Shop Left Side Bottom Right", "Piece of Heart"),
];

pub const NEEDS: [(&str, &[&str], &str); 15] = [
    ("starting_age", &["child"], "child"),
    ("open_forest", &["open"], "open"),
    ("shuffle_chests", &["overworld", "all"], "all"),
    (crate::slice::pick::SWORD, &["true"], "true"),
    (crate::slice::pick::OCARINAS, &["true"], "true"),
    ("shuffle_rewards", &["supported"], "supported"),
    (crate::scrubs_a::SETTING, &["true"], "true"),
    ("shuffle_freestanding_items", &["overworld", "all"], "all"),
    ("shuffle_pots", &["overworld", "all"], "all"),
    (crate::shops::plan::SETTING, &crate::shops::plan::DEAL_LEVELS, "deals_1"),
    (crate::shops::plan::PRICES, &["affordable"], "affordable"),
    ("shuffle_songs", &["anywhere"], "anywhere"),
    (crate::song_models::SETTING, &["true"], "true"),
    ("shuffle_mapcompass", &["keysanity"], "keysanity"),
    (crate::chest_size::SETTING, &["false"], "false"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub item: String,
    pub copies: BM<String, i64>,
}

pub struct Mode {
    pub item: String,
    pub settings: Settings,
    pub notes: Vec<String>,
}

fn shown(v: &Value) -> String {
    match v {
        Value::Bool(b) => b.to_string(),
        Value::Str(s) => s.clone(),
        Value::Set(x) => x.join(", "),
        Value::Int(n) => n.to_string(),
    }
}

fn wanted(v: &str) -> Value {
    match v {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        x => Value::s(x),
    }
}

pub fn bare_flag() -> E {
    E::Msg(format!("{FLAG} needs the item to test: {FLAG}=<item>, for example {FLAG}=\"Progressive Wallet\""))
}

pub fn start_opt(item: &str, have: &[String]) -> Option<&'static str> {
    let g: &crate::start_items::table::Group = crate::start_items::table::GROUPS.iter().find(|g| g.logic == item)?;
    let opts: Vec<&crate::start_items::table::Opt> = crate::start_items::table::OPTS.iter().filter(|o| o.group == g.id).collect();
    let top: u32 = opts.iter().filter(|o| have.iter().any(|h| h == o.id)).map(|o| o.tier).max().unwrap_or(0);
    opts.iter().filter(|o| o.tier == top + 1).map(|o| o.id).next()
}

impl Mode {
    pub fn new(d: &Data, s: &Settings, ask: &str) -> Res<Mode> {
        let item: String = crate::slice::plando::item_of(&crate::slice::logic::world_with(d, &plan(s)?.logic())?, ask).map(|_| ask.to_string())?;
        let item: String = d.items.iter().find(|i| i.name.eq_ignore_ascii_case(&item)).map(|i| i.name.clone()).unwrap_or(item);
        let mut out: Settings = s.clone();
        let mut changed: Vec<String> = Vec::new();
        for (id, ok, to) in NEEDS {
            let now: String = out.get(id).map(shown).unwrap_or_default();
            if ok.contains(&now.as_str()) {
                continue;
            }
            out.set(id, wanted(to))?;
            changed.push(format!("{id} {now} to {to}"));
        }
        let mut kit: Vec<String> = out.items("starting_items").map(|v| v.to_vec()).unwrap_or_default();
        let mut added: Vec<&str> = Vec::new();
        for want in [Some(SWORD).filter(|s| !kit.iter().any(|k| k == s)), start_opt(&item, &kit)].into_iter().flatten() {
            kit.push(want.to_string());
            added.push(want);
        }
        if !added.is_empty() {
            let refs: Vec<&str> = kit.iter().map(|k| k.as_str()).collect();
            out.set("starting_items", Value::set(&refs))?;
            changed.push(format!("starting_items adds {}", added.join(", ")));
        }
        let out: Settings = out.finish()?;
        let mut notes: Vec<String> = vec![format!("{LINE}: test item {item}, settings changed: {}", if changed.is_empty() { "none".to_string() } else { changed.join(", ") }), NOT_BEATABLE.to_string()];
        if crate::start_items::table::GROUPS.iter().any(|g| g.logic == item && matches!(g.recipe, crate::start_items::table::Recipe::Count(..))) {
            notes.push(format!("{LINE}: the new game starts with 1 {item}, not its usual count, so a giver can raise it"));
        }
        if start_opt(&item, &[]).is_none() {
            notes.push(format!("{LINE}: {item} is not a starting item choice, so the new-game giver is left out"));
        }
        Ok(Mode { item, settings: out, notes })
    }

    pub fn entries(&self) -> Vec<Entry> {
        let mut out: Vec<Entry> = GIVERS.iter().map(|(l, _)| Entry { location: l.to_string(), item: self.item.clone() }).collect();
        out.extend(SHELVES.iter().map(|(l, i)| Entry { location: l.to_string(), item: i.to_string() }));
        out
    }

    pub fn keep(&self, d: &Data, w: &World, free: &[LocId], ok: &dyn Fn(ItemId, LocId) -> bool) -> Res<(Vec<(LocId, ItemId)>, Vec<String>)> {
        let mut out: Vec<(LocId, ItemId)> = Vec::new();
        let mut notes: Vec<String> = Vec::new();
        for e in self.entries() {
            let l: LocId = crate::slice::plando::loc_of(w, &e.location)?;
            let i: ItemId = crate::slice::plando::item_of(w, &e.item)?;
            if !free.contains(&l) {
                notes.push(format!("{LINE}: {} is not shuffled with these settings, left out", e.location));
            } else if !ok(i, l) {
                notes.push(format!("{LINE}: the placement rules refuse {} at {}, left out", e.item, e.location));
            } else {
                if d.item(&e.item).is_some_and(|x| !crate::slice::flow_rules::allows(d, &e.location, x)) {
                    notes.push(format!("{LINE}: {} hands out one fixed tier of {}, not the next tier", e.location, e.item));
                }
                out.push((l, i));
            }
        }
        let at: Vec<String> = out.iter().map(|(l, i)| format!("{} {}", w.locs[*l].name, w.items.names[*i])).collect();
        notes.push(format!("{LINE}: placed {}", at.join(", ")));
        Ok((out, notes))
    }
}

pub fn fill_pool(d: &Data, w: &World, free: &[LocId], keep: &[(LocId, ItemId)], base: &mut Placement) -> Res<BM<String, i64>> {
    let mut net: BM<String, i64> = BM::new();
    let mut items: Vec<ItemId> = keep.iter().map(|k| k.1).collect();
    items.sort_unstable();
    items.dedup();
    let held: Vec<LocId> = keep.iter().map(|k| k.0).collect();
    for i in items {
        let want: usize = keep.iter().filter(|k| k.1 == i).count();
        let have: usize = free.iter().filter(|l| base.get(**l) == Some(i)).count();
        for _ in have..want {
            let l: LocId = free
                .iter()
                .copied()
                .find(|l| !held.contains(l) && base.get(*l).is_some_and(|j| crate::slice::place_rules::junk(d, &w.items.names[j])))
                .ok_or_else(|| E::Msg(format!("{LINE}: the pool has no junk left to make a copy of {}", w.items.names[i])))?;
            let was: ItemId = base.get(l).ok_or(E::Format("giver test: a junk spot lost its item"))?;
            *net.entry(w.items.names[was].clone()).or_insert(0) -= 1;
            *net.entry(w.items.names[i].clone()).or_insert(0) += 1;
            base.put(l, i);
        }
    }
    net.retain(|_, v| *v != 0);
    Ok(net)
}

pub fn one(seed: &SeedFile, kit: &crate::start_items::Kit) -> crate::start_items::Kit {
    use crate::start_items::table::{Recipe, GROUPS};
    let mut out: crate::start_items::Kit = kit.clone();
    let Some(m) = &seed.giver_test else {
        return out;
    };
    for g in GROUPS.iter().filter(|g| g.logic == m.item) {
        if let Recipe::Count(actor, _) = g.recipe {
            let key: String = format!("PouchData.{actor}.StockNum");
            for s in out.sets.iter_mut() {
                if let crate::start_items::Set::Int(k, n) = s
                    && *k == key
                {
                    *n = 1;
                }
            }
        }
    }
    out
}

pub fn counted(seed: &SeedFile) -> SeedFile {
    let mut out: SeedFile = seed.clone();
    if let Some(m) = &seed.giver_test {
        for (k, v) in &m.copies {
            *out.copies.entry(k.clone()).or_insert(0) += v;
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeSet as BS;
    use std::path::{Path as PP, PathBuf as PB};

    use super::*;
    use crate::bfevfl::flow::NONE;
    use crate::bfevfl::{Bf, Flow, Kind, Val};
    use crate::romfs::Romfs;
    use crate::slice::generate::{generate_data, GenOpts, Generated};

    fn wallets() -> Settings {
        Settings::default()
    }

    fn on(item: &str) -> GenOpts {
        GenOpts { giver: Some(item.to_string()), ..GenOpts::default() }
    }

    pub(crate) fn real() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    pub(crate) fn flow_of(rf: &mut Romfs, root: Option<&PP>, name: &str) -> Option<Flow> {
        let path: String = format!("Event/EventFlow/{name}.bfevfl.zs");
        let own: Option<PB> = root.map(|r| path.split('/').fold(r.to_path_buf(), |a, s| a.join(s))).filter(|p| p.is_file());
        let raw: Vec<u8> = match own {
            Some(p) => rf.zs.decompress(&std::fs::read(p).ok()?).ok()?,
            None => rf.read_zs(&path).ok()?,
        };
        Bf::parse(&raw).ok()?.flows.into_iter().find(|f| f.name == name)
    }

    pub(crate) fn reach(rf: &mut Romfs, root: Option<&PP>, name: &str, entry: &str) -> BS<(String, String)> {
        walk(rf, root, name, Some(entry), 0)
    }

    fn walk(rf: &mut Romfs, root: Option<&PP>, name: &str, entry: Option<&str>, at: u16) -> BS<(String, String)> {
        let mut out: BS<(String, String)> = BS::new();
        let mut seen: BS<(String, u16)> = BS::new();
        let mut calls: Vec<(String, Option<String>)> = vec![(name.to_string(), entry.map(|e| e.to_string()))];
        let mut done: BS<(String, Option<String>)> = BS::new();
        while let Some((fl, en)) = calls.pop() {
            if !done.insert((fl.clone(), en.clone())) {
                continue;
            }
            let Some(f) = flow_of(rf, root, &fl) else { continue };
            let m: u16 = match &en {
                Some(e) => match f.entries.iter().find(|x| &x.name == e).map(|x| x.main) {
                    Some(m) => m,
                    None => continue,
                },
                None => at,
            };
            let mut todo: Vec<u16> = vec![m];
            while let Some(i) = todo.pop() {
                if i == NONE || !seen.insert((fl.clone(), i)) {
                    continue;
                }
                let e: &crate::bfevfl::Event = &f.events[usize::from(i)];
                out.insert((fl.clone(), e.name.clone()));
                match &e.kind {
                    Kind::Action { next, .. } | Kind::Join { next } => todo.push(*next),
                    Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => todo.extend(cases.iter().map(|c| c.ev)),
                    Kind::Fork { join, forks } => {
                        todo.push(*join);
                        todo.extend(forks.iter().copied());
                    }
                    Kind::Sub { next, flow, entry, .. } => {
                        todo.push(*next);
                        calls.push((if flow.is_empty() { fl.clone() } else { flow.clone() }, Some(entry.clone())));
                    }
                    Kind::Label { .. } => {}
                }
            }
        }
        out
    }

    #[test]
    fn the_flag_with_no_item_or_an_unknown_item_is_refused() {
        let d: Data = Data::load().unwrap();
        let e: String = bare_flag().to_string();
        assert!(e.contains("needs the item to test"), "{e}");
        let e: String = generate_data(&d, &Settings::default(), "giver test", &on("Not An Item")).err().unwrap().to_string();
        assert!(e.contains("no item is named"), "{e}");
    }

    #[test]
    fn the_test_item_maps_to_its_starting_item_choice() {
        assert_eq!(start_opt("Progressive Wallet", &[]), Some("adult_wallet"));
        assert_eq!(start_opt("Progressive Wallet", &["adult_wallet".to_string()]), Some("giant_wallet"));
        assert_eq!(start_opt("Progressive Wallet", &["giant_wallet".to_string()]), None);
        assert_eq!(start_opt("Kokiri Sword", &[]), Some(SWORD));
    }

    #[test]
    fn the_flag_changes_only_the_settings_it_lists_and_says_which() {
        let d: Data = Data::load().unwrap();
        let m: Mode = Mode::new(&d, &wallets(), "Progressive Wallet").unwrap();
        for (id, ok, to) in NEEDS {
            let v: String = shown(m.settings.get(id).unwrap());
            assert!(ok.contains(&v.as_str()), "{id} is {v}, want {to}");
        }
        let kit: &[String] = m.settings.items("starting_items").unwrap();
        assert!(kit.iter().any(|k| k == SWORD) && kit.iter().any(|k| k == "adult_wallet"), "{kit:?}");
        let base: Settings = wallets();
        for (id, v) in m.settings.values().iter() {
            let listed: bool = NEEDS.iter().any(|n| n.0 == id.as_str()) || id.as_str() == "starting_items";
            if !listed {
                assert_eq!(base.get(id), Some(v), "{id} changed but is not listed");
            }
        }
        assert!(m.notes[0].starts_with(LINE) && m.notes[0].contains("shuffle_pots off to all"), "{}", m.notes[0]);
    }

    #[test]
    fn the_flag_places_the_named_item_at_the_givers_and_the_custom_items_on_the_kokiri_shelves() {
        let d: Data = Data::load().unwrap();
        let g: Generated = generate_data(&d, &wallets(), "giver test", &on("Progressive Wallet")).unwrap();
        println!("{}", g.report);
        let m: &Mark = g.seed_file.giver_test.as_ref().unwrap();
        assert_eq!(m.item, "Progressive Wallet");
        let placed: Vec<&str> = GIVERS.iter().map(|g| g.0).filter(|l| g.report.contains(&format!("{l} Progressive Wallet"))).collect();
        for l in &placed {
            assert_eq!(g.seed_file.placements.get(*l).map(|s| s.as_str()), Some("Progressive Wallet"), "{l}");
        }
        assert_eq!(placed.len(), GIVERS.len(), "placed {placed:?}");
        assert!(g.report.contains(NOT_BEATABLE));
        for (loc, item) in SHELVES {
            assert_eq!(g.seed_file.placements.get(loc).map(|s| s.as_str()), Some(item), "{loc}");
        }
        let same: Settings = Mode::new(&d, &wallets(), "Progressive Wallet").unwrap().settings;
        let mut shelves: Vec<Entry> = SHELVES.iter().map(|(l, i)| Entry { location: l.to_string(), item: i.to_string() }).collect();
        shelves.push(Entry { location: GIVERS[5].0.to_string(), item: "Progressive Wallet".to_string() });
        let plain: Generated = generate_data(&d, &same, "giver test", &GenOpts { plando: shelves, ..GenOpts::default() }).unwrap();
        let count = |p: &BM<String, String>| -> BM<String, i64> {
            let mut out: BM<String, i64> = BM::new();
            for v in p.values() {
                *out.entry(v.clone()).or_insert(0) += 1;
            }
            out
        };
        let (with, without): (BM<String, i64>, BM<String, i64>) = (count(&g.seed_file.placements), count(&plain.seed_file.placements));
        let names: BS<&String> = with.keys().chain(without.keys()).collect();
        for n in names {
            let moved: i64 = with.get(n).copied().unwrap_or(0) - without.get(n).copied().unwrap_or(0);
            assert_eq!(moved, m.copies.get(n).copied().unwrap_or(0), "{n}: the flag changed its count by {moved}, the seed file says {:?}", m.copies.get(n));
        }
        assert!(m.copies.get("Progressive Wallet").copied().unwrap_or(0) > 0, "{:?}", m.copies);
        println!("copies {:?}", m.copies);
        let back: SeedFile = SeedFile::parse(&g.seed_file.to_text()).unwrap();
        assert_eq!(back.giver_test.as_ref(), Some(m));
        let again: Generated = generate_data(&d, &wallets(), "giver test", &on("Progressive Wallet")).unwrap();
        assert_eq!(again.seed_file.to_text(), g.seed_file.to_text());
    }

    #[test]
    fn without_the_flag_the_seed_file_has_no_giver_field_and_the_same_checksum() {
        let d: Data = Data::load().unwrap();
        let g: Generated = generate_data(&d, &wallets(), "giver test off", &GenOpts::default()).unwrap();
        assert!(g.seed_file.giver_test.is_none());
        let t: String = g.seed_file.to_text();
        assert!(!t.contains("giver_test"));
        let mut marked: SeedFile = g.seed_file.clone();
        marked.giver_test = Some(Mark { item: "Progressive Wallet".to_string(), copies: BM::new() });
        assert_ne!(marked.checksum(), g.seed_file.checksum());
        marked.giver_test = None;
        assert_eq!(marked.to_text(), t);
        assert_eq!(counted(&g.seed_file), g.seed_file);
    }

    #[test]
    fn a_seed_file_whose_giver_copies_add_items_from_nothing_is_refused() {
        let d: Data = Data::load().unwrap();
        let g: Generated = generate_data(&d, &wallets(), "giver test copies", &on("Progressive Wallet")).unwrap();
        let good: String = g.seed_file.to_text();
        assert!(SeedFile::parse(&good).is_ok());
        let bad_marks: [BM<String, i64>; 2] = [
            [("Progressive Wallet".to_string(), 1)].into_iter().collect(),
            [("Progressive Wallet".to_string(), 1), ("Bombchus (10)".to_string(), 1), ("Rupee (1)".to_string(), -2)].into_iter().collect(),
        ];
        for c in bad_marks {
            let mut s: SeedFile = g.seed_file.clone();
            s.giver_test = Some(Mark { item: "Progressive Wallet".to_string(), copies: c.clone() });
            let e: String = SeedFile::parse(&s.to_text()).err().map(|x| x.to_string()).unwrap_or_default();
            assert!(e.contains("giver_test.copies"), "{c:?}: {e}");
        }
        let shelf: BM<String, i64> = [("Progressive Wallet".to_string(), 1), ("Minuet of Forest".to_string(), 1), ("Rupee (1)".to_string(), -2)].into_iter().collect();
        let mut s: SeedFile = g.seed_file.clone();
        s.giver_test = Some(Mark { item: "Progressive Wallet".to_string(), copies: shelf });
        assert!(SeedFile::parse(&s.to_text()).is_ok(), "a copy of a shelf item is refused");
    }

    #[test]
    fn a_build_without_the_flag_leaves_every_giver_in_its_place() {
        let Some(p) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let s: Settings = Mode::new(&d, &wallets(), "Progressive Wallet").unwrap().settings;
        let g: Generated = generate_data(&d, &s, "giver test off", &GenOpts::default()).unwrap();
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/giver_test_off_mods");
        let _ = std::fs::remove_dir_all(&load);
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &p, &load, "ootrr-giver-test-off", crate::modpack::Host::Eden).unwrap();
        assert!(!b.report.contains(LINE));
        let root: PB = b.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        for s in &spots::SPOTS {
            let f: PB = root.join(s.file);
            assert!(f.is_file(), "{} is not in the build, so it shows nothing", s.file);
            let now: crate::byml::Byml = crate::byml::Byml::parse(&rf.zs.decompress(&std::fs::read(f).unwrap()).unwrap()).unwrap();
            let was: crate::byml::Byml = rf.read_byml(s.file).unwrap();
            let find = |y: &crate::byml::Byml| -> crate::byml::Node { y.root.get("Actors").unwrap().as_arr().unwrap().iter().find(|a| crate::placement::hash_of(a).is_some_and(|h| s.ids.contains(&h))).unwrap().clone() };
            let (a, o): ([f32; 3], [f32; 3]) = (crate::difficulty::ambush::vec3(&find(&now), "Translate").unwrap(), crate::difficulty::ambush::vec3(&find(&was), "Translate").unwrap());
            assert!(a[0] == o[0] && a[2] == o[2] && (s.floor.is_some() || a[1] == o[1]), "{} moved from {o:?} to {a:?}", s.name);
            assert_eq!(find(&now).get("Rotate"), find(&was).get("Rotate"), "{}", s.name);
        }
    }

    #[test]
    fn a_build_with_the_flag_puts_the_item_at_each_placed_giver_and_loads_its_flows() {
        let Some(p) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let g: Generated = generate_data(&d, &wallets(), "giver test build", &on("Progressive Wallet")).unwrap();
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/giver_test_mods");
        let _ = std::fs::remove_dir_all(&load);
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &p, &load, "ootrr-giver-test", crate::modpack::Host::Eden).unwrap();
        println!("{}", b.report);
        let root: PB = b.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let kid: Flow = flow_of(&mut rf, Some(&root), story::NPC).unwrap();
        let castle: Vec<&crate::bfevfl::Event> = kid.events.iter().filter(|e| matches!(e.kind.params().and_then(|c| c.get("GameDataName")), Some(Val::Str(s)) if s == "Goto_HyruleCastle_IsCompleted_Exp")).collect();
        assert!(!castle.is_empty());
        for e in castle {
            let Kind::Switch { cases, .. } = &e.kind else { panic!("{} is not a switch", e.name) };
            assert!(cases.windows(2).all(|w| w[0].ev == w[1].ev), "{}: the castle story still picks another talk: {cases:?}", e.name);
        }
        let story_give: bool = reach(&mut rf, Some(&root), story::NPC, story::ENTRY).contains(&(story::GIVE.0.to_string(), "Event124".to_string()));
        assert!(story_give, "the Kokiri talk does not reach the story give");
        assert!(crate::flow_extra::analyzed::worked(&mut rf, &root).unwrap().is_none(), "an edited flow calls a flow its event row does not load");
        for c in b.chests.iter().filter(|c| GIVERS.iter().any(|g| g.0 == c.name)) {
            println!("chest {}: {} {}", c.name, c.new_item, c.new_actor);
            assert_eq!(c.new_item, "Progressive Wallet", "{}", c.name);
        }
        let mut lines: Vec<&str> = b.chests.iter().filter(|c| GIVERS.iter().any(|g| g.0 == c.name)).map(|c| c.name.as_str()).collect();
        lines.sort_unstable();
        assert_eq!(lines, ["KF Kokiri Sword Chest", "KF Midos Top Left Chest", "KF Sarias House Recovery Heart 1"]);
        assert!(b.report.contains(&format!("{LINE}: story give")), "{}", b.report);
        assert!(b.report.contains(NOT_BEATABLE), "{}", b.report);
        assert!(b.report.contains(&format!("{LINE}: a Business Scrub")), "{}", b.report);
        let village: crate::byml::Byml = crate::byml::Byml::parse(&rf.zs.decompress(&std::fs::read(root.join(scrub::MAP)).unwrap()).unwrap()).unwrap();
        let scrubs: usize = village.root.get("Actors").unwrap().as_arr().unwrap().iter().filter(|a| a.get("Gyaml").and_then(|v| v.as_str()) == Some(scrub::BODY)).count();
        assert_eq!(scrubs, 2, "the village map holds its own scrub and the test mode's");
        for s in &spots::SPOTS {
            let y: crate::byml::Byml = crate::byml::Byml::parse(&rf.zs.decompress(&std::fs::read(root.join(s.file)).unwrap()).unwrap()).unwrap();
            let was: crate::byml::Byml = rf.read_byml(s.file).unwrap();
            let find = |y: &crate::byml::Byml| -> crate::byml::Node { y.root.get("Actors").unwrap().as_arr().unwrap().iter().find(|a| crate::placement::hash_of(a).is_some_and(|h| s.ids.contains(&h))).unwrap().clone() };
            let at: [f32; 3] = crate::difficulty::ambush::vec3(&find(&y), "Translate").unwrap();
            assert_ne!(Some(at), crate::difficulty::ambush::vec3(&find(&was), "Translate"), "{} is not moved", s.name);
            assert!(s.kind.is_none_or(|k| find(&y).get("Gyaml").and_then(|v| v.as_str()) == Some(k)), "{} is another actor", s.name);
            let up: std::ops::RangeInclusive<f32> = if s.floor.is_some() { 0.3..=0.6 } else { 0.0..=0.0 };
            assert!(at[0] == s.at[0] && at[2] == s.at[2] && up.contains(&(at[1] - s.at[1])), "{} is at {at:?}", s.name);
            assert!(b.report.contains(&format!("{LINE}: {} is moved to {} {} {}", s.name, at[0], at[1], at[2])), "{}", b.report);
        }
        let plain: crate::byml::Byml = rf.read_byml(scrub::MAP).unwrap();
        assert_eq!(plain.root.get("Actors").unwrap().as_arr().unwrap().iter().filter(|a| a.get("Gyaml").and_then(|v| v.as_str()) == Some(scrub::BODY)).count(), 1);
        let dropped: bool = b.report.lines().any(|l| l.contains("Obj_Wallet_Medium") && l.contains("KF Outside Know it All House Pot 1") && l.contains("KF Sarias House Recovery Heart 1"));
        assert!(dropped, "the pot and the heart do not hold the wallet pickup");
        assert!(b.report.lines().any(|l| l.contains("KF Shop Right Side Top Left | Progressive Wallet")), "the wallet shelf is missing");
        let scrub: Flow = flow_of(&mut rf, Some(&root), "Enemy_Scrub_Business_Common").unwrap();
        let sales: Vec<usize> = (0..scrub.events.len()).filter(|&i| matches!(scrub.events[i].kind.params().and_then(|c| c.get("ActorName")), Some(Val::Str(s)) if s.starts_with("Item_Wallet_"))).collect();
        println!("scrub sale events giving a wallet: {:?}", sales.iter().map(|&i| scrub.events[i].name.clone()).collect::<Vec<String>>());
        assert!(!sales.is_empty(), "no scrub sale gives the wallet");
        for i in sales {
            let got: BS<(String, String)> = walk(&mut rf, Some(&root), "Enemy_Scrub_Business_Common", None, i as u16);
            assert!(got.contains(&("Dm_SY_GetInEvent".to_string(), "Event430".to_string())), "sale {i} does not reach Event430");
        }
    }

    fn kokiri_talk(part: usize) {
        let Some(p) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/giver_test_kokiri");
        let mut bad: Vec<String> = Vec::new();
        let cases: [(&str, &str, bool); 3] = [("bean", "Magic Bean", true), ("map", "Map (Deku Tree)", false), ("compass", "Compass (Deku Tree)", false)];
        for (dir, item, gives) in cases.into_iter().skip(part).take(1) {
            let _ = std::fs::remove_dir_all(load.join(format!("{dir}_off")));
            let _ = std::fs::remove_dir_all(load.join(dir));
            let same: Settings = Mode::new(&d, &wallets(), item).unwrap().settings;
            let off: Generated = generate_data(&d, &same, "giver kokiri", &GenOpts::default()).unwrap();
            let with: Generated = generate_data(&d, &wallets(), "giver kokiri", &on(item)).unwrap();
            let a: crate::slice::edit::Built = crate::slice::edit::build_for(&off.seed_file, &p, &load.join(format!("{dir}_off")), "ootrr-giver-test", crate::modpack::Host::Eden).unwrap();
            let b: crate::slice::edit::Built = crate::slice::edit::build_for(&with.seed_file, &p, &load.join(dir), "ootrr-giver-test", crate::modpack::Host::Eden).unwrap();
            let want: Flow = flow_of(&mut rf, Some(&a.root.join("romfs")), story::NPC).unwrap();
            let got: Flow = flow_of(&mut rf, Some(&b.root.join("romfs")), story::NPC).unwrap();
            let added: usize = got.events.iter().filter(|e| e.name.starts_with(story::EVENT)).count();
            let left: bool = b.report.contains(&format!("{LINE}: {item} is shown by the story give but not credited to its dungeon, so the Kokiri {} is left out\n", story::NPC));
            let calls: bool = b.report.contains(&format!("{LINE}: story give"));
            println!("{item}: {added} give events, same flow as without the flag {}, left out line {left}, story give line {calls}", got == want);
            assert!(!want.events.iter().any(|e| e.name.starts_with(story::EVENT)), "{item}: the build without the flag holds the give");
            if (added > 0, got != want, calls, !left) != (gives, gives, gives, gives) {
                bad.push(item.to_string());
            }
        }
        assert!(bad.is_empty(), "wrong Kokiri flow or report: {bad:?}");
    }

    parts!(
        kokiri_talk,
        a_build_with_a_map_or_a_compass_leaves_the_kokiri_talk_unedited_and_says_so_part_1 = 0,
        a_build_with_a_map_or_a_compass_leaves_the_kokiri_talk_unedited_and_says_so_part_2 = 1,
        a_build_with_a_map_or_a_compass_leaves_the_kokiri_talk_unedited_and_says_so_part_3 = 2,
    );

    fn stock(rf: &mut Romfs, root: &PP, key: &str) -> i64 {
        let raw: Vec<u8> = rf.zs.decompress(&std::fs::read(root.join(crate::chest_slot::LIST)).unwrap()).unwrap();
        let y: crate::byml::Byml = crate::byml::Byml::parse(&raw).unwrap();
        let h: u32 = crate::start_items::stage::hash(key).unwrap();
        let rows: &[crate::byml::Node] = y.root.get("Data").and_then(|d| d.get("Int")).and_then(|t| t.as_arr()).unwrap();
        let r: &crate::byml::Node = rows.iter().find(|r| matches!(r.get("Hash"), Some(crate::byml::Node::U32(x)) if *x == h)).unwrap();
        match r.get("DefaultValue") {
            Some(crate::byml::Node::I32(n)) => *n as i64,
            n => panic!("{key} holds {n:?}"),
        }
    }

    #[test]
    fn a_counted_starting_item_starts_at_one_with_the_flag_and_at_its_usual_count_without_it() {
        let d: Data = Data::load().unwrap();
        let mut bad: Vec<String> = Vec::new();
        let same: Settings = Mode::new(&d, &wallets(), "Magic Bean").unwrap().settings;
        let kit: crate::start_items::Kit = crate::start_items::read(&same, &mut bad);
        let count = |k: &crate::start_items::Kit| -> Vec<i32> { k.sets.iter().filter_map(|s| match s { crate::start_items::Set::Int(n, v) if n == "PouchData.Item_MagicBean.StockNum" => Some(*v), _ => None }).collect() };
        assert_eq!(count(&kit), vec![10]);
        let g: Generated = generate_data(&d, &wallets(), "giver one", &on("Magic Bean")).unwrap();
        assert!(g.report.contains("starts with 1 Magic Bean"), "{}", g.report);
        assert_eq!(count(&one(&g.seed_file, &kit)), vec![1]);
        let mut off: SeedFile = g.seed_file.clone();
        off.giver_test = None;
        assert_eq!(count(&one(&off, &kit)), vec![10]);
        let wallet: Generated = generate_data(&d, &wallets(), "giver one", &on("Progressive Wallet")).unwrap();
        assert_eq!(count(&one(&wallet.seed_file, &kit)), vec![10]);
        assert_eq!(one(&wallet.seed_file, &kit), kit);
    }

    #[test]
    fn a_build_with_the_flag_starts_with_one_bean_and_one_without_it_with_ten() {
        let Some(p) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let same: Settings = Mode::new(&d, &wallets(), "Magic Bean").unwrap().settings;
        let with: Generated = generate_data(&d, &wallets(), "giver beans", &on("Magic Bean")).unwrap();
        let plain: Generated = generate_data(&d, &same, "giver beans", &GenOpts::default()).unwrap();
        assert!(plain.seed_file.giver_test.is_none());
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/giver_test_beans");
        let _ = std::fs::remove_dir_all(&load);
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let key: &str = "PouchData.Item_MagicBean.StockNum";
        let a: crate::slice::edit::Built = crate::slice::edit::build_for(&with.seed_file, &p, &load.join("flag"), "ootrr-giver-test", crate::modpack::Host::Eden).unwrap();
        assert_eq!(stock(&mut rf, &a.root.join("romfs"), key), 1);
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&plain.seed_file, &p, &load.join("plain"), "ootrr-giver-test", crate::modpack::Host::Eden).unwrap();
        assert_eq!(stock(&mut rf, &b.root.join("romfs"), key), 10);
    }

    #[test]
    fn the_giver_kit_keeps_the_no_wallet_mark() {
        let s: Settings = wallets();
        let mut f: SeedFile = SeedFile::new("giver no wallet", &s, "g", Default::default()).unwrap();
        let k: crate::start_items::Kit = crate::start_items::Kit { no_wallet: true, ..crate::start_items::Kit::default() };
        assert!(one(&f, &k).no_wallet);
        f.giver_test = Some(Mark { item: "Progressive Wallet".to_string(), copies: BM::new() });
        assert!(one(&f, &k).no_wallet);
        assert!(!one(&f, &crate::start_items::Kit::default()).no_wallet);
    }
}
