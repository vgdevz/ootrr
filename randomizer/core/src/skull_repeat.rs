use std::sync::OnceLock;

use crate::ainb::Ainb;
use crate::bfevfl::{Bf, Case, Cont, Flow, Kind, Val};
use crate::error::{Error as E, Res};
use crate::logic_json::Json;
use crate::romfs::Romfs;
use crate::settings::{Setting, Settings};
use crate::staging::Out;
use crate::start_defaults::Edit;

pub const SETTING: &str = "shuffle_100_gs_reward";
pub const NUM: u16 = 244;
pub const OLD: (u16, &str) = (240, "skull_repeat_reward");
pub const TOKENS: &str = "skull_repeat_tokens";
pub const TOKENS_NUM: u16 = 241;
pub const SHOPS: &str = "skull_repeat_shops";
pub const SHOPS_NUM: u16 = 242;
pub const DEFAULT_TOKENS: i64 = 100;
pub const MAX_TOKENS: i64 = 100;

pub const LOC: &str = "Kak 100 Gold Skulltula Reward";
pub const REGION: &str = "Kak House of Skulltula";
pub const EVENT: &str = "Skulltula Rupees";
pub const KEY_TOKENS: &str = "ootrr_skull_repeat_tokens";
pub const KEY_SHOPS: &str = "ootrr_skull_repeat_shops";

pub const FLOW: &str = "GatheringTokenGold";
pub const HOUSE: &str = "Logic/KakarikoVillage_Common_Level_GatheringTokenGold_01_18ce.logic.module.ainb";
pub const QUEST_EXP: &str = "KakarikoVillage_GatheringTokenGold_Collect100Tokens";
const STOCK: &str = "PouchData.Item_Token_Gold.StockNum";
const CURE_ENTRY: &str = "Reward100";
const CHAIN_ENTRY: &str = "TokenCheck_Reward";
const DONE_EXP: &str = "GatheringTokenGold_IsCompleted_Exp";
const PREFIX: &str = "OOTRRSkullRepeat";
const VANILLA: i32 = 100;
const CHAIN: [i32; 5] = [10, 20, 30, 40, 50];

pub const NOTE: &str = "100 GS Reward: the father in the House of Skulltula turns human with fewer than 100 tokens, gives the 100 token reward, then 200 Rupees every time you talk to him.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shops {
    Off,
    Adult,
    Giant,
}

