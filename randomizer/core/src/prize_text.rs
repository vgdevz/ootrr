pub mod ammo;
pub mod data;
pub mod dig;
pub mod plan;
pub mod show;

use std::collections::BTreeSet as BS;

use crate::error::{Error as E, Res};
use crate::msbt::{self, Msbt, Tok};
use crate::npc_hints::{self, Opts as NpcOpts, PAGE};
use crate::romfs::Romfs;
use crate::sarc;
use crate::settings::seed::SeedFile;
use crate::settings::Settings;
use crate::slice::data::Data;
use crate::staging::Out;

use plan::Edit;

pub const SETTING: &str = "prize_text";
pub const NUM: u16 = 620;
pub const REVEAL: &str = "prize_reveal";
pub const REVEAL_NUM: u16 = 750;
pub const MYSTERY: &str = "a mystery item";
pub const NOTE: &str = "Minigame hosts and NPCs say a mystery item until the reward is earned, then name what the seed places (all languages, English text).";
pub const NOTE_REVEAL: &str = "Minigame hosts, NPCs and signs name their shuffled item from the start, and 10 rupees for ammo while Link lacks its bag (all languages, English text). The counters at Talon's and the Potion Shop show the real item.";

const BIG: &str = "{0.2:7d00}";
const SHEIK_HINT: &str = "One more thing, Link.";

pub fn read(s: &Settings, bad: &mut Vec<String>) -> bool {
    s.flag(SETTING).unwrap_or_else(|e| {
        bad.push(e.to_string());
        false
    })
}

pub fn read_reveal(s: &Settings, bad: &mut Vec<String>) -> bool {
    s.flag(REVEAL).unwrap_or_else(|e| {
        bad.push(e.to_string());
        false
    })
}

pub fn note(reveal: bool) -> &'static str {
    if reveal { NOTE_REVEAL } else { NOTE }
}

fn kept_code(t: &Tok) -> bool {
    match t {
        Tok::Code { grp: 3, kind: 0, .. } => true,
        Tok::Code { grp: 4, kind: 0, .. } => true,
        Tok::Code { grp: 1, kind: 2, .. } => true,
        Tok::Code { grp: 0, kind: 2, .. } => true,
        Tok::Code { grp: 0, kind: 3, args } => args.as_slice() == [0x01, 0x00],
        _ => false,
    }
}

fn lead_codes(old: &[Tok]) -> Vec<Tok> {
    old.iter().take_while(|t| !matches!(t, Tok::Text(_))).filter(|t| kept_code(t)).cloned().collect()
}

fn later_codes(lead: &[Tok]) -> Vec<Tok> {
    lead.iter().filter(|t| !matches!(t, Tok::Code { grp: 4, .. } | Tok::Code { grp: 0, kind: 2, .. })).cloned().collect()
}

fn once(text: &str, code: &str) -> String {
    match text.split_once(code) {
        Some((a, b)) => format!("{a}{code}{}", b.replace(code, "")),
        None => text.to_string(),
    }
}

fn hint_tail(old: &[Tok]) -> Option<String> {
    let raw: String = msbt::to_markup(old);
    let marker: String = format!("{PAGE}{SHEIK_HINT}");
    let at: usize = raw.find(&marker)?;
    Some(raw[at..].to_string())
}

fn render(old: &[Tok], body: &str, keep_hint: bool) -> Res<Vec<Tok>> {
    let lead: Vec<Tok> = lead_codes(old);
    let first: String = msbt::to_markup(&lead);
    let rest: String = msbt::to_markup(&later_codes(&lead));
    let laid: String = npc_hints::layout(body, &rest);
    let tail: &str = laid.strip_prefix(&rest).ok_or(E::Format("prize text: a rewritten line has no text"))?;
    let mut out: String = once(&format!("{first}{tail}"), BIG);
    if keep_hint
        && let Some(extra) = hint_tail(old)
    {
        out.push_str(&extra);
    }
    msbt::from_markup(&out)
}

