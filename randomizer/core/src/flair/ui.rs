use std::path::Path as P;

use crate::error::{Error as E, Res};
use crate::flair::hud::{NAME_PANE, NUM_PANE, TIME_PANE, TOTAL_PANE};
use crate::flair::state::{GAME_OVER_COUNT, PLAY_HOURS, PLAY_MIN_ONES, PLAY_MIN_TENS};
use crate::msbt::{self, Msbt, Tok};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::Out;

pub const PLAYER_STATUS_FILE: &str = "LayoutMsg/PlayerStatus_00.msbt";
pub const MENU_OVERLAY_FILE: &str = "LayoutMsg/MenuOverlay_00.msbt";
pub const MENU_OVERLAY_BTN_R: &str = "T_BtnR_00";
pub const GUIDE_BACK: &str = "Guide_Back";
pub const GAME_OVER_FILE: &str = "LayoutMsg/GameOver_00.msbt";
pub const GAME_OVER_TITLE: &str = "T_GameOver_00";
pub const GAME_OVER_CAPTIONS: [&str; 2] = ["0000", "0001"];
pub const STAFF_ROLL_END_FILE: &str = "LayoutMsg/StaffRollEnd_00.msbt";
pub const STAFF_ROLL_THE_END: &str = "T_TheEnd_00";
pub const FULL_LAYOUT_FILES: [&str; 3] = [MENU_OVERLAY_FILE, GAME_OVER_FILE, STAFF_ROLL_END_FILE];

pub fn number_tag(flag_name: &str) -> Res<String> {
    let n: u16 = u16::try_from(flag_name.len()).map_err(|_| E::Format("flair ui: flag name is too long for number tag"))?;
    let mut b: Vec<u8> = Vec::with_capacity(flag_name.len() + 5);
    b.extend_from_slice(&n.to_le_bytes());
    b.extend_from_slice(flag_name.as_bytes());
    b.extend_from_slice(&[0xff, 0xff, 0x00]);
    let hex: String = b.iter().map(|v| format!("{v:02x}")).collect();
    Ok(format!("{{2.1:{hex}}}"))
}

pub fn time_markup() -> Res<String> {
    let h: String = number_tag(PLAY_HOURS)?;
    let mt: String = number_tag(PLAY_MIN_TENS)?;
    let mo: String = number_tag(PLAY_MIN_ONES)?;
    Ok(format!("{h}:{mt}{mo}"))
}

pub fn add_labels(raw: &[u8], pairs: &[(&str, &str)]) -> Res<Vec<u8>> {
    let mut m: Msbt = msbt::parse(raw)?;
    for (label, markup) in pairs {
        if m.find(label).is_some() {
            return Err(E::Msg(format!("flair ui: label {label} already exists")));
        }
        let toks: Vec<Tok> = msbt::from_markup(markup)?;
        let encoded: Vec<u8> = m.encode(&toks)?;
        m.add_raw(label, encoded)?;
    }
    m.write()
}

fn edit_member(es: &mut Vec<Entry>, name: &str, f: impl FnOnce(&[u8]) -> Res<Vec<u8>>) -> Res<()> {
    let data: Vec<u8> = sarc::get(es, name).ok_or_else(|| E::Msg(format!("flair ui: {name} missing from language archive")))?.data.clone();
    let updated: Vec<u8> = f(&data)?;
    if !sarc::set(es, name, updated) {
        return Err(E::Msg(format!("flair ui: failed to update {name} in language archive")));
    }
    Ok(())
}

pub fn edit_language_sarc(raw: &[u8], randomness: u8, difficulty: u8) -> Res<Vec<u8>> {
    let count_tag: String = number_tag(GAME_OVER_COUNT)?;
    let time_tag: String = time_markup()?;
    let rand_s: String = randomness.to_string();
    let diff_s: String = difficulty.to_string();
    let full_pairs: [(&str, &str); 4] = [
        (NUM_PANE.0, rand_s.as_str()),
        (TOTAL_PANE.0, diff_s.as_str()),
        (NAME_PANE.0, count_tag.as_str()),
        (TIME_PANE.0, time_tag.as_str()),
    ];
    let hud_pairs: [(&str, &str); 3] = [
        (NUM_PANE.0, rand_s.as_str()),
        (TOTAL_PANE.0, diff_s.as_str()),
        (NAME_PANE.0, count_tag.as_str()),
    ];
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    for path in FULL_LAYOUT_FILES {
        edit_member(&mut es, path, |b| add_labels(b, &full_pairs))?;
    }
    edit_member(&mut es, PLAYER_STATUS_FILE, |b| add_labels(b, &hud_pairs))?;
    sarc::write(&es)
}

