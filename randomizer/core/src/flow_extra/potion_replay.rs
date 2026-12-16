//! No Logic: the Market Potion Shop keeper retells the bottled bug scene on request.
//!
//! The escaped bug tutorial ends in the keeper flow's Item_Bottle_TutorialEvent_Animal_Insect_GetEvent
//! entry: a fade, a close-up, his praise (Talk_107, Talk_108, Talk_120 when the bug ran off a lot),
//! the thanks (Talk_118), the Red Potion poured into the bottle the bug was taken from, the closing
//! line (Talk_109) and the Cleared flag. Players who break the sequence want to see it again, so
//! once Cleared is set, picking "Chat" in the shop menu (Event117 case 1) first asks whether he
//! should relive the catch. Yes plays a copy of the scene's fades, camera and lines spoken by the
//! shop's event starter (the keeper himself in the Talk entry) and then returns to his "Anything
//! else?" menu; no goes on to the vanilla chat. The copy has no sub call, no give, no bottle change
//! and no game data write, so the entries' preload lists (subs) and the analyzed load rows stay as
//! they are, the reward (vanilla or shuffled by crate::flow_extra::potion) is never handed out again
//! and the player's bug stays in its bottle. The question and the yes answer are new labels in
//! English in every language; the no answer is the shop's own localized "Chat" label (9012).

use crate::bfevfl::idx;
use std::path::Path as P;

use crate::bfevfl::{Bf, Case, Cont, Flow, Kind, Val};
use crate::error::{Error as E, Res};
use crate::msbt::{self, Msbt};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::{edit_staged, Out};

pub const FLOW: &str = crate::flow_extra::potion_line::FLOW;
pub const FILE: &str = crate::flow_extra::potion_line::FILE;
pub const ASK: &str = "OOTRR_BugReplay";
pub const YES: &str = "8801";
/// The shop menu's own "Chat" answer.
pub const NO: &str = "9012";
pub const PREFIX: &str = "OOTRRBug";
pub const CLEARED: &str = "Market_Item_Bottle_TutorialEvent_Cleared";
pub const ASK_TEXT: &str = "{3.0:0f0000}Ah, my splendid bug catcher!\n{5.1}Shall we relive that beautiful moment?";
pub const YES_TEXT: &str = "Relive the bug catch";

pub const NOTE: &str = "No Logic: once the escaped bug tutorial is done, choosing Chat with the Market Potion Shop keeper first asks whether to relive the bug catch. Yes replays the scene (fades, close-up and his lines) and returns to the shop menu without giving anything again, without touching the bottled bug and without changing any flag; the other answer is the usual chat. The question is in English in every language. Untested in the game.";

/// The shop menu (GameSystemActor.EventQueryTalkChoice4) and its "Chat" case.
const MENU: &str = "Event117";
const CHAT_CASE: u32 = 1;
/// `:FlavorTalkFlow_Default`, the vanilla chat.
const CHAT: &str = "Event118";
/// Hides the Zelda Notes choice, then "Anything else?" (Event129) and the shop menu again.
const BACK: &str = "Event130";
const FADE_OUT: &str = "Event46";
const FADE_IN: &str = "Event52";
/// The bug scene's close-up on the keeper and the shop's own talk camera.
const CLOSE_UP: &str = "Event66";
const SHOP_CAMERA: &str = "Event141";
/// The chat closes the rupee display, its "Anything else?" reopens it with the heart gauge.
const HIDE_NUM: &str = "Event121";
const HEARTS: &str = "Event106";
const SHOW_NUM: &str = "Event104";
/// The "how beautiful!" greeting is an argument of the scene's InitTalk sub.
const WOW_ID: &str = "EventFlowMsg/Npc_Hylia_020_Shop_Child:Talk_107";
const PRAISE: &str = "Event56";
const LOTS: &str = "Event138";
const LOTS_LINE: &str = "Event139";
const THANKS: &str = "Event135";
const CALM: &str = "Event40";
const BYE: &str = "Event57";
/// Talk_110's two-answer question, the shape of the new one.
const QUESTION: &str = "Event67";

