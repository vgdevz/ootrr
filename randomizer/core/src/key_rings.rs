use std::cell::RefCell;
use std::collections::BTreeSet as BS;

use crate::error::{Error as E, Res};
use crate::logic_items::ItemId;
use crate::rng::Rng;
use crate::settings::seed::SeedFile;
use crate::settings::{Setting, Settings};
use crate::start_items::pool::JUNK;
use crate::world::{LocId, Placement, World};

pub const MODE: &str = "key_rings";
pub const MODE_NUM: u16 = 260;
pub const COUNT: &str = "key_rings_count";
pub const COUNT_NUM: u16 = 261;
pub const PICK: &str = "key_rings_dungeons";
pub const PICK_NUM: u16 = 262;
pub const SMALL: &str = "shuffle_smallkeys";
pub const KIND: &str = "SmallKeyRing";
pub const KEY_KIND: &str = "SmallKey";
pub const LOGIC_KEY: &str = "ootrr_key_rings";
pub const LOGIC_ON: &str = "on";

pub const TIP: &str = "A keyring is one item that gives all of a dungeon's small keys at once. The spots its other keys would have used hold a rupee.\n\nOff - No keyrings.\n\nRandom - A random number of dungeons, picked at random.\n\nCount - The set number of dungeons, picked at random.\n\nSelection - The dungeons you tick.\n\nA ring goes where the Small Keys setting lets that dungeon's keys go. No effect with Small Keys set to Vanilla. The Treasure Chest Game can have a ring when its keys are shuffled: tick it in Selection, set Count to 8, or let Random decide. That ring can be anywhere its keys can. Gerudo Fortress and Ganon's Castle, which has a single key, have no ring. Untested in game.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ring {
    pub id: &'static str,
    pub label: &'static str,
    pub logic: &'static str,
    pub data: &'static str,
    pub keys: u32,
}

const fn ring(id: &'static str, label: &'static str, logic: &'static str, data: &'static str, keys: u32) -> Ring {
    Ring { id, label, logic, data, keys }
}

pub const RINGS: [Ring; 7] = [
    ring("forest_temple", "Forest Temple", "Forest Temple", "ForestTemple", 5),
    ring("fire_temple", "Fire Temple", "Fire Temple", "FireTemple", 8),
    ring("water_temple", "Water Temple", "Water Temple", "WaterTemple", 4),
    ring("shadow_temple", "Shadow Temple", "Shadow Temple", "ShadowTemple", 5),
    ring("spirit_temple", "Spirit Temple", "Spirit Temple", "SpiritTemple", 5),
    ring("bottom_of_the_well", "Bottom of the Well", "Bottom of the Well", "BottomOfTheWell", 2),
    ring("gerudo_training_ground", "Gerudo Training Ground", "Gerudo Training Ground", "GerudoTrainingGround", 9),
];

pub const TCG: Ring = ring("treasure_chest_game", "Treasure Chest Game", "Treasure Chest Game", "Market", 6);

pub fn all() -> impl Iterator<Item = &'static Ring> {
    RINGS.iter().chain(std::iter::once(&TCG))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opts {
    Off,
    Random,
    Count(usize),
    Pick(Vec<&'static str>),
}

impl Opts {
    pub fn on(&self) -> bool {
        *self != Opts::Off
    }

    pub fn dungeons(&self) -> bool {
        match self {
            Opts::Off => false,
            Opts::Random | Opts::Count(_) => true,
            Opts::Pick(v) => v.iter().any(|n| *n != TCG.logic),
        }
    }

    pub fn without(self, logic: &str) -> Opts {
        match self {
            Opts::Pick(v) => {
                let left: Vec<&'static str> = v.into_iter().filter(|n| *n != logic).collect();
                if left.is_empty() { Opts::Off } else { Opts::Pick(left) }
            }
            o => o,
        }
    }
}

pub fn settings() -> Vec<Setting> {
    let picks: Vec<(&str, &str)> = all().map(|r| (r.id, r.label)).collect();
    vec![
        Setting::choice(MODE_NUM, MODE, "keys", "Keyrings", "off")
            .tip(TIP)
            .opt("off", "Off", "No keyrings.")
            .opt("random", "Random", "A random number of dungeons, picked at random, have a keyring.")
            .opt("count", "Count", "The set number of dungeons, picked at random, have a keyring.")
            .opt("selection", "Selection", "The dungeons you tick have a keyring.")
            .when_not(SMALL, "vanilla"),
        Setting::number(COUNT_NUM, COUNT, "keys", "Keyring Dungeon Count", RINGS.len() as i64, 1, all().count() as i64)
            .tip("How many dungeons have a keyring. The dungeons are picked at random. 8 adds the Treasure Chest Game. Untested in game.")
            .when(MODE, "count"),
        Setting::multi(PICK_NUM, PICK, "keys", "Keyring Dungeons").tip("The places that have a keyring. Untested in game.").opts(&picks).when(MODE, "selection"),
    ]
}

pub fn read(s: &Settings, bad: &mut Vec<String>) -> Opts {
    let mode: &str = match s.text(MODE) {
        Ok(v) => v,
        Err(e) => {
            bad.push(e.to_string());
            return Opts::Off;
        }
    };
    match mode {
        "off" => Opts::Off,
        "random" => Opts::Random,
        "count" => match s.int(COUNT) {
            Ok(n) if (1..=all().count() as i64).contains(&n) => Opts::Count(n as usize),
            Ok(n) => {
                bad.push(format!("{COUNT} is {n}, which is not between 1 and {}", all().count()));
                Opts::Off
            }
            Err(e) => {
                bad.push(e.to_string());
                Opts::Off
            }
        },
        "selection" => match s.items(PICK) {
            Ok(v) => {
                let mut out: Vec<&'static str> = Vec::new();
                for x in v {
                    match all().find(|r| r.id == x) {
                        Some(r) => out.push(r.logic),
                        None => bad.push(format!("{PICK} lists {x}, which is not a dungeon with a keyring")),
                    }
                }
                if out.is_empty() {
                    Opts::Off
                } else {
                    Opts::Pick(out)
                }
            }
            Err(e) => {
                bad.push(e.to_string());
                Opts::Off
            }
        },
        v => {
            bad.push(format!("{MODE} is {v}, which is not a known choice"));
            Opts::Off
        }
    }
}

pub fn key_name(logic: &str) -> String {
    format!("Small Key ({logic})")
}

pub fn ring_name(logic: &str) -> String {
    format!("Small Key Ring ({logic})")
}

pub fn of_item(name: &str) -> Option<&'static Ring> {
    let logic: &str = name.strip_prefix("Small Key Ring (")?.strip_suffix(')')?;
    all().find(|r| r.logic == logic)
}

pub fn shown(name: &str) -> Option<String> {
    let logic: &str = name.strip_prefix("Small Key (")?.strip_suffix(')')?;
    let r: &Ring = all().find(|r| r.logic == logic)?;
    (amount(r.data) > 1).then(|| ring_name(r.logic))
}

pub fn small(kind: &str) -> bool {
    kind == KEY_KIND || kind == KIND
}

pub fn wanted(over: &[(&str, &str)]) -> bool {
    over.iter().any(|(k, v)| *k == LOGIC_KEY && *v == LOGIC_ON)
}

pub fn counts() -> Vec<(String, String, u32)> {
    all().map(|r| (ring_name(r.logic), key_name(r.logic), r.keys)).collect()
}

pub fn as_key(w: &World, it: ItemId) -> ItemId {
    w.counts_as[it].map(|c| c.0).unwrap_or(it)
}

struct Open {
    ring: &'static Ring,
    item: ItemId,
    at: Vec<LocId>,
}

fn open(w: &World, free: &[LocId], base: &Placement) -> Vec<Open> {
    let mut out: Vec<Open> = Vec::new();
    for r in all() {
        let (Some(k), Some(g)) = (w.item(&key_name(r.logic)), w.item(&ring_name(r.logic))) else {
            continue;
        };
        let at: Vec<LocId> = free.iter().copied().filter(|l| base.get(*l) == Some(k)).collect();
        let all: usize = w.real.iter().filter(|l| base.get(**l) == Some(k)).count();
        if !at.is_empty() && at.len() == all {
            out.push(Open { ring: r, item: g, at });
        }
    }
    out
}

