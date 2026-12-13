//! Mutes the battle music of ordinary enemies, so the area music plays on through a fight.
//! Mini-bosses and bosses keep their own music.
//!
//! An enemy's battle music is the `BgmName` of the BattlePresentationParam its actor points
//! at, resolved through `$parent`. Most enemies point at `EnemyCommon`, which names
//! `BGM_EnemyBattle` over the silent `EnemyNoBattleBgm` root, and mini-bosses and bosses name their
//! own track over `EnemyCommon`. Taking `BGM_EnemyBattle` out of every file that names it leaves
//! those enemies on the silent root, which is how Leevers and Moblins already behave in the
//! game, while every file that names another track keeps it. The game holds one copy of these
//! files per actor pack, and the copies are kept the same, so every
//! pack holding one is edited. `PACKS` lists them; a test keeps the list equal to the game.

use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::byml::Byml;
use crate::error::{Error as E, Res};
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::sarc::{self, Entry};
use crate::zs;

pub const DIR: &str = "Component/BattlePresentationParam/";
const BGM: &str = "BgmName";
const PARENT: &str = "$parent";
pub const THEME: &str = "BGM_EnemyBattle";
const MAX_DEPTH: usize = 8;
const MARGIN: u32 = 0x400;

/// The actor packs (under `Pack/Actor`, without `.pack.zs`) that hold a battle file naming
/// `BGM_EnemyBattle`.
pub const PACKS: &[&str] = &[
    "Dm_Enemy_DungeonBoss_Volvagia",
    "Enemy_Amos",
    "Enemy_Amos_AlwaysRespawn",
    "Enemy_Anubis",
    "Enemy_BabyDodongo",
    "Enemy_Bari",
    "Enemy_Biri",
    "Enemy_Bubble_Blue",
    "Enemy_Bubble_Green",
    "Enemy_Bubble_Green_Big",
    "Enemy_Bubble_Red",
    "Enemy_Bubble_White",
    "Enemy_DeadHand",
    "Enemy_Dekubaba",
    "Enemy_Dekubaba_Withered",
    "Enemy_Dinolfos",
    "Enemy_Dodongo",
    "Enemy_DungeonBoss_Barinade",
    "Enemy_DungeonBoss_BongoBongo",
    "Enemy_DungeonBoss_Dodongo",
    "Enemy_DungeonBoss_Dodongo_SpawnBabyDodongo",
    "Enemy_DungeonBoss_Ganon",
    "Enemy_DungeonBoss_Ganon_SecondHalfBattle",
    "Enemy_DungeonBoss_Ganondorf",
    "Enemy_DungeonBoss_Gohma",
    "Enemy_DungeonBoss_Kotake",
    "Enemy_DungeonBoss_Koume",
    "Enemy_DungeonBoss_Morpha",
    "Enemy_DungeonBoss_PhantomGanon",
    "Enemy_DungeonBoss_Twinrova",
    "Enemy_DungeonBoss_Volvagia",
    "Enemy_Floormaster",
    "Enemy_Floormaster_Little",
    "Enemy_Floormaster_Little_Truth",
    "Enemy_Floormaster_Truth",
    "Enemy_Freezard",
    "Enemy_Freezard_Fixed",
    "Enemy_Gibdo",
    "Enemy_Gohma_Larva",
    "Enemy_Guay",
    "Enemy_Guay_Boss",
    "Enemy_Guay_Fixed",
    "Enemy_Guay_Flock",
    "Enemy_IronKnuckle_Black",
    "Enemy_IronKnuckle_Silver",
    "Enemy_IronKnuckle_White",
    "Enemy_Keese",
    "Enemy_Keese_Fire",
    "Enemy_Keese_Ice",
    "Enemy_Keese_Truth",
    "Enemy_LikeLike",
    "Enemy_Lizalfos",
    "Enemy_MiddleBoss_BigOcto",
    "Enemy_MiddleBoss_DarkLink",
    "Enemy_MiddleBoss_FlareDancer",
    "Enemy_MiddleBoss_GerudoThief",
    "Enemy_MiddleBoss_GerudoThief_02",
    "Enemy_MiddleBoss_GerudoThief_03",
    "Enemy_MiddleBoss_GerudoThief_04",
    "Enemy_MiddleBoss_IronKnuckle_Nabooru",
    "Enemy_MiddleBoss_Lizalfos",
    "Enemy_MiddleBoss_Poe_Meg",
    "Enemy_Octorok",
    "Enemy_Peahat",
    "Enemy_Peahat_AircraftCarrier",
    "Enemy_Peahat_Larva",
    "Enemy_Peahat_Larva_Independent",
    "Enemy_Poe",
    "Enemy_Poe_Amy",
    "Enemy_Poe_Base",
    "Enemy_Poe_Beth",
    "Enemy_Poe_Big",
    "Enemy_Poe_Flat",
    "Enemy_Poe_Hyrule",
    "Enemy_Poe_Joelle",
    "Enemy_Poe_Sharp",
    "Enemy_Poe_SistersBase",
    "Enemy_ReDead",
    "Enemy_ReDead_AlwaysRespawn",
    "Enemy_ReDead_ClimaxOnly",
    "Enemy_Scrub_Business",
    "Enemy_Scrub_Business_Seed",
    "Enemy_Scrub_Deku",
    "Enemy_Scrub_Deku_Brothers",
    "Enemy_Scrub_ForestStage",
    "Enemy_Scrub_ForestStage_Elder",
    "Enemy_Scrub_Mad",
    "Enemy_ShellBlade",
    "Enemy_SkullKid",
    "Enemy_Skulltula",
    "Enemy_Skulltula_Truth",
    "Enemy_Skullwalltula",
    "Enemy_Spike",
    "Enemy_Stalchild",
    "Enemy_Stalchild_Big",
    "Enemy_Stalfos",
    "Enemy_Stalfos_AlwaysRespawn",
    "Enemy_Stalfos_ForChild",
    "Enemy_Stalfos_Weak",
    "Enemy_Stinger",
    "Enemy_Stinger_UnderWater",
    "Enemy_Tailpasaran",
    "Enemy_Tektite_Blue",
    "Enemy_Tektite_Red",
    "Enemy_Tentacle_Blue",
    "Enemy_Tentacle_Green",
    "Enemy_Tentacle_Red",
    "Enemy_TorchSlug",
    "Enemy_Wallmaster",
    "Enemy_Wolfos",
    "Enemy_Wolfos_White",
];

