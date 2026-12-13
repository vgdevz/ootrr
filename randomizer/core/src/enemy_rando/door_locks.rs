use std::collections::{BTreeSet as Set, VecDeque as Deq};

use crate::ainb::bars::{self, SHUTTER_PREFIX};
use crate::ainb::{audit, Ainb};
use crate::enemy_rando::data as ed;
use crate::enemy_rando::plan::Pick as Pk;
use crate::error::{Error as E, Res};
use crate::qol::Have as Hv;
use crate::romfs::Romfs as Rf;
use crate::staging::Out as Ot;

const MOD_EXT: &str = ".logic.module";

fn load(rf: &mut Rf, have: Hv, outs: &[Ot], p: &str) -> Res<Option<(Vec<u8>, Option<usize>)>> {
    if let Some(i) = outs.iter().position(|o| o.path == p) {
        return Ok(Some((outs[i].z.clone(), Some(i))));
    }
    if let Some(b) = have(p) {
        return Ok(Some((b, None)));
    }
    Ok(rf.read_opt(p)?.map(|b| (b, None)))
}

pub fn apply(rf: &mut Rf, have: Hv, picks: &[Pk], outs: &mut Vec<Ot>) -> Res<usize> {
    if picks.is_empty() {
        return Ok(0);
    }
    let picked: Set<&str> = picks.iter().map(|p| p.id.as_str()).collect();
    let mut seen: Set<String> = Set::new();
    let mut q: Deq<String> = Deq::new();
    for g in ed::data()?.gates.values() {
        if !g.qualifies() || !g.watches.iter().any(|w| picked.contains(w.placement.as_str())) {
            continue;
        }
        let Some(m) = g.module.as_deref() else {
            continue;
        };
        let p: String = format!("Logic/{m}{MOD_EXT}.ainb");
        if seen.insert(p.clone()) {
            q.push_back(p);
        }
    }
    let mut flipped: usize = 0;
    while let Some(p) = q.pop_front() {
        let Some((raw, existing)) = load(rf, have, outs, &p)? else {
            continue;
        };
        let mut a: Ainb = Ainb::parse(&raw)?;
        for i in 0..a.els.len() {
            if a.el_type(i) != 0 {
                continue;
            }
            let nm: &str = a.el_name(i);
            if nm.ends_with(MOD_EXT) && !nm.starts_with(SHUTTER_PREFIX) {
                let child: String = format!("Logic/{nm}.ainb");
                if seen.insert(child.clone()) {
                    q.push_back(child);
                }
            }
        }
        let n: usize = bars::show_locked(&mut a, |e| e.starts_with(SHUTTER_PREFIX))?;
        if n == 0 {
            continue;
        }
        let bad: Vec<String> = audit(&a);
        if !bad.is_empty() {
            return Err(E::Msg(format!("door_locks: {p}: {}", bad.join(", "))));
        }
        let written: Vec<u8> = a.write()?;
        let new_len: usize = written.len();
        if let Some(i) = existing {
            outs[i].new = new_len;
            outs[i].z = written;
        } else {
            outs.push(Ot { path: p, old: raw.len(), new: new_len, z: written });
        }
        flipped += n;
    }
    Ok(flipped)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap as Tree;
    use std::path::PathBuf as PB;

    use crate::ainb::bars::{LATTICE_PREFIX, LOCK_PREFIX};
    use crate::enemy_rando::data::Gate as Gt;

    use super::*;

    fn romfs() -> Option<Rf> {
        let p: PB = ootrr_game::test_romfs::path();
        Rf::open(&p).ok()
    }

    fn all_gate_picks() -> Vec<Pk> {
        let mut out: Vec<Pk> = Vec::new();
        let mut seen: Set<String> = Set::new();
        for g in ed::data().unwrap().gates.values() {
            if !g.qualifies() {
                continue;
            }
            for w in &g.watches {
                if seen.insert(w.placement.clone()) {
                    out.push(Pk {
                        id: w.placement.clone(),
                        map: g.map.clone(),
                        hash: 0,
                        from: String::new(),
                        to: String::new(),
                    });
                }
            }
        }
        out
    }

    #[test]
    fn empty_picks_emits_zero_outputs() {
        let Some(mut rf) = romfs() else {
            return;
        };
        let mut outs: Vec<Ot> = Vec::new();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let n: usize = apply(&mut rf, &none, &[], &mut outs).unwrap();
        assert_eq!(n, 0);
        assert!(outs.is_empty());
    }

    #[test]
    fn all_qualifying_gates_flip_lattice_inputs_and_stay_idempotent() {
        let Some(mut rf) = romfs() else {
            return;
        };
        let picks: Vec<Pk> = all_gate_picks();
        let mut outs: Vec<Ot> = Vec::new();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let n: usize = apply(&mut rf, &none, &picks, &mut outs).unwrap();
        assert_eq!(outs.len(), 26);
        assert_eq!(n, 42);
        let paths: Set<&str> = outs.iter().map(|o| o.path.as_str()).collect();
        assert_eq!(paths.len(), outs.len());
        assert!(paths.contains("Logic/SpiritTemple_Level_Room_12_Prefab_036c.logic.module.ainb"));
        assert!(paths.contains("Logic/SpiritTemple_Level_Room_25_Prefab_1804.logic.module.ainb"));
        assert!(paths.contains("Logic/Gimmick_DodongoCavern_MiddleBoss02_6dee.logic.module.ainb"));
        let mut shutter_els: usize = 0;
        let mut by_path: Tree<String, Vec<u8>> = Tree::new();
        for o in &outs {
            let a: Ainb = Ainb::parse(&o.z).unwrap();
            assert!(audit(&a).is_empty(), "{}", o.path);
            assert_eq!(a.write().unwrap(), o.z, "{}", o.path);
            let orig: Ainb = Ainb::parse(&rf.read(&o.path).unwrap()).unwrap();
            for i in 0..orig.els.len() {
                if orig.el_type(i) != 0 || !orig.el_name(i).starts_with(SHUTTER_PREFIX) {
                    continue;
                }
                let mut flipped_here: bool = false;
                for g in orig.input_ids(i, 1) {
                    let Some(ox) = orig.input(1, g) else {
                        continue;
                    };
                    let nm: &str = orig.s(ox.name);
                    let Some(side) = nm.strip_prefix(LATTICE_PREFIX) else {
                        continue;
                    };
                    let nx: crate::ainb::Input = a.input(1, a.find_in(i, 1, nm).unwrap()).unwrap();
                    if ox.val != nx.val {
                        let lock_name: String = format!("{LOCK_PREFIX}{side}");
                        let lock_in: crate::ainb::Input = orig.input(1, orig.find_in(i, 1, &lock_name).unwrap()).unwrap();
                        assert_ne!(lock_in.src, -1, "{}: {} flipped without linked {}", o.path, nm, lock_name);
                        flipped_here = true;
                    }
                }
                if flipped_here {
                    shutter_els += 1;
                }
            }
            by_path.insert(o.path.clone(), o.z.clone());
        }
        assert_eq!(shutter_els, 40);
        let again = |p: &str| -> Option<Vec<u8>> { by_path.get(p).cloned() };
        let mut second: Vec<Ot> = Vec::new();
        let n2: usize = apply(&mut rf, &again, &picks, &mut second).unwrap();
        assert_eq!(n2, 0);
        assert!(second.is_empty());
        let n3: usize = apply(&mut rf, &none, &picks, &mut outs).unwrap();
        assert_eq!(n3, 0);
        assert_eq!(outs.len(), 26);
    }

    #[test]
    fn updates_existing_out_in_place_without_duplicating() {
        let Some(mut rf) = romfs() else {
            return;
        };
        let p: &str = "Logic/SpiritTemple_Level_Room_12_Prefab_036c.logic.module.ainb";
        let raw: Vec<u8> = rf.read(p).unwrap();
        let g: &Gt = ed::data().unwrap().gates.values().find(|g| g.module.as_deref() == Some("SpiritTemple_Level_Room_12_Prefab_036c")).unwrap();
        let picks: Vec<Pk> = vec![Pk {
            id: g.watches[0].placement.clone(),
            map: g.map.clone(),
            hash: 0,
            from: String::new(),
            to: String::new(),
        }];
        let mut outs: Vec<Ot> = vec![Ot { path: p.to_string(), old: 1234, new: raw.len(), z: raw }];
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let n: usize = apply(&mut rf, &none, &picks, &mut outs).unwrap();
        assert_eq!(n, 2);
        assert_eq!(outs.len(), 1);
        assert_eq!(outs[0].path, p);
        assert_eq!(outs[0].old, 1234);
        let a: Ainb = Ainb::parse(&outs[0].z).unwrap();
        assert!(audit(&a).is_empty());
    }
}
