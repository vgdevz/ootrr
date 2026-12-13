use crate::bfevfl::{Bf, Case, Event, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::error::{Error, Res};

pub const FLOW: &str = "MiniGame_DampeRace";
pub const STATE: &str = "Minigame_DampeRace_TreasureBoxState";
pub const GRAVE: &str = "Banc/Graveyard/Graveyard_Adult_Static.bcett.byml.zs";
pub const RACE_GATES: [(usize, &str); 11] = [
    (39, "Event61"),
    (74, "Event0"),
    (75, "Event18"),
    (90, "Event129"),
    (95, "Event98"),
    (108, "Event157"),
    (165, "Event260"),
    (167, "Event262"),
    (422, "Event442"),
    (423, "Event443"),
    (424, "Event444"),
];
const MASK: (usize, &str) = (193, "Event144");
const ASK_SHOT: u16 = 38;
const HOLDS: [(usize, &str); 2] = [(74, "OOTRR_AsksHookshot"), (75, "OOTRR_AsksLongshot")];

pub const HEART: u64 = 7277816997830770001;
pub const HEART_AT: [f32; 3] = [-3.157, 82.6, 75.47];
const HEART_FROM: u64 = 2157466067026784951;

pub const BLOCK: u64 = 7277816997830770002;
pub const BLOCK_AT: [f32; 3] = [-22.4205, 84.1, 77.3269];
pub const BLOCK_TURN: f32 = std::f32::consts::FRAC_PI_2;
const BLOCK_ACTOR: &str = "Obj_SongOfTimeBlock_A_01";

pub const RUPEE_CHESTS: [&str; 2] = ["Graveyard Dampe Race Low Rupee Chest (Unshuffled)", "Graveyard Dampe Race High Rupee Chest (Unshuffled)"];
pub const RUPEE_WHY: &str = "each later Dampé race shows it again, so it keeps its rupees";

pub const NOTE: &str = "One Dampé race: the first race gives the Hookshot chest as before, Dampé offers the first race until that chest is opened and only asks about the Hookshot while Link carries one, and the race's Heart Piece lies on the ground at the goal, across from Dampé, with no second race to win. A later race shows a rupee chest instead of the Heart Piece chest, and the rupee chests always hold their vanilla rupees. A Song of Time block stands in the race course as an extra platform. Always on.";

fn named(f: &Flow, name: &str) -> Res<usize> {
    let hits: Vec<usize> = (0..f.events.len()).filter(|&i| f.events[i].name == name).collect();
    match hits.as_slice() {
        [i] => Ok(*i),
        _ => Err(Error::Msg(format!("one dampe race: expected one {name} in {FLOW}, found {}", hits.len()))),
    }
}

fn param<'a>(e: &'a Event, k: &str) -> Option<&'a Val> {
    e.kind.params().and_then(|c| c.get(k))
}

fn is(e: &Event, k: &str, v: &str) -> bool {
    param(e, k) == Some(&Val::Str(v.to_string()))
}

fn ask_only_a_holder(f: &mut Flow) -> Res<()> {
    let at: u16 = u16::try_from(f.events.len()).map_err(|_| Error::Format("one dampe race: the race flow is full"))?;
    let mask: &Event = f.events.get(MASK.0).filter(|e| e.name == MASK.1).ok_or(Error::Format("one dampe race: Dampé's mask check moved, the game files differ"))?;
    let Kind::SubSwitch { cases, .. } = &mask.kind else {
        return Err(Error::Format("one dampe race: Dampé's mask check is not a branch"));
    };
    let skip: u16 = cases.iter().map(|c| c.ev).find(|&e| e != ASK_SHOT).ok_or(Error::Format("one dampe race: Dampé's mask check has one way only"))?;
    if !cases.iter().any(|c| c.ev == ASK_SHOT) {
        return Err(Error::Format("one dampe race: Dampé's mask check no longer leads to the Hookshot question"));
    }
    for ((from, name), other) in HOLDS.iter().zip([at + 1, skip]) {
        let mut kind: Kind = f.events.get(*from).ok_or(Error::Format("one dampe race: no pouch check to copy"))?.kind.clone();
        let Kind::Switch { cases, .. } = &mut kind else {
            return Err(Error::Format("one dampe race: the pouch check is not a switch"));
        };
        *cases = vec![Case { val: 0, ev: ASK_SHOT }, Case { val: 1, ev: other }];
        f.events.push(Event { name: (*name).to_string(), kind });
    }
    if let Kind::SubSwitch { cases, .. } = &mut f.events[MASK.0].kind {
        for c in cases.iter_mut().filter(|c: &&mut Case| c.ev == ASK_SHOT) {
            c.ev = at;
        }
    }
    Ok(())
}

