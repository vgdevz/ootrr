
use crate::bfevfl::{Bf, Case, Cont, Flow, Kind, Val};
use crate::error::{Error, Res};
use crate::msbt::{self, Msbt};
use crate::romfs::Romfs;
use crate::staging::Out;
use crate::start_state::{query_slot, slot};

pub const FLOW: &str = "Common_Dungeon_OpenShutterMove";
pub const ENTRY: &str = "UnlockGanonBossRoomMoveTo0";
pub const MSG: &str = "EventFlowMsg/NaviHint.msbt";
pub const MSG_ID: &str = "EventFlowMsg/NaviHint";
const PREFIX: &str = "OOTRRGanonDoor";
const LABEL: &str = "OOTRR_GanonDoor_";
const NONE: u16 = 0xFFFF;
const ASKED: u32 = u32::MAX;
const VOICE: &str = "{3.0:0f0100}{4.0:0800526573706f6e736500}";
const INTRO: &str = "Link, I don't think you're equipped for this fight yet.";
const HEAD: &str = "You still need to locate:";
const ASK: &str = "Would you like to enter anyway?";
const YES: &str = "9996";
const NO: &str = "9997";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Need {
    pub name: &'static str,
    pub flags: &'static [&'static str],
}

pub const SWORD: Need = Need { name: "Master Sword", flags: &[crate::master_sword::GOT] };
pub const LONGSHOT: Need = Need { name: "Longshot", flags: &["IsGet.Item_Longshot"] };
pub const LIGHT: Need = Need { name: "Light Arrows", flags: &["IsGet.Item_Arrow_Light", "IsGet.Pouch_Range_BowAndArrow_Light"] };
pub const BOW: Need = Need { name: "Bow", flags: &["IsGet.Weapon_Range_Bow", "IsGet.Item_Quiver_Small"] };
pub const MAGIC: Need = Need { name: "Magic", flags: &["IsGet.Item_FairyBless_MP", "IsGet.Item_FairyBless_MPDouble"] };
pub const SOUL: Need = Need { name: "Ganondorf's Soul", flags: &[crate::boss_souls::GANON_FLAG] };

pub fn needs(master_sword: bool, skip_escape: bool, ganon_soul: bool) -> Vec<Need> {
    let mut v: Vec<Need> = Vec::new();
    if master_sword {
        v.push(SWORD);
    }
    if !skip_escape {
        v.push(LONGSHOT);
    }
    v.extend([LIGHT, BOW, MAGIC]);
    if ganon_soul {
        v.push(SOUL);
    }
    v
}

fn label(missing: u32) -> String {
    if missing == ASKED {
        format!("{LABEL}Ask")
    } else if missing == 0 {
        format!("{LABEL}Intro")
    } else {
        format!("{LABEL}{missing}")
    }
}

