use std::path::Path as P;

use crate::ainb::Ainb;
use crate::bfevfl::{Bf, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::error::{Error, Res};
use crate::romfs::Romfs;
use crate::staging::Out;

pub const GATE: &str = "Get_StoneOfFire_IsCompleted_Exp";
pub const ALWAYS: &str = crate::always::NAME;
/// Readers of [`GATE`] for the shops: the Bombchu Shop door (0c76) and the Bazaar keeper and
/// the Goron next to him (d0eb). They always open from the start.
pub const MODULES: [&str; 2] = ["Logic/Market_Child_Prefab_0c76.logic.module.ainb", "Logic/Market_Child_Prefab_d0eb.logic.module.ainb"];
pub const FLOWS: [(&str, &str); 1] = [("Npc_Hylia_018_Shop_Child", "Event14")];
/// Readers of [`GATE`] for the Bombchu Bowling Alley (its door and its attendant's flow). They
/// follow setting [`SETTING`]: untouched for Vanilla, else they read [`BOWL_EXP`].
pub const BOWL_MODULE: &str = "Logic/MiniGame_BombchuBowling_e64e.logic.module.ainb";
pub const BOWL_FLOW: (&str, &str) = ("MiniGame_BombchuBowling", "Event137");
/// A computed flag of the Goron Ruby quest that no game file reads (every file outside GameData
/// was scanned for its name on 2026-12-02, like [`ALWAYS`]), rewritten to "owns a Bomb Bag" or
/// "owns the Bombchu Bag" for the alley.
pub const BOWL_EXP: &str = "Get_StoneOfFire_IsAfter_DungeonStart_Exp";
pub const BOMB_BAGS: [&str; 3] = ["IsGet.Item_BombBag_Small", "IsGet.Item_BombBag_Medium", "IsGet.Item_BombBag_Large"];
pub const MAPS: [(&str, &[u64]); 2] = [
    ("Banc/Market/Market_Child_Static.bcett.byml.zs", &[13279196239484838949, 14705828610563193869]),
    ("Banc/Market/Market_Child_Dynamic.bcett.byml.zs", &[7765672504758317189]),
];
pub const NOTE: &str = "The Bombchu Shop and the Bazaar keeper in child Castle Town act as after Dodongo's Cavern from the start. Their readers of Get_StoneOfFire_IsCompleted_Exp (two logic modules, the Bazaar keeper's flow, the Bombchu Shop keeper, its music and its closed sign in the Market maps) read Get_StoneOfFire_IsAfter_Ready_Exp, rewritten to always hold. The Bombchu Shop keeps its night only hours.";
pub const SETTING: &str = "bombchu_bowling";
pub const NUM: u16 = 221;

/// When the Bombchu Bowling Alley opens (setting [`SETTING`]). The Bombchu Shop opens from the
/// start whatever this says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bowl {
    /// With the Goron Ruby quest, after Dodongo's Cavern, as the game does.
    Vanilla,
    /// With the first Bomb Bag.
    BombBag,
    /// With the Bombchu Bag.
    BombchuBag,
}

impl Bowl {
    pub fn id(self) -> &'static str {
        match self {
            Bowl::Vanilla => "vanilla",
            Bowl::BombBag => "bomb_bag",
            Bowl::BombchuBag => "bombchu_bag",
        }
    }

    /// The formula of [`BOWL_EXP`], or None for Vanilla (the alley is left alone).
    pub fn exp(self) -> Option<crate::start_defaults::Edit> {
        const OR_OP: i32 = 4;
        let terms: Vec<(i32, String)> = match self {
            Bowl::Vanilla => return None,
            Bowl::BombBag => vec![(0, BOMB_BAGS[0].to_string()), (0, BOMB_BAGS[1].to_string()), (OR_OP, String::new()), (0, BOMB_BAGS[2].to_string()), (OR_OP, String::new())],
            Bowl::BombchuBag => vec![(0, crate::bombchu_bag::guard::OWNED.to_string())],
        };
        Some(crate::start_defaults::Edit::Exp(BOWL_EXP.to_string(), terms))
    }

    pub fn note(self) -> &'static str {
        match self {
            Bowl::Vanilla => "Bombchu Bowling opens once Dodongo's Cavern is cleared, as in the original game.",
            Bowl::BombBag => "Bombchu Bowling opens once you have your first Bomb Bag. Untested in the game.",
            Bowl::BombchuBag => "Bombchu Bowling opens once you have the Bombchu Bag. Untested in the game.",
        }
    }
}

