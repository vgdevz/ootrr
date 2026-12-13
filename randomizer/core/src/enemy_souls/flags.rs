use crate::byml::Byml as By;
use crate::dungeon_grant::merge as mg;
use crate::error::Res as R;
use crate::romfs::Romfs as Rf;
use crate::staging::Out as Ou;

pub fn add_flags_mode(raw: &[u8], mode: crate::enemy_souls::Mode, start_flags: &[&str]) -> R<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let rows: Vec<(String, bool)> = crate::enemy_souls::souls::flags_for(mode).into_iter().map(|n| {
        let on: bool = start_flags.contains(&n.as_str());
        (n, on)
    }).collect();
    crate::ap::saved::add_bools_with(&mut y, &rows)?;
    y.write()
}

pub fn add_flags_with(raw: &[u8], start_flags: &[&str]) -> R<Vec<u8>> {
    add_flags_mode(raw, crate::enemy_souls::Mode::Enemies, start_flags)
}

pub fn add_flags(raw: &[u8]) -> R<Vec<u8>> {
    add_flags_with(raw, &[])
}

pub fn stage_mode(rf: &mut Rf, more: &mut Vec<Ou>, mode: crate::enemy_souls::Mode, start_flags: &[&str]) -> R<()> {
    if !mode.on() {
        return Ok(());
    }
    let owned: Vec<String> = start_flags.iter().map(|s| (*s).to_string()).collect();
    mg(rf, more, crate::chest_slot::LIST, move |raw: &[u8]| {
        let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
        add_flags_mode(raw, mode, &refs)
    })
}

pub fn stage(rf: &mut Rf, more: &mut Vec<Ou>, on: bool, start_flags: &[&str]) -> R<()> {
    stage_mode(rf, more, if on { crate::enemy_souls::Mode::Enemies } else { crate::enemy_souls::Mode::Off }, start_flags)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::byml::Node as N;
    use crate::enemy_souls::souls::flags as fl;

    fn rows(y: &By) -> Vec<N> {
        y.root.get("Data").and_then(|d| d.get("Bool")).and_then(N::as_arr).unwrap().to_vec()
    }

    #[test]
    fn enemy_souls_add_39_saved_flags_on_none_off_and_refuse_a_second_patch() {
        let r: PB = ootrr_game::test_romfs::path();
        if !r.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", r.display());
            return;
        }
        let mut rf: Rf = Rf::open(&r).unwrap();
        let raw: Vec<u8> = rf.read_zs(crate::chest_slot::LIST).unwrap();
        let old: Vec<N> = rows(&By::parse(&raw).unwrap());
        let once: Vec<u8> = add_flags(&raw).unwrap();
        let new: Vec<N> = rows(&By::parse(&once).unwrap());
        assert_eq!(new.len(), old.len() + 39);
        assert_eq!(&new[..old.len()], &old[..]);
        let want: Vec<N> = fl(true).iter().map(|f| crate::ap::saved::row(f)).collect();
        assert_eq!(&new[old.len()..], &want[..]);
        assert!(add_flags(&once).is_err(), "a second patch adds the same flags again");
        let mut off: Vec<Ou> = Vec::new();
        stage(&mut rf, &mut off, false, &[]).unwrap();
        assert!(off.is_empty());
        let mut on: Vec<Ou> = Vec::new();
        stage(&mut rf, &mut on, true, &[]).unwrap();
        assert_eq!(on.len(), 1);
        let back: Vec<N> = rows(&By::parse(&rf.zs.decompress(&on[0].z).unwrap()).unwrap());
        assert_eq!(back.len() - old.len(), 39);
        let mut started: Vec<Ou> = Vec::new();
        let start_two: [&str; 2] = ["Ootrr_EnemySoul_Stalfos", "Ootrr_EnemySoul_Keese"];
        stage(&mut rf, &mut started, true, &start_two).unwrap();
        let srows: Vec<N> = rows(&By::parse(&rf.zs.decompress(&started[0].z).unwrap()).unwrap());
        let trues: usize = srows[old.len()..].iter().filter(|r| r.get("DefaultValue") == Some(&N::Bool(true))).count();
        assert_eq!(trues, 2);
        eprintln!("flag list: {} saved Bools vanilla, {} with enemy souls on, {} off", old.len(), back.len(), old.len());
    }
}
