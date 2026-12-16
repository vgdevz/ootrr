use crate::error::{Error as E, Res};
use crate::msbt::{self, Msbt, Tok};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::Out;

use crate::qol::Have;

pub const FILE: &str = "LayoutMsg/SimpleInfo_00.msbt";
pub const LABEL: &str = "CannotUseScrubBusinessSeedBattle";
pub const USE_LABEL: &str = "CannotUseAmiiboHere";
pub const JAPANESE: &str = "JPja";

pub const TEXTS: [(&str, &str); 16] = [
    ("CNzh", "在战斗中不能使用这个。"),
    ("EUde", "Im Kampf kannst du das nicht verwenden."),
    ("EUen", "You cannot use that during combat."),
    ("EUes", "No es posible usar eso en combate."),
    ("EUfr", "Impossible d'utiliser cela en plein combat."),
    ("EUit", "Mentre combatti, non puoi usare questo."),
    ("EUnl", "Je kunt dat niet gebruiken tijdens een gevecht."),
    ("EUpl", "Nie możesz tego używać podczas walki."),
    ("EUru", "В бою невозможно использовать это."),
    ("JPja", ""),
    ("KRko", "전투 중이므로 이것을 사용할 수 없다"),
    ("TWzh", "戰鬥中無法使用這個"),
    ("USen", "You cannot use that during combat."),
    ("USes", "No es posible usar eso en combate."),
    ("USfr", "Impossible d'utiliser cela en plein combat."),
    ("USpt", "Não é possível usar isso durante as batalhas."),
];

pub const JAPANESE_HEAD: &str = "戦闘中のため これを";
pub const JAPANESE_TAIL: &str = "使うことができない";

pub fn code(path: &str) -> &str {
    let name: &str = path.rsplit('/').next().unwrap_or(path);
    name.split('.').next().unwrap_or(name)
}

fn first_code(t: &[Tok]) -> Res<Tok> {
    t.iter().find(|k| matches!(k, Tok::Code { .. })).cloned().ok_or(E::Format("bottle notice: a Japanese line has no ruby code"))
}

fn japanese(m: &Msbt) -> Res<Vec<Tok>> {
    let battle: Vec<Tok> = m.text(LABEL)?;
    let usage: Vec<Tok> = m.text(USE_LABEL)?;
    Ok(vec![first_code(&battle)?, Tok::Text(JAPANESE_HEAD.to_string()), first_code(&usage)?, Tok::Text(JAPANESE_TAIL.to_string())])
}

pub fn reword(raw: &[u8], lang: &str) -> Res<Vec<u8>> {
    let text: &str = TEXTS.iter().find(|(c, _)| *c == lang).map(|(_, t)| *t).ok_or_else(|| E::Msg(format!("bottle notice: no text for {lang}")))?;
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let mut m: Msbt = msbt::parse(&sarc::get(&es, FILE).ok_or(E::Format("bottle notice: the language archive has no SimpleInfo_00"))?.data)?;
    let toks: Vec<Tok> = if lang == JAPANESE { japanese(&m)? } else { vec![Tok::Text(text.to_string())] };
    m.set_tokens(LABEL, &toks)?;
    if !sarc::set(&mut es, FILE, m.write()?) {
        return Err(E::Format("bottle notice: could not store SimpleInfo_00"));
    }
    sarc::write(&es)
}