const STARTER: &str = "Npc_EventStarter";
const KEEPER: &str = "Npc_Hylia_020_Shop_Child";

pub fn id() -> String {
    format!("{FILE}:{ASK}")
}

fn at(f: &Flow, name: &str) -> Res<u16> {
    let mut it = f.events.iter().enumerate().filter(|(_, e)| e.name == name);
    let (i, _) = it.next().ok_or_else(|| E::Msg(format!("potion replay: the keeper flow has no {name}")))?;
    if it.next().is_some() {
        return Err(E::Msg(format!("potion replay: the keeper flow has two events named {name}")));
    }
    idx(i)
}

/// The actor (with no sub name) and the index of one of its actions or queries; never adds one.
fn member(f: &Flow, actor: &str, name: &str, query: bool) -> Res<(u16, u16)> {
    let i: usize = f.actors.iter().position(|a| a.name == actor && a.sub.is_empty()).ok_or_else(|| E::Msg(format!("potion replay: the keeper flow has no {actor}")))?;
    let l: &[String] = if query { &f.actors[i].queries } else { &f.actors[i].actions };
    let j: usize = l.iter().position(|s| s == name).ok_or_else(|| E::Msg(format!("potion replay: {actor} has no {name} in the keeper flow")))?;
    Ok((idx(i)?, idx(j)?))
}

/// The actor and action names of action event `i`.
fn what(f: &Flow, i: u16) -> Option<(&str, &str)> {
    let Kind::Action { actor, act, .. } = &f.events.get(usize::from(i))?.kind else { return None };
    let a = f.actors.get(usize::from(*actor))?;
    Some((a.name.as_str(), a.actions.get(usize::from(*act))?.as_str()))
}

/// The parameters of action `name`, checked to be `actor.action`.
fn params(f: &Flow, name: &str, actor: &str, action: &str) -> Res<Cont> {
    let i: u16 = at(f, name)?;
    if what(f, i) != Some((actor, action)) {
        return Err(E::Msg(format!("potion replay: {name} is not {actor}.{action}, the keeper flow differs")));
    }
    Ok(f.events[usize::from(i)].kind.params().cloned().unwrap_or_default())
}

fn set(c: &mut Cont, k: &str, v: Val) -> Res<()> {
    let slot: &mut Val = c.items.iter_mut().find(|(n, _)| n == k).map(|(_, v)| v).ok_or_else(|| E::Msg(format!("potion replay: a copied event has no {k}")))?;
    *slot = v;
    Ok(())
}

struct Slots {
    talk: (u16, u16),
    feel: (u16, u16),
    fade_out: (u16, u16),
    fade_in: (u16, u16),
    camera: (u16, u16),
    hide_num: (u16, u16),
    hearts: (u16, u16),
    show_num: (u16, u16),
    choice: (u16, u16),
    flag: (u16, u16),
}

fn act(f: &mut Flow, s: (u16, u16), params: Option<Cont>, next: u16) -> Res<u16> {
    f.push_as(PREFIX, Kind::Action { next, actor: s.0, act: s.1, params })
}

/// A copy of one of the scene's lines spoken by the shop's event starter.
fn line(f: &mut Flow, s: &Slots, from: &str, next: u16) -> Res<u16> {
    let c: Cont = params(f, from, KEEPER, "EventTalk")?;
    act(f, s.talk, Some(c), next)
}

