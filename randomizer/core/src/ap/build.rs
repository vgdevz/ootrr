//! Builds the OOTRR mod of one Archipelago slot from its `.apootrr` patch. Shared by
//! `ootrr ap-build` and the app's Archipelago page.
//!
//! The other players' items are registered as extra items of the build data for the length of
//! one build only: [`Extras`] clears them (and the loose chest counts) when the build ends, so a
//! long-running app goes back to plain seed builds afterwards. One Archipelago build runs at a
//! time ([`LOCK`]), and [`running`] tells the app's plain builds to wait.

use std::path::Path as P;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use crate::error::{Error as E, Res};
use crate::modpack::Host;
use crate::romfs::Romfs;
use crate::slice::data::{Away, Data};
use crate::slice::edit::Built;
use crate::staging::Out;

use super::item::Foreign;
use super::mailbox::Record;
use super::markers;
use super::patch::{self, Patch};

/// The patch inside an `.apootrr` zip.
pub const PATCH_FILE: &str = "patch.json";
pub const MAX_FILE: usize = 64 << 20;

static LOCK: Mutex<()> = Mutex::new(());
static RUNNING: AtomicBool = AtomicBool::new(false);

/// True while an Archipelago build has its extra items registered.
pub fn running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

struct Extras;

impl Extras {
    fn on() -> Extras {
        RUNNING.store(true, Ordering::SeqCst);
        Extras
    }
}

impl Drop for Extras {
    fn drop(&mut self) {
        crate::slice::data::clear_extra_items();
        RUNNING.store(false, Ordering::SeqCst);
    }
}

/// What a patch holds, read without building.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub slot: String,
    pub seed_name: String,
    pub preset: String,
    pub settings: String,
    /// Shuffled locations of this slot.
    pub locations: usize,
    /// Locations of this slot that hold another player's item.
    pub foreign: usize,
    /// Items this slot receives from the other worlds, plus its starting items.
    pub receive: usize,
    /// The save flag a new game sets, which the client checks to find the right game.
    pub marker: String,
    /// The mod name used when none is given.
    pub mod_name: String,
}

pub fn summary(p: &Patch) -> Summary {
    Summary {
        slot: p.slot.clone(),
        seed_name: p.seed_name.clone(),
        preset: p.preset.clone(),
        settings: p.settings.clone(),
        locations: p.placements.len(),
        foreign: p.foreign.len(),
        receive: p.remote.len() + p.start.len(),
        marker: markers::seed_flag(&p.seed_key),
        mod_name: default_name(&p.slot),
    }
}

/// `ZZ OOTRR AP <slot>`, the slot made safe for a folder name.
pub fn default_name(slot: &str) -> String {
    let t: String = slot.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).take(24).collect();
    format!("ZZ OOTRR AP {}", if t.is_empty() { "slot" } else { t.as_str() })
}

/// Reads an `.apootrr` file: a zip with the patch in it, or the patch's text as older rooms wrote it.
pub fn read_file(raw: &[u8]) -> Res<Patch> {
    if raw.len() > MAX_FILE {
        return Err(E::Msg("archipelago patch: the file is too large".to_string()));
    }
    if raw.starts_with(b"PK") {
        let data: Vec<u8> = super::container::entry(raw, PATCH_FILE)?;
        return read(std::str::from_utf8(&data).map_err(|_| E::Msg("archipelago patch: its text is not UTF-8".to_string()))?);
    }
    read(std::str::from_utf8(raw).map_err(|_| not_a_patch())?)
}

fn not_a_patch() -> E {
    E::Msg("archipelago patch: this is not an .apootrr file. Download your own .apootrr file from the room again, or ask the host for it".to_string())
}

