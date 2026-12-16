use crate::bfevfl::{Bf, Case, Cont, Flow, Kind, Val};
use crate::error::{Error, Res};
use crate::romfs::Romfs;
use crate::staging::Out;
use crate::start_state::{query_slot, slot};

pub const FLOW: &str = "Npc_SkullDad";
pub const ENTRY: &str = "Talk";
pub const LINE: &str = "EventFlowMsg/Npc_SkullDad:Talk_27";
pub const TOKENS: &str = "PouchData.Item_Token_Gold.StockNum";
pub const REWARDS: [(i32, &str); 5] = [
    (10, "KakarikoVillage_GatheringTokenGold_GetReward10"),
    (20, "KakarikoVillage_GatheringTokenGold_GetReward20"),
    (30, "KakarikoVillage_GatheringTokenGold_GetReward30"),
    (40, "KakarikoVillage_GatheringTokenGold_GetReward40"),
    (50, "KakarikoVillage_GatheringTokenGold_GetReward50"),
];
const PREFIX: &str = "OOTRRSkullDad";
const NONE: u16 = 0xFFFF;

fn cont(items: Vec<(&str, Val)>) -> Cont {
    Cont { items: items.into_iter().map(|(k, v)| (k.to_string(), v)).collect() }
}

fn talk(f: &mut Flow) -> Res<u16> {
    let (a, x): (u16, u16) = slot(f, "Npc_EventStarter", "EventTalk")?;
    let no: Val = Val::Bool(0);
    let c: Cont = cont(vec![
        ("MessageId", Val::Str(LINE.to_string())),
        ("IsWaitEnd", Val::Bool(1)),
        ("IsCloseDialog", Val::Bool(1)),
        ("EndDialogOption", Val::Int(0)),
        ("ASName", Val::Str(String::new())),
        ("IsAnimeDriven", no.clone()),
        ("IsPlayASAllSlot", no.clone()),
        ("ChoiceNumber", Val::Int(0)),
        ("ChoiceLabel1", Val::Int(0)),
        ("ChoiceLabel2", Val::Int(0)),
        ("ChoiceLabel3", Val::Int(0)),
        ("ChoiceLabel4", Val::Int(0)),
        ("ChoiceDefaultNo", Val::Int(0)),
        ("ChoiceCancelNo", Val::Int(0)),
        ("IsNotBecomeSpeaker", no.clone()),
        ("ChangeMstxtForActor", no.clone()),
        ("IsAnonymous", no.clone()),
        ("NotPlayLipSyncAnim", no.clone()),
        ("IsOverrideStyle", no.clone()),
        ("OverrideStyle", Val::Int(0)),
        ("IsNotOpenIfSkipedMostRecent", no),
        ("MaintainPerformanceState", Val::Int(0)),
    ]);
    f.push_as(PREFIX, Kind::Action { next: NONE, actor: a, act: x, params: Some(c) })
}

fn at_least(f: &mut Flow, n: i32, yes: u16, no: u16) -> Res<u16> {
    let (a, q): (u16, u16) = query_slot(f, "GameDataActor", "EventQueryIsGameDataInt")?;
    let c: Cont = cont(vec![("GameDataName", Val::Str(TOKENS.to_string())), ("Index", Val::Int(-1)), ("Value", Val::Int(n))]);
    f.push_as(PREFIX, Kind::Switch { actor: a, query: q, cases: vec![Case { val: 0, ev: no }, Case { val: 1, ev: yes }, Case { val: 2, ev: yes }], params: Some(c) })
}

fn has(f: &mut Flow, flag: &str, yes: u16, no: u16) -> Res<u16> {
    let (a, q): (u16, u16) = query_slot(f, "GameDataActor", "EventQueryIsGameDataBool")?;
    let c: Cont = cont(vec![("GameDataName", Val::Str(flag.to_string())), ("Index", Val::Int(-1))]);
    f.push_as(PREFIX, Kind::Switch { actor: a, query: q, cases: vec![Case { val: 0, ev: yes }, Case { val: 1, ev: no }], params: Some(c) })
}

pub fn patch(b: &mut Bf) -> Res<()> {
    patch_at(b, 100)
}

pub fn patch_at(b: &mut Bf, cure: i32) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == FLOW).ok_or(Error::Format("skull dad: the flow is missing"))?;
    if f.events.iter().any(|e| e.name.starts_with(PREFIX)) {
        return Err(Error::Format("skull dad: the flow was already patched"));
    }
    let e: usize = f.entries.iter().position(|e| e.name == ENTRY).ok_or(Error::Format("skull dad: the flow has no Talk entry, the game files differ"))?;
    let game: u16 = f.entries[e].main;
    let mut at: u16 = talk(f)?;
    for (n, flag) in REWARDS.iter().rev() {
        let taken: u16 = has(f, flag, at, game)?;
        at = at_least(f, *n, taken, at)?;
    }
    at = at_least(f, cure, game, at)?;
    f.entries[e].main = at;
    Ok(())
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &std::path::Path, cure: i32) -> Res<()> {
    crate::story_skip::stage_late(rf, late, work, FLOW, |b| patch_at(b, cure))
}