impl Shops {
    pub fn wallets(self) -> Option<u8> {
        match self {
            Shops::Off => None,
            Shops::Adult => Some(1),
            Shops::Giant => Some(2),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repeat {
    pub shuffled: bool,
    pub tokens: u8,
    pub shops: Shops,
}

pub fn settings() -> Vec<Setting> {
    vec![
        Setting::toggle(NUM, SETTING, "shuffle", "Shuffle 100 GS Reward", false)
            .tip("The House of Skulltula's 100 token reward is a random item. After it, the father gives 200 Rupees every time you talk to him.")
            .when("shuffle_rewards", "supported"),
        Setting::number(TOKENS_NUM, TOKENS, "shuffle", "Tokens for the 100 GS Reward", DEFAULT_TOKENS, 1, MAX_TOKENS)
            .tip("How many Gold Skulltula Tokens the 100 GS Reward needs. The 200 Rupees after it need the same."),
        Setting::choice(SHOPS_NUM, SHOPS, "shuffle", "Expensive purchases need the 100 GS Reward", "off")
            .tip("The logic won't expect you to buy anything expensive until you have the tokens for the 100 GS Reward, so its 200 Rupees can pay.")
            .opt("off", "Off", "The logic never counts on the 200 Rupees.")
            .opt("adult", "Adult's Wallet or bigger", "Anything that needs the Adult's Wallet or bigger also needs the 100 GS Reward.")
            .opt("giant", "Giant's Wallet only", "Anything that needs the Giant's Wallet also needs the 100 GS Reward."),
    ]
}

pub fn read(s: &Settings, bad: &mut Vec<String>) -> Option<Repeat> {
    let shuffled: bool = s.flag(SETTING).unwrap_or_else(|e| {
        bad.push(e.to_string());
        false
    });
    let n: i64 = s.int(TOKENS).unwrap_or_else(|e| {
        bad.push(e.to_string());
        DEFAULT_TOKENS
    });
    if !(1..=MAX_TOKENS).contains(&n) {
        bad.push(format!("{TOKENS} is {n}, which is not between 1 and {MAX_TOKENS}"));
    }
    let shops: Shops = match s.text(SHOPS) {
        Ok("off") => Shops::Off,
        Ok("adult") => Shops::Adult,
        Ok("giant") => Shops::Giant,
        Ok(v) => {
            bad.push(format!("{SHOPS} is {v}, which is not a known choice"));
            Shops::Off
        }
        Err(e) => {
            bad.push(e.to_string());
            Shops::Off
        }
    };
    Some(Repeat { shuffled, tokens: n.clamp(1, MAX_TOKENS) as u8, shops })
}

fn num(n: u8) -> &'static str {
    static NUMS: OnceLock<Vec<String>> = OnceLock::new();
    let all: &'static Vec<String> = NUMS.get_or_init(|| (0..=MAX_TOKENS).map(|i| i.to_string()).collect());
    all.get(usize::from(n)).map(|s| s.as_str()).unwrap_or("100")
}

impl Repeat {
    pub fn moved(&self) -> bool {
        i64::from(self.tokens) != MAX_TOKENS
    }

    pub fn logic(&self) -> Vec<(&'static str, &'static str)> {
        let mut out: Vec<(&'static str, &'static str)> = Vec::new();
        if self.moved() || self.shops != Shops::Off {
            out.push((KEY_TOKENS, num(self.tokens)));
        }
        match self.shops.wallets() {
            Some(1) => out.push((KEY_SHOPS, "1")),
            Some(_) => out.push((KEY_SHOPS, "2")),
            None => {}
        }
        out
    }

    pub fn exp(&self) -> Edit {
        Edit::ExpValue(QUEST_EXP.to_string(), 1, i64::from(self.tokens))
    }
}

pub fn tokens_of(over: &[(&str, &str)]) -> Option<u8> {
    over.iter().find(|(k, _)| *k == KEY_TOKENS).and_then(|(_, v)| v.parse::<u8>().ok())
}

pub fn shop_wallets(s: &crate::logic_val::Settings) -> Option<u8> {
    match s.get(KEY_SHOPS) {
        Some(crate::logic_val::Val::Int(n)) => u8::try_from(*n).ok(),
        _ => None,
    }
}

pub fn shop_rule() -> &'static str {
    static RULE: OnceLock<String> = OnceLock::new();
    RULE.get_or_init(|| format!("'{EVENT}'"))
}

pub fn wallets_of(over: &[(&str, &str)]) -> Option<u8> {
    over.iter().find(|(k, _)| *k == KEY_SHOPS).and_then(|(_, v)| v.parse::<u8>().ok())
}

pub fn gate(rule: &str, min: u8) -> String {
    const WALLET: &str = "Progressive_Wallet";
    let need = format!(" and '{EVENT}'");
    let mut out: String = String::with_capacity(rule.len());
    let mut rest: &str = rule;
    while let Some(i) = rest.find(WALLET) {
        let counted: bool = rest[..i].trim_end().ends_with('(');
        if counted {
            let open: usize = rest[..i].rfind('(').unwrap_or(i);
            let after: &str = &rest[i + WALLET.len()..];
            let close: Option<usize> = after.find(')');
            let n: Option<u8> = close.and_then(|c| after[..c].trim_start_matches(|ch: char| ch == ',' || ch.is_whitespace()).trim().parse::<u8>().ok());
            if let (Some(c), Some(n)) = (close, n) {
                let end: usize = i + WALLET.len() + c + 1;
                out.push_str(&rest[..open]);
                if n >= min {
                    out.push_str(&format!("({}{need})", &rest[open..end]));
                } else {
                    out.push_str(&rest[open..end]);
                }
                rest = &rest[end..];
                continue;
            }
        }
        out.push_str(&rest[..i]);
        if 1 >= min {
            out.push_str(&format!("({WALLET}{need})"));
        } else {
            out.push_str(WALLET);
        }
        rest = &rest[i + WALLET.len()..];
    }
    out.push_str(rest);
    out
}

fn gate_rules(j: &mut Json, min: u8) {
    match j {
        Json::Arr(v) => v.iter_mut().for_each(|x| gate_rules(x, min)),
        Json::Obj(fields) => {
            for (k, v) in fields.iter_mut() {
                if !matches!(k.as_str(), "locations" | "exits" | "events") {
                    gate_rules(v, min);
                    continue;
                }
                if let Json::Obj(rules) = v {
                    for (_, r) in rules.iter_mut() {
                        if let Json::Str(t) = r {
                            if t.contains("Progressive_Wallet") {
                                *t = gate(t, min);
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

pub fn gate_all(files: &mut [Json], min: u8) {
    files.iter_mut().for_each(|f| gate_rules(f, min));
}

pub fn apply(files: &mut [Json], n: u8) -> Res<()> {
    let rule: String = format!("(Gold_Skulltula_Token, {n})");
    let mut found: usize = 0;
    for f in files.iter_mut() {
        let Json::Arr(regions) = f else {
            continue;
        };
        for r in regions.iter_mut() {
            let Json::Obj(fields) = r else {
                continue;
            };
            if !fields.iter().any(|(k, v)| k == "region_name" && v.as_str() == Some(REGION)) {
                continue;
            }
            let Some((_, Json::Obj(locs))) = fields.iter_mut().find(|(k, _)| k == "locations") else {
                return Err(E::Msg(format!("skull repeat: {REGION} has no locations")));
            };
            let Some((_, at)) = locs.iter_mut().find(|(k, _)| k == LOC) else {
                return Err(E::Msg(format!("skull repeat: {REGION} has no {LOC}")));
            };
            *at = Json::Str(rule.clone());
            match fields.iter_mut().find(|(k, _)| k == "events") {
                Some((_, Json::Obj(ev))) => ev.push((EVENT.to_string(), Json::Str(rule.clone()))),
                Some(_) => return Err(E::Msg(format!("skull repeat: the events of {REGION} are not a list"))),
                None => fields.push(("events".to_string(), Json::Obj(vec![(EVENT.to_string(), Json::Str(rule.clone()))]))),
            }
            found += 1;
        }
    }
    if found != 1 {
        return Err(E::Msg(format!("skull repeat: found {REGION} {found} times")));
    }
    Ok(())
}

fn stock_switch(f: &Flow, i: usize) -> Option<(i32, &[Case])> {
    let Kind::Switch { cases, params: Some(p), .. } = &f.events[i].kind else {
        return None;
    };
    let name = p.items.iter().find(|(k, _)| k == "GameDataName").map(|(_, v)| v);
    if name != Some(&Val::Str(STOCK.to_string())) {
        return None;
    }
    match p.items.iter().find(|(k, _)| k == "Value").map(|(_, v)| v) {
        Some(Val::Int(n)) => Some((*n, cases.as_slice())),
        _ => None,
    }
}

fn set_value(f: &mut Flow, i: usize, n: i32) -> Res<()> {
    let p = f.events[i].kind.params_mut().ok_or(E::Format("skull repeat: a token switch has no parameters"))?;
    let v = p.items.iter_mut().find(|(k, _)| k == "Value").ok_or(E::Format("skull repeat: a token switch has no value"))?;
    v.1 = Val::Int(n);
    Ok(())
}

fn params(items: Vec<(&str, Val)>) -> Cont {
    Cont { items: items.into_iter().map(|(k, v)| (k.to_string(), v)).collect() }
}

fn at_least(f: &mut Flow, n: i32, yes: u16, no: u16) -> Res<u16> {
    let (a, q): (u16, u16) = crate::start_state::query_slot(f, "GameDataActor", "EventQueryIsGameDataInt")?;
    let c: Cont = params(vec![("GameDataName", Val::Str(STOCK.to_string())), ("Index", Val::Int(-1)), ("Value", Val::Int(n))]);
    f.push_as(PREFIX, Kind::Switch { actor: a, query: q, cases: vec![Case { val: 0, ev: no }, Case { val: 1, ev: yes }, Case { val: 2, ev: yes }], params: Some(c) })
}

fn has(f: &mut Flow, flag: &str, yes: u16, no: u16) -> Res<u16> {
    let (a, q): (u16, u16) = crate::start_state::query_slot(f, "GameDataActor", "EventQueryIsGameDataBool")?;
    let c: Cont = params(vec![("GameDataName", Val::Str(flag.to_string())), ("Index", Val::Int(-1))]);
    f.push_as(PREFIX, Kind::Switch { actor: a, query: q, cases: vec![Case { val: 0, ev: yes }, Case { val: 1, ev: no }], params: Some(c) })
}

fn exp_switch(f: &Flow, i: usize, name: &str) -> bool {
    matches!(&f.events[i].kind, Kind::Switch { params: Some(p), .. } if p.items.iter().any(|(k, v)| k == "GameDataName" && *v == Val::Str(name.to_string())))
}

fn one(hits: Vec<usize>, what: &str) -> Res<usize> {
    match hits.as_slice() {
        [i] => Ok(*i),
        _ => Err(E::Msg(format!("skull repeat: expected one {what} in {FLOW}, found {}", hits.len()))),
    }
}

pub fn patch_flow(b: &mut Bf, n: i32) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == FLOW).ok_or(E::Format("skull repeat: the House of Skulltula flow is missing"))?;
    if f.events.iter().any(|e| e.name.starts_with(PREFIX)) {
        return Err(E::Format("skull repeat: the flow was already patched"));
    }
    let enters = |f: &Flow, ev: u16| -> bool { matches!(&f.events.get(usize::from(ev)).map(|e| &e.kind), Some(Kind::Sub { entry, flow, .. }) if entry == CURE_ENTRY && flow.is_empty()) };
    let all: Vec<usize> = (0..f.events.len()).collect();
    let cure: usize = one(
        all.iter().copied().filter(|&i| stock_switch(f, i).is_some_and(|(v, c)| v == VANILLA && c.iter().any(|c| c.val == 1 && enters(f, c.ev)))).collect(),
        "cure switch",
    )?;
    let repeat: usize = one(all.iter().copied().filter(|&i| stock_switch(f, i).is_some_and(|(v, c)| v == VANILLA && !c.iter().any(|c| c.val == 0))).collect(), "200 Rupee switch")?;
    let chain: Vec<usize> = all.iter().copied().filter(|&i| stock_switch(f, i).is_some_and(|(v, c)| CHAIN.contains(&v) && !c.iter().any(|c| c.val == 0))).collect();
    if chain.len() != CHAIN.len() {
        return Err(E::Msg(format!("skull repeat: expected {} reward chain switches in {FLOW}, found {}", CHAIN.len(), chain.len())));
    }
    let to: u16 = u16::try_from(repeat).map_err(|_| E::Format("skull repeat: the flow has too many events"))?;
    set_value(f, cure, n)?;
    set_value(f, repeat, n)?;
    for i in chain {
        if let Kind::Switch { cases, .. } = &mut f.events[i].kind {
            cases.insert(0, Case { val: 0, ev: to });
        }
    }
    let done: usize = one((0..f.events.len()).filter(|&i| exp_switch(f, i, DONE_EXP)).collect(), "completed switch")?;
    let head: u16 = f.entries.iter().find(|e| e.name == CHAIN_ENTRY).map(|e| e.main).ok_or(E::Format("skull repeat: the flow has no reward chain entry"))?;
    let after: u16 = match &f.events[done].kind {
        Kind::Switch { cases, .. } => cases.iter().find(|c| c.val == 0).map(|c| c.ev).ok_or(E::Format("skull repeat: the completed switch has no case for done"))?,
        _ => return Err(E::Format("skull repeat: the completed switch is not a switch")),
    };
    let mut at: u16 = after;
    for (k, flag) in crate::skull_dad::REWARDS.iter().rev() {
        let taken: u16 = has(f, flag, at, head)?;
        at = at_least(f, *k, taken, at)?;
    }
    if let Kind::Switch { cases, .. } = &mut f.events[done].kind {
        for c in cases.iter_mut().filter(|c| c.val == 0) {
            c.ev = at;
        }
    }
    Ok(())
}

pub fn patch_house(a: &mut Ainb, n: i32) -> Res<()> {
    const INT: usize = 0;
    let hits: Vec<usize> = a.find_els("OperateCompareInt").into_iter().filter(|&i| a.in_s32(i, "Int_B") == Some(VANILLA)).collect();
    let i: usize = match hits.as_slice() {
        [i] => *i,
        _ => return Err(E::Msg(format!("skull repeat: expected one 100 token compare in {HOUSE}, found {}", hits.len()))),
    };
    let g: usize = a.find_in(i, INT, "Int_B").ok_or(E::Format("skull repeat: the house's token compare has no Int_B"))?;
    a.set_in_val(INT, g, &n.to_le_bytes())
}

fn house_bytes(raw: &[u8], n: i32) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    patch_house(&mut a, n)?;
    let out: Vec<u8> = a.write()?;
    if Ainb::parse(&out)?.write()? != out {
        return Err(E::Msg(format!("skull repeat: {HOUSE} does not round trip")));
    }
    Ok(out)
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &std::path::Path, r: &Repeat) -> Res<()> {
    let n: i32 = i32::from(r.tokens);
    crate::story_skip::stage_late(rf, late, work, FLOW, |b| patch_flow(b, n))?;
    if late.iter().any(|o| o.path == HOUSE) {
        return Err(E::Msg(format!("skull repeat: {HOUSE} was already edited")));
    }
    let raw: Vec<u8> = rf.read(HOUSE)?;
    let out: Vec<u8> = house_bytes(&raw, n)?;
    late.push(Out { path: HOUSE.to_string(), old: raw.len(), new: out.len(), z: out });
    Ok(())
}