/// What the mod tells the hints and the check marks about the other worlds.
fn away(d: &Data, p: &Patch, placed: &std::collections::BTreeMap<String, String>) -> Res<Away> {
    Ok(Away {
        shown: p.foreign.values().map(|f| (f.label.clone(), format!("{}'s {}", plain(&f.player), plain(&f.item)))).collect(),
        items: p.remote.iter().map(|r| (r.item.clone(), format!("{}'s world", plain(&r.player)))).collect(),
        marks: super::checks::wanted(d, placed.keys().map(|s| s.as_str()))?,
    })
}

/// The longest name of another game's item or player in a hint.
const NAME: usize = 40;

/// A name from another game, safe in a text box: the message markup uses braces and backslashes,
/// and a hint has room for a few lines.
fn plain(name: &str) -> String {
    let t: String = name.chars().map(|c| if matches!(c, '{' | '}' | '\\' | '|') || c.is_control() { ' ' } else { c }).collect();
    let t: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= NAME { t } else { t.chars().take(NAME - 3).chain("...".chars()).collect() }
}

/// Reads a patch's text.
pub fn read(text: &str) -> Res<Patch> {
    if text.len() > MAX_FILE {
        return Err(E::Msg("archipelago patch: the file is too large".to_string()));
    }
    let text: &str = text.trim_start_matches('\u{feff}').trim_start();
    // A page from before rooms zipped their patches reads the file as text.
    if text.starts_with("PK\u{3}\u{4}") {
        return Err(E::Msg("archipelago patch: this page is older than the OOTRR it runs with. Reload the page, or close the app and open it again, and open the file again".to_string()));
    }
    if !text.starts_with('{') {
        return Err(not_a_patch());
    }
    Patch::parse(text)
}

/// Checks the patch against OOTRR's own logic and writes its mod to `load/<name>`.
pub fn build(p: &Patch, romfs: &P, load: &P, name: &str, host: Host) -> Res<(Built, Summary)> {
    let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _extras: Extras = Extras::on();
    let foreign: Vec<Foreign> = p.foreign_list();
    let mut d: Data = Data::load()?;
    let before: usize = d.items.len();
    super::item::register(&mut d, &foreign)?;
    crate::slice::data::set_extra_items(d.items[before..].to_vec());
    let d: Data = Data::load()?;
    let c: patch::Checked = patch::check(&d, p)?;
    if !c.won {
        return Err(E::Msg(c.notes.join(" ")));
    }
    let plan: crate::slice::support::Plan = crate::slice::support::plan(&c.settings)?;
    // With the child wallet, the wallets are its three tiers, so a wallet from another world is
    // the next of those (crate::child_wallet::with).
    let recs: Vec<Record> = p.records(&crate::child_wallet::with(d.clone(), plan.child_wallet))?;
    crate::slice::data::set_extra_dungeon_items(
        recs.iter()
            .filter_map(|r| match &r.style {
                super::mailbox::Style::Dungeon(_, k, dg) => Some((*k, *dg)),
                _ => None,
            })
            .collect(),
    );
    let away: Away = away(&d, p, &c.seed.placements)?;
    let marks: Vec<String> = away.marks.values().cloned().collect();
    let given: Vec<String> = super::checks::given(&plan, &away.marks);
    crate::slice::data::set_away(away);
    let key: String = p.seed_key.clone();
    let bag: crate::bombchu_bag::Bag = crate::bombchu_bag::of(&c.seed);
    let forms: super::item::Forms = super::pickup::placed(&d, &c.seed.placements);
    let chests: Vec<u64> = chest_hashes(&d, &c.seed.placements);
    let mut hook = |rf: &mut Romfs, work: &P, outs: &mut Vec<Out>| -> Res<()> {
        super::stage(rf, outs, work, &key, &recs, &marks, &given, bag, &chests)?;
        super::item::stage(rf, work, outs, &foreign, &forms)
    };
    let mut b: Built = crate::slice::edit::build_for_with(&c.seed, romfs, load, name, host, Some(&mut hook))?;
    let s: Summary = summary(p);
    b.report.push_str(&format!(
        "Archipelago: slot {} of {}, {} items to receive, {} items for other players, seed marker {}\n",
        s.slot, s.seed_name, s.receive, foreign.len(), s.marker
    ));
    if host != Host::Longshot {
        b.report.push_str(NOT_LONGSHOT);
    }
    Ok((b, s))
}

