use crate::bfevfl::{Bf, Event, Flow, Kind, Val};
use crate::dungeon_text::is_english;
use crate::error::{Error, Res};
use crate::msbt::{self, Msbt, Tok};
use crate::romfs::Romfs;
use crate::sarc;
use crate::staging::Out;

pub const SETTING: &str = "fishing_any_fish";
pub const NUM: u16 = 162;
pub const FLOW: &str = "MiniGame_Fishing";
pub const MSG_FILE: &str = "EventFlowMsg/MiniGame_Fishing.msbt";
pub const SIZE: &str = "MiniGame_Fishing_KeepFishSize";
pub const SINKING: &str = "MiniGame_Fishing_UseSinkingLure";
pub const LOACH: &str = "MiniGame_Fishing_KeepLoach";
pub const LIMITS: [i32; 3] = [40, 50, 60];
pub const PRIZE_TALK: &str = "EventFlowMsg/MiniGame_Fishing:Talk_145";
const INT_QUERY: &str = "GameDataActor.EventQueryIsGameDataInt";
const BOOL_QUERY: &str = "GameDataActor.EventQueryIsGameDataBool";
const TALK: &str = "Npc_EventStarter.EventTalk";
const YES: u32 = 0;
const NO: u32 = 1;

pub const SWAPS: [(&str, &str, &str); 10] = [
    ("Talk_01", "a big enough", "any"),
    ("Talk_01_2", "a big enough", "any"),
    ("Talk_51", "a big enough", "any"),
    ("Talk_129", "a big enough", "any"),
    ("Talk_129_2", "a big enough", "any"),
    ("Talk_144", "It's seriously huge!", "That's a fine catch!"),
    ("Talk_145", "a BIG fish", "a fish"),
    ("Talk_152", "The\nbigger the fish, the fancier the", "Big or small,\nany fish wins a"),
    ("Talk_153", "a fish that's bigger than {0.3:0000}50 cm{0.3:ffff}", "{0.3:0000}any fish{0.3:ffff}, big or small"),
    ("Talk_154", "a fish that's bigger than {0.3:0000}60 cm{0.3:ffff}", "{0.3:0000}any fish{0.3:ffff}, big or small"),
];

pub const NOTE: &str = "The fishing pond owner gives the child prize and the adult prize for any fish you hand in, whatever its size, a loach or a fish caught with the sinking lure. The size checks at 40, 50 and 60 in MiniGame_Fishing read 0, the loach and sinking lure branches go the normal prize way, and the English pond lines say any fish wins. Always on.";

fn call(f: &Flow, e: &Event) -> Option<String> {
    match &e.kind {
        Kind::Switch { actor, query, .. } => f.actors.get(*actor as usize).and_then(|a| a.queries.get(*query as usize).map(|q| format!("{}.{q}", a.name))),
        Kind::Action { actor, act, .. } => f.actors.get(*actor as usize).and_then(|a| a.actions.get(*act as usize).map(|q| format!("{}.{q}", a.name))),
        _ => None,
    }
}

fn reads(f: &Flow, e: &Event, query: &str, flag: &str) -> bool {
    call(f, e).as_deref() == Some(query) && e.kind.params().and_then(|c| c.get("GameDataName")) == Some(&Val::Str(flag.to_string()))
}

fn value(e: &Event) -> Option<i32> {
    match e.kind.params().and_then(|c| c.get("Value")) {
        Some(Val::Int(n)) => Some(*n),
        _ => None,
    }
}

fn case(e: &Event, v: u32) -> Option<u16> {
    match &e.kind {
        Kind::Switch { cases, .. } => cases.iter().find(|c| c.val == v).map(|c| c.ev),
        _ => None,
    }
}

fn set_case(e: &mut Event, v: u32, to: u16) {
    if let Kind::Switch { cases, .. } = &mut e.kind {
        match cases.iter_mut().find(|c| c.val == v) {
            Some(c) => c.ev = to,
            None => cases.push(crate::bfevfl::Case { val: v, ev: to }),
        }
    }
}

fn talks(f: &Flow, i: u16, msg: &str) -> bool {
    f.events.get(i as usize).is_some_and(|e| call(f, e).as_deref() == Some(TALK) && e.kind.params().and_then(|c| c.get("MessageId")) == Some(&Val::Str(msg.to_string())))
}

pub fn patch(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == FLOW).ok_or(Error::Format("any fish: MiniGame_Fishing has no MiniGame_Fishing flow"))?;
    let mut first: Option<u16> = None;
    for limit in LIMITS {
        let hits: Vec<usize> = (0..f.events.len()).filter(|&i| reads(f, &f.events[i], INT_QUERY, SIZE) && value(&f.events[i]) == Some(limit)).collect();
        let [i] = hits.as_slice() else {
            return Err(Error::Msg(format!("any fish: expected one fish size check at {limit}, found {}", hits.len())));
        };
        if limit == LIMITS[0] {
            first = Some(crate::bfevfl::idx16(*i)?);
        }
        if let Some(c) = f.events[*i].kind.params_mut() {
            for (k, v) in c.items.iter_mut() {
                if k == "Value" {
                    *v = Val::Int(0);
                }
            }
        }
    }
    let first: u16 = first.ok_or(Error::Format("any fish: no first size check"))?;
    let lures: Vec<usize> = (0..f.events.len()).filter(|&i| reads(f, &f.events[i], BOOL_QUERY, SINKING) && case(&f.events[i], NO).is_some_and(|t| talks(f, t, PRIZE_TALK))).collect();
    if lures.len() != 2 {
        return Err(Error::Msg(format!("any fish: expected two sinking lure checks before the prizes, found {}", lures.len())));
    }
    for i in lures {
        let to: u16 = case(&f.events[i], NO).ok_or(Error::Format("any fish: a sinking lure check lost its case"))?;
        set_case(&mut f.events[i], YES, to);
    }
    let loach: Vec<usize> = (0..f.events.len()).filter(|&i| reads(f, &f.events[i], BOOL_QUERY, LOACH) && case(&f.events[i], NO) == Some(first)).collect();
    let [l] = loach.as_slice() else {
        return Err(Error::Msg(format!("any fish: expected one loach check before the size checks, found {}", loach.len())));
    };
    set_case(&mut f.events[*l], YES, first);
    Ok(())
}