pub fn pool(w: &World, o: &Opts, free: &[LocId], base: &mut Placement, seed: &str) -> Res<Vec<String>> {
    if !o.on() {
        return Ok(Vec::new());
    }
    let junk: ItemId = w.item(JUNK).ok_or_else(|| E::Msg(format!("{JUNK} is not in the logic item list")))?;
    let can: Vec<Open> = open(w, free, base);
    let game: Option<usize> = can.iter().position(|c| *c.ring == TCG);
    let nd: usize = can.len() - usize::from(game.is_some());
    let mut chosen: Vec<usize> = match o {
        Opts::Off => Vec::new(),
        Opts::Pick(v) => (0..nd).filter(|i| v.contains(&can[*i].ring.logic)).collect(),
        Opts::Random | Opts::Count(_) => {
            let mut rng: Rng = Rng::from_text(&format!("{seed} keyrings"));
            let mut ix: Vec<usize> = (0..nd).collect();
            rng.shuffle(&mut ix);
            let take: usize = match o {
                Opts::Count(n) => (*n).min(nd),
                _ => rng.below(nd as u64 + 1) as usize,
            };
            ix.truncate(take);
            ix
        }
    };
    let rings: usize = chosen.len();
    let asked: bool = match o {
        Opts::Off => false,
        Opts::Pick(v) => v.contains(&TCG.logic),
        Opts::Count(n) => *n > RINGS.len(),
        Opts::Random => game.is_some() && Rng::from_text(&format!("{seed} keyrings treasure")).below(2) == 1,
    };
    let whole: bool = asked && game.is_some();
    chosen.extend(game.filter(|_| asked));
    for i in &chosen {
        let c: &Open = &can[*i];
        base.put(c.at[0], c.item);
        for l in &c.at[1..] {
            base.put(*l, junk);
        }
    }
    let mut notes: Vec<String> = Vec::new();
    if rings > 0 {
        notes.push(format!(
            "Keyrings: {rings} of the dungeons hold one Small Key Ring in place of their Small Keys. A ring gives every Small Key of its dungeon at once, and the spots its other keys came from hold {JUNK}."
        ));
    }
    if whole {
        notes.push(format!(
            "Keyrings: the Treasure Chest Game holds one Small Key Ring in place of its six Small Keys. The ring opens all six doors at once, and the spots its other keys came from hold {JUNK}."
        ));
    }
    match o {
        Opts::Pick(v) => {
            for name in v.iter().filter(|n| !can.iter().any(|c| c.ring.logic == **n)) {
                notes.push(format!("Keyrings: {name} keeps its Small Keys, because not all of them are shuffled with these settings."));
            }
        }
        Opts::Count(n) => {
            if (*n).min(RINGS.len()) > nd {
                notes.push(format!("Keyrings: only {nd} dungeons have all of their Small Keys shuffled with these settings, so only they have a keyring."));
            }
            if asked && !whole {
                notes.push(format!("Keyrings: {} keeps its Small Keys, because not all of them are shuffled with these settings.", TCG.logic));
            }
        }
        _ => {}
    }
    Ok(notes)
}

pub fn prepare(seed: &SeedFile) -> SeedFile {
    let mut out: SeedFile = seed.clone();
    for v in out.placements.values_mut().chain(out.cold.values_mut()) {
        if let Some(r) = of_item(v) {
            *v = key_name(r.logic);
        }
    }
    for e in out.shops.values_mut() {
        if let Some(r) = of_item(&e.item) {
            e.item = key_name(r.logic);
        }
    }
    out
}

pub fn whole(seed: &SeedFile) -> SeedFile {
    let mut out: SeedFile = seed.clone();
    let on: BS<&'static str> = ON.with(|s| s.borrow().last().cloned().unwrap_or_default());
    for r in all().filter(|r| on.contains(r.data)) {
        let key: String = key_name(r.logic);
        for (loc, v) in out.placements.iter_mut() {
            if *v == key && !seed.cold.contains_key(loc) {
                *v = ring_name(r.logic);
            }
        }
        for (loc, e) in out.shops.iter_mut() {
            if e.item == key && !seed.cold.contains_key(loc) {
                e.item = ring_name(r.logic);
            }
        }
    }
    out
}

thread_local! {
    static ON: RefCell<Vec<BS<&'static str>>> = const { RefCell::new(Vec::new()) };
}

pub struct Scope(bool);

impl Drop for Scope {
    fn drop(&mut self) {
        if self.0 {
            ON.with(|s| {
                s.borrow_mut().pop();
            });
        }
    }
}

pub fn of_seed(seed: &SeedFile) -> BS<&'static str> {
    seed.placements.values().filter_map(|v| of_item(v)).map(|r| r.data).collect()
}

pub fn enter(seed: &SeedFile) -> Scope {
    let set: BS<&'static str> = of_seed(seed);
    if set.is_empty() {
        return Scope(false);
    }
    ON.with(|s| s.borrow_mut().push(set));
    Scope(true)
}

pub fn active() -> bool {
    ON.with(|s| s.borrow().last().is_some_and(|x| RINGS.iter().any(|r| x.contains(r.data))))
}

