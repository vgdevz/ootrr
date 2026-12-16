use crate::bfevfl::idx16;
use crate::bfevfl::{Cont, Event, Flow, Kind, Val};
use crate::error::{Error as E, Res};
use crate::shelf::hook::{is_set, reach, retarget, TALKING};
use std::collections::BTreeSet as BS;

pub const LABEL: &str = "Shop_30";
pub const DONOR: &str = "Shop_31";
const TALK: &str = "OutOfStock_Talk";
const FIRST: &str = "MessageId_FirstTalk";
const SECOND: &str = "MessageId_SecondTalk";
pub const FROM: &str = "EventFlowMsg/Npc_Hylia_018_Shop_Child";

pub const LINES: [(usize, &str, &[&str]); 5] = [
    (234, "Event43", &["KF Shop"]),
    (487, "Event560", &["KF Shop"]),
    (235, "Event44", &["Market Bazaar", "Kak Bazaar"]),
    (237, "Event82", &["GC Shop"]),
    (239, "Event94", &["ZD Shop"]),
];

pub fn id() -> String {
    format!("{FROM}:{LABEL}")
}

fn said(k: &Kind) -> bool {
    matches!(k, Kind::Sub { params: Some(c), entry, .. } if entry == TALK && matches!(c.get(FIRST), Some(Val::Str(s)) if s.ends_with(&format!(":{LABEL}"))))
}

fn plain(c: &Cont) -> Cont {
    let mut o: Cont = c.clone();
    for (k, v) in o.items.iter_mut() {
        if k == FIRST || k == SECOND {
            *v = Val::Str(id());
        }
    }
    o
}

pub fn lines(f: &mut Flow) -> Res<usize> {
    if f.events.iter().any(|e| said(&e.kind)) {
        return Ok(0);
    }
    for (i, name, _) in LINES {
        let ok: bool = f.events.get(i).is_some_and(|e| e.name == name && matches!(&e.kind, Kind::Sub { entry, flow, params: Some(c), .. } if entry == TALK && flow.is_empty() && c.get(FIRST).is_some() && c.get(SECOND).is_some()));
        if !ok {
            return Err(E::Msg(format!("owned lines: event {i} is not the call {name} of {TALK}, the game files differ")));
        }
    }
    let n: usize = f.events.len();
    let mut made: Vec<u16> = Vec::new();
    for (i, _, own) in LINES {
        let Kind::Sub { next, params: Some(c), flow, entry } = f.events[i].kind.clone() else {
            return Err(E::Format("owned lines: a call lost its parameters"));
        };
        let at: u16 = idx16(f.events.len())?;
        f.events.push(Event { name: format!("OOTRR_Owned{at}"), kind: Kind::Sub { next, params: Some(plain(&c)), flow, entry } });
        made.push(at);
        let mut head: u16 = at;
        for who in own.iter().rev() {
            let flag: &str = TALKING.iter().find(|t| t.0 == *who).map(|t| t.1).ok_or_else(|| E::Msg(format!("owned lines: {who} has no talk flag")))?;
            head = is_set(f, flag, idx16(i)?, head)?;
        }
        let to: u16 = idx16(i)?;
        let mut moved: usize = 0;
        for ev in f.events.iter_mut().take(n) {
            moved += retarget(&mut ev.kind, to, head);
        }
        if moved == 0 {
            return Err(E::Msg(format!("owned lines: nothing leads to event {i}, the game files differ")));
        }
    }
    for k in 0..f.entries.len() {
        let r: BS<u16> = reach(f, f.entries[k].main);
        for c in &made {
            if r.contains(c) && !f.entries[k].subs.contains(c) {
                f.entries[k].subs.push(*c);
            }
        }
    }
    Ok(LINES.len())
}

#[cfg(test)]
mod tests {
    use crate::bfevfl::flow::NONE;
    use crate::bfevfl::{Bf, Event, Flow, Kind, Val};
    use crate::shelf::hook::{edit, FLOW, TALKING};

    const ENTRY: &str = "CheckShopSelectItemName_PouchMax";
    const OWN: [(&str, &str, &[&str]); 4] = [
        ("Weapon_Shield_Deku", "Shop_31", &["KF Shop"]),
        ("Weapon_Shield_Hylian", "Shop_31", &["Market Bazaar", "Kak Bazaar"]),
        ("Armor_Adult_Goron", "Shop_31", &["GC Shop"]),
        ("Armor_Adult_Zora", "Shop_31", &["ZD Shop"]),
    ];

    fn walk(f: &Flow, item: &str, talking: &str, child: bool) -> String {
        let mut at: u16 = f.entries.iter().find(|e| e.name == ENTRY).unwrap().main;
        for _ in 0..64 {
            assert_ne!(at, NONE);
            let e: &Event = &f.events[at as usize];
            match &e.kind {
                Kind::Switch { actor, query, cases, params } => {
                    let q: &str = &f.actors[*actor as usize].queries[*query as usize];
                    let p = |k: &str| params.as_ref().and_then(|c| c.get(k)).cloned();
                    let val: u32 = match q {
                        "EventQueryIsGameDataString64" => u32::from(p("Value") != Some(Val::Str(item.to_string()))),
                        "EventQueryIsGameDataBool" => u32::from(p("GameDataName") != Some(Val::Str(talking.to_string()))),
                        "EventQueryPlayerIsChild" => u32::from(!child),
                        _ => panic!("{} asks {q}", e.name),
                    };
                    at = cases.iter().find(|c| c.val == val).unwrap().ev;
                }
                Kind::Sub { params, entry, .. } => {
                    if entry != "OutOfStock_Talk" {
                        return entry.clone();
                    }
                    match params.as_ref().and_then(|c| c.get("MessageId_FirstTalk")) {
                        Some(Val::Str(s)) => return s.rsplit(':').next().unwrap().to_string(),
                        o => panic!("{o:?}"),
                    }
                }
                _ => panic!("{} is neither a question nor a call", e.name),
            }
        }
        panic!("no end");
    }

    #[test]
    fn a_keeper_names_an_owned_item_of_another_shop_without_his_own_item_line() {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return;
        }
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&p).unwrap();
        let raw: Vec<u8> = rf.read_zs(FLOW).unwrap();
        let out: Vec<u8> = edit(&raw, &[], &[], true).unwrap();
        let f: Flow = Bf::parse(&out).unwrap().flows[0].clone();
        let mut wrong: usize = 0;
        for (item, own_line, own) in OWN {
            for (shop, flag) in TALKING {
                for child in [true, false] {
                    let got: String = walk(&f, item, flag, child);
                    let want_own: bool = own.contains(&shop);
                    if want_own {
                        assert!(got == own_line || got == "Shop_33", "{item} in {shop} child {child}: {got}");
                    } else if got != "Shop_30" {
                        wrong += 1;
                        eprintln!("{item} in {shop} child {child}: {got}");
                    }
                }
            }
        }
        assert_eq!(wrong, 0, "answers that are another shop's own item line");
        assert!(crate::dungeon_credit::sound(&f).is_empty());
        assert_eq!(edit(&out, &[], &[], true).unwrap(), out, "a seed mod read back is edited again without change");
        for e in &f.entries {
            for i in crate::shelf::hook::reach(&f, e.main) {
                if matches!(f.events[i as usize].kind, Kind::Sub { .. }) && (i as usize) >= Bf::parse(&raw).unwrap().flows[0].events.len() {
                    assert!(e.subs.contains(&i), "entry {} reaches the call {i} without preloading it", e.name);
                }
            }
        }
    }
}