pub fn read(s: &crate::settings::Settings, bag: crate::bombchu_bag::Bag, bad: &mut Vec<String>) -> Bowl {
    match s.text(SETTING) {
        Ok("vanilla") => Bowl::Vanilla,
        Ok("bomb_bag") if bag.on() => Bowl::BombchuBag,
        Ok("bomb_bag") => Bowl::BombBag,
        Ok(v) => {
            bad.push(format!("{SETTING} is {v}, which is not a known choice"));
            Bowl::Vanilla
        }
        Err(e) => {
            bad.push(e.to_string());
            Bowl::Vanilla
        }
    }
}

const READ_EXP: &str = "HoldGameDataGetBoolExpSimple";
const EXP_IN: &str = "GameDataNameBoolExp";
const STR: usize = 3;

pub fn patch_module(a: &mut Ainb) -> Res<()> {
    patch_module_to(a, ALWAYS)
}

pub fn patch_module_to(a: &mut Ainb, to: &str) -> Res<()> {
    let hits: Vec<usize> = a.find_els(READ_EXP).into_iter().filter(|&i| a.in_str(i, EXP_IN) == Some(GATE)).collect();
    let [i] = hits.as_slice() else {
        return Err(Error::Msg(format!("bombchu open: expected one read of {GATE}, found {}", hits.len())));
    };
    let g: usize = a.find_in(*i, STR, EXP_IN).ok_or(Error::Format("bombchu open: the read has no flag input"))?;
    let o: u32 = a.pool.add(to);
    a.set_in_val(STR, g, &o.to_le_bytes())
}

pub fn patch_flow(b: &mut Bf, flow: &str, event: &str) -> Res<()> {
    patch_flow_to(b, flow, event, ALWAYS)
}

pub fn patch_flow_to(b: &mut Bf, flow: &str, event: &str, to: &str) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|x| x.name == flow).ok_or_else(|| Error::Msg(format!("bombchu open: no {flow} flow")))?;
    let e = f.events.iter_mut().find(|e| e.name == event).ok_or_else(|| Error::Msg(format!("bombchu open: {flow} has no {event}")))?;
    let Kind::Switch { params: Some(p), .. } = &mut e.kind else {
        return Err(Error::Msg(format!("bombchu open: {flow} {event} is not a switch")));
    };
    let v: &mut Val = p.items.iter_mut().find(|(k, _)| k == "GameDataName").map(|(_, v)| v).ok_or_else(|| Error::Msg(format!("bombchu open: {flow} {event} has no flag")))?;
    if *v != Val::Str(GATE.to_string()) {
        return Err(Error::Msg(format!("bombchu open: {flow} {event} does not read {GATE}")));
    }
    *v = Val::Str(to.to_string());
    Ok(())
}

pub fn patch_map(y: &mut Byml, hashes: &[u64]) -> Res<()> {
    let actors: &mut Vec<Node> = y.root.get_mut("Actors").and_then(|n| n.as_arr_mut()).ok_or(Error::Format("bombchu open: the map has no actors"))?;
    for h in hashes {
        let a: &mut Node = actors
            .iter_mut()
            .find(|a| matches!(a.get("Hash"), Some(Node::U64(x)) if x == h))
            .ok_or_else(|| Error::Msg(format!("bombchu open: the map has no actor {h}")))?;
        let p: &mut Node = a.get_mut("Presence").ok_or_else(|| Error::Msg(format!("bombchu open: actor {h} has no presence")))?;
        match p.get_mut("FlagName") {
            Some(n) if n.as_str() == Some(GATE) => *n = Node::Str(ALWAYS.to_string()),
            _ => return Err(Error::Msg(format!("bombchu open: actor {h} does not wait for {GATE}"))),
        }
    }
    Ok(())
}