pub fn amount(data: &str) -> u32 {
    let on: bool = ON.with(|s| s.borrow().last().is_some_and(|x| x.contains(data)));
    match all().find(|r| r.data == data) {
        Some(r) if on => r.keys,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Value;
    use crate::slice::data::Data;
    use crate::slice::generate::{generate_data, GenOpts, Generated};
    use crate::slice::support::{plan, Plan};

    fn with(pairs: &[(&str, Value)]) -> Settings {
        let mut s: Settings = Settings::default();
        for (k, v) in pairs {
            s.set(k, v.clone()).unwrap();
        }
        s.finish().unwrap()
    }

    fn rings_in(g: &Generated) -> Vec<&'static Ring> {
        g.seed_file.placements.values().filter_map(|v| of_item(v)).collect()
    }

    #[test]
    fn the_settings_read_as_their_modes() {
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(read(&Settings::default(), &mut bad), Opts::Off);
        assert_eq!(read(&with(&[(MODE, Value::s("random"))]), &mut bad), Opts::Random);
        assert_eq!(read(&with(&[(MODE, Value::s("count")), (COUNT, Value::Int(3))]), &mut bad), Opts::Count(3));
        assert_eq!(read(&with(&[(MODE, Value::s("selection")), (PICK, Value::set(&["fire_temple", "gerudo_training_ground"]))]), &mut bad), Opts::Pick(vec!["Fire Temple", "Gerudo Training Ground"]));
        assert_eq!(read(&with(&[(MODE, Value::s("selection"))]), &mut bad), Opts::Off);
        assert!(bad.is_empty(), "{bad:?}");
        let p: Plan = plan(&with(&[(SMALL, Value::s("vanilla")), (MODE, Value::s("random"))])).unwrap();
        assert_eq!(p.rings, Opts::Off);
        assert!(!p.keys_roam());
        let q: Plan = plan(&with(&[(MODE, Value::s("random"))])).unwrap();
        assert!(q.keys_roam());
    }

    #[test]
    fn names_map_to_their_dungeons() {
        for r in &RINGS {
            assert_eq!(of_item(&ring_name(r.logic)), Some(r));
            assert_eq!(of_item(&key_name(r.logic)), None);
            assert!(crate::key_log::DUNGEONS.iter().any(|d| d.data == r.data && d.logic == r.logic), "{}", r.id);
        }
        assert_eq!(of_item("Small Key Ring (Thieves Hideout)"), None);
        assert_eq!(of_item("Small Key Ring (Ganons Castle)"), None);
        assert!(small(KIND) && small(KEY_KIND) && !small("BossKey"));
    }

    #[test]
    fn every_ring_is_a_data_item_worth_all_the_keys_of_its_dungeon() {
        let d: Data = Data::load().unwrap();
        let pr: crate::slice::generate::Prep = crate::slice::generate::prepare(&d, &with(&[(SMALL, Value::s("keysanity"))]), "ring counts", &[]).unwrap();
        let (plain, base, pk): (&World, &Placement, &crate::slice::pick::Pick) = (&pr.w, &pr.base, &pr.pk);
        assert!(plain.counts_as.iter().all(|c| c.is_none()));
        let on: Plan = plan(&with(&[(SMALL, Value::s("keysanity")), (MODE, Value::s("random"))])).unwrap();
        let w: &World = &crate::slice::logic::world_with(&d, &on.logic()).unwrap();
        let mut off: Vec<String> = Vec::new();
        for r in &RINGS {
            let key: &crate::slice::data::Item = d.item(&key_name(r.logic)).unwrap();
            let it: &crate::slice::data::Item = d.item(&ring_name(r.logic)).unwrap();
            assert_eq!(it.kind, KIND);
            assert_eq!((it.actor.as_ref(), it.dungeon.as_ref()), (key.actor.as_ref(), key.dungeon.as_ref()), "{}", r.id);
            let k: ItemId = w.item(&key.name).unwrap();
            let g: ItemId = w.item(&it.name).unwrap();
            assert_eq!(w.counts_as[g], Some((k, r.keys)));
            assert_eq!(as_key(w, g), k);
            let held: Vec<&str> = w.real.iter().filter(|l| base.get(**l) == Some(k)).map(|l| w.locs[*l].name.as_str()).collect();
            let free: usize = pk.free.iter().filter(|l| base.get(**l) == Some(k)).count();
            if (free as u32, held.len() as u32) != (r.keys, r.keys) {
                off.push(format!("{} has {free} shuffled of {held:?}, not {}", r.id, r.keys));
            }
        }
        assert!(off.is_empty(), "{off:#?}");
    }

    #[test]
    fn the_scope_sets_the_amount_of_the_ring_dungeons_only() {
        let s: Settings = with(&[]);
        let mut seed: SeedFile = SeedFile::new("x", &s, "g", Default::default()).unwrap();
        assert_eq!(amount("FireTemple"), 1);
        {
            let _none: Scope = enter(&seed);
            assert!(!active());
        }
        seed.placements.insert("A".to_string(), ring_name("Fire Temple"));
        seed.placements.insert("B".to_string(), key_name("Forest Temple"));
        {
            let _on: Scope = enter(&seed);
            assert!(active());
            assert_eq!(amount("FireTemple"), 8);
            assert_eq!(amount("ForestTemple"), 1);
            assert_eq!(amount("DekuTree"), 1);
            let plain: SeedFile = prepare(&seed);
            assert_eq!(plain.placements["A"], "Small Key (Fire Temple)");
            assert_eq!(plain.placements["B"], "Small Key (Forest Temple)");
            let _inner: Scope = enter(&plain);
            assert_eq!(amount("FireTemple"), 8);
        }
        assert_eq!(amount("FireTemple"), 1);
        assert!(!active());
    }

    fn made(d: &Data, s: &Settings, seed: &str) -> Generated {
        generate_data(d, s, seed, &GenOpts::default()).unwrap_or_else(|e| panic!("{seed}: {e}"))
    }

    fn check(d: &Data, g: &Generated, want: &[&'static Ring]) {
        let p: Plan = plan(&g.seed_file.settings().unwrap().settings).unwrap();
        let (w, pl): (World, Placement) = crate::slice::starts::rebuild(d, &g.seed_file).unwrap();
        assert!(crate::search::explore(&w, &pl, &[]).won());
        let own: bool = p.keys.small == crate::slice::support::Keep::Dungeon;
        for r in want {
            let ring: String = ring_name(r.logic);
            let key: String = key_name(r.logic);
            let at: Vec<&String> = g.seed_file.placements.iter().filter(|(_, v)| **v == ring).map(|(k, _)| k).collect();
            assert_eq!(at.len(), 1, "{}", r.id);
            assert!(!g.seed_file.placements.values().any(|v| *v == key), "{}", r.id);
            if own {
                let l: LocId = w.loc(at[0]).unwrap();
                assert_eq!(w.regions[w.locs[l].region].dungeon.as_deref(), Some(r.logic), "{} at {}", r.id, at[0]);
            }
        }
        for r in RINGS.iter().filter(|r| !want.contains(r)) {
            assert!(!g.seed_file.placements.values().any(|v| *v == ring_name(r.logic)), "{}", r.id);
        }
    }

    #[test]
    fn the_modes_put_rings_in_the_pool() {
        let d: Data = Data::load().unwrap();
        let all: Vec<&'static Ring> = RINGS.iter().collect();
        for small in ["dungeon", "keysanity"] {
            let s: Settings = with(&[(SMALL, Value::s(small)), (MODE, Value::s("count")), (COUNT, Value::Int(7))]);
            let g: Generated = made(&d, &s, &format!("rings all {small}"));
            check(&d, &g, &all);
            assert!(g.report.contains("Keyrings: 7 of the dungeons"), "{}", g.report);
        }
        let s: Settings = with(&[(SMALL, Value::s("any_dungeon")), (MODE, Value::s("selection")), (PICK, Value::set(&["water_temple", "bottom_of_the_well"]))]);
        let g: Generated = made(&d, &s, "rings picked");
        check(&d, &g, &[&RINGS[2], &RINGS[5]]);
        let s: Settings = with(&[(MODE, Value::s("count")), (COUNT, Value::Int(3))]);
        let g: Generated = made(&d, &s, "rings three");
        let got: Vec<&'static Ring> = rings_in(&g);
        assert_eq!(got.len(), 3);
        check(&d, &g, &got);
        let mut sizes: BS<usize> = BS::new();
        for n in 0..6 {
            let g: Generated = made(&d, &with(&[(MODE, Value::s("random"))]), &format!("rings random {n}"));
            let got: Vec<&'static Ring> = rings_in(&g);
            check(&d, &g, &got);
            sizes.insert(got.len());
        }
        assert!(sizes.len() > 1, "{sizes:?}");
        let off: Generated = made(&d, &with(&[]), "rings off");
        assert!(rings_in(&off).is_empty());
    }

    fn dump() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if p.is_dir() {
            Some(p)
        } else {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            None
        }
    }

    fn adds(out: &std::path::Path, rf: &mut crate::romfs::Romfs) -> Vec<(String, String, i32)> {
        use crate::bfevfl::{Bf, Val};
        let mut v: Vec<(String, String, i32)> = Vec::new();
        for e in std::fs::read_dir(out.join("Event/EventFlow")).unwrap() {
            let p: std::path::PathBuf = e.unwrap().path();
            let Ok(bf) = Bf::parse(&rf.zs.decompress(&std::fs::read(&p).unwrap()).unwrap()) else {
                continue;
            };
            for ev in bf.flows.iter().flat_map(|f| f.events.iter()) {
                let Some(c) = ev.kind.params() else {
                    continue;
                };
                let (Some(Val::Str(n)), Some(Val::Int(x))) = (c.get("GameDataName"), c.get("Value")) else {
                    continue;
                };
                let Some(rest) = n.strip_prefix("DungeonInfo.") else {
                    continue;
                };
                if let Some(d) = rest.strip_suffix(".SmallKeyNum").or_else(|| rest.strip_suffix(".SmallKeyTotalNum")) {
                    v.push((d.to_string(), p.file_name().unwrap().to_string_lossy().to_string(), *x));
                }
            }
        }
        v
    }

    fn english(out: &std::path::Path, rf: &mut crate::romfs::Romfs, label: &str) -> String {
        let p: std::path::PathBuf = std::fs::read_dir(out.join("Mals")).unwrap().map(|e| e.unwrap().path()).find(|p| p.file_name().unwrap().to_string_lossy().starts_with("USen")).unwrap();
        let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&rf.zs.decompress(&std::fs::read(&p).unwrap()).unwrap()).unwrap();
        let m: crate::msbt::Msbt = crate::msbt::parse(&crate::sarc::get(&es, crate::dungeon_text::FILE).unwrap().data).unwrap();
        crate::msbt::to_markup(&m.text(label).unwrap())
    }

    #[test]
    fn a_built_mod_credits_every_key_of_a_ring_dungeon() {
        let Some(root) = dump() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let picked: [&str; 4] = ["fire_temple", "shadow_temple", "bottom_of_the_well", "gerudo_training_ground"];
        for small in ["dungeon", "keysanity"] {
            let s: Settings = with(&[(SMALL, Value::s(small)), (MODE, Value::s("selection")), (PICK, Value::set(&picked))]);
            let g: Generated = made(&d, &s, &format!("rings build {small}"));
            let want: Vec<&'static Ring> = RINGS.iter().filter(|r| picked.contains(&r.id)).collect();
            check(&d, &g, &want);
            let load: std::path::PathBuf = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/key_rings_mods");
            let b: crate::slice::edit::Built = crate::slice::edit::build(&g.seed_file, &root, &load, &format!("OOTRR Key Rings {small}")).unwrap_or_else(|e| panic!("{small}: {e}"));
            let out: std::path::PathBuf = b.root.join("romfs");
            let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&root).unwrap();
            let got: Vec<(String, String, i32)> = adds(&out, &mut rf);
            let castle: Vec<&(String, String, i32)> = got.iter().filter(|x| x.0 == "InsideGanonCastle").collect();
            assert!(!castle.is_empty() && castle.iter().all(|x| x.2 == 1), "{small}: {castle:?}");
            for r in &RINGS {
                let n: i32 = if picked.contains(&r.id) { r.keys as i32 } else { 1 };
                let mine: Vec<&(String, String, i32)> = got.iter().filter(|x| x.0 == r.data).collect();
                assert!(mine.len() >= 2, "{small} {}: {mine:?}", r.id);
                assert!(mine.iter().all(|x| x.2 == n), "{small} {}: {mine:?}", r.id);
            }
            crate::key_colors::whole::rings(&root, &out, &d, &g.seed_file.placements, small == "keysanity");
            assert!(english(&out, &mut rf, "OOTRR_SmallKey_FireTemple").contains("Small Key Ring"));
            assert!(!english(&out, &mut rf, "OOTRR_SmallKey_ForestTemple").contains("Ring"));
            assert_eq!(amount("FireTemple"), 1);
        }
    }

    #[test]
    fn a_full_shuffle_with_shops_skulltulas_and_traps_builds_with_rings() {
        let Some(root) = dump() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let full: crate::settings::presets::Preset = crate::settings::presets::builtin().unwrap().into_iter().find(|p| p.id == "full_shuffle").unwrap();
        let mut s: Settings = full.apply(&Settings::default()).unwrap();
        for (k, v) in [
            (SMALL, Value::s("keysanity")),
            (MODE, Value::s("count")),
            (COUNT, Value::Int(RINGS.len() as i64)),
            (crate::shops::plan::SETTING, Value::s("deals_4")),
            (crate::slice::skulls::SETTING, Value::s("all")),
            (crate::frost::SETTING, Value::Bool(true)),
            (crate::frost::COUNT, Value::Int(crate::frost::MAX)),
        ] {
            s.set(k, v).unwrap();
        }
        let s: Settings = s.finish().unwrap();
        let o: GenOpts = GenOpts { spoiler: true, extras: true, ..GenOpts::default() };
        let g: Generated = generate_data(&d, &s, "rings full shuffle", &o).unwrap();
        let all: Vec<&'static Ring> = RINGS.iter().collect();
        check(&d, &g, &all);
        assert!(g.spoiler.as_deref().is_some_and(|t| t.contains("Small Key Ring (Fire Temple)")));
        let load: std::path::PathBuf = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/key_rings_mods");
        let b: crate::slice::edit::Built = crate::slice::edit::build(&g.seed_file, &root, &load, "OOTRR Key Rings Full").unwrap();
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&root).unwrap();
        let got: Vec<(String, String, i32)> = adds(&b.root.join("romfs"), &mut rf);
        for r in &RINGS {
            let mine: Vec<&(String, String, i32)> = got.iter().filter(|x| x.0 == r.data).collect();
            assert!(mine.len() >= 2 && mine.iter().all(|x| x.2 == r.keys as i32), "{}: {mine:?}", r.id);
        }
    }

    #[test]
    fn a_ring_counts_as_every_key_in_the_logic() {
        let d: Data = Data::load().unwrap();
        let p: Plan = plan(&with(&[(SMALL, Value::s("keysanity")), (MODE, Value::s("count"))])).unwrap();
        let w: World = crate::slice::logic::world_with(&d, &p.logic()).unwrap();
        let mut s: crate::search::Search = crate::search::Search::new(&w);
        let k: ItemId = w.item("Small Key (Fire Temple)").unwrap();
        let g: ItemId = w.item("Small Key Ring (Fire Temple)").unwrap();
        assert_eq!(s.cnt[k], 0);
        s.add(g, 1);
        assert_eq!((s.cnt[g], s.cnt[k]), (1, 8));
        s.remove(g);
        assert_eq!((s.cnt[g], s.cnt[k]), (0, 0));
    }

    const DEFAULT_STRING: &str = "OOTRR1-EYAQCJYBAEZQCAKOAEBGSAIAQ4AQCAH2AEAQB35B";
    const OLD_COUNT_7: &str = "OOTRR1-EYAQCJYBAEZQCAKOAEBGSAIAQ4AQCAH2AEAQBBACAEBLTDA";
    const OLD_COUNT_6: &str = "OOTRR1-EYAQCJYBAEZQCAKOAEBGSAIAQ4AQCAH2AEAQBBACAEBIKAQBBQIGE";
    const OLD_SELECTION: &str = "OOTRR1-EYAQCJYBAEZQCAKOAEBGSAIAQ4AQCAH2AEAQBBACAEBYMAQDAIAQMMJI";
    const CARRIES_8: &str = "OOTRR1-EYAQCJYBAEZQCAKOAEBGSAIAQ4AQCAH2AEAQBBACAEBIKAQBCCO6G";
    const CARRIES_9: &str = "OOTRR1-EYAQCJYBAEZQCAKOAEBGSAIAQ4AQCAH2AEAQBBACAEBIKAQBCKD7M";

    #[test]
    fn default_settings_keep_their_string_and_read_as_off() {
        let s: Settings = Settings::default();
        assert_eq!(s.encode().unwrap(), DEFAULT_STRING);
        let l: crate::settings::Loaded = Settings::decode(DEFAULT_STRING).unwrap();
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(read(&s, &mut bad), Opts::Off);
        assert_eq!(read(&l.settings, &mut bad), Opts::Off);
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn an_old_count_string_decodes_to_the_same_count_with_no_warning() {
        for (t, n) in [(OLD_COUNT_7, 7), (OLD_COUNT_6, 6)] {
            let l: crate::settings::Loaded = Settings::decode(t).unwrap();
            assert!(l.warnings.is_empty(), "{t}: {:?}", l.warnings);
            assert_eq!(l.settings.text(MODE).unwrap(), "count", "{t}");
            assert_eq!(l.settings.int(COUNT).unwrap(), n as i64, "{t}");
            assert_eq!(l.settings.encode().unwrap(), t);
            let mut bad: Vec<String> = Vec::new();
            assert_eq!(read(&l.settings, &mut bad), Opts::Count(n), "{t}");
            assert!(bad.is_empty(), "{bad:?}");
        }
    }

    #[test]
    fn an_old_selection_string_decodes_to_the_same_two_dungeons() {
        let l: crate::settings::Loaded = Settings::decode(OLD_SELECTION).unwrap();
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        assert_eq!(l.settings.text(MODE).unwrap(), "selection");
        assert_eq!(l.settings.items(PICK).unwrap().to_vec(), vec!["fire_temple".to_string(), "gerudo_training_ground".to_string()]);
        assert_eq!(l.settings.encode().unwrap(), OLD_SELECTION);
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(read(&l.settings, &mut bad), Opts::Pick(vec!["Fire Temple", "Gerudo Training Ground"]));
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn a_count_of_eight_reads_as_count_eight() {
        let mut s: Settings = Settings::default();
        s.set(MODE, Value::s("count")).unwrap();
        let set: Result<(), String> = s.set(COUNT, Value::Int(8)).map_err(|e| e.to_string());
        assert_eq!(set, Ok(()));
        let s: Settings = s.finish().unwrap();
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(read(&s, &mut bad), Opts::Count(8));
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(Settings::decode(&s.encode().unwrap()).unwrap().settings, s);
    }

    #[test]
    fn a_string_that_carries_eight_decodes_to_eight_with_no_warning() {
        let l: crate::settings::Loaded = Settings::decode(CARRIES_8).unwrap();
        assert_eq!(l.warnings, Vec::<String>::new());
        assert_eq!(l.settings.text(MODE).unwrap(), "count");
        assert_eq!(l.settings.int(COUNT).unwrap(), 8);
        assert_eq!(l.settings.encode().unwrap(), CARRIES_8);
    }

    #[test]
    fn a_string_that_carries_nine_decodes_with_a_warning_and_the_default_seven() {
        let l: crate::settings::Loaded = Settings::decode(CARRIES_9).unwrap();
        assert_eq!(l.warnings.len(), 1, "{:?}", l.warnings);
        assert!(l.warnings[0].contains(COUNT), "{:?}", l.warnings);
        assert_eq!(l.settings.text(MODE).unwrap(), "count");
        assert_eq!(l.settings.int(COUNT).unwrap(), 7);
        let mut s: Settings = Settings::default();
        assert!(s.set(COUNT, Value::Int(9)).is_err());
    }

    #[test]
    fn a_ticked_treasure_chest_game_reads_as_its_pick() {
        let mut s: Settings = Settings::default();
        s.set(MODE, Value::s("selection")).unwrap();
        let set: Result<(), String> = s.set(PICK, Value::set(&["treasure_chest_game"])).map_err(|e| e.to_string());
        assert_eq!(set, Ok(()));
        let s: Settings = s.finish().unwrap();
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(read(&s, &mut bad), Opts::Pick(vec!["Treasure Chest Game"]));
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn the_dungeon_list_has_eight_options_ending_with_the_treasure_chest_game_and_the_count_goes_to_eight() {
        let sch: &crate::settings::Schema = crate::settings::schema();
        let ids: Vec<&str> = sch.get(PICK).unwrap().choices.iter().map(|c| c.id.as_str()).collect();
        let dungeons: Vec<&str> = RINGS.iter().map(|r| r.id).collect();
        assert_eq!(ids.len(), 8, "{ids:?}");
        assert_eq!(ids.last().copied(), Some("treasure_chest_game"));
        assert_eq!(ids[..7].to_vec(), dungeons);
        let n: &Setting = sch.get(COUNT).unwrap();
        assert_eq!((&n.default, n.min, n.max), (&Value::Int(7), 1, 8));
        assert_eq!((sch.get(MODE).unwrap().num, n.num, sch.get(PICK).unwrap().num), (260, 261, 262));
    }

    #[test]
    fn the_tip_says_the_treasure_chest_game_can_have_a_ring_when_its_keys_are_shuffled() {
        let lines: Vec<&str> = TIP.split(['.', '\n']).collect();
        assert!(!TIP.contains("Gerudo Fortress, the Treasure Chest Game and Ganon's Castle"), "{TIP}");
        let game: Vec<&&str> = lines.iter().filter(|l| l.contains("Treasure Chest Game")).collect();
        assert!(!game.is_empty(), "{TIP}");
        assert!(game.iter().any(|l| l.contains("shuffled")), "{game:?}");
        assert!(game.iter().all(|l| !l.contains("no ring")), "{game:?}");
        let none: Vec<&&str> = lines.iter().filter(|l| l.contains("no ring") || l.contains("none")).collect();
        assert!(none.iter().any(|l| l.contains("Gerudo Fortress")), "{TIP}");
        assert!(none.iter().any(|l| l.contains("Ganon's Castle")), "{TIP}");
        assert!(TIP.ends_with("Untested in game."), "{TIP}");
        assert!(!TIP.contains(';') && !TIP.contains('\u{2014}'), "{TIP}");
    }

    #[test]
    fn only_a_dungeon_ring_counts_as_dungeons() {
        assert!(!Opts::Off.dungeons());
        assert!(!Opts::Pick(vec!["Treasure Chest Game"]).dungeons());
        assert!(Opts::Pick(vec!["Fire Temple", "Treasure Chest Game"]).dungeons());
        assert!(Opts::Random.dungeons());
        assert!(Opts::Count(1).dungeons());
    }

    #[test]
    fn all_yields_the_seven_dungeon_rings_then_the_treasure_chest_game() {
        let got: Vec<&'static Ring> = all().collect();
        let dungeons: Vec<&Ring> = RINGS.iter().collect();
        assert_eq!(RINGS.len(), 7);
        assert_eq!(got.len(), 8);
        assert_eq!(got[..7].to_vec(), dungeons);
        assert_eq!(*got[7], TCG);
        assert_eq!((TCG.id, TCG.label, TCG.logic, TCG.data, TCG.keys), ("treasure_chest_game", "Treasure Chest Game", "Treasure Chest Game", "Market", 6));
        assert_eq!(TCG.data, crate::slice::tcg_keys::PACK_TAG);
        assert!(RINGS.iter().all(|r| *r != TCG));
    }

    use crate::slice::tcg_keys::KEY_ITEM;
    use crate::slice::treasure as tr;

    const GAME_RING: &str = "Small Key Ring (Treasure Chest Game)";
    const VANILLA_KEY: &str = "(vanilla Small Key (Treasure Chest Game))";
    const ONLY_GAME: [&str; 1] = ["treasure_chest_game"];
    const SHORT_NOTE: &str = "Keyrings: only 0 dungeons have all of their Small Keys shuffled with these settings, so only they have a keyring.";

    fn game(v: &str, small: &str, rings: &[(&'static str, Value)]) -> Settings {
        let mut all: Vec<(&str, Value)> = vec![(tr::SETTING, Value::s(v)), (SMALL, Value::s(small))];
        all.extend_from_slice(rings);
        with(&all)
    }

    fn picked(ids: &[&str]) -> [(&'static str, Value); 2] {
        [(MODE, Value::s("selection")), (PICK, Value::set(ids))]
    }

    fn counted(n: i64) -> [(&'static str, Value); 2] {
        [(MODE, Value::s("count")), (COUNT, Value::Int(n))]
    }

    fn random() -> [(&'static str, Value); 1] {
        [(MODE, Value::s("random"))]
    }

    fn spoiled(d: &Data, s: &Settings, seed: &str) -> Generated {
        generate_data(d, s, seed, &GenOpts { spoiler: true, ..GenOpts::default() }).unwrap_or_else(|e| panic!("{seed}: {e}"))
    }

    fn file_spots(g: &Generated, item: &str) -> Vec<String> {
        let f: &SeedFile = &g.seed_file;
        let mut out: Vec<String> = f.placements.iter().chain(f.cold.iter()).filter(|(_, v)| v.as_str() == item).map(|(k, _)| k.clone()).collect();
        out.extend(f.shops.iter().filter(|(_, e)| e.item == item).map(|(k, _)| k.clone()));
        out.sort();
        out.dedup();
        out
    }

    fn listed(t: &str, item: &str) -> usize {
        let a: usize = t.find("Randomized chests\n").unwrap();
        let b: usize = t.find("\nPlaythrough,").unwrap();
        t[a..b].lines().filter(|l| l.contains(&format!(": {item} (vanilla "))).count()
    }

    /// The spoiler without its "Loot pool changes" section, which rightly lists the six keys a
    /// keyring replaces under "Removed".
    fn outside_loot_pool(t: &str) -> String {
        match (t.find("Loot pool changes\n"), t.find("\nTotal Heart Pool")) {
            (Some(a), Some(b)) if a < b => format!("{}{}", &t[..a], &t[b..]),
            _ => t.to_string(),
        }
    }

    fn named(t: &str, item: &str) -> usize {
        outside_loot_pool(t).replace(VANILLA_KEY, "").matches(item).count()
    }

    fn dungeon_rings(g: &Generated) -> Vec<&'static str> {
        RINGS.iter().filter(|r| g.seed_file.placements.values().any(|v| *v == ring_name(r.logic))).map(|r| r.id).collect()
    }

    fn notes(g: &Generated) -> Vec<String> {
        g.report.lines().filter(|l| l.starts_with("Keyrings:")).map(|l| l.to_string()).collect()
    }

    fn beatable(d: &Data, g: &Generated) -> bool {
        let (w, pl): (World, Placement) = crate::slice::starts::rebuild(d, &g.seed_file).unwrap();
        crate::search::explore(&w, &pl, &[]).won()
    }

    #[test]
    fn the_treasure_chest_game_ring_is_a_data_item_with_the_actor_of_its_key() {
        let d: Data = Data::load().unwrap();
        let key: &crate::slice::data::Item = d.item(KEY_ITEM).unwrap();
        let it: &crate::slice::data::Item = d.item(GAME_RING).unwrap();
        let first: Option<&str> = d.items.iter().find(|i| i.actor.as_deref() == Some(crate::slice::tcg_keys::KEY_ACTOR)).map(|i| i.name.as_str());
        assert_eq!(first, Some(KEY_ITEM));
        assert_eq!(it.kind, "TCGSmallKeyRing");
        assert_eq!(key.actor.as_deref(), Some(crate::slice::tcg_keys::KEY_ACTOR));
        assert_eq!(it.actor, key.actor);
    }

    #[test]
    fn the_treasure_chest_game_ring_name_maps_to_its_ring_and_the_hideout_and_castle_names_to_none() {
        assert_eq!(of_item("Small Key Ring (Thieves Hideout)"), None);
        assert_eq!(of_item("Small Key Ring (Ganons Castle)"), None);
        assert_eq!(of_item(KEY_ITEM), None);
        assert_eq!(of_item(GAME_RING), Some(&TCG));
    }

    #[test]
    fn the_treasure_chest_game_ring_counts_as_six_keys_in_the_logic() {
        let d: Data = Data::load().unwrap();
        let p: Plan = plan(&game(tr::KEYS, "keysanity", &counted(7))).unwrap();
        assert!(p.logic().contains(&(LOGIC_KEY, LOGIC_ON)));
        let w: World = crate::slice::logic::world_with(&d, &p.logic()).unwrap();
        let k: ItemId = w.item(KEY_ITEM).unwrap();
        let g: ItemId = w.item(GAME_RING).unwrap();
        assert_eq!(w.counts_as[g], Some((k, 6)));
        let mut s: crate::search::Search = crate::search::Search::new(&w);
        assert_eq!(s.cnt[k], 0);
        s.add(g, 1);
        assert_eq!((s.cnt[g], s.cnt[k]), (1, 6));
        s.remove(g);
        assert_eq!((s.cnt[g], s.cnt[k]), (0, 0));
    }

    #[test]
    fn the_counts_and_the_scope_cover_the_treasure_chest_game_ring() {
        assert!(counts().contains(&(GAME_RING.to_string(), KEY_ITEM.to_string(), 6)), "{:?}", counts());
        let mut seed: SeedFile = SeedFile::new("x", &with(&[]), "g", Default::default()).unwrap();
        seed.placements.insert("A".to_string(), GAME_RING.to_string());
        assert_eq!(amount(TCG.data), 1);
        assert_eq!(shown(KEY_ITEM), None);
        {
            let _on: Scope = enter(&seed);
            assert!(!active());
            assert_eq!(amount("FireTemple"), 1);
            assert_eq!(amount(TCG.data), 6);
            assert_eq!(shown(KEY_ITEM), Some(GAME_RING.to_string()));
        }
        assert_eq!(amount(TCG.data), 1);
        assert!(!active());
    }

    #[test]
    fn a_selected_treasure_chest_game_ring_takes_the_place_of_its_six_keys_in_a_beatable_seed() {
        let d: Data = Data::load().unwrap();
        let g: Generated = made(&d, &game(tr::KEYS, "keysanity", &picked(&ONLY_GAME)), "game ring picked");
        let o: Generated = made(&d, &game(tr::KEYS, "keysanity", &[]), "game ring picked");
        let held = |x: &Generated| file_spots(x, KEY_ITEM).len() + file_spots(x, GAME_RING).len();
        let mut moved: std::collections::BTreeMap<&str, i64> = std::collections::BTreeMap::new();
        for v in g.seed_file.placements.values() {
            *moved.entry(v.as_str()).or_default() += 1;
        }
        for v in o.seed_file.placements.values() {
            *moved.entry(v.as_str()).or_default() -= 1;
        }
        let lost: Vec<(&str, i64)> = moved.iter().filter(|(_, n)| **n < 0).map(|(k, n)| (*k, *n)).collect();
        let gained: i64 = moved.values().filter(|n| **n > 0).sum();
        assert_eq!(file_spots(&o, KEY_ITEM).len(), 6);
        assert_eq!(file_spots(&g, GAME_RING).len(), 1);
        assert_eq!(file_spots(&g, KEY_ITEM), Vec::<String>::new());
        assert!(beatable(&d, &g));
        assert_eq!((held(&o), held(&g)), (6, 1));
        assert_eq!(g.seed_file.placements.len(), o.seed_file.placements.len());
        assert_eq!(lost, vec![(KEY_ITEM, -6)]);
        assert_eq!(moved.get(GAME_RING).copied(), Some(1));
        assert_eq!(gained, 6, "{moved:?}");
        assert_eq!(dungeon_rings(&g), Vec::<&str>::new());
        assert!(g.report.lines().any(|l| l.starts_with("Keyrings: the Treasure Chest Game holds one Small Key Ring")), "{}", g.report);
    }

    fn picked_ring_seeds(start: usize) {
        let d: Data = Data::load().unwrap();
        let s: Settings = game(tr::KEYS, "keysanity", &picked(&ONLY_GAME));
        for n in start..start + 5 {
            let g: Generated = spoiled(&d, &s, &format!("game ring spoiler {n}"));
            let t: &str = g.spoiler.as_deref().unwrap();
            assert_eq!(listed(t, GAME_RING), 1, "seed {n}");
            assert_eq!(named(t, KEY_ITEM), 0, "seed {n}");
            assert_eq!(file_spots(&g, GAME_RING).len(), 1, "seed {n}");
            assert_eq!(file_spots(&g, KEY_ITEM), Vec::<String>::new(), "seed {n}");
        }
    }

    parts!(
        picked_ring_seeds,
        a_picked_game_ring_is_placed_once_and_no_single_key_in_seeds_0_to_4 = 0,
        a_picked_game_ring_is_placed_once_and_no_single_key_in_seeds_5_to_9 = 5,
        a_picked_game_ring_is_placed_once_and_no_single_key_in_seeds_10_to_14 = 10,
        a_picked_game_ring_is_placed_once_and_no_single_key_in_seeds_15_to_19 = 15
    );

    fn counted_dungeons(n: i64) {
        let d: Data = Data::load().unwrap();
        for x in ["a", "b", "c"] {
            let seed: String = format!("game ring count {x}");
            let on: Generated = made(&d, &game(tr::KEYS, "keysanity", &counted(n)), &seed);
            let off: Generated = made(&d, &game(tr::OFF, "keysanity", &counted(n)), &seed);
            assert_eq!(dungeon_rings(&off).len(), n as usize, "{seed}");
            assert_eq!(dungeon_rings(&on), dungeon_rings(&off), "{seed}");
            assert_eq!(file_spots(&on, GAME_RING), Vec::<String>::new(), "{seed}");
            assert_eq!(file_spots(&on, KEY_ITEM).len(), 6, "{seed}");
        }
    }

    parts!(
        counted_dungeons,
        a_count_of_one_picks_the_same_dungeon_with_the_game_keys_on_and_no_game_ring = 1,
        a_count_of_two_picks_the_same_dungeons_with_the_game_keys_on_and_no_game_ring = 2,
        a_count_of_three_picks_the_same_dungeons_with_the_game_keys_on_and_no_game_ring = 3,
        a_count_of_four_picks_the_same_dungeons_with_the_game_keys_on_and_no_game_ring = 4,
        a_count_of_five_picks_the_same_dungeons_with_the_game_keys_on_and_no_game_ring = 5,
        a_count_of_six_picks_the_same_dungeons_with_the_game_keys_on_and_no_game_ring = 6,
        a_count_of_seven_picks_the_same_dungeons_with_the_game_keys_on_and_no_game_ring = 7
    );

    #[test]
    fn a_count_of_seven_with_too_few_dungeons_places_no_game_ring_and_keeps_the_shortfall_note() {
        let d: Data = Data::load().unwrap();
        let mut rings: Vec<(&'static str, Value)> = counted(7).to_vec();
        rings.push(("shuffle_chests", Value::s("overworld")));
        let g: Generated = made(&d, &game(tr::KEYS, "dungeon", &rings), "game ring short");
        assert_eq!(dungeon_rings(&g), Vec::<&str>::new());
        assert_eq!(file_spots(&g, GAME_RING), Vec::<String>::new());
        assert_eq!(file_spots(&g, KEY_ITEM).len(), 6);
        assert_eq!(notes(&g), vec![SHORT_NOTE.to_string()]);
    }

    fn random_dungeons(start: usize) {
        let d: Data = Data::load().unwrap();
        for n in start..start + 5 {
            let seed: String = format!("game ring random {n}");
            let on: Generated = made(&d, &game(tr::KEYS, "keysanity", &random()), &seed);
            let off: Generated = made(&d, &game(tr::OFF, "keysanity", &random()), &seed);
            assert_eq!(dungeon_rings(&on), dungeon_rings(&off), "{seed}");
        }
    }

    parts!(
        random_dungeons,
        random_picks_the_same_dungeons_with_the_game_keys_on_in_seeds_0_to_4 = 0,
        random_picks_the_same_dungeons_with_the_game_keys_on_in_seeds_5_to_9 = 5,
        random_picks_the_same_dungeons_with_the_game_keys_on_in_seeds_10_to_14 = 10,
        random_picks_the_same_dungeons_with_the_game_keys_on_in_seeds_15_to_19 = 15
    );

    #[test]
    fn over_twenty_random_seeds_the_game_ring_is_placed_in_some_and_not_in_others() {
        let d: Data = Data::load().unwrap();
        let s: Settings = game(tr::KEYS, "keysanity", &random());
        let mut with_ring: usize = 0;
        for n in 0..20 {
            let g: Generated = made(&d, &s, &format!("game ring random {n}"));
            let at: usize = file_spots(&g, GAME_RING).len();
            assert!(at <= 1, "seed {n}");
            with_ring += at;
        }
        println!("seeds with the game ring: {with_ring} of 20");
        assert!(with_ring > 0 && with_ring < 20, "{with_ring} of 20");
    }

    #[test]
    fn the_game_ring_alone_does_not_make_dungeon_small_keys_roam() {
        let d: Data = Data::load().unwrap();
        let s: Settings = game(tr::KEYS, "dungeon", &picked(&ONLY_GAME));
        let spot: &str = crate::slice::pickups::KEY_SPOTS[0];
        let free = |s: &Settings| -> bool {
            let pr: crate::slice::generate::Prep = crate::slice::generate::prepare(&d, s, "game ring alone", &[]).unwrap();
            pr.pk.free.iter().any(|l| pr.w.locs[*l].name == spot)
        };
        assert!(free(&game(tr::KEYS, "keysanity", &[])));
        assert!(!free(&game(tr::KEYS, "dungeon", &[])));
        assert!(!free(&s));
        assert!(!plan(&s).unwrap().keys_roam());
    }

    #[test]
    fn the_game_ring_alone_turns_the_ring_logic_on_and_paints_no_dungeon_ring() {
        let d: Data = Data::load().unwrap();
        let s: Settings = game(tr::KEYS, "dungeon", &picked(&ONLY_GAME));
        let p: Plan = plan(&s).unwrap();
        assert!(p.logic().contains(&(LOGIC_KEY, LOGIC_ON)));
        let g: Generated = made(&d, &s, "game ring alone");
        assert_eq!(file_spots(&g, GAME_RING).len(), 1);
        let _on: Scope = enter(&g.seed_file);
        assert_eq!(crate::key_colors::Colors::new(&p.keys).rings, 0);
    }

    fn either(k: usize) {
        let d: Data = Data::load().unwrap();
        let must: bool = k / 8 == 0;
        let small: &str = ["keysanity", "dungeon"][(k / 4) % 2];
        let s: Settings = if must { game(tr::KEYS, small, &counted(8)) } else { game(tr::KEYS, small, &random()) };
        let mut outside: usize = 0;
        for n in (k % 4) * 5..(k % 4) * 5 + 5 {
            let g: Generated = spoiled(&d, &s, &format!("game ring either {n}"));
            let t: &str = g.spoiler.as_deref().unwrap();
            let pair: (usize, usize) = (listed(t, GAME_RING), listed(t, KEY_ITEM));
            let at: Vec<String> = file_spots(&g, GAME_RING);
            assert!(pair == (1, 0) || pair == (0, 6), "seed {n} {small}: {pair:?}");
            assert_eq!((at.len(), file_spots(&g, KEY_ITEM).len()), pair, "seed {n} {small}");
            assert!(named(t, KEY_ITEM) == 0 || outside_loot_pool(t).matches(GAME_RING).count() == 0, "seed {n} {small}: the spoiler names both");
            assert!(pair.0 == 1 || !must, "seed {n} {small}: {pair:?}");
            let (w, _): (World, Placement) = crate::slice::starts::rebuild(&d, &g.seed_file).unwrap();
            outside += at.iter().filter(|l| w.regions[w.locs[w.loc(l).unwrap()].region].dungeon.is_none()).count();
        }
        assert!(outside > 0 || !must, "{small}: the ring was in a dungeon in every seed");
    }

    parts!(
        either,
        count_eight_places_the_game_ring_and_no_single_key_in_seeds_0_to_4 = 0,
        count_eight_places_the_game_ring_and_no_single_key_in_seeds_5_to_9 = 1,
        count_eight_places_the_game_ring_and_no_single_key_in_seeds_10_to_14 = 2,
        count_eight_places_the_game_ring_and_no_single_key_in_seeds_15_to_19 = 3,
        count_eight_with_own_dungeon_keys_places_the_game_ring_anywhere_in_seeds_0_to_4 = 4,
        count_eight_with_own_dungeon_keys_places_the_game_ring_anywhere_in_seeds_5_to_9 = 5,
        count_eight_with_own_dungeon_keys_places_the_game_ring_anywhere_in_seeds_10_to_14 = 6,
        count_eight_with_own_dungeon_keys_places_the_game_ring_anywhere_in_seeds_15_to_19 = 7,
        random_places_the_game_ring_or_six_keys_and_never_both_in_seeds_0_to_4 = 8,
        random_places_the_game_ring_or_six_keys_and_never_both_in_seeds_5_to_9 = 9,
        random_places_the_game_ring_or_six_keys_and_never_both_in_seeds_10_to_14 = 10,
        random_places_the_game_ring_or_six_keys_and_never_both_in_seeds_15_to_19 = 11,
        random_with_own_dungeon_keys_places_the_game_ring_or_six_keys_and_never_both_in_seeds_0_to_4 = 12,
        random_with_own_dungeon_keys_places_the_game_ring_or_six_keys_and_never_both_in_seeds_5_to_9 = 13,
        random_with_own_dungeon_keys_places_the_game_ring_or_six_keys_and_never_both_in_seeds_10_to_14 = 14,
        random_with_own_dungeon_keys_places_the_game_ring_or_six_keys_and_never_both_in_seeds_15_to_19 = 15
    );

    #[test]
    fn a_count_of_eight_places_all_seven_dungeon_rings_and_the_game_ring() {
        let d: Data = Data::load().unwrap();
        let g: Generated = made(&d, &game(tr::KEYS, "keysanity", &counted(8)), "game ring eight");
        let all: Vec<&'static Ring> = RINGS.iter().collect();
        check(&d, &g, &all);
        assert!(g.report.contains("Keyrings: 7 of the dungeons"), "{}", g.report);
        assert_eq!(file_spots(&g, GAME_RING).len(), 1);
        assert_eq!(file_spots(&g, KEY_ITEM), Vec::<String>::new());
    }

    #[test]
    fn a_ticked_game_does_nothing_while_its_keys_are_not_shuffled() {
        let d: Data = Data::load().unwrap();
        for v in [tr::OFF, tr::REWARD] {
            let s: Settings = game(v, "dungeon", &picked(&ONLY_GAME));
            let g: Generated = made(&d, &s, "game ring unshuffled");
            let o: Generated = made(&d, &game(v, "dungeon", &picked(&[])), "game ring unshuffled");
            assert_eq!(g.seed_file.placements, o.seed_file.placements, "{v}");
            assert_eq!(g.seed_file.cold, o.seed_file.cold, "{v}");
            assert_eq!(g.seed_file.shops, o.seed_file.shops, "{v}");
            let p: Plan = plan(&s).unwrap();
            assert!(!p.logic().iter().any(|(k, _)| *k == LOGIC_KEY), "{v}");
            assert!(!p.keys_roam(), "{v}");
            assert_eq!(p.rings, Opts::Off, "{v}");
        }
    }

    #[test]
    fn a_ticked_game_beside_a_dungeon_leaves_only_the_dungeon_while_its_keys_are_not_shuffled() {
        let d: Data = Data::load().unwrap();
        let s: Settings = game(tr::OFF, "dungeon", &picked(&["fire_temple", "treasure_chest_game"]));
        let g: Generated = made(&d, &s, "game ring beside");
        let o: Generated = made(&d, &game(tr::OFF, "dungeon", &picked(&["fire_temple"])), "game ring beside");
        assert_eq!(dungeon_rings(&g), vec!["fire_temple"]);
        assert_eq!(g.seed_file.placements, o.seed_file.placements);
        assert_eq!(plan(&s).unwrap().rings, Opts::Pick(vec!["Fire Temple"]));
    }

    #[test]
    fn a_count_of_eight_without_the_game_keys_rings_the_seven_dungeons_and_says_the_game_keeps_its_keys() {
        let d: Data = Data::load().unwrap();
        let g: Generated = made(&d, &game(tr::OFF, "keysanity", &counted(8)), "game ring eight off");
        let all: Vec<&'static Ring> = RINGS.iter().collect();
        check(&d, &g, &all);
        assert_eq!(file_spots(&g, GAME_RING), Vec::<String>::new());
        assert!(notes(&g).iter().any(|l| l.contains("Treasure Chest Game keeps its Small Keys")), "{:?}", notes(&g));
    }

    #[test]
    fn counts_one_to_seven_without_the_game_keys_keep_their_note() {
        let d: Data = Data::load().unwrap();
        for n in 1..=7 {
            let g: Generated = made(&d, &game(tr::OFF, "dungeon", &counted(n)), "game ring notes");
            let want: String = format!("Keyrings: {n} of the dungeons hold one Small Key Ring in place of their Small Keys. A ring gives every Small Key of its dungeon at once, and the spots its other keys came from hold Rupee (1).");
            assert_eq!(notes(&g), vec![want], "count {n}");
        }
    }

    #[test]
    fn small_keys_vanilla_places_six_game_keys_and_no_game_ring() {
        let d: Data = Data::load().unwrap();
        let g: Generated = made(&d, &game(tr::KEYS, "vanilla", &picked(&ONLY_GAME)), "game ring vanilla keys");
        assert_eq!(file_spots(&g, GAME_RING), Vec::<String>::new());
        assert_eq!(file_spots(&g, KEY_ITEM).len(), 6);
        assert_eq!(dungeon_rings(&g), Vec::<&str>::new());
    }

    const PINS: [(&str, &str); 12] = [
        ("count 7 a", "3365000165e9fc7862cc684219b8db3dc2c463de029467bd63c397cba66c3ae4 4f36d370"),
        ("count 7 b", "33937d0c7e336b508c6c8c6388452d662a89484bd74bfa5fe4eef17e06cb4cda d21caf41"),
        ("count 7 c", "bc08073169bbfefb3554bfe43af40a443756c3f684ec3c40ed5c62e528b835b9 b8b49d9a"),
        ("random a", "8b2342630ad71a86684b4d2f84fb6194c6325154489f886f819927631e0e9da4 6938f625"),
        ("random b", "5c574a110b92a9efbfc0905571be94a58e2d2729aa54f8b3c1983a42e8d43c0a dd7225f8"),
        ("random c", "324894db6206ea1223ea461559562dd35068133912c9795b7582092d219f3370 89cfb505"),
        ("selection a", "0141b4a4b44eeed0f32d5d9c709a53c81fade0652e4effbeabea83683bd22d54 f2cd57c1"),
        ("selection b", "cc45b47433d30cdbe82e95e87d075164b00f896d07cf2dc9eed2baf32fd33435 c54efaaa"),
        ("selection c", "e7a5f004c825caa9db559edc95c16699484aee1969d0046dd76d322712ab5988 fb47b68e"),
        ("keys a", "f26b5011e7fddf182636f688b37ee41f7b40479612fee7ca5cb41e7a78689750 35403627"),
        ("keys b", "9f700f635479bdbe1ee95365bebe0525ad8cb2ce72485e7a1d91bbf24ac4fac2 cf39e163"),
        ("keys c", "9582e8cd9aa8e86331b89b59f371f7e949671d30933dcdd79d914a47b4af602c e61b842b"),
    ];

    #[test]
    fn seeds_without_the_game_ring_keep_their_seed_file_and_spoiler_bytes() {
        let d: Data = Data::load().unwrap();
        let cases: [(&str, Settings); 4] = [
            ("count 7", game(tr::OFF, "dungeon", &counted(7))),
            ("random", game(tr::OFF, "dungeon", &random())),
            ("selection", game(tr::OFF, "dungeon", &picked(&["fire_temple", "gerudo_training_ground"]))),
            ("keys", game(tr::KEYS, "dungeon", &[])),
        ];
        let mut got: Vec<(String, String)> = Vec::new();
        let mut keys: Vec<usize> = Vec::new();
        for (name, s) in &cases {
            for x in ["a", "b", "c"] {
                let g: Generated = spoiled(&d, s, &format!("game ring pin {x}"));
                let t: &str = g.spoiler.as_deref().unwrap();
                got.push((format!("{name} {x}"), format!("{} {:08x}", g.seed_file.checksum(), crate::murmur::murmur3_32(t.as_bytes(), 0))));
                keys.push(file_spots(&g, KEY_ITEM).len());
            }
        }
        let want: Vec<(String, String)> = PINS.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        assert_eq!(keys, vec![0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 6, 6]);
        assert_eq!(got, want);
    }

    #[test]
    fn without_drops_a_name_from_a_pick_and_returns_every_other_value_as_it_is() {
        let game: &str = TCG.logic;
        assert_eq!(Opts::Pick(vec!["Fire Temple", game]).without(game), Opts::Pick(vec!["Fire Temple"]));
        assert_eq!(Opts::Pick(vec![game]).without(game), Opts::Off);
        assert_eq!(Opts::Pick(vec!["Fire Temple"]).without(game), Opts::Pick(vec!["Fire Temple"]));
        assert_eq!(Opts::Random.without(game), Opts::Random);
        assert_eq!(Opts::Count(8).without(game), Opts::Count(8));
        assert_eq!(Opts::Off.without(game), Opts::Off);
    }
}