/// Adds the question and the replay, returning the number of new events.
pub fn patch_flow(f: &mut Flow) -> Res<usize> {
    if f.events.iter().any(|e| e.name.starts_with(PREFIX)) {
        return Err(E::Format("potion replay: the keeper flow already has the replay"));
    }
    let menu: u16 = at(f, MENU)?;
    let chat: u16 = at(f, CHAT)?;
    let back: u16 = at(f, BACK)?;
    match &f.events[usize::from(chat)].kind {
        Kind::Sub { flow, entry, .. } if flow.is_empty() && entry == "FlavorTalkFlow_Default" => {}
        _ => return Err(E::Format("potion replay: Event118 is not the chat sub, the keeper flow differs")),
    }
    if what(f, back) != Some(("GameDataActor", "EventTriggerExcludeNextTalkChoice")) {
        return Err(E::Format("potion replay: Event130 is not the Zelda Notes exclusion, the keeper flow differs"));
    }
    let four: (u16, u16) = member(f, "GameSystemActor", "EventQueryTalkChoice4", true)?;
    match &f.events[usize::from(menu)].kind {
        Kind::Switch { actor, query, cases, .. } if (*actor, *query) == four && cases.iter().any(|c| c.val == CHAT_CASE && c.ev == chat) => {}
        _ => return Err(E::Format("potion replay: Event117 is not the shop menu leading to the chat, the keeper flow differs")),
    }
    let s: Slots = Slots {
        talk: member(f, STARTER, "EventTalk", false)?,
        feel: member(f, STARTER, "EventTriggerChangeEmotion", false)?,
        fade_out: member(f, "UISystemActor", "EventEventFadeOut", false)?,
        fade_in: member(f, "UISystemActor", "EventEventFadeIn", false)?,
        camera: member(f, "EventCamera", "EventMoveToTargetPosCamera", false)?,
        hide_num: member(f, "UISystemActor", "EventTriggerCloseNumDisplay", false)?,
        hearts: member(f, "UISystemActor", "EventTriggerSetDisplayHeartGauge", false)?,
        show_num: member(f, "UISystemActor", "EventOpenNumDisplayForShop", false)?,
        choice: member(f, "GameSystemActor", "EventQueryTalkChoice2", true)?,
        flag: member(f, "GameDataActor", "EventQueryIsGameDataBool", true)?,
    };
    let fade_out: Cont = params(f, FADE_OUT, "UISystemActor", "EventEventFadeOut")?;
    let fade_in: Cont = params(f, FADE_IN, "UISystemActor", "EventEventFadeIn")?;
    let shop_camera: Cont = params(f, SHOP_CAMERA, "EventCamera", "EventMoveToTargetPosCamera")?;
    let mut close_up: Cont = params(f, CLOSE_UP, "EventCamera", "EventMoveToTargetPosCamera")?;
    set(&mut close_up, "Actor1ActorName", Val::Str(STARTER.to_string()))?;
    let hearts: Cont = params(f, HEARTS, "UISystemActor", "EventTriggerSetDisplayHeartGauge")?;
    let show_num: Cont = params(f, SHOW_NUM, "UISystemActor", "EventOpenNumDisplayForShop")?;
    params(f, HIDE_NUM, "UISystemActor", "EventTriggerCloseNumDisplay")?;
    let calm: Cont = params(f, CALM, KEEPER, "EventTriggerChangeEmotion")?;
    let mut wow: Cont = params(f, PRAISE, KEEPER, "EventTalk")?;
    set(&mut wow, "MessageId", Val::Str(WOW_ID.to_string()))?;
    let mut ask: Cont = params(f, QUESTION, STARTER, "EventTalk")?;
    set(&mut ask, "MessageId", Val::Str(id()))?;
    set(&mut ask, "ChoiceNumber", Val::Int(2))?;
    set(&mut ask, "ChoiceLabel1", Val::Int(YES.parse().map_err(|_| E::Format("potion replay: the yes label is not a number"))?))?;
    set(&mut ask, "ChoiceLabel2", Val::Int(NO.parse().map_err(|_| E::Format("potion replay: the no label is not a number"))?))?;
    set(&mut ask, "ChoiceCancelNo", Val::Int(1))?;
    let lots_line_from: u16 = at(f, LOTS_LINE)?;
    let thanks_from: u16 = at(f, THANKS)?;
    let Kind::Switch { actor: la, query: lq, cases: lc, params: lp } = f.events[usize::from(at(f, LOTS)?)].kind.clone() else {
        return Err(E::Format("potion replay: Event138 is not the LotOfInsect check, the keeper flow differs"));
    };
    if (la, lq) != s.flag {
        return Err(E::Format("potion replay: Event138 is not a game data check, the keeper flow differs"));
    }
    let before: usize = f.events.len();
    // Built back to front: every event names the one after it.
    let mut tail: u16 = act(f, s.show_num, Some(show_num), back)?;
    tail = act(f, s.hearts, Some(hearts), tail)?;
    tail = act(f, s.fade_in, Some(fade_in.clone()), tail)?;
    tail = act(f, s.camera, Some(shop_camera), tail)?;
    tail = act(f, s.fade_out, Some(fade_out.clone()), tail)?;
    tail = line(f, &s, BYE, tail)?;
    tail = act(f, s.feel, Some(calm), tail)?;
    let thanks: u16 = line(f, &s, THANKS, tail)?;
    let lots_line: u16 = line(f, &s, LOTS_LINE, thanks)?;
    let mut cases: Vec<Case> = Vec::new();
    for c in lc {
        let ev: u16 = if c.ev == lots_line_from {
            lots_line
        } else if c.ev == thanks_from {
            thanks
        } else {
            return Err(E::Format("potion replay: Event138 leads somewhere unexpected, the keeper flow differs"));
        };
        cases.push(Case { val: c.val, ev });
    }
    tail = f.push_as(PREFIX, Kind::Switch { actor: la, query: lq, cases, params: lp })?;
    tail = line(f, &s, PRAISE, tail)?;
    tail = act(f, s.talk, Some(wow), tail)?;
    tail = act(f, s.fade_in, Some(fade_in), tail)?;
    tail = act(f, s.camera, Some(close_up), tail)?;
    tail = act(f, s.hide_num, None, tail)?;
    let replay: u16 = act(f, s.fade_out, Some(fade_out), tail)?;
    let pick: u16 = f.push_as(PREFIX, Kind::Switch { actor: s.choice.0, query: s.choice.1, cases: vec![Case { val: 0, ev: replay }, Case { val: 1, ev: chat }], params: None })?;
    let question: u16 = act(f, s.talk, Some(ask), pick)?;
    let cleared: Cont = Cont { items: vec![("GameDataName".to_string(), Val::Str(CLEARED.to_string())), ("Index".to_string(), Val::Int(-1))] };
    // A bool switch takes case 0 for true.
    let gate: u16 = f.push_as(PREFIX, Kind::Switch { actor: s.flag.0, query: s.flag.1, cases: vec![Case { val: 0, ev: question }, Case { val: 1, ev: chat }], params: Some(cleared) })?;
    let Kind::Switch { cases, .. } = &mut f.events[usize::from(menu)].kind else {
        return Err(E::Format("potion replay: the shop menu changed while patching"));
    };
    for c in cases.iter_mut().filter(|c| c.val == CHAT_CASE) {
        c.ev = gate;
    }
    Ok(f.events.len() - before)
}