/// The lines of Navi's list: the heading, then the missing names, comma separated and wrapped
/// whole to the talk box width.
pub fn lines(needs: &[Need], missing: u32) -> Vec<String> {
    let names: Vec<&str> = needs.iter().enumerate().filter(|(i, _)| missing & (1 << i) != 0).map(|(_, n)| n.name).collect();
    let mut out: Vec<String> = vec![HEAD.to_string()];
    let mut cur: String = String::new();
    for (i, n) in names.iter().enumerate() {
        let word: String = if i + 1 < names.len() { format!("{n},") } else { (*n).to_string() };
        if !cur.is_empty() && cur.len() + 1 + word.len() > crate::npc_hints::WIDTH {
            out.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(&word);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Navi's list as message markup. A box holds three lines, so a longer list goes on in more
/// boxes of the same message.
pub fn list(needs: &[Need], missing: u32) -> String {
    lines(needs, missing).chunks(crate::npc_hints::LINES).map(|c| c.join("\n")).collect::<Vec<String>>().join(crate::npc_hints::PAGE)
}

fn cont(items: Vec<(&str, Val)>) -> Cont {
    Cont { items: items.into_iter().map(|(k, v)| (k.to_string(), v)).collect() }
}

fn talk(f: &mut Flow, missing: u32, next: u16) -> Res<u16> {
    let (a, x): (u16, u16) = slot(f, "Npc_Navi", "EventTalk")?;
    let no: Val = Val::Bool(0);
    let asks: bool = missing == ASKED;
    let n = |v: &str| -> Val { Val::Int(if asks { v.parse().unwrap_or(0) } else { 0 }) };
    let c: Cont = cont(vec![
        ("IsWaitEnd", Val::Bool(1)),
        ("IsCloseDialog", Val::Bool(1)),
        ("EndDialogOption", Val::Int(0)),
        ("IsAnimeDriven", no.clone()),
        ("IsPlayASAllSlot", no.clone()),
        ("ChoiceNumber", Val::Int(if asks { 2 } else { 0 })),
        ("ChoiceLabel1", n(YES)),
        ("ChoiceLabel2", n(NO)),
        ("ChoiceLabel3", Val::Int(0)),
        ("ChoiceLabel4", Val::Int(0)),
        ("ChoiceDefaultNo", Val::Int(if asks { 1 } else { 0 })),
        ("ChoiceCancelNo", Val::Int(if asks { 1 } else { 0 })),
        ("IsNotBecomeSpeaker", no.clone()),
        ("ChangeMstxtForActor", no.clone()),
        ("IsAnonymous", no.clone()),
        ("NotPlayLipSyncAnim", no.clone()),
        ("IsOverrideStyle", no.clone()),
        ("OverrideStyle", Val::Int(0)),
        ("IsNotOpenIfSkipedMostRecent", no),
        ("ASName", Val::Str(String::new())),
        ("MessageId", Val::Str(format!("{MSG_ID}:{}", label(missing)))),
        ("MaintainPerformanceState", Val::Int(0)),
    ]);
    f.push_as(PREFIX, Kind::Action { next, actor: a, act: x, params: Some(c) })
}

fn ask(f: &mut Flow, flag: &str, yes: u16, no: u16) -> Res<u16> {
    let (a, q): (u16, u16) = query_slot(f, "GameDataActor", "EventQueryIsGameDataBool")?;
    let c: Cont = cont(vec![("GameDataName", Val::Str(flag.to_string())), ("Index", Val::Int(-1))]);
    f.push_as(PREFIX, Kind::Switch { actor: a, query: q, cases: vec![Case { val: 0, ev: yes }, Case { val: 1, ev: no }], params: Some(c) })
}

fn check(f: &mut Flow, needs: &[Need], i: usize, missing: u32, open: u16) -> Res<u16> {
    if i == needs.len() {
        if missing == 0 {
            return Ok(open);
        }
        if needs.iter().position(|n| *n == SOUL).is_some_and(|s| missing & (1 << s) != 0) {
            let named: u16 = talk(f, missing, NONE)?;
            return talk(f, 0, named);
        }
        let (a, q): (u16, u16) = query_slot(f, "GameSystemActor", "EventQueryTalkChoice2")?;
        let pick: u16 = f.push_as(PREFIX, Kind::Switch { actor: a, query: q, cases: vec![Case { val: 0, ev: open }, Case { val: 1, ev: NONE }], params: None })?;
        let asked: u16 = talk(f, ASKED, pick)?;
        let named: u16 = talk(f, missing, asked)?;
        return talk(f, 0, named);
    }
    let have: u16 = check(f, needs, i + 1, missing, open)?;
    let lack: u16 = check(f, needs, i + 1, missing | (1 << i), open)?;
    let mut at: u16 = lack;
    for flag in needs[i].flags.iter().rev() {
        at = ask(f, flag, have, at)?;
    }
    Ok(at)
}

pub fn patch(b: &mut Bf, needs: &[Need]) -> Res<()> {
    if needs.is_empty() || needs.len() > 8 {
        return Err(Error::Format("ganon door: the door needs between one and eight things"));
    }
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == FLOW).ok_or(Error::Format("ganon door: the shutter flow is missing"))?;
    if f.events.iter().any(|e| e.name.starts_with(PREFIX)) {
        return Err(Error::Format("ganon door: the shutter flow was already patched"));
    }
    let e: usize = f.entries.iter().position(|e| e.name == ENTRY).ok_or(Error::Format("ganon door: the shutter flow has no Ganon boss room entry, the game files differ"))?;
    let open: u16 = f.entries[e].main;
    let first: u16 = check(f, needs, 0, 0, open)?;
    f.entries[e].main = first;
    Ok(())
}

pub fn apply_text(raw: &[u8], needs: &[Need]) -> Res<Vec<u8>> {
    let mut es: Vec<crate::sarc::Entry> = crate::sarc::parse(raw)?;
    let mut m: Msbt = msbt::parse(&crate::sarc::get(&es, MSG).ok_or(Error::Format("ganon door: the language archive has no NaviHint texts"))?.data)?;
    m.put_markup(&label(0), &format!("{VOICE}{INTRO}"))?;
    m.put_markup(&label(ASKED), ASK)?;
    m.put_markup(YES, "Yes")?;
    m.put_markup(NO, "No")?;
    for missing in 1..(1u32 << needs.len()) {
        m.put_markup(&label(missing), &list(needs, missing))?;
    }
    crate::sarc::set(&mut es, MSG, m.write()?);
    crate::sarc::write(&es)
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &std::path::Path, needs: &[Need]) -> Res<()> {
    crate::story_skip::stage_late(rf, late, work, FLOW, |b| patch(b, needs))?;
    for l in crate::hints::languages(rf)? {
        crate::story_skip::stage_late_file(rf, late, work, &l, |raw| apply_text(raw, needs))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(n: usize) -> u32 {
        (1u32 << n) - 1
    }

    fn pages(t: &str) -> Vec<Vec<String>> {
        t.split(crate::npc_hints::PAGE).map(|p| p.split('\n').map(str::to_string).collect()).collect()
    }

    #[test]
    fn the_soul_joins_the_list_only_with_its_setting_and_reads_the_soul_flag() {
        assert_eq!(needs(true, false, true).last(), Some(&SOUL));
        assert!(!needs(true, false, false).contains(&SOUL));
        assert_eq!(needs(true, false, true).len(), 6);
        assert_eq!(needs(false, true, false).len(), 3);
        let ganon: &crate::boss_souls::Boss = crate::boss_souls::of_tag("Ganon").unwrap();
        assert_eq!(SOUL.flags, &[ganon.flag]);
    }

    #[test]
    fn every_list_fits_the_talk_box_and_names_each_missing_thing_once_in_order() {
        for (sword, skip, soul) in [(true, false, true), (false, true, true), (true, false, false), (false, true, false)] {
            let n: Vec<Need> = needs(sword, skip, soul);
            for missing in 1..=all(n.len()) {
                let t: String = list(&n, missing);
                let ps: Vec<Vec<String>> = pages(&t);
                assert_eq!(ps[0][0], HEAD);
                for p in &ps {
                    assert!(!p.is_empty() && p.len() <= crate::npc_hints::LINES, "{t:?}");
                    assert!(p.iter().all(|l| !l.is_empty() && l.chars().count() <= crate::npc_hints::WIDTH), "{t:?}");
                }
                let named: String = ps.concat()[1..].join(" ");
                let want: Vec<&str> = n.iter().enumerate().filter(|(i, _)| missing & (1 << i) != 0).map(|(_, x)| x.name).collect();
                assert_eq!(named, want.join(", "), "{t:?}");
            }
        }
        let six: Vec<Need> = needs(true, false, true);
        assert_eq!(lines(&six, all(6)), vec![HEAD, "Master Sword, Longshot, Light Arrows, Bow,", "Magic, Ganondorf's Soul"]);
    }

    #[test]
    fn a_list_longer_than_a_box_goes_on_in_another_box() {
        const LONG: [Need; 8] = [
            Need { name: "A Rather Long Thing To Find", flags: &["a"] },
            Need { name: "Another Rather Long Thing", flags: &["b"] },
            Need { name: "A Third Long Thing Here", flags: &["c"] },
            Need { name: "And A Fourth Long Thing", flags: &["d"] },
            Need { name: "Five Long Things So Far", flags: &["e"] },
            Need { name: "Six Long Things Now", flags: &["f"] },
            Need { name: "Seven Long Things", flags: &["g"] },
            Need { name: "Eight Long Things", flags: &["h"] },
        ];
        let t: String = list(&LONG, all(8));
        let ps: Vec<Vec<String>> = pages(&t);
        assert!(ps.len() >= 2, "{t:?}");
        assert!(ps.iter().all(|p| p.len() <= crate::npc_hints::LINES));
        assert_eq!(list(&LONG, 1), format!("{HEAD}\nA Rather Long Thing To Find"));
    }

    #[test]
    fn the_door_flow_and_texts_take_the_soul() {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            return;
        }
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let n: Vec<Need> = needs(true, false, true);
        let mut b: Bf = Bf::parse(&rf.read_zs(crate::boss_souls::ganon_door::PATH).unwrap()).unwrap();
        patch(&mut b, &n).unwrap();
        let f: &Flow = b.flows.iter().find(|f| f.name == FLOW).unwrap();
        let asked: Vec<String> = f
            .events
            .iter()
            .filter(|e| e.name.starts_with(PREFIX))
            .filter_map(|e| match &e.kind {
                Kind::Switch { params: Some(c), .. } => c.items.iter().find(|(k, _)| k == "GameDataName").and_then(|(_, v)| if let Val::Str(s) = v { Some(s.clone()) } else { None }),
                _ => None,
            })
            .collect();
        assert!(asked.iter().any(|a| a == crate::boss_souls::GANON_FLAG), "the door never asks for the soul");
        let lang: String = crate::hints::languages(&rf).unwrap().into_iter().next().unwrap();
        let raw: Vec<u8> = rf.read_zs(&lang).unwrap();
        let out: Vec<crate::sarc::Entry> = crate::sarc::parse(&apply_text(&raw, &n).unwrap()).unwrap();
        let m: Msbt = msbt::parse(&crate::sarc::get(&out, MSG).unwrap().data).unwrap();
        let t: String = msbt::to_markup(&m.text(&label(all(6))).unwrap());
        assert!(t.contains("Ganondorf's Soul") && t.contains("Master Sword"), "{t}");
        assert!(m.find(&label(1 << 5)).is_some());
    }
}
