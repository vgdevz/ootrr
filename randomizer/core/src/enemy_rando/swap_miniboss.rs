use crate::ainb::{audit, Ainb, Input};
use crate::enemy_rando::plan::Pick as Pk;
use crate::error::{Error as E, Res};
use crate::murmur::murmur3_32 as m32;
use crate::qol::Have as Hv;
use crate::romfs::Romfs as Rf;
use crate::staging::Out as Ot;

const BOOL: usize = 1;
const IN_BOOL: usize = 16;
const OUT_BOOL: usize = 4;
const MULTI: usize = 8;
const SIMPLE: &str = "ActorLogicSimpleActor";
const FLAG_USED: u32 = 2 << 30;

const KEEP_INS: [&str; 3] = ["Logic_Create", "Logic_Delete", "RespawnTrigger"];

struct Rule {
    ainb: &'static str,
    node: &'static str,
    orig: &'static str,
    hashes: &'static [u64],
    ports: &'static [(i16, i16)],
    cut: &'static [i16],
}

const RULES: &[Rule] = &[
    Rule {
        ainb: "Logic/WaterTemple_Level_Room_22_Prefab_84cd.logic.module.ainb",
        node: "ActorLogicDarkLink",
        orig: "Enemy_MiddleBoss_DarkLink",
        hashes: &[0x4974_2020_72be_aec6],
        ports: &[(0, 0), (3, 0), (2, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/Enemy_MiddleBoss_BigOcto_Prefab_076e.logic.module.ainb",
        node: "ActorLogicEnemyMiddleBossBigOcto",
        orig: "Enemy_MiddleBoss_BigOcto",
        hashes: &[0xe86c_b93b_c02d_b550],
        ports: &[(2, 0)],
        cut: &[5, 6],
    },
    Rule {
        ainb: "Logic/DeathMountainTrail_Child_Prefab_37f2.logic.module.ainb",
        node: "ActorLogicEnemyTektite",
        orig: "Enemy_Tektite_Red",
        hashes: &[0x498f_0c19_6db7_b2d2, 0xba54_d3d3_81b6_9858, 0xd11a_f6a7_136a_7ebc, 0xfb00_1650_712f_186a],
        ports: &[(0, 0), (3, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/DeathMountainTrail_Adult_Prefab_8339.logic.module.ainb",
        node: "ActorLogicEnemyTektite",
        orig: "Enemy_Tektite_Red",
        hashes: &[0xebeb_99f6_3bd0_6c13],
        ports: &[(0, 0), (3, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/ZoraRiver_Child_Prefab_61ca.logic.module.ainb",
        node: "ActorLogicEnemyTektite",
        orig: "Enemy_Tektite_Blue",
        hashes: &[0x4bd7_8821_b2c2_9a99, 0xe3cd_1b69_d3e0_9e35],
        ports: &[(0, 0), (3, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/WaterTemple_Level_Room_10_Prefab_5812.logic.module.ainb",
        node: "ActorLogicEnemyTektite",
        orig: "Enemy_Tektite_Blue",
        hashes: &[0x1f3a_866c_017d_bf42, 0xaddb_2f74_9646_fa73, 0xbb20_b521_e933_092a],
        ports: &[(0, 0), (3, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/WaterTemple_Level_Room_15_Prefab_692d.logic.module.ainb",
        node: "ActorLogicEnemyTektite",
        orig: "Enemy_Tektite_Blue",
        hashes: &[0x04a5_e7a5_4cfe_e0b2, 0xad38_cd02_1819_4092, 0xe793_836a_093c_ed12],
        ports: &[(0, 0), (3, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/InsideGanonCastle_Level_Room_10_Prefab_b27b.logic.module.ainb",
        node: "ActorLogicEnemyBubbleBase",
        orig: "Enemy_Bubble_Red",
        hashes: &[0xb290_1e4d_3fbf_876a, 0xbb92_cba0_597a_49ea],
        ports: &[(0, 0), (4, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/IceCavern_Level_Room_10_Prefab_de1c.logic.module.ainb",
        node: "ActorLogicEnemyKeese",
        orig: "Enemy_Keese",
        hashes: &[0x800a_538d_f91f_7f52, 0xa14e_10e3_40f1_34da],
        ports: &[(0, 0), (3, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/ForestTemple_Level_Room_23_Prefab_7e31.logic.module.ainb",
        node: "ActorLogicWallmaster",
        orig: "Enemy_Wallmaster",
        hashes: &[0x4d7e_4778_9c6f_2627],
        ports: &[(0, 0), (1, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/InsideGanonCastle_Level_Room_17_Prefab_396d.logic.module.ainb",
        node: "ActorLogicWallmaster",
        orig: "Enemy_Wallmaster",
        hashes: &[0x2a45_7ff5_1d69_5e73, 0x9360_737c_9b81_8fbd, 0xfb67_1b27_190c_be84],
        ports: &[(0, 0), (1, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/DeathMountainTrail_Child_Prefab_84f0.logic.module.ainb",
        node: "ActorLogicEnemyTektite",
        orig: "Enemy_Tektite_Red",
        hashes: &[0x1c14_d73d_90a2_8b79, 0x498f_0c19_6db7_b2d2, 0x8add_6f05_53f4_19f3, 0xb831_e8ff_4281_c5bb, 0xba54_d3d3_81b6_9858, 0xfb00_1650_712f_186a],
        ports: &[(0, 0), (1, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/ShadowTemple_Level_Room_B3FB4F_F_Prefab_6cf3.logic.module.ainb",
        node: "ActorLogicEnemyKeese",
        orig: "Enemy_Keese",
        hashes: &[0x687d_9f8f_c2a6_6530, 0x6a09_4e28_f9f1_261d, 0xdaf6_0389_b033_32ec, 0xeaee_25f9_c225_24f5],
        ports: &[(0, 0), (3, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/FireTemple_Level_Room_10_Prefab_1bf8.logic.module.ainb",
        node: "ActorLogicEnemyKeese",
        orig: "Enemy_Keese",
        hashes: &[0x1e4e_5cf3_10db_1ee9, 0x3ee7_33d5_ca58_19e6, 0x6dae_0d4a_f9be_8313, 0xfde5_3852_3597_15f1],
        ports: &[(0, 0), (3, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/HyruleField_LakeHylia_Adult_Prefab_4174.logic.module.ainb",
        node: "ActorLogicEnemyTektite",
        orig: "Enemy_Tektite_Blue",
        hashes: &[
            0x082a_4f6f_a768_dec2,
            0x115c_360e_b18f_3aa3,
            0x176d_2d72_0afd_767b,
            0x193d_f07a_716f_3e6b,
            0x2be8_5c46_2adf_026b,
            0x4015_045b_1f67_0d29,
            0x4989_ab61_15da_3f72,
            0x4b81_bcf4_50cf_3146,
            0x5d35_4109_0948_394d,
            0x5dcd_510b_2d02_37a3,
            0x6c94_a1c9_343a_850d,
            0x9c34_a35e_088a_d1d4,
            0xc315_4381_18ea_8f75,
            0xc88c_12e0_0f43_3fa4,
            0xd22f_5d3b_8fb5_20a8,
            0xd555_5b0a_82d3_0da1,
            0xe047_b675_ec7a_5dc7,
            0xe883_7185_34df_1791,
            0xfb42_98f7_42c5_c14b,
            0xfded_d8ce_67a1_455c,
            0xfe02_cb2b_ec62_f963,
        ],
        ports: &[(0, 0), (1, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/ForestTemple_Level_Room_06_Prefab_61dc.logic.module.ainb",
        node: "ActorLogicSimpleEnemy",
        orig: "Enemy_Stalfos_Weak",
        hashes: &[0x16bf_797c_856d_dcc9, 0x9216_91d2_cb1b_a63b],
        ports: &[(0, 0), (3, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/Enemy_Scrub_Mad_Set_01_f284.logic.module.ainb",
        node: "ActorLogicSimpleEnemy",
        orig: "Enemy_Scrub_Mad",
        hashes: &[
            0x0082_a06b_47e4_46a1,
            0x10a5_2589_516e_ad3b,
            0x3175_13dc_a107_ff06,
            0x32fd_5d11_1bf9_bb58,
            0x382a_1526_c27a_22a5,
            0x3f0b_b048_ed2d_3cf5,
            0x4797_38a3_b5ff_f501,
            0x4cd1_a6a8_66b4_1ca8,
            0x4f71_3419_9357_b6ee,
            0x50f4_2137_34c8_2164,
            0x55f5_95b1_7492_b7c5,
            0x71ac_dd96_00d7_c81a,
            0x7265_06d8_1114_e609,
            0x7bab_8198_2d26_b4c9,
            0x8d3c_f72e_7644_9973,
            0x963e_73dd_48b5_eaca,
            0xa1c6_9c80_db0f_f055,
            0xa861_90c2_7833_9ea5,
            0xaf6b_9735_aa20_305f,
            0xdc07_06d4_fb6a_8761,
            0xdd8b_173d_d299_0084,
            0xe0ac_faad_ea90_024d,
            0xe9dd_6bcf_441a_85ca,
            0xfd28_f541_e45d_1407,
        ],
        ports: &[(0, 0), (3, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/BottomOfTheWell_Level_Room_01_Prefab_be99.logic.module.ainb",
        node: "ActorLogicEnemyBubbleBase",
        orig: "Enemy_Bubble_Green_Big",
        hashes: &[0x1a02_0e7a_1619_74ed, 0x419e_9f6e_c443_6619],
        ports: &[(0, 0), (4, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/Gimmick_SolarSwitch_Wallmaster_3ab4.logic.module.ainb",
        node: "ActorLogicWallmaster",
        orig: "Enemy_Wallmaster",
        hashes: &[0x4ea8_01cb_d839_959f],
        ports: &[(0, 0), (1, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/WaterTemple_Level_Room_12_Prefab_0be5.logic.module.ainb",
        node: "ActorLogicEnemyShellBlade",
        orig: "Enemy_ShellBlade",
        hashes: &[0x0eaa_bfaa_e361_b8c5, 0x1db9_21a9_8e8b_b23b],
        ports: &[(0, 0), (3, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/Enemy_Anubis_Set_4d6e.logic.module.ainb",
        node: "ActorLogicAnubis",
        orig: "Enemy_Anubis",
        hashes: &[0x3698_ad7b_07ee_c05e, 0x6021_82ec_eb42_77a0, 0x8846_9fe5_28b2_5caa, 0xafea_6c78_fd74_fbdb],
        ports: &[(0, 0), (1, 1)],
        cut: &[],
    },
];

fn remove_bool_in(a: &mut Ainb, i: usize, name: &str) -> Res<bool> {
    let Some(g) = a.find_in(i, BOOL, name) else {
        return Ok(false);
    };
    let o: usize = g * IN_BOOL;
    a.ins[BOOL].drain(o..o + IN_BOOL);
    a.params[i].ioe[BOOL][1] -= 1;
    for j in i + 1..a.params.len() {
        a.params[j].ioe[BOOL][0] -= 1;
    }
    Ok(true)
}

fn set_simple_outs(a: &mut Ainb, i: usize, dead_used: bool, alive_used: bool) {
    let b: usize = a.params[i].ioe[BOOL][2] as usize;
    let old_n: usize = a.params[i].ioe[BOOL][3] as usize;
    let dead: u32 = a.pool.add("Dead") | if dead_used { FLAG_USED } else { 0 };
    let alive: u32 = a.pool.add("Logic_Alive") | if alive_used { FLAG_USED } else { 0 };
    let mut rep: Vec<u8> = Vec::with_capacity(2 * OUT_BOOL);
    rep.extend_from_slice(&dead.to_le_bytes());
    rep.extend_from_slice(&alive.to_le_bytes());
    let o: usize = b * OUT_BOOL;
    a.outs[BOOL].splice(o..o + old_n * OUT_BOOL, rep);
    a.params[i].ioe[BOOL][3] = 2;
    let delta: i32 = 2 - old_n as i32;
    for j in i + 1..a.params.len() {
        let prev: i32 = a.params[j].ioe[BOOL][2] as i32;
        a.params[j].ioe[BOOL][2] = (prev + delta) as u32;
    }
}

fn simplify_el(a: &mut Ainb, i: usize, ports: &[(i16, i16)], cut: &[i16]) -> Res<()> {
    let target: i16 = i16::try_from(i).map_err(|_| E::Format("ainb: element index out of range"))?;
    let mut to_cut: Vec<(usize, String)> = Vec::new();
    for j in 0..a.els.len() {
        for g in a.input_ids(j, BOOL) {
            let Some(x): Option<Input> = a.input(BOOL, g) else {
                continue;
            };
            if x.src == target && cut.contains(&x.plug) {
                to_cut.push((j, a.s(x.name).to_string()));
            }
        }
    }
    for (j, nm) in to_cut {
        let _ = a.force_bool(j, &nm, false)?;
    }
    let drop_ins: Vec<String> = a
        .input_ids(i, BOOL)
        .into_iter()
        .filter_map(|g| a.input(BOOL, g).map(|x| a.s(x.name).to_string()))
        .filter(|nm| !KEEP_INS.contains(&nm.as_str()))
        .collect();
    for nm in drop_ins {
        let _ = a.force_bool(i, &nm, false)?;
        let _ = remove_bool_in(a, i, &nm)?;
    }
    let off: u32 = a.pool.add(SIMPLE);
    let h: u32 = m32(SIMPLE.as_bytes(), 0);
    a.els[i][8..12].copy_from_slice(&off.to_le_bytes());
    a.els[i][12..16].copy_from_slice(&h.to_le_bytes());
    let total: usize = a.ins[BOOL].len() / IN_BOOL;
    let mut dead_used: bool = false;
    let mut alive_used: bool = false;
    for g in 0..total {
        let Some(x): Option<Input> = a.input(BOOL, g) else {
            continue;
        };
        if x.src == target {
            let next: i16 = ports.iter().find(|&&(f, _)| f == x.plug).map(|&(_, t)| t).unwrap_or(0);
            let o: usize = g * IN_BOOL + 6;
            a.ins[BOOL][o..o + 2].copy_from_slice(&next.to_le_bytes());
            if next == 0 {
                dead_used = true;
            } else if next == 1 {
                alive_used = true;
            }
        } else if x.src <= -100 {
            let base: usize = (-100 - x.src) as usize;
            let cnt: usize = x.plug.max(0) as usize;
            for m in base..base + cnt {
                let mo: usize = m * MULTI;
                if mo + 4 > a.multi.len() {
                    break;
                }
                let msrc: i16 = i16::from_le_bytes([a.multi[mo], a.multi[mo + 1]]);
                if msrc != target {
                    continue;
                }
                let mplug: i16 = i16::from_le_bytes([a.multi[mo + 2], a.multi[mo + 3]]);
                let next: i16 = ports.iter().find(|&&(f, _)| f == mplug).map(|&(_, t)| t).unwrap_or(0);
                a.multi[mo + 2..mo + 4].copy_from_slice(&next.to_le_bytes());
                if next == 0 {
                    dead_used = true;
                } else if next == 1 {
                    alive_used = true;
                }
            }
        }
    }
    set_simple_outs(a, i, dead_used, alive_used);
    Ok(())
}

fn rewrite_rule(raw: &[u8], r: &Rule) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let els: Vec<usize> = a.find_els(r.node);
    if els.is_empty() {
        return Err(E::Msg(format!("swap_miniboss: missing {} in {}", r.node, r.ainb)));
    }
    for i in els {
        simplify_el(&mut a, i, r.ports, r.cut)?;
    }
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("swap_miniboss: {} audit: {}", r.ainb, bad.join(", "))));
    }
    a.write()
}

fn rule_active(picks: &[Pk], r: &Rule) -> bool {
    picks.iter().any(|p| r.hashes.contains(&p.hash) && p.to != r.orig)
}

pub fn fix(rf: &mut Rf, have: Hv, picks: &[Pk]) -> Res<Vec<Ot>> {
    let mut outs: Vec<Ot> = Vec::new();
    for r in RULES {
        if rule_active(picks, r) && have(r.ainb).is_none() {
            let raw: Vec<u8> = rf.read(r.ainb)?;
            let edited: Vec<u8> = rewrite_rule(&raw, r)?;
            outs.push(Ot { path: r.ainb.to_string(), old: raw.len(), new: edited.len(), z: edited });
        }
    }
    Ok(outs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::romfs::Romfs;
    use std::path::PathBuf as PB;

    fn romfs() -> Option<Romfs> {
        let p: PB = PB::from(std::env::var("OOTRR_ROMFS").ok()?);
        Romfs::open(&p).ok()
    }

    #[test]
    fn every_miniboss_and_kind_logic_rule_rewrites_and_passes_audit() {
        let Some(rf) = romfs() else {
            return;
        };
        assert_eq!(RULES.len(), 21);
        for r in RULES {
            let raw: Vec<u8> = rf.read(r.ainb).unwrap();
            let orig: Ainb = Ainb::parse(&raw).unwrap();
            let targets: Vec<i16> = orig.find_els(r.node).into_iter().map(|i| i as i16).collect();
            let edited: Vec<u8> = rewrite_rule(&raw, r).unwrap();
            let a: Ainb = Ainb::parse(&edited).unwrap();
            assert!(a.find_els(r.node).is_empty(), "{}", r.ainb);
            assert!(!a.find_els(SIMPLE).is_empty(), "{}", r.ainb);
            let total: usize = a.ins[BOOL].len() / IN_BOOL;
            for g in 0..total {
                let Some(x): Option<Input> = a.input(BOOL, g) else {
                    continue;
                };
                if targets.contains(&x.src) {
                    assert!(x.plug == 0 || x.plug == 1, "{} plug {}", r.ainb, x.plug);
                } else if x.src <= -100 {
                    let base: usize = (-100 - x.src) as usize;
                    let cnt: usize = x.plug.max(0) as usize;
                    for m in base..base + cnt {
                        let mo: usize = m * MULTI;
                        let msrc: i16 = i16::from_le_bytes([a.multi[mo], a.multi[mo + 1]]);
                        let mplug: i16 = i16::from_le_bytes([a.multi[mo + 2], a.multi[mo + 3]]);
                        if targets.contains(&msrc) {
                            assert!(mplug == 0 || mplug == 1, "{} multi plug {}", r.ainb, mplug);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn anubis_set_rule_drops_point_symmetry_and_preserves_dead_and_alive() {
        let Some(rf) = romfs() else {
            return;
        };
        let r: &Rule = RULES.iter().find(|r| r.ainb == "Logic/Enemy_Anubis_Set_4d6e.logic.module.ainb").unwrap();
        let raw: Vec<u8> = rf.read(r.ainb).unwrap();
        let orig: Ainb = Ainb::parse(&raw).unwrap();
        let targets: Vec<usize> = orig.find_els(r.node);
        assert!(!targets.is_empty());
        assert!(targets.iter().any(|&i| orig.find_in(i, BOOL, "PointSymmetryMoving").is_some()));
        let edited: Vec<u8> = rewrite_rule(&raw, r).unwrap();
        let a: Ainb = Ainb::parse(&edited).unwrap();
        assert!(audit(&a).is_empty());
        assert!(a.find_els(r.node).is_empty());
        for &i in &targets {
            assert_eq!(a.el_name(i), SIMPLE);
            assert!(a.find_in(i, BOOL, "PointSymmetryMoving").is_none());
            let b: usize = a.params[i].ioe[BOOL][2] as usize;
            let cnt: usize = a.params[i].ioe[BOOL][3] as usize;
            assert_eq!(cnt, 2);
            let o0: u32 = u32::from_le_bytes(a.outs[BOOL][b * OUT_BOOL..b * OUT_BOOL + 4].try_into().unwrap()) & !FLAG_USED;
            let o1: u32 = u32::from_le_bytes(a.outs[BOOL][(b + 1) * OUT_BOOL..(b + 1) * OUT_BOOL + 4].try_into().unwrap()) & !FLAG_USED;
            assert_eq!(a.s(o0), "Dead");
            assert_eq!(a.s(o1), "Logic_Alive");
        }
    }
}