fn pack_path(name: &str) -> String {
    format!("Pack/Actor/{name}.pack.zs")
}

/// The pack file a `$parent` path names (`Work/<dir>/<name>.gyml` to `<dir>/<name>.bgyml`).
fn parent_of(y: &Byml) -> Option<String> {
    let p: &str = y.root.get(PARENT)?.as_str()?;
    Some(format!("{}.bgyml", p.strip_prefix("Work/")?.strip_suffix(".gyml")?))
}

/// Whether the battle file `name` plays no music once `BGM_EnemyBattle` is gone: no file up its
/// `$parent` chain names any other track. A chain that leaves the pack is not silent.
fn silent_without_theme(es: &[Entry], name: &str, depth: usize) -> Res<bool> {
    let Some(e) = sarc::get(es, name) else {
        return Ok(false);
    };
    let y: Byml = Byml::parse(&e.data)?;
    if y.root.get(BGM).and_then(|v| v.as_str()).is_some_and(|b| b != THEME) {
        return Ok(false);
    }
    match parent_of(&y) {
        None => Ok(y.root.get(PARENT).is_none()),
        Some(_) if depth >= MAX_DEPTH => Ok(false),
        Some(p) => silent_without_theme(es, &p, depth + 1),
    }
}

/// Takes `BGM_EnemyBattle` out of the battle files of one pack. Returns the new pack, or none
/// when nothing in it names the battle theme.
pub fn edit_pack(raw: &[u8]) -> Res<Option<Vec<u8>>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let mut quiet: Vec<String> = Vec::new();
    for e in es.iter().filter(|e| e.name.starts_with(DIR)) {
        let y: Byml = Byml::parse(&e.data)?;
        if y.root.get(BGM).and_then(|v| v.as_str()) == Some(THEME) && silent_without_theme(&es, &e.name, 0)? {
            quiet.push(e.name.clone());
        }
    }
    if quiet.is_empty() {
        return Ok(None);
    }
    for name in &quiet {
        let e: &mut Entry = es.iter_mut().find(|e| &e.name == name).ok_or(E::Format("battle music: a battle file went missing"))?;
        let mut y: Byml = Byml::parse(&e.data)?;
        y.root.remove(BGM);
        e.data = y.write()?;
    }
    Ok(Some(sarc::write(&es)?))
}