pub fn stage(rf: &mut Romfs, work: &P, outs: &mut Vec<Out>, randomness: u8, difficulty: u8) -> Res<()> {
    for l in crate::hints::languages(rf)? {
        crate::flair::edit_zs(rf, work, outs, &l, |raw: &[u8]| edit_language_sarc(raw, randomness, difficulty))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hints::languages;
    use crate::msbt::{label_group, Label, Sec};
    use crate::romfs::Romfs;
    use std::path::PathBuf as PB;

    fn sample_msbt(pairs: &[(&str, &str)], be: bool) -> Vec<u8> {
        let groups: usize = 3;
        let mut g: Vec<Vec<Label>> = vec![Vec::new(); groups];
        let mut t: Vec<Vec<u8>> = Vec::with_capacity(pairs.len());
        for (i, (name, text)) in pairs.iter().enumerate() {
            g[label_group(name, groups)].push(Label { name: (*name).to_string(), idx: i as u32 });
            let toks: Vec<Tok> = msbt::from_markup(text).unwrap();
            t.push(msbt::encode(&toks, be).unwrap());
        }
        let m: Msbt = Msbt {
            be,
            unk_a: [0, 0],
            enc: 0,
            ver: 3,
            unk_b: [0, 0],
            pad: [0; 10],
            secs: vec![Sec::Lbl(g), Sec::Txt(t)],
        };
        m.write().unwrap()
    }

    fn markup_of(raw: &[u8], label: &str) -> String {
        let m: Msbt = msbt::parse(raw).unwrap();
        msbt::to_markup(&m.text(label).unwrap())
    }

    fn raw_of(raw: &[u8], label: &str) -> Vec<u8> {
        msbt::parse(raw).unwrap().raw(label).unwrap().to_vec()
    }

    fn names_of(raw: &[u8]) -> Vec<String> {
        msbt::parse(raw).unwrap().names().into_iter().map(|(n, _)| n.to_string()).collect()
    }

    #[test]
    fn number_and_time_tags_match_msbt_encoding() {
        let tag: String = number_tag(GAME_OVER_COUNT).unwrap();
        assert!(tag.starts_with("{2.1:") && tag.ends_with("ffff00}"));
        let toks: Vec<Tok> = msbt::from_markup(&tag).unwrap();
        assert_eq!(toks.len(), 1);
        match &toks[0] {
            Tok::Code { grp, kind, args } => {
                assert_eq!((*grp, *kind), (2, 1));
                let n: usize = u16::from_le_bytes([args[0], args[1]]) as usize;
                assert_eq!(n, GAME_OVER_COUNT.len());
                assert_eq!(&args[2..2 + n], GAME_OVER_COUNT.as_bytes());
                assert_eq!(&args[2 + n..], &[0xff, 0xff, 0x00]);
            }
            other => panic!("unexpected token {other:?}"),
        }
        let ttoks: Vec<Tok> = msbt::from_markup(&time_markup().unwrap()).unwrap();
        assert_eq!(ttoks.len(), 4);
        assert!(matches!(&ttoks[1], Tok::Text(s) if s == ":"));
    }

    #[test]
    fn edit_language_sarc_adds_counters_and_time_to_all_four_layouts() {
        let ps: Vec<u8> = sample_msbt(&[("0000", "Line")], false);
        let mo: Vec<u8> = sample_msbt(&[(GUIDE_BACK, "Back"), (MENU_OVERLAY_BTN_R, "R")], false);
        let go: Vec<u8> = sample_msbt(
            &[
                (GAME_OVER_TITLE, "Game Over"),
                ("0000", "Continue from last save."),
                ("0001", "Quit game and return to the title screen."),
            ],
            false,
        );
        let sr: Vec<u8> = sample_msbt(&[(STAFF_ROLL_THE_END, "The End")], false);
        let other: Vec<u8> = b"unchanged".to_vec();
        let input: Vec<Entry> = vec![
            Entry { name: PLAYER_STATUS_FILE.to_string(), data: ps },
            Entry { name: MENU_OVERLAY_FILE.to_string(), data: mo },
            Entry { name: GAME_OVER_FILE.to_string(), data: go },
            Entry { name: STAFF_ROLL_END_FILE.to_string(), data: sr },
            Entry { name: "LayoutMsg/Other_00.msbt".to_string(), data: other.clone() },
        ];
        let archive: Vec<u8> = sarc::write(&input).unwrap();

        let edited: Vec<u8> = edit_language_sarc(&archive, 49, 16).unwrap();
        let es: Vec<Entry> = sarc::parse(&edited).unwrap();
        assert_eq!(sarc::get(&es, "LayoutMsg/Other_00.msbt").unwrap().data, other);
        let tag: String = number_tag(GAME_OVER_COUNT).unwrap();
        let time: String = time_markup().unwrap();
        for path in FULL_LAYOUT_FILES {
            let was: &[u8] = &sarc::get(&input, path).unwrap().data;
            let now: &[u8] = &sarc::get(&es, path).unwrap().data;
            for name in names_of(was) {
                assert_eq!(raw_of(now, &name), raw_of(was, &name), "{path} {name}");
            }
            assert_eq!(markup_of(now, NUM_PANE.0), "49", "{path}");
            assert_eq!(markup_of(now, TOTAL_PANE.0), "16", "{path}");
            assert_eq!(markup_of(now, NAME_PANE.0), tag, "{path}");
            assert_eq!(markup_of(now, TIME_PANE.0), time, "{path}");
            assert_eq!(names_of(now).len(), names_of(was).len() + 4, "{path}");
        }
        let ps_now: &[u8] = &sarc::get(&es, PLAYER_STATUS_FILE).unwrap().data;
        assert_eq!(markup_of(ps_now, NUM_PANE.0), "49");
        assert_eq!(markup_of(ps_now, TOTAL_PANE.0), "16");
        assert_eq!(markup_of(ps_now, NAME_PANE.0), tag);
        assert!(edit_language_sarc(&edited, 49, 16).is_err());
    }

    #[test]
    fn real_romfs_every_language_adds_counters_and_keeps_every_vanilla_label() {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack/ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return;
        }
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let langs: Vec<String> = languages(&rf).unwrap();
        assert!(!langs.is_empty());
        let rst: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        let tag: String = number_tag(GAME_OVER_COUNT).unwrap();
        let time: String = time_markup().unwrap();
        for lang in langs {
            assert!(rst.get(&lang).is_some(), "{lang} has no ResourceSizeTable entry");
            let raw: Vec<u8> = rf.read_zs(&lang).unwrap();
            let before: Vec<Entry> = sarc::parse(&raw).unwrap();
            let edited: Vec<u8> = edit_language_sarc(&raw, 49, 16).unwrap();
            let after: Vec<Entry> = sarc::parse(&edited).unwrap();
            assert_eq!(before.len(), after.len(), "{lang}");
            for path in FULL_LAYOUT_FILES {
                let was: &[u8] = &sarc::get(&before, path).unwrap().data;
                let now: &[u8] = &sarc::get(&after, path).unwrap().data;
                for name in names_of(was) {
                    assert_eq!(raw_of(now, &name), raw_of(was, &name), "{lang} {path} {name}");
                }
                assert_eq!(markup_of(now, NUM_PANE.0), "49", "{lang} {path}");
                assert_eq!(markup_of(now, TOTAL_PANE.0), "16", "{lang} {path}");
                assert_eq!(markup_of(now, NAME_PANE.0), tag, "{lang} {path}");
                assert_eq!(markup_of(now, TIME_PANE.0), time, "{lang} {path}");
            }
            let ps_now: &[u8] = &sarc::get(&after, PLAYER_STATUS_FILE).unwrap().data;
            assert_eq!(markup_of(ps_now, NUM_PANE.0), "49", "{lang}");
            assert_eq!(markup_of(ps_now, TOTAL_PANE.0), "16", "{lang}");
            assert_eq!(markup_of(ps_now, NAME_PANE.0), tag, "{lang}");
        }
    }
}