pub fn apply_archive(raw: &[u8], edits: &[Edit]) -> Res<Vec<u8>> {
    if edits.is_empty() {
        return Ok(raw.to_vec());
    }
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let files: BS<&str> = edits.iter().map(|e| e.file).collect();
    for file in files {
        let e: &sarc::Entry = sarc::get(&es, file).ok_or_else(|| E::Msg(format!("prize text: the language archive has no {file}")))?;
        let mut m: Msbt = msbt::parse(&e.data)?;
        for ed in edits.iter().filter(|x| x.file == file) {
            let old: Vec<Tok> = m.text(ed.key).map_err(|_| E::Msg(format!("prize text: {file} has no line {}", ed.key)))?;
            m.put_tokens(ed.key, &render(&old, &ed.body, ed.keep_hint)?)?;
            for (n, alt) in ed.short.iter().enumerate() {
                m.put_tokens(&ammo::short_key(ed.key, n + 1), &render(&old, alt, ed.keep_hint)?)?;
            }
        }
        sarc::set(&mut es, file, m.write()?);
    }
    sarc::write(&es)
}

pub fn stage_text(rf: &mut Romfs, d: &Data, on: bool, reveal: bool, any_fish: bool, npc: &NpcOpts, seed: &SeedFile, more: &mut Vec<Out>) -> Res<()> {
    if !on {
        return Ok(());
    }
    let edits: Vec<Edit> = plan::edits(d, seed, any_fish, npc, reveal);
    if edits.is_empty() {
        return Ok(());
    }
    for l in crate::hints::languages(rf)? {
        crate::dungeon_grant::merge(rf, more, &l, |raw: &[u8]| apply_archive(raw, &edits))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bfevfl::{Bf, Flow, Kind, Val};
    use crate::npc_hints::{visible, Kind as NpcKind, LINES, WIDTH};
    use data::{DAMPE, DAMPE_RACE_LOC, ENTRIES, FAIRY_DIN, FISHING, FROGS, MIDO_LOCS, MIDO_SIGN, POTION, SHEIK, SIGNS, TALON};
    use std::collections::BTreeMap as BM;
    use std::path::PathBuf as PB;

    const ITEM: &str = "Lens of Truth";

    fn romfs() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Romfs::open(&p).ok()
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn seed(pairs: &[(&str, &str)]) -> SeedFile {
        let m: BM<String, String> = pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        SeedFile::new("s", &Settings::default(), "g", m).unwrap()
    }

    fn plain(t: &str) -> String {
        let mut out: String = String::new();
        let mut code: bool = false;
        for c in t.replace(PAGE, " ").replace('\n', " ").chars() {
            match c {
                '{' => code = true,
                '}' => code = false,
                _ if !code => out.push(c),
                _ => {}
            }
        }
        out.split_whitespace().collect::<Vec<&str>>().join(" ")
    }

    fn fits(t: &str) -> bool {
        t.split(PAGE).all(|p| p.split('\n').count() <= LINES && p.split('\n').all(|l| visible(l) <= WIDTH))
    }

    fn markup(raw: &[u8], file: &str, key: &str) -> String {
        let es: Vec<sarc::Entry> = sarc::parse(raw).unwrap();
        let m: Msbt = msbt::parse(&sarc::get(&es, file).unwrap().data).unwrap();
        msbt::to_markup(&m.text(key).unwrap())
    }

    fn all_shuffled() -> SeedFile {
        let mut m: BM<String, String> = BM::new();
        for e in ENTRIES {
            for &loc in e.locs {
                m.insert(loc.to_string(), ITEM.to_string());
            }
        }
        for loc in MIDO_LOCS {
            m.insert(loc.to_string(), ITEM.to_string());
        }
        SeedFile::new("all", &Settings::default(), "g", m).unwrap()
    }

    #[test]
    fn every_entry_location_is_real_and_no_line_is_defined_twice() {
        let d: Data = Data::load().unwrap();
        let mut keys: BS<(&str, &str)> = BS::new();
        for e in ENTRIES {
            for &loc in e.locs {
                assert!(d.vanilla_of(loc).is_some(), "missing vanilla for {loc}");
                assert!(d.cat.by_name(loc).is_some() || d.flow.by_name(loc).is_some() || d.pots.get(loc).is_some(), "unknown loc {loc}");
            }
            for s in e.lines {
                assert!(keys.insert((e.file, s.key)), "duplicate line {} {}", e.file, s.key);
            }
        }
        assert!(keys.insert((SIGNS, MIDO_SIGN)));
        for &(k, _) in &data::DAMPE_SECOND {
            assert!(keys.insert((DAMPE, k)));
        }
        for &(k, _) in &data::SHEIK_LINES {
            assert!(keys.insert((SHEIK, k)));
        }
    }

    #[test]
    fn unshuffled_locations_never_change_any_line() {
        let d: Data = Data::load().unwrap();
        let empty: SeedFile = seed(&[]);
        for reveal in [false, true] {
            assert!(plan::edits(&d, &empty, true, &NpcOpts::default(), reveal).is_empty(), "reveal={reveal}");
        }
    }

    #[test]
    fn vanilla_non_progressive_is_hidden_when_reveal_off_and_kept_when_reveal_on() {
        let d: Data = Data::load().unwrap();
        let s: SeedFile = seed(&[("LLR Talons Chickens", "Bottle with Milk"), (DAMPE_RACE_LOC, "Progressive Hookshot"), ("ZD Diving Minigame", "Progressive Scale")]);
        let hidden: Vec<Edit> = plan::edits(&d, &s, true, &NpcOpts::default(), false);
        for key in ["Talk_29", "Talk_28", "Talk_30"] {
            assert!(hidden.iter().any(|e| e.file == TALON && e.key == key), "Talon {key} must be hidden");
        }
        assert!(!hidden.iter().any(|e| e.file == TALON && e.key == "Talk_09_2"), "vanilla non-progressive after line can stay");
        for key in ["Talk_14", "Talk_15", "Talk_16", "Talk_17"] {
            assert!(hidden.iter().any(|e| e.file == DAMPE && e.key == key), "Dampe {key} must be hidden even if Hookshot is home");
        }
        let shown: Vec<Edit> = plan::edits(&d, &s, true, &NpcOpts::default(), true);
        assert!(!shown.iter().any(|e| e.file == TALON), "non-progressive milk home keeps vanilla when reveal on");
        assert!(shown.iter().any(|e| e.file == DAMPE && e.key == "Talk_03" && e.body.contains("Progressive Hookshot")));
        assert!(shown.iter().any(|e| e.file == data::DIVING && e.key == "Talk_67" && e.body.contains("Progressive Scale")));
    }

    #[test]
    fn mystery_mode_hides_before_lines_and_names_after_lines() {
        let d: Data = Data::load().unwrap();
        let s: SeedFile = all_shuffled();
        let hidden: Vec<Edit> = plan::edits(&d, &s, true, &NpcOpts::default(), false);
        for e in ENTRIES {
            for spec in e.lines {
                let ed: &Edit = hidden.iter().find(|x| x.file == e.file && x.key == spec.key).unwrap_or_else(|| panic!("missing {} {}", e.file, spec.key));
                match spec.phase {
                    data::Phase::Before => {
                        assert!(!ed.body.contains(ITEM), "before line leaked item: {} {}: {}", e.file, spec.key, ed.body);
                        assert!(ed.asks.is_empty() && ed.short.is_empty());
                    }
                    data::Phase::After => {
                        if spec.text.contains("%1") {
                            assert!(ed.body.contains(ITEM) && !ed.body.contains(MYSTERY), "after line did not name item: {} {}: {}", e.file, spec.key, ed.body);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn frog_character_hint_is_preserved_over_prize_mystery() {
        let d: Data = Data::load().unwrap();
        let s: SeedFile = seed(&[("ZR Frogs Bug Game", ITEM)]);
        let with_frog: NpcOpts = NpcOpts { on: [NpcKind::Frogs].into() };
        assert!(!plan::edits(&d, &s, true, &with_frog, false).iter().any(|e| e.file == FROGS && e.key == "Talk_19"));
        assert!(plan::edits(&d, &s, true, &NpcOpts::default(), false).iter().any(|e| e.file == FROGS && e.key == "Talk_19"));
    }

    #[test]
    fn tiered_chest_ice_trap_names_its_disguise_and_never_rupees_or_ice_trap() {
        let d: Data = Data::load().unwrap();
        let mut s: SeedFile = seed(&[(DAMPE_RACE_LOC, "Rupees (5)"), ("KF Kokiri Sword Chest", "Rupees (5)")]);
        s.cold.insert(DAMPE_RACE_LOC.to_string(), "Progressive Hookshot".to_string());
        s.cold.insert("KF Kokiri Sword Chest".to_string(), "Bow".to_string());
        let eds: Vec<Edit> = plan::edits(&d, &s, true, &NpcOpts::default(), true);
        let dampe: &Edit = eds.iter().find(|e| e.file == DAMPE && e.key == "Talk_03").unwrap();
        assert!(dampe.body.contains("a Progressive Hookshot") && !dampe.body.contains("5 rupees") && !dampe.body.contains("Ice Trap"), "{}", dampe.body);
        let kokiri: &Edit = eds.iter().find(|e| e.file == data::KOKIRI && e.key == "Talk_21_2").unwrap();
        assert!(kokiri.body.contains("a Progressive Bow") && !kokiri.body.contains("5 rupees"), "{}", kokiri.body);
        let raw: SeedFile = seed(&[("GC Near Bed Pot 2", crate::frost::TRAP), ("KF Kokiri Sword Chest", crate::frost::TRAP)]);
        let (prep, traps): (SeedFile, Vec<crate::frost::Trap>) = crate::frost::prepare(&raw).unwrap();
        assert_eq!(prep.cold.len(), traps.len());
        let eds2: Vec<Edit> = plan::edits(&d, &prep, true, &NpcOpts::default(), true);
        for t in &traps {
            let phrase: String = npc_hints::item_phrase(&t.look);
            assert!(eds2.iter().any(|e| e.body.contains(&phrase)), "{} did not name disguise {phrase}", t.loc);
        }
    }

    #[test]
    fn settings_are_numbered_in_dev_tipped_and_default_off() {
        let sc: &crate::settings::model::Schema = crate::settings::schema();
        for (id, num) in [(SETTING, NUM), (REVEAL, REVEAL_NUM)] {
            let x: &crate::settings::model::Setting = sc.get(id).unwrap();
            assert_eq!(x.num, num);
            assert_eq!(sc.settings.iter().filter(|s| s.num == num).count(), 1);
            assert!(!x.tip.contains("ntested"), "{id}: {}", x.tip);
            assert!(!x.tip.contains(';') && !x.tip.contains('\u{2014}'), "{id}: {}", x.tip);
        }
        let mut st: Settings = Settings::default();
        assert!(!crate::slice::support::plan(&st).unwrap().rewards.prize_text);
        st.set(REVEAL, crate::settings::Value::Bool(true)).unwrap();
        assert!(!crate::slice::support::plan(&st).unwrap().rewards.prize_reveal);
        st.set(SETTING, crate::settings::Value::Bool(true)).unwrap();
        let r: crate::flow_extra::Rewards = crate::slice::support::plan(&st).unwrap().rewards;
        assert!(r.prize_text && r.prize_reveal);
    }

    #[test]
    fn all_sixteen_languages_apply_cleanly_fit_boxes_and_preserve_sheik_hint() {
        let Some(mut rf) = romfs() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let s: SeedFile = all_shuffled();
        let mut sheik_seed: SeedFile = s.clone();
        sheik_seed.placements.insert("KF Kokiri Sword Chest".to_string(), "Light Arrows".to_string());
        let npc_sheik: NpcOpts = NpcOpts { on: [NpcKind::Sheik].into() };
        let hint_edits: Vec<npc_hints::Edit> = npc_hints::edits(&d, &sheik_seed, &npc_sheik);
        let langs: Vec<String> = crate::hints::languages(&rf).unwrap();
        assert_eq!(langs.len(), 16);
        for reveal in [false, true] {
            let eds: Vec<Edit> = plan::edits(&d, &sheik_seed, true, &NpcOpts::default(), reveal);
            assert!(eds.iter().any(|e| e.file == POTION && e.key == "Talk_110"));
            assert!(eds.iter().any(|e| e.file == FAIRY_DIN && e.key == "Dm_FairyFountain_Din_0006_01"));
            for l in &langs {
                let raw: Vec<u8> = rf.read_zs(l).unwrap();
                let hinted: Vec<u8> = npc_hints::apply(&raw, &hint_edits).unwrap();
                let out: Vec<u8> = apply_archive(&hinted, &eds).unwrap();
                for ed in &eds {
                    let got: String = markup(&out, ed.file, ed.key);
                    assert!(msbt::from_markup(&got).is_ok(), "{l} {} {}: {got}", ed.file, ed.key);
                    assert!(!got.contains("{0.0:"), "{l} {} {} kept ruby tag: {got}", ed.file, ed.key);
                    if ed.file != SHEIK {
                        assert!(fits(&got), "{l} {} {} overflows box: {got}", ed.file, ed.key);
                    } else {
                        assert!(plain(&got).contains("Light Arrows") && !plain(&got).contains("Kakariko"), "{l} {}: {got}", ed.key);
                    }
                }
            }
        }
    }

    #[test]
    fn every_flow_backed_ammo_line_patches_its_flow_and_adds_short_messages() {
        let Some(mut rf) = romfs() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let mut m: BM<String, String> = BM::new();
        for e in ENTRIES {
            for &loc in e.locs {
                m.insert(loc.to_string(), "Bombs (10)".to_string());
            }
        }
        let s: SeedFile = SeedFile::new("ammo", &Settings::default(), "g", m).unwrap();
        let eds: Vec<Edit> = plan::edits(&d, &s, true, &NpcOpts::default(), true);
        let grouped: BM<&str, Vec<ammo::Fork>> = ammo::by_flow(&eds);
        assert!(!grouped.is_empty());
        for (flow, forks) in &grouped {
            let mut b: Bf = Bf::parse(&rf.read_zs(&format!("Event/EventFlow/{flow}.bfevfl.zs")).unwrap()).unwrap();
            let refs: Vec<&ammo::Fork> = forks.iter().collect();
            ammo::patch(&mut b, &refs).unwrap();
            assert!(ammo::patch(&mut b, &refs).is_err(), "{flow} allowed double patch");
            assert_eq!(Bf::parse(&b.write().unwrap()).unwrap(), b, "{flow}");
            let f: &Flow = &b.flows[0];
            for fk in forks {
                let want: Val = Val::Str(ammo::message(fk.file, &ammo::short_key(fk.key, 1)));
                assert!(f.events.iter().any(|e| e.kind.params().is_some_and(|c| c.items.iter().any(|(_, v)| *v == want))), "{flow} missing {want:?}");
                for entry in &f.entries {
                    for &sub in &entry.subs {
                        assert!(matches!(f.events[usize::from(sub)].kind, Kind::Sub { .. } | Kind::SubSwitch { .. }), "{flow} entry {} sub {sub} is not a sub call", entry.name);
                    }
                }
            }
        }
        let lang: String = crate::hints::languages(&rf).unwrap().into_iter().next().unwrap();
        let out: Vec<u8> = apply_archive(&rf.read_zs(&lang).unwrap(), &eds).unwrap();
        for ed in eds.iter().filter(|e| !e.short.is_empty()) {
            let short: String = markup(&out, ed.file, &ammo::short_key(ed.key, 1));
            assert!(plain(&short).contains(ammo::short(if ed.file == FROGS { crate::flow_extra::frogs::BUG } else { "" })), "{} {}: {short}", ed.file, ed.key);
        }
        assert!(grouped.contains_key("Npc_Hylia_020_Shop_Child"));
        assert!(grouped.contains_key("Dm_FairyFountain_Din"));
        assert!(grouped.contains_key("SageOfWater"));
        assert!(grouped.contains_key("MiniGame_Fishing"));
        assert_eq!(FISHING, "EventFlowMsg/MiniGame_Fishing.msbt");
    }

    #[test]
    fn full_build_passes_flow_loads_and_rewrites_all_languages() {
        let Some(mut rf) = romfs() else {
            return;
        };
        let root: PB = ootrr_game::test_romfs::path();
        let d: Data = Data::load().unwrap();
        let mut st: Settings = Settings::default();
        st.set(SETTING, crate::settings::Value::Bool(true)).unwrap();
        st.set(REVEAL, crate::settings::Value::Bool(true)).unwrap();
        st.set(crate::flow_extra::potion::SETTING, crate::settings::Value::Bool(true)).unwrap();
        let o: crate::slice::GenOpts = crate::slice::GenOpts {
            plando: vec![
                crate::slice::plando::parse("LLR Talons Chickens=Bombs (5)").unwrap(),
                crate::slice::plando::parse("Market Potion Shop Free Bottle=Lens of Truth").unwrap(),
            ],
            ..Default::default()
        };
        let sf: SeedFile = crate::slice::generate::generate_data(&d, &st, "prize full", &o).unwrap().seed_file;
        let load: PB = std::env::temp_dir().join(format!("ootrr_prize_full_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&load);
        let out: PB = crate::slice::edit::build(&sf, &root, &load, "prize full").unwrap().root.join("romfs");
        assert!(crate::flow_extra::analyzed::worked(&mut rf, &out).unwrap().is_none(), "flow-loads failed on prize_text build");
        for l in crate::hints::languages(&rf).unwrap() {
            let file: PB = l.split('/').fold(out.clone(), |a, s| a.join(s));
            let raw: Vec<u8> = rf.zs.decompress(&std::fs::read(&file).unwrap()).unwrap();
            assert!(plain(&markup(&raw, TALON, "Talk_29")).contains("5 Bombs"), "{l}");
            assert!(plain(&markup(&raw, TALON, &ammo::short_key("Talk_29", 1))).contains(ammo::SHORT), "{l}");
            assert!(plain(&markup(&raw, POTION, "Talk_110")).contains("Lens of Truth"), "{l}");
        }
        let _ = std::fs::remove_dir_all(&load);
    }
}