/// Mutes the ordinary battle music in the seed at `mod_root`, editing the seed's own copy of
/// each pack when it already has one. Returns the build note.
pub fn apply(mod_root: &P, rf: &mut Romfs) -> Res<Vec<String>> {
    let table_at: PB = mod_root.join("romfs").join(rsizetable::TABLE_PATH);
    let mut t: Rst = match fs::read(&table_at) {
        Ok(b) if !b.is_empty() => Rst::parse(&rf.zs.decompress(&b)?)?,
        _ => rsizetable::load(rf)?,
    };
    let mut edited: usize = 0;
    for name in PACKS {
        let rel: String = pack_path(name);
        let at: PB = mod_root.join("romfs").join(&rel);
        let z: Vec<u8> = if at.is_file() { fs::read(&at)? } else { rf.read(&rel)? };
        let raw: Vec<u8> = rf.zs.decompress(&z)?;
        let Some(new) = edit_pack(&raw)? else {
            continue;
        };
        t.grow(&rel, raw.len() as u64, new.len() as u64, MARGIN)?;
        if let Some(d) = at.parent() {
            fs::create_dir_all(d)?;
        }
        fs::write(&at, zs::compress_raw(&new, zs::dict_of(&z))?)?;
        edited += 1;
    }
    if edited == 0 {
        return Err(E::Format("battle music: no enemy names the battle music, so it could not be muted"));
    }
    if let Some(d) = table_at.parent() {
        fs::create_dir_all(d)?;
    }
    fs::write(&table_at, t.to_zs()?)?;
    Ok(vec![format!("Battle music is muted for ordinary enemies ({edited} enemy files), so the area music plays on through fights. Mini-bosses and bosses keep their music.")])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::byml::Node;

    fn file(parent: Option<&str>, bgm: Option<&str>) -> Vec<u8> {
        let mut m: Vec<(String, Node)> = vec![("Other".to_string(), Node::I32(1))];
        if let Some(p) = parent {
            m.push((PARENT.to_string(), Node::Str(format!("Work/{DIR}{p}.game__component__BattlePresentationParam.gyml"))));
        }
        if let Some(b) = bgm {
            m.push((BGM.to_string(), Node::Str(b.to_string())));
        }
        m.sort_by(|a, b| a.0.cmp(&b.0));
        Byml { root: Node::Map(m), version: 7, big: false }.write().unwrap()
    }

    fn bpp(n: &str, parent: Option<&str>, bgm: Option<&str>) -> Entry {
        Entry { name: format!("{DIR}{n}.game__component__BattlePresentationParam.bgyml"), data: file(parent, bgm) }
    }

    fn bgm_in(pack: &[u8], n: &str) -> Option<String> {
        let es: Vec<Entry> = sarc::parse(pack).unwrap();
        let e: &Entry = sarc::get(&es, &format!("{DIR}{n}.game__component__BattlePresentationParam.bgyml")).unwrap();
        Byml::parse(&e.data).unwrap().root.get(BGM).and_then(|v| v.as_str()).map(str::to_string)
    }

    #[test]
    fn the_battle_theme_goes_and_boss_music_stays() {
        let es: Vec<Entry> = vec![
            bpp("EnemyNoBattleBgm", None, None),
            bpp("EnemyCommon", Some("EnemyNoBattleBgm"), Some(THEME)),
            bpp("EnemyMiddleBoss", Some("EnemyCommon"), Some("BGM_MiddleBoss")),
            Entry { name: "Actor/Enemy_X.engine__actor__ActorParam.bgyml".to_string(), data: vec![1, 2, 3] },
        ];
        let out: Vec<u8> = edit_pack(&sarc::write(&es).unwrap()).unwrap().unwrap();
        assert_eq!(bgm_in(&out, "EnemyCommon"), None);
        assert_eq!(bgm_in(&out, "EnemyMiddleBoss").as_deref(), Some("BGM_MiddleBoss"));
        let again: Vec<Entry> = sarc::parse(&out).unwrap();
        assert_eq!(sarc::get(&again, "Actor/Enemy_X.engine__actor__ActorParam.bgyml").unwrap().data, vec![1, 2, 3]);
        assert_eq!(edit_pack(&out).unwrap(), None, "a muted pack is left as it is");
    }

    #[test]
    fn a_theme_over_another_track_or_outside_the_pack_is_kept() {
        let over: Vec<Entry> = vec![bpp("Root", None, Some("BGM_MiddleBoss")), bpp("EnemyCommon", Some("Root"), Some(THEME))];
        assert_eq!(edit_pack(&sarc::write(&over).unwrap()).unwrap(), None);
        let away: Vec<Entry> = vec![bpp("EnemyCommon", Some("Elsewhere"), Some(THEME))];
        assert_eq!(edit_pack(&sarc::write(&away).unwrap()).unwrap(), None);
        let none: Vec<Entry> = vec![bpp("Fish", None, Some("BGM_FishingBattle"))];
        assert_eq!(edit_pack(&sarc::write(&none).unwrap()).unwrap(), None);
    }

    /// Every actor pack is read (about half a minute in release), so this is a heavy test.
    #[test]
    fn the_pack_list_matches_the_game() {
        let Ok(root) = ootrr_game::test_romfs::env_var() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(std::path::Path::new(&root)).unwrap();
        let mut found: Vec<String> = Vec::new();
        for f in rf.list("Pack/Actor").unwrap() {
            let Some(name) = f.strip_prefix("Pack/Actor/").and_then(|n| n.strip_suffix(".pack.zs")) else {
                continue;
            };
            if edit_pack(&rf.read_zs(&f).unwrap()).unwrap().is_some() {
                found.push(name.to_string());
            }
        }
        found.sort();
        let mut ours: Vec<String> = PACKS.iter().map(|s| s.to_string()).collect();
        ours.sort();
        assert_eq!(ours, found);
    }

    #[test]
    fn a_real_seed_mutes_enemies_and_keeps_boss_music_and_its_own_pack_edits() {
        let Ok(root) = ootrr_game::test_romfs::env_var() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(std::path::Path::new(&root)).unwrap();
        let d: PB = std::env::temp_dir().join(format!("ootrr_battle_music_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        // The seed already changed one pack: the mute must build on that copy.
        let rel: String = pack_path("Enemy_Octorok");
        let raw: Vec<u8> = rf.read_zs(&rel).unwrap();
        let mut es: Vec<Entry> = sarc::parse(&raw).unwrap();
        es.push(Entry { name: "Ootrr/marker.txt".to_string(), data: b"seed".to_vec() });
        let z: Vec<u8> = rf.read(&rel).unwrap();
        fs::create_dir_all(d.join("romfs/Pack/Actor")).unwrap();
        fs::write(d.join("romfs").join(&rel), zs::compress_raw(&sarc::write(&es).unwrap(), zs::dict_of(&z)).unwrap()).unwrap();
        let notes: Vec<String> = apply(&d, &mut rf).unwrap();
        assert!(notes[0].contains(&format!("{} enemy files", PACKS.len())), "{notes:?}");
        let mut read = |name: &str| -> Vec<Entry> { sarc::parse(&rf.zs.decompress(&fs::read(d.join("romfs").join(pack_path(name))).unwrap()).unwrap()).unwrap() };
        let bgm = |es: &[Entry], file: &str| -> Option<String> {
            let e: &Entry = sarc::get(es, &format!("{DIR}{file}.game__component__BattlePresentationParam.bgyml")).unwrap();
            Byml::parse(&e.data).unwrap().root.get(BGM).and_then(|v| v.as_str()).map(str::to_string)
        };
        let octo: Vec<Entry> = read("Enemy_Octorok");
        assert!(sarc::get(&octo, "Ootrr/marker.txt").is_some(), "the seed's own pack edit is kept");
        assert_eq!(bgm(&octo, "EnemyCommon"), None);
        let dl: Vec<Entry> = read("Enemy_MiddleBoss_DarkLink");
        assert_eq!(bgm(&dl, "EnemyMiddleBoss").as_deref(), Some("BGM_MiddleBoss"));
        assert_eq!(bgm(&read("Enemy_DungeonBoss_Gohma"), "EnemyDungeonBoss").as_deref(), Some("BGM_DungeonBoss"));
        let t: Rst = Rst::parse(&rf.zs.decompress(&fs::read(d.join("romfs").join(rsizetable::TABLE_PATH)).unwrap()).unwrap()).unwrap();
        let game: Rst = rsizetable::load(&mut rf).unwrap();
        for name in PACKS {
            let rel: String = pack_path(name);
            let real: u64 = rf.zs.decompress(&fs::read(d.join("romfs").join(&rel)).unwrap()).unwrap().len() as u64;
            if let (Some(now), Some(_)) = (t.get(&rel), game.get(&rel)) {
                assert!(u64::from(now) >= real, "{rel}: size row {now} < {real}");
            }
        }
        let _ = fs::remove_dir_all(&d);
    }
}