pub fn patch(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == FLOW).ok_or(Error::Format("one dampe race: MiniGame_DampeRace has no flow of its name"))?;
    if f.events.iter().any(|e| e.name == HOLDS[0].1) {
        return Err(Error::Format("one dampe race: the race flow is already patched"));
    }
    let heart: usize = named(f, "Event364")?;
    if !(is(&f.events[heart], "GameDataName", STATE) && is(&f.events[heart], "Value", "AppearHeartPiece")) {
        return Err(Error::Format("one dampe race: Event364 no longer shows the Heart Piece chest"));
    }
    if let Some(c) = f.events[heart].kind.params_mut() {
        for (k, v) in c.items.iter_mut() {
            if k == "Value" {
                *v = Val::Str("AppearRupee".to_string());
            }
        }
    }
    ask_only_a_holder(f)?;
    crate::special::open_gate_at(f, crate::special::DAMPE_HOOK, &RACE_GATES)?;
    Ok(())
}

fn at(p: [f32; 3]) -> Node {
    Node::Arr(p.iter().map(|x| Node::F32(*x)).collect())
}

fn actor(gyaml: &str, hash: u64, pos: [f32; 3], rot: Node, srt: u32) -> Node {
    Node::Map(vec![
        ("Gyaml".to_string(), Node::Str(gyaml.to_string())),
        ("Hash".to_string(), Node::U64(hash)),
        ("Phive".to_string(), Node::Map(vec![("Placement".to_string(), Node::Map(vec![("ID".to_string(), Node::U64(hash))]))])),
        ("Rotate".to_string(), rot),
        ("SRTHash".to_string(), Node::U32(srt)),
        ("Translate".to_string(), at(pos)),
    ])
}