/// The actor hashes of the chests the slot shuffles. The client reads a chest's check from its
/// opened flag (crate::ap::export::CHEST_FLAG).
fn chest_hashes(d: &Data, placements: &std::collections::BTreeMap<String, String>) -> Vec<u64> {
    placements.keys().filter_map(|l| d.cat.by_name(l)).filter(|c| c.kind == "chest").flat_map(|c| c.refs.iter().map(|r| r.hash)).collect()
}

/// The bridge reads Longshot's memory only.
pub const NOT_LONGSHOT: &str = "Warning: the Archipelago client can only link to Longshot. With this emulator, no checks are sent and no items arrive. Build the mod for Longshot instead.\n";

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: &str = r#"{"format":"ootrr-ap-patch","version":1,"game":"OOTRR","preset":"default","settings":"x","seed":"archipelago","seed_name":"1","player":1,"slot":"Link","seed_key":"0123456789ab",
        "placements":{},"foreign":{},"remote":[],"start":[],"location_ids":{}}"#;

    #[test]
    fn a_zipped_patch_and_a_plain_one_read_the_same() {
        let zip = |name: &str| super::super::world::zip(&[("archipelago.json".to_string(), b"{}".to_vec()), (name.to_string(), SMALL.as_bytes().to_vec())]).unwrap();
        let want: Patch = read(SMALL).unwrap();
        assert_eq!(read_file(SMALL.as_bytes()).unwrap(), want);
        assert_eq!(read_file(&zip(PATCH_FILE)).unwrap(), want);
        assert!(read_file(&zip("other.json")).is_err());
        assert!(read_file(b"PK\x03\x04").is_err());
        for junk in [&[0xff, 0xfe, 0][..], b"", b"<!DOCTYPE html><title>Log in</title>", b"hello"] {
            assert!(read_file(junk).unwrap_err().to_string().contains("not an .apootrr file"), "{junk:?}");
        }
        assert_eq!(read_file(format!("\u{feff}\n{SMALL}").as_bytes()).unwrap(), want);
        // What an older page sends for a zip.
        let old: String = String::from_utf8_lossy(&zip(PATCH_FILE)).into_owned();
        assert!(read(&old).unwrap_err().to_string().contains("Reload the page"));
    }

    #[test]
    fn names_from_other_games_are_safe_and_short_in_a_hint() {
        assert_eq!(plain("Boomerang"), "Boomerang");
        assert_eq!(plain("{0.4} a\\b|c\n d"), "0.4 a b c d");
        assert_eq!(plain(&"x".repeat(90)).chars().count(), NAME);
        let h = crate::hints::Hint { item: format!("{}'s {}", plain(&"Player".repeat(9)), plain(&"Item ".repeat(20))), place: "the Gerudo Training Ground".to_string() };
        assert!(crate::hints::markup(&crate::hints::sentence(&h)).is_ok());
    }

    /// Gossip Stones said "the AP: 99bd67686da0 lies in Jabu Jabu's Belly".
    #[test]
    fn hints_name_other_players_items_and_the_worlds_that_hold_ours() {
        let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _extras: Extras = Extras::on();
        let label: String = "AP: 99bd67686da0".to_string();
        let mut d: Data = Data::load().unwrap();
        super::super::item::register(&mut d, &[Foreign { label: label.clone(), item: "Master Sword".to_string(), player: "Ami".to_string(), progression: true }]).unwrap();
        crate::slice::data::set_away(Away {
            shown: [(label.clone(), "Ami's Master Sword".to_string())].into(),
            items: vec![("Light Arrows".to_string(), "Ami's world".to_string()), ("Forest Medallion".to_string(), "Ami's world".to_string()), ("Rupees (5)".to_string(), "Ami's world".to_string())],
            marks: Default::default(),
        });
        let s = crate::settings::Settings::default();
        let placed = [("KF Midos Top Left Chest".to_string(), label)].into();
        let seed = crate::settings::seed::SeedFile::new("x", &s, "game", placed).unwrap();
        let said: Vec<String> = crate::hints::candidates(&d, &seed).iter().map(crate::hints::sentence).collect();
        assert!(said.contains(&"They say that Ami's Master Sword lies in Kokiri Forest.".to_string()), "{said:?}");
        assert!(said.contains(&"They say that the Light Arrows lies in Ami's world.".to_string()), "{said:?}");
        assert!(!said.iter().any(|x| x.contains("AP: ") || x.contains("Rupees")), "{said:?}");
        assert_eq!(crate::npc_hints::item_phrase("AP: 99bd67686da0"), "Ami's Master Sword");
        let o = crate::npc_hints::Opts { on: [crate::npc_hints::Kind::Altar].into() };
        let altar: String = format!("{:?}", crate::npc_hints::edits(&d, &seed, &o));
        assert!(altar.contains("Ami's world"), "{altar}");
        drop(_extras);
        assert_eq!(crate::slice::data::away(), Away::default(), "a plain build after this one knows none of it");
    }

    #[test]
    fn default_names_are_safe_folder_names() {
        assert_eq!(default_name("Link"), "ZZ OOTRR AP Link");
        assert_eq!(default_name("a/b c"), "ZZ OOTRR AP a_b_c");
        assert_eq!(default_name(""), "ZZ OOTRR AP slot");
        assert_eq!(default_name(&"x".repeat(40)).len(), "ZZ OOTRR AP ".len() + 24);
    }

    #[test]
    fn a_summary_counts_what_the_patch_holds() {
        let p: Patch = Patch::parse(
            r#"{"format":"ootrr-ap-patch","version":1,"game":"OOTRR","preset":"default","settings":"x","seed":"archipelago","seed_name":"1","player":1,"slot":"Link","seed_key":"0123456789ab",
            "placements":{"KF Midos Top Left Chest":"AP: 0123456789ab","KF Midos Top Right Chest":"Slingshot"},
            "foreign":{"KF Midos Top Left Chest":{"item":"Key","player":"Quester","game":"APQuest","progression":true}},
            "remote":[{"key":"aaaaaaaaaaaa","item":"Boomerang","player":"Quester","location":"Top Left Chest"}],"start":[],"location_ids":{}}"#,
        )
        .unwrap();
        let s: Summary = summary(&p);
        assert_eq!((s.locations, s.foreign, s.receive), (2, 1, 1));
        assert_eq!(s.mod_name, "ZZ OOTRR AP Link");
        assert_eq!(s.marker, markers::seed_flag("0123456789ab"));
    }

    /// Child wallet seeds were refused. A wallet from another world is now the next child wallet tier.
    #[test]
    fn with_the_child_wallet_a_wallet_from_another_world_starts_at_the_child_wallet() {
        let d: Data = Data::load().unwrap();
        let k: &str = "00000000a11e";
        let plain: Record = Record::of(&d, k, crate::child_wallet::ITEM).unwrap();
        let child: Record = Record::of(&crate::child_wallet::with(d.clone(), true), k, crate::child_wallet::ITEM).unwrap();
        assert_eq!(child.style, super::super::mailbox::Style::Tiers(crate::child_wallet::FAMILY.to_string(), crate::child_wallet::TIERS[0].to_string()));
        assert_ne!(plain.style, child.style);
    }

    /// A whole Archipelago build with the settings that were refused or lost: a boss soul that
    /// another world holds arrives through the mailbox and shows its chest content, and each trap
    /// chest that Ice Traps shuffle keeps its opened state under the name the client reads.
    /// Builds a whole mod while it holds the global Archipelago state, so it runs on its own:
    /// `cargo test --release -p ootrr-core --lib -- --ignored a_slot_with_souls`.
    #[test]
    #[ignore]
    fn a_slot_with_souls_traps_the_child_wallet_an_adult_start_and_boss_shuffle_builds() {
        use crate::settings::Value;
        use crate::slice::generate::{generate_data, GenOpts};
        let romfs = ootrr_game::test_romfs::path();
        if !romfs.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", romfs.display());
            return;
        }
        let d: Data = Data::load().unwrap();
        let mut s: crate::settings::Settings = crate::settings::Settings::default();
        crate::boss_souls::set(&mut s, crate::boss_souls::Mode::All).unwrap();
        s.set(crate::frost::SETTING, Value::Bool(true)).unwrap();
        s.set(crate::child_wallet::SETTING, Value::Bool(true)).unwrap();
        s.set(crate::start_age::SETTING, Value::s("adult")).unwrap();
        s.set(crate::door_gate::SETTING, Value::s(crate::door_gate::OPEN)).unwrap();
        s.set(crate::boss_shuffle::SETTING, Value::s(crate::boss_shuffle::FULL)).unwrap();
        let s = s.finish().unwrap();
        let seed: &str = super::super::export::SEED;
        let g = generate_data(&d, &s, seed, &GenOpts::default()).unwrap();
        let mut placements = g.seed_file.placements.clone();
        let (at, soul): (String, String) = placements.iter().find(|(_, i)| crate::boss_souls::is_item(i)).map(|(l, i)| (l.clone(), i.clone())).unwrap();
        let label: String = "AP: 0123456789ab".to_string();
        placements.insert(at.clone(), label.clone());
        let p: Patch = Patch {
            app: String::new(),
            extra: Vec::new(),
            preset: "custom".to_string(),
            settings: s.encode().unwrap(),
            seed: seed.to_string(),
            seed_name: "1".to_string(),
            slot: "Link".to_string(),
            seed_key: "0123456789ab".to_string(),
            placements,
            foreign: [(at.clone(), Foreign { label, item: "Key".to_string(), player: "Ami".to_string(), progression: true })].into(),
            remote: vec![super::super::patch::Remote { key: "aaaaaaaaaaaa".to_string(), item: soul.clone(), player: "Ami".to_string(), location: "Somewhere".to_string() }],
            start: Vec::new(),
            location_ids: Default::default(),
        };
        let load: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr_ap_newer_settings_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&load);
        let (b, _) = build(&p, &romfs, &load, "ap newer settings", Host::Longshot).unwrap();
        let mut rf: Romfs = Romfs::open(&romfs).unwrap();
        let mut file = |path: &str| -> Vec<u8> { rf.zs.decompress(&std::fs::read(path.split('/').fold(b.root.join("romfs"), |a, x| a.join(x))).unwrap()).unwrap() };
        let list: crate::byml::Byml = crate::byml::Byml::parse(&file(crate::chest_slot::LIST)).unwrap();
        let mut traps: usize = 0;
        for n in crate::slice::trap_chests::NAMES {
            for r in &d.cat.by_name(n).unwrap().refs {
                assert_eq!(crate::chest_slot::flag_of(&list, r.hash), Some(super::super::saved::hash(&crate::chest_slot::flag_name(r.hash))), "{n}");
                traps += 1;
            }
        }
        assert!(traps >= crate::slice::trap_chests::NAMES.len());
        let tag: &str = crate::boss_souls::of_item(&soul).unwrap().tag;
        let pack: String = crate::pickup_pack::pack_of(&crate::boss_souls::tbox::name(tag));
        assert!(pack.split('/').fold(b.root.join("romfs"), |a, x| a.join(x)).is_file(), "{pack}");
        let give: crate::bfevfl::Bf = crate::bfevfl::Bf::parse(&file(super::super::mailbox::GIVE_FILE)).unwrap();
        assert!(give.flows.iter().any(|f| f.entries.iter().any(|e| e.name == "OOTRR_AP_aaaaaaaaaaaa")));
        let _ = std::fs::remove_dir_all(&load);
    }
}