fn map_bytes(raw: &[u8], hashes: &[u64]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    patch_map(&mut y, hashes)?;
    let out: Vec<u8> = y.write()?;
    if Byml::parse(&out)?.root != y.root {
        return Err(Error::Format("bombchu open: the patched map does not read back"));
    }
    Ok(out)
}

fn flow_bytes(raw: &[u8], flow: &str, event: &str, to: &str) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    patch_flow_to(&mut b, flow, event, to)?;
    let out: Vec<u8> = b.write_checked()?;
    Ok(out)
}

fn module_bytes(raw: &[u8], to: &str) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    patch_module_to(&mut a, to)?;
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || !crate::ainb::audit(&back).is_empty() {
        return Err(Error::Format("bombchu open: the patched module does not read back"));
    }
    Ok(out)
}

pub fn stage(rf: &mut Romfs, more: &mut Vec<Out>, work: &P, bowl: Bowl) -> Res<()> {
    for m in MODULES {
        crate::staging::edit_staged(rf, more, work, m, false, |raw| module_bytes(raw, ALWAYS))?;
    }
    for (flow, event) in FLOWS {
        crate::staging::edit_staged(rf, more, work, &format!("Event/EventFlow/{flow}.bfevfl.zs"), true, |raw| flow_bytes(raw, flow, event, ALWAYS))?;
    }
    if bowl != Bowl::Vanilla {
        crate::staging::edit_staged(rf, more, work, BOWL_MODULE, false, |raw| module_bytes(raw, BOWL_EXP))?;
        let (flow, event) = BOWL_FLOW;
        crate::staging::edit_staged(rf, more, work, &format!("Event/EventFlow/{flow}.bfevfl.zs"), true, |raw| flow_bytes(raw, flow, event, BOWL_EXP))?;
    }
    for (path, hashes) in MAPS {
        crate::staging::edit_staged(rf, more, work, path, true, |raw| map_bytes(raw, hashes))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn real() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Romfs::open(&p).ok()
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    #[test]
    fn every_reader_of_the_fire_stone_quest_moves_to_the_always_flag() {
        let Some(mut rf) = real() else { return };
        let mut more: Vec<Out> = Vec::new();
        let none: std::path::PathBuf = std::env::temp_dir().join("ootrr_bombchu_open_no_work");
        stage(&mut rf, &mut more, &none, Bowl::Vanilla).unwrap();
        assert_eq!(more.len(), MODULES.len() + FLOWS.len() + MAPS.len());
        assert!(!more.iter().any(|o| o.path == BOWL_MODULE), "a vanilla alley is left alone");
        for m in MODULES {
            let o: &Out = more.iter().find(|o| o.path == m).unwrap();
            assert!(module_bytes(&o.z, ALWAYS).is_err());
        }
        let mut again: Vec<Out> = more.clone();
        assert!(stage(&mut rf, &mut again, &none, Bowl::Vanilla).is_err());
    }

    #[test]
    fn a_bag_alley_reads_the_spare_flag_which_takes_the_bag_formula() {
        let Some(mut rf) = real() else { return };
        let none: std::path::PathBuf = std::env::temp_dir().join("ootrr_bombchu_open_no_work");
        for bowl in [Bowl::BombBag, Bowl::BombchuBag] {
            let mut more: Vec<Out> = Vec::new();
            stage(&mut rf, &mut more, &none, bowl).unwrap();
            assert_eq!(more.len(), MODULES.len() + FLOWS.len() + MAPS.len() + 2);
            let o: &Out = more.iter().find(|o| o.path == BOWL_MODULE).unwrap();
            assert!(module_bytes(&o.z, BOWL_EXP).is_err(), "the alley no longer reads the Fire stone quest");
            let mut list: Vec<Out> = Vec::new();
            crate::start_defaults::stage(&mut rf, &mut list, &[bowl.exp().unwrap()]).unwrap();
            assert_eq!(list.len(), 1, "{bowl:?}: the flag list takes the formula");
        }
        assert!(Bowl::Vanilla.exp().is_none());
    }

}
