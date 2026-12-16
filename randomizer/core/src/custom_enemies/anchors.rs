use crate::difficulty::extras::EXT;
use crate::enemy_rando::plan::{Add, Pick};
use crate::enemy_rando::swap_plando::Entry as En;
use crate::error::Res;
use crate::romfs::Romfs;
use crate::staging::Out;

pub const BANC: &str = "Banc/";

pub type Patch = fn(&mut Romfs, &mut Out) -> Res<bool>;

pub fn attach(rf: &mut Romfs, active: bool, outs: &mut [Out], patch: Patch) -> Res<()> {
    if !active {
        return Ok(());
    }
    for o in outs.iter_mut() {
        if o.path.starts_with(BANC) && o.path.ends_with(EXT) {
            patch(rf, o)?;
        }
    }
    Ok(())
}

pub fn attach_forced(rf: &mut Romfs, kind: &str, picks: &[Pick], forced: &[En], outs: &mut [Out], patch: Patch) -> Res<()> {
    let active: bool = picks.iter().any(|p: &Pick| p.to == kind) || forced.iter().any(|e: &En| e.kind == kind);
    attach(rf, active, outs, patch)
}

pub fn attach_extras(rf: &mut Romfs, kind: &str, adds: &[&Add], outs: &mut [Out], patch: Patch) -> Res<()> {
    let active: bool = adds.iter().any(|a: &&Add| a.kind == kind);
    attach(rf, active, outs, patch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemy_rando::data::Age;
    use crate::error::Error as E;

    fn mark(_rf: &mut Romfs, o: &mut Out) -> Res<bool> {
        if o.path.contains("Bad") {
            return Err(E::Format("bad"));
        }
        o.new += 1;
        Ok(true)
    }

    fn outs() -> Vec<Out> {
        ["Banc/A/A_Static.bcett.byml.zs", "Banc/A/A.other.zs", "Pack/Actor/X.pack.zs", "Event/Banc/B.bcett.byml.zs", "Banc/B/B_Dynamic.bcett.byml.zs"].iter().map(|p| Out { path: p.to_string(), z: Vec::new(), old: 0, new: 0 }).collect()
    }

    fn rf() -> Romfs {
        Romfs::bare(&std::env::temp_dir())
    }

    fn marks(v: &[Out]) -> Vec<usize> {
        v.iter().map(|o| o.new).collect()
    }

    #[test]
    fn only_the_placement_files_under_banc_are_patched_and_only_when_active() {
        let mut v: Vec<Out> = outs();
        attach(&mut rf(), false, &mut v, mark).unwrap();
        assert_eq!(marks(&v), vec![0, 0, 0, 0, 0]);
        attach(&mut rf(), true, &mut v, mark).unwrap();
        assert_eq!(marks(&v), vec![1, 0, 0, 0, 1]);
        v.push(Out { path: "Banc/Bad/Bad.bcett.byml.zs".to_string(), z: Vec::new(), old: 0, new: 0 });
        assert!(attach(&mut rf(), true, &mut v, mark).is_err());
        assert!(attach(&mut rf(), false, &mut v, mark).is_ok());
    }

    #[test]
    fn a_pick_or_a_forced_entry_of_the_kind_turns_the_patch_on() {
        let pick = |to: &str| Pick { id: "p".to_string(), map: "A".to_string(), hash: 1, from: "Enemy_Keese".to_string(), to: to.to_string() };
        let force = |kind: &str| En { map: None, hash: 2, kind: kind.to_string(), at: None, yaw: None };
        let run = |picks: &[Pick], forced: &[En]| -> Vec<usize> {
            let mut v: Vec<Out> = outs();
            attach_forced(&mut rf(), "Enemy_C_X", picks, forced, &mut v, mark).unwrap();
            marks(&v)
        };
        assert_eq!(run(&[], &[]), vec![0, 0, 0, 0, 0]);
        assert_eq!(run(&[pick("Enemy_C_Y")], &[force("Enemy_C_Y")]), vec![0, 0, 0, 0, 0]);
        assert_eq!(run(&[pick("Enemy_C_Y"), pick("Enemy_C_X")], &[]), vec![1, 0, 0, 0, 1]);
        assert_eq!(run(&[], &[force("Enemy_C_X")]), vec![1, 0, 0, 0, 1]);
    }

    #[test]
    fn an_extra_enemy_of_the_kind_turns_the_patch_on() {
        let add = |kind: &str| Add { id: "a".to_string(), map: "A".to_string(), age: Age::Both, room: None, kind: kind.to_string(), pos: [0.0; 3], rot_y: 0.0, scale: None, behavior: None };
        let (x, y): (Add, Add) = (add("Enemy_C_X"), add("Enemy_C_Y"));
        let run = |adds: &[&Add]| -> Vec<usize> {
            let mut v: Vec<Out> = outs();
            attach_extras(&mut rf(), "Enemy_C_X", adds, &mut v, mark).unwrap();
            marks(&v)
        };
        assert_eq!(run(&[]), vec![0, 0, 0, 0, 0]);
        assert_eq!(run(&[&y]), vec![0, 0, 0, 0, 0]);
        assert_eq!(run(&[&y, &x]), vec![1, 0, 0, 0, 1]);
    }
}