pub fn place(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let list: &mut Vec<Node> = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).ok_or(Error::Format("one dampe race: the grave map has no actors"))?;
    let hash = |a: &Node| match a.get("Hash") {
        Some(Node::U64(h)) => Some(*h),
        _ => None,
    };
    if list.iter().any(|a| matches!(hash(a), Some(h) if h == HEART || h == BLOCK)) {
        return Err(Error::Format("one dampe race: the grave map already holds the new actors"));
    }
    let from: &Node = list.iter().find(|a| hash(a) == Some(HEART_FROM)).ok_or(Error::Format("one dampe race: the Graveyard ground Heart Piece is gone, the game files differ"))?;
    let rot: Node = from.get("Rotate").cloned().unwrap_or_else(|| at([0.0, 0.0, 0.0]));
    let srt: u32 = match from.get("SRTHash") {
        Some(Node::U32(s)) => *s,
        _ => 0,
    };
    list.push(actor("Obj_Heart_Piece", HEART, HEART_AT, rot, srt));
    list.push(actor(BLOCK_ACTOR, BLOCK, BLOCK_AT, at([0.0, BLOCK_TURN, 0.0]), srt));
    y.write()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::romfs::Romfs;

    #[derive(Clone, Copy)]
    struct Link {
        won: bool,
        carries: &'static str,
        ever: bool,
    }

    const STATES: [Link; 6] = [
        Link { won: false, carries: "", ever: false },
        Link { won: false, carries: "Item_Hookshot", ever: true },
        Link { won: false, carries: "Item_Longshot", ever: true },
        Link { won: true, carries: "", ever: false },
        Link { won: true, carries: "Item_Hookshot", ever: true },
        Link { won: true, carries: "Item_Longshot", ever: true },
    ];

    fn romfs() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Romfs::open(&p).ok()
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn word<'a>(e: &'a Event, k: &str) -> &'a str {
        match e.kind.params().and_then(|c| c.get(k)) {
            Some(Val::Str(s)) => s,
            _ => "",
        }
    }

    fn walk(f: &Flow, from: usize, l: Link) -> Vec<String> {
        let mut said: Vec<String> = Vec::new();
        let mut at: usize = from;
        for _ in 0..200 {
            let Some(e) = f.events.get(at) else {
                break;
            };
            for k in ["MessageId", "MessageID"] {
                if let Some((_, key)) = word(e, k).split_once(':') {
                    said.push(key.to_string());
                }
            }
            at = usize::from(match &e.kind {
                Kind::Action { next, .. } | Kind::Join { next } | Kind::Sub { next, .. } => *next,
                Kind::Switch { actor, query, cases, .. } => {
                    let q: &str = &f.actors[usize::from(*actor)].queries[usize::from(*query)];
                    let yes: bool = match q {
                        "EventQueryIsExistInPouch" => word(e, "Actor") == l.carries,
                        "EventQueryCheckIsGet" => l.ever,
                        "EventQueryIsGameDataBool" => l.won && word(e, "GameDataName") == crate::special::open_flag(crate::special::DAMPE_HOOK),
                        _ => false,
                    };
                    cases.iter().find(|c| c.val == u32::from(!yes)).map_or(u16::MAX, |c| c.ev)
                }
                Kind::SubSwitch { cases, .. } => cases[0].ev,
                _ => u16::MAX,
            });
        }
        said
    }

    fn entry(f: &Flow, name: &str) -> usize {
        usize::from(f.entries.iter().find(|e| e.name == name).unwrap().main)
    }

    fn pitch(f: &Flow, l: Link) -> (bool, bool, Vec<String>) {
        let said: Vec<String> = walk(f, entry(f, "Ready_Npc_Hylia_Dampe_002_Talk"), l);
        let has = |k: &[&str]| said.iter().any(|s| k.contains(&s.as_str()));
        (has(&["Talk_00"]), has(&["Talk_42", "Talk_49", "Talk_06"]), said)
    }

    #[test]
    fn dampe_race_pitch_and_run_follow_the_first_chest_not_the_hookshot() {
        let Some(mut rf) = romfs() else {
            return;
        };
        let was: Bf = Bf::parse(&rf.read_zs("Event/EventFlow/MiniGame_DampeRace.bfevfl.zs").unwrap()).unwrap();
        let mut gated: Bf = was.clone();
        crate::special::open_gate(&mut gated.flows[0], crate::special::DAMPE_HOOK).unwrap();
        for base in [was.clone(), gated] {
            let mut b: Bf = base;
            patch(&mut b).unwrap();
            assert!(patch(&mut b).is_err());
            assert_eq!(Bf::parse(&b.write().unwrap()).unwrap(), b);
            let f: &Flow = &b.flows[0];
            for l in STATES {
                let (first, second, said): (bool, bool, Vec<String>) = pitch(f, l);
                assert_eq!((first, second), (!l.won, l.won), "won {} carries {} {said:?}", l.won, l.carries);
                assert_eq!(said.iter().any(|s| s == "Talk_06"), l.won && !l.carries.is_empty(), "{said:?}");
                let near: usize = entry(f, "Ready_Npc_Hylia_Dampe_002_Near");
                let like: Link = Link { won: l.won, carries: if l.won { "Item_Hookshot" } else { "" }, ever: l.won };
                assert_eq!(walk(f, near, l), walk(&was.flows[0], near, like));
            }
            let left: Vec<&str> = f.events.iter().filter(|e| ["Actor", "ActorName"].iter().any(|k| matches!(word(e, k), "Item_Hookshot" | "Item_Longshot"))).map(|e| e.name.as_str()).collect();
            assert_eq!(left, vec!["OOTRR_AsksHookshot", "OOTRR_AsksLongshot"]);
        }
    }
}