pub fn patch(raw: &[u8]) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    let f: &mut Flow = b.flows.first_mut().ok_or(E::Format("potion replay: the keeper file holds no flow"))?;
    patch_flow(f)?;
    let out: Vec<u8> = b.write_checked()?;
    Ok(out)
}

/// Adds the question and the yes answer to the keeper's texts of one language archive.
pub fn text_file(raw: &[u8]) -> Res<Vec<u8>> {
    let f: String = format!("{FILE}.msbt");
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let e: &Entry = sarc::get(&es, &f).ok_or_else(|| E::Msg(format!("the language archive has no {f}")))?;
    let mut m: Msbt = msbt::parse(&e.data)?;
    if m.find(NO).is_none() {
        return Err(E::Msg(format!("potion replay: {f} has no {NO} answer")));
    }
    m.put_markup(ASK, ASK_TEXT)?;
    m.put_markup(YES, YES_TEXT)?;
    sarc::set(&mut es, &f, m.write()?);
    sarc::write(&es)
}

/// Edits the keeper flow as staged so far (crate::flow_extra::potion's edits in `work` included)
/// and adds the texts to every language archive.
pub fn stage(rf: &mut Romfs, work: &P, more: &mut Vec<Out>) -> Res<()> {
    edit_staged(rf, more, work, &crate::flow_locations::path_of(FLOW), true, patch)?;
    for l in crate::hints::languages(rf)? {
        edit_staged(rf, more, work, &l, true, text_file)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet as BS, HashMap as HM};
    use std::path::PathBuf as PB;

    use super::*;
    use crate::bfevfl::flow::{Event, NONE};
    use crate::bfevfl::flow::Entry as FlowEntry;
    use crate::flow_extra::sim::{edited, granted, run, sim, Scene};
    use crate::flow_sim::run::{lines, End, Fin, Sim};
    use crate::npc_hints::{LINES, WIDTH};

    const STEM: &str = "Npc_Hylia_020_Shop_Child";
    const ENTRY: &str = "OOTRR_ReplayTest";
    const NEW: &str = "Item_Longshot";
    const SCENE: [&str; 5] = ["Talk_107", "Talk_108", "Talk_120", "Talk_118", "Talk_109"];
    const TUTORIAL: [&str; 6] = [
        "Market_Item_Bottle_TutorialEvent_Started",
        CLEARED,
        "Market_Item_Bottle_TutorialEvent_Insect_Delete",
        "Market_Item_Bottle_TutorialEvent_Shop_Bottle_Insect_Appeared",
        "Npc_Hylia_020_Shop_Item_Bottle_Present",
        "Market_Item_Bottle_TutorialEvent_LotOfInsect",
    ];

    fn root() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            None
        }
    }

    fn vanilla(rf: &mut Romfs) -> Flow {
        Bf::parse(&rf.read_zs(&crate::flow_locations::path_of(FLOW)).unwrap()).unwrap().flows.remove(0)
    }

    fn says(e: &Event) -> Option<String> {
        match e.kind.params()?.get("MessageId")? {
            Val::Str(s) => Some(s.clone()),
            _ => None,
        }
    }

    /// Every event reachable from `from` before reaching one of the vanilla events.
    fn branch(f: &Flow, from: u16, old: usize) -> (BS<u16>, BS<u16>) {
        let (mut seen, mut exits): (BS<u16>, BS<u16>) = (BS::new(), BS::new());
        let mut todo: Vec<u16> = vec![from];
        while let Some(i) = todo.pop() {
            if i == NONE {
                exits.insert(NONE);
                continue;
            }
            if usize::from(i) < old {
                exits.insert(i);
                continue;
            }
            if seen.insert(i) {
                todo.extend(f.events[usize::from(i)].kind.nexts());
            }
        }
        (seen, exits)
    }

    fn gate_of(f: &Flow) -> u16 {
        let Kind::Switch { cases, .. } = &f.events[usize::from(at(f, MENU).unwrap())].kind else { panic!("menu") };
        cases.iter().find(|c| c.val == CHAT_CASE).unwrap().ev
    }

    fn check_patched(v: &Flow, f: &Flow) {
        let old: usize = v.events.len();
        let menu: usize = usize::from(at(v, MENU).unwrap());
        for (i, (a, b)) in v.events.iter().zip(&f.events).enumerate() {
            if i != menu {
                assert_eq!(a, b, "event {i} changed");
            }
        }
        assert_eq!(v.entries, f.entries, "the entries and their preload lists stay the same");
        assert_eq!(v.actors.len(), f.actors.len());
        let gate: u16 = gate_of(f);
        assert!(usize::from(gate) >= old);
        let (seen, exits): (BS<u16>, BS<u16>) = branch(f, gate, old);
        assert_eq!(seen.len(), f.events.len() - old, "every new event hangs off the gate");
        let chat: u16 = at(f, CHAT).unwrap();
        assert_eq!(exits, BS::from([chat, at(f, BACK).unwrap()]), "the branch leaves only to the chat or back to the menu");
        let mut spoken: Vec<String> = Vec::new();
        for i in &seen {
            let e: &Event = &f.events[usize::from(*i)];
            assert!(e.name.starts_with(PREFIX), "{}", e.name);
            match &e.kind {
                Kind::Action { actor, act, .. } => {
                    let a = &f.actors[usize::from(*actor)];
                    let n: &str = &a.actions[usize::from(*act)];
                    assert!(!n.contains("SetGameData") && !n.contains("Pouch") && !n.contains("Bottle") && !n.contains("Challenge") && !n.contains("Schedule"), "{}.{n}", a.name);
                    assert!(["UISystemActor", "EventCamera", STARTER].contains(&a.name.as_str()) && a.sub.is_empty(), "{}", a.name);
                }
                Kind::Switch { actor, query, .. } => {
                    let a = &f.actors[usize::from(*actor)];
                    assert!(["EventQueryIsGameDataBool", "EventQueryTalkChoice2"].contains(&a.queries[usize::from(*query)].as_str()));
                }
                k => panic!("{} is {k:?}: no sub, give or fork in the replay", e.name),
            }
            if let Some(m) = says(e) {
                spoken.push(m);
            }
        }
        for l in SCENE {
            assert!(spoken.iter().any(|m| m.ends_with(&format!(":{l}"))), "{l} is not replayed");
        }
        assert!(spoken.contains(&id()));
        let Kind::Switch { cases, params, .. } = &f.events[usize::from(gate)].kind else { panic!("gate") };
        assert_eq!(params.as_ref().and_then(|c| c.get("GameDataName")), Some(&Val::Str(CLEARED.to_string())));
        assert_eq!(cases.iter().find(|c| c.val == 1).map(|c| c.ev), Some(chat), "before the tutorial is done the chat is vanilla");
    }

    fn with_entry(mut f: Flow) -> Flow {
        let main: u16 = gate_of(&f);
        f.entries.push(FlowEntry { name: ENTRY.to_string(), subs: Vec::new(), vars: Vec::new(), main, pad: 0 });
        f
    }

    fn talks(x: &Fin, label: &str) -> bool {
        lines(&x.m.log).iter().any(|(_, t)| t.contains(&format!(":{label}")))
    }

    fn walk(s: &mut Sim, cleared: bool, yes: bool) -> Vec<Fin> {
        s.opts.answers.insert("EventQueryTalkChoice2".to_string(), u32::from(!yes));
        s.opts.answers.insert("EventQueryTalkChoice4".to_string(), 3);
        let c: &str = if cleared { "true" } else { "false" };
        let sc: Scene = Scene { flow: STEM.to_string(), entry: ENTRY.to_string(), set: vec![(CLEARED.to_string(), c.to_string()), ("Market_Item_Bottle_TutorialEvent_Started".to_string(), c.to_string())], own: Vec::new() };
        run(s, &sc).unwrap()
    }

    fn simulate(r: &P, f: Flow) {
        let mut fl: HM<String, Flow> = HM::new();
        fl.insert(STEM.to_string(), with_entry(f));
        for (cleared, yes) in [(true, true), (true, false), (false, true)] {
            let mut s: Sim = sim(r, fl.clone()).unwrap();
            let out: Vec<Fin> = walk(&mut s, cleared, yes);
            assert!(!out.is_empty());
            for x in &out {
                let replayed: bool = cleared && yes;
                assert!(!matches!(x.end, End::Loop(_) | End::Fail(_) | End::Limit), "{cleared} {yes}: {:?}", x.end);
                assert_eq!(talks(x, ASK), cleared, "{cleared} {yes}");
                for l in ["Talk_107", "Talk_108", "Talk_118", "Talk_109"] {
                    assert_eq!(talks(x, l), replayed, "{cleared} {yes} {l}");
                }
                assert!(x.m.gr.values().all(|n| *n == 0), "{cleared} {yes}: {:?}", x.m.gr);
                assert_eq!(granted(x, NEW), 0);
                for t in TUTORIAL {
                    assert!(!x.m.writes.contains_key(t), "{cleared} {yes} writes {t}");
                }
                if replayed {
                    let w: Vec<&String> = x.m.writes.keys().filter(|k| !k.starts_with("Market_Hylia_020_Shop") && !k.starts_with("KakarikoVillage_Hylia_020_Shop")).collect();
                    assert!(w.is_empty(), "the replay writes {w:?}");
                }
                assert!(!lines(&x.m.log).iter().any(|(_, t)| t.contains("RemoveFromSelectedBottle") || t.contains("Dm_SY_GetInEvent")));
            }
        }
    }

    #[test]
    fn the_vanilla_keeper_gets_a_gated_question_and_a_replay_without_gifts() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let v: Flow = vanilla(&mut rf);
        let mut f: Flow = v.clone();
        let n: usize = patch_flow(&mut f).unwrap();
        assert_eq!(n, 19, "16 replay events, the question, its answer switch and the gate");
        check_patched(&v, &f);
        assert!(patch_flow(&mut f.clone()).is_err(), "a second run is refused");
        let raw: Vec<u8> = rf.read_zs(&crate::flow_locations::path_of(FLOW)).unwrap();
        let out: Vec<u8> = patch(&raw).unwrap();
        assert_eq!(Bf::parse(&out).unwrap().flows[0], f);
        simulate(&r, f);
    }

    #[test]
    fn the_replay_sits_on_top_of_the_shuffled_potion_shop_edits() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        for loc in crate::flow_extra::potion::LOCS {
            let mut fl: HM<String, Flow> = edited(&mut rf, loc, NEW).unwrap();
            let v: Flow = fl.remove(STEM).unwrap();
            let mut f: Flow = v.clone();
            patch_flow(&mut f).unwrap();
            check_patched(&v, &f);
            simulate(&r, f);
        }
    }

    #[test]
    fn the_texts_fit_and_every_language_gets_them() {
        for t in [ASK_TEXT, YES_TEXT] {
            let s: String = msbt::from_markup(t).unwrap().iter().filter_map(|x| if let msbt::Tok::Text(x) = x { Some(x.as_str()) } else { None }).collect();
            assert!(s.lines().count() <= LINES, "{s}");
            assert!(s.lines().all(|l| l.chars().count() <= WIDTH), "{s}");
        }
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let ls: Vec<String> = crate::hints::languages(&rf).unwrap();
        assert!(ls.len() > 1);
        let file = |raw: &[u8]| msbt::parse(&sarc::get(&sarc::parse(raw).unwrap(), &format!("{FILE}.msbt")).unwrap().data).unwrap();
        for l in &ls {
            let raw: Vec<u8> = rf.read_zs(l).unwrap();
            let out: Vec<u8> = text_file(&raw).unwrap();
            let (a, b): (Msbt, Msbt) = (file(&raw), file(&out));
            assert!(a.find(ASK).is_none() && a.find(YES).is_none(), "{l}");
            assert_eq!(msbt::to_markup(&b.text(ASK).unwrap()), ASK_TEXT, "{l}");
            assert_eq!(msbt::to_markup(&b.text(YES).unwrap()), YES_TEXT, "{l}");
            for (n, _) in a.names() {
                assert_eq!(a.raw(n), b.raw(n), "{l} {n}");
            }
            assert!(b.find(NO).is_some(), "{l}");
        }
    }

    #[test]
    fn the_stage_chains_on_the_staged_flow_and_texts() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let work: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/potion_replay_work");
        let _ = std::fs::remove_dir_all(&work);
        let path: String = crate::flow_locations::path_of(FLOW);
        // The potion shop shuffle leaves its flow in `work`, its text stage leaves the archives in `more`.
        let mut fl: HM<String, Flow> = edited(&mut rf, crate::flow_extra::potion::BOTTLE, NEW).unwrap();
        let mut b: Bf = Bf::parse(&rf.read_zs(&path).unwrap()).unwrap();
        b.flows[0] = fl.remove(STEM).unwrap();
        let local: PB = path.split('/').fold(work.clone(), |a, s| a.join(s));
        std::fs::create_dir_all(local.parent().unwrap()).unwrap();
        let id: u32 = crate::flow_locations::dict_id(&rf.read(&path).unwrap()).unwrap();
        std::fs::write(&local, crate::zs::compress_raw(&b.write().unwrap(), Some(id)).unwrap()).unwrap();
        let mut more: Vec<Out> = Vec::new();
        for l in crate::hints::languages(&rf).unwrap() {
            crate::dungeon_grant::merge(&mut rf, &mut more, &l, crate::flow_extra::potion_line::text_file).unwrap();
        }
        stage(&mut rf, &work, &mut more).unwrap();
        let o: &Out = more.iter().find(|o| o.path == path).unwrap();
        let f: Flow = Bf::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap().flows.remove(0);
        assert!(crate::flow_extra::potion_line::speaks(&Bf { flows: vec![f.clone()], ..b.clone() }), "the potion shop edit is kept");
        check_patched(&b.flows[0], &f);
        let langs: Vec<String> = crate::hints::languages(&rf).unwrap();
        assert_eq!(more.len(), langs.len() + 1);
        for l in &langs {
            let o: &Out = more.iter().find(|o| &o.path == l).unwrap();
            let raw: Vec<u8> = rf.zs.decompress(&o.z).unwrap();
            let m: Msbt = msbt::parse(&sarc::get(&sarc::parse(&raw).unwrap(), &format!("{FILE}.msbt")).unwrap().data).unwrap();
            for label in [ASK, YES, crate::flow_extra::potion_line::LABEL] {
                assert!(m.find(label).is_some(), "{l} {label}");
            }
        }
        let _ = std::fs::remove_dir_all(&work);
    }

    #[test]
    fn a_no_logic_build_carries_the_replay_and_its_texts() {
        use crate::settings::{Settings, Value};
        use crate::slice::generate::{generate_data, GenOpts, Generated};
        let Some(r) = root() else { return };
        let mut s: Settings = Settings::default();
        s.set(crate::slice::no_logic::SETTING, Value::s(crate::slice::no_logic::ON)).unwrap();
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let g: Generated = generate_data(&d, &s, "potion replay", &GenOpts::default()).unwrap();
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/potion_replay_mod");
        let _ = std::fs::remove_dir_all(&load);
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &r, &load, "ootrr-potion-replay", crate::modpack::Host::Eden).unwrap();
        let romfs: PB = b.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let path: String = crate::flow_locations::path_of(FLOW);
        let f: Flow = Bf::parse(&rf.zs.decompress(&std::fs::read(romfs.join(&path)).unwrap()).unwrap()).unwrap().flows.remove(0);
        assert!(f.events.iter().any(|e| says(e) == Some(id())));
        assert_eq!(f.entries, vanilla(&mut rf).entries);
        for l in crate::hints::languages(&rf).unwrap() {
            let raw: Vec<u8> = rf.zs.decompress(&std::fs::read(romfs.join(&l)).unwrap()).unwrap();
            let m: Msbt = msbt::parse(&sarc::get(&sarc::parse(&raw).unwrap(), &format!("{FILE}.msbt")).unwrap().data).unwrap();
            assert!(m.find(ASK).is_some() && m.find(YES).is_some(), "{l}");
        }
        assert!(crate::flow_extra::analyzed::worked(&mut rf, &romfs).unwrap().is_none(), "the replay calls a flow its row does not load");
        let _ = std::fs::remove_dir_all(&load);
    }

    #[test]
    fn only_no_logic_runs_the_stage_and_lists_the_note() {
        use crate::settings::{Settings, Value};
        let names: Vec<&str> = crate::slice::stages::STAGES.iter().map(|(n, _)| *n).collect();
        let text: usize = names.iter().position(|n| *n == "potion keeper text").unwrap();
        let me: usize = names.iter().position(|n| *n == "potion bug replay").unwrap();
        assert!(me > text);
        let plain = crate::slice::support::plan(&Settings::default()).unwrap();
        assert!(!plain.no_logic && !plain.notes.iter().any(|n| n == NOTE));
        let mut s: Settings = Settings::default();
        s.set(crate::slice::no_logic::SETTING, Value::s(crate::slice::no_logic::ON)).unwrap();
        let on = crate::slice::support::plan(&s).unwrap();
        assert!(on.no_logic && on.notes.iter().any(|n| n == NOTE));
    }
}
