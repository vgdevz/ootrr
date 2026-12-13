pub mod blue_warp;
pub mod build;
pub mod data;
pub mod lake;
pub mod layout;
pub mod logic;
pub mod mode;
pub mod pools;
pub mod story;
pub mod text;

use std::collections::BTreeMap as BM;

use crate::error::Res;
use crate::settings::Settings;
use crate::world::{LocId, Placement, World};

pub use layout::Layout;
pub use mode::Mode;

pub fn choose(s: &Settings, w: &mut World, seed: &str, pool: &Placement, free: &[LocId]) -> Res<Option<Layout>> {
    match mode::read(s)? {
        Mode::Off => Ok(None),
        m => {
            let h: logic::Have = logic::have(w, pool, free);
            Ok(Some(logic::pick(w, m, seed, &h)?))
        }
    }
}

pub fn gate_key(k: &str) -> bool {
    !k.starts_with(crate::boss_shuffle::KEY) && !crate::grotto_shuffle::is_key(k)
}

pub fn restore(w: &mut World, m: &BM<String, String>) -> Res<()> {
    if !m.keys().any(|k| gate_key(k)) {
        return Ok(());
    }
    let l: Layout = Layout::from_map(m)?;
    logic::apply(w, &l)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Value;
    use crate::settings::seed::SeedFile;
    use crate::slice::data::Data;
    use crate::slice::generate::{generate_data, GenOpts, Generated};
    use crate::slice::generate::tests::text_digest;

    fn with(pairs: &[(&str, &str)]) -> Settings {
        let mut s: Settings = Settings::default();
        for (k, v) in pairs {
            s.set(k, Value::s(v)).unwrap();
        }
        s
    }

    fn sound(d: &Data, g: &Generated) -> Layout {
        let back: SeedFile = SeedFile::parse(&g.seed_file.to_text()).unwrap();
        assert_eq!(back, g.seed_file);
        let l: Layout = Layout::from_map(&back.entrances).unwrap();
        assert!(layout::ages_fit(&data::load().unwrap(), &l).unwrap().is_empty());
        let (w, place): (World, Placement) = crate::slice::starts::rebuild(d, &back).unwrap();
        assert!(crate::search::explore(&w, &place, &[]).won(), "{}", back.seed);
        l
    }

    fn run(pairs: &[(&str, &str)], n: usize, tag: &str) -> (usize, usize) {
        let d: Data = Data::load().unwrap();
        let s: Settings = with(pairs);
        let o: GenOpts = GenOpts { spoiler: true, ..GenOpts::default() };
        let mut moved: usize = 0;
        let mut failed: usize = 0;
        for k in 0..n {
            match generate_data(&d, &s, &format!("{tag} {k}"), &o) {
                Ok(g) => {
                    let l: Layout = sound(&d, &g);
                    moved += l.moved();
                    let t: String = g.spoiler.unwrap();
                    assert!(t.starts_with("Entrances (dungeons, coupled)"));
                    assert!(g.report.contains(text::NOTE));
                }
                Err(e) => {
                    failed += 1;
                    eprintln!("{tag} {k}: {e}");
                }
            }
        }
        (moved, failed)
    }

    #[test]
    fn dungeon_entrance_seeds_are_beatable_and_rebuild_the_same_world() {
        let (moved, failed): (usize, usize) = run(&[(mode::SETTING, "dungeons")], 4, "gates");
        assert_eq!(failed, 0);
        assert!(moved >= 8, "{moved}");
    }

    #[test]
    fn the_setting_off_leaves_the_seed_file_without_entrances() {
        let d: Data = Data::load().unwrap();
        let g: Generated = generate_data(&d, &Settings::default(), "plain", &GenOpts::default()).unwrap();
        assert!(g.seed_file.entrances.is_empty());
        assert!(!g.seed_file.to_text().contains("entrances"));
        assert!(!g.report.contains(text::NOTE));
    }

    #[test]
    fn unsupported_modes_refuse_to_generate() {
        let d: Data = Data::load().unwrap();
        for v in ["overworld", "everything"] {
            let e: String = generate_data(&d, &with(&[(mode::SETTING, v)]), "x", &GenOpts::default()).err().unwrap().to_string();
            assert!(e.contains(&format!("{} is {v}", mode::SETTING)), "{e}");
        }
    }

    #[test]
    #[ignore]
    fn two_hundred_combined_seeds() {
        let n: usize = std::env::var("OOTRR_ENTR_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(200);
        let from: usize = std::env::var("OOTRR_ENTR_FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        let pairs: [(&str, &str); 5] = [
            (mode::SETTING, "dungeons"),
            ("shuffle_chests", "all"),
            ("shuffle_rewards", "supported"),
            ("shuffle_smallkeys", "keysanity"),
            ("shuffle_skulltulas", "all"),
        ];
        let (moved, failed): (usize, usize) = run(&pairs, n, &format!("combo{from}"));
        eprintln!("seeds {n} failed {failed} moved {moved}");
        assert_eq!(failed, 0);
    }

    fn adult_cases() -> Vec<(String, Settings, String)> {
        let mut out: Vec<(String, Settings, String)> = Vec::new();
        for door in [crate::door_gate::STONES, crate::door_gate::SONG_ONLY] {
            let s: Settings = with(&[(mode::SETTING, "dungeons"), (crate::start_age::SETTING, "adult"), (crate::door_gate::SETTING, door)]);
            for k in 0..8 {
                out.push((format!("adult {door}"), s.clone(), format!("door {door} {k}")));
            }
        }
        let s: Settings = with(&[(mode::SETTING, "dungeons"), (crate::start_age::SETTING, "random"), (crate::door_gate::SETTING, crate::door_gate::VANILLA)]);
        let mut n: usize = 0;
        let mut k: usize = 0;
        while n < 8 {
            let seed: String = format!("door random {k}");
            if crate::start_age::settle(&s, &seed).unwrap().text(crate::start_age::SETTING).unwrap() == "adult" {
                out.push(("random vanilla".to_string(), s.clone(), seed));
                n += 1;
            }
            k += 1;
        }
        out
    }

    fn adult_door(part: usize) {
        let d: Data = Data::load().unwrap();
        let o: GenOpts = GenOpts::default();
        let cases: Vec<(String, Settings, String)> = adult_cases();
        assert_eq!(cases.len(), 24);
        let mut bad: Vec<String> = Vec::new();
        for (_, (name, s, seed)) in cases.into_iter().enumerate().filter(|(i, _)| i % 4 == part) {
            let tag: String = format!("{name} \"{seed}\"");
            match generate_data(&d, &s, &seed, &o) {
                Ok(g) => {
                    let st: Settings = g.seed_file.settings().unwrap().settings;
                    assert_eq!(st.text(crate::start_age::SETTING).unwrap(), "adult", "{tag}");
                    let l: Layout = sound(&d, &g);
                    assert!(l.moved() >= 1, "{tag}: no dungeon entrance moved");
                    let (w, pl): (World, Placement) = crate::slice::starts::rebuild(&d, &g.seed_file).unwrap();
                    let ped: LocId = w.loc("Master Sword Pedestal").unwrap();
                    let home: crate::world::RegionId = w.region("KF Links House").unwrap();
                    let sr: crate::search::Search = crate::search::explore(&w, &pl, &[]);
                    assert!(sr.loc_access(ped), "{tag}: the pedestal is not reached");
                    assert!(sr.region_reached(home, Some(crate::rules::Age::Child)), "{tag}: KF Links House is not reached as a child");
                    assert!(sr.won(), "{tag}: the goal is not won");
                }
                Err(e) => bad.push(format!("{tag}: {e}")),
            }
        }
        assert!(bad.is_empty(), "{} failed:
{}", bad.len(), bad.join("
"));
    }

    parts!(
        adult_door,
        shuffled_dungeons_keep_the_door_of_time_for_an_adult_part_1 = 0,
        shuffled_dungeons_keep_the_door_of_time_for_an_adult_part_2 = 1,
        shuffled_dungeons_keep_the_door_of_time_for_an_adult_part_3 = 2,
        shuffled_dungeons_keep_the_door_of_time_for_an_adult_part_4 = 3,
    );

    #[test]
    fn a_child_or_an_adult_with_the_door_open_makes_the_same_dungeon_entrance_seeds_as_before() {
        let d: Data = Data::load().unwrap();
        let want: [(&str, &str, u64); 6] = [
            ("child", "a", 0x3c17_27d0_c4db_4e3a),
            ("child", "b", 0xf08b_d26d_9566_d854),
            ("child", "c", 0xf60d_35a9_eb4c_ee29),
            ("adult", "a", 0x8f33_30d7_ad64_efce),
            ("adult", "b", 0x89b3_e2c3_64af_3efe),
            ("adult", "c", 0xd125_e629_0c38_2bca),
        ];
        let mut got: Vec<(&str, &str, u64)> = Vec::new();
        for (age, seed, _) in want {
            let mut s: Settings = with(&[(mode::SETTING, "dungeons"), (crate::start_age::SETTING, age)]);
            if age == "adult" {
                s.set(crate::door_gate::SETTING, Value::s(crate::door_gate::OPEN)).unwrap();
            }
            let g: Generated = generate_data(&d, &s, seed, &GenOpts::default()).unwrap_or_else(|e| panic!("{age} {seed}: {e}"));
            got.push((age, seed, text_digest(&g.seed_file.to_text())));
        }
        assert_eq!(got, want.to_vec());
    }
}