pub fn stage(rf: &mut Romfs, have: Have) -> Res<Vec<Out>> {
    let mut outs: Vec<Out> = Vec::new();
    for l in crate::hints::languages(rf)? {
        let lang: String = code(&l).to_string();
        if !TEXTS.iter().any(|(c, _)| *c == lang) {
            continue;
        }
        outs.push(crate::qol::edit_zs(rf, have, &l, |raw| reword(raw, &lang))?);
    }
    Ok(outs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn languages_in_game() -> Option<(Romfs, Vec<String>)> {
        let p: std::ffi::OsString = ootrr_game::test_romfs::env_os()?;
        let rf: Romfs = Romfs::open(std::path::Path::new(&p)).unwrap();
        let l: Vec<String> = crate::hints::languages(&rf).unwrap();
        Some((rf, l))
    }

    fn label_of(raw: &[u8], label: &str) -> Vec<Tok> {
        let es: Vec<Entry> = sarc::parse(raw).unwrap();
        msbt::parse(&sarc::get(&es, FILE).unwrap().data).unwrap().text(label).unwrap()
    }

    fn plain(t: &[Tok]) -> String {
        t.iter().filter_map(|k| if let Tok::Text(s) = k { Some(s.as_str()) } else { None }).collect()
    }

    #[test]
    fn the_code_is_the_file_name_up_to_the_first_dot() {
        assert_eq!(code("Mals/USen.Product.110.sarc.zs"), "USen");
        assert_eq!(code("JPja.Product.110.sarc.zs"), "JPja");
    }

    #[test]
    fn english_reads_as_the_user_asked_and_no_text_names_the_scrub() {
        let en: &str = TEXTS.iter().find(|(c, _)| *c == "USen").unwrap().1;
        assert_eq!(en, "You cannot use that during combat.");
        assert_eq!(TEXTS.iter().find(|(c, _)| *c == "EUen").unwrap().1, en);
        for (c, t) in TEXTS {
            if c != JAPANESE {
                assert!(!t.is_empty() && !t.contains(';'), "{c}");
            }
        }
        let mut codes: Vec<&str> = TEXTS.iter().map(|(c, _)| *c).collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), TEXTS.len());
    }

    #[test]
    fn the_game_files_reword_the_label_in_every_language_and_touch_nothing_else() {
        let Some((mut rf, langs)) = languages_in_game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        assert_eq!(langs.len(), TEXTS.len());
        for l in langs {
            let lang: &str = code(&l);
            assert!(TEXTS.iter().any(|(c, _)| *c == lang), "{lang} has a text");
            let raw: Vec<u8> = rf.read_zs(&l).unwrap();
            let out: Vec<u8> = reword(&raw, lang).unwrap();
            let want: String = if lang == JAPANESE { format!("{JAPANESE_HEAD}{JAPANESE_TAIL}") } else { TEXTS.iter().find(|(c, _)| *c == lang).unwrap().1.to_string() };
            assert_eq!(plain(&label_of(&out, LABEL)), want, "{lang}");
            let (a, b): (Vec<Entry>, Vec<Entry>) = (sarc::parse(&raw).unwrap(), sarc::parse(&out).unwrap());
            assert_eq!(a.len(), b.len(), "{lang}");
            for (x, y) in a.iter().zip(b.iter()) {
                if x.name != FILE {
                    assert_eq!(x.data, y.data, "{lang} {}", x.name);
                }
            }
            let (ma, mb): (Msbt, Msbt) = (msbt::parse(&sarc::get(&a, FILE).unwrap().data).unwrap(), msbt::parse(&sarc::get(&b, FILE).unwrap().data).unwrap());
            let names: Vec<String> = ma.names().into_iter().map(|(n, _)| n.to_string()).collect();
            assert_eq!(names, mb.names().into_iter().map(|(n, _)| n.to_string()).collect::<Vec<String>>(), "{lang}");
            for n in names.iter().filter(|n| n.as_str() != LABEL) {
                assert_eq!(ma.raw(n), mb.raw(n), "{lang} {n}");
            }
            assert_ne!(ma.raw(LABEL), mb.raw(LABEL), "{lang}");
        }
    }

    #[test]
    fn the_flair_edits_and_the_notice_edit_survive_in_either_order() {
        let Some((mut rf, langs)) = languages_in_game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let l: String = langs.iter().find(|l| code(l) == "USen").unwrap().clone();
        let raw: Vec<u8> = rf.read_zs(&l).unwrap();
        let a: Vec<u8> = crate::flair::ui::edit_language_sarc(&reword(&raw, "USen").unwrap(), 49, 16).unwrap();
        let b: Vec<u8> = reword(&crate::flair::ui::edit_language_sarc(&raw, 49, 16).unwrap(), "USen").unwrap();
        assert_eq!(a, b);
        assert_eq!(plain(&label_of(&a, LABEL)), "You cannot use that during combat.");
        let es: Vec<Entry> = sarc::parse(&a).unwrap();
        let hud: Msbt = msbt::parse(&sarc::get(&es, crate::flair::ui::PLAYER_STATUS_FILE).unwrap().data).unwrap();
        assert!(hud.find(crate::flair::hud::NUM_PANE.0).is_some());
    }
}
