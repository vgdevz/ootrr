use std::collections::{BTreeSet as Set, HashMap as Map};

use crate::ainb::{audit, Ainb};
use crate::difficulty::enemy_bound::{Row, Verdict};
use crate::enemy_rando::data as ed;
use crate::enemy_souls::souls::FLAG_PREFIX as FP;
use crate::error::{Error as E, Res};
use crate::gerudo_card::{bool_node, multi_node};
use crate::qol::Have;
use crate::romfs::Romfs;
use crate::staging::Out;

pub const AND_NODE: &str = "OperateAND";
pub const SEED: &str = "ootrr enemy shutters";
const BOOL: usize = 1;
const LOCKS: [&str; 2] = ["LockMinusZ", "LockPlusZ"];

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub gate: &'static str,
    pub module: &'static str,
    pub entry_inst: Option<&'static str>,
}

pub const DOORS: &[Entry] = &[
    Entry { gate: "FireTemple/FireTemple_Level_Room_15_Prefab_e334", module: "FireTemple_Level_Room_15_Prefab_e334", entry_inst: None },
    Entry { gate: "ForestTemple/ForestTemple_Level_Room_06_Prefab_61dc", module: "ForestTemple_Level_Room_06_Prefab_61dc", entry_inst: None },
    Entry { gate: "ForestTemple/ForestTemple_Level_Room_06_Prefab_6b8c", module: "ForestTemple_Level_Room_06_Prefab_6b8c", entry_inst: None },
    Entry { gate: "ForestTemple/ForestTemple_Level_Room_13_Prefab_48cb", module: "ForestTemple_Level_Room_13_Prefab_48cb", entry_inst: None },
    Entry { gate: "ForestTemple/ForestTemple_Level_Room_16_Prefab_90d8", module: "ForestTemple_Level_Room_16_Prefab_90d8", entry_inst: None },
    Entry { gate: "ForestTemple/ForestTemple_Level_Room_18_Prefab_d8e6", module: "ForestTemple_Level_Room_18_Prefab_d8e6", entry_inst: None },
    Entry { gate: "IceCavern/IceCavern_Level_Room_04_Prefab_2b51", module: "IceCavern_Level_Room_04_Prefab_2b51", entry_inst: None },
    Entry { gate: "InsideJabuJabuBelly/InsideJabuJabuBelly_Level_Room_09_Prefab_32ab", module: "InsideJabuJabuBelly_Level_Room_09_Prefab_32ab", entry_inst: None },
    Entry { gate: "InsideJabuJabuBelly/InsideJabuJabuBelly_Level_Room_12_Prefab_1d03", module: "InsideJabuJabuBelly_Level_Room_12_Prefab_1d03", entry_inst: None },
    Entry { gate: "ShadowTemple/ShadowTemple_Level_Room_B1F_C_Prefab_95d1", module: "ShadowTemple_Level_Room_B1F_C_Prefab_95d1", entry_inst: None },
    Entry { gate: "ShadowTemple/ShadowTemple_Level_Room_B1F_D_Prefab_8ce8", module: "ShadowTemple_Level_Room_B1F_D_Prefab_8ce8", entry_inst: None },
    Entry { gate: "ShadowTemple/ShadowTemple_Level_Room_B2F_B_Prefab_3238", module: "ShadowTemple_Level_Room_B2F_B_Prefab_3238", entry_inst: None },
    Entry { gate: "ShadowTemple/ShadowTemple_Level_Room_B3FB4F_L_Prefab_96ae", module: "ShadowTemple_Level_Room_B3FB4F_L_Prefab_96ae", entry_inst: None },
    Entry { gate: "SpiritTemple/SpiritTemple_Level_Room_23_Prefab_b55c", module: "SpiritTemple_Level_Room_23_Prefab_b55c", entry_inst: None },
    Entry { gate: "SpiritTemple/SpiritTemple_Level_Room_34_Prefab_90de", module: "SpiritTemple_Level_Room_34_Prefab_90de", entry_inst: None },
    Entry { gate: "DodongoCavern/DodongoCavern_Level_Room_16_Prefab_e9f3", module: "Gimmick_DodongoCavern_MiddleBoss02_6dee", entry_inst: Some("DungeonSwitchShutterLargeWithLockSet_5539_4b8b") },
    Entry { gate: "DodongoCavern/Gimmick_DodongoCavern_MiddleBoss01_2807", module: "Gimmick_DodongoCavern_MiddleBoss01_2807", entry_inst: Some("DungeonSwitchShutterLargeWithLockSet_5539_d7f7") },
    Entry { gate: "FireTemple/FireTemple_Level_Room_03_Prefab_df07", module: "FireTemple_Level_Room_03_Prefab_df07", entry_inst: Some("DungeonSwitchShutterWithLockSet_3b94_c262") },
    Entry { gate: "GerudoTrainingGround/GerudoTrainingGround_Level_Room_01_Prefab_dd8b", module: "GerudoTrainingGround_Level_Room_01_Prefab_dd8b", entry_inst: Some("DungeonSwitchShutterWithLockSet_3b94_98a7") },
    Entry { gate: "GerudoTrainingGround/GerudoTrainingGround_Level_Room_05_Prefab_0136", module: "GerudoTrainingGround_Level_Room_05_Prefab_0136", entry_inst: Some("DungeonSwitchShutterWithLockSet_3b94_9009") },
    Entry { gate: "GerudoTrainingGround/GerudoTrainingGround_Level_Room_07_Prefab_13f4", module: "GerudoTrainingGround_Level_Room_07_Prefab_13f4", entry_inst: Some("DungeonSwitchShutterWithLockSet_3b94_9d29") },
    Entry { gate: "Graveyard_Child/RoyalFamilyTomb_Common_eea8", module: "RoyalFamilyTomb_Common_eea8", entry_inst: Some("DungeonSwitchShutterWithLockSet_3b94_f9fd") },
    Entry { gate: "InsideGanonCastle/InsideGanonCastle_Level_Room_12_Prefab_6f15", module: "InsideGanonCastle_Level_Room_12_Prefab_6f15", entry_inst: Some("DungeonSwitchShutterWithLockSet_3b94_51d5") },
    Entry { gate: "InsideGanonCastle/InsideGanonCastle_Level_Room_20_Prefab_d2ed", module: "InsideGanonCastle_Level_Room_20_Prefab_d2ed", entry_inst: Some("DungeonSwitchShutterWithLockSet_3b94_7b13") },
    Entry { gate: "InsideGanonCastle/InsideGanonCastle_Level_Room_22_Prefab_f5f8", module: "InsideGanonCastle_Level_Room_22_Prefab_f5f8", entry_inst: Some("DungeonSwitchShutterWithLockSet_3b94_81d8") },
    Entry { gate: "InsideGanonCastle/InsideGanonCastle_Level_Room_24_Prefab_6066", module: "InsideGanonCastle_Level_Room_24_Prefab_6066", entry_inst: Some("DungeonSwitchShutterWithLockSet_3b94_fec5") },
    Entry { gate: "SpiritTemple/SpiritTemple_Level_Room_02_Prefab_7258", module: "SpiritTemple_Level_Room_02_Prefab_7258", entry_inst: Some("DungeonSwitchShutterLargeWithLockSet_5539_7907") },
    Entry { gate: "SpiritTemple/SpiritTemple_Level_Room_12_Prefab_036c", module: "SpiritTemple_Level_Room_12_Prefab_036c", entry_inst: Some("DungeonSwitchShutterLargeWithChainLockSet_WithLockSet_3b76_739b") },
    Entry { gate: "SpiritTemple/SpiritTemple_Level_Room_22_01_Prefab_7277", module: "SpiritTemple_Level_Room_22_01_Prefab_7277", entry_inst: Some("DungeonSwitchShutterLargeWithLockSet_5539_3f39") },
    Entry { gate: "SpiritTemple/SpiritTemple_Level_Room_25_Prefab_1804", module: "SpiritTemple_Level_Room_25_Prefab_1804", entry_inst: Some("DungeonSwitchShutterLargeWithLockSet_5539_bff2") },
    Entry { gate: "SpiritTemple/SpiritTemple_Level_Room_33_Prefab_b8ec", module: "SpiritTemple_Level_Room_33_Prefab_b8ec", entry_inst: Some("DungeonSwitchShutterBossWithChainLockSet_15e6_a5ae") },
    Entry { gate: "WaterTemple/WaterTemple_Level_Room_22_Prefab_84cd", module: "WaterTemple_Level_Room_22_Prefab_84cd", entry_inst: Some("DungeonSwitchShutterWithLockSet_3b94_eb26") },
];