pub fn text_file(raw: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let e: &sarc::Entry = sarc::get(&es, MSG_FILE).ok_or_else(|| Error::Msg(format!("any fish: the language archive has no {MSG_FILE}")))?;
    let mut m: Msbt = msbt::parse(&e.data)?;
    for (key, from, to) in SWAPS {
        let old: Vec<Tok> = m.text(key)?;
        let text: String = msbt::to_markup(&old);
        if text.matches(from).count() != 1 {
            return Err(Error::Msg(format!("any fish: {key} no longer says \"{from}\" once, the game files differ")));
        }
        m.put_tokens(key, &msbt::from_markup(&text.replacen(from, to, 1))?)?;
    }
    sarc::set(&mut es, MSG_FILE, m.write()?);
    sarc::write(&es)
}

pub fn stage_text(rf: &mut Romfs, more: &mut Vec<Out>) -> Res<()> {
    for l in crate::hints::languages(rf)? {
        if is_english(&l) {
            crate::dungeon_grant::merge(rf, more, &l, text_file)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    const STALE: [&str; 6] = ["big enough", "bigger than 50", "bigger than 60", "the bigger the fish", "caught a big fish", "seriously huge"];

    fn romfs() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Romfs::open(&p).ok()
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn markup(raw: &[u8], key: &str) -> String {
        let es: Vec<sarc::Entry> = sarc::parse(raw).unwrap();
        let m: Msbt = msbt::parse(&sarc::get(&es, MSG_FILE).unwrap().data).unwrap();
        msbt::to_markup(&m.text(key).unwrap())
    }

    fn plain(t: &str) -> String {
        let mut out: String = String::new();
        let mut code: bool = false;
        for c in t.replace(crate::npc_hints::PAGE, " ").chars() {
            match c {
                '{' => code = true,
                '}' => code = false,
                _ if !code => out.push(c),
                _ => {}
            }
        }
        out.split_whitespace().collect::<Vec<&str>>().join(" ").to_lowercase()
    }

    fn reachable(f: &Flow) -> BTreeSet<String> {
        let mut todo: Vec<u16> = f.entries.iter().map(|e| e.main).collect();
        let mut seen: BTreeSet<u16> = BTreeSet::new();
        let mut said: BTreeSet<String> = BTreeSet::new();
        while let Some(i) = todo.pop() {
            let Some(e) = f.events.get(usize::from(i)) else {
                continue;
            };
            if !seen.insert(i) {
                continue;
            }
            for (_, v) in e.kind.params().map(|c| c.items.as_slice()).unwrap_or(&[]) {
                if let Val::Str(s) = v
                    && let Some(key) = s.strip_prefix("EventFlowMsg/MiniGame_Fishing:")
                {
                    said.insert(key.to_string());
                }
            }
            match &e.kind {
                Kind::Action { next, .. } | Kind::Join { next } | Kind::Sub { next, .. } => todo.push(*next),
                Kind::Switch { cases, params, .. } => {
                    let word = |k: &str| params.as_ref().and_then(|c| c.get(k)).cloned();
                    let any: bool = word("GameDataName") == Some(Val::Str(SIZE.to_string())) && word("Value") == Some(Val::Int(0));
                    todo.extend(cases.iter().filter(|c| !(any && c.val == 0)).map(|c| c.ev));
                }
                Kind::SubSwitch { cases, .. } => todo.extend(cases.iter().map(|c| c.ev)),
                Kind::Fork { join, forks } => {
                    todo.push(*join);
                    todo.extend(forks);
                }
                Kind::Label { .. } => {}
            }
        }
        said
    }

    #[test]
    fn with_any_fish_no_reachable_pond_line_asks_for_a_big_one() {
        let Some(mut rf) = romfs() else {
            return;
        };
        let mut b: Bf = Bf::parse(&rf.read_zs("Event/EventFlow/MiniGame_Fishing.bfevfl.zs").unwrap()).unwrap();
        patch(&mut b).unwrap();
        let keys: BTreeSet<String> = reachable(&b.flows[0]);
        let mut seen: usize = 0;
        for l in crate::hints::languages(&rf).unwrap().into_iter().filter(|l| is_english(l)) {
            let raw: Vec<u8> = rf.read_zs(&l).unwrap();
            let before: Vec<String> = keys.iter().filter(|k| STALE.iter().any(|w| plain(&markup(&raw, k)).contains(w))).cloned().collect();
            assert_eq!(before, vec!["Talk_01", "Talk_01_2", "Talk_129", "Talk_129_2", "Talk_144", "Talk_145", "Talk_152", "Talk_153", "Talk_154", "Talk_51"]);
            let out: Vec<u8> = text_file(&raw).unwrap();
            let after: Vec<String> = keys.iter().filter(|k| STALE.iter().any(|w| plain(&markup(&out, k)).contains(w))).cloned().collect();
            assert!(after.is_empty(), "{l}: {after:?}");
            assert!(text_file(&out).is_err(), "{l}: second pass refused");
            seen += 1;
        }
        assert!(seen > 0);
    }
}

