use super::{Ainb, Input};
use crate::error::{Error, Res};

const BOOL: usize = 1;
pub const SHUTTER_PREFIX: &str = "DungeonSwitchShutter";
pub const LATTICE_PREFIX: &str = "InvalidLattice";
pub const LOCK_PREFIX: &str = "Lock";
pub const ERR_SHUTTER: &str = "ainb bars: expected one shutter element";
pub const ERR_INPUT: &str = "ainb bars: the shutter has no matching input";
pub const ERR_NOT_HIDDEN: &str = "ainb bars: the shutter input is not a constant true";

fn flip_const_true(a: &mut Ainb, el: usize, input: &str) -> Res<bool> {
    let g: usize = a.find_in(el, BOOL, input).ok_or(Error::Format(ERR_INPUT))?;
    let x: Input = a.input(BOOL, g).ok_or(Error::Format("ainb bars: input out of range"))?;
    if x.src != -1 || x.val != 1u32.to_le_bytes() {
        return Ok(false);
    }
    a.force_bool(el, input, false)?;
    Ok(true)
}

pub fn show(a: &mut Ainb, el: &str, input: &str) -> Res<()> {
    let [door] = a.find_els(el)[..] else {
        return Err(Error::Format(ERR_SHUTTER));
    };
    if !flip_const_true(a, door, input)? {
        return Err(Error::Format(ERR_NOT_HIDDEN));
    }
    Ok(())
}

pub fn show_matching(a: &mut Ainb, el_match: impl Fn(&str) -> bool, in_match: impl Fn(&str) -> bool) -> Res<usize> {
    let mut n: usize = 0;
    for i in 0..a.els.len() {
        if a.el_type(i) != 0 || !el_match(a.el_name(i)) {
            continue;
        }
        let inputs: Vec<String> = a
            .input_ids(i, BOOL)
            .into_iter()
            .filter_map(|g| a.input(BOOL, g).map(|x| a.s(x.name).to_string()))
            .filter(|nm| in_match(nm))
            .collect();
        for nm in inputs {
            if flip_const_true(a, i, &nm)? {
                n += 1;
            }
        }
    }
    Ok(n)
}