pub fn souls_of(d: &ed::Data, rows: &[Row], gate: &str) -> Vec<String> {
    let Some(g) = d.gates.get(gate) else {
        return Vec::new();
    };
    let by_id: Map<&str, &str> = rows
        .iter()
        .filter_map(|r| match &r.verdict {
            Verdict::Bound(s) => Some((r.id.as_str(), s.as_str())),
            Verdict::Unbound(_) => None,
        })
        .collect();
    let mut out: Set<String> = Set::new();
    for w in &g.watches {
        if let Some(s) = by_id.get(w.placement.as_str()) {
            out.insert((*s).to_string());
        }
    }
    out.into_iter().collect()
}

fn find_shutter(a: &Ainb, e: &Entry) -> Res<usize> {
    match e.entry_inst {
        Some(inst) => {
            let hits: Vec<usize> = (0..a.els.len())
                .filter(|&i| a.prop_str(i, "InstanceName") == Some(inst))
                .collect();
            if hits.len() != 1 {
                return Err(E::Msg(format!("enemy shutters: {} has {} elements named {inst}", e.module, hits.len())));
            }
            Ok(hits[0])
        }
        None => {
            let hits: Vec<usize> = (0..a.els.len())
                .filter(|&i| a.el_name(i).contains("SwitchShutter"))
                .collect();
            if hits.len() != 1 {
                return Err(E::Msg(format!("enemy shutters: {} has {} SwitchShutter elements", e.module, hits.len())));
            }
            Ok(hits[0])
        }
    }
}

fn gate_lock(a: &mut Ainb, el: usize, name: &str, soul: (usize, u16), seed: &str) -> Res<bool> {
    let Some(g) = a.find_in(el, BOOL, name) else {
        return Ok(false);
    };
    let inp: crate::ainb::Input = a.input(BOOL, g).ok_or(E::Format("enemy shutters: lock input out of range"))?;
    if inp.src >= 0 {
        let old: (usize, u16) = (inp.src as usize, u16::try_from(inp.plug).map_err(|_| E::Format("enemy shutters: negative lock plug"))?);
        let and_at: usize = multi_node(a, AND_NODE, seed, &[old, soul])?;
        a.force_bool(el, name, false)?;
        a.link_bool(el, name, and_at as i16, 1)?;
        return Ok(true);
    }
    let val: u32 = if inp.val.len() >= 4 {
        u32::from_le_bytes([inp.val[0], inp.val[1], inp.val[2], inp.val[3]])
    } else {
        0
    };
    if val != 0 {
        a.link_bool(el, name, soul.0 as i16, soul.1 as i16)?;
        return Ok(true);
    }
    Ok(false)
}

pub fn wire(a: &mut Ainb, e: &Entry, souls: &[String]) -> Res<usize> {
    if souls.is_empty() {
        return Ok(0);
    }
    let el: usize = find_shutter(a, e)?;
    let mut nodes: Vec<(usize, u16)> = Vec::new();
    for s in souls {
        let flag: String = format!("{FP}{s}");
        let n: usize = bool_node(a, &flag, &format!("{SEED} {} {s}", e.module))?;
        nodes.push((n, 0));
    }
    let all: (usize, u16) = if nodes.len() == 1 {
        nodes[0]
    } else {
        let n: usize = multi_node(a, AND_NODE, &format!("{SEED} {} all", e.module), &nodes)?;
        (n, 1)
    };
    let mut touched: usize = 0;
    for lock in LOCKS {
        if gate_lock(a, el, lock, all, &format!("{SEED} {} {lock}", e.module))? {
            touched += 1;
        }
    }
    let bad: Vec<String> = audit(a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("enemy shutters: {} failed audit: {}", e.module, bad.join(", "))));
    }
    Ok(touched)
}

pub fn stage(rf: &mut Romfs, have: Have, d: &ed::Data, rows: &[Row]) -> Res<(Vec<Out>, usize)> {
    let mut outs: Vec<Out> = Vec::new();
    let mut doors: usize = 0;
    for e in DOORS {
        let souls: Vec<String> = souls_of(d, rows, e.gate);
        if souls.is_empty() {
            continue;
        }
        let path: String = format!("Logic/{}.logic.module.ainb", e.module);
        let raw: Vec<u8> = match have(&path) {
            Some(b) => b,
            None => rf.read(&path)?,
        };
        let mut a: Ainb = Ainb::parse(&raw)?;
        let n: usize = wire(&mut a, e, &souls)?;
        if n == 0 {
            continue;
        }
        let out: Vec<u8> = a.write()?;
        outs.push(Out { path, old: raw.len(), new: out.len(), z: out });
        doors += 1;
    }
    Ok((outs, doors))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::difficulty::enemy_bound;

    fn dump() -> Option<std::path::PathBuf> {
        let w: String = std::env::var("OOTRR_TESTS").ok()?;
        if !w.split(',').any(|x| matches!(x.trim(), "difficulty" | "all")) {
            return None;
        }
        std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from)
    }

    #[test]
    fn all_32_entry_shutters_wire_and_pass_audit() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_TESTS=difficulty and OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let d: &ed::Data = ed::data().unwrap();
        let rows: Vec<Row> = enemy_bound::bound(d, true, &[], &[]);
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let (outs, doors): (Vec<Out>, usize) = stage(&mut rf, &none, d, &rows).unwrap();
        let expected: usize = DOORS.iter().filter(|e| !souls_of(d, &rows, e.gate).is_empty()).count();
        assert!(expected >= 29, "expected at least 29 bound entry shutters, got {expected}");
        assert_eq!(doors, expected);
        assert_eq!(outs.len(), expected);
        for o in &outs {
            let a: Ainb = Ainb::parse(&o.z).unwrap();
            assert!(audit(&a).is_empty(), "{}: {:?}", o.path, audit(&a));
            let s: String = String::from_utf8_lossy(&o.z).into_owned();
            assert!(s.contains(FP), "{} lacks soul flag", o.path);
        }
    }
}