pub fn show_locked(a: &mut Ainb, el_match: impl Fn(&str) -> bool) -> Res<usize> {
    let mut n: usize = 0;
    for i in 0..a.els.len() {
        if a.el_type(i) != 0 || !el_match(a.el_name(i)) {
            continue;
        }
        let inputs: Vec<String> = a
            .input_ids(i, BOOL)
            .into_iter()
            .filter_map(|g| a.input(BOOL, g).map(|x| a.s(x.name).to_string()))
            .filter(|nm| {
                nm.strip_prefix(LATTICE_PREFIX)
                    .map(|side| format!("{LOCK_PREFIX}{side}"))
                    .and_then(|lock| a.find_in(i, BOOL, &lock))
                    .and_then(|g| a.input(BOOL, g))
                    .is_some_and(|x| x.src != -1)
            })
            .collect();
        for nm in inputs {
            if flip_const_true(a, i, &nm)? {
                n += 1;
            }
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::ainb::audit;
    use crate::ainb::build::Spec;
    use crate::ainb::grow::CONST as GROW_CONST;
    use crate::ainb::tests::synth;

    fn flag(v: bool) -> Vec<u8> {
        u32::from(v).to_le_bytes().to_vec()
    }

    #[test]
    fn show_flips_single_exact_shutter_input_and_refuses_missing_multiple_linked_or_false() {
        let sh: &str = "DungeonSwitchShutterWithLockSet_3b94.logic.module";
        let mut a: Ainb = synth();
        let q: usize = a.add_node(&Spec::query("HoldGameDataGetBoolSimple", "bars#q").out(1, "Bool")).unwrap();
        let d: usize = a
            .add_node(
                &Spec::node(sh, "bars#d")
                    .constant(1, "InvalidLatticeMinusZ", flag(false))
                    .constant(1, "InvalidLatticePlusZ", flag(true))
                    .linked(1, "LockPlusZ", q, 0),
            )
            .unwrap();
        show(&mut a, sh, "InvalidLatticePlusZ").unwrap();
        let x: Input = a.input(BOOL, a.find_in(d, BOOL, "InvalidLatticePlusZ").unwrap()).unwrap();
        assert_eq!((x.src, x.flags, x.val), (-1, GROW_CONST, flag(false)));
        assert!(audit(&a).is_empty());
        let b: Vec<u8> = a.write().unwrap();
        let mut c: Ainb = Ainb::parse(&b).unwrap();
        assert_eq!(c.write().unwrap(), b);
        assert!(matches!(show(&mut c, sh, "InvalidLatticePlusZ"), Err(Error::Format(ERR_NOT_HIDDEN))));
        assert!(matches!(show(&mut c, sh, "InvalidLatticeMinusZ"), Err(Error::Format(ERR_NOT_HIDDEN))));
        assert!(matches!(show(&mut c, sh, "LockPlusZ"), Err(Error::Format(ERR_NOT_HIDDEN))));
        assert_eq!(c.input(BOOL, c.find_in(d, BOOL, "LockPlusZ").unwrap()).unwrap().src, q as i16);
        assert!(matches!(show(&mut c, sh, "MissingInput"), Err(Error::Format(ERR_INPUT))));
        assert!(matches!(show(&mut c, "MissingShutter", "InvalidLatticePlusZ"), Err(Error::Format(ERR_SHUTTER))));
        c.add_node(&Spec::node(sh, "bars#d2").constant(1, "InvalidLatticePlusZ", flag(true))).unwrap();
        assert!(matches!(show(&mut c, sh, "InvalidLatticePlusZ"), Err(Error::Format(ERR_SHUTTER))));
    }

    #[test]
    fn show_matching_flips_all_const_true_inputs_across_multiple_shutters_and_keeps_others() {
        let mut a: Ainb = synth();
        let q: usize = a.add_node(&Spec::query("HoldGameDataGetBoolSimple", "match#q").out(1, "Bool")).unwrap();
        let s1: usize = a
            .add_node(
                &Spec::node("DungeonSwitchShutterLargeWithLockSet_5539.logic.module", "match#s1")
                    .constant(1, "InvalidLatticeMinusZ", flag(false))
                    .constant(1, "InvalidLatticePlusZ", flag(true))
                    .linked(1, "LockPlusZ", q, 0),
            )
            .unwrap();
        let s2: usize = a
            .add_node(
                &Spec::node("DungeonSwitchShutterLargeWithChainLockSet_WithLockSet_3b76.logic.module", "match#s2")
                    .constant(1, "InvalidLatticeMinusZ", flag(true))
                    .linked(1, "InvalidLatticePlusZ", q, 0),
            )
            .unwrap();
        a.set_bool_default(s2, "InvalidLatticePlusZ", true).unwrap();
        let other: usize = a
            .add_node(&Spec::node("OtherShutterLike", "match#other").constant(1, "InvalidLatticeMinusZ", flag(true)))
            .unwrap();
        let n: usize = show_matching(&mut a, |e| e.starts_with(SHUTTER_PREFIX), |name| name.starts_with(LATTICE_PREFIX)).unwrap();
        assert_eq!(n, 2);
        let x1_m: Input = a.input(BOOL, a.find_in(s1, BOOL, "InvalidLatticeMinusZ").unwrap()).unwrap();
        let x1_p: Input = a.input(BOOL, a.find_in(s1, BOOL, "InvalidLatticePlusZ").unwrap()).unwrap();
        let x1_l: Input = a.input(BOOL, a.find_in(s1, BOOL, "LockPlusZ").unwrap()).unwrap();
        assert_eq!((x1_m.src, x1_m.val), (-1, flag(false)));
        assert_eq!((x1_p.src, x1_p.flags, x1_p.val), (-1, GROW_CONST, flag(false)));
        assert_eq!(x1_l.src, q as i16);
        let x2_m: Input = a.input(BOOL, a.find_in(s2, BOOL, "InvalidLatticeMinusZ").unwrap()).unwrap();
        let x2_p: Input = a.input(BOOL, a.find_in(s2, BOOL, "InvalidLatticePlusZ").unwrap()).unwrap();
        assert_eq!((x2_m.src, x2_m.flags, x2_m.val), (-1, GROW_CONST, flag(false)));
        assert_eq!((x2_p.src, x2_p.val), (q as i16, flag(true)));
        let xo: Input = a.input(BOOL, a.find_in(other, BOOL, "InvalidLatticeMinusZ").unwrap()).unwrap();
        assert_eq!((xo.src, xo.val), (-1, flag(true)));
        assert!(audit(&a).is_empty());
        let b: Vec<u8> = a.write().unwrap();
        let mut c: Ainb = Ainb::parse(&b).unwrap();
        assert_eq!(c.write().unwrap(), b);
        assert_eq!(show_matching(&mut c, |e| e.starts_with(SHUTTER_PREFIX), |name| name.starts_with(LATTICE_PREFIX)).unwrap(), 0);
    }

    #[test]
    fn show_matching_flips_spirit_temple_room_12_shutters_in_romfs() {
        let root: PB = ootrr_game::test_romfs::path();
        let Ok(raw) = std::fs::read(root.join("Logic").join("SpiritTemple_Level_Room_12_Prefab_036c.logic.module.ainb")) else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", root.display());
            return;
        };
        let mut a: Ainb = Ainb::parse(&raw).unwrap();
        let n: usize = show_matching(&mut a, |e| e.starts_with(SHUTTER_PREFIX), |name| name.starts_with(LATTICE_PREFIX)).unwrap();
        assert_eq!(n, 2);
        assert!(audit(&a).is_empty());
        let out: Vec<u8> = a.write().unwrap();
        let mut back: Ainb = Ainb::parse(&out).unwrap();
        assert_eq!(back.write().unwrap(), out);
        assert_eq!(show_matching(&mut back, |e| e.starts_with(SHUTTER_PREFIX), |name| name.starts_with(LATTICE_PREFIX)).unwrap(), 0);
    }

    #[test]
    fn show_locked_only_flips_sides_with_a_linked_lock_input() {
        let mut a: Ainb = synth();
        let q: usize = a.add_node(&Spec::query("HoldGameDataGetBoolSimple", "locked#q").out(1, "Bool")).unwrap();
        let s: usize = a
            .add_node(
                &Spec::node("DungeonSwitchShutterLargeWithLockSet_5539.logic.module", "locked#s")
                    .constant(1, "InvalidLatticeMinusZ", flag(true))
                    .constant(1, "InvalidLatticePlusZ", flag(true))
                    .constant(1, "LockMinusZ", flag(false))
                    .linked(1, "LockPlusZ", q, 0),
            )
            .unwrap();
        let n: usize = show_locked(&mut a, |e| e.starts_with(SHUTTER_PREFIX)).unwrap();
        assert_eq!(n, 1);
        let xm: Input = a.input(BOOL, a.find_in(s, BOOL, "InvalidLatticeMinusZ").unwrap()).unwrap();
        let xp: Input = a.input(BOOL, a.find_in(s, BOOL, "InvalidLatticePlusZ").unwrap()).unwrap();
        assert_eq!((xm.src, xm.val), (-1, flag(true)));
        assert_eq!((xp.src, xp.flags, xp.val), (-1, GROW_CONST, flag(false)));
        assert!(audit(&a).is_empty());
    }
}
